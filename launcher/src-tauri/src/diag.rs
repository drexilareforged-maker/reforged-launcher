// Launcher 0.18.3: what went wrong, said with a code, and how a player tells us.
//   Every failure the launcher can name comes back to the page as "RF-NNN|detail" (launcher/ui/errors.js has the
//   codes, their titles, what to try and the guide steps, in English and Russian); the page never guesses from words.
//   Updates and downloads go over three routes in order: our server (16500, its certificate pinned), the website
//   (reforgedalliance.com on 443, public certificates) and GitHub's latest release. Trust is the same on each: the
//   manifest's update-key signature and each file's SHA-256 and size (sc64_online::update).
//   After a good game install, launcher/state/game-installed.json: a game program that is gone later was taken away
//   (RF-404: an antivirus' quarantine, almost always), not "never installed".
//   A launch is watched for a few seconds: a game that ends at once says why (RF-502/503/504).
//   The report: what this PC and its network look like to the launcher, collected when Report is pressed and shown
//   whole before anything is sent; sent only on Send (POST /api/v1/reports, on 16500 then the website), or saved.
//   The launcher's own log: launcher/logs/launcher-<day>.log (routes, installs, launches, the errors shown).
// Commands: launch_watch, pc_facts, diag_note, report_collect, report_send, report_save, content_file,
// content_file_path, routes_info.
use crate::online::{account, config, root_of};
use crate::{fail, find_game, hidden, load_dir, source_of, str_of, App, Base};
use sc64_online::api::{self, code_of, coded, Api};
use sc64_online::update;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const SITE: &str = "https://reforgedalliance.com";
const GITHUB_RELEASE: &str = "https://github.com/drexilareforged-maker/Reforged-Alliance/releases/latest/download";
const GITHUB_API: &str = "https://api.github.com";
const GITHUB_WEB: &str = "https://github.com";
const PROBE: Duration = Duration::from_secs(5);

// --- Windows: free space, code pages ---

#[cfg(windows)]
#[link(name = "kernel32")]
extern "system" {
    fn GetDiskFreeSpaceExW(dir: *const u16, free_to_caller: *mut u64, total: *mut u64, total_free: *mut u64) -> i32;
    fn GetOEMCP() -> u32;
    fn GetACP() -> u32;
    fn MultiByteToWideChar(cp: u32, flags: u32, s: *const u8, n: i32, w: *mut u16, wn: i32) -> i32;
}

/// The bytes free to this user on the drive of `p` (the nearest folder of it that is there). SC64_TEST_FREE_BYTES
/// stands in for a full disk in the tests.
pub fn free_bytes(p: &Path) -> Option<u64> {
    if let Some(v) = std::env::var("SC64_TEST_FREE_BYTES").ok().and_then(|v| v.trim().parse().ok()) {
        return Some(v);
    }
    let mut d = p;
    while !d.exists() {
        d = d.parent()?;
    }
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        let w: Vec<u16> = d.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
        let (mut free, mut total, mut all) = (0u64, 0u64, 0u64);
        if unsafe { GetDiskFreeSpaceExW(w.as_ptr(), &mut free, &mut total, &mut all) } != 0 {
            return Some(free);
        }
    }
    None
}

/// "C:" of a path
pub fn drive_of(p: &Path) -> String {
    let s = p.display().to_string();
    let s = s.strip_prefix(r"\\?\").unwrap_or(&s);
    if s.len() >= 2 && s.as_bytes()[1] == b':' { s[..2].to_ascii_uppercase() } else { s.split(['\\', '/']).take(4).collect::<Vec<_>>().join("\\") }
}

pub fn size_text(b: u64) -> String {
    if b >= 1 << 30 { format!("{:.1} GB", b as f64 / (1u64 << 30) as f64) } else { format!("{:.0} MB", (b as f64 / 1048576.0).max(1.0)) }
}

fn decode_cp(bytes: &[u8], cp: u32) -> Option<String> {
    #[cfg(windows)]
    unsafe {
        if bytes.is_empty() {
            return Some(String::new());
        }
        let n = MultiByteToWideChar(cp, 0, bytes.as_ptr(), bytes.len() as i32, std::ptr::null_mut(), 0);
        if n <= 0 {
            return None;
        }
        let mut w = vec![0u16; n as usize];
        MultiByteToWideChar(cp, 0, bytes.as_ptr(), bytes.len() as i32, w.as_mut_ptr(), n);
        return Some(String::from_utf16_lossy(&w));
    }
    #[allow(unreachable_code)]
    None
}

/// A program's output as text: UTF-8 when it is that, else in the code page among `pages` whose reading has the most
/// letters (a Russian Windows' console programs print in CP866, its error messages in CP1251)
pub fn text_in(bytes: &[u8], pages: &[u32]) -> String {
    if let Ok(s) = std::str::from_utf8(bytes) {
        return s.to_string();
    }
    let score = |s: &str| s.chars().filter(|c| !c.is_ascii()).map(|c| if c.is_alphabetic() { 1i64 } else { -1 }).sum::<i64>();
    pages.iter().filter_map(|&cp| decode_cp(bytes, cp)).max_by_key(|s| score(s)).unwrap_or_else(|| String::from_utf8_lossy(bytes).into_owned())
}

/// A hidden program's output (stdout or stderr) as text, this PC's own code pages tried
pub fn text_of(bytes: &[u8]) -> String {
    #[cfg(windows)]
    let pages = unsafe { [GetOEMCP(), GetACP()] };
    #[cfg(not(windows))]
    let pages = [65001u32, 65001];
    text_in(bytes, &pages)
}

// --- time ---

fn now_secs() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// "2026-12-10 13:45:02" (UTC) of seconds since 1970
pub fn utc_text(secs: i64) -> String {
    let days = secs.div_euclid(86400);
    let s = secs.rem_euclid(86400);
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}", y, m, d, s / 3600, s % 3600 / 60, s % 60)
}

// --- the launcher's own log ---

fn log_dir(root: &Path) -> PathBuf {
    root.join("launcher").join("logs")
}

/// A line in launcher/logs/launcher-<UTC day>.log (the ten newest days kept). Never passwords or the sign-in token:
/// only what the launcher did and what failed.
pub fn log(root: &Path, line: &str) {
    use std::io::Write;
    let dir = log_dir(root);
    if fs::create_dir_all(&dir).is_err() {
        return;
    }
    let now = utc_text(now_secs());
    let file = dir.join(format!("launcher-{}.log", &now[..10]));
    let fresh = !file.exists();
    if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(&file) {
        let _ = writeln!(f, "{} {}", &now[11..], line.replace(['\r', '\n'], " "));
    }
    if fresh {
        let mut all: Vec<PathBuf> = fs::read_dir(&dir).into_iter().flatten().flatten().map(|e| e.path())
            .filter(|p| p.file_name().map_or(false, |n| n.to_string_lossy().starts_with("launcher-"))).collect();
        all.sort();
        let n = all.len();
        for old in all.into_iter().take(n.saturating_sub(10)) {
            let _ = fs::remove_file(old);
        }
    }
}

// --- names taken out ---

/// A text with this PC's own names taken out: the Windows user name (in every path, as <user>) and the PC's name
pub fn mask(text: &str) -> String {
    mask_in(text, std::env::var("USERPROFILE").ok().as_deref())
}

fn mask_in(text: &str, profile: Option<&str>) -> String {
    let mut t = text.to_string();
    if let Some(profile) = profile.map(|p| p.to_string()) {
        let p = Path::new(&profile);
        if let (Some(parent), Some(_)) = (p.parent(), p.file_name()) {
            let masked = parent.join("<user>").display().to_string();
            for form in [profile.clone(), profile.replace('\\', "/")] {
                if form.len() > 3 {
                    // (any case: Windows' paths are spelt both ways)
                    let lower = t.to_lowercase();
                    let needle = form.to_lowercase();
                    let mut out = String::with_capacity(t.len());
                    let mut i = 0;
                    while let Some(k) = lower[i..].find(&needle) {
                        out.push_str(&t[i..i + k]);
                        out.push_str(&if form.contains('/') { masked.replace('\\', "/") } else { masked.clone() });
                        i += k + needle.len();
                    }
                    out.push_str(&t[i..]);
                    t = out;
                }
            }
        }
    }
    crate::extras2::scrubbed(&t)
}

// --- the routes for updates and downloads ---

pub struct Route {
    pub name: &'static str,
    pub api: Api,
    github: bool,
}

impl Route {
    fn manifest_path(&self) -> &'static str {
        if self.github { "/manifest.json" } else { "/api/v1/updates" }
    }
    fn file_path(&self, file: &str) -> String {
        if self.github { format!("/{}", file) } else { format!("/files/{}", file) }
    }
}

#[derive(Default)]
struct RouteLog {
    last_used: String,
    results: BTreeMap<String, String>,
    interceptor: String,
}

static ROUTES: Mutex<Option<RouteLog>> = Mutex::new(None);

fn note_route(name: &str, ok: bool, what: &str) {
    let mut g = ROUTES.lock().unwrap();
    let r = g.get_or_insert_with(RouteLog::default);
    let now = utc_text(now_secs());
    r.results.insert(name.to_string(), format!("{} {} ({} UTC)", if ok { "ok" } else { "failed" }, what, &now[11..]));
    if ok {
        r.last_used = name.to_string();
    }
}

fn note_interceptor(issuer: &str) {
    let mut g = ROUTES.lock().unwrap();
    g.get_or_insert_with(RouteLog::default).interceptor = issuer.to_string();
}

fn route_value(key: &str, env: &str, default: &str, file: &Value) -> String {
    std::env::var(env).ok().filter(|v| !v.trim().is_empty()).unwrap_or_else(|| {
        let v = str_of(file, key).trim().to_string();
        if v.is_empty() { default.to_string() } else { v }
    })
}

