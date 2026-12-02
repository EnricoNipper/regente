//! CLI do Regente. Com o nome `maestri` (o atalho que o daemon põe no PATH dos
//! terminais), aceita os mesmos comandos do Maestri que os roles e o
//! `montar-predio.sh` usam.

use std::collections::BTreeMap;
use std::os::unix::process::CommandExt;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use regente_core::paths;
use regente_core::proto::Client;
use serde_json::{json, Map, Value};

/// Flags que não levam valor.
const BOOL_FLAGS: &[&str] = &[
    "raw", "copy", "without-me", "no-git", "existing-branch", "copy-ground", "delete-branch", "keep-floor",
    "keep-branch", "keep-folder", "force", "none", "clear", "root", "restart", "json", "yes", "help",
];
/// Flags com valor opcional: (nome, valor quando ausente).
const OPTIONAL_FLAGS: &[(&str, &str)] = &[("stack", "Fichário"), ("maestro", "on")];

struct Args {
    pos: Vec<String>,
    flags: BTreeMap<String, String>,
}

impl Args {
    fn parse(raw: &[String]) -> Result<Args, String> {
        let mut pos = Vec::new();
        let mut flags = BTreeMap::new();
        let mut i = 0;
        while i < raw.len() {
            let a = &raw[i];
            if a == "--" {
                pos.extend(raw[i + 1..].iter().cloned());
                break;
            }
            if let Some(name) = a.strip_prefix("--").filter(|n| !n.is_empty()) {
                let (name, inline) = match name.split_once('=') {
                    Some((n, v)) => (n.to_string(), Some(v.to_string())),
                    None => (name.to_string(), None),
                };
                if let Some(v) = inline {
                    flags.insert(name, v);
                } else if BOOL_FLAGS.contains(&name.as_str()) {
                    flags.insert(name, "true".into());
                } else if let Some((_, default)) = OPTIONAL_FLAGS.iter().find(|(n, _)| *n == name) {
                    match raw.get(i + 1) {
                        Some(next) if !next.starts_with("--") && (name != "maestro" || matches!(next.as_str(), "on" | "off" | "true" | "false")) => {
                            flags.insert(name, next.clone());
                            i += 1;
                        }
                        _ => {
                            flags.insert(name, default.to_string());
                        }
                    }
                } else {
                    let v = raw.get(i + 1).ok_or_else(|| format!("--{name} precisa de um valor"))?;
                    flags.insert(name, v.clone());
                    i += 1;
                }
            } else if a == "-h" {
                flags.insert("help".into(), "true".into());
            } else {
                pos.push(a.clone());
            }
            i += 1;
        }
        Ok(Args { pos, flags })
    }
    fn p(&self, i: usize) -> Option<String> {
        self.pos.get(i).cloned()
    }
    fn need(&self, i: usize, what: &str) -> Result<String, String> {
        self.p(i).ok_or_else(|| format!("falta {what}"))
    }
    fn f(&self, k: &str) -> Option<String> {
        self.flags.get(k).cloned()
    }
    fn has(&self, k: &str) -> bool {
        self.flags.contains_key(k)
    }
    /// Copia flags para o JSON (troca `-` por `_`).
    fn put(&self, obj: &mut Map<String, Value>, keys: &[&str]) {
        for k in keys {
            if let Some(v) = self.flags.get(*k) {
                let key = k.replace('-', "_");
                let val = if BOOL_FLAGS.contains(k) { json!(v == "true") } else { json!(v) };
                obj.insert(key, val);
            }
        }
    }
}

fn prog() -> String {
    std::env::args()
        .next()
        .and_then(|a| std::path::Path::new(&a).file_name().map(|s| s.to_string_lossy().to_string()))
        .unwrap_or_else(|| "regente".into())
}

fn main() {
    let raw: Vec<String> = std::env::args().skip(1).collect();
    // um executável só: o mesmo arquivo é a janela, o daemon e a CLI
    if prog() != "maestri" {
        let gui_flags = raw.iter().all(|a| a == "--maximized" || a.starts_with("--open="));
        let in_terminal = std::env::var_os("REGENTE_TERMINAL_ID").is_some();
        match raw.first().map(String::as_str) {
            // sem argumentos (clique duplo no arquivo, atalho do menu): abre a janela
            None if !in_terminal => return regente_app::run(),
            Some(_) if gui_flags && !in_terminal => return regente_app::run(),
            Some("app") => return regente_app::run(),
            Some("daemon") if raw.get(1).map(String::as_str) == Some("run") => return regented::run(),
            _ => {}
        }
    }
    let code = match run(&raw) {
        Ok(out) => {
            if !out.is_empty() {
                println!("{out}");
            }
            0
        }
        Err(e) => {
            eprintln!("{}: error: {e}", prog());
            1
        }
    };
    std::process::exit(code);
}

