//! Métodos do socket. Cada pedido vira uma chamada aqui.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use base64::Engine;
use regente_core::model::*;
use regente_core::paths;
use serde_json::{json, Value};

use crate::daemon::{Daemon, Hub, PendingAsk, Slot};
use crate::util::*;
use crate::{extra, git, session};

pub struct Ctx<'a> {
    pub hub: &'a Hub,
    pub client: u64,
    pub caller: Option<String>,
}

impl Ctx<'_> {
    fn caller(&self) -> Option<&str> {
        self.caller.as_deref()
    }
}

pub fn handle(ctx: &Ctx, method: &str, p: &Value) -> Result<Value, String> {
    match method {
        "ping" => Ok(json!({ "pong": true, "version": env!("CARGO_PKG_VERSION") })),
        "subscribe" => {
            let mut d = ctx.hub.lock().unwrap();
            if let Some(c) = d.clients.get_mut(&ctx.client) {
                c.subscribed = true;
                c.ui = b(p, "ui");
            }
            let snap = d.snapshot();
            let connected = d.ui_connected();
            d.broadcast("ui", json!({ "connected": connected }));
            Ok(snap)
        }
        "state.get" => Ok(ctx.hub.lock().unwrap().snapshot()),
        "debug" => debug(ctx),
        "ui.reply" => {
            let call = p.get("call").and_then(Value::as_u64).ok_or("falta `call`")?;
            let d = ctx.hub.lock().unwrap();
            if let Some(slot) = d.ui_calls.get(&call) {
                let v = if b(p, "ok") { Ok(p.get("result").cloned().unwrap_or(Value::Null)) } else { Err(s(p, "error").unwrap_or_else(|| "erro no portal".into())) };
                slot.fill(v);
            }
            Ok(Value::Null)
        }

        // ---------- terminais (usados pela interface) ----------
        "term.create" => {
            let mut d = ctx.hub.lock().unwrap();
            let id = create_terminal(&mut d, ctx.hub, ctx.caller(), p, false)?;
            d.changed();
            Ok(json!({ "id": id }))
        }
        "term.attach" => {
            let id = req(p, "id")?;
            let mut d = ctx.hub.lock().unwrap();
            let started = d.ensure_session(ctx.hub, &id);
            if let (Some(c), Some(r)) = (p.get("cols").and_then(Value::as_u64), p.get("rows").and_then(Value::as_u64)) {
                if let Some(s) = d.sessions.get_mut(&id) {
                    s.resize(c as u16, r as u16);
                }
            }
            let seq = d.sessions.get(&id).map(|s| s.seq).unwrap_or(0);
            Ok(json!({ "b64": d.scrollback_b64(&id), "seq": seq, "error": started.err() }))
        }
        "term.input" => {
            let id = req(p, "id")?;
            let bytes = match (s(p, "b64"), s(p, "data")) {
                (Some(b), _) => base64::engine::general_purpose::STANDARD.decode(b).map_err(|e| e.to_string())?,
                (None, Some(t)) => t.into_bytes(),
                _ => return Err("falta `data`".into()),
            };
            let mut d = ctx.hub.lock().unwrap();
            let sess = d.sessions.get_mut(&id).ok_or("terminal não está rodando")?;
            sess.attention = false;
            sess.write(&bytes).map_err(|e| e.to_string())?;
            Ok(Value::Null)
        }
        "term.resize" => {
            let id = req(p, "id")?;
            let cols = p.get("cols").and_then(Value::as_u64).ok_or("falta `cols`")? as u16;
            let rows = p.get("rows").and_then(Value::as_u64).ok_or("falta `rows`")? as u16;
            let mut d = ctx.hub.lock().unwrap();
            if let Some(s) = d.sessions.get_mut(&id) {
                s.resize(cols, rows);
            }
            Ok(Value::Null)
        }
        "term.restart" => {
            let id = req(p, "id")?;
            let mut d = ctx.hub.lock().unwrap();
            d.restart_session(ctx.hub, &id)?;
            d.changed();
            Ok(Value::Null)
        }
        "term.update" => {
            let id = req(p, "id")?;
            let mut d = ctx.hub.lock().unwrap();
            update_terminal(&mut d, &id, p)?;
            d.changed();
            Ok(Value::Null)
        }
        "term.ack" => {
            let id = req(p, "id")?;
            let mut d = ctx.hub.lock().unwrap();
            if let Some(s) = d.sessions.get_mut(&id) {
                s.attention = false;
            }
            Ok(Value::Null)
        }
        "term.close" => {
            let id = req(p, "id")?;
            let mut d = ctx.hub.lock().unwrap();
            remove_terminal(&mut d, &id)?;
            d.changed();
            Ok(Value::Null)
        }
        "node.move" => {
            // posição/tamanho no canvas de qualquer nó
            let id = req(p, "id")?;
            let mut d = ctx.hub.lock().unwrap();
            let r = d.state.find_node_by_id(&id).ok_or("nó não existe")?;
            let rect = Rect::new(f(p, "x").unwrap_or(0.0), f(p, "y").unwrap_or(0.0), f(p, "w").unwrap_or(320.0).max(160.0), f(p, "h").unwrap_or(200.0).max(100.0));
            let fl = &mut d.state.workspaces[r.ws].floors[r.floor];
            match r.kind {
                NodeKind::Terminal => fl.terminals[r.index].canvas = rect,
                NodeKind::Note => fl.notes[r.index].canvas = rect,
                NodeKind::Portal => fl.portals[r.index].canvas = rect,
                NodeKind::FileTree => fl.filetrees[r.index].canvas = rect,
            }
            d.dirty = true;
            if b(p, "broadcast") {
                d.changed();
            }
            Ok(Value::Null)
        }
        "portal.url" => {
            // o navegador do portal mudou de página
            let id = req(p, "id")?;
            let url = req(p, "url")?;
            let mut d = ctx.hub.lock().unwrap();
            if let Some(r) = d.state.find_node_by_id(&id).filter(|r| r.kind == NodeKind::Portal) {
                let pt = &mut d.state.workspaces[r.ws].floors[r.floor].portals[r.index];
                if pt.url != url {
                    pt.url = url;
                    d.changed();
                }
            }
            Ok(Value::Null)
        }
        "canvas.view" => {
            let mut d = ctx.hub.lock().unwrap();
            let ws = d.state.active_ws_index();
            let fi = floor_index(&d, ws, s(p, "floor").as_deref(), None)?;
            let v = &mut d.state.workspaces[ws].floors[fi].view;
            v.x = f(p, "x").unwrap_or(v.x);
            v.y = f(p, "y").unwrap_or(v.y);
            v.zoom = f(p, "zoom").unwrap_or(v.zoom).clamp(0.2, 2.5);
            d.dirty = true;
            Ok(Value::Null)
        }
        "filetree.create" => {
            let mut d = ctx.hub.lock().unwrap();
            let ws = d.state.active_ws_index();
            let fi = floor_index(&d, ws, s(p, "floor").as_deref(), None)?;
            let dir = s(p, "dir").unwrap_or_else(|| d.state.workspaces[ws].floors[fi].dir.clone());
            if !paths::expand(&dir).is_dir() {
                return Err(format!("pasta não existe: {dir}"));
            }
            let mut t = FileTree { dir, ..FileTree::default() };
            if let (Some(x), Some(y)) = (f(p, "x"), f(p, "y")) {
                t.canvas.x = x;
                t.canvas.y = y;
            }
            let id = t.id.clone();
            d.state.workspaces[ws].floors[fi].filetrees.push(t);
            d.changed();
            Ok(json!({ "id": id }))
        }
        "node.remove" => {
            let id = req(p, "id")?;
            let mut d = ctx.hub.lock().unwrap();
            let r = d.state.find_node_by_id(&id).ok_or("nó não existe")?;
            match r.kind {
                NodeKind::Terminal => remove_terminal(&mut d, &id)?,
                NodeKind::Note => {
                    d.state.workspaces[r.ws].floors[r.floor].notes.remove(r.index);
                }
                NodeKind::Portal => {
                    d.state.workspaces[r.ws].floors[r.floor].portals.remove(r.index);
                }
                NodeKind::FileTree => {
                    d.state.workspaces[r.ws].floors[r.floor].filetrees.remove(r.index);
                }
            }
            d.state.disconnect_everywhere(&id);
            d.changed();
            Ok(Value::Null)
        }
        "node.connect" | "node.disconnect" => {
            let (a, bb) = (req(p, "a")?, req(p, "b")?);
            let mut d = ctx.hub.lock().unwrap();
            let ra = d.state.find_node_by_id(&a).ok_or("nó A não existe")?;
            let rb = d.state.find_node_by_id(&bb).ok_or("nó B não existe")?;
            if method == "node.connect" {
                d.state.connect(&ra, &rb);
            } else {
                for ws in &mut d.state.workspaces {
                    for fl in &mut ws.floors {
                        fl.connections.retain(|c| !((c.a == a && c.b == bb) || (c.a == bb && c.b == a)));
                    }
                }
            }
            d.changed();
            Ok(Value::Null)
        }

        // ---------- layout ----------
        "view" => {
            let mode = Mode::parse(&req(p, "mode")?).ok_or("modo desconhecido (canvas, mosaico ou colmeia)")?;
            let mut d = ctx.hub.lock().unwrap();
            let ws = ws_index(&d, s(p, "workspace").as_deref(), ctx.caller())?;
            let fi = floor_index(&d, ws, s(p, "floor").as_deref(), ctx.caller())?;
            let floor = &mut d.state.workspaces[ws].floors[fi];
            let before = floor.mode;
            floor.mode = mode;
            let name = floor.name.clone();
            d.log_stat("mode", json!({ "floor": name, "from": before.as_str(), "to": mode.as_str() }));
            d.changed();
            Ok(text(format!("{name}: modo {}", mode.as_str())))
        }
        "area" => {
            let preset = req(p, "preset")?;
            let mut d = ctx.hub.lock().unwrap();
            let ws = ws_index(&d, s(p, "workspace").as_deref(), ctx.caller())?;
            let fi = floor_index(&d, ws, s(p, "floor").as_deref(), ctx.caller())?;
            let floor = &mut d.state.workspaces[ws].floors[fi];
            let mode = match s(p, "mode").as_deref().and_then(Mode::parse) {
                Some(m) => m,
                None if floor.mode == Mode::Canvas => Mode::Mosaico,
                None => floor.mode,
            };
            match mode {
                Mode::Colmeia => {
                    if !AREA_PRESETS_COLMEIA.iter().any(|(n, _)| *n == preset) {
                        return Err(format!("preset da colmeia: {}", AREA_PRESETS_COLMEIA.iter().map(|(n, _)| *n).collect::<Vec<_>>().join(", ")));
                    }
                    floor.area_colmeia = preset.clone();
                }
                _ => {
                    if !AREA_PRESETS_MOSAICO.iter().any(|(n, _)| *n == preset) {
                        return Err(format!("preset do mosaico: {}", AREA_PRESETS_MOSAICO.iter().map(|(n, _)| *n).collect::<Vec<_>>().join(", ")));
                    }
                    floor.area_mosaico = preset.clone();
                }
            }
            d.changed();
            Ok(text(format!("áreas: {preset}")))
        }
        "pin" | "unpin" | "focus" => layout_term(ctx, method, p),
        "swap" => {
            let mut d = ctx.hub.lock().unwrap();
            let cws = ctx_ws(&d, ctx.caller());
            let a = d.state.find_node(&req(p, "a")?, Some(cws)).filter(|r| r.kind == NodeKind::Terminal).ok_or("terminal A não encontrado")?;
            let bb = d.state.find_node(&req(p, "b")?, Some(cws)).filter(|r| r.kind == NodeKind::Terminal).ok_or("terminal B não encontrado")?;
            if (a.ws, a.floor) != (bb.ws, bb.floor) {
                return Err("os dois terminais precisam estar no mesmo andar".into());
            }
            d.state.workspaces[a.ws].floors[a.floor].swap(&a.id, &bb.id)?;
            d.log_stat("swap", json!({ "a": a.id, "b": bb.id }));
            d.changed();
            Ok(text("trocados"))
        }
        "reorder" => {
            // interface: nova ordem dos ids no andar
            let ids: Vec<String> = p.get("ids").and_then(Value::as_array).map(|a| a.iter().filter_map(|v| v.as_str().map(String::from)).collect()).unwrap_or_default();
            let mut d = ctx.hub.lock().unwrap();
            for (i, id) in ids.iter().enumerate() {
                if let Some(r) = d.state.find_terminal(id) {
                    d.state.terminal_mut(&r).order = i as i64;
                }
            }
            d.changed();
            Ok(Value::Null)
        }
        "stats" => extra::stats(ctx.hub, p),
        "usage" => regente_core::usage::usage(p.get("force").and_then(Value::as_bool).unwrap_or(false)),

        // ---------- navegação ----------
        "workspace.select" => {
            let mut d = ctx.hub.lock().unwrap();
            let wi = ws_index(&d, Some(&req(p, "workspace")?), None)?;
            d.state.active_workspace = d.state.workspaces[wi].id.clone();
            d.changed();
            Ok(Value::Null)
        }
        "floor.select" => {
            let mut d = ctx.hub.lock().unwrap();
            let ws = ws_index(&d, s(p, "workspace").as_deref(), None)?;
            let fi = floor_index(&d, ws, Some(&req(p, "floor")?), None)?;
            let id = d.state.workspaces[ws].floors[fi].id.clone();
            d.state.workspaces[ws].active_floor = id;
            d.state.active_workspace = d.state.workspaces[ws].id.clone();
            d.changed();
            Ok(Value::Null)
        }
        "floor.term_dir" => {
            // pasta fixada para os próximos terminais do andar
            let mut d = ctx.hub.lock().unwrap();
            let ws = ws_index(&d, s(p, "workspace").as_deref(), None)?;
            let fi = floor_index(&d, ws, s(p, "floor").as_deref(), None)?;
            let dir = s(p, "dir").filter(|v| !v.trim().is_empty());
            if let Some(v) = &dir {
                if !paths::expand(v).is_dir() {
                    return Err(format!("a pasta não existe: {v}"));
                }
            }
            let dir = dir.map(|v| paths::pretty(&paths::expand(&v)));
            d.state.workspaces[ws].floors[fi].term_dir = dir.clone();
            d.changed();
            Ok(text(match dir {
                Some(v) => format!("novos terminais do andar abrem em {v}"),
                None => "pasta padrão do andar voltou a ser a do andar".into(),
            }))
        }
        "settings.set" => {
            let mut d = ctx.hub.lock().unwrap();
            if let Some(t) = s(p, "theme") {
                if !["dark", "light", "auto"].contains(&t.as_str()) {
                    return Err("tema: dark, light ou auto".into());
                }
                d.state.theme = t;
            }
            if let Some(v) = opt_bool(p, "stats_log") {
                d.state.stats_log = v;
            }
            if let Some(m) = s(p, "default_size_mosaico") {
                if !SIZES_MOSAICO.contains(&m.as_str()) {
                    return Err(format!("tamanho do mosaico inválido: {m}"));
                }
                d.state.default_size_mosaico = m;
            }
            if let Some(c) = s(p, "default_size_colmeia") {
                if !SIZES_COLMEIA.contains(&c.as_str()) {
                    return Err(format!("tamanho da colmeia inválido: {c}"));
                }
                d.state.default_size_colmeia = c;
            }
            if let Some(map) = p.get("shortcuts").and_then(Value::as_object) {
                for (k, v) in map {
                    let v = v.as_str().unwrap_or("").trim().to_string();
                    if !d.state.shortcuts.contains_key(k) {
                        return Err(format!("atalho desconhecido: {k}"));
                    }
                    d.state.shortcuts.insert(k.clone(), v);
                }
                if b(p, "reset_shortcuts") {
                    d.state.shortcuts = default_shortcuts();
                }
            }
            d.changed();
            Ok(Value::Null)
        }

        // ---------- compatível com o Maestri ----------
        "list" => {
            let d = ctx.hub.lock().unwrap();
            Ok(text(list_text(&d, ctx.caller())))
        }
        "ask" => ask(ctx, p),
        "check" => {
            let target = req(p, "target")?;
            let mut d = ctx.hub.lock().unwrap();
            let cws = ctx_ws(&d, ctx.caller());
            let r = d.state.find_node(&target, Some(cws)).filter(|r| r.kind == NodeKind::Terminal).ok_or_else(|| not_found(&target))?;
            d.ensure_session(ctx.hub, &r.id)?;
            let screen = d.sessions.get(&r.id).map(|s| s.screen_text()).unwrap_or_default();
            Ok(text(screen))
        }
        "notify" => {
            let msg = req(p, "message")?;
            let mut d = ctx.hub.lock().unwrap();
            let who = caller_ref(&d, ctx.caller()).map(|r| d.state.node_name(&r)).unwrap_or_else(|| "Regente".into());
            d.notify(&who, &msg);
            if let Some(c) = ctx.caller.clone() {
                if let Some(sess) = d.sessions.get_mut(&c) {
                    sess.attention = true;
                }
                d.broadcast("attention", json!({ "id": c, "message": msg }));
            }
            Ok(text("notificação enviada"))
        }
        "recruit" => {
            let mut d = ctx.hub.lock().unwrap();
            require_maestro(&d, ctx.caller())?;
            if let Some(old) = s(p, "replace") {
                let out = replace_terminal(&mut d, ctx.hub, ctx.caller(), &old, p)?;
                d.changed();
                return Ok(text(out));
            }
            let id = create_terminal(&mut d, ctx.hub, ctx.caller(), p, true)?;
            let r = d.state.find_terminal(&id).unwrap();
            let cws = ctx_ws(&d, ctx.caller());
            let name = d.state.display_name(&r, cws);
            let floor = d.state.workspaces[r.ws].floors[r.floor].name.clone();
            d.changed();
            Ok(text(format!("Recrutado: {} (andar {floor}). O agente pode levar alguns segundos para subir antes do primeiro ask.", quote(&name))))
        }
        "dismiss" => {
            let target = req(p, "target")?;
            let mut d = ctx.hub.lock().unwrap();
            let cws = ctx_ws(&d, ctx.caller());
            let r = d.state.find_node(&target, Some(cws)).filter(|r| r.kind == NodeKind::Terminal).ok_or_else(|| not_found(&target))?;
            if let Some(c) = ctx.caller() {
                if !d.state.is_connected(c, &r.id) {
                    return Err(format!("{target} não está conectado a você"));
                }
                if c == r.id {
                    return Err("você não pode se dispensar".into());
                }
            }
            remove_terminal(&mut d, &r.id)?;
            d.changed();
            Ok(text(format!("{} dispensado", quote(&target))))
        }
        "connect" => {
            let (a, bb) = (req(p, "a")?, req(p, "b")?);
            let mut d = ctx.hub.lock().unwrap();
            let cws = ctx_ws(&d, ctx.caller());
            let ra = d.state.find_node(&a, Some(cws)).ok_or_else(|| not_found(&a))?;
            let rb = d.state.find_node(&bb, Some(cws)).ok_or_else(|| not_found(&bb))?;
            if let Some(c) = ctx.caller() {
                let reach = reach_of(&d, c);
                if !(reach.contains(&ra.id) && reach.contains(&rb.id)) {
                    return Err("as duas pontas precisam estar no seu time (você, seus recrutas ou o que está ligado a vocês)".into());
                }
            }
            let agentish = |r: &NodeRef| r.kind == NodeKind::Terminal;
            if !(agentish(&ra) && agentish(&rb)) && (ra.ws, ra.floor) != (rb.ws, rb.floor) {
                return Err("notas e portais só se ligam a coisas do mesmo andar".into());
            }
            if ra.kind == NodeKind::Portal && rb.kind != NodeKind::Terminal || rb.kind == NodeKind::Portal && ra.kind != NodeKind::Terminal {
                return Err("portal só se liga a agente".into());
            }
            let added = d.state.connect(&ra, &rb);
            d.changed();
            Ok(text(if added { format!("{} ⇄ {}", quote(&a), quote(&bb)) } else { "já estavam conectados".into() }))
        }
        "arrange" => arrange(ctx, p),
        "note" => extra::note(ctx, p),
        "role" => role_cmd(ctx, p),
        "preset" => preset_cmd(ctx, p),
        "floor" => floor_cmd(ctx, p),
        "workspace" => workspace_cmd(ctx, p),
        "portal" => extra::portal(ctx, p),
        "flow" => extra::flow(ctx, p),
        "cfg" => extra::cfg(ctx, p),
        "fs.list" => extra::fs_list(p),
        other => Err(format!("comando desconhecido: {other}")),
    }
}

