// Update notices for what the player got from the vault (launcher 0.22.3, vault5, 2026-12-20): a map or mod got from the vault
// that has a newer version is noticed, so the player gets the new version.
//
// What the launcher knows of its installs:
//   maps   launcher/state/vault-maps.json { folder: { id, sha256, content, ver } } written by vault_map_get (and by the
//          adoption below); mods launcher/state/vault-mods.json { folder: { uid, version, content } }, written by the mod
//          vault's installs and by cv_mod_get since 0.22.0.
//   A folder that is in no record was put there by hand, or came from the vault before 0.22.3. For a map of the latter kind
//   (its folder is the folder of an approved vault map and its files are byte for byte that map's: the content hash the
//   server holds) the record is made once ("adopted"); any other folder, including one of the same name with other files, is
//   the player's own and is never touched. What was looked at and was not the vault's is kept in vault-maps-hand.json (by
//   the vault item's SHA-256), so a big folder is not read again at every check.
// What the server's index gives (GET /api/v1/maps, /api/v1/mods; nothing new is needed of the server): per item its id, folder,
//   sha256, content hash, size, status and, for a mod, uid and version. A map's version is in its folder's name ("name.v0012"):
//   a newer one is the item of the same name (the folder without its .vNNNN) with a higher number, or, in the same folder, a
//   later item with other files.
// vault_updates      what has a newer version: [{ kind: map|mod|vaultmod, id, name, folder, installed, from, to, bytes }]
// vault_update_apply one of them put in place: fetched, its SHA-256 and content hash checked, unpacked beside the folder, the
//                    old one moved out and the new one in (the old put back if the new can't go in), then the record and the
//                    map list made again; nothing is left half done
// vault_map_remove   a vault map (one in the record) taken out of the maps folder
use crate::online::{api, ok, root_of, signed_call, token};
use crate::{player_maps, str_of, App};
use sc64_online::vault;
use serde_json::{json, Map, Value};
use std::fs;
use std::path::{Path, PathBuf};

/// Room kept free on the drive besides what an install takes
const SPARE: u64 = 256 << 20;

fn state_file(root: &Path, name: &str) -> PathBuf {
    root.join("launcher").join("state").join(name)
}

fn read_map(root: &Path, name: &str) -> Map<String, Value> {
    fs::read_to_string(state_file(root, name)).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()).and_then(|v| v.as_object().cloned()).unwrap_or_default()
}

fn write_map(root: &Path, name: &str, m: &Map<String, Value>) {
    let f = state_file(root, name);
    if let Some(d) = f.parent() {
        let _ = fs::create_dir_all(d);
    }
    let _ = fs::write(&f, serde_json::to_string_pretty(&Value::Object(m.clone())).unwrap_or_default());
}

/// The number of a map folder's ".vNNNN" ending, 0 for a folder without one
pub(crate) fn folder_version(folder: &str) -> u64 {
    let lower = folder.to_ascii_lowercase();
    match lower.rfind(".v") {
        Some(i) if i > 0 && lower[i + 2..].len() <= 6 && !lower[i + 2..].is_empty() && lower[i + 2..].bytes().all(|b| b.is_ascii_digit()) => lower[i + 2..].parse().unwrap_or(0),
        _ => 0,
    }
}

/// A folder's name without its version: the map's name, in lower case
fn base_of(folder: &str) -> String {
    crate::catalog::unversioned(&folder.to_ascii_lowercase()).to_string()
}

/// "1.2.10" against "1.3": the numbers part by part (a part that isn't a number counts as 0)
pub(crate) fn version_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    let parts = |s: &str| -> Vec<u64> { s.trim().trim_start_matches(['v', 'V']).split('.').map(|p| p.trim().parse::<u64>().unwrap_or(0)).collect() };
    let (mut x, mut y) = (parts(a), parts(b));
    let n = x.len().max(y.len());
    x.resize(n, 0);
    y.resize(n, 0);
    x.cmp(&y)
}

