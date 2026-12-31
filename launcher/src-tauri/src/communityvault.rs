// The community vault, maps AND mods (launcher, 2026-12-19: upload with the vault terms
// and a claim of the right to share it, takedown reports, a lobby notice that offers the vault's copy of what the lobby
// uses). The server side is server/src/community.rs (0.7.7). The page's part is ui/vault.js.
//   cv_info        the terms' version, the address for copyright notices, the licences offered
//   cv_mods        the vault's mods (GET /api/v1/mods)
//   cv_lookup      the vault's approved item for a folder / mod uid / content hash, or "taken out" (a lobby's notice)
//   cv_mine        the player's own uploads, with the reports on them
//   cv_report      a report of an item (copyright, game files, harmful, offensive, broken, other)
//   cv_counter     the uploader's counter-notice to a copyright report
//   cv_withdraw    the uploader takes an item out
//   cv_admin       the admins' tools: reports, restore / hide / remove
//   cv_mod_get     a community mod fetched, its SHA-256 and content hash checked, unpacked into our own mods folder
//   cv_mod_share   a mod of the player's mods folder put in the vault
// Before anything is sent, every file of a shared map or mod is compared with the install's own: a file whose size and
// CRC-32 are those of an entry in the game's gamedata .scd archives is the original game's and is never shared (the
// terms, clause 3.1); programs (.exe, .dll, ...) are refused too.
use crate::online::{api, off, ok, root_of, signed_call, token};
use crate::{find_game, hidden, str_of, App};
use sc64_online::vault::{self, Mod};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::AtomicBool;
use std::sync::Mutex;

/// The version of the upload terms (ui/legal/vault-terms-N.md); the server takes terms=<this>
pub const TERMS_VERSION: &str = "1";
/// The designated agent for copyright notices (U.S. DMCA), in ONE place: the terms (ui/legal/vault-terms-1[.ru].md, as
/// {{AGENT}}), the report and counter-notice windows and the map's licence record all take it from here (cv_info). The same
/// block is in the footer of the project's site (paragraph "copyright"). The agent is a title, not a person's name; no street
/// address or phone is given: if one is added later, add it here and in cv_info.
pub const AGENT_TITLE: &str = "Developer";
pub const AGENT_ORG: &str = "Reforged Alliance";
/// The e-mail for reports and copyright notices
pub const NOTICE_EMAIL: &str = "drexila.reforged@gmail.com";
/// The U.S. Copyright Office's registration of the agent
pub const AGENT_REGISTRATION: &str = "DMCA-1090269";
/// A map's or mod's zip, at most (the server's limit)
const MAX_ZIP: u64 = 64 * 1024 * 1024;
/// The folder's files, at most
const MAX_FILES: usize = 5000;
/// A mod's files unpacked, at most
const MAX_UNPACKED: u64 = 400 * 1024 * 1024;
/// A file smaller than this isn't compared with the original game's: a size and a check of a few bytes say nothing
const MIN_COMPARED: u64 = 64;
const PROGRAMS: [&str; 14] = ["exe", "dll", "bat", "cmd", "com", "msi", "scr", "ps1", "vbs", "vbe", "jar", "lnk", "sys", "pif"];

// --- CRC-32 (the zip's check), so a file can be named by size and check as the game's archives list them ---

fn crc_table() -> &'static [u32; 256] {
    static T: std::sync::OnceLock<[u32; 256]> = std::sync::OnceLock::new();
    T.get_or_init(|| {
        let mut t = [0u32; 256];
        for (i, e) in t.iter_mut().enumerate() {
            let mut c = i as u32;
            for _ in 0..8 {
                c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
            }
            *e = c;
        }
        t
    })
}

pub(crate) fn crc32_of(path: &Path) -> Result<u32, String> {
    let t = crc_table();
    let mut f = fs::File::open(path).map_err(|e| format!("{}: {}", path.display(), e))?;
    let mut buf = vec![0u8; 256 * 1024];
    let mut c = 0xFFFF_FFFFu32;
    loop {
        let n = f.read(&mut buf).map_err(|e| format!("{}: {}", path.display(), e))?;
        if n == 0 {
            break;
        }
        for b in &buf[..n] {
            c = t[((c ^ *b as u32) & 0xFF) as usize] ^ (c >> 8);
        }
    }
    Ok(c ^ 0xFFFF_FFFF)
}

