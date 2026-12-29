// Launcher 0.22.1 (loudmode1, 2026-12-19; ported to 0.23.1 as 0.23.2 by loud2, 2026-12-20): LOUD mode. LOUD is a total conversion of Forged Alliance that its own installer puts
// in a LOUD folder inside the player's Forged Alliance folder. Reforged never downloads, hosts or changes any of it; the launcher
// finds the player's own install (or the folder the player picks), checks that it is LOUD's, and can start Reforged's 64-bit
// engine on it: the engine manifest launcher/engines/fa-remaster-fork-loud.json (LOUD's own mount list through an init file the
// launch writes, the engine's script fixes off, the original simulation order, its own game profile file) and the content
// manifest launcher/content/loud.json (where LOUD is, how it is told from the original game, the credit line and the link).
// The commands:
//   loud_status   whether LOUD is found, where, whether the engine can start it now, and the words the page shows
//   loud_set_dir  the player's own folder for it (the LOUD folder, its bin folder or its init file); "" goes back to finding it
//   loud_browse   the Windows "Open" window to point at LOUD's own init file (tests: the path in SC64_PICK_FILE); the choice is not saved
//   loud_fingerprint  a short fingerprint of the player's LOUD folder (its file names and sizes), so that two players can see whether
//                 they have the same LOUD (launcher 0.23.2; nothing is read of the files but their names and sizes)
// The folder is only ever read.
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};

const CONTENT: &str = "loud";
const ENGINE: &str = "fa-remaster-fork-loud";
const SETTING: &str = "loudDir";
// (set with SETTING when the launcher found LOUD by itself in one of the usual places, so the engine's start reads the same folder)
const AUTO: &str = "loudAuto";

fn content_manifest(root: &Path) -> Option<Value> {
    crate::load_dir(&root.join("launcher").join("content")).into_iter().filter_map(|(_, r)| r.ok()).find(|c| crate::str_of(c, "id") == CONTENT)
}

// The LOUD folder from what a player chose: the LOUD folder, its bin folder, or an init file in it, quotes and spaces left out.
fn folder_from_choice(choice: &str) -> PathBuf {
    let text = choice.trim().trim_matches('"').trim();
    let mut dir = PathBuf::from(text);
    if dir.is_file() {
        dir = dir.parent().map(Path::to_path_buf).unwrap_or_default();
    }
    if dir.file_name().map_or(false, |n| n.eq_ignore_ascii_case("bin")) {
        dir = dir.parent().map(Path::to_path_buf).unwrap_or_default();
    }
    dir
}

// What LOUD mode knows now (the page's panel): `game_dir` the player's Forged Alliance folder as the launcher found it
pub(crate) fn loud_info(root: &Path, game_dir: Option<PathBuf>) -> Value {
    let Some(c) = content_manifest(root) else { return json!({ "available": false }) };
    let engine_there = crate::find_engine(root, ENGINE).is_some();
    let base = crate::Base { game_dir: game_dir.clone(), ..crate::Base::light(root) };
    let v = base.vars();
    let settings = crate::read_settings(root);
    let auto = settings.get(AUTO).and_then(Value::as_bool).unwrap_or(false);
    let picked = if auto { String::new() } else { settings.get(SETTING).and_then(Value::as_str).unwrap_or("").trim().to_string() };
    let mut out = json!({
        "available": engine_there, "found": false, "ready": false, "dir": "", "how": "", "picked": picked, "problem": "", "problem_kind": "",
        "credit": crate::str_of(&c, "credit"), "link": crate::str_of(&c, "link"),
    });
    let dir = match crate::content_path(&base, &c, &v) {
        Ok(d) => d,
        Err(_) => return out, // (no Forged Alliance folder and no pick)
    };
    let dir_path = PathBuf::from(&dir);
    out["dir"] = json!(dir);
    out["how"] = json!(if picked.is_empty() { "found" } else { "picked" });
    if !dir_path.is_dir() {
        // (a pick that is gone: say so; no pick and no LOUD folder in the game's folder: LOUD is not installed)
        if !picked.is_empty() {
            out["problem"] = json!(format!("{} isn't there any more.", dir));
            out["problem_kind"] = json!("gone");
        }
        return out;
    }
    let missing = crate::content_missing(&dir_path, &c);
    if !missing.is_empty() {
        if !picked.is_empty() {
            out["problem"] = json!(format!("{} doesn't look like LOUD: it lacks {}.", dir, missing.join(", ")));
            out["problem_kind"] = json!("notloud");
        }
        return out;
    }
    out["found"] = json!(true);
    // (can the engine start it now: Forged Alliance's own files, the engine's program, LOUD)
    if engine_there {
        if let Some(m) = crate::find_engine(root, ENGINE) {
            match crate::engine_vars(&base, &m) {
                Ok(vars) => out["ready"] = json!(vars.s.get("exe").map_or(false, |e| Path::new(e).is_file())),
                Err(e) => out["problem"] = json!(e.split_once('|').map_or(e.as_str(), |(_, t)| t)),
            }
        }
    }
    out
}

