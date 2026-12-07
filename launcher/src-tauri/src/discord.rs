// Discord status (launcher 0.12.0, 2026-12-01): what the player is doing shown on their Discord profile ("In a lobby ·
// 2 of 4", "In battle on Seton's Clutch", for how long). Off unless the player turns it on (Settings); it needs the
// project's Discord application id in launcher/online.json ("discord_app_id"; SC64_DISCORD_APP wins), which is made
// once at discord.com/developers by the project's owner.
// Discord's own local link (its desktop app's IPC): a named pipe \\.\pipe\discord-ipc-N, frames of [u32 opcode]
// [u32 length][JSON], a handshake (opcode 0) then commands (opcode 1). Nothing goes over the internet from here; the
// Discord app shows the status to the player's friends. One thread holds the pipe; the page sends what to show.
use crate::{read_settings, settings_file, str_of, App};
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::path::Path;
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::Mutex;
use std::time::Duration;

static STATE: Mutex<Option<Sender<Option<Value>>>> = Mutex::new(None);
static LAST: Mutex<(bool, String)> = Mutex::new((false, String::new())); // (connected, the last error)
/// (0.13.0) A Discord friend's Join, accepted in Discord: the lobby code their launcher joins with (taken by the page)
static JOIN: Mutex<Option<String>> = Mutex::new(None);

// Whether Discord has sent anything (an event, as a friend's Join) without waiting for it: the pipe's bytes waiting
#[cfg(windows)]
fn waiting(pipe: &std::fs::File) -> usize {
    use std::os::windows::io::AsRawHandle;
    extern "system" {
        fn PeekNamedPipe(h: *mut std::ffi::c_void, buf: *mut u8, size: u32, read: *mut u32, avail: *mut u32, left: *mut u32) -> i32;
    }
    let mut avail = 0u32;
    let ok = unsafe { PeekNamedPipe(pipe.as_raw_handle() as *mut _, std::ptr::null_mut(), 0, std::ptr::null_mut(), &mut avail, std::ptr::null_mut()) };
    if ok != 0 { avail as usize } else { 0 }
}

#[cfg(not(windows))]
fn waiting(_pipe: &std::fs::File) -> usize {
    0
}

// A frame Discord sent on its own: a friend's Join (ACTIVITY_JOIN, its secret our lobby's code)
fn take_event(v: &Value) {
    if v["evt"] == "ACTIVITY_JOIN" {
        if let Some(code) = v["data"]["secret"].as_str() {
            *JOIN.lock().unwrap() = Some(code.chars().filter(|c| c.is_ascii_alphanumeric()).take(12).collect());
        }
    }
}

fn app_id(root: &Path) -> String {
    if let Ok(v) = std::env::var("SC64_DISCORD_APP") {
        if !v.trim().is_empty() {
            return v.trim().to_string();
        }
    }
    let file: Value = std::fs::read_to_string(root.join("launcher").join("online.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(Value::Null);
    let id = str_of(&file, "discord_app_id").trim().to_string();
    if id.chars().all(|c| c.is_ascii_digit()) { id } else { String::new() }
}

fn turned_on(root: &Path) -> bool {
    read_settings(root).get("discord").and_then(Value::as_bool).unwrap_or(false)
}

fn frame(op: u32, body: &Value) -> Vec<u8> {
    let text = body.to_string();
    let mut out = Vec::with_capacity(8 + text.len());
    out.extend_from_slice(&op.to_le_bytes());
    out.extend_from_slice(&(text.len() as u32).to_le_bytes());
    out.extend_from_slice(text.as_bytes());
    out
}

fn read_frame(r: &mut impl Read) -> std::io::Result<(u32, Value)> {
    let mut head = [0u8; 8];
    r.read_exact(&mut head)?;
    let op = u32::from_le_bytes(head[..4].try_into().unwrap());
    let len = u32::from_le_bytes(head[4..].try_into().unwrap()) as usize;
    if len > 1 << 20 {
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, "a frame too large"));
    }
    let mut body = vec![0u8; len];
    r.read_exact(&mut body)?;
    Ok((op, serde_json::from_slice(&body).unwrap_or(Value::Null)))
}

