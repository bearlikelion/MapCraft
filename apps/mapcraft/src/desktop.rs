//! Installs a desktop entry on Linux: a Wayland taskbar takes a window's icon from nowhere else.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use mapcraft_ui::{APP_ID, BRAND};

const ENTRY: &str = include_str!("../assets/mapcraft.desktop");

/// Adds the entry and `icon` to the user's data folder unless one that starts a program still there exists.
pub fn install(icon: &[u8]) -> std::io::Result<()> {
    let set = |name| std::env::var_os(name).filter(|v| !v.is_empty());
    let Some(data) = set("XDG_DATA_HOME").map(PathBuf::from).or_else(|| set("HOME").map(|h| Path::new(&h).join(".local/share"))) else {
        return Ok(());
    };
    let shared: Vec<PathBuf> = std::env::split_paths(&set("XDG_DATA_DIRS").unwrap_or_else(|| "/usr/local/share:/usr/share".into())).collect();
    let exe = std::env::current_exe()?;
    // Programs started from another AppImage inherit its APPIMAGE.
    let packed = set("APPDIR").is_some_and(|d| exe.starts_with(d));
    let program = set("APPIMAGE").filter(|_| packed).map_or(exe, PathBuf::from);
    if install_in(&data, &shared, &program, icon)? {
        // Plasma otherwise notices the entry only after the window is up; other desktops lack the tool.
        let _ = Command::new("kbuildsycoca6").stdout(Stdio::null()).stderr(Stdio::null()).status();
    }
    Ok(())
}

fn install_in(data: &Path, shared: &[PathBuf], program: &Path, icon: &[u8]) -> std::io::Result<bool> {
    // An Exec line needs these escaped, and no entry beats a broken one.
    let Some(program) = program.to_str().filter(|p| !p.contains(['"', '`', '$', '%', '\\', '\n'])) else { return Ok(false) };
    if std::iter::once(data).chain(shared.iter().map(PathBuf::as_path)).any(has_entry) {
        return Ok(false);
    }
    let (apps, icons) = (data.join("applications"), data.join("icons/hicolor/256x256/apps"));
    std::fs::create_dir_all(&apps)?;
    std::fs::create_dir_all(&icons)?;
    std::fs::write(icons.join(format!("{APP_ID}.png")), icon)?;
    std::fs::write(apps.join(format!("{APP_ID}.desktop")), entry(program))?;
    Ok(true)
}

/// Whether an entry in data folder `dir` claims this app's windows and starts a program that is still there.
fn has_entry(dir: &Path) -> bool {
    let files = std::fs::read_dir(dir.join("applications")).into_iter().flatten().flatten().map(|f| f.path());
    files.filter(|f| f.extension().is_some_and(|e| e == "desktop")).filter_map(|f| std::fs::read_to_string(f).ok()).any(|text| {
        let value = |key: &str| text.lines().find_map(|l| l.strip_prefix(key)?.strip_prefix('='));
        let program = value("Exec").and_then(|e| e.strip_prefix('"').map_or_else(|| e.split(' ').next(), |q| q.split('"').next()));
        value("StartupWMClass") == Some(APP_ID) && program.is_some_and(|p| !p.contains('/') || Path::new(p).exists())
    })
}

fn entry(program: &str) -> String {
    let line = |l: &str| match l.split_once('=') {
        Some(("Name", _)) => format!("Name={BRAND}\n"),
        // TryExec hides the entry once the program is deleted.
        Some(("Exec", _)) => format!("Exec=\"{program}\" %f\nTryExec={program}\n"),
        Some((key @ ("Icon" | "StartupWMClass"), _)) => format!("{key}={APP_ID}\n"),
        _ => format!("{l}\n"),
    };
    ENTRY.lines().map(line).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_entry_is_added_once_and_again_when_its_program_is_gone() {
        let dir = tempfile::tempdir().unwrap();
        let (data, shared) = (dir.path().join("data"), [dir.path().join("shared")]);
        let programs = ["one app", "two"].map(|n| dir.path().join(n));
        programs.iter().for_each(|p| std::fs::write(p, "").unwrap());
        let written = || std::fs::read_to_string(data.join(format!("applications/{APP_ID}.desktop"))).unwrap();

        assert!(install_in(&data, &shared, &programs[0], b"png").unwrap());
        assert!(written().contains(&format!("Exec=\"{}\" %f\n", programs[0].display())));
        assert!(written().contains(&format!("Icon={APP_ID}\n")) && written().contains(&format!("StartupWMClass={APP_ID}\n")));
        assert_eq!(std::fs::read(data.join(format!("icons/hicolor/256x256/apps/{APP_ID}.png"))).unwrap(), b"png");

        assert!(!install_in(&data, &shared, &programs[1], b"png").unwrap(), "a working entry stays as it is");
        std::fs::remove_file(&programs[0]).unwrap();
        assert!(install_in(&data, &shared, &programs[1], b"png").unwrap(), "one whose program is gone is replaced");
        assert!(written().contains("two"));
        assert!(!install_in(&dir.path().join("other"), &[data], &programs[1], b"png").unwrap(), "a system wide entry counts too");
    }
}
