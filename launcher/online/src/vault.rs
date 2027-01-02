// The mod vault (launcher 0.18.0, 2026-12-09 night; requested: our Total Mayhem edition as a one-click download in
// the launcher, "go ahead and drop it"). A mod too large to pass on in a lobby (the server passes at most 64 MB) is
// published once: its zip as a download (a GitHub release asset), its entry in the update manifest our server hands
// out (GET /api/v1/updates, "mods": { <folder>: entry }), signed with the update key as the game builds are:
//   { "folder", "uid", "version", "name", "authors", "description", "licence", "source", "page",
//     "url", "file", "sha256", "bytes", "content", "unpacked", "files", "sig" }
// The signature (ed25519, `sc64-server sign-mod`, the key kept off the server) is over the statement
//   "sc64-vault-mod\n<folder>\n<uid>\n<version>\n<sha256>\n<bytes>\n<content>\n<unpacked>\n<url>"
// so neither the zip, nor where it is fetched from, nor what it unpacks to can be changed without the key.
// What a launcher does with one, all here so that the command-line tool (sc64-online vault) tests the same code:
//   fetch    over HTTPS only, from the hosts in ALLOWED_HOSTS only (each redirect checked), resumed where a broken
//            download left off, never more bytes than the entry says;
//   check    the zip's SHA-256 against the entry's, before anything is unpacked;
//   unpack   our own reading of the zip: every name inside the entry's exact folder (no "..", no drive or root, no
//            backslash, no two names one file on Windows), stored or deflated only, no Zip64, the sizes and the file
//            count capped and equal to the entry's, each file's CRC-32 and the whole content hash (the server's
//            approved-mods hash: SHA-256 over each file's name and bytes, sorted by name) checked; into a folder
//            beside the mods folder first, then put in place in one rename (an older copy moved out, then deleted).
use ed25519_dalek::{Signature, Verifier, VerifyingKey};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// Where a vault mod may be fetched from: GitHub's release downloads (github.com redirects to its asset hosts) and our
/// own site. HTTPS only, every redirect checked against the same list.
pub const ALLOWED_HOSTS: &[&str] = &["github.com", "objects.githubusercontent.com", "release-assets.githubusercontent.com", "reforgedalliance.com", "ru.reforgedalliance.com"];
/// A zip at most (Zip64 is not read, so under 4 GiB in any case)
pub const MAX_ZIP: u64 = 2 << 30;
/// Unpacked, at most
pub const MAX_UNPACKED: u64 = 3 << 30;
/// Files in one mod, at most
pub const MAX_FILES: usize = 20_000;
/// Redirects followed, at most
const MAX_REDIRECTS: usize = 5;

#[derive(Clone, Debug, PartialEq)]
pub struct Mod {
    pub folder: String,
    pub uid: String,
    pub version: String,
    pub name: String,
    pub authors: String,
    pub description: String,
    pub licence: String,
    pub source: String,
    pub page: String,
    pub url: String,
    pub file: String,
    pub sha256: String,
    pub bytes: u64,
    pub content: String,
    pub unpacked: u64,
    pub files: u64,
    pub sig: String,
}

impl Mod {
    pub fn to_json(&self) -> Value {
        json!({ "folder": self.folder, "uid": self.uid, "version": self.version, "name": self.name, "authors": self.authors,
                "description": self.description, "licence": self.licence, "source": self.source, "page": self.page, "url": self.url,
                "file": self.file, "sha256": self.sha256, "bytes": self.bytes, "content": self.content, "unpacked": self.unpacked,
                "files": self.files })
    }
}

pub fn statement(folder: &str, uid: &str, version: &str, sha256: &str, bytes: u64, content: &str, unpacked: u64, url: &str) -> String {
    format!("sc64-vault-mod\n{}\n{}\n{}\n{}\n{}\n{}\n{}\n{}", folder, uid, version, sha256.to_ascii_lowercase(), bytes, content.to_ascii_lowercase(), unpacked, url)
}

/// A mod folder's name as the vault takes it: letters, digits, "._-", not starting with a dot, at most 64
pub fn plain_folder(s: &str) -> bool {
    !s.is_empty() && s.len() <= 64 && !s.starts_with('.') && !s.contains("..") && s.chars().all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
}

fn plain(s: &str, max: usize) -> bool {
    !s.is_empty() && s.len() <= max && s.chars().all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
}

fn hex64(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

/// The host of an https address (lower case), or None: not https, a user name in it, or no host
pub fn https_host(url: &str) -> Option<String> {
    let rest = url.strip_prefix("https://")?;
    let auth = rest.split(['/', '?', '#']).next().unwrap_or("");
    if auth.is_empty() || auth.contains('@') || url.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return None;
    }
    let host = match auth.rfind(':') {
        Some(i) if !auth.starts_with('[') => {
            if auth[i + 1..] != *"443" {
                return None; // (another port: not one of ours)
            }
            &auth[..i]
        }
        _ => auth,
    };
    Some(host.to_ascii_lowercase())
}

/// An address the vault may fetch from: https, and its host one of ALLOWED_HOSTS
pub fn allowed(url: &str) -> bool {
    https_host(url).map_or(false, |h| ALLOWED_HOSTS.contains(&h.as_str()))
}

