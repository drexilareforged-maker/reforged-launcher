// [keypage] (2026-12-27, launcher 0.23.13) Settings > Hotkeys: the list of the game's keys, and changes to them while no game runs.
// The game knows its presets, build keys and Shift twins; this file does not. The game leaves its list in the player's profile
// (Game.prefs, ReforgedKeyTable) and carries out the changes written here (ReforgedKeyEdits) at its next start
// (ui/data/reforged/keyfile.lua). The file is read and written with keyimport.rs's own code: data only, never run; a copy first;
// through <file>.tmp, read back, renamed over it. Nothing but ReforgedKeyEdits is changed.
use crate::keyimport::{self as ki, del, get, get_idx, set_str, table_mut, Key, Table, Val};
use serde_json::{json, Value};
use std::path::Path;

const VERSION: f64 = 1.0; // of the game's list
const MAX_EDITS: usize = 500;
const MAX_LINES: usize = 4000;

fn text<'a>(t: &'a [(Key, Val)], name: &str) -> Option<&'a str> {
    match get(t, name) {
        Some(Val::Str(s)) => Some(s.as_str()),
        _ => None,
    }
}

// a list's strings, 1, 2, 3 ... until one is missing
fn strings(v: Option<&Val>) -> Vec<&str> {
    let Some(Val::Table(t)) = v else { return Vec::new() };
    let mut out = Vec::new();
    for i in 1..=t.len().min(MAX_LINES) {
        match get_idx(t, i) {
            Some(Val::Str(s)) => out.push(s.as_str()),
            _ => break,
        }
    }
    out
}

fn current(top: &[(Key, Val)]) -> usize {
    match get(top, "profile") {
        Some(Val::Table(p)) => match get(p, "current") {
            Some(Val::Num(n)) if *n >= 1.0 && *n == n.floor() => *n as usize,
            _ => 1,
        },
        _ => 1,
    }
}

fn profile(top: &[(Key, Val)]) -> Option<&Table> {
    let Some(Val::Table(p)) = get(top, "profile") else { return None };
    let Some(Val::Table(all)) = get(p, "profiles") else { return None };
    match get_idx(all, current(top)) {
        Some(Val::Table(one)) => Some(one),
        _ => None,
    }
}

fn action_ok(a: &str) -> bool {
    !a.is_empty() && a.len() <= 80 && a.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
}

/// The game's list as the page shows it; None: the game has not left one yet
fn table_json(p: &[(Key, Val)]) -> Option<Value> {
    let Some(Val::Table(t)) = get(p, "ReforgedKeyTable") else { return None };
    if !matches!(get(t, "version"), Some(Val::Num(v)) if *v == VERSION) {
        return None;
    }
    let presets: Vec<Value> = strings(get(t, "presets"))
        .iter()
        .filter_map(|s| {
            let mut f = s.splitn(3, '|');
            let (id, name) = (f.next()?, f.next()?);
            action_ok(id).then(|| json!({ "id": id, "name": name, "tip": f.next().unwrap_or("") }))
        })
        .collect();
    let list: Vec<Value> = strings(get(t, "list"))
        .iter()
        .filter_map(|s| {
            if let Some(h) = s.strip_prefix("H|") {
                return Some(json!({ "head": h }));
            }
            let mut f = s.strip_prefix("E|")?.splitn(4, '|');
            let (action, layer, keys, words) = (f.next()?, f.next()?, f.next()?, f.next()?);
            action_ok(action).then(|| json!({ "action": action, "layer": layer, "keys": keys.split_whitespace().collect::<Vec<_>>(), "text": words }))
        })
        .collect();
    Some(json!({ "preset": text(t, "preset").unwrap_or(""), "presets": presets, "list": list }))
}

fn edits_json(p: &[(Key, Val)]) -> Vec<Value> {
    let Some(Val::Table(t)) = get(p, "ReforgedKeyEdits") else { return Vec::new() };
    (1..=t.len().min(MAX_EDITS))
        .filter_map(|i| match get_idx(t, i) {
            Some(Val::Table(e)) => {
                let op = text(e, "op")?;
                let mut o = json!({ "op": op });
                for n in ["name", "action", "key"] {
                    if let Some(s) = text(e, n) {
                        o[n] = json!(s);
                    }
                }
                Some(o)
            }
            _ => None,
        })
        .collect()
}

