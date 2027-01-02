// The new unit models (launcher 0.24.0, with game ui-116): the units of the four factions as the open project FA Remastered remade
// them, an optional download. launcher/content/unit-packs.json names each faction's pack: its parts (at most 1 GiB each) with their
// size, SHA-256 and addresses, and what it unpacks to. None of the original game's data is in them.
//   Where they are: <install>/engines/unit-models/<faction>/<UNIT>/export/moho64/..., with ready.json beside the units. The engines
//   folder holds the launcher's other large downloads (the map generator): an update of the game changes releases/play only, one of
//   the launcher its own files, so the packs outlive both; the uninstaller removes the folder when asked to remove the downloads.
//   Downloading: one thread, one faction after the other. Each part is carried on where it stopped (diag.rs going_on, a Range request),
//   also after a restart; the next address when one fails; its SHA-256 checked. Then the faction is unpacked straight from its parts
//   into unpacking-<faction>, every file's path and SHA-256 checked, and put in place by one rename: a half one is never used. Then its
//   parts are deleted. Nothing is fetched or begun while a game of this launcher runs.
//   The player's choices: launcher/state/unit-packs.json.
//   A game's start gets `--remasters <folder>` for each faction that is whole and switched on (add_args).
// The pack format (.fapack: a zip cut into parts, its pack-files.json the list of its files, the textures' bytes reordered so that they
// pack smaller) and the functions `untranspose`, `bc7m_inverse` and `unfilter` are FA Remastered's (ui/tools/fapack.py, MIT licence,
// Copyright (c) its authors: licenses/FA-Remaster-LICENSE.txt), written anew in Rust here.
use crate::diag::{self, drive_of, free_bytes, going_on};
use crate::mapfix::{entry_data, zip_central_in};
use crate::online::{ok, root_of};
use crate::App;
use sc64_online::api::{code_of, hex, local, write_code, Api};
use sc64_online::place;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};
use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom};
use std::panic::{catch_unwind, resume_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

/// Room kept free on the drive besides what a download takes
const SPARE: u64 = 300 << 20;
/// One file of a pack, at most (the largest is 22 MB)
const MAX_FILE: u64 = 400 << 20;
const ENDINGS: [&str; 8] = ["scm", "sca", "dds", "bp", "json", "txt", "md", "bin"];
const READY: &str = "ready.json";
/// (TODO 389) The copy in Russia, beside the Russian site. Providers there slow GitHub down or block it; it is first for a player who
/// seems to need it (`near_russia`), the last way out for everybody else. Its machine also carries the online games: at most RU_MOST
/// bytes a second are taken from it
const RU: &str = "https://ru.reforgedalliance.com/";
const RU_MOST: u64 = 5 << 20;
/// An address that brings less than CRAWL bytes a second over CRAWL_TIME is left for the next one (the part goes on where it is)
const CRAWL: u64 = 60 << 10;
const CRAWL_TIME: Duration = Duration::from_secs(40);

// ---- the list (launcher/content/unit-packs.json) ----

#[derive(Clone, Debug)]
pub(crate) struct Part {
    name: String,
    bytes: u64,
    sha256: String,
    urls: Vec<String>,
}

#[derive(Clone, Debug)]
pub(crate) struct Pack {
    id: String,
    name: String,
    version: String,
    installed: u64,
    files: u64,
    parts: Vec<Part>,
}

impl Pack {
    fn bytes(&self) -> u64 {
        self.parts.iter().map(|p| p.bytes).sum()
    }
}

fn plain(s: &str) -> bool {
    !s.is_empty() && s.len() <= 64 && !s.starts_with('.') && s.chars().all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
}

/// The packs, and the first game build that can show them; no packs when the list isn't there or isn't right
fn listed(root: &Path) -> (Vec<Pack>, u32) {
    let v: Value = fs::read(root.join("launcher").join("content").join("unit-packs.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or(Value::Null);
    let text = |x: &Value, k: &str| x[k].as_str().unwrap_or("").to_string();
    let version = text(&v, "version");
    let packs: Option<Vec<Pack>> = v["packs"].as_array().map(|l| l.as_slice()).unwrap_or(&[]).iter().map(|p| {
        let parts = p["parts"].as_array()?.iter().map(|x| {
            let part = Part {
                name: text(x, "name"), bytes: x["bytes"].as_u64()?, sha256: text(x, "sha256").to_ascii_lowercase(),
                urls: x["urls"].as_array()?.iter().filter_map(Value::as_str).filter(|u| sc64_online::vault::allowed(u) || local(u)).map(str::to_string).collect(),
            };
            (plain(&part.name) && part.bytes > 0 && part.sha256.len() == 64 && !part.urls.is_empty()).then_some(part)
        }).collect::<Option<Vec<Part>>>()?;
        let pack = Pack { id: text(p, "id"), name: text(p, "name"), version: version.clone(), installed: p["installed_bytes"].as_u64()?, files: p["files"].as_u64()?, parts };
        (!pack.id.is_empty() && pack.id.chars().all(|c| c.is_ascii_lowercase()) && !pack.parts.is_empty()).then_some(pack)
    }).collect();
    (packs.unwrap_or_default(), v["from_build"].as_u64().map_or(u32::MAX, |n| n as u32))
}

// ---- the folders ----

fn in_russia(url: &str) -> bool {
    url.starts_with(RU) || (local(url) && url.contains("/ru/"))
}

/// The launcher or Windows speaks Russian, or the server is reached through Moscow
fn near_russia(root: &Path) -> bool {
    let lang = crate::read_settings(root).get("lang").and_then(Value::as_str).unwrap_or_default().to_string();
    lang == "ru" || (lang.is_empty() && crate::windows_ui_language().to_ascii_lowercase().starts_with("ru")) || crate::online::on_mirror(root)
}

/// Up to its last "/": what the parts of one source have in common
fn source(url: &str) -> &str {
    &url[..url.rfind('/').map_or(0, |i| i + 1)]
}

/// The addresses in the order to try them: the one that brought the last part, then Russia's for a player there, then as listed
fn in_order<'a>(urls: &'a [String], last: Option<&str>, russia: bool) -> Vec<&'a String> {
    let mut v: Vec<&String> = urls.iter().collect();
    v.sort_by_key(|u| if last == Some(source(u)) { 0 } else if russia && in_russia(u) { 1 } else { 2 });
    v
}

fn home(root: &Path) -> PathBuf {
    root.join("engines").join("unit-models")
}

fn folder(root: &Path, id: &str) -> PathBuf {
    home(root).join(id)
}

// (".zip" after the part's own name: what has come of it lies beside it as .part, a name of its own for each)
fn part_file(root: &Path, p: &Part) -> PathBuf {
    home(root).join("parts").join(format!("{}.zip", p.name))
}

/// What has come of a part, in bytes
fn have(root: &Path, p: &Part) -> u64 {
    let f = part_file(root, p);
    fs::metadata(&f).or_else(|_| fs::metadata(f.with_extension("part"))).map_or(0, |m| m.len().min(p.bytes))
}

// (files, bytes) below a folder, ready.json left out; None when something in it can't be read
fn measure(dir: &Path) -> Option<(u64, u64)> {
    let (mut files, mut bytes, mut todo) = (0, 0, vec![dir.to_path_buf()]);
    while let Some(d) = todo.pop() {
        for e in fs::read_dir(&d).ok()? {
            let e = e.ok()?;
            let m = e.metadata().ok()?;
            if m.is_dir() {
                todo.push(e.path());
            } else if d != dir || e.file_name() != READY {
                files += 1;
                bytes += m.len();
            }
        }
    }
    Some((files, bytes))
}

/// A faction's folder is there with every file it was unpacked with, by their number and size
fn whole(dir: &Path) -> bool {
    let Some(r) = fs::read(dir.join(READY)).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok()) else { return false };
    measure(dir).map_or(false, |(files, bytes)| files > 0 && r["files"] == json!(files) && r["bytes"] == json!(bytes))
}

// ---- the room on the drive ----

/// The bytes that must be free to download and unpack these, one after the other: [(still to come, unpacked, already here in parts)].
/// Each pack's parts are deleted before the next one is fetched.
fn room_for(packs: &[(u64, u64, u64)]) -> u64 {
    let (mut used, mut most) = (0i64, 0i64);
    for &(rest, unpacked, here) in packs {
        most = most.max(used + rest as i64 + unpacked as i64);
        used += unpacked as i64 - here as i64;
    }
    most.max(0) as u64 + SPARE
}

fn no_room(root: &Path, need: u64, free: u64) -> Value {
    json!({ "code": "space", "need": need, "free": free, "missing": need.saturating_sub(free), "drive": drive_of(root) })
}

// ---- unpacking ----

/// The parts of a pack, read as the one file they were cut from
struct Joined {
    files: Vec<(File, u64)>,
    at: u64,
    len: u64,
}

impl Joined {
    fn open(parts: &[PathBuf]) -> io::Result<Joined> {
        let files = parts.iter().map(|p| File::open(p).and_then(|f| f.metadata().map(|m| (f, m.len())))).collect::<io::Result<Vec<_>>>()?;
        Ok(Joined { len: files.iter().map(|f| f.1).sum(), files, at: 0 })
    }
}

