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
    let signature = match &release.signature_url {
        Some(url) => Some(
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
        None => None,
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

/// Runs a checked installer silently and waits for it. The studio's installers are per-user,
/// so no administrator prompt. A running copy of the app is closed by the installer; `reopen`
/// starts it again afterwards (`/R`).
pub fn run_installer(path: &Path, reopen: bool) -> Result<(), String> {
    let mut command = std::process::Command::new(path);
    command.arg("/S");
    if reopen {
        command.arg("/R");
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

/// Starts a checked installer and doesn't wait: for the launcher's own update, which has to
/// quit so the installer can replace it.
pub fn start_installer(path: &Path) -> Result<(), String> {
    std::process::Command::new(path)
        .args(["/S", "/R"])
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
                let release = releases::latest(&client, app).await.unwrap().expect("released");
                let file = fetch(&client, app, &release, &|_| {}).await.unwrap_or_else(|e| panic!("{id}: {e}"));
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
