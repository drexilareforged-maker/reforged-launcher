// A mission's briefing, watched before the mission (TODO 340): the game started with --briefing (main.rs plan, the manifests' launch
// "briefing") shows the briefing only (before mission 1 the campaign's opening film too) and ends by itself. One at a time. It is no
// game: a lobby can be made, joined and launched while it is open (main.rs own_game_running leaves it out), and it is closed when a
// game begins (the lobby's, or any the player starts) or the launcher ends. The lobby's others see who watches: this
// launcher says so with its "stats" (server mission.rs, a member's "briefing"; an older server ignores it).
use crate::online::Online;
use serde_json::json;
use std::path::{Path, PathBuf};
use std::process::Child;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

type Open = Arc<Mutex<Child>>;
static OPEN: Mutex<Option<Open>> = Mutex::new(None);

/// What a mission's briefing is asked for with: (mission, faction), checked
pub fn asked(mission: &str, faction: u64) -> Result<(String, String), String> {
    let ok = mission.strip_prefix("X1CA_00").is_some_and(|n| matches!(n, "1" | "2" | "3" | "4" | "5" | "6"));
    if !ok || !(1..=3).contains(&faction) {
        return Err("Pick a mission.".into());
    }
    Ok((mission.to_string(), faction.to_string()))
}

fn pid_of(open: &Option<Open>) -> Option<u32> {
    let mut c = open.as_ref()?.lock().unwrap();
    matches!(c.try_wait(), Ok(None)).then(|| c.id())
}

/// The open briefing's process
pub fn pid() -> Option<u32> {
    pid_of(&OPEN.lock().unwrap())
}

/// Starts one, unless one is open or a game of the lobby's is starting. Both are looked at with the briefing held, as close() does
/// after it has said that a game starts: whichever comes first, no briefing stays open beside a game.
pub fn start(game: impl Fn() -> bool, spawn: impl FnOnce() -> Result<Child, String>) -> Result<Open, String> {
    let mut open = OPEN.lock().unwrap();
    if pid_of(&open).is_some() {
        return Err("The briefing is open already.".into());
    }
    if game() {
        return Err("An online game is already running here. Close it first.".into());
    }
    let child = Arc::new(Mutex::new(spawn()?));
    *open = Some(child.clone());
    Ok(child)
}

/// Closes the open one: its window is asked to close, and after two seconds it is ended
pub fn close() {
    let Some(child) = OPEN.lock().unwrap().take() else { return };
    crate::diag::forget_launch(&child);
    let mut c = child.lock().unwrap();
    if !matches!(c.try_wait(), Ok(None)) {
        return;
    }
    let until = Instant::now() + Duration::from_secs(2);
    if ask(c.id()) {
        while Instant::now() < until {
            if !matches!(c.try_wait(), Ok(None)) {
                return;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }
    let _ = c.kill();
    let _ = c.wait();
}

/// The windows of process `pid` are asked to close; false: it shows none
#[cfg(windows)]
fn ask(pid: u32) -> bool {
    use std::ffi::c_void;
    #[link(name = "user32")]
    extern "system" {
        fn EnumWindows(each: extern "system" fn(*mut c_void, isize) -> i32, to: isize) -> i32;
        fn GetWindowThreadProcessId(window: *mut c_void, pid: *mut u32) -> u32;
        fn IsWindowVisible(window: *mut c_void) -> i32;
        fn PostMessageW(window: *mut c_void, message: u32, w: usize, l: isize) -> i32;
    }
    extern "system" fn each(window: *mut c_void, to: isize) -> i32 {
        let s = unsafe { &mut *(to as *mut (u32, bool)) };
        let mut pid = 0;
        unsafe { GetWindowThreadProcessId(window, &mut pid) };
        if pid == s.0 && unsafe { IsWindowVisible(window) } != 0 {
            s.1 |= unsafe { PostMessageW(window, 0x10, 0, 0) } != 0; // (WM_CLOSE)
        }
        1
    }
    let mut s = (pid, false);
    unsafe { EnumWindows(each, &mut s as *mut (u32, bool) as isize) };
    s.1
}
#[cfg(not(windows))]
fn ask(_pid: u32) -> bool {
    false
}

/// The mission's lobby this launcher is in, if it is in one, is told whether a briefing is open here
pub fn tell(root: PathBuf, online: Online) {
    let _ = std::thread::Builder::new().name("sc64-briefing-said".into()).spawn(move || say(&root, &online));
}

fn say(root: &Path, online: &Online) {
    for _ in 0..3 {
        let Some(id) = online.mission_lobby_id() else { return };
        // (as it is at this try, not as it was when it began)
        let stats = json!({ "stats": { "briefing": pid().is_some() } });
        if crate::online::signed_call(root, "POST", &format!("/api/v1/lobbies/{}/me", id), Some(&stats)).is_ok() {
            return;
        }
        std::thread::sleep(Duration::from_secs(2));
    }
}

/// The lobby hears that this briefing is open, and, when it has ended, that it is not
pub fn follow(root: PathBuf, online: Online, child: Open) {
    let _ = std::thread::Builder::new().name("sc64-briefing".into()).spawn(move || {
        say(&root, &online);
        while matches!(child.lock().unwrap().try_wait(), Ok(None)) {
            std::thread::sleep(Duration::from_millis(500));
        }
        say(&root, &online);
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::{Command, Stdio};

    #[test]
    fn only_a_mission_and_its_factions() {
        assert_eq!(asked("X1CA_003", 2), Ok(("X1CA_003".into(), "2".into())));
        for (m, f) in [("X1CA_007", 1), ("X1CA_000", 1), ("SCMP_009", 1), ("", 1), ("X1CA_001 --x", 1), ("X1CA_001", 0), ("X1CA_001", 4)] {
            assert!(asked(m, f).is_err(), "{} {}", m, f);
        }
    }

    // (one test: the open briefing is the program's one)
    #[cfg(windows)]
    #[test]
    fn one_at_a_time_and_closed_for_a_game() {
        use std::os::windows::process::CommandExt;
        let run = |secs: &str| Command::new("ping").args(["-n", secs, "127.0.0.1"]).stdin(Stdio::null()).stdout(Stdio::null()).creation_flags(0x0800_0000).spawn().map_err(|e| e.to_string());
        close(); // (none open: nothing)
        assert!(start(|| true, || run("60")).is_err() && pid().is_none(), "not while the lobby's game starts");
        let first = start(|| false, || run("60")).unwrap();
        let id = first.lock().unwrap().id();
        assert_eq!(pid(), Some(id));
        assert!(start(|| false, || panic!("a second one")).unwrap_err().contains("open already"));
        let t = Instant::now();
        close();
        assert!(t.elapsed() < Duration::from_secs(2), "no window to ask: ended at once");
        assert!(pid().is_none() && !matches!(first.lock().unwrap().try_wait(), Ok(None)));
        // one that ended by itself makes room for the next
        let second = start(|| false, || run("1")).unwrap();
        let _ = second.lock().unwrap().wait();
        assert!(pid().is_none());
        assert!(start(|| false, || Err("it did not start".into())).is_err());
        start(|| false, || run("60")).unwrap();
        close();
    }
}
