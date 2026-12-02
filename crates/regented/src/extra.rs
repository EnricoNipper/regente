//! Notas, portais, fluxos fixos, arquivos de configuração, estatísticas e listagem
//! de pastas.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use regente_core::model::*;
use regente_core::{files, flow, paths};
use serde_json::{json, Value};

use crate::daemon::{Daemon, Hub};
use crate::handlers::{handle, Ctx};
use crate::util::*;

fn reach_ok(d: &Daemon, caller: Option<&str>, id: &str) -> bool {
    match caller {
        None => true,
        Some(c) => crate::handlers::reach(d, c).iter().any(|x| x == id),
    }
}

// ---------- notas ----------

fn note_content(n: &Note) -> String {
    std::fs::read_to_string(paths::expand(&n.path)).unwrap_or_default()
}

fn write_note_file(n: &Note, content: &str) -> Result<(), String> {
    let p = paths::expand(&n.path);
    if let Some(dir) = p.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    std::fs::write(&p, content).map_err(|e| format!("{}: {e}", p.display()))
}

fn find_note(d: &Daemon, caller: Option<&str>, name: &str) -> Result<NodeRef, String> {
    let ws = ctx_ws(d, caller);
    let r = d
        .state
        .find_node(name, Some(ws))
        .filter(|r| r.kind == NodeKind::Note)
        .ok_or_else(|| format!("nota não encontrada: {}. Rode `maestri list`.", quote(name)))?;
    if !reach_ok(d, caller, &r.id) {
        return Err(format!("a nota {} não está conectada a você", quote(name)));
    }
    Ok(r)
}

/// Depois de gravar: renomeia pela primeira linha (se o nome não for fixo).
fn maybe_rename(d: &mut Daemon, r: &NodeRef, content: &str) -> Option<String> {
    let n = &d.state.workspaces[r.ws].floors[r.floor].notes[r.index];
    if n.fixed_name {
        return None;
    }
    let wanted = note_name_from(content);
    if wanted == n.name {
        return None;
    }
    let unique = d.state.workspaces[r.ws].unique_name(&wanted);
    d.state.workspaces[r.ws].floors[r.floor].notes[r.index].name = unique.clone();
    Some(unique)
}

