// [fix-install] A new game build put in the place of releases/play. (A player's report: RF-403 "access denied (os error 5)"
// at the first install, three times in ten minutes, with a virus scanner on. Windows renames no folder while any program has
// a file in it open, and a scanner opens the files just unpacked.)
//   - what is held is waited for with a growing pause (place::LONG, about 45 s), and the page says so;
//   - held for longer (or a rename that is never allowed): copied file by file into releases/play, every file compared with
//     its original, the program and then VERSION.json last. A build without VERSION.json is no installed game, so a copy cut
//     short never looks like one;
//   - the game in use is moved aside only when the new build is free to go in (or must be copied), and comes back on any failure;
//   - (0.23.10, TODO 99) the folder of the game in use can't be moved for the whole wait although the game is closed (a program
//     started from it has it as its working folder, or a scanner sits in it): the new build goes in file by file, the folder
//     staying where it is (`in_place`). Never while the game's own program is in use; then the message names who holds it;
//   - releases/play.swap says what is under way. It is held open meanwhile, so a second launcher window leaves the folders
//     alone, and one left behind (the launcher ended or the PC went off in between) is put right at the next start: `recover`.
use sc64_online::api::write_code;
use sc64_online::place::{self, files_below, patient, remove_dir, SHORT};
use serde_json::{json, Value};
use std::fs;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

/// What the page says meanwhile (app.js UPDATE_PHASE)
pub const UNPACKING: &str = "unpack";
pub const SCANNER: &str = "scanner";
pub const OLD_HELD: &str = "held";
pub const COPYING: &str = "copy";

const NOTE: &str = "play.swap";
const VERSION: &str = "VERSION.json";
const OLD: &str = "play.old";
const ENDS: [&str; 4] = ["", "-2", "-3", "-4"];

/// releases/play.swap, held open while a build is put in place
pub struct Note {
    file: fs::File,
    path: PathBuf,
}

impl Note {
    /// Err: another launcher window has it (or the folder can't be written)
    pub fn open(releases: &Path) -> io::Result<Note> {
        let path = releases.join(NOTE);
        let mut o = fs::OpenOptions::new();
        o.read(true).write(true).create(true).truncate(false);
        #[cfg(windows)]
        std::os::windows::fs::OpenOptionsExt::share_mode(&mut o, 1); // (others may read it, not write or delete it)
        Ok(Note { file: o.open(&path)?, path })
    }

    fn read(&mut self) -> Value {
        let mut t = String::new();
        let _ = self.file.seek(SeekFrom::Start(0)).and_then(|_| self.file.read_to_string(&mut t));
        serde_json::from_str(&t).unwrap_or(Value::Null)
    }

    fn write(&mut self, build: &str, previous: Option<&Path>, from: &Path) -> io::Result<()> {
        let name = |p: &Path| p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let v = json!({ "build": build, "previous": previous.map(name).unwrap_or_default(), "from": name(from) });
        self.file.set_len(0)?;
        self.file.seek(SeekFrom::Start(0))?;
        self.file.write_all(v.to_string().as_bytes())?;
        self.file.sync_all()
    }

    /// The game from before is still aside from an install that was cut short, and could not be put back yet
    pub fn old_game_aside(&mut self, releases: &Path) -> bool {
        let v = self.read();
        let build = v["build"].as_str().unwrap_or("");
        !build.is_empty() && build_of(&releases.join("play")) != build && named(releases, &v, "previous").map_or(false, |p| p.is_dir())
    }

    /// Nothing is under way any more
    pub fn done(self) {
        let Note { file, path } = self;
        let _ = file.set_len(0);
        drop(file);
        let _ = patient(SHORT, &mut || {}, || fs::remove_file(&path));
    }
}

// A folder the note names (only the names this file gives)
fn named(releases: &Path, v: &Value, k: &str) -> Option<PathBuf> {
    let n = v[k].as_str()?;
    let ok = ["play.new", "play.ready", "play-previous"].iter().any(|b| ENDS.iter().any(|e| n == format!("{}{}", b, e)));
    ok.then(|| releases.join(n))
}

fn build_of(dir: &Path) -> String {
    let v: Value = fs::read_to_string(dir.join(VERSION)).ok().and_then(|t| serde_json::from_str(t.trim_start_matches('\u{feff}')).ok()).unwrap_or(Value::Null);
    v["build"].as_str().unwrap_or("").to_string()
}

/// The folder `base` of releases, free: what an earlier try left there is deleted; when that is still held, `base`-2 and so on
pub fn free_name(releases: &Path, base: &str, say: &mut dyn FnMut(&str)) -> Result<PathBuf, String> {
    let mut why = String::new();
    for end in ENDS {
        let p = releases.join(format!("{}{}", base, end));
        if p.exists() {
            if let Err(e) = patient(if end.is_empty() { SHORT } else { &[] }, &mut || say(SCANNER), || remove_dir(&p, &[])) {
                why = format!("{}: {}", p.display(), e);
            }
        }
        if !p.exists() {
            return Ok(p);
        }
    }
    Err(format!("RF-403|What an earlier install left behind could not be deleted: {}", why))
}

// What earlier installs left (a folder that was held then): no waiting, what is still held goes another time. The build
// before this one stays: `previous`, or after a first install whatever play-previous there is.
fn sweep(releases: &Path, previous: Option<&Path>) {
    for base in ["play.new", "play.ready", "play-previous", OLD] {
        for end in ENDS {
            let p = releases.join(format!("{}{}", base, end));
            let keep = base == "play-previous" && previous.map_or(true, |k| k == p);
            if !keep && p.exists() {
                let _ = remove_dir(&p, &[]);
            }
        }
    }
}

