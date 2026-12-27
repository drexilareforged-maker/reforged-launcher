// [unitdb] (2026-12-27, launcher 0.23.13; TODO 89, a player's wish: "every unit with its current values, to look things up outside a
// game") The numbers behind the Unit database page. They are the player's own game's: the installed game is started twice, without a window
// and at below normal priority, once with Reforged's rules and once with Vanilla's, runs lua/unit_table.lua as its first act and ends (1.5
// and 2.7 s measured here with ui-98, Ryzen 7 7700X). Its log holds one JSON line a unit. What came is kept in
// <cache>/unitdb/table.json as long as the game program, the game's units.scd and the script stay the same. Nothing of the game is shipped
// with the launcher and nothing leaves the PC; its preferences, its log and its session are files of their own in <cache>/unitdb.
use serde_json::{json, Value};
use std::collections::hash_map::DefaultHasher;
use std::fs;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const SCRIPT: &str = include_str!("lua/unit_table.lua");
const LIMIT: Duration = Duration::from_secs(120);
const MAX_LOG: u64 = 32 << 20;
#[cfg(windows)]
const BELOW_NORMAL: u32 = 0x0000_4000;
// (a small map every copy of the game has: the first of these that is there)
const MAPS: [&str; 5] = ["SCMP_037", "SCMP_016", "SCMP_013", "SCMP_009", "SCMP_001"];

pub struct Game {
    pub program: PathBuf,
    pub init: String,
    pub cwd: PathBuf,
    pub env: Vec<(String, String)>,
    pub folder: PathBuf, // the player's Forged Alliance
}

fn session(mode: &str, map: &str) -> String {
    format!(
        "GameConfig = {{\n  GameMods = {{ }},\n  GameOptions = {{ CheatsEnabled = 'false', CivilianAlliance = 'enemy', FogOfWar = 'explored', GameSpeed = 'normal', NoRushOption = 'Off', PrebuiltUnits = 'Off', ReforgedMode = '{mode}',\n    ScenarioFile = '/maps/{map}/{map}_scenario.lua', TeamLock = 'locked', TeamSpawn = 'fixed', Timeouts = '-1', UnitCap = '250', Victory = 'sandbox' }},\n  Observers = {{ }},\n  PlayerOptions = {{\n    [1] = {{ AIPersonality = '', ArmyColor = 1, Civilian = false, Faction = 1, Human = true, OwnerID = '0', PlayerColor = 1, PlayerName = 'Player', Ready = true, StartSpot = 1, Team = 1 }},\n  }},\n}}\n"
    )
}

/// The units in a log of lua/unit_table.lua: every one of them, or why not
pub fn read_log(text: &str) -> Result<Vec<Value>, String> {
    let mut out = Vec::new();
    let mut end = None;
    for line in text.lines() {
        let Some(i) = line.find("UNITDB ") else { continue };
        let rest = line[i + 7..].trim();
        if rest.starts_with('{') {
            let v: Value = serde_json::from_str(rest).map_err(|e| format!("a unit could not be read: {}", e))?;
            if v["id"].as_str().map_or(true, |s| s.is_empty()) {
                return Err("a unit has no name".into());
            }
            out.push(v);
        } else if let Some(n) = rest.strip_prefix("END ") {
            end = n.trim().parse::<usize>().ok();
        } else if let Some(why) = rest.strip_prefix("FAILED ") {
            return Err(why.chars().take(300).collect());
        }
    }
    match end {
        Some(n) if n == out.len() && n > 0 => Ok(out),
        Some(n) => Err(format!("{} of {} units came", out.len(), n)),
        None => Err("the game ended before the list did".into()),
    }
}

fn run(g: &Game, dir: &Path, mode: &str) -> Result<Vec<Value>, String> {
    let map = MAPS
        .iter()
        .find(|m| g.folder.join("maps").join(m).join(format!("{}_scenario.lua", m)).is_file())
        .ok_or("none of the game's own maps was found")?;
    let work = dir.join(mode);
    fs::create_dir_all(&work).map_err(|e| format!("{}: {}", work.display(), e))?;
    let (sess, script, log, prefs) = (work.join("session.lua"), work.join("unit_table.lua"), work.join("log.txt"), work.join("Game.prefs"));
    fs::write(&sess, session(mode, map)).map_err(|e| e.to_string())?;
    fs::write(&script, SCRIPT).map_err(|e| e.to_string())?;
    let _ = fs::remove_file(&log);
    let p = |x: &Path| x.display().to_string();
    let args = [
        "--init", g.init.as_str(), "--prefs", &p(&prefs), "--import-prefs", "none", "--stage", "setup", "--session", &p(&sess), "--no-world", "--no-sound", "--seed", "1",
        "--frames", "4000", "--game-lua", &p(&script), "--log", &p(&log),
    ]
    .map(str::to_string);
    let mut c = Command::new(&g.program);
    c.args(args).envs(g.env.iter().map(|(k, x)| (k.as_str(), x.as_str()))).current_dir(&g.cwd);
    c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(crate::CREATE_NO_WINDOW | BELOW_NORMAL);
    }
    let mut child = c.spawn().map_err(|e| format!("the game did not start: {}", e))?;
    let t0 = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if t0.elapsed() > LIMIT => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("the game didn't finish within {} seconds", LIMIT.as_secs()));
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(50)),
            Err(e) => return Err(e.to_string()),
        }
    }
    if fs::metadata(&log).map(|m| m.len()).unwrap_or(0) > MAX_LOG {
        return Err("the log is too big".into());
    }
    read_log(&String::from_utf8_lossy(&fs::read(&log).map_err(|_| "the game left no log")?))
}

