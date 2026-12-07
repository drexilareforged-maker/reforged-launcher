// Updates for installed copies (step 6): the server's manifest (GET /api/v1/updates, <data>/files/manifest.json)
// names the newest launcher and the newest game build:
//   { "launcher": { "version": "0.2.0", "file": "SupCom64-0.2.0-setup.exe", "sha256": "...", "bytes": N, "sig": "...", "notes": "..." },
//     "game":     { "version": "ui-17", "file": "sc64-game-ui-17.zip",     "sha256": "...", "bytes": N, "sig": "...", "notes": "..." } }
// Each entry is signed with the update key (ed25519; `sc64-server sign`, the key kept off the server): the signature
// is over the statement "sc64-update\n<kind>\n<version>\n<sha256>\n<bytes>". The launcher holds the public key
// (launcher/online.json "update_key"), so a file is installed only when it is the one the key's owner published: a
// server that was broken into can't hand out another.
use ed25519_dalek::{Signature, Verifier, VerifyingKey};
use serde_json::Value;

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub kind: String,
    pub version: String,
    pub file: String,
    pub sha256: String,
    pub bytes: u64,
    pub sig: String,
    pub notes: String,
}

pub fn statement(kind: &str, version: &str, sha256: &str, bytes: u64) -> String {
    format!("sc64-update\n{}\n{}\n{}\n{}", kind, version, sha256.to_ascii_lowercase(), bytes)
}

/// The manifest's entry for `kind` ("launcher" or "game"), when it is whole and its signature is the key's.
/// Ok(None): the manifest has none. Err: it has one that can't be trusted, and why.
pub fn entry(manifest: &Value, kind: &str, update_key_hex: &str) -> Result<Option<Entry>, String> {
    let Some(e) = manifest.get(kind).filter(|e| e.is_object()) else { return Ok(None) };
    let text = |k: &str| e.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    let entry = Entry { kind: kind.to_string(), version: text("version"), file: text("file"), sha256: text("sha256").to_ascii_lowercase(),
                        bytes: e.get("bytes").and_then(Value::as_u64).unwrap_or(0), sig: text("sig"), notes: text("notes") };
    if entry.version.is_empty() || entry.version.len() > 40 || !entry.version.chars().all(|c| c.is_ascii_alphanumeric() || "._-".contains(c)) {
        return Err("the update's version isn't a plain version".into());
    }
    if entry.file.is_empty() || entry.file.starts_with('.') || !entry.file.chars().all(|c| c.is_ascii_alphanumeric() || "._-".contains(c)) {
        return Err("the update's file name isn't a plain name".into());
    }
    if entry.sha256.len() != 64 || entry.bytes == 0 {
        return Err("the update names no size or SHA-256".into());
    }
    let key: [u8; 32] = crate::api::unhex(update_key_hex).and_then(|k| k.try_into().ok()).ok_or("this launcher has no update key, so it installs no updates")?;
    let key = VerifyingKey::from_bytes(&key).map_err(|_| "this launcher's update key isn't a key")?;
    let sig: [u8; 64] = crate::api::unhex(&entry.sig).and_then(|s| s.try_into().ok()).ok_or("the update isn't signed")?;
    key.verify(statement(kind, &entry.version, &entry.sha256, entry.bytes).as_bytes(), &Signature::from_bytes(&sig))
        .map_err(|_| "the update's signature isn't ours: it is not installed")?;
    Ok(Some(entry))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};
    use serde_json::json;

    #[test]
    fn signed_entries_only() {
        let key = SigningKey::from_bytes(&[7u8; 32]);
        let public = crate::api::hex(&key.verifying_key().to_bytes());
        let sha = "ab".repeat(32);
        let sig = crate::api::hex(&key.sign(statement("game", "ui-17", &sha, 1234).as_bytes()).to_bytes());
        let good = json!({ "game": { "version": "ui-17", "file": "sc64-game-ui-17.zip", "sha256": sha, "bytes": 1234, "sig": sig, "notes": "spectating" } });
        let e = entry(&good, "game", &public).unwrap().unwrap();
        assert_eq!((e.version.as_str(), e.file.as_str(), e.bytes, e.notes.as_str()), ("ui-17", "sc64-game-ui-17.zip", 1234, "spectating"));
        assert_eq!(entry(&good, "launcher", &public).unwrap(), None, "no entry of that kind");
        // anything changed after signing is refused: the version, the size, the digest, the kind
        for (field, value) in [("version", json!("ui-18")), ("bytes", json!(1235)), ("sha256", json!("cd".repeat(32)))] {
            let mut bad = good.clone();
            bad["game"][field] = value;
            assert!(entry(&bad, "game", &public).unwrap_err().contains("signature isn't ours"), "{}", field);
        }
        let moved = json!({ "launcher": good["game"].clone() });
        assert!(entry(&moved, "launcher", &public).is_err(), "a game's signature doesn't sign a launcher");
        let other = crate::api::hex(&SigningKey::from_bytes(&[8u8; 32]).verifying_key().to_bytes());
        assert!(entry(&good, "game", &other).is_err(), "another key");
        assert!(entry(&good, "game", "").unwrap_err().contains("no update key"));
        let mut path = good.clone();
        path["game"]["file"] = json!("../evil.zip");
        assert!(entry(&path, "game", &public).unwrap_err().contains("plain name"));
    }
}
