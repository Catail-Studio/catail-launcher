//! Installing, updating and removing apps, for the website/GitHub build only. The Store build
//! leaves all of this to the Store (Store Policies 10.1.5) and has none of it compiled in.

use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde::Serialize;

use crate::catalog::CatalogApp;
use crate::detect;
use crate::releases::Release;
use crate::verify::{self, Proof};

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    pub id: String,
    /// "download", "verify", "install" or "remove".
    pub stage: &'static str,
    pub received: u64,
    pub total: Option<u64>,
}

pub fn temp_dir() -> PathBuf {
    std::env::temp_dir().join("catail-launcher")
}

async fn download(
    client: &reqwest::Client,
    url: &str,
    target: &Path,
    report: &impl Fn(u64, Option<u64>),
) -> Result<(), String> {
    let mut response = client
        .get(url)
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(|e| format!("NETWORK: {e}"))?;
    let total = response.content_length();
    let part = target.with_extension("part");
    let mut file = File::create(&part).map_err(|e| e.to_string())?;
    let mut received = 0u64;
    let mut last = Instant::now();
    report(0, total);
    loop {
        let chunk = match response.chunk().await {
            Ok(Some(chunk)) => chunk,
            Ok(None) => break,
            Err(e) => {
                drop(file);
                let _ = fs::remove_file(&part);
                return Err(format!("NETWORK: {e}"));
            }
        };
        if let Err(e) = file.write_all(&chunk) {
            drop(file);
            let _ = fs::remove_file(&part);
            return Err(e.to_string());
        }
        received += chunk.len() as u64;
        if last.elapsed() > Duration::from_millis(120) {
            last = Instant::now();
            report(received, total);
        }
    }
    drop(file);
    report(received, total);
    fs::rename(&part, target).map_err(|e| e.to_string())
}

/// Downloads the release's installer and checks it. Returns the file, ready to run.
pub async fn fetch(
    client: &reqwest::Client,
    app: &CatalogApp,
    release: &Release,
    progress: &impl Fn(Progress),
) -> Result<PathBuf, String> {
    let dir = temp_dir();
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    // The name comes from GitHub; keep only its last part.
    let name = Path::new(&release.file_name)
        .file_name()
        .ok_or("bad installer name")?;
    let target = dir.join(name);
    let report = |received, total| {
        progress(Progress {
            id: app.id.clone(),
            stage: "download",
            received,
            total,
        })
    };
    download(client, &release.url, &target, &report).await?;

    progress(Progress {
        id: app.id.clone(),
        stage: "verify",
        received: 0,
        total: None,
    });
    // The signature that came with the release file, or the `.sig` next to the installer.
    let signature = match (&release.signature, &release.signature_url) {
        (Some(inline), _) => Some(inline.clone()),
        (None, Some(url)) => Some(
            client
                .get(url)
                .send()
                .await
                .and_then(|r| r.error_for_status())
                .map_err(|e| format!("NETWORK: {e}"))?
                .text()
                .await
                .map_err(|e| format!("NETWORK: {e}"))?,
        ),
        (None, None) => None,
    };
    let checked = match (&signature, app.sha256.get(&release.file_name)) {
        (Some(sig), _) => verify::installer(&target, Proof::Signature(sig)),
        (None, Some(sum)) => verify::installer(&target, Proof::Sha256(sum)),
        (None, None) => Err("UNVERIFIED".into()),
    };
    if let Err(e) = checked {
        let _ = fs::remove_file(&target);
        return Err(if e == "UNVERIFIED" {
            e
        } else {
            format!("VERIFY: {e}")
        });
    }
    Ok(target)
}

/// What the person chose for a new install.
#[derive(serde::Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct Choices {
    /// The folder to install into; the installer's own default when empty.
    pub dir: Option<String>,
    pub desktop_shortcut: bool,
    pub open_after: bool,
}

/// How the installer is run: silent (`/S`), as an update (`/UPDATE`: same folder, no new
/// shortcut), without a desktop shortcut (`/NS`), opening the app when done (`/R`), into a
/// folder (`/D=`, which NSIS wants last and unquoted, spaces and all).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Run {
    pub update: bool,
    pub shortcut: bool,
    pub open_after: bool,
    pub dir: Option<String>,
}

impl Run {
    pub fn args(&self) -> (Vec<&'static str>, Option<String>) {
        let mut args = vec!["/S"];
        if self.update {
            args.push("/UPDATE");
        } else if !self.shortcut {
            args.push("/NS");
        }
        if self.open_after {
            args.push("/R");
        }
        let dir = if self.update {
            None
        } else {
            self.dir.clone().filter(|d| !d.trim().is_empty())
        };
        (
            args,
            dir.map(|d| format!("/D={}", d.trim().trim_end_matches(['\\', '/']))),
        )
    }
}

