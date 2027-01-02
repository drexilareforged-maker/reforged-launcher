// [oldgame] (TODO 97, part 3; 2026-12-26) A replay played on another game version than the installed one is watched with the
// version it was played on. A replay names its build since ui-95 (sc64_replay::about, "build").
//   - The signed manifest keeps the builds before the newest one in "games_before": [entry, ...], each entry as it was when that
//     build was the newest, with its own signature (statement "game"), so only what the update key's owner published is taken.
//   - A build goes in releases/watch/<build>, never in releases/play: the installed game, its updates and online play know
//     nothing of it. It is started for a replay only (main.rs plan, "game_build"), with a copy of the player's settings
//     (releases/watch/Game.prefs), so an older version never writes into the player's own.
//   - The last KEEP builds used are kept, older ones removed.
// [oldsave] (TODO 183, 2026-12-27; two players: a campaign saved before an update went another way after it, the commander dead while
// it loaded) A saved game is the game's record so far, played again up to its end, so it needs the rules it was played with. It is
// continued with the version that wrote it, in the same way, with two differences: it uses the player's own settings (the campaign's
// progress is in them), and a version whose rules are the installed game's needs no other program (its data/same_rules.txt, one build
// a line). The game's own Load window asks through SC64_REOPEN (`reopen_watch`).
use crate::online::{self, Online};
use crate::App;
use sc64_online::update;
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

const KEEP: usize = 3;
const USED: &str = "used.txt";

/// A build's name as it may stand in a path: "ui-95"
pub(crate) fn build_ok(b: &str) -> bool {
    !b.is_empty() && b.len() <= 40 && b.starts_with(|c: char| c.is_ascii_alphanumeric()) && b.chars().all(|c| c.is_ascii_alphanumeric() || "._-".contains(c)) && !b.contains("..")
}

pub(crate) fn watch_dir(root: &Path) -> PathBuf {
    root.join("releases").join("watch")
}

pub(crate) fn folder(root: &Path, build: &str) -> PathBuf {
    watch_dir(root).join(build)
}

pub(crate) fn build_in(dir: &Path) -> String {
    fs::read_to_string(dir.join("VERSION.json")).ok().and_then(|t| serde_json::from_str::<Value>(t.trim_start_matches('\u{feff}')).ok())
        .and_then(|v| v["build"].as_str().map(str::to_string)).unwrap_or_default()
}

/// Is the whole build there? (Its folder gets its name only once it is unpacked and checked; an antivirus may still take a file.)
pub(crate) fn whole(dir: &Path, build: &str) -> bool {
    dir.join("build-ui").join("moho64ui.exe").is_file() && dir.join("build-ui").join("dxcompiler.dll").is_file() && dir.join("init_play.lua").is_file() && build_in(dir) == build
}

/// The manifest's entry for that build: one of "games_before", or the newest game (a player who has not updated yet)
pub(crate) fn entry_of(manifest: &Value, build: &str, key: &str) -> Result<Option<update::Entry>, String> {
    let before = manifest["games_before"].as_array().cloned().unwrap_or_default();
    for e in before.iter().chain(manifest.get("game")) {
        if e["version"].as_str() == Some(build) {
            return update::entry(&json!({ "game": e }), "game", key);
        }
    }
    Ok(None)
}

/// The checked zip unpacked into releases/watch/<build>
fn place(root: &Path, zip: &Path, e: &update::Entry) -> Result<PathBuf, String> {
    let to = folder(root, &e.version);
    let new = watch_dir(root).join(format!("{}.new", e.version));
    for old in [&new, &to] {
        if old.exists() {
            fs::remove_dir_all(old).map_err(|err| format!("RF-403|{} could not be cleared: {}", old.display(), err))?;
        }
    }
    fs::create_dir_all(&new).map_err(|err| format!("{}|Could not make {}: {}", sc64_online::api::write_code(&err), new.display(), err))?;
    let unpacked = crate::diag::untar(zip, &new).map_err(|err| err.replacen('|', "|The game version could not be unpacked: ", 1));
    if let Err(err) = unpacked {
        let _ = fs::remove_dir_all(&new);
        return Err(err);
    }
    if !whole(&new, &e.version) {
        let _ = fs::remove_dir_all(&new);
        return Err("RF-402|The download isn't a whole game version (an antivirus may have taken a file of it).".into());
    }
    // (a virus scanner may hold a file just written)
    sc64_online::place::patient(sc64_online::place::SHORT, &mut || {}, || fs::rename(&new, &to))
        .map_err(|err| format!("RF-403|{} could not be put in place: {}", to.display(), err))?;
    Ok(to)
}

