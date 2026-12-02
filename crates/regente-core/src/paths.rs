//! Onde o Regente guarda as coisas.
//!
//! `REGENTE_HOME` troca tudo de lugar de uma vez (útil para testar sem mexer na
//! configuração real): `$REGENTE_HOME/config`, `$REGENTE_HOME/data` e
//! `$REGENTE_HOME/run`.

use std::path::PathBuf;

fn home() -> PathBuf {
    std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/tmp"))
}

fn override_root() -> Option<PathBuf> {
    std::env::var_os("REGENTE_HOME").filter(|v| !v.is_empty()).map(PathBuf::from)
}

/// `~/.config/regente`: estado, fluxos, backups e estatísticas.
pub fn config_dir() -> PathBuf {
    if let Some(root) = override_root() {
        return root.join("config");
    }
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| home().join(".config"))
        .join("regente")
}

/// `~/.local/share/regente`: notas e worktrees dos andares.
pub fn data_dir() -> PathBuf {
    if let Some(root) = override_root() {
        return root.join("data");
    }
    std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| home().join(".local/share"))
        .join("regente")
}

/// Pasta só do usuário com o socket do daemon.
pub fn runtime_dir() -> PathBuf {
    if let Some(root) = override_root() {
        return root.join("run");
    }
    std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/tmp"))
        .join("regente")
}

pub fn socket_path() -> PathBuf {
    std::env::var_os("REGENTE_SOCKET")
        .map(PathBuf::from)
        .unwrap_or_else(|| runtime_dir().join("regente.sock"))
}

pub fn state_file() -> PathBuf {
    config_dir().join("state.json")
}

pub fn flows_dir() -> PathBuf {
    config_dir().join("fluxos")
}

/// Templates de artefatos (um `.md` por template).
pub fn templates_dir() -> PathBuf {
    config_dir().join("templates")
}

pub fn backup_dir() -> PathBuf {
    config_dir().join("backup")
}

pub fn stats_file() -> PathBuf {
    config_dir().join("stats.jsonl")
}

pub fn notes_dir() -> PathBuf {
    data_dir().join("notas")
}

pub fn floors_dir() -> PathBuf {
    data_dir().join("andares")
}

/// Pasta com o `maestri` que aponta para o `regente`, posta no começo do PATH dos
/// terminais do Regente. Fora deles, o `maestri` de verdade continua valendo.
pub fn shim_dir() -> PathBuf {
    data_dir().join("bin")
}

pub fn home_dir() -> PathBuf {
    home()
}

/// Expande `~` no começo de um caminho.
pub fn expand(path: &str) -> PathBuf {
    if path == "~" {
        return home();
    }
    if let Some(rest) = path.strip_prefix("~/") {
        return home().join(rest);
    }
    PathBuf::from(path)
}

/// Mostra um caminho com `~` no lugar da pasta pessoal.
pub fn pretty(path: &std::path::Path) -> String {
    let home = home();
    match path.strip_prefix(&home) {
        Ok(rest) if rest.as_os_str().is_empty() => "~".to_string(),
        Ok(rest) => format!("~/{}", rest.display()),
        Err(_) => path.display().to_string(),
    }
}