/// The (CRC-32, size) of every file in one zip's central directory (an .scd is a zip); folders and empty files left out
pub(crate) fn zip_checks(path: &Path) -> Result<Vec<(u32, u64)>, String> {
    let mut f = fs::File::open(path).map_err(|e| format!("{}: {}", path.display(), e))?;
    let len = f.seek(SeekFrom::End(0)).map_err(|e| e.to_string())?;
    if len < 22 {
        return Ok(Vec::new());
    }
    let tail_len = len.min(22 + 65_535);
    let mut tail = vec![0u8; tail_len as usize];
    f.seek(SeekFrom::Start(len - tail_len)).map_err(|e| e.to_string())?;
    f.read_exact(&mut tail).map_err(|e| e.to_string())?;
    let Some(eocd) = (0..=tail.len() - 22).rev().find(|&i| &tail[i..i + 4] == b"PK\x05\x06") else { return Ok(Vec::new()) };
    let u16at = |d: &[u8], i: usize| u16::from_le_bytes([d[i], d[i + 1]]) as usize;
    let u32at = |d: &[u8], i: usize| u32::from_le_bytes([d[i], d[i + 1], d[i + 2], d[i + 3]]);
    let count = u16at(&tail, eocd + 10);
    let (cd_size, cd_at) = (u32at(&tail, eocd + 12) as u64, u32at(&tail, eocd + 16) as u64);
    if cd_at + cd_size > len || cd_size > 128 << 20 {
        return Ok(Vec::new());
    }
    let mut cd = vec![0u8; cd_size as usize];
    f.seek(SeekFrom::Start(cd_at)).map_err(|e| e.to_string())?;
    f.read_exact(&mut cd).map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    let mut p = 0usize;
    for _ in 0..count {
        if p + 46 > cd.len() || &cd[p..p + 4] != b"PK\x01\x02" {
            break;
        }
        let (crc, size) = (u32at(&cd, p + 16), u32at(&cd, p + 24) as u64);
        let (n, extra, comment) = (u16at(&cd, p + 28), u16at(&cd, p + 30), u16at(&cd, p + 32));
        p += 46 + n + extra + comment;
        if size >= MIN_COMPARED {
            out.push((crc, size));
        }
    }
    Ok(out)
}

/// What the install's own archives hold: (CRC-32, size) of each file in gamedata/*.scd
fn install_index(game: &Path) -> Result<HashSet<(u32, u64)>, String> {
    let dir = game.join("gamedata");
    let mut set = HashSet::new();
    let mut found = 0;
    for e in fs::read_dir(&dir).map_err(|e| format!("{}: {}", dir.display(), e))?.flatten() {
        let p = e.path();
        if p.extension().map_or(false, |x| x.eq_ignore_ascii_case("scd")) {
            found += 1;
            set.extend(zip_checks(&p)?);
        }
    }
    if found == 0 {
        return Err(format!("{} holds no .scd archives.", dir.display()));
    }
    Ok(set)
}

fn files_of(dir: &Path) -> Result<Vec<(String, PathBuf, u64)>, String> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in fs::read_dir(&d).map_err(|e| format!("{}: {}", d.display(), e))?.flatten() {
            let p = e.path();
            let md = e.metadata().map_err(|e| format!("{}: {}", p.display(), e))?;
            if md.is_dir() {
                stack.push(p);
            } else if md.is_file() {
                let rel = p.strip_prefix(dir).map_err(|e| e.to_string())?.to_string_lossy().replace('\\', "/");
                out.push((rel, p, md.len()));
            }
            if out.len() > MAX_FILES {
                return Err(format!("That folder holds more than {} files.", MAX_FILES));
            }
        }
    }
    out.sort();
    Ok(out)
}

