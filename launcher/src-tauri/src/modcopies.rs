//! (TODO 245) The launcher's own mods folder, "mods-reforged", beside the player's "mods", which other game clients use too.
//! What the vault or a lobby gives goes there; the player's own folder is only read. So a mod may be here twice, with the
//! same uid or in a folder of the same name, and with other files: for each start the launcher picks one copy of each mod and
//! names the picked folders in play/paths.lua, which the game's init file runs.
//!   an online battle   the lobby's exact copy, by its content hash when the lobby gives one; else one of its version, and the
//!                      game's own check at the start decides (it compares only the kinds of files that count; the hash
//!                      covers a readme or a Thumbs.db too). No copy of that version: refused, with the mod's name
//!   a replay, a save   the copy nearest to what the file names
//!   any other start    the copy the player chose (Mod Vault, Installed), else the newer one, Reforged's own when they are equal
//! The hash is the vault's own (SHA-256 of each file's name and bytes), kept in launcher/cache/mod-content.json while the
//! folder's files keep their sizes and dates.
use crate::{str_of, App, Base};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

pub(crate) const OWN: &str = "mods-reforged";

/// Our mods folder, its record and the folders beside it ("mods-vault-partial", "mods-vault-new") are changed by one at a time.
/// Taken after communityvault's FETCH, never before it
static PLACE: Mutex<()> = Mutex::new(());
pub(crate) fn placing() -> std::sync::MutexGuard<'static, ()> {
    PLACE.lock().unwrap_or_else(|e| e.into_inner())
}

/// Our folder beside the player's mods folder (the same drive, so a copy goes in place in one rename)
pub(crate) fn own_dir(mods: &Path) -> PathBuf {
    mods.parent().unwrap_or(mods).join(OWN)
}

pub(crate) fn own_folder(root: &Path) -> Result<PathBuf, String> {
    crate::player_mods_folder(root).map(|m| own_dir(&m))
}

/// Our folder has a mod with this uid, in whatever folder
pub(crate) fn own_has(mods: &Path, uid: &str) -> bool {
    let own = own_dir(mods);
    folders_in(&own).iter().any(|p| crate::vaultmods::installed(&own, &p.file_name().unwrap_or_default().to_string_lossy()).map_or(false, |x| x.0 == uid))
}

// ---- the content hash ----

/// The folder's files (as "<folder>/<path>", in the vault's order), and a stamp of their names, sizes and dates
fn files_of(dir: &Path) -> Result<(Vec<(String, PathBuf, u64)>, String), String> {
    let top = dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let mut out = Vec::new();
    let mut stamp = Sha256::new();
    let mut stack = vec![dir.to_path_buf()];
    let mut dates = HashMap::new();
    while let Some(d) = stack.pop() {
        for e in fs::read_dir(&d).map_err(|e| format!("{}: {}", d.display(), e))?.flatten() {
            let p = e.path();
            let m = fs::metadata(&p).map_err(|e| format!("{}: {}", p.display(), e))?;
            if m.is_dir() {
                stack.push(p);
            } else {
                let rel = p.strip_prefix(dir).map_err(|e| e.to_string())?.to_string_lossy().replace('\\', "/");
                let at = m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |t| t.as_nanos());
                let name = format!("{}/{}", top, rel);
                dates.insert(name.clone(), at);
                out.push((name, p, m.len()));
            }
        }
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    for (n, _, len) in &out {
        stamp.update(format!("{}|{}|{}\n", n, len, dates[n]).as_bytes());
    }
    Ok((out, sc64_online::api::hex(&stamp.finalize())))
}

static KEPT: Mutex<()> = Mutex::new(());

fn kept_file(root: &Path, name: &str) -> PathBuf {
    root.join("launcher").join("cache").join(name)
}

fn kept(root: &Path, name: &str) -> serde_json::Map<String, Value> {
    fs::read_to_string(kept_file(root, name)).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()).and_then(|v| v.as_object().cloned()).unwrap_or_default()
}

/// The hash of the files in `dir` as they are now; `read`: worked out when it isn't kept (else None then)
pub(crate) fn content(root: &Path, dir: &Path, read: bool) -> Option<String> {
    let (files, stamp) = files_of(dir).ok()?;
    hash_kept(root, "mod-content.json", dir, files, stamp, read)
}

/// (TODO 253, a map) The hash of only the files the game compares at an online start (ui/user/identity.cpp kContentExts), by their
/// path in the folder in small letters, as the game sees them: two copies with different ones can't start together
pub(crate) fn battle_hash(root: &Path, dir: &Path) -> Option<String> {
    let (files, stamp) = files_of(dir).ok()?;
    let top = dir.file_name()?.to_string_lossy().len() + 1;
    let mut l: Vec<_> = files.into_iter().map(|(n, p, len)| (n[top..].to_lowercase(), p, len))
        .filter(|(n, _, _)| [".lua", ".bp", ".scm", ".sca", ".scmap"].iter().any(|e| n.ends_with(e))).collect();
    l.sort_by(|a, b| a.0.cmp(&b.0));
    if l.is_empty() { None } else { hash_kept(root, "map-files.json", dir, l, stamp, true) }
}

