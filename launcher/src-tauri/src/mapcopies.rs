//! (TODO 253) The launcher's own maps folder, "maps-reforged", beside the player's "maps", which other game clients use too: for
//! maps what modcopies.rs is for mods. What the vault, a lobby, a game on this network or the map generator gives goes there;
//! the player's own folder is only read. So a map may be here twice, in folders of the same name with other files. A start finds
//! one of the two (play/paths.lua, `paths_text`):
//!   an online battle   the lobby's exact copy, by the hash the host's launcher puts among the lobby's options (KEY). Without one
//!                      (a host's launcher before this): the player's choice, else Reforged's
//!   a replay, a save   the copy it was played on, by the same hash, which is among the game's options; without one the player's
//!                      own, where every launcher before this put its maps too. When the lobby gave none, the launcher keeps which copy
//!                      it was (`remember`), and that counts as the file's own word
//!   any other start    the player's choice (Map Vault, Installed), else his own: Reforged's when an older launcher put the other, or when
//!                      he put it in Reforged's folder himself (TODO 268, `by_hand`), else the shared folder's
//! The hash covers the files the game compares at an online start and no others (ui/user/identity.cpp kContentExts), so two
//! copies with different hashes can't start together, and a readme, a picture or a Thumbs.db makes no difference.
use crate::{str_of, vaultupdates, App};
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

pub(crate) const OWN: &str = "maps-reforged";
/// The game option that carries the hash: "<map folder>|<hash>". Launchers and servers before this pass it on
/// unread. It names its map, so one left over from the map before says nothing
pub(crate) const KEY: &str = "ReforgedMapFiles";

/// One download at a time; then PLACE, our folder and its record changed by one at a time (in this order)
static FETCH: Mutex<()> = Mutex::new(());
static PLACE: Mutex<()> = Mutex::new(());
fn hold(m: &'static Mutex<()>) -> MutexGuard<'static, ()> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}
pub(crate) fn fetching() -> MutexGuard<'static, ()> {
    hold(&FETCH)
}

/// Our folder beside the player's maps folder (the same drive, so a map goes in place in one rename)
pub(crate) fn own_dir(maps: &Path) -> PathBuf {
    maps.parent().unwrap_or(maps).join(OWN)
}

/// The key of a map of ours in launcher/state/vault-maps.json; one without the prefix is in the player's folder
pub(crate) fn own_key(folder: &str) -> String {
    format!("reforged:{}", folder)
}
pub(crate) fn place_of(maps: &Path, key: &str) -> (PathBuf, String) {
    match key.strip_prefix("reforged:") {
        Some(f) => (own_dir(maps), f.to_string()),
        None => (maps.to_path_buf(), key.to_string()),
    }
}

pub(crate) fn plain(folder: &str) -> bool {
    !folder.is_empty() && !folder.starts_with('.') && !folder.contains(['/', '\\', ':']) && !folder.contains("..")
}

pub(crate) fn is_map(dir: &Path) -> bool {
    dir.is_dir() && crate::catalog::scenario_in(dir, &dir.file_name().unwrap_or_default().to_string_lossy()).is_some()
}

fn name_of(p: &Path) -> String {
    p.file_name().unwrap_or_default().to_string_lossy().into_owned()
}

// (a name with a dot first is a folder in the making: the generator's .making)
fn folders_in(dir: &Path) -> Vec<PathBuf> {
    let mut l: Vec<PathBuf> = fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir() && !name_of(p).starts_with('.')).collect();
    l.sort();
    l
}

/// The hash of the files that count in a battle; kept while the folder is as it was
pub(crate) fn files_hash(root: &Path, dir: &Path) -> Option<String> {
    crate::modcopies::battle_hash(root, dir)
}

/// The shared folder is used (TODO 268, folders.rs)
fn shared(root: &Path) -> bool {
    crate::folders::shared_on(root, "maps")
}

/// The copies of a map here: (is it ours, where), ours first. (TODO 268: one in the shared folder only while that is used)
pub(crate) fn copies(root: &Path, maps: &Path, folder: &str) -> Vec<(bool, PathBuf)> {
    if !plain(folder) {
        return Vec::new();
    }
    let mut l = vec![(true, own_dir(maps).join(folder)), (false, maps.join(folder))];
    l.retain(|(ours, p)| is_map(p) && (*ours || shared(root)));
    l
}

fn choice(root: &Path, folder: &str) -> Option<bool> {
    let l = crate::read_settings(root).get("mapCopies").cloned()?;
    l.get(folder.to_lowercase()).and_then(Value::as_str).map(|w| w == "reforged")
}

pub(crate) fn choose(root: &Path, folder: &str, ours: bool) -> Result<(), String> {
    let mut s = crate::read_settings(root);
    let mut l = s.get("mapCopies").and_then(Value::as_object).cloned().unwrap_or_default();
    l.insert(folder.to_lowercase(), json!(if ours { "reforged" } else { "mine" }));
    s.insert("mapCopies".into(), Value::Object(l));
    fs::write(crate::settings_file(root), serde_json::to_string_pretty(&Value::Object(s)).unwrap_or_default()).map_err(|e| format!("Could not save the setting: {}", e))
}

/// A map folder that is in both places, and which of the two the starts here use
pub(crate) struct Twice {
    pub folder: String,
    pub ours: PathBuf,
    pub mine: PathBuf,
    pub use_ours: bool,
}

pub(crate) fn twice(root: &Path, maps: &Path) -> Vec<Twice> {
    if !shared(root) {
        return Vec::new();
    }
    let mut rec: Option<serde_json::Map<String, Value>> = None;
    folders_in(&own_dir(maps)).into_iter().filter_map(|ours| {
        let folder = name_of(&ours);
        let mine = maps.join(&folder);
        if !mine.is_dir() {
            return None;
        }
        let use_ours = if !is_map(&mine) {
            true
        } else if !is_map(&ours) {
            false
        } else {
            choice(root, &folder).unwrap_or_else(|| {
                let rec = rec.get_or_insert_with(|| vaultupdates::map_record(root));
                crate::mapgen::is_generated(&folder) || rec.keys().any(|k| k.eq_ignore_ascii_case(&folder)) || by_hand(root, &ours, rec)
            })
        };
        Some(Twice { folder, ours, mine, use_ours })
    }).collect()
}

// (TODO 268) What the launcher itself put in our folder, for a lobby or because the player asked: launcher/state/maps-put.json,
// { folder in small letters: the hash of its files }. Any other map there, or one with other files since, the player put there
fn put_file(root: &Path) -> PathBuf {
    root.join("launcher").join("state").join("maps-put.json")
}