fn bad(code: &str, detail: impl Into<String>) -> Value {
    json!({ "ok": false, "code": code, "error": detail.into() })
}

pub fn read_at(file: &Path) -> Value {
    let Ok(bytes) = std::fs::read(file) else { return json!({ "ok": true, "ready": false, "edits": [] }) };
    if bytes.len() > ki::MAX_BYTES {
        return bad("ours_bad", "too big");
    }
    let top = match ki::parse(&bytes, true) {
        Ok(t) => t,
        Err(e) => return bad("ours_bad", e),
    };
    let Some(p) = profile(&top) else { return json!({ "ok": true, "ready": false, "edits": [] }) };
    match table_json(p) {
        Some(t) => json!({ "ok": true, "ready": true, "table": t, "edits": edits_json(p) }),
        None => json!({ "ok": true, "ready": false, "edits": [] }),
    }
}

// one change of the page, checked against the game's own list
fn edit_val(e: &Value, actions: &[&str], presets: &[&str]) -> Option<Val> {
    let s = |n: &str| e[n].as_str();
    let v = |s: &str| Val::Str(s.to_string());
    let mut t: Table = Vec::new();
    let op = s("op")?;
    match op {
        "reset" => {}
        "preset" => set_str(&mut t, "name", v(s("name").filter(|n| presets.contains(n))?)),
        "bind" | "unbind" => {
            set_str(&mut t, "action", v(s("action").filter(|a| actions.contains(a))?));
            if op == "bind" {
                set_str(&mut t, "key", v(s("key").filter(|k| ki::valid_key(k))?));
            }
        }
        _ => return None,
    }
    set_str(&mut t, "op", v(op));
    Some(Val::Table(t))
}

pub fn save_at(file: &Path, edits: &[Value]) -> Value {
    if edits.len() > MAX_EDITS {
        return bad("too_many", "");
    }
    let Ok(bytes) = std::fs::read(file) else { return bad("no_ours", "") };
    let mut top = match ki::parse(&bytes, false) {
        Ok(t) => t,
        Err(e) => return bad("ours_bad", e),
    };
    let list = match profile(&top).and_then(|p| table_json(p)) {
        Some(t) => t,
        None => return bad("no_ours", ""),
    };
    let empty = Vec::new();
    let actions: Vec<&str> = list["list"].as_array().unwrap_or(&empty).iter().filter_map(|l| l["action"].as_str()).collect();
    let presets: Vec<&str> = list["presets"].as_array().unwrap_or(&empty).iter().filter_map(|l| l["id"].as_str()).collect();
    let mut out: Table = Vec::new();
    for e in edits {
        match edit_val(e, &actions, &presets) {
            Some(v) => out.push((Key::Num((out.len() + 1) as f64), v)),
            None => return bad("bad_edit", e.to_string().chars().take(200).collect::<String>()),
        }
    }
    let n = current(&top);
    {
        let one = table_mut(&mut top, &Key::Str("profile".into()))
            .and_then(|p| table_mut(p, &Key::Str("profiles".into())))
            .and_then(|p| table_mut(p, &Key::Num(n as f64)));
        let Some(one) = one else { return bad("no_ours", "") };
        if out.is_empty() {
            del(one, "ReforgedKeyEdits");
        } else {
            set_str(one, "ReforgedKeyEdits", Val::Table(out));
        }
    }
    let words = ki::write(&top);
    // the file written must read back as the same data
    if ki::parse(words.as_bytes(), false).map(|t| ki::write(&t)).as_deref() != Ok(words.as_str()) {
        return bad("write", "the new file did not read back the same");
    }
    let name = file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "Game.prefs".into());
    if let Err(e) = std::fs::copy(file, file.with_file_name(format!("{}.before-hotkeys", name))) {
        return bad("write", format!("the backup could not be made: {}", e));
    }
    match ki::write_whole(file, &words) {
        Ok(()) => json!({ "ok": true, "saved": edits.len() }),
        Err(e) => bad("write", e),
    }
}

#[tauri::command]
pub async fn hotkeys_read() -> Value {
    tauri::async_runtime::spawn_blocking(|| {
        let mut r = read_at(&ki::our_file());
        r["running"] = json!(running());
        r
    })
    .await
    .unwrap_or_else(|e| crate::fail(e.to_string()))
}

