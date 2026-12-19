//! Onde o Regente guarda as coisas.
//!
//! `REGENTE_HOME` troca tudo de lugar de uma vez (útil para testar sem mexer na
//! configuração real): `$REGENTE_HOME/config`, `$REGENTE_HOME/data` e
//! `$REGENTE_HOME/run`.
//!
//! The AppImage section at the end covers what changes when Regente runs from an AppImage.

use std::collections::HashMap;
use std::ffi::{OsStr, OsString};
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

// ---------- AppImage ----------

/// Mark left in the environment by the AppImage's AppRun (`packaging/appimage/AppRun`):
/// the names of the variables that it and the linuxdeploy hooks change. The value each
/// one had before is kept in `REGENTE_HOST_<NAME>` (absent if it was not set).
const HOST_ENV_MARK: &str = "REGENTE_HOST_ENV_SAVED";
const HOST_ENV_PREFIX: &str = "REGENTE_HOST_";
/// Variables the AppImage runtime creates before AppRun starts.
const APPIMAGE_RUNTIME_ENV: &[&str] = &["APPIMAGE", "APPDIR", "ARGV0", "OWD"];

fn appdir() -> Option<PathBuf> {
    let dir = std::env::var_os("APPDIR").filter(|v| !v.is_empty()).map(PathBuf::from)?;
    Some(dir.canonicalize().unwrap_or(dir))
}

/// The `.AppImage` file this process runs from, or `None` outside an AppImage. Only
/// counts when the executable lives inside `$APPDIR` (the mount point), so an
/// `APPIMAGE` inherited from some other AppImage is ignored.
pub fn appimage() -> Option<PathBuf> {
    let image = std::env::var_os("APPIMAGE").filter(|v| !v.is_empty()).map(PathBuf::from)?;
    let appdir = appdir()?;
    let exe = std::env::current_exe().ok()?;
    (exe.starts_with(&appdir) && image.is_file()).then_some(image)
}

/// This executable, used to start the daemon, open the window and as the target of the
/// `maestri` shim. In an AppImage it is the `.AppImage` file: `current_exe` would point
/// into the temporary mount, which goes away when the process that mounted it exits.
pub fn self_exe() -> PathBuf {
    appimage()
        .or_else(|| std::env::current_exe().ok().map(|p| p.canonicalize().unwrap_or(p)))
        .unwrap_or_else(|| PathBuf::from("regente"))
}

/// The environment from before the AppImage, for child processes (the daemon, the
/// terminals, `git`, `gdbus`, `xdg-open`): `(name, Some(value))` restores the original
/// value and `(name, None)` removes the variable. Empty outside an AppImage.
///
/// AppRun and the GTK plugin hook change `GTK_*`, `GDK_*`, `GIO_*`, `XDG_DATA_DIRS`...
/// If inherited, they would make system programs load themes, modules and schemas from
/// the package, which disappear when the window closes and the mount is undone.
pub fn host_env() -> Vec<(OsString, Option<OsString>)> {
    host_env_from(std::env::vars_os())
}

fn host_env_from(vars: impl IntoIterator<Item = (OsString, OsString)>) -> Vec<(OsString, Option<OsString>)> {
    let vars: HashMap<OsString, OsString> = vars.into_iter().collect();
    let Some(saved) = vars.get(OsStr::new(HOST_ENV_MARK)) else {
        return Vec::new();
    };
    let mut out: Vec<(OsString, Option<OsString>)> = Vec::new();
    for name in saved.to_string_lossy().split_whitespace() {
        let skip = APPIMAGE_RUNTIME_ENV.contains(&name) || name.starts_with(HOST_ENV_PREFIX) || out.iter().any(|(k, _)| k == name);
        if !skip {
            let original = vars.get(OsStr::new(&format!("{HOST_ENV_PREFIX}{name}"))).cloned();
            out.push((name.into(), original));
        }
    }
    // the runtime creates these; the saved copies and the mark don't go to children
    // either (an AppImage started from there saves the environment again)
    let mut extra: Vec<OsString> = APPIMAGE_RUNTIME_ENV.iter().map(OsString::from).collect();
    let mut copies: Vec<OsString> = vars.keys().filter(|k| k.to_string_lossy().starts_with(HOST_ENV_PREFIX)).cloned().collect();
    copies.sort();
    extra.extend(copies);
    out.extend(extra.into_iter().map(|k| (k, None)));
    out
}

