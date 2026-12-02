//! The list of the studio's apps. A copy ships inside the launcher; a newer one is read from the
//! website (`apps.json` + `apps.json.sig`) and used only when its signature checks out, so a new
//! app shows up without a launcher update and nobody can slip a fake entry in.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::verify;

pub const REMOTE_URL: &str = "https://catailstudio.com/apps.json";
const BUILT_IN: &str = include_str!("../apps.json");
/// The catalog format this launcher understands.
const SCHEMA: u32 = 1;

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Localized {
    pub tr: String,
    pub en: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct CatalogApp {
    pub id: String,
    pub name: String,
    /// The letter mark ("Ss", "C", …).
    pub mark: String,
    /// The app's name in the bridge folder (`<bridge>.json`, `<bridge>.lock`).
    pub bridge: String,
    /// "owner/name" on GitHub.
    pub repo: String,
    /// The installer's file name on the release page, `*` standing for the version.
    pub installer: String,
    /// The installer's key under `...\CurrentVersion\Uninstall`.
    pub uninstall_key: String,
    pub exe: String,
    /// The Microsoft Store product id, once the app is listed there.
    pub store_id: Option<String>,
    /// This launcher's own entry: never shown as a card, used for its own updates.
    #[serde(rename = "self")]
    pub is_self: bool,
    pub page: Localized,
    pub tagline: Localized,
    /// SHA-256 sums of installers that have no minisign signature, by file name.
    pub sha256: BTreeMap<String, String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Catalog {
    pub schema: u32,
    /// The day it was last changed, "YYYY-MM-DD"; the newer of two copies wins.
    pub updated: String,
    pub apps: Vec<CatalogApp>,
}

impl Catalog {
    pub fn app(&self, id: &str) -> Option<&CatalogApp> {
        self.apps.iter().find(|a| a.id == id)
    }
}

pub fn parse(bytes: &[u8]) -> Result<Catalog, String> {
    let catalog: Catalog = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
    if catalog.schema != SCHEMA {
        return Err(format!("catalog schema {} is not {SCHEMA}", catalog.schema));
    }
    if catalog
        .apps
        .iter()
        .any(|a| a.id.is_empty() || a.repo.is_empty() || !a.installer.contains('*'))
    {
        return Err("catalog has an incomplete app".into());
    }
    Ok(catalog)
}

pub fn built_in() -> Catalog {
    parse(BUILT_IN.as_bytes()).expect("the built-in catalog is valid")
}

/// The website's copy if it is signed by the studio and not older than the built-in one.
pub fn choose(remote: Option<(&[u8], &str)>) -> Catalog {
    let own = built_in();
    let Some((bytes, signature)) = remote else {
        return own;
    };
    if verify::minisign(bytes, signature, verify::STUDIO_KEY).is_err() {
        return own;
    }
    match parse(bytes) {
        // ISO dates compare as text.
        Ok(remote) if remote.updated >= own.updated => remote,
        _ => own,
    }
}

/// Splits `Catail_0.9.9_x64-setup.exe` by the pattern `Catail_*_x64-setup.exe`: the version, or
/// `None` when the name doesn't fit. GitHub turns spaces into dots, so either matches.
pub fn version_in(pattern: &str, file_name: &str) -> Option<String> {
    let (head, tail) = pattern.split_once('*')?;
    let norm = |s: &str| s.to_ascii_lowercase().replace(' ', ".");
    let name = norm(file_name);
    let (head, tail) = (norm(head), norm(tail));
    if name.len() < head.len() + tail.len() || !name.starts_with(&head) || !name.ends_with(&tail) {
        return None;
    }
    let version = &file_name[head.len()..file_name.len() - tail.len()];
    let version = version.trim_start_matches(['v', 'V']);
    let ok = !version.is_empty()
        && version
            .split('.')
            .all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()));
    ok.then(|| version.to_string())
}

/// Compares "1.2.10" and "1.2.9" as numbers.
pub fn newer(candidate: &str, current: &str) -> bool {
    let parts = |v: &str| -> Vec<u64> {
        v.trim_start_matches(['v', 'V'])
            .split('.')
            .map(|p| p.parse().unwrap_or(0))
            .collect()
    };
    let (a, b) = (parts(candidate), parts(current));
    for i in 0..a.len().max(b.len()) {
        let (x, y) = (
            a.get(i).copied().unwrap_or(0),
            b.get(i).copied().unwrap_or(0),
        );
        if x != y {
            return x > y;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn built_in_catalog_is_valid() {
        let c = built_in();
        assert!(c.app("catail").is_some());
        assert!(c.app("convert").is_some());
        assert!(c.apps.iter().filter(|a| a.is_self).count() == 1);
    }

    #[test]
    fn reads_versions_from_installer_names() {
        assert_eq!(
            version_in("Catail_*_x64-setup.exe", "Catail_0.9.9_x64-setup.exe").as_deref(),
            Some("0.9.9")
        );
        assert_eq!(
            version_in(
                "Catail.Convert_*_x64-setup.exe",
                "Catail.Convert_0.1.1_x64-setup.exe"
            )
            .as_deref(),
            Some("0.1.1")
        );
        assert_eq!(
            version_in(
                "Catail.Convert_*_x64-setup.exe",
                "Catail Convert_0.1.1_x64-setup.exe"
            )
            .as_deref(),
            Some("0.1.1")
        );
        // Not the queue app's installer, nor its signature.
        assert_eq!(
            version_in(
                "Catail_*_x64-setup.exe",
                "Catail.Convert_0.1.1_x64-setup.exe"
            ),
            None
        );
        assert_eq!(
            version_in("Catail_*_x64-setup.exe", "Catail_0.9.9_x64-setup.exe.sig"),
            None
        );
        assert_eq!(
            version_in("Catail_*_x64-setup.exe", "Catail__x64-setup.exe"),
            None
        );
    }

    #[test]
    fn compares_versions() {
        assert!(newer("0.9.10", "0.9.9"));
        assert!(newer("1.0.0", "0.99.99"));
        assert!(!newer("0.9.9", "0.9.9"));
        assert!(!newer("0.9.8", "0.9.9"));
        assert!(newer("v1.1", "1.0.5"));
    }

    #[test]
    fn unsigned_remote_catalog_is_ignored() {
        let mut fake = built_in();
        fake.updated = "2999-01-01".into();
        fake.apps.clear();
        let bytes = serde_json::to_vec(&fake).unwrap();
        assert_eq!(choose(Some((&bytes, "bm90IGEgc2lnbmF0dXJl"))), built_in());
        assert_eq!(choose(None), built_in());
    }

    /// The website's signed copy (`web site/public/apps.json`) passes the launcher's check. Run
    /// after `npm run apps` in the website folder: `cargo test -- --ignored`.
    #[test]
    #[ignore]
    fn website_catalog_is_signed() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../web site/public");
        let body = std::fs::read(dir.join("apps.json")).unwrap();
        let sig = std::fs::read_to_string(dir.join("apps.json.sig")).unwrap();
        assert!(verify::minisign(&body, &sig, verify::STUDIO_KEY).is_ok());
        assert_eq!(choose(Some((&body, &sig))), parse(&body).unwrap());
    }
}
