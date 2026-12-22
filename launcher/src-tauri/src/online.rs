// Online play and updates (step 6, 2026-11-30): the launcher's commands over launcher/online (our server's API, the
// game's link through the relay, a game's session) and the update of an installed copy.
//   The server: launcher/online.json { "server": "https://host:16500", "pin": "<its certificate's SHA-256>",
//   "update_key": "<the update key's public half>" } (SC64_SERVER, SC64_SERVER_PIN, SC64_UPDATE_KEY win: tests).
//   The account: launcher/account.json { name, token } (the token only: never the password).
// One lobby at a time, the launcher's own (task E; requested: the multiplayer lobby in the launcher, not in
// the game, working as the Skirmish page does): `online_host` / `online_join` make or join it on the server;
// a watcher follows its events (the setup, who is Ready, the chat); the page changes it with `online_change` and
// `online_chat`; the host's `online_launch` starts it, and on the server's "launch" every member's launcher starts
// its game straight into the battle with its GPGNet link (the engine manifest's "online" launch). A start the games
// call off (another version, a missing map) brings everyone back to the lobby. The game's steps are lines the page
// shows.
use crate::{engine_manifests, engine_vars, fail, fill, find_engine, hidden, inside, plan, session_ok, sha256_hex, str_of, App, Base};
use sc64_online::session::{self, DirectRole};
use sc64_online::{update, Api};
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
    member: Option<Member>,
    /// The lobby's chat and what happened in it: { kind: "chat" | "info" | "warn", name, text }
    chat: Vec<Value>,
    /// The last start called off, and why (said on the page until the next start)
    notice: String,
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

pub(crate) struct Config {
    pub(crate) server: String,
    pub(crate) pin: String,
    pub(crate) update_key: String,
}

