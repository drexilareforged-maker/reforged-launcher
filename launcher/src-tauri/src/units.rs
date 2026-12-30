// The Unit Manager's units (U4, launcher 0.19, 2026-12-11; the clean-room notes' F-ui-137): every unit and structure
// a player can build, for the per-unit grid of the Unit Manager (Skirmish and online lobbies). They come from the
// player's own game, the way the map previews and the faction logos do: gamedata/units.scd's blueprints
// (units/<id>/<id>_unit.bp) give each unit's name, description, faction, tech level and kind, and gamedata/textures.scd
// its build icon (textures/ui/common/icons/units/<id>_icon.dds, made into <cache>/units/<id>.png once). The sim mods
// named (their folders in the player's mods folder) add their own units the same way, marked with the mod's name.
// The game's folder and the mods are only read; nothing of the game is shipped.
//
// A unit is in the grid when a player can build it: a BUILTBY... or TRANSPORTBUILTBY... category, or an upgrade
// (General.UpgradesFrom); never a civilian, campaign (OPERATION) or insignificant one. Reforged's own units (made by
// the game at run time) are the page's list (data.js), with the icon of the unit they are made from.

use serde_json::{json, Value};
use std::collections::HashSet;
use std::fs;
use std::path::Path;

/// One unit of the grid from its blueprint's text, or None when no player can build it.
pub fn parse_bp(id: &str, text: &str) -> Option<Value> {
    let text = &no_comments(text);
    let cats = categories(text);
    let has = |c: &str| cats.iter().any(|x| x == c);
    if has("CIVILIAN") || has("OPERATION") || has("INSIGNIFICANTUNIT") {
        return None;
    }
    let from = field(text, "UpgradesFrom").unwrap_or_default();
    let built = cats.iter().any(|c| c.starts_with("BUILTBY") || c.starts_with("TRANSPORTBUILTBY"));
    if !built && (from.is_empty() || from.eq_ignore_ascii_case("none")) {
        return None;
    }
    let faction = ["UEF", "AEON", "CYBRAN", "SERAPHIM"].iter().find(|f| has(f)).map(|f| f.to_ascii_lowercase()).unwrap_or_else(|| "other".into());
    let tech = if has("EXPERIMENTAL") { 4 } else if has("TECH3") { 3 } else if has("TECH2") { 2 } else if has("TECH1") { 1 } else { 0 };
    let kind = if has("STRUCTURE") { "base" } else if has("AIR") { "air" } else if has("NAVAL") { "naval" } else { "land" };
    Some(json!({
        "id": id.to_ascii_lowercase(), "name": field(text, "UnitName").unwrap_or_default(),
        "desc": field(text, "Description").unwrap_or_default(), "faction": faction, "tech": tech, "kind": kind,
    }))
}

/// (TODO 273) The text without its comments: each line cut at a # or -- that is outside quotes, and --[[ ... ]] left out over
/// its lines (as in Lua 5.0, a [[ inside it needs its own ]]). The game's three quantum gate beacons have their BUILTBY category
/// in a comment: they can't be built, and stood in the grid. The mods' units are read with this too
fn no_comments(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut deep = 0;  // (inside --[[: how many ]] are still to come)
    for line in text.lines() {
        let b = line.as_bytes();
        let (mut quote, mut from, mut i) = (0u8, 0, 0);  // (from: where the part not yet copied starts)
        while i < b.len() {
            let two = &b[i..(i + 2).min(b.len())];
            if deep > 0 {
                match two {
                    b"[[" => deep += 1,
                    b"]]" => deep -= 1,
                    _ => {
                        i += 1;
                        continue;
                    }
                }
                i += 2;
                from = i;
            } else if quote != 0 {
                quote = if b[i] == quote { 0 } else { quote };
                i += if b[i] == b'\\' { 2 } else { 1 };
            } else if b[i] == b'#' || two == b"--" {
                out.push_str(&line[from..i]);
                from = b.len();
                if !b[i..].starts_with(b"--[[") {
                    break;
                }
                deep = 1;
                i += 4;
            } else {
                quote = if b[i] == b'\'' || b[i] == b'"' { b[i] } else { 0 };
                i += 1;
            }
        }
        if deep == 0 {
            out.push_str(&line[from..]);
        }
        out.push('\n');
    }
    out
}

