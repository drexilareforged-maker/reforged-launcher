// Launcher 0.12.0 (requested: rehosting a game from its replay, ratings, player profiles and match history,
// replay search and live replays, a map vault of community maps whose authors allow it, a mod manager, a
// Discord status and a connection test before hosting): the commands the page uses for them, over our
// server's API (server/src/more.rs) and the player's own folders.
//   players, a player's page, the match history      online_players, online_player, online_games, online_me
//   the vault searched; live games, one followed     online_replay_search, online_live, online_live_watch/_stop/_state
//   reports and the admins' tools                    online_report, online_admin
//   the notice before maintenance, the server's state online_notice, online_status
//   the connection test                              net_test
//   the map vault                                    vault_maps, vault_map_get, vault_map_preview, vault_map_share
//   mods installed from a .zip or a folder, removed  mod_install, mod_remove
//   a replay's setup, for Rehost                     replay_setup
use crate::online::{api, ok, online_engine, root_of, signed_call, token};
use crate::{fill, find_game, hidden, make_catalog, player_maps, sha256_hex, str_of, App, Base};
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub(crate) fn q(text: &str) -> String {
    text.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{:02X}", b) }).collect()
}

// --- players, ratings, the match history ---

#[tauri::command]
pub async fn online_me(app: tauri::State<'_, App>) -> Result<Value, String> {
    let root = root_of(&app)?;
    crate::online::off(move || {
        let r = signed_call(&root, "GET", "/api/v1/me", None);
        if let Ok(v) = &r {
            crate::online::account_named(&root, &v["user"]);
        }
        ok(r)
    })
    .await
}

#[tauri::command]
pub async fn online_players(app: tauri::State<'_, App>, search: String) -> Result<Value, String> {
    let root = root_of(&app)?;
    Ok(ok(signed_call(&root, "GET", &format!("/api/v1/players?q={}&limit=100", q(search.trim())), None)))
}

#[tauri::command]
pub async fn online_player(app: tauri::State<'_, App>, name: String) -> Result<Value, String> {
    let root = root_of(&app)?;
    Ok(ok(signed_call(&root, "GET", &format!("/api/v1/players/{}", q(name.trim())), None)))
}

#[tauri::command]
pub async fn online_games(app: tauri::State<'_, App>, player: String) -> Result<Value, String> {
    let root = root_of(&app)?;
    Ok(ok(signed_call(&root, "GET", &format!("/api/v1/games?player={}&limit=50", q(player.trim())), None)))
}

/// The vault searched: { q, player, map, days, min_minutes } (any of them); (replays1) with scope "online" the online games
/// of everyone (server 0.8.1: the player's own and the public ones), newest first, `limit` (50 by default) from `offset`,
/// and between `since` and `until` (unix seconds); the answer's "more" says there is another page. An older server
/// answers the player's own list without "more" (the page says so).
#[tauri::command]
pub async fn online_replay_search(app: tauri::State<'_, App>, filter: Value) -> Result<Value, String> {
    let root = root_of(&app)?;
    Ok(ok(signed_call(&root, "GET", &replay_search_path(&filter), None)))
}

/// (replays1) The request of a vault search: the player's own list as it always was (limit 200; the words, player, map,
/// days and length), or with scope "online" all the online games (a page of `limit`, 50 by default, 100 at most, from `offset`).
/// `since` and `until` (unix seconds) narrow either; what is empty or 0 is left out.
pub(crate) fn replay_search_path(filter: &Value) -> String {
    let all = filter["scope"] == "online";
    let mut path = if all { format!("/api/v1/replays?scope=online&limit={}", filter["limit"].as_i64().unwrap_or(50).clamp(1, 100)) } else { "/api/v1/replays?limit=200".to_string() };
    let keys: &[&str] = if all { &["q", "player", "map", "days", "min_minutes", "offset", "since", "until"] } else { &["q", "player", "map", "days", "min_minutes", "since", "until"] };
    for k in keys.iter().copied() {
        let v = match &filter[k] {
            Value::String(s) => s.trim().to_string(),
            Value::Number(n) => n.to_string(),
            _ => String::new(),
        };
        if !v.is_empty() && v != "0" {
            path.push_str(&format!("&{}={}", k, q(&v)));
        }
    }
    path
}

/// (replays1) The account's own settings (server 0.8.1): { share_replays }. An older server has none: the page says so.
#[tauri::command]
pub async fn online_settings(app: tauri::State<'_, App>) -> Result<Value, String> {
    let root = root_of(&app)?;
    crate::online::off(move || ok(signed_call(&root, "GET", "/api/v1/me/settings", None))).await
}

/// (replays1) Share this account's online games' replays, and watching them live, with every signed-in player, or not
#[tauri::command]
pub async fn online_settings_set(app: tauri::State<'_, App>, share_replays: Option<bool>, country: Option<String>, avatar: Option<String>, emblem: Option<String>) -> Result<Value, String> {
    let root = root_of(&app)?;
    crate::online::off(move || ok(signed_call(&root, "PUT", "/api/v1/me/settings", Some(&settings_body(share_replays, country, avatar, emblem))))).await
}

