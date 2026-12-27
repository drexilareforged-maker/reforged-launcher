// Launcher 0.20.1 (PR-15, 2026-12-12; a player's report: "import the Game.prefs of the other client, so my hotkeys and
// settings carry over"). Settings > "Import settings from another client": the key bindings and a short list of options
// of the other client's current profile go into this game's own preferences file (%LOCALAPPDATA%\FA Remastered\Game.prefs).
//
// The other client's file is UNTRUSTED TEXT. It is never run: a small data-only parser reads it (top-level `name = value`
// or `_G["name"] = value`, with numbers, strings, true and false, and tables; a size cap, a depth cap, a value cap), and
// anything else refuses the whole file with the line it stopped at. What is taken from its current profile is named in
// plain code below: UserKeyMap, UserDebugKeyMap and UserKeyMapName, and the options on WHITELIST, each with the type and
// range its value must have. Paths, accounts, mod lists, the player's own console actions (UserKeyActions), the
// graphics and the adapters are never taken.
//
// The key actions: one is kept when this game has it (keyimport_names.json: every action of the game, made by a game run of
// ui/tests/keyaction_names.lua), or when an alias names the one of ours it stands for ("aliases" in that file: the other
// client's name -> ours; empty until a clean-room reader gives the pairs). The others are listed as skipped, with the key.
//
// (fix-hotkeys, TODO 58, 2026-12-23) Build keys: the game keeps them beside UserKeyMap, in the layout's record (ReforgedHotkeys); it moves the
// imported ones there itself (hotkeys.lua TakeImported) unless the layout has build keys of the player's own. An import is the player's
// choice to replace those, so they are taken out here (the copy of the file has them). The keys left out are noted in the
// profile (ReforgedImportNote): the game tells the player once. And the saved build templates come over (`build_templates`, in the original
// game's own form: numbers and blueprint names, each checked), added to the player's own.
//
// Our file is read with the same parser and written back in the engine's own format (ui/user/prefs.cpp: array part first,
// then the other keys sorted, four spaces a level, integers as %d and others as %.9g), after a copy of it is put beside it
// (Game.prefs.before-import-<time>), through <file>.tmp, read back, and renamed over it. Never while a game runs.
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

pub const MAX_BYTES: usize = 8 << 20;
const MAX_DEPTH: usize = 32;
const MAX_VALUES: usize = 1_500_000;
const MAX_STRING: usize = 64 << 10;
const MAX_KEYS: usize = 3000;

// --- the data model: what a preferences file holds ---

#[derive(Clone, Debug, PartialEq)]
pub enum Key {
    Num(f64),
    Str(String),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Val {
    Num(f64),
    Str(String),
    Bool(bool),
    Table(Vec<(Key, Val)>),
}

pub(crate) type Table = Vec<(Key, Val)>;

pub(crate) fn get<'a>(t: &'a [(Key, Val)], name: &str) -> Option<&'a Val> {
    t.iter().find(|(k, _)| matches!(k, Key::Str(s) if s == name)).map(|(_, v)| v)
}

pub(crate) fn get_idx(t: &[(Key, Val)], n: usize) -> Option<&Val> {
    t.iter().find(|(k, _)| matches!(k, Key::Num(x) if *x == n as f64)).map(|(_, v)| v)
}

pub(crate) fn set(t: &mut Table, key: Key, v: Val) {
    if let Some(slot) = t.iter_mut().find(|(k, _)| *k == key) {
        slot.1 = v;
    } else {
        t.push((key, v));
    }
}

pub(crate) fn set_str(t: &mut Table, name: &str, v: Val) {
    set(t, Key::Str(name.to_string()), v);
}

pub(crate) fn table_mut<'a>(t: &'a mut Table, key: &Key) -> Option<&'a mut Table> {
    match t.iter_mut().find(|(k, _)| k == key) {
        Some((_, Val::Table(inner))) => Some(inner),
        _ => None,
    }
}

pub(crate) fn del(t: &mut Table, name: &str) {
    t.retain(|(k, _)| !matches!(k, Key::Str(s) if s == name));
}

// A table being read: a key given twice keeps its last value (as Lua does), found by hash (a table of a million entries
// must not take a million times a million steps)
#[derive(Hash, PartialEq, Eq)]
enum KeyId {
    Num(u64),
    Str(String),
}

struct Builder {
    items: Table,
    index: HashMap<KeyId, usize>,
}

impl Builder {
    fn new() -> Builder {
        Builder { items: Vec::new(), index: HashMap::new() }
    }

    fn put(&mut self, key: Key, v: Val) {
        let id = match &key {
            Key::Num(x) => KeyId::Num(if *x == 0.0 { 0 } else { x.to_bits() }),
            Key::Str(s) => KeyId::Str(s.clone()),
        };
        match self.index.get(&id) {
            Some(&i) => self.items[i].1 = v,
            None => {
                self.index.insert(id, self.items.len());
                self.items.push((key, v));
            }
        }
    }
}

// --- the data-only parser ---

struct Parser<'a> {
    s: &'a [u8],
    i: usize,
    line: usize,
    values: usize,
    lossy: bool,
    // (fix-launcher2) the other client's file only: a string value that could not be read is stepped over, not the whole
    // file refused. `unread` the lines of such values; `hole` set by the value just read when it was one (its caller drops it)
    unread: Vec<usize>,
    hole: bool,
}

type R<T> = Result<T, String>;

const RESERVED: [&str; 21] = [
    "and", "break", "do", "else", "elseif", "end", "false", "for", "function", "if", "in", "local", "nil", "not", "or", "repeat",
    "return", "then", "true", "until", "while",
];

impl<'a> Parser<'a> {
    fn err<T>(&self, what: &str) -> R<T> {
        Err(format!("line {}: {}", self.line, what))
    }

    fn peek(&self) -> Option<u8> {
        self.s.get(self.i).copied()
    }

    // spaces, new lines, and `--` comments to the end of the line
    fn skip(&mut self) {
        while let Some(c) = self.peek() {
            match c {
                b'\n' => {
                    self.line += 1;
                    self.i += 1;
                }
                b' ' | b'\t' | b'\r' => self.i += 1,
                b'-' if self.s.get(self.i + 1) == Some(&b'-') => {
                    while let Some(c) = self.peek() {
                        if c == b'\n' {
                            break;
                        }
                        self.i += 1;
                    }
                }
                _ => break,
            }
        }
    }

    fn ident(&mut self) -> Option<String> {
        let start = self.i;
        match self.peek() {
            Some(c) if c.is_ascii_alphabetic() || c == b'_' => {}
            _ => return None,
        }
        while matches!(self.peek(), Some(c) if c.is_ascii_alphanumeric() || c == b'_') {
            self.i += 1;
        }
        Some(String::from_utf8_lossy(&self.s[start..self.i]).into_owned())
    }

    fn expect(&mut self, c: u8, what: &str) -> R<()> {
        self.skip();
        if self.peek() == Some(c) {
            self.i += 1;
            Ok(())
        } else {
            self.err(what)
        }
    }

    // `=` and not `==`
    fn assign(&mut self) -> R<()> {
        self.skip();
        if self.peek() == Some(b'=') && self.s.get(self.i + 1) != Some(&b'=') {
            self.i += 1;
            Ok(())
        } else {
            self.err("this is not plain data (a name and `=` and a value were expected)")
        }
    }

    // A string value of the other client's file (`lossy`): one that cannot be read is stepped over to its closing quote
    // (or the end of its line) and its line noted; None then. Anywhere else, and for our own file, the error stands.
    fn string_or_hole(&mut self) -> R<Option<String>> {
        let (start, line) = (self.i, self.line);
        match self.string() {
            Ok(s) => Ok(Some(s)),
            // (the one string error that leaves the file's lines in order: a decimal escape over 255. A string that is not
            // closed, or too long, still refuses the file)
            Err(e) if !self.lossy || !e.contains("character code over 255") => Err(e),
            Err(_) => {
                let q = self.s[start];
                self.i = start + 1;
                self.line = line;
                while let Some(c) = self.peek() {
                    if c == b'\n' {
                        break;
                    }
                    self.i += 1;
                    if c == q {
                        break;
                    }
                    if c == b'\\' && matches!(self.peek(), Some(n) if n != b'\n') {
                        self.i += 1;
                    }
                }
                self.unread.push(line);
                Ok(None)
            }
        }
    }

    fn string(&mut self) -> R<String> {
        let q = self.peek().unwrap_or(b'"');
        self.i += 1;
        let mut out: Vec<u8> = Vec::new();
        loop {
            let Some(c) = self.peek() else { return self.err("a string is not closed") };
            self.i += 1;
            if out.len() > MAX_STRING {
                return self.err("a string is too long");
            }
            match c {
                c if c == q => break,
                b'\n' => return self.err("a string is not closed on its line"),
                b'\\' => {
                    let Some(e) = self.peek() else { return self.err("a string is not closed") };
                    self.i += 1;
                    match e {
                        b'n' => out.push(b'\n'),
                        b'r' => out.push(b'\r'),
                        b't' => out.push(b'\t'),
                        b'a' => out.push(7),
                        b'b' => out.push(8),
                        b'f' => out.push(12),
                        b'v' => out.push(11),
                        b'\\' | b'"' | b'\'' => out.push(e),
                        b'0'..=b'9' => {
                            let mut n = (e - b'0') as u32;
                            for _ in 0..2 {
                                match self.peek() {
                                    Some(d @ b'0'..=b'9') => {
                                        n = n * 10 + (d - b'0') as u32;
                                        self.i += 1;
                                    }
                                    _ => break,
                                }
                            }
                            if n > 255 {
                                return self.err("a string has a character code over 255");
                            }
                            out.push(n as u8);
                        }
                        // (fix-launcher2) as the game's own Lua (5.0) reads it: a backslash and a new line is a new line,
                        // and any other character after a backslash stands for itself (`\P`, `\.`, `\/`, `\?` ...). The
                        // other client's files hold such strings (paths, patterns); the game accepts them, so this does.
                        b'\n' => {
                            self.line += 1;
                            out.push(b'\n');
                        }
                        b'\r' if self.peek() == Some(b'\n') => {
                            self.i += 1;
                            self.line += 1;
                            out.push(b'\n');
                        }
                        _ => out.push(e),
                    }
                }
                _ => out.push(c),
            }
        }
        match String::from_utf8(out) {
            Ok(s) => Ok(s),
            Err(e) if self.lossy => Ok(String::from_utf8_lossy(e.as_bytes()).into_owned()),
            Err(_) => self.err("a string is not UTF-8 text"),
        }
    }

