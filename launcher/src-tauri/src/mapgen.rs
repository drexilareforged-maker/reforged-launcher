// The map generator (launcher 0.19.0; builder mapgen, 2026-12-11; Q4 of archive/faf-parity/PLAN.md, the clean-room
// notes archive/faf-clean-room/mapgen.md): the community's map generator, the Neroxis Map Generator project (MIT; Java,
// its standalone build carrying its own runtime), used as it is, as a separate program. Nothing of it is shipped: each
// player's launcher downloads the exact release a content manifest names (launcher/content/mapgen-<version>.json, kind
// "tool" with a "mapgen" part) from the project's GitHub release, checks its SHA-256 before anything is unpacked
// (main.rs install_content), and unpacks it into engines/neroxis-mapgen/<version>/app, the archive kept beside it.
//
// One map for every player: a generated map's name holds everything that made it (the generator's version, its seed
// and its options, base-32), so the same name gives the byte-identical map on every PC (checked here: the same name
// twice, into two folders, every file's SHA-256 equal). Only the name travels: a lobby's setup, a LAN game's listing, a
// replay's header. Each player's launcher makes the map itself from the name; no map file passes between players, so
// the server's lobby rule (vault maps and approved mods only, server/src/safety.rs) stays as it is.
//
// Where the maps go: <project>/maps-generated, a folder of their own (play/paths.lua's GeneratedMaps, written at every
// launch by the engine manifest; play/init_play.lua mounts it at /maps after the game's maps and the player's). With a
// game build whose init file doesn't mount it yet, the player's own maps folder instead (the game mounts that one).
//
// The art check: five of the generator's thirteen biomes (Brimstone, EarlyAutumn, Prayer, Sunset, WindingRiver) name
// textures, props or a terrain shader that only FAF's own game files have. Every map made is checked before it is kept:
// each game path its .scmap and Lua files name must be in the original game's archives (or in the map's own folder), and
// its terrain shader one the original game has. A new map with a random seed that fails is made again with another
// (up to 8 times); a map made from a name, or with a fixed seed, that fails is not kept, and the player is told why. The
// custom style's biome list offers only the eight the original game has.
//
// The unit check (launcher 0.23.4 fix-mapgen): the generator's save file (<name>_save.lua) places units, the wrecks of its
// Navy wrecks, Neutral and Battle prop styles among them, and some are blueprints only FAF's own game data has (ZRB9503,
// ZEB9503, ZSB9503, ZAB9503): the original game stops loading the map ("Invalid blueprint id"). Every map kept is made
// loadable by taking those unit entries out of its save file (strip_unknown_units): an entry whose id has no
// units/<id>/<id>_unit.bp in the game's archives. It is a pure function of the generator's file and of the game's archives,
// so every PC with the original game ends with the same bytes, and a map with no such unit is not touched at all (a PC
// without this fix makes the same bytes for those maps). Maps made earlier by a launcher without it are repaired once a
// start (repair_generated), the same function, so a second run changes nothing.
//
// Linux (later): the same code; a manifest with "os": "linux" for neroxis-generator-linux-<v>.tar.gz (67,720,119
// bytes, SHA-256 df6cec597ca9db8cb9b51245c3a6103f0a4fe3c8cfd7041519d76d160dce9955 for 1.23.0), its "exe" bin/neroxis-
// generator and its "cwd" lib (its Java options name runtime/ by a path from the working folder, as on Windows, where
// the working folder is the one with neroxis-generator.exe). There it is stopped by its process id (kill -9): to be
// checked with the Linux build, as is the download's unpacking (a .tar.gz, by the system's tar).
//
// Commands (the page's api.js):
//   mapgen_info              the generator versions this launcher knows, which are downloaded, the folder, the biomes
//                            left out; generated maps unused for 30 days are removed (once a start)
//   mapgen_lists version     the generator's own option lists (asked of it once, kept in launcher/cache)
//   mapgen_make config       a new map ({ spawns, teams, size, visibility, seed?, symmetry?, style? | custom?, count })
//                            or the map of a name ({ name }); then the map catalog made again
//   mapgen_used name         a generated map played (kept from the 30-day clean-up)
use crate::online::{ok, root_of};
use crate::{fill, find_game, load_dir, make_catalog_full, str_of, App, Base};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

pub const PREFIX: &str = "neroxis_map_generator_";
/// The biomes the original game has every file of (checked 2026-12-11 against the install's archives, one map each)
pub const SAFE_BIOMES: [&str; 8] = ["CRYSTALLINE", "DESERT", "FRITHEN", "MARS", "MOONLIGHT", "STONES", "SYRTIS", "WONDER"];
/// The biomes that need FAF's own art (its Ancient-Earth environment, a mirrored sky cube, the Terrain250 shader and its
/// wave textures), never offered
pub const LEFT_OUT: [&str; 5] = ["BRIMSTONE", "EARLYAUTUMN", "PRAYER", "SUNSET", "WINDINGRIVER"];
/// The original game's terrain shaders a map may name (its effects/terrain.fx)
const SHADERS: [&str; 2] = ["TTerrain", "TTerrainXP"];
const VISIBILITY: [&str; 3] = ["tournament", "blind", "unexplored"];
/// A generated map not played or made for this long is removed (it is made again from its name when needed)
pub const KEEP_DAYS: u64 = 30;
/// One map's time at most (FAF's client: 3 minutes)
const LIMIT_PER_MAP: Duration = Duration::from_secs(180);
const REROLLS: u32 = 8;
#[cfg(windows)]
const BELOW_NORMAL: u32 = 0x0000_4000;

static ONE: Mutex<()> = Mutex::new(());
static ARCHIVES: Mutex<Option<(PathBuf, Arc<HashSet<String>>)>> = Mutex::new(None);
static CLEANED: Mutex<bool> = Mutex::new(false);

// --- the name ---

/// What a generated map's name says: its generator's version, and its options as the generator wrote them (spawns,
/// size / 64, teams, then for casual maps the symmetry and style, for the competitive types the type); a time part
/// only for the competitive types (tournament, blind, unexplored)
#[derive(Debug, PartialEq)]
pub struct Name {
    pub version: String,
    pub options: Vec<u8>,
    pub timed: bool,
}

fn b32(s: &str) -> Option<Vec<u8>> {
    let (mut bits, mut n, mut out) = (0u32, 0u32, Vec::new());
    for c in s.bytes() {
        let v = match c {
            b'a'..=b'z' => c - b'a',
            b'2'..=b'7' => c - b'2' + 26,
            _ => return None,
        };
        bits = (bits << 5) | v as u32;
        n += 5;
        if n >= 8 {
            n -= 8;
            out.push((bits >> n) as u8);
            bits &= (1 << n) - 1;
        }
    }
    Some(out)
}

fn b32_part(s: &str, max: usize) -> bool {
    !s.is_empty() && s.len() <= max && s.bytes().all(|c| c.is_ascii_lowercase() || (b'2'..=b'7').contains(&c))
}

pub fn version_of(v: &str) -> Option<(u32, u32, u32)> {
    let p: Vec<&str> = v.split('.').collect();
    if p.len() != 3 || p.iter().any(|x| x.is_empty() || x.len() > 4 || !x.bytes().all(|b| b.is_ascii_digit())) {
        return None;
    }
    Some((p[0].parse().ok()?, p[1].parse().ok()?, p[2].parse().ok()?))
}

/// The name read, or None when it isn't a generated map's name as the generator writes them (lower case,
/// neroxis_map_generator_<version>_<seed>_<options>[_<time>])
pub fn parse_name(name: &str) -> Option<Name> {
    let rest = name.strip_prefix(PREFIX)?;
    let parts: Vec<&str> = rest.split('_').collect();
    if !(3..=4).contains(&parts.len()) || version_of(parts[0]).is_none() || !b32_part(parts[1], 13) || !b32_part(parts[2], 20) {
        return None;
    }
    if parts.len() == 4 && !b32_part(parts[3], 13) {
        return None;
    }
    Some(Name { version: parts[0].to_string(), options: b32(parts[2])?, timed: parts.len() == 4 })
}