// (never while a game runs: it keeps its settings in memory and writes them over this file)
fn running() -> bool {
    crate::running_programs().iter().any(|n| n.starts_with("moho64ui"))
}

/// (TODO 302) Does a game run on this PC now? The page's notification sounds are silent then (sounds.js).
#[tauri::command]
pub async fn game_running() -> bool {
    tauri::async_runtime::spawn_blocking(running).await.unwrap_or(false)
}

#[tauri::command]
pub async fn hotkeys_save(edits: Vec<Value>) -> Value {
    tauri::async_runtime::spawn_blocking(move || if running() { bad("running", "") } else { save_at(&ki::our_file(), &edits) })
        .await
        .unwrap_or_else(|e| crate::fail(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &str = r#"Volume = 7
profile = {
    current = 2,
    profiles = {
        {
            Name = "One",
        },
        {
            Name = "Two",
            ReforgedKeyTable = {
                list = {
                    "H|Orders",
                    "E|reclaim|orders|E|Reclaim",
                    "E|shift_reclaim|orders|Shift-E|",
                    "E|reforged_hotbuild_land|build|Alt-F F|Build: Land factory | or so",
                    "E|bad action!|orders|K|x",
                },
                preset = "alt",
                presets = {
                    "original|Original|The game's own.",
                    "alt|Reforged (Alt)|Alt and a letter.",
                },
                version = 1,
            },
            UserKeyMap = {
                E = "reclaim",
            },
        },
    },
}
"#;

    fn file(name: &str, words: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("sc64-hotkeys-{}-{}", std::process::id(), name));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let f = d.join("Game.prefs");
        std::fs::write(&f, words).unwrap();
        f
    }

    #[test]
    fn list_and_changes() {
        let f = file("a", FILE);
        let r = read_at(&f);
        assert_eq!(r["ready"], json!(true));
        let l = r["table"]["list"].as_array().unwrap();
        assert_eq!(l.len(), 4); // (the action with a wrong name is left out)
        assert_eq!(l[3]["keys"], json!(["Alt-F", "F"]));
        assert_eq!(l[3]["text"], json!("Build: Land factory | or so"));
        assert_eq!(r["table"]["presets"][1]["name"], json!("Reforged (Alt)"));
        let edits = vec![json!({"op":"bind","action":"reclaim","key":"Ctrl-J"}), json!({"op":"unbind","action":"reforged_hotbuild_land"}), json!({"op":"preset","name":"original"}), json!({"op":"reset"})];
        assert_eq!(save_at(&f, &edits)["ok"], json!(true));
        assert_eq!(read_at(&f)["edits"], json!(edits));
        // nothing else changed: taken away again, the file is the first one, and the copy too
        assert_eq!(std::fs::read_to_string(f.with_file_name("Game.prefs.before-hotkeys")).unwrap(), FILE);
        assert_eq!(save_at(&f, &[])["ok"], json!(true));
        assert_eq!(ki::write(&ki::parse(&std::fs::read(&f).unwrap(), false).unwrap()), ki::write(&ki::parse(FILE.as_bytes(), false).unwrap()));
    }

    #[test]
    fn refusals() {
        let f = file("b", FILE);
        for e in [
            json!({"op":"bind","action":"nonesuch","key":"K"}),
            json!({"op":"bind","action":"reclaim","key":"a \"b"}),
            json!({"op":"bind","action":"reclaim"}),
            json!({"op":"preset","name":"wasd"}),
            json!({"op":"run","name":"x"}),
            json!("text"),
        ] {
            assert_eq!(save_at(&f, &[e.clone()])["code"], json!("bad_edit"), "{}", e);
        }
        assert_eq!(std::fs::read_to_string(&f).unwrap(), FILE);
        assert_eq!(read_at(&f.with_file_name("none"))["ready"], json!(false));
        let g = file("c", "profile = {\n    current = 1,\n    profiles = {\n        {\n            Name = \"One\",\n        },\n    },\n}\n");
        assert_eq!(read_at(&g)["ready"], json!(false));
        assert_eq!(save_at(&g, &[json!({"op":"reset"})])["code"], json!("no_ours"));
        let b = file("d", "x = os.execute('hello')\n");
        assert_eq!(read_at(&b)["code"], json!("ours_bad"));
    }
}