pub fn note(ctx: &Ctx, p: &Value) -> Result<Value, String> {
    let action = req(p, "action")?;
    let caller = ctx.caller.as_deref();
    let mut d = ctx.hub.lock().unwrap();
    match action.as_str() {
        "create" | "import" => {
            let ws = ws_index(&d, s(p, "workspace").as_deref(), caller)?;
            let fi = floor_index(&d, ws, s(p, "floor").as_deref(), caller)?;
            let mut n = Note::default();
            let content;
            if action == "import" {
                let file = paths::expand(&req(p, "file")?);
                let file = if file.is_relative() {
                    caller_ref(&d, caller).map(|r| paths::expand(&d.state.terminal(&r).dir).join(&file)).unwrap_or(file)
                } else {
                    file
                };
                content = std::fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))?;
                if b(p, "copy") {
                    n.path = paths::notes_dir().join(format!("{}.md", n.id)).display().to_string();
                    write_note_file(&n, &content)?;
                } else {
                    n.path = file.display().to_string();
                }
                n.name = s(p, "name").unwrap_or_else(|| file.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "Nota".into()));
                n.fixed_name = true;
            } else {
                content = s(p, "content").unwrap_or_default();
                n.path = paths::notes_dir().join(format!("{}.md", n.id)).display().to_string();
                write_note_file(&n, &content)?;
                match s(p, "name").filter(|v| !v.trim().is_empty()) {
                    Some(name) => {
                        n.name = name;
                        n.fixed_name = true;
                    }
                    None => n.name = if content.trim().is_empty() { "Nota".into() } else { note_name_from(&content) },
                }
            }
            n.name = d.state.workspaces[ws].unique_name(&n.name);
            n.stack = s(p, "stack");
            if let Some(c) = s(p, "color") {
                n.color = color_value(&c).ok_or_else(|| format!("cor inválida: {c}"))?;
            }
            // à esquerda de quem criou
            if let Some(cr) = caller_ref(&d, caller) {
                let t = d.state.terminal(&cr);
                let count = d.state.connections_of(&t.id).len() as f64;
                n.canvas = Rect::new(t.canvas.x - 360.0, t.canvas.y + count * 40.0, 320.0, 260.0);
            } else if let (Some(x), Some(y)) = (f(p, "x"), f(p, "y")) {
                n.canvas.x = x;
                n.canvas.y = y;
            }
            let name = n.name.clone();
            let id = n.id.clone();
            d.state.workspaces[ws].floors[fi].notes.push(n);
            if let Some(cr) = caller_ref(&d, caller) {
                let me = d.state.find_node_by_id(&id).unwrap();
                d.state.connect(&cr, &me);
            }
            d.changed();
            Ok(json!({ "text": format!("nota criada: {}", quote(&name)), "name": name, "id": id }))
        }
        "read" => {
            let r = find_note(&d, caller, &req(p, "name")?)?;
            let n = &d.state.workspaces[r.ws].floors[r.floor].notes[r.index];
            let content = note_content(n);
            let offset = p.get("offset").and_then(Value::as_u64).unwrap_or(1).max(1) as usize;
            let limit = p.get("limit").and_then(Value::as_u64).map(|v| v as usize);
            let lines: Vec<String> = content
                .lines()
                .enumerate()
                .skip(offset - 1)
                .take(limit.unwrap_or(usize::MAX))
                .map(|(i, l)| format!("{:>6}\t{l}", i + 1))
                .collect();
            Ok(text(if lines.is_empty() { "(nota vazia)".to_string() } else { lines.join("\n") }))
        }
        "get" => {
            // interface: conteúdo cru por id
            let id = req(p, "id")?;
            let r = d.state.find_node_by_id(&id).filter(|r| r.kind == NodeKind::Note).ok_or("nota não existe")?;
            let n = &d.state.workspaces[r.ws].floors[r.floor].notes[r.index];
            Ok(json!({ "content": note_content(n), "path": n.path, "locked": n.locked }))
        }
        "write" | "edit" | "save" => {
            let r = if action == "save" {
                d.state.find_node_by_id(&req(p, "id")?).filter(|r| r.kind == NodeKind::Note).ok_or("nota não existe")?
            } else {
                find_note(&d, caller, &req(p, "name")?)?
            };
            let n = d.state.workspaces[r.ws].floors[r.floor].notes[r.index].clone();
            if n.locked && action != "save" {
                return Err(format!("a nota {} está travada (locked); só o usuário destrava", quote(&n.name)));
            }
            let content = match action.as_str() {
                "edit" => {
                    let old = req(p, "old")?;
                    let new = s(p, "new").unwrap_or_default();
                    let cur = note_content(&n);
                    let count = cur.matches(&old).count();
                    if count == 0 {
                        return Err("o texto antigo não aparece na nota".into());
                    }
                    if count > 1 {
                        return Err(format!("o texto antigo aparece {count} vezes; use um trecho maior"));
                    }
                    cur.replacen(&old, &new, 1)
                }
                _ => s(p, "content").unwrap_or_default(),
            };
            write_note_file(&n, &content)?;
            let renamed = maybe_rename(&mut d, &r, &content);
            if let Some(v) = opt_bool(p, "locked") {
                d.state.workspaces[r.ws].floors[r.floor].notes[r.index].locked = v;
            }
            d.changed();
            d.broadcast("note", json!({ "id": n.id }));
            Ok(text(match renamed {
                Some(new) => format!("nota gravada; o nome mudou para {}", quote(&new)),
                None => "nota gravada".into(),
            }))
        }
        "delete" => {
            if let Some(stack) = s(p, "stack") {
                let ws = ctx_ws(&d, caller);
                let mut removed = Vec::new();
                for fl in &mut d.state.workspaces[ws].floors {
                    fl.notes.retain(|n| {
                        if n.stack.as_deref() == Some(&stack) {
                            removed.push(n.id.clone());
                            false
                        } else {
                            true
                        }
                    });
                }
                for id in &removed {
                    d.state.disconnect_everywhere(id);
                }
                d.changed();
                return Ok(text(format!("fichário {} apagado ({} notas)", quote(&stack), removed.len())));
            }
            let r = find_note(&d, caller, &req(p, "name")?)?;
            let n = d.state.workspaces[r.ws].floors[r.floor].notes.remove(r.index);
            d.state.disconnect_everywhere(&n.id);
            // o arquivo de uma nota importada é do usuário: fica
            if paths::expand(&n.path).starts_with(paths::notes_dir()) {
                let _ = files::backup(&paths::expand(&n.path));
                let _ = std::fs::remove_file(paths::expand(&n.path));
            }
            d.changed();
            Ok(text(format!("nota {} apagada", quote(&n.name))))
        }
        "stack" | "unstack" => {
            let r = find_note(&d, caller, &req(p, "name")?)?;
            let stack = if action == "stack" { Some(s(p, "stack").unwrap_or_else(|| "Fichário".into())) } else { None };
            d.state.workspaces[r.ws].floors[r.floor].notes[r.index].stack = stack.clone();
            d.changed();
            Ok(text(match stack {
                Some(st) => format!("nota no fichário {}", quote(&st)),
                None => "nota fora do fichário".into(),
            }))
        }
        other => Err(format!("note {other}? use create, import, read, write, edit, delete, stack ou unstack")),
    }
}

// ---------- portais ----------

