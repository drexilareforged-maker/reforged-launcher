// Online play and updates (step 6, 2026-11-30): the launcher's commands over launcher/online (our server's API, the
// game's link through the relay, a game's session) and the update of an installed copy.
//   The server: launcher/online.json { "server": "https://host:16500", "pin": "<its certificate's SHA-256>",
//   "update_key": "<the update key's public half>" } (SC64_SERVER, SC64_SERVER_PIN, SC64_UPDATE_KEY win: tests).
//   (relay3, next launcher) "mirrors": ["https://<a remote relay>:16502", ...]: the same server's API reached through a
//   remote relay (server/src/relayapi.rs: the connection passed on untouched, so the SAME pin holds). The launcher uses the
//   main address and, when it cannot be reached (refused, cut, out of reach, a certificate not ours, a route that stalls a
//   bigger answer: found within a few seconds by `route_check`), the first mirror that can, for the rest of this run (the main
//   address is tried first again at the next start, and whenever the route in use fails). Settings, Server connection:
//   Automatic (that), Direct (the main address only), Through Moscow (the mirrors only): launcher/settings.json
//   "serverRoute" "auto" | "direct" | "mirror". SC64_SERVER set: that server only, no mirrors (tests, a switch file).
//   The account: launcher/account.json { name, token } (the token only: never the password).
// One lobby at a time, the launcher's own (task E; requested: the multiplayer lobby in the launcher, not in
// the game, working as the Skirmish page does): `online_host` / `online_join` make or join it on the server;
// a watcher follows its events (the setup, who is Ready, the chat); the page changes it with `online_change` and
// `online_chat`; the host's `online_launch` starts it, and on the server's "launch" every member's launcher starts
// its game straight into the battle with its GPGNet link (the engine manifest's "online" launch). A start the games
// call off (another version, a missing map) brings everyone back to the lobby. The game's steps are lines the page
// shows.
use crate::{engine_manifests, engine_vars, fail, fill, find_engine, hidden, inside, plan, session_ok, sha256_hex, str_of, App, Base};
use crate::lobbypings::Phase;
use sc64_online::session::{self, DirectRole};
use sc64_online::{place, update, Api};
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[derive(Default)]
struct Inner {
    lines: Vec<String>,
    lobby: Option<Value>,
    running: bool,
    stop: Option<Arc<AtomicBool>>,
    progress: String, // (an update's download: "12 of 15 MB")
    /// (fix-install) What an update does after its download: placegame.rs's "unpack", "scanner", "held", "copy"
    phase: String,
    member: Option<Member>,
    /// The lobby's chat and what happened in it: { kind: "chat" | "info" | "warn", name, text }
    chat: Vec<Value>,
    /// The last start called off, and why (said on the page until the next start)
    notice: String,
    /// No game relay answers this PC (lobbypings.rs, while in a lobby): the page says so
    no_relay: bool,
    /// (0.13.0) Maps and mods fetched from the lobby's host so far: the page reads its lists again when it changes
    fetched: u64,
}

// This launcher in a lobby: its relay ticket, who it is, how its game starts, and the session the host launched with
struct Member {
    id: u64,
    ticket: [u8; 16],
    me: Value,
    game: Value,
    session: Option<String>,
    watch: Arc<AtomicBool>,
    /// A resumed game (task F): this PC's copy of the save and its SHA-256 (the host's own file; a joiner's fetched
    /// at the launch)
    resume: Option<(String, String)>,
}

// The folder this copy's engine keeps saved games in (its manifest's "saves"), for a resumed game's fetched save
fn saves_dir(root: &Path, game: &Value) -> Result<PathBuf, String> {
    let m = online_engine(root, str_of(game, "engine"))?;
    let dir = fill(str_of(m.get("saves").ok_or("That engine keeps no saved games.")?, "dir"), &Base::light(root).vars())?;
    Ok(PathBuf::from(dir))
}

// A resumed game's save on this PC: the lobby's, fetched from the server unless a copy with its SHA-256 is here
// already (Online/<its name>.SCFASaveGame in the saved games' folder, with who sat where beside it, so that this
// player may resume it later too)
fn fetch_save(root: &Path, game: &Value, lobby: &Value) -> Result<(String, String), String> {
    let resume = &lobby["setup"]["resume"];
    let sha = resume["sha256"].as_str().unwrap_or("").to_ascii_lowercase();
    if sha.len() != 64 {
        return Err("the lobby's saved game has no SHA-256".into());
    }
    let name: String = resume["name"].as_str().unwrap_or("Online game").chars().map(|c| if c.is_ascii_alphanumeric() || " _-,".contains(c) { c } else { '_' }).take(60).collect();
    let dir = saves_dir(root, game)?.join("Online");
    fs::create_dir_all(&dir).map_err(|e| format!("{}: {}", dir.display(), e))?;
    let to = dir.join(format!("{} {}.SCFASaveGame", name.trim(), &sha[..8]));
    if sha256_hex(&to).as_deref() != Some(sha.as_str()) {
        api(root)?.download(&format!("/api/v1/lobbies/{}/save", lobby["id"]), Some(&token(root)?), &to, &mut |_, _| {})?;
        if sha256_hex(&to).as_deref() != Some(sha.as_str()) {
            let _ = fs::remove_file(&to);
            return Err("the saved game fetched isn't the lobby's (its SHA-256 differs)".into());
        }
    }
    let _ = fs::write(format!("{}.sc64.json", to.display()), serde_json::to_string_pretty(resume).unwrap_or_default());
    Ok((to.display().to_string(), sha))
}

/// (U1, 2026-12-11) What the lobby's events answer when the host sent this member away ("You aren't in that lobby: the host
/// removed you. Their reason: X"), as the line the member reads; none when it is any other answer.
fn removed_line(error: &str) -> Option<String> {
    // (0.23.13) a lobby that starts by itself moved this member out (the server's auto.rs)
    if error.contains("didn't press Ready in time") {
        return Some("You were moved out of the lobby: you didn't press Ready in time.".to_string());
    }
    if error.contains("voted you out") {
        return Some("You were moved out of the lobby: the other players voted for it.".to_string());
    }
    if !error.contains("the host removed you") {
        return None;
    }
    match error.split_once("Their reason:").map(|(_, r)| r.trim()).filter(|r| !r.is_empty()) {
        Some(r) => Some(format!("The host removed you from the lobby. Their reason: {}", r)),
        None => Some("The host removed you from the lobby.".to_string()),
    }
}

fn chat_line(inner: &mut Inner, kind: &str, name: &str, text: &str) {
    inner.chat.push(json!({ "kind": kind, "name": name, "text": text }));
    if inner.chat.len() > 300 {
        inner.chat.drain(..100);
    }
}

#[derive(Default, Clone)]
pub struct Online {
    inner: Arc<Mutex<Inner>>,
}

impl Online {
    /// A game of a lobby's runs here, or starts
    pub(crate) fn game_on(&self) -> bool {
        self.inner.lock().unwrap().running
    }

    /// (TODO 340) The campaign mission's lobby this launcher is in
    pub(crate) fn mission_lobby_id(&self) -> Option<u64> {
        let s = self.inner.lock().unwrap();
        s.lobby.as_ref().filter(|l| l["campaign"] == true)?;
        s.member.as_ref().map(|m| m.id)
    }

    pub(crate) fn clear_progress(&self) {
        self.inner.lock().unwrap().progress.clear();
    }
}

pub(crate) struct Config {
    pub(crate) server: String,
    pub(crate) pin: String,
    pub(crate) update_key: String,
    /// (relay3) the API mirrors ("https://host:port"), none when SC64_SERVER is set
    pub(crate) mirrors: Vec<String>,
    /// (relay3) SC64_SERVER names the server (it wins: no mirrors, no choice)
    pub(crate) env_server: bool,
}

