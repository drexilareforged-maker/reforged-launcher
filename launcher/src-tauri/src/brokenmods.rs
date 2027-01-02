//! (TODO 156, 0.23.16) Mods that do not work with this game: the mods folder is shared with other game clients, and a mod made for
//! another client can stop this game's start. Two ways to know one, both only by reading:
//!  - what the game said: its log names a mod it left out of the interface, or one its start stopped at (moho64ui, TODO 142);
//!  - what the mod's files say: its hooks of the game's scripts run while the game loads. A plain name read there, outside
//!    every function and `if`, that is nowhere in the game's scripts, its program or the mod itself, stops that script.
//! Only sure cases are named: whatever can't be told leaves the mod as it is. No file of a mod is changed, run or moved.
//! (TODO 215) What the game did comes first: a mod that was on in a battle that began without a complaint works here, whatever its
//! files look like and whatever an older log says; and a start a mod broke is told from the log also when the game's own line
//! does not name it (its simulation did not start), and when its rules could not be read.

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
        .chain(mods_beside(&play.join("mods").join("x"), false)).collect();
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

// Why the mod in `dir` can't work with this game, from its files alone, and the game's script whose hook says so; `with`: the
// folders of the mods it needs
fn read_mod(dir: &Path, with: &[PathBuf], g: &Game, shared: bool) -> Option<(String, String)> {
    let folder = folder_of(dir);
    let beside: HashSet<String> = mods_beside(dir, shared).into_iter().chain(g.mods.iter().cloned()).collect();
    let mut files = Vec::new();
    lua_files(dir, &ART, &mut files, 0);
    let rel = |p: &Path| p.strip_prefix(dir).map(|r| format!("/{}", r.to_string_lossy().replace('\\', "/").to_ascii_lowercase())).unwrap_or_default();
    let by: HashMap<String, PathBuf> = files.iter().map(|p| (rel(p), p.clone())).collect();
    // its hooks of scripts this game has (a hook of any other is never read); of lua/system only blueprints.lua runs when
    // names are strict already
    let mut todo: Vec<(String, String)> = by.keys()
        .filter_map(|r| r.strip_prefix("/hook").filter(|s| s.starts_with("/lua/") && (!s.starts_with("/lua/system/") || *s == "/lua/system/blueprints.lua") && g.scripts.contains(*s)).map(|s| (r.clone(), s.to_string())))
        .collect();
    todo.sort();
    let mut done: HashSet<String> = HashSet::new();
    type Found = Vec<(String, String)>; // (what, the game's script it was found from)
    let (mut missing, mut scripts, mut mods, mut names): (Found, Found, Found, Found) = Default::default();
    let has = |l: &Found, x: &str| l.iter().any(|(y, _)| y == x);
    while let Some((r, root)) = (!todo.is_empty()).then(|| todo.remove(0)) {
        if !done.insert(r.clone()) {
            continue;
        }
        let s = read_script(&read_text(&by[&r]), if r == START.0 { START.1 } else { "" });
        for i in s.imports {
            if i.starts_with("/lua/") {
                if !g.scripts.contains(&i) && !by.contains_key(&format!("/hook{}", i)) && !by.contains_key(&i) && !has(&scripts, &i) {
                    scripts.push((i, root.clone()));
                }
            } else if let Some((at, own)) = i.strip_prefix("/mods/").and_then(|x| x.split_once('/')).map(|(f, x)| (f.to_string(), format!("/{}", x))) {
                if by.contains_key(&own) {
                    if at != folder && !beside.contains(&at) && !has(&names, &at) {
                        names.push((at, root.clone())); // (its own script, looked for in a folder of another name: not found)
                    }
                    todo.push((own, root.clone())); // (its own script, run at the same moment)
                } else if !beside.contains(&at) && !has(&mods, &at) {
                    mods.push((at, root.clone())); // (another mod's script, and that mod is not here)
                }
            }
        }
        for (n, _) in s.reads {
            if !g.words.contains(&n) && !s.knows.contains(&n) && !has(&missing, &n) {
                missing.push((n, root.clone()));
            }
        }
    }
    if let Some((n, root)) = names.into_iter().next() {
        return Some((format!("Its folder must be named {}: rename it in your mods folder.", n), root));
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
        missing.retain(|(n, _)| !k.contains(n));
        let at = p.to_string_lossy().replace('\\', "/").to_ascii_lowercase();
        scripts.retain(|(s, _)| !at.ends_with(s.as_str()));
    }
    if !missing.is_empty() {
        let there = in_program(&g.exe, &missing.iter().map(|(n, _)| n.clone()).collect::<Vec<_>>());
        missing.retain(|(n, _)| !there.contains(n));
    }
    if let Some((n, root)) = missing.first() {
        return Some((format!("It uses {}, which this game does not have.", n), root.clone()));
    }
    if let Some((s, root)) = scripts.first() {
        return Some((format!("It needs the script {}, which this game does not have.", s.rsplit('/').next().unwrap_or(s)), root.clone()));
    }
    mods.first().map(|(m, root)| (format!("It needs another mod, in a folder named {}, which you don't have.", m), root.clone()))
}

