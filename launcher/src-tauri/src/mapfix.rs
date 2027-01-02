// [B1] (launcher 0.18.5, 2026-12-11; a player's report on 0.18.4: "Custom maps can't be added. I dropped a community map
// into the folder opened by the launcher, but the map never appeared.") The player's maps folder put in order before the
// map list is made (main.rs make_catalog), the ways a downloaded map lands there wrongly mended where that is certain,
// and said plainly where it is not. Only Reforged's own maps folder is touched (TODO 268, `tidy`), never the game's; nothing is deleted.
// The folder shared with other game clients is only read (`tidy_shared`): a zip there is unpacked into ours.
//   - a .zip dropped in as it is: unpacked, once, into the folder its map's files name (its scenario's `map`
//     path: /maps/<folder>/...), else the folder it holds, else the zip's name; every name in it checked first (no
//     path that leaves the folder, no drive, no link, no device name, at most 5,000 files and 1 GB unpacked), into a
//     folder of its own beside the maps (launcher/cache/map-unpack) and moved in only when whole; the zip is left
//     where it is (the game reads no zip there), remembered in launcher/cache/map-zips.json so it isn't unpacked again
//   - a map one folder too deep (maps\X\X\..., the usual unzip mistake; up to three deep): its folder moved up, when
//     the outer folder holds nothing else and its place is free
//   - a map folder renamed (its files name /maps/F/... but it is called G): renamed back to F, when F is free
// What it can't mend is a problem: { folder, problem, fix } in plain words, shown on the Maps page.
// (fix-launcher2, item 17) A zip is unpacked by this file's own reader (`unzip_exact`), not Windows' tar.exe, which does not
// keep the names of a zip written on a Russian PC: its archivers (WinRAR, 7-Zip, Explorer) write the names of non-ASCII files in
// the OEM code page (cp866) with no flag, and tar.exe reads them as another one, so the folder and every file in it came out
// with other letters and the game found no map in them ("a maps folder full of odd characters"); names with the
// UTF-8 flag failed to unpack at all on a PC whose code page lacks the letters. A name is read as UTF-8 when the zip says
// so or when it is valid UTF-8, else in the PC's OEM code page, as Explorer shows it.
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};

use crate::catalog::{maps_path, scenario_files, scenario_in};

/// A zip's entries at most, and its bytes unpacked at most
const MAX_FILES: usize = 5000;
const MAX_UNPACKED: u64 = 1 << 30;

pub struct Tidy {
    /// What was done, one line each (for the page's message)
    pub notes: Vec<String>,
    /// What wasn't: { folder, problem, fix }
    pub problems: Vec<Value>,
}

fn problem(folder: &str, problem: String, fix: String) -> Value {
    json!({ "folder": folder, "problem": problem, "fix": fix })
}

// One part of a path that Windows keeps as written: not "." or "..", no separator, drive or wildcard, no control
// character, no ending dot or space (Windows drops them), no device name (CON, NUL.txt ...), 1 to 255 characters
fn part_ok(p: &str) -> bool {
    const DEVICES: [&str; 22] = ["CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8", "COM9", "LPT1", "LPT2",
                                 "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9"];
    let stem = p.split('.').next().unwrap_or("").trim().to_ascii_uppercase();
    (1..=255).contains(&p.chars().count())
        && p != "."
        && p != ".."
        && !p.ends_with('.')
        && !p.ends_with(' ')
        && !p.chars().any(|c| c.is_control() || "<>:\"/\\|?*".contains(c))
        && !DEVICES.contains(&stem.as_str())
}

// A name for a folder of the maps folder, as a map's own files may name it: a part Windows keeps, not hidden (no
// leading dot), 1 to 120 characters
pub(crate) fn folder_ok(name: &str) -> bool {
    part_ok(name) && !name.starts_with('.') && name.chars().count() <= 120
}

// A zip entry's name that stays inside the folder it is unpacked into (extras.rs safe_entry, and more): relative, each
// part one Windows keeps as written (a folder's entry ends in "/")
fn entry_ok(name: &str) -> bool {
    let n = name.replace('\\', "/");
    !n.starts_with('/') && n.trim_end_matches('/').split('/').all(part_ok)
}

// One entry of a zip's central directory
pub(crate) struct Cen {
    pub(crate) name: String,
    pub(crate) size: u64,
    pub(crate) csize: u64,
    pub(crate) method: u16,
    pub(crate) flags: u16,
    crc: u32,
    at: u64,
    pub(crate) link: bool,
}

// (fix-launcher2) A zip entry's name: UTF-8 when the zip says so (flag bit 11) or when the bytes are valid UTF-8, else the
// OEM code page `cp` (what a zip made on a Russian PC holds: cp866).
fn zip_name(raw: &[u8], flags: u16, cp: u32) -> String {
    if flags & 0x800 != 0 || std::str::from_utf8(raw).is_ok() {
        return String::from_utf8_lossy(raw).into_owned();
    }
    oem_decode(raw, cp)
}

#[cfg(windows)]
mod winenc {
    #[link(name = "kernel32")]
    extern "system" {
        pub fn GetOEMCP() -> u32;
        pub fn MultiByteToWideChar(cp: u32, flags: u32, s: *const u8, n: i32, out: *mut u16, m: i32) -> i32;
    }
}

/// The PC's OEM code page (866 on a Russian one, 437 on an American one)
fn oem_codepage() -> u32 {
    #[cfg(windows)]
    return unsafe { winenc::GetOEMCP() };
    #[cfg(not(windows))]
    437
}

fn oem_decode(raw: &[u8], cp: u32) -> String {
    #[cfg(windows)]
    unsafe {
        let n = winenc::MultiByteToWideChar(cp, 0, raw.as_ptr(), raw.len() as i32, std::ptr::null_mut(), 0);
        if n > 0 {
            let mut w = vec![0u16; n as usize];
            if winenc::MultiByteToWideChar(cp, 0, raw.as_ptr(), raw.len() as i32, w.as_mut_ptr(), n) == n {
                return String::from_utf16_lossy(&w);
            }
        }
    }
    let _ = cp;
    raw.iter().map(|&b| b as char).collect()
}

// The entries of a zip from its central directory. Err for what isn't a plain zip (no directory, ZIP64, damaged).
fn zip_central(path: &Path, cp: u32) -> Result<Vec<Cen>, String> {
    zip_central_in(&mut fs::File::open(path).map_err(|e| e.to_string())?, cp)
}

// (0.24.0: also of a zip that lies in several files, unitpacks.rs)
pub(crate) fn zip_central_in(f: &mut (impl std::io::Read + std::io::Seek), cp: u32) -> Result<Vec<Cen>, String> {
    use std::io::SeekFrom;
    let len = f.seek(SeekFrom::End(0)).map_err(|e| e.to_string())?;
    if len < 22 {
        return Err("it isn't a zip file".into());
    }
    let tail_len = len.min(22 + 65535);
    f.seek(SeekFrom::Start(len - tail_len)).map_err(|e| e.to_string())?;
    let mut tail = vec![0u8; tail_len as usize];
    f.read_exact(&mut tail).map_err(|e| e.to_string())?;
    let eocd = (0..=tail.len() - 22).rev().find(|&i| &tail[i..i + 4] == b"PK\x05\x06").ok_or("it isn't a zip file (no directory at its end)")?;
    let u16at = |d: &[u8], i: usize| u16::from_le_bytes([d[i], d[i + 1]]) as u64;
    let u32at = |d: &[u8], i: usize| u32::from_le_bytes([d[i], d[i + 1], d[i + 2], d[i + 3]]) as u64;
    let count = u16at(&tail, eocd + 10);
    let (dir_size, dir_at) = (u32at(&tail, eocd + 12), u32at(&tail, eocd + 16));
    if count == 0xFFFF || dir_at == 0xFFFF_FFFF || dir_size == 0xFFFF_FFFF {
        return Err("it is a ZIP64 archive, which the launcher doesn't unpack".into());
    }
    if dir_at + dir_size > len || dir_size > 64 << 20 {
        return Err("its directory is damaged".into());
    }
    f.seek(SeekFrom::Start(dir_at)).map_err(|e| e.to_string())?;
    let mut d = vec![0u8; dir_size as usize];
    f.read_exact(&mut d).map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    let mut p = 0usize;
    for _ in 0..count {
        if p + 46 > d.len() || &d[p..p + 4] != b"PK\x01\x02" {
            return Err("its directory is damaged".into());
        }
        let (flags, method, crc) = (u16at(&d, p + 8) as u16, u16at(&d, p + 10) as u16, u32at(&d, p + 16) as u32);
        let (csize, size, at) = (u32at(&d, p + 20), u32at(&d, p + 24), u32at(&d, p + 42));
        let (n, extra, comment) = (u16at(&d, p + 28) as usize, u16at(&d, p + 30) as usize, u16at(&d, p + 32) as usize);
        let attrs = u32at(&d, p + 38);
        if p + 46 + n > d.len() {
            return Err("its directory is damaged".into());
        }
        if size == 0xFFFF_FFFF || csize == 0xFFFF_FFFF || at == 0xFFFF_FFFF {
            return Err("it is a ZIP64 archive, which the launcher doesn't unpack".into());
        }
        let mut name = zip_name(&d[p + 46..p + 46 + n], flags, cp);
        // (fix-install: a zip of "." names all in it "./..." (the game's own package); the folder itself is no entry)
        let whole = name.len();
        while let Some(r) = name.strip_prefix("./") {
            name = r.to_string();
        }
        if name.is_empty() && whole > 0 {
            p += 46 + n + extra + comment;
            continue;
        }
        let link = (attrs >> 16) & 0o170000 == 0o120000;
        out.push(Cen { name, size, csize, method, flags, crc, at, link });
        p += 46 + n + extra + comment;
    }
    Ok(out)
}