/// (vault_map_get) A map fetched from the vault, recorded as the vault's
pub(crate) fn record_map_install(root: &Path, folder: &str, item: &Value) {
    let mut r = read_map(root, "vault-maps.json");
    r.insert(
        folder.to_string(),
        json!({ "id": item["id"], "sha256": str_of(item, "sha256"), "content": str_of(item, "content"), "ver": folder_version(folder) }),
    );
    write_map(root, "vault-maps.json", &r);
}

fn approved(list: &Value, key: &str) -> Vec<Value> {
    list[key].as_array().map(|l| l.iter().filter(|m| str_of(m, "status") == "approved").cloned().collect()).unwrap_or_default()
}

/// The folders of the maps folder, as they are written on the disk
fn folders_in(dir: &Path) -> Vec<String> {
    fs::read_dir(dir).into_iter().flatten().flatten().filter(|e| e.path().is_dir()).map(|e| e.file_name().to_string_lossy().into_owned()).collect()
}

/// The map items newer than the vault maps installed here (see the top of the file)
fn map_updates(root: &Path, list: &Value) -> Result<Vec<Value>, String> {
    let maps = player_maps().ok_or("Your Documents folder wasn't found.")?;
    let items = approved(list, "maps");
    let here = folders_in(&maps);
    let mut rec = read_map(root, "vault-maps.json");
    let mut hand = read_map(root, "vault-maps-hand.json");
    let (mut changed_rec, mut changed_hand) = (false, false);
    // (a record for a folder that is gone: dropped)
    let gone: Vec<String> = rec.keys().filter(|k| !here.iter().any(|h| h == *k)).cloned().collect();
    for k in gone {
        rec.remove(&k);
        changed_rec = true;
    }
    // (adoption: a folder of a vault map's name with the vault map's own files, put there before this launcher kept a record)
    for it in &items {
        let Some(on_disk) = here.iter().find(|h| h.eq_ignore_ascii_case(str_of(it, "folder"))).cloned() else { continue };
        if rec.contains_key(&on_disk) || hand.get(&on_disk).and_then(Value::as_str) == Some(str_of(it, "sha256")) {
            continue;
        }
        let want = str_of(it, "content");
        let same = want.len() == 64 && vault::content_of_folder(&maps, &on_disk).map(|(c, _, _)| c.eq_ignore_ascii_case(want)).unwrap_or(false);
        if same {
            rec.insert(on_disk.clone(), json!({ "id": it["id"], "sha256": str_of(it, "sha256"), "content": want, "ver": folder_version(&on_disk), "adopted": true }));
            changed_rec = true;
        } else {
            hand.insert(on_disk.clone(), json!(str_of(it, "sha256")));
            changed_hand = true;
        }
    }
    if changed_rec {
        write_map(root, "vault-maps.json", &rec);
    }
    if changed_hand {
        write_map(root, "vault-maps-hand.json", &hand);
    }
    let mut out = Vec::new();
    for (folder, e) in &rec {
        let (rid, rver) = (e["id"].as_i64().unwrap_or(0), e["ver"].as_u64().unwrap_or(0));
        let base = base_of(folder);
        let best = items.iter().filter(|it| base_of(str_of(it, "folder")) == base).max_by_key(|it| (folder_version(str_of(it, "folder")), it["id"].as_i64().unwrap_or(0)));
        let Some(best) = best else { continue };
        let (bid, bver) = (best["id"].as_i64().unwrap_or(0), folder_version(str_of(best, "folder")));
        if bid == rid || (bver, bid) <= (rver, rid) {
            continue;
        }
        let label = |v: u64, id: i64| if v > 0 { format!("v{}", v) } else { format!("#{}", id) };
        out.push(json!({ "kind": "map", "id": bid, "name": str_of(best, "name"), "folder": str_of(best, "folder"), "installed": folder,
                         "from": label(rver, rid), "to": label(bver, bid), "bytes": best["bytes"] }));
    }
    Ok(out)
}

