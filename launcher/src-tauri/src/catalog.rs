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
use std::path::Path;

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
            size: Regex::new(r"\bsize\s*=\s*\{\s*(\d+)\s*,\s*(\d+)\s*\}").unwrap(),
        }
    }

    fn lua_string(&self, text: &str, key: &str) -> String {
        let re = Regex::new(&format!(r#"\b{}\s*=\s*("(?:[^"\\]|\\.)*"|'(?:[^'\\]|\\.)*')"#, regex::escape(key))).unwrap();
        match re.captures(text) {
            Some(c) => {
                let s = &c[1];
                self.loc.replace_all(&s[1..s.len() - 1], "").replace("\\n", " ").trim().to_string()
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
    });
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
    build_all(game_maps, player_maps, None, cache)
}

// [mapgen] (launcher 0.19.0, 2026-12-11) The catalog with the generated maps' own folder as a third source
// (mapgen.rs: <project>/maps-generated, mounted at /maps after the player's). A generated map (its folder a generator's
// name), wherever it is, is "source": "generated", with "generated": its name's facts (version, spawns, size, teams,
// type), a short "name" of its own in place of the long one (the folder keeps that), and "hidden": true when its
// scenario hides the starts and resources from the preview (blind and unexplored maps).
pub fn build_all(game_maps: &Path, player_maps: Option<&Path>, generated: Option<&Path>, cache: &Path) -> Result<Built, String> {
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
    let bases: Vec<&Path> = std::iter::once(game_maps).chain(player_maps).chain(generated).collect();
    for (base, source) in sources {
        let mut folders: Vec<String> = fs::read_dir(&base).into_iter().flatten().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        folders.sort();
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
            if let Some(png) = scmap_preview(&scmap).and_then(|d| dds_to_png(&d)) {
                if fs::write(previews.join(format!("{}.png", folder)), png).is_ok() {
                    preview = json!(format!("maps/{}.png", folder));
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

#[cfg(test)]
mod tests {
    use super::*;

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
        assert_eq!(p.start_positions(&save).len(), 1, "the armies' markers are read as before");
        let _ = fs::remove_dir_all(&dir);
    }
}
