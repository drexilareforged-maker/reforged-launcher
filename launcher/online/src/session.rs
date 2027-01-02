// One online game, from a lobby on our server to its replay in the vault. The launcher has hosted or joined the
// lobby (the API's answer: the lobby, this member's relay ticket, who this player is); this starts the game with the
// GPGNet link, drives FAF's lobby in it, and follows the server's lobby events:
//   the game says GameState Idle      -> CreateLobby [0, its lobby port, name, id, 1]
//   the game says GameState Lobby     -> the host: HostGame [map, game name]; a joiner: JoinGame [the host's local
//                                        port, host name, host id], and ConnectToPeer for each other player there
//   the server: someone joined        -> a joiner: ConnectToPeer for them (the host's lobby takes joiners itself)
//   the server: someone left          -> DisconnectFromPeer
//   the game says GameState Launching -> the host tells the server (the lobby leaves the list)
//   the game ends                     -> its replay goes to the vault (when it was launched); the lobby is left
// Every player is reached through the relay: the game sees them at local ports (link.rs).
use crate::api::Api;
use crate::gpgnet::{self, Arg, Message};
use crate::keys::Keys;
use crate::link::{self, Link, Route};
use crate::seal::Seal;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::net::ToSocketAddrs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

pub enum Role {
    Host { map: String, game_name: String },
    Join,
}

/// How the game is started: the program and its arguments (the session adds --gpgnet), its working folder, and the
/// folder its replays are written in (for the vault).
pub struct Plan {
    pub exe: PathBuf,
    pub args: Vec<String>,
    pub cwd: Option<PathBuf>,
    pub replays: Option<PathBuf>,
    /// (0.13.0) the game scripts' own arguments, after the engine's "--": always the very last
    pub tail: Vec<String>,
}

/// (0.23.22, TODO 300) Whether this member's game is told that cheats are on (--online-cheats): by the server's word on the
/// lobby (server 0.9.9, "cheats": true), which every member's launcher shows, and by nothing else: not by the option in
/// the setup, nor by the host's session. Without it the game plays any setup without cheats.
pub fn cheats_told(lobby: &Value) -> bool {
    lobby["cheats"].as_bool() == Some(true)
}

/// (launcher 0.20.2, PR-21) The game's command as both kinds of online game start it: the program and its
/// arguments, --gpgnet, the scripts' tail, its working folder, and no console (no_console).
pub fn game_command(plan: &Plan, gpgnet_port: u16, cheats: bool) -> std::process::Command {
    let mut cmd = std::process::Command::new(&plan.exe);
    cmd.args(&plan.args).arg("--gpgnet").arg(format!("127.0.0.1:{}", gpgnet_port));
    if cheats {
        cmd.arg("--online-cheats");
    }
    cmd.args(&plan.tail);
    if let Some(c) = &plan.cwd {
        cmd.current_dir(c);
    }
    no_console(&mut cmd);
    cmd
}

/// (launcher 0.20.2, PR-21) A program started with no console: none is made for it, its standard handles are NUL.
/// The game is a console program that echoes every log line to its console, under the log's lock. Started from the
/// launcher (which has no console of its own) without this, Windows opened a console window beside every online
/// game: players took it for a failed start, closing it closed the game, and a console that stops reading (a click in
/// it selects text, and the console holds the program's output until the selection ends) held the game's next log
/// line, and with it every thread that logs: a dark, frozen screen, and the other players' games waiting for it.
/// The launcher's own launches (src-tauri main.rs: DETACHED_PROCESS, NUL handles) never had one.
pub fn no_console(cmd: &mut std::process::Command) -> &mut std::process::Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const DETACHED_PROCESS: u32 = 0x0000_0008;
        cmd.creation_flags(DETACHED_PROCESS);
    }
    cmd.stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null())
}

pub struct Outcome {
    pub launched: bool,
    pub replay_id: Option<i64>,
    pub exit_code: Option<i32>,
}

enum Ev {
    Gpg(Option<Message>),
    Lobby(Value),
    LobbyClosed,
    Exited(Option<i32>),
}

fn gpg_wrap(m: Option<Message>) -> Ev {
    Ev::Gpg(m)
}

fn s(v: &str) -> Arg {
    Arg::Str(v.to_string())
}

/// The newest replay in `dir` (any depth) written after `since`.
pub fn newest_replay(dir: &Path, since: SystemTime) -> Option<PathBuf> {
    let mut best: Option<(SystemTime, PathBuf)> = None;
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else { continue };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else if p.extension().map_or(false, |x| x.eq_ignore_ascii_case("SCFAReplay")) {
                if let Ok(t) = e.metadata().and_then(|m| m.modified()) {
                    if t >= since && best.as_ref().map_or(true, |b| t > b.0) {
                        best = Some((t, p));
                    }
                }
            }
        }
    }
    best.map(|b| b.1)
}

fn url_escape(text: &str) -> String {
    text.bytes()
        .map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{:02X}", b) })
        .collect()
}

/// (lobby8) The server's start check (/api/v1/info: where the relay is), asked again when the connection fails (a handshake
/// cut, a reset, a time-out: players' report 17.12, "tls connection init failed: unexpected end of file"): four tries in
/// all, 1, 2 and 4 s apart, each retry said on the page. After the last, the error says how many tries it took.
pub(crate) fn start_check(api: &Api, say: &(dyn Fn(&str) + Sync)) -> Result<Value, String> {
    start_check_waits(api, say, &[Duration::from_secs(1), Duration::from_secs(2), Duration::from_secs(4)])
}

pub(crate) fn start_check_waits(api: &Api, say: &(dyn Fn(&str) + Sync), waits: &[Duration]) -> Result<Value, String> {
    api.call_retry("GET", "/api/v1/info", None, None, waits, &mut |k, n, _why| {
        say(&format!("The server did not answer the start check (try {} of {}): trying again…", k, n));
    })
}

/// (next launcher) What the server decided for this game's traffic (GET /api/v1/lobbies/{id}/relay): the relay to use first (a remote
/// relay, with this member's own ticket there, and then the main relay to fall back to; or the main relay), and the keys when
/// the traffic is sealed. An older server has no such route: the main relay and the plain format, as before.
pub(crate) struct RelayPlan {
    pub first: Route,
    pub fallback: Option<Route>,
    pub seal: Option<Arc<Seal>>,
    /// for the page's log: which relay and whether sealed (no ticket or key in it)
    pub label: String,
    /// (relay3) a line for the page when the server says a member cannot reach this game's relay (this PC, or another)
    pub warning: Option<String>,
    /// (relay3) the server says the main relay is no fallback for this game (a member cannot reach it): the link sends through
    /// both relays while the remote one is silent and goes back to it alone when it answers, instead of moving for good
    pub hold: bool,
}

/// (relay3) The page's line when the server says members cannot reach the game's relay (no remote relay that every member
/// reaches was up, and some member's network blocks the main relay): None when nobody is
pub(crate) fn unreached_line(doc: &Value) -> Option<String> {
    let n = doc["unreached"].as_u64().filter(|n| *n > 0)?;
    Some(if doc["you_unreached"].as_bool() == Some(true) {
        "This PC can't reach the game's relay (the main server's relay doesn't answer here, and no remote relay reaches every player): the game may not connect for you".to_string()
    } else if n == 1 {
        "A player can't reach the game's relay: the game may not connect for them".to_string()
    } else {
        format!("{} players can't reach the game's relay: the game may not connect for them", n)
    })
}