fn not_found(name: &str) -> String {
    format!("não achei {}. Rode `maestri list` para ver os nomes exatos.", quote(name))
}

fn debug(ctx: &Ctx) -> Result<Value, String> {
    let d = ctx.hub.lock().unwrap();
    let me = caller_ref(&d, ctx.caller()).map(|r| d.state.node_name(&r));
    Ok(text(format!(
        "socket: {}\nestado: {}\ncli: {}\ndaemon pid: {} · no ar há {}s\nterminais rodando: {}\ninterface conectada: {}\nvocê: {}",
        paths::socket_path().display(),
        paths::state_file().display(),
        d.cli_path.display(),
        std::process::id(),
        d.started.elapsed().as_secs(),
        d.sessions.values().filter(|s| s.alive).count(),
        if d.ui_connected() { "sim" } else { "não" },
        match (&ctx.caller, me) {
            (Some(_), Some(n)) => format!("{n} ({})", ctx.caller.as_deref().unwrap()),
            (Some(id), None) => format!("REGENTE_TERMINAL_ID={id} não existe mais no estado"),
            (None, _) => "fora de um terminal do Regente".into(),
        }
    )))
}

fn require_maestro(d: &Daemon, caller: Option<&str>) -> Result<(), String> {
    let Some(c) = caller else { return Ok(()) };
    match d.state.find_terminal(c) {
        Some(r) if d.state.terminal(&r).maestro => Ok(()),
        Some(_) => Err("Este terminal não é o Maestro. Ligue o Maestro no menu do terminal (ou `regente arrange --maestro on` pelo usuário).".into()),
        None => Err("terminal desconhecido".into()),
    }
}