#[tauri::command(async)]
pub fn loud_status(app: tauri::State<'_, crate::App>) -> Value {
    let Some(root) = app.root.as_deref() else { return json!({ "available": false }) };
    let game = crate::find_game(Some(root)).map(|(d, _)| d);
    find_by_itself(root, game.as_deref());
    loud_info(root, game)
}

// The usual places LOUD's own installer puts it, tried when the player has not chosen a folder and the Forged Alliance folder has no LOUD
// folder of its own: a LOUD folder beside the Forged Alliance folder, and LOUD on a drive's top level or in its Games folder. The first
// that looks like LOUD is kept (setting loudDir, marked loudAuto); the folder is only read.
pub(crate) fn usual_places(game_dir: Option<&Path>) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = Vec::new();
    if let Some(p) = game_dir.and_then(Path::parent) {
        v.push(p.join("LOUD"));
    }
    for var in ["USERPROFILE", "PUBLIC", "ProgramFiles", "ProgramFiles(x86)"] {
        if let Some(h) = std::env::var_os(var) {
            v.push(PathBuf::from(&h).join("LOUD"));
            v.push(PathBuf::from(&h).join("Games").join("LOUD"));
        }
    }
    for drive in ["C", "D", "E", "F"] {
        v.push(PathBuf::from(format!("{}:\\LOUD", drive)));
        v.push(PathBuf::from(format!("{}:\\Games\\LOUD", drive)));
    }
    v
}

pub(crate) fn find_by_itself(root: &Path, game_dir: Option<&Path>) {
    let Some(c) = content_manifest(root) else { return };
    let settings = crate::read_settings(root);
    let picked = settings.get(SETTING).and_then(Value::as_str).unwrap_or("").trim();
    let auto = settings.get(AUTO).and_then(Value::as_bool).unwrap_or(false);
    // (a folder chosen by the player is theirs; one found earlier is looked at again: gone, or LOUD stands in the game's folder now)
    if !picked.is_empty() && !auto {
        return;
    }
    if auto && Path::new(picked).is_dir() && crate::content_missing(Path::new(picked), &c).is_empty() {
        return;
    }
    let base = crate::Base { game_dir: game_dir.map(Path::to_path_buf), ..crate::Base::light(root) };
    let mut s = settings.clone();
    s.remove(SETTING);
    s.remove(AUTO);
    let primary = crate::fill(crate::str_of(&c, "path"), &base.vars()).ok();
    let here = primary.as_deref().map(Path::new).map_or(false, |d| d.is_dir() && crate::content_missing(d, &c).is_empty());
    if !here {
        if let Some(found) = usual_places(game_dir).into_iter().find(|d| d.is_dir() && crate::content_missing(d, &c).is_empty()) {
            s.insert(SETTING.into(), json!(crate::as_on_disk(found).display().to_string()));
            s.insert(AUTO.into(), json!(true));
        }
    }
    if s != settings {
        let _ = fs::write(crate::settings_file(root), serde_json::to_string_pretty(&Value::Object(s)).unwrap_or_default());
    }
}

#[tauri::command]
pub fn loud_set_dir(app: tauri::State<'_, crate::App>, dir: String) -> Value {
    let Some(root) = app.root.as_deref() else { return crate::fail("The project folder was not found.") };
    set_dir(root, &dir)
}