/// The builds used longest ago removed, all but KEEP and never `now`
fn tidy(root: &Path, now: &str) {
    let mut have: Vec<(SystemTime, PathBuf)> = fs::read_dir(watch_dir(root)).into_iter().flatten().flatten().map(|d| d.path())
        .filter(|p| {
            let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            p.is_dir() && build_ok(&name) && name != now && build_in(p) == name
        })
        .map(|p| (fs::metadata(p.join(USED)).and_then(|m| m.modified()).unwrap_or(SystemTime::UNIX_EPOCH), p)).collect();
    have.sort_by(|a, b| b.0.cmp(&a.0));
    for (_, p) in have.into_iter().skip(KEEP - 1) {
        let _ = fs::remove_dir_all(&p);
    }
}

/// The player's settings as they are now, for the old version to read and write as it likes
fn copy_settings(root: &Path) {
    let own = std::env::var_os("LOCALAPPDATA").map(|l| PathBuf::from(l).join("FA Remastered").join("Game.prefs"));
    let to = watch_dir(root).join("Game.prefs");
    match own {
        Some(f) if f.is_file() => { let _ = fs::copy(&f, &to); }
        _ => { let _ = fs::remove_file(&to); }
    }
}

/// { build: "" } the installed game plays this replay (its own version, or the replay names none);
/// { build, ready } the version it was played on, there or not; with `get` it is fetched first;
/// { build, ready: false, none: true } a version that is not offered
#[tauri::command]
pub async fn replay_game(app: tauri::State<'_, App>, online: tauri::State<'_, Online>, file: String, get: bool) -> Result<Value, String> {
    let root = online::root_of(&app)?;
    let online = online.inner().clone();
    online::off(move || {
        let r = replay_game_now(&root, &online, Path::new(&file), get);
        if let Err(e) = &r {
            online.clear_progress();
            crate::diag::log(&root, &format!("a replay's game version: {}", crate::diag::mask(e)));
        }
        online::ok(r)
    }).await
}

fn replay_game_now(root: &Path, online: &Online, file: &Path, get: bool) -> Result<Value, String> {
    let kind = |x: &str| file.extension().map(|e| e.eq_ignore_ascii_case(x)).unwrap_or(false);
    let is_save = kind("SCFASaveGame");
    let about = if is_save || kind("SCFAReplay") { crate::replay_about(file) } else { Value::Null };
    let build = about["build"].as_str().unwrap_or("").to_string();
    let mine = online::game_version(root);
    if !build_ok(&build) || build == mine || mine.is_empty() {
        return Ok(json!({ "build": "" }));
    }
    if is_save && same_rules(root, &build) {
        return Ok(json!({ "build": "", "same": build }));
    }
    if !whole(&folder(root, &build), &build) {
        if !get {
            return Ok(json!({ "build": build, "ready": false }));
        }
        let c = online::config(root);
        let (routes, _) = crate::diag::update_routes(root);
        let (m, first, _) = crate::diag::fetch_manifest(root, &routes, &c.update_key).map_err(|(e, _)| e)?;
        let Some(e) = entry_of(&m, &build, &c.update_key).map_err(|e| format!("RF-206|{}", e))? else {
            return Ok(json!({ "build": build, "ready": false, "none": true }));
        };
        fs::create_dir_all(watch_dir(root)).map_err(|err| format!("{}|Could not make {}: {}", sc64_online::api::write_code(&err), watch_dir(root).display(), err))?;
        let zip = online::download_checked(root, online, &routes, first, &e)?;
        place(root, &zip, &e)?;
        let _ = fs::remove_file(&zip);
        crate::diag::log(root, &format!("game version {} fetched for a {}", build, if is_save { "saved game" } else { "replay" }));
    }
    let _ = fs::write(folder(root, &build).join(USED), "used by the launcher to watch replays of this version\n");
    tidy(root, &build);
    if !is_save {
        copy_settings(root);
    }
    Ok(json!({ "build": build, "ready": true }))
}

