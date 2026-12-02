//! Portais: navegadores (WebKitGTK) embutidos na janela, numa camada GTK por cima da
//! página, posicionados sobre o nó do portal (no canvas, no mosaico ou na colmeia).
//! A página informa onde cada portal está (`place`). Os agentes controlam o portal
//! pela CLI (`maestri portal snapshot/click/fill/...`): o daemon repassa cada comando
//! como `ui-call` e a resposta volta pelo socket como `ui.reply`.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gtk::prelude::*;
use javascriptcore::ValueExt;
use serde_json::{json, Value};
use webkit2gtk::{SettingsExt, WebViewExt};
use wry::{WebViewBuilder, WebViewBuilderExtUnix, WebViewExtUnix};

use crate::{send_line, Writer};

struct Win {
    holder: gtk::Box,
    webview: wry::WebView,
}

struct Wait {
    call: u64,
    id: String,
    target: String,
    deadline: Instant,
    next: Instant,
    busy: Rc<RefCell<bool>>,
    found: Rc<RefCell<Option<Result<String, String>>>>,
}

pub struct Portals {
    wins: Rc<RefCell<HashMap<String, Win>>>,
    writer: Writer,
    waits: Vec<Wait>,
    overlay: gtk::Overlay,
    /// Retângulo exato de cada portal (o GTK pergunta em `get-child-position`).
    rects: Rc<RefCell<HashMap<String, gtk::gdk::Rectangle>>>,
    /// Scripts para a página principal (ex.: `portal resize` muda o tamanho do nó).
    pub js_out: Vec<String>,
}

