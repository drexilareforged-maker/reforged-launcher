// The Reforged Survival tab's program side (launcher 0.23.0, builder rsurv1, 2026-12-20). The page is ui/survival.js; the server's side is
// server 0.8.0 (server/src/survival.rs). The game side is the mode itself (ui/data/reforged/rsurv_mode.lua): it logs one line at the end of a
// run, "Reforged Survival result: rounds=N round=N seconds=N score=N mode=ranked|easy|hard seed=N", and the game writes every game as
// replays/<profile>/LastGame.SCFAReplay.
//
// The wave tables (2026-12-30, game build ui-110): 1 = the waves as they were to ui-109, 2 = the running clock. The server says which one a week
// is played on; this launcher tells it that it knows both (`tables=2`), sends the table of a run with its result (`table=N`, the word at the end
// of the result line; none: 1), and gives the game's own lobby the week's table with its seed.
//
// What this file does:
//   survival_get       the server's seed, boards and the player's own results (GET /api/v1/survival/...); an old server (0.7.x) has
//                      no such route: its "the server answered 404" is turned into { ok: false, unavailable: true }, so the page says
//                      "not available yet" and nothing else breaks
//   survival_launched  the page started a game: kept in launcher/state/survival.json (mode, seed, week, the game's log, the time)
//   survival_state     looks at the games started from the tab: one that has ended (no game of this copy runs) has its log read for the
//                      result line; a Ranked result gets the game's own replay copied beside (launcher/cache/survival/<id>.SCFAReplay),
//                      so a result that could not be sent can be sent again, whatever the game does to LastGame meanwhile
//   survival_send      a Ranked result and its replay to the server (POST /api/v1/survival/results); the answer or the server's refusal
//                      kept as it came; a failed connection keeps it to send again
//   survival_forget    a record taken out of the list
//   survival_replay_get  a kept run's replay fetched into the game's replays folder (rsurv-<id>.SCFAReplay), for the replay viewer
use crate::extras::q;
use crate::online::{api, game_version_pub, online_engine, ok, root_of, signed_call, token};
use crate::{fail, fill, own_game_running, str_of, App, Base};
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// The records kept (the newest)
const KEEP: usize = 30;
/// The first game build that knows the wave tables
const TABLES_SINCE: u32 = 110;
/// A game just started is not yet in the list of programs running: it counts as running for this long
const STARTING_MS: u64 = 20_000;
/// The tail of a game's log read for the result (the line comes at the end of a run)
const LOG_TAIL: u64 = 6 << 20;

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

fn state_file(root: &Path) -> PathBuf {
    root.join("launcher").join("state").join("survival.json")
}

fn copies_dir(root: &Path) -> PathBuf {
    root.join("launcher").join("cache").join("survival")
}

fn load(root: &Path) -> Vec<Value> {
    fs::read_to_string(state_file(root)).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()).and_then(|v| v["runs"].as_array().cloned()).unwrap_or_default()
}

fn save(root: &Path, runs: &[Value]) {
    let f = state_file(root);
    if let Some(d) = f.parent() {
        let _ = fs::create_dir_all(d);
    }
    let _ = fs::write(&f, serde_json::to_string_pretty(&json!({ "runs": runs })).unwrap_or_default());
    // (the replay copies of records no longer kept are let go)
    if let Ok(list) = fs::read_dir(copies_dir(root)) {
        for e in list.flatten() {
            let stem = e.path().file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            if !runs.iter().any(|r| str_of(r, "id") == stem) {
                let _ = fs::remove_file(e.path());
            }
        }
    }
}

