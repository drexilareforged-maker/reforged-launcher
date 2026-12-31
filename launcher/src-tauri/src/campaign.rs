// The campaign page's program side (r110-profile, 2026-12-30). The page is ui/campaign.js; the server's side is server/src/campaign.rs (the boards
// for missions by time). The game says one line at a mission's end (ui/data/reforged/campaign_result.lua), in its log:
//   Reforged campaign result: mission=X1CA_001 difficulty=2 seconds=1834 won=1 primary=1 secondary=0|1|none loaded=0 cheats=0 mods=0 players=1 faction=uef replay=0
// Made as survival.rs is, with one difference: one start of the game can hold several missions (Continue goes on to the next one, Restart plays one
// again), so every result line of a log is a run of its own, and each finds its own replay by what the replay says of itself (the mission, the
// difficulty, long enough).
//   campaign_launched   the page started the campaign or a saved game: kept in launcher/state/campaign.json (the log, the time)
//   campaign_state      looks at those games: one that has ended has its log read; a mission that counts gets its replay copied beside
//                       (launcher/cache/campaign/<id>.SCFAReplay), so it can be sent whenever the player wants
//   campaign_send       a run and its replay to the server (POST /api/v1/campaign/results)
//   campaign_forget     a run taken out of the list
//   campaign_get        a board, or the player's own times; a server without them answers { ok: false, unavailable: true }
//   campaign_remove     an administrator takes a run off the boards
//   campaign_replay_get a run's replay fetched into the game's replays folder (camp-<id>.SCFAReplay), for the replay viewer
use crate::extras::q;
use crate::online::{api, game_version_pub, online_engine, ok, root_of, signed_call, token};
use crate::survival::{replays_dir, route_missing};
use crate::{fail, own_game_running, str_of, App};
use serde_json::{json, Value};
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// The runs kept (the newest)
const KEEP: usize = 30;
/// A game just started is not yet in the list of programs running: it counts as running for this long
const STARTING_MS: u64 = 20_000;
const MARK: &str = "Reforged campaign result: ";

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

fn state_file(root: &Path) -> PathBuf {
    root.join("launcher").join("state").join("campaign.json")
}

fn copies_dir(root: &Path) -> PathBuf {
    root.join("launcher").join("cache").join("campaign")
}

/// { games: [{ id, log, started, build }] still to be looked at, runs: [..] newest first }
fn load(root: &Path) -> (Vec<Value>, Vec<Value>) {
    let v = fs::read_to_string(state_file(root)).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()).unwrap_or(Value::Null);
    let list = |k: &str| v[k].as_array().cloned().unwrap_or_default();
    (list("games"), list("runs"))
}

fn save(root: &Path, games: &[Value], runs: &mut Vec<Value>) {
    runs.truncate(KEEP);
    let f = state_file(root);
    if let Some(d) = f.parent() {
        let _ = fs::create_dir_all(d);
    }
    let _ = fs::write(&f, serde_json::to_string_pretty(&json!({ "games": games, "runs": runs })).unwrap_or_default());
    // (the replay copies of runs no longer kept are let go)
    if let Ok(list) = fs::read_dir(copies_dir(root)) {
        for e in list.flatten() {
            let stem = e.path().file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            if !runs.iter().any(|r| str_of(r, "id") == stem) {
                let _ = fs::remove_file(e.path());
            }
        }
    }
}

/// One result line as { mission, difficulty, seconds, won, primary, secondary: true|false|null, loaded, cheats, mods, players, faction }; None: no
/// such line, a damaged one, or a replay's being watched
fn parse_line(line: &str) -> Option<Value> {
    let rest = &line[line.find(MARK)? + MARK.len()..];
    let (mut out, mut have) = (json!({ "secondary": null, "faction": "" }), 0);
    for part in rest.split_whitespace() {
        let Some((k, v)) = part.split_once('=') else { continue };
        match k {
            "mission" => {
                if v.len() > 16 || !v.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
                    return None;
                }
                out[k] = json!(v);
                have += 1;
            }
            "difficulty" | "seconds" | "mods" | "players" => {
                out[k] = json!(v.parse::<i64>().ok()?);
                have += 1;
            }
            "won" | "primary" | "loaded" | "cheats" => {
                out[k] = json!(v == "1");
                have += 1;
            }
            "secondary" if v != "none" => out[k] = json!(v == "1"),
            "faction" => out[k] = json!(v),
            "replay" if v != "0" => return None,
            _ => {}
        }
    }
    (have == 9).then_some(out)
}

