// The map catalog (written 2026-11-28): tools/map_catalog.py's work, in the launcher itself, so a player's PC needs
// no Python. It reads every <map>/<map>_scenario.lua (name, description, type, size, the armies in the FFA team's
// order), the start markers in <map>/<map>_save.lua, and the preview image inside <map>/<map>.scmap, in the game's
// maps folder and then in the player's own (FAF's vault; a folder name in both is the game's map, which is mounted
// first). It writes <cache>/maps-data.js (window.MAP_CATALOG = [...], as the script does, so the browser version still
// reads it) and <cache>/maps/<map>.png. The game's folder is only read; the cache is the player's own, never shipped.
// The same patterns as the script, so both give the same catalog (the test `catalog_matches_python`).
// [B1] (2026-12-11, a player's report on launcher 0.18.4: a community map dropped into the maps folder never showed) A
// map's scenario file is found as the game finds it, not only as <map>/<map>_scenario.lua: the community vault's maps
// keep their files' names and version only their folder ("name.v0012" holding name_scenario.lua, name.scmap ...), and
// none of them was listed. Each entry now names its scenario file as the game reads it ("scenario"), which the battle's
// session takes. A map of the player's whose scenario names files that aren't there (a folder renamed, a file missing)
// is not listed: it is a problem, said in <cache>/maps-problems.json, as the game would fail on it.

use regex::Regex;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

pub(crate) fn png(width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
    fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        let mut c = Vec::with_capacity(4 + data.len());
        c.extend_from_slice(kind);
        c.extend_from_slice(data);
        out.extend_from_slice(&c);
        out.extend_from_slice(&crc32(&c).to_be_bytes());
    }
    let mut raw = Vec::with_capacity((width as usize * 4 + 1) * height as usize);
    for row in rgba.chunks(width as usize * 4) {
        raw.push(0); // (no filter)
        raw.extend_from_slice(row);
    }
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&width.to_be_bytes());
    ihdr.extend_from_slice(&height.to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    chunk(&mut out, b"IHDR", &ihdr);
    chunk(&mut out, b"IDAT", &miniz_oxide::deflate::compress_to_vec_zlib(&raw, 6));
    chunk(&mut out, b"IEND", &[]);
    out
}

fn crc32(data: &[u8]) -> u32 {
    let mut c = 0xFFFF_FFFFu32;
    for &b in data {
        c ^= b as u32;
        for _ in 0..8 {
            c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
        }
    }
    c ^ 0xFFFF_FFFF
}

// An uncompressed 32-bit DDS (BGRA or RGBA masks) as PNG; None for anything else (as the script)
fn dds_to_png(dds: &[u8]) -> Option<Vec<u8>> {
    if dds.len() < 128 || &dds[..4] != b"DDS " {
        return None;
    }
    let u = |o: usize| u32::from_le_bytes([dds[o], dds[o + 1], dds[o + 2], dds[o + 3]]);
    let (height, width) = (u(12), u(16));
    let (flags, bits) = (u(80), u(88));
    if flags & 0x4 != 0 || bits != 32 {
        return None; // (DDPF_FOURCC: compressed)
    }
    let shift = |mask: u32| if mask == 0 { None } else { Some(mask.trailing_zeros()) };
    let (rs, gs, bs) = (shift(u(92)), shift(u(96)), shift(u(100)));
    let n = width as usize * height as usize;
    let data = dds.get(128..128 + n * 4)?;
    let mut rgba = vec![0u8; n * 4];
    for i in 0..n {
        let px = u32::from_le_bytes([data[i * 4], data[i * 4 + 1], data[i * 4 + 2], data[i * 4 + 3]]);
        let get = |s: Option<u32>| s.map(|s| ((px >> s) & 0xFF) as u8).unwrap_or(0);
        rgba[i * 4] = get(rs);
        rgba[i * 4 + 1] = get(gs);
        rgba[i * 4 + 2] = get(bs);
        rgba[i * 4 + 3] = 255; // (previews keep no useful alpha)
    }
    Some(png(width, height, &rgba))
}

fn scmap_preview(path: &Path) -> Option<Vec<u8>> {
    use std::io::{Read, Seek, SeekFrom};
    let mut f = fs::File::open(path).ok()?;
    let mut head = [0u8; 64];
    f.read_exact(&mut head).ok()?;
    if &head[..4] != b"Map\x1a" {
        return None;
    }
    let len = i32::from_le_bytes([head[30], head[31], head[32], head[33]]);
    if len <= 0 || len > 64 * 1024 * 1024 {
        return None;
    }
    f.seek(SeekFrom::Start(34)).ok()?;
    let mut buf = vec![0u8; len as usize];
    f.read_exact(&mut buf).ok()?;
    Some(buf)
}

// [B1] The scenario file at the top of a map folder: <folder>_scenario.lua (the original game's maps), else the one
// *_scenario.lua there; of several, the one named as the folder without a ".vNNNN" ending (the community vault's
// "name.v0012"), else the first by name. Its name as it is on the disk.
pub(crate) fn scenario_in(dir: &Path, folder: &str) -> Option<String> {
    let mut found: Vec<String> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_type().map(|t| t.is_file()).unwrap_or(false))
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.to_ascii_lowercase().ends_with("_scenario.lua") && n.len() > "_scenario.lua".len() && !n.starts_with("._"))
        .collect();
    found.sort();
    let named = |stem: &str| found.iter().find(|n| n.eq_ignore_ascii_case(&format!("{}_scenario.lua", stem))).cloned();
    named(folder).or_else(|| named(unversioned(folder))).or_else(|| found.first().cloned())
}

// "name.v0012" -> "name" (the community vault's folder names); any other name as it is
pub(crate) fn unversioned(folder: &str) -> &str {
    if let Some(i) = folder.rfind(".v") {
        let digits = &folder[i + 2..];
        if !digits.is_empty() && digits.len() <= 6 && digits.bytes().all(|b| b.is_ascii_digit()) && i > 0 {
            return &folder[..i];
        }
    }
    folder
}

// [B1] A game path under /maps: ("folder", "rest/below/it"), as the game reads it (any case, either slash)
pub(crate) fn maps_path(path: &str) -> Option<(String, String)> {
    let p = path.trim().replace('\\', "/");
    let rest = p.strip_prefix('/').unwrap_or(&p);
    let (top, rest) = rest.split_once('/')?;
    if !top.eq_ignore_ascii_case("maps") {
        return None;
    }
    let (folder, file) = rest.split_once('/')?;
    if folder.is_empty() || file.is_empty() || folder == "." || folder == ".." || file.split('/').any(|x| x == "..") {
        return None;
    }
    Some((folder.to_string(), file.to_string()))
}

// (fixlaunch, 0.23.3) The scenario is read byte by byte as latin-1 (as the script did), so a map whose folder or file is
// named with Cyrillic or other letters, written as UTF-8, came out as two or three odd characters each: its files were
// "not found" and its name garbled. The bytes back together: if they are valid UTF-8 the text is that; else it is left as read.
pub(crate) fn utf8_of_latin1(s: &str) -> String {
    if s.is_ascii() {
        return s.to_string();
    }
    let bytes: Option<Vec<u8>> = s.chars().map(|c| u8::try_from(c as u32).ok()).collect();
    match bytes.and_then(|b| String::from_utf8(b).ok()) {
        Some(t) => t,
        None => s.to_string(),
    }
}