pub fn is_generated(folder: &str) -> bool {
    parse_name(folder).is_some()
}

/// The name's facts for the page: version, spawns, size in map units, teams, type
pub fn name_facts(name: &str) -> Option<Value> {
    let n = parse_name(name)?;
    let at = |i: usize, d: u32| n.options.get(i).map(|&b| b as u32).unwrap_or(d);
    let kind = if n.timed { VISIBILITY.get(at(3, 0) as usize).copied().unwrap_or("tournament") } else { "casual" };
    Some(json!({ "version": n.version, "spawns": at(0, 6), "size": at(1, 8) * 64, "teams": at(2, 2), "visibility": kind }))
}

// --- the manifests: one a version, this PC's system ---

fn os_ok(c: &Value) -> bool {
    c.get("os").and_then(Value::as_str).map_or(true, |o| o == std::env::consts::OS)
}

pub fn manifests(root: &Path) -> Vec<Value> {
    let mut list: Vec<Value> = load_dir(&root.join("launcher").join("content"))
        .into_iter()
        .filter_map(|(_, r)| r.ok())
        .filter(|c| c.get("mapgen").map_or(false, Value::is_object) && os_ok(c) && version_of(str_of(c, "version")).is_some())
        .collect();
    list.sort_by_key(|c| std::cmp::Reverse(version_of(str_of(c, "version"))));
    list
}

fn manifest_for(root: &Path, version: &str) -> Result<Value, String> {
    let all = manifests(root);
    if let Some(m) = all.iter().find(|c| str_of(c, "version") == version) {
        return Ok(m.clone());
    }
    let newest = all.first().map(|c| str_of(c, "version").to_string()).unwrap_or_default();
    match (version_of(version), version_of(&newest)) {
        (Some(v), Some(n)) if v > n => Err(format!("This map was made by map generator {}. This launcher has {}: update the launcher to make it.", version, newest)),
        (Some(_), Some(_)) => Err(format!("This map was made by map generator {}, which this launcher no longer has ({} now).", version, newest)),
        _ => Err("This launcher has no map generator.".into()),
    }
}

// (the program and its folder, from the manifest's placeholders)
fn program(root: &Path, m: &Value) -> Result<(PathBuf, PathBuf), String> {
    let v = Base::light(root).vars();
    let g = &m["mapgen"];
    let exe = PathBuf::from(fill(str_of(g, "exe"), &v)?);
    let cwd = PathBuf::from(fill(str_of(g, "cwd"), &v)?);
    let engines = root.join("engines");
    if !crate::inside(&engines, &exe) || !crate::inside(&engines, &cwd) {
        return Err("The map generator's manifest names a program outside the engines folder.".into());
    }
    Ok((exe, cwd))
}

// --- the folder ---

/// Whether the game build mounts <project>/maps-generated (its init file reads GeneratedMaps); no init file yet (the
/// game not installed): taken as yes, a build that comes from now on does
fn game_mounts_it(root: &Path) -> bool {
    match fs::read_to_string(root.join("releases").join("play").join("init_play.lua")) {
        Ok(t) => t.contains("GeneratedMaps"),
        Err(_) => true,
    }
}

pub fn generated_dir(root: &Path) -> PathBuf {
    if game_mounts_it(root) {
        return root.join("maps-generated");
    }
    // (TODO 253: our own maps folder, no longer the player's, where another client may make the same map with other files)
    crate::player_maps().map(|m| crate::mapcopies::own_dir(&m)).unwrap_or_else(|| root.join("maps-generated"))
}

/// (TODO 253) A generated map that is only in the player's maps folder (an older launcher put it there, or another client): copied to
/// ours and made as ours are, so that every player's is the same. The one it is a copy of stays as it is
fn adopt(root: &Path, map: &str) {
    let to = generated_dir(root).join(map);
    let Some(from) = crate::player_maps().map(|m| m.join(map)).filter(|f| crate::folders::shared_on(root, "maps") && f.is_dir() && !game_mounts_it(root)) else { return };
    if to.exists() {
        return;
    }
    let part = to.with_file_name(".adopting").join(map);
    let _ = fs::remove_dir_all(&part);
    let done = copy_folder(&from, &part).and_then(|_| {
        let game = find_game(Some(root)).map(|(d, _)| d).ok_or("the game was not found")?;
        strip_unknown_units(&part, map, &game_files(&game))?;
        sc64_online::place::rename(&part, &to).map_err(|e| e.to_string())
    });
    let _ = fs::remove_dir_all(part.parent().unwrap_or(&part));
    if let Err(e) = done {
        crate::diag::log(root, &format!("map generator: {} could not be copied to {}: {}", map, to.display(), e));
    }
}

fn copy_folder(from: &Path, to: &Path) -> Result<(), String> {
    fs::create_dir_all(to).map_err(|e| format!("{}: {}", to.display(), e))?;
    for e in fs::read_dir(from).map_err(|e| format!("{}: {}", from.display(), e))?.flatten() {
        let (p, t) = (e.path(), to.join(e.file_name()));
        if p.is_dir() {
            copy_folder(&p, &t)?;
        } else {
            fs::copy(&p, &t).map_err(|e| format!("{}: {}", p.display(), e))?;
        }
    }
    Ok(())
}

/// The folder only when it is <project>/maps-generated: the catalog's third source
pub fn own_dir(root: &Path) -> Option<PathBuf> {
    game_mounts_it(root).then(|| root.join("maps-generated"))
}

// --- the art check ---

// The names in a zip (the game's .scd archives are zips): its central directory read, nothing unpacked
fn zip_names(path: &Path) -> std::io::Result<Vec<String>> {
    use std::io::{Seek, SeekFrom};
    let bad = || std::io::Error::new(std::io::ErrorKind::InvalidData, "not a zip");
    let mut f = fs::File::open(path)?;
    let len = f.metadata()?.len();
    let tail = len.min(65_557);
    f.seek(SeekFrom::Start(len - tail))?;
    let mut buf = vec![0u8; tail as usize];
    f.read_exact(&mut buf)?;
    let at = (0..buf.len().saturating_sub(21)).rev().find(|&i| buf[i..i + 4] == [0x50, 0x4b, 5, 6]).ok_or_else(bad)?;
    let u16_at = |b: &[u8], i: usize| b.get(i..i + 2).map(|x| u16::from_le_bytes([x[0], x[1]]) as usize);
    let u32_at = |b: &[u8], i: usize| b.get(i..i + 4).map(|x| u32::from_le_bytes([x[0], x[1], x[2], x[3]]) as u64);
    let count = u16_at(&buf, at + 10).ok_or_else(bad)?;
    let size = u32_at(&buf, at + 12).ok_or_else(bad)?;
    let offset = u32_at(&buf, at + 16).ok_or_else(bad)?;
    if offset + size > len || size > 256 << 20 {
        return Err(bad());
    }
    f.seek(SeekFrom::Start(offset))?;
    let mut cd = vec![0u8; size as usize];
    f.read_exact(&mut cd)?;
    let mut names = Vec::with_capacity(count);
    let mut i = 0;
    while names.len() < count && cd.get(i..i + 4) == Some(&[0x50, 0x4b, 1, 2]) {
        let (Some(nl), Some(el), Some(cl)) = (u16_at(&cd, i + 28), u16_at(&cd, i + 30), u16_at(&cd, i + 32)) else { break };
        let Some(name) = cd.get(i + 46..i + 46 + nl) else { break };
        names.push(String::from_utf8_lossy(name).into_owned());
        i += 46 + nl + el + cl;
    }
    Ok(names)
}

/// Every file in the game's own archives (gamedata/*.scd), as "/path/in/lower/case"; read once a start
fn game_files(game: &Path) -> Arc<HashSet<String>> {
    let mut kept = ARCHIVES.lock().unwrap_or_else(|p| p.into_inner());
    if let Some((g, set)) = kept.as_ref() {
        if g == game {
            return set.clone();
        }
    }
    let mut set = HashSet::new();
    for e in fs::read_dir(game.join("gamedata")).into_iter().flatten().flatten() {
        let p = e.path();
        if p.extension().map_or(false, |x| x.eq_ignore_ascii_case("scd")) {
            for n in zip_names(&p).unwrap_or_default() {
                set.insert(format!("/{}", n.replace('\\', "/").to_ascii_lowercase()));
            }
        }
    }
    let set = Arc::new(set);
    *kept = Some((game.to_path_buf(), set.clone()));
    set
}