// The entries of a zip: (name, size unpacked, a link?)
fn zip_entries(path: &Path) -> Result<Vec<(String, u64, bool)>, String> {
    zip_central(path, oem_codepage()).map(|v| v.into_iter().map(|c| (c.name, c.size, c.link)).collect())
}

pub(crate) fn crc32(data: &[u8]) -> u32 {
    static TABLE: std::sync::OnceLock<[u32; 256]> = std::sync::OnceLock::new();
    let t = TABLE.get_or_init(|| {
        let mut t = [0u32; 256];
        for (i, e) in t.iter_mut().enumerate() {
            let mut c = i as u32;
            for _ in 0..8 {
                c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
            }
            *e = c;
        }
        t
    });
    !data.iter().fold(0xFFFF_FFFFu32, |c, &b| t[((c ^ b as u32) & 0xFF) as usize] ^ (c >> 8))
}

/// Why `unzip_exact` did not unpack: a zip it does not read (the caller may try tar.exe), or one that is damaged
pub enum Unzip {
    Other(String),
    Bad(String),
}

/// A zip unpacked into `into` with its names as the zip's maker meant them (see the top). Stored and deflated entries only,
/// none encrypted, each at most 400 MB; every name checked as `entry_ok`; every file's size and CRC checked.
pub fn unzip_exact(zip: &Path, into: &Path) -> Result<(), Unzip> {
    unzip_with(zip, into, oem_codepage())
}

// One entry's bytes, its size and CRC checked
pub(crate) fn entry_data(f: &mut (impl std::io::Read + std::io::Seek), e: &Cen) -> Result<Vec<u8>, String> {
    use std::io::SeekFrom;
    let mut head = [0u8; 30];
    f.seek(SeekFrom::Start(e.at)).and_then(|_| f.read_exact(&mut head)).map_err(|x| x.to_string())?;
    if &head[..4] != b"PK\x03\x04" {
        return Err(format!("{}: the zip is damaged", e.name));
    }
    let skip = u16::from_le_bytes([head[26], head[27]]) as u64 + u16::from_le_bytes([head[28], head[29]]) as u64;
    let mut packed = vec![0u8; e.csize as usize];
    f.seek(SeekFrom::Start(e.at + 30 + skip)).and_then(|_| f.read_exact(&mut packed)).map_err(|x| x.to_string())?;
    let data = if e.method == 0 {
        packed
    } else {
        miniz_oxide::inflate::decompress_to_vec_with_limit(&packed, e.size as usize + 1).map_err(|_| format!("{}: the zip is damaged", e.name))?
    };
    if data.len() as u64 != e.size || crc32(&data) != e.crc {
        return Err(format!("{}: the zip is damaged (its size or checksum is wrong)", e.name));
    }
    Ok(data)
}

/// (fix-install) A package's entries and bytes unpacked at most (the game build ui-86: 1,332 and 146 MB; the largest mod of the
/// vault: 720 MB)
const PACKAGE_FILES: usize = 50_000;
const PACKAGE_BYTES: u64 = 4 << 30;

// A package's entries, the whole list checked before anything is written: each a path that stays in its folder as Windows
// writes it, no link, no file twice, no more than the limits
fn package_entries(zip: &Path) -> Result<Vec<Cen>, String> {
    let entries = zip_central(zip, oem_codepage())?;
    let mut seen = std::collections::HashSet::new();
    for e in &entries {
        if !entry_ok(&e.name) || e.link {
            return Err(format!("{} is not a path the launcher unpacks", e.name));
        }
        let name = e.name.replace('\\', "/").to_lowercase();
        if !name.ends_with('/') && !seen.insert(name) {
            return Err(format!("{} is in it twice", e.name));
        }
    }
    if entries.len() > PACKAGE_FILES || entries.iter().fold(0u64, |a, e| a.saturating_add(e.size)) > PACKAGE_BYTES {
        return Err("it holds more than the launcher unpacks".into());
    }
    Ok(entries)
}

/// (fix-install, a player's report under Wine: no tar.exe there) A package (the game build, a content's archive, a vault map or
/// mod) unpacked by the launcher itself, when Windows' tar.exe is missing or fails
pub fn unzip_package(zip: &Path, into: &Path) -> Result<(), String> {
    package_entries(zip)?;
    unzip_exact(zip, into).map_err(|e| match e {
        Unzip::Other(e) | Unzip::Bad(e) => e,
    })
}

/// The names in a zip, as tar.exe -tf lists them ("/" between the parts)
pub fn package_names(zip: &Path) -> Result<Vec<String>, String> {
    package_entries(zip).map(|v| v.into_iter().map(|e| e.name.replace('\\', "/")).collect())
}

/// One file of a zip, read in place (at most 16 MB)
pub fn package_file(zip: &Path, name: &str) -> Option<Vec<u8>> {
    let e = package_entries(zip).ok()?.into_iter().find(|e| e.name.replace('\\', "/") == name)?;
    if e.flags & 1 != 0 || !matches!(e.method, 0 | 8) || e.size.max(e.csize) > 16 << 20 {
        return None;
    }
    entry_data(&mut fs::File::open(zip).ok()?, &e).ok()
}

fn unzip_with(zip: &Path, into: &Path, cp: u32) -> Result<(), Unzip> {
    let entries = zip_central(zip, cp).map_err(Unzip::Other)?;
    let mut f = fs::File::open(zip).map_err(|e| Unzip::Bad(e.to_string()))?;
    fs::create_dir_all(into).map_err(|e| Unzip::Bad(format!("{}: {}", into.display(), e)))?;
    for e in &entries {
        if e.flags & 1 != 0 || !matches!(e.method, 0 | 8) || e.size > 400 << 20 || e.csize > 400 << 20 {
            return Err(Unzip::Other(format!("{} is stored in a way the launcher's own reader doesn't take", e.name)));
        }
        if !entry_ok(&e.name) || e.link {
            return Err(Unzip::Bad(format!("{} is not a path the launcher unpacks", e.name)));
        }
        let mut to = into.to_path_buf();
        to.extend(e.name.replace('\\', "/").split('/').filter(|p| !p.is_empty()));
        if e.name.ends_with('/') || e.name.ends_with('\\') {
            fs::create_dir_all(&to).map_err(|x| Unzip::Bad(format!("{}: {}", to.display(), x)))?;
            continue;
        }
        let data = entry_data(&mut f, e).map_err(Unzip::Bad)?;
        if let Some(parent) = to.parent() {
            fs::create_dir_all(parent).map_err(|x| Unzip::Bad(format!("{}: {}", parent.display(), x)))?;
        }
        fs::write(&to, &data).map_err(|x| Unzip::Bad(format!("{}: {}", to.display(), x)))?;
    }
    Ok(())
}

