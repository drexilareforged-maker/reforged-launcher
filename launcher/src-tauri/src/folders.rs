//! (TODO 268) Reforged's own folders, "mods-reforged" and "maps-reforged", are the normal place for a player's mods and maps: made
//! when the launcher starts, opened by its buttons, and what a player puts there by hand counts as anything else there. The folders
//! beside them, "mods" and "maps", are shared with other game clients. The launcher only reads those: it makes, changes, moves
//! and deletes nothing there (but the empty folder itself, when the player opens one that isn't there, and, when the player presses
//! Remove, one that an earlier launcher put there and nobody changed since: TODO 273, `launchers_still`).
//! Two switches, launcher/settings.json "sharedMods" and "sharedMaps", say whether they are read at all. Missing or anything but
//! `false`: on, as every launcher before this. Off: nothing of that folder is listed, offered, passed on or found by a game started
//! here (modcopies.rs and mapcopies.rs `mounts`: an empty list takes the place of the folder in the game's mount list).
use crate::App;
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};

fn key(kind: &str) -> &'static str {
    if kind == "mods" { "sharedMods" } else { "sharedMaps" }
}

/// Is the shared folder ("mods" or "maps") used?
pub(crate) fn shared_on(root: &Path, kind: &str) -> bool {
    crate::read_settings(root).get(key(kind)) != Some(&json!(false))
}

fn shared_dir(root: &Path, kind: &str) -> Result<PathBuf, String> {
    if kind == "mods" { crate::player_mods_folder(root) } else { crate::player_maps().ok_or_else(|| "Your Documents folder wasn't found.".into()) }
}

fn own_of(kind: &str, shared: &Path) -> PathBuf {
    if kind == "mods" { crate::modcopies::own_dir(shared) } else { crate::mapcopies::own_dir(shared) }
}

pub(crate) fn own_dir(root: &Path, kind: &str) -> Result<PathBuf, String> {
    shared_dir(root, kind).map(|d| own_of(kind, &d))
}

/// Both own folders made, at the launcher's start. One that can't be made is a line in the launcher's log, nothing more
pub(crate) fn make_own(root: &Path) {
    for kind in ["mods", "maps"] {
        let made = own_dir(root, kind).and_then(|d| made_dir(&d));
        if let Err(e) = made {
            crate::diag::log(root, &format!("Reforged's own {} folder could not be made: {}", kind, e));
        }
    }
    if let Ok(maps) = shared_dir(root, "maps") {
        crate::mapcopies::list_put(root, &maps);
    }
}

fn made_dir(d: &Path) -> Result<(), String> {
    if d.is_dir() { Ok(()) } else { fs::create_dir_all(d).map_err(|e| format!("{}: {}", d.display(), e)) }
}

// ---- what is only in a shared folder ----

fn dirs_in(dir: &Path) -> Vec<PathBuf> {
    let mut l: Vec<PathBuf> = fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
    l.sort();
    l
}

fn name_of(p: &Path) -> String {
    p.file_name().unwrap_or_default().to_string_lossy().into_owned()
}

/// A mod or map that is in the shared folder and not in ours
#[derive(Debug, Clone)]
pub(crate) struct Lone {
    pub id: String, // (a mod's uid, a map's folder)
    pub at: PathBuf,
    pub launchers: bool, // (an earlier launcher put it there: its record of the vault's says so)
}

/// The mods that only the shared folder has, whatever its switch says: the first folder of each uid, as the mods list takes them
pub(crate) fn lone_mods(root: &Path, mods: &Path) -> Vec<Lone> {
    let rec = crate::vaultmods::record_entries(root);
    let uid = |p: &Path| crate::vaultmods::installed(p.parent().unwrap_or(p), &name_of(p)).map(|x| x.0).filter(|u| !u.is_empty());
    let mut seen: std::collections::HashSet<String> = dirs_in(&crate::modcopies::own_dir(mods)).iter().filter_map(|p| uid(p)).collect();
    dirs_in(mods).into_iter().filter_map(|at| {
        let id = uid(&at)?;
        let launchers = rec.get(&name_of(&at)).map_or(false, |e| e["uid"] == json!(id));
        seen.insert(id.clone()).then(|| Lone { id, at, launchers })
    }).collect()
}

/// The maps that only the shared folder has. Not those every player has under that name (`everyones`: the game's own and the game
/// build's, which the game reads first), nor a generated one: it is made again from its name when it is needed
pub(crate) fn lone_maps(root: &Path, maps: &Path, everyones: &[PathBuf]) -> Vec<Lone> {
    let rec = crate::vaultupdates::map_record(root);
    let have: std::collections::HashSet<String> = everyones.iter().flat_map(|d| dirs_in(d)).chain(dirs_in(&crate::mapcopies::own_dir(maps)).into_iter().filter(|p| crate::mapcopies::is_map(p)))
        .map(|p| name_of(&p).to_lowercase()).collect();
    dirs_in(maps).into_iter().filter(|p| !have.contains(&name_of(p).to_lowercase()) && !crate::mapgen::is_generated(&name_of(p)) && crate::mapcopies::is_map(p))
        .map(|at| { let id = name_of(&at); Lone { launchers: rec.keys().any(|k| k.eq_ignore_ascii_case(&id)), id, at } }).collect()
}

/// The generated maps that only the shared folder has: with it switched off they are no longer listed
pub(crate) fn lone_generated(root: &Path, maps: &Path) -> usize {
    let (own, made) = (crate::mapcopies::own_dir(maps), crate::mapgen::generated_dir(root));
    dirs_in(maps).iter().filter(|p| crate::mapgen::is_generated(&name_of(p)) && ![&own, &made].iter().any(|d| d.join(name_of(p)).is_dir()) && crate::mapcopies::is_map(p)).count()
}

/// Those in both folders whose shared copy is in use and has other files than ours: with the switch off ours is used
pub(crate) fn swapped_mods(root: &Path) -> usize {
    let hash = |c: &Value| crate::modcopies::content(root, Path::new(c["path"].as_str().unwrap_or("")), true);
    crate::player_mods(&crate::Base::light(root)).iter().filter(|m| m["ours"] == json!(false))
        .filter(|m| m["copies"].as_array().map_or(false, |l| l.len() == 2 && hash(&l[0]) != hash(&l[1]))).count()
}

pub(crate) fn swapped_maps(root: &Path, maps: &Path, everyones: &[PathBuf]) -> usize {
    let hash = |p: &Path| crate::mapcopies::files_hash(root, p);
    crate::mapcopies::twice(root, maps).iter().filter(|t| !t.use_ours && crate::mapcopies::is_map(&t.ours) && !everyones.iter().any(|d| d.join(&t.folder).is_dir()) && hash(&t.ours) != hash(&t.mine)).count()
}

fn everyones_maps(root: &Path) -> Vec<PathBuf> {
    crate::find_game(Some(root)).map(|(g, _)| g.join("maps")).into_iter().chain([root.join("releases").join("play").join("data").join("maps")]).collect()
}

