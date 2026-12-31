// Launcher 0.21.2 (lobby7, PR-151, 2026-12-19; a player's wish: "save my settings to a file, including key bindings"). Settings >
// "Back up my settings" writes ONE file the player chooses, and "Restore settings" reads such a file, shows what it would
// replace, and writes only after the player agrees.
//
// What the file holds (a plain JSON text, the player may read it; format "reforged-settings-backup", version 1):
//   game      the current game profile of %LOCALAPPDATA%\FA Remastered\Game.prefs: its key bindings (UserKeyMap, UserDebugKeyMap,
//             UserKeyMapName), the hotkey preset in use and its build keys (fix-hotkeys, TODO 38, 2026-12-23: the game keeps them beside
//             UserKeyMap; without them a restore gave every build key back as the preset has it) and the options on keyimport.rs's WHITELIST (input, camera, interface, sound). Taken and put back
//             by the same code that imports the other client's file (keyimport.rs: its parser, its judging of every key action
//             and every value, its writer and its copy-first, read-back and rename). Not taken: the graphics, the adapters,
//             paths, the player's own console actions (UserKeyActions: they run commands, so no file brings them in).
//   launcher  launcher/settings.json's language, Discord switch, muted players and turned-on mods (not "gameDir": that is a
//             folder of this PC), and the page's own choices kept in its storage (the saved setups, the lists' look).
// What it NEVER holds: account tokens, passwords, anything of launcher/account.json, online.json or ~/.sc64. The file is built
// from named fields only (nothing is copied whole), and no code here reads those files.
//
// A file read back is UNTRUSTED TEXT: JSON only, a size cap, every field checked against its kind and range, whatever fails left
// out and counted; a file that is not a backup (a Game.prefs, other JSON, broken text, a newer format) is refused with a code
// the page has its words for (ui/settingsbackup.js ERROR) and nothing is changed.
use crate::keyimport::{self as ki, Names, Plan, Val};
use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};

pub const FORMAT: &str = "reforged-settings-backup";
pub const VERSION: u64 = 1;
const MAX_FILE: usize = 2 << 20;
const MAX_KEYS: usize = 3000;
const MAX_MUTED: usize = 500;
const MAX_MODS: usize = 200;
const MAX_PRESETS: usize = 30;
const LISTED: usize = 40;

