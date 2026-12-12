// The factions' logos for the faction buttons (launcher 0.16.3, 2026-12-08; a player's suggestion:
// "represent the factions using logos instead of letters"). They come from the player's own game, the way the map
// previews do: gamedata/textures.scd (a zip) holds textures/ui/common/faction_icon-lg/<faction>_ico.dds, 60x60 DXT5
// with the shape in its alpha, made here into <cache>/factions/<faction>.png once. The game's folder is only read and
// nothing of the game is shipped. Random has no logo in the game: the page draws a symbol of our own.

use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

pub const FACTIONS: [&str; 4] = ["uef", "aeon", "cybran", "seraphim"];

pub(crate) fn le16(b: &[u8], o: usize) -> usize {
    u16::from_le_bytes([b[o], b[o + 1]]) as usize
}
pub(crate) fn le32(b: &[u8], o: usize) -> usize {
    u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]) as usize
}

/// The entries of a zip named in `wanted` (lower case, `/`), each with its bytes; the ones not found are left out.
/// Only small entries (under 4 MB) and only stored or deflated ones are read.
fn zip_read(path: &Path, wanted: &[String]) -> Result<Vec<(String, Vec<u8>)>, String> {
    zip_read_if(path, |name| wanted.iter().any(|w| w == name))
}

/// The entries of a zip whose name (lower case, `/`) `keep` takes, each with its bytes (the Unit Manager's units,
/// units.rs, and the logos above). Only small entries (under 4 MB) and only stored or deflated ones are read.
pub(crate) fn zip_read_if(path: &Path, keep: impl Fn(&str) -> bool) -> Result<Vec<(String, Vec<u8>)>, String> {
    let io = |e: std::io::Error| format!("{}: {}", path.display(), e);
    let mut f = fs::File::open(path).map_err(io)?;
    let len = f.seek(SeekFrom::End(0)).map_err(io)?;
    let tail_len = len.min(22 + 65_535) as usize;
    let mut tail = vec![0u8; tail_len];
    f.seek(SeekFrom::Start(len - tail_len as u64)).map_err(io)?;
    f.read_exact(&mut tail).map_err(io)?;
    let eocd = (0..=tail_len.saturating_sub(22)).rev().find(|&i| tail[i..i + 4] == [0x50, 0x4b, 0x05, 0x06]).ok_or("not a zip")?;
    let (count, cd_size, cd_at) = (le16(&tail, eocd + 10), le32(&tail, eocd + 12), le32(&tail, eocd + 16));
    if cd_size > 64 << 20 || cd_at as u64 + cd_size as u64 > len {
        return Err("the zip's directory doesn't fit".into());
    }
    let mut cd = vec![0u8; cd_size];
    f.seek(SeekFrom::Start(cd_at as u64)).map_err(io)?;
    f.read_exact(&mut cd).map_err(io)?;
    let mut out = Vec::new();
    let mut p = 0;
    for _ in 0..count {
        if p + 46 > cd.len() || cd[p..p + 4] != [0x50, 0x4b, 0x01, 0x02] {
            break;
        }
        let (method, packed, size) = (le16(&cd, p + 10), le32(&cd, p + 20), le32(&cd, p + 24));
        let (name_len, extra_len, note_len, at) = (le16(&cd, p + 28), le16(&cd, p + 30), le16(&cd, p + 32), le32(&cd, p + 42));
        let Some(raw_name) = cd.get(p + 46..p + 46 + name_len) else { break };
        let name = String::from_utf8_lossy(raw_name).replace('\\', "/").to_ascii_lowercase();
        p += 46 + name_len + extra_len + note_len;
        if !keep(&name) || packed > 4 << 20 || size > 4 << 20 {
            continue;
        }
        let mut head = [0u8; 30];
        f.seek(SeekFrom::Start(at as u64)).map_err(io)?;
        f.read_exact(&mut head).map_err(io)?;
        if head[..4] != [0x50, 0x4b, 0x03, 0x04] {
            continue;
        }
        f.seek(SeekFrom::Start(at as u64 + 30 + le16(&head, 26) as u64 + le16(&head, 28) as u64)).map_err(io)?;
        let mut data = vec![0u8; packed];
        f.read_exact(&mut data).map_err(io)?;
        let bytes = match method {
            0 => data,
            8 => match miniz_oxide::inflate::decompress_to_vec_with_limit(&data, 4 << 20) {
                Ok(b) => b,
                Err(_) => continue,
            },
            _ => continue,
        };
        out.push((name, bytes));
    }
    Ok(out)
}

