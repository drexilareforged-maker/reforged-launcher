// Launcher 0.13.0 (requested: the launcher and online features of the list not built yet):
//   a password changed, or set anew with an admin's reset code      online_password, online_password_reset
//   a crashed game's log sent to the developers (the player's own    crash_preview, crash_send
//   names taken out, and shown before it goes)
//   friends: who is online, in which lobby or game                   online_friends, online_friend
use crate::online::{api, keep_account, ok, root_of, signed_call};
use crate::App;
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};

#[tauri::command]
pub async fn online_password(app: tauri::State<'_, App>, old: String, new: String) -> Result<Value, String> {
    let root = root_of(&app)?;
    Ok(ok(signed_call(&root, "POST", "/api/v1/password", Some(&json!({ "old": old, "new": new })))))
}

/// (TODO 293) The account's new name (server 0.9.8: once in 30 days; its /me says "name_from", an older server's doesn't)
#[tauri::command]
pub async fn online_name(app: tauri::State<'_, App>, name: String, password: String) -> Result<Value, String> {
    let root = root_of(&app)?;
    crate::online::off(move || {
        let r = signed_call(&root, "POST", "/api/v1/me/name", Some(&json!({ "name": name.trim(), "password": password })));
        if let Ok(v) = &r {
            crate::online::account_named(&root, &v["user"]);
        }
        ok(r)
    })
    .await
}

/// A new password with a one-time code from an admin; signed in with it
#[tauri::command]
pub async fn online_password_reset(app: tauri::State<'_, App>, name: String, code: String, new: String) -> Result<Value, String> {
    let root = root_of(&app)?;
    Ok(ok((|| {
        let v = api(&root)?.call("POST", "/api/v1/password/reset", None, Some(&json!({ "name": name.trim(), "code": code.trim(), "new": new }))).map_err(crate::online::online_err)?;
        keep_account(&root, &v)?;
        Ok(json!({ "user": v["user"]["name"] }))
    })()))
}

// --- crash reports ---

/// A log's text with the player's own names taken out: their Windows user name (in every path of their profile), their
/// PC's name, and their profile folder written out
pub(crate) fn scrubbed(text: &str) -> String {
    let mut t = text.to_string();
    if let Ok(profile) = std::env::var("USERPROFILE") {
        if profile.len() > 3 {
            t = t.replace(&profile, "%USERPROFILE%").replace(&profile.replace('\\', "/"), "%USERPROFILE%");
        }
    }
    for (var, put) in [("USERNAME", "<user>"), ("COMPUTERNAME", "<pc>")] {
        if let Ok(v) = std::env::var(var) {
            if v.len() >= 3 {
                // (whole words only, any case: a short name inside another word stays)
                let lower = t.to_lowercase();
                let needle = v.to_lowercase();
                let mut out = String::with_capacity(t.len());
                let mut i = 0;
                while let Some(k) = lower[i..].find(&needle) {
                    let at = i + k;
                    let before = lower[..at].chars().last().map_or(true, |c| !c.is_alphanumeric());
                    let after = lower[at + needle.len()..].chars().next().map_or(true, |c| !c.is_alphanumeric());
                    out.push_str(&t[i..at]);
                    out.push_str(if before && after { put } else { &t[at..at + needle.len()] });
                    i = at + needle.len();
                }
                out.push_str(&t[i..]);
                t = out;
            }
        }
    }
    t
}

// A crashed game's log: one of the launcher's own logs (its logs folder), the last 400 KB of it
fn crash_log(root: &Path, file: &str) -> Result<String, String> {
    let p = PathBuf::from(file);
    let ok_name = p.extension().map_or(false, |e| e.eq_ignore_ascii_case("log")) && p.is_file();
    let logs_known = crate::logs_of(root).iter().any(|l| Path::new(l) == p);
    if !ok_name || !logs_known {
        return Err("That isn't one of the game's logs.".into());
    }
    let bytes = fs::read(&p).map_err(|e| format!("{}: {}", p.display(), e))?;
    let from = bytes.len().saturating_sub(400 * 1024);
    Ok(scrubbed(&String::from_utf8_lossy(&bytes[from..])))
}

/// What a crash report would send: the log as it would go (names taken out), its size, its last lines
#[tauri::command]
pub async fn crash_preview(app: tauri::State<'_, App>, file: String) -> Result<Value, String> {
    let root = root_of(&app)?;
    Ok(ok((|| {
        let text = crash_log(&root, &file)?;
        let tail: Vec<&str> = text.lines().rev().take(12).collect::<Vec<_>>().into_iter().rev().collect();
        Ok(json!({ "bytes": text.len(), "tail": tail.join("\n") }))
    })()))
}

#[tauri::command]
pub async fn crash_send(app: tauri::State<'_, App>, file: String, note: String) -> Result<Value, String> {
    let root = root_of(&app)?;
    Ok(ok((|| {
        let text = crash_log(&root, &file)?;
        let build = crate::online::game_version_pub(&root);
        signed_call(&root, "POST", "/api/v1/crash", Some(&json!({ "text": text, "build": build, "launcher": env!("CARGO_PKG_VERSION"), "note": note.trim() })))
    })()))
}

// --- friends ---

#[tauri::command]
pub async fn online_friends(app: tauri::State<'_, App>) -> Result<Value, String> {
    let root = root_of(&app)?;
    crate::online::off(move || ok(signed_call(&root, "GET", "/api/v1/friends", None))).await
}

#[tauri::command]
pub async fn online_friend(app: tauri::State<'_, App>, name: String, add: bool) -> Result<Value, String> {
    let root = root_of(&app)?;
    Ok(ok(signed_call(&root, "POST", "/api/v1/friends", Some(&json!({ "name": name.trim(), "add": add })))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_taken_out() {
        std::env::set_var("USERNAME", "jdoe");
        std::env::set_var("COMPUTERNAME", "DESK-7");
        let t = scrubbed("C:\\Users\\jdoe\\AppData x jdoe2 JDOE on desk-7 jdoes");
        assert!(!t.contains("\\jdoe\\") && t.contains("<user>") && t.contains("<pc>"), "{}", t);
        assert!(t.contains("jdoe2") && t.contains("jdoes"), "a longer word stays: {}", t);
    }
}