    fn number(&mut self) -> R<f64> {
        let start = self.i;
        if self.peek() == Some(b'-') {
            self.i += 1;
        }
        let digits = |p: &mut Self| {
            let a = p.i;
            while matches!(p.peek(), Some(b'0'..=b'9')) {
                p.i += 1;
            }
            p.i - a
        };
        if digits(self) == 0 {
            return self.err("a number was expected");
        }
        if self.peek() == Some(b'.') {
            self.i += 1;
            digits(self);
        }
        if matches!(self.peek(), Some(b'e') | Some(b'E')) {
            self.i += 1;
            if matches!(self.peek(), Some(b'+') | Some(b'-')) {
                self.i += 1;
            }
            if digits(self) == 0 {
                return self.err("a number has an empty exponent");
            }
        }
        if matches!(self.peek(), Some(c) if c.is_ascii_alphanumeric() || c == b'_' || c == b'.') {
            return self.err("a number is followed by something that is not part of it");
        }
        let text = std::str::from_utf8(&self.s[start..self.i]).unwrap_or("");
        match text.parse::<f64>() {
            Ok(v) if v.is_finite() => Ok(v),
            _ => self.err("a number does not fit"),
        }
    }

    fn value(&mut self, depth: usize) -> R<Val> {
        self.skip();
        self.values += 1;
        if self.values > MAX_VALUES {
            return self.err("the file holds too many values");
        }
        match self.peek() {
            Some(b'{') => self.table(depth + 1),
            Some(b'"') | Some(b'\'') => match self.string_or_hole()? {
                Some(s) => Ok(Val::Str(s)),
                None => {
                    self.hole = true;
                    Ok(Val::Bool(false))
                }
            },
            Some(b'-') | Some(b'0'..=b'9') => Ok(Val::Num(self.number()?)),
            Some(c) if c.is_ascii_alphabetic() || c == b'_' => {
                let at = self.i;
                match self.ident().as_deref() {
                    Some("true") => Ok(Val::Bool(true)),
                    Some("false") => Ok(Val::Bool(false)),
                    _ => {
                        self.i = at;
                        self.err("this is code, not data (only numbers, strings, true, false and tables are read)")
                    }
                }
            }
            Some(_) => self.err("this is not plain data"),
            None => self.err("a value was expected"),
        }
    }

    fn table(&mut self, depth: usize) -> R<Val> {
        if depth > MAX_DEPTH {
            return self.err("tables are nested too deep");
        }
        self.i += 1; // {
        let mut items = Builder::new();
        let mut next_pos = 1usize;
        loop {
            self.skip();
            match self.peek() {
                None => return self.err("a table is not closed"),
                Some(b'}') => {
                    self.i += 1;
                    return Ok(Val::Table(items.items));
                }
                Some(b',') | Some(b';') => {
                    self.i += 1;
                    continue;
                }
                _ => {}
            }
            // one field
            let mut stepped = false; // (its value was a string that could not be read: it may lack its , or ; too)
            if self.peek() == Some(b'[') {
                if self.s.get(self.i + 1) == Some(&b'[') || self.s.get(self.i + 1) == Some(&b'=') {
                    return self.err("long strings are not read");
                }
                self.i += 1;
                self.skip();
                let key = match self.peek() {
                    Some(b'"') | Some(b'\'') => Key::Str(self.string()?),
                    Some(b'-') | Some(b'0'..=b'9') => Key::Num(self.number()?),
                    _ => return self.err("a key in [ ] must be a string or a number"),
                };
                self.expect(b']', "a ] was expected")?;
                self.assign()?;
                let v = self.value(depth)?;
                if !std::mem::take(&mut self.hole) {
                    items.put(key, v);
                } else {
                    stepped = true;
                }
            } else {
                // a name = value, or a value in place
                let (at, at_line) = (self.i, self.line);
                let named = match self.ident() {
                    Some(id) => {
                        self.skip();
                        if self.peek() == Some(b'=') && self.s.get(self.i + 1) != Some(&b'=') {
                            if id == "true" || id == "false" || id == "nil" {
                                return self.err("this is not plain data");
                            }
                            self.i += 1;
                            Some(id)
                        } else {
                            None
                        }
                    }
                    None => None,
                };
                match named {
                    Some(id) => {
                        let v = self.value(depth)?;
                        if !std::mem::take(&mut self.hole) {
                            items.put(Key::Str(id), v);
                        } else {
                            stepped = true;
                        }
                    }
                    None => {
                        self.i = at;
                        self.line = at_line;
                        let v = self.value(depth)?;
                        if !std::mem::take(&mut self.hole) {
                            items.put(Key::Num(next_pos as f64), v);
                        } else {
                            stepped = true;
                        }
                        next_pos += 1;
                    }
                }
            }
            self.skip();
            match self.peek() {
                Some(b',') | Some(b';') => self.i += 1,
                Some(b'}') => {}
                None => return self.err("a table is not closed"),
                _ if stepped => {}
                _ => return self.err("a , or } was expected"),
            }
        }
    }

    // the whole file: a run of top-level assignments
    fn file(&mut self) -> R<Table> {
        let mut top = Builder::new();
        loop {
            self.skip();
            match self.peek() {
                None => return Ok(top.items),
                Some(b';') => {
                    self.i += 1;
                    continue;
                }
                _ => {}
            }
            let Some(id) = self.ident() else { return self.err("this is not plain data (a name was expected)") };
            let name = if id == "_G" {
                self.expect(b'[', "this is not plain data")?;
                self.skip();
                if !matches!(self.peek(), Some(b'"') | Some(b'\'')) {
                    return self.err("this is not plain data");
                }
                let n = self.string()?;
                self.expect(b']', "a ] was expected")?;
                n
            } else if RESERVED.contains(&id.as_str()) {
                return self.err("this is code, not data");
            } else {
                id
            };
            self.assign()?;
            let v = self.value(0)?;
            if !std::mem::take(&mut self.hole) {
                top.put(Key::Str(name), v);
            }
        }
    }
}

/// A preferences file's text as data, or why it is refused. `lossy`: text that is not UTF-8 is read with replacement
/// characters (the other client's file: only plain names are taken from it); our own file is never read so.
pub fn parse(text: &[u8], lossy: bool) -> R<Table> {
    parse_read(text, lossy).map(|r| r.0)
}

/// The same, and the lines of the string values that could not be read and were left out (only `lossy`: the other client's
/// file; the game's own Lua would stop at them, this goes on and says so)
pub fn parse_read(text: &[u8], lossy: bool) -> R<(Table, Vec<usize>)> {
    if text.len() > MAX_BYTES {
        return Err(format!("the file is {} MB: more than the {} MB this reads", text.len() >> 20, MAX_BYTES >> 20));
    }
    let body = if text.starts_with(&[0xEF, 0xBB, 0xBF]) { &text[3..] } else { text };
    let mut p = Parser { s: body, i: 0, line: 1, values: 0, lossy, unread: Vec::new(), hole: false };
    let top = p.file()?;
    Ok((top, p.unread))
}

// --- writing, as the engine writes (ui/user/prefs.cpp WriteFields) ---

fn is_ident(s: &str) -> bool {
    if s.is_empty() || s.as_bytes()[0].is_ascii_digit() {
        return false;
    }
    s.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_') && !RESERVED.contains(&s) && s != "continue"
}

fn quote(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' | '\\' => {
                out.push('\\');
                out.push(c);
            }
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\0' => out.push_str("\\0"),
            _ => out.push(c),
        }
    }
    out.push('"');
    out
}

// C's %.9g
fn g9(v: f64) -> String {
    let e = format!("{:.8e}", v);
    let (mant, exp) = e.split_once('e').unwrap_or((&e, "0"));
    let exp: i32 = exp.parse().unwrap_or(0);
    let trim = |s: &str| -> String {
        if s.contains('.') {
            s.trim_end_matches('0').trim_end_matches('.').to_string()
        } else {
            s.to_string()
        }
    };
    if exp < -4 || exp >= 9 {
        format!("{}e{}{:02}", trim(mant), if exp < 0 { '-' } else { '+' }, exp.abs())
    } else {
        trim(&format!("{:.*}", (8 - exp).max(0) as usize, v))
    }
}

fn num(v: f64) -> String {
    if v == v.floor() && v.abs() < 1e9 {
        format!("{}", v as i64)
    } else {
        g9(v)
    }
}

fn write_value(v: &Val, indent: usize, out: &mut String) {
    match v {
        Val::Num(n) => out.push_str(&num(*n)),
        Val::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Val::Str(s) => out.push_str(&quote(s)),
        Val::Table(t) => {
            if indent > 32 {
                out.push_str("{}");
                return;
            }
            out.push_str("{\n");
            write_fields(t, indent + 1, false, out);
            out.push_str(&" ".repeat(indent * 4));
            out.push('}');
        }
    }
}

fn write_fields(t: &[(Key, Val)], indent: usize, top: bool, out: &mut String) {
    let pad = " ".repeat(indent * 4);
    // the array part: 1..n, as luaL_getn finds it
    let mut n = 0usize;
    if !top {
        let by_number: HashMap<u64, &Val> = t.iter().filter_map(|(k, v)| if let Key::Num(x) = k { Some((x.to_bits(), v)) } else { None }).collect();
        while by_number.contains_key(&((n + 1) as f64).to_bits()) {
            n += 1;
        }
        for i in 1..=n {
            out.push_str(&pad);
            write_value(by_number[&(i as f64).to_bits()], indent, out);
            out.push_str(",\n");
        }
    }
    let mut nums: Vec<(f64, &Val)> = Vec::new();
    let mut strs: Vec<(&str, &Val)> = Vec::new();
    for (k, v) in t {
        match k {
            Key::Num(x) => {
                if !(*x == x.floor() && *x >= 1.0 && *x <= n as f64) {
                    nums.push((*x, v));
                }
            }
            Key::Str(s) => strs.push((s, v)),
        }
    }
    nums.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    strs.sort_by(|a, b| a.0.as_bytes().cmp(b.0.as_bytes()));
    for (x, v) in nums {
        out.push_str(&format!("{}[{}] = ", pad, num(x)));
        write_value(v, indent, out);
        out.push_str(if top { "\n" } else { ",\n" });
    }
    for (s, v) in strs {
        out.push_str(&pad);
        if is_ident(s) {
            out.push_str(s);
        } else if top {
            out.push_str(&format!("_G[{}]", quote(s)));
        } else {
            out.push_str(&format!("[{}]", quote(s)));
        }
        out.push_str(" = ");
        write_value(v, indent, out);
        out.push_str(if top { "\n" } else { ",\n" });
    }
}

/// The file's text, as the engine writes it.
pub fn write(top: &[(Key, Val)]) -> String {
    let mut out = String::new();
    write_fields(top, 0, true, &mut out);
    out
}

// --- what is taken ---

#[derive(Clone, Copy)]
pub(crate) enum Spec {
    Bool,
    /// a whole number from .. to
    Int(i64, i64),
    /// any number from .. to
    Num(f64, f64),
    Enum(&'static [&'static str]),
}