/// A DXT5 DDS's first image as RGBA, with its alpha (the logos' shapes); None for anything else.
pub(crate) fn dxt5_rgba(dds: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    if dds.len() < 128 || &dds[..4] != b"DDS " || &dds[84..88] != b"DXT5" {
        return None;
    }
    let (h, w) = (le32(dds, 12), le32(dds, 16));
    if w == 0 || h == 0 || w > 1024 || h > 1024 {
        return None;
    }
    let (bw, bh) = ((w + 3) / 4, (h + 3) / 4);
    let data = dds.get(128..128 + bw * bh * 16)?;
    let rgb = |c: usize| [((c >> 11) & 31) * 255 / 31, ((c >> 5) & 63) * 255 / 63, (c & 31) * 255 / 31];
    let mut out = vec![0u8; w * h * 4];
    for by in 0..bh {
        for bx in 0..bw {
            let b = &data[(by * bw + bx) * 16..][..16];
            let (a0, a1) = (b[0] as usize, b[1] as usize);
            let mut alpha = [a0, a1, 0, 0, 0, 0, 0, 255];
            if a0 > a1 {
                for i in 0..6 {
                    alpha[i + 2] = ((6 - i) * a0 + (i + 1) * a1) / 7;
                }
            } else {
                for i in 0..4 {
                    alpha[i + 2] = ((4 - i) * a0 + (i + 1) * a1) / 5;
                }
                alpha[6] = 0;
            }
            let abits = b[2..8].iter().rev().fold(0u64, |acc, &x| (acc << 8) | x as u64);
            let (p0, p1) = (rgb(le16(b, 8)), rgb(le16(b, 10)));
            let mix = |x: usize, y: usize| [(x * p0[0] + y * p1[0]) / 3, (x * p0[1] + y * p1[1]) / 3, (x * p0[2] + y * p1[2]) / 3];
            let colours = [p0, p1, mix(2, 1), mix(1, 2)];
            let idx = le32(b, 12);
            for i in 0..16 {
                let (x, y) = (bx * 4 + i % 4, by * 4 + i / 4);
                if x < w && y < h {
                    let c = colours[(idx >> (2 * i)) & 3];
                    let o = (y * w + x) * 4;
                    out[o..o + 4].copy_from_slice(&[c[0] as u8, c[1] as u8, c[2] as u8, alpha[((abits >> (3 * i)) & 7) as usize] as u8]);
                }
            }
        }
    }
    Some((w as u32, h as u32, out))
}

/// The logos into <cache>/factions (made once; again only while one is missing): how many are there now.
pub fn make(game: &Path, cache: &Path) -> Result<usize, String> {
    let dir = cache.join("factions");
    let have = |k: &str| dir.join(format!("{}.png", k)).is_file();
    if FACTIONS.iter().all(|k| have(k)) {
        return Ok(FACTIONS.len());
    }
    let names: Vec<String> = FACTIONS.iter().map(|k| format!("textures/ui/common/faction_icon-lg/{}_ico.dds", k)).collect();
    let got = zip_read(&game.join("gamedata").join("textures.scd"), &names)?;
    fs::create_dir_all(&dir).map_err(|e| format!("{}: {}", dir.display(), e))?;
    for (name, bytes) in got {
        let Some(key) = FACTIONS.iter().find(|k| name.ends_with(&format!("/{}_ico.dds", k))) else { continue };
        if let Some((w, h, rgba)) = dxt5_rgba(&bytes) {
            fs::write(dir.join(format!("{}.png", key)), crate::catalog::png(w, h, &rgba)).map_err(|e| e.to_string())?;
        }
    }
    Ok(FACTIONS.iter().filter(|k| have(k)).count())
}

#[cfg(test)]
mod tests {
    use super::*;

    // One 4x4 block: colour 0 pure red, alpha 0 = 255 and alpha 1 = 0, every pixel index 0 but the last (alpha 1, colour 1)
    #[test]
    fn dxt5_block() {
        let mut dds = vec![0u8; 128 + 16];
        dds[..4].copy_from_slice(b"DDS ");
        dds[12] = 4;
        dds[16] = 4;
        dds[84..88].copy_from_slice(b"DXT5");
        let b = &mut dds[128..];
        b[0] = 255;
        b[1] = 0;
        // alpha indices: pixel 15 gets index 1 (bits 45-47)
        let abits: u64 = 1 << 45;
        for i in 0..6 {
            b[2 + i] = (abits >> (8 * i)) as u8;
        }
        b[8..10].copy_from_slice(&0xF800u16.to_le_bytes()); // red
        b[10..12].copy_from_slice(&0x001Fu16.to_le_bytes()); // blue
        b[12..16].copy_from_slice(&(1u32 << 30).to_le_bytes()); // pixel 15: colour 1
        let (w, h, px) = dxt5_rgba(&dds).unwrap();
        assert_eq!((w, h), (4, 4));
        assert_eq!(&px[..4], &[255, 0, 0, 255]);
        assert_eq!(&px[60..64], &[0, 0, 255, 0]);
    }

    // The player's own game, when this PC has it: the four logos made, each a 60x60 PNG
    #[test]
    fn logos_from_the_game() {
        let Some((game, _)) = crate::find_game(None) else { return };
        let cache = std::env::temp_dir().join(format!("sc64-factions-{}", std::process::id()));
        let _ = fs::remove_dir_all(&cache);
        assert_eq!(make(&game, &cache).unwrap(), 4);
        for k in FACTIONS {
            let png = fs::read(cache.join("factions").join(format!("{}.png", k))).unwrap();
            assert!(png.starts_with(b"\x89PNG"), "{}", k);
            assert_eq!(u32::from_be_bytes([png[16], png[17], png[18], png[19]]), 60, "{}", k);
        }
        let _ = fs::remove_dir_all(&cache);
    }
}