/// Only what is changed is named (server 0.9.4: the flag shown beside the name too; an older server knows share_replays alone)
fn settings_body(share_replays: Option<bool>, country: Option<String>, avatar: Option<String>, emblem: Option<String>) -> Value {
    let mut b = json!({});
    if let Some(on) = share_replays {
        b["share_replays"] = json!(on);
    }
    if let Some(c) = country {
        b["country"] = json!(c);
    }
    // (TODO 304: the avatar and the emblem beside the name; the page offers them only when the server said it has them)
    for (k, v) in [("avatar", avatar), ("emblem", emblem)] {
        if let Some(v) = v {
            b[k] = json!(v);
        }
    }
    b
}

/// The country in Windows' own settings (Region), two letters, "" when it says none: the flag offered first. It stays on this
/// PC until the player chooses to show a flag.
#[tauri::command]
pub fn windows_country() -> String {
    crate::winfolders::country().unwrap_or_default()
}

/// What an online replay's file says of its game (its options, mods, armies), without fetching the file (server 0.9.4)
#[tauri::command]
pub async fn online_replay_about(app: tauri::State<'_, App>, id: i64) -> Result<Value, String> {
    let root = root_of(&app)?;
    crate::online::off(move || ok(signed_call(&root, "GET", &format!("/api/v1/replays/{}/about", id), None))).await
}

#[tauri::command]
pub async fn online_report(app: tauri::State<'_, App>, name: String, reason: String) -> Result<Value, String> {
    let root = root_of(&app)?;
    Ok(ok(signed_call(&root, "POST", "/api/v1/reports", Some(&json!({ "name": name, "reason": reason })))))
}

/// The admins' tools: mute, ban, unban, notice (a POST of `body`), reports (the list), report-done and map (with
/// body.id). The server refuses anyone who isn't an admin.
#[tauri::command]
pub async fn online_admin(app: tauri::State<'_, App>, action: String, body: Value) -> Result<Value, String> {
    let root = root_of(&app)?;
    let id = body["id"].as_i64().unwrap_or(0);
    let r = match action.as_str() {
        "mute" | "ban" | "unban" | "notice" => signed_call(&root, "POST", &format!("/api/v1/admin/{}", action), Some(&body)),
        "reports" => signed_call(&root, "GET", &format!("/api/v1/admin/reports{}", if body["all"] == true { "?all=1" } else { "" }), None),
        "report-done" => signed_call(&root, "POST", &format!("/api/v1/admin/reports/{}/done", id), None),
        "map" => signed_call(&root, "POST", &format!("/api/v1/admin/maps/{}", id), Some(&body)),
        "reset" => signed_call(&root, "POST", "/api/v1/admin/reset", Some(&body)),
        _ => Err("That isn't one of the admins' tools.".into()),
    };
    Ok(ok(r))
}

/// The notice before maintenance and the server's version (no sign-in): every minute, for the banner
#[tauri::command]
pub async fn online_notice(app: tauri::State<'_, App>) -> Result<Value, String> {
    let root = root_of(&app)?;
    crate::online::off(move || ok(api(&root).and_then(|a| a.call("GET", "/api/v1/info", None, None)).map_err(crate::online::online_err))).await
}

#[tauri::command]
pub async fn online_status(app: tauri::State<'_, App>) -> Result<Value, String> {
    let root = root_of(&app)?;
    crate::online::off(move || ok(api(&root).and_then(|a| a.call("GET", "/api/v1/status", None, None)).map_err(crate::online::online_err))).await
}

// --- live replays: the games under way, one followed into a growing replay the game plays as it grows ---

#[derive(Default)]
struct Following {
    game: String,
    stop: Option<Arc<AtomicBool>>,
    bytes: u64,
    ended: bool,
    error: String,
}

static FOLLOWING: Mutex<Option<Following>> = Mutex::new(None);

#[tauri::command]
pub async fn online_live(app: tauri::State<'_, App>) -> Result<Value, String> {
    let root = root_of(&app)?;
    Ok(ok(signed_call(&root, "GET", "/api/v1/live", None)))
}