type CE = (&'static str, String);

fn ce(code: &'static str, detail: impl Into<String>) -> CE {
    (code, detail.into())
}

fn bad(e: CE) -> Value {
    let text = match e.0 {
        "too_big" => "This file is too big to be a settings backup.",
        "broken" => "This file is damaged or is not a settings backup: it could not be read as one.",
        "prefs" => "This is a game settings file (Game.prefs), not a backup made here. Use Import settings from another client for it.",
        "foreign" => "This is not a Reforged settings backup.",
        "newer" => "This backup was made by a newer launcher. Update the launcher, then restore it.",
        "nothing" => "This backup has nothing in it to restore.",
        "running" => "The game is running. Close it first: it would write its own settings over the restore.",
        "no_ours" => "Your game has no settings file yet. Start it once, then restore.",
        "ours_bad" => "Your game's settings file could not be read, so nothing was changed.",
        "unticked" => "Nothing is ticked.",
        "own_file" => "That is one of the launcher's or the game's own files. Choose another name.",
        "cancelled" => "Cancelled. Nothing was saved.",
        _ => "It could not be written. Nothing was changed.",
    };
    json!({ "ok": false, "code": e.0, "detail": e.1, "error": if e.1.is_empty() { text.to_string() } else { format!("{} {}", text, e.1) } })
}

// --- the page's own choices: what may be kept (name, kind) ---

fn is_uid(s: &str) -> bool {
    !s.is_empty() && s.len() <= 80 && s.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_' || c == b'.')
}

fn plain_text(s: &str, max: usize) -> Option<String> {
    let t: String = s.chars().filter(|c| !c.is_control()).collect();
    let t = t.trim().to_string();
    (!t.is_empty() && t.chars().count() <= max).then_some(t)
}

fn scalar(v: &Value, max: usize) -> Option<Value> {
    match v {
        Value::Bool(_) => Some(v.clone()),
        Value::Number(n) if n.as_f64().map_or(false, f64::is_finite) => Some(v.clone()),
        Value::String(s) if s.chars().count() <= max && !s.chars().any(char::is_control) => Some(v.clone()),
        _ => None,
    }
}

fn is_size(s: &str) -> bool {
    let mut it = s.split('x');
    let ok = |p: Option<&str>| p.map_or(false, |p| (3..=5).contains(&p.len()) && p.bytes().all(|c| c.is_ascii_digit()));
    ok(it.next()) && ok(it.next()) && it.next().is_none()
}

// A saved setup (Skirmish's "Saved setups"): the page's own shape, each part checked
fn clean_preset(v: &Value) -> Option<Value> {
    let o = v.as_object()?;
    let name = plain_text(o.get("name")?.as_str()?, 40)?;
    let map = plain_text(o.get("map")?.as_str()?, 80)?;
    let mut out = Map::new();
    out.insert("name".into(), json!(name));
    out.insert("map".into(), json!(map));
    let mut options = Map::new();
    if let Some(Value::Object(opts)) = o.get("options") {
        for (k, x) in opts.iter().take(80) {
            if let (Some(k), Some(x)) = (plain_text(k, 40), scalar(x, 80)) {
                options.insert(k, x);
            }
        }
    }
    out.insert("options".into(), Value::Object(options));
    let slots = match o.get("slots") {
        Some(Value::Array(a)) if a.len() <= 16 && a.iter().all(|s| s.is_object() || s.is_null()) && Value::Array(a.clone()).to_string().len() <= 8000 => Value::Array(a.clone()),
        _ => return None,
    };
    out.insert("slots".into(), slots);
    out.insert("spectate".into(), json!(o.get("spectate").and_then(Value::as_bool).unwrap_or(false)));
    let mods: Vec<Value> = match o.get("mods") {
        Some(Value::Array(a)) => a.iter().filter_map(Value::as_str).filter(|u| is_uid(u)).take(50).map(|u| json!(u)).collect(),
        _ => Vec::new(),
    };
    out.insert("mods".into(), Value::Array(mods));
    Some(Value::Object(out))
}

/// The page's choices (as the page keeps them) reduced to what may be kept: unknown names and wrong kinds are dropped.
pub fn clean_page(v: &Value) -> Map<String, Value> {
    let mut out = Map::new();
    let Some(o) = v.as_object() else { return out };
    for name in ["showRes", "hideModded", "lobbyGames", "fullscreen"] {
        if let Some(b) = o.get(name).and_then(Value::as_bool) {
            out.insert(name.into(), json!(b));
        }
    }
    if let Some(s) = o.get("size").and_then(Value::as_str).filter(|s| is_size(s)) {
        out.insert("size".into(), json!(s));
    }
    // (how the launcher looks and sounds, look.js and sounds.js: which themes and sizes there are is the page's to know)
    if let Some(s) = o.get("theme").and_then(Value::as_str).filter(|s| !s.is_empty() && s.len() <= 20 && s.bytes().all(|c| c.is_ascii_lowercase())) {
        out.insert("theme".into(), json!(s));
    }
    if let Some(z) = o.get("zoom").filter(|z| z.as_str() == Some("auto") || z.as_f64().map_or(false, |z| (0.5..=3.0).contains(&z))) {
        out.insert("zoom".into(), z.clone());
    }
    if let Some(Value::Object(s)) = o.get("sounds") {
        let mut m = Map::new();
        for name in ["on", "inGame"] {
            if let Some(b) = s.get(name).and_then(Value::as_bool) {
                m.insert(name.into(), json!(b));
            }
        }
        if let Some(v) = s.get("volume").and_then(Value::as_f64).filter(|v| (0.0..=100.0).contains(v)) {
            m.insert("volume".into(), json!(v.round() as i64));
        }
        if let Some(Value::Object(k)) = s.get("kinds") {
            let kinds: Map<String, Value> =
                k.iter().filter(|(k, v)| v.is_boolean() && !k.is_empty() && k.len() <= 20 && k.bytes().all(|c| c.is_ascii_lowercase())).take(20).map(|(k, v)| (k.clone(), v.clone())).collect();
            m.insert("kinds".into(), Value::Object(kinds));
        }
        if !m.is_empty() {
            out.insert("sounds".into(), Value::Object(m));
        }
    }
    if let Some(Value::Object(mp)) = o.get("mp") {
        let mut m = Map::new();
        if let Some(s) = mp.get("sort").and_then(Value::as_str).filter(|s| !s.is_empty() && s.len() <= 20 && s.bytes().all(|c| c.is_ascii_lowercase() || c == b'_')) {
            m.insert("sort".into(), json!(s));
        }
        if let Some(s) = mp.get("layout").and_then(Value::as_str).filter(|s| *s == "grid" || *s == "list") {
            m.insert("layout".into(), json!(s));
        }
        for name in ["hideFull", "hideOther", "hidePlaying", "friendsOnly"] {
            if let Some(b) = mp.get(name).and_then(Value::as_bool) {
                m.insert(name.into(), json!(b));
            }
        }
        if !m.is_empty() {
            out.insert("mp".into(), Value::Object(m));
        }
    }
    if let Some(Value::Array(list)) = o.get("presets") {
        let presets: Vec<Value> = list.iter().filter_map(clean_preset).take(MAX_PRESETS).collect();
        if !presets.is_empty() || list.is_empty() {
            out.insert("presets".into(), Value::Array(presets));
        }
    }
    out
}

// --- making the file ---

fn val_json(v: &Val) -> Value {
    match v {
        Val::Num(n) if *n == n.floor() && n.abs() < 1e15 => json!(*n as i64),
        Val::Num(n) => json!(n),
        Val::Bool(b) => json!(b),
        Val::Str(s) => json!(s),
        Val::Table(_) => Value::Null,
    }
}

fn json_val(v: &Value) -> Option<Val> {
    match v {
        Value::Number(n) => n.as_f64().filter(|x| x.is_finite()).map(Val::Num),
        Value::Bool(b) => Some(Val::Bool(*b)),
        Value::String(s) => Some(Val::Str(s.clone())),
        _ => None,
    }
}

fn pairs_json(p: &[(String, String)]) -> Value {
    Value::Object(p.iter().map(|(k, a)| (k.clone(), json!(a))).collect())
}

fn game_part(plan: &Plan) -> Value {
    let mut g = Map::new();
    g.insert("profile".into(), json!(plan.profile));
    if let Some(n) = &plan.key_map_name {
        g.insert("keyMapName".into(), json!(n));
    }
    g.insert("keys".into(), pairs_json(&plan.keys));
    g.insert("debugKeys".into(), pairs_json(&plan.debug_keys));
    if let Some(l) = &plan.layout {
        let mut o = Map::new();
        o.insert("name".into(), json!(l.name));
        for (n, keys) in [("build", &l.build), ("unit", &l.unit)] {
            if let Some(k) = keys {
                o.insert(n.into(), pairs_json(k));
            }
        }
        g.insert("layout".into(), Value::Object(o));
    }
    g.insert("options".into(), Value::Object(plan.settings.iter().map(|(k, v)| (k.clone(), val_json(v))).collect()));
    Value::Object(g)
}

/// The current game profile of a Game.prefs file, judged as keyimport judges the other client's: None when there is none yet
pub fn game_now(prefs: &Path, names: &Names) -> Option<Plan> {
    let bytes = std::fs::read(prefs).ok()?;
    let top = ki::parse(&bytes, true).ok()?;
    let mut plan = ki::plan(&top, names).ok()?;
    plan.layout = ki::layout_in(&top, names);
    Some(plan)
}

fn launcher_now(root: &Path) -> Map<String, Value> {
    // named fields only: never the whole file (gameDir is this PC's own folder)
    let s = crate::read_settings(root);
    let mut out = Map::new();
    if let Some(l) = s.get("lang").and_then(Value::as_str).filter(|l| *l == "en" || *l == "ru") {
        out.insert("lang".into(), json!(l));
    }
    if let Some(b) = s.get("discord").and_then(Value::as_bool) {
        out.insert("discord".into(), json!(b));
    }
    if let Some(a) = s.get("muted").and_then(Value::as_array) {
        out.insert("muted".into(), Value::Array(clean_names(a)));
    }
    if let Some(a) = s.get("mods").and_then(Value::as_array) {
        out.insert("mods".into(), Value::Array(clean_mods(a)));
    }
    out
}

fn clean_names(a: &[Value]) -> Vec<Value> {
    let mut out: Vec<Value> = Vec::new();
    for n in a.iter().filter_map(Value::as_str) {
        if let Some(t) = plain_text(n, 40) {
            if !out.iter().any(|x| x.as_str() == Some(t.as_str())) {
                out.push(json!(t));
            }
        }
        if out.len() >= MAX_MUTED {
            break;
        }
    }
    out
}

fn clean_mods(a: &[Value]) -> Vec<Value> {
    let mut out: Vec<Value> = Vec::new();
    for u in a.iter().filter_map(Value::as_str).filter(|u| is_uid(u)) {
        if !out.iter().any(|x| x.as_str() == Some(u)) {
            out.push(json!(u));
        }
        if out.len() >= MAX_MODS {
            break;
        }
    }
    out
}

/// The backup as a JSON document: what this PC has now. `page`: the page's own choices as it keeps them.
pub fn collect(root: &Path, prefs: &Path, names: &Names, page: &Value, made: &str, launcher_version: &str) -> Value {
    let mut doc = Map::new();
    doc.insert("type".into(), json!(FORMAT));
    doc.insert("version".into(), json!(VERSION));
    doc.insert("made".into(), json!(made));
    doc.insert("launcher".into(), json!(launcher_version));
    if let Some(plan) = game_now(prefs, names) {
        doc.insert("game".into(), game_part(&plan));
    }
    let mut l = launcher_now(root);
    l.insert("page".into(), Value::Object(clean_page(page)));
    doc.insert("settings".into(), Value::Object(l));
    Value::Object(doc)
}

// --- reading it back: every field checked ---

#[derive(Debug, Default, Clone)]
pub struct GameFile {
    pub profile: String,
    pub key_map_name: Option<String>,
    pub keys: Vec<(String, String)>,
    pub debug_keys: Vec<(String, String)>,
    pub options: Vec<(String, Val)>,
    pub layout: Option<ki::Layout>,
    pub left_out: usize,
}

#[derive(Debug, Default, Clone)]
pub struct LauncherFile {
    pub lang: Option<String>,
    pub discord: Option<bool>,
    pub muted: Option<Vec<String>>,
    pub mods: Option<Vec<String>>,
    pub page: Map<String, Value>,
    pub left_out: usize,
}

#[derive(Debug, Default, Clone)]
pub struct Parsed {
    pub made: String,
    pub launcher_version: String,
    pub game: Option<GameFile>,
    pub launcher: Option<LauncherFile>,
}

fn read_keys(v: Option<&Value>, names: &Names, left_out: &mut usize) -> Vec<(String, String)> {
    let Some(Value::Object(o)) = v else { return Vec::new() };
    let mut out: Vec<(String, String)> = Vec::new();
    for (i, (key, action)) in o.iter().enumerate() {
        if i >= MAX_KEYS {
            *left_out += o.len() - MAX_KEYS;
            break;
        }
        let Some(action) = action.as_str() else {
            *left_out += 1;
            continue;
        };
        match (ki::valid_key(key), ki::judge(names, action)) {
            (true, Ok(ours)) => out.push((key.clone(), ours)),
            _ => *left_out += 1,
        }
    }
    out.sort();
    out
}

fn read_game(v: &Value, names: &Names) -> Option<GameFile> {
    let o = v.as_object()?;
    let mut g = GameFile::default();
    g.profile = o.get("profile").and_then(Value::as_str).map(ki::plain_name).unwrap_or_default();
    g.keys = read_keys(o.get("keys"), names, &mut g.left_out);
    g.debug_keys = read_keys(o.get("debugKeys"), names, &mut g.left_out);
    if let Some(Value::Object(l)) = o.get("layout") {
        match l.get("name").and_then(Value::as_str) {
            Some(name) if ki::LAYOUTS.contains(&name) => {
                let mut layer = |n: &str| l.get(n).filter(|v| v.is_object()).map(|v| {
                    let mut keys = read_keys(Some(v), names, &mut g.left_out);
                    keys.retain(|(_, a)| ki::is_build_key(a));
                    keys
                });
                let (build, unit) = (layer("build"), layer("unit"));
                g.layout = Some(ki::Layout { name: name.to_string(), build, unit });
            }
            _ => g.left_out += 1,
        }
    }
    if let Some(s) = o.get("keyMapName").and_then(Value::as_str) {
        if ki::map_name_ok(s) {
            g.key_map_name = Some(s.to_string());
        } else {
            g.left_out += 1;
        }
    }
    if let Some(Value::Object(opts)) = o.get("options") {
        for (name, x) in opts {
            match ki::WHITELIST.iter().find(|(n, _)| n == name) {
                Some((n, spec)) => match json_val(x) {
                    Some(v) if ki::spec_ok(*spec, &v) => g.options.push((n.to_string(), v)),
                    _ => g.left_out += 1,
                },
                None => g.left_out += 1,
            }
        }
        g.options.sort_by(|a, b| a.0.cmp(&b.0));
    }
    Some(g)
}

fn read_launcher(v: &Value) -> Option<LauncherFile> {
    let o = v.as_object()?;
    let mut l = LauncherFile::default();
    match o.get("lang") {
        Some(Value::String(s)) if s == "en" || s == "ru" => l.lang = Some(s.clone()),
        Some(_) => l.left_out += 1,
        None => {}
    }
    match o.get("discord") {
        Some(Value::Bool(b)) => l.discord = Some(*b),
        Some(_) => l.left_out += 1,
        None => {}
    }
    match o.get("muted") {
        Some(Value::Array(a)) => {
            let list = clean_names(a);
            l.left_out += a.len().saturating_sub(list.len());
            l.muted = Some(list.iter().filter_map(|x| x.as_str().map(str::to_string)).collect());
        }
        Some(_) => l.left_out += 1,
        None => {}
    }
    match o.get("mods") {
        Some(Value::Array(a)) => {
            let list = clean_mods(a);
            l.left_out += a.len().saturating_sub(list.len());
            l.mods = Some(list.iter().filter_map(|x| x.as_str().map(str::to_string)).collect());
        }
        Some(_) => l.left_out += 1,
        None => {}
    }
    if let Some(p) = o.get("page") {
        l.page = clean_page(p);
        let given = p.as_object().map_or(0, |m| m.len());
        l.left_out += given.saturating_sub(l.page.len());
    }
    Some(l)
}

/// A backup's text, judged. Refusals: too_big, prefs (a Game.prefs), broken, foreign, newer, nothing.
pub fn read(text: &str, names: &Names) -> Result<Parsed, CE> {
    if text.len() > MAX_FILE {
        // (a real Game.prefs is many times this: it is told apart below only when small enough to be read)
        return Err(ce("too_big", format!("{} MB", text.len() >> 20)));
    }
    let body = text.strip_prefix('\u{feff}').unwrap_or(text);
    let v: Value = match serde_json::from_str(body) {
        Ok(v) => v,
        Err(e) => {
            // a game settings file is Lua-like text: say so rather than "damaged"
            if let Ok(top) = ki::parse(body.as_bytes(), true) {
                if ki::get(&top, "profile").is_some() {
                    return Err(ce("prefs", ""));
                }
            }
            return Err(ce("broken", format!("({})", e.to_string().chars().take(80).collect::<String>())));
        }
    };
    let Some(o) = v.as_object() else { return Err(ce("foreign", "")) };
    if o.get("type").and_then(Value::as_str) != Some(FORMAT) {
        return Err(ce("foreign", ""));
    }
    match o.get("version").and_then(Value::as_u64) {
        Some(n) if n == VERSION => {}
        Some(n) if n > VERSION => return Err(ce("newer", "")),
        _ => return Err(ce("foreign", "")),
    }
    let mut p = Parsed {
        made: o.get("made").and_then(Value::as_str).map(|s| s.chars().filter(|c| !c.is_control()).take(40).collect()).unwrap_or_default(),
        launcher_version: o.get("launcher").and_then(Value::as_str).map(|s| s.chars().filter(|c| !c.is_control()).take(40).collect()).unwrap_or_default(),
        ..Parsed::default()
    };
    p.game = o.get("game").and_then(|g| read_game(g, names));
    p.launcher = o.get("settings").and_then(read_launcher);
    let has_game = p.game.as_ref().map_or(false, |g| !g.keys.is_empty() || !g.debug_keys.is_empty() || !g.options.is_empty() || g.layout.is_some());
    let has_launcher = p
        .launcher
        .as_ref()
        .map_or(false, |l| l.lang.is_some() || l.discord.is_some() || l.muted.is_some() || l.mods.is_some() || !l.page.is_empty());
    if !has_game && !has_launcher {
        return Err(ce("nothing", ""));
    }
    if !has_game {
        p.game = None;
    }
    if !has_launcher {
        p.launcher = None;
    }
    Ok(p)
}

// --- what it would replace ---

fn listed<T: Clone>(v: &[T]) -> Vec<T> {
    v.iter().take(LISTED).cloned().collect()
}

struct Diff {
    same: usize,
    changed: Vec<(String, String, String)>,
    added: Vec<(String, String)>,
    removed: Vec<(String, String)>,
}

fn diff_keys(now: &[(String, String)], will: &[(String, String)]) -> Diff {
    let mut d = Diff { same: 0, changed: Vec::new(), added: Vec::new(), removed: Vec::new() };
    for (k, a) in will {
        match now.iter().find(|(nk, _)| nk == k) {
            Some((_, na)) if na == a => d.same += 1,
            Some((_, na)) => d.changed.push((k.clone(), na.clone(), a.clone())),
            None => d.added.push((k.clone(), a.clone())),
        }
    }
    for (k, a) in now {
        if !will.iter().any(|(wk, _)| wk == k) {
            d.removed.push((k.clone(), a.clone()));
        }
    }
    d
}

fn keys_report(now: &[(String, String)], will: &[(String, String)]) -> Value {
    let d = diff_keys(now, will);
    json!({ "file": will.len(), "now": now.len(), "same": d.same,
        "changedN": d.changed.len(), "changed": listed(&d.changed).iter().map(|(k, a, b)| json!([k, a, b])).collect::<Vec<_>>(),
        "addedN": d.added.len(), "added": listed(&d.added).iter().map(|(k, a)| json!([k, a])).collect::<Vec<_>>(),
        "removedN": d.removed.len(), "removed": listed(&d.removed).iter().map(|(k, a)| json!([k, a])).collect::<Vec<_>>() })
}

fn list_changed(now: &[String], will: &[String]) -> bool {
    let (mut a, mut b) = (now.to_vec(), will.to_vec());
    a.sort();
    b.sort();
    a != b
}

/// What a restore would do, from the file and what is here now. `page_now`: the page's own choices as it keeps them.
pub fn preview(p: &Parsed, root: &Path, prefs: &Path, names: &Names, page_now: &Value) -> Value {
    let mut r = json!({ "ok": true, "made": p.made, "launcherVersion": p.launcher_version, "ready": prefs.is_file() });
    let mut left_out = 0;
    if let Some(g) = &p.game {
        left_out += g.left_out;
        let now = game_now(prefs, names).unwrap_or_default();
        let mut changed = Vec::new();
        let mut same = 0;
        for (k, v) in &g.options {
            let cur = now.settings.iter().find(|(nk, _)| nk == k).map(|(_, v)| v);
            if cur == Some(v) {
                same += 1;
            } else {
                changed.push(json!({ "key": k, "now": cur.map_or(Value::Null, val_json), "will": val_json(v) }));
            }
        }
        let build_keys = g.layout.as_ref().map_or(0, |l| l.build.as_ref().map_or(0, Vec::len) + l.unit.as_ref().map_or(0, Vec::len));
        r["game"] = json!({
            "layout": g.layout.as_ref().map(|l| l.name.clone()), "buildKeys": build_keys,
            "profile": g.profile, "nowProfile": now.profile, "keyMapName": g.key_map_name, "nowKeyMapName": now.key_map_name,
            "keys": keys_report(&now.keys, &g.keys), "debugKeys": keys_report(&now.debug_keys, &g.debug_keys),
            "settings": { "file": g.options.len(), "same": same, "changedN": changed.len(), "changed": changed.into_iter().take(LISTED).collect::<Vec<_>>() },
            "leftOut": g.left_out, "hasFile": game_now(prefs, names).is_some(),
        });
    }
    if let Some(l) = &p.launcher {
        left_out += l.left_out;
        let now = launcher_now(root);
        let now_page = clean_page(page_now);
        let page_changed: Vec<String> = l.page.iter().filter(|(k, v)| now_page.get(*k) != Some(*v)).map(|(k, _)| k.clone()).collect();
        let strings = |m: &Map<String, Value>, k: &str| -> Vec<String> {
            m.get(k).and_then(Value::as_array).map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect()).unwrap_or_default()
        };
        let (muted_now, mods_now) = (strings(&now, "muted"), strings(&now, "mods"));
        r["launcher"] = json!({
            "lang": l.lang.as_ref().map(|w| json!({ "now": now.get("lang").cloned().unwrap_or(Value::Null), "will": w })),
            "discord": l.discord.map(|w| json!({ "now": now.get("discord").and_then(Value::as_bool).unwrap_or(false), "will": w })),
            "muted": l.muted.as_ref().map(|w| json!({ "now": muted_now.len(), "will": w.len(), "differs": list_changed(&muted_now, w) })),
            "mods": l.mods.as_ref().map(|w| json!({ "now": mods_now.len(), "will": w.len(), "differs": list_changed(&mods_now, w) })),
            "page": { "file": l.page.len(), "changed": page_changed },
            "leftOut": l.left_out,
        });
    }
    r["leftOut"] = json!(left_out);
    r
}

