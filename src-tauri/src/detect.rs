//! Which of the studio's apps are on this computer, however they got there (this launcher, the
//! website, GitHub or the Store all run the same per-user installer): the installer's entry in
//! the Windows uninstall list, and the app's own note in the bridge folder.

use std::path::PathBuf;

use serde::Serialize;

use crate::bridge;
use crate::catalog::CatalogApp;

#[derive(Serialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Installed {
    pub version: String,
    pub exe: Option<String>,
    /// The command that removes it; `None` when only the bridge note knows about it.
    #[serde(skip)]
    pub uninstaller: Option<String>,
}

/// One entry of the uninstall list.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UninstallEntry {
    pub version: String,
    pub icon: Option<String>,
    pub location: Option<String>,
    pub uninstall: Option<String>,
}

const UNINSTALL: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall";

#[cfg(windows)]
pub fn uninstall_entry(key: &str) -> Option<UninstallEntry> {
    use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_32KEY};
    use winreg::RegKey;

    let path = format!(r"{UNINSTALL}\{key}");
    let roots = [
        RegKey::predef(HKEY_CURRENT_USER).open_subkey(&path),
        RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(&path),
        RegKey::predef(HKEY_LOCAL_MACHINE)
            .open_subkey_with_flags(&path, KEY_READ | KEY_WOW64_32KEY),
    ];
    let found = roots.into_iter().flatten().next()?;
    let text = |name: &str| {
        found
            .get_value::<String, _>(name)
            .ok()
            .filter(|v| !v.trim().is_empty())
    };
    Some(UninstallEntry {
        version: text("DisplayVersion").unwrap_or_default(),
        icon: text("DisplayIcon"),
        location: text("InstallLocation"),
        uninstall: text("QuietUninstallString").or_else(|| text("UninstallString")),
    })
}

#[cfg(not(windows))]
pub fn uninstall_entry(_key: &str) -> Option<UninstallEntry> {
    None
}

/// `"C:\x\app.exe",0` → `C:\x\app.exe`
fn unquote(value: &str) -> String {
    let v = value.trim();
    let v = v
        .strip_prefix('"')
        .map(|rest| rest.split('"').next().unwrap_or(rest))
        .unwrap_or(v);
    v.split(',').next().unwrap_or(v).trim().to_string()
}

fn exe_from(entry: &UninstallEntry, exe_name: &str) -> Option<PathBuf> {
    let from_icon = entry.icon.as_deref().map(|i| PathBuf::from(unquote(i)));
    let from_location = entry
        .location
        .as_deref()
        .map(|l| PathBuf::from(unquote(l)).join(exe_name));
    [from_icon, from_location]
        .into_iter()
        .flatten()
        .find(|p| p.is_file() && p.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe")))
}

pub fn installed(app: &CatalogApp) -> Option<Installed> {
    let entry = uninstall_entry(&app.uninstall_key);
    let presence = bridge::read(&app.bridge).filter(|p| std::path::Path::new(&p.exe).is_file());
    match (entry, presence) {
        (Some(entry), presence) => {
            let exe = exe_from(&entry, &app.exe)
                .or_else(|| presence.as_ref().map(|p| PathBuf::from(&p.exe)));
            // A removed app can leave its uninstall entry behind for a moment; no exe, no app.
            let exe = exe?;
            Some(Installed {
                version: if entry.version.is_empty() {
                    presence.map(|p| p.version).unwrap_or_default()
                } else {
                    entry.version
                },
                exe: Some(exe.display().to_string()),
                uninstaller: entry.uninstall,
            })
        }
        // Copied by hand or a portable build: we can open it but not remove it.
        (None, Some(presence)) => Some(Installed {
            version: presence.version,
            exe: Some(presence.exe),
            uninstaller: None,
        }),
        (None, None) => None,
    }
}

pub fn running(app: &CatalogApp) -> bool {
    bridge::is_running(&app.bridge)
}

/// The uninstaller as a program and its arguments, with `/S` for a silent removal.
pub fn silent_uninstall(command: &str) -> (String, Vec<String>) {
    let command = command.trim();
    let (program, rest) = if let Some(stripped) = command.strip_prefix('"') {
        stripped.split_once('"').unwrap_or((stripped, ""))
    } else {
        // Unquoted, maybe with spaces in the folder name: the program ends at ".exe".
        match command.to_ascii_lowercase().find(".exe") {
            Some(i) => command.split_at(i + 4),
            None => command.split_once(' ').unwrap_or((command, "")),
        }
    };
    let program = program.trim().to_string();
    let mut args: Vec<String> = rest.split_whitespace().map(str::to_string).collect();
    if !args.iter().any(|a| a.eq_ignore_ascii_case("/S")) {
        args.push("/S".into());
    }
    (program, args)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unquotes_registry_paths() {
        assert_eq!(
            unquote(r#""C:\Users\a\AppData\Local\Catail\catail.exe""#),
            r"C:\Users\a\AppData\Local\Catail\catail.exe"
        );
        assert_eq!(unquote(r#""C:\x\app.exe",0"#), r"C:\x\app.exe");
        assert_eq!(unquote(r"C:\x\app.exe,0"), r"C:\x\app.exe");
    }

    #[test]
    fn builds_silent_uninstall() {
        let (p, a) = silent_uninstall(r#""C:\Users\a\AppData\Local\Catail\uninstall.exe""#);
        assert_eq!(p, r"C:\Users\a\AppData\Local\Catail\uninstall.exe");
        assert_eq!(a, vec!["/S"]);
        let (_, a) = silent_uninstall(r#""C:\x\uninstall.exe" /S"#);
        assert_eq!(a, vec!["/S"]);
        let (p, a) = silent_uninstall(r"C:\x\uninstall.exe /P");
        assert_eq!(p, r"C:\x\uninstall.exe");
        assert_eq!(a, vec!["/P", "/S"]);
    }

    #[cfg(windows)]
    #[test]
    fn missing_entry_is_none() {
        assert!(uninstall_entry("Catail Launcher test entry that does not exist").is_none());
    }

    /// Machine-dependent: on a computer with Catail-SS and Convert installed.
    /// `cargo test -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn finds_installed_apps_here() {
        let c = crate::catalog::built_in();
        for id in ["catail", "convert"] {
            let app = c.app(id).unwrap();
            let found = installed(app).unwrap_or_else(|| panic!("{id} not found"));
            println!("{id}: {found:?} running={}", running(app));
            assert!(found.exe.is_some() && found.uninstaller.is_some());
        }
    }
}