pub(crate) fn set_dir(root: &Path, dir: &str) -> Value {
    let Some(c) = content_manifest(root) else { return crate::fail("This launcher has no LOUD mode.") };
    let mut s = crate::read_settings(root);
    let text = dir.trim().trim_matches('"').trim();
    s.remove(AUTO);
    if text.is_empty() {
        s.remove(SETTING);
    } else {
        let folder = folder_from_choice(text);
        if !folder.is_dir() {
            return crate::fail(format!("{} isn't there, or can't be read.", text));
        }
        let missing = crate::content_missing(&folder, &c);
        if !missing.is_empty() {
            return crate::fail(format!("That doesn't look like LOUD: {} lacks {}. Choose the LOUD folder LOUD's own installer made.", folder.display(), missing.join(", ")));
        }
        s.insert(SETTING.into(), json!(crate::as_on_disk(folder).display().to_string()));
    }
    match fs::write(crate::settings_file(root), serde_json::to_string_pretty(&Value::Object(s)).unwrap_or_default()) {
        Ok(()) => json!({ "ok": true }),
        Err(e) => crate::fail(format!("Could not save the setting: {}", e)),
    }
}

// The fingerprint of a LOUD folder: sha256 over the sorted lines "<path relative to the LOUD folder> <size>" of its bin folder's files
// and its gamedata folder's top level (the .scd archives, or the pack folders of the loose layout), then a count. Names and sizes only:
// no file is copied, hashed whole or changed. Two PCs with the same LOUD version get the same text.
pub(crate) fn fingerprint_of(dir: &Path) -> Option<String> {
    use sha2::{Digest, Sha256};
    let mut lines: Vec<String> = Vec::new();
    for sub in ["bin", "gamedata"] {
        let Ok(rd) = fs::read_dir(dir.join(sub)) else { continue };
        for e in rd.flatten() {
            let Ok(md) = e.metadata() else { continue };
            let name = e.file_name().to_string_lossy().to_ascii_lowercase();
            lines.push(format!("{}/{} {}", sub, name, if md.is_file() { md.len() } else { 0 }));
        }
    }
    if lines.is_empty() {
        return None;
    }
    lines.sort();
    let mut h = Sha256::new();
    for l in &lines {
        h.update(l.as_bytes());
        h.update(b"\n");
    }
    let hex: String = h.finalize().iter().take(8).map(|b| format!("{:02x}", b)).collect();
    Some(format!("{}-{}", hex, lines.len()))
}

#[tauri::command(async)]
pub fn loud_fingerprint(app: tauri::State<'_, crate::App>) -> Value {
    let Some(root) = app.root.as_deref() else { return crate::fail("The project folder was not found.") };
    let i = loud_info(root, crate::find_game(Some(root)).map(|(d, _)| d));
    if i["found"] != true {
        return crate::fail("LOUD isn't found.");
    }
    match fingerprint_of(Path::new(i["dir"].as_str().unwrap_or(""))) {
        Some(f) => json!({ "ok": true, "fingerprint": f }),
        None => crate::fail("LOUD's folder could not be read."),
    }
}

// (TODO 226) The game's rule for its own "AI: LOUD" (no LOUD install in it): how far from the map's edge a start must be, the line
// "MinEdge = 20" of the installed game's loud/canplay.lua. The launcher says before a start where the game will let the Reforged AI play
// instead, with the game's own number. None when the game has no such line (an older build): the page keeps its own.
fn min_edge_of(lua: &str) -> Option<f64> {
    lua.lines().find_map(|l| l.trim().strip_prefix("MinEdge")?.trim_start().strip_prefix('=')?.split_whitespace().next()?.parse().ok())
}

#[tauri::command(async)]
pub fn loud_rule(app: tauri::State<'_, crate::App>) -> Value {
    let file = app.root.as_deref().map(|r| r.join("releases").join("play").join("ui").join("data").join("loud").join("canplay.lua"));
    json!({ "min_edge": file.and_then(|f| fs::read_to_string(f).ok()).and_then(|t| min_edge_of(&t)) })
}

