// The GPGNet server the game connects to (the game's side: fork ui/net/gpgnet.h). One TCP stream on 127.0.0.1; each
// message a command and its arguments, little-endian: [u32 length][command] [u32 count] then for each argument
// [u8 type] and, type 0, an [i32]; type 1 or 2, [u32 length][bytes].
use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Clone, Debug, PartialEq)]
pub enum Arg {
    Int(i32),
    Str(String),
}

impl Arg {
    pub fn text(&self) -> String {
        match self {
            Arg::Int(i) => i.to_string(),
            Arg::Str(s) => s.clone(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Message {
    pub command: String,
    pub args: Vec<Arg>,
}

impl Message {
    pub fn new(command: &str, args: Vec<Arg>) -> Message {
        Message { command: command.to_string(), args }
    }
    pub fn arg(&self, i: usize) -> String {
        self.args.get(i).map(Arg::text).unwrap_or_default()
    }
}

pub fn encode(m: &Message) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&(m.command.len() as u32).to_le_bytes());
    out.extend_from_slice(m.command.as_bytes());
    out.extend_from_slice(&(m.args.len() as u32).to_le_bytes());
    for a in &m.args {
        match a {
            Arg::Int(i) => {
                out.push(0);
                out.extend_from_slice(&i.to_le_bytes());
            }
            Arg::Str(s) => {
                out.push(1);
                out.extend_from_slice(&(s.len() as u32).to_le_bytes());
                out.extend_from_slice(s.as_bytes());
            }
        }
    }
    out
}

fn read_u32(r: &mut impl Read) -> io::Result<u32> {
    let mut b = [0u8; 4];
    r.read_exact(&mut b)?;
    Ok(u32::from_le_bytes(b))
}

fn read_string(r: &mut impl Read, max: u32) -> io::Result<String> {
    let n = read_u32(r)?;
    if n > max {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "a string too long"));
    }
    let mut b = vec![0u8; n as usize];
    r.read_exact(&mut b)?;
    Ok(String::from_utf8_lossy(&b).into_owned())
}

pub fn read_message(r: &mut impl Read) -> io::Result<Message> {
    let command = read_string(r, 256)?;
    let count = read_u32(r)?;
    if count > 4096 {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "too many arguments"));
    }
    let mut args = Vec::with_capacity(count as usize);
    for _ in 0..count {
        let mut t = [0u8; 1];
        r.read_exact(&mut t)?;
        args.push(match t[0] {
            0 => Arg::Int(read_u32(r)? as i32),
            1 | 2 => Arg::Str(read_string(r, 1 << 20)?),
            _ => return Err(io::Error::new(io::ErrorKind::InvalidData, "an argument of no known type")),
        });
    }
    Ok(Message { command, args })
}

/// A listener on 127.0.0.1 for the game's link.
pub struct Server {
    listener: TcpListener,
}

#[derive(Clone)]
pub struct Conn {
    stream: Arc<Mutex<TcpStream>>,
}

impl Server {
    pub fn listen() -> io::Result<Server> {
        Ok(Server { listener: TcpListener::bind((Ipv4Addr::LOCALHOST, 0))? })
    }

    pub fn port(&self) -> u16 {
        self.listener.local_addr().map(|a| a.port()).unwrap_or(0)
    }

    /// The game's connection, within `timeout`; then its messages go to `to` (and `on_close` when it ends).
    pub fn accept<T: Send + 'static>(&self, timeout: Duration, to: Sender<T>, wrap: fn(Option<Message>) -> T) -> io::Result<Conn> {
        self.accept_while(timeout, to, wrap, &mut || true)
    }

    /// As accept, but only while `alive` says so (the game still runs): a game that ended will never connect, and the other
    /// players waited out the whole time for it (90 s)
    pub fn accept_while<T: Send + 'static>(&self, timeout: Duration, to: Sender<T>, wrap: fn(Option<Message>) -> T, alive: &mut dyn FnMut() -> bool) -> io::Result<Conn> {
        self.listener.set_nonblocking(true)?;
        let until = Instant::now() + timeout;
        let stream = loop {
            match self.listener.accept() {
                Ok((s, from)) if from.ip().is_loopback() => break s,
                Ok(_) => continue,
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                    if Instant::now() >= until {
                        return Err(io::Error::new(io::ErrorKind::TimedOut, "the game didn't connect"));
                    }
                    if !alive() {
                        return Err(io::Error::new(io::ErrorKind::NotConnected, "the game ended before it connected"));
                    }
                    std::thread::sleep(Duration::from_millis(20));
                }
                Err(e) => return Err(e),
            }
        };
        stream.set_nonblocking(false)?;
        stream.set_nodelay(true)?;
        let mut reader = stream.try_clone()?;
        std::thread::Builder::new().name("sc64-gpgnet-in".into()).spawn(move || loop {
            match read_message(&mut reader) {
                Ok(m) => {
                    if to.send(wrap(Some(m))).is_err() {
                        return;
                    }
                }
                Err(_) => {
                    let _ = to.send(wrap(None));
                    return;
                }
            }
        })?;
        Ok(Conn { stream: Arc::new(Mutex::new(stream)) })
    }
}

impl Conn {
    pub fn send(&self, m: &Message) -> io::Result<()> {
        self.stream.lock().unwrap().write_all(&encode(m))
    }
}
