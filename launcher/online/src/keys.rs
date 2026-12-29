// The keys of a sealed game, kept current while it runs. The server makes new keys for every pair with a player who comes back
// into the battle, and each launcher fetches them (GET /api/v1/lobbies/{id}/relay). Until 0.23.17 that was one call with no
// second try: when it failed, that pair of players stayed deaf to each other for good, and the whole battle stood still.
// Now a thread of the game's own asks until the keys are there, so the game's events never wait for it, and it also asks by
// itself when a player's packets keep arriving that do not open with the keys held (their "rejoin" news may have been lost).
use crate::api::Api;
use crate::link::Link;
use crate::seal::Seal;
use serde_json::Value;
use std::collections::HashSet;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// The pauses between tries (the last one again and again), and after a fetch made because packets did not open
#[derive(Clone)]
pub(crate) struct Waits {
    pub tries: Vec<Duration>,
    /// how long each try waits for its answer (the last one again and again): short at first, as a call on a choked network may
    /// hang while the next one is answered at once; longer later, for a line that is only slow
    pub answer: Vec<Duration>,
    /// a player's packets still do not open: the first pause until the next fetch; doubled while the server has nothing new
    pub unopened: Duration,
    pub unopened_most: Duration,
}

impl Default for Waits {
    fn default() -> Waits {
        let s = Duration::from_secs;
        Waits { tries: vec![s(1), s(1), s(2), s(3), s(5)], answer: vec![s(6), s(8), s(15), s(30)], unopened: s(5), unopened_most: s(30) }
    }
}

/// The players whose new keys are awaited ("rejoin": the server made them)
#[derive(Clone)]
pub(crate) struct Keys {
    wanted: Arc<Mutex<HashSet<i64>>>,
}

impl Keys {
    /// The thread that keeps `seal` current until `link` is stopped. What it has to say goes to the link's notes.
    pub fn keep(api: Api, token: String, lobby_id: u64, seal: Arc<Seal>, link: Link, waits: Waits) -> Keys {
        let keys = Keys { wanted: Arc::default() };
        let k = keys.clone();
        let _ = std::thread::Builder::new().name("sc64-keys".into()).spawn(move || k.run(&api, &token, lobby_id, &seal, &link, &waits));
        keys
    }

    /// `peer` came back into the battle: the new keys are fetched, now
    pub fn want(&self, peer: i64) {
        self.wanted.lock().unwrap().insert(peer);
    }

    fn run(&self, api: &Api, token: &str, lobby_id: u64, seal: &Seal, link: &Link, waits: &Waits) {
        let path = format!("/api/v1/lobbies/{}/relay", lobby_id);
        let mut failed = 0usize;
        let mut try_at = Instant::now();
        let (mut unopened_at, mut unopened_wait) = (Instant::now(), waits.unopened);
        while !link.stopped() {
            std::thread::sleep(Duration::from_millis(100));
            // (taken out before the call: a player who comes back during it is asked for again)
            let asked: HashSet<i64> = if Instant::now() >= try_at { std::mem::take(&mut *self.wanted.lock().unwrap()) } else { HashSet::new() };
            let unopened = asked.is_empty() && failed == 0 && Instant::now() >= unopened_at && link.unopened();
            if asked.is_empty() && !unopened {
                continue;
            }
            let limit = waits.answer.get(failed).or(waits.answer.last()).copied().unwrap_or(Duration::from_secs(8));
            let (missing, why, new) = match api.get_within(&path, Some(token), limit) {
                Ok(doc) => {
                    let new = seal.update(&doc);
                    let missing: HashSet<i64> = asked.iter().copied().filter(|p| !has_keys(&doc, *p)).collect();
                    (missing, "the server's answer has no keys for a player who came back".to_string(), new)
                }
                Err(e) => (asked.clone(), e, false),
            };
            if link.stopped() {
                return;
            }
            link.forget_unopened();
            unopened_wait = if new || !asked.is_empty() { waits.unopened } else { (unopened_wait * 2).min(waits.unopened_most) };
            unopened_at = Instant::now() + unopened_wait;
            if unopened && new {
                link.note("A player's packets did not open: the game's new keys were fetched".to_string());
            }
            if asked.is_empty() {
                continue;
            }
            if missing.is_empty() {
                if failed > 0 {
                    link.note(format!("The game's new keys are here (try {})", failed + 1));
                }
                failed = 0;
            } else {
                // (said once, not at every try)
                if failed == 0 {
                    link.note(format!("The game's new keys could not be fetched, trying again: {}", why));
                }
                self.wanted.lock().unwrap().extend(missing);
                try_at = Instant::now() + waits.tries.get(failed).or(waits.tries.last()).copied().unwrap_or(Duration::from_secs(1));
                failed += 1;
            }
        }
    }
}