fn move_dir(from: &Path, to: &Path) -> Result<(), String> {
    if fs::rename(from, to).is_ok() {
        return Ok(());
    }
    copy_dir(from, to)?;
    fs::remove_dir_all(from).map_err(|e| format!("{}: {}", from.display(), e))
}

fn copy_dir(from: &Path, to: &Path) -> Result<(), String> {
    fs::create_dir_all(to).map_err(|e| format!("{}: {}", to.display(), e))?;
    for e in fs::read_dir(from).map_err(|e| format!("{}: {}", from.display(), e))?.flatten() {
        let (p, q) = (e.path(), to.join(e.file_name()));
        if e.file_type().map(|t| t.is_dir()).unwrap_or(false) {
            copy_dir(&p, &q)?;
        } else {
            fs::copy(&p, &q).map_err(|e| format!("{}: {}", p.display(), e))?;
        }
    }
    Ok(())
}

// The folders below `dir` (itself too, at depth 0) that hold a scenario file at their top, to `depth` levels down
fn map_dirs(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    let name = dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    if name.eq_ignore_ascii_case("__MACOSX") {
        return; // (what a Mac adds to a zip: its files' "._" shadows, no map)
    }
    if scenario_in(dir, &name).is_some() {
        out.push(dir.to_path_buf());
        return;
    }
    if depth == 0 {
        return;
    }
    let mut subs: Vec<PathBuf> = fs::read_dir(dir).into_iter().flatten().flatten().filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false)).map(|e| e.path()).collect();
    subs.sort();
    for s in subs {
        map_dirs(&s, depth - 1, out);
    }
}

// The folder a map's own files name (its scenario's `map` path, else `save`, else `script`: /maps/<folder>/...)
fn named_folder(dir: &Path) -> Option<String> {
    let name = dir.file_name()?.to_string_lossy().into_owned();
    let file = scenario_in(dir, &name)?;
    let text: String = fs::read(dir.join(file)).ok()?.iter().map(|&b| b as char).collect();
    scenario_files(&text).into_iter().find_map(|(_, p)| maps_path(&p).map(|(f, _)| f)).filter(|f| folder_ok(f))
}

/// The folders other than its own that a map's scenario takes files from
pub(crate) fn other_folders(dir: &Path) -> Vec<String> {
    let name = dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let Some(file) = scenario_in(dir, &name) else { return Vec::new() };
    let text: String = fs::read(dir.join(file)).unwrap_or_default().iter().map(|&b| b as char).collect();
    let mut l: Vec<String> = scenario_files(&text).into_iter().filter_map(|(_, p)| maps_path(&p)).map(|x| x.0).filter(|f| folder_ok(f) && !f.eq_ignore_ascii_case(&name)).collect();
    l.sort();
    l.dedup();
    l
}

// The folder name a map moved here gets: the one its files name; its own when the shared folder has that one (it is made from it)
fn goes_to(dir: &Path, own: String, shared: Option<&Path>) -> String {
    match named_folder(dir) {
        Some(f) if folder_ok(&own) && shared.map_or(false, |s| exists_ci(s, &f)) => if f.eq_ignore_ascii_case(&own) { f } else { own },
        Some(f) => f,
        None => own,
    }
}

// Every file a map's scenario names under its own folder `folder` is in `dir` (by the part below that folder)
fn files_in(dir: &Path, folder: &str) -> bool {
    let name = dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let Some(file) = scenario_in(dir, &name) else { return false };
    let text: String = fs::read(dir.join(file)).unwrap_or_default().iter().map(|&b| b as char).collect();
    let named: Vec<(String, String)> = scenario_files(&text).into_iter().filter_map(|(_, p)| maps_path(&p)).collect();
    !named.is_empty() && named.iter().all(|(f, rest)| !f.eq_ignore_ascii_case(folder) || dir.join(rest).is_file())
}

// Empty folders from `dir` up to (not) `stop` removed (what a move left behind); a folder with anything in it stays
fn remove_empty(dir: &Path, stop: &Path) {
    let mut d = dir.to_path_buf();
    while d.starts_with(stop) && d != stop {
        if fs::remove_dir(&d).is_err() {
            break; // (not empty)
        }
        match d.parent() {
            Some(p) => d = p.to_path_buf(),
            None => break,
        }
    }
}

// The entries of a folder: how many
fn entries(dir: &Path) -> usize {
    fs::read_dir(dir).map(|r| r.flatten().count()).unwrap_or(0)
}

fn exists_ci(maps: &Path, folder: &str) -> bool {
    maps.join(folder).exists()
}

/// The player's maps folder `maps` put in order (the module's head); `game_maps` the game's own (only read: a scenario
/// may name a file of the game's own maps); `state` the launcher's record of the zips it has unpacked
/// (launcher/cache/map-zips.json); `work` a folder of the launcher's own for unpacking.
/// `leave`: folders that stay as they are. `shared`: the folder other game clients use too: a map whose files name one that is there is a
/// map made from it and keeps its own name (TODO 268), as beside it in one folder
pub fn tidy(maps: &Path, shared: Option<&Path>, game_maps: &Path, state: &Path, work: &Path, leave: &dyn Fn(&str) -> bool) -> Tidy {
    let mut t = Tidy { notes: Vec::new(), problems: Vec::new() };
    if !maps.is_dir() {
        return t;
    }
    zips(&mut t, maps, maps, shared, state, work);
    folders(&mut t, maps, shared, game_maps, leave);
    t
}

/// (TODO 268) The folder other game clients use too: nothing in it is changed. A zip there is unpacked into `own`, as it was into the
/// folder itself before; a map a folder too deep is told, with what to do
pub fn tidy_shared(maps: &Path, own: &Path, state: &Path, work: &Path) -> Tidy {
    let mut t = Tidy { notes: Vec::new(), problems: Vec::new() };
    zips(&mut t, maps, own, None, state, work);
    let mut names: Vec<String> = fs::read_dir(maps).into_iter().flatten().flatten().filter(|e| e.path().is_dir())
        .map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| !n.starts_with('.')).collect();
    names.sort();
    for name in names {
        let dir = maps.join(&name);
        if scenario_in(&dir, &name).is_some() {
            continue; // (catalog.rs says what is missing)
        }
        let mut found = Vec::new();
        map_dirs(&dir, 3, &mut found);
        // (not those that are in ours already)
        found.retain(|d| { let own_name = d.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(); !exists_ci(own, &named_folder(d).unwrap_or(own_name)) });
        if let Some(inner) = found.first() {
            let shown = inner.strip_prefix(maps).map(|p| p.display().to_string()).unwrap_or_default();
            t.problems.push(problem(&name, format!("Its map is in {}, a folder too deep, in the shared folder.", shown),
                                    "Copy the map's own folder (the one with its _scenario.lua) into Reforged's maps folder.".to_string()));
        }
    }
    t
}

/// The zips in `maps`, each unpacked once into `into`
fn zips(t: &mut Tidy, maps: &Path, into: &Path, shared: Option<&Path>, state: &Path, work: &Path) {
    let mut names: Vec<(String, bool)> = fs::read_dir(maps)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| (e.file_name().to_string_lossy().into_owned(), e.file_type().map(|x| x.is_dir()).unwrap_or(false)))
        .collect();
    names.sort();
    // --- zips dropped in as they are ---
    let mut seen: serde_json::Map<String, Value> = fs::read_to_string(state).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
    let mut state_changed = false;
    for (name, is_dir) in &names {
        if *is_dir || !name.to_ascii_lowercase().ends_with(".zip") {
            continue;
        }
        let zip = maps.join(name);
        let meta = fs::metadata(&zip).ok();
        let stamp = json!({ "bytes": meta.as_ref().map(|m| m.len()).unwrap_or(0),
                            "modified": meta.and_then(|m| m.modified().ok()).and_then(|m| m.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs()).unwrap_or(0) });
        if let Some(done) = seen.get(name).filter(|d| d["bytes"] == stamp["bytes"] && d["modified"] == stamp["modified"]) {
            if let Some(p) = done.get("problem").and_then(Value::as_str) {
                t.problems.push(problem(name, p.to_string(), done["fix"].as_str().unwrap_or("").to_string()));
            }
            continue;
        }
        let mut record = stamp.clone();
        match unpack_zip(&zip, maps, into, shared, work) {
            Ok(folders) => {
                if !folders.is_empty() {
                    t.notes.push(format!("{}: unpacked into {}", name, folders.join(", ")));
                }
                record["unpacked"] = json!(folders);
            }
            Err((p, fix, keep)) => {
                t.problems.push(problem(name, p.clone(), fix.clone()));
                if !keep {
                    continue; // (a passing trouble, as a zip still being written: tried again next time)
                }
                record["problem"] = json!(p);
                record["fix"] = json!(fix);
            }
        }
        seen.insert(name.clone(), record);
        state_changed = true;
    }
    if state_changed {
        let _ = fs::create_dir_all(state.parent().unwrap_or(Path::new(".")));
        let _ = fs::write(state, serde_json::to_string_pretty(&Value::Object(seen)).unwrap_or_default());
    }
}