// [B1] The map, save and script files a scenario names (its `map`, `save`, `script`), as written
pub(crate) fn scenario_files(text: &str) -> Vec<(&'static str, String)> {
    let p = Patterns::new();
    ["map", "save", "script"].iter().map(|k| (*k, p.lua_string(text, k))).filter(|(_, v)| !v.is_empty()).collect()
}

// [B1] What the game would miss of a map of the player's: each file its scenario names that is in none of the folders
// mounted at /maps (`bases`: the game's maps, then the player's). Empty: it plays.
pub(crate) fn missing_files(text: &str, bases: &[&Path]) -> Vec<String> {
    scenario_files(text)
        .into_iter()
        .filter(|(_, path)| match maps_path(path) {
            Some((folder, rest)) => !bases.iter().any(|b| b.join(&folder).join(&rest).is_file()),
            None => true, // (a file outside /maps: no map does that)
        })
        .map(|(_, path)| path)
        .collect()
}

struct Patterns {
    loc: Regex,
    ffa: Regex,
    quoted: Regex,
    army: Regex,
    marker: Regex,
    position: Regex,
    resource: Regex,
    node: Regex,
    size: Regex,
}

impl Patterns {
    fn new() -> Patterns {
        let num = r"(-?\d+(?:\.\d+)?(?:[eE][-+]?\d+)?)";
        Patterns {
            loc: Regex::new(r"<LOC [^>]*>").unwrap(),
            ffa: Regex::new(r#"(?s)name\s*=\s*['"]FFA['"]\s*,\s*armies\s*=\s*\{([^}]*)\}"#).unwrap(),
            quoted: Regex::new(r#"'([^']*)'|"([^"]*)""#).unwrap(),
            army: Regex::new(r#"'(ARMY_\d+)'|"(ARMY_\d+)""#).unwrap(),
            marker: Regex::new(r#"(?s)\[\s*['"](ARMY_\d+)['"]\s*\]\s*=\s*\{(.*?)\}"#).unwrap(),
            position: Regex::new(&format!(r#"\[\s*['"]position['"]\s*\]\s*=\s*VECTOR3\s*\(\s*{n}\s*,\s*{n}\s*,\s*{n}\s*\)"#, n = num)).unwrap(),
            resource: Regex::new(r#"\[\s*['"]type['"]\s*\]\s*=\s*STRING\(\s*['"](Mass|Hydrocarbon)['"]\s*\)"#).unwrap(),
            node: Regex::new(r#"\[\s*['"]type['"]\s*\]\s*=\s*STRING\(\s*['"](?:Land|Amphibious) Path Node['"]\s*\)"#).unwrap(),
            size: Regex::new(r"\bsize\s*=\s*\{\s*(\d+)\s*,\s*(\d+)\s*\}").unwrap(),
        }
    }

    fn lua_string(&self, text: &str, key: &str) -> String {
        let re = Regex::new(&format!(r#"\b{}\s*=\s*("(?:[^"\\]|\\.)*"|'(?:[^'\\]|\\.)*')"#, regex::escape(key))).unwrap();
        match re.captures(text) {
            Some(c) => {
                let s = &c[1];
                utf8_of_latin1(self.loc.replace_all(&s[1..s.len() - 1], "").replace("\\n", " ").trim())
            }
            None => String::new(),
        }
    }

    // The armies in the order the engine hands them to the players: the FFA team's list (else every ARMY_n, by number)
    fn army_order(&self, text: &str) -> Vec<String> {
        if let Some(c) = self.ffa.captures(text) {
            let names: Vec<String> = self.quoted.captures_iter(&c[1]).map(|q| q.get(1).or(q.get(2)).unwrap().as_str().to_string()).collect();
            if !names.is_empty() {
                return names;
            }
        }
        let mut found: Vec<String> = self.army.captures_iter(text).map(|q| q.get(1).or(q.get(2)).unwrap().as_str().to_string()).collect();
        found.sort_by_key(|s| s[5..].parse::<u32>().unwrap_or(0));
        found.dedup();
        found
    }

    fn start_positions(&self, save: &Path) -> HashMap<String, (f64, f64)> {
        let Ok(bytes) = fs::read(save) else { return HashMap::new() };
        let text: String = bytes.iter().map(|&b| b as char).collect(); // (latin-1, as the script reads it)
        let mut spots = HashMap::new();
        for c in self.marker.captures_iter(&text) {
            if let Some(p) = self.position.captures(&c[2]) {
                let name = c[1].to_string();
                spots.entry(name).or_insert((p[1].parse().unwrap_or(0.0), p[3].parse().unwrap_or(0.0)));
            }
        }
        spots
    }

    /// (fix-loudsetup, 2026-12-21) How many land and amphibious path nodes the save has: the markers the LOUD AI paths by (the game's
    /// ui/data/loud/audit.lua MapSupported: none, and the Reforged AI plays instead). 0 when the save is not there.
    fn path_nodes(&self, save: &Path) -> usize {
        let Ok(bytes) = fs::read(save) else { return 0 };
        let text: String = bytes.iter().map(|&b| b as char).collect();
        self.node.find_iter(&text).count()
    }

    /// (U2, 2026-12-11) The map's mass points and hydrocarbon vents, for the lobby's preview: each marker of the save whose
    /// type is Mass or Hydrocarbon, its position rounded to a whole unit, as "x,z x,z ..." (a flat text keeps the catalog small:
    /// a pretty-printed list of numbers would take a line each); at most 400 of each. The save is read once for its markers.
    fn resources(&self, save: &Path) -> (String, String) {
        let Ok(bytes) = fs::read(save) else { return (String::new(), String::new()) };
        let text: String = bytes.iter().map(|&b| b as char).collect();
        let (mut mass, mut hydro) = (Vec::new(), Vec::new());
        for c in self.resource.captures_iter(&text) {
            let at = c.get(0).unwrap().start();
            // (a marker is a table with no table inside: its braces are the nearest ones)
            let from = text[..at].rfind('{').map_or(0, |i| i + 1);
            let to = text[at..].find('}').map_or(text.len(), |i| at + i);
            let Some(p) = self.position.captures(&text[from..to]) else { continue };
            let (x, z) = (p[1].parse::<f64>().unwrap_or(0.0).round() as i64, p[3].parse::<f64>().unwrap_or(0.0).round() as i64);
            let list = if &c[1] == "Mass" { &mut mass } else { &mut hydro };
            if list.len() < 400 {
                list.push(format!("{},{}", x, z));
            }
        }
        (mass.join(" "), hydro.join(" "))
    }
}

// (vault5, launcher 0.22.3) The area a map is played in, when it is smaller than the map: the rectangle its script hands to
// SetPlayableArea (a quoted area name, or ScenarioUtils.AreaToRect('name')), read from the save's Areas. A call in a comment
// does not count; only the first call does. None when no call is made, the area is not in the save, or it is (about) the
// whole map. The numbers are in map units, as the start markers are.
pub(crate) fn playable_area(script: &str, save: &str, w: f64, h: f64) -> Option<[f64; 4]> {
    let block = Regex::new(r"(?s)--\[=*\[.*?\]=*\]").unwrap();
    let script = block.replace_all(script, "");
    let call = Regex::new(r#"SetPlayableArea\s*\(\s*(?:ScenarioUtils\s*\.\s*AreaToRect\s*\(\s*)?['"]([^'"]+)['"]"#).unwrap();
    let code: String = script
        .lines()
        .map(|l| {
            // (a line comment: from `--` that is not inside a quote)
            let mut q: Option<char> = None;
            let b: Vec<char> = l.chars().collect();
            let mut i = 0;
            while i < b.len() {
                match q {
                    Some(c) if b[i] == c => q = None,
                    Some(_) => {}
                    None if b[i] == '"' || b[i] == '\'' => q = Some(b[i]),
                    None if b[i] == '-' && i + 1 < b.len() && b[i + 1] == '-' => return b[..i].iter().collect::<String>(),
                    None => {}
                }
                i += 1;
            }
            l.to_string()
        })
        .collect::<Vec<_>>()
        .join("\n");
    let name = call.captures(&code)?[1].to_string();
    let num = r"(-?\d+(?:\.\d+)?)";
    let rect = Regex::new(&format!(
        r#"(?s)\[\s*['"]{}['"]\s*\]\s*=\s*\{{[^{{}}]*?\[\s*['"]rectangle['"]\s*\]\s*=\s*RECTANGLE\s*\(\s*{n}\s*,\s*{n}\s*,\s*{n}\s*,\s*{n}\s*\)"#,
        regex::escape(&name),
        n = num
    ))
    .unwrap();
    let c = rect.captures(save)?;
    let v = |i: usize| c[i].parse::<f64>().unwrap_or(0.0);
    let (x0, z0, x1, z1) = (v(1).max(0.0), v(2).max(0.0), v(3).min(w), v(4).min(h));
    if x1 - x0 < 16.0 || z1 - z0 < 16.0 {
        return None;
    }
    // (a margin of a few units at the edge, as a map's own border, is not a smaller playable area)
    if x0 <= 0.02 * w && z0 <= 0.02 * h && x1 >= 0.98 * w && z1 >= 0.98 * h {
        return None;
    }
    Some([x0, z0, x1, z1])
}

// ---- (pg-launcher, 2026-12-21, launcher 0.23.3) What kind of map it is: Standard, Survival, Tower defence, Versus or Scripted ----
// The Skirmish and lobby map lists hide everything but Standard by default (a "Type" filter brings the rest back), and the survival
// playground lists the maps it has cards for. A map says what it is in its files; the design (work/design/game-modes.md, 1.3) found two
// signs that told the 25 maps at hand apart with no false hit: an extra army in the save named like a wave army (SURVIVAL, ENEMY,
// HOSTILE, BOT, BOSS: not the numbered ARMY_n, not the neutral civilians), and marker names the waves spawn from. The sub-type cannot
// be read from the files reliably, so the maps the project knows have it in KNOWN_KINDS, by name without its version; a survival-like
// map not listed gets the guess the signs allow and is "scripted" when they allow none.
pub const KINDS: [&str; 5] = ["standard", "survival", "tower", "versus", "scripted"];
const KNOWN_KINDS: &[(&str, &str)] = &[
    ("survival_horde_ee", "survival"), ("beach_survival_ee", "survival"), ("survival_5th_dimension_center_ee", "survival"),
    ("aeon_illuminate_survival", "survival"), ("genesis_of_the_order_survival", "survival"), ("survival_arena", "survival"),
    ("survival_arena_river", "survival"), ("reforged_survival_crater", "survival"),
    ("supreme_tower_defence", "tower"), ("survival_versus", "versus"), ("rainmakers_survival", "scripted"),
    // (decoration scripts only: they play as normal maps)
    ("pool_of_entropy", "standard"), ("battle_of_the_craters", "standard"), ("distortion", "standard"),
];

/// What a save and script tell of a map (see above)
#[derive(Default, Debug, Clone, PartialEq)]
pub(crate) struct Facts {
    /// The armies of the save that are neither a numbered ARMY_n nor neutral: the script's own
    pub extra_armies: Vec<String>,
    /// How many markers have a wave-spawn name (SURVIVAL_SPAWN_n, RS_SPAWN_n, SURVIVAL_GATE_n, spawnland-n ...)
    pub wave_markers: usize,
    /// How many markers are tower defence's (LAND_SPAWN_n, AIRBOSS_SPAWN_n, DEFENSE_SPAWN)
    pub tower_markers: usize,
    pub script_lines: usize,
}

// The top-level keys of the Armies table in a save: ['ARMY_1'] = { ... }, ['ARMY_SURVIVAL_ENEMY'] = { ... }
fn army_names(save: &str) -> Vec<String> {
    let Some(m) = Regex::new(r"\bArmies\s*=\s*\{").unwrap().find(save) else { return Vec::new() };
    let b = save.as_bytes();
    let (mut depth, mut i, mut out) = (0i32, m.end() - 1, Vec::new());
    let key = Regex::new(r#"^\[\s*['"]([^'"]+)['"]\s*\]\s*="#).unwrap();
    while i < b.len() {
        match b[i] {
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    break;
                }
            }
            b'[' if depth == 1 => {
                if let Some(c) = key.captures(&save[i..]) {
                    out.push(c[1].to_string());
                }
            }
            b'\'' | b'"' => {
                // (a quoted string is skipped whole: a brace inside it is no brace)
                let q = b[i];
                i += 1;
                while i < b.len() && b[i] != q && b[i] != b'\n' {
                    i += 1;
                }
            }
            _ => {}
        }
        i += 1;
    }
    out
}

pub(crate) fn save_facts(save: &str, script: &str) -> Facts {
    let extra_armies: Vec<String> = army_names(save)
        .into_iter()
        .filter(|n| !Regex::new(r"(?i)^ARMY_\d+$").unwrap().is_match(n) && !n.to_ascii_uppercase().starts_with("NEUTRAL"))
        .collect();
    let marker = Regex::new(r#"\[\s*['"]([^'"]+)['"]\s*\]\s*=\s*\{"#).unwrap();
    let wave = Regex::new(r"(?i)^(survival_(spawn|gate|path|landspawn)|rs_spawn_|spawnland-|spawnnavy-|dropspawn-)").unwrap();
    let tower = Regex::new(r"(?i)^(land_spawn|landboss_spawn|airboss_spawn|navyboss_spawn|defense_spawn)").unwrap();
    let (mut wave_markers, mut tower_markers) = (0, 0);
    for c in marker.captures_iter(save) {
        let n = &c[1];
        if wave.is_match(n) {
            wave_markers += 1;
        }
        if tower.is_match(n) {
            tower_markers += 1;
        }
    }
    Facts { extra_armies, wave_markers, tower_markers, script_lines: script.lines().count() }
}

// An extra army named like the waves' (a word of the name: SURVIVAL, ENEMY, HOSTILE, BOT, BOSS; "ARMY_BOTTOM_LEFT" holds no BOT word)
fn wave_army(name: &str) -> bool {
    let up = name.to_ascii_uppercase();
    up.split(|c: char| !c.is_ascii_alphanumeric()).any(|w| {
        // (a word may be glued: HOSTILEPLATOONS, ARMY_EMENY_BASE (a misspelling in a map this project knows))
        matches!(w, "SURVIVAL" | "ENEMY" | "EMENY" | "BOT" | "BOTS" | "BOSS") || w.starts_with("HOSTILE") || w.starts_with("SURVIVAL")
    })
}

/// The type of a map: one of KINDS. `base` is the folder without its ".vNNNN"; `name` the scenario's name.
pub(crate) fn kind_of(base: &str, name: &str, f: &Facts) -> &'static str {
    let b = base.to_ascii_lowercase();
    if let Some((_, k)) = KNOWN_KINDS.iter().find(|(n, _)| *n == b) {
        return k;
    }
    let versus = f.extra_armies.iter().any(|n| { let u = n.to_ascii_uppercase(); u.starts_with("ARMY_TOP_") || u.starts_with("ARMY_BOTTOM_") });
    let hostile = f.extra_armies.iter().any(|n| wave_army(n));
    if !(versus || hostile || f.wave_markers >= 3 || f.tower_markers >= 3) {
        return "standard";
    }
    let lower = format!("{} {}", b, name.to_ascii_lowercase());
    if versus {
        "versus"
    } else if f.tower_markers >= 3 || lower.contains("tower defen") || lower.contains("tower_defen") {
        "tower"
    } else if f.wave_markers >= 3 || lower.contains("survival") || lower.contains("horde") {
        "survival"
    } else {
        "scripted"
    }
}

// The map's options file: <scenario's name>_options.lua beside it (any case), else the only *_options.lua of the folder
fn options_file(dir: &Path, scenario_name: &str) -> Option<PathBuf> {
    let want = format!("{}_options.lua", scenario_name.to_ascii_lowercase().trim_end_matches("_scenario.lua"));
    let all: Vec<PathBuf> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_type().map(|t| t.is_file()).unwrap_or(false))
        .map(|e| e.path())
        .filter(|p| p.file_name().map(|n| n.to_string_lossy().to_ascii_lowercase().ends_with("_options.lua") && !n.to_string_lossy().starts_with("._")).unwrap_or(false))
        .collect();
    all.iter().find(|p| p.file_name().map(|n| n.to_string_lossy().to_ascii_lowercase() == want).unwrap_or(false)).cloned().or_else(|| if all.len() == 1 { all.first().cloned() } else { None })
}

// (as Python's round(x, 1): a tie goes to the even digit, 3230.25 to 3230.2)
fn round1(x: f64) -> f64 {
    (x * 10.0).round_ties_even() / 10.0
}

fn scenario_info(p: &Patterns, path: &Path) -> Option<Value> {
    let bytes = fs::read(path).ok()?;
    let text: String = bytes.iter().map(|&b| b as char).collect();
    let size = p.size.captures(&text).map(|c| (c[1].parse::<u64>().unwrap_or(0), c[2].parse::<u64>().unwrap_or(0)));
    let armies = p.army_order(&text);
    let save = p.lua_string(&text, "save");
    let save_name = if save.is_empty() {
        path.file_name()?.to_string_lossy().replace("_scenario.lua", "_save.lua")
    } else {
        save.replace('\\', "/").rsplit('/').next().unwrap_or("").to_string() // (only the name: nothing outside the folder)
    };
    let save_path = path.parent()?.join(save_name);
    let positions = p.start_positions(&save_path);
    let (mass, hydro) = p.resources(&save_path);
    let nodes = p.path_nodes(&save_path);
    // (vault5) The playable area, when the map plays in less than its whole square: the picture is shown cropped to it
    let script_name = p.lua_string(&text, "script").replace('\\', "/").rsplit('/').next().unwrap_or("").to_string();
    let script_path = path.parent()?.join(if script_name.is_empty() { path.file_name()?.to_string_lossy().replace("_scenario.lua", "_script.lua") } else { script_name });
    let area = size.and_then(|(w, h)| {
        let script: String = fs::read(&script_path).ok()?.iter().map(|&b| b as char).collect();
        let save: String = fs::read(&save_path).ok()?.iter().map(|&b| b as char).collect();
        playable_area(&script, &save, w as f64, h as f64)
    });
    let spots: Vec<Value> = armies
        .iter()
        .map(|a| match positions.get(a) {
            Some((x, z)) => json!({ "army": a, "x": round1(*x), "z": round1(*z) }),
            None => json!({ "army": a }),
        })
        .collect();
    let mut info = json!({
        "name": p.lua_string(&text, "name"),
        "description": p.lua_string(&text, "description"),
        "type": p.lua_string(&text, "type"),
        "size": size.map(|(w, h)| json!([w, h])).unwrap_or(Value::Null),
        "players": armies.len(),
        "spots": spots,
        // (fix-loudsetup: the path nodes the LOUD AI needs; the Skirmish page says when a map has none)
        "nodes": nodes,
    });
    if let Some(a) = area {
        info["area"] = json!([a[0], a[1], a[2], a[3]]);
    }
    // (pg-launcher, 0.23.3) The type of map (the Skirmish list's Type filter, the playground) and the map's own options
    let latin1 = |p: &Path| -> String { fs::read(p).map(|b| b.iter().map(|&x| x as char).collect()).unwrap_or_default() };
    let facts = save_facts(&latin1(&save_path), &latin1(&script_path));
    let folder_name = path.parent().and_then(|d| d.file_name()).map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let kind = kind_of(unversioned(&folder_name), info["name"].as_str().unwrap_or(""), &facts);
    info["kind"] = json!(kind);
    if !facts.extra_armies.is_empty() {
        info["extra_armies"] = json!(facts.extra_armies);
    }
    if kind != "standard" {
        info["script_lines"] = json!(facts.script_lines);
    }
    if let Some(of) = path.parent().and_then(|d| options_file(d, &path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default())) {
        // (the maker's words: UTF-8 when the file is, else latin-1)
        let bytes = fs::read(&of).unwrap_or_default();
        let parsed = crate::mapoptions::parse(&String::from_utf8(bytes.clone()).unwrap_or_else(|_| bytes.iter().map(|&b| b as char).collect()));
        if parsed["options"].as_array().map_or(false, |a| !a.is_empty()) {
            info["map_options"] = parsed;
        }
    }
    // (U2: the preview's resource icons; a map with none has no such key)
    if !mass.is_empty() {
        info["mass"] = json!(mass);
    }
    if !hydro.is_empty() {
        info["hydro"] = json!(hydro);
    }
    Some(info)
}

// What a catalog made holds (build): its maps, the player's among them, those with previews; and the player's maps the
// game could not play ([B1]: each { folder, problem }, also in <cache>/maps-problems.json)
pub struct Built {
    pub maps: usize,
    pub yours: usize,
    pub previews: usize,
    pub problems: Vec<Value>,
}

// The catalog made ([mapgen] 0.19.0: the program uses build_all; this, the game's maps and the player's, for the tests)
#[cfg_attr(not(test), allow(dead_code))]
pub fn build(game_maps: &Path, player_maps: Option<&Path>, cache: &Path) -> Result<Built, String> {
    build_all(game_maps, player_maps, None, &[], cache)
}

// [mapgen] (launcher 0.19.0, 2026-12-11) The catalog with the generated maps' own folder as a third source
// (mapgen.rs: <project>/maps-generated, mounted at /maps after the player's). A generated map (its folder a generator's
// name), wherever it is, is "source": "generated", with "generated": its name's facts (version, spawns, size, teams,
// type), a short "name" of its own in place of the long one (the folder keeps that), and "hidden": true when its
// scenario hides the starts and resources from the preview (blind and unexplored maps).
/// The pictures the vault gave for the vault maps recorded in launcher/state/vault-maps.json: { folder (lower case) -> file }, only
/// those at least 512 pixels wide (the whole-map pictures; the small old ones are left to the map file's own)
fn vault_pictures(cache: &Path) -> std::collections::HashMap<String, PathBuf> {
    let mut out = std::collections::HashMap::new();
    let Some(launcher) = cache.parent() else { return out };
    let rec: Value = fs::read(launcher.join("state").join("vault-maps.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or(Value::Null);
    for (folder, e) in rec.as_object().into_iter().flatten() {
        let Some(id) = e["id"].as_i64() else { continue };
        let file = cache.join("vault").join(format!("{}-pic.png", id));
        let mut head = [0u8; 24];
        let wide = fs::File::open(&file).and_then(|mut f| std::io::Read::read_exact(&mut f, &mut head)).is_ok()
            && head.starts_with(b"\x89PNG")
            && u32::from_be_bytes([head[16], head[17], head[18], head[19]]) >= 512;
        if wide {
            out.insert(folder.to_lowercase(), file);
        }
    }
    out
}

/// (TODO 265) The campaign's missions of the player's own install, for the co-op pages: [{ folder, km, preview }], each one's picture made
/// from its map file once (cache/maps/<folder>.png, as the other maps'). They are no Skirmish maps, so the catalog has none of them.
pub fn missions(game_maps: &Path, cache: &Path) -> Vec<Value> {
    let pics = cache.join("maps");
    let _ = fs::create_dir_all(&pics);
    let p = Patterns::new();
    (1..=6)
        .map(|n| format!("X1CA_00{}", n))
        .filter(|f| game_maps.join(f).is_dir())
        .map(|f| {
            let png = pics.join(format!("{}.png", f));
            let there = png.is_file()
                || scmap_preview(&game_maps.join(&f).join(format!("{}.scmap", f))).and_then(|d| dds_to_png(&d)).map_or(false, |p| fs::write(&png, p).is_ok());
            let wide = scenario_in(&game_maps.join(&f), &f).and_then(|s| scenario_info(&p, &game_maps.join(&f).join(s))).and_then(|e| e["size"][0].as_f64());
            json!({ "folder": f, "km": wide.map(|w| (w / 51.2).round_ties_even() as i64), "preview": if there { json!(format!("maps/{}.png", f)) } else { Value::Null } })
        })
        .collect()
}

// (TODO 253) `ours`: the maps of the launcher's own folder that the starts use (mapcopies.rs in_use): they go before one of the same name
// in the player's folder, and say "ours": true.
pub fn build_all(game_maps: &Path, player_maps: Option<&Path>, generated: Option<&Path>, ours: &[PathBuf], cache: &Path) -> Result<Built, String> {
    let previews = cache.join("maps");
    fs::create_dir_all(&previews).map_err(|e| format!("Could not make {}: {}", previews.display(), e))?;
    let p = Patterns::new();
    let mut sources = vec![(game_maps.to_path_buf(), "game")];
    if let Some(d) = player_maps.filter(|d| d.is_dir()) {
        sources.push((d.to_path_buf(), "yours"));
    }
    if let Some(d) = generated.filter(|d| d.is_dir()) {
        sources.push((d.to_path_buf(), "generated"));
    }
    if !game_maps.is_dir() {
        return Err(format!("No maps folder at {}", game_maps.display()));
    }
    let mut seen = std::collections::HashSet::new();
    let mut catalog = Vec::new();
    let mut problems = Vec::new();
    // (vault5, 0.22.3) the whole-map pictures the vault holds for the vault maps kept here: folder -> picture file
    let vault_pics = vault_pictures(cache);
    let own = ours.first().and_then(|p| p.parent());
    if let Some(d) = own {
        sources.insert(1, (d.to_path_buf(), "ours"));
    }
    let bases: Vec<&Path> = std::iter::once(game_maps).chain(own).chain(player_maps).chain(generated).collect();
    for (base, source) in sources {
        let mut folders: Vec<String> = fs::read_dir(&base).into_iter().flatten().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        folders.sort();
        let is_ours = source == "ours";
        let source = if is_ours { "yours" } else { source };
        if is_ours {
            folders.retain(|f| ours.iter().any(|p| p.file_name().map_or(false, |n| n.to_string_lossy() == *f)));
        }
        for folder in folders {
            if seen.contains(&folder.to_lowercase()) {
                continue; // (the game's own map first: it is mounted first)
            }
            // [mapgen] (a generated map: by its name, in whichever folder)
            let facts = crate::mapgen::name_facts(&folder);
            let source = if facts.is_some() { "generated" } else { source };
            let Some(file) = scenario_in(&base.join(&folder), &folder) else { continue };
            let scen = base.join(&folder).join(&file);
            seen.insert(folder.to_lowercase());
            let Some(mut entry) = scenario_info(&p, &scen) else { continue };
            let kind = entry["type"].as_str().unwrap_or("").to_lowercase();
            if !kind.is_empty() && kind != "skirmish" {
                continue;
            }
            // [B1] a map of the player's whose files the game would not find: said, not listed
            let text: String = fs::read(&scen).unwrap_or_default().iter().map(|&b| b as char).collect();
            if source == "yours" || source == "generated" {
                let missing = missing_files(&text, &bases);
                if !missing.is_empty() {
                    problems.push(json!({ "folder": folder, "scenario": file, "missing": missing }));
                    continue;
                }
            }
            // (its picture: in the map file its scenario names, else <name>.scmap, else <folder>.scmap)
            let stem = file[..file.len() - "_scenario.lua".len()].to_string();
            let named = scenario_files(&text)
                .into_iter()
                .find(|(k, _)| *k == "map")
                .and_then(|(_, v)| v.replace('\\', "/").rsplit('/').next().map(str::to_string))
                .filter(|n| !n.is_empty());
            let scmap = [named, Some(format!("{}.scmap", stem)), Some(format!("{}.scmap", folder))]
                .into_iter()
                .flatten()
                .map(|n| base.join(&folder).join(n))
                .find(|x| x.is_file())
                .unwrap_or_else(|| base.join(&folder).join(format!("{}.scmap", folder)));
            let mut preview = Value::Null;
            // (a vault map's picture from the vault is the whole map and nothing else; the one inside some older map files is the
            // game's capture of the map repeated three by three with only the middle ninth lit, which the markers can't be put on)
            let from_vault = if source == "yours" { vault_pics.get(&if is_ours { crate::mapcopies::own_key(&folder.to_lowercase()) } else { folder.to_lowercase() }) } else { None };
            if let Some(pic) = from_vault.and_then(|f| fs::read(f).ok()) {
                if fs::write(previews.join(format!("{}.png", folder)), pic).is_ok() {
                    preview = json!(format!("maps/{}.png", folder));
                }
            }
            if preview.is_null() {
                if let Some(png) = scmap_preview(&scmap).and_then(|d| dds_to_png(&d)) {
                    if fs::write(previews.join(format!("{}.png", folder)), png).is_ok() {
                        preview = json!(format!("maps/{}.png", folder));
                    }
                }
            }
            let obj = entry.as_object_mut().unwrap();
            let mut ordered = serde_json::Map::new();
            ordered.insert("folder".into(), json!(folder));
            for (k, v) in obj.iter() {
                ordered.insert(k.clone(), v.clone());
            }
            ordered.insert("preview".into(), preview);
            ordered.insert("source".into(), json!(source));
            if is_ours {
                ordered.insert("ours".into(), json!(true));
            }
            ordered.insert("scenario".into(), json!(format!("/maps/{}/{}", folder, file))); // [B1] (the session's ScenarioFile)
            if let Some(f) = &facts {
                // [mapgen] (its seed's first letters tell two apart; the type for the competitive ones)
                let seed = folder[crate::mapgen::PREFIX.len()..].split('_').nth(1).unwrap_or("");
                let kind = f["visibility"].as_str().unwrap_or("casual");
                ordered.insert("name".into(), json!(format!("Generated {}{}", &seed[..seed.len().min(6)], if kind == "casual" { String::new() } else { format!(" ({})", kind) })));
                ordered.insert("generated".into(), f.clone());
                // (its description is its settings with escaped line breaks, some twice, some "null": one line of the rest;
                // an unexplored map's advice to use a mod this game doesn't have is left out)
                if let Some(d) = ordered.get("description").and_then(Value::as_str) {
                    let mut lines: Vec<String> = Vec::new();
                    for line in d.replace("\\r\\n", "\n").replace("\\n", "\n").replace("\\r", "\n").replace('\r', "\n").split('\n') {
                        let line = line.trim();
                        if line.is_empty() || line.ends_with(": null") || line.contains('[') || line.starts_with("Use with the ") || lines.iter().any(|s| s == line) {
                            continue;
                        }
                        lines.push(line.to_string());
                    }
                    ordered.insert("description".into(), json!(lines.join(" · ")));
                }
                if Regex::new(r"hidePreviewMarkers\s*=\s*true").unwrap().is_match(&text) {
                    ordered.insert("hidden".into(), json!(true));
                }
            }
            if let Some(w) = obj.get("size").and_then(|s| s.get(0)).and_then(Value::as_f64) {
                ordered.insert("km".into(), json!((w / 51.2).round_ties_even() as i64)); // (512 ogrids = 10 km; Python's round)
            }
            catalog.push(Value::Object(ordered));
        }
    }
    let text = format!(
        "// Written by the SupCom 64 launcher (its map catalog, as tools/map_catalog.py) from the player's own install. Local cache, not shared.\nwindow.MAP_CATALOG = {};\n",
        serde_json::to_string_pretty(&catalog).unwrap_or_else(|_| "[]".into())
    );
    fs::write(cache.join("maps-data.js"), text).map_err(|e| format!("Could not write the map catalog: {}", e))?;
    let _ = fs::write(cache.join("maps-problems.json"), serde_json::to_string_pretty(&problems).unwrap_or_else(|_| "[]".into()));
    let yours = catalog.iter().filter(|e| e["source"] == "yours").count();
    let with_preview = catalog.iter().filter(|e| !e["preview"].is_null()).count();
    Ok(Built { maps: catalog.len(), yours, previews: with_preview, problems })
}

// [loudreal, 2026-12-21] The maps a LOUD install's own list of files reaches: LOUD's own `maps` folder and its `usermaps` folder (LOUD's init file
// mounts both as /maps; the original game's maps folder is NOT mounted, so a map of the Forged Alliance folder that LOUD does not carry cannot be
// played in LOUD mode: "NoConfig"). LOUD's lobby lists every *_scenario.lua of a map folder as a map of its own (Seton's Clutch has 1v1, 2v2 and
// 3v3 files in one folder), so does this: one entry per Skirmish scenario, the shape of the catalog's: folder, name, players, size, km, nodes,
// scenario (the session's ScenarioFile, which is also the entry's key), source "loud". No pictures are made. A folder of `maps` hides a
// same-named one of `usermaps`.
pub(crate) fn list_maps(bases: &[&Path]) -> Vec<Value> {
    let p = Patterns::new();
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for base in bases {
        let mut folders: Vec<String> = fs::read_dir(base).into_iter().flatten().flatten()
            .filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false))
            .map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        folders.sort();
        for folder in folders {
            if seen.contains(&folder.to_lowercase()) {
                continue;
            }
            seen.insert(folder.to_lowercase());
            let mut files: Vec<String> = fs::read_dir(base.join(&folder)).into_iter().flatten().flatten()
                .filter(|e| e.file_type().map(|t| t.is_file()).unwrap_or(false))
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .filter(|n| n.to_ascii_lowercase().ends_with("_scenario.lua") && n.len() > "_scenario.lua".len() && !n.starts_with("._"))
                .collect();
            files.sort();
            for file in files {
                let Some(mut entry) = scenario_info(&p, &base.join(&folder).join(&file)) else { continue };
                let kind = entry["type"].as_str().unwrap_or("").to_lowercase();
                if !kind.is_empty() && kind != "skirmish" {
                    continue;
                }
                let obj = entry.as_object_mut().unwrap();
                obj.insert("folder".into(), json!(folder));
                obj.insert("source".into(), json!("loud"));
                obj.insert("scenario".into(), json!(format!("/maps/{}/{}", folder, file)));
                if obj.get("name").and_then(Value::as_str).map_or(true, str::is_empty) {
                    obj.insert("name".into(), json!(folder));
                }
                if let Some(w) = obj.get("size").and_then(|s| s.get(0)).and_then(Value::as_f64) {
                    obj.insert("km".into(), json!((w / 51.2).round_ties_even() as i64));
                }
                out.push(entry);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    // (vault5) A vault map's whole-map picture (512 pixels or more) is the one the picker uses; a small one is left to the map file's
    #[test]
    fn vault_pictures_of_the_records() {
        let root = std::env::temp_dir().join(format!("sc64-vaultpics-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let (cache, state) = (root.join("cache"), root.join("state"));
        fs::create_dir_all(cache.join("vault")).unwrap();
        fs::create_dir_all(&state).unwrap();
        let head = |w: u32| {
            let mut v = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
            v.extend_from_slice(&w.to_be_bytes());
            v.extend_from_slice(&w.to_be_bytes());
            v
        };
        fs::write(cache.join("vault").join("7-pic.png"), head(1024)).unwrap();
        fs::write(cache.join("vault").join("8-pic.png"), head(256)).unwrap();
        fs::write(cache.join("vault").join("9.png"), head(1024)).unwrap(); // (an older launcher's name: never taken)
        fs::write(state.join("vault-maps.json"), r#"{"Big_Map.v0002":{"id":7},"Small_Map":{"id":8},"Old_Map":{"id":9},"Gone":{"id":10}}"#).unwrap();
        let got = vault_pictures(&cache);
        assert_eq!(got.len(), 1);
        assert!(got.contains_key("big_map.v0002"));
        let _ = fs::remove_dir_all(&root);
    }

    fn facts_of(armies: &[&str], markers: &[&str]) -> Facts {
        let a: String = armies.iter().map(|n| format!("['{}'] = {{ personality = '', }},", n)).collect();
        let m: String = markers.iter().map(|n| format!("['{}'] = {{ ['type'] = STRING('Blank Marker'), }},", n)).collect();
        save_facts(&format!("Scenario = {{ Armies = {{ {} }}, MasterChain = {{ Markers = {{ {} }} }} }}", a, m), "x = 1\ny = 2\n")
    }

    // (pg-launcher, 0.23.3) The type of a map from its save: an extra army named like a wave army, or wave marker names, make it survival-like;
    // the maps the project knows have their sub-type by name; a numbered army, a neutral one and decoration are no sign
    #[test]
    fn the_kind_of_a_map() {
        let plain = facts_of(&["ARMY_1", "ARMY_2", "NEUTRAL_CIVILIAN", "Wreckages", "RECLAIM"], &["Defensive Point 01", "Naval Defensive Point 02"]);
        assert_eq!(plain.extra_armies, vec!["Wreckages", "RECLAIM"]);
        assert_eq!(kind_of("some_big_map", "Some Big Map", &plain), "standard");
        // an unknown survival map: an extra enemy army and wave markers
        let surv = facts_of(&["ARMY_1", "ARMY_2", "ARMY_SURVIVAL_ENEMY", "ARMY_SURVIVAL_ALLY"], &["SURVIVAL_SPAWN_1", "SURVIVAL_SPAWN_2", "SURVIVAL_SPAWN_3"]);
        assert_eq!(surv.wave_markers, 3);
        assert_eq!(kind_of("new_wave_map", "New wave map", &surv), "survival");
        // the signs alone: markers with no extra army, an extra army with no markers
        assert_eq!(kind_of("x", "X", &facts_of(&["ARMY_1"], &["RS_SPAWN_1", "RS_SPAWN_2", "RS_SPAWN_3"])), "survival");
        assert_eq!(kind_of("x", "X", &facts_of(&["ARMY_1", "BOSS_ARMY"], &[])), "scripted");
        assert_eq!(kind_of("x", "X", &facts_of(&["ARMY_1", "HOSTILEPLATOONS"], &[])), "scripted");
        // a two-marker map is not a wave map; "BOTTOM" is no BOT
        assert_eq!(kind_of("x", "X", &facts_of(&["ARMY_1"], &["SURVIVAL_SPAWN_1", "SURVIVAL_SPAWN_2"])), "standard");
        let versus = facts_of(&["ARMY_BOTTOM_LEFT", "ARMY_TOP_LEFT"], &[]);
        assert_eq!(kind_of("a_versus_map", "A versus map", &versus), "versus");
        assert!(!wave_army("ARMY_BOTTOM_LEFT") && wave_army("ARMY_BOT_1") && wave_army("ARMY_EMENY_BASE") && !wave_army("ARMY_9") && !wave_army("Objective"));
        // tower defence: its own markers
        let tower = facts_of(&["ARMY_1", "ARMY_SURVIVAL_ENEMY"], &["LAND_SPAWN_1", "LAND_SPAWN_2", "AIRBOSS_SPAWN_1", "DEFENSE_SPAWN"]);
        assert_eq!(kind_of("new_td", "New TD", &tower), "tower");
        // the known maps: by name, with or without a version, whatever the save says
        assert_eq!(kind_of("survival_horde_ee", "Survival Horde EE", &plain), "survival");
        assert_eq!(kind_of("Supreme_Tower_Defence", "x", &plain), "tower");
        assert_eq!(kind_of("rainmakers_survival", "x", &plain), "scripted");
        assert_eq!(kind_of("Pool_of_Entropy", "x", &facts_of(&["ARMY_1", "NEUTRAL_CIVILIAN", "ARMY_ENEMY_X"], &[])), "standard", "decoration scripts play as normal maps");
    }

    #[test]
    fn the_options_file_of_a_scenario() {
        let dir = std::env::temp_dir().join(format!("sc64-optfile-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        assert!(options_file(&dir, "m_scenario.lua").is_none());
        fs::write(dir.join("Rainmakers_survival_options.lua"), "options = {}").unwrap();
        assert_eq!(options_file(&dir, "rainmakers_survival_scenario.lua").unwrap().file_name().unwrap(), "Rainmakers_survival_options.lua", "any case; the only one is taken");
        fs::write(dir.join("other_options.lua"), "options = {}").unwrap();
        assert_eq!(options_file(&dir, "rainmakers_survival_scenario.lua").unwrap().file_name().unwrap(), "Rainmakers_survival_options.lua", "the scenario's own name first");
        assert!(options_file(&dir, "nothing_scenario.lua").is_none(), "two and none named for it: none");
        let _ = fs::remove_dir_all(&dir);
    }

    // The 25 maps the design counted (scratch copies of the vault's zips), when this PC has them: 11 survival-like, none of the 14 others
    #[test]
    fn the_vault_maps_are_told_apart() {
        let root = Path::new(r"D:\sc64-build\modes1\maps");
        if !root.is_dir() {
            return;
        }
        fn scenarios(p: &Path, out: &mut Vec<PathBuf>) {
            for e in fs::read_dir(p).into_iter().flatten().flatten() {
                if e.path().is_dir() {
                    scenarios(&e.path(), out);
                } else if e.file_name().to_string_lossy().to_ascii_lowercase().ends_with("_scenario.lua") {
                    out.push(e.path());
                }
            }
        }
        let mut list = Vec::new();
        scenarios(root, &mut list);
        let p = Patterns::new();
        let (mut survival_like, mut by_signs) = (0, 0);
        for s in &list {
            let info = scenario_info(&p, s).unwrap();
            let folder = s.parent().unwrap().file_name().unwrap().to_string_lossy().into_owned();
            let base = unversioned(&folder).to_ascii_lowercase();
            let kind = info["kind"].as_str().unwrap();
            let want = KNOWN_KINDS.iter().find(|(n, _)| *n == base).map(|(_, k)| *k).unwrap_or("standard");
            assert_eq!(kind, want, "{}", folder);
            if kind != "standard" {
                survival_like += 1;
            }
            // the signs alone (no table of known names) on the survival-like ones, and on the others
            let facts = save_facts(&p_text(&s.with_file_name(format!("{}_save.lua", s.file_name().unwrap().to_string_lossy().trim_end_matches("_scenario.lua")))), "");
            let by_name = kind_of("unknown_map", "Unknown", &facts);
            if kind == "standard" || base == "pool_of_entropy" || base == "battle_of_the_craters" || base == "distortion" {
                if kind == "standard" && !matches!(base.as_str(), "pool_of_entropy" | "battle_of_the_craters" | "distortion") {
                    assert_eq!(by_name, "standard", "no false hit on {}", folder);
                }
            } else if by_name != "standard" {
                by_signs += 1;
            }
        }
        assert_eq!(list.len(), 25, "25 maps");
        assert_eq!(survival_like, 11, "11 survival-like maps");
        assert!(by_signs >= 10, "the signs alone told {} of the 11 apart", by_signs);
    }

    fn p_text(p: &Path) -> String {
        fs::read(p).map(|b| b.iter().map(|&x| x as char).collect()).unwrap_or_default()
    }

    // (vault5) The playable area a script hands to SetPlayableArea, from the save's Areas
    #[test]
    fn playable_area_of_a_map() {
        let save = "Areas = { ['AREA_1'] = { ['rectangle'] = RECTANGLE( 64, 64, 448, 448 ), }, ['PlayableArea'] = { ['rectangle'] = RECTANGLE( 300, 100, 1748, 924 ), }, ['FULL'] = { ['rectangle'] = RECTANGLE( 0, 0, 512, 512 ), }, }";
        // a quoted name, with options after it
        assert_eq!(playable_area("ScenarioFramework.SetPlayableArea('AREA_1' , false)", save, 512.0, 512.0), Some([64.0, 64.0, 448.0, 448.0]));
        // through AreaToRect, double quotes
        assert_eq!(playable_area("ScenarioFramework.SetPlayableArea(ScenarioUtils.AreaToRect(\"PlayableArea\"), false)", save, 2048.0, 1024.0), Some([300.0, 100.0, 1748.0, 924.0]));
        // a call in a comment is no call: a line comment, a block comment
        assert_eq!(playable_area("-- ScenarioFramework.SetPlayableArea('AREA_1')", save, 512.0, 512.0), None);
        assert_eq!(playable_area("x = 1 --[[ one\nScenarioFramework.SetPlayableArea('AREA_1')\n]] y = 2", save, 512.0, 512.0), None);
        assert_eq!(playable_area("print('--') ScenarioFramework.SetPlayableArea('AREA_1')", save, 512.0, 512.0), Some([64.0, 64.0, 448.0, 448.0]));
        // the whole map, an area not in the save, no call: nothing to crop
        assert_eq!(playable_area("ScenarioFramework.SetPlayableArea('FULL', false)", save, 512.0, 512.0), None);
        assert_eq!(playable_area("ScenarioFramework.SetPlayableArea('NOPE', false)", save, 512.0, 512.0), None);
        assert_eq!(playable_area("OnPopulate = function() end", save, 512.0, 512.0), None);
        // an area larger than the map is held to the map
        assert_eq!(playable_area("ScenarioFramework.SetPlayableArea('PlayableArea')", save, 1024.0, 1024.0), Some([300.0, 100.0, 1024.0, 924.0]));
    }

    // (U2, 2026-12-11) a save's mass points and hydrocarbon vents, for the preview: by their type, a position to a whole unit
    #[test]
    fn resource_markers_of_a_save() {
        let dir = std::env::temp_dir().join(format!("sc64-resources-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let save = dir.join("m_save.lua");
        fs::write(&save, r#"Scenario = { MasterChain = { ['_MASTERCHAIN_'] = { Markers = {
            ['Mass 00'] = { ['color'] = STRING('ff808000'), ['type'] = STRING('Mass'), ['resource'] = BOOLEAN(true), ['position'] = VECTOR3(10.4, 20, 30.6), },
            ["Mass 01"] = { ["type"] = STRING("Mass"), ["position"] = VECTOR3(-5.5, 1, 100) },
            ['Hydro 00'] = { ['type'] = STRING('Hydrocarbon'), ['position'] = VECTOR3(200, 3, 300) },
            ['ARMY_1'] = { ['type'] = STRING('Blank Marker'), ['position'] = VECTOR3(1, 2, 3) },
            ['Land Node 00'] = { ['type'] = STRING('Land Path Node'), ['position'] = VECTOR3(7, 8, 9) },
        } } } }"#).unwrap();
        let p = Patterns::new();
        let (mass, hydro) = p.resources(&save);
        assert_eq!(mass, "10,31 -6,100");
        assert_eq!(hydro, "200,300");
        assert_eq!(p.resources(&dir.join("none_save.lua")), (String::new(), String::new()));
        assert_eq!(p.path_nodes(&save), 1, "the land path node is counted, the mass points and the army marker are not");
        assert_eq!(p.path_nodes(&dir.join("none_save.lua")), 0);
        assert_eq!(p.start_positions(&save).len(), 1, "the armies' markers are read as before");
        let _ = fs::remove_dir_all(&dir);
    }

    // (fixlaunch, 0.23.3) A map with Cyrillic letters in its folder and file names (the scenario written as UTF-8, read byte by
    // byte): its files are found, not "missing", and its name is read whole; a latin-1 scenario is left as it was
    #[test]
    fn cyrillic_map_names_are_whole() {
        let dir = std::env::temp_dir().join(format!("sc64-cyrmap-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let name = "\u{41A}\u{430}\u{440}\u{442}\u{430}_\u{442}\u{435}\u{441}\u{442}";
        let folder = dir.join(format!("{}.v0001", name));
        fs::create_dir_all(&folder).unwrap();
        for f in [format!("{}.scmap", name), format!("{}_save.lua", name), format!("{}_script.lua", name)] {
            fs::write(folder.join(f), "x").unwrap();
        }
        let scenario = format!(
            "ScenarioInfo = {{ name = '{n}', map = '/maps/{n}.v0001/{n}.scmap', save = '/maps/{n}.v0001/{n}_save.lua', script = '/maps/{n}.v0001/{n}_script.lua' }}",
            n = name
        );
        let as_read: String = scenario.as_bytes().iter().map(|&b| b as char).collect();
        assert_ne!(as_read, scenario, "read byte by byte it is not the same text");
        assert!(missing_files(&as_read, &[&dir]).is_empty(), "its three files are found");
        let p = Patterns::new();
        assert_eq!(p.lua_string(&as_read, "name"), name, "its name is whole");
        // a file really missing is still said, with its name whole
        fs::remove_file(folder.join(format!("{}_script.lua", name))).unwrap();
        assert_eq!(missing_files(&as_read, &[&dir]), vec![format!("/maps/{n}.v0001/{n}_script.lua", n = name)]);
        // text that is not UTF-8 (a latin-1 map) stays as it was read
        let old = "caf\u{e9} \u{ff}";
        assert_eq!(utf8_of_latin1(old), old);
        let _ = fs::remove_dir_all(&dir);
    }
}