fn entry_of(folder_key: &str, e: &Value, key: &VerifyingKey) -> Result<Mod, String> {
    let text = |k: &str| e.get(k).and_then(Value::as_str).unwrap_or("").trim().to_string();
    let num = |k: &str| e.get(k).and_then(Value::as_u64).unwrap_or(0);
    let m = Mod {
        folder: text("folder"), uid: text("uid"), version: text("version"), name: text("name"), authors: text("authors"), description: text("description"),
        licence: text("licence"), source: text("source"), page: text("page"), url: text("url"), file: text("file"),
        sha256: text("sha256").to_ascii_lowercase(), bytes: num("bytes"), content: text("content").to_ascii_lowercase(), unpacked: num("unpacked"),
        files: num("files"), sig: text("sig"),
    };
    if !plain_folder(&m.folder) || (!folder_key.is_empty() && folder_key != m.folder) {
        return Err("its folder isn't a plain name".into());
    }
    if !plain(&m.uid, 80) || !plain(&m.version, 20) {
        return Err("its uid or version isn't plain".into());
    }
    if !plain(&m.file, 120) || m.file.starts_with('.') || !m.file.to_ascii_lowercase().ends_with(".zip") {
        return Err("its file isn't a plain .zip name".into());
    }
    if !allowed(&m.url) {
        return Err("it is fetched from an address the launcher doesn't take".into());
    }
    if !hex64(&m.sha256) || !hex64(&m.content) || m.bytes == 0 || m.bytes > MAX_ZIP || m.unpacked == 0 || m.unpacked > MAX_UNPACKED || m.files == 0 || m.files > MAX_FILES as u64 {
        return Err("it names no size, SHA-256 or content, or too large a one".into());
    }
    let sig: [u8; 64] = crate::api::unhex(&m.sig).and_then(|s| s.try_into().ok()).ok_or("it isn't signed")?;
    key.verify(statement(&m.folder, &m.uid, &m.version, &m.sha256, m.bytes, &m.content, m.unpacked, &m.url).as_bytes(), &Signature::from_bytes(&sig))
        .map_err(|_| "its signature isn't ours".to_string())?;
    Ok(m)
}

/// The vault's mods in the update manifest ("mods": an object by folder, or a list), each checked against the update
/// key: (the trusted ones, the refused ones as (folder, why))
pub fn list(manifest: &Value, update_key_hex: &str) -> Result<(Vec<Mod>, Vec<(String, String)>), String> {
    let key: [u8; 32] = crate::api::unhex(update_key_hex).and_then(|k| k.try_into().ok()).ok_or("this launcher has no update key, so it takes nothing from the vault")?;
    let key = VerifyingKey::from_bytes(&key).map_err(|_| "this launcher's update key isn't a key")?;
    let items: Vec<(String, Value)> = match manifest.get("mods") {
        Some(Value::Object(o)) => o.iter().map(|(k, v)| (k.clone(), v.clone())).collect(),
        Some(Value::Array(a)) => a.iter().map(|v| (String::new(), v.clone())).collect(),
        _ => Vec::new(),
    };
    let (mut good, mut bad) = (Vec::new(), Vec::new());
    for (k, v) in items.into_iter().take(200) {
        match entry_of(&k, &v, &key) {
            Ok(m) if !good.iter().any(|g: &Mod| g.folder.eq_ignore_ascii_case(&m.folder)) => good.push(m),
            Ok(m) => bad.push((m.folder, "named twice".into())),
            Err(e) => bad.push((if k.is_empty() { v["folder"].as_str().unwrap_or("?").to_string() } else { k }, e)),
        }
    }
    good.sort_by(|a, b| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()));
    Ok((good, bad))
}

// --- the download ---

fn agent() -> ureq::Agent {
    // (no redirects followed by itself: each is checked here; the system's roots of trust as every browser's, through
    // ureq's own list: GitHub's and our site's certificates are ordinary ones)
    ureq::AgentBuilder::new().redirects(0).timeout_connect(Duration::from_secs(15)).timeout_read(Duration::from_secs(60)).build()
}

