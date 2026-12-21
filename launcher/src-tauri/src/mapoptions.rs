// A map's own lobby options (pg-launcher, 2026-12-21, launcher 0.23.3 Phase 1 of the survival playground). A community map keeps its
// settings in <name>_options.lua beside its scenario: a Lua file that sets `options = { { default = N, label = "...", help = "...",
// key = 'opt_X', values = { { text = "...", key = 1, }, ... } }, ... }` and sometimes `presets = { default = N, sets = { { key, label,
// help, options = { opt_X = 2, ... } } } }`. The original game's lobby (and FAF's) shows each as a menu and hands the game the chosen
// value's `key` under the option's `key`; nothing of this was read by the launcher before. This file reads such a file as DATA (a small
// reader of Lua table literals: comments, strings, numbers, nested tables; no code of the map is run) and gives the part the Skirmish
// page and the playground cards need.
//
// Types are kept as the file writes them: `key = 0.1` is a number, `key = 'x'` is a string, because the map's script compares what it
// receives (`opt_defeat_conditions == 2`) and a number sent as text would not match. `default` is the POSITION of the value in the
// list (1-based), not a value; the card shows the value at that position and sends its key.

use regex::Regex;
use serde_json::{json, Map, Value};

const MAX_OPTIONS: usize = 100;
const MAX_VALUES: usize = 400;

struct P<'a> {
    b: &'a [u8],
    i: usize,
    depth: usize,
}