/// A folder's files all checked: no program, and none that is a file of the original game (by size and CRC-32 against
/// the install's archives). Ok: (files, bytes). Err: a sentence for the player.
pub(crate) fn check_folder(root: &Path, dir: &Path, what: &str) -> Result<(usize, u64), String> {
    let files = files_of(dir)?;
    let total: u64 = files.iter().map(|f| f.2).sum();
    if total > MAX_UNPACKED {
        return Err(format!("That {} is {} MB unpacked: the vault takes {} MB at most.", what, total >> 20, MAX_UNPACKED >> 20));
    }
    for (rel, _, _) in &files {
        if let Some(ext) = rel.rsplit('.').next() {
            if rel.contains('.') && PROGRAMS.contains(&ext.to_ascii_lowercase().as_str()) {
                return Err(format!("{} is a program: maps and mods hold no programs, so this {} can't be shared.", rel, what));
            }
        }
    }
    let game = find_game(Some(root)).map(|(d, _)| d).ok_or("The launcher can't find your game's folder to check that this isn't the original game's files: set it in Settings first.")?;
    let index = install_index(&game)?;
    for (rel, p, size) in &files {
        if *size >= MIN_COMPARED && index.contains(&(crc32_of(p)?, *size)) {
            return Err(format!("{} is a file of the original game (the same size and check as one in your game's archives): the {} can't be shared with it inside.", rel, what));
        }
    }
    Ok((files.len(), total))
}

fn valid_mod_folder(f: &str) -> bool {
    vault::plain_folder(f)
}

// --- the commands ---

#[tauri::command]
pub fn cv_info() -> Value {
    json!({ "ok": true, "terms_version": TERMS_VERSION, "email": NOTICE_EMAIL,
            "agent": { "title": AGENT_TITLE, "org": AGENT_ORG, "email": NOTICE_EMAIL, "registration": AGENT_REGISTRATION },
            "licences": crate::mapmaker::EDIT_CHOICES.iter().map(|c| json!({ "id": c.0, "name": c.1, "what": c.2 })).collect::<Vec<_>>() })
}

fn q(s: &str) -> String {
    crate::extras::q(s)
}

/// The server's switches and terms: { uploads: whether players may upload (off: only admins add), version, email, ... }.
/// A server without the vault answers with an error: the page then offers no uploads.
#[tauri::command]
pub async fn cv_status(app: tauri::State<'_, App>) -> Result<Value, String> {
    let root = root_of(&app)?;
    off(move || ok(signed_call(&root, "GET", "/api/v1/vault/terms", None))).await
}

/// What an admin's addition says of where it came from: { orig_author, licence_name, source_url, none } as the server's
/// query ("none": a map made here, which has no original to credit). Empty for a player's upload.
pub(crate) fn credit_query(c: &Value) -> String {
    if c.is_null() {
        return String::new();
    }
    if c["none"] == true {
        return "&credit=none".into();
    }
    let mut s = String::new();
    for k in ["orig_author", "licence_name", "source_url"] {
        let v = str_of(c, k).trim();
        if !v.is_empty() {
            s.push_str(&format!("&{}={}", k, q(v)));
        }
    }
    s
}

#[tauri::command]
pub async fn cv_mods(app: tauri::State<'_, App>, search: String) -> Result<Value, String> {
    let root = root_of(&app)?;
    off(move || {
        let mut r = ok(signed_call(&root, "GET", &format!("/api/v1/mods?q={}", q(search.trim())), None));
        crate::vaultupdates::mark_old(&mut r, "mods"); // (TODO 309)
        r
    })
    .await
}

/// { kind: "map"|"mod", folder?, uid?, version?, content? } -> { item, hidden }
#[tauri::command]
pub async fn cv_lookup(app: tauri::State<'_, App>, query: Value) -> Result<Value, String> {
    let root = root_of(&app)?;
    off(move || {
        let mut path = format!("/api/v1/vault/lookup?kind={}", q(str_of(&query, "kind")));
        for k in ["folder", "uid", "version", "content"] {
            let v = str_of(&query, k).trim();
            if !v.is_empty() {
                path.push_str(&format!("&{}={}", k, q(v)));
            }
        }
        ok(signed_call(&root, "GET", &path, None))
    })
    .await
}

#[tauri::command]
pub async fn cv_mine(app: tauri::State<'_, App>) -> Result<Value, String> {
    let root = root_of(&app)?;
    off(move || ok(signed_call(&root, "GET", "/api/v1/vault/mine", None))).await
}