/// O que um terminal alcança: ele, o que está ligado a ele e, para o Maestro, o que
/// está ligado aos recrutas dele.
pub fn reach(d: &Daemon, id: &str) -> Vec<String> {
    reach_of(d, id)
}

fn reach_of(d: &Daemon, id: &str) -> Vec<String> {
    let mut out = vec![id.to_string()];
    let direct = d.state.connections_of(id);
    for n in &direct {
        if !out.contains(n) {
            out.push(n.clone());
        }
    }
    let maestro = d.state.find_terminal(id).map(|r| d.state.terminal(&r).maestro).unwrap_or(false);
    let mut frontier: Vec<String> = direct.clone();
    // notas encadeadas sempre; ligações dos recrutas só para o Maestro
    while let Some(n) = frontier.pop() {
        let Some(r) = d.state.find_node_by_id(&n) else { continue };
        if r.kind == NodeKind::Terminal && !maestro {
            continue;
        }
        for m in d.state.connections_of(&n) {
            let Some(rm) = d.state.find_node_by_id(&m) else { continue };
            let follow = rm.kind == NodeKind::Note || maestro;
            if follow && !out.contains(&m) {
                out.push(m.clone());
                if rm.kind == NodeKind::Note {
                    frontier.push(m);
                }
            }
        }
    }
    out
}

// ---------- criação e edição de terminais ----------

pub fn create_terminal(d: &mut Daemon, hub: &Hub, caller: Option<&str>, p: &Value, recruit: bool) -> Result<String, String> {
    let ws = ws_index(d, s(p, "workspace").as_deref(), caller)?;
    let fi = floor_index(d, ws, s(p, "floor").as_deref(), caller)?;
    let ws_id = d.state.workspaces[ws].id.clone();
    let caller_t = caller_ref(d, caller).map(|r| d.state.terminal(&r).clone());

    let preset = match s(p, "preset") {
        Some(name) => Some(d.state.preset(&name).cloned().ok_or_else(|| {
            format!("preset não existe: {name}. Presets: {}", d.state.presets.iter().map(|p| quote(&p.name)).collect::<Vec<_>>().join(", "))
        })?),
        None => None,
    };
    let command = match (s(p, "command"), &preset, &caller_t) {
        (Some(c), _, _) => c,
        (None, Some(pr), _) => pr.command.clone(),
        // recruta sem preset = cópia de quem recrutou
        (None, None, Some(ct)) if recruit => ct.command.clone(),
        (None, None, _) => d.state.presets.first().map(|p| p.command.clone()).unwrap_or_default(),
    };
    let preset_name = preset.as_ref().map(|p| p.name.clone()).or_else(|| if recruit { caller_t.as_ref().and_then(|c| c.preset.clone()) } else { None });

    let role = match s(p, "role").filter(|r| !r.is_empty()) {
        Some(name) => Some(d.state.role(&name, Some(&ws_id)).map(|r| r.id.clone()).ok_or_else(|| format!("role não existe: {name}. Rode `maestri role list`."))?),
        None => None,
    };

    let floor_dir = {
        let fl = &d.state.workspaces[ws].floors[fi];
        fl.term_dir.clone().filter(|t| paths::expand(t).is_dir()).unwrap_or_else(|| fl.dir.clone())
    };
    let dir = match s(p, "dir").filter(|v| !v.is_empty()) {
        Some(v) => {
            let base = paths::expand(&d.state.workspaces[ws].dir);
            let pth = paths::expand(&v);
            let pth = if pth.is_relative() { base.join(pth) } else { pth };
            paths::pretty(&pth)
        }
        // recruta no mesmo andar herda a pasta de quem recrutou
        None => match (&caller_t, recruit, caller.and_then(|c| d.state.find_terminal(c))) {
            (Some(ct), true, Some(cr)) if cr.ws == ws && cr.floor == fi => ct.dir.clone(),
            _ => floor_dir,
        },
    };
    if !paths::expand(&dir).is_dir() {
        return Err(format!("a pasta não existe: {dir}"));
    }

    let wanted = s(p, "name").unwrap_or_else(|| preset_name.clone().unwrap_or_else(|| "Terminal".into()));
    let name = d.state.workspaces[ws].unique_name(&wanted);

    let color = match s(p, "color") {
        Some(c) => color_value(&c).ok_or_else(|| format!("cor inválida: {c}. Use {COLOR_NAMES}"))?,
        None => role
            .as_ref()
            .and_then(|rid| d.state.roles.iter().find(|r| &r.id == rid))
            .map(|r| r.color.clone())
            .filter(|c| valid_color(c))
            .or_else(|| preset.as_ref().map(|p| p.color.clone()))
            .or_else(|| caller_t.as_ref().filter(|_| recruit).map(|c| c.color.clone()))
            .unwrap_or_else(|| "#F2A77F".into()),
    };

    let (mut size_m, mut size_c) = (d.state.default_size_mosaico.clone(), d.state.default_size_colmeia.clone());
    if let Some(sz) = s(p, "size") {
        let (m, c) = regente_core::flow::SizeSpec::One(sz.clone()).resolve();
        size_m = m;
        size_c = c;
    }
    if let Some(m) = s(p, "size_mosaico") {
        size_m = m;
    }
    if let Some(c) = s(p, "size_colmeia") {
        size_c = c;
    }
    if !SIZES_MOSAICO.contains(&size_m.as_str()) {
        return Err(format!("tamanho do mosaico inválido: {size_m} ({})", SIZES_MOSAICO.join(", ")));
    }
    if !SIZES_COLMEIA.contains(&size_c.as_str()) {
        return Err(format!("tamanho da colmeia inválido: {size_c} ({})", SIZES_COLMEIA.join(", ")));
    }

    let floor = &d.state.workspaces[ws].floors[fi];
    let n = floor.terminals.len() as f64;
    // no canvas: abaixo de quem recrutou, espaçados; senão, a próxima vaga
    let canvas = match (&caller_t, recruit) {
        (Some(ct), true) => {
            let siblings = floor.terminals.iter().filter(|t| t.recruited_by.as_deref() == caller).count() as f64;
            Rect::new(ct.canvas.x + siblings * 680.0 - 340.0 * (siblings.min(1.0)), ct.canvas.y + ct.canvas.h + 120.0, 640.0, 400.0)
        }
        _ => Rect::new(80.0 + (n % 3.0) * 680.0, 80.0 + (n / 3.0).floor() * 460.0, 640.0, 400.0),
    };
    let maestro = opt_bool(p, "maestro").unwrap_or(preset.as_ref().map(|p| p.maestro).unwrap_or(false));
    let t = Terminal {
        name: name.clone(),
        preset: preset_name,
        role,
        command,
        dir,
        color,
        maestro,
        size_mosaico: size_m,
        size_colmeia: size_c,
        order: floor.next_order(),
        canvas,
        recruited_by: if recruit { caller.map(String::from) } else { None },
        ..Terminal::default()
    };
    let id = t.id.clone();
    let pin = p.get("pin").and_then(Value::as_u64).map(|v| v as u8).or_else(|| s(p, "pin").and_then(|v| v.parse().ok()));
    let floor = &mut d.state.workspaces[ws].floors[fi];
    floor.terminals.push(t);
    if let Some(a) = pin {
        floor.pin(&id, a)?;
    }
    if recruit {
        if let Some(cr) = caller.and_then(|c| d.state.find_terminal(c)) {
            let me = d.state.find_terminal(&id).unwrap();
            d.state.connect(&cr, &me);
        }
    }
    d.dirty = true;
    if let Err(e) = d.ensure_session(hub, &id) {
        eprintln!("regented: {name}: {e}");
    }
    Ok(id)
}

