// Launcher 0.12.0's online helpers (2026-12-01): an online game's live replay sent as it grows and followed by a
// watcher, its result reported for the ratings (server/src/games.rs), and the connection test's relay ping.
use crate::api::Api;
use serde_json::{json, Value};
use std::io::{Read, Seek, SeekFrom, Write};
use std::net::{SocketAddr, UdpSocket};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

/// How often a playing launcher sends its game's replay so far
pub const LIVE_EVERY: Duration = Duration::from_secs(10);
/// How often a watcher's launcher asks for more
pub const FOLLOW_EVERY: Duration = Duration::from_secs(5);
/// (0.13.0) While a player comes back into the battle: how often the others send, and the comer asks
pub const REJOIN_EVERY: Duration = Duration::from_secs(1);

fn url_escape(text: &str) -> String {
    text.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{:02X}", b) }).collect()
}

/// The bytes of `file` from `from` on (as far as it has been written).
fn read_from(file: &Path, from: u64) -> std::io::Result<Vec<u8>> {
    let mut f = std::fs::File::open(file)?;
    f.seek(SeekFrom::Start(from))?;
    let mut out = Vec::new();
    f.take(8 * 1024 * 1024).read_to_end(&mut out)?;
    Ok(out)
}

/// An online game's replay sent to the server as the game writes it, for watchers (server/src/live.rs): the newest
/// replay file in `dir` begun after `since`, every LIVE_EVERY, until `finish` (its last part, marked as the end).
pub struct LiveSender {
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
    pub sent: Arc<Mutex<u64>>,
    hurry_until: Arc<Mutex<Option<Instant>>>,
}

impl LiveSender {
    pub fn start(api: Api, token: String, game: String, dir: PathBuf, since: SystemTime) -> LiveSender {
        let stop = Arc::new(AtomicBool::new(false));
        let sent = Arc::new(Mutex::new(0u64));
        let hurry_until: Arc<Mutex<Option<Instant>>> = Arc::new(Mutex::new(None));
        let (s, n, h) = (stop.clone(), sent.clone(), hurry_until.clone());
        let thread = std::thread::Builder::new()
            .name("sc64-live-send".into())
            .spawn(move || {
                let mut offset = 0u64;
                let mut file: Option<PathBuf> = None;
                let mut refused = false;
                loop {
                    let last = s.load(Ordering::Relaxed);
                    if file.is_none() {
                        file = crate::session::newest_replay(&dir, since);
                    }
                    if let (Some(f), false) = (&file, refused) {
                        // (the file as it is; a last round marked as the end)
                        loop {
                            let Ok(bytes) = read_from(f, offset) else { break };
                            if bytes.is_empty() && !last {
                                break;
                            }
                            let more = bytes.len() == 8 * 1024 * 1024;
                            let end = last && !more;
                            match api.post_bytes(&format!("/api/v1/live/{}?offset={}{}", url_escape(&game), offset, if end { "&end=1" } else { "" }), &token, &bytes) {
                                Ok(v) => {
                                    offset = v["have"].as_u64().unwrap_or(offset + bytes.len() as u64).max(offset);
                                    *n.lock().unwrap() = offset;
                                }
                                Err(e) => {
                                    // ("send from N": the server's stream is elsewhere; anything else: no live replay for this game)
                                    match e.strip_prefix("send from ").and_then(|x| x.trim().parse::<u64>().ok()) {
                                        Some(at) if at != offset => offset = at,
                                        _ => refused = true,
                                    }
                                    break;
                                }
                            }
                            if !more {
                                break;
                            }
                        }
                    }
                    if last {
                        return;
                    }
                    // (every LIVE_EVERY; every REJOIN_EVERY while a player comes back: they need the newest beats)
                    let hurried = h.lock().unwrap().map_or(false, |t| Instant::now() < t);
                    let until = Instant::now() + if hurried { REJOIN_EVERY } else { LIVE_EVERY };
                    while Instant::now() < until && !s.load(Ordering::Relaxed) {
                        std::thread::sleep(Duration::from_millis(100));
                    }
                }
            })
            .ok();
        LiveSender { stop, thread, sent, hurry_until }
    }