/// Funções de apoio injetadas antes de cada comando.
const HELPERS: &str = r#"
window.__rgFind = function (t) {
  if (/^@e\d+$/.test(t)) {
    const el = (window.__rgRefs || [])[+t.slice(2) - 1];
    if (!el || !el.isConnected) throw new Error('a ref ' + t + ' expirou; rode snapshot de novo');
    return el;
  }
  const m = /^(\d+)\s*,\s*(\d+)$/.exec(t);
  if (m) { const el = document.elementFromPoint(+m[1], +m[2]); if (!el) throw new Error('nada em ' + t); return el; }
  const el = document.querySelector(t);
  if (!el) throw new Error('não achei ' + t);
  return el;
};
window.__rgSetValue = function (el, v) {
  const proto = el instanceof HTMLTextAreaElement ? HTMLTextAreaElement.prototype : el instanceof HTMLSelectElement ? HTMLSelectElement.prototype : HTMLInputElement.prototype;
  const d = Object.getOwnPropertyDescriptor(proto, 'value');
  if (d && d.set) d.set.call(el, v); else el.value = v;
  el.dispatchEvent(new Event('input', { bubbles: true }));
  el.dispatchEvent(new Event('change', { bubbles: true }));
};
window.__rgMouse = function (el, types) {
  const r = el.getBoundingClientRect();
  const o = { bubbles: true, cancelable: true, view: window, clientX: r.x + r.width / 2, clientY: r.y + r.height / 2 };
  for (const t of types) el.dispatchEvent(t.startsWith('pointer') ? new PointerEvent(t, o) : new MouseEvent(t, o));
};
window.__rgSnapshot = function () {
  const vis = el => { const r = el.getBoundingClientRect(); if (r.width <= 0 || r.height <= 0) return false; const s = getComputedStyle(el); return s.visibility !== 'hidden' && s.display !== 'none'; };
  const sel = 'a,button,input,textarea,select,summary,label,h1,h2,h3,[role],[contenteditable=""],[contenteditable="true"],[onclick],[tabindex]:not([tabindex="-1"])';
  window.__rgRefs = [];
  const out = ['viewport: ' + innerWidth + 'x' + innerHeight + '  url: ' + location.href + '  title: ' + document.title];
  for (const el of document.querySelectorAll(sel)) {
    if (!vis(el)) continue;
    if (window.__rgRefs.length >= 500) { out.push('… (mais elementos cortados)'); break; }
    window.__rgRefs.push(el);
    const i = window.__rgRefs.length, r = el.getBoundingClientRect(), tag = el.tagName.toLowerCase();
    const name = (el.getAttribute('aria-label') || el.innerText || el.value || el.placeholder || el.title || el.alt || '').trim().replace(/\s+/g, ' ').slice(0, 80);
    let extra = '';
    if (tag === 'input') extra += ' type=' + el.type;
    if (tag === 'a' && el.href) extra += ' href=' + el.href;
    if (el === document.activeElement) extra += ' *focused*';
    if (el.checked) extra += ' *checked*';
    if (el.disabled) extra += ' *disabled*';
    out.push('@e' + i + ' ' + (el.getAttribute('role') || tag) + extra + ' "' + name.replace(/"/g, '\\"') + '" [' + Math.round(r.x) + ',' + Math.round(r.y) + ' ' + Math.round(r.width) + 'x' + Math.round(r.height) + ']');
  }
  return out.join('\n');
};
"#;

fn js_str(s: &str) -> String {
    serde_json::to_string(s).unwrap()
}

fn arg(args: &[String], i: usize, what: &str) -> Result<String, String> {
    args.get(i).cloned().ok_or_else(|| format!("falta {what}"))
}

/// Expressão JS de cada comando. O resultado vira texto na CLI.
fn op_js(op: &str, args: &[String]) -> Result<String, String> {
    let t = |i: usize| arg(args, i, "o alvo (@e3, seletor CSS ou x,y)").map(|v| js_str(&v));
    Ok(match op {
        "snapshot" => "__rgSnapshot()".into(),
        "info" => "JSON.stringify({ url: location.href, title: document.title, viewport: innerWidth + 'x' + innerHeight })".into(),
        "html" => "document.documentElement.outerHTML".into(),
        "text" => format!("__rgFind({}).innerText", t(0)?),
        "evaluate" => {
            let code = arg(args, 0, "o JavaScript")?;
            format!("(function(){{ const v = (0, eval)({}); return typeof v === 'string' ? v : JSON.stringify(v === undefined ? null : v); }})()", js_str(&code))
        }
        "back" => "(history.back(), 'ok')".into(),
        "forward" => "(history.forward(), 'ok')".into(),
        "reload" => "(location.reload(), 'ok')".into(),
        "click" => format!("(function(){{ const el = __rgFind({}); el.scrollIntoView({{block:'center'}}); __rgMouse(el, ['pointerover','pointerdown','mousedown','pointerup','mouseup']); if (el.focus) el.focus(); el.click(); return 'clicado'; }})()", t(0)?),
        "hover" => format!("(function(){{ const el = __rgFind({}); __rgMouse(el, ['pointerover','mouseover','mouseenter','mousemove']); return 'ok'; }})()", t(0)?),
        "focus" => format!("(function(){{ const el = __rgFind({}); el.focus(); return 'ok'; }})()", t(0)?),
        "fill" => format!("(function(){{ const el = __rgFind({}); el.focus(); if (el.isContentEditable) {{ el.textContent = {}; el.dispatchEvent(new Event('input', {{bubbles:true}})); }} else __rgSetValue(el, {}); return 'ok'; }})()", t(0)?, js_str(&arg(args, 1, "o texto")?), js_str(&arg(args, 1, "o texto")?)),
        "type" => {
            let (target, text) = if args.len() >= 2 { (Some(t(0)?), arg(args, 1, "o texto")?) } else { (None, arg(args, 0, "o texto")?) };
            let el = target.map(|t| format!("__rgFind({t})")).unwrap_or_else(|| "document.activeElement".into());
            format!("(function(){{ const el = {el}; if (!el) throw new Error('nenhum elemento com foco'); el.focus(); if (el.isContentEditable) document.execCommand('insertText', false, {txt}); else __rgSetValue(el, (el.value || '') + {txt}); return 'ok'; }})()", txt = js_str(&text))
        }
        "clear" => {
            let el = if args.is_empty() { "document.activeElement".to_string() } else { format!("__rgFind({})", t(0)?) };
            format!("(function(){{ const el = {el}; if (el.isContentEditable) el.textContent = ''; else __rgSetValue(el, ''); return 'ok'; }})()")
        }
        "selectall" => {
            let el = if args.is_empty() { "document.activeElement".to_string() } else { format!("__rgFind({})", t(0)?) };
            format!("(function(){{ const el = {el}; el.focus(); if (el.select) el.select(); else {{ const r = document.createRange(); r.selectNodeContents(el); const s = getSelection(); s.removeAllRanges(); s.addRange(r); }} return 'ok'; }})()")
        }
        "select" => format!("(function(){{ const el = __rgFind({}); const want = {}; const o = [...el.options].find(o => o.text.trim() === want || o.value === want); if (!o) throw new Error('opção não encontrada: ' + want); __rgSetValue(el, o.value); return 'ok'; }})()", t(0)?, js_str(&arg(args, 1, "a opção")?)),
        "check" | "uncheck" => format!("(function(){{ const el = __rgFind({}); if (el.checked !== {}) el.click(); return el.checked ? 'marcado' : 'desmarcado'; }})()", t(0)?, op == "check"),
        "scrollintoview" => format!("(function(){{ __rgFind({}).scrollIntoView({{block:'center'}}); return 'ok'; }})()", t(0)?),
        "scroll" => {
            let dir = arg(args, 0, "a direção (up/down/left/right)")?;
            let amount: f64 = args.get(1).and_then(|v| v.parse().ok()).unwrap_or(300.0);
            let (dx, dy) = match dir.as_str() {
                "down" => (0.0, amount),
                "up" => (0.0, -amount),
                "right" => (amount, 0.0),
                "left" => (-amount, 0.0),
                _ => return Err("direção: up, down, left ou right".into()),
            };
            let from = match args.get(2) {
                Some(t) => format!("__rgFind({})", js_str(t)),
                None => "document.elementFromPoint(innerWidth/2, innerHeight/2)".into(),
            };
            format!("(function(){{ let el = {from}; while (el && el !== document.body) {{ const s = getComputedStyle(el); if (/(auto|scroll)/.test(s.overflowY + s.overflowX) && (el.scrollHeight > el.clientHeight || el.scrollWidth > el.clientWidth)) break; el = el.parentElement; }} (el && el !== document.body ? el : document.scrollingElement).scrollBy({dx}, {dy}); return 'ok'; }})()")
        }
        "key" => {
            let combo = arg(args, 0, "a tecla")?;
            let parts: Vec<&str> = combo.split('+').collect();
            let key = parts.last().copied().unwrap_or("");
            let has = |m: &str| parts[..parts.len() - 1].iter().any(|p| p.eq_ignore_ascii_case(m));
            let key = match key.to_lowercase().as_str() {
                "enter" | "return" => "Enter",
                "tab" => "Tab",
                "escape" | "esc" => "Escape",
                "backspace" => "Backspace",
                "space" => " ",
                "arrowup" | "up" => "ArrowUp",
                "arrowdown" | "down" => "ArrowDown",
                "arrowleft" | "left" => "ArrowLeft",
                "arrowright" | "right" => "ArrowRight",
                _ => key,
            };
            format!(
                "(function(){{ const el = document.activeElement || document.body; const o = {{ key: {k}, bubbles: true, cancelable: true, ctrlKey: {c}, metaKey: {m}, shiftKey: {s}, altKey: {a} }}; const ok = el.dispatchEvent(new KeyboardEvent('keydown', o)); el.dispatchEvent(new KeyboardEvent('keyup', o)); if (ok && o.key === 'Enter' && el.form && el.tagName !== 'TEXTAREA') {{ el.form.requestSubmit ? el.form.requestSubmit() : el.form.submit(); }} if (ok && o.key === 'Tab') {{ const f = [...document.querySelectorAll('a,button,input,textarea,select,[tabindex]:not([tabindex=\"-1\"])')].filter(e => !e.disabled); const i = f.indexOf(el); const n = f[(i + (o.shiftKey ? -1 : 1) + f.length) % f.length]; if (n) n.focus(); }} if (ok && o.ctrlKey && o.key.toLowerCase() === 'a' && el.select) el.select(); return 'ok'; }})()",
                k = js_str(key),
                c = has("ctrl") || has("control"),
                m = has("cmd") || has("meta"),
                s = has("shift"),
                a = has("alt")
            )
        }
        "logs-start" => "(function(){ if (!window.__rgLogs) { window.__rgLogs = []; for (const lv of ['log','info','warn','error','debug']) { const orig = console[lv]; console[lv] = function (...a) { try { window.__rgLogs.push('[' + lv + '] ' + a.map(x => typeof x === 'string' ? x : JSON.stringify(x)).join(' ')); } catch (e) {} return orig.apply(console, a); }; } addEventListener('error', e => window.__rgLogs.push('[error] ' + e.message)); } return 'capturando o console'; })()".into(),
        "logs" => "(function(){ const l = (window.__rgLogs || []).splice(0); return l.length ? l.join('\\n') : '(nenhum log; rode logs-start depois de navegar)'; })()".into(),
        "upload" | "drag" => return Err(format!("`{op}` ainda não existe nos portais do Regente")),
        other => return Err(format!("comando de portal desconhecido: {other}")),
    })
}

fn wrap(expr: &str) -> String {
    format!(
        "(function(){{ try {{ {HELPERS}; const v = {expr}; return JSON.stringify({{ ok: true, v: (typeof v === 'string' ? v : JSON.stringify(v)) }}); }} catch (e) {{ return JSON.stringify({{ ok: false, e: String(e && e.message || e) }}); }} }})()"
    )
}

/// O callback do wry traz o valor serializado em JSON; aqui volta (ok, texto).
fn decode(raw: &str) -> Result<String, String> {
    let mut v: Value = serde_json::from_str(raw).unwrap_or(Value::String(raw.to_string()));
    if let Value::String(s) = &v {
        if let Ok(inner) = serde_json::from_str::<Value>(s) {
            v = inner;
        }
    }
    match v.get("ok").and_then(Value::as_bool) {
        Some(true) => Ok(v.get("v").and_then(Value::as_str).unwrap_or("").to_string()),
        Some(false) => Err(v.get("e").and_then(Value::as_str).unwrap_or("erro no portal").to_string()),
        None => Err(format!("resposta estranha do portal: {raw}")),
    }
}

fn reply(writer: &Writer, call: u64, result: Result<Value, String>) {
    let params = match result {
        Ok(v) => json!({ "call": call, "ok": true, "result": v }),
        Err(e) => json!({ "call": call, "ok": false, "error": e }),
    };
    let line = json!({ "id": 0, "method": "ui.reply", "params": params }).to_string();
    send_line(writer, &line);
}

const UA: &[(&str, &str)] = &[
    ("ios", "Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Mobile/15E148 Safari/604.1"),
    ("android", "Mozilla/5.0 (Linux; Android 14; Pixel 8) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/130.0 Mobile Safari/537.36"),
    ("firefox-android", "Mozilla/5.0 (Android 14; Mobile; rv:132.0) Gecko/132.0 Firefox/132.0"),
    ("edge-android", "Mozilla/5.0 (Linux; Android 14; Pixel 8) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/130.0 Mobile Safari/537.36 EdgA/130.0"),
    ("chrome", "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/130.0 Safari/537.36"),
    ("firefox", "Mozilla/5.0 (X11; Linux x86_64; rv:132.0) Gecko/20100101 Firefox/132.0"),
    ("edge", "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/130.0 Safari/537.36 Edg/130.0"),
];

impl Portals {
    pub fn new(writer: Writer, overlay: gtk::Overlay) -> Portals {
        let rects: Rc<RefCell<HashMap<String, gtk::gdk::Rectangle>>> = Rc::default();
        // sem isto o WebKit pede a largura toda e o portal vaza para fora do nó
        let lookup = rects.clone();
        overlay.connect_get_child_position(move |_, child| {
            let name = child.widget_name();
            lookup.borrow().get(name.as_str()).copied()
        });
        Portals { wins: Rc::default(), writer, waits: Vec::new(), overlay, rects, js_out: Vec::new() }
    }

    /// Cria o navegador do portal na camada de cima, escondido até a página dizer onde.
    fn open(&mut self, id: &str, url: &str) {
        if self.wins.borrow().contains_key(id) {
            return;
        }
        let holder = gtk::Box::new(gtk::Orientation::Vertical, 0);
        holder.set_widget_name(&format!("portal-{id}"));
        self.rects.borrow_mut().insert(format!("portal-{id}"), gtk::gdk::Rectangle::new(0, 0, 400, 300));
        self.overlay.add_overlay(&holder);
        let url = if url.trim().is_empty() { "about:blank" } else { url };
        let writer = self.writer.clone();
        let key = id.to_string();
        let built = WebViewBuilder::new()
            .with_url(url)
            .with_devtools(true)
            .with_on_page_load_handler(move |ev, url| {
                if matches!(ev, wry::PageLoadEvent::Finished) {
                    let line = json!({ "id": 0, "method": "portal.url", "params": { "id": key, "url": url } }).to_string();
                    send_line(&writer, &line);
                }
            })
            .build_gtk(&holder);
        let webview = match built {
            Ok(v) => v,
            Err(e) => {
                eprintln!("regente-app: portal {id}: {e}");
                self.overlay.remove(&holder);
                return;
            }
        };
        holder.show_all();
        holder.hide();
        self.wins.borrow_mut().insert(id.to_string(), Win { holder, webview });
    }

    /// A página manda a lista dos portais visíveis com a posição de cada um (px da
    /// janela). Os que não estão na lista ficam escondidos (mas continuam vivos).
    pub fn place(&mut self, items: &[Value]) {
        let mut seen = Vec::new();
        for it in items {
            let id = it["id"].as_str().unwrap_or_default().to_string();
            if id.is_empty() {
                continue;
            }
            self.open(&id, it["url"].as_str().unwrap_or("about:blank"));
            let wins = self.wins.borrow();
            let Some(win) = wins.get(&id) else { continue };
            let n = |k: &str| it[k].as_f64().unwrap_or(0.0).round() as i32;
            let rect = gtk::gdk::Rectangle::new(n("x").max(0), n("y").max(0), n("w").max(40), n("h").max(40));
            let key = format!("portal-{id}");
            let changed = self.rects.borrow().get(&key) != Some(&rect);
            self.rects.borrow_mut().insert(key, rect);
            if !win.holder.is_visible() {
                win.holder.show();
            }
            if changed {
                win.holder.queue_resize();
            }
            seen.push(id);
        }
        for (id, win) in self.wins.borrow().iter() {
            if !seen.contains(id) {
                win.holder.hide();
            }
        }
    }

    fn ensure(&mut self, data: &Value) {
        let id = data["id"].as_str().unwrap_or_default().to_string();
        self.open(&id, data["url"].as_str().unwrap_or("about:blank"));
    }

    fn close(&mut self, id: &str) {
        if let Some(win) = self.wins.borrow_mut().remove(id) {
            self.overlay.remove(&win.holder);
        }
        self.rects.borrow_mut().remove(&format!("portal-{id}"));
    }

    pub fn handle_call(&mut self, call: &Value) {
        let id = call["call"].as_u64().unwrap_or(0);
        let op = call["op"].as_str().unwrap_or_default();
        let data = &call["args"];
        match op {
            "portal.open" => {
                self.ensure(data);
                reply(&self.writer, id, Ok(json!("ok")));
            }
            "portal.close" => {
                self.close(data["id"].as_str().unwrap_or_default());
                reply(&self.writer, id, Ok(json!("ok")));
            }
            "portal.op" => {
                self.ensure(data);
                let args: Vec<String> = data["args"].as_array().map(|a| a.iter().map(|v| v.as_str().map(String::from).unwrap_or_else(|| v.to_string())).collect()).unwrap_or_default();
                let r = self.op(id, data, data["op"].as_str().unwrap_or_default(), &args);
                if let Some(r) = r {
                    reply(&self.writer, id, r);
                }
            }
            other => reply(&self.writer, id, Err(format!("chamada desconhecida: {other}"))),
        }
    }

    /// `None` = a resposta vai sair depois (callback do JavaScript ou espera).
    fn op(&mut self, call: u64, data: &Value, op: &str, args: &[String]) -> Option<Result<Value, String>> {
        let pid = data["id"].as_str().unwrap_or_default().to_string();
        let wins = self.wins.borrow();
        let win = wins.get(&pid)?;
        match op {
            "navigate" | "edit" => {
                let url = data["url"].as_str().unwrap_or_default();
                if !(url.starts_with("http://") || url.starts_with("https://") || url.starts_with("file://") || url == "about:blank") {
                    return Some(Err(format!("URL inválida: {url}")));
                }
                return Some(win.webview.load_url(url).map(|_| json!({ "text": format!("navegando para {url}"), "url": url })).map_err(|e| e.to_string()));
            }
            "resize" => {
                // o portal ocupa o nó: muda o tamanho do nó no canvas
                let w: i32 = args.first().and_then(|v| v.parse().ok()).unwrap_or(1280);
                let h: i32 = args.get(1).and_then(|v| v.parse().ok()).unwrap_or(800);
                drop(wins);
                self.js_out.push(format!("window.__portalResize && window.__portalResize({}, {}, {});", serde_json::to_string(&pid).unwrap(), w.clamp(200, 3840), h.clamp(150, 2160)));
                return Some(Ok(json!(format!("viewport: {w}x{h} (no canvas; no mosaico e na colmeia o portal segue a célula)"))));
            }
            "ua" => {
                let wk = win.webview.webview();
                let Some(settings) = WebViewExt::settings(&wk) else { return Some(Err("sem acesso às configurações do WebKit".into())) };
                match args.first().map(String::as_str) {
                    None => {
                        let cur = settings.user_agent().map(|s| s.to_string()).unwrap_or_default();
                        return Some(Ok(json!(format!("atual: {cur}\npresets: {}, desktop", UA.iter().map(|(n, _)| *n).collect::<Vec<_>>().join(", ")))));
                    }
                    Some("desktop") => settings.set_user_agent(None),
                    Some(name) => match UA.iter().find(|(n, _)| *n == name) {
                        Some((_, ua)) => settings.set_user_agent(Some(ua)),
                        None => return Some(Err(format!("preset desconhecido: {name}"))),
                    },
                }
                wk.reload();
                return Some(Ok(json!("user agent trocado; recarregando")));
            }
            "screenshot" | "check" if op == "screenshot" || args.is_empty() => {
                let wk = win.webview.webview();
                let writer = self.writer.clone();
                let path = std::env::temp_dir().join(format!("regente-portal-{}.png", regente_core::model::now_ms()));
                wk.snapshot(webkit2gtk::SnapshotRegion::Visible, webkit2gtk::SnapshotOptions::NONE, None::<&gtk::gio::Cancellable>, move |res| {
                    let out = res.map_err(|e| e.to_string()).and_then(|surface| {
                        let img = gtk::cairo::ImageSurface::try_from(surface).map_err(|_| "a captura não veio como imagem".to_string())?;
                        let mut f = std::fs::File::create(&path).map_err(|e| e.to_string())?;
                        img.write_to_png(&mut f).map_err(|e| e.to_string())?;
                        Ok(json!(path.display().to_string()))
                    });
                    reply(&writer, call, out);
                });
                return None;
            }
            "wait" => {
                let target = match args.first() {
                    Some(t) => t.clone(),
                    None => return Some(Err("falta o alvo".into())),
                };
                let ms: u64 = args.get(1).and_then(|v| v.parse().ok()).unwrap_or(5000);
                drop(wins);
                self.waits.push(Wait {
                    call,
                    id: pid,
                    target,
                    deadline: Instant::now() + Duration::from_millis(ms.clamp(100, 120_000)),
                    next: Instant::now(),
                    busy: Rc::default(),
                    found: Rc::default(),
                });
                return None;
            }
            _ => {}
        }
        let expr = match op_js(op, args) {
            Ok(e) => e,
            Err(e) => return Some(Err(e)),
        };
        let writer = self.writer.clone();
        let wants_url = matches!(op, "info" | "click" | "key" | "back" | "forward" | "reload");
        let res = win.webview.evaluate_script_with_callback(&wrap(&expr), move |raw| {
            let out = decode(&raw).map(|text| {
                if op_is_info(&text) && wants_url {
                    let url = serde_json::from_str::<Value>(&text).ok().and_then(|v| v["url"].as_str().map(String::from));
                    json!({ "text": text, "url": url })
                } else {
                    json!({ "text": text })
                }
            });
            reply(&writer, call, out);
        });
        if let Err(e) = res {
            return Some(Err(e.to_string()));
        }
        None
    }

    /// Esperas do `portal wait`: confere de tempos em tempos se o alvo apareceu.
    pub fn tick(&mut self) {
        let now = Instant::now();
        let wins = self.wins.clone();
        let writer = self.writer.clone();
        self.waits.retain_mut(|w| {
            if let Some(r) = w.found.borrow_mut().take() {
                match r {
                    Ok(_) => {
                        reply(&writer, w.call, Ok(json!(format!("{} apareceu", w.target))));
                        return false;
                    }
                    Err(_) if now < w.deadline => {}
                    Err(e) => {
                        reply(&writer, w.call, Err(format!("{} não apareceu a tempo ({e})", w.target)));
                        return false;
                    }
                }
            }
            if now >= w.deadline && !*w.busy.borrow() {
                reply(&writer, w.call, Err(format!("{} não apareceu a tempo", w.target)));
                return false;
            }
            if now >= w.next && !*w.busy.borrow() {
                let Some(win) = wins.borrow().get(&w.id).map(|x| x.webview.clone_ref()) else {
                    reply(&writer, w.call, Err("o portal foi fechado".into()));
                    return false;
                };
                *w.busy.borrow_mut() = true;
                w.next = now + Duration::from_millis(200);
                let busy = w.busy.clone();
                let found = w.found.clone();
                let expr = format!("(__rgFind({}), 'ok')", js_str(&w.target));
                let _ = win.evaluate_script_with_callback(&wrap(&expr), move |raw| {
                    *found.borrow_mut() = Some(decode(&raw));
                    *busy.borrow_mut() = false;
                });
            }
            true
        });
    }
}

fn op_is_info(text: &str) -> bool {
    text.starts_with("{\"url\"")
}

trait CloneRef {
    fn clone_ref(&self) -> webkit2gtk::WebView;
}

impl CloneRef for wry::WebView {
    fn clone_ref(&self) -> webkit2gtk::WebView {
        self.webview()
    }
}

/// O WebView do WebKit também sabe rodar o script com callback.
trait EvalCb {
    fn evaluate_script_with_callback(&self, js: &str, cb: impl Fn(String) + 'static) -> Result<(), String>;
}

impl EvalCb for webkit2gtk::WebView {
    fn evaluate_script_with_callback(&self, js: &str, cb: impl Fn(String) + 'static) -> Result<(), String> {
        self.evaluate_javascript(js, None, None, None::<&gtk::gio::Cancellable>, move |res| {
            let text = match res {
                Ok(v) => v.to_json(0).map(|s| s.to_string()).unwrap_or_default(),
                Err(e) => serde_json::json!({ "ok": false, "e": e.to_string() }).to_string(),
            };
            cb(text);
        });
        Ok(())
    }
}