/// Has that build the rules of the installed game, so that its saves go on the same here? (The installed build says so itself.)
fn same_rules(root: &Path, build: &str) -> bool {
    let f = root.join("releases").join("play").join("data").join("same_rules.txt");
    fs::read_to_string(f).map(|t| t.lines().map(str::trim).any(|l| l == build)).unwrap_or(false)
}

/// The file in which a game asks for a saved game to be opened with another version (SC64_REOPEN)
pub(crate) fn reopen_file(root: &Path) -> PathBuf {
    root.join("launcher").join("cache").join("reopen.json")
}

/// Waits while this install's game runs, then { file } when it asked for a saved game to be opened (the game's Load window), {} when
/// it did not. The file is taken: it counts once.
#[tauri::command]
pub async fn reopen_watch(app: tauri::State<'_, App>) -> Result<Value, String> {
    let root = online::root_of(&app)?;
    online::off(move || {
        let file = reopen_file(&root);
        let mut away = 0;
        while away < 2 {
            std::thread::sleep(std::time::Duration::from_millis(if file.is_file() { 500 } else { 2000 }));
            away = if crate::own_game_running(&root).is_some() { 0 } else { away + 1 };
        }
        let asked = fs::read_to_string(&file).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()).unwrap_or(Value::Null);
        let _ = fs::remove_file(&file);
        json!({ "ok": true, "file": asked["save"].as_str().unwrap_or("") })
    }).await
}

