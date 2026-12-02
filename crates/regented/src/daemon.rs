//! Estado vivo do daemon: o modelo persistido, as sessões de terminal, os clientes
//! conectados ao socket e as esperas do `ask` e das chamadas à interface.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use base64::Engine;
use regente_core::model::*;
use regente_core::paths;
use serde_json::{json, Value};

use crate::session::{self, Session, Spawn};

pub type Hub = Arc<Mutex<Daemon>>;

/// Resposta que outra thread vai preencher (ask back, chamadas à interface).
#[derive(Default)]
pub struct Slot {
    pub value: Mutex<Option<Result<Value, String>>>,
    pub cond: Condvar,
}

impl Slot {
    pub fn fill(&self, v: Result<Value, String>) {
        let mut g = self.value.lock().unwrap();
        if g.is_none() {
            *g = Some(v);
        }
        self.cond.notify_all();
    }
    pub fn wait(&self, timeout: Duration) -> Option<Result<Value, String>> {
        let g = self.value.lock().unwrap();
        let (mut g, _) = self.cond.wait_timeout_while(g, timeout, |v| v.is_none()).unwrap();
        g.take()
    }
    pub fn peek_filled(&self) -> bool {
        self.value.lock().unwrap().is_some()
    }
    pub fn take(&self) -> Option<Result<Value, String>> {
        self.value.lock().unwrap().take()
    }
}

pub struct PendingAsk {
    /// Terminal que está esperando (quem fez o `ask`).
    pub asker: String,
    /// Terminal que vai responder.
    pub target: String,
    pub slot: Arc<Slot>,
}

pub struct ClientHandle {
    pub tx: Sender<String>,
    pub subscribed: bool,
    pub ui: bool,
}

pub struct Daemon {
    pub state: State,
    pub sessions: HashMap<String, Session>,
    pub clients: HashMap<u64, ClientHandle>,
    pub pending_asks: Vec<PendingAsk>,
    pub ui_calls: HashMap<u64, Arc<Slot>>,
    pub next_ui_call: u64,
    pub cli_path: PathBuf,
    pub dirty: bool,
    pub last_status: Value,
    pub started: Instant,
}

impl Daemon {
    pub fn load() -> Daemon {
        let state = match std::fs::read_to_string(paths::state_file()) {
            Ok(text) => match serde_json::from_str::<State>(&text) {
                Ok(mut s) => {
                    s.normalize();
                    s
                }
                Err(e) => {
                    // não sobrescreve um arquivo que não conseguimos ler
                    let bad = paths::state_file().with_extension(format!("json.invalido-{}", now_ms()));
                    let _ = std::fs::copy(paths::state_file(), &bad);
                    eprintln!("regented: state.json inválido ({e}); cópia em {}", bad.display());
                    State::default()
                }
            },
            Err(_) => State::default(),
        };
        Daemon {
            state,
            sessions: HashMap::new(),
            clients: HashMap::new(),
            pending_asks: Vec::new(),
            ui_calls: HashMap::new(),
            next_ui_call: 1,
            cli_path: find_cli(),
            dirty: true,
            last_status: Value::Null,
            started: Instant::now(),
        }
    }

    pub fn save(&mut self) {
        if !self.dirty {
            return;
        }
        let path = paths::state_file();
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let tmp = path.with_extension("json.tmp");
        match serde_json::to_string_pretty(&self.state) {
            Ok(text) => {
                if std::fs::write(&tmp, text).and_then(|_| std::fs::rename(&tmp, &path)).is_ok() {
                    self.dirty = false;
                }
            }
            Err(e) => eprintln!("regented: não consegui salvar o estado: {e}"),
        }
    }

    /// Marca para salvar e avisa a interface.
    pub fn changed(&mut self) {
        self.dirty = true;
        let snapshot = self.snapshot();
        self.broadcast("state", snapshot);
    }

    pub fn broadcast(&mut self, event: &str, data: Value) {
        let line = json!({ "event": event, "data": data }).to_string() + "\n";
        self.clients.retain(|_, c| !c.subscribed || c.tx.send(line.clone()).is_ok());
    }

    pub fn ui_connected(&self) -> bool {
        self.clients.values().any(|c| c.ui)
    }