/// Este executável (num AppImage, o arquivo `.AppImage`, que continua existindo
/// depois que a janela fecha).
fn self_exe() -> std::path::PathBuf {
    std::env::var_os("APPIMAGE")
        .map(std::path::PathBuf::from)
        .filter(|p| p.exists())
        .or_else(|| std::env::current_exe().ok())
        .unwrap_or_else(|| "regente".into())
}

/// Conecta; sobe o daemon se ele não estiver rodando.
fn connect() -> Result<Client, String> {
    if let Ok(c) = Client::connect() {
        return Ok(c);
    }
    if std::env::var("REGENTE_TERMINAL_ID").is_ok() {
        return Err("o daemon do Regente não está respondendo (rode `regente debug`)".into());
    }
    start_daemon()?;
    Client::connect().map_err(|e| format!("não consegui falar com o daemon: {e}"))
}

fn start_daemon() -> Result<(), String> {
    let log_dir = paths::data_dir();
    let _ = std::fs::create_dir_all(&log_dir);
    let log = std::fs::OpenOptions::new().create(true).append(true).open(log_dir.join("regented.log")).map_err(|e| e.to_string())?;
    let err = log.try_clone().map_err(|e| e.to_string())?;
    Command::new(self_exe())
        .args(["daemon", "run"])
        .stdin(Stdio::null())
        .stdout(log)
        .stderr(err)
        .process_group(0)
        .spawn()
        .map_err(|e| format!("não consegui iniciar o daemon: {e}"))?;
    let t0 = Instant::now();
    while t0.elapsed() < Duration::from_secs(5) {
        if Client::connect().is_ok() {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(80));
    }
    Err("o daemon não subiu (veja ~/.local/share/regente/regented.log)".into())
}

fn call(method: &str, params: Value, timeout: Duration) -> Result<String, String> {
    let mut c = connect()?;
    c.set_timeout(Some(timeout));
    let v = c.call(method, params)?;
    Ok(render(&v))
}

fn render(v: &Value) -> String {
    match v {
        Value::Null => String::new(),
        Value::Object(m) if m.contains_key("text") => m["text"].as_str().unwrap_or_default().to_string(),
        Value::String(s) => s.clone(),
        other => serde_json::to_string_pretty(other).unwrap_or_default(),
    }
}

fn obj(pairs: &[(&str, Option<String>)]) -> Map<String, Value> {
    let mut m = Map::new();
    for (k, v) in pairs {
        if let Some(v) = v {
            m.insert(k.to_string(), json!(v));
        }
    }
    m
}

const T_SHORT: Duration = Duration::from_secs(60);