fn update_terminal(d: &mut Daemon, id: &str, p: &Value) -> Result<(), String> {
    let r = d.state.find_terminal(id).ok_or("terminal não existe")?;
    let ws = r.ws;
    if let Some(name) = s(p, "name").filter(|n| !n.trim().is_empty()) {
        let current = d.state.terminal(&r).name.clone();
        if name != current {
            let unique = d.state.workspaces[ws].unique_name(&name);
            d.state.terminal_mut(&r).name = unique;
        }
    }
    let t = d.state.terminal_mut(&r);
    if let Some(m) = s(p, "size_mosaico") {
        if !SIZES_MOSAICO.contains(&m.as_str()) {
            return Err(format!("tamanho inválido: {m}"));
        }
        t.size_mosaico = m;
    }
    if let Some(c) = s(p, "size_colmeia") {
        if !SIZES_COLMEIA.contains(&c.as_str()) {
            return Err(format!("tamanho inválido: {c}"));
        }
        t.size_colmeia = c;
    }
    if let Some(c) = s(p, "color") {
        t.color = color_value(&c).ok_or_else(|| format!("cor inválida: {c}"))?;
    }
    if let Some(m) = opt_bool(p, "maestro") {
        t.maestro = m;
    }
    if let Some(c) = s(p, "command") {
        t.command = c;
    }
    Ok(())
}

pub fn remove_terminal(d: &mut Daemon, id: &str) -> Result<(), String> {
    let r = d.state.find_terminal(id).ok_or("terminal não existe")?;
    d.kill_session(id);
    d.state.workspaces[r.ws].floors[r.floor].terminals.remove(r.index);
    d.state.disconnect_everywhere(id);
    // quem esperava resposta dele não vai receber
    for pa in d.pending_asks.iter().filter(|pa| pa.target == id) {
        pa.slot.fill(Err("o terminal foi fechado".into()));
    }
    d.pending_asks.retain(|pa| pa.target != id && pa.asker != id);
    Ok(())
}

fn replace_terminal(d: &mut Daemon, hub: &Hub, caller: Option<&str>, old: &str, p: &Value) -> Result<String, String> {
    let cws = ctx_ws(d, caller);
    let r = d.state.find_node(old, Some(cws)).filter(|r| r.kind == NodeKind::Terminal).ok_or_else(|| not_found(old))?;
    if let Some(c) = caller {
        if !d.state.is_connected(c, &r.id) {
            return Err(format!("{old} não está conectado a você"));
        }
    }
    let ws_id = d.state.workspaces[r.ws].id.clone();
    if let Some(pr) = s(p, "preset") {
        let preset = d.state.preset(&pr).cloned().ok_or_else(|| format!("preset não existe: {pr}"))?;
        let t = d.state.terminal_mut(&r);
        t.preset = Some(preset.name.clone());
        t.command = preset.command.clone();
        t.color = preset.color.clone();
        t.maestro = preset.maestro;
    }
    if let Some(cmd) = s(p, "command") {
        d.state.terminal_mut(&r).command = cmd;
    }
    if let Some(role) = s(p, "role") {
        let id = d.state.role(&role, Some(&ws_id)).map(|r| r.id.clone()).ok_or_else(|| format!("role não existe: {role}"))?;
        d.state.terminal_mut(&r).role = Some(id);
    }
    if let Some(dir) = s(p, "dir") {
        if !paths::expand(&dir).is_dir() {
            return Err(format!("a pasta não existe: {dir}"));
        }
        d.state.terminal_mut(&r).dir = dir;
    }
    if let Some(name) = s(p, "name").filter(|n| !n.is_empty() && n != old) {
        let unique = d.state.workspaces[r.ws].unique_name(&name);
        d.state.terminal_mut(&r).name = unique;
    }
    d.restart_session(hub, &r.id)?;
    Ok(format!("{} reiniciado no lugar (conexões e posição mantidas). O histórico do chat não sobrevive: passe o contexto com ask.", quote(&d.state.terminal(&r).name)))
}

fn layout_term(ctx: &Ctx, method: &str, p: &Value) -> Result<Value, String> {
    let target = req(p, "target")?;
    let mut d = ctx.hub.lock().unwrap();
    let cws = ctx_ws(&d, ctx.caller());
    let r = d.state.find_node(&target, Some(cws)).filter(|r| r.kind == NodeKind::Terminal).ok_or_else(|| not_found(&target))?;
    let name = d.state.node_name(&r);
    let out = match method {
        "pin" => {
            let area = p.get("area").and_then(Value::as_u64).or_else(|| s(p, "area").and_then(|a| a.parse().ok())).unwrap_or(1) as u8;
            let floor = &mut d.state.workspaces[r.ws].floors[r.floor];
            floor.pin(&r.id, area)?;
            if floor.focus_areas() < area {
                // dois focos pedem o preset certo
                match floor.mode {
                    Mode::Colmeia => {}
                    _ => floor.area_mosaico = if area > 2 { "quatro-focos" } else { "dois-focos" }.into(),
                }
            }
            if floor.focus_areas() == 0 {
                match floor.mode {
                    Mode::Colmeia => floor.area_colmeia = "foco-centro".into(),
                    _ => floor.area_mosaico = "foco-esquerda".into(),
                }
            }
            d.log_stat("pin", json!({ "id": r.id, "area": area }));
            format!("{} fixado na área {area}", quote(&name))
        }
        "unpin" => {
            if d.state.workspaces[r.ws].floors[r.floor].unpin(&r.id) {
                format!("{} voltou para a grade", quote(&name))
            } else {
                format!("{} não estava fixado", quote(&name))
            }
        }
        _ => {
            let floor_id = d.state.workspaces[r.ws].floors[r.floor].id.clone();
            d.state.workspaces[r.ws].active_floor = floor_id;
            d.state.active_workspace = d.state.workspaces[r.ws].id.clone();
            d.log_stat("focus", json!({ "id": r.id }));
            d.broadcast("focus", json!({ "id": r.id }));
            format!("foco em {}", quote(&name))
        }
    };
    d.changed();
    Ok(text(out))
}

fn arrange(ctx: &Ctx, p: &Value) -> Result<Value, String> {
    let mut d = ctx.hub.lock().unwrap();
    let cws = ctx_ws(&d, ctx.caller());
    let target = match s(p, "target") {
        Some(t) => t,
        None => {
            let me = caller_ref(&d, ctx.caller()).ok_or("diga o nome: regente arrange \"Nome\" --name/--color")?;
            if s(p, "name").is_none() && s(p, "color").is_none() && s(p, "maestro").is_none() {
                let t = d.state.terminal(&me);
                return Ok(text(format!("name: {}\ncolor: {}\nmaestro: {}\ncores: {COLOR_NAMES}", quote(&t.name), t.color, t.maestro)));
            }
            d.state.node_name(&me)
        }
    };
    let r = d.state.find_node(&target, Some(cws)).ok_or_else(|| not_found(&target))?;
    if let Some(c) = ctx.caller() {
        let mine = r.id == c || reach_of(&d, c).contains(&r.id);
        if !mine {
            return Err("só dá para arrumar você mesmo ou o que está no seu time".into());
        }
        if s(p, "maestro").is_some() {
            return Err("só o usuário liga ou desliga o Maestro (na interface ou pela CLI fora dos terminais)".into());
        }
    }
    let color = match s(p, "color") {
        Some(c) => Some(color_value(&c).ok_or_else(|| format!("cor inválida: {c}. Use {COLOR_NAMES}"))?),
        None => None,
    };
    let new_name = s(p, "name").filter(|n| !n.trim().is_empty()).map(|n| {
        if n == d.state.node_name(&r) { n } else { d.state.workspaces[r.ws].unique_name(&n) }
    });
    let fl = &mut d.state.workspaces[r.ws].floors[r.floor];
    match r.kind {
        NodeKind::Terminal => {
            let t = &mut fl.terminals[r.index];
            if let Some(n) = &new_name {
                t.name = n.clone();
            }
            if let Some(c) = &color {
                t.color = c.clone();
            }
            if let Some(m) = opt_bool(p, "maestro") {
                t.maestro = m;
            }
        }
        NodeKind::Note => {
            let n = &mut fl.notes[r.index];
            if let Some(nn) = &new_name {
                n.name = nn.clone();
                n.fixed_name = true;
            }
            if let Some(c) = &color {
                n.color = c.clone();
            }
        }
        NodeKind::Portal => {
            if let Some(nn) = &new_name {
                fl.portals[r.index].name = nn.clone();
            }
        }
        NodeKind::FileTree => {}
    }
    let name = d.state.node_name(&r);
    d.changed();
    Ok(text(format!("pronto: {}", quote(&name))))
}

