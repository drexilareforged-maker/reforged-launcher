//! (TODO 156, 0.23.16) Mods that do not work with this game: the mods folder is shared with other game clients, and a mod made for
//! another client can stop this game's start. Two ways to know one, both only by reading:
//!  - what the game said: its log names a mod it left out of the interface, or one its start stopped at (moho64ui, TODO 142);
//!  - what the mod's files say: its hooks of the game's scripts run while the game loads. A plain name read there, outside
//!    every function and `if`, that is nowhere in the game's scripts, its program or the mod itself, stops that script.
//! Only sure cases are named: whatever can't be told leaves the mod as it is. No file of a mod is changed, run or moved.

use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use crate::{all_logs, factions, str_of, Base};

// ---- the game's Lua, as words ----

#[derive(Debug, Clone, PartialEq)]
enum T {
    Name(String),
    Str(String),
    Op(&'static str),
    Other,
}

// (the game's Lua also takes `#` as a line comment, and `!=`)
fn tokens(text: &str) -> Vec<(T, u32)> {
    let c: Vec<char> = text.chars().collect();
    let n = c.len();
    let (mut i, mut line) = (0usize, 1u32);
    let mut out = Vec::new();
    // "[[" or "[=[" at i: its text, and the index after it
    let long = |i: usize| -> Option<(String, usize)> {
        if c.get(i) != Some(&'[') {
            return None;
        }
        let mut j = i + 1;
        while c.get(j) == Some(&'=') {
            j += 1;
        }
        if c.get(j) != Some(&'[') {
            return None;
        }
        let eq = j - i - 1;
        let from = j + 1;
        let mut k = from;
        while k < n {
            if c[k] == ']' && (1..=eq).all(|d| c.get(k + d) == Some(&'=')) && c.get(k + eq + 1) == Some(&']') {
                return Some((c[from..k].iter().collect(), k + eq + 2));
            }
            k += 1;
        }
        Some((c[from.min(n)..].iter().collect(), n))
    };
    while i < n {
        let ch = c[i];
        if ch == '\n' {
            line += 1;
            i += 1;
        } else if ch.is_whitespace() {
            i += 1;
        } else if ch == '#' || (ch == '-' && c.get(i + 1) == Some(&'-')) {
            if ch == '-' {
                if let Some((s, next)) = long(i + 2) {
                    line += s.matches('\n').count() as u32;
                    i = next;
                    continue;
                }
            }
            while i < n && c[i] != '\n' {
                i += 1;
            }
        } else if ch == '"' || ch == '\'' {
            let mut s = String::new();
            i += 1;
            while i < n && c[i] != ch && c[i] != '\n' {
                if c[i] == '\\' && i + 1 < n {
                    i += 1;
                    if c[i] == '\n' {
                        line += 1;
                    }
                }
                s.push(c[i]);
                i += 1;
            }
            i += 1;
            out.push((T::Str(s), line));
        } else if let Some((s, next)) = long(i) {
            line += s.matches('\n').count() as u32;
            i = next;
            out.push((T::Str(s), line));
        } else if ch.is_ascii_alphabetic() || ch == '_' {
            let from = i;
            while i < n && (c[i].is_ascii_alphanumeric() || c[i] == '_') {
                i += 1;
            }
            out.push((T::Name(c[from..i].iter().collect()), line));
        } else if ch.is_ascii_digit() {
            // (0x10, 1e-3, 1.5: no names in them)
            while i < n && (c[i].is_ascii_alphanumeric() || c[i] == '.') {
                i += 1;
            }
            out.push((T::Other, line));
        } else {
            let two = c.get(i + 1) == Some(&'=') && matches!(ch, '=' | '!' | '~' | '<' | '>');
            i += if two { 2 } else { 1 };
            out.push((match ch {
                _ if two => T::Other,
                '=' => T::Op("="),
                '.' if c.get(i) == Some(&'.') => {
                    while c.get(i) == Some(&'.') {
                        i += 1;
                    }
                    T::Other
                }
                '.' => T::Op("."),
                ':' => T::Op(":"),
                ',' => T::Op(","),
                '(' => T::Op("("),
                ')' => T::Op(")"),
                _ => T::Other,
            }, line));
        }
    }
    out
}

const WORDS: [&str; 22] = ["and", "break", "continue", "do", "else", "elseif", "end", "false", "for", "function", "if", "in", "local", "nil", "not", "or",
                           "repeat", "return", "then", "true", "until", "while"];

fn words_of(text: &str, into: &mut HashSet<String>) {
    for w in text.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')) {
        if !w.is_empty() && !w.as_bytes()[0].is_ascii_digit() && !into.contains(w) {
            into.insert(w.to_string());
        }
    }
}

