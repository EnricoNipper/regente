//! Funções pequenas usadas pelos handlers.

use regente_core::model::*;
use serde_json::Value;

use crate::daemon::Daemon;

pub fn s(p: &Value, key: &str) -> Option<String> {
    match p.get(key) {
        Some(Value::String(v)) => Some(v.clone()),
        Some(Value::Number(n)) => Some(n.to_string()),
        Some(Value::Bool(b)) => Some(b.to_string()),
        _ => None,
    }
}

pub fn req(p: &Value, key: &str) -> Result<String, String> {
    s(p, key).filter(|v| !v.trim().is_empty()).ok_or_else(|| format!("falta `{key}`"))
}

pub fn b(p: &Value, key: &str) -> bool {
    match p.get(key) {
        Some(Value::Bool(v)) => *v,
        Some(Value::String(v)) => matches!(v.as_str(), "on" | "true" | "1" | "sim" | "yes"),
        _ => false,
    }
}

pub fn opt_bool(p: &Value, key: &str) -> Option<bool> {
    match p.get(key) {
        Some(Value::Bool(v)) => Some(*v),
        Some(Value::String(v)) => match v.as_str() {
            "on" | "true" | "1" | "sim" | "yes" => Some(true),
            "off" | "false" | "0" | "nao" | "não" | "no" => Some(false),
            _ => None,
        },
        _ => None,
    }
}

pub fn f(p: &Value, key: &str) -> Option<f64> {
    match p.get(key) {
        Some(Value::Number(n)) => n.as_f64(),
        Some(Value::String(v)) => v.parse().ok(),
        _ => None,
    }
}

pub fn text(t: impl Into<String>) -> Value {
    serde_json::json!({ "text": t.into() })
}

/// Terminal que fez o pedido, se existir.
pub fn caller_ref(d: &Daemon, caller: Option<&str>) -> Option<NodeRef> {
    caller.and_then(|c| d.state.find_terminal(c))
}

/// Workspace do contexto: o do terminal que chamou ou o ativo.
pub fn ctx_ws(d: &Daemon, caller: Option<&str>) -> usize {
    caller_ref(d, caller).map(|r| r.ws).unwrap_or_else(|| d.state.active_ws_index())
}

/// Andar do contexto dentro de `ws`: o do terminal que chamou (se for do mesmo
/// workspace) ou o ativo.
pub fn ctx_floor(d: &Daemon, caller: Option<&str>, ws: usize) -> usize {
    if let Some(r) = caller_ref(d, caller) {
        if r.ws == ws {
            return r.floor;
        }
    }
    let w = &d.state.workspaces[ws];
    w.floors.iter().position(|f| f.id == w.active_floor).unwrap_or(0)
}

pub fn floor_index(d: &Daemon, ws: usize, name: Option<&str>, caller: Option<&str>) -> Result<usize, String> {
    match name {
        Some(n) if !n.trim().is_empty() => {
            let w = &d.state.workspaces[ws];
            if is_ground_name(n) {
                return Ok(0);
            }
            w.floors
                .iter()
                .position(|f| f.name.eq_ignore_ascii_case(n.trim()) || f.id == n)
                .ok_or_else(|| {
                    format!(
                        "andar não encontrado: {n}. Andares: {}",
                        w.floors.iter().map(|f| format!("\"{}\"", f.name)).collect::<Vec<_>>().join(", ")
                    )
                })
        }
        _ => Ok(ctx_floor(d, caller, ws)),
    }
}

pub fn ws_index(d: &Daemon, name: Option<&str>, caller: Option<&str>) -> Result<usize, String> {
    match name {
        Some(n) if !n.trim().is_empty() => d.state.ws_index(n).ok_or_else(|| {
            format!(
                "workspace não encontrado: {n}. Workspaces: {}",
                d.state.workspaces.iter().map(|w| format!("\"{}\"", w.name)).collect::<Vec<_>>().join(", ")
            )
        }),
        _ => Ok(ctx_ws(d, caller)),
    }
}

pub fn quote(s: &str) -> String {
    format!("\"{}\"", s.replace('"', "\\\""))
}

pub fn valid_color(c: &str) -> bool {
    let c = c.trim();
    c.len() == 7 && c.starts_with('#') && c[1..].chars().all(|ch| ch.is_ascii_hexdigit())
}

/// Cores com nome aceitas pelo `--color`, no padrão das cores do sistema do iPhone.
pub fn color_value(c: &str) -> Option<String> {
    let named = match c.trim().to_lowercase().as_str() {
        "red" | "vermelho" => "#FF453A",
        "orange" | "laranja" => "#FF9F0A",
        "yellow" | "amarelo" => "#FFD60A",
        "green" | "verde" => "#30D158",
        "mint" | "menta" => "#63E6E2",
        "teal" => "#40C8E0",
        "cyan" | "ciano" => "#64D2FF",
        "blue" | "azul" => "#0A84FF",
        "indigo" => "#5E5CE6",
        "purple" | "roxo" => "#BF5AF2",
        "pink" | "rosa" => "#FF375F",
        "brown" | "marrom" => "#AC8E68",
        "gray" | "grey" | "cinza" => "#8E8E93",
        "claude" => "#F2A77F",
        _ => "",
    };
    if !named.is_empty() {
        return Some(named.into());
    }
    valid_color(c).then(|| c.trim().to_uppercase())
}

pub const COLOR_NAMES: &str = "red, orange, yellow, green, mint, teal, cyan, blue, indigo, purple, pink, brown, gray, claude ou #RRGGBB";