/// Every mission's result in a game's log, in their order (a long log is read line by line, not held)
fn results_of(log: &Path) -> Vec<Value> {
    let Ok(f) = fs::File::open(log) else { return Vec::new() };
    let (mut r, mut buf, mut out) = (BufReader::new(f), Vec::new(), Vec::new());
    while r.read_until(b'\n', &mut buf).map(|n| n > 0).unwrap_or(false) {
        out.extend(parse_line(&String::from_utf8_lossy(&buf)));
        buf.clear();
    }
    out
}

/// Why a result is not for the boards ("": it is)
fn why_not(r: &Value) -> &'static str {
    let yes = |k: &str| r[k].as_bool().unwrap_or(false);
    if !yes("won") {
        "lost"
    } else if !yes("primary") {
        "objectives"
    } else if r["players"].as_i64() != Some(1) {
        "players"
    } else if yes("cheats") {
        "cheats"
    } else if r["mods"].as_i64() != Some(0) {
        "mods"
    } else {
        ""
    }
}

/// A replay file's (mission, difficulty, seconds), when it is a campaign mission's
fn replay_facts(file: &Path) -> Option<(String, i64, i64)> {
    let b = fs::read(file).ok()?;
    let h = sc64_replay::header(&b).ok()?;
    let d = &h.scenario["Options"]["Difficulty"];
    let d = d.as_f64().or_else(|| d.as_str().and_then(|s| s.trim().parse().ok()))? as i64;
    Some((sc64_replay::map_folder(&h.map).to_ascii_uppercase(), d, sc64_replay::stream(&b, h.stream_offset).beats as i64 / 10))
}

/// The replays written since `started` (ms) in the replays folder and its profiles' folders: LastGame, and Game_<time> once a next game has moved it
fn replays_since(dir: &Path, started: u64) -> Vec<PathBuf> {
    let since = started.saturating_sub(2000);
    let mut dirs = vec![dir.to_path_buf()];
    let mut out = Vec::new();
    dirs.extend(fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir()));
    for p in dirs.iter().filter_map(|d| fs::read_dir(d).ok()).flatten().flatten().map(|e| e.path()) {
        let name = p.file_name().map(|n| n.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
        let fetched = ["vault-", "live-", "rsurv-", "rejoin-", "camp-"].iter().any(|x| name.starts_with(x));
        let new = fs::metadata(&p).ok().filter(|m| m.is_file()).and_then(|m| m.modified().ok()).and_then(|t| t.duration_since(UNIX_EPOCH).ok()).is_some_and(|d| d.as_millis() as u64 >= since);
        if name.ends_with(".scfareplay") && !fetched && new {
            out.push(p);
        }
    }
    out
}

/// The replay of a result among `list`, by what the files say: the same mission and difficulty, and the one whose length is nearest above the time
/// (the game ends a few seconds after the mission does). Its place in the list.
fn match_replay(list: &[(PathBuf, (String, i64, i64))], r: &Value) -> Option<usize> {
    let (m, d, s) = (str_of(r, "mission"), r["difficulty"].as_i64()?, r["seconds"].as_i64()?);
    list.iter().enumerate().filter(|(_, (_, f))| f.0.eq_ignore_ascii_case(m) && f.1 == d && f.2 + 5 >= s).min_by_key(|(_, (_, f))| (f.2 - s).abs()).map(|(i, _)| i)
}