pub fn portal(ctx: &Ctx, p: &Value) -> Result<Value, String> {
    let action = req(p, "action")?;
    let caller = ctx.caller.as_deref();
    match action.as_str() {
        "create" => {
            let url = req(p, "url")?;
            let (w, h) = s(p, "size")
                .and_then(|v| v.split_once('x').and_then(|(a, b)| Some((a.trim().parse().ok()?, b.trim().parse().ok()?))))
                .unwrap_or((1280u32, 800u32));
            let (id, name) = {
                let mut d = ctx.hub.lock().unwrap();
                let ws = ctx_ws(&d, caller);
                let fi = floor_index(&d, ws, s(p, "floor").as_deref(), caller)?;
                let name = d.state.workspaces[ws].unique_name(&s(p, "name").unwrap_or_else(|| "Portal".into()));
                let mut pt = Portal { name: name.clone(), url: url.clone(), width: w, height: h, ..Portal::default() };
                if let Some(cr) = caller_ref(&d, caller) {
                    let t = d.state.terminal(&cr);
                    pt.canvas = Rect::new(t.canvas.x + t.canvas.w + 60.0, t.canvas.y, 560.0, 380.0);
                }
                let id = pt.id.clone();
                d.state.workspaces[ws].floors[fi].portals.push(pt);
                if let Some(cr) = caller_ref(&d, caller) {
                    let me = d.state.find_node_by_id(&id).unwrap();
                    d.state.connect(&cr, &me);
                }
                d.changed();
                (id, name)
            };
            let opened = Daemon::ui_call(ctx.hub, "portal.open", json!({ "id": id, "name": name, "url": url, "width": w, "height": h }), Duration::from_secs(20));
            Ok(text(match opened {
                Ok(_) => format!("portal criado: {}", quote(&name)),
                Err(e) => format!("portal criado: {} (a janela abre quando o app estiver aberto: {e})", quote(&name)),
            }))
        }
        _ => {
            let name = req(p, "name")?;
            let (pt, r) = {
                let d = ctx.hub.lock().unwrap();
                let ws = ctx_ws(&d, caller);
                let r = d.state.find_node(&name, Some(ws)).filter(|r| r.kind == NodeKind::Portal).ok_or_else(|| format!("portal não encontrado: {}", quote(&name)))?;
                if !reach_ok(&d, caller, &r.id) {
                    return Err(format!("o portal {} não está conectado a você", quote(&name)));
                }
                (d.state.workspaces[r.ws].floors[r.floor].portals[r.index].clone(), r)
            };
            if action == "close" {
                let _ = Daemon::ui_call(ctx.hub, "portal.close", json!({ "id": pt.id }), Duration::from_secs(5));
                let mut d = ctx.hub.lock().unwrap();
                if let Some(r) = d.state.find_node_by_id(&r.id) {
                    d.state.workspaces[r.ws].floors[r.floor].portals.remove(r.index);
                }
                d.state.disconnect_everywhere(&pt.id);
                d.changed();
                return Ok(text(format!("portal {} fechado", quote(&name))));
            }
            if action == "edit" || action == "navigate" {
                let url = s(p, "url").ok_or("falta a URL")?;
                let mut d = ctx.hub.lock().unwrap();
                if let Some(r) = d.state.find_node_by_id(&pt.id) {
                    d.state.workspaces[r.ws].floors[r.floor].portals[r.index].url = url.clone();
                }
                d.changed();
            }
            let args = p.get("args").cloned().unwrap_or(json!([]));
            let timeout = Duration::from_secs(p.get("timeout").and_then(Value::as_u64).unwrap_or(30).clamp(2, 300));
            let out = Daemon::ui_call(
                ctx.hub,
                "portal.op",
                json!({ "id": pt.id, "name": pt.name, "url": s(p, "url").unwrap_or(pt.url.clone()), "width": pt.width, "height": pt.height, "op": action, "args": args }),
                timeout,
            )?;
            // portal que mudou de página: guarda a URL nova
            if let Some(u) = out.get("url").and_then(Value::as_str) {
                let mut d = ctx.hub.lock().unwrap();
                if let Some(r) = d.state.find_node_by_id(&pt.id) {
                    if d.state.workspaces[r.ws].floors[r.floor].portals[r.index].url != u {
                        d.state.workspaces[r.ws].floors[r.floor].portals[r.index].url = u.to_string();
                        d.changed();
                    }
                }
            }
            Ok(match out.get("text") {
                Some(_) => out,
                None => text(match &out {
                    Value::String(s) => s.clone(),
                    Value::Null => "ok".into(),
                    v => serde_json::to_string_pretty(v).unwrap_or_default(),
                }),
            })
        }
    }
}

// ---------- fluxos fixos ----------

fn flow_files() -> Vec<PathBuf> {
    let dir = paths::flows_dir();
    let _ = std::fs::create_dir_all(&dir);
    let mut list: Vec<PathBuf> = std::fs::read_dir(&dir)
        .map(|rd| rd.filter_map(|e| e.ok().map(|e| e.path())).filter(|p| matches!(p.extension().and_then(|e| e.to_str()), Some("yaml") | Some("yml"))).collect())
        .unwrap_or_default();
    // exemplos: cada um é criado uma vez só (apagar não traz de volta)
    for (name, body) in [("oficina", flow::EXAMPLE_OFICINA), ("feature", flow::EXAMPLE_FEATURE)] {
        let marker = dir.join(format!(".exemplo-{name}"));
        let legacy = name == "oficina" && dir.join(".exemplo-criado").exists();
        let path = dir.join(format!("{name}.yaml"));
        if !marker.exists() && !legacy && !path.exists() {
            let _ = std::fs::write(&path, body);
            list.push(path);
        }
        let _ = std::fs::write(&marker, "");
    }
    list.sort();
    list
}

fn flow_path(name: &str) -> Result<PathBuf, String> {
    let name = name.trim().trim_end_matches(".yaml").trim_end_matches(".yml");
    if name.is_empty() || name.contains('/') || name.contains("..") {
        return Err("nome de fluxo inválido".into());
    }
    for p in flow_files() {
        if p.file_stem().map(|s| s == name).unwrap_or(false) {
            return Ok(p);
        }
        // também acha pelo `nome:` de dentro
        if let Ok(f) = std::fs::read_to_string(&p).ok().as_deref().map(flow::parse).transpose() {
            if f.map(|f| f.nome == name).unwrap_or(false) {
                return Ok(p);
            }
        }
    }
    Err(format!("fluxo não encontrado: {name}. Rode `regente flow list`."))
}

