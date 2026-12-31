// sc64-online: the launcher's online side from the command line (tests on this PC; a look at a server).
//   sc64-online signup  --server URL [--pin HEX] --invite CODE --name NAME --password PW   -> prints the token
//   sc64-online signin  --server URL [--pin HEX] --name NAME --password PW
//   sc64-online lobbies --server URL [--pin HEX] --token T        (also: replays --token T; info)
//   sc64-online updates --server URL [--pin HEX] --key HEX [--download DIR]   the update files, checked as a launcher would
//   sc64-online host    --server URL [--pin HEX] --token T --map MAP [--title NAME] [--locked] [--max N]
//                       [--code-out FILE] [--replays DIR] [--cwd DIR] -- <game program> <its arguments...>
//   sc64-online join    --server URL [--pin HEX] --token T (--code CODE | --id N) [--replays DIR] [--cwd DIR] -- <game> ...
// The launcher's lobby (task E, 2026-11-30), as a launcher would drive it, for tests:
//   sc64-online host2   --server URL [--pin HEX] --token T --map MAP --spots N --defaults launcher/ui/lobby-defaults.js
//                       [--title NAME] [--locked] [--code-out FILE] [--players N] [--ai KEY]... [--option KEY=VALUE]...
//                       [--version V] [--replays DIR] [--cwd DIR] -- <game> ...
//       hosts, waits for N members (with the host) all Ready, launches, and starts the game straight into the battle
//       with a session made from the lobby's setup as the launcher's Session.build makes it
//   sc64-online join2   --server URL [--pin HEX] --token T (--code CODE | --id N) [--version V] [--faction F] [--replays DIR]
//                       [--cwd DIR] -- <game> ...      joins, presses Ready, and starts its game when the host launches
// The mod vault (launcher 0.18.0, 2026-12-09; see vault_cli):
//   sc64-online vault-fetch --url URL --bytes N --to FILE [--sha256 HEX]
//   sc64-online vault (--server URL [--pin HEX] | --manifest FILE) --key HEX [--get FOLDER --mods DIR --cache DIR]
// Each step is a line on stdout ("sc64-online: ...").
use sc64_online::session::{self, DirectRole, Plan, Role};
use sc64_online::Api;
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::{Duration, Instant};

fn fail(msg: &str) -> ! {
    eprintln!("sc64-online: {}", msg);
    std::process::exit(1)
}

fn lua_str(s: &str) -> String {
    format!("'{}'", s.replace('\\', "\\\\").replace('\'', "\\'"))
}

fn lua_val(v: &Value) -> String {
    match v {
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => n.to_string(),
        Value::String(s) => lua_str(s),
        Value::Object(o) => format!("{{{} }}", o.iter().map(|(k, x)| format!(" {} = {},", k, lua_val(x))).collect::<String>()),
        _ => "''".into(),
    }
}

