// SupCom 64 launcher, the desktop app (step 2; written 2026-11-28): the Rust side of launcher/ui/api.js.
// The core knows no engine. Each engine is a manifest in launcher/engines/*.json (format: launcher/engines/README.md),
// its game code a manifest in launcher/content/*.json; the core fills a manifest's placeholders from the player's setup
// and starts what it describes. The commands:
//   install       where Forged Alliance is: launcher/settings.json's "gameDir", Steam's libraries (app 9420), GOG's
//                 registry keys, play/paths.lua; and its exe's version
//   set_game_dir  the player's own folder for it (Settings), checked; "" goes back to finding it
//   engines       the manifests: installed or not, the build on disk, what each can start
//   maps          the map catalog (catalog.rs's launcher/cache/maps-data.js, as tools/map_catalog.py makes it), previews over sc64cache
//   maps_check    ([B1] 0.18.5) the player's maps folder looked at again: changed since the catalog, the catalog made again
//   mapgen_*      ([mapgen] 0.19.0) the map generator (mapgen.rs): its versions, its option lists, a map made, a map played
//   mapmaker_*    ([mapmaker] 0.21.0) the Map Maker (mapmaker.rs): a map's markers read, an adjusted map saved as the player's own, the
//                 maps folder and the vault's sharing licence
//   replays       the replays of every engine whose manifest names a folder for them
//   launch        builds the engine's command from its manifest and starts it
//   launch_preview  the same command, built and not started (the checks and the tests)
//   unit_packs*   (0.24.0) the new unit models, an optional download (unitpacks.rs)
// Safety: the game folder is only read; one game at a time; a session must be a plain GameConfig table (no code); a
// manifest writes only inside the project folder; no shell; the UI is inside the exe and only it can call.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod briefing;
mod brokenmods;
mod catalog;
mod chat;
mod communityvault;
mod diag;
mod discord;
mod extras;
mod extras2;
mod hotkeys;
mod keyimport;
mod lobbypings;
mod loudmode;
mod settingsbackup;
mod factions;
mod folders;
mod lan;
mod mapcopies;
mod mapfix;
mod mapoptions;
mod winfolders;
mod mapgen;
mod mapmaker;
mod modcopies;
mod mapshare;
mod oldgame;
#[cfg(windows)]
mod one;
mod online;
mod placegame;
#[cfg(test)]
mod texts;
mod unitdb;
mod unitpacks;
mod units;
mod upnp;
mod vaultmods;
mod vaultupdates;
mod survival;
mod campaign;

use serde_json::{json, Map, Value};
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const DETACHED_PROCESS: u32 = 0x0000_0008;
const STEAM_APP: &str = "9420";
const STEAM_FOLDER: &str = "Supreme Commander Forged Alliance";
const CACHE_SCHEME: &str = "sc64cache";

struct App {
    root: Option<PathBuf>, // the project folder (play/, launcher/, fork/): SC64_PROJECT, or found up from the exe
}

// --- the project's folders ---

fn is_project(d: &Path) -> bool {
    d.join("play").join("init_play.lua").is_file() && d.join("launcher").is_dir()
}

fn find_project() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("SC64_PROJECT").map(PathBuf::from) {
        if is_project(&p) {
            return Some(p);
        }
    }
    project_above(std::env::current_exe().ok()?.parent()?)
}

// The installed launcher sits in its project's root; a built one (launcher/src-tauri/target/release) belongs to the
// checkout above it. The build copies the installer's files beside it there too (play/, launcher/, fork/), so a
// folder inside a cargo build's target is passed over: it would hold no engines, no game code and no settings.
// (launcher 0.17: any target folder of src-tauri, target-next too: the test launcher's, built aside from the player's own)
fn project_above(start: &Path) -> Option<PathBuf> {
    let in_build = |d: &Path| {
        d.ancestors().any(|a| a.file_name().and_then(|n| n.to_str()).map_or(false, |n| n == "target" || n.starts_with("target-"))
            && a.parent().and_then(|p| p.file_name()) == Some("src-tauri".as_ref()))
    };
    start.ancestors().find(|d| is_project(d) && !in_build(d)).map(Path::to_path_buf)
}

fn local_app_data() -> String {
    std::env::var("LOCALAPPDATA").unwrap_or_default()
}

// --- programs run hidden (tar, curl, powershell) ---

// (launcher 0.18.3: their error output is read now, not thrown away: a download or an unpacking that failed said
// nothing after its colon. Every caller reads them with .output(), diag::run gives them as text.)
fn hidden(cmd: &mut Command) -> &mut Command {
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped())
}

// [launch2] (0.20.3, PR-59/PR-72) the registry through its own API (winfolders.rs), in the text reg.exe printed: until
// 0.20.2 reg.exe's output itself, in the console's OEM code page, which garbled every non-English folder name (a
// OneDrive "Документы", a GOG or Steam folder in Cyrillic) before the launcher read it as UTF-8.
fn reg_query(args: &[&str]) -> Option<String> {
    winfolders::query(args)
}

// "    Name    REG_SZ    value" -> (name, value)
fn reg_line(line: &str) -> Option<(String, String)> {
    let t = line.trim();
    for ty in ["REG_SZ", "REG_EXPAND_SZ"] {
        let sep = format!("    {}", ty);
        if let Some(i) = t.find(&sep) {
            let name = t[..i].trim().to_string();
            let value = t[i + sep.len()..].trim().to_string();
            return Some((name, value));
        }
    }
    None
}

// The programs running now, by name, lower case
fn running_programs() -> HashSet<String> {
    processes().into_iter().map(|(name, _)| name).collect()
}

// The processes running now: (name in lower case, process id).
// (0.23.18: Windows' own snapshot, a few milliseconds. Until then tasklist.exe, which asks Windows' management service (WMI): 0.6 s at
// best, and on a busy PC, or one whose service is ill, half a minute or no answer at all. The launcher's start waits for the logs' list,
// which asks this, so Home stayed at "Not installed" and offered neither the game nor an update.)
#[cfg(windows)]
#[repr(C)]
struct ProcessEntry {
    size: u32,
    usage: u32,
    pid: u32,
    heap: usize,
    module: u32,
    threads: u32,
    parent: u32,
    priority: i32,
    flags: u32,
    exe: [u16; 260],
}

fn processes() -> Vec<(String, u32)> {
    let mut out = Vec::new();
    #[cfg(windows)]
    unsafe {
        let all = CreateToolhelp32Snapshot(0x2, 0); // (TH32CS_SNAPPROCESS)
        if all.is_null() || all as isize == -1 {
            return out;
        }
        let mut e: ProcessEntry = std::mem::zeroed();
        e.size = std::mem::size_of::<ProcessEntry>() as u32;
        let mut more = Process32FirstW(all, &mut e);
        while more != 0 {
            let n = e.exe.iter().position(|c| *c == 0).unwrap_or(e.exe.len());
            let name = String::from_utf16_lossy(&e.exe[..n]).to_ascii_lowercase();
            if !name.is_empty() {
                out.push((name, e.pid));
            }
            more = Process32NextW(all, &mut e);
        }
        CloseHandle(all);
    }
    out
}

// (0.18.5, the release checks: an update refused with RF-403, "Game build in use", while a game program of the same
// name ran from another folder: another copy, a test build, a development build) A program is this install's when the
// process runs that very file: its full path, read from the process (QueryFullProcessImageNameW), compared with the
// manifest's exe, both resolved (case, slashes, links). A process whose path can't be read isn't counted: moving the
// build aside still fails, with its own RF-403, if the game really has its files open.
#[cfg(windows)]
#[link(name = "kernel32")]
extern "system" {
    fn OpenProcess(access: u32, inherit: i32, pid: u32) -> *mut std::ffi::c_void;
    fn QueryFullProcessImageNameW(process: *mut std::ffi::c_void, flags: u32, name: *mut u16, size: *mut u32) -> i32;
    fn CloseHandle(handle: *mut std::ffi::c_void) -> i32;
    fn CreateToolhelp32Snapshot(what: u32, pid: u32) -> *mut std::ffi::c_void;
    fn Process32FirstW(all: *mut std::ffi::c_void, entry: *mut ProcessEntry) -> i32;
    fn Process32NextW(all: *mut std::ffi::c_void, entry: *mut ProcessEntry) -> i32;
}

// The program file a process runs, when this user may ask
pub(crate) fn process_path(pid: u32) -> Option<PathBuf> {
    #[cfg(windows)]
    unsafe {
        let h = OpenProcess(0x1000, 0, pid); // (PROCESS_QUERY_LIMITED_INFORMATION)
        if h.is_null() {
            return None;
        }
        let mut buf = vec![0u16; 32768];
        let mut n = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(h, 0, buf.as_mut_ptr(), &mut n);
        CloseHandle(h);
        if ok != 0 {
            return Some(PathBuf::from(String::from_utf16_lossy(&buf[..n as usize])));
        }
    }
    let _ = pid;
    None
}

fn same_file(a: &Path, b: &Path) -> bool {
    let norm = |p: &Path| {
        let full = p.canonicalize().unwrap_or_else(|_| p.to_path_buf()).to_string_lossy().replace('/', "\\");
        full.trim_start_matches(r"\\?\").to_lowercase() // (canonicalize's long-path form, \\?\C:\...)
    };
    norm(a) == norm(b)
}

// Is `exe` running: a process named `name` (lower case) whose program is that file?
fn program_running(procs: &[(String, u32)], name: &str, exe: &Path) -> bool {
    procs.iter().filter(|(n, _)| n.eq_ignore_ascii_case(name)).any(|(_, pid)| process_path(*pid).map(|p| same_file(&p, exe)).unwrap_or(false))
}

// This install's own game running now: the name of the first of its engines whose program (that file) runs
pub(crate) fn own_game_running(root: &Path) -> Option<String> {
    // (TODO 340: a mission's briefing that this launcher opened is no game)
    let briefing = briefing::pid();
    let procs: Vec<(String, u32)> = processes().into_iter().filter(|(_, pid)| Some(*pid) != briefing).collect();
    let base = Base::now(root);
    for m in engine_manifests(root).into_iter().filter_map(|(_, m)| m.ok()) {
        let p = str_of(&m, "process").to_string();
        if p.is_empty() || !procs.iter().any(|(n, _)| n.eq_ignore_ascii_case(&p)) {
            continue;
        }
        let Some(exe) = engine_vars(&base, &m).ok().and_then(|v| v.s.get("exe").cloned()) else { continue };
        if program_running(&procs, &p, Path::new(&exe)) {
            return Some(str_of(&m, "name").to_string());
        }
    }
    // ([oldgame]) an older version of it, playing a replay
    let watch = oldgame::watch_dir(root);
    let games: Vec<(String, u32)> = if watch.is_dir() { procs.into_iter().filter(|(n, _)| n.eq_ignore_ascii_case("moho64ui.exe")).collect() } else { Vec::new() };
    if !games.is_empty() && program_inside(&games, &watch).is_some() {
        return Some("Reforged".to_string());
    }
    None
}

// (0.18.5) A program running from inside `dir` (its full path, read from the process): the first one's path. An
// engine's folder is not removed while one runs from it, whatever its name; a program of the same name elsewhere
// doesn't count.
fn program_inside(procs: &[(String, u32)], dir: &Path) -> Option<PathBuf> {
    let norm = |p: &Path| {
        let full = p.canonicalize().unwrap_or_else(|_| p.to_path_buf()).to_string_lossy().replace('/', "\\");
        full.trim_start_matches(r"\\?\").trim_end_matches('\\').to_lowercase()
    };
    let d = norm(dir) + "\\";
    procs.iter().filter_map(|(_, pid)| process_path(*pid)).find(|p| norm(p).starts_with(&d))
}

// --- where the game is, and Steam ---

// The program of Forged Alliance in bin\: Steam and GOG name it SupremeCommander.exe, a retail disc copy ForgedAlliance.exe
// ([fixlaunch] 0.23.3, the first-start report of a disc copy whose launcher looked for the other name). The game this launcher
// starts (our engine) never runs it: only gamedata\*.scd and the folders are read, so the name only tells that a copy is there.
const GAME_EXES: [&str; 2] = ["SupremeCommander.exe", "ForgedAlliance.exe"];

fn game_exe(dir: &Path) -> Option<&'static str> {
    GAME_EXES.iter().copied().find(|n| dir.join("bin").join(n).is_file())
}

// Any archive in gamedata\ (a real copy has a dozen; a folder with only bin\ is a program without its data)
fn has_game_data(dir: &Path) -> bool {
    fs::read_dir(dir.join("gamedata")).map(|rd| rd.flatten().any(|e| e.path().extension().map_or(false, |x| x.eq_ignore_ascii_case("scd")))).unwrap_or(false)
}

// What the program and the data say: Some(true) a Forged Alliance copy's gamedata\lua.scd, Some(false) the first game's, None
// without one (it can't be told). The program name alone does not decide it: the first game has SupremeCommander.exe too.
fn is_game(dir: &Path) -> bool {
    match fa_lua_scd(dir) {
        Some(false) => false,
        Some(true) => has_game_data(dir) && (game_exe(dir).is_some() || dir.join("gamedata").join("units.scd").is_file()),
        None => game_exe(dir).is_some() && has_game_data(dir),
    }
}

// [launch2] (0.20.3, PR-59/PR-72) The first Supreme Commander has the same bin\SupremeCommander.exe, and GOG lists it (and
// its Gold bundle) under a "Supreme Commander" name too: a player's launcher took GOG's first game, and the game ended at
// once (exit code 1: its scripts have no lua/keymap/keymapper.lua, the front end failed). Forged Alliance's
// gamedata\lua.scd (a zip) names that file; the first game's doesn't. Without a lua.scd it can't be told, and isn't
// refused. The answer is kept per file (its size and time), so a folder is read once.
fn is_first_game(dir: &Path) -> bool {
    fa_lua_scd(dir) == Some(false)
}

fn fa_lua_scd(dir: &Path) -> Option<bool> {
    use std::io::{Read, Seek, SeekFrom};
    static SEEN: std::sync::Mutex<Option<HashMap<(PathBuf, u64, Option<std::time::SystemTime>), bool>>> = std::sync::Mutex::new(None);
    let scd = dir.join("gamedata").join("lua.scd");
    let meta = fs::metadata(&scd).ok()?;
    let key = (scd.clone(), meta.len(), meta.modified().ok());
    if let Some(&known) = SEEN.lock().unwrap().get_or_insert_with(HashMap::new).get(&key) {
        return Some(known);
    }
    // (the zip's directory is at its end: its last 4 MB hold every name of a game's lua.scd)
    let tail = meta.len().min(4 << 20);
    let mut bytes = Vec::with_capacity(tail as usize);
    let read = fs::File::open(&scd).and_then(|mut f| {
        f.seek(SeekFrom::Start(meta.len() - tail))?;
        f.take(tail).read_to_end(&mut bytes)
    });
    if read.is_err() {
        return None;
    }
    bytes.make_ascii_lowercase();
    let fa = bytes.windows(24).any(|w| w == b"lua/keymap/keymapper.lua");
    SEEN.lock().unwrap().get_or_insert_with(HashMap::new).insert(key, fa);
    Some(fa)
}

// [fixlaunch] (0.23.3) Why a folder is not a usable copy, when it holds something that looks like one: an RF-104 error
// ("RF-104|[tag] words"; errors.js turns the tag into the player's own language) or None (nothing of the game in it).
fn why_not_game(dir: &Path, shown: &str) -> Option<String> {
    if let Some(exe) = game_exe(dir) {
        if fa_lua_scd(dir) == Some(false) {
            return Some(format!("RF-104|[first] {} is the first Supreme Commander (its bin\\{} is there, but gamedata\\lua.scd is not Forged Alliance's): choose the Forged Alliance folder.", shown, exe));
        }
        if !has_game_data(dir) {
            return Some(format!("RF-104|[nodata] {} has bin\\{} but no gamedata\\*.scd files: only the game's program is there, not its data.", shown, exe));
        }
    }
    None
}

// [launch2] (0.20.3, PR-72) The game folder from what a player chose by hand: the game's folder, its bin folder, the
// exe itself (SupremeCommander.exe, or a disc copy's ForgedAlliance.exe), or a folder holding the game (a GOG bundle's),
// quotes and spaces around it left out. Err: what is wrong, said to the player ("RF-nnn|...", errors.js has the words).
fn game_from_choice(choice: &str) -> Result<PathBuf, String> {
    let text = choice.trim().trim_matches('"').trim();
    let mut dir = PathBuf::from(text);
    if dir.extension().map_or(false, |e| e.eq_ignore_ascii_case("exe")) || dir.is_file() {
        dir = dir.parent().map(Path::to_path_buf).unwrap_or_default();
    }
    if dir.file_name().map_or(false, |n| n.eq_ignore_ascii_case("bin")) && game_exe_in_bin(&dir) {
        dir = dir.parent().map(Path::to_path_buf).unwrap_or_default();
    }
    if let Some(found) = game_in(&dir) {
        return Ok(found);
    }
    if !dir.is_dir() {
        return Err(format!("RF-101|[nofolder] {} isn't there, or can't be read.", text));
    }
    if let Some(e) = why_not_game(&dir, text) {
        return Err(e);
    }
    // (one folder down too: a bundle holding only the first game, or a copy with its program but no data)
    let mut subs: Vec<PathBuf> = fs::read_dir(&dir).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
    subs.sort();
    if let Some(e) = subs.iter().find_map(|p| why_not_game(p, &p.display().to_string())) {
        return Err(e);
    }
    Err(format!("RF-101|[nogame] No Forged Alliance there: {} has no bin\\SupremeCommander.exe or bin\\ForgedAlliance.exe, and no game data.", text))
}

fn game_exe_in_bin(bin: &Path) -> bool {
    GAME_EXES.iter().any(|n| bin.join(n).is_file())
}

// The quoted strings of a Valve key-value file, in order, unescaped (\\ and \").
fn vdf_strings(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '"' {
            continue;
        }
        let mut s = String::new();
        while let Some(c) = chars.next() {
            match c {
                '\\' => {
                    if let Some(n) = chars.next() {
                        s.push(n);
                    }
                }
                '"' => break,
                _ => s.push(c),
            }
        }
        out.push(s);
    }
    out
}

fn steam_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    for (key, name) in [
        ("HKCU\\Software\\Valve\\Steam", "SteamPath"),
        ("HKLM\\SOFTWARE\\WOW6432Node\\Valve\\Steam", "InstallPath"),
        ("HKLM\\SOFTWARE\\Valve\\Steam", "InstallPath"),
    ] {
        if let Some(text) = reg_query(&[key, "/v", name]) {
            for (n, v) in text.lines().filter_map(reg_line) {
                if n.eq_ignore_ascii_case(name) && !v.is_empty() {
                    roots.push(PathBuf::from(v.replace('/', "\\")));
                }
            }
        }
    }
    roots
}

fn steam_exe() -> Option<PathBuf> {
    steam_roots().into_iter().map(|r| r.join("steam.exe")).find(|p| p.is_file()).map(as_on_disk)
}

fn steam_game() -> Option<PathBuf> {
    steam_dirs().into_iter().find(|d| is_game(d))
}

// The folders Steam's libraries would hold the game in (whether it is there or not)
fn steam_dirs() -> Vec<PathBuf> {
    let mut seen: Vec<String> = Vec::new();
    let mut out = Vec::new();
    for root in steam_roots() {
        let mut libs = vec![root.clone()];
        if let Ok(text) = fs::read_to_string(root.join("steamapps").join("libraryfolders.vdf")) {
            let t = vdf_strings(&text);
            for w in t.windows(2) {
                if w[0].eq_ignore_ascii_case("path") {
                    libs.push(PathBuf::from(&w[1]));
                }
            }
        }
        for lib in libs {
            let key = lib.to_string_lossy().to_ascii_lowercase().trim_end_matches('\\').to_string();
            if seen.contains(&key) {
                continue;
            }
            seen.push(key);
            let apps = lib.join("steamapps");
            // (the app's manifest names its folder; Steam's libraryfolders.vdf does not always list the app)
            let mut folder = STEAM_FOLDER.to_string();
            if let Ok(text) = fs::read_to_string(apps.join(format!("appmanifest_{}.acf", STEAM_APP))) {
                let t = vdf_strings(&text);
                if let Some(w) = t.windows(2).find(|w| w[0].eq_ignore_ascii_case("installdir")) {
                    folder = w[1].clone();
                }
            }
            out.push(apps.join("common").join(&folder));
        }
    }
    out
}

// The game in a folder an install names: the folder itself, its "Supreme Commander Forged Alliance", or one folder
// down (a bundle such as GOG's Supreme Commander Gold may hold both games side by side)
fn game_in(dir: &Path) -> Option<PathBuf> {
    if dir.as_os_str().is_empty() || !dir.is_dir() {
        return None;
    }
    if is_game(dir) {
        return Some(dir.to_path_buf());
    }
    if is_game(&dir.join(STEAM_FOLDER)) {
        return Some(dir.join(STEAM_FOLDER));
    }
    let mut subs: Vec<PathBuf> = fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
    subs.sort();
    // (the Forged Alliance one first: a bundle's other game has the same exe name)
    subs.sort_by_key(|p| !p.to_string_lossy().to_ascii_lowercase().contains("forged"));
    subs.into_iter().find(|p| is_game(p))
}

fn names_the_game(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    n.contains("forged alliance") || n.contains("supreme commander")
}

// A `reg query ... /s` listing's blocks: each key's values, by name (lower case)
fn reg_blocks(text: &str) -> Vec<HashMap<String, String>> {
    let mut out = Vec::new();
    let mut cur: Option<HashMap<String, String>> = None;
    for line in text.lines() {
        if line.starts_with("HKEY_") {
            if let Some(b) = cur.take() {
                out.push(b);
            }
            cur = Some(HashMap::new());
        } else if let (Some(b), Some((n, v))) = (cur.as_mut(), reg_line(line)) {
            b.insert(n.to_ascii_lowercase(), v);
        }
    }
    out.extend(cur);
    out
}

// GOG's registry keys (GOG.com\Games\<id>: gameName, path), its installers' entries in the installed-programs list
// (DisplayName, InstallLocation), and the disc version's key (THQ\Gas Powered Games): the folders they name for the
// game. Untested against a real GOG copy (none was at hand); the key and value names are GOG's and Windows' own.
fn install_paths_from(gog: &str, uninstall: &str) -> Vec<(PathBuf, &'static str)> {
    let mut out = Vec::new();
    // ([launch2] 0.20.3: a key named for Forged Alliance before one named for the first game or a bundle)
    let mut blocks = reg_blocks(gog);
    blocks.sort_by_key(|b| !b.get("gamename").map_or(false, |n| n.to_ascii_lowercase().contains("forged alliance")));
    for b in blocks {
        if names_the_game(b.get("gamename").map(String::as_str).unwrap_or("")) {
            for k in ["path", "workingdir", "exe"] {
                if let Some(v) = b.get(k).filter(|v| !v.is_empty()) {
                    let p = PathBuf::from(v);
                    // (exe is a file: its folder, or the one above a bin\)
                    let dir = if k == "exe" {
                        p.parent().and_then(|d| if d.ends_with("bin") { d.parent() } else { Some(d) }).map(Path::to_path_buf).unwrap_or(p)
                    } else {
                        p
                    };
                    out.push((dir, "GOG"));
                }
            }
        }
    }
    for b in reg_blocks(uninstall) {
        if names_the_game(b.get("displayname").map(String::as_str).unwrap_or("")) {
            if let Some(v) = b.get("installlocation").filter(|v| !v.is_empty()) {
                out.push((PathBuf::from(v.trim_matches('"')), "the installed programs list"));
            }
            // ([fixlaunch] 0.23.3) an Inno Setup disc copy (its uninstall key "<name>_is1") says it in "Inno Setup: App Path", and
            // names its own program in DisplayIcon and UninstallString, which sit in the game's folder
            if let Some(v) = b.get("inno setup: app path").filter(|v| !v.is_empty()) {
                out.push((PathBuf::from(v.trim_matches('"')), "the installed programs list"));
            }
            for k in ["displayicon", "uninstallstring"] {
                if let Some(d) = b.get(k).and_then(|v| folder_of_program(v)) {
                    out.push((d, "the installed programs list"));
                }
            }
        }
    }
    out
}

// The folder a registry value's program sits in: `"C:\x\unins000.exe" /SILENT`, `C:\x\bin\game.exe,0`; the folder above a bin\
fn folder_of_program(v: &str) -> Option<PathBuf> {
    let v = v.trim();
    let path = if let Some(rest) = v.strip_prefix('"') {
        rest.split('"').next()?.to_string()
    } else {
        let low = v.to_ascii_lowercase();
        v[..low.find(".exe")? + 4].to_string()
    };
    let dir = Path::new(&path).parent()?;
    if dir.as_os_str().is_empty() {
        return None;
    }
    let dir = if dir.file_name().map_or(false, |n| n.eq_ignore_ascii_case("bin")) { dir.parent()? } else { dir };
    Some(dir.to_path_buf())
}

// The folders the disc version's registry key names (`reg query /s`'s text): every value that is a path, or a program's path
fn disc_paths_from(text: &str) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    for b in reg_blocks(text) {
        let mut vals: Vec<(&String, &String)> = b.iter().collect();
        vals.sort();
        for (_, v) in vals {
            let v = v.trim().trim_matches('"');
            let drive = v.len() > 3 && v.as_bytes()[1] == b':' && (v.as_bytes()[2] == b'\\' || v.as_bytes()[2] == b'/');
            if !drive {
                continue;
            }
            let p = if v.to_ascii_lowercase().ends_with(".exe") { folder_of_program(v) } else { Some(PathBuf::from(v)) };
            if let Some(p) = p.filter(|p| !out.contains(p)) {
                out.push(p);
            }
        }
    }
    out
}

fn gog_game() -> Option<(PathBuf, &'static str)> {
    install_candidates().iter().find_map(|(c, from)| game_in(c).map(|d| (d, *from)))
}