pub(crate) fn config(root: &Path) -> Config {
    let file: Value = fs::read_to_string(root.join("launcher").join("online.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(Value::Null);
    let get = |key: &str, env: &str| std::env::var(env).ok().filter(|v| !v.is_empty()).unwrap_or_else(|| str_of(&file, key).trim().to_string());
    let env_server = std::env::var("SC64_SERVER").ok().map_or(false, |v| !v.is_empty());
    // ("mirrors": ["https://..."] or [{ "url": "https://..." }]; at most 4, HTTPS or this PC's plain HTTP only (a loopback address))
    let mirrors = if env_server {
        Vec::new()
    } else {
        file["mirrors"].as_array().map(|a| a.iter().filter_map(|m| m.as_str().or_else(|| m["url"].as_str())).map(|m| m.trim().trim_end_matches('/').to_string())
            .filter(|m| m.starts_with("https://") || sc64_online::api::local(m)).take(4).collect()).unwrap_or_default()
    };
    Config { server: get("server", "SC64_SERVER"), pin: get("pin", "SC64_SERVER_PIN"), update_key: get("update_key", "SC64_UPDATE_KEY"), mirrors, env_server }
}

pub(crate) fn api(root: &Path) -> Result<Api, String> {
    api_timed(root, Duration::from_secs(10), Duration::from_secs(45))
}

/// (relay3) The Api on the route in use (the main address or a mirror: `route`), with these timeouts
pub(crate) fn api_timed(root: &Path, connect: Duration, read: Duration) -> Result<Api, String> {
    let c = config(root);
    if c.server.is_empty() {
        return Err("Online play isn't set up in this copy yet: it has no server's address.".into());
    }
    let (base, flag) = route(root, &c);
    let mut a = Api::with(&base, &c.pin, connect, read)?;
    if base != c.server {
        a = a.via(&c.server);
    }
    Ok(match flag {
        Some(f) => a.watch(f),
        None => a,
    })
}

/// (relay3) Settings, Server connection: "auto" (unless set), "direct", "mirror"
pub(crate) fn route_mode(root: &Path) -> String {
    match crate::read_settings(root).get("serverRoute").and_then(Value::as_str) {
        Some(m @ ("direct" | "mirror")) => m.to_string(),
        _ => "auto".to_string(),
    }
}

/// (relay3) The routes to try, in order: Automatic the main address then the mirrors; Direct the main one; Through Moscow the
/// mirrors (the main one when there are none)
pub(crate) fn candidates(c: &Config, mode: &str) -> Vec<String> {
    if c.env_server || c.mirrors.is_empty() {
        return vec![c.server.clone()];
    }
    match mode {
        "direct" => vec![c.server.clone()],
        "mirror" => c.mirrors.clone(),
        _ => std::iter::once(c.server.clone()).chain(c.mirrors.iter().cloned()).collect(),
    }
}

/// (relay3) The route chosen for this run: the candidates it was chosen among, the one that works (None: none did), when that
/// was found, and the flag the Apis on it set when one of their calls fails for the route
struct Chosen {
    key: String,
    base: Option<String>,
    /// when none worked: the route whose check failed the quickest (its calls fail at once too, so the page says the server
    /// can't be reached without waiting on a route that stalls)
    fallback: String,
    at: std::time::Instant,
    failed: Arc<AtomicBool>,
    /// each route's last check, for Settings: (route, Ok(ms) or the error)
    checks: Vec<(String, Result<u64, String>)>,
}

static CHOSEN: Mutex<Option<Chosen>> = Mutex::new(None);
/// When no route answered: the main address is used without checking again for this long (a server restarting does not make
/// every call wait for checks)
const NONE_WORKED_WAIT: Duration = Duration::from_secs(20);

/// (relay3) The route to use now, and the flag to watch it with (None: only one route, nothing to choose). The check runs only
/// when there is a choice and no route is chosen yet, or the chosen one failed: calls made meanwhile wait for its answer.
fn route(root: &Path, c: &Config) -> (String, Option<Arc<AtomicBool>>) {
    let cands = candidates(c, &route_mode(root));
    if cands.len() < 2 {
        return (cands.into_iter().next().unwrap_or_default(), None);
    }
    let key = cands.join(" ");
    let mut g = CHOSEN.lock().unwrap();
    if let Some(ch) = g.as_ref().filter(|ch| ch.key == key && !ch.failed.load(Ordering::Relaxed)) {
        match &ch.base {
            Some(b) => return (b.clone(), Some(ch.failed.clone())),
            None if ch.at.elapsed() < NONE_WORKED_WAIT => return (ch.fallback.clone(), None),
            None => {}
        }
    }
    let mut checks = Vec::new();
    let mut found = None;
    let mut quickest: Option<(Duration, String)> = None;
    for b in &cands {
        let t0 = std::time::Instant::now();
        let r = Api::with(b, &c.pin, sc64_online::api::CHECK_CONNECT, sc64_online::api::CHECK_READ).and_then(|a| a.route_check());
        let ok = r.is_ok();
        checks.push((b.clone(), r));
        if ok {
            found = Some(b.clone());
            break;
        }
        if quickest.as_ref().map_or(true, |(d, _)| t0.elapsed() < *d) {
            quickest = Some((t0.elapsed(), b.clone()));
        }
    }
    let fallback = quickest.map(|q| q.1).unwrap_or_else(|| cands[0].clone());
    let failed = Arc::new(AtomicBool::new(false));
    let first_was = g.as_ref().and_then(|ch| ch.base.clone());
    if found.as_ref() != first_was.as_ref() {
        crate::diag::log(root, &format!("server route: {} ({})", found.as_deref().map(|b| if *b == c.server { "the main address".to_string() } else { format!("the mirror {}", b) }).unwrap_or_else(|| "none answered".into()),
            checks.iter().map(|(b, r)| format!("{}: {}", b, match r { Ok(ms) => format!("ok in {} ms", ms), Err(e) => e.replace('|', " ") })).collect::<Vec<_>>().join("; ")));
    }
    *g = Some(Chosen { key, base: found.clone(), fallback: fallback.clone(), at: std::time::Instant::now(), failed: failed.clone(), checks });
    match found {
        Some(b) => (b, Some(failed)),
        None => (fallback, None),
    }
}

/// (TODO 389) The main address was out of reach and a mirror is in use, or the player chose "Through Moscow"
pub(crate) fn on_mirror(root: &Path) -> bool {
    let c = config(root);
    let mode = route_mode(root);
    if c.env_server || c.mirrors.is_empty() {
        return false;
    }
    mode == "mirror" || CHOSEN.lock().unwrap().as_ref().and_then(|ch| ch.base.clone()).map_or(false, |b| b != c.server)
}

/// (relay3) Settings, Server connection: the choice, the mirrors, the route in use (when one was chosen) and its checks
#[tauri::command]
pub fn server_route(app: tauri::State<'_, App>) -> Value {
    let Ok(root) = root_of(&app) else { return fail("no project folder") };
    let c = config(&root);
    let mode = route_mode(&root);
    let g = CHOSEN.lock().unwrap();
    let ch = g.as_ref().filter(|ch| ch.key == candidates(&c, &mode).join(" "));
    let using = match ch.and_then(|ch| ch.base.clone()) {
        Some(b) if b == c.server => "direct",
        Some(_) => "mirror",
        None if candidates(&c, &mode).len() < 2 => if mode == "mirror" && !c.mirrors.is_empty() { "mirror" } else { "direct" },
        None => "",
    };
    json!({ "ok": true, "mode": mode, "mirrors": c.mirrors.len(), "env": c.env_server, "using": using,
            "checks": ch.map(|ch| ch.checks.iter().map(|(b, r)| json!({ "mirror": *b != c.server, "ok": r.is_ok(), "ms": r.as_ref().ok(), "error": r.as_ref().err() })).collect::<Vec<_>>()).unwrap_or_default() })
}

/// (relay3) Settings, Server connection: set; the route is chosen again at the next call
#[tauri::command]
pub fn server_route_set(app: tauri::State<'_, App>, mode: String) -> Value {
    let Ok(root) = root_of(&app) else { return fail("no project folder") };
    if !["auto", "direct", "mirror"].contains(&mode.as_str()) {
        return fail("There is no such choice.");
    }
    let mut s = crate::read_settings(&root);
    if mode == "auto" {
        s.remove("serverRoute");
    } else {
        s.insert("serverRoute".into(), json!(mode));
    }
    match fs::write(crate::settings_file(&root), serde_json::to_string_pretty(&Value::Object(s)).unwrap_or_default()) {
        Ok(()) => {
            *CHOSEN.lock().unwrap() = None;
            json!({ "ok": true })
        }
        Err(e) => fail(format!("Could not save the setting: {}", e)),
    }
}

fn account_file(root: &Path) -> PathBuf {
    root.join("launcher").join("account.json")
}

pub(crate) fn account(root: &Path) -> Option<(String, String)> {
    let v: Value = serde_json::from_str(&fs::read_to_string(account_file(root)).ok()?).ok()?;
    Some((v["name"].as_str()?.to_string(), v["token"].as_str().filter(|t| !t.is_empty())?.to_string()))
}

/// (launcher 0.18.3) An online call's failure as the page shows it: a server out of reach is RF-601, with the
/// connection's own code (RF-2xx) in its detail; a launcher the server finds too old is RF-603. The server's own
/// reasons for anything else stay its words.
pub(crate) fn online_err(e: String) -> String {
    match sc64_online::api::code_of(&e) {
        Some(c) if c.starts_with("RF-2") => format!("RF-601|{}", e.replacen('|', ": ", 1)),
        _ if e.contains("too old for") => format!("RF-603|{}", e),
        _ => e,
    }
}

pub(crate) fn token(root: &Path) -> Result<String, String> {
    account(root).map(|a| a.1).ok_or_else(|| "Sign in first.".to_string())
}

pub(crate) fn keep_account(root: &Path, answer: &Value) -> Result<(), String> {
    let v = json!({ "name": answer["user"]["name"], "id": answer["user"]["id"], "token": answer["token"] });
    fs::write(account_file(root), serde_json::to_string_pretty(&v).unwrap()).map_err(|e| format!("The sign-in could not be kept: {}", e))
}

/// (TODO 293) The account's name as the server says it (`user`), kept in place of the old one: changed here, or from another PC
pub(crate) fn account_named(root: &Path, user: &Value) {
    let Ok(mut v) = fs::read_to_string(account_file(root)).map_err(|_| ()).and_then(|t| serde_json::from_str::<Value>(&t).map_err(|_| ())) else { return };
    if user["name"].as_str().map_or(false, |n| !n.is_empty()) && v["id"] == user["id"] && v["name"] != user["name"] {
        v["name"] = user["name"].clone();
        let _ = fs::write(account_file(root), serde_json::to_string_pretty(&v).unwrap());
    }
}

/// A development checkout (tools/release.ps1 is there): its game build changes only by that script, on the
/// maintainer's word, so the launcher installs no updates in it.
fn dev_checkout(root: &Path) -> bool {
    root.join("tools").join("release.ps1").is_file()
}

pub(crate) fn game_version_pub(root: &Path) -> String {
    game_version(root)
}

/// (0.18.3) A game build that brings its own shader compiler (its VERSION.json names the file's SHA-256 as
/// "dxcompiler_sha256": game ui-56 and later, built by the Reforged project from Microsoft's open-source code) and
/// has lost build-ui/dxcompiler.dll. A build without the field (ui-55 and older) had its compiler fetched apart, so
/// a missing one there is not counted: offering that build again would not bring it.
fn compiler_lost(root: &Path) -> bool {
    let play = root.join("releases").join("play");
    let v: Value = fs::read_to_string(play.join("VERSION.json")).ok()
        .and_then(|t| serde_json::from_str(t.trim_start_matches('\u{feff}')).ok()).unwrap_or(Value::Null);
    v["dxcompiler_sha256"].as_str().is_some() && !play.join("build-ui").join("dxcompiler.dll").is_file()
}

/// The game build this copy plays: releases/play/VERSION.json's "build".
pub(crate) fn game_version(root: &Path) -> String {
    fs::read_to_string(root.join("releases").join("play").join("VERSION.json"))
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(t.trim_start_matches('\u{feff}')).ok())
        .and_then(|v| v["build"].as_str().map(str::to_string))
        .unwrap_or_default()
}

pub(crate) fn root_of(app: &App) -> Result<PathBuf, String> {
    app.root.clone().ok_or_else(|| "The project folder was not found (set SC64_PROJECT to it).".to_string())
}

/// (launcher 0.20.4, PR-79) Blocking work, a call to a server that may never answer, run on the blocking pool and not on the
/// async runtime's own threads: those few threads also carry the window's drag, minimise and resize calls, so a slow route
/// held on all of them left the window unmovable until the call gave up. Used by the calls made at start and on a timer.
pub(crate) async fn off<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(work).await.map_err(|e| e.to_string())
}

pub(crate) fn ok(v: Result<Value, String>) -> Value {
    match v {
        Ok(mut v) => {
            if v.is_object() {
                v["ok"] = json!(true);
            }
            v
        }
        Err(e) => fail(e),
    }
}

#[tauri::command]
pub fn online_info(app: tauri::State<'_, App>, online: tauri::State<'_, Online>) -> Value {
    let Ok(root) = root_of(&app) else { return fail("no project folder") };
    let c = config(&root);
    let briefing = crate::briefing::pid().is_some();
    let s = online.inner.lock().unwrap();
    json!({
        "ok": true, "configured": !c.server.is_empty(), "server": c.server, "user": account(&root).map(|a| a.0),
        "lobby": s.lobby, "lines": s.lines, "running": s.running, "progress": s.progress, "phase": s.phase,
        "dev": dev_checkout(&root), "game": game_version(&root), "launcher": env!("CARGO_PKG_VERSION"),
        "member": s.member.is_some(), "me": s.member.as_ref().map(|m| m.me["id"].clone()), "chat": s.chat, "notice": s.notice, "fetched": s.fetched, "no_relay": s.no_relay,
        "briefing": briefing,
    })
}

#[tauri::command]
pub async fn online_signup(app: tauri::State<'_, App>, invite: String, name: String, password: String) -> Result<Value, String> {
    let root = root_of(&app)?;
    Ok(ok((|| {
        let v = api(&root)?.call("POST", "/api/v1/signup", None, Some(&json!({ "invite": invite, "name": name, "password": password }))).map_err(online_err)?;
        keep_account(&root, &v)?;
        Ok(json!({ "user": v["user"]["name"] }))
    })()))
}

#[tauri::command]
pub async fn online_signin(app: tauri::State<'_, App>, name: String, password: String) -> Result<Value, String> {
    let root = root_of(&app)?;
    Ok(ok((|| {
        let v = api(&root)?.call("POST", "/api/v1/signin", None, Some(&json!({ "name": name, "password": password }))).map_err(online_err)?;
        keep_account(&root, &v)?;
        Ok(json!({ "user": v["user"]["name"] }))
    })()))
}

#[tauri::command]
pub async fn online_signout(app: tauri::State<'_, App>) -> Result<Value, String> {
    let root = root_of(&app)?;
    if let (Ok(api), Some((_, t))) = (api(&root), account(&root)) {
        let _ = api.call("POST", "/api/v1/signout", Some(&t), None);
    }
    let _ = fs::remove_file(account_file(&root));
    Ok(json!({ "ok": true }))
}

// (a sign-in the server no longer takes is dropped, so the page asks for it again)
pub(crate) fn signed_call(root: &Path, method: &str, path: &str, body: Option<&Value>) -> Result<Value, String> {
    let r = api(root)?.call(method, path, Some(&token(root)?), body);
    if let Err(e) = &r {
        if e.contains("sign in again") {
            let _ = fs::remove_file(account_file(root));
        }
    }
    r.map_err(online_err)
}

#[tauri::command]
pub async fn online_lobbies(app: tauri::State<'_, App>) -> Result<Value, String> {
    let root = root_of(&app)?;
    off(move || ok(signed_call(&root, "GET", "/api/v1/lobbies?auto=1&campaign=1", None))).await  // (0.23.13: with the lobbies that start by themselves; TODO 265: and the campaign missions')
}

/// (launcher 0.17) One open lobby's starts, options and mods, for the games list's details pane (server 0.7.1's
/// GET /api/v1/lobbies/{id}/view). An older server has none: the pane shows the list's part only.
#[tauri::command]
pub async fn online_lobby_view(app: tauri::State<'_, App>, id: u64) -> Result<Value, String> {
    let root = root_of(&app)?;
    Ok(ok(signed_call(&root, "GET", &format!("/api/v1/lobbies/{}/view", id), None)))
}

#[tauri::command]
pub async fn online_replays(app: tauri::State<'_, App>) -> Result<Value, String> {
    let root = root_of(&app)?;
    Ok(ok(signed_call(&root, "GET", "/api/v1/replays?limit=100", None)))
}

// The engine online games run on: the one asked for when its manifest has an "online" launch, else the first that has
pub(crate) fn online_engine(root: &Path, wanted: &str) -> Result<Value, String> {
    let has = |m: &Value| m.pointer("/launch/online").is_some();
    if let Some(m) = find_engine(root, wanted).filter(has) {
        return Ok(m);
    }
    engine_manifests(root).into_iter().filter_map(|(_, m)| m.ok()).find(has).ok_or_else(|| "No installed engine can play online games.".to_string())
}

/// A replay of the vault fetched into the online engine's replays folder (vault-<id>.SCFAReplay): its path, for Watch.
#[tauri::command]
pub async fn online_replay_get(app: tauri::State<'_, App>, id: i64, engine: String) -> Result<Value, String> {
    let root = root_of(&app)?;
    Ok(ok((|| {
        let m = online_engine(&root, &engine)?;
        let dir = PathBuf::from(fill(str_of(m.get("replays").ok_or("That engine keeps no replays.")?, "dir"), &Base::light(&root).vars())?);
        let to = dir.join(format!("vault-{}.SCFAReplay", id));
        api(&root)?.download(&format!("/api/v1/replays/{}/file", id), Some(&token(&root)?), &to, &mut |_, _| {})?;
        Ok(json!({ "file": to.display().to_string(), "engine": str_of(&m, "id") }))
    })()))
}

// How this copy's game starts for an online battle (the engine's "online" launch), for `config` { engine,
// fullscreen, size }: checked when hosting or joining, so that a missing game is said then, not at the launch
// (TODO 245) A game's setup with the lobby's mods: the start finds the lobby's exact copy of each (modcopies.rs)
fn with_mods(game: &Value, lobby: &Value) -> Value {
    let mut g = game.clone();
    if g.is_object() && lobby["setup"]["map"].is_string() {
        g["lobby_map"] = json!(crate::mapcopies::of_setup(&lobby["setup"]));  // (TODO 253)
    }
    if g.is_object() {
        g["lobby_mode"] = lobby["setup"]["options"]["ReforgedMode"].clone();  // (0.24.0: unitpacks.rs)
    }
    if g.is_object() && lobby["setup"]["mods"].is_array() {
        g["lobby_mods"] = lobby["setup"]["mods"].clone();
    }
    g
}