// [loudreal, 2026-12-21] The maps LOUD mode can play: those LOUD's own list of files reaches (see catalog::list_maps). The live install has its
// own `maps` (and `usermaps`) folder inside the LOUD folder; the loose development layout (Git-LOUD) takes them from the LOUD folder beside it.
// { ok, dir, maps: [catalog entries] }
pub(crate) fn loud_maps_of(dir: &Path, game_dir: Option<&Path>) -> Vec<Value> {
    let own = [dir.join("maps"), dir.join("usermaps")];
    let bases: Vec<PathBuf> = if own[0].is_dir() || own[1].is_dir() {
        own.to_vec()
    } else if let Some(g) = game_dir {
        vec![g.join("LOUD").join("maps"), g.join("LOUD").join("usermaps")]
    } else {
        Vec::new()
    };
    let refs: Vec<&Path> = bases.iter().map(PathBuf::as_path).filter(|b| b.is_dir()).collect();
    crate::catalog::list_maps(&refs)
}

#[tauri::command(async)]
pub fn loud_maps(app: tauri::State<'_, crate::App>) -> Value {
    let Some(root) = app.root.as_deref() else { return crate::fail("The project folder was not found.") };
    let game = crate::find_game(Some(root)).map(|(d, _)| d);
    let i = loud_info(root, game.clone());
    if i["found"] != true {
        return crate::fail("LOUD isn't found.");
    }
    let dir = PathBuf::from(i["dir"].as_str().unwrap_or(""));
    json!({ "ok": true, "dir": i["dir"], "maps": loud_maps_of(&dir, game.as_deref()) })
}

// The Windows "Open" window, to point at LOUD's own init file (LoudDataPath.lua or SupComDataPath.lua in LOUD's bin folder); the path
// chosen, or "" for Cancel. Tests only: SC64_PICK_FILE holds the path ("-" stands for Cancel).
#[tauri::command(async)]
pub fn loud_browse() -> Value {
    if let Some(v) = std::env::var_os("SC64_PICK_FILE") {
        let s = v.to_string_lossy().into_owned();
        return json!({ "ok": true, "path": if s == "-" { String::new() } else { s } });
    }
    #[cfg(windows)]
    {
        return json!({ "ok": true, "path": open_dialog("LOUD's init file (LoudDataPath.lua, SupComDataPath.lua)\0LoudDataPath.lua;SupComDataPath.lua\0All files (*.*)\0*.*\0\0", "Find LOUD: choose the init file in LOUD's bin folder").map(|p| p.display().to_string()).unwrap_or_default() });
    }
    #[cfg(not(windows))]
    {
        json!({ "ok": true, "path": "" })
    }
}

#[cfg(windows)]
#[repr(C)]
#[allow(non_snake_case)]
struct OpenFileNameW {
    lStructSize: u32,
    hwndOwner: isize,
    hInstance: isize,
    lpstrFilter: *const u16,
    lpstrCustomFilter: *mut u16,
    nMaxCustFilter: u32,
    nFilterIndex: u32,
    lpstrFile: *mut u16,
    nMaxFile: u32,
    lpstrFileTitle: *mut u16,
    nMaxFileTitle: u32,
    lpstrInitialDir: *const u16,
    lpstrTitle: *const u16,
    Flags: u32,
    nFileOffset: u16,
    nFileExtension: u16,
    lpstrDefExt: *const u16,
    lCustData: isize,
    lpfnHook: *const std::ffi::c_void,
    lpTemplateName: *const u16,
    pvReserved: *mut std::ffi::c_void,
    dwReserved: u32,
    FlagsEx: u32,
}

#[cfg(windows)]
#[link(name = "comdlg32")]
extern "system" {
    fn GetOpenFileNameW(o: *mut OpenFileNameW) -> i32;
}

#[cfg(windows)]
#[link(name = "user32")]
extern "system" {
    fn GetForegroundWindow() -> isize;
}