/// The session text for a launcher's lobby, as the launcher's Session.build makes it (launcher/ui/api.js): every
/// option at its lobby default, then what the launcher fixes, then the setup's options; each army keyed by its start.
fn test_session(lobby: &Value, defaults: &Value) -> String {
    let setup = &lobby["setup"];
    let map = setup["map"].as_str().unwrap_or("");
    let names: std::collections::HashMap<i64, String> = lobby["members"].as_array().cloned().unwrap_or_default().iter()
        .filter_map(|m| Some((m["id"].as_i64()?, m["name"].as_str()?.to_string()))).collect();
    let mut options = defaults.as_object().cloned().unwrap_or_default();
    options.insert("ScenarioFile".into(), json!(format!("/maps/{}/{}_scenario.lua", map, map)));
    options.insert("AllowObservers".into(), json!(true));
    options.insert("Timeouts".into(), json!("-1"));
    options.insert("Unranked".into(), json!("Yes"));
    options.insert("Ratings".into(), json!({}));
    options.insert("ClanTags".into(), json!({}));
    for (k, v) in setup["options"].as_object().cloned().unwrap_or_default() {
        options.insert(k, v);
    }
    let mut out = vec!["-- Written by sc64-online (a test of the launcher's lobby).".to_string(), "GameConfig = {".into(), "  GameMods = {".into(), "  },".into(), "  GameOptions = {".into()];
    for (k, v) in &options {
        out.push(format!("    {} = {},", k, lua_val(v)));
    }
    out.push("  },".into());
    out.push("  Observers = {".into());
    for (i, u) in setup["observers"].as_array().cloned().unwrap_or_default().iter().enumerate() {
        let id = u.as_i64().unwrap_or(0);
        out.push(format!("    [{}] = {{ Human = true, OwnerID = '{}', PlayerName = {}, Ready = true }},", i + 1, id, lua_str(names.get(&id).map(String::as_str).unwrap_or("Observer"))));
    }
    out.push("  },".into());
    out.push("  PlayerOptions = {".into());
    let mut army = 0;
    // ([online4] PR-87) a free-for-all army's own team is army + 2, or army + 6 when an army is on a numbered team (those are the game's 2 to 5)
    let numbered = setup["slots"].as_array().map_or(false, |l| l.iter().any(|s| matches!(s["kind"].as_str(), Some("player" | "ai")) && s["team"].as_u64().unwrap_or(0) > 0));
    for slot in setup["slots"].as_array().cloned().unwrap_or_default() {
        let kind = slot["kind"].as_str().unwrap_or("open");
        if kind != "player" && kind != "ai" {
            continue;
        }
        let spot = slot["spot"].as_u64().unwrap_or(1);
        let team = slot["team"].as_u64().unwrap_or(0);
        let team = if team == 0 { army + if numbered { 6 } else { 2 } } else { team + 1 };
        army += 1;
        let faction = slot["faction"].as_u64().filter(|f| *f >= 1).unwrap_or(1);
        let color = slot["color"].as_u64().unwrap_or(1);
        let (human, owner, name, ai) = if kind == "player" {
            let id = slot["user"].as_i64().unwrap_or(0);
            (true, id.to_string(), names.get(&id).cloned().unwrap_or_else(|| "Player".into()), String::new())
        } else {
            // (the AIs belong to nobody, as the launcher's: task F)
            (false, String::new(), "AI".to_string(), slot["ai"].as_str().unwrap_or("").to_string())
        };
        out.push(format!("    [{}] = {{ AIPersonality = {}, ArmyColor = {}, Civilian = false, Faction = {}, Human = {}, OwnerID = {}, PlayerColor = {}, PlayerName = {}, Ready = true, StartSpot = {}, Team = {} }},",
            spot, lua_str(&ai), color, faction, human, lua_str(&owner), color, lua_str(&name), spot, team));
    }
    out.push("  },".into());
    out.push("}".into());
    out.join("\n") + "\n"
}

// The lobby's events after `after`, waiting up to `wait` s: (events, the lobby now, closed)
fn events(api: &Api, token: &str, id: u64, after: u64, wait: u64) -> (Vec<Value>, Value, bool) {
    match api.call("GET", &format!("/api/v1/lobbies/{}/events?after={}&wait={}", id, after, wait), Some(token), None) {
        Ok(v) => (v["events"].as_array().cloned().unwrap_or_default(), v["lobby"].clone(), v["closed"].as_bool() == Some(true)),
        Err(e) => fail(&e),
    }
}