pub fn flow(ctx: &Ctx, p: &Value) -> Result<Value, String> {
    let action = req(p, "action")?;
    match action.as_str() {
        "list" => {
            let mut items = Vec::new();
            let mut lines = Vec::new();
            for path in flow_files() {
                let content = std::fs::read_to_string(&path).unwrap_or_default();
                match flow::parse(&content) {
                    Ok(f) => {
                        lines.push(format!("- {} · {} terminais · {}{}", f.nome, f.terminais.len(), f.descricao, if f.parametros.is_empty() { String::new() } else { format!(" · parâmetros: {}", f.parametros.iter().map(|p| format!("--{p}")).collect::<Vec<_>>().join(" ")) }));
                        items.push(json!({ "name": f.nome, "file": path.display().to_string(), "description": f.descricao, "params": f.parametros, "defaults": f.padroes, "terminals": f.terminais.len(), "valid": true }));
                    }
                    Err(e) => {
                        lines.push(format!("- {} · inválido: {e}", path.display()));
                        items.push(json!({ "name": path.file_stem().map(|s| s.to_string_lossy().to_string()), "file": path.display().to_string(), "valid": false, "error": e }));
                    }
                }
            }
            Ok(json!({ "text": if lines.is_empty() { "nenhum fluxo".into() } else { lines.join("\n") }, "items": items }))
        }
        "show" => {
            let path = flow_path(&req(p, "name")?)?;
            Ok(text(std::fs::read_to_string(&path).map_err(|e| e.to_string())?))
        }
        "validate" => {
            let content = match s(p, "content") {
                Some(c) => c,
                None => std::fs::read_to_string(flow_path(&req(p, "name")?)?).map_err(|e| e.to_string())?,
            };
            let f = flow::parse(&content)?;
            Ok(text(format!("ok: {} ({} terminais, {} roles)", f.nome, f.terminais.len(), f.roles.len())))
        }
        "save" => {
            let content = req(p, "content")?;
            let f = flow::parse(&content)?;
            let file = match s(p, "file") {
                Some(path) => {
                    let pb = PathBuf::from(&path);
                    if !pb.starts_with(paths::flows_dir()) {
                        return Err("fluxos ficam em ~/.config/regente/fluxos".into());
                    }
                    pb
                }
                None => paths::flows_dir().join(format!("{}.yaml", crate::git::slug(&f.nome))),
            };
            let info = files::write(&file, &content, p.get("mtime").and_then(Value::as_u64).unwrap_or(0))?;
            Ok(json!({ "text": format!("fluxo salvo: {}", file.display()), "file": info.path, "mtime": info.mtime }))
        }
        "delete" => {
            let path = flow_path(&req(p, "name")?)?;
            files::delete(&path)?;
            Ok(text(format!("fluxo apagado (cópia em {})", paths::pretty(&paths::backup_dir()))))
        }
        "run" => run_flow(ctx, p),
        other => Err(format!("flow {other}? use list, show, validate, save, delete ou run")),
    }
}