fn put_list(root: &Path) -> Option<serde_json::Map<String, Value>> {
    fs::read(put_file(root)).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok()).and_then(|v| v.as_object().cloned())
}

fn write_put(root: &Path, l: serde_json::Map<String, Value>) {
    let _ = fs::create_dir_all(put_file(root).parent().unwrap());
    let _ = fs::write(put_file(root), Value::Object(l).to_string());
}

/// The first start of a launcher that keeps the list: what is in our folder by then counts as put there by the launcher, as before
pub(crate) fn list_put(root: &Path, maps: &Path) {
    let _one = hold(&PLACE);
    if put_list(root).is_none() {
        let l = folders_in(&own_dir(maps)).into_iter().filter(|p| !crate::mapgen::is_generated(&name_of(p)))
            .filter_map(|p| Some((name_of(&p).to_lowercase(), json!(files_hash(root, &p)?)))).collect();
        write_put(root, l);
    }
}

fn by_hand(root: &Path, ours: &Path, rec: &serde_json::Map<String, Value>) -> bool {
    let (Some(l), Some(now)) = (put_list(root), files_hash(root, ours)) else { return false };
    let folder = name_of(ours);
    // (one an older launcher fetched after a newer one ran is in the vault's record only)
    l.get(&folder.to_lowercase()) != Some(&json!(now))
        && !rec.iter().any(|(k, e)| k.eq_ignore_ascii_case(&own_key(&folder)) && crate::folders::as_recorded(root, ours, e))
}

/// The maps of our own folder that the starts here use
pub(crate) fn in_use(root: &Path, maps: &Path) -> Vec<PathBuf> {
    let not: Vec<PathBuf> = twice(root, maps).into_iter().filter(|t| !t.use_ours).map(|t| t.ours).collect();
    folders_in(&own_dir(maps)).into_iter().filter(|p| !not.contains(p)).collect()
}

/// The copy of this map in use here
pub(crate) fn picked(root: &Path, maps: &Path, folder: &str) -> Option<PathBuf> {
    let mut all = copies(root, maps, folder);
    if all.len() == 2 {
        let ours = twice(root, maps).iter().find(|t| t.folder.eq_ignore_ascii_case(folder)).map_or(true, |t| t.use_ours);
        all.retain(|c| c.0 == ours);
    }
    all.pop().map(|c| c.1)
}

/// The copy with these files
pub(crate) fn exact(root: &Path, maps: &Path, folder: &str, files: &str) -> Option<PathBuf> {
    copies(root, maps, folder).into_iter().map(|c| c.1).find(|p| files_hash(root, p).as_deref() == Some(files))
}

/// This very map of the vault is here, in our folder or the player's
pub(crate) fn vaults_here(root: &Path, maps: &Path, item: &Value) -> bool {
    let content = str_of(item, "content").to_ascii_lowercase();
    content.len() == 64 && copies(root, maps, str_of(item, "folder")).iter().any(|c| crate::modcopies::content(root, &c.1, true).as_deref() == Some(content.as_str()))
}

// ---- what a start finds ----

/// The map a start is for: a lobby's or a file's (folder, hash or ""), or the player's own
#[derive(Debug)]
pub(crate) enum Battle {
    Lobby(String, String),
    File(String, String),
    Own,
}

/// The hash in the option's value, when it is this map's
fn read_key(v: &Value, folder: &str) -> String {
    match v.as_str().unwrap_or("").split_once('|') {
        Some((f, hash)) if hash.len() == 64 && f.eq_ignore_ascii_case(folder) => hash.to_ascii_lowercase(),
        _ => String::new(),
    }
}

/// A lobby's map and the hash of the host's files ("" when his launcher gives none)
pub(crate) fn of_setup(setup: &Value) -> (String, String) {
    let folder = str_of(setup, "map").to_string();
    let hash = read_key(&setup["options"][KEY], &folder);
    (folder, hash)
}

fn head_of(file: &Path) -> Option<sc64_replay::Header> {
    use std::io::Read;
    let mut head = Vec::new();
    fs::File::open(file).ok()?.take(1024 * 1024).read_to_end(&mut head).ok()?;
    sc64_replay::header(&head).ok()
}

/// What a replay or saved game was played on: by its own word, else by this launcher's record
pub(crate) fn of_file(root: &Path, file: &Path) -> Battle {
    let Some(h) = head_of(file) else { return Battle::Own };
    let folder = sc64_replay::map_folder(&h.map);
    let mut hash = read_key(&h.scenario["Options"][KEY], &folder);
    if hash.is_empty() {
        hash = played(root).iter().find(|e| e[0] == played_key(&h).as_str()).and_then(|e| e[1].as_str()).unwrap_or("").to_string();
    }
    Battle::File(folder, hash)
}

/// The copy of its map named among a replay's or saved game's `options`, when that is known
pub(crate) fn name_copy(root: &Path, file: &Path, options: &mut Value) {
    if let Battle::File(folder, hash) = of_file(root, file) {
        if !hash.is_empty() && (options.is_object() || options.is_null()) {
            options[KEY] = json!(format!("{}|{}", folder, hash));
        }
    }
}

/// Of a map that is here twice: does this start find ours?
fn finds_ours(root: &Path, battle: &Battle, t: &Twice) -> bool {
    match battle {
        Battle::Lobby(f, h) | Battle::File(f, h) if f.eq_ignore_ascii_case(&t.folder) && is_map(&t.ours) && is_map(&t.mine) => {
            if !h.is_empty() {
                let is = |p: &Path| files_hash(root, p).as_deref() == Some(h.as_str());
                // (neither: the copy in use; the game's own check says what differs)
                if is(&t.ours) { true } else if is(&t.mine) { false } else { t.use_ours }
            } else if matches!(battle, Battle::Lobby(..)) {
                choice(root, &t.folder).unwrap_or(true)
            } else {
                crate::mapgen::is_generated(&t.folder)
            }
        }
        _ => t.use_ours,
    }
}

/// The folders this start finds at /maps: (folder, mount point). None: ours is empty and the player's is mounted whole, as before
/// there was ours. (TODO 268: with the shared folder switched off always a list, which takes that folder's place, nothing of it in it)
/// A folder is mounted whole when all of it is to be found (the game then sees a map added while it runs), else
/// folder by folder without the maps whose other copy is meant: two mounted at one place would mix, file by file
pub(crate) fn mounts(root: &Path, maps: &Path, battle: &Battle) -> Option<Vec<(PathBuf, String)>> {
    let own = own_dir(maps);
    let shared = shared(root);
    if shared && folders_in(&own).is_empty() {
        return None;
    }
    let (mut not_ours, mut not_mine) = (Vec::new(), Vec::new());
    for t in twice(root, maps) {
        (if finds_ours(root, battle, &t) { &mut not_mine } else { &mut not_ours }).push(t.folder.to_lowercase());
    }
    let mut out = Vec::new();
    for (dir, without) in [(maps, not_mine), (own.as_path(), not_ours)] {
        if !dir.is_dir() || (dir == maps && !shared) {
            continue;
        }
        if without.is_empty() {
            out.push((dir.to_path_buf(), "/maps".to_string()));
            continue;
        }
        out.extend(folders_in(dir).into_iter().filter(|p| !without.contains(&name_of(p).to_lowercase())).map(|p| { let at = format!("/maps/{}", name_of(&p)); (p, at) }));
    }
    Some(out)
}