const FLAG: Spec = Spec::Int(0, 1);

// The options of a profile taken over (the keys the Options dialog of both clients shares): input, camera, interface and
// sound behaviour. Not the graphics, the adapters, the language, the logging, the paths, or anything not listed here.
pub(crate) const WHITELIST: &[(&str, Spec)] = &[
    ("arrow_keys_pan_main_view", FLAG),
    ("screen_edge_pans_main_view", FLAG),
    ("keyboard_pan_speed", Spec::Int(1, 1000)),
    ("keyboard_pan_accelerate_multiplier", Spec::Int(1, 50)),
    ("keyboard_rotate_speed", Spec::Int(1, 1000)),
    ("keyboard_rotate_accelerate_multiplier", Spec::Int(1, 50)),
    ("wheel_sensitivity", Spec::Int(1, 1000)),
    ("invert_middle_mouse_button", FLAG),
    ("tooltips", Spec::Bool),
    ("tooltip_delay", Spec::Int(0, 10000)),
    ("subtitles", Spec::Bool),
    ("show_attached_unit_lifebars", Spec::Bool),
    ("show_hotkeylabels", Spec::Bool),
    ("display_eta", Spec::Bool),
    ("econ_warnings", Spec::Bool),
    ("loading_tips", Spec::Bool),
    ("strat_icons_always_on", FLAG),
    ("strat_icon_scale", Spec::Num(0.1, 10.0)),
    ("hotbuild_cycle_reset_time", Spec::Int(0, 10000)),
    ("hotbuild_cycle_preview", FLAG),
    ("gui_zoom_pop_distance", Spec::Int(0, 1000)),
    ("selection_threshold_regular", Spec::Int(0, 1000)),
    ("selection_threshold_reclaim", Spec::Int(0, 1000)),
    ("selection_threshold_replay", Spec::Int(0, 1000)),
    ("selection_sets_double_tap_decay", Spec::Int(0, 10000)),
    ("reclaim_batching_distance_treshold", Spec::Int(0, 10000)),
    ("reclaim_overview_batching", FLAG),
    ("reclaim_overview_size_scale", Spec::Int(1, 100)),
    ("painting", Spec::Enum(&["on", "off"])),
    ("painting_duration", Spec::Int(0, 600)),
    ("painting_duration_observing", Spec::Int(0, 600)),
    ("camera_shake_intensity", Spec::Int(0, 100)),
    ("master_volume", Spec::Int(0, 100)),
    ("fx_volume", Spec::Int(0, 100)),
    ("music_volume", Spec::Int(0, 100)),
    ("vo_volume", Spec::Int(0, 100)),
    ("gui_all_race_templates", FLAG),
    ("gui_bigger_strat_build_icons", FLAG),
    ("gui_detailed_unitview", FLAG),
    ("gui_draggable_queue", FLAG),
    ("gui_enhanced_unitview", FLAG),
    ("gui_idle_engineer_avatars", FLAG),
    ("gui_improved_unit_deselection", FLAG),
    ("gui_render_armament_detail", FLAG),
    ("gui_render_custom_names", FLAG),
    ("gui_render_enemy_lifebars", FLAG),
    ("gui_seperate_idle_builders", FLAG),
    ("gui_template_name_cutoff", FLAG),
    ("gui_template_rotator", FLAG),
    ("gui_templates_factory", FLAG),
    ("gui_visible_template_names", FLAG),
];

pub(crate) fn spec_ok(spec: Spec, v: &Val) -> bool {
    match (spec, v) {
        (Spec::Bool, Val::Bool(_)) => true,
        (Spec::Int(a, b), Val::Num(x)) => *x == x.floor() && *x >= a as f64 && *x <= b as f64,
        (Spec::Num(a, b), Val::Num(x)) => *x >= a && *x <= b,
        (Spec::Enum(list), Val::Str(s)) => list.contains(&s.as_str()),
        _ => false,
    }
}

/// The key actions this game has, and the aliases (another client's name -> ours)
pub struct Names {
    known: HashSet<String>,
    aliases: HashMap<String, String>,
}

impl Names {
    pub fn bundled() -> Names {
        Names::from_json(include_str!("../keyimport_names.json")).expect("keyimport_names.json is plain JSON")
    }

    pub fn from_json(text: &str) -> Result<Names, String> {
        let v: Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
        let known = v["actions"].as_array().ok_or("no actions")?.iter().filter_map(|a| a.as_str().map(str::to_string)).collect();
        let aliases = v["aliases"]
            .as_object()
            .map(|o| o.iter().filter_map(|(k, t)| t.as_str().map(|t| (k.clone(), t.to_string()))).collect())
            .unwrap_or_default();
        Ok(Names { known, aliases })
    }

    pub fn len(&self) -> usize {
        self.known.len()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Skip {
    pub key: String,
    pub action: String,
    pub why: &'static str, // not_an_action | unknown | key_invalid | too_many
}

/// (fix-hotkeys, TODO 38) The hotkey preset a profile's keys belong to and its build keys of the player's own (hotkeys.lua: ReforgedHotkeys,
/// beside UserKeyMap); None: the preset's as it gives them. For the settings backup; the other client has none.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Layout {
    pub name: String,
    pub build: Option<Vec<(String, String)>>,
    pub unit: Option<Vec<(String, String)>>,
}

pub(crate) const LAYOUTS: [&str; 7] = ["original", "community", "alt", "single", "hotbuild", "alternative", "wasd"];

/// The layout of a settings file's current profile (our own file's)
pub fn layout_in(top: &[(Key, Val)], names: &Names) -> Option<Layout> {
    let Some(Val::Table(profile)) = get(top, "profile") else { return None };
    let current = match get(profile, "current") {
        Some(Val::Num(n)) if *n >= 1.0 && *n == n.floor() => *n as usize,
        _ => 1,
    };
    let Some(Val::Table(profiles)) = get(profile, "profiles") else { return None };
    let Some(Val::Table(p)) = get_idx(profiles, current) else { return None };
    let name = layout_of(p);
    if !LAYOUTS.contains(&name.as_str()) {
        return None;
    }
    let mut l = Layout { name: name.clone(), ..Layout::default() };
    if let Some(Val::Table(r)) = get(p, "ReforgedHotkeys") {
        if let Some(Val::Table(presets)) = get(r, "presets") {
            if let Some(Val::Table(one)) = get(presets, &name) {
                let layer = |n: &str| get(one, n).map(|v| read_map(Some(v), names, &mut Plan::default()).into_iter().filter(|(_, a)| is_build_key(a)).collect());
                l.build = layer("build");
                l.unit = layer("unit");
            }
        }
    }
    Some(l)
}

// A table in a table, made when it is not there
fn sub<'a>(t: &'a mut Table, name: &str) -> &'a mut Table {
    if !matches!(get(t, name), Some(Val::Table(_))) {
        set_str(t, name, Val::Table(Vec::new()));
    }
    table_mut(t, &Key::Str(name.into())).expect("just made")
}

// The profile put on a layout with these build keys, as the game does it (hotkeys.lua Stash, Unstash): the keys of the layout in use go
// aside under its name; the ones to restore are written after this.
fn put_layout(p: &mut Table, l: &Layout) {
    let before = layout_of(p);
    let mut aside: Vec<(&str, Option<Val>)> = Vec::new();
    if before != l.name {
        for (from, to) in [("UserKeyMap", "orders"), ("UserDebugKeyMap", "debugOrders"), ("UserKeyMapRemasterActions", "seen")] {
            aside.push((to, get(p, from).cloned()));
            del(p, from);
        }
    }
    set_str(sub(p, "options"), "reforged_hotkeys", Val::Str(l.name.clone()));
    let r = sub(p, "ReforgedHotkeys");
    set_str(r, "current", Val::Str(l.name.clone()));
    let presets = sub(r, "presets");
    for (to, v) in aside {
        del(sub(presets, &l.name), to);
        if let Some(v) = v {
            set_str(sub(presets, &before), to, v);
        }
    }
    let one = sub(presets, &l.name);
    for (n, keys) in [("build", &l.build), ("unit", &l.unit)] {
        match keys {
            Some(k) => set_str(one, n, table_of(k)),
            None => del(one, n),
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Plan {
    pub profile: String,
    pub keys: Vec<(String, String)>,
    pub debug_keys: Vec<(String, String)>,
    pub renamed: Vec<(String, String)>,
    pub skipped: Vec<Skip>,
    pub key_map_name: Option<String>,
    pub settings: Vec<(String, Val)>,
    pub refused: Vec<(String, &'static str)>, // option, why: value
    pub ignored: usize,                       // options not on the list
    pub own_actions: usize,                   // UserKeyActions entries, never taken
    pub templates: Vec<Val>,                  // the saved build templates, checked (fix-hotkeys)
    pub layout: Option<Layout>,               // a settings backup's only
    pub unread: Vec<usize>,                   // lines of string values that could not be read and were left out (fix-launcher2)
}

pub(crate) fn valid_key(k: &str) -> bool {
    !k.is_empty() && k.len() <= 40 && k.bytes().all(|c| (0x21..=0x7e).contains(&c) && c != b'"')
}

fn valid_action(a: &str) -> bool {
    !a.is_empty() && a.len() <= 80 && a.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
}

pub(crate) fn plain_name(s: &str) -> String {
    s.chars().filter(|c| !c.is_control()).take(40).collect()
}

pub(crate) fn judge(names: &Names, action: &str) -> Result<String, &'static str> {
    if !valid_action(action) {
        return Err("not_an_action");
    }
    if let Some(ours) = names.aliases.get(action) {
        return if names.known.contains(ours) { Ok(ours.clone()) } else { Err("unknown") };
    }
    if names.known.contains(action) {
        Ok(action.to_string())
    } else {
        Err("unknown")
    }
}

fn read_map(v: Option<&Val>, names: &Names, plan: &mut Plan) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    let Some(Val::Table(t)) = v else { return out };
    let mut seen_keys = HashSet::new();
    for (i, (k, a)) in t.iter().enumerate() {
        let (Key::Str(key), Val::Str(action)) = (k, a) else { continue };
        if i >= MAX_KEYS {
            if i == MAX_KEYS {
                plan.skipped.push(Skip { key: plain_name(key), action: plain_name(action), why: "too_many" });
            }
            continue;
        }
        if !valid_key(key) {
            plan.skipped.push(Skip { key: plain_name(key), action: plain_name(action), why: "key_invalid" });
            continue;
        }
        match judge(names, action) {
            Ok(ours) => {
                if ours != *action {
                    plan.renamed.push((action.clone(), ours.clone()));
                }
                if seen_keys.insert(key.clone()) {
                    out.push((key.clone(), ours));
                }
            }
            Err(why) => plan.skipped.push(Skip { key: plain_name(key), action: plain_name(action), why }),
        }
    }
    out.sort();
    out
}

/// A layout's file name, as the profile holds it ("hotbuildKeyMap.lua")
pub(crate) fn map_name_ok(s: &str) -> bool {
    !s.is_empty() && s.len() <= 40 && s.bytes().all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b' ' | b'-' | b'.'))
}