/// The folders in `maps`: a map one folder too deep, a map folder renamed
fn folders(t: &mut Tidy, maps: &Path, shared: Option<&Path>, game_maps: &Path, leave: &dyn Fn(&str) -> bool) {
    let names: Vec<String> = fs::read_dir(maps)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_type().map(|x| x.is_dir()).unwrap_or(false))
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| !n.starts_with('.') && !leave(n))
        .collect();
    let mut names = names;
    names.sort();
    for name in names {
        let dir = maps.join(&name);
        if scenario_in(&dir, &name).is_some() {
            // (a map at its folder's top: renamed? its files name another folder that isn't there, and are here)
            let Some(wants) = named_folder(&dir) else { continue };
            if wants.eq_ignore_ascii_case(&name) || game_maps.join(&wants).is_dir() {
                continue; // (its own folder, or files of one of the game's maps)
            }
            if !files_in(&dir, &wants) {
                continue; // (catalog.rs says what is missing)
            }
            if exists_ci(maps, &wants) || shared.map_or(false, |s| exists_ci(s, &wants)) {
                continue; // (that folder is there: the game reads its files from it, as a map made from another one
                          // does; catalog.rs says what is missing, if anything)
            }
            match move_dir(&dir, &maps.join(&wants)) {
                Ok(()) => t.notes.push(format!("{}: renamed to {}, the folder its files name", name, wants)),
                Err(e) => t.problems.push(problem(&name, format!("Its files are named for the folder {}: it couldn't be renamed ({}).", wants, e),
                                                  format!("Rename the folder {} to {}.", name, wants))),
            }
            continue;
        }
        let mut found = Vec::new();
        map_dirs(&dir, 3, &mut found);
        match found.len() {
            0 => {}
            1 => {
                let inner = found.remove(0);
                let inner_name = inner.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                let wants = goes_to(&inner, inner_name.clone(), shared);
                let shown = inner.strip_prefix(maps).map(|p| p.display().to_string()).unwrap_or_default();
                // (the outer folders hold nothing but the way down to the map)
                let mut only = true;
                let mut d = inner.parent().map(Path::to_path_buf);
                while let Some(p) = d {
                    if p == maps.to_path_buf() || !p.starts_with(maps) {
                        break;
                    }
                    only &= entries(&p) == 1;
                    d = p.parent().map(Path::to_path_buf);
                }
                let fix = format!("Move the folder {} (the one that holds its _scenario.lua) straight into Reforged's maps folder.{}", shown,
                                  if wants.eq_ignore_ascii_case(&inner_name) { String::new() } else { format!(" Name it {}.", wants) });
                if !only {
                    t.problems.push(problem(&name, format!("Its map is in {}, a folder too deep, beside other files.", shown), fix));
                    continue;
                }
                let moved = if wants.eq_ignore_ascii_case(&name) {
                    // (maps\X\X: X put aside under a name of its own, its inner folder moved up into X's place)
                    let aside = maps.join(format!("{}.reforged-moving", name));
                    if aside.exists() {
                        Err("a folder of the launcher's is in the way".to_string())
                    } else {
                        fs::rename(&dir, &aside).map_err(|e| e.to_string()).and_then(|_| {
                            let inner_now = aside.join(inner.strip_prefix(&dir).unwrap_or(Path::new("")));
                            match move_dir(&inner_now, &maps.join(&wants)) {
                                Ok(()) => {
                                    remove_empty(&inner_now.parent().map(Path::to_path_buf).unwrap_or(aside.clone()), maps);
                                    Ok(())
                                }
                                Err(e) => {
                                    let _ = fs::rename(&aside, &dir); // (put back as it was)
                                    Err(e)
                                }
                            }
                        })
                    }
                } else if exists_ci(maps, &wants) {
                    Err(format!("a folder {} is in Reforged's maps folder already", wants))
                } else {
                    move_dir(&inner, &maps.join(&wants)).map(|_| remove_empty(&inner.parent().map(Path::to_path_buf).unwrap_or(dir.clone()), maps))
                };
                match moved {
                    Ok(()) => t.notes.push(format!("{}: its map was a folder too deep, moved up to {}", name, wants)),
                    Err(e) => t.problems.push(problem(&name, format!("Its map is in {}, a folder too deep, and couldn't be moved up ({}).", shown, e), fix)),
                }
            }
            n => t.problems.push(problem(&name, format!("It holds {} maps in folders inside it, where the game doesn't find them.", n),
                                         "Move each map's folder (the one with its _scenario.lua) straight into Reforged's maps folder.".to_string())),
        }
    }
}