fn run(raw: &[String]) -> Result<String, String> {
    let Some(cmd) = raw.first().map(String::as_str) else {
        return Ok(help(None));
    };
    let a = Args::parse(&raw[1..])?;
    if a.has("help") || cmd == "help" || cmd == "--help" || cmd == "-h" {
        return Ok(help(if cmd == "help" { a.p(0) } else { Some(cmd.to_string()) }.as_deref()));
    }
    match cmd {
        "--version" | "version" => Ok(format!("regente {}", env!("CARGO_PKG_VERSION"))),
        "list" => call("list", json!({}), T_SHORT),
        "debug" => match connect() {
            Ok(mut c) => {
                c.set_timeout(Some(T_SHORT));
                c.call("debug", json!({})).map(|v| render(&v))
            }
            Err(e) => Ok(format!(
                "daemon: não responde ({e})\nsocket: {}\nREGENTE_TERMINAL_ID: {}\nlog: {}",
                paths::socket_path().display(),
                std::env::var("REGENTE_TERMINAL_ID").unwrap_or_else(|_| "(fora de um terminal do Regente)".into()),
                paths::data_dir().join("regented.log").display()
            )),
        },
        "notify" => call("notify", json!({ "message": a.need(0, "a mensagem")? }), T_SHORT),
        "ask" => {
            let timeout: u64 = a.f("timeout").and_then(|t| t.parse().ok()).unwrap_or(600);
            let wait = Duration::from_secs(timeout + 60);
            if let Some(batch) = a.f("batch") {
                return call("ask", json!({ "batch": batch, "timeout": timeout }), wait);
            }
            let target = a.need(0, "o nome do agente")?;
            let prompt = match (a.f("raw"), a.p(1)) {
                (Some(_), Some(p)) => p,
                (Some(_), None) => return Err("--raw precisa do texto: ask \"Nome\" --raw \"2\\n\"".into()),
                (None, Some(p)) => p,
                (None, None) => return Err("falta o prompt".into()),
            };
            // `ask "X" --raw "2\n"`: o texto pode vir como valor do --raw
            let (prompt, raw_mode) = match a.flags.get("raw") {
                Some(v) if v != "true" => (v.clone(), true),
                Some(_) => (prompt, true),
                None => (prompt, false),
            };
            call("ask", json!({ "target": target, "prompt": prompt, "raw": raw_mode, "timeout": timeout }), wait)
        }
        "check" => call("check", json!({ "target": a.need(0, "o nome do agente")? }), T_SHORT),
        "recruit" => {
            let mut m = obj(&[("name", a.p(0))]);
            a.put(&mut m, &["preset", "role", "floor", "workspace", "command", "dir", "color", "replace", "size", "pin", "maestro"]);
            if let Some(b) = a.f("band") {
                return Err(format!("bands ainda não existem no Regente (--band {b}); use connect para ligar o time"));
            }
            if a.f("replace").is_none() && a.p(0).is_none() {
                return Err("dê um nome ao recruta: recruit \"Nome\" --role ...".into());
            }
            call("recruit", Value::Object(m), T_SHORT)
        }
        "dismiss" => call("dismiss", json!({ "target": a.need(0, "o nome")? }), T_SHORT),
        "connect" => call("connect", json!({ "a": a.need(0, "a primeira ponta")?, "b": a.need(1, "a segunda ponta")? }), T_SHORT),
        "arrange" => {
            let mut m = obj(&[("target", a.p(0))]);
            a.put(&mut m, &["name", "color", "maestro"]);
            if let Some(i) = a.f("icon") {
                eprintln!("aviso: --icon {i} ignorado (o Regente usa cores)");
            }
            call("arrange", Value::Object(m), T_SHORT)
        }
        "note" => note(&a),
        "portal" => portal(&a),
        "role" => role(&a),
        "preset" => preset(&a),
        "floor" => floor(&a),
        "workspace" => workspace(&a),
        "partitura" => {
            // partituras do Maestri = fluxos fixos do Regente
            match a.p(0).as_deref() {
                Some("list") | None => call("flow", json!({ "action": "list" }), T_SHORT),
                Some("insert") => {
                    let mut m = obj(&[("action", Some("run".into())), ("name", a.p(1))]);
                    m.insert("params".into(), json!({}));
                    call("flow", Value::Object(m), Duration::from_secs(120))
                }
                Some(other) => Err(format!("partitura {other}: no Regente, use `regente flow` (save, show, delete)")),
            }
        }
        "band" => Err("bands ainda não existem no Regente; use `connect` para ligar agentes".into()),
        "say" | "recall" => Err("o Maestri Chat não existe no Regente".into()),

        // ---------- só do Regente ----------
        "view" | "modo" => {
            let mut m = obj(&[("mode", Some(a.need(0, "o modo (canvas, mosaico ou colmeia)")?))]);
            a.put(&mut m, &["floor", "workspace"]);
            call("view", Value::Object(m), T_SHORT)
        }
        "area" | "areas" => {
            let mut m = obj(&[("preset", Some(a.need(0, "o preset (foco-esquerda, foco-topo, dois-focos, dois-focos-topo, quatro-focos, so-mosaico, foco-centro, so-colmeia)")?))]);
            a.put(&mut m, &["floor", "workspace", "mode"]);
            call("area", Value::Object(m), T_SHORT)
        }
        "pin" | "fixar" => {
            let area = a.f("area").or(a.p(1)).unwrap_or_else(|| "1".into());
            call("pin", json!({ "target": a.need(0, "o terminal")?, "area": area }), T_SHORT)
        }
        "unpin" => call("unpin", json!({ "target": a.need(0, "o terminal")? }), T_SHORT),
        "swap" => call("swap", json!({ "a": a.need(0, "o terminal A")?, "b": a.need(1, "o terminal B")? }), T_SHORT),
        "focus" => call("focus", json!({ "target": a.need(0, "o terminal")? }), T_SHORT),
        "stats" => {
            let mut m = Map::new();
            a.put(&mut m, &["floor", "workspace", "log"]);
            call("stats", Value::Object(m), T_SHORT)
        }
        "new" | "term" | "terminal" => {
            let mut m = obj(&[("name", a.p(0))]);
            a.put(&mut m, &["preset", "role", "floor", "workspace", "command", "dir", "color", "size", "pin", "maestro"]);
            let v = connect()?.call("term.create", Value::Object(m))?;
            Ok(format!("terminal criado ({})", v["id"].as_str().unwrap_or("?")))
        }
        "flow" | "fluxo" => flow(&a),
        "settings" => {
            let mut m = Map::new();
            a.put(&mut m, &["theme"]);
            if let Some(v) = a.f("stats-log") {
                m.insert("stats_log".into(), json!(v));
            }
            call("settings.set", Value::Object(m), T_SHORT)
        }
        "open" | "app" => {
            Command::new(self_exe()).arg("app").stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).process_group(0).spawn().map_err(|e| format!("não consegui abrir o app: {e}"))?;
            Ok("abrindo o Regente…".into())
        }
        "daemon" => match a.p(0).as_deref() {
            Some("start") | None => {
                if Client::connect().is_ok() {
                    return Ok("o daemon já está rodando".into());
                }
                start_daemon()?;
                Ok("daemon iniciado".into())
            }
            Some("status") => Ok(match Client::connect() {
                Ok(mut c) => render(&c.call("debug", json!({}))?),
                Err(_) => "parado".into(),
            }),
            Some("stop") => {
                let mut c = Client::connect().map_err(|_| "o daemon não está rodando".to_string())?;
                let pid = c.call("debug", json!({}))?.get("text").and_then(Value::as_str).and_then(|t| t.lines().find_map(|l| l.strip_prefix("daemon pid: ")).and_then(|r| r.split(' ').next()).and_then(|p| p.parse::<i32>().ok())).ok_or("não achei o pid do daemon")?;
                Command::new("kill").arg(pid.to_string()).status().map_err(|e| e.to_string())?;
                Ok(format!("daemon parado (pid {pid}); os terminais foram encerrados"))
            }
            Some(o) => Err(format!("daemon {o}? use start, status, stop ou run")),
        },
        other => Err(format!("comando desconhecido: {other}. Rode `{} help`.", prog())),
    }
}