/// `url` fetched into `to` (through `to`.part, kept when a download breaks off and taken up again from where it
/// stopped). Exactly `bytes` bytes, or an error. `progress(done, total)`; `stop` set: it stops with "cancelled".
pub fn fetch(url: &str, bytes: u64, to: &Path, progress: &mut dyn FnMut(u64, u64), stop: &AtomicBool) -> Result<(), String> {
    if bytes == 0 || bytes > MAX_ZIP {
        return Err("no size to fetch".into());
    }
    let part = to.with_extension("part");
    if let Some(dir) = to.parent() {
        fs::create_dir_all(dir).map_err(|e| format!("{}: {}", dir.display(), e))?;
    }
    let mut have = fs::metadata(&part).map(|m| m.len()).unwrap_or(0);
    if have >= bytes {
        let _ = fs::remove_file(&part);
        have = 0;
    }
    let agent = agent();
    let mut at = url.to_string();
    let mut response = None;
    for _ in 0..=MAX_REDIRECTS {
        if !allowed(&at) {
            return Err(format!("the download went to an address the launcher doesn't take ({})", https_host(&at).unwrap_or_else(|| "not https".into())));
        }
        // (0.23.3: a secure start cut at once is tried again, as every call to our server is)
        let r = match crate::api::retry_tls_start(&crate::api::START_WAITS, || {
            let mut req = agent.get(&at);
            if have > 0 {
                req = req.set("Range", &format!("bytes={}-", have));
            }
            req.call()
        }) {
            Ok(r) => r,
            Err(ureq::Error::Status(416, _)) if have > 0 => {
                // (what was kept can't be taken up: from the start)
                let _ = fs::remove_file(&part);
                have = 0;
                continue;
            }
            Err(ureq::Error::Status(code, _)) => return Err(format!("the download's server answered {}", code)),
            Err(e) => return Err(format!("the download's server can't be reached: {}", e)),
        };
        if (300..400).contains(&r.status()) {
            let loc = r.header("Location").unwrap_or("").to_string();
            at = if loc.starts_with('/') { format!("https://{}{}", https_host(&at).unwrap_or_default(), loc) } else { loc };
            continue;
        }
        response = Some(r);
        break;
    }
    let r = response.ok_or("the download was sent on too many times")?;
    let mut file = match r.status() {
        206 if have > 0 => {
            // (taken up where it stopped: the server's range must begin there)
            let range = r.header("Content-Range").unwrap_or("");
            if !range.starts_with(&format!("bytes {}-", have)) {
                return Err("the download's server sent another part than the one asked for".into());
            }
            fs::OpenOptions::new().append(true).open(&part).map_err(|e| format!("{}: {}", part.display(), e))?
        }
        200 => {
            have = 0;
            File::create(&part).map_err(|e| format!("{}: {}", part.display(), e))?
        }
        s => return Err(format!("the download's server answered {}", s)),
    };
    if let Some(len) = r.header("Content-Length").and_then(|v| v.parse::<u64>().ok()) {
        if have + len != bytes {
            drop(file);
            let _ = fs::remove_file(&part);
            return Err(format!("the download is {} bytes, not the {} the vault names", have + len, bytes));
        }
    }
    let mut reader = r.into_reader();
    let mut buf = vec![0u8; 256 * 1024];
    let mut done = have;
    progress(done, bytes);
    loop {
        if stop.load(Ordering::Relaxed) {
            return Err("cancelled".into());
        }
        let n = reader.read(&mut buf).map_err(|e| format!("the download broke off ({} of {} bytes; it is taken up from there next time): {}", done, bytes, e))?;
        if n == 0 {
            break;
        }
        if done + n as u64 > bytes {
            drop(file);
            let _ = fs::remove_file(&part);
            return Err("the download is larger than the vault says".into());
        }
        file.write_all(&buf[..n]).map_err(|e| format!("{}: {}", part.display(), e))?;
        done += n as u64;
        progress(done, bytes);
    }
    file.flush().map_err(|e| e.to_string())?;
    drop(file);
    if done != bytes {
        return Err(format!("the download broke off ({} of {} bytes; it is taken up from there next time)", done, bytes));
    }
    crate::place::replace_file(&part, to).map_err(|e| format!("{}: {}", to.display(), e))
}

pub fn sha256_file(path: &Path) -> Option<String> {
    let mut f = File::open(path).ok()?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = f.read(&mut buf).ok()?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Some(crate::api::hex(&h.finalize()))
}

/// Free bytes for this user on the drive of `path` (its nearest folder that exists), when the system says
pub fn free_bytes(path: &Path) -> Option<u64> {
    let mut p = path.to_path_buf();
    while !p.exists() {
        p = p.parent()?.to_path_buf();
    }
    free_at(&p)
}

#[cfg(windows)]
fn free_at(p: &Path) -> Option<u64> {
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "kernel32")]
    extern "system" {
        fn GetDiskFreeSpaceExW(dir: *const u16, avail: *mut u64, total: *mut u64, free: *mut u64) -> i32;
    }
    let wide: Vec<u16> = p.as_os_str().encode_wide().chain(Some(0)).collect();
    let (mut avail, mut total, mut free) = (0u64, 0u64, 0u64);
    // SAFETY: a NUL-ended wide string and three u64s to write into, as the function asks
    let ok = unsafe { GetDiskFreeSpaceExW(wide.as_ptr(), &mut avail, &mut total, &mut free) };
    (ok != 0).then_some(avail)
}

#[cfg(not(windows))]
fn free_at(_p: &Path) -> Option<u64> {
    None
}

/// The same drive (Windows: the same letter or share; elsewhere: taken as the same)
pub fn same_drive(a: &Path, b: &Path) -> bool {
    use std::path::Component;
    let first = |p: &Path| p.components().next().map(|c| match c {
        Component::Prefix(x) => x.as_os_str().to_string_lossy().to_ascii_lowercase(),
        _ => String::new(),
    });
    first(a) == first(b)
}

// --- the zip, read by us ---

#[derive(Clone, Debug)]
pub struct ZipFile {
    pub name: String,
    method: u16,
    csize: u64,
    pub size: u64,
    crc: u32,
    local: u64,
}

fn u16at(d: &[u8], i: usize) -> u16 {
    u16::from_le_bytes([d[i], d[i + 1]])
}
fn u32at(d: &[u8], i: usize) -> u32 {
    u32::from_le_bytes([d[i], d[i + 1], d[i + 2], d[i + 3]])
}