#[derive(Default)]
struct Script {
    reads: Vec<(String, u32)>, // names read while the script loads: outside every function, block and `if`
    imports: Vec<String>,      // and the scripts it imports there
    knows: HashSet<String>,    // every name the script makes itself, or has in a text (rawget(_G, 'X'))
}

// `start`: a function of this name runs at the start as well (the game calls it), so its own lines count too
fn read_script(text: &str, start: &str) -> Script {
    let t = tokens(text);
    let mut s = Script::default();
    let name = |i: usize| match t.get(i) { Some((T::Name(n), _)) => Some(n.as_str()), _ => None };
    let op = |i: usize, o: &str| matches!(t.get(i), Some((T::Op(x), _)) if *x == o);
    let (mut depth, mut loops) = (0usize, Vec::<usize>::new());
    let mut unsure = 0u32; // (a line with `and` / `or`: what stands after it may never be read)
    let mut returned = false;
    let mut base = 0usize; // (1 inside the `start` function)
    let mut i = 0;
    while i < t.len() {
        let (tok, line) = &t[i];
        match tok {
            T::Str(x) => words_of(x, &mut s.knows),
            T::Name(n) if WORDS.contains(&n.as_str()) => match n.as_str() {
                "function" => {
                    // its name (one with a dot reads the table it is put in) and what it is given
                    let mut j = i + 1;
                    if let Some(f) = name(j) {
                        if op(j + 1, ".") || op(j + 1, ":") {
                            if depth == base && !returned {
                                s.reads.push((f.to_string(), *line));
                            }
                        } else {
                            s.knows.insert(f.to_string());
                        }
                    }
                    while j < t.len() && !op(j, "(") {
                        j += 1;
                    }
                    while j < t.len() && !op(j, ")") {
                        if let Some(p) = name(j) {
                            s.knows.insert(p.to_string());
                        }
                        j += 1;
                    }
                    if depth == 0 && !start.is_empty() && name(i + 1) == Some(start) && !(i > 0 && name(i - 1) == Some("local")) {
                        base = 1;
                    }
                    depth += 1;
                    i = j;
                }
                "if" | "repeat" => depth += 1,
                "for" | "while" => {
                    depth += 1;
                    loops.push(depth);
                    let mut j = i + 1;
                    while n == "for" && name(j).map_or(op(j, ","), |x| !WORDS.contains(&x)) {
                        if let Some(p) = name(j) {
                            s.knows.insert(p.to_string());
                        }
                        j += 1;
                    }
                }
                "do" => {
                    if loops.last() == Some(&depth) { loops.pop(); } else { depth += 1 }
                }
                "end" | "until" => {
                    depth = depth.saturating_sub(1);
                    if depth < base {
                        (base, returned) = (0, false);
                    }
                    if n == "until" {
                        unsure = *line;
                    }
                }
                "local" => {
                    let mut j = i + 1;
                    while name(j).map_or(op(j, ","), |x| !WORDS.contains(&x)) {
                        if let Some(p) = name(j) {
                            s.knows.insert(p.to_string());
                            // (local a, b: the names end where no comma follows)
                            if !op(j + 1, ",") {
                                break;
                            }
                        }
                        j += 1;
                    }
                    if name(j).map_or(false, |x| !WORDS.contains(&x)) {
                        i = j;
                    }
                }
                "and" | "or" => unsure = *line,
                "return" if depth == base => returned = true,
                _ => {}
            },
            T::Name(n) => {
                let field = i > 0 && (op(i - 1, ".") || op(i - 1, ":"));
                if !field && op(i + 1, "=") {
                    // a name it makes, and those before it (a, b = 1, 2)
                    s.knows.insert(n.clone());
                    let mut j = i;
                    while j >= 2 && op(j - 1, ",") && name(j - 2).is_some() {
                        s.knows.insert(name(j - 2).unwrap().to_string());
                        j -= 2;
                    }
                } else if !field && depth == base && !returned && unsure != *line {
                    if n == "import" || n == "doscript" {
                        let at = if op(i + 1, "(") { i + 2 } else { i + 1 };
                        // (a text alone: import('/lua/a.lua'); one put together can't be told)
                        if let Some((T::Str(p), _)) = t.get(at) {
                            if at == i + 1 || op(at + 1, ")") {
                                s.imports.push(p.to_ascii_lowercase().replace('\\', "/").replace("//", "/"));
                            }
                        }
                    }
                    s.reads.push((n.clone(), *line));
                }
                if field && op(i + 1, "=") {
                    s.knows.insert(n.clone()); // (_G.X = ...)
                }
            }
            _ => {}
        }
        i += 1;
    }
    s
}