/// A build's folder copied: every file compared with its original afterwards, the program after the others and VERSION.json
/// last of all
fn copy_checked(from: &Path, to: &Path, waits: &[u64], say: &mut dyn FnMut(&str)) -> io::Result<()> {
    let at = |p: &Path, e: io::Error| match e.raw_os_error() {
        Some(112) | Some(39) => e, // (its number kept: a full disk is said as one)
        _ => io::Error::new(e.kind(), format!("{}: {}", p.display(), e)),
    };
    let differs = |p: &Path| io::Error::new(io::ErrorKind::InvalidData, format!("{}: the copy differs from the original", p.display()));
    let mut dirs = Vec::new();
    let files = files_below(from, &mut dirs)?;
    let (version, exe) = (Path::new(VERSION), Path::new("build-ui").join("moho64ui.exe"));
    for p in [version, exe.as_path()] {
        if !files.iter().any(|f| f == p) {
            return Err(io::Error::new(io::ErrorKind::NotFound, format!("{} is gone from the unpacked build (an antivirus may have taken it)", p.display())));
        }
    }
    patient(waits, &mut || say(SCANNER), || fs::create_dir_all(to))?;
    for d in &dirs {
        fs::create_dir_all(to.join(d)).map_err(|e| at(d, e))?;
    }
    let mut rest: Vec<&Path> = files.iter().map(|p| p.as_path()).filter(|p| *p != version && *p != exe).collect();
    rest.push(&exe);
    let mut copy = |p: &Path| -> io::Result<()> {
        patient(waits, &mut || say(SCANNER), || fs::copy(from.join(p), to.join(p))).map_err(|e| at(p, e))?;
        say(COPYING);
        Ok(())
    };
    for p in &rest {
        copy(p)?;
    }
    for p in &rest {
        if !patient(waits, &mut || {}, || same(&from.join(p), &to.join(p))).map_err(|e| at(p, e))? {
            return Err(differs(p));
        }
    }
    copy(version)?;
    if !patient(waits, &mut || {}, || same(&from.join(version), &to.join(version))).map_err(|e| at(version, e))? {
        return Err(differs(version));
    }
    Ok(())
}

fn same(a: &Path, b: &Path) -> io::Result<bool> {
    let (mut a, mut b) = (fs::File::open(a)?, fs::File::open(b)?);
    let mut left = a.metadata()?.len();
    if left != b.metadata()?.len() {
        return Ok(false);
    }
    let (mut x, mut y) = (vec![0u8; 1 << 18], vec![0u8; 1 << 18]);
    while left > 0 {
        let n = left.min(1 << 18) as usize;
        a.read_exact(&mut x[..n])?;
        b.read_exact(&mut y[..n])?;
        if x[..n] != y[..n] {
            return Ok(false);
        }
        left -= n as u64;
    }
    Ok(true)
}

/// The whole, checked build in `new` put in the place of releases/play, the build in use kept as releases/play-previous.
/// Ok: what happened when it wasn't plain, for the log. Err: the build in use is back where it was.
pub fn put(releases: &Path, new: &Path, build: &str, mut note: Note, waits: &[u64], say: &mut dyn FnMut(&str)) -> Result<String, String> {
    let play = releases.join("play");
    let mut from = new.to_path_buf();
    let mut stuck: Option<io::Error> = None;
    let mut previous = None;
    if play.exists() {
        // (is the new build free to be renamed? found out on itself, while the game in use is still in its place)
        let ready = free_name(releases, "play.ready", say)?;
        match patient(waits, &mut || say(SCANNER), || fs::rename(new, &ready)) {
            Ok(()) => from = ready,
            Err(e) => stuck = Some(e),
        }
        previous = Some(free_name(releases, "play-previous", say)?);
    }
    if let Err(e) = note.write(build, previous.as_deref(), &from) {
        note.done();
        let _ = remove_dir(&from, &[]);
        return Err(format!("{}|{}: {}", write_code(&e), releases.join(NOTE).display(), e));
    }
    if let Some(p) = &previous {
        // (0.23.10: waited for as long as for a first install; until 0.23.9 about 6 s)
        if let Err(e) = patient(waits, &mut || say(OLD_HELD), || fs::rename(&play, p)) {
            let who = holders(&play);
            return match in_place(releases, &play, p, &from, build, &mut note, say) {
                Ok(()) => {
                    let gone = remove_dir(&from, &[]).is_ok();
                    sweep(releases, Some(p));
                    if gone {
                        note.done();
                    }
                    Ok(format!("the folder of the game in use could not be moved ({}; held by: {}): the new build was put in file by file", e, said_holders(&who)))
                }
                Err((why, clean)) => {
                    if clean {
                        note.done();
                        let _ = remove_dir(&from, &[]);
                    }
                    let left = if clean { "" } else { " What was there before is put back when the launcher starts again." };
                    let by = if who.is_empty() { String::new() } else { format!(" It is held by: {}.", said_holders(&who)) };
                    Err(format!("RF-403|The game build in use could not be moved aside: {}.{} {}.{}", e, by, why, left))
                }
            };
        }
    }
    let renamed = match stuck {
        Some(e) => Err(e),
        None => patient(if previous.is_some() { SHORT } else { waits }, &mut || say(SCANNER), || fs::rename(&from, &play)),
    };
    let mut said = String::new();
    if let Err(e) = renamed {
        say(COPYING);
        if let Err(c) = copy_checked(&from, &play, waits, say) {
            // (back as it was; what can't be put back now is put back at the next start, by the note)
            let back = remove_dir(&play, SHORT).and_then(|_| previous.as_ref().map_or(Ok(()), |p| place::rename(p, &play)));
            let left = match &back {
                Ok(()) => {
                    note.done();
                    let _ = remove_dir(&from, &[]);
                    String::new()
                }
                Err(b) => format!(" What was there before is put back when the launcher starts again ({}).", b),
            };
            let code = if write_code(&c) == "RF-303" { "RF-303" } else { "RF-403" };
            return Err(format!("{}|The new game build could not be put in place: {}. Copying it failed too: {}.{}", code, e, c, left));
        }
        said = format!("its folder could not be renamed ({}): copied and compared instead", e);
    }
    let gone = remove_dir(&from, &[]).is_ok();
    sweep(releases, previous.as_deref());
    if gone {
        note.done();
    } // (else the note stays: the next start deletes the folder that is still held)
    Ok(said)
}

