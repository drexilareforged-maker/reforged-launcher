// (next launcher) The game's traffic sealed between the launchers, so that a relay (the main server's, or a remote one such as
// Moscow's) can drop or delay a packet but can neither read nor forge one.
// For each game the server gives each member, over HTTPS only (GET /api/v1/lobbies/{id}/relay), a key for every other member to send
// with and one to receive with (one key per ordered pair, so that a player can't write as another to a third). A game's packet
// (what the game sends to a peer's local port) is sealed with ChaCha20-Poly1305:
//   sealed = [gen u8][salt u32 LE][counter u64 LE][ciphertext][16-byte tag]      (29 bytes more than the packet)
//   nonce  = salt (4) + counter (8); associated data = [from u32 LE][to u32 LE][gen]
// The counter goes up by one for each packet to that peer. The receiver opens a packet, and only then counts it: a packet that
// fails to open (forged, changed, for another pair, another key) is dropped, and so is one whose counter it has seen or that is
// more than 128 behind the newest (a replay), before the game sees any of it. `gen` is the key's generation: the server makes a
// new key (generation + 1) for every pair with a player who comes back into a battle; the old one is kept for packets in flight.
// The salt is random for each launcher run: a launcher that starts over with the same key can't repeat a nonce, and its packets
// are dropped until it is given a new key (the server makes one at every start and every rejoin).
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{ChaCha20Poly1305, Nonce};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::Mutex;

/// The relay protocol this launcher speaks: sealed packets and the server's choice of relay (the server gives a game a remote
/// relay only when every member's launcher says it speaks at least the version it knows: stats.relay_proto)
pub const PROTO: u64 = 1;

/// The bytes sealing adds to a packet
pub const OVERHEAD: usize = 1 + 4 + 8 + 16;
const WINDOW: u64 = 128;

struct SendKey {
    gen: u8,
    key: [u8; 32],
    cipher: ChaCha20Poly1305,
    counter: u64,
}

struct RecvKey {
    gen: u8,
    key: [u8; 32],
    cipher: ChaCha20Poly1305,
    salt: Option<u32>,
    /// the newest counter opened, and the 128 before it (bit k: top - k seen)
    top: u64,
    seen: u128,
    started: bool,
}

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct SealCounts {
    pub sealed: u64,
    pub opened: u64,
    pub refused: u64,
    pub replayed: u64,
    pub no_key: u64,
}

pub struct Seal {
    me: i64,
    salt: u32,
    send: Mutex<HashMap<i64, SendKey>>,
    recv: Mutex<HashMap<i64, Vec<RecvKey>>>,
    counts: Mutex<SealCounts>,
}

fn random_u32() -> u32 {
    use std::hash::{BuildHasher, Hasher};
    // (std's hasher keys are random from the operating system)
    std::collections::hash_map::RandomState::new().build_hasher().finish() as u32
}

fn key_of(v: &Value) -> Option<(u8, [u8; 32])> {
    let gen = v["gen"].as_u64().filter(|g| (1..=255).contains(g))? as u8;
    let key: [u8; 32] = crate::api::unhex(v["key"].as_str()?)?.try_into().ok()?;
    Some((gen, key))
}

impl Seal {
    /// For member `me`, with the keys of the server's relay document `doc` ("send" and "recv": peer id -> { gen, key })
    pub fn new(me: i64, doc: &Value) -> Seal {
        let s = Seal { me, salt: random_u32(), send: Mutex::new(HashMap::new()), recv: Mutex::new(HashMap::new()), counts: Mutex::new(SealCounts::default()) };
        s.update(doc);
        s
    }