fn online_file(root: &Path) -> Value {
    fs::read_to_string(root.join("launcher").join("online.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(Value::Null)
}

/// The website (SC64_SITE, online.json "site"), GitHub's latest release (SC64_GITHUB, online.json "github_release"),
/// GitHub's API and web (the report's tests): "off" leaves one out
pub fn site_base(root: &Path) -> String {
    route_value("site", "SC64_SITE", SITE, &online_file(root))
}
fn github_base(root: &Path) -> String {
    route_value("github_release", "SC64_GITHUB", GITHUB_RELEASE, &online_file(root))
}

/// The system's own proxy for web pages, when Windows has one set (Internet Options), as an HTTP proxy's address
pub fn system_proxy() -> Option<String> {
    let text = crate::reg_query(&["HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Internet Settings"])?;
    let mut enabled = false;
    let mut server = String::new();
    for line in text.lines() {
        let t = line.trim();
        if t.starts_with("ProxyEnable") {
            enabled = t.ends_with("0x1");
        }
        if let Some((n, v)) = crate::reg_line(line) {
            if n.eq_ignore_ascii_case("ProxyServer") {
                server = v;
            }
        }
    }
    api::proxy_from(enabled, &server)
}

/// The routes in order; those that can't be made (no pin, an address that isn't HTTPS) are left out, said in `skipped`
pub fn update_routes(root: &Path) -> (Vec<Route>, Vec<(String, String)>) {
    update_routes_timed(root, Duration::from_secs(10), Duration::from_secs(45))
}

/// The same with the connect and read timeouts given (launcher 0.20.4, PR-79: the check made at start and by the Check for
/// updates button gives each route a few seconds, not the downloads' 10 and 45)
pub fn update_routes_timed(root: &Path, connect: Duration, read: Duration) -> (Vec<Route>, Vec<(String, String)>) {
    let mut out = Vec::new();
    let mut skipped = Vec::new();
    // (relay3) our server on the route in use: the main address, or the mirror chosen when it cannot be reached
    match crate::online::api_timed(root, connect, read) {
        Ok(a) => out.push(Route { name: "16500", api: a, github: false }),
        Err(e) => skipped.push(("16500".to_string(), e)),
    }
    let proxy = system_proxy();
    for (name, base, github) in [("site", site_base(root), false), ("github", github_base(root), true)] {
        if base.eq_ignore_ascii_case("off") {
            continue;
        }
        match Api::public(&base, proxy.as_deref(), connect, read) {
            Ok(a) => out.push(Route { name, api: a, github }),
            Err(e) => skipped.push((name.to_string(), e)),
        }
    }
    (out, skipped)
}

/// One code for every route failing: the manifest's signature refused anywhere (RF-206), an interception (RF-203), a
/// server busy (RF-205), no name lookup on any named route and the address not reached (RF-201: no internet), another
/// TLS failure (RF-204), else out of reach (RF-202)
pub fn overall(codes: &[(&str, &str)]) -> &'static str {
    let any = |c: &str| codes.iter().any(|(_, x)| *x == c);
    if codes.is_empty() {
        return "RF-202";
    }
    if any("RF-206") {
        return "RF-206";
    }
    if any("RF-203") {
        return "RF-203";
    }
    if any("RF-205") {
        return "RF-205";
    }
    let named: Vec<&&str> = codes.iter().filter(|(r, _)| *r != "16500").map(|(_, c)| c).collect();
    if !named.is_empty() && named.iter().all(|c| **c == "RF-201") && codes.iter().all(|(r, c)| *r != "16500" || *c == "RF-202" || *c == "RF-201") {
        return "RF-201";
    }
    if any("RF-204") {
        return "RF-204";
    }
    "RF-202"
}

fn host_port(base: &str) -> Option<(String, u16)> {
    let rest = base.split("://").nth(1)?;
    let hp = rest.split('/').next()?;
    let default = if base.starts_with("https") { 443 } else { 80 };
    match hp.rsplit_once(':') {
        Some((h, p)) if !hp.starts_with('[') => Some((h.to_string(), p.parse().ok()?)),
        _ => Some((hp.to_string(), default)),
    }
}

// A TLS failure: the certificate this PC is shown in the server's place, looked at once more without the pin
fn whose_cert(base: &str) -> String {
    let Some((h, p)) = host_port(base) else { return String::new() };
    match api::peek_cert(&h, p, PROBE) {
        Ok(seen) => {
            if !seen.issuer.is_empty() {
                note_interceptor(&seen.issuer);
            }
            format!(" (the certificate seen: SHA-256 {}, issued by \"{}\")", seen.sha256, seen.issuer)
        }
        Err(_) => String::new(),
    }
}

/// The signed manifest from the first route that gives one whole: the manifest, the route's index, every try's result.
/// Err: one code for all of them, and the tries.
pub fn fetch_manifest(root: &Path, routes: &[Route], key: &str) -> Result<(Value, usize, Vec<Value>), (String, Vec<Value>)> {
    let mut tries = Vec::new();
    let mut codes: Vec<(&str, String)> = Vec::new();
    let mut details = Vec::new();
    for (i, r) in routes.iter().enumerate() {
        let t0 = Instant::now();
        let got = r.api.call("GET", r.manifest_path(), None, None);
        let ms = t0.elapsed().as_millis() as u64;
        let res = got.and_then(|m| {
            // (each entry that is there must be the update key's: a route that hands out another isn't taken)
            for kind in ["game", "launcher"] {
                if let Err(e) = update::entry(&m, kind, key) {
                    return Err(coded("RF-206", format!("the {} entry: {}", kind, e)));
                }
            }
            Ok(m)
        });
        match res {
            Ok(m) => {
                note_route(r.name, true, &format!("update list, {} ms", ms));
                log(root, &format!("update list from route {} ({} ms)", r.name, ms));
                tries.push(json!({ "route": r.name, "ok": true, "ms": ms }));
                return Ok((m, i, tries));
            }
            Err(e) => {
                let code = code_of(&e).unwrap_or("RF-202").to_string();
                let mut detail = e.split_once('|').map(|x| x.1.to_string()).unwrap_or(e.clone());
                if code == "RF-203" || code == "RF-204" {
                    detail.push_str(&whose_cert(r.api.base()));
                }
                note_route(r.name, false, &format!("{} {}", code, detail));
                log(root, &format!("update list: route {} failed after {} ms: {} {}", r.name, ms, code, mask(&detail)));
                tries.push(json!({ "route": r.name, "ok": false, "code": code, "detail": mask(&detail), "ms": ms }));
                details.push(format!("{}: {} {}", r.name, code, detail));
                codes.push((r.name, code));
            }
        }
    }
    let pairs: Vec<(&str, &str)> = codes.iter().map(|(r, c)| (*r, c.as_str())).collect();
    let code = overall(&pairs);
    Err((coded(code, if details.is_empty() { "no route to the server is set up".to_string() } else { details.join("; ") }), tries))
}

/// Bytes a download and its install need on the drive (the game build unpacked is about three times its zip; the one
/// before is kept beside it)
pub fn space_needed(kind: &str, bytes: u64, have: u64) -> u64 {
    let rest = bytes.saturating_sub(have);
    if kind == "game" { rest + bytes * 3 + (64 << 20) } else { rest + (16 << 20) }
}

/// RF-303 when the drive of `at` hasn't room for `need` bytes
pub fn check_space(at: &Path, need: u64) -> Result<(), String> {
    space_verdict(free_bytes(at), at, need)
}

fn space_verdict(free: Option<u64>, at: &Path, need: u64) -> Result<(), String> {
    match free {
        Some(free) if free < need => Err(coded("RF-303", format!("needs {} on {}, {} free", size_text(need), drive_of(at), size_text(free)))),
        _ => Ok(()),
    }
}

// (0.23.25, TODO 338) A download that breaks off goes on by itself on the same route, from where it stopped, as long as each try
// brings AGAIN_BYTES more; until now each route had one try and the player had to press again. A line that is gone for a moment
// after such a break is waited for (AGAIN_WAITS). Server 0.9.10, the website and GitHub send the rest; an older server the whole
// file again, which then brings no more than before and ends this.
const AGAIN_BYTES: u64 = 1 << 20;
const AGAIN_MOST: u32 = 60;
const AGAIN_WAITS: [Duration; 3] = [Duration::from_secs(2), Duration::from_secs(5), Duration::from_secs(10)];

/// `one`: a try of the download into `part`, Ok or the coded error
pub(crate) fn going_on(part: &Path, waits: &[Duration], say: &mut dyn FnMut(&str), one: &mut dyn FnMut() -> Result<[u8; 32], String>) -> Result<[u8; 32], String> {
    let have = || fs::metadata(part).map(|m| m.len()).unwrap_or(0);
    let (mut again, mut missed) = (0, 0);
    loop {
        let before = have();
        let err = match one() {
            Ok(sha) => return Ok(sha),
            Err(e) => e,
        };
        let code = code_of(&err).unwrap_or("").to_string();
        if code == "RF-301" && again < AGAIN_MOST && have() >= before + AGAIN_BYTES {
            again += 1;
            missed = 0;
            say(&format!("broke off at {} bytes, going on ({})", have(), again));
            std::thread::sleep(waits.first().copied().unwrap_or_default());
        } else if again > 0 && missed < waits.len() && (code == "RF-301" || code == "RF-202") {
            say(&format!("the line is gone ({}), waiting for it", code));
            std::thread::sleep(waits[missed]);
            missed += 1;
        } else {
            return Err(err);
        }
    }
}

/// A file the signed manifest names, downloaded over the routes (the one that gave the manifest first, then the others
/// in order), each copy checked by its SHA-256 and size; a part that broke off is carried on by the next try
pub fn download_entry(root: &Path, routes: &[Route], first: usize, e: &update::Entry, to: &Path, progress: &mut dyn FnMut(u64, Option<u64>)) -> Result<(), String> {
    if crate::sha256_hex(to).as_deref() == Some(e.sha256.as_str()) {
        return Ok(());
    }
    let mut order: Vec<usize> = vec![first];
    order.extend((0..routes.len()).filter(|&i| i != first));
    let mut codes: Vec<(&str, String)> = Vec::new();
    let mut details = Vec::new();
    for i in order {
        let Some(r) = routes.get(i) else { continue };
        let t0 = Instant::now();
        let got = going_on(&to.with_extension("part"), &AGAIN_WAITS, &mut |what| log(root, &format!("{} from route {}: {}", e.file, r.name, what)),
                           &mut || r.api.download_from(&r.file_path(&e.file), None, to, true, &mut *progress));
        let ms = t0.elapsed().as_millis() as u64;
        let err = match got {
            Ok(sha) => {
                let size = fs::metadata(to).map(|m| m.len()).unwrap_or(0);
                if api::hex(&sha) == e.sha256 && size == e.bytes {
                    note_route(r.name, true, &format!("{} downloaded, {} ms", e.file, ms));
                    log(root, &format!("{} downloaded from route {} ({} bytes, {} ms), SHA-256 matches", e.file, r.name, size, ms));
                    return Ok(());
                }
                let _ = fs::remove_file(to);
                coded("RF-302", format!("from route {}: SHA-256 {}, {} bytes; published: {}, {} bytes. It was deleted, nothing was installed.", r.name, api::hex(&sha), size, e.sha256, e.bytes))
            }
            Err(err) => err,
        };
        let code = code_of(&err).unwrap_or("RF-202").to_string();
        note_route(r.name, false, &format!("{} {}", code, err.split_once('|').map(|x| x.1).unwrap_or(&err)));
        log(root, &format!("{}: route {} failed after {} ms: {}", e.file, r.name, ms, mask(&err)));
        // (this PC's own disk or folder: another route won't help)
        if code == "RF-303" || code == "RF-304" {
            return Err(err);
        }
        details.push(format!("{}: {}", r.name, err.split_once('|').map(|x| x.1).unwrap_or(&err)));
        codes.push((r.name, code));
    }
    let any = |c: &str| codes.iter().any(|(_, x)| x == c);
    let code = if any("RF-302") { "RF-302" } else if any("RF-301") { "RF-301" } else {
        let pairs: Vec<(&str, &str)> = codes.iter().map(|(r, c)| (*r, c.as_str())).collect();
        overall(&pairs)
    };
    Err(coded(code, details.join("; ")))
}

#[tauri::command]
pub fn routes_info() -> Value {
    let g = ROUTES.lock().unwrap();
    match g.as_ref() {
        Some(r) => json!({ "lastUsed": r.last_used, "results": r.results, "interceptor": r.interceptor }),
        None => json!({ "lastUsed": "", "results": {}, "interceptor": "" }),
    }
}

// --- the game build installed, and gone ---

fn marker_file(root: &Path) -> PathBuf {
    root.join("launcher").join("state").join("game-installed.json")
}

pub fn game_exe(root: &Path) -> PathBuf {
    root.join("releases").join("play").join("build-ui").join("moho64ui.exe")
}

/// launcher/state/game-installed.json: the build, its program's size and SHA-256, when
pub fn write_marker(root: &Path, build: &str, how: &str) {
    let exe = game_exe(root);
    let v = json!({
        "build": build, "exe_bytes": fs::metadata(&exe).map(|m| m.len()).unwrap_or(0),
        "exe_sha256": crate::sha256_hex(&exe).unwrap_or_default(), "time": format!("{} UTC", utc_text(now_secs())), "how": how,
    });
    let f = marker_file(root);
    let _ = fs::create_dir_all(f.parent().unwrap());
    let _ = fs::write(&f, serde_json::to_string_pretty(&v).unwrap_or_default());
}

pub fn marker(root: &Path) -> Option<Value> {
    serde_json::from_str(&fs::read_to_string(marker_file(root)).ok()?).ok()
}

/// RF-404: the game's program is gone while this copy had it installed (the marker, or the build's own VERSION.json
/// still there: an install puts the whole build in place at once)
pub fn game_vanished(root: &Path) -> Option<String> {
    let exe = game_exe(root);
    if exe.is_file() {
        return None;
    }
    let m = marker(root);
    let version = root.join("releases").join("play").join("VERSION.json").is_file();
    if m.is_none() && !version {
        return None;
    }
    let said = m.map(|m| format!(" (build {} installed {}, {} bytes)", str_of(&m, "build"), str_of(&m, "time"), m["exe_bytes"])).unwrap_or_default();
    Some(coded("RF-404", format!("{} is gone{}", exe.display(), said)))
}

// --- tar.exe, curl.exe ---

/// Windows' own tar.exe (System32's: not one a folder on PATH could put first). SC64_TAR stands in (the tests).
pub fn tar_exe() -> PathBuf {
    if let Ok(t) = std::env::var("SC64_TAR") {
        return PathBuf::from(t);
    }
    let sys = PathBuf::from(std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into())).join("System32").join("tar.exe");
    if sys.is_file() { sys } else { PathBuf::from("tar.exe") }
}

/// A hidden program run to its end: Err(its own failure to start), Ok(exit code, stdout, stderr as text)
pub fn run(c: &mut Command) -> Result<(Option<i32>, String, String), std::io::Error> {
    let o = hidden(c).output()?;
    Ok((o.status.code(), text_of(&o.stdout), text_of(&o.stderr)))
}