fn connect(id: &str) -> Result<std::fs::File, String> {
    let mut last = String::from("Discord isn't running");
    for i in 0..10 {
        let Ok(mut pipe) = std::fs::OpenOptions::new().read(true).write(true).open(format!(r"\\.\pipe\discord-ipc-{}", i)) else { continue };
        pipe.write_all(&frame(0, &json!({ "v": 1, "client_id": id }))).map_err(|e| e.to_string())?;
        match read_frame(&mut pipe) {
            Ok((_, v)) if v["evt"] == "READY" => {
                // (a friend's Join, when the status offers it: told as an event)
                let _ = pipe.write_all(&frame(1, &json!({ "cmd": "SUBSCRIBE", "evt": "ACTIVITY_JOIN", "nonce": "join" })));
                let _ = read_frame(&mut pipe);
                return Ok(pipe);
            }
            Ok((_, v)) => last = format!("Discord refused: {}", v["data"]["message"].as_str().unwrap_or("the application id")),
            Err(e) => last = e.to_string(),
        }
    }
    Err(last)
}

fn run(id: String, rx: Receiver<Option<Value>>) {
    let mut pipe: Option<std::fs::File> = None;
    let mut want: Option<Value> = None;
    let mut dirty = false;
    let mut nonce = 0u64;
    let mut idle = 0u32;
    loop {
        // (Discord's own frames, as a friend's Join, read as they come: a second at most)
        if let Some(p) = pipe.as_mut() {
            while waiting(p) >= 8 {
                match read_frame(p) {
                    Ok((_, v)) => take_event(&v),
                    Err(_) => {
                        pipe = None;
                        break;
                    }
                }
            }
        }
        match rx.recv_timeout(Duration::from_secs(1)) {
            Ok(a) => {
                want = a;
                dirty = true;
                idle = 0;
            }
            Err(RecvTimeoutError::Timeout) => {
                idle += 1;
                if idle < 30 {
                    continue;
                }
                idle = 0;
            }
            Err(RecvTimeoutError::Disconnected) => {
                if let Some(p) = pipe.as_mut() {
                    nonce += 1;
                    let _ = p.write_all(&frame(1, &json!({ "cmd": "SET_ACTIVITY", "args": { "pid": std::process::id() }, "nonce": nonce.to_string() })));
                }
                return;
            }
        }
        if !dirty {
            continue;
        }
        if pipe.is_none() {
            match connect(&id) {
                Ok(p) => pipe = Some(p),
                Err(e) => {
                    *LAST.lock().unwrap() = (false, e);
                    continue; // (tried again in 30 s, or with the next change)
                }
            }
        }
        let p = pipe.as_mut().unwrap();
        nonce += 1;
        let mut args = json!({ "pid": std::process::id() });
        if let Some(a) = &want {
            args["activity"] = a.clone();
        }
        let sent = p.write_all(&frame(1, &json!({ "cmd": "SET_ACTIVITY", "args": args, "nonce": nonce.to_string() }))).and_then(|_| {
            // (the answer to it, an event that came first taken on the way)
            loop {
                let (op, v) = read_frame(p)?;
                if v["nonce"].is_null() && v["evt"].is_string() && v["evt"] != "ERROR" {
                    take_event(&v);
                    continue;
                }
                return Ok((op, v));
            }
        });
        match sent {
            Ok((_, v)) if v["evt"] == "ERROR" => *LAST.lock().unwrap() = (true, v["data"]["message"].as_str().unwrap_or("Discord refused the status").to_string()),
            Ok(_) => {
                *LAST.lock().unwrap() = (true, String::new());
                dirty = false;
            }
            Err(e) => {
                pipe = None; // (Discord closed: connected again next time)
                *LAST.lock().unwrap() = (false, e.to_string());
            }
        }
    }
}