    /// A newer document (a player came back): new keys are taken; a key already held, with the same generation and bytes, is
    /// left as it is (its counter goes on); the generation before is kept for what is still in flight. True when a key was new.
    pub fn update(&self, doc: &Value) -> bool {
        let mut new = false;
        if let Some(o) = doc["send"].as_object() {
            let mut send = self.send.lock().unwrap();
            for (peer, v) in o {
                let (Ok(peer), Some((gen, key))) = (peer.parse::<i64>(), key_of(v)) else { continue };
                if send.get(&peer).map_or(false, |k| k.gen == gen && k.key == key) {
                    continue;
                }
                new = true;
                send.insert(peer, SendKey { gen, key, cipher: ChaCha20Poly1305::new((&key).into()), counter: 0 });
            }
        }
        if let Some(o) = doc["recv"].as_object() {
            let mut recv = self.recv.lock().unwrap();
            for (peer, v) in o {
                let (Ok(peer), Some((gen, key))) = (peer.parse::<i64>(), key_of(v)) else { continue };
                let list = recv.entry(peer).or_default();
                if list.iter().any(|k| k.gen == gen && k.key == key) {
                    continue;
                }
                new = true;
                list.retain(|k| k.gen != gen);
                list.push(RecvKey { gen, key, cipher: ChaCha20Poly1305::new((&key).into()), salt: None, top: 0, seen: 0, started: false });
                // (the two newest generations)
                list.sort_by_key(|k| std::cmp::Reverse(k.gen));
                list.truncate(2);
            }
        }
        new
    }

    pub fn counts(&self) -> SealCounts {
        *self.counts.lock().unwrap()
    }

    fn aad(from: i64, to: i64, gen: u8) -> [u8; 9] {
        let mut a = [0u8; 9];
        a[..4].copy_from_slice(&(from as u32).to_le_bytes());
        a[4..8].copy_from_slice(&(to as u32).to_le_bytes());
        a[8] = gen;
        a
    }

    fn nonce(salt: u32, counter: u64) -> [u8; 12] {
        let mut n = [0u8; 12];
        n[..4].copy_from_slice(&salt.to_le_bytes());
        n[4..].copy_from_slice(&counter.to_le_bytes());
        n
    }

    /// What the game sent to `to`, sealed; None when there is no key for that player (nothing is sent)
    pub fn seal(&self, to: i64, plain: &[u8]) -> Option<Vec<u8>> {
        let mut send = self.send.lock().unwrap();
        let Some(k) = send.get_mut(&to) else {
            self.counts.lock().unwrap().no_key += 1;
            return None;
        };
        let counter = k.counter;
        k.counter += 1;
        let aad = Self::aad(self.me, to, k.gen);
        let ct = k.cipher.encrypt(Nonce::from_slice(&Self::nonce(self.salt, counter)), Payload { msg: plain, aad: &aad }).ok()?;
        let mut out = Vec::with_capacity(13 + ct.len());
        out.push(k.gen);
        out.extend_from_slice(&self.salt.to_le_bytes());
        out.extend_from_slice(&counter.to_le_bytes());
        out.extend_from_slice(&ct);
        self.counts.lock().unwrap().sealed += 1;
        Some(out)
    }