fn hash_kept(root: &Path, file: &str, dir: &Path, files: Vec<(String, PathBuf, u64)>, stamp: String, read: bool) -> Option<String> {
    let key = dir.display().to_string();
    // (one at a time: two calls for the same large mod would both read it)
    let _one = read.then(|| KEPT.lock().unwrap_or_else(|e| e.into_inner()));
    if let Some(e) = kept(root, file).get(&key) {
        if str_of(e, "stamp") == stamp {
            return Some(str_of(e, "content").to_string());
        }
    }
    if !read {
        return None;
    }
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 256 * 1024];
    for (name, p, len) in &files {
        h.update(name.as_bytes());
        h.update([0u8]);
        h.update(len.to_le_bytes());
        let mut f = fs::File::open(p).ok()?;
        loop {
            match f.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => h.update(&buf[..n]),
                Err(_) => return None,
            }
        }
    }
    let hash = sc64_online::api::hex(&h.finalize());
    let mut k = kept(root, file);
    k.retain(|p, _| Path::new(p).is_dir());
    k.insert(key, json!({ "stamp": stamp, "content": hash }));
    if let Some(d) = kept_file(root, file).parent() {
        let _ = fs::create_dir_all(d);
    }
    let _ = fs::write(kept_file(root, file), Value::Object(k).to_string());
    Some(hash)
}

/// The kept hashes of this folder go: other files were put there. Their sizes and dates can be the same (tar.exe restores the zip's
/// dates, and the vault's map zips have one made-up date for all files), so the stamp alone doesn't tell
pub(crate) fn forget_hashes(root: &Path, dir: &Path) {
    let _one = KEPT.lock().unwrap_or_else(|e| e.into_inner());
    // (a lobby may name the folder in other capitals: a second key for the same one)
    let key = dir.display().to_string().to_lowercase();
    for name in ["mod-content.json", "map-files.json"] {
        let mut k = kept(root, name);
        let n = k.len();
        k.retain(|p, _| p.to_lowercase() != key);
        if k.len() != n {
            let _ = fs::write(kept_file(root, name), Value::Object(k).to_string());
        }
    }
}

// ---- the copies of a mod, and the one that is wanted ----

/// Two versions are the same (a replay keeps numbers as 32-bit ones: 1.1 comes back as 1.10000002384)
pub(crate) fn same_version(a: &str, b: &str) -> bool {
    a == b || matches!((a.parse::<f32>(), b.parse::<f32>()), (Ok(x), Ok(y)) if x == y)
}

/// A mod a battle, replay or save names
#[derive(Debug, Clone, Default)]
pub(crate) struct Want {
    pub uid: String,
    pub name: String,
    pub version: String,
    pub content: String,
}

/// The sim mods of a lobby's setup ([{ uid, info, version, content or files }]: the hash of the host's files, "content" for a copy
/// the vault gave, "files" for any other, which launchers up to 0.23.18 pass over; app.js lobbyHash) or a replay's head ([{ uid, name, version, content }])
pub(crate) fn wants(list: &Value) -> Vec<Want> {
    list.as_array().into_iter().flatten()
        .filter(|m| m["ui_only"] != json!(true) && m["info"]["ui_only"] != json!(true) && !str_of(m, "uid").is_empty())
        .map(|m| {
            let either = |k: &str| if m[k].is_null() { &m["info"][k] } else { &m[k] };
            let name = either("name").as_str().unwrap_or("").to_string();
            Want { uid: str_of(m, "uid").to_string(), name: if name.is_empty() { str_of(m, "uid").to_string() } else { name },
                   version: crate::vaultmods::version_text(Some(either("version"))), content: ["content", "files"].iter().find_map(|k| m[*k].as_str()).or(m["info"]["content"].as_str()).unwrap_or("").to_ascii_lowercase() }
        })
        .collect()
}

fn copies(m: &Value) -> Vec<Value> {
    m["copies"].as_array().cloned().unwrap_or_default()
}

fn path_of(c: &Value) -> PathBuf {
    PathBuf::from(str_of(c, "path"))
}

/// The copy (of an entry of the mods list) that is exactly the one wanted. Err: why none is, for the player
fn exact(root: &Path, m: &Value, w: &Want) -> Result<PathBuf, String> {
    let all = copies(m);
    let version = |c: &&Value| w.version.is_empty() || same_version(str_of(c, "version"), &w.version);
    if !w.content.is_empty() {
        if let Some(c) = all.iter().find(|c| content(root, &path_of(c), true).as_deref() == Some(w.content.as_str())) {
            return Ok(path_of(c));
        }
    } else if let Some(c) = all.iter().find(version) {
        return Ok(path_of(c));
    }
    let mut have: Vec<&str> = all.iter().map(|c| str_of(c, "version")).collect();
    have.dedup();
    let have = have.join(", ");
    Err(if all.iter().any(|c| version(&c)) {
        format!("the mod \"{}\" differs from the host's (both version {})", w.name, w.version)
    } else {
        format!("the mod \"{}\" is version {} here and version {} in this lobby", w.name, have, w.version)
    })
}

/// The copy a lobby's battle starts with: the exact one, else one of the same version. Before that the page has offered the
/// host's when the vault has it (app.js lobbyModDiffs); when it doesn't, two friends who put the same mod in by hand may differ by
/// a stray file only. The player's own first: the host's isn't the vault's then, so he has likely put it in by hand too
fn for_battle(root: &Path, m: &Value, w: &Want) -> Result<PathBuf, String> {
    exact(root, m, w).or_else(|e| copies(m).iter().rev().find(|c| w.version.is_empty() || same_version(str_of(c, "version"), &w.version)).map(path_of).ok_or(e))
}

/// The copy nearest to the one wanted: the same files, else the same version, else the one in use
fn nearest(root: &Path, m: &Value, w: &Want) -> PathBuf {
    let all = copies(m);
    let same = |c: &&Value| !w.content.is_empty() && content(root, &path_of(c), true).as_deref() == Some(w.content.as_str());
    all.iter().find(same).or_else(|| all.iter().find(|c| same_version(str_of(c, "version"), &w.version))).map(path_of).unwrap_or_else(|| PathBuf::from(str_of(m, "folder")))
}