    /// Estado de cada terminal para a interface e para o `list`.
    pub fn status_of(&self, id: &str) -> &'static str {
        match self.sessions.get(id) {
            None => "parado",
            Some(s) if !s.alive => "encerrado",
            Some(s) if s.attention => "atencao",
            Some(s) if s.last_output.elapsed() < Duration::from_millis(2500) && s.started.elapsed() > Duration::from_secs(2) => "trabalhando",
            Some(_) => "ocioso",
        }
    }

    pub fn runtime(&self) -> Value {
        let mut terms = serde_json::Map::new();
        for ws in &self.state.workspaces {
            for f in &ws.floors {
                for t in &f.terminals {
                    let s = self.sessions.get(&t.id);
                    terms.insert(
                        t.id.clone(),
                        json!({
                            "status": self.status_of(&t.id),
                            "cols": s.map(|s| s.cols),
                            "rows": s.map(|s| s.rows),
                            "exit": s.and_then(|s| s.exit_code),
                        }),
                    );
                }
            }
        }
        Value::Object(terms)
    }

    pub fn snapshot(&self) -> Value {
        json!({ "state": self.state, "runtime": self.runtime(), "ui": self.ui_connected() })
    }

    pub fn log_stat(&self, kind: &str, data: Value) {
        if !self.state.stats_log {
            return;
        }
        use std::io::Write;
        let path = paths::stats_file();
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
            let _ = writeln!(f, "{}", json!({ "at": now_ms(), "kind": kind, "data": data }));
        }
    }

    // ---------- sessões ----------

    /// Sobe o processo do terminal se ainda não estiver rodando.
    pub fn ensure_session(&mut self, hub: &Hub, id: &str) -> Result<(), String> {
        if self.sessions.get(id).map(|s| s.alive).unwrap_or(false) {
            return Ok(());
        }
        let r = self.state.find_terminal(id).ok_or("terminal não existe")?;
        let t = self.state.terminal(&r).clone();
        let ws_id = self.state.workspaces[r.ws].id.clone();
        let project = paths::expand(&t.dir);
        if !project.is_dir() {
            return Err(format!("a pasta do terminal não existe: {}", t.dir));
        }
        let cwd = match &t.role {
            Some(role) => match self.state.role(role, Some(&ws_id)).cloned() {
                Some(role) => write_role_files(&project, &role)?,
                None => project.clone(),
            },
            None => project.clone(),
        };
        let (cols, rows) = self.sessions.get(id).map(|s| (s.cols, s.rows)).unwrap_or((120, 32));
        let mut env = vec![
            ("REGENTE_TERMINAL_ID".to_string(), t.id.clone()),
            ("REGENTE_TERMINAL_NAME".to_string(), t.name.clone()),
            ("REGENTE_SOCKET".to_string(), paths::socket_path().display().to_string()),
            ("MAESTRI_CLI".to_string(), self.cli_path.display().to_string()),
        ];
        if let Ok(home) = std::env::var("REGENTE_HOME") {
            env.push(("REGENTE_HOME".into(), home));
        }
        let path = std::env::var("PATH").unwrap_or_default();
        env.push(("PATH".into(), format!("{}:{path}", paths::shim_dir().display())));
        env.push(("REGENTE_SHIM".into(), paths::shim_dir().display().to_string()));
        let hub_out = hub.clone();
        let id_out = id.to_string();
        let hub_exit = hub.clone();
        let id_exit = id.to_string();
        let session = session::spawn(
            Spawn { command: &t.command, cwd: &cwd, env, cols, rows },
            move |bytes| {
                let mut d = hub_out.lock().unwrap();
                let mut question = false;
                let mut seq = 0;
                if let Some(s) = d.sessions.get_mut(&id_out) {
                    s.push_output(bytes);
                    seq = s.seq;
                    question = !s.attention && session::looks_like_question(&s.screen_text());
                    if question {
                        s.attention = true;
                    }
                }
                let b64 = base64::engine::general_purpose::STANDARD.encode(bytes);
                d.broadcast("output", json!({ "id": id_out, "b64": b64, "seq": seq }));
                if question {
                    d.broadcast("attention", json!({ "id": id_out }));
                }
            },
            move |_| {
                let mut d = hub_exit.lock().unwrap();
                if let Some(s) = d.sessions.get_mut(&id_exit) {
                    s.alive = false;
                    s.exit_code = s.child.try_wait().ok().flatten().map(|st| st.exit_code());
                }
                let code = d.sessions.get(&id_exit).and_then(|s| s.exit_code);
                d.broadcast("exit", json!({ "id": id_exit, "code": code }));
            },
        )?;
        self.sessions.insert(id.to_string(), session);
        Ok(())
    }

    pub fn kill_session(&mut self, id: &str) {
        if let Some(mut s) = self.sessions.remove(id) {
            s.kill();
        }
    }

    pub fn restart_session(&mut self, hub: &Hub, id: &str) -> Result<(), String> {
        let size = self.sessions.get(id).map(|s| (s.cols, s.rows));
        self.kill_session(id);
        self.ensure_session(hub, id)?;
        if let (Some((c, r)), Some(s)) = (size, self.sessions.get_mut(id)) {
            s.resize(c, r);
        }
        self.broadcast("restart", json!({ "id": id }));
        Ok(())
    }

    pub fn scrollback_b64(&self, id: &str) -> String {
        self.sessions
            .get(id)
            .map(|s| base64::engine::general_purpose::STANDARD.encode(&s.scrollback))
            .unwrap_or_default()
    }

    // ---------- chamadas à interface (portais) ----------

    pub fn ui_call(hub: &Hub, op: &str, args: Value, timeout: Duration) -> Result<Value, String> {
        let (id, slot) = {
            let mut d = hub.lock().unwrap();
            if !d.ui_connected() {
                return Err("abra o app do Regente (regente open) para usar portais".into());
            }
            let id = d.next_ui_call;
            d.next_ui_call += 1;
            let slot = Arc::new(Slot::default());
            d.ui_calls.insert(id, slot.clone());
            let line = json!({ "event": "ui-call", "data": { "call": id, "op": op, "args": args } }).to_string() + "\n";
            let mut sent = false;
            for c in d.clients.values() {
                if c.ui && c.tx.send(line.clone()).is_ok() {
                    sent = true;
                    break;
                }
            }
            if !sent {
                d.ui_calls.remove(&id);
                return Err("o app do Regente não respondeu".into());
            }
            (id, slot)
        };
        let out = slot.wait(timeout);
        hub.lock().unwrap().ui_calls.remove(&id);
        out.unwrap_or_else(|| Err(format!("o portal não respondeu em {}s", timeout.as_secs())))
    }

    pub fn notify(&self, title: &str, body: &str) {
        let title = title.to_string();
        let body = body.to_string();
        std::thread::spawn(move || {
            let _ = std::process::Command::new("gdbus")
                .args([
                    "call", "--session", "--dest", "org.freedesktop.Notifications",
                    "--object-path", "/org/freedesktop/Notifications",
                    "--method", "org.freedesktop.Notifications.Notify",
                    "Regente", "0", "utilities-terminal", &title, &body, "[]", "{}", "8000",
                ])
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status();
        });
    }
}