/// Game `game`'s live replay fetched as far as watchers may have it, into live-<game>.SCFAReplay in the online
/// engine's replays folder, and followed from then on (one at a time). The page then opens it with the game's
/// --replay-live, which plays it as it grows.
#[tauri::command]
pub async fn online_live_watch(app: tauri::State<'_, App>, game: String, engine: String) -> Result<Value, String> {
    let root = root_of(&app)?;
    Ok(ok((|| {
        let m = online_engine(&root, &engine)?;
        let dir = PathBuf::from(fill(str_of(m.get("replays").ok_or("That engine keeps no replays.")?, "dir"), &Base::light(&root).vars())?);
        fs::create_dir_all(&dir).map_err(|e| format!("{}: {}", dir.display(), e))?;
        let safe: String = game.chars().filter(|c| c.is_ascii_alphanumeric()).take(32).collect();
        let file = dir.join(format!("live-{}.SCFAReplay", safe));
        let (api, token) = (api(&root)?, token(&root)?);
        // (the start of it now: the game needs the whole header to open it)
        let (bytes, _) = api.get_bytes(&format!("/api/v1/live/{}?from=0", q(&game)), Some(&token), &[])?;
        if sc64_replay::header(&bytes).is_err() {
            return Err("That game can't be watched yet: it shows a few minutes after it starts. Try again in a minute.".into());
        }
        fs::write(&file, &bytes).map_err(|e| format!("{}: {}", file.display(), e))?;
        // (the one followed before, let go)
        let stop = Arc::new(AtomicBool::new(false));
        {
            let mut f = FOLLOWING.lock().unwrap();
            if let Some(old) = f.as_ref().and_then(|x| x.stop.clone()) {
                old.store(true, Ordering::Relaxed);
            }
            *f = Some(Following { game: game.clone(), stop: Some(stop.clone()), bytes: bytes.len() as u64, ..Default::default() });
        }
        let (g, f2) = (game.clone(), file.clone());
        std::thread::Builder::new()
            .name("sc64-live-follow".into())
            .spawn(move || {
                let r = sc64_online::extra::follow_live(&api, &token, &g, &f2, &stop, |n, ended| {
                    if let Some(x) = FOLLOWING.lock().unwrap().as_mut().filter(|x| x.game == g) {
                        x.bytes = n;
                        x.ended = ended;
                    }
                });
                if let Err(e) = r {
                    if let Some(x) = FOLLOWING.lock().unwrap().as_mut().filter(|x| x.game == g) {
                        x.error = e;
                    }
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(json!({ "file": file.display().to_string(), "engine": str_of(&m, "id") }))
    })()))
}

#[tauri::command]
pub fn online_live_state() -> Value {
    match FOLLOWING.lock().unwrap().as_ref() {
        Some(f) => json!({ "ok": true, "game": f.game, "bytes": f.bytes, "ended": f.ended, "error": f.error, "following": f.stop.as_ref().map_or(false, |s| !s.load(Ordering::Relaxed)) && !f.ended }),
        None => json!({ "ok": true, "game": null }),
    }
}

#[tauri::command]
pub fn online_live_stop() -> Value {
    if let Some(s) = FOLLOWING.lock().unwrap().as_ref().and_then(|f| f.stop.clone()) {
        s.store(true, Ordering::Relaxed);
    }
    json!({ "ok": true })
}

// --- the connection test, before hosting ---

/// Twenty trips to one relay (id "": the main one)
#[derive(Clone, Debug)]
struct Trips {
    id: String,
    back: usize,
    loss: f64,
    median: f64,
    worst: f64,
    jitter: f64,
}

const TRIPS: usize = 20;

impl Trips {
    fn of(id: String, mut rtts: Vec<f64>) -> Trips {
        rtts.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let back = rtts.len().min(TRIPS);
        Trips {
            id,
            back,
            loss: (TRIPS - back) as f64 * 100.0 / TRIPS as f64,
            median: rtts.get(back / 2).copied().unwrap_or(0.0).round(),
            worst: rtts.last().copied().unwrap_or(0.0).round(),
            jitter: if back > 1 { (rtts[back * 9 / 10] - rtts[back / 10]).round() } else { 0.0 },
        }
    }

    fn json(&self) -> Value {
        json!({ "id": self.id, "sent": TRIPS, "back": self.back, "loss": self.loss, "median": self.median, "worst": self.worst, "jitter": self.jitter })
    }
}

fn relay_trips(id: String, addr: std::net::SocketAddr) -> Result<Trips, String> {
    Ok(Trips::of(id, sc64_online::extra::relay_ping(addr, TRIPS, Duration::from_millis(50))?))
}

/// The relay a game of this PC's would do best on: one that answers, by its trip and its losses (1% lost as bad as 5 ms more)
fn best_trips(trips: &[Trips]) -> Option<usize> {
    let cost = |t: &Trips| if t.back == 0 { f64::MAX } else { t.median + 5.0 * t.loss };
    (0..trips.len()).min_by(|a, b| cost(&trips[*a]).partial_cmp(&cost(&trips[*b])).unwrap())
}

#[cfg(test)]
mod trips_tests {
    use super::*;

    #[test]
    fn the_best_relay_counts() {
        let t = |id: &str, ms: f64, n: usize| Trips::of(id.into(), vec![ms; n]);
        let main = t("", 180.0, 10);
        assert_eq!((main.back, main.loss, main.median, main.jitter), (10, 50.0, 180.0, 0.0));
        assert_eq!(best_trips(&[main.clone(), t("moscow", 20.0, 20)]), Some(1), "half lost to the main one, the near one clean");
        assert_eq!(best_trips(&[t("", 60.0, 20), t("moscow", 150.0, 20)]), Some(0));
        assert_eq!(best_trips(&[t("", 0.0, 0), t("moscow", 400.0, 12)]), Some(1), "one that answers");
        assert_eq!(best_trips(&[t("", 0.0, 0)]), Some(0));
        assert_eq!(best_trips(&[]), None);
    }
}

/// The server's API answered three times (its time), every relay pinged twenty times (round trips and losses), a UDP
/// port of this PC's own: a verdict (good, fair, poor) with what to do about it.
#[tauri::command]
pub async fn net_test(app: tauri::State<'_, App>) -> Result<Value, String> {
    let root = root_of(&app)?;
    Ok(ok((|| {
        let api = api(&root)?;
        let mut api_ms = Vec::new();
        let mut info = Value::Null;
        for _ in 0..3 {
            let t = Instant::now();
            info = api.call("GET", "/api/v1/info", None, None).map_err(|e| format!("The game's server didn't answer: {}", e))?;
            api_ms.push((t.elapsed().as_secs_f64() * 1000.0).round());
        }
        // (0.23.8, TODO 52: every relay a game can use, each on its own thread; the best one counts. Until 0.23.7 only the main
        // one was tested, also for a player whose games go over another.)
        let (main, others) = crate::online::relay_targets(&root)?;
        let threads: Vec<_> = std::iter::once((String::new(), main)).chain(others).map(|(id, addr)| std::thread::spawn(move || relay_trips(id, addr))).collect();
        let trips = threads.into_iter().filter_map(|t| t.join().ok()).collect::<Result<Vec<Trips>, String>>()?;
        let best = best_trips(&trips).ok_or("The relays could not be tested.")?;
        let Trips { back, loss, median, jitter, .. } = trips[best];
        let local_udp = std::net::UdpSocket::bind("0.0.0.0:0").is_ok();
        let mut advice = Vec::new();
        let verdict = if back == 0 {
            advice.push("The relay didn't answer: a firewall may block UDP to the game's server (port 16501). Allow the launcher through Windows Firewall, or try another network.".to_string());
            "poor"
        } else if median <= 120.0 && loss <= 5.0 && jitter <= 60.0 {
            "good"
        } else if median <= 250.0 && loss <= 10.0 {
            if median > 120.0 {
                advice.push(format!("Your trips to the server take {} ms: games will play, with a little delay to orders.", median));
            }
            if loss > 5.0 {
                advice.push(format!("{}% of the test's packets were lost: a cable instead of Wi-Fi helps, as does closing downloads and streams.", loss.round()));
            }
            "fair"
        } else {
            advice.push(format!("Trips to the server take {} ms with {}% lost: everyone in your games would wait for your orders. Use a cable instead of Wi-Fi, close downloads and streams, or try another network.", median, loss.round()));
            "poor"
        };
        if !local_udp {
            advice.push("This PC gave the launcher no UDP port: a security program may block it.".into());
        }
        if jitter > 60.0 {
            advice.push(format!("The trips' times vary by {} ms: another program may be using the connection.", jitter));
        }
        Ok(json!({
            "verdict": verdict, "api_ms": api_ms, "relay": trips[best].json(), "relays": trips.iter().map(Trips::json).collect::<Vec<_>>(), "best": best,
            "local_udp": local_udp, "server": info["version"], "advice": advice,
        }))
    })()))
}

// --- the map vault ---

#[tauri::command]
pub async fn vault_maps(app: tauri::State<'_, App>, search: String) -> Result<Value, String> {
    let root = root_of(&app)?;
    let mut r = ok(signed_call(&root, "GET", &format!("/api/v1/maps?q={}", q(search.trim())), None));
    crate::vaultupdates::mark_old(&mut r, "maps"); // (TODO 309)
    Ok(r)
}

// tar.exe (Windows' own bsdtar) reads and writes zips: the names in one, each checked to stay inside `top`
pub(crate) fn zip_names(zip: &Path) -> Result<Vec<String>, String> {
    let mut c = Command::new(crate::diag::tar_exe());
    c.arg("-tf").arg(crate::diag::tar_path(zip));
    let o = hidden(&mut c).output();
    if !crate::diag::tar_ran(&o) {
        return crate::mapfix::package_names(zip); // (fix-install: no tar.exe, as under Wine)
    }
    let o = o.map_err(|e| format!("tar.exe: {}", e))?;
    if !o.status.success() {
        return Err("That zip can't be read.".into());
    }
    Ok(String::from_utf8_lossy(&o.stdout).lines().map(|l| l.trim().replace('\\', "/")).filter(|l| !l.is_empty()).collect())
}

pub(crate) fn safe_entry(name: &str) -> bool {
    !name.starts_with('/') && !name.contains(':') && !name.split('/').any(|p| p == "..")
}

pub(crate) fn unzip(zip: &Path, into: &Path) -> Result<(), String> {
    fs::create_dir_all(into).map_err(|e| format!("{}: {}", into.display(), e))?;
    let mut c = Command::new(crate::diag::tar_exe());
    c.arg("-xf").arg(crate::diag::tar_path(zip)).arg("-C").arg(crate::diag::tar_path(into));
    let o = hidden(&mut c).output();
    if !crate::diag::tar_ran(&o) {
        return crate::mapfix::unzip_package(zip, into).map_err(|e| format!("The zip couldn't be unpacked: {}", e));
    }
    let o = o.map_err(|e| format!("tar.exe: {}", e))?;
    if !o.status.success() {
        return Err(format!("The zip couldn't be unpacked: {}", crate::diag::text_of(&o.stderr).trim()));
    }
    Ok(())
}

/// A map of the vault into our own maps folder (mapcopies.rs from_vault), then the map list made again. `want`: the hash of the
/// files a lobby or a replay needs ({ differs } when the vault's are others). `chosen`: the player asked for it on the Map Vault page
#[tauri::command]
pub async fn vault_map_get(app: tauri::State<'_, App>, id: i64, want: Option<String>, chosen: Option<bool>) -> Result<Value, String> {
    let root = root_of(&app)?;
    crate::online::off(move || ok((|| {
        let list = signed_call(&root, "GET", "/api/v1/maps?q=", None)?;
        let m = list["maps"].as_array().and_then(|l| l.iter().find(|m| m["id"].as_i64() == Some(id)).cloned()).ok_or("That map isn't in the vault.")?;
        let maps = player_maps().ok_or("Your Documents folder wasn't found.")?;
        let mut got = crate::mapcopies::from_vault(&root, &maps, &m, &want.unwrap_or_default(), chosen == Some(true), &|zip| {
            let sha = api(&root)?.download(&format!("/api/v1/maps/{}/file", id), Some(&token(&root)?), zip, &mut |_, _| {})?;
            Ok(sc64_online::api::hex(&sha))
        })?;
        if got["differs"] != json!(true) {
            // (its whole-map picture, which the maps catalog takes for the picker in place of the one inside the map file)
            let _ = fetch_picture(&root, id);
            got["catalog"] = json!(make_catalog(&root).unwrap_or_else(|e| e));
        }
        Ok(got)
    })())).await
}

/// A vault item's picture, kept in launcher/cache/vault as <id>-pic.png (launcher 0.22.3: a new name, so a picture an older launcher
/// kept, which may be the vault's old one, is never taken for the current one). Asked for again after a day; if the vault can't be
/// reached the old one stays. Returns its path when there is one.
pub(crate) fn fetch_picture(root: &Path, id: i64) -> Option<PathBuf> {
    let file = root.join("launcher").join("cache").join("vault").join(format!("{}-pic.png", id));
    let stale = file.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).map(|a| a.as_secs() > 86_400).unwrap_or(false);
    if !file.is_file() || stale {
        let _ = (|| -> Result<(), String> {
            let (bytes, _) = api(root)?.get_bytes(&format!("/api/v1/maps/{}/preview", id), Some(&token(root)?), &[])?;
            if !bytes.starts_with(b"\x89PNG") {
                return Err("not a PNG".into());
            }
            fs::create_dir_all(file.parent().unwrap()).map_err(|e| e.to_string())?;
            fs::write(&file, bytes).map_err(|e| e.to_string())
        })();
    }
    file.is_file().then_some(file)
}

/// A vault map's preview, kept in launcher/cache/vault: its address for the page (the sc64cache scheme), or none.
#[tauri::command]
pub async fn vault_map_preview(app: tauri::State<'_, App>, id: i64) -> Result<Value, String> {
    let root = root_of(&app)?;
    // (vault5, 0.22.3: a picture kept a day is asked for again, so a new picture the vault was given for the same item reaches players)
    Ok(match crate::online::off(move || fetch_picture(&root, id).is_some()).await {
        Ok(true) => json!({ "ok": true, "url": format!("http://{}.localhost/vault/{}-pic.png", crate::CACHE_SCHEME, id) }),
        _ => json!({ "ok": true, "url": null }),
    })
}

// The map catalog's entry for a folder (launcher/cache/maps-data.js)
fn catalog_entry(root: &Path, folder: &str) -> Option<Value> {
    let text = fs::read_to_string(root.join("launcher").join("cache").join("maps-data.js")).ok()?;
    let start = text.find('=').and_then(|e| text[e..].find('[').map(|b| e + b))?;
    let list: Vec<Value> = serde_json::from_str(&text[start..=text.rfind(']')?]).ok()?;
    list.into_iter().find(|m| str_of(m, "folder").eq_ignore_ascii_case(folder) && str_of(m, "source") == "yours")
}

fn scmaps(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in fs::read_dir(&d).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else if p.extension().map_or(false, |x| x.eq_ignore_ascii_case("scmap")) {
                out.push(p);
            }
        }
    }
    out
}