/// What a map made needs that the game lacks: every game path its files name not in the game's archives nor in its own
/// folder, and a terrain shader the original game doesn't have. Empty: the original game has all of it.
pub fn missing_art(dir: &Path, name: &str, have: &HashSet<String>) -> Vec<String> {
    let paths = regex::bytes::Regex::new(r"(?i-u)/(?:env|textures|maps|lua|meshes|effects|units|props)/[\x20-\x7e]+?\.(?:dds|bp|fx|scmap|lua)").unwrap();
    let shader = regex::bytes::Regex::new(r"(?-u)(?:^|[^A-Za-z0-9_])(T?Terrain[A-Za-z0-9]*)\x00").unwrap();
    let own = format!("/maps/{}/", name.to_ascii_lowercase());
    let mut missing = Vec::new();
    let mut seen = HashSet::new();
    for e in fs::read_dir(dir).into_iter().flatten().flatten() {
        let file = e.file_name().to_string_lossy().to_ascii_lowercase();
        if !(file.ends_with(".scmap") || file.ends_with(".lua")) || !e.path().is_file() {
            continue;
        }
        let Ok(bytes) = fs::read(e.path()) else { continue };
        for m in paths.find_iter(&bytes) {
            let p = String::from_utf8_lossy(m.as_bytes()).replace('\\', "/");
            let low = p.to_ascii_lowercase();
            if !seen.insert(low.clone()) {
                continue;
            }
            let there = match low.strip_prefix(&own) {
                Some(rest) => !rest.split('/').any(|x| x == "..") && dir.join(rest).is_file(),
                None => have.contains(&low),
            };
            if !there {
                missing.push(p);
            }
        }
        if file.ends_with(".scmap") {
            for c in shader.captures_iter(&bytes) {
                let s = String::from_utf8_lossy(&c[1]).into_owned();
                if !SHADERS.contains(&s.as_str()) && seen.insert(s.clone()) {
                    missing.push(format!("the terrain shader {}", s));
                }
            }
        }
    }
    missing
}

// --- the units check ---

/// Whether the original game has this unit's blueprint (units/<id>/<id>_unit.bp in its archives; `have` is lower case)
fn game_has_unit(have: &HashSet<String>, id: &str) -> bool {
    let id = id.to_ascii_lowercase();
    have.contains(&format!("/units/{0}/{0}_unit.bp", id))
}

// (a unit entry's type line, in the save's Armies part: type = 'uel0001',)
fn unit_type_of(line: &str) -> Option<&str> {
    let rest = line.trim().strip_prefix("type = '")?;
    let end = rest.find('\'')?;
    let (id, tail) = rest.split_at(end);
    (!id.is_empty() && matches!(tail.trim_start_matches('\'').trim(), "" | ",")).then_some(id)
}

/// A save file with every unit entry whose blueprint the game lacks taken out, and those ids (in file order). An entry is
/// `['name'] = {` then `type = 'id',` ... down to its closing brace, in the Armies part. Nothing else is touched, not even
/// the line endings; no unknown unit: the same bytes back.
pub fn drop_unknown_units(save: &[u8], have: &HashSet<String>) -> (Vec<u8>, Vec<String>) {
    let lines: Vec<&[u8]> = save.split_inclusive(|&b| b == b'\n').collect();
    let braces = |l: &[u8]| l.iter().fold(0i32, |d, &b| d + (b == b'{') as i32 - (b == b'}') as i32);
    let text = |l: &[u8]| String::from_utf8_lossy(l).into_owned();
    let (mut out, mut gone) = (Vec::with_capacity(save.len()), Vec::new());
    let (mut armies, mut i) = (false, 0);
    while i < lines.len() {
        let t = text(lines[i]);
        let t = t.trim();
        if !armies {
            armies = t.starts_with("Armies = {");
        } else if t.starts_with("['") && t.ends_with("] = {") && i + 1 < lines.len() {
            let next = text(lines[i + 1]);
            if let Some(id) = unit_type_of(&next) {
                let (mut depth, mut j) = (braces(lines[i]), i);
                while depth > 0 && j + 1 < lines.len() {
                    j += 1;
                    depth += braces(lines[j]);
                }
                if !game_has_unit(have, id) {
                    gone.push(id.to_string());
                    i = j + 1;
                    continue;
                }
            }
        }
        out.extend_from_slice(lines[i]);
        i += 1;
    }
    (out, gone)
}

/// The unit check of one map's folder: its save file written again without the units the game lacks. Returns their ids
/// (empty: the file is as the generator wrote it). An error when the game's archives could not be read (then no unit would
/// be found, and every one would be taken out).
pub fn strip_unknown_units(dir: &Path, name: &str, have: &HashSet<String>) -> Result<Vec<String>, String> {
    if !game_has_unit(have, "uel0001") {
        return Err("The original game's files could not be read, so the map's units could not be checked.".into());
    }
    let file = dir.join(format!("{}_save.lua", name));
    let Ok(bytes) = fs::read(&file) else { return Ok(Vec::new()) };
    let (out, gone) = drop_unknown_units(&bytes, have);
    if !gone.is_empty() {
        fs::write(&file, out).map_err(|e| format!("Could not write {}: {}", file.display(), e))?;
    }
    Ok(gone)
}

// The marker-name rule (fix-launcher2, item 28; the notes work/handoff/fix-mapgen.md section 5, loudmarkers.md): the generator
// (Neroxis 1.23.0) writes its Large Expansion Area markers AND its Expansion Area markers under the same names (`['Large
// Expansion Area 0']`, `... 0 sym 0`, ...), the second group, of type `Expansion Area`, after the first. In a Lua table the
// later entry replaces the earlier one, so the game sees only the second group: every Large Expansion Area is gone (61 of
// 103 test maps; the original AI's start-location helper and LOUD's expansion builders look for them). The fix is to name the
// second group what its type says (`['Expansion Area 0']`): `rename_expansion_markers`, a pure function of the save file.
//
// WHY IT NEEDS A RULE. The change makes the markers the AI reads differ from what a launcher without it gives for the same
// map name (every PC makes the map itself from its name). Anything that reads the markers (the original AI, LOUD) then plays
// differently on the two, and a lobby with such an AI would desync. So all PCs of one battle must do the same thing. The
// server already refuses a start when the members' game builds differ (server/src/lobby.rs, "both need the same"), so the rule
// is keyed to the GAME BUILD: games of build ui-84 and later (MARKER_RULE_FROM_BUILD) are played on maps with the names fixed,
// older builds on the maps as the generator wrote them. `apply_marker_rule` makes the map's folder as the rule says just
// before every start of a game on it (Skirmish, an online lobby's start, a rejoin). A map of a name made by an older
// launcher is the same bytes as before up to that moment. The one gap left: a PC with game ui-84 or later but a launcher
// without this code (the game updated, the launcher not yet): the launcher's update comes in the same sitting as the game's
// (the manifest carries both), and the release notes say so.
pub const MARKER_RULE_FROM_BUILD: u32 = 84;

/// "ui-84" -> 84 (a build name the launcher does not know gives None)
pub fn build_number(build: &str) -> Option<u32> {
    build.trim().strip_prefix("ui-")?.chars().take_while(char::is_ascii_digit).collect::<String>().parse().ok()
}