/// The community mods newer than those installed (the mods record: the same uid, a higher version, and the folder still the
/// copy the vault put there: its uid and version as the record has them)
fn mod_updates(root: &Path, list: &Value) -> Result<Vec<Value>, String> {
    let mods = crate::player_mods_folder(root)?;
    let items = approved(list, "mods");
    let rec = crate::vaultmods::record_entries(root);
    let mut out = Vec::new();
    for (folder, e) in &rec {
        let (uid, ver) = (e["uid"].as_str().unwrap_or("").to_string(), e["version"].as_str().unwrap_or("").to_string());
        if uid.is_empty() {
            continue;
        }
        // (still that mod, in that version: a copy put there by hand since is not the vault's)
        match crate::vaultmods::installed(&mods, folder) {
            Some((u, v)) if u == uid && v == ver => {}
            _ => continue,
        }
        let version_of = |m: &Value| if str_of(m, "version_text").is_empty() { m["version"].to_string() } else { str_of(m, "version_text").to_string() };
        let best = items.iter().filter(|m| str_of(m, "uid") == uid).max_by(|a, b| version_cmp(&version_of(a), &version_of(b)).then(a["id"].as_i64().cmp(&b["id"].as_i64())));
        let Some(best) = best else { continue };
        if version_cmp(&version_of(best), &ver) != std::cmp::Ordering::Greater {
            continue;
        }
        out.push(json!({ "kind": "mod", "id": best["id"], "name": str_of(best, "name"), "folder": str_of(best, "folder"), "installed": folder,
                         "from": format!("v{}", ver), "to": format!("v{}", version_of(best)), "bytes": best["bytes"] }));
    }
    Ok(out)
}

/// The pictures of the vault maps recorded here that are not kept yet (or are a day old), fetched; how many files are new or changed
fn map_pictures(root: &Path) -> usize {
    let rec = read_map(root, "vault-maps.json");
    let mut n = 0;
    for e in rec.values() {
        let Some(id) = e["id"].as_i64() else { continue };
        let file = root.join("launcher").join("cache").join("vault").join(format!("{}-pic.png", id));
        let before = file.metadata().and_then(|m| m.modified()).ok();
        let after = crate::extras::fetch_picture(root, id).and_then(|f| f.metadata().and_then(|m| m.modified()).ok());
        if after.is_some() && after != before {
            n += 1;
        }
    }
    n
}

#[tauri::command]
pub async fn vault_updates(app: tauri::State<'_, App>) -> Result<Value, String> {
    let root = root_of(&app)?;
    crate::online::off(move || {
        ok((|| {
            let maps = signed_call(&root, "GET", "/api/v1/maps?q=", None)?;
            let mods = signed_call(&root, "GET", "/api/v1/mods?q=", None).unwrap_or(Value::Null);
            let mut items = map_updates(&root, &maps)?;
            if !mods.is_null() {
                items.extend(mod_updates(&root, &mods)?);
            }
            // (the signed mod vault's, which has had its Update button since 0.18.0)
            items.extend(crate::vaultmods::manifest_updates(&root));
            // (the whole-map pictures of the vault maps kept here, which the maps catalog uses in the picker: how many came now)
            let pictures = map_pictures(&root);
            if pictures > 0 {
                let _ = crate::make_catalog(&root);
            }
            Ok(json!({ "items": items, "count": items.len(), "pictures": pictures }))
        })())
    })
    .await
}

/// A map folder's name as the map vault takes it: letters, digits, "._- ", not starting with a dot, at most 60
fn map_folder_ok(s: &str) -> bool {
    !s.is_empty() && s.len() <= 60 && !s.starts_with('.') && !s.contains("..") && s.chars().all(|c| c.is_ascii_alphanumeric() || "._- ".contains(c))
}

/// A folder of `dir` moved out through `staging` and deleted
fn take_out(dir: &Path, folder: &str, staging: &Path) -> Result<(), String> {
    let target = dir.join(folder);
    if !map_folder_ok(folder) || !target.is_dir() {
        return Err("That map isn't in your maps folder.".into());
    }
    fs::create_dir_all(staging).map_err(|e| format!("{}: {}", staging.display(), e))?;
    let gone = staging.join(format!("{}.removed", folder));
    let _ = fs::remove_dir_all(&gone);
    sc64_online::place::rename(&target, &gone).map_err(|e| format!("It couldn't be moved (is the game running?): {}", e))?;
    fs::remove_dir_all(&gone).map_err(|e| format!("{}: {}", gone.display(), e))?;
    let _ = fs::remove_dir(staging);
    Ok(())
}