fn note(a: &Args) -> Result<String, String> {
    let action = a.need(0, "a ação (create, import, read, write, edit, delete, stack, unstack)")?;
    let mut m = obj(&[("action", Some(action.clone()))]);
    match action.as_str() {
        "create" => {
            if let Some(c) = a.p(1) {
                m.insert("content".into(), json!(c));
            }
            a.put(&mut m, &["name", "stack", "color"]);
        }
        "import" => {
            m.insert("file".into(), json!(a.need(1, "o arquivo")?));
            a.put(&mut m, &["copy", "name"]);
        }
        "read" => {
            m.insert("name".into(), json!(a.need(1, "o nome da nota")?));
            if let Some(o) = a.p(2) {
                m.insert("offset".into(), json!(o.parse::<u64>().map_err(|_| "offset precisa ser número")?));
            }
            if let Some(l) = a.p(3) {
                m.insert("limit".into(), json!(l.parse::<u64>().map_err(|_| "limit precisa ser número")?));
            }
        }
        "write" => {
            m.insert("name".into(), json!(a.need(1, "o nome da nota")?));
            m.insert("content".into(), json!(a.need(2, "o conteúdo")?));
        }
        "edit" => {
            m.insert("name".into(), json!(a.need(1, "o nome da nota")?));
            m.insert("old".into(), json!(a.need(2, "o texto antigo")?));
            m.insert("new".into(), json!(a.p(3).unwrap_or_default()));
        }
        "delete" => {
            if let Some(st) = a.f("stack") {
                m.insert("stack".into(), json!(st));
            } else {
                m.insert("name".into(), json!(a.need(1, "o nome da nota")?));
            }
        }
        "stack" => {
            m.insert("name".into(), json!(a.need(1, "o nome da nota")?));
            m.insert("stack".into(), json!(a.p(2).unwrap_or_else(|| "Fichário".into())));
        }
        "unstack" => {
            m.insert("name".into(), json!(a.need(1, "o nome da nota")?));
        }
        other => return Err(format!("note {other}?")),
    }
    call("note", Value::Object(m), T_SHORT)
}