// --- putting it back ---

#[derive(Clone, Copy, Debug)]
pub struct Parts {
    pub keys: bool,
    pub settings: bool,
    pub launcher: bool,
}

fn name_of(p: &Path, default: &str) -> String {
    p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| default.into())
}

/// Write what the player ticked. Everything is checked and built before anything is written; the game's file and the launcher's
/// settings each get a copy of themselves beside them first (…before-restore-<time>), through <file>.tmp, read back, renamed.
pub fn apply(text: &str, root: &Path, prefs: &Path, parts: Parts, names: &Names, stamp: &str) -> Result<Value, CE> {
    if !parts.keys && !parts.settings && !parts.launcher {
        return Err(ce("unticked", ""));
    }
    let p = read(text, names)?;
    let mut result = json!({});
    // 1. build the game's new file text
    let mut game_text: Option<String> = None;
    let want_game = (parts.keys || parts.settings) && p.game.is_some();
    if want_game {
        let g = p.game.as_ref().unwrap();
        let bytes = std::fs::read(prefs).map_err(|_| ce("no_ours", ""))?;
        let mine = ki::parse(&bytes, false).map_err(|e| ce("ours_bad", e))?;
        let plan = Plan {
            profile: g.profile.clone(),
            keys: g.keys.clone(),
            debug_keys: g.debug_keys.clone(),
            key_map_name: g.key_map_name.clone(),
            settings: g.options.clone(),
            layout: g.layout.clone(),
            ..Plan::default()
        };
        let top = ki::merged(&mine, &plan, parts.keys, parts.settings).map_err(|e| ce("no_ours", e))?;
        let out = ki::write(&top);
        if ki::parse(out.as_bytes(), false).map(|t| ki::write(&t)).as_deref() != Ok(out.as_str()) {
            return Err(ce("write", "the new file did not read back the same"));
        }
        result["wroteKeys"] = json!(parts.keys && !(g.keys.is_empty() && g.debug_keys.is_empty() && g.layout.is_none()));
        result["wroteSettings"] = json!(parts.settings && !g.options.is_empty());
        game_text = Some(out);
    }
    // 2. build the launcher's new settings text
    let mut launcher_text: Option<String> = None;
    if parts.launcher {
        if let Some(l) = &p.launcher {
            let mut s = crate::read_settings(root);
            if let Some(v) = &l.lang {
                s.insert("lang".into(), json!(v));
            }
            if let Some(v) = l.discord {
                s.insert("discord".into(), json!(v));
            }
            if let Some(v) = &l.muted {
                s.insert("muted".into(), json!(v));
            }
            if let Some(v) = &l.mods {
                s.insert("mods".into(), json!(v));
            }
            launcher_text = Some(serde_json::to_string_pretty(&Value::Object(s)).unwrap_or_default());
            result["lang"] = json!(l.lang);
            result["discord"] = json!(l.discord);
            result["muted"] = json!(l.muted);
            result["mods"] = json!(l.mods);
            result["page"] = Value::Object(l.page.clone());
        }
    }
    if game_text.is_none() && launcher_text.is_none() {
        return Err(ce("nothing", ""));
    }
    // 3. write
    if let Some(t) = &game_text {
        let backup = prefs.with_file_name(format!("{}.before-restore-{}", name_of(prefs, "Game.prefs"), stamp));
        std::fs::copy(prefs, &backup).map_err(|e| ce("write", format!("the backup could not be made: {}", e)))?;
        ki::write_whole(prefs, t).map_err(|e| ce("write", e))?;
        result["backup"] = json!(backup.display().to_string());
    }
    if let Some(t) = &launcher_text {
        let file = crate::settings_file(root);
        if file.is_file() {
            let backup = file.with_file_name(format!("{}.before-restore-{}", name_of(&file, "settings.json"), stamp));
            std::fs::copy(&file, &backup).map_err(|e| ce("write", format!("the backup could not be made: {}", e)))?;
            result["launcherBackup"] = json!(backup.display().to_string());
        }
        if let Some(dir) = file.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        ki::write_whole(&file, t).map_err(|e| ce("write", if game_text.is_some() { format!("{} (your game's settings were already restored)", e) } else { e }))?;
        result["wroteLauncher"] = json!(true);
    }
    Ok(result)
}

