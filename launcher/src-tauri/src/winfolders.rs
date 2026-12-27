// [launch2] (launcher 0.20.3, PR-59 item 2 and PR-72) Windows' own answers, read in UTF-16 and kept in UTF-8 inside:
//   - the registry, through its API (RegOpenKeyExW / RegQueryValueExW / RegEnumValueW / RegEnumKeyExW). Until 0.20.2 the
//     launcher read it from reg.exe's printed text, which Windows writes in the console's OEM code page: on a Russian PC
//     (OEM 866) a Cyrillic folder name came back as bytes that are not UTF-8 and were read as replacement characters;
//     on an English one (OEM 437) as question marks. The Documents folder (a OneDrive "Документы" on a player's PC)
//     came out garbled, and the launcher made and used a map folder of that garbled name.
//   - the Documents folder, from the shell (SHGetKnownFolderPath, FOLDERID_Documents), as the game itself asks
//     (SHGetFolderPathW(CSIDL_PERSONAL), script/mount.cpp), not the registry's old "Shell Folders" key.
// `query` gives the same text reg.exe printed ("HKEY_...\key" lines, then "    name    REG_SZ    value" lines), so its
// callers read it as before.
use std::path::PathBuf;

#[cfg(windows)]
mod sys {
    pub type Hkey = isize;
    pub const HKEY_CURRENT_USER: Hkey = 0x8000_0001u32 as i32 as isize;
    pub const HKEY_LOCAL_MACHINE: Hkey = 0x8000_0002u32 as i32 as isize;
    pub const KEY_READ: u32 = 0x20019;
    pub const ERROR_SUCCESS: i32 = 0;
    pub const ERROR_MORE_DATA: i32 = 234;
    #[link(name = "advapi32")]
    extern "system" {
        pub fn RegOpenKeyExW(key: Hkey, sub: *const u16, options: u32, sam: u32, out: *mut Hkey) -> i32;
        pub fn RegCloseKey(key: Hkey) -> i32;
        pub fn RegQueryValueExW(key: Hkey, name: *const u16, reserved: *mut u32, kind: *mut u32, data: *mut u8, len: *mut u32) -> i32;
        pub fn RegEnumValueW(key: Hkey, index: u32, name: *mut u16, name_len: *mut u32, reserved: *mut u32, kind: *mut u32,
                             data: *mut u8, len: *mut u32) -> i32;
        pub fn RegEnumKeyExW(key: Hkey, index: u32, name: *mut u16, name_len: *mut u32, reserved: *mut u32, class: *mut u16,
                             class_len: *mut u32, time: *mut u64) -> i32;
    }
    #[repr(C)]
    pub struct Guid(pub u32, pub u16, pub u16, pub [u8; 8]);
    // FOLDERID_Documents {FDD39AD0-238F-46AF-ADB4-6C85480369C7}
    pub const FOLDERID_DOCUMENTS: Guid = Guid(0xFDD39AD0, 0x238F, 0x46AF, [0xAD, 0xB4, 0x6C, 0x85, 0x48, 0x03, 0x69, 0xC7]);
    #[link(name = "shell32")]
    extern "system" {
        pub fn SHGetKnownFolderPath(id: *const Guid, flags: u32, token: isize, path: *mut *mut u16) -> i32;
    }
    #[link(name = "ole32")]
    extern "system" {
        pub fn CoTaskMemFree(p: *mut std::ffi::c_void);
    }
}

#[cfg(windows)]
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

// A value's data as reg.exe printed it: (type name, text). Strings to their first NUL; DWORDs as 0x...; others left out.
#[cfg(windows)]
fn value_text(kind: u32, data: &[u8]) -> Option<(&'static str, String)> {
    match kind {
        1 | 2 => {
            let units: Vec<u16> = data.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
            let end = units.iter().position(|&u| u == 0).unwrap_or(units.len());
            Some((if kind == 1 { "REG_SZ" } else { "REG_EXPAND_SZ" }, String::from_utf16_lossy(&units[..end])))
        }
        4 if data.len() >= 4 => Some(("REG_DWORD", format!("0x{:x}", u32::from_le_bytes([data[0], data[1], data[2], data[3]])))),
        _ => None,
    }
}