/// The manifest `m` as it starts that build for a replay or a saved game (`kind`: main.rs plan, "replay" or "continue"): its program
/// and files from releases/watch/<build>
pub(crate) fn manifest_for(root: &Path, m: &Value, build: &str, kind: &str) -> Result<Value, String> {
    if !build_ok(build) || !whole(&folder(root, build), build) {
        return Err(format!("RF-501|The game version {} of this {} is not on this PC.", build, if kind == "continue" { "saved game" } else { "replay" }));
    }
    let launch = format!("/launch/{}", kind);
    let play = "{project}/releases/play/";
    let mut out = m.clone();
    for part in ["/exe", launch.as_str()] {
        let text = m.pointer(part).ok_or("no such launch")?.to_string();
        if !text.contains(play) {
            return Err("Only the installed game's replays can be watched with an older version.".into());
        }
        *out.pointer_mut(part).ok_or("no such launch")? = serde_json::from_str(&text.replace(play, &format!("{{project}}/releases/watch/{}/", build))).map_err(|e| e.to_string())?;
    }
    // (a saved game goes on with the player's own settings)
    if let Some(args) = out.pointer_mut("/launch/replay/args").and_then(Value::as_array_mut).filter(|_| kind == "replay") {
        for a in ["--prefs", "{project}/releases/watch/Game.prefs", "--import-prefs", "none"] {
            args.push(json!(a));
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};

    fn build_at(dir: &Path, build: &str) {
        fs::create_dir_all(dir.join("build-ui")).unwrap();
        for f in ["build-ui/moho64ui.exe", "build-ui/dxcompiler.dll", "init_play.lua"] {
            fs::write(dir.join(f), "x").unwrap();
        }
        fs::write(dir.join("VERSION.json"), format!("{{ \"build\": \"{}\" }}", build)).unwrap();
    }

    #[test]
    fn names_that_may_stand_in_a_path() {
        for good in ["ui-95", "ui-100", "2.0_b"] { assert!(build_ok(good), "{}", good); }
        for bad in ["", "..", "a..b", ".x", "a/b", "a\\b", "c:x", "ui 95", "-x"] { assert!(!build_ok(bad), "{}", bad); }
    }

    #[test]
    fn only_signed_builds_are_offered() {
        let key = SigningKey::from_bytes(&[7u8; 32]);
        let public = sc64_online::api::hex(&key.verifying_key().to_bytes());
        let sha = "ab".repeat(32);
        let e = |v: &str| json!({ "version": v, "file": format!("sc64-game-{}.zip", v), "sha256": sha, "bytes": 9,
                                  "sig": sc64_online::api::hex(&key.sign(update::statement("game", v, &sha, 9).as_bytes()).to_bytes()) });
        let m = json!({ "game": e("ui-97"), "games_before": [e("ui-96"), e("ui-95")] });
        assert_eq!(entry_of(&m, "ui-95", &public).unwrap().unwrap().file, "sc64-game-ui-95.zip");
        assert_eq!(entry_of(&m, "ui-97", &public).unwrap().unwrap().version, "ui-97");
        assert!(entry_of(&m, "ui-94", &public).unwrap().is_none());
        assert!(entry_of(&json!({ "game": e("ui-97") }), "ui-95", &public).unwrap().is_none(), "a list without older builds");
        // another build's signature under this name
        let mut lie = e("ui-96");
        lie["version"] = json!("ui-95");
        assert!(entry_of(&json!({ "games_before": [lie] }), "ui-95", &public).is_err());
    }

    #[test]
    fn a_replay_starts_its_own_version_only() {
        let root = std::env::temp_dir().join(format!("sc64-oldgame-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let m: Value = serde_json::from_str(include_str!("../../engines/fa-remaster-fork.json")).unwrap();
        assert!(manifest_for(&root, &m, "ui-95", "replay").is_err(), "not here");
        build_at(&folder(&root, "ui-95"), "ui-95");
        let o = manifest_for(&root, &m, "ui-95", "replay").unwrap();
        assert_eq!(o["exe"], "{project}/releases/watch/ui-95/build-ui/moho64ui.exe");
        let args = o["launch"]["replay"].to_string();
        assert!(args.contains("releases/watch/ui-95/init_play.lua") && args.contains("releases/watch/Game.prefs") && !args.contains("releases/play/"), "{}", args);
        assert_eq!(o["launch"]["online"], m["launch"]["online"], "nothing else changed");
        // a folder whose build is another, or that lost its program, is not used
        build_at(&folder(&root, "ui-94"), "ui-93");
        assert!(manifest_for(&root, &m, "ui-94", "replay").is_err());
        fs::remove_file(folder(&root, "ui-95").join("build-ui/moho64ui.exe")).unwrap();
        assert!(manifest_for(&root, &m, "ui-95", "replay").is_err());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn the_last_ones_used_are_kept() {
        let root = std::env::temp_dir().join(format!("sc64-oldgame-tidy-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        for (i, b) in ["ui-90", "ui-91", "ui-92", "ui-93", "ui-94"].iter().enumerate() {
            build_at(&folder(&root, b), b);
            fs::write(folder(&root, b).join(USED), "x").unwrap();
            fs::File::options().write(true).open(folder(&root, b).join(USED)).unwrap()
                .set_modified(SystemTime::now() - std::time::Duration::from_secs(1000 - 100 * i as u64)).unwrap();
        }
        fs::create_dir_all(watch_dir(&root).join("my things")).unwrap();
        tidy(&root, "ui-90");
        let there = |b: &str| folder(&root, b).is_dir();
        assert_eq!((there("ui-90"), there("ui-91"), there("ui-92"), there("ui-93"), there("ui-94")), (true, false, false, true, true));
        assert!(watch_dir(&root).join("my things").is_dir(), "a folder that is no build stays");
        let _ = fs::remove_dir_all(&root);
    }

    // The real thing, by hand: SC64_OLDGAME_ROOT a scratch copy (launcher/online.json, releases/play/VERSION.json of another
    // build), SC64_OLDGAME_REPLAY a replay of the newest build: fetched from the live server, checked, put in place, planned.
    #[test]
    #[ignore]
    fn real_fetch() {
        let root = PathBuf::from(std::env::var_os("SC64_OLDGAME_ROOT").unwrap());
        let file = PathBuf::from(std::env::var_os("SC64_OLDGAME_REPLAY").unwrap());
        let online = Online::default();
        println!("asked: {}", replay_game_now(&root, &online, &file, false).unwrap());
        let t = std::time::Instant::now();
        let got = replay_game_now(&root, &online, &file, true).unwrap();
        println!("fetched: {} in {:.1} s", got, t.elapsed().as_secs_f32());
        assert_eq!(got["ready"], true);
        let t = std::time::Instant::now();
        println!("again: {} in {:.1} s", replay_game_now(&root, &online, &file, true).unwrap(), t.elapsed().as_secs_f32());
        let m: Value = serde_json::from_str(include_str!("../../engines/fa-remaster-fork.json")).unwrap();
        println!("exe: {}", manifest_for(&root, &m, got["build"].as_str().unwrap(), "replay").unwrap()["exe"]);
    }
}
