// Launcher 0.20.1 (PR-15, 2026-12-12): the page's part of Settings > "Import settings from another client" (the Rust side:
// src-tauri/src/keyimport.rs). Pure functions, no page needed: the panel's words as HTML for each state of it, the file
// the player chose read on the page (its size checked first), the sentence for each refusal. app.js keeps the state
// (S.keyImport) and wires the buttons; i18n.js puts ru.json's words in place of the English ones written here.
// The file's text goes to Rust, which reads it as data only (never runs it).
window.KeyImport = (() => {
  const MAX_BYTES = 8 * 1024 * 1024;
  const esc = (s) => String(s == null ? "" : s).replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);

  // why a key was left out (keyimport.rs Skip.why), as the player reads it
  const REASON = {
    unknown: "This game has no such action",
    not_an_action: "Not an action's name",
    key_invalid: "Not a key's name",
    too_many: "Over 3,000 keys: the rest are not read",
  };
  // a refusal (keyimport.rs: the `code` of an answer that is not ok)
  const ERROR = {
    no_file: "The other client's settings file was not found where it keeps it. Choose it yourself.",
    too_big: "This file is too big to be a settings file (the limit is 8 MB).",
    refused: "This file is refused. It is not plain settings: nothing in it was run.",
    nothing: "This file has nothing to import.",
    running: "The game is running. Close it first: it would write its own settings over the import.",
    no_ours: "Your game has no settings file yet. Start it once, then import.",
    ours_bad: "Your game's settings file could not be read, so nothing was changed.",
    unticked: "Nothing is ticked.",
    write: "The import could not be written. Nothing was changed.",
    unread: "The file could not be read.",
  };

  // The words the panel writes in English: ru.json must have each (checked by launcher/checks). `PATTERNS`: the ones with a number.
  const WORDS = [
    "Import settings from another client",
    "Brings the key bindings and a few settings of another client of the game into this one. The other file is only read: it is never run, and only key bindings and the settings listed here are taken. A copy of your own settings file is kept first.",
    "Look at the other client's file",
    "Choose a file...",
    "Key bindings",
    "Settings",
    "Import",
    "Cancel",
    "OK",
    "Profile",
    "Left out",
    "Your own key actions in that file are never imported.",
    "Not changed: a value out of range or of the wrong kind",
    "Imported. The game reads them the next time it starts.",
    "A copy of your settings file as it was:",
    "Your game has no settings file yet. Start it once, then import.",
    "Looking...",
    "Importing...",
    "Key",
    "Action",
    "Why",
    ...Object.values(REASON),
    ...Object.values(ERROR),
  ];
  const PATTERNS = [
    "{#n} to import",
    "{#n} to import, {#m} left out",
    "{#n} to import, {#m} not taken",
    "{#n} set up",
    "{#n} saved build templates come over too, added to your own",
    "{#n} more not listed",
    "{#n} of that file's other settings are not taken",
    "Left out because they could not be read: {#n} (the first at line {#m})",
  ];

  const newState = () => ({ phase: "idle", text: null, report: null, error: null, keys: true, settings: true, result: null });

  // The file the player chose, read: { text } or { code }. `file`: a File (name, size, text()).
  function fileProblem(file) {
    if (!file) return "unread";
    return file.size <= MAX_BYTES ? null : "too_big";  // (a size that is not a number is refused too)
  }
  async function readFile(file) {
    const bad = fileProblem(file);
    if (bad) return { code: bad };
    try {
      return { text: await file.text() };
    } catch (e) {
      return { code: "unread" };
    }
  }

  // an answer that is not ok -> the state's error
  const errorOf = (r) => ({ code: ERROR[r && r.code] ? r.code : "write", detail: r && r.detail ? String(r.detail) : "" });

  function errorHtml(e) {
    return `<p class="ki-err" role="alert">${esc(ERROR[e.code])}${e.detail ? ` <code data-no-i18n>${esc(e.detail)}</code>` : ""}</p>`;
  }

  function countLine(n, left, leftWord) {
    return left ? `${n} to import, ${left} ${leftWord || "left out"}` : `${n} to import`;
  }

  function previewHtml(st) {
    const r = st.report;
    const skipped = r.skipped || [];
    const refused = r.refused || [];
    const keyTotal = (r.keys || 0) + (r.debugKeys || 0);
    const setTotal = (r.settings || []).length + (r.templates || 0);
    const rows = skipped.slice(0, 40).map((s) => `<tr><td data-no-i18n>${esc(s.key)}</td><td data-no-i18n>${esc(s.action)}</td><td>${esc(REASON[s.why] || REASON.unknown)}</td></tr>`).join("");
    const settingsRows = (r.settings || []).slice(0, 60).map((s) => `<span class="tag" data-no-i18n>${esc(s.key)} = ${esc(String(s.value))}</span>`).join(" ");
    return `<dl class="kv ki-kv"><dt>Profile</dt><dd data-no-i18n>${esc(r.profile || "?")}</dd></dl>
      <div class="ki-part"><label class="ki-check"><input type="checkbox" id="kiKeys" ${st.keys ? "checked" : ""} ${keyTotal ? "" : "disabled"}> <b>Key bindings</b></label>
        <span class="faint ki-count">${esc(countLine(keyTotal, skipped.length))}</span></div>
      ${skipped.length ? `<details class="ki-more"><summary>Left out</summary><table class="slots"><thead><tr><th>Key</th><th>Action</th><th>Why</th></tr></thead><tbody>${rows}</tbody></table>
        ${skipped.length > 40 ? `<p class="faint">${esc(`${skipped.length - 40} more not listed`)}</p>` : ""}</details>` : ""}
      <div class="ki-part"><label class="ki-check"><input type="checkbox" id="kiSettings" ${st.settings ? "checked" : ""} ${setTotal ? "" : "disabled"}> <b>Settings</b></label>
        <span class="faint ki-count">${esc(countLine((r.settings || []).length, refused.length, "not taken"))}</span></div>
      ${settingsRows ? `<div class="ki-tags">${settingsRows}</div>` : ""}
      ${refused.length ? `<p class="faint ki-note">Not changed: a value out of range or of the wrong kind <span data-no-i18n>(${esc(refused.map((x) => x.key).join(", "))})</span></p>` : ""}
      ${r.templates ? `<p class="faint ki-note">${esc(`${r.templates} saved build templates come over too, added to your own`)}</p>` : ""}
      ${r.ignored ? `<p class="faint ki-note">${esc(`${r.ignored} of that file's other settings are not taken`)}</p>` : ""}
      ${r.ownActions ? `<p class="faint ki-note">Your own key actions in that file are never imported.</p>` : ""}
      ${r.unreadCount ? `<p class="faint ki-note" data-unread>${esc(`Left out because they could not be read: ${r.unreadCount} (the first at line ${(r.unread || [])[0]})`)}</p>` : ""}
      ${r.ready === false ? `<p class="ki-err">Your game has no settings file yet. Start it once, then import.</p>` : ""}
      <div class="ki-actions"><button type="button" class="btn primary" id="kiApply" ${r.ready === false || (!st.keys && !st.settings) || (!keyTotal && !setTotal) ? "disabled" : ""}>Import</button>
        <button type="button" class="btn ghost" id="kiCancel">Cancel</button></div>`;
  }

  function doneHtml(st) {
    const r = st.result || {};
    return `<p class="ki-ok">Imported. The game reads them the next time it starts.</p>
      <dl class="kv ki-kv">${r.wroteKeys ? `<dt>Key bindings</dt><dd>${esc(`${(r.keys || 0) + (r.debugKeys || 0)} set up`)}</dd>` : ""}${r.wroteSettings ? `<dt>Settings</dt><dd>${esc(`${(r.settings || []).length} set up`)}</dd>` : ""}</dl>
      <p class="faint ki-note">A copy of your settings file as it was:<br><code data-no-i18n>${esc(r.backup || "")}</code></p>
      <div class="ki-actions"><button type="button" class="btn" id="kiCancel">OK</button></div>`;
  }

  // the panel's inside
  function html(st) {
    const busy = st.phase === "busy";
    const head = `<p class="faint ki-lead">Brings the key bindings and a few settings of another client of the game into this one. The other file is only read: it is never run, and only key bindings and the settings listed here are taken. A copy of your own settings file is kept first.</p>`;
    const err = st.error ? errorHtml(st.error) : "";
    if (st.phase === "preview" && st.report) return head + err + previewHtml(st);
    if (st.phase === "done") return head + doneHtml(st);
    return `${head}${err}<div class="ki-actions"><button type="button" class="btn" id="kiDefault" ${busy ? "disabled" : ""}>Look at the other client's file</button>
      <button type="button" class="btn ghost" id="kiChoose" ${busy ? "disabled" : ""}>Choose a file...</button>
      <input type="file" id="kiFile" hidden accept=".prefs,.txt,.lua,text/plain"></div>${busy ? `<p class="faint">${st.working === "apply" ? "Importing..." : "Looking..."}</p>` : ""}`;
  }

  function panel(st) {
    return `<div class="panel" id="kiPanel"><div class="panel-head"><span class="panel-title">Import settings from another client</span></div><div class="panel-body">${html(st)}</div></div>`;
  }

  return { MAX_BYTES, fileProblem, WORDS, PATTERNS, REASON, ERROR, newState, readFile, errorOf, countLine, html, panel, esc };
})();
