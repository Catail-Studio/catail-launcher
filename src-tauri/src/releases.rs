//! Where each app's newest installer is. First the `latest.json` file every release carries
//! (Tauri's updater file, served by GitHub's file host with no request limit); the GitHub API, which
//! allows only 60 requests an hour from one address, is asked only for apps without that file.
//! Drafts, pre-releases and releases whose installer isn't uploaded yet are skipped either way.

use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::catalog::{self, CatalogApp};

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Release {
    pub version: String,
    pub file_name: String,
    #[serde(skip)]
    pub url: String,
    /// 0 when unknown.
    pub size: u64,
    /// The installer's signature itself, when the release file carries it.
    #[serde(skip)]
    pub signature: Option<String>,
    /// Where the installer's `.sig` is, when the release has one.
    #[serde(skip)]
    pub signature_url: Option<String>,
}

#[derive(Deserialize)]
struct GhRelease {
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<GhAsset>,
}

#[derive(Deserialize)]
struct GhAsset {
    name: String,
    browser_download_url: String,
    #[serde(default)]
    size: u64,
}

/// Tauri's `latest.json`.
#[derive(Deserialize)]
struct LatestJson {
    version: String,
    #[serde(default)]
    platforms: std::collections::HashMap<String, LatestPlatform>,
}

#[derive(Deserialize)]
struct LatestPlatform {
    url: String,
    #[serde(default)]
    signature: String,
}

pub fn client() -> Result<reqwest::Client, String> {
    if rustls::crypto::CryptoProvider::get_default().is_none() {
        let _ = rustls::crypto::ring::default_provider().install_default();
    }
    reqwest::Client::builder()
        .user_agent(concat!("CatailLauncher/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(10))
        .read_timeout(Duration::from_secs(30))
        .build()
        .map_err(|e| e.to_string())
}

/// The installer named in a `latest.json`, if it is this app's and comes from its own releases.
fn from_latest_json(app: &CatalogApp, body: &[u8]) -> Option<Release> {
    let latest: LatestJson = serde_json::from_slice(body).ok()?;
    let platform = ["windows-x86_64-nsis", "windows-x86_64"]
        .iter()
        .find_map(|key| latest.platforms.get(*key))?;
    let prefix = format!("https://github.com/{}/releases/download/", app.repo);
    if !platform.url.starts_with(&prefix) {
        return None;
    }
    let file_name = platform.url.rsplit('/').next()?.replace("%20", " ");
    let version = catalog::version_in(&app.installer, &file_name)?;
    if version != latest.version.trim_start_matches(['v', 'V']) {
        return None;
    }
    Some(Release {
        version,
        file_name,
        url: platform.url.clone(),
        size: 0,
        signature: Some(platform.signature.clone()).filter(|s| !s.trim().is_empty()),
        signature_url: None,
    })
}

/// The newest installer among releases as GitHub's API lists them (newest first).
fn pick(app: &CatalogApp, releases: Vec<GhRelease>) -> Option<Release> {
    releases
        .into_iter()
        .filter(|r| !r.draft && !r.prerelease)
        .find_map(|r| {
            let installer = r
                .assets
                .iter()
                .find_map(|a| catalog::version_in(&app.installer, &a.name).map(|v| (v, a)))?;
            let (version, asset) = installer;
            let sig_name = format!("{}.sig", asset.name);
            let signature_url = r
                .assets
                .iter()
                .find(|a| a.name == sig_name)
                .map(|a| a.browser_download_url.clone());
            Some(Release {
                version,
                file_name: asset.name.clone(),
                url: asset.browser_download_url.clone(),
                size: asset.size,
                signature: None,
                signature_url,
            })
        })
}

/// The installer's size, from the file host (best effort: 0 if it doesn't say).
async fn size_of(client: &reqwest::Client, url: &str) -> u64 {
    match client.head(url).send().await {
        Ok(r) if r.status().is_success() => r.content_length().unwrap_or(0),
        _ => 0,
    }
}

async fn from_api(client: &reqwest::Client, app: &CatalogApp) -> Result<Option<Release>, String> {
    let url = format!(
        "https://api.github.com/repos/{}/releases?per_page=10",
        app.repo
    );
    let response = client
        .get(url)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|e| format!("NETWORK: {e}"))?;
    // A repository that isn't public yet.
    if response.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(None);
    }
    let response = response
        .error_for_status()
        .map_err(|e| format!("NETWORK: {e}"))?;
    let body = response
        .bytes()
        .await
        .map_err(|e| format!("NETWORK: {e}"))?;
    let releases: Vec<GhRelease> =
        serde_json::from_slice(&body).map_err(|e| format!("NETWORK: {e}"))?;
    Ok(pick(app, releases))
}