fn portal(a: &Args) -> Result<String, String> {
    let action = a.need(0, "a ação")?;
    let mut m = obj(&[("action", Some(action.clone()))]);
    match action.as_str() {
        "create" => {
            m.insert("url".into(), json!(a.need(1, "a URL")?));
            if let Some(n) = a.p(2) {
                m.insert("name".into(), json!(n));
            }
            a.put(&mut m, &["size", "floor"]);
            if a.f("simulator").is_some() {
                return Err("portais de Android não existem no Regente".into());
            }
        }
        "devices" | "tap" | "swipe" | "button" | "home" | "lock" | "launch" | "terminate" | "a11y" => {
            return Err("portais de Android não existem no Regente".into());
        }
        _ => {
            m.insert("name".into(), json!(a.need(1, "o nome do portal")?));
            if let Some(u) = a.f("url") {
                m.insert("url".into(), json!(u));
            }
            if action == "navigate" {
                m.insert("url".into(), json!(a.need(2, "a URL")?));
            }
            m.insert("args".into(), json!(a.pos.iter().skip(2).cloned().collect::<Vec<_>>()));
            if let Some(t) = a.f("timeout") {
                m.insert("timeout".into(), json!(t.parse::<u64>().unwrap_or(30)));
            }
        }
    }
    call("portal", Value::Object(m), Duration::from_secs(330))
}

fn role(a: &Args) -> Result<String, String> {
    let action = a.p(0).unwrap_or_else(|| "list".into());
    let mut m = obj(&[("action", Some(action.clone()))]);
    match action.as_str() {
        "list" => {}
        "show" | "delete" => {
            m.insert("name".into(), json!(a.need(1, "o nome do role")?));
        }
        "create" => {
            m.insert("name".into(), json!(a.need(1, "o nome do role")?));
            m.insert("prompt".into(), json!(a.need(2, "o prompt")?));
            a.put(&mut m, &["scope", "color"]);
        }
        "edit" => {
            m.insert("name".into(), json!(a.need(1, "o nome do role")?));
            if let (Some(o), Some(n)) = (a.p(2), a.p(3)) {
                m.insert("old".into(), json!(o));
                m.insert("new".into(), json!(n));
            } else if a.f("scope").is_none() && a.f("rename").is_none() && a.f("color").is_none() {
                return Err("role edit \"Nome\" \"texto antigo\" \"texto novo\" (ou --scope)".into());
            }
            a.put(&mut m, &["scope", "rename", "color", "restart"]);
        }
        "write" => {
            m.insert("name".into(), json!(a.need(1, "o nome do role")?));
            m.insert("prompt".into(), json!(a.need(2, "o prompt novo")?));
            a.put(&mut m, &["scope", "restart"]);
        }
        "assign" => {
            m.insert("target".into(), json!(a.need(1, "o recruta")?));
            if !a.has("none") {
                m.insert("name".into(), json!(a.need(2, "o role (ou --none)")?));
            }
            a.put(&mut m, &["none"]);
        }
        other => return Err(format!("role {other}?")),
    }
    call("role", Value::Object(m), T_SHORT)
}

fn preset(a: &Args) -> Result<String, String> {
    let action = a.p(0).unwrap_or_else(|| "list".into());
    let mut m = obj(&[("action", Some(action.clone())), ("name", a.p(1))]);
    a.put(&mut m, &["command", "color", "maestro", "quick-start", "recruitable"]);
    if let Some(n) = a.f("name") {
        m.insert("rename".into(), json!(n));
    }
    if let Some(acc) = a.f("account") {
        eprintln!("aviso: --account {acc} ignorado (contas ainda não existem no Regente)");
    }
    call("preset", Value::Object(m), T_SHORT)
}