pub(crate) fn relay_plan(api: &Api, token: &str, lobby_id: u64, me_id: i64, main: std::net::SocketAddr, ticket: [u8; 16], say: &(dyn Fn(&str) + Sync)) -> Result<RelayPlan, String> {
    let main_route = Route { addr: main, ticket };
    let doc = match api.call_retry("GET", &format!("/api/v1/lobbies/{}/relay", lobby_id), Some(token), None, &[Duration::from_secs(1), Duration::from_secs(2)], &mut |k, n, _| {
        say(&format!("The server did not answer for the game's relay (try {} of {}): trying again…", k, n));
    }) {
        Ok(d) => d,
        // (a server before 0.9.0 has no such route: the plain format through the main relay)
        Err(e) if e == "the server answered 404" => return Ok(RelayPlan { first: main_route, fallback: None, seal: None, label: "the main server, plain (an older server)".into(), warning: None, hold: false }),
        Err(e) => return Err(e),
    };
    let sealed = doc["sealed"].as_bool() == Some(true);
    let seal = sealed.then(|| Arc::new(Seal::new(me_id, &doc)));
    let remote = doc["relay"]["addr"].as_str().and_then(|a| a.parse::<std::net::SocketAddr>().ok()).zip(doc["relay"]["ticket"].as_str().and_then(crate::api::unhex).and_then(|t| <[u8; 16]>::try_from(t).ok()));
    let hold = remote.is_some() && sealed && doc["relay"]["main_fallback"].as_bool() == Some(false);
    let (first, fallback, which) = match remote {
        // (a held game never moves to the main relay for good: it sends through both while the remote relay is silent)
        Some((addr, t)) if sealed => (Route { addr, ticket: t }, Some(main_route), format!("the remote relay {} ({})", doc["relay"]["id"].as_str().unwrap_or("?"), if hold { "also the main server's relay while it is silent" } else { "the main server if it fails" })),
        _ => (main_route, None, "the main server".to_string()),
    };
    Ok(RelayPlan { first, fallback, seal, label: format!("{}, {}", which, if sealed { "sealed" } else { "plain" }), warning: unreached_line(&doc), hold })
}

/// What the link carried, for the launcher's log: which relay, the packets sent, received and refused (counts only: no
/// address, ticket or key)
fn traffic(link: &Link, seal: Option<&Seal>, label: &str) -> String {
    let (o, i) = link.counts();
    let refused = match seal.map(Seal::counts) {
        Some(c) if link.refused() > 0 => format!("{} refused ({} without a key for them, {} that did not open, {} twice or late)", link.refused(), c.no_key, c.refused, c.replayed.saturating_sub(link.copies())),
        _ => format!("{} refused", link.refused()),
    };
    let each = link.per_player();
    format!("relay: {}{}{}; packets: {} sent, {} received, {}{}", label, if link.fell_back() { ", switched to the main server" } else { "" },
        if link.bound() { "" } else { ", which never answered" }, o, i, refused, if each.is_empty() { String::new() } else { format!(" (by player number {})", each) })
}