fn game_plan(root: &Path, config: &Value) -> Result<session::Plan, String> {
    let m = online_engine(root, str_of(config, "engine"))?;
    let name = str_of(&m, "name").to_string();
    let base = Base::now(root);
    let p = plan(&base, &m, "online", config)?;
    let exe = engine_vars(&base, &m).ok().and_then(|v| v.s.get("exe").cloned()).unwrap_or_default();
    if !Path::new(&exe).is_file() {
        return Err(format!("{} is not installed: {}", name, exe));
    }
    for dir in [p.log.as_ref()].into_iter().flatten().filter_map(|f| f.parent()) {
        fs::create_dir_all(dir).map_err(|e| format!("Could not make {}: {}", dir.display(), e))?;
    }
    for (path, text) in &p.writes {
        fs::write(path, text).map_err(|e| format!("Could not write {}: {}", path.display(), e))?;
    }
    let replays = m.get("replays").and_then(|r| fill(str_of(r, "dir"), &base.vars()).ok()).map(PathBuf::from);
    Ok(session::Plan { exe: p.program.clone(), args: p.args.clone(), cwd: Some(p.cwd.clone()), replays, tail: p.tail.clone() })
}

// A game's lines in the launcher's own log (session.rs traffic: the relay used and packet counts, no address, ticket or key)
fn game_log(root: &Path) -> Arc<dyn Fn(&str) + Send + Sync> {
    let root = root.to_path_buf();
    Arc::new(move |line| crate::diag::log(&root, line))
}

// (TODO 253) A game started for a lobby that says no hash of its map's files: which copy it plays on is kept as soon as the game has
// begun its replay, for that replay and the game's saves (mapcopies.rs remember)
fn keep_map(root: &Path, online: &Online, lobby: &Value, replays: Option<PathBuf>) {
    let (Some(replays), Some(maps)) = (replays, crate::player_maps()) else { return };
    let (root, online, setup, since) = (root.to_path_buf(), online.clone(), lobby["setup"].clone(), std::time::SystemTime::now());
    let _ = std::thread::Builder::new().name("sc64-online-map".into()).spawn(move || {
        let Some((folder, files)) = crate::mapcopies::unsaid(&root, &maps, &setup) else { return };
        loop {
            let running = online.inner.lock().unwrap().running;
            if session::newest_replay(&replays, since).map_or(false, |f| crate::mapcopies::remember(&root, &folder, &files, &f)) || !running {
                return;
            }
            std::thread::sleep(Duration::from_secs(2));
        }
    });
}

// The lobby's start (the server's "launch"): this member's game, on a thread of its own (launcher/online session.rs
// run_direct). The host's starts with the session it launched; a joiner's from the host's game.
fn start_direct(root: &Path, online: &Online, lobby: Value) {
    // (0.23.13) A lobby that starts by itself: nobody pressed Launch, so the one of its players who has the host's part has
    // no game configuration yet. Their page makes it now from the lobby's setup, as it does when a host launches.
    if lobby["auto"].is_object() {
        let host = {
            let mut s = online.inner.lock().unwrap();
            match &mut s.member {
                Some(m) if lobby["host_id"].as_i64() == m.me["id"].as_i64() => {
                    m.session = None;
                    true
                }
                _ => false,
            }
        };
        if host {
            let (root, online) = (root.to_path_buf(), online.clone());
            let _ = std::thread::Builder::new().name("sc64-online-setup".into()).spawn(move || {
                ask_session(&online);
                start_now(&root, &online, lobby);
            });
            return;
        }
    }
    start_now(root, online, lobby)
}

/// (0.23.13) The launcher's window, for the one thing the page is asked for from here (ask_session): kept at the start.
static WINDOW: std::sync::OnceLock<tauri::AppHandle> = std::sync::OnceLock::new();

pub fn window_is(app: tauri::AppHandle) {
    let _ = WINDOW.set(app);
}

// The page asked for the game configuration of the lobby this launcher is in (ui/app.js autoSession; its answer is
// online_session): a script run in it, not something it looks for, because the timers of a minimised window hardly run.
fn ask_session(online: &Online) {
    for i in 0..200 {
        if i % 40 == 0 {
            if let Some(w) = WINDOW.get().and_then(|a| tauri::Manager::get_webview_window(a, "main")) {
                let _ = w.eval("window.autoSession && window.autoSession()");
            }
        }
        std::thread::sleep(Duration::from_millis(100));
        if online.inner.lock().unwrap().member.as_ref().map_or(true, |m| m.session.is_some()) {
            return;
        }
    }
}

fn start_now(root: &Path, online: &Online, lobby: Value) {
    let (ticket, me, game, session_text, own_resume) = {
        let s = online.inner.lock().unwrap();
        let Some(m) = &s.member else { return };
        if s.running {
            return;
        }
        (m.ticket, m.me.clone(), m.game.clone(), m.session.clone(), m.resume.clone())
    };
    let is_host = lobby["host_id"].as_i64() == me["id"].as_i64();
    // A resumed game (task F): only its seats play (a member watching starts no game); each game catches up from its
    // own copy of the save, the joiners' fetched now
    let mut extras = session::DirectExtras { resume: None, build: game_version(root), log: Some(game_log(root)) };
    if lobby["setup"]["resume"].is_object() {
        let seated = lobby["setup"]["slots"].as_array().map_or(false, |l| l.iter().any(|x| x["user"].as_i64() == me["id"].as_i64()));
        if !seated {
            let mut s = online.inner.lock().unwrap();
            chat_line(&mut s, "info", "", "The saved game goes on without you: only its seats play. Take an empty seat before the next launch to play.");
            return;
        }
        let fetched = if is_host { own_resume.ok_or_else(|| "the host's launcher has no copy of the saved game".to_string()) } else { fetch_save(root, &game, &lobby) };
        match fetched {
            Ok(r) => extras.resume = Some(r),
            Err(e) => {
                let name = me["name"].as_str().unwrap_or("A player").to_string();
                let _ = signed_call(root, "POST", &format!("/api/v1/lobbies/{}/cancel", lobby["id"]), Some(&json!({ "why": format!("{}'s launcher couldn't get the saved game: {}", name, e) })));
                let mut s = online.inner.lock().unwrap();
                chat_line(&mut s, "warn", "", &format!("The saved game couldn't be fetched: {}", e));
                return;
            }
        }
    }
    let role = if is_host {
        match session_text {
            Some(text) => DirectRole::Host {
                session: text,
                map: lobby["setup"]["map"].as_str().unwrap_or("").to_string(),
                game_name: lobby["name"].as_str().unwrap_or("Online game").to_string(),
            },
            None => {
                // (launched from another copy of this account: this one has no session to start with)
                let _ = signed_call(root, "POST", &format!("/api/v1/lobbies/{}/cancel", lobby["id"]), Some(&json!({ "why": "The host's launcher had no setup to start with: launch again." })));
                return;
            }
        }
    } else {
        DirectRole::Join
    };
    // (fix-launcher2, item 28: the lobby's generated map made as this game build's marker rule says, as every member's is; mapgen.rs)
    crate::mapgen::apply_marker_rule(root, lobby["setup"]["map"].as_str().unwrap_or(""));
    let prepared = (|| -> Result<(session::Plan, Api, String), String> { Ok((game_plan(root, &with_mods(&game, &lobby))?, api(root)?, token(root)?)) })();
    let (plan, api, token) = match prepared {
        Ok(x) => x,
        Err(e) => {
            let name = me["name"].as_str().unwrap_or("A player").to_string();
            let _ = signed_call(root, "POST", &format!("/api/v1/lobbies/{}/cancel", lobby["id"]), Some(&json!({ "why": format!("{}'s game couldn't start: {}", name, e) })));
            let mut s = online.inner.lock().unwrap();
            chat_line(&mut s, "warn", "", &format!("Your game couldn't start: {}", e));
            return;
        }
    };
    let stop = Arc::new(AtomicBool::new(false));
    {
        let mut s = online.inner.lock().unwrap();
        s.lines.clear();
        s.notice.clear();
        s.running = true;
        s.stop = Some(stop.clone());
    }
    crate::briefing::close();  // (TODO 340: after the game is said to run, so that none opens beside it)
    keep_map(root, online, &lobby, plan.replays.clone());
    let inner = online.inner.clone();
    let _ = std::thread::Builder::new().name("sc64-online-game".into()).spawn(move || {
        let say = |line: &str| {
            let mut s = inner.lock().unwrap();
            s.lines.push(line.to_string());
            if s.lines.len() > 200 {
                s.lines.drain(..100);
            }
        };
        let out = session::run_direct(&api, &token, role, &lobby, ticket, &me, &plan, stop, &extras, &say);
        let mut s = inner.lock().unwrap();
        s.running = false;
        s.stop = None;
        match out {
            Ok(o) if o.launched => {
                // (the battle was played: its lobby is done, and left)
                if let Some(m) = s.member.take() {
                    m.watch.store(true, Ordering::Relaxed);
                }
                s.lobby = None;
                let line = format!("The game is over{}", o.replay_id.map(|i| format!(": its replay is #{} in the vault", i)).unwrap_or_default());
                chat_line(&mut s, "info", "", &line);
            }
            Ok(o) => {
                let why = o.cancelled.unwrap_or_else(|| "The game closed before the battle.".into());
                s.notice = why.clone();
                chat_line(&mut s, "warn", "", &format!("Back in the lobby: {}", why));
                if let Some(m) = &mut s.member {
                    m.session = None;
                }
            }
            Err(e) => {
                s.notice = e.clone();
                chat_line(&mut s, "warn", "", &format!("The online game ended: {}", e));
            }
        }
    });
}

// The lobby's events, followed while this launcher is in it: the lobby as it is now (the page draws it), its chat and
// comings and goings as lines, and its start
fn watch_lobby(root: PathBuf, online: Online, id: u64, mut after: u64, me: i64, stop: Arc<AtomicBool>) {
    let _ = std::thread::Builder::new().name("sc64-online-lobby".into()).spawn(move || {
        let mut failures = 0;
        while !stop.load(Ordering::Relaxed) {
            let r = signed_call(&root, "GET", &format!("/api/v1/lobbies/{}/events?after={}&wait=20", id, after), None);
            if stop.load(Ordering::Relaxed) {
                return;
            }
            let v = match r {
                Ok(v) => {
                    failures = 0;
                    v
                }
                Err(e) => {
                    failures += 1;
                    if e.contains("aren't in that lobby") || e.contains("sign in again") {
                        let mut s = online.inner.lock().unwrap();
                        s.member = None;
                        if !s.running {
                            s.lobby = None;
                        }
                        // (U1, 2026-12-11) sent away by the host: told so, with the host's reason when there is one
                        chat_line(&mut s, "warn", "", &removed_line(&e).unwrap_or_else(|| "You're no longer in the lobby.".to_string()));
                        return;
                    }
                    std::thread::sleep(Duration::from_secs(if failures > 3 { 5 } else { 1 }));
                    continue;
                }
            };
            let lobby = v["lobby"].clone();
            let auto = lobby["auto"].is_object();  // (0.23.13: it starts by itself, nobody is its host)
            let mut launch = false;
            {
                let mut s = online.inner.lock().unwrap();
                for e in v["events"].as_array().cloned().unwrap_or_default() {
                    after = after.max(e["seq"].as_u64().unwrap_or(after));
                    let name = e["user"]["name"].as_str().unwrap_or("");
                    let text = e["text"].as_str().unwrap_or("");
                    match e["kind"].as_str().unwrap_or("") {
                        "chat" => chat_line(&mut s, "chat", name, text),
                        "joined" => chat_line(&mut s, "info", "", &format!("{} joined", name)),
                        "left" => chat_line(&mut s, "info", "", &format!("{} left", name)),
                        "kicked" if auto => chat_line(&mut s, "info", "", &format!("{} was moved out", name)),
                        "kicked" => chat_line(&mut s, "info", "", &format!("{} was removed by the host", name)),
                        "auto" => match text {
                            "ready" => chat_line(&mut s, "info", "", "The game can begin: everyone press Ready."),
                            "counts" => chat_line(&mut s, "info", "", "Everyone is ready: the game starts in a few seconds."),
                            _ => chat_line(&mut s, "info", "", "Waiting for more players."),
                        },
                        // (TODO 254, server 0.9.8: a generated map nobody there could make)
                        "newmap" => chat_line(&mut s, "info", "", "This generated map couldn't be made: the lobby has another one now."),
                        // (TODO 307, server 0.9.9)
                        "mapvote" => chat_line(&mut s, "info", "", "The players voted for another map: the lobby has a new one now."),
                        "launch" => {
                            launch = true;
                            chat_line(&mut s, "info", "", if auto { "The game begins: starting it…" } else { "The host launched the game: starting it…" });
                        }
                        "cancelled" => {
                            s.notice = text.to_string();
                            chat_line(&mut s, "warn", "", &format!("The start was called off: {}", text));
                        }
                        "closed" => chat_line(&mut s, "warn", "", "The lobby closed."),
                        "notice" => chat_line(&mut s, "warn", "", &format!("Server notice: {}", text)),
                        // (0.13.0: a member lacks the map or a mod: this launcher sends it if it has it; one sent:
                        // fetched if this PC lacks it)
                        "want" => {
                            if let Ok(w) = serde_json::from_str::<Value>(text) {
                                if e["user"]["id"].as_i64() != Some(me) {
                                    share_file(&root, &online, id, w);
                                }
                            }
                        }
                        "file" => {
                            if let Ok(w) = serde_json::from_str::<Value>(text) {
                                if e["user"]["id"].as_i64() != Some(me) {
                                    fetch_file(&root, &online, id, w);
                                }
                            }
                        }
                        _ => {}
                    }
                }
                let gone = v["closed"].as_bool() == Some(true) || (!lobby.is_null() && !lobby["members"].as_array().map_or(false, |l| l.iter().any(|m| m["id"].as_i64() == Some(me))));
                if gone {
                    if !lobby.is_null() && v["closed"].as_bool() != Some(true) {
                        chat_line(&mut s, "warn", "", if auto { "You were moved out of the lobby." } else { "The host removed you from the lobby." });
                    }
                    s.member = None;
                    if !s.running {
                        s.lobby = None;
                    }
                    return;
                }
                if !lobby.is_null() {
                    s.lobby = Some(lobby.clone());
                }
            }
            if launch {
                start_direct(&root, &online, lobby);
            }
        }
    });
}