fn floor(a: &Args) -> Result<String, String> {
    let action = a.p(0).unwrap_or_else(|| "list".into());
    let mut m = obj(&[("action", Some(action.clone()))]);
    match action.as_str() {
        "list" | "unload" => {
            if let Some(n) = a.p(1) {
                m.insert("name".into(), json!(n));
            }
        }
        "create" => {
            m.insert("name".into(), json!(a.need(1, "o nome do andar")?));
            if a.f("pull-request").is_some() {
                return Err("--pull-request ainda não existe no Regente; crie com --existing-branch".into());
            }
            a.put(&mut m, &["from", "branch", "existing-branch", "no-git", "dir", "copy-ground", "workspace"]);
        }
        "status" => {
            if let Some(t) = a.p(1) {
                m.insert("text".into(), json!(t));
            }
            a.put(&mut m, &["state", "progress", "floor", "clear"]);
        }
        "land" => {
            m.insert("name".into(), json!(a.need(1, "o andar")?));
            a.put(&mut m, &["into", "delete-branch", "keep-floor"]);
        }
        "delete" => {
            m.insert("name".into(), json!(a.need(1, "o andar")?));
            a.put(&mut m, &["keep-branch", "keep-folder", "force"]);
        }
        "rename" => {
            m.insert("name".into(), json!(a.need(1, "o andar")?));
            m.insert("new".into(), json!(a.need(2, "o nome novo")?));
        }
        "set-dir" => {
            m.insert("name".into(), json!(a.need(1, "o andar")?));
            m.insert("dir".into(), json!(a.need(2, "a pasta")?));
        }
        other => return Err(format!("floor {other}?")),
    }
    a.put(&mut m, &["workspace"]);
    call("floor", Value::Object(m), Duration::from_secs(120))
}

fn workspace(a: &Args) -> Result<String, String> {
    let action = a.p(0).unwrap_or_else(|| "list".into());
    let mut m = obj(&[("action", Some(action.clone()))]);
    match action.as_str() {
        "list" => {}
        "create" => {
            m.insert("name".into(), json!(a.need(1, "o nome")?));
            m.insert("dir".into(), json!(a.f("dir").ok_or("falta --dir")?));
            a.put(&mut m, &["from"]);
        }
        "rename" => {
            m.insert("name".into(), json!(a.need(1, "o nome atual")?));
            m.insert("new".into(), json!(a.need(2, "o nome novo")?));
        }
        "unload" | "delete" => {
            m.insert("name".into(), json!(a.need(1, "o nome")?));
        }
        "move" => return Err("grupos e pastas da barra lateral ainda não existem no Regente".into()),
        other => return Err(format!("workspace {other}?")),
    }
    call("workspace", Value::Object(m), T_SHORT)
}

fn flow(a: &Args) -> Result<String, String> {
    let action = a.p(0).unwrap_or_else(|| "list".into());
    let mut m = obj(&[("action", Some(action.clone()))]);
    match action.as_str() {
        "list" => {}
        "show" | "delete" | "validate" => {
            m.insert("name".into(), json!(a.need(1, "o nome do fluxo")?));
        }
        "save" => {
            let file = a.need(1, "o arquivo YAML")?;
            let content = std::fs::read_to_string(&file).map_err(|e| format!("{file}: {e}"))?;
            m.insert("content".into(), json!(content));
        }
        "run" => {
            m.insert("name".into(), json!(a.need(1, "o nome do fluxo")?));
            // todas as outras flags viram parâmetros: --task_dir X
            let params: Map<String, Value> = a.flags.iter().map(|(k, v)| (k.clone(), json!(v))).collect();
            m.insert("params".into(), Value::Object(params));
        }
        other => return Err(format!("flow {other}? use list, show, run, save, validate ou delete")),
    }
    call("flow", Value::Object(m), Duration::from_secs(180))
}