/// What a replay or saved game was played with
pub(crate) fn of_file(file: &Path) -> Vec<Want> {
    let mut head = Vec::new();
    match fs::File::open(file).map(|f| f.take(1024 * 1024).read_to_end(&mut head)) {
        Ok(Ok(_)) => sc64_replay::mods_of(&head).map(|l| wants(&json!(l))).unwrap_or_default(),
        _ => Vec::new(),
    }
}

/// What a start is to find: a lobby's mods (all of them, exactly), or a file's (as near as they are here)
pub(crate) enum Battle {
    Lobby(Vec<Want>),
    File(Vec<Want>),
    Own,
}

fn lower_name(p: &Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default()
}

fn folders_in(dir: &Path) -> Vec<PathBuf> {
    let mut l: Vec<PathBuf> = fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
    l.sort();
    l
}

/// The mod folders this start finds, one for each folder name and each uid. None: our folder is empty and the player's is
/// mounted whole, as before there was ours. (TODO 268: with the shared folder switched off always a list, empty or not: it takes that
/// folder's place) Err: a sentence for the player
pub(crate) fn mounts(base: &Base, battle: &Battle) -> Result<Option<Vec<PathBuf>>, String> {
    let root = &base.root;
    let Ok(mods) = crate::player_mods_folder_of(base) else { return Ok(None) };
    let own = own_dir(&mods);
    let shared = crate::folders::shared_on(root, "mods"); // (TODO 268)
    let list = crate::player_mods(base);
    let mut first: Vec<(PathBuf, String)> = Vec::new(); // (the battle's mods: folder, name)
    match battle {
        Battle::Lobby(want) => {
            let mut wrong = Vec::new();
            for w in want {
                match list.iter().find(|m| str_of(m, "uid") == w.uid) {
                    None if !crate::folders::off_has(root, "mods", &[w.uid.clone()]).is_empty() => wrong.push(format!("the mod \"{}\" is only in the shared folder, which is switched off (Mod Vault, Installed)", w.name)),
                    None => wrong.push(format!("the mod \"{}\"{} is not here", w.name, if w.version.is_empty() { String::new() } else { format!(" version {}", w.version) })),
                    Some(m) if m["removable"] != json!(true) => {} // (inside the original game's own files)
                    Some(m) => match for_battle(root, m, w) {
                        Ok(p) => first.push((p, w.name.clone())),
                        Err(e) => wrong.push(e),
                    },
                }
            }
            if !wrong.is_empty() {
                return Err(format!("{}.", wrong.join("; ")));
            }
        }
        Battle::File(want) => {
            first.extend(want.iter().filter_map(|w| list.iter().find(|m| str_of(m, "uid") == w.uid && m["removable"] == json!(true)).map(|m| (nearest(root, m, w), w.name.clone()))));
        }
        Battle::Own => first.extend(list.iter().filter(|m| m["enabled"] == json!(true) && m["ui_only"] != json!(true) && m["removable"] == json!(true)).map(|m| (PathBuf::from(str_of(m, "folder")), str_of(m, "name").to_string()))),
    }
    if shared && folders_in(&own).is_empty() {
        return Ok(None);
    }
    let mut at: HashMap<String, String> = HashMap::new(); // (folder name: whose)
    let mut uids: HashSet<String> = HashSet::new();
    let mut out = Vec::new();
    let uid_of = |p: &Path| crate::vaultmods::installed(p.parent().unwrap_or(p), &p.file_name().unwrap_or_default().to_string_lossy()).map(|x| x.0).unwrap_or_default();
    for (p, name) in first {
        if let Some(other) = at.get(&lower_name(&p)) {
            if *other != name && !matches!(battle, Battle::File(_)) {
                return Err(format!("The mods \"{}\" and \"{}\" are both in a folder named {}: only one of them can be on.", other, name, p.file_name().unwrap_or_default().to_string_lossy()));
            }
            continue;
        }
        at.insert(lower_name(&p), name);
        uids.insert(uid_of(&p));
        out.push(p);
    }
    // (then every other folder: those in use before those that aren't, so a second copy never comes in the way)
    let used = list.iter().filter(|m| m["removable"] == json!(true)).map(|m| (m["enabled"] == json!(true), PathBuf::from(str_of(m, "folder"))));
    let mut used: Vec<(bool, PathBuf)> = used.collect();
    used.sort_by_key(|x| !x.0);
    for p in used.into_iter().map(|x| x.1).chain(folders_in(&own)).chain(if shared { folders_in(&mods) } else { Vec::new() }) {
        let uid = uid_of(&p);
        if at.contains_key(&lower_name(&p)) || (!uid.is_empty() && uids.contains(&uid)) {
            continue;
        }
        at.insert(lower_name(&p), String::new());
        uids.insert(uid);
        out.push(p);
    }
    out.sort_by_key(|p| lower_name(p));
    Ok(Some(out))
}

/// Those folders for play/paths.lua. The init file of every game version puts its folders in `path` by table.insert, the
/// player's mods folder as a whole; in its place go the picked ones (older versions, kept for replays, need no change)
pub(crate) fn paths_text(folders: &[PathBuf]) -> String {
    let q = |s: &str| format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\"").replace(['\r', '\n'], ""));
    let list: String = folders.iter().map(|p| format!("        {{ dir = {}, mountpoint = {} }},\n", q(&p.display().to_string()), q(&format!("/mods/{}", p.file_name().unwrap_or_default().to_string_lossy())))).collect();
    format!("-- (TODO 245) The mods this start finds: one copy of each, from {} and, while it is used, from the shared mods folder\ndo\n    local mods = {{\n{}    }}\n    local insert = table.insert\n    \
             table.insert = function(t, a, b)\n        if b ~= nil then return insert(t, a, b) end\n        \
             if type(a) == 'table' and a.mountpoint == '/mods' then\n            for _, m in ipairs(mods) do insert(t, m) end\n            mods = {{}}\n            return\n        end\n        \
             return insert(t, a)\n    end\nend\n", OWN, list)
}