/// One of the player's own maps (in their maps folder) put in the vault, with who made it and whether its author
/// allows sharing it (`permission` "author": the player made it; "allowed": its author allows it, `note` says where).
/// Never one of the original game's: refused by its folder's name, and by any .scmap that is byte for byte one of
/// the install's. It waits for an admin before others see it.
#[tauri::command]
pub async fn vault_map_share(app: tauri::State<'_, App>, folder: String, author: String, permission: String, note: String, description: String,
                             terms: Option<String>, rights: Option<bool>, licence: Option<String>, credit: Option<Value>) -> Result<Value, String> {
    let root = root_of(&app)?;
    Ok(ok((|| {
        // (vault3, 2026-12-19: the vault's upload terms accepted and the right to share claimed before anything is sent;
        // recorded in a file beside the map's own and in the request, which the server keeps with the map)
        if terms.as_deref() != Some(crate::communityvault::TERMS_VERSION) {
            return Err("Accept the vault's upload terms to put a map in the vault.".into());
        }
        if rights != Some(true) {
            return Err("Tick that you made this map or have the right to share it.".into());
        }
        let edits = licence.unwrap_or_default();
        if !edits.is_empty() && crate::mapmaker::edit_choice(&edits).is_none() {
            return Err("That isn't one of the licences offered for changed copies.".into());
        }
        if folder.is_empty() || folder.contains(['/', '\\', ':']) || folder.contains("..") {
            return Err("That isn't a map folder's name.".into());
        }
        let maps = player_maps().ok_or("Your Documents folder wasn't found.")?;
        // (TODO 268: the copy in use, in our folder or, while it is used, the shared one)
        let dir = crate::mapcopies::picked(&root, &maps, &folder).ok_or("Only maps in your own maps folder can be shared.")?;
        // (not one of the original game's: by name, then by the map file's bytes)
        if let Some(game) = find_game(Some(&root)).map(|(d, _)| d.join("maps")) {
            if game.join(&folder).exists() {
                return Err("That's one of the original game's maps: every player has those, and they aren't ours to pass on.".into());
            }
            let originals = scmaps(&game);
            for mine in scmaps(&dir) {
                let size = fs::metadata(&mine).map(|m| m.len()).unwrap_or(0);
                let hash = sha256_hex(&mine);
                if originals.iter().any(|o| fs::metadata(o).map(|m| m.len()).unwrap_or(1) == size && sha256_hex(o) == hash) {
                    return Err("That map's .scmap is one of the original game's own: it can't go in the vault.".into());
                }
            }
        }
        // (every file of the folder against the install's own archives, and no program in it)
        crate::communityvault::check_folder(&root, &dir, "map")?;
        let entry = catalog_entry(&root, &folder).unwrap_or(Value::Null);
        // (the licence's record, among the map's files in the zip; the map's own folder is only read, TODO 268)
        let record = crate::mapmaker::licence_file(&folder, author.trim(), &permission, note.trim(), &edits, &crate::mapmaker::now_text());
        let sent = crate::folders::to_send(&root, &dir, &record)?;
        let tmp = root.join("launcher").join("cache").join("vault").join("upload.zip");
        fs::create_dir_all(tmp.parent().unwrap()).map_err(|e| e.to_string())?;
        let _ = fs::remove_file(&tmp);
        let mut c = Command::new(crate::diag::tar_exe());
        c.arg("-a").arg("-c").arg("-f").arg(crate::diag::tar_path(&tmp)).arg("-C").arg(crate::diag::tar_path(sent.parent().unwrap())).arg(sent.file_name().unwrap());
        let o = hidden(&mut c).output().map_err(|e| format!("tar.exe: {}", e));
        let _ = fs::remove_dir_all(sent.parent().unwrap());
        let o = o?;
        if !o.status.success() {
            return Err(format!("The map couldn't be zipped: {}", crate::diag::text_of(&o.stderr).trim()));
        }
        let bytes = fs::read(&tmp).map_err(|e| e.to_string())?;
        let _ = fs::remove_file(&tmp);
        let size = entry["size"].as_array().map(|s| format!("{}x{}", s[0].as_u64().unwrap_or(0) / 51, s[1].as_u64().unwrap_or(0) / 51)).unwrap_or_default();
        let name = entry["name"].as_str().unwrap_or(&folder).to_string();
        let about: String = description.trim().chars().take(1000).collect();
        let path = format!("/api/v1/maps?folder={}&name={}&author={}&players={}&size={}&permission={}&note={}&description={}&licence={}&terms={}&rights=1{}", q(&folder), q(&name), q(author.trim()),
                           entry["players"].as_u64().unwrap_or(0), q(&size), q(&permission), q(note.trim()), q(&about), q(&edits), crate::communityvault::TERMS_VERSION,
                           crate::communityvault::credit_query(&credit.unwrap_or(Value::Null)));
        let (api, token) = (api(&root)?, token(&root)?);
        let v = api.post_bytes(&path, &token, &bytes)?;
        let id = v["id"].as_i64().ok_or("The server didn't say the map's number.")?;
        // (its preview, as the map list made it)
        if let Some(p) = entry["preview"].as_str() {
            if let Ok(png) = fs::read(root.join("launcher").join("cache").join(p)) {
                let _ = api.post_bytes(&format!("/api/v1/maps/{}/preview", id), &token, &png);
            }
        }
        Ok(json!({ "id": id, "status": v["status"], "bytes": bytes.len() }))
    })()))
}

