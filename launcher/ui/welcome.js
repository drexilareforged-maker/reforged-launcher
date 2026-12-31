// The card at the launcher's first start (TODO 313, a player's wish): language, the settings of another client, how the game's window
// opens, two sentences on maps and mods. Each part only shows what the launcher has elsewhere (Settings), in one place.
// Loaded before every script that keeps something on this PC (i18n.js writes sc64.lang), so what is there now is from an earlier start.
//   Shown once. "Later", Escape or the launcher closed with the card open: once more at the next start, then never.
//   Not for a player who has used the launcher before this version: a choice of theirs kept in this PC's launcher storage, a log or a
//   replay of a game started here, the game's own profile (it has one from its first start on), an account, a chosen game folder. One who
//   only opened the launcher and closed it again left none of these, and gets the card.
//   Kept: sc64.welcome { shown: how many times it came by itself, done: true once it is not to come again }.
window.Welcome = (() => {
  const KEY = "sc64.welcome", ID = "welcomeDialog";
  const read = () => { try { const v = JSON.parse(localStorage.getItem(KEY)); return v && typeof v === "object" ? v : null; } catch { return null; } };
  const keep = (v) => { try { localStorage.setItem(KEY, JSON.stringify(v)); } catch { /* private mode */ } };
  const keptBefore = (() => { try { return Object.keys(localStorage).some((k) => k.startsWith("sc64.") && k !== KEY); } catch { return true; } })();  // (no storage: it could not be remembered, so it never comes)
  let H = null;            // app.js's: { S, Api, sizes, setDisplay, toImport }
  const OURS = /^fa-remaster-fork/;  // (the engines started here, LOUD mode's among them; the original game's replays are no sign)
  let last = true;         // no "Later" on this showing
  let other = null;        // the other client's file: null while it is looked for, else { state: found | first | none | bad, code }
  let away = false;        // gone to Settings for the import: the card comes back after it

  const dialog = () => document.getElementById(ID);
  const isOpen = () => { const d = dialog(); return !!(d && d.open); };

  // The file where the other client keeps it, as Settings' own "Look at the other client's file" reads it: no search
  async function look() {
    if (!H.Api.keyImportPreview) return;
    other = null;
    const r = await H.Api.keyImportPreview(null).catch(() => ({ ok: false, code: "no_file" }));
    // (no settings file of this game yet: the game takes the other's profiles over itself at its first start, and an import has nothing to write to)
    other = r && r.ok ? { state: r.ready === false ? "first" : "found" } : { state: !r || r.code === "no_file" ? "none" : "bad", code: r && r.code };
    drawImport();
  }
  function importHtml() {
    if (!other) return `<p class="wc-note">Looking...</p>`;
    if (other.state === "first") return `<p class="wc-note"><b class="wc-found">Found.</b> <span>The game takes your profile, options and keys over by itself when it starts for the first time. There is nothing to do here.</span></p>`;
    if (other.state === "found") return `<p class="wc-note"><b class="wc-found">Found.</b> <span>You see what comes over before anything is changed.</span></p>
      <button type="button" class="btn" data-wc="import">Take over my settings and keys</button>`;
    return `<p class="wc-note">${other.state === "bad" ? KeyImport.esc(KeyImport.ERROR[other.code] || KeyImport.ERROR.unread) : "No settings file of another client was found in its usual place. If you have one elsewhere, start the game once, then choose the file in Settings."}</p>
      <button type="button" class="btn ghost" data-wc="import">Take over my settings and keys</button>`;
  }
  function displayHtml() {
    const { S, sizes } = H;
    return `<div class="row"><div class="seg">${[["window", "Window", !S.fullscreen], ["full", "Full screen", S.fullscreen]].map(([k, n, on]) => `<button type="button" data-wc="${k}" class="${on ? "on" : ""}" aria-pressed="${!!on}">${n}</button>`).join("")}</div>
      <select id="wcSize" aria-label="Resolution" ${S.fullscreen ? "disabled" : ""}>${sizes.map((s) => `<option ${s === S.size ? "selected" : ""}>${s}</option>`).join("")}</select></div>
      <p class="wc-note">Games started from the launcher open this way. Full screen uses your screen's own resolution.</p>`;
  }
  const part = (id, title, html) => `<section class="wc-part" id="${id}"><h3 class="lbl">${title}</h3><div class="wc-in">${html}</div></section>`;
  function html() {
    const lang = window.I18N ? window.I18N.lang : "en";
    return `<form method="dialog" class="dlg wc">
      <h2 id="welcomeTitle" tabindex="-1" autofocus>Before your first game</h2>
      <div class="wc-body">
        ${part("wcLang", "Language", `<div class="seg" data-no-i18n>${[["en", "English"], ["ru", "Русский"]].map(([k, n]) => `<button type="button" data-setlang="${k}" lang="${k}" class="${lang === k ? "on" : ""}">${n}</button>`).join("")}</div>
          <p class="wc-note">The launcher's words. The game keeps its own language.</p>`)}
        ${H.Api.keyImportPreview ? part("wcImport", "Settings from another client", importHtml()) : ""}
        ${part("wcScreen", "The game's screen", displayHtml())}
        ${part("wcVault", "Maps and mods", `<p>When a lobby uses a map or mod you don't have, the launcher gets it from Reforged's own vault. One that is only in your own folder is not sent to the other players: share it in the vault first, where an admin approves it.</p>`)}
      </div>
      <div class="dlg-actions wc-foot"><span class="wc-note">You can change all of this later in Settings.</span>
        ${last ? "" : `<button type="button" class="btn ghost" data-wc="later" title="It comes once more, at the next start">Later</button>`}
        <button type="button" class="btn primary" data-wc="done">Done</button></div></form>`;
  }
  // (one part drawn anew: the others keep their focus)
  function drawPart(id, inner) { const e = document.querySelector(`#${id} .wc-in`); if (e) e.innerHTML = inner; }
  const drawImport = () => { if (window.Press && Press.hold(drawImport)) return; drawPart("wcImport", importHtml()); };

  function show() {
    let d = dialog();
    if (!d) {
      d = document.createElement("dialog");
      d.id = ID;
      d.setAttribute("aria-labelledby", "welcomeTitle");
      d.addEventListener("click", onClick);
      d.addEventListener("change", (e) => { if (e.target.id === "wcSize") H.setDisplay({ size: e.target.value }); });
      document.body.appendChild(d);
    }
    d.innerHTML = html();
    if (!d.open) d.showModal();
    d.querySelector(".wc-body").scrollTop = 0;
  }
  function onClick(e) {
    const t = e.target.closest("[data-wc]");
    if (!t) return;
    const what = t.dataset.wc;
    if (what === "window" || what === "full") {
      H.setDisplay({ fullscreen: what === "full" });
      drawPart("wcScreen", displayHtml());
      const b = dialog().querySelector(`[data-wc="${what}"]`);
      if (b) b.focus();
      return;
    }
    if (what === "done") keep(Object.assign(read() || { shown: 0 }, { done: true }));
    if (what === "import") away = true;
    dialog().close();
    if (what === "import") H.toImport(!!other && other.state === "found");
  }

  // Whether it comes at this start; the player's earlier use is noted, so it is asked once
  async function due() {
    const st = read();
    if (st) return !st.done && (st.shown || 0) < 2;
    const { S, Api } = H;
    const profile = Api.gameProfile ? await Api.gameProfile().catch(() => null) : null;
    const used = keptBefore || [S.logs, S.replays].some((l) => (l || []).some((x) => OURS.test(x.engine || ""))) || !!(profile && profile.name) || !!(S.online && S.online.user) || !!(S.install && S.install.setDir);
    if (used) keep({ shown: 0, done: true });
    return !used;
  }
  // At the start: after the windows that say what is wrong (no game found), and never over a lobby or a game being played
  async function atStart() {
    if (H.Api.isPreview || !(await due())) return;
    const busy = () => document.querySelector("dialog[open]") || (H.S.online && (H.S.online.member || H.S.online.running));
    const come = () => {
      if (busy()) return setTimeout(come, 700);
      const n = ((read() || {}).shown || 0) + 1;
      keep({ shown: n, done: false });
      last = n > 1;
      show();
      look();
    };
    come();
  }
  // Settings' "Show the first-start card again"
  function again() {
    last = true;
    show();
    look();
  }
  // The import in Settings is over (imported, or left): back to the card it was opened from
  function back() {
    if (!away) return;
    away = false;
    show();
    look();
  }
  const init = (h) => { H = h; };
  return { init, atStart, again, back, isOpen, leave: () => { away = false; } };
})();
