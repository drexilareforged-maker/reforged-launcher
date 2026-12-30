// The Map Maker (launcher 0.21.0, 2026-12-18; owner's decision of that day): a map made by the map generator (mapgen.rs),
// then adjusted by hand: the start positions moved, mass and hydrocarbon spots added or taken away, a name and a
// description given. The result is a copy in the player's own maps folder, a normal custom map: once a hand has touched
// it, it is no longer the generator's (its name does not make it again), so it is saved under a name of the player's own.
//
// What is edited is the map's own text: the markers table of <map>_save.lua (a start is the marker ARMY_n, a mass spot a
// marker of type Mass, a hydrocarbon spot one of type Hydrocarbon) and the name and description of <map>_scenario.lua.
// Every other marker, every other line and every other file of the map are kept as they are. A marker's height is the
// terrain's at its place, read from the .scmap's height field (the engine's own layout, work/r17/rel69/src/render/
// scmap.cpp: a 16-bit height for each of (width+1) x (height+1) points, times the file's height scale; between the
// points the height is bilinear, as the game's). A copy has its own folder name: the .scmap names the map's own folder
// in the texture paths it holds (/maps/<folder>/env/...), each one a zero-ended string that is rewritten to the new name.
//
// Before anything is saved it is checked (validate): every army has its one start, every spot is inside the playable
// area, no start in the water, no two spots on top of each other (a spot the player did not touch is never refused: only
// what was moved or added is checked), no more spots than a map can hold.
//
// The record of the vault's upload terms and licence choice written beside a shared map is in this file too (licence_file).
//
// Commands (the page's api.js):
//   mapmaker_open   folder      the markers of a generated map or of one of the player's own: starts, mass, hydro, the
//                               playable area, the size, the name and description
//   mapmaker_save   req         the adjusted map saved as the player's own ({ source, name, description, starts, mass,
//                               hydro, replace? }); then the map catalog made again
//   mapmaker_info               the maps folder, and the vault terms' version and the licences offered (for the share form)
use crate::online::{ok, root_of};
use crate::{make_catalog_full, player_maps, App};
use regex::Regex;
use serde_json::{json, Value};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

// --- the vault's upload terms and the licence choice (vault3, 2026-12-19; the terms: ui/legal/vault-terms-N.md) ---

/// The optional extra: others may change the map or mod and share the changes, with credit, under one of these licences
pub const EDIT_CHOICES: [(&str, &str, &str); 2] = [
    ("cc-by-sa-4.0", "CC BY-SA 4.0", "Others may change it and share the changed copies, with credit to you, under the same licence."),
    ("cc-by-nc-sa-4.0", "CC BY-NC-SA 4.0", "As CC BY-SA 4.0, and the changed copies may not be sold or used commercially."),
];

pub fn edit_choice(id: &str) -> Option<(&'static str, &'static str)> {
    EDIT_CHOICES.iter().find(|c| c.0 == id).map(|c| (c.1, c.2))
}

/// The record of what was accepted, as a text file for the map's or mod's folder: who made it, which terms, which
/// licence, when. `licence` is "" (none beyond the terms) or one of EDIT_CHOICES' ids.
pub fn licence_file(folder: &str, author: &str, permission: &str, note: &str, licence: &str, when: &str) -> String {
    let mut t = format!("Shared in the Reforged vault\r\nUpload terms accepted: version {} of the Reforged Vault Upload Terms\r\n\r\n", crate::communityvault::TERMS_VERSION);
    t.push_str("By putting this in the vault, the uploader confirmed that they made it or have the right to share it, that it holds no file of the original game,\r\n");
    t.push_str("and gave Reforged and its players the licences the terms describe (host it; download, play and share unchanged copies with credit to its author).\r\n");
    match edit_choice(licence) {
        Some((name, what)) => t.push_str(&format!("Licence chosen by the uploader: {}. {}\r\n", name, what)),
        None => t.push_str("Licence chosen by the uploader: none beyond the terms (changed copies are not allowed).\r\n"),
    }
    t.push_str(&format!("\r\nFolder: {}\r\nAuthor: {}\r\nUploaded as: {}{}\r\nAccepted: {} (UTC)\r\nCopyright notices: {}\r\n", folder, author,
                        if permission == "author" { "made by the uploader" } else { "its author allows sharing it" },
                        if note.is_empty() { String::new() } else { format!(" ({})", note) }, when, crate::communityvault::NOTICE_EMAIL));
    t
}

// --- the .scmap: the height field and the water ---

#[derive(Debug)]
pub struct Terrain {
    pub w: usize,
    pub h: usize,
    pub scale: f32,
    pub heights: Vec<u16>,
    pub water: Option<f32>,
}

impl Terrain {
    /// The height field of a .scmap (versions 53, 56 and 60, as the engine reads them); the water's height too when the
    /// file's layout is the newer one
    pub fn from_scmap(d: &[u8]) -> Result<Terrain, String> {
        let bad = |what: &str| format!("The map's .scmap can't be read ({}).", what);
        let i32_at = |p: usize| d.get(p..p + 4).map(|b| i32::from_le_bytes([b[0], b[1], b[2], b[3]]));
        let f32_at = |p: usize| d.get(p..p + 4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]));
        if d.len() < 64 || &d[0..4] != b"Map\x1a" {
            return Err(bad("not a Supreme Commander map file"));
        }
        let mut p = 4 + 26;
        let preview = i32_at(p).ok_or_else(|| bad("short file"))?;
        if preview < 0 {
            return Err(bad("preview"));
        }
        p += 4 + preview as usize;
        let version = i32_at(p).ok_or_else(|| bad("short file"))?;
        if ![53, 56, 60].contains(&version) {
            return Err(format!("The map's .scmap is version {}: the Map Maker reads 53, 56 and 60.", version));
        }
        let (w, h) = (i32_at(p + 4).ok_or_else(|| bad("short file"))?, i32_at(p + 8).ok_or_else(|| bad("short file"))?);
        let scale = f32_at(p + 12).ok_or_else(|| bad("short file"))?;
        if w <= 0 || h <= 0 || w > 8192 || h > 8192 || !scale.is_finite() {
            return Err(bad("size"));
        }
        let (w, h) = (w as usize, h as usize);
        p += 16;
        let n = (w + 1) * (h + 1);
        let raw = d.get(p..p + n * 2).ok_or_else(|| bad("the height field is cut short"))?;
        let heights: Vec<u16> = raw.chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]])).collect();
        p += n * 2;
        let mut t = Terrain { w, h, scale, heights, water: None };
        if version >= 56 {
            // (a byte, three zero-ended strings, the cubemaps: a count, then two strings each; the light: 92 bytes; the water)
            let zstr = |p: usize| d.get(p..).and_then(|r| r.iter().position(|&b| b == 0)).map(|e| p + e + 1);
            let cubes = (|| {
                let mut q = p + 1;
                for _ in 0..3 {
                    q = zstr(q)?;
                }
                let n = i32_at(q)?;
                q += 4;
                if !(0..=64).contains(&n) {
                    return None;
                }
                for _ in 0..n * 2 {
                    q = zstr(q)?;
                }
                Some(q + 92)
            })();
            if let Some(q) = cubes {
                if d.get(q) == Some(&1) {
                    t.water = f32_at(q + 1).filter(|e| e.is_finite());
                }
            }
        }
        Ok(t)
    }

    fn at(&self, x: i64, z: i64) -> f32 {
        let (x, z) = (x.clamp(0, self.w as i64) as usize, z.clamp(0, self.h as i64) as usize);
        self.heights[z * (self.w + 1) + x] as f32 * self.scale
    }

    /// The terrain's height at (x, z): bilinear between the four points around it, as the game's
    pub fn height(&self, x: f64, z: f64) -> f64 {
        let (fx, fz) = (x.floor(), z.floor());
        let (ix, iz) = (fx as i64, fz as i64);
        let (tx, tz) = ((x - fx) as f32, (z - fz) as f32);
        let a = self.at(ix, iz) + (self.at(ix, iz + 1) - self.at(ix, iz)) * tz;
        let b = self.at(ix + 1, iz) + (self.at(ix + 1, iz + 1) - self.at(ix + 1, iz)) * tz;
        (a + (b - a) * tx) as f64
    }
}

// --- the _save.lua: its markers ---

#[derive(Clone, Debug)]
pub struct Marker {
    pub name: String,
    pub kind: String,
    pub pos: Option<(f64, f64, f64)>,
    /// the entry's bytes in the text, `['Name'] = { ... },` (its comma too)
    pub span: (usize, usize),
    /// the numbers inside VECTOR3( ... ) of its position
    pub pos_span: Option<(usize, usize)>,
}

pub struct Save {
    pub markers: Vec<Marker>,
    /// the markers table's inside: from after its `{` to its `}`
    pub body: (usize, usize),
}

// (past the quoted string that starts at `i`)
fn past_string(b: &[u8], i: usize) -> usize {
    let q = b[i];
    let mut j = i + 1;
    while j < b.len() {
        match b[j] {
            b'\\' => j += 2,
            c if c == q => return j + 1,
            _ => j += 1,
        }
    }
    b.len()
}

