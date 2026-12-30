// One launcher window per copy of Reforged (TODO 291): a second start brings the open one to the front and ends.
//
// The rule that comes first: this must never keep a launcher from starting. So the second start ends ONLY when it has found the
// other one's window, visible and answering, has shown it, and the window is still there a moment later. In every other case (the
// other one hangs, is just closing, has no window, runs as administrator, Windows says no to anything here) it starts as always.
// And whoever starts it again within 20 seconds of being shown the open one gets a new one: what was shown did not help (its page may
// have died, and the cross to close it is part of the page).
// Another copy (another project folder, a test's own Documents or language) has another name and runs beside it.
use std::ffi::c_void;
use std::path::Path;

type Handle = *mut c_void;

#[link(name = "kernel32")]
extern "system" {
    fn CreateMutexW(attributes: *const c_void, owner: i32, name: *const u16) -> Handle;
    fn WaitForSingleObject(handle: Handle, ms: u32) -> u32;
    fn GetTickCount64() -> u64;
}
#[link(name = "user32")]
extern "system" {
    fn EnumWindows(each: extern "system" fn(Handle, isize) -> i32, to: isize) -> i32;
    fn GetPropW(window: Handle, name: *const u16) -> Handle;
    fn SetPropW(window: Handle, name: *const u16, value: Handle) -> i32;
    fn IsWindow(window: Handle) -> i32;
    fn IsWindowVisible(window: Handle) -> i32;
    fn SendMessageTimeoutW(window: Handle, message: u32, w: usize, l: isize, flags: u32, ms: u32, result: *mut usize) -> isize;
    fn IsIconic(window: Handle) -> i32;
    fn ShowWindowAsync(window: Handle, how: i32) -> i32;
    fn SetForegroundWindow(window: Handle) -> i32;
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// The copy's name: its folder (as Windows compares it: no matter of capitals) and what a test sets apart.
fn name(root: &Path, documents: &str) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325; // (FNV-1a: the same in every build, unlike the standard library's hasher)
    for b in format!("{}|{}", root.to_string_lossy().to_lowercase().trim_end_matches('\\'), documents.to_lowercase()).bytes() {
        h = (h ^ b as u64).wrapping_mul(0x100_0000_01b3);
    }
    format!("ReforgedLauncher-{h:016x}")
}

fn name_here(root: &Path) -> String {
    name(root, &std::env::var("SC64_DOCUMENTS").unwrap_or_default())
}

/// Shown `before` (seconds, 0: never), started again `now`: a new one, please? The first 3 seconds are one impatient double click.
fn again(before: usize, now: usize) -> bool {
    before != 0 && (4..=20).contains(&now.saturating_sub(before))
}

struct Search {
    prop: Vec<u16>,
    found: Handle,
}

extern "system" fn look(window: Handle, to: isize) -> i32 {
    let s = unsafe { &mut *(to as *mut Search) };
    if unsafe { !GetPropW(window, s.prop.as_ptr()).is_null() && IsWindowVisible(window) != 0 } {
        s.found = window;
        return 0;
    }
    1
}

fn window_of(prop: &str) -> Option<Handle> {
    let mut s = Search { prop: wide(prop), found: std::ptr::null_mut() };
    unsafe { EnumWindows(look, &mut s as *mut Search as isize) };
    (!s.found.is_null()).then_some(s.found)
}

/// At the start, before any window: true when the launcher of this copy is open already and has been brought to the front.
pub fn already_open(root: &Path) -> bool {
    let name = name_here(root);
    unsafe {
        // (held by the main thread until this program ends; a program that ends or crashes lets go of it by itself)
        let m = CreateMutexW(std::ptr::null(), 0, wide(&format!("Local\\{name}")).as_ptr());
        if m.is_null() {
            return false;
        }
        for _ in 0..40 {
            // 0: free, 0x80: the one before it ended without letting go, 0x102: held by an open launcher; anything else: no judgement
            if WaitForSingleObject(m, 150) != 0x102 {
                return false;
            }
            // (a double click started two at once: the first has no window yet, so look again for up to 6 seconds)
            let Some(w) = window_of(&name) else { continue };
            // (asked, not looked up: Windows' own "does not respond" says nothing of a program that stands still while it waits)
            let mut answer = 0usize;
            if SendMessageTimeoutW(w, 0, 0, 0, 2, 2000, &mut answer) == 0 {
                return false; // (WM_NULL, SMTO_ABORTIFHUNG)
            }
            let (shown, now) = (wide(&format!("{name}-shown")), (GetTickCount64() / 1000) as usize + 1);
            let before = GetPropW(w, shown.as_ptr()) as usize;
            if again(before, now) {
                return false;
            }
            SetPropW(w, shown.as_ptr(), now as Handle);
            if IsIconic(w) != 0 {
                ShowWindowAsync(w, 9); // SW_RESTORE
            }
            SetForegroundWindow(w);
            // (it may have been on its way out: then this start goes on)
            if WaitForSingleObject(m, 700) == 0x102 && IsWindow(w) != 0 {
                return true;
            }
            return false;
        }
        false
    }
}

/// The window of this launcher carries the copy's name, for the next start to find it.
pub fn mark(root: &Path, window: isize) {
    unsafe { SetPropW(window as Handle, wide(&name_here(root)).as_ptr(), 1 as Handle) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        let a = name(Path::new("C:\\Games\\Reforged"), "");
        assert_eq!(a, name(Path::new("c:\\games\\reforged\\"), ""), "capitals and a last backslash make no other copy");
        assert_ne!(a, name(Path::new("C:\\Games\\Reforged2"), ""), "another folder is another copy");
        assert_ne!(a, name(Path::new("C:\\Games\\Reforged"), "D:\\t\\docs"), "a test's own Documents: another copy");
        assert!(window_of("ReforgedLauncher-none").is_none());
        assert_eq!([again(0, 9), again(100, 101), again(100, 104), again(100, 120), again(100, 121)], [false, false, true, true, false]);
    }
}