/// The new build put into releases/play without moving that folder: what is in use is copied to `previous` first (whole and
/// compared), its files are moved out of the folder one by one, and the new ones copied in. Err: why, and whether the game in
/// use is back whole (else the note stays, and `recover` puts it back at the next start).
fn in_place(releases: &Path, play: &Path, previous: &Path, from: &Path, build: &str, note: &mut Note, say: &mut dyn FnMut(&str)) -> Result<(), (String, bool)> {
    // (the running game's program can't be opened for writing. Its files must never be changed under it: it reads them as it goes)
    let exe = play.join("build-ui").join("moho64ui.exe");
    if exe.is_file() {
        if let Err(e) = fs::OpenOptions::new().write(true).open(&exe) {
            return Err((format!("The game's program is still in use ({})", e), true));
        }
    }
    say(COPYING);
    let clean = |e: String| (e, true);
    // (nothing to put back while the copy is made: a note naming half a copy as the game from before would lose the whole one)
    note.write(build, None, from).map_err(|e| clean(format!("{}: {}", releases.join(NOTE).display(), e)))?;
    if let Err(e) = copy_checked(play, previous, SHORT, say) {
        let _ = remove_dir(previous, &[]);
        return Err(clean(format!("Keeping a copy of it failed too: {}", e)));
    }
    let old = free_name(releases, OLD, say).map_err(|e| clean(e.trim_start_matches("RF-403|").to_string()))?;
    note.write(build, Some(previous), from).map_err(|e| clean(format!("{}: {}", releases.join(NOTE).display(), e)))?;
    let r = move_files(play, &old, say).and_then(|_| copy_checked(from, play, SHORT, say));
    let Err(e) = r else {
        let _ = remove_dir(&old, &[]);
        return Ok(());
    };
    // (back as it was: the new files out, the old ones in again, VERSION.json last)
    let back = back_in(play, &old, previous, say);
    if back.is_ok() {
        let _ = remove_dir(&old, &[]);
        let _ = remove_dir(previous, &[]);
    }
    Err((format!("Putting the new files in one by one failed too: {}", e), back.is_ok()))
}

// Every file of `from` moved to the same place below `to`, VERSION.json first: from then on `from` is no installed game
fn move_files(from: &Path, to: &Path, say: &mut dyn FnMut(&str)) -> io::Result<()> {
    let mut dirs = Vec::new();
    let mut files = files_below(from, &mut dirs)?;
    files.sort_by_key(|f| f != Path::new(VERSION));
    fs::create_dir_all(to)?;
    for d in &dirs {
        fs::create_dir_all(to.join(d))?;
    }
    for f in &files {
        patient(SHORT, &mut || say(OLD_HELD), || fs::rename(from.join(f), to.join(f))).map_err(|e| io::Error::new(e.kind(), format!("{}: {}", f.display(), e)))?;
    }
    // (folders the new build doesn't have; one that is some program's working folder stays, empty)
    dirs.sort_by_key(|d| std::cmp::Reverse(d.components().count()));
    for d in &dirs {
        let _ = fs::remove_dir(from.join(d));
    }
    Ok(())
}

// After a swap file by file that failed: the files moved out go back, over whatever is there of the new build. A file that
// can't be moved back is copied from `previous`, which is whole.
fn back_in(play: &Path, old: &Path, previous: &Path, say: &mut dyn FnMut(&str)) -> io::Result<()> {
    let _ = fs::remove_file(play.join(VERSION));
    let was = files_below(previous, &mut Vec::new())?;
    for f in files_below(play, &mut Vec::new())? {
        if !was.contains(&f) || old.join(&f).is_file() {
            patient(SHORT, &mut || {}, || fs::remove_file(play.join(&f)))?;
        }
    }
    for f in files_below(old, &mut Vec::new())? {
        if f != Path::new(VERSION) {
            if let Some(d) = play.join(&f).parent() {
                fs::create_dir_all(d)?;
            }
            let _ = place::rename(&old.join(&f), &play.join(&f));
        }
    }
    // (whatever is still missing or different, VERSION.json last)
    let mut was = was;
    was.sort_by_key(|f| f == Path::new(VERSION));
    for f in &was {
        let (a, b) = (previous.join(f), play.join(f));
        if !b.is_file() || !same(&a, &b)? {
            patient(SHORT, &mut || say(OLD_HELD), || fs::copy(&a, &b))?;
            if !same(&a, &b)? {
                return Err(io::Error::new(io::ErrorKind::InvalidData, format!("{}: the copy differs from the original", f.display())));
            }
        }
    }
    let mut dirs = Vec::new();
    files_below(previous, &mut dirs)?;
    for d in dirs {
        fs::create_dir_all(play.join(d))?;
    }
    Ok(())
}

