// The game's link through our server's relay (server/src/relay.rs), as FAF's ICE adapter gives the game a local
// port for each other player. The game's lobby socket (127.0.0.1:<game port>) is told that player N is at
// 127.0.0.1:<N's port>: what the game sends there goes to the relay labelled "for N", and what the relay brings
// "from N" is handed to the game from that same port, so the game sees each player at one address of this PC.
// One relay socket for everything: it binds with the member's ticket every 5 s, which also keeps a home router's
// mapping for it open, so nobody forwards a port.
use std::collections::HashMap;
use std::io;
use std::net::{Ipv4Addr, SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const MAGIC: &[u8; 2] = b"S6";
const BIND: u8 = 1;
const BOUND: u8 = 2;
const DATA: u8 = 3;
const FROM: u8 = 4;

struct Inner {
    relay: UdpSocket,
    relay_addr: SocketAddr,
    ticket: [u8; 16],
    game: SocketAddr,
    peers: Mutex<HashMap<i64, Arc<UdpSocket>>>,
    stop: AtomicBool,
    bound: AtomicBool,
    to_relay: AtomicU64,
    from_relay: AtomicU64,
}

#[derive(Clone)]
pub struct Link {
    inner: Arc<Inner>,
}

impl Link {
    /// The link for a member with `ticket`, to the relay at `relay_addr`, for the game's lobby port `game_port`.
    pub fn start(relay_addr: SocketAddr, ticket: [u8; 16], game_port: u16) -> io::Result<Link> {
        // (a relay on this PC, the tests': this PC's loopback only, so that no firewall asks)
        let relay = UdpSocket::bind((if relay_addr.ip().is_loopback() { Ipv4Addr::LOCALHOST } else { Ipv4Addr::UNSPECIFIED }, 0))?;
        relay.set_read_timeout(Some(Duration::from_millis(200)))?;
        let inner = Arc::new(Inner {
            relay,
            relay_addr,
            ticket,
            game: SocketAddr::from((Ipv4Addr::LOCALHOST, game_port)),
            peers: Mutex::new(HashMap::new()),
            stop: AtomicBool::new(false),
            bound: AtomicBool::new(false),
            to_relay: AtomicU64::new(0),
            from_relay: AtomicU64::new(0),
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

    fn bind_packet(&self) -> Vec<u8> {
        let mut p = Vec::with_capacity(19);
        p.extend_from_slice(MAGIC);
        p.push(BIND);
        p.extend_from_slice(&self.inner.ticket);
        p
    }

    fn keep_bound(&self) {
        let started = Instant::now();
        let mut last = None::<Instant>;
        while !self.inner.stop.load(Ordering::Relaxed) {
            // (twice a second until the relay answers, then every 5 s)
            let every = if self.inner.bound.load(Ordering::Relaxed) || started.elapsed() > Duration::from_secs(30) { 5.0 } else { 0.5 };
            if last.map_or(true, |t| t.elapsed().as_secs_f64() >= every) {
                let _ = self.inner.relay.send_to(&self.bind_packet(), self.inner.relay_addr);
                last = Some(Instant::now());
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    fn relay_in(&self) {
        let mut buf = [0u8; 2048];
        while !self.inner.stop.load(Ordering::Relaxed) {
            let (n, from) = match self.inner.relay.recv_from(&mut buf) {
                Ok(x) => x,
                Err(_) => continue,  // (the timeout, or Windows' report of an earlier unreachable send)
            };
            if from != self.inner.relay_addr || n < 3 || &buf[..2] != MAGIC {
                continue;
            }
            match buf[2] {
                BOUND => self.inner.bound.store(true, Ordering::Relaxed),
                FROM if n >= 7 => {
                    let peer = u32::from_le_bytes([buf[3], buf[4], buf[5], buf[6]]) as i64;
                    if let Ok(sock) = self.peer_socket(peer) {
                        if sock.send_to(&buf[7..n], self.inner.game).is_ok() {
                            self.inner.from_relay.fetch_add(1, Ordering::Relaxed);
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
            out.clear();
            out.extend_from_slice(MAGIC);
            out.push(DATA);
            out.extend_from_slice(&self.inner.ticket);
            out.extend_from_slice(&(peer as u32).to_le_bytes());
            out.extend_from_slice(&buf[..n]);
            if self.inner.relay.send_to(&out, self.inner.relay_addr).is_ok() {
                self.inner.to_relay.fetch_add(1, Ordering::Relaxed);
            }
        }
    }

    /// The local port the game reaches player `peer` at (made the first time it's asked for).
    pub fn peer_port(&self, peer: i64) -> io::Result<u16> {
        Ok(self.peer_socket(peer)?.local_addr()?.port())
    }

    /// The relay has answered this link's ticket.
    pub fn bound(&self) -> bool {
        self.inner.bound.load(Ordering::Relaxed)
    }

    /// Packets (to the relay, from the relay).
    pub fn counts(&self) -> (u64, u64) {
        (self.inner.to_relay.load(Ordering::Relaxed), self.inner.from_relay.load(Ordering::Relaxed))
    }

    pub fn stop(&self) {
        self.inner.stop.store(true, Ordering::Relaxed);
    }
}

/// A UDP port of this PC nobody uses now (for the game's lobby socket).
pub fn free_udp_port() -> io::Result<u16> {
    Ok(UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0))?.local_addr()?.port())
}