/// A save file with the second group of expansion markers named by its type: an entry `['Large Expansion Area N'] = {` whose
/// type is `Expansion Area` becomes `['Expansion Area N']`. Only when no such name is in the file already (never seen); every
/// other byte is kept, line endings too; no clashing name: the same bytes back. Returns the entries renamed.
pub fn rename_expansion_markers(save: &[u8]) -> (Vec<u8>, usize) {
    let Ok(text) = std::str::from_utf8(save) else { return (save.to_vec(), 0) };
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let key_of = |l: &str| -> Option<(usize, String)> {
        let t = l.trim_end();
        let rest = t.trim_start();
        let inner = rest.strip_prefix("['")?.strip_suffix("'] = {")?;
        (!inner.contains('\'')).then(|| (t.len() - rest.len(), inner.to_string()))
    };
    let keys: HashSet<String> = lines.iter().filter_map(|l| key_of(l)).map(|k| k.1).collect();
    let mut out = String::with_capacity(text.len());
    let (mut renamed, mut i) = (0usize, 0usize);
    while i < lines.len() {
        let mut line = lines[i].to_string();
        if let Some((indent, key)) = key_of(lines[i]).filter(|k| k.1.starts_with("Large Expansion Area")) {
            // the entry ends at its closing brace at the same indent (its fields are flat); it is of type Expansion Area?
            let close = format!("{}}},", " ".repeat(indent));
            let end = (i + 1..lines.len().min(i + 16)).find(|&j| lines[j].trim_end() == close);
            let new_key = key.replacen("Large Expansion Area", "Expansion Area", 1);
            if let Some(end) = end {
                let is_exp = lines[i + 1..end].iter().any(|l| l.trim() == "['type'] = STRING( 'Expansion Area' ),");
                if is_exp && !keys.contains(&new_key) {
                    line = lines[i].replacen(&format!("['{}']", key), &format!("['{}']", new_key), 1);
                    renamed += 1;
                }
            }
        }
        out.push_str(&line);
        i += 1;
    }
    (out.into_bytes(), renamed)
}

/// The rule for one generated map's folder before a game starts on it: with game build ui-84 or later, its markers named as
/// above. Returns the entries renamed (0: not a generated map, an older game build, nothing to rename, or no such folder).
/// Written whole through a file beside it, so a game that reads it never sees half a file.
pub fn apply_marker_rule(root: &Path, map: &str) -> usize {
    if is_generated(map) {
        adopt(root, map);
    }
    if !is_generated(map) || !build_number(&crate::online::game_version_pub(root)).map_or(false, |b| b >= MARKER_RULE_FROM_BUILD) {
        return 0;
    }
    let file = generated_dir(root).join(map).join(format!("{}_save.lua", map));
    let Ok(bytes) = fs::read(&file) else { return 0 };
    let (out, n) = rename_expansion_markers(&bytes);
    if n == 0 {
        return 0;
    }
    let tmp = file.with_extension("lua.rule-tmp");
    if fs::write(&tmp, &out).is_err() || fs::rename(&tmp, &file).is_err() {
        let _ = fs::remove_file(&tmp);
        return 0;
    }
    n
}


/// The generated maps made before this check: each repaired (strip_unknown_units); not while a game of ours runs (it may
/// be on one). Returns (maps repaired, units taken out).
pub fn repair_generated(root: &Path, game_running: bool) -> (usize, usize) {
    if game_running {
        return (0, 0);
    }
    let dir = generated_dir(root);
    let names = generated_in(&dir);
    let Some(game) = (!names.is_empty()).then(|| find_game(Some(root))).flatten().map(|(d, _)| d) else { return (0, 0) };
    let have = game_files(&game);
    let (mut maps, mut units) = (0, 0);
    for name in names {
        if let Ok(gone) = strip_unknown_units(&dir.join(&name), &name, &have) {
            if !gone.is_empty() {
                maps += 1;
                units += gone.len();
            }
        }
    }
    (maps, units)
}

// --- running it ---

fn kill_tree(pid: u32) {
    #[cfg(windows)]
    {
        let mut c = Command::new("taskkill");
        c.args(["/T", "/F", "/PID", &pid.to_string()]);
        let _ = crate::hidden(&mut c).output();
    }
    #[cfg(not(windows))]
    {
        let _ = Command::new("kill").args(["-9", &pid.to_string()]).output();
    }
}

/// The generator run in its own folder, hidden, below normal priority, stopped (with the program it starts) after
/// `limit`: (its output, its error output)
fn run(exe: &Path, cwd: &Path, args: &[String], limit: Duration) -> Result<(String, String), String> {
    let mut c = Command::new(exe);
    c.args(args).current_dir(cwd).env("NO_COLOR", "1").stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    #[cfg(windows)]
    c.creation_flags(crate::CREATE_NO_WINDOW | BELOW_NORMAL);
    let mut child = c.spawn().map_err(|e| format!("The map generator could not be started ({}): {}", exe.display(), e))?;
    let reader = |s: Option<Box<dyn Read + Send>>| {
        std::thread::spawn(move || {
            let mut out = Vec::new();
            if let Some(mut s) = s {
                let _ = s.read_to_end(&mut out);
            }
            String::from_utf8_lossy(&out).into_owned()
        })
    };
    let out = reader(child.stdout.take().map(|s| Box::new(s) as Box<dyn Read + Send>));
    let err = reader(child.stderr.take().map(|s| Box::new(s) as Box<dyn Read + Send>));
    let t0 = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if t0.elapsed() > limit => {
                kill_tree(child.id());
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("The map generator didn't finish within {} minutes, so it was stopped.", limit.as_secs() / 60));
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(100)),
            Err(e) => return Err(format!("The map generator: {}", e)),
        }
    }
    Ok((out.join().unwrap_or_default(), err.join().unwrap_or_default()))
}

// (what the generator said when it made nothing: its first line that isn't its usage text)
fn said(out: &str, err: &str) -> String {
    let skip = ["Usage:", "stty", "Starting pipeline", "Pipeline completed"];
    err.lines()
        .chain(out.lines())
        .map(str::trim)
        .find(|l| !l.is_empty() && !skip.iter().any(|s| l.starts_with(s)) && !l.starts_with('['))
        .unwrap_or("it made no map")
        .chars()
        .take(300)
        .collect()
}