#[cfg(windows)]
pub(crate) fn open_dialog(filter: &str, title: &str) -> Option<PathBuf> {
    let wide = |s: &str| -> Vec<u16> { s.encode_utf16().chain(std::iter::once(0)).collect() };
    let mut file = vec![0u16; 1024];
    let filter: Vec<u16> = filter.encode_utf16().collect();
    let title = wide(title);
    let mut o: OpenFileNameW = unsafe { std::mem::zeroed() };
    o.lStructSize = std::mem::size_of::<OpenFileNameW>() as u32;
    o.hwndOwner = unsafe { GetForegroundWindow() };
    o.lpstrFilter = filter.as_ptr();
    o.nFilterIndex = 1;
    o.lpstrFile = file.as_mut_ptr();
    o.nMaxFile = file.len() as u32;
    o.lpstrTitle = title.as_ptr();
    // OFN_HIDEREADONLY | OFN_NOCHANGEDIR | OFN_PATHMUSTEXIST | OFN_FILEMUSTEXIST | OFN_EXPLORER
    o.Flags = 0x4 | 0x8 | 0x800 | 0x1000 | 0x80000;
    let ok = unsafe { GetOpenFileNameW(&mut o) };
    if ok == 0 {
        return None;
    }
    let end = file.iter().position(|&c| c == 0).unwrap_or(file.len());
    Some(PathBuf::from(String::from_utf16_lossy(&file[..end])))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("sc64-loud-{}-{}", name, std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    // a project folder with the launcher's real manifests (and a settings file of its own)
    fn project(name: &str, settings: &str) -> PathBuf {
        let root = scratch(name);
        for sub in ["engines", "content"] {
            let to = root.join("launcher").join(sub);
            fs::create_dir_all(&to).unwrap();
            for e in fs::read_dir(crate::tests::project().join("launcher").join(sub)).unwrap().flatten() {
                if e.path().extension().map_or(false, |x| x == "json") {
                    fs::copy(e.path(), to.join(e.file_name())).unwrap();
                }
            }
        }
        fs::write(root.join("launcher").join("settings.json"), settings).unwrap();
        root
    }

    // a Forged Alliance folder with LOUD's folder in it (the init file LOUD's own installer puts there: it names LOUD)
    fn game_with_loud(name: &str, init: &str) -> (PathBuf, PathBuf) {
        let game = scratch(name);
        let loud = game.join("LOUD");
        fs::create_dir_all(loud.join("bin")).unwrap();
        fs::create_dir_all(loud.join("gamedata")).unwrap();
        fs::write(loud.join("bin").join("CommonDataPath.lua"), "path = {}\n").unwrap();
        fs::write(loud.join("bin").join(init), "do\n--LOUD content\nend\n").unwrap();
        (game, loud)
    }

    #[test]
    fn found_in_the_game_folder() {
        let root = project("found", "{}");
        let (game, loud) = game_with_loud("found-game", "LoudDataPath.lua");
        let i = loud_info(&root, Some(game));
        assert_eq!(i["available"], true);
        assert_eq!(i["found"], true, "{}", i);
        assert_eq!(i["how"], "found");
        assert_eq!(i["dir"], json!(loud.display().to_string()));
        // (this scratch game folder has none of Forged Alliance's own files: found, but not ready, and it says why)
        assert_eq!(i["ready"], false);
        assert!(i["problem"].as_str().unwrap().contains("game files"), "{}", i);
        assert!(i["credit"].as_str().unwrap().starts_with("LOUD by the LOUD Project"));
        assert_eq!(i["link"], "loud");
    }

    #[test]
    fn git_layout_is_found_too() {
        let root = project("git", "{}");
        let (game, _) = game_with_loud("git-game", "SupComDataPath.lua");
        assert_eq!(loud_info(&root, Some(game))["found"], true);
    }

    #[test]
    fn not_found_says_nothing_is_wrong() {
        let root = project("nofound", "{}");
        let game = scratch("nofound-game");
        let i = loud_info(&root, Some(game));
        assert_eq!(i["available"], true);
        assert_eq!(i["found"], false);
        assert_eq!(i["problem"], "", "no LOUD and no pick is not a problem: {}", i);
        assert_eq!(i["ready"], false);
    }

    #[test]
    fn the_original_games_own_init_file_is_not_loud() {
        // (the original game has a bin/SupComDataPath.lua too, and no word LOUD in it)
        let root = project("orig", "{}");
        let game = scratch("orig-game");
        fs::create_dir_all(game.join("LOUD").join("bin")).unwrap();
        fs::create_dir_all(game.join("LOUD").join("gamedata")).unwrap();
        fs::write(game.join("LOUD").join("bin").join("CommonDataPath.lua"), "x").unwrap();
        fs::write(game.join("LOUD").join("bin").join("SupComDataPath.lua"), "mount_dir(InitFileDir .. '\\\\..\\\\gamedata\\\\*.scd', '/')\n").unwrap();
        assert_eq!(loud_info(&root, Some(game))["found"], false);
        let r = set_dir(&root, &scratch("orig-pick").join("..").join("nothing").display().to_string());
        assert_eq!(r["ok"], false);
    }

    #[test]
    fn a_picked_folder_anywhere_and_forgetting_it() {
        let root = project("pick", "{}");
        let game = scratch("pick-game"); // (no LOUD in it)
        let (elsewhere, loud) = game_with_loud("pick-else", "LoudDataPath.lua");
        // the LOUD folder, its bin folder and its init file all name the same place
        for choice in [loud.display().to_string(), loud.join("bin").display().to_string(), format!("\"{}\"", loud.join("bin").join("LoudDataPath.lua").display())] {
            assert_eq!(set_dir(&root, &choice)["ok"], true, "{}", choice);
            let i = loud_info(&root, Some(game.clone()));
            assert_eq!(i["found"], true, "{}", i);
            assert_eq!(i["how"], "picked");
            assert_eq!(i["dir"], json!(crate::as_on_disk(loud.clone()).display().to_string()));
        }
        // the Forged Alliance folder is not a LOUD folder: refused, the pick kept
        let r = set_dir(&root, &game.display().to_string());
        assert_eq!(r["ok"], false);
        assert!(r["error"].as_str().unwrap().contains("doesn't look like LOUD"), "{}", r);
        let _ = elsewhere;
        // a pick that was deleted: said, not found; forgotten: back to nothing
        fs::remove_dir_all(&loud).unwrap();
        let i = loud_info(&root, Some(game.clone()));
        assert_eq!(i["found"], false);
        assert!(i["problem"].as_str().unwrap().contains("isn't there"), "{}", i);
        assert_eq!(set_dir(&root, "")["ok"], true);
        let i = loud_info(&root, Some(game));
        assert_eq!(i["picked"], "");
        assert_eq!(i["problem"], "");
    }

    #[test]
    fn the_launch_is_built_as_the_engine_manifest_says() {
        let root = project("plan", "{}");
        let (game, loud) = game_with_loud("plan-game", "LoudDataPath.lua");
        fs::create_dir_all(game.join("bin")).unwrap();
        // (the game's files that fa-game-data names)
        let fa: Value = serde_json::from_str(&fs::read_to_string(root.join("launcher/content/fa-game-data.json")).unwrap()).unwrap();
        for f in fa["files"].as_array().unwrap().iter().filter_map(Value::as_str) {
            let p = game.join(f.replace('*', "US"));
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, b"").unwrap();
        }
        for f in fa["folders"].as_array().unwrap().iter().filter_map(Value::as_str) {
            fs::create_dir_all(game.join(f)).unwrap();
        }
        let exe = root.join("releases").join("play").join("build-ui").join("moho64ui.exe");
        fs::create_dir_all(exe.parent().unwrap()).unwrap();
        fs::write(&exe, b"").unwrap();
        let m = crate::find_engine(&root, ENGINE).unwrap();
        let base = crate::Base { root: root.clone(), game_dir: Some(game.clone()), steam_exe: None, localappdata: r"C:\Users\x\AppData\Local".into(),
                                 documents: None, stamp: "20261219-120000".into(), seed: 1 };
        let cfg = json!({ "kind": "menu", "fullscreen": false, "size": "1600x900" });
        let p = crate::plan(&base, &m, "menu", &cfg).unwrap();
        let r = root.display().to_string();
        assert_eq!(p.program, PathBuf::from(format!(r"{}\releases\play\build-ui\moho64ui.exe", r)));
        assert_eq!(p.args, vec![
            "--init".to_string(), format!(r"{}\play\init_loud.lua", r),
            "--prefs".into(), r"C:\Users\x\AppData\Local\FA Remastered\LOUD\Game.prefs".into(),
            "--import-prefs".into(), r"C:\Users\x\AppData\Local\Gas Powered Games\Supreme Commander Forged Alliance\Game.prefs".into(),
            "--own".into(), format!(r"{}\play\loud-no-own", r),
            "--log".into(), r"C:\Users\x\AppData\Local\FA Remastered\logs\supcom-loud_20261219-120000.log".into(),
            "--window".into(), "--size".into(), "1600x900".into(),
        ]);
        assert!(p.tail.is_empty(), "no Reforged mods or muted names go to LOUD's scripts: {:?}", p.tail);
        // the engine's script fixes off, the original simulation order
        assert!(p.env.contains(&("MOHO64_FIXES".to_string(), "0".to_string())), "{:?}", p.env);
        assert!(p.env.contains(&("MOHO64_SIM_ORDER".to_string(), "original".to_string())), "{:?}", p.env);
        // the incremental collector (same game, far fewer long ticks than the original game's collector)
        assert!(p.env.contains(&("MOHO64_GC".to_string(), "incremental".to_string())), "{:?}", p.env);
        // the init file it writes names the player's own folders
        let init = &p.writes.iter().find(|(f, _)| f.ends_with("init_loud.lua")).expect("an init file").1;
        assert!(init.contains(&format!("GameDir = [[{}]]", game.display())), "{}", init);
        assert!(init.contains(&format!("LoudDir = [[{}]]", loud.display())), "{}", init);
        assert!(!init.contains("{game_dir}") && !init.contains("{content"), "{}", init);
        assert!(p.dirs.iter().any(|d| d.ends_with("FA Remastered\\LOUD")), "{:?}", p.dirs);
        assert_eq!(loud_info(&root, Some(game.clone()))["ready"], true);
        // without LOUD it is refused, and says what is missing
        fs::remove_file(loud.join("bin").join("CommonDataPath.lua")).unwrap();
        let e = crate::plan(&base, &m, "menu", &cfg).err().unwrap();
        assert!(e.starts_with("RF-102|") && e.contains("CommonDataPath.lua"), "{}", e);
    }

    #[test]
    fn the_fingerprint_follows_names_and_sizes_only() {
        let (_g, loud) = game_with_loud("fp", "LoudDataPath.lua");
        fs::write(loud.join("gamedata").join("lua.scd"), b"12345").unwrap();
        let a = fingerprint_of(&loud).unwrap();
        assert_eq!(a, fingerprint_of(&loud).unwrap());
        // the same names and sizes with other bytes: the same fingerprint (nothing of the files' content is read)
        fs::write(loud.join("gamedata").join("lua.scd"), b"abcde").unwrap();
        assert_eq!(a, fingerprint_of(&loud).unwrap());
        // another size or another archive: another fingerprint
        fs::write(loud.join("gamedata").join("lua.scd"), b"123456").unwrap();
        let b = fingerprint_of(&loud).unwrap();
        assert_ne!(a, b);
        fs::write(loud.join("gamedata").join("units.scd"), b"1").unwrap();
        assert_ne!(b, fingerprint_of(&loud).unwrap());
        assert!(fingerprint_of(&scratch("fp-none")).is_none());
    }

    #[test]
    fn found_by_itself_beside_the_game_and_forgotten_on_request() {
        let root = project("auto", "{}");
        // (a LOUD folder next to the Forged Alliance folder, not inside it)
        let parent = scratch("auto-parent");
        let game = parent.join("Forged Alliance");
        fs::create_dir_all(&game).unwrap();
        let loud = parent.join("LOUD");
        fs::create_dir_all(loud.join("bin")).unwrap();
        fs::create_dir_all(loud.join("gamedata")).unwrap();
        fs::write(loud.join("bin").join("CommonDataPath.lua"), "path = {}\n").unwrap();
        fs::write(loud.join("bin").join("LoudDataPath.lua"), "--LOUD content\n").unwrap();
        assert_eq!(loud_info(&root, Some(game.clone()))["found"], false, "not looked for until the page asks");
        find_by_itself(&root, Some(&game));
        let i = loud_info(&root, Some(game.clone()));
        assert_eq!(i["found"], true, "{}", i);
        assert_eq!(i["how"], "found", "{}", i);
        assert_eq!(i["picked"], "");
        // a folder the player chooses is theirs: not replaced
        let (_g2, other) = game_with_loud("auto-other", "LoudDataPath.lua");
        assert_eq!(set_dir(&root, &other.display().to_string())["ok"], true);
        find_by_itself(&root, Some(&game));
        assert_eq!(loud_info(&root, Some(game.clone()))["how"], "picked");
        // Find it again: the choice forgotten, LOUD found beside the game again
        assert_eq!(set_dir(&root, "")["ok"], true);
        find_by_itself(&root, Some(&game));
        assert_eq!(loud_info(&root, Some(game))["how"], "found");
    }

    #[test]
    fn the_games_rule_for_a_start_near_the_edge_is_read() {
        let lua = "-- the start\r\nlocal x = MinEdge\r\nMinEdge = 20\r\n\r\nfunction Edge(brain)\r\n    if margin < MinEdge then\r\n";
        assert_eq!(min_edge_of(lua), Some(20.0));
        assert_eq!(min_edge_of("MinEdge = 24.5 -- units\n"), Some(24.5));
        assert_eq!(min_edge_of("MinEdgeOther = 3\n"), None);
        assert_eq!(min_edge_of("function CanPlay(brain)\nend\n"), None);
    }

    // [loudreal] LOUD mode lists the maps of LOUD's own folder, one entry per scenario file (the live install's Seton's Clutch has three), and
    // not the Forged Alliance folder's: LOUD's list of files does not mount that one
    #[test]
    fn loud_maps_are_those_of_louds_own_folder() {
        let (game, loud) = game_with_loud("maps-game", "LoudDataPath.lua");
        let scen = |name: &str, armies: &str| format!("version = 3\nScenarioInfo = {{\n    name = \"{}\",\n    type = 'skirmish',\n    size = {{1024, 1024}},\n    Configurations = {{ ['standard'] = {{ teams = {{ {{ name = 'FFA', armies = {{{}}} }}, }}, }}, }},\n}}\n", name, armies);
        let seton = loud.join("maps").join("Setons Clutch");
        fs::create_dir_all(&seton).unwrap();
        fs::write(seton.join("1v1_scenario.lua"), scen("Seton's Clutch (1v1)", "'ARMY_1', 'ARMY_2'")).unwrap();
        fs::write(seton.join("2v2_scenario.lua"), scen("Seton's Clutch (2v2)", "'ARMY_1', 'ARMY_2', 'ARMY_3', 'ARMY_4'")).unwrap();
        let mine = loud.join("usermaps").join("Mine");
        fs::create_dir_all(&mine).unwrap();
        fs::write(mine.join("mine_scenario.lua"), scen("Mine", "'ARMY_1', 'ARMY_2', 'ARMY_3'")).unwrap();
        // a campaign scenario is not listed
        let camp = loud.join("maps").join("Camp");
        fs::create_dir_all(&camp).unwrap();
        fs::write(camp.join("camp_scenario.lua"), scen("Camp", "'ARMY_1'").replace("'skirmish'", "'campaign'")).unwrap();
        // the Forged Alliance folder's own maps are not LOUD's
        let own = game.join("maps").join("SCMP_009");
        fs::create_dir_all(&own).unwrap();
        fs::write(own.join("SCMP_009_scenario.lua"), scen("Seton's Clutch", "'ARMY_1', 'ARMY_2'")).unwrap();
        let list = loud_maps_of(&loud, Some(&game));
        let got: Vec<(String, String, u64)> = list.iter().map(|m| (m["folder"].as_str().unwrap().to_string(), m["scenario"].as_str().unwrap().to_string(), m["players"].as_u64().unwrap())).collect();
        // (LOUD's `maps` first, then its `usermaps`; each folder's scenarios by file name)
        assert_eq!(got, vec![
            ("Setons Clutch".to_string(), "/maps/Setons Clutch/1v1_scenario.lua".to_string(), 2),
            ("Setons Clutch".to_string(), "/maps/Setons Clutch/2v2_scenario.lua".to_string(), 4),
            ("Mine".to_string(), "/maps/Mine/mine_scenario.lua".to_string(), 3),
        ]);
        assert_eq!(list[0]["name"], "Seton's Clutch (1v1)");
        assert_eq!(list[0]["source"], "loud");
        // the development layout (no maps folder in the LOUD folder itself): the LOUD folder in the game's folder
        let dev = scratch("maps-dev");
        fs::create_dir_all(dev.join("Git-LOUD").join("bin")).unwrap();
        assert_eq!(loud_maps_of(&dev.join("Git-LOUD"), Some(&game)).len(), 3);
        assert!(loud_maps_of(&dev.join("Git-LOUD"), None).is_empty());
    }
}