/// Whether an action of ours is a build key's (hotbuild.lua Families: a building family, a factory's units, one building or unit)
pub(crate) fn is_build_key(action: &str) -> bool {
    ["reforged_hotbuild_", "reforged_hotunit_", "reforged_hb_", "reforged_hu_", "reforged_ha_", "reforged_hau_", "reforged_one_"].iter().any(|p| action.starts_with(p))
}

const MAX_TEMPLATES: usize = 200;
const MAX_TEMPLATE_PARTS: usize = 500;

// One saved build template, in the original game's form (its /lua/ui/game/build_templates.lua): { templateData = { width, height,
// { blueprint, order, x, z }, ... }, name, icon }. Made anew from the checked parts; None when it has any other form.
fn clean_template(v: &Val) -> Option<Val> {
    let id_ok = |s: &str| (3..=60).contains(&s.len()) && s.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-');
    let Val::Table(t) = v else { return None };
    let Some(Val::Table(data)) = get(t, "templateData") else { return None };
    if data.len() < 3 || data.len() > MAX_TEMPLATE_PARTS + 2 {
        return None;
    }
    let mut out: Table = Vec::new();
    for i in 1..=data.len() {
        let item = match (i, get_idx(data, i)?) {
            (1 | 2, Val::Num(x)) => Val::Num(*x),
            (3.., Val::Table(e)) if e.len() == 4 => {
                let mut part: Table = Vec::new();
                for j in 1..=4 {
                    match (j, get_idx(e, j)?) {
                        (1, Val::Str(id)) if id_ok(id) => part.push((Key::Num(1.0), Val::Str(id.clone()))),
                        (2..=4, Val::Num(x)) => part.push((Key::Num(j as f64), Val::Num(*x))),
                        _ => return None,
                    }
                }
                Val::Table(part)
            }
            _ => return None,
        };
        out.push((Key::Num(i as f64), item));
    }
    let name = match get(t, "name") {
        Some(Val::Str(s)) => s.chars().filter(|c| !c.is_control()).take(120).collect(),
        _ => String::new(),
    };
    let icon = match get(t, "icon") {
        Some(Val::Str(s)) if id_ok(s) => Val::Str(s.clone()),
        _ => Val::Bool(false),
    };
    Some(Val::Table(vec![
        (Key::Str("templateData".into()), Val::Table(out)),
        (Key::Str("name".into()), Val::Str(if name.is_empty() { "Template".into() } else { name })),
        (Key::Str("icon".into()), icon),
    ]))
}

fn read_templates(v: Option<&Val>) -> Vec<Val> {
    let Some(Val::Table(t)) = v else { return Vec::new() };
    (1..=t.len().min(MAX_TEMPLATES)).filter_map(|i| get_idx(t, i)).filter_map(clean_template).collect()
}

/// What the file would give: its current profile's keys and options, judged. Nothing is written.
pub fn plan(top: &[(Key, Val)], names: &Names) -> R<Plan> {
    let Some(Val::Table(profile)) = get(top, "profile") else { return Err("it has no profile (this is not a Game.prefs file)".into()) };
    let Some(Val::Table(profiles)) = get(profile, "profiles") else { return Err("it has no profiles".into()) };
    let current = match get(profile, "current") {
        Some(Val::Num(n)) if *n >= 1.0 && *n == n.floor() => *n as usize,
        _ => 1,
    };
    let Some(Val::Table(p)) = get_idx(profiles, current) else { return Err("its current profile is missing".into()) };
    let mut plan = Plan { profile: match get(p, "Name") { Some(Val::Str(s)) => plain_name(s), _ => String::new() }, ..Plan::default() };
    plan.keys = read_map(get(p, "UserKeyMap"), names, &mut plan);
    plan.debug_keys = read_map(get(p, "UserDebugKeyMap"), names, &mut plan);
    if let Some(Val::Str(s)) = get(p, "UserKeyMapName") {
        if map_name_ok(s) {
            plan.key_map_name = Some(s.clone());
        }
    }
    if let Some(Val::Table(t)) = get(p, "UserKeyActions") {
        plan.own_actions = t.len();
    }
    plan.templates = read_templates(get(p, "build_templates"));
    if let Some(Val::Table(opts)) = get(p, "options") {
        let mut listed = 0usize;
        for (name, spec) in WHITELIST {
            if let Some(v) = get(opts, name) {
                listed += 1;
                if spec_ok(*spec, v) {
                    plan.settings.push((name.to_string(), v.clone()));
                } else {
                    plan.refused.push((name.to_string(), "value"));
                }
            }
        }
        plan.ignored = opts.iter().filter(|(k, _)| matches!(k, Key::Str(_))).count().saturating_sub(listed);
    }
    Ok(plan)
}

fn val_json(v: &Val) -> Value {
    match v {
        Val::Num(n) => json!(n),
        Val::Bool(b) => json!(b),
        Val::Str(s) => json!(s),
        Val::Table(_) => Value::Null,
    }
}

impl Plan {
    pub fn report(&self) -> Value {
        json!({
            "profile": self.profile,
            "keys": self.keys.len(),
            "debugKeys": self.debug_keys.len(),
            "keyMapName": self.key_map_name,
            "renamed": self.renamed.iter().map(|(a, b)| json!([a, b])).collect::<Vec<_>>(),
            "skipped": self.skipped.iter().map(|s| json!({ "key": s.key, "action": s.action, "why": s.why })).collect::<Vec<_>>(),
            "settings": self.settings.iter().map(|(k, v)| json!({ "key": k, "value": val_json(v) })).collect::<Vec<_>>(),
            "refused": self.refused.iter().map(|(k, w)| json!({ "key": k, "why": w })).collect::<Vec<_>>(),
            "templates": self.templates.len(),
            "ignored": self.ignored,
            "ownActions": self.own_actions,
            "unreadCount": self.unread.len(),
            "unread": self.unread.iter().take(20).collect::<Vec<_>>(),
        })
    }
}

// --- putting it into our file ---

fn table_of(pairs: &[(String, String)]) -> Val {
    Val::Table(pairs.iter().map(|(k, a)| (Key::Str(k.clone()), Val::Str(a.clone()))).collect())
}

/// Our file's data with the plan put into its current profile (what `keys` and `settings` allow)
pub fn merged(ours: &[(Key, Val)], plan: &Plan, keys: bool, settings: bool) -> R<Table> {
    let mut top: Table = ours.to_vec();
    let missing = "your game's settings file has no profile yet: start the game once, then import";
    let profile = table_mut(&mut top, &Key::Str("profile".into())).ok_or(missing)?;
    let cur = match get(profile, "current") {
        Some(Val::Num(n)) if *n >= 1.0 && *n == n.floor() => *n as usize,
        _ => 1,
    };
    let profiles = table_mut(profile, &Key::Str("profiles".into())).ok_or(missing)?;
    let p = table_mut(profiles, &Key::Num(cur as f64)).ok_or(missing)?;
    if keys {
        if let Some(l) = &plan.layout {
            put_layout(p, l);
        }
        // (a map whose every key was skipped leaves the player's own alone)
        if !plan.keys.is_empty() {
            set_str(p, "UserKeyMap", table_of(&plan.keys));
            if let Some(n) = &plan.key_map_name {
                set_str(p, "UserKeyMapName", Val::Str(n.clone()));
            }
            // (the note of the own actions the saved map has seen starts again: the game puts its own keys where free)
            del(p, "UserKeyMapRemasterActions");
            if plan.layout.is_none() && plan.keys.iter().any(|(_, a)| is_build_key(a)) {
                clear_layers(p);
            }
            // (told once by the game: the keys whose action has no match here)
            let left: Table = plan.skipped.iter().filter(|s| s.why == "unknown").take(100).enumerate().map(|(i, s)| {
                (Key::Num((i + 1) as f64), Val::Table(vec![(Key::Num(1.0), Val::Str(s.key.clone())), (Key::Num(2.0), Val::Str(s.action.clone()))]))
            }).collect();
            if left.is_empty() {
                del(p, "ReforgedImportNote");
            } else {
                set_str(p, "ReforgedImportNote", Val::Table(vec![(Key::Str("left".into()), Val::Table(left))]));
            }
        }
        if !plan.debug_keys.is_empty() {
            set_str(p, "UserDebugKeyMap", table_of(&plan.debug_keys));
        }
    }
    if settings && !plan.settings.is_empty() {
        let mut opts = match get(p, "options") {
            Some(Val::Table(t)) => t.clone(),
            _ => Vec::new(),
        };
        for (k, v) in &plan.settings {
            set_str(&mut opts, k, v.clone());
        }
        set_str(p, "options", Val::Table(opts));
    }
    if settings && !plan.templates.is_empty() {
        // (after the player's own; one they have already is not added again)
        let mut mine: Table = match get(p, "build_templates") {
            Some(Val::Table(t)) => t.clone(),
            _ => Vec::new(),
        };
        let data = |v: &Val| if let Val::Table(t) = v { get(t, "templateData").map(value_text) } else { None };
        let mut have: HashSet<Option<String>> = mine.iter().map(|(_, v)| data(v)).collect();
        let mut n = (1..).take_while(|i| get_idx(&mine, *i).is_some()).count();
        for t in &plan.templates {
            if have.insert(data(t)) {
                n += 1;
                set(&mut mine, Key::Num(n as f64), t.clone());
            }
        }
        set_str(p, "build_templates", Val::Table(mine));
    }
    Ok(top)
}

fn value_text(v: &Val) -> String {
    let mut out = String::new();
    write_value(v, 0, &mut out);
    out
}

/// The layout the profile's UserKeyMap belongs to (hotkeys.lua Preset)
fn layout_of(p: &[(Key, Val)]) -> String {
    if let Some(Val::Table(r)) = get(p, "ReforgedHotkeys") {
        if let Some(Val::Str(s)) = get(r, "current") {
            return s.clone();
        }
    }
    match get(p, "options") {
        Some(Val::Table(o)) => match get(o, "reforged_hotkeys") {
            Some(Val::Str(s)) => s.clone(),
            _ => "alt".into(),
        },
        _ => "alt".into(),
    }
}

// That layout's build keys of the player's own taken out of its record (the game puts the imported ones there)
fn clear_layers(p: &mut Table) {
    let name = layout_of(p);
    let Some(r) = table_mut(p, &Key::Str("ReforgedHotkeys".into())) else { return };
    let Some(presets) = table_mut(r, &Key::Str("presets".into())) else { return };
    if let Some(one) = table_mut(presets, &Key::Str(name)) {
        del(one, "build");
        del(one, "unit");
    }
}

