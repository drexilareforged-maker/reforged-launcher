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

/// The record of the maps the vault gave, by mapcopies.rs own_key (in our folder) or the folder's name (in the player's, where
/// launchers before this put them)
pub(crate) fn map_record(root: &Path) -> Map<String, Value> {
    read_map(root, "vault-maps.json")
}

pub(crate) fn forget_map(root: &Path, key: &str) {
    let mut r = map_record(root);
    let n = r.len();
    r.retain(|k, _| !k.eq_ignore_ascii_case(key));
    if r.len() != n {
        write_map(root, "vault-maps.json", &r);
    }
}

fn folder_of(key: &str) -> &str {
    key.strip_prefix("reforged:").unwrap_or(key)
}

/// A map fetched from the vault, recorded as the vault's
pub(crate) fn record_map_install(root: &Path, key: &str, item: &Value) {
    let folder = folder_of(key);
    let mut r = read_map(root, "vault-maps.json");
    r.insert(
        key.to_string(),
        json!({ "id": item["id"], "sha256": str_of(item, "sha256"), "content": str_of(item, "content"), "ver": folder_version(folder) }),
    );
    write_map(root, "vault-maps.json", &r);
}

/// (TODO 309) A mod's version as the vault shows it
fn version_of(m: &Value) -> String {
    if str_of(m, "version_text").is_empty() { m["version"].to_string() } else { str_of(m, "version_text").to_string() }
}

/// (TODO 309) In the vault's list (`key`: "maps" or "mods") an item with a newer version by the same uploader gets `old: true`:
/// the vault pages leave it out (a player saw Start Positions 1 beside 2). It stays in the list and can be fetched: a lobby or
/// a replay with the older version still needs it.
pub(crate) fn mark_old(list: &mut Value, key: &str) {
    let items = approved(list, key);
    let line = |m: &Value| if key == "mods" { str_of(m, "uid").to_ascii_lowercase() } else { base_of(str_of(m, "folder")) };
    let newer = |a: &Value, b: &Value| {
        let by_version = if key == "mods" { version_cmp(&version_of(a), &version_of(b)) } else { folder_version(str_of(a, "folder")).cmp(&folder_version(str_of(b, "folder"))) };
        by_version.then(a["id"].as_i64().cmp(&b["id"].as_i64())) == std::cmp::Ordering::Greater
    };
    for m in list.get_mut(key).and_then(Value::as_array_mut).into_iter().flatten() {
        let mine = line(m);
        if str_of(m, "status") == "approved" && !mine.is_empty() && items.iter().any(|o| o["uploader_id"] == m["uploader_id"] && line(o) == mine && newer(o, m)) {
            m["old"] = json!(true);
        }
    }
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
    map_updates_in(root, &player_maps().ok_or("Your Documents folder wasn't found.")?, list)
}