// ---------- list ----------

fn kind_label(k: NodeKind) -> &'static str {
    match k {
        NodeKind::Terminal => "agente",
        NodeKind::Note => "nota",
        NodeKind::Portal => "portal",
        NodeKind::FileTree => "arquivos",
    }
}

fn role_name(d: &Daemon, t: &Terminal) -> Option<String> {
    t.role.as_ref().and_then(|id| d.state.roles.iter().find(|r| &r.id == id).map(|r| r.name.clone()))
}

fn list_text(d: &Daemon, caller: Option<&str>) -> String {
    let mut out = String::new();
    let Some(me) = caller_ref(d, caller) else {
        // fora de um terminal: o workspace ativo inteiro
        let ws = &d.state.workspaces[d.state.active_ws_index()];
        out.push_str(&format!("Workspace: {} ({})\n", quote(&ws.name), ws.dir));
        for fl in &ws.floors {
            out.push_str(&format!("\nAndar {} · {} · {}\n", quote(&fl.name), fl.mode.as_str(), fl.dir));
            if let Some(st) = &fl.status {
                out.push_str(&format!("  status: {} [{}]\n", st.text, st.state));
            }
            for t in fl.ordered() {
                let pin = t.pinned.map(|a| format!(" · área {a}")).unwrap_or_default();
                let role = role_name(d, t).map(|r| format!(" · role {}", quote(&r))).unwrap_or_default();
                out.push_str(&format!("  - {} [{}]{role}{pin}{}\n", quote(&t.name), d.status_of(&t.id), if t.maestro { " · maestro" } else { "" }));
            }
            for n in &fl.notes {
                out.push_str(&format!("  - nota {}\n", quote(&n.name)));
            }
            for pt in &fl.portals {
                out.push_str(&format!("  - portal {} {}\n", quote(&pt.name), pt.url));
            }
        }
        if d.state.workspaces.len() > 1 {
            out.push_str(&format!("\nOutros workspaces: {}\n", d.state.workspaces.iter().filter(|w| w.id != ws.id).map(|w| quote(&w.name)).collect::<Vec<_>>().join(", ")));
        }
        return out;
    };
    let t = d.state.terminal(&me);
    let fl = &d.state.workspaces[me.ws].floors[me.floor];
    out.push_str("You:\n");
    out.push_str(&format!("  - name: {}\n", quote(&t.name)));
    if me.ws != d.state.active_ws_index() || d.state.workspaces.len() > 1 {
        out.push_str(&format!("    address: {}\n", quote(&format!("{} @ {}", t.name, d.state.workspaces[me.ws].name))));
    }
    if let Some(r) = role_name(d, t) {
        out.push_str(&format!("    role: {}\n", quote(&r)));
    }
    out.push_str(&format!("    floor: {}\n", quote(&fl.name)));
    if t.maestro {
        out.push_str("    maestro: true\n");
    }

    let connected = d.state.connections_of(&t.id);
    let mut agents = Vec::new();
    let mut notes = Vec::new();
    let mut portals = Vec::new();
    for id in &connected {
        if let Some(r) = d.state.find_node_by_id(id) {
            match r.kind {
                NodeKind::Terminal => agents.push(r),
                NodeKind::Note => notes.push(r),
                NodeKind::Portal => portals.push(r),
                NodeKind::FileTree => {}
            }
        }
    }
    if agents.is_empty() && notes.is_empty() && portals.is_empty() {
        out.push_str("\nNenhum agente, nota ou portal conectado. Conecte pela interface (arraste do ⊕ de um nó até outro) ou peça ao Maestro.\n");
        return out;
    }
    if !agents.is_empty() {
        out.push_str("\nAgents:\n");
        for r in &agents {
            let a = d.state.terminal(r);
            out.push_str(&format!("  - name: {}\n", quote(&d.state.display_name(r, me.ws))));
            if let Some(role) = role_name(d, a) {
                out.push_str(&format!("    role: {}\n", quote(&role)));
            }
            out.push_str(&format!("    status: {}\n", d.status_of(&a.id)));
            let afl = &d.state.workspaces[r.ws].floors[r.floor];
            if afl.id != fl.id {
                out.push_str(&format!("    floor: {}\n", quote(&afl.name)));
            }
            if let Some(p) = &a.preset {
                out.push_str(&format!("    preset: {}\n", quote(p)));
            }
            if t.maestro {
                let theirs: Vec<String> = d
                    .state
                    .connections_of(&a.id)
                    .into_iter()
                    .filter(|x| x != &t.id)
                    .filter_map(|x| d.state.find_node_by_id(&x))
                    .map(|x| format!("{} {}", kind_label(x.kind), quote(&d.state.display_name(&x, me.ws))))
                    .collect();
                if !theirs.is_empty() {
                    out.push_str("    connections:\n");
                    for c in theirs {
                        out.push_str(&format!("      - {c}\n"));
                    }
                }
            }
        }
    }
    if !notes.is_empty() {
        out.push_str("\nNotes:\n");
        let mut seen = vec![t.id.clone()];
        for r in &notes {
            note_tree(d, r, 1, &mut seen, &mut out);
        }
    }
    if !portals.is_empty() {
        out.push_str("\nPortals:\n");
        for r in &portals {
            let pt = &d.state.workspaces[r.ws].floors[r.floor].portals[r.index];
            out.push_str(&format!("  - name: {}\n    url: {}\n", quote(&pt.name), pt.url));
        }
    }
    out
}

fn note_tree(d: &Daemon, r: &NodeRef, depth: usize, seen: &mut Vec<String>, out: &mut String) {
    if seen.contains(&r.id) {
        return;
    }
    seen.push(r.id.clone());
    let n = &d.state.workspaces[r.ws].floors[r.floor].notes[r.index];
    let pad = "  ".repeat(depth);
    out.push_str(&format!("{pad}- name: {}\n", quote(&n.name)));
    if n.locked {
        out.push_str(&format!("{pad}  locked: true\n"));
    }
    if let Some(st) = &n.stack {
        out.push_str(&format!("{pad}  stack: {}\n", quote(st)));
    }
    for other in d.state.connections_of(&n.id) {
        if let Some(ro) = d.state.find_node_by_id(&other) {
            if ro.kind == NodeKind::Note {
                note_tree(d, &ro, depth + 1, seen, out);
            }
        }
    }
}

// ---------- ask ----------

fn ask(ctx: &Ctx, p: &Value) -> Result<Value, String> {
    let timeout = Duration::from_secs(p.get("timeout").and_then(Value::as_u64).unwrap_or(600).clamp(5, 3600));
    if let Some(batch) = p.get("batch") {
        let map: serde_json::Map<String, Value> = match batch {
            Value::Object(m) => m.clone(),
            Value::String(s) => serde_json::from_str(s).map_err(|e| format!("--batch precisa ser um JSON {{\"Nome\": \"prompt\"}}: {e}"))?,
            _ => return Err("--batch precisa ser um objeto JSON".into()),
        };
        let handles: Vec<_> = map
            .into_iter()
            .map(|(name, prompt)| {
                let hub = ctx.hub.clone();
                let caller = ctx.caller.clone();
                let prompt = prompt.as_str().map(String::from).unwrap_or_else(|| prompt.to_string());
                std::thread::spawn(move || {
                    let r = ask_one(&hub, caller.as_deref(), &name, &prompt, false, timeout);
                    match r {
                        Ok(o) => json!({ "name": name, "output": o }),
                        Err(e) => json!({ "name": name, "error": e }),
                    }
                })
            })
            .collect();
        let results: Vec<Value> = handles.into_iter().map(|h| h.join().unwrap_or(json!({ "error": "falhou" }))).collect();
        return Ok(text(serde_json::to_string_pretty(&results).unwrap()));
    }
    let target = req(p, "target")?;
    let raw = b(p, "raw");
    let prompt = if raw { s(p, "prompt").unwrap_or_default() } else { req(p, "prompt")? };
    ask_one(ctx.hub, ctx.caller(), &target, &prompt, raw, timeout).map(text)
}

