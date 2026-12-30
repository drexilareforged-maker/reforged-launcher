// Launcher 0.18.0 (2026-12-09 night; requested: our Total Mayhem edition as a one-click download in the launcher, "go
// ahead and drop it"): the mod vault's commands, for the Vault part of the Mods window and the lobby's "Get it from the
// vault". The list is the update manifest's "mods" (each entry signed with the update key, as the game builds are); the
// fetch, the checks and the unpacking are sc64_online::vault's (launcher/online/src/vault.rs), the same code the
// command-line tool tests. One download at a time, in a thread of its own; the page polls its state.
//   vault_mods        the vault's mods, each with where it stands on this PC: not here, here, an older version here;
//                     the room on the drives
//   vault_mod_get     one fetched (or taken from this copy's cache), its SHA-256 checked, unpacked into our own
//                     mods folder (modcopies.rs, TODO 245: never the player's); after a check that both drives have the room
//   vault_mod_state   the download's state: { folder, name, phase, done, total, error }
//   vault_mod_cancel  stopped; what was fetched is kept and taken up again by the next Install
//   vault_mod_remove  a vault mod taken out of the mods folder and deleted (it can be fetched again)
// (launcher 0.18.4) Each install that passed its checks is recorded in launcher/state/vault-mods.json (its folder's uid,
// version and content hash), so the mods list can name the content of a vault mod as it was unpacked, and a lobby can
// compare it with the host's; a removed one is taken out of the record.
use crate::online::{manifest, ok, root_of};
use crate::App;
use sc64_online::vault::{self, Mod};
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

/// Room kept free on a drive besides what an install takes
const SPARE: u64 = 256 << 20;

#[derive(Default)]
struct Job {
    folder: String,
    name: String,
    phase: String, // "download", "check", "unpack", "done", "error", "cancelled"
    done: u64,
    total: u64,
    error: String,
    aside: String, // (another mod that made room for it, for the player: modcopies.rs put)
    stop: Option<Arc<AtomicBool>>,
}

static JOB: Mutex<Option<Job>> = Mutex::new(None);

fn running() -> bool {
    JOB.lock().unwrap().as_ref().map_or(false, |j| matches!(j.phase.as_str(), "download" | "check" | "unpack"))
}

fn set(folder: &str, f: impl FnOnce(&mut Job)) {
    if let Some(j) = JOB.lock().unwrap().as_mut().filter(|j| j.folder == folder) {
        f(j);
    }
}

fn cache_dir(root: &Path) -> PathBuf {
    root.join("launcher").join("cache").join("vault-mods")
}

/// Beside the mods folder, so that the unpacked copy goes in place in one rename
fn staging_dir(mods: &Path) -> PathBuf {
    mods.parent().unwrap_or(mods).join("mods-vault-partial")
}

/// The vault's mods, checked against this copy's update key
fn vault_list(root: &Path) -> Result<Vec<Mod>, String> {
    let (m, c) = manifest(root)?;
    Ok(vault::list(&m, &c.update_key)?.0)
}

/// A mod folder's uid and version (as the vault writes it), read from its mod_info.lua
pub(crate) fn installed(mods: &Path, folder: &str) -> Option<(String, String)> {
    let text = fs::read_to_string(mods.join(folder).join("mod_info.lua")).ok()?;
    let f = crate::mod_info_fields(&text);
    let uid = f.get("uid").and_then(Value::as_str).unwrap_or("").to_string();
    Some((uid, version_text(f.get("version"))))
}


/// (TODO 245) The record's key of a mod in our own mods folder; one without the prefix is in the player's (before 0.23.19)
pub(crate) fn own_key(folder: &str) -> String {
    format!("reforged:{}", folder)
}

/// Where a key of the record points: the mods folder, and the folder in it
pub(crate) fn place_of(mods: &Path, key: &str) -> (PathBuf, String) {
    match key.strip_prefix("reforged:") {
        Some(f) => (crate::modcopies::own_dir(mods), f.to_string()),
        None => (mods.to_path_buf(), key.to_string()),
    }
}

/// The vault's copy of a mod on this PC: its key in the record and its version. One in our folder first; one in the player's
/// only while it is the copy the vault put there. A mod the player put there is not the vault's, whatever its uid
pub(crate) fn vault_copy(root: &Path, mods: &Path, folder: &str, uid: &str) -> Option<(String, String)> {
    let rec = read_record(root);
    let shared = crate::folders::shared_on(root, "mods"); // (TODO 268)
    [own_key(folder), folder.to_string()].into_iter().filter(|key| shared || key != folder).find_map(|key| {
        let (at, f) = place_of(mods, &key);
        let (u, v) = installed(&at, &f)?;
        let e = rec.get(&key);
        let ours = key != folder;
        (u == uid && (ours || e.map_or(false, |e| e["uid"] == json!(uid) && e["version"] == json!(v)))).then(|| (key, v))
    })
}