// (an option's value: one of the generator's own words)
fn word(v: &Value) -> Option<String> {
    let s = v.as_str()?.trim();
    (!s.is_empty() && s.len() <= 40 && s.bytes().all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')).then(|| s.to_string())
}

/// The generator's arguments for a new map, from the page's choices, each checked: (arguments, how many, fixed seed)
pub fn new_map_args(c: &Value, lists: Option<&Value>) -> Result<(Vec<String>, u32, bool), String> {
    let num = |k: &str, d: u64| c.get(k).and_then(Value::as_u64).unwrap_or(d);
    let (spawns, teams, size) = (num("spawns", 6), num("teams", 2), num("size", 512));
    if !(2..=16).contains(&spawns) {
        return Err("Spawns: 2 to 16.".into());
    }
    if teams == 1 || teams > 16 || (teams > 0 && spawns % teams != 0) {
        return Err(format!("{} spawns can't be shared among {} teams.", spawns, teams));
    }
    if size % 64 != 0 || !(256..=1024).contains(&size) {
        return Err("Map size: 5 km to 20 km, in steps of 1.25 km.".into());
    }
    let count = num("count", 1).clamp(1, 10) as u32;
    let mut a = vec![format!("--spawn-count={}", spawns), format!("--num-teams={}", teams), format!("--map-size={}", size)];
    let kind = str_of(c, "visibility").to_ascii_lowercase();
    let listed = |list: &str, w: &str| lists.and_then(|l| l.get(list)).and_then(Value::as_array).map_or(true, |l| l.iter().any(|x| x.as_str() == Some(w)));
    if VISIBILITY.contains(&kind.as_str()) {
        if ["seed", "symmetry", "style", "custom"].iter().any(|k| c.get(*k).map_or(false, |v| !v.is_null())) {
            return Err("A tournament, blind or unexplored map is random in everything but its spawns, teams and size.".into());
        }
        a.push(format!("--visibility={}", kind.to_ascii_uppercase()));
        if count > 1 {
            a.push(format!("--num-to-generate={}", count));
        }
        return Ok((a, count, false));
    }
    if !(kind.is_empty() || kind == "casual") {
        return Err("No such kind of map.".into());
    }
    let seed = match c.get("seed") {
        None | Some(Value::Null) => None,
        Some(v) => Some(
            v.as_i64()
                .or_else(|| v.as_str().and_then(|s| s.trim().parse::<i64>().ok()))
                .ok_or("The seed is a whole number (up to 19 digits, may be negative).")?,
        ),
    };
    if let Some(s) = seed {
        a.push(format!("--seed={}", s));
    }
    if let Some(v) = c.get("symmetry").filter(|v| !v.is_null()) {
        let w = word(v).filter(|w| listed("symmetries", w)).ok_or("No such symmetry.")?;
        a.push(format!("--terrain-symmetry={}", w));
    }
    let custom = c.get("custom").filter(|v| v.is_object());
    if let Some(v) = c.get("style").filter(|v| !v.is_null()) {
        if custom.is_some() {
            return Err("A map style or a custom style, not both.".into());
        }
        let w = word(v).filter(|w| listed("styles", w)).ok_or("No such map style.")?;
        a.push(format!("--style={}", w));
    }
    if let Some(cs) = custom {
        for (key, list, flag) in [("biome", "biomes", "--biome"), ("terrain", "terrain_styles", "--terrain-style"),
                                  ("resource", "resource_styles", "--resource-style"), ("prop", "prop_styles", "--prop-style")] {
            if let Some(v) = cs.get(key).filter(|v| !v.is_null()) {
                let w = word(v).filter(|w| listed(list, w)).ok_or(format!("No such {} style.", key))?;
                if key == "biome" && !SAFE_BIOMES.contains(&w.as_str()) {
                    return Err(format!("The biome {} needs art the original game doesn't have.", w));
                }
                a.push(format!("{}={}", flag, w));
            }
        }
        for (key, flag) in [("reclaim", "--reclaim-density"), ("resources", "--resource-density")] {
            if let Some(v) = cs.get(key).filter(|v| !v.is_null()) {
                let d = v.as_f64().filter(|d| (0.0..=1.0).contains(d)).ok_or("A density is from 0 to 1.")?;
                a.push(format!("{}={}", flag, d));
            }
        }
    }
    let count = if seed.is_some() { 1 } else { count };
    if count > 1 {
        a.push(format!("--num-to-generate={}", count));
    }
    Ok((a, count, seed.is_some()))
}

fn generated_in(dir: &Path) -> Vec<String> {
    let mut v: Vec<String> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().is_dir())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| is_generated(n))
        .collect();
    v.sort();
    v
}

fn used_file(root: &Path) -> PathBuf {
    root.join("launcher").join("cache").join("mapgen-used.json")
}

fn now_s() -> u64 {
    SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

pub fn note_used(root: &Path, names: &[String]) {
    let file = used_file(root);
    let mut v: serde_json::Map<String, Value> = fs::read_to_string(&file).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    for n in names.iter().filter(|n| is_generated(n)) {
        v.insert(n.clone(), json!(now_s()));
    }
    let _ = fs::create_dir_all(file.parent().unwrap_or(root));
    let _ = fs::write(&file, serde_json::to_string_pretty(&Value::Object(v)).unwrap_or_default());
}

/// Generated maps neither made nor played for KEEP_DAYS removed, and what a stopped run left (.making); not while a
/// game of ours runs (it may be on one). Returns how many.
pub fn clean_up(root: &Path, game_running: bool) -> usize {
    let dir = generated_dir(root);
    let _ = fs::remove_dir_all(dir.join(".making"));
    if game_running {
        return 0;
    }
    let used: serde_json::Map<String, Value> = fs::read_to_string(used_file(root)).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    let cutoff = now_s().saturating_sub(KEEP_DAYS * 86_400);
    let mut n = 0;
    for name in generated_in(&dir) {
        let made = fs::metadata(dir.join(&name)).and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs());
        let last = made.max(used.get(&name).and_then(Value::as_u64).unwrap_or(0));
        if last < cutoff && fs::remove_dir_all(dir.join(&name)).is_ok() {
            n += 1;
        }
    }
    n
}

// (the lists the generator prints, one word a line)
fn words(text: &str) -> Vec<Value> {
    text.lines().map(str::trim).filter(|l| !l.is_empty() && l.bytes().all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')).map(|l| json!(l)).collect()
}

fn lists_for(root: &Path, version: &str) -> Result<Value, String> {
    let m = manifest_for(root, version)?;
    let cache = root.join("launcher").join("cache").join(format!("mapgen-{}-lists.json", version));
    if let Some(v) = fs::read_to_string(&cache).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()) {
        return Ok(v);
    }
    let (exe, cwd) = program(root, &m)?;
    if !exe.is_file() {
        return Err(format!("The map generator {} isn't downloaded yet.", version));
    }
    let mut v = serde_json::Map::new();
    for (key, cmd) in [("styles", "styles"), ("biomes", "biomes"), ("terrain_styles", "terrain-styles"), ("resource_styles", "resource-styles"),
                       ("prop_styles", "prop-styles"), ("symmetries", "symmetries")] {
        let (out, _) = run(&exe, &cwd, &[cmd.to_string()], Duration::from_secs(60))?;
        let list = words(&out);
        if list.is_empty() {
            return Err(format!("The map generator gave no list of its {}.", key.replace('_', " ")));
        }
        v.insert(key.into(), Value::Array(list));
    }
    let v = Value::Object(v);
    let _ = fs::create_dir_all(cache.parent().unwrap_or(root));
    let _ = fs::write(&cache, serde_json::to_string_pretty(&v).unwrap_or_default());
    Ok(v)
}

/// A new map or the map of a name, made, checked and kept (see the top); then the catalog made again.
/// { maps: [names], dropped: n (made but needing art the game lacks), stripped: n (kept with units the game lacks taken out), folder }
pub fn make(root: &Path, c: &Value) -> Result<Value, String> {
    let _one = ONE.lock().unwrap_or_else(|p| p.into_inner());
    let game = find_game(Some(root)).map(|(d, _)| d).ok_or("Forged Alliance was not found, so a map can't be made for it.")?;
    let given = str_of(c, "name").trim().to_string();
    let (version, args, wanted, tries) = if !given.is_empty() {
        let n = parse_name(&given).ok_or("That isn't a generated map's name (neroxis_map_generator_<version>_<seed>_<options>).")?;
        (n.version, vec![format!("--map-name={}", given)], 1u32, 1u32)
    } else {
        let version = match str_of(c, "version") {
            "" => manifests(root).first().map(|m| str_of(m, "version").to_string()).ok_or("This launcher has no map generator.")?,
            v => v.to_string(),
        };
        let lists = lists_for(root, &version).ok();
        let (args, count, fixed) = new_map_args(c, lists.as_ref())?;
        (version, args, count, if fixed { 1 } else { REROLLS })
    };
    let m = manifest_for(root, &version)?;
    let (exe, _) = program(root, &m)?;
    if !exe.is_file() {
        return Err(format!("The map generator {} isn't downloaded yet.", version));
    }
    let dir = generated_dir(root);
    let staging = dir.join(".making");
    let _ = fs::remove_dir_all(&staging);
    fs::create_dir_all(&staging).map_err(|e| format!("Could not make {}: {}", staging.display(), e))?;
    let have = game_files(&game);
    let (mut kept, mut dropped, mut why, mut stripped) = (Vec::new(), 0u32, Vec::<String>::new(), 0u32);
    let mut tried = 0;
    while (kept.len() as u32) < wanted && tried < tries {
        tried += 1;
        let left = wanted - kept.len() as u32;
        let mut a: Vec<String> = args.iter().filter(|x| !x.starts_with("--num-to-generate=")).cloned().collect();
        if left > 1 {
            a.push(format!("--num-to-generate={}", left));
        }
        // (TODO 254: its working folder, not named: its Java reads the letters of an argument that Windows' own code page lacks, as of a
        // Documents folder in Russian on an English PC, as "?", and made no map there)
        a.push("--out-path=.".into());
        let (out, err) = match run(&exe, &staging, &a, LIMIT_PER_MAP * left) {
            Ok(x) => x,
            Err(e) => {
                let _ = fs::remove_dir_all(&staging);
                return Err(e);
            }
        };
        let made = generated_in(&staging);
        if made.is_empty() {
            let _ = fs::remove_dir_all(&staging);
            return Err(format!("The map generator made no map: {}", said(&out, &err)));
        }
        for name in made {
            let from = staging.join(&name);
            let lacking = missing_art(&from, &name, &have);
            if !lacking.is_empty() {
                dropped += 1;
                why = lacking;
                let _ = fs::remove_dir_all(&from);
                continue;
            }
            // (the units the game lacks taken out of its save: see the top)
            match strip_unknown_units(&from, &name, &have) {
                Ok(gone) => stripped += (!gone.is_empty()) as u32,
                Err(e) => {
                    let _ = fs::remove_dir_all(&staging);
                    return Err(e);
                }
            }
            let to = dir.join(&name);
            let _ = fs::remove_dir_all(&to);
            sc64_online::place::rename(&from, &to).map_err(|e| format!("Could not put the map in {}: {}", dir.display(), e))?;
            kept.push(name);
        }
    }
    let _ = fs::remove_dir_all(&staging);
    if kept.is_empty() {
        let shown: Vec<&str> = why.iter().take(3).map(String::as_str).collect();
        return Err(format!(
            "{} needs art the original game doesn't have ({}{}): it wasn't kept.{}",
            if given.is_empty() { "The map" } else { "This map" },
            shown.join(", "),
            if why.len() > 3 { ", ..." } else { "" },
            if given.is_empty() && tries == 1 { " Try another seed, or pick a biome." } else { "" }
        ));
    }
    note_used(root, &kept);
    make_catalog_full(root)?;
    Ok(json!({ "maps": kept, "dropped": dropped, "stripped": stripped, "folder": dir.display().to_string() }))
}

