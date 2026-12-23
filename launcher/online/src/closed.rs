// (fix-online3, TODO 70, 2026-12-23) Why a player's game closed before the battle began. Until 0.23.7 the others were told
// only "<name>'s game closed before the battle.", and the server kept only "game closed": seven starts of one day ended so
// and nobody could say whether a game had crashed, had been stopped by an antivirus or had just been closed. The launcher
// that sees its own game end now reads the exit code and the last lines of that game's log and says which it was:
//   to the players: the same sentence as before (server 0.9.0 and launcher 0.23.7 know it), then one short sentence more;
//   to the server: a word for the reason, one for how far the game had come, and the exit code. No name, no path, no text of
//   the log: a server that doesn't know these fields (0.9.0) leaves them out.
use std::path::Path;

/// How a game's run ended
#[derive(Clone, Debug, PartialEq)]
pub struct Closed {
    /// window | menu | crash | card | menus | map | blocked | hung | killed | error | unknown
    pub reason: &'static str,
    /// how far it had come: start (no menu yet) | check (the version check) | connect (to the others) | ready (waiting for the
    /// battle) | launch (the battle was starting) | ? (no log)
    pub stage: &'static str,
    pub exit: Option<i32>,
}

/// The last part of a text file, at most `most` bytes (the log of a game that has ended: its end is what counts)
fn tail(path: &Path, most: u64) -> Option<String> {
    use std::io::{Read, Seek, SeekFrom};
    let mut f = std::fs::File::open(path).ok()?;
    let len = f.metadata().ok()?.len();
    f.seek(SeekFrom::Start(len.saturating_sub(most))).ok()?;
    let mut b = Vec::new();
    f.take(most).read_to_end(&mut b).ok()?;
    Some(String::from_utf8_lossy(&b).into_owned())
}

/// The log a game writes: the word after "--log" in its arguments
pub fn log_of(args: &[String]) -> Option<&str> {
    args.iter().position(|a| a == "--log").and_then(|i| args.get(i + 1)).map(String::as_str)
}

pub fn of_run(args: &[String], exit: Option<i32>) -> Closed {
    let log = log_of(args).and_then(|p| tail(Path::new(p), 256 * 1024));
    judge(exit, log.as_deref())
}

fn stage_of(log: &str) -> &'static str {
    // (the game's own lines, sc64_direct.lua's Status; the last one says where it stood)
    const MARK: &str = "SupCom 64 online: ";
    let mut stage = if log.contains("asks this game") || log.contains("SupCom 64: the online") { "connect" } else { "start" };
    for line in log.lines() {
        let Some(i) = line.find(MARK) else { continue };
        let said = &line[i + MARK.len()..];
        if said.starts_with("This PC's version check") {
            stage = "check";
        } else if said.starts_with("Waiting for") || said.starts_with("Connected: ") {
            stage = "ready";
        } else if said.starts_with("Connect") {
            stage = "connect";
        } else if said.starts_with("Everyone is connected") || said.starts_with("The battle starts") || said.starts_with("Catching up") {
            stage = "launch";
        }
    }
    stage
}

/// From the exit code and the log's last part (None: no log was written)
pub fn judge(exit: Option<i32>, log: Option<&str>) -> Closed {
    let text = log.unwrap_or("");
    let errors: Vec<String> = text.lines().filter(|l| l.starts_with("error:")).map(str::to_lowercase).collect();
    let error = |needles: &[&str]| errors.iter().any(|l| needles.iter().any(|n| l.contains(n)));
    let code = exit.map(|c| c as u32);
    let orderly = text.trim_end().lines().next_back().map_or(false, |l| l.contains("moho64ui: closed in order"));
    // (what the game says of itself first; then what Windows' code says; then whether it came to its end in order)
    let reason = if error(&["error: crash: "]) || matches!(code, Some(0xC0000005 | 0xC00000FD | 0xC0000409 | 0xC000001D | 0xC0000374 | 0xC0000094)) {
        "crash"
    } else if exit == Some(4) {
        "menus"
    } else if error(&["cannot load map", "scmap"]) {
        "map"
    } else if error(&["d3d12createdevice failed", "0x887a0004", "feature level"]) {
        "card"
    } else if matches!(code, Some(0xC0000135 | 0xC000007B | 0xC0000139 | 0xC0000022 | 0xC0000142 | 0xC000012F)) {
        "blocked"
    } else if matches!(code, Some(0xCFFFFFFF)) {
        "hung"
    } else if orderly && exit == Some(0) {
        if text.contains("moho64ui: ExitApplication") { "menu" } else { "window" }
    } else if orderly {
        "error"
    } else if log.map_or(true, |t| t.trim().is_empty()) {
        // (it ended before its first line)
        if exit == Some(0) || exit.is_none() { "unknown" } else { "blocked" }
    } else if exit.is_some() {
        // (the log stops in the middle and there is no crash in it: the process was ended by another program)
        "killed"
    } else {
        "unknown"
    };
    Closed { reason, stage: if log.is_some() { stage_of(text) } else { "?" }, exit }
}