// ---- a copy a lobby's launcher sent ----

/// The lobby's mod that is in a folder of that name on its host's PC
pub(crate) fn in_lobby(setup: &Value, folder: &str) -> Option<Want> {
    let m = setup["mods"].as_array().into_iter().flatten().find(|m| str_of(&m["info"], "location").rsplit('/').next().map_or(false, |f| f.eq_ignore_ascii_case(folder)))?;
    wants(&json!([m])).pop()
}

/// The copy of it on this PC, in either folder: only the lobby's exact one
pub(crate) fn to_share(base: &Base, setup: &Value, folder: &str) -> Option<PathBuf> {
    let w = in_lobby(setup, folder)?;
    let list = crate::player_mods(base);
    let m = list.iter().find(|m| str_of(m, "uid") == w.uid && m["removable"] == json!(true))?;
    exact(&base.root, m, &w).ok().filter(|p| lower_name(p) == folder.to_lowercase())
}

/// The mod unpacked at `new` put in our folder; `want`: checked to be it first. What was there under that folder name, and
/// our other folders of the same mod, go: deleted when it is the same mod as the vault gave it (it can be had again), else
/// (another mod, changed files, a lobby's copy) kept in "mods-removed" beside the player's mods folder. A mod's scripts name
/// its folder ("/mods/<folder>/"), so two mods of one folder name can't both be found by a battle, under whatever names.
/// Gives where the mod is, and what was kept, as a sentence for the player ("" when nothing)
pub(crate) fn put(root: &Path, new: &Path, want: Option<&Want>) -> Result<(PathBuf, String), String> {
    let _one = placing();
    put_in(root, new, want)
}

fn put_in(root: &Path, new: &Path, want: Option<&Want>) -> Result<(PathBuf, String), String> {
    let name = new.file_name().ok_or("it has no folder")?.to_string_lossy().into_owned();
    let (uid, version) = crate::vaultmods::installed(new.parent().unwrap_or(new), &name).ok_or("it has no mod_info.lua")?;
    forget_hashes(root, new); // (the staging folder has the same path each time)
    if let Some(w) = want {
        let fits = if w.content.is_empty() { uid == w.uid && (w.version.is_empty() || same_version(&version, &w.version)) } else { uid == w.uid && content(root, new, true).as_deref() == Some(w.content.as_str()) };
        if !fits {
            return Err("it isn't the lobby's version".into());
        }
    }
    let own = own_folder(root)?;
    fs::create_dir_all(&own).map_err(|e| format!("{}: {}", own.display(), e))?;
    let to = own.join(&name);
    // (each folder that goes: moved out first, put back if the new one can't go in)
    let mut out: Vec<(PathBuf, PathBuf, String)> = Vec::new(); // (from, now at, the sentence; "": deleted at the end)
    let back = |out: &[(PathBuf, PathBuf, String)]| {
        for (from, at, _) in out {
            let _ = sc64_online::place::rename(at, from);
        }
    };
    for old in folders_in(&own) {
        let folder = old.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let is = crate::vaultmods::installed(&own, &folder);
        if lower_name(&old) != name.to_lowercase() && is.as_ref().map(|x| x.0.as_str()) != Some(uid.as_str()) {
            continue;
        }
        let (old_uid, old_version) = is.unwrap_or_default();
        let known = crate::vaultmods::recorded_content(root, &crate::vaultmods::own_key(&folder), &old_uid, &old_version);
        let now = if old_uid == uid { content(root, &old, true) } else { None };
        let goes = now.is_some() && (now == known || now == content(root, new, true));
        let (at, said) = if goes {
            let at = new.with_file_name(format!("{}.old", folder));
            let _ = fs::remove_dir_all(&at);
            (at, String::new())
        } else {
            let aside = own.with_file_name("mods-removed");
            let stamp = crate::stamp();
            let at = (0..).map(|n| aside.join(if n == 0 { format!("{}-{}", folder, stamp) } else { format!("{}-{}-{}", folder, stamp, n) })).find(|p| !p.exists()).unwrap();
            let called = fs::read_to_string(old.join("mod_info.lua")).ok().and_then(|t| crate::mod_info_fields(&t).get("name").and_then(Value::as_str).map(str::to_string)).filter(|n| !n.is_empty()).unwrap_or(folder.clone());
            let said = format!("The mod \"{}\"{} made room for this one in Reforged's mods folder. It is kept: {}", called, if old_version.is_empty() { String::new() } else { format!(" (version {})", old_version) }, at.display());
            (at, said)
        };
        let moved = fs::create_dir_all(at.parent().unwrap_or(&own)).map_err(|e| e.to_string()).and_then(|_| sc64_online::place::rename(&old, &at).map_err(|e| e.to_string()));
        if let Err(e) = moved {
            back(&out);
            return Err(format!("the copy here couldn't be moved (is the game running?): {}", e));
        }
        out.push((old, at, said));
    }
    if let Err(e) = sc64_online::place::rename(new, &to) {
        back(&out);
        return Err(format!("it couldn't be put in {}: {}", OWN, e));
    }
    forget_hashes(root, &to);
    for (from, at, said) in &out {
        crate::vaultmods::forget_install(root, &crate::vaultmods::own_key(&from.file_name().unwrap_or_default().to_string_lossy()));
        if said.is_empty() {
            let _ = fs::remove_dir_all(at);
        }
    }
    crate::vaultmods::forget_install(root, &crate::vaultmods::own_key(&name));
    Ok((to, out.into_iter().map(|x| x.2).filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" ")))
}

