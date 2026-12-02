//! Uso dos limites do Claude Code (sessão de 5 h e semana), como o `/usage` dele.
//!
//! Lê o token OAuth que o próprio Claude Code guarda em `~/.claude/.credentials.json`
//! (só leitura: nunca renova nem grava o token) e pergunta a
//! `GET https://api.anthropic.com/api/oauth/usage`. O endpoint não é documentado e
//! pode mudar. O pedido sai pelo `curl`, com o cabeçalho de autorização passado por
//! stdin (`-K -`), para o token não aparecer na linha de comando (`ps`). O resultado
//! fica um minuto em cache para não chamar a API a cada clique.

use std::io::Write;
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use regente_core::paths;
use serde_json::{json, Value};

const URL: &str = "https://api.anthropic.com/api/oauth/usage";
const CACHE: Duration = Duration::from_secs(60);

static LAST: Mutex<Option<(Instant, Value)>> = Mutex::new(None);

struct Token {
    access: String,
    plan: Option<String>,
}

fn read_token() -> Result<Token, String> {
    let path = paths::home_dir().join(".claude/.credentials.json");
    let text = std::fs::read_to_string(&path).map_err(|_| "não achei o login do Claude Code (~/.claude/.credentials.json). Rode `claude` e entre na conta.".to_string())?;
    let v: Value = serde_json::from_str(&text).map_err(|_| "o arquivo de login do Claude Code está ilegível".to_string())?;
    let oauth = v.get("claudeAiOauth").ok_or("o Claude Code não está logado com uma conta Claude (Pro, Max ou Team)")?;
    let access = oauth.get("accessToken").and_then(Value::as_str).filter(|t| !t.is_empty()).ok_or("o login do Claude Code não tem token")?;
    let now_ms = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0);
    if let Some(exp) = oauth.get("expiresAt").and_then(Value::as_u64) {
        if exp <= now_ms {
            return Err("o token do Claude Code expirou; abra o `claude` num terminal para ele renovar".into());
        }
    }
    // o token só pode ir em cabeçalho: nada de quebra de linha ou aspas
    if access.chars().any(|c| c.is_control() || c == '"' || c == '\\') {
        return Err("token do Claude Code em formato inesperado".into());
    }
    let plan = oauth.get("subscriptionType").and_then(Value::as_str).map(str::to_string);
    Ok(Token { access: access.to_string(), plan })
}

fn fetch(token: &Token) -> Result<Value, String> {
    let mut child = Command::new("curl")
        .args(["-sS", "--max-time", "10", "--proto", "=https", "-w", "\n%{http_code}", "-K", "-", URL])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("não consegui rodar o curl: {e}"))?;
    let config = format!(
        "header = \"Authorization: Bearer {}\"\nheader = \"anthropic-beta: oauth-2025-04-20\"\nheader = \"Accept: application/json\"\nheader = \"User-Agent: regente/{}\"\n",
        token.access,
        env!("CARGO_PKG_VERSION")
    );
    child.stdin.take().ok_or("curl sem stdin")?.write_all(config.as_bytes()).map_err(|e| e.to_string())?;
    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    let body = String::from_utf8_lossy(&out.stdout).to_string();
    let (json_text, code) = body.rsplit_once('\n').unwrap_or((&body, ""));
    if !out.status.success() {
        return Err(format!("sem resposta da Anthropic: {}", String::from_utf8_lossy(&out.stderr).trim()));
    }
    match code.trim() {
        "200" => serde_json::from_str(json_text).map_err(|_| "resposta inesperada da Anthropic".to_string()),
        "401" | "403" => Err("a Anthropic recusou o token; abra o `claude` num terminal para renovar o login".into()),
        "429" => Err("muitas consultas seguidas; tente de novo em um minuto".into()),
        other => Err(format!("a Anthropic respondeu {other}")),
    }
}

/// Uma janela (`five_hour`, `seven_day`, …) no formato da interface.
fn window(v: &Value, key: &str, label: &str) -> Option<Value> {
    let w = v.get(key)?;
    let used = w.get("utilization").and_then(Value::as_f64)?;
    Some(json!({ "key": key, "label": label, "used": used, "resets_at": w.get("resets_at").cloned().unwrap_or(Value::Null) }))
}

pub fn usage(force: bool) -> Result<Value, String> {
    if !force {
        if let Some((at, v)) = LAST.lock().unwrap().as_ref() {
            if at.elapsed() < CACHE {
                return Ok(v.clone());
            }
        }
    }
    let token = read_token()?;
    let raw = fetch(&token)?;
    let mut windows: Vec<Value> = [("five_hour", "Sessão"), ("seven_day", "Semanal"), ("seven_day_opus", "Semanal · Opus"), ("seven_day_sonnet", "Semanal · Sonnet")]
        .iter()
        .filter_map(|(k, l)| window(&raw, k, l))
        .collect();
    windows.dedup_by(|a, b| a["key"] == b["key"]);
    let out = json!({
        "provider": "Claude Code",
        "plan": token.plan,
        "windows": windows,
        "fetched_at": SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0),
    });
    *LAST.lock().unwrap() = Some((Instant::now(), out.clone()));
    Ok(out)
}