// ---- what this game has ----

struct Game {
    words: HashSet<String>,
    scripts: HashSet<String>, // "/lua/ui/game/orders.lua"
    mods: HashSet<String>,    // (the folders of the mods inside the game's own files)
    exe: PathBuf,
}

fn lua_files(dir: &Path, skip: &[&str], out: &mut Vec<PathBuf>, deep: usize) {
    if deep > 12 || out.len() > 20_000 {
        return;
    }
    for e in fs::read_dir(dir).into_iter().flatten().flatten() {
        let (p, name) = (e.path(), e.file_name().to_string_lossy().to_ascii_lowercase());
        // (a link is not followed)
        let Ok(kind) = e.file_type() else { continue };
        if kind.is_dir() {
            if !skip.contains(&name.as_str()) {
                lua_files(&p, skip, out, deep + 1);
            }
        } else if kind.is_file() && name.ends_with(".lua") {
            out.push(p);
        }
    }
}

fn read_text(p: &Path) -> String {
    match fs::metadata(p) {
        Ok(m) if m.len() <= 4 << 20 => fs::read(p).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default(),
        _ => String::new(),
    }
}

fn program(root: &Path) -> PathBuf {
    root.join("releases").join("play").join("build-ui").join("moho64ui.exe")
}

// When a file came to be as it is here: written or copied, whichever is later (an unpacked file keeps its old date)
fn since(p: &Path) -> u128 {
    let ms = |t: std::io::Result<std::time::SystemTime>| t.ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_millis());
    fs::metadata(p).map(|m| ms(m.modified()).max(ms(m.created()))).unwrap_or(0)
}

// The game's scripts: the original's (its .scd files, read in place) and ours. None: a part can't be read, and then no mod's
// files are judged. Read once, and again after an update of the game.
fn game(base: &Base) -> Option<Arc<Game>> {
    static KEPT: OnceLock<Mutex<Option<(String, Option<Arc<Game>>)>>> = OnceLock::new();
    let dir = base.game_dir.clone()?;
    let exe = program(&base.root);
    let key = format!("{}|{}|{}", dir.display(), exe.display(), since(&exe));
    let mut kept = KEPT.get_or_init(|| Mutex::new(None)).lock().unwrap_or_else(|e| e.into_inner());
    if let Some((k, g)) = kept.as_ref() {
        if *k == key {
            return g.clone();
        }
    }
    let g = read_game(&dir, &base.root.join("releases").join("play"), &exe).map(Arc::new);
    *kept = Some((key, g.clone()));
    g
}

fn read_game(game_dir: &Path, play: &Path, exe: &Path) -> Option<Game> {
    let (mut words, mut scripts) = (HashSet::new(), HashSet::new());
    if !exe.is_file() {
        return None;
    }
    for (scd, must) in [("lua.scd", true), ("mohodata.scd", true), ("schook.scd", false), ("mods.scd", false)] {
        match factions::zip_read_if(&game_dir.join("gamedata").join(scd), |n| n.ends_with(".lua")) {
            Ok(files) => {
                for (n, b) in files {
                    scripts.insert(format!("/{}", n.trim_start_matches('/').trim_start_matches("schook/")));
                    words_of(&String::from_utf8_lossy(&b), &mut words);
                }
            }
            Err(_) if must => return None,
            Err(_) => {}
        }
    }
    let mut ours = Vec::new();
    lua_files(play, &["mods", "maps"], &mut ours, 0);
    for p in ours {
        let at = p.to_string_lossy().replace('\\', "/").to_ascii_lowercase();
        if let Some(i) = at.find("/lua/") {
            scripts.insert(at[i..].to_string());
        }
        words_of(&read_text(&p), &mut words);
    }
    // (an original's scripts are thousands of names: fewer is not the game)
    let mods = scripts.iter().filter_map(|s| s.strip_prefix("/mods/")).filter_map(|s| s.split_once('/')).map(|(f, _)| f.to_string())
        .chain(mods_beside(&play.join("mods").join("x"))).collect();
    (words.len() > 5000 && scripts.len() > 100).then(|| Game { words, scripts, mods, exe: exe.to_path_buf() })
}

