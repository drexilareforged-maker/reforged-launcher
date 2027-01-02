// The graphics pack (launcher 0.24.0, game build ui-116 and later): an optional download, one pack for each faction. The program
// side is src-tauri/src/unitpacks.rs: it downloads by itself, also after a restart; this file shows how it stands and asks for things.
//   home()   the card on the Home page: the offer until "Not now" or a download, then its progress
//   panel()  Settings: each faction's state, Download, Pause, Remove, and whether the game uses it
// The sizes stand there before anything is downloaded; no picture of what is in it.
// app.js draws both inside its pages and gives the hooks once (UnitModels.init); here only their own part is drawn anew, once a second
// while something is under way. Words: lang/ru.json.
window.UnitModels = (() => {
  const esc = (s) => String(s == null ? "" : s).replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);
  let H = null;   // { S, Api, toast, buildNo, putHtml, plainError }
  const st = { d: null, pick: null, room: null, sure: "", busy: false, timer: 0 };
  const UNDER_WAY = ["waiting", "download", "check", "unpack"];

  const gb = (n) => (n >= 9.95e9 ? String(Math.round(n / 1e9)) : (n / 1e9).toFixed(1));
  const one = (n) => (n / 1e9).toFixed(1);
  const packs = () => (st.d && st.d.packs) || [];
  const offered = () => !!st.d && packs().length > 0 && H.buildNo() >= st.d.fromBuild;
  const active = () => packs().some((p) => UNDER_WAY.includes(p.state));
  const missing = () => packs().filter((p) => p.state === "none" || p.state === "broken");
  const sum = (l, k) => l.reduce((n, p) => n + p[k], 0);
  const sizes = (l) => `${gb(sum(l, "bytes"))} GB download, ${gb(sum(l, "installed"))} GB on your disk`;
  const btn = (act, text, cls, id, off) => `<button type="button" class="btn ${cls || ""}" id="umd-${act}${id ? "-" + id : ""}" data-umd="${act}" ${id ? `data-id="${id}"` : ""} ${off || st.busy ? "disabled" : ""}>${text}</button>`;

  // why it doesn't go on, or why it was not begun
  function wrong() {
    const e = st.room || (st.d && st.d.error);
    if (!e) return "";
    const text = e.code === "space" ? `<span>There is not enough room on drive ${esc(e.drive)}</span><br><span>${one(e.need)} GB are needed, ${one(e.free)} GB are free: ${(Math.ceil(e.missing / 1e8) / 10).toFixed(1)} GB are missing.</span>`
      : e.code === "damaged" ? `<span>The files came damaged, from every address. They were deleted.</span>`
      : `<span>The files could not be written.</span><br><span class="faint" data-no-i18n>${esc(e.text)}</span>`;
    return `<div class="umd-bad" role="alert">${text}</div>`;
  }

  // what is going on, in a line and a bar
  const PHASE = { download: "Downloading", check: "Checking", unpack: "Unpacking" };
  function progress() {
    const d = st.d, n = d.now, p = n && packs().find((x) => x.id === n.id);
    const unpack = !!p && n.phase === "unpack";
    const part = Math.min(1, unpack ? n.done / (n.total || 1) : d.done / (d.total || 1));
    const what = d.paused ? "Paused" : d.error ? "Stopped" : !p ? "Starting…" : n.note === "game" ? "Waiting until your game is over" : n.note === "net" ? "No connection. It goes on by itself." : PHASE[n.phase] || PHASE.download, named = p && n.note !== "game" && n.note !== "net" && !d.paused && !d.error;
    const speed = p && n.phase === "download" && !n.note && !d.paused && !d.error && n.speed > 0 ? ` · ${(n.speed / 1e6).toFixed(n.speed < 1e7 ? 1 : 0)} MB/s` : "";
    return `<div class="umd-now"><div class="umd-line"><span><b>${what}</b>${named ? ` <b data-no-i18n>${esc(p.name)}</b>` : ""}</span><span class="muted">${unpack ? `${Math.floor(part * 100)}%` : `${one(d.done)} of ${one(d.total)} GB${speed}`}</span></div>
      <div class="umd-bar" role="progressbar" aria-label="Graphics pack" aria-valuemin="0" aria-valuemax="100" aria-valuenow="${Math.floor(part * 100)}"><i style="width:${(part * 100).toFixed(1)}%"></i></div></div>`;
  }
  const goOn = () => (st.d.error ? btn("resume", "Try again", "primary") : st.d.paused ? btn("resume", "Continue", "primary") : btn("pause", "Pause"));

  function homeIn() {
    if (!offered()) return "";
    const box = (body) => `<div class="panel umd-card"><div class="panel-head"><span class="panel-title">Graphics pack</span><span class="tag">Optional</span></div><div class="panel-body">${body}</div></div>`;
    if (active()) return box(`${progress()}${wrong()}<div class="row umd-acts">${goOn()}<button type="button" class="btn ghost" data-go="settings">Settings</button></div>`);
    if (st.d.hidden || packs().some((p) => p.state === "ready")) return "";
    const all = packs(), picked = all.filter((p) => st.pick && st.pick.has(p.id));
    return box(`<p class="umd-text"><span>New graphics for the game.</span> <span>${sizes(all)}.</span> <span>The game works without it.</span> <span>Start a game to find out.</span></p>${st.pick
      ? `<div class="umd-pick" role="group" aria-label="Choose factions">${all.map((p) => `<label class="gen-check"><input type="checkbox" id="umd-pick-${p.id}" data-umd-pick="${p.id}" ${st.pick.has(p.id) ? "checked" : ""}> <b data-no-i18n>${esc(p.name)}</b> <span class="faint">${gb(p.bytes)} GB</span></label>`).join("")}</div>${wrong()}
        <div class="row umd-acts">${btn("picked", "Download", "primary", "", !picked.length)}${btn("unpick", "Back", "ghost")}${picked.length ? `<span class="faint">${sizes(picked)}</span>` : ""}</div>`
      : `${wrong()}<div class="row umd-acts">${btn("all", "Download all", "primary")}${btn("choose", "Choose factions")}${btn("hide", "Not now", "ghost")}</div>
        <p class="faint umd-foot">You can play while you wait: the download stops during a game and goes on after it. Later, you find it in Settings.</p>`}`);
  }

  const STATE = { waiting: ["Waiting", ""], download: ["Downloading", "accent"], check: ["Checking", "accent"], unpack: ["Unpacking", "accent"], broken: ["Files are missing", "warn"] };
  function row(p) {
    const s = STATE[p.state];
    const right = p.state === "ready" ? `<label class="gen-check umd-use"><input type="checkbox" id="umd-use-${p.id}" data-umd-use="${p.id}" ${p.on ? "checked" : ""}> <span>Use in the game</span></label>${btn("remove", st.sure === p.id ? "Really remove?" : "Remove", st.sure === p.id ? "" : "ghost", p.id)}`
      : UNDER_WAY.includes(p.state) ? `<span class="tag ${s[1]}">${s[0]}</span>${btn("remove", "Cancel", "ghost", p.id)}`
      : `${s ? `<span class="tag ${s[1]}">${s[0]}</span>` : ""}${btn("get", "Download", "", p.id)}`;
    return `<div class="dl-item umd-row"><span><b data-no-i18n>${esc(p.name)}</b><br><span class="faint" style="font-size:12.5px">${p.state === "ready" ? `${gb(p.installed)} GB on your disk` : sizes([p])}</span></span><span class="umd-right">${right}</span></div>`;
  }
  function panelIn() {
    if (!offered()) return "";
    const rest = missing();
    return `<div class="panel" id="umdPanel"><div class="panel-head"><span class="panel-title">Graphics pack</span><span class="tag">Optional</span></div><div class="panel-body">
      ${active() ? progress() + wrong() + `<div class="row umd-acts">${goOn()}</div>` : wrong()}
      ${packs().map(row).join("")}
      ${rest.length > 1 ? `<div class="row umd-acts">${btn("all", "Download all", "primary")}<span class="faint">${sizes(rest)}</span></div>` : ""}
      <p class="faint" style="font-size:12.5px; margin:10px 0 0">Used in Reforged battles, replays and the campaign from your next game on, not in Vanilla or LOUD mode. The game works without it. Every file is checked before it is used.</p></div></div>`;
  }

  function draw() {
    if (window.Press && Press.hold(draw)) return;
    for (const [id, html] of [["umdHome", homeIn], ["umdSettings", panelIn]]) { const e = document.getElementById(id); if (e) H.putHtml(e, html(), true); }
  }
  const wrap = (id, html) => `<div id="${id}" class="umd-slot">${H ? html() : ""}</div>`;

  const ready = () => packs().filter((p) => p.state === "ready").length;
  function take(d) {
    const was = active(), before = ready();
    st.d = d;
    if (active() || d.error) st.room = null;
    if (was && !active() && !d.error && ready() > before) H.toast("The graphics pack is ready. Start a game to find out.", 6000);
    clearTimeout(st.timer);
    st.timer = active() && !d.paused && !d.error ? setTimeout(load, 1000) : 0;
    draw();
  }
  async function load() {
    clearTimeout(st.timer);
    const d = await H.Api.unitPacks().catch(() => null);
    if (st.busy) return;  // (an answer from before the button just pressed: the button's own comes)
    if (d && d.ok) take(d);
    else if (active()) st.timer = setTimeout(load, 3000);
  }
  async function ask(call) {
    if (st.busy) return;
    st.busy = true;
    clearTimeout(st.timer);
    draw();
    const r = await call().catch((e) => ({ ok: false, error: String(e) }));
    st.busy = false;
    st.room = (r && r.room) || null;
    if (r && r.ok) return take(r);
    load();
    draw();
    if (r && !r.room) H.toast(/^game\|/.test(r.error || "") ? "Close the game first: it is using these files." : "That did not work: " + H.plainError(String(r.error || "").replace(/^write\|/, ""), "try again in a moment."), 6000);
  }

  function onClick(e) {
    const t = e.target.closest && e.target.closest("[data-umd]");
    if (!t || t.disabled) return;
    const act = t.dataset.umd, id = t.dataset.id, A = H.Api, sure = st.sure;
    st.sure = "";
    if (act === "all") return ask(() => A.unitPacksGet(missing().map((p) => p.id)));
    if (act === "get") return ask(() => A.unitPacksGet([id]));
    if (act === "picked") return ask(async () => { const r = await A.unitPacksGet([...st.pick]); if (r && r.ok) st.pick = null; return r; });
    if (act === "pause" || act === "resume") return ask(() => A.unitPacksPause(act === "pause"));
    if (act === "hide") return ask(() => A.unitPacksHide());
    if (act === "remove") {
      const p = packs().find((x) => x.id === id);
      if (p && p.state === "ready" && sure !== id) st.sure = id;  // (gigabytes to fetch again: asked once more, on the button itself)
      else return ask(() => A.unitPacksRemove(id));
    }
    if (act === "choose") { st.pick = new Set(packs().map((p) => p.id)); st.room = null; }
    if (act === "unpick") { st.pick = null; st.room = null; }
    draw();
  }
  function onChange(e) {
    const d = (e.target && e.target.dataset) || {}, on = e.target.checked;
    if (d.umdPick && st.pick) { if (on) st.pick.add(d.umdPick); else st.pick.delete(d.umdPick); st.room = null; draw(); }
    if (d.umdUse) ask(() => H.Api.unitPacksUse(d.umdUse, on));
  }
  function init(h) {
    H = h;
    if (!H.Api.unitPacks) return;
    document.addEventListener("click", onClick);
    document.addEventListener("change", onChange);
    load();
  }
  return { init, home: () => wrap("umdHome", homeIn), panel: () => wrap("umdSettings", panelIn), state: st };
})();