fn free_for_a_game(root: &Path, online: &Online) -> Result<(), String> {
    let s = online.inner.lock().unwrap();
    if s.running {
        return Err("An online game is already running here. Close it first.".into());
    }
    drop(s);
    // (0.18.5) this copy's own games only, by their program's full path (main.rs own_game_running), as the Play page's
    // launch and an update check
    if let Some(other) = crate::own_game_running(root) {
        return Err(format!("{} is already running. Close it first.", other));
    }
    Ok(())
}

// In the lobby `answer` names (the server's to hosting or joining): kept, and followed
fn enter(root: &Path, online: &Online, answer: &Value, game: Value) -> Result<Value, String> {
    let ticket: [u8; 16] = sc64_online::api::unhex(answer["ticket"].as_str().unwrap_or("")).and_then(|t| t.try_into().ok()).ok_or("The server's answer has no relay ticket.")?;
    let id = answer["lobby"]["id"].as_u64().ok_or("The server's answer has no lobby.")?;
    // (a server from before the launcher's lobby makes the game's kind, with no setup: left, and said)
    if !answer["lobby"]["setup"].is_object() {
        let _ = signed_call(root, "POST", &format!("/api/v1/lobbies/{}/leave", id), None);
        return Err("The game's server is older than this launcher: it needs its update before lobbies work from here.".into());
    }
    let me = answer["you"].clone();
    let watch = Arc::new(AtomicBool::new(false));
    {
        let mut s = online.inner.lock().unwrap();
        if let Some(old) = s.member.take() {
            old.watch.store(true, Ordering::Relaxed);
        }
        s.member = Some(Member { id, ticket, me: me.clone(), game, session: None, watch: watch.clone(), resume: None });
        s.lobby = Some(answer["lobby"].clone());
        s.chat.clear();
        s.notice.clear();
        s.no_relay = false;
        s.lines.clear();
        chat_line(&mut s, "info", "", &format!("You're in {}.", answer["lobby"]["name"].as_str().unwrap_or("the lobby")));
    }
    watch_lobby(root.to_path_buf(), online.clone(), id, answer["lobby"]["seq"].as_u64().unwrap_or(0), me["id"].as_i64().unwrap_or(-1), watch.clone());
    send_stats(root.to_path_buf(), online.clone(), id, watch);
    if crate::briefing::pid().is_some() {
        crate::briefing::tell(root.to_path_buf(), online.clone());
    }
    Ok(json!({ "lobby": answer["lobby"] }))
}

// --- launcher 0.13.0: a member's ping and PC speed; the lobby's map and mods passed on; the 1v1 queue ---

/// This PC's speed, a score: SHA-256 over a megabyte, MB a second on one core for a quarter of a second (the game's
/// simulation runs mostly on one; a lobby compares players by it)
pub(crate) fn cpu_score() -> u32 {
    use sha2::{Digest, Sha256};
    let buf = vec![7u8; 1 << 20];
    let start = std::time::Instant::now();
    let mut n = 0u32;
    let mut h = Sha256::new();
    while start.elapsed() < Duration::from_millis(250) {
        h.update(&buf);
        n += 1;
    }
    let _ = h.finalize();
    (n as f64 / start.elapsed().as_secs_f64()).round() as u32
}

/// (next launcher) The main relay's address and the remote relays the server offers now (server 0.9.0 and later, in /api/v1/info:
/// those that are up): (id, address)
pub(crate) fn relay_targets(root: &Path) -> Result<(std::net::SocketAddr, Vec<(String, std::net::SocketAddr)>), String> {
    use std::net::ToSocketAddrs;
    let api = api(root)?;
    let info = api.call("GET", "/api/v1/info", None, None)?;
    let port = info["relay_port"].as_u64().ok_or("The server names no relay port.")? as u16;
    let main = (api.host().as_str(), port).to_socket_addrs().map_err(|e| e.to_string())?.find(|a| a.is_ipv4()).ok_or_else(|| "The relay has no IPv4 address.".to_string())?;
    let remote = info["relays"].as_array().map(|a| a.iter().take(8).filter_map(|r| Some((r["id"].as_str()?.to_string(), r["addr"].as_str()?.parse::<std::net::SocketAddr>().ok()?))).collect()).unwrap_or_default();
    Ok((main, remote))
}

/// The middle of eight trips to a relay, in ms. (relay3) Some(None): none of the eight came back (the relay does not answer
/// this PC: a network that blocks it); None: not measured (no UDP port here)
fn median_ping(addr: std::net::SocketAddr) -> Option<Option<u64>> {
    let mut rtts = sc64_online::extra::relay_ping(addr, 8, Duration::from_millis(40)).ok()?;
    rtts.sort_by(|a, b| a.partial_cmp(b).unwrap());
    Some(rtts.get(rtts.len() / 2).map(|m| m.round() as u64))
}

// (server 0.8.2) What goes to the lobby with the ping: the PC's speed and this launcher's version (a number, nothing of the
// player's), for the server's count of how online starts end. A server before 0.8.2 ignores the version.
fn stats_base() -> Value {
    // (next launcher, server 0.9.0) relay_proto: this launcher seals the game's traffic and can use a remote relay; a server before it ignores that
    json!({ "launcher": env!("CARGO_PKG_VERSION"), "relay_proto": sc64_online::seal::PROTO })
}

// This member's trips to the relays and the PC's speed, told to the lobby and kept current until its game begins (lobbypings.rs)
fn send_stats(root: PathBuf, online: Online, id: u64, watch: Arc<AtomicBool>) {
    let _ = std::thread::Builder::new().name("sc64-lobby-stats".into()).spawn(move || {
        let phase = || {
            let s = online.inner.lock().unwrap();
            let lobby = s.lobby.as_ref();
            let is = |key: &str| lobby.map_or(false, |l| l[key].as_bool() == Some(true));
            // (`watch` is this stay's own: set, or not the member's any more, when the lobby was left. The server says "in_game"
            // from the start on, with "starting" beside it until the battle runs: such a start may still fail)
            if watch.load(Ordering::Relaxed) || !s.member.as_ref().map_or(false, |m| Arc::ptr_eq(&m.watch, &watch)) || (is("in_game") && !is("starting")) {
                Phase::Over
            } else if s.running || is("starting") {
                Phase::Starting
            } else {
                Phase::Waiting
            }
        };
        let tell = |stats: &Value| signed_call(&root, "POST", &format!("/api/v1/lobbies/{}/me", id), Some(&json!({ "stats": stats }))).map(|_| ());
        let none = |none: bool| {
            let mut s = online.inner.lock().unwrap();
            if s.member.as_ref().map_or(false, |m| Arc::ptr_eq(&m.watch, &watch)) {
                s.no_relay = none;
            }
        };
        crate::lobbypings::keep(&phase, &|| relay_targets(&root), &median_ping, &tell, &none, stats_base(), cpu_score(), &Default::default());
    });
}

fn lobby_file_dir(root: &Path) -> PathBuf {
    root.join("launcher").join("cache").join("lobby")
}

// Where a map or a mod of that folder name that came from a lobby goes: our own maps folder (TODO 253), our own mods folder (TODO 245)
fn own_folder(root: &Path, kind: &str, name: &str) -> Option<PathBuf> {
    if name.is_empty() || name.contains(['/', '\\', ':']) || name.contains("..") {
        return None;
    }
    let base = if kind == "map" { crate::mapcopies::own_dir(&crate::player_maps()?) } else { crate::modcopies::own_folder(root).ok()? };
    Some(base.join(name))
}

// (0.18.0) A folder's files' bytes, counted until past `most` (then most + 1)
fn folder_bytes(dir: &Path, most: u64) -> u64 {
    let mut total = 0u64;
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in fs::read_dir(&d).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else {
                total += e.metadata().map(|m| m.len()).unwrap_or(0);
                if total > most {
                    return most + 1;
                }
            }
        }
    }
    total
}

// A member lacks the lobby's map or a mod that this PC has in the player's own folder: zipped and sent to the lobby.
// (0.18.5) When it can't be sent (the server refuses it: a map that isn't the vault's, a mod not approved, too large),
// this player's lobby says so and why; before, nothing was said and the member waited.
fn share_file(root: &Path, online: &Online, id: u64, want: Value) {
    let (kind, name) = (str_of(&want, "kind").to_string(), str_of(&want, "name").to_string());
    let (root, online) = (root.to_path_buf(), online.clone());
    let _ = std::thread::Builder::new().name("sc64-lobby-share".into()).spawn(move || {
        // (TODO 245, 253: only as the lobby has it, from whichever folder holds that copy)
        let setup = online.inner.lock().unwrap().lobby.as_ref().map(|l| l["setup"].clone()).unwrap_or(Value::Null);
        let from = own_folder(&root, &kind, &name).and_then(|_| if kind == "mod" { crate::modcopies::to_share(&Base::light(&root), &setup, &name) } else { map_here(&root, &setup, &name) });
        let Some(dir) = from.filter(|d| d.is_dir()) else { return };
        let tmp = lobby_file_dir(&root).join(format!("send-{}-{}.zip", kind, name.replace(' ', "_")));
        let sent = (|| -> Result<(), String> {
            // (0.18.0: the server takes 64 MB zipped at most; a mod folder of more than three times that isn't zipped
            // and sent: Total Mayhem's 720 MB took the host's PC minutes to zip, and was then refused. Such a mod
            // comes from the mod vault, or each player puts it in place.)
            if kind == "mod" && folder_bytes(&dir, 192 << 20) > 192 << 20 {
                return Err("it is over 192 MB, more than a lobby passes on: each player gets it from the mod vault or puts it in place".into());
            }
            let _ = fs::create_dir_all(tmp.parent().unwrap());
            let _ = fs::remove_file(&tmp);
            let mut c = Command::new(crate::diag::tar_exe());
            c.arg("-a").arg("-c").arg("-f").arg(crate::diag::tar_path(&tmp)).arg("-C").arg(crate::diag::tar_path(dir.parent().unwrap())).arg(dir.file_name().unwrap_or_default());
            if !hidden(&mut c).output().map(|o| o.status.success()).unwrap_or(false) {
                return Err("it couldn't be zipped".into());
            }
            let bytes = fs::read(&tmp).map_err(|_| "it couldn't be zipped".to_string())?;
            let path = format!("/api/v1/lobbies/{}/files?kind={}&name={}", id, kind, crate::extras::q(&name));
            api(&root)?.post_bytes(&path, &token(&root)?, &bytes).map(|_| ())
        })();
        let _ = fs::remove_file(&tmp);
        if let Err(e) = sent {
            let mut s = online.inner.lock().unwrap();
            if s.lobby.as_ref().and_then(|l| l["id"].as_u64()) == Some(id) {
                chat_line(&mut s, "warn", "", &format!("The {} {} couldn't be passed on to the lobby: {}", if kind == "map" { "map" } else { "mod" }, name, plain_error(&e)));
            }
        }
    });
}

// (TODO 253) The lobby's map on this PC: the host's exact copy, or, when his launcher gives no hash, the one in use
fn map_here(root: &Path, setup: &Value, name: &str) -> Option<PathBuf> {
    let (folder, files) = crate::mapcopies::of_setup(setup);
    let maps = crate::player_maps()?;
    if !folder.eq_ignore_ascii_case(name) {
        return None;
    }
    if files.is_empty() { crate::mapcopies::picked(root, &maps, name) } else { crate::mapcopies::exact(root, &maps, name, &files) }
}

// An error for a lobby's line: a coded one ("RF-205|the server ...") as its words, the code after them
fn plain_error(e: &str) -> String {
    match e.split_once('|') {
        Some((code, said)) if code.starts_with("RF-") => format!("{} ({})", said, code),
        _ => e.to_string(),
    }
}