    /// (0.13.0) Send every REJOIN_EVERY for `long`: a player is coming back into the battle.
    pub fn hurry(&self, long: Duration) {
        *self.hurry_until.lock().unwrap() = Some(Instant::now() + long);
    }

    /// The last part sent, marked as the end; waits for it.
    pub fn finish(mut self) -> u64 {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
        let n = *self.sent.lock().unwrap();
        n
    }
}

/// What a game was told of each army's end (its GPGNet GameResult: army, result, the army's name), in the order told.
#[derive(Default, Clone)]
pub struct Results {
    pub list: Vec<Value>,
}

impl Results {
    pub fn add(&mut self, army: &str, result: &str, name: &str) {
        let Ok(army) = army.trim().parse::<i64>() else { return };
        let word = result.split_whitespace().next().unwrap_or("").to_ascii_lowercase();
        if army <= 0 || !["victory", "defeat", "draw"].contains(&word.as_str()) {
            return;
        }
        if self.list.iter().any(|r| r["army"].as_i64() == Some(army)) {
            return;
        }
        let seq = self.list.len() as i64 + 1;
        self.list.push(json!({ "army": army, "result": word, "seq": seq, "name": name }));
    }

    /// Sent to the server for game `game` (its lobby's game id), with the replay's length. The server's verdict:
    /// { status, rated, why }.
    pub fn report(&self, api: &Api, token: &str, game: &str, beats: u32) -> Result<Value, String> {
        api.call("POST", &format!("/api/v1/games/{}/result", url_escape(game)), Some(token), Some(&json!({ "results": self.list, "beats": beats })))
    }
}

/// A replay file's length in beats (ten a second); 0 when it can't be read.
pub fn replay_beats(file: &Path) -> u32 {
    let Ok(bytes) = std::fs::read(file) else { return 0 };
    sc64_replay::header(&bytes).map(|h| sc64_replay::stream(&bytes, h.stream_offset).beats).unwrap_or(0)
}

/// A live game followed into `file` (its replay so far, as the server lets watchers have it), until it ends or
/// `stop`. The game plays the file as it grows (moho64ui --replay-live). Returns when the whole game is in the file.
pub fn follow_live(api: &Api, token: &str, game: &str, file: &Path, stop: &AtomicBool, said: impl FnMut(u64, bool)) -> Result<(), String> {
    follow_live_as(api, token, game, file, stop, None, said)
}

/// (0.13.0) follow_live, and `rejoin` (this player's id): as a player of that battle coming back into it (all of it at
/// once, no delay, asked for every REJOIN_EVERY). While the stream is still this player's own file (theirs was the
/// first, and their old game played on alone for a moment after they left: its last beats are not the battle's), none
/// of it is taken: another player's file takes it over (server/src/live.rs), and it is taken from that one.
pub fn follow_live_as(api: &Api, token: &str, game: &str, file: &Path, stop: &AtomicBool, rejoin_as: Option<i64>, mut said: impl FnMut(u64, bool)) -> Result<(), String> {
    let rejoin = rejoin_as.is_some();
    let mut have = std::fs::metadata(file).map(|m| m.len()).unwrap_or(0);
    let mut out = std::fs::OpenOptions::new().create(true).append(true).open(file).map_err(|e| format!("{}: {}", file.display(), e))?;
    let mut failures = 0;
    while !stop.load(Ordering::Relaxed) {
        match api.get_bytes(&format!("/api/v1/live/{}?from={}{}", url_escape(game), have, if rejoin { "&rejoin=1" } else { "" }), Some(token), &["x-live-total", "x-live-ended", "x-live-sender"]) {
            Ok((bytes, heads)) => {
                failures = 0;
                if let Some(me) = rejoin_as {
                    if heads.get(2).and_then(|t| t.parse::<i64>().ok()) == Some(me) {
                        std::thread::sleep(Duration::from_millis(500));
                        continue; // (still this player's own file: wait for another player's)
                    }
                }
                if !bytes.is_empty() {
                    out.write_all(&bytes).map_err(|e| format!("{}: {}", file.display(), e))?;
                    out.flush().ok();
                    have += bytes.len() as u64;
                }
                let ended = heads.get(1).map_or(false, |h| h == "1");
                said(have, ended);
                // (a player coming back follows until their game is done: a stream "ended" by a leaver's game goes on
                // once another player's takes it over)
                if ended && !rejoin {
                    return Ok(());
                }
                if heads.first().and_then(|t| t.parse::<u64>().ok()).map_or(false, |t| t > have) {
                    continue; // (more is there now: no wait)
                }
            }
            Err(e) => {
                failures += 1;
                if failures > 12 || e.contains("isn't live") {
                    return Err(e);
                }
            }
        }
        let until = Instant::now() + if rejoin { REJOIN_EVERY } else { FOLLOW_EVERY };
        while Instant::now() < until && !stop.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(200));
        }
    }
    Ok(())
}