#[tauri::command]
pub async fn cv_report(app: tauri::State<'_, App>, id: i64, body: Value) -> Result<Value, String> {
    let root = root_of(&app)?;
    off(move || ok(signed_call(&root, "POST", &format!("/api/v1/vault/{}/report", id), Some(&body)))).await
}

#[tauri::command]
pub async fn cv_counter(app: tauri::State<'_, App>, id: i64, body: Value) -> Result<Value, String> {
    let root = root_of(&app)?;
    off(move || ok(signed_call(&root, "POST", &format!("/api/v1/vault/{}/counter", id), Some(&body)))).await
}

#[tauri::command]
pub async fn cv_withdraw(app: tauri::State<'_, App>, id: i64) -> Result<Value, String> {
    let root = root_of(&app)?;
    off(move || ok(signed_call(&root, "POST", &format!("/api/v1/vault/{}/withdraw", id), None))).await
}

/// The admins' vault tools: action "reports" ({ all? }) or "action" ({ id, action: restore|hide|remove, note })
#[tauri::command]
pub async fn cv_admin(app: tauri::State<'_, App>, action: String, body: Value) -> Result<Value, String> {
    let root = root_of(&app)?;
    off(move || {
        ok(match action.as_str() {
            "reports" => signed_call(&root, "GET", &format!("/api/v1/admin/vault/reports{}", if body["all"] == true { "?all=1" } else { "" }), None),
            "action" => signed_call(&root, "POST", &format!("/api/v1/admin/vault/{}/action", body["id"].as_i64().unwrap_or(0)), Some(&body)),
            _ => Err("That isn't one of the admins' tools.".into()),
        })
    })
    .await
}

/// A mod's zip from the server to `to`; its SHA-256
pub(crate) fn mod_file(root: &Path, id: i64, to: &Path) -> Result<[u8; 32], String> {
    api(root)?.download(&format!("/api/v1/mods/{}/file", id), Some(&token(root)?), to, &mut |_, _| {})
}

/// (TODO 245) One community mod at a time, from the download to its place in our folder: two of the same item would write the same
/// zip and .part (a lobby's notice, the vault page and an update can all ask). The second waits; nothing here waits for the page
static FETCH: Mutex<()> = Mutex::new(());

/// The mod's zip fetched, checked against `m`, unpacked into our folder; the zip is deleted whatever happens. `wrong`: the sentence when
/// it isn't the vault's. Gives modcopies::unpack's sentence
pub(crate) fn fetch_mod(root: &Path, id: i64, m: &Mod, wrong: &str, download: impl FnOnce(&Path, i64, &Path) -> Result<[u8; 32], String>) -> Result<String, String> {
    let _one = FETCH.lock().unwrap_or_else(|e| e.into_inner());
    let zip = root.join("launcher").join("cache").join("vault").join(format!("mod-{}.zip", id));
    let done = download(root, id, &zip).and_then(|sha| {
        if sc64_online::api::hex(&sha) != m.sha256 {
            return Err(wrong.to_string());
        }
        // (and the record the lobby's mod check reads: this copy's uid, version and content hash)
        crate::modcopies::unpack(root, &zip, m, &mut |_, _| {}, &AtomicBool::new(false))
    });
    let _ = fs::remove_file(&zip);
    let _ = fs::remove_file(zip.with_extension("part"));
    done
}

