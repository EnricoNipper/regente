//! Uma sessão de terminal: o processo no PTY, o histórico e a tela atual.

use std::io::{Read, Write};
use std::path::Path;
use std::time::Instant;

use portable_pty::{native_pty_system, Child, CommandBuilder, MasterPty, PtySize};
use regente_core::paths;

/// Histórico guardado para reabrir a interface sem perder a tela.
const SCROLLBACK_BYTES: usize = 512 * 1024;

pub struct Session {
    pub writer: Box<dyn Write + Send>,
    pub master: Box<dyn MasterPty + Send>,
    pub child: Box<dyn Child + Send + Sync>,
    pub parser: vt100::Parser,
    pub scrollback: Vec<u8>,
    pub cols: u16,
    pub rows: u16,
    pub last_output: Instant,
    pub started: Instant,
    pub alive: bool,
    pub exit_code: Option<u32>,
    /// Pediu atenção (`notify` ou pergunta de permissão na tela).
    pub attention: bool,
    /// Pid do processo, para o `debug`.
    #[allow(dead_code)]
    pub pid: Option<u32>,
    /// Contador de pedaços de saída, para a interface não duplicar o histórico.
    pub seq: u64,
}

impl Session {
    pub fn push_output(&mut self, bytes: &[u8]) {
        self.parser.process(bytes);
        self.scrollback.extend_from_slice(bytes);
        if self.scrollback.len() > SCROLLBACK_BYTES {
            let cut = self.scrollback.len() - SCROLLBACK_BYTES;
            // corta numa quebra de linha para não começar no meio de uma sequência
            let at = self.scrollback[cut..].iter().position(|b| *b == b'\n').map(|p| cut + p + 1).unwrap_or(cut);
            self.scrollback.drain(..at);
        }
        self.last_output = Instant::now();
        self.seq += 1;
    }

    pub fn write(&mut self, bytes: &[u8]) -> std::io::Result<()> {
        self.writer.write_all(bytes)?;
        self.writer.flush()
    }

    pub fn resize(&mut self, cols: u16, rows: u16) {
        let cols = cols.clamp(10, 1000);
        let rows = rows.clamp(3, 500);
        if cols == self.cols && rows == self.rows {
            return;
        }
        self.cols = cols;
        self.rows = rows;
        let _ = self.master.resize(PtySize { rows, cols, pixel_width: 0, pixel_height: 0 });
        self.parser.screen_mut().set_size(nz(rows), nz(cols));
    }

    /// Texto visível na tela, sem linhas vazias no fim.
    pub fn screen_text(&self) -> String {
        let text = self.parser.screen().contents();
        let lines: Vec<&str> = text.lines().map(|l| l.trim_end()).collect();
        let end = lines.iter().rposition(|l| !l.is_empty()).map(|i| i + 1).unwrap_or(0);
        lines[..end].join("\n")
    }

    pub fn bracketed_paste(&self) -> bool {
        self.parser.screen().bracketed_paste()
    }

    pub fn kill(&mut self) {
        let _ = self.child.kill();
        self.alive = false;
    }
}

fn nz(v: u16) -> std::num::NonZeroU16 {
    std::num::NonZeroU16::new(v.max(1)).unwrap()
}

pub struct Spawn<'a> {
    pub command: &'a str,
    pub cwd: &'a Path,
    pub env: Vec<(String, String)>,
    pub cols: u16,
    pub rows: u16,
}

pub fn user_shell() -> String {
    std::env::var("SHELL").ok().filter(|s| !s.is_empty() && Path::new(s).exists()).unwrap_or_else(|| "/bin/bash".into())
}

fn shell_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