fn free_for(dir: &Path, need: u64) -> Result<(), String> {
    match vault::free_bytes(dir) {
        Some(f) if f < need + SPARE => Err(format!("Not enough room on the drive of {}: {} MB are needed and {} MB free (and 256 MB are kept to spare).", dir.display(), need >> 20, f >> 20)),
        _ => Ok(()),
    }
}

/// A map's zip unpacked beside the maps folder and put in place, the old folder of that name (or the older version's) out.
/// `old`: the installed folder this replaces. Everything fetched or unpacked is deleted again whatever happens.
fn put_map(root: &Path, item: &Value, old: &str) -> Result<(), String> {
    let maps = player_maps().ok_or("Your Documents folder wasn't found.")?;
    let folder = str_of(item, "folder").to_string();
    if !map_folder_ok(&folder) || !map_folder_ok(old) {
        return Err("The vault names a folder the launcher doesn't take.".into());
    }
    let id = item["id"].as_i64().ok_or("No such map.")?;
    let want_sha = str_of(item, "sha256").to_string();
    let content = str_of(item, "content").to_string();
    // (the copy here is still the vault's: a map the player changed is left as it is)
    let rec = read_map(root, "vault-maps.json");
    let e = rec.get(old).ok_or("That map isn't one the vault gave you: it is left as it is.")?;
    if !maps.join(old).is_dir() {
        return Err("That map isn't in your maps folder now.".into());
    }
    if let Some(c) = e["content"].as_str().filter(|c| c.len() == 64) {
        let now = vault::content_of_folder(&maps, old)?.0;
        if !now.eq_ignore_ascii_case(c) {
            return Err(format!("{} was changed here since it came from the vault, so the update leaves it as it is.", old));
        }
    }
    let same_folder = old.eq_ignore_ascii_case(&folder);
    if !same_folder && maps.join(&folder).exists() {
        return Err(format!("Your maps folder has a folder named {} already: move it out to update.", folder));
    }
    free_for(&maps, item["unpacked"].as_u64().unwrap_or(0) + item["bytes"].as_u64().unwrap_or(0))?;
    let staging = maps.parent().unwrap_or(&maps).join("maps-vault-partial");
    let _ = fs::remove_dir_all(&staging);
    fs::create_dir_all(&staging).map_err(|e| format!("{}: {}", staging.display(), e))?;
    let zip = root.join("launcher").join("cache").join("vault").join(format!("{}.zip", id));
    let done = (|| -> Result<(), String> {
        let sha = api(root)?.download(&format!("/api/v1/maps/{}/file", id), Some(&token(root)?), &zip, &mut |_, _| {})?;
        if sc64_online::api::hex(&sha) != want_sha {
            return Err("The map fetched isn't the vault's (its SHA-256 differs): nothing was changed.".into());
        }
        let names = crate::extras::zip_names(&zip)?;
        let prefix = format!("{}/", folder.to_ascii_lowercase());
        if names.iter().any(|n| !crate::extras::safe_entry(n) || !n.to_ascii_lowercase().starts_with(&prefix)) {
            return Err("The map's zip holds files outside its folder: nothing was changed.".into());
        }
        let work = staging.join("new");
        crate::extras::unzip(&zip, &work)?;
        let unpacked = work.join(&folder);
        if !unpacked.is_dir() {
            return Err("The map's zip holds no folder of its name: nothing was changed.".into());
        }
        if content.len() == 64 && !vault::content_of_folder(&work, &folder)?.0.eq_ignore_ascii_case(&content) {
            return Err("What the map's zip unpacks to isn't the vault's (its content hash differs): nothing was changed.".into());
        }
        // (the swap: the old folder moved out, the new one in; the old put back if the new can't go in)
        let old_to = staging.join("old");
        sc64_online::place::rename(&maps.join(old), &old_to).map_err(|e| format!("Your copy of {} couldn't be moved (is the game running?): {}", old, e))?;
        if let Err(e) = sc64_online::place::rename(&unpacked, &maps.join(&folder)) {
            let _ = sc64_online::place::rename(&old_to, &maps.join(old));
            return Err(format!("{} couldn't be put in your maps folder: {}", folder, e));
        }
        Ok(())
    })();
    let _ = fs::remove_file(&zip);
    let _ = fs::remove_file(zip.with_extension("part"));
    let _ = fs::remove_dir_all(&staging);
    done?;
    let mut rec = read_map(root, "vault-maps.json");
    rec.remove(old);
    rec.insert(folder.clone(), json!({ "id": id, "sha256": want_sha, "content": content, "ver": folder_version(&folder) }));
    write_map(root, "vault-maps.json", &rec);
    Ok(())
}