// Every folder the registry or a usual place names for a GOG or disc copy, in the order they are tried
fn install_candidates() -> Vec<(PathBuf, &'static str)> {
    let gog: String = ["HKLM\\SOFTWARE\\WOW6432Node\\GOG.com\\Games", "HKLM\\SOFTWARE\\GOG.com\\Games"]
        .iter()
        .filter_map(|k| reg_query(&[k, "/s"]))
        .collect::<Vec<_>>()
        .join("\n");
    let uninstall: String = [
        "HKLM\\SOFTWARE\\WOW6432Node\\Microsoft\\Windows\\CurrentVersion\\Uninstall",
        "HKLM\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall",
        "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall",
    ]
    .iter()
    .filter_map(|k| reg_query(&[k, "/s"]))
    .collect::<Vec<_>>()
    .join("\n");
    let mut candidates = install_paths_from(&gog, &uninstall);
    // the disc version's own key: any value of it that names a folder (or the game's program, whose folder is the one above bin\)
    // ([fixlaunch] 0.23.3: until 0.23.2 only a value called InstallationDirectory, which no real disc copy was seen to have)
    let thq: String = ["HKLM\\SOFTWARE\\WOW6432Node\\THQ\\Gas Powered Games\\Supreme Commander - Forged Alliance",
                       "HKLM\\SOFTWARE\\THQ\\Gas Powered Games\\Supreme Commander - Forged Alliance"]
        .iter()
        .filter_map(|k| reg_query(&[k, "/s"]))
        .collect::<Vec<_>>()
        .join("\n");
    candidates.extend(disc_paths_from(&thq).into_iter().map(|p| (p, "the disc version")));
    // The usual folders, when nothing names it ([launch2] 0.20.3: on every fixed drive, not C, D and E only, and its
    // Games folder too: a player's GOG copies were in J:\Games; [fixlaunch] 0.23.3: the drive's top, Program Files and the
    // disc installers' own names too: "Supreme Commander\Forged Alliance" (an Inno Setup disc copy), "THQ\Gas Powered Games")
    let mut roots: Vec<(PathBuf, &'static str)> = Vec::new();
    for d in fixed_drives() {
        for f in ["GOG Games", "GOG Galaxy\\Games"] {
            roots.push((PathBuf::from(format!("{}:\\{}", d, f)), "a GOG games folder"));
        }
        for f in ["", "Games", "Игры", "Program Files (x86)", "Program Files", "Program Files (x86)\\Supreme Commander", "Program Files\\Supreme Commander",
                  "Program Files (x86)\\THQ\\Gas Powered Games", "Program Files\\THQ\\Gas Powered Games", "THQ\\Gas Powered Games"] {
            roots.push((PathBuf::from(format!("{}:\\{}", d, f)), "a usual games folder"));
        }
    }
    for var in ["ProgramFiles(x86)", "ProgramFiles"] {
        if let Ok(p) = std::env::var(var) {
            roots.push((Path::new(&p).join("GOG Galaxy").join("Games"), "a GOG games folder"));
            for f in ["Supreme Commander", "THQ\\Gas Powered Games"] {
                roots.push((Path::new(&p).join(f), "a usual games folder"));
            }
        }
    }
    for (r, label) in roots {
        // (the folder itself, when it is the game's: "...\Supreme Commander - Forged Alliance")
        if r.file_name().map_or(false, |n| names_the_game(&n.to_string_lossy())) {
            candidates.push((r.clone(), label));
        }
        for e in fs::read_dir(&r).into_iter().flatten().flatten() {
            if names_the_game(&e.file_name().to_string_lossy()) {
                candidates.push((e.path(), label));
            }
        }
    }
    candidates
}

// The letters of this PC's fixed drives (GetLogicalDrives, GetDriveTypeW: DRIVE_FIXED), not network or removable ones
fn fixed_drives() -> Vec<char> {
    #[cfg(windows)]
    {
        #[link(name = "kernel32")]
        extern "system" {
            fn GetLogicalDrives() -> u32;
            fn GetDriveTypeW(root: *const u16) -> u32;
        }
        let mask = unsafe { GetLogicalDrives() };
        return (0..26u8)
            .filter(|i| mask & (1 << i) != 0)
            .map(|i| (b'A' + i) as char)
            .filter(|c| {
                let w: Vec<u16> = format!("{}:\\", c).encode_utf16().chain(std::iter::once(0)).collect();
                unsafe { GetDriveTypeW(w.as_ptr()) == 3 }
            })
            .collect();
    }
    #[cfg(not(windows))]
    Vec::new()
}

fn settings_file(root: &Path) -> PathBuf {
    root.join("launcher").join("settings.json")
}

fn read_settings(root: &Path) -> Map<String, Value> {
    fs::read_to_string(settings_file(root))
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default()
}

// launcher/settings.json: {"gameDir": "..."}, the player's own choice (Settings)
fn settings_game(root: &Path) -> Option<PathBuf> {
    game_from_choice(read_settings(root).get("gameDir")?.as_str()?).ok()
}

// play/paths.lua's GameDir = [[...]] (Play-FA64.ps1 and every launch of our fork write it)
fn paths_lua_game(root: &Path) -> Option<PathBuf> {
    let text = fs::read_to_string(root.join("play").join("paths.lua")).ok()?;
    let start = text.find("GameDir = [[")? + "GameDir = [[".len();
    let end = start + text[start..].find("]]")?;
    let dir = PathBuf::from(&text[start..end]);
    is_game(&dir).then_some(dir)
}

// The folder as the disk spells it (Steam's registry value is lower case: "d:/games/steam")
fn as_on_disk(dir: PathBuf) -> PathBuf {
    match fs::canonicalize(&dir) {
        Ok(c) => {
            let s = c.to_string_lossy();
            PathBuf::from(s.strip_prefix(r"\\?\").unwrap_or(&s).to_string())
        }
        Err(_) => dir,
    }
}

// [fixlaunch] (0.23.3) The first folder that holds something of the game that cannot be used (RF-104 for it), among the ones
// Steam, GOG, the disc installer's registry keys and the usual places name; None when none does.
fn unusable_copy() -> Option<String> {
    let mut dirs = steam_dirs();
    dirs.extend(install_candidates().into_iter().map(|(d, _)| d));
    let mut seen: Vec<String> = Vec::new();
    for d in dirs {
        let key = d.to_string_lossy().to_ascii_lowercase().trim_end_matches('\\').to_string();
        if seen.contains(&key) || !d.is_dir() {
            continue;
        }
        seen.push(key);
        if let Some(e) = why_not_game(&d, &d.display().to_string()) {
            return Some(e);
        }
        let mut subs: Vec<PathBuf> = fs::read_dir(&d).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
        subs.sort();
        if let Some(e) = subs.iter().find_map(|p| why_not_game(p, &p.display().to_string())) {
            return Some(e);
        }
    }
    None
}

// The kind of copy, in words for Settings
fn store_of(dir: &Path, source: &str, exe: Option<&str>) -> &'static str {
    let low = dir.to_string_lossy().to_ascii_lowercase();
    if source.starts_with("Steam") || low.contains("steamapps") {
        "Steam"
    } else if source.contains("GOG") || low.contains("gog") {
        "GOG"
    } else if source.contains("disc") || exe == Some("ForgedAlliance.exe") {
        "a disc copy"
    } else {
        "another copy"
    }
}

// The languages the copy has text for: the loc_XX.scd files of gamedata\ ("RU" for loc_RU.scd), sorted
fn game_languages(dir: &Path) -> Vec<String> {
    let mut out: Vec<String> = fs::read_dir(dir.join("gamedata")).into_iter().flatten().flatten()
        .filter_map(|e| {
            let n = e.file_name().to_string_lossy().to_string();
            let low = n.to_ascii_lowercase();
            (low.starts_with("loc_") && low.ends_with(".scd")).then(|| n[4..n.len() - 4].to_ascii_uppercase())
        })
        .collect();
    out.sort();
    out
}

fn find_game(root: Option<&Path>) -> Option<(PathBuf, &'static str)> {
    let found = if let Some(d) = root.and_then(settings_game) {
        Some((d, "your setting"))
    } else if let Some(d) = steam_game() {
        Some((d, "Steam (app 9420)"))
    } else if let Some(found) = gog_game() {
        Some(found)
    } else {
        root.and_then(paths_lua_game).map(|d| (d, "play/paths.lua"))
    };
    found.map(|(d, s)| (as_on_disk(d), s))
}

// The file version in an exe's version resource (VS_FIXEDFILEINFO, found by its signature 0xFEEF04BD).
fn file_version(path: &Path) -> Option<String> {
    let data = fs::read(path).ok()?;
    let i = data.windows(4).position(|w| w == [0xBD, 0x04, 0xEF, 0xFE])?;
    let rd = |o: usize| data.get(i + o..i + o + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    let (ms, ls) = (rd(8)?, rd(12)?);
    let mut parts = vec![ms >> 16, ms & 0xffff, ls >> 16, ls & 0xffff];
    while parts.len() > 2 && parts.last() == Some(&0) {
        parts.pop();
    }
    Some(parts.iter().map(|p| p.to_string()).collect::<Vec<_>>().join("."))
}

// The first 8 hex digits of a file's SHA-256, as CHANGES.md names the builds
fn short_hash(path: &Path) -> Option<String> {
    use sha2::{Digest, Sha256};
    let data = fs::read(path).ok()?;
    let digest = Sha256::digest(&data);
    Some(digest.iter().take(4).map(|b| format!("{:02x}", b)).collect())
}

// --- the session: a plain GameConfig table ---

const BANNED: [&str; 11] =
    ["function", "dofile", "loadstring", "loadfile", "require", "os", "io", "debug", "setmetatable", "getfenv", "setfenv"];

// '...' strings (with \ escapes) blanked to '' before looking for code; an unclosed one stays as it is
fn blank_strings(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '\'' {
            let mut j = i + 1;
            let mut closed = false;
            while j < chars.len() {
                match chars[j] {
                    '\\' => j += 2,
                    '\'' => {
                        closed = true;
                        break;
                    }
                    _ => j += 1,
                }
            }
            if closed {
                out.push_str("''");
                i = j + 1;
                continue;
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

// The bridge's session_ok: comments and the table only; no function, library or concatenation, no calls.
fn session_ok(text: &str) -> bool {
    let text = text.trim_start_matches('\u{feff}');
    if text.len() >= 200_000 {
        return false;
    }
    let body = text.lines().filter(|l| !l.trim_start().starts_with("--")).collect::<Vec<_>>().join("\n");
    if !body.trim_start().starts_with("GameConfig = {") {
        return false;
    }
    let stripped = blank_strings(&body);
    if stripped.contains("..") || stripped.contains('(') || stripped.contains(')') {
        return false;
    }
    !stripped.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).any(|w| BANNED.contains(&w))
}

fn size_parts(s: &str) -> Option<(String, String)> {
    let (w, h) = s.split_once('x')?;
    let num = |p: &str| (3..=5).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_digit());
    (num(w) && num(h)).then(|| (w.to_string(), h.to_string()))
}

#[repr(C)]
#[derive(Default)]
struct LocalTime {
    year: u16,
    month: u16,
    day_of_week: u16,
    day: u16,
    hour: u16,
    minute: u16,
    second: u16,
    ms: u16,
}

#[cfg(windows)]
#[link(name = "kernel32")]
extern "system" {
    fn GetLocalTime(t: *mut LocalTime);
}

fn stamp() -> String {
    let mut t = LocalTime::default();
    #[cfg(windows)]
    unsafe {
        GetLocalTime(&mut t)
    };
    format!("{:04}{:02}{:02}-{:02}{:02}{:02}", t.year, t.month, t.day, t.hour, t.minute, t.second)
}

fn new_seed() -> u32 {
    let n = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(1);
    ((n ^ (n >> 31)) % 2_000_000_000) as u32
}

// --- manifests ---

fn load_dir(dir: &Path) -> Vec<(PathBuf, Result<Value, String>)> {
    let mut out = Vec::new();
    if let Ok(entries) = fs::read_dir(dir) {
        for e in entries.flatten() {
            let p = e.path();
            if p.extension().map(|x| x.eq_ignore_ascii_case("json")).unwrap_or(false) {
                let parsed = fs::read_to_string(&p)
                    .map_err(|e| e.to_string())
                    .and_then(|t| serde_json::from_str::<Value>(&t).map_err(|e| e.to_string()))
                    .and_then(|v| {
                        if v.get("manifest_version").and_then(Value::as_u64) != Some(1) {
                            Err("not a format-1 manifest".to_string())
                        } else if v.get("id").and_then(Value::as_str).unwrap_or("").is_empty() {
                            Err("no id".to_string())
                        } else {
                            Ok(v)
                        }
                    });
                out.push((p, parsed));
            }
        }
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

fn engine_manifests(root: &Path) -> Vec<(PathBuf, Result<Value, String>)> {
    load_dir(&root.join("launcher").join("engines"))
}

// The manifests whose games' files the launcher lists (replays, saves, logs). The test launcher (Launcher-Test.bat sets
// SC64_TEST_BUILD) lists only the test engine's when this copy has one (its games play on releases/test-profile), so
// the player's own last game, replays and saves never show in it (launcher 0.17.0-test.2, 2026-12-09).
fn listed_manifests(root: &Path) -> Vec<Value> {
    test_only(engine_manifests(root).into_iter().filter_map(|(_, m)| m.ok()).collect(), std::env::var_os("SC64_TEST_BUILD").is_some())
}

fn test_only(all: Vec<Value>, test_build: bool) -> Vec<Value> {
    if !test_build {
        return all;
    }
    let test: Vec<Value> = all.iter().filter(|m| str_of(m, "id").ends_with("-test")).cloned().collect();
    if test.is_empty() { all } else { test }
}

fn find_engine(root: &Path, id: &str) -> Option<Value> {
    engine_manifests(root).into_iter().filter_map(|(_, m)| m.ok()).find(|m| m.get("id").and_then(Value::as_str) == Some(id))
}

fn str_of<'a>(v: &'a Value, key: &str) -> &'a str {
    v.get(key).and_then(Value::as_str).unwrap_or("")
}

// What placeholders mean: values, flags (for "if") and lists (for "each")
#[derive(Clone, Default)]
struct Vars {
    s: HashMap<String, String>,
    flags: HashSet<String>,
    lists: HashMap<String, Vec<HashMap<String, String>>>,
}

impl Vars {
    fn set(&mut self, k: &str, v: impl Into<String>) {
        self.s.insert(k.to_string(), v.into());
    }
}

const PATH_PLACEHOLDERS: [&str; 7] = ["{project}", "{exe_dir}", "{game_dir}", "{localappdata}", "{content:", "{steam_dir}", "{documents}"];

// A template string filled: {name} by its value, {{ as {. A string that begins with a path placeholder gets
// Windows separators (manifests write paths with /).
fn fill(t: &str, v: &Vars) -> Result<String, String> {
    let mut out = String::new();
    let mut rest = t;
    while let Some(i) = rest.find('{') {
        out.push_str(&rest[..i]);
        let after = &rest[i + 1..];
        if let Some(stripped) = after.strip_prefix('{') {
            out.push('{');
            rest = stripped;
            continue;
        }
        let j = after.find('}').ok_or_else(|| format!("an unclosed {{ in \"{}\"", t))?;
        let name = &after[..j];
        let val = v.s.get(name).ok_or_else(|| match name {
            "game_dir" => "RF-101|Forged Alliance was not found: set your own folder on the Settings page.".to_string(),
            "steam_exe" | "steam_dir" => "Steam was not found on this PC.".to_string(),
            _ => format!("nothing for {{{}}} in \"{}\"", name, t),
        })?;
        out.push_str(val);
        rest = &after[j + 1..];
    }
    out.push_str(rest);
    if PATH_PLACEHOLDERS.iter().any(|p| t.starts_with(p)) {
        out = out.replace('/', "\\");
    }
    Ok(out)
}

// A manifest's args (strings, "if", "pick", "each") into a command line
fn expand(items: &Value, v: &Vars, out: &mut Vec<String>) -> Result<(), String> {
    let list = items.as_array().ok_or("args must be a list")?;
    for item in list {
        match item {
            Value::String(t) => out.push(fill(t, v)?),
            Value::Object(o) => {
                if let Some(c) = o.get("if").and_then(Value::as_str) {
                    let branch = if v.flags.contains(c) { "then" } else { "else" };
                    if let Some(b) = o.get(branch) {
                        expand(b, v, out)?;
                    }
                } else if let Some(name) = o.get("pick").and_then(Value::as_str) {
                    let val = v.s.get(name).cloned().unwrap_or_default();
                    if let Some(b) = o.get(&val).filter(|_| val != "pick").or_else(|| o.get("else")) {
                        expand(b, v, out)?;
                    }
                } else if let Some(name) = o.get("each").and_then(Value::as_str) {
                    let args = o.get("args").ok_or("an \"each\" without \"args\"")?;
                    for entry in v.lists.get(name).map(|l| l.as_slice()).unwrap_or(&[]) {
                        let mut w = v.clone();
                        for (k, x) in entry {
                            w.set(k, x.clone());
                        }
                        expand(args, &w, out)?;
                    }
                } else {
                    return Err(format!("an item the launcher does not know: {}", item));
                }
            }
            _ => return Err(format!("an item the launcher does not know: {}", item)),
        }
    }
    Ok(())
}

// The player's Documents folder as Windows has it (OneDrive may hold it), else the profile's. [launch2] (0.20.3, PR-59) the
// shell's own answer, SHGetKnownFolderPath(FOLDERID_Documents) in UTF-16, as the game asks SHGetFolderPathW: until 0.20.2
// the registry's "Shell Folders"\Personal read through reg.exe's text, garbled for a Cyrillic name (a map folder of that
// garbled name was made and used; it is left where it is, no longer used: maps go in the real one).
// [B1] (0.18.5) SC64_DOCUMENTS, when set, names another: a test's scratch Documents (as SC64_PROJECT names a test's copy;
// the game is then started with --folder PERSONAL=<the same>), so a test never reads or writes the player's own.
fn documents_dir() -> Option<String> {
    if let Some(d) = std::env::var("SC64_DOCUMENTS").ok().filter(|d| !d.trim().is_empty()) {
        return Some(d);
    }
    if let Some(d) = winfolders::documents() {
        return Some(d.display().to_string());
    }
    std::env::var("USERPROFILE").ok().map(|p| format!("{}\\Documents", p))
}

// FAF's vault folder: maps\ and mods\ below it (play/init_play.lua, launcher/content/player-mods.json)
fn vault_dir(documents: &str) -> PathBuf {
    Path::new(documents).join("My Games").join("Gas Powered Games").join("Supreme Commander Forged Alliance")
}

// What every launch knows before its engine: the folders, Steam, the time (injected for the tests)
struct Base {
    root: PathBuf,
    game_dir: Option<PathBuf>,
    steam_exe: Option<PathBuf>,
    localappdata: String,
    documents: Option<String>,
    stamp: String,
    seed: u32,
}

impl Base {
    fn now(root: &Path) -> Base {
        Base { game_dir: find_game(Some(root)).map(|(d, _)| d), steam_exe: steam_exe(), stamp: stamp(), seed: new_seed(), ..Base::light(root) }
    }

    // (for listing: no game, Steam, time or seed)
    fn light(root: &Path) -> Base {
        Base { root: root.to_path_buf(), game_dir: None, steam_exe: None, localappdata: local_app_data(), documents: documents_dir(),
               stamp: String::new(), seed: 0 }
    }

    fn vars(&self) -> Vars {
        let mut v = Vars::default();
        v.set("project", self.root.display().to_string());
        v.set("localappdata", self.localappdata.clone());
        if let Some(d) = &self.documents {
            v.set("documents", d.clone());
            if vault_dir(d).is_dir() {
                v.flags.insert("vault".into()); // (RTS Core's --vault: only a folder that is there)
            }
        }
        v.set("stamp", self.stamp.clone());
        v.set("seed", self.seed.to_string());
        if let Some(g) = &self.game_dir {
            v.set("game_dir", g.display().to_string());
        }
        if let Some(s) = &self.steam_exe {
            v.set("steam_exe", s.display().to_string());
            if let Some(d) = s.parent() {
                v.set("steam_dir", d.display().to_string());
            }
        }
        v
    }
}

// The engine's own values: its exe, its content
// A content file, there: a name with one `*` (gamedata/loc_*.scd: any language's) needs one file that matches, in
// any case, as Windows names them (a Russian copy has loc_RU.scd, not loc_US.scd)
fn file_there(dir: &Path, f: &str) -> bool {
    let Some((head, tail)) = f.split_once('*') else { return dir.join(f).is_file() };
    let (folder, prefix) = match head.rfind('/') {
        Some(i) => (dir.join(&head[..i]), head[i + 1..].to_ascii_lowercase()),
        None => (dir.to_path_buf(), head.to_ascii_lowercase()),
    };
    let suffix = tail.to_ascii_lowercase();
    fs::read_dir(&folder).map(|rd| rd.flatten().any(|e| {
        let n = e.file_name().to_string_lossy().to_ascii_lowercase();
        n.len() >= prefix.len() + suffix.len() && n.starts_with(&prefix) && n.ends_with(&suffix) && e.path().is_file()
    })).unwrap_or(false)
}

// [gamecode4] The archives the Forged Alliance install ships in its gamedata folder (the Steam copy's 16; a language adds its
// loc_<LANG>.scd). The game mounts every .scd in that folder, in name order, so an extra one (a mod copied there: a unit cap
// mod, a texture pack) makes this PC's game code differ from everyone else's and an online start is refused ("the game code
// differs", PR-81, PR-152). Names only, lower case.
const STOCK_ARCHIVES: [&str; 16] = ["ambience", "editor", "effects", "env", "lua", "meshes", "mods", "mohodata", "moholua", "objects",
    "projectiles", "props", "schook", "skins", "textures", "units"];

// [gamecode4] The .scd files in the game's gamedata folder that are not the stock ones nor a language's (loc_*.scd), sorted,
// as the disk spells them; at most 24. Only reads the folder (never changes it); not a recursive look: the game mounts the
// folder's own .scd files only. Empty when the folder can't be read.
fn extra_archives(game: &Path) -> Vec<String> {
    let mut out: Vec<String> = fs::read_dir(game.join("gamedata")).map(|rd| rd.flatten().filter(|e| e.path().is_file()).filter_map(|e| {
        let name = e.file_name().to_string_lossy().into_owned();
        let low = name.to_ascii_lowercase();
        let stem = low.strip_suffix(".scd")?;
        (!STOCK_ARCHIVES.contains(&stem) && !stem.starts_with("loc_")).then_some(name)
    }).collect()).unwrap_or_default();
    out.sort_by_key(|n| n.to_ascii_lowercase());
    out.truncate(24);
    out
}

// [loudmode] (0.22.1) Where a content is: the folder the player chose for it (the manifest's "path_setting" names the key of
// launcher/settings.json that holds it), else the manifest's "path".
fn content_path(base: &Base, content: &Value, v: &Vars) -> Result<String, String> {
    if let Some(key) = content.get("path_setting").and_then(Value::as_str) {
        if let Some(p) = read_settings(&base.root).get(key).and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()) {
            return Ok(p.to_string());
        }
    }
    fill(str_of(content, "path"), v)
}

// [loudmode] (0.22.1) What a content's folder lacks, in words: its "files" and "folders" (all there), and its "one_of": at least
// one of those files there, and, when "one_of_has" gives a word, one that holds that word (the original game's own
// bin/SupComDataPath.lua is not LOUD's, and does not name it). Only read.
fn content_missing(dir: &Path, content: &Value) -> Vec<String> {
    let list = |k: &str| content.get(k).and_then(Value::as_array).map(|l| l.iter().filter_map(Value::as_str).map(str::to_string).collect::<Vec<_>>()).unwrap_or_default();
    let mut missing: Vec<String> = list("files").into_iter().filter(|f| !file_there(dir, f)).collect();
    missing.extend(list("folders").into_iter().filter(|f| !dir.join(f).is_dir()).map(|f| f + "/"));
    let one_of = list("one_of");
    if !one_of.is_empty() {
        let has = str_of(content, "one_of_has");
        let ok = one_of.iter().any(|f| {
            let p = dir.join(f);
            p.is_file() && (has.is_empty() || fs::read(&p).map(|b| String::from_utf8_lossy(&b).contains(has)).unwrap_or(false))
        });
        if !ok {
            missing.push(format!("one of {}{}", one_of.join(" or "), if has.is_empty() { String::new() } else { format!(" that belongs to {}", has) }));
        }
    }
    missing
}

fn engine_vars(base: &Base, m: &Value) -> Result<Vars, String> {
    let mut v = base.vars();
    let name = str_of(m, "name");
    if let Some(list) = m.pointer("/needs/content").and_then(Value::as_array) {
        for c in list.iter().filter_map(Value::as_str) {
            let content = load_dir(&base.root.join("launcher").join("content"))
                .into_iter()
                .filter_map(|(_, r)| r.ok())
                .find(|x| str_of(x, "id") == c)
                .ok_or_else(|| format!("{} needs the content \"{}\", which has no manifest in launcher/content.", name, c))?;
            let dir = content_path(base, &content, &v)?;
            if !Path::new(&dir).exists() {
                return Err(format!("{} needs {}, which is not there: {}", name, str_of(&content, "name"), dir));
            }
            // the content's own files and folders, all there (G1: the install checked before a launch, only read)
            let missing = content_missing(Path::new(&dir), &content);
            if !missing.is_empty() {
                return Err(format!("RF-102|{} needs {}, and {} {} missing from {}: {}. {}", name, str_of(&content, "name"), missing.len(),
                                   if missing.len() == 1 { "is" } else { "are" }, dir, missing.join(", "), str_of(&content, "repair")).trim().to_string());
            }
            v.set(&format!("content:{}", c), dir);
        }
    }
    let exe = fill(str_of(m, "exe"), &v)?;
    v.set("exe", exe.clone());
    if let Some(d) = Path::new(&exe).parent() {
        v.set("exe_dir", d.display().to_string());
    }
    Ok(v)
}

fn ai_name(config: &Value, key: &str) -> String {
    config.pointer(&format!("/aiNames/{}", key)).and_then(Value::as_str).unwrap_or(key).to_string()
}

// The armies table and the options, as placeholders; and what the engine cannot take, said
fn lobby_vars(config: &Value, kind: &Value, engine: &str, v: &mut Vars, notes: &mut Vec<String>) -> Result<(), String> {
    let map = str_of(config, "map");
    if map.is_empty() || map.contains(['/', '\\', ':']) || map.contains("..") {
        return Err("No map chosen.".into());
    }
    v.set("map", map);
    // [B1] (0.18.5) the map's scenario file as the catalog found it (a community map's "name.v0012/name_scenario.lua"),
    // when the page sends it and it is one of that folder's; else the original game's way of naming it
    let scenario = str_of(config, "scenario");
    let own = format!("/maps/{}/", map).to_ascii_lowercase();
    let fits = scenario.to_ascii_lowercase().starts_with(&own) && scenario.to_ascii_lowercase().ends_with("_scenario.lua")
        && !scenario[own.len()..].contains(['/', '\\', ':']) && !scenario.contains("..");
    v.set("map_scenario", if fits { scenario.to_string() } else { format!("/maps/{}/{}_scenario.lua", map, map) });
    let opts = config.get("options").cloned().unwrap_or(Value::Null);
    let opt = |k: &str, d: &str| opts.get(k).map(|x| x.as_str().map(str::to_string).unwrap_or_else(|| x.to_string())).unwrap_or_else(|| d.to_string());
    v.set("victory", opt("Victory", "demoralization"));
    v.set("fog", opt("FogOfWar", "explored"));
    v.set("unit_cap", opt("UnitCap", "1000"));

    let spec = kind.get("players").cloned().unwrap_or(Value::Null);
    let takes = |k: &str| spec.get(k).and_then(Value::as_bool).unwrap_or(true);
    let mut slots: Vec<Value> = config.get("slots").and_then(Value::as_array).cloned().unwrap_or_default();
    slots.retain(|s| str_of(s, "kind") != "open");
    slots.sort_by_key(|s| s.get("spot").and_then(Value::as_u64).unwrap_or(0));
    // (0.23.3, pg-launcher: the survival playground's cards start a battle with one army when the player picks no AI teammate: the game takes it,
    // many survival maps scale their waves by the number of armies. The Skirmish page sets `allowSingle` too for a player alone on the map, with
    // the victory condition Sandbox, as the game's own lobby does; everywhere else the check stays.)
    let single_ok = config.get("allowSingle").and_then(Value::as_bool).unwrap_or(false);
    if slots.len() < 2 && !(single_ok && slots.len() == 1 && str_of(&slots[0], "kind") == "human") {
        return Err("A battle needs at least two armies.".into());
    }
    v.set("armies", slots.len().to_string());
    let spot = |s: &Value| s.get("spot").and_then(Value::as_u64).unwrap_or(0);
    let open_slots = takes("open_slots");
    if !open_slots && slots.iter().enumerate().any(|(i, s)| spot(s) != i as u64 + 1) {
        notes.push(format!("{} fills the first start spots, so the armies start at spots 1 to {}, in the table's order.", engine, slots.len()));
    }
    let human = slots.iter().position(|s| str_of(s, "kind") == "human");
    // (no slot the player's: he spectates, only where the engine's manifest says it can start him as an observer,
    // "players": {"spectate": true}; 2026-11-29)
    if human.is_none() && !spec.get("spectate").and_then(Value::as_bool).unwrap_or(false) {
        return Err(format!("{} can't start you as a spectator: pick yourself in one of the slots.", engine));
    }
    v.set("player", human.map(|i| (i + 1).to_string()).unwrap_or_else(|| "0".into()));
    v.set("player_spot", human.map(|i| spot(&slots[i]).to_string()).unwrap_or_else(|| "0".into()));

    // teams: everyone for themselves, odd spots against even, or another split
    let teams: Vec<(u64, i64)> = slots
        .iter()
        .enumerate()
        .map(|(i, s)| (if open_slots { spot(s) } else { i as u64 + 1 }, s.get("team").and_then(Value::as_i64).unwrap_or(0)))
        .collect();
    let layout = if teams.iter().all(|t| t.1 == 0) {
        "ffa"
    } else {
        let side = |odd: bool| teams.iter().filter(|t| (t.0 % 2 == 1) == odd).map(|t| t.1).collect::<HashSet<_>>();
        let (odd, even) = (side(true), side(false));
        if teams.iter().all(|t| t.1 != 0) && odd.len() == 1 && even.len() == 1 && odd != even { "odd-even" } else { "custom" }
    };
    v.set("teams_layout", layout);
    if let Some(list) = spec.get("teams").and_then(Value::as_array) {
        let has: Vec<&str> = list.iter().filter_map(Value::as_str).collect();
        if !has.contains(&layout) {
            let instead = if has.contains(&"odd-even") { "odd start spots against even" } else { "everyone for themselves" };
            notes.push(format!("{} can't make these teams, so it plays {}.", engine, instead));
        }
    }
    if !takes("factions") || !takes("colors") {
        let what = match (takes("factions"), takes("colors")) {
            (false, false) => "the factions and colours",
            (false, true) => "the factions",
            _ => "the colours",
        };
        notes.push(format!("{} picks {} itself.", engine, what));
    }

    // the AI armies: their army number, start spot, and AI (one the engine has, or its stand-in)
    let (keys, fallback): (Option<Vec<String>>, String) = match spec.get("ai") {
        Some(Value::Object(o)) => (
            o.get("keys").and_then(Value::as_array).map(|l| l.iter().filter_map(Value::as_str).map(str::to_string).collect()),
            o.get("fallback").and_then(Value::as_str).unwrap_or("reforged").to_string(),
        ),
        _ => (None, String::new()),
    };
    let mut said: HashSet<String> = HashSet::new();
    let mut ai_slots = Vec::new();
    for (i, s) in slots.iter().enumerate() {
        if str_of(s, "kind") != "ai" {
            continue;
        }
        let mut ai = str_of(s, "ai").to_string();
        if let Some(k) = &keys {
            if !k.contains(&ai) {
                if said.insert(ai.clone()) {
                    notes.push(format!("{} has no {}, so {} plays in its place.", engine, ai_name(config, &ai), ai_name(config, &fallback)));
                }
                ai = fallback.clone();
            }
        }
        ai_slots.push(HashMap::from([
            ("index".to_string(), (i + 1).to_string()),
            ("spot".to_string(), spot(s).to_string()),
            ("ai".to_string(), ai),
        ]));
    }
    v.lists.insert("ai_slots".into(), ai_slots);
    Ok(())
}

// A launch, built and not yet done
struct Plan {
    program: PathBuf,
    args: Vec<String>,
    env: Vec<(String, String)>, // (the manifest's "env", filled: e.g. RTS Core's WGPU_BACKEND)
    cwd: PathBuf,
    writes: Vec<(PathBuf, String)>,
    dirs: Vec<PathBuf>, // ([loudmode] the manifest's "make_dirs": folders the engine writes in, made before it starts)
    session_file: Option<PathBuf>,
    log: Option<PathBuf>,
    notes: Vec<String>,
    // (0.13.0) the game scripts' own arguments, after the engine's "--", always last: the UI mods turned on here
    // (/reforgeduimods uid,uid) and the muted players (/reforgedmuted name,name), for a manifest with "game_args"
    tail: Vec<String>,
}

fn inside(root: &Path, p: &Path) -> bool {
    let r = root.to_string_lossy().to_ascii_lowercase();
    let s = p.to_string_lossy().to_ascii_lowercase().replace('/', "\\");
    let r = r.trim_end_matches('\\').to_string() + "\\";
    s.starts_with(&r) && !s.split('\\').any(|c| c == "..")
}

fn plan(base: &Base, m: &Value, kind_name: &str, config: &Value) -> Result<Plan, String> {
    // ([oldgame] TODO 97) a replay of another game version, started with that version
    let old = if matches!(kind_name, "replay" | "continue") { str_of(config, "game_build") } else { "" };
    if !old.is_empty() {
        let m = oldgame::manifest_for(&base.root, m, old, kind_name)?;
        return plan(base, &m, kind_name, &json!({ "engine": config["engine"], "kind": config["kind"], "replay": config["replay"], "save": config["save"], "live": config["live"],
                                                  "fullscreen": config["fullscreen"], "size": config["size"] }));
    }
    let name = str_of(m, "name").to_string();
    let kind = m
        .pointer(&format!("/launch/{}", kind_name))
        .ok_or_else(|| format!("{} can't be started that way from the launcher ({}).", name, kind_name))?;
    let mut v = engine_vars(base, m)?;
    let mut notes = Vec::new();
    // (a live replay: the game plays the file as it grows, launcher 0.12.0 with game ui-35)
    if config.get("live").and_then(Value::as_bool).unwrap_or(false) {
        v.flags.insert("live".into());
    }
    if config.get("fullscreen").and_then(Value::as_bool).unwrap_or(false) {
        v.flags.insert("fullscreen".into());
    } else {
        v.flags.insert("windowed".into());
    }
    let (w, h) = size_parts(config.get("size").and_then(Value::as_str).unwrap_or("")).unwrap_or(("1920".into(), "1080".into()));
    v.set("width", w);
    v.set("height", h);
    if kind_name == "skirmish" {
        lobby_vars(config, kind, &name, &mut v, &mut notes)?;
        // the player's sim mods turned on: {each: "mods"} with {uid}, {name}; a gameconfig engine gets them in the
        // session's GameMods (api.js Session.build, from the same list); one whose manifest takes none says so
        let on: Vec<Value> = player_mods(base).into_iter().filter(|m| m["enabled"].as_bool().unwrap_or(false) && !m["ui_only"].as_bool().unwrap_or(false)).collect();
        let takes_mods = kind.pointer("/players/mods").and_then(Value::as_bool).unwrap_or(false);
        if !on.is_empty() && !takes_mods {
            let names: Vec<&str> = on.iter().map(|m| str_of(m, "name")).collect();
            notes.push(format!("{} doesn't take mods from the launcher, so it plays without {}.", name, names.join(", ")));
        }
        let list = if takes_mods {
            on.iter().map(|m| HashMap::from([("uid".to_string(), str_of(m, "uid").to_string()), ("name".to_string(), str_of(m, "name").to_string())])).collect()
        } else {
            Vec::new()
        };
        v.lists.insert("mods".into(), list);
    }
    // (a replay to watch, or a saved game to continue: only one of this engine's own, in its manifest's folder for
    // them, with their extension)
    for (kind, field, what) in [("replay", "replays", "replays"), ("continue", "saves", "saved games")] {
        if kind_name != kind {
            continue;
        }
        let key = if kind == "replay" { "replay" } else { "save" };
        let file = PathBuf::from(str_of(config, key));
        let r = m.get(field).ok_or_else(|| format!("{} keeps no {} the launcher knows of.", name, what))?;
        let dir = PathBuf::from(fill(str_of(r, "dir"), &v)?);
        let ext_ok = file.extension().map(|e| e.eq_ignore_ascii_case(str_of(r, "ext"))).unwrap_or(false);
        if !(inside(&dir, &file) && ext_ok && file.is_file()) {
            return Err(format!("That isn't one of {}'s {}: {}", name, what, file.display()));
        }
        v.set(key, file.display().to_string());
    }
    if kind_name == "join" {
        // (a friend's game: a name or an IPv4 address and a port, as the fork's --join takes them; nothing else)
        let a = str_of(config, "address").trim();
        if !join_address_ok(a) {
            return Err(format!("That isn't an address and a port, as 192.168.1.20:16010: \"{}\"", a));
        }
        v.set("address", a.to_string());
    }
    if kind_name == "campaign" {
        // (requested: a campaign option to start or continue: the game's own campaign screens, by
        // the fork's uimain.lua hook: a new campaign, the next operation, or the list of operations; nothing else)
        let c = str_of(config, "campaign").trim();
        if !matches!(c, "new" | "continue" | "select") {
            return Err(format!("No such way into the campaign: \"{}\"", c));
        }
        v.set("campaign", c.to_string());
    }
    if kind_name == "briefing" {
        let (mission, faction) = briefing::asked(str_of(config, "mission"), config["faction"].as_u64().unwrap_or(1))?;
        v.set("mission", mission);
        v.set("faction", faction);
    }
    let session_file = (str_of(kind, "takes") == "gameconfig")
        .then(|| base.root.join("play").join("sessions").join(format!("session_{}.lua", base.stamp)));
    if let Some(s) = &session_file {
        v.set("session", s.display().to_string());
    }
    let log = match kind.get("log").and_then(Value::as_str) {
        Some(t) => Some(PathBuf::from(fill(t, &v)?)),
        None => None,
    };
    if let Some(l) = &log {
        v.set("log", l.display().to_string());
    }
    let battle = match kind_name {
        "online" if config["lobby_mods"].is_array() => modcopies::Battle::Lobby(modcopies::wants(&config["lobby_mods"])),
        "replay" | "continue" => modcopies::Battle::File(modcopies::of_file(Path::new(str_of(config, if kind_name == "replay" { "replay" } else { "save" })))),
        "skirmish" => modcopies::Battle::Own,
        _ => modcopies::Battle::File(Vec::new()),
    };
    // (TODO 253) the map this start is for
    let map = match kind_name {
        "online" if config["lobby_map"].is_array() => mapcopies::Battle::Lobby(config["lobby_map"][0].as_str().unwrap_or("").into(), config["lobby_map"][1].as_str().unwrap_or("").into()),
        "replay" | "continue" => mapcopies::of_file(&base.root, Path::new(str_of(config, if kind_name == "replay" { "replay" } else { "save" }))),
        _ => mapcopies::Battle::Own,
    };
    let mut writes = Vec::new();
    for list in [m.get("write"), kind.get("write")].into_iter().flatten() {
        for w in list.as_array().ok_or("\"write\" must be a list")? {
            let path = PathBuf::from(fill(str_of(w, "path"), &v)?);
            if !inside(&base.root, &path) {
                return Err(format!("{}'s manifest writes outside the project folder: {}", name, path.display()));
            }
            let mut text = fill(str_of(w, "text"), &v)?;
            // (TODO 245) the one copy of each mod that this start finds
            if path == base.root.join("play").join("paths.lua") {
                if let Some(folders) = modcopies::mounts(base, &battle)? {
                    text.push_str(&modcopies::paths_text(&folders));
                }
                if let Some(folders) = base.documents.as_deref().and_then(|d| mapcopies::mounts(&base.root, &vault_dir(d).join("maps"), &map)) {
                    text.push_str(&mapcopies::paths_text(&folders));
                }
            }
            writes.push((path, text));
        }
    }
    // ([loudmode] 0.22.1: "make_dirs", in the project or in the player's own LocalAppData, never elsewhere)
    let mut dirs = Vec::new();
    for list in [m.get("make_dirs"), kind.get("make_dirs")].into_iter().flatten() {
        for d in list.as_array().ok_or("\"make_dirs\" must be a list")? {
            let path = PathBuf::from(fill(d.as_str().ok_or("a \"make_dirs\" item must be text")?, &v)?);
            if !inside(&base.root, &path) && !inside(Path::new(&base.localappdata), &path) {
                return Err(format!("{}'s manifest makes a folder outside the project and LocalAppData: {}", name, path.display()));
            }
            dirs.push(path);
        }
    }
    let mut args = Vec::new();
    expand(kind.get("args").unwrap_or(&json!([])), &v, &mut args)?;
    unitpacks::add_args(&base.root, m, kind_name, config, &v.s["exe"], &mut args);
    let mut env = Vec::new();
    for table in [m.get("env"), kind.get("env")].into_iter().flatten() {
        for (k, x) in table.as_object().ok_or("\"env\" must be a table of names and values")? {
            if k.is_empty() || k.contains('=') {
                return Err(format!("{}'s manifest has a bad environment name: {}", name, k));
            }
            env.push((k.clone(), fill(x.as_str().ok_or("an \"env\" value must be text")?, &v)?));
        }
    }
    let program = match kind.get("via").and_then(Value::as_str) {
        Some(t) => PathBuf::from(fill(t, &v)?),
        None => PathBuf::from(v.s["exe"].clone()),
    };
    let cwd = match kind.get("cwd").and_then(Value::as_str) {
        Some(t) => PathBuf::from(fill(t, &v)?),
        None => program.parent().map(Path::to_path_buf).unwrap_or_else(|| base.root.clone()),
    };
    if let Some(list) = kind.get("notes").and_then(Value::as_array) {
        notes.extend(list.iter().filter_map(Value::as_str).map(str::to_string));
    }
    let tail = if m.get("game_args").and_then(Value::as_bool).unwrap_or(false) { game_args(base) } else { Vec::new() };
    Ok(Plan { program, args, env, cwd, writes, dirs, session_file, log, notes, tail })
}

// (0.13.0) What the game's scripts are given after "--": the player's UI mods turned on in the launcher, and the players
// muted in it, each list joined by commas (none: nothing at all)
fn game_args(base: &Base) -> Vec<String> {
    let ui: Vec<String> = player_mods(base)
        .into_iter()
        .filter(|x| x["ui_only"].as_bool().unwrap_or(false) && x["enabled"].as_bool().unwrap_or(false))
        .map(|x| str_of(&x, "uid").to_string())
        .filter(|u| !u.is_empty() && !u.contains(',') && !u.contains(' '))
        .collect();
    let muted: Vec<String> = read_settings(&base.root)
        .get("muted")
        .and_then(Value::as_array)
        .map(|l| l.iter().filter_map(Value::as_str).map(|s| s.trim().replace(',', "")).filter(|s| !s.is_empty() && !s.contains(' ')).collect())
        .unwrap_or_default();
    // (fix-surv2) this week's seed from the server, for the game's own lobby; what survival.js read last, while its week lasts
    let week_seed = survival::week_seed_arg(&base.root);
    let mut out = Vec::new();
    if ui.is_empty() && muted.is_empty() && week_seed.is_none() {
        return out;
    }
    out.push("--".to_string());
    if !ui.is_empty() {
        out.push("/reforgeduimods".to_string());
        out.push(ui.join(","));
    }
    if !muted.is_empty() {
        out.push("/reforgedmuted".to_string());
        out.push(muted.join(","));
    }
    if let Some(w) = week_seed {
        out.push("/reforgedweekseed".to_string());
        out.push(w);
    }
    out
}

// A friend's game to join: host:port, the host a name or an IPv4 address (letters, digits, dots and dashes, at most
// 253), the port 1 to 65535.
fn join_address_ok(a: &str) -> bool {
    let Some((host, port)) = a.rsplit_once(':') else { return false };
    let host_ok = !host.is_empty() && host.len() <= 253
        && host.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')
        && !host.starts_with('-') && !host.starts_with('.');
    let port_ok = !port.is_empty() && port.len() <= 5 && port.chars().all(|c| c.is_ascii_digit())
        && matches!(port.parse::<u32>(), Ok(1..=65535));
    host_ok && port_ok
}

// This PC's address on its network, the one a friend types to join: the source address the system picks for its
// default route. A UDP socket's connect only looks the route up; nothing is sent.
fn lan_address_of() -> Option<String> {
    let s = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
    s.connect("192.0.2.1:9").ok()?;  // (TEST-NET-1, RFC 5737: never a real host; only the route is looked up)
    match s.local_addr().ok()?.ip() {
        std::net::IpAddr::V4(ip) if !ip.is_loopback() && !ip.is_unspecified() => Some(ip.to_string()),
        _ => None,
    }
}

fn kind_of(config: &Value) -> &str {
    match str_of(config, "kind") {
        "" => "skirmish",
        k => k,
    }
}

// --- the commands ---

// (launcher 0.20.4, PR-79: these run on the thread pool, not the window's own thread: `logs` asks Windows for the running
// programs and `mods` too, 0.1 to 0.7 s here and more with a slow disk or a virus scanner, and the window couldn't be moved meanwhile)
#[tauri::command(async)]
fn install(app: tauri::State<'_, App>) -> Value {
    let root = app.root.as_deref();
    let found = find_game(root);
    let dir = found.as_ref().map(|(d, _)| d.clone());
    let set = root.map(read_settings).and_then(|s| s.get("gameDir").and_then(Value::as_str).map(str::to_string));
    // (launcher 0.18.3) why it wasn't found: RF-103 a folder set in Settings that is there but can't be read, else RF-101
    // ([fixlaunch] 0.23.3) a folder that holds the first game only, or a program without its data, is said so (RF-104), and the
    // same when it is the one Steam, GOG or the disc installer named and nothing else was found
    let code = match (&dir, set.as_deref().filter(|s| !s.is_empty())) {
        (Some(_), _) => String::new(),
        (None, Some(s)) if Path::new(s).exists() => match fs::read_dir(s) {
            Err(e) => format!("RF-103|{}: {}", s, e),
            Ok(_) => game_from_choice(s).err().unwrap_or_else(|| "RF-101|[nogame] the folder set in Settings holds no usable Forged Alliance".to_string()),
        },
        (None, Some(s)) => game_from_choice(s).err().unwrap_or_default(),
        (None, _) => unusable_copy().unwrap_or_else(|| "RF-101|[nogame] no setting, and no Steam, GOG or disc copy of Forged Alliance was found".to_string()),
    };
    let exe = dir.as_ref().and_then(|d| game_exe(d));
    json!({
        "error": code,
        "gameDir": dir.as_ref().map(|d| d.display().to_string()).unwrap_or_default(),
        "source": found.as_ref().map(|(_, s)| *s).unwrap_or("not found"),
        "gameVersion": dir.as_ref().zip(exe).and_then(|(d, e)| file_version(&d.join("bin").join(e))).unwrap_or_default(),
        // ([fixlaunch] 0.23.3) what kind of copy it is, said in Settings: the program's name, and the languages whose loc_*.scd it has
        "gameExe": exe.unwrap_or_default(),
        "gameStore": dir.as_ref().zip(found.as_ref()).map(|(d, (_, src))| store_of(d, src, exe)).unwrap_or(""),
        "gameLanguages": dir.as_ref().map(|d| game_languages(d)).unwrap_or_default(),
        "gameCode": "the game's own, from your install",
        "ok": dir.is_some(),
        // ([fixlaunch] 0.23.3) a folder set in Settings that is no usable copy: why (RF-101/RF-104), even when Steam's or GOG's copy is used instead
        "setError": set.as_deref().filter(|s| !s.is_empty()).and_then(|s| game_from_choice(s).err()).unwrap_or_default(),
        "setDir": set.unwrap_or_default(),
        "project": root.map(|r| r.display().to_string()).unwrap_or_default(),
        // (Launcher-Test.bat, the developer's: the page plays the test game build, releases/test, when its manifest is
        // there; players have neither)
        "testBuild": std::env::var_os("SC64_TEST_BUILD").is_some(),
        // ([gamecode4] .scd files in the game's gamedata that the game doesn't ship: the page warns, read only)
        "extraScd": dir.as_ref().map(|d| extra_archives(d)).unwrap_or_default(),
    })
}

// [fixlaunch] (0.23.3) The Windows "Open" window, to point at the game's own program (bin\SupremeCommander.exe, or a disc copy's
// bin\ForgedAlliance.exe): the path chosen, or "" for Cancel. The choice is only a path; set_game_dir checks it. Tests: SC64_PICK_GAME
// holds the path ("-" for Cancel).
#[tauri::command(async)]
fn game_browse() -> Value {
    if let Some(v) = std::env::var_os("SC64_PICK_GAME") {
        let s = v.to_string_lossy().into_owned();
        return json!({ "ok": true, "path": if s == "-" { String::new() } else { s } });
    }
    #[cfg(windows)]
    {
        let p = loudmode::open_dialog(
            "Forged Alliance's program (SupremeCommander.exe, ForgedAlliance.exe)\0SupremeCommander.exe;ForgedAlliance.exe\0All files (*.*)\0*.*\0\0",
            "Find Forged Alliance: choose its program in the game's bin folder",
        );
        return json!({ "ok": true, "path": p.map(|p| p.display().to_string()).unwrap_or_default() });
    }
    #[cfg(not(windows))]
    {
        json!({ "ok": true, "path": "" })
    }
}

#[tauri::command]
fn set_game_dir(app: tauri::State<'_, App>, dir: String) -> Value {
    let Some(root) = app.root.as_deref() else { return fail("The project folder was not found.") };
    let mut s = read_settings(root);
    let dir = dir.trim().trim_matches('"').to_string();
    if dir.is_empty() {
        s.remove("gameDir");
    } else {
        // ([launch2] 0.20.3, PR-72: the game folder, its bin folder or the exe itself; the game folder is kept)
        match game_from_choice(&dir) {
            Ok(game) => {
                s.insert("gameDir".into(), json!(as_on_disk(game).display().to_string()));
            }
            Err(e) => return fail(e),
        }
    }
    match fs::write(settings_file(root), serde_json::to_string_pretty(&Value::Object(s)).unwrap_or_default()) {
        Ok(()) => json!({ "ok": true }),
        Err(e) => fail(format!("Could not save the setting: {}", e)),
    }
}

#[tauri::command(async)]
fn engines(app: tauri::State<'_, App>) -> Value {
    let Some(root) = app.root.as_deref() else { return json!([]) };
    let base = Base { game_dir: find_game(Some(root)).map(|(d, _)| d), ..Base::light(root) };
    let mut out = Vec::new();
    for (file, m) in engine_manifests(root) {
        let file = file.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
        let m = match m {
            Ok(m) => m,
            Err(e) => {
                out.push(json!({ "id": file, "name": file, "built": false, "error": e, "launches": [] }));
                continue;
            }
        };
        let vars = engine_vars(&base, &m);
        let exe = vars.as_ref().ok().and_then(|v| v.s.get("exe").cloned()).map(PathBuf::from).filter(|p| p.is_file());
        let mut version = str_of(&m, "version").to_string();
        if m.get("version_from_exe").and_then(Value::as_bool).unwrap_or(false) {
            if let Some(ver) = exe.as_deref().and_then(file_version) {
                version = ver;
            }
        }
        let build = if m.get("build_from_hash").and_then(Value::as_bool).unwrap_or(false) {
            exe.as_deref().and_then(short_hash).unwrap_or_default()
        } else {
            str_of(&m, "build").to_string()
        };
        let launches: Vec<String> = m.get("launch").and_then(Value::as_object).map(|o| o.keys().cloned().collect()).unwrap_or_default();
        out.push(json!({
            "id": str_of(&m, "id"), "name": str_of(&m, "name"), "version": version, "build": build,
            "bits": m.get("bits").cloned().unwrap_or(json!(0)), "license": str_of(&m, "license"), "note": str_of(&m, "note"),
            "default": m.get("default").and_then(Value::as_bool).unwrap_or(false),
            "built": exe.is_some(), "exe": exe.map(|p| p.display().to_string()).unwrap_or_default(),
            "launches": launches, "manifest": file,
            "installable": source_of(&base, &m).is_ok(), "downloadBytes": m.pointer("/source/bytes").cloned().unwrap_or(Value::Null),
            "updateOf": str_of(&m, "update_of"),
            "error": vars.err().unwrap_or_default(),
        }));
    }
    out.sort_by_key(|e| (!e["default"].as_bool().unwrap_or(false), e["name"].as_str().unwrap_or("").to_string()));
    Value::Array(out)
}

/// (0.24.0) The launcher's own pictures of the game's maps: ui/media/maps/<map folder in lower case>.jpg, in the program with the page.
/// Square, the whole map, as the small ones inside the map files, whose place they take on every page; a map without one keeps its own.
fn own_pictures(app: &tauri::AppHandle) -> &'static HashSet<String> {
    static NAMES: std::sync::OnceLock<HashSet<String>> = std::sync::OnceLock::new();
    NAMES.get_or_init(|| app.asset_resolver().iter().filter_map(|(path, _)| path.trim_start_matches('/').strip_prefix("media/maps/")?.strip_suffix(".jpg").map(str::to_string)).collect())
}

// A map's picture as the page loads it: the launcher's own for one of the game's maps, else the one in the cache
fn picture_address(m: &mut Value, games: bool, own: &HashSet<String>) {
    let name = str_of(m, "folder").to_ascii_lowercase();
    if games && own.contains(&name) {
        m["preview"] = json!(format!("media/maps/{}.jpg", name));
    } else if let Some(p) = m.get("preview").and_then(Value::as_str).map(str::to_string) {
        m["preview"] = json!(cache_url(&p));
    }
}

/// (TODO 265) The campaign's missions with their pictures (catalog.rs missions); none when the game isn't found
#[tauri::command(async)]
fn campaign_maps(app: tauri::State<'_, App>, handle: tauri::AppHandle) -> Value {
    let Some(root) = app.root.as_deref() else { return json!([]) };
    let Some((game, _)) = find_game(Some(root)) else { return json!([]) };
    let mut list = catalog::missions(&game.join("maps"), &root.join("launcher").join("cache"));
    for m in list.iter_mut() {
        picture_address(m, true, own_pictures(&handle));
    }
    Value::Array(list)
}

#[tauri::command(async)]
fn maps(app: tauri::State<'_, App>, handle: tauri::AppHandle) -> Value {
    let Some(root) = app.root.as_deref() else { return json!([]) };
    let file = root.join("launcher").join("cache").join("maps-data.js");
    if !file.is_file() {
        let _ = make_catalog(root); // (the first start on a PC: the catalog made now, a second or two)
    }
    let Ok(text) = fs::read_to_string(&file) else { return json!([]) };
    let start = text.find('=').and_then(|e| text[e..].find('[').map(|b| e + b));
    let end = text.rfind(']');
    let (Some(start), Some(end)) = (start, end) else { return json!([]) };
    let Ok(mut list) = serde_json::from_str::<Vec<Value>>(&text[start..=end]) else { return json!([]) };
    list.retain(|m| m.get("players").and_then(Value::as_u64).unwrap_or(0) >= 2);
    // (TODO 253: "twice": in the player's folder and in ours, with other files)
    if let Some(maps) = player_maps() {
        for t in mapcopies::twice(root, &maps).iter().filter(|t| !mapgen::is_generated(&t.folder) && mapcopies::copies(root, &maps, &t.folder).len() == 2) {
            if mapcopies::files_hash(root, &t.ours) != mapcopies::files_hash(root, &t.mine) {
                list.iter_mut().filter(|m| str_of(m, "folder").eq_ignore_ascii_case(&t.folder) && str_of(m, "source") == "yours").for_each(|m| m["twice"] = json!(true));
            }
        }
    }
    for m in list.iter_mut() {
        let games = str_of(m, "source") == "game";
        picture_address(m, games, own_pictures(&handle));
    }
    Value::Array(list)
}

#[tauri::command(async)]
fn replays(app: tauri::State<'_, App>) -> Value {
    let Some(root) = app.root.as_deref() else { return json!([]) };
    let mut list = kept_files(root, "replays");
    for r in list.as_array_mut().into_iter().flatten() {
        let about = replay_about(Path::new(str_of(r, "file")));
        r["about"] = about;
    }
    list
}

// (0.23.11) What a replay's head says for the list: its map, players, mods and the build it was played on. Only the first
// megabyte is read (a head is a few KB); null when it can't be read (the list then shows its name alone).
fn replay_about(path: &Path) -> Value {
    use std::io::Read;
    let mut head = Vec::new();
    let Ok(f) = fs::File::open(path) else { return Value::Null };
    if f.take(1024 * 1024).read_to_end(&mut head).is_err() {
        return Value::Null;
    }
    sc64_replay::about(&head).unwrap_or(Value::Null)
}

// The saved games of every engine whose manifest names a folder for them ("saves"), newest first
#[tauri::command(async)]
fn saves(app: tauri::State<'_, App>) -> Value {
    let Some(root) = app.root.as_deref() else { return json!([]) };
    kept_files(root, "saves")
}

// The files of `field` ("replays", "saves": { dir, ext }) of every engine, in the folder or a profile's folder in it
fn kept_files(root: &Path, field: &str) -> Value {
    let base = Base::light(root);
    let mut out: Vec<(u128, Value)> = Vec::new();
    for m in listed_manifests(root) {
        let Some(r) = m.get(field) else { continue };
        let Ok(dir) = fill(str_of(r, "dir"), &base.vars()) else { continue };
        let ext = str_of(r, "ext").to_string();
        let engine = str_of(&m, "id").to_string();
        let mut add = |path: &Path, profile: &str| {
            let ok = path.extension().map(|e| e.eq_ignore_ascii_case(&ext)).unwrap_or(false);
            let Ok(meta) = fs::metadata(path) else { return };
            if !ok || !meta.is_file() {
                return;
            }
            let modified = meta.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_millis()).unwrap_or(0);
            // (a saved online game: who sat where, beside it, as the launcher wrote it at the save; task F)
            let online = fs::read_to_string(format!("{}.sc64.json", path.display())).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok())
                .filter(|v| v["seats"].is_array());
            out.push((modified, json!({
                "name": path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default(),
                "profile": profile, "engine": engine, "file": path.display().to_string(),
                "bytes": meta.len(), "modified": modified as u64, "online": online,
            })));
        };
        if let Ok(entries) = fs::read_dir(&dir) {
            for e in entries.flatten() {
                let p = e.path();
                if p.is_dir() {
                    let profile = e.file_name().to_string_lossy().into_owned();
                    for f in fs::read_dir(&p).into_iter().flatten().flatten() {
                        add(&f.path(), &profile);
                    }
                } else {
                    add(&p, "");
                }
            }
        }
    }
    out.sort_by(|a, b| b.0.cmp(&a.0));
    Value::Array(out.into_iter().take(200).map(|(_, v)| v).collect())
}

