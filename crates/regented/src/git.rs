//! Andares com worktree git: criar, pousar (land) e apagar.
//! Nada aqui roda `reset`, `clean` ou `push`; só `worktree add/remove`, `merge` e
//! `branch -d`, e tudo é recusado se houver trabalho não commitado.

use std::path::Path;
use std::process::Command;

use regente_core::paths;

fn git(dir: &Path, args: &[&str]) -> Result<String, String> {
    let out = paths::host_command(&mut Command::new("git"))
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .map_err(|e| format!("git: {e}"))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
    } else {
        Err(format!("git {}: {}", args.join(" "), String::from_utf8_lossy(&out.stderr).trim()))
    }
}

pub fn is_repo(dir: &Path) -> bool {
    git(dir, &["rev-parse", "--is-inside-work-tree"]).map(|s| s == "true").unwrap_or(false)
}

pub fn toplevel(dir: &Path) -> Option<String> {
    git(dir, &["rev-parse", "--show-toplevel"]).ok()
}

pub fn current_branch(dir: &Path) -> Option<String> {
    git(dir, &["rev-parse", "--abbrev-ref", "HEAD"]).ok()
}

pub fn branch_exists(dir: &Path, branch: &str) -> bool {
    git(dir, &["rev-parse", "--verify", "--quiet", &format!("refs/heads/{branch}")]).is_ok()
}

pub fn dirty(dir: &Path) -> Result<Vec<String>, String> {
    let s = git(dir, &["status", "--porcelain"])?;
    Ok(s.lines().map(|l| l.to_string()).filter(|l| !l.is_empty()).collect())
}

pub fn slug(name: &str) -> String {
    let mut out = String::new();
    for c in name.trim().to_lowercase().chars() {
        let c = match c {
            'á' | 'à' | 'â' | 'ã' => 'a',
            'é' | 'ê' => 'e',
            'í' => 'i',
            'ó' | 'ô' | 'õ' => 'o',
            'ú' => 'u',
            'ç' => 'c',
            c => c,
        };
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    let s = out.trim_matches('-').to_string();
    if s.is_empty() { "andar".into() } else { s }
}

/// `git worktree add` em `dest` com um branch novo (ou existente).
pub fn add_worktree(repo: &Path, dest: &Path, branch: &str, existing: bool) -> Result<(), String> {
    if dest.exists() {
        return Err(format!("já existe algo em {}", dest.display()));
    }
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let dest_s = dest.display().to_string();
    if existing {
        if !branch_exists(repo, branch) {
            return Err(format!("o branch {branch} não existe"));
        }
        git(repo, &["worktree", "add", &dest_s, branch])?;
    } else {
        if branch_exists(repo, branch) {
            return Err(format!("o branch {branch} já existe (use --existing-branch)"));
        }
        git(repo, &["worktree", "add", "-b", branch, &dest_s])?;
    }
    Ok(())
}

/// Traz o branch do andar para o projeto. Com `into`, faz merge nesse branch.
pub fn land(repo: &Path, worktree: &Path, branch: &str, into: Option<&str>) -> Result<String, String> {
    let wt = dirty(worktree)?;
    if !wt.is_empty() {
        return Err(format!("o andar tem trabalho não commitado:\n{}", wt.join("\n")));
    }
    let ground = dirty(repo)?;
    if !ground.is_empty() {
        return Err(format!("o térreo tem trabalho não commitado:\n{}", ground.join("\n")));
    }
    let Some(target) = into else {
        return Ok(format!("branch {branch} mantido no projeto"));
    };
    let current = current_branch(repo).unwrap_or_default();
    if current != target {
        return Err(format!(
            "o térreo está em {current}; troque para {target} antes (o Regente não troca de branch por você)"
        ));
    }
    match git(repo, &["merge", "--no-edit", branch]) {
        Ok(out) => Ok(out),
        Err(e) => {
            let _ = git(repo, &["merge", "--abort"]);
            Err(format!("o merge teria conflito e foi cancelado: {e}"))
        }
    }
}

pub fn remove_worktree(repo: &Path, worktree: &Path, force: bool) -> Result<(), String> {
    let wt = worktree.display().to_string();
    if force {
        git(repo, &["worktree", "remove", "--force", &wt]).map(|_| ())
    } else {
        git(repo, &["worktree", "remove", &wt]).map(|_| ())
    }
}

pub fn delete_branch(repo: &Path, branch: &str) -> Result<(), String> {
    // -d (não -D): recusa se o branch não foi integrado
    git(repo, &["branch", "-d", branch]).map(|_| ())
}