// A zip (of the folder `maps`) unpacked into `into`: the folders made. Err((problem, fix, keep)): keep, the same zip isn't tried again.
fn unpack_zip(zip: &Path, maps: &Path, into: &Path, shared: Option<&Path>, work: &Path) -> Result<Vec<String>, (String, String, bool)> {
    let bad = |p: &str| (p.to_string(), "Unpack it yourself, then put its map's folder (the one with its _scenario.lua) in Reforged's maps folder.".to_string(), true);
    let entries = zip_entries(zip).map_err(|e| (format!("It couldn't be read: {}.", e), "If it is still downloading, wait; else download it again.".to_string(), false))?;
    if entries.len() > MAX_FILES {
        return Err(bad("It holds too many files for a map."));
    }
    if entries.iter().map(|e| e.1).sum::<u64>() > MAX_UNPACKED {
        return Err(bad("It is too large for a map (over 1 GB unpacked)."));
    }
    if let Some(e) = entries.iter().find(|e| !entry_ok(&e.0) || e.2) {
        return Err((format!("It holds a path the launcher won't unpack ({}).", e.0), "Don't use it: a map's zip holds only its folder's files.".to_string(), true));
    }
    if !entries.iter().any(|e| e.0.to_ascii_lowercase().ends_with("_scenario.lua")) {
        return Err(bad("It holds no map (no _scenario.lua)."));
    }
    // (unpacked aside first, whole, then each map folder moved in)
    let stem = zip.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let stage = work.join(format!("{}-{}", std::process::id(), crate::stamp()));
    let _ = fs::remove_dir_all(&stage);
    let staged = stage.join(if folder_ok(&stem) { stem.clone() } else { "map".into() });
    // (fix-launcher2: the launcher's own reader first, so the names come out as they were meant; tar.exe for a zip it does not read)
    match unzip_exact(zip, &staged) {
        Ok(()) => {}
        Err(Unzip::Bad(e)) => return Err((format!("It couldn't be unpacked: {}", e), "Download it again, or unpack it yourself.".to_string(), false)),
        Err(Unzip::Other(_)) => {
            let _ = fs::remove_dir_all(&staged);
            crate::extras::unzip(zip, &staged).map_err(|e| (format!("It couldn't be unpacked: {}", e), "Unpack it yourself.".to_string(), false))?;
        }
    }
    let mut found = Vec::new();
    map_dirs(&staged, 4, &mut found);
    let mut made = Vec::new();
    let mut trouble = None;
    for dir in found {
        let own = dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        // (files at the zip's top have no folder name of their own)
        let wants = goes_to(&dir, own, shared.filter(|_| dir != staged));
        if !folder_ok(&wants) {
            trouble = Some(bad("Its map's folder has a name Windows doesn't take."));
            continue;
        }
        if exists_ci(maps, &wants) || exists_ci(into, &wants) {
            continue; // (that map is there already: as the player unpacked it, or an earlier copy)
        }
        match fs::create_dir_all(into).map_err(|e| e.to_string()).and_then(|_| move_dir(&dir, &into.join(&wants))) {
            Ok(()) => made.push(wants),
            Err(e) => trouble = Some((format!("Its map couldn't be put in Reforged's maps folder: {}", e), "Unpack it yourself.".to_string(), false)),
        }
    }
    let _ = fs::remove_dir_all(&stage);
    match (made.is_empty(), trouble) {
        (_, Some(t)) if made.is_empty() => Err(t),
        (true, None) => Ok(Vec::new()), // (its map was there already)
        _ => Ok(made),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("sc64-mapfix-{}-{}", name, std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    // a map's four files in `dir`, its scenario naming /maps/<named>/<stem>...
    fn map(dir: &Path, stem: &str, named: &str) {
        fs::create_dir_all(dir).unwrap();
        fs::write(dir.join(format!("{}_scenario.lua", stem)),
                  format!("version = 3\nScenarioInfo = {{\n name = '{s}',\n type = 'skirmish',\n map = '/maps/{n}/{s}.scmap',\n save = '/maps/{n}/{s}_save.lua',\n script = '/maps/{n}/{s}_script.lua',\n Configurations = {{ ['standard'] = {{ teams = {{ {{ name = 'FFA', armies = {{'ARMY_1','ARMY_2'}} }} }} }} }},\n}}\n", s = stem, n = named)).unwrap();
        fs::write(dir.join(format!("{}.scmap", stem)), b"Map\x1a").unwrap();
        fs::write(dir.join(format!("{}_save.lua", stem)), "Scenario = {}").unwrap();
        fs::write(dir.join(format!("{}_script.lua", stem)), "").unwrap();
    }

    #[test]
    fn names() {
        assert!(folder_ok("dualgap.v0012") && folder_ok("My Map (2)") && folder_ok("a"));
        assert!(!folder_ok("..") && !folder_ok(".hidden") && !folder_ok("a/b") && !folder_ok("c:x") && !folder_ok("CON") && !folder_ok("nul.txt")
            && !folder_ok("x.") && !folder_ok("x ") && !folder_ok(""));
        assert!(entry_ok("m.v0001/m_scenario.lua") && entry_ok("m.v0001/") && entry_ok("m/env/layers/x.dds") && entry_ok("m_scenario.lua"));
        assert!(!entry_ok("../x") && !entry_ok("m/../../x") && !entry_ok("/abs") && !entry_ok("C:/x") && !entry_ok("m/./x") && !entry_ok("m/CON/x") && !entry_ok("m\\..\\x")
            && !entry_ok("m/nul.txt") && !entry_ok("m//x") && !entry_ok("m/x."));
        assert!(entry_ok("__MACOSX/m/._m_scenario.lua") && entry_ok("m/.keep"));
        assert_eq!(crate::catalog::unversioned("dualgap_adaptive.v0012"), "dualgap_adaptive");
        assert_eq!(crate::catalog::unversioned("my.map"), "my.map");
        assert_eq!(crate::catalog::maps_path("/maps/a.v0003/a.scmap"), Some(("a.v0003".into(), "a.scmap".into())));
        assert_eq!(crate::catalog::maps_path("/MAPS/x/y/z.dds"), Some(("x".into(), "y/z.dds".into())));
        assert_eq!(crate::catalog::maps_path("/maps/../x"), None);
    }

    #[test]
    fn deep_renamed_several() {
        let root = tmp("deep");
        let (maps, game, work) = (root.join("maps"), root.join("game"), root.join("work"));
        fs::create_dir_all(&game).unwrap();
        // maps\a.v0002\a.v0002\ (the usual mistake)
        map(&maps.join("a.v0002").join("a.v0002"), "a", "a.v0002");
        // maps\outer\b.v0001\ (another outer name)
        map(&maps.join("outer").join("b.v0001"), "b", "b.v0001");
        // maps\c-renamed\ whose files name c.v0005
        map(&maps.join("c-renamed"), "c", "c.v0005");
        // maps\e-variant\ whose files name c.v0005 too, there by then (a map made from another: the game reads that
        // folder's files): left as it is, no problem
        map(&maps.join("e-variant"), "c", "c.v0005");
        // maps\two\x\ and maps\two\y\ (several maps inside)
        map(&maps.join("two").join("x"), "x", "x");
        map(&maps.join("two").join("y"), "y", "y");
        // maps\withreadme\d\ beside a readme: said, not moved
        map(&maps.join("withreadme").join("d"), "d", "d");
        fs::write(maps.join("withreadme").join("readme.txt"), "hello").unwrap();
        let t = tidy(&maps, None, &game, &root.join("state.json"), &work, &|_| false);
        assert!(maps.join("a.v0002").join("a_scenario.lua").is_file(), "{:?}", t.notes);
        assert!(!maps.join("a.v0002.reforged-moving").exists());
        assert!(maps.join("b.v0001").join("b_scenario.lua").is_file() && !maps.join("outer").exists());
        assert!(maps.join("c.v0005").join("c_scenario.lua").is_file() && !maps.join("c-renamed").exists());
        assert!(maps.join("two").join("x").is_dir() && maps.join("withreadme").join("d").is_dir());
        assert!(maps.join("e-variant").join("c_scenario.lua").is_file());
        assert_eq!(t.notes.len(), 3, "{:?}", t.notes);
        let folders: Vec<&str> = t.problems.iter().map(|p| p["folder"].as_str().unwrap()).collect();
        assert_eq!(folders, vec!["two", "withreadme"], "{:?}", t.problems);
        // the second time: nothing more to do
        let t2 = tidy(&maps, None, &game, &root.join("state.json"), &work, &|_| false);
        assert!(t2.notes.is_empty(), "{:?}", t2.notes);
        let _ = fs::remove_dir_all(&root);
    }

    fn zip_of(path: &Path, files: &[(&str, &[u8])]) {
        // (stored entries, as a small zip writer: local headers, the directory, its end)
        let crc = |d: &[u8]| {
            let mut c = 0xFFFF_FFFFu32;
            for &b in d {
                c ^= b as u32;
                for _ in 0..8 {
                    c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
                }
            }
            c ^ 0xFFFF_FFFF
        };
        let (mut out, mut dir) = (Vec::new(), Vec::new());
        for (name, data) in files {
            let at = out.len() as u32;
            let (c, n) = (crc(data), name.len() as u16);
            out.extend_from_slice(b"PK\x03\x04\x14\0\0\0\0\0\0\0\0\0");
            out.extend_from_slice(&c.to_le_bytes());
            out.extend_from_slice(&(data.len() as u32).to_le_bytes());
            out.extend_from_slice(&(data.len() as u32).to_le_bytes());
            out.extend_from_slice(&n.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(name.as_bytes());
            out.extend_from_slice(data);
            dir.extend_from_slice(b"PK\x01\x02\x14\0\x14\0\0\0\0\0\0\0\0\0");
            dir.extend_from_slice(&c.to_le_bytes());
            dir.extend_from_slice(&(data.len() as u32).to_le_bytes());
            dir.extend_from_slice(&(data.len() as u32).to_le_bytes());
            dir.extend_from_slice(&n.to_le_bytes());
            dir.extend_from_slice(&[0u8; 12]);
            dir.extend_from_slice(&at.to_le_bytes());
            dir.extend_from_slice(name.as_bytes());
        }
        let dir_at = out.len() as u32;
        out.extend_from_slice(&dir);
        out.extend_from_slice(b"PK\x05\x06\0\0\0\0");
        out.extend_from_slice(&(files.len() as u16).to_le_bytes());
        out.extend_from_slice(&(files.len() as u16).to_le_bytes());
        out.extend_from_slice(&(dir.len() as u32).to_le_bytes());
        out.extend_from_slice(&dir_at.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        fs::write(path, out).unwrap();
    }

    #[test]
    fn zips() {
        let root = tmp("zips");
        let (maps, game, work, state) = (root.join("maps"), root.join("game"), root.join("work"), root.join("state.json"));
        fs::create_dir_all(&maps).unwrap();
        fs::create_dir_all(&game).unwrap();
        let scen = |n: &str, s: &str| format!("ScenarioInfo = {{ name = '{s}', type = 'skirmish', map = '/maps/{n}/{s}.scmap', save = '/maps/{n}/{s}_save.lua', script = '/maps/{n}/{s}_script.lua' }}", n = n, s = s);
        let (sa, sb, sc) = (scen("za.v0004", "za"), scen("zb.v0001", "zb"), scen("zc", "zc"));
        // a zip holding its folder (the vault's way)
        zip_of(&maps.join("za.v0004.zip"), &[("za.v0004/za_scenario.lua", sa.as_bytes()), ("za.v0004/za.scmap", b"Map\x1a"), ("za.v0004/za_save.lua", b""), ("za.v0004/za_script.lua", b"")]);
        // files at the zip's top, the zip renamed by a browser: the folder its files name
        zip_of(&maps.join("zb.v0001 (1).zip"), &[("zb_scenario.lua", sb.as_bytes()), ("zb.scmap", b"Map\x1a"), ("zb_save.lua", b""), ("zb_script.lua", b"")]);
        // two folders deep inside the zip
        zip_of(&maps.join("zc.zip"), &[("zc/zc/zc_scenario.lua", sc.as_bytes()), ("zc/zc/zc.scmap", b"Map\x1a"), ("zc/zc/zc_save.lua", b""), ("zc/zc/zc_script.lua", b"")]);
        // a way out of the folder: refused, nothing unpacked
        zip_of(&maps.join("evil.zip"), &[("evil/evil_scenario.lua", b"x"), ("evil/../../escaped.txt", b"x")]);
        // no map in it
        zip_of(&maps.join("nomap.zip"), &[("readme.txt", b"x")]);
        // not a zip at all
        fs::write(maps.join("broken.zip"), b"not a zip").unwrap();
        let t = tidy(&maps, None, &game, &state, &work, &|_| false);
        assert!(maps.join("za.v0004").join("za_scenario.lua").is_file(), "{:?} {:?}", t.notes, t.problems);
        assert!(maps.join("zb.v0001").join("zb_scenario.lua").is_file(), "{:?} {:?}", t.notes, t.problems);
        assert!(maps.join("zc").join("zc_scenario.lua").is_file(), "{:?} {:?}", t.notes, t.problems);
        assert!(!root.join("escaped.txt").exists() && !maps.join("escaped.txt").exists() && !maps.join("evil").exists());
        assert_eq!(t.notes.len(), 3, "{:?}", t.notes);
        let mut folders: Vec<&str> = t.problems.iter().map(|p| p["folder"].as_str().unwrap()).collect();
        folders.sort();
        assert_eq!(folders, vec!["broken.zip", "evil.zip", "nomap.zip"], "{:?}", t.problems);
        assert!(maps.join("za.v0004.zip").is_file(), "the zip stays");
        // again: not unpacked again (the folder taken away by the player stays away), the lasting problems said again
        fs::remove_dir_all(maps.join("za.v0004")).unwrap();
        let t2 = tidy(&maps, None, &game, &state, &work, &|_| false);
        assert!(!maps.join("za.v0004").exists() && t2.notes.is_empty(), "{:?}", t2.notes);
        assert_eq!(t2.problems.len(), 3, "{:?}", t2.problems);
        assert!(fs::read_dir(&work).map(|r| r.count()).unwrap_or(0) == 0, "nothing left in the work folder");
        let _ = fs::remove_dir_all(&root);
    }

    // [fixlaunch] (0.23.3) A maps folder whose path has Cyrillic letters (a Cyrillic user name, a OneDrive "Документы"), a map
    // folder and a zip with Cyrillic names: put in order as any other (nothing garbled, nothing left behind).
    #[test]
    fn cyrillic_maps_folder() {
        let root = std::env::temp_dir().join(format!("sc64-mapfix-\u{418}\u{432}\u{430}\u{43d}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let docs = root.join("OneDrive").join("\u{414}\u{43e}\u{43a}\u{443}\u{43c}\u{435}\u{43d}\u{442}\u{44b}");
        let maps = docs.join("My Games").join("Gas Powered Games").join("Supreme Commander Forged Alliance").join("maps");
        let (game, work, state) = (root.join("game"), root.join("work"), root.join("state.json"));
        fs::create_dir_all(&maps).unwrap();
        fs::create_dir_all(&game).unwrap();
        let cyr = "\u{41a}\u{430}\u{440}\u{442}\u{430}_\u{442}\u{435}\u{441}\u{442}";
        // a map put in a folder inside a folder, with a Cyrillic name
        map(&maps.join("\u{43d}\u{430}\u{431}\u{43e}\u{440}").join(format!("{}.v0001", cyr)), cyr, &format!("{}.v0001", cyr));
        // a zip (Cyrillic file name, Cyrillic folder inside)
        let scen = format!("ScenarioInfo = {{ name = 'zk', type = 'skirmish', map = '/maps/zk.v0002/zk.scmap', save = '/maps/zk.v0002/zk_save.lua', script = '/maps/zk.v0002/zk_script.lua' }}");
        zip_of(&maps.join(format!("{}.zip", cyr)), &[("zk.v0002/zk_scenario.lua", scen.as_bytes()), ("zk.v0002/zk.scmap", b"Map\x1a"), ("zk.v0002/zk_save.lua", b""), ("zk.v0002/zk_script.lua", b"")]);
        let t = tidy(&maps, None, &game, &state, &work, &|_| false);
        assert!(maps.join(format!("{}.v0001", cyr)).join(format!("{}_scenario.lua", cyr)).is_file(), "{:?} {:?}", t.notes, t.problems);
        assert!(maps.join("zk.v0002").join("zk_scenario.lua").is_file(), "{:?} {:?}", t.notes, t.problems);
        assert!(t.problems.is_empty(), "{:?}", t.problems);
        let names: Vec<String> = fs::read_dir(&maps).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        assert!(names.iter().all(|n| !n.contains('?') && !n.contains('\u{fffd}')), "{:?}", names);
        let _ = fs::remove_dir_all(&root);
    }

    // (fix-launcher2) a zip with entries given as raw name bytes, a general purpose flag, and stored or deflated data
    fn zip_raw(path: &Path, files: &[(&[u8], &[u8], u16, bool)]) {
        let (mut out, mut dir) = (Vec::new(), Vec::new());
        for (name, data, flags, deflate) in files {
            let packed = if *deflate { miniz_oxide::deflate::compress_to_vec(data, 6) } else { data.to_vec() };
            let at = out.len() as u32;
            let (c, n, m) = (crc32(data), name.len() as u16, if *deflate { 8u16 } else { 0 });
            out.extend_from_slice(b"PK\x03\x04\x14\0");
            out.extend_from_slice(&flags.to_le_bytes());
            out.extend_from_slice(&m.to_le_bytes());
            out.extend_from_slice(&[0u8; 4]);
            out.extend_from_slice(&c.to_le_bytes());
            out.extend_from_slice(&(packed.len() as u32).to_le_bytes());
            out.extend_from_slice(&(data.len() as u32).to_le_bytes());
            out.extend_from_slice(&n.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(name);
            out.extend_from_slice(&packed);
            dir.extend_from_slice(b"PK\x01\x02\x14\0\x14\0");
            dir.extend_from_slice(&flags.to_le_bytes());
            dir.extend_from_slice(&m.to_le_bytes());
            dir.extend_from_slice(&[0u8; 4]);
            dir.extend_from_slice(&c.to_le_bytes());
            dir.extend_from_slice(&(packed.len() as u32).to_le_bytes());
            dir.extend_from_slice(&(data.len() as u32).to_le_bytes());
            dir.extend_from_slice(&n.to_le_bytes());
            dir.extend_from_slice(&[0u8; 12]);
            dir.extend_from_slice(&at.to_le_bytes());
            dir.extend_from_slice(name);
        }
        let dir_at = out.len() as u32;
        out.extend_from_slice(&dir);
        out.extend_from_slice(b"PK\x05\x06\0\0\0\0");
        out.extend_from_slice(&(files.len() as u16).to_le_bytes());
        out.extend_from_slice(&(files.len() as u16).to_le_bytes());
        out.extend_from_slice(&(dir.len() as u32).to_le_bytes());
        out.extend_from_slice(&dir_at.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        fs::write(path, out).unwrap();
    }

    // The three ways a zip holds the name of a map with Cyrillic letters (the real "Карта_тест.v0001"): the UTF-8 flag set (Explorer,
    // newer 7-Zip), UTF-8 with no flag (macOS, Linux zip), and the OEM code page 866 with no flag (WinRAR, 7-Zip, Explorer of
    // a Russian PC). Each must come out with the same real names, stored or deflated, and tar.exe's way (the PC's other code
    // page) must not be what decides.
    #[test]
    fn zips_keep_the_names_they_were_made_with() {
        let root = tmp("zipnames");
        let name = "\u{41a}\u{430}\u{440}\u{442}\u{430}_\u{442}\u{435}\u{441}\u{442}.v0001";
        let stem = "\u{41a}\u{430}\u{440}\u{442}\u{430}_\u{442}\u{435}\u{441}\u{442}";
        let cp866: &[u8] = b"\x8a\xa0\xe0\xe2\xa0_\xe2\xa5\xe1\xe2";
        assert_eq!(oem_decode(cp866, 866), stem, "the table of code page 866");
        let scen = format!("ScenarioInfo = {{ name = '{s}', type = 'skirmish', map = '/maps/{n}/{s}.scmap', save = '/maps/{n}/{s}_save.lua', script = '/maps/{n}/{s}_script.lua' }}", s = stem, n = name);
        let big: Vec<u8> = (0..200_000u32).map(|i| (i % 251) as u8).collect();
        let files = |dirname: &[u8], stemb: &[u8]| -> Vec<(Vec<u8>, Vec<u8>)> {
            let join = |tail: &str| [dirname, b"/", stemb, tail.as_bytes()].concat();
            vec![
                ([dirname, b"/"].concat(), Vec::new()),
                (join("_scenario.lua"), scen.as_bytes().to_vec()),
                (join(".scmap"), big.clone()),
                (join("_save.lua"), b"Scenario = {}".to_vec()),
                (join("_script.lua"), Vec::new()),
            ]
        };
        let (n8, s8) = (name.as_bytes().to_vec(), stem.as_bytes().to_vec());
        let (n866, s866) = ([cp866, b".v0001"].concat(), cp866.to_vec());
        let kinds: [(&str, Vec<(Vec<u8>, Vec<u8>)>, u16); 3] = [("flagged", files(&n8, &s8), 0x800), ("utf8", files(&n8, &s8), 0), ("oem866", files(&n866, &s866), 0)];
        for (kind, list, flags) in kinds {
            for deflate in [false, true] {
                let zip = root.join(format!("{}-{}.zip", kind, deflate));
                let raw: Vec<(&[u8], &[u8], u16, bool)> = list.iter().map(|(n, d)| (n.as_slice(), d.as_slice(), flags, deflate && !d.is_empty())).collect();
                zip_raw(&zip, &raw);
                let into = root.join(format!("out-{}-{}", kind, deflate));
                assert!(unzip_with(&zip, &into, 866).is_ok(), "{} {}", kind, deflate);
                let dir = into.join(name);
                assert!(dir.join(format!("{}_scenario.lua", stem)).is_file(), "{} {}: {:?}", kind, deflate, fs::read_dir(&into).unwrap().flatten().map(|e| e.file_name()).collect::<Vec<_>>());
                assert_eq!(fs::read(dir.join(format!("{}.scmap", stem))).unwrap(), big, "{} {}", kind, deflate);
                assert_eq!(fs::read_to_string(dir.join(format!("{}_save.lua", stem))).unwrap(), "Scenario = {}");
                assert!(dir.join(format!("{}_script.lua", stem)).is_file());
                // and put in the maps folder as a map, through the whole tidy (the PC's own OEM page decides a name with no flag, so
                // the one made with the OEM bytes goes through tidy only on a PC whose page is 866)
                if kind != "oem866" || oem_codepage() == 866 {
                    let maps = root.join(format!("maps-{}-{}", kind, deflate));
                    fs::create_dir_all(&maps).unwrap();
                    fs::copy(&zip, maps.join("downloaded map.zip")).unwrap();
                    let t = tidy(&maps, None, &root.join("game"), &root.join(format!("state-{}-{}.json", kind, deflate)), &root.join(format!("work-{}-{}", kind, deflate)), &|_| false);
                    assert!(t.problems.is_empty(), "{:?}", t.problems);
                    assert!(maps.join(name).join(format!("{}_scenario.lua", stem)).is_file(), "{} {}: {:?} {:?}", kind, deflate, t.notes, fs::read_dir(&maps).unwrap().flatten().map(|e| e.file_name()).collect::<Vec<_>>());
                }
            }
        }
        // a damaged one is said, a name that leaves the folder is refused, a kind it does not read goes to tar.exe
        let bad = root.join("bad.zip");
        zip_raw(&bad, &[(b"m/x.txt", b"hello", 0, false)]);
        let mut bytes = fs::read(&bad).unwrap();
        let at = bytes.windows(5).position(|w| w == b"hello").unwrap();
        bytes[at] = b'j';
        fs::write(&bad, bytes).unwrap();
        assert!(matches!(unzip_with(&bad, &root.join("o1"), 437), Err(Unzip::Bad(_))));
        zip_raw(&bad, &[(b"m/../../x.txt", b"hello", 0, false)]);
        assert!(matches!(unzip_with(&bad, &root.join("o2"), 437), Err(Unzip::Bad(_))));
        assert!(!root.join("x.txt").exists());
        zip_raw(&bad, &[(b"m/x.txt", b"hello", 1, false)]);
        assert!(matches!(unzip_with(&bad, &root.join("o3"), 437), Err(Unzip::Other(_))), "an encrypted entry");
        let _ = fs::remove_dir_all(&root);
    }

    // (fix-install) A package unpacked without tar.exe: names beginning "./" as the releases have them; the whole list checked
    // before anything is written
    #[test]
    fn a_package_without_tar() {
        // (a folder of its own above it: in the common temporary folder an x.txt of another program failed the check below)
        let top = tmp("package");
        let root = top.join("in");
        fs::create_dir_all(&root).unwrap();
        let zip = root.join("p.zip");
        zip_raw(&zip, &[(b"./", b"", 0, false), (b"./VERSION.json", b"{}", 0, false), (b"./build-ui/", b"", 0, false), (b"./build-ui/a.exe", &[7u8; 5000], 0, true)]);
        let into = root.join("out");
        unzip_package(&zip, &into).unwrap();
        assert_eq!(fs::read(into.join("build-ui").join("a.exe")).unwrap(), vec![7u8; 5000]);
        assert_eq!(fs::read(into.join("VERSION.json")).unwrap(), b"{}");
        assert_eq!(package_names(&zip).unwrap(), ["VERSION.json", "build-ui/", "build-ui/a.exe"]);
        assert_eq!(package_file(&zip, "VERSION.json").unwrap(), b"{}");
        assert!(package_file(&zip, "none").is_none());
        for bad in [&b"../x.txt"[..], b"a/../../x.txt", b"./../x.txt", b"/x.txt", b"\\x.txt", b"C:/x.txt", b"C:x.txt", b"a\\..\\..\\x.txt", b"NUL", b"a/con.txt", b"a:b", b"GOOD.txt", b"a./x.txt"] {
            zip_raw(&zip, &[(b"good.txt", b"g", 0, false), (bad, b"evil", 0, false)]);
            let into = root.join("bad");
            assert!(unzip_package(&zip, &into).is_err(), "{}", String::from_utf8_lossy(bad));
            assert!(!into.exists() && !root.join("x.txt").exists() && !root.parent().unwrap().join("x.txt").exists(), "nothing written for {}", String::from_utf8_lossy(bad));
        }
        // a link (its Unix mode in the directory), and a size that isn't true
        zip_raw(&zip, &[(b"l", b"target", 0, false)]);
        let good = fs::read(&zip).unwrap();
        let dir = good.windows(4).position(|w| w == b"PK\x01\x02").unwrap();
        let mut b = good.clone();
        b[dir + 40..dir + 42].copy_from_slice(&0o120777u16.to_le_bytes());
        fs::write(&zip, &b).unwrap();
        assert!(unzip_package(&zip, &root.join("bad")).unwrap_err().contains("not a path"));
        let mut b = good.clone();
        b[dir + 24..dir + 28].copy_from_slice(&0xFFFF_FFF0u32.to_le_bytes());
        fs::write(&zip, &b).unwrap();
        assert!(unzip_package(&zip, &root.join("bad")).is_err());
        let _ = fs::remove_dir_all(&top);
    }

    // a map whose scenario names its folder in double quotes (a name with an apostrophe can't be written in single ones)
    fn odd_map(dir: &Path, name: &str) {
        fs::create_dir_all(dir).unwrap();
        let q = |f: &str| format!("\"/maps/{}/{}\"", name, f);
        fs::write(dir.join(format!("{}_scenario.lua", name)),
                  format!("version = 3\nScenarioInfo = {{\n name = \"{n}\",\n type = \"skirmish\",\n map = {m},\n save = {s},\n script = {c},\n Configurations = {{ [\"standard\"] = {{ teams = {{ {{ name = \"FFA\", armies = {{\"ARMY_1\",\"ARMY_2\"}} }} }} }} }},\n}}\n",
                          n = name, m = q(&format!("{}.scmap", name)), s = q(&format!("{}_save.lua", name)), c = q(&format!("{}_script.lua", name)))).unwrap();
        fs::write(dir.join(format!("{}.scmap", name)), b"Map\x1a").unwrap();
        fs::write(dir.join(format!("{}_save.lua", name)), "Scenario = {}").unwrap();
        fs::write(dir.join(format!("{}_script.lua", name)), "").unwrap();
    }

    // (fix-launcher2, item 17) The player's Documents path and the map folders' names with the characters a PC can have: letters
    // of other alphabets, spaces, apostrophes, commas, semicolons, & % # [ ] ( ) ! $ + = ^ @ ~, and one outside the Basic
    // Multilingual Plane. A map folder, a map a folder too deep, and a zip holding a map are each put in order, listed by the
    // catalog with the folder's own name, and what the page sees of the folder (maps_seen) names it whole.
    #[test]
    fn odd_characters_in_the_path_and_in_the_names() {
        let parents = ["\u{41f}\u{43e}\u{43b}\u{44c}\u{437}\u{43e}\u{432}\u{430}\u{442}\u{435}\u{43b}\u{44c}", "O'Brien", "\u{418}\u{432}\u{430}\u{43d} \u{41f}\u{435}\u{442}\u{440}\u{43e}\u{432}", "a,b;c=d", "M\u{fc}ller & S\u{f6}hne",
                       "[x] (1) #2 %PATH% !$+^@~", "\u{65e5}\u{672c}\u{8a9e} \u{1f600}", "\u{c5}\u{c4}\u{d6} \u{2116}1"];
        let maps_names = ["\u{41a}\u{430}\u{440}\u{442}\u{430} \u{2116}1 (\u{442}\u{435}\u{441}\u{442})", "Seton's Clutch", "Map #1", "100% [v2] & ^ ! $ + , ; = @ ~", "Map..2", "\u{418}\u{432}\u{430}\u{43d}\u{2019}s \u{65e5}\u{672c} \u{1f600}"];
        for (k, parent) in parents.iter().enumerate() {
            let root = std::env::temp_dir().join(format!("sc64-odd-{}-{}", std::process::id(), k)).join(parent);
            let _ = fs::remove_dir_all(&root);
            let docs = root.join("OneDrive").join("Documents");
            let maps = crate::vault_dir(&docs.display().to_string()).join("maps");
            let (game, work, state, cache) = (root.join("game"), root.join("work"), root.join("state.json"), root.join("cache"));
            fs::create_dir_all(game.join("maps")).unwrap();
            fs::create_dir_all(&maps).unwrap();
            for (i, name) in maps_names.iter().enumerate() {
                match i % 3 {
                    0 => odd_map(&maps.join(name), name),                              // the map in its folder
                    1 => odd_map(&maps.join(format!("wrapper{}", i)).join(name), name),           // a folder too deep
                    _ => {
                        // a zip (file named with the odd name) that holds the folder
                        let scen = format!("ScenarioInfo = {{ name = \"z\", type = \"skirmish\", map = \"/maps/{n}/z.scmap\", save = \"/maps/{n}/z_save.lua\", script = \"/maps/{n}/z_script.lua\" }}", n = name);
                        zip_raw(&maps.join(format!("{}.zip", name)), &[(format!("{}/z_scenario.lua", name).as_bytes(), scen.as_bytes(), 0x800, true), (format!("{}/z.scmap", name).as_bytes(), b"Map\x1a", 0x800, false),
                                                                           (format!("{}/z_save.lua", name).as_bytes(), b"Scenario = {}", 0x800, false), (format!("{}/z_script.lua", name).as_bytes(), b"", 0x800, false)]);
                    }
                }
            }
            let t = tidy(&maps, None, &game.join("maps"), &state, &work, &|_| false);
            assert!(t.problems.is_empty(), "{}: {:?}", parent, t.problems);
            for name in maps_names.iter() {
                assert!(fs::read_dir(&maps).unwrap().flatten().any(|e| e.file_name().to_string_lossy() == *name), "{}: {} is a folder of the maps folder now: {:?}", parent, name, t.notes);
            }
            let built = crate::catalog::build_all(&game.join("maps"), Some(&maps), None, &[], &cache).unwrap();
            assert_eq!((built.maps, built.yours), (maps_names.len(), maps_names.len()), "{}: {:?}", parent, built.problems);
            assert!(built.problems.is_empty(), "{}: {:?}", parent, built.problems);
            let list = fs::read_to_string(cache.join("maps-data.js")).unwrap();
            for name in maps_names.iter() {
                let wanted = serde_json::to_string(name).unwrap();
                assert!(list.contains(&format!("\"folder\": {}", wanted)) || list.contains(&format!("\"folder\":{}", wanted)), "{}: the list names {}", parent, name);
            }
            let seen = crate::maps_seen(&root, &maps);
            assert!(maps_names.iter().all(|n| seen.contains(n)) && seen.contains(parent), "{}: {}", parent, seen);
            let _ = fs::remove_dir_all(root.parent().unwrap());
        }
    }

    /// What tar.exe (the way before) and the launcher's own reader make of the same zips, printed (for the notes; depends on the PC's
    /// code pages): cargo test --release zips_by_tar_and_by_us -- --ignored --nocapture
    #[test]
    #[ignore]
    fn zips_by_tar_and_by_us() {
        let root = tmp("bytar");
        let stem = "\u{41a}\u{430}\u{440}\u{442}\u{430}_\u{442}\u{435}\u{441}\u{442}";
        let cp866: &[u8] = b"\x8a\xa0\xe0\xe2\xa0_\xe2\xa5\xe1\xe2";
        let kinds: [(&str, Vec<u8>, u16); 3] = [("flagged-utf8", stem.as_bytes().to_vec(), 0x800), ("utf8-no-flag", stem.as_bytes().to_vec(), 0), ("oem866-no-flag", cp866.to_vec(), 0)];
        for (kind, nm, flags) in kinds {
            let zip = root.join(format!("{}.zip", kind));
            zip_raw(&zip, &[([nm.as_slice(), b"/", nm.as_slice(), b"_scenario.lua"].concat().as_slice(), b"x", flags, false)]);
            let list = |d: &Path| {
                let mut v = Vec::new();
                fn walk(p: &Path, base: &Path, v: &mut Vec<String>) {
                    for e in fs::read_dir(p).into_iter().flatten().flatten() {
                        let rel = e.path().strip_prefix(base).unwrap().display().to_string();
                        v.push(rel);
                        if e.path().is_dir() {
                            walk(&e.path(), base, v);
                        }
                    }
                }
                walk(d, d, &mut v);
                v
            };
            let (a, b) = (root.join(format!("tar-{}", kind)), root.join(format!("own-{}", kind)));
            let tar = crate::extras::unzip(&zip, &a);
            let own = unzip_with(&zip, &b, 866).is_ok();
            println!("ZIPS {} | tar ok={} {:?} | own ok={} {:?}", kind, tar.is_ok(), list(&a), own, list(&b));
        }
        let _ = fs::remove_dir_all(&root);
    }
}