pub(crate) fn map_updates_in(root: &Path, maps: &Path, list: &Value) -> Result<Vec<Value>, String> {
    let items = approved(list, "maps");
    // (TODO 253: the player's folder and ours, by the record's keys)
    // (TODO 268: with the shared folder switched off its records are kept, and nothing of it is looked at or offered)
    let shared = crate::folders::shared_on(root, "maps");
    let here: Vec<String> = folders_in(maps).into_iter().chain(folders_in(&crate::mapcopies::own_dir(maps)).iter().map(|f| crate::mapcopies::own_key(f))).collect();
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
        for on_disk in here.iter().filter(|h| shared || folder_of(h) != h.as_str()).filter(|h| folder_of(h).eq_ignore_ascii_case(str_of(it, "folder"))) {
            if rec.contains_key(on_disk) || hand.get(on_disk).and_then(Value::as_str) == Some(str_of(it, "sha256")) {
                continue;
            }
            let want = str_of(it, "content");
            let (at, folder) = crate::mapcopies::place_of(maps, on_disk);
            let same = want.len() == 64 && vault::content_of_folder(&at, &folder).map(|(c, _, _)| c.eq_ignore_ascii_case(want)).unwrap_or(false);
            if same {
                rec.insert(on_disk.clone(), json!({ "id": it["id"], "sha256": str_of(it, "sha256"), "content": want, "ver": folder_version(&folder), "adopted": true }));
                changed_rec = true;
            } else {
                hand.insert(on_disk.clone(), json!(str_of(it, "sha256")));
                changed_hand = true;
            }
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
        let base = base_of(folder_of(folder));
        if !shared && folder_of(folder) == folder {
            continue;
        }
        // (TODO 253: one in the player's folder stays there when it is updated: ours of the same map speaks for it)
        if folder_of(folder) == folder && rec.keys().any(|k| folder_of(k) != k && base_of(folder_of(k)) == base) {
            continue;
        }
        let best = items.iter().filter(|it| base_of(str_of(it, "folder")) == base).max_by_key(|it| (folder_version(str_of(it, "folder")), it["id"].as_i64().unwrap_or(0)));
        let Some(best) = best else { continue };
        let (bid, bver) = (best["id"].as_i64().unwrap_or(0), folder_version(str_of(best, "folder")));
        if bid == rid || (bver, bid) <= (rver, rid) {
            continue;
        }
        // (TODO 253: an old one in the player's folder isn't ours to take out: with the new one here nothing is left to do)
        if folder_of(folder) == folder && crate::mapcopies::vaults_here(root, maps, best) {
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
    let shared = crate::folders::shared_on(root, "mods"); // (TODO 268)
    let mut out = Vec::new();
    for (folder, e) in &rec {
        let (uid, ver) = (e["uid"].as_str().unwrap_or("").to_string(), e["version"].as_str().unwrap_or("").to_string());
        if uid.is_empty() {
            continue;
        }
        // (still that mod, in that version: a copy put there by hand since is not the vault's)
        let (at, name) = crate::vaultmods::place_of(&mods, folder);
        // (TODO 245: one from before 0.23.19 that ours has taken the place of)
        if at == mods && (!shared || crate::modcopies::own_has(&mods, &uid)) {
            continue;
        }
        match crate::vaultmods::installed(&at, &name) {
            Some((u, v)) if u == uid && v == ver => {}
            _ => continue,
        }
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
pub(crate) fn map_folder_ok(s: &str) -> bool {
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

pub(crate) fn free_for(dir: &Path, need: u64) -> Result<(), String> {
    match vault::free_bytes(dir) {
        Some(f) if f < need + SPARE => Err(format!("Not enough room on the drive of {}: {} MB are needed and {} MB free (and 256 MB are kept to spare).", dir.display(), need >> 20, f >> 20)),
        _ => Ok(()),
    }
}

/// The vault's newer map put in our folder (mapcopies.rs from_vault). `old`: the record's key of the installed one this replaces: in
/// our folder its older version goes; one in the player's folder stays there (TODO 253: only read; other game clients use it too)
fn put_map(root: &Path, item: &Value, old: &str) -> Result<String, String> {
    let maps = player_maps().ok_or("Your Documents folder wasn't found.")?;
    let id = item["id"].as_i64().ok_or("No such map.")?;
    put_map_in(root, &maps, item, old, &|zip| {
        let sha = api(root)?.download(&format!("/api/v1/maps/{}/file", id), Some(&token(root)?), zip, &mut |_, _| {})?;
        Ok(sc64_online::api::hex(&sha))
    })
}

pub(crate) fn put_map_in(root: &Path, maps: &Path, item: &Value, old: &str, get: &dyn Fn(&Path) -> Result<String, String>) -> Result<String, String> {
    let (at, old_folder) = crate::mapcopies::place_of(maps, old);
    if !map_folder_ok(&old_folder) {
        return Err("The vault names a folder the launcher doesn't take.".into());
    }
    // (the copy here is still the vault's: a map the player changed is left as it is)
    let rec = map_record(root);
    let e = rec.get(old).ok_or("That map isn't one the vault gave you: it is left as it is.")?;
    if !at.join(&old_folder).is_dir() {
        return Err("That map isn't in your maps folder now.".into());
    }
    if let Some(c) = e["content"].as_str().filter(|c| c.len() == 64) {
        if !vault::content_of_folder(&at, &old_folder)?.0.eq_ignore_ascii_case(c) {
            return Err(format!("{} was changed here since it came from the vault, so the update leaves it as it is.", old_folder));
        }
    }
    let (aside, here) = match crate::mapcopies::from_vault(root, maps, item, "", true, get) {
        Ok(got) => (str_of(&got, "aside").to_string(), false),
        // (the new one is here already: a lobby brought it, or the update of another old version. Nothing to fetch; the old one goes)
        Err(_) if crate::mapcopies::vaults_here(root, maps, item) => (String::new(), true),
        Err(e) => return Err(e),
    };
    if at != maps {
        // (one folder name for both versions: ours is the new one now, unless the new one that is here is the player's)
        let new = old_folder.eq_ignore_ascii_case(str_of(item, "folder"))
            && (!here || crate::modcopies::content(root, &at.join(&old_folder), true).map_or(false, |c| c.eq_ignore_ascii_case(str_of(item, "content"))));
        if !new {
            let _one = crate::mapcopies::fetching();
            take_out(&at, &old_folder, &maps.with_file_name("maps-vault-partial"))?;
            forget_map(root, old);
        } else if here {
            record_map_install(root, old, item);
        }
    }
    Ok(aside)
}

/// A community mod put in place by the mod vault's own unpack (checks, content hash, in one move, the old put back on failure)
fn put_mod(root: &Path, item: &Value, old: &str) -> Result<String, String> {
    let mods = crate::player_mods_folder(root)?;
    let folder = str_of(item, "folder").to_string();
    // (TODO 245) `old`: the record's key, in our folder or (before 0.23.19) the player's; the new one goes in ours
    let (old_at, old_folder) = crate::vaultmods::place_of(&mods, old);
    let own = crate::modcopies::own_dir(&mods);
    if !vault::plain_folder(&folder) || !vault::plain_folder(&old_folder) {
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
        if !vault::content_of_folder(&old_at, &old_folder)?.0.eq_ignore_ascii_case(c) {
            return Err(format!("{} was changed here since it came from the vault, so the update leaves it as it is.", old_folder));
        }
    }
    fs::create_dir_all(&own).map_err(|e| format!("{}: {}", own.display(), e))?;
    free_for(&own, item["unpacked"].as_u64().unwrap_or(0) + item["bytes"].as_u64().unwrap_or(0))?;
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
    // (TODO 245: our older copy of it goes, in whatever folder of ours. A copy in the player's folder stays there: other game
    // clients use it too, and the Installed page shows both)
    crate::communityvault::fetch_mod(root, id, &m, "The mod fetched isn't the vault's (its SHA-256 differs): nothing was changed.", crate::communityvault::mod_file)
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
                    let aside = put_map(&root, &item, &installed)?;
                    let _ = crate::extras::fetch_picture(&root, id);
                    let said = crate::make_catalog(&root).unwrap_or_else(|e| e);
                    Ok(json!({ "folder": str_of(&item, "folder"), "name": str_of(&item, "name"), "catalog": said, "aside": aside }))
                }
                "mod" => {
                    let list = signed_call(&root, "GET", "/api/v1/mods?q=", None)?;
                    let item = approved(&list, "mods").into_iter().find(|m| m["id"].as_i64() == Some(id)).ok_or("That mod isn't in the vault now.")?;
                    let aside = put_mod(&root, &item, &installed)?;
                    Ok(json!({ "folder": str_of(&item, "folder"), "name": str_of(&item, "name"), "aside": aside }))
                }
                _ => Err("That isn't something the vault updates here.".into()),
            }
        })())
    })
    .await
}