// --- the page's commands ---

#[tauri::command]
pub async fn mapgen_info(app: tauri::State<'_, App>) -> Result<Value, String> {
    let Ok(root) = root_of(&app) else { return Ok(crate::fail("The project folder was not found.")) };
    let mut cleaned = 0;
    {
        let mut done = CLEANED.lock().unwrap_or_else(|p| p.into_inner());
        if !*done {
            *done = true;
            let running = crate::running_programs();
            let ours = crate::engine_manifests(&root).into_iter().filter_map(|(_, m)| m.ok()).any(|m| {
                let p = str_of(&m, "process").to_ascii_lowercase();
                !p.is_empty() && running.contains(&p)
            });
            let (fixed, units) = repair_generated(&root, ours);
            if fixed > 0 {
                crate::diag::log(&root, &format!("map generator: {} generated maps repaired ({} units the game doesn't have taken out of their save files)", fixed, units));
            }
            let n = clean_up(&root, ours);
            if n > 0 {
                crate::diag::log(&root, &format!("map generator: {} generated maps unused for {} days removed", n, KEEP_DAYS));
                let _ = make_catalog_full(&root); // (the list without them: the page asks for it again, "catalog": true)
            }
            cleaned = n;
        }
    }
    let versions: Vec<Value> = manifests(&root)
        .iter()
        .map(|m| {
            let installed = program(&root, m).map(|(e, _)| e.is_file()).unwrap_or(false);
            json!({ "version": str_of(m, "version"), "id": str_of(m, "id"), "installed": installed,
                    "bytes": m.pointer("/source/bytes").cloned().unwrap_or(Value::Null) })
        })
        .collect();
    Ok(json!({ "ok": true, "versions": versions, "newest": versions.first().map(|v| v["version"].clone()).unwrap_or(Value::Null),
               "folder": generated_dir(&root).display().to_string(), "own_folder": own_dir(&root).is_some(),
               "safe_biomes": SAFE_BIOMES, "left_out": LEFT_OUT, "keep_days": KEEP_DAYS, "catalog": cleaned > 0 }))
}

#[tauri::command]
pub async fn mapgen_lists(app: tauri::State<'_, App>, version: String) -> Result<Value, String> {
    let root = root_of(&app)?;
    Ok(ok(lists_for(&root, &version).map(|mut v| {
        // (the custom style's biomes: only those the original game has all the art of)
        if let Some(l) = v.get_mut("biomes").and_then(Value::as_array_mut) {
            l.retain(|b| b.as_str().map_or(false, |b| SAFE_BIOMES.contains(&b)));
        }
        v
    })))
}

#[tauri::command]
pub async fn mapgen_make(app: tauri::State<'_, App>, config: Value) -> Result<Value, String> {
    let root = root_of(&app)?;
    let t0 = Instant::now();
    let r = make(&root, &config);
    match &r {
        Ok(v) => crate::diag::log(&root, &format!("map generator: made {} in {:.1} s ({} not kept, {} with units the game lacks taken out)", v["maps"], t0.elapsed().as_secs_f64(), v["dropped"], v["stripped"])),
        Err(e) => crate::diag::log(&root, &format!("map generator: {}", e)),
    }
    Ok(ok(r))
}