/// launcher/state/vault-mods.json: { folder: { uid, version, content } }, one per vault mod this copy unpacked
fn record_file(root: &Path) -> PathBuf {
    root.join("launcher").join("state").join("vault-mods.json")
}

fn read_record(root: &Path) -> serde_json::Map<String, Value> {
    fs::read_to_string(record_file(root)).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()).and_then(|v| v.as_object().cloned()).unwrap_or_default()
}

/// A mod's version as text, as the vault and the record write it ("2", "2.1"; a number from mod_info.lua too)
pub(crate) fn version_text(v: Option<&Value>) -> String {
    match v {
        Some(Value::String(s)) => s.trim().to_string(),
        Some(Value::Number(n)) => n.to_string().trim_end_matches(".0").to_string(),
        _ => String::new(),
    }
}

/// The record changed: `entry` Some puts that folder's in (or in place of the old), None takes it out
fn write_record(root: &Path, folder: &str, entry: Option<Value>) {
    let mut r = read_record(root);
    match entry {
        Some(e) => { r.insert(folder.to_string(), e); }
        None => { if r.remove(folder).is_none() { return; } }
    }
    let f = record_file(root);
    if let Some(d) = f.parent() {
        let _ = fs::create_dir_all(d);
    }
    let _ = fs::write(&f, serde_json::to_string_pretty(&Value::Object(r)).unwrap_or_default());
}

/// (vault5) Every folder the record holds: { folder: { uid, version, content } }
pub(crate) fn record_entries(root: &Path) -> serde_json::Map<String, Value> {
    read_record(root)
}

/// (vault5) A folder taken out of the record (its mod was replaced by another folder's copy)
pub(crate) fn forget_install(root: &Path, folder: &str) {
    write_record(root, folder, None);
}

/// (vault5) The signed mod vault's mods that have a newer version than the installed copy, as the update notice lists them
pub(crate) fn manifest_updates(root: &Path) -> Vec<Value> {
    let (Ok(list), Ok(mods)) = (vault_list(root), crate::player_mods_folder(root)) else { return Vec::new() };
    let rec = read_record(root);
    list.iter()
        .filter_map(|m| match vault_copy(root, &mods, &m.folder, &m.uid) {
            // (TODO 268: one the player put in our folder by hand is not told of as an update)
            Some((key, v)) if v != m.version && rec.contains_key(&key) => Some(json!({ "kind": "vaultmod", "id": 0, "name": m.name, "folder": m.folder, "installed": key,
                                                                          "from": format!("v{}", v), "to": format!("v{}", m.version), "bytes": m.bytes })),
            _ => None,
        })
        .collect()
}

/// (vault3) A mod fetched from the community vault recorded as a vault mod's install is: { uid, version, content }
pub(crate) fn record_install(root: &Path, folder: &str, entry: Value) {
    write_record(root, folder, Some(entry));
}

/// The content hash a vault mod in `folder` was unpacked with, if the record has that folder with this uid and
/// version (another copy put there by hand since: its version or uid differs, and nothing is claimed)
pub(crate) fn recorded_content(root: &Path, folder: &str, uid: &str, version: &str) -> Option<String> {
    let r = read_record(root);
    let e = r.get(folder)?;
    let s = |k: &str| e.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    (s("uid") == uid && s("version") == version && s("content").len() == 64).then(|| s("content"))
}

fn mb(n: u64) -> String {
    format!("{:.0} MB", (n as f64 / 1048576.0).max(1.0))
}