/// A community mod put in place by the mod vault's own unpack (checks, content hash, in one move, the old put back on failure)
fn put_mod(root: &Path, item: &Value, old: &str) -> Result<(), String> {
    let mods = crate::player_mods_folder(root)?;
    let folder = str_of(item, "folder").to_string();
    if !vault::plain_folder(&folder) || !vault::plain_folder(old) {
        return Err("The vault names a folder the launcher doesn't take.".into());
    }
    let id = item["id"].as_i64().ok_or("No such mod.")?;
    let rec = crate::vaultmods::record_entries(root);
    let e = rec.get(old).ok_or("That mod isn't one the vault gave you: it is left as it is.")?;
    let uid = e["uid"].as_str().unwrap_or("").to_string();
    if uid.is_empty() || uid != str_of(item, "uid") {
        return Err("That isn't the same mod.".into());
    }
    if let Some(c) = e["content"].as_str().filter(|c| c.len() == 64) {
        if !vault::content_of_folder(&mods, old)?.0.eq_ignore_ascii_case(c) {
            return Err(format!("{} was changed here since it came from the vault, so the update leaves it as it is.", old));
        }
    }
    if !old.eq_ignore_ascii_case(&folder) && mods.join(&folder).exists() {
        return Err(format!("Your mods folder has {} already: move it out to update.", folder));
    }
    fs::create_dir_all(&mods).map_err(|e| format!("{}: {}", mods.display(), e))?;
    free_for(&mods, item["unpacked"].as_u64().unwrap_or(0) + item["bytes"].as_u64().unwrap_or(0))?;
    let tmp = root.join("launcher").join("cache").join("vault").join(format!("mod-{}.zip", id));
    let version = if str_of(item, "version_text").is_empty() { item["version"].to_string() } else { str_of(item, "version_text").to_string() };
    let m = vault::Mod {
        folder: folder.clone(),
        uid: uid.clone(),
        version: version.clone(),
        name: str_of(item, "name").to_string(),
        authors: str_of(item, "author").to_string(),
        description: String::new(),
        licence: String::new(),
        source: String::new(),
        page: String::new(),
        url: String::new(),
        file: String::new(),
        sha256: str_of(item, "sha256").to_string(),
        bytes: item["bytes"].as_u64().unwrap_or(0),
        content: str_of(item, "content").to_string(),
        unpacked: item["unpacked"].as_u64().unwrap_or(0),
        files: item["files"].as_u64().unwrap_or(0),
        sig: String::new(),
    };
    let staging = mods.parent().unwrap_or(&mods).join("mods-vault-partial");
    let done = (|| -> Result<(), String> {
        let sha = api(root)?.download(&format!("/api/v1/mods/{}/file", id), Some(&token(root)?), &tmp, &mut |_, _| {})?;
        if sc64_online::api::hex(&sha) != m.sha256 {
            return Err("The mod fetched isn't the vault's (its SHA-256 differs): nothing was changed.".into());
        }
        vault::unpack(&tmp, &m, &mods, &staging, &mut |_, _| {}, &std::sync::atomic::AtomicBool::new(false))
    })();
    let _ = fs::remove_file(&tmp);
    done?;
    if !old.eq_ignore_ascii_case(&folder) {
        // (a new folder name: the old copy out, so the game sees one; if it can't go, the new one goes and the old stays)
        if let Err(e) = vault::remove(&mods, old, &staging) {
            let _ = vault::remove(&mods, &folder, &staging);
            return Err(e);
        }
        crate::vaultmods::forget_install(root, old);
    }
    crate::vaultmods::record_install(root, &folder, json!({ "uid": uid, "version": version, "content": m.content }));
    Ok(())
}

