//! Where each app's newest installer is: the releases on its GitHub page. Drafts, pre-releases and
//! releases whose installer isn't uploaded yet are skipped, as on the website.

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
    pub size: u64,
    /// The installer's `.sig`, when the release has one.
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

/// The newest installer among releases as GitHub lists them (newest first).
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
                signature_url,
            })
        })
}

/// `Ok(None)`: the app has no published installer yet.
pub async fn latest(client: &reqwest::Client, app: &CatalogApp) -> Result<Option<Release>, String> {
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
}