/// What an install needs on each drive: the zip still to fetch (the cache's), and the mod unpacked (the mods
/// folder's, while an older copy is still there). `free`: a drive's free bytes (vault::free_bytes; the tests' own).
/// Err: a sentence for the player.
fn room_check(cache: &Path, zip: &Path, mods: &Path, m: &Mod, free: &dyn Fn(&Path) -> Option<u64>) -> Result<(), String> {
    let have_zip = vault::sha256_file(zip).as_deref() == Some(m.sha256.as_str());
    let part = fs::metadata(zip.with_extension("part")).map(|x| x.len()).unwrap_or(0).min(m.bytes);
    let need_cache = if have_zip { 0 } else { m.bytes - part };
    let need_mods = m.unpacked;
    let short = |need: u64, at: &Path| -> Option<String> {
        let f = free(at)?;
        (f < need + SPARE).then(|| format!("{} needs {} free on the drive of {} (and {} to spare); it has {}.", m.name, mb(need), at.display(), mb(SPARE), mb(f)))
    };
    let why = if vault::same_drive(cache, mods) {
        short(need_cache + need_mods, mods)
    } else {
        short(need_cache, cache).or_else(|| short(need_mods, mods))
    };
    match why {
        Some(w) => Err(format!("Not enough room: {} Free some space and press Install again.", w)),
        None => Ok(()),
    }
}

#[tauri::command]
pub async fn vault_mods(app: tauri::State<'_, App>) -> Result<Value, String> {
    let root = root_of(&app)?;
    // (launcher 0.18.3: the list out of reach still says where the mods folder is)
    let folder = crate::player_mods_folder(&root).map(|m| m.display().to_string()).unwrap_or_default();
    let mut answer = ok((|| {
        let list = vault_list(&root)?;
        let mods = crate::player_mods_folder(&root)?;
        let cache = cache_dir(&root);
        let out: Vec<Value> = list
            .iter()
            .map(|m| {
                let copy = vault_copy(&root, &mods, &m.folder, &m.uid);
                let state = match &copy {
                    None => "absent",
                    Some((_, v)) if *v != m.version => "update",
                    Some(_) => "installed",
                };
                let mut v = m.to_json();
                v["ours"] = json!(copy.map_or(false, |c| c.0 != m.folder)); // (TODO 268: Remove is offered for ours only)
                v["state"] = json!(state);
                v["cached"] = json!(fs::metadata(cache.join(&m.file).with_extension("part")).map(|x| x.len()).unwrap_or(0));
                v
            })
            .collect();
        Ok(json!({ "mods": out, "folder": mods.display().to_string(), "free": vault::free_bytes(&mods) }))
    })());
    if answer["folder"].is_null() && !folder.is_empty() {
        answer["folder"] = json!(folder);
    }
    Ok(answer)
}

#[tauri::command]
pub async fn vault_mod_get(app: tauri::State<'_, App>, folder: String) -> Result<Value, String> {
    let root = root_of(&app)?;
    Ok(ok((|| {
        if running() {
            return Err("A mod is downloading already: wait for it, or cancel it.".into());
        }
        let m = vault_list(&root)?.into_iter().find(|m| m.folder == folder).ok_or("The vault has no such mod now.")?;
        if !vault::plain_folder(&m.file) {
            return Err("The vault names a file the launcher doesn't take.".into());
        }
        let mods = crate::player_mods_folder(&root)?;
        // (TODO 245) into our own folder: whatever the player has of that name or uid stays as it is
        let cache = cache_dir(&root);
        fs::create_dir_all(&cache).map_err(|e| format!("{}: {}", cache.display(), e))?;
        let zip = cache.join(&m.file);
        room_check(&cache, &zip, &mods, &m, &vault::free_bytes)?;
        let stop = Arc::new(AtomicBool::new(false));
        *JOB.lock().unwrap() = Some(Job { folder: m.folder.clone(), name: m.name.clone(), phase: "download".into(), total: m.bytes, stop: Some(stop.clone()), ..Default::default() });
        let f = m.folder.clone();
        let root2 = root.clone();
        std::thread::Builder::new()
            .name("sc64-vault-mod".into())
            .spawn(move || {
                let r = (|| -> Result<(), String> {
                    if vault::sha256_file(&zip).as_deref() != Some(m.sha256.as_str()) {
                        vault::fetch(&m.url, m.bytes, &zip, &mut |done, total| set(&f, |j| { j.done = done; j.total = total; }), &stop)?;
                    }
                    set(&f, |j| { j.phase = "check".into(); j.done = 0; j.total = m.bytes; });
                    if vault::sha256_file(&zip).as_deref() != Some(m.sha256.as_str()) {
                        let _ = fs::remove_file(&zip);
                        return Err("The download doesn't match what the vault published: it was deleted, and nothing was installed.".into());
                    }
                    set(&f, |j| { j.phase = "unpack".into(); j.done = 0; j.total = m.unpacked; });
                    // (0.18.4: unpacked and its content hash checked: recorded, for the lobbies' check)
                    let aside = crate::modcopies::unpack(&root2, &zip, &m, &mut |done, total| set(&f, |j| { j.done = done; j.total = total; }), &stop)?;
                    set(&f, |j| j.aside = aside);
                    // (the zip isn't kept: the mod is unpacked, and the zip is fetched again only for another version)
                    let _ = fs::remove_file(&zip);
                    Ok(())
                })();
                set(&f, |j| match r {
                    Ok(()) => { j.phase = "done".into(); j.done = j.total; }
                    Err(e) if e == "cancelled" => j.phase = "cancelled".into(),
                    Err(e) => { j.phase = "error".into(); j.error = e; }
                });
            })
            .map_err(|e| e.to_string())?;
        Ok(json!({ "folder": folder }))
    })()))
}