/// A game that has ended: its results as runs (newest first), each counted one with its replay copied beside
fn scan_game(root: &Path, game: &Value, replays: Option<&Path>) -> Vec<Value> {
    let results = results_of(Path::new(str_of(game, "log")));
    let started = game["started"].as_u64().unwrap_or(0);
    let mut files: Vec<(PathBuf, (String, i64, i64))> = if results.iter().any(|r| why_not(r).is_empty()) {
        replays.map(|d| replays_since(d, started)).unwrap_or_default().into_iter().filter_map(|p| replay_facts(&p).map(|f| (p, f))).collect()
    } else {
        Vec::new()
    };
    let mut out = Vec::new();
    for (k, r) in results.into_iter().enumerate() {
        let id = format!("{}-{}", str_of(game, "id"), k);
        let why = why_not(&r);
        let mut run = json!({ "id": id, "result": r, "build": game["build"], "ended": now_ms() });
        if !why.is_empty() {
            run["status"] = json!("not");
            run["why"] = json!(why);
        } else {
            let to = copies_dir(root).join(format!("{}.SCFAReplay", id));
            let copied = match_replay(&files, &run["result"]).map(|i| files.remove(i)).is_some_and(|(from, _)| fs::create_dir_all(copies_dir(root)).and_then(|_| fs::copy(&from, &to)).is_ok());
            run["status"] = json!(if copied { "result" } else { "not" });
            if copied {
                run["replay"] = json!(to.display().to_string());
            } else {
                run["why"] = json!("noreplay");
            }
        }
        out.insert(0, run);
    }
    out
}

fn with_root(app: &tauri::State<'_, App>, f: impl FnOnce(&Path) -> Value) -> Value {
    match root_of(app) {
        Ok(r) => f(&r),
        Err(e) => fail(e),
    }
}

/// The campaign, or a saved game, was started (`log`: the game's log file, from the launch's answer; `build`: an older game version that plays the save)
#[tauri::command(async)]
pub fn campaign_launched(app: tauri::State<'_, App>, log: String, build: Option<String>) -> Value {
    with_root(&app, |root| {
        let (mut games, mut runs) = load(root);
        let t = now_ms();
        games.push(json!({ "id": t.to_string(), "log": log, "started": t, "build": build.filter(|b| !b.is_empty()).unwrap_or_else(|| game_version_pub(root)) }));
        save(root, &games, &mut runs);
        json!({ "ok": true })
    })
}

/// { running, waiting: games not looked at yet, runs: newest first, new: how many runs came with this look }
#[tauri::command(async)]
pub fn campaign_state(app: tauri::State<'_, App>) -> Value {
    with_root(&app, |root| {
        let (games, mut runs) = load(root);
        let running = own_game_running(root).is_some();
        let now = now_ms();
        let (wait, ended): (Vec<Value>, Vec<Value>) = games.into_iter().partition(|g| running || now.saturating_sub(g["started"].as_u64().unwrap_or(0)) < STARTING_MS);
        let mut new = 0;
        if !ended.is_empty() {
            let dir = replays_dir(root).ok();
            for g in &ended {
                let found = scan_game(root, g, dir.as_deref());
                new += found.len();
                runs.splice(0..0, found);
            }
            save(root, &wait, &mut runs);
        }
        json!({ "ok": true, "running": running, "waiting": wait.len(), "new": new, "runs": runs })
    })
}

#[tauri::command(async)]
pub fn campaign_forget(app: tauri::State<'_, App>, id: String) -> Value {
    with_root(&app, |root| {
        let (games, mut runs) = load(root);
        runs.retain(|r| str_of(r, "id") != id);
        save(root, &games, &mut runs);
        json!({ "ok": true })
    })
}

fn send_path(run: &Value) -> String {
    let r = &run["result"];
    let secondary = r["secondary"].as_bool().map(|b| if b { "1" } else { "0" }).unwrap_or("none");
    format!(
        "/api/v1/campaign/results?mission={}&difficulty={}&seconds={}&secondary={}&loaded={}&faction={}&build={}",
        q(str_of(r, "mission")), r["difficulty"].as_i64().unwrap_or(0), r["seconds"].as_i64().unwrap_or(0), secondary, r["loaded"].as_bool().unwrap_or(false) as u8,
        q(str_of(r, "faction")), q(str_of(run, "build"))
    )
}