fn lone(root: &Path, kind: &str) -> Result<Vec<Lone>, String> {
    let dir = shared_dir(root, kind)?;
    Ok(if kind == "mods" { lone_mods(root, &dir) } else { lone_maps(root, &dir, &everyones_maps(root)) })
}

// ---- copied to ours ----

/// One of them copied to our folder: whole and beside it first, then put in place in one move. The shared one is only read. One an
/// earlier launcher fetched stays the vault's there while its files are the vault's (its updates go on)
pub(crate) fn copy_mod(root: &Path, l: &Lone) -> Result<(), String> {
    let mods = crate::player_mods_folder(root)?;
    let (own, folder) = (crate::modcopies::own_dir(&mods), name_of(&l.at));
    if crate::modcopies::own_has(&mods, &l.id) {
        return Err("Reforged's mods folder has that mod already.".into());
    }
    if own.join(&folder).exists() {
        return Err(format!("Reforged's mods folder has a folder named {} already.", folder));
    }
    let entry = crate::vaultmods::record_entries(root).get(&folder).cloned();
    beside(&own, "mods-copy-partial", &l.at, |new| {
        crate::modcopies::put(root, new, None).map(|_| ())
    })?;
    if let Some(e) = entry.filter(|e| e["uid"] == json!(l.id) && as_recorded(root, &own.join(&folder), e)) {
        crate::vaultmods::record_install(root, &crate::vaultmods::own_key(&folder), e);
    }
    Ok(())
}

/// (one made from another map, whose files it uses, comes with that one: alone it wouldn't work while the shared folder is off)
pub(crate) fn copy_map(root: &Path, maps: &Path, l: &Lone, everyones: &[PathBuf]) -> Result<(), String> {
    let _one = crate::mapcopies::fetching();
    let needs = crate::mapfix::other_folders(&l.at);
    if !needs.is_empty() {
        for n in lone_maps(root, maps, everyones).iter().filter(|x| x.id != l.id && needs.iter().any(|f| f.eq_ignore_ascii_case(&x.id))) {
            copy_one_map(root, maps, n)?;
        }
    }
    copy_one_map(root, maps, l)
}

fn copy_one_map(root: &Path, maps: &Path, l: &Lone) -> Result<(), String> {
    let own = crate::mapcopies::own_dir(maps);
    if own.join(&l.id).exists() {
        return Err(format!("Reforged's maps folder has a folder named {} already.", l.id));
    }
    let entry = crate::vaultupdates::map_record(root).into_iter().find(|(k, _)| k.eq_ignore_ascii_case(&l.id)).map(|(_, e)| e);
    beside(&own, "maps-copy-partial", &l.at, |new| crate::mapcopies::put(root, maps, new, "").map(|_| ()))?;
    if let Some(e) = entry.filter(|e| as_recorded(root, &own.join(&l.id), e)) {
        crate::vaultupdates::record_map_install(root, &crate::mapcopies::own_key(&l.id), &e);
    }
    // (the copy is the one the player asked for: his starts use it)
    crate::mapcopies::choose(root, &l.id, true)
}

/// A folder of ours moved into `removed` beside it, under a name that is free
pub(crate) fn keep_aside(dir: &Path, removed: &Path) -> Result<PathBuf, String> {
    fs::create_dir_all(removed).map_err(|e| format!("{}: {}", removed.display(), e))?;
    let (folder, stamp) = (name_of(dir), crate::stamp());
    let to = (0..).map(|n| removed.join(if n == 0 { format!("{}-{}", folder, stamp) } else { format!("{}-{}-{}", folder, stamp, n) })).find(|p| !p.exists()).unwrap();
    sc64_online::place::rename(dir, &to).map_err(|e| format!("It couldn't be moved (is the game running?): {}", e))?;
    Ok(to)
}

/// The files in `dir` are those the vault gave, as the record's entry has them
pub(crate) fn as_recorded(root: &Path, dir: &Path, entry: &Value) -> bool {
    let now = crate::modcopies::content(root, dir, true);
    now.is_some() && now.as_deref() == entry["content"].as_str()
}

fn beside(own: &Path, partial: &str, from: &Path, put: impl FnOnce(&Path) -> Result<(), String>) -> Result<(), String> {
    fs::create_dir_all(own).map_err(|e| format!("{}: {}", own.display(), e))?;
    crate::vaultupdates::free_for(own, bytes_of(from))?;
    let aside = own.with_file_name(partial);
    let _ = fs::remove_dir_all(&aside);
    let new = aside.join(name_of(from));
    let done = crate::extras::copy_dir(from, &new).and_then(|_| put(&new));
    let _ = fs::remove_dir_all(&aside);
    done
}

fn bytes_of(dir: &Path) -> u64 {
    fs::read_dir(dir).into_iter().flatten().flatten().map(|e| if e.path().is_dir() { bytes_of(&e.path()) } else { e.metadata().map_or(0, |m| m.len()) }).sum()
}

// ---- (TODO 273) what an earlier launcher put in a shared folder can be removed there, while it is as it came ----

/// Did an earlier launcher put `folder` in the shared folder `dir`, by its record's entry, and are its files still those? An entry made
/// from the files alone ("adopted": whoever put them there) doesn't say so, and a link leads to somewhere else. `now`: every file is
/// read again (before it goes); else the hash kept for the same names, sizes and dates will do
fn launchers_still(root: &Path, dir: &Path, folder: &str, entry: &Value, now: bool) -> bool {
    let at = dir.join(folder);
    let real = fs::symlink_metadata(&at).map_or(false, |m| m.is_dir() && !m.file_type().is_symlink());
    if entry["adopted"] == json!(true) || !crate::mapcopies::plain(folder) || !real {
        return false;
    }
    if now {
        let c = sc64_online::vault::content_of_folder(dir, folder).ok().map(|c| c.0);
        return c.is_some() && c.as_deref() == entry["content"].as_str();
    }
    as_recorded(root, &at, entry)
}

fn entries(root: &Path, kind: &str) -> serde_json::Map<String, Value> {
    if kind == "mods" { crate::vaultmods::record_entries(root) } else { crate::vaultupdates::map_record(root) }
}

/// The folders in the shared one `dir` that can be removed there. None while it is switched off
pub(crate) fn removable_in(root: &Path, kind: &str, dir: &Path) -> Vec<String> {
    if !shared_on(root, kind) {
        return Vec::new();
    }
    entries(root, kind).into_iter().filter(|(k, e)| launchers_still(root, dir, k, e, false)).map(|(k, _)| k).collect()
}

/// Asked again just before one goes. Err: why not
pub(crate) fn may_remove(root: &Path, kind: &str, dir: &Path, folder: &str) -> Result<(), String> {
    if shared_on(root, kind) && entries(root, kind).get(folder).map_or(false, |e| launchers_still(root, dir, folder, e, true)) {
        return Ok(());
    }
    Err("It is in the shared folder, and it is not as an earlier Reforged launcher put it there. The launcher leaves it alone.".into())
}