// --- mods: installed from a .zip or a folder, removed (kept aside) ---

// (0.18.0: the folder the mods list shows, launcher/content's "mods" path: main.rs player_mods_folder)
fn player_mods_dir(root: &Path) -> Result<PathBuf, String> {
    crate::player_mods_folder(root)
}

/// (TODO 268) Beside our mods folder: a mod is unpacked or copied there whole, then put in place in one move
fn mod_staging(own: &Path) -> PathBuf {
    own.with_file_name("mods-install-partial")
}

pub(crate) fn copy_dir(from: &Path, to: &Path) -> Result<(), String> {
    fs::create_dir_all(to).map_err(|e| format!("{}: {}", to.display(), e))?;
    for e in fs::read_dir(from).map_err(|e| format!("{}: {}", from.display(), e))?.flatten() {
        let (p, q) = (e.path(), to.join(e.file_name()));
        if p.is_dir() {
            copy_dir(&p, &q)?;
        } else {
            fs::copy(&p, &q).map_err(|e| format!("{}: {}", p.display(), e))?;
        }
    }
    Ok(())
}

/// A mod put in Reforged's own mods folder (TODO 268; before, the shared one): a folder with a mod_info.lua, or a .zip of one (its mod_info.lua at its top,
/// or in the one folder it holds). Nothing already there is written over.
#[tauri::command]
pub async fn mod_install(app: tauri::State<'_, App>, path: String) -> Result<Value, String> {
    let root = root_of(&app)?;
    crate::online::off(move || ok(install_mod(&root, &path))).await
}