/// tar.exe unpacking `zip` into `into`: RF-401 when it can't run or fails (its own words kept), RF-303 when the disk
/// filled up.
/// (fix-install, a player's report under Wine: "tar.exe could not be run: program not found") When tar.exe can't do it, the
/// launcher's own reader does (mapfix::unzip_package). Ok: what tar.exe said then, for the log; "" when it did it.
pub fn untar(zip: &Path, into: &Path) -> Result<String, String> {
    untar_or_own(&tar_exe(), zip, into)
}

pub(crate) fn untar_or_own(tar: &Path, zip: &Path, into: &Path) -> Result<String, String> {
    let Err(e) = untar_by(tar, zip, into) else { return Ok(String::new()) };
    if code_of(&e) == Some("RF-303") {
        return Err(e);
    }
    let said = e.split_once('|').map(|x| x.1).unwrap_or(&e).to_string();
    match crate::mapfix::unzip_package(zip, into) {
        Ok(()) => Ok(said),
        Err(own) => {
            let full = own.contains("(os error 112)") || own.contains("(os error 39)");
            Err(coded(if full { "RF-303" } else { "RF-401" }, format!("{}. The launcher's own reader: {}", said, own)))
        }
    }
}

/// tar.exe was there and started (an exit code below 0 is Windows' own: a program that could not start)
pub fn tar_ran(o: &std::io::Result<std::process::Output>) -> bool {
    matches!(o, Ok(o) if o.status.code().map_or(false, |c| c >= 0))
}

/// [fixlaunch] (0.23.3) A path as Windows' tar.exe can be given it. tar.exe reads its command line in the PC's ANSI code page, so
/// a folder with letters that page lacks (a Cyrillic user name on an English Windows, Documents under it) came to it as
/// question marks and "Failed to open ...\?????.zip" (found by test here: ANSI 1252, a Cyrillic folder). The same path by its
/// short (8.3) name is plain ASCII: used when the path has other letters, it exists (or, for a file to be made, its folder does
/// and its own name is plain) and the volume keeps short names (the system drive does). Else the path as it is, and tar's own
/// words follow.
pub fn tar_path(p: &Path) -> PathBuf {
    let plain = |q: &Path| q.to_string_lossy().is_ascii();
    if plain(p) {
        return p.to_path_buf();
    }
    if let Some(s) = short_path(p).filter(|s| plain(s)) {
        return s;
    }
    if let (Some(dir), Some(name)) = (p.parent(), p.file_name()) {
        if name.to_string_lossy().is_ascii() {
            if let Some(s) = short_path(dir).filter(|s| plain(s)) {
                return s.join(name);
            }
        }
    }
    p.to_path_buf()
}

#[cfg(windows)]
fn short_path(p: &Path) -> Option<PathBuf> {
    #[link(name = "kernel32")]
    extern "system" {
        fn GetShortPathNameW(long: *const u16, short: *mut u16, len: u32) -> u32;
    }
    use std::os::windows::ffi::OsStrExt;
    let wide: Vec<u16> = p.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
    let mut buf = vec![0u16; 1024];
    let n = unsafe { GetShortPathNameW(wide.as_ptr(), buf.as_mut_ptr(), buf.len() as u32) } as usize;
    (n > 0 && n < buf.len()).then(|| PathBuf::from(String::from_utf16_lossy(&buf[..n])))
}
#[cfg(not(windows))]
fn short_path(_p: &Path) -> Option<PathBuf> {
    None
}

fn untar_by(tar: &Path, zip: &Path, into: &Path) -> Result<(), String> {
    let mut c = Command::new(tar);
    c.arg("-xf").arg(tar_path(zip)).arg("-C").arg(tar_path(into));
    match run(&mut c) {
        Err(e) => Err(coded("RF-401", format!("Windows' tar.exe ({}) could not be run: {}", tar.display(), e))),
        Ok((Some(0), _, _)) => Ok(()),
        Ok((code, _, err)) => {
            let low = err.to_lowercase();
            let full = low.contains("no space") || low.contains("not enough space") || low.contains("disk full") || low.contains("недостаточно места");
            Err(coded(if full { "RF-303" } else { "RF-401" }, format!("tar.exe ended with {}: {}", code.map(|c| c.to_string()).unwrap_or("no code".into()), err.trim())))
        }
    }
}

/// curl.exe's exit codes as words (the shader compiler's download)
pub fn curl_meaning(code: i32) -> &'static str {
    match code {
        2 => "curl couldn't start the download (an option this curl doesn't know)",
        5 => "the proxy's name couldn't be looked up",
        6 => "the server's name couldn't be looked up (DNS)",
        7 => "couldn't connect to the server",
        18 => "the file came only in part",
        22 => "the server answered with an HTTP error",
        23 => "couldn't write the file (disk full, or the folder is blocked)",
        28 => "it timed out",
        35 => "the secure connection failed (TLS/schannel)",
        47 => "too many redirects",
        52 => "the server answered nothing",
        56 => "the connection broke while receiving",
        60 => "the server's certificate isn't trusted on this PC",
        _ => "curl failed",
    }
}

/// The shader compiler's archive (or another content's) fetched by curl.exe into `partial`: Ok, or why (curl's code,
/// meaning and its own words)
pub fn curl_fetch(url: &str, partial: &Path) -> Result<(), String> {
    let full = ["--ssl-revoke-best-effort", "--retry", "3", "--retry-all-errors", "--retry-delay", "2", "--connect-timeout", "20"];
    let mut last = String::new();
    for extra in [&full[..], &["--connect-timeout", "20"][..]] {
        let _ = fs::remove_file(partial);
        let mut c = Command::new("curl.exe");
        c.args(["-L", "--fail", "--silent", "--show-error", "--proto", "=https,file"]).args(extra).arg("-o").arg(partial).arg(url);
        match run(&mut c) {
            Err(e) => return Err(format!("Windows' curl.exe could not be run: {}", e)),
            Ok((Some(0), _, _)) => return Ok(()),
            Ok((code, _, err)) => {
                let code = code.unwrap_or(-1);
                // (curl's own words on one line: its last try's, and how many it made)
                let said: Vec<&str> = err.lines().map(str::trim).filter(|l| l.starts_with("curl:")).collect();
                let words = match said.len() {
                    0 => err.split_whitespace().collect::<Vec<_>>().join(" "),
                    1 => said[0].to_string(),
                    n => format!("{} ({} tries)", said[n - 1], n),
                };
                last = format!("curl: {} (exit {}): {}", curl_meaning(code), code, words);
                // (an older curl, as Windows 10 1803's: the newer options left out, once)
                if code == 2 && err.to_lowercase().contains("unknown") {
                    continue;
                }
                return Err(last);
            }
        }
    }
    Err(last)
}

/// The second try: the launcher's own HTTP client (public certificates; the system's proxy when one is set)
pub fn own_fetch(url: &str, to: &Path) -> Result<(), String> {
    let api = Api::public(url, system_proxy().as_deref(), Duration::from_secs(20), Duration::from_secs(60))?;
    api.download_from("", None, to, false, &mut |_, _| {}).map(|_| ())
}

// --- a launch, watched ---

struct Launched {
    child: Arc<Mutex<Child>>,
    at: Instant,
    log: Option<PathBuf>,
}

static LAUNCHED: Mutex<Option<Launched>> = Mutex::new(None);

pub fn keep_launch(child: Arc<Mutex<Child>>, log: Option<PathBuf>) {
    *LAUNCHED.lock().unwrap() = Some(Launched { child, at: Instant::now(), log });
}

/// This launcher closes it itself (briefing.rs): its end is no fault to tell
pub fn forget_launch(child: &Arc<Mutex<Child>>) {
    let mut g = LAUNCHED.lock().unwrap();
    if g.as_ref().is_some_and(|l| Arc::ptr_eq(&l.child, child)) {
        *g = None;
    }
}

/// The code a game's log and its exit code say: RF-505 a map the game can't read, RF-504 the graphics card or driver
/// (Direct3D 12 refused), RF-503 a crash or an error line, RF-502 Windows ended it at once (a DLL missing, blocked)
pub fn launch_verdict(exit: Option<i32>, log: &str) -> Option<String> {
    let errors: Vec<&str> = log.lines().filter(|l| l.starts_with("error:")).collect();
    let low = log.to_lowercase();
    // [launch3] (0.20.3, PR-82) exit code 4 = the game's own word (ui/app/main.cpp since ui-70): its menus could not be set
    // up (uimain.SetupUI failed); named as such, with the log's last error lines, whatever else the log holds.
    if exit == Some(4) {
        let last = errors.iter().rev().take(2).cloned().collect::<Vec<_>>().join(" / ");
        return Some(coded("RF-506", format!("the game could not set up its menus; please send a problem report (exit code 4){}", if last.is_empty() { String::new() } else { format!(": {}", last) })));
    }
    // [launch2] (0.20.3, PR-59) A map the game can't read is the map's fault, said as such (RF-505), never the card's:
    // until 0.20.2 "unsupported scmap version" was shown as RF-504 "Graphics card not supported" to a GTX 1060's owner,
    // because "feature level" was looked for in the whole log, and every log has it in the card's report
    // ("info: render: card: ... feature level 12_1"); now only in the error lines.
    if let Some(map) = errors.iter().rev().find(|e| { let l = e.to_lowercase(); l.contains("cannot load map") || l.contains("scmap") }) {
        return Some(coded("RF-505", map.to_string()));
    }
    let error_low = errors.join("\n").to_lowercase();
    if low.contains("d3d12createdevice failed") || low.contains("0x887a0004") || error_low.contains("feature level") {
        return Some(coded("RF-504", errors.iter().rev().take(3).cloned().collect::<Vec<_>>().join(" / ")));
    }
    if log.contains("error: crash: ") {
        return Some(coded("RF-503", errors.iter().rev().take(3).cloned().collect::<Vec<_>>().join(" / ")));
    }
    let code = exit?;
    if code == 0 {
        return None;
    }
    let ucode = code as u32;
    let what = match ucode {
        0xC0000135 => "a DLL the game needs is missing (0xC0000135)".to_string(),
        0xC000007B => "a DLL of the wrong kind (0xC000007B)".to_string(),
        0xC0000139 => "a DLL lacks what the game needs (0xC0000139)".to_string(),
        0xC0000005 => "the game crashed (0xC0000005)".to_string(),
        0xC0000022 => "access was denied: an antivirus or Windows blocked it (0xC0000022)".to_string(),
        _ => format!("exit code {} (0x{:08X})", code, ucode),
    };
    if !errors.is_empty() || ucode == 0xC0000005 {
        return Some(coded("RF-503", format!("{}{}", what, if errors.is_empty() { String::new() } else { format!(": {}", errors.iter().rev().take(3).cloned().collect::<Vec<_>>().join(" / ")) })));
    }
    Some(coded("RF-502", format!("the game ended at once: {}", what)))
}

/// The last launch, watched for up to 8 s from its start: { running } or { exited, code, verdict }
#[tauri::command]
pub async fn launch_watch(app: tauri::State<'_, App>) -> Result<Value, String> {
    let root = root_of(&app)?;
    loop {
        let (done, at, log_path) = {
            let mut g = LAUNCHED.lock().unwrap();
            let Some(l) = g.as_mut() else { return Ok(json!({ "ok": true, "none": true })) };
            let exit = l.child.lock().unwrap().try_wait().ok().flatten();
            (exit, l.at, l.log.clone())
        };
        if let Some(status) = done {
            let text = log_path.as_deref().map(|p| crate::tail(p, 64 * 1024)).unwrap_or_default();
            let verdict = launch_verdict(status.code(), &text);
            *LAUNCHED.lock().unwrap() = None;
            if let Some(v) = &verdict {
                log(&root, &format!("the game ended after {} ms: {}", at.elapsed().as_millis(), mask(v)));
            }
            return Ok(json!({ "ok": true, "exited": true, "code": status.code(), "ms": at.elapsed().as_millis() as u64, "verdict": verdict }));
        }
        if at.elapsed() > Duration::from_secs(8) {
            return Ok(json!({ "ok": true, "running": true }));
        }
        std::thread::sleep(Duration::from_millis(250));
    }
}

// --- facts about this PC (the problem window's steps and the report) ---