// A map or mod the host's launcher sent: fetched when this PC lacks it, checked to stay in its folder, unpacked into
// the player's own folder; the map list made again
fn fetch_file(root: &Path, online: &Online, id: u64, file: Value) {
    let (kind, name) = (str_of(&file, "kind").to_string(), str_of(&file, "name").to_string());
    let (root, online) = (root.to_path_buf(), online.clone());
    let _ = std::thread::Builder::new().name("sc64-lobby-fetch".into()).spawn(move || {
        let Some(dir) = own_folder(&root, &kind, &name) else { return };
        // (TODO 245: a mod of that folder name may be here and be another one: only the lobby's exact copy counts as here)
        let setup = online.inner.lock().unwrap().lobby.as_ref().map(|l| l["setup"].clone()).unwrap_or(Value::Null);
        let want = if kind == "mod" {
            if crate::modcopies::to_share(&Base::light(&root), &setup, &name).is_some() {
                return;
            }
            let Some(w) = crate::modcopies::in_lobby(&setup, &name) else { return };  // (not one of this lobby's)
            Some(w)
        } else if map_here(&root, &setup, &name).is_some() || !str_of(&setup, "map").eq_ignore_ascii_case(&name) {
            return;  // (TODO 253: the lobby's own copy is here, not only one of that name; or it is on another map by now)
        } else {
            None
        };
        let said = (|| -> Result<String, String> {
            let tmp = lobby_file_dir(&root).join(format!("got-{}-{}.zip", kind, name.replace(' ', "_")));
            api(&root)?.download(&format!("/api/v1/lobbies/{}/files?kind={}&name={}", id, kind, crate::extras::q(&name)), Some(&token(&root)?), &tmp, &mut |_, _| {})?;
            let names = crate::extras::zip_names(&tmp)?;
            let prefix = format!("{}/", name.to_ascii_lowercase());
            if names.iter().any(|n| !crate::extras::safe_entry(n) || !n.to_ascii_lowercase().starts_with(&prefix)) {
                let _ = fs::remove_file(&tmp);
                return Err("it holds files outside its folder".into());
            }
            if kind == "mod" {
                // (beside our folder first, checked to be the lobby's, then put in place)
                let aside = dir.parent().unwrap().with_file_name("mods-lobby-partial").join(format!("{}", id));
                let _ = fs::remove_dir_all(&aside);
                let put = crate::extras::unzip(&tmp, &aside).and_then(|_| {
                    let top = fs::read_dir(&aside).ok().and_then(|mut l| l.next()).and_then(|e| e.ok()).ok_or("it is empty")?.path();
                    crate::modcopies::put(&root, &top, want.as_ref())
                });
                let _ = fs::remove_file(&tmp);
                let _ = fs::remove_dir_all(&aside);
                let _ = fs::remove_dir(aside.parent().unwrap());
                return put.map(|x| x.1);
            }
            // (TODO 253: beside our folder first, checked to be the host's, then put in place; the player's own is not touched. The
            // server passes on the vault's copy of a map, whatever the host's launcher sent)
            let _one = crate::mapcopies::fetching();
            let aside = dir.parent().unwrap().with_file_name("maps-lobby-partial");
            let _ = fs::remove_dir_all(&aside);
            let put = crate::mapcopies::unzip_map(&tmp, &name, &aside)
                .and_then(|_| crate::mapcopies::put(&root, &crate::player_maps().ok_or("no Documents folder")?, &aside.join(&name), &crate::mapcopies::of_setup(&setup).1));
            let _ = fs::remove_file(&tmp);
            let _ = fs::remove_dir_all(&aside);
            let said = put?;
            let _ = crate::make_catalog(&root);
            Ok(said)
        })();
        let mut s = online.inner.lock().unwrap();
        match said {
            Ok(aside) => {
                s.fetched += 1;
                chat_line(&mut s, "info", "", &format!("Got the {} {} from the lobby.", if kind == "map" { "map" } else { "mod" }, name));
                if !aside.is_empty() {
                    chat_line(&mut s, "warn", "", &aside);
                }
            }
            Err(e) => chat_line(&mut s, "warn", "", &format!("The {} {} couldn't be fetched: {}", kind, name, e)),
        }
    });
}

/// This PC lacks the lobby's map or a mod: the lobby's other launchers are asked for it (the host's sends it)
#[tauri::command]
pub async fn online_want(app: tauri::State<'_, App>, online: tauri::State<'_, Online>, kind: String, name: String) -> Result<Value, String> {
    let root = root_of(&app)?;
    Ok(ok((|| {
        let id = lobby_id(&online)?;
        let v = signed_call(&root, "POST", &format!("/api/v1/lobbies/{}/want", id), Some(&json!({ "kind": kind, "name": name })))?;
        // (sent already: fetched now)
        if v["there"] == true {
            fetch_file(&root, &online, id, json!({ "kind": kind, "name": name }));
        }
        Ok(v)
    })()))
}

/// The 1v1 queue: in (with the player's faction and game build) or out
#[tauri::command]
pub async fn online_queue(app: tauri::State<'_, App>, online: tauri::State<'_, Online>, join: bool, config: Value) -> Result<Value, String> {
    let root = root_of(&app)?;
    Ok(ok((|| {
        if join {
            free_for_a_game(&root, &online)?;
            game_plan(&root, &game_of(&config))?;
        }
        signed_call(&root, "POST", "/api/v1/queue", Some(&json!({ "join": join, "faction": config["faction"].as_u64().unwrap_or(1), "version": game_version(&root) })))
    })()))
}

/// The queue asked how it stands; a match found: into its lobby, as a join
#[tauri::command]
pub async fn online_queue_poll(app: tauri::State<'_, App>, online: tauri::State<'_, Online>, config: Value) -> Result<Value, String> {
    let root = root_of(&app)?;
    Ok(ok((|| {
        let v = signed_call(&root, "GET", "/api/v1/queue", None)?;
        if v["matched"] == true {
            let already = online.inner.lock().unwrap().member.as_ref().map(|m| Some(m.id) == v["lobby"]["id"].as_u64()).unwrap_or(false);
            if !already {
                enter(&root, &online, &v, game_of(&config))?;
                let _ = signed_call(&root, "POST", "/api/v1/queue", Some(&json!({ "join": false })));
            }
            return Ok(json!({ "matched": true, "lobby": v["lobby"] }));
        }
        Ok(v)
    })()))
}

fn game_of(config: &Value) -> Value {
    json!({ "engine": str_of(config, "engine"), "fullscreen": config["fullscreen"].as_bool().unwrap_or(false), "size": str_of(config, "size") })
}

/// config: { name, locked, map, spots, setup: the Skirmish page's { options, mods, slots }, faction, engine,
/// fullscreen, size }
#[tauri::command]
pub async fn online_host(app: tauri::State<'_, App>, online: tauri::State<'_, Online>, config: Value) -> Result<Value, String> {
    let root = root_of(&app)?;
    Ok(ok((|| {
        free_for_a_game(&root, &online)?;
        let game = game_of(&config);
        game_plan(&root, &game)?;
        let map = str_of(&config, "map").to_string();
        if map.is_empty() || map.contains(['/', '\\', ':']) || map.contains("..") {
            return Err("Pick a map first.".into());
        }
        let body = json!({ "name": str_of(&config, "name"), "map": map, "locked": config["locked"].as_bool().unwrap_or(false),
                           "max_players": config["spots"].as_u64().unwrap_or(8), "version": game_version(&root), "mode": 2,
                           "setup": config["setup"], "faction": config["faction"].as_u64().unwrap_or(1),
                           "campaign": config["campaign"] == true, "launcher": env!("CARGO_PKG_VERSION") });
        let answer = signed_call(&root, "POST", "/api/v1/lobbies", Some(&body))?;
        if config["campaign"] == true {
            mission_lobby(&root, &answer)?;
        }
        enter(&root, &online, &answer, game)
    })()))
}

/// (TODO 265) A campaign mission's lobby, asked for: a server that does not know them makes an ordinary one of it, which would
/// start the mission wrongly. It is left again, and said.
fn mission_lobby(root: &Path, answer: &Value) -> Result<(), String> {
    if answer["lobby"]["campaign"] == true {
        return Ok(());
    }
    if let Some(id) = answer["lobby"]["id"].as_u64() {
        let _ = signed_call(root, "POST", &format!("/api/v1/lobbies/{}/leave", id), None);
    }
    Err("This server can't host campaign missions yet. They come with the server's update.".into())
}

/// A saved online game resumed (task F): config { file (the save), name, locked, engine, fullscreen, size }. Its seats
/// (`<file>.sc64.json`, written when it was saved) become a lobby of its own; the save goes to the server, so that the
/// others' launchers fetch it. Only the game build it was made with can resume it: another plays a different game.
#[tauri::command]
pub async fn online_resume(app: tauri::State<'_, App>, online: tauri::State<'_, Online>, config: Value) -> Result<Value, String> {
    let root = root_of(&app)?;
    Ok(ok((|| {
        free_for_a_game(&root, &online)?;
        let game = game_of(&config);
        game_plan(&root, &game)?;
        let file = PathBuf::from(str_of(&config, "file"));
        let dir = saves_dir(&root, &game)?;
        if !inside(&dir, &file) || !file.is_file() {
            return Err("That isn't one of this copy's saved games.".into());
        }
        let side: Value = fs::read_to_string(format!("{}.sc64.json", file.display())).ok().and_then(|t| serde_json::from_str(&t).ok())
            .ok_or("That saved game isn't an online game's: continue it from Replays instead.")?;
        let build = game_version(&root);
        let made = side["build"].as_str().unwrap_or("");
        if !made.is_empty() && made != build {
            return Err(format!("That game was saved with game build {}, and this copy has {}: only the build it was made with can resume it (it can still be watched as a replay).", made, build));
        }
        let bytes = fs::read(&file).map_err(|e| format!("{}: {}", file.display(), e))?;
        let sha = sha256_hex(&file).ok_or("The saved game couldn't be read.")?;
        let mut resume = side.clone();
        resume["sha256"] = json!(sha);
        resume["bytes"] = json!(bytes.len());
        crate::mapcopies::name_copy(&root, &file, &mut resume["options"]);  // (TODO 253: the lobby then says it, though the first one didn't)
        let title = str_of(&config, "name").trim().to_string();
        let title = if title.is_empty() { format!("{} (resumed)", side["lobby"].as_str().unwrap_or("Online game")) } else { title };
        let body = json!({ "name": title, "map": side["map"], "locked": config["locked"].as_bool().unwrap_or(true), "version": build, "mode": 2,
                           "max_players": side["seats"].as_array().map_or(2, |s| s.len()), "resume": resume, "launcher": env!("CARGO_PKG_VERSION") });
        let answer = signed_call(&root, "POST", "/api/v1/lobbies", Some(&body))?;
        if side["options"]["ReforgedCoop"].is_string() {
            mission_lobby(&root, &answer)?;
        }
        let id = answer["lobby"]["id"].as_u64().ok_or("The server's answer has no lobby.")?;
        if let Err(e) = api(&root)?.post_bytes(&format!("/api/v1/lobbies/{}/save", id), &token(&root)?, &bytes) {
            let _ = signed_call(&root, "POST", &format!("/api/v1/lobbies/{}/leave", id), None);
            return Err(format!("The saved game couldn't go to the server: {}", e));
        }
        let entered = enter(&root, &online, &answer, game)?;
        if let Some(m) = &mut online.inner.lock().unwrap().member {
            m.resume = Some((file.display().to_string(), sha));
        }
        Ok(entered)
    })()))
}

/// config: { id | code, faction, engine, fullscreen, size }
#[tauri::command]
pub async fn online_join(app: tauri::State<'_, App>, online: tauri::State<'_, Online>, config: Value) -> Result<Value, String> {
    let root = root_of(&app)?;
    Ok(ok((|| {
        free_for_a_game(&root, &online)?;
        let game = game_of(&config);
        game_plan(&root, &game)?;
        let code = str_of(&config, "code").trim().to_string();
        let mut body = if code.is_empty() { json!({ "id": config["id"] }) } else { json!({ "code": code }) };
        body["client"] = json!(2);
        body["version"] = json!(game_version(&root));
        body["faction"] = json!(config["faction"].as_u64().unwrap_or(1));
        body["launcher"] = json!(env!("CARGO_PKG_VERSION"));  // (a campaign mission's lobby takes only a launcher that knows it)
        let answer = signed_call(&root, "POST", "/api/v1/lobbies/join", Some(&body))?;
        // (the host's game build, when it says one: both must be the same to play, so it's said before the lobby)
        let (theirs, mine) = (answer["lobby"]["version"].as_str().unwrap_or("").to_string(), game_version(&root));
        if !theirs.is_empty() && !mine.is_empty() && theirs != mine {
            if let Some(id) = answer["lobby"]["id"].as_u64() {
                let _ = signed_call(&root, "POST", &format!("/api/v1/lobbies/{}/leave", id), None);
            }
            return Err(format!("That lobby plays game version {}, and you have {}. Both players need the same version: update first.", theirs, mine));
        }
        enter(&root, &online, &answer, game)
    })()))
}

fn lobby_id(online: &Online) -> Result<u64, String> {
    online.inner.lock().unwrap().member.as_ref().map(|m| m.id).ok_or_else(|| "You aren't in a lobby.".to_string())
}

fn keep_lobby(online: &Online, answer: &Value) {
    if answer["lobby"].is_object() {
        online.inner.lock().unwrap().lobby = Some(answer["lobby"].clone());
    }
}