/// A run sent with its replay. The server's answer is kept in the run; its refusal too, as it came (the run is closed); a failed connection
/// leaves it to send again.
#[tauri::command(async)]
pub fn campaign_send(app: tauri::State<'_, App>, id: String) -> Value {
    with_root(&app, |root| {
        let (games, mut runs) = load(root);
        let Some(k) = runs.iter().position(|r| str_of(r, "id") == id) else { return fail("That run isn't in the list any more.") };
        if !["result", "failed"].contains(&str_of(&runs[k], "status")) || runs[k]["final"].as_bool().unwrap_or(false) {
            return fail("That run can't be sent.");
        }
        let bytes = match fs::read(str_of(&runs[k], "replay")) {
            Ok(b) => b,
            Err(e) => return fail(format!("The run's replay file couldn't be read: {}", e)),
        };
        let path = send_path(&runs[k]);
        match (|| -> Result<Value, String> { api(root)?.post_bytes(&path, &token(root)?, &bytes) })() {
            Ok(answer) => {
                runs[k]["status"] = json!("sent");
                runs[k]["answer"] = answer.clone();
                runs[k]["error"] = Value::Null;
                save(root, &games, &mut runs);
                ok(Ok(json!({ "answer": answer })))
            }
            Err(e) => {
                let again = sc64_online::api::code_of(&e).is_some() || e.to_lowercase().contains("sign in") || e.contains("try again later") || route_missing(&e);
                runs[k]["status"] = json!("failed");
                runs[k]["error"] = json!(if route_missing(&e) { "This server has no campaign boards yet." } else { e.as_str() });
                runs[k]["final"] = json!(!again);
                save(root, &games, &mut runs);
                fail(crate::online::online_err(e))
            }
        }
    })
}

/// what: "me", or "board" with mission ("X1CA_001".. or "sum"), difficulty 1 to 3 and scope "today", "month" or "all"
#[tauri::command(async)]
pub fn campaign_get(app: tauri::State<'_, App>, what: String, mission: Option<String>, difficulty: Option<i64>, scope: Option<String>) -> Value {
    with_root(&app, |root| {
        let path = match what.as_str() {
            "me" => "/api/v1/campaign/me".to_string(),
            "board" => format!(
                "/api/v1/campaign/board?mission={}&difficulty={}&scope={}&limit=100",
                q(mission.as_deref().unwrap_or("sum")), difficulty.unwrap_or(2), q(scope.as_deref().unwrap_or("all"))
            ),
            _ => return fail("Not something this tab asks for."),
        };
        match signed_call(root, "GET", &path, None) {
            Ok(v) => ok(Ok(v)),
            Err(e) if route_missing(&e) => json!({ "ok": false, "unavailable": true, "error": "This server has no campaign boards yet." }),
            Err(e) => fail(e),
        }
    })
}

/// An administrator takes a run off the boards (the server refuses anyone else)
#[tauri::command(async)]
pub fn campaign_remove(app: tauri::State<'_, App>, run: i64) -> Value {
    with_root(&app, |root| ok(signed_call(root, "POST", "/api/v1/campaign/admin/verify", Some(&json!({ "run": run, "outcome": "remove" })))))
}

