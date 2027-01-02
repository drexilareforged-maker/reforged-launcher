// The game's link through our server's relay (server/src/relay.rs), as FAF's ICE adapter gives the game a local
// port for each other player. The game's lobby socket (127.0.0.1:<game port>) is told that player N is at
// 127.0.0.1:<N's port>: what the game sends there goes to the relay labelled "for N", and what the relay brings
// "from N" is handed to the game from that same port, so the game sees each player at one address of this PC.
// One relay socket for everything: it binds with the member's ticket every 5 s, which also keeps a home router's
// mapping for it open, so nobody forwards a port.
// (next launcher) A game may go through a REMOTE relay (the server's choice at the launch: server/src/remote.rs) with this member's
// ticket there, and then the link also keeps its ticket bound at the main relay (the fallback), and the game's packets are
// sealed (seal.rs). It binds at the remote relay every 2 s, and a remote relay that is not heard from for FALLBACK_AFTER (its
// answer to a bind, or any packet) is given up for the main relay: from then on this link sends there. Its peers, still sending
// to the remote relay, hear this one's packets coming from the main relay (they are bound there too), see that they open, and go
// to the main relay themselves. The switch is for good (for that game).
use crate::seal::Seal;
use std::collections::HashMap;
use std::io;
use std::net::{Ipv4Addr, SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const MAGIC: &[u8; 2] = b"S6";
const BIND: u8 = 1;
const BOUND: u8 = 2;
const DATA: u8 = 3;
const FROM: u8 = 4;

/// How long a remote relay may be silent before the game goes to the main relay (binds go every 2 s, each answered)
pub const FALLBACK_AFTER: Duration = Duration::from_secs(8);
/// (relay3) What the page says when the remote relay went quiet and the main relay has never answered this PC
pub const UNREACHABLE_FALLBACK: &str = "The main server's relay has never answered this PC either: the other players will see you as disconnected";
/// (relay3) A held link (the main relay is no fallback for the whole game) also sends through the main relay for this long
/// after a packet came through it (a player whose remote route broke sends there: it must hear us there too)
pub const FOLLOW_FOR: Duration = Duration::from_secs(10);
/// So many packets of one player in a row that do not open: the keys held are old, not one packet forged or late
pub const UNOPENED_FEW: u32 = 3;
/// (relay3) The held link's lines
pub const HELD_BOTH: &str = "sending through the main server's relay too until the remote relay answers";
pub const HELD_BACK: &str = "The remote relay answers again: the game goes through it alone";
pub const HELD_NO_MAIN: &str = "The main server's relay doesn't answer this PC: the game waits for the remote relay to answer again";

/// A relay and this member's ticket there
#[derive(Clone, Copy, Debug)]
pub struct Route {
    pub addr: SocketAddr,
    pub ticket: [u8; 16],
}

struct Inner {
    relay: UdpSocket,
    /// [0] the relay in use first; [1] the main relay to fall back to (only when [0] is a remote relay)
    routes: Vec<Route>,
    seal: Option<Arc<Seal>>,
    game: SocketAddr,
    peers: Mutex<HashMap<i64, Arc<UdpSocket>>>,
    stop: AtomicBool,
    bound: [AtomicBool; 2],
    /// the route packets go to now
    current: AtomicUsize,
    started: Instant,
    /// milliseconds after `started` when the first route was last heard from
    heard_ms: AtomicU64,
    notes: Mutex<Vec<String>>,
    to_relay: AtomicU64,
    from_relay: AtomicU64,
    /// packets from the relay that did not open (sealed games)
    bad: AtomicU64,
    /// (relay3) held: the server said a member cannot reach the main relay, so it is no fallback for the game. The link never
    /// moves to it for good: while the remote relay is silent (FALLBACK_AFTER), or a packet came through the main relay in
    /// the last FOLLOW_FOR, it sends through both; as soon as both are over, through the remote relay alone again
    hold: bool,
    /// (relay3, held) milliseconds after `started` when a packet last came through the main relay (0: never)
    main_heard_ms: AtomicU64,
    /// (relay3, held) sending through both relays now
    both: AtomicBool,
    /// (relay3, held) the second copy of a packet sent through both relays (dropped as a replay: not counted as refused)
    copies: AtomicU64,
    /// each player's packets that did not open since their last one that did (keys.rs: many mean that the keys held are old)
    unopened: Mutex<HashMap<i64, u32>>,
    /// (TODO 356) per player: packets sent to them, had from them, and when the last one came (milliseconds after `started`)
    each: Mutex<HashMap<i64, (u64, u64, u64)>>,
}

#[derive(Clone)]
pub struct Link {
    inner: Arc<Inner>,
}

impl Link {
    /// The link for a member with `ticket`, to the relay at `relay_addr`, for the game's lobby port `game_port`. The plain
    /// format, as before the next launcher.
    pub fn start(relay_addr: SocketAddr, ticket: [u8; 16], game_port: u16) -> io::Result<Link> {
        Self::start_with(Route { addr: relay_addr, ticket }, None, None, game_port)
    }

    /// The same with the server's choice for this game: `first` the relay to use (a remote one, or the main relay), `fallback`
    /// the main relay with this member's ticket there when `first` is a remote one, and `seal` the keys when the game's
    /// traffic is sealed.
    pub fn start_with(first: Route, fallback: Option<Route>, seal: Option<Arc<Seal>>, game_port: u16) -> io::Result<Link> {
        Self::start_held(first, fallback, seal, game_port, false)
    }

    /// (relay3) The same, `hold` when the server says the main relay is no fallback for the whole game (see Inner.hold)
    pub fn start_held(first: Route, fallback: Option<Route>, seal: Option<Arc<Seal>>, game_port: u16, hold: bool) -> io::Result<Link> {
        // (a relay on this PC, the tests': this PC's loopback only, so that no firewall asks)
        let local = first.addr.ip().is_loopback() && fallback.map_or(true, |f| f.addr.ip().is_loopback());
        let relay = UdpSocket::bind((if local { Ipv4Addr::LOCALHOST } else { Ipv4Addr::UNSPECIFIED }, 0))?;
        relay.set_read_timeout(Some(Duration::from_millis(200)))?;
        let mut routes = vec![first];
        routes.extend(fallback);
        let inner = Arc::new(Inner {
            relay,
            routes,
            seal,
            game: SocketAddr::from((Ipv4Addr::LOCALHOST, game_port)),
            peers: Mutex::new(HashMap::new()),
            stop: AtomicBool::new(false),
            bound: [AtomicBool::new(false), AtomicBool::new(false)],
            current: AtomicUsize::new(0),
            started: Instant::now(),
            heard_ms: AtomicU64::new(0),
            notes: Mutex::new(Vec::new()),
            to_relay: AtomicU64::new(0),
            from_relay: AtomicU64::new(0),
            bad: AtomicU64::new(0),
            hold: hold && fallback.is_some(),
            main_heard_ms: AtomicU64::new(0),
            both: AtomicBool::new(false),
            copies: AtomicU64::new(0),
            unopened: Mutex::new(HashMap::new()),
            each: Mutex::new(HashMap::new()),
        });
        let link = Link { inner };
        {
            let l = link.clone();
            std::thread::Builder::new().name("sc64-relay-in".into()).spawn(move || l.relay_in())?;
        }
        {
            let l = link.clone();
            std::thread::Builder::new().name("sc64-relay-bind".into()).spawn(move || l.keep_bound())?;
        }
        Ok(link)
    }

    fn bind_packet(ticket: &[u8; 16]) -> Vec<u8> {
        let mut p = Vec::with_capacity(19);
        p.extend_from_slice(MAGIC);
        p.push(BIND);
        p.extend_from_slice(ticket);
        p
    }

    fn heard(&self) {
        self.inner.heard_ms.store(self.inner.started.elapsed().as_millis() as u64, Ordering::Relaxed);
    }

    pub(crate) fn note(&self, text: String) {
        self.inner.notes.lock().unwrap().push(text);
    }

    /// Goes to the main relay, for good: said once
    fn switch(&self, why: &str) {
        if self.inner.routes.len() > 1 && self.inner.current.compare_exchange(0, 1, Ordering::SeqCst, Ordering::SeqCst).is_ok() {
            self.note(format!("The relay switched to the main server: {}", why));
            // (relay3) a network that blocks the main server: its relay never answered this link's binds, so there is nothing
            // to fall back to; the other players' games see this one go quiet and drop it as a lost connection (their own
            // disconnect dialog, which ejects a quiet player by itself after a while), and this game goes on without them
            if !self.inner.bound[1].load(Ordering::Relaxed) {
                self.note(UNREACHABLE_FALLBACK.to_string());
            }
        }
    }

    fn keep_bound(&self) {
        let remote = self.inner.routes.len() > 1;
        let mut last: Vec<Option<Instant>> = vec![None; self.inner.routes.len()];
        while !self.inner.stop.load(Ordering::Relaxed) {
            for (i, route) in self.inner.routes.iter().enumerate() {
                // (twice a second until the relay answers, then every 5 s; a remote relay every 2 s, its answers show it is there)
                let steady = if i == 0 && remote { 2.0 } else { 5.0 };
                let every = if self.inner.bound[i].load(Ordering::Relaxed) || self.inner.started.elapsed() > Duration::from_secs(30) { steady } else { 0.5 };
                if last[i].map_or(true, |t| t.elapsed().as_secs_f64() >= every) {
                    let _ = self.inner.relay.send_to(&Self::bind_packet(&route.ticket), route.addr);
                    last[i] = Some(Instant::now());
                }
            }
            if remote && self.inner.hold {
                self.hold_step();
            } else if remote && self.inner.current.load(Ordering::Relaxed) == 0 {
                let silent = self.inner.started.elapsed().saturating_sub(Duration::from_millis(self.inner.heard_ms.load(Ordering::Relaxed)));
                if silent >= FALLBACK_AFTER {
                    self.switch(&format!("the remote relay was silent for {} s", silent.as_secs()));
                }
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    /// (relay3) A held link's choice, ten times a second: both relays while the remote one is silent or a player's packets
    /// came through the main one lately; the remote relay alone otherwise. Said when it changes.
    fn hold_step(&self) {
        let now_ms = self.inner.started.elapsed().as_millis() as u64;
        let silent = Duration::from_millis(now_ms.saturating_sub(self.inner.heard_ms.load(Ordering::Relaxed)));
        let main_ms = self.inner.main_heard_ms.load(Ordering::Relaxed);
        let followed = main_ms > 0 && Duration::from_millis(now_ms.saturating_sub(main_ms)) < FOLLOW_FOR;
        let both = silent >= FALLBACK_AFTER || followed;
        if both != self.inner.both.swap(both, Ordering::Relaxed) {
            if both {
                self.note(if silent >= FALLBACK_AFTER {
                    format!("The remote relay was silent for {} s: {}", silent.as_secs(), HELD_BOTH)
                } else {
                    format!("A player's packets came through the main server's relay: {}", HELD_BOTH)
                });
                if silent >= FALLBACK_AFTER && !self.inner.bound[1].load(Ordering::Relaxed) {
                    self.note(HELD_NO_MAIN.to_string());
                }
            } else {
                self.note(HELD_BACK.to_string());
            }
        }
    }

    /// (relay3) Sending through both relays now (a held link while the remote relay is silent)
    pub fn sending_both(&self) -> bool {
        self.inner.both.load(Ordering::Relaxed)
    }

    /// (relay3) Second copies dropped (a held link's packets through both relays)
    pub fn copies(&self) -> u64 {
        self.inner.copies.load(Ordering::Relaxed)
    }

    fn relay_in(&self) {
        let mut buf = [0u8; 2048];
        while !self.inner.stop.load(Ordering::Relaxed) {
            let (n, from) = match self.inner.relay.recv_from(&mut buf) {
                Ok(x) => x,
                Err(_) => continue,  // (the timeout, or Windows' report of an earlier unreachable send)
            };
            let Some(idx) = self.inner.routes.iter().position(|r| r.addr == from) else { continue };
            if n < 3 || &buf[..2] != MAGIC {
                continue;
            }
            if idx == 0 {
                self.heard();
            }
            match buf[2] {
                BOUND => self.inner.bound[idx].store(true, Ordering::Relaxed),
                FROM if n >= 7 => {
                    let peer = u32::from_le_bytes([buf[3], buf[4], buf[5], buf[6]]) as i64;
                    let opened;
                    let payload: &[u8] = match &self.inner.seal {
                        Some(s) => {
                            let replays = if self.inner.hold { s.counts().replayed } else { 0 };
                            match s.open(peer, &buf[7..n]) {
                                Some(p) => {
                                    self.inner.unopened.lock().unwrap().remove(&peer);
                                    opened = p;
                                    &opened
                                }
                                None => {
                                    // (relay3, held: a sender's second copy through the other relay is a replay of what
                                    // already came; it is dropped like any replay, and counted apart from the refused)
                                    if self.inner.hold && s.counts().replayed > replays {
                                        self.inner.copies.fetch_add(1, Ordering::Relaxed);
                                    } else {
                                        self.inner.bad.fetch_add(1, Ordering::Relaxed);
                                        let mut un = self.inner.unopened.lock().unwrap();
                                        // (a relay can name any player: the list stays short)
                                        if un.len() < 64 || un.contains_key(&peer) {
                                            *un.entry(peer).or_insert(0) += 1;
                                        }
                                    }
                                    continue;
                                }
                            }
                        }
                        None => &buf[7..n],
                    };
                    // (a packet that opened came through the main relay while this link still uses the remote one: the sender
                    // has gone to the main relay, so this link follows; relay3, held: it sends there too for a while)
                    if idx == 1 {
                        if self.inner.hold {
                            self.inner.main_heard_ms.store((self.inner.started.elapsed().as_millis() as u64).max(1), Ordering::Relaxed);
                        } else {
                            self.switch("a player's packets came through it");
                        }
                    }
                    if let Ok(sock) = self.peer_socket(peer) {
                        if sock.send_to(payload, self.inner.game).is_ok() {
                            self.inner.from_relay.fetch_add(1, Ordering::Relaxed);
                            let now = self.inner.started.elapsed().as_millis() as u64;
                            let mut each = self.inner.each.lock().unwrap();
                            let e = each.entry(peer).or_default();
                            e.1 += 1;
                            e.2 = now;
                        }
                    }
                }
                _ => {}
            }
        }
    }

    fn peer_socket(&self, peer: i64) -> io::Result<Arc<UdpSocket>> {
        let mut peers = self.inner.peers.lock().unwrap();
        if let Some(s) = peers.get(&peer) {
            return Ok(s.clone());
        }
        let sock = Arc::new(UdpSocket::bind((Ipv4Addr::LOCALHOST, 0))?);
        sock.set_read_timeout(Some(Duration::from_millis(200)))?;
        peers.insert(peer, sock.clone());
        let l = self.clone();
        let s = sock.clone();
        std::thread::Builder::new().name(format!("sc64-peer-{}", peer)).spawn(move || l.peer_out(peer, s))?;
        Ok(sock)
    }

    // what the game sends to `peer`'s local port goes to the relay for `peer`
    fn peer_out(&self, peer: i64, sock: Arc<UdpSocket>) {
        let mut buf = [0u8; 2048];
        let mut out = Vec::with_capacity(2048);
        while !self.inner.stop.load(Ordering::Relaxed) {
            let (n, from) = match sock.recv_from(&mut buf) {
                Ok(x) => x,
                Err(_) => continue,
            };
            if !from.ip().is_loopback() {
                continue;  // (only this PC's game)
            }
            let sealed;
            let payload: &[u8] = match &self.inner.seal {
                Some(s) => match s.seal(peer, &buf[..n]) {
                    Some(p) => {
                        sealed = p;
                        &sealed
                    }
                    None => continue,
                },
                None => &buf[..n],
            };
            self.inner.each.lock().unwrap().entry(peer).or_default().0 += 1;
            // (relay3, held: through both relays while the link says so; the same sealed packet, so the receiver takes it once)
            let current = self.inner.current.load(Ordering::Relaxed).min(self.inner.routes.len() - 1);
            let both = self.inner.hold && self.inner.both.load(Ordering::Relaxed);
            for (i, route) in self.inner.routes.iter().enumerate() {
                if i != current && !both {
                    continue;
                }
                out.clear();
                out.extend_from_slice(MAGIC);
                out.push(DATA);
                out.extend_from_slice(&route.ticket);
                out.extend_from_slice(&(peer as u32).to_le_bytes());
                out.extend_from_slice(payload);
                if self.inner.relay.send_to(&out, route.addr).is_ok() {
                    self.inner.to_relay.fetch_add(1, Ordering::Relaxed);
                }
            }
        }
    }

    /// The local port the game reaches player `peer` at (made the first time it's asked for).
    pub fn peer_port(&self, peer: i64) -> io::Result<u16> {
        Ok(self.peer_socket(peer)?.local_addr()?.port())
    }

    /// The relay in use has answered this link's ticket.
    pub fn bound(&self) -> bool {
        self.inner.bound[self.inner.current.load(Ordering::Relaxed).min(self.inner.routes.len() - 1)].load(Ordering::Relaxed)
    }

    /// Packets (to the relay, from the relay).
    pub fn counts(&self) -> (u64, u64) {
        (self.inner.to_relay.load(Ordering::Relaxed), self.inner.from_relay.load(Ordering::Relaxed))
    }

    /// (TODO 356) Per player, by their number: packets sent to them, had from them, and how long ago the last one came. A start
    /// that hangs because one player's packets stay away shows here whose.
    pub fn per_player(&self) -> String {
        let now = self.inner.started.elapsed().as_millis() as u64;
        let each = self.inner.each.lock().unwrap();
        let mut ids: Vec<_> = each.iter().collect();
        ids.sort();
        let parts: Vec<String> = ids.iter().map(|(id, (out, got, last))| {
            let ago = if *got == 0 { "never heard".to_string() } else { format!("heard {:.1} s ago", now.saturating_sub(*last) as f64 / 1000.0) };
            format!("{}: {} out, {} in, {}", id, out, got, ago)
        }).collect();
        parts.join("; ")
    }

    /// Packets from the relay that did not open (sealed games: forged, changed, replayed)
    pub fn refused(&self) -> u64 {
        self.inner.bad.load(Ordering::Relaxed)
    }

    /// A player's packets keep arriving that do not open with the keys held (UNOPENED_FEW in a row)
    pub fn unopened(&self) -> bool {
        self.inner.unopened.lock().unwrap().values().any(|n| *n >= UNOPENED_FEW)
    }

    /// Counted from nothing again: the keys were just fetched
    pub fn forget_unopened(&self) {
        self.inner.unopened.lock().unwrap().clear();
    }

    /// Whether the game now goes through the main relay although a remote relay was chosen
    pub fn fell_back(&self) -> bool {
        self.inner.routes.len() > 1 && self.inner.current.load(Ordering::Relaxed) == 1
    }

    /// Lines to tell the player or the log (a switch of relay), once each
    pub fn take_notes(&self) -> Vec<String> {
        std::mem::take(&mut *self.inner.notes.lock().unwrap())
    }

    pub fn stopped(&self) -> bool {
        self.inner.stop.load(Ordering::Relaxed)
    }

    pub fn stop(&self) {
        self.inner.stop.store(true, Ordering::Relaxed);
    }
}

/// A UDP port of this PC nobody uses now (for the game's lobby socket).
/// (0.23.20, TODO 284) Not one of the ports the system gives out by itself (Windows: 49152 and up, Linux: 32768 and up): the
/// game takes the port some seconds after it is looked up here, and Windows lets another program hold 127.0.0.1's side of it
/// beside the game. That program then gets every packet meant for the game, its own wake-ups too: the game never sent one
/// packet, its log looked right, and the host's start ended with "didn't connect in time". Tried on every address and on
/// 127.0.0.1, because Windows tells of neither holder when the other address is asked for; then as the game takes it
/// (ours_alone). The first try goes by this process's number: several of these started together don't choose the same port.
pub fn free_udp_port() -> io::Result<u16> {
    const FIRST: u32 = 20000;
    const COUNT: u32 = 12499; // (no common factor with 4, the step of Windows' process numbers)
    for i in 0..200 {
        let port = (FIRST + (std::process::id() % COUNT + i * 37) % COUNT) as u16;
        if [Ipv4Addr::UNSPECIFIED, Ipv4Addr::LOCALHOST].iter().all(|a| UdpSocket::bind((*a, port)).is_ok()) && ours_alone(port) {
            return Ok(port);
        }
    }
    Ok(UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0))?.local_addr()?.port())
}

/// (after TODO 284) Can this port be had as the game takes it: for itself alone (SO_EXCLUSIVEADDRUSE, all addresses)? A plain try
/// tells nothing of a program that holds the port on the PC's network address only, and the game could not start on it. When this
/// can't be asked at all (no socket, no such option), the plain tries count
#[cfg(windows)]
fn ours_alone(port: u16) -> bool {
    const AF_INET: i32 = 2;
    const SOCK_DGRAM: i32 = 2;
    const SOL_SOCKET: i32 = 0xffff;
    const SO_EXCLUSIVEADDRUSE: i32 = !4;
    #[link(name = "ws2_32")]
    extern "system" {
        fn socket(af: i32, kind: i32, protocol: i32) -> usize;
        fn setsockopt(s: usize, level: i32, name: i32, value: *const i32, len: i32) -> i32;
        fn bind(s: usize, addr: *const u8, len: i32) -> i32;
        fn closesocket(s: usize) -> i32;
    }
    // (a sockaddr_in: the family, the port in the network's order, 0.0.0.0)
    let mut addr = [0u8; 16];
    addr[..2].copy_from_slice(&(AF_INET as u16).to_ne_bytes());
    addr[2..4].copy_from_slice(&port.to_be_bytes());
    // SAFETY: plain calls with buffers that live through them; the socket is closed here. Winsock runs: free_udp_port has bound before
    unsafe {
        let s = socket(AF_INET, SOCK_DGRAM, 0);
        if s == usize::MAX {
            return true;
        }
        let ours = setsockopt(s, SOL_SOCKET, SO_EXCLUSIVEADDRUSE, &1, 4) != 0 || bind(s, addr.as_ptr(), 16) == 0;
        closesocket(s);
        ours
    }
}
#[cfg(not(windows))]
fn ours_alone(_port: u16) -> bool {
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::seal::Seal;
    use serde_json::json;

    /// TODO 284: the game's port is none the system gives out by itself, and one that another program holds, on every address
    /// or on 127.0.0.1 alone, is not chosen
    #[test]
    fn the_games_port_is_nobody_elses() {
        let a = free_udp_port().unwrap();
        let _one = UdpSocket::bind((Ipv4Addr::LOCALHOST, a)).unwrap();
        let b = free_udp_port().unwrap();
        let _all = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, b)).unwrap();
        let c = free_udp_port().unwrap();
        assert!([a, b, c].iter().all(|p| (20000..32499).contains(p)), "{} {} {}", a, b, c);
        assert!(a != b && b != c && a != c, "{} {} {}", a, b, c);
        // A program that holds the port on one address only, the network's among them, is seen: the game asks for the port for
        // itself alone and would not get it (here and not in a test beside this one: both would look at the same ports)
        // (this PC's address in its network: a UDP "connect" sends nothing; without a network that one is left out)
        let lan = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).and_then(|s| s.connect("192.0.2.1:9").and_then(|_| s.local_addr())).ok();
        let lan = lan.map(|a| a.ip()).filter(|a| !a.is_unspecified() && !a.is_loopback());
        println!("the network's address: {}", if lan.is_some() { "tried" } else { "none here" });
        for at in lan.into_iter().chain([Ipv4Addr::LOCALHOST.into(), Ipv4Addr::UNSPECIFIED.into()]) {
            let free = free_udp_port().unwrap();
            let held = UdpSocket::bind((at, free)).unwrap();
            let next = free_udp_port().unwrap();
            assert_ne!(next, free, "held on {}", if at.is_loopback() { "127.0.0.1" } else if at.is_unspecified() { "0.0.0.0" } else { "the network's address" });
            drop(held);
        }
    }

    /// A stand-in relay: answers BIND with BOUND (while `up`), and passes DATA between two bound tickets as FROM
    struct Relay {
        addr: SocketAddr,
        up: Arc<AtomicBool>,
        seen: Arc<AtomicU64>,
    }

    fn relay<const N: usize>(ids: [(u8, i64); N]) -> Relay {
        let s = UdpSocket::bind("127.0.0.1:0").unwrap();
        s.set_read_timeout(Some(Duration::from_millis(50))).unwrap();
        let addr = s.local_addr().unwrap();
        let (up, seen) = (Arc::new(AtomicBool::new(true)), Arc::new(AtomicU64::new(0)));
        let (u, sn) = (up.clone(), seen.clone());
        std::thread::spawn(move || {
            let mut bound: HashMap<i64, SocketAddr> = HashMap::new();
            let mut buf = [0u8; 2048];
            loop {
                let Ok((n, from)) = s.recv_from(&mut buf) else { continue };
                if !u.load(Ordering::Relaxed) || n < 19 || &buf[..2] != MAGIC {
                    continue;
                }
                sn.fetch_add(1, Ordering::Relaxed);
                let Some(&(_, me)) = ids.iter().find(|(t, _)| buf[3..19].iter().all(|b| b == t)) else { continue };
                bound.insert(me, from);
                if buf[2] == BIND {
                    let _ = s.send_to(&[b'S', b'6', BOUND], from);
                } else if buf[2] == DATA && n >= 23 {
                    let to = u32::from_le_bytes(buf[19..23].try_into().unwrap()) as i64;
                    if let Some(a) = bound.get(&to) {
                        let mut o = vec![b'S', b'6', FROM];
                        o.extend_from_slice(&(me as u32).to_le_bytes());
                        o.extend_from_slice(&buf[23..n]);
                        let _ = s.send_to(&o, a);
                    }
                }
            }
        });
        Relay { addr, up, seen }
    }

    /// A launcher's side: a link, and a stand-in game (its lobby socket) whose packets go through the link to `peer`
    struct Side {
        link: Link,
        game: UdpSocket,
        to_peer: SocketAddr,
    }

    fn side(first: Route, fb: Option<Route>, seal: Option<Arc<Seal>>, peer: i64) -> Side {
        side_held(first, fb, seal, peer, false)
    }

    fn side_held(first: Route, fb: Option<Route>, seal: Option<Arc<Seal>>, peer: i64, hold: bool) -> Side {
        let game = UdpSocket::bind("127.0.0.1:0").unwrap();
        game.set_read_timeout(Some(Duration::from_millis(300))).unwrap();
        let link = Link::start_held(first, fb, seal, game.local_addr().unwrap().port(), hold).unwrap();
        let port = link.peer_port(peer).unwrap();
        Side { link, game, to_peer: SocketAddr::from((Ipv4Addr::LOCALHOST, port)) }
    }

    fn exchange(a: &Side, b: &Side, text: &[u8]) -> bool {
        a.game.send_to(text, a.to_peer).unwrap();
        let mut buf = [0u8; 2048];
        matches!(b.game.recv_from(&mut buf), Ok((n, _)) if &buf[..n] == text)
    }

    fn got(b: &Side) -> Option<Vec<u8>> {
        let mut buf = [0u8; 2048];
        b.game.recv_from(&mut buf).ok().map(|(n, _)| buf[..n].to_vec())
    }

    fn seals() -> (Arc<Seal>, Arc<Seal>) {
        let (k12, k21) = (crate::api::hex(&[0x11u8; 32]), crate::api::hex(&[0x22u8; 32]));
        (
            Arc::new(Seal::new(1, &json!({ "send": { "2": { "gen": 1, "key": k12 } }, "recv": { "2": { "gen": 1, "key": k21 } } }))),
            Arc::new(Seal::new(2, &json!({ "send": { "1": { "gen": 1, "key": k21 } }, "recv": { "1": { "gen": 1, "key": k12 } } }))),
        )
    }

    #[test]
    fn a_sealed_game_through_a_remote_relay_goes_to_the_main_relay_when_the_remote_one_dies() {
        // tickets: remote 0xA1 (member 1), 0xA2 (member 2); main 0xB1, 0xB2
        let remote = relay([(0xA1, 1), (0xA2, 2)]);
        let main = relay([(0xB1, 1), (0xB2, 2)]);
        let (s1, s2) = seals();
        let a = side(Route { addr: remote.addr, ticket: [0xA1; 16] }, Some(Route { addr: main.addr, ticket: [0xB1; 16] }), Some(s1), 2);
        let b = side(Route { addr: remote.addr, ticket: [0xA2; 16] }, Some(Route { addr: main.addr, ticket: [0xB2; 16] }), Some(s2), 1);
        std::thread::sleep(Duration::from_millis(900));
        assert!(a.link.bound() && b.link.bound());
        // through the remote relay
        assert!(exchange(&a, &b, b"first"));
        assert!(exchange(&b, &a, b"and back"));
        assert!(main.seen.load(Ordering::Relaxed) >= 2, "both are bound at the main relay too");
        assert!(!a.link.fell_back() && !b.link.fell_back());
        // the remote relay dies
        remote.up.store(false, Ordering::Relaxed);
        let t = Instant::now();
        let mut through = false;
        while t.elapsed() < Duration::from_secs(14) {
            if exchange(&a, &b, b"are you there") {
                through = true;
                break;
            }
        }
        assert!(through, "the game goes on through the main relay");
        let took = t.elapsed();
        assert!(took < Duration::from_secs(13), "{:?}", took);
        assert!(a.link.fell_back(), "the sender gave the remote relay up");
        // the other follows by itself: it heard a sealed packet from the main relay, and now sends there too
        assert!(exchange(&b, &a, b"me too"));
        assert!(b.link.fell_back());
        assert!(exchange(&a, &b, b"still"));
        assert!(a.link.take_notes().iter().any(|n| n.contains("switched to the main server")));
        assert_eq!(a.link.refused() + b.link.refused(), 0);
        println!("fallback: the game was through the main relay {:?} after the remote relay stopped", took);
    }

    // (relay3) A member whose network blocks the main server (its fallback route never answers) plays through the remote
    // relay; when that dies, the other member goes on through the main relay, and this one's page says it has nothing to fall
    // back to (the other players' games then drop it as a lost connection: the game's own disconnect dialog)
    #[test]
    fn a_member_who_cannot_reach_the_main_relay_says_so_when_the_remote_one_dies() {
        let remote = relay([(0xA1, 1), (0xA2, 2)]);
        let main = relay([(0xB1, 1), (0xB2, 2)]);
        let blocked = UdpSocket::bind("127.0.0.1:0").unwrap();   // B's "main relay": takes the binds, never answers
        let (s1, s2) = seals();
        let a = side(Route { addr: remote.addr, ticket: [0xA1; 16] }, Some(Route { addr: main.addr, ticket: [0xB1; 16] }), Some(s1), 2);
        let b = side(Route { addr: remote.addr, ticket: [0xA2; 16] }, Some(Route { addr: blocked.local_addr().unwrap(), ticket: [0xB2; 16] }), Some(s2), 1);
        std::thread::sleep(Duration::from_millis(900));
        assert!(exchange(&a, &b, b"through the remote relay"));
        assert!(exchange(&b, &a, b"and back"));
        remote.up.store(false, Ordering::Relaxed);
        let t = Instant::now();
        while t.elapsed() < Duration::from_secs(14) && !(a.link.fell_back() && b.link.fell_back()) {
            let _ = exchange(&a, &b, b"are you there");
        }
        assert!(a.link.fell_back() && b.link.fell_back(), "both gave the remote relay up");
        assert!(!exchange(&a, &b, b"nothing reaches B now"));
        let (na, nb) = (a.link.take_notes(), b.link.take_notes());
        assert!(nb.iter().any(|n| n == UNREACHABLE_FALLBACK), "{:?}", nb);
        assert!(!na.iter().any(|n| n == UNREACHABLE_FALLBACK), "A reaches the main relay: {:?}", na);
        drop(blocked);
    }

    // (relay3: rewritten so that a lost datagram can't fail it, every check kept and made exact.) Cause of the old 1-in-10
    // failure: the test took UDP on this PC's loopback as lossless. Traced in failing runs: a legitimate datagram (member 1's
    // link to the stand-in relay, sent without error) never reached the relay, and the same packet sent again did; the seal's
    // counts were right every time (each forged, changed and replayed packet refused, in its own class, none handed to the
    // game). So the failures were a lost legitimate packet, or a count read before its packet came, never a forgery let through.
    // Now each injected packet is sent until the link has handled it (its class's count up by one, resent if lost), and
    // everything the game is handed in the whole test is checked to be exactly the real packets.
    #[test]
    fn what_a_relay_forges_or_replays_never_reaches_the_game() {
        let r = relay([(0xA1, 1), (0xA2, 2)]);
        let (s1, s2) = seals();
        let a = side(Route { addr: r.addr, ticket: [0xA1; 16] }, None, Some(s1.clone()), 2);
        let b = side(Route { addr: r.addr, ticket: [0xA2; 16] }, None, Some(s2.clone()), 1);
        std::thread::sleep(Duration::from_millis(900));
        let mut handed: Vec<Vec<u8>> = Vec::new();
        // the game is handed what it is handed: everything is kept, and checked at the end
        let mut take = |b: &Side, handed: &mut Vec<Vec<u8>>| {
            while let Some(p) = got(b) {
                handed.push(p);
            }
        };
        // a packet from member 1's game: sent until member 2's game has it (UDP may lose one)
        let through = |a: &Side, b: &Side, text: &[u8], handed: &mut Vec<Vec<u8>>| -> bool {
            for _ in 0..5 {
                a.game.send_to(text, a.to_peer).unwrap();
                if let Some(p) = got(b) {
                    handed.push(p.clone());
                    if p == text {
                        return true;
                    }
                }
            }
            false
        };
        assert!(through(&a, &b, b"real", &mut handed));
        // anything the relay sends is a datagram from the relay's address; what it can send is any bytes: a made-up packet
        // (no key), a real one changed on its way, a real one twice. A third party's datagram from another address is
        // ignored before it is looked at.
        let hostile = UdpSocket::bind("127.0.0.1:0").unwrap();
        let from_relay_for_b = |payload: &[u8]| {
            // member 1 "sends" these to member 2 through the stand-in relay (a DATA with member 1's ticket for member 2)
            let mut d = vec![b'S', b'6', DATA];
            d.extend_from_slice(&[0xA1; 16]);
            d.extend_from_slice(&2u32.to_le_bytes());
            d.extend_from_slice(payload);
            hostile.send_to(&d, r.addr).unwrap();
        };
        // `payload` through the relay until member 2's seal has counted it in `class` (resent if lost); the other classes and
        // the link's refused count move as `refused_more` says
        let inject = |payload: &[u8], class: fn(&crate::seal::SealCounts) -> u64, refused_more: u64| {
            let (before, refused) = (s2.counts(), b.link.refused());
            for _ in 0..10 {
                from_relay_for_b(payload);
                let t = Instant::now();
                while class(&s2.counts()) == class(&before) && t.elapsed() < Duration::from_millis(500) {
                    std::thread::sleep(Duration::from_millis(2));
                }
                if class(&s2.counts()) > class(&before) {
                    break;
                }
            }
            let after = s2.counts();
            assert_eq!(class(&after), class(&before) + 1, "handled once, in its class: {:?} -> {:?}", before, after);
            assert_eq!(after.opened + after.refused + after.replayed + after.no_key, before.opened + before.refused + before.replayed + before.no_key + 1, "and in no other class");
            assert_eq!(b.link.refused(), refused + refused_more);
        };
        let b_socket = b.link.inner.relay.local_addr().unwrap();
        hostile.send_to(&[&b"S6\x04"[..], &1u32.to_le_bytes(), &[9u8; 40]].concat(), b_socket).unwrap();
        take(&b, &mut handed);
        assert_eq!((b.link.refused(), s2.counts().opened), (0, 1), "not even looked at: not from the relay's address");
        // made up, without the key (its first byte, the key's generation, is one there is no key for)
        inject(&[7u8; 60], |c| c.no_key, 1);
        // a real packet (from member 1's own seal: the next counter) changed by one bit
        let real = s1.seal(2, b"changed on the way").unwrap();
        let mut bad = real.clone();
        bad[20] ^= 1;
        inject(&bad, |c| c.refused, 1);
        // an unchanged real packet, then the same again: the game gets it once, the copy is a replay
        let real = s1.seal(2, b"once").unwrap();
        inject(&real, |c| c.opened, 0);
        inject(&real, |c| c.replayed, 1);
        assert_eq!(b.link.refused(), 3, "the forged, the changed and the replayed");
        // and the game still works
        assert!(through(&a, &b, b"after all that", &mut handed));
        take(&b, &mut handed);
        // all the game was handed: the real packets, "once" exactly once, nothing forged or changed
        let ok: [&[u8]; 3] = [b"real", b"once", b"after all that"];
        assert!(handed.iter().all(|p| ok.contains(&p.as_slice())), "{:?}", handed);
        assert_eq!(handed.iter().filter(|p| p.as_slice() == b"once").count(), 1);
    }

    // (relay3) A held game (the server says a member cannot reach the main relay): A and C reach both relays, B only the remote
    // one. The remote relay goes silent for about 10 s, then answers again. A and C go on through the main relay meanwhile (both
    // relays, not for good); B is cut off for that time and says why; when the remote relay is back, every pair works again
    // through it alone, nobody stays on the main relay, and the second copies are not counted as refused.
    #[test]
    fn a_held_game_survives_a_remote_relay_silent_for_ten_seconds() {
        let remote = relay([(0xA1, 1), (0xA2, 2), (0xA3, 3)]);
        let main = relay([(0xB1, 1), (0xB3, 3)]);
        let blocked = UdpSocket::bind("127.0.0.1:0").unwrap();   // B's "main relay": takes the binds, never answers
        let key = |i: u8| crate::api::hex(&[i; 32]);
        // pair keys: k(from, to)
        let k = |f: u8, t: u8| key(f * 16 + t);
        let seal_for = |me: u8, others: [u8; 2]| {
            let mut send = serde_json::Map::new();
            let mut recv = serde_json::Map::new();
            for o in others {
                send.insert(o.to_string(), json!({ "gen": 1, "key": k(me, o) }));
                recv.insert(o.to_string(), json!({ "gen": 1, "key": k(o, me) }));
            }
            Arc::new(Seal::new(me as i64, &json!({ "send": send, "recv": recv })))
        };
        let (sa, sb, sc) = (seal_for(1, [2, 3]), seal_for(2, [1, 3]), seal_for(3, [1, 2]));
        let rm = |t: u8| Route { addr: remote.addr, ticket: [t; 16] };
        let a = side_held(rm(0xA1), Some(Route { addr: main.addr, ticket: [0xB1; 16] }), Some(sa), 2, true);
        let b = side_held(rm(0xA2), Some(Route { addr: blocked.local_addr().unwrap(), ticket: [0xB2; 16] }), Some(sb), 1, true);
        let c = side_held(rm(0xA3), Some(Route { addr: main.addr, ticket: [0xB3; 16] }), Some(sc), 1, true);
        // A's link also to C (3) and C's to B (2)
        let a_to_c = SocketAddr::from((Ipv4Addr::LOCALHOST, a.link.peer_port(3).unwrap()));
        let c_to_b = SocketAddr::from((Ipv4Addr::LOCALHOST, c.link.peer_port(2).unwrap()));
        let b_to_c = SocketAddr::from((Ipv4Addr::LOCALHOST, b.link.peer_port(3).unwrap()));
        let say = |from: &Side, to_port: SocketAddr, to: &Side, text: &[u8]| -> bool {
            for _ in 0..3 {
                from.game.send_to(text, to_port).unwrap();
                let t = Instant::now();
                while t.elapsed() < Duration::from_millis(400) {
                    if let Some(p) = got(to) {
                        if p == text {
                            return true;
                        }
                    }
                }
            }
            false
        };
        std::thread::sleep(Duration::from_millis(900));
        assert!(say(&a, a.to_peer, &b, b"a to b") && say(&b, b.to_peer, &a, b"b to a") && say(&a, a_to_c, &c, b"a to c") && say(&c, c_to_b, &b, b"c to b"));
        assert!(!a.link.sending_both() && !b.link.sending_both() && !c.link.sending_both());
        // the remote relay is silent for about 10 s
        remote.up.store(false, Ordering::Relaxed);
        let t = Instant::now();
        while t.elapsed() < Duration::from_secs(12) && !(a.link.sending_both() && b.link.sending_both() && c.link.sending_both()) {
            std::thread::sleep(Duration::from_millis(100));
        }
        let took = t.elapsed();
        assert!(a.link.sending_both() && c.link.sending_both() && b.link.sending_both(), "after {:?}", took);
        assert!(took >= Duration::from_secs(7) && took < Duration::from_secs(11), "{:?}", took);
        // A and C go on through the main relay; nothing reaches B (its main relay does not answer)
        assert!(say(&a, a_to_c, &c, b"a to c, the remote relay silent"));
        assert!(!say(&a, a.to_peer, &b, b"a to b, the remote relay silent"));
        assert!(!a.link.fell_back() && !c.link.fell_back(), "never for good");
        std::thread::sleep(Duration::from_millis(10_000u64.saturating_sub(t.elapsed().as_millis() as u64)));
        // the remote relay answers again: back to it alone within a couple of seconds (binds every 2 s), and every pair works
        remote.up.store(true, Ordering::Relaxed);
        let t2 = Instant::now();
        while t2.elapsed() < Duration::from_secs(5) && (a.link.sending_both() || b.link.sending_both() || c.link.sending_both()) {
            std::thread::sleep(Duration::from_millis(100));
        }
        // (A and C heard each other through the main relay in the last FOLLOW_FOR: they keep sending there too until it is over)
        let t3 = Instant::now();
        while t3.elapsed() < FOLLOW_FOR + Duration::from_secs(2) && (a.link.sending_both() || c.link.sending_both()) {
            std::thread::sleep(Duration::from_millis(100));
        }
        assert!(!a.link.sending_both() && !b.link.sending_both() && !c.link.sending_both(), "through the remote relay alone again");
        assert!(say(&a, a.to_peer, &b, b"a to b again") && say(&b, b.to_peer, &a, b"b to a again") && say(&b, b_to_c, &c, b"b to c again") && say(&c, c_to_b, &b, b"c to b again") && say(&a, a_to_c, &c, b"a to c again"));
        let (na, nb) = (a.link.take_notes(), b.link.take_notes());
        assert!(na.iter().any(|n| n.starts_with("The remote relay was silent for") && n.ends_with(HELD_BOTH)), "{:?}", na);
        assert!(na.iter().any(|n| n == HELD_BACK) && nb.iter().any(|n| n == HELD_BACK), "{:?} {:?}", na, nb);
        assert!(nb.iter().any(|n| n == HELD_NO_MAIN) && !na.iter().any(|n| n == HELD_NO_MAIN), "{:?} {:?}", na, nb);
        assert_eq!(a.link.refused() + b.link.refused() + c.link.refused(), 0, "the second copies are not refusals");
        println!("held: both relays after {:?}; back to the remote relay alone {:?} after it answered", took, t2.elapsed());
        drop(blocked);
    }

    #[test]
    fn the_plain_link_is_as_before() {
        let r = relay([(0xA1, 1), (0xA2, 2)]);
        let a = side(Route { addr: r.addr, ticket: [0xA1; 16] }, None, None, 2);
        let b = side(Route { addr: r.addr, ticket: [0xA2; 16] }, None, None, 1);
        std::thread::sleep(Duration::from_millis(700));
        assert!(exchange(&a, &b, b"plain bytes"));
        assert!(!a.link.fell_back());
    }
}