impl Closed {
    /// For the players, after "<name>'s game closed before the battle.": whole sentences (ui/lang/ru.json has each)
    pub fn sentence(&self) -> String {
        let code = match self.exit {
            Some(c) if c < 0 => format!("0x{:08X}", c as u32),
            Some(c) => format!("exit code {}", c),
            None => "no exit code".into(),
        };
        match self.reason {
            "window" => "Its window was closed.".into(),
            "menu" => "It was closed from its menu.".into(),
            "crash" => format!("It crashed ({}).", code),
            "card" => "Its graphics card or driver refused Direct3D 12.".into(),
            "menus" => "It could not set up its menus (exit code 4).".into(),
            "map" => "It could not read the map.".into(),
            "blocked" => format!("Windows or an antivirus stopped it as it started ({}).", code),
            "hung" => "It stopped answering and Windows closed it.".into(),
            "killed" => format!("It was ended from outside: the Task Manager, an antivirus or Windows ({}).", code),
            "error" => format!("It ended with an error ({}).", code),
            _ => format!("Its log doesn't say why ({}).", code),
        }
    }

    /// For the server: no name and no text
    pub fn json(&self, why: &str, secs: u64) -> serde_json::Value {
        serde_json::json!({ "why": why, "reason": self.reason, "stage": self.stage, "exit": self.exit, "ran": secs })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const UP: &str = "info: moho64ui: a run that closes in order ends this log with the line 'moho64ui: closed in order'\ninfo: SupCom 64: the online battle's connection (the launcher's lobby) is made, port 5, Nine (9)\n";

    fn of(exit: Option<i32>, log: &str) -> (&'static str, &'static str) {
        let c = judge(exit, Some(log));
        (c.reason, c.stage)
    }

    #[test]
    fn how_a_game_ended() {
        let end = "info: moho64ui: closed in order\n";
        // closed by its player while it waited for another
        assert_eq!(of(Some(0), &format!("{UP}info: SupCom 64 online: Waiting for Bob to connect\n{end}")), ("window", "ready"));
        assert_eq!(of(Some(0), &format!("{UP}info: SupCom 64 online: Connecting to Bob\ninfo: moho64ui: ExitApplication\n{end}")), ("menu", "connect"));
        assert_eq!(of(Some(0), &format!("{UP}info: SupCom 64 online: This PC's version check is being made (once)\n{end}")), ("window", "check"));
        // the first line of every log names the last one: not an end in order
        assert_eq!(of(Some(1), UP), ("killed", "connect"));
        assert_eq!(of(Some(0xCFFFFFFFu32 as i32), UP), ("hung", "connect"));
        assert_eq!(of(Some(3), &format!("{UP}error: crash: access violation at 0x1\n")), ("crash", "connect"));
        assert_eq!(of(Some(0xC0000005u32 as i32), UP), ("crash", "connect"));
        assert_eq!(of(Some(1), &format!("info: a\nerror: Direct3D 12: D3D12CreateDevice failed (0x887a0004)\n{end}")), ("card", "start"));
        assert_eq!(of(Some(4), &format!("error: uimain.SetupUI FAILED\n{end}")), ("menus", "start"));
        assert_eq!(of(Some(1), &format!("{UP}{end}")), ("error", "connect"));
        assert_eq!(judge(Some(0xC0000135u32 as i32), None), Closed { reason: "blocked", stage: "?", exit: Some(0xC0000135u32 as i32) });
        assert_eq!(judge(None, None).reason, "unknown");
    }

    #[test]
    fn words_and_the_server_s_part() {
        let c = judge(Some(0xC0000005u32 as i32), Some(UP));
        assert_eq!(c.sentence(), "It crashed (0xC0000005).");
        assert_eq!(judge(Some(1), Some(UP)).sentence(), "It was ended from outside: the Task Manager, an antivirus or Windows (exit code 1).");
        let v = c.json("Bob's game closed before the battle. It crashed (0xC0000005).", 12);
        assert_eq!((v["reason"].as_str(), v["stage"].as_str(), v["exit"].as_i64(), v["ran"].as_u64()), (Some("crash"), Some("connect"), Some(0xC0000005u32 as i32 as i64), Some(12)));
        assert_eq!(log_of(&["--x".into(), "--log".into(), "C:/a b.log".into()]), Some("C:/a b.log"));
        assert_eq!(log_of(&["--log".into()]), None);
    }
}