/// The blueprint's own category list (the outermost Categories = { ... }), upper case.
fn categories(text: &str) -> Vec<String> {
    let re = regex::Regex::new(r"(?m)^([ \t]*)Categories\s*=\s*\{([^}]*)\}").unwrap();
    let Some(c) = re.captures_iter(text).min_by_key(|c| c[1].len()) else { return Vec::new() };
    let item = regex::Regex::new(r#"'([^']*)'|"([^"]*)""#).unwrap();
    item.captures_iter(&c[2]).filter_map(|m| m.get(1).or(m.get(2))).map(|m| m.as_str().trim().to_ascii_uppercase()).collect()
}

/// A text field (the outermost one of that name), its <LOC ...> tag left out.
fn field(text: &str, name: &str) -> Option<String> {
    let re = regex::Regex::new(&format!(r#"(?m)^([ \t]*){}\s*=\s*(?:'([^']*)'|"([^"]*)")"#, regex::escape(name))).unwrap();
    let c = re.captures_iter(text).min_by_key(|c| c[1].len())?;
    let v = c.get(2).or(c.get(3))?.as_str();
    let v = if v.starts_with("<LOC") { v.split_once('>').map(|x| x.1).unwrap_or("") } else { v };
    Some(v.trim().chars().take(80).collect())
}

/// A build icon (a DDS: DXT1, DXT5, or 32-bit uncompressed) as RGBA; None for anything else.
fn dds_rgba(dds: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    use crate::factions::{le16, le32};
    if dds.len() < 128 || &dds[..4] != b"DDS " {
        return None;
    }
    if &dds[84..88] == b"DXT5" {
        return crate::factions::dxt5_rgba(dds);
    }
    let (h, w) = (le32(dds, 12), le32(dds, 16));
    if w == 0 || h == 0 || w > 1024 || h > 1024 {
        return None;
    }
    let mut out = vec![0u8; w * h * 4];
    if &dds[84..88] == b"DXT1" {
        let (bw, bh) = ((w + 3) / 4, (h + 3) / 4);
        let data = dds.get(128..128 + bw * bh * 8)?;
        let rgb = |c: usize| [((c >> 11) & 31) * 255 / 31, ((c >> 5) & 63) * 255 / 63, (c & 31) * 255 / 31];
        for by in 0..bh {
            for bx in 0..bw {
                let b = &data[(by * bw + bx) * 8..][..8];
                let (c0, c1) = (le16(b, 0), le16(b, 2));
                let (p0, p1) = (rgb(c0), rgb(c1));
                let mix = |x: usize, y: usize, d: usize| [(x * p0[0] + y * p1[0]) / d, (x * p0[1] + y * p1[1]) / d, (x * p0[2] + y * p1[2]) / d];
                let colours: [([usize; 3], u8); 4] = if c0 > c1 {
                    [(p0, 255), (p1, 255), (mix(2, 1, 3), 255), (mix(1, 2, 3), 255)]
                } else {
                    [(p0, 255), (p1, 255), (mix(1, 1, 2), 255), ([0, 0, 0], 0)]
                };
                let idx = le32(b, 4);
                for i in 0..16 {
                    let (x, y) = (bx * 4 + i % 4, by * 4 + i / 4);
                    if x < w && y < h {
                        let (c, a) = colours[(idx >> (2 * i)) & 3];
                        let o = (y * w + x) * 4;
                        out[o..o + 4].copy_from_slice(&[c[0] as u8, c[1] as u8, c[2] as u8, a]);
                    }
                }
            }
        }
        return Some((w as u32, h as u32, out));
    }
    // (uncompressed: the pixel format's RGB flag and 32 bits a pixel, its masks the usual A8R8G8B8 or A8B8G8R8)
    if le32(dds, 80) & 0x40 == 0 || le32(dds, 88) != 32 {
        return None;
    }
    let data = dds.get(128..128 + w * h * 4)?;
    let red_low = le32(dds, 92) == 0xff;
    for (i, px) in data.chunks_exact(4).enumerate() {
        let (r, b) = if red_low { (px[0], px[2]) } else { (px[2], px[0]) };
        out[i * 4..i * 4 + 4].copy_from_slice(&[r, px[1], b, if le32(dds, 104) == 0 { 255 } else { px[3] }]);
    }
    Some((w as u32, h as u32, out))
}

/// The unit id of a blueprint's path (units/<id>/<id>_unit.bp, lower case), or None.
fn bp_id(name: &str) -> Option<String> {
    let parts: Vec<&str> = name.split('/').collect();
    if parts.len() != 3 || parts[0] != "units" {
        return None;
    }
    let id = parts[2].strip_suffix("_unit.bp")?;
    (id == parts[1] && !id.is_empty() && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')).then(|| id.to_string())
}

/// The game's units (cached in <cache>/units/catalog.json while units.scd stays the same) and their icons.
pub fn game_units(game: &Path, cache: &Path) -> Result<Vec<Value>, String> {
    let scd = game.join("gamedata").join("units.scd");
    let meta = fs::metadata(&scd).map_err(|e| format!("{}: {}", scd.display(), e))?;
    // (TODO 273: "2": how the units are read; another number makes the kept list anew after a launcher's update)
    let stamp = format!("2-{}-{:?}", meta.len(), meta.modified().ok());
    let dir = cache.join("units");
    let saved = dir.join("catalog.json");
    if let Some(v) = fs::read(&saved).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok()) {
        if v["stamp"] == json!(stamp) {
            if let Some(list) = v["units"].as_array() {
                return Ok(list.clone());
            }
        }
    }
    let mut units: Vec<Value> = Vec::new();
    for (name, bytes) in crate::factions::zip_read_if(&scd, |n| bp_id(n).is_some())? {
        let Some(id) = bp_id(&name) else { continue };
        if let Some(u) = parse_bp(&id, &String::from_utf8_lossy(&bytes)) {
            units.push(u);
        }
    }
    units.sort_by(|a, b| a["id"].as_str().cmp(&b["id"].as_str()));
    fs::create_dir_all(&dir).map_err(|e| format!("{}: {}", dir.display(), e))?;
    // (the icons: the ones missing now, from textures.scd in one pass)
    icons(game, &dir, units.iter().filter_map(|u| u["id"].as_str()));
    let _ = fs::write(&saved, serde_json::to_vec(&json!({ "stamp": stamp, "units": units })).unwrap_or_default());
    Ok(units)
}

/// The game's build icons of these units into <dir>/<id>.png, the ones not there yet (from textures.scd, in one pass)
pub fn icons<'a>(game: &Path, dir: &Path, ids: impl Iterator<Item = &'a str>) {
    let want: HashSet<String> =
        ids.filter(|id| !dir.join(format!("{}.png", id)).is_file()).map(|id| format!("textures/ui/common/icons/units/{}_icon.dds", id)).collect();
    if want.is_empty() || fs::create_dir_all(dir).is_err() {
        return;
    }
    let tex = game.join("gamedata").join("textures.scd");
    for (name, bytes) in crate::factions::zip_read_if(&tex, |n| want.contains(n)).unwrap_or_default() {
        let Some(id) = name.rsplit('/').next().and_then(|f| f.strip_suffix("_icon.dds")) else { continue };
        if let Some((w, h, rgba)) = dds_rgba(&bytes) {
            let _ = fs::write(dir.join(format!("{}.png", id)), crate::catalog::png(w, h, &rgba));
        }
    }
}

/// A sim mod's own units (its folder's units/<id>/<id>_unit.bp), the ids the game has left out (a mod's blueprint of a
/// game unit changes that unit, it is no new one); each icon (the mod's textures/ui/common/icons/units/<id>_icon.dds,
/// or units/<id>/<id>_icon.dds) into <cache>/units/<id>.png when missing.
pub fn mod_units(folder: &Path, mod_name: &str, game_ids: &HashSet<String>, cache: &Path) -> Vec<Value> {
    let mut out = Vec::new();
    let Ok(read) = fs::read_dir(folder.join("units")) else { return out };
    let dir = cache.join("units");
    for e in read.flatten().take(2000) {
        let id = e.file_name().to_string_lossy().to_ascii_lowercase();
        if game_ids.contains(&id) || bp_id(&format!("units/{}/{}_unit.bp", id, id)).is_none() {
            continue;
        }
        let Some(bp) = fs::read_dir(e.path()).into_iter().flatten().flatten().map(|f| f.path()).find(|p| {
            p.file_name().map(|n| n.to_string_lossy().to_ascii_lowercase() == format!("{}_unit.bp", id)).unwrap_or(false)
        }) else {
            continue;
        };
        let Ok(bytes) = fs::read(&bp) else { continue };
        let Some(mut u) = parse_bp(&id, &String::from_utf8_lossy(&bytes)) else { continue };
        u["mod"] = json!(mod_name);
        let png = dir.join(format!("{}.png", id));
        if !png.is_file() {
            let icon = [folder.join("textures/ui/common/icons/units").join(format!("{}_icon.dds", id)), e.path().join(format!("{}_icon.dds", id))]
                .into_iter()
                .find(|p| p.is_file());
            if let Some((w, h, rgba)) = icon.and_then(|p| fs::read(p).ok()).and_then(|b| dds_rgba(&b)) {
                let _ = fs::create_dir_all(&dir);
                let _ = fs::write(&png, crate::catalog::png(w, h, &rgba));
            }
        }
        out.push(u);
    }
    out.sort_by(|a, b| a["id"].as_str().cmp(&b["id"].as_str()));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const TANK: &str = "UnitBlueprint {\n    Categories = {\n        'PRODUCTSC1',\n        'SELECTABLE',\n        'BUILTBYTIER1FACTORY',\n        'UEF',\n        'MOBILE',\n        'LAND',\n        'TECH1',\n        'DIRECTFIRE',\n    },\n    Description = '<LOC uel0201_desc>Medium Tank',\n    General = {\n        UnitName = '<LOC uel0201_name>MA12 Striker',\n        UpgradesFrom = 'none',\n    },\n    Weapon = {\n        {\n            Description = 'not this one',\n            TargetRestrictDisallow = 'UNTARGETABLE',\n        },\n    },\n}\n";

    #[test]
    fn a_blueprint_read() {
        let u = parse_bp("UEL0201", TANK).unwrap();
        assert_eq!(u["id"], "uel0201");
        assert_eq!(u["name"], "MA12 Striker");
        assert_eq!(u["desc"], "Medium Tank");
        assert_eq!((u["faction"].as_str(), u["tech"].as_i64(), u["kind"].as_str()), (Some("uef"), Some(1), Some("land")));
    }

    #[test]
    fn only_what_a_player_builds() {
        // (no BUILTBY: a commander, not in the grid; an upgrade is)
        let commander = TANK.replace("'BUILTBYTIER1FACTORY',", "'COMMAND',");
        assert!(parse_bp("uel0001", &commander).is_none());
        let upgrade = commander.replace("UpgradesFrom = 'none'", "UpgradesFrom = 'ueb1103'").replace("'LAND',", "'STRUCTURE',").replace("'TECH1',", "'TECH2',");
        let u = parse_bp("ueb1202", &upgrade).unwrap();
        assert_eq!((u["kind"].as_str(), u["tech"].as_i64()), (Some("base"), Some(2)));
        assert!(parse_bp("uec0001", &TANK.replace("'UEF',", "'UEF',\n        'CIVILIAN',")).is_none());
        assert!(parse_bp("uel0201", &TANK.replace("'TECH1',", "'EXPERIMENTAL',")).unwrap()["tech"] == 4);
        assert_eq!(parse_bp("nol0101", &TANK.replace("'UEF',", "'NOMADS',")).unwrap()["faction"], "other");
    }

    // (TODO 273)
    #[test]
    fn what_a_comment_says_does_not_count() {
        for c in ["#'BUILTBYTIER1FACTORY',", "-- 'BUILTBYTIER1FACTORY',", "    # was: \"BUILTBYTIER1FACTORY\", } "] {
            assert!(parse_bp("ueb5103", &TANK.replace("'BUILTBYTIER1FACTORY',", c)).is_none(), "{}", c);
        }
        // one behind a category leaves it, a brace or an apostrophe in it changes nothing, and quotes keep their signs
        let t = TANK.replace("'UEF',", "'UEF', # 'CIVILIAN', it's }\r").replace("MA12 Striker", "MA#12 -- Striker");
        let u = parse_bp("uel0201", &t).unwrap();
        assert_eq!((u["name"].as_str(), u["faction"].as_str(), u["tech"].as_i64()), (Some("MA#12 -- Striker"), Some("uef"), Some(1)));
        assert_eq!(no_comments("a = \"x\\\"#y\" # z\nб = 1 -- я"), "a = \"x\\\"#y\" \nб = 1 \n");
        // a comment over several lines, and what stands before and behind it
        for c in ["--[[ not now:\n        'BUILTBYTIER1FACTORY', it's }\n        ]]", "--[[ a [[ b ]]\r\n'BUILTBYTIER1FACTORY', ]]", "--[['BUILTBYTIER1FACTORY',]]"] {
            let bp = TANK.replace("'BUILTBYTIER1FACTORY',", c);
            assert!(parse_bp("xeb0001", &bp).is_none(), "{}", c);
            assert_eq!(parse_bp("xeb0001", &bp.replace("'UEF',", "'UEF', 'BUILTBYTIER2FACTORY',")).unwrap()["faction"], "uef", "{}", c);
        }
        assert_eq!(no_comments("a --[[ я\nя ]] b --[[c]] d # [[\n'--[[' e\n#--[[ f\ng"), "a \n b  d \n'--[[' e\n\ng\n");
    }

    #[test]
    fn blueprint_paths() {
        assert_eq!(bp_id("units/uel0201/uel0201_unit.bp").as_deref(), Some("uel0201"));
        assert_eq!(bp_id("units/uel0201/uel0202_unit.bp"), None);
        assert_eq!(bp_id("units/uel0201/uel0201_script.lua"), None);
        assert_eq!(bp_id("units/x/y/x_unit.bp"), None);
    }

    // One DXT1 block: colour 0 white, colour 1 black (c0 > c1: four colours), pixel 0 colour 0, pixel 1 colour 1
    #[test]
    fn dxt1_block() {
        let mut dds = vec![0u8; 128 + 8];
        dds[..4].copy_from_slice(b"DDS ");
        dds[12] = 4;
        dds[16] = 4;
        dds[84..88].copy_from_slice(b"DXT1");
        dds[128..130].copy_from_slice(&0xFFFFu16.to_le_bytes());
        dds[130..132].copy_from_slice(&0x0000u16.to_le_bytes());
        dds[132..136].copy_from_slice(&(1u32 << 2).to_le_bytes());
        let (w, h, px) = dds_rgba(&dds).unwrap();
        assert_eq!((w, h), (4, 4));
        assert_eq!(&px[..8], &[255, 255, 255, 255, 0, 0, 0, 255]);
    }

    // The player's own game, when this PC has it: the grid's units and their icons
    #[test]
    fn units_from_the_game() {
        let Some((game, _)) = crate::find_game(None) else { return };
        let cache = std::env::temp_dir().join(format!("sc64-units-{}", std::process::id()));
        let _ = fs::remove_dir_all(&cache);
        let units = game_units(&game, &cache).unwrap();
        assert!(units.len() > 300 && units.len() < 500, "{}", units.len());
        let find = |id: &str| units.iter().find(|u| u["id"] == id).cloned();
        assert_eq!(find("uel0201").unwrap()["faction"], "uef");
        assert_eq!(find("ueb1202").unwrap()["tech"], 2);  // (an upgrade of the T1 extractor)
        assert!(find("uel0001").is_none(), "the commander is never built");
        for id in ["ueb5103", "uab5103", "urb5103"] {
            assert!(find(id).is_none(), "{}: its build category is a comment (TODO 273)", id);
        }
        for f in ["uef", "aeon", "cybran", "seraphim"] {
            assert!(units.iter().filter(|u| u["faction"] == f).count() > 60, "{}", f);
        }
        let icons = units.iter().filter(|u| cache.join("units").join(format!("{}.png", u["id"].as_str().unwrap())).is_file()).count();
        assert!(icons * 10 >= units.len() * 9, "icons {} of {}", icons, units.len());
        // (again: from the saved list)
        assert_eq!(game_units(&game, &cache).unwrap().len(), units.len());
        // (TODO 273: one an earlier launcher kept is made anew)
        let kept = cache.join("units").join("catalog.json");
        let old = fs::read_to_string(&kept).unwrap().replace("\"stamp\":\"2-", "\"stamp\":\"").replace("\"uel0201\"", "\"ueb5103\"");
        fs::write(&kept, old).unwrap();
        assert!(game_units(&game, &cache).unwrap() == units);
        let _ = fs::remove_dir_all(&cache);
    }
}