const FACTS_PS: &str = r#"$ErrorActionPreference = 'SilentlyContinue'
[Console]::OutputEncoding = [Text.Encoding]::UTF8
$o = [ordered]@{}
$cv = Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion'
$o.product = $cv.ProductName; $o.display = $cv.DisplayVersion; $o.build = $cv.CurrentBuildNumber; $o.ubr = $cv.UBR
$o.bits64 = [Environment]::Is64BitOperatingSystem
$o.ui = (Get-UICulture).Name; $o.culture = (Get-Culture).Name; $o.locale = (Get-WinSystemLocale).Name
$cp = Get-ItemProperty 'HKLM:\SYSTEM\CurrentControlSet\Control\Nls\CodePage'; $o.acp = $cp.ACP; $o.oemcp = $cp.OEMCP
$o.tz = (Get-Date).ToString('zzz'); $o.tzName = [TimeZoneInfo]::Local.Id
$o.av = @(Get-CimInstance -Namespace root/SecurityCenter2 -ClassName AntiVirusProduct | ForEach-Object { [ordered]@{ name = $_.displayName; state = [int64]$_.productState } })
try { $o.cfa = [int](Get-MpPreference -ErrorAction Stop).EnableControlledFolderAccess } catch { $o.cfa = $null }
$is = Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Internet Settings'
$o.proxyOn = [bool]$is.ProxyEnable; $o.proxyAuto = [bool]$is.AutoConfigURL
$wh = (Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Internet Settings\Connections').WinHttpSettings
$o.winhttp = if ($wh -and $wh.Length -gt 8) { ($wh[8] -band 2) -ne 0 } else { $false }
$o.cpu = @(Get-CimInstance Win32_Processor | ForEach-Object { [ordered]@{ name = "$($_.Name)".Trim(); cores = $_.NumberOfCores; threads = $_.NumberOfLogicalProcessors } })
$o.ram = [int64](Get-CimInstance Win32_ComputerSystem).TotalPhysicalMemory
$mem = @{}
Get-ChildItem 'HKLM:\SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}' | ForEach-Object { $p = Get-ItemProperty $_.PSPath; if ($p.DriverDesc -and $p.'HardwareInformation.qwMemorySize') { $mem[$p.DriverDesc] = [int64]$p.'HardwareInformation.qwMemorySize' } }
$o.gpu = @(Get-CimInstance Win32_VideoController | ForEach-Object { [ordered]@{ name = $_.Name; driver = $_.DriverVersion; ram = $(if ($mem[$_.Name]) { $mem[$_.Name] } else { [int64]$_.AdapterRAM }); w = $_.CurrentHorizontalResolution; h = $_.CurrentVerticalResolution; hz = $_.CurrentRefreshRate } })
$o.dpi = (Get-ItemProperty 'HKCU:\Control Panel\Desktop\WindowMetrics').AppliedDPI
$o | ConvertTo-Json -Depth 4 -Compress"#;

fn b64(bytes: &[u8]) -> String {
    const T: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for c in bytes.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for k in 0..4 {
            out.push(if k <= c.len() { T[(n >> (18 - 6 * k) & 63) as usize] as char } else { '=' });
        }
    }
    out
}

static FACTS: Mutex<Option<Value>> = Mutex::new(None);

/// Windows' facts (its version, languages, antivirus, proxy, hardware), from one hidden PowerShell (WMI and the
/// registry; nothing needs an administrator), once a session
fn windows_facts() -> Value {
    if let Some(v) = FACTS.lock().unwrap().clone() {
        return v;
    }
    let script: Vec<u8> = FACTS_PS.encode_utf16().flat_map(|u| u.to_le_bytes()).collect();
    let ps = PathBuf::from(std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into())).join(r"System32\WindowsPowerShell\v1.0\powershell.exe");
    let mut c = Command::new(&ps);
    c.args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-EncodedCommand", &b64(&script)]);
    let v = run(&mut c).ok().and_then(|(_, out, _)| serde_json::from_str::<Value>(out.trim().trim_start_matches('\u{feff}')).ok()).unwrap_or(Value::Null);
    if !v.is_null() {
        *FACTS.lock().unwrap() = Some(v.clone());
    }
    v
}

fn av_names(f: &Value) -> Vec<String> {
    f["av"].as_array().map(|l| l.iter().filter_map(|a| a["name"].as_str().map(str::to_string)).collect()).unwrap_or_default()
}

fn launcher_dir(root: &Path) -> PathBuf {
    root.to_path_buf()
}

/// What the problem window's steps name: the launcher's folder, the game's program, the drive and its free space,
/// the antivirus, the certificate seen in our server's place, the files missing from the game's folder
#[tauri::command]
pub async fn pc_facts(app: tauri::State<'_, App>) -> Result<Value, String> {
    let root = root_of(&app)?;
    let f = windows_facts();
    let exe = game_exe(&root);
    let free = free_bytes(&root);
    let routes = routes_info();
    let dxc = load_dir(&root.join("launcher").join("content")).into_iter().filter_map(|(_, r)| r.ok()).find(|c| str_of(c, "id") == "dxc");
    let (dxc_url, dxc_file, dxc_name) = dxc.as_ref().and_then(|c| source_of(&Base::light(&root), c).ok())
        .map(|s| (s.url.clone(), s.archive.display().to_string(), s.archive.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default())).unwrap_or_default();
    Ok(json!({
        "ok": true, "launcherDir": launcher_dir(&root).display().to_string(), "exe": exe.display().to_string(),
        "exeDir": exe.parent().map(|p| p.display().to_string()).unwrap_or_default(),
        "drive": drive_of(&root), "free": free, "freeText": free.map(size_text).unwrap_or_default(),
        "antivirus": av_names(&f), "issuer": routes["interceptor"], "routeLast": routes["lastUsed"],
        "dxcUrl": dxc_url, "dxcFile": dxc_file, "dxcName": dxc_name, "ui": f["ui"],
        "gameDir": find_game(Some(&root)).map(|(d, _)| d.display().to_string()).unwrap_or_default(),
    }))
}

// --- the errors seen, kept for the report ---

fn errors_file(root: &Path) -> PathBuf {
    root.join("launcher").join("state").join("errors.json")
}

/// An error the page showed: in the launcher's log and the last ten kept (the report's "last 5 errors")
#[tauri::command]
pub fn diag_note(app: tauri::State<'_, App>, code: String, detail: String, place: String) -> Value {
    let Some(root) = app.root.as_deref() else { return fail("no project folder") };
    let code: String = code.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').take(8).collect();
    let detail: String = detail.chars().take(600).collect();
    let place: String = place.chars().filter(|c| c.is_ascii_alphanumeric() || " -_".contains(*c)).take(24).collect();
    log(root, &format!("shown {} ({}): {}", code, place, mask(&detail)));
    let f = errors_file(root);
    let mut list: Vec<Value> = fs::read_to_string(&f).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    list.push(json!({ "code": code, "detail": detail, "where": place, "time": format!("{} UTC", utc_text(now_secs())) }));
    let n = list.len();
    let list: Vec<Value> = list.into_iter().skip(n.saturating_sub(10)).collect();
    let _ = fs::create_dir_all(f.parent().unwrap());
    let _ = fs::write(&f, serde_json::to_string_pretty(&list).unwrap_or_default());
    json!({ "ok": true })
}

// --- the report ---

fn report_id() -> String {
    use std::collections::hash_map::RandomState;
    use std::hash::{BuildHasher, Hasher};
    const A: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
    let mut h = RandomState::new().build_hasher();
    h.write_u128(SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0));
    h.write_u32(std::process::id());
    let mut n = h.finish();
    let mut s = String::from("R-");
    for i in 0..8 {
        if i == 4 {
            s.push('-');
        }
        s.push(A[(n % 32) as usize] as char);
        n /= 32;
    }
    s
}

pub fn id_ok(id: &str) -> bool {
    let b = id.as_bytes();
    id.len() == 11 && id.starts_with("R-") && b[6] == b'-' && id[2..6].chars().chain(id[7..].chars()).all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
}

fn yes(b: bool) -> &'static str {
    if b { "yes" } else { "no" }
}

fn ms_since(t: Instant) -> u64 {
    t.elapsed().as_millis() as u64
}

// Runs a probe on a thread of its own, given at most 5 s and a little more
fn timed<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(f());
    });
    rx.recv_timeout(PROBE + Duration::from_millis(1500)).ok()
}

/// The network as this PC sees it: each test's result and its time, the server's clock (for the PC's own)
fn network_tests(root: &Path) -> (Vec<String>, Option<i64>) {
    let c = config(root);
    let site = site_base(root);
    let proxy = system_proxy();
    let gh_api = std::env::var("SC64_GITHUB_API").unwrap_or_else(|_| GITHUB_API.into());
    let gh_web = std::env::var("SC64_GITHUB_WEB").unwrap_or_else(|_| GITHUB_WEB.into());
    let dxc_url = load_dir(&root.join("launcher").join("content")).into_iter().filter_map(|(_, r)| r.ok()).find(|x| str_of(x, "id") == "dxc")
        .and_then(|x| x.pointer("/source/url").and_then(Value::as_str).map(str::to_string)).unwrap_or_default();
    let (srv_host, srv_port) = host_port(&c.server).unwrap_or_default();
    let (site_host, _) = host_port(&site).unwrap_or_default();
    let pin = c.pin.to_ascii_lowercase();
    let server = c.server.clone();
    let mut jobs: Vec<(String, std::thread::JoinHandle<Option<(String, Option<i64>)>>)> = Vec::new();
    let spawn = |f: Box<dyn FnOnce() -> (String, Option<i64>) + Send>| std::thread::spawn(move || timed(f));
    // DNS
    {
        let h = site_host.clone();
        jobs.push((format!("DNS lookup of {}", h), spawn(Box::new(move || {
            use std::net::ToSocketAddrs;
            let t = Instant::now();
            match (h.as_str(), 443).to_socket_addrs() {
                Ok(a) => (format!("ok, {} address(es), {} ms", a.count(), ms_since(t)), None),
                Err(e) => (format!("failed after {} ms: {}", ms_since(t), e), None),
            }
        }))));
    }
    // TCP and TLS to our server
    if !srv_host.is_empty() {
        let (h, p) = (srv_host.clone(), srv_port);
        jobs.push((format!("TCP connect to {}:{}", h, p), spawn(Box::new(move || {
            use std::net::{TcpStream, ToSocketAddrs};
            let t = Instant::now();
            let r = (h.as_str(), p).to_socket_addrs().map_err(|e| e.to_string()).and_then(|mut a| a.next().ok_or("no address".to_string()))
                .and_then(|a| TcpStream::connect_timeout(&a, PROBE).map_err(|e| e.to_string()));
            (match r { Ok(_) => format!("ok, {} ms", ms_since(t)), Err(e) => format!("failed after {} ms: {}", ms_since(t), e) }, None)
        }))));
        if server.starts_with("https://") {
            let (h, p, pin) = (srv_host.clone(), srv_port, pin.clone());
            jobs.push((format!("TLS to {}:{} (its certificate vs the pin)", h, p), spawn(Box::new(move || {
                let t = Instant::now();
                (match api::peek_cert(&h, p, PROBE) {
                    Ok(s) if s.sha256 == pin => format!("ok, the certificate is ours, {} ms", ms_since(t)),
                    Ok(s) => {
                        note_interceptor(&s.issuer);
                        format!("DIFFERS from the pin: seen SHA-256 {}, issued by \"{}\" (subject \"{}\"), {} ms", s.sha256, s.issuer, s.subject, ms_since(t))
                    }
                    Err(e) => format!("failed after {} ms: {}", ms_since(t), e.replace('|', " ")),
                }, None)
            }))));
        }
        let (srv, pin2) = (server.clone(), c.pin.clone());
        jobs.push(("GET /api/v1/status on our server".to_string(), spawn(Box::new(move || {
            let t = Instant::now();
            match Api::with(&srv, &pin2, PROBE, PROBE).and_then(|a| a.probe("GET", "/api/v1/status")) {
                Ok(p) => (format!("HTTP {}, {} ms", p.status, ms_since(t)), p.date.as_deref().and_then(api::http_date)),
                Err(e) => (format!("failed after {} ms: {}", ms_since(t), e.replace('|', " ")), None),
            }
        }))));
        // (relay3) the route check on the main address and on each mirror (32 KiB within a few seconds: a route that stalls a
        // bigger answer shows here, where a small one passes)
        for (i, b) in std::iter::once(server.clone()).chain(c.mirrors.iter().cloned()).enumerate() {
            let pin3 = c.pin.clone();
            jobs.push((if i == 0 { "The route check on our server (32 KiB)".to_string() } else { format!("The route check through mirror {} (32 KiB)", i) }, spawn(Box::new(move || {
                match Api::with(&b, &pin3, api::CHECK_CONNECT, api::CHECK_READ).and_then(|a| a.route_check()) {
                    Ok(ms) => (format!("ok, {} ms", ms), None),
                    Err(e) => (format!("failed: {}", e.replace('|', " ")), None),
                }
            }))));
        }
    }
    let public = |label: String, base: String, method: &'static str, path: &'static str, proxy: Option<String>| -> (String, std::thread::JoinHandle<Option<(String, Option<i64>)>>) {
        (label, std::thread::spawn(move || timed(move || {
            let t = Instant::now();
            match Api::public(&base, proxy.as_deref(), PROBE, PROBE).and_then(|a| a.probe(method, path)) {
                Ok(p) => (format!("HTTP {}, {} ms", p.status, ms_since(t)), p.date.as_deref().and_then(api::http_date)),
                Err(e) => (format!("failed after {} ms: {}", ms_since(t), e.replace('|', " ")), None),
            }
        })))
    };
    if !site.eq_ignore_ascii_case("off") {
        jobs.push(public(format!("GET {}/api/v1/status", site), site.clone(), "GET", "/api/v1/status", proxy.clone()));
    }
    jobs.push(public(format!("GET {}", gh_api), gh_api.clone(), "GET", "", proxy.clone()));
    jobs.push(public(format!("GET {}", gh_web), gh_web.clone(), "GET", "", proxy.clone()));
    // the shader compiler's download, hop by hop (GitHub sends it on to its file servers: the host that is blocked)
    if !dxc_url.is_empty() {
        let (url, proxy) = (dxc_url.clone(), proxy.clone());
        jobs.push(("HEAD of the shader compiler's download, each hop".to_string(), std::thread::spawn(move || {
            let mut hops = Vec::new();
            let mut at = url;
            let start = Instant::now();
            for _ in 0..6 {
                // (the whole chain in about the time of two slow hops: the report doesn't wait on it longer)
                if start.elapsed() > PROBE * 2 + Duration::from_secs(2) {
                    hops.push("(stopped: too slow)".to_string());
                    break;
                }
                let host = host_port(&at).map(|h| h.0).unwrap_or_default();
                let t = Instant::now();
                let r = Api::public(&at, proxy.as_deref(), PROBE, PROBE).map(|a| a.no_redirects(proxy.as_deref(), PROBE)).and_then(|a| a.probe("HEAD", &at));
                match r {
                    Ok(p) => {
                        hops.push(format!("{} HTTP {} ({} ms)", host, p.status, ms_since(t)));
                        match p.location {
                            Some(l) if (300..400).contains(&p.status) => {
                                at = if l.starts_with("http") { l } else { format!("{}{}", at.split('/').take(3).collect::<Vec<_>>().join("/"), l) };
                            }
                            _ => break,
                        }
                    }
                    Err(e) => {
                        hops.push(format!("{} failed after {} ms: {}", host, ms_since(t), e.replace('|', " ")));
                        break;
                    }
                }
            }
            Some((hops.join(" -> "), None))
        })));
    }
    let mut lines = Vec::new();
    let mut clock = None;
    for (label, j) in jobs {
        match j.join().ok().flatten() {
            Some((r, date)) => {
                if clock.is_none() {
                    clock = date;
                }
                lines.push(format!("  {}: {}", label, r));
            }
            None => lines.push(format!("  {}: no answer within {} s", label, PROBE.as_secs() + 1)),
        }
    }
    (lines, clock.map(|d| d - now_secs()))
}

