// Launcher 0.15.0 (requested: a Chat page with the Reforged chat open to everyone,
// private chats with anyone, friend or not, to which several people can be
// invited, and on the friends list a green or orange dot for who is online):
// the Chat page's calls to the server (server 0.7.0, its src/chat.rs: the Reforged chat, private chats, blocks) and to
// its friends list. One command for them, kept to those paths; run off the window's threads, since the chat's lines are
// waited for (up to 25 seconds a call).
use crate::online::{ok, root_of, signed_call};
use crate::{fail, App};
use serde_json::Value;

fn allowed(method: &str, path: &str) -> bool {
    (method == "GET" || method == "POST")
        && (path.starts_with("/api/v1/chat") || path == "/api/v1/friends")
        && !path.contains("..")
        && path.chars().all(|c| c.is_ascii_alphanumeric() || "/?=&_-".contains(c))
}

#[tauri::command]
pub async fn chat_call(app: tauri::State<'_, App>, method: String, path: String, body: Option<Value>) -> Result<Value, String> {
    if !allowed(&method, &path) {
        return Ok(fail("That isn't a chat call."));
    }
    let root = root_of(&app)?;
    let r = tauri::async_runtime::spawn_blocking(move || signed_call(&root, &method, &path, body.as_ref())).await.map_err(|e| e.to_string())?;
    Ok(ok(r))
}

#[cfg(test)]
mod tests {
    use super::allowed;

    #[test]
    fn chat_paths_only() {
        assert!(allowed("GET", "/api/v1/chat/events?after=12&wait=25"));
        assert!(allowed("POST", "/api/v1/chat/rooms/4/messages"));
        assert!(allowed("GET", "/api/v1/friends"));
        // (0.20.0: the two public rooms, room -1 the English one)
        assert!(allowed("GET", "/api/v1/chat?v=2"));
        assert!(allowed("GET", "/api/v1/chat/events?after=12&wait=25&ru=0&en=1"));
        assert!(allowed("POST", "/api/v1/chat/rooms/-1/messages"));
        assert!(!allowed("POST", "/api/v1/admin/ban"));
        assert!(!allowed("GET", "/api/v1/chat/../admin/reports"));
        assert!(!allowed("DELETE", "/api/v1/chat/rooms/4"));
        assert!(!allowed("GET", "/api/v1/chat?x=<script>"));
    }
}