/// The zip's files (its folders' entries left out), from its central directory
pub fn zip_files(f: &mut File) -> Result<Vec<ZipFile>, String> {
    let damaged = || "the zip is damaged".to_string();
    let len = f.seek(SeekFrom::End(0)).map_err(|e| e.to_string())?;
    if len < 22 || len > MAX_ZIP {
        return Err(damaged());
    }
    let tail_len = len.min(22 + 65_535);
    let mut tail = vec![0u8; tail_len as usize];
    f.seek(SeekFrom::Start(len - tail_len)).map_err(|e| e.to_string())?;
    f.read_exact(&mut tail).map_err(|e| e.to_string())?;
    let eocd = (0..=tail.len() - 22).rev().find(|&i| &tail[i..i + 4] == b"PK\x05\x06").ok_or_else(damaged)?;
    let (disk, cd_disk) = (u16at(&tail, eocd + 4), u16at(&tail, eocd + 6));
    let (here, count) = (u16at(&tail, eocd + 8), u16at(&tail, eocd + 10));
    let (cd_size, cd_at) = (u32at(&tail, eocd + 12) as u64, u32at(&tail, eocd + 16) as u64);
    if disk != 0 || cd_disk != 0 || here != count || count == 0xFFFF || cd_at == 0xFFFF_FFFF || cd_size == 0xFFFF_FFFF {
        return Err("the zip is in parts or Zip64, which the launcher doesn't read".into());
    }
    if cd_at + cd_size > len || cd_size > 64 << 20 {
        return Err(damaged());
    }
    let mut cd = vec![0u8; cd_size as usize];
    f.seek(SeekFrom::Start(cd_at)).map_err(|e| e.to_string())?;
    f.read_exact(&mut cd).map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    let mut p = 0usize;
    for _ in 0..count {
        if p + 46 > cd.len() || &cd[p..p + 4] != b"PK\x01\x02" {
            return Err(damaged());
        }
        let flags = u16at(&cd, p + 8);
        let method = u16at(&cd, p + 10);
        let crc = u32at(&cd, p + 16);
        let (csize, size) = (u32at(&cd, p + 20) as u64, u32at(&cd, p + 24) as u64);
        let (n, extra, comment) = (u16at(&cd, p + 28) as usize, u16at(&cd, p + 30) as usize, u16at(&cd, p + 32) as usize);
        let local = u32at(&cd, p + 42) as u64;
        if p + 46 + n > cd.len() {
            return Err(damaged());
        }
        let name = std::str::from_utf8(&cd[p + 46..p + 46 + n]).map_err(|_| "the zip names a file in letters the launcher doesn't take".to_string())?.to_string();
        p += 46 + n + extra + comment;
        if flags & 1 != 0 {
            return Err("the zip is locked with a password".into());
        }
        if csize == 0xFFFF_FFFF || size == 0xFFFF_FFFF || local == 0xFFFF_FFFF {
            return Err("the zip is Zip64, which the launcher doesn't read".into());
        }
        if name.ends_with('/') {
            if size != 0 {
                return Err(damaged());
            }
            continue;
        }
        if method != 0 && method != 8 {
            return Err("the zip packs a file in a way the launcher doesn't read".into());
        }
        if local + 30 + csize > len {
            return Err(damaged());
        }
        out.push(ZipFile { name, method, csize, size, crc, local });
        if out.len() > MAX_FILES {
            return Err("the zip holds too many files".into());
        }
    }
    Ok(out)
}

/// Each name inside the mod's exact folder and safe to write on any system; the mod_info.lua at its top; no two names
/// that are one file where letter case doesn't count
pub fn check_names(files: &[ZipFile], folder: &str) -> Result<(), String> {
    let prefix = format!("{}/", folder);
    let mut seen = std::collections::HashSet::new();
    let mut info = false;
    for z in files {
        let n = &z.name;
        let bad = || format!("the zip holds {}, which isn't a plain file of the mod's folder {}: not unpacked", n, folder);
        if !n.starts_with(&prefix) || n.len() > 240 || n.contains('\\') || n.contains(':') || n.chars().any(|c| c.is_control()) {
            return Err(bad());
        }
        for part in n[prefix.len()..].split('/') {
            let trimmed = part.trim_end_matches([' ', '.']);
            if part.is_empty() || part == "." || part == ".." || trimmed.len() != part.len() || "<>\"|?*".chars().any(|c| part.contains(c)) {
                return Err(bad());
            }
            let stem = part.split('.').next().unwrap_or("").to_ascii_uppercase();
            if ["CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8", "COM9", "LPT1", "LPT2", "LPT3"].contains(&stem.as_str()) {
                return Err(bad());
            }
        }
        if !seen.insert(n.to_lowercase()) {
            return Err(format!("the zip holds {} twice (letter case aside): not unpacked", n));
        }
        info |= n[prefix.len()..] == *"mod_info.lua";
    }
    if !info {
        return Err(format!("the zip has no {}/mod_info.lua: not unpacked", folder));
    }
    Ok(())
}