/// Runs a checked installer silently and waits for it. The studio's installers are per-user,
/// so no administrator prompt; a running copy of the app is closed by the installer.
pub fn run_installer(path: &Path, run: &Run) -> Result<(), String> {
    let mut command = std::process::Command::new(path);
    let (args, dir) = run.args();
    command.args(args);
    if let Some(dir) = dir {
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.raw_arg(dir);
        }
        #[cfg(not(windows))]
        command.arg(dir);
    }
    let status = command.status().map_err(|e| format!("INSTALL: {e}"))?;
    let _ = fs::remove_file(path);
    if status.success() {
        Ok(())
    } else {
        Err(format!(
            "INSTALL: exit code {}",
            status.code().unwrap_or(-1)
        ))
    }
}

/// Whether the app can be installed into this folder: it exists or can be made, and a file can
/// be written there (Program Files can't, without an administrator).
pub fn check_folder(dir: &Path) -> Result<(), String> {
    if !dir.is_absolute() {
        return Err("NOT_WRITABLE".into());
    }
    let made = !dir.exists();
    fs::create_dir_all(dir).map_err(|_| "NOT_WRITABLE".to_string())?;
    let probe = dir.join(".catail-launcher-check");
    let ok = fs::write(&probe, b"ok").is_ok();
    let _ = fs::remove_file(&probe);
    if made {
        let _ = fs::remove_dir(dir);
    }
    if ok {
        Ok(())
    } else {
        Err("NOT_WRITABLE".into())
    }
}

/// Starts a checked installer and doesn't wait: for the launcher's own update, which has to
/// quit so the installer can replace it.
pub fn start_installer(path: &Path) -> Result<(), String> {
    std::process::Command::new(path)
        // An update: same folder, and no desktop shortcut the person may have removed.
        .args(["/S", "/UPDATE", "/R"])
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("INSTALL: {e}"))
}

/// Removes an app with its own uninstaller. NSIS uninstallers hand over to a copy of themselves
/// and return at once, so this waits for the app's entry to leave the uninstall list instead.
/// The app's settings stay, as when it is removed from Windows' own list.
pub fn uninstall(app: &CatalogApp) -> Result<(), String> {
    let command = detect::uninstall_entry(&app.uninstall_key)
        .and_then(|e| e.uninstall)
        .ok_or("NOT_INSTALLED")?;
    let (program, args) = detect::silent_uninstall(&command);
    std::process::Command::new(&program)
        .args(&args)
        .status()
        .map_err(|e| format!("UNINSTALL: {e}"))?;
    let started = Instant::now();
    while started.elapsed() < Duration::from_secs(120) {
        if detect::uninstall_entry(&app.uninstall_key).is_none() {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(400));
    }
    Err("UNINSTALL: timed out".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{catalog, releases};

    #[test]
    fn builds_installer_arguments() {
        let fresh = Run {
            shortcut: true,
            open_after: true,
            dir: Some(r"D:\Uygulamalar\Catail PDF\".into()),
            ..Default::default()
        };
        assert_eq!(
            fresh.args(),
            (
                vec!["/S", "/R"],
                Some(r"/D=D:\Uygulamalar\Catail PDF".to_string())
            )
        );
        let quiet = Run {
            dir: Some("  ".into()),
            ..Default::default()
        };
        assert_eq!(quiet.args(), (vec!["/S", "/NS"], None));
        // An update stays where it is and adds no shortcut.
        let update = Run {
            update: true,
            open_after: true,
            dir: Some(r"D:\x".into()),
            ..Default::default()
        };
        assert_eq!(update.args(), (vec!["/S", "/UPDATE", "/R"], None));
    }

    #[test]
    fn checks_folders() {
        let dir = tempfile::tempdir().unwrap();
        let inside = dir.path().join("Catail PDF");
        assert!(check_folder(&inside).is_ok());
        // Checking leaves nothing behind.
        assert!(!inside.exists());
        assert!(check_folder(Path::new("relative/path")).is_err());
    }

    /// Downloads and checks real installers from GitHub without running them: Catail-SS by its
    /// minisign signature, Catail Convert 0.1.1 by the catalog's SHA-256. Needs the internet:
    /// `cargo test -- --ignored`.
    #[test]
    #[ignore]
    fn real_releases_pass_the_checks() {
        tauri::async_runtime::block_on(async {
            let client = releases::client().unwrap();
            let c = catalog::built_in();
            for id in ["catail", "convert"] {
                let app = c.app(id).unwrap();
                let release = releases::latest(&client, app)
                    .await
                    .unwrap()
                    .expect("released");
                let file = fetch(&client, app, &release, &|_| {})
                    .await
                    .unwrap_or_else(|e| panic!("{id}: {e}"));
                assert!(file.is_file());
                let _ = fs::remove_file(file);
            }
        });
    }

    #[test]
    fn tampered_download_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("x.exe");
        fs::write(&path, b"not the real installer").unwrap();
        let sig = include_str!("../fixtures/signed.txt.sig");
        assert!(verify::installer(&path, Proof::Signature(sig)).is_err());
    }
}
