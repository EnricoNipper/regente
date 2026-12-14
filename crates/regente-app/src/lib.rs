//! regente-app: a janela do Regente (roda como `regente` ou `regente app`).
//!
//! Uma janela GTK com uma WebView (WebKitGTK) que desenha a interface em
//! HTML/CSS/JS (pasta `ui/`, embutida no binário). O processo fala com o daemon pelo
//! socket Unix e repassa as mensagens para a página; fechar a janela não fecha os
//! terminais, que são do daemon. Os portais (navegadores) são janelas próprias,
//! controladas daqui.

mod portal;

use std::borrow::Cow;
use std::cell::RefCell;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::os::unix::process::CommandExt;
use std::rc::Rc;
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use gtk::prelude::*;
use regente_core::paths;
use serde::Deserialize;
use serde_json::{json, Value};
use wry::http::{header::CONTENT_TYPE, Request, Response};
use wry::{WebViewBuilder, WebViewBuilderExtUnix};

/// Interface embutida. `REGENTE_UI_DIR` lê do disco (para desenvolver sem recompilar).
fn asset(path: &str) -> Option<(Cow<'static, [u8]>, &'static str)> {
    let mime = match path.rsplit('.').next() {
        Some("html") => "text/html; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("js") => "text/javascript; charset=utf-8",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("woff2") => "font/woff2",
        Some("ttf") => "font/ttf",
        _ => "application/octet-stream",
    };
    let path = if path == "/" { "/index.html" } else { path };
    if let Some(dir) = std::env::var_os("REGENTE_UI_DIR") {
        let rel = path.trim_start_matches('/');
        if rel.contains("..") {
            return None;
        }
        return std::fs::read(std::path::Path::new(&dir).join(rel)).ok().map(|b| (Cow::Owned(b), mime));
    }
    let body: &'static [u8] = match path {
        "/index.html" => include_bytes!("../../../ui/index.html"),
        "/app.css" => include_bytes!("../../../ui/app.css"),
        "/app.js" => include_bytes!("../../../ui/app.js"),
        "/layout.js" => include_bytes!("../../../ui/layout.js"),
        "/canvas.js" => include_bytes!("../../../ui/canvas.js"),
        "/settings.js" => include_bytes!("../../../ui/settings.js"),
        "/icon.svg" => include_bytes!("../../../ui/icon.svg"),
        "/vendor/xterm.js" => include_bytes!("../../../ui/vendor/xterm.js"),
        "/vendor/xterm.css" => include_bytes!("../../../ui/vendor/xterm.css"),
        "/vendor/addon-fit.js" => include_bytes!("../../../ui/vendor/addon-fit.js"),
        "/vendor/addon-webgl.js" => include_bytes!("../../../ui/vendor/addon-webgl.js"),
        "/vendor/addon-web-links.js" => include_bytes!("../../../ui/vendor/addon-web-links.js"),
        "/vendor/fonts/Outfit-300.ttf" => include_bytes!("../../../ui/vendor/fonts/Outfit-300.ttf"),
        "/vendor/fonts/Outfit-400.ttf" => include_bytes!("../../../ui/vendor/fonts/Outfit-400.ttf"),
        "/vendor/fonts/Outfit-500.ttf" => include_bytes!("../../../ui/vendor/fonts/Outfit-500.ttf"),
        "/vendor/fonts/Outfit-600.ttf" => include_bytes!("../../../ui/vendor/fonts/Outfit-600.ttf"),
        "/vendor/fonts/JetBrainsMono-400.ttf" => include_bytes!("../../../ui/vendor/fonts/JetBrainsMono-400.ttf"),
        "/vendor/fonts/JetBrainsMono-500.ttf" => include_bytes!("../../../ui/vendor/fonts/JetBrainsMono-500.ttf"),
        _ => return None,
    };
    Some((Cow::Borrowed(body), mime))
}