fn has_keys(doc: &Value, peer: i64) -> bool {
    let p = peer.to_string();
    doc["send"][&p]["key"].is_string() && doc["recv"][&p]["key"].is_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::link::Route;
    use serde_json::json;
    use std::io::{BufRead, BufReader, Write};
    use std::net::{SocketAddr, UdpSocket};
    use std::sync::atomic::{AtomicU64, Ordering};

    fn quick() -> Waits {
        let ms = Duration::from_millis;
        Waits { tries: vec![ms(200), ms(200), ms(400)], answer: vec![ms(1000), ms(2000)], unopened: ms(400), unopened_most: ms(1600) }
    }

    // the keys player `me` is given for its pair with `other`, of generation `gen` (as the server's document)
    fn doc(me: u8, other: u8, gen: u8) -> Value {
        let key = |from: u8, to: u8| crate::api::hex(&[from * 16 + to + gen * 64; 32]);
        json!({ "sealed": true, "send": { other.to_string(): { "gen": gen, "key": key(me, other) } }, "recv": { other.to_string(): { "gen": gen, "key": key(other, me) } } })
    }

    // a stand-in server: `answer(n)` is its n-th answer (from 0), None a 500; and how many calls it had
    fn server(answer: impl Fn(u64) -> Option<Value> + Send + 'static) -> (Api, Arc<AtomicU64>) {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let api = Api::new(&format!("http://127.0.0.1:{}", l.local_addr().unwrap().port()), "").unwrap();
        let calls = Arc::new(AtomicU64::new(0));
        let c = calls.clone();
        std::thread::spawn(move || {
            for s in l.incoming() {
                let Ok(mut s) = s else { continue };
                let mut r = BufReader::new(s.try_clone().unwrap());
                let mut line = String::new();
                while r.read_line(&mut line).unwrap_or(0) > 2 {
                    line.clear();
                }
                let (code, body) = match answer(c.fetch_add(1, Ordering::SeqCst)) {
                    Some(v) => ("200 OK", v.to_string()),
                    None => ("500 Internal Server Error", "{}".to_string()),
                };
                let _ = s.write_all(format!("HTTP/1.1 {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}", code, body.len(), body).as_bytes());
            }
        });
        (api, calls)
    }

    // a stand-in relay for players 1 and 2, whose tickets are [1; 16] and [2; 16]
    fn relay() -> SocketAddr {
        let s = UdpSocket::bind("127.0.0.1:0").unwrap();
        let addr = s.local_addr().unwrap();
        std::thread::spawn(move || {
            let mut at: [Option<SocketAddr>; 3] = [None; 3];
            let mut buf = [0u8; 2048];
            loop {
                let Ok((n, from)) = s.recv_from(&mut buf) else { continue };
                if n < 19 {
                    continue;
                }
                let me = buf[3] as usize;
                at[me] = Some(from);
                if buf[2] == 1 {
                    let _ = s.send_to(b"S6\x02", from);
                } else if let Some(to) = at[3 - me] {
                    let _ = s.send_to(&[&b"S6\x04"[..], &(me as u32).to_le_bytes(), &buf[23..n]].concat(), to);
                }
            }
        });
        addr
    }

    struct Side {
        link: Link,
        seal: Arc<Seal>,
        game: UdpSocket,
        to_peer: SocketAddr,
    }

    fn side(relay: SocketAddr, me: u8, gen: u8) -> Side {
        let game = UdpSocket::bind("127.0.0.1:0").unwrap();
        game.set_read_timeout(Some(Duration::from_millis(50))).unwrap();
        let seal = Arc::new(Seal::new(me as i64, &doc(me, 3 - me, gen)));
        let link = Link::start_with(Route { addr: relay, ticket: [me; 16] }, None, Some(seal.clone()), game.local_addr().unwrap().port()).unwrap();
        let to_peer = SocketAddr::from(([127, 0, 0, 1], link.peer_port(3 - me as i64).unwrap()));
        Side { link, seal, game, to_peer }
    }

    // both games say something every 50 ms (as the game's own connector repeats itself) until each heard the other
    fn linked_within(a: &Side, b: &Side, most: Duration) -> bool {
        let (t, mut buf) = (Instant::now(), [0u8; 64]);
        let (mut ab, mut ba) = (false, false);
        while t.elapsed() < most && !(ab && ba) {
            a.game.send_to(b"hello", a.to_peer).unwrap();
            b.game.send_to(b"hello", b.to_peer).unwrap();
            ab |= b.game.recv_from(&mut buf).is_ok();
            ba |= a.game.recv_from(&mut buf).is_ok();
        }
        ab && ba
    }

    fn until(most: Duration, what: impl Fn() -> bool) -> bool {
        let t = Instant::now();
        while t.elapsed() < most {
            if what() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        false
    }

    // Player 1 came back (generation 2); player 2 holds generation 1. The stall of 28 Dec 2026: without the new keys the pair
    // stays deaf. The first two key calls fail; the third brings them, and the pair links.
    #[test]
    fn two_failed_key_calls_then_the_pair_links() {
        let r = relay();
        let (a, b) = (side(r, 1, 2), side(r, 2, 1));
        assert!(!linked_within(&a, &b, Duration::from_millis(1500)), "deaf on the old keys");
        b.link.forget_unopened();
        let (api, calls) = server(|n| (n >= 2).then(|| doc(2, 1, 2)));
        let keys = Keys::keep(api, "t".into(), 7, b.seal.clone(), b.link.clone(), quick());
        let t = Instant::now();
        keys.want(1);
        assert!(t.elapsed() < Duration::from_millis(50), "the game's events do not wait for it");
        assert!(linked_within(&a, &b, Duration::from_secs(8)), "the pair links once the keys are here");
        assert_eq!(calls.load(Ordering::SeqCst), 3);
        // said once when it failed, once when it worked
        let notes = b.link.take_notes();
        assert_eq!(notes.len(), 2, "{:?}", notes);
        assert!(notes[0].starts_with("The game's new keys could not be fetched") && notes[1] == "The game's new keys are here (try 3)", "{:?}", notes);
        // (and no more calls while everything opens)
        std::thread::sleep(Duration::from_millis(900));
        assert_eq!(calls.load(Ordering::SeqCst), 3);
        a.link.stop();
        b.link.stop();
    }

    // The news of the return never came to player 2: the packets that do not open have the keys fetched all the same
    #[test]
    fn packets_that_do_not_open_have_the_keys_fetched() {
        let r = relay();
        let (a, b) = (side(r, 1, 2), side(r, 2, 1));
        let (api, _) = server(|_| Some(doc(2, 1, 2)));
        let _keys = Keys::keep(api, "t".into(), 7, b.seal.clone(), b.link.clone(), quick());
        assert!(linked_within(&a, &b, Duration::from_secs(8)));
        assert!(b.link.take_notes().iter().any(|n| n.contains("did not open")));
        a.link.stop();
        b.link.stop();
    }

    // The server has nothing newer: packets that never open must not have it asked all the time, and the end of the game ends it
    #[test]
    fn a_server_with_nothing_new_is_asked_seldom_and_not_after_the_game() {
        let r = relay();
        let (a, b) = (side(r, 1, 2), side(r, 2, 1));
        let (api, calls) = server(|_| Some(doc(2, 1, 1)));
        let keys = Keys::keep(api, "t".into(), 7, b.seal.clone(), b.link.clone(), quick());
        assert!(!linked_within(&a, &b, Duration::from_secs(4)));
        // (at once, then after 0.8, 1.6 and 1.6 s)
        let n = calls.load(Ordering::SeqCst);
        assert!((2..=4).contains(&n), "{} calls in 4 s", n);
        b.link.stop();
        std::thread::sleep(Duration::from_millis(400));
        let n = calls.load(Ordering::SeqCst);
        keys.want(1);
        assert!(!until(Duration::from_millis(800), || calls.load(Ordering::SeqCst) > n), "the game is over");
        a.link.stop();
    }

    // The first call is taken and never answered (a choked network), the next one would be answered at once: the pair must not
    // stay deaf for as long as a call may take otherwise (45 s)
    #[test]
    fn a_key_call_that_hangs_is_given_up_soon() {
        let r = relay();
        let (a, b) = (side(r, 1, 2), side(r, 2, 1));
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let api = Api::new(&format!("http://127.0.0.1:{}", l.local_addr().unwrap().port()), "").unwrap();
        std::thread::spawn(move || {
            let mut held = Vec::new();
            for (i, mut s) in l.incoming().flatten().enumerate() {
                if i == 0 {
                    held.push(s);
                    continue;
                }
                let mut r = BufReader::new(s.try_clone().unwrap());
                let mut line = String::new();
                while r.read_line(&mut line).unwrap_or(0) > 2 {
                    line.clear();
                }
                let body = doc(2, 1, 2).to_string();
                let _ = s.write_all(format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}", body.len(), body).as_bytes());
            }
        });
        // (the launcher's own waits, not the quick ones)
        let keys = Keys::keep(api, "t".into(), 7, b.seal.clone(), b.link.clone(), Default::default());
        let t = Instant::now();
        keys.want(1);
        assert!(linked_within(&a, &b, Duration::from_secs(15)), "deaf for {:?}", t.elapsed());
        a.link.stop();
        b.link.stop();
    }

    // Two players come back at once; the first call fails, the second answer lacks one of them: asked until both are there
    #[test]
    fn two_returns_at_once_both_get_their_keys() {
        let r = relay();
        let b = side(r, 2, 1);
        let both = |third: bool| {
            let mut d = doc(2, 1, 2);
            if third {
                let e = doc(2, 3, 2);
                d["send"]["3"] = e["send"]["3"].clone();
                d["recv"]["3"] = e["recv"]["3"].clone();
            }
            d
        };
        let (api, calls) = server(move |n| (n > 0).then(|| both(n > 1)));
        let keys = Keys::keep(api, "t".into(), 7, b.seal.clone(), b.link.clone(), quick());
        keys.want(1);
        keys.want(3);
        assert!(until(Duration::from_secs(5), || b.seal.seal(3, b"x").map_or(false, |p| p[0] == 2)));
        assert_eq!(b.seal.seal(1, b"x").unwrap()[0], 2);
        std::thread::sleep(Duration::from_millis(900));
        assert_eq!(calls.load(Ordering::SeqCst), 3);
        b.link.stop();
    }
}