/// A change to the lobby: the host's (`mine` false: the map, options, a start, a swap) or this player's own
/// (`mine` true: their start, faction, team, colour, Ready). The answer has the lobby as it is now.
#[tauri::command]
pub async fn online_change(app: tauri::State<'_, App>, online: tauri::State<'_, Online>, op: Value, mine: bool) -> Result<Value, String> {
    let root = root_of(&app)?;
    Ok(ok((|| {
        let id = lobby_id(&online)?;
        let answer = signed_call(&root, "POST", &format!("/api/v1/lobbies/{}/{}", id, if mine { "me" } else { "setup" }), Some(&op))?;
        keep_lobby(&online, &answer);
        Ok(answer)
    })()))
}

#[tauri::command]
pub async fn online_chat(app: tauri::State<'_, App>, online: tauri::State<'_, Online>, text: String) -> Result<Value, String> {
    let root = root_of(&app)?;
    Ok(ok((|| {
        let id = lobby_id(&online)?;
        signed_call(&root, "POST", &format!("/api/v1/lobbies/{}/chat", id), Some(&json!({ "text": text })))
    })()))
}

#[tauri::command]
pub async fn online_kick(app: tauri::State<'_, App>, online: tauri::State<'_, Online>, user: i64, reason: Option<String>) -> Result<Value, String> {
    let root = root_of(&app)?;
    Ok(ok((|| {
        let id = lobby_id(&online)?;
        // (U1, 2026-12-11: the host's reason, told to the member sent away; the server limits it)
        let reason: String = reason.unwrap_or_default().chars().filter(|c| !c.is_control()).take(120).collect();
        let answer = signed_call(&root, "POST", &format!("/api/v1/lobbies/{}/kick", id), Some(&json!({ "user": user, "reason": reason.trim() })))?;
        keep_lobby(&online, &answer);
        Ok(answer)
    })()))
}

/// (0.23.13) The page's answer to ask_session: the game configuration of the lobby it is in, checked as a host's own is.
#[tauri::command]
pub async fn online_session(online: tauri::State<'_, Online>, session: String) -> Result<Value, String> {
    if !session_ok(&session) {
        return Ok(fail("The setup isn't a plain game configuration."));
    }
    let mut s = online.inner.lock().unwrap();
    let mine = s.lobby.as_ref().map_or(false, |l| l["auto"].is_object());
    if let Some(m) = s.member.as_mut().filter(|m| mine && m.session.is_none()) {
        m.session = Some(session);
    }
    Ok(json!({ "ok": true }))
}

/// (0.23.13) A vote in a lobby that starts by itself: { "start": bool }, or { "out": user, "on": bool } (the server's auto.rs vote).
#[tauri::command]
pub async fn online_vote(app: tauri::State<'_, App>, online: tauri::State<'_, Online>, vote: Value) -> Result<Value, String> {
    let root = root_of(&app)?;
    Ok(ok((|| {
        let id = lobby_id(&online)?;
        let answer = signed_call(&root, "POST", &format!("/api/v1/lobbies/{}/vote", id), Some(&vote))?;
        keep_lobby(&online, &answer);
        Ok(answer)
    })()))
}

/// (U3, 2026-12-11) The host's draw at launch: the start positions (and with "Random map" the map) the page drew from the
/// lobby's setup `op.rev`, sent as one change before the Launch (the server's lobby.rs draw: the host's alone, the
/// setup's current rev, everyone Ready).
#[tauri::command]
pub async fn online_draw(app: tauri::State<'_, App>, online: tauri::State<'_, Online>, op: Value) -> Result<Value, String> {
    let root = root_of(&app)?;
    Ok(ok((|| {
        let id = lobby_id(&online)?;
        let answer = signed_call(&root, "POST", &format!("/api/v1/lobbies/{}/draw", id), Some(&op))?;
        keep_lobby(&online, &answer);
        Ok(answer)
    })()))
}

/// The host's Launch: `session` is the game configuration the page made from the lobby's setup `rev` (as Skirmish
/// makes its own: launcher/ui/api.js Session), checked as a Skirmish session is. The server then tells every member,
/// and each launcher starts its game (the watcher above).
#[tauri::command]
pub async fn online_launch(app: tauri::State<'_, App>, online: tauri::State<'_, Online>, session: String, rev: u64) -> Result<Value, String> {
    let root = root_of(&app)?;
    Ok(ok((|| {
        let id = lobby_id(&online)?;
        // (a resumed game: its setup is the save's, written here with this PC's copy of it; task F)
        let session = {
            let s = online.inner.lock().unwrap();
            match (&s.lobby, s.member.as_ref().and_then(|m| m.resume.clone())) {
                (Some(l), Some((file, _))) if l["setup"]["resume"].is_object() => session::resume_session(l, &file),
                _ => session,
            }
        };
        if !session_ok(&session) {
            return Err("The setup isn't a plain game configuration.".into());
        }
        free_for_a_game(&root, &online)?;
        if let Some(m) = &mut online.inner.lock().unwrap().member {
            m.session = Some(session);
        }
        let answer = signed_call(&root, "POST", &format!("/api/v1/lobbies/{}/launch", id), Some(&json!({ "rev": rev })));
        if answer.is_err() {
            if let Some(m) = &mut online.inner.lock().unwrap().member {
                m.session = None;
            }
        }
        let answer = answer?;
        keep_lobby(&online, &answer);
        Ok(answer)
    })()))
}

/// Leaves the lobby: a game under way is closed (and its session leaves), else the lobby is left now.
#[tauri::command]
pub async fn online_leave(app: tauri::State<'_, App>, online: tauri::State<'_, Online>) -> Result<Value, String> {
    let root = root_of(&app)?;
    let (stop, member) = {
        let mut s = online.inner.lock().unwrap();
        let member = s.member.take();
        if !s.running {
            s.lobby = None;
        }
        (s.stop.clone(), member)
    };
    if let Some(stop) = stop {
        stop.store(true, Ordering::Relaxed);
    }
    if let Some(m) = member {
        m.watch.store(true, Ordering::Relaxed);
        let _ = signed_call(&root, "POST", &format!("/api/v1/lobbies/{}/leave", m.id), None);
    }
    Ok(json!({ "ok": true }))
}

// (0.13.0) Back into a battle under way that this player left: the ones they may come back to, and coming back
#[tauri::command]
pub async fn online_rejoinable(app: tauri::State<'_, App>) -> Result<Value, String> {
    let root = root_of(&app)?;
    Ok(ok(signed_call(&root, "GET", "/api/v1/rejoin", None)))
}

/// id: the battle's lobby; config: { engine, fullscreen, size }. The game catches up from the battle's replay, then
/// plays on with the others (online/src/session.rs DirectRole::Rejoin).
#[tauri::command]
pub async fn online_rejoin(app: tauri::State<'_, App>, online: tauri::State<'_, Online>, id: u64, config: Value) -> Result<Value, String> {
    let root = root_of(&app)?;
    Ok(ok((|| {
        free_for_a_game(&root, &online)?;
        let game = game_of(&config);
        let mut plan = game_plan(&root, &game)?;
        let (api, token) = (api(&root)?, token(&root)?);
        let v = signed_call(&root, "POST", &format!("/api/v1/lobbies/{}/rejoin", id), Some(&json!({ "version": game_version(&root), "relay_proto": sc64_online::seal::PROTO, "launcher": env!("CARGO_PKG_VERSION") })))?;
        let ticket: [u8; 16] = sc64_online::api::unhex(v["ticket"].as_str().unwrap_or("")).and_then(|t| t.try_into().ok()).ok_or("The server's answer has no relay ticket.")?;
        let me = v["you"].clone();
        let mut lobby = v["lobby"].clone();
        crate::mapgen::apply_marker_rule(&root, lobby["setup"]["map"].as_str().or_else(|| lobby["map"].as_str()).unwrap_or(""));  // (fix-launcher2, item 28)
        lobby["game"] = v["game"].clone();
        if lobby["setup"].is_object() {
            plan = game_plan(&root, &with_mods(&game, &lobby))?;
        }
        let dir = plan.replays.clone().unwrap_or_else(std::env::temp_dir);
        let _ = fs::create_dir_all(&dir);
        let file = dir.join(format!("rejoin-{}.SCFAReplay", v["game"].as_str().unwrap_or("game").replace(|c: char| !c.is_ascii_alphanumeric(), "")));
        let extras = session::DirectExtras { resume: None, build: game_version(&root), log: Some(game_log(&root)) };
        let stop = Arc::new(AtomicBool::new(false));
        {
            let mut s = online.inner.lock().unwrap();
            s.lines.clear();
            s.notice.clear();
            s.running = true;
            s.stop = Some(stop.clone());
            chat_line(&mut s, "info", "", "Back into the battle: your game catches up, then you play on");
        }
        crate::briefing::close();
        keep_map(&root, &online, &lobby, plan.replays.clone());
        let inner = online.inner.clone();
        let _ = std::thread::Builder::new().name("sc64-online-rejoin".into()).spawn(move || {
            let say = |line: &str| {
                let mut s = inner.lock().unwrap();
                s.lines.push(line.to_string());
                if s.lines.len() > 200 {
                    s.lines.drain(..100);
                }
            };
            let out = session::run_direct(&api, &token, DirectRole::Rejoin { file }, &lobby, ticket, &me, &plan, stop, &extras, &say);
            let mut s = inner.lock().unwrap();
            s.running = false;
            s.stop = None;
            match out {
                Ok(o) => {
                    let line = format!("The battle is over for you{}", o.replay_id.map(|i| format!(": its replay is #{} in the vault", i)).unwrap_or_default());
                    chat_line(&mut s, "info", "", &line);
                }
                Err(e) => {
                    s.notice = e.clone();
                    chat_line(&mut s, "warn", "", &format!("Coming back into the battle failed: {}", e));
                }
            }
        });
        Ok(json!({ "ok": true }))
    })()))
}

// --- updates ---
// (launcher 0.18.3) Over three routes in order (diag::update_routes: our server, the website, GitHub's latest
// release), each answer checked as before: the manifest's update-key signature, each file's SHA-256 and size. Errors
// come back coded ("RF-NNN|detail"), with every route's try, so the dock says what stopped it and what to try.

/// The signed manifest, over the routes in order (the mod vault's list is in it too)
pub(crate) fn manifest(root: &Path) -> Result<(Value, Config), String> {
    let c = config(root);
    let (routes, _) = crate::diag::update_routes(root);
    crate::diag::fetch_manifest(root, &routes, &c.update_key).map(|(m, _, _)| (m, c)).map_err(|(e, _)| e)
}

/// What the server has that this copy hasn't: { launcher: {have, version, bytes, notes} | null, game: ... | null,
/// route, routes: [each try], vanished: "RF-404|..." when the game's program is gone after a good install }
#[tauri::command]
pub async fn update_check(app: tauri::State<'_, App>) -> Result<Value, String> {
    let root = root_of(&app)?;
    // (launcher 0.20.4, PR-79: on the blocking pool, and each route given 6 s to connect and 15 s to answer, so a blocked
    // route (some countries') costs a few seconds in the background, never the window)
    off(move || update_check_now(&root)).await?
}

/// (fix-install) An install of the game that was cut short put right (placegame.rs), said in the log
pub(crate) fn recover_install(root: &Path) {
    if let Some(said) = crate::placegame::recover(root) {
        crate::diag::log(root, &crate::diag::mask(&said));
    }
}

fn update_check_now(root: &Path) -> Result<Value, String> {
    recover_install(root);
    let c = config(root);
    if c.server.is_empty() {
        return Ok(json!({ "ok": true, "configured": false }));
    }
    // (0.16.1) a game build without its exe (taken by an antivirus, or unpacked part way) isn't installed: offered
    // again, or the dock said "Game not installed" with nothing to press
    // (0.18.3, game ui-56) nor one that brings its own shader compiler and has lost it (an antivirus): offered again
    let exe = crate::diag::game_exe(root);
    let game_have = if exe.is_file() && !compiler_lost(root) { game_version(root) } else { String::new() };
    // (a copy installed before 0.18.3 gets its install marker now, while its program is there)
    if !game_have.is_empty() && crate::diag::marker(root).is_none() && !dev_checkout(root) {
        crate::diag::write_marker(root, &game_have, "found");
    }
    let vanished = crate::diag::game_vanished(root);
    let (routes, _) = crate::diag::update_routes_timed(root, Duration::from_secs(6), Duration::from_secs(15));
    let (m, i, tries) = match crate::diag::fetch_manifest(root, &routes, &c.update_key) {
        Ok(x) => x,
        Err((e, tries)) => return Ok(json!({ "ok": false, "error": e, "routes": tries, "vanished": vanished })),
    };
    let mut out = json!({ "ok": true, "configured": true, "dev": dev_checkout(root), "launcher": null, "game": null,
                          "route": routes[i].name, "routes": tries, "vanished": vanished });
    for (kind, have) in [("launcher", env!("CARGO_PKG_VERSION").to_string()), ("game", game_have)] {
        match update::entry(&m, kind, &c.update_key) {
            Ok(Some(e)) if e.version != have => out[kind] = json!({ "have": have, "version": e.version, "bytes": e.bytes, "notes": e.notes }),
            Ok(_) => {}
            Err(why) => out[format!("{}_error", kind)] = json!(format!("RF-206|{}", why)),
        }
    }
    Ok(out)
}

