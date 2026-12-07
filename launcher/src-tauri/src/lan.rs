// The games hosted on this network, as the game's own LAN screen finds them (the fork's ui/net/discovery.cpp, the
// original's protocol): a request broadcast to UDP port 15000, and each hosting game's answer, which names its game
// port and carries its lobby's GameConfigRequested table (FAF's lobby.lua: Options, HostedBy, PlayerCount,
// GameName, ProductCode) in the engine's serialized form. Only read: nothing is joined from here.
use serde_json::{json, Map, Value};
use std::net::{Ipv4Addr, SocketAddrV4, UdpSocket};
use std::time::{Duration, Instant};

pub const DISCOVERY_PORT: u16 = 15000;
const REQUEST: u8 = 110;
const REPLY: u8 = 111;
const DISCOVERY_VERSION: u8 = 11;
const LOBBY_VERSION: u8 = 1;

// A message as it goes out: [type][u16 size, the 3-byte header included, little-endian][payload]
pub fn frame(kind: u8, payload: &[u8]) -> Vec<u8> {
    let size = (payload.len() + 3) as u16;
    let mut out = vec![kind, (size & 0xff) as u8, (size >> 8) as u8];
    out.extend_from_slice(payload);
    out
}

// The engine's serialized value (src/sim/session.cpp WriteValue): 0 float32, 1 C string, 2 nil, 3 bool, 4 table of
// key-value pairs up to 5. A table becomes a JSON object (keys as text), a whole-number float a number.
pub fn decode(bytes: &[u8], at: &mut usize, depth: usize) -> Option<Value> {
    if depth > 32 {
        return None;
    }
    let tag = *bytes.get(*at)?;
    *at += 1;
    match tag {
        0 => {
            let b: [u8; 4] = bytes.get(*at..*at + 4)?.try_into().ok()?;
            *at += 4;
            let f = f32::from_le_bytes(b) as f64;
            Some(if f.fract() == 0.0 && f.abs() < 1e15 { json!(f as i64) } else { json!(f) })
        }
        1 => {
            let end = bytes[*at..].iter().position(|&c| c == 0)? + *at;
            let s = String::from_utf8_lossy(&bytes[*at..end]).into_owned();
            *at = end + 1;
            Some(Value::String(s))
        }
        2 => Some(Value::Null),
        3 => {
            let b = *bytes.get(*at)?;
            *at += 1;
            Some(Value::Bool(b != 0))
        }
        4 => {
            let mut map = Map::new();
            loop {
                if *bytes.get(*at)? == 5 {
                    *at += 1;
                    return Some(Value::Object(map));
                }
                let k = decode(bytes, at, depth + 1)?;
                let v = decode(bytes, at, depth + 1)?;
                let key = match k {
                    Value::String(s) => s,
                    other => other.to_string(),
                };
                map.insert(key, v);
            }
        }
        _ => None,
    }
}

// One answer: (protocol "UDP"/"TCP", game port, the table), or None for anything else
pub fn parse_reply(datagram: &[u8]) -> Option<(String, u16, Value)> {
    if datagram.len() < 3 || datagram[0] != REPLY {
        return None;
    }
    let size = u16::from_le_bytes([datagram[1], datagram[2]]) as usize;
    let p = datagram.get(3..size.min(datagram.len()))?;
    if p.len() < 6 || p[0] != DISCOVERY_VERSION || p[1] != LOBBY_VERSION || p[2] != 0 {
        return None;
    }
    let protocol = match p[3] { 1 => "TCP", 2 => "UDP", _ => "None" }.to_string();
    let port = u16::from_le_bytes([p[4], p[5]]);
    let mut at = 6;
    let table = if p.len() > 6 { decode(p, &mut at, 0).unwrap_or(Value::Null) } else { Value::Null };
    Some((protocol, port, table))
}

// The page's row for one game
pub fn row(ip: Ipv4Addr, protocol: &str, port: u16, t: &Value) -> Value {
    let text = |v: &Value| v.as_str().unwrap_or("").to_string();
    let scenario = text(&t["Options"]["ScenarioFile"]);
    let folder = scenario.trim_start_matches("/maps/").split('/').next().unwrap_or("").to_string();
    json!({
        "address": format!("{}:{}", ip, port), "protocol": protocol, "name": text(&t["GameName"]),
        "host": text(&t["HostedBy"]), "players": t["PlayerCount"].as_i64(), "scenario": scenario, "map": folder,
        "thisPc": ip.is_loopback(),
    })
}

