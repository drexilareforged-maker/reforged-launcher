// Launcher 0.21.2 (lobby7, PR-151, 2026-12-19): the page's part of Settings > "Back up and restore my settings" (the Rust side:
// src-tauri/src/settingsbackup.rs). Pure functions, no page needed: the panel's words as HTML for each state of it, the sentence for
// each refusal. app.js keeps the state (S.sbk), reads the file the player chose (KeyImport.readFile, here with the 2 MB limit) and
// wires the buttons; i18n.js puts ru.json's words in place of the English ones written here.
// The backup is one JSON file the player chooses where to put (a Windows "Save as" window opened by the launcher). A restore reads a
// file the player chose, shows what it would replace, and writes only after the player presses Restore.
window.SettingsBackup = (() => {
  const MAX_BYTES = 2 * 1024 * 1024;
  const esc = (s) => String(s == null ? "" : s).replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);

  // a refusal (settingsbackup.rs: the `code` of an answer that is not ok)
  const ERROR = {
    too_big: "This file is too big to be a settings backup (the limit is 2 MB).",
    broken: "This file is damaged or is not a settings backup: it could not be read as one.",
    prefs: "This is a game settings file (Game.prefs), not a backup made here. Use Import settings from another client for it.",
    foreign: "This is not a Reforged settings backup.",
    newer: "This backup was made by a newer launcher. Update the launcher, then restore it.",
    nothing: "This backup has nothing in it to restore.",
    running: "The game is running. Close it first: it would write its own settings over the restore.",
    no_ours: "Your game has no settings file yet. Start it once, then restore.",
    ours_bad: "Your game's settings file could not be read, so nothing was changed.",
    unticked: "Nothing is ticked.",
    own_file: "That is one of the launcher's or the game's own files. Choose another name.",
    cancelled: "Cancelled. Nothing was saved.",
    write: "It could not be written. Nothing was changed.",
    unread: "The file could not be read.",
  };

  // The words the panel writes in English: ru.json must have each. `PATTERNS`: the ones with a number.
  const WORDS = [
    "Back up and restore my settings",
    "Saves your key bindings, the game settings that are yours (controls, camera, interface, sound) and the launcher's own settings into one file you choose, and puts them back from such a file. The file never holds your account, your password or your sign-in. Graphics and screen settings are not saved: they belong to this PC.",
    "Back up my settings...",
    "Restore settings...",
    "Saving...",
    "Looking...",
    "Restoring...",
    "Your settings were saved to:",
    "No game settings file was found, so only the launcher's settings were saved.",
    "Made",
    "Launcher",
    "Game profile in the file",
    "Key bindings",
    "Game settings",
    "Launcher settings",
    "Key",
    "Action",
    "Now",
    "In the file",
    "What changes",
    "Debug key bindings are put back too.",
    "Language",
    "Discord",
    "Muted players",
    "Mods turned on",
    "Saved setups, look, sounds and lists",
    "On",
    "Off",
    "Changed",
    "Not set",
    "Nothing is changed until you press Restore. A copy of what it replaces is kept first, beside the original.",
    "The hotkey preset and your own build keys are put back too.",
    "Only keys that this game has an action for are put back, and only values in their range. Your own key actions (console commands) are never restored.",
    "Restore",
    "Cancel",
    "OK",
    "Restored. The game reads its settings the next time it starts.",
    "A copy of your game's settings as they were:",
    "A copy of the launcher's settings as they were:",
    "The language, the muted players, the mods and the page's choices are in place now.",
    "Your game has no settings file yet. Start it once, then restore.",
    ...Object.values(ERROR),
  ];
  const PATTERNS = [
    "{#n} in the file, {#m} on this PC now",
    "{#n} new, {#m} different, {#k} only on this PC (they are removed)",
    "{#n} settings, {#m} different",
    "{#n} different",
    "{#n} entries could not be used and are left out",
    "{#n} now, {#m} in the file",
    "{#n} key bindings and {#m} game settings saved",
    "{#n} saved setups",
    "{#n} more not listed",
  ];

  const newState = () => ({ phase: "idle", report: null, text: null, error: null, keys: true, settings: true, launcher: true, result: null, saved: null });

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

  const onOff = (v) => (v ? "On" : "Off");
  const shown = (v) => (v == null ? "Not set" : v === true ? "On" : v === false ? "Off" : String(v));

  function keysBlock(k, label, id, checked, off) {
    if (!k || (!k.file && !k.now)) return "";
    const rows = [
      ...(k.changed || []).map((c) => `<tr><td data-no-i18n>${esc(c[0])}</td><td data-no-i18n>${esc(c[1])}</td><td data-no-i18n>${esc(c[2])}</td></tr>`),
      ...(k.added || []).map((c) => `<tr><td data-no-i18n>${esc(c[0])}</td><td class="faint">–</td><td data-no-i18n>${esc(c[1])}</td></tr>`),
      ...(k.removed || []).map((c) => `<tr><td data-no-i18n>${esc(c[0])}</td><td data-no-i18n>${esc(c[1])}</td><td class="faint">–</td></tr>`),
    ];
    const shownN = rows.length, total = (k.changedN || 0) + (k.addedN || 0) + (k.removedN || 0);
    return `<div class="ki-part"><label class="ki-check"><input type="checkbox" id="${id}" ${checked ? "checked" : ""} ${off ? "disabled" : ""}> <b>${label}</b></label>
        <span class="faint ki-count">${esc(`${k.file} in the file, ${k.now} on this PC now`)}</span></div>
      <p class="faint ki-note">${esc(`${k.addedN || 0} new, ${k.changedN || 0} different, ${k.removedN || 0} only on this PC (they are removed)`)}</p>
      ${shownN ? `<details class="ki-more" ${shownN <= 12 ? "open" : ""}><summary>What changes</summary><table class="slots"><thead><tr><th>Key</th><th>Now</th><th>In the file</th></tr></thead><tbody>${rows.join("")}</tbody></table>
        ${total > shownN ? `<p class="faint">${esc(`${total - shownN} more not listed`)}</p>` : ""}</details>` : ""}`;
  }

  function previewHtml(st) {
    const r = st.report;
    const g = r.game, l = r.launcher;
    const parts = [];
    parts.push(`<dl class="kv ki-kv"><dt>Made</dt><dd data-no-i18n>${esc(r.made || "?")}</dd>${r.launcherVersion ? `<dt>Launcher</dt><dd data-no-i18n>${esc(r.launcherVersion)}</dd>` : ""}${g && g.profile ? `<dt>Game profile in the file</dt><dd data-no-i18n>${esc(g.profile)}</dd>` : ""}</dl>`);
    let anyWrite = false;
    if (g) {
      const keyN = ((g.keys && g.keys.file) || 0) + ((g.debugKeys && g.debugKeys.file) || 0) + (g.layout ? 1 : 0);
      const noGame = r.ready === false || g.hasFile === false;
      const keysOn = st.keys && keyN > 0 && !noGame;
      const setOn = st.settings && g.settings.file > 0 && !noGame;
      anyWrite = anyWrite || keysOn || setOn;
      parts.push(keysBlock(g.keys, "Key bindings", "sbKeys", st.keys, keyN === 0 || noGame));
      if (g.layout) parts.push(`<p class="faint ki-note">The hotkey preset and your own build keys are put back too.</p>`);
      if (g.debugKeys && g.debugKeys.file) parts.push(`<p class="faint ki-note">Debug key bindings are put back too.</p>`);
      parts.push(`<div class="ki-part"><label class="ki-check"><input type="checkbox" id="sbSettings" ${st.settings ? "checked" : ""} ${g.settings.file === 0 || noGame ? "disabled" : ""}> <b>Game settings</b></label>
        <span class="faint ki-count">${esc(`${g.settings.file} settings, ${g.settings.changedN} different`)}</span></div>
        ${g.settings.changed.length ? `<div class="ki-tags">${g.settings.changed.map((c) => `<span class="tag" data-no-i18n>${esc(c.key)}: ${esc(shown(c.now))} → ${esc(shown(c.will))}</span>`).join(" ")}</div>` : ""}
        ${g.settings.changedN > g.settings.changed.length ? `<p class="faint ki-note">${esc(`${g.settings.changedN - g.settings.changed.length} more not listed`)}</p>` : ""}`);
      if (noGame) parts.push(`<p class="ki-err">Your game has no settings file yet. Start it once, then restore.</p>`);
    }
    if (l) {
      const rows = [];
      if (l.lang) rows.push(["Language", l.lang.now === l.lang.will ? esc(l.lang.will === "ru" ? "Русский" : "English") : `${esc(l.lang.now === "ru" ? "Русский" : "English")} → ${esc(l.lang.will === "ru" ? "Русский" : "English")}`, l.lang.now !== l.lang.will, true]);
      if (l.discord) rows.push(["Discord", l.discord.now === l.discord.will ? esc(onOff(l.discord.will)) : `${esc(onOff(l.discord.now))} → ${esc(onOff(l.discord.will))}`, l.discord.now !== l.discord.will, false]);
      if (l.muted) rows.push(["Muted players", esc(`${l.muted.now} now, ${l.muted.will} in the file`), l.muted.differs, false]);
      if (l.mods) rows.push(["Mods turned on", esc(`${l.mods.now} now, ${l.mods.will} in the file`), l.mods.differs, false]);
      const pg = l.page || { file: 0, changed: [] };
      if (pg.file) rows.push(["Saved setups, look, sounds and lists", esc(`${pg.changed.length} different`), pg.changed.length > 0, false]);
      anyWrite = anyWrite || (st.launcher && rows.length > 0);
      parts.push(`<div class="ki-part"><label class="ki-check"><input type="checkbox" id="sbLauncher" ${st.launcher ? "checked" : ""} ${rows.length ? "" : "disabled"}> <b>Launcher settings</b></label></div>
        <dl class="kv ki-kv">${rows.map(([name, val, changed, lang]) => `<dt>${name}</dt><dd ${lang ? "data-no-i18n" : ""}>${val}${changed ? ` <span class="tag accent">Changed</span>` : ""}</dd>`).join("")}</dl>`);
    }
    if (r.leftOut) parts.push(`<p class="faint ki-note">${esc(`${r.leftOut} entries could not be used and are left out`)}</p>`);
    parts.push(`<p class="faint ki-note">Only keys that this game has an action for are put back, and only values in their range. Your own key actions (console commands) are never restored.</p>`);
    parts.push(`<p class="faint ki-note">Nothing is changed until you press Restore. A copy of what it replaces is kept first, beside the original.</p>`);
    parts.push(`<div class="ki-actions"><button type="button" class="btn primary" id="sbApply" ${anyWrite ? "" : "disabled"}>Restore</button>
        <button type="button" class="btn ghost" id="sbCancel">Cancel</button></div>`);
    return parts.join("");
  }

  function doneHtml(st) {
    const r = st.result || {};
    return `<p class="ki-ok">Restored. The game reads its settings the next time it starts.</p>
      ${r.backup ? `<p class="faint ki-note">A copy of your game's settings as they were:<br><code data-no-i18n>${esc(r.backup)}</code></p>` : ""}
      ${r.launcherBackup ? `<p class="faint ki-note">A copy of the launcher's settings as they were:<br><code data-no-i18n>${esc(r.launcherBackup)}</code></p>` : ""}
      ${r.wroteLauncher ? `<p class="faint ki-note">The language, the muted players, the mods and the page's choices are in place now.</p>` : ""}
      <div class="ki-actions"><button type="button" class="btn" id="sbCancel">OK</button></div>`;
  }

  function savedHtml(st) {
    const s = st.saved;
    return `<p class="ki-ok">Your settings were saved to:</p><p class="faint ki-note"><code data-no-i18n id="sbSavedPath">${esc(s.path)}</code></p>
      <p class="faint ki-note">${s.game ? esc(`${s.keys} key bindings and ${s.options} game settings saved`) : "No game settings file was found, so only the launcher's settings were saved."}${s.presets ? " " + esc(`${s.presets} saved setups`) : ""}</p>`;
  }

  // the panel's inside
  function html(st) {
    const busy = st.phase === "busy";
    const head = `<p class="faint ki-lead">Saves your key bindings, the game settings that are yours (controls, camera, interface, sound) and the launcher's own settings into one file you choose, and puts them back from such a file. The file never holds your account, your password or your sign-in. Graphics and screen settings are not saved: they belong to this PC.</p>`;
    const err = st.error ? errorHtml(st.error) : "";
    if (st.phase === "preview" && st.report) return head + err + previewHtml(st);
    if (st.phase === "done") return head + doneHtml(st);
    return `${head}${err}${st.saved ? savedHtml(st) : ""}<div class="ki-actions"><button type="button" class="btn" id="sbBackup" ${busy ? "disabled" : ""}>Back up my settings...</button>
      <button type="button" class="btn ghost" id="sbChoose" ${busy ? "disabled" : ""}>Restore settings...</button>
      <input type="file" id="sbFile" hidden accept=".json,application/json,text/plain"></div>${busy ? `<p class="faint">${st.working === "backup" ? "Saving..." : st.working === "apply" ? "Restoring..." : "Looking..."}</p>` : ""}`;
  }

  function panel(st) {
    return `<div class="panel wide" id="sbPanel"><div class="panel-head"><span class="panel-title">Back up and restore my settings</span></div><div class="panel-body">${html(st)}</div></div>`;
  }

  return { MAX_BYTES, fileProblem, WORDS, PATTERNS, ERROR, newState, readFile, errorOf, html, panel, esc };
})();