/// { mods: [folder], maps: [folder] }: those of the shared folders that have a Remove button
#[tauri::command]
pub async fn shared_removable(app: tauri::State<'_, App>) -> Result<Value, String> {
    let root = crate::online::root_of(&app)?;
    crate::online::off(move || {
        let of = |kind: &str| shared_dir(&root, kind).map(|d| removable_in(&root, kind, &d)).unwrap_or_default();
        json!({ "mods": of("mods"), "maps": of("maps") })
    }).await
}

// ---- the commands ----

fn known(kind: &str) -> Result<(), String> {
    if matches!(kind, "mods" | "maps") { Ok(()) } else { Err("That isn't a folder the launcher uses.".into()) }
}

/// Where the folders are and whether the shared ones are used: { mods: { own, shared, on }, maps: { ... } }
#[tauri::command]
pub fn shared_folders(app: tauri::State<'_, App>) -> Value {
    let Some(root) = app.root.as_deref() else { return Value::Null };
    let of = |kind: &str| shared_dir(root, kind).map(|d| json!({ "own": own_of(kind, &d).display().to_string(), "shared": d.display().to_string(), "on": shared_on(root, kind) })).unwrap_or(Value::Null);
    json!({ "mods": of("mods"), "maps": of("maps") })
}

/// What a switch turned off takes from the player: { count: the mods or maps only the shared folder has, launchers: how many of
/// them an earlier launcher put there, swapped: how many are used in ours from then on, generated: the generated maps no longer listed }
#[tauri::command]
pub async fn shared_about(app: tauri::State<'_, App>, kind: String) -> Result<Value, String> {
    let root = crate::online::root_of(&app)?;
    crate::online::off(move || crate::online::ok(known(&kind).and_then(|_| lone(&root, &kind)).and_then(|l| {
        let (swapped, generated) = if kind == "mods" { (swapped_mods(&root), 0) } else {
            let maps = shared_dir(&root, "maps")?;
            (swapped_maps(&root, &maps, &everyones_maps(&root)), lone_generated(&root, &maps))
        };
        Ok(json!({ "count": l.len(), "launchers": l.iter().filter(|x| x.launchers).count(), "swapped": swapped, "generated": generated }))
    }))).await
}

#[tauri::command]
pub async fn shared_use(app: tauri::State<'_, App>, kind: String, on: bool) -> Result<Value, String> {
    let root = crate::online::root_of(&app)?;
    crate::online::off(move || crate::online::ok((|| {
        known(&kind)?;
        let mut s = crate::read_settings(&root);
        s.insert(key(&kind).into(), json!(on));
        fs::write(crate::settings_file(&root), serde_json::to_string_pretty(&Value::Object(s)).unwrap_or_default()).map_err(|e| format!("Could not save the setting: {}", e))?;
        crate::diag::log(&root, &format!("the shared {} folder is {}", kind, if on { "used" } else { "not used" }));
        if kind == "maps" {
            let _ = crate::make_catalog(&root);
        }
        Ok(json!({ "on": on }))
    })())).await
}

/// Copied to our folder: the one named (a mod's uid, a map's folder), or, without a name, all an earlier launcher put in the shared
/// one. { copied, failed: [{ name, why }] }
#[tauri::command]
pub async fn shared_copy(app: tauri::State<'_, App>, kind: String, id: Option<String>) -> Result<Value, String> {
    let root = crate::online::root_of(&app)?;
    crate::online::off(move || crate::online::ok((|| {
        known(&kind)?;
        let list: Vec<Lone> = lone(&root, &kind)?.into_iter().filter(|l| id.as_ref().map_or(l.launchers, |i| i.eq_ignore_ascii_case(&l.id))).collect();
        if list.is_empty() && id.is_some() {
            return Err("It isn't in the shared folder now, or Reforged's folder has it already.".into());
        }
        let (mut copied, mut failed) = (0, Vec::new());
        for l in &list {
            let done = if kind == "mods" { copy_mod(&root, l) } else {
                let maps = shared_dir(&root, "maps")?;
                // (it came with another one, just before)
                if copied > 0 && crate::mapcopies::is_map(&crate::mapcopies::own_dir(&maps).join(&l.id)) { Ok(()) } else { copy_map(&root, &maps, l, &everyones_maps(&root)) }
            };
            match done {
                Ok(()) => copied += 1,
                Err(e) if id.is_some() => return Err(e),
                Err(e) => failed.push(json!({ "name": name_of(&l.at), "why": e })),
            }
        }
        if kind == "maps" && copied > 0 {
            let _ = crate::make_catalog(&root);
        }
        Ok(json!({ "copied": copied, "failed": failed }))
    })())).await
}

/// Of these (mods' uids, maps' folders), those that only a shared folder has that is switched off: what a message about a missing one says.
/// "<uid>|<version>" or "<folder>|<hash of its files>": that very copy is there, whatever ours has
pub(crate) fn off_has(root: &Path, kind: &str, ids: &[String]) -> Vec<String> {
    shared_dir(root, kind).map(|d| off_has_in(root, kind, &d, ids)).unwrap_or_default()
}

fn off_has_in(root: &Path, kind: &str, dir: &Path, ids: &[String]) -> Vec<String> {
    if shared_on(root, kind) {
        return Vec::new();
    }
    if kind == "mods" {
        let l = lone_mods(root, dir);
        let all: Vec<(String, String)> = if ids.iter().any(|i| i.contains('|')) { dirs_in(dir).iter().filter_map(|p| crate::vaultmods::installed(dir, &name_of(p))).collect() } else { Vec::new() };
        return ids.iter().filter(|i| match i.split_once('|') {
            Some((u, v)) => all.iter().any(|x| x.0 == u && crate::modcopies::same_version(&x.1, v)),
            None => l.iter().any(|x| x.id == **i),
        }).cloned().collect();
    }
    ids.iter().filter(|i| {
        let (f, h) = i.split_once('|').unwrap_or((i, ""));
        crate::mapcopies::plain(f) && crate::mapcopies::is_map(&dir.join(f)) && (h.is_empty() || crate::mapcopies::files_hash(root, &dir.join(f)).as_deref() == Some(h))
    }).cloned().collect()
}

#[tauri::command]
pub async fn shared_has(app: tauri::State<'_, App>, kind: String, ids: Vec<String>) -> Result<Value, String> {
    let root = crate::online::root_of(&app)?;
    crate::online::off(move || json!(off_has(&root, &kind, &ids))).await
}