fn ask_one(hub: &Hub, caller: Option<&str>, target: &str, prompt: &str, raw: bool, timeout: Duration) -> Result<String, String> {
    let (id, slot, is_shell) = {
        let mut d = hub.lock().unwrap();
        let cws = ctx_ws(&d, caller);
        let r = d.state.find_node(target, Some(cws)).filter(|r| r.kind == NodeKind::Terminal).ok_or_else(|| not_found(target))?;
        if let Some(c) = caller {
            if c == r.id {
                return Err("você não pode mandar ask para você mesmo".into());
            }
            if !d.state.is_connected(c, &r.id) {
                return Err(format!("{} não está conectado a você. Rode `maestri list`.", quote(target)));
            }
            // ask back: quem está esperando a minha resposta recebe isto direto
            if let Some(pos) = d.pending_asks.iter().position(|pa| pa.asker == r.id && pa.target == c) {
                let pa = d.pending_asks.remove(pos);
                let me = d.state.find_terminal(c).map(|x| d.state.node_name(&x)).unwrap_or_default();
                pa.slot.fill(Ok(json!(format!("Resposta de {}:\n{}", quote(&me), prompt))));
                return Ok(format!("Entregue a {} (ele esperava esta resposta).", quote(target)));
            }
        }
        d.ensure_session(hub, &r.id)?;
        let caller_name = caller.and_then(|c| d.state.find_terminal(c)).map(|x| d.state.display_name(&x, r.ws));
        // num shell puro o prefixo viraria um comando inválido
        let is_shell = d.state.terminal(&r).command.trim().is_empty();
        let sess = d.sessions.get_mut(&r.id).ok_or("o terminal não subiu")?;
        sess.attention = false;
        if raw {
            sess.write(&session::unescape(prompt)).map_err(|e| e.to_string())?;
            drop(d);
            std::thread::sleep(Duration::from_millis(900));
            let d = hub.lock().unwrap();
            return Ok(d.sessions.get(&r.id).map(|s| s.screen_text()).unwrap_or_default());
        }
        let body = match &caller_name {
            Some(n) if !is_shell => format!("[De {}] {}", quote(n), prompt),
            _ => prompt.to_string(),
        };
        if sess.bracketed_paste() {
            let mut bytes = b"\x1b[200~".to_vec();
            bytes.extend_from_slice(body.as_bytes());
            bytes.extend_from_slice(b"\x1b[201~");
            sess.write(&bytes).map_err(|e| e.to_string())?;
        } else {
            sess.write(body.replace('\n', " ").as_bytes()).map_err(|e| e.to_string())?;
        }
        let slot = Arc::new(Slot::default());
        if let Some(c) = caller {
            d.pending_asks.push(PendingAsk { asker: c.to_string(), target: r.id.clone(), slot: slot.clone() });
        }
        (r.id.clone(), slot, is_shell)
    };
    std::thread::sleep(Duration::from_millis(150));
    {
        let mut d = hub.lock().unwrap();
        if let Some(sess) = d.sessions.get_mut(&id) {
            sess.write(b"\r").map_err(|e| e.to_string())?;
        }
    }
    let sent_at = Instant::now();
    // shell responde na hora; agente pensa entre um trecho e outro
    let idle = if is_shell { Duration::from_millis(1500) } else { Duration::from_secs(5) };
    let result = loop {
        if let Some(v) = slot.wait(Duration::from_millis(300)) {
            break v.map(|v| v.as_str().map(String::from).unwrap_or_else(|| v.to_string()));
        }
        let d = hub.lock().unwrap();
        let Some(sess) = d.sessions.get(&id) else { break Err("o terminal foi fechado".into()) };
        let screen = || sess.screen_text();
        if !sess.alive {
            break Ok(screen());
        }
        let worked = sess.last_output > sent_at;
        let quiet = sess.last_output.elapsed() >= idle;
        if worked && quiet && sent_at.elapsed() > idle.min(Duration::from_secs(3)) {
            break Ok(screen());
        }
        if !worked && sent_at.elapsed() > Duration::from_secs(25) {
            break Ok(screen());
        }
        if sent_at.elapsed() > timeout {
            break Err(format!(
                "{} ainda está trabalhando depois de {}s. Não reenvie: use `maestri check {}` e espere de novo.",
                quote(target),
                timeout.as_secs(),
                quote(target)
            ));
        }
    };
    let mut d = hub.lock().unwrap();
    d.pending_asks.retain(|pa| !Arc::ptr_eq(&pa.slot, &slot));
    // se o ask back chegou junto, ele ganha
    if slot.peek_filled() {
        if let Some(Ok(v)) = slot.take() {
            return Ok(v.as_str().map(String::from).unwrap_or_default());
        }
    }
    result
}

// ---------- roles ----------

fn role_cmd(ctx: &Ctx, p: &Value) -> Result<Value, String> {
    let action = req(p, "action")?;
    let mut d = ctx.hub.lock().unwrap();
    let ws = ctx_ws(&d, ctx.caller());
    let ws_id = d.state.workspaces[ws].id.clone();
    match action.as_str() {
        "list" => {
            let mut out = String::new();
            let local: Vec<&Role> = d.state.roles.iter().filter(|r| r.workspace.as_deref() == Some(&ws_id)).collect();
            let global: Vec<&Role> = d.state.roles.iter().filter(|r| r.workspace.is_none()).collect();
            let preview = |r: &Role| {
                let first: String = r.prompt.chars().take(90).collect();
                format!("  - {}: {}{}\n", quote(&r.name), first.replace('\n', " "), if r.prompt.chars().count() > 90 { "…" } else { "" })
            };
            out.push_str(&format!("Current workspace ({}):\n", d.state.workspaces[ws].name));
            if local.is_empty() {
                out.push_str("  (nenhum)\n");
            }
            for r in local {
                out.push_str(&preview(r));
            }
            out.push_str("\nGlobal:\n");
            if global.is_empty() {
                out.push_str("  (nenhum)\n");
            }
            for r in global {
                out.push_str(&preview(r));
            }
            Ok(text(out))
        }
        "show" => {
            let name = req(p, "name")?;
            let r = d.state.role(&name, Some(&ws_id)).ok_or_else(|| format!("role não existe: {name}"))?;
            Ok(text(format!("name: {}\nscope: {}\n\n{}", quote(&r.name), if r.workspace.is_some() { "current" } else { "global" }, r.prompt)))
        }
        "create" => {
            let name = req(p, "name")?;
            let prompt = req(p, "prompt")?;
            let scope_global = s(p, "scope").map(|v| v == "global").unwrap_or(false);
            let scope = if scope_global { None } else { Some(ws_id.clone()) };
            if d.state.roles.iter().any(|r| r.name.eq_ignore_ascii_case(&name) && r.workspace == scope) {
                return Err(format!("o role {name} já existe nesse escopo; use `role write` ou `role edit`"));
            }
            let color = s(p, "color").and_then(|c| color_value(&c)).unwrap_or_else(|| "#5E5CE6".into());
            d.state.roles.push(Role { id: new_id(), name: name.clone(), prompt, workspace: scope, color, icon: "person".into(), updated: now_ms() });
            d.changed();
            Ok(text(format!("role criado: {} ({})", quote(&name), if scope_global { "global" } else { "workspace" })))
        }
        "edit" | "write" => {
            let name = req(p, "name")?;
            // roles moram no state.json: guarda a versão anterior antes de mudar
            let _ = regente_core::files::backup(&paths::state_file());
            let idx = {
                let r = d.state.role(&name, Some(&ws_id)).ok_or_else(|| format!("role não existe: {name}"))?;
                let id = r.id.clone();
                d.state.roles.iter().position(|x| x.id == id).unwrap()
            };
            if action == "write" {
                d.state.roles[idx].prompt = req(p, "prompt")?;
            } else if let (Some(old), Some(new)) = (s(p, "old"), s(p, "new")) {
                let prompt = &d.state.roles[idx].prompt;
                let count = prompt.matches(&old).count();
                if count == 0 {
                    return Err("o texto antigo não aparece no prompt".into());
                }
                if count > 1 {
                    return Err(format!("o texto antigo aparece {count} vezes; use um trecho maior"));
                }
                d.state.roles[idx].prompt = prompt.replacen(&old, &new, 1);
            }
            if let Some(scope) = s(p, "scope") {
                d.state.roles[idx].workspace = if scope == "global" { None } else { Some(ws_id.clone()) };
            }
            if let Some(n) = s(p, "rename").filter(|n| !n.is_empty()) {
                d.state.roles[idx].name = n;
            }
            if let Some(c) = s(p, "color").and_then(|c| color_value(&c)) {
                d.state.roles[idx].color = c;
            }
            d.state.roles[idx].updated = now_ms();
            let rid = d.state.roles[idx].id.clone();
            // terminais com este role recebem os arquivos novos no próximo reinício
            let users: Vec<String> = d.state.workspaces.iter().flat_map(|w| w.floors.iter()).flat_map(|f| f.terminals.iter()).filter(|t| t.role.as_deref() == Some(&rid)).map(|t| t.name.clone()).collect();
            let restart = b(p, "restart");
            if restart {
                let ids: Vec<String> = d.state.workspaces.iter().flat_map(|w| w.floors.iter()).flat_map(|f| f.terminals.iter()).filter(|t| t.role.as_deref() == Some(&rid)).map(|t| t.id.clone()).collect();
                for id in ids {
                    let _ = d.restart_session(ctx.hub, &id);
                }
            }
            d.changed();
            let note = if users.is_empty() {
                String::new()
            } else if restart {
                format!(" Reiniciados: {}.", users.join(", "))
            } else {
                format!(" Usado por: {} (vale no próximo reinício).", users.join(", "))
            };
            Ok(text(format!("role atualizado.{note}")))
        }
        "delete" => {
            let name = req(p, "name")?;
            let _ = regente_core::files::backup(&paths::state_file());
            let id = d.state.role(&name, Some(&ws_id)).map(|r| r.id.clone()).ok_or_else(|| format!("role não existe: {name}"))?;
            d.state.roles.retain(|r| r.id != id);
            for w in &mut d.state.workspaces {
                for f in &mut w.floors {
                    for t in &mut f.terminals {
                        if t.role.as_deref() == Some(&id) {
                            t.role = None;
                        }
                    }
                }
            }
            d.changed();
            Ok(text(format!("role apagado: {}", quote(&name))))
        }
        "assign" => {
            let target = req(p, "target")?;
            let r = d.state.find_node(&target, Some(ws)).filter(|r| r.kind == NodeKind::Terminal).ok_or_else(|| not_found(&target))?;
            if let Some(c) = ctx.caller() {
                if c != r.id && !d.state.is_connected(c, &r.id) {
                    return Err(format!("{target} não está conectado a você"));
                }
            }
            let role = if b(p, "none") {
                None
            } else {
                let name = req(p, "name")?;
                Some(d.state.role(&name, Some(&ws_id)).map(|r| r.id.clone()).ok_or_else(|| format!("role não existe: {name}"))?)
            };
            d.state.terminal_mut(&r).role = role;
            d.restart_session(ctx.hub, &r.id)?;
            d.changed();
            Ok(text(format!("{} reiniciado com o role novo. O histórico do chat não sobrevive.", quote(&target))))
        }
        other => Err(format!("role {other}? use list, show, create, edit, write, delete ou assign")),
    }
}