/// A variable's value as it was before the AppImage (see [`host_env`]).
pub fn host_var(name: &str) -> Option<OsString> {
    match host_env().into_iter().find(|(k, _)| k == name) {
        Some((_, v)) => v,
        None => std::env::var_os(name),
    }
}

/// Working directory for a child process when the current one is inside the AppImage
/// mount (the window runs in `$APPDIR/usr`, and the mount goes away when it closes): the
/// directory the AppImage was started from (`$OWD`) or the home directory. `None` when
/// the current one is fine.
pub fn host_cwd() -> Option<PathBuf> {
    let appdir = appdir()?;
    let cwd = std::env::current_dir().ok()?;
    if !cwd.starts_with(&appdir) {
        return None;
    }
    let owd = std::env::var_os("OWD").map(PathBuf::from).filter(|d| d.is_dir() && !d.starts_with(&appdir));
    Some(owd.unwrap_or_else(home))
}

/// Sets up a child process to run as if there were no AppImage: the environment from
/// before it ([`host_env`]), a working directory outside the mount ([`host_cwd`]) and
/// none of the file descriptors the AppImage runtime left open.
pub fn host_command(cmd: &mut std::process::Command) -> &mut std::process::Command {
    for (key, value) in host_env() {
        match value {
            Some(v) => cmd.env(key, v),
            None => cmd.env_remove(key),
        };
    }
    if let Some(dir) = host_cwd() {
        cmd.current_dir(dir);
    }
    if appimage().is_some() {
        // The runtime keeps the mount while anyone holds its keepalive pipe (and the
        // mount's directory fd), both inherited without close-on-exec: the daemon or a
        // browser started from the window would keep the window's mount after it closes.
        // Mark every fd >= 3 close-on-exec in the child (Linux >= 5.11; ignored before).
        // The fds Command set up are already 0-2, and its own pipe is close-on-exec.
        use std::os::unix::process::CommandExt;
        unsafe {
            cmd.pre_exec(|| {
                libc::syscall(libc::SYS_close_range, 3 as libc::c_uint, libc::c_uint::MAX, libc::CLOSE_RANGE_CLOEXEC);
                Ok(())
            });
        }
    }
    cmd
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env(pairs: &[(&str, &str)]) -> Vec<(OsString, OsString)> {
        pairs.iter().map(|(k, v)| (OsString::from(k), OsString::from(v))).collect()
    }

    fn show(out: &[(OsString, Option<OsString>)]) -> Vec<(String, Option<String>)> {
        out.iter().map(|(k, v)| (k.to_string_lossy().into_owned(), v.as_ref().map(|v| v.to_string_lossy().into_owned()))).collect()
    }

    #[test]
    fn host_env_is_empty_outside_appimage() {
        let out = host_env_from(env(&[("PATH", "/usr/bin"), ("APPIMAGE", "/x/R.AppImage"), ("GTK_THEME", "Adwaita")]));
        assert!(out.is_empty());
    }

    #[test]
    fn host_env_restores_and_removes() {
        let out = host_env_from(env(&[
            ("REGENTE_HOST_ENV_SAVED", "PATH XDG_DATA_DIRS GTK_THEME APPDIR PATH"),
            ("REGENTE_HOST_PATH", "/usr/bin:/bin"),
            ("REGENTE_HOST_XDG_DATA_DIRS", ""),
            ("PATH", "/usr/bin:/bin"),
            ("XDG_DATA_DIRS", "/tmp/.mount_x/usr/share:/usr/share:"),
            ("GTK_THEME", "Adwaita:dark"),
            ("APPDIR", "/tmp/.mount_x"),
            ("APPIMAGE", "/x/R.AppImage"),
            ("HOME", "/home/me"),
        ]));
        let s = |v: &str| Some(v.to_string());
        assert_eq!(
            show(&out),
            vec![
                ("PATH".into(), s("/usr/bin:/bin")),
                // was set but empty: stays empty
                ("XDG_DATA_DIRS".into(), s("")),
                // was not set: removed
                ("GTK_THEME".into(), None),
                ("APPIMAGE".into(), None),
                ("APPDIR".into(), None),
                ("ARGV0".into(), None),
                ("OWD".into(), None),
                ("REGENTE_HOST_ENV_SAVED".into(), None),
                ("REGENTE_HOST_PATH".into(), None),
                ("REGENTE_HOST_XDG_DATA_DIRS".into(), None),
            ]
        );
    }
}