fn run_flow(ctx: &Ctx, p: &Value) -> Result<Value, String> {
    {
        let d = ctx.hub.lock().unwrap();
        if let Some(c) = ctx.caller.as_deref() {
            let maestro = d.state.find_terminal(c).map(|r| d.state.terminal(&r).maestro).unwrap_or(false);
            if !maestro {
                return Err("só o Maestro (ou você, fora de um terminal) roda fluxos".into());
            }
        }
    }
    let path = flow_path(&req(p, "name")?)?;
    let fl = flow::parse(&std::fs::read_to_string(&path).map_err(|e| e.to_string())?)?;
    let given: BTreeMap<String, String> = p
        .get("params")
        .and_then(Value::as_object)
        .map(|m| m.iter().map(|(k, v)| (k.clone(), v.as_str().map(String::from).unwrap_or_else(|| v.to_string()))).collect())
        .unwrap_or_default();
    let vars = flow::bind(&fl, &given)?;
    let r = |t: &str| flow::render(t, &vars);
    let ro = |t: &Option<String>| t.as_deref().map(|v| flow::render(v, &vars)).transpose();
    // passos rodam como o usuário (sem o terminal que chamou), com a validação normal
    let me = Ctx { hub: ctx.hub, client: ctx.client, caller: None };
    let mut log = Vec::new();

    let ws_name = match ro(&fl.workspace)? {
        Some(w) => Some(w),
        None => {
            let d = ctx.hub.lock().unwrap();
            let wi = ctx_ws(&d, ctx.caller.as_deref());
            Some(d.state.workspaces[wi].name.clone())
        }
    };

    for role in &fl.roles {
        let exists = {
            let d = ctx.hub.lock().unwrap();
            let wi = ws_name.as_deref().and_then(|w| d.state.ws_index(w)).unwrap_or(0);
            d.state.role(&role.nome, Some(&d.state.workspaces[wi].id)).is_some()
        };
        let scope = role.escopo.clone().unwrap_or_else(|| "global".into());
        let prompt = r(&role.prompt)?;
        if !exists {
            handle(&me, "role", &json!({ "action": "create", "name": role.nome, "prompt": prompt, "scope": scope }))?;
            log.push(format!("role criado: {}", role.nome));
        } else if role.atualizar {
            handle(&me, "role", &json!({ "action": "write", "name": role.nome, "prompt": prompt }))?;
            log.push(format!("role atualizado: {}", role.nome));
        } else {
            log.push(format!("role já existe: {}", role.nome));
        }
    }

    let floor_name = ro(&fl.andar)?;
    if let Some(fname) = &floor_name {
        let exists = {
            let d = ctx.hub.lock().unwrap();
            let wi = ws_name.as_deref().and_then(|w| d.state.ws_index(w)).unwrap_or(0);
            d.state.workspaces[wi].floor(fname).is_some()
        };
        if !exists {
            let mut params = json!({ "action": "create", "name": fname, "workspace": ws_name });
            match ro(&fl.worktree_de)? {
                Some(src) => params["from"] = json!(src),
                None => params["no_git"] = json!(true),
            }
            let out = handle(&me, "floor", &params)?;
            log.push(out["text"].as_str().unwrap_or("andar criado").to_string());
        }
        handle(&me, "floor.select", &json!({ "floor": fname, "workspace": ws_name }))?;
    }
    let floor_param = floor_name.clone();
    if let Some(m) = &fl.modo {
        handle(&me, "view", &json!({ "mode": m, "floor": floor_param, "workspace": ws_name }))?;
    }
    if let Some(a) = &fl.areas {
        let mode = fl.modo.clone();
        handle(&me, "area", &json!({ "preset": a, "floor": floor_param, "workspace": ws_name, "mode": mode }))?;
    }

    for n in &fl.notas {
        let name = r(&n.nome)?;
        let exists = {
            let d = ctx.hub.lock().unwrap();
            let wi = ws_name.as_deref().and_then(|w| d.state.ws_index(w)).unwrap_or(0);
            d.state.find_node(&name, Some(wi)).map(|x| x.kind == NodeKind::Note).unwrap_or(false)
        };
        if !exists {
            handle(&me, "note", &json!({ "action": "create", "name": name, "content": r(&n.conteudo)?, "floor": floor_param, "workspace": ws_name }))?;
            log.push(format!("nota: {name}"));
        }
    }

    let mut to_send = Vec::new();
    for t in &fl.terminais {
        let name = r(&t.nome)?;
        let tfloor = ro(&t.andar)?.or(floor_param.clone());
        let existing = {
            let d = ctx.hub.lock().unwrap();
            let wi = ws_name.as_deref().and_then(|w| d.state.ws_index(w)).unwrap_or(0);
            d.state.find_node(&name, Some(wi)).filter(|x| x.kind == NodeKind::Terminal && x.ws == wi).map(|x| x.id)
        };
        if existing.is_some() && fl.reaproveitar {
            log.push(format!("terminal já existe: {name}"));
            continue;
        }
        let (sm, sc) = t.tamanho.as_ref().map(|s| s.resolve()).unwrap_or(("1x1".into(), "normal".into()));
        let mut params = json!({
            "name": name, "preset": t.preset, "role": t.role, "floor": tfloor, "workspace": ws_name,
            "size_mosaico": sm, "size_colmeia": sc, "maestro": t.maestro,
        });
        if let Some(c) = ro(&t.comando)? {
            params["command"] = json!(c);
        }
        if let Some(dir) = ro(&t.dir)? {
            params["dir"] = json!(dir);
        }
        if let Some(c) = &t.cor {
            params["color"] = json!(c);
        }
        if let Some(a) = t.fixar {
            params["pin"] = json!(a);
        }
        let out = handle(&me, "term.create", &params)?;
        let id = out["id"].as_str().unwrap_or_default().to_string();
        log.push(format!("terminal: {name}"));
        if let Some(text) = ro(&t.enviar)? {
            to_send.push((id, text));
        }
    }

    for c in &fl.conexoes {
        let (a, bb) = (r(&c[0])?, r(&c[1])?);
        match handle(&me, "connect", &json!({ "a": a, "b": bb })) {
            Ok(_) => log.push(format!("conexão: {a} ⇄ {bb}")),
            Err(e) => log.push(format!("conexão {a} ⇄ {bb} falhou: {e}")),
        }
    }
    for n in &fl.notas {
        let name = r(&n.nome)?;
        for other in &n.conectar {
            let other = r(other)?;
            if let Err(e) = handle(&me, "connect", &json!({ "a": name, "b": other })) {
                log.push(format!("conexão {name} ⇄ {other} falhou: {e}"));
            }
        }
    }

    if !to_send.is_empty() {
        let hub = ctx.hub.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(5));
            let mut d = hub.lock().unwrap();
            for (id, text) in to_send {
                if let Some(s) = d.sessions.get_mut(&id) {
                    let _ = s.write(text.as_bytes());
                    let _ = s.write(b"\r");
                }
            }
        });
    }
    Ok(text(format!("fluxo {} pronto:\n{}", fl.nome, log.iter().map(|l| format!("  · {l}")).collect::<Vec<_>>().join("\n"))))
}

// ---------- arquivos de configuração (skills, subagentes, fluxos) ----------

/// Templates de artefato que vêm com o Regente (pasta `templates/` do repositório).
const EXAMPLE_TEMPLATES: &[(&str, &str)] = &[
    ("analise.md", include_str!("../../../templates/analise.md")),
    ("analise.html", include_str!("../../../templates/analise.html")),
    ("evidencia.md", include_str!("../../../templates/evidencia.md")),
    ("evidencia.html", include_str!("../../../templates/evidencia.html")),
    ("mapa.md", include_str!("../../../templates/mapa.md")),
    ("mapa.html", include_str!("../../../templates/mapa.html")),
    ("plano.md", include_str!("../../../templates/plano.md")),
    ("plano.html", include_str!("../../../templates/plano.html")),
    ("runbook.md", include_str!("../../../templates/runbook.md")),
    ("runbook.html", include_str!("../../../templates/runbook.html")),
    ("tracker.md", include_str!("../../../templates/tracker.md")),
    ("tracker.html", include_str!("../../../templates/tracker.html")),
];

/// Na primeira vez, põe os templates de exemplo na pasta (sem sobrescrever nada).
fn ensure_templates(dir: &Path) {
    let marker = dir.join(".exemplos-instalados");
    if marker.exists() {
        return;
    }
    let _ = std::fs::create_dir_all(dir);
    for (name, body) in EXAMPLE_TEMPLATES {
        let path = dir.join(name);
        if !path.exists() {
            let _ = std::fs::write(&path, body);
        }
    }
    let _ = std::fs::write(&marker, "");
}