/// A vault's zip unpacked and checked beside our folder, then put in it and recorded as the vault's. Gives `put`'s sentence
pub(crate) fn unpack(root: &Path, zip: &Path, m: &sc64_online::vault::Mod, progress: &mut dyn FnMut(u64, u64), stop: &std::sync::atomic::AtomicBool) -> Result<String, String> {
    let _one = placing();
    let own = own_folder(root)?;
    let (staging, aside) = (own.with_file_name("mods-vault-partial"), own.with_file_name("mods-vault-new"));
    let done = sc64_online::vault::unpack(zip, m, &aside, &staging, progress, stop).and_then(|_| put_in(root, &aside.join(&m.folder), None));
    let _ = fs::remove_dir_all(aside.join(&m.folder));
    let _ = fs::remove_dir(&aside);
    let (_, said) = done?;
    crate::vaultmods::record_install(root, &crate::vaultmods::own_key(&m.folder), json!({ "uid": m.uid, "version": m.version, "content": m.content }));
    Ok(said)
}

// ---- the commands ----

/// { path: content hash } of every copy of these mods, read now where it isn't known
#[tauri::command]
pub async fn mod_contents(app: tauri::State<'_, App>, uids: Vec<String>) -> Result<Value, String> {
    let Some(root) = app.root.clone() else { return Ok(json!({})) };
    crate::online::off(move || {
        let mut out = serde_json::Map::new();
        for c in crate::player_mods(&crate::mods_base(&root)).iter().filter(|m| uids.iter().any(|u| u == str_of(m, "uid"))).flat_map(copies) {
            if let Some(h) = content(&root, &path_of(&c), true) {
                out.insert(str_of(&c, "path").to_string(), json!(h));
            }
        }
        Value::Object(out)
    }).await
}

/// Which copy of a mod the games started here use: "mine" (the player's mods folder) or "reforged"
#[tauri::command]
pub fn mod_copy(app: tauri::State<'_, App>, uid: String, which: String) -> Value {
    let Some(root) = app.root.as_deref() else { return crate::fail("The project folder was not found.") };
    let mut s = crate::read_settings(root);
    let mut l = s.get("modCopies").and_then(Value::as_object).cloned().unwrap_or_default();
    // (when: what a log said before is about the other copy, brokenmods.rs)
    let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0);
    l.insert(uid, json!({ "which": if which == "mine" { "mine" } else { "reforged" }, "at": at }));
    s.insert("modCopies".into(), Value::Object(l));
    match fs::write(crate::settings_file(root), serde_json::to_string_pretty(&Value::Object(s)).unwrap_or_default()) {
        Ok(()) => json!({ "ok": true }),
        Err(e) => crate::fail(format!("Could not save the setting: {}", e)),
    }
}