fn help(cmd: Option<&str>) -> String {
    let p = prog();
    match cmd {
        Some("ask") => format!(
            "{p} ask \"Nome\" \"prompt\" [--timeout 600]\n  Manda o prompt e espera o agente terminar (ou responder com ask back).\n{p} ask \"Nome\" --raw \"2\\n\"\n  Texto cru: \\n Enter, \\t Tab, \\e ESC, \\xNN byte.\n{p} ask --batch '{{\"A\": \"prompt\", \"B\": \"prompt\"}}'\n  Vários em paralelo; devolve um JSON [{{name, output}}]."
        ),
        Some("recruit") => format!(
            "{p} recruit \"Nome\" [--preset P] [--role R] [--floor F] [--workspace W] [--command C] [--dir D] [--color C] [--size 2x1|normal] [--pin 1]\n{p} recruit [\"Nome novo\"] --replace \"Antigo\" [--preset P] [--role R] [--command C] [--dir D]\n  (só o Maestro) Cria um terminal ligado a você; --replace troca o agente no lugar."
        ),
        Some("flow") => format!(
            "{p} flow list\n{p} flow show NOME\n{p} flow run NOME [--param valor ...]\n{p} flow save arquivo.yaml\n{p} flow validate NOME\n{p} flow delete NOME\n  Fluxos ficam em {}.",
            paths::pretty(&paths::flows_dir())
        ),
        Some("floor") => format!(
            "{p} floor list\n{p} floor create \"Nome\" [--branch B] [--existing-branch] [--from PASTA] [--no-git] [--dir PASTA] [--copy-ground]\n{p} floor status [\"texto\"] [--state working|blocked|review|done] [--progress 2/5] [--floor F] [--clear]\n{p} floor land \"Nome\" [--into BRANCH] [--delete-branch] [--keep-floor]\n{p} floor delete \"Nome\" [--keep-branch] [--keep-folder] [--force]\n{p} floor rename \"Nome\" \"Novo\" · set-dir \"Nome\" PASTA · unload \"Nome\""
        ),
        Some("note") => format!(
            "{p} note create [\"conteúdo\"] [--name N] [--stack [F]] [--color C]\n{p} note import arquivo.md [--copy]\n{p} note read \"Nota\" [offset] [limit]\n{p} note write \"Nota\" \"conteúdo\"\n{p} note edit \"Nota\" \"antigo\" \"novo\"\n{p} note stack \"Nota\" [\"F\"] · unstack \"Nota\"\n{p} note delete \"Nota\" | --stack \"F\""
        ),
        Some("portal") => format!(
            "{p} portal create URL [\"Nome\"] [--size WxH]\n{p} portal navigate|back|forward|reload|info|html|snapshot|screenshot \"Portal\" ...\n{p} portal click|fill|type|key|focus|hover|select|check|uncheck|clear|selectall|text|scrollintoview|wait \"Portal\" ALVO ...\n{p} portal scroll \"Portal\" down 300 [ALVO]\n{p} portal evaluate \"Portal\" \"js\" · resize \"Portal\" W H · logs-start/logs \"Portal\"\n{p} portal edit \"Portal\" --url URL · close \"Portal\"\n  ALVO: @e3 (do snapshot), seletor CSS ou x,y."
        ),
        _ => format!(
            "Regente: seus agentes em canvas, mosaico ou colmeia.\n\nCompatível com o Maestri:\n  {p} list · check \"Nome\" · notify \"msg\" · debug\n  {p} ask \"Nome\" \"prompt\" · ask --batch JSON · ask \"Nome\" --raw \"2\\n\"\n  {p} recruit \"Nome\" [--preset --role --floor --workspace --dir --command] · dismiss \"Nome\" · connect A B\n  {p} arrange [\"Nome\"] [--name N] [--color C]\n  {p} note ... · portal ... · role list|show|create|edit|write|delete|assign\n  {p} preset list|show|create|set|delete · floor ... · workspace list|create|rename|unload\n  {p} partitura list|insert (= fluxos)\n\nSó do Regente:\n  {p} view canvas|mosaico|colmeia [--floor F]\n  {p} area foco-esquerda|foco-topo|dois-focos|dois-focos-topo|quatro-focos|so-mosaico|foco-centro|so-colmeia\n  {p} pin \"Terminal\" [--area 1|2|3|4] · unpin \"Terminal\" · swap A B · focus \"Terminal\"\n  {p} new \"Nome\" [--preset P] [--role R] [--size 2x1] [--pin 1] [--dir D]\n  {p} flow list|show|run|save|validate|delete\n  {p} stats [--log on|off]\n  {p} settings --theme dark|light|auto [--stats-log on|off]\n  {p} open · app · daemon start|status|stop|run\n\n`{p} help COMANDO` mostra detalhes de ask, recruit, flow, floor, note e portal."
        ),
    }
}