pub(crate) fn download_checked(root: &Path, online: &Online, routes: &[crate::diag::Route], first: usize, e: &update::Entry) -> Result<PathBuf, String> {
    let to = root.join("launcher").join("downloads").join(&e.file);
    let have = fs::metadata(to.with_extension("part")).map(|m| m.len()).unwrap_or(0);
    crate::diag::check_space(&to, crate::diag::space_needed(&e.kind, e.bytes, have))?;
    let inner = online.inner.clone();
    let total = e.bytes;
    crate::diag::download_entry(root, routes, first, e, &to, &mut |done, _| {
        inner.lock().unwrap().progress = format!("{:.0} of {:.0} MB", done as f64 / 1048576.0, total as f64 / 1048576.0);
    })?;
    online.inner.lock().unwrap().progress.clear();
    // (fix-install: a virus scanner may have the file just written open: a file that can't be read isn't a wrong one)
    let _ = place::patient(place::SHORT, &mut || {}, || fs::File::open(&to));
    let got = fs::metadata(&to).map(|m| m.len()).unwrap_or(0);
    if sha256_hex(&to).as_deref() != Some(e.sha256.as_str()) || got != e.bytes {
        let _ = fs::remove_file(&to);
        return Err("RF-302|The download doesn't match what was published: it was deleted, and nothing was installed.".into());
    }
    Ok(to)
}

/// [tidy316] (TODO 316, 2026-12-31) The updates the launcher fetched into launcher/downloads and needs no more: every game update stayed
/// there for good after its install, 47 MB each. Removed at the launcher's start: this version's own installer, and what is older than
/// KEEP_FETCHED (a younger one may still be under way, or tried again). Only files with the names our updates have, straight in that
/// folder; a file that is open stays till the next start. How many went, and their bytes.
pub(crate) fn tidy_downloads(root: &Path, now: std::time::SystemTime) -> (usize, u64) {
    const KEEP_FETCHED: Duration = Duration::from_secs(86_400);
    let dir = root.join("launcher").join("downloads");
    let own = format!("Reforged-{}-setup.exe", env!("CARGO_PKG_VERSION"));
    let (mut n, mut bytes) = (0, 0);
    if dev_checkout(root) || !fs::symlink_metadata(&dir).map_or(false, |m| m.is_dir()) {
        return (0, 0);
    }
    for f in fs::read_dir(&dir).into_iter().flatten().flatten() {
        let name = f.file_name().to_string_lossy().into_owned();
        let ours = (name.starts_with("sc64-game-") || name.starts_with("Reforged-")) && [".zip", ".exe", ".part"].iter().any(|e| name.ends_with(e));
        let Ok(m) = fs::symlink_metadata(f.path()) else { continue };
        let old = m.modified().ok().and_then(|t| now.duration_since(t).ok()).map_or(false, |d| d > KEEP_FETCHED);
        if ours && m.is_file() && (old || name == own) && fs::remove_file(f.path()).is_ok() {
            n += 1;
            bytes += m.len();
        }
    }
    (n, bytes)
}

// The game build put in place of releases/play (the one before kept in releases/play-previous): unpacked beside it
// first, checked, then swapped. (launcher 0.18.3, game ui-56) A game build brings its own shader compiler,
// build-ui/dxcompiler.dll, our build of Microsoft's open-source DirectX Shader Compiler: it is kept. Only a build
// without one (ui-55 and older, whose compiler each PC fetched from Microsoft's GitHub) gets the one of the build before.
// (0.18.3: each failure coded; after a good install, the install marker.)
// (fix-install: the swap itself is placegame.rs's, which waits for a virus scanner; `say` is told what is going on)
pub(crate) fn install_game(root: &Path, zip: &Path, e: &update::Entry, waits: &[u64], say: &mut dyn FnMut(&str)) -> Result<String, String> {
    use sc64_online::api::write_code;
    let releases = root.join("releases");
    fs::create_dir_all(&releases).map_err(|e| format!("{}|Could not make {}: {}", write_code(&e), releases.display(), e))?;
    recover_install(root);
    let mut note = place::patient(place::SHORT, &mut || {}, || crate::placegame::Note::open(&releases))
        .map_err(|e| if place::held(&e) { format!("RF-403|Another launcher window is installing the game ({}).", e) } else { format!("{}|{}: {}", write_code(&e), releases.display(), e) })?;
    if note.old_game_aside(&releases) {
        return Err("RF-403|The game from before an install that was cut short could not be put back yet: a file of it is open.".into());
    }
    let play = releases.join("play");
    let new = crate::placegame::free_name(&releases, "play.new", say)?;
    say(crate::placegame::UNPACKING);
    fs::create_dir_all(&new).map_err(|e| format!("{}|Could not make {}: {}", write_code(&e), new.display(), e))?;
    match crate::diag::untar(zip, &new) {
        Ok(said) if !said.is_empty() => crate::diag::log(root, &format!("the launcher unpacked the game itself: {}", crate::diag::mask(&said))),
        Ok(_) => {}
        Err(err) => {
            let _ = fs::remove_dir_all(&new);
            return Err(err.replacen('|', "|The update could not be unpacked: ", 1));
        }
    }
    let exe = new.join("build-ui").join("moho64ui.exe");
    let version: Value = fs::read_to_string(new.join("VERSION.json")).ok().and_then(|t| serde_json::from_str(t.trim_start_matches('\u{feff}')).ok()).unwrap_or(Value::Null);
    if !exe.is_file() || !new.join("init_play.lua").is_file() || version["build"].as_str() != Some(e.version.as_str()) {
        let what = if !exe.is_file() { "it has no build-ui\\moho64ui.exe (an antivirus may have taken it as it was unpacked)" } else if !new.join("init_play.lua").is_file() { "it has no init_play.lua" } else { "its VERSION.json names another build" };
        let _ = fs::remove_dir_all(&new);
        return Err(format!("RF-402|The update isn't a whole game build: {}. Nothing was changed.", what));
    }
    let dxc = play.join("build-ui").join("dxcompiler.dll");
    let own = new.join("build-ui").join("dxcompiler.dll");
    if dxc.is_file() && !own.is_file() {
        let _ = fs::copy(&dxc, &own);
    }
    let said = crate::placegame::put(&releases, &new, &e.version, note, waits, say)?;
    if !said.is_empty() {
        crate::diag::log(root, &format!("game build {}: {}", e.version, crate::diag::mask(&said)));
    }
    crate::diag::write_marker(root, &e.version, "installed");
    crate::diag::log(root, &format!("game build {} installed", e.version));
    Ok(format!("The game is now {}.", e.version))
}

/// kind: "game" or "launcher". The file is downloaded, checked against the signed manifest, and installed: the game
/// build in place; the launcher by its installer, which closes this window and opens the new one.
#[tauri::command]
pub async fn update_install(app: tauri::State<'_, App>, online: tauri::State<'_, Online>, handle: tauri::AppHandle, kind: String) -> Result<Value, String> {
    let root = root_of(&app)?;
    let online = online.inner().clone();
    let r = (|| -> Result<Value, String> {
        if dev_checkout(&root) {
            return Err("RF-900|This is the development copy: its builds change with tools/release.ps1, not from the server.".into());
        }
        if kind != "game" && kind != "launcher" {
            return Err("RF-900|No such update.".into());
        }
        // (0.18.5, the release checks: refused while any program named moho64ui.exe ran anywhere on the PC, another
        // copy's, a test or a development build) Only this copy's own games hold its build: an online game it runs, or
        // a program of its engines running from that very file (main.rs own_game_running)
        if online.inner.lock().unwrap().running {
            return Err("RF-403|An online game is already running here. Close it first.".into());
        }
        if crate::briefing::pid().is_some() {
            return Err("RF-403|The mission's briefing is still open. Close it first.".into());
        }
        if let Some(name) = crate::own_game_running(&root) {
            return Err(format!("RF-403|{} is already running. Close it first.", name));
        }
        let c = config(&root);
        let (routes, _) = crate::diag::update_routes(&root);
        let (m, first, _) = crate::diag::fetch_manifest(&root, &routes, &c.update_key).map_err(|(e, _)| e)?;
        let e = update::entry(&m, &kind, &c.update_key).map_err(|e| format!("RF-206|{}", e))?.ok_or("RF-900|The server has no update of that kind now.")?;
        let file = download_checked(&root, &online, &routes, first, &e)?;
        if !inside(&root, &file) {
            return Err("RF-900|The download landed outside this copy's folder.".into());
        }
        if kind == "game" {
            let inner = online.inner.clone();
            let said = install_game(&root, &file, &e, place::LONG, &mut |p| {
                let mut s = inner.lock().unwrap();
                if s.phase != p {
                    s.phase = p.to_string();
                }
            });
            online.inner.lock().unwrap().phase.clear();
            let said = said?;
            let _ = fs::remove_file(&file); // [tidy316] (it is in place now)
            return Ok(json!({ "said": said, "version": e.version }));
        }
        // the launcher: its own installer, passive (a progress bar, no questions), and it opens the new launcher
        // (fix-install: a virus scanner may have the installer just written open)
        place::patient(place::SHORT, &mut || {}, || Command::new(&file).args(["/P", "/R"]).spawn()).map_err(|e| format!("{}|The installer could not be started: {}", if e.raw_os_error() == Some(225) || e.raw_os_error() == Some(5) { "RF-304" } else { "RF-900" }, e))?;
        crate::diag::log(&root, &format!("launcher {} installer started", e.version));
        let h = handle.clone();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(1500));
            h.exit(0);
        });
        Ok(json!({ "said": format!("Installing launcher {}: this window closes and the new one opens.", e.version), "version": e.version }))
    })();
    if let Err(e) = &r {
        online.inner.lock().unwrap().progress.clear();
        crate::diag::log(&root, &format!("{} update failed: {}", kind, crate::diag::mask(e)));
    }
    Ok(ok(r))
}

#[cfg(test)]
mod tests {
    use super::*;