/// Our own mods folder, shown on the Installed page
#[tauri::command]
pub fn mods_own_folder(app: tauri::State<'_, App>) -> Value {
    json!(app.root.as_deref().and_then(|r| own_folder(r).ok()).map(|p| p.display().to_string()).unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;

    // A project of its own whose "player's mods folder" is inside it: the real one is never looked at
    fn scratch(tag: &str) -> (Base, PathBuf) {
        let root = std::env::temp_dir().join(format!("sc64-copies-{}-{}", tag, std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("launcher").join("content")).unwrap();
        fs::write(root.join("launcher").join("content").join("player-mods.json"),
                  json!({ "manifest_version": 1, "id": "player-mods", "name": "Your mods folder", "kind": "mods", "version": "", "path": "{project}/docs/mods", "location": "/mods" }).to_string()).unwrap();
        let mods = root.join("docs").join("mods");
        fs::create_dir_all(&mods).unwrap();
        (Base::light(&root), mods)
    }

    fn a_mod(at: &Path, folder: &str, uid: &str, version: &str, body: &str) -> PathBuf {
        let d = at.join(folder);
        fs::create_dir_all(d.join("hook")).unwrap();
        fs::write(d.join("mod_info.lua"), format!("name = \"Name of {}\"\nuid = \"{}\"\nversion = {}\nui_only = false\n", uid, uid, version)).unwrap();
        fs::write(d.join("hook").join("a.lua"), body).unwrap();
        d
    }

    fn lobby(l: &[(&str, &str, &str, &str)]) -> Value {
        json!({ "mods": l.iter().map(|(uid, version, content, folder)| {
            let mut m = json!({ "uid": uid, "version": version, "info": { "name": format!("Name of {}", uid), "location": format!("/mods/{}", folder) } });
            if !content.is_empty() { m["content"] = json!(content); }
            m
        }).collect::<Vec<_>>() })
    }

    fn start(b: &Base, setup: &Value) -> Result<Vec<PathBuf>, String> {
        mounts(b, &Battle::Lobby(wants(&setup["mods"]))).map(|o| o.expect("our folder has a mod"))
    }

    fn text(p: &Path) -> String {
        fs::read_to_string(p.join("hook").join("a.lua")).unwrap()
    }

    #[test]
    fn the_hash_is_the_vaults() {
        let (b, mods) = scratch("hash");
        let d = a_mod(&mods, "Big Mod", "u", "1", "x");
        let vault = sc64_online::vault::content_of_folder(&mods, "Big Mod").unwrap().0;
        assert_eq!(content(&b.root, &d, false), None, "not read yet");
        assert_eq!(content(&b.root, &d, true).unwrap(), vault);
        assert_eq!(content(&b.root, &d, false).unwrap(), vault, "kept");
        fs::write(d.join("hook").join("a.lua"), "longer").unwrap();
        assert_eq!(content(&b.root, &d, false), None, "the files changed since");
        assert_ne!(content(&b.root, &d, true).unwrap(), vault);
        let _ = fs::remove_dir_all(&b.root);
    }

    // The report: the player's mod from another client has the lobby's uid (and folder name), and other files
    #[test]
    fn same_uid_other_files() {
        let (b, mods) = scratch("uid");
        let theirs = a_mod(&mods, "TM", "tm", "1.2", "another client's");
        let other = a_mod(&mods, "Else", "else", "1", "e");
        // the vault's copy, as a download unpacks it beside our folder
        let aside = b.root.join("docs").join("aside");
        let new = a_mod(&aside, "TM", "tm", "1.2", "the vault's");
        let vault = content(&b.root, &new, true).unwrap();
        let setup = lobby(&[("tm", "1.2", &vault, "TM")]);
        // before the download (the page asks for it first): not refused, the game's own check decides
        assert!(mounts(&b, &Battle::Lobby(wants(&setup["mods"]))).unwrap().is_none(), "our folder is empty: the player's is found whole");
        assert!(to_share(&b, &setup, "TM").is_none(), "nor is it passed on as the lobby's");
        let (ours, said) = put(&b.root, &new, in_lobby(&setup, "TM").as_ref()).unwrap();
        assert_eq!(said, "", "nothing had to make room");
        assert_eq!(ours, own_dir(&mods).join("TM"));
        assert_eq!(text(&theirs), "another client's", "the player's own copy is as it was");
        assert_eq!(start(&b, &setup).unwrap(), vec![other.clone(), ours.clone()], "the battle finds ours, and the player's other mods");
        assert_eq!(to_share(&b, &setup, "tm"), Some(ours.clone()));
        // a lobby whose host uses the other client's files too: both have them, and the battle finds those
        let foreign = content(&b.root, &theirs, true).unwrap();
        assert_eq!(start(&b, &lobby(&[("tm", "1.2", &foreign, "TM")])).unwrap(), vec![other.clone(), theirs.clone()]);
        // an older launcher's host gives no hash: by version, ours first
        assert_eq!(start(&b, &lobby(&[("tm", "1.20", "", "TM")])).unwrap(), vec![other.clone(), ours.clone()]);
        assert_eq!(start(&b, &lobby(&[("tm", "3", "", "TM")])).unwrap_err(), "the mod \"Name of tm\" is version 1.2 here and version 3 in this lobby.");
        // alone: one entry in the list, both copies named; the player's when he chose it
        let l = crate::player_mods(&b);
        let m = l.iter().find(|m| m["uid"] == "tm").unwrap();
        assert_eq!((l.len(), m["ours"].clone(), m["copies"].as_array().unwrap().len()), (2, json!(true), 2));
        assert_eq!(mounts(&b, &Battle::Own).unwrap().unwrap(), vec![other.clone(), ours.clone()]);
        fs::write(crate::settings_file(&b.root), json!({ "modCopies": { "tm": { "which": "mine", "at": 5 } } }).to_string()).unwrap();
        assert_eq!(mounts(&b, &Battle::Own).unwrap().unwrap(), vec![other.clone(), theirs.clone()]);
        // (that choice is for the games alone: the lobby's battle still finds the lobby's copy)
        assert_eq!(start(&b, &setup).unwrap(), vec![other, ours]);
        let _ = fs::remove_dir_all(&b.root);
    }

    // A mod with another uid: in a folder of its own both are found; in a folder of the lobby's name the lobby's one is
    #[test]
    fn same_name_other_uid() {
        let (b, mods) = scratch("name");
        let apart = a_mod(&mods, "TM other", "tm-other", "1", "x");
        let taken = a_mod(&mods, "TM", "tm-foreign", "1", "y");
        let ours = a_mod(&own_dir(&mods), "TM", "tm", "2", "z");
        let setup = lobby(&[("tm", "2", &content(&b.root, &ours, true).unwrap(), "TM")]);
        assert_eq!(start(&b, &setup).unwrap(), vec![ours.clone(), apart.clone()]);
        assert_eq!(crate::player_mods(&b).len(), 3, "the list has all three");
        // alone with the player's one on: it is found; with both on, said, not one of them left out in silence
        fs::write(crate::settings_file(&b.root), json!({ "mods": ["tm-foreign"] }).to_string()).unwrap();
        assert_eq!(mounts(&b, &Battle::Own).unwrap().unwrap(), vec![taken.clone(), apart]);
        fs::write(crate::settings_file(&b.root), json!({ "mods": ["tm-foreign", "tm"] }).to_string()).unwrap();
        assert!(mounts(&b, &Battle::Own).unwrap_err().contains("both in a folder named TM"));
        let _ = fs::remove_dir_all(&b.root);
    }

    #[test]
    fn a_mod_that_is_not_here() {
        let (b, mods) = scratch("none");
        a_mod(&mods, "A", "a", "1", "x");
        assert_eq!(mounts(&b, &Battle::Lobby(wants(&lobby(&[("a", "1", "", "A"), ("gone", "4", "", "G")])["mods"]))).unwrap_err(), "the mod \"Name of gone\" version 4 is not here.");
        // nothing in our folder: the player's is mounted whole, as before
        assert!(mounts(&b, &Battle::Lobby(wants(&lobby(&[("a", "1", "", "A")])["mods"]))).unwrap().is_none());
        assert!(mounts(&b, &Battle::Own).unwrap().is_none());
        let _ = fs::remove_dir_all(&b.root);
    }

    // A replay or a saved game: the copy with the version (or files) it names; never refused here
    #[test]
    fn a_replay_finds_the_nearest_copy() {
        let (b, mods) = scratch("replay");
        let theirs = a_mod(&mods, "TM", "tm", "1.1", "old");
        let ours = a_mod(&own_dir(&mods), "TM", "tm", "2", "new");
        let of = |v: Value| mounts(&b, &Battle::File(wants(&json!([v])))).unwrap().unwrap();
        assert_eq!(of(json!({ "uid": "tm", "name": "TM", "version": 1.100000023841858 })), vec![theirs.clone()], "a replay's number is a 32-bit one");
        assert_eq!(of(json!({ "uid": "tm", "name": "TM", "version": 2 })), vec![ours.clone()]);
        assert_eq!(of(json!({ "uid": "tm", "name": "TM", "version": 9 })), vec![ours.clone()], "neither: the one in use");
        assert_eq!(of(json!({ "uid": "tm", "name": "TM", "version": 2, "content": content(&b.root, &theirs, true) })), vec![theirs]);
        assert_eq!(of(json!({ "uid": "not-here", "version": 1 })), vec![ours]);
        assert!(of_file(&b.root.join("no.SCFAReplay")).is_empty());
        let _ = fs::remove_dir_all(&b.root);
    }

    // What another launcher sent goes in place only when it is the lobby's; an older copy of ours is replaced
    #[test]
    fn a_sent_copy_is_checked() {
        let (b, mods) = scratch("put");
        let aside = b.root.join("docs").join("aside");
        let want = Want { uid: "tm".into(), version: "2".into(), ..Default::default() };
        assert_eq!(put(&b.root, &a_mod(&aside, "TM", "tm", "1", "x"), Some(&want)).unwrap_err(), "it isn't the lobby's version");
        assert_eq!(put(&b.root, &a_mod(&aside, "TM", "evil", "2", "x"), Some(&want)).unwrap_err(), "it isn't the lobby's version");
        a_mod(&own_dir(&mods), "TM", "tm", "1", "older");
        let (to, said) = put(&b.root, &a_mod(&aside, "TM", "tm", "2", "newer"), Some(&want)).unwrap();
        // (the older one was in no record of the vault's: a lobby's, or changed by hand. Kept, and said)
        let kept = folders_in(&b.root.join("docs").join("mods-removed"));
        assert_eq!((kept.len(), text(&kept[0])), (1, "older".to_string()));
        assert_eq!(said, format!("The mod \"Name of tm\" (version 1) made room for this one in Reforged's mods folder. It is kept: {}", kept[0].display()));
        assert_eq!(text(&to), "newer");
        assert_eq!(fs::read_dir(&aside).unwrap().count(), 0, "nothing left beside it");
        assert_eq!(fs::read_dir(&mods).unwrap().count(), 0, "nothing in the player's folder");
        let _ = fs::remove_dir_all(&b.root);
    }

    // Other files of equal sizes and dates (a sent copy is unpacked by tar.exe, which restores the zip's dates): read again (TODO 253)
    #[test]
    fn a_sent_copy_of_equal_sizes_and_dates_is_read_again() {
        let (b, _) = scratch("dates");
        let day = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000);
        let sent = |body: &str| {
            let d = a_mod(&b.root.join("docs").join("aside"), "TM", "tm", "1", body);
            for f in [d.join("mod_info.lua"), d.join("hook").join("a.lua")] {
                fs::File::options().write(true).open(f).unwrap().set_modified(day).unwrap();
            }
            let hash = sc64_online::vault::content_of_folder(d.parent().unwrap(), "TM").unwrap().0;
            let want = Want { uid: "tm".into(), version: "1".into(), content: hash.clone(), ..Default::default() };
            (put(&b.root, &d, Some(&want)).unwrap().0, hash)
        };
        let (to, one) = sent("one");
        assert_eq!(content(&b.root, &to, true), Some(one.clone()));
        let (to, two) = sent("two");
        assert_ne!(one, two);
        assert_eq!(content(&b.root, &to, true), Some(two));
        let _ = fs::remove_dir_all(&b.root);
    }

    // Friends who put the same mod in by hand, one with a stray file: the battle starts (review 3)
    #[test]
    fn a_stray_file_does_not_stop_a_battle() {
        let (b, mods) = scratch("stray");
        let host = a_mod(&b.root.join("host"), "TM", "tm", "1", "same");
        let mine = a_mod(&mods, "TM", "tm", "1", "same");
        fs::write(mine.join("Thumbs.db"), "a picture").unwrap();
        let ours = a_mod(&own_dir(&mods), "TM", "tm", "1", "the vault's");
        let hosts = content(&b.root, &host, true).unwrap();
        let setup = lobby(&[("tm", "1", &hosts, "TM")]);
        assert_ne!(content(&b.root, &mine, true).unwrap(), hosts);
        assert_eq!(start(&b, &setup).unwrap(), vec![mine.clone()], "his own, not the vault's");
        assert!(to_share(&b, &setup, "TM").is_none(), "but never passed on as the host's");
        // (the host's hand-installed copy: its hash comes as "files"; read the same way)
        let mut by_hand = setup.clone();
        let m = by_hand["mods"][0].as_object_mut().unwrap();
        let h = m.remove("content").unwrap();
        m.insert("files".into(), h);
        assert_eq!(in_lobby(&by_hand, "tm").unwrap().content, hosts);
        assert!(to_share(&b, &by_hand, "TM").is_none());
        // the exact copy wins where it is, and another version is still refused
        fs::remove_file(mine.join("Thumbs.db")).unwrap();
        assert_eq!(to_share(&b, &setup, "TM"), Some(mine.clone()));
        assert_eq!(to_share(&b, &by_hand, "TM"), Some(mine.clone()));
        assert_eq!(start(&b, &by_hand).unwrap(), vec![mine]);
        let _ = ours;
        assert_eq!(start(&b, &lobby(&[("tm", "2", &"ab".repeat(32), "TM")])).unwrap_err(), "the mod \"Name of tm\" is version 1 here and version 2 in this lobby.");
        let _ = fs::remove_dir_all(&b.root);
    }

    // Two mods (other uids) in folders of one name: the second doesn't destroy the first (review 2)
    #[test]
    fn another_mod_of_that_folder_name_is_kept() {
        let (b, mods) = scratch("other");
        let aside = b.root.join("docs").join("aside");
        let removed = b.root.join("docs").join("mods-removed");
        let vaults = |folder: &str, uid: &str, version: &str, body: &str| {
            let new = a_mod(&aside, folder, uid, version, body);
            let c = content(&b.root, &new, true);
            let (to, said) = put(&b.root, &new, None).unwrap();
            crate::vaultmods::record_install(&b.root, &crate::vaultmods::own_key(folder), json!({ "uid": uid, "version": version, "content": c }));
            (to, said)
        };
        assert_eq!(vaults("TM", "one", "1", "first").1, "");
        // the vault's own newer version of the same mod: the old one goes, nothing to say (it can be had again)
        assert_eq!(vaults("TM", "one", "2", "first").1, "");
        assert!(!removed.exists());
        // another mod: both records are right after, and the first is whole
        let (to, said) = vaults("TM", "two", "1", "second");
        let kept = folders_in(&removed);
        assert_eq!((kept.len(), text(&kept[0]), text(&to)), (1, "first".to_string(), "second".to_string()));
        assert!(said.starts_with("The mod \"Name of one\" (version 2) made room") && said.ends_with(&kept[0].display().to_string()), "{}", said);
        assert_eq!(crate::vaultmods::vault_copy(&b.root, &mods, "TM", "one"), None);
        assert_eq!(crate::vaultmods::vault_copy(&b.root, &mods, "TM", "two"), Some(("reforged:TM".into(), "1".into())));
        // one the player changed by hand is kept too, at once after (another name in the same second)
        fs::write(to.join("hook").join("a.lua"), "changed by hand").unwrap();
        assert!(vaults("TM", "two", "2", "second").1.contains("Name of two"));
        assert_eq!(folders_in(&removed).iter().filter(|p| text(p) == "changed by hand").count(), 1);
        // a mod whose folder's name has its version: ours holds it once, or a battle would find the older one
        vaults("Big v1", "big", "1", "a");
        let (to, said) = vaults("Big v2", "big", "2", "b");
        assert_eq!((said.as_str(), folders_in(&own_dir(&mods)).len()), ("", 2));
        let setup = lobby(&[("big", "2", &content(&b.root, &to, true).unwrap(), "Big v2")]);
        assert!(start(&b, &setup).unwrap().contains(&to));
        assert_eq!(folders_in(&removed).len(), 2);
        assert_eq!(fs::read_dir(&aside).unwrap().count(), 0, "nothing left beside it");
        assert_eq!(fs::read_dir(&mods).unwrap().count(), 0, "nothing in the player's folder");
        let _ = fs::remove_dir_all(&b.root);
    }

    // The vault's own copy put in the player's folder before 0.23.19 stays there, whatever comes into ours: a newer one (the
    // reviewer's case: version 2 there, a lobby with version 1), an equal one, an older one
    #[test]
    fn the_players_folder_is_never_touched() {
        let (b, mods) = scratch("old");
        let d = a_mod(&mods, "TM", "tm", "2", "x");
        assert!(crate::vaultmods::vault_copy(&b.root, &mods, "TM", "tm").is_none(), "the player's own is not the vault's");
        crate::vaultmods::record_install(&b.root, "TM", json!({ "uid": "tm", "version": "2", "content": content(&b.root, &d, true) }));
        assert_eq!(crate::vaultmods::vault_copy(&b.root, &mods, "TM", "tm"), Some(("TM".into(), "2".into())));
        assert!(!own_has(&mods, "tm"));
        for version in ["1", "2", "3"] {
            put(&b.root, &a_mod(&b.root.join("docs").join("aside"), "TM", "tm", version, "fetched"), None).unwrap();
            assert_eq!(text(&d), "x", "version {} fetched", version);
            assert_eq!(crate::vaultmods::vault_copy(&b.root, &mods, "TM", "tm"), Some(("reforged:TM".into(), version.into())), "ours first");
            // (alone: the newer one, so an old lobby's never takes its place; both are told)
            let l = crate::player_mods(&b);
            assert_eq!((l.len(), l[0]["ours"] == json!(true), l[0]["copies"].as_array().unwrap().len()), (1, version != "1", 2));
        }
        assert!(own_has(&mods, "tm"));
        let _ = fs::remove_dir_all(&b.root);
    }

    #[test]
    fn paths_file_text() {
        let t = paths_text(&[PathBuf::from(r"C:\Docs\mods\A B"), PathBuf::from(r"C:\Docs\mods-reforged\TM")]);
        assert!(t.contains(r#"{ dir = "C:\\Docs\\mods\\A B", mountpoint = "/mods/A B" }"#), "{}", t);
        assert!(t.contains(r#"{ dir = "C:\\Docs\\mods-reforged\\TM", mountpoint = "/mods/TM" }"#), "{}", t);
        assert!(t.contains("a.mountpoint == '/mods'"));
    }
}
