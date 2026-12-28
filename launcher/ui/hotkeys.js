// [keypage] (2026-12-27, launcher 0.23.13) Settings > Hotkeys: the game's keys as a list, changed while the game is closed. The game leaves the
// list in its settings file and carries out the changes at its next start (src-tauri/src/hotkeys.rs; the game's
// /moho64ui/reforged/keyfile.lua, from game ui-99 on): the presets, the build keys and the Shift twins are its business. What a change
// will do is shown here by the same three rules as the game's (hotkeys.lua Bind, Unbind): an action has one key, a key one action of its kind
// (orders, building keys, factory keys), and an order takes its Shift twin along.
window.Hotkeys = (() => {
  let H = {};
  const st = { phase: "new", data: null, edits: [], saved: "[]", q: "", capture: null, error: "" };
  const esc = (s) => String(s == null ? "" : s).replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);

  // The words this file writes in English: ru.json must have each. PATTERNS: the ones with a name or a number in them.
  const ERROR = {
    running: "The game is running. Close it first: it would write its own settings over these.",
    no_ours: "The game has not left its list of keys yet. Start it once, close it, and come back.",
    ours_bad: "The game's settings file could not be read, so nothing was changed.",
    write: "The changes could not be written. Nothing was changed.",
    too_many: "Too many changes at once. Save these, start the game, then go on.",
    bad_edit: "One of the changes is not possible any more. Discard them and try again.",
  };
  const WORDS = [
    "Hotkeys", "The game's keys, as it left them when it last ran. What you change here is put in place the next time the game starts.",
    "Open the list", "See every key of the game and change them while it is closed.", "Hotkey layout", "Search an action or a key", "Save", "Undo", "Discard all", "Change", "Clear",
    "Press the new key", "or a mouse button: the wheel's, 4 or 5", "Middle mouse", "Mouse 4", "Mouse 5", "Esc: cancel", "Use this key", "Cancel", "No key", "No action has that name or key.", "This layout's own keys", "Look again", "Looking...",
    "Saved. The game uses the new keys from its next start.", "Changes not saved", "Waiting for the game's next start", "Back to Settings",
    "Its keys show here after the game has started with it once.", "The game's settings file has a copy beside it, as it was before: Game.prefs.before-hotkeys.",
    "All your changes to this layout's keys will be gone after the next start.", "This list comes from the game, version ui-99 or newer.",
    ...Object.values(ERROR),
  ];
  const PATTERNS = ["{k} gives \"{a}\" now. It will give this instead.", "{k} builds \"{a}\" while the selection can; this is what it gives otherwise.", "{k} gives \"{a}\" too: it still does whenever the selection can't build this.", "{#n} actions", "Changed to {a}"];

  // Windows key codes (a key event's keyCode) -> the game's names of the keys (its /lua/keymap/keyNames.lua, read in a game run
  // 2026-12-27); a letter or a digit is itself. Not here: Esc (it cancels), the modifiers alone, the Windows keys.
  const CODES = { 8: "Backspace", 9: "Tab", 12: "Clear", 13: "Enter", 19: "Pause", 20: "CapsLock", 32: "Space", 33: "PageUp", 34: "PageDown", 35: "End", 36: "Home",
    37: "LeftArrow", 38: "UpArrow", 39: "RightArrow", 40: "DownArrow", 45: "Insert", 46: "Delete", 106: "NumStar", 107: "NumPlus", 109: "NumMinus", 110: "NumPeriod", 111: "NumSlash",
    145: "ScrollLock", 186: "Semicolon", 187: "Equals", 188: "Comma", 189: "Minus", 190: "Period", 191: "Slash", 192: "Tilde", 219: "LeftBracket", 220: "Backslash", 221: "RightBracket", 222: "Quote" };
  // (TODO 220) a mouse event's button -> the game's name (XButton1 and 2: from game ui-105 on). Not the left and the right one.
  const MOUSE = { 1: "MiddleMouse", 3: "XButton1", 4: "XButton2" };
  const SHOW = { MiddleMouse: "Middle mouse", XButton1: "Mouse 4", XButton2: "Mouse 5", Semicolon: ";", Equals: "=", Comma: ",", Minus: "-", Period: ".", Slash: "/", Tilde: "~", LeftBracket: "[", Backslash: "\\", RightBracket: "]", Quote: "'",
    LeftArrow: "←", RightArrow: "→", UpArrow: "↑", DownArrow: "↓", NumStar: "Num *", NumPlus: "Num +", NumMinus: "Num -", NumPeriod: "Num .", NumSlash: "Num /", PageUp: "Page Up", PageDown: "Page Down" };
  const nameOf = (code) => code >= 65 && code <= 90 || code >= 48 && code <= 57 ? String.fromCharCode(code) : code >= 96 && code <= 105 ? `Num${code - 96}` : code >= 112 && code <= 135 ? `F${code - 111}` : CODES[code] || null;
  // the key an event names, as the game writes it ("Ctrl-Shift-Alt-K"); null for a modifier alone or a key the game has no name for
  function keyOf(e) {
    const n = e.type === "mousedown" ? MOUSE[e.button] : nameOf(e.keyCode);
    return n ? `${e.ctrlKey ? "Ctrl-" : ""}${e.shiftKey ? "Shift-" : ""}${e.altKey ? "Alt-" : ""}${n}` : null;
  }
  const show = (key) => { const p = String(key).split("-"); const n = p.pop(); return [...p, SHOW[n] || (/^Num\d$/.test(n) ? `Num ${n.slice(3)}` : n)].join(" + "); };

  const hasShift = (k) => k.includes("Shift-");
  const shiftOf = (k) => (hasShift(k) ? k : k.startsWith("Ctrl-") ? `Ctrl-Shift-${k.slice(5)}` : `Shift-${k}`);

  // The list with the changes made to it: rows { head } | { action, layer, keys, text, changed }
  function effective(list, edits) {
    const rows = list.map((r) => (r.head != null ? r : { ...r, keys: [...r.keys] }));
    const by = new Map(rows.filter((r) => r.action).map((r) => [r.action, r]));
    const twin = (a) => (a.layer === "orders" && !a.action.startsWith("shift_") ? by.get(`shift_${a.action}`) : null);
    const take = (layer, key) => rows.forEach((r) => { if (r.layer === layer && r.keys.includes(key)) { r.keys = r.keys.filter((k) => k !== key); r.changed = true; } });
    for (const e of edits) {
      const a = by.get(e.action);
      if (!a) continue;
      const t = e.op === "bind" && hasShift(e.key) ? null : twin(a);
      if (e.op === "bind") {
        take(a.layer, e.key);
        a.keys = [e.key];
        if (t) { take(a.layer, shiftOf(e.key)); t.keys = [shiftOf(e.key)]; t.changed = true; }
      } else if (e.op === "unbind") {
        a.keys = [];
        if (t) { t.keys = []; t.changed = true; }
      }
      a.changed = true;
    }
    return rows;
  }

  // What a key does now, for the player who is about to put `action` on it: [pattern, the other action's text] or null (free)
  function conflict(rows, action, key) {
    const a = rows.find((r) => r.action === action);
    if (!a) return null;
    const on = (layer) => rows.find((r) => r.layer === layer && r.action !== action && r.keys.includes(key));
    const same = on(a.layer);
    if (same) return [0, same.text];
    if (a.layer === "orders") { const f = on("build") || on("unit"); return f ? [1, f.text] : null; }
    const o = on("orders");
    return o ? [2, o.text] : null;
  }
  const conflictLine = (c, key) => PATTERNS[c[0]].replace("{k}", show(key)).replace("{a}", c[1]);

  // An order's Shift twin (the same order, queued) on its usual key says nothing of its own: its row is left out, unless it is on another key
  function untwinned(rows) {
    const by = new Map(rows.filter((r) => r.action).map((r) => [r.action, r]));
    return rows.filter((r) => {
      const a = r.action && r.action.startsWith("shift_") ? by.get(r.action.slice(6)) : null;
      if (!a) return true;
      const want = a.keys.filter((k) => !hasShift(k)).map(shiftOf);
      return !r.keys.every((k) => want.includes(k));
    });
  }

  // the rows a search keeps: name, key ("ctrl k", "ctrl+k") or the action's own name; a header stays with something under it
  const fold = (s) => String(s || "").toLowerCase().replace(/[+\-]/g, " ").replace(/\s+/g, " ").trim();
  function filter(rows, q) {
    const want = fold(q);
    const out = [];
    let head = null;
    for (const r of rows) {
      if (r.head != null) { head = r; continue; }
      if (want && ![r.text, r.action.replace(/_/g, " "), (head || {}).head, ...r.keys.map(show)].some((s) => fold(s).includes(want))) continue;
      if (head) { out.push(head); head = null; }
      out.push(r);
    }
    return out;
  }

  const dirty = () => JSON.stringify(st.edits) !== st.saved;
  const whole = () => st.edits.find((e) => e.op === "preset" || e.op === "reset");  // (a change of the whole layout: the list says nothing of it yet)

  function rowsHtml(rows) {
    let n = 0;
    const html = rows.map((r) => {
      if (r.head != null) return `<h3 class="hk-head" data-no-i18n>${esc(r.head)}</h3>`;
      n++;
      const c = st.capture && st.capture.action === r.action ? st.capture : null;
      const keys = r.keys.length ? r.keys.map((k) => `<kbd>${esc(show(k))}</kbd>`).join(" ") : `<span class="faint">No key</span>`;
      const asks = c && (c.key ? `<span class="hk-ask"><kbd>${esc(show(c.key))}</kbd> <span class="hk-warn">${esc(conflictLine(c.conflict, c.key))}</span>
          <button type="button" class="btn tiny primary" data-hk="use">Use this key</button> <button type="button" class="btn tiny ghost" data-hk="stop">Cancel</button></span>`
        : `<span class="hk-ask"><b>Press the new key</b> <span class="faint">or a mouse button: the wheel's, 4 or 5</span> <span class="faint">Esc: cancel</span></span>`);
      return `<div class="hk-row${r.changed ? " changed" : ""}${c ? " on" : ""}" data-action="${esc(r.action)}"><span class="hk-text" data-no-i18n>${esc(r.text)}</span>${asks || `<span class="hk-keys"${r.keys.length ? " data-no-i18n" : ""}>${keys}</span>
        <span class="hk-do"><button type="button" class="btn tiny" data-hk="change">Change</button><button type="button" class="btn tiny ghost" data-hk="clear" ${r.keys.length ? "" : "disabled"}>Clear</button></span>`}</div>`;
    }).join("");
    return n ? html : `<p class="faint">No action has that name or key.</p>`;
  }

  function view() {
    const back = `<button type="button" class="btn ghost" data-go="settings">Back to Settings</button>`;
    const head = `${H.pageHead("Hotkeys", "", back)}<p class="faint hk-lead">The game's keys, as it left them when it last ran. What you change here is put in place the next time the game starts.</p>`;
    const err = st.error ? `<p class="ki-err">${esc(ERROR[st.error] || ERROR.write)}</p>` : "";
    if (!st.data) return `${head}<p class="faint">Looking...</p>`;
    const again = `<button type="button" class="btn" data-hk="again">Look again</button>`;
    if (!st.data.ready) return `${head}${err || `<p class="ki-err">${esc(ERROR.no_ours)}</p>`}<p class="faint">This list comes from the game, version ui-99 or newer.</p><div class="ki-actions">${again}</div>`;
    const t = st.data.table, w = whole();
    const chosen = w && w.op === "preset" ? w.name : t.preset;
    const tip = (t.presets.find((p) => p.id === chosen) || {}).tip || "";
    const rows = w ? [] : filter(untwinned(effective(t.list, st.edits)), st.q);
    const state = dirty() ? `<span class="tag warn">Changes not saved</span>` : st.edits.length ? `<span class="tag accent">Waiting for the game's next start</span>` : "";
    return `${head}${err}
      <div class="panel hk-bar"><div class="panel-body">
        <div class="hk-top"><label class="lbl" for="hkPreset">Hotkey layout</label>
          <select id="hkPreset" data-no-i18n>${t.presets.map((p) => `<option value="${esc(p.id)}" ${p.id === chosen ? "selected" : ""}>${esc(p.name)}</option>`).join("")}</select>
          <button type="button" class="btn ghost" data-hk="reset">This layout's own keys</button>
          <span class="hk-gap"></span>${state}
          <button type="button" class="btn ghost" data-hk="undo" ${st.edits.length ? "" : "disabled"}>Undo</button>
          <button type="button" class="btn ghost" data-hk="discard" ${st.edits.length ? "" : "disabled"}>Discard all</button>
          <button type="button" class="btn primary" data-hk="save" ${dirty() ? "" : "disabled"}>Save</button></div>
        <p class="faint hk-tip" data-no-i18n>${esc(tip)}</p>
        ${w ? "" : `<input type="search" id="hkSearch" placeholder="Search an action or a key" value="${esc(st.q)}" autocomplete="off" spellcheck="false">`}
      </div></div>
      ${w ? `<p>${w.op === "reset" ? "All your changes to this layout's keys will be gone after the next start." : "Its keys show here after the game has started with it once."}</p>` : `<div class="hk-list" id="hkList">${rowsHtml(rows)}</div>`}
      <p class="faint hk-note">The game's settings file has a copy beside it, as it was before: Game.prefs.before-hotkeys.</p>`;
  }

  // the Settings page's own line to the list
  const panel = () => `<div class="panel" id="hkPanel"><div class="panel-head"><span class="panel-title">Hotkeys</span></div><div class="panel-body">
    <p class="faint ki-lead">See every key of the game and change them while it is closed.</p><button type="button" class="btn" data-go="hotkeys">Open the list</button></div></div>`;

  async function enter() {
    st.capture = null;
    const keep = st.data && dirty() ? st.edits : null;
    const r = await H.Api.hotkeysRead();
    st.data = r.ok ? r : { ready: false };
    st.error = r.ok ? (r.running ? "running" : "") : r.code || "ours_bad";
    st.saved = JSON.stringify(r.edits || []);
    st.edits = keep || r.edits || [];
    H.render();
  }

  function add(e) {
    if (whole()) st.edits = [];
    st.edits = [...st.edits, e];
    st.capture = null;
    st.error = "";
    H.render();
  }

  async function act(what, btn) {
    const row = btn && btn.closest(".hk-row");
    const action = row && row.dataset.action;
    if (what === "again") return enter();
    if (what === "change") { st.capture = { action, key: null }; return H.render(); }
    if (what === "stop") { st.capture = null; return H.render(); }
    if (what === "use" && st.capture) return add({ op: "bind", action: st.capture.action, key: st.capture.key });
    if (what === "clear") return add({ op: "unbind", action });
    if (what === "undo") { st.edits = st.edits.slice(0, -1); st.capture = null; return H.render(); }
    if (what === "discard") { st.edits = []; st.capture = null; return H.render(); }
    if (what === "reset") { st.edits = [...st.edits.filter((e) => e.op === "preset"), { op: "reset" }]; st.capture = null; return H.render(); }
    if (what === "save") {
      const r = await H.Api.hotkeysSave(st.edits);
      if (r.ok) { st.saved = JSON.stringify(st.edits); st.error = ""; H.toast("Saved. The game uses the new keys from its next start."); } else st.error = r.code || "write";
      return H.render();
    }
    return null;
  }

  // a key pressed while a row waits for one (before anything else on the page hears it)
  function pressed(e) {
    if (!st.capture || H.S.view !== "hotkeys") return;
    if (st.capture.key && (e.keyCode === 13 || e.keyCode === 9 || e.keyCode === 32) && e.target.closest && e.target.closest(".hk-ask")) return;  // (its buttons by keyboard)
    e.preventDefault();
    e.stopPropagation();
    if (e.keyCode === 27) { st.capture = null; return H.render(); }
    take(keyOf(e));
  }

  // (TODO 220) a mouse button pressed while a row waits; on this page buttons 4 and 5 never go back or forward, the wheel's never scrolls
  function mouse(e) {
    if (H.S.view !== "hotkeys" || !MOUSE[e.button]) return;
    e.preventDefault();
    e.stopPropagation();
    if (e.type === "mousedown" && st.capture) take(keyOf(e));
  }

  function take(key) {
    if (!key) return;
    const c = conflict(effective(st.data.table.list, st.edits), st.capture.action, key);
    if (!c) return add({ op: "bind", action: st.capture.action, key });
    st.capture = { action: st.capture.action, key, conflict: c };
    H.render();
  }

  function init(h) {
    H = h;
    document.addEventListener("keydown", pressed, true);
    for (const t of ["mousedown", "mouseup", "auxclick"]) document.addEventListener(t, mouse, true);
    document.addEventListener("click", (e) => { const b = e.target.closest && e.target.closest("[data-hk]"); if (b && !b.disabled) act(b.dataset.hk, b); });
    document.addEventListener("input", (e) => { if (e.target.id === "hkSearch") { st.q = e.target.value; st.capture = null; H.render(); } });
    document.addEventListener("change", (e) => {
      if (e.target.id !== "hkPreset") return;
      const id = e.target.value;
      st.edits = id === st.data.table.preset ? [] : [{ op: "preset", name: id }];
      st.capture = null;
      H.render();
    });
  }
  return { init, view, enter, panel, state: st, effective, untwinned, conflict, filter, keyOf, show, WORDS, PATTERNS, ERROR };
})();