pub(crate) fn write_whole(path: &Path, text: &str) -> R<()> {
    let tmp = PathBuf::from(format!("{}.tmp", path.display()));
    std::fs::write(&tmp, text).map_err(|e| format!("{}: {}", tmp.display(), e))?;
    match std::fs::read(&tmp) {
        Ok(back) if back == text.as_bytes() => {}
        _ => {
            let _ = std::fs::remove_file(&tmp);
            return Err("the new file could not be written whole; yours is untouched".into());
        }
    }
    sc64_online::place::rename(&tmp, path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        format!("{}: {}", path.display(), e)
    })
}

/// Everything after the choice: the source's text, our file, the parts the player ticked. The result names the backup.
pub fn apply(source: &[u8], ours: &Path, keys: bool, settings: bool, names: &Names, stamp: &str) -> Result<Value, CE> {
    if !keys && !settings {
        return Err(ce("unticked", ""));
    }
    let (theirs, unread) = parse_read(source, true).map_err(|e| ce("refused", e))?;
    let mut plan = plan(&theirs, names).map_err(|e| ce("nothing", e))?;
    plan.unread = unread;
    let bytes = std::fs::read(ours).map_err(|_| ce("no_ours", ""))?;
    let mine = parse(&bytes, false).map_err(|e| ce("ours_bad", e))?;
    let top = merged(&mine, &plan, keys, settings).map_err(|e| ce("no_ours", e))?;
    let text = write(&top);
    // the file written must read back as the same data
    if parse(text.as_bytes(), false).map(|t| write(&t)).as_deref() != Ok(text.as_str()) {
        return Err(ce("write", "the new file did not read back the same"));
    }
    let name = ours.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "Game.prefs".into());
    let backup = ours.with_file_name(format!("{}.before-import-{}", name, stamp));
    std::fs::copy(ours, &backup).map_err(|e| ce("write", format!("the backup could not be made: {}", e)))?;
    write_whole(ours, &text).map_err(|e| ce("write", e))?;
    let mut r = plan.report();
    r["backup"] = json!(backup.display().to_string());
    r["wroteKeys"] = json!(keys && !plan.keys.is_empty());
    r["wroteSettings"] = json!(settings && !(plan.settings.is_empty() && plan.templates.is_empty()));
    Ok(r)
}

// --- the commands ---

fn other_default_file() -> PathBuf {
    PathBuf::from(crate::local_app_data()).join("Gas Powered Games").join("Supreme Commander Forged Alliance").join("Game.prefs")
}

pub(crate) fn our_file() -> PathBuf {
    PathBuf::from(crate::local_app_data()).join("FA Remastered").join("Game.prefs")
}

