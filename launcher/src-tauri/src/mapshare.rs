// Maps passed between players on this network (G5: "sending a missing map"). A host's launcher can share the maps of
// its player's own maps folder (Documents\My Games\...\maps: maps the player put there, never the game's own, which
// every player has and which we never pass on); a joiner's launcher fetches one it lacks into its own maps folder.
//   GET /sc64/maps/<folder>/        the map's files: "<size> <name>" a line (only files at the folder's top)
//   GET /sc64/maps/<folder>/<file>  one file's bytes
// Plain HTTP on port 16012, answered only to addresses on this network (private IPv4 or this PC), only while the
// player has sharing on. Names are checked (no paths, no ".."), a map is at most 64 files and 512 MB.
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

pub const SHARE_PORT: u16 = 16012;
pub const MAX_FILES: usize = 64;
pub const MAX_BYTES: u64 = 512 << 20;

// A folder's or a file's name as one of a map's: letters, digits and ._- () and spaces, not starting with a dot
pub fn plain_name(s: &str) -> bool {
    !s.is_empty() && s.len() <= 120 && !s.starts_with('.') && !s.contains("..")
        && s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | ' ' | '(' | ')'))
}

pub fn on_this_network(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(a) => a.is_private() || a.is_loopback() || a.is_link_local(),
        IpAddr::V6(a) => a.is_loopback(),
    }
}

// The map's files at its folder's top: (name, size), or None when it isn't a map one may share
pub fn map_files(maps: &Path, folder: &str) -> Option<Vec<(String, u64)>> {
    if !plain_name(folder) {
        return None;
    }
    let dir = maps.join(folder);
    let mut out = Vec::new();
    let mut total = 0u64;
    for e in fs::read_dir(&dir).ok()?.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        let meta = e.metadata().ok()?;
        if !meta.is_file() || !plain_name(&name) {
            continue;
        }
        total += meta.len();
        out.push((name, meta.len()));
    }
    out.sort();
    let has_scenario = out.iter().any(|(n, _)| n.to_ascii_lowercase().ends_with("_scenario.lua"));
    (has_scenario && out.len() <= MAX_FILES && total <= MAX_BYTES).then_some(out)
}

pub struct Server {
    stop: Arc<AtomicBool>,
    port: u16,
}

impl Server {
    pub fn port(&self) -> u16 {
        self.port
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        let _ = TcpStream::connect_timeout(&SocketAddr::from((Ipv4Addr::LOCALHOST, self.port)), Duration::from_millis(200));
    }
}

// Share `maps` (the player's maps folder) on `bind` until the Server is dropped
pub fn serve(maps: PathBuf, bind: SocketAddr) -> Result<Server, String> {
    let listener = TcpListener::bind(bind).map_err(|e| format!("port {} couldn't be opened: {}", bind.port(), e))?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    let stop = Arc::new(AtomicBool::new(false));
    let stopped = stop.clone();
    thread::spawn(move || {
        for conn in listener.incoming() {
            if stopped.load(Ordering::SeqCst) {
                break;
            }
            let Ok(s) = conn else { continue };
            let maps = maps.clone();
            thread::spawn(move || {
                let _ = answer(s, &maps);
            });
        }
    });
    Ok(Server { stop, port })
}