/// A community mod into our own mods folder (TODO 245: never into the player's; an older copy of ours is replaced; another mod of that folder name is kept in mods-removed, "aside" says so): its zip fetched, the SHA-256 the vault names checked, the files
/// unpacked as the mod vault's are (names inside the folder, sizes, CRC-32, the content hash), put in place in one move
#[tauri::command]
pub async fn cv_mod_get(app: tauri::State<'_, App>, id: i64) -> Result<Value, String> {
    let root = root_of(&app)?;
    off(move || {
        ok((|| {
            let list = signed_call(&root, "GET", "/api/v1/mods?q=", None)?;
            let m = list["mods"].as_array().and_then(|l| l.iter().find(|m| m["id"].as_i64() == Some(id)).cloned()).ok_or("That mod isn't in the vault.")?;
            if str_of(&m, "status") != "approved" {
                return Err("That mod isn't approved in the vault.".into());
            }
            let folder = str_of(&m, "folder").to_string();
            if !valid_mod_folder(&folder) {
                return Err("The vault names a folder the launcher doesn't take.".into());
            }
            let version = if str_of(&m, "version_text").is_empty() { m["version"].to_string() } else { str_of(&m, "version_text").to_string() };
            let item = Mod {
                folder: folder.clone(),
                uid: str_of(&m, "uid").to_string(),
                version: version.clone(),
                name: str_of(&m, "name").to_string(),
                authors: str_of(&m, "author").to_string(),
                description: str_of(&m, "description").to_string(),
                licence: str_of(&m, "licence").to_string(),
                source: String::new(),
                page: String::new(),
                url: String::new(),
                file: String::new(),
                sha256: str_of(&m, "sha256").to_string(),
                bytes: m["bytes"].as_u64().unwrap_or(0),
                content: str_of(&m, "content").to_string(),
                unpacked: m["unpacked"].as_u64().unwrap_or(0),
                files: m["files"].as_u64().unwrap_or(0),
                sig: String::new(),
            };
            let aside = fetch_mod(&root, id, &item, "The mod fetched isn't the vault's (its SHA-256 differs).", mod_file)?;
            Ok(json!({ "folder": folder, "name": item.name, "aside": aside }))
        })())
    })
    .await
}

/// One mod of the player's mods folder put in the vault: { folder, permission, note, description, licence, terms, rights }.
/// The terms' version and the claim of the right to share must be given; the files are checked first (cv_check).
#[tauri::command]
pub async fn cv_mod_share(app: tauri::State<'_, App>, req: Value) -> Result<Value, String> {
    let root = root_of(&app)?;
    off(move || ok(mod_share(&root, &req))).await
}

fn accepted(req: &Value) -> Result<(), String> {
    if str_of(req, "terms") != TERMS_VERSION {
        return Err("Accept the vault's upload terms first.".into());
    }
    if req["rights"] != true {
        return Err("Tick that you made this or have the right to share it.".into());
    }
    Ok(())
}

fn licence_ok(licence: &str) -> bool {
    licence.is_empty() || crate::mapmaker::edit_choice(licence).is_some()
}