#[tauri::command]
pub fn mapgen_used(app: tauri::State<'_, App>, name: String) -> Value {
    let Ok(root) = root_of(&app) else { return crate::fail("The project folder was not found.") };
    note_used(&root, &[name]);
    json!({ "ok": true })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        // (the generator's own names: casual 3 options, tournament with its time, a custom style's 10 options)
        let n = parse_name("neroxis_map_generator_1.23.0_aaaaaaaaaayds_aicae").unwrap();
        assert_eq!((n.version.as_str(), n.options.clone(), n.timed), ("1.23.0", vec![2, 4, 2], false));
        let t = name_facts("neroxis_map_generator_1.23.0_3slsuy7lxqohq_aqeaeaa_aaaaaadldqba4").unwrap();
        assert_eq!((t["spawns"].as_u64(), t["size"].as_u64(), t["teams"].as_u64(), t["visibility"].as_str()), (Some(4), Some(512), Some(2), Some("tournament")));
        let b = name_facts("neroxis_map_generator_1.23.0_74ykmmw5gtpa4_aicaeai_aaaaaadldqbea").unwrap();
        assert_eq!(b["visibility"], "blind");
        let u = name_facts("neroxis_map_generator_1.23.0_h7g43vj2yq6tk_aicaeaq_aaaaaadldqbec").unwrap();
        assert_eq!(u["visibility"], "unexplored");
        assert!(parse_name("neroxis_map_generator_1.23.0_aaaaaaaaaaaao_aicaf7ybamaqswlq").is_some());
        // (not names: case, a path, a missing part, other letters, the matchmaker's short form is one)
        assert!(parse_name("NEROXIS_MAP_GENERATOR_1.23.0_aaaaaaaaaayds_aicae").is_none());
        assert!(parse_name("neroxis_map_generator_1.23.0_aaaaaaaaaayds").is_none());
        assert!(parse_name("neroxis_map_generator_1.23.0_aaaaaaaaaayds_aic1e").is_none());
        assert!(parse_name("neroxis_map_generator_1.23_aaaaaaaaaayds_aicae").is_none());
        assert!(parse_name("neroxis_map_generator_1.23.0_../x_aicae").is_none());
        assert!(parse_name("SCMP_009").is_none());
        assert!(parse_name("neroxis_map_generator_1.23.0_aaaaaaaaaayds_aqea").is_some());
        assert_eq!(name_facts("neroxis_map_generator_1.23.0_aaaaaaaaaayds_aqea").unwrap()["teams"], 2);
    }

    #[test]
    fn new_map_choices() {
        let (a, n, fixed) = new_map_args(&json!({ "spawns": 4, "teams": 2, "size": 512, "seed": "12345", "style": "BASIC" }), None).unwrap();
        assert_eq!(a, vec!["--spawn-count=4", "--num-teams=2", "--map-size=512", "--seed=12345", "--style=BASIC"]);
        assert_eq!((n, fixed), (1, true));
        let (a, n, fixed) = new_map_args(&json!({ "spawns": 2, "teams": 2, "size": 256, "visibility": "blind", "count": 3 }), None).unwrap();
        assert_eq!(a, vec!["--spawn-count=2", "--num-teams=2", "--map-size=256", "--visibility=BLIND", "--num-to-generate=3"]);
        assert_eq!((n, fixed), (3, false));
        let (a, _, _) = new_map_args(&json!({ "spawns": 2, "teams": 0, "size": 640, "custom": { "biome": "MARS", "reclaim": 0.5 } }), None).unwrap();
        assert_eq!(a, vec!["--spawn-count=2", "--num-teams=0", "--map-size=640", "--biome=MARS", "--reclaim-density=0.5"]);
        assert!(new_map_args(&json!({ "spawns": 3, "teams": 2 }), None).is_err());
        assert!(new_map_args(&json!({ "spawns": 2, "teams": 1 }), None).is_err());
        assert!(new_map_args(&json!({ "size": 500 }), None).is_err());
        assert!(new_map_args(&json!({ "size": 2048 }), None).is_err());
        assert!(new_map_args(&json!({ "visibility": "tournament", "seed": 4 }), None).is_err());
        assert!(new_map_args(&json!({ "style": "BASIC", "custom": {} }), None).is_err());
        assert!(new_map_args(&json!({ "custom": { "biome": "SUNSET" } }), None).is_err());
        assert!(new_map_args(&json!({ "style": "basic --out-path=C:/" }), None).is_err());
        assert!(new_map_args(&json!({ "seed": "1; del" }), None).is_err());
        let lists = json!({ "styles": ["BASIC"] });
        assert!(new_map_args(&json!({ "style": "VALLEY" }), Some(&lists)).is_err());
    }

    // (a save file as the generator writes it: its Markers part has type lines too, in the other form)
    const SAVE: &str = "Scenario = {\n  Props = {},\n  MasterChain = { ['_MASTERCHAIN_'] = { Markers = {\n        ['Mex 0'] = {\n          ['type'] = STRING( 'Mass' ),\n        },\n      } } },\n  Armies = {\n    ['NEUTRAL_CIVILIAN'] = {\n      ['Units'] = GROUP {\n        Units = {\n          ['INITIAL'] = GROUP {\n            Units = {\n              ['NEUTRAL_CIVILIAN INITIAL Unit 0'] = {\n\t              type = 'ueb5101',\n\t\t              orders = '',\n\t\t              Position = { 272.000000, 30.976563, 184.000000 },\n\t\t              Orientation = { 0, 0.000000, 0 },\n              },\n              ['NEUTRAL_CIVILIAN INITIAL Unit 1'] = {\n\t              type = 'ZRB9503',\n\t\t              orders = '',\n\t\t              Position = { 273.000000, 30.953125, 171.000000 },\n\t\t              Orientation = { 0, 0.000000, 0 },\n              },\n              ['NEUTRAL_CIVILIAN INITIAL Unit 2'] = {\n\t              type = 'url0107',\n\t\t              Position = { 274.000000, 30.976563, 184.000000 },\n              },\n              ['NEUTRAL_CIVILIAN INITIAL Unit 3'] = {\n\t              type = 'zsb9503',\n\t\t              Position = { 1.0, 2.0, 3.0 },\n              },\n            },\n          },\n        },\n      },\n    },\n  },\n}\n";

    #[test]
    fn units_the_game_lacks() {
        let have: HashSet<String> = ["/units/ueb5101/ueb5101_unit.bp", "/units/url0107/url0107_unit.bp", "/units/uel0001/uel0001_unit.bp"].iter().map(|s| s.to_string()).collect();
        let (out, gone) = drop_unknown_units(SAVE.as_bytes(), &have);
        assert_eq!(gone, vec!["ZRB9503".to_string(), "zsb9503".to_string()]);
        let out = String::from_utf8(out).unwrap();
        assert!(out.contains("'ueb5101'") && out.contains("'url0107'") && !out.to_ascii_lowercase().contains("9503"));
        assert!(out.contains("['type'] = STRING( 'Mass' )") && out.contains("INITIAL Unit 2") && !out.contains("INITIAL Unit 1") && !out.contains("INITIAL Unit 3"));
        // (braces still balance, and a second run changes nothing: the repair of an old map can run again)
        assert_eq!(out.matches('{').count(), out.matches('}').count());
        let (again, none) = drop_unknown_units(out.as_bytes(), &have);
        assert!(none.is_empty() && again == out.as_bytes());
        // (a save with only known units comes back byte for byte; so does one with Windows line endings, minus the entries)
        let all: HashSet<String> = have.iter().cloned().chain(["/units/zrb9503/zrb9503_unit.bp".to_string(), "/units/zsb9503/zsb9503_unit.bp".to_string()]).collect();
        let (same, none) = drop_unknown_units(SAVE.as_bytes(), &all);
        assert!(none.is_empty() && same == SAVE.as_bytes());
        let crlf = SAVE.replace('\n', "\r\n");
        let (out, gone) = drop_unknown_units(crlf.as_bytes(), &have);
        assert_eq!(gone.len(), 2);
        assert_eq!(String::from_utf8(out).unwrap().matches("\r\n").count(), crlf.matches("\r\n").count() - 10);
        // (nothing before the Armies part is a unit: a marker's type line in the old form is left alone)
        let before = "Markers = {\n  ['a'] = {\n  type = 'zzz9999',\n  },\n}\nArmies = {\n}\n";
        assert!(drop_unknown_units(before.as_bytes(), &have).1.is_empty());
    }

    #[test]
    fn the_unit_check_of_a_folder() {
        let d = std::env::temp_dir().join(format!("sc64-mapgen-units-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        let mut have: HashSet<String> = ["/units/ueb5101/ueb5101_unit.bp", "/units/url0107/url0107_unit.bp"].iter().map(|s| s.to_string()).collect();
        fs::write(d.join("m_save.lua"), SAVE).unwrap();
        // (the game's files not read: an error, and the file untouched, not every unit taken out)
        assert!(strip_unknown_units(&d, "m", &have).is_err());
        assert_eq!(fs::read(d.join("m_save.lua")).unwrap(), SAVE.as_bytes());
        have.insert("/units/uel0001/uel0001_unit.bp".to_string());
        assert_eq!(strip_unknown_units(&d, "m", &have).unwrap().len(), 2);
        assert!(!fs::read_to_string(d.join("m_save.lua")).unwrap().contains("9503"));
        assert!(strip_unknown_units(&d, "m", &have).unwrap().is_empty());
        assert!(strip_unknown_units(&d, "no_such_map", &have).unwrap().is_empty());
        let _ = fs::remove_dir_all(&d);
    }

    /// The real thing on a folder of generated maps (the original game's archives read from this PC, read only):
    ///   SC64_MAPGEN_DIR=<folder> cargo test --release repair_a_folder -- --ignored --nocapture
    #[test]
    #[ignore]
    fn repair_a_folder() {
        let dir = PathBuf::from(std::env::var("SC64_MAPGEN_DIR").expect("SC64_MAPGEN_DIR: a folder of generated maps"));
        let game = crate::find_game(None).map(|(d, _)| d).expect("Forged Alliance was not found");
        let have = game_files(&game);
        for name in generated_in(&dir) {
            let gone = strip_unknown_units(&dir.join(&name), &name, &have).unwrap();
            println!("REPAIR {} {} | lacks: {}", name, gone.join(","), missing_art(&dir.join(&name), &name, &have).join(","));
        }
    }

    #[test]
    fn art_check() {
        let d = std::env::temp_dir().join(format!("sc64-mapgen-{}", std::process::id()));
        let name = "neroxis_map_generator_1.23.0_aaaaaaaaaayds_aicae";
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(d.join("env").join("decals")).unwrap();
        fs::write(d.join("env").join("decals").join("map_normal.dds"), b"x").unwrap();
        let mut scmap = b"\x01\x00TTerrainXP\x00/env/Desert/Layers/Des_SandMed01_albedo.dds\x00".to_vec();
        scmap.extend_from_slice(format!("/maps/{}/env/decals/map_normal.dds\x00", name).as_bytes());
        fs::write(d.join(format!("{}.scmap", name)), &scmap).unwrap();
        let have: HashSet<String> = ["/env/desert/layers/des_sandmed01_albedo.dds".to_string()].into_iter().collect();
        assert!(missing_art(&d, name, &have).is_empty());
        scmap.extend_from_slice(b"\x00Terrain250\x00/env/ancient-earth/layers/x_albedo.dds\x00");
        fs::write(d.join(format!("{}.scmap", name)), &scmap).unwrap();
        let m = missing_art(&d, name, &have);
        assert_eq!(m, vec!["/env/ancient-earth/layers/x_albedo.dds".to_string(), "the terrain shader Terrain250".to_string()]);
        let _ = fs::remove_dir_all(&d);
    }

    // (fix-launcher2, item 28) a save file as the generator writes it: two groups of expansion markers under the same names
    fn clashing_save(eol: &str) -> String {
        let entry = |key: &str, ty: &str, x: u32| {
            format!(
                "        ['{key}'] = {{{e}          ['hint'] = BOOLEAN( true ),{e}          ['color'] = STRING( 'ffff0080' ),{e}          ['type'] = STRING( '{ty}' ),{e}          ['prop'] = STRING( '/env/common/props/markers/M_Expansion_prop.bp' ),{e}          ['position'] = VECTOR3( {x}.000000, 25.265625, 780.000000),{e}        }},{e}",
                key = key, ty = ty, x = x, e = eol
            )
        };
        let mut t = format!("Scenario = {{{e}    MasterChain = {{{e}      ['_MASTERCHAIN_'] = {{{e}        Markers = {{{e}", e = eol);
        t.push_str(&format!("        ['Mass 0'] = {{{e}          ['type'] = STRING( 'Mass' ),{e}        }},{e}", e = eol));
        for (k, x) in [("Large Expansion Area 0", 1), ("Large Expansion Area 0 sym 0", 2), ("Large Expansion Area 1", 3)] {
            t.push_str(&entry(k, "Large Expansion Area", x));
        }
        for (k, x) in [("Large Expansion Area 0", 11), ("Large Expansion Area 0 sym 0", 12), ("Large Expansion Area 1", 13)] {
            t.push_str(&entry(k, "Expansion Area", x));
        }
        t.push_str(&format!("        }},{e}      }},{e}    }},{e}}}{e}", e = eol));
        t
    }

    // the markers as the game reads the table: one per name, the last wins; counted by type
    fn game_counts(save: &str) -> (usize, usize) {
        let mut seen: std::collections::HashMap<String, String> = Default::default();
        let mut key = String::new();
        for l in save.lines() {
            let t = l.trim();
            if let Some(k) = t.strip_prefix("['").and_then(|r| r.strip_suffix("'] = {")) {
                key = k.to_string();
            } else if let Some(ty) = t.strip_prefix("['type'] = STRING( '").and_then(|r| r.strip_suffix("' ),")) {
                seen.insert(key.clone(), ty.to_string());
            }
        }
        (seen.values().filter(|t| *t == "Large Expansion Area").count(), seen.values().filter(|t| *t == "Expansion Area").count())
    }

    #[test]
    fn the_second_group_of_expansion_markers_is_named_by_its_type() {
        for eol in ["\n", "\r\n"] {
            let raw = clashing_save(eol);
            assert_eq!(game_counts(&raw), (0, 3), "as the game reads it now: no Large Expansion Area at all");
            let (out, n) = rename_expansion_markers(raw.as_bytes());
            let out = String::from_utf8(out).unwrap();
            assert_eq!(n, 3);
            assert_eq!(game_counts(&out), (3, 3), "both groups now");
            assert!(out.contains("['Expansion Area 0 sym 0'] = {") && out.contains("['Large Expansion Area 0 sym 0'] = {"));
            // nothing else changed: the same text but for the three names, line endings kept
            assert_eq!(out.replace("['Expansion Area ", "['Large Expansion Area "), raw);
            assert_eq!(out.len() + 3 * "Large ".len(), raw.len());
            // a second time changes nothing
            let (again, n2) = rename_expansion_markers(out.as_bytes());
            assert_eq!((again, n2), (out.clone().into_bytes(), 0));
        }
        // a map with no clash, or with only one group, is the same bytes
        let one = "        ['Large Expansion Area 0'] = {\n          ['type'] = STRING( 'Large Expansion Area' ),\n        },\n";
        assert_eq!(rename_expansion_markers(one.as_bytes()), (one.as_bytes().to_vec(), 0));
        // a name that is there already is not taken twice; text that is not UTF-8 is left alone
        let taken = format!("{}        ['Expansion Area 0'] = {{\n          ['type'] = STRING( 'Mass' ),\n        }},\n", clashing_save("\n"));
        let (_, n) = rename_expansion_markers(taken.as_bytes());
        assert_eq!(n, 2, "the one entry whose new name is taken stays");
        assert_eq!(rename_expansion_markers(b"\xff\xfe['Large Expansion Area 0'] = {").1, 0);
    }

    #[test]
    fn the_rule_follows_the_game_build() {
        assert_eq!((build_number("ui-83"), build_number("ui-84"), build_number(" ui-104 "), build_number("ui-"), build_number("x")), (Some(83), Some(84), Some(104), None, None));
        let root = std::env::temp_dir().join(format!("sc64-markerrule-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let name = "neroxis_map_generator_1.23.0_aaaaaaaaaayds_aicae";
        let dir = root.join("maps-generated").join(name);
        fs::create_dir_all(&dir).unwrap();
        fs::create_dir_all(root.join("releases").join("play")).unwrap();
        let save = dir.join(format!("{}_save.lua", name));
        let version = |b: &str| fs::write(root.join("releases").join("play").join("VERSION.json"), format!("{{ \"build\": \"{}\" }}", b)).unwrap();
        fs::write(&save, clashing_save("\r\n")).unwrap();
        // an older game build: the map as the generator wrote it, every player the same
        version("ui-83");
        assert_eq!(apply_marker_rule(&root, name), 0);
        assert_eq!(fs::read_to_string(&save).unwrap(), clashing_save("\r\n"));
        // no game build known: the same
        fs::remove_file(root.join("releases").join("play").join("VERSION.json")).unwrap();
        assert_eq!(apply_marker_rule(&root, name), 0);
        // the build with the rule: renamed once, then left
        version("ui-84");
        assert_eq!(apply_marker_rule(&root, name), 3);
        assert_eq!(game_counts(&fs::read_to_string(&save).unwrap()), (3, 3));
        assert_eq!(apply_marker_rule(&root, name), 0);
        assert!(!dir.join(format!("{}_save.lua.rule-tmp", name)).exists() && !save.with_extension("lua.rule-tmp").exists());
        // a map that is not a generated one, or not there, is not touched
        assert_eq!(apply_marker_rule(&root, "SCMP_009"), 0);
        assert_eq!(apply_marker_rule(&root, "neroxis_map_generator_1.23.0_bbbbbbbbbbbbb_aicae"), 0);
        let _ = fs::remove_dir_all(&root);
    }

    /// The rule on real generated maps, read only (nothing is written): how many Large Expansion Area and Expansion Area
    /// markers the game sees before and after. SC64_MAPGEN_DIR=<folder> cargo test --release marker_rule_on_a_folder -- --ignored --nocapture
    #[test]
    #[ignore]
    fn marker_rule_on_a_folder() {
        let dir = PathBuf::from(std::env::var("SC64_MAPGEN_DIR").expect("SC64_MAPGEN_DIR: a folder of generated maps"));
        for name in generated_in(&dir) {
            let Ok(raw) = fs::read_to_string(dir.join(&name).join(format!("{}_save.lua", name))) else { continue };
            let (out, n) = rename_expansion_markers(raw.as_bytes());
            let out = String::from_utf8(out).unwrap();
            let (b, a) = (game_counts(&raw), game_counts(&out));
            assert_eq!(rename_expansion_markers(out.as_bytes()).1, 0);
            println!("MARKERS {} renamed {} before large {} exp {} after large {} exp {}", name, n, b.0, b.1, a.0, a.1);
        }
    }
}