fn answer(mut s: TcpStream, maps: &Path) -> std::io::Result<()> {
    let peer = s.peer_addr()?;
    s.set_read_timeout(Some(Duration::from_secs(5)))?;
    s.set_write_timeout(Some(Duration::from_secs(60)))?;
    // (the request read to its end before answering: a socket closed with bytes unread is reset on Windows, and the
    // asker can lose the answer)
    let mut reader = BufReader::new((&s).take(16 * 1024));
    let mut line = String::new();
    reader.read_line(&mut line)?;
    let mut header = String::new();
    while reader.read_line(&mut header)? > 0 && header.trim_end() != "" {
        header.clear();
    }
    if !on_this_network(peer.ip()) {
        return respond(&mut s, 403, "text/plain", b"not on this network");
    }
    let mut parts = line.split_whitespace();
    let (method, path) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""));
    if method != "GET" {
        return respond(&mut s, 405, "text/plain", b"GET only");
    }
    let rest = path.strip_prefix("/sc64/maps/").unwrap_or("");
    let decoded = percent_decode(rest);
    let mut bits = decoded.splitn(2, '/');
    let folder = bits.next().unwrap_or("");
    let file = bits.next().unwrap_or("");
    let Some(files) = map_files(maps, folder) else { return respond(&mut s, 404, "text/plain", b"no such map here") };
    if file.is_empty() {
        let list: String = files.iter().map(|(n, size)| format!("{} {}\n", size, n)).collect();
        return respond(&mut s, 200, "text/plain; charset=utf-8", list.as_bytes());
    }
    if !files.iter().any(|(n, _)| n == file) {
        return respond(&mut s, 404, "text/plain", b"no such file in that map");
    }
    let bytes = fs::read(maps.join(folder).join(file))?;
    respond(&mut s, 200, "application/octet-stream", &bytes)
}

fn respond(s: &mut TcpStream, status: u16, kind: &str, body: &[u8]) -> std::io::Result<()> {
    let reason = match status { 200 => "OK", 403 => "Forbidden", 404 => "Not Found", _ => "Method Not Allowed" };
    write!(s, "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", status, reason, kind, body.len())?;
    s.write_all(body)?;
    s.flush()
}

pub fn percent_encode(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"._-()".contains(&b) { (b as char).to_string() } else { format!("%{:02X}", b) }).collect()
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn get(host: SocketAddr, path: &str, limit: u64) -> Result<Vec<u8>, String> {
    if !on_this_network(host.ip()) {
        return Err("that host isn't on this network".into());
    }
    let mut s = TcpStream::connect_timeout(&host, Duration::from_secs(4)).map_err(|e| format!("the host's launcher didn't answer: {}", e))?;
    s.set_read_timeout(Some(Duration::from_secs(30))).ok();
    write!(s, "GET {} HTTP/1.1\r\nHost: {}\r\nConnection: close\r\n\r\n", path, host).map_err(|e| e.to_string())?;
    let mut raw = Vec::new();
    s.take(limit + 4096).read_to_end(&mut raw).map_err(|e| e.to_string())?;
    let at = raw.windows(4).position(|w| w == b"\r\n\r\n").ok_or("the host's answer was cut short")?;
    let head = String::from_utf8_lossy(&raw[..at]).into_owned();
    let status: u16 = head.split_whitespace().nth(1).and_then(|x| x.parse().ok()).unwrap_or(0);
    let body = raw[at + 4..].to_vec();
    if status != 200 {
        return Err(format!("the host said {}: {}", status, String::from_utf8_lossy(&body).trim()));
    }
    Ok(body)
}