/// The folder of a mod or map the player shares with the vault, copied aside with its licence file (TODO 268: the file was written into
/// his own folder before). The caller deletes what it gets the parent of
pub(crate) fn to_send(root: &Path, dir: &Path, licence: &str) -> Result<PathBuf, String> {
    let aside = root.join("launcher").join("cache").join("vault").join("sending");
    let _ = fs::remove_dir_all(&aside);
    let new = aside.join(name_of(dir));
    crate::extras::copy_dir(dir, &new)?;
    fs::write(new.join("LICENSE-REFORGED.txt"), licence).map_err(|e| format!("The licence file couldn't be written: {}", e))?;
    Ok(new)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{mapcopies, modcopies, vaultmods, vaultupdates, Base};

    // A project whose shared mods folder is inside it, in a Documents folder with Cyrillic letters: the real ones are never looked at
    fn scratch(tag: &str) -> (Base, PathBuf, PathBuf) {
        let root = std::env::temp_dir().join(format!("sc64-folders2-{}-{}", tag, std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("launcher").join("content")).unwrap();
        fs::create_dir_all(root.join("launcher").join("state")).unwrap();
        fs::write(root.join("launcher").join("content").join("player-mods.json"),
                  json!({ "manifest_version": 1, "id": "player-mods", "name": "m", "kind": "mods", "version": "", "path": "{project}/OneDrive/Документы/mods", "location": "/mods" }).to_string()).unwrap();
        let docs = root.join("OneDrive").join("Документы");
        fs::create_dir_all(docs.join("mods")).unwrap();
        fs::create_dir_all(docs.join("maps")).unwrap();
        (Base::light(&root), docs.join("mods"), docs.join("maps"))
    }

    fn a_mod(at: &Path, folder: &str, uid: &str, version: &str, body: &str) -> PathBuf {
        let d = at.join(folder);
        fs::create_dir_all(d.join("hook")).unwrap();
        fs::write(d.join("mod_info.lua"), format!("name = \"Name of {}\"\nuid = \"{}\"\nversion = {}\nui_only = {}\n", uid, uid, version, uid.starts_with("ui"))).unwrap();
        fs::write(d.join("hook").join("a.lua"), body).unwrap();
        d
    }

    fn a_map(at: &Path, folder: &str, body: &str) -> PathBuf {
        let d = at.join(folder);
        fs::create_dir_all(&d).unwrap();
        fs::write(d.join(format!("{}_scenario.lua", folder)), format!("version = 3\nScenarioInfo = {{ name = '{}', type = 'skirmish', map = '/maps/{}/{}.scmap', size = {{512, 512}} }}\n", folder, folder, folder)).unwrap();
        fs::write(d.join(format!("{}.scmap", folder)), body).unwrap();
        d
    }

    // Every file below, with its bytes and date: what is only read is the same after
    fn all(dir: &Path) -> Vec<(PathBuf, Vec<u8>, std::time::SystemTime)> {
        let mut out = Vec::new();
        for p in fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()) {
            if p.is_dir() { out.extend(all(&p)) } else { out.push((p.clone(), fs::read(&p).unwrap(), fs::metadata(&p).unwrap().modified().unwrap())) }
        }
        out.sort();
        out
    }

    fn switch(root: &Path, kind: &str, on: Value) {
        let mut s = crate::read_settings(root);
        s.insert(key(kind).into(), on);
        fs::write(crate::settings_file(root), Value::Object(s).to_string()).unwrap();
    }

    fn uids(b: &Base) -> Vec<String> {
        crate::player_mods(b).iter().map(|m| m["uid"].as_str().unwrap().to_string()).collect()
    }

    #[test]
    fn on_unless_it_says_false() {
        let (b, _, _) = scratch("setting");
        assert!(shared_on(&b.root, "mods") && shared_on(&b.root, "maps"), "no settings file");
        for v in [json!(true), json!(null), json!("false"), json!(0)] {
            switch(&b.root, "mods", v);
            assert!(shared_on(&b.root, "mods"));
        }
        switch(&b.root, "mods", json!(false));
        assert!(!shared_on(&b.root, "mods") && shared_on(&b.root, "maps"), "each its own");
        fs::write(crate::settings_file(&b.root), "not json").unwrap();
        assert!(shared_on(&b.root, "mods"));
        let _ = fs::remove_dir_all(&b.root);
    }

    #[test]
    fn mods_of_a_folder_switched_off() {
        let (b, mods, _) = scratch("mods");
        let own = modcopies::own_dir(&mods);
        a_mod(&mods, "Both", "both", "2", "theirs");
        a_mod(&mods, "Theirs", "theirs", "1", "x");
        a_mod(&mods, "UiTheirs", "ui-theirs", "1", "x");
        fs::write(crate::settings_file(&b.root), json!({ "mods": ["theirs", "ui-theirs"] }).to_string()).unwrap();
        // off, and nothing of our own: an empty list that takes the folder's place, not the folder whole
        switch(&b.root, "mods", json!(false));
        assert_eq!(modcopies::mounts(&b, &modcopies::Battle::Own).unwrap(), Some(vec![]));
        let ours = a_mod(&own, "Both", "both", "1", "ours");
        let before = all(&mods);
        assert_eq!(uids(&b), ["both"]);
        assert_eq!(crate::player_mods(&b)[0]["copies"].as_array().unwrap().len(), 1, "one copy, ours, though the other is newer");
        assert_eq!(modcopies::mounts(&b, &modcopies::Battle::Own).unwrap(), Some(vec![ours.clone()]));
        assert_eq!(modcopies::mounts(&b, &modcopies::Battle::File(vec![])).unwrap(), Some(vec![ours]));
        assert!(crate::game_args(&b).is_empty(), "nor its UI mod for the game's scripts");
        // a lobby with a mod that is only there: said, and not passed on
        let setup = json!({ "mods": [{ "uid": "theirs", "version": "1", "info": { "name": "Theirs", "location": "/mods/Theirs" } }] });
        assert_eq!(modcopies::mounts(&b, &modcopies::Battle::Lobby(modcopies::wants(&setup["mods"]))).unwrap_err(), "the mod \"Theirs\" is only in the shared folder, which is switched off (Mod Vault, Installed).");
        assert!(modcopies::to_share(&b, &setup, "Theirs").is_none());
        assert_eq!(off_has(&b.root, "mods", &["theirs".into(), "both".into(), "gone".into()]), ["theirs"]);
        // on again: all of it is back, with what was turned on
        switch(&b.root, "mods", json!(true));
        assert_eq!(uids(&b), ["both", "theirs", "ui-theirs"]);
        assert_eq!(modcopies::mounts(&b, &modcopies::Battle::Own).unwrap().unwrap().len(), 3);
        assert_eq!(crate::game_args(&b), ["--", "/reforgeduimods", "ui-theirs"]);
        assert!(modcopies::to_share(&b, &setup, "Theirs").is_some() && off_has(&b.root, "mods", &["theirs".into()]).is_empty());
        assert_eq!(all(&mods), before);
        let _ = fs::remove_dir_all(&b.root);
    }

    #[test]
    fn maps_of_a_folder_switched_off() {
        let (b, _, maps) = scratch("maps");
        let (root, own) = (&b.root, mapcopies::own_dir(&maps));
        a_map(&maps, "Both", "theirs");
        a_map(&maps, "Theirs", "t");
        let lobby = |f: &str| mapcopies::Battle::Lobby(f.into(), String::new());
        switch(root, "maps", json!(false));
        assert_eq!(mapcopies::mounts(root, &maps, &mapcopies::Battle::Own), Some(vec![]), "our folder isn't there yet");
        let ours = a_map(&own, "Both", "ours");
        let before = all(&maps);
        let whole = Some(vec![(own.clone(), "/maps".to_string())]);
        for battle in [mapcopies::Battle::Own, lobby("Both"), lobby("Theirs"), mapcopies::Battle::File("Both".into(), mapcopies::files_hash(root, &maps.join("Both")).unwrap())] {
            assert_eq!(mapcopies::mounts(root, &maps, &battle), whole, "{:?}", battle);
        }
        assert_eq!(mapcopies::picked(root, &maps, "Both"), Some(ours.clone()));
        assert_eq!(mapcopies::picked(root, &maps, "Theirs"), None, "not shared with the network or a lobby");
        assert_eq!(off_has_in(root, "maps", &maps, &["theirs".into(), "nowhere".into(), "..".into()]), ["theirs"]);
        // the vault's records of maps in it stay while it is off; nothing of it is offered an update or taken as here
        let item = |id: i64, f: &str| json!({ "id": id, "folder": f, "name": f, "status": "approved", "content": "0".repeat(64), "sha256": "s", "bytes": 1 });
        vaultupdates::record_map_install(root, "Theirs", &item(1, "Theirs"));
        let list = json!({ "maps": [item(2, "Theirs")] });
        assert!(vaultupdates::map_updates_in(root, &maps, &list).unwrap().is_empty());
        assert!(vaultupdates::map_record(root).contains_key("Theirs"));
        switch(root, "maps", json!(true));
        assert_eq!(vaultupdates::map_updates_in(root, &maps, &list).unwrap().len(), 1);
        assert_eq!(mapcopies::mounts(root, &maps, &lobby("Both")).unwrap(), vec![(maps.join("Theirs"), "/maps/Theirs".to_string()), (own, "/maps".to_string())]);
        assert!(mapcopies::picked(root, &maps, "Theirs").is_some());
        assert_eq!(all(&maps), before);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn copied_and_the_shared_one_as_it_was() {
        let (b, mods, maps) = scratch("copy");
        let root = &b.root;
        let hash = |d: &Path| modcopies::content(root, d, true);
        // the launcher's own earlier download, one changed since, one of the player's, and a second folder of the first's uid
        let vault = a_mod(&mods, "Vault", "v", "1", "as given");
        let changed = a_mod(&mods, "Changed", "c", "1", "x");
        for (f, u, d) in [("Vault", "v", &vault), ("Changed", "c", &changed)] {
            vaultmods::record_install(root, f, json!({ "uid": u, "version": "1", "content": hash(d) }));
        }
        fs::write(changed.join("hook").join("a.lua"), "changed since").unwrap();
        a_mod(&mods, "Mine", "m", "1", "x");
        a_mod(&mods, "Vault old", "v", "0", "x");
        a_mod(&mods, "Taken", "t", "1", "x");
        a_mod(&modcopies::own_dir(&mods), "Taken", "another", "1", "x");
        fs::create_dir_all(mods.join("Not a mod")).unwrap();
        let before = all(&mods);
        let l = lone_mods(root, &mods);
        assert_eq!(l.iter().map(|x| (x.id.as_str(), x.launchers)).collect::<Vec<_>>(), [("c", true), ("m", false), ("t", false), ("v", true)]);
        let get = |id: &str| l.iter().find(|x| x.id == id).unwrap();
        for id in ["v", "c", "m"] {
            copy_mod(root, get(id)).unwrap();
        }
        assert!(copy_mod(root, get("v")).unwrap_err().contains("already"));
        assert!(copy_mod(root, get("t")).unwrap_err().contains("a folder named Taken already"));
        assert_eq!(all(&mods), before);
        let own = modcopies::own_dir(&mods);
        assert_eq!(hash(&own.join("Vault")), hash(&vault));
        let rec = vaultmods::record_entries(root);
        assert!(rec.contains_key("reforged:Vault") && !rec.contains_key("reforged:Changed") && !rec.contains_key("reforged:Mine"));
        assert_eq!(lone_mods(root, &mods).iter().map(|x| x.id.clone()).collect::<Vec<_>>(), ["t"]);
        assert!(!own.with_file_name("mods-copy-partial").exists() && !own.with_file_name("mods-removed").exists());
        // maps: not those every player has, not the generator's
        let game = root.join("game");
        a_map(&game, "SCMP_001", "g");
        let given = a_map(&maps, "Isle.v0001", "as given");
        vaultupdates::record_map_install(root, "Isle.v0001", &json!({ "id": 4, "folder": "Isle.v0001", "content": hash(&given), "sha256": "s" }));
        a_map(&maps, "Mine", "m");
        a_map(&maps, "scmp_001", "a copy of the game's");
        a_map(&maps, "neroxis_map_generator_1.23.0_aaaaaaaaaayds_aqeaf7ya", "g");
        fs::create_dir_all(maps.join("Empty")).unwrap();
        let before = all(&maps);
        let l = lone_maps(root, &maps, &[game]);
        assert_eq!(l.iter().map(|x| (x.id.as_str(), x.launchers)).collect::<Vec<_>>(), [("Isle.v0001", true), ("Mine", false)]);
        for x in &l {
            copy_map(root, &maps, x, &[]).unwrap();
        }
        assert!(copy_map(root, &maps, &l[0], &[]).unwrap_err().contains("already"));
        assert_eq!(all(&maps), before);
        assert_eq!(vaultupdates::map_record(root)["reforged:Isle.v0001"]["id"], 4);
        assert!(!vaultupdates::map_record(root).contains_key("reforged:Mine"));
        assert_eq!(mapcopies::picked(root, &maps, "Mine"), Some(mapcopies::own_dir(&maps).join("Mine")), "the copy is the one used now");
        let _ = fs::remove_dir_all(root);
    }

    // What the player put in our folder himself, or changed there, is never deleted for good
    #[test]
    fn removed_by_hand_made_is_kept() {
        let (b, mods, maps) = scratch("remove");
        let root = &b.root;
        let own = modcopies::own_dir(&mods);
        let removed = own.with_file_name("mods-removed");
        let a = a_mod(&own, "A", "a", "1", "given");
        vaultmods::record_install(root, "reforged:A", json!({ "uid": "a", "version": "1", "content": modcopies::content(root, &a, true) }));
        vaultmods::take_out(root, &mods, "reforged:A").unwrap();
        assert!(!a.exists() && !removed.exists(), "the vault's own: it can be had again");
        a_mod(&own, "A", "a", "1", "by hand");
        vaultmods::take_out(root, &mods, "reforged:A").unwrap();
        assert_eq!((a.exists(), fs::read_dir(&removed).unwrap().count()), (false, 1));
        a_mod(&mods, "S", "s", "1", "shared");
        assert!(vaultmods::take_out(root, &mods, "S").unwrap_err().contains("leaves it alone"));
        assert!(mods.join("S").is_dir());
        let m = a_map(&mapcopies::own_dir(&maps), "M", "given");
        let item = json!({ "id": 1, "folder": "M", "content": modcopies::content(root, &m, true), "sha256": "s" });
        vaultupdates::record_map_install(root, "reforged:M", &item);
        fs::write(m.join("M.scmap"), "his own work").unwrap();
        vaultupdates::remove_map(root, &maps, "reforged:M").unwrap();
        assert!(!m.exists() && !vaultupdates::map_record(root).contains_key("reforged:M"));
        assert_eq!(fs::read_dir(maps.with_file_name("maps-removed")).unwrap().count(), 1);
        a_map(&maps, "M", "given");
        vaultupdates::record_map_install(root, "M", &item);
        fs::write(maps.join("M").join("M.scmap"), "changed since").unwrap();
        assert!(vaultupdates::remove_map(root, &maps, "M").unwrap_err().contains("leaves it alone"));
        assert!(maps.join("M").is_dir());
        let _ = fs::remove_dir_all(root);
    }

    // (TODO 273) In the shared folder only what an earlier launcher put there goes, and only as it came
    #[test]
    fn removed_from_the_shared_folder() {
        let (b, mods, maps) = scratch("shared-remove");
        let root = &b.root;
        let hash = |d: &Path| modcopies::content(root, d, true);
        let link = |at: &Path, to: &Path| std::process::Command::new("cmd").args(["/c", "mklink", "/J"]).arg(at).arg(to).output().unwrap().status.success();
        for f in ["Given", "Given2", "Changed", "Extra", "Theirs"] {
            let d = a_mod(&mods, f, &f.to_lowercase(), "1", "as given");
            if f != "Theirs" {
                vaultmods::record_install(root, f, json!({ "uid": f.to_lowercase(), "version": "1", "content": hash(&d) }));
            }
        }
        fs::write(mods.join("Changed").join("hook").join("a.lua"), "AS GIVEN").unwrap();
        fs::write(mods.join("Extra").join("notes.txt"), "his").unwrap();
        let linked = a_mod(&root.join("place"), "Linked", "linked", "1", "x");
        assert!(link(&mods.join("Linked"), &linked));
        vaultmods::record_install(root, "Linked", json!({ "uid": "linked", "version": "1", "content": hash(&linked) }));
        vaultmods::record_install(root, "Gone", json!({ "uid": "gone", "version": "1", "content": "0".repeat(64) }));
        vaultmods::record_install(root, "Old", json!({ "uid": "old", "version": "1" }));
        a_mod(&mods, "Old", "old", "1", "a record without a hash");
        for f in ["Given.v0001", "Adopted", "Changed", "Theirs"] {
            let d = a_map(&maps, f, "as given");
            if f != "Theirs" {
                vaultupdates::record_map_install(root, f, &json!({ "id": 1, "folder": f, "content": hash(&d), "sha256": "s" }));
            }
        }
        fs::write(maps.join("Changed").join("Changed.scmap"), "AS GIVEN").unwrap();
        // (its files are the vault's, but nobody knows who put them there)
        let rf = root.join("launcher").join("state").join("vault-maps.json");
        let mut rec: Value = serde_json::from_str(&fs::read_to_string(&rf).unwrap()).unwrap();
        rec["Adopted"]["adopted"] = json!(true);
        fs::write(&rf, rec.to_string()).unwrap();
        assert_eq!(removable_in(root, "mods", &mods), ["Given", "Given2"]);
        assert_eq!(removable_in(root, "maps", &maps), ["Given.v0001"]);
        for k in ["mods", "maps"] {
            switch(root, k, json!(false));
        }
        assert!(removable_in(root, "mods", &mods).is_empty() && removable_in(root, "maps", &maps).is_empty(), "switched off: nothing of it is offered");
        assert!(vaultmods::take_out(root, &mods, "Given").is_err() && vaultupdates::remove_map(root, &maps, "Given.v0001").is_err());
        for k in ["mods", "maps"] {
            switch(root, k, json!(true));
        }
        // all the others stay as they are, by every way there is
        let but = |l: Vec<(PathBuf, Vec<u8>, std::time::SystemTime)>| l.into_iter().filter(|x| !x.0.to_string_lossy().contains("Given")).collect::<Vec<_>>();
        let before = (but(all(&mods)), but(all(&maps)));
        for f in ["Changed", "Extra", "Theirs", "Linked", "Gone", "Old", "..", "", "../maps"] {
            assert!(vaultmods::take_out(root, &mods, f).is_err(), "{}", f);
            assert!(crate::extras::remove_mod(&b, &mods, &f.to_lowercase()).is_err(), "{}", f);
        }
        for f in ["Changed", "Adopted", "Theirs", "..", ""] {
            assert!(vaultupdates::remove_map(root, &maps, f).is_err(), "{}", f);
        }
        // the vault's Remove deletes, the Installed tab's keeps it in mods-removed, a map is deleted: as in 0.23.19
        let removed = mods.with_file_name("mods-removed");
        vaultmods::take_out(root, &mods, "Given").unwrap();
        assert!(!mods.join("Given").exists() && !removed.exists());
        crate::extras::remove_mod(&b, &mods, "given2").unwrap();
        assert!(!mods.join("Given2").exists());
        assert_eq!(fs::read_dir(&removed).unwrap().count(), 1);
        vaultupdates::remove_map(root, &maps, "Given.v0001").unwrap();
        assert!(!maps.join("Given.v0001").exists() && !maps.with_file_name("maps-removed").exists());
        assert!(!vaultmods::record_entries(root).keys().any(|k| k.starts_with("Given")) && !vaultupdates::map_record(root).contains_key("Given.v0001"));
        assert!((but(all(&mods)), but(all(&maps))) == before);
        // in both folders: ours goes first, the shared one only when it is asked for again
        let d = a_mod(&mods, "Both", "both", "1", "x");
        vaultmods::record_install(root, "Both", json!({ "uid": "both", "version": "1", "content": hash(&d) }));
        let ours = a_mod(&modcopies::own_dir(&mods), "Both", "both", "1", "x");
        crate::extras::remove_mod(&b, &mods, "both").unwrap();
        assert!(!ours.exists() && d.exists());
        crate::extras::remove_mod(&b, &mods, "both").unwrap();
        assert!(!d.exists() && linked.join("mod_info.lua").is_file());
        let _ = fs::remove_dir(mods.join("Linked"));
        let _ = fs::remove_dir_all(root);
    }

    // A mod dropped on the window goes in our folder; one there already is not written over
    #[test]
    fn a_dropped_mod_goes_in_our_folder() {
        let (b, mods, _) = scratch("drop");
        let root = &b.root;
        let src = a_mod(&root.join("Загрузки"), "New Mod", "n", "1", "x");
        let put = |p: &Path| crate::extras::install_mod(root, &p.display().to_string());
        assert_eq!(put(&src).unwrap()["folder"], "New Mod");
        let own = modcopies::own_dir(&mods);
        assert!(own.join("New Mod").join("hook").join("a.lua").is_file());
        assert_eq!(fs::read_dir(&mods).unwrap().count(), 0, "nothing in the shared one");
        assert!(put(&src).unwrap_err().contains("a folder named New Mod already"));
        assert!(put(&a_mod(&root.join("d2"), "Other name", "n", "2", "x")).unwrap_err().contains("in another folder"));
        let zip = root.join("Flat.zip");
        fs::write(&zip, crate::communityvault::tests::zip(&[("mod_info.lua", b"name = \"F\"\nuid = \"f\"\nversion = 1\n"), ("hook/a.lua", b"x")])).unwrap();
        assert_eq!(put(&zip).unwrap()["folder"], "Flat");
        let zip = root.join("deep.zip");
        fs::write(&zip, crate::communityvault::tests::zip(&[("Deep/mod_info.lua", b"name = \"D\"\nuid = \"d\"\nversion = 1\n"), ("Deep/hook/a.lua", b"x")])).unwrap();
        assert_eq!(put(&zip).unwrap()["folder"], "Deep");
        let zip = root.join("no-uid.zip");
        fs::write(&zip, crate::communityvault::tests::zip(&[("X/mod_info.lua", b"name = \"D\"\n")])).unwrap();
        assert!(put(&zip).unwrap_err().contains("no uid"));
        assert_eq!(uids(&b), ["d", "f", "n"]);
        assert!(!own.with_file_name("mods-install-partial").exists());
        // the mod that is in the shared folder too: ours goes beside it
        let theirs = a_mod(&mods, "Else", "e", "1", "theirs");
        put(&a_mod(&root.join("d3"), "Else", "e", "1", "new")).unwrap();
        assert_eq!(fs::read_to_string(theirs.join("hook").join("a.lua")).unwrap(), "theirs");
        let _ = fs::remove_dir_all(root);
    }

    // Our maps folder is put in order as the shared one was; that one is only read
    #[test]
    fn maps_put_there_by_hand() {
        let (b, _, maps) = scratch("tidy");
        let (root, own) = (&b.root, mapcopies::own_dir(&maps));
        let (game, cache) = (root.join("game"), root.join("launcher").join("cache"));
        let text = |f: &str| format!("ScenarioInfo = {{ name = 'x', type = 'skirmish', map = '/maps/{}/{}.scmap' }}\n", f, f);
        let zip = |at: &Path, f: &str| {
            fs::create_dir_all(at).unwrap();
            fs::write(at.join(format!("{}.zip", f)), crate::communityvault::tests::zip(&[(&format!("{}/{}_scenario.lua", f, f), text(f).as_bytes()), (&format!("{}/{}.scmap", f, f), b"m")])).unwrap();
        };
        zip(&own, "OwnZip");
        a_map(&own.join("Outer"), "Deep", "d");
        zip(&maps, "SharedZip");
        a_map(&maps.join("Outer2"), "Deep2", "d");
        // (one of the vault's whose folder has another name than its files say: left, or its record would point nowhere)
        fs::rename(a_map(&own, "Said", "s"), own.join("Kept")).unwrap();
        vaultupdates::record_map_install(root, "reforged:Kept", &json!({ "id": 1 }));
        let before = all(&maps);
        let t = mapcopies::tidy_own(root, &maps, &game, &cache);
        assert_eq!((t.notes.len(), t.problems.len()), (2, 0), "{:?} {:?}", t.notes, t.problems);
        let shared = || crate::mapfix::tidy_shared(&maps, &own, &cache.join("map-zips.json"), &cache.join("map-unpack"));
        let t = shared();
        assert_eq!((t.notes.len(), t.problems.len()), (1, 1), "{:?} {:?}", t.notes, t.problems);
        for f in ["OwnZip", "Deep", "SharedZip", "Kept"] {
            assert!(own.join(f).is_dir(), "{}", f);
        }
        assert_eq!(all(&maps), before, "nothing in the shared folder changed");
        // deleted from ours by the player: the zip is not unpacked again
        fs::remove_dir_all(own.join("SharedZip")).unwrap();
        assert!(shared().notes.is_empty() && !own.join("SharedZip").exists());
        let _ = fs::remove_dir_all(root);
    }

    // (review) A map made from another names that one's folder: it keeps its own name in ours too, and comes with the other
    #[test]
    fn a_map_made_from_another() {
        let (b, _, maps) = scratch("edit");
        let (root, own) = (&b.root, mapcopies::own_dir(&maps));
        let (game, cache) = (root.join("game"), root.join("launcher").join("cache"));
        let edit = |at: &Path| {
            let d = a_map(at, "Isle", "edited");
            fs::rename(&d, at.join("Isle_edit")).unwrap();
            at.join("Isle_edit")
        };
        let ours = || dirs_in(&own).iter().map(|p| name_of(p)).collect::<Vec<_>>();
        edit(&maps);
        a_map(&maps, "Isle", "original");
        let before = all(&maps);
        let l = lone_maps(root, &maps, &[]);
        copy_map(root, &maps, l.iter().find(|x| x.id == "Isle_edit").unwrap(), &[]).unwrap();
        assert_eq!(ours(), ["Isle", "Isle_edit"]);
        assert!(mapcopies::tidy_own(root, &maps, &game, &cache).notes.is_empty());
        assert_eq!(ours(), ["Isle", "Isle_edit"]);
        assert!(lone_maps(root, &maps, &[]).is_empty());
        switch(root, "maps", json!(false));
        let body = |f: &str| fs::read_to_string(mapcopies::picked(root, &maps, f).unwrap().join("Isle.scmap")).unwrap();
        assert_eq!((body("Isle").as_str(), body("Isle_edit").as_str()), ("original", "edited"));
        // by hand, by a zip, a folder too deep: its own name while the shared folder has the other, on or off
        let hands = |deep: &str| {
            fs::remove_dir_all(&own).unwrap();
            edit(&own.join(deep));
            assert_eq!(mapcopies::tidy_own(root, &maps, &game, &cache).problems.len(), 0);
            ours()
        };
        assert_eq!(hands(""), ["Isle_edit"]);
        assert_eq!(hands("Outer"), ["Isle_edit"]);
        fs::remove_dir_all(&own).unwrap();
        fs::create_dir_all(&own).unwrap();
        let text = "ScenarioInfo = { name = 'x', type = 'skirmish', map = '/maps/Isle/Isle.scmap' }\n";
        fs::write(own.join("e.zip"), crate::communityvault::tests::zip(&[("Isle_edit/Isle_scenario.lua", text.as_bytes()), ("Isle_edit/Isle.scmap", b"edited")])).unwrap();
        fs::write(own.join("Isle (1).zip"), crate::communityvault::tests::zip(&[("Isle_scenario.lua", text.as_bytes()), ("Isle.scmap", b"newer")])).unwrap();
        mapcopies::tidy_own(root, &maps, &game, &cache);
        assert_eq!(ours(), ["Isle", "Isle_edit"], "files at a zip's top: the map they name");
        assert_eq!(all(&maps), before);
        // the other isn't anywhere: named back, as ever
        fs::remove_dir_all(maps.join("Isle")).unwrap();
        assert_eq!(hands(""), ["Isle"]);
        let _ = fs::remove_dir_all(root);
    }

    // (review) A map the player puts in our folder himself is the one used; what the launcher puts there for a lobby is not
    #[test]
    fn a_map_put_in_ours_by_hand_is_used() {
        let (b, _, maps) = scratch("hand");
        let (root, own) = (&b.root, mapcopies::own_dir(&maps));
        let used = |f: &str| mapcopies::picked(root, &maps, f).unwrap().starts_with(&own);
        for f in ["Before", "Lobby", "Hand", "Older"] {
            a_map(&maps, f, "shared");
        }
        a_map(&own, "Before", "there before this launcher");
        mapcopies::list_put(root, &maps);
        a_map(&own, "Hand", "newer");
        mapcopies::list_put(root, &maps);
        assert!(!used("Before") && used("Hand"));
        assert!(mapcopies::twice(root, &maps).iter().find(|t| t.folder == "Hand").unwrap().use_ours);
        mapcopies::put(root, &maps, &a_map(&root.join("in"), "Lobby", "the host's"), "").unwrap();
        assert!(!used("Lobby"));
        // (an older launcher ran since: only the vault's record has it)
        let d = a_map(&own, "Older", "the vault's");
        vaultupdates::record_map_install(root, "reforged:Older", &json!({ "id": 1, "content": modcopies::content(root, &d, true) }));
        assert!(!used("Older"));
        // his own files in place of the lobby's; and his choice goes before all of it
        fs::write(own.join("Lobby").join("Lobby.scmap"), "his own work").unwrap();
        assert!(used("Lobby"));
        mapcopies::choose(root, "Hand", false).unwrap();
        assert!(!used("Hand"));
        // (and the start finds it)
        assert!(mapcopies::mounts(root, &maps, &mapcopies::Battle::Own).unwrap().iter().any(|m| m.1 == "/maps/Lobby" && m.0.starts_with(&own)));
        let _ = fs::remove_dir_all(root);
    }

    // (review) What a switch off changes besides: another copy used, generated maps not listed; and the very copy a file was played with
    #[test]
    fn what_else_a_switch_changes() {
        let (b, mods, maps) = scratch("swap");
        let root = &b.root;
        let (own_mods, own_maps) = (modcopies::own_dir(&mods), mapcopies::own_dir(&maps));
        for (f, theirs, ours) in [("Newer", "2", "1"), ("Older", "1", "2")] {
            a_mod(&mods, f, f, theirs, "x");
            a_mod(&own_mods, f, f, ours, "x");
        }
        assert_eq!((lone_mods(root, &mods).len(), swapped_mods(root)), (0, 1));
        a_map(&maps, "Isle", "theirs");
        a_map(&maps, "Same", "same");
        a_map(&own_maps, "Isle", "ours");
        a_map(&own_maps, "Same", "same");
        let g = "neroxis_map_generator_1.23.0_aaaaaaaaaayds_aqeaf7ya";
        a_map(&maps, g, "g");
        mapcopies::list_put(root, &maps);
        assert_eq!((lone_maps(root, &maps, &[]).len(), swapped_maps(root, &maps, &[]), lone_generated(root, &maps)), (0, 1, 1));
        // (a folder of ours without a map in it doesn't stand for the shared one)
        a_map(&maps, "Hollow", "x");
        fs::create_dir_all(own_maps.join("Hollow")).unwrap();
        assert_eq!((lone_maps(root, &maps, &[]).len(), swapped_maps(root, &maps, &[])), (1, 1));
        switch(root, "mods", json!(false));
        switch(root, "maps", json!(false));
        assert_eq!(uids(&b).len(), 2);
        let h = |d: &Path| format!("Isle|{}", mapcopies::files_hash(root, &d.join("Isle")).unwrap());
        assert_eq!(off_has_in(root, "maps", &maps, &[h(&maps), h(&own_maps)]), [h(&maps)]);
        assert_eq!(off_has(root, "mods", &["Newer|2".into(), "Newer|1".into(), "Newer".into()]), ["Newer|2"]);
        let _ = fs::remove_dir_all(root);
    }

    // (review) A mod's zip with Cyrillic names in it
    #[test]
    fn a_dropped_zip_with_cyrillic_names() {
        let (b, mods, _) = scratch("cyr");
        let zip = b.root.join("м.zip");
        fs::write(&zip, crate::communityvault::tests::zip(&[("Мод/mod_info.lua", b"name = \"F\"\nuid = \"f\"\nversion = 1\n"), ("Мод/hook/файл.lua", b"x")])).unwrap();
        let put = crate::extras::install_mod(&b.root, &zip.display().to_string());
        println!("{:?}", put);
        assert_eq!(fs::read_dir(modcopies::own_dir(&mods)).unwrap().count(), 1, "{:?}", put);
        let _ = fs::remove_dir_all(&b.root);
    }

    // The player made one folder a link to another place (another drive, say), and thousands of maps
    #[test]
    fn links_and_many() {
        let (b, mods, maps) = scratch("links");
        let root = &b.root;
        let real = root.join("elsewhere");
        fs::create_dir_all(&real).unwrap();
        let link = |at: &Path, to: &Path| std::process::Command::new("cmd").args(["/c", "mklink", "/J"]).arg(at).arg(to).output().unwrap().status.success();
        assert!(link(&modcopies::own_dir(&mods), &real));
        made_dir(&modcopies::own_dir(&mods)).unwrap();
        let theirs = a_mod(&root.join("place"), "Linked", "l", "1", "x");
        assert!(link(&mods.join("Linked"), &theirs));
        copy_mod(root, &lone_mods(root, &mods)[0]).unwrap();
        assert!(real.join("Linked").join("mod_info.lua").is_file() && theirs.is_dir());
        // taking the copy out touches neither the link nor what it leads to
        vaultmods::take_out(root, &mods, "reforged:Linked").unwrap();
        assert!(theirs.join("mod_info.lua").is_file() && mods.join("Linked").join("mod_info.lua").is_file());
        for i in 0..2000 {
            a_map(&maps, &format!("Map{:04}", i), "m");
        }
        let t = std::time::Instant::now();
        assert_eq!(lone_maps(root, &maps, &[]).len(), 2000);
        assert!(t.elapsed().as_secs() < 20, "{:?}", t.elapsed());
        switch(root, "maps", json!(false));
        assert!(mapcopies::in_use(root, &maps).is_empty() && mapcopies::twice(root, &maps).is_empty());
        let _ = fs::remove_dir(modcopies::own_dir(&mods));
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn our_folders_made_and_a_copy_for_the_vault() {
        let (b, mods, _) = scratch("made");
        let root = &b.root;
        let own = own_dir(root, "mods").unwrap();
        assert_eq!(own, modcopies::own_dir(&mods));
        made_dir(&own).unwrap();
        made_dir(&own).unwrap();
        assert!(own.is_dir());
        // a file where the folder should be: an error to log, no panic, and the file stays
        fs::write(root.join("file"), "x").unwrap();
        assert!(made_dir(&root.join("file")).is_err() && made_dir(&root.join("file").join("in")).is_err());
        assert!(root.join("file").is_file());
        let mine = a_mod(&mods, "Mine", "m", "1", "x");
        let before = all(&mods);
        let sent = to_send(root, &mine, "terms").unwrap();
        assert_eq!((sent.file_name().unwrap().to_str().unwrap(), fs::read_to_string(sent.join("LICENSE-REFORGED.txt")).unwrap().as_str()), ("Mine", "terms"));
        assert!(sent.join("hook").join("a.lua").is_file() && all(&mods) == before);
        let _ = fs::remove_dir_all(root);
    }
}
