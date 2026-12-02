//! Protocolo do socket Unix: uma mensagem JSON por linha.
//!
//! Pedido:   `{"id":1,"method":"list","params":{...},"caller":"<terminal id>"}`
//! Resposta: `{"id":1,"ok":true,"result":...}` ou `{"id":1,"ok":false,"error":"..."}`
//! Evento:   `{"event":"output","data":{...}}` (só para clientes inscritos)

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct Request {
    pub id: u64,
    pub method: String,
    #[serde(default)]
    pub params: Value,
    /// Terminal que fez o pedido (vem de `REGENTE_TERMINAL_ID`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub caller: Option<String>,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct Response {
    pub id: u64,
    pub ok: bool,
    #[serde(default, skip_serializing_if = "Value::is_null")]
    pub result: Value,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

impl Response {
    pub fn ok(id: u64, result: Value) -> Response {
        Response { id, ok: true, result, error: None }
    }
    pub fn err(id: u64, error: impl Into<String>) -> Response {
        Response { id, ok: false, result: Value::Null, error: Some(error.into()) }
    }
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct Event {
    pub event: String,
    #[serde(default)]
    pub data: Value,
}

/// Conexão síncrona simples, usada pela CLI.
pub struct Client {
    reader: BufReader<UnixStream>,
    writer: UnixStream,
    next: u64,
}

impl Client {
    pub fn connect() -> std::io::Result<Client> {
        let stream = UnixStream::connect(crate::paths::socket_path())?;
        let writer = stream.try_clone()?;
        Ok(Client { reader: BufReader::new(stream), writer, next: 1 })
    }

    pub fn set_timeout(&self, t: Option<Duration>) {
        let _ = self.reader.get_ref().set_read_timeout(t);
    }

    /// Manda um pedido e espera a resposta com o mesmo id (ignora eventos).
    pub fn call(&mut self, method: &str, params: Value) -> Result<Value, String> {
        let id = self.next;
        self.next += 1;
        let req = Request {
            id,
            method: method.into(),
            params,
            caller: std::env::var("REGENTE_TERMINAL_ID").ok().filter(|s| !s.is_empty()),
        };
        let mut line = serde_json::to_string(&req).map_err(|e| e.to_string())?;
        line.push('\n');
        self.writer.write_all(line.as_bytes()).map_err(|e| format!("socket: {e}"))?;
        loop {
            let mut buf = String::new();
            let n = self.reader.read_line(&mut buf).map_err(|e| match e.kind() {
                std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut => "tempo esgotado esperando o daemon".to_string(),
                _ => format!("socket: {e}"),
            })?;
            if n == 0 {
                return Err("o daemon fechou a conexão".into());
            }
            let Ok(v) = serde_json::from_str::<Value>(&buf) else { continue };
            if v.get("event").is_some() {
                continue;
            }
            let resp: Response = serde_json::from_value(v).map_err(|e| e.to_string())?;
            if resp.id != id {
                continue;
            }
            return if resp.ok { Ok(resp.result) } else { Err(resp.error.unwrap_or_else(|| "erro".into())) };
        }
    }
}