#[tauri::command]
pub fn vault_mod_state() -> Value {
    match JOB.lock().unwrap().as_ref() {
        Some(j) => json!({ "ok": true, "folder": j.folder, "name": j.name, "phase": j.phase, "done": j.done, "total": j.total, "error": j.error, "aside": j.aside,
                           "running": matches!(j.phase.as_str(), "download" | "check" | "unpack") }),
        None => json!({ "ok": true, "folder": null, "running": false }),
    }
}

#[tauri::command]
pub fn vault_mod_cancel() -> Value {
    if let Some(s) = JOB.lock().unwrap().as_ref().and_then(|j| j.stop.clone()) {
        s.store(true, Ordering::Relaxed);
    }
    json!({ "ok": true })
}

/// A vault mod out of our mods folder (TODO 268: one whose files are not the vault's, put there or changed by hand, is kept in mods-removed), and off in the launcher's list; the cached download deleted too.
#[tauri::command]
pub async fn vault_mod_remove(app: tauri::State<'_, App>, folder: String, uid: String) -> Result<Value, String> {
    let root = root_of(&app)?;
    Ok(ok((|| {
        if running() && JOB.lock().unwrap().as_ref().map_or(false, |j| j.folder == folder) {
            return Err("It is downloading: cancel it first.".into());
        }
        if !vault::plain_folder(&folder) {
            return Err("That isn't a mod folder's name.".into());
        }
        let mods = crate::player_mods_folder(&root)?;
        let (key, _) = vault_copy(&root, &mods, &folder, &uid).filter(|_| !uid.is_empty()).ok_or("That mod isn't one the vault put here.")?;
        take_out(&root, &mods, &key)?;
        // (the player's own copy of it is still here: it stays on or off as it was)
        if crate::player_mods(&crate::Base::light(&root)).iter().any(|m| m["uid"] == json!(uid)) {
            return Ok(json!({ "folder": folder }));
        }
        let mut s = crate::read_settings(&root);
        if let Some(list) = s.get_mut("mods").and_then(Value::as_array_mut) {
            list.retain(|u| u.as_str() != Some(uid.as_str()));
            let _ = fs::write(crate::settings_file(&root), serde_json::to_string_pretty(&Value::Object(s)).unwrap_or_default());
        }
        // (a download of it kept in the cache, whole or part: gone too)
        for e in fs::read_dir(cache_dir(&root)).into_iter().flatten().flatten() {
            let n = e.file_name().to_string_lossy().to_string();
            // (<folder>-<version>.zip or .part only: not another mod's whose folder begins the same)
            let version = n.strip_prefix(&format!("{}-", folder)).and_then(|r| r.strip_suffix(".zip").or_else(|| r.strip_suffix(".part")));
            if version.map_or(false, |v| !v.is_empty() && v.chars().all(|c| c.is_ascii_alphanumeric() || c == '.')) {
                let _ = fs::remove_file(e.path());
            }
        }
        Ok(json!({ "folder": folder }))
    })()))
}