// Fetch the map `folder` from the host's launcher at `host` into `maps` (the player's maps folder): into a folder
// beside it first, put in place whole. Returns the files' count and bytes. A map already there is not replaced.
pub fn fetch(host: SocketAddr, folder: &str, maps: &Path) -> Result<(usize, u64), String> {
    if !plain_name(folder) {
        return Err(format!("not a map's folder name: {}", folder));
    }
    let to = maps.join(folder);
    if to.exists() {
        return Err(format!("{} is in your maps folder already", folder));
    }
    let index = get(host, &format!("/sc64/maps/{}/", percent_encode(folder)), 64 * 1024)?;
    let mut files = Vec::new();
    for line in String::from_utf8_lossy(&index).lines() {
        let Some((size, name)) = line.split_once(' ') else { continue };
        let size: u64 = size.parse().map_err(|_| "the host's list of files can't be read")?;
        if !plain_name(name) {
            return Err(format!("the host offered a file with a name we don't take: {}", name));
        }
        files.push((name.to_string(), size));
    }
    let total: u64 = files.iter().map(|(_, s)| s).sum();
    if files.is_empty() || files.len() > MAX_FILES || total > MAX_BYTES {
        return Err("the host's map is empty or too big to pass on".into());
    }
    fs::create_dir_all(maps).map_err(|e| e.to_string())?;
    let part = maps.join(format!("{}.part", folder));
    let _ = fs::remove_dir_all(&part);
    fs::create_dir_all(&part).map_err(|e| e.to_string())?;
    let result = (|| {
        for (name, size) in &files {
            let bytes = get(host, &format!("/sc64/maps/{}/{}", percent_encode(folder), percent_encode(name)), *size)?;
            if bytes.len() as u64 != *size {
                return Err(format!("{} came with {} bytes, not {}", name, bytes.len(), size));
            }
            fs::write(part.join(name), &bytes).map_err(|e| e.to_string())?;
        }
        sc64_online::place::rename(&part, &to).map_err(|e| e.to_string())
    })();
    if result.is_err() {
        let _ = fs::remove_dir_all(&part);
    }
    result.map(|_| (files.len(), total))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        for ok in ["SCMP_009", "My Map (v2)", "a.b-c_d", "x_scenario.lua"] {
            assert!(plain_name(ok), "{}", ok);
        }
        for bad in ["", "..", "a/b", "a\\b", ".hidden", "a..b", "c:", "x%y", &"a".repeat(121)] {
            assert!(!plain_name(bad), "{}", bad);
        }
        assert!(on_this_network("192.168.1.2".parse().unwrap()) && on_this_network("127.0.0.1".parse().unwrap()));
        assert!(!on_this_network("8.8.8.8".parse().unwrap()));
        assert_eq!(percent_decode(&percent_encode("My Map (v2)")), "My Map (v2)");
    }

    #[test]
    fn share_and_fetch() {
        let root = std::env::temp_dir().join(format!("sc64-mapshare-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let (host_maps, guest_maps) = (root.join("host"), root.join("guest"));
        let map = host_maps.join("My Map (v2)");
        fs::create_dir_all(&map).unwrap();
        fs::write(map.join("my_map_scenario.lua"), "ScenarioInfo = {}").unwrap();
        fs::write(map.join("my_map.scmap"), vec![7u8; 300_000]).unwrap();
        fs::write(map.join(".secret"), "no").unwrap();  // (a name we don't pass on)
        fs::create_dir_all(host_maps.join("NotAMap")).unwrap();
        fs::write(host_maps.join("NotAMap").join("readme.txt"), "x").unwrap();
        let server = serve(host_maps.clone(), SocketAddr::from((Ipv4Addr::LOCALHOST, 0))).unwrap();
        let at = SocketAddr::from((Ipv4Addr::LOCALHOST, server.port()));
        let (n, bytes) = fetch(at, "My Map (v2)", &guest_maps).unwrap();
        assert_eq!((n, bytes), (2, 300_000 + 17));
        assert_eq!(fs::read(guest_maps.join("My Map (v2)").join("my_map.scmap")).unwrap(), vec![7u8; 300_000]);
        assert!(!guest_maps.join("My Map (v2)").join(".secret").exists());
        assert!(fetch(at, "My Map (v2)", &guest_maps).unwrap_err().contains("already"));
        assert!(fetch(at, "NotAMap", &guest_maps).unwrap_err().contains("404"), "a folder without a scenario is no map");
        assert!(fetch(at, "../host", &guest_maps).is_err());
        assert!(get(at, "/sc64/maps/..%2Fhost/", 1000).is_err(), "no way out of the maps folder");
        assert!(get(at, "/etc/passwd", 1000).unwrap_err().contains("404"));
        drop(server);
        let _ = fs::remove_dir_all(&root);
    }
}