/// `Ok(None)`: the app has no published installer yet.
pub async fn latest(client: &reqwest::Client, app: &CatalogApp) -> Result<Option<Release>, String> {
    let url = format!(
        "https://github.com/{}/releases/latest/download/latest.json",
        app.repo
    );
    match client.get(&url).send().await {
        Ok(response) if response.status().is_success() => {
            if let Ok(body) = response.bytes().await {
                if let Some(mut release) = from_latest_json(app, &body) {
                    release.size = size_of(client, &release.url).await;
                    return Ok(Some(release));
                }
            }
        }
        // No release yet, or one without the file: the API knows more.
        Ok(_) => {}
        Err(e) => return Err(format!("NETWORK: {e}")),
    }
    from_api(client, app).await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asset(name: &str) -> GhAsset {
        GhAsset {
            name: name.into(),
            browser_download_url: format!("https://x/{name}"),
            size: 1,
        }
    }

    #[test]
    fn picks_newest_published_installer() {
        let app = catalog::built_in().app("catail").unwrap().clone();
        let releases = vec![
            GhRelease {
                draft: true,
                prerelease: false,
                assets: vec![asset("Catail_1.0.0_x64-setup.exe")],
            },
            GhRelease {
                draft: false,
                prerelease: true,
                assets: vec![asset("Catail_0.9.10_x64-setup.exe")],
            },
            // Being uploaded: no installer yet.
            GhRelease {
                draft: false,
                prerelease: false,
                assets: vec![asset("latest.json")],
            },
            GhRelease {
                draft: false,
                prerelease: false,
                assets: vec![
                    asset("Catail_0.9.9_x64-setup.exe.sig"),
                    asset("Catail_0.9.9_x64-setup.exe"),
                    asset("latest.json"),
                ],
            },
        ];
        let r = pick(&app, releases).unwrap();
        assert_eq!(r.version, "0.9.9");
        assert_eq!(r.file_name, "Catail_0.9.9_x64-setup.exe");
        assert_eq!(
            r.signature_url.as_deref(),
            Some("https://x/Catail_0.9.9_x64-setup.exe.sig")
        );
    }

    #[test]
    fn no_installer_no_release() {
        let app = catalog::built_in().app("pdf").unwrap().clone();
        assert!(pick(
            &app,
            vec![GhRelease {
                draft: false,
                prerelease: false,
                assets: vec![asset("Catail_0.9.9_x64-setup.exe")]
            }]
        )
        .is_none());
    }

    const LATEST: &str = r#"{
      "version": "0.1.2",
      "notes": "x",
      "platforms": {
        "windows-x86_64": {
          "signature": "c2ln",
          "url": "https://github.com/Catail-Studio/catail-convert/releases/download/v0.1.2/Catail.Convert_0.1.2_x64-setup.exe"
        }
      }
    }"#;

    #[test]
    fn reads_latest_json() {
        let app = catalog::built_in().app("convert").unwrap().clone();
        let r = from_latest_json(&app, LATEST.as_bytes()).unwrap();
        assert_eq!(r.version, "0.1.2");
        assert_eq!(r.file_name, "Catail.Convert_0.1.2_x64-setup.exe");
        assert_eq!(r.signature.as_deref(), Some("c2ln"));
    }

    #[test]
    fn refuses_latest_json_pointing_elsewhere() {
        let app = catalog::built_in().app("convert").unwrap().clone();
        // Another repository's file, another app's installer, a version that doesn't match.
        let other_repo = LATEST.replace("Catail-Studio/catail-convert", "someone/else");
        assert!(from_latest_json(&app, other_repo.as_bytes()).is_none());
        let pdf = catalog::built_in().app("pdf").unwrap().clone();
        assert!(from_latest_json(&pdf, LATEST.as_bytes()).is_none());
        let wrong_version = LATEST.replace("\"version\": \"0.1.2\"", "\"version\": \"9.9.9\"");
        assert!(from_latest_json(&app, wrong_version.as_bytes()).is_none());
        assert!(from_latest_json(&app, b"not json").is_none());
    }
}