// --- the file the player chooses ---

/// Where to save: the Windows "Save as" window, or (tests only) the path in SC64_PICK_FILE ("-" stands for Cancel).
fn pick_save(default_name: &str) -> Option<PathBuf> {
    if let Some(v) = std::env::var_os("SC64_PICK_FILE") {
        let s = v.to_string_lossy().into_owned();
        return if s == "-" || s.is_empty() { None } else { Some(PathBuf::from(s)) };
    }
    #[cfg(windows)]
    {
        return save_dialog(default_name);
    }
    #[cfg(not(windows))]
    {
        let _ = default_name;
        None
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
    fn GetSaveFileNameW(o: *mut OpenFileNameW) -> i32;
}

#[cfg(windows)]
#[link(name = "user32")]
extern "system" {
    fn GetForegroundWindow() -> isize;
}

#[cfg(windows)]
fn save_dialog(default_name: &str) -> Option<PathBuf> {
    let wide = |s: &str| -> Vec<u16> { s.encode_utf16().chain(std::iter::once(0)).collect() };
    let mut file = vec![0u16; 1024];
    for (i, c) in default_name.encode_utf16().take(1000).enumerate() {
        file[i] = c;
    }
    // (filter pairs, each ended by a NUL, the list by a second one)
    let filter: Vec<u16> = "Settings backup (*.json)\0*.json\0All files (*.*)\0*.*\0\0".encode_utf16().collect();
    let title = wide("Back up my settings");
    let ext = wide("json");
    let mut o: OpenFileNameW = unsafe { std::mem::zeroed() };
    o.lStructSize = std::mem::size_of::<OpenFileNameW>() as u32;
    o.hwndOwner = unsafe { GetForegroundWindow() };
    o.lpstrFilter = filter.as_ptr();
    o.nFilterIndex = 1;
    o.lpstrFile = file.as_mut_ptr();
    o.nMaxFile = file.len() as u32;
    o.lpstrTitle = title.as_ptr();
    o.lpstrDefExt = ext.as_ptr();
    // OFN_OVERWRITEPROMPT | OFN_HIDEREADONLY | OFN_NOCHANGEDIR | OFN_PATHMUSTEXIST | OFN_EXPLORER
    o.Flags = 0x2 | 0x4 | 0x8 | 0x800 | 0x80000;
    let ok = unsafe { GetSaveFileNameW(&mut o) };
    if ok == 0 {
        return None;
    }
    let end = file.iter().position(|&c| c == 0).unwrap_or(file.len());
    Some(PathBuf::from(String::from_utf16_lossy(&file[..end])))
}

fn is_own_file(path: &Path, root: &Path, prefs: &Path) -> bool {
    let same = |a: &Path, b: &Path| match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(x), Ok(y)) => x == y,
        _ => a == b,
    };
    let name = path.file_name().map(|n| n.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    same(path, prefs) || same(path, &crate::settings_file(root)) || ["account.json", "online.json", "update.key", "game.prefs", "settings.json"].contains(&name.as_str())
}