/// Pastas que a tela de configuração pode ler e gravar.
fn roots(d: &Daemon) -> Vec<(String, String, PathBuf)> {
    let home = paths::home_dir();
    let mut out = vec![
        ("skills".to_string(), "global · Claude".to_string(), home.join(".claude/skills")),
        ("skills".to_string(), "global · Kiro".to_string(), home.join(".kiro/skills")),
        ("subagents".to_string(), "global · Claude".to_string(), home.join(".claude/agents")),
        ("flows".to_string(), "Regente".to_string(), paths::flows_dir()),
        ("templates".to_string(), "Regente".to_string(), paths::templates_dir()),
    ];
    let mut dirs: Vec<(String, PathBuf)> = Vec::new();
    for w in &d.state.workspaces {
        let mut cands = vec![paths::expand(&w.dir)];
        cands.extend(w.floors.iter().map(|f| paths::expand(&f.dir)));
        for c in cands {
            if c != home && !dirs.iter().any(|(_, x)| x == &c) {
                dirs.push((w.name.clone(), c));
            }
        }
    }
    for (ws, dir) in dirs {
        let label = format!("{ws} · {}", paths::pretty(&dir));
        out.push(("skills".into(), label.clone(), dir.join(".claude/skills")));
        out.push(("skills".into(), label.clone(), dir.join(".kiro/skills")));
        out.push(("subagents".into(), label, dir.join(".claude/agents")));
    }
    out
}

/// Uma skill ou um subagente que vem de um plugin do Claude Code (só leitura).
struct PluginEntry {
    plugin: String,
    main: PathBuf,
    dir: PathBuf,
}

/// Plugins do Claude Code ligados em `~/.claude/settings.json`, com as skills e os
/// subagentes de cada um (pelo manifesto `.claude-plugin/plugin.json`, ou pelas
/// pastas `skills/*/SKILL.md` e `agents/*.md` quando o manifesto não lista).
fn plugin_entries(kind: &str) -> Vec<PluginEntry> {
    let home = paths::home_dir();
    let read_json = |p: PathBuf| std::fs::read_to_string(p).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok());
    let enabled = read_json(home.join(".claude/settings.json")).and_then(|s| s.get("enabledPlugins").cloned()).unwrap_or(Value::Null);
    let Some(installed) = read_json(home.join(".claude/plugins/installed_plugins.json")) else { return Vec::new() };
    let field = if kind == "skills" { "skills" } else { "agents" };
    let mut out = Vec::new();
    let mut seen: Vec<PathBuf> = Vec::new();
    for (key, entries) in installed.get("plugins").and_then(Value::as_object).into_iter().flatten() {
        if enabled.get(key).and_then(Value::as_bool) != Some(true) {
            continue;
        }
        let plugin = key.split('@').next().unwrap_or(key).to_string();
        for e in entries.as_array().into_iter().flatten() {
            let Some(install) = e.get("installPath").and_then(Value::as_str).map(PathBuf::from) else { continue };
            // a instalação do usuário vale em qualquer pasta; as de projeto repetem a mesma
            if e.get("scope").and_then(Value::as_str) != Some("user") || seen.contains(&install) || !install.is_dir() {
                continue;
            }
            seen.push(install.clone());
            let manifest = read_json(install.join(".claude-plugin/plugin.json")).unwrap_or(Value::Null);
            let listed: Option<Vec<PathBuf>> = manifest
                .get(field)
                .and_then(Value::as_array)
                .map(|a| a.iter().filter_map(Value::as_str).map(|s| install.join(s.trim_start_matches("./"))).collect());
            let mut found: Vec<PathBuf> = match listed {
                Some(l) => l,
                None => std::fs::read_dir(install.join(field)).map(|rd| rd.filter_map(|x| x.ok().map(|x| x.path())).collect()).unwrap_or_default(),
            };
            found.sort();
            for p in found {
                let (main, dir) = if kind == "skills" {
                    (p.join("SKILL.md"), p.clone())
                } else {
                    (p.clone(), p.parent().map(Path::to_path_buf).unwrap_or_default())
                };
                let is_md = main.extension().map(|x| x == "md").unwrap_or(false);
                if main.is_file() && is_md {
                    out.push(PluginEntry { plugin: plugin.clone(), main, dir });
                }
            }
        }
    }
    out
}

/// Caminho real de um arquivo de plugin (skill ou subagente), se for um.
fn plugin_file(path: &Path) -> Option<PathBuf> {
    let real = path.canonicalize().ok()?;
    if !real.is_file() {
        return None;
    }
    for kind in ["skills", "subagents"] {
        for e in plugin_entries(kind) {
            let dir = e.dir.canonicalize().unwrap_or(e.dir.clone());
            let hit = if kind == "skills" { real.starts_with(&dir) } else { e.main.canonicalize().ok().as_ref() == Some(&real) };
            if hit {
                return Some(real);
            }
        }
    }
    None
}