/// A vault map (`folder`: its key in the record) taken out of our folder; a folder not in the record is the player's own and stays, and
/// so does one in the shared folder that an earlier launcher didn't put there or that was changed since (TODO 268, 273)
#[tauri::command]
pub async fn vault_map_remove(app: tauri::State<'_, App>, folder: String) -> Result<Value, String> {
    let root = root_of(&app)?;
    crate::online::off(move || {
        ok((|| {
            let maps = player_maps().ok_or("Your Documents folder wasn't found.")?;
            remove_map(&root, &maps, &folder)?;
            let said = crate::make_catalog(&root).unwrap_or_else(|e| e);
            Ok(json!({ "folder": folder, "catalog": said }))
        })())
    })
    .await
}

/// Deleted while its files are the vault's; one changed or put there by hand since is kept in maps-removed (TODO 268)
pub(crate) fn remove_map(root: &Path, maps: &Path, key: &str) -> Result<(), String> {
    let _one = crate::mapcopies::fetching();
    let rec = map_record(root);
    let e = rec.get(key).ok_or("That map isn't one the vault gave you: it stays where it is.")?;
    let (at, name) = crate::mapcopies::place_of(maps, key);
    if at == maps {
        crate::folders::may_remove(root, "maps", maps, &name)?; // (TODO 273)
        take_out(&at, &name, &maps.with_file_name("maps-vault-partial"))?;
    } else if !at.join(&name).is_dir() || crate::folders::as_recorded(root, &at.join(&name), e) {
        take_out(&at, &name, &maps.with_file_name("maps-vault-partial"))?;
    } else {
        crate::folders::keep_aside(&at.join(&name), &maps.with_file_name("maps-removed"))?;
    }
    forget_map(root, key);
    Ok(())
}