fn unzip_mod(zip: &Path, into: &Path) -> Result<(), String> {
    match crate::mapfix::unzip_exact(zip, into) {
        Ok(()) => Ok(()),
        Err(crate::mapfix::Unzip::Bad(e)) => Err(format!("The zip couldn't be unpacked: {}", e)),
        Err(crate::mapfix::Unzip::Other(_)) => unzip(zip, into), // (stored in a way it doesn't read: tar.exe, as before)
    }
}

pub(crate) fn install_mod(root: &Path, path: &str) -> Result<Value, String> {
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let own = crate::modcopies::own_dir(&player_mods_dir(root)?);
    let staging = mod_staging(&own);
    let _ = fs::remove_dir_all(&staging);
    let done = (|| {
        let src = PathBuf::from(path.trim().trim_matches('"'));
        let mods = staging.clone();
        fs::create_dir_all(&own).map_err(|e| format!("{}: {}", own.display(), e))?;
        fs::create_dir_all(&mods).map_err(|e| format!("{}: {}", mods.display(), e))?;
        let stem = src.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        let name = if src.is_dir() {
            if !src.join("mod_info.lua").is_file() {
                return Err("That folder has no mod_info.lua: it isn't a mod.".into());
            }
            let to = mods.join(src.file_name().ok_or("That folder has no name.")?);
            copy_dir(&src, &to)?;
            to.file_name().unwrap().to_string_lossy().to_string()
        } else if src.extension().map_or(false, |e| e.eq_ignore_ascii_case("zip") || e.eq_ignore_ascii_case("scd")) && src.is_file() {
            // (our own reader first, as in unzip_mod: tar.exe can't list some zips with Cyrillic names)
            let names = crate::mapfix::package_names(&src).or_else(|_| zip_names(&src))?;
            if names.iter().any(|n| !safe_entry(n)) {
                return Err("That zip holds a path that leaves its folder: not unpacked.".into());
            }
            let infos: Vec<&String> = names.iter().filter(|n| n.to_ascii_lowercase().ends_with("mod_info.lua")).collect();
            if infos.iter().any(|n| n.eq_ignore_ascii_case("mod_info.lua")) {
                // (the mod's files at the zip's top: unpacked into a folder named after the zip)
                let to = mods.join(&stem);
                unzip_mod(&src, &to)?;
                stem
            } else {
                let tops: std::collections::BTreeSet<String> = infos.iter().filter(|n| n.split('/').count() == 2).map(|n| n.split('/').next().unwrap().to_string()).collect();
                let top = match tops.len() {
                    1 => tops.into_iter().next().unwrap(),
                    0 => return Err("That zip has no mod_info.lua: it isn't a mod.".into()),
                    _ => return Err("That zip holds several mods: unpack it into Reforged's mods folder yourself (Mod Vault, Installed, Open mods folder).".into()),
                };
                if names.iter().any(|n| !n.starts_with(&format!("{}/", top)) && n != &top) {
                    return Err("That zip holds more than its mod's folder: unpack it yourself.".into());
                }
                unzip_mod(&src, &mods)?;
                top
            }
        } else {
            return Err("Drop a mod's folder or its .zip.".into());
        };
        let (uid, _) = crate::vaultmods::installed(&mods, &name).ok_or("That mod's mod_info.lua can't be read.")?;
        if uid.is_empty() {
            return Err("That mod's mod_info.lua names no uid: the game can't use it.".into());
        }
        if own.join(&name).exists() {
            return Err(format!("Reforged's mods folder has a folder named {} already.", name));
        }
        // (the same mod in another folder: the list takes one of the two and hides the other)
        if crate::modcopies::own_has(&player_mods_dir(root)?, &uid) {
            return Err("Reforged's mods folder has that mod already, in another folder: remove it first.".into());
        }
        crate::modcopies::put(root, &mods.join(&name), None)?;
        Ok(json!({ "folder": name }))
    })();
    let _ = fs::remove_dir_all(&staging);
    done
}