fn store_guess(dir: &str, source: &str) -> &'static str {
    let low = dir.to_ascii_lowercase();
    if source.starts_with("Steam") || low.contains("steamapps") {
        "Steam"
    } else if source.contains("GOG") || low.contains("gog") {
        "GOG"
    } else {
        "another copy (a disc, or one moved or set by hand)"
    }
}

fn game_section(root: &Path, out: &mut Vec<String>) {
    out.push("[Game copy]".into());
    let found = find_game(Some(root));
    let Some((dir, source)) = found else {
        out.push("  Not found (no setting, no Steam, GOG or disc install of Forged Alliance)".into());
        if let Some(why) = crate::unusable_copy() {
            // (RF-104|[tag] words: a folder that holds only the first game, or a program without its data)
            out.push(format!("  Found but not usable: {}", mask(why.split_once('|').map_or(why.as_str(), |(_, w)| w))));
        }
        let set = crate::read_settings(root).get("gameDir").and_then(Value::as_str).map(str::to_string).unwrap_or_default();
        if !set.is_empty() {
            out.push(format!("  The folder set in Settings: {} (there: {})", mask(&set), yes(Path::new(&set).exists())));
        }
        return;
    };
    let d = dir.display().to_string();
    out.push(format!("  Path: {}", mask(&d)));
    out.push(format!("  Found by: {}; store: {}", source, store_guess(&d, source)));
    out.push(format!("  Program: {}", crate::game_exe(&dir).map_or("none (bin\\SupremeCommander.exe and bin\\ForgedAlliance.exe are both missing)".to_string(), |e| format!("bin\\{}", e))));
    if let Some(c) = load_dir(&root.join("launcher").join("content")).into_iter().filter_map(|(_, r)| r.ok()).find(|c| str_of(c, "id") == "fa-game-data") {
        let list = |k: &str| c.get(k).and_then(Value::as_array).map(|l| l.iter().filter_map(Value::as_str).map(str::to_string).collect::<Vec<_>>()).unwrap_or_default();
        let files: Vec<String> = list("files").into_iter().map(|f| format!("{} {}", f, if crate::file_there(&dir, &f) { "ok" } else { "MISSING" })).collect();
        let folders: Vec<String> = list("folders").into_iter().map(|f| format!("{}/ {}", f, if dir.join(&f).is_dir() { "ok" } else { "MISSING" })).collect();
        out.push(format!("  Game files: {}", files.join(", ")));
        out.push(format!("  Folders: {}", folders.join(", ")));
    }
    let locs: Vec<String> = fs::read_dir(dir.join("gamedata")).into_iter().flatten().flatten().map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.to_ascii_lowercase().starts_with("loc_")).collect();
    out.push(format!("  Language files: {}", if locs.is_empty() { "none".to_string() } else { locs.join(", ") }));
    out.push(format!("  Free space on drive {} {}", drive_of(&dir), free_bytes(&dir).map(size_text).unwrap_or("unknown".into())));
}

fn build_section(root: &Path, out: &mut Vec<String>) {
    out.push("[Game build]".into());
    let play = root.join("releases").join("play");
    let build = crate::online::game_version_pub(root);
    out.push(format!("  releases/play: {}; VERSION.json build: {}", yes(play.is_dir()), if build.is_empty() { "none" } else { &build }));
    let exe = game_exe(root);
    match fs::metadata(&exe) {
        Ok(m) => out.push(format!("  moho64ui.exe: yes, {} bytes, SHA-256 {}", m.len(), crate::short_hash(&exe).unwrap_or_default())),
        Err(_) => out.push("  moho64ui.exe: MISSING".into()),
    }
    out.push(format!("  dxcompiler.dll: {}; init_play.lua: {}", yes(play.join("build-ui").join("dxcompiler.dll").is_file()), yes(play.join("init_play.lua").is_file())));
    let downloads: Vec<String> = fs::read_dir(root.join("launcher").join("downloads")).into_iter().flatten().flatten()
        .map(|e| format!("{} ({} bytes)", e.file_name().to_string_lossy(), e.metadata().map(|m| m.len()).unwrap_or(0))).collect();
    out.push(format!("  Left over: releases/play.new {}; launcher/downloads: {}", yes(root.join("releases").join("play.new").exists()),
                     if downloads.is_empty() { "empty".to_string() } else { downloads.join(", ") }));
    out.push(format!("  Install marker: {}", marker(root).map(|m| m.to_string()).unwrap_or("none".into())));
}

fn windows_section(f: &Value, clock: Option<i64>, out: &mut Vec<String>) {
    out.push("[Windows]".into());
    if f.is_null() {
        out.push("  (Windows' facts could not be read: PowerShell didn't answer)".into());
    }
    let build: u64 = f["build"].as_str().and_then(|b| b.parse().ok()).unwrap_or(0);
    let product = f["product"].as_str().unwrap_or("?").to_string();
    let product = if build >= 22000 && product.contains("Windows 10") { format!("{} (Windows 11 by its build)", product) } else { product };
    out.push(format!("  Product: {}; version {}; build {}.{}; 64-bit: {}", product, f["display"].as_str().unwrap_or("?"), f["build"].as_str().unwrap_or("?"),
                     f["ubr"].as_u64().map(|u| u.to_string()).unwrap_or("?".into()), yes(f["bits64"].as_bool().unwrap_or(cfg!(target_pointer_width = "64")))));
    out.push(format!("  UI language: {}; format: {}; system locale: {}", f["ui"].as_str().unwrap_or("?"), f["culture"].as_str().unwrap_or("?"), f["locale"].as_str().unwrap_or("?")));
    out.push(format!("  ANSI code page: {}; OEM code page: {}", f["acp"].as_str().unwrap_or("?"), f["oemcp"].as_str().unwrap_or("?")));
    out.push(format!("  Time zone: UTC{} ({})", f["tz"].as_str().unwrap_or("?"), f["tzName"].as_str().unwrap_or("?")));
    out.push(format!("  Clock vs the server's: {}", match clock {
        Some(d) if d.abs() <= 2 => "the same (within 2 s)".to_string(),
        Some(d) => format!("this PC is {} s {}", d.abs(), if d > 0 { "behind" } else { "ahead" }),
        None => "unknown (no server answered)".to_string(),
    }));
}

fn security_section(f: &Value, out: &mut Vec<String>) {
    out.push("[Security]".into());
    let av: Vec<String> = f["av"].as_array().map(|l| l.iter().map(|a| {
        let s = a["state"].as_i64().unwrap_or(0);
        format!("{} (state 0x{:06X}: {}, {})", a["name"].as_str().unwrap_or("?"), s, if (s >> 8) & 0x10 != 0 { "on" } else { "off" }, if (s & 0x10) != 0 { "out of date" } else { "up to date" })
    }).collect()).unwrap_or_default();
    out.push(format!("  Antivirus (Windows Security Center): {}", if av.is_empty() { "none listed".to_string() } else { av.join("; ") }));
    out.push(format!("  Controlled folder access: {}", match f["cfa"].as_i64() { Some(0) => "off", Some(1) => "ON", Some(2) => "audit only", Some(_) => "on (other mode)", None => "unknown" }));
    out.push(format!("  System proxy: WinINET {}{}; WinHTTP {}", yes(f["proxyOn"].as_bool().unwrap_or(false)), if f["proxyAuto"].as_bool().unwrap_or(false) { " (and a setup script)" } else { "" },
                     yes(f["winhttp"].as_bool().unwrap_or(false))));
}

/// A program's words over several lines (tar's, curl's) as one line of the report: " / " between them
fn one_line(text: &str) -> String {
    text.lines().map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>().join(" / ")
}

fn hardware_text(f: &Value, display: &str) -> String {
    let mut out = vec!["[Hardware]".to_string()];
    for c in f["cpu"].as_array().cloned().unwrap_or_default() {
        out.push(format!("  CPU: {}, {} cores, {} threads", c["name"].as_str().unwrap_or("?"), c["cores"], c["threads"]));
    }
    if let Some(r) = f["ram"].as_i64() {
        out.push(format!("  RAM: {:.1} GB", r as f64 / (1u64 << 30) as f64));
    }
    for g in f["gpu"].as_array().cloned().unwrap_or_default() {
        let ram = g["ram"].as_i64().map(|r| format!("{:.1} GB", r as f64 / (1u64 << 30) as f64)).unwrap_or("?".into());
        // (a graphics chip with no screen on it has no mode: said so, not "nullxnull")
        let mode = match (g["w"].as_i64(), g["h"].as_i64()) {
            (Some(w), Some(h)) if w > 0 && h > 0 => format!("{}x{}{}", w, h, g["hz"].as_i64().map(|z| format!(" at {} Hz", z)).unwrap_or_default()),
            _ => "no screen on it".to_string(),
        };
        out.push(format!("  GPU: {}, driver {}, video memory {}, {}", g["name"].as_str().unwrap_or("?"), g["driver"].as_str().unwrap_or("?"), ram, mode));
    }
    if let Some(d) = f["dpi"].as_i64() {
        out.push(format!("  Display scale (Windows): {}%", d * 100 / 96));
    }
    if !display.is_empty() {
        out.push(format!("  The launcher's screen: {}", display));
    }
    out.join("\n")
}

fn clean_lines(text: &str) -> Vec<String> {
    let secret = regex::Regex::new(r"(?i)token|password|passwd|authorization|bearer|update\.key|secret").unwrap();
    text.lines().filter(|l| !secret.is_match(l)).map(mask).collect()
}