/// O próprio executável do Regente (o daemon roda dentro dele). Num AppImage,
/// `current_exe` aponta para a montagem temporária; o arquivo de verdade vem em
/// `$APPIMAGE`.
fn find_cli() -> PathBuf {
    if let Some(p) = std::env::var_os("APPIMAGE").map(PathBuf::from).filter(|p| p.exists()) {
        return p;
    }
    std::env::current_exe()
        .ok()
        .and_then(|p| p.canonicalize().ok())
        .unwrap_or_else(|| PathBuf::from("regente"))
}

/// Cria `maestri` e `regente` na pasta de atalhos que vai no PATH dos terminais.
pub fn install_shim(cli: &Path) {
    let dir = paths::shim_dir();
    let _ = std::fs::create_dir_all(&dir);
    for name in ["maestri", "regente"] {
        let link = dir.join(name);
        let _ = std::fs::remove_file(&link);
        if let Err(e) = std::os::unix::fs::symlink(cli, &link) {
            eprintln!("regented: não consegui criar {}: {e}", link.display());
        }
    }
}

/// Mesmo formato do Maestri (`CLAUDE.md`, `AGENTS.md` e `role.json`), mas em
/// `<dir>/.regente/roles/<ID>/`: a pasta `.maestri` é do Maestri de verdade (na pasta
/// pessoal, `~/.maestri` guarda os dados dele) e não deve ser tocada.
/// O agente nasce nessa pasta e o texto aponta para a pasta real do projeto.
pub fn write_role_files(project: &Path, role: &Role) -> Result<PathBuf, String> {
    let dir = project.join(".regente").join("roles").join(role.id.to_uppercase());
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let body = format!(
        "<your_assigned_role>\n{}\n</your_assigned_role>\n\n<working_directory>\nIMPORTANT: You were started in this directory to receive the above role assignment. The actual project you should be working on is located at:\n{}\n</working_directory>",
        role.prompt.trim(),
        project.display()
    );
    for file in ["CLAUDE.md", "AGENTS.md"] {
        std::fs::write(dir.join(file), &body).map_err(|e| e.to_string())?;
    }
    let meta = json!({
        "color": role.color, "icon": role.icon, "id": role.id.to_uppercase(),
        "name": role.name, "prompt": role.prompt, "schemaVersion": 1,
    });
    std::fs::write(dir.join("role.json"), serde_json::to_string_pretty(&meta).unwrap()).map_err(|e| e.to_string())?;
    // o .regente não deve entrar no git do projeto
    let ignore = project.join(".regente").join(".gitignore");
    if !ignore.exists() {
        let _ = std::fs::write(ignore, "*\n");
    }
    Ok(dir)
}