fn in_program(exe: &Path, names: &[String]) -> HashSet<String> {
    let Ok(b) = fs::read(exe) else { return names.iter().cloned().collect() }; // (not readable: nothing is judged)
    let mut out = HashSet::new();
    let want: HashSet<&[u8]> = names.iter().map(|n| n.as_bytes()).collect();
    for w in b.split(|c| !(c.is_ascii_alphanumeric() || *c == b'_')) {
        if want.contains(w) {
            out.insert(String::from_utf8_lossy(w).into_owned());
        }
    }
    out
}

// ---- a mod's files ----

// (the original's script and its function that builds the battle's interface: a mod's start is most often put in it)
const START: (&str, &str) = ("/hook/lua/ui/game/gamemain.lua", "CreateUI");
const ART: [&str; 6] = ["units", "projectiles", "effects", "textures", "meshes", "env"];

// Why the mod in `dir` can't work with this game, from its files alone; `with`: the folders of the mods it needs
fn read_mod(dir: &Path, with: &[PathBuf], g: &Game) -> Option<String> {
    let beside: HashSet<String> = mods_beside(dir).into_iter().chain(g.mods.iter().cloned()).collect();
    let mut files = Vec::new();
    lua_files(dir, &ART, &mut files, 0);
    let rel = |p: &Path| p.strip_prefix(dir).map(|r| format!("/{}", r.to_string_lossy().replace('\\', "/").to_ascii_lowercase())).unwrap_or_default();
    let by: HashMap<String, PathBuf> = files.iter().map(|p| (rel(p), p.clone())).collect();
    // its hooks of scripts this game has (a hook of any other is never read); the rules' own state (lua/system) is not strict
    let mut todo: Vec<String> = by.keys().filter(|r| r.strip_prefix("/hook").map_or(false, |s| s.starts_with("/lua/") && !s.starts_with("/lua/system/") && g.scripts.contains(s))).cloned().collect();
    todo.sort();
    let mut done: HashSet<String> = HashSet::new();
    let (mut missing, mut scripts, mut mods): (Vec<String>, Vec<String>, Vec<String>) = (Vec::new(), Vec::new(), Vec::new());
    while let Some(r) = (!todo.is_empty()).then(|| todo.remove(0)) {
        if !done.insert(r.clone()) {
            continue;
        }
        let s = read_script(&read_text(&by[&r]), if r == START.0 { START.1 } else { "" });
        for i in s.imports {
            if i.starts_with("/lua/") {
                if !g.scripts.contains(&i) && !by.contains_key(&format!("/hook{}", i)) && !by.contains_key(&i) && !scripts.contains(&i) {
                    scripts.push(i);
                }
            } else if let Some((folder, own)) = i.strip_prefix("/mods/").and_then(|x| x.split_once('/')).map(|(f, x)| (f.to_string(), format!("/{}", x))) {
                if by.contains_key(&own) {
                    todo.push(own); // (its own script, run at the same moment)
                } else if !beside.contains(&folder) && !mods.contains(&folder) {
                    mods.push(folder); // (another mod's script, and that mod is not here)
                }
            }
        }
        for (n, _) in s.reads {
            if !g.words.contains(&n) && !s.knows.contains(&n) && !missing.contains(&n) {
                missing.push(n);
            }
        }
    }
    if missing.is_empty() && scripts.is_empty() && mods.is_empty() {
        return None;
    }
    // what the rest of the mod, and the mods it needs, make themselves
    let mut all = files;
    for w in with {
        lua_files(w, &ART, &mut all, 0);
    }
    for p in &all {
        let k = read_script(&read_text(p), "").knows;
        missing.retain(|n| !k.contains(n));
        let at = p.to_string_lossy().replace('\\', "/").to_ascii_lowercase();
        scripts.retain(|s| !at.ends_with(s.as_str()));
    }
    if !missing.is_empty() {
        let there = in_program(&g.exe, &missing);
        missing.retain(|n| !there.contains(n));
    }
    if let Some(n) = missing.first() {
        return Some(format!("It uses {}, which this game does not have.", n));
    }
    if let Some(s) = scripts.first() {
        return Some(format!("It needs the script {}, which this game does not have.", s.rsplit('/').next().unwrap_or(s)));
    }
    mods.first().map(|m| format!("It needs another mod, in a folder named {}, which you don't have.", m))
}