/// Runs the game to its end. `say` gets a line for each step (for the launcher's page and its log); `stop` set
/// ends it early (the game is closed). The lobby is left at the end either way.
pub fn run(api: &Api, token: &str, role: Role, joined: &Value, plan: &Plan, stop: Arc<AtomicBool>, say: &(dyn Fn(&str) + Sync)) -> Result<Outcome, String> {
    let lobby = &joined["lobby"];
    let lobby_id = lobby["id"].as_u64().ok_or("the server's answer has no lobby")?;
    let me_id = joined["you"]["id"].as_i64().ok_or("the server's answer has no player")?;
    let me_name = joined["you"]["name"].as_str().unwrap_or("Player").to_string();
    let host_id = lobby["host_id"].as_i64().unwrap_or(-1);
    let ticket: [u8; 16] = crate::api::unhex(joined["ticket"].as_str().unwrap_or("")).and_then(|t| t.try_into().ok()).ok_or("the server's answer has no relay ticket")?;
    let mut members: HashMap<i64, String> = HashMap::new();
    for m in lobby["members"].as_array().cloned().unwrap_or_default() {
        if let (Some(id), Some(name)) = (m["id"].as_i64(), m["name"].as_str()) {
            members.insert(id, name.to_string());
        }
    }
    let host_name = members.get(&host_id).cloned().unwrap_or_else(|| lobby["host"].as_str().unwrap_or("Host").to_string());
    let leave = || {
        let _ = api.call("POST", &format!("/api/v1/lobbies/{}/leave", lobby_id), Some(token), None);
    };

    // the relay, and the game's link through it (lobby8: the server's start check is tried again when the connection fails)
    let info = start_check(api, say).map_err(|e| {
        leave();
        e
    })?;
    let relay_port = info["relay_port"].as_u64().ok_or("the server names no relay port")? as u16;
    let relay_addr = (api.host().as_str(), relay_port).to_socket_addrs().map_err(|e| format!("the relay's address: {}", e))?.find(|a| a.is_ipv4()).ok_or("the relay has no IPv4 address")?;
    let game_port = link::free_udp_port().map_err(|e| e.to_string())?;
    let link = Link::start(relay_addr, ticket, game_port).map_err(|e| format!("the relay link: {}", e))?;
    for &id in members.keys() {
        if id != me_id {
            let _ = link.peer_port(id);
        }
    }

    // the game, with the GPGNet link
    let server = gpgnet::Server::listen().map_err(|e| {
        link.stop();
        format!("the game's link: {}", e)
    })?;
    let (tx, rx) = mpsc::channel::<Ev>();
    let started = SystemTime::now();
    let mut cmd = game_command(plan, server.port(), false);  // (a lobby set up in the game: never)
    let mut child = cmd.spawn().map_err(|e| {
        link.stop();
        leave();
        format!("the game could not be started: {}", e)
    })?;
    say("The game is starting");
    let conn = match server.accept(Duration::from_secs(90), tx.clone(), gpg_wrap) {
        Ok(c) => c,
        Err(e) => {
            let _ = child.kill();
            leave();
            link.stop();
            return Err(format!("the game didn't connect to the launcher: {}", e));
        }
    };
    let pid = child.id();
    {
        let tx = tx.clone();
        std::thread::spawn(move || {
            let code = child.wait().ok().and_then(|s| s.code());
            let _ = tx.send(Ev::Exited(code));
        });
    }
    // the server's lobby events
    let polling = Arc::new(AtomicBool::new(true));
    {
        let (api, token, tx, polling) = (api.clone(), token.to_string(), tx.clone(), polling.clone());
        let mut after = lobby["seq"].as_u64().unwrap_or(0);
        std::thread::spawn(move || {
            let mut failures = 0;
            while polling.load(Ordering::Relaxed) {
                match api.call("GET", &format!("/api/v1/lobbies/{}/events?after={}&wait=20", lobby_id, after), Some(&token), None) {
                    Ok(v) => {
                        failures = 0;
                        for e in v["events"].as_array().cloned().unwrap_or_default() {
                            after = after.max(e["seq"].as_u64().unwrap_or(after));
                            let _ = tx.send(Ev::Lobby(e));
                        }
                        if v["closed"].as_bool() == Some(true) {
                            let _ = tx.send(Ev::LobbyClosed);
                            return;
                        }
                    }
                    Err(_) => {
                        failures += 1;
                        std::thread::sleep(Duration::from_secs(if failures > 3 { 5 } else { 1 }));
                    }
                }
            }
        });
    }

    let is_host = matches!(role, Role::Host { .. });
    let send = |m: Message, say: &(dyn Fn(&str) + Sync)| {
        if conn.send(&m).is_err() {
            say("The game's link is gone");
        }
    };
    let mut in_lobby = false;
    let mut connected: HashSet<i64> = HashSet::new();
    let mut launched = false;
    let mut exit_code = None;
    let connect = |id: i64, name: &str, connected: &mut HashSet<i64>| -> Option<Message> {
        if id == me_id || id == host_id || connected.contains(&id) {
            return None;
        }
        let port = link.peer_port(id).ok()?;
        connected.insert(id);
        Some(Message::new("ConnectToPeer", vec![s(&format!("127.0.0.1:{}", port)), s(name), Arg::Int(id as i32)]))
    };
    let mut last_report = Instant::now();
    let mut killed = false;
    let mut close_at: Option<Instant> = None;
    loop {
        if (stop.load(Ordering::Relaxed) || close_at.map_or(false, |t| Instant::now() >= t)) && !killed {
            killed = true;
            say("Closing the game");
            kill(pid);
        }
        let ev = match rx.recv_timeout(Duration::from_millis(500)) {
            Ok(e) => e,
            Err(mpsc::RecvTimeoutError::Timeout) => {
                if last_report.elapsed() > Duration::from_secs(60) {
                    let (o, i) = link.counts();
                    say(&format!("The relay: {} packets out, {} in{}", o, i, if link.bound() { "" } else { " (the relay hasn't answered)" }));
                    last_report = Instant::now();
                }
                continue;
            }
            Err(_) => break,
        };
        match ev {
            Ev::Gpg(Some(m)) => {
                if m.command == "GameState" {
                    let state = m.arg(0);
                    match state.as_str() {
                        "Idle" => send(Message::new("CreateLobby", vec![Arg::Int(0), Arg::Int(game_port as i32), s(&me_name), Arg::Int(me_id as i32), Arg::Int(1)]), say),
                        "Lobby" if !in_lobby => {
                            in_lobby = true;
                            match &role {
                                Role::Host { map, game_name } => {
                                    say("Your lobby is open: players who join appear in it");
                                    send(Message::new("HostGame", vec![s(map), s(game_name)]), say);
                                }
                                Role::Join => {
                                    let port = match link.peer_port(host_id) {
                                        Ok(p) => p,
                                        Err(e) => {
                                            say(&format!("The link to the host could not be made: {}", e));
                                            kill(pid);
                                            continue;
                                        }
                                    };
                                    say(&format!("Joining {}'s lobby", host_name));
                                    send(Message::new("JoinGame", vec![s(&format!("127.0.0.1:{}", port)), s(&host_name), Arg::Int(host_id as i32)]), say);
                                    let others: Vec<(i64, String)> = members.iter().map(|(k, v)| (*k, v.clone())).collect();
                                    for (id, name) in others {
                                        if let Some(msg) = connect(id, &name, &mut connected) {
                                            send(msg, say);
                                        }
                                    }
                                }
                            }
                        }
                        "Launching" if !launched => {
                            launched = true;
                            say("The game has started");
                            if is_host {
                                let _ = api.call("POST", &format!("/api/v1/lobbies/{}/launched", lobby_id), Some(token), None);
                            }
                        }
                        "Ended" => say("The game has ended"),
                        _ => {}
                    }
                }
            }
            Ev::Gpg(None) => {}
            Ev::Lobby(e) => {
                let kind = e["kind"].as_str().unwrap_or("");
                let id = e["user"]["id"].as_i64().unwrap_or(-1);
                let name = e["user"]["name"].as_str().unwrap_or("").to_string();
                match kind {
                    "joined" if id != me_id => {
                        if members.insert(id, name.clone()).is_none() {
                            say(&format!("{} joined", name));
                        }
                        let _ = link.peer_port(id);
                        if !is_host && in_lobby {
                            if let Some(msg) = connect(id, &name, &mut connected) {
                                send(msg, say);
                            }
                        }
                    }
                    "left" if id != me_id => {
                        if members.remove(&id).is_some() {
                            say(&format!("{} left", name));
                        }
                        connected.remove(&id);
                        // (the host leaving before the game closes the lobby: LobbyClosed below ends this game's)
                        if in_lobby && !launched && id != host_id {
                            send(Message::new("DisconnectFromPeer", vec![Arg::Int(id as i32)]), say);
                        }
                    }
                    _ => {}
                }
            }
            Ev::LobbyClosed => {
                // Before the game: the lobby is gone, so this player's game closes (asked to, then made to). Once the
                // game runs, the server's lobby closing changes nothing here.
                if !launched && !is_host && close_at.is_none() {
                    say("The host closed the lobby");
                    send(Message::new("Exit", vec![]), say);
                    close_at = Some(Instant::now() + Duration::from_secs(4));
                }
            }
            Ev::Exited(code) => {
                exit_code = code;
                break;
            }
        }
    }
    polling.store(false, Ordering::Relaxed);
    let (o, i) = link.counts();
    say(&format!("The game closed; the relay carried {} packets out and {} in", o, i));
    link.stop();

    // the replay to the vault
    let mut replay_id = None;
    if launched {
        if let Some(file) = plan.replays.as_ref().and_then(|d| newest_replay(d, started)) {
            match std::fs::read(&file) {
                Ok(bytes) => {
                    // (the game's own id: the server names the replay from the lobby and keeps one for the game, the
                    // longest of its players' copies; the title here is for a server that no longer knows the lobby)
                    let map = lobby["map"].as_str().unwrap_or("");
                    let title = lobby["name"].as_str().unwrap_or("Online game");
                    let path = format!("/api/v1/replays?game={}&title={}&map={}&players={}", url_escape(lobby["game"].as_str().unwrap_or("")), url_escape(title), url_escape(map),
                        url_escape(&me_name));
                    match api.post_bytes(&path, token, &bytes) {
                        Ok(v) => {
                            replay_id = v["id"].as_i64();
                            say(&format!("The replay is in the vault (#{}{})", replay_id.unwrap_or(0), if v["new"].as_bool() == Some(true) { "" } else { ", another player's copy kept" }));
                        }
                        Err(e) => say(&format!("The replay could not go to the vault: {}", e)),
                    }
                }
                Err(e) => say(&format!("The replay could not be read: {}", e)),
            }
        } else {
            say("No replay of this game was found for the vault");
        }
    }
    leave();
    Ok(Outcome { launched, replay_id, exit_code })
}

// --- the launcher's lobby (task E, 2026-11-30): the game started straight into the battle ---

pub enum DirectRole {
    /// The host's game gets the setup: the session text the launcher made from the lobby's setup, as Skirmish's
    /// `--session` file (`GameConfig = {...}`, checked as that is), and it starts the battle.
    Host { session: String, map: String, game_name: String },
    Join,
    /// (0.13.0) Back into the battle under way, which this player left: the game catches up from the battle's replay
    /// (this file, kept growing from the server: follow_live_as), then plays on with the others (the engine's rejoin).
    Rejoin { file: std::path::PathBuf },
}

/// What else a start of the launcher's lobby needs (task F): a resumed game's save (this PC's copy and its SHA-256),
/// and this copy's game build, written beside a save made during the battle.
#[derive(Default, Clone)]
pub struct DirectExtras {
    pub resume: Option<(String, String)>,
    pub build: String,
    /// the launcher's own log: a line when a game begins and ends (its relay and packet counts), and when its relay or keys change
    pub log: Option<Arc<dyn Fn(&str) + Send + Sync>>,
}