impl Read for Joined {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let mut start = 0;
        for (f, len) in self.files.iter_mut() {
            if self.at < start + *len {
                let most = (start + *len - self.at).min(buf.len() as u64) as usize;
                f.seek(SeekFrom::Start(self.at - start))?;
                let n = f.read(&mut buf[..most])?;
                self.at += n as u64;
                return Ok(n);
            }
            start += *len;
        }
        Ok(0)
    }
}

impl Seek for Joined {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        let at = match to {
            SeekFrom::Start(n) => n as i64,
            SeekFrom::End(n) => self.len as i64 + n,
            SeekFrom::Current(n) => self.at as i64 + n,
        };
        self.at = u64::try_from(at).map_err(|_| io::Error::from(io::ErrorKind::InvalidInput))?;
        Ok(self.at)
    }
}

/// Blocks of `bs` bytes put together again from their first bytes, then their second bytes, ... (fapack.py untranspose)
fn untranspose(data: &[u8], bs: usize) -> Vec<u8> {
    let n = data.len() / bs;
    let mut out = vec![0u8; n * bs];
    for (i, plane) in data.chunks_exact(n.max(1)).take(bs).enumerate() {
        for (block, b) in out.chunks_exact_mut(bs).zip(plane) {
            block[i] = *b;
        }
    }
    out
}

/// BC7 blocks put together again: first every block's first byte, whose lowest set bit is the block's mode; then, one mode after the
/// other, the 15 other bytes of that mode's blocks, as `untranspose` takes them (fapack.py bc7m_inverse)
fn bc7m_inverse(t: &[u8], n: usize) -> Result<Vec<u8>, String> {
    let mode = |b: u8| b.trailing_zeros() as usize; // (0 gives 8)
    let first = t.get(..n).ok_or("bc7m: too short")?;
    let mut count = [0usize; 9];
    first.iter().for_each(|&b| count[mode(b)] += 1);
    let (mut base, mut pos) = ([0usize; 9], n);
    for m in 0..9 {
        base[m] = pos;
        pos += 15 * count[m];
    }
    if pos != t.len() {
        return Err("bc7m: the groups do not add up to the data".into());
    }
    let (mut out, mut at) = (vec![0u8; n * 16], [0usize; 9]);
    for (block, &b) in out.chunks_exact_mut(16).zip(first) {
        let m = mode(b);
        block[0] = b;
        for (j, x) in block[1..].iter_mut().enumerate() {
            *x = t[base[m] + j * count[m] + at[m]];
        }
        at[m] += 1;
    }
    Ok(out)
}

/// A reordered file as it was: its header as it is, the rest put in order, what is left over after the last whole block as it is
/// (fapack.py unfilter_entry)
fn unfilter(entry: &[u8], filter: &str, header: usize) -> Result<Vec<u8>, String> {
    let bs = match filter {
        "t8" => 8,
        "t16" | "bc7m" => 16,
        _ => return Err(format!("unknown filter {}", filter)),
    };
    let body = entry.get(header..).ok_or("shorter than its header")?;
    let n = body.len() / bs;
    let (blocks, rest) = body.split_at(n * bs);
    let mut out = entry[..header].to_vec();
    out.extend(if filter == "bc7m" { bc7m_inverse(blocks, n)? } else { untranspose(blocks, bs) });
    out.extend_from_slice(rest);
    Ok(out)
}