/// A mod in Reforged's own mods folder taken out of it (moved to mods-removed beside it, so nothing is lost), and off. One that is
/// only in the shared folder stays there (TODO 268), unless an earlier launcher put it there and it is as it came (TODO 273)
#[tauri::command]
pub async fn mod_remove(app: tauri::State<'_, App>, uid: String) -> Result<Value, String> {
    let root = root_of(&app)?;
    crate::online::off(move || ok(player_mods_dir(&root).and_then(|mods| remove_mod(&crate::mods_base(&root), &mods, &uid)))).await
}

pub(crate) fn remove_mod(base: &crate::Base, mods: &Path, uid: &str) -> Result<Value, String> {
    let root = base.root.as_path();
    let found = crate::player_mods(base).into_iter().find(|m| str_of(m, "uid") == uid).ok_or("That mod isn't installed.")?;
    let own = crate::modcopies::own_dir(mods);
    let copy = |ours: bool| found["copies"].as_array().into_iter().flatten().find(|c| c["ours"] == json!(ours)).map(|c| PathBuf::from(str_of(c, "path")));
    let name = |f: &Path| f.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let _one = crate::modcopies::placing();
    let folder = match copy(true).filter(|f| f.is_dir() && f.parent() == Some(own.as_path())) {
        Some(f) => f,
        None => {
            let f = copy(false).filter(|f| f.is_dir() && f.parent() == Some(mods)).ok_or("Only mods in your own mods folder can be removed here.")?;
            crate::folders::may_remove(root, "mods", mods, &name(&f))?;
            f
        }
    };
    let ours = folder.parent() == Some(own.as_path());
    let to = crate::folders::keep_aside(&folder, &mods.with_file_name("mods-removed"))?;
    crate::vaultmods::forget_install(root, &if ours { crate::vaultmods::own_key(&name(&folder)) } else { name(&folder) });
    // (TODO 245: the other copy of it is still here, and stays on or off as it was)
    if found["copies"].as_array().map_or(0, |l| l.len()) < 2 {
        // (and off: out of the launcher's list of the player's sim mods)
        let mut s = crate::read_settings(root);
        if let Some(list) = s.get_mut("mods").and_then(Value::as_array_mut) {
            list.retain(|u| u.as_str() != Some(uid));
            let _ = fs::write(crate::settings_file(root), serde_json::to_string_pretty(&Value::Object(s)).unwrap_or_default());
        }
    }
    Ok(json!({ "moved_to": to.display().to_string() }))
}