    /// A packet the relay says is from `from`: the game's packet when it opens and is new, else None
    pub fn open(&self, from: i64, pkt: &[u8]) -> Option<Vec<u8>> {
        if pkt.len() < OVERHEAD {
            self.counts.lock().unwrap().refused += 1;
            return None;
        }
        let gen = pkt[0];
        let salt = u32::from_le_bytes(pkt[1..5].try_into().unwrap());
        let counter = u64::from_le_bytes(pkt[5..13].try_into().unwrap());
        let mut recv = self.recv.lock().unwrap();
        let Some(k) = recv.get_mut(&from).and_then(|l| l.iter_mut().find(|k| k.gen == gen)) else {
            self.counts.lock().unwrap().no_key += 1;
            return None;
        };
        // (cheap checks first: another run's salt, a counter already seen or too old)
        let stale = k.salt.map_or(false, |s| s != salt) || (k.started && (counter.saturating_add(WINDOW) <= k.top || (counter <= k.top && k.seen >> (k.top - counter) & 1 == 1)));
        if stale {
            self.counts.lock().unwrap().replayed += 1;
            return None;
        }
        let aad = Self::aad(from, self.me, gen);
        let Ok(plain) = k.cipher.decrypt(Nonce::from_slice(&Self::nonce(salt, counter)), Payload { msg: &pkt[13..], aad: &aad }) else {
            self.counts.lock().unwrap().refused += 1;
            return None;
        };
        // (only a packet that opened is counted: a forger can't move the window)
        k.salt = Some(salt);
        if !k.started {
            k.started = true;
            k.top = counter;
            k.seen = 1;
        } else if counter > k.top {
            let shift = counter - k.top;
            k.seen = if shift >= 128 { 0 } else { k.seen << shift };
            k.seen |= 1;
            k.top = counter;
        } else {
            k.seen |= 1u128 << (k.top - counter);
        }
        self.counts.lock().unwrap().opened += 1;
        Some(plain)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn hex(b: &[u8]) -> String {
        crate::api::hex(b)
    }

    /// A pair of launchers 1 and 2 with keys for each direction (and 3 for a third party)
    fn pair() -> (Seal, Seal) {
        let (k12, k21) = ([0x11u8; 32], [0x22u8; 32]);
        let a = Seal::new(1, &json!({ "send": { "2": { "gen": 1, "key": hex(&k12) } }, "recv": { "2": { "gen": 1, "key": hex(&k21) } } }));
        let b = Seal::new(2, &json!({ "send": { "1": { "gen": 1, "key": hex(&k21) } }, "recv": { "1": { "gen": 1, "key": hex(&k12) } } }));
        (a, b)
    }

    #[test]
    fn what_is_sealed_opens_once_and_only_for_the_pair() {
        let (a, b) = pair();
        let p = a.seal(2, b"the game's packet").unwrap();
        assert_eq!(p.len(), 17 + OVERHEAD);
        assert!(!p.windows(8).any(|w| w == b"the game"), "not readable");
        assert_eq!(b.open(1, &p).unwrap(), b"the game's packet");
        // the same packet again: a replay
        assert!(b.open(1, &p).is_none());
        assert_eq!(b.counts().replayed, 1);
        // the other direction works, and a packet of one direction is no use in the other
        let q = b.seal(1, b"reply").unwrap();
        assert!(b.open(1, &q).is_none(), "its own packet, as if from the peer");
        assert_eq!(a.open(2, &q).unwrap(), b"reply");
        // the relay says it is from somebody else: the associated data differs
        let r = a.seal(2, b"x").unwrap();
        assert!(b.open(3, &r).is_none());
        // no key for that player: nothing sent
        assert!(a.seal(9, b"x").is_none());
    }

    #[test]
    fn forged_changed_and_short_packets_are_refused_and_do_not_move_the_window() {
        let (a, b) = pair();
        let p = a.seal(2, b"hello").unwrap();
        // any one bit changed anywhere: refused
        for i in 0..p.len() {
            let mut t = p.clone();
            t[i] ^= 1;
            assert!(b.open(1, &t).is_none(), "byte {} changed", i);
        }
        // a forger without the key, with a huge counter: refused, and the real packet still opens after it
        let mut f = p.clone();
        f[5..13].copy_from_slice(&u64::MAX.to_le_bytes());
        assert!(b.open(1, &f).is_none());
        assert_eq!(b.open(1, &p).unwrap(), b"hello");
        // junk, empty, too short
        assert!(b.open(1, &[]).is_none() && b.open(1, &[0u8; 28]).is_none() && b.open(1, &[1u8; 200]).is_none());
        assert!(b.counts().refused > 10);
    }

    #[test]
    fn a_window_of_128_lets_late_packets_in_once_and_refuses_the_very_old() {
        let (a, b) = pair();
        let packets: Vec<Vec<u8>> = (0..300).map(|i| a.seal(2, &[i as u8]).unwrap()).collect();
        // out of order: 10, 5, 7, then far ahead
        assert!(b.open(1, &packets[10]).is_some());
        assert!(b.open(1, &packets[5]).is_some());
        assert!(b.open(1, &packets[7]).is_some());
        assert!(b.open(1, &packets[5]).is_none(), "5 twice");
        assert!(b.open(1, &packets[200]).is_some());
        assert!(b.open(1, &packets[50]).is_none(), "more than 128 behind 200");
        assert!(b.open(1, &packets[100]).is_some(), "100 behind: still inside the window");
        assert!(b.open(1, &packets[150]).is_some(), "within 128 and new");
        assert!(b.open(1, &packets[150]).is_none());
        assert!(b.open(1, &packets[10]).is_none(), "10 again, long gone from the window");
    }

    #[test]
    fn a_restarted_launcher_with_the_same_key_is_not_taken_for_the_old_one() {
        let (a, b) = pair();
        assert!(b.open(1, &a.seal(2, b"one").unwrap()).is_some());
        // launcher 1 starts over with the same key: its counter is 0 again, with another salt
        let a2 = Seal::new(1, &json!({ "send": { "2": { "gen": 1, "key": hex(&[0x11u8; 32]) } } }));
        let again = a2.seal(2, b"after the restart").unwrap();
        assert_ne!(again[1..5], a.seal(2, b"x").unwrap()[1..5], "another salt (a nonce is never repeated)");
        assert!(b.open(1, &again).is_none(), "dropped until a new key is given");
    }

    #[test]
    fn a_new_key_generation_replaces_the_old_and_the_old_one_still_opens_what_is_in_flight() {
        let (a, b) = pair();
        let old = a.seal(2, b"in flight").unwrap();
        // the server made new keys for the pair (generation 2), both launchers fetched them
        let (n12, n21) = ([0x33u8; 32], [0x44u8; 32]);
        a.update(&json!({ "send": { "2": { "gen": 2, "key": hex(&n12) } }, "recv": { "2": { "gen": 2, "key": hex(&n21) } } }));
        b.update(&json!({ "send": { "1": { "gen": 2, "key": hex(&n21) } }, "recv": { "1": { "gen": 2, "key": hex(&n12) } } }));
        let new = a.seal(2, b"new").unwrap();
        assert_eq!(new[0], 2);
        assert_eq!(b.open(1, &new).unwrap(), b"new");
        assert_eq!(b.open(1, &old).unwrap(), b"in flight");
        // the same document again changes nothing (the counter goes on)
        a.update(&json!({ "send": { "2": { "gen": 2, "key": hex(&n12) } } }));
        let next = a.seal(2, b"next").unwrap();
        assert_eq!(u64::from_le_bytes(next[5..13].try_into().unwrap()), 1);
        assert_eq!(b.open(1, &next).unwrap(), b"next");
        // generation 3 pushes generation 1 out: its packets no longer open
        b.update(&json!({ "recv": { "1": { "gen": 3, "key": hex(&[0x55u8; 32]) } } }));
        let old2 = {
            let a1 = Seal::new(1, &json!({ "send": { "2": { "gen": 1, "key": hex(&[0x11u8; 32]) } } }));
            a1.seal(2, b"very old").unwrap()
        };
        assert!(b.open(1, &old2).is_none());
    }

    /// What sealing costs a packet (measured on the machine this runs on, in a release build: `cargo test --release -- --nocapture`)
    #[test]
    fn what_sealing_costs() {
        let (a, b) = pair();
        let sizes = [64usize, 200, 1000];
        for size in sizes {
            let plain = vec![7u8; size];
            let n = 20_000;
            let t = std::time::Instant::now();
            let sealed: Vec<Vec<u8>> = (0..n).map(|_| a.seal(2, &plain).unwrap()).collect();
            let seal_ns = t.elapsed().as_nanos() as f64 / n as f64;
            let t = std::time::Instant::now();
            for s in &sealed {
                assert!(b.open(1, s).is_some());
            }
            let open_ns = t.elapsed().as_nanos() as f64 / n as f64;
            println!("sealing a {}-byte packet: seal {:.0} ns, open {:.0} ns, +{} bytes", size, seal_ns, open_ns, OVERHEAD);
            // (the game sends a few hundred packets a second: this is far under a millisecond a second)
            assert!(seal_ns < 100_000.0 && open_ns < 100_000.0);
        }
    }
}