/// Make the file at `path` (Game.prefs and the launcher's settings are only read)
pub fn backup_to(path: &Path, root: &Path, prefs: &Path, names: &Names, page: &Value, made: &str, launcher_version: &str) -> Result<Value, CE> {
    if is_own_file(path, root, prefs) {
        return Err(ce("own_file", ""));
    }
    let doc = collect(root, prefs, names, page, made, launcher_version);
    let mut text = serde_json::to_string_pretty(&doc).map_err(|e| ce("write", e.to_string()))?;
    text.push('\n');
    ki::write_whole(path, &text).map_err(|e| ce("write", e))?;
    // (the file written must read back as a backup: what is promised is what a restore takes)
    if let Err(e) = read(&std::fs::read_to_string(path).unwrap_or_default(), names) {
        return Err(ce("write", format!("the file written could not be read back ({})", e.0)));
    }
    let g = &doc["game"];
    let s = &doc["settings"];
    Ok(json!({
        "ok": true, "path": path.display().to_string(), "bytes": text.len(),
        "game": doc.get("game").is_some(),
        "profile": g["profile"],
        "keys": g["keys"].as_object().map_or(0, |o| o.len()) + g["debugKeys"].as_object().map_or(0, |o| o.len()),
        "options": g["options"].as_object().map_or(0, |o| o.len()),
        "launcherKeys": s.as_object().map_or(0, |o| o.len()),
        "presets": s["page"]["presets"].as_array().map_or(0, |a| a.len()),
    }))
}

// --- the commands ---

fn default_name(stamp: &str) -> String {
    // (stamp: 20261219-143000)
    let day = stamp.split('-').next().unwrap_or("");
    if day.len() == 8 && day.bytes().all(|c| c.is_ascii_digit()) {
        format!("Reforged-settings-{}-{}-{}.json", &day[..4], &day[4..6], &day[6..8])
    } else {
        "Reforged-settings.json".into()
    }
}

fn made_text(stamp: &str) -> String {
    let b = stamp.as_bytes();
    if b.len() == 15 && b[8] == b'-' && stamp.bytes().filter(|c| c.is_ascii_digit()).count() == 14 {
        format!("{}-{}-{} {}:{}:{}", &stamp[0..4], &stamp[4..6], &stamp[6..8], &stamp[9..11], &stamp[11..13], &stamp[13..15])
    } else {
        stamp.to_string()
    }
}

/// Settings > Back up my settings: asks where (a Save as window), then writes the one file. `page`: the page's own choices.
#[tauri::command(async)]
pub fn settings_backup(app: tauri::State<'_, crate::App>, page: Value) -> Value {
    let Some(root) = app.root.as_deref() else { return crate::fail("The project folder was not found.") };
    let stamp = crate::stamp();
    let Some(path) = pick_save(&default_name(&stamp)) else { return bad(ce("cancelled", "")) };
    match backup_to(&path, root, &ki::our_file(), &Names::bundled(), &page, &made_text(&stamp), env!("CARGO_PKG_VERSION")) {
        Ok(r) => r,
        Err(e) => bad(e),
    }
}

fn read_text(text: String) -> Result<String, CE> {
    if text.len() > MAX_FILE {
        return Err(ce("too_big", format!("{} MB", text.len() >> 20)));
    }
    Ok(text)
}

// Whether a game program runs on this PC (it keeps its settings in memory and writes them over Game.prefs when it closes). Tests of the
// launcher, where other builders' hidden games run on the same PC, give the answer in SC64_SETTINGS_GAME_RUNNING (1 or 0).
fn game_running() -> bool {
    match std::env::var("SC64_SETTINGS_GAME_RUNNING").ok().as_deref() {
        Some("1") => true,
        Some("0") => false,
        _ => crate::running_programs().iter().any(|n| n.starts_with("moho64ui")),
    }
}

/// Settings > Restore settings, step 1: what the chosen file holds and what it would replace. Nothing is written.
#[tauri::command(async)]
pub fn settings_restore_preview(app: tauri::State<'_, crate::App>, text: String, page: Value) -> Value {
    let Some(root) = app.root.as_deref() else { return crate::fail("The project folder was not found.") };
    let names = Names::bundled();
    let parsed = read_text(text).and_then(|t| read(&t, &names));
    match parsed {
        Ok(p) => preview(&p, root, &ki::our_file(), &names, &page),
        Err(e) => bad(e),
    }
}