// A refusal: a code the page has its words for (ui/keyimport.js ERROR), and the detail (a line of the file, a path)
type CE = (&'static str, String);

fn ce(code: &'static str, detail: impl Into<String>) -> CE {
    (code, detail.into())
}

fn bad(e: CE) -> Value {
    let text = match e.0 {
        "no_file" => "The other client's settings file was not found where it keeps it.",
        "too_big" => "This file is too big to be a settings file.",
        "refused" => "This file is refused. It is not plain settings: nothing in it was run.",
        "nothing" => "This file has nothing to import.",
        "running" => "The game is running. Close it first.",
        "no_ours" => "Your game has no settings file yet. Start it once, then import.",
        "ours_bad" => "Your game's settings file could not be read, so nothing was changed.",
        "unticked" => "Nothing is ticked.",
        _ => "The import could not be written. Nothing was changed.",
    };
    json!({ "ok": false, "code": e.0, "detail": e.1, "error": if e.1.is_empty() { text.to_string() } else { format!("{} {}", text, e.1) } })
}

// the text to read: the page's (a file the player chose, already read there), else the default file's
fn source_bytes(text: Option<String>, path: &Path) -> Result<(Vec<u8>, &'static str), CE> {
    if let Some(t) = text {
        if t.len() > MAX_BYTES {
            return Err(ce("too_big", format!("{} MB", t.len() >> 20)));
        }
        return Ok((t.into_bytes(), "chosen"));
    }
    let len = std::fs::metadata(path).map_err(|_| ce("no_file", ""))?.len();
    if len > MAX_BYTES as u64 {
        return Err(ce("too_big", format!("{} MB", len >> 20)));
    }
    std::fs::read(path).map(|b| (b, "default")).map_err(|e| ce("no_file", e.to_string()))
}

pub fn preview_at(text: Option<String>, other: &Path, ours: &Path, names: &Names) -> Value {
    let (bytes, from) = match source_bytes(text, other) {
        Ok(b) => b,
        Err(e) => return bad(e),
    };
    let (top, unread) = match parse_read(&bytes, true) {
        Ok(t) => t,
        Err(e) => return bad(ce("refused", e)),
    };
    match plan(&top, names) {
        Ok(mut p) => {
            p.unread = unread;
            let mut r = p.report();
            r["ok"] = json!(true);
            r["from"] = json!(from);
            r["ready"] = json!(ours.is_file());
            r["actions"] = json!(names.len());
            r
        }
        Err(e) => bad(ce("nothing", e)),
    }
}

/// (launcher 0.20.4, PR-144) The name of the game's own current profile, read from its Game.prefs (nothing is written): the
/// name its own menus show and under which its replays and saved games are filed. "" when the game has made none yet.
pub fn game_profile_name(file: &Path) -> String {
    let Ok(bytes) = std::fs::read(file) else { return String::new() };
    let Ok(top) = parse(&bytes, true) else { return String::new() };
    let Some(Val::Table(profile)) = get(&top, "profile") else { return String::new() };
    let Some(Val::Table(profiles)) = get(profile, "profiles") else { return String::new() };
    let current = match get(profile, "current") {
        Some(Val::Num(n)) if *n >= 1.0 && *n == n.floor() => *n as usize,
        _ => 1,
    };
    match get_idx(profiles, current) {
        Some(Val::Table(p)) => match get(p, "Name") {
            Some(Val::Str(s)) => plain_name(s),
            _ => String::new(),
        },
        _ => String::new(),
    }
}

#[tauri::command]
pub async fn game_profile() -> Value {
    tauri::async_runtime::spawn_blocking(|| json!({ "ok": true, "name": game_profile_name(&our_file()) }))
        .await
        .unwrap_or_else(|e| crate::fail(e.to_string()))
}

#[tauri::command]
pub async fn keyimport_preview(text: Option<String>) -> Value {
    tauri::async_runtime::spawn_blocking(move || preview_at(text, &other_default_file(), &our_file(), &Names::bundled()))
        .await
        .unwrap_or_else(|e| crate::fail(e.to_string()))
}

#[tauri::command]
pub async fn keyimport_apply(text: Option<String>, keys: bool, settings: bool) -> Value {
    tauri::async_runtime::spawn_blocking(move || {
        // (never while a game runs: it keeps its settings in memory and writes them over this file when it closes)
        if crate::running_programs().iter().any(|n| n.starts_with("moho64ui")) {
            return bad(ce("running", ""));
        }
        let (bytes, _) = match source_bytes(text, &other_default_file()) {
            Ok(b) => b,
            Err(e) => return bad(e),
        };
        match apply(&bytes, &our_file(), keys, settings, &Names::bundled(), &crate::stamp()) {
            Ok(mut r) => {
                r["ok"] = json!(true);
                r
            }
            Err(e) => bad(e),
        }
    })
    .await
    .unwrap_or_else(|e| crate::fail(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names() -> Names {
        Names::from_json(r#"{"actions":["attack","capture","move","stop","patrol","reclaim","reforged_hotbuild_extractor","debug_grid"],"aliases":{"other_stop":"stop","other_gone":"nonesuch"}}"#).unwrap()
    }

    // a file as the other client writes one: its defaults' keys (keys.md: Attack A, Capture C, Move M, Patrol P, Reclaim E, Stop S),
    // actions this game has not, an alias, a key of its own, and options of every kind
    fn theirs() -> String {
        r#"CPUBenchmark = 59
Options = {
    Log = {
        Filter = "*debug:",
    },
}
profile = {
    current = 2,
    profiles = {
        {
            Name = "Someone else",
            UserKeyMap = {
                A = "capture",
            },
        },
        {
            Name = "Pilot \"One\"",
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
                E = "reclaim",
                M = "move",
                P = "patrol",
                S = "other_stop",
                ["Alt-E"] = "reforged_hotbuild_extractor",
                ["Ctrl-Alt-Z"] = "faf_only_action",
                ["Ctrl-Q"] = "reforged_not_in_this_game",
                ["Ctrl-W"] = "other_gone",
                ["Ctrl-Y"] = "bad name; os.execute()",
                ["bad key"] = "attack",
            },
            UserKeyMapName = "hotbuild",
            options = {
                arrow_keys_pan_main_view = 1,
                keyboard_pan_speed = 120,
                master_volume = 250,
                painting = "on",
                primary_adapter = "1920,1080,60",
                strat_icon_scale = 1.5,
                tooltips = false,
                wheel_sensitivity = 40,
                world_border = true,
                mod_list = {
                    "a",
                },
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

    #[test]
    fn data_parses_and_code_is_refused() {
        let t = parse(theirs().as_bytes(), true).unwrap();
        assert_eq!(get(&t, "CPUBenchmark"), Some(&Val::Num(59.0)));
        // refused, each with its line
        for (text, word) in [
            ("a = os.execute(\"x\")\n", "code"),
            ("a = 1 + 2\n", "plain data"),
            ("a = { b = 1 + 2 }\n", "a , or"),
            ("print(\"x\")\n", "plain data"),
            ("function f() end\n", "code"),
            ("local a = 1\n", "code"),
            ("a = {\n  b = function() end,\n}\n", "code"),
            ("a = { b = c }\n", "code"),
            ("a = nil\n", "code"),
            ("a = \"unclosed\n", "not closed"),
            ("a = {\n b = 1,\n", "not closed"),
            ("a = [[long]]\n", "plain data"),
            ("a = {[[x]]}\n", "long strings"),
            ("a = 0x10\n", "followed"),
            ("a = 1e999\n", "does not fit"),
            ("a == 1\n", "plain data"),
            ("_G.x = 1\n", "plain data"),
            ("a = {} b = 2 c\n", "plain data"),
        ] {
            let e = parse(text.as_bytes(), true).unwrap_err();
            assert!(e.starts_with("line "), "{:?}: {}", text, e);
            assert!(e.contains(word), "{:?}: {}", text, e);
        }
        assert!(parse(b"a = os.execute(\"x\")\n", true).unwrap_err().starts_with("line 1:"));
        assert!(parse(b"\n\nb = 1\nc = g()\n", true).unwrap_err().starts_with("line 4:"));
    }

    #[test]
    fn caps_hold() {
        // too big
        let big = vec![b' '; MAX_BYTES + 1];
        assert!(parse(&big, true).unwrap_err().contains("MB"));
        // too deep
        let mut deep = String::from("a = ");
        for _ in 0..40 {
            deep.push('{');
        }
        for _ in 0..40 {
            deep.push('}');
        }
        assert!(parse(deep.as_bytes(), true).unwrap_err().contains("too deep"));
        let mut ok = String::from("a = ");
        for _ in 0..30 {
            ok.push('{');
        }
        for _ in 0..30 {
            ok.push('}');
        }
        assert!(parse(ok.as_bytes(), true).is_ok());
        // a long string, and too many values within the size cap
        let long = format!("a = \"{}\"\n", "x".repeat(MAX_STRING + 10));
        assert!(parse(long.as_bytes(), true).unwrap_err().contains("too long"));
        let many = format!("a = {{{}}}\n", "1,".repeat(MAX_VALUES + 5));
        assert!(parse(many.as_bytes(), true).unwrap_err().contains("too many"));
        // many different keys, at the top and in a table: found by hash, not by walking (this took minutes before)
        let t0 = std::time::Instant::now();
        let wide: String = (0..80_000).map(|i| format!("k{} = {{ f{} = 1, g = {{ 1, 2 }} }}
", i, i)).collect();
        let t = parse(wide.as_bytes(), true).unwrap();
        assert_eq!(t.len(), 80_000);
        let text = write(&t);
        assert_eq!(write(&parse(text.as_bytes(), true).unwrap()), text);
        let arr = format!("a = {{{}}}
", "7,".repeat(300_000));
        let t2 = parse(arr.as_bytes(), true).unwrap();
        assert!(write(&t2).len() > 600_000);
        assert!(t0.elapsed().as_secs() < 30, "{:?}", t0.elapsed());
        // not UTF-8: refused for our own file, read with replacements for theirs
        assert!(parse(b"a = \"\xff\"\n", false).is_err());
        assert!(parse(b"a = \"\xff\"\n", true).is_ok());
    }

    #[test]
    fn the_plan_keeps_what_the_game_has() {
        let t = parse(theirs().as_bytes(), true).unwrap();
        let p = plan(&t, &names()).unwrap();
        assert_eq!(p.profile, "Pilot \"One\"");
        // the current profile (2), not the first: A is attack, not capture
        let keys: HashMap<_, _> = p.keys.iter().cloned().collect();
        assert_eq!(keys["A"], "attack");
        assert_eq!(keys["S"], "stop", "the alias");
        assert_eq!(keys["Alt-E"], "reforged_hotbuild_extractor");
        assert_eq!(p.keys.len(), 7);
        assert_eq!(p.renamed, vec![("other_stop".to_string(), "stop".to_string())]);
        // skipped: an action the game has not, one of ours it has not, an alias to nothing, a bad name, a bad key
        let why = |key: &str| p.skipped.iter().find(|s| s.key == key).map(|s| s.why);
        assert_eq!(why("Ctrl-Alt-Z"), Some("unknown"));
        assert_eq!(why("Ctrl-Q"), Some("unknown"));
        assert_eq!(why("Ctrl-W"), Some("unknown"));
        assert_eq!(why("Ctrl-Y"), Some("not_an_action"));
        assert_eq!(why("bad key"), Some("key_invalid"));
        assert_eq!(p.skipped.len(), 5);
        assert_eq!(p.debug_keys, vec![("Ctrl-Shift-G".to_string(), "debug_grid".to_string())]);
        assert_eq!(p.key_map_name.as_deref(), Some("hotbuild"));
        assert_eq!(p.own_actions, 1, "counted, never taken");
    }

    #[test]
    fn only_the_whitelist_of_options_with_good_values() {
        let t = parse(theirs().as_bytes(), true).unwrap();
        let p = plan(&t, &names()).unwrap();
        let s: HashMap<_, _> = p.settings.iter().cloned().collect();
        assert_eq!(s["arrow_keys_pan_main_view"], Val::Num(1.0));
        assert_eq!(s["keyboard_pan_speed"], Val::Num(120.0));
        assert_eq!(s["strat_icon_scale"], Val::Num(1.5));
        assert_eq!(s["tooltips"], Val::Bool(false));
        assert_eq!(s["painting"], Val::Str("on".into()));
        assert_eq!(s["wheel_sensitivity"], Val::Num(40.0));
        assert_eq!(p.settings.len(), 6);
        // master_volume 250 is out of range; the adapter, the border and the mod list are not on the list
        assert_eq!(p.refused, vec![("master_volume".to_string(), "value")]);
        assert_eq!(p.ignored, 3);
        for (k, _) in WHITELIST {
            assert!(!k.contains("adapter") && !k.contains("path") && !k.contains("mod") && !k.contains("account"), "{}", k);
        }
        // a wrong type is refused too
        let t = parse(b"profile = { current = 1, profiles = { { Name = \"x\", options = { tooltips = 1, painting = \"maybe\", tooltip_delay = \"5\" } } } }", true).unwrap();
        let p = plan(&t, &names()).unwrap();
        assert!(p.settings.is_empty() && p.refused.len() == 3, "{:?}", p);
    }

    #[test]
    fn no_profile_no_import() {
        let t = parse(b"a = 1\n", true).unwrap();
        assert!(plan(&t, &names()).unwrap_err().contains("no profile"));
        let t = parse(b"profile = { current = 3, profiles = { { Name = \"x\" } } }\n", true).unwrap();
        assert!(plan(&t, &names()).unwrap_err().contains("missing"));
    }

    // our file, as the engine writes one
    fn ours() -> String {
        r#"CPUBenchmark = 59
_G["odd name"] = true
profile = {
    current = 1,
    profiles = {
        {
            Name = "me",
            Notify_acus_disabled = false,
            UserKeyMap = {
                Z = "stop",
            },
            UserKeyMapRemasterActions = {
                "remaster_stats",
            },
            options = {
                keyboard_pan_speed = 90,
                painting = "off",
                strat_icon_scale = 0.5,
            },
            skin = "uef",
        },
    },
}
"#
        .to_string()
    }

    #[test]
    fn write_is_the_engines_format() {
        // parse and write of a file the engine wrote is byte for byte the same
        let t = parse(ours().as_bytes(), false).unwrap();
        assert_eq!(write(&t), ours());
        for (v, s) in [(0.5, "0.5"), (1.5, "1.5"), (100.0, "100"), (-3.0, "-3"), (0.1, "0.1"), (1e-5, "1e-05"), (123456789.5, "123456790"), (2.5e9, "2.5e+09"), (0.25, "0.25")] {
            assert_eq!(num(v), s);
        }
        assert_eq!(quote("a\"b\\c\nd\re"), "\"a\\\"b\\\\c\\nd\\re\"");
        // the real shape: keys as escapes, an array of tables, nested tables
        let sample = "Windows = {\n    Debug = {\n        height = 550,\n    },\n}\nlist = {\n    {\n        Samples = 0,\n    },\n    {\n        Samples = 2,\n        UnitCount = {\n            Max = 0,\n        },\n    },\n    Samples = 25,\n}\ns = \"\\\\u54\\\\u33\"\n";
        let t = parse(sample.as_bytes(), false).unwrap();
        assert_eq!(write(&t), sample);
    }

    #[test]
    fn a_file_the_engine_wrote_round_trips_and_gives_its_options() {
        // (keyimport_engine_file.prefs: the project's own test profile, a made-up player's file as the engine wrote it, 36 KB: the real shape)
        let bytes: &[u8] = include_bytes!("keyimport_engine_file.prefs");
        let t = parse(bytes, false).unwrap();
        assert_eq!(write(&t).as_bytes(), bytes, "the engine's own file is written back byte for byte");
        // as the other client's file it gives its options on the list and nothing else
        let p = plan(&t, &Names::bundled()).unwrap();
        let s: HashMap<_, _> = p.settings.iter().cloned().collect();
        assert_eq!(s["wheel_sensitivity"], Val::Num(40.0));
        assert_eq!(s["keyboard_pan_speed"], Val::Num(90.0));
        assert!(p.keys.is_empty() && p.refused.is_empty() && p.ignored > 100, "{} ignored", p.ignored);
        assert!(!p.settings.iter().any(|(k, _)| k.contains("adapter") || k.contains("remaster") || k.contains("shadow")));
    }

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("sc64-keyimport-{}-{}", name, std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    // (launcher 0.20.4, PR-144) the game's own profile name, as the replays and saves are filed under it: the current one
    #[test]
    fn game_profile_name_is_the_current_profiles() {
        let d = temp("profname");
        let f = d.join("Game.prefs");
        assert_eq!(game_profile_name(&f), "", "no file: no name");
        std::fs::write(&f, "profile = {\n  current = 2,\n  profiles = {\n    { Name = 'first' },\n    { Name = 'Second One' },\n  },\n}\nversion = { major = 1 }\n").unwrap();
        assert_eq!(game_profile_name(&f), "Second One");
        std::fs::write(&f, "profile = { profiles = { { Name = 'only' } } }\n").unwrap();
        assert_eq!(game_profile_name(&f), "only", "no current: the first");
        std::fs::write(&f, "this is not a prefs file {{{").unwrap();
        assert_eq!(game_profile_name(&f), "");
    }

    #[test]
    fn apply_backs_up_then_writes_into_the_current_profile() {
        let d = temp("apply");
        let f = d.join("Game.prefs");
        std::fs::write(&f, ours()).unwrap();
        let r = apply(theirs().as_bytes(), &f, true, true, &names(), "20261212-101500").unwrap();
        assert_eq!(r["keys"], 7);
        assert_eq!(r["wroteKeys"], true);
        let backup = PathBuf::from(r["backup"].as_str().unwrap());
        assert_eq!(std::fs::read_to_string(&backup).unwrap(), ours(), "the copy is the file as it was");
        assert!(backup.file_name().unwrap().to_string_lossy().ends_with("before-import-20261212-101500"));
        let now = parse(&std::fs::read(&f).unwrap(), false).unwrap();
        let Some(Val::Table(p)) = get(&now, "profile") else { panic!() };
        let Some(Val::Table(ps)) = get(p, "profiles") else { panic!() };
        let Some(Val::Table(me)) = get_idx(ps, 1) else { panic!() };
        // the keys are theirs, the note of seen own actions is gone, the rest of the profile stays
        let Some(Val::Table(km)) = get(me, "UserKeyMap") else { panic!() };
        assert_eq!(get(km, "A"), Some(&Val::Str("attack".into())));
        assert_eq!(get(km, "Z"), None);
        assert_eq!(get(me, "UserKeyMapRemasterActions"), None);
        assert_eq!(get(me, "UserKeyMapName"), Some(&Val::Str("hotbuild".into())));
        assert_eq!(get(me, "Name"), Some(&Val::Str("me".into())));
        assert_eq!(get(me, "skin"), Some(&Val::Str("uef".into())));
        assert_eq!(get(me, "Notify_acus_disabled"), Some(&Val::Bool(false)));
        let Some(Val::Table(o)) = get(me, "options") else { panic!() };
        assert_eq!(get(o, "keyboard_pan_speed"), Some(&Val::Num(120.0)));
        assert_eq!(get(o, "painting"), Some(&Val::Str("on".into())));
        assert_eq!(get(o, "master_volume"), None, "a refused value is not written");
        assert_eq!(get(o, "world_border"), None);
        assert_eq!(get(o, "mod_list"), None);
        assert_eq!(get(&now, "odd name"), Some(&Val::Bool(true)));
        // never the player's own console actions
        assert!(!std::fs::read_to_string(&f).unwrap().contains("os.execute"));
        assert!(!d.join("Game.prefs.tmp").exists());
        // only the keys, only the options
        std::fs::write(&f, ours()).unwrap();
        apply(theirs().as_bytes(), &f, false, true, &names(), "20261212-101501").unwrap();
        let text = std::fs::read_to_string(&f).unwrap();
        assert!(text.contains("Z = \"stop\"") && text.contains("keyboard_pan_speed = 120"), "{}", text);
        std::fs::write(&f, ours()).unwrap();
        apply(theirs().as_bytes(), &f, true, false, &names(), "20261212-101502").unwrap();
        let text = std::fs::read_to_string(&f).unwrap();
        assert!(text.contains("A = \"attack\"") && text.contains("keyboard_pan_speed = 90"), "{}", text);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn apply_refuses_without_touching_anything() {
        let d = temp("refuse");
        let f = d.join("Game.prefs");
        // no file of ours yet
        assert!(apply(theirs().as_bytes(), &f, true, true, &names(), "s").unwrap_err().0 == "no_ours");
        // a file of theirs with code
        std::fs::write(&f, ours()).unwrap();
        let e = apply(b"a = os.execute(\"x\")\n", &f, true, true, &names(), "s").unwrap_err();
        assert!(e.0 == "refused" && e.1.starts_with("line 1:"), "{:?}", e);
        // ours not readable as data
        std::fs::write(&f, "this is not a prefs file {{{").unwrap();
        assert!(apply(theirs().as_bytes(), &f, true, true, &names(), "s").unwrap_err().0 == "ours_bad");
        assert_eq!(std::fs::read_to_string(&f).unwrap(), "this is not a prefs file {{{");
        // ours with no profile
        std::fs::write(&f, "a = 1\n").unwrap();
        assert!(apply(theirs().as_bytes(), &f, true, true, &names(), "s").unwrap_err().0 == "no_ours");
        // nothing ticked
        std::fs::write(&f, ours()).unwrap();
        assert!(apply(theirs().as_bytes(), &f, false, false, &names(), "s").unwrap_err().0 == "unticked");
        // a map with no kept key leaves the player's own keys
        let all_skipped = b"profile = { current = 1, profiles = { { Name = \"x\", UserKeyMap = { A = \"nonesuch\" } } } }";
        apply(all_skipped, &f, true, true, &names(), "s2").unwrap();
        assert_eq!(std::fs::read_to_string(&f).unwrap(), ours());
        let leftovers: Vec<_> = std::fs::read_dir(&d).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        assert!(!leftovers.iter().any(|n| n.ends_with(".tmp")), "{:?}", leftovers);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn preview_reports_and_writes_nothing() {
        let d = temp("preview");
        let other = d.join("their.prefs");
        let mine = d.join("Game.prefs");
        std::fs::write(&other, theirs()).unwrap();
        let r = preview_at(None, &other, &mine, &names());
        assert_eq!(r["ok"], true);
        assert_eq!(r["from"], "default");
        assert_eq!(r["ready"], false, "our file is not there yet");
        assert_eq!(r["keys"], 7);
        assert_eq!(r["skipped"].as_array().unwrap().len(), 5);
        // a file the player chose is the page's text
        let r = preview_at(Some(theirs()), &d.join("none"), &mine, &names());
        assert_eq!(r["from"], "chosen");
        assert_eq!(r["settings"].as_array().unwrap().len(), 6);
        // a file with code, a missing file, a file that is no prefs file
        let r = preview_at(Some("x = io.open('a')\n".into()), &other, &mine, &names());
        assert_eq!(r["ok"], false);
        assert!(r["code"] == "refused" && r["detail"].as_str().unwrap().starts_with("line 1:"), "{}", r);
        assert_eq!(preview_at(None, &d.join("none"), &mine, &names())["ok"], false);
        assert_eq!(preview_at(Some("a = 1\n".into()), &other, &mine, &names())["ok"], false);
        assert!(!mine.exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    // a prefs file with the other client's own action names, judged by the table that ships with the launcher
    #[test]
    fn the_other_clients_names_import_to_our_actions() {
        let text = r#"profile = {
    current = 1,
    profiles = {
        {
            Name = "Pilot",
            UserKeyMap = {
                ["Ctrl-1"] = "SaveCameraPosition1",
                ["Alt-1"] = "RestoreCameraPosition1",
                ["Z"] = "lock_zoom",
                ["F"] = "cam_free",
                ["Ctrl-N"] = "next_cam_position",
                ["W"] = "builders",
                ["Shift-W"] = "alt_builders",
                ["Q"] = "mobilearty",
                ["Ctrl-U"] = "upgrade_structure",
                ["Ctrl-T"] = "t3_tank",
                ["Ctrl-G"] = "toggle_ai_screen",
                ["Ctrl-V"] = "toggle_voting_panel",
                ["Ctrl-X"] = "no_such_action_anywhere",
            },
        },
    },
}
"#;
        let n = Names::bundled();
        let t = parse(text.as_bytes(), true).unwrap();
        let p = plan(&t, &n).unwrap();
        let keys: HashMap<_, _> = p.keys.iter().cloned().collect();
        assert_eq!(keys["Ctrl-1"], "reforged_camera_save_1", "an alias");
        assert_eq!(keys["Alt-1"], "reforged_camera_go_1");
        assert_eq!(keys["Z"], "reforged_zoom_lock");
        assert_eq!(keys["F"], "cam_free", "the same name in both games");
        assert_eq!(keys["Ctrl-N"], "next_cam_position");
        assert_eq!(keys["W"], "reforged_hb_factory", "a hotbuild family goes to its building side");
        assert_eq!(keys["Shift-W"], "reforged_hb_factory");
        assert_eq!(keys["Q"], "reforged_hu_t1_artillery", "units-only in ours");
        assert_eq!(p.keys.len(), 8);
        assert_eq!(p.renamed.len(), 6, "{:?}", p.renamed);
        assert!(p.renamed.contains(&("SaveCameraPosition1".to_string(), "reforged_camera_save_1".to_string())));
        // the others are reported as skipped, with their key and the other client's name: no action of ours, a partial match, not ours at all
        let why = |key: &str| p.skipped.iter().find(|s| s.key == key).map(|s| (s.action.clone(), s.why));
        assert_eq!(why("Ctrl-U"), Some(("upgrade_structure".to_string(), "unknown")));
        assert_eq!(why("Ctrl-T"), Some(("t3_tank".to_string(), "unknown")), "partial matches are left out");
        assert_eq!(why("Ctrl-G"), Some(("toggle_ai_screen".to_string(), "unknown")));
        assert_eq!(why("Ctrl-V"), Some(("toggle_voting_panel".to_string(), "unknown")));
        assert_eq!(why("Ctrl-X"), Some(("no_such_action_anywhere".to_string(), "unknown")));
        assert_eq!(p.skipped.len(), 5);
        // and the same file written through apply carries the translated names, not the other client's
        let d = std::env::temp_dir().join(format!("ki-names-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let mine = d.join("Game.prefs");
        std::fs::write(&mine, ours()).unwrap();
        let r = apply(text.as_bytes(), &mine, true, false, &n, "20260101-000000").unwrap();
        assert_eq!(r["wroteKeys"], true);
        let out = std::fs::read_to_string(&mine).unwrap();
        assert!(out.contains("reforged_camera_save_1") && out.contains("reforged_hb_factory"), "{}", out);
        // (the other client's names only in the note of the keys left out: fix-hotkeys)
        let keys = out.split("UserKeyMap").nth(1).unwrap();
        assert!(!out.contains("SaveCameraPosition1") && !keys.contains("toggle_ai_screen"), "{}", out);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn the_table_covers_the_clean_room_answer() {
        // key-action-names.md: 179 same + 310 alias rows are imported, 4 partial + 57 none are not
        let n = Names::bundled();
        assert_eq!(n.aliases.len(), 310);
        for a in ["builders", "alt_builders", "lock_zoom", "RestoreCameraPosition0", "mass", "alt_mass"] {
            assert!(n.aliases.contains_key(a), "{}", a);
        }
        for a in ["cycle_templates", "t3_tank", "t3_siege_assault_bot", "t2_mobile_anti_air_cannon", "upgrade_structure", "toggle_profiler", "debug_chat_window"] {
            assert!(!n.aliases.contains_key(a) && !n.known.contains(a), "{} must stay skipped", a);
        }
    }

    #[test]
    fn the_bundled_names_are_the_games() {
        let n = Names::bundled();
        assert!(n.len() > 500, "{}", n.len());
        for a in ["attack", "stop", "reclaim", "select_all_units_of_same_type", "toggle_key_bindings", "reforged_hotbuild_extractor", "remaster_stats"] {
            assert!(n.known.contains(a), "{}", a);
        }
        for (k, t) in &n.aliases {
            assert!(n.known.contains(t), "the alias {} -> {} names no action of the game", k, t);
        }
        // every name is a plain one
        assert!(n.known.iter().all(|a| valid_action(a)));
    }

    // (fix-launcher2, a player's report: Settings > Import "Line 2766: a string has an escape this reader does not know")
    // The game reads its preferences with Lua 5.0: a backslash before any other character stands for that character, and a
    // backslash at the end of a line holds the new line. Paths and patterns a mod saved ("C:\Users\...", "%d+\.%d+") are such strings.
    #[test]
    fn strings_are_read_as_the_games_lua_reads_them() {
        let t = parse(b"a = \"C:\\Data\\Pil\\ot\\Maps\"\nb = '%d+\\.%d+\\/\\?\\_\\ '\nc = \"one\\\ntwo\"\nd = \"q\\\"\\\\\\n\\65\\0\"\n", true).unwrap();
        assert_eq!(get(&t, "a"), Some(&Val::Str("C:DataPilotMaps".into())), "\\U \\P \\o \\M are the letters");
        assert_eq!(get(&t, "b"), Some(&Val::Str("%d+.%d+/?_ ".into())));
        assert_eq!(get(&t, "c"), Some(&Val::Str("one\ntwo".into())), "a backslash and a new line is a new line");
        assert_eq!(get(&t, "d"), Some(&Val::Str("q\"\\\nA\0".into())), "the known ones are as before");
        // (a new line after the backslash still counts the line: the error after it names the right one)
        assert!(parse(b"c = \"one\\\ntwo\"\nz = os.x()\n", true).unwrap_err().starts_with("line 3:"));
        // our own file is read the same way, and written back whole (a backslash as \\)
        let t = parse(b"profile = { x = \"a\\qb\" }\n", false).unwrap();
        assert!(write(&t).contains("x = \"aqb\""));
    }

    fn with_odd_strings() -> String {
        let text = theirs()
            .replace(
                "            UserKeyMapName = \"hotbuild\",\n",
                "            UserKeyMapName = \"hotbuild\",\n            LastFolder = \"C:\\Data\\Pilot\\Documents\\My Games\",\n            Pattern = \"%d+\\.%d+\\/\\?\",\n            Broken = \"a \\999 b\",\n            Wrapped = \"one\\\ntwo\",\n            After = 1,\n",
            )
            .replace("                A = \"attack\",\n", "                A = \"attack\",\n                [\"Ctrl-B\"] = \"att\\400ack\", \n");
        text
    }

    #[test]
    fn an_unreadable_string_is_left_out_and_the_rest_is_kept() {
        let text = with_odd_strings();
        let line_of = |needle: &str| text.lines().position(|l| l.contains(needle)).unwrap() + 1;
        // refused as before where nothing steps over (our own file)
        let e = parse(text.as_bytes(), false).unwrap_err();
        assert!(e.starts_with(&format!("line {}:", line_of("Broken"))) || e.starts_with(&format!("line {}:", line_of("Ctrl-B"))), "{}", e);
        // the other client's file: the bad values are left out, their lines are said, everything else is read
        let (t, unread) = parse_read(text.as_bytes(), true).unwrap();
        // (the wrapped value holds a new line, so the lines after it are one further than a line count of the text says: the text's own count is right)
        let mut want = vec![line_of("Ctrl-B"), line_of("Broken")];
        want.sort();
        assert_eq!(unread, want, "{:?}", unread);
        let p = plan(&t, &names()).unwrap();
        assert_eq!(p.keys.len(), 7, "the same keys as the file without the odd lines: {:?}", p.keys);
        assert!(!p.keys.iter().any(|(k, _)| k == "Ctrl-B"), "the key whose action could not be read is the one left out");
        assert_eq!(p.settings.len(), 6);
        assert_eq!(p.key_map_name.as_deref(), Some("hotbuild"));
        let Some(Val::Table(profile)) = get(&t, "profile") else { panic!() };
        let Some(Val::Table(ps)) = get(profile, "profiles") else { panic!() };
        let Some(Val::Table(me)) = get_idx(ps, 2) else { panic!() };
        assert_eq!(get(me, "LastFolder"), Some(&Val::Str("C:DataPilotDocumentsMy Games".into())));
        assert_eq!(get(me, "Wrapped"), Some(&Val::Str("one\ntwo".into())));
        assert_eq!(get(me, "Broken"), None);
        assert_eq!(get(me, "After"), Some(&Val::Num(1.0)), "what follows is read");
        // the report says how many and where; the page shows it
        let d = temp("oddstrings");
        let mine = d.join("Game.prefs");
        std::fs::write(&mine, ours()).unwrap();
        let r = preview_at(Some(text.clone()), &d.join("none"), &mine, &names());
        assert_eq!(r["ok"], true, "{}", r);
        assert_eq!(r["unreadCount"], 2);
        assert_eq!(r["unread"][0], line_of("Ctrl-B") as u64);
        assert_eq!(r["keys"], 7);
        // and the import writes what was read
        let r = apply(text.as_bytes(), &mine, true, true, &names(), "20261221-120000").unwrap();
        assert_eq!(r["unreadCount"], 2);
        let now = std::fs::read_to_string(&mine).unwrap();
        assert!(now.contains("A = \"attack\"") && now.contains("keyboard_pan_speed = 120") && !now.contains("Ctrl-B"), "{}", now);
        // a string that is not closed, or code, stays a refusal, with its line
        assert_eq!(preview_at(Some("profile = { x = \"open\n}\n".into()), &d.join("none"), &mine, &names())["code"], "refused");
        let e = preview_at(Some(format!("{}\nx = os.execute('y')\n", text)), &d.join("none"), &mine, &names());
        assert_eq!(e["code"], "refused");
        let _ = std::fs::remove_dir_all(&d);
    }

    // (fix-hotkeys, TODO 58) the build keys go where the game takes them from: the layout's own ones out of the way, the layout's name kept,
    // the keys without a match noted, and nothing of the record touched by an import without build keys
    #[test]
    fn imported_build_keys_replace_the_layouts_own() {
        let n = Names::bundled();
        let theirs = "profile = { current = 1, profiles = { { Name = 'x', UserKeyMapName = 'hotbuildKeyMap.lua', UserKeyMap = { A = 'sensors', E = 'reclaim', ['3'] = 'Engies' } } } }\n";
        let mine = "profile = { current = 1, profiles = { { Name = 'me', options = { reforged_hotkeys = 'alt' }, ReforgedHotkeys = { current = 'hotbuild', presets = {\
                    alt = { build = { Q = 'reforged_hb_power' } }, hotbuild = { build = { E = 'reforged_hb_intel' }, unit = { E = 'reforged_hu_t1_scout' }, seenOrders = { 'reclaim' } } } } } } }\n";
        let p = plan(&parse(theirs.as_bytes(), true).unwrap(), &n).unwrap();
        assert_eq!(p.key_map_name.as_deref(), Some("hotbuildKeyMap.lua"));
        let out = write(&merged(&parse(mine.as_bytes(), false).unwrap(), &p, true, false).unwrap());
        assert!(out.contains("A = \"reforged_hb_intel\"") && out.contains("E = \"reclaim\""), "{}", out);
        assert!(!out.contains("E = \"reforged_hb_intel\"") && !out.contains("reforged_hu_t1_scout"), "that layout's own are out: {}", out);
        assert!(out.contains("Q = \"reforged_hb_power\"") && out.contains("seenOrders"), "the other layout's stay: {}", out);
        assert!(out.contains("ReforgedImportNote") && out.contains("\"Engies\""), "{}", out);
        // no build keys in the import: the player's own stay, and no old note is left
        let plain = "profile = { profiles = { { UserKeyMap = { E = 'reclaim' } } } }\n";
        let p = plan(&parse(plain.as_bytes(), true).unwrap(), &n).unwrap();
        let again = write(&merged(&parse(out.replace("Q = ", "R = ").as_bytes(), false).unwrap(), &p, true, false).unwrap());
        assert!(again.contains("R = \"reforged_hb_power\"") && !again.contains("ReforgedImportNote"), "{}", again);
        let p = plan(&parse(plain.as_bytes(), true).unwrap(), &n).unwrap();
        let kept = write(&merged(&parse(mine.as_bytes(), false).unwrap(), &p, true, false).unwrap());
        assert!(kept.contains("reforged_hu_t1_scout"), "{}", kept);
        // every build key of the game is known as one, and no order is
        assert!(["reforged_hotbuild_upgrade", "reforged_hau_navy", "reforged_one_wall"].iter().all(|a| n.known.contains(*a) && is_build_key(a)));
        assert!(!is_build_key("reclaim") && !is_build_key("reforged_repeat_build") && !is_build_key("reforged_cycle_templates"));
    }

    // the saved build templates: the original game's form, checked, added once to the player's own
    #[test]
    fn build_templates_come_over() {
        let n = names();
        let t = |id: &str, x: f64| format!("{{ templateData = {{ 6, 4, {{ '{}', 12, {}, 0 }}, {{ 'ueb1101', 15, 2, -0.5 }} }}, name = '<LOC ueb1101_desc>Power', icon = 'ueb1101', key = 'E' }}", id, x);
        let bad = "{ templateData = { 6, 4, { 'x y;', 12, 0, 0 } }, name = 'bad' }, { templateData = { 6, 4 } }, 7, { name = 'none' }, { templateData = { 1, 2, { 'ueb1101', 'a', 0, 0 } } }";
        let theirs = format!("profile = {{ profiles = {{ {{ build_templates = {{ {}, {}, {} }} }} }} }}\n", t("ueb1101", 0.5), bad, t("ueb2101", 1.0));
        let p = plan(&parse(theirs.as_bytes(), true).unwrap(), &n).unwrap();
        assert_eq!(p.templates.len(), 2);
        assert_eq!(p.report()["templates"], 2);
        // ours has none (the game writes false after a reset), then has them: not twice; and only with the settings ticked
        let mine = parse(b"profile = { profiles = { { Name = 'me', build_templates = false } } }\n", false).unwrap();
        assert!(!write(&merged(&mine, &p, true, false).unwrap()).contains("ueb1101"));
        let once = merged(&mine, &p, false, true).unwrap();
        let text = write(&once);
        assert_eq!(text.matches("templateData").count(), 2, "{}", text);
        assert!(text.contains("\"<LOC ueb1101_desc>Power\"") && text.contains("-0.5") && !text.contains("key ="), "{}", text);
        assert_eq!(write(&merged(&once, &p, false, true).unwrap()), text);
        let own = parse(format!("profile = {{ profiles = {{ {{ build_templates = {{ {} }} }} }} }}\n", t("uab1101", 3.0)).as_bytes(), false).unwrap();
        let both = write(&merged(&own, &p, false, true).unwrap());
        assert_eq!(both.matches("templateData").count(), 3);
        assert!(both.find("uab1101").unwrap() < both.find("ueb2101").unwrap() && both.contains("key = \"E\""), "the player's own first, as they were");
    }

    // the player's report as a file without a name in it (community/reports/2026-12-23/hotkeys-import-case.prefs): written by hand to look at
    #[test]
    #[ignore]
    fn the_reported_file() {
        let n = Names::bundled();
        let p = plan(&parse(&std::fs::read(std::env::var("HK_CASE").unwrap()).unwrap(), true).unwrap(), &n).unwrap();
        assert_eq!((p.keys.len(), p.skipped.len()), (140, 5));
        let mine = parse(&std::fs::read(std::env::var("HK_OURS").unwrap()).unwrap(), false).unwrap();
        std::fs::write(std::env::var("HK_OUT").unwrap(), write(&merged(&mine, &p, true, true).unwrap())).unwrap();
    }
}