/// The programs that have `dir`, a folder or a file in it open, as their file names (a working folder counts: Windows keeps
/// it open). Only what this user may ask; the launcher itself left out.
#[cfg(windows)]
pub fn holders(dir: &Path) -> Vec<String> {
    use std::os::windows::fs::OpenOptionsExt;
    use std::os::windows::io::AsRawHandle;
    #[link(name = "ntdll")]
    extern "system" {
        fn NtQueryInformationFile(file: *mut std::ffi::c_void, io: *mut [usize; 2], out: *mut std::ffi::c_void, len: u32, class: i32) -> i32;
    }
    let mut dirs = Vec::new();
    let files = files_below(dir, &mut dirs).unwrap_or_default();
    let mut pids = std::collections::BTreeSet::new();
    // (Windows takes about 9 ms for each: the folder itself and the program's first, where a holder almost always is, then
    // the rest until 3 s are over)
    let mut all: Vec<PathBuf> = std::iter::once(PathBuf::new()).chain(dirs).chain(files).collect();
    let near = |p: &PathBuf| p.as_os_str().is_empty() || p.starts_with("build-ui");
    all.sort_by_key(|p| !near(p));
    let t0 = std::time::Instant::now();
    for p in all {
        if !near(&p) && (!pids.is_empty() || t0.elapsed().as_secs() >= 3) {
            break;
        }
        // (FILE_READ_ATTRIBUTES, everything shared, folders too: opened whoever holds it)
        let Ok(h) = fs::OpenOptions::new().access_mode(0x80).share_mode(7).custom_flags(0x0200_0000).open(dir.join(p)) else { continue };
        let mut out = [0usize; 129]; // FILE_PROCESS_IDS_USING_FILE_INFORMATION: the count (32 bits, then a gap), the ids
        let mut io = [0usize; 2];
        let st = unsafe { NtQueryInformationFile(h.as_raw_handle() as *mut _, &mut io, out.as_mut_ptr() as *mut _, std::mem::size_of_val(&out) as u32, 47) };
        if st >= 0 {
            let n = (out[0] as u32 as usize).min(out.len() - 1);
            pids.extend(out[1..=n].iter().map(|p| *p as u32).filter(|p| *p > 4 && *p != std::process::id()));
        }
    }
    let mut names: Vec<String> = pids.into_iter().map(|p| match crate::process_path(p) {
        Some(f) => f.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
        None => format!("a program of Windows or an antivirus (process {})", p),
    }).filter(|n| !n.is_empty()).collect();
    names.sort();
    names.dedup();
    names
}

#[cfg(not(windows))]
pub fn holders(_dir: &Path) -> Vec<String> {
    Vec::new()
}

fn said_holders(who: &[String]) -> String {
    if who.is_empty() { "a program that could not be found".into() } else { who.join(", ") }
}