/// Step 2, after the player agreed: writes the parts ticked (never while a game runs, when the game's file is in it).
#[tauri::command(async)]
pub fn settings_restore_apply(app: tauri::State<'_, crate::App>, text: String, keys: bool, settings: bool, launcher: bool) -> Value {
    let Some(root) = app.root.as_deref() else { return crate::fail("The project folder was not found.") };
    if (keys || settings) && game_running() {
        return bad(ce("running", ""));
    }
    let text = match read_text(text) {
        Ok(t) => t,
        Err(e) => return bad(e),
    };
    match apply(&text, root, &ki::our_file(), Parts { keys, settings, launcher }, &Names::bundled(), &crate::stamp()) {
        Ok(mut r) => {
            r["ok"] = json!(true);
            r
        }
        Err(e) => bad(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names() -> Names {
        Names::from_json(r#"{"actions":["attack","capture","move","stop","patrol","reclaim","reforged_hotbuild_extractor","debug_grid"],"aliases":{"other_stop":"stop"}}"#).unwrap()
    }

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("sc64-sbackup-{}-{}", name, std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("launcher")).unwrap();
        d
    }

    // a game's own Game.prefs with a second profile, graphics, an adapter, a player's own console action and a mod list
    fn prefs_a() -> String {
        r#"CPUBenchmark = 59
profile = {
    current = 2,
    profiles = {
        {
            Name = "Other",
        },
        {
            Name = "Pilot One",
            UserDebugKeyMap = {
                ["Ctrl-Shift-G"] = "debug_grid",
            },
            UserKeyActions = {
                my_own = {
                    action = "UI_Lua os.execute('x')",
                    category = "ui",
                },
            },
            UserKeyMap = {
                A = "attack",
                C = "capture",
                M = "move",
                ["Alt-E"] = "reforged_hotbuild_extractor",
            },
            UserKeyMapName = "hotbuild",
            options = {
                keyboard_pan_speed = 120,
                master_volume = 70,
                painting = "on",
                primary_adapter = "1920,1080,60",
                strat_icon_scale = 1.5,
                tooltips = false,
                wheel_sensitivity = 40,
                world_border = true,
            },
        },
    },
}
version = {
    major = 1,
    minor = 0,
}
"#
        .to_string()
    }

    // another PC's file: other keys, other values, its own graphics
    fn prefs_b() -> String {
        r#"profile = {
    current = 1,
    profiles = {
        {
            Name = "Pilot Two",
            UserKeyMap = {
                S = "stop",
                X = "patrol",
            },
            options = {
                keyboard_pan_speed = 10,
                master_volume = 20,
                primary_adapter = "2560,1440,144",
                tooltips = true,
            },
        },
    },
}
version = {
    major = 1,
    minor = 0,
}
"#
        .to_string()
    }

    fn page() -> Value {
        json!({ "showRes": false, "hideModded": true, "lobbyGames": false, "fullscreen": true, "size": "2560x1440",
                "mp": { "sort": "players", "layout": "list", "hideFull": true, "tab": "ranked", "evil": 1 },
                "theme": "aeon", "zoom": 1.25, "sounds": { "on": true, "volume": 40, "inGame": false, "kinds": { "full": true, "name": false, "Bad!": true, "start": 1 }, "evil": "x" },
                "playerName": "SomeoneElse", "joinAddr": "10.0.0.1",
                "presets": [ { "name": "Two vs two", "map": "SCMP_009", "options": { "FogOfWar": "explored" }, "slots": [ { "kind": "ai" } ], "spectate": false, "mods": ["abc-123"] },
                             { "name": "bad", "map": "x", "slots": "no" } ] })
    }

    fn setup(name: &str) -> (PathBuf, PathBuf) {
        let root = dir(name);
        let prefs = root.join("FA Remastered").join("Game.prefs");
        std::fs::create_dir_all(prefs.parent().unwrap()).unwrap();
        std::fs::write(&prefs, prefs_a()).unwrap();
        // the launcher's settings, with this PC's own folder and things that must never travel
        std::fs::write(
            root.join("launcher").join("settings.json"),
            json!({ "gameDir": "C:\\Games\\Forged Alliance", "lang": "ru", "discord": true, "muted": ["Annoying", "Annoying", "  "], "mods": ["abc-123", "bad uid;"],
                    "token": "SECRET-TOKEN-1", "password": "hunter2" })
            .to_string(),
        )
        .unwrap();
        // the account and the project's online settings: never read
        std::fs::write(root.join("launcher").join("account.json"), r#"{"user":"x","token":"SECRET-TOKEN-2","password":"hunter3"}"#).unwrap();
        std::fs::write(root.join("launcher").join("online.json"), r#"{"server":"http://x","update_key":"SECRET-TOKEN-3"}"#).unwrap();
        (root, prefs)
    }

    fn backup_text(root: &Path, prefs: &Path) -> String {
        serde_json::to_string_pretty(&collect(root, prefs, &names(), &page(), "2026-12-19 14:00:00", "0.21.2")).unwrap()
    }

    #[test]
    fn the_file_holds_keys_options_and_launcher_choices_and_no_secrets() {
        let (root, prefs) = setup("holds");
        let text = backup_text(&root, &prefs);
        let v: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(v["type"], FORMAT);
        assert_eq!(v["version"], 1);
        assert_eq!(v["game"]["profile"], "Pilot One");
        assert_eq!(v["game"]["keys"]["A"], "attack");
        assert_eq!(v["game"]["keys"]["Alt-E"], "reforged_hotbuild_extractor");
        assert_eq!(v["game"]["debugKeys"]["Ctrl-Shift-G"], "debug_grid");
        assert_eq!(v["game"]["keyMapName"], "hotbuild");
        assert_eq!(v["game"]["options"]["master_volume"], 70);
        assert_eq!(v["game"]["options"]["strat_icon_scale"], 1.5);
        assert_eq!(v["game"]["options"]["tooltips"], false);
        // not the graphics, the adapter, the world border or the player's own console actions
        assert!(v["game"]["options"].get("primary_adapter").is_none());
        assert!(v["game"]["options"].get("world_border").is_none());
        assert!(!text.contains("os.execute") && !text.contains("my_own"));
        // the launcher: language, Discord, muted (once), mods (the bad uid out); not the game folder
        assert_eq!(v["settings"]["lang"], "ru");
        assert_eq!(v["settings"]["discord"], true);
        assert_eq!(v["settings"]["muted"], json!(["Annoying"]));
        assert_eq!(v["settings"]["mods"], json!(["abc-123"]));
        assert!(!text.contains("Forged Alliance") && !text.contains("gameDir"));
        // the page's choices: the known ones; the bad saved setup, the name and the address left out
        assert_eq!(v["settings"]["page"]["size"], "2560x1440");
        assert_eq!(v["settings"]["page"]["mp"], json!({ "sort": "players", "layout": "list", "hideFull": true }));
        assert_eq!(v["settings"]["page"]["presets"].as_array().unwrap().len(), 1);
        assert_eq!((&v["settings"]["page"]["theme"], &v["settings"]["page"]["zoom"]), (&json!("aeon"), &json!(1.25)));
        assert_eq!(v["settings"]["page"]["sounds"], json!({ "on": true, "volume": 40, "inGame": false, "kinds": { "full": true, "name": false } }));
        assert!(!text.contains("SomeoneElse") && !text.contains("10.0.0.1") && !text.contains("evil"));
        // never a secret, from any of the files
        for s in ["SECRET-TOKEN-1", "SECRET-TOKEN-2", "SECRET-TOKEN-3", "hunter2", "hunter3", "token", "password", "update_key"] {
            assert!(!text.contains(s), "{} must not be in a backup", s);
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_backup_round_trips_onto_another_pc_and_leaves_the_rest_alone() {
        let (root, prefs) = setup("trip");
        let text = backup_text(&root, &prefs);
        // the other PC
        let other = dir("trip-other");
        let oprefs = other.join("Game.prefs");
        std::fs::write(&oprefs, prefs_b()).unwrap();
        std::fs::write(other.join("launcher").join("settings.json"), json!({ "gameDir": "D:\\FA", "lang": "en", "muted": ["Old"] }).to_string()).unwrap();
        let r = apply(&text, &other, &oprefs, Parts { keys: true, settings: true, launcher: true }, &names(), "20261219-140000").unwrap();
        assert_eq!(r["wroteKeys"], true);
        assert_eq!(r["wroteSettings"], true);
        assert_eq!(r["wroteLauncher"], true);
        // the game's file: the keys and options of the backup, its own graphics kept, a copy of it beside it
        let after = game_now(&oprefs, &names()).unwrap();
        let before = game_now(&prefs, &names()).unwrap();
        assert_eq!(after.keys, before.keys);
        assert_eq!(after.debug_keys, before.debug_keys);
        assert_eq!(after.key_map_name, before.key_map_name);
        assert_eq!(after.settings, before.settings);
        assert_eq!(after.profile, "Pilot Two", "the profile's own name stays: it is the game's name for the player");
        let again = std::fs::read_to_string(&oprefs).unwrap();
        assert!(again.contains("2560,1440,144"), "the other PC's adapter stays");
        assert!(r["backup"].as_str().unwrap().ends_with("Game.prefs.before-restore-20261219-140000"));
        assert_eq!(std::fs::read_to_string(r["backup"].as_str().unwrap()).unwrap(), prefs_b());
        // the launcher's: language, Discord, muted, mods put in; the folder of that PC kept
        let s: Value = serde_json::from_str(&std::fs::read_to_string(other.join("launcher").join("settings.json")).unwrap()).unwrap();
        assert_eq!(s["lang"], "ru");
        assert_eq!(s["discord"], true);
        assert_eq!(s["muted"], json!(["Annoying"]));
        assert_eq!(s["mods"], json!(["abc-123"]));
        assert_eq!(s["gameDir"], "D:\\FA");
        assert!(other.join("launcher").join("settings.json.before-restore-20261219-140000").is_file());
        // the page's choices come back for the page to put in its storage
        assert_eq!(r["page"]["size"], "2560x1440");
        // and a backup made from the restored PC equals the first (the same data, the made time aside)
        let second = serde_json::to_value(collect(&other, &oprefs, &names(), &page(), "2026-12-19 14:00:00", "0.21.2")).unwrap();
        let first: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(second["game"]["keys"], first["game"]["keys"]);
        assert_eq!(second["game"]["options"], first["game"]["options"]);
        assert_eq!(second["settings"]["muted"], first["settings"]["muted"]);
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&other);
    }

    #[test]
    fn unticked_parts_are_left_alone() {
        let (root, prefs) = setup("parts");
        let text = backup_text(&root, &prefs);
        let other = dir("parts-other");
        let oprefs = other.join("Game.prefs");
        std::fs::write(&oprefs, prefs_b()).unwrap();
        let before = std::fs::read_to_string(&oprefs).unwrap();
        // nothing ticked
        assert_eq!(apply(&text, &other, &oprefs, Parts { keys: false, settings: false, launcher: false }, &names(), "t").unwrap_err().0, "unticked");
        assert_eq!(std::fs::read_to_string(&oprefs).unwrap(), before);
        // only the settings: the keys stay
        apply(&text, &other, &oprefs, Parts { keys: false, settings: true, launcher: false }, &names(), "t1").unwrap();
        let g = game_now(&oprefs, &names()).unwrap();
        assert_eq!(g.keys, vec![("S".to_string(), "stop".to_string()), ("X".to_string(), "patrol".to_string())]);
        assert!(g.settings.iter().any(|(k, v)| k == "master_volume" && *v == Val::Num(70.0)));
        // the launcher not ticked: no settings file made
        assert!(!other.join("launcher").join("settings.json").exists());
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&other);
    }

    #[test]
    fn broken_and_foreign_files_are_refused_and_nothing_is_written() {
        let (root, prefs) = setup("refuse");
        let good = backup_text(&root, &prefs);
        let other = dir("refuse-other");
        let oprefs = other.join("Game.prefs");
        std::fs::write(&oprefs, prefs_b()).unwrap();
        let code = |t: &str| read(t, &names()).unwrap_err().0;
        // truncated, empty, text, a list
        assert_eq!(code(&good[..good.len() / 2]), "broken");
        assert_eq!(code(""), "broken");
        assert_eq!(code("hello"), "broken");
        assert_eq!(code("[1,2,3]"), "foreign");
        // other JSON and a copy with another type
        assert_eq!(code(r#"{"user":"x"}"#), "foreign");
        assert_eq!(code(&good.replace(FORMAT, "something-else")), "foreign");
        // no or a wrong version; a newer one
        assert_eq!(code(&good.replace("\"version\": 1", "\"version\": \"1\"")), "foreign");
        assert_eq!(code(&good.replace("\"version\": 1", "\"version\": 2")), "newer");
        // a game's own settings file
        assert_eq!(code(&prefs_a()), "prefs");
        // a backup with nothing in it
        assert_eq!(code(&json!({ "type": FORMAT, "version": 1 }).to_string()), "nothing");
        assert_eq!(code(&json!({ "type": FORMAT, "version": 1, "game": { "keys": { "Ctrl-Z": "no_such_action" } }, "settings": { "lang": "de" } }).to_string()), "nothing");
        // too big
        assert_eq!(code(&"x".repeat(MAX_FILE + 1)), "too_big");
        // through apply: the same refusals, the file as it was
        let before = std::fs::read_to_string(&oprefs).unwrap();
        for t in [&good[..good.len() / 3], "", &prefs_a()] {
            assert!(apply(t, &other, &oprefs, Parts { keys: true, settings: true, launcher: true }, &names(), "t").is_err());
        }
        assert_eq!(std::fs::read_to_string(&oprefs).unwrap(), before);
        assert!(!other.join("launcher").join("settings.json").exists());
        assert!(std::fs::read_dir(&other).unwrap().flatten().all(|e| !e.file_name().to_string_lossy().contains("before-restore")));
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&other);
    }

    #[test]
    fn every_field_is_checked_and_what_fails_is_left_out() {
        let doc = json!({
            "type": FORMAT, "version": 1, "made": "x\u{7}y", "launcher": "0.21.2",
            "game": {
                "profile": "P",
                "keys": { "A": "attack", "Ctrl-Y": "bad name; os.execute()", "bad key": "attack", "Z": "no_such_action", "S": "other_stop", "Q": 5 },
                "debugKeys": [],
                "keyMapName": "bad;name",
                "options": { "master_volume": 500, "fx_volume": 40, "painting": "maybe", "tooltips": "yes", "primary_adapter": "x", "tooltip_delay": 1.5, "music_volume": 0 }
            },
            "settings": { "lang": "de", "discord": "yes", "muted": ["a", 5, "b\u{0}c", "x".repeat(41)], "mods": ["ok-1", "no way", 7], "page": { "size": "huge", "showRes": 1, "hideModded": true, "unknown": 1, "theme": "<b>", "zoom": 9, "sounds": { "volume": 900 } } }
        });
        let p = read(&doc.to_string(), &names()).unwrap();
        let g = p.game.unwrap();
        assert_eq!(g.keys, vec![("A".to_string(), "attack".to_string()), ("S".to_string(), "stop".to_string())]);
        assert!(g.key_map_name.is_none());
        assert_eq!(g.options, vec![("fx_volume".to_string(), Val::Num(40.0)), ("music_volume".to_string(), Val::Num(0.0))]);
        assert_eq!(g.left_out, 4 + 1 + 5);
        let l = p.launcher.unwrap();
        assert_eq!(l.lang, None);
        assert_eq!(l.discord, None);
        assert_eq!(l.muted, Some(vec!["a".to_string(), "bc".to_string()]));
        assert_eq!(l.mods, Some(vec!["ok-1".to_string()]));
        assert_eq!(Value::Object(l.page.clone()), json!({ "hideModded": true }));
        assert_eq!(p.made, "xy");
        // a flood of keys is cut
        let mut keys = Map::new();
        for i in 0..(MAX_KEYS + 50) {
            keys.insert(format!("K{}", i), json!("attack"));
        }
        let p = read(&json!({ "type": FORMAT, "version": 1, "game": { "keys": keys } }).to_string(), &names()).unwrap();
        assert_eq!(p.game.as_ref().unwrap().keys.len(), MAX_KEYS);
        assert_eq!(p.game.unwrap().left_out, 50);
    }

    #[test]
    fn the_preview_says_what_would_change() {
        let (root, prefs) = setup("preview");
        let text = backup_text(&root, &prefs);
        let other = dir("preview-other");
        let oprefs = other.join("Game.prefs");
        std::fs::write(&oprefs, prefs_b()).unwrap();
        std::fs::write(other.join("launcher").join("settings.json"), json!({ "lang": "en", "muted": ["Old", "Annoying"] }).to_string()).unwrap();
        let p = read(&text, &names()).unwrap();
        let before = std::fs::read(&oprefs).unwrap();
        let r = preview(&p, &other, &oprefs, &names(), &json!({ "showRes": true, "size": "2560x1440" }));
        assert_eq!(r["ok"], true);
        assert_eq!(r["game"]["profile"], "Pilot One");
        assert_eq!(r["game"]["nowProfile"], "Pilot Two");
        // now: S stop, X patrol; file: A, C, M, Alt-E: 4 added, 2 that only this PC has are lost
        assert_eq!(r["game"]["keys"]["file"], 4);
        assert_eq!(r["game"]["keys"]["now"], 2);
        assert_eq!(r["game"]["keys"]["addedN"], 4);
        assert_eq!(r["game"]["keys"]["removedN"], 2);
        assert_eq!(r["game"]["keys"]["changedN"], 0);
        assert_eq!(r["game"]["debugKeys"]["addedN"], 1);
        // options: keyboard_pan_speed 10 -> 120, master_volume 20 -> 70, tooltips true -> false, others new
        let changed = r["game"]["settings"]["changed"].as_array().unwrap();
        let pan = changed.iter().find(|c| c["key"] == "keyboard_pan_speed").unwrap();
        assert_eq!(pan["now"], 10);
        assert_eq!(pan["will"], 120);
        assert!(changed.iter().any(|c| c["key"] == "wheel_sensitivity" && c["now"].is_null()));
        assert_eq!(r["launcher"]["lang"], json!({ "now": "en", "will": "ru" }));
        assert_eq!(r["launcher"]["muted"]["differs"], true);
        assert_eq!(r["launcher"]["page"]["changed"].as_array().unwrap().iter().filter(|x| *x == "size").count(), 0);
        assert!(r["launcher"]["page"]["changed"].as_array().unwrap().iter().any(|x| x == "showRes"));
        // looking changes nothing
        assert_eq!(std::fs::read(&oprefs).unwrap(), before);
        assert!(!other.join("launcher").join("settings.json.before-restore-t").exists());
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&other);
    }

    #[test]
    fn a_backup_with_no_game_file_and_a_restore_with_none() {
        let root = dir("nogame");
        std::fs::write(root.join("launcher").join("settings.json"), json!({ "lang": "ru" }).to_string()).unwrap();
        let prefs = root.join("nothing-here").join("Game.prefs");
        let text = serde_json::to_string(&collect(&root, &prefs, &names(), &json!({}), "t", "0.21.2")).unwrap();
        let v: Value = serde_json::from_str(&text).unwrap();
        assert!(v.get("game").is_none());
        assert_eq!(v["settings"]["lang"], "ru");
        // a restore of a file with a game part onto a PC with no game file: refused for the game's part, the file untouched
        let (root2, prefs2) = setup("nogame-src");
        let full = backup_text(&root2, &prefs2);
        let r = apply(&full, &root, &prefs, Parts { keys: true, settings: true, launcher: false }, &names(), "t").unwrap_err();
        assert_eq!(r.0, "no_ours");
        assert!(!prefs.exists());
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&root2);
    }

    #[test]
    fn the_backup_is_written_whole_to_the_chosen_file_and_never_over_the_games_own() {
        let (root, prefs) = setup("write");
        let target = root.join("chosen").join("my settings.json");
        std::fs::create_dir_all(target.parent().unwrap()).unwrap();
        std::fs::write(&target, "old").unwrap();
        let r = backup_to(&target, &root, &prefs, &names(), &page(), "2026-12-19 14:00:00", "0.21.2").unwrap();
        assert_eq!(r["ok"], true);
        assert_eq!(r["keys"], 5);
        assert!(r["options"].as_u64().unwrap() >= 5);
        let text = std::fs::read_to_string(&target).unwrap();
        assert!(read(&text, &names()).is_ok());
        assert!(!target.with_file_name("my settings.json.tmp").exists());
        // not over the game's file, the launcher's settings, the account or the online file
        for p in [prefs.clone(), root.join("launcher").join("settings.json"), root.join("launcher").join("account.json"), root.join("elsewhere").join("Game.prefs")] {
            assert_eq!(backup_to(&p, &root, &prefs, &names(), &page(), "t", "0.21.2").unwrap_err().0, "own_file", "{}", p.display());
        }
        assert_eq!(std::fs::read_to_string(&prefs).unwrap(), prefs_a());
        // a folder that is not there: an error, nothing made
        let e = backup_to(&root.join("no").join("such").join("x.json"), &root, &prefs, &names(), &page(), "t", "0.21.2").unwrap_err();
        assert_eq!(e.0, "write");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_names_of_the_file_and_its_time() {
        assert_eq!(default_name("20261219-143005"), "Reforged-settings-2026-12-19.json");
        assert_eq!(default_name("junk"), "Reforged-settings.json");
        assert_eq!(made_text("20261219-143005"), "2026-12-19 14:30:05");
    }

    #[test]
    fn the_bundled_key_names_judge_a_real_backup() {
        // (the real list of this game's actions: a key bound to one of them is kept)
        let n = Names::bundled();
        let doc = json!({ "type": FORMAT, "version": 1, "game": { "keys": { "A": "attack" } } });
        assert!(n.len() > 100);
        assert_eq!(read(&doc.to_string(), &n).unwrap().game.unwrap().keys, vec![("A".to_string(), "attack".to_string())]);
    }

    // (fix-hotkeys, TODO 38) the hotkey preset and the player's own build keys go with the backup and come back; the preset in use on the other PC
    // keeps its own keys aside; a backup made before this restores as it did
    #[test]
    fn the_hotkey_preset_and_its_build_keys_travel() {
        let n = Names::bundled();
        let d = dir("layout");
        let (a, b) = (d.join("a.prefs"), d.join("b.prefs"));
        std::fs::write(&a, "profile = { profiles = { { Name = 'One', UserKeyMap = { E = 'reclaim' }, options = { reforged_hotkeys = 'hotbuild' }, ReforgedHotkeys = { presets = {\
                            hotbuild = { build = { A = 'reforged_hb_intel', Z = 'reclaim' }, unit = { A = 'reforged_hu_t1_scout' } } } } } } }\n").unwrap();
        let theirs = "profile = { profiles = { { Name = 'Two', UserKeyMap = { E = 'attack' }, UserKeyMapRemasterActions = { 'remaster_stats' }, options = { reforged_hotkeys = 'alt', master_volume = 5 },\
                      ReforgedHotkeys = { current = 'alt', presets = { alt = { build = { R = 'reforged_hb_power' } }, hotbuild = { orders = { E = 'move' }, unit = { Q = 'reforged_hu_t1_tank' } } } } } } }\n";
        std::fs::write(&b, theirs).unwrap();
        let text = collect(&d, &a, &n, &json!({}), "now", "x").to_string();
        let v: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(v["game"]["layout"], json!({ "name": "hotbuild", "build": { "A": "reforged_hb_intel" }, "unit": { "A": "reforged_hu_t1_scout" } }), "only build keys");
        let p = read(&text, &n).unwrap();
        let r = preview(&p, &d, &b, &n, &json!({}));
        assert_eq!((&r["game"]["layout"], &r["game"]["buildKeys"]), (&json!("hotbuild"), &json!(2)));
        let parts = Parts { keys: true, settings: false, launcher: false };
        assert_eq!(apply(&text, &d, &b, parts, &n, "t1").unwrap()["wroteKeys"], true);
        let now = game_now(&b, &n).unwrap();
        assert_eq!(now.layout, game_now(&a, &n).unwrap().layout);
        assert_eq!(now.keys, vec![("E".to_string(), "reclaim".to_string())]);
        let out = std::fs::read_to_string(&b).unwrap();
        assert!(out.contains("master_volume = 5") && out.contains("reforged_hotkeys = \"hotbuild\"") && out.contains("current = \"hotbuild\""), "{}", out);
        assert!(out.contains("E = \"attack\"") && out.contains("R = \"reforged_hb_power\"") && out.contains("seen = {"), "the preset that was in use is kept aside: {}", out);
        assert!(!out.contains("\"move\"") && !out.contains("reforged_hu_t1_tank"), "{}", out);
        // a backup without the layout (made before this), and one with a layout this game has not
        for change in [None, Some("no_such")] {
            let mut old = v.clone();
            match change {
                None => { old["game"].as_object_mut().unwrap().remove("layout"); }
                Some(x) => old["game"]["layout"]["name"] = json!(x),
            }
            std::fs::write(&b, theirs).unwrap();
            apply(&old.to_string(), &d, &b, parts, &n, "t2").unwrap();
            let out = std::fs::read_to_string(&b).unwrap();
            assert!(out.contains("reforged_hotkeys = \"alt\"") && out.contains("E = \"reclaim\"") && out.contains("R = \"reforged_hb_power\""), "{}", out);
        }
        let _ = std::fs::remove_dir_all(&d);
    }
}