#[tauri::command]
pub async fn vault_update_apply(app: tauri::State<'_, App>, kind: String, id: i64, installed: String) -> Result<Value, String> {
    let root = root_of(&app)?;
    crate::online::off(move || {
        ok((|| {
            match kind.as_str() {
                "map" => {
                    let list = signed_call(&root, "GET", "/api/v1/maps?q=", None)?;
                    let item = approved(&list, "maps").into_iter().find(|m| m["id"].as_i64() == Some(id)).ok_or("That map isn't in the vault now.")?;
                    put_map(&root, &item, &installed)?;
                    let _ = crate::extras::fetch_picture(&root, id);
                    let said = crate::make_catalog(&root).unwrap_or_else(|e| e);
                    Ok(json!({ "folder": str_of(&item, "folder"), "name": str_of(&item, "name"), "catalog": said }))
                }
                "mod" => {
                    let list = signed_call(&root, "GET", "/api/v1/mods?q=", None)?;
                    let item = approved(&list, "mods").into_iter().find(|m| m["id"].as_i64() == Some(id)).ok_or("That mod isn't in the vault now.")?;
                    put_mod(&root, &item, &installed)?;
                    Ok(json!({ "folder": str_of(&item, "folder"), "name": str_of(&item, "name") }))
                }
                _ => Err("That isn't something the vault updates here.".into()),
            }
        })())
    })
    .await
}

/// A vault map (a folder in the record) taken out of the maps folder; a folder not in the record is the player's own and stays
#[tauri::command]
pub async fn vault_map_remove(app: tauri::State<'_, App>, folder: String) -> Result<Value, String> {
    let root = root_of(&app)?;
    crate::online::off(move || {
        ok((|| {
            let maps = player_maps().ok_or("Your Documents folder wasn't found.")?;
            let mut rec = read_map(&root, "vault-maps.json");
            if !rec.contains_key(&folder) {
                return Err("That map isn't one the vault gave you: it stays where it is.".into());
            }
            let staging = maps.parent().unwrap_or(&maps).join("maps-vault-partial");
            take_out(&maps, &folder, &staging)?;
            rec.remove(&folder);
            write_map(&root, "vault-maps.json", &rec);
            let said = crate::make_catalog(&root).unwrap_or_else(|e| e);
            Ok(json!({ "folder": folder, "catalog": said }))
        })())
    })
    .await
}

/// The folders of the player's maps that came from the vault: { folder: { id, ver, adopted? } }, and the mods' (a folder: { uid, version, content }), for the Installed pages
#[tauri::command]
pub async fn vault_map_record(app: tauri::State<'_, App>) -> Result<Value, String> {
    let root = root_of(&app)?;
    Ok(json!({ "ok": true, "maps": Value::Object(read_map(&root, "vault-maps.json")), "mods": Value::Object(crate::vaultmods::record_entries(&root)) }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_of_folders_and_mods() {
        assert_eq!(folder_version("project_luminary.v0003"), 3);
        assert_eq!(folder_version("Islet.V0006"), 6);
        assert_eq!(folder_version("reforged_glasswater"), 0);
        assert_eq!(folder_version("a.v1234567"), 0);
        assert_eq!(base_of("Project_Luminary.v0004"), "project_luminary");
        assert_eq!(base_of("reforged_glasswater"), "reforged_glasswater");
        use std::cmp::Ordering::*;
        assert_eq!(version_cmp("1.2.10", "1.3"), Less);
        assert_eq!(version_cmp("2", "2.0"), Equal);
        assert_eq!(version_cmp("v10", "9"), Greater);
        assert_eq!(version_cmp("", "1"), Less);
    }
}