/// Those folders for play/paths.lua, in the place where the init file of every game version mounts the player's maps folder (after
/// the game's own maps and the build's, which are left as they are)
pub(crate) fn paths_text(folders: &[(PathBuf, String)]) -> String {
    let q = |s: &str| format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\"").replace(['\r', '\n'], ""));
    let list: String = folders.iter().map(|(p, at)| format!("        {{ dir = {}, mountpoint = {} }},\n", q(&p.display().to_string()), q(at))).collect();
    format!("-- (TODO 253) The maps this start finds: one copy of each, from {} and, while it is used, from the shared maps folder\ndo\n    local maps = {{\n{}    }}\n    \
             local mine = \"My Games\\\\Gas Powered Games\\\\Supreme Commander Forged Alliance\\\\maps\"\n    local insert = table.insert\n    \
             table.insert = function(t, a, b)\n        if b ~= nil then return insert(t, a, b) end\n        \
             if type(a) == 'table' and a.mountpoint == '/maps' and string.sub(tostring(a.dir), -string.len(mine)) == mine then\n            \
             for _, m in ipairs(maps) do insert(t, m) end\n            maps = {{}}\n            return\n        end\n        \
             return insert(t, a)\n    end\nend\n", OWN, list)
}

// ---- a battle whose lobby gave no hash (a host's launcher before this, a lobby that starts by itself, the 1v1 queue) ----
// Its replay and saves name no copy either, so the launcher keeps which one it started the game with: launcher/state/map-played.json,
// [["<folder>|<the game's seed>", hash], ...], the newest last. The seed is the host's draw for that one game, and it is in the head of
// the replay, of every save and of the vault's replay of the game alike, whatever the file is called

const PLAYED: usize = 1000;

fn played_file(root: &Path) -> PathBuf {
    root.join("launcher").join("state").join("map-played.json")
}