fn sender(id: &str) -> Sender<Option<Value>> {
    let mut s = STATE.lock().unwrap();
    if let Some(tx) = s.as_ref() {
        return tx.clone();
    }
    let (tx, rx) = channel();
    let id = id.to_string();
    let _ = std::thread::Builder::new().name("sc64-discord".into()).spawn(move || run(id, rx));
    *s = Some(tx.clone());
    tx
}

#[tauri::command]
pub fn discord_state(app: tauri::State<'_, App>) -> Value {
    let Some(root) = app.root.as_deref() else { return json!({ "ok": true, "configured": false, "on": false }) };
    let (connected, error) = LAST.lock().unwrap().clone();
    json!({ "ok": true, "configured": !app_id(root).is_empty(), "on": turned_on(root), "connected": connected, "error": error })
}

/// A Discord friend's Join, accepted in Discord, taken once: the lobby code to join with (null: none)
#[tauri::command]
pub fn discord_take_join() -> Value {
    json!({ "ok": true, "code": JOIN.lock().unwrap().take() })
}

/// The player's choice, kept in launcher/settings.json; off clears the status at once.
#[tauri::command]
pub fn discord_set(app: tauri::State<'_, App>, on: bool) -> Value {
    let Some(root) = app.root.as_deref() else { return crate::fail("The project folder was not found.") };
    let mut s = read_settings(root);
    s.insert("discord".into(), json!(on));
    if let Err(e) = std::fs::write(settings_file(root), serde_json::to_string_pretty(&Value::Object(s)).unwrap_or_default()) {
        return crate::fail(format!("Could not save the setting: {}", e));
    }
    if !on {
        if let Some(tx) = STATE.lock().unwrap().take() {
            let _ = tx.send(None);
        } // (the thread clears the status and ends when its sender is gone)
    }
    json!({ "ok": true, "on": on })
}

/// What to show: { details, state, start (seconds since 1970), size, max } (any of them), or null for nothing.
#[tauri::command]
pub fn discord_activity(app: tauri::State<'_, App>, activity: Value) -> Value {
    let Some(root) = app.root.as_deref() else { return json!({ "ok": true, "off": true }) };
    let id = app_id(root);
    if id.is_empty() || !turned_on(root) {
        return json!({ "ok": true, "off": true });
    }
    let shown = if activity.is_null() {
        None
    } else {
        let mut a = json!({});
        for k in ["details", "state"] {
            if let Some(t) = activity[k].as_str().filter(|t| !t.is_empty()) {
                a[k] = json!(t.chars().take(120).collect::<String>());
            }
        }
        if let Some(t) = activity["start"].as_i64().filter(|t| *t > 0) {
            a["timestamps"] = json!({ "start": t });
        }
        if let (Some(n), Some(m)) = (activity["size"].as_u64(), activity["max"].as_u64()) {
            if n > 0 && m >= n {
                a["party"] = json!({ "id": format!("sc64-{}", activity["party"].as_str().unwrap_or("lobby")), "size": [n, m] });
                // (0.13.0: a lobby with room offers Discord friends Join; its secret is the lobby's code)
                if let Some(code) = activity["join"].as_str().filter(|c| !c.is_empty() && n < m) {
                    a["secrets"] = json!({ "join": code });
                }
            }
        }
        Some(a)
    };
    let _ = sender(&id).send(shown);
    json!({ "ok": true })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_round_trip() {
        let f = frame(1, &json!({ "cmd": "SET_ACTIVITY" }));
        assert_eq!(&f[..4], &1u32.to_le_bytes());
        let (op, v) = read_frame(&mut &f[..]).unwrap();
        assert_eq!((op, v["cmd"].as_str()), (1, Some("SET_ACTIVITY")));
    }
}