pub(crate) fn config(root: &Path) -> Config {
    let file: Value = fs::read_to_string(root.join("launcher").join("online.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(Value::Null);
    let get = |key: &str, env: &str| std::env::var(env).ok().filter(|v| !v.is_empty()).unwrap_or_else(|| str_of(&file, key).trim().to_string());
    Config { server: get("server", "SC64_SERVER"), pin: get("pin", "SC64_SERVER_PIN"), update_key: get("update_key", "SC64_UPDATE_KEY") }
}

pub(crate) fn api(root: &Path) -> Result<Api, String> {
    let c = config(root);
    if c.server.is_empty() {
        return Err("Online play isn't set up in this copy yet: it has no server's address.".into());
    }
    Api::new(&c.server, &c.pin)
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
fn game_version(root: &Path) -> String {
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
    let s = online.inner.lock().unwrap();
    json!({
        "ok": true, "configured": !c.server.is_empty(), "server": c.server, "user": account(&root).map(|a| a.0),
        "lobby": s.lobby, "lines": s.lines, "running": s.running, "progress": s.progress,
        "dev": dev_checkout(&root), "game": game_version(&root), "launcher": env!("CARGO_PKG_VERSION"),
        "member": s.member.is_some(), "me": s.member.as_ref().map(|m| m.me["id"].clone()), "chat": s.chat, "notice": s.notice, "fetched": s.fetched,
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
    off(move || ok(signed_call(&root, "GET", "/api/v1/lobbies", None))).await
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

// The lobby's start (the server's "launch"): this member's game, on a thread of its own (launcher/online session.rs
// run_direct). The host's starts with the session it launched; a joiner's from the host's game.
fn start_direct(root: &Path, online: &Online, lobby: Value) {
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
    let mut extras = session::DirectExtras { resume: None, build: game_version(root) };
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
    let prepared = (|| -> Result<(session::Plan, Api, String), String> { Ok((game_plan(root, &game)?, api(root)?, token(root)?)) })();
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
                        "kicked" => chat_line(&mut s, "info", "", &format!("{} was removed by the host", name)),
                        "launch" => {
                            launch = true;
                            chat_line(&mut s, "info", "", "The host launched the game: starting it…");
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
                        chat_line(&mut s, "warn", "", "The host removed you from the lobby.");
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
        s.lines.clear();
        chat_line(&mut s, "info", "", &format!("You're in {}.", answer["lobby"]["name"].as_str().unwrap_or("the lobby")));
    }
    watch_lobby(root.to_path_buf(), online.clone(), id, answer["lobby"]["seq"].as_u64().unwrap_or(0), me["id"].as_i64().unwrap_or(-1), watch);
    send_stats(root.to_path_buf(), id);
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

/// The relay's address, as the server names its port
pub(crate) fn relay_addr(root: &Path) -> Result<std::net::SocketAddr, String> {
    use std::net::ToSocketAddrs;
    let api = api(root)?;
    let info = api.call("GET", "/api/v1/info", None, None)?;
    let port = info["relay_port"].as_u64().ok_or("The server names no relay port.")? as u16;
    (api.host().as_str(), port).to_socket_addrs().map_err(|e| e.to_string())?.find(|a| a.is_ipv4()).ok_or_else(|| "The relay has no IPv4 address.".to_string())
}

// (server 0.8.2) What goes to the lobby with the ping: the PC's speed and this launcher's version (a number, nothing of the
// player's), for the server's count of how online starts end. A server before 0.8.2 ignores the version.
fn stats_base(cpu: u32) -> Value {
    json!({ "cpu": cpu, "launcher": env!("CARGO_PKG_VERSION") })
}

// The ping (the middle of eight trips to the relay) and the PC's speed, sent to the lobby once
fn send_stats(root: PathBuf, id: u64) {
    let _ = std::thread::Builder::new().name("sc64-lobby-stats".into()).spawn(move || {
        let mut stats = stats_base(cpu_score());
        if let Ok(addr) = relay_addr(&root) {
            if let Ok(mut rtts) = sc64_online::extra::relay_ping(addr, 8, Duration::from_millis(40)) {
                rtts.sort_by(|a, b| a.partial_cmp(b).unwrap());
                if let Some(m) = rtts.get(rtts.len() / 2) {
                    stats["ping"] = json!(m.round() as u64);
                }
            }
        }
        let _ = signed_call(&root, "POST", &format!("/api/v1/lobbies/{}/me", id), Some(&json!({ "stats": stats })));
    });
}

fn lobby_file_dir(root: &Path) -> PathBuf {
    root.join("launcher").join("cache").join("lobby")
}

// Where this PC keeps a map or a mod of that folder name (the player's own folders: never the game's install; 0.18.0:
// the mods folder the mods list shows, main.rs player_mods_folder)
fn own_folder(root: &Path, kind: &str, name: &str) -> Option<PathBuf> {
    if name.is_empty() || name.contains(['/', '\\', ':']) || name.contains("..") {
        return None;
    }
    let base = if kind == "map" { crate::player_maps()? } else { crate::player_mods_folder(root).ok()? };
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
        let Some(dir) = own_folder(&root, &kind, &name).filter(|d| d.is_dir()) else { return };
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
            c.arg("-a").arg("-c").arg("-f").arg(crate::diag::tar_path(&tmp)).arg("-C").arg(crate::diag::tar_path(dir.parent().unwrap())).arg(&name);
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
        if dir.exists() {
            return;
        }
        let said = (|| -> Result<(), String> {
            let tmp = lobby_file_dir(&root).join(format!("got-{}-{}.zip", kind, name.replace(' ', "_")));
            api(&root)?.download(&format!("/api/v1/lobbies/{}/files?kind={}&name={}", id, kind, crate::extras::q(&name)), Some(&token(&root)?), &tmp, &mut |_, _| {})?;
            let names = crate::extras::zip_names(&tmp)?;
            let prefix = format!("{}/", name.to_ascii_lowercase());
            if names.iter().any(|n| !crate::extras::safe_entry(n) || !n.to_ascii_lowercase().starts_with(&prefix)) {
                let _ = fs::remove_file(&tmp);
                return Err("it holds files outside its folder".into());
            }
            crate::extras::unzip(&tmp, dir.parent().unwrap())?;
            let _ = fs::remove_file(&tmp);
            if kind == "map" {
                let _ = crate::make_catalog(&root);
            }
            Ok(())
        })();
        let mut s = online.inner.lock().unwrap();
        match said {
            Ok(()) => {
                s.fetched += 1;
                chat_line(&mut s, "info", "", &format!("Got the {} {} from the lobby.", if kind == "map" { "map" } else { "mod" }, name));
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
                           "setup": config["setup"], "faction": config["faction"].as_u64().unwrap_or(1) });
        let answer = signed_call(&root, "POST", "/api/v1/lobbies", Some(&body))?;
        enter(&root, &online, &answer, game)
    })()))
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
        let title = str_of(&config, "name").trim().to_string();
        let title = if title.is_empty() { format!("{} (resumed)", side["lobby"].as_str().unwrap_or("Online game")) } else { title };
        let body = json!({ "name": title, "map": side["map"], "locked": config["locked"].as_bool().unwrap_or(true), "version": build, "mode": 2,
                           "max_players": side["seats"].as_array().map_or(2, |s| s.len()), "resume": resume });
        let answer = signed_call(&root, "POST", "/api/v1/lobbies", Some(&body))?;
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
        let plan = game_plan(&root, &game)?;
        let (api, token) = (api(&root)?, token(&root)?);
        let v = signed_call(&root, "POST", &format!("/api/v1/lobbies/{}/rejoin", id), Some(&json!({ "version": game_version(&root) })))?;
        let ticket: [u8; 16] = sc64_online::api::unhex(v["ticket"].as_str().unwrap_or("")).and_then(|t| t.try_into().ok()).ok_or("The server's answer has no relay ticket.")?;
        let me = v["you"].clone();
        let mut lobby = v["lobby"].clone();
        crate::mapgen::apply_marker_rule(&root, lobby["setup"]["map"].as_str().or_else(|| lobby["map"].as_str()).unwrap_or(""));  // (fix-launcher2, item 28)
        lobby["game"] = v["game"].clone();
        let dir = plan.replays.clone().unwrap_or_else(std::env::temp_dir);
        let _ = fs::create_dir_all(&dir);
        let file = dir.join(format!("rejoin-{}.SCFAReplay", v["game"].as_str().unwrap_or("game").replace(|c: char| !c.is_ascii_alphanumeric(), "")));
        let extras = session::DirectExtras { resume: None, build: game_version(&root) };
        let stop = Arc::new(AtomicBool::new(false));
        {
            let mut s = online.inner.lock().unwrap();
            s.lines.clear();
            s.notice.clear();
            s.running = true;
            s.stop = Some(stop.clone());
            chat_line(&mut s, "info", "", "Back into the battle: your game catches up, then you play on");
        }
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

fn update_check_now(root: &Path) -> Result<Value, String> {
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

fn download_checked(root: &Path, online: &Online, routes: &[crate::diag::Route], first: usize, e: &update::Entry) -> Result<PathBuf, String> {
    let to = root.join("launcher").join("downloads").join(&e.file);
    let have = fs::metadata(to.with_extension("part")).map(|m| m.len()).unwrap_or(0);
    crate::diag::check_space(&to, crate::diag::space_needed(&e.kind, e.bytes, have))?;
    let inner = online.inner.clone();
    let total = e.bytes;
    crate::diag::download_entry(root, routes, first, e, &to, &mut |done, _| {
        inner.lock().unwrap().progress = format!("{:.0} of {:.0} MB", done as f64 / 1048576.0, total as f64 / 1048576.0);
    })?;
    online.inner.lock().unwrap().progress.clear();
    let got = fs::metadata(&to).map(|m| m.len()).unwrap_or(0);
    if sha256_hex(&to).as_deref() != Some(e.sha256.as_str()) || got != e.bytes {
        let _ = fs::remove_file(&to);
        return Err("RF-302|The download doesn't match what was published: it was deleted, and nothing was installed.".into());
    }
    Ok(to)
}

// The game build put in place of releases/play (the one before kept in releases/play-previous): unpacked beside it
// first, checked, then swapped. (launcher 0.18.3, game ui-56) A game build brings its own shader compiler,
// build-ui/dxcompiler.dll, our build of Microsoft's open-source DirectX Shader Compiler: it is kept. Only a build
// without one (ui-55 and older, whose compiler each PC fetched from Microsoft's GitHub) gets the one of the build before.
// (0.18.3: each failure coded; after a good install, the install marker.)
fn install_game(root: &Path, zip: &Path, e: &update::Entry) -> Result<String, String> {
    use sc64_online::api::write_code;
    let releases = root.join("releases");
    let (play, new, previous) = (releases.join("play"), releases.join("play.new"), releases.join("play-previous"));
    let _ = fs::remove_dir_all(&new);
    fs::create_dir_all(&new).map_err(|e| format!("{}|Could not make {}: {}", write_code(&e), new.display(), e))?;
    if let Err(err) = crate::diag::untar(zip, &new) {
        let _ = fs::remove_dir_all(&new);
        return Err(err.replacen('|', "|The update could not be unpacked: ", 1));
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
    if play.exists() {
        let _ = fs::remove_dir_all(&previous);
        fs::rename(&play, &previous).map_err(|e| format!("RF-403|The game build in use could not be moved aside (is the game running?): {}", e))?;
    }
    if let Err(e) = fs::rename(&new, &play) {
        let _ = fs::rename(&previous, &play); // (back as it was)
        return Err(format!("RF-403|The new game build could not be put in place: {}", e));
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
            return Ok(json!({ "said": install_game(&root, &file, &e)?, "version": e.version }));
        }
        // the launcher: its own installer, passive (a progress bar, no questions), and it opens the new launcher
        Command::new(&file).args(["/P", "/R"]).spawn().map_err(|e| format!("{}|The installer could not be started: {}", if e.raw_os_error() == Some(225) || e.raw_os_error() == Some(5) { "RF-304" } else { "RF-900" }, e))?;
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

    // (server 0.8.2) the stats a launcher sends a lobby carry its version, a plain word
    #[test]
    fn lobby_stats_carry_the_launchers_version() {
        let v = stats_base(1234);
        assert_eq!(v["cpu"], 1234);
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
}