/// The seats beside a saved online game (`<save>.sc64.json`, task F): what the launcher resumes it from. The armies
/// are the game's own (its header's owners: a resumed game keeps the first game's), each seat a player's or an AI's;
/// a player who left during the battle has the AI's seat now.
pub fn save_sidecar(lobby: &Value, saved_by: &Value, label: &str, build: &str, gone: &HashSet<i64>) -> Value {
    let setup = &lobby["setup"];
    let names: HashMap<i64, String> = lobby["members"].as_array().cloned().unwrap_or_default().iter()
        .filter_map(|m| Some((m["id"].as_i64()?, m["name"].as_str()?.to_string()))).collect();
    let mission = matches!(setup["options"]["ReforgedCoop"].as_str(), Some("shared" | "on"));
    let mut seats = Vec::new();
    for s in setup["slots"].as_array().cloned().unwrap_or_default() {
        let kind = s["kind"].as_str().unwrap_or("open");
        if kind != "player" && kind != "ai" {
            continue;
        }
        // (the army's owner in the game: the save's own seat when this game was itself resumed, else who sat there)
        let owner = s["seat_of"].as_i64().or(s["user"].as_i64());
        // (whoever played it left during the battle, or nobody sat in it when this game resumed: the AI's now)
        // (TODO 265: but in a mission no AI takes anybody's place, in an army together or of their own, and the save goes on with all of them)
        let left = !mission && s["user"].as_i64().map_or(true, |u| gone.contains(&u));
        let mut seat = serde_json::json!({ "spot": s["spot"], "faction": s["faction"], "team": s["team"], "color": s["color"] });
        if kind == "player" && !left {
            seat["kind"] = serde_json::json!("player");
            seat["user"] = serde_json::json!(owner);
            let name = s["seat_name"].as_str().filter(|n| !n.is_empty()).map(str::to_string)
                .or_else(|| owner.and_then(|o| names.get(&o).cloned())).unwrap_or_else(|| "Player".into());
            seat["name"] = serde_json::json!(name);
        } else if kind == "player" {
            seat["kind"] = serde_json::json!("ai");
            seat["ai"] = serde_json::json!("reforged");
            seat["was"] = serde_json::json!(s["seat_name"].as_str().filter(|n| !n.is_empty()).map(str::to_string)
                .or_else(|| owner.and_then(|o| names.get(&o).cloned())));
        } else {
            seat["kind"] = serde_json::json!("ai");
            seat["ai"] = s["ai"].clone();
        }
        seats.push(seat);
    }
    let now = SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    serde_json::json!({
        "format": 1, "name": label, "lobby": lobby["name"], "game": lobby["game"], "map": setup["map"], "options": setup["options"],
        "mods": setup["mods"], "seats": seats, "build": build, "saved": now, "saved_by": saved_by["name"],
    })
}

fn lua_string(s: &str) -> String {
    format!("'{}'", s.replace('\\', "\\\\").replace('\'', "\\'").replace('\n', " ").replace('\r', " "))
}

fn lua_value(v: &Value) -> String {
    match v {
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => n.to_string(),
        Value::String(s) => lua_string(s),
        _ => "''".into(),
    }
}

/// The game configuration a resumed game's host starts with (task F), as a Skirmish session's text is (a plain table,
/// GameConfig = {...}): the save's file on this PC and who sits in each seat now (SC64Resume: the engine takes the rest
/// from the save itself), and for the starting screen's checks the map, the mods and the seated players.
pub fn resume_session(lobby: &Value, file: &str) -> String {
    let setup = &lobby["setup"];
    let map = setup["map"].as_str().unwrap_or("");
    let names: HashMap<i64, String> = lobby["members"].as_array().cloned().unwrap_or_default().iter()
        .filter_map(|m| Some((m["id"].as_i64()?, m["name"].as_str()?.to_string()))).collect();
    let mut out = vec!["-- Written by the SupCom 64 launcher: a saved online game resumed.".to_string(), "GameConfig = {".into(), "  GameMods = {".into()];
    for m in setup["mods"].as_array().cloned().unwrap_or_default() {
        if let Some(uid) = m["uid"].as_str() {
            out.push(format!("    {{ uid = {} }},", lua_string(uid)));
        }
    }
    out.push("  },".into());
    out.push("  GameOptions = {".into());
    out.push(format!("    ScenarioFile = {},", lua_string(&format!("/maps/{}/{}_scenario.lua", map, map))));
    for (k, v) in setup["options"].as_object().cloned().unwrap_or_default() {
        if k.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') && k != "ScenarioFile" {
            out.push(format!("    {} = {},", k, lua_value(&v)));
        }
    }
    out.push("  },".into());
    out.push("  Observers = {".into());
    out.push("  },".into());
    out.push("  PlayerOptions = {".into());
    let mut seats = Vec::new();
    for s in setup["slots"].as_array().cloned().unwrap_or_default() {
        let (Some(spot), Some(user)) = (s["spot"].as_u64(), s["user"].as_i64()) else { continue };
        if s["kind"].as_str() != Some("player") {
            continue;
        }
        let owner = s["seat_of"].as_i64().unwrap_or(user);
        seats.push((owner, user));
        let color = s["color"].as_u64().unwrap_or(1);
        out.push(format!("    [{}] = {{ AIPersonality = '', ArmyColor = {}, Civilian = false, Faction = {}, Human = true, OwnerID = {}, PlayerColor = {}, PlayerName = {}, Ready = true, StartSpot = {}, Team = {} }},",
            spot, color, s["faction"].as_u64().unwrap_or(0), lua_string(&user.to_string()), color,
            lua_string(names.get(&user).map(String::as_str).unwrap_or("Player")), spot, s["team"].as_u64().unwrap_or(0) + 1));
    }
    out.push("  },".into());
    out.push(format!("  SC64Resume = {{ File = {}, Seats = {{", lua_string(file)));
    for (owner, user) in seats {
        out.push(format!("    [{}] = {},", lua_string(&owner.to_string()), lua_string(&user.to_string())));
    }
    out.push("  } },".into());
    out.push("}".into());
    out.join("\n") + "\n"
}

pub struct DirectOutcome {
    pub launched: bool,
    pub replay_id: Option<i64>,
    pub exit_code: Option<i32>,
    /// The start was called off before the battle (a game's check, a player gone): why. The players are back in
    /// the lobby, which they haven't left.
    pub cancelled: Option<String>,
}