#[cfg(windows)]
struct Key(sys::Hkey);
#[cfg(windows)]
impl Drop for Key {
    fn drop(&mut self) {
        unsafe { sys::RegCloseKey(self.0) };
    }
}

#[cfg(windows)]
fn open(root: sys::Hkey, sub: &str) -> Option<Key> {
    let mut h: sys::Hkey = 0;
    let w = wide(sub);
    (unsafe { sys::RegOpenKeyExW(root, w.as_ptr(), 0, sys::KEY_READ, &mut h) } == sys::ERROR_SUCCESS).then(|| Key(h))
}

#[cfg(windows)]
fn read_value(key: &Key, name: &str) -> Option<(&'static str, String)> {
    let w = wide(name);
    let mut kind = 0u32;
    let mut len = 0u32;
    if unsafe { sys::RegQueryValueExW(key.0, w.as_ptr(), std::ptr::null_mut(), &mut kind, std::ptr::null_mut(), &mut len) } != sys::ERROR_SUCCESS {
        return None;
    }
    let mut data = vec![0u8; len as usize + 2];
    let mut len2 = len;
    if unsafe { sys::RegQueryValueExW(key.0, w.as_ptr(), std::ptr::null_mut(), &mut kind, data.as_mut_ptr(), &mut len2) } != sys::ERROR_SUCCESS {
        return None;
    }
    data.truncate(len2 as usize);
    value_text(kind, &data)
}

#[cfg(windows)]
fn values(key: &Key) -> Vec<(String, &'static str, String)> {
    let mut out = Vec::new();
    for i in 0u32.. {
        let mut name = vec![0u16; 16384];
        let mut data = vec![0u8; 4096];
        let rc = loop {
            let mut nlen = name.len() as u32;
            let mut dlen = data.len() as u32;
            let mut kind = 0u32;
            let rc = unsafe { sys::RegEnumValueW(key.0, i, name.as_mut_ptr(), &mut nlen, std::ptr::null_mut(), &mut kind, data.as_mut_ptr(), &mut dlen) };
            if rc == sys::ERROR_MORE_DATA && data.len() < (1 << 24) {
                data = vec![0u8; (dlen as usize).max(data.len() * 2)];
                continue;
            }
            if rc == sys::ERROR_SUCCESS {
                let n = String::from_utf16_lossy(&name[..nlen as usize]);
                if let Some((t, v)) = value_text(kind, &data[..dlen as usize]) {
                    out.push((if n.is_empty() { "(Default)".to_string() } else { n }, t, v));
                }
            }
            break rc;
        };
        if rc != sys::ERROR_SUCCESS {
            break;
        }
    }
    out
}

#[cfg(windows)]
fn subkeys(key: &Key) -> Vec<String> {
    let mut out = Vec::new();
    for i in 0u32.. {
        let mut name = vec![0u16; 256];
        let mut nlen = name.len() as u32;
        let rc = unsafe { sys::RegEnumKeyExW(key.0, i, name.as_mut_ptr(), &mut nlen, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut()) };
        if rc != sys::ERROR_SUCCESS {
            break;
        }
        out.push(String::from_utf16_lossy(&name[..nlen as usize]));
    }
    out
}

#[cfg(windows)]
fn listing(out: &mut String, root: sys::Hkey, shown_root: &str, sub: &str, deep: bool, depth: u32) {
    let Some(key) = open(root, sub) else { return };
    out.push_str(&format!("\r\n{}\\{}\r\n", shown_root, sub));
    for (n, t, v) in values(&key) {
        out.push_str(&format!("    {}    {}    {}\r\n", n, t, v));
    }
    if deep && depth < 8 {
        for s in subkeys(&key) {
            listing(out, root, shown_root, &format!("{}\\{}", sub, s), deep, depth + 1);
        }
    }
}