/// The mod of this key of the record out of our folder: deleted while its files are the vault's, else kept in mods-removed. (TODO 273)
/// One in the shared folder: deleted if an earlier launcher put it there and it is as it came, else left alone
pub(crate) fn take_out(root: &Path, mods: &Path, key: &str) -> Result<(), String> {
    let (at, folder) = place_of(mods, key);
    let _one = crate::modcopies::placing();
    if at == mods {
        crate::folders::may_remove(root, "mods", mods, &folder)?;
        vault::remove(&at, &folder, &staging_dir(mods))?;
    } else if read_record(root).get(key).map_or(false, |e| crate::folders::as_recorded(root, &at.join(&folder), e)) {
        vault::remove(&at, &folder, &staging_dir(mods))?;
    } else {
        crate::folders::keep_aside(&at.join(&folder), &mods.with_file_name("mods-removed"))?;
    }
    write_record(root, key, None);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(bytes: u64, unpacked: u64) -> Mod {
        Mod { folder: "m".into(), uid: "u".into(), version: "1".into(), name: "M".into(), authors: String::new(), description: String::new(),
              licence: String::new(), source: String::new(), page: String::new(), url: "https://github.com/x/m-1.zip".into(), file: "m-1.zip".into(),
              sha256: "00".repeat(32), bytes, content: "00".repeat(32), unpacked, files: 1, sig: String::new() }
    }

    // the room an install needs: the zip still to fetch and the mod unpacked, with 256 MB to spare, on one drive or two
    #[test]
    fn room_on_the_drives() {
        let d = std::env::temp_dir().join(format!("sc64-vaultmods-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        let (cache, mods) = (d.join("cache"), d.join("mods"));
        let zip = cache.join("m-1.zip");
        let m = entry(100 << 20, 300 << 20);
        let gb = |n: u64| move |_: &Path| Some(n << 30);
        assert!(room_check(&cache, &zip, &mods, &m, &gb(1)).is_ok());
        // (one drive: 100 + 300 + 256 MB = 656 MB; 600 MB is short)
        let mb600 = |_: &Path| Some(600u64 << 20);
        let why = room_check(&cache, &zip, &mods, &m, &mb600).unwrap_err();
        assert!(why.starts_with("Not enough room: M needs 400 MB free") && why.contains("it has 600 MB"), "{}", why);
        // (half the zip kept from a broken download: 50 MB less to fetch: 606 MB; 610 MB is enough)
        fs::create_dir_all(&cache).unwrap();
        fs::write(zip.with_extension("part"), vec![0u8; 50 << 20]).unwrap();
        assert!(room_check(&cache, &zip, &mods, &m, &|_: &Path| Some(610u64 << 20)).is_ok());
        assert!(room_check(&cache, &zip, &mods, &m, &|_: &Path| Some(600u64 << 20)).is_err());
        // (the system can't say: no check)
        assert!(room_check(&cache, &zip, &mods, &m, &|_: &Path| None).is_ok());
        let _ = fs::remove_dir_all(&d);
    }

    // (0.18.4) the record of what was unpacked: a folder's content claimed only while its uid and version are the record's
    #[test]
    fn record_of_installs() {
        let d = std::env::temp_dir().join(format!("sc64-vaultmods-test3-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        let c = "ab".repeat(32);
        assert_eq!(recorded_content(&d, "m", "u", "2"), None, "no record yet");
        write_record(&d, "m", Some(json!({ "uid": "u", "version": "2", "content": c })));
        write_record(&d, "n", Some(json!({ "uid": "v", "version": "1", "content": "cd".repeat(32) })));
        assert_eq!(recorded_content(&d, "m", "u", "2"), Some(c.clone()));
        assert_eq!(recorded_content(&d, "m", "u", "1"), None, "another version there now");
        assert_eq!(recorded_content(&d, "m", "x", "2"), None, "another mod there now");
        write_record(&d, "m", None);
        assert_eq!(recorded_content(&d, "m", "u", "2"), None, "removed");
        assert!(recorded_content(&d, "n", "v", "1").is_some(), "the other kept");
        assert_eq!(version_text(Some(&json!(2))), "2");
        assert_eq!(version_text(Some(&json!(2.0))), "2");
        assert_eq!(version_text(Some(&json!(" 2.1 "))), "2.1");
        assert_eq!(version_text(None), "");
        let _ = fs::remove_dir_all(&d);
    }

    // a mod folder's uid and version as the vault compares them (a number or a string in mod_info.lua)
    #[test]
    fn installed_version() {
        let d = std::env::temp_dir().join(format!("sc64-vaultmods-test2-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        for (folder, text, want) in [("a", "uid = 'x-1'\nversion = 1\n", ("x-1", "1")), ("b", "uid = \"y\"\nversion = '2.1'\n", ("y", "2.1")), ("c", "uid = 'z'\n", ("z", ""))] {
            fs::create_dir_all(d.join(folder)).unwrap();
            fs::write(d.join(folder).join("mod_info.lua"), text).unwrap();
            assert_eq!(installed(&d, folder), Some((want.0.to_string(), want.1.to_string())), "{}", folder);
        }
        assert_eq!(installed(&d, "none"), None);
        let _ = fs::remove_dir_all(&d);
    }
}