/// One start of a launcher's lobby, its setup settled (the server's "launch" event): every member's game connects
/// to the others through the relay, with no lobby screen, and the host's checks and launches. `lobby` is the
/// lobby as the server gave it at the launch; `ticket` and `me` this member's (from hosting or joining).
///   the game says GameState Idle      -> CreateLobby [1 (FAF's automatch kind: no lobby screen), its port, name, id, 1]
///   the game says GameState Lobby     -> the host: SC64Setup [the session text], then HostGame [map, game name];
///                                        a joiner: JoinGame [the host's local port, host name, host id], and
///                                        ConnectToPeer for each other member
///   the game says SC64Problem [text]  -> the start is cancelled on the server (everyone back in the lobby)
///   the server: cancelled             -> this game closes (asked to, then made to)
///   the game says GameState Launching -> the battle has begun (the host tells the server)
///   the game says GameResult [army, result, name] -> kept (0.12.0: each army's end, reported to the server at the
///                                        game's end, for the ratings and the match history)
///   the battle runs                   -> its replay sent to the server every 10 s as it grows (0.12.0: live replays)
///   the game ends                     -> the result reported, its replay to the vault, and the lobby is left; or,
///                                        before the battle, the start is cancelled ("<name>'s game closed")
pub fn run_direct(api: &Api, token: &str, role: DirectRole, lobby: &Value, ticket: [u8; 16], me: &Value, plan: &Plan, stop: Arc<AtomicBool>,
                  extras: &DirectExtras, say: &(dyn Fn(&str) + Sync)) -> Result<DirectOutcome, String> {
    let mut gone: HashSet<i64> = HashSet::new();
    let lobby_id = lobby["id"].as_u64().ok_or("the server's answer has no lobby")?;
    let me_id = me["id"].as_i64().ok_or("the server's answer has no player")?;
    let me_name = me["name"].as_str().unwrap_or("Player").to_string();
    let host_id = lobby["host_id"].as_i64().unwrap_or(-1);
    let mut members: HashMap<i64, String> = HashMap::new();
    for m in lobby["members"].as_array().cloned().unwrap_or_default() {
        if let (Some(id), Some(name)) = (m["id"].as_i64(), m["name"].as_str()) {
            members.insert(id, name.to_string());
        }
    }
    let host_name = members.get(&host_id).cloned().unwrap_or_else(|| lobby["host"].as_str().unwrap_or("Host").to_string());
    let is_host = matches!(role, DirectRole::Host { .. });
    let cancel_with = |body: Value| {
        let _ = api.call("POST", &format!("/api/v1/lobbies/{}/cancel", lobby_id), Some(token), Some(&body));
    };
    let cancel = |why: &str| cancel_with(serde_json::json!({ "why": why }));
    // (fix-online3, TODO 70: a launch and its end read from the server at once, as after a pause of the connection: a game
    // started for it would wait for players who are gone, and its end would call off the lobby's next start)
    if !matches!(role, DirectRole::Rejoin { .. }) && lobby["starting"].as_bool() == Some(false) && lobby["in_game"].as_bool() != Some(true) {
        let why = "The start was called off before this game was started.".to_string();
        say(&why);
        return Ok(DirectOutcome { launched: false, replay_id: None, exit_code: None, cancelled: Some(why) });
    }

    // (lobby8: the server's start check is tried again when the connection fails; a start that still cannot get through is
    // called off for everyone, in words: the players had only "tls connection init failed: unexpected end of file")
    let info = start_check(api, say).map_err(|e| {
        cancel(&format!("{}'s launcher could not reach the server's start check after several tries: press Launch again; if it repeats, their network, VPN or antivirus is cutting the connection.", me_name));
        e
    })?;
    let relay_port = info["relay_port"].as_u64().ok_or("the server names no relay port")? as u16;
    let relay_addr = (api.host().as_str(), relay_port).to_socket_addrs().map_err(|e| format!("the relay's address: {}", e))?.find(|a| a.is_ipv4()).ok_or("the relay has no IPv4 address")?;
    let game_port = link::free_udp_port().map_err(|e| e.to_string())?;
    // (next launcher) the server's choice of relay for this game, and the keys when its traffic is sealed
    let rejoining_now = matches!(role, DirectRole::Rejoin { .. });
    let relay_plan = relay_plan(api, token, lobby_id, me_id, relay_addr, ticket, say).map_err(|e| {
        if !rejoining_now {
            cancel(&format!("{}'s launcher could not get the game's relay and keys from the server: {}", me_name, e));
        }
        e
    })?;
    say(&format!("The relay: {}", relay_plan.label));
    let log = |line: &str| {
        if let Some(l) = &extras.log {
            l(&format!("online game, lobby {}: {}", lobby_id, line));
        }
    };
    let label = relay_plan.label.clone();
    log(&format!("{}, {} players, relay: {}", if rejoining_now { "coming back" } else { "starting" }, members.len(), label));
    if let Some(w) = &relay_plan.warning {
        say(w);
    }
    let seal = relay_plan.seal.clone();
    let link = Link::start_held(relay_plan.first, relay_plan.fallback, relay_plan.seal, game_port, relay_plan.hold).map_err(|e| format!("the relay link: {}", e))?;
    for &id in members.keys() {
        if id != me_id {
            let _ = link.peer_port(id);
        }
    }
    // (a player who comes back gets new keys: a thread of their own keeps them current, until the link stops)
    let keys = seal.clone().map(|s| Keys::keep(api.clone(), token.to_string(), lobby_id, s, link.clone(), Default::default()));

    // (0.13.0, rejoining: the battle's replay so far, kept growing from the server while the game catches up from it)
    let follow_stop = Arc::new(AtomicBool::new(false));
    if let DirectRole::Rejoin { file } = &role {
        let game = lobby["game"].as_str().unwrap_or("").to_string();
        let _ = std::fs::remove_file(file);
        let (api2, token2, file2, stop2) = (api.clone(), token.to_string(), file.clone(), follow_stop.clone());
        let have = Arc::new(Mutex::new(0u64));
        let have2 = have.clone();
        std::thread::spawn(move || {
            let r = crate::extra::follow_live_as(&api2, &token2, &game, &file2, &stop2, Some(me_id), |n, _| *have2.lock().unwrap() = n);
            if let Err(e) = r {
                eprintln!("sc64-online: the battle's replay could not be followed: {}", e);
            }
        });
        let until = Instant::now() + Duration::from_secs(60);
        while *have.lock().unwrap() < 4096 && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(200));
        }
        let n = *have.lock().unwrap();
        if n == 0 {
            follow_stop.store(true, Ordering::Relaxed);
            link.stop();
            log("ended before the battle: its replay could not be had from the server");
            return Err("the battle's replay could not be had from the server".into());
        }
        say(&format!("The battle's replay so far: {} KB; the game catches up from it", n / 1024));
    }
    // (a start that ends here stops what it had begun: a link left running went on binding this member's ticket, beside the next start's)
    let end_early = || {
        link.stop();
        follow_stop.store(true, Ordering::Relaxed);
    };
    let server = gpgnet::Server::listen().map_err(|e| {
        end_early();
        format!("the game's link: {}", e)
    })?;
    let (tx, rx) = mpsc::channel::<Ev>();
    let started = SystemTime::now();
    let mut cmd = game_command(plan, server.port(), cheats_told(lobby));
    let rejoining = matches!(role, DirectRole::Rejoin { .. });
    let mut child = cmd.spawn().map_err(|e| {
        end_early();
        log("ended before the battle: the game program could not be started");
        let why = format!("{}'s game could not be started: {}", me_name, e);
        if !rejoining {
            cancel(&why);
        }
        why
    })?;
    say("The game is starting");
    let game_from = Instant::now();
    let conn = match server.accept_while(Duration::from_secs(90), tx.clone(), gpg_wrap, &mut || matches!(child.try_wait(), Ok(None))) {
        Ok(c) => c,
        Err(e) => {
            // (fix-online3, TODO 70: a game that ended on its own says why at once; one that runs on without connecting is
            // ended here, as before)
            let ended = child.try_wait().ok().flatten();
            let _ = child.kill();
            end_early();
            log(&format!("ended before the battle: the game {}; {}", if ended.is_some() { "closed" } else { "did not connect to the launcher" }, traffic(&link, seal.as_deref(), &label)));
            if let Some(status) = ended {
                let closed = crate::closed::of_run(&plan.args, status.code());
                let why = format!("{}'s game closed before the battle. {}", me_name, closed.sentence());
                if !rejoining {
                    cancel_with(closed.json(&why, game_from.elapsed().as_secs()));
                }
                return Ok(DirectOutcome { launched: false, replay_id: None, exit_code: status.code(), cancelled: Some(why) });
            }
            let why = format!("{}'s game didn't connect to its launcher.", me_name);
            cancel(&why);
            return Err(format!("the game didn't connect to the launcher: {}", e));
        }
    };
    let pid = child.id();
    {
        let tx = tx.clone();
        std::thread::spawn(move || {
            let code = child.wait().ok().and_then(|s| s.code());
            let _ = tx.send(Ev::Exited(code));
        });
    }
    let polling = Arc::new(AtomicBool::new(true));
    {
        let (api, token, tx, polling) = (api.clone(), token.to_string(), tx.clone(), polling.clone());
        let mut after = lobby["seq"].as_u64().unwrap_or(0);
        std::thread::spawn(move || {
            let mut failures = 0;
            while polling.load(Ordering::Relaxed) {
                match api.call("GET", &format!("/api/v1/lobbies/{}/events?after={}&wait=20", lobby_id, after), Some(&token), None) {
                    Ok(v) => {
                        failures = 0;
                        for e in v["events"].as_array().cloned().unwrap_or_default() {
                            after = after.max(e["seq"].as_u64().unwrap_or(after));
                            let _ = tx.send(Ev::Lobby(e));
                        }
                        if v["closed"].as_bool() == Some(true) {
                            let _ = tx.send(Ev::LobbyClosed);
                            return;
                        }
                    }
                    Err(_) => {
                        failures += 1;
                        std::thread::sleep(Duration::from_secs(if failures > 3 { 5 } else { 1 }));
                    }
                }
            }
        });
    }

    let send = |m: Message, say: &(dyn Fn(&str) + Sync)| {
        if conn.send(&m).is_err() {
            say("The game's link is gone");
        }
    };
    let mut in_lobby = false;
    let mut launched = false;
    let mut exit_code = None;
    let mut cancelled: Option<String> = None;
    let mut killed = false;
    let mut close_at: Option<Instant> = None;
    let mut last_report = Instant::now();
    let mut results = crate::extra::Results::default();
    let mut live: Option<crate::extra::LiveSender> = None;
    loop {
        if (stop.load(Ordering::Relaxed) || close_at.map_or(false, |t| Instant::now() >= t)) && !killed {
            killed = true;
            say("Closing the game");
            kill(pid);
        }
        for n in link.take_notes() {
            say(&n);
            log(&n);
        }
        let ev = match rx.recv_timeout(Duration::from_millis(500)) {
            Ok(e) => e,
            Err(mpsc::RecvTimeoutError::Timeout) => {
                if last_report.elapsed() > Duration::from_secs(60) {
                    let (o, i) = link.counts();
                    say(&format!("The relay: {} packets out, {} in{}{}", o, i, if link.bound() { "" } else { " (the relay hasn't answered)" }, if link.refused() > 0 { format!(", {} refused (did not open)", link.refused()) } else { String::new() }));
                    last_report = Instant::now();
                }
                continue;
            }
            Err(_) => break,
        };
        // (closing before the battle: asked to, then made to after 4 s)
        let mut close = |why: String, said: &str, close_at: &mut Option<Instant>| {
            if close_at.is_none() {
                say(said);
                send(Message::new("Exit", vec![]), say);
                *close_at = Some(Instant::now() + Duration::from_secs(4));
            }
            cancelled.get_or_insert(why);
        };
        match ev {
            Ev::Gpg(Some(m)) => match m.command.as_str() {
                "GameState" => match m.arg(0).as_str() {
                    "Idle" if rejoining => {
                        // (0.13.0) [the replay so far, this player's id, the relay link's port, then each player still in it]
                        if let DirectRole::Rejoin { file } = &role {
                            let mut args = vec![s(&file.display().to_string()), Arg::Int(me_id as i32), Arg::Int(game_port as i32)];
                            let mut n = 0;
                            for (&id, _) in &members {
                                if id == me_id {
                                    continue;
                                }
                                if let Ok(port) = link.peer_port(id) {
                                    args.push(s(&format!("127.0.0.1:{}", port)));
                                    args.push(Arg::Int(id as i32));
                                    n += 1;
                                }
                            }
                            say(&format!("Back into the battle: catching up, then playing on with {} player(s)", n));
                            send(Message::new("ReforgedRejoin", args), say);
                            launched = true;
                            log(&format!("back in the battle; {}", traffic(&link, seal.as_deref(), &label)));
                            if let (Some(dir), Some(game)) = (plan.replays.as_ref(), lobby["game"].as_str()) {
                                live = Some(crate::extra::LiveSender::start(api.clone(), token.to_string(), game.to_string(), dir.clone(), started));
                            }
                        }
                    }
                    "Idle" => send(Message::new("CreateLobby", vec![Arg::Int(1), Arg::Int(game_port as i32), s(&me_name), Arg::Int(me_id as i32), Arg::Int(1)]), say),
                    "Lobby" if !in_lobby => {
                        in_lobby = true;
                        // (a resumed game: this PC's copy of the save, before anything else; task F)
                        if let Some((path, sha)) = &extras.resume {
                            send(Message::new("SC64ResumeFile", vec![s(path), s(sha)]), say);
                        }
                        match &role {
                            DirectRole::Host { session, map, game_name } => {
                                say("Waiting for every player's game to connect");
                                send(Message::new("SC64Setup", vec![s(session)]), say);
                                send(Message::new("HostGame", vec![s(map), s(game_name)]), say);
                            }
                            DirectRole::Join => {
                                let port = match link.peer_port(host_id) {
                                    Ok(p) => p,
                                    Err(e) => {
                                        let why = format!("{}'s launcher couldn't reach the host: {}", me_name, e);
                                        cancel(&why);
                                        close(why, &format!("The link to the host could not be made: {}", e), &mut close_at);
                                        continue;
                                    }
                                };
                                say(&format!("Connecting to {}'s game", host_name));
                                send(Message::new("JoinGame", vec![s(&format!("127.0.0.1:{}", port)), s(&host_name), Arg::Int(host_id as i32)]), say);
                                for (&id, name) in &members {
                                    if id != me_id && id != host_id {
                                        if let Ok(port) = link.peer_port(id) {
                                            send(Message::new("ConnectToPeer", vec![s(&format!("127.0.0.1:{}", port)), s(name), Arg::Int(id as i32)]), say);
                                        }
                                    }
                                }
                            }
                            DirectRole::Rejoin { .. } => {}  // (its game makes no lobby: GameState Idle above)
                        }
                    }
                    "Launching" if !launched => {
                        launched = true;
                        say("The battle has begun");
                        log(&format!("the battle began after {} s; {}", game_from.elapsed().as_secs(), traffic(&link, seal.as_deref(), &label)));
                        if is_host {
                            let _ = api.call("POST", &format!("/api/v1/lobbies/{}/launched", lobby_id), Some(token), None);
                        }
                        // (its replay to the server as it grows: anyone may watch it, a few minutes behind)
                        if let (Some(dir), Some(game)) = (plan.replays.as_ref(), lobby["game"].as_str()) {
                            live = Some(crate::extra::LiveSender::start(api.clone(), token.to_string(), game.to_string(), dir.clone(), started));
                        }
                    }
                    "Ended" => say("The game has ended"),
                    _ => {}
                },
                // (ours: the host's game found what stops the battle, as another version or a missing map)
                "SC64Problem" if !launched => {
                    let why = m.arg(0);
                    say(&format!("The game can't start: {}", why));
                    cancel(&why);
                    close(why, "Closing the game: back to the lobby", &mut close_at);
                }
                // (each army's end, as the game was told it: for the result the server keeps)
                "GameResult" => results.add(&m.arg(0), &m.arg(1), &m.arg(2)),
                // (0.13.0: the in-game chat's /report and /ban, to the server as this player; the answer back to the game.
                // The server decides: a ban from anyone who isn't an admin is refused.)
                "ReforgedReport" => {
                    let (name, what) = (m.arg(0), m.arg(1));
                    let reason = format!("From the game's chat: {}", if what.trim().is_empty() { "(no reason given)" } else { what.trim() });
                    let text = match api.call("POST", "/api/v1/reports", Some(token), Some(&serde_json::json!({ "name": name, "reason": reason }))) {
                        Ok(_) => format!("The report on {} reached the admins", name),
                        Err(e) => format!("The report on {} couldn't be sent: {}", name, e),
                    };
                    say(&text);
                    send(Message::new("ReforgedAnswer", vec![s(&text)]), say);
                }
                "ReforgedBan" => {
                    let (name, why) = (m.arg(0), m.arg(2));
                    let days = m.arg(1).trim().parse::<i64>().unwrap_or(1).clamp(1, 3650);
                    let text = match api.call("POST", "/api/v1/admin/ban", Some(token), Some(&serde_json::json!({ "name": name, "days": days, "reason": why }))) {
                        Ok(_) => format!("{} is banned for {} day{}", name, days, if days == 1 { "" } else { "s" }),
                        Err(e) => format!("The ban on {} was refused: {}", name, e),
                    };
                    say(&text);
                    send(Message::new("ReforgedAnswer", vec![s(&text)]), say);
                }
                // (ours, task F: the game was saved; the seats written beside the save, for its resume)
                "SC64Saved" => {
                    let (path, label) = (m.arg(0), m.arg(1));
                    if path.to_ascii_lowercase().ends_with(".scfasavegame") {
                        let side = save_sidecar(lobby, me, &label, &extras.build, &gone);
                        match std::fs::write(format!("{}.sc64.json", path), serde_json::to_string_pretty(&side).unwrap_or_default()) {
                            Ok(()) => say(&format!("The game was saved: {} (resume it from the launcher)", label)),
                            Err(e) => say(&format!("The game was saved, but who sat where couldn't be kept beside it: {}", e)),
                        }
                    }
                }
                _ => {}
            },
            Ev::Gpg(None) => {}
            Ev::Lobby(e) => match e["kind"].as_str().unwrap_or("") {
                "cancelled" if !launched => {
                    let why = e["text"].as_str().unwrap_or("The start was called off.").to_string();
                    close(why.clone(), &format!("The start was called off: {}", why), &mut close_at);
                }
                "notice" => {
                    let text = e["text"].as_str().unwrap_or("").to_string();
                    say(&format!("Server notice: {}", text));
                    // (0.13.0: into the running game too, where the player sees it: the game's /moho64ui/reforged/hud.lua)
                    if !text.is_empty() {
                        send(Message::new("ReforgedNotice", vec![s(&text)]), say);
                    }
                }
                // (0.13.0) a player who left comes back: this game connects to them (their own launcher's rejoin)
                "rejoin" if launched => {
                    let (id, name) = (e["user"]["id"].as_i64().unwrap_or(-1), e["user"]["name"].as_str().unwrap_or("A player").to_string());
                    if id >= 0 && id != me_id {
                        members.insert(id, name.clone());
                        gone.remove(&id);
                        if let Some(k) = &keys {
                            k.want(id);
                        }
                        match link.peer_port(id) {
                            Ok(port) => {
                                say(&format!("{} is coming back into the battle ({} s after the game started)", name, started.elapsed().map(|d| d.as_secs()).unwrap_or(0)));
                                send(Message::new("ReforgedRejoinPeer", vec![s(&format!("127.0.0.1:{}", port)), s(&name), Arg::Int(id as i32)]), say);
                                if let Some(l) = &live {
                                    l.hurry(Duration::from_secs(3600));  // (net1: a Fast rejoin's catch-up may take minutes; the others' replay parts go every second meanwhile)
                                }
                            }
                            Err(e) => say(&format!("{} can't be connected to: {}", name, e)),
                        }
                    }
                }
                // (TODO 174, 0.23.15) this player is coming back too and their game is still starting: the other is named to it with the rest
                // (ReforgedRejoin above). Before, the news was lost: the two games never linked, and the battle stood still for everyone
                "rejoin" if rejoining => {
                    let (id, name) = (e["user"]["id"].as_i64().unwrap_or(-1), e["user"]["name"].as_str().unwrap_or("A player").to_string());
                    if id >= 0 && id != me_id {
                        members.insert(id, name.clone());
                        gone.remove(&id);
                        if let Some(k) = &keys {
                            k.want(id);
                        }
                        let _ = link.peer_port(id);
                        say(&format!("{} is coming back into the battle too", name));
                    }
                }
                "left" | "kicked" => {
                    let name = e["user"]["name"].as_str().unwrap_or("A player");
                    if let Some(id) = e["user"]["id"].as_i64() {
                        gone.insert(id);  // (their army the AI's from now on: so a save says)
                    }
                    say(&format!("{} left", name));
                }
                _ => {}
            },
            Ev::LobbyClosed => {
                if !launched {
                    close("The host closed the lobby.".into(), "The host closed the lobby", &mut close_at);
                }
            }
            Ev::Exited(code) => {
                exit_code = code;
                break;
            }
        }
    }
    polling.store(false, Ordering::Relaxed);
    follow_stop.store(true, Ordering::Relaxed);
    let (o, i) = link.counts();
    for n in link.take_notes() {
        log(&n);
    }
    log(&format!("ended{} after {} s; {}", if launched { "" } else { " before the battle" }, game_from.elapsed().as_secs(), traffic(&link, seal.as_deref(), &label)));
    say(&format!("The game closed; the relay carried {} packets out and {} in{}", o, i, if link.refused() > 0 { format!(" ({} refused: they did not open)", link.refused()) } else { String::new() }));
    link.stop();
    // (closed before the battle, and not because the start was called off: this member's game is gone, so the
    // others' can't start; said to them)
    if !launched && cancelled.is_none() {
        let why = if stop.load(Ordering::Relaxed) {
            let why = format!("{} left the start.", me_name);
            cancel(&why);
            why
        } else {
            // (fix-online3, TODO 70) whose game, and why it closed (closed.rs)
            let closed = crate::closed::of_run(&plan.args, exit_code);
            let why = format!("{}'s game closed before the battle. {}", me_name, closed.sentence());
            cancel_with(closed.json(&why, game_from.elapsed().as_secs()));
            why
        };
        cancelled = Some(why);
    }

    if let Some(l) = live.take() {
        let sent = l.finish();
        if sent > 0 {
            say(&format!("The live replay is complete on the server ({} KB)", sent / 1024));
        }
    }
    let mut replay_id = None;
    if launched {
        // (how it ended, as this player's game was told: the server settles the game from every player's account)
        let file = plan.replays.as_ref().and_then(|d| newest_replay(d, started));
        if let Some(game) = lobby["game"].as_str().filter(|_| !results.list.is_empty()) {
            let beats = file.as_deref().map(crate::extra::replay_beats).unwrap_or(0);
            match results.report(api, token, game, beats) {
                Ok(v) => say(&match v["status"].as_str() {
                    Some("done") if v["rated"] == true => "The result is in: a rated game".to_string(),
                    Some("done") => format!("The result is in (not rated: {})", v["why"].as_str().unwrap_or("")),
                    _ => "The result is in; the server waits for the other players' games to say the same".to_string(),
                }),
                Err(e) => say(&format!("The result couldn't be reported: {}", e)),
            }
        }
        if let Some(file) = file {
            match std::fs::read(&file) {
                Ok(bytes) => {
                    let map = lobby["setup"]["map"].as_str().or(lobby["map"].as_str()).unwrap_or("");
                    let title = lobby["name"].as_str().unwrap_or("Online game");
                    let path = format!("/api/v1/replays?game={}&title={}&map={}&players={}", url_escape(lobby["game"].as_str().unwrap_or("")), url_escape(title), url_escape(map),
                        url_escape(&me_name));
                    match api.post_bytes(&path, token, &bytes) {
                        Ok(v) => {
                            replay_id = v["id"].as_i64();
                            say(&format!("The replay is in the vault (#{}{})", replay_id.unwrap_or(0), if v["new"].as_bool() == Some(true) { "" } else { ", another player's copy kept" }));
                        }
                        Err(e) => say(&format!("The replay could not go to the vault: {}", e)),
                    }
                }
                Err(e) => say(&format!("The replay could not be read: {}", e)),
            }
        } else {
            say("No replay of this game was found for the vault");
        }
        let _ = api.call("POST", &format!("/api/v1/lobbies/{}/leave", lobby_id), Some(token), None);
    }
    Ok(DirectOutcome { launched, replay_id, exit_code, cancelled })
}