/// reg.exe's `query <key> [/v <name>] [/s]`, read through the registry's own API: the same text, every name and value
/// exactly as stored (UTF-16 to UTF-8). None when the key (or the named value) isn't there, as reg.exe's exit code 1.
pub fn query(args: &[&str]) -> Option<String> {
    #[cfg(windows)]
    {
        let full = *args.first()?;
        let (root_name, sub) = full.split_once('\\').unwrap_or((full, ""));
        let (root, shown) = match root_name.to_ascii_uppercase().as_str() {
            "HKCU" | "HKEY_CURRENT_USER" => (sys::HKEY_CURRENT_USER, "HKEY_CURRENT_USER"),
            "HKLM" | "HKEY_LOCAL_MACHINE" => (sys::HKEY_LOCAL_MACHINE, "HKEY_LOCAL_MACHINE"),
            _ => return None,
        };
        let mut name: Option<&str> = None;
        let mut deep = false;
        let mut i = 1;
        while i < args.len() {
            match args[i].to_ascii_lowercase().as_str() {
                "/v" => {
                    name = args.get(i + 1).copied();
                    i += 1;
                }
                "/s" => deep = true,
                _ => {}
            }
            i += 1;
        }
        let mut out = String::new();
        if let Some(n) = name {
            let key = open(root, sub)?;
            let (t, v) = read_value(&key, n)?;
            out.push_str(&format!("\r\n{}\\{}\r\n    {}    {}    {}\r\n\r\n", shown, sub, n, t, v));
            return Some(out);
        }
        open(root, sub)?;
        listing(&mut out, root, shown, sub, deep, 0);
        Some(out)
    }
    #[cfg(not(windows))]
    {
        let _ = args;
        None
    }
}

/// The country in Windows' own settings (Region: Control Panel\\International\\Geo, Name), two small letters; None when it has
/// none, or names a region larger than a country (its numbers, as 001). (launcher 0.23.14)
pub fn country() -> Option<String> {
    #[cfg(windows)]
    {
        let key = open(sys::HKEY_CURRENT_USER, "Control Panel\\International\\Geo")?;
        two_letters(&read_value(&key, "Name")?.1)
    }
    #[cfg(not(windows))]
    {
        None
    }
}

fn two_letters(s: &str) -> Option<String> {
    let c = s.trim().trim_end_matches('\0').to_ascii_lowercase();
    (c.len() == 2 && c.bytes().all(|b| b.is_ascii_lowercase())).then_some(c)
}

#[test]
fn a_country_is_two_letters() {
    assert_eq!(two_letters("DE\0"), Some("de".into()));
    assert!(two_letters("001").is_none() && two_letters("").is_none() && two_letters("Germany").is_none());
}