/// At the start and before an update check: a swap that was cut short is finished or undone. What was done, for the log.
pub fn recover(root: &Path) -> Option<String> {
    let releases = root.join("releases");
    if !releases.join(NOTE).is_file() {
        return None;
    }
    let mut note = Note::open(&releases).ok()?; // (held: an install is under way, here or in another window)
    let v = note.read();
    let play = releases.join("play");
    let build = v["build"].as_str().unwrap_or("");
    let mut said = None;
    if !build.is_empty() && build_of(&play) != build {
        if let Some(p) = named(&releases, &v, "previous").filter(|p| p.is_dir()) {
            // (the game from before was moved aside, and the new one isn't whole in its place)
            // (0.23.10: a folder that can't be moved or deleted, only emptied, gets the game from before copied into it)
            let back = remove_dir(&play, SHORT).and_then(|_| place::rename(&p, &play)).or_else(|e| {
                // (never under a running game: its program can't be deleted then, and that is tried first)
                let exe = Path::new("build-ui").join("moho64ui.exe");
                let mut files = files_below(&play, &mut Vec::new())?;
                files.sort_by_key(|f| *f != exe);
                for f in files {
                    if fs::remove_file(play.join(f)).is_err() {
                        return Err(e);
                    }
                }
                copy_checked(&p, &play, SHORT, &mut |_| {}).map(|_| drop(remove_dir(&p, &[])))
            });
            if let Err(e) = back {
                return Some(format!("an install of {} was cut short, and the game from before could not be put back yet: {}", build, e));
            }
            said = Some(format!("an install of {} was cut short: the game from before is back in place", build));
        } else if play.exists() && build_of(&play).is_empty() {
            if let Err(e) = remove_dir(&play, SHORT) {
                return Some(format!("a first install of {} was cut short, and its part could not be deleted yet: {}", build, e));
            }
            said = Some(format!("a first install of {} was cut short: its part was deleted", build));
        }
    }
    if let Some(f) = named(&releases, &v, "from").filter(|f| f.exists()) {
        if remove_dir(&f, &[]).is_err() {
            return said; // (still held: next time)
        }
    }
    note.done();
    for end in ENDS {
        let _ = remove_dir(&releases.join(format!("{}{}", OLD, end)), &[]); // (files an install moved out one by one)
    }
    said
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use crate::online::install_game;
    use sc64_online::update::Entry;
    use std::os::windows::fs::OpenOptionsExt;
    use std::process::Command;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    const QUICK: &[u64] = &[50, 100, 150, 200];

    fn root_for(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("sc64-place-{}-{}", name, std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(d.join("launcher")).unwrap();
        d
    }

    // A small build zipped as the releases are (a zip of ".", so its names begin "./")
    fn package(root: &Path, build: &str) -> (PathBuf, Entry) {
        let stage = root.join(format!("stage-{}", build));
        fs::create_dir_all(stage.join("build-ui")).unwrap();
        fs::create_dir_all(stage.join("data").join("empty")).unwrap();
        fs::write(stage.join("build-ui").join("moho64ui.exe"), format!("program {}", build).repeat(5000)).unwrap();
        fs::write(stage.join("data").join("a.lua"), format!("-- {}", build)).unwrap();
        fs::write(stage.join("init_play.lua"), "x").unwrap();
        fs::write(stage.join(VERSION), json!({ "build": build }).to_string()).unwrap();
        let zip = root.join(format!("{}.zip", build));
        let o = Command::new(crate::diag::tar_exe()).arg("-a").arg("-c").arg("-f").arg(&zip).arg("-C").arg(&stage).arg(".").output().unwrap();
        assert!(o.status.success());
        (zip, entry(build))
    }

    fn entry(build: &str) -> Entry {
        Entry { kind: "game".into(), version: build.into(), file: String::new(), sha256: String::new(), bytes: 0, sig: String::new(), notes: String::new() }
    }

    fn hold(p: &Path, share: u32) -> fs::File {
        fs::OpenOptions::new().read(true).share_mode(share).open(p).unwrap()
    }

    // A scanner: opens `file` (a path below releases, tried in each of `dirs`) as soon as it is there, keeps it for `ms`
    fn scanner(releases: &Path, dirs: &'static [&'static str], file: &'static str, share: u32, ms: u64) -> (Arc<AtomicBool>, std::thread::JoinHandle<bool>) {
        let (releases, stop) = (releases.to_path_buf(), Arc::new(AtomicBool::new(false)));
        let s = stop.clone();
        let t = std::thread::spawn(move || loop {
            for d in dirs {
                if let Ok(h) = fs::OpenOptions::new().read(true).share_mode(share).open(releases.join(d).join(file)) {
                    let t0 = Instant::now();
                    while t0.elapsed() < Duration::from_millis(ms) && !s.load(Ordering::Relaxed) {
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    drop(h);
                    return true;
                }
            }
            if s.load(Ordering::Relaxed) {
                return false;
            }
            std::thread::yield_now();
        });
        (stop, t)
    }

    // An install with `held` (a path in the unpacked build, how it is shared) opened by another program between the unpacking and
    // the swap, for `ms` or until the file handed back is dropped
    fn go(root: &Path, zip: &Path, e: &Entry, waits: &[u64], held: (&str, u32), ms: Option<u64>, said: &mut Vec<String>) -> (Result<String, String>, Option<fs::File>) {
        let rel = root.join("releases");
        fs::create_dir_all(&rel).unwrap();
        let note = Note::open(&rel).unwrap();
        let new = free_name(&rel, "play.new", &mut |_| {}).unwrap();
        fs::create_dir_all(&new).unwrap();
        crate::diag::untar(zip, &new).unwrap();
        let mut h = Some(hold(&new.join(held.0), held.1));
        if let Some(ms) = ms {
            let h = h.take();
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(ms));
                drop(h);
            });
        }
        (put(&rel, &new, &e.version, note, waits, &mut |p| said.push(p.to_string())), h)
    }

    fn build_in(root: &Path) -> String {
        let play = root.join("releases").join("play");
        if play.join("build-ui").join("moho64ui.exe").is_file() { build_of(&play) } else { String::new() }
    }

    fn whole(root: &Path, build: &str) {
        let play = root.join("releases").join("play");
        assert_eq!(build_in(root), build);
        assert_eq!(fs::read_to_string(play.join("build-ui").join("moho64ui.exe")).unwrap(), format!("program {}", build).repeat(5000));
        assert_eq!(fs::read_to_string(play.join("data").join("a.lua")).unwrap(), format!("-- {}", build));
        assert!(play.join("data").join("empty").is_dir());
    }

    fn leftovers(root: &Path) -> Vec<String> {
        let mut v: Vec<String> = fs::read_dir(root.join("releases")).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        v.sort();
        v
    }

    // The report: a first install while a scanner has a file of the new build open. Let go in time: waited for, renamed.
    #[test]
    fn first_install_waits_for_a_scanner() {
        let root = root_for("wait");
        let (zip, e) = package(&root, "ui-1");
        let mut said = Vec::new();
        assert_eq!(go(&root, &zip, &e, &[50, 100, 200, 400, 800], ("build-ui/moho64ui.exe", 7), Some(400), &mut said).0, Ok(String::new()));
        whole(&root, "ui-1");
        assert_eq!(leftovers(&root), ["play"]);
        // (the same build again, through the whole of install_game)
        install_game(&root, &zip, &e, QUICK, &mut |_| {}).unwrap();
        whole(&root, "ui-1");
        assert!(said.contains(&SCANNER.to_string()) && !said.contains(&COPYING.to_string()), "{:?}", said);
        let _ = fs::remove_dir_all(&root);
    }

    // Held for longer than the launcher waits: copied; the folder still held goes at the next start
    #[test]
    fn first_install_and_update_copy_when_the_rename_never_works() {
        let root = root_for("copy");
        let (zip, e) = package(&root, "ui-1");
        let mut said = Vec::new();
        let (r, h) = go(&root, &zip, &e, QUICK, ("build-ui/moho64ui.exe", 1), None, &mut said);
        assert!(r.unwrap().contains("copied and compared instead"));
        whole(&root, "ui-1");
        assert!(said.contains(&COPYING.to_string()));
        assert_eq!(leftovers(&root), ["play", "play.new", "play.swap"], "the held folder, and the note that names it");
        assert_eq!(recover(&root), None, "still held: nothing to say, the game stays");
        whole(&root, "ui-1");
        // an update while the leftover is held still: another name is used
        let (zip2, e2) = package(&root, "ui-2");
        install_game(&root, &zip2, &e2, QUICK, &mut |_| {}).unwrap();
        whole(&root, "ui-2");
        assert_eq!(build_of(&root.join("releases").join("play-previous")), "ui-1");
        drop(h);
        // and one more, its files held for good: the old game aside, the new one copied, the leftovers gone
        let (zip3, e3) = package(&root, "ui-3");
        let (r, h) = go(&root, &zip3, &e3, QUICK, ("data/a.lua", 7), None, &mut said);
        r.unwrap();
        whole(&root, "ui-3");
        assert_eq!(build_of(&root.join("releases").join("play-previous")), "ui-2");
        drop(h);
        assert_eq!(recover(&root), None);
        assert_eq!(leftovers(&root), ["play", "play-previous"]);
        whole(&root, "ui-3");
        let _ = fs::remove_dir_all(&root);
    }

    // Held so that it can be neither renamed nor read: the install fails, and what was there before is there after
    #[test]
    fn a_failed_install_leaves_the_old_game_or_none() {
        let root = root_for("fail");
        let (zip, e) = package(&root, "ui-1");
        let mut said = Vec::new();
        let (r, h) = go(&root, &zip, &e, QUICK, ("data/a.lua", 0), None, &mut said);
        let err = r.unwrap_err();
        assert!(err.starts_with("RF-403|The new game build could not be put in place: ") && err.contains("Copying it failed too: "), "{}", err);
        assert!(!root.join("releases").join("play").exists(), "no half-placed game");
        drop(h);
        install_game(&root, &zip, &e, QUICK, &mut |_| {}).unwrap();
        whole(&root, "ui-1");
        // the same over a game
        let (zip2, e2) = package(&root, "ui-2");
        let (r, h) = go(&root, &zip2, &e2, QUICK, ("data/a.lua", 0), None, &mut said);
        let err = r.unwrap_err();
        assert!(err.starts_with("RF-403|"), "{}", err);
        whole(&root, "ui-1");
        drop(h);
        // the old game's program in use (it runs: nobody may write it): it stays where it is
        let h = hold(&root.join("releases").join("play").join("build-ui").join("moho64ui.exe"), 1);
        let mut said = Vec::new();
        let err = install_game(&root, &zip2, &e2, QUICK, &mut |p| said.push(p.to_string())).unwrap_err();
        assert!(err.starts_with("RF-403|The game build in use could not be moved aside"), "{}", err);
        assert!(said.contains(&OLD_HELD.to_string()));
        whole(&root, "ui-1");
        assert_eq!(leftovers(&root), ["play"]);
        drop(h);
        install_game(&root, &zip2, &e2, QUICK, &mut |_| {}).unwrap();
        whole(&root, "ui-2");
        assert_eq!(leftovers(&root), ["play", "play-previous"]);
        let _ = fs::remove_dir_all(&root);
    }

    // A program that does nothing for a while, its working folder `dir`
    fn sits_in(dir: &Path) -> std::process::Child {
        let ping = PathBuf::from(std::env::var("SystemRoot").unwrap()).join("System32").join("ping.exe");
        let c = Command::new(ping).args(["-n", "120", "127.0.0.1"]).current_dir(dir).stdout(std::process::Stdio::null()).spawn().unwrap();
        std::thread::sleep(Duration::from_millis(300));
        c
    }

    fn end(mut c: std::process::Child) {
        let _ = c.kill();
        let _ = c.wait();
    }

    // (TODO 99) The game is closed, but a program started from it still has the build's folder as its working folder: the
    // folder can't be moved, and the update goes in all the same, more than once; the program is named
    #[test]
    fn an_update_goes_in_while_a_program_sits_in_the_folder() {
        let root = root_for("sits");
        let rel = root.join("releases");
        let play = rel.join("play");
        let (zip, e) = package(&root, "ui-1");
        install_game(&root, &zip, &e, QUICK, &mut |_| {}).unwrap();
        fs::write(play.join("data").join("only-old.lua"), "x").unwrap();
        let c = sits_in(&play.join("build-ui"));
        assert_eq!(fs::rename(&play, rel.join("x")).unwrap_err().raw_os_error().map(|n| n == 5 || n == 32), Some(true), "the folder can't be moved");
        let who = holders(&play);
        assert!(who.iter().any(|n| n.eq_ignore_ascii_case("ping.exe")), "{:?}", who);
        for n in [2, 3] {
            let (zip, e) = package(&root, &format!("ui-{}", n));
            install_game(&root, &zip, &e, QUICK, &mut |_| {}).unwrap();
            whole(&root, &format!("ui-{}", n));
            assert!(!play.join("data").join("only-old.lua").exists(), "nothing of the old build is left");
            assert_eq!(build_of(&rel.join("play-previous")), format!("ui-{}", n - 1));
            assert_eq!(leftovers(&root), ["play", "play-previous"]);
        }
        // the launcher ended in the middle of such a swap: some files out, some in. The game from before comes back into the
        // folder that can't be moved
        let mut dirs = Vec::new();
        fs::create_dir_all(rel.join("play.new")).unwrap();
        fs::remove_dir_all(rel.join("play-previous")).unwrap();
        for f in files_below(&play, &mut dirs).unwrap() {
            let to = rel.join("play-previous").join(&f);
            fs::create_dir_all(to.parent().unwrap()).unwrap();
            fs::copy(play.join(&f), to).unwrap();
        }
        fs::create_dir_all(rel.join("play-previous").join("data").join("empty")).unwrap();
        fs::remove_file(play.join(VERSION)).unwrap();
        fs::write(play.join("data").join("a.lua"), "half").unwrap();
        Note::open(&rel).unwrap().write("ui-4", Some(&rel.join("play-previous")), &rel.join("play.new")).unwrap();
        assert!(recover(&root).unwrap().contains("the game from before is back"));
        whole(&root, "ui-3");
        assert_eq!(leftovers(&root), ["play"]);
        end(c);
        let _ = fs::remove_dir_all(&root);
    }

    // The game itself runs from the folder: nothing of it is touched, and the message names it
    #[test]
    fn a_running_game_is_never_changed() {
        let root = root_for("runs");
        let play = root.join("releases").join("play");
        let (zip, e) = package(&root, "ui-1");
        install_game(&root, &zip, &e, QUICK, &mut |_| {}).unwrap();
        let exe = play.join("build-ui").join("moho64ui.exe");
        fs::copy(PathBuf::from(std::env::var("SystemRoot").unwrap()).join("System32").join("ping.exe"), &exe).unwrap();
        // (as the launcher starts the game: its working folder is its program's)
        let mut c = Command::new(&exe).args(["-n", "120", "127.0.0.1"]).current_dir(play.join("build-ui")).stdout(std::process::Stdio::null()).spawn().unwrap();
        std::thread::sleep(Duration::from_millis(300));
        assert!(c.try_wait().unwrap().is_none(), "the stand-in runs");
        let was = fs::read(&exe).unwrap();
        let (zip2, e2) = package(&root, "ui-2");
        let err = install_game(&root, &zip2, &e2, QUICK, &mut |_| {}).unwrap_err();
        assert!(err.starts_with("RF-403|The game build in use could not be moved aside") && err.contains("It is held by: moho64ui.exe") && err.contains("still in use"), "{}", err);
        assert_eq!((build_of(&play), leftovers(&root)), ("ui-1".to_string(), vec!["play".to_string()]));
        assert!(fs::read(&exe).unwrap() == was && play.join("data").join("a.lua").is_file());
        end(c);
        install_game(&root, &zip2, &e2, QUICK, &mut |_| {}).unwrap();
        whole(&root, "ui-2");
        let _ = fs::remove_dir_all(&root);
    }

    // A file of the closed game held so that it can't be moved out, for good: everything back as it was. Held so that it can:
    // the update goes in
    #[test]
    fn a_file_of_the_old_game_held_for_good() {
        let root = root_for("held");
        let play = root.join("releases").join("play");
        let (zip, e) = package(&root, "ui-1");
        install_game(&root, &zip, &e, QUICK, &mut |_| {}).unwrap();
        let (zip2, e2) = package(&root, "ui-2");
        for f in ["data/a.lua", "init_play.lua", "VERSION.json"] {
            let h = hold(&play.join(f), 1);
            let err = install_game(&root, &zip2, &e2, QUICK, &mut |_| {}).unwrap_err();
            assert!(err.contains("one by one failed too") && !err.contains("put back when"), "{}: {}", f, err);
            whole(&root, "ui-1");
            assert!(play.join("init_play.lua").is_file());
            assert_eq!(leftovers(&root), ["play"], "{}", f);
            drop(h);
        }
        let h = hold(&play.join("data").join("a.lua"), 7);
        install_game(&root, &zip2, &e2, QUICK, &mut |_| {}).unwrap();
        whole(&root, "ui-2");
        assert_eq!(build_of(&root.join("releases").join("play-previous")), "ui-1");
        drop(h);
        let _ = fs::remove_dir_all(&root);
    }

    // The launcher ended in the middle: put right at the next start, whatever step it was at
    #[test]
    fn an_install_cut_short_is_put_right() {
        let root = root_for("cut");
        let rel = root.join("releases");
        let (zip, e) = package(&root, "ui-1");
        install_game(&root, &zip, &e, QUICK, &mut |_| {}).unwrap();
        package(&root, "ui-2");
        let copy = |from: &Path, to: &Path, but: &str| {
            let mut dirs = Vec::new();
            for f in files_below(from, &mut dirs).unwrap() {
                fs::create_dir_all(to.join(&f).parent().unwrap()).unwrap();
                if f != Path::new(but) {
                    fs::copy(from.join(&f), to.join(&f)).unwrap();
                }
            }
        };
        let note = |previous: Option<&Path>, from: &str| Note::open(&rel).unwrap().write("ui-2", previous, &rel.join(from)).unwrap();
        let (play, prev, ready) = (rel.join("play"), rel.join("play-previous"), rel.join("play.ready"));
        let stage = root.join("stage-ui-2");
        // before the old game was moved
        copy(&stage, &ready, "");
        note(Some(&prev), "play.ready");
        assert_eq!(recover(&root), None);
        assert_eq!((build_in(&root).as_str(), leftovers(&root)), ("ui-1", vec!["play".to_string()]));
        // the old game moved, the new one not in
        copy(&stage, &ready, "");
        note(Some(&prev), "play.ready");
        fs::rename(&play, &prev).unwrap();
        assert!(recover(&root).unwrap().contains("the game from before is back"));
        assert_eq!((build_in(&root).as_str(), leftovers(&root)), ("ui-1", vec!["play".to_string()]));
        // the new one part copied (all but its VERSION.json): no game by itself, and the old one comes back
        copy(&stage, &rel.join("play.new"), "");
        note(Some(&prev), "play.new");
        fs::rename(&play, &prev).unwrap();
        copy(&stage, &play, VERSION);
        assert_eq!(build_in(&root), "", "a part of a copy is no installed game");
        // (held by the install that is under way: a second window leaves it alone, and doesn't install)
        let held = Note::open(&rel).unwrap();
        assert_eq!(recover(&root), None);
        assert!(prev.is_dir() && Note::open(&rel).is_err());
        drop(held);
        // (a file of the part open: nothing lost, tried again, and no install over it meanwhile)
        let h = hold(&play.join("data").join("a.lua"), 1);
        assert!(recover(&root).unwrap().contains("could not be put back yet"));
        assert!(install_game(&root, &zip, &e, QUICK, &mut |_| {}).unwrap_err().starts_with("RF-403|The game from before"));
        assert_eq!(build_of(&prev), "ui-1");
        drop(h);
        assert!(recover(&root).unwrap().contains("the game from before is back"));
        assert_eq!(leftovers(&root), ["play"]);
        whole(&root, "ui-1");
        // the new one in, only the note left
        note(Some(&prev), "play.ready");
        fs::rename(&play, &prev).unwrap();
        copy(&stage, &play, "");
        assert_eq!(recover(&root), None);
        assert_eq!((build_in(&root).as_str(), leftovers(&root)), ("ui-2", vec!["play".to_string(), "play-previous".to_string()]));
        // a first install, part copied: gone
        fs::remove_dir_all(&play).unwrap();
        fs::remove_dir_all(&prev).unwrap();
        note(None, "play.new");
        copy(&stage, &play, VERSION);
        assert!(recover(&root).unwrap().contains("its part was deleted"));
        assert!(leftovers(&root).is_empty());
        // a note nobody finished writing, and one that names other folders: nothing touched
        fs::create_dir_all(rel.join("keep")).unwrap();
        fs::write(rel.join(NOTE), r#"{"build":"ui-2","previous":"..\\launcher","from":"keep"}"#).unwrap();
        assert_eq!(recover(&root), None);
        fs::write(rel.join(NOTE), "{").unwrap();
        assert_eq!(recover(&root), None);
        assert_eq!(leftovers(&root), ["keep"]);
        assert!(root.join("launcher").is_dir());
        let _ = fs::remove_dir_all(&root);
    }

    // The real package in a scratch install (SC64_TEST_GAME_ZIP): each way of holding it, timed
    #[test]
    #[ignore]
    fn real_package_scratch_install() {
        let zip = PathBuf::from(std::env::var("SC64_TEST_GAME_ZIP").expect("SC64_TEST_GAME_ZIP: a sc64-game-ui-NN.zip"));
        let build = zip.file_stem().unwrap().to_string_lossy().replace("sc64-game-", "");
        let e = entry(&build);
        const EXE: &str = "build-ui/moho64ui.exe";
        for (name, share, ms, over) in [("nothing held", 7, 0, false), ("held 8 s, shares all, first install", 7, 8000, false), ("held 8 s, shares read, update", 1, 8000, true),
                                        ("held for good, shares all, first install", 7, 600000, false), ("held for good, shares all, update", 7, 600000, true),
                                        ("held for good, shares nothing, update", 0, 600000, true)] {
            let root = root_for("real");
            if over {
                install_game(&root, &zip, &e, place::LONG, &mut |_| {}).unwrap();
                fs::write(root.join("releases").join("play").join("OLD"), b"x").unwrap();
            }
            let s = (ms > 0).then(|| scanner(&root.join("releases"), &["play.new"], EXE, share, ms));
            let t0 = Instant::now();
            let mut phases: Vec<String> = Vec::new();
            let r = install_game(&root, &zip, &e, place::LONG, &mut |p| if phases.last().map_or(true, |l| l != p) { phases.push(p.to_string()) });
            let took = t0.elapsed().as_secs_f32();
            let play = root.join("releases").join("play");
            println!("REAL {:42} {:5.1} s  {}  play: {} ({} files, old: {})  {:?}  left: {:?}", name, took, r.as_ref().map(|_| "ok".to_string()).unwrap_or_else(|e| e.clone()), build_in(&root),
                     if play.is_dir() { files_below(&play, &mut Vec::new()).unwrap().len() } else { 0 }, play.join("OLD").is_file(), phases, leftovers(&root));
            if let Some((stop, t)) = s {
                stop.store(true, Ordering::Relaxed);
                assert!(t.join().unwrap(), "the file was held");
            }
            assert_eq!(build_in(&root), build, "{}: a game is there whatever happened", name);
            let _ = fs::remove_dir_all(&root);
        }
        // (0.23.10) an update while a program sits in the folder of the game in use
        let root = root_for("realsits");
        let play = root.join("releases").join("play");
        install_game(&root, &zip, &e, place::LONG, &mut |_| {}).unwrap();
        fs::write(play.join("OLD"), b"x").unwrap();
        let c = sits_in(&play.join("build-ui"));
        let t0 = Instant::now();
        println!("REAL held by {:?}, found in {:.1} s", holders(&play), t0.elapsed().as_secs_f32());
        let t0 = Instant::now();
        copy_checked(&play, &root.join("copy"), SHORT, &mut |_| {}).unwrap();
        println!("REAL a copy of the build, compared: {:.1} s", t0.elapsed().as_secs_f32());
        let t0 = Instant::now();
        let mut phases: Vec<String> = Vec::new();
        install_game(&root, &zip, &e, place::LONG, &mut |p| if phases.last().map_or(true, |l| l != p) { phases.push(p.to_string()) }).unwrap();
        end(c);
        let (mut da, mut db) = (Vec::new(), Vec::new());
        let x = root.join("x");
        fs::create_dir_all(&x).unwrap();
        crate::diag::untar(&zip, &x).unwrap();
        let (fa, fb) = (files_below(&play, &mut da).unwrap(), files_below(&x, &mut db).unwrap());
        assert_eq!(fa, fb);
        assert!(fa.iter().all(|f| same(&play.join(f), &x.join(f)).unwrap()));
        assert!(root.join("releases").join("play-previous").join("OLD").is_file());
        println!("REAL a program sits in the folder, update: {:.1} s, {} files equal the package, {:?}, left: {:?}", t0.elapsed().as_secs_f32(), fa.len(), phases, leftovers(&root));
        let _ = fs::remove_dir_all(&root);
        // (fix-install, 66) no tar.exe: the launcher's own reader makes the same files
        let root = root_for("notar");
        let (a, b) = (root.join("a"), root.join("b"));
        fs::create_dir_all(&a).unwrap();
        fs::create_dir_all(&b).unwrap();
        let t0 = Instant::now();
        assert_eq!(crate::diag::untar(&zip, &a), Ok(String::new()));
        let tar = t0.elapsed();
        let t0 = Instant::now();
        let said = crate::diag::untar_or_own(Path::new(r"C:\no\such\tar.exe"), &zip, &b).unwrap();
        println!("REAL unpacked by tar.exe in {:?}, by the launcher in {:?} ({})", tar, t0.elapsed(), said);
        let (mut da, mut db) = (Vec::new(), Vec::new());
        let (fa, fb) = (files_below(&a, &mut da).unwrap(), files_below(&b, &mut db).unwrap());
        da.sort();
        db.sort();
        assert_eq!((&fa, &da), (&fb, &db));
        assert!(fa.iter().all(|f| same(&a.join(f), &b.join(f)).unwrap()));
        println!("REAL {} files and {} folders, the same either way", fa.len(), da.len());
        let _ = fs::remove_dir_all(&root);
    }
}
#[cfg(all(test, windows))]
mod timing {
    #[test]
    #[ignore]
    fn holders_timed() {
        let d = std::path::PathBuf::from(std::env::var("SC64_TEST_DIR").unwrap());
        for _ in 0..2 {
            let t = std::time::Instant::now();
            println!("REAL {:?} in {:.2} s", super::holders(&d), t.elapsed().as_secs_f32());
        }
    }
}