// Ask the network for `wait`: every game that answers, once each (a game on this PC answers from the network's
// address and, asked there too, from 127.0.0.1: the network's is kept)
pub fn browse(wait: Duration) -> Result<Vec<Value>, String> {
    let sock = UdpSocket::bind("0.0.0.0:0").map_err(|e| e.to_string())?;
    sock.set_broadcast(true).map_err(|e| e.to_string())?;
    sock.set_read_timeout(Some(Duration::from_millis(150))).ok();
    let ask = frame(REQUEST, &[]);
    let _ = sock.send_to(&ask, SocketAddrV4::new(Ipv4Addr::BROADCAST, DISCOVERY_PORT));
    let _ = sock.send_to(&ask, SocketAddrV4::new(Ipv4Addr::LOCALHOST, DISCOVERY_PORT));
    let mut games: Vec<Value> = Vec::new();
    let deadline = Instant::now() + wait;
    let mut buf = vec![0u8; 0x10000];
    let mut asked_again = false;
    while Instant::now() < deadline {
        if !asked_again && Instant::now() + wait / 2 > deadline {  // (once more halfway: a datagram may be lost)
            asked_again = true;
            let _ = sock.send_to(&ask, SocketAddrV4::new(Ipv4Addr::BROADCAST, DISCOVERY_PORT));
        }
        let Ok((n, from)) = sock.recv_from(&mut buf) else { continue };
        let std::net::IpAddr::V4(ip) = from.ip() else { continue };
        let Some((protocol, port, table)) = parse_reply(&buf[..n]) else { continue };
        let r = row(ip, &protocol, port, &table);
        let same = games.iter().position(|g| g["name"] == r["name"] && g["host"] == r["host"]
            && g["address"].as_str().and_then(|a| a.rsplit(':').next()) == Some(&port.to_string()));
        match same {
            Some(i) if games[i]["thisPc"] == json!(true) && !ip.is_loopback() => games[i] = r,
            Some(_) => {}
            None => games.push(r),
        }
    }
    Ok(games)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(out: &mut Vec<u8>, text: &str) { out.push(1); out.extend_from_slice(text.as_bytes()); out.push(0); }
    fn n(out: &mut Vec<u8>, v: f32) { out.push(0); out.extend_from_slice(&v.to_le_bytes()); }

    // a reply byte for byte as the fork's DiscoveryListener::Answer makes it
    fn reply() -> Vec<u8> {
        let mut t = vec![4];
        s(&mut t, "GameName"); s(&mut t, "Friday game");
        s(&mut t, "HostedBy"); s(&mut t, "Commander");
        s(&mut t, "PlayerCount"); n(&mut t, 3.0);
        s(&mut t, "Options"); t.push(4);
        s(&mut t, "ScenarioFile"); s(&mut t, "/maps/SCMP_009/SCMP_009_scenario.lua");
        s(&mut t, "AllowObservers"); t.extend_from_slice(&[3, 1]);
        s(&mut t, "Ratio"); n(&mut t, 0.5);
        t.push(5);
        t.push(5);
        let mut p = vec![DISCOVERY_VERSION, LOBBY_VERSION, 0, 2, 0x8a, 0x3e];  // UDP, port 16010
        p.extend_from_slice(&t);
        frame(REPLY, &p)
    }

    #[test]
    fn replies() {
        assert_eq!(frame(REQUEST, &[]), vec![110, 3, 0]);
        let (protocol, port, t) = parse_reply(&reply()).unwrap();
        assert_eq!((protocol.as_str(), port), ("UDP", 16010));
        assert_eq!(t["GameName"], "Friday game");
        assert_eq!(t["PlayerCount"], 3);
        assert_eq!(t["Options"]["AllowObservers"], true);
        assert_eq!(t["Options"]["Ratio"], 0.5);
        let r = row(Ipv4Addr::new(192, 168, 1, 20), &protocol, port, &t);
        assert_eq!(r["address"], "192.168.1.20:16010");
        assert_eq!(r["map"], "SCMP_009");
        assert_eq!(r["host"], "Commander");
        assert_eq!(r["thisPc"], false);
        // not ours, or cut short: nothing
        assert!(parse_reply(&[110, 3, 0]).is_none());
        let mut wrong = reply();
        wrong[3] = 10;
        assert!(parse_reply(&wrong).is_none(), "another discovery version");
        let cut = reply()[..20].to_vec();
        let (_, _, t) = parse_reply(&cut).unwrap_or(("".into(), 0, Value::Null));
        assert!(t.is_null(), "a table cut short is no table");
        let mut deep = vec![4u8; 100];
        assert!(decode(&deep, &mut 0, 0).is_none(), "too deep");
        deep.clear();
    }
}
