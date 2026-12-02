//! Nothing the launcher downloads is used before it is checked: minisign signatures made with
//! the studio's updater key (the same check Catail-SS's own updater does), or a SHA-256 sum
//! listed in the signed catalog for installers released without a signature.

use std::fs::File;
use std::io::Read;
use std::path::Path;

use base64::Engine;
use sha2::{Digest, Sha256};

/// The studio's public updater key, as in Catail-SS's tauri.conf.json (base64 of the minisign
/// public key file). Only the public half; the private one never leaves the release machine.
pub const STUDIO_KEY: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IDgwRTcyRURDQzAwQjE5OUIKUldTYkdRdkEzQzduZ0ladXNiWXlpWlZOQ0RCTTFlSDdjdE5pN1BZbGpHKzBEU3dIT2U5akRYY00K";

fn unbase64(text: &str) -> Result<String, String> {
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(text.trim())
        .map_err(|e| e.to_string())?;
    String::from_utf8(bytes).map_err(|e| e.to_string())
}

/// Checks `data` against a Tauri-style signature file (base64 of a minisign signature).
pub fn minisign(data: &[u8], signature_b64: &str, key_b64: &str) -> Result<(), String> {
    let key = minisign_verify::PublicKey::decode(&unbase64(key_b64)?).map_err(|e| e.to_string())?;
    let signature =
        minisign_verify::Signature::decode(&unbase64(signature_b64)?).map_err(|e| e.to_string())?;
    key.verify(data, &signature, true)
        .map_err(|e| e.to_string())
}

pub fn sha256_file(path: &Path) -> std::io::Result<String> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 256 * 1024];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect())
}

/// What vouches for a downloaded installer.
pub enum Proof<'a> {
    /// The `.sig` file published next to it.
    Signature(&'a str),
    /// A sum from the signed catalog.
    Sha256(&'a str),
}

pub fn installer(path: &Path, proof: Proof) -> Result<(), String> {
    match proof {
        Proof::Signature(sig) => {
            let data = std::fs::read(path).map_err(|e| e.to_string())?;
            minisign(&data, sig, STUDIO_KEY)
        }
        Proof::Sha256(expected) => {
            let actual = sha256_file(path).map_err(|e| e.to_string())?;
            if actual.eq_ignore_ascii_case(expected.trim()) {
                Ok(())
            } else {
                Err("SHA-256 does not match".into())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn studio_key_decodes() {
        assert!(minisign_verify::PublicKey::decode(&unbase64(STUDIO_KEY).unwrap()).is_ok());
    }

    #[test]
    fn accepts_the_studio_signature_and_nothing_else() {
        let data = include_bytes!("../fixtures/signed.txt");
        let sig = include_str!("../fixtures/signed.txt.sig");
        assert!(minisign(data, sig, STUDIO_KEY).is_ok());
        let mut changed = data.to_vec();
        changed[0] ^= 1;
        assert!(minisign(&changed, sig, STUDIO_KEY).is_err());
    }

    #[test]
    fn rejects_garbage_signatures() {
        assert!(minisign(b"data", "bm9wZQ==", STUDIO_KEY).is_err());
        assert!(minisign(b"data", "!!!", STUDIO_KEY).is_err());
    }

    #[test]
    fn checks_sha256() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.exe");
        std::fs::write(&path, b"abc").unwrap();
        let abc = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        assert!(installer(&path, Proof::Sha256(abc)).is_ok());
        assert!(installer(&path, Proof::Sha256(&abc.to_uppercase())).is_ok());
        assert!(installer(&path, Proof::Sha256(&"0".repeat(64))).is_err());
    }
}