/// (launcher 0.18.0) The mod vault as a launcher uses it (sc64_online::vault, the same code), without a window:
///   vault-fetch --url URL --bytes N --to FILE [--sha256 HEX]   the download alone: HTTPS, the allowed hosts, each
///                                                              redirect checked, taken up where a broken one stopped
///   vault [--server URL [--pin HEX] | --manifest FILE] --key HEX [--get FOLDER --mods DIR --cache DIR]
///       the vault's entries checked against the update key; --get fetches one (or takes the cache's), checks its
///       SHA-256, unpacks it into DIR (through DIR's parent\mods-vault-partial) and reads the folder's content hash back
fn vault_cli(args: &[String]) {
    use sc64_online::vault;
    let opt = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1).cloned());
    let need = |name: &str| opt(name).unwrap_or_else(|| fail(&format!("{} is needed", name)));
    let say = |line: &str| println!("sc64-online: {}", line);
    let stop = AtomicBool::new(false);
    // (the first call shows where it starts: 0, or where a broken download stopped)
    let mut last: Option<Instant> = None;
    let mut shown = |done: u64, total: u64| {
        if last.map_or(true, |l| l.elapsed() >= Duration::from_secs(5)) || done == total {
            last = Some(Instant::now());
            println!("sc64-online: {} of {} bytes", done, total);
        }
    };
    if args[0] == "vault-fetch" {
        let to = PathBuf::from(need("--to"));
        let bytes: u64 = need("--bytes").parse().unwrap_or_else(|_| fail("--bytes is a number"));
        let t = Instant::now();
        vault::fetch(&need("--url"), bytes, &to, &mut shown, &stop).unwrap_or_else(|e| fail(&e));
        let sha = vault::sha256_file(&to).unwrap_or_default();
        say(&format!("fetched {} bytes in {:.1} s, SHA-256 {}", std::fs::metadata(&to).map(|m| m.len()).unwrap_or(0), t.elapsed().as_secs_f64(), sha));
        if let Some(want) = opt("--sha256") {
            if want.to_ascii_lowercase() != sha {
                fail("the SHA-256 DIFFERS");
            }
            say("the SHA-256 matches");
        }
        return;
    }
    let manifest: Value = match opt("--manifest") {
        Some(f) => serde_json::from_str(std::fs::read_to_string(&f).unwrap_or_else(|e| fail(&format!("{}: {}", f, e))).trim_start_matches('\u{feff}')).unwrap_or_else(|e| fail(&format!("{}: {}", f, e))),
        None => Api::new(&need("--server"), &opt("--pin").unwrap_or_default()).unwrap_or_else(|e| fail(&e)).call("GET", "/api/v1/updates", None, None).unwrap_or_else(|e| fail(&e)),
    };
    let (good, bad) = vault::list(&manifest, &need("--key")).unwrap_or_else(|e| fail(&e));
    for m in &good {
        say(&format!("vault: {} v{} ({}), {} bytes, {} files, {} bytes unpacked, from {}: signed by the update key", m.folder, m.version, m.name, m.bytes, m.files, m.unpacked, m.url));
    }
    for (f, why) in &bad {
        say(&format!("vault: {} REFUSED: {}", f, why));
    }
    let Some(folder) = opt("--get") else { return };
    let m = good.iter().find(|m| m.folder == folder).unwrap_or_else(|| fail("the vault has no such mod (signed)"));
    let (mods, cache) = (PathBuf::from(need("--mods")), PathBuf::from(need("--cache")));
    let zip = cache.join(&m.file);
    if vault::sha256_file(&zip).as_deref() == Some(m.sha256.as_str()) {
        say(&format!("the cache has {} already", m.file));
    } else {
        let t = Instant::now();
        vault::fetch(&m.url, m.bytes, &zip, &mut shown, &stop).unwrap_or_else(|e| fail(&e));
        say(&format!("fetched in {:.1} s", t.elapsed().as_secs_f64()));
    }
    if vault::sha256_file(&zip).as_deref() != Some(m.sha256.as_str()) {
        fail("the zip's SHA-256 differs from the vault's: not unpacked");
    }
    say("the zip's SHA-256 matches the signed entry");
    std::fs::create_dir_all(&mods).unwrap_or_else(|e| fail(&e.to_string()));
    let staging = mods.parent().unwrap_or(&mods).join("mods-vault-partial");
    let t = Instant::now();
    vault::unpack(&zip, m, &mods, &staging, &mut shown, &stop).unwrap_or_else(|e| fail(&e));
    let (content, unpacked, files) = vault::content_of_folder(&mods, &m.folder).unwrap_or_else(|e| fail(&e));
    say(&format!("unpacked in {:.1} s: {} files, {} bytes, content hash {} ({})", t.elapsed().as_secs_f64(), files, unpacked, content,
        if content == m.content && unpacked == m.unpacked && files == m.files { "the vault's" } else { "NOT the vault's" }));
}