/// A run's replay fetched into the game's replays folder, for the replay viewer: { file, engine }
#[tauri::command(async)]
pub fn campaign_replay_get(app: tauri::State<'_, App>, id: i64, engine: String) -> Value {
    with_root(&app, |root| {
        ok((|| {
            let m = online_engine(root, &engine)?;
            let to = replays_dir(root)?.join(format!("camp-{}.SCFAReplay", id));
            api(root)?.download(&format!("/api/v1/campaign/runs/{}/replay", id), Some(&token(root)?), &to, &mut |_, _| {}).map_err(crate::online::online_err)?;
            Ok(json!({ "file": to.display().to_string(), "engine": str_of(&m, "id") }))
        })())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const LINE: &str = "info: Reforged campaign result: mission=X1CA_002 difficulty=2 seconds=72 won=1 primary=1 secondary=0 loaded=0 cheats=0 mods=0 players=1 faction=uef replay=0\tnil\tnil";

    #[test]
    fn a_missions_line_is_read() {
        let r = parse_line(LINE).unwrap();
        assert_eq!((str_of(&r, "mission"), r["difficulty"].as_i64(), r["seconds"].as_i64(), r["secondary"].as_bool(), str_of(&r, "faction")), ("X1CA_002", Some(2), Some(72), Some(false), "uef"));
        assert_eq!(why_not(&r), "");
        assert!(parse_line(&LINE.replace("replay=0", "replay=1")).is_none(), "a replay being watched");
        assert!(parse_line(&LINE.replace("seconds=72", "seconds=x")).is_none());
        assert!(parse_line(&LINE.replace(" players=1", "")).is_none(), "a damaged line");
        assert!(parse_line(&LINE.replace("X1CA_002", "../x")).is_none());
        assert!(parse_line("info: something else").is_none());
        assert!(parse_line(&LINE.replace("secondary=0", "secondary=none")).unwrap()["secondary"].is_null());
        for (from, to, why) in [("won=1", "won=0", "lost"), ("primary=1", "primary=0", "objectives"), ("cheats=0", "cheats=1", "cheats"), ("mods=0", "mods=2", "mods"), ("players=1", "players=2", "players")] {
            assert_eq!(why_not(&parse_line(&LINE.replace(from, to)).unwrap()), why);
        }
        assert_eq!(why_not(&parse_line(&LINE.replace("loaded=0", "loaded=1")).unwrap()), "", "a save counts");
    }

    #[test]
    fn each_result_finds_its_own_replay() {
        let f = |n: &str, m: &str, d: i64, s: i64| (PathBuf::from(n), (m.to_string(), d, s));
        let list = [f("a", "X1CA_001", 2, 1510), f("b", "X1CA_001", 2, 900), f("c", "X1CA_002", 2, 905), f("d", "X1CA_001", 3, 905)];
        let r = |m: &str, d: i64, s: i64| json!({ "mission": m, "difficulty": d, "seconds": s });
        assert_eq!(match_replay(&list, &r("X1CA_001", 2, 890)), Some(1), "the nearest, not the longer one");
        assert_eq!(match_replay(&list, &r("X1CA_001", 2, 1500)), Some(0));
        assert_eq!(match_replay(&list, &r("X1CA_001", 3, 900)), Some(3));
        assert_eq!(match_replay(&list, &r("X1CA_001", 2, 1600)), None, "none is long enough");
        assert_eq!(match_replay(&list, &r("X1CA_004", 2, 10)), None);
    }

    #[test]
    fn a_game_with_several_missions_gives_a_run_each() {
        let root = std::env::temp_dir().join(format!("sc64-campaign-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("replays").join("Tester")).unwrap();
        let log = root.join("game.log");
        fs::write(&log, format!("start\n{}\nmore \u{fffd}\n{}\n", LINE.replace("won=1 primary=1", "won=0 primary=0"), LINE)).unwrap();
        let game = json!({ "id": "7", "log": log.display().to_string(), "started": 1000u64, "build": "ui-111" });
        let runs = scan_game(&root, &game, Some(&root.join("replays")));
        let said: Vec<_> = runs.iter().map(|r| (str_of(r, "id"), str_of(r, "status"), str_of(r, "why"))).collect();
        assert_eq!(said, [("7-1", "not", "noreplay"), ("7-0", "not", "lost")], "newest first; one without its replay can't be sent");
        // kept, and a copy whose run is gone is let go
        fs::create_dir_all(copies_dir(&root)).unwrap();
        fs::write(copies_dir(&root).join("7-1.SCFAReplay"), b"x").unwrap();
        fs::write(copies_dir(&root).join("6-0.SCFAReplay"), b"x").unwrap();
        save(&root, &[], &mut runs.clone());
        assert_eq!(load(&root).1.len(), 2);
        assert!(copies_dir(&root).join("7-1.SCFAReplay").exists() && !copies_dir(&root).join("6-0.SCFAReplay").exists());
        assert_eq!(send_path(&runs[0]), "/api/v1/campaign/results?mission=X1CA_002&difficulty=2&seconds=72&secondary=0&loaded=0&faction=uef&build=ui-111");
        let _ = fs::remove_dir_all(&root);
    }

    /// A real mission's replay and log, when SC64_CAMPAIGN_RUN names a test game's folder (its game/out.log and game/replays)
    #[test]
    #[ignore]
    fn a_real_game() {
        let dir = PathBuf::from(std::env::var("SC64_CAMPAIGN_RUN").unwrap()).join("game");
        let root = std::env::temp_dir().join(format!("sc64-campaign-real-{}", std::process::id()));
        let game = json!({ "id": "1", "log": dir.join("out.log").display().to_string(), "started": 1000u64, "build": "ui-111" });
        let runs = scan_game(&root, &game, Some(&dir.join("replays")));
        println!("{}", serde_json::to_string_pretty(&runs).unwrap());
        assert_eq!(str_of(&runs[0], "status"), "result");
        assert!(Path::new(str_of(&runs[0], "replay")).is_file());
        let _ = fs::remove_dir_all(&root);
    }
}