// what the table hangs on: the program, the game's units and the script
fn key(g: &Game) -> String {
    let mut h = DefaultHasher::new();
    for f in [g.program.clone(), g.folder.join("gamedata").join("units.scd")] {
        f.display().to_string().hash(&mut h);
        if let Ok(m) = fs::metadata(&f) {
            m.len().hash(&mut h);
            m.modified().ok().hash(&mut h);
        }
    }
    SCRIPT.hash(&mut h);
    format!("{:016x}", h.finish())
}

/// The unit whose build icon the game shows for this one: its own, and for Reforged's own units an original unit's (as the game does it:
/// data/art/unit_icons.txt and app/main.cpp's support factories)
pub fn icon_of(id: &str) -> String {
    if let Some((base, _)) = id.split_once("_rf_") {
        return base.to_string();
    }
    let b = id.as_bytes();
    if b.len() == 7 && b[2] == b'b' && b[3] == b'0' && matches!(b[4], b'2' | b'3') && b[5] == b'1' && matches!(b[6], b'1'..=b'3') && matches!(&id[..3], "ueb" | "uab" | "urb" | "xsb") {
        return format!("{}0{}", &id[..5], &id[6..]);
    }
    match id {
        "ral0311" => "ual0205",
        "rel0311" => "uel0205",
        "rrl0311" => "url0205",
        "rsl0311" => "xsl0205",
        _ => id,
    }
    .to_string()
}

/// The table: the kept one, or made now
pub fn table(g: &Game, cache: &Path) -> Result<Value, String> {
    let dir = cache.join("unitdb");
    let (file, key) = (dir.join("table.json"), key(g));
    if let Some(v) = fs::read(&file).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok()) {
        if v["key"] == json!(key) {
            return Ok(v);
        }
    }
    let (r, v) = std::thread::scope(|s| {
        let a = s.spawn(|| run(g, &dir, "reforged"));
        let b = run(g, &dir, "vanilla");
        (a.join().unwrap_or_else(|_| Err("it stopped".into())), b)
    });
    let out = json!({ "key": key, "reforged": r.map_err(|e| format!("Reforged: {}", e))?, "vanilla": v.map_err(|e| format!("Vanilla: {}", e))? });
    let _ = fs::write(&file, out.to_string());
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_log_read() {
        let good = "info: x\ninfo: UNITDB {\"id\":\"uel0201\",\"hp\":300}\nwarning: y\ninfo: UNITDB {\"id\":\"ual0201\",\"lines\":[\"a \\\"b\\\"\"]}\ninfo: UNITDB END 2\n";
        let u = read_log(good).unwrap();
        assert_eq!(u.len(), 2);
        assert_eq!(u[1]["lines"][0], json!("a \"b\""));
        assert!(read_log(&good.replace("END 2", "END 3")).is_err());
        assert!(read_log("info: UNITDB {\"id\":\"uel0201\"}\n").is_err());
        assert!(read_log("info: UNITDB FAILED no such thing\n").unwrap_err().contains("no such thing"));
        assert!(read_log("info: UNITDB {\"id\":\n").is_err());
    }

    #[test]
    fn whose_icon() {
        for (id, want) in [("uab0211", "uab0201"), ("xsb0313", "xsb0303"), ("uel0301_rf_eco", "uel0301"), ("rrl0311", "url0205"), ("uel0201", "uel0201"), ("ueb0301", "ueb0301"), ("ueb1211", "ueb1211")] {
            assert_eq!(icon_of(id), want);
        }
    }

    // with the game of this PC: SC64_UNITDB_GAME=<a releases folder>, SC64_UNITDB_FA=<Forged Alliance>
    #[test]
    #[ignore]
    fn the_table_of_the_game() {
        let base = PathBuf::from(std::env::var("SC64_UNITDB_GAME").unwrap());
        let g = Game {
            program: base.join("build-ui").join("moho64ui.exe"),
            init: base.join("init_play.lua").display().to_string(),
            cwd: base.clone(),
            env: Vec::new(),
            folder: PathBuf::from(std::env::var("SC64_UNITDB_FA").unwrap()),
        };
        let cache = std::env::temp_dir().join(format!("sc64-unitdb-{}", std::process::id()));
        let t0 = Instant::now();
        let t = table(&g, &cache).unwrap();
        println!("made in {} ms: {} / {}", t0.elapsed().as_millis(), t["reforged"].as_array().unwrap().len(), t["vanilla"].as_array().unwrap().len());
        assert!(t["reforged"].as_array().unwrap().len() > 400 && t["vanilla"].as_array().unwrap().len() > 350);
        let t1 = Instant::now();
        assert_eq!(table(&g, &cache).unwrap(), t);
        println!("read again in {} ms", t1.elapsed().as_millis());
        let _ = fs::remove_dir_all(&cache);
    }
}