// ---------- presets ----------

fn preset_cmd(ctx: &Ctx, p: &Value) -> Result<Value, String> {
    let action = req(p, "action")?;
    let mut d = ctx.hub.lock().unwrap();
    let show = |pr: &Preset| {
        format!(
            "name: {}\ncommand: {}\ncolor: {}\nmaestro: {}\nquick-start: {}\nrecruitable: {}",
            quote(&pr.name),
            if pr.command.is_empty() { "(shell)".to_string() } else { pr.command.clone() },
            pr.color,
            if pr.maestro { "on" } else { "off" },
            if pr.quick_start { "on" } else { "off" },
            if pr.recruitable { "on" } else { "off" }
        )
    };
    match action.as_str() {
        "list" => Ok(text(
            d.state
                .presets
                .iter()
                .map(|pr| format!("- {}: {}", quote(&pr.name), if pr.command.is_empty() { "(shell)" } else { &pr.command }))
                .collect::<Vec<_>>()
                .join("\n"),
        )),
        "show" => {
            let name = req(p, "name")?;
            let pr = d.state.preset(&name).ok_or_else(|| format!("preset não existe: {name}"))?;
            Ok(text(show(pr)))
        }
        "create" | "set" => {
            let name = req(p, "name")?;
            let exists = d.state.preset(&name).is_some();
            if action == "create" && exists {
                return Err(format!("o preset {name} já existe; use `preset set`"));
            }
            if action == "set" && !exists {
                return Err(format!("preset não existe: {name}"));
            }
            if !exists {
                d.state.presets.push(Preset { name: name.clone(), color: "#0A84FF".into(), ..Preset::default() });
            }
            let idx = d.state.presets.iter().position(|x| x.name.eq_ignore_ascii_case(&name)).unwrap();
            if let Some(c) = s(p, "command") {
                d.state.presets[idx].command = c;
            }
            if let Some(c) = s(p, "color") {
                d.state.presets[idx].color = color_value(&c).ok_or_else(|| format!("cor inválida: {c}"))?;
            }
            if let Some(v) = opt_bool(p, "maestro") {
                d.state.presets[idx].maestro = v;
            }
            if let Some(v) = opt_bool(p, "quick_start") {
                d.state.presets[idx].quick_start = v;
            }
            if let Some(v) = opt_bool(p, "recruitable") {
                d.state.presets[idx].recruitable = v;
            }
            if let Some(n) = s(p, "rename").filter(|n| !n.is_empty()) {
                if d.state.presets.iter().any(|x| x.name.eq_ignore_ascii_case(&n)) && !n.eq_ignore_ascii_case(&name) {
                    return Err(format!("já existe um preset {n}"));
                }
                d.state.presets[idx].name = n;
            }
            let out = show(&d.state.presets[idx]);
            d.changed();
            Ok(text(out))
        }
        "delete" => {
            let name = req(p, "name")?;
            let before = d.state.presets.len();
            d.state.presets.retain(|x| !x.name.eq_ignore_ascii_case(&name));
            if d.state.presets.len() == before {
                return Err(format!("preset não existe: {name}"));
            }
            d.changed();
            Ok(text(format!("preset apagado: {} (terminais já criados não mudam)", quote(&name))))
        }
        other => Err(format!("preset {other}? use list, show, create, set ou delete")),
    }
}

// ---------- andares ----------

fn floor_cmd(ctx: &Ctx, p: &Value) -> Result<Value, String> {
    let action = req(p, "action")?;
    let mut d = ctx.hub.lock().unwrap();
    let ws = ws_index(&d, s(p, "workspace").as_deref(), ctx.caller())?;
    let is_maestro_or_user = require_maestro(&d, ctx.caller()).is_ok();
    match action.as_str() {
        "list" => {
            let w = &d.state.workspaces[ws];
            let mut out = String::new();
            for (i, f) in w.floors.iter().enumerate() {
                let label = if i == 0 { format!("{} (térreo)", f.name) } else { f.name.clone() };
                out.push_str(&format!("- {} · {} · {} nós · {}\n", quote(&label), f.dir, f.terminals.len() + f.notes.len() + f.portals.len(), f.mode.as_str()));
                if let Some(b) = &f.branch {
                    out.push_str(&format!("    branch: {b}\n"));
                }
                if let Some(st) = &f.status {
                    out.push_str(&format!("    status: {} [{}]{}\n", st.text, st.state, st.progress.as_ref().map(|p| format!(" {p}")).unwrap_or_default()));
                }
                let running = f.terminals.iter().filter(|t| d.sessions.get(&t.id).map(|s| s.alive).unwrap_or(false)).count();
                if running == 0 && !f.terminals.is_empty() {
                    out.push_str("    unloaded\n");
                }
            }
            Ok(text(out))
        }
        "create" => {
            if !is_maestro_or_user {
                return Err("Este terminal não é o Maestro.".into());
            }
            let name = req(p, "name")?;
            if d.state.workspaces[ws].floor(&name).is_some() {
                return Err(format!("já existe o andar {name}"));
            }
            let base = paths::expand(&d.state.workspaces[ws].dir);
            let from = s(p, "from").map(|f| {
                let pth = paths::expand(&f);
                if pth.is_relative() { base.join(pth) } else { pth }
            });
            let mut floor = Floor { name: name.clone(), ..Floor::default() };
            let msg;
            if let Some(dir) = s(p, "dir") {
                let pth = paths::expand(&dir);
                let pth = if pth.is_relative() { base.join(pth) } else { pth };
                if !pth.is_dir() {
                    return Err(format!("a pasta não existe: {}", pth.display()));
                }
                if pth == paths::home_dir() || pth == PathBuf::from("/") {
                    return Err("essa pasta não pode virar andar".into());
                }
                floor.dir = paths::pretty(&pth);
                floor.branch = git::current_branch(&pth).filter(|_| git::is_repo(&pth));
                msg = format!("andar {} na pasta {}", quote(&name), floor.dir);
            } else {
                let src = from.clone().unwrap_or(base.clone());
                if !b(p, "no_git") && git::is_repo(&src) {
                    let repo = PathBuf::from(git::toplevel(&src).unwrap_or_else(|| src.display().to_string()));
                    let branch = s(p, "branch").unwrap_or_else(|| git::slug(&name));
                    let dest = paths::floors_dir().join(git::slug(&d.state.workspaces[ws].name)).join(git::slug(&name));
                    git::add_worktree(&repo, &dest, &branch, b(p, "existing_branch"))?;
                    floor.dir = paths::pretty(&dest);
                    floor.branch = Some(branch.clone());
                    floor.worktree_of = Some(repo.display().to_string());
                    msg = format!("andar {} criado com worktree em {} no branch {branch}", quote(&name), floor.dir);
                } else {
                    floor.dir = paths::pretty(&src);
                    msg = format!("andar {} criado sem isolamento git (pasta {})", quote(&name), floor.dir);
                }
            }
            if b(p, "copy_ground") {
                let g = d.state.workspaces[ws].floors[0].clone();
                floor.mode = g.mode;
                floor.area_mosaico = g.area_mosaico;
                floor.area_colmeia = g.area_colmeia;
            }
            d.state.workspaces[ws].floors.push(floor);
            d.changed();
            Ok(text(msg))
        }
        "status" => {
            let me = caller_ref(&d, ctx.caller());
            let fi = match s(p, "floor") {
                Some(f) => {
                    if ctx.caller.is_some() && !is_maestro_or_user {
                        return Err("só o Maestro posta status de outro andar".into());
                    }
                    floor_index(&d, ws, Some(&f), None)?
                }
                None => me.map(|r| r.floor).unwrap_or_else(|| ctx_floor(&d, None, ws)),
            };
            if b(p, "clear") {
                d.state.workspaces[ws].floors[fi].status = None;
                d.changed();
                return Ok(text("status apagado"));
            }
            let Some(t) = s(p, "text") else {
                let st = d.state.workspaces[ws].floors[fi].status.clone();
                return Ok(text(st.map(|s| format!("{} [{}]{}", s.text, s.state, s.progress.map(|p| format!(" {p}")).unwrap_or_default())).unwrap_or_else(|| "(sem status)".into())));
            };
            let state = s(p, "state").unwrap_or_else(|| "working".into());
            if !["working", "blocked", "review", "done"].contains(&state.as_str()) {
                return Err("--state: working, blocked, review ou done".into());
            }
            let text_cut: String = t.chars().take(120).collect();
            let floor = &mut d.state.workspaces[ws].floors[fi];
            let before = floor.status.as_ref().map(|s| s.state.clone());
            floor.status = Some(FloorStatus { text: text_cut.clone(), state: state.clone(), progress: s(p, "progress"), updated: now_ms() });
            let fname = floor.name.clone();
            if before.as_deref() != Some(&state) && ["blocked", "review", "done"].contains(&state.as_str()) {
                d.notify(&format!("{fname}: {state}"), &text_cut);
            }
            d.changed();
            Ok(text(format!("{fname}: {text_cut} [{state}]")))
        }
        "rename" => {
            let fi = floor_index(&d, ws, Some(&req(p, "name")?), None)?;
            let new = req(p, "new")?;
            d.state.workspaces[ws].floors[fi].name = new.clone();
            d.changed();
            Ok(text(format!("andar renomeado para {}", quote(&new))))
        }
        "set-dir" => {
            let fi = floor_index(&d, ws, Some(&req(p, "name")?), None)?;
            if d.state.workspaces[ws].floors[fi].worktree_of.is_some() {
                return Err("este andar tem worktree própria; crie outro andar".into());
            }
            let dir = req(p, "dir")?;
            if !paths::expand(&dir).is_dir() {
                return Err(format!("a pasta não existe: {dir}"));
            }
            d.state.workspaces[ws].floors[fi].dir = dir.clone();
            d.changed();
            Ok(text(format!("novos terminais do andar abrem em {dir}")))
        }
        "land" | "delete" => {
            if !is_maestro_or_user {
                return Err("Este terminal não é o Maestro.".into());
            }
            if let Some(me) = caller_ref(&d, ctx.caller()) {
                if me.floor != 0 {
                    return Err("rode do térreo: um andar não é pousado nem apagado de dentro dele".into());
                }
            }
            let name = req(p, "name")?;
            let fi = floor_index(&d, ws, Some(&name), None)?;
            if fi == 0 {
                return Err("o térreo não pode ser pousado nem apagado".into());
            }
            let fl = d.state.workspaces[ws].floors[fi].clone();
            let dir = paths::expand(&fl.dir);
            let mut msg = Vec::new();
            if action == "land" {
                let (Some(repo), Some(branch)) = (&fl.worktree_of, &fl.branch) else {
                    return Err("este andar não tem worktree para pousar".into());
                };
                msg.push(git::land(&PathBuf::from(repo), &dir, branch, s(p, "into").as_deref())?);
                if b(p, "keep_floor") {
                    return Ok(text(msg.join("\n")));
                }
            }
            // apagar/pousar: tira terminais e a worktree
            for t in &fl.terminals {
                d.kill_session(&t.id);
                d.state.disconnect_everywhere(&t.id);
            }
            if let Some(repo) = &fl.worktree_of {
                if !b(p, "keep_folder") {
                    match git::remove_worktree(&PathBuf::from(repo), &dir, b(p, "force")) {
                        Ok(()) => msg.push(format!("worktree removida: {}", fl.dir)),
                        Err(e) if !b(p, "force") => return Err(format!("{e}\n(nada foi apagado; commit/stash ou use --force)")),
                        Err(e) => msg.push(format!("aviso: {e}")),
                    }
                }
                let delete_branch = (action == "delete" && !b(p, "keep_branch")) || (action == "land" && b(p, "delete_branch"));
                if delete_branch {
                    if let Some(br) = &fl.branch {
                        match git::delete_branch(&PathBuf::from(repo), br) {
                            Ok(()) => msg.push(format!("branch {br} apagado")),
                            Err(e) => msg.push(format!("branch {br} mantido: {e}")),
                        }
                    }
                }
            }
            d.state.workspaces[ws].floors.remove(fi);
            let first = d.state.workspaces[ws].floors[0].id.clone();
            if !d.state.workspaces[ws].floors.iter().any(|f| f.id == d.state.workspaces[ws].active_floor) {
                d.state.workspaces[ws].active_floor = first;
            }
            msg.push(format!("andar {} {}", quote(&fl.name), if action == "land" { "pousado" } else { "apagado" }));
            d.changed();
            Ok(text(msg.join("\n")))
        }
        "unload" => {
            let fi = floor_index(&d, ws, Some(&req(p, "name")?), None)?;
            let ids: Vec<String> = d.state.workspaces[ws].floors[fi].terminals.iter().map(|t| t.id.clone()).collect();
            let n = ids.iter().filter(|id| d.sessions.contains_key(*id)).count();
            for id in ids {
                d.kill_session(&id);
            }
            d.changed();
            Ok(text(format!("{n} terminais parados; sobem de novo ao abrir o andar ou num ask")))
        }
        other => Err(format!("floor {other}? use list, create, status, rename, set-dir, land, delete ou unload")),
    }
}