    // [tidy316] what was fetched long ago and this version's own installer go; a fresh one, another's file and a folder stay
    #[test]
    fn fetched_updates_are_tidied() {
        let root = std::env::temp_dir().join(format!("sc64-tidy-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let dir = root.join("launcher").join("downloads");
        fs::create_dir_all(dir.join("sc64-game-folder.zip")).unwrap();
        let own = format!("Reforged-{}-setup.exe", env!("CARGO_PKG_VERSION"));
        for name in ["sc64-game-ui-1.zip", "sc64-game-ui-2.part", "Reforged-0.1.0-setup.exe", own.as_str(), "my notes.zip", "sc64-game-notes.txt"] {
            fs::write(dir.join(name), b"12345").unwrap();
        }
        let left = || {
            let mut v: Vec<String> = fs::read_dir(&dir).unwrap().flatten().map(|f| f.file_name().to_string_lossy().into_owned()).collect();
            v.sort();
            v
        };
        let now = std::time::SystemTime::now();
        assert_eq!(tidy_downloads(&root, now), (1, 5), "fetched just now: only this version's own installer goes");
        assert!(!left().contains(&own) && left().len() == 6, "{:?}", left());
        assert_eq!(tidy_downloads(&root, now + Duration::from_secs(2 * 86_400)), (3, 15));
        assert_eq!(left(), ["my notes.zip", "sc64-game-folder.zip", "sc64-game-notes.txt"]);
        // the development copy's are left alone
        fs::create_dir_all(root.join("tools")).unwrap();
        fs::write(root.join("tools").join("release.ps1"), b"").unwrap();
        fs::write(dir.join(&own), b"1").unwrap();
        assert_eq!(tidy_downloads(&root, now), (0, 0));
        let _ = fs::remove_dir_all(&root);
    }

    // The lobby's own thread, with lobby views as the server sends them ("in_game" from the start on): a start that is called off,
    // the relay silent since: measured again at once and told; the battle running: over
    #[test]
    fn after_a_start_called_off_the_trips_are_measured_again() {
        use std::io::{BufRead, BufReader, Read, Write};
        let root = std::env::temp_dir().join(format!("sc64-lobby-stats-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("launcher")).unwrap();
        // a stand-in relay that can go silent, and counts the pings
        let relay = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
        let relay_port = relay.local_addr().unwrap().port();
        let (quiet, pings) = (Arc::new(AtomicBool::new(false)), Arc::new(std::sync::atomic::AtomicU64::new(0)));
        let (q, p) = (quiet.clone(), pings.clone());
        std::thread::spawn(move || {
            let mut b = [0u8; 64];
            loop {
                let Ok((n, from)) = relay.recv_from(&mut b) else { continue };
                p.fetch_add(1, Ordering::SeqCst);
                if !q.load(Ordering::SeqCst) {
                    b[2] = 6;
                    let _ = relay.send_to(&b[..n], from);
                }
            }
        });
        // a stand-in server: the relay's port for every call, and what it was told
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        fs::write(root.join("launcher/online.json"), json!({ "server": format!("http://127.0.0.1:{}", l.local_addr().unwrap().port()) }).to_string()).unwrap();
        fs::write(root.join("launcher/account.json"), json!({ "name": "P1", "id": 1, "token": "t" }).to_string()).unwrap();
        let told = Arc::new(Mutex::new(Vec::<Value>::new()));
        let t = told.clone();
        std::thread::spawn(move || {
            for mut s in l.incoming().flatten() {
                let mut r = BufReader::new(s.try_clone().unwrap());
                let (mut line, mut post, mut len) = (String::new(), false, 0u64);
                while r.read_line(&mut line).unwrap_or(0) > 2 {
                    post |= line.starts_with("POST");
                    if let Some(n) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                        len = n.trim().parse().unwrap();
                    }
                    line.clear();
                }
                let mut b = Vec::new();
                let _ = r.take(len).read_to_end(&mut b);
                if post {
                    t.lock().unwrap().push(serde_json::from_slice(&b).unwrap());
                }
                let body = json!({ "relay_port": relay_port }).to_string();
                let _ = s.write_all(format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}", body.len(), body).as_bytes());
            }
        });
        let until = |n: usize| {
            let t0 = std::time::Instant::now();
            while told.lock().unwrap().len() < n && t0.elapsed() < Duration::from_secs(20) {
                std::thread::sleep(Duration::from_millis(50));
            }
            told.lock().unwrap().clone()
        };
        let online = Online::default();
        let watch = Arc::new(AtomicBool::new(false));
        let show = |starting: bool, in_game: bool| online.inner.lock().unwrap().lobby = Some(json!({ "id": 7, "in_game": in_game || starting, "starting": starting }));
        online.inner.lock().unwrap().member = Some(Member { id: 7, ticket: [0; 16], me: json!({ "id": 1 }), game: json!({}), session: None, watch: watch.clone(), resume: None });
        show(false, false);
        send_stats(root.clone(), online.clone(), 7, watch.clone());
        let first = until(1);
        assert!(first.len() == 1 && first[0]["stats"]["ping"].is_u64(), "{:?}", first);
        show(true, false);
        std::thread::sleep(Duration::from_secs(1));
        quiet.store(true, Ordering::SeqCst);
        show(false, false);
        let then = until(2);
        assert_eq!(then.len(), 2, "not told after the failed start: {:?}", then);
        assert_eq!(then[1]["stats"]["main_relay"], "unreachable");
        // (the battle runs: the thread is over, so a lobby shown after it has nothing measured)
        show(false, true);
        std::thread::sleep(Duration::from_secs(1));
        let n = pings.load(Ordering::SeqCst);
        show(true, false);
        std::thread::sleep(Duration::from_millis(600));
        show(false, false);
        std::thread::sleep(Duration::from_secs(1));
        assert_eq!(pings.load(Ordering::SeqCst), n);
        let _ = fs::remove_dir_all(&root);
    }

    // (relay3) a relay address where nothing answers: none of the eight came back; one that answers: its trip
    #[test]
    fn a_relay_that_does_not_answer_is_not_an_error() {
        let quiet = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
        assert_eq!(median_ping(quiet.local_addr().unwrap()), Some(None));
    }

    // (server 0.8.2) the stats a launcher sends a lobby carry its version, a plain word
    #[test]
    fn lobby_stats_carry_the_launchers_version() {
        let v = stats_base();
        assert_eq!(v["relay_proto"], 1, "(next launcher) says it seals the game's traffic");
        let l = v["launcher"].as_str().unwrap();
        assert_eq!(l, env!("CARGO_PKG_VERSION"));
        assert!(!l.is_empty() && l.len() <= 24 && l.chars().all(|c| c.is_ascii_alphanumeric() || "._+-".contains(c)), "{}", l);
    }

    // (U1, 2026-12-11) the line a member sent away reads: the host's reason with it, none for any other answer
    #[test]
    fn removal_line_carries_the_reason() {
        assert_eq!(removed_line("You aren't in that lobby: the host removed you. Their reason: Too slow for us").as_deref(),
                   Some("The host removed you from the lobby. Their reason: Too slow for us"));
        assert_eq!(removed_line("You aren't in that lobby: the host removed you.").as_deref(), Some("The host removed you from the lobby."));
        assert_eq!(removed_line("You aren't in that lobby: You didn't press Ready in time.").as_deref(), Some("You were moved out of the lobby: you didn't press Ready in time."));
        assert_eq!(removed_line("You aren't in that lobby: The other players voted you out of this lobby.").as_deref(), Some("You were moved out of the lobby: the other players voted for it."));
        assert_eq!(removed_line("You aren't in that lobby: the host removed you. Their reason:   ").as_deref(), Some("The host removed you from the lobby."));
        assert_eq!(removed_line("You aren't in that lobby."), None);
        assert_eq!(removed_line("Please sign in again."), None);
    }

    // (0.18.3, game ui-56) a build that brings its own shader compiler and has lost it is offered again; one from
    // before (no dxcompiler_sha256 in its VERSION.json) is not, as the same build again would not bring one
    #[test]
    fn compiler_lost_only_for_builds_that_bring_one() {
        let root = std::env::temp_dir().join(format!("sc64-compiler-lost-{}", std::process::id()));
        let play = root.join("releases").join("play");
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(play.join("build-ui")).unwrap();
        fs::write(play.join("VERSION.json"), r#"{ "build": "ui-55", "exe_sha256": "ab" }"#).unwrap();
        assert!(!compiler_lost(&root), "ui-55 and older: their compiler came apart");
        fs::write(play.join("VERSION.json"), "\u{feff}{ \"build\": \"ui-56\", \"exe_sha256\": \"ab\", \"dxcompiler_sha256\": \"cd\" }").unwrap();
        assert!(compiler_lost(&root), "ui-56 brings build-ui/dxcompiler.dll: without it the build isn't whole");
        fs::write(play.join("build-ui").join("dxcompiler.dll"), b"x").unwrap();
        assert!(!compiler_lost(&root));
        let _ = fs::remove_dir_all(&root);
    }

    // (relay3) A stand-in server on this PC: the probe's 32 KiB, /api/v1/info, and a count of what it was asked
    fn stand_in() -> (u16, Arc<Mutex<Vec<String>>>) {
        use std::io::{BufRead, BufReader, Write};
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let asked = Arc::new(Mutex::new(Vec::new()));
        let a = asked.clone();
        std::thread::spawn(move || {
            for s in l.incoming() {
                let Ok(mut s) = s else { continue };
                let mut r = BufReader::new(s.try_clone().unwrap());
                let mut first = String::new();
                if r.read_line(&mut first).is_err() {
                    continue;
                }
                loop {
                    let mut h = String::new();
                    if r.read_line(&mut h).unwrap_or(0) == 0 || h == "\r\n" {
                        break;
                    }
                }
                let path = first.split_whitespace().nth(1).unwrap_or("").to_string();
                a.lock().unwrap().push(path.clone());
                let body: Vec<u8> = if path == "/api/v1/probe" { vec![0u8; sc64_online::api::CHECK_BYTES] } else { br#"{"relay_port":16501,"relays":[]}"#.to_vec() };
                let _ = s.write_all(format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len()).as_bytes());
                let _ = s.write_all(&body);
            }
        });
        (port, asked)
    }

    // (relay3) The main address out of reach: the mirror is found by its check, used for every call after (one check only),
    // the game relay's host stays the main server's; a route that fails makes the next call check again; Direct and Through
    // Moscow; SC64_SERVER wins (no mirrors)
    #[test]
    fn a_mirror_when_the_main_address_cannot_be_reached() {
        let root = std::env::temp_dir().join(format!("sc64-mirror-route-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("launcher")).unwrap();
        let free = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let dead = free.local_addr().unwrap().port();
        drop(free);
        let (port, asked) = stand_in();
        let main = format!("http://127.0.0.1:{}", dead);
        let mirror = format!("http://127.0.0.1:{}", port);
        fs::write(root.join("launcher").join("online.json"), json!({ "server": main, "pin": "", "mirrors": [mirror.clone()] }).to_string()).unwrap();
        let t0 = std::time::Instant::now();
        let a = api(&root).unwrap();
        let took = t0.elapsed();
        assert_eq!(a.base(), mirror, "the mirror, as the main address is refused");
        assert!(took < Duration::from_secs(3), "found in {:?}", took);
        assert_eq!(a.host(), "127.0.0.1", "the game relay's host: the main server's");
        assert_eq!(a.call("GET", "/api/v1/info", None, None).unwrap()["relay_port"], 16501);
        for _ in 0..3 {
            assert_eq!(api(&root).unwrap().base(), mirror);
        }
        assert_eq!(asked.lock().unwrap().iter().filter(|p| *p == "/api/v1/probe").count(), 1, "checked once for the run");
        // the updates' route is the same choice
        let (routes, _) = crate::diag::update_routes_timed(&root, Duration::from_secs(2), Duration::from_secs(2));
        assert_eq!((routes[0].name, routes[0].api.base()), ("16500", mirror.as_str()));
        // the route in use fails (a call for a file the route cuts): the next call checks again, the main address first
        CHOSEN.lock().unwrap().as_ref().unwrap().failed.store(true, Ordering::Relaxed);
        assert_eq!(api(&root).unwrap().base(), mirror);
        assert_eq!(asked.lock().unwrap().iter().filter(|p| *p == "/api/v1/probe").count(), 2);
        // Settings: Direct: the main address only, no check; Through Moscow: the mirror
        fs::write(root.join("launcher").join("settings.json"), r#"{"serverRoute":"direct"}"#).unwrap();
        assert_eq!(api(&root).unwrap().base(), main);
        fs::write(root.join("launcher").join("settings.json"), r#"{"serverRoute":"mirror"}"#).unwrap();
        assert_eq!(api(&root).unwrap().base(), mirror);
        assert_eq!(asked.lock().unwrap().iter().filter(|p| *p == "/api/v1/probe").count(), 2, "one route: nothing to check");
        // SC64_SERVER wins: no mirrors, no choice
        let mut c = config(&root);
        assert_eq!(c.mirrors, vec![mirror.clone()]);
        c.env_server = true;
        assert_eq!(candidates(&c, "mirror"), vec![main.clone()]);
        assert_eq!(candidates(&c, "auto"), vec![main.clone()]);
        // the main address answers: it is used, the mirror is not asked
        let (port2, asked2) = stand_in();
        let main2 = format!("http://127.0.0.1:{}", port2);
        fs::write(root.join("launcher").join("online.json"), json!({ "server": main2, "pin": "", "mirrors": [mirror.clone()] }).to_string()).unwrap();
        fs::remove_file(root.join("launcher").join("settings.json")).unwrap();
        let before = asked.lock().unwrap().len();
        assert_eq!(api(&root).unwrap().base(), main2);
        assert_eq!(asked.lock().unwrap().len(), before, "the mirror is not asked when the main address works");
        assert_eq!(asked2.lock().unwrap().iter().filter(|p| *p == "/api/v1/probe").count(), 1);
        // (no mirror can be named that is plain HTTP to another machine)
        fs::write(root.join("launcher").join("online.json"), json!({ "server": main2, "pin": "", "mirrors": ["http://203.0.113.9:16500", { "url": mirror }] }).to_string()).unwrap();
        assert_eq!(config(&root).mirrors, vec![mirror.clone()]);
        // neither answers: the main address stalls (taken, never answered: a throttled route), the mirror refuses. The mirror
        // is used then (its calls fail at once: the page says the server can't be reached at once), with no check for a while
        let stall = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let stall_port = stall.local_addr().unwrap().port();
        std::thread::spawn(move || {
            let mut held = Vec::new();
            for s in stall.incoming().flatten() {
                held.push(s);
            }
        });
        let stalled = format!("http://127.0.0.1:{}", stall_port);
        let dead_mirror = format!("http://127.0.0.1:{}", dead);
        fs::write(root.join("launcher").join("online.json"), json!({ "server": stalled, "pin": "", "mirrors": [dead_mirror.clone()] }).to_string()).unwrap();
        let t0 = std::time::Instant::now();
        assert_eq!(api(&root).unwrap().base(), dead_mirror);
        let took = t0.elapsed();
        assert!(took >= sc64_online::api::CHECK_READ && took < Duration::from_secs(9), "the stalled route found in {:?}", took);
        let t1 = std::time::Instant::now();
        assert_eq!(api(&root).unwrap().base(), dead_mirror);
        assert!(t1.elapsed() < Duration::from_millis(500), "no new check for a while");
        println!("(relay3) the main address stalled: found in {} ms", took.as_millis());
        let _ = fs::remove_dir_all(&root);
    }
}

#[cfg(test)]
mod name_tests {
    use super::*;

    #[test]
    fn the_account_file_follows_a_new_name() {
        let root = std::env::temp_dir().join(format!("sc64-account-name-{}", std::process::id()));
        fs::create_dir_all(root.join("launcher")).unwrap();
        account_named(&root, &json!({ "id": 7, "name": "Bill" }));
        assert!(account(&root).is_none(), "signed out: nothing is made");
        keep_account(&root, &json!({ "user": { "id": 7, "name": "Bob" }, "token": "t" })).unwrap();
        for (user, name) in [(json!({ "id": 8, "name": "Zed" }), "Bob"), (json!({ "id": 7 }), "Bob"), (Value::Null, "Bob"), (json!({ "id": 7, "name": "Bill" }), "Bill")] {
            account_named(&root, &user);
            assert_eq!(account(&root), Some((name.to_string(), "t".to_string())), "{}", user);
        }
        let _ = fs::remove_dir_all(&root);
    }
}