// (the `}` that closes the `{` at `open`; strings and -- comments skipped)
fn close_of(b: &[u8], open: usize) -> Option<usize> {
    let (mut depth, mut i) = (0i32, open);
    while i < b.len() {
        match b[i] {
            b'\'' | b'"' => {
                i = past_string(b, i);
                continue;
            }
            b'-' if b.get(i + 1) == Some(&b'-') => {
                while i < b.len() && b[i] != b'\n' {
                    i += 1;
                }
                continue;
            }
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}

fn skip_ws(b: &[u8], mut i: usize) -> usize {
    while i < b.len() && (b[i].is_ascii_whitespace() || b[i] == b',') {
        i += 1;
    }
    i
}

pub fn parse_save(text: &str) -> Result<Save, String> {
    let b = text.as_bytes();
    let none = || "This map's _save.lua has no markers table the Map Maker can read.".to_string();
    let chain = text.find("_MASTERCHAIN_").ok_or_else(none)?;
    let key = chain + text[chain..].find("Markers").ok_or_else(none)?;
    let open = key + text[key..].find('{').ok_or_else(none)?;
    let close = close_of(b, open).ok_or_else(none)?;
    let kind_re = Regex::new(r#"\[['"]type['"]\]\s*=\s*STRING\(\s*['"]([^'"]*)['"]\s*\)"#).unwrap();
    let pos_re = Regex::new(r#"\[['"]position['"]\]\s*=\s*VECTOR3\(\s*([-+0-9.eE]+)\s*,\s*([-+0-9.eE]+)\s*,\s*([-+0-9.eE]+)\s*\)"#).unwrap();
    let mut markers = Vec::new();
    let mut i = skip_ws(b, open + 1);
    while i < close {
        if b[i] != b'[' {
            return Err(none());
        }
        let start = i;
        let mut j = skip_ws(b, i + 1);
        if !matches!(b.get(j), Some(b'\'') | Some(b'"')) {
            return Err(none());
        }
        let end_name = past_string(b, j);
        let name = text[j + 1..end_name - 1].to_string();
        j = end_name;
        let eq = text[j..close].find('=').ok_or_else(none)? + j;
        let brace = skip_ws(b, eq + 1);
        if b.get(brace) != Some(&b'{') {
            return Err(none());
        }
        let end = close_of(b, brace).ok_or_else(none)?;
        let inner = &text[brace..=end];
        let kind = kind_re.captures(inner).map(|c| c[1].to_string()).unwrap_or_default();
        let (pos, pos_span) = match pos_re.captures(inner) {
            Some(c) => {
                let n = |k: usize| c[k].parse::<f64>().unwrap_or(0.0);
                let g = c.get(1).unwrap().start();
                let e = c.get(3).unwrap().end();
                (Some((n(1), n(2), n(3))), Some((brace + g, brace + e)))
            }
            None => (None, None),
        };
        let mut stop = end + 1;
        if b.get(stop) == Some(&b',') {
            stop += 1;
        }
        markers.push(Marker { name, kind, pos, span: (start, stop), pos_span });
        i = skip_ws(b, stop);
    }
    Ok(Save { markers, body: (open + 1, close) })
}

fn fmt(v: f64) -> String {
    format!("{:.6}", v)
}

/// The text of a new spot's marker, as the generator writes them (`indent` before each line's start)
pub fn new_marker(indent: &str, name: &str, kind: &str, x: f64, y: f64, z: f64) -> String {
    let (size, prop, label) = if kind == "Hydrocarbon" { ("3.00", "M_Hydrocarbon_prop.bp", "Hydrocarbon") } else { ("1.000000", "M_Mass_prop.bp", "Mass") };
    let i2 = format!("{}  ", indent);
    format!(
        "{i}['{n}'] = {{\n{j}['size'] = FLOAT( {s} ),\n{j}['resource'] = BOOLEAN( true ),\n{j}['amount'] = FLOAT( 100.000000 ),\n{j}['color'] = STRING( 'ff808080' ),\n{j}['type'] = STRING( '{k}' ),\n{j}['prop'] = STRING( '/env/common/props/markers/{p}' ),\n{j}['orientation'] = VECTOR3( 0, 0, 0 ),\n{j}['position'] = VECTOR3( {x}, {y}, {z} ),\n{i}}},",
        i = indent, j = i2, n = name, s = size, k = label, p = prop, x = fmt(x), y = fmt(y), z = fmt(z)
    )
}

/// What to do to a save's markers: positions changed, markers taken away, new ones added (each: name, type, x, y, z)
#[derive(Default)]
pub struct Edits {
    pub moves: Vec<(String, f64, f64, f64)>,
    pub remove: Vec<String>,
    pub add: Vec<(String, String, f64, f64, f64)>,
}

pub fn apply_edits(text: &str, save: &Save, e: &Edits) -> String {
    let b = text.as_bytes();
    // (replacements, as (from, to, with); applied from the end so the earlier places stay where they are)
    let mut reps: Vec<(usize, usize, String)> = Vec::new();
    for (name, x, y, z) in &e.moves {
        if let Some((a, c)) = save.markers.iter().find(|m| &m.name == name).and_then(|m| m.pos_span) {
            reps.push((a, c, format!("{}, {}, {}", fmt(*x), fmt(*y), fmt(*z))));
        }
    }
    for name in &e.remove {
        if let Some(m) = save.markers.iter().find(|m| &m.name == name) {
            let (mut from, mut to) = m.span;
            while from > 0 && (b[from - 1] == b' ' || b[from - 1] == b'\t') {
                from -= 1;
            }
            while to < b.len() && (b[to] == b' ' || b[to] == b'\t') {
                to += 1;
            }
            if b.get(to) == Some(&b'\r') {
                to += 1;
            }
            if b.get(to) == Some(&b'\n') {
                to += 1;
            }
            reps.push((from, to, String::new()));
        }
    }
    reps.sort_by_key(|r| std::cmp::Reverse((r.0, r.1)));
    let mut out = text.to_string();
    for (a, c, with) in reps {
        out.replace_range(a..c, &with);
    }
    if e.add.is_empty() {
        return out;
    }
    // (the new ones at the end of the table, in the first marker's indent; the table read again after the changes above)
    let Ok(now) = parse_save(&out) else { return out };
    let indent = now.markers.first().map(|m| {
        let line = out[..m.span.0].rfind('\n').map_or(0, |i| i + 1);
        out[line..m.span.0].to_string()
    }).filter(|s| s.chars().all(|c| c == ' ' || c == '\t')).unwrap_or_else(|| "        ".into());
    let at = out[..now.body.1].trim_end().len();
    let mut s = String::new();
    if !out[..at].ends_with(',') && !out[..at].ends_with('{') {
        s.push(',');
    }
    for (name, kind, x, y, z) in &e.add {
        s.push('\n');
        s.push_str(&new_marker(&indent, name, kind, *x, *y, *z));
    }
    out.insert_str(at, &s);
    out
}

// --- the _scenario.lua: name, description, armies ---

/// A Lua string's text, its escapes undone (\n \r \t \\ \" \')
pub fn lua_unescape(s: &str) -> String {
    let mut out = String::new();
    let mut it = s.chars();
    while let Some(c) = it.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match it.next() {
            Some('n') => out.push('\n'),
            Some('r') => {}
            Some('t') => out.push('\t'),
            Some(o) => out.push(o),
            None => {}
        }
    }
    out
}

pub fn lua_escape(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => {}
            c if c.is_control() => out.push(' '),
            c => out.push(c),
        }
    }
    out
}

fn field_re(key: &str) -> Regex {
    Regex::new(&format!(r#"(?m)^(\s*){}\s*=\s*("(?:[^"\\]|\\.)*"|'(?:[^'\\]|\\.)*')\s*,"#, key)).unwrap()
}

pub fn scenario_field(text: &str, key: &str) -> Option<String> {
    field_re(key).captures(text).map(|c| lua_unescape(&c[2][1..c[2].len() - 1]))
}

/// The scenario's `key` set to `value` (its first line of that key: ScenarioInfo's own comes before any nested one)
pub fn set_scenario_field(text: &str, key: &str, value: &str) -> String {
    let line = format!("{} = \"{}\",", key, lua_escape(value));
    let re = field_re(key);
    if let Some(c) = re.captures(text) {
        let m = c.get(0).unwrap();
        let mut out = text.to_string();
        out.replace_range(m.start()..m.end(), &format!("{}{}", &c[1], line));
        return out;
    }
    match text.find("ScenarioInfo") .and_then(|i| text[i..].find('{').map(|j| i + j + 1)) {
        Some(at) => format!("{}\n  {}{}", &text[..at], line, &text[at..]),
        None => text.to_string(),
    }
}

/// The armies the scenario lists, in its order
pub fn scenario_armies(text: &str) -> Vec<String> {
    let list = Regex::new(r"armies\s*=\s*\{([^}]*)\}").unwrap();
    let name = Regex::new(r#"['"]([^'"]+)['"]"#).unwrap();
    let mut out: Vec<String> = Vec::new();
    for l in list.captures_iter(text) {
        for n in name.captures_iter(&l[1]) {
            if !out.contains(&n[1].to_string()) {
                out.push(n[1].to_string());
            }
        }
    }
    out
}

// --- the layout: what the page shows and edits ---

#[derive(Clone, Debug, PartialEq)]
pub struct Spot {
    pub id: Option<String>,
    pub x: f64,
    pub z: f64,
}

pub struct Map {
    pub dir: PathBuf,
    /// the file names' common start (the scenario file's, without _scenario.lua)
    pub base: String,
    pub scenario: PathBuf,
    pub save_path: PathBuf,
    pub scmap_path: PathBuf,
    pub scenario_text: String,
    pub save_text: String,
    pub save: Save,
    pub terrain: Terrain,
    pub armies: Vec<String>,
    pub area: (f64, f64, f64, f64),
    pub size: (usize, usize),
}

fn find_file(dir: &Path, suffix: &str, prefer: &str) -> Option<PathBuf> {
    let mut found: Vec<PathBuf> = fs::read_dir(dir).ok()?.flatten().map(|e| e.path()).filter(|p| {
        p.is_file() && p.file_name().map_or(false, |n| { let n = n.to_string_lossy().to_ascii_lowercase(); n.ends_with(suffix) && !n.starts_with("._") })
    }).collect();
    found.sort();
    found.iter().find(|p| p.file_name().map_or(false, |n| n.to_string_lossy().to_ascii_lowercase() == format!("{}{}", prefer.to_ascii_lowercase(), suffix))).cloned().or_else(|| found.first().cloned())
}

fn read_lossless(p: &Path) -> Result<String, String> {
    let bytes = fs::read(p).map_err(|e| format!("{}: {}", p.display(), e))?;
    String::from_utf8(bytes).map_err(|_| format!("{} isn't plain text the Map Maker can edit.", p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()))
}

pub fn load_map(dir: &Path) -> Result<Map, String> {
    let folder = dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let scenario = find_file(dir, "_scenario.lua", &folder).ok_or("This map has no _scenario.lua.")?;
    let sname = scenario.file_name().unwrap().to_string_lossy().into_owned();
    let base = sname[..sname.len() - "_scenario.lua".len()].to_string();
    let save_path = find_file(dir, "_save.lua", &base).ok_or("This map has no _save.lua.")?;
    let scmap_path = find_file(dir, ".scmap", &base).ok_or("This map has no .scmap file.")?;
    let scenario_text = read_lossless(&scenario)?;
    let save_text = read_lossless(&save_path)?;
    let save = parse_save(&save_text)?;
    let terrain = Terrain::from_scmap(&fs::read(&scmap_path).map_err(|e| e.to_string())?)?;
    let mut armies = scenario_armies(&scenario_text);
    let army_name = Regex::new(r"^ARMY_\d+$").unwrap();
    if armies.is_empty() {
        armies = save.markers.iter().filter(|m| army_name.is_match(&m.name)).map(|m| m.name.clone()).collect();
    }
    let size = (terrain.w, terrain.h);
    let rect = Regex::new(r"RECTANGLE\(\s*([-0-9.]+)\s*,\s*([-0-9.]+)\s*,\s*([-0-9.]+)\s*,\s*([-0-9.]+)\s*\)").unwrap();
    let mut area = (0.0, 0.0, size.0 as f64, size.1 as f64);
    if let Some(a) = save_text.find("AREA_1").and_then(|i| rect.captures(&save_text[i..])) {
        let n = |k: usize| a[k].parse::<f64>().unwrap_or(0.0);
        let r = (n(1).min(n(3)), n(2).min(n(4)), n(1).max(n(3)), n(2).max(n(4)));
        if r.2 > r.0 && r.3 > r.1 {
            area = r;
        }
    }
    Ok(Map { dir: dir.to_path_buf(), base, scenario, save_path, scmap_path, scenario_text, save_text, save, terrain, armies, area, size })
}

fn spot_json(m: &Marker) -> Value {
    let (x, y, z) = m.pos.unwrap_or((0.0, 0.0, 0.0));
    json!({ "id": m.name, "x": x, "y": y, "z": z })
}

impl Map {
    pub fn starts(&self) -> Vec<&Marker> {
        self.armies.iter().filter_map(|a| self.save.markers.iter().find(|m| &m.name == a && m.pos.is_some())).collect()
    }
    pub fn spots(&self, kind: &str) -> Vec<&Marker> {
        self.save.markers.iter().filter(|m| m.kind == kind && m.pos.is_some()).collect()
    }
    pub fn to_json(&self) -> Value {
        let starts: Vec<Value> = self.starts().into_iter().map(spot_json).collect();
        json!({
            "base": self.base,
            "name": scenario_field(&self.scenario_text, "name").unwrap_or_default(),
            "description": scenario_field(&self.scenario_text, "description").unwrap_or_default(),
            "size": [self.size.0, self.size.1],
            "area": [self.area.0, self.area.1, self.area.2, self.area.3],
            "water": self.terrain.water,
            "armies": self.armies,
            "starts": starts,
            "mass": self.spots("Mass").into_iter().map(spot_json).collect::<Vec<_>>(),
            "hydro": self.spots("Hydrocarbon").into_iter().map(spot_json).collect::<Vec<_>>(),
            "limits": { "mass": MAX_MASS, "hydro": MAX_HYDRO },
        })
    }
}

// --- the checks ---

pub const MAX_MASS: usize = 256;
pub const MAX_HYDRO: usize = 64;
const MIN_START_START: f64 = 16.0;
const MIN_MASS_MASS: f64 = 2.0;
const MIN_MASS_HYDRO: f64 = 4.0;
const MIN_HYDRO_HYDRO: f64 = 6.0;
const MIN_START_MASS: f64 = 3.0;
const MIN_START_HYDRO: f64 = 5.0;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    Start,
    Mass,
    Hydro,
}

fn need(a: Kind, b: Kind) -> f64 {
    use Kind::*;
    match (a, b) {
        (Start, Start) => MIN_START_START,
        (Mass, Mass) => MIN_MASS_MASS,
        (Hydro, Hydro) => MIN_HYDRO_HYDRO,
        (Start, Mass) | (Mass, Start) => MIN_START_MASS,
        (Start, Hydro) | (Hydro, Start) => MIN_START_HYDRO,
        _ => MIN_MASS_HYDRO,
    }
}

/// A spot snapped to the middle of its square, as the generator places them
pub fn snap(v: f64) -> f64 {
    v.floor() + 0.5
}

/// What a save of this layout would do, or why not: errors stop it; warnings are said and don't. Returns the edits too.
pub struct Plan {
    pub edits: Edits,
    pub warnings: Vec<String>,
}

pub fn plan(map: &Map, starts: &[Spot], mass: &[Spot], hydro: &[Spot]) -> Result<Plan, Vec<String>> {
    let mut errors: Vec<String> = Vec::new();
    let mut warnings: Vec<String> = Vec::new();
    let mut edits = Edits::default();
    let (x0, z0, x1, z1) = map.area;
    let t = &map.terrain;
    // every spot as (kind, label, x, z, changed)
    let mut all: Vec<(Kind, String, f64, f64, bool)> = Vec::new();
    // armies: each with its one start
    let mut seen: HashSet<&str> = HashSet::new();
    for s in starts {
        let id = s.id.as_deref().unwrap_or("");
        if !map.armies.iter().any(|a| a == id) {
            errors.push(format!("{} isn't one of this map's armies.", if id.is_empty() { "A start" } else { id }));
            continue;
        }
        if !seen.insert(id) {
            errors.push(format!("{} has two starts.", id));
        }
    }
    for a in &map.armies {
        if !seen.contains(a.as_str()) {
            errors.push(format!("{} has no start.", a));
        }
    }
    if mass.len() > MAX_MASS {
        errors.push(format!("A map holds {} mass spots at most; this has {}.", MAX_MASS, mass.len()));
    }
    if hydro.len() > MAX_HYDRO {
        errors.push(format!("A map holds {} hydrocarbon spots at most; this has {}.", MAX_HYDRO, hydro.len()));
    }
    if !errors.is_empty() {
        return Err(errors);
    }
    let old_mass: Vec<&Marker> = map.spots("Mass");
    let old_hydro: Vec<&Marker> = map.spots("Hydrocarbon");
    let moved = |old: Option<(f64, f64, f64)>, x: f64, z: f64| old.map_or(true, |o| (o.0 - x).abs() > 0.01 || (o.2 - z).abs() > 0.01);
    for (list, kind, olds) in [(starts, Kind::Start, map.starts()), (mass, Kind::Mass, old_mass.clone()), (hydro, Kind::Hydro, old_hydro.clone())] {
        let label = match kind { Kind::Start => "A start", Kind::Mass => "A mass spot", Kind::Hydro => "A hydrocarbon spot" };
        for s in list {
            if !s.x.is_finite() || !s.z.is_finite() {
                errors.push(format!("{} has no place.", label));
                continue;
            }
            let old = s.id.as_deref().and_then(|id| olds.iter().find(|m| m.name == id)).and_then(|m| m.pos);
            if kind == Kind::Start && old.is_none() {
                errors.push(format!("{} has no start marker in this map's _save.lua.", s.id.as_deref().unwrap_or("A start")));
                continue;
            }
            if s.id.is_some() && old.is_none() && kind != Kind::Start {
                errors.push(format!("{} named {} isn't on the map.", label, s.id.as_deref().unwrap_or("")));
                continue;
            }
            let changed = moved(old, s.x, s.z);
            let (x, z) = if changed { (snap(s.x), snap(s.z)) } else { (old.map_or(s.x, |o| o.0), old.map_or(s.z, |o| o.2)) };
            let m = if kind == Kind::Start { 3.0 } else { 1.0 };
            if changed && (x < x0 + m || x > x1 - m || z < z0 + m || z > z1 - m) {
                errors.push(format!("{} at {}, {} is outside the playable area.", label, x, z));
            }
            let y = t.height(x, z);
            if changed {
                if let Some(w) = t.water {
                    if kind == Kind::Start && y <= w as f64 {
                        errors.push(format!("A start at {}, {} is under water.", x, z));
                    } else if y < w as f64 - 1.0 {
                        warnings.push(format!("{} at {}, {} is deep under water.", label, x, z));
                    }
                }
            }
            let name = s.id.clone().unwrap_or_default();
            all.push((kind, if name.is_empty() { format!("{} at {}, {}", label, x, z) } else { format!("{} {}", label, name) }, x, z, changed));
            if changed && !name.is_empty() {
                edits.moves.push((name, x, y, z));
            } else if name.is_empty() {
                // (a new one: named below)
            }
        }
    }
    // (spots too close: only pairs where one was moved or added)
    for i in 0..all.len() {
        for j in i + 1..all.len() {
            let (a, b) = (&all[i], &all[j]);
            if !(a.4 || b.4) {
                continue;
            }
            let d = ((a.2 - b.2).powi(2) + (a.3 - b.3).powi(2)).sqrt();
            if d < need(a.0, b.0) {
                errors.push(format!("Too close together ({:.1} apart, at least {} needed): {} and {}.", d, need(a.0, b.0), a.1, b.1));
            }
        }
    }
    if !errors.is_empty() {
        errors.truncate(8);
        return Err(errors);
    }
    // (the ones taken away, the ones added with names no marker has)
    let mut taken: HashSet<String> = map.save.markers.iter().map(|m| m.name.clone()).collect();
    for (kind, olds, list, prefix) in [("Mass", &old_mass, mass, "Mex"), ("Hydrocarbon", &old_hydro, hydro, "Hydro")] {
        for o in olds {
            if !list.iter().any(|s| s.id.as_deref() == Some(o.name.as_str())) {
                edits.remove.push(o.name.clone());
                taken.remove(&o.name);
            }
        }
        let mut n = olds.len();
        for s in list.iter().filter(|s| s.id.is_none()) {
            let name = loop {
                let c = format!("{} {}", prefix, n);
                n += 1;
                if !taken.contains(&c) {
                    break c;
                }
            };
            taken.insert(name.clone());
            let (x, z) = (snap(s.x), snap(s.z));
            edits.add.push((name, kind.to_string(), x, t.height(x, z), z));
        }
    }
    Ok(Plan { edits, warnings })
}

// --- naming and copying ---

/// A folder name from the name the player gave: letters, digits, spaces, _ - and . (what the vault takes), spaces made
/// underscores; never the generator's own prefix
pub fn folder_name(name: &str) -> String {
    let mut s: String = name.chars().filter(|c| c.is_ascii_alphanumeric() || *c == ' ' || *c == '_' || *c == '-' || *c == '.').collect();
    s = s.trim().replace(' ', "_");
    while s.contains("__") {
        s = s.replace("__", "_");
    }
    let s = s.trim_matches(|c| c == '.' || c == '_' || c == '-').to_string();
    let s: String = s.chars().take(40).collect();
    if s.is_empty() {
        return "My_map".into();
    }
    if s.to_ascii_lowercase().starts_with("neroxis") {
        return format!("My_{}", s);
    }
    s
}

fn rewrite_names(text: &str, old_folder: &str, new_folder: &str, old_base: &str, new_base: &str) -> String {
    let mut t = replace_ci(text, &format!("/maps/{}/", old_folder), &format!("/maps/{}/", new_folder));
    if old_base != new_base {
        for suffix in [".scmap", "_save.lua", "_script.lua", "_scenario.lua", "_preview.png"] {
            t = replace_ci(&t, &format!("{}{}", old_base, suffix), &format!("{}{}", new_base, suffix));
        }
    }
    t
}

fn replace_ci(text: &str, from: &str, to: &str) -> String {
    if from.is_empty() {
        return text.to_string();
    }
    let (lt, lf) = (text.to_ascii_lowercase(), from.to_ascii_lowercase());
    let mut out = String::new();
    let mut i = 0;
    while let Some(p) = lt[i..].find(&lf) {
        out.push_str(&text[i..i + p]);
        out.push_str(to);
        i += p + from.len();
    }
    out.push_str(&text[i..]);
    out
}

/// The .scmap with its own folder's name changed in the texture paths it holds. The engine reads two kinds (scmap.cpp):
/// the layer textures and props are zero-ended strings; a decal's textures are a length (4 bytes) then the text, the length
/// being the one in front of the path. Both are rewritten, the length too. Err when a path with the old folder is neither
/// (not seen in any map made so far): the map isn't copied then.
pub fn rename_in_scmap(d: &[u8], old_folder: &str, new_folder: &str) -> Result<Vec<u8>, String> {
    let from = format!("/maps/{}/", old_folder).to_ascii_lowercase().into_bytes();
    let to = format!("/maps/{}/", new_folder).into_bytes();
    let delta = to.len() as i64 - from.len() as i64;
    let lower: Vec<u8> = d.iter().map(|b| b.to_ascii_lowercase()).collect();
    let mut out = Vec::with_capacity(d.len() + 256);
    let mut i = 0;
    while let Some(p) = lower[i..].windows(from.len()).position(|w| w == from.as_slice()) {
        let at = i + p;
        // (a path: printable characters up to a zero byte)
        let end = d[at..].iter().position(|&b| b == 0).filter(|e| *e < 260 && d[at..at + e].iter().all(|b| (0x20..0x7f).contains(b)));
        let Some(e) = end else { return Err("The map's .scmap names its folder in a way the Map Maker can't rewrite.".into()) };
        out.extend_from_slice(&d[i..at]);
        // (a length in front that is the path's own: a decal's texture)
        if at >= i + 4 && i32::from_le_bytes([d[at - 4], d[at - 3], d[at - 2], d[at - 1]]) == e as i32 {
            let n = out.len();
            out[n - 4..].copy_from_slice(&((e as i64 + delta) as i32).to_le_bytes());
        }
        out.extend_from_slice(&to);
        i = at + from.len();
    }
    out.extend_from_slice(&d[i..]);
    Ok(out)
}

/// The map's files written under a new folder and file base: `staging` is empty and new. Returns the new base.
pub fn write_copy(map: &Map, old_folder: &str, new_folder: &str, staging: &Path, edits: &Edits, name: &str, description: &str) -> Result<(), String> {
    crate::extras::copy_dir(&map.dir, staging)?;
    let new_base = new_folder.to_string();
    // (the files named for the old base, named for the new)
    if map.base != new_base {
        for e in fs::read_dir(staging).map_err(|e| e.to_string())?.flatten() {
            let n = e.file_name().to_string_lossy().into_owned();
            if e.path().is_file() && n.to_ascii_lowercase().starts_with(&map.base.to_ascii_lowercase()) {
                let rest = &n[map.base.len()..];
                fs::rename(e.path(), staging.join(format!("{}{}", new_base, rest))).map_err(|e| e.to_string())?;
            }
        }
    }
    let rewrite = |p: &Path, f: &dyn Fn(String) -> String| -> Result<(), String> {
        let t = read_lossless(p)?;
        fs::write(p, f(t)).map_err(|e| format!("{}: {}", p.display(), e))
    };
    let in_new = |suffix: &str| staging.join(format!("{}{}", new_base, suffix));
    let rename = |t: String| rewrite_names(&t, old_folder, new_folder, &map.base, &new_base);
    rewrite(&in_new("_scenario.lua"), &|t| {
        let t = rename(t);
        let t = set_scenario_field(&t, "name", name);
        set_scenario_field(&t, "description", description)
    })?;
    rewrite(&in_new("_save.lua"), &|t| {
        let save = parse_save(&t).expect("parsed once");
        apply_edits(&t, &save, edits)
    })?;
    let script = in_new("_script.lua");
    if script.is_file() {
        let _ = rewrite(&script, &|t| rename(t));
    }
    let scmap = in_new(".scmap");
    let bytes = fs::read(&scmap).map_err(|e| e.to_string())?;
    fs::write(&scmap, rename_in_scmap(&bytes, old_folder, new_folder)?).map_err(|e| e.to_string())?;
    Ok(())
}

// --- where maps are ---

fn safe_folder(f: &str) -> bool {
    !f.is_empty() && !f.contains(['/', '\\', ':']) && !f.contains("..") && f.len() <= 120
}

/// The folders a save works between (the tests give their own): the generator's, the player's maps folder, the
/// original game's maps (read for names only) and the launcher's cache; `ours`: the maps read from our own folder (TODO 253: all
/// that are only there, and those that are in both where the starts use ours); `maps`: ours, where a save goes (TODO 268; before, the
/// shared one); `shared`: the shared folder while it is used
pub struct Dirs {
    pub generated: PathBuf,
    pub ours: Vec<PathBuf>,
    pub maps: PathBuf,
    pub shared: Option<PathBuf>,
    pub game_maps: Option<PathBuf>,
    pub cache: PathBuf,
}

impl Dirs {
    pub fn of(root: &Path) -> Result<Dirs, String> {
        let maps = player_maps().ok_or("Your Documents folder wasn't found.")?;
        Ok(Dirs {
            generated: crate::mapgen::generated_dir(root),
            ours: crate::mapcopies::in_use(root, &maps),
            shared: crate::folders::shared_on(root, "maps").then(|| maps.clone()),
            maps: crate::mapcopies::own_dir(&maps),
            game_maps: crate::find_game(Some(root)).map(|(g, _)| g.join("maps")),
            cache: root.join("launcher").join("cache"),
        })
    }

    /// A generated map's folder or one of the player's own: (its path, "generated" | "yours"). Never the game's own.
    pub fn locate(&self, folder: &str) -> Result<(PathBuf, &'static str), String> {
        if !safe_folder(folder) {
            return Err("That isn't a map folder's name.".into());
        }
        let gen = self.generated.join(folder);
        if gen.is_dir() && crate::mapgen::is_generated(folder) {
            return Ok((gen, "generated"));
        }
        let ours = self.ours.iter().find(|p| p.file_name().map_or(false, |n| n.to_string_lossy().eq_ignore_ascii_case(folder)));
        let own = ours.cloned().or_else(|| self.shared.as_ref().map(|s| s.join(folder)).filter(|p| p.is_dir())).unwrap_or_else(|| self.maps.join(folder));
        if own.is_dir() {
            return Ok((own, if crate::mapgen::is_generated(folder) { "generated" } else { "yours" }));
        }
        Err("That map isn't in your maps folder, nor one the map generator made.".into())
    }
}

const MARK: &str = "reforged-map.json";

pub(crate) fn now_text() -> String {
    let s = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let (days, rem) = (s / 86_400, s % 86_400);
    // (civil date from the day count, Howard Hinnant's algorithm)
    let z = days as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    format!("{:04}-{:02}-{:02} {:02}:{:02}", if m <= 2 { y + 1 } else { y }, m, d, rem / 3600, rem % 3600 / 60)
}

// (the spots the page sends: { id?, x, z })
fn spots_of(v: &Value) -> Vec<Spot> {
    v.as_array().map(|a| a.iter().map(|s| Spot { id: s["id"].as_str().filter(|i| !i.is_empty()).map(str::to_string), x: s["x"].as_f64().unwrap_or(f64::NAN), z: s["z"].as_f64().unwrap_or(f64::NAN) }).collect()).unwrap_or_default()
}

/// The adjusted map saved as the player's own: { folder, name, warnings, said }. `replace` (a folder this tool made
/// before) is written over instead of a new folder.
pub fn save(d: &Dirs, req: &Value) -> Result<Value, String> {
    let source = req["source"].as_str().unwrap_or("");
    let (dir, _) = d.locate(source)?;
    let map = load_map(&dir)?;
    let name = req["name"].as_str().unwrap_or("").trim().to_string();
    if name.is_empty() || name.chars().count() > 80 || name.chars().any(|c| c.is_control()) {
        return Err("Give the map a name (up to 80 letters).".into());
    }
    let description = req["description"].as_str().unwrap_or("").trim().to_string();
    let description = if description.is_empty() { "Made with the Reforged Map Maker.".to_string() } else { description };
    if description.chars().count() > 1500 {
        return Err("The description is too long (1500 letters at most).".into());
    }
    let plan = plan(&map, &spots_of(&req["starts"]), &spots_of(&req["mass"]), &spots_of(&req["hydro"])).map_err(|e| e.join(" "))?;
    let maps = d.maps.clone();
    fs::create_dir_all(&maps).map_err(|e| format!("{}: {}", maps.display(), e))?;
    // (a folder of this tool's own is written over; else a new, unused name)
    let replace = req["replace"].as_str().filter(|r| !r.is_empty());
    let new_folder = match replace {
        Some(r) => {
            // (TODO 268: one saved in the shared folder by an earlier launcher stays there: its new state goes in ours, and is used from now on)
            let made = |d: &Path| d.join(r).join(MARK).is_file();
            if !safe_folder(r) || !(made(&maps) || (!maps.join(r).exists() && d.shared.as_deref().map_or(false, made))) {
                return Err("That map wasn't saved by the Map Maker, so it isn't written over.".into());
            }
            r.to_string()
        }
        None => {
            let want = folder_name(&name);
            let game_has = |f: &str| d.game_maps.as_ref().map_or(false, |g| fs::read_dir(g).into_iter().flatten().flatten().any(|e| e.file_name().to_string_lossy().eq_ignore_ascii_case(f)));
            let used = |f: &str| maps.join(f).exists() || d.shared.as_ref().map_or(false, |s| s.join(f).exists()) || game_has(f) || fs::read_dir(&maps).into_iter().flatten().flatten().any(|e| e.file_name().to_string_lossy().eq_ignore_ascii_case(f));
            let mut f = want.clone();
            let mut n = 1;
            while used(&f) {
                n += 1;
                if n > 99 {
                    return Err("There are too many maps of that name.".into());
                }
                f = format!("{}_{}", want, n);
            }
            f
        }
    };
    let old_folder = dir.file_name().unwrap().to_string_lossy().into_owned();
    let staging = d.cache.join("mapmaker").join(format!("{}-{}", new_folder, std::process::id()));
    let _ = fs::remove_dir_all(&staging);
    fs::create_dir_all(staging.parent().unwrap()).map_err(|e| e.to_string())?;
    let made = write_copy(&map, &old_folder, &new_folder, &staging, &plan.edits, &name, &description).and_then(|_| {
        let from = json!({ "made_with": "Reforged Map Maker", "from": old_folder, "saved": now_text(), "file_base": new_folder });
        fs::write(staging.join(MARK), serde_json::to_string_pretty(&from).unwrap_or_default()).map_err(|e| e.to_string())
    });
    if let Err(e) = made {
        let _ = fs::remove_dir_all(&staging);
        return Err(e);
    }
    let dest = maps.join(&new_folder);
    if replace.is_some() {
        let _ = fs::remove_dir_all(&dest);
    }
    let put = sc64_online::place::rename(&staging, &dest).or_else(|_| crate::extras::copy_dir(&staging, &dest).map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e)).map(|_| { let _ = fs::remove_dir_all(&staging); }));
    if let Err(e) = put {
        let _ = fs::remove_dir_all(&staging);
        return Err(format!("The map couldn't be put in {}: {}", dest.display(), e));
    }
    Ok(json!({ "folder": new_folder, "name": name, "warnings": plan.warnings,
               "moved": plan.edits.moves.len(), "added": plan.edits.add.len(), "removed": plan.edits.remove.len(), "path": dest.display().to_string() }))
}

// --- the page's commands ---

#[tauri::command]
pub async fn mapmaker_open(app: tauri::State<'_, App>, folder: String) -> Result<Value, String> {
    let root = root_of(&app)?;
    Ok(ok(Dirs::of(&root).and_then(|d| open(&d, &folder))))
}

/// A map's markers for the page: { folder, source, saved_by_maker, name, description, size, area, water, armies, starts, mass, hydro }
pub fn open(d: &Dirs, folder: &str) -> Result<Value, String> {
    let (dir, source) = d.locate(folder)?;
    let map = load_map(&dir)?;
    let mut v = map.to_json();
    v["folder"] = json!(folder);
    v["source"] = json!(source);
    v["saved_by_maker"] = json!(dir.join(MARK).is_file());
    Ok(v)
}

#[tauri::command]
pub async fn mapmaker_save(app: tauri::State<'_, App>, req: Value) -> Result<Value, String> {
    let root = root_of(&app)?;
    // (saved, then the map catalog made again, so the new map is on the list at once)
    let r = Dirs::of(&root).and_then(|d| save(&d, &req).map(|v| (d, v))).map(|(d, mut v)| {
        // (TODO 268: one of the same name in the shared folder would be used instead)
        if let Some(f) = v["folder"].as_str().filter(|f| d.shared.as_ref().is_some_and(|s| s.join(f).is_dir())) {
            let _ = crate::mapcopies::choose(&root, f, true);
        }
        v["catalog"] = json!(make_catalog_full(&root).map(|c| c["said"].as_str().unwrap_or("").to_string()).unwrap_or_else(|e| e));
        v
    });
    if let Err(e) = &r {
        crate::diag::log(&root, &format!("map maker: {}", e));
    }
    Ok(ok(r))
}

/// The player's maps folder, the vault terms' version and the licences offered
#[tauri::command]
pub fn mapmaker_info() -> Value {
    json!({ "ok": true, "maps_folder": player_maps().map(|p| crate::mapcopies::own_dir(&p).display().to_string()),
            "licence": { "version": crate::communityvault::TERMS_VERSION, "email": crate::communityvault::NOTICE_EMAIL,
                         "edits": EDIT_CHOICES.iter().map(|c| json!({ "id": c.0, "name": c.1, "what": c.2 })).collect::<Vec<_>>() } })
}

#[cfg(test)]
mod tests {
    use super::*;

    // A small .scmap of the engine's layout (version 56): a preview of 3 bytes, a 16 x 16 height field that is a slope
    // (a height of x * 64 steps, scale 1/128: half a unit of height per unit of x), the water at 4.0 and three
    // texture paths naming the map's folder
    fn scmap(folder: &str) -> Vec<u8> {
        let mut d = b"Map\x1a".to_vec();
        d.extend_from_slice(&[0u8; 26]);
        d.extend_from_slice(&3i32.to_le_bytes());
        d.extend_from_slice(b"abc");
        d.extend_from_slice(&56i32.to_le_bytes());
        d.extend_from_slice(&16i32.to_le_bytes());
        d.extend_from_slice(&16i32.to_le_bytes());
        d.extend_from_slice(&(1.0f32 / 128.0).to_le_bytes());
        for _z in 0..=16 {
            for x in 0..=16u16 {
                d.extend_from_slice(&(x * 64).to_le_bytes());
            }
        }
        d.push(0);
        for s in ["TTerrainXP", "/textures/environment/defaultbackground.dds", "/textures/environment/defaultskycube.dds"] {
            d.extend_from_slice(s.as_bytes());
            d.push(0);
        }
        d.extend_from_slice(&1i32.to_le_bytes());
        for s in ["<default>", "/textures/environment/SkyCube.dds"] {
            d.extend_from_slice(s.as_bytes());
            d.push(0);
        }
        d.extend_from_slice(&[0u8; 92]);
        d.push(1);
        d.extend_from_slice(&4.0f32.to_le_bytes());
        d.extend_from_slice(&[0u8; 40]);
        for t in ["mapInfo", "mapNormal"] {
            d.extend_from_slice(format!("/maps/{}/env/layers/{}.dds", folder, t).as_bytes());
            d.push(0);
            d.extend_from_slice(&[0u8, 0, 0x40, 0]);
        }
        d
    }

    fn save_text() -> String {
        let spot = |name: &str, kind: &str, x: f64, z: f64| {
            let mut t = new_marker("        ", name, kind, x, 7.0, z);
            if kind == "Blank Marker" {
                t = format!("        ['{}'] = {{\n          ['type'] = STRING( 'Blank Marker' ),\n          ['position'] = VECTOR3( {:.6}, 7.000000, {:.6} ),\n        }},", name, x, z);
            }
            t
        };
        format!(
            "Scenario = {{\n  next_area_id = '0',\n  Props = {{}},\n  Areas = {{\n    ['AREA_1'] = {{\n       ['rectangle'] = RECTANGLE( 0, 0, 512, 512 ),\n    }},\n  }},\n  MasterChain = {{\n    ['_MASTERCHAIN_'] = {{\n      Markers = {{\n{}\n{}\n{}\n{}\n{}\n      }},\n    }},\n  }},\n  Chains = {{}},\n}}\n",
            spot("ARMY_1", "Blank Marker", 100.5, 100.5), spot("ARMY_2", "Blank Marker", 400.5, 400.5), spot("Mex 0", "Mass", 120.5, 100.5),
            spot("Mex 1", "Mass", 380.5, 400.5), spot("Hydro 0", "Hydrocarbon", 250.5, 250.5))
    }

    fn scenario_text(folder: &str) -> String {
        format!("version = 3\nScenarioInfo = {{\n  name = \"{f}\",\n  description = \"Seed: 1\\r\\nSpawns: 2\\r\\n\",\n  type = 'skirmish',\n  size = {{512, 512}},\n  map = '/maps/{f}/{f}.scmap',\n  save = '/maps/{f}/{f}_save.lua',\n  script = '/maps/{f}/{f}_script.lua',\n  Configurations = {{\n    ['standard'] = {{\n      teams = {{\n        {{\n          name = 'FFA',\n          armies = {{'ARMY_1','ARMY_2',}},\n        }},\n      }},\n    }},\n  }},\n}}\n", f = folder)
    }

    // A map folder of the layout above, a 512 x 512 map on a 16 x 16 height field (so heights are read at small x only,
    // the rest clamps)
    fn make_map(parent: &Path, folder: &str) -> PathBuf {
        let d = parent.join(folder);
        fs::create_dir_all(d.join("env").join("layers")).unwrap();
        fs::write(d.join(format!("{}_scenario.lua", folder)), scenario_text(folder)).unwrap();
        fs::write(d.join(format!("{}_save.lua", folder)), save_text()).unwrap();
        fs::write(d.join(format!("{}_script.lua", folder)), "function OnPopulate()\nend\n").unwrap();
        fs::write(d.join(format!("{}.scmap", folder)), scmap(folder)).unwrap();
        fs::write(d.join("env").join("layers").join("mapInfo.dds"), b"dds").unwrap();
        d
    }

    fn scratch(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("sc64-mapmaker-{}-{}", name, std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn dirs(root: &Path) -> Dirs {
        Dirs { generated: root.join("gen"), ours: Vec::new(), maps: root.join("docs-maps"), shared: None, game_maps: Some(root.join("game-maps")), cache: root.join("cache") }
    }

    fn sp(id: &str, x: f64, z: f64) -> Value {
        json!({ "id": id, "x": x, "z": z })
    }
    fn new_sp(x: f64, z: f64) -> Value {
        json!({ "x": x, "z": z })
    }

    #[test]
    fn terrain_is_read() {
        let t = Terrain::from_scmap(&scmap("m")).unwrap();
        assert_eq!((t.w, t.h, t.water), (16, 16, Some(4.0)));
        // (a height of 64 steps of 1/128 = half a unit per unit of x; between the points, bilinear)
        assert!((t.height(2.0, 3.0) - 1.0).abs() < 1e-6);
        assert!((t.height(2.5, 3.5) - 1.25).abs() < 1e-6);
        assert!((t.height(300.0, 3.0) - 8.0).abs() < 1e-6, "beyond the field: the edge's");
        assert!(Terrain::from_scmap(b"not a map").is_err());
        let mut v = scmap("m");
        v[4 + 26 + 4 + 3..][..4].copy_from_slice(&99i32.to_le_bytes());
        assert!(Terrain::from_scmap(&v).unwrap_err().contains("version 99"));
    }

    #[test]
    fn markers_are_read_and_edited() {
        let text = save_text();
        let s = parse_save(&text).unwrap();
        let names: Vec<(&str, &str)> = s.markers.iter().map(|m| (m.name.as_str(), m.kind.as_str())).collect();
        assert_eq!(names, vec![("ARMY_1", "Blank Marker"), ("ARMY_2", "Blank Marker"), ("Mex 0", "Mass"), ("Mex 1", "Mass"), ("Hydro 0", "Hydrocarbon")]);
        assert_eq!(s.markers[2].pos, Some((120.5, 7.0, 100.5)));
        let e = Edits {
            moves: vec![("ARMY_1".into(), 90.5, 9.0, 80.5)],
            remove: vec!["Mex 0".into(), "Hydro 0".into()],
            add: vec![("Mex 2".into(), "Mass".into(), 10.5, 3.0, 20.5), ("Hydro 1".into(), "Hydrocarbon".into(), 30.5, 3.0, 40.5)],
        };
        let out = apply_edits(&text, &s, &e);
        let t = parse_save(&out).expect("still a table");
        let got: Vec<(&str, &str, Option<(f64, f64, f64)>)> = t.markers.iter().map(|m| (m.name.as_str(), m.kind.as_str(), m.pos)).collect();
        assert_eq!(got, vec![("ARMY_1", "Blank Marker", Some((90.5, 9.0, 80.5))), ("ARMY_2", "Blank Marker", Some((400.5, 7.0, 400.5))), ("Mex 1", "Mass", Some((380.5, 7.0, 400.5))),
                             ("Mex 2", "Mass", Some((10.5, 3.0, 20.5))), ("Hydro 1", "Hydrocarbon", Some((30.5, 3.0, 40.5)))]);
        // (nothing else of the file changed: what is outside the table is byte for byte)
        assert_eq!(&out[..s.body.0], &text[..s.body.0]);
        assert!(out.ends_with("      },\n    },\n  },\n  Chains = {},\n}\n"));
        // (a new hydrocarbon spot is written as the generator writes it)
        assert!(out.contains("['size'] = FLOAT( 3.00 )") && out.contains("M_Hydrocarbon_prop.bp") && out.contains("M_Mass_prop.bp"));
        // (taking every spot away and adding none leaves the starts)
        let e = Edits { remove: vec!["Mex 0".into(), "Mex 1".into(), "Hydro 0".into()], ..Default::default() };
        let out = parse_save(&apply_edits(&text, &s, &e)).unwrap();
        assert_eq!(out.markers.len(), 2);
        // (a marker table with strings holding braces and comments)
        let odd = "x = { ['_MASTERCHAIN_'] = { Markers = { ['A}'] = { ['type'] = STRING( 'Mass' ), -- }\n ['position'] = VECTOR3( 1, 2, 3 ) } } } }";
        let p = parse_save(odd).unwrap();
        assert_eq!((p.markers.len(), p.markers[0].name.as_str(), p.markers[0].pos), (1, "A}", Some((1.0, 2.0, 3.0))));
        assert!(parse_save("nothing here").is_err());
    }

    #[test]
    fn scenario_words() {
        let t = scenario_text("m");
        assert_eq!(scenario_field(&t, "name").as_deref(), Some("m"));
        assert_eq!(scenario_field(&t, "description").as_deref(), Some("Seed: 1\nSpawns: 2\n"));
        assert_eq!(scenario_armies(&t), vec!["ARMY_1", "ARMY_2"]);
        let u = set_scenario_field(&set_scenario_field(&t, "name", "My \"best\" map"), "description", "Line one\nline two \\ done");
        assert_eq!(scenario_field(&u, "name").as_deref(), Some("My \"best\" map"));
        assert_eq!(scenario_field(&u, "description").as_deref(), Some("Line one\nline two \\ done"));
        // (the nested team's name = 'FFA' is not the map's)
        assert!(u.contains("name = 'FFA'"));
        // (a scenario with no description gets one)
        let bare = "ScenarioInfo = {\n  name = 'x',\n}\n";
        assert_eq!(scenario_field(&set_scenario_field(bare, "description", "d"), "description").as_deref(), Some("d"));
        assert_eq!(folder_name("My Map: the 2nd!"), "My_Map_the_2nd");
        assert_eq!(folder_name("!!!"), "My_map");
        assert!(folder_name("neroxis_map_x").starts_with("My_"));
        assert_eq!(folder_name(&"a".repeat(100)).len(), 40);
    }

    #[test]
    fn the_checks() {
        let root = scratch("checks");
        let dir = make_map(&root, "m");
        let map = load_map(&dir).unwrap();
        assert_eq!((map.armies.clone(), map.size, map.area), (vec!["ARMY_1".to_string(), "ARMY_2".to_string()], (16, 16), (0.0, 0.0, 512.0, 512.0)));
        let starts = |a: (f64, f64), b: (f64, f64)| vec![Spot { id: Some("ARMY_1".into()), x: a.0, z: a.1 }, Spot { id: Some("ARMY_2".into()), x: b.0, z: b.1 }];
        let mass = |v: &[(Option<&str>, f64, f64)]| v.iter().map(|(i, x, z)| Spot { id: i.map(str::to_string), x: *x, z: *z }).collect::<Vec<_>>();
        let keep_mass = mass(&[(Some("Mex 0"), 120.5, 100.5), (Some("Mex 1"), 380.5, 400.5)]);
        let keep_hydro = mass(&[(Some("Hydro 0"), 250.5, 250.5)]);
        let errs = |r: Result<Plan, Vec<String>>| r.err().map(|e| e.join(" | ")).unwrap_or_default();
        // untouched: fine, nothing to do
        let p = plan(&map, &starts((100.5, 100.5), (400.5, 400.5)), &keep_mass, &keep_hydro).unwrap();
        assert_eq!((p.edits.moves.len(), p.edits.add.len(), p.edits.remove.len()), (0, 0, 0));
        // a start moved: its height is the terrain's there (x = 8.5 on the slope: 4.25; water is 4.0)
        let p = plan(&map, &starts((8.5, 100.5), (400.5, 400.5)), &keep_mass, &keep_hydro).unwrap();
        assert_eq!(p.edits.moves, vec![("ARMY_1".to_string(), 8.5, 4.25, 100.5)]);
        // under water, outside the area, too close to a mass spot, a missing army, two starts too near each other
        assert!(errs(plan(&map, &starts((6.5, 100.5), (400.5, 400.5)), &keep_mass, &keep_hydro)).contains("under water"));
        assert!(errs(plan(&map, &starts((600.0, 100.5), (400.5, 400.5)), &keep_mass, &keep_hydro)).contains("outside the playable area"));
        assert!(errs(plan(&map, &starts((121.5, 101.5), (400.5, 400.5)), &keep_mass, &keep_hydro)).contains("Too close together"));
        assert!(errs(plan(&map, &starts((100.5, 100.5), (100.5, 100.5)), &keep_mass, &keep_hydro)).contains("Too close"));
        assert!(errs(plan(&map, &starts((100.5, 100.5), (400.5, 400.5))[..1], &keep_mass, &keep_hydro)).contains("ARMY_2 has no start"));
        // a spot added on top of another, one added fine (named, snapped to its square, height read), one taken away
        let mut m2 = keep_mass.clone();
        m2.push(Spot { id: None, x: 380.7, z: 400.9 });
        assert!(errs(plan(&map, &starts((100.5, 100.5), (400.5, 400.5)), &m2, &keep_hydro)).contains("Too close"));
        let mut m3 = keep_mass[1..].to_vec();
        m3.push(Spot { id: None, x: 300.2, z: 300.8 });
        let p = plan(&map, &starts((100.5, 100.5), (400.5, 400.5)), &m3, &keep_hydro).unwrap();
        assert_eq!((p.edits.remove.clone(), p.edits.add.clone()), (vec!["Mex 0".to_string()], vec![("Mex 2".to_string(), "Mass".to_string(), 300.5, 8.0, 300.5)]));
        // too many
        let many: Vec<Spot> = (0..300).map(|i| Spot { id: None, x: 2.0 + (i % 50) as f64 * 10.0, z: 2.0 + (i / 50) as f64 * 10.0 }).collect();
        assert!(errs(plan(&map, &starts((100.5, 100.5), (400.5, 400.5)), &many, &keep_hydro)).contains("256 mass"));
        // an id that isn't on the map
        assert!(errs(plan(&map, &starts((100.5, 100.5), (400.5, 400.5)), &mass(&[(Some("Mex 99"), 50.5, 50.5)]), &keep_hydro)).contains("isn't on the map"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn scmap_folder_is_renamed() {
        let d = scmap("old_name");
        let n = rename_in_scmap(&d, "old_name", "A longer new name").unwrap();
        let t = Terrain::from_scmap(&n).unwrap();
        assert_eq!(t.water, Some(4.0));
        let text = String::from_utf8_lossy(&n).into_owned();
        assert!(text.contains("/maps/A longer new name/env/layers/mapInfo.dds\0") && !text.contains("old_name"));
        assert_eq!(rename_in_scmap(&d, "other", "x").unwrap(), d, "no mention: unchanged");
        // (a decal's texture: a length in front, which is rewritten with the path)
        let mut dec = b"Map\x1a".to_vec();
        let p = b"/maps/old_name/env/x.dds";
        dec.extend_from_slice(&[0, 0, 0, 0]);
        dec.extend_from_slice(&(p.len() as i32).to_le_bytes());
        dec.extend_from_slice(p);
        dec.extend_from_slice(&[0, 0, 0, 0, 9]);
        let n = rename_in_scmap(&dec, "old_name", "a_much_longer_name").unwrap();
        let want = b"/maps/a_much_longer_name/env/x.dds";
        assert_eq!(&n[8..12], &(want.len() as i32).to_le_bytes());
        assert_eq!((&n[12..12 + want.len()], &n[12 + want.len()..]), (&want[..], &[0u8, 0, 0, 0, 9][..]));
        // (a path that isn't a zero-ended string: refused)
        assert!(rename_in_scmap(b"/maps/old_name/never ends", "old_name", "x").is_err());
    }

    #[test]
    fn saved_adjusted_and_read_again() {
        let root = scratch("save");
        let d = dirs(&root);
        make_map(&d.generated, "neroxis_map_generator_1.23.0_aaaaaaaaaayds_aqeaf7ya");
        fs::create_dir_all(&d.maps).unwrap();
        fs::create_dir_all(d.game_maps.as_ref().unwrap().join("SCMP_001")).unwrap();
        let src = "neroxis_map_generator_1.23.0_aaaaaaaaaayds_aqeaf7ya";
        let opened = open(&d, src).unwrap();
        assert_eq!((opened["source"].as_str(), opened["starts"].as_array().map(Vec::len), opened["mass"].as_array().map(Vec::len), opened["hydro"].as_array().map(Vec::len)),
                   (Some("generated"), Some(2), Some(2), Some(1)));
        let req = json!({ "source": src, "name": "Test Arena", "description": "Two bases\nand a hill.",
                          "starts": [sp("ARMY_1", 20.5, 100.5), sp("ARMY_2", 400.5, 400.5)],
                          "mass": [sp("Mex 1", 380.5, 400.5), new_sp(200.2, 200.2)], "hydro": [] });
        let saved = save(&d, &req).unwrap();
        assert_eq!((saved["folder"].as_str(), saved["moved"].as_u64(), saved["added"].as_u64(), saved["removed"].as_u64()), (Some("Test_Arena"), Some(1), Some(1), Some(2)));
        // read back: the player's own, not the generator's; names, starts, spots, heights
        let back = open(&d, "Test_Arena").unwrap();
        assert_eq!((back["source"].as_str(), back["saved_by_maker"].as_bool(), back["name"].as_str(), back["description"].as_str()), (Some("yours"), Some(true), Some("Test Arena"), Some("Two bases\nand a hill.")));
        let pos = |v: &Value| (v["id"].as_str().unwrap().to_string(), v["x"].as_f64().unwrap(), v["y"].as_f64().unwrap(), v["z"].as_f64().unwrap());
        let starts: Vec<_> = back["starts"].as_array().unwrap().iter().map(pos).collect();
        assert_eq!(starts, vec![("ARMY_1".to_string(), 20.5, 8.0, 100.5), ("ARMY_2".to_string(), 400.5, 7.0, 400.5)]);
        let mass: Vec<_> = back["mass"].as_array().unwrap().iter().map(pos).collect();
        assert_eq!(mass, vec![("Mex 1".to_string(), 380.5, 7.0, 400.5), ("Mex 2".to_string(), 200.5, 8.0, 200.5)]);
        assert_eq!(back["hydro"].as_array().unwrap().len(), 0);
        // the copy's files are named for its folder and point at it; the .scmap names it in its texture paths; the source is as it was
        let dir = d.maps.join("Test_Arena");
        for f in ["Test_Arena_scenario.lua", "Test_Arena_save.lua", "Test_Arena_script.lua", "Test_Arena.scmap", "env/layers/mapInfo.dds", "reforged-map.json"] {
            assert!(dir.join(f).is_file(), "{}", f);
        }
        let scenario = fs::read_to_string(dir.join("Test_Arena_scenario.lua")).unwrap();
        assert!(scenario.contains("map = '/maps/Test_Arena/Test_Arena.scmap'") && scenario.contains("save = '/maps/Test_Arena/Test_Arena_save.lua'") && !scenario.contains("neroxis"), "{}", scenario);
        assert!(String::from_utf8_lossy(&fs::read(dir.join("Test_Arena.scmap")).unwrap()).contains("/maps/Test_Arena/env/layers/mapNormal.dds"));
        assert_eq!(fs::read_to_string(d.generated.join(src).join(format!("{}_save.lua", src))).unwrap(), save_text());
        // a second save of the same name: another folder; written over the first: the same one, with the new content
        let again = save(&d, &req).unwrap();
        assert_eq!(again["folder"], "Test_Arena_2");
        let mut r2 = req.clone();
        r2["replace"] = json!("Test_Arena");
        r2["name"] = json!("Test Arena II");
        r2["mass"] = json!([]);
        let over = save(&d, &r2).unwrap();
        assert_eq!((over["folder"].as_str(), over["removed"].as_u64()), (Some("Test_Arena"), Some(3)));
        assert_eq!(open(&d, "Test_Arena").unwrap()["mass"].as_array().unwrap().len(), 0);
        assert_eq!(open(&d, "Test_Arena").unwrap()["name"], "Test Arena II");
        // not written over: a map the tool didn't make; a bad start is refused and nothing is left behind
        make_map(&d.maps, "Theirs");
        let mut r3 = req.clone();
        r3["replace"] = json!("Theirs");
        assert!(save(&d, &r3).unwrap_err().contains("wasn't saved by the Map Maker"));
        let mut r4 = req.clone();
        r4["starts"] = json!([sp("ARMY_1", 2.5, 2.5), sp("ARMY_2", 400.5, 400.5)]);
        assert!(save(&d, &r4).is_err());
        let names: Vec<String> = fs::read_dir(&d.maps).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        assert_eq!(names.len(), 3, "{:?}", names);
        assert!(save(&d, &json!({ "source": "../etc", "name": "x" })).is_err());
        assert!(save(&d, &json!({ "source": src, "name": "  ", "starts": [], "mass": [], "hydro": [] })).unwrap_err().contains("name"));
        // a name that is a map of the game: another folder
        let mut r5 = req.clone();
        r5["name"] = json!("scmp_001");
        assert_eq!(save(&d, &r5).unwrap()["folder"], "scmp_001_2");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn the_licence_is_one_text() {
        let t = licence_file("My_map", "Someone", "author", "", "cc-by-sa-4.0", "2026-12-18 12:00");
        assert!(t.contains("version 1") && t.contains("CC BY-SA 4.0") && t.contains("made by the uploader") && t.contains("2026-12-18 12:00") && t.contains(crate::communityvault::NOTICE_EMAIL));
        assert!(licence_file("m", "a", "allowed", "https://x", "", "now").contains("not allowed"));
        assert!(licence_file("m", "a", "allowed", "https://x", "cc-by-nc-sa-4.0", "now").contains("CC BY-NC-SA 4.0"));
        assert!(edit_choice("mit").is_none());
        assert!(now_text().len() == 16);
    }

    // The real generator, when this PC has it (the project's engines folder, or SC64_TEST_MAPGEN naming its .exe): a map
    // of a fixed seed made, a start moved, spots added and taken away, saved, read again, and the generator's name made
    // again to show the source is untouched. Skipped, and said so, without it.
    #[test]
    fn a_generated_map_round_trip() {
        let exe = std::env::var("SC64_TEST_MAPGEN").map(PathBuf::from).ok().filter(|p| p.is_file()).or_else(|| {
            let p = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..").join("..").join("engines").join("neroxis-mapgen").join("1.23.0").join("app").join("neroxis-generator.exe");
            p.is_file().then_some(p)
        });
        let Some(exe) = exe else {
            eprintln!("a_generated_map_round_trip: no map generator on this PC: skipped");
            return;
        };
        let root = scratch("gen");
        let d = dirs(&root);
        fs::create_dir_all(&d.generated).unwrap();
        let o = std::process::Command::new(&exe).current_dir(exe.parent().unwrap())
            .args(["--spawn-count=4", "--num-teams=2", "--map-size=512", "--seed=12345", "--biome=MARS", "--terrain-style=BASIC_LAST", "--resource-style=BASIC"])
            .arg(format!("--out-path={}", d.generated.display())).output().unwrap();
        assert!(o.status.success());
        let folder = fs::read_dir(&d.generated).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).find(|n| crate::mapgen::is_generated(n)).expect("a generated map");
        let before = open(&d, &folder).unwrap();
        let starts0 = before["starts"].as_array().unwrap().clone();
        let mass0 = before["mass"].as_array().unwrap().clone();
        let hydro0 = before["hydro"].as_array().unwrap().clone();
        assert_eq!((starts0.len(), hydro0.len()), (4, 4));
        // (the generator's own heights: a start's y is the terrain's at its place, as read here)
        let map = load_map(&d.generated.join(&folder)).unwrap();
        for s in &starts0 {
            let (x, y, z) = (s["x"].as_f64().unwrap(), s["y"].as_f64().unwrap(), s["z"].as_f64().unwrap());
            assert!((map.terrain.height(x, z) - y).abs() < 0.05, "start at {},{}: file {} vs height field {}", x, z, y, map.terrain.height(x, z));
        }
        // (move the first start 20 units along x, drop the first two mass spots and the last hydro, add a mass and a hydro)
        let moved = |s: &Value| json!({ "id": s["id"], "x": s["x"].as_f64().unwrap() + 20.0, "z": s["z"] });
        let mut starts: Vec<Value> = starts0.clone();
        starts[0] = moved(&starts0[0]);
        let mass: Vec<Value> = mass0[2..].iter().map(|m| json!({ "id": m["id"], "x": m["x"], "z": m["z"] })).chain([new_sp(256.5, 256.5)]).collect();
        let hydro: Vec<Value> = hydro0[..hydro0.len() - 1].iter().map(|m| json!({ "id": m["id"], "x": m["x"], "z": m["z"] })).chain([new_sp(260.5, 270.5)]).collect();
        let saved = save(&d, &json!({ "source": folder, "name": "Round Trip", "description": "From seed 12345.", "starts": starts, "mass": mass, "hydro": hydro }));
        let saved = match saved {
            Ok(v) => v,
            Err(e) => panic!("save refused: {}", e),
        };
        assert_eq!((saved["moved"].as_u64(), saved["added"].as_u64(), saved["removed"].as_u64()), (Some(1), Some(2), Some(3)));
        let after = open(&d, "Round_Trip").unwrap();
        assert_eq!(after["name"], "Round Trip");
        let xy = |v: &Value| (v["x"].as_f64().unwrap(), v["z"].as_f64().unwrap());
        let a_starts = after["starts"].as_array().unwrap();
        assert_eq!(xy(&a_starts[0]), (xy(&starts0[0]).0 + 20.0, xy(&starts0[0]).1));
        for k in 1..4 {
            assert_eq!(a_starts[k], starts0[k], "the other starts are untouched");
        }
        assert_eq!(after["mass"].as_array().unwrap().len(), mass0.len() - 2 + 1);
        assert_eq!(after["hydro"].as_array().unwrap().len(), hydro0.len());
        assert!(after["mass"].as_array().unwrap().iter().any(|m| xy(m) == (256.5, 256.5)));
        assert!(after["hydro"].as_array().unwrap().iter().any(|m| xy(m) == (260.5, 270.5)));
        assert!(after["mass"].as_array().unwrap().iter().all(|m| m["id"] != mass0[0]["id"] && m["id"] != mass0[1]["id"]));
        // (the moved start's height is the terrain's at its new place; the copy's .scmap is the source's but for the folder's name)
        let moved_map = load_map(&d.maps.join("Round_Trip")).unwrap();
        let ms = moved_map.starts()[0];
        assert!((ms.pos.unwrap().1 - moved_map.terrain.height(ms.pos.unwrap().0, ms.pos.unwrap().2)).abs() < 1e-3);
        let (a, b) = (fs::read(map.scmap_path).unwrap(), fs::read(moved_map.scmap_path).unwrap());
        let uses = String::from_utf8_lossy(&a).matches(&format!("/maps/{}/", folder)).count() as i64;
        assert!(uses >= 2, "the source's .scmap names its folder {} times", uses);
        assert_eq!(a.len() as i64 - b.len() as i64, uses * (folder.len() as i64 - "Round_Trip".len() as i64));
        assert_eq!(String::from_utf8_lossy(&b).matches("/maps/Round_Trip/").count() as i64, uses);
        // (the art check the generator's maps pass passes for the copy too: every path in it is the game's or its own folder's)
        let have: HashSet<String> = HashSet::new();
        let lacking = crate::mapgen::missing_art(&d.maps.join("Round_Trip"), "Round_Trip", &have);
        assert!(lacking.iter().all(|p| !p.to_ascii_lowercase().starts_with("/maps/round_trip/")), "{:?}", lacking);
        let _ = fs::remove_dir_all(&root);
    }
}