fn kill(pid: u32) {
    #[cfg(windows)]
    {
        // (PR-21: no console window for taskkill either; CREATE_NO_WINDOW keeps its output for .output())
        use std::os::windows::process::CommandExt;
        let _ = std::process::Command::new("taskkill").args(["/PID", &pid.to_string(), "/T", "/F"]).creation_flags(0x0800_0000).output();
    }
    #[cfg(not(windows))]
    {
        let _ = std::process::Command::new("kill").arg(pid.to_string()).output();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // (TODO 265) In a mission one who left keeps their seat in the save, where a battle's goes to an AI; with an army each too (TODO 340)
    #[test]
    fn a_missions_save_keeps_all_its_players() {
        use serde_json::json;
        let lobby = |o: Value| json!({ "members": [{ "id": 1, "name": "Alice" }], "setup": { "map": "X1CA_001", "options": o, "mods": [], "slots": [
            { "spot": 1, "kind": "player", "user": 1 }, { "spot": 2, "kind": "player", "user": 2, "seat_name": "Bob" }, { "spot": 3, "kind": "open" }] } });
        let gone = HashSet::from([2]);
        let seats = |o: Value| save_sidecar(&lobby(o), &json!({ "name": "Alice" }), "s", "ui-110", &gone)["seats"].as_array().unwrap().iter().map(|s| (s["kind"].clone(), s["user"].clone(), s["name"].clone())).collect::<Vec<_>>();
        for way in ["shared", "on"] {
            assert_eq!(seats(json!({ "ReforgedCoop": way }))[1], (json!("player"), json!(2), json!("Bob")));
        }
        assert_eq!(seats(json!({}))[1].0, json!("ai"));
        assert_eq!(seats(json!({ "ReforgedCoop": "shared" })).len(), 2);
    }

    // (relay3) The server says members cannot reach the game's relay: this PC, another player, several; nobody: no line
    #[test]
    fn a_line_when_a_member_cannot_reach_the_games_relay() {
        use serde_json::json;
        assert_eq!(unreached_line(&json!({ "relay": null })), None);
        assert_eq!(unreached_line(&json!({ "unreached": 0 })), None);
        assert!(unreached_line(&json!({ "unreached": 1, "you_unreached": true })).unwrap().starts_with("This PC can't reach the game's relay"));
        assert_eq!(unreached_line(&json!({ "unreached": 1, "you_unreached": false })).unwrap(), "A player can't reach the game's relay: the game may not connect for them");
        assert_eq!(unreached_line(&json!({ "unreached": 2, "you_unreached": false })).unwrap(), "2 players can't reach the game's relay: the game may not connect for them");
    }

    // A start whose game program can't be run: its link stops (it went on binding the ticket beside the next start's, for good), the
    // start is called off, and the launcher's log has the begin and the end with the relay, and nothing secret
    #[test]
    fn a_game_that_can_not_be_started_leaves_no_link_behind() {
        use serde_json::json;
        use std::io::{BufRead, BufReader, Read, Write};
        let relay = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
        relay.set_read_timeout(Some(Duration::from_millis(1500))).unwrap();
        let port = relay.local_addr().unwrap().port();
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let api = Api::new(&format!("http://127.0.0.1:{}", l.local_addr().unwrap().port()), "").unwrap();
        let asked = Arc::new(Mutex::new(Vec::<String>::new()));
        let a = asked.clone();
        std::thread::spawn(move || {
            for mut s in l.incoming().flatten() {
                let mut r = BufReader::new(s.try_clone().unwrap());
                let (mut line, mut first, mut len) = (String::new(), String::new(), 0usize);
                while r.read_line(&mut line).unwrap_or(0) > 2 {
                    if first.is_empty() {
                        first = line.clone();
                    }
                    if let Some(n) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                        len = n.trim().parse().unwrap_or(0);
                    }
                    line.clear();
                }
                let _ = r.take(len as u64).read_to_end(&mut Vec::new());
                a.lock().unwrap().push(first.clone());
                let body = if first.contains("/info") { json!({ "relay_port": port }) } else { json!({ "sealed": true, "relay": null, "send": {}, "recv": {} }) }.to_string();
                let _ = s.write_all(format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}", body.len(), body).as_bytes());
            }
        });
        let lobby = json!({ "id": 7, "host_id": 1, "starting": true, "members": [{ "id": 1, "name": "Kestrel" }, { "id": 2, "name": "Ostrava" }] });
        let plan = Plan { exe: std::env::temp_dir().join("sc64-no-such-program.exe"), args: vec![], cwd: None, replays: None, tail: vec![] };
        let log = Arc::new(Mutex::new(Vec::<String>::new()));
        let l2 = log.clone();
        let extras = DirectExtras { log: Some(Arc::new(move |x: &str| l2.lock().unwrap().push(x.to_string()))), ..Default::default() };
        let r = run_direct(&api, "tok", DirectRole::Join, &lobby, [0xAB; 16], &json!({ "id": 2, "name": "Ostrava" }), &plan, Arc::default(), &extras, &|_| {});
        assert!(r.is_err());
        assert!(asked.lock().unwrap().iter().any(|x| x.contains("/cancel")));
        // (what it sent before it stopped is read away; then nothing more comes, though a link binds twice a second)
        std::thread::sleep(Duration::from_millis(400));
        relay.set_nonblocking(true).unwrap();
        while relay.recv_from(&mut [0u8; 64]).is_ok() {}
        relay.set_nonblocking(false).unwrap();
        assert!(relay.recv_from(&mut [0u8; 64]).is_err(), "the link still binds");
        let log = log.lock().unwrap().join("\n");
        assert!(log.contains("lobby 7: starting, 2 players, relay: the main server, sealed") && log.contains("could not be started"), "{}", log);
        assert!(!log.contains("127.0.0.1") && !log.contains("abab") && !log.contains("Kestrel") && !log.contains("Ostrava"), "{}", log);
    }

    // (TODO 300) The game hears of cheats only from the server's own word on the lobby, before the scripts' arguments
    #[test]
    fn only_the_servers_word_gives_cheats() {
        for (lobby, told) in [
            (serde_json::json!({ "cheats": true }), true),
            (serde_json::json!({ "cheats": false, "setup": { "options": { "CheatsEnabled": "true" } } }), false),
            (serde_json::json!({ "setup": { "options": { "CheatsEnabled": "true" } } }), false),
            (serde_json::json!({ "cheats": "true" }), false),
            (serde_json::json!({}), false),
        ] {
            assert_eq!(cheats_told(&lobby), told, "{}", lobby);
        }
        let plan = Plan { exe: PathBuf::from("game.exe"), args: vec!["--a".into()], cwd: None, replays: None, tail: vec!["--".into(), "/x".into()] };
        let args = |cheats| game_command(&plan, 7, cheats).get_args().map(|a| a.to_string_lossy().into_owned()).collect::<Vec<_>>().join(" ");
        assert_eq!(args(false), "--a --gpgnet 127.0.0.1:7 -- /x");
        assert_eq!(args(true), "--a --gpgnet 127.0.0.1:7 --online-cheats -- /x");
    }

    // (PR-21) A program the session starts has no console: it can't open CON. Before 0.20.2 the game inherited the
    // starter's console, or Windows made a window for one when the starter (the launcher) had none.
    #[cfg(windows)]
    #[test]
    fn the_game_is_started_without_a_console() {
        let comspec = std::env::var("ComSpec").unwrap_or_else(|_| r"C:\Windows\System32\cmd.exe".into());
        let plan = Plan { exe: PathBuf::from(comspec), args: vec!["/d".into(), "/c".into(), "echo x>CON".into()], cwd: None, replays: None, tail: Vec::new() };
        let status = game_command(&plan, 1, false).status().expect("cmd.exe started");
        assert!(!status.success(), "the program opened a console (CON): it was started with one");
    }
}