impl<'a> P<'a> {
    fn new(text: &'a str) -> P<'a> {
        P { b: text.as_bytes(), i: 0, depth: 0 }
    }
    fn peek(&self) -> u8 {
        self.b.get(self.i).copied().unwrap_or(0)
    }
    fn at(&self, s: &str) -> bool {
        self.b[self.i.min(self.b.len())..].starts_with(s.as_bytes())
    }
    // A long bracket "[[" or "[==[" at the cursor: its level (number of =), else None
    fn long_open(&self) -> Option<usize> {
        if self.peek() != b'[' {
            return None;
        }
        let mut j = self.i + 1;
        while self.b.get(j) == Some(&b'=') {
            j += 1;
        }
        if self.b.get(j) == Some(&b'[') {
            Some(j - self.i - 1)
        } else {
            None
        }
    }
    fn long_string(&mut self, level: usize) -> String {
        self.i += level + 2;
        let close = format!("]{}]", "=".repeat(level));
        let from = self.i;
        let rest = &self.b[from..];
        let end = rest.windows(close.len()).position(|w| w == close.as_bytes()).unwrap_or(rest.len());
        let s = String::from_utf8_lossy(&rest[..end]).into_owned();
        self.i = (from + end + close.len()).min(self.b.len());
        s.strip_prefix('\n').unwrap_or(&s).to_string()
    }
    fn skip(&mut self) {
        loop {
            while self.peek().is_ascii_whitespace() {
                self.i += 1;
            }
            if self.at("--") {
                self.i += 2;
                if let Some(l) = self.long_open() {
                    let _ = self.long_string(l);
                } else {
                    while self.i < self.b.len() && self.peek() != b'\n' {
                        self.i += 1;
                    }
                }
            } else {
                break;
            }
        }
    }
    fn quoted(&mut self) -> String {
        let q = self.peek();
        self.i += 1;
        let mut out: Vec<u8> = Vec::new();
        while self.i < self.b.len() && self.peek() != q {
            let c = self.peek();
            if c == b'\\' {
                self.i += 1;
                let e = self.peek();
                self.i += 1;
                match e {
                    b'n' => out.push(b'\n'),
                    b't' => out.push(b'\t'),
                    b'r' => out.push(b'\r'),
                    b'0'..=b'9' => {
                        let mut n = (e - b'0') as u32;
                        let mut k = 0;
                        while k < 2 && self.peek().is_ascii_digit() {
                            n = n * 10 + (self.peek() - b'0') as u32;
                            self.i += 1;
                            k += 1;
                        }
                        out.push(n.min(255) as u8);
                    }
                    b'\n' => out.push(b'\n'),
                    other => out.push(other),
                }
            } else {
                out.push(c);
                self.i += 1;
            }
        }
        self.i += 1; // (the closing quote)
        // (the maps' files are UTF-8 or latin-1: UTF-8 when it is, else the bytes as latin-1)
        match String::from_utf8(out.clone()) {
            Ok(s) => s,
            Err(_) => out.iter().map(|&b| b as char).collect(),
        }
    }
    fn ident(&mut self) -> String {
        let from = self.i;
        while self.peek().is_ascii_alphanumeric() || self.peek() == b'_' {
            self.i += 1;
        }
        String::from_utf8_lossy(&self.b[from..self.i]).into_owned()
    }
    fn number(&mut self) -> Value {
        let from = self.i;
        if self.peek() == b'-' || self.peek() == b'+' {
            self.i += 1;
        }
        if self.at("0x") || self.at("0X") {
            self.i += 2;
            let h = self.i;
            while self.peek().is_ascii_hexdigit() {
                self.i += 1;
            }
            return json!(i64::from_str_radix(std::str::from_utf8(&self.b[h..self.i]).unwrap_or("0"), 16).unwrap_or(0));
        }
        while self.peek().is_ascii_digit() || self.peek() == b'.' || self.peek() == b'e' || self.peek() == b'E'
            || ((self.peek() == b'-' || self.peek() == b'+') && matches!(self.b.get(self.i.wrapping_sub(1)), Some(b'e') | Some(b'E')))
        {
            self.i += 1;
        }
        let s = std::str::from_utf8(&self.b[from..self.i]).unwrap_or("0");
        if let Ok(n) = s.parse::<i64>() {
            return json!(n);
        }
        match s.parse::<f64>() {
            Ok(f) if f.is_finite() => json!(f),
            _ => Value::Null,
        }
    }
    // An expression this reader does not know (a call, an operator): skipped to the next `,` `;` `}` at this level; a LOC("...") call
    // gives its text without the <LOC tag>
    fn other(&mut self) -> Value {
        let start = self.i;
        let mut depth = 0i32;
        while self.i < self.b.len() {
            match self.peek() {
                b'(' | b'{' | b'[' => depth += 1,
                b')' | b']' => depth -= 1,
                b'}' => {
                    if depth == 0 {
                        break;
                    }
                    depth -= 1;
                }
                b',' | b';' if depth <= 0 => break,
                // (a statement of its own on the next line: `x = LOC("a")` newline `presets = {`: the line ends it unless it ends in an operator)
                b'\n' if depth <= 0 => {
                    let last = self.b[start..self.i].iter().rev().find(|c| !c.is_ascii_whitespace()).copied().unwrap_or(b',');
                    if !b".,+-*/=(<>~&|^%".contains(&last) {
                        break;
                    }
                }
                b'"' | b'\'' => {
                    let _ = self.quoted();
                    continue;
                }
                _ => {}
            }
            self.i += 1;
        }
        let text = String::from_utf8_lossy(&self.b[start..self.i.min(self.b.len())]).into_owned();
        if let Some(c) = Regex::new(r#"^\s*LOC\s*\(\s*(?:"((?:[^"\\]|\\.)*)"|'((?:[^'\\]|\\.)*)')"#).unwrap().captures(&text) {
            let s = c.get(1).or(c.get(2)).map(|m| m.as_str()).unwrap_or("");
            return json!(Regex::new(r"<LOC [^>]*>").unwrap().replace(s, "").to_string());
        }
        Value::Null
    }
    fn value(&mut self) -> Value {
        self.skip();
        let c = self.peek();
        if c == b'{' {
            return self.table();
        }
        if c == b'"' || c == b'\'' {
            let s = self.quoted();
            return self.after(json!(s));
        }
        if let Some(l) = self.long_open() {
            let s = self.long_string(l);
            return self.after(json!(s));
        }
        if c.is_ascii_digit() || ((c == b'-' || c == b'+' || c == b'.') && (self.b.get(self.i + 1).map_or(false, |d| d.is_ascii_digit() || *d == b'.'))) {
            let n = self.number();
            return self.after(n);
        }
        if c.is_ascii_alphabetic() || c == b'_' {
            let save = self.i;
            let id = self.ident();
            let v = match id.as_str() {
                "true" => Some(json!(true)),
                "false" => Some(json!(false)),
                "nil" => Some(Value::Null),
                _ => None,
            };
            if let Some(v) = v {
                return self.after(v);
            }
            self.i = save;
        }
        self.other()
    }
    // After a literal: an operator or a call's tail (`"a" .. b`, `2 * 3`) makes the expression one this reader does not know
    fn after(&mut self, v: Value) -> Value {
        let save = self.i;
        self.skip();
        match self.peek() {
            b',' | b';' | b'}' | 0 => {
                self.i = save;
                v
            }
            _ => {
                self.i = save;
                let o = self.other();
                if o.is_null() { v } else { o }
            }
        }
    }
    fn table(&mut self) -> Value {
        self.i += 1; // {
        self.depth += 1;
        let mut arr: Vec<Value> = Vec::new();
        let mut obj: Map<String, Value> = Map::new();
        if self.depth > 24 {
            // (a pathological file: not followed)
            self.depth -= 1;
            return Value::Null;
        }
        loop {
            self.skip();
            let c = self.peek();
            if c == 0 || c == b'}' {
                self.i += 1;
                break;
            }
            if c == b',' || c == b';' {
                self.i += 1;
                continue;
            }
            let before = self.i;
            // [expr] = value
            if c == b'[' && self.long_open().is_none() {
                self.i += 1;
                let k = self.value();
                self.skip();
                if self.peek() == b']' {
                    self.i += 1;
                }
                self.skip();
                if self.peek() == b'=' {
                    self.i += 1;
                }
                let v = self.value();
                let key = match &k {
                    Value::String(s) => s.clone(),
                    Value::Number(n) => n.to_string(),
                    _ => String::new(),
                };
                if !key.is_empty() {
                    obj.insert(key, v);
                }
            } else if c.is_ascii_alphabetic() || c == b'_' {
                let save = self.i;
                let id = self.ident();
                self.skip();
                if self.peek() == b'=' && self.b.get(self.i + 1) != Some(&b'=') {
                    self.i += 1;
                    let v = self.value();
                    obj.insert(id, v);
                } else {
                    self.i = save;
                    let v = self.value();
                    arr.push(v);
                }
            } else {
                let v = self.value();
                arr.push(v);
            }
            if self.i == before {
                self.i += 1; // (never stand still)
            }
        }
        self.depth -= 1;
        if obj.is_empty() {
            Value::Array(arr)
        } else {
            for (n, v) in arr.into_iter().enumerate() {
                obj.insert(format!("#{}", n + 1), v);
            }
            Value::Object(obj)
        }
    }
}

// The assignments at the top of the file as an object: `options = {...}` `presets = {...}` (the last of a name wins; `return {...}` is
// read as the whole file's table)
fn top(text: &str) -> Map<String, Value> {
    let mut p = P::new(text);
    let mut out = Map::new();
    let mut guard = 0;
    loop {
        p.skip();
        if p.i >= p.b.len() || guard > 4000 {
            break;
        }
        guard += 1;
        let before = p.i;
        let c = p.peek();
        if c.is_ascii_alphabetic() || c == b'_' {
            let id = p.ident();
            p.skip();
            if id == "return" {
                if let Value::Object(o) = p.value() {
                    for (k, v) in o {
                        out.insert(k, v);
                    }
                }
            } else if p.peek() == b'=' && p.b.get(p.i + 1) != Some(&b'=') {
                p.i += 1;
                let v = p.value();
                out.insert(id, v);
            }
        } else {
            p.i += 1;
        }
        if p.i == before {
            p.i += 1;
        }
    }
    out
}

fn text_of(v: Option<&Value>) -> String {
    match v {
        Some(Value::String(s)) => s.trim().to_string(),
        Some(Value::Number(n)) => n.to_string(),
        _ => String::new(),
    }
}

/// The options and presets in the text of a map's options file: `{ "options": [{ key, label, help, default, values: [{ text, help, key }] }],
/// "presets": { default, sets: [{ key, label, help, options: { name: value } }] } }` (presets only when the file has them). An option with
/// no key (or one the session writer would refuse) or no value is left out. One with a single value stays: the game's lobby hands it over too. `default` is a 1-based position, forced into the list.
pub fn parse(text: &str) -> Value {
    let t = top(text);
    let mut options: Vec<Value> = Vec::new();
    if let Some(Value::Array(list)) = t.get("options") {
        for o in list.iter().take(MAX_OPTIONS) {
            let Value::Object(o) = o else { continue };
            let key = text_of(o.get("key"));
            let Some(Value::Array(vals)) = o.get("values") else { continue };
            if key.is_empty() || !key.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
                continue; // (a key the session writer would refuse: letters, digits and underscore only)
            }
            let mut values: Vec<Value> = Vec::new();
            for v in vals.iter().take(MAX_VALUES) {
                let Value::Object(v) = v else { continue };
                let k = match v.get("key") {
                    Some(k @ Value::Number(_)) | Some(k @ Value::String(_)) | Some(k @ Value::Bool(_)) => k.clone(),
                    _ => continue,
                };
                let label = text_of(v.get("text"));
                values.push(json!({ "text": if label.is_empty() { text_of(Some(&k)) } else { label }, "help": text_of(v.get("help")), "key": k }));
            }
            if values.is_empty() {
                continue;
            }
            let def = o.get("default").and_then(Value::as_i64).filter(|d| *d >= 1 && (*d as usize) <= values.len()).unwrap_or(1);
            let label = text_of(o.get("label"));
            options.push(json!({ "key": key, "label": if label.is_empty() { key.clone() } else { label }, "help": text_of(o.get("help")), "default": def, "values": values }));
        }
    }
    let mut out = json!({ "options": options });
    if let Some(Value::Object(p)) = t.get("presets") {
        if let Some(Value::Array(sets)) = p.get("sets") {
            let mut list: Vec<Value> = Vec::new();
            for s in sets.iter().take(20) {
                let Value::Object(s) = s else { continue };
                let Some(Value::Object(vals)) = s.get("options") else { continue };
                let opts: Map<String, Value> = vals.iter().filter(|(_, v)| !v.is_null()).map(|(k, v)| (k.clone(), v.clone())).collect();
                list.push(json!({ "key": s.get("key").cloned().unwrap_or(Value::Null), "label": text_of(s.get("label")), "help": text_of(s.get("help")), "options": opts }));
            }
            if !list.is_empty() {
                out["presets"] = json!({ "default": p.get("default").cloned().unwrap_or(Value::Null), "sets": list });
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const HORDE: &str = r#"options =
{
	-- a comment
	{
		default = 1,
		label = "Survival Victory Conditions",
		help = "",
		key = 'opt_defeat_conditions',
		pref = 'opt_defeat_conditions',
		values = {
			{ text = "A single commander must survive", help = "", key = 1, },
			{ text = "All commanders must survive", help = "", key = 2, },
		},
	},
	{
		default = 3,
		label = "Health Multiplier",
		help = "Stenght of the \"enemy\" units",
		key = 'opt_HordeHealthMultiplier',
		values = {
			{ text = "10 percent", key = 0.1, },
			{ text = "30 percent", key = 0.3, },
			--[[ { text = "hidden", key = 9 }, ]]
			{ text = "50 percent", key = 0.5, },
		},
	},
	{ default = 1, label = "Broken", key = 'only_one', values = { { text = "x", key = 1 } } },
	{ default = 1, label = "Bad key", key = 'has space', values = { { text = "x", key = 1 }, { text = "y", key = 2 } } },
	{ default = 9, label = "Text keys", key = 'opt_Text', values = { { text = "No", key = 'off' }, { text = "Yes", key = 'on' } } },
}
"#;

    #[test]
    fn reads_options_as_data_with_the_files_own_types() {
        let v = parse(HORDE);
        let o = v["options"].as_array().unwrap();
        assert_eq!(o.len(), 4, "an option with a bad key is left out; one with a single value stays (the game's lobby hands it over too)");
        assert_eq!(o[0]["key"], "opt_defeat_conditions");
        assert_eq!(o[0]["default"], 1);
        assert_eq!(o[0]["values"][1]["key"], json!(2), "a number stays a number");
        assert!(o[0]["values"][1]["key"].is_i64());
        assert_eq!(o[1]["help"], "Stenght of the \"enemy\" units", "an escaped quote");
        assert_eq!(o[1]["values"].as_array().unwrap().len(), 3, "a commented value is not read");
        assert_eq!(o[1]["values"][0]["key"], json!(0.1));
        assert_eq!(o[1]["default"], 3);
        assert_eq!(o[2]["values"].as_array().unwrap().len(), 1);
        assert_eq!(o[3]["values"][0]["key"], json!("off"), "text keys stay text");
        assert_eq!(o[3]["default"], 1, "a default outside the list is the first value");
        assert!(v.get("presets").is_none());
    }

    #[test]
    fn reads_presets_and_ignores_code() {
        let t = r#"-- Made by someone
local x = LOC("<LOC abc>Hello")
presets =
{
	default = 2,
	sets = {
		{ key = 1, label = 'up to 900', help = 'For new players.', options = { RainmakersObjectives = 2, RainmakersPlatoons = 1, Gone = nil, } },
		{ key = 2, label = '900 - 1300', options = { RainmakersObjectives = 2, RainmakersPlatoons = 2 } },
	}
};
function helper(a) if a == 1 then return { 1, 2 } end end
options = { { default = 2, label = LOC("<LOC x>Shown"), key = 'RainmakersObjectives', values = { { text = "Easy", key = 1 }, { text = "Normal", key = 2 }, }, }, }
"#;
        let v = parse(t);
        assert_eq!(v["presets"]["default"], 2);
        let sets = v["presets"]["sets"].as_array().unwrap();
        assert_eq!(sets.len(), 2);
        assert_eq!(sets[0]["label"], "up to 900");
        assert_eq!(sets[0]["options"]["RainmakersPlatoons"], 1);
        assert!(sets[0]["options"].get("Gone").is_none(), "nil is no value");
        assert_eq!(v["options"][0]["label"], "Shown", "LOC(\"<LOC x>Shown\") gives its text");
    }

    #[test]
    fn a_broken_file_gives_nothing_and_does_not_hang() {
        for t in ["", "options = {", "options = { { key = 'a', values = { { key = }", "}}}}{{{{", "options = 5", "options = { [1 = }", "x = \"unterminated"] {
            let v = parse(t);
            assert!(v["options"].as_array().unwrap().is_empty(), "{:?}", t);
        }
    }

    // The real files (scratch copies of the vault's maps), when this PC has them: the counts of the design's table
    #[test]
    fn the_vault_maps_own_files_read_to_the_counted_options() {
        let root = std::path::Path::new(r"D:\sc64-build\modes1\maps");
        if !root.is_dir() {
            return;
        }
        let want = [("survival_horde_ee", 6), ("beach_survival_ee", 8), ("survival_5th_dimension_center_ee", 9), ("aeon_illuminate_survival", 8), ("genesis_of_the_order_survival", 8),
            ("supreme_tower_defence", 23), ("survival_versus", 21), ("rainmakers_survival", 9), ("pool_of_entropy", 1)];
        for (base, n) in want {
            let mut found = None;
            for d in std::fs::read_dir(root).unwrap().flatten() {
                if d.file_name().to_string_lossy().to_lowercase().starts_with(&format!("{}.v", base)) {
                    for f in walk(&d.path()) {
                        if f.to_string_lossy().to_lowercase().ends_with("_options.lua") {
                            found = Some(f);
                        }
                    }
                }
            }
            let f = found.unwrap_or_else(|| panic!("no options file for {}", base));
            let text: String = std::fs::read(&f).unwrap().iter().map(|&b| b as char).collect();
            let v = parse(&text);
            assert_eq!(v["options"].as_array().unwrap().len(), n, "{}", base);
            if base == "rainmakers_survival" {
                assert_eq!(v["presets"]["sets"].as_array().unwrap().len(), 4);
            }
        }
    }

    fn walk(p: &std::path::Path) -> Vec<std::path::PathBuf> {
        let mut out = Vec::new();
        for e in std::fs::read_dir(p).into_iter().flatten().flatten() {
            if e.path().is_dir() {
                out.extend(walk(&e.path()));
            } else {
                out.push(e.path());
            }
        }
        out
    }
}
