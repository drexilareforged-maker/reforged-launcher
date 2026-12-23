// [fix-install] Files and folders put in place while another program looks at them. A virus scanner (or Windows' indexer)
// opens the files a moment after they are written; Windows then refuses to rename the folder they are in ("access denied",
// error 5, whatever the scanner's sharing mode: measured) and, by the sharing mode, to rename or delete the file itself
// (error 32). The scanner lets go after a while, so each step here is tried again with a growing pause.
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// The pauses between the tries, ms: a game build (about 45 s in all), a file or a folder of a map or mod (about 6 s)
pub const LONG: &[u64] = &[250, 500, 1000, 2000, 3000, 3000, 3000, 3000, 3000, 4000, 4000, 4000, 5000, 5000, 5000];
pub const SHORT: &[u64] = &[100, 200, 400, 800, 1500, 3000];

/// An error a program holding the file or folder open gives: access denied (5), in use (32, 33), a folder not empty as a
/// file in it is still being deleted (145), a deletion waiting (303), a mapped file (1224)
pub fn held(e: &io::Error) -> bool {
    matches!(e.raw_os_error(), Some(5 | 32 | 33 | 145 | 303 | 1224))
}

/// `f`, tried again after each of `waits` while something holds what it needs; `wait` is told before each pause
pub fn patient<T>(waits: &[u64], wait: &mut dyn FnMut(), mut f: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    for ms in waits {
        match f() {
            Err(e) if held(&e) => {
                wait();
                std::thread::sleep(Duration::from_millis(*ms));
            }
            r => return r,
        }
    }
    f()
}

/// fs::rename, tried again for a few seconds
pub fn rename(from: &Path, to: &Path) -> io::Result<()> {
    patient(SHORT, &mut || {}, || fs::rename(from, to))
}

/// `from` in the place of the file `to` (deleted first), tried again for a few seconds
pub fn replace_file(from: &Path, to: &Path) -> io::Result<()> {
    patient(SHORT, &mut || {}, || {
        let _ = fs::remove_file(to);
        fs::rename(from, to)
    })
}

/// The folder deleted with all in it, tried again while it is held; Ok when it isn't there
pub fn remove_dir(dir: &Path, waits: &[u64]) -> io::Result<()> {
    patient(waits, &mut || {}, || match fs::remove_dir_all(dir) {
        Err(e) if e.kind() == io::ErrorKind::NotFound && !dir.exists() => Ok(()),
        r => r,
    })
}

/// The files below `dir`, as paths from it, sorted; its folders in `dirs`. Err when one can't be read or is a link.
pub fn files_below(dir: &Path, dirs: &mut Vec<PathBuf>) -> io::Result<Vec<PathBuf>> {
    let mut out = Vec::new();
    let mut todo = vec![PathBuf::new()];
    while let Some(d) = todo.pop() {
        for e in fs::read_dir(dir.join(&d))? {
            let e = e?;
            let (t, p) = (e.file_type()?, d.join(e.file_name()));
            if t.is_dir() {
                dirs.push(p.clone());
                todo.push(p);
            } else if t.is_file() {
                out.push(p);
            } else {
                return Err(io::Error::new(io::ErrorKind::InvalidData, format!("{} is a link", p.display())));
            }
        }
    }
    out.sort();
    Ok(out)
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use std::os::windows::fs::OpenOptionsExt;

    fn scratch(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("sc64-place-{}-{}", name, std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(d.join("a")).unwrap();
        fs::write(d.join("a").join("x.exe"), b"x").unwrap();
        d
    }

    // A file held as a scanner holds it (it lets others read, write and delete): the folder's rename waits for it
    #[test]
    fn a_folder_with_a_held_file_is_renamed_when_it_is_let_go() {
        let d = scratch("folder");
        let h = fs::OpenOptions::new().read(true).share_mode(7).open(d.join("a").join("x.exe")).unwrap();
        assert_eq!(fs::rename(d.join("a"), d.join("b")).unwrap_err().raw_os_error(), Some(5), "what Windows says at once");
        let t = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(900));
            drop(h);
        });
        rename(&d.join("a"), &d.join("b")).unwrap();
        t.join().unwrap();
        assert!(d.join("b").join("x.exe").is_file() && !d.join("a").exists());
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn a_held_file_is_replaced_when_it_is_let_go_and_other_errors_are_said_at_once() {
        let d = scratch("file");
        let (from, to) = (d.join("a").join("x.exe"), d.join("old.zip"));
        fs::write(&to, b"old").unwrap();
        let h = fs::OpenOptions::new().read(true).share_mode(1).open(&from).unwrap();
        let t = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(500));
            drop(h);
        });
        replace_file(&from, &to).unwrap();
        t.join().unwrap();
        assert_eq!(fs::read(&to).unwrap(), b"x");
        let t0 = std::time::Instant::now();
        assert!(rename(&d.join("not there"), &d.join("b")).is_err());
        assert!(t0.elapsed() < Duration::from_millis(90), "nothing to wait for");
        // held for good: the error after the last try, the pauses counted
        let _h = fs::OpenOptions::new().read(true).share_mode(7).open(&to).unwrap();
        fs::create_dir_all(d.join("c")).unwrap();
        fs::rename(&to, d.join("c").join("y")).unwrap();
        let mut said = 0;
        let e = patient(&[5, 5, 5], &mut || said += 1, || fs::rename(d.join("c"), d.join("e"))).unwrap_err();
        assert_eq!((e.raw_os_error(), said), (Some(5), 3));
        drop(_h);
        let _ = fs::remove_dir_all(&d);
    }
}