/// A pack's path, units/<UNIT>/..., as the path below the faction's folder; None for anything else
fn path_in(path: &str) -> Option<PathBuf> {
    let mut parts = path.strip_prefix("units/")?.split('/').peekable();
    let unit = parts.next().filter(|u| !u.is_empty() && u.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'))?;
    let mut out = PathBuf::from(unit);
    parts.peek()?;
    for p in parts {
        // (Windows drops a dot or a space at a name's end, and "aux", "nul" and the like are no files)
        let stem = p.split('.').next().unwrap_or("").trim_end().to_ascii_lowercase();
        let device = matches!(stem.as_str(), "con" | "prn" | "aux" | "nul") || (stem.len() == 4 && (stem.starts_with("com") || stem.starts_with("lpt")) && stem.ends_with(|c: char| c.is_ascii_digit()));
        if stem.is_empty() || device || p.contains("..") || p.ends_with(['.', ' ']) || p.starts_with(' ') || !p.chars().all(|c| c.is_ascii_alphanumeric() || "_-. ".contains(c)) {
            return None;
        }
        out.push(p);
    }
    let known = out.extension().map_or(false, |e| ENDINGS.contains(&e.to_string_lossy().to_ascii_lowercase().as_str()));
    (known && path.len() <= 160).then_some(out)
}

struct Target {
    to: PathBuf,
    bytes: u64,
    sha256: String,
}

/// One entry of the zip and the files it gives (itself, and those that are the same)
struct Job {
    entry: crate::mapfix::Cen,
    filter: Option<(String, usize)>,
    targets: Vec<Target>,
}

/// The pack's own list of its files (pack-files.json), all of it checked before anything is written
fn jobs_of(zip: &mut Joined, pack: &Pack) -> Result<Vec<Job>, String> {
    let mut entries: HashMap<String, crate::mapfix::Cen> = zip_central_in(zip, 437)?.into_iter().map(|e| (e.name.clone(), e)).collect();
    let list = entries.remove("pack-files.json").filter(|e| e.size < 32 << 20 && e.csize < 32 << 20).ok_or("the pack has no list of its files")?;
    let list: Value = serde_json::from_slice(&entry_data(zip, &list)?).map_err(|e| format!("the pack's list of its files: {}", e))?;
    let list = list["files"].as_array().ok_or("the pack has no list of its files")?;
    let (mut jobs, mut at, mut seen, mut bytes) = (Vec::<Job>::new(), HashMap::<&str, usize>::new(), HashSet::new(), 0u64);
    for copies in [false, true] {
        for f in list.iter().filter(|f| f["copy_of"].is_string() == copies) {
            let path = f["path"].as_str().unwrap_or("");
            let to = path_in(path).ok_or_else(|| format!("{} is not a path the launcher unpacks", path))?;
            if !seen.insert(path.to_ascii_lowercase()) {
                return Err(format!("{} is in the pack twice", path));
            }
            let target = Target { to, bytes: f["bytes"].as_u64().unwrap_or(u64::MAX), sha256: f["sha256"].as_str().unwrap_or("").to_ascii_lowercase() };
            bytes = bytes.saturating_add(target.bytes);
            if copies {
                let i = f["copy_of"].as_str().and_then(|c| at.get(c)).ok_or_else(|| format!("{} is a copy of a file the pack does not have", path))?;
                jobs[*i].targets.push(target);
                continue;
            }
            let entry = entries.remove(path).ok_or_else(|| format!("{} is not in the pack", path))?;
            if entry.flags & 1 != 0 || !matches!(entry.method, 0 | 8) || entry.link || entry.size.max(entry.csize) > MAX_FILE {
                return Err(format!("{} is stored in a way the launcher doesn't take", path));
            }
            let filter = f["filter"].as_str().map(|n| (n.to_string(), f["filter_header"].as_u64().unwrap_or(u64::MAX) as usize));
            at.insert(path, jobs.len());
            jobs.push(Job { entry, filter, targets: vec![target] });
        }
    }
    if (seen.len() as u64, bytes) != (pack.files, pack.installed) {
        return Err(format!("the pack holds {} files of {} bytes, not the {} of {} it should", seen.len(), bytes, pack.files, pack.installed));
    }
    Ok(jobs)
}

fn unpack_one(zip: &mut Joined, job: &Job, into: &Path) -> Result<u64, String> {
    let mut data = entry_data(zip, &job.entry)?;
    if let Some((name, header)) = &job.filter {
        data = unfilter(&data, name, *header).map_err(|e| format!("{}: {}", job.entry.name, e))?;
    }
    let sha = hex(&Sha256::digest(&data));
    for t in &job.targets {
        if data.len() as u64 != t.bytes || sha != t.sha256 {
            return Err(format!("{}: its SHA-256 is not the one the pack names", t.to.display()));
        }
        let to = into.join(&t.to);
        fs::create_dir_all(to.parent().unwrap_or(into)).and_then(|_| fs::write(&to, &data)).map_err(|e| format!("{}|{}: {}", write_code(&e), to.display(), e))?;
    }
    Ok(data.len() as u64 * job.targets.len() as u64)
}

fn threads() -> usize {
    (std::thread::available_parallelism().map_or(2, |n| n.get()) / 2).clamp(1, 6)
}

#[cfg(windows)]
fn calm_thread() {
    #[link(name = "kernel32")]
    extern "system" {
        fn GetCurrentThread() -> isize;
        fn SetThreadPriority(thread: isize, priority: i32) -> i32;
    }
    unsafe { SetThreadPriority(GetCurrentThread(), -1) }; // (THREAD_PRIORITY_BELOW_NORMAL)
}
#[cfg(not(windows))]
fn calm_thread() {}

/// A pack unpacked from its parts into `into` (made new), several files at once; `done` counts the bytes written. Ok(false): stopped
/// by `go`.
fn unpack(parts: &[PathBuf], pack: &Pack, into: &Path, done: &AtomicU64, go: &(dyn Fn() -> bool + Sync)) -> Result<bool, String> {
    let open = || Joined::open(parts).map_err(|e| format!("the downloaded parts could not be read: {}", e));
    let jobs = jobs_of(&mut open()?, pack)?;
    place::remove_dir(into, place::SHORT).and_then(|_| fs::create_dir_all(into)).map_err(|e| format!("{}|{}: {}", write_code(&e), into.display(), e))?;
    let (next, stop, failed) = (AtomicUsize::new(0), AtomicBool::new(false), Mutex::new(None::<String>));
    std::thread::scope(|s| {
        for _ in 0..threads() {
            s.spawn(|| {
                calm_thread();
                let r = open().and_then(|mut zip| {
                    while let Some(job) = jobs.get(next.fetch_add(1, Ordering::Relaxed)) {
                        if stop.load(Ordering::Relaxed) || !go() {
                            stop.store(true, Ordering::Relaxed);
                            break;
                        }
                        done.fetch_add(unpack_one(&mut zip, job, into)?, Ordering::Relaxed);
                    }
                    Ok(())
                });
                if let Err(e) = r {
                    stop.store(true, Ordering::Relaxed);
                    failed.lock().unwrap().get_or_insert(e);
                }
            });
        }
    });
    match failed.into_inner().unwrap() {
        Some(e) => Err(e),
        None => Ok(!stop.into_inner()),
    }
}

// ---- the downloads ----

#[derive(Default)]
struct Now {
    id: String,
    phase: &'static str, // "download", "check", "unpack"
    done: u64,           // (of this pack, in the phase)
    total: u64,
    note: &'static str, // "net": no connection, tried again by itself; "game": waits for the game to end
    marks: VecDeque<(Instant, u64)>,
}

impl Now {
    fn at(&mut self, done: u64) {
        let t = Instant::now();
        (self.done, self.note) = (done, "");
        if self.marks.back().map_or(true, |m| t - m.0 >= Duration::from_millis(250)) {
            self.marks.push_back((t, done));
        }
        while self.marks.front().map_or(false, |m| t - m.0 > Duration::from_secs(8)) {
            self.marks.pop_front();
        }
    }

    /// Bytes a second over the last seconds
    fn speed(&self) -> u64 {
        match (self.marks.front(), self.marks.back()) {
            (Some(a), Some(b)) if b.0 - a.0 >= Duration::from_millis(900) && b.0.elapsed() < Duration::from_secs(5) && b.1 >= a.1 => ((b.1 - a.1) as f64 / (b.0 - a.0).as_secs_f64()) as u64,
            _ => 0,
        }
    }
}

#[derive(Default)]
struct Inner {
    want: BTreeSet<String>,
    run: BTreeSet<String>, // (asked for since the list of wishes was last empty: what the progress is out of)
    off: BTreeSet<String>,
    paused: bool,
    hidden: bool, // ("Not now" on the card)
    working: bool,
    now: Now,
    error: Option<Value>,
    whole: HashMap<String, (Instant, bool)>, // (looked at, for the page, which asks every second)
    source: Option<String>, // (TODO 389: the address that brought the last part)
}

/// Why a pack's work stopped before its end
enum Halt {
    Stopped, // (paused, or the pack is no longer wanted)
    Game,
    Net(String),
    Bad(Value),
}

pub(crate) struct Packs {
    root: PathBuf,
    packs: Vec<Pack>,
    from_build: u32,
    inner: Mutex<Inner>,
    game: fn(&Path) -> bool,
    wait: Duration,
    crawl: Duration,
}

fn state_file(root: &Path) -> PathBuf {
    root.join("launcher").join("state").join("unit-packs.json")
}

fn choices(root: &Path) -> Value {
    fs::read(state_file(root)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or(Value::Null)
}

fn names(v: &Value) -> BTreeSet<String> {
    v.as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_string).collect()
}

impl Packs {
    fn open(root: &Path, game: fn(&Path) -> bool, wait: Duration) -> Arc<Packs> {
        let (packs, from_build) = listed(root);
        let c = choices(root);
        let known = |k: &str| names(&c[k]).into_iter().filter(|id| packs.iter().any(|p| &p.id == id)).collect::<BTreeSet<_>>();
        let inner = Inner { want: known("want"), run: known("run"), off: known("off"), paused: c["paused"] == true, hidden: c["hidden"] == true, ..Inner::default() };
        Arc::new(Packs { root: root.to_path_buf(), packs, from_build, inner: Mutex::new(inner), game, wait, crawl: CRAWL_TIME.min(wait * 2) })
    }

    fn keep(&self, s: &Inner) -> Result<(), String> {
        let f = state_file(&self.root);
        let text = serde_json::to_string_pretty(&json!({ "want": s.want, "run": s.run, "off": s.off, "paused": s.paused, "hidden": s.hidden })).unwrap_or_default();
        let tmp = f.with_extension("new");
        fs::create_dir_all(f.parent().unwrap_or(&self.root)).and_then(|_| fs::write(&tmp, text)).and_then(|_| place::replace_file(&tmp, &f))
            .map_err(|e| format!("Could not save the setting: {}", e))
    }

    fn log(&self, line: &str) {
        diag::log(&self.root, &format!("unit models: {}", diag::mask(line)));
    }

    fn pack(&self, id: &str) -> Result<&Pack, String> {
        self.packs.iter().find(|p| p.id == id).ok_or_else(|| format!("There is no such pack: {}", id))
    }

    fn here(&self, p: &Pack) -> u64 {
        p.parts.iter().map(|x| have(&self.root, x)).sum()
    }

    fn room(&self, packs: &[&Pack]) -> Result<(), Value> {
        let need = room_for(&packs.iter().map(|p| { let h = self.here(p); (p.bytes() - h, p.installed, h) }).collect::<Vec<_>>());
        match free_bytes(&home(&self.root)) {
            Some(free) if free < need => Err(no_room(&self.root, need, free)),
            _ => Ok(()),
        }
    }

    /// The faction is here and whole (looked at again after half a minute)
    fn is_whole(&self, s: &mut Inner, id: &str) -> bool {
        if let Some((at, w)) = s.whole.get(id) {
            if at.elapsed() < Duration::from_secs(30) {
                return *w;
            }
        }
        let w = whole(&folder(&self.root, id));
        s.whole.insert(id.into(), (Instant::now(), w));
        w
    }

    // ---- what the page asks ----

    fn status(&self) -> Value {
        let s = &mut *self.inner.lock().unwrap();
        let (mut run_done, mut run_total) = (0, 0);
        let packs: Vec<Value> = self.packs.iter().map(|p| {
            let (wanted, here) = (s.want.contains(&p.id), self.here(p));
            let ready = !wanted && self.is_whole(s, &p.id);
            if s.run.contains(&p.id) {
                run_total += p.bytes();
                run_done += if ready { p.bytes() } else { here };
            }
            let state = if ready { "ready" } else if s.working && s.now.id == p.id && wanted { s.now.phase } else if wanted { "waiting" } else if folder(&self.root, &p.id).is_dir() { "broken" } else { "none" };
            json!({ "id": p.id, "name": p.name, "bytes": p.bytes(), "installed": p.installed, "here": here, "state": state, "on": !s.off.contains(&p.id) })
        }).collect();
        let now = if s.working && !s.want.is_empty() {
            json!({ "id": s.now.id, "phase": s.now.phase, "done": s.now.done, "total": s.now.total, "speed": s.now.speed(), "note": s.now.note })
        } else {
            Value::Null
        };
        json!({ "ok": true, "fromBuild": self.from_build, "hidden": s.hidden, "paused": s.paused, "packs": packs, "now": now, "error": s.error,
                "done": run_done, "total": run_total, "folder": home(&self.root).display().to_string() })
    }

    fn get(self: &Arc<Self>, ids: &[String]) -> Result<Value, String> {
        ids.iter().try_for_each(|id| self.pack(id).map(|_| ()))?;
        {
            let s = &mut *self.inner.lock().unwrap();
            let mut want = s.want.clone();
            for id in ids {
                s.whole.remove(id);
                if !self.is_whole(s, id) {
                    want.insert(id.clone());
                }
            }
            if let Err(e) = self.room(&self.packs.iter().filter(|p| want.contains(&p.id)).collect::<Vec<_>>()) {
                return Ok(json!({ "ok": false, "room": e }));
            }
            if s.want.is_empty() {
                s.run.clear();
            }
            s.run.extend(want.iter().cloned());
            (s.want, s.paused, s.error) = (want, false, None);
            self.keep(s)?;
        }
        self.start();
        Ok(self.status())
    }

    fn pause(self: &Arc<Self>, on: bool) -> Result<Value, String> {
        {
            let s = &mut *self.inner.lock().unwrap();
            (s.paused, s.error) = (on, None);
            s.now.marks.clear();
            self.keep(s)?;
        }
        self.start();
        Ok(self.status())
    }

    fn switch(&self, id: &str, on: bool) -> Result<Value, String> {
        self.pack(id)?;
        {
            let s = &mut *self.inner.lock().unwrap();
            if on { s.off.remove(id); } else { s.off.insert(id.into()); }
            self.keep(s)?;
        }
        Ok(self.status())
    }

    fn hide(&self) -> Result<Value, String> {
        {
            let s = &mut *self.inner.lock().unwrap();
            s.hidden = true;
            self.keep(s)?;
        }
        Ok(self.status())
    }

    /// A faction deleted, or its download given up
    fn remove(&self, id: &str) -> Result<Value, String> {
        let p = self.pack(id)?;
        let dir = folder(&self.root, id);
        if dir.exists() && (self.game)(&self.root) {
            return Err("game|A game is running".into());
        }
        let busy = {
            let s = &mut *self.inner.lock().unwrap();
            s.want.remove(id);
            s.run.remove(id);
            s.whole.remove(id);
            s.error = None;
            self.keep(s)?;
            s.working && s.now.id == id // (its thread deletes the parts itself when it sees that it is no longer wanted)
        };
        if !busy {
            self.drop_parts(p);
        }
        // (out of its place in one step, so that what is left of it is never used)
        let away = home(&self.root).join(format!("removing-{}", id));
        place::remove_dir(&away, place::SHORT).and_then(|_| if dir.exists() { place::rename(&dir, &away) } else { Ok(()) })
            .map_err(|e| format!("write|{}: {}", dir.display(), e))?;
        if let Err(e) = place::remove_dir(&away, place::SHORT) {
            self.log(&format!("{} is not all deleted yet, the next start goes on: {}", away.display(), e));
        }
        self.log(&format!("{} removed", id));
        Ok(self.status())
    }

    fn drop_parts(&self, p: &Pack) {
        for x in &p.parts {
            let f = part_file(&self.root, x);
            let _ = fs::remove_file(f.with_extension("part"));
            let _ = fs::remove_file(f);
        }
        let _ = fs::remove_dir(home(&self.root).join("parts")); // (only when it is empty)
    }

    /// What an earlier run of the launcher left: half-unpacked and half-deleted factions, parts nobody waits for
    fn tidy(&self) {
        // (nothing is begun meanwhile: `start` waits for the thread it takes this for, and `begin` calls it afterwards)
        if std::mem::replace(&mut self.inner.lock().unwrap().working, true) {
            return;
        }
        for e in fs::read_dir(home(&self.root)).into_iter().flatten().flatten() {
            let n = e.file_name().to_string_lossy().into_owned();
            if n.starts_with("unpacking-") || n.starts_with("removing-") {
                let _ = place::remove_dir(&e.path(), place::SHORT);
            }
        }
        let want = self.inner.lock().unwrap().want.clone();
        self.packs.iter().filter(|p| !want.contains(&p.id)).for_each(|p| self.drop_parts(p));
        self.inner.lock().unwrap().working = false;
    }

    // ---- the thread ----

    /// The thread started, when something is wanted and it doesn't run
    fn start(self: &Arc<Self>) {
        {
            let s = &mut *self.inner.lock().unwrap();
            if s.working || s.paused || s.want.is_empty() {
                return;
            }
            s.working = true;
        }
        let me = self.clone();
        if std::thread::Builder::new().name("sc64-unit-models".into()).spawn(move || me.work()).is_err() {
            self.inner.lock().unwrap().working = false;
        }
    }

    fn work(&self) {
        calm_thread();
        loop {
            let pack = {
                let s = &mut *self.inner.lock().unwrap();
                let next = self.packs.iter().find(|p| s.want.contains(&p.id)).filter(|_| !s.paused && s.error.is_none());
                let Some(p) = next else {
                    s.working = false;
                    return;
                };
                s.now = Now { id: p.id.clone(), phase: "download", done: self.here(p), total: p.bytes(), note: s.now.note, ..Now::default() };
                p
            };
            match self.one(pack) {
                Ok(()) => {
                    let wanted = {
                        let s = &mut *self.inner.lock().unwrap();
                        s.whole.remove(&pack.id);
                        let wanted = s.want.remove(&pack.id);
                        let _ = self.keep(s);
                        wanted
                    };
                    // (removed in the moment it was put in place)
                    if !wanted {
                        let _ = place::remove_dir(&folder(&self.root, &pack.id), place::SHORT);
                    }
                }
                Err(Halt::Stopped) => {}
                Err(Halt::Game) => self.rest("game", &pack.id, Duration::MAX),
                Err(Halt::Net(e)) => {
                    self.log(&format!("{}: {}", pack.id, e));
                    self.rest("net", &pack.id, self.wait);
                }
                Err(Halt::Bad(e)) => {
                    self.log(&format!("{} stopped: {}", pack.id, e));
                    self.inner.lock().unwrap().error = Some(e);
                }
            }
            if !self.inner.lock().unwrap().want.contains(&pack.id) {
                self.drop_parts(pack);
            }
        }
    }

    fn go(&self, id: &str) -> bool {
        let s = self.inner.lock().unwrap();
        !s.paused && s.error.is_none() && s.want.contains(id)
    }

    /// Waits at most `most`, and for the end of a game, as long as the pack is still wanted
    fn rest(&self, note: &'static str, id: &str, most: Duration) {
        let t0 = Instant::now();
        let step = self.wait.min(Duration::from_millis(500));
        while self.go(id) && t0.elapsed() < most && (note != "game" || (self.game)(&self.root)) {
            self.inner.lock().unwrap().now.note = note;
            std::thread::sleep(step);
        }
    }

    fn phase(&self, phase: &'static str, done: u64, total: u64) {
        let s = &mut *self.inner.lock().unwrap();
        (s.now.phase, s.now.done, s.now.total) = (phase, done, total);
        s.now.marks.clear();
    }

    /// One faction: its parts fetched and checked, unpacked, put in place
    fn one(&self, p: &Pack) -> Result<(), Halt> {
        let dir = folder(&self.root, &p.id);
        if whole(&dir) {
            return Ok(());
        }
        self.room(&[p]).map_err(Halt::Bad)?;
        let mut before = 0;
        for x in &p.parts {
            self.part(p, x, before)?;
            before += x.bytes;
        }
        if (self.game)(&self.root) {
            return Err(Halt::Game);
        }
        self.phase("unpack", 0, p.installed);
        let side = home(&self.root).join(format!("unpacking-{}", p.id));
        let parts: Vec<PathBuf> = p.parts.iter().map(|x| part_file(&self.root, x)).collect();
        let (done, t0) = (AtomicU64::new(0), Instant::now());
        let r = unpack(&parts, p, &side, &done, &|| {
            self.inner.lock().unwrap().now.done = done.load(Ordering::Relaxed);
            self.go(&p.id)
        });
        let bad = |code: &str, e: String| {
            let _ = place::remove_dir(&side, place::SHORT);
            Halt::Bad(json!({ "code": code, "text": diag::mask(&e) }))
        };
        match r {
            Ok(true) => {}
            Ok(false) => {
                let _ = place::remove_dir(&side, place::SHORT);
                return Err(Halt::Stopped);
            }
            Err(e) => {
                // (the drive has filled up since, or can't be written; else the parts, right when they came, are no longer)
                return Err(match code_of(&e) {
                    Some("RF-303") => { let _ = place::remove_dir(&side, place::SHORT); Halt::Bad(self.room(&[p]).err().unwrap_or_else(|| json!({ "code": "write", "text": diag::mask(&e[7..]) }))) }
                    Some(_) => bad("write", e[7..].to_string()),
                    None => { self.drop_parts(p); bad("damaged", e) }
                });
            }
        }
        let text = serde_json::to_string(&json!({ "version": p.version, "files": p.files, "bytes": p.installed })).unwrap_or_default();
        fs::write(side.join(READY), text)
            .and_then(|_| place::remove_dir(&dir, place::SHORT))
            .and_then(|_| place::rename(&side, &dir))
            .map_err(|e| bad("write", format!("{}: {}", dir.display(), e)))?;
        self.log(&format!("{}: {} files unpacked in {:.1} s", p.id, p.files, t0.elapsed().as_secs_f64()));
        self.drop_parts(p);
        Ok(())
    }

    /// One part fetched, or taken as it is when it is here already; `before`: the bytes of the parts before it
    fn part(&self, p: &Pack, x: &Part, before: u64) -> Result<(), Halt> {
        let to = part_file(&self.root, x);
        if fs::metadata(&to).map_or(false, |m| m.len() == x.bytes) {
            self.phase("check", before, p.bytes());
            if crate::sha256_hex(&to).as_deref() == Some(x.sha256.as_str()) {
                return Ok(());
            }
        }
        let _ = fs::remove_file(&to);
        self.phase("download", before + have(&self.root, x), p.bytes());
        let (mut net, mut damaged) = (Vec::new(), false);
        let last = self.inner.lock().unwrap().source.clone();
        let urls = in_order(&x.urls, last.as_deref(), near_russia(&self.root));
        for (i, &url) in urls.iter().enumerate() {
            let (calm, more) = (in_russia(url), i + 1 < urls.len());
            // (a stop ends the download where it reads: the closure below leaves it by unwinding, and its connection is closed with it)
            let halt: RefCell<Option<Halt>> = RefCell::new(None);
            let looked = RefCell::new(None::<Instant>);
            let crawls = std::cell::Cell::new(false);
            let stopped = || {
                if !self.go(&p.id) {
                    return Some(Halt::Stopped);
                }
                let due = looked.borrow().map_or(true, |t: Instant| t.elapsed() >= self.wait.min(Duration::from_secs(3)));
                if due {
                    *looked.borrow_mut() = Some(Instant::now());
                }
                (due && (self.game)(&self.root)).then_some(Halt::Game)
            };
            let proxy = diag::system_proxy();
            let mut one = || {
                if let Some(h) = stopped() {
                    *halt.borrow_mut() = Some(h);
                    return Err("stopped".to_string());
                }
                let api = Api::public(url, proxy.as_deref(), Duration::from_secs(20), Duration::from_secs(30))?;
                let (t0, mut first, mut mark) = (Instant::now(), None, (Instant::now(), None));
                let mut progress = |done: u64, _| {
                    if done > x.bytes {
                        resume_unwind(Box::new(()));
                    }
                    let begin = *first.get_or_insert(done);
                    if calm {
                        let due = Duration::from_secs_f64((done - begin) as f64 / RU_MOST as f64);
                        std::thread::sleep(due.saturating_sub(t0.elapsed()).min(Duration::from_millis(500)));
                    }
                    let (since, was) = (mark.0, *mark.1.get_or_insert(done));
                    if since.elapsed() >= self.crawl {
                        if more && done - was < (CRAWL as f64 * since.elapsed().as_secs_f64()) as u64 {
                            crawls.set(true);
                            resume_unwind(Box::new(()));
                        }
                        mark = (Instant::now(), Some(done));
                    }
                    self.inner.lock().unwrap().now.at(before + done);
                    if let Some(h) = stopped() {
                        *halt.borrow_mut() = Some(h);
                        resume_unwind(Box::new(()));
                    }
                };
                catch_unwind(AssertUnwindSafe(|| api.download_from("", None, &to, true, &mut progress))).unwrap_or_else(|_| {
                    if crawls.get() {
                        return Err("too slow, the next address is tried".into());
                    }
                    if halt.borrow().is_none() {
                        let _ = fs::remove_file(to.with_extension("part"));
                        return Err("RF-302|more came than the file has".into());
                    }
                    Err("stopped".into())
                })
            };
            let got = going_on(&to.with_extension("part"), &[self.wait.min(Duration::from_secs(2)), self.wait.min(Duration::from_secs(5))], &mut |w| self.log(&format!("{}: {}", x.name, w)), &mut one);
            if let Some(h) = halt.into_inner() {
                return Err(h);
            }
            match got {
                Ok(sha) if hex(&sha) == x.sha256 && fs::metadata(&to).map_or(false, |m| m.len() == x.bytes) => {
                    self.inner.lock().unwrap().source = Some(source(url).to_string());
                    return Ok(());
                }
                Ok(_) => {
                    let _ = fs::remove_file(&to);
                    damaged = true;
                    self.log(&format!("{} from {} is not the file it should be: deleted", x.name, url));
                }
                Err(e) => match code_of(&e) {
                    Some("RF-303") => return Err(Halt::Bad(self.room(&[p]).err().unwrap_or_else(|| json!({ "code": "write", "text": diag::mask(&e[7..]) })))),
                    Some("RF-304") => return Err(Halt::Bad(json!({ "code": "write", "text": diag::mask(&e[7..]) }))),
                    Some("RF-302") => damaged = true,
                    _ => net.push(format!("{}: {}", url, e)),
                },
            }
        }
        // (an address that didn't answer may do so later; when all of them answered with something else, the player is told)
        if damaged && net.is_empty() {
            return Err(Halt::Bad(json!({ "code": "damaged", "text": x.name })));
        }
        Err(Halt::Net(net.join("; ")))
    }
}

// ---- a game's start ----

/// A battle with Vanilla's rules: the new models stay out of it. A replay or saved game says so in its header
fn vanilla(kind: &str, config: &Value) -> bool {
    let mode = match kind {
        "skirmish" => config["options"]["ReforgedMode"].clone(),
        "online" => config["lobby_mode"].clone(),
        "replay" | "continue" => {
            let mut head = Vec::new();
            let _ = File::open(config[if kind == "replay" { "replay" } else { "save" }].as_str().unwrap_or("")).and_then(|f| f.take(1 << 20).read_to_end(&mut head));
            sc64_replay::header(&head).map_or(Value::Null, |h| h.scenario["Options"]["ReforgedMode"].clone())
        }
        _ => Value::Null,
    };
    mode == "vanilla"
}

/// `--remasters <folder>` for each faction that is here, whole and switched on, added to a start of `kind` ("skirmish", "online",
/// "replay", "continue", "campaign"; the screens where the mode is only chosen in the game get none), before a "--" that begins the
/// game's own words. Nothing for LOUD mode, a Vanilla battle, or a game build that doesn't know them.
pub(crate) fn add_args(root: &Path, manifest: &Value, kind: &str, config: &Value, exe: &str, args: &mut Vec<String>) {
    if !matches!(kind, "skirmish" | "online" | "replay" | "continue" | "campaign") || names(&manifest["needs"]["content"]).contains("loud") {
        return;
    }
    let (packs, from_build) = listed(root);
    let build = Path::new(exe).ancestors().nth(2).map(crate::oldgame::build_in).and_then(|b| crate::mapgen::build_number(&b)).unwrap_or(0);
    if build < from_build || vanilla(kind, config) {
        return;
    }
    let off = names(&choices(root)["off"]);
    let add: Vec<String> = packs.iter().filter(|p| !off.contains(&p.id)).map(|p| folder(root, &p.id)).filter(|d| whole(d))
        .flat_map(|d| ["--remasters".to_string(), d.display().to_string()]).collect();
    let at = args.iter().position(|a| a == "--").unwrap_or(args.len());
    args.splice(at..at, add);
}

// ---- the page's commands ----

static PACKS: OnceLock<Arc<Packs>> = OnceLock::new();

fn packs_of(root: &Path) -> &'static Arc<Packs> {
    PACKS.get_or_init(|| Packs::open(root, |r| crate::own_game_running(r).is_some(), Duration::from_secs(20)))
}