fn main() {
    let all: Vec<String> = std::env::args().skip(1).collect();
    let split = all.iter().position(|a| a == "--").unwrap_or(all.len());
    let (args, game) = (&all[..split], if split < all.len() { &all[split + 1..] } else { &all[all.len()..] });
    let opt = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1).cloned());
    let has = |name: &str| args.iter().any(|a| a == name);
    let need = |name: &str| opt(name).unwrap_or_else(|| fail(&format!("{} is needed", name)));
    if matches!(args.first().map(String::as_str), Some("vault-fetch") | Some("vault")) {
        return vault_cli(args);
    }
    let api = Api::new(&need("--server"), &opt("--pin").unwrap_or_default()).unwrap_or_else(|e| fail(&e));
    let say = |line: &str| println!("sc64-online: {}", line);
    let print = |v: &Value| println!("{}", serde_json::to_string_pretty(v).unwrap());
    match args.first().map(String::as_str).unwrap_or("") {
        "signup" => {
            let v = api.call("POST", "/api/v1/signup", None, Some(&json!({"invite": need("--invite"), "name": need("--name"), "password": need("--password")}))).unwrap_or_else(|e| fail(&e));
            println!("{}", v["token"].as_str().unwrap_or(""));
        }
        "signin" => {
            let v = api.call("POST", "/api/v1/signin", None, Some(&json!({"name": need("--name"), "password": need("--password")}))).unwrap_or_else(|e| fail(&e));
            println!("{}", v["token"].as_str().unwrap_or(""));
        }
        "lobbies" => print(&api.call("GET", "/api/v1/lobbies", Some(&need("--token")), None).unwrap_or_else(|e| fail(&e))),
        "replays" => print(&api.call("GET", "/api/v1/replays", Some(&need("--token")), None).unwrap_or_else(|e| fail(&e))),
        "info" => print(&api.call("GET", "/api/v1/info", None, None).unwrap_or_else(|e| fail(&e))),
        "updates" => {
            // As an installed launcher sees them: each entry's signature checked with --key; --download DIR also
            // fetches each file and checks its SHA-256 and size.
            let manifest = api.call("GET", "/api/v1/updates", None, None).unwrap_or_else(|e| fail(&e));
            let key = need("--key");
            for kind in ["launcher", "game"] {
                match sc64_online::update::entry(&manifest, kind, &key) {
                    Ok(None) => say(&format!("{}: none published", kind)),
                    Err(e) => say(&format!("{}: REFUSED: {}", kind, e)),
                    Ok(Some(e)) => {
                        say(&format!("{}: {} ({}, {} bytes), signed by the update key", kind, e.version, e.file, e.bytes));
                        if let Some(dir) = opt("--download") {
                            let to = PathBuf::from(dir).join(&e.file);
                            let sha = api.download(&format!("/files/{}", e.file), None, &to, &mut |_, _| {}).unwrap_or_else(|err| fail(&err));
                            let size = std::fs::metadata(&to).map(|m| m.len()).unwrap_or(0);
                            let ok = sc64_online::api::hex(&sha) == e.sha256 && size == e.bytes;
                            say(&format!("{}: downloaded {} bytes, SHA-256 {}", kind, size, if ok { "matches" } else { "DIFFERS" }));
                        }
                    }
                }
            }
        }
        cmd @ ("host" | "join") => {
            let token = need("--token");
            if game.is_empty() {
                fail("the game program goes after --");
            }
            let (joined, role) = if cmd == "host" {
                let map = need("--map");
                let title = opt("--title").unwrap_or_default();
                let body = json!({"name": title, "map": map, "locked": has("--locked"), "max_players": opt("--max").and_then(|m| m.parse::<u32>().ok()).unwrap_or(8), "version": "sc64-online"});
                let v = api.call("POST", "/api/v1/lobbies", Some(&token), Some(&body)).unwrap_or_else(|e| fail(&e));
                let code = v["lobby"]["code"].as_str().unwrap_or("").to_string();
                say(&format!("hosting lobby {} ({}), code {}", v["lobby"]["id"], if has("--locked") { "locked" } else { "open" }, code));
                if let Some(f) = opt("--code-out") {
                    std::fs::write(&f, &code).unwrap_or_else(|e| fail(&format!("{}: {}", f, e)));
                }
                let game_name = v["lobby"]["name"].as_str().unwrap_or("Online game").to_string();
                (v, Role::Host { map, game_name })
            } else {
                let body = match (opt("--code"), opt("--id")) {
                    (Some(c), _) => json!({"code": c}),
                    (None, Some(i)) => json!({"id": i.parse::<u64>().unwrap_or_else(|_| fail("--id wants a number"))}),
                    _ => fail("--code or --id is needed"),
                };
                let v = api.call("POST", "/api/v1/lobbies/join", Some(&token), Some(&body)).unwrap_or_else(|e| fail(&e));
                say(&format!("joined lobby {} of {}", v["lobby"]["id"], v["lobby"]["host"].as_str().unwrap_or("?")));
                (v, Role::Join)
            };
            let plan = Plan { exe: PathBuf::from(&game[0]), args: game[1..].to_vec(), cwd: opt("--cwd").map(PathBuf::from), replays: opt("--replays").map(PathBuf::from), tail: Vec::new() };
            let out = session::run(&api, &token, role, &joined, &plan, Arc::new(AtomicBool::new(false)), &say).unwrap_or_else(|e| fail(&e));
            say(&format!("done: launched {}, replay {}, the game's exit code {}", out.launched, out.replay_id.map(|i| i.to_string()).unwrap_or_else(|| "none".into()),
                out.exit_code.map(|c| c.to_string()).unwrap_or_else(|| "?".into())));
        }
        cmd @ ("host2" | "join2") => {
            let token = need("--token");
            if game.is_empty() {
                fail("the game program goes after --");
            }
            let version = opt("--version").unwrap_or_else(|| "sc64-online".into());
            let many = |name: &str| args.windows(2).filter(|w| w[0] == name).map(|w| w[1].clone()).collect::<Vec<_>>();
            let plan = Plan { exe: PathBuf::from(&game[0]), args: game[1..].to_vec(), cwd: opt("--cwd").map(PathBuf::from), replays: opt("--replays").map(PathBuf::from), tail: Vec::new() };
            // (task F: --resume FILE hosts that saved online game again, from its seats beside it; a joiner fetches it)
            let resume_file = opt("--resume");
            let (answer, role) = if cmd == "host2" && resume_file.is_some() {
                let file = resume_file.clone().unwrap();
                let side: Value = std::fs::read_to_string(format!("{}.sc64.json", file)).ok().and_then(|t| serde_json::from_str(&t).ok())
                    .unwrap_or_else(|| fail("the save has no seats beside it (.sc64.json)"));
                let bytes = std::fs::read(&file).unwrap_or_else(|e| fail(&e.to_string()));
                let sha = sc64_online::api::hex(&<sha2::Sha256 as sha2::Digest>::digest(&bytes));
                let mut resume = side.clone();
                resume["sha256"] = json!(sha);
                resume["bytes"] = json!(bytes.len());
                let body = json!({"name": opt("--title").unwrap_or_default(), "map": side["map"], "locked": has("--locked"), "version": version, "mode": 2, "resume": resume});
                let v = api.call("POST", "/api/v1/lobbies", Some(&token), Some(&body)).unwrap_or_else(|e| fail(&e));
                let id = v["lobby"]["id"].as_u64().unwrap_or(0);
                api.post_bytes(&format!("/api/v1/lobbies/{}/save", id), &token, &bytes).unwrap_or_else(|e| fail(&format!("the save to the server: {}", e)));
                let code = v["lobby"]["code"].as_str().unwrap_or("").to_string();
                say(&format!("hosting lobby {} to resume {} ({} bytes), code {}", id, file, bytes.len(), code));
                if let Some(f) = opt("--code-out") {
                    std::fs::write(&f, &code).unwrap_or_else(|e| fail(&format!("{}: {}", f, e)));
                }
                (v, true)
            } else if cmd == "host2" {
                let map = need("--map");
                let spots: u32 = opt("--spots").and_then(|n| n.parse().ok()).unwrap_or(2);
                // (the host's Skirmish: the host in start 1, the AIs asked for after, the rest open)
                let mut slots = vec![json!({"kind": "human", "faction": 1, "team": 0})];
                for ai in many("--ai") {
                    slots.push(json!({"kind": "ai", "ai": ai, "faction": 2, "team": 0}));
                }
                let mut options = serde_json::Map::new();
                for kv in many("--option") {
                    if let Some((k, v)) = kv.split_once('=') {
                        options.insert(k.to_string(), json!(v));
                    }
                }
                let body = json!({"name": opt("--title").unwrap_or_default(), "map": map, "locked": has("--locked"), "max_players": spots, "version": version,
                                  "mode": 2, "setup": {"options": options, "slots": slots}, "campaign": has("--campaign"),
                                  "launcher": opt("--launcher").unwrap_or_default(), "faction": opt("--faction").and_then(|f| f.parse::<u32>().ok()).unwrap_or(1)});
                let v = api.call("POST", "/api/v1/lobbies", Some(&token), Some(&body)).unwrap_or_else(|e| fail(&e));
                let code = v["lobby"]["code"].as_str().unwrap_or("").to_string();
                say(&format!("hosting lobby {} ({}), code {}, the launcher's lobby", v["lobby"]["id"], if has("--locked") { "locked" } else { "open" }, code));
                if let Some(f) = opt("--code-out") {
                    std::fs::write(&f, &code).unwrap_or_else(|e| fail(&format!("{}: {}", f, e)));
                }
                (v, true)
            } else {
                let mut body = match (opt("--code"), opt("--id")) {
                    (Some(c), _) => json!({"code": c}),
                    (None, Some(i)) => json!({"id": i.parse::<u64>().unwrap_or_else(|_| fail("--id wants a number"))}),
                    _ => fail("--code or --id is needed"),
                };
                body["client"] = json!(2);
                body["version"] = json!(version);
                body["launcher"] = json!(opt("--launcher").unwrap_or_default());
                body["faction"] = json!(opt("--faction").and_then(|f| f.parse::<u32>().ok()).unwrap_or(3));
                let v = api.call("POST", "/api/v1/lobbies/join", Some(&token), Some(&body)).unwrap_or_else(|e| fail(&e));
                say(&format!("joined lobby {} of {}", v["lobby"]["id"], v["lobby"]["host"].as_str().unwrap_or("?")));
                (v, false)
            };
            let id = answer["lobby"]["id"].as_u64().unwrap_or(0);
            let ticket: [u8; 16] = sc64_online::api::unhex(answer["ticket"].as_str().unwrap_or("")).and_then(|t| t.try_into().ok()).unwrap_or_else(|| fail("no relay ticket"));
            let me = answer["you"].clone();
            let mut after = answer["lobby"]["seq"].as_u64().unwrap_or(0);
            // (TODO 300: --launcher <version> says this member's launcher version, as the launcher does; the host's --cheats
            // switches them on in the lobby made, as its page does)
            if let Some(v) = opt("--launcher") {
                api.call("POST", &format!("/api/v1/lobbies/{}/me", id), Some(&token), Some(&json!({"stats": {"launcher": v}}))).unwrap_or_else(|e| fail(&e));
            }
            if role && has("--cheats") {
                let v = api.call("POST", &format!("/api/v1/lobbies/{}/setup", id), Some(&token), Some(&json!({"options": {"CheatsEnabled": "true"}}))).unwrap_or_else(|e| fail(&e));
                say(&format!("cheats: {}", v["lobby"]["cheats"]));
            }
            if !role {
                api.call("POST", &format!("/api/v1/lobbies/{}/me", id), Some(&token), Some(&json!({"ready": true}))).unwrap_or_else(|e| fail(&e));
                say("Ready");
            }
            let players: usize = opt("--players").and_then(|n| n.parse().ok()).unwrap_or(2);
            let deadline = Instant::now() + Duration::from_secs(240);
            // each start the host launches (a cancelled one: everyone Ready again, launched again, up to 3 times)
            let mut tries = 0;
            loop {
                let lobby = loop {
                    if Instant::now() > deadline {
                        fail("the lobby didn't launch in time");
                    }
                    let (evs, lobby, closed) = events(&api, &token, id, after, 5);
                    if closed {
                        fail("the lobby closed");
                    }
                    let mut go = false;
                    for e in &evs {
                        after = after.max(e["seq"].as_u64().unwrap_or(after));
                        let who = e["user"]["name"].as_str().unwrap_or("");
                        match e["kind"].as_str().unwrap_or("") {
                            "launch" => go = true,
                            "cancelled" => say(&format!("the start was called off: {}", e["text"].as_str().unwrap_or(""))),
                            "chat" => say(&format!("chat {}: {}", who, e["text"].as_str().unwrap_or(""))),
                            k @ ("joined" | "left" | "ready" | "unready") => say(&format!("{} {}", who, k)),
                            _ => {}
                        }
                    }
                    if go || lobby["starting"].as_bool() == Some(true) {
                        break lobby;
                    }
                    if !role && evs.iter().any(|e| e["kind"] == "cancelled") {
                        let _ = api.call("POST", &format!("/api/v1/lobbies/{}/me", id), Some(&token), Some(&json!({"ready": true})));
                    }
                    if role {
                        let members = lobby["members"].as_array().cloned().unwrap_or_default();
                        if members.len() >= players && members.iter().all(|m| m["ready"].as_bool() == Some(true)) {
                            let rev = lobby["setup"]["rev"].as_u64().unwrap_or(0);
                            match api.call("POST", &format!("/api/v1/lobbies/{}/launch", id), Some(&token), Some(&json!({"rev": rev}))) {
                                Ok(_) => say(&format!("launched with {} members", members.len())),
                                Err(e) => say(&format!("not launched yet: {}", e)),
                            }
                        }
                    }
                };
                // (a resumed game: its seats only; the host's own save, a joiner's fetched)
                let mut extras = session::DirectExtras { build: version.clone(), ..Default::default() };
                if lobby["setup"]["resume"].is_object() {
                    let my = me["id"].as_i64();
                    if !lobby["setup"]["slots"].as_array().map_or(false, |l| l.iter().any(|x| x["user"].as_i64() == my)) {
                        say("no seat of ours in the resumed game: watching only");
                        break;
                    }
                    let path = if role { resume_file.clone().unwrap() } else { need("--save-to") };
                    if !role {
                        let id = lobby["id"].as_u64().unwrap_or(0);
                        api.download(&format!("/api/v1/lobbies/{}/save", id), Some(&token), std::path::Path::new(&path), &mut |_, _| {}).unwrap_or_else(|e| fail(&format!("the save: {}", e)));
                        say(&format!("fetched the saved game to {}", path));
                    }
                    let sha = sc64_online::api::hex(&<sha2::Sha256 as sha2::Digest>::digest(&std::fs::read(&path).unwrap_or_default()));
                    extras.resume = Some((path, sha));
                }
                let direct = if role && extras.resume.is_some() {
                    let text = session::resume_session(&lobby, &extras.resume.as_ref().unwrap().0);
                    if let Some(f) = opt("--session-out") {
                        let _ = std::fs::write(&f, &text);
                    }
                    DirectRole::Host { session: text, map: lobby["setup"]["map"].as_str().unwrap_or("").to_string(), game_name: lobby["name"].as_str().unwrap_or("Online game").to_string() }
                } else if role {
                    let defaults_text = std::fs::read_to_string(need("--defaults")).unwrap_or_else(|e| fail(&e.to_string()));
                    let json_part = defaults_text.find('{').and_then(|a| defaults_text.rfind('}').map(|b| &defaults_text[a..=b])).unwrap_or("{}");
                    let defaults: Value = serde_json::from_str(json_part).unwrap_or_else(|e| fail(&format!("the defaults: {}", e)));
                    // (TODO 265: --page-session FILE: the session made by the launcher's own page: this lobby goes to FILE, and what a
                    // test makes of it with ui/api.js comes back as FILE.lua)
                    let text = match opt("--page-session") {
                        None => test_session(&lobby, &defaults),
                        Some(f) => {
                            let back = format!("{}.lua", f);
                            std::fs::write(&f, lobby.to_string()).unwrap_or_else(|e| fail(&format!("{}: {}", f, e)));
                            let until = Instant::now() + Duration::from_secs(60);
                            loop {
                                match std::fs::read_to_string(&back) {
                                    Ok(t) if t.trim_end().ends_with('}') => break t,
                                    _ if Instant::now() > until => fail("no session came back from the page"),
                                    _ => std::thread::sleep(Duration::from_millis(100)),
                                }
                            }
                        }
                    };
                    if let Some(f) = opt("--session-out") {
                        let _ = std::fs::write(&f, &text);
                    }
                    let map = lobby["setup"]["map"].as_str().unwrap_or("").to_string();
                    DirectRole::Host { session: text, map, game_name: lobby["name"].as_str().unwrap_or("Online game").to_string() }
                } else {
                    DirectRole::Join
                };
                let out = session::run_direct(&api, &token, direct, &lobby, ticket, &me, &plan, Arc::new(AtomicBool::new(false)), &extras, &say).unwrap_or_else(|e| fail(&e));
                say(&format!("done: launched {}, replay {}, the game's exit code {}{}", out.launched, out.replay_id.map(|i| i.to_string()).unwrap_or_else(|| "none".into()),
                    out.exit_code.map(|c| c.to_string()).unwrap_or_else(|| "?".into()), out.cancelled.as_ref().map(|c| format!(", cancelled: {}", c)).unwrap_or_default()));
                tries += 1;
                if out.launched || tries >= 3 || has("--once") {
                    break;
                }
                if !role {
                    let _ = api.call("POST", &format!("/api/v1/lobbies/{}/me", id), Some(&token), Some(&json!({"ready": true})));
                }
                after = events(&api, &token, id, 0, 0).1["seq"].as_u64().unwrap_or(after);
            }
        }
        // (0.13.0) back into a battle under way that this player left: --token, --id <lobby> (or the first battle the
        // server says they may come back to), --version, --replays, then the game program after --
        "rejoin2" => {
            let token = need("--token");
            if game.is_empty() {
                fail("the game program goes after --");
            }
            let version = opt("--version").unwrap_or_else(|| "sc64-online".into());
            let plan = Plan { exe: PathBuf::from(&game[0]), args: game[1..].to_vec(), cwd: opt("--cwd").map(PathBuf::from), replays: opt("--replays").map(PathBuf::from), tail: Vec::new() };
            let id: u64 = match opt("--id") {
                Some(i) => i.parse().unwrap_or_else(|_| fail("--id wants a number")),
                None => {
                    let v = api.call("GET", "/api/v1/rejoin", Some(&token), None).unwrap_or_else(|e| fail(&e));
                    v["battles"].as_array().and_then(|l| l.first()).and_then(|b| b["id"].as_u64()).unwrap_or_else(|| fail("no battle to come back to"))
                }
            };
            let v = api.call("POST", &format!("/api/v1/lobbies/{}/rejoin", id), Some(&token), Some(&json!({"version": version, "launcher": opt("--launcher").unwrap_or_default()}))).unwrap_or_else(|e| fail(&e));
            let ticket: [u8; 16] = sc64_online::api::unhex(v["ticket"].as_str().unwrap_or("")).and_then(|t| t.try_into().ok()).unwrap_or_else(|| fail("no relay ticket"));
            let me = v["you"].clone();
            let mut lobby = v["lobby"].clone();
            lobby["game"] = v["game"].clone();
            say(&format!("rejoining the battle of lobby {} (game {})", id, v["game"].as_str().unwrap_or("?")));
            let dir = plan.replays.clone().unwrap_or_else(std::env::temp_dir);
            let _ = std::fs::create_dir_all(&dir);
            let file = dir.join(format!("rejoin-{}.SCFAReplay", v["game"].as_str().unwrap_or("game")));
            let extras = session::DirectExtras { build: version.clone(), ..Default::default() };
            let out = session::run_direct(&api, &token, DirectRole::Rejoin { file }, &lobby, ticket, &me, &plan, Arc::new(AtomicBool::new(false)), &extras, &say)
                .unwrap_or_else(|e| fail(&e));
            say(&format!("done: rejoined {}, replay {}, the game's exit code {}", out.launched, out.replay_id.map(|i| i.to_string()).unwrap_or_else(|| "none".into()),
                out.exit_code.map(|c| c.to_string()).unwrap_or_else(|| "?".into())));
        }
        _ => fail("signup | signin | lobbies | host | join | host2 | join2 | rejoin2 (see the source's head)"),
    }
}