fn allowed(d: &Daemon, path: &Path) -> Result<PathBuf, String> {
    // resolve o caminho real até onde ele existe
    let mut existing = path.to_path_buf();
    let mut rest = Vec::new();
    while !existing.exists() {
        let Some(name) = existing.file_name() else { break };
        rest.push(name.to_os_string());
        existing.pop();
    }
    let mut real = existing.canonicalize().map_err(|e| format!("{}: {e}", path.display()))?;
    for r in rest.iter().rev() {
        if r == ".." {
            return Err("caminho inválido".into());
        }
        real.push(r);
    }
    for (_, _, root) in roots(d) {
        let root_real = root.canonicalize().unwrap_or(root.clone());
        if real.starts_with(&root_real) && real != root_real {
            return Ok(real);
        }
    }
    Err(format!("fora das pastas de configuração: {}", path.display()))
}

fn frontmatter(content: &str) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    let Some(rest) = content.strip_prefix("---") else { return out };
    let Some(end) = rest.find("\n---") else { return out };
    for line in rest[..end].lines() {
        if let Some((k, v)) = line.split_once(':') {
            out.insert(k.trim().to_string(), v.trim().trim_matches('"').to_string());
        }
    }
    out
}

pub fn cfg(ctx: &Ctx, p: &Value) -> Result<Value, String> {
    let action = req(p, "action")?;
    let d = ctx.hub.lock().unwrap();
    if ctx.caller.is_some() && action != "list" && action != "read" {
        return Err("só a interface ou você (fora dos terminais) editam arquivos de configuração".into());
    }
    match action.as_str() {
        "list" => {
            let kind = req(p, "kind")?;
            let mut items = Vec::new();
            for (k, scope, root) in roots(&d) {
                if k == "templates" && kind == "templates" {
                    ensure_templates(&root);
                }
                if k != kind || !root.is_dir() {
                    continue;
                }
                // a pasta de templates é do Regente: cria na primeira vez
                if k == "templates" {
                    ensure_templates(&root);
                }
                let Ok(rd) = std::fs::read_dir(&root) else { continue };
                // pasta do projeto (quando a raiz é <projeto>/.claude/skills etc.)
                let base: Option<String> = if scope.starts_with("global") || scope == "Regente" {
                    None
                } else {
                    root.parent().and_then(Path::parent).map(|b| b.display().to_string())
                };
                let mut entries: Vec<PathBuf> = rd.filter_map(|e| e.ok().map(|e| e.path())).collect();
                entries.sort();
                for e in entries {
                    let (main, files_list) = match kind.as_str() {
                        "skills" if e.is_dir() => {
                            let main = e.join("SKILL.md");
                            let mut fl: Vec<String> = std::fs::read_dir(&e)
                                .map(|rd| rd.filter_map(|x| x.ok()).filter(|x| x.path().is_file()).map(|x| x.path().display().to_string()).collect())
                                .unwrap_or_default();
                            fl.sort_by_key(|f| (!f.ends_with("SKILL.md"), f.clone()));
                            (main, fl)
                        }
                        "subagents" if e.extension().map(|x| x == "md").unwrap_or(false) => (e.clone(), vec![e.display().to_string()]),
                        // template: o .md e, se existir, o exemplo .html com o mesmo nome
                        "templates" if e.extension().map(|x| x == "md").unwrap_or(false) => {
                            let mut fl = vec![e.display().to_string()];
                            let html = e.with_extension("html");
                            if html.is_file() {
                                fl.push(html.display().to_string());
                            }
                            (e.clone(), fl)
                        }
                        "flows" if matches!(e.extension().and_then(|x| x.to_str()), Some("yaml") | Some("yml")) => (e.clone(), vec![e.display().to_string()]),
                        _ => continue,
                    };
                    if !main.is_file() {
                        continue;
                    }
                    let content = std::fs::read_to_string(&main).unwrap_or_default();
                    let fm = frontmatter(&content);
                    let name = fm.get("name").cloned().unwrap_or_else(|| e.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default());
                    items.push(json!({
                        "name": name,
                        "path": main.display().to_string(),
                        "dir": if e.is_dir() { e.display().to_string() } else { root.display().to_string() },
                        "scope": scope,
                        "description": fm.get("description").cloned().unwrap_or_default(),
                        "files": files_list,
                        "base": base,
                        "meta": fm,
                    }));
                }
            }
            if kind == "skills" || kind == "subagents" {
                for e in plugin_entries(&kind) {
                    let content = std::fs::read_to_string(&e.main).unwrap_or_default();
                    let fm = frontmatter(&content);
                    let stem = if kind == "skills" { e.dir.file_name() } else { e.main.file_stem() };
                    let fallback = stem.map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
                    let name = fm.get("name").cloned().unwrap_or(fallback);
                    let mut fl: Vec<String> = if kind == "skills" {
                        std::fs::read_dir(&e.dir)
                            .map(|rd| rd.filter_map(|x| x.ok()).filter(|x| x.path().is_file()).map(|x| x.path().display().to_string()).collect())
                            .unwrap_or_default()
                    } else {
                        vec![e.main.display().to_string()]
                    };
                    fl.sort_by_key(|f| (!f.ends_with("SKILL.md"), f.clone()));
                    items.push(json!({
                        "name": name,
                        "path": e.main.display().to_string(),
                        "dir": e.dir.display().to_string(),
                        "scope": format!("plugin · {}", e.plugin),
                        "plugin": e.plugin,
                        "readonly": true,
                        "description": fm.get("description").cloned().unwrap_or_default(),
                        "files": fl,
                        "base": Value::Null,
                    }));
                }
            }
            let roots_list: Vec<Value> = roots(&d).into_iter().filter(|(k, _, _)| *k == kind).map(|(_, scope, root)| json!({ "scope": scope, "path": root.display().to_string(), "exists": root.is_dir() })).collect();
            Ok(json!({ "items": items, "roots": roots_list }))
        }
        "read" => {
            let asked = PathBuf::from(req(p, "path")?);
            // arquivos de plugin: só leitura
            let path = match allowed(&d, &asked) {
                Ok(found) => found,
                Err(e) => plugin_file(&asked).ok_or(e)?,
            };
            let info = files::read(&path)?;
            Ok(json!({ "path": info.path, "content": info.content, "mtime": info.mtime }))
        }
        "write" => {
            let path = allowed(&d, &PathBuf::from(req(p, "path")?))?;
            let content = s(p, "content").unwrap_or_default();
            if path.extension().map(|e| e == "yaml" || e == "yml").unwrap_or(false) && path.starts_with(paths::flows_dir()) {
                flow::parse(&content)?;
            }
            let info = files::write(&path, &content, p.get("mtime").and_then(Value::as_u64).unwrap_or(0))?;
            Ok(json!({ "path": info.path, "content": info.content, "mtime": info.mtime }))
        }
        "undo" => {
            let path = allowed(&d, &PathBuf::from(req(p, "path")?))?;
            let info = files::undo(&path)?;
            Ok(json!({ "path": info.path, "content": info.content, "mtime": info.mtime }))
        }
        "delete" => {
            let path = allowed(&d, &PathBuf::from(req(p, "path")?))?;
            files::delete(&path)?;
            // skill sem arquivos: some a pasta vazia
            if let Some(parent) = path.parent() {
                let _ = std::fs::remove_dir(parent);
            }
            Ok(text("apagado (cópia guardada nos backups)"))
        }
        other => Err(format!("cfg {other}?")),
    }
}