// The folders beside a mod's own, and its own (small letters, as the game looks for them)
fn mods_beside(dir: &Path, shared: bool) -> Vec<String> {
    // (TODO 245: the game finds the player's mods folder and ours as one; TODO 268: while the `shared` one is used)
    let at = dir.parent().unwrap_or(dir);
    let other = if at.ends_with(crate::modcopies::OWN) { shared.then(|| at.with_file_name("mods")) } else { Some(crate::modcopies::own_dir(at)) };
    let mut l: Vec<String> = std::iter::once(at.to_path_buf()).chain(other).filter_map(|d| fs::read_dir(d).ok()).flatten().flatten().filter(|e| e.path().is_dir()).map(|e| e.file_name().to_string_lossy().to_ascii_lowercase()).collect();
    l.sort();
    l
}

// ---- what the game's logs say ----

// One mod a log names
#[derive(Default, Debug, Clone, PartialEq)]
struct Named {
    name: String,         // the mod's name, or ""
    folder: String,       // its folder in small letters, or ""
    why: String,
    script: String,       // the game's script whose change by the mod failed, or "" (not told)
    word: Option<String>, // only if the mod's change of that script has this word: the error came later, from a part of the script that may be the game's
    mode: Option<bool>,   // Reforged or not; None: the start stopped before that shows
}

// What one log says about the mods that were on in its games
#[derive(Default, Debug, Clone)]
struct Said {
    named: Vec<Named>,
    on: HashMap<String, HashSet<String>>, // each mod whose hooks were read, by its folder: the game's scripts it changed
    units: HashSet<String>,               // each mod whose units and other blueprints were read, by its folder
    began: bool,                          // a battle's interface came up, and no game of the log failed to start
    troubled: HashSet<String>,            // the files (without their folders) an error or its trace names
    mode: Option<bool>,                   // its games were Reforged ones (or not); None: not told, or both
}

impl Said {
    // The mod was on, its change of `script` (any: "") was read, the battle began and no error is from a file it has or changed
    fn fine(&self, folder: &str, script: &str, own: &HashSet<String>) -> bool {
        let Some(on) = self.on.get(folder) else { return false };
        self.began && (script.is_empty() || on.contains(script)) && !self.troubled.iter().any(|f| f.ends_with(".bp") || own.contains(f) || on.iter().any(|s| last_part(s) == f))
    }
}

impl Said {
    // The mod was on in a battle that began, and no error is from a file it has or changed, nor from any blueprint. (A mod of units
    // alone changes no script: its blueprints were read.)
    fn ran(&self, folder: &str, own: &HashSet<String>) -> bool {
        self.fine(folder, "", own) || (self.began && self.units.contains(folder) && !self.on.contains_key(folder) && !self.troubled.iter().any(|f| f.ends_with(".bp") || own.contains(f)))
    }
}