/// The last result line of a game's log: { rounds, round, seconds, score, mode, seed, table, ended? } (seed "" when the game had none; ended "dead" or "quit";
/// table 1 when the line names none: a game before ui-110)
pub(crate) fn parse_result(log: &str) -> Option<Value> {
    let line = log.lines().rev().find(|l| l.contains("Reforged Survival result: rounds="))?;
    let rest = &line[line.find("Reforged Survival result: ")? + "Reforged Survival result: ".len()..];
    let mut out = json!({ "mode": "ranked", "seed": "", "table": 1 });
    let mut have = 0;
    for part in rest.split_whitespace() {
        let Some((k, v)) = part.split_once('=') else { continue };
        match k {
            "rounds" | "round" | "seconds" | "score" => {
                out[k] = json!(v.parse::<i64>().ok()?);
                have += 1;
            }
            "mode" => out["mode"] = json!(v),
            "seed" => out["seed"] = json!(v),
            "table" => out["table"] = json!(v.parse::<i64>().ok()?),
            "ended" => out["ended"] = json!(v), // ("dead", or "quit": the game ended with the commander alive; the rounds cleared so far)
            _ => {}
        }
    }
    (have == 4).then_some(out)
}

/// The end of a file, as text (a log is long; the result is in its last part)
fn tail_of(path: &Path, max: u64) -> Option<String> {
    use std::io::{Read, Seek, SeekFrom};
    let mut f = fs::File::open(path).ok()?;
    let len = f.metadata().ok()?.len();
    f.seek(SeekFrom::Start(len.saturating_sub(max))).ok()?;
    let mut bytes = Vec::new();
    f.read_to_end(&mut bytes).ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

/// The replay of the game that began at `started` (ms): the newest *.SCFAReplay in the replays folder or in a profile's folder in
/// it, written to after the game began. (LastGame while it is the last game; Game_<time> once the next game has moved it.)
pub(crate) fn newest_replay(dir: &Path, started_ms: u64) -> Option<PathBuf> {
    let since = started_ms.saturating_sub(2000);
    let mut best: Option<(u64, PathBuf)> = None;
    let mut look = |p: &Path| {
        let ok_ext = p.extension().map(|e| e.eq_ignore_ascii_case("SCFAReplay")).unwrap_or(false);
        let name = p.file_name().map(|n| n.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
        // (not one fetched from the server)
        if !ok_ext || name.starts_with("vault-") || name.starts_with("live-") || name.starts_with("rsurv-") || name.starts_with("camp-") || name.starts_with("rejoin-") {
            return;
        }
        let Some(t) = fs::metadata(p).ok().filter(|m| m.is_file()).and_then(|m| m.modified().ok()).and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map(|d| d.as_millis() as u64) else { return };
        if t >= since && best.as_ref().map(|b| t > b.0).unwrap_or(true) {
            best = Some((t, p.to_path_buf()));
        }
    };
    if let Ok(list) = fs::read_dir(dir) {
        for e in list.flatten() {
            let p = e.path();
            if p.is_dir() {
                if let Ok(inner) = fs::read_dir(&p) {
                    for f in inner.flatten() {
                        look(&f.path());
                    }
                }
            } else {
                look(&p);
            }
        }
    }
    best.map(|b| b.1)
}

pub(crate) fn replays_dir(root: &Path) -> Result<PathBuf, String> {
    let m = online_engine(root, "fa-remaster-fork")?;
    let dir = fill(str_of(m.get("replays").ok_or("That engine keeps no replays.")?, "dir"), &Base::light(root).vars())?;
    Ok(PathBuf::from(dir))
}

/// One record looked at: a game that has ended gets its result and replay. `running`: a game of this copy is running now.
/// Returns whether the record changed.
fn scan_one(rec: &mut Value, root: &Path, running: bool, now: u64) -> bool {
    if str_of(rec, "status") != "playing" {
        return false;
    }
    let started = rec["started"].as_u64().unwrap_or(0);
    if running || now.saturating_sub(started) < STARTING_MS {
        return false;
    }
    let log = tail_of(Path::new(str_of(rec, "log")), LOG_TAIL).unwrap_or_default();
    let Some(result) = parse_result(&log) else {
        rec["status"] = json!("nores");
        return true;
    };
    rec["result"] = result;
    if str_of(rec, "mode") != "ranked" {
        rec["status"] = json!("done");
        return true;
    }
    // (Ranked: its replay kept beside, for the sending and for sending again)
    let copy = replays_dir(root).ok().and_then(|d| newest_replay(&d, started)).and_then(|from| {
        let to = copies_dir(root).join(format!("{}.SCFAReplay", str_of(rec, "id")));
        fs::create_dir_all(to.parent()?).ok()?;
        fs::copy(&from, &to).ok()?;
        Some(to)
    });
    match copy {
        Some(to) => {
            rec["replay"] = json!(to.display().to_string());
            rec["status"] = json!("result");
        }
        None => {
            rec["status"] = json!("failed");
            rec["error"] = json!("The game's replay file wasn't found, so the result can't be sent.");
            rec["final"] = json!(true);
        }
    }
    true
}

/// A server that has no such route (older than 0.8.0) answers 404 with no reason of its own
pub(crate) fn route_missing(e: &str) -> bool {
    e.contains("the server answered 404")
}

fn get(root: &Path, path: &str) -> Value {
    match signed_call(root, "GET", path, None) {
        Ok(v) => ok(Ok(v)),
        Err(e) if route_missing(&e) => json!({ "ok": false, "unavailable": true, "error": "This server has no Reforged Survival boards yet." }),
        Err(e) => fail(e),
    }
}

/// The server's address of a question; `tables=2`: this launcher knows both wave tables (without it a week on the new ones is refused with
/// "update the launcher")
fn path_of(what: &str, scope: Option<&str>, week: Option<i64>, table: Option<i64>) -> Option<String> {
    Some(match what {
        "seed" => "/api/v1/survival/seed?tables=2".to_string(),
        "me" => "/api/v1/survival/me?tables=2".to_string(),
        "board" if scope == Some("all") => match table {
            Some(t) => format!("/api/v1/survival/board?scope=all&limit=100&tables=2&table={}", t),
            None => "/api/v1/survival/board?scope=all&limit=100&tables=2".to_string(),
        },
        "board" => match week.filter(|w| *w >= 0) {
            Some(w) => format!("/api/v1/survival/board?scope=week&week={}&limit=100&tables=2", w),
            None => "/api/v1/survival/board?scope=week&limit=100&tables=2".to_string(),
        },
        _ => return None,
    })
}

/// what: "seed", "me" or "board" (scope "week" or "all"; week: a week's number or -1 for this week; table: which waves' all-time board,
/// none: this week's)
#[tauri::command(async)]
pub fn survival_get(app: tauri::State<'_, App>, what: String, scope: Option<String>, week: Option<i64>, table: Option<i64>) -> Value {
    let root = match root_of(&app) {
        Ok(r) => r,
        Err(e) => return fail(e),
    };
    let Some(path) = path_of(&what, scope.as_deref(), week, table) else { return fail("Not something this tab asks for.") };
    let answer = get(&root, &path);
    if what == "seed" {
        keep_week_seed(&root, &answer);
    }
    answer
}

// (fix-surv2, 2026-12-21) The seed the server gave for this week is kept, so that the game's own lobby ("This Week's Seed") offers exactly the
// seed Ranked plays on, not one worked out from the PC's clock: every game the launcher starts is given it as `/reforgedweekseed <week>:<seed>`
// (main.rs game_args) for as long as that week lasts. Kept when the seed is read (the tab opened, signed in). A game from ui-110 on is given
// `<week>:<seed>:<table>`; an older one reads the two-part form only and knows only the old waves, so in a week on the new ones it is told nothing.
fn week_seed_file(root: &Path) -> PathBuf {
    root.join("launcher").join("state").join("weekseed.json")
}

fn keep_week_seed(root: &Path, answer: &Value) {
    let (Some(week), Some(seed), Some(ends)) = (answer["week"].as_i64(), answer["seed"].as_i64(), answer["ends"].as_i64()) else { return };
    if answer["ok"].as_bool() != Some(true) || week < 0 || seed < 1 || ends <= 0 {
        return;
    }
    let f = week_seed_file(root);
    if let Some(d) = f.parent() {
        let _ = fs::create_dir_all(d);
    }
    let _ = fs::write(&f, serde_json::to_string(&json!({ "week": week, "seed": seed, "ends": ends, "table": answer["table"].as_i64().unwrap_or(1) })).unwrap_or_default());
}

/// The number of a game build's name ("ui-110" -> 110; 0: none in it)
fn build_no(build: &str) -> u32 {
    build.strip_prefix("ui-").map(|r| r.chars().take_while(char::is_ascii_digit).collect::<String>()).and_then(|n| n.parse().ok()).unwrap_or(0)
}

/// "<week>:<seed>[:<table>]" of the week the server's seed counts for at `now` (seconds, Unix time), or None (nothing kept, its week is over,
/// or the week is on waves that game build `game` has not got)
fn week_seed_at(root: &Path, now: i64, game: u32) -> Option<String> {
    let v: Value = serde_json::from_str(&fs::read_to_string(week_seed_file(root)).ok()?).ok()?;
    let (week, seed, ends) = (v["week"].as_i64()?, v["seed"].as_i64()?, v["ends"].as_i64()?);
    if week < 0 || !(1..=999_999_999).contains(&seed) || now >= ends {
        return None;
    }
    match v["table"].as_i64().unwrap_or(1) {
        t if game >= TABLES_SINCE => Some(format!("{}:{}:{}", week, seed, t)),
        1 => Some(format!("{}:{}", week, seed)),
        _ => None,
    }
}

/// What the game is told of this week's seed (None: nothing kept for this week)
pub(crate) fn week_seed_arg(root: &Path) -> Option<String> {
    week_seed_at(root, (now_ms() / 1000) as i64, build_no(&game_version_pub(root)))
}

/// A game was started from the tab (`log`: the game's log file, from the launch's answer)
#[tauri::command(async)]
pub fn survival_launched(app: tauri::State<'_, App>, log: String, mode: String, seed: String, week: Option<i64>, map: String) -> Value {
    let root = match root_of(&app) {
        Ok(r) => r,
        Err(e) => return fail(e),
    };
    let mut runs = load(&root);
    let t = now_ms();
    let id = format!("{}", t);
    runs.insert(0, json!({ "id": id, "mode": mode, "seed": seed, "week": week, "map": map, "log": log, "started": t, "status": "playing", "build": game_version_pub(&root) }));
    runs.truncate(KEEP);
    save(&root, &runs);
    json!({ "ok": true, "id": id })
}

/// The records, newest first, with the ended games looked at; `running`: a game of this copy runs now
#[tauri::command(async)]
pub fn survival_state(app: tauri::State<'_, App>) -> Value {
    let root = match root_of(&app) {
        Ok(r) => r,
        Err(e) => return fail(e),
    };
    let mut runs = load(&root);
    let running = own_game_running(&root).is_some();
    let now = now_ms();
    let mut changed = false;
    for r in runs.iter_mut() {
        changed |= scan_one(r, &root, running, now);
    }
    if changed {
        save(&root, &runs);
    }
    json!({ "ok": true, "running": running, "runs": runs })
}

#[tauri::command(async)]
pub fn survival_forget(app: tauri::State<'_, App>, id: String) -> Value {
    let root = match root_of(&app) {
        Ok(r) => r,
        Err(e) => return fail(e),
    };
    let mut runs = load(&root);
    runs.retain(|r| str_of(r, "id") != id);
    save(&root, &runs);
    json!({ "ok": true })
}

/// A Ranked result sent with its replay. Ok: the server's answer { id, week, replay, rank_week, rank_all, best_week, best_all }, kept
/// in the record. A refusal of the server is kept as it came (the record is closed); a failed connection leaves it to send again.
#[tauri::command(async)]
pub fn survival_send(app: tauri::State<'_, App>, id: String) -> Value {
    let root = match root_of(&app) {
        Ok(r) => r,
        Err(e) => return fail(e),
    };
    let mut runs = load(&root);
    let Some(k) = runs.iter().position(|r| str_of(r, "id") == id) else { return fail("That run isn't in the list any more.") };
    let rec = runs[k].clone();
    if str_of(&rec, "mode") != "ranked" || !["result", "failed"].contains(&str_of(&rec, "status")) || rec["final"].as_bool().unwrap_or(false) {
        return fail("That run can't be sent.");
    }
    let res = &rec["result"];
    let bytes = match fs::read(str_of(&rec, "replay")) {
        Ok(b) => b,
        Err(e) => return fail(format!("The run's replay file couldn't be read: {}", e)),
    };
    let path = format!(
        "/api/v1/survival/results?mode=ranked&seed={}&rounds={}&seconds={}&score={}&build={}&table={}",
        q(str_of(&rec, "seed")), res["rounds"].as_i64().unwrap_or(0), res["seconds"].as_i64().unwrap_or(0), res["score"].as_i64().unwrap_or(0), q(str_of(&rec, "build")),
        res["table"].as_i64().unwrap_or(1)
    );
    let sent = (|| -> Result<Value, String> { api(&root)?.post_bytes(&path, &token(&root)?, &bytes) })();
    match sent {
        Ok(answer) => {
            runs[k]["status"] = json!("sent");
            runs[k]["answer"] = answer.clone();
            runs[k]["error"] = Value::Null;
            save(&root, &runs);
            ok(Ok(json!({ "answer": answer })))
        }
        Err(e) => {
            // (the connection failed: sent again later; the server's own reason, uncoded: its word, and the record is closed, except
            // for its "try again later")
            let connection = sc64_online::api::code_of(&e).is_some() || e.contains("Sign in") || e.contains("sign in");
            let later = e.contains("try again later");
            runs[k]["status"] = json!("failed");
            runs[k]["error"] = json!(e.clone());
            runs[k]["final"] = json!(!connection && !later);
            save(&root, &runs);
            let mut v = fail(crate::online::online_err(e));
            v["final"] = runs[k]["final"].clone();
            v
        }
    }
}

/// A kept run's replay fetched into the game's replays folder, for the replay viewer: { file, engine }
#[tauri::command(async)]
pub fn survival_replay_get(app: tauri::State<'_, App>, id: i64, engine: String) -> Value {
    let root = match root_of(&app) {
        Ok(r) => r,
        Err(e) => return fail(e),
    };
    ok((|| {
        let m = online_engine(&root, &engine)?;
        let dir = PathBuf::from(fill(str_of(m.get("replays").ok_or("That engine keeps no replays.")?, "dir"), &Base::light(&root).vars())?);
        let to = dir.join(format!("rsurv-{}.SCFAReplay", id));
        api(&root)?.download(&format!("/api/v1/survival/runs/{}/replay", id), Some(&token(&root)?), &to, &mut |_, _| {}).map_err(crate::online::online_err)?;
        Ok(json!({ "file": to.display().to_string(), "engine": str_of(&m, "id") }))
    })())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("sc64-survival-{}-{}", name, std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn the_result_line_is_read_from_a_log() {
        let log = "info: something\ninfo: Reforged Survival result: rounds=3 round=4 seconds=812 score=1500 mode=ranked seed=4242424\ninfo: later\n";
        let r = parse_result(log).unwrap();
        assert_eq!((r["rounds"].as_i64(), r["round"].as_i64(), r["seconds"].as_i64(), r["score"].as_i64()), (Some(3), Some(4), Some(812), Some(1500)));
        assert_eq!((str_of(&r, "mode"), str_of(&r, "seed")), ("ranked", "4242424"));
        // (the last one counts; a seed-less line, Practice's; a damaged line is no result)
        let two = "Reforged Survival result: rounds=1 round=2 seconds=100 score=5 mode=easy seed=\nReforged Survival result: rounds=2 round=3 seconds=300 score=9 mode=hard seed=\n";
        let r = parse_result(two).unwrap();
        assert_eq!((r["rounds"].as_i64(), str_of(&r, "mode"), str_of(&r, "seed")), (Some(2), "hard", ""));
        assert!(parse_result("Reforged Survival result: rounds=x round=2 seconds=1 score=1 mode=easy seed=").is_none());
        assert!(parse_result("Reforged Survival result: rounds=1 round=2 seconds=1 mode=easy seed=").is_none());
        assert!(parse_result("nothing here").is_none());
        // (the wave table: the last word from ui-110 on; none is the old one; a damaged one is no result)
        assert_eq!(r["table"].as_i64(), Some(1));
        let new = "Reforged Survival result: rounds=3 round=4 seconds=812 score=1500 mode=ranked seed=7 ended=dead table=2";
        let r = parse_result(new).unwrap();
        assert_eq!((r["table"].as_i64(), str_of(&r, "ended")), (Some(2), "dead"));
        assert!(parse_result(&new.replace("table=2", "table=x")).is_none());
        // (a player who left, or a game that ended some other way: the mode's own line, ended=quit; the last line counts, a checkpoint's too)
        let left = "Reforged Survival result: rounds=2 round=3 seconds=408 score=1061 mode=ranked seed=7 ended=quit\nReforged Survival result: rounds=3 round=4 seconds=1344 score=1756 mode=ranked seed=7 ended=quit\n";
        let r = parse_result(left).unwrap();
        assert_eq!((r["rounds"].as_i64(), r["seconds"].as_i64(), str_of(&r, "ended")), (Some(3), Some(1344), "quit"));
        assert_eq!(str_of(&parse_result("Reforged Survival result: rounds=1 round=2 seconds=9 score=1 mode=easy seed= ended=dead").unwrap(), "ended"), "dead");
    }

    #[test]
    fn the_games_own_replay_is_found() {
        let d = scratch("replay");
        let prof = d.join("Tester");
        fs::create_dir_all(&prof).unwrap();
        fs::write(prof.join("LastGame.SCFAReplay"), b"x").unwrap();
        fs::write(d.join("vault-5.SCFAReplay"), b"y").unwrap();
        fs::write(d.join("rsurv-9.SCFAReplay"), b"z").unwrap();
        fs::write(prof.join("notes.txt"), b"w").unwrap();
        let before = now_ms().saturating_sub(60_000);
        assert_eq!(newest_replay(&d, before), Some(prof.join("LastGame.SCFAReplay")));
        // (a game that began after the file was written finds nothing)
        assert_eq!(newest_replay(&d, now_ms() + 600_000), None);
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn a_missing_route_is_told_from_a_refusal() {
        assert!(route_missing("the server answered 404"));
        assert!(!route_missing("No such replay."));
        assert!(!route_missing("RF-202|the server can't be reached: x"));
    }

    #[test]
    fn a_game_that_ended_without_a_result_is_closed() {
        let root = scratch("nores");
        let log = root.join("game.log");
        fs::write(&log, "info: moho64ui: closed in order\n").unwrap();
        let mut rec = json!({ "id": "1", "mode": "ranked", "started": 1000u64, "status": "playing", "log": log.display().to_string() });
        // (a game still running, or just started: left as it is)
        assert!(!scan_one(&mut rec, &root, true, 10_000_000));
        assert!(!scan_one(&mut rec, &root, false, 1000 + STARTING_MS - 1));
        assert!(scan_one(&mut rec, &root, false, 10_000_000));
        assert_eq!(str_of(&rec, "status"), "nores");
        // (a Practice game with a result needs no replay)
        fs::write(&log, "info: Reforged Survival result: rounds=2 round=3 seconds=500 score=7 mode=easy seed=\n").unwrap();
        let mut rec = json!({ "id": "2", "mode": "easy", "started": 1000u64, "status": "playing", "log": log.display().to_string() });
        assert!(scan_one(&mut rec, &root, false, 10_000_000));
        assert_eq!((str_of(&rec, "status"), rec["result"]["rounds"].as_i64()), ("done", Some(2)));
        // (and a record already settled is never looked at again)
        assert!(!scan_one(&mut rec, &root, false, 10_000_000));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn records_are_kept_and_their_copies_let_go() {
        let root = scratch("state");
        let a = json!({ "id": "a", "status": "sent" });
        let b = json!({ "id": "b", "status": "result" });
        save(&root, &[a.clone(), b.clone()]);
        fs::create_dir_all(copies_dir(&root)).unwrap();
        fs::write(copies_dir(&root).join("a.SCFAReplay"), b"1").unwrap();
        fs::write(copies_dir(&root).join("b.SCFAReplay"), b"2").unwrap();
        save(&root, &[b.clone()]);
        assert_eq!(load(&root).len(), 1);
        assert!(!copies_dir(&root).join("a.SCFAReplay").exists());
        assert!(copies_dir(&root).join("b.SCFAReplay").exists());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn the_servers_seed_is_kept_for_its_week_and_handed_to_the_game() {
        let root = scratch("weekseed");
        // nothing kept: nothing handed over
        assert_eq!(week_seed_at(&root, 1_000, 109), None);
        // a refused answer, or one without a seed, keeps nothing
        keep_week_seed(&root, &json!({ "ok": false, "error": "no" }));
        keep_week_seed(&root, &json!({ "ok": true, "week": 2960 }));
        assert_eq!(week_seed_at(&root, 1_000, 109), None);
        // the server's answer as it comes ({ ok, week, seed, starts, ends, now, previous_open })
        keep_week_seed(&root, &json!({ "ok": true, "week": 2960, "seed": 8123456, "starts": 1_000, "ends": 1_000 + 604_800, "now": 1_100, "previous_open": false }));
        assert_eq!(week_seed_at(&root, 1_100, 109).as_deref(), Some("2960:8123456"));
        // the last second of the week it is still that seed; at the week's end it is not (the next one is read when the tab opens)
        assert_eq!(week_seed_at(&root, 1_000 + 604_800 - 1, 109).as_deref(), Some("2960:8123456"));
        assert_eq!(week_seed_at(&root, 1_000 + 604_800, 109), None);
        // a damaged file hands over nothing
        // (a game that knows the wave tables is told the week's; a week kept without one is on the old waves)
        assert_eq!(week_seed_at(&root, 1_100, 110).as_deref(), Some("2960:8123456:1"));
        fs::write(week_seed_file(&root), r#"{ "week": 2960, "seed": 8123456, "ends": 9000 }"#).unwrap();
        assert_eq!(week_seed_at(&root, 1_100, 110).as_deref(), Some("2960:8123456:1"));
        // (a week on the new waves: an older game is told nothing, it would play the seed on the old ones)
        keep_week_seed(&root, &json!({ "ok": true, "week": 2961, "seed": 7123456, "ends": 9_000, "table": 2, "min_build": 110 }));
        assert_eq!(week_seed_at(&root, 1_100, 110).as_deref(), Some("2961:7123456:2"));
        assert_eq!(week_seed_at(&root, 1_100, 109), None);
        assert_eq!((build_no("ui-110"), build_no("ui-109b"), build_no("?"), build_no("")), (110, 109, 0, 0));
        // (the questions: this launcher always says that it knows both tables)
        assert_eq!(path_of("board", Some("all"), None, Some(1)).as_deref(), Some("/api/v1/survival/board?scope=all&limit=100&tables=2&table=1"));
        assert_eq!(path_of("board", Some("week"), Some(-1), None).as_deref(), Some("/api/v1/survival/board?scope=week&limit=100&tables=2"));
        assert!(["seed", "me", "board"].iter().all(|w| path_of(w, None, None, None).unwrap().contains("tables=2")));
        assert_eq!(path_of("x", None, None, None), None);
        fs::write(week_seed_file(&root), "{ not json").unwrap();
        assert_eq!(week_seed_at(&root, 1_100, 109), None);
        let _ = fs::remove_dir_all(&root);
    }
}