fn fail(why: impl Into<String>) -> Value {
    json!({ "ok": false, "error": why.into() })
}

// --- the engines' logs (G1: per-engine logs, the last one after a crash) ---

struct LogFile {
    engine: String,
    engine_name: String,
    stamp: String, // (the {stamp} in its name: when the launcher started the game)
    path: PathBuf,
    bytes: u64,
    modified: u128,
}

// (launcher 0.13.0: the logs' paths, for a crash report, which sends only one of them)
fn logs_of(root: &Path) -> Vec<String> {
    all_logs(&Base::light(root)).into_iter().map(|(f, _)| f.path.display().to_string()).collect()
}

// Every log file of every engine: the names its launches' "log" templates give, {stamp} as the wildcard
fn all_logs(base: &Base) -> Vec<(LogFile, Value)> {
    let mut out = Vec::new();
    for m in listed_manifests(&base.root) {
        let mut patterns: Vec<(PathBuf, String, String)> = Vec::new();
        for kind in m.get("launch").and_then(Value::as_object).map(|o| o.values().cloned().collect::<Vec<_>>()).unwrap_or_default() {
            let Some(t) = kind.get("log").and_then(Value::as_str) else { continue };
            let mut v = base.vars();
            v.set("stamp", "\u{1}");
            let Ok(filled) = fill(t, &v) else { continue };
            let p = PathBuf::from(filled);
            let (Some(dir), Some(file)) = (p.parent(), p.file_name().map(|f| f.to_string_lossy().into_owned())) else { continue };
            let Some((pre, post)) = file.split_once('\u{1}') else { continue };
            let pat = (dir.to_path_buf(), pre.to_string(), post.to_string());
            if !patterns.contains(&pat) {
                patterns.push(pat);
            }
        }
        for (dir, pre, post) in patterns {
            for e in fs::read_dir(&dir).into_iter().flatten().flatten() {
                let n = e.file_name().to_string_lossy().into_owned();
                if n.len() <= pre.len() + post.len() || !n.starts_with(&pre) || !n.ends_with(&post) {
                    continue;
                }
                let Ok(meta) = e.metadata() else { continue };
                let modified = meta.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_millis()).unwrap_or(0);
                let stamp = n[pre.len()..n.len() - post.len()].to_string();
                out.push((LogFile { engine: str_of(&m, "id").into(), engine_name: str_of(&m, "name").into(), stamp, path: e.path(),
                                    bytes: meta.len(), modified }, m.clone()));
            }
        }
    }
    out.sort_by(|a, b| b.0.modified.cmp(&a.0.modified));
    out
}