// ---------- estatísticas ----------

pub fn stats(hub: &Hub, p: &Value) -> Result<Value, String> {
    let mut d = hub.lock().unwrap();
    if let Some(v) = opt_bool(p, "log") {
        d.state.stats_log = v;
        d.changed();
    }
    let ws = ws_index(&d, s(p, "workspace").as_deref(), None)?;
    let fi = floor_index(&d, ws, s(p, "floor").as_deref(), None)?;
    let fl = &d.state.workspaces[ws].floors[fi];
    let mut lines = vec![format!("Andar {} · modo {} · áreas {}", quote(&fl.name), fl.mode.as_str(), fl.area_preset())];
    let mut total = 0u64;
    let mut items = Vec::new();
    for t in fl.ordered() {
        let (c, r) = d.sessions.get(&t.id).map(|s| (s.cols, s.rows)).unwrap_or((0, 0));
        total += c as u64 * r as u64;
        let pin = t.pinned.map(|a| format!(" · área {a}")).unwrap_or_default();
        lines.push(format!("  {:<28} {:>4} × {:<3} {}{pin}", t.name, c, r, if c == 0 { "(parado)" } else { "" }));
        items.push(json!({ "name": t.name, "cols": c, "rows": r }));
    }
    lines.push(format!("  total: {total} células de texto ({} terminais)", fl.terminals.len()));

    // tempo em cada modo, a partir do log
    let mut per_mode: BTreeMap<String, u64> = BTreeMap::new();
    let mut focus = 0u64;
    if let Ok(log) = std::fs::read_to_string(paths::stats_file()) {
        let events: Vec<Value> = log.lines().filter_map(|l| serde_json::from_str(l).ok()).collect();
        let mut last: Option<(String, u64)> = None;
        for e in &events {
            let at = e["at"].as_u64().unwrap_or(0);
            match e["kind"].as_str() {
                Some("mode") => {
                    if let Some((m, t0)) = last.take() {
                        *per_mode.entry(m).or_default() += at.saturating_sub(t0);
                    }
                    last = Some((e["data"]["to"].as_str().unwrap_or("?").to_string(), at));
                }
                Some("focus") => focus += 1,
                _ => {}
            }
        }
        if let Some((m, t0)) = last {
            *per_mode.entry(m).or_default() += now_ms().saturating_sub(t0);
        }
    }
    lines.push(format!("\nregistro: {}", if d.state.stats_log { format!("ligado ({})", paths::pretty(&paths::stats_file())) } else { "desligado (regente stats --log on)".into() }));
    for (m, ms) in &per_mode {
        lines.push(format!("  tempo em {m}: {:.1} h", *ms as f64 / 3_600_000.0));
    }
    if focus > 0 {
        lines.push(format!("  focos registrados: {focus}"));
    }
    Ok(json!({ "text": lines.join("\n"), "total": total, "terminals": items, "per_mode_ms": per_mode }))
}

// ---------- pastas (árvore de arquivos do canvas) ----------

pub fn fs_list(p: &Value) -> Result<Value, String> {
    let dir = paths::expand(&req(p, "dir")?);
    let dir = dir.canonicalize().unwrap_or(dir);
    let rd = std::fs::read_dir(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let mut entries: Vec<(bool, String)> = rd
        .filter_map(|e| e.ok())
        .map(|e| (e.path().is_dir(), e.file_name().to_string_lossy().to_string()))
        .filter(|(_, n)| n != ".git")
        .collect();
    entries.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.to_lowercase().cmp(&b.1.to_lowercase())));
    let truncated = entries.len() > 400;
    entries.truncate(400);
    Ok(json!({
        "dir": dir.display().to_string(),
        "pretty": paths::pretty(&dir),
        "parent": dir.parent().map(|x| x.display().to_string()),
        "entries": entries.into_iter().map(|(is_dir, name)| json!({ "name": name, "dir": is_dir })).collect::<Vec<_>>(),
        "truncated": truncated,
    }))
}