fn played(root: &Path) -> Vec<Value> {
    fs::read(played_file(root)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

fn played_key(h: &sc64_replay::Header) -> String {
    format!("{}|{}", sc64_replay::map_folder(&h.map).to_lowercase(), h.seed)
}

/// The copy a start for this lobby finds, when the lobby doesn't say one: (folder, hash)
pub(crate) fn unsaid(root: &Path, maps: &Path, setup: &Value) -> Option<(String, String)> {
    let (folder, hash) = of_setup(setup);
    if !hash.is_empty() || crate::mapgen::is_generated(&folder) {
        return None;
    }
    let battle = Battle::Lobby(folder.clone(), hash);
    let ours = twice(root, maps).iter().find(|t| t.folder.eq_ignore_ascii_case(&folder)).map(|t| finds_ours(root, &battle, t));
    let at = copies(root, maps, &folder).into_iter().find(|c| ours.map_or(true, |o| c.0 == o))?.1;
    Some((folder, files_hash(root, &at)?))
}

/// `replay`, which a game just started on these files writes, kept as played on them. False: it isn't a replay of that map (yet)
pub(crate) fn remember(root: &Path, folder: &str, files: &str, replay: &Path) -> bool {
    let Some(h) = head_of(replay).filter(|h| sc64_replay::map_folder(&h.map).eq_ignore_ascii_case(folder)) else { return false };
    let (mut l, key) = (played(root), played_key(&h));
    l.retain(|e| e[0] != key.as_str());
    l.push(json!([key, files]));
    l.drain(..l.len().saturating_sub(PLAYED));
    let _ = fs::create_dir_all(played_file(root).parent().unwrap());
    let _ = fs::write(played_file(root), Value::Array(l).to_string());
    true
}

// ---- a map put in our folder ----

/// (TODO 268) Our folder put in order as the player's used to be (mapfix.rs: a .zip dropped in, a map a folder too deep, a renamed one),
/// since he puts maps there by hand now. The vault's and the generated ones stay as they are
pub(crate) fn tidy_own(root: &Path, maps: &Path, game_maps: &Path, cache: &Path) -> crate::mapfix::Tidy {
    let _one = hold(&PLACE);
    let rec = vaultupdates::map_record(root);
    let leave = |f: &str| crate::mapgen::is_generated(f) || rec.keys().any(|k| k.eq_ignore_ascii_case(&own_key(f)));
    crate::mapfix::tidy(&own_dir(maps), Some(maps), game_maps, &cache.join("map-zips-own.json"), &cache.join("map-unpack"), &leave)
}

/// The map unpacked at `new` put in our folder, `want` (a hash) checked first. The one of that name there goes: deleted when it is
/// as the vault gave it or has the new one's files, else kept in "maps-removed". Gives that as a sentence ("" when nothing was kept)
pub(crate) fn put(root: &Path, maps: &Path, new: &Path, want: &str) -> Result<String, String> {
    let _one = hold(&PLACE);
    let folder = name_of(new);
    if !plain(&folder) || !is_map(new) {
        return Err("it holds no map".into());
    }
    crate::modcopies::forget_hashes(root, new); // (the staging folder has the same path each time)
    if !want.is_empty() && files_hash(root, new).as_deref() != Some(want) {
        return Err("it isn't the lobby's copy".into());
    }
    let own = own_dir(maps);
    fs::create_dir_all(&own).map_err(|e| format!("{}: {}", own.display(), e))?;
    let to = own.join(&folder);
    let mut aside = None;
    if to.exists() {
        let now = crate::modcopies::content(root, &to, true);
        let known = vaultupdates::map_record(root).iter().find(|(k, _)| k.eq_ignore_ascii_case(&own_key(&folder))).map(|(_, e)| str_of(e, "content").to_string());
        let goes = now.is_some() && (now == known || now == crate::modcopies::content(root, new, true));
        let at = if goes {
            let at = new.with_file_name(format!("{}.old", folder));
            let _ = fs::remove_dir_all(&at);
            at
        } else {
            let removed = own.with_file_name("maps-removed");
            fs::create_dir_all(&removed).map_err(|e| format!("{}: {}", removed.display(), e))?;
            let stamp = crate::stamp();
            (0..).map(|n| removed.join(if n == 0 { format!("{}-{}", folder, stamp) } else { format!("{}-{}-{}", folder, stamp, n) })).find(|p| !p.exists()).unwrap()
        };
        sc64_online::place::rename(&to, &at).map_err(|e| format!("the copy here couldn't be moved (is the game running?): {}", e))?;
        aside = Some((at, goes));
    }
    if let Err(e) = sc64_online::place::rename(new, &to) {
        if let Some((at, _)) = &aside {
            let _ = sc64_online::place::rename(at, &to);
        }
        return Err(format!("it couldn't be put in {}: {}", OWN, e));
    }
    crate::modcopies::forget_hashes(root, &to);
    vaultupdates::forget_map(root, &own_key(&folder));
    // (no list yet: list_put makes it, with this one in it)
    if let (Some(mut l), Some(h)) = (put_list(root), files_hash(root, &to)) {
        l.insert(folder.to_lowercase(), json!(h));
        write_put(root, l);
    }
    Ok(match aside {
        Some((at, true)) => { let _ = fs::remove_dir_all(at); String::new() }
        Some((at, false)) => format!("The map \"{}\" made room for this one in Reforged's maps folder. It is kept: {}", folder, at.display()),
        None => String::new(),
    })
}

/// A map of the vault (`item`, as the server lists it) fetched with `get` (gives the zip's SHA-256), checked, unpacked beside our
/// folder and put in it. `want`: only when its files have this hash (the host's, a replay's). `chosen`: the player asked for this
/// very one, so his starts use it when he has another too. { folder, aside } or { folder, here } (nothing to do) or
/// { folder, differs }: the vault's has other files than those wanted; nothing was changed
pub(crate) fn from_vault(root: &Path, maps: &Path, item: &Value, want: &str, chosen: bool, get: &dyn Fn(&Path) -> Result<String, String>) -> Result<Value, String> {
    let _one = fetching();
    let folder = str_of(item, "folder").to_string();
    if !vaultupdates::map_folder_ok(&folder) {
        return Err("The vault names a folder the launcher doesn't take.".into());
    }
    let content = str_of(item, "content").to_ascii_lowercase();
    // (asked for while another download of it ran, or the vault's known not to be the one)
    if !want.is_empty() && exact(root, maps, &folder, want).is_some() {
        return Ok(json!({ "folder": folder, "here": true }));
    }
    if vaults_here(root, maps, item) {
        return if want.is_empty() { Err(format!("You have a map in the folder {} already.", folder)) } else { Ok(json!({ "folder": folder, "differs": true })) };
    }
    let own = own_dir(maps);
    fs::create_dir_all(&own).map_err(|e| format!("{}: {}", own.display(), e))?;
    vaultupdates::free_for(&own, item["unpacked"].as_u64().unwrap_or(0) + item["bytes"].as_u64().unwrap_or(0))?;
    let staging = own.with_file_name("maps-vault-partial");
    let _ = fs::remove_dir_all(&staging);
    fs::create_dir_all(&staging).map_err(|e| format!("{}: {}", staging.display(), e))?;
    let zip = root.join("launcher").join("cache").join("vault").join(format!("{}.zip", item["id"].as_i64().ok_or("No such map.")?));
    let done = (|| -> Result<Value, String> {
        if get(&zip)? != str_of(item, "sha256") {
            return Err("The map fetched isn't the vault's (its SHA-256 differs): nothing was changed.".into());
        }
        let work = staging.join("new");
        unzip_map(&zip, &folder, &work)?;
        if content.len() == 64 && !sc64_online::vault::content_of_folder(&work, &folder)?.0.eq_ignore_ascii_case(&content) {
            return Err("What the map's zip unpacks to isn't the vault's (its content hash differs): nothing was changed.".into());
        }
        let new = work.join(&folder);
        crate::modcopies::forget_hashes(root, &new);
        if !want.is_empty() && files_hash(root, &new).as_deref() != Some(want) {
            return Ok(json!({ "folder": folder, "differs": true }));
        }
        let aside = put(root, maps, &new, "")?;
        vaultupdates::record_map_install(root, &own_key(&folder), item);
        if chosen && maps.join(&folder).is_dir() {
            choose(root, &folder, true)?;
        }
        Ok(json!({ "folder": folder, "aside": aside }))
    })();
    let _ = fs::remove_file(&zip);
    let _ = fs::remove_file(zip.with_extension("part"));
    let _ = fs::remove_dir_all(&staging);
    done
}

/// A map's zip unpacked into `work`, every file inside the map's folder
pub(crate) fn unzip_map(zip: &Path, folder: &str, work: &Path) -> Result<(), String> {
    let prefix = format!("{}/", folder.to_ascii_lowercase());
    if crate::extras::zip_names(zip)?.iter().any(|n| !crate::extras::safe_entry(n) || !n.to_ascii_lowercase().starts_with(&prefix)) {
        return Err("The map's zip holds files outside its folder: nothing was changed.".into());
    }
    crate::extras::unzip(zip, work)?;
    if !work.join(folder).is_dir() {
        return Err("The map's zip holds no folder of its name: nothing was changed.".into());
    }
    Ok(())
}

// ---- the commands ----

/// For each map folder: { copies: [{ ours, files, content }], ours: the copy in use is ours }; `files` the hash for a battle, `content`
/// the vault's. No copies for a map every player has (the game's own, or the game build's): the game reads those first
#[tauri::command]
pub async fn map_contents(app: tauri::State<'_, App>, folders: Vec<String>) -> Result<Value, String> {
    let (Some(root), Some(maps)) = (app.root.clone(), crate::player_maps()) else { return Ok(json!({})) };
    crate::online::off(move || {
        let game = crate::find_game(Some(&root)).map(|(g, _)| g.join("maps"));
        let build = root.join("releases").join("play").join("data").join("maps");
        let mut out = serde_json::Map::new();
        for f in folders {
            let everyones = plain(&f) && (build.join(&f).is_dir() || game.as_ref().map_or(false, |g| g.join(&f).is_dir()));
            let list = if everyones { Vec::new() } else { copies(&root, &maps, &f) };
            let use_ours = picked(&root, &maps, &f).map_or(false, |p| p.starts_with(own_dir(&maps)));
            let list: Vec<Value> = list.iter().map(|(ours, p)| json!({ "ours": ours, "files": files_hash(&root, p), "content": crate::modcopies::content(&root, p, true) })).collect();
            out.insert(f, json!({ "copies": list, "ours": use_ours }));
        }
        Value::Object(out)
    }).await
}

/// Which copy of a map the games started here use: "mine" (the player's maps folder) or "reforged"
#[tauri::command]
pub async fn map_copy(app: tauri::State<'_, App>, folder: String, which: String) -> Result<Value, String> {
    let Some(root) = app.root.clone() else { return Ok(crate::fail("The project folder was not found.")) };
    crate::online::off(move || match choose(&root, &folder, which == "reforged") {
        Ok(()) => {
            let _ = crate::make_catalog(&root); // (its name, picture and starts are the other copy's)
            json!({ "ok": true })
        }
        Err(e) => crate::fail(e),
    }).await
}

/// Our own maps folder, shown on the Installed page
#[tauri::command]
pub fn maps_own_folder() -> Value {
    json!(crate::player_maps().map(|m| own_dir(&m).display().to_string()).unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;

    // A project and a "player's maps folder" of its own: the real one is never looked at
    fn scratch(tag: &str) -> (PathBuf, PathBuf) {
        let root = std::env::temp_dir().join(format!("sc64-maps-{}-{}", tag, std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let maps = root.join("docs").join("maps");
        fs::create_dir_all(&maps).unwrap();
        fs::create_dir_all(root.join("launcher").join("state")).unwrap();
        (root, maps)
    }

    fn files(folder: &str, body: &str) -> Vec<(String, Vec<u8>)> {
        let f = |e: &str| format!("{}/{}{}", folder, folder.split(".v").next().unwrap(), e);
        vec![(f("_scenario.lua"), format!("version = 3\nScenarioInfo = {{ name = '{}', type = 'skirmish', size = {{256, 256}}, map = '/maps/{}', Configurations = {{ ['standard'] = {{ teams = {{ {{ name = 'FFA', armies = {{'ARMY_1','ARMY_2',}} }} }} }} }} }}\n", body, f(".scmap")).into_bytes()),
             (f("_save.lua"), format!("-- {}", body).into_bytes()), (f("_script.lua"), b"--".to_vec()), (f(".scmap"), body.as_bytes().to_vec())]
    }

    fn a_map(at: &Path, folder: &str, body: &str) -> PathBuf {
        fs::create_dir_all(at.join(folder)).unwrap();
        for (n, b) in files(folder, body) {
            fs::write(at.join(n), b).unwrap();
        }
        at.join(folder)
    }

    // (every file with its bytes and its time)
    fn all(dir: &Path) -> Vec<(PathBuf, Vec<u8>, std::time::SystemTime)> {
        let mut out = Vec::new();
        for p in fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()) {
            if p.is_dir() { out.extend(all(&p)) } else { out.push((p.clone(), fs::read(&p).unwrap(), fs::metadata(&p).unwrap().modified().unwrap())) }
        }
        out.sort();
        out
    }

    // What the vault has: its list entry and its zip
    fn vault(id: i64, folder: &str, body: &str) -> (Value, Vec<u8>) {
        let l = files(folder, body);
        let z = crate::communityvault::tests::zip(&l.iter().map(|(n, b)| (n.as_str(), b.as_slice())).collect::<Vec<_>>());
        let at = std::env::temp_dir().join(format!("sc64-maps-v{}-{}-{}-{}", id, folder, body.replace('\'', ""), std::process::id()));
        let _ = fs::remove_dir_all(&at);
        a_map(&at, folder, body);
        let content = sc64_online::vault::content_of_folder(&at, folder).unwrap().0;
        let _ = fs::remove_dir_all(&at);
        (json!({ "id": id, "folder": folder, "name": body, "status": "approved", "content": content, "sha256": format!("sha{}", id), "bytes": z.len(), "unpacked": 1000 }), z)
    }

    fn get(root: &Path, maps: &Path, v: &(Value, Vec<u8>), want: &str, chosen: bool) -> Result<Value, String> {
        from_vault(root, maps, &v.0, want, chosen, &|zip| {
            fs::create_dir_all(zip.parent().unwrap()).unwrap();
            fs::write(zip, &v.1).unwrap();
            Ok(str_of(&v.0, "sha256").to_string())
        })
    }

    // The copy of the map a start finds (none, or the map's files would come from two: the test fails)
    fn found(root: &Path, maps: &Path, folder: &str, b: Battle) -> PathBuf {
        let Some(m) = mounts(root, maps, &b) else { return maps.join(folder) };
        let l: Vec<PathBuf> = m.iter().filter_map(|(p, at)| if at == "/maps" { Some(p.join(folder)) } else if at.eq_ignore_ascii_case(&format!("/maps/{}", folder)) { Some(p.clone()) } else { None }).filter(|p| p.is_dir()).collect();
        assert_eq!(l.len(), 1, "{:?}", m);
        l[0].clone()
    }

    fn lobby(folder: &str, hash: &str) -> Battle {
        let mut o = json!({ "Victory": "demoralization" });
        if !hash.is_empty() { o[KEY] = json!(format!("{}|{}", folder, hash)); }
        let (f, h) = of_setup(&json!({ "map": folder, "options": o }));
        Battle::Lobby(f, h)
    }

    // The TODO's case: a map of the lobby's folder name with other files is in the player's folder
    #[test]
    fn the_hosts_copy_beside_the_players() {
        let (root, maps) = scratch("beside");
        let mine = a_map(&maps, "Big.v0001", "another client's");
        a_map(&maps, "Else", "e");
        let before = all(&maps);
        let host = vault(5, "Big.v0001", "the host's");
        let hosts = { let at = root.join("host"); files_hash(&root, &a_map(&at, "Big.v0001", "the host's")).unwrap() };
        assert_ne!(files_hash(&root, &mine).unwrap(), hosts);
        assert!(mounts(&root, &maps, &lobby("Big.v0001", &hosts)).is_none(), "nothing of ours yet: mounted as ever");
        // the vault has another one than the host: nothing is put anywhere
        let r = get(&root, &maps, &vault(6, "Big.v0001", "a third one"), &hosts, false).unwrap();
        assert_eq!(r["differs"], true);
        assert!(copies(&root, &maps, "Big.v0001").len() == 1);
        // the vault has the host's
        let r = get(&root, &maps, &host, &hosts, false).unwrap();
        assert_eq!(r["aside"], "");
        assert_eq!(all(&maps), before, "the player's folder is only read");
        let ours = own_dir(&maps).join("Big.v0001");
        assert_eq!(found(&root, &maps, "Big.v0001", lobby("Big.v0001", &hosts)), ours);
        assert_eq!(found(&root, &maps, "Else", lobby("Big.v0001", &hosts)), maps.join("Else"), "the others are there still");
        // a host with the player's own copy; one whose launcher gives no hash; one with a third copy (the game's check decides)
        assert_eq!(found(&root, &maps, "Big.v0001", lobby("Big.v0001", &files_hash(&root, &mine).unwrap())), mine);
        assert_eq!(found(&root, &maps, "Big.v0001", lobby("Big.v0001", "")), ours);
        assert_eq!(found(&root, &maps, "Big.v0001", lobby("Big.v0001", &"0".repeat(64))), mine);
        // his own games stay on his own copy, until he picks the other
        assert_eq!(found(&root, &maps, "Big.v0001", Battle::Own), mine);
        assert!(in_use(&root, &maps).is_empty());
        choose(&root, "Big.v0001", true).unwrap();
        assert_eq!(found(&root, &maps, "Big.v0001", Battle::Own), ours);
        assert_eq!(picked(&root, &maps, "big.v0001").unwrap(), own_dir(&maps).join("big.v0001"));
        // a replay: the copy it names, whatever is picked; without a hash the player's own
        assert_eq!(found(&root, &maps, "Big.v0001", Battle::File("Big.v0001".into(), files_hash(&root, &mine).unwrap())), mine);
        assert_eq!(found(&root, &maps, "Big.v0001", Battle::File("Big.v0001".into(), hosts.clone())), ours);
        assert_eq!(found(&root, &maps, "Big.v0001", Battle::File("Big.v0001".into(), String::new())), mine);
        assert_eq!(get(&root, &maps, &host, &hosts, false).unwrap()["here"], true, "not fetched twice");
        let _ = fs::remove_dir_all(&root);
    }

    // What a replay and a save of a game begin with: no copy of the map named, unless in `options`
    fn a_replay(at: PathBuf, folder: &str, seed: u32, options: &[(&str, &str)]) -> PathBuf {
        let text = |t: &str| [&[1u8], t.as_bytes(), &[0]].concat();
        let blob = |b: Vec<u8>| [&(b.len() as u32).to_le_bytes()[..], &b].concat();
        let opts: Vec<u8> = options.iter().flat_map(|(k, v)| [text(k), text(v)].concat()).collect();
        let head = format!("Supreme Commander v1.50.3840\0\r\n\0Replay v1.9\r\n/maps/{}/x.scmap\0\r\n\x1a\0", folder);
        let all = [head.into_bytes(), blob(vec![4, 5]), blob([vec![4], text("Options"), vec![4], opts, vec![5, 5]].concat()), vec![0, 0, 0], seed.to_le_bytes().to_vec()].concat();
        fs::write(&at, all).unwrap();
        at
    }

    // A lobby without a hash is played on our copy; its replay and saves have none either, and opened on the player's own
    #[test]
    fn a_lobby_without_a_hash_is_remembered() {
        let (root, maps) = scratch("unsaid");
        let mine = a_map(&maps, "Big.v0001", "another client's");
        let ours = a_map(&own_dir(&maps), "Big.v0001", "the vault's");
        let setup = |o: Value| json!({ "map": "Big.v0001", "options": o });
        let game = |n: &str, seed: u32| a_replay(root.join(n), "Big.v0001", seed, &[("Victory", "demoralization")]);
        let opened = |f: &Path| found(&root, &maps, "Big.v0001", of_file(&root, f));
        let (one, old) = (game("LastGame.SCFAReplay", 7), game("old.SCFAReplay", 6));
        // the case itself: the battle on ours, its replay on the player's own (as one from before the record still does)
        assert_eq!(found(&root, &maps, "Big.v0001", lobby("Big.v0001", "")), ours);
        assert_eq!(opened(&one), mine);
        let (folder, files) = unsaid(&root, &maps, &setup(json!({}))).unwrap();
        assert_eq!(files, files_hash(&root, &ours).unwrap(), "the copy the start mounts");
        assert!(!remember(&root, &folder, &files, &a_replay(root.join("another.SCFAReplay"), "Else", 9, &[])), "not of this map");
        assert!(!remember(&root, &folder, &files, &root.join("none yet")));
        assert!(remember(&root, &folder, &files, &one));
        assert_eq!(opened(&one), ours);
        assert_eq!(opened(&game("my save.SCFASaveGame", 7)), ours, "a save of the same game, another name");
        assert_eq!(opened(&old), mine, "an old one opens as before");
        let named = |f: &Path| { let mut o = json!({ "Victory": "x" }); name_copy(&root, f, &mut o); o };
        assert_eq!(of_setup(&setup(named(&one))), ("Big.v0001".to_string(), files.clone()), "so a lobby to resume it, and the page, say it");
        assert_eq!(named(&old), json!({ "Victory": "x" }));
        // the next game, on the copy the player picked: each keeps its own, whatever is picked later
        choose(&root, "Big.v0001", false).unwrap();
        let (folder, files) = unsaid(&root, &maps, &setup(json!({ "Victory": "x" }))).unwrap();
        assert_eq!(files, files_hash(&root, &mine).unwrap());
        assert!(remember(&root, &folder, &files, &game("LastGame.SCFAReplay", 8)));
        choose(&root, "Big.v0001", true).unwrap();
        assert_eq!(opened(&one), mine);
        assert_eq!(opened(&game("Game_1.SCFAReplay", 7)), ours);
        // a file's own word goes before the record; a lobby that says its hash, a map that isn't here: nothing to keep
        let says = a_replay(root.join("says.SCFAReplay"), "Big.v0001", 7, &[(KEY, &format!("Big.v0001|{}", files))]);
        assert_eq!(opened(&says), mine);
        assert!(unsaid(&root, &maps, &setup(json!({ KEY: format!("Big.v0001|{}", files) }))).is_none());
        assert!(unsaid(&root, &maps, &json!({ "map": "SCMP_009" })).is_none());
        // only one copy here, and another client's comes later
        let first = a_map(&own_dir(&maps), "Isle", "ours");
        let (folder, files) = unsaid(&root, &maps, &json!({ "map": "Isle", "options": {} })).unwrap();
        let isle = a_replay(root.join("isle.SCFAReplay"), "Isle", 7, &[]);
        assert!(remember(&root, &folder, &files, &isle));
        a_map(&maps, "Isle", "his");
        assert_eq!(found(&root, &maps, "Isle", of_file(&root, &isle)), first);
        // the oldest go
        let many: Vec<Value> = (0..PLAYED).map(|i| json!([format!("m|{}", i), "h"])).collect();
        fs::write(played_file(&root), Value::Array(many).to_string()).unwrap();
        assert!(remember(&root, &folder, &files, &isle));
        assert_eq!((played(&root).len(), &played(&root)[0][0]), (PLAYED, &json!("m|1")));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn the_hash_is_of_the_files_that_count_and_names_its_map() {
        let (root, maps) = scratch("hash");
        let a = a_map(&maps, "A", "x");
        let h = files_hash(&root, &a).unwrap();
        fs::write(a.join("Thumbs.db"), "t").unwrap();
        fs::write(a.join("readme.txt"), "t").unwrap();
        assert_eq!(files_hash(&root, &a).unwrap(), h);
        assert_eq!(files_hash(&root, &a_map(&own_dir(&maps), "A", "x")).unwrap(), h, "the place makes no difference");
        fs::write(a.join("A_save.lua"), "longer than before").unwrap();
        assert_ne!(files_hash(&root, &a).unwrap(), h);
        let of = |v: &str| of_setup(&json!({ "map": "A", "options": { KEY: v } })).1;
        assert_eq!(of(&format!("a|{}", h)), h);
        assert_eq!(of(&format!("B|{}", h)), "", "left over from the map before");
        assert_eq!(of("A|short"), "");
        assert_eq!(of_setup(&json!({ "map": "A", "options": {} })).1, "");
        let _ = fs::remove_dir_all(&root);
    }

    // A map in our folder that somebody changed by hand is kept when another takes its place; one as the vault gave it is not
    #[test]
    fn what_makes_room_is_kept_when_changed() {
        let (root, maps) = scratch("room");
        let removed = maps.with_file_name("maps-removed");
        get(&root, &maps, &vault(1, "A", "one"), "", true).unwrap();
        assert!(get(&root, &maps, &vault(1, "A", "one"), "", true).unwrap_err().contains("already"));
        assert_eq!(get(&root, &maps, &vault(2, "A", "second"), "", true).unwrap()["aside"], "");
        assert!(!removed.exists());
        fs::write(own_dir(&maps).join("A").join("A_save.lua"), "his own work").unwrap();
        let said = get(&root, &maps, &vault(3, "A", "the third"), "", true).unwrap()["aside"].as_str().unwrap().to_string();
        assert!(said.starts_with("The map \"A\" made room for this one"), "{}", said);
        let kept = folders_in(&removed);
        assert_eq!(fs::read_to_string(kept[0].join("A_save.lua")).unwrap(), "his own work");
        // a download that is not what the vault's list says changes nothing
        let now = all(&own_dir(&maps));
        let mut wrong = vault(4, "A", "number four");
        wrong.0["sha256"] = json!("other");
        let sent = wrong.1.clone();
        assert!(from_vault(&root, &maps, &wrong.0, "", true, &|z| { fs::write(z, &sent).unwrap(); Ok("sha4".into()) }).unwrap_err().contains("SHA-256"));
        wrong.0["sha256"] = json!("sha4");
        wrong.0["content"] = json!("0".repeat(64));
        assert!(get(&root, &maps, &wrong, "", true).unwrap_err().contains("content hash"));
        assert_eq!(all(&own_dir(&maps)), now);
        // a lobby's copy handed over by the host's launcher is looked at too
        let new = a_map(&root.join("in"), "B", "b");
        assert!(put(&root, &maps, &new, &"0".repeat(64)).unwrap_err().contains("lobby's copy"));
        assert!(!own_dir(&maps).join("B").exists());
        let _ = fs::remove_dir_all(&root);
    }

    // The vault's zips carry one date for all their files: a newer copy of equal lengths looks like the older one by names, sizes and dates
    #[test]
    fn a_new_copy_of_equal_sizes_and_dates_is_read_again() {
        let (root, maps) = scratch("same");
        let ours = own_dir(&maps).join("A");
        let hash = |body: &str| files_hash(&root, &a_map(&root.join(body), "A", body)).unwrap();
        let (one, two) = (hash("one"), hash("two"));
        let looks = || all(&ours).into_iter().map(|(p, b, t)| (p, b.len(), t)).collect::<Vec<_>>();
        get(&root, &maps, &vault(1, "A", "one"), &one, false).unwrap();
        assert_eq!(files_hash(&root, &ours), Some(one.clone()));
        let before = looks();
        // (a lobby names the folder in its own capitals)
        assert!(exact(&root, &maps, "a", &one).is_some());
        assert_eq!(get(&root, &maps, &vault(2, "A", "two"), &two, false).unwrap()["aside"], "");
        assert_eq!(looks(), before, "the case itself: nothing but the bytes differs");
        assert_eq!(files_hash(&root, &ours), Some(two.clone()));
        assert!(exact(&root, &maps, "a", &two).is_some() && exact(&root, &maps, "a", &one).is_none());
        // back again, at once: as the vault gave it, so nothing is kept aside
        assert_eq!(get(&root, &maps, &vault(1, "A", "one"), &one, false).unwrap()["aside"], "");
        assert_eq!(files_hash(&root, &ours), Some(one));
        assert!(!maps.with_file_name("maps-removed").exists());
        let _ = fs::remove_dir_all(&root);
    }

    // Maps an older launcher put in the player's folder: they stay, play and are updated beside
    #[test]
    fn older_downloads_stay_and_work() {
        let (root, maps) = scratch("older");
        let old = vault(1, "Isle.v0001", "first");
        let there = a_map(&maps, "Isle.v0001", "first");
        vaultupdates::record_map_install(&root, "Isle.v0001", &old.0);
        assert_eq!(found(&root, &maps, "Isle.v0001", Battle::Own), there);
        assert!(get(&root, &maps, &old, "", true).unwrap_err().contains("already"), "not fetched a second time");
        assert_eq!(get(&root, &maps, &old, &files_hash(&root, &there).unwrap(), false).unwrap()["here"], true);
        let before = all(&maps);
        let new = vault(2, "Isle.v0002", "second");
        let list = json!({ "maps": [old.0.clone(), new.0.clone()] });
        assert_eq!(vaultupdates::map_updates_in(&root, &maps, &list).unwrap().len(), 1);
        vaultupdates::put_map_in(&root, &maps, &new.0, "Isle.v0001", &|z| { fs::create_dir_all(z.parent().unwrap()).unwrap(); fs::write(z, &new.1).unwrap(); Ok("sha2".into()) }).unwrap();
        assert_eq!(all(&maps), before);
        assert_eq!(found(&root, &maps, "Isle.v0002", Battle::Own), own_dir(&maps).join("Isle.v0002"));
        assert_eq!(found(&root, &maps, "Isle.v0001", Battle::Own), there);
        assert_eq!(vaultupdates::map_updates_in(&root, &maps, &list).unwrap().len(), 0, "told once");
        let _ = fs::remove_dir_all(&root);
    }

    // A lobby brought the new version beside the old one: the update stayed on offer and could never be applied
    #[test]
    fn an_update_that_is_here_already_is_done() {
        let (root, maps) = scratch("here");
        let own = own_dir(&maps);
        let v: Vec<_> = (1..5).map(|i| vault(i, &format!("Isle.v000{}", i), &format!("version {}", i))).collect();
        let offered = |n: usize| {
            let l = vaultupdates::map_updates_in(&root, &maps, &json!({ "maps": v[..n].iter().map(|x| x.0.clone()).collect::<Vec<_>>() })).unwrap();
            l.iter().map(|x| str_of(x, "installed").to_string()).collect::<Vec<_>>()
        };
        let press = |i: usize, old: &str| vaultupdates::put_map_in(&root, &maps, &v[i].0, old, &|z| { fs::create_dir_all(z.parent().unwrap()).unwrap(); fs::write(z, &v[i].1).unwrap(); Ok(str_of(&v[i].0, "sha256").to_string()) });
        let never = |_: &Path| -> Result<String, String> { panic!("nothing is to be fetched") };
        get(&root, &maps, &v[0], "", false).unwrap();
        get(&root, &maps, &v[1], "", false).unwrap();
        assert_eq!(offered(2), ["reforged:Isle.v0001"]);
        assert_eq!(vaultupdates::put_map_in(&root, &maps, &v[1].0, "reforged:Isle.v0001", &never).unwrap(), "");
        assert!(!own.join("Isle.v0001").exists() && own.join("Isle.v0002").is_dir());
        assert!(offered(2).is_empty(), "done");
        // two old ones of ours and a third version ("Update all"): one download, both go
        get(&root, &maps, &v[0], "", false).unwrap();
        assert_eq!(offered(3), ["reforged:Isle.v0001", "reforged:Isle.v0002"]);
        press(2, "reforged:Isle.v0001").unwrap();
        vaultupdates::put_map_in(&root, &maps, &v[2].0, "reforged:Isle.v0002", &never).unwrap();
        assert_eq!(folders_in(&own), [own.join("Isle.v0003")]);
        assert!(offered(3).is_empty());
        // the new one is in the player's folder (an older launcher put it there): ours goes, his folder is only read
        a_map(&maps, "Isle.v0004", "version 4");
        let his = all(&maps);
        assert_eq!(offered(4), ["reforged:Isle.v0003"]);
        vaultupdates::put_map_in(&root, &maps, &v[3].0, "reforged:Isle.v0003", &never).unwrap();
        assert!(folders_in(&own).is_empty() && offered(4).is_empty());
        // both are his: nothing there is ours to take out, so nothing is offered
        a_map(&maps, "Isle.v0003", "version 3");
        assert!(offered(4).is_empty());
        assert!(vaultupdates::map_record(&root).contains_key("Isle.v0003"), "known as the vault's");
        fs::remove_dir_all(maps.join("Isle.v0003")).unwrap();
        assert_eq!(all(&maps), his);
        // the new one is here with other files: the vault's is fetched as ever. One of ours changed by hand stays
        get(&root, &maps, &v[2], "", false).unwrap();
        fs::write(maps.join("Isle.v0004").join("Isle_save.lua"), "his own work").unwrap();
        fs::write(own.join("Isle.v0003").join("Isle_save.lua"), "his own work").unwrap();
        assert!(press(3, "reforged:Isle.v0003").unwrap_err().contains("was changed here"));
        assert!(own.join("Isle.v0003").is_dir());
        get(&root, &maps, &v[1], "", false).unwrap();
        press(3, "reforged:Isle.v0002").unwrap();
        assert!(own.join("Isle.v0004").is_dir() && !own.join("Isle.v0002").exists());
        let _ = fs::remove_dir_all(&root);
        // a map whose folder has no version in its name: the new one is the player's, in the folder of the same name; then the same
        // files under a new number
        let (root, maps) = scratch("here2");
        let his = a_map(&maps, "Lake", "second");
        let (one, two, again) = (vault(1, "Lake", "first"), vault(2, "Lake", "second"), vault(3, "Lake", "second"));
        let offered = |l: &[&Value]| vaultupdates::map_updates_in(&root, &maps, &json!({ "maps": l })).unwrap().len();
        get(&root, &maps, &one, "", false).unwrap();
        assert_eq!(offered(&[&one.0, &two.0]), 1);
        vaultupdates::put_map_in(&root, &maps, &two.0, "reforged:Lake", &never).unwrap();
        assert!(his.is_dir() && !own_dir(&maps).join("Lake").exists());
        assert_eq!(offered(&[&one.0, &two.0]), 0);
        fs::remove_dir_all(&his).unwrap();
        get(&root, &maps, &two, "", false).unwrap();
        assert_eq!(offered(&[&two.0, &again.0]), 1);
        vaultupdates::put_map_in(&root, &maps, &again.0, "reforged:Lake", &never).unwrap();
        assert!(own_dir(&maps).join("Lake").is_dir());
        assert_eq!(offered(&[&two.0, &again.0]), 0);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn the_list_shows_a_map_once() {
        let (root, maps) = scratch("list");
        let game = root.join("game");
        fs::create_dir_all(&game).unwrap();
        a_map(&maps, "A", "mine");
        a_map(&own_dir(&maps), "A", "ours");
        a_map(&own_dir(&maps), "B", "only ours");
        let list = |n: &str| {
            crate::catalog::build_all(&game, Some(&maps), None, &in_use(&root, &maps), &root.join(n)).unwrap();
            let text = fs::read_to_string(root.join(n).join("maps-data.js")).unwrap();
            let v: Value = serde_json::from_str(text[text.find('[').unwrap()..].trim().trim_end_matches(';')).unwrap();
            let l = v.as_array().unwrap().clone();
            l.iter().map(|m| (str_of(m, "folder").to_string(), str_of(m, "name").to_string(), m["ours"] == true)).collect::<std::collections::BTreeSet<_>>().into_iter().collect::<Vec<_>>()
        };
        let row = |a: &str, b: &str, c: bool| (a.to_string(), b.to_string(), c);
        assert_eq!(list("c1"), vec![row("A", "mine", false), row("B", "only ours", true)]);
        choose(&root, "A", true).unwrap();
        assert_eq!(list("c2"), vec![row("A", "ours", true), row("B", "only ours", true)]);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn paths_text_is_lua_and_names_each_folder() {
        let t = paths_text(&[(PathBuf::from("C:\\docs\\maps\\A \"b\""), "/maps/A".into()), (PathBuf::from("C:\\docs\\maps-reforged"), "/maps".into())]);
        assert!(t.contains("{ dir = \"C:\\\\docs\\\\maps\\\\A \\\"b\\\"\", mountpoint = \"/maps/A\" },\n        { dir = \"C:\\\\docs\\\\maps-reforged\", mountpoint = \"/maps\" },"), "{}", t);
        assert!(t.contains("local mine = \"My Games\\\\Gas Powered Games\\\\Supreme Commander Forged Alliance\\\\maps\""), "{}", t);
    }
}