pub(crate) fn mod_share(root: &Path, req: &Value) -> Result<Value, String> {
    accepted(req)?;
    let licence = str_of(req, "licence");
    if !licence_ok(licence) {
        return Err("That isn't one of the licences offered.".into());
    }
    let folder = str_of(req, "folder").to_string();
    if !valid_mod_folder(&folder) {
        return Err("A mod can be shared when its folder's name is letters, digits and . _ - only (no spaces): rename the folder first.".into());
    }
    let (permission, note) = (str_of(req, "permission"), str_of(req, "note").trim());
    if permission != "author" && permission != "allowed" {
        return Err("Say whether you made this mod or its author allows sharing it.".into());
    }
    if permission == "allowed" && note.chars().count() < 4 {
        return Err("Say where its author allows sharing it (a link, or their words).".into());
    }
    // (TODO 268: the player's own, in our folder or, while it is used, the shared one; before one that a vault or a lobby gave)
    let mods = crate::player_mods_folder(root)?;
    let own = crate::modcopies::own_dir(&mods);
    let mut at = vec![own.join(&folder)];
    if crate::folders::shared_on(root, "mods") {
        at.insert(if req["ours"] == true { 1 } else { 0 }, mods.join(&folder));
    }
    let dir = at.iter().find(|d| d.join("mod_info.lua").is_file()).unwrap_or(&at[0]).clone();
    let info = fs::read_to_string(dir.join("mod_info.lua")).map_err(|_| "Only a mod in your own mods folder, with a mod_info.lua, can be shared.".to_string())?;
    let fields = crate::mod_info_fields(&info);
    let text = |k: &str| fields.get(k).map(|v| crate::vaultmods::version_text(Some(v))).unwrap_or_default();
    let (uid, name) = (text("uid"), text("name"));
    if uid.is_empty() {
        return Err("The mod's mod_info.lua has no uid: it can't be listed without one.".into());
    }
    let author = if text("author").is_empty() { str_of(req, "author").trim().to_string() } else { text("author") };
    if author.is_empty() {
        return Err("Name the mod's author.".into());
    }
    check_folder(root, &dir, "mod")?;
    let when = crate::mapmaker::now_text();
    // (the licence's record, among the mod's files in the zip; the mod's own folder is only read, TODO 268)
    let record = crate::mapmaker::licence_file(&folder, &author, permission, note, licence, &when);
    let sent = crate::folders::to_send(root, &dir, &record)?;
    let tmp = root.join("launcher").join("cache").join("vault").join("upload-mod.zip");
    fs::create_dir_all(tmp.parent().unwrap()).map_err(|e| e.to_string())?;
    let _ = fs::remove_file(&tmp);
    let mut c = Command::new(crate::diag::tar_exe());
    c.arg("-a").arg("-c").arg("-f").arg(crate::diag::tar_path(&tmp)).arg("-C").arg(crate::diag::tar_path(sent.parent().unwrap())).arg(sent.file_name().unwrap());
    let o = hidden(&mut c).output().map_err(|e| format!("tar.exe: {}", e));
    let _ = fs::remove_dir_all(sent.parent().unwrap());
    let o = o?;
    if !o.status.success() {
        return Err(format!("The mod couldn't be zipped: {}", crate::diag::text_of(&o.stderr).trim()));
    }
    let bytes = fs::read(&tmp).map_err(|e| e.to_string())?;
    let _ = fs::remove_file(&tmp);
    if bytes.len() as u64 > MAX_ZIP {
        return Err(format!("That mod zips to {} MB: the vault takes {} MB at most.", bytes.len() >> 20, MAX_ZIP >> 20));
    }
    // (the zip as a player would unpack it: checked here, so what is sent can be downloaded again)
    {
        let probe = tmp.with_extension("check.zip");
        fs::write(&probe, &bytes).map_err(|e| e.to_string())?;
        let result = (|| {
            let mut f = fs::File::open(&probe).map_err(|e| e.to_string())?;
            let files = vault::zip_files(&mut f)?;
            vault::check_names(&files, &folder)
        })();
        let _ = fs::remove_file(&probe);
        result.map_err(|e| format!("The mod's files can't be shared as they are: {}", e))?;
    }
    let description: String = {
        let d = str_of(req, "description").trim().to_string();
        (if d.is_empty() { text("description") } else { d }).chars().take(1000).collect()
    };
    let path = format!("/api/v1/mods?folder={}&name={}&author={}&permission={}&note={}&description={}&licence={}&terms={}&rights=1{}", q(&folder), q(&name), q(&author), q(permission), q(note), q(&description), q(licence), TERMS_VERSION, credit_query(&req["credit"]));
    let (api, token) = (api(root)?, token(root)?);
    let v = api.post_bytes(&path, &token, &bytes)?;
    let id = v["id"].as_i64().ok_or("The server didn't say the mod's number.")?;
    Ok(json!({ "id": id, "status": v["status"], "bytes": bytes.len() }))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    fn scratch(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("sc64-cv-{}-{}", tag, std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    // a zip by hand with the real CRC-32 of each file (stored)
    pub(crate) fn zip(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut central = Vec::new();
        for (name, data) in files {
            let mut c = 0xFFFF_FFFFu32;
            for b in *data {
                c = crc_table()[((c ^ *b as u32) & 0xFF) as usize] ^ (c >> 8);
            }
            let crc = c ^ 0xFFFF_FFFF;
            let off = out.len() as u32;
            out.extend_from_slice(b"PK\x03\x04");
            out.extend_from_slice(&[20, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
            out.extend_from_slice(&crc.to_le_bytes());
            out.extend_from_slice(&(data.len() as u32).to_le_bytes());
            out.extend_from_slice(&(data.len() as u32).to_le_bytes());
            out.extend_from_slice(&(name.len() as u16).to_le_bytes());
            out.extend_from_slice(&[0, 0]);
            out.extend_from_slice(name.as_bytes());
            out.extend_from_slice(data);
            central.extend_from_slice(b"PK\x01\x02");
            central.extend_from_slice(&[20, 0, 20, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
            central.extend_from_slice(&crc.to_le_bytes());
            central.extend_from_slice(&(data.len() as u32).to_le_bytes());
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

    #[test]
    fn an_admins_credit_goes_in_the_query_and_a_players_upload_has_none() {
        assert_eq!(credit_query(&Value::Null), "");
        assert_eq!(credit_query(&json!({ "none": true })), "&credit=none");
        let c = credit_query(&json!({ "orig_author": "Some One", "licence_name": "CC BY-SA 4.0", "source_url": "https://example.org/x?a=1&b=2" }));
        assert_eq!(c, "&orig_author=Some%20One&licence_name=CC%20BY-SA%204.0&source_url=https%3A%2F%2Fexample.org%2Fx%3Fa%3D1%26b%3D2");
        assert_eq!(credit_query(&json!({ "orig_author": " ", "licence_name": "" })), "", "empty parts are left out");
    }

    // (TODO 245) Two pages' presses at once, and an update: the made-up server writes the .part slowly, as a real download does
    #[test]
    fn community_mods_come_one_at_a_time() {
        use sha2::{Digest, Sha256};
        use std::io::Write;
        use std::sync::atomic::{AtomicUsize, Ordering};
        let root = scratch("one");
        fs::create_dir_all(root.join("launcher").join("content")).unwrap();
        fs::write(root.join("launcher").join("content").join("player-mods.json"),
                  json!({ "manifest_version": 1, "id": "player-mods", "name": "Your mods folder", "kind": "mods", "version": "", "path": "{project}/docs/mods", "location": "/mods" }).to_string()).unwrap();
        fs::create_dir_all(root.join("docs").join("mods")).unwrap();
        let made = |folder: &str, uid: &str| {
            let info = format!("name = \"{}\"\nuid = \"{}\"\nversion = 1\n", folder, uid);
            let body = folder.repeat(9000);
            let files = [(format!("{}/hook/a.lua", folder), body.into_bytes()), (format!("{}/mod_info.lua", folder), info.into_bytes())];
            let mut h = Sha256::new();
            let src = root.join("src").join(folder);
            fs::create_dir_all(src.join("hook")).unwrap();
            for (n, b) in &files {
                fs::write(root.join("src").join(n), b).unwrap();
            }
            let bytes = zip(&files.iter().map(|(n, b)| (n.as_str(), b.as_slice())).collect::<Vec<_>>());
            h.update(&bytes);
            let sha: [u8; 32] = h.finalize().into();
            let m = Mod {
                folder: folder.into(), uid: uid.into(), version: "1".into(), name: folder.into(), authors: String::new(), description: String::new(), licence: String::new(),
                source: String::new(), page: String::new(), url: String::new(), file: String::new(), sha256: sc64_online::api::hex(&sha), bytes: bytes.len() as u64,
                content: vault::content_of_folder(&root.join("src"), folder).unwrap().0, unpacked: files.iter().map(|f| f.1.len() as u64).sum(), files: 2, sig: String::new(),
            };
            (m, bytes, sha)
        };
        let (a, b) = (made("One", "one"), made("Two", "two"));
        let (running, most) = (AtomicUsize::new(0), AtomicUsize::new(0));
        let results: Vec<Result<String, String>> = std::thread::scope(|s| {
            let jobs: Vec<_> = [(7, &a), (7, &a), (8, &b), (7, &a), (8, &b)].into_iter().map(|(id, (m, bytes, sha))| {
                let (root, running, most) = (&root, &running, &most);
                s.spawn(move || fetch_mod(root, id, m, "wrong", |_, _, to| {
                    most.fetch_max(running.fetch_add(1, Ordering::SeqCst) + 1, Ordering::SeqCst);
                    let part = to.with_extension("part");
                    fs::create_dir_all(to.parent().unwrap()).unwrap();
                    let r = (|| -> std::io::Result<()> {
                        let mut f = fs::File::create(&part)?;
                        for piece in bytes.chunks(bytes.len() / 8 + 1) {
                            f.write_all(piece)?;
                            std::thread::sleep(std::time::Duration::from_millis(10));
                        }
                        drop(f);
                        fs::rename(&part, to)
                    })();
                    running.fetch_sub(1, Ordering::SeqCst);
                    r.map(|_| *sha).map_err(|e| e.to_string())
                }))
            }).collect();
            jobs.into_iter().map(|j| j.join().unwrap()).collect()
        });
        assert!(results.iter().all(|r| r.as_deref() == Ok("")), "every one ends well: {:?}", results);
        assert_eq!(most.load(Ordering::SeqCst), 1, "never two downloads at once");
        let own = root.join("docs").join("mods-reforged");
        for (m, folder) in [(&a.0, "One"), (&b.0, "Two")] {
            assert_eq!(vault::content_of_folder(&own, folder).unwrap().0, m.content, "whole");
        }
        assert_eq!(fs::read_dir(root.join("launcher").join("cache").join("vault")).unwrap().count(), 0, "no zip and no .part left");
        assert!(!root.join("docs").join("mods-removed").exists() && !root.join("docs").join("mods-vault-new").exists());
        // (one that ended badly, a panic too, holds nobody up)
        let _ = std::panic::catch_unwind(|| fetch_mod(&root, 7, &a.0, "wrong", |_, _, _| panic!("made up")));
        assert_eq!(fetch_mod(&root, 7, &a.0, "wrong", |_, _, _| Ok([0; 32])), Err("wrong".to_string()));
        assert_eq!(fetch_mod(&root, 7, &a.0, "wrong", |_, _, _| Err("off".into())), Err("off".to_string()));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn crc_is_the_zips() {
        let d = scratch("crc");
        fs::write(d.join("a.bin"), b"123456789").unwrap();
        assert_eq!(crc32_of(&d.join("a.bin")).unwrap(), 0xCBF4_3926, "the standard check value");
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn archive_listing_and_the_original_files_found() {
        let d = scratch("scd");
        let game = d.join("game");
        fs::create_dir_all(game.join("gamedata")).unwrap();
        let original: Vec<u8> = (0..300u32).map(|i| (i * 7 % 251) as u8).collect();
        fs::write(game.join("gamedata").join("units.scd"), zip(&[("units/a.bp", &original), ("tiny.txt", b"x"), ("units/b.bp", b"another file of the game that is long enough to count, which takes some words more")])).unwrap();
        let list = zip_checks(&game.join("gamedata").join("units.scd")).unwrap();
        assert_eq!(list.len(), 2, "the tiny file is left out: {:?}", list);
        let index = install_index(&game).unwrap();
        assert!(install_index(&d.join("nothing")).is_err());
        // (a mod folder with one of those files inside it, and one with none)
        let own = d.join("mods").join("Mine");
        fs::create_dir_all(own.join("hook")).unwrap();
        fs::write(own.join("mod_info.lua"), b"name = 'Mine'\nuid = 'u'\nversion = 1\nauthor = 'Me'\n").unwrap();
        fs::write(own.join("hook").join("x.lua"), b"print('mine, all mine, and long enough to be compared by the check')").unwrap();
        for (rel, p, size) in files_of(&own).unwrap() {
            assert!(!(size >= MIN_COMPARED && index.contains(&(crc32_of(&p).unwrap(), size))), "{} is not the game's", rel);
        }
        fs::write(own.join("hook").join("stolen.bp"), &original).unwrap();
        let hits: Vec<String> = files_of(&own).unwrap().into_iter().filter(|(_, p, size)| *size >= MIN_COMPARED && index.contains(&(crc32_of(p).unwrap(), *size))).map(|f| f.0).collect();
        assert_eq!(hits, vec!["hook/stolen.bp".to_string()]);
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn a_share_needs_the_terms_and_the_claim() {
        assert!(accepted(&json!({ "terms": "1", "rights": true })).is_ok());
        assert!(accepted(&json!({ "terms": "", "rights": true })).is_err());
        assert!(accepted(&json!({ "terms": "1" })).is_err());
        assert!(accepted(&json!({ "terms": "1", "rights": false })).is_err());
        assert!(licence_ok("") && licence_ok("cc-by-sa-4.0") && licence_ok("cc-by-nc-sa-4.0") && !licence_ok("gpl"));
        assert!(valid_mod_folder("Cool_Mod-2.1") && !valid_mod_folder("Cool Mod") && !valid_mod_folder("../x") && !valid_mod_folder(".hid"));
        let r = mod_share(Path::new("."), &json!({ "folder": "Cool Mod", "terms": "1", "rights": true, "permission": "author" }));
        assert!(r.unwrap_err().contains("rename the folder"));
    }
}