// The last `max` bytes of a file, as text from its first whole line
fn tail(path: &Path, max: u64) -> String {
    use std::io::{Read, Seek, SeekFrom};
    let Ok(mut f) = fs::File::open(path) else { return String::new() };
    let len = f.metadata().map(|m| m.len()).unwrap_or(0);
    let from = len.saturating_sub(max);
    let mut buf = Vec::new();
    if f.seek(SeekFrom::Start(from)).is_err() || f.read_to_end(&mut buf).is_err() {
        return String::new();
    }
    let text = String::from_utf8_lossy(&buf).into_owned();
    if from > 0 { text.split_once('\n').map(|(_, r)| r.to_string()).unwrap_or(text) } else { text }
}

// closed (its manifest's last line is there), crashed (one of its crash lines), running (the newest, its program
// running now), or ended (neither: closed by force, the power gone, or the program froze)
fn log_status(text: &str, m: &Value, running_now: bool) -> &'static str {
    let spec = m.get("logs").cloned().unwrap_or(Value::Null);
    let crash = spec.get("crash").and_then(Value::as_array).cloned().unwrap_or_default();
    if crash.iter().filter_map(Value::as_str).any(|c| !c.is_empty() && text.contains(c)) {
        return "crashed";
    }
    let ok = str_of(&spec, "ended_well");
    if !ok.is_empty() && text.contains(ok) {
        return "closed";
    }
    if running_now { "running" } else { "ended" }
}

#[tauri::command(async)]
fn logs(app: tauri::State<'_, App>) -> Value {
    let Some(root) = app.root.as_deref() else { return json!([]) };
    let base = Base::light(root);
    let running = running_programs();
    let mut per: HashMap<String, usize> = HashMap::new();
    let mut out = Vec::new();
    for (f, m) in all_logs(&base) {
        let n = per.entry(f.engine.clone()).or_insert(0);
        *n += 1;
        if *n > 8 || out.len() >= 24 {
            continue;
        }
        let running_now = *n == 1 && running.contains(&str_of(&m, "process").to_ascii_lowercase());
        let status = log_status(&tail(&f.path, 256 * 1024), &m, running_now);
        out.push(json!({
            "engine": f.engine, "engineName": f.engine_name, "stamp": f.stamp, "file": f.path.display().to_string(),
            "name": f.path.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default(),
            "bytes": f.bytes, "modified": f.modified as u64, "status": status,
        }));
    }
    Value::Array(out)
}

// The end of one of the engines' logs (only those: the file must be one all_logs lists)
#[tauri::command]
fn read_log(app: tauri::State<'_, App>, file: String) -> Value {
    let Some(root) = app.root.as_deref() else { return fail("The project folder was not found.") };
    let base = Base::light(root);
    let want = PathBuf::from(&file);
    let Some((f, m)) = all_logs(&base).into_iter().find(|(f, _)| f.path == want) else {
        return fail("That isn't one of the engines' logs.");
    };
    let text = tail(&f.path, 512 * 1024);
    let lines: Vec<&str> = text.lines().collect();
    let keep = 400;
    let shown = &lines[lines.len().saturating_sub(keep)..];
    json!({
        "ok": true, "file": f.path.display().to_string(), "engineName": f.engine_name,
        "status": log_status(&text, &m, false), "bytes": f.bytes, "cut": lines.len() > keep || f.bytes > 512 * 1024,
        "text": shown.join("\n"),
    })
}

fn shown_command(p: &Plan) -> String {
    let quote = |s: &str| if s.contains(' ') || s.is_empty() { format!("\"{}\"", s) } else { s.to_string() };
    std::iter::once(quote(&p.program.display().to_string())).chain(p.args.iter().chain(p.tail.iter()).map(|a| quote(a))).collect::<Vec<_>>().join(" ")
}

#[tauri::command]
fn launch_preview(app: tauri::State<'_, App>, config: Value) -> Value {
    let Some(root) = app.root.as_deref() else { return fail("The project folder was not found.") };
    let id = str_of(&config, "engine");
    let Some(m) = find_engine(root, id) else { return fail(format!("No engine manifest for \"{}\".", id)) };
    match plan(&Base::now(root), &m, kind_of(&config), &config) {
        Ok(p) => json!({
            "ok": true, "program": p.program.display().to_string(), "args": p.args, "cwd": p.cwd.display().to_string(),
            "env": p.env.iter().map(|(k, x)| format!("{}={}", k, x)).collect::<Vec<_>>(),
            "writes": p.writes.iter().map(|(f, _)| f.display().to_string()).collect::<Vec<_>>(),
            "session": p.session_file.map(|s| s.display().to_string()), "log": p.log.map(|l| l.display().to_string()),
            "notes": p.notes, "command": shown_command_of(&p.program, &p.args),
        }),
        Err(e) => fail(e),
    }
}

fn shown_command_of(program: &Path, args: &[String]) -> String {
    shown_command(&Plan { program: program.to_path_buf(), args: args.to_vec(), env: vec![], cwd: PathBuf::new(), writes: vec![], dirs: vec![],
                          session_file: None, log: None, notes: vec![], tail: vec![] })
}

#[tauri::command]
fn launch(app: tauri::State<'_, App>, online: tauri::State<'_, online::Online>, config: Value, session: String) -> Value {
    let Some(root) = app.root.clone() else {
        return fail("The project folder was not found (set SC64_PROJECT to it).");
    };
    let id = str_of(&config, "engine").to_string();
    let Some(m) = find_engine(&root, &id) else { return fail(format!("No engine manifest for \"{}\".", id)) };
    let name = str_of(&m, "name").to_string();
    // one game at a time, whichever engine. (0.18.5) This copy's own games only, by their program's full path: a game
    // of the same program name from another folder (another copy, a test or a development build) doesn't stop it
    if let Some(other) = own_game_running(&root) {
        return fail(format!("{} is already running. Close it first.", other));
    }
    // (TODO 340: a briefing still open makes room for the game)
    let is_briefing = kind_of(&config) == "briefing";
    if !is_briefing {
        briefing::close();
    }
    // (fix-launcher2, item 28: a generated map made as this game build's marker rule says, as it is for every player; mapgen.rs.
    // TODO 253: before the plan, which names the folders the start finds)
    mapgen::apply_marker_rule(&root, str_of(&config, "map"));
    let base = Base::now(&root);
    let p = match plan(&base, &m, kind_of(&config), &config) {
        Ok(p) => p,
        Err(e) => return fail(e),
    };
    let exe = engine_vars(&base, &m).ok().and_then(|v| v.s.get("exe").cloned()).unwrap_or_default();
    if !Path::new(&exe).is_file() {
        return fail(format!("RF-501|{} is not installed: {}", name, exe));
    }
    if !p.program.is_file() {
        return fail(format!("RF-501|The program to start is not there: {}", p.program.display()));
    }
    if p.session_file.is_some() && !session_ok(&session) {
        return fail("The session is not a plain game configuration.");
    }
    let mut dirs: Vec<&Path> = [p.session_file.as_ref(), p.log.as_ref()].into_iter().flatten().filter_map(|f| f.parent()).collect();
    if !p.cwd.is_dir() && inside(&root, &p.cwd) {
        dirs.push(&p.cwd); // (an engine's own working folder in the project: launcher/data/<engine>)
    }
    // ([loudmode] the folders of the manifest's files to write and its "make_dirs" too)
    let write_dirs: Vec<&Path> = p.writes.iter().filter_map(|(f, _)| f.parent()).chain(p.dirs.iter().map(PathBuf::as_path)).collect();
    for dir in dirs.into_iter().chain(write_dirs) {
        if let Err(e) = fs::create_dir_all(dir) {
            return fail(format!("Could not make {}: {}", dir.display(), e));
        }
    }
    if let Some(s) = &p.session_file {
        if let Err(e) = fs::write(s, session.as_bytes()) {
            return fail(format!("Could not write the session: {}", e));
        }
    }
    for (path, text) in &p.writes {
        if let Err(e) = fs::write(path, text) {
            return fail(format!("Could not write {}: {}", path.display(), e));
        }
    }
    let mut cmd = Command::new(&p.program);
    cmd.args(&p.args).args(&p.tail).envs(p.env.iter().map(|(k, x)| (k.as_str(), x.as_str()))).current_dir(&p.cwd);
    // ([oldsave]) where the game's Load window asks for a saved game to be opened with the version that wrote it
    let _ = fs::remove_file(oldgame::reopen_file(&root));
    cmd.env("SC64_REOPEN", oldgame::reopen_file(&root)).env("SC64_LAUNCHER_PID", std::process::id().to_string());
    cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    #[cfg(windows)]
    cmd.creation_flags(DETACHED_PROCESS);
    let mut spawn = || cmd.spawn().map_err(|e| format!("RF-502|{} did not start: {}", name, e));
    let started = if is_briefing { briefing::start(|| online.game_on(), spawn) } else { spawn().map(|c| Arc::new(Mutex::new(c))) };
    match started {
        Ok(child) => {
            // (launcher 0.18.3: watched for a few seconds, launch_watch: a game that ends at once says why)
            let pid = child.lock().unwrap().id();
            if is_briefing {
                briefing::follow(root.clone(), online.inner().clone(), child.clone());
            }
            diag::log(&root, &format!("{} started ({}), pid {}", name, kind_of(&config), pid));
            diag::keep_launch(child, p.log.clone());
            json!({
                "ok": true, "pid": pid, "engine": id, "notes": p.notes, "command": shown_command(&p),
                "session": p.session_file.map(|s| s.display().to_string()), "log": p.log.map(|l| l.display().to_string()),
            })
        }
        Err(e) => fail(e),
    }
}

// --- the map catalog made again (maps added to the player's maps folder; the game's, after a Steam update) ---

// The catalog made by the launcher itself (src/catalog.rs, tools/map_catalog.py's work: no Python needed), from the
// game's maps and the player's maps folder into launcher/cache. An async command, so the window is not held while it
// reads the maps and makes their previews.
fn make_catalog(root: &Path) -> Result<String, String> {
    make_catalog_full(root).map(|v| str_of(&v, "said").to_string())
}

// [B1] (0.18.5, a player's report: a community map dropped into the maps folder never showed) One catalog made at a
// time (the page's checks, a map fetched for a lobby and Look for new maps may come together). The player's maps folder
// put in order first (mapfix.rs: a zip unpacked, a map a folder too deep moved up, a renamed map folder named back),
// then the catalog made, then what the folder looked like kept (launcher/cache/maps-seen.txt), so maps_check knows
// when it changes. { said, notes: [what was done], problems: [{ folder, problem, fix } or { folder, missing }] }
static CATALOG_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn make_catalog_full(root: &Path) -> Result<Value, String> {
    let _one = CATALOG_LOCK.lock().unwrap_or_else(|p| p.into_inner());
    let game = find_game(Some(root)).map(|(d, _)| d).ok_or("Forged Alliance was not found, so its maps can't be read.")?;
    let player = documents_dir().map(|d| vault_dir(&d).join("maps"));
    let cache = root.join("launcher").join("cache");
    let mut tidy = mapfix::Tidy { notes: Vec::new(), problems: Vec::new() };
    // (TODO 268: our own folder is put in order; the shared one is only read, while it is used: a zip there is unpacked into ours)
    let shared = folders::shared_on(root, "maps");
    if let Some(p) = &player {
        let own = mapcopies::own_dir(p);
        tidy = mapcopies::tidy_own(root, p, &game.join("maps"), &cache);
        if shared {
            let more = mapfix::tidy_shared(p, &own, &cache.join("map-zips.json"), &cache.join("map-unpack"));
            tidy.notes.extend(more.notes);
            tidy.problems.extend(more.problems);
        }
    }
    // ([mapgen] 0.19.0: the generated maps' own folder too, when the game build mounts it; mapgen.rs)
    // (TODO 253: the maps of our own folder too; one that is in both once, the copy the starts use)
    let ours = player.as_deref().map(|p| mapcopies::in_use(root, p)).unwrap_or_default();
    let built = catalog::build_all(&game.join("maps"), player.as_deref().filter(|_| shared), mapgen::own_dir(root).as_deref(), &ours, &cache)?;
    let mut problems = tidy.problems;
    problems.extend(built.problems.iter().map(|p| {
        let missing: Vec<&str> = p["missing"].as_array().map(|a| a.iter().filter_map(Value::as_str).collect()).unwrap_or_default();
        // (TODO 268: a map made from another one that lies in the shared folder)
        let from: Vec<String> = missing.iter().filter_map(|m| catalog::maps_path(m)).map(|x| x.0).collect();
        if let Some(f) = folders::off_has(root, "maps", &from).first() {
            return json!({ "folder": p["folder"], "problem": format!("It uses the files of the map {}.", f), "fix": "It is in the shared folder, which is switched off (Map Vault, Installed)." });
        }
        json!({ "folder": p["folder"], "problem": format!("The game wouldn't find its files: {}.", missing.join(", ")),
                "fix": "Download it again, or put the files it names in its folder." })
    }));
    let _ = fs::write(cache.join("maps-problems.json"), serde_json::to_string_pretty(&problems).unwrap_or_else(|_| "[]".into()));
    if let Some(p) = &player {
        let _ = fs::write(cache.join("maps-seen.txt"), maps_seen(root, p));
    }
    Ok(json!({ "said": format!("{} maps ({} of yours), {} with previews", built.maps, built.yours, built.previews),
               "notes": tidy.notes, "problems": problems }))
}

// [B1] What the player's maps folder looks like, in one text: each entry at its top with its size and time, and each
// folder's own time (a file added into a folder changes it). Two looks that differ: something was added, removed,
// renamed or unpacked.
// (TODO 253: and our own folder's)
// (TODO 268: of the shared folder only that it is switched off, when it is)
fn maps_seen(root: &Path, maps: &Path) -> String {
    let shared = folders::shared_on(root, "maps");
    let mut lines: Vec<String> = shared.then(|| fs::read_dir(maps).ok())
        .flatten()
        .into_iter()
        .chain(fs::read_dir(mapcopies::own_dir(maps)))
        .flatten()
        .flatten()
        .map(|e| {
            let m = e.metadata().ok();
            let t = m.as_ref().and_then(|m| m.modified().ok()).and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_millis()).unwrap_or(0);
            let inner = if m.as_ref().map(|m| m.is_dir()).unwrap_or(false) {
                fs::read_dir(e.path()).map(|r| r.flatten().count()).unwrap_or(0)
            } else {
                0
            };
            format!("{}|{}|{}|{}", e.file_name().to_string_lossy(), m.map(|m| m.len()).unwrap_or(0), t, inner)
        })
        .collect();
    lines.sort();
    // (U2: "catalog 2": the catalog holds the maps' mass and hydrocarbon markers; a cache made before is made again once)
    // (fix-loudsetup: "catalog 3": and the number of path nodes of each map, "nodes")
    // (pg-launcher: "catalog 4": and each map's "kind" (Standard, Survival, ...), its "extra_armies" and its own options, "map_options")
    // (TODO 253: "catalog 5": which maps are in our own folder, "ours")
    format!("catalog 5\n{}{}\n{}", maps.display(), if shared { "" } else { " (off)" }, lines.join("\n"))
}

// [B1] (0.18.5) The page asks when it comes back to the front, opens Maps or Skirmish, and once at its start: has the
// player's maps folder changed since the catalog was made? Then the catalog is made again (the folder put in order
// first). { ok, changed, said?, notes, problems }: the problems always (the page shows them on the Maps page).
// (fix-launcher2, item 25) `settle`: an open lobby page looks every few seconds for a map that was copied in. A change is then
// acted on only when two looks in a row saw the folder the same (`MAPS_LOOK`): a map still being copied in is not moved or
// read half done. The page's own looks (focus, opening a page) have no `settle`, as before.
static MAPS_LOOK: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());