/// The relay's echo, `count` times `gap` apart (server/src/relay.rs PING): the round trips that came back, in ms.
pub fn relay_ping(relay: SocketAddr, count: usize, gap: Duration) -> Result<Vec<f64>, String> {
    let s = UdpSocket::bind(if relay.is_ipv4() { "0.0.0.0:0" } else { "[::]:0" }).map_err(|e| format!("no UDP port for the test: {}", e))?;
    s.set_read_timeout(Some(Duration::from_millis(50))).ok();
    let start = Instant::now();
    let mut sent_at = vec![None; count];
    let mut rtts = Vec::new();
    let mut buf = [0u8; 64];
    let mut next = 0usize;
    let deadline = start + gap * count as u32 + Duration::from_secs(2);
    while Instant::now() < deadline && rtts.len() < count {
        if next < count && Instant::now() >= start + gap * next as u32 {
            let mut p = [0u8; 11];
            p[..3].copy_from_slice(b"S6\x05");
            p[3..].copy_from_slice(&(next as u64).to_le_bytes());
            if s.send_to(&p, relay).is_ok() {
                sent_at[next] = Some(Instant::now());
            }
            next += 1;
        }
        if let Ok((n, _)) = s.recv_from(&mut buf) {
            if n == 11 && &buf[..3] == b"S6\x06" {
                let k = u64::from_le_bytes(buf[3..11].try_into().unwrap()) as usize;
                if let Some(Some(t)) = sent_at.get(k) {
                    rtts.push(t.elapsed().as_secs_f64() * 1000.0);
                    sent_at[k] = None;
                }
            }
        }
    }
    Ok(rtts)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn results_kept_once_each_in_order() {
        let mut r = Results::default();
        r.add("2", "defeat", "Bob");
        r.add("2", "defeat", "Bob");
        r.add("1", "victory 10", "Alice");
        r.add("x", "victory", "?");
        r.add("3", "score 5", "?");
        assert_eq!(r.list.len(), 2);
        assert_eq!((r.list[1]["army"].as_i64(), r.list[1]["result"].as_str(), r.list[1]["seq"].as_i64()), (Some(1), Some("victory"), Some(2)));
    }

    #[test]
    fn relay_ping_against_a_local_echo() {
        let echo = UdpSocket::bind("127.0.0.1:0").unwrap();
        let addr = echo.local_addr().unwrap();
        std::thread::spawn(move || {
            let mut buf = [0u8; 64];
            for _ in 0..5 {
                let (n, from) = echo.recv_from(&mut buf).unwrap();
                let mut p = buf[..n].to_vec();
                p[2] = 6;
                echo.send_to(&p, from).unwrap();
            }
        });
        let rtts = relay_ping(addr, 5, Duration::from_millis(10)).unwrap();
        assert_eq!(rtts.len(), 5);
        assert!(rtts.iter().all(|r| *r < 1000.0));
    }
}