/// At the launcher's start: what was left is cleared away, and a download that was going on goes on
pub(crate) fn begin(root: &Path) {
    let p = packs_of(root);
    p.tidy();
    p.start();
}

async fn with(app: tauri::State<'_, App>, f: impl FnOnce(&'static Arc<Packs>) -> Result<Value, String> + Send + 'static) -> Result<Value, String> {
    let root = root_of(&app)?;
    let v = crate::online::off(move || f(packs_of(&root))).await?;
    // (an answer that says "not enough room" keeps its own ok: false)
    Ok(match v {
        Ok(v) if v.get("ok").is_some() => v,
        v => ok(v),
    })
}

#[tauri::command]
pub async fn unit_packs(app: tauri::State<'_, App>) -> Result<Value, String> {
    with(app, |p| Ok(p.status())).await
}

#[tauri::command]
pub async fn unit_packs_get(app: tauri::State<'_, App>, ids: Vec<String>) -> Result<Value, String> {
    with(app, move |p| p.get(&ids)).await
}

#[tauri::command]
pub async fn unit_packs_pause(app: tauri::State<'_, App>, on: bool) -> Result<Value, String> {
    with(app, move |p| p.pause(on)).await
}

#[tauri::command]
pub async fn unit_packs_remove(app: tauri::State<'_, App>, id: String) -> Result<Value, String> {
    with(app, move |p| p.remove(&id)).await
}

