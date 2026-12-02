//! Gravação segura dos arquivos que a tela de configuração edita.
//!
//! Cada gravação guarda a versão anterior em `~/.config/regente/backup/` e só grava
//! se o arquivo não mudou no disco desde que foi aberto (compara o `mtime`).

use std::path::{Path, PathBuf};

use serde::Serialize;

#[derive(Serialize, Debug, Clone)]
pub struct FileInfo {
    pub path: String,
    pub content: String,
    /// mtime em milissegundos, para detectar mudança no disco.
    pub mtime: u64,
}

pub fn mtime_ms(path: &Path) -> u64 {
    std::fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub fn read(path: &Path) -> Result<FileInfo, String> {
    let content = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(FileInfo { path: path.display().to_string(), content, mtime: mtime_ms(path) })
}

fn backup_name(path: &Path) -> String {
    let flat: String = path
        .display()
        .to_string()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '.' || c == '-' { c } else { '_' })
        .collect();
    format!("{}__{}", crate::model::now_ms(), flat.trim_start_matches('_'))
}

/// Copia o arquivo atual para a pasta de backup. Devolve o caminho da cópia.
pub fn backup(path: &Path) -> Result<Option<PathBuf>, String> {
    if !path.exists() {
        return Ok(None);
    }
    let dir = crate::paths::backup_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let dest = dir.join(backup_name(path));
    std::fs::copy(path, &dest).map_err(|e| format!("backup de {}: {e}", path.display()))?;
    // índice para desfazer: última cópia de cada arquivo
    let index = dir.join("index.jsonl");
    let line = serde_json::json!({ "file": path.display().to_string(), "backup": dest.display().to_string(), "at": crate::model::now_ms() });
    use std::io::Write;
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(index) {
        let _ = writeln!(f, "{line}");
    }
    Ok(Some(dest))
}

/// Grava com backup. `expected_mtime` = 0 pula a checagem de conflito.
pub fn write(path: &Path, content: &str, expected_mtime: u64) -> Result<FileInfo, String> {
    if expected_mtime != 0 && path.exists() {
        let now = mtime_ms(path);
        if now != expected_mtime {
            return Err(format!(
                "conflito: {} mudou no disco depois de aberto. Recarregue antes de salvar.",
                path.display()
            ));
        }
    }
    backup(path)?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let tmp = path.with_extension("regente-tmp");
    std::fs::write(&tmp, content).map_err(|e| format!("{}: {e}", tmp.display()))?;
    std::fs::rename(&tmp, path).map_err(|e| format!("{}: {e}", path.display()))?;
    read(path)
}

/// Volta a última cópia de segurança de um arquivo (a atual também vira backup).
pub fn undo(path: &Path) -> Result<FileInfo, String> {
    let index = crate::paths::backup_dir().join("index.jsonl");
    let text = std::fs::read_to_string(&index).map_err(|_| "não há backups".to_string())?;
    let want = path.display().to_string();
    let entries: Vec<serde_json::Value> = text.lines().filter_map(|l| serde_json::from_str(l).ok()).collect();
    let last = entries
        .iter()
        .rev()
        .find(|e| e["file"].as_str() == Some(want.as_str()))
        .and_then(|e| e["backup"].as_str())
        .ok_or_else(|| format!("nenhum backup de {want}"))?
        .to_string();
    let previous = std::fs::read_to_string(&last).map_err(|e| format!("{last}: {e}"))?;
    // apaga a entrada usada, para o próximo desfazer voltar mais um passo
    let kept: Vec<String> = {
        let mut removed = false;
        let mut out: Vec<String> = Vec::new();
        for l in text.lines().rev() {
            let is_it = !removed
                && serde_json::from_str::<serde_json::Value>(l).ok().and_then(|e| e["backup"].as_str().map(|b| b == last)).unwrap_or(false);
            if is_it {
                removed = true;
            } else {
                out.push(l.to_string());
            }
        }
        out.reverse();
        out
    };
    std::fs::write(&index, kept.join("\n") + if kept.is_empty() { "" } else { "\n" }).map_err(|e| e.to_string())?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    std::fs::write(path, previous).map_err(|e| e.to_string())?;
    read(path)
}

/// Apaga com backup antes.
pub fn delete(path: &Path) -> Result<(), String> {
    backup(path)?;
    if path.is_dir() {
        return Err("apagar pastas não é permitido por aqui".into());
    }
    std::fs::remove_file(path).map_err(|e| format!("{}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn write_backup_conflict_and_undo() {
        let root = std::env::temp_dir().join(format!("regente-files-{}", crate::model::new_id()));
        std::env::set_var("REGENTE_HOME", &root);
        let file = root.join("x/role.md");
        let a = write(&file, "um", 0).unwrap();
        let b = write(&file, "dois", a.mtime).unwrap();
        assert_eq!(b.content, "dois");
        // mtime antigo = conflito
        std::thread::sleep(std::time::Duration::from_millis(15));
        std::fs::write(&file, "fora").unwrap();
        assert!(write(&file, "tres", b.mtime).is_err());
        let back = undo(&file).unwrap();
        assert_eq!(back.content, "um");
        let _ = std::fs::remove_dir_all(&root);
    }
}