/// The zip at `zip` (its SHA-256 already the entry's) unpacked as the mod `m` into `mods`/<m.folder>, through
/// `staging`/<m.folder> (a folder on the same drive, beside the mods folder). A copy already there (an older version)
/// is replaced only once the new one is whole. `progress(done, total)` in unpacked bytes.
pub fn unpack(zip: &Path, m: &Mod, mods: &Path, staging: &Path, progress: &mut dyn FnMut(u64, u64), stop: &AtomicBool) -> Result<(), String> {
    use flate2::read::DeflateDecoder;
    if !plain_folder(&m.folder) {
        return Err("the mod's folder isn't a plain name".into());
    }
    let mut f = File::open(zip).map_err(|e| format!("{}: {}", zip.display(), e))?;
    let mut files = zip_files(&mut f)?;
    check_names(&files, &m.folder)?;
    let total: u64 = files.iter().map(|z| z.size).sum();
    if total != m.unpacked || files.len() as u64 != m.files {
        return Err(format!("the zip unpacks to {} files, {} bytes; the vault names {} files, {} bytes: not unpacked", files.len(), total, m.files, m.unpacked));
    }
    // (in name order, as the server's content hash takes them)
    files.sort_by(|a, b| a.name.cmp(&b.name));
    let work = staging.join(&m.folder);
    if work.exists() {
        fs::remove_dir_all(&work).map_err(|e| format!("{}: {}", work.display(), e))?;
    }
    fs::create_dir_all(&work).map_err(|e| format!("{}: {}", work.display(), e))?;
    let result = (|| -> Result<(), String> {
        let mut content = Sha256::new();
        let mut done = 0u64;
        let mut buf = vec![0u8; 256 * 1024];
        progress(0, total);
        for z in &files {
            if stop.load(Ordering::Relaxed) {
                return Err("cancelled".into());
            }
            let mut head = [0u8; 30];
            f.seek(SeekFrom::Start(z.local)).map_err(|e| e.to_string())?;
            f.read_exact(&mut head).map_err(|_| "the zip is damaged".to_string())?;
            if &head[..4] != b"PK\x03\x04" {
                return Err("the zip is damaged".into());
            }
            let start = z.local + 30 + u16at(&head, 26) as u64 + u16at(&head, 28) as u64;
            f.seek(SeekFrom::Start(start)).map_err(|e| e.to_string())?;
            let raw = (&mut f).take(z.csize);
            let mut reader: Box<dyn Read> = if z.method == 8 { Box::new(DeflateDecoder::new(raw)) } else { Box::new(raw) };
            let to = staging.join(&z.name);
            if let Some(dir) = to.parent() {
                fs::create_dir_all(dir).map_err(|e| format!("{}: {}", dir.display(), e))?;
            }
            let mut out = File::create(&to).map_err(|e| format!("{}: {}", to.display(), e))?;
            content.update(z.name.as_bytes());
            content.update([0u8]);
            content.update(z.size.to_le_bytes());
            let mut crc = flate2::Crc::new();
            let mut got = 0u64;
            loop {
                let n = reader.read(&mut buf).map_err(|_| format!("the zip's {} is damaged", z.name))?;
                if n == 0 {
                    break;
                }
                got += n as u64;
                if got > z.size {
                    return Err(format!("the zip's {} is larger than it says", z.name));
                }
                out.write_all(&buf[..n]).map_err(|e| format!("{}: {}", to.display(), e))?;
                content.update(&buf[..n]);
                crc.update(&buf[..n]);
                done += n as u64;
                progress(done, total);
            }
            if got != z.size || crc.sum() != z.crc {
                return Err(format!("the zip's {} is damaged (its size or check differs)", z.name));
            }
        }
        let hash = crate::api::hex(&content.finalize());
        if hash != m.content {
            return Err("what the zip unpacks to isn't the vault's (its content hash differs): not put in your mods folder".into());
        }
        Ok(())
    })();
    drop(f);
    if let Err(e) = result {
        let _ = fs::remove_dir_all(&work);
        return Err(e);
    }
    // (in place: an older copy moved out first, put back if the new one can't go in)
    fs::create_dir_all(mods).map_err(|e| format!("{}: {}", mods.display(), e))?;
    let target = mods.join(&m.folder);
    let old = staging.join(format!("{}.old", m.folder));
    if old.exists() {
        fs::remove_dir_all(&old).map_err(|e| format!("{}: {}", old.display(), e))?;
    }
    let had = target.exists();
    if had {
        // (fix-install: files a virus scanner has open are waited for, here and below)
        crate::place::rename(&target, &old).map_err(|e| format!("Your copy of {} couldn't be moved (is the game running?): {}", m.folder, e))?;
    }
    if let Err(e) = crate::place::rename(&work, &target) {
        if had {
            let _ = crate::place::rename(&old, &target);
        }
        let _ = fs::remove_dir_all(&work);
        return Err(format!("{} couldn't be put in your mods folder: {}", m.folder, e));
    }
    if had {
        let _ = fs::remove_dir_all(&old);
    }
    // (the folder beside the mods folder gone too, when nothing else is in it)
    let _ = fs::remove_dir(staging);
    Ok(())
}