#[tauri::command]
async fn maps_check(app: tauri::State<'_, App>, settle: Option<bool>) -> Result<Value, String> {
    let Some(root) = app.root.clone() else { return Ok(fail("The project folder was not found.")) };
    let cache = root.join("launcher").join("cache");
    let seen_now = documents_dir().map(|d| maps_seen(&root, &vault_dir(&d).join("maps"))).unwrap_or_default();
    let seen_then = fs::read_to_string(cache.join("maps-seen.txt")).unwrap_or_default();
    let unchanged = seen_now == seen_then && cache.join("maps-data.js").is_file();
    if settle == Some(true) && !unchanged {
        let before = std::mem::replace(&mut *MAPS_LOOK.lock().unwrap_or_else(|p| p.into_inner()), seen_now.clone());
        if before != seen_now {
            let problems: Value = fs::read_to_string(cache.join("maps-problems.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(json!([]));
            return Ok(json!({ "ok": true, "changed": false, "waiting": true, "notes": [], "problems": problems }));
        }
    }
    if unchanged {
        let problems: Value = fs::read_to_string(cache.join("maps-problems.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(json!([]));
        return Ok(json!({ "ok": true, "changed": false, "notes": [], "problems": problems }));
    }
    Ok(match make_catalog_full(&root) {
        Ok(mut v) => {
            v["ok"] = json!(true);
            v["changed"] = json!(true);
            v
        }
        Err(e) => fail(e),
    })
}

// The factions' logos for the faction buttons (factions.rs: from the player's own game into launcher/cache, once), as
// the page's addresses over sc64cache; none when the game isn't found (the page keeps the letters)
#[tauri::command]
async fn faction_logos(app: tauri::State<'_, App>) -> Result<Value, String> {
    let Some(root) = app.root.clone() else { return Ok(json!({})) };
    let cache = root.join("launcher").join("cache");
    if let Some((game, _)) = find_game(Some(&root)) {
        let _ = factions::make(&game, &cache);
    }
    let mut out = serde_json::Map::new();
    for k in factions::FACTIONS {
        if cache.join("factions").join(format!("{}.png", k)).is_file() {
            out.insert(k.to_string(), json!(format!("http://{}.localhost/factions/{}.png", CACHE_SCHEME, k)));
        }
    }
    Ok(Value::Object(out))
}

// The Unit Manager's units (units.rs: the game's, from the player's own game, and those of the sim mods named by uid,
// found among the player's mods), each with its icon's address over sc64cache when there is one
#[tauri::command]
async fn unit_catalog(app: tauri::State<'_, App>, mods: Vec<String>) -> Result<Value, String> {
    let Some(root) = app.root.clone() else { return Ok(fail("The project folder was not found.")) };
    let Some((game, _)) = find_game(Some(&root)) else { return Ok(fail("The game's folder was not found.")) };
    let cache = root.join("launcher").join("cache");
    let mut units = match units::game_units(&game, &cache) {
        Ok(u) => u,
        Err(e) => return Ok(fail(&format!("The game's units could not be read: {}", e))),
    };
    let game_ids: HashSet<String> = units.iter().filter_map(|u| u["id"].as_str().map(str::to_string)).collect();
    let wanted: HashSet<&str> = mods.iter().map(String::as_str).take(64).collect();
    for m in player_mods(&mods_base(&root)) {
        let folder = PathBuf::from(str_of(&m, "folder"));
        if !wanted.contains(str_of(&m, "uid")) || m["ui_only"].as_bool().unwrap_or(false) || !folder.is_dir() {
            continue;
        }
        units.extend(units::mod_units(&folder, str_of(&m, "name"), &game_ids, &cache));
    }
    for u in units.iter_mut() {
        let id = u["id"].as_str().unwrap_or("").to_string();
        if cache.join("units").join(format!("{}.png", id)).is_file() {
            u["icon"] = json!(format!("http://{}.localhost/units/{}.png", CACHE_SCHEME, id));
        }
    }
    Ok(json!({ "ok": true, "units": units }))
}

// [unitdb] 0.23.13: the Unit database page's numbers (unitdb.rs), each unit with its icon's address over sc64cache when there is one
#[tauri::command]
async fn unit_table(app: tauri::State<'_, App>, engine: String) -> Result<Value, String> {
    let Some(root) = app.root.clone() else { return Ok(fail("The project folder was not found.")) };
    Ok(tauri::async_runtime::spawn_blocking(move || {
        let Some((folder, _)) = find_game(Some(&root)) else { return fail("The game's folder was not found.") };
        let Some(m) = find_engine(&root, &engine) else { return fail("The game is not installed.") };
        // (the menu's start: its program, its init file and the files written before it, as launch does)
        let p = match plan(&Base::now(&root), &m, "menu", &json!({ "engine": engine })) {
            Ok(p) => p,
            Err(e) => return fail(e),
        };
        if !p.program.is_file() {
            return fail(format!("RF-501|The program to start is not there: {}", p.program.display()));
        }
        for (path, text) in &p.writes {
            if let Some(d) = path.parent() {
                let _ = fs::create_dir_all(d);
            }
            if fs::read_to_string(path).map_or(true, |t| t != *text) && fs::write(path, text).is_err() {
                return fail(format!("Could not write {}", path.display()));
            }
        }
        let Some(init) = p.args.iter().position(|a| a == "--init").and_then(|i| p.args.get(i + 1)).cloned() else { return fail("The game's start is not known.") };
        let cwd = if p.cwd.is_dir() { p.cwd.clone() } else { root.clone() };
        let cache = root.join("launcher").join("cache");
        let g = unitdb::Game { program: p.program.clone(), init, cwd, env: p.env.clone(), folder: folder.clone() };
        let mut t = match unitdb::table(&g, &cache) {
            Ok(t) => t,
            Err(e) => {
                diag::log(&root, &format!("unit table: {}", e));
                return fail(e);
            }
        };
        let dir = cache.join("units");
        let ids: std::collections::BTreeSet<String> =
            ["reforged", "vanilla"].iter().flat_map(|m| t[*m].as_array().into_iter().flatten()).filter_map(|u| u["id"].as_str().map(unitdb::icon_of)).collect();
        units::icons(&folder, &dir, ids.iter().map(|s| s.as_str()));
        for mode in ["reforged", "vanilla"] {
            for u in t[mode].as_array_mut().into_iter().flatten() {
                let icon = u["id"].as_str().map(unitdb::icon_of).filter(|i| i.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_') && dir.join(format!("{}.png", i)).is_file());
                u["icon"] = icon.map(|i| json!(format!("http://{}.localhost/units/{}.png", CACHE_SCHEME, i))).unwrap_or(Value::Null);
            }
        }
        t["ok"] = json!(true);
        t
    })
    .await
    .unwrap_or_else(|e| fail(e.to_string())))
}

#[tauri::command]
async fn refresh_maps(app: tauri::State<'_, App>) -> Result<Value, String> {
    let Some(root) = app.root.clone() else { return Ok(fail("The project folder was not found.")) };
    Ok(match make_catalog_full(&root) {
        Ok(mut v) => {
            v["ok"] = json!(true); // ([B1] 0.18.5: with what was done to the maps folder and its problems)
            v
        }
        Err(e) => fail(e),
    })
}

// --- engine downloads (G1: install, update and remove engine packages, each checked by its SHA-256) ---
// A manifest's "source": { "kind": "zip", "url", "sha256", "bytes", "folder", "extract_to" }. The folder is
// engines/<name>/<version>/ (goals/constraints.md: third-party downloads go there, the archive kept untouched beside
// what is unpacked from it). Windows' own curl.exe downloads and its own tar.exe (bsdtar: it refuses absolute paths
// and "..") unpacks; nothing is unpacked before the archive's SHA-256 matches the manifest's.

fn sha256_hex(path: &Path) -> Option<String> {
    use sha2::{Digest, Sha256};
    use std::io::Read;
    let mut f = fs::File::open(path).ok()?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = f.read(&mut buf).ok()?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Some(h.finalize().iter().map(|b| format!("{:02x}", b)).collect())
}

struct Source {
    url: String,
    sha256: String,
    bytes: Option<u64>,
    folder: PathBuf,   // engines/<name>/<version>
    archive: PathBuf,  // <folder>/download/<the url's file name>
    unpacked: PathBuf, // <folder>/<extract_to>
}

fn source_of(base: &Base, m: &Value) -> Result<Source, String> {
    let name = str_of(m, "name");
    let s = m.get("source").ok_or_else(|| format!("{} has no download in its manifest.", name))?;
    if str_of(s, "kind") != "zip" {
        return Err(format!("{}'s download is of a kind the launcher can't install: {}", name, str_of(s, "kind")));
    }
    let v = base.vars();
    let folder = PathBuf::from(fill(str_of(s, "folder"), &v)?);
    if !inside(&base.root.join("engines"), &folder) {
        return Err(format!("{}'s download must go in the project's engines folder, not {}", name, folder.display()));
    }
    let url = str_of(s, "url").to_string();
    // (the archive's own name, when the address has none: GitHub's source archives end in the tag, ".../tags/3841")
    let file = match str_of(s, "file") {
        "" => url.rsplit('/').next().unwrap_or("").to_string(),
        f => f.to_string(),
    };
    if !(url.starts_with("https://") || url.starts_with("file:///")) || file.is_empty() || file.contains(['\\', ':', '?', '*']) || file == ".." {
        return Err(format!("{}'s download address isn't one the launcher takes: {}", name, url));
    }
    let sha256 = str_of(s, "sha256").to_ascii_lowercase();
    if sha256.len() != 64 || !sha256.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(format!("{}'s manifest has no SHA-256 for its download.", name));
    }
    let into = str_of(s, "extract_to");
    let into = if into.is_empty() || into.contains(['/', '\\']) || into.contains("..") { "app" } else { into };
    Ok(Source { url, sha256, bytes: s.get("bytes").and_then(Value::as_u64), archive: folder.join("download").join(&file),
                unpacked: folder.join(into), folder })
}

fn install_engine(base: &Base, m: &Value) -> Result<String, String> {
    let name = format!("{} {}", str_of(m, "name"), str_of(m, "version")).trim().to_string();
    let src = source_of(base, m)?;
    // (the program's path from the plain placeholders: installing needs none of the content a launch needs)
    let exe = fill(str_of(m, "exe"), &base.vars()).ok().filter(|e| !e.is_empty()).map(PathBuf::from);
    if exe.as_ref().map(|e| e.is_file()).unwrap_or(false) {
        return Ok(format!("{} is installed already.", name));
    }
    let downloaded = fetch_and_unpack(&name, &src, "RF-900")?;
    match exe {
        Some(e) if e.is_file() => Ok(format!("{} installed{}.", name, if downloaded { "" } else { " from the archive kept from before" })),
        Some(e) => Err(format!("{} was unpacked, but its program isn't where its manifest says: {}", name, e.display())),
        None => Err(format!("{}'s manifest names no program.", name)),
    }
}

// Content with a source (FAF's game code; until 0.18.3 also Microsoft's shader compiler, which game builds bring
// themselves since ui-56): installed when its `path` is there. Its `place` steps copy a file of what was unpacked to
// where a program looks for it, inside the project folder only.
// ([mapgen] 0.19.0) a download's own error code: its manifest's "error_code", RF-406 the map generator's; else RF-405,
// the shader compiler's
fn content_code(c: &Value) -> &'static str {
    match str_of(c, "error_code") {
        "RF-406" => "RF-406",
        _ => "RF-405",
    }
}

fn install_content(base: &Base, c: &Value) -> Result<String, String> {
    let name = str_of(c, "name").to_string();
    let src = source_of(base, c)?;
    let target = PathBuf::from(fill(str_of(c, "path"), &base.vars())?);
    if target.exists() {
        return Ok(format!("{} is there already.", name));
    }
    let downloaded = fetch_and_unpack(&name, &src, content_code(c))?;
    for step in c.get("place").and_then(Value::as_array).cloned().unwrap_or_default() {
        let from = PathBuf::from(fill(str_of(&step, "from"), &base.vars())?);
        let to = PathBuf::from(fill(str_of(&step, "to"), &base.vars())?);
        if !inside(&src.unpacked, &from) || !inside(&base.root, &to) {
            return Err(format!("{}'s manifest places a file from or to a folder it may not: {} to {}", name, from.display(), to.display()));
        }
        if let Some(dir) = to.parent() {
            let _ = fs::create_dir_all(dir);
        }
        fs::copy(&from, &to).map_err(|e| format!("{}|Could not put {} in place: {}", sc64_online::api::write_code(&e), to.display(), e))?;
    }
    if target.exists() {
        Ok(format!("{} installed{}.", name, if downloaded { "" } else { " from the archive kept from before" }))
    } else {
        Err(format!("{}|{} was unpacked, but isn't where its manifest says: {}", content_code(c), name, target.display()))
    }
}

// The archive (the one kept from before when its SHA-256 is still the manifest's, else downloaded), unpacked into
// its folder: true when it was downloaded.
// (launcher 0.18.3) Errors are coded (`code` for a download that failed: RF-405 the shader compiler); curl.exe gets
// Windows' revocation check made best-effort (a network that can't reach the certificate authority's servers failed
// every download: the archive's SHA-256 is pinned anyway), retries and a connect timeout, and its own words and exit
// code are kept; when it fails, the launcher's own HTTP client tries once more (public certificates, the system's
// proxy). The archive can also be one the player downloaded themselves (diag::place_manual).
fn fetch_and_unpack(name: &str, src: &Source, code: &str) -> Result<bool, String> {
    use sc64_online::api::write_code;
    let dir = src.archive.parent().unwrap_or(&src.folder).to_path_buf();
    fs::create_dir_all(&dir).map_err(|e| format!("{}|Could not make {}: {}", write_code(&e), dir.display(), e))?;
    // the archive: the one kept from before when its SHA-256 is still the manifest's, else downloaded
    let mut downloaded = false;
    if sha256_hex(&src.archive).as_deref() != Some(src.sha256.as_str()) {
        if let Some(b) = src.bytes {
            diag::check_space(&dir, b * 3)?;
        }
        let partial = src.archive.with_extension("partial");
        let _ = fs::remove_file(&partial);
        if let Err(curl) = diag::curl_fetch(&src.url, &partial) {
            let _ = fs::remove_file(&partial);
            // the second try, the launcher's own (https only: a file:/// address is the tests')
            let own = if src.url.starts_with("https://") { diag::own_fetch(&src.url, &partial) } else { Err("not tried".into()) };
            if let Err(own) = own {
                let _ = fs::remove_file(&partial);
                let own_code = sc64_online::api::code_of(&own).unwrap_or("");
                let c = if own_code == "RF-303" || own_code == "RF-304" { own_code } else { code };
                return Err(format!("{}|{} could not be downloaded from {}. {}. The launcher's own download: {}", c, name,
                                   src.url.split('/').take(3).collect::<Vec<_>>().join("/"), curl, own.replace('|', " ")));
            }
        }
        let got = fs::metadata(&partial).map(|x| x.len()).unwrap_or(0);
        let hash = sha256_hex(&partial).unwrap_or_default();
        if hash != src.sha256 || src.bytes.map(|b| b != got).unwrap_or(false) {
            let _ = fs::remove_file(&partial);
            return Err(format!("RF-302|{}'s download doesn't match its manifest (SHA-256 {}, {} bytes): it was deleted, nothing was unpacked.", name, hash, got));
        }
        sc64_online::place::replace_file(&partial, &src.archive).map_err(|e| format!("{}|Could not keep the download: {}", write_code(&e), e))?;
        // (the digest written beside it, as every download in engines/ has: SHA256.txt)
        let line = format!("{}  {}  (matched its manifest's SHA-256 when the launcher downloaded it, {})\n", src.sha256,
                           src.archive.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default(), stamp());
        let list = src.archive.with_file_name("SHA256.txt");
        let old = fs::read_to_string(&list).unwrap_or_default();
        let _ = fs::write(&list, old + &line);
        downloaded = true;
    }
    // unpacked into a folder of its own first, then put in place
    let partial = src.unpacked.with_extension("partial");
    let _ = fs::remove_dir_all(&partial);
    fs::create_dir_all(&partial).map_err(|e| format!("{}|Could not make {}: {}", write_code(&e), partial.display(), e))?;
    if let Err(e) = diag::untar(&src.archive, &partial) {
        let _ = fs::remove_dir_all(&partial);
        return Err(e.replacen('|', &format!("|{}'s archive could not be unpacked: ", name), 1));
    }
    if src.unpacked.exists() {
        // (fix-install: files a virus scanner has open are waited for, here and below)
        sc64_online::place::remove_dir(&src.unpacked, sc64_online::place::SHORT).map_err(|e| format!("RF-403|Could not replace {}: {}", src.unpacked.display(), e))?;
    }
    sc64_online::place::rename(&partial, &src.unpacked).map_err(|e| format!("RF-403|Could not put {} in place: {}", src.unpacked.display(), e))?;
    Ok(downloaded)
}

// The Multiplayer page's facts: this PC's address on its network (for a friend's Join) and the port a hosted game
// uses when its Auto Port is off (FAF's gamecreate.lua defaultPort)
const GAME_PORT: u16 = 16010;

#[tauri::command]
async fn lan_info() -> Value {
    json!({ "address": lan_address_of(), "port": GAME_PORT, "network": network_kind() })
}

// Windows' profile of the network this PC is on, the one with the internet: "Public", "Private" or
// "DomainAuthenticated" (None off Windows, or when it doesn't say). On a Public network Windows' firewall question
// for the game must be answered for public networks, or the network set to Private first.
fn network_kind() -> Option<String> {
    let mut c = Command::new("powershell");
    c.args(["-NoProfile", "-NonInteractive", "-Command",
            "(Get-NetConnectionProfile | Sort-Object { $_.IPv4Connectivity -ne 'Internet' } | Select-Object -First 1).NetworkCategory"]);
    let out = hidden(&mut c).output().ok()?;
    let kind = String::from_utf8_lossy(&out.stdout).trim().to_string();
    matches!(kind.as_str(), "Public" | "Private" | "DomainAuthenticated").then_some(kind)
}

// The games hosted on this network, as the game's LAN screen lists them (lan.rs): asked for 1.2 s
#[tauri::command]
async fn lan_games() -> Value {
    match lan::browse(std::time::Duration::from_millis(1200)) {
        Ok(list) => json!({ "ok": true, "games": list }),
        Err(e) => fail(format!("The network couldn't be asked: {}", e)),
    }
}

// Maps passed between players on this network (mapshare.rs): the player's own maps folder shared while they say so,
// and a map a listed game needs fetched from its host's launcher
static MAP_SHARE: std::sync::Mutex<Option<mapshare::Server>> = std::sync::Mutex::new(None);

fn player_maps() -> Option<PathBuf> {
    documents_dir().map(|d| vault_dir(&d).join("maps"))
}

#[tauri::command]
fn map_share(app: tauri::State<'_, App>, on: bool) -> Value {
    let mut kept = MAP_SHARE.lock().unwrap_or_else(|p| p.into_inner());
    if !on {
        *kept = None;  // (dropped: the server stops)
        return json!({ "ok": true, "on": false });
    }
    if kept.is_some() {
        return json!({ "ok": true, "on": true, "port": mapshare::SHARE_PORT });
    }
    let Some(maps) = player_maps() else { return fail("Your Documents folder wasn't found.") };
    let Some(root) = app.root.clone() else { return fail("The project folder was not found.") };
    match mapshare::serve(std::sync::Arc::new(move |f| mapcopies::picked(&root, &maps, f)), std::net::SocketAddr::from((std::net::Ipv4Addr::UNSPECIFIED, mapshare::SHARE_PORT))) {
        Ok(server) => {
            *kept = Some(server);
            json!({ "ok": true, "on": true, "port": mapshare::SHARE_PORT })
        }
        Err(e) => fail(format!("Your maps couldn't be shared: {}", e)),
    }
}

// The map `folder` from the launcher of the game hosted at `address` (its game's ip:port), into Reforged's maps folder,
// then the catalog made again so the map shows
#[tauri::command]
async fn map_fetch(app: tauri::State<'_, App>, address: String, folder: String) -> Result<Value, String> {
    let ip = address.rsplit_once(':').map(|(h, _)| h).unwrap_or(&address);
    let Ok(ip) = ip.parse::<std::net::Ipv4Addr>() else { return Ok(fail(format!("Not an address on this network: {}", address))) };
    let Some(maps) = player_maps() else { return Ok(fail("Your Documents folder wasn't found.")) };
    let Some(root) = app.root.clone() else { return Ok(fail("The project folder was not found.")) };
    // (TODO 253: beside our folder, then put in it; the player's own of that name is not touched)
    let _one = mapcopies::fetching();
    let part = maps.with_file_name("maps-lan-partial");
    let got = mapshare::fetch(std::net::SocketAddr::from((ip, mapshare::SHARE_PORT)), &folder, &part)
        .and_then(|n| mapcopies::put(&root, &maps, &part.join(&folder), "").map(|_| n));
    let _ = fs::remove_dir_all(&part);
    match got {
        Ok((files, bytes)) => {
            let said = app.root.as_deref().map(make_catalog).transpose().unwrap_or_else(|e| Some(e));
            Ok(json!({ "ok": true, "files": files, "bytes": bytes, "catalog": said }))
        }
        Err(e) => Ok(fail(format!("The map couldn't be fetched: {}. The host shares its maps from its Multiplayer page.", e))),
    }
}

// Hosting over the internet (upnp.rs): the router, found when the player asks and kept for this run
static GATEWAY: std::sync::Mutex<Option<upnp::Gateway>> = std::sync::Mutex::new(None);

fn gateway(fresh: bool) -> Result<upnp::Gateway, String> {
    let mut kept = GATEWAY.lock().unwrap_or_else(|p| p.into_inner());
    if fresh || kept.is_none() {
        *kept = Some(upnp::discover(std::time::Duration::from_secs(3))?);
    }
    Ok(kept.clone().expect("just found"))
}

// An internet address a friend can't reach from outside: the router is itself behind another (a private address),
// or behind the provider's shared one (carrier-grade NAT, 100.64.0.0/10)
fn behind_another(ip: &str) -> bool {
    ip.parse::<std::net::Ipv4Addr>().map(|a| a.is_private() || (a.octets()[0] == 100 && (a.octets()[1] & 0xc0) == 64)).unwrap_or(false)
}

// What the router says: { upnp, router, external, reachable, open, local, port } or { upnp: false, error, local, port }
#[tauri::command]
async fn internet_info() -> Value {
    match gateway(true) {
        Ok(g) => {
            let external = upnp::external_ip(&g);
            let reachable = external.as_ref().map(|ip| !behind_another(ip)).unwrap_or(false);
            json!({
                "upnp": true, "router": g.name, "external": external.as_ref().ok(), "externalError": external.as_ref().err(),
                "reachable": reachable, "open": upnp::mapped_here(&g, GAME_PORT, "UDP"), "local": g.local_ip, "port": GAME_PORT,
            })
        }
        Err(e) => json!({ "upnp": false, "error": e, "local": lan_address_of(), "port": GAME_PORT }),
    }
}

// Forward the game's port (UDP) to this PC, or stop: only when the player clicks, as it changes the router's settings
#[tauri::command]
async fn internet_port(open: bool) -> Value {
    let g = match gateway(false) {
        Ok(g) => g,
        Err(e) => return fail(e),
    };
    let done = if open { upnp::add_mapping(&g, GAME_PORT, "UDP") } else { upnp::delete_mapping(&g, GAME_PORT, "UDP") };
    match done {
        Ok(()) => json!({ "ok": true, "open": open, "local": g.local_ip, "port": GAME_PORT }),
        Err(e) => fail(format!("{} port {}: {}", if open { "Couldn't open" } else { "Couldn't close" }, GAME_PORT, e)),
    }
}

// The content manifests a player may need to get: kind "game-code" (FAF's scripts), with which engines need them
#[tauri::command(async)]
fn content(app: tauri::State<'_, App>) -> Value {
    let Some(root) = app.root.as_deref() else { return json!([]) };
    let base = Base { game_dir: find_game(Some(root)).map(|(d, _)| d), ..Base::light(root) };
    let engines: Vec<Value> = engine_manifests(root).into_iter().filter_map(|(_, m)| m.ok()).collect();
    let mut out = Vec::new();
    for c in load_dir(&root.join("launcher").join("content")).into_iter().filter_map(|(_, r)| r.ok()) {
        if !["game-code", "tool"].contains(&str_of(&c, "kind")) {
            continue;
        }
        // ([mapgen] 0.19.0: a manifest for another system's download, as the map generator's Linux build, isn't this PC's)
        if c.get("os").and_then(Value::as_str).map_or(false, |o| o != std::env::consts::OS) {
            continue;
        }
        let id = str_of(&c, "id").to_string();
        let there = fill(str_of(&c, "path"), &base.vars()).map(|p| Path::new(&p).exists()).unwrap_or(false);
        let needed_by: Vec<String> = engines
            .iter()
            .filter(|m| m.pointer("/needs/content").and_then(Value::as_array).map(|l| l.iter().any(|x| x.as_str() == Some(id.as_str()))).unwrap_or(false))
            .map(|m| format!("{} {}", str_of(m, "name"), str_of(m, "version")).trim().to_string())
            .collect();
        out.push(json!({
            "id": id, "name": str_of(&c, "name"), "installed": there, "installable": source_of(&base, &c).is_ok(),
            "downloadBytes": c.pointer("/source/bytes").cloned().unwrap_or(Value::Null), "neededBy": needed_by,
            "license": str_of(&c, "license_note"), "code": content_code(&c),
        }));
    }
    Value::Array(out)
}

#[tauri::command]
async fn content_install(app: tauri::State<'_, App>, id: String) -> Result<Value, String> {
    let Some(root) = app.root.clone() else { return Ok(fail("The project folder was not found.")) };
    let found = load_dir(&root.join("launcher").join("content")).into_iter().filter_map(|(_, r)| r.ok()).find(|c| str_of(c, "id") == id);
    let Some(c) = found else { return Ok(fail(format!("No content manifest for \"{}\".", id))) };
    Ok(match install_content(&Base::light(&root), &c) {
        Ok(said) => json!({ "ok": true, "said": said }),
        Err(e) => fail(e),
    })
}

// The unpacked engine deleted; its archive kept, so installing it again needs no download
fn remove_engine(base: &Base, m: &Value) -> Result<String, String> {
    let name = format!("{} {}", str_of(m, "name"), str_of(m, "version")).trim().to_string();
    let src = source_of(base, m)?;
    if !inside(&base.root.join("engines"), &src.unpacked) || src.unpacked == src.folder {
        return Err(format!("{}'s folder isn't one the launcher removes.", name));
    }
    // (0.18.5) running: a program started from this engine's own folder, by its full path; not any program of its name
    if src.unpacked.exists() && program_inside(&processes(), &src.unpacked).is_some() {
        return Err(format!("{} is running. Close it first.", name));
    }
    if !src.unpacked.exists() {
        return Ok(format!("{} isn't installed.", name));
    }
    fs::remove_dir_all(&src.unpacked).map_err(|e| format!("Could not remove {}: {}", src.unpacked.display(), e))?;
    Ok(format!("{} removed. Its download is kept, so installing it again needs no download.", name))
}

#[tauri::command]
async fn engine_install(app: tauri::State<'_, App>, id: String) -> Result<Value, String> {
    let Some(root) = app.root.clone() else { return Ok(fail("The project folder was not found.")) };
    let Some(m) = find_engine(&root, &id) else { return Ok(fail(format!("No engine manifest for \"{}\".", id))) };
    let base = Base { game_dir: find_game(Some(&root)).map(|(d, _)| d), ..Base::light(&root) };
    Ok(match install_engine(&base, &m) {
        Ok(said) => json!({ "ok": true, "said": said }),
        Err(e) => fail(e),
    })
}

#[tauri::command]
async fn engine_remove(app: tauri::State<'_, App>, id: String) -> Result<Value, String> {
    let Some(root) = app.root.clone() else { return Ok(fail("The project folder was not found.")) };
    let Some(m) = find_engine(&root, &id) else { return Ok(fail(format!("No engine manifest for \"{}\".", id))) };
    Ok(match remove_engine(&Base::light(&root), &m) {
        Ok(said) => json!({ "ok": true, "said": said }),
        Err(e) => fail(e),
    })
}

// --- mods (G1: listed, turned on and off) ---

// A mod_info.lua's top-level `name = value` pairs: strings, numbers and booleans. Tables (requires, conflicts, ...)
// are skipped, comments too; nothing is run.
fn mod_info_fields(text: &str) -> HashMap<String, Value> {
    let c: Vec<char> = text.chars().collect();
    let n = c.len();
    let (mut i, mut depth) = (0usize, 0i32);
    let mut out = HashMap::new();
    let (mut last, mut want): (Option<String>, Option<String>) = (None, None);
    let long_close = |i: usize| -> Option<(usize, usize)> {
        // "[[" or "[=*[": (the index after it, the count of =)
        if c.get(i) != Some(&'[') {
            return None;
        }
        let mut j = i + 1;
        while c.get(j) == Some(&'=') {
            j += 1;
        }
        (c.get(j) == Some(&'[')).then(|| (j + 1, j - i - 1))
    };
    let find_close = |from: usize, eq: usize| -> (String, usize) {
        let close: String = std::iter::once(']').chain(std::iter::repeat('=').take(eq)).chain(std::iter::once(']')).collect();
        let rest: String = c[from.min(n)..].iter().collect();
        match rest.find(&close) {
            Some(p) => (rest[..p].to_string(), from + rest[..p].chars().count() + close.chars().count()),
            None => (rest, n),
        }
    };
    while i < n {
        let ch = c[i];
        if ch == '-' && c.get(i + 1) == Some(&'-') {
            if let Some((after, eq)) = long_close(i + 2) {
                i = find_close(after, eq).1;
            } else {
                while i < n && c[i] != '\n' {
                    i += 1;
                }
            }
            continue;
        }
        let value: Option<Value>;
        if ch == '"' || ch == '\'' {
            let mut s = String::new();
            i += 1;
            while i < n && c[i] != ch {
                if c[i] == '\\' && i + 1 < n {
                    i += 1;
                    s.push(match c[i] { 'n' => '\n', 't' => '\t', o => o });
                } else {
                    s.push(c[i]);
                }
                i += 1;
            }
            i += 1;
            value = Some(json!(s));
        } else if let Some((after, eq)) = long_close(i) {
            let (s, next) = find_close(after, eq);
            i = next;
            value = Some(json!(s.trim_start_matches('\n')));
        } else if ch == '{' {
            depth += 1;
            want = None;
            i += 1;
            continue;
        } else if ch == '}' {
            depth -= 1;
            i += 1;
            continue;
        } else if ch == '=' && c.get(i + 1) != Some(&'=') {
            want = if depth == 0 { last.take() } else { None };
            i += 1;
            continue;
        } else if ch.is_ascii_alphabetic() || ch == '_' {
            let start = i;
            while i < n && (c[i].is_ascii_alphanumeric() || c[i] == '_') {
                i += 1;
            }
            let word: String = c[start..i].iter().collect();
            match word.as_str() {
                "true" => value = Some(json!(true)),
                "false" => value = Some(json!(false)),
                "nil" => value = Some(Value::Null),
                _ => {
                    last = Some(word);
                    continue;
                }
            }
        } else if ch.is_ascii_digit() || (ch == '-' && c.get(i + 1).map(|d| d.is_ascii_digit()).unwrap_or(false)) {
            let start = i;
            i += 1;
            while i < n && (c[i].is_ascii_digit() || c[i] == '.') {
                i += 1;
            }
            let t: String = c[start..i].iter().collect();
            value = Some(t.parse::<i64>().map(|x| json!(x)).unwrap_or_else(|_| t.parse::<f64>().map(|x| json!(x)).unwrap_or(Value::Null)));
        } else {
            i += 1;
            continue;
        }
        if let (Some(k), Some(v)) = (want.take(), value) {
            if depth == 0 {
                out.insert(k, v);
            }
        }
        last = None;
    }
    out
}

// (TODO 363) Mods in the game's own mods folder (releases/play/mods) that a player turns on or off; the others there are used by themselves
const SHIPPED_MODS: [&str; 4] = ["Reforged-Icons", "Reforged-Portraits", "Reforged-Interface", "Reforged-Battlefield"];

// The player's mods: each folder with a mod_info.lua in the "mods" content (launcher/content, kind "mods"), with
// whether the player turned it on (launcher/settings.json "mods": its uid)
fn player_mods(base: &Base) -> Vec<Value> {
    player_mods_scan(base).0
}

// (vault5, 0.22.3) The same list, and the folders of the player's mods folder that are NOT in it, each { folder, why }: a
// mod_info.lua that can't be read, one with no uid, a uid another mod has already. The mods picker in a lobby counts them
// ("2 mods hidden: not usable here").
fn player_mods_scan(base: &Base) -> (Vec<Value>, Vec<Value>) {
    let mut skipped: Vec<Value> = Vec::new();
    let on: HashSet<String> = read_settings(&base.root)
        .get("mods")
        .and_then(Value::as_array)
        .map(|l| l.iter().filter_map(Value::as_str).map(str::to_string).collect())
        .unwrap_or_default();
    // (TODO 245) which copy of a mod that is here twice the player chose
    let chosen = read_settings(&base.root).get("modCopies").cloned().unwrap_or(Value::Null);
    let mut out: Vec<Value> = Vec::new();
    let mut seen: HashMap<String, usize> = HashMap::new(); // (uid: its place in the list)
    // (TODO 363) after the player's own: the mods that come with the game and are turned on like any other (SHIPPED_MODS)
    let shipped = json!({ "kind": "shipped", "name": "Reforged", "location": "/mods" });
    for c in load_dir(&base.root.join("launcher").join("content")).into_iter().filter_map(|(_, r)| r.ok()).chain(std::iter::once(shipped)) {
        // each mod: (its folder's name, where it is, its mod_info.lua's text)
        let mut found: Vec<(String, String, String)> = Vec::new();
        match str_of(&c, "kind") {
            "mods" => {
                let Ok(dir) = fill(str_of(&c, "path"), &base.vars()) else { continue };
                // (TODO 245) our own folder beside it first, then the player's
                let in_order = |d: &Path| -> Vec<PathBuf> {
                    let mut l: Vec<PathBuf> = fs::read_dir(d).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
                    l.sort();
                    l
                };
                // (TODO 268: the player's only while the shared folder is used)
                let shared = folders::shared_on(&base.root, "mods");
                let places: Vec<PathBuf> = std::iter::once(modcopies::own_dir(Path::new(&dir))).chain(shared.then(|| PathBuf::from(&dir))).collect();
                for p in places.iter().flat_map(|d| in_order(d)) {
                    let folder = p.file_name().map(|x| x.to_string_lossy().into_owned()).unwrap_or_default();
                    match fs::read_to_string(p.join("mod_info.lua")) {
                        Ok(text) => found.push((folder, p.display().to_string(), text)),
                        Err(_) if p.join("mod_info.lua").is_file() => skipped.push(json!({ "folder": folder, "why": "its mod_info.lua can't be read" })),
                        // (a mod put in one folder too many: the usual way a dropped mod "isn't found")
                        Err(_) => {
                            let inner = fs::read_dir(&p).into_iter().flatten().flatten().map(|e| e.path()).filter(|q| q.is_dir() && q.join("mod_info.lua").is_file()).count();
                            if inner == 1 {
                                skipped.push(json!({ "folder": folder, "why": "its mod_info.lua is one folder deeper: move that folder up into the mods folder" }));
                            }
                        }
                    }
                }
                // (a .zip left in the mods folder is not a mod yet)
                let mut zips: Vec<String> = places.iter().filter_map(|d| fs::read_dir(d).ok()).flatten().flatten().map(|e| e.path())
                    .filter(|p| p.is_file() && p.extension().map(|x| x.eq_ignore_ascii_case("zip")).unwrap_or(false))
                    .filter_map(|p| p.file_name().map(|x| x.to_string_lossy().into_owned())).collect();
                zips.sort();
                for z in zips {
                    skipped.push(json!({ "folder": z, "why": "a .zip file: unpack it into its own folder, or Install it in the Mod Vault" }));
                }
            }
            "shipped" => {
                for folder in SHIPPED_MODS {
                    let p = base.root.join("releases").join("play").join("mods").join(folder);
                    if let Ok(text) = fs::read_to_string(p.join("mod_info.lua")) {
                        found.push((folder.to_string(), p.display().to_string(), text));
                    }
                }
            }
            // (mods inside a game archive, read in place: Windows' tar.exe lists it and prints a file of it; nothing
            // is written)
            "mods-archive" => {
                let Ok(archive) = fill(str_of(&c, "archive"), &base.vars()) else { continue };
                if !Path::new(&archive).is_file() {
                    continue;
                }
                let inside = str_of(&c, "inside").trim_matches('/').to_string();
                let mut list = Command::new(diag::tar_exe());
                list.arg("-tf").arg(diag::tar_path(Path::new(&archive)));
                let o = hidden(&mut list).output();
                // (fix-install: no tar.exe, as under Wine: the launcher's own reader)
                let own = !diag::tar_ran(&o);
                let names = match o {
                    Ok(o) if !own => String::from_utf8_lossy(&o.stdout).into_owned(),
                    _ => mapfix::package_names(Path::new(&archive)).unwrap_or_default().join("\n"),
                };
                let mut entries: Vec<String> = names
                    .lines()
                    .map(|l| l.trim().replace('\\', "/"))
                    .filter(|l| {
                        let parts: Vec<&str> = l.split('/').collect();
                        parts.len() == 3 && parts[0].eq_ignore_ascii_case(&inside) && parts[2].eq_ignore_ascii_case("mod_info.lua")
                            && !parts[1].is_empty() && parts[1] != ".."
                    })
                    .collect();
                entries.sort();
                for e in entries {
                    if own {
                        if let Some(b) = mapfix::package_file(Path::new(&archive), &e) {
                            let folder = e.split('/').nth(1).unwrap_or("").to_string();
                            found.push((folder, format!("{} ({})", archive, e), String::from_utf8_lossy(&b).into_owned()));
                        }
                        continue;
                    }
                    let mut read = Command::new(diag::tar_exe());
                    read.arg("-xOf").arg(diag::tar_path(Path::new(&archive))).arg(&e);
                    if let Ok(r) = hidden(&mut read).output() {
                        let folder = e.split('/').nth(1).unwrap_or("").to_string();
                        found.push((folder, format!("{} ({})", archive, e), String::from_utf8_lossy(&r.stdout).into_owned()));
                    }
                }
            }
            _ => continue,
        }
        for (folder, place, text) in found {
            let f = mod_info_fields(&text);
            let s = |k: &str| f.get(k).and_then(Value::as_str).unwrap_or("").to_string();
            let b = |k: &str, d: bool| f.get(k).and_then(Value::as_bool).unwrap_or(d);
            let uid = s("uid");
            // (TODO 245) "ours": it is in our own folder. A second copy of a mod of ours, the player's, is told with it ("copies")
            let in_folder = str_of(&c, "kind") == "mods";
            let ours = in_folder && Path::new(&place).parent().and_then(Path::file_name).map_or(false, |n| n == modcopies::OWN);
            let before = seen.get(&uid).copied();
            let second = before.map_or(false, |i| !ours && out[i]["ours"] == json!(true) && out[i]["copies"].as_array().map_or(false, |l| l.len() == 1));
            if uid.is_empty() || (before.is_some() && !second) {
                if in_folder {
                    skipped.push(json!({ "folder": folder, "why": if uid.is_empty() { "its mod_info.lua names no uid" } else { "another mod has the same uid" } }));
                }
                continue;
            }
            let location = format!("{}/{}", str_of(&c, "location").trim_end_matches('/'), folder);
            let ui_only = b("ui_only", false);
            let selectable = b("selectable", true);
            let version = f.get("version").cloned().unwrap_or(json!(1));
            // (the mods it needs, and those it can't be on with: their uids, from its requires and conflicts lists)
            let uids_of = |key: &str| -> Vec<String> {
                let re = regex::Regex::new(&format!(r"(?m)^\s*{}\s*=\s*\{{([^}}]*)\}}", key)).unwrap();
                re.captures(&text)
                    .map(|c| regex::Regex::new(r#""([^"]+)"|'([^']+)'"#).unwrap().captures_iter(&c[1]).filter_map(|m| m.get(1).or(m.get(2)).map(|x| x.as_str().to_string())).collect())
                    .unwrap_or_default()
            };
            // (what a lobby puts in GameMods for it: the fields the game's mods.lua reads)
            let info = json!({
                "uid": uid, "name": s("name"), "version": version, "author": s("author"), "location": location,
                "icon": s("icon"), "ui_only": ui_only, "selectable": b("selectable", true), "exclusive": b("exclusive", false),
                "enabled": true,
            });
            let mut entry = json!({
                "uid": uid, "name": if s("name").is_empty() { folder.clone() } else { s("name") }, "version": version,
                "author": s("author"), "note": s("description"), "kind": if ui_only { "UI" } else { "Sim" },
                "ui_only": ui_only, "selectable": selectable, "enabled": selectable && on.contains(&uid),
                "folder": place, "source": str_of(&c, "name"), "info": info, "requires": uids_of("requires"), "conflicts": uids_of("conflicts"),
                "removable": in_folder, "ours": ours, "shipped": str_of(&c, "kind") == "shipped", "reforged_only": b("reforged_only", false),
            });
            // (launcher 0.18.4: a vault mod as this copy unpacked it: its content hash, for the lobbies' check)
            if in_folder {
                let key = if ours { vaultmods::own_key(&folder) } else { folder.clone() };
                let vault = vaultmods::recorded_content(&base.root, &key, &uid, &vaultmods::version_text(f.get("version")));
                if let Some(h) = &vault {
                    entry["content"] = json!(h);
                }
                entry["copies"] = json!([{ "ours": ours, "vault": vault.is_some(), "version": vaultmods::version_text(Some(&entry["version"])), "name": entry["name"], "path": entry["folder"], "content": vault }]);
            }
            match before {
                Some(i) => {
                    let mut both = out[i]["copies"].as_array().cloned().unwrap_or_default();
                    both.extend(entry["copies"].as_array().cloned().unwrap_or_default());
                    // (not chosen: the newer one, so that a lobby's or a replay's older version never takes the place of the player's)
                    let newer = vaultupdates::version_cmp(str_of(&both[1], "version"), str_of(&both[0], "version")) == std::cmp::Ordering::Greater;
                    if match str_of(&chosen[&uid], "which") { "mine" => true, "reforged" => false, _ => newer } {
                        out[i] = entry;
                    }
                    // (which files a battle was played with: in its replay, for the copy to watch it with)
                    if let Some(h) = modcopies::content(&base.root, Path::new(str_of(&out[i], "folder")), false) {
                        out[i]["info"]["content"] = json!(h);
                    }
                    out[i]["copies"] = json!(both);
                    out[i]["chosen_at"] = chosen[&uid]["at"].clone();
                }
                None => {
                    seen.insert(uid, out.len());
                    out.push(entry);
                }
            }
        }
    }
    (out, skipped)
}

// (launcher 0.18.0) The player's own mods folder, where mods are installed and removed: the "mods" content's path
// (launcher/content/player-mods.json: Documents\My Games\Gas Powered Games\Supreme Commander Forged Alliance\mods, the
// folder player_mods lists and play/init_play.lua mounts), else that folder from the Documents folder. Before 0.18.0 the
// installs went to the Documents one straight; the same folder for every player, and now the one the list shows (the
// app tests' copies name a scratch one there, so a test never writes in the player's own Documents).
pub(crate) fn player_mods_folder(root: &Path) -> Result<PathBuf, String> {
    player_mods_folder_of(&Base::light(root))
}

pub(crate) fn player_mods_folder_of(base: &Base) -> Result<PathBuf, String> {
    for c in load_dir(&base.root.join("launcher").join("content")).into_iter().filter_map(|(_, r)| r.ok()) {
        if str_of(&c, "kind") == "mods" {
            if let Ok(p) = fill(str_of(&c, "path"), &base.vars()) {
                if !p.trim().is_empty() {
                    return Ok(PathBuf::from(p));
                }
            }
        }
    }
    Ok(vault_dir(base.documents.as_deref().ok_or("Your Documents folder wasn't found.")?).join("mods"))
}

// (with the game's folder: the game's own mods are inside its gamedata/mods.scd)
fn mods_base(root: &Path) -> Base {
    Base { game_dir: find_game(Some(root)).map(|(d, _)| d), ..Base::light(root) }
}

#[tauri::command(async)]
fn mods(app: tauri::State<'_, App>) -> Value {
    match app.root.as_deref() {
        // (TODO 156, 0.23.16: with those that do not work with this game marked, brokenmods.rs)
        Some(root) => {
            let base = mods_base(root);
            let mut list = player_mods(&base);
            brokenmods::mark(&base, &mut list);
            Value::Array(list)
        }
        None => json!([]),
    }
}

// (TODO 156, 0.23.16) Where the player's mods folder is, shown on the Installed mods page
#[tauri::command]
fn mods_folder(app: tauri::State<'_, App>) -> Value {
    match app.root.as_deref().map(player_mods_folder) {
        Some(Ok(p)) => json!(p.display().to_string()),
        _ => json!(""),
    }
}

// (vault5) The mods folders' folders left out of the mods list, and why (see player_mods_scan)
#[tauri::command(async)]
fn mods_hidden(app: tauri::State<'_, App>) -> Value {
    match app.root.as_deref() {
        Some(root) => Value::Array(player_mods_scan(&mods_base(root)).1),
        None => json!([]),
    }
}

// A sim mod of the player's turned on or off (UI mods are the game's own Mods menu's: its preferences' active_mods)
// (TODO 156, 0.23.16) One that does not work with this game is not turned on, unless the player says so for that mod (anyway)
#[tauri::command(async)]
fn set_mod(app: tauri::State<'_, App>, uid: String, on: bool, anyway: Option<bool>) -> Value {
    let Some(root) = app.root.as_deref() else { return fail("The project folder was not found.") };
    let base = mods_base(root);
    let mut list = player_mods(&base);
    if on && !anyway.unwrap_or(false) {
        brokenmods::mark(&base, &mut list);
    }
    let found = list.into_iter().find(|m| str_of(m, "uid") == uid);
    let Some(m) = found else { return fail("That mod isn't in a mods folder that is used, nor the game's own.") };
    // (0.13.0: a UI mod too, passed to the game at the launch: Plan.tail)
    if on && !m["selectable"].as_bool().unwrap_or(true) {
        return fail("That mod isn't one to turn on: the game uses it itself.");
    }
    if on && !anyway.unwrap_or(false) && !m["broken"].is_null() {
        return json!({ "ok": false, "broken": true, "error": format!("{} does not work with this game. {}", str_of(&m, "name"), str_of(&m["broken"], "why")) });
    }
    let mut s = read_settings(root);
    let mut list: Vec<String> = s.get("mods").and_then(Value::as_array).map(|l| l.iter().filter_map(Value::as_str).map(str::to_string).collect()).unwrap_or_default();
    list.retain(|u| u != &uid);
    if on {
        list.push(uid);
    }
    s.insert("mods".into(), json!(list));
    match fs::write(settings_file(root), serde_json::to_string_pretty(&Value::Object(s)).unwrap_or_default()) {
        Ok(()) => json!({ "ok": true }),
        Err(e) => fail(format!("Could not save the setting: {}", e)),
    }
}

// (0.18.3) The launcher's language (Settings, Language: English or Russian; ui/i18n.js): launcher/settings.json "lang",
// "en" or "ru", none until the player picks one; and Windows' own display language, which a launcher without a choice
// follows (ru-* gives Russian). SC64_UI_LANG stands in for Windows' language in the app tests.
#[cfg(windows)]
#[link(name = "kernel32")]
extern "system" {
    fn GetUserDefaultUILanguage() -> u16;
    fn LCIDToLocaleName(lcid: u32, name: *mut u16, len: i32, flags: u32) -> i32;
}

pub(crate) fn windows_ui_language() -> String {
    if let Some(v) = std::env::var_os("SC64_UI_LANG") {
        return v.to_string_lossy().into_owned();
    }
    #[cfg(windows)]
    unsafe {
        let id = GetUserDefaultUILanguage();
        let mut buf = [0u16; 85];
        let n = LCIDToLocaleName(id as u32, buf.as_mut_ptr(), buf.len() as i32, 0);
        if n > 1 {
            return String::from_utf16_lossy(&buf[..(n - 1) as usize]);
        }
        // (no name for it: the primary language alone; Russian's is 0x19)
        if id & 0x3ff == 0x19 {
            return "ru".into();
        }
    }
    String::new()
}

#[tauri::command]
fn ui_lang(app: tauri::State<'_, App>) -> Value {
    let saved = app.root.as_deref().map(read_settings).and_then(|s| s.get("lang").and_then(Value::as_str).map(str::to_string));
    json!({ "lang": saved.unwrap_or_default(), "system": windows_ui_language() })
}

#[tauri::command]
fn set_lang(app: tauri::State<'_, App>, lang: String) -> Value {
    let Some(root) = app.root.as_deref() else { return fail("The project folder was not found.") };
    if lang != "en" && lang != "ru" {
        return fail("The launcher has no such language.");
    }
    let mut s = read_settings(root);
    s.insert("lang".into(), json!(lang));
    match fs::write(settings_file(root), serde_json::to_string_pretty(&Value::Object(s)).unwrap_or_default()) {
        Ok(()) => json!({ "ok": true }),
        Err(e) => fail(format!("Could not save the setting: {}", e)),
    }
}

// (0.13.0) The players muted in the launcher (its Settings), kept for the game: their chat and taunts hidden in battle
// too (Plan.tail's /reforgedmuted). Names only, at most 500.
#[tauri::command]
fn set_muted(app: tauri::State<'_, App>, names: Vec<String>) -> Value {
    let Some(root) = app.root.as_deref() else { return fail("The project folder was not found.") };
    let list: Vec<String> = names.into_iter().map(|n| n.trim().chars().take(40).collect::<String>()).filter(|n| !n.is_empty()).take(500).collect();
    let mut s = read_settings(root);
    s.insert("muted".into(), json!(list));
    match fs::write(settings_file(root), serde_json::to_string_pretty(&Value::Object(s)).unwrap_or_default()) {
        Ok(()) => json!({ "ok": true }),
        Err(e) => fail(format!("Could not save the setting: {}", e)),
    }
}

// The folder Open maps folder / Open mods folder shows. (0.18.5) The mods one is the folder the launcher puts mods in
// and lists them from (player_mods_folder: launcher/content's "mods" entry), as the maps one is the folder the map list
// reads; before, it was always Documents', which a copy whose mods folder is elsewhere doesn't use.
// (TODO 268) Reforged's own folders; "shared-maps" and "shared-mods" are those beside them, which other game clients use too.
fn folder_to_open(root: Option<&Path>, which: &str) -> Result<PathBuf, String> {
    let maps = || player_maps().ok_or("Your Documents folder wasn't found.");
    let mods = || match root {
        Some(r) => player_mods_folder(r),
        None => Ok(vault_dir(&documents_dir().ok_or("Your Documents folder wasn't found.")?).join("mods")),
    };
    match which {
        "maps" => Ok(mapcopies::own_dir(&maps()?)),
        "mods" => Ok(modcopies::own_dir(&mods()?)),
        "shared-maps" => Ok(maps()?),
        "shared-mods" => mods(),
        _ => Err("That isn't a folder the launcher opens.".into()),
    }
}

// The player's own maps or mods folder opened in Explorer (the Maps and Mods pages, 2026-11-30), made first when it
// isn't there yet. Only these four folders: the page names which, never a path.
#[tauri::command]
fn open_folder(app: tauri::State<'_, App>, which: String) -> Value {
    let dir = match folder_to_open(app.root.as_deref(), &which) {
        Ok(d) => d,
        Err(e) => return fail(e),
    };
    if let Err(e) = fs::create_dir_all(&dir) {
        return fail(format!("The folder {} could not be made: {}", dir.display(), e));
    }
    match Command::new("explorer.exe").arg(&dir).spawn() {
        Ok(_) => json!({ "ok": true, "path": dir.display().to_string() }),
        Err(e) => fail(format!("Explorer could not be started: {}", e)),
    }
}

// One of the project's own pages opened in the player's web browser (launcher 0.15.0; requested: these pages
// as buttons in the launcher): Ko-fi, Patreon, Discord, YouTube. Only the addresses in launcher/online.json's
// "links" (shipped with the launcher), only https, nothing a page, a chat line or a server could put there: the page
// names which, never an address.
#[tauri::command]
fn open_link(app: tauri::State<'_, App>, which: String) -> Value {
    let Some(root) = app.root.as_deref() else { return fail("The project folder was not found.") };
    let file: Value = fs::read_to_string(root.join("launcher").join("online.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(Value::Null);
    let url = file.get("links").and_then(|l| l.get(which.as_str())).and_then(Value::as_str).unwrap_or("").trim().to_string();
    let plain = url.starts_with("https://") && url.len() < 300 && url.chars().all(|c| c.is_ascii_graphic() && !"\"'`<>^|".contains(c));
    if !plain {
        return fail("That link isn't set up in this launcher.");
    }
    match Command::new("explorer.exe").arg(&url).spawn() {
        Ok(_) => json!({ "ok": true }),
        Err(e) => fail(format!("Your web browser could not be opened: {}", e)),
    }
}

// --- the map previews: http://sc64cache.localhost/<path> from launcher/cache ---

// (fix-launcher2, item 17) A cache file's address, each byte but a letter, digit, - . _ ~ and the / between parts written as %XX:
// a map's folder is the picture's name, and a folder may be called "Map #1" or "100%" (a # started a page fragment: the
// picture was never asked for). The page's own addresses for letters outside ASCII were encoded by the browser; these are
// the same bytes (UTF-8), so nothing that worked changes.
fn cache_url(path: &str) -> String {
    let mut out = format!("http://{}.localhost/", CACHE_SCHEME);
    for b in path.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~' | b'/') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{:02X}", b));
        }
    }
    out
}

fn percent_decode(s: &str) -> String {
    let hex = |c: u8| (c as char).to_digit(16).map(|d| d as u8);
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let (Some(hi), Some(lo)) = (hex(b[i + 1]), hex(b[i + 2])) {
                out.push(hi * 16 + lo);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn serve_cache(root: Option<&Path>, path: &str) -> tauri::http::Response<Cow<'static, [u8]>> {
    let missing = || {
        tauri::http::Response::builder().status(404).body(Cow::Borrowed(&b""[..])).expect("a plain response")
    };
    let Some(root) = root else { return missing() };
    let rel = percent_decode(path.trim_start_matches('/'));
    // (a part that is ".." is a way up; "Map..2" is a name, and its picture is served)
    if rel.is_empty() || rel.split('/').any(|c| c == "..") || rel.contains('\\') || rel.contains(':') {
        return missing();
    }
    let kind = match rel.rsplit('.').next().map(str::to_ascii_lowercase).as_deref() {
        Some("png") => "image/png",
        Some("jpg") | Some("jpeg") => "image/jpeg",
        Some("js") => "text/javascript",
        Some("json") => "application/json",
        _ => return missing(),
    };
    match fs::read(root.join(&rel)) {
        Ok(data) => tauri::http::Response::builder()
            .header("Content-Type", kind)
            .header("Cache-Control", "max-age=600")
            // (0.16.3: the faction buttons use the logos as CSS masks, which are fetched with CORS: the page's origin
            // is not this scheme's)
            .header("Access-Control-Allow-Origin", "*")
            .body(Cow::Owned(data))
            .expect("a plain response"),
        Err(_) => missing(),
    }
}

fn main() {
    // (launcher 0.20.4, PR-79) The async runtime's threads default to one per core: on a 2 to 4 core PC a few calls held by a
    // route that never answers took them all, and the window's own drag, minimise and resize calls (which run on them too)
    // waited. Network calls made at start now run on the blocking pool (online::off); this leaves room for the rest.
    if std::env::var_os("TOKIO_WORKER_THREADS").is_none() {
        std::env::set_var("TOKIO_WORKER_THREADS", "32");
    }
    let root = find_project();
    // (TODO 291: this copy's launcher is open already: that one comes to the front, this start ends)
    #[cfg(windows)]
    if root.as_deref().map_or(false, one::already_open) {
        return;
    }
    let cache = root.as_ref().map(|r| r.join("launcher").join("cache"));
    if let Some(r) = &root {
        online::recover_install(r); // (fix-install: an install of the game that was cut short)
        // (TODO 268: on a thread of its own: a Documents folder on a drive that doesn't answer never holds the window)
        let r = r.clone();
        let _ = std::thread::Builder::new().name("sc64-own-folders".into()).spawn(move || {
            // [tidy316], first (TODO 329): after a Documents drive that is slow to answer it could meet an update just begun
            let (n, bytes) = online::tidy_downloads(&r, std::time::SystemTime::now());
            if n > 0 {
                diag::log(&r, &format!("{} downloaded updates that are installed or old removed ({:.0} MB)", n, bytes as f64 / 1048576.0));
            }
            folders::make_own(&r);
            unitpacks::begin(&r);
        });
    }
    #[cfg(windows)]
    let marked = root.clone();
    tauri::Builder::default()
        .plugin(tauri_plugin_notification::init())
        .manage(App { root })
        .manage(online::Online::default())
        .setup(move |app| {
            #[cfg(windows)]
            if let (Some(r), Some(Ok(w))) = (&marked, tauri::Manager::get_webview_window(app, "main").map(|w| w.hwnd())) {
                one::mark(r, w.0 as isize);
            }
            online::window_is(app.handle().clone());  // (0.23.13: a lobby that starts by itself asks the page for its setup)
            Ok(())
        })
        .register_uri_scheme_protocol(CACHE_SCHEME, move |_ctx, request| serve_cache(cache.as_deref(), request.uri().path()))
        .invoke_handler(tauri::generate_handler![install, set_game_dir, game_browse, engines, maps, replays, launch, launch_preview, logs, read_log,
                                                 mods, set_mod, set_muted, ui_lang, set_lang, open_folder, open_link, refresh_maps, maps_check, faction_logos, unit_catalog,
                                                 mapgen::mapgen_info, mapgen::mapgen_lists, mapgen::mapgen_make, mapgen::mapgen_used, mapmaker::mapmaker_open, mapmaker::mapmaker_save, mapmaker::mapmaker_info, engine_install, engine_remove, content, content_install,
                                                 lan_info, lan_games, internet_info, internet_port, saves, map_share, map_fetch,
                                                 online::online_info, online::server_route, online::server_route_set, online::online_signup, online::online_signin, online::online_signout,
                                                 online::online_lobbies, online::online_lobby_view, online::online_replays, online::online_replay_get,
                                                 online::online_host, online::online_join, online::online_leave, online::online_rejoinable, online::online_rejoin,
                                                 online::online_change, online::online_chat, online::online_launch, online::online_kick, online::online_vote, online::online_session, online::online_draw,
                                                 online::online_resume, loudmode::loud_status, loudmode::loud_set_dir, loudmode::loud_browse, loudmode::loud_fingerprint, loudmode::loud_rule, loudmode::loud_maps,
                                                 online::update_check, online::update_install,
                                                 extras::online_me, extras::online_players, extras::online_player, extras::online_games,
                                                 extras::online_replay_search, extras::online_settings, extras::online_settings_set, extras::windows_country, extras::online_replay_about, extras::online_report, extras::online_admin, extras::online_notice,
                                                 extras::online_status, extras::online_live, extras::online_live_watch, extras::online_live_state,
                                                 extras::online_live_stop, extras::net_test, extras::vault_maps, extras::vault_map_get,
                                                 extras::vault_map_preview, extras::vault_map_share, extras::mod_install, extras::mod_remove,
                                                 extras::replay_setup, oldgame::replay_game, oldgame::reopen_watch, discord::discord_state, discord::discord_set, discord::discord_activity,
                                                 extras2::online_password, extras2::online_name, extras2::online_password_reset, extras2::crash_preview, extras2::crash_send,
                                                 extras2::online_friends, extras2::online_friend, online::online_want, online::online_queue,
                                                 online::online_queue_poll, discord::discord_take_join, chat::chat_call,
                                                 hotkeys::hotkeys_read, hotkeys::game_running, hotkeys::hotkeys_save, unit_table, keyimport::keyimport_preview, keyimport::keyimport_apply, keyimport::game_profile,
                                                 settingsbackup::settings_backup, settingsbackup::settings_restore_preview, settingsbackup::settings_restore_apply,
                                                 mods_hidden, mods_folder, vaultupdates::vault_updates, vaultupdates::vault_update_apply, vaultupdates::vault_map_remove, vaultupdates::vault_map_record,
                                                 vaultmods::vault_mods, vaultmods::vault_mod_get, vaultmods::vault_mod_state, vaultmods::vault_mod_cancel,
                                                 vaultmods::vault_mod_remove, modcopies::mod_contents, modcopies::mod_copy, modcopies::mods_own_folder, folders::shared_folders, folders::shared_about, folders::shared_removable, folders::shared_use, folders::shared_copy, folders::shared_has, mapcopies::map_contents, mapcopies::map_copy, mapcopies::maps_own_folder,
                                                 survival::survival_get, survival::survival_launched, survival::survival_state, survival::survival_forget,
                                                 survival::survival_send, survival::survival_replay_get,
                                                 unitpacks::unit_packs, unitpacks::unit_packs_get, unitpacks::unit_packs_pause, unitpacks::unit_packs_remove, unitpacks::unit_packs_use, unitpacks::unit_packs_hide,
                                                 campaign_maps, campaign::campaign_get, campaign::campaign_launched, campaign::campaign_state, campaign::campaign_forget,
                                                 campaign::campaign_send, campaign::campaign_remove, campaign::campaign_replay_get,
                                                 diag::launch_watch, diag::pc_facts, diag::diag_note, diag::report_collect, diag::report_send,
                                                 diag::report_save, diag::content_file, diag::content_file_path, diag::routes_info,
                                                 communityvault::cv_info, communityvault::cv_status, communityvault::cv_mods, communityvault::cv_lookup,
                                                 communityvault::cv_mine, communityvault::cv_report, communityvault::cv_counter, communityvault::cv_withdraw,
                                                 communityvault::cv_admin, communityvault::cv_mod_get, communityvault::cv_mod_share])
        .build(tauri::generate_context!())
        .expect("the launcher's window could not be opened")
        .run(|_, event| {
            if matches!(event, tauri::RunEvent::Exit) {
                briefing::close(); // (TODO 340: what this launcher opened goes with it)
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOOD: &str = "-- Written by the SupCom 64 launcher.\nGameConfig = {\n  GameOptions = { ScenarioFile = '/maps/SCMP_009/SCMP_009_scenario.lua', Victory = 'demoralization', M28DodgeMicro = 1 },\n  PlayerOptions = { [1] = { PlayerName = 'Commander (os) .. io', Human = true } },\n}\n";

    // (0.24.0) the launcher's own picture is taken for one of the game's maps alone; no other map changes, nor anything else of it
    #[test]
    fn picture_of_a_map() {
        let own: HashSet<String> = ["scmp_009", "x1ca_001"].iter().map(|s| s.to_string()).collect();
        let pic = |folder: &str, preview: Value, games: bool| {
            let mut m = json!({ "folder": folder, "preview": preview, "area": [1, 2, 3, 4], "spots": [{ "x": 5 }] });
            picture_address(&mut m, games, &own);
            assert_eq!((&m["area"], &m["spots"]), (&json!([1, 2, 3, 4]), &json!([{ "x": 5 }])));
            m["preview"].clone()
        };
        assert_eq!(pic("SCMP_009", json!("maps/SCMP_009.png"), true), json!("media/maps/scmp_009.jpg"));
        assert_eq!(pic("X1CA_001", Value::Null, true), json!("media/maps/x1ca_001.jpg"));
        assert_eq!(pic("SCMP_010", json!("maps/SCMP_010.png"), true), json!(cache_url("maps/SCMP_010.png")));
        assert_eq!(pic("SCMP_009", json!("maps/SCMP_009.png"), false), json!(cache_url("maps/SCMP_009.png"))); // (a player's map of that name)
        assert_eq!(pic("SCMP_010", Value::Null, true), Value::Null);
    }

    // [launch3] (0.20.3, PR-59/PR-72) is_first_game reads gamedata\lua.scd's names; game_from_choice takes the game's
    // folder, its bin folder, the exe, quotes around it, a bundle's folder; refuses the first game and says so.
    #[test]
    fn game_choice_and_first_game() {
        let root = std::env::temp_dir().join(format!("sc64-choice-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let make = |name: &str, scd: Option<&[u8]>| -> PathBuf {
            let d = root.join(name);
            fs::create_dir_all(d.join("bin")).unwrap();
            fs::write(d.join("bin").join("SupremeCommander.exe"), b"x").unwrap();
            fs::create_dir_all(d.join("gamedata")).unwrap();
            fs::write(d.join("gamedata").join("units.scd"), b"").unwrap();
            if let Some(b) = scd {
                fs::write(d.join("gamedata").join("lua.scd"), b).unwrap();
            }
            d
        };
        // (a zip's central directory: the names are stored as they are)
        let fa = make("Forged Alliance", Some(b"PK..lua/keymap/Keymapper.lua..PK"));
        let first = make("Supreme Commander", Some(b"PK..lua/ui/game/orders.lua..PK"));
        let bare = make("Bare", None);
        assert!(!is_first_game(&fa) && is_first_game(&first) && !is_first_game(&bare), "without a lua.scd it is not refused");
        assert!(is_game(&fa) && !is_game(&first) && is_game(&bare));
        let want = fa.clone();
        assert_eq!(game_from_choice(&fa.display().to_string()).unwrap(), want, "the game's folder");
        assert_eq!(game_from_choice(&format!("  \"{}\"  ", fa.display())).unwrap(), want, "quotes and spaces");
        assert_eq!(game_from_choice(&fa.join("bin").display().to_string()).unwrap(), want, "its bin folder");
        assert_eq!(game_from_choice(&fa.join("bin").join("SupremeCommander.exe").display().to_string()).unwrap(), want, "the exe");
        assert_eq!(game_from_choice(&format!("\"{}\"", fa.join("bin").join("SupremeCommander.exe").display())).unwrap(), want, "the quoted exe");
        // a bundle: the first game and Forged Alliance side by side; the first is passed over
        assert_eq!(game_from_choice(&root.display().to_string()).unwrap(), want, "a folder holding both");
        let e = game_from_choice(&first.display().to_string()).unwrap_err();
        assert!(e.starts_with("RF-104|[first]") && e.contains("first Supreme Commander"), "{}", e);
        let e = game_from_choice(&first.join("bin").join("SupremeCommander.exe").display().to_string()).unwrap_err();
        assert!(e.contains("first Supreme Commander"), "{}", e);
        let e = game_from_choice(&root.join("nothing").display().to_string()).unwrap_err();
        assert!(e.starts_with("RF-101|[nofolder]") && e.contains("isn't there"), "{}", e);
        fs::create_dir_all(root.join("empty")).unwrap();
        let e = game_from_choice(&root.join("empty").display().to_string()).unwrap_err();
        assert!(e.starts_with("RF-101|[nogame]") && e.contains("No Forged Alliance there") && e.contains("ForgedAlliance.exe"), "{}", e);
        let _ = fs::remove_dir_all(&root);
    }

    // [fixlaunch] (0.23.3) A retail disc copy has bin\ForgedAlliance.exe, not SupremeCommander.exe; a localised one has its own
    // loc_XX.scd; a program without its data (or the first game alone) is refused with the reason (RF-104), in the folder
    // chosen or one level down.
    #[test]
    fn disc_copy_choice() {
        let root = std::env::temp_dir().join(format!("sc64-disc-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let make = |name: &str, exe: Option<&str>, files: &[(&str, &[u8])]| -> PathBuf {
            let d = root.join(name);
            fs::create_dir_all(d.join("bin")).unwrap();
            fs::create_dir_all(d.join("gamedata")).unwrap();
            if let Some(e) = exe {
                fs::write(d.join("bin").join(e), b"x").unwrap();
            }
            for (f, b) in files {
                fs::write(d.join("gamedata").join(f), b).unwrap();
            }
            d
        };
        let fa_lua: &[u8] = b"PK..lua/keymap/Keymapper.lua..PK";
        let disc = make("Supreme Commander\\Forged Alliance", Some("ForgedAlliance.exe"), &[("lua.scd", fa_lua), ("units.scd", b""), ("loc_RU.scd", b"")]);
        assert!(is_game(&disc));
        assert_eq!(game_exe(&disc), Some("ForgedAlliance.exe"));
        assert_eq!(game_languages(&disc), vec!["RU".to_string()]);
        assert_eq!(store_of(&disc, "the disc version", game_exe(&disc)), "a disc copy");
        for choice in [disc.clone(), disc.join("bin"), disc.join("bin").join("ForgedAlliance.exe"), root.join("Supreme Commander")] {
            assert_eq!(game_from_choice(&choice.display().to_string()).unwrap(), disc, "{}", choice.display());
        }
        // no program at all, the data says it is Forged Alliance (a copy the player moved or trimmed): usable
        let noexe = make("No program", None, &[("lua.scd", fa_lua), ("units.scd", b"")]);
        assert!(is_game(&noexe) && game_exe(&noexe).is_none());
        assert_eq!(game_from_choice(&noexe.display().to_string()).unwrap(), noexe);
        // the program alone: refused, and said so
        let bare = make("Program only", Some("ForgedAlliance.exe"), &[]);
        assert!(!is_game(&bare));
        let e = game_from_choice(&bare.display().to_string()).unwrap_err();
        assert!(e.starts_with("RF-104|[nodata]") && e.contains("ForgedAlliance.exe") && e.contains("gamedata"), "{}", e);
        let e = game_from_choice(&bare.join("bin").join("ForgedAlliance.exe").display().to_string()).unwrap_err();
        assert!(e.starts_with("RF-104|[nodata]"), "{}", e);
        // the first game (it has SupremeCommander.exe too), and one level down
        let first = make("Gold\\Supreme Commander", Some("SupremeCommander.exe"), &[("lua.scd", b"PK..lua/ui/game/orders.lua..PK"), ("units.scd", b"")]);
        assert!(!is_game(&first));
        assert!(game_from_choice(&root.join("Gold").display().to_string()).unwrap_err().starts_with("RF-104|[first]"));
        assert_eq!(why_not_game(&first, "x").unwrap().split(' ').next(), Some("RF-104|[first]"));
        assert!(why_not_game(&disc, "x").is_none() && why_not_game(&root.join("missing"), "x").is_none());
        let _ = fs::remove_dir_all(&root);
    }

    // [fixlaunch] (0.23.3) The disc version's registry key (any value that is a path or a program), an Inno Setup entry in the
    // installed-programs list (App Path, DisplayIcon, UninstallString), and the folder of a program's path
    #[test]
    fn disc_registry() {
        let thq = "\r\nHKEY_LOCAL_MACHINE\\SOFTWARE\\WOW6432Node\\THQ\\Gas Powered Games\\Supreme Commander - Forged Alliance\r\n    InstallationDirectory    REG_SZ    E:\\Games\\FA\r\n    Exe    REG_SZ    \"E:\\Games\\FA\\bin\\ForgedAlliance.exe\"\r\n    Language    REG_SZ    Russian\r\n    Version    REG_SZ    1.0\r\n";
        let got: Vec<String> = disc_paths_from(thq).iter().map(|p| p.display().to_string()).collect();
        assert_eq!(got, vec![r"E:\Games\FA".to_string()], "the folder and its program's folder above bin\\, once; words that are no path left out");
        assert!(disc_paths_from("").is_empty());
        let uninstall = "HKEY_LOCAL_MACHINE\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\Supreme Commander Forged Alliance_is1\r\n    DisplayName    REG_SZ    Supreme Commander: Forged Alliance\r\n    Inno Setup: App Path    REG_SZ    C:\\Program Files (x86)\\Supreme Commander\\Forged Alliance\r\n    DisplayIcon    REG_SZ    C:\\Program Files (x86)\\Supreme Commander\\Forged Alliance\\bin\\ForgedAlliance.exe,0\r\n    UninstallString    REG_SZ    \"C:\\Program Files (x86)\\Supreme Commander\\Forged Alliance\\unins000.exe\" /SILENT\r\n";
        let want = r"C:\Program Files (x86)\Supreme Commander\Forged Alliance".to_string();
        let got: Vec<String> = install_paths_from("", uninstall).iter().map(|(p, _)| p.display().to_string()).collect();
        assert_eq!(got, vec![want.clone(), want.clone(), want.clone()], "{:?}", got);
        assert_eq!(folder_of_program(r"C:\x\unins000.exe /SILENT"), Some(PathBuf::from(r"C:\x")));
        assert_eq!(folder_of_program(r#""C:\x\bin\a.exe""#), Some(PathBuf::from(r"C:\x")));
        assert_eq!(folder_of_program("no program"), None);
    }

    #[test]
    fn project_roots() {
        let root = std::env::temp_dir().join(format!("sc64-roots-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let release = root.join("launcher").join("src-tauri").join("target").join("release");
        for d in [&root, &release] {
            fs::create_dir_all(d.join("play")).unwrap();
            fs::create_dir_all(d.join("launcher")).unwrap();
            fs::write(d.join("play").join("init_play.lua"), "").unwrap();
        }
        assert_eq!(project_above(&release), Some(root.clone()), "a build's copy is passed over for its checkout");
        let aside = root.join("launcher").join("src-tauri").join("target-next").join("release");
        fs::create_dir_all(aside.join("play")).unwrap();
        fs::create_dir_all(aside.join("launcher")).unwrap();
        fs::write(aside.join("play").join("init_play.lua"), "").unwrap();
        assert_eq!(project_above(&aside), Some(root.clone()), "a build aside (target-next) too");
        assert_eq!(project_above(&root), Some(root.clone()), "an install is its own root");
        let other = root.join("launcher").join("engines");
        fs::create_dir_all(&other).unwrap();
        assert_eq!(project_above(&other), Some(root.clone()), "from a folder inside it");
        fs::remove_dir_all(&root).unwrap();
        assert_eq!(project_above(&release.join("x")), None, "no project anywhere above");
    }

    // (0.18.5) a program counts as running only from its own file: this test's program is found by its path, and the
    // same name in another folder is not running
    #[test]
    fn own_program_by_path() {
        let me = std::env::current_exe().unwrap();
        let name = me.file_name().unwrap().to_string_lossy().to_ascii_lowercase();
        let procs = processes();
        assert!(procs.iter().any(|(n, pid)| *n == name && *pid == std::process::id()), "{} {} not in the list", name, std::process::id());
        assert!(program_running(&procs, &name, &me));
        assert!(program_running(&procs, &name.to_ascii_uppercase(), Path::new(&me.to_string_lossy().replace('\\', "/"))), "case and slashes");
        let elsewhere = std::env::temp_dir().join("sc64-another-copy").join("build-ui").join(me.file_name().unwrap());
        assert!(!program_running(&procs, &name, &elsewhere), "the same name in another folder");
        assert!(!program_running(&procs, "sc64-no-such-program.exe", &me));
        // (0.23.18: Windows' own list, not tasklist.exe: the whole of it, quickly)
        assert!(procs.len() > 20 && procs.iter().any(|(n, _)| n == "explorer.exe" || n == "svchost.exe"), "{} processes", procs.len());
        #[cfg(windows)]
        assert_eq!(std::mem::size_of::<ProcessEntry>(), 568, "PROCESSENTRY32W on 64-bit Windows");
        let t = std::time::Instant::now();
        for _ in 0..10 {
            processes();
        }
        assert!(t.elapsed().as_millis() < 5000, "ten lists took {} ms", t.elapsed().as_millis());
    }

    // (0.18.5) Open mods folder opens the folder the launcher keeps mods in (its content's "mods" entry), not always
    // Documents'; Open maps folder the one the map list reads
    #[test]
    fn folders_opened() {
        let root = std::env::temp_dir().join(format!("sc64-folders-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("launcher").join("content")).unwrap();
        fs::write(root.join("launcher/content/player-mods.json"), r#"{ "manifest_version": 1, "id": "player-mods", "kind": "mods", "path": "{project}/mods" }"#).unwrap();
        let got = folder_to_open(Some(&root), "mods").unwrap();
        assert!(same_path(&got, &root.join("mods-reforged")), "{}", got.display());
        assert_eq!(folder_to_open(Some(&root), "shared-mods").unwrap(), player_mods_folder(&root).unwrap());
        let docs = documents_dir().unwrap();
        assert_eq!(folder_to_open(Some(&root), "maps").unwrap(), vault_dir(&docs).join("maps-reforged"));
        assert_eq!(folder_to_open(Some(&root), "shared-maps").unwrap(), vault_dir(&docs).join("maps"));
        assert_eq!(folder_to_open(None, "mods").unwrap(), vault_dir(&docs).join("mods-reforged"), "no copy found: Documents'");
        assert!(folder_to_open(Some(&root), "replays").is_err());
        let _ = fs::remove_dir_all(&root);
    }
    fn same_path(a: &Path, b: &Path) -> bool {
        let n = |p: &Path| p.to_string_lossy().replace('/', "\\").to_lowercase();
        n(a) == n(b)
    }

    // (0.18.5) an engine's folder counts as in use only while a program runs from inside it: this test's own folder
    // does, by its path in any case and slashes; a folder of the same name elsewhere, or one beside it, doesn't
    #[test]
    fn program_inside_by_path() {
        let me = std::env::current_exe().unwrap();
        let dir = me.parent().unwrap();
        let procs = processes();
        assert!(program_inside(&procs, dir).is_some(), "this test runs from {}", dir.display());
        assert!(program_inside(&procs, Path::new(&dir.to_string_lossy().to_uppercase().replace('\\', "/"))).is_some(), "case and slashes");
        let elsewhere = std::env::temp_dir().join("sc64-another-copy").join(dir.file_name().unwrap());
        assert!(program_inside(&procs, &elsewhere).is_none(), "a folder of that name elsewhere");
        let beside = PathBuf::from(format!("{}-other", dir.display()));
        assert!(program_inside(&procs, &beside).is_none(), "a folder whose name starts the same");
    }

    #[test]
    fn sessions() {
        assert!(session_ok(GOOD), "the launcher's own session");
        assert!(session_ok(&format!("\u{feff}{}", GOOD)), "a byte-order mark is not code");
        assert!(!session_ok("GameConfig = { x = os.execute('calc') }"), "a library call");
        assert!(!session_ok("GameConfig = { x = function() end }"), "a function");
        assert!(!session_ok("GameConfig = { x = 'a' .. 'b' }"), "a concatenation");
        assert!(!session_ok("print('hi')\nGameConfig = {}"), "not a GameConfig table");
        assert!(!session_ok("GameConfig = { x = 'it\\'s' , y = io }"), "an escaped quote does not hide io");
        assert!(!session_ok(&format!("GameConfig = {{ x = '{}' }}", "a".repeat(200_000))), "too long");
    }

    #[test]
    fn sizes_and_lines() {
        assert_eq!(size_parts("1920x1080"), Some(("1920".into(), "1080".into())));
        assert!(size_parts("1920x1080 --x").is_none() && size_parts("19x10").is_none());
        assert_eq!(reg_line("    SteamPath    REG_SZ    d:/games/steam"),
                   Some(("SteamPath".into(), "d:/games/steam".into())));
        assert_eq!(vdf_strings(r#""path"		"D:\\Games\\Steam""#), vec!["path", r"D:\Games\Steam"]);
        assert_eq!(percent_decode("maps/Seton%27s.png"), "maps/Seton's.png");
    }

    #[test]
    fn cache_scheme() {
        let dir = std::env::temp_dir().join(format!("sc64-cache-test-{}", std::process::id()));
        fs::create_dir_all(dir.join("maps")).unwrap();
        fs::write(dir.join("maps").join("A.png"), b"png").unwrap();
        fs::write(dir.join("secret.txt"), b"no").unwrap();
        let got = |p: &str| serve_cache(Some(&dir), p);
        assert_eq!(got("/maps/A.png").status(), 200);
        assert_eq!(got("/maps/A.png").body().as_ref(), b"png");
        assert_eq!(got("/maps/%2E%2E/secret.txt").status(), 404, "an encoded way up");
        assert_eq!(got("/../secret.txt").status(), 404, "a way up");
        assert_eq!(got("/maps%5C..%5Csecret.txt").status(), 404, "backslashes");
        assert_eq!(got("/C:/Windows/win.ini").status(), 404, "a drive");
        assert_eq!(got("/secret.txt").status(), 404, "not an image or script");
        assert_eq!(got("/maps/B.png").status(), 404, "missing");
        // (fix-launcher2, item 17) a map folder with odd characters: its picture's address, as the page sends it, is served
        for folder in ["\u{41a}\u{430}\u{440}\u{442}\u{430} (1)", "Seton's Clutch", "Map #1", "100% [v2] & ^ ! $ + , ; = @", "Map..2", "a b\u{2019}s", "\u{65e5}\u{672c}\u{8a9e}\u{1f600}"] {
            fs::write(dir.join("maps").join(format!("{}.png", folder)), folder.as_bytes()).unwrap();
            let url = cache_url(&format!("maps/{}.png", folder));
            assert!(url.starts_with("http://sc64cache.localhost/maps/") && url.is_ascii() && !url.contains(' ') && !url.contains('#'), "{}", url);
            let path = url.trim_start_matches("http://sc64cache.localhost");
            assert_eq!(got(path).status(), 200, "{}", folder);
            assert_eq!(got(path).body().as_ref(), folder.as_bytes());
        }
        assert_eq!(got("/maps/%2E%2E/secret.txt").status(), 404, "still");
        assert_eq!(got("/maps/..%2Fsecret.txt").status(), 404, "a way up in one part");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn templates() {
        let mut v = Vars::default();
        v.set("project", r"C:\p");
        v.set("map", "SCMP_009");
        v.flags.insert("windowed".into());
        v.lists.insert("ai_slots".into(), vec![HashMap::from([("index".to_string(), "2".to_string()), ("ai".to_string(), "rush".to_string())])]);
        assert_eq!(fill("{project}/play/init_play.lua", &v).unwrap(), r"C:\p\play\init_play.lua", "a path gets Windows separators");
        assert_eq!(fill("/maps/{map}/x", &v).unwrap(), "/maps/SCMP_009/x", "a game path keeps its own");
        assert_eq!(fill("a {{b}", &v).unwrap(), "a {b}");
        assert!(fill("{nothing}", &v).is_err() && fill("{open", &v).is_err());
        let mut out = Vec::new();
        expand(&json!(["x", {"if": "fullscreen", "then": ["F"], "else": ["W"]}, {"pick": "map", "SCMP_009": ["S"], "else": ["E"]},
                       {"pick": "map", "else": ["E"]}, {"each": "ai_slots", "args": ["--ai", "{index}={ai}"]}]), &v, &mut out).unwrap();
        assert_eq!(out, vec!["x", "W", "S", "E", "--ai", "2=rush"]);
        assert!(expand(&json!([{"unknown": 1}]), &v, &mut Vec::new()).is_err());
        assert!(inside(Path::new(r"C:\p"), Path::new(r"C:\p\play\paths.lua")));
        assert!(!inside(Path::new(r"C:\p"), Path::new(r"C:\p\..\x.lua")) && !inside(Path::new(r"C:\p"), Path::new(r"C:\px\y")));
    }

    // The real manifests in launcher/engines, filled from a set-up as the launcher's page sends it
    pub(crate) fn project() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..").join("..").canonicalize().map(|p| {
            PathBuf::from(p.to_string_lossy().strip_prefix(r"\\?\").unwrap_or(&p.to_string_lossy()).to_string())
        }).unwrap()
    }

    // A game folder made of empty files: the ones launcher/content/fa-game-data.json lists, less `skip`
    fn make_game(dir: &Path, skip: &[&str]) {
        let c: Value = serde_json::from_str(&fs::read_to_string(project().join("launcher").join("content").join("fa-game-data.json")).unwrap()).unwrap();
        for f in c["files"].as_array().unwrap().iter().filter_map(Value::as_str).filter(|f| !skip.contains(f)) {
            let p = dir.join(f.replace('*', "US"));
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, b"").unwrap();
        }
        for f in c["folders"].as_array().unwrap().iter().filter_map(Value::as_str).filter(|f| !skip.contains(f)) {
            fs::create_dir_all(dir.join(f)).unwrap();
        }
    }

    fn fake_game() -> PathBuf {
        static DIR: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
        DIR.get_or_init(|| {
            let d = std::env::temp_dir().join(format!("sc64-fake-game-{}", std::process::id()));
            make_game(&d, &[]);
            d
        })
        .clone()
    }

    // RTS Core's manifest, from the archive (see temp_project)
    fn rts_manifest() -> Value {
        serde_json::from_str(&fs::read_to_string(project().join("archive").join("rts-core").join("rts-core-engine.json")).unwrap()).unwrap()
    }

    // [gamecode4] A stand-in game folder (never the player's, never the Steam copy): the stock archives and a language's are no
    // warning; a mod's .scd files are, named as the disk spells them, in name order; the folder is read only
    #[test]
    fn extra_archives_are_named_and_the_folder_is_not_touched() {
        let d = std::env::temp_dir().join(format!("sc64-extra-scd-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        let gd = d.join("gamedata");
        fs::create_dir_all(&gd).unwrap();
        for stock in STOCK_ARCHIVES {
            fs::write(gd.join(format!("{}.scd", stock)), b"x").unwrap();
        }
        fs::write(gd.join("loc_RU.scd"), b"x").unwrap();
        fs::write(gd.join("LOC_US.SCD"), b"x").unwrap();
        // (no warning: a stock archive in capitals, a file that is not an archive, a folder named like one, a backup copy that no .scd glob mounts)
        fs::write(gd.join("LUA.SCD"), b"x").unwrap();
        fs::write(gd.join("readme.txt"), b"x").unwrap();
        fs::write(gd.join("lua.scd.bak"), b"x").unwrap();
        fs::create_dir_all(gd.join("folder.scd")).unwrap();
        assert!(extra_archives(&d).is_empty(), "a clean folder");
        // (the report that started it: a unit cap mod's three archives)
        for extra in ["01_UnitCap_Increase.scd", "UnitCap_2.SCD", "zz_texturepack.scd"] {
            fs::write(gd.join(extra), b"mod").unwrap();
        }
        let snapshot = |dir: &Path| -> Vec<(String, u64, Option<std::time::SystemTime>)> {
            let mut v: Vec<_> = fs::read_dir(dir).unwrap().flatten().map(|e| { let m = e.metadata().unwrap(); (e.file_name().to_string_lossy().into_owned(), m.len(), m.modified().ok()) }).collect();
            v.sort_by(|a, b| a.0.cmp(&b.0));
            v
        };
        let before = snapshot(&gd);
        assert_eq!(extra_archives(&d), vec!["01_UnitCap_Increase.scd", "UnitCap_2.SCD", "zz_texturepack.scd"]);
        assert_eq!(snapshot(&gd), before, "the scan changes nothing");
        // (no gamedata folder, or a path that is not there: nothing, no panic)
        assert!(extra_archives(&d.join("nowhere")).is_empty());
        // (the answer is capped)
        for i in 0..40 {
            fs::write(gd.join(format!("m{:02}.scd", i)), b"x").unwrap();
        }
        assert_eq!(extra_archives(&d).len(), 24);
        let _ = fs::remove_dir_all(&d);
    }

    fn base() -> Base {
        Base { root: project(), game_dir: Some(fake_game()), steam_exe: Some(PathBuf::from(r"D:\Steam\steam.exe")),
               localappdata: r"C:\Users\x\AppData\Local".into(), documents: None, stamp: "20261128-120000".into(), seed: 7 }
    }

    // A project folder of its own (its launcher/settings.json the test's, never the player's): the real manifests, RTS
    // Core's from archive/rts-core (out of the launcher since 2026-12-01: it runs on FAF's scripts, which Reforged no
    // longer uses; kept to test the launcher's engines that take arguments) with FAF's game code where it is on this PC,
    // and a Documents folder with a vault of three mods
    fn temp_project(name: &str, settings: &str) -> (PathBuf, String) {
        let root = std::env::temp_dir().join(format!("sc64-{}-{}", name, std::process::id()));
        let _ = fs::remove_dir_all(&root);
        for sub in ["engines", "content"] {
            let to = root.join("launcher").join(sub);
            fs::create_dir_all(&to).unwrap();
            for e in fs::read_dir(project().join("launcher").join(sub)).unwrap().flatten() {
                if e.path().extension().map(|x| x == "json").unwrap_or(false) {
                    fs::copy(e.path(), to.join(e.file_name())).unwrap();
                }
            }
        }
        let archived = project().join("archive").join("rts-core");
        for f in ["rts-core-engine.json", "rts-core-engine-0.3.json"] {
            fs::copy(archived.join(f), root.join("launcher").join("engines").join(f)).unwrap();
        }
        let faf = project().join("engines").join("faf-lua").join("3841").join("app").join("fa-3841");
        let mut c: Value = serde_json::from_str(&fs::read_to_string(archived.join("faf-3841.json")).unwrap()).unwrap();
        c["path"] = json!(faf.display().to_string());
        fs::write(root.join("launcher/content/faf-3841.json"), c.to_string()).unwrap();
        fs::write(root.join("launcher").join("settings.json"), settings).unwrap();
        // (the shader compiler our fork needs beside it, as a game build brings it since ui-56: beside the playable
        // build's program)
        let build = root.join("releases").join("play").join("build-ui");
        fs::create_dir_all(&build).unwrap();
        fs::write(build.join("dxcompiler.dll"), b"").unwrap();
        let docs = root.join("Documents");
        let mods = vault_dir(&docs.display().to_string()).join("mods");
        for (folder, text) in [
            ("test-sim", "-- a test\nname = \"Test Sim Mod\"\nuid = \"test-sim-uid\"\nversion = 3\nauthor = 'me'\ndescription = [[Two\nlines]]\nui_only = false\nrequires = { \"x\" }\nselectable = true\n"),
            ("test-ui", "name = \"Test UI Mod\"\nuid = \"test-ui-uid\"\nversion = 1\nui_only = true\n"),
            ("no-uid", "name = \"Broken\"\n"),
        ] {
            fs::create_dir_all(mods.join(folder)).unwrap();
            fs::write(mods.join(folder).join("mod_info.lua"), text).unwrap();
        }
        (root, docs.display().to_string())
    }

    // The launcher's catalog against tools/map_catalog.py's (launcher/cache/maps-data.js, written by the script), from
    // the player's real install, by hand: cargo test --release -- --ignored catalog_matches_python
    #[test]
    #[ignore]
    fn catalog_matches_python() {
        let read = |p: &Path| -> Vec<Value> {
            let t = fs::read_to_string(p).unwrap();
            let (s, e) = (t.find('[').unwrap(), t.rfind(']').unwrap());
            serde_json::from_str(&t[s..=e]).unwrap()
        };
        let python = read(&project().join("launcher").join("cache").join("maps-data.js"));
        let game = find_game(Some(&project())).unwrap().0;
        let out = std::env::temp_dir().join(format!("sc64-catalog-{}", std::process::id()));
        let t0 = std::time::Instant::now();
        let built = catalog::build(&game.join("maps"), None, &out).unwrap();
        let (n, previews) = (built.maps, built.previews);
        println!("rust: {} maps, {} previews in {:.2} s; python: {} maps", n, previews, t0.elapsed().as_secs_f64(), python.len());
        let rust = read(&out.join("maps-data.js"));
        assert_eq!(rust.len(), python.len());
        for (r, p) in rust.iter().zip(python.iter()) {
            for k in ["folder", "name", "description", "type", "size", "players", "km", "source"] {
                assert_eq!(r[k], p[k], "{} of {}", k, p["folder"]);
            }
            assert_eq!(r["preview"].is_null(), p["preview"].is_null(), "preview of {}", p["folder"]);
            let (rs, ps) = (r["spots"].as_array().unwrap(), p["spots"].as_array().unwrap());
            assert_eq!(rs.len(), ps.len());
            for (a, b) in rs.iter().zip(ps.iter()) {
                assert_eq!(a["army"], b["army"]);
                for c in ["x", "z"] {
                    let (x, y) = (a[c].as_f64(), b[c].as_f64());
                    assert!(x.is_some() == y.is_some() && (x.unwrap_or(0.0) - y.unwrap_or(0.0)).abs() < 1e-9, "{} {} of {}: {:?} {:?}", c, a["army"], p["folder"], x, y);
                }
            }
        }
        let png = fs::read(out.join("maps").join("SCMP_009.png")).unwrap();
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
        let _ = fs::remove_dir_all(&out);
    }

    #[test]
    fn engine_downloads() {
        // a tiny engine as a zip (made by Windows' own tar), "downloaded" from a file:/// address, offline
        let root = std::env::temp_dir().join(format!("sc64-download-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let stage = root.join("dist").join("stage");
        fs::create_dir_all(stage.join("bin")).unwrap();
        fs::write(stage.join("bin").join("test.exe"), b"not really a program").unwrap();
        fs::write(stage.join("README.txt"), b"a test engine").unwrap();
        let zip = root.join("dist").join("test-engine-1.0.zip");
        let made = Command::new("tar.exe").arg("-a").arg("-cf").arg(&zip).arg("-C").arg(&stage).arg(".").status().unwrap();
        assert!(made.success() && zip.is_file());
        let sha = sha256_hex(&zip).unwrap();
        fs::create_dir_all(root.join("launcher").join("engines")).unwrap();
        fs::create_dir_all(root.join("launcher").join("content")).unwrap();
        let url = format!("file:///{}", zip.display().to_string().replace('\\', "/"));
        let manifest = |sha: &str, folder: &str| json!({
            "manifest_version": 1, "id": "test-engine", "name": "Test Engine", "version": "1.0",
            "exe": "{project}/engines/test-engine/1.0/app/bin/test.exe",
            "source": { "kind": "zip", "url": url, "sha256": sha, "folder": folder, "extract_to": "app" },
        });
        let b = Base { root: root.clone(), ..base() };
        let m = manifest(&sha, "{project}/engines/test-engine/1.0");
        let app = root.join("engines").join("test-engine").join("1.0").join("app");
        let archive = root.join("engines").join("test-engine").join("1.0").join("download").join("test-engine-1.0.zip");
        assert_eq!(install_engine(&b, &m).unwrap(), "Test Engine 1.0 installed.");
        assert!(app.join("bin").join("test.exe").is_file() && app.join("README.txt").is_file());
        assert_eq!(sha256_hex(&archive).as_deref(), Some(sha.as_str()), "the archive kept, untouched");
        assert!(fs::read_to_string(archive.with_file_name("SHA256.txt")).unwrap().contains(&sha));
        assert!(install_engine(&b, &m).unwrap().contains("installed already"));
        assert!(remove_engine(&b, &m).unwrap().contains("removed") && !app.exists() && archive.is_file());
        fs::remove_file(&zip).unwrap(); // (the download's address now leads nowhere: the kept archive serves)
        assert!(install_engine(&b, &m).unwrap().contains("from the archive kept from before") && app.join("bin").join("test.exe").is_file());
        // a digest that doesn't match: nothing unpacked, nothing kept
        remove_engine(&b, &m).unwrap();
        fs::remove_file(&archive).unwrap();
        fs::copy(root.join("dist").join("stage").join("README.txt"), &zip).unwrap(); // (another file at the address)
        let e = install_engine(&b, &m).err().unwrap();
        assert!(e.contains("doesn't match") && !app.exists() && !archive.exists() && !archive.with_extension("partial").exists(), "{}", e);
        // only in the project's engines folder, only https or file addresses, a real digest
        assert!(source_of(&b, &manifest(&sha, "{project}/launcher")).is_err());
        assert!(source_of(&b, &manifest("abc", "{project}/engines/test-engine/1.0")).is_err());
        let mut http = manifest(&sha, "{project}/engines/test-engine/1.0");
        http["source"]["url"] = json!("http://example.com/x.zip");
        assert!(source_of(&b, &http).is_err());
        let _ = fs::remove_dir_all(&root);
    }

    // The real thing, by hand only (cargo test --release -- --ignored real_download): RTS Core 0.2.1 from GitHub into
    // a throwaway project's engines folder, checked against its manifest's SHA-256 and unpacked. Nothing is run.
    #[test]
    #[ignore]
    fn real_download() {
        let root = std::env::temp_dir().join(format!("sc64-real-download-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("launcher").join("content")).unwrap();
        let m = rts_manifest();
        let b = Base { root: root.clone(), ..base() };
        let t0 = std::time::Instant::now();
        let said = install_engine(&b, &m).unwrap();
        let exe = root.join(r"engines\rts-core-engine\0.2.1\app\rts-core-engine-0.2.1-b4c1b1b-windows-x64\rts-core-engine.exe");
        println!("{} ({:.1} s; the exe {} bytes)", said, t0.elapsed().as_secs_f64(), fs::metadata(&exe).map(|x| x.len()).unwrap_or(0));
        assert!(said.ends_with("installed.") && exe.is_file());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn content_download() {
        // game code as FAF's archive is laid out (one top folder), from a file:/// address under its own file name
        let root = std::env::temp_dir().join(format!("sc64-content-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let stage = root.join("dist").join("stage").join("fa-test");
        fs::create_dir_all(stage.join("lua")).unwrap();
        fs::write(stage.join("lua").join("x.lua"), b"-- a test").unwrap();
        let zip = root.join("dist").join("served");
        assert!(Command::new("tar.exe").arg("-a").arg("-cf").arg(zip.with_extension("zip")).arg("-C").arg(root.join("dist").join("stage")).arg("fa-test").status().unwrap().success());
        fs::rename(zip.with_extension("zip"), &zip).unwrap(); // (an address with no .zip at its end, as GitHub's ".../tags/3841")
        let sha = sha256_hex(&zip).unwrap();
        let c = json!({
            "manifest_version": 1, "id": "faf-test", "name": "Test game code", "kind": "game-code",
            "path": "{project}/engines/faf-lua/test/app/fa-test",
            "source": { "kind": "zip", "url": format!("file:///{}", zip.display().to_string().replace('\\', "/")), "file": "fa-test.zip",
                        "sha256": sha, "folder": "{project}/engines/faf-lua/test", "extract_to": "app" },
        });
        let b = Base { root: root.clone(), ..base() };
        assert_eq!(install_content(&b, &c).unwrap(), "Test game code installed.");
        assert!(root.join(r"engines\faf-lua\test\app\fa-test\lua\x.lua").is_file());
        assert!(root.join(r"engines\faf-lua\test\download\fa-test.zip").is_file(), "kept under its own name");
        assert!(install_content(&b, &c).unwrap().contains("there already"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn gog_and_others() {
        // (the registry as `reg query /s` lists it; GOG's keys and value names, the installed-programs list's)
        let gog = "\r\nHKEY_LOCAL_MACHINE\\SOFTWARE\\WOW6432Node\\GOG.com\\Games\\1207659126\r\n    gameName    REG_SZ    Supreme Commander: Forged Alliance\r\n    path    REG_SZ    C:\\GOG Games\\Supreme Commander - Forged Alliance\r\n    exe    REG_SZ    C:\\GOG Games\\Supreme Commander - Forged Alliance\\bin\\SupremeCommander.exe\r\n\r\nHKEY_LOCAL_MACHINE\\SOFTWARE\\WOW6432Node\\GOG.com\\Games\\1111\r\n    gameName    REG_SZ    Some Other Game\r\n    path    REG_SZ    C:\\GOG Games\\Other\r\n";
        let uninstall = "HKEY_LOCAL_MACHINE\\SOFTWARE\\WOW6432Node\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\1207659126_is1\r\n    DisplayName    REG_SZ    Supreme Commander: Forged Alliance\r\n    InstallLocation    REG_SZ    \"D:\\Games\\FA\\\"\r\nHKEY_LOCAL_MACHINE\\SOFTWARE\\WOW6432Node\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\npp\r\n    DisplayName    REG_SZ    Notepad++\r\n    InstallLocation    REG_SZ    C:\\Program Files\\Notepad++\r\n";
        let got = install_paths_from(gog, uninstall);
        let shown: Vec<(String, &str)> = got.iter().map(|(p, s)| (p.display().to_string(), *s)).collect();
        assert_eq!(shown, vec![
            (r"C:\GOG Games\Supreme Commander - Forged Alliance".to_string(), "GOG"),
            (r"C:\GOG Games\Supreme Commander - Forged Alliance".to_string(), "GOG"),
            (r"D:\Games\FA\".to_string(), "the installed programs list"),
        ], "the game's path, its exe's folder above bin\\, and the installer's location; not the other games");
        // a bundle holding both games (GOG's Supreme Commander Gold): the Forged Alliance one
        let bundle = std::env::temp_dir().join(format!("sc64-gog-bundle-{}", std::process::id()));
        for sub in ["Supreme Commander", "Supreme Commander - Forged Alliance"] {
            let bin = bundle.join(sub).join("bin");
            fs::create_dir_all(&bin).unwrap();
            fs::write(bin.join("SupremeCommander.exe"), b"").unwrap();
            fs::create_dir_all(bundle.join(sub).join("gamedata")).unwrap();
            fs::write(bundle.join(sub).join("gamedata").join("units.scd"), b"").unwrap();
        }
        assert_eq!(game_in(&bundle), Some(bundle.join("Supreme Commander - Forged Alliance")));
        assert_eq!(game_in(&bundle.join("Supreme Commander - Forged Alliance")), Some(bundle.join("Supreme Commander - Forged Alliance")));
        assert_eq!(game_in(Path::new("")), None);
        assert!(names_the_game("Supreme Commander Gold") && !names_the_game("Notepad++"));
        let _ = fs::remove_dir_all(&bundle);
    }

    #[test]
    fn game_archive_mods() {
        // a game folder whose gamedata/mods.scd is a zip (as the real one is) of two mods, one not selectable
        let (root, docs) = temp_project("archive-mods", r#"{ "mods": ["archive-sim-uid", "archive-locked-uid"] }"#);
        let game = root.join("Game");
        make_game(&game, &["gamedata/mods.scd"]);
        let stage = root.join("stage");
        for (folder, text) in [("ArchiveSim", "name = \"Archive Sim\"\nuid = \"archive-sim-uid\"\nversion = 1\nui_only = false\n"),
                               ("ArchiveLocked", "name = \"Locked\"\nuid = \"archive-locked-uid\"\nselectable = false\n")] {
            fs::create_dir_all(stage.join("mods").join(folder)).unwrap();
            fs::write(stage.join("mods").join(folder).join("mod_info.lua"), text).unwrap();
        }
        let zip = root.join("mods.zip");
        assert!(Command::new("tar.exe").arg("-a").arg("-cf").arg(&zip).arg("-C").arg(&stage).arg("mods").status().unwrap().success());
        fs::rename(&zip, game.join("gamedata").join("mods.scd")).unwrap();
        let b = Base { root: root.clone(), game_dir: Some(game.clone()), documents: Some(docs), ..base() };
        let found = player_mods(&b);
        let archive: Vec<(String, String, bool, bool)> = found.iter().filter(|m| str_of(m, "source") == "The original game's mods")
            .map(|m| (str_of(m, "uid").to_string(), m["info"]["location"].as_str().unwrap().to_string(), m["selectable"].as_bool().unwrap(), m["enabled"].as_bool().unwrap()))
            .collect();
        assert_eq!(archive, vec![
            ("archive-locked-uid".to_string(), "/mods/ArchiveLocked".to_string(), false, false),
            ("archive-sim-uid".to_string(), "/mods/ArchiveSim".to_string(), true, true),
        ], "read in place from the archive; the one that isn't selectable is never on");
        assert!(found.iter().any(|m| str_of(m, "uid") == "test-sim-uid"), "the player's folder too");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn mod_info() {
        let f = mod_info_fields("--[[ a comment = 'x' ]]\nname = \"Ultra \\\"Shields\\\"\" -- the name\nuid = '0c5a-9aee'\nversion = 12\nversion2 = 1.5\n\
                                 ui_only = true\nrequires = { uid = 'inner' , 'b' }\ndescription = [==[A ]] long\nstring]==]\nicon = nil\n");
        assert_eq!(f.get("name"), Some(&json!("Ultra \"Shields\"")));
        assert_eq!(f.get("uid"), Some(&json!("0c5a-9aee")), "the inner uid in requires is not the mod's");
        assert_eq!(f.get("version"), Some(&json!(12)));
        assert_eq!(f.get("version2"), Some(&json!(1.5)));
        assert_eq!(f.get("ui_only"), Some(&json!(true)));
        assert_eq!(f.get("description"), Some(&json!("A ]] long\nstring")));
        assert_eq!(f.get("icon"), Some(&Value::Null));
        assert!(!f.contains_key("a comment"));
    }

    // (TODO 363, 364, 366, 367) the game's own "Reforged Icons", "Reforged Portraits", "Reforged Interface" and "Reforged Battlefield": in the list once the game has them, off until turned on, each by itself, then
    // given to the game; not ones to remove
    #[test]
    fn shipped_mod_listed() {
        let root = std::env::temp_dir().join(format!("sc64-shipped-mod-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("launcher")).unwrap();
        let b = Base::light(&root);
        assert!(player_mods(&b).is_empty(), "a game without it");
        let d = root.join("releases").join("play").join("mods");
        for (folder, uid) in [("Reforged-Icons", "icons-uid"), ("Reforged-Portraits", "portraits-uid"), ("Reforged-Interface", "interface-uid"), ("Reforged-Battlefield", "battlefield-uid"), ("ultra-shields-fix", "other-uid")] {
            fs::create_dir_all(d.join(folder)).unwrap();
            fs::write(d.join(folder).join("mod_info.lua"), format!("name = \"{}\"\nuid = \"{}\"\nversion = 1\nui_only = true\n", folder, uid)).unwrap();
        }
        let l = player_mods(&b);
        assert_eq!(l.len(), 4, "{:?}", l);
        assert_eq!((str_of(&l[1], "uid"), str_of(&l[2], "uid"), str_of(&l[3], "uid")), ("portraits-uid", "interface-uid", "battlefield-uid"));
        assert_eq!((str_of(&l[0], "uid"), &l[0]["enabled"], &l[0]["removable"], &l[0]["info"]["location"]), ("icons-uid", &json!(false), &json!(false), &json!("/mods/Reforged-Icons")));
        assert_eq!(l[0]["shipped"], json!(true));
        assert!(game_args(&b).is_empty(), "off at first");
        fs::write(settings_file(&root), r#"{"mods":["icons-uid"]}"#).unwrap();
        assert_eq!(game_args(&b), ["--", "/reforgeduimods", "icons-uid"]);
        fs::write(settings_file(&root), r#"{"mods":["portraits-uid"]}"#).unwrap();
        assert_eq!(game_args(&b), ["--", "/reforgeduimods", "portraits-uid"]);
        fs::write(settings_file(&root), r#"{"mods":["icons-uid","portraits-uid","interface-uid","battlefield-uid"]}"#).unwrap();
        assert_eq!(game_args(&b), ["--", "/reforgeduimods", "icons-uid,portraits-uid,interface-uid,battlefield-uid"]);
        let _ = fs::remove_dir_all(&root);
    }
    #[test]
    fn player_mods_listed() {
        let (root, docs) = temp_project("mods", r#"{ "mods": ["test-sim-uid", "test-ui-uid", "gone-uid"] }"#);
        let b = Base { root: root.clone(), documents: Some(docs.clone()), ..base() };
        let found = player_mods(&b);
        let got: Vec<(String, String, bool)> = found.iter().map(|m| (str_of(m, "uid").to_string(), str_of(m, "kind").to_string(), m["enabled"].as_bool().unwrap())).collect();
        assert_eq!(got, vec![("test-sim-uid".into(), "Sim".into(), true), ("test-ui-uid".into(), "UI".into(), true)],
                   "a UI mod is on from here too (0.13.0), the one with no uid is left out");
        assert_eq!(found[0]["info"]["location"], json!("/mods/test-sim"));
        assert_eq!(found[0]["info"]["version"], json!(3));
        // (0.18.4) a vault mod's content hash, from the record of what was unpacked, while its uid and version match
        assert!(found[0].get("content").is_none(), "no record: no content claimed");
        fs::create_dir_all(root.join("launcher").join("state")).unwrap();
        let c = "ab".repeat(32);
        fs::write(root.join("launcher").join("state").join("vault-mods.json"), json!({ "test-sim": { "uid": "test-sim-uid", "version": "3", "content": c } }).to_string()).unwrap();
        assert_eq!(player_mods(&b)[0]["content"], json!(c));
        fs::write(root.join("launcher").join("state").join("vault-mods.json"), json!({ "test-sim": { "uid": "test-sim-uid", "version": "2", "content": c } }).to_string()).unwrap();
        assert!(player_mods(&b)[0].get("content").is_none(), "another version in the folder now");
        // RTS Core: the vault and the mod; the fork: no note (its session carries them)
        let m = find_engine(&root, "rts-core-engine").unwrap();
        let p = plan(&b, &m, "skirmish", &setup()).unwrap();
        let vault = vault_dir(&docs).display().to_string();
        assert!(p.args.windows(2).any(|w| w[0] == "--vault" && w[1] == vault), "{:?}", p.args);
        assert!(p.args.windows(2).any(|w| w == ["--mod", "test-sim-uid"]) && !p.args.contains(&"test-ui-uid".to_string()));
        let fork = find_engine(&root, "fa-remaster-fork").unwrap();
        let fp = plan(&b, &fork, "skirmish", &setup()).unwrap();
        assert!(fp.notes.is_empty());
        // (0.13.0) the UI mod goes to the game's scripts, last, after "--"; never among the session's sim mods
        assert_eq!(fp.tail, vec!["--".to_string(), "/reforgeduimods".to_string(), "test-ui-uid".to_string()], "{:?}", fp.tail);
        assert!(!p.tail.iter().any(|a| a == "--"), "an engine without game_args gets none: {:?}", p.tail);
        // an engine that takes no mods: said, by name
        let mut none = m.clone();
        none["launch"]["skirmish"]["players"]["mods"] = json!(false);
        let n = plan(&b, &none, "skirmish", &setup()).unwrap();
        assert!(n.notes.iter().any(|x| x.contains("doesn't take mods") && x.contains("Test Sim Mod")), "{:?}", n.notes);
        assert!(!n.args.contains(&"--mod".to_string()));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn install_checked() {
        let m = find_engine(&project(), "fa-remaster-fork").unwrap();
        let broken = std::env::temp_dir().join(format!("sc64-broken-game-{}", std::process::id()));
        make_game(&broken, &["gamedata/units.scd", "maps"]);
        let mut b = base();
        b.game_dir = Some(broken.clone());
        let e = plan(&b, &m, "skirmish", &setup()).err().unwrap();
        assert!(e.contains("2 are missing") && e.contains("gamedata/units.scd, maps/") && e.contains("Verify integrity"), "{}", e);
        b.game_dir = None;
        assert!(plan(&b, &m, "skirmish", &setup()).err().unwrap().contains("Settings page"));
        let _ = fs::remove_dir_all(&broken);
    }

    // Any language's loc_*.scd will do (a Russian copy has loc_RU.scd); none at all is missing
    #[test]
    fn install_any_language() {
        let m = find_engine(&project(), "fa-remaster-fork").unwrap();
        let game = std::env::temp_dir().join(format!("sc64-ru-game-{}", std::process::id()));
        make_game(&game, &["gamedata/loc_*.scd"]);
        fs::write(game.join("gamedata").join("loc_RU.scd"), b"").unwrap();
        let mut b = base();
        b.game_dir = Some(game.clone());
        assert!(engine_vars(&b, &m).is_ok(), "{:?}", engine_vars(&b, &m).err());
        fs::remove_file(game.join("gamedata").join("loc_RU.scd")).unwrap();
        let e = engine_vars(&b, &m).err().unwrap();
        assert!(e.contains("1 is missing") && e.contains("gamedata/loc_*.scd"), "{}", e);
        let _ = fs::remove_dir_all(&game);
    }

    #[test]
    fn internet_addresses() {
        for unreachable in ["192.168.0.2", "10.1.2.3", "100.64.0.1", "100.127.255.254"] {
            assert!(behind_another(unreachable), "{}", unreachable);
        }
        for reachable in ["203.0.113.7", "100.128.0.1", "8.8.8.8"] {
            assert!(!behind_another(reachable), "{}", reachable);
        }
    }

    #[test]
    fn campaign_plans() {
        // (2026-12-06: the game's own campaign screens: new, continue or select after "--", and nothing else)
        let m = find_engine(&project(), "fa-remaster-fork").unwrap();
        let b = base();
        for how in ["new", "continue", "select"] {
            let p = plan(&b, &m, "campaign", &json!({ "campaign": how })).unwrap();
            assert!(p.args.windows(3).any(|w| w[0] == "--" && w[1] == "/campaign" && w[2] == how), "{:?}", p.args);
            assert!(p.args.iter().all(|a| a != "--session"));
        }
        for bad in ["", "load", "new; del", "/map X1CA_001"] {
            assert!(plan(&b, &m, "campaign", &json!({ "campaign": bad })).is_err(), "{}", bad);
        }
    }

    // (TODO 340) A mission's briefing alone: the mission and the faction, nothing else; the scripts' own arguments stay behind them
    #[test]
    fn briefing_plans() {
        for id in ["fa-remaster-fork", "fa-remaster-fork-test"] {
            let m = find_engine(&project(), id).unwrap();
            let p = plan(&base(), &m, "briefing", &json!({ "mission": "X1CA_004", "faction": 3, "size": "1600x900" })).unwrap();
            assert!(p.args.ends_with(&["--window", "--size", "1600x900", "--briefing", "X1CA_004", "--briefing-faction", "3"].map(String::from)), "{:?}", p.args);
            assert!(p.session_file.is_none() && !p.args.contains(&"--".to_string()));
            for bad in [json!({ "mission": "X1CA_009" }), json!({ "mission": "X1CA_001", "faction": 4 }), json!({})] {
                assert!(plan(&base(), &m, "briefing", &bad).is_err(), "{}", bad);
            }
        }
    }

    #[test]
    fn lan_plans() {
        let m = find_engine(&project(), "fa-remaster-fork").unwrap();
        let b = base();
        let p = plan(&b, &m, "lan", &json!({})).unwrap();
        assert!(p.args.windows(2).any(|w| w[0] == "--open" && w[1] == "lan"), "{:?}", p.args);
        assert!(p.args.iter().all(|a| a != "--session" && a != "--join"));
        let p = plan(&b, &m, "join", &json!({ "address": " 192.168.1.20:16010 " })).unwrap();
        assert!(p.args.windows(2).any(|w| w[0] == "--join" && w[1] == "192.168.1.20:16010"), "{:?}", p.args);
        for good in ["192.168.1.20:16010", "my-pc.local:1", "host:65535"] {
            assert!(join_address_ok(good), "{}", good);
        }
        for bad in ["192.168.1.20", ":16010", "host:0", "host:65536", "host:16x", "a b:16010", "-x:1", "host:\"1\"", "x;y:1", ""] {
            assert!(!join_address_ok(bad), "{}", bad);
            assert!(plan(&b, &m, "join", &json!({ "address": bad })).is_err(), "{}", bad);
        }
        // (whatever this PC has: an IPv4 address that isn't loopback, or none)
        if let Some(a) = lan_address_of() {
            assert!(a.parse::<std::net::Ipv4Addr>().map(|ip| !ip.is_loopback()).unwrap_or(false), "{}", a);
        }
    }

    #[test]
    fn replay_plan() {
        let m = find_engine(&project(), "fa-remaster-fork").unwrap();
        let lad = std::env::temp_dir().join(format!("sc64-lad-replays-{}", std::process::id()));
        let dir = lad.join("FA Remastered").join("replays").join("Default");
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("Game_20261128-181217.SCFAReplay");
        fs::write(&file, b"x").unwrap();
        fs::write(dir.join("notes.txt"), b"x").unwrap();
        let mut b = base();
        b.localappdata = lad.display().to_string();
        let p = plan(&b, &m, "replay", &json!({ "replay": file.display().to_string() })).unwrap();
        assert!(p.args.windows(2).any(|w| w[0] == "--replay" && w[1] == file.display().to_string()), "{:?}", p.args);
        assert!(p.args.iter().all(|a| a != "--session"));
        assert!(plan(&b, &m, "replay", &json!({ "replay": dir.join("notes.txt").display().to_string() })).is_err(), "not a replay");
        assert!(plan(&b, &m, "replay", &json!({ "replay": r"C:\Windows\x.SCFAReplay" })).is_err(), "not in its folder");
        assert!(plan(&b, &m, "replay", &json!({ "replay": dir.join("..").join("..").join("x.SCFAReplay").display().to_string() })).is_err());
        // a saved game to continue: --load, only one of the engine's own saves
        let saves = lad.join("FA Remastered").join("savegames").join("Default");
        fs::create_dir_all(&saves).unwrap();
        let save = saves.join("bang.SCFASaveGame");
        fs::write(&save, b"x").unwrap();
        let p = plan(&b, &m, "continue", &json!({ "save": save.display().to_string() })).unwrap();
        assert!(p.args.windows(2).any(|w| w[0] == "--load" && w[1] == save.display().to_string()), "{:?}", p.args);
        assert!(plan(&b, &m, "continue", &json!({ "save": file.display().to_string() })).is_err(), "a replay is not a save");
        assert!(plan(&b, &m, "continue", &json!({ "save": r"C:\Windows\x.SCFASaveGame" })).is_err(), "not in its folder");
        let _ = fs::remove_dir_all(&lad);
    }

    #[test]
    fn log_files() {
        let lad = std::env::temp_dir().join(format!("sc64-lad-logs-{}", std::process::id()));
        let dir = lad.join("FA Remastered").join("logs");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("supcom-fork_20261128-010101.log"), "info: a\ninfo: moho64ui: closed in order\n").unwrap();
        fs::write(dir.join("supcom-fork_20261128-020202.log"), "info: a\nerror: crash: access violation at 0x1\n").unwrap();
        fs::write(dir.join("supcom-fork_20261128-030303.log"), "info: a\ninfo: b\n").unwrap();
        fs::write(dir.join("other.log"), "x").unwrap();
        let mut b = base();
        b.localappdata = lad.display().to_string();
        let found = all_logs(&b);
        let mut statuses: Vec<(String, &str)> = found
            .iter()
            .filter(|(f, _)| f.engine == "fa-remaster-fork")
            .map(|(f, m)| (f.path.file_name().unwrap().to_string_lossy().into_owned(), log_status(&tail(&f.path, 4096), m, false)))
            .collect();
        statuses.sort();
        assert_eq!(statuses, vec![
            ("supcom-fork_20261128-010101.log".to_string(), "closed"),
            ("supcom-fork_20261128-020202.log".to_string(), "crashed"),
            ("supcom-fork_20261128-030303.log".to_string(), "ended"),
        ]);
        let m = rts_manifest();
        assert_eq!(log_status("x\nERROR panic: crashed: panicked at y\n", &m, false), "crashed");
        assert_eq!(log_status("x\nINFO rts_core_engine::engine: session closed tick=118\n", &m, false), "closed");
        assert_eq!(log_status("x\n", &m, true), "running");
        let long = dir.join("supcom-fork_20261128-040404.log");
        fs::write(&long, format!("{}\nlast line\n", "y".repeat(10_000))).unwrap();
        assert_eq!(tail(&long, 100), "last line\n", "from its first whole line");
        let _ = fs::remove_dir_all(&lad);
    }

    fn setup() -> Value {
        json!({
            "map": "SCMP_009", "engine": "", "fullscreen": false, "size": "1600x900",
            "options": { "Victory": "demoralization", "FogOfWar": "explored", "UnitCap": "1000" },
            "aiNames": { "reforged": "Reforged AI", "adaptive": "Adaptive", "rush": "Rush" },
            "slots": [
                { "spot": 1, "kind": "human", "faction": 1, "team": 1, "ai": "reforged" },
                { "spot": 2, "kind": "ai", "faction": 3, "team": 2, "ai": "reforged" },
                { "spot": 3, "kind": "open", "faction": 2, "team": 0, "ai": "reforged" },
                { "spot": 4, "kind": "ai", "faction": 2, "team": 2, "ai": "rush" }
            ]
        })
    }

    // (0.17.0-test.2: the test launcher lists the test engine's games only, when this copy has one)
    #[test]
    fn test_build_lists_only_the_test_engine() {
        let m = |id: &str| json!({ "id": id });
        let ids = |v: Vec<Value>| v.iter().map(|m| str_of(m, "id").to_string()).collect::<Vec<_>>().join(",");
        let all = vec![m("fa-remaster-fork"), m("fa-remaster-fork-test"), m("retail")];
        assert_eq!(ids(test_only(all.clone(), false)), "fa-remaster-fork,fa-remaster-fork-test,retail");
        assert_eq!(ids(test_only(all, true)), "fa-remaster-fork-test");
        assert_eq!(ids(test_only(vec![m("fa-remaster-fork")], true)), "fa-remaster-fork");
        // (this project's own manifests: in the test launcher, Home's Last game, the replays and the saves come from
        // releases/test-profile only)
        let listed = test_only(engine_manifests(&project()).into_iter().filter_map(|(_, m)| m.ok()).collect(), true);
        assert_eq!(ids(listed.clone()), "fa-remaster-fork-test");
        let text = listed[0].to_string();
        assert!(text.contains("test-profile") && !text.contains("{localappdata}"), "{}", text);
    }

    #[test]
    fn manifests_load() {
        let all = engine_manifests(&project());
        let ids: Vec<String> = all.iter().map(|(_, m)| m.as_ref().map(|m| str_of(m, "id").to_string()).unwrap_or_else(|e| e.clone())).collect();
        assert!(ids.contains(&"fa-remaster-fork".to_string()) && ids.contains(&"fa-remaster-fork-test".to_string()) && ids.contains(&"retail".to_string()), "{:?}", ids);
        assert!(!ids.iter().any(|i| i.starts_with("rts-core")), "RTS Core runs on FAF's scripts: archived since 2026-12-01: {:?}", ids);
        // (no content of FAF's in the launcher, by request)
        let content: Vec<String> = load_dir(&project().join("launcher").join("content")).into_iter()
            .filter_map(|(_, c)| c.ok()).map(|c| str_of(&c, "id").to_string()).collect();
        assert!(!content.iter().any(|c| c.contains("faf")), "{:?}", content);
    }

    #[test]
    fn fork_plan() {
        let m = find_engine(&project(), "fa-remaster-fork").unwrap();
        let p = plan(&base(), &m, "skirmish", &setup()).unwrap();
        let root = project().display().to_string();
        // (2026-11-29: the player's playable build, releases/play, which changes only when the player says so)
        assert_eq!(p.program, PathBuf::from(format!(r"{}\releases\play\build-ui\moho64ui.exe", root)));
        assert_eq!(p.args, vec![
            "--init".to_string(), format!(r"{}\releases\play\init_play.lua", root),
            "--session".into(), format!(r"{}\play\sessions\session_20261128-120000.lua", root),
            "--log".into(), r"C:\Users\x\AppData\Local\FA Remastered\logs\supcom-fork_20261128-120000.log".into(),
            "--window".into(), "--size".into(), "1600x900".into(),
        ]);
        assert_eq!(p.writes.len(), 1);
        assert!(p.writes[0].1.contains(&format!("GameDir = [[{}]]", fake_game().display())) && !p.writes[0].1.contains("FafDir"), "{}", p.writes[0].1);
        assert!(p.notes.is_empty(), "the fork takes the whole table: {:?}", p.notes);
        let mut full = setup();
        full["fullscreen"] = json!(true);
        assert_eq!(plan(&base(), &m, "skirmish", &full).unwrap().args.last().unwrap(), "--fullscreen");
        assert!(plan(&base(), &m, "menu", &json!({})).unwrap().args.iter().all(|a| a != "--session"));
    }

    // (2026-11-29) The test build: releases/test, with its own profile (settings, replays, saves and logs in
    // releases/test-profile), never the player's own
    #[test]
    fn fork_test_plan() {
        let m = find_engine(&project(), "fa-remaster-fork-test").unwrap();
        let p = plan(&base(), &m, "skirmish", &setup()).unwrap();
        let root = project().display().to_string();
        assert_eq!(p.program, PathBuf::from(format!(r"{}\releases\test\build-ui\moho64ui.exe", root)));
        assert_eq!(p.args, vec![
            "--init".to_string(), format!(r"{}\releases\test\init_play.lua", root),
            "--session".into(), format!(r"{}\play\sessions\session_20261128-120000.lua", root),
            "--prefs".into(), format!(r"{}\releases\test-profile\Game.prefs", root),
            "--log".into(), format!(r"{}\releases\test-profile\logs\supcom-fork-test_20261128-120000.log", root),
            "--window".into(), "--size".into(), "1600x900".into(),
        ]);
        assert!(!m.get("default").and_then(Value::as_bool).unwrap_or(true), "the playable build stays the default");
    }

    // (2026-11-29) Spectating: no slot the player's. The fork starts him as an observer (its session's Observers, made
    // by the page); an engine whose manifest doesn't say "spectate" refuses, with what to do.
    #[test]
    fn spectate_plan() {
        let mut watch = setup();
        watch["slots"][0]["kind"] = json!("ai");
        for id in ["fa-remaster-fork", "fa-remaster-fork-test"] {
            let m = find_engine(&project(), id).unwrap();
            let p = plan(&base(), &m, "skirmish", &watch).unwrap();
            assert!(p.args.iter().any(|a| a == "--session"), "{}: {:?}", id, p.args);
        }
        let (root, _) = temp_project("spectate", "{}");
        let b = Base { root: root.clone(), ..base() };
        let rts = find_engine(&root, "rts-core-engine").unwrap();
        let e = match plan(&b, &rts, "skirmish", &watch) { Err(e) => e, Ok(_) => panic!("RTS Core took a spectator") };
        assert!(e.contains("can't start you as a spectator") && e.contains("pick yourself"), "{}", e);
        assert!(plan(&b, &rts, "skirmish", &setup()).is_ok(), "with a slot of his it plays as before");
        let _ = fs::remove_dir_all(&root);
    }

    // (0.23.3, pg-launcher) The survival playground's cards play alone: one human army is taken when the config says allowSingle (those cards, and Skirmish alone on the map);
    // anything else with one army, or with one army that is an AI, is refused as before.
    #[test]
    fn one_army_only_where_allowed() {
        let (root, _) = temp_project("single", "{}");
        let b = Base { root: root.clone(), ..base() };
        let m = find_engine(&root, "rts-core-engine").unwrap();
        let mut one = setup();
        one["slots"] = json!([{ "spot": 1, "kind": "human", "team": 1, "faction": 1, "color": 1 }]);
        let e = match plan(&b, &m, "skirmish", &one) { Err(e) => e, Ok(_) => panic!("one army was taken without the flag") };
        assert!(e.contains("at least two armies"), "{}", e);
        one["allowSingle"] = json!(true);
        assert!(plan(&b, &m, "skirmish", &one).is_ok(), "the flag lets a lone human army start");
        one["slots"][0]["kind"] = json!("ai");
        assert!(plan(&b, &m, "skirmish", &one).is_err(), "an AI alone is not a battle, flag or not");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn rts_core_plan() {
        let (root, _) = temp_project("rts-plan", "{}");
        let b = Base { root: root.clone(), ..base() };
        let m = find_engine(&root, "rts-core-engine").unwrap();
        let p = plan(&b, &m, "skirmish", &setup()).unwrap();
        let fa = format!(r"{}\engines\faf-lua\3841\app\fa-3841", project().display());
        let game = fake_game().display().to_string();
        assert_eq!(p.args, vec![
            "--session", "--game-dir", game.as_str(), "--fa", fa.as_str(), "--map", "/maps/SCMP_009/SCMP_009_scenario.lua",
            "--armies", "3", "--player", "1", "--seed", "7", "--teams", "2", "--victory", "demoralization", "--fog", "explored",
            "--ai", "2=adaptive", "--ai", "3=rush",
            "--log", &format!(r"{}\launcher\logs\rts-core_20261128-120000.log", root.display()), "--window-size", "1600x900",
        ].into_iter().map(String::from).collect::<Vec<_>>());
        assert!(p.session_file.is_none() && p.writes.is_empty());
        let notes = p.notes.join(" | ");
        assert!(notes.contains("spots 1 to 3"), "the open slot: {}", notes);
        assert!(notes.contains("has no Reforged AI, so Adaptive plays"), "the AI: {}", notes);
        assert!(notes.contains("picks the factions and colours"), "{}", notes);
        assert!(notes.contains("can't make these teams"), "1 v 2 2 at spots 1, 2, 3 is not odd against even: {}", notes);
        let mut ffa = setup();
        for s in ffa["slots"].as_array_mut().unwrap() {
            s["team"] = json!(0);
        }
        let f = plan(&b, &m, "skirmish", &ffa).unwrap();
        assert!(f.args.windows(2).any(|w| w == ["--teams", "0"]) && !f.notes.join(" ").contains("teams"));
        assert!(plan(&b, &m, "menu", &setup()).is_err(), "no menu launch in its manifest");
        assert!(p.env.is_empty(), "its own Vulkan backend, unless its manifest sets WGPU_BACKEND");
        // (a manifest's env, as RTS Core's would read to use Direct3D 12 after a Vulkan crash: 2026-11-28)
        let mut dx = m.clone();
        dx["launch"]["skirmish"]["env"] = json!({ "WGPU_BACKEND": "dx12", "SC64_LOG": "{project}/x.log" });
        let d = plan(&b, &dx, "skirmish", &setup()).unwrap();
        assert_eq!(d.env, vec![("SC64_LOG".to_string(), format!(r"{}\x.log", root.display())),
                               ("WGPU_BACKEND".to_string(), "dx12".to_string())], "(by name: serde_json keeps a table sorted)");
        dx["launch"]["skirmish"]["env"] = json!({ "A=B": "x" });
        assert!(plan(&b, &dx, "skirmish", &setup()).is_err(), "a bad name");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn retail_plan() {
        let m = find_engine(&project(), "retail").unwrap();
        let p = plan(&base(), &m, "menu", &json!({ "size": "2560x1440" })).unwrap();
        assert_eq!(p.program, PathBuf::from(r"D:\Steam\steam.exe"));
        // (windowed, as step 1's runs started it: its own full-screen setting was 1024x768 at 60 Hz, a black screen on
        // a 2560x1440 540 Hz screen, 2026-11-28)
        assert_eq!(p.args, vec!["-applaunch", "9420", "/windowed", "2560", "1440"]);
        let full = plan(&base(), &m, "menu", &json!({ "fullscreen": true })).unwrap();
        assert_eq!(full.args, vec!["-applaunch", "9420"], "full screen: the game's own setting");
        assert!(plan(&base(), &m, "skirmish", &setup()).is_err());
        let mut no_steam = base();
        no_steam.steam_exe = None;
        assert!(plan(&no_steam, &m, "menu", &json!({})).is_err(), "no Steam: nothing to start it with");
    }
}