/// Image candidates for the desktop wallpaper: GNOME settings (dark variant first),
/// then COSMIC's background config (the GNOME keys can be stale there).
fn wallpaper_paths() -> Vec<String> {
    let mut out = Vec::new();
    for key in ["picture-uri-dark", "picture-uri"] {
        let Ok(res) = std::process::Command::new("gsettings").args(["get", "org.gnome.desktop.background", key]).output() else { continue };
        let raw = String::from_utf8_lossy(&res.stdout);
        if let Some(path) = raw.trim().trim_matches('\'').strip_prefix("file://") {
            out.push(percent_decode(path));
        }
    }
    if let Some(home) = std::env::var_os("HOME") {
        let cfg = std::path::Path::new(&home).join(".config/cosmic/com.system76.CosmicBackground/v1/all");
        if let Ok(text) = std::fs::read_to_string(cfg) {
            if let Some(rest) = text.split("Path(\"").nth(1) {
                if let Some(path) = rest.split('"').next() {
                    out.push(path.to_string());
                }
            }
        }
    }
    out
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Desktop wallpaper used as the "fake glass" backdrop. Looked up at request time,
/// so a wallpaper change shows up on reload. Missing/unsupported -> 404 (solid fallback).
fn wallpaper() -> Option<(Cow<'static, [u8]>, &'static str)> {
    for path in wallpaper_paths() {
        let lower = path.to_ascii_lowercase();
        let mime = if lower.ends_with(".png") {
            "image/png"
        } else if lower.ends_with(".jpg") || lower.ends_with(".jpeg") {
            "image/jpeg"
        } else if lower.ends_with(".webp") {
            "image/webp"
        } else {
            continue; // XML slideshows and other formats are not supported
        };
        if let Ok(bytes) = std::fs::read(&path) {
            return Some((Cow::Owned(bytes), mime));
        }
    }
    None
}

fn serve(request: Request<Vec<u8>>) -> Response<Cow<'static, [u8]>> {
    if request.uri().path() == "/wallpaper" {
        return match wallpaper() {
            Some((body, mime)) => Response::builder().header(CONTENT_TYPE, mime).body(body).unwrap(),
            None => Response::builder().status(404).body(Cow::Borrowed(&b"no wallpaper"[..])).unwrap(),
        };
    }
    match asset(request.uri().path()) {
        Some((body, mime)) => Response::builder().header(CONTENT_TYPE, mime).body(body).unwrap(),
        None => Response::builder().status(404).body(Cow::Borrowed(&b"not found"[..])).unwrap(),
    }
}