fn logs_text(root: &Path, code: &str) -> String {
    let mut out = Vec::new();
    let mut files: Vec<PathBuf> = fs::read_dir(log_dir(root)).into_iter().flatten().flatten().map(|e| e.path())
        .filter(|p| p.file_name().map_or(false, |n| n.to_string_lossy().starts_with("launcher-"))).collect();
    files.sort();
    match files.last() {
        Some(f) => {
            let lines = clean_lines(&crate::tail(f, 256 * 1024));
            out.push(format!("[Launcher log: {}, last {} lines]", f.file_name().unwrap().to_string_lossy(), lines.len().min(200)));
            out.extend(lines.iter().skip(lines.len().saturating_sub(200)).cloned());
        }
        None => out.push("[Launcher log: none yet]".into()),
    }
    // (the game's own log, the newest: for every report since PR-50, whose reports of a graphics driver that timed out
    // in a game came with code RF-900 and no game log at all; its graphics lines first: the card, the driver, a lost
    // device, the card's last passes, Safe Graphics)
    let _ = code;
    let logs = crate::logs_of(root);
    match logs.first() {
        Some(f) => {
            let p = Path::new(f);
            let text = crate::tail(p, 2 << 20);
            let lines = clean_lines(&text);
            let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let when = fs::metadata(p).ok().and_then(|m| m.modified().ok()).and_then(|t| t.elapsed().ok())
                .map(|d| format!(", written {} min ago", d.as_secs() / 60)).unwrap_or_default();
            let graphics = regex::Regex::new(r"render: (card|Direct3D|Vulkan|D3D12)|Safe Graphics|graphics device|breadcrumbs").unwrap();
            let gfx: Vec<&String> = lines.iter().filter(|l| graphics.is_match(l)).collect();
            out.push(format!("[Game log: {}{}, its graphics lines ({})]", name, when, gfx.len()));
            out.extend(gfx.into_iter().take(120).cloned());
            let errors: Vec<&String> = lines.iter().filter(|l| l.starts_with("error:")).collect();
            out.push(format!("[Game log: {}, every error line ({})]", name, errors.len()));
            out.extend(errors.into_iter().take(200).cloned());
            out.push(format!("[Game log: last {} lines]", lines.len().min(150)));
            out.extend(lines.iter().skip(lines.len().saturating_sub(150)).cloned());
        }
        None => out.push("[Game log: none found]".into()),
    }
    // (the game's Safe Graphics setting: %LOCALAPPDATA%\FA Remastered\safe-graphics.txt, written by the game)
    let safe = PathBuf::from(crate::local_app_data()).join("FA Remastered").join("safe-graphics.txt");
    match fs::read_to_string(&safe) {
        Ok(t) => {
            out.push("[Safe Graphics]".into());
            out.extend(t.lines().take(3).map(|l| format!("  {}", mask(l))));
        }
        Err(_) => out.push("[Safe Graphics] no setting (off)".into()),
    }
    out.join("\n")
}

/// What a report holds, collected now (nothing is sent): `ctx` { code, detail, where, display }. The page shows it
/// whole, with the player's own words and the parts they keep ticked, before Send.
#[tauri::command]
pub async fn report_collect(app: tauri::State<'_, App>, ctx: Value) -> Result<Value, String> {
    let root = root_of(&app)?;
    let id = report_id();
    let now = now_secs();
    let code = str_of(&ctx, "code").chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').take(8).collect::<String>();
    let code = if code_of(&format!("{}|", code)).is_some() { code } else { "RF-900".to_string() };
    let t0 = Instant::now();
    let (facts, facts_ms, (net, clock)) = {
        let r = root.clone();
        let net = std::thread::spawn(move || network_tests(&r));
        let f = windows_facts();
        let facts_ms = ms_since(t0);
        (f, facts_ms, net.join().unwrap_or_default())
    };
    let net_ms = ms_since(t0);
    let mut out = vec![
        format!("Supreme Commander Reforged problem report {}", id),
        format!("Created: {} UTC", utc_text(now)),
        format!("Launcher: {}", env!("CARGO_PKG_VERSION")),
        format!("Problem: {} ({})", code, str_of(&ctx, "title")),
        format!("Detail: {}", one_line(&mask(str_of(&ctx, "detail"))).chars().take(2000).collect::<String>()),
        format!("Where: {}", str_of(&ctx, "where")),
    ];
    let recent: Vec<Value> = fs::read_to_string(errors_file(&root)).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    out.push("[Last errors]".into());
    if recent.is_empty() {
        out.push("  none".into());
    }
    for e in recent.iter().rev().take(5) {
        out.push(format!("  {} {} ({}): {}", str_of(e, "time"), str_of(e, "code"), str_of(e, "where"), one_line(&mask(str_of(e, "detail"))).chars().take(300).collect::<String>()));
    }
    let r = routes_info();
    out.push(format!("[Routes] last used: {}", if r["lastUsed"].as_str().unwrap_or("").is_empty() { "none yet" } else { r["lastUsed"].as_str().unwrap() }));
    for name in ["16500", "site", "github"] {
        out.push(format!("  {}: {}", name, r["results"][name].as_str().map(mask).unwrap_or("not tried this session".into())));
    }
    windows_section(&facts, clock, &mut out);
    out.push("[Launcher folder]".into());
    let ld = launcher_dir(&root).display().to_string();
    out.push(format!("  Path: {}", mask(&ld)));
    out.push(format!("  Characters other than English letters in the path: {}", yes(!ld.is_ascii())));
    let probe = root.join("launcher").join(format!(".write-test-{}", std::process::id()));
    let writable = fs::write(&probe, b"x").is_ok();
    let _ = fs::remove_file(&probe);
    out.push(format!("  Writable: {}", yes(writable)));
    out.push(format!("  Free space on drive {} {}", drive_of(&root), free_bytes(&root).map(size_text).unwrap_or("unknown".into())));
    game_section(&root, &mut out);
    build_section(&root, &mut out);
    out.push("[Tools]".into());
    let tar = tar_exe();
    let tar_v = if tar.is_file() || tar == Path::new("tar.exe") {
        run(Command::new(&tar).arg("--version")).map(|(_, o, _)| o.lines().next().unwrap_or("").trim().to_string()).unwrap_or_else(|e| format!("can't run: {}", e))
    } else { "MISSING".to_string() };
    out.push(format!("  tar.exe: {} ({})", mask(&tar.display().to_string()), tar_v));
    security_section(&facts, &mut out);
    out.push("[Network tests, run when Report was pressed]".into());
    out.extend(net.into_iter().map(|l| mask(&l)));
    let signed = account(&root);
    let head = out.join("\n");
    log(&root, &format!("report {} collected for {} in {} ms (Windows' facts {} ms, network tests {} ms)", id, code, ms_since(t0), facts_ms, net_ms));
    Ok(json!({
        "ok": true, "id": id, "code": code, "created": format!("{} UTC", utc_text(now)), "head": head,
        "hardware": hardware_text(&facts, str_of(&ctx, "display")), "logs": logs_text(&root, &code),
        "account": signed.as_ref().map(|(n, _)| format!("[Account]\n  Reforged name: {}", n)).unwrap_or_default(), "signedIn": signed.is_some(),
    }))
}

/// The report as the player approved it, sent: { id, code, created, text, parts }. Our server first (pinned), then the
/// website; the answer names the route, or every route's failure (then the page offers Save and Copy).
#[tauri::command]
pub async fn report_send(app: tauri::State<'_, App>, report: Value) -> Result<Value, String> {
    let root = root_of(&app)?;
    let id = str_of(&report, "id").to_string();
    if !id_ok(&id) {
        return Ok(fail("RF-900|not a report's number"));
    }
    // (parts: which optional parts are in, the player's own words and Windows' language, for the admins' list; never a
    // top-level "reason": that is how the server knows a report of a player on the same path)
    let mut parts = match &report["parts"] {
        Value::Object(_) => report["parts"].clone(),
        Value::Null => json!({}),
        other => json!({ "included": other.clone() }),
    };
    if str_of(&parts, "ui_language").is_empty() {
        parts["ui_language"] = json!(str_of(&windows_facts(), "ui"));
    }
    let what: String = str_of(&parts, "what_happened").chars().take(4000).collect();
    parts["what_happened"] = json!(what);
    let body = json!({ "id": id, "code": str_of(&report, "code"), "created": str_of(&report, "created"), "text": str_of(&report, "text"), "parts": parts });
    if str_of(&body, "text").trim().is_empty() {
        return Ok(fail("RF-900|the report is empty"));
    }
    if body.to_string().len() > 512 * 1024 {
        return Ok(fail("RF-900|the report is bigger than 512 KB: untick the logs and send again"));
    }
    let mut tries = Vec::new();
    // (relay3) our server on the route in use (the main address or a mirror)
    let mut routes: Vec<(&str, Result<Api, String>)> = vec![("16500", crate::online::api(&root))];
    let site = site_base(&root);
    if !site.eq_ignore_ascii_case("off") {
        routes.push(("site", Api::public(&site, system_proxy().as_deref(), Duration::from_secs(10), Duration::from_secs(30))));
    }
    for (name, a) in routes {
        let t0 = Instant::now();
        let r = a.and_then(|a| a.call("POST", "/api/v1/reports", None, Some(&body)));
        match r {
            Ok(v) => {
                log(&root, &format!("report {} sent over route {} ({} ms){}", id, name, t0.elapsed().as_millis(), if v["duplicate"] == true { ", already there" } else { "" }));
                return Ok(json!({ "ok": true, "id": v["id"].as_str().unwrap_or(&id), "route": name }));
            }
            // (the server answered and refused it, as too big or too many from this network: the other route reaches
            // the same server, so it isn't tried)
            Err(e) if code_of(&e).is_none() => {
                log(&root, &format!("report {}: refused over route {}: {}", id, name, mask(&e)));
                return Ok(json!({ "ok": false, "refused": true, "error": coded("RF-900", format!("the server refused the report: {}", e)) }));
            }
            Err(e) => {
                log(&root, &format!("report {}: route {} failed: {}", id, name, mask(&e)));
                tries.push(format!("{}: {}", name, e.replace('|', " ")));
            }
        }
    }
    Ok(json!({ "ok": false, "error": coded("RF-202", tries.join("; ")) }))
}

/// The report saved as launcher/reports/<id>.txt, and its folder opened (SC64_NO_OPEN: not opened, the tests)
#[tauri::command]
pub fn report_save(app: tauri::State<'_, App>, id: String, text: String) -> Value {
    let Some(root) = app.root.as_deref() else { return fail("no project folder") };
    if !id_ok(&id) {
        return fail("RF-900|not a report's number");
    }
    let dir = root.join("launcher").join("reports");
    let file = dir.join(format!("{}.txt", id));
    // (with a byte-order mark: Notepad of any Windows reads it as UTF-8, Russian included)
    let saved = fs::create_dir_all(&dir).and_then(|_| fs::write(&file, ["\u{feff}", &text.replace('\n', "\r\n")].concat()));
    if let Err(e) = saved {
        return fail(coded(api::write_code(&e), format!("{}: {}", file.display(), e)));
    }
    log(root, &format!("report {} saved to a file", id));
    if std::env::var_os("SC64_NO_OPEN").is_none() {
        let _ = Command::new("explorer.exe").arg(format!("/select,{}", file.display())).spawn();
    }
    json!({ "ok": true, "file": file.display().to_string() })
}

// --- a content's archive the player downloaded themselves (the shader compiler, when this network blocks GitHub's
// file servers): checked against its manifest's SHA-256 and size, put where the launcher keeps it, then installed as
// usual (the archive kept from before) ---

fn content_by_id(root: &Path, id: &str) -> Result<Value, String> {
    load_dir(&root.join("launcher").join("content")).into_iter().filter_map(|(_, r)| r.ok()).find(|c| str_of(c, "id") == id)
        .ok_or_else(|| format!("No content manifest for \"{}\".", id))
}