fn last_part(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

fn it_uses(name: &str) -> String {
    format!("It uses {}, which this game does not have.", name)
}

fn its_changes(script: &str) -> String {
    format!("Its changes to {} stopped with an error in this game.", script)
}

// An error of the game's scripts as the log has it: its words, its trace, and the same error again from each script that imported the failed one
#[derive(Default)]
struct Fail {
    text: String,
    at: String,        // the script it came from ("" not told), and whether that script could not even be read (a syntax error)
    syntax: bool,
    main: Vec<String>, // the scripts that were loading when it came, the innermost first
    trace: Vec<String>,
    import: String,    // the script whose import failed first
}

struct Lines {
    gone: regex::Regex,
    no_file: regex::Regex,
    from: regex::Regex,
    frame: regex::Regex,
    import: regex::Regex,
    part: regex::Regex,
}

fn lines() -> &'static Lines {
    static RE: OnceLock<Lines> = OnceLock::new();
    let re = |s: &str| regex::Regex::new(s).unwrap();
    RE.get_or_init(|| Lines {
        gone: re(r#"access to nonexistent global variable "([A-Za-z_]\w*)""#),
        no_file: re(r#"^warning: Unable to find file (/\S+)$"#),
        // (an error of a script that runs has its line as "(12)", one of a script that can't be read as ":12")
        from: re(r#"^warning:\s+(\S.*?\.(?:lua|bp))([(:])\d+\)?: "#),
        frame: re(r#"^warning:\s+(\S.*?\.(?:lua|bp))\(\d+\): in (main chunk$)?"#),
        import: re(r#"Error importing '([^']+)'"#),
        part: re(r#"(?:method|field|global) [`'"](\w+)['"]"#),
    })
}

fn slashes(p: &str) -> String {
    p.replace('\\', "/").to_ascii_lowercase()
}

// (the game's own importing and its check of names stand in every trace)
fn is_helper(p: &str) -> bool {
    p.ends_with("/system/import.lua") || p.ends_with("/system/config.lua")
}

impl Fail {
    fn new(text: &str) -> Fail {
        let mut f = Fail { text: text.to_string(), ..Default::default() };
        if let Some(c) = lines().from.captures(text) {
            let p = slashes(&c[1]);
            if !is_helper(&p) {
                f.at = p;
                f.syntax = &c[2] == ":";
            }
        }
        f
    }

    fn frame(&mut self, path: &str, main: bool) {
        let p = slashes(path);
        if is_helper(&p) {
            return;
        }
        if self.at.is_empty() {
            self.at = p.clone();
        }
        if main {
            self.main.push(p.clone());
        }
        self.trace.push(p);
    }

    // (the interface loads beside the simulation: its errors don't stop that)
    fn of_interface(&self) -> bool {
        self.trace.iter().chain([&self.at, &self.import]).any(|p| p.contains("/lua/ui/"))
    }

    // The one mod this error is from (the game's own scripts load and start without it); more than one it may be from: None
    fn guilty(&self, on: &HashMap<String, HashSet<String>>) -> Option<Named> {
        // each mod a script is from, and the game's script it changes there ("": a file of the mod's own)
        let who = |p: &str| -> Vec<(String, String)> {
            if let Some((f, _)) = p.split_once("/mods/").and_then(|x| x.1.split_once('/')) {
                return vec![(f.to_string(), String::new())];
            }
            on.iter().filter_map(|(f, on)| on.iter().find(|s| !p.is_empty() && p.ends_with(s.as_str())).map(|s| (f.clone(), s.clone()))).collect()
        };
        let one = |l: Vec<(String, String)>| (!l.is_empty() && l.iter().all(|x| x.0 == l[0].0)).then(|| l[0].clone());
        let at = who(&self.at);
        let mut word = None;
        let (folder, script) = if self.syntax {
            one(if at.is_empty() { who(&self.import) } else { at })?
        } else if at.first().map_or(false, |x| x.1.is_empty()) {
            // (its own file, and no other mod's on the way there)
            one(at.into_iter().chain(self.trace.iter().flat_map(|p| who(p)).filter(|x| x.1.is_empty())).collect())?
        } else if let Some(l) = self.main.iter().map(|p| who(p)).find(|l| !l.is_empty()) {
            one(l.into_iter().chain(at).collect())?
        } else {
            // a part of a changed script that ran later: the mod's own part, or the game's (a map's fault can end there too)
            let l = lines();
            word = Some(l.gone.captures(&self.text).or_else(|| l.no_file.captures(&self.text)).or_else(|| l.part.captures(&self.text))?[1].to_string());
            one(at)?
        };
        let why = match (lines().gone.captures(&self.text), lines().no_file.captures(&self.text)) {
            (Some(g), _) => it_uses(&g[1]),
            (_, Some(f)) if f[1].starts_with("/lua/") => format!("It needs the script {}, which this game does not have.", last_part(&f[1]).to_ascii_lowercase()),
            _ if script.is_empty() => "The game did not start with it.".to_string(),
            _ => its_changes(last_part(&script)),
        };
        Some(Named { folder, why, script, word, ..Default::default() })
    }
}

fn read_log(text: &str) -> Said {
    static RE: OnceLock<[regex::Regex; 5]> = OnceLock::new();
    let [left, start, rules, hooked, place] = RE.get_or_init(|| [
        // (user_state.cpp's and main.cpp's own lines: whole lines of the game, never a chat's)
        regex::Regex::new(r#"^warning: moho64ui: the mod "(.+?)" does not work with this game's (/\S+) \(line (\d+) of its hook\): [^:]*: (.*)$"#).unwrap(),
        regex::Regex::new(r#"^error: moho64ui: the game did not start: (.*)\. The mod "([^"]+)" does not work with this game; turn it off"#).unwrap(),
        // (sim.cpp RulesError; several mods are named together, and then no one of them has that name)
        regex::Regex::new(r#"^error: moho64ui: the game did not load: (.*) \((?:in the mod (.+?)(?:, line \d+ of its ([^()]+))?|a script changed by the mod (.+))\); back to the front end$"#).unwrap(),
        regex::Regex::new(r#"^info: Hooked (/\S+) with /mods/([^/]+)/hook/"#).unwrap(),
        regex::Regex::new(r#"([^\\/\s'"]+\.(?:lua|bp))[(:]\d+"#).unwrap(),
    ]);
    let gone = &lines().gone;
    let stamp = |l: &str| if l.starts_with('[') { l.find(']').map_or(0, |i| i + 1) } else { 0 };
    let mut s = Said::default();
    let mut failed = false;
    // the errors since the simulation last loaded another script (it went on after those before), and the last warning
    let (mut fails, mut before): (Vec<Fail>, &str) = (Vec::new(), "");
    // this game's mode as far as it shows (our Reforged hooks are read, or the armies' script without them), and those of all the log's games
    let (mut mode, mut modes): (Option<bool>, HashSet<bool>) = Default::default();
    let add = |s: &mut Said, n: Named| {
        if !s.named.iter().any(|x| x.name == n.name && x.folder == n.folder && x.script == n.script) {
            s.named.push(n);
        }
    };
    for l in text.lines() {
        let l = l[stamp(l)..].trim_start_matches(' ').trim_end();
        if (l.starts_with("debug: Loading module '") || l.starts_with("info: Hooked /") || l.starts_with("info: Loading s")) && !l.contains("/lua/ui/") {
            fails.clear();
        }
        if l.starts_with("info: ") {
            if l.starts_with("info: Hooked /") {
                if l.contains("reforged-hook") {
                    mode = Some(true);
                } else if mode.is_none() && l.to_ascii_lowercase().starts_with("info: hooked /lua/aibrain.lua ") {
                    mode = Some(false);
                }
            }
            if let Some(c) = hooked.captures(l) {
                s.on.entry(c[2].to_ascii_lowercase()).or_default().insert(c[1].to_ascii_lowercase());
            } else if let Some((folder, _)) = l.strip_prefix("info: applying blueprint mod /mods/").and_then(|x| x.split_once('/')) {
                if !s.units.contains(folder) {
                    s.units.insert(folder.to_ascii_lowercase());
                }
            } else if l == "info: moho64ui: the in-game interface is up" {
                s.began = true;
            } else if l.starts_with("info: moho64ui: session /maps/") {
                fails.clear();
                modes.extend(mode.take());
            }
        } else if l.starts_with("warning: ") {
            if let Some(c) = left.captures(l) {
                // (line 0: no line of its own, every mod of that script was left out, this one maybe only beside the guilty one)
                let file = last_part(&c[2]).to_string();
                if &c[3] != "0" {
                    let why = gone.captures(&c[4]).map_or_else(|| its_changes(&file), |g| it_uses(&g[1]));
                    add(&mut s, Named { name: c[1].to_string(), why, script: c[2].to_ascii_lowercase(), ..Default::default() });
                }
                s.troubled.insert(file.to_ascii_lowercase());
                continue;
            }
            for c in place.captures_iter(l) {
                s.troubled.insert(c[1].to_ascii_lowercase());
            }
            if l == "warning: stack traceback:" {
                // (the line before it is the error; an import that failed says it again, for each script on the way)
                let again = lines().import.captures(before);
                if again.is_none() || fails.is_empty() {
                    fails.push(Fail::new(before));
                }
                if let (Some(c), Some(f)) = (again, fails.last_mut()) {
                    if f.import.is_empty() {
                        f.import = slashes(&c[1]);
                    }
                }
            } else if let (Some(c), Some(f)) = (lines().frame.captures(l), fails.last_mut()) {
                f.frame(&c[1], c.get(2).is_some());
            }
            before = l;
        } else if l.starts_with("error: moho64ui: the game did not ") {
            failed = true;
            if let Some(c) = start.captures(l) {
                let why = gone.captures(&c[1]).map_or_else(|| "The game did not start with it.".to_string(), |g| it_uses(&g[1]));
                add(&mut s, Named { name: c[2].to_string(), why, ..Default::default() });
            } else if let Some(c) = rules.captures(l) {
                let name = c.get(2).or(c.get(4)).map_or("", |m| m.as_str()).to_string();
                let why = match (gone.captures(&c[1]), c.get(3)) {
                    (Some(g), _) => it_uses(&g[1]),
                    (None, Some(f)) => its_changes(f.as_str()),
                    _ => "The game did not start with it.".to_string(),
                };
                add(&mut s, Named { name, why, ..Default::default() });
            } else if l.contains("the simulation did not start") {
                // (the last one stopped it)
                if let Some(n) = fails.iter().rev().find(|f| !f.of_interface()).and_then(|f| f.guilty(&s.on)) {
                    add(&mut s, n);
                }
            }
            fails.clear();
        }
    }
    s.began &= !failed;
    modes.extend(mode);
    s.mode = if modes.len() == 1 { modes.into_iter().next() } else { None };
    for n in &mut s.named {
        n.mode = s.mode;
    }
    s
}

// The newest logs, each with when it was written, newest first
fn from_logs(base: &Base) -> Vec<(Arc<Said>, u128)> {
    static KEPT: OnceLock<Mutex<HashMap<(PathBuf, u64, u128), Arc<Said>>>> = OnceLock::new();
    let mut kept = KEPT.get_or_init(|| Mutex::new(HashMap::new())).lock().unwrap_or_else(|e| e.into_inner());
    let mut out = Vec::new();
    for (f, _) in all_logs(base).into_iter().take(12) {
        if f.bytes > 16 << 20 {
            continue;
        }
        let said = kept.entry((f.path.clone(), f.bytes, f.modified))
            .or_insert_with(|| Arc::new(fs::read(&f.path).map(|b| read_log(&String::from_utf8_lossy(&b))).unwrap_or_default()));
        out.push((said.clone(), f.modified));
    }
    out
}

// Whether the mod in `dir` has `word` (a name, or a script it looks for) in its change of the game's `script`
fn has_word(dir: &Path, script: &str, word: &str) -> bool {
    let text = read_text(&dir.join("hook").join(script.trim_start_matches('/')));
    if word.starts_with('/') {
        return text.to_ascii_lowercase().contains(&word.to_ascii_lowercase());
    }
    let mut words = HashSet::new();
    words_of(&text, &mut words);
    words.contains(word)
}

// What the logs (newest first) say about the mod in `dir`: Err(why) it does not work, Ok(true) it does, Ok(false) nothing. `script`: the
// script of the game its files are doubted for. A battle that went well takes back what an older log says only if it put the same
// thing to the test: the change that failed was read, in the same mode.
fn verdict(logs: &[(Arc<Said>, u128)], name: &str, dir: &Path, script: &str, own: &HashSet<String>) -> Result<bool, String> {
    let folder = &folder_of(dir);
    let mut good: Vec<&Said> = Vec::new();
    for (l, _) in logs {
        // (two mods of one name, an old copy beside the new one: only the one that was on)
        let was_on = l.on.is_empty() || l.on.contains_key(folder);
        for n in l.named.iter().filter(|n| if n.folder.is_empty() { n.name == name && was_on } else { n.folder == *folder }) {
            if !good.iter().any(|g| g.fine(folder, &n.script, own) && (n.mode.is_none() || g.mode == n.mode)) && n.word.as_ref().map_or(true, |w| has_word(dir, &n.script, w)) {
                return Err(n.why.clone());
            }
        }
        if l.fine(folder, "", own) {
            good.push(l);
        }
    }
    Ok(good.iter().any(|g| g.fine(folder, script, own)))
}

fn folder_of(dir: &Path) -> String {
    dir.file_name().map(|n| n.to_string_lossy().to_ascii_lowercase()).unwrap_or_default()
}

/// Each of the player's own mods that does not work with this game gets `broken`: { why, seen } (seen: the game itself said it);
/// one that was on in a battle of this game here that went well, as both are now, gets `worked`: true
pub(crate) fn mark(base: &Base, list: &mut [Value]) {
    static KEPT: OnceLock<Mutex<HashMap<String, Option<(String, String)>>>> = OnceLock::new();
    let folders: HashMap<String, PathBuf> = list.iter().filter(|m| m["removable"] == json!(true)).map(|m| (str_of(m, "uid").to_string(), PathBuf::from(str_of(m, "folder")))).collect();
    if folders.is_empty() {
        return;
    }
    let logs = from_logs(base);
    let new_game = since(&program(&base.root));
    let shared = crate::folders::shared_on(&base.root, "mods");
    for m in list.iter_mut().filter(|m| m["removable"] == json!(true)) {
        let dir = PathBuf::from(str_of(m, "folder"));
        let with: Vec<PathBuf> = m["requires"].as_array().into_iter().flatten().filter_map(Value::as_str).filter_map(|u| folders.get(u).cloned()).collect();
        // (the mod as it is now: its scripts' sizes and dates)
        let mut own: HashSet<String> = HashSet::new();
        let (mut stamp, mut newest) = (format!("{}|{}|{}", dir.display(), new_game, mods_beside(&dir, shared).join("/")), since(&dir.join("mod_info.lua")).max(m["chosen_at"].as_u64().unwrap_or(0) as u128));
        for d in std::iter::once(&dir).chain(&with) {
            let mut files = Vec::new();
            lua_files(d, &ART, &mut files, 0);
            files.sort();
            for f in files {
                let at = since(&f);
                if d == &dir {
                    newest = newest.max(at);
                    own.extend(f.file_name().map(|n| n.to_string_lossy().to_ascii_lowercase()));
                }
                stamp += &format!("|{}:{}:{}", f.display(), fs::metadata(&f).map(|x| x.len()).unwrap_or(0), at);
            }
        }
        // a log older than the mod or the game says nothing about them as they are now
        let now: Vec<(Arc<Said>, u128)> = logs.iter().filter(|(_, at)| *at > newest && *at > new_game).cloned().collect();
        let name = str_of(m, "name").to_string();
        if let Err(why) = verdict(&now, &name, &dir, "", &own) {
            m["broken"] = json!({ "why": why, "seen": true });
            continue;
        }
        let folder = folder_of(&dir);
        let worked = now.iter().any(|(l, _)| l.ran(&folder, &own));
        let kept = KEPT.get_or_init(|| Mutex::new(HashMap::new()));
        let had = kept.lock().unwrap_or_else(|e| e.into_inner()).get(&stamp).cloned();
        let why = match had {
            Some(w) => w,
            None => {
                let Some(g) = game(base) else { continue };
                let w = read_mod(&dir, &with, &g, shared);
                kept.lock().unwrap_or_else(|e| e.into_inner()).insert(stamp, w.clone());
                w
            }
        };
        if let Some((w, script)) = why {
            // (doubted from its files, and yet a battle with that very script changed went well: the game knows better)
            if verdict(&now, &name, &dir, &script, &own) != Ok(true) {
                m["broken"] = json!({ "why": w, "seen": false });
            }
        }
        if worked && m["broken"].is_null() {
            m["worked"] = json!(true);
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
            let w = read_mod(&d, &[], &g, true).map(|x| x.0);
            let _ = fs::remove_dir_all(&d);
            w
        };
        assert_eq!(case("bad", &[(hook, "local old = CommonOrders\nif 1 then end\nSetOrder(IsToggleMode)")]).as_deref(), Some("It uses IsToggleMode, which this game does not have."));
        assert_eq!(case("script", &[(hook, "local P = import('/lua/ui/game/newpart.lua').P")]).as_deref(), Some("It needs the script newpart.lua, which this game does not have."));
        let here = format!("import('/mods/sc64-brokenmods-own-{}/modules/a.lua').Init()", std::process::id());
        assert_eq!(case("own", &[(hook, &here), ("modules/a.lua", "Gone()")]).as_deref(), Some("It uses Gone, which this game does not have."));
        // (TODO 215) its own script, looked for under another folder's name: the game does not find it
        assert_eq!(case("renamed", &[(hook, "import('/mods/right-name/modules/a.lua').Init()"), ("modules/a.lua", "x = 1")]).as_deref(), Some("Its folder must be named right-name: rename it in your mods folder."));
        assert_eq!(case("rules", &[("hook/lua/system/blueprints.lua", "Gone()")]).as_deref(), Some("It uses Gone, which this game does not have."));
        let main = "hook/lua/ui/game/gamemain.lua";
        let umt = "local was = CreateUI\nfunction CreateUI(isReplay)\n was(isReplay)\n import('/mods/zz-tools/modules/a.lua').Main(isReplay)\nend\nfunction Later() import('/mods/zz-more/b.lua') end";
        assert_eq!(case("tools", &[(main, umt)]).as_deref(), Some("It needs another mod, in a folder named zz-tools, which you don't have."));
        assert_eq!(case("tools2", &[(main, "function CreateUI(a)\n if a then Gone() end\n return a\nend\nfunction SetUI() Gone() end")]), None);
        assert_eq!(case("tools3", &[(main, "function CreateUI(a)\n return a\nend\nGone()")]).as_deref(), Some("It uses Gone, which this game does not have."));
        // fine, or not to be told: used only later, looked for first, made by itself, the program's own, a script this game never reads
        for (n, t) in [("later", "function F() IsToggleMode() end"), ("asks", "if rawget(_G, 'IsToggleMode') then IsToggleMode() end\nLOG(IsToggleMode)"), ("makes", "IsToggleMode = 1\nLOG(IsToggleMode)"), ("program", "LOG(GetFocusArmy())")] {
            assert_eq!(case(n, &[(hook, t)]), None, "{}", n);
        }
        assert_eq!(case("unread", &[("hook/lua/ui/game/newpart.lua", "Gone()"), ("hook/lua/system/config.lua", "Gone()"), ("modules/b.lua", "Gone()")]), None);
    }

    #[test]
    fn what_the_log_says() {
        let l = "info: x\nwarning: moho64ui: the mod \"Target Test\" does not work with this game's /lua/ui/game/orders.lua (line 2 of its hook): left out of the interface for this game: ...lua(1897): access to nonexistent global variable \"CreateOrders142\"\nwarning: moho64ui: the mod \"Syntax Test\" does not work with this game's /lua/ui/game/construction.lua (line 1 of its hook): left out of the interface for this game: ...:3411: unexpected symbol near `='\nwarning: moho64ui: the mod \"Beside\" does not work with this game's /lua/ui/game/a.lua (line 0 of its hook): left out of the interface for this game: x\nerror: moho64ui: the game did not start: its interface did not start (gamemain.lua(1360): access to nonexistent global variable \"Missing142\"). The mod \"Early Test\" does not work with this game; turn it off and try again; back to the front end\ninfo: chat: warning: moho64ui: the mod \"Fine\" does not work with this game's /lua/a.lua (line 3 of its hook): left out: x";
        let named: Vec<(String, String)> = read_log(l).named.into_iter().map(|n| (n.name, n.why)).collect();
        assert_eq!(named, [("Target Test".to_string(), "It uses CreateOrders142, which this game does not have.".to_string()),
                                  ("Syntax Test".to_string(), "Its changes to construction.lua stopped with an error in this game.".to_string()),
                                  ("Early Test".to_string(), "It uses Missing142, which this game does not have.".to_string())]);
    }

    // (TODO 215; the lines are those of real games with small mods made for it, shortened)
    const UP: &str = "info: moho64ui: session /maps/SCMP_009/SCMP_009.scmap: 4 armies\ninfo: Hooked /lua/aibrain.lua with /mods/My Mod/hook/lua/aibrain.lua\ninfo: moho64ui: the in-game interface is up\n";

    #[test]
    fn a_start_that_a_mod_broke_names_it() {
        let named = |l: &str| -> Vec<(String, String, String)> { read_log(l).named.into_iter().map(|n| (n.name, n.folder, n.why)).collect() };
        let sim = "info: moho64ui: session /maps/a/a.scmap: 4 armies\ninfo: Hooked /lua/aibrain.lua with /mods/My Mod/hook/lua/aibrain.lua\ninfo: Hooked /lua/siminit.lua with /mods/other/hook/lua/siminit.lua\nwarning: ...der forged alliance\\gamedata\\lua.scd\\lua\\aibrain.lua(4714): access to nonexistent global variable \"GoneSim\"\nwarning: stack traceback:\nwarning:         ...mohodata.scd\\lua\\system\\config.lua(53): in function <x>\nwarning:         ...der forged alliance\\gamedata\\lua.scd\\lua\\aibrain.lua(4714): in main chunk\nwarning:         ...mohodata.scd\\lua\\siminit.lua(890): in function `BeginSession'\nerror: moho64ui: the game did not load: the simulation did not start; back to the front end\n";
        assert_eq!(named(sim), [(String::new(), "my mod".to_string(), "It uses GoneSim, which this game does not have.".to_string())]);
        // two mods change that script: which one is not known; an error from none of the changed scripts (a map's) names nobody
        assert!(named(&sim.replace("/lua/siminit.lua with /mods/other/hook/lua/siminit.lua", "/lua/aibrain.lua with /mods/other/hook/lua/aibrain.lua")).is_empty());
        assert!(named(&sim.replace("\\aibrain.lua(4714)", "\\a_script.lua(4)")).is_empty());
        let import = sim.replace("aibrain.lua(4714): access to nonexistent global variable \"GoneSim\"", "x").replace("warning: ...der forged alliance\\gamedata\\lua.scd\\lua\\x", "warning: Unable to find file /lua/sim/gonepart.lua");
        assert_eq!(named(&import)[0].2, "It needs the script gonepart.lua, which this game does not have.");
        let rules = "error: moho64ui: the game did not load: the game's rules did not load: lua\\system\\blueprints.lua(373): access to nonexistent global variable \"GoneBp\" (in the mod t-bphook, line 1 of its blueprints.lua); back to the front end";
        assert_eq!(named(rules), [("t-bphook".to_string(), String::new(), "It uses GoneBp, which this game does not have.".to_string())]);
    }

    #[test]
    fn a_battle_that_went_well_clears_a_mod() {
        let logs = |l: &[&str]| -> Vec<(Arc<Said>, u128)> { l.iter().map(|x| (Arc::new(read_log(x)), 1)).collect() };
        let own: HashSet<String> = ["aibrain.lua", "part.lua"].iter().map(|x| x.to_string()).collect();
        let bad = "info: Hooked /lua/aibrain.lua with /mods/My Mod/hook/lua/aibrain.lua\nerror: moho64ui: the game did not start: x. The mod \"My Mod\" does not work with this game; turn it off";
        let ask = |l: &[&str], script: &str| verdict(&logs(l), "My Mod", Path::new("My Mod"), script, &own);
        assert!(ask(&[bad], "").is_err());
        assert_eq!(ask(&[UP, bad], ""), Ok(true), "it worked since");
        assert!(ask(&[bad, UP], "").is_err(), "it worked before, and not now");
        assert_eq!(ask(&[UP], "/lua/aibrain.lua"), Ok(true));
        // not a proof: another script, another mod's battle, an error in a file of its own, a game that did not start in the same log
        assert_eq!(ask(&[UP], "/lua/ui/game/orders.lua"), Ok(false));
        assert_eq!(ask(&[&UP.replace("My Mod", "Other")], ""), Ok(false));
        assert_eq!(ask(&[&format!("{}warning: ...x\\modules\\part.lua(3): attempt to call a nil value\n", UP)], ""), Ok(false));
        assert_eq!(ask(&[&format!("{}error: moho64ui: the game did not load: x; back to the front end\n", UP)], ""), Ok(false));
        // (the launcher's "Worked here") the mod was on, by its hooks or by its units, the battle began, and no error is from it
        let ran = |l: &str, folder: &str| read_log(l).ran(folder, &own);
        assert!(ran(UP, "my mod") && !ran(UP, "other") && !ran(bad, "my mod"));
        let units = UP.replace("/mods/My Mod/hook/", "/mods/Else/hook/").replace("info: moho64ui: the in-game", "info: applying blueprint mod /mods/my mod/units/x/x_unit.bp\ninfo: moho64ui: the in-game");
        assert!(ran(&units, "my mod"), "a mod of units alone");
        assert!(!ran(&format!("{}warning: ...x\\units\\x\\x_unit.bp(3): x\n", units), "my mod"));
        // an old copy with the same name in another folder is not the one the log means
        assert!(verdict(&logs(&[bad]), "My Mod", Path::new("My Mod 2"), "", &own).is_ok());
    }

    // (the lines of two real hidden games, shortened)
    const SYNTAX: &str = "info: moho64ui: session /maps/a/a.scmap: 4 armies\ndebug: Loading module '\t/lua/aibrain.lua\t'\ninfo: Hooked /lua/aibrain.lua with d:\\x\\fixes\\hook\\lua\\aibrain.lua + d:\\x\\fixes\\reforged-hook\\fixes\\lua\\aibrain.lua\ninfo: Hooked /lua/aibrain.lua with /mods/r-syntax2/hook/lua/aibrain.lua\nwarning: ...ommon\\supreme commander forged alliance\\gamedata\\lua.scd\\lua\\aibrain.lua:4714: unexpected symbol near `='\nwarning: stack traceback:\nwarning:         [C]: in function `doscript'\nwarning:         [C]: in function `pcall'\nwarning:         ...alliance\\gamedata\\mohodata.scd\\lua\\system\\import.lua(48): in function `import'\nwarning: Error importing '/lua/aibrain.lua'\nwarning: stack traceback:\nwarning:         [C]: ?\nwarning:         [C]: in function `error'\nwarning:         ...alliance\\gamedata\\mohodata.scd\\lua\\system\\import.lua(52): in function `import'\ninfo: moho64 speculation AIM (muzzles): made 0\nerror: moho64ui: the game did not load: the simulation did not start; back to the front end\n";
    const LATER: &str = "info: moho64ui: session /maps/a/a.scmap: 4 armies\ninfo: Hooked /lua/simInit.lua with d:\\x\\fixes\\reforged-hook\\survival\\lua\\siminit.lua\ninfo: Hooked /lua/simInit.lua with /mods/r-siminit/hook/lua/simInit.lua\ndebug: Loading module '\t/lua/victory.lua\t'\nwarning: ...orged alliance\\gamedata\\mohodata.scd\\lua\\siminit.lua(898): access to nonexistent global variable \"GoneInFunction106\"\nwarning: stack traceback:\nwarning:         [C]: ?\nwarning:         [C]: in function `error'\nwarning:         ...alliance\\gamedata\\mohodata.scd\\lua\\system\\config.lua(53): in function <...alliance\\gamedata\\mohodata.scd\\lua\\system\\config.lua:52>\nwarning:         ...orged alliance\\gamedata\\mohodata.scd\\lua\\siminit.lua(898): in function `BeginSession'\nerror: moho64ui: the game did not load: the simulation did not start; back to the front end\n";

    #[test]
    fn a_start_broken_by_a_syntax_error_or_later() {
        let n = read_log(SYNTAX).named;
        assert_eq!((n.len(), n[0].folder.as_str(), n[0].why.as_str(), n[0].word.is_none(), n[0].mode), (1, "r-syntax2", "Its changes to aibrain.lua stopped with an error in this game.", true, Some(true)));
        let two = SYNTAX.replace("/hook/lua/aibrain.lua\n", "/hook/lua/aibrain.lua\ninfo: Hooked /lua/aibrain.lua with /mods/other/hook/lua/aibrain.lua\n");
        assert!(read_log(&two).named.is_empty(), "two mods change it");

        // an error in a part that ran later: named only if the mod's own change has the name the error is about
        let ask = |log: &str, name: &str, hook: &str| {
            let d = scratch(name, &[("r-siminit/hook/lua/simInit.lua", hook)]);
            let v = verdict(&[(Arc::new(read_log(log)), 1)], "x", &d.join("r-siminit"), "", &HashSet::new());
            let _ = fs::remove_dir_all(&d);
            v
        };
        let guilty = "local was = BeginSession\nfunction BeginSession()\n was()\n GoneInFunction106()\nend";
        assert_eq!(ask(LATER, "later1", guilty), Err("It uses GoneInFunction106, which this game does not have.".to_string()));
        assert_eq!(ask(LATER, "later2", "local harmless = 1"), Ok(false), "the game's own part, a map's fault");
        let nil = LATER.replace("access to nonexistent global variable \"GoneInFunction106\"", "attempt to index local `self' (a nil value)");
        assert_eq!(ask(&nil, "later3", "function X(self) end"), Ok(false), "no name to go by");
        let file = LATER.replace("...orged alliance\\gamedata\\mohodata.scd\\lua\\siminit.lua(898): access to nonexistent global variable \"GoneInFunction106\"", "Unable to find file /lua/sim/gonepart.lua");
        assert_eq!(ask(&file, "later4", "function BeginSession()\n import('/lua/sim/GonePart.lua')\nend"), Err("It needs the script gonepart.lua, which this game does not have.".to_string()));
        assert_eq!(ask(&file, "later5", "local harmless = 1"), Ok(false));
        // a map's script fails in a start whose script a harmless mod changes: nobody
        let map = LATER.replace("mohodata.scd\\lua\\siminit.lua(898): access", "maps\\a\\a_script.lua(4): access");
        assert!(read_log(&map).named.is_empty());
        // a file of the mod's own
        let own = LATER.replace("...orged alliance\\gamedata\\mohodata.scd\\lua\\siminit.lua(898): access", "...alliance\\mods\\r-siminit\\modules\\part.lua(3): access");
        assert_eq!(read_log(&own).named[0].folder, "r-siminit");
        let through = own.replace("warning:         [C]: ?\n", "warning:         ...alliance\\mods\\other\\modules\\b.lua(3): in function `F'\n");
        assert!(read_log(&through).named.is_empty(), "two mods on the way");
    }

    #[test]
    fn only_the_last_error_stopped_the_start() {
        // an error the game went on after, while a harmless mod's script loads; then the map's own script fails
        let handled = "info: moho64ui: session /maps/a/a.scmap: 4 armies\ninfo: Hooked /lua/aibrain.lua with /mods/harmless/hook/lua/aibrain.lua\nwarning: ...x\\lua.scd\\lua\\aibrain.lua(4714): access to nonexistent global variable \"Opt\"\nwarning: stack traceback:\nwarning:         ...x\\lua.scd\\lua\\aibrain.lua(4714): in main chunk\n";
        let map = "warning: ...x\\maps\\a\\a_script.lua(4): access to nonexistent global variable \"MapGone\"\nwarning: stack traceback:\nwarning:         ...x\\maps\\a\\a_script.lua(4): in main chunk\n";
        let end = "error: moho64ui: the game did not load: the simulation did not start; back to the front end\n";
        let named = |l: &[&str]| read_log(&l.concat()).named.len();
        assert_eq!(named(&[handled, end]), 1);
        assert_eq!(named(&[handled, map, end]), 0);
        assert_eq!(named(&[handled, "debug: Loading module '\t/lua/wreckage.lua\t'\n", end]), 0, "it went on, and stopped without a word");
        // the interface's own errors and scripts come from beside it
        let ui = "debug: Loading module '\t/lua/ui/game/a.lua\t'\nwarning: ...x\\lua.scd\\lua\\ui\\game\\a.lua(4): x\nwarning: stack traceback:\nwarning:         ...x\\lua.scd\\lua\\ui\\game\\a.lua(4): in function `F'\n";
        assert_eq!(named(&[handled, ui, end]), 1);
    }

    #[test]
    fn only_the_same_test_clears_a_mod() {
        let ask = |l: &[&str]| verdict(&l.iter().map(|x| (Arc::new(read_log(x)), 1)).collect::<Vec<_>>(), "My Mod", Path::new("My Mod"), "", &HashSet::new());
        let hook = |s: &str| format!("info: Hooked {} with /mods/My Mod/hook{}\n", s, s);
        let ours = "info: Hooked /lua/aibrain.lua with d:\\x\\fixes\\hook\\lua\\aibrain.lua\n";
        let (reforged, up) = (ours.replace("\\hook\\", "\\reforged-hook\\"), "info: moho64ui: the in-game interface is up\n");
        let (brain, orders) = (hook("/lua/aibrain.lua"), hook("/lua/ui/game/orders.lua"));
        let left = "warning: moho64ui: the mod \"My Mod\" does not work with this game's /lua/ui/game/orders.lua (line 2 of its hook): left out of the interface for this game: x: y\n";
        let bad = [reforged.as_str(), &brain, &orders, left, up].concat();
        assert!(ask(&[&bad]).is_err());
        assert!(ask(&[&[reforged.as_str(), &brain, up].concat(), &bad]).is_err(), "the change that failed was not read");
        assert!(ask(&[&[ours, &brain, &orders, up].concat(), &bad]).is_err(), "a Vanilla battle");
        assert_eq!(ask(&[&[reforged.as_str(), &brain, &orders, up].concat(), &bad]), Ok(true));
    }

    // (by hand: SC64_LOGS_CHECK=<logs, ;>: what each says about its mods)
    #[test]
    #[ignore]
    fn logs_of_games() {
        for f in std::env::var("SC64_LOGS_CHECK").unwrap().split(';') {
            let s = read_log(&read_text(Path::new(f)));
            println!("{}\n   on {:?}\n   named {:?}\n   began {}", f, s.on, s.named, s.began);
        }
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
                let w = read_mod(&e.path(), &[], &g, true);
                println!("{} {} ({} ms) {}", if w.is_some() { "BAD" } else { "ok " }, e.path().display(), t.elapsed().as_millis(), w.map(|x| x.0).unwrap_or_default());
            }
        }
    }
}
