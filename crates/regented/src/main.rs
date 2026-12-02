//! regented: o daemon do Regente.
//!
//! É dono dos terminais (PTY) e do estado. A interface (`regente-app`) e a CLI
//! (`regente`/`maestri`) falam com ele por um socket Unix só do usuário, então os
//! terminais continuam rodando quando a janela fecha.

mod daemon;
mod extra;
mod git;
mod handlers;
mod session;
mod util;

use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use regente_core::paths;
use regente_core::proto::{Request, Response};

use daemon::{ClientHandle, Daemon, Hub};

static NEXT_CLIENT: AtomicU64 = AtomicU64::new(1);

fn main() {
    if std::env::args().any(|a| a == "--version") {
        println!("regented {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    let sock = paths::socket_path();
    // já tem um daemon? então sai sem fazer nada
    if UnixStream::connect(&sock).is_ok() {
        eprintln!("regented: já está rodando em {}", sock.display());
        return;
    }
    let dir = sock.parent().unwrap().to_path_buf();
    if let Err(e) = std::fs::create_dir_all(&dir) {
        eprintln!("regented: {}: {e}", dir.display());
        std::process::exit(1);
    }
    let _ = std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700));
    let _ = std::fs::remove_file(&sock);
    let listener = match UnixListener::bind(&sock) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("regented: não consegui abrir {}: {e}", sock.display());
            std::process::exit(1);
        }
    };
    let _ = std::fs::set_permissions(&sock, std::fs::Permissions::from_mode(0o600));

    let daemon = Daemon::load();
    daemon::install_shim(&daemon.cli_path);
    let hub: Hub = Arc::new(Mutex::new(daemon));
    hub.lock().unwrap().save();
    eprintln!("regented: ouvindo em {}", sock.display());

    // SIGTERM/SIGINT: salva e encerra os terminais
    unsafe {
        libc::signal(libc::SIGTERM, on_signal as *const () as usize);
        libc::signal(libc::SIGINT, on_signal as *const () as usize);
        libc::signal(libc::SIGPIPE, libc::SIG_IGN);
    }
    {
        let hub = hub.clone();
        std::thread::spawn(move || ticker(hub));
    }
    {
        let hub = hub.clone();
        std::thread::spawn(move || loop {
            std::thread::sleep(Duration::from_millis(200));
            if STOP.load(Ordering::SeqCst) {
                let mut d = hub.lock().unwrap();
                d.dirty = true;
                d.save();
                let ids: Vec<String> = d.sessions.keys().cloned().collect();
                for id in ids {
                    d.kill_session(&id);
                }
                let _ = std::fs::remove_file(paths::socket_path());
                std::process::exit(0);
            }
        });
    }

    for stream in listener.incoming() {
        match stream {
            Ok(s) => {
                let hub = hub.clone();
                std::thread::spawn(move || serve(hub, s));
            }
            Err(e) => eprintln!("regented: conexão recusada: {e}"),
        }
    }
}

static STOP: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

extern "C" fn on_signal(_: libc::c_int) {
    STOP.store(true, Ordering::SeqCst);
}

/// Salva o estado e manda o status dos terminais para a interface quando muda.
fn ticker(hub: Hub) {
    loop {
        std::thread::sleep(Duration::from_millis(700));
        let mut d = hub.lock().unwrap();
        d.save();
        let rt = d.runtime();
        if rt != d.last_status {
            d.last_status = rt.clone();
            d.broadcast("runtime", rt);
        }
    }
}

fn serve(hub: Hub, stream: UnixStream) {
    let id = NEXT_CLIENT.fetch_add(1, Ordering::SeqCst);
    let (tx, rx) = std::sync::mpsc::channel::<String>();
    let Ok(mut writer) = stream.try_clone() else { return };
    hub.lock().unwrap().clients.insert(id, ClientHandle { tx: tx.clone(), subscribed: false, ui: false });
    let w = std::thread::spawn(move || {
        for line in rx {
            if writer.write_all(line.as_bytes()).is_err() {
                break;
            }
        }
    });
    let reader = BufReader::new(stream);
    for line in reader.lines() {
        let Ok(line) = line else { break };
        if line.trim().is_empty() {
            continue;
        }
        let req: Request = match serde_json::from_str(&line) {
            Ok(r) => r,
            Err(e) => {
                let _ = tx.send(serde_json::to_string(&Response::err(0, format!("pedido inválido: {e}"))).unwrap() + "\n");
                continue;
            }
        };
        // cada pedido na sua thread: `ask` pode esperar minutos sem travar os outros
        let hub = hub.clone();
        let tx = tx.clone();
        std::thread::spawn(move || {
            let ctx = handlers::Ctx { hub: &hub, client: id, caller: req.caller.clone() };
            let resp = match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| handlers::handle(&ctx, &req.method, &req.params))) {
                Ok(Ok(v)) => Response::ok(req.id, v),
                Ok(Err(e)) => Response::err(req.id, e),
                Err(_) => Response::err(req.id, "erro interno no daemon (veja o log)"),
            };
            let _ = tx.send(serde_json::to_string(&resp).unwrap() + "\n");
        });
    }
    let mut d = hub.lock().unwrap();
    let was_ui = d.clients.get(&id).map(|c| c.ui).unwrap_or(false);
    d.clients.remove(&id);
    if was_ui {
        // portais esperando a interface que caiu
        for slot in d.ui_calls.values() {
            slot.fill(Err("o app do Regente foi fechado".into()));
        }
        let connected = d.ui_connected();
        d.broadcast("ui", serde_json::json!({ "connected": connected }));
    }
    drop(d);
    drop(tx);
    let _ = w.join();
}