// ---------- workspaces ----------

fn workspace_cmd(ctx: &Ctx, p: &Value) -> Result<Value, String> {
    let action = req(p, "action")?;
    let mut d = ctx.hub.lock().unwrap();
    match action.as_str() {
        "list" => {
            let mine = ctx_ws(&d, ctx.caller());
            Ok(text(
                d.state
                    .workspaces
                    .iter()
                    .enumerate()
                    .map(|(i, w)| {
                        let running = w.floors.iter().flat_map(|f| &f.terminals).any(|t| d.sessions.get(&t.id).map(|s| s.alive).unwrap_or(false));
                        format!("- {} · {} · {} andares{}{}", quote(&w.name), w.dir, w.floors.len(), if i == mine { " · (você está aqui)" } else { "" }, if running { "" } else { " · unloaded" })
                    })
                    .collect::<Vec<_>>()
                    .join("\n"),
            ))
        }
        "create" => {
            require_maestro(&d, ctx.caller())?;
            let name = req(p, "name")?;
            let dir = req(p, "dir")?;
            if d.state.ws_index(&name).is_some() {
                return Err(format!("já existe o workspace {name}"));
            }
            let pth = paths::expand(&dir);
            if !pth.is_dir() {
                return Err(format!("a pasta precisa existir antes: {dir}"));
            }
            let mut ws = Workspace::new(&name, &paths::pretty(&pth));
            if let Some(src) = s(p, "from") {
                let si = d.state.ws_index(&src).ok_or_else(|| format!("workspace não encontrado: {src}"))?;
                let source = d.state.workspaces[si].clone();
                let old = source.dir.clone();
                let new = paths::pretty(&pth);
                let retarget = |v: &str| if v.starts_with(&old) { format!("{new}{}", &v[old.len()..]) } else { v.to_string() };
                ws.floors = source
                    .floors
                    .iter()
                    .map(|f| {
                        let mut f = f.clone();
                        f.id = new_id();
                        f.dir = retarget(&f.dir);
                        f.worktree_of = None;
                        f.branch = None;
                        f.status = None;
                        let mut ids = std::collections::HashMap::new();
                        for t in &mut f.terminals {
                            let nid = new_id();
                            ids.insert(t.id.clone(), nid.clone());
                            t.id = nid;
                            t.dir = retarget(&t.dir);
                            t.recruited_by = None;
                        }
                        for n in &mut f.notes {
                            let nid = new_id();
                            ids.insert(n.id.clone(), nid.clone());
                            n.id = nid;
                        }
                        for pt in &mut f.portals {
                            let nid = new_id();
                            ids.insert(pt.id.clone(), nid.clone());
                            pt.id = nid;
                        }
                        for ft in &mut f.filetrees {
                            ft.id = new_id();
                            ft.dir = retarget(&ft.dir);
                        }
                        f.connections = f
                            .connections
                            .iter()
                            .filter_map(|c| Some(Connection { a: ids.get(&c.a)?.clone(), b: ids.get(&c.b)?.clone() }))
                            .collect();
                        f
                    })
                    .collect();
                ws.active_floor = ws.floors[0].id.clone();
                // notas copiadas ganham arquivo próprio
                for f in &mut ws.floors {
                    for n in &mut f.notes {
                        let content = std::fs::read_to_string(paths::expand(&n.path)).unwrap_or_default();
                        let path = paths::notes_dir().join(format!("{}.md", n.id));
                        let _ = std::fs::create_dir_all(paths::notes_dir());
                        let _ = std::fs::write(&path, content);
                        n.path = path.display().to_string();
                    }
                }
            }
            d.state.workspaces.push(ws);
            d.changed();
            Ok(text(format!("workspace {} criado em {dir}", quote(&name))))
        }
        "rename" => {
            let wi = ws_index(&d, Some(&req(p, "name")?), None)?;
            let new = req(p, "new")?;
            if d.state.ws_index(&new).map(|i| i != wi).unwrap_or(false) {
                return Err(format!("já existe o workspace {new}"));
            }
            d.state.workspaces[wi].name = new.clone();
            d.changed();
            Ok(text(format!("workspace renomeado para {}", quote(&new))))
        }
        "unload" => {
            let wi = ws_index(&d, Some(&req(p, "name")?), None)?;
            if wi == ctx_ws(&d, ctx.caller()) && ctx.caller.is_some() {
                return Err("não dá para descarregar o workspace em que você está".into());
            }
            let ids: Vec<String> = d.state.workspaces[wi].floors.iter().flat_map(|f| f.terminals.iter().map(|t| t.id.clone())).collect();
            let n = ids.iter().filter(|id| d.sessions.contains_key(*id)).count();
            if n == 0 {
                return Err("nada rodando nesse workspace".into());
            }
            for id in ids {
                d.kill_session(&id);
            }
            d.changed();
            Ok(text(format!("{n} terminais parados")))
        }
        "delete" => {
            // só pela interface/usuário, nunca por um agente
            if ctx.caller.is_some() {
                return Err("workspaces só são apagados pelo usuário, na interface".into());
            }
            let wi = ws_index(&d, Some(&req(p, "name")?), None)?;
            if d.state.workspaces.len() == 1 {
                return Err("precisa sobrar pelo menos um workspace".into());
            }
            let ids: Vec<String> = d.state.workspaces[wi].floors.iter().flat_map(|f| f.terminals.iter().map(|t| t.id.clone())).collect();
            for id in ids {
                d.kill_session(&id);
            }
            d.state.workspaces.remove(wi);
            if d.state.ws_index(&d.state.active_workspace.clone()).is_none() {
                d.state.active_workspace = d.state.workspaces[0].id.clone();
            }
            d.changed();
            Ok(text("workspace apagado (as pastas no disco não foram tocadas)"))
        }
        other => Err(format!("workspace {other}? use list, create, rename ou unload")),
    }
}