/// Sobe o processo. Comando vazio = shell interativo. Com comando, roda pelo shell
/// interativo (carrega o PATH do usuário) e, quando o agente sai, fica no shell na
/// mesma pasta para o terminal não morrer.
pub fn spawn(
    s: Spawn,
    on_output: impl Fn(&[u8]) + Send + 'static,
    on_exit: impl FnOnce(Option<u32>) + Send + 'static,
) -> Result<Session, String> {
    let pty = native_pty_system();
    let pair = pty
        .openpty(PtySize { rows: s.rows, cols: s.cols, pixel_width: 0, pixel_height: 0 })
        .map_err(|e| format!("não consegui abrir o PTY: {e}"))?;
    let shell = user_shell();
    let mut cmd = CommandBuilder::new(&shell);
    // o shell de login pode reescrever o PATH; o atalho `maestri` do Regente volta para
    // a frente depois disso. Quando o agente sai, o terminal fica no shell na pasta.
    let shim = s.env.iter().find(|(k, _)| k == "REGENTE_SHIM").map(|(_, v)| v.clone());
    let front = shim.map(|d| format!("export PATH={}:\"$PATH\"; ", shell_quote(&d))).unwrap_or_default();
    cmd.arg("-l");
    cmd.arg("-i");
    cmd.arg("-c");
    if s.command.trim().is_empty() {
        cmd.arg(format!("{front}exec {} -i", shell_quote(&shell)));
    } else {
        cmd.arg(format!("{front}{}; exec {} -i", s.command, shell_quote(&shell)));
    }
    cmd.cwd(s.cwd);
    // tira variáveis do Maestri de verdade, se o daemon nasceu dentro dele
    for (k, _) in std::env::vars() {
        if k.starts_with("MAESTRI_") {
            cmd.env_remove(&k);
        }
    }
    // from an AppImage, the shell gets the user's environment back (without the
    // package's GTK/GIO variables, which would break system programs)
    for (k, v) in paths::host_env() {
        match v {
            Some(v) => cmd.env(k, v),
            None => cmd.env_remove(k),
        }
    }
    cmd.env("TERM", "xterm-256color");
    cmd.env("COLORTERM", "truecolor");
    for (k, v) in &s.env {
        cmd.env(k, v);
    }
    let child = pair.slave.spawn_command(cmd).map_err(|e| format!("não consegui iniciar `{}`: {e}", s.command))?;
    drop(pair.slave);
    let pid = child.process_id();
    let mut reader = pair.master.try_clone_reader().map_err(|e| e.to_string())?;
    let writer = pair.master.take_writer().map_err(|e| e.to_string())?;

    std::thread::Builder::new()
        .name("pty-reader".into())
        .spawn(move || {
            let mut buf = [0u8; 16 * 1024];
            loop {
                match reader.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => on_output(&buf[..n]),
                }
            }
            on_exit(None);
        })
        .map_err(|e| e.to_string())?;

    Ok(Session {
        writer,
        master: pair.master,
        child,
        parser: vt100::Parser::new(nz(s.rows), nz(s.cols), 2000),
        scrollback: Vec::new(),
        cols: s.cols,
        rows: s.rows,
        last_output: Instant::now(),
        started: Instant::now(),
        alive: true,
        exit_code: None,
        attention: false,
        pid,
        seq: 0,
    })
}

/// Lê `\n`, `\t`, `\e`, `\xNN`, `\\` e `\r` do `ask --raw`.
pub fn unescape(s: &str) -> Vec<u8> {
    let mut out = Vec::new();
    let b = s.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'\\' && i + 1 < b.len() {
            match b[i + 1] {
                b'n' => out.push(b'\r'),
                b'r' => out.push(b'\r'),
                b't' => out.push(b'\t'),
                b'e' => out.push(0x1b),
                b'\\' => out.push(b'\\'),
                b'x' => match s.get(i + 2..i + 4).and_then(|h| u8::from_str_radix(h, 16).ok()) {
                    Some(v) => {
                        out.push(v);
                        i += 4;
                        continue;
                    }
                    None => out.extend_from_slice(b"\\x"),
                },
                other => {
                    out.push(b'\\');
                    out.push(other);
                }
            }
            i += 2;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    out
}

/// Telas que costumam significar "precisa de você".
pub fn looks_like_question(screen: &str) -> bool {
    let tail: String = screen.lines().rev().take(14).collect::<Vec<_>>().join("\n").to_lowercase();
    ["do you want to", "allow", "(y/n)", "[y/n]", "permitir", "approve", "press enter to continue", "❯ 1. yes"]
        .iter()
        .any(|k| tail.contains(k))
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unescape_keys() {
        assert_eq!(unescape("2\\n"), b"2\r");
        assert_eq!(unescape("\\x03"), vec![3u8]);
        assert_eq!(unescape("\\e[A"), b"\x1b[A");
        assert_eq!(unescape("a\\tb"), b"a\tb");
        assert_eq!(unescape("\\xZZ"), b"\\xZZ");
    }
}