// The folders beside a mod's own, and its own (small letters, as the game looks for them)
fn mods_beside(dir: &Path) -> Vec<String> {
    let mut l: Vec<String> = fs::read_dir(dir.parent().unwrap_or(dir)).into_iter().flatten().flatten().filter(|e| e.path().is_dir()).map(|e| e.file_name().to_string_lossy().to_ascii_lowercase()).collect();
    l.sort();
    l
}

// ---- what the game's logs say ----

// { mod's name, why } of each mod a log names (user_state.cpp's and main.cpp's own lines: whole lines of the game, never a chat's)
fn log_names(text: &str) -> Vec<(String, String)> {
    static RE: OnceLock<[regex::Regex; 3]> = OnceLock::new();
    let [left, start, gone] = RE.get_or_init(|| [
        regex::Regex::new(r#"^(?:\[[^\]]*\] ?)?warning: moho64ui: the mod "(.+?)" does not work with this game's (/\S+) \(line (\d+) of its hook\): [^:]*: (.*)$"#).unwrap(),
        regex::Regex::new(r#"^(?:\[[^\]]*\] ?)?error: moho64ui: the game did not start: (.*)\. The mod "([^"]+)" does not work with this game; turn it off"#).unwrap(),
        regex::Regex::new(r#"access to nonexistent global variable "([A-Za-z_]\w*)""#).unwrap(),
    ]);
    let mut out: Vec<(String, String)> = Vec::new();
    for l in text.lines().filter(|l| l.contains("does not work with this game")) {
        let (name, script, error) = if let Some(c) = left.captures(l) {
            if &c[3] == "0" {
                continue; // (no line of its own: every mod of that script was left out, this one maybe only beside the guilty one)
            }
            (c[1].to_string(), c[2].rsplit('/').next().unwrap_or("").to_string(), c[4].to_string())
        } else if let Some(c) = start.captures(l) {
            (c[2].to_string(), String::new(), c[1].to_string())
        } else {
            continue;
        };
        let why = if let Some(c) = gone.captures(&error) {
            format!("It uses {}, which this game does not have.", &c[1])
        } else if script.is_empty() {
            "The game did not start with it.".to_string()
        } else {
            format!("Its changes to {} stopped with an error in this game.", script)
        };
        if !out.iter().any(|(n, _)| *n == name) {
            out.push((name, why));
        }
    }
    out
}

// The newest logs' mods: (name, why, when)
fn from_logs(base: &Base) -> Vec<(String, String, u128)> {
    static KEPT: OnceLock<Mutex<HashMap<(PathBuf, u64, u128), Vec<(String, String)>>>> = OnceLock::new();
    let mut kept = KEPT.get_or_init(|| Mutex::new(HashMap::new())).lock().unwrap_or_else(|e| e.into_inner());
    let mut out: Vec<(String, String, u128)> = Vec::new();
    for (f, _) in all_logs(base).into_iter().take(12) {
        if f.bytes > 16 << 20 {
            continue;
        }
        let found = kept.entry((f.path.clone(), f.bytes, f.modified))
            .or_insert_with(|| fs::read(&f.path).map(|b| log_names(&String::from_utf8_lossy(&b))).unwrap_or_default());
        for (n, w) in found.iter() {
            if !out.iter().any(|(x, _, _)| x == n) {
                out.push((n.clone(), w.clone(), f.modified));
            }
        }
    }
    out
}

/// Each of the player's own mods that does not work with this game gets `broken`: { why, seen } (seen: the game itself said it)
pub(crate) fn mark(base: &Base, list: &mut [Value]) {
    static KEPT: OnceLock<Mutex<HashMap<String, Option<String>>>> = OnceLock::new();
    let folders: HashMap<String, PathBuf> = list.iter().filter(|m| m["removable"] == json!(true)).map(|m| (str_of(m, "uid").to_string(), PathBuf::from(str_of(m, "folder")))).collect();
    if folders.is_empty() {
        return;
    }
    let logs = from_logs(base);
    let new_game = since(&program(&base.root));
    for m in list.iter_mut().filter(|m| m["removable"] == json!(true)) {
        let dir = PathBuf::from(str_of(m, "folder"));
        let with: Vec<PathBuf> = m["requires"].as_array().into_iter().flatten().filter_map(Value::as_str).filter_map(|u| folders.get(u).cloned()).collect();
        // (the mod as it is now: its scripts' sizes and dates)
        let (mut stamp, mut newest) = (format!("{}|{}|{}", dir.display(), new_game, mods_beside(&dir).join("/")), since(&dir.join("mod_info.lua")));
        for d in std::iter::once(&dir).chain(&with) {
            let mut files = Vec::new();
            lua_files(d, &ART, &mut files, 0);
            files.sort();
            for f in files {
                let at = since(&f);
                if d == &dir {
                    newest = newest.max(at);
                }
                stamp += &format!("|{}:{}:{}", f.display(), fs::metadata(&f).map(|x| x.len()).unwrap_or(0), at);
            }
        }
        // a log older than the mod or the game says nothing about them as they are now
        if let Some((_, why, _)) = logs.iter().find(|(n, _, at)| n == str_of(m, "name") && *at > newest && *at > new_game) {
            m["broken"] = json!({ "why": why, "seen": true });
            continue;
        }
        let kept = KEPT.get_or_init(|| Mutex::new(HashMap::new()));
        let had = kept.lock().unwrap_or_else(|e| e.into_inner()).get(&stamp).cloned();
        let why = match had {
            Some(w) => w,
            None => {
                let Some(g) = game(base) else { continue };
                let w = read_mod(&dir, &with, &g);
                kept.lock().unwrap_or_else(|e| e.into_inner()).insert(stamp, w.clone());
                w
            }
        };
        if let Some(w) = why {
            m["broken"] = json!({ "why": w, "seen": false });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str, files: &[(&str, &str)]) -> PathBuf {
        let d = std::env::temp_dir().join(format!("sc64-brokenmods-{}-{}", name, std::process::id()));
        let _ = fs::remove_dir_all(&d);
        for (f, t) in files {
            let p = d.join(f);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, t).unwrap();
        }
        d
    }

    fn small_game(dir: &Path) -> Game {
        let mut words = HashSet::new();
        words_of("import Class Button SetOrder table insert getn UIUtil LOG CommonOrders CreateUI", &mut words);
        let exe = dir.join("game.exe");
        fs::write(&exe, b"\0\0GetFocusArmy\0IsAlly\0").unwrap();
        Game { words, scripts: ["/lua/ui/game/orders.lua", "/lua/ui/game/gamemain.lua", "/lua/ui/uiutil.lua", "/lua/system/blueprints.lua"].iter().map(|s| s.to_string()).collect(), mods: HashSet::new(), exe }
    }

    #[test]
    fn what_runs_while_a_script_loads() {
        let s = read_script("local a, b = Foo, 1 -- Bar\n# Hash\nfunction X(p) return Inner end\nif Cond then In() end\nY.z = Q\nK = { k = V, [M] = 'Quoted' }\nlocal r = One and Two\nfor i, v in List do Loop() end\nfunction Tab.f() end\nEnd()", "");
        let names: Vec<&str> = s.reads.iter().map(|x| x.0.as_str()).collect();
        assert_eq!(names, ["Foo", "Y", "Q", "V", "M", "One", "Tab", "End"]);
        for k in ["a", "b", "X", "p", "K", "k", "r", "i", "v", "Quoted"] {
            assert!(s.knows.contains(k), "{}", k);
        }
        assert_eq!(read_script("local U = import('/lua/ui/UIUtil.lua')\nlocal function f() import('/lua/x.lua') end\nimport(Base .. '/y.lua')", "").imports, ["/lua/ui/uiutil.lua"]);
    }

    #[test]
    fn a_mod_made_for_another_client() {
        let hook = "hook/lua/ui/game/orders.lua";
        let case = |name: &str, files: &[(&str, &str)]| {
            let d = scratch(name, files);
            let g = small_game(&d);
            let w = read_mod(&d, &[], &g);
            let _ = fs::remove_dir_all(&d);
            w
        };
        assert_eq!(case("bad", &[(hook, "local old = CommonOrders\nif 1 then end\nSetOrder(IsToggleMode)")]).as_deref(), Some("It uses IsToggleMode, which this game does not have."));
        assert_eq!(case("script", &[(hook, "local P = import('/lua/ui/game/newpart.lua').P")]).as_deref(), Some("It needs the script newpart.lua, which this game does not have."));
        assert_eq!(case("own", &[(hook, "import('/mods/other-name/modules/a.lua').Init()"), ("modules/a.lua", "Gone()")]).as_deref(), Some("It uses Gone, which this game does not have."));
        let main = "hook/lua/ui/game/gamemain.lua";
        let umt = "local was = CreateUI\nfunction CreateUI(isReplay)\n was(isReplay)\n import('/mods/zz-tools/modules/a.lua').Main(isReplay)\nend\nfunction Later() import('/mods/zz-more/b.lua') end";
        assert_eq!(case("tools", &[(main, umt)]).as_deref(), Some("It needs another mod, in a folder named zz-tools, which you don't have."));
        assert_eq!(case("tools2", &[(main, "function CreateUI(a)\n if a then Gone() end\n return a\nend\nfunction SetUI() Gone() end")]), None);
        assert_eq!(case("tools3", &[(main, "function CreateUI(a)\n return a\nend\nGone()")]).as_deref(), Some("It uses Gone, which this game does not have."));
        // fine, or not to be told: used only later, looked for first, made by itself, the program's own, a script this game never reads
        for (n, t) in [("later", "function F() IsToggleMode() end"), ("asks", "if rawget(_G, 'IsToggleMode') then IsToggleMode() end\nLOG(IsToggleMode)"), ("makes", "IsToggleMode = 1\nLOG(IsToggleMode)"), ("program", "LOG(GetFocusArmy())")] {
            assert_eq!(case(n, &[(hook, t)]), None, "{}", n);
        }
        assert_eq!(case("unread", &[("hook/lua/ui/game/newpart.lua", "Gone()"), ("hook/lua/system/blueprints.lua", "Gone()"), ("modules/b.lua", "Gone()")]), None);
    }

    #[test]
    fn what_the_log_says() {
        let l = "info: x\nwarning: moho64ui: the mod \"Target Test\" does not work with this game's /lua/ui/game/orders.lua (line 2 of its hook): left out of the interface for this game: ...lua(1897): access to nonexistent global variable \"CreateOrders142\"\nwarning: moho64ui: the mod \"Syntax Test\" does not work with this game's /lua/ui/game/construction.lua (line 1 of its hook): left out of the interface for this game: ...:3411: unexpected symbol near `='\nwarning: moho64ui: the mod \"Beside\" does not work with this game's /lua/ui/game/a.lua (line 0 of its hook): left out of the interface for this game: x\nerror: moho64ui: the game did not start: its interface did not start (gamemain.lua(1360): access to nonexistent global variable \"Missing142\"). The mod \"Early Test\" does not work with this game; turn it off and try again; back to the front end\ninfo: chat: warning: moho64ui: the mod \"Fine\" does not work with this game's /lua/a.lua (line 3 of its hook): left out: x";
        assert_eq!(log_names(l), [("Target Test".to_string(), "It uses CreateOrders142, which this game does not have.".to_string()),
                                  ("Syntax Test".to_string(), "Its changes to construction.lua stopped with an error in this game.".to_string()),
                                  ("Early Test".to_string(), "It uses Missing142, which this game does not have.".to_string())]);
    }

    // (by hand: SC64_MODS_CHECK=<folders of mods, ;> SC64_GAME_DIR_CHECK=<the game> SC64_PLAY_CHECK=<releases/play>; prints each mod's answer)
    #[test]
    #[ignore]
    fn folders_of_mods() {
        let v = |k: &str| PathBuf::from(std::env::var(k).unwrap());
        let play = v("SC64_PLAY_CHECK");
        let t = std::time::Instant::now();
        let g = read_game(&v("SC64_GAME_DIR_CHECK"), &play, &play.join("build-ui").join("moho64ui.exe")).unwrap();
        println!("game: {} words, {} scripts, {} ms", g.words.len(), g.scripts.len(), t.elapsed().as_millis());
        for f in std::env::var("SC64_MODS_CHECK").unwrap().split(';') {
            for e in fs::read_dir(f).unwrap().flatten().filter(|e| e.path().join("mod_info.lua").is_file()) {
                let t = std::time::Instant::now();
                let w = read_mod(&e.path(), &[], &g);
                println!("{} {} ({} ms) {}", if w.is_some() { "BAD" } else { "ok " }, e.path().display(), t.elapsed().as_millis(), w.unwrap_or_default());
            }
        }
    }
}