// --- Rehost: a replay's setup ---

/// What a replay was: its map, the lobby's options, its mods, each army (name, faction, team, start, colour, AI or
/// player). The page sets a battle up from it (Skirmish, or an online lobby). A saved game begins as its replay does. The options
/// name the copy of the map also when only this launcher's record knows it (TODO 253, mapcopies.rs)
#[tauri::command]
pub async fn replay_setup(app: tauri::State<'_, App>, file: String) -> Result<Value, String> {
    Ok(ok((|| {
        let p = PathBuf::from(&file);
        if !p.extension().map_or(false, |e| e.eq_ignore_ascii_case("SCFAReplay") || e.eq_ignore_ascii_case("SCFASaveGame")) {
            return Err("That isn't a replay file.".into());
        }
        let bytes = fs::read(&p).map_err(|e| format!("{}: {}", p.display(), e))?;
        let mut v = sc64_replay::summary(&bytes)?;
        if let Some(root) = app.root.as_deref() {
            crate::mapcopies::name_copy(root, &p, &mut v["options"]);
        }
        Ok(v)
    })()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entries_that_leave_their_folder() {
        assert!(safe_entry("Map/Map.scmap") && safe_entry("Map/sub/x.lua"));
        assert!(!safe_entry("../evil") && !safe_entry("Map/../../x") && !safe_entry("/abs") && !safe_entry("C:/x"));
        assert_eq!(q("a b/c"), "a%20b%2Fc");
    }

    #[test]
    fn a_setting_names_only_itself() {
        assert_eq!(settings_body(Some(false), None, None, None), json!({ "share_replays": false }), "as every launcher before asked");
        assert_eq!(settings_body(None, Some("de".into()), None, None), json!({ "country": "de" }));
        assert_eq!(settings_body(None, Some(String::new()), None, None), json!({ "country": "" }), "no flag is a choice too");
        assert_eq!(settings_body(None, None, Some("fox".into()), Some(String::new())), json!({ "avatar": "fox", "emblem": "" }));
    }

    #[test]
    fn the_vault_search_asks_as_before_and_for_all_online_games() {
        // (the player's own list: the request an older launcher made, whatever the page keeps besides)
        assert_eq!(replay_search_path(&json!({})), "/api/v1/replays?limit=200");
        assert_eq!(
            replay_search_path(&json!({ "q": " two words ", "player": "Bob", "map": "SCMP_009", "days": 7, "min_minutes": 0, "scope": "mine", "page": 3, "offset": 150 })),
            "/api/v1/replays?limit=200&q=two%20words&player=Bob&map=SCMP_009&days=7"
        );
        // (all online games: a page, the dates, no 0s)
        assert_eq!(replay_search_path(&json!({ "scope": "online" })), "/api/v1/replays?scope=online&limit=50");
        assert_eq!(
            replay_search_path(&json!({ "scope": "online", "limit": 50, "offset": 100, "map": "Seton", "since": 1766000000, "until": 1766086400, "days": 0 })),
            "/api/v1/replays?scope=online&limit=50&map=Seton&offset=100&since=1766000000&until=1766086400"
        );
        assert_eq!(replay_search_path(&json!({ "scope": "online", "limit": 5000 })), "/api/v1/replays?scope=online&limit=100", "a page is 100 at most");
        assert_eq!(replay_search_path(&json!({ "scope": "online", "player": "a&b=c" })), "/api/v1/replays?scope=online&limit=50&player=a%26b%3Dc", "words are encoded");
    }
}