/// Ok(the archive's path) when `bytes` are the manifest's file
pub fn place_manual(root: &Path, id: &str, bytes: &[u8]) -> Result<String, String> {
    use sha2::{Digest, Sha256};
    let c = content_by_id(root, id)?;
    let src = source_of(&Base::light(root), &c)?;
    let sha = api::hex(&Sha256::digest(bytes));
    let name = src.archive.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    if sha != src.sha256 || src.bytes.map_or(false, |b| b != bytes.len() as u64) {
        log(root, &format!("a file given for {} isn't it: SHA-256 {}, {} bytes", id, sha, bytes.len()));
        return Err(coded("RF-302", format!("that file isn't {}: SHA-256 {}, {} bytes; it should be {}, {} bytes", name, sha, bytes.len(), src.sha256,
                                           src.bytes.map(|b| b.to_string()).unwrap_or("?".into()))));
    }
    let dir = src.archive.parent().unwrap_or(&src.folder).to_path_buf();
    fs::create_dir_all(&dir).map_err(|e| coded(api::write_code(&e), format!("{}: {}", dir.display(), e)))?;
    fs::write(&src.archive, bytes).map_err(|e| coded(api::write_code(&e), format!("{}: {}", src.archive.display(), e)))?;
    log(root, &format!("{} put in place from a file the player gave (SHA-256 matches)", name));
    Ok(src.archive.display().to_string())
}

/// The bytes of a file the page's file picker read (the raw body; the header x-content-id names the content)
#[tauri::command]
pub fn content_file(app: tauri::State<'_, App>, request: tauri::ipc::Request<'_>) -> Value {
    let Some(root) = app.root.as_deref() else { return fail("no project folder") };
    let tauri::ipc::InvokeBody::Raw(bytes) = request.body() else { return fail("RF-900|no file came") };
    let id = request.headers().get("x-content-id").and_then(|v| v.to_str().ok()).unwrap_or("").to_string();
    match place_manual(root, &id, bytes) {
        Ok(at) => json!({ "ok": true, "archive": at }),
        Err(e) => fail(e),
    }
}

/// The same for a file dropped on the window (its path)
#[tauri::command]
pub async fn content_file_path(app: tauri::State<'_, App>, id: String, path: String) -> Result<Value, String> {
    let root = root_of(&app)?;
    let p = PathBuf::from(path.trim().trim_matches('"'));
    let bytes = fs::read(&p).map_err(|e| format!("{}: {}", p.display(), e));
    Ok(match bytes.and_then(|b| place_manual(&root, &id, &b)) {
        Ok(at) => json!({ "ok": true, "archive": at }),
        Err(e) => fail(e),
    })
}

#[cfg(test)]
mod tests {