#[tauri::command]
pub async fn unit_packs_use(app: tauri::State<'_, App>, id: String, on: bool) -> Result<Value, String> {
    with(app, move |p| p.switch(&id, on)).await
}

#[tauri::command]
pub async fn unit_packs_hide(app: tauri::State<'_, App>) -> Result<Value, String> {
    with(app, |p| p.hide()).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Write};
    use std::net::{TcpListener, TcpStream};

    // ---- the filters ----

    fn transpose(d: &[u8], bs: usize) -> Vec<u8> {
        (0..bs).flat_map(|i| d.chunks_exact(bs).map(move |b| b[i])).collect()
    }

    // (fapack.py filter_body, for the tests)
    fn filtered(data: &[u8], filter: &str, header: usize) -> Vec<u8> {
        let bs = if filter == "t8" { 8 } else { 16 };
        let body = &data[header..];
        let (whole, tail) = body.split_at(body.len() / bs * bs);
        let mut out = data[..header].to_vec();
        if filter == "bc7m" {
            out.extend(whole.chunks_exact(16).map(|b| b[0]));
            for m in 0..9 {
                let group: Vec<u8> = whole.chunks_exact(16).filter(|b| b[0].trailing_zeros() == m).flat_map(|b| b[1..].to_vec()).collect();
                out.extend(transpose(&group, 15));
            }
        } else {
            out.extend(transpose(whole, bs));
        }
        out.extend_from_slice(tail);
        out
    }

    fn noise(n: usize, seed: u32) -> Vec<u8> {
        let mut x = seed | 1;
        (0..n).map(|_| { x ^= x << 13; x ^= x >> 17; x ^= x << 5; (x >> 11) as u8 }).collect()
    }

    #[test]
    fn filters_put_back() {
        // by hand: two blocks of eight, a header of two bytes, one byte left over
        assert_eq!(unfilter(&[9, 9, 1, 11, 2, 12, 3, 13, 4, 14, 5, 15, 6, 16, 7, 17, 8, 18, 77], "t8", 2).unwrap(), [9, 9, 1, 2, 3, 4, 5, 6, 7, 8, 11, 12, 13, 14, 15, 16, 17, 18, 77]);
        for (filter, header) in [("t16", 128), ("t16", 148), ("t8", 128), ("t8", 148), ("bc7m", 148)] {
            for n in [0, 5, 16, 160, 16 * 333 + 7] {
                let mut d = noise(header + n, 7 + n as u32);
                // (every mode of a block at least once, the one that is no mode, 0, too)
                d[header..].chunks_exact_mut(16).enumerate().for_each(|(i, b)| b[0] = if i % 9 == 8 { 0 } else { (b[0] | 1) << (i % 9) });
                let f = filtered(&d, filter, header);
                assert!(n < 160 || f != d);
                assert_eq!(unfilter(&f, filter, header).unwrap(), d, "{} {} {}", filter, header, n);
            }
        }
        assert!(unfilter(&[0; 200], "t4", 128).is_err() && unfilter(&[0; 100], "t16", 128).is_err());
        assert!(bc7m_inverse(&[1; 20], 2).is_err(), "a cut body");
    }

    #[test]
    fn only_unit_paths() {
        for good in ["units/UEL0201/export/moho64/UEL0201_lod0.scm", "units/a_1/b.DDS", "units/XSA0101/export/a b.txt"] {
            assert!(path_in(good).is_some(), "{}", good);
        }
        for bad in ["", "units", "units/", "units/UEL0201", "units/a.dds", "maps/UEL0201/a.dds", "/units/UEL0201/a.dds", "units/../a.dds", "units/UEL0201/../../a.dds", "units/UEL0201/..dds/a.dds", "units//a/b.dds", "units/UEL0201//a.dds",
                    "units/UEL0201/a.exe", "units/UEL0201/a.dll", "units/UEL0201/a", "units/UEL0201/a.dds/", "units/UEL0201/C:a.dds", "units/UEL0201\\..\\a.dds", "units/UEL0201/a.dds.", "units/UEL0201/x /a.dds", "units/UEL0201/nul.txt", "units/UEL0201/com1.dds",
                    "units/U-1/a.dds", "units/UEL0201/é.dds", "C:/units/UEL0201/a.dds", "Units/UEL0201/a.dds", "units/UEL0201/.dds"] {
            assert!(path_in(bad).is_none(), "{}", bad);
        }
    }

    #[test]
    fn room_is_counted_one_pack_after_the_other() {
        assert_eq!(room_for(&[]), SPARE);
        assert_eq!(room_for(&[(10, 30, 0)]), 40 + SPARE);
        // the first's 30 stay, its parts go before the second comes
        assert_eq!(room_for(&[(10, 30, 0), (10, 30, 0)]), 70 + SPARE);
        // parts that are here already need no room, and give theirs back
        assert_eq!(room_for(&[(0, 30, 10), (10, 30, 0)]), 60 + SPARE);
        let e = no_room(Path::new(r"C:\x"), 14_000_000_000, 10_500_000_000);
        assert_eq!((e["missing"].as_u64(), e["drive"].as_str()), (Some(3_500_000_000), Some("C:")));
    }

    // ---- a small pack and a server for it ----

    fn zip_of(files: &[(String, Vec<u8>)]) -> Vec<u8> {
        let (mut out, mut dir) = (Vec::new(), Vec::new());
        for (i, (name, data)) in files.iter().enumerate() {
            let (method, packed) = if i % 3 == 0 { (0u16, data.clone()) } else { (8, miniz_oxide::deflate::compress_to_vec(data, 6)) };
            let mut both = vec![20, 0, 0, 0];
            both.extend(method.to_le_bytes());
            both.extend([0; 4]);
            both.extend(crate::mapfix::crc32(data).to_le_bytes());
            both.extend((packed.len() as u32).to_le_bytes());
            both.extend((data.len() as u32).to_le_bytes());
            both.extend((name.len() as u16).to_le_bytes());
            both.extend([0, 0]);
            dir.extend(b"PK\x01\x02\x14\x00");
            dir.extend(&both);
            dir.extend([0; 10]);
            dir.extend((out.len() as u32).to_le_bytes());
            dir.extend(name.as_bytes());
            out.extend(b"PK\x03\x04");
            out.extend(&both);
            out.extend(name.as_bytes());
            out.extend(packed);
        }
        let at = out.len() as u32;
        out.extend(&dir);
        out.extend(b"PK\x05\x06\0\0\0\0");
        out.extend([(files.len() as u16).to_le_bytes(), (files.len() as u16).to_le_bytes()].concat());
        out.extend((dir.len() as u32).to_le_bytes());
        out.extend(at.to_le_bytes());
        out.extend([0, 0]);
        out
    }

    fn sha(d: &[u8]) -> String {
        hex(&Sha256::digest(d))
    }

    struct Made {
        parts: [Vec<u8>; 2],
        files: Vec<(String, Vec<u8>)>,
    }

    /// A pack of one unit: a filtered texture, a model, a text and a copy of the model; `bad`: a file's path, in place of the text's
    fn made(unit: &str, seed: u32, bad: Option<&str>) -> Made {
        let at = |n: &str| format!("units/{}/export/moho64/{}", unit, n);
        let (tex, scm, txt) = (noise(148 + 16 * 40_000 + 3, seed), noise(1_500_000, seed + 1), b"a note".to_vec());
        let note = bad.map_or_else(|| at("note.txt"), str::to_string);
        let list = json!({ "files": [
            { "path": at("a_albedo.dds"), "bytes": tex.len(), "sha256": sha(&tex), "filter": "bc7m", "filter_header": 148 },
            { "path": at("copy.scm"), "bytes": scm.len(), "sha256": sha(&scm), "copy_of": at("a_lod0.scm") },
            { "path": at("a_lod0.scm"), "bytes": scm.len(), "sha256": sha(&scm) },
            { "path": note, "bytes": txt.len(), "sha256": sha(&txt) }] });
        let zip = zip_of(&[("pack.json".into(), b"{}".to_vec()), (at("a_albedo.dds"), filtered(&tex, "bc7m", 148)), (at("a_lod0.scm"), scm.clone()),
                           (note.clone(), txt.clone()), ("pack-files.json".into(), list.to_string().into_bytes())]);
        let cut = zip.len() * 3 / 5;
        Made { parts: [zip[..cut].to_vec(), zip[cut..].to_vec()], files: vec![(at("a_albedo.dds"), tex), (at("a_lod0.scm"), scm.clone()), (at("copy.scm"), scm), (note, txt)] }
    }

    /// What the server does with a request for a file: [(its name, times, what)]
    #[derive(Clone, Copy, PartialEq, Debug)]
    enum Act {
        Cut(usize), // (this many bytes, then the line is closed)
        Wrong,      // (another file of the same size)
        Gone,       // (404)
        Slow,       // (a little at a time)
        Crawl,      // (hardly anything)
    }

    struct Site {
        port: u16,
        acts: Arc<Mutex<Vec<(String, usize, Act)>>>,
        asked: Arc<Mutex<Vec<String>>>, // ("name from")
    }

    fn site(files: Vec<(String, Vec<u8>)>, acts: &[(&str, usize, Act)]) -> Site {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let s = Site { port: l.local_addr().unwrap().port(), acts: Arc::new(Mutex::new(acts.iter().map(|a| (a.0.to_string(), a.1, a.2)).collect())), asked: Arc::default() };
        let (acts, asked, files) = (s.acts.clone(), s.asked.clone(), Arc::new(files));
        std::thread::spawn(move || {
            for c in l.incoming().flatten() {
                let (acts, asked, files) = (acts.clone(), asked.clone(), files.clone());
                std::thread::spawn(move || answer(c, &files, &acts, &asked));
            }
        });
        s
    }

    fn answer(mut c: TcpStream, files: &[(String, Vec<u8>)], acts: &Mutex<Vec<(String, usize, Act)>>, asked: &Mutex<Vec<String>>) {
        let (mut name, mut from) = (String::new(), 0usize);
        for line in BufReader::new(c.try_clone().unwrap()).lines().map_while(Result::ok).take_while(|l| !l.is_empty()) {
            if let Some(r) = line.strip_prefix("GET /") { name = r.split(' ').next().unwrap().to_string(); }
            if let Some(r) = line.to_ascii_lowercase().strip_prefix("range: bytes=") { from = r.trim_end_matches('-').parse().unwrap(); }
        }
        asked.lock().unwrap().push(format!("{} {}", name, from));
        let act = acts.lock().unwrap().iter_mut().find(|a| a.0 == name && a.1 > 0).map(|a| { a.1 -= 1; a.2 });
        let plain = name.rsplit('/').next().unwrap();
        let data = files.iter().find(|f| f.0 == plain).map(|f| f.1.clone()).filter(|_| act != Some(Act::Gone));
        let Some(data) = data else { let _ = c.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"); return };
        let data = if act == Some(Act::Wrong) { noise(data.len(), 99) } else { data };
        let body = &data[from.min(data.len())..];
        let head = if from > 0 { format!("206 Partial Content\r\nContent-Range: bytes {}-{}/{}", from, data.len() - 1, data.len()) } else { "200 OK".into() };
        let _ = c.write_all(format!("HTTP/1.1 {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", head, body.len()).as_bytes());
        match act {
            Some(Act::Cut(n)) => { let _ = c.write_all(&body[..n.min(body.len())]); }
            Some(Act::Crawl) => for b in body.chunks(2_000) { if c.write_all(b).is_err() { return } std::thread::sleep(Duration::from_millis(60)) },
            Some(Act::Slow) => for b in body.chunks(20_000) { if c.write_all(b).is_err() { return } std::thread::sleep(Duration::from_millis(25)) },
            _ => { let _ = c.write_all(body); }
        }
    }

    /// A scratch install whose list names these packs, each part at "/one/<part>" and "/two/<part>" of the server
    fn install(name: &str, packs: &[(&str, &Made)], port: u16) -> PathBuf {
        let root = std::env::temp_dir().join(format!("sc64-units-{}-{}", name, std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("launcher").join("content")).unwrap();
        let list: Vec<Value> = packs.iter().map(|(id, m)| json!({ "id": id, "name": id, "files": m.files.len(), "installed_bytes": m.files.iter().map(|f| f.1.len()).sum::<usize>(),
            "parts": m.parts.iter().enumerate().map(|(i, p)| { let n = format!("units-{}.fapack.00{}", id, i + 1);
                json!({ "name": n, "bytes": p.len(), "sha256": sha(p), "urls": [format!("http://127.0.0.1:{}/one/{}", port, n), format!("http://127.0.0.1:{}/two/{}", port, n), "https://example.com/not-taken"] }) }).collect::<Vec<_>>() })).collect();
        fs::write(root.join("launcher/content/unit-packs.json"), json!({ "version": "1.2", "from_build": 116, "packs": list }).to_string()).unwrap();
        root
    }

    fn served(packs: &[(&str, &Made)]) -> Vec<(String, Vec<u8>)> {
        packs.iter().flat_map(|(id, m)| m.parts.iter().enumerate().map(move |(i, p)| (format!("units-{}.fapack.00{}", id, i + 1), p.clone()))).collect()
    }

    fn no_game(_: &Path) -> bool {
        false
    }

    fn until(p: &Arc<Packs>, what: &str, f: impl Fn(&Value) -> bool) -> Value {
        for _ in 0..1500 {
            let s = p.status();
            if f(&s) {
                return s;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("never {}: {}", what, p.status());
    }

    fn state<'a>(s: &'a Value, id: &str) -> &'a str {
        s["packs"].as_array().unwrap().iter().find(|p| p["id"] == id).unwrap()["state"].as_str().unwrap()
    }

    fn same(root: &Path, id: &str, m: &Made) {
        for (path, data) in &m.files {
            assert!(fs::read(folder(root, id).join(&path[6..])).unwrap() == *data, "{}", path);
        }
        assert_eq!(measure(&folder(root, id)).unwrap().0, m.files.len() as u64);
        assert!(!home(root).join("parts").exists() && !home(root).join(format!("unpacking-{}", id)).exists(), "nothing left beside it");
    }

    // (TODO 389) Russia's copy: first for a player there, last for the others, and the address that worked stays first
    #[test]
    fn russia_has_its_own_copy() {
        let u: Vec<String> = ["https://github.com/a/p1", "https://github.com/b/p1", "https://ru.reforgedalliance.com/packs/units-1.2/p1"].map(String::from).to_vec();
        let n = |last, ru| in_order(&u, last, ru).iter().map(|x| u.iter().position(|y| y == *x).unwrap()).collect::<Vec<_>>();
        assert_eq!((n(None, false), n(None, true)), (vec![0, 1, 2], vec![2, 0, 1]));
        assert_eq!((n(Some("https://github.com/b/"), true), n(Some(source(&u[2])), false)), (vec![1, 2, 0], vec![2, 0, 1]));
        assert!(u.iter().all(|x| sc64_online::vault::allowed(x)) && !in_russia(&u[0]) && in_russia(&u[2]) && !in_russia("https://ru.reforgedalliance.com.example/packs/x"));

        let a = made("UAL0001", 3, None);
        let packs = [("aeon", &a)];
        for (lang, first) in [("ru", "ru/"), ("en", "one/")] {
            let s = site(served(&packs), &[]);
            let root = install(&format!("russia-{}", lang), &packs, s.port);
            let f = root.join("launcher/content/unit-packs.json");
            fs::write(&f, fs::read_to_string(&f).unwrap().replace("https://example.com/not-taken\"", "not-taken\"").replace("/two/", "/ru/")).unwrap();
            fs::write(root.join("launcher/settings.json"), json!({ "lang": lang }).to_string()).unwrap();
            let p = Packs::open(&root, no_game, Duration::from_millis(50));
            p.get(&["aeon".into()]).unwrap();
            until(&p, "ready", |s| state(s, "aeon") == "ready");
            assert!(s.asked.lock().unwrap().iter().all(|x| x.starts_with(first)), "{}: {:?}", lang, s.asked.lock().unwrap());
            same(&root, "aeon", &a);
            let _ = fs::remove_dir_all(&root);
        }
    }

    // (TODO 389) An address that only crawls is left for the next one, which goes on where it stood
    #[test]
    fn a_crawling_address_is_left() {
        let a = made("UAL0001", 3, None);
        let packs = [("aeon", &a)];
        let s = site(served(&packs), &[("one/units-aeon.fapack.001", 1, Act::Crawl), ("one/units-aeon.fapack.002", 1, Act::Crawl)]);
        let root = install("crawl", &packs, s.port);
        let p = Packs::open(&root, no_game, Duration::from_millis(300));
        p.get(&["aeon".into()]).unwrap();
        until(&p, "ready", |s| state(s, "aeon") == "ready");
        let asked = s.asked.lock().unwrap().clone();
        assert!(asked[0] == "one/units-aeon.fapack.001 0" && asked[1].starts_with("two/units-aeon.fapack.001 ") && !asked[1].ends_with(" 0"), "{:?}", asked);
        assert!(asked[2..].iter().all(|x| x.starts_with("two/")), "the one that worked stays first: {:?}", asked);
        same(&root, "aeon", &a);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn two_packs_over_a_bad_line() {
        let (a, b) = (made("UAL0001", 3, None), made("URL0001", 4, None));
        let packs = [("aeon", &a), ("cybran", &b)];
        // the first address breaks off twice after a megabyte or so, has another file, or none at all; the second one is right
        let s = site(served(&packs), &[("one/units-aeon.fapack.001", 1, Act::Cut(1_100_000)), ("one/units-aeon.fapack.002", 1, Act::Wrong), ("one/units-cybran.fapack.001", 9, Act::Gone)]);
        let root = install("bad-line", &packs, s.port);
        let p = Packs::open(&root, no_game, Duration::from_millis(50));
        assert_eq!(p.packs[0].parts[0].urls.len(), 2, "an address that isn't ours to take is left out");
        p.get(&["aeon".into(), "cybran".into()]).unwrap();
        let st = until(&p, "ready", |s| state(s, "aeon") == "ready" && state(s, "cybran") == "ready");
        assert!(st["now"].is_null() && st["error"].is_null() && st["done"] == st["total"] && st["total"].as_u64().unwrap() > 2_000_000, "{}", st);
        same(&root, "aeon", &a);
        same(&root, "cybran", &b);
        let asked = s.asked.lock().unwrap().clone();
        assert_eq!(asked, ["one/units-aeon.fapack.001 0", "one/units-aeon.fapack.001 1100000", "one/units-aeon.fapack.002 0", "two/units-aeon.fapack.002 0", "two/units-cybran.fapack.001 0", "two/units-cybran.fapack.002 0"]);
        // one taken away again; a file lost from the other is seen
        p.remove("aeon").unwrap();
        assert!(!folder(&root, "aeon").exists() && state(&p.status(), "aeon") == "none");
        fs::remove_file(folder(&root, "cybran").join("URL0001/export/moho64/note.txt")).unwrap();
        assert!(!whole(&folder(&root, "cybran")));
        let p = Packs::open(&root, no_game, Duration::from_millis(50));
        assert_eq!(state(&p.status(), "cybran"), "broken");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn paused_and_started_again() {
        let a = made("UAL0001", 5, None);
        let packs = [("aeon", &a)];
        let s = site(served(&packs), &[("one/units-aeon.fapack.001", 1, Act::Slow)]);
        let root = install("again", &packs, s.port);
        let p = Packs::open(&root, no_game, Duration::from_millis(50));
        p.get(&["aeon".into()]).unwrap();
        until(&p, "under way", |s| s["now"]["done"].as_u64().unwrap_or(0) > 200_000);
        p.pause(true).unwrap();
        for _ in 0..200 { if !p.inner.lock().unwrap().working { break } std::thread::sleep(Duration::from_millis(10)); }
        let st = p.status();
        assert!(st["paused"] == true && st["now"].is_null() && state(&st, "aeon") == "waiting", "{}", st);
        let kept = have(&root, &p.packs[0].parts[0]);
        assert!(kept > 200_000 && kept < a.parts[0].len() as u64, "{}", kept);
        // another start of the launcher: still paused; then it goes on from there
        drop(p);
        fs::create_dir_all(home(&root).join("unpacking-aeon").join("UAL0001")).unwrap();
        let p = Packs::open(&root, no_game, Duration::from_millis(50));
        p.tidy();
        p.start();
        assert!(!p.inner.lock().unwrap().working && !home(&root).join("unpacking-aeon").exists() && have(&root, &p.packs[0].parts[0]) == kept);
        p.pause(false).unwrap();
        until(&p, "ready", |s| state(s, "aeon") == "ready");
        same(&root, "aeon", &a);
        assert!(s.asked.lock().unwrap().contains(&format!("one/units-aeon.fapack.001 {}", kept)));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn given_up_while_it_comes() {
        let a = made("UAL0001", 6, None);
        let packs = [("aeon", &a)];
        let s = site(served(&packs), &[("one/units-aeon.fapack.001", 1, Act::Slow)]);
        let root = install("given-up", &packs, s.port);
        let p = Packs::open(&root, no_game, Duration::from_millis(50));
        p.get(&["aeon".into()]).unwrap();
        until(&p, "under way", |s| s["now"]["done"].as_u64().unwrap_or(0) > 100_000);
        p.remove("aeon").unwrap();
        for _ in 0..200 { if !p.inner.lock().unwrap().working { break } std::thread::sleep(Duration::from_millis(10)); }
        assert!(state(&p.status(), "aeon") == "none" && !home(&root).join("parts").exists());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn bad_packs_are_never_put_in_place() {
        // every address gives another file: said, nothing kept
        let a = made("UAL0001", 7, None);
        let s = site(served(&[("aeon", &a)]), &[("one/units-aeon.fapack.001", 9, Act::Wrong), ("two/units-aeon.fapack.001", 9, Act::Wrong)]);
        let root = install("wrong", &[("aeon", &a)], s.port);
        let p = Packs::open(&root, no_game, Duration::from_millis(50));
        p.get(&["aeon".into()]).unwrap();
        let st = until(&p, "refused", |s| !s["error"].is_null());
        assert!(st["error"]["code"] == "damaged" && !folder(&root, "aeon").exists() && have(&root, &p.packs[0].parts[0]) == 0, "{}", st);
        // (Try again)
        s.acts.lock().unwrap().clear();
        p.pause(false).unwrap();
        until(&p, "ready", |s| state(s, "aeon") == "ready");
        let _ = fs::remove_dir_all(&root);
        // a right part (its SHA-256 is the list's) whose own list names a path outside, a file twice, or other sizes
        for (i, bad) in ["units/UAL0001/../../../evil.txt", "units/UAL0001/export/moho64/run.exe", "units/UAL0001/export/moho64/A_LOD0.scm", "evil.txt"].into_iter().enumerate() {
            let b = made("UAL0001", 8, Some(bad));
            let s = site(served(&[("aeon", &b)]), &[]);
            let root = install(&format!("path{}", i), &[("aeon", &b)], s.port);
            let p = Packs::open(&root, no_game, Duration::from_millis(50));
            p.get(&["aeon".into()]).unwrap();
            let st = until(&p, "refused", |s| !s["error"].is_null());
            assert!(st["error"]["code"] == "damaged" && !folder(&root, "aeon").exists() && !home(&root).join("unpacking-aeon").exists() && !root.join("evil.txt").exists(), "{} {}", bad, st);
            let _ = fs::remove_dir_all(&root);
        }
    }

    #[test]
    fn a_broken_file_in_a_pack() {
        let a = made("UAL0001", 9, None);
        let root = install("broken", &[("aeon", &a)], 1);
        let p = Packs::open(&root, no_game, Duration::from_millis(50));
        let dir = home(&root).join("parts");
        fs::create_dir_all(&dir).unwrap();
        let parts = [dir.join("1"), dir.join("2")];
        let mut one = a.parts[0].clone();
        one[300_000] ^= 1;
        fs::write(&parts[0], &one).unwrap();
        fs::write(&parts[1], &a.parts[1]).unwrap();
        assert!(unpack(&parts, &p.packs[0], &dir.join("to"), &AtomicU64::new(0), &|| true).is_err());
        fs::write(&parts[0], &a.parts[0][..1000]).unwrap();
        assert!(unpack(&parts, &p.packs[0], &dir.join("to"), &AtomicU64::new(0), &|| true).is_err(), "a part too short");
        fs::write(&parts[0], &a.parts[0]).unwrap();
        assert_eq!(unpack(&parts, &p.packs[0], &dir.join("to"), &AtomicU64::new(0), &|| false), Ok(false));
        let done = AtomicU64::new(0);
        assert_eq!(unpack(&parts, &p.packs[0], &dir.join("to"), &done, &|| true), Ok(true));
        assert_eq!(done.into_inner(), p.packs[0].installed);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn too_little_room() {
        let a = made("UAL0001", 10, None);
        let root = install("room", &[("aeon", &a)], 1);
        let f = root.join("launcher/content/unit-packs.json");
        let mut v: Value = serde_json::from_slice(&fs::read(&f).unwrap()).unwrap();
        v["packs"][0]["installed_bytes"] = json!(1u64 << 55);
        fs::write(&f, v.to_string()).unwrap();
        let p = Packs::open(&root, no_game, Duration::from_millis(50));
        let r = p.get(&["aeon".into()]).unwrap();
        assert!(r["ok"] == false && r["room"]["need"].as_u64().unwrap() > 1 << 55 && r["room"]["missing"].as_u64() == Some(r["room"]["need"].as_u64().unwrap() - r["room"]["free"].as_u64().unwrap()), "{}", r);
        let st = p.status();
        assert!(state(&st, "aeon") == "none" && !p.inner.lock().unwrap().working && !home(&root).exists());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn the_games_start() {
        let a = made("UAL0001", 11, None);
        let root = install("start", &[("aeon", &a), ("uef", &a), ("cybran", &a)], 1);
        let put = |id: &str| for (path, d) in &a.files {
            let f = folder(&root, id).join(&path[6..]);
            fs::create_dir_all(f.parent().unwrap()).unwrap();
            fs::write(f, d).unwrap();
        };
        let ready = |id: &str| fs::write(folder(&root, id).join(READY), json!({ "version": "1.2", "files": 4, "bytes": a.files.iter().map(|f| f.1.len()).sum::<usize>() }).to_string()).unwrap();
        ["aeon", "uef", "cybran"].iter().for_each(|i| put(i));
        ready("aeon");
        ready("uef"); // (cybran: no ready.json: not whole)
        let play = root.join("releases").join("play");
        fs::create_dir_all(play.join("build-ui")).unwrap();
        let build = |b: &str| fs::write(play.join("VERSION.json"), json!({ "build": b }).to_string()).unwrap();
        let exe = play.join("build-ui").join("moho64ui.exe").display().to_string();
        let ours = json!({ "needs": { "content": ["fa-game-data"] } });
        let start = |m: &Value, kind: &str, config: Value| {
            let mut args: Vec<String> = ["--init", "x", "--", "/campaign", "new"].map(str::to_string).to_vec();
            add_args(&root, m, kind, &config, &exe, &mut args);
            args
        };
        let (none, d) = (vec!["--init", "x", "--", "/campaign", "new"], |id: &str| folder(&root, id).display().to_string());
        let (da, du) = (d("aeon"), d("uef"));
        let both = vec!["--init", "x", "--remasters", &da, "--remasters", &du, "--", "/campaign", "new"];
        build("ui-116");
        for (kind, config) in [("skirmish", json!({ "options": { "ReforgedMode": "reforged" } })), ("online", json!({ "lobby_mode": "reforged" })), ("campaign", json!({})), ("replay", json!({ "replay": "gone" })), ("continue", json!({}))] {
            assert_eq!(start(&ours, kind, config), both, "{}", kind);
        }
        for (kind, config) in [("skirmish", json!({ "options": { "ReforgedMode": "vanilla" } })), ("online", json!({ "lobby_mode": "vanilla" })), ("menu", json!({})), ("lan", json!({})), ("briefing", json!({}))] {
            assert_eq!(start(&ours, kind, config), none, "{}", kind);
        }
        assert_eq!(start(&json!({ "needs": { "content": ["fa-game-data", "loud"] } }), "skirmish", json!({})), none, "LOUD mode");
        for (b, want) in [("ui-115", &none), ("ui-99", &none), ("", &none), ("ui-116 look test", &both), ("ui-120", &both)] {
            build(b);
            assert_eq!(&start(&ours, "campaign", json!({})), want, "{}", b);
        }
        let p = Packs::open(&root, no_game, Duration::from_millis(50));
        p.switch("aeon", false).unwrap();
        assert_eq!(start(&ours, "campaign", json!({})), ["--init", "x", "--remasters", &du, "--", "/campaign", "new"]);
        // a file short: that faction is left out, the start goes on
        fs::write(folder(&root, "uef").join("UAL0001/export/moho64/a_lod0.scm"), "cut").unwrap();
        assert_eq!(start(&ours, "campaign", json!({})), none);
        fs::write(root.join("launcher/content/unit-packs.json"), "{").unwrap();
        assert_eq!(start(&ours, "campaign", json!({})), none);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn waits_for_a_game() {
        static PLAYING: AtomicBool = AtomicBool::new(true);
        let a = made("UAL0001", 12, None);
        let s = site(served(&[("aeon", &a)]), &[]);
        let root = install("game", &[("aeon", &a)], s.port);
        let p = Packs::open(&root, |_| PLAYING.load(Ordering::Relaxed), Duration::from_millis(50));
        p.get(&["aeon".into()]).unwrap();
        until(&p, "waiting for the game", |s| s["now"]["note"] == "game");
        assert!(s.asked.lock().unwrap().is_empty());
        PLAYING.store(false, Ordering::Relaxed);
        until(&p, "ready", |s| state(s, "aeon") == "ready");
        PLAYING.store(true, Ordering::Relaxed);
        assert!(p.remove("aeon").unwrap_err().starts_with("game|") && whole(&folder(&root, "aeon")));
        let _ = fs::remove_dir_all(&root);
    }

    // The list that goes out with the launcher is one it takes: four factions, both addresses of every part
    #[test]
    fn the_list_is_right() {
        let (packs, from) = listed(&Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join(".."));
        assert_eq!(packs.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(), ["aeon", "cybran", "seraphim", "uef"]);
        assert!(from == 116 && packs.iter().all(|p| p.parts.len() == 2 && p.parts.iter().all(|x| x.urls.len() == 3 && x.urls[0].contains("drexilareforged-maker") && in_russia(&x.urls[2]) && x.urls.iter().all(|u| u.ends_with(&x.name)))));
        assert_eq!(packs.iter().map(Pack::bytes).sum::<u64>(), 6_060_918_242);
    }
}