/// The player's Documents folder as the shell has it (OneDrive may hold it, in any language), in full.
pub fn documents() -> Option<PathBuf> {
    #[cfg(windows)]
    unsafe {
        let mut p: *mut u16 = std::ptr::null_mut();
        let rc = sys::SHGetKnownFolderPath(&sys::FOLDERID_DOCUMENTS, 0, 0, &mut p);
        let mut out = None;
        if rc >= 0 && !p.is_null() {
            let mut n = 0usize;
            while *p.add(n) != 0 {
                n += 1;
            }
            let s = String::from_utf16_lossy(std::slice::from_raw_parts(p, n));
            if !s.is_empty() {
                out = Some(PathBuf::from(s));
            }
        }
        if !p.is_null() {
            sys::CoTaskMemFree(p as *mut std::ffi::c_void);
        }
        out
    }
    #[cfg(not(windows))]
    None
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use std::process::Command;

    // A scratch key of this test's own (HKCU\Software\sc64-launch2-test-<pid>), made and removed by reg.exe
    struct Scratch(String);
    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = Command::new("reg").args(["delete", &self.0, "/f"]).output();
        }
    }

    // reg.exe's printed text, the way 0.20.2 read it
    fn old_reg_query(args: &[&str]) -> Option<String> {
        let out = Command::new("reg").arg("query").args(args).output().ok()?;
        out.status.success().then(|| String::from_utf8_lossy(&out.stdout).into_owned())
    }

    #[test]
    fn cyrillic_values_come_back_whole() {
        let key = format!("HKCU\\Software\\sc64-launch2-test-{}", std::process::id());
        let _scratch = Scratch(key.clone());
        let docs = r"D:\sc64-build\launch2\OneDrive\Документы";
        // (written through PowerShell: reg.exe's own command line would pass the name in the OEM code page too)
        let ps = format!("New-Item -Force 'Registry::HKEY_CURRENT_USER\\Software\\sc64-launch2-test-{0}\\Games\\1' | Out-Null; \
                          Set-ItemProperty 'Registry::HKEY_CURRENT_USER\\Software\\sc64-launch2-test-{0}' -Name Personal -Value '{1}'; \
                          Set-ItemProperty 'Registry::HKEY_CURRENT_USER\\Software\\sc64-launch2-test-{0}\\Games\\1' -Name path -Value '{1}'; \
                          Set-ItemProperty 'Registry::HKEY_CURRENT_USER\\Software\\sc64-launch2-test-{0}' -Name ProxyEnable -Value 1 -Type DWord",
                         std::process::id(), docs);
        let mut cmd = Command::new("powershell");
        cmd.args(["-NoProfile", "-Command", &ps]);
        assert!(cmd.output().unwrap().status.success());
        let value = |text: &str, name: &str| text.lines().filter_map(crate::reg_line).find(|(n, _)| n == name).map(|(_, v)| v);
        // before: reg.exe's text lost the Cyrillic name (question marks, or the OEM code page's bytes read as UTF-8)
        let old = old_reg_query(&[&key, "/v", "Personal"]).unwrap();
        // (0.23.13: said, not demanded: whether reg.exe keeps the name depends on the PC and the shell the tests run in, not on
        // our code; on 2026-12-27 it printed UTF-8 on the PC where it had lost the name before, and the checks below never ran)
        if value(&old, "Personal").as_deref() == Some(docs) { eprintln!("note: reg.exe's own text kept the Cyrillic name here"); }
        // now: exact, one value, the whole key, and a key below it (/s)
        assert_eq!(value(&query(&[&key, "/v", "Personal"]).unwrap(), "Personal").as_deref(), Some(docs));
        let all = query(&[&key]).unwrap();
        assert_eq!(value(&all, "Personal").as_deref(), Some(docs));
        assert!(all.lines().any(|l| l.trim().starts_with("ProxyEnable") && l.trim().ends_with("0x1")), "{}", all);
        let deep = query(&[&key, "/s"]).unwrap();
        let blocks = crate::reg_blocks(&deep);
        assert!(blocks.iter().any(|b| b.get("path").map(String::as_str) == Some(docs)), "{}", deep);
        assert!(deep.contains(&format!("{}\\Games\\1", key.replace("HKCU", "HKEY_CURRENT_USER"))));
        // a value or a key that isn't there: None, as reg.exe's exit code 1
        assert!(query(&[&key, "/v", "NoSuchValue"]).is_none());
        assert!(query(&[&format!("{}\\NoSuchKey", key)]).is_none());
    }

    #[test]
    fn documents_is_the_shells() {
        let mine = documents().expect("the shell names a Documents folder");
        let out = Command::new("powershell").args(["-NoProfile", "-Command",
            "[Console]::OutputEncoding = [Text.Encoding]::UTF8; [Environment]::GetFolderPath('MyDocuments')"]).output().unwrap();
        let shell = String::from_utf8_lossy(&out.stdout).trim().to_string();
        assert_eq!(mine.display().to_string(), shell);
    }
}