/// The maps that came from the vault, by the record's key: { key: { id, ver, adopted? } }, and the mods' (a folder: { uid, version, content }), for the Installed pages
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

    #[test]
    fn older_versions_are_marked() {
        let it = |id: i64, folder: &str, uid: &str, ver: &str, by: i64, status: &str| json!({ "id": id, "folder": folder, "uid": uid, "version_text": ver, "version": 1, "uploader_id": by, "status": status });
        let old = |l: &Value, key: &str| -> Vec<i64> { l[key].as_array().unwrap().iter().filter(|m| m["old"] == true).map(|m| m["id"].as_i64().unwrap()).collect() };
        let mut mods = json!({ "mods": [
            it(98, "sp", "start", "2", 7, "approved"), it(72, "sp", "start", "1", 7, "approved"), it(80, "sp", "start", "1", 8, "approved"),
            it(81, "x", "x", "1.10", 7, "approved"), it(82, "x", "x", "1.9", 7, "approved"), it(83, "x", "x", "3", 7, "pending"), it(84, "y", "", "1", 7, "approved"), it(85, "z", "", "2", 7, "approved") ] });
        mark_old(&mut mods, "mods");
        assert_eq!(old(&mods, "mods"), vec![72, 82]); // (another player's copy, one still waiting and mods without a uid change nothing)
        let mut maps = json!({ "maps": [
            it(1, "glass", "", "", 7, "approved"), it(36, "Glass.v0002", "", "", 7, "approved"), it(14, "beach.v0008", "", "", 7, "approved"), it(60, "beach.v0010", "", "", 7, "approved"),
            it(61, "beach.v0009", "", "", 7, "approved"), it(62, "beach.v0011", "", "", 9, "approved") ] });
        mark_old(&mut maps, "maps");
        assert_eq!(old(&maps, "maps"), vec![1, 14, 61]);
        let mut none = json!({ "ok": false, "error": "No answer." });
        mark_old(&mut none, "maps");
        assert_eq!(none["error"], "No answer.");
    }
}
