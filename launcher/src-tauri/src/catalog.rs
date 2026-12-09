// The map catalog (written 2026-11-28): tools/map_catalog.py's work, in the launcher itself, so a player's PC needs
// no Python. It reads every <map>/<map>_scenario.lua (name, description, type, size, the armies in the FFA team's
// order), the start markers in <map>/<map>_save.lua, and the preview image inside <map>/<map>.scmap, in the game's
// maps folder and then in the player's own (FAF's vault; a folder name in both is the game's map, which is mounted
// first). It writes <cache>/maps-data.js (window.MAP_CATALOG = [...], as the script does, so the browser version still
// reads it) and <cache>/maps/<map>.png. The game's folder is only read; the cache is the player's own, never shipped.
// The same patterns as the script, so both give the same catalog (the test `catalog_matches_python`).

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

struct Patterns {
    loc: Regex,
    ffa: Regex,
    quoted: Regex,
    army: Regex,
    marker: Regex,
    position: Regex,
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
    let positions = p.start_positions(&path.parent()?.join(save_name));
    let spots: Vec<Value> = armies
        .iter()
        .map(|a| match positions.get(a) {
            Some((x, z)) => json!({ "army": a, "x": round1(*x), "z": round1(*z) }),
            None => json!({ "army": a }),
        })
        .collect();
    Some(json!({
        "name": p.lua_string(&text, "name"),
        "description": p.lua_string(&text, "description"),
        "type": p.lua_string(&text, "type"),
        "size": size.map(|(w, h)| json!([w, h])).unwrap_or(Value::Null),
        "players": armies.len(),
        "spots": spots,
    }))
}

// The catalog made: (maps, the player's, with previews)
pub fn build(game_maps: &Path, player_maps: Option<&Path>, cache: &Path) -> Result<(usize, usize, usize), String> {
    let previews = cache.join("maps");
    fs::create_dir_all(&previews).map_err(|e| format!("Could not make {}: {}", previews.display(), e))?;
    let p = Patterns::new();
    let mut sources = vec![(game_maps.to_path_buf(), "game")];
    if let Some(d) = player_maps.filter(|d| d.is_dir()) {
        sources.push((d.to_path_buf(), "yours"));
    }
    if !game_maps.is_dir() {
        return Err(format!("No maps folder at {}", game_maps.display()));
    }
    let mut seen = std::collections::HashSet::new();
    let mut catalog = Vec::new();
    for (base, source) in sources {
        let mut folders: Vec<String> = fs::read_dir(&base).into_iter().flatten().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        folders.sort();
        for folder in folders {
            if seen.contains(&folder.to_lowercase()) {
                continue; // (the game's own map first: it is mounted first)
            }
            let scen = base.join(&folder).join(format!("{}_scenario.lua", folder));
            if !scen.is_file() {
                continue;
            }
            seen.insert(folder.to_lowercase());
            let Some(mut entry) = scenario_info(&p, &scen) else { continue };
            let kind = entry["type"].as_str().unwrap_or("").to_lowercase();
            if !kind.is_empty() && kind != "skirmish" {
                continue;
            }
            let mut preview = Value::Null;
            let scmap = base.join(&folder).join(format!("{}.scmap", folder));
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
    let yours = catalog.iter().filter(|e| e["source"] == "yours").count();
    let with_preview = catalog.iter().filter(|e| !e["preview"].is_null()).count();
    Ok((catalog.len(), yours, with_preview))
}