    // [fixlaunch] (0.23.3) A zip made, listed and unpacked through a folder with Cyrillic letters (a Cyrillic user name's Documents
    // on an ANSI 1252 Windows): tar.exe can't open the long path (question marks), and can by its short name. Needs the system
    // drive's short names, as a player's Users folder has; the scratch folder is under the temp folder.
    #[cfg(windows)]
    #[test]
    fn tar_through_a_cyrillic_folder() {
        let root = std::env::temp_dir().join(format!("sc64-tar-\u{41f}\u{43e}\u{43b}\u{44c}\u{437}\u{43e}\u{432}\u{430}\u{442}\u{435}\u{43b}\u{44c}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let docs = root.join("OneDrive").join("\u{414}\u{43e}\u{43a}\u{443}\u{43c}\u{435}\u{43d}\u{442}\u{44b}").join("maps");
        fs::create_dir_all(&docs).unwrap();
        let stage = root.join("stage");
        fs::create_dir_all(stage.join("mymap.v0001")).unwrap();
        fs::write(stage.join("mymap.v0001").join("mymap_scenario.lua"), b"version = 3").unwrap();
        let zip = root.join("OneDrive").join("\u{414}\u{43e}\u{43a}\u{443}\u{43c}\u{435}\u{43d}\u{442}\u{44b}").join("map.zip");
        let mut c = Command::new(tar_exe());
        c.arg("-a").arg("-c").arg("-f").arg(tar_path(&zip)).arg("-C").arg(tar_path(&stage)).arg("mymap.v0001");
        let o = c.output().unwrap();
        assert!(o.status.success() && zip.is_file(), "{}", String::from_utf8_lossy(&o.stderr));
        assert_eq!(crate::extras::zip_names(&zip).unwrap().first().map(String::as_str), Some("mymap.v0001/"));
        crate::extras::unzip(&zip, &docs).unwrap();
        assert!(docs.join("mymap.v0001").join("mymap_scenario.lua").is_file());
        assert!(tar_path(Path::new(r"C:\plain\path")) == Path::new(r"C:\plain\path"));
        let _ = fs::remove_dir_all(&root);
    }
    use super::*;

    #[test]
    fn route_order_and_one_code() {
        // the order: our server, the website, GitHub; "off" leaves one out
        let root = std::env::temp_dir().join(format!("sc64-routes-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("launcher")).unwrap();
        fs::write(root.join("launcher").join("online.json"), r#"{ "server": "http://127.0.0.1:9", "pin": "" }"#).unwrap();
        std::env::remove_var("SC64_SERVER");
        std::env::remove_var("SC64_SITE");
        std::env::remove_var("SC64_GITHUB");
        let (r, skipped) = update_routes(&root);
        let names: Vec<&str> = r.iter().map(|x| x.name).collect();
        assert_eq!(names, ["16500", "site", "github"], "{:?}", skipped);
        assert_eq!(r[1].api.base(), SITE);
        assert_eq!(r[2].api.base(), GITHUB_RELEASE);
        assert_eq!((r[0].manifest_path(), r[2].manifest_path()), ("/api/v1/updates", "/manifest.json"));
        assert_eq!((r[0].file_path("g.zip"), r[1].file_path("g.zip"), r[2].file_path("g.zip")), ("/files/g.zip".to_string(), "/files/g.zip".to_string(), "/g.zip".to_string()));
        fs::write(root.join("launcher").join("online.json"), r#"{ "server": "http://127.0.0.1:9", "pin": "", "site": "off", "github_release": "http://127.0.0.1:10/gh" }"#).unwrap();
        let (r, _) = update_routes(&root);
        assert_eq!(r.iter().map(|x| x.name).collect::<Vec<_>>(), ["16500", "github"]);
        let _ = fs::remove_dir_all(&root);
        // one code for every route failing
        assert_eq!(overall(&[("16500", "RF-202"), ("site", "RF-202"), ("github", "RF-202")]), "RF-202");
        assert_eq!(overall(&[("16500", "RF-202"), ("site", "RF-201"), ("github", "RF-201")]), "RF-201", "no name lookup anywhere: no internet");
        assert_eq!(overall(&[("16500", "RF-203"), ("site", "RF-202"), ("github", "RF-202")]), "RF-203", "intercepted somewhere");
        assert_eq!(overall(&[("16500", "RF-205"), ("site", "RF-202")]), "RF-205");
        assert_eq!(overall(&[("16500", "RF-202"), ("site", "RF-206"), ("github", "RF-203")]), "RF-206", "a manifest that isn't ours, first");
        assert_eq!(overall(&[("16500", "RF-202"), ("site", "RF-204"), ("github", "RF-201")]), "RF-204");
    }

    // The routes in order against servers on this PC: a closed port, then a manifest whose signature isn't ours, then
    // GitHub's layout with the right one; the download goes over the route that gave the manifest
    #[test]
    fn routes_fall_through() {
        use ed25519_dalek::{Signer, SigningKey};
        use std::io::{BufRead, BufReader, Write};
        use std::net::TcpListener;
        let key = SigningKey::from_bytes(&[9u8; 32]);
        let public = api::hex(&key.verifying_key().to_bytes());
        let file: Vec<u8> = b"a game build".to_vec();
        let sha = api::hex(&<sha2::Sha256 as sha2::Digest>::digest(&file));
        let sig = api::hex(&key.sign(update::statement("game", "ui-99", &sha, file.len() as u64).as_bytes()).to_bytes());
        let good = json!({ "game": { "version": "ui-99", "file": "g-ui-99.zip", "sha256": sha, "bytes": file.len(), "sig": sig } }).to_string();
        let mut bad: Value = serde_json::from_str(&good).unwrap();
        bad["game"]["sig"] = json!("00".repeat(64));
        let bad = bad.to_string();
        let serve = |answers: Vec<(String, Vec<u8>)>| {
            let l = TcpListener::bind("127.0.0.1:0").unwrap();
            let port = l.local_addr().unwrap().port();
            std::thread::spawn(move || {
                for s in l.incoming().flatten() {
                    let mut s = s;
                    let mut r = BufReader::new(s.try_clone().unwrap());
                    let mut first = String::new();
                    let _ = r.read_line(&mut first);
                    loop {
                        let mut line = String::new();
                        if r.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" { break; }
                    }
                    let path = first.split_whitespace().nth(1).unwrap_or("").to_string();
                    let body = answers.iter().find(|(p, _)| *p == path).map(|x| x.1.clone());
                    let head = match &body { Some(b) => format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n", b.len()), None => "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n".to_string() };
                    let _ = s.write_all(head.as_bytes());
                    if let Some(b) = body { let _ = s.write_all(&b); }
                }
            });
            port
        };
        let closed = { let l = TcpListener::bind("127.0.0.1:0").unwrap(); let p = l.local_addr().unwrap().port(); drop(l); p };
        let site = serve(vec![("/api/v1/updates".into(), bad.into_bytes())]);
        let gh = serve(vec![("/rel/manifest.json".into(), good.clone().into_bytes()), ("/rel/g-ui-99.zip".into(), file.clone())]);
        let root = std::env::temp_dir().join(format!("sc64-fall-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("launcher")).unwrap();
        fs::write(root.join("launcher").join("online.json"), json!({ "server": format!("http://127.0.0.1:{}", closed), "pin": "",
            "site": format!("http://127.0.0.1:{}", site), "github_release": format!("http://127.0.0.1:{}/rel", gh) }).to_string()).unwrap();
        let (routes, _) = update_routes(&root);
        let (m, i, tries) = fetch_manifest(&root, &routes, &public).unwrap();
        assert_eq!(routes[i].name, "github");
        assert_eq!(tries.iter().map(|t| format!("{} {}", t["route"].as_str().unwrap(), t["code"].as_str().unwrap_or("ok"))).collect::<Vec<_>>(),
                   ["16500 RF-202", "site RF-206", "github ok"]);
        let e = update::entry(&m, "game", &public).unwrap().unwrap();
        let to = root.join("launcher").join("downloads").join(&e.file);
        download_entry(&root, &routes, i, &e, &to, &mut |_, _| {}).unwrap();
        assert_eq!(fs::read(&to).unwrap(), file, "downloaded over GitHub's route, its digest the manifest's");
        assert!(routes_info()["lastUsed"] == "github");
        // every route out: one code
        let (none, _) = update_routes(&root);
        let err = fetch_manifest(&root, &none[..1], &public).unwrap_err();
        assert_eq!(code_of(&err.0), Some("RF-202"), "{}", err.0);
        // a full disk refuses before downloading
        let e = space_verdict(Some(1000), &root, space_needed("game", 13_000_000, 0)).unwrap_err();
        assert!(e.starts_with("RF-303|needs ") && e.contains("free"), "{}", e);
        let _ = fs::remove_dir_all(&root);
    }

    // (0.23.25, TODO 338) a line that breaks every 3 MB, and is gone for a moment twice: the file comes whole in one go, each
    // byte once; where nothing more comes, the error is given at once
    #[test]
    fn a_broken_download_goes_on_by_itself() {
        use std::io::{BufRead, BufReader, Write};
        use std::net::TcpListener;
        use std::sync::{Arc, Mutex};
        let file: Vec<u8> = (0..10_000_001u32).map(|i| (i * 31 % 251) as u8).collect();
        let sha = <sha2::Sha256 as sha2::Digest>::digest(&file).to_vec();
        let asked = Arc::new(Mutex::new(Vec::<String>::new()));
        // each connection: the bytes sent before it is cut (0: cut before an answer); whether the rest of a file is given
        let serve = |cuts: Vec<usize>, parts: bool| {
            let l = TcpListener::bind("127.0.0.1:0").unwrap();
            let port = l.local_addr().unwrap().port();
            let (file, asked) = (file.clone(), asked.clone());
            std::thread::spawn(move || {
                for cut in cuts {
                    let (mut s, _) = l.accept().unwrap();
                    let mut r = BufReader::new(s.try_clone().unwrap());
                    let mut from = 0usize;
                    loop {
                        let mut line = String::new();
                        if r.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" { break; }
                        if let Some(v) = line.to_ascii_lowercase().trim().strip_prefix("range: bytes=") { from = v.trim_end_matches('-').parse().unwrap(); }
                    }
                    asked.lock().unwrap().push(from.to_string());
                    if cut == 0 { continue; }
                    if !parts { from = 0; }
                    let head = if from > 0 { format!("HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {}-{}/{}\r\n", from, file.len() - 1, file.len()) } else { "HTTP/1.1 200 OK\r\n".to_string() };
                    let _ = s.write_all(format!("{}Content-Length: {}\r\n\r\n", head, file.len() - from).as_bytes());
                    let _ = s.write_all(&file[from..(from + cut).min(file.len())]);
                    let _ = s.flush();
                }
            });
            Api::new(&format!("http://127.0.0.1:{}", port), "").unwrap()
        };
        let dir = std::env::temp_dir().join(format!("sc64-goes-on-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let (to, part) = (dir.join("g.zip"), dir.join("g.part"));
        let w = [Duration::from_millis(5), Duration::from_millis(10), Duration::from_millis(10)];
        let mut said = Vec::new();
        let api = serve(vec![3_000_000, 0, 3_000_000, 0, 0, 3_000_000, usize::MAX / 4], true);
        let got = going_on(&part, &w, &mut |s| said.push(s.to_string()), &mut || api.download_from("/f", None, &to, true, &mut |_, _| {})).unwrap();
        assert_eq!(got.to_vec(), sha);
        assert!(fs::read(&to).unwrap() == file && !part.exists());
        assert_eq!(*asked.lock().unwrap(), ["0", "3000000", "3000000", "6000000", "6000000", "6000000", "9000000"], "{:?}", said);
        assert_eq!(said.iter().filter(|s| s.contains("going on")).count(), 3, "{:?}", said);
        // a server that gives the whole file again each time: a second try that brings no more, then the error, the part kept
        fs::remove_file(&to).unwrap();
        asked.lock().unwrap().clear();
        let api = serve(vec![3_000_000; 9], false);
        let e = going_on(&part, &w, &mut |_| {}, &mut || api.download_from("/f", None, &to, true, &mut |_, _| {})).unwrap_err();
        assert_eq!(code_of(&e), Some("RF-301"), "{}", e);
        assert_eq!(asked.lock().unwrap().len(), 5, "one, one more that brought nothing, and the three waits");
        assert!(part.exists() && !to.exists());
        // a route that gives little or nothing is left at once
        fs::remove_file(&part).unwrap();
        for cut in [0, 16_384] {
            asked.lock().unwrap().clear();
            let api = serve(vec![cut; 3], true);
            let e = going_on(&part, &w, &mut |_| {}, &mut || api.download_from("/f", None, &to, true, &mut |_, _| {})).unwrap_err();
            assert!(matches!(code_of(&e), Some("RF-301") | Some("RF-202")), "{}", e);
            assert_eq!(asked.lock().unwrap().len(), 1, "{}", cut);
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn marker_and_vanished() {
        let root = std::env::temp_dir().join(format!("sc64-marker-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let exe = game_exe(&root);
        fs::create_dir_all(exe.parent().unwrap()).unwrap();
        assert_eq!(game_vanished(&root), None, "never installed: not vanished");
        fs::write(&exe, b"MZ a program").unwrap();
        write_marker(&root, "ui-55", "installed");
        assert_eq!(marker(&root).unwrap()["build"], "ui-55");
        assert_eq!(game_vanished(&root), None);
        fs::remove_file(&exe).unwrap();
        let v = game_vanished(&root).unwrap();
        assert!(v.starts_with("RF-404|") && v.contains("ui-55"), "{}", v);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn launch_verdicts() {
        assert_eq!(launch_verdict(Some(0), "info: hi\n"), None);
        assert!(launch_verdict(Some(1), "error: Direct3D 12: D3D12CreateDevice failed (0x887a0004)\n").unwrap().starts_with("RF-504|"));
        // [launch2] (PR-59) the card's report is in every log: an error of another kind is not the card's
        let card = "info: render: card: backend: Direct3D 12, the card's highest feature level 12_1 (the device made at 11_0)\n";
        let map = "error: moho64ui: the game did not load: the simulation did not start; back to the front end\nerror: moho64: cannot load map /maps/astro_crater_battles/astro_crater_battles.scmap: unsupported scmap version at byte 262310\n";
        let v = launch_verdict(None, &format!("{}{}", card, map)).unwrap();
        assert!(v.starts_with("RF-505|") && v.contains("astro_crater_battles.scmap"), "{}", v);
        let noconfig = format!("{}error: moho64ui: --session C:\\x\\play\\sessions\\s.lua: NoConfig\n", card);
        assert!(launch_verdict(Some(1), &noconfig).unwrap().starts_with("RF-503|"));
        assert!(launch_verdict(Some(1), &format!("{}error: Direct3D 12: the card's feature level 11_0 is below 12_0\n", card)).unwrap().starts_with("RF-504|"));
        assert!(launch_verdict(None, card).is_none());
        // [launch3] (PR-82) exit code 4: the menus could not be set up, whatever the log holds
        let v4 = launch_verdict(Some(4), &format!("{}error: uimain.SetupUI FAILED\n", card)).unwrap();
        assert!(v4.starts_with("RF-506|") && v4.contains("exit code 4") && v4.contains("SetupUI"), "{}", v4);
        assert!(launch_verdict(Some(4), "").unwrap().starts_with("RF-506|the game could not set up its menus; please send a problem report (exit code 4)"));
        assert!(launch_verdict(Some(5), "").unwrap().starts_with("RF-502|"));
        assert!(launch_verdict(None, "info: a\nerror: crash: access violation at 0x1\n").unwrap().starts_with("RF-503|"));
        assert!(launch_verdict(Some(0xC0000135u32 as i32), "").unwrap().starts_with("RF-502|the game ended at once: a DLL"));
        assert!(launch_verdict(Some(3), "error: a script failed\n").unwrap().starts_with("RF-503|"));
    }

    #[test]
    fn one_line_words() {
        assert_eq!(one_line("tar.exe: Error opening archive

tar.exe: Error exit delayed
"), "tar.exe: Error opening archive / tar.exe: Error exit delayed");
        assert_eq!(one_line("one"), "one");
    }

    #[test]
    fn masked_and_ids() {
        std::env::set_var("USERNAME", "jdoe"); // (the same as extras2's test: the tests share one environment)
        let t = mask_in(r"C:\Users\jdoe\AppData\Local\x and c:/users/JDOE/y, jdoe's", Some(r"C:\Users\Jdoe"));
        assert!(!t.to_lowercase().contains("jdoe"), "{}", t);
        assert!(t.contains(r"C:\Users\<user>\AppData") && t.contains("c:/users/<user>/y") || t.contains("C:/Users/<user>/y"), "{}", t);
        let id = report_id();
        assert!(id_ok(&id), "{}", id);
        assert!(!id_ok("R-ABCD-EFG") && !id_ok("../../x.txt"));
        assert_eq!(utc_text(1796910302), "2026-12-10 13:45:02");
    }

    // A content's download that fails both ways says each one's words (curl's exit code in words, then the launcher's
    // own client's code); a file the player downloaded themselves is checked, kept where the download would be, and
    // installed as usual with nothing downloaded
    #[test]
    fn manual_file_checked() {
        use sha2::{Digest, Sha256};
        let root = std::env::temp_dir().join(format!("sc64-manual-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let stage = root.join("stage");
        fs::create_dir_all(stage.join("bin")).unwrap();
        fs::create_dir_all(root.join("launcher").join("content")).unwrap();
        fs::write(stage.join("bin").join("t.dll"), b"a dll").unwrap();
        let zip = root.join("t_1.zip");
        let (code, _, err) = run(Command::new(tar_exe()).arg("-a").arg("-c").arg("-f").arg(&zip).arg("-C").arg(&stage).arg("bin")).unwrap();
        assert_eq!(code, Some(0), "{}", err);
        let bytes = fs::read(&zip).unwrap();
        let sha = api::hex(&Sha256::digest(&bytes));
        let closed = { let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap(); let p = l.local_addr().unwrap().port(); drop(l); p };
        let manifest = json!({ "manifest_version": 1, "id": "t", "name": "Test tool 1", "kind": "tool", "version": "1", "path": "{project}/out/t.dll",
            "source": { "kind": "zip", "url": format!("https://127.0.0.1:{}/t_1.zip", closed), "sha256": sha, "bytes": bytes.len(),
                        "folder": "{project}/engines/t/1", "extract_to": "app" },
            "place": [{ "from": "{project}/engines/t/1/app/bin/t.dll", "to": "{project}/out/t.dll" }] });
        fs::write(root.join("launcher").join("content").join("t.json"), manifest.to_string()).unwrap();
        let src = source_of(&Base::light(&root), &content_by_id(&root, "t").unwrap()).unwrap();
        let e = crate::fetch_and_unpack("Test tool 1", &src, "RF-405").unwrap_err();
        assert!(e.starts_with("RF-405|Test tool 1 could not be downloaded from https://127.0.0.1:") && e.contains("curl: couldn't connect to the server (exit 7)")
                && e.contains("The launcher's own download: RF-202"), "{}", e);
        let e = place_manual(&root, "t", b"not it").unwrap_err();
        assert!(e.starts_with("RF-302|that file isn't t_1.zip"), "{}", e);
        assert!(!src.archive.exists(), "a wrong file isn't kept");
        let at = place_manual(&root, "t", &bytes).unwrap();
        assert_eq!(PathBuf::from(&at), src.archive);
        assert_eq!(fs::read(&at).unwrap(), bytes);
        assert_eq!(crate::fetch_and_unpack("Test tool 1", &src, "RF-405"), Ok(false), "unpacked from the player's file, nothing downloaded");
        assert!(src.unpacked.join("bin").join("t.dll").is_file());
        let _ = fs::remove_dir_all(&root);
    }

    // A hidden program's own error words (stderr) are kept now, and a Russian Windows' code pages read
    #[test]
    fn program_words_kept() {
        let missing = std::env::temp_dir().join(format!("sc64-no-such-{}.zip", std::process::id()));
        let into = std::env::temp_dir().join(format!("sc64-into-{}", std::process::id()));
        let _ = fs::create_dir_all(&into);
        let e = untar_by(&tar_exe(), &missing, &into).unwrap_err();
        assert!(e.starts_with("RF-401|tar.exe ended with 1: ") && e.len() > "RF-401|tar.exe ended with 1: ".len() + 5, "tar's own words: {}", e);
        let e = untar_by(Path::new(r"C:\no\such\tar.exe"), &missing, &into).unwrap_err();
        assert!(e.starts_with("RF-401|Windows' tar.exe (C:\\no\\such\\tar.exe) could not be run"), "{}", e);
        // (fix-install) neither can: both say why; a zip the launcher reads itself when tar.exe isn't there
        let e = untar_or_own(Path::new(r"C:\no\such\tar.exe"), &missing, &into).unwrap_err();
        assert!(e.starts_with("RF-401|Windows' tar.exe (C:\\no\\such\\tar.exe) could not be run") && e.contains("The launcher's own reader: "), "{}", e);
        assert!(!tar_ran(&Command::new(r"C:\no\such\tar.exe").output()));
        assert!(tar_ran(&Command::new(tar_exe()).arg("--version").output()));
        let _ = fs::remove_dir_all(&into);
        // "Ошибка" in CP866 and in CP1251: each read in its own page, whichever is tried first
        let cp866 = [0x8E, 0xE8, 0xA8, 0xA1, 0xAA, 0xA0];
        let cp1251 = [0xCE, 0xF8, 0xE8, 0xE1, 0xEA, 0xE0];
        assert_eq!(text_in(&cp866, &[866, 1251]), "Ошибка");
        assert_eq!(text_in(&cp866, &[1251, 866]), "Ошибка");
        assert_eq!(text_in(&cp1251, &[866, 1251]), "Ошибка");
        assert_eq!(text_in("уже UTF-8".as_bytes(), &[866]), "уже UTF-8");
        // curl's exit codes in words
        assert_eq!(curl_meaning(6), "the server's name couldn't be looked up (DNS)");
        assert_eq!(curl_meaning(35), "the secure connection failed (TLS/schannel)");
        assert_eq!(curl_meaning(60), "the server's certificate isn't trusted on this PC");
        for c in [7, 22, 23, 28, 56] {
            assert_ne!(curl_meaning(c), "curl failed", "{}", c);
        }
        // and curl's own words come through: an address nothing answers on
        let to = std::env::temp_dir().join(format!("sc64-curl-{}.partial", std::process::id()));
        let free = { let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap(); let p = l.local_addr().unwrap().port(); drop(l); p };
        let e = curl_fetch(&format!("https://127.0.0.1:{}/x.zip", free), &to).unwrap_err();
        assert!(e.starts_with("curl: couldn't connect to the server (exit 7): curl: (7)"), "{}", e);
        let _ = fs::remove_file(&to);
    }
}