/// Mensagens da página para o Rust.
#[derive(Deserialize)]
#[serde(tag = "t", rename_all = "kebab-case")]
enum Ipc {
    /// Pedido JSON para o daemon (a página escolhe o id).
    Send { line: String },
    ClipboardSet { text: String },
    ClipboardGet { id: u64 },
    /// Uso dos limites do Claude Code (consultado aqui, sem passar pelo daemon).
    Usage { id: u64, #[serde(default)] force: bool },
    OpenUrl { url: String },
    /// Onde cada portal visível está na janela (os outros ficam escondidos).
    Portals { items: Vec<Value> },
    Fullscreen,
    /// A barra de cima faz o papel da barra de título (a janela não tem decoração).
    WinDrag,
    WinResize { edge: String },
    WinMinimize,
    WinMaximize,
    WinClose,
    /// A página carregou e quer saber se o daemon está conectado.
    Hello,
    Log { msg: String },
}

/// Linhas do daemon e avisos de conexão, da thread do socket para a da interface.
enum FromDaemon {
    Line(String),
    Connected,
    Disconnected,
}

type Writer = Arc<Mutex<Option<UnixStream>>>;

fn start_daemon() {
    let log_dir = paths::data_dir();
    let _ = std::fs::create_dir_all(&log_dir);
    let log = std::fs::OpenOptions::new().create(true).append(true).open(log_dir.join("regented.log"));
    // o daemon é o próprio executável com `daemon run`
    let exe = std::env::current_exe().unwrap_or_else(|_| "regente".into());
    let mut cmd = std::process::Command::new(exe);
    cmd.args(["daemon", "run"]).stdin(std::process::Stdio::null()).process_group(0);
    if let Ok(log) = log {
        if let Ok(err) = log.try_clone() {
            cmd.stdout(log).stderr(err);
        }
    }
    if let Err(e) = cmd.spawn() {
        eprintln!("regente: não consegui iniciar o daemon: {e}");
    }
}

/// Mantém a conexão com o daemon (sobe ele se preciso) e lê as linhas.
fn socket_thread(writer: Writer, tx: mpsc::Sender<FromDaemon>) {
    let mut tried_start = false;
    loop {
        let stream = match UnixStream::connect(paths::socket_path()) {
            Ok(s) => s,
            Err(_) => {
                if !tried_start {
                    start_daemon();
                    tried_start = true;
                }
                std::thread::sleep(Duration::from_millis(300));
                continue;
            }
        };
        tried_start = false;
        *writer.lock().unwrap() = stream.try_clone().ok();
        if tx.send(FromDaemon::Connected).is_err() {
            return;
        }
        for line in BufReader::new(stream).lines() {
            match line {
                Ok(l) if !l.is_empty() => {
                    if tx.send(FromDaemon::Line(l)).is_err() {
                        return;
                    }
                }
                Ok(_) => {}
                Err(_) => break,
            }
        }
        *writer.lock().unwrap() = None;
        if tx.send(FromDaemon::Disconnected).is_err() {
            return;
        }
        std::thread::sleep(Duration::from_millis(500));
    }
}

pub fn send_line(writer: &Writer, line: &str) -> bool {
    let mut g = writer.lock().unwrap();
    match g.as_mut() {
        Some(s) => s.write_all(line.as_bytes()).and_then(|_| s.write_all(b"\n")).is_ok(),
        None => false,
    }
}

fn open_url(url: &str) {
    let ok = (url.starts_with("https://") || url.starts_with("http://")) && url.len() < 4096 && !url.chars().any(|c| c.is_control());
    if !ok {
        eprintln!("regente-app: link recusado: {url}");
        return;
    }
    let _ = std::process::Command::new("xdg-open").arg(url).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn();
}

/// Posição do ponteiro na tela, para começar a arrastar/redimensionar a janela.
fn pointer_pos(window: &gtk::Window) -> (i32, i32) {
    let seat = gtk::prelude::WidgetExt::display(window).default_seat();
    match seat.and_then(|s| s.pointer()) {
        Some(p) => {
            let (_, x, y) = p.position();
            (x, y)
        }
        None => (0, 0),
    }
}

fn window_edge(edge: &str) -> Option<gtk::gdk::WindowEdge> {
    use gtk::gdk::WindowEdge as E;
    Some(match edge {
        "n" => E::North,
        "s" => E::South,
        "e" => E::East,
        "w" => E::West,
        "ne" => E::NorthEast,
        "nw" => E::NorthWest,
        "se" => E::SouthEast,
        "sw" => E::SouthWest,
        _ => return None,
    })
}

/// Script que conta para a página se a janela está maximizada ou em tela cheia
/// (sem cantos arredondados nem bordas de redimensionar nesses casos).
fn win_state_js(window: &gtk::Window) -> String {
    let st = window.window().map(|w| w.state()).unwrap_or(gtk::gdk::WindowState::empty());
    let max = st.intersects(gtk::gdk::WindowState::MAXIMIZED | gtk::gdk::WindowState::TILED);
    let full = st.contains(gtk::gdk::WindowState::FULLSCREEN);
    format!("window.__win && window.__win({{ maximized: {max}, fullscreen: {full} }});")
}

/// Abre a janela e roda o loop do GTK até ela fechar.
pub fn run() {
    // a janela se identifica como `regente` (classe usada pelo atalho do menu)
    gtk::glib::set_prgname(Some("regente"));
    // mesmo ajuste da Dynamic Island: o renderizador DMA-BUF pisca em algumas GPUs
    if std::env::var_os("WEBKIT_DISABLE_DMABUF_RENDERER").is_none() {
        std::env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1");
    }
    gtk::init().expect("não consegui iniciar o GTK");

    let window = gtk::Window::new(gtk::WindowType::Toplevel);
    window.set_title("Regente");
    window.set_default_size(1480, 920);
    window.set_icon_name(Some("utilities-terminal"));
    // sem barra de título do sistema: a barra de cima da página arrasta a janela e
    // tem os botões; fundo transparente para a página desenhar os cantos arredondados
    window.set_decorated(false);
    if let Some(visual) = WidgetExt::screen(&window).and_then(|s| s.rgba_visual()) {
        window.set_visual(Some(&visual));
    }
    window.set_app_paintable(true);
    // no Wayland o GTK3 só avisa "eu desenho a decoração" quando a janela é decorada;
    // sem esse aviso o COSMIC (e o KWin) põem a barra de título deles por cima
    window.connect_realize(|w| {
        extern "C" {
            fn gdk_wayland_window_announce_csd(window: *mut gtk::gdk::ffi::GdkWindow);
        }
        if let Some(gw) = w.window() {
            if gw.display().type_().name() == "GdkWaylandDisplay" {
                use gtk::glib::translate::ToGlibPtr;
                unsafe { gdk_wayland_window_announce_csd(gw.to_glib_none().0) };
            }
        }
    });
    if std::env::args().any(|a| a == "--maximized") {
        window.maximize();
    }
    // a página fica embaixo; os portais (navegadores) vão numa camada por cima
    let overlay = gtk::Overlay::new();
    let container = gtk::Box::new(gtk::Orientation::Vertical, 0);
    overlay.add(&container);
    window.add(&overlay);

    let writer: Writer = Arc::new(Mutex::new(None));
    let (tx, rx) = mpsc::channel::<FromDaemon>();
    {
        let writer = writer.clone();
        std::thread::spawn(move || socket_thread(writer, tx));
    }

    let portals = Rc::new(RefCell::new(portal::Portals::new(writer.clone(), overlay.clone())));
    let clipboard = gtk::Clipboard::get(&gtk::gdk::SELECTION_CLIPBOARD);
    // a página só existe depois do build; o IPC guarda os pedidos de área de transferência
    let pending_clip: Rc<RefCell<Vec<u64>>> = Rc::default();
    // respostas do uso dos limites (a consulta roda numa thread)
    let (usage_tx, usage_rx) = mpsc::channel::<(u64, Value)>();
    // conexão atual com o daemon e se a página pediu esse estado
    let connected = Rc::new(std::cell::Cell::new(false));
    let hello = Rc::new(std::cell::Cell::new(false));

    let ipc_writer = writer.clone();
    let ipc_portals = portals.clone();
    let ipc_clip = clipboard.clone();
    let ipc_pending = pending_clip.clone();
    let ipc_window = window.clone();
    let ipc_hello = hello.clone();
    // `--open=settings:skills`, `--open=palette`... abre direto numa tela
    let open = std::env::args().find_map(|a| a.strip_prefix("--open=").map(String::from));
    let start = json!({ "devtools": std::env::var_os("REGENTE_DEVTOOLS").is_some(), "version": env!("CARGO_PKG_VERSION"), "open": open, "debug": std::env::var_os("REGENTE_DEBUG").is_some(), "frameless": true });
    let webview = WebViewBuilder::new()
        .with_devtools(std::env::var_os("REGENTE_DEVTOOLS").is_some())
        .with_transparent(true)
        .with_background_color((0, 0, 0, 0))
        .with_initialization_script(&format!("window.__REGENTE_START__ = {start};"))
        .with_custom_protocol("regente".into(), |_id, req| serve(req))
        .with_ipc_handler(move |req: Request<String>| match serde_json::from_str::<Ipc>(req.body()) {
            Ok(Ipc::Send { line }) => {
                if !send_line(&ipc_writer, &line) {
                    eprintln!("regente-app: daemon desconectado; pedido perdido");
                }
            }
            Ok(Ipc::ClipboardSet { text }) => ipc_clip.set_text(&text),
            Ok(Ipc::ClipboardGet { id }) => ipc_pending.borrow_mut().push(id),
            Ok(Ipc::Usage { id, force }) => {
                let tx = usage_tx.clone();
                std::thread::spawn(move || {
                    let v = match regente_core::usage::usage(force) {
                        Ok(v) => v,
                        Err(e) => json!({ "error": e, "windows": [] }),
                    };
                    let _ = tx.send((id, v));
                });
            }
            Ok(Ipc::OpenUrl { url }) => open_url(&url),
            Ok(Ipc::Portals { items }) => ipc_portals.borrow_mut().place(&items),
            Ok(Ipc::Fullscreen) => {
                let full = ipc_window.window().map(|w| w.state().contains(gtk::gdk::WindowState::FULLSCREEN)).unwrap_or(false);
                if full {
                    ipc_window.unfullscreen();
                } else {
                    ipc_window.fullscreen();
                }
            }
            Ok(Ipc::WinDrag) => {
                let (x, y) = pointer_pos(&ipc_window);
                ipc_window.begin_move_drag(1, x, y, gtk::current_event_time());
            }
            Ok(Ipc::WinResize { edge }) => {
                if let Some(edge) = window_edge(&edge) {
                    let (x, y) = pointer_pos(&ipc_window);
                    ipc_window.begin_resize_drag(edge, 1, x, y, gtk::current_event_time());
                }
            }
            Ok(Ipc::WinMinimize) => ipc_window.iconify(),
            Ok(Ipc::WinMaximize) => {
                if ipc_window.is_maximized() {
                    ipc_window.unmaximize();
                } else {
                    ipc_window.maximize();
                }
            }
            Ok(Ipc::WinClose) => ipc_window.close(),
            Ok(Ipc::Hello) => ipc_hello.set(true),
            Ok(Ipc::Log { msg }) => eprintln!("[ui] {msg}"),
            Err(e) => eprintln!("regente-app: IPC inválido: {e}"),
        })
        .with_url("regente://localhost/index.html")
        .build_gtk(&container)
        .expect("não consegui criar a WebView");
    let webview = Rc::new(webview);

    window.connect_delete_event(|_, _| {
        gtk::main_quit();
        gtk::glib::Propagation::Proceed
    });
    {
        let webview = webview.clone();
        window.connect_window_state_event(move |w, _| {
            let _ = webview.evaluate_script(&win_state_js(w));
            gtk::glib::Propagation::Proceed
        });
    }
    window.show_all();

    // da thread do socket para a página (e para os portais), em lotes
    let ui_portals = portals.clone();
    let ui_webview = webview.clone();
    let ui_clip = clipboard.clone();
    let ui_pending = pending_clip.clone();
    let ui_connected = connected.clone();
    let ui_hello = hello.clone();
    let ui_window = window.clone();
    gtk::glib::timeout_add_local(Duration::from_millis(16), move || {
        let mut batch: Vec<String> = Vec::new();
        let flush = |batch: &mut Vec<String>| {
            if !batch.is_empty() {
                let js = format!("window.__rx && window.__rx([{}]);", batch.join(","));
                let _ = ui_webview.evaluate_script(&js);
                batch.clear();
            }
        };
        for msg in rx.try_iter() {
            match msg {
                FromDaemon::Line(line) => {
                    // chamadas para os portais ficam aqui no Rust
                    // (as chaves do JSON vêm em ordem alfabética: "data" antes de "event")
                    if line.contains("\"event\":\"ui-call\"") {
                        if let Ok(v) = serde_json::from_str::<Value>(&line) {
                            if v["event"] == "ui-call" {
                                ui_portals.borrow_mut().handle_call(&v["data"]);
                                continue;
                            }
                        }
                    }
                    batch.push(line);
                    if batch.len() >= 400 {
                        flush(&mut batch);
                    }
                }
                FromDaemon::Connected => {
                    ui_connected.set(true);
                    flush(&mut batch);
                    let _ = ui_webview.evaluate_script("window.__daemon && window.__daemon(true);");
                }
                FromDaemon::Disconnected => {
                    ui_connected.set(false);
                    flush(&mut batch);
                    let _ = ui_webview.evaluate_script("window.__daemon && window.__daemon(false);");
                }
            }
        }
        flush(&mut batch);
        if ui_hello.replace(false) {
            let js = format!("window.__daemon && window.__daemon({});", ui_connected.get());
            let _ = ui_webview.evaluate_script(&js);
            let _ = ui_webview.evaluate_script(&win_state_js(&ui_window));
        }
        for (id, v) in usage_rx.try_iter() {
            let _ = ui_webview.evaluate_script(&format!("window.__usage && window.__usage({id}, {v});"));
        }
        for id in ui_pending.borrow_mut().drain(..) {
            let text = ui_clip.wait_for_text().map(|t| t.to_string()).unwrap_or_default();
            let js = format!("window.__clip && window.__clip({id}, {});", serde_json::to_string(&text).unwrap());
            let _ = ui_webview.evaluate_script(&js);
        }
        ui_portals.borrow_mut().tick();
        for js in std::mem::take(&mut ui_portals.borrow_mut().js_out) {
            let _ = ui_webview.evaluate_script(&js);
        }
        gtk::glib::ControlFlow::Continue
    });

    gtk::main();
}