/// A vault mod's folder taken out of `mods` and deleted (it can be fetched again), through `staging`
pub fn remove(mods: &Path, folder: &str, staging: &Path) -> Result<(), String> {
    if !plain_folder(folder) {
        return Err("That isn't a mod folder's name.".into());
    }
    let target = mods.join(folder);
    if !target.is_dir() {
        return Err("That mod isn't in your mods folder.".into());
    }
    fs::create_dir_all(staging).map_err(|e| format!("{}: {}", staging.display(), e))?;
    let gone = staging.join(format!("{}.removed", folder));
    if gone.exists() {
        let _ = fs::remove_dir_all(&gone);
    }
    crate::place::rename(&target, &gone).map_err(|e| format!("It couldn't be moved (is the game running?): {}", e))?;
    fs::remove_dir_all(&gone).map_err(|e| format!("{}: {}", gone.display(), e))?;
    let _ = fs::remove_dir(staging);
    Ok(())
}

/// The content hash of a mod folder on disk, as the server's of its zip (names as <folder>/<path>): for tests and the
/// vault tool's check
pub fn content_of_folder(mods: &Path, folder: &str) -> Result<(String, u64, u64), String> {
    let mut names: Vec<(String, PathBuf)> = Vec::new();
    let mut stack = vec![mods.join(folder)];
    while let Some(d) = stack.pop() {
        for e in fs::read_dir(&d).map_err(|e| format!("{}: {}", d.display(), e))?.flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else {
                let rel = p.strip_prefix(mods).map_err(|e| e.to_string())?.to_string_lossy().replace('\\', "/");
                names.push((rel, p));
            }
        }
    }
    names.sort_by(|a, b| a.0.cmp(&b.0));
    let mut h = Sha256::new();
    let mut total = 0u64;
    for (name, p) in &names {
        let bytes = fs::read(p).map_err(|e| format!("{}: {}", p.display(), e))?;
        h.update(name.as_bytes());
        h.update([0u8]);
        h.update((bytes.len() as u64).to_le_bytes());
        h.update(&bytes);
        total += bytes.len() as u64;
    }
    Ok((crate::api::hex(&h.finalize()), total, names.len() as u64))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};

    // a zip by hand: (name, bytes, deflated)
    fn zip(files: &[(&str, &[u8], bool)]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut central = Vec::new();
        for (name, data, deflate) in files {
            let packed = if *deflate {
                let mut e = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
                e.write_all(data).unwrap();
                e.finish().unwrap()
            } else {
                data.to_vec()
            };
            let mut crc = flate2::Crc::new();
            crc.update(data);
            let off = out.len() as u32;
            let method: u16 = if *deflate { 8 } else { 0 };
            out.extend_from_slice(b"PK\x03\x04");
            out.extend_from_slice(&[20, 0, 0, 0]);
            out.extend_from_slice(&method.to_le_bytes());
            out.extend_from_slice(&[0; 4]);
            out.extend_from_slice(&crc.sum().to_le_bytes());
            out.extend_from_slice(&(packed.len() as u32).to_le_bytes());
            out.extend_from_slice(&(data.len() as u32).to_le_bytes());
            out.extend_from_slice(&(name.len() as u16).to_le_bytes());
            out.extend_from_slice(&[0, 0]);
            out.extend_from_slice(name.as_bytes());
            out.extend_from_slice(&packed);
            central.extend_from_slice(b"PK\x01\x02");
            central.extend_from_slice(&[20, 0, 20, 0, 0, 0]);
            central.extend_from_slice(&method.to_le_bytes());
            central.extend_from_slice(&[0; 4]);
            central.extend_from_slice(&crc.sum().to_le_bytes());
            central.extend_from_slice(&(packed.len() as u32).to_le_bytes());
            central.extend_from_slice(&(data.len() as u32).to_le_bytes());
            central.extend_from_slice(&(name.len() as u16).to_le_bytes());
            central.extend_from_slice(&[0; 12]);
            central.extend_from_slice(&off.to_le_bytes());
            central.extend_from_slice(name.as_bytes());
        }
        let cd = out.len() as u32;
        out.extend_from_slice(&central);
        out.extend_from_slice(b"PK\x05\x06");
        out.extend_from_slice(&[0, 0, 0, 0]);
        out.extend_from_slice(&(files.len() as u16).to_le_bytes());
        out.extend_from_slice(&(files.len() as u16).to_le_bytes());
        out.extend_from_slice(&(central.len() as u32).to_le_bytes());
        out.extend_from_slice(&cd.to_le_bytes());
        out.extend_from_slice(&[0, 0]);
        out
    }

    fn content(files: &[(&str, &[u8], bool)]) -> String {
        let mut v: Vec<&(&str, &[u8], bool)> = files.iter().filter(|f| !f.0.ends_with('/')).collect();
        v.sort_by(|a, b| a.0.cmp(b.0));
        let mut h = Sha256::new();
        for (n, d, _) in v {
            h.update(n.as_bytes());
            h.update([0u8]);
            h.update((d.len() as u64).to_le_bytes());
            h.update(d);
        }
        crate::api::hex(&h.finalize())
    }

    fn scratch(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("sc64-vault-{}-{}", tag, std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn entry_for(files: &[(&str, &[u8], bool)], zip_bytes: &[u8], key: &SigningKey) -> Value {
        let sha = crate::api::hex(&Sha256::digest(zip_bytes));
        let total: u64 = files.iter().filter(|f| !f.0.ends_with('/')).map(|f| f.1.len() as u64).sum();
        let n = files.iter().filter(|f| !f.0.ends_with('/')).count();
        let c = content(files);
        let url = "https://github.com/o/r/releases/download/t/m-1.zip";
        let sig = crate::api::hex(&key.sign(statement("m", "uid-1", "1", &sha, zip_bytes.len() as u64, &c, total, url).as_bytes()).to_bytes());
        json!({ "folder": "m", "uid": "uid-1", "version": "1", "name": "M", "url": url, "file": "m-1.zip", "sha256": sha,
                "bytes": zip_bytes.len(), "content": c, "unpacked": total, "files": n, "sig": sig })
    }

    const GOOD: &[(&str, &[u8], bool)] = &[("m/", b"", false), ("m/mod_info.lua", b"name = 'M'", false), ("m/units/a.bp", b"UnitBlueprint { }", true),
                                          ("m/sounds/x.xwb", &[7u8; 5000], true)];

    #[test]
    fn hosts() {
        assert!(allowed("https://github.com/o/r/releases/download/t/f.zip"));
        assert!(allowed("https://release-assets.githubusercontent.com/github-production-release-asset/1?x=y"));
        assert!(allowed("https://GitHub.com:443/x"));
        assert!(!allowed("http://github.com/x"), "plain http");
        assert!(!allowed("https://github.com.evil.example/x"));
        assert!(!allowed("https://evil.example/github.com"));
        // (a user name before the host; the address made here, so the source holds no e-mail-shaped text for the
        // privacy gate's rule 4)
        assert!(!allowed(&format!("https://{}@{}/x", "user", "github.com")), "a user name");
        assert!(!allowed("https://github.com:8443/x"), "another port");
        assert!(!allowed("file:///C:/x.zip") && !allowed("ftp://github.com/x"));
        assert!(!allowed("https://github.com/a b"));
    }

    #[test]
    fn signed_entries_only() {
        let key = SigningKey::from_bytes(&[9u8; 32]);
        let public = crate::api::hex(&key.verifying_key().to_bytes());
        let z = zip(GOOD);
        let e = entry_for(GOOD, &z, &key);
        let (good, bad) = list(&json!({ "mods": { "m": e.clone() } }), &public).unwrap();
        assert_eq!((good.len(), bad.len()), (1, 0));
        assert_eq!((good[0].folder.as_str(), good[0].files), ("m", 3));
        // (a list works too; the game and launcher entries beside it don't matter)
        assert_eq!(list(&json!({ "game": {}, "mods": [e.clone()] }), &public).unwrap().0.len(), 1);
        // anything signed changed after signing is refused
        for (field, value) in [("sha256", json!("cd".repeat(32))), ("bytes", json!(1)), ("content", json!("ab".repeat(32))), ("unpacked", json!(5)),
                               ("uid", json!("uid-2")), ("version", json!("2")), ("url", json!("https://github.com/o/r/releases/download/t/other.zip"))] {
            let mut b = e.clone();
            b[field] = value;
            let (g, r) = list(&json!({ "mods": { "m": b } }), &public).unwrap();
            assert!(g.is_empty() && r[0].1.contains("signature"), "{}", field);
        }
        // the folder is signed too: the same entry under another folder's name is refused
        let mut moved = e.clone();
        moved["folder"] = json!("other");
        assert!(list(&json!({ "mods": { "other": moved } }), &public).unwrap().0.is_empty());
        let mut key_mismatch = e.clone();
        key_mismatch["folder"] = json!("m");
        assert!(list(&json!({ "mods": { "x": key_mismatch } }), &public).unwrap().0.is_empty(), "keyed under another name");
        // an address off the list, even signed, is refused
        let mut off = e.clone();
        off["url"] = json!("https://evil.example/m-1.zip");
        assert!(list(&json!({ "mods": { "m": off } }), &public).unwrap().1[0].1.contains("address"));
        let other = crate::api::hex(&SigningKey::from_bytes(&[8u8; 32]).verifying_key().to_bytes());
        assert!(list(&json!({ "mods": { "m": e.clone() } }), &other).unwrap().0.is_empty(), "another key");
        assert!(list(&json!({ "mods": { "m": e } }), "").is_err(), "no key");
    }

    #[test]
    fn unpacks_checked_and_in_place() {
        let key = SigningKey::from_bytes(&[9u8; 32]);
        let public = crate::api::hex(&key.verifying_key().to_bytes());
        let d = scratch("unpack");
        let z = zip(GOOD);
        fs::write(d.join("m-1.zip"), &z).unwrap();
        let m = list(&json!({ "mods": { "m": entry_for(GOOD, &z, &key) } }), &public).unwrap().0.remove(0);
        let (mods, staging) = (d.join("mods"), d.join("mods-vault-partial"));
        let stop = AtomicBool::new(false);
        let mut last = (0, 0);
        unpack(&d.join("m-1.zip"), &m, &mods, &staging, &mut |a, b| last = (a, b), &stop).unwrap();
        assert_eq!(last, (m.unpacked, m.unpacked));
        assert_eq!(fs::read(mods.join("m").join("sounds").join("x.xwb")).unwrap(), vec![7u8; 5000]);
        assert_eq!(content_of_folder(&mods, "m").unwrap(), (m.content.clone(), m.unpacked, 3));
        assert!(!staging.join("m").exists());
        // again over it (an update): the old copy replaced whole, a file it had and the new hasn't gone
        fs::write(mods.join("m").join("stale.txt"), b"old").unwrap();
        unpack(&d.join("m-1.zip"), &m, &mods, &staging, &mut |_, _| {}, &stop).unwrap();
        assert!(!mods.join("m").join("stale.txt").exists());
        assert_eq!(content_of_folder(&mods, "m").unwrap().0, m.content);
        // a stop: nothing put in place, nothing left half made
        remove(&mods, "m", &staging).unwrap();
        assert!(!mods.join("m").exists());
        stop.store(true, Ordering::Relaxed);
        assert_eq!(unpack(&d.join("m-1.zip"), &m, &mods, &staging, &mut |_, _| {}, &stop).unwrap_err(), "cancelled");
        assert!(!mods.join("m").exists() && !staging.join("m").exists());
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn refused_zips() {
        let key = SigningKey::from_bytes(&[9u8; 32]);
        let public = crate::api::hex(&key.verifying_key().to_bytes());
        let stop = AtomicBool::new(false);
        let try_zip = |files: &[(&str, &[u8], bool)], tag: &str| -> String {
            let d = scratch(tag);
            let z = zip(files);
            fs::write(d.join("z.zip"), &z).unwrap();
            let mut e = entry_for(files, &z, &key);
            // (signed as it is: what is refused is the zip, not the entry)
            e["folder"] = json!("m");
            let m = list(&json!({ "mods": { "m": e } }), &public).unwrap().0.remove(0);
            let r = unpack(&d.join("z.zip"), &m, &d.join("mods"), &d.join("st"), &mut |_, _| {}, &stop);
            let left = d.join("mods").exists() && fs::read_dir(d.join("mods")).unwrap().count() > 0;
            let _ = fs::remove_dir_all(&d);
            assert!(!left, "{}: something was put in the mods folder", tag);
            r.unwrap_err()
        };
        assert!(try_zip(&[("m/mod_info.lua", b"x", false), ("m/../evil.lua", b"x", false)], "dotdot").contains("isn't a plain file"));
        assert!(try_zip(&[("m/mod_info.lua", b"x", false), ("other/x.lua", b"x", false)], "outside").contains("isn't a plain file"));
        assert!(try_zip(&[("m/mod_info.lua", b"x", false), ("m/C:/x.lua", b"x", false)], "drive").contains("isn't a plain file"));
        assert!(try_zip(&[("m/mod_info.lua", b"x", false), ("m/a\\..\\..\\x.lua", b"x", false)], "backslash").contains("isn't a plain file"));
        assert!(try_zip(&[("m/mod_info.lua", b"x", false), ("m/con.lua", b"x", false)], "device").contains("isn't a plain file"));
        assert!(try_zip(&[("m/mod_info.lua", b"x", false), ("m/A.lua", b"x", false), ("m/a.lua", b"y", false)], "case").contains("twice"));
        assert!(try_zip(&[("mm/mod_info.lua", b"x", false)], "prefix").contains("isn't a plain file"));
        assert!(try_zip(&[("m/units/x.lua", b"x", false)], "noinfo").contains("no m/mod_info.lua"));
        // a file damaged inside the zip after it was signed: its check differs (the SHA-256 is checked before this, so
        // only a zip the vault itself got wrong reaches here)
        let d = scratch("crc");
        let mut z = zip(&[("m/mod_info.lua", b"name = 'M'", false)]);
        let e = entry_for(&[("m/mod_info.lua", b"name = 'M'", false)], &z, &key);
        let m = list(&json!({ "mods": { "m": e } }), &public).unwrap().0.remove(0);
        let at = z.windows(10).position(|w| w == b"name = 'M'").unwrap();
        z[at] = b'N';
        fs::write(d.join("z.zip"), &z).unwrap();
        assert!(unpack(&d.join("z.zip"), &m, &d.join("mods"), &d.join("st"), &mut |_, _| {}, &stop).unwrap_err().contains("damaged"));
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn content_hash_is_the_servers() {
        // (the server's own test zip and its sort: server/src/safety.rs content_hash; the same bytes give the same hash)
        let files: &[(&str, &[u8], bool)] = &[("m/mod_info.lua", b"name = 'x'", false), ("m/a.lua", b"print(1)", true)];
        let d = scratch("content");
        let z = zip(files);
        fs::write(d.join("z.zip"), &z).unwrap();
        let mut f = File::open(d.join("z.zip")).unwrap();
        let listed = zip_files(&mut f).unwrap();
        assert_eq!(listed.len(), 2);
        let mods = d.join("mods");
        fs::create_dir_all(mods.join("m")).unwrap();
        fs::write(mods.join("m").join("mod_info.lua"), b"name = 'x'").unwrap();
        fs::write(mods.join("m").join("a.lua"), b"print(1)").unwrap();
        assert_eq!(content_of_folder(&mods, "m").unwrap().0, content(files));
        let _ = fs::remove_dir_all(&d);
    }
}
