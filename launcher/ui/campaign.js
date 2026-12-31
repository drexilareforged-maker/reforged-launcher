// The Campaign page (r110-profile, 2026-12-30): the campaign's start buttons, the last mission played, and the boards for missions by time (today, this
// month, overall; per mission and difficulty; a sum over the campaign for who finished all six). Made as survival.js is and in its look (the rs-
// classes). The game says a mission's result in its log (ui/data/reforged/campaign_result.lua), the program finds its replay
// (src-tauri/src/campaign.rs), the server keeps the boards (server/src/campaign.rs; an older server answers "not available yet").
// A time goes to the boards when the player says so: by the button at the last mission, or every time once the switch beside it is on.
// (r110-camp, TODO 265) The page has two tabs: Single player, which is all of the above, and Co-op, a mission for two to four players (coop.js).
// app.js gives this file its hooks once (Campaign.init); i18n.js puts ru.json's words in place of the English ones written here.
window.Campaign = (() => {
  const esc = (s) => String(s == null ? "" : s).replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);
  const MISSIONS = [["X1CA_001", "Black Day"], ["X1CA_002", "Dawn"], ["X1CA_003", "Red Flag"], ["X1CA_004", "Meltdown"], ["X1CA_005", "Mind Games"], ["X1CA_006", "Overlord"]];
  const LEVELS = [[1, "Easy"], [2, "Normal"], [3, "Hard"]];
  const SPANS = [["today", "Today"], ["month", "This month"], ["all", "Overall"]];
  const KEY = "sc64.campaign.board", AUTO = "sc64.campaign.send";
  // why a mission's result is not for the boards (src-tauri/src/campaign.rs why_not)
  const WHY = {
    lost: "The mission was not won, so there is no time.",
    objectives: "Not all main objectives were done, so the time doesn't count.",
    players: "Missions played with partners don't count here.",
    cheats: "Cheats were on, so the time doesn't count.",
    mods: "Mods were on, so the time doesn't count.",
    noreplay: "The mission's replay wasn't found, so the time can't be sent.",
  };
  let H = null, tab = "single";
  try { if (localStorage.getItem("sc64.campaign.tab") === "coop") tab = "coop"; } catch { /* private mode */ }
  const st = { mission: "X1CA_001", level: 2, span: "all", board: null, error: "", unavailable: false, me: null, runs: [], running: false, waiting: 0, loading: false, sending: "", watching: 0, removing: 0, ask: 0, started: {} };
  try { const k = JSON.parse(localStorage.getItem(KEY) || "{}"); if (k.mission === "sum" || MISSIONS.some((m) => m[0] === k.mission)) st.mission = k.mission; if ([1, 2, 3].includes(k.level)) st.level = k.level; if (SPANS.some((s) => s[0] === k.span)) st.span = k.span; } catch { /* a fresh start */ }

  const T = (s) => esc(s);
  const say = (s, v) => (window.I18N ? I18N.t(s, v) : s.replace(/\{#?(\w+)\}/g, (x, k) => (v && k in v ? v[k] : x)));
  const nameOf = (m) => m === "sum" ? "Whole campaign" : (MISSIONS.find((x) => x[0] === m) || [0, m])[1];
  const levelOf = (n) => (LEVELS.find((l) => l[0] === n) || [0, "?"])[1];
  const signedIn = () => !!(H && H.S.online && H.S.online.configured && H.S.online.user);
  const configured = () => !!(H && H.S.online && H.S.online.configured);
  const own = () => (H.S.online && H.S.online.user) || "";
  const admin = () => !!(H.S.me && H.S.me.admin);
  const auto = () => { try { return localStorage.getItem(AUTO) === "1"; } catch { return false; } };
  const time = (s) => { s = Math.max(0, Math.round(s || 0)); const h = Math.floor(s / 3600), p = (n) => String(n).padStart(2, "0"); return `${h ? h + ":" + p(Math.floor((s % 3600) / 60)) : Math.floor(s / 60)}:${p(s % 60)}`; };
  const errLine = (e) => (!e || /^RF-\d{3}\|/.test(String(e)) || RF.isNet(e) ? T("The game server can't be reached. Try again in a moment.") : `<span>${esc(e)}</span>`);  // (the server's own words: ru.json has them)
  const note = (html, cls) => `<div class="rs-note ${cls || ""}">${html}</div>`;
  const draw = () => { if (H.S.view === "campaign" && tab === "single") H.render(); };

  // ---- asking ----
  let asked = 0;
  async function loadBoard() {
    if (!H.Api.campaignGet || !signedIn()) { st.board = null; st.me = null; return; }
    const n = ++asked;
    const [b, m] = await Promise.all([
      H.Api.campaignGet("board", st.mission, st.level, st.span).catch((e) => ({ ok: false, error: String(e) })),
      H.Api.campaignGet("me").catch((e) => ({ ok: false, error: String(e) })),
    ]);
    if (n !== asked) return;   // (another board was picked meanwhile)
    st.unavailable = !!(b && b.unavailable);
    st.board = b && b.ok ? b : null;
    st.error = b && b.ok ? "" : (b && b.error) || "No answer.";
    if (m && m.ok) st.me = m;
  }
  async function loadState() {
    if (!H.Api.campaignState) return 0;
    const r = await H.Api.campaignState().catch(() => null);
    if (!r || !r.ok) return 0;
    Object.assign(st, { runs: r.runs || [], running: !!r.running, waiting: r.waiting || 0 });
    return r.new || 0;
  }
  async function refresh() {
    if (!H) return;
    st.loading = true; draw();
    try { await Promise.all([loadBoard(), loadState()]); } finally { st.loading = false; }
    draw();
  }
  const sendable = (r) => r.status === "result" || (r.status === "failed" && !r.final);
  async function send(id) {
    if (st.sending || !H.Api.campaignSend) return;
    st.sending = id; draw();
    const r = await H.Api.campaignSend(id).catch((e) => ({ ok: false, error: String(e) }));
    st.sending = "";
    await loadState();
    if (r && r.ok) { H.toast(say("Your time is on the boards."), 4000); await loadBoard(); }
    draw();
  }
  // (every five seconds while a game started here has not been looked at: it may have ended)
  async function tick() {
    if (!st.waiting) return;
    if (!(await loadState())) return;
    const r = st.runs.find(sendable);
    if (r && auto() && signedIn()) for (const x of st.runs.filter(sendable).map((y) => y.id)) await send(x);
    else if (r) H.toast(say("Mission finished: {x}. Its time can go to the boards: see Campaign.", { x: say(nameOf(r.result.mission)) }), 8000);
    draw();
  }
  // app.js tells of a start of the campaign, or of a saved game (it may be a mission's)
  async function launched(log, build) {
    if (!H || !H.Api.campaignLaunched || !log) return;
    await H.Api.campaignLaunched(log, build).catch(() => {});
    st.waiting = 1;
  }
  async function watch(run) {
    if (st.watching) return;
    st.watching = run; draw();
    H.toast(say("Fetching the replay…"), 3000);
    const got = await H.Api.campaignReplayGet(run, H.S.engine).catch((e) => ({ ok: false, error: String(e) }));
    st.watching = 0; draw();
    if (!got.ok) return H.toast(H.plainError(got.error, "Not got."), 6000);
    const res = await H.Api.launch({ engine: got.engine, kind: "replay", replay: got.file, game_build: H.gameForReplay ? await H.gameForReplay(got.file) : "", fullscreen: H.S.fullscreen, size: H.S.size });
    H.toast(res.ok ? say("Opening the replay…") : H.plainError(res.error, "Could not open it."), res.ok ? 2600 : 6000);
  }
  async function remove(run) {
    if (st.ask !== run) { st.ask = run; return draw(); }   // (a second click takes it off)
    st.ask = 0;
    const r = await H.Api.campaignRemove(run).catch((e) => ({ ok: false, error: String(e) }));
    H.toast(r.ok ? say("Taken off the boards.") : H.plainError(r.error, "That didn't work."), 5000);
    await loadBoard(); draw();
  }

  // ---- drawing ----
  const seg = (id, list, on, key) => `<div class="seg" id="${id}">${list.map(([k, n]) => `<button type="button" data-camp="${key}" data-v="${k}" class="${on === k ? "on" : ""}" aria-pressed="${on === k}">${T(n)}</button>`).join("")}</div>`;
  const tags = (r) => `${r.secondary === true ? ` <span class="tag" title="${T("All side objectives were done too.")}">${T("Side objectives")}</span>` : ""}${r.loaded ? ` <span class="tag" title="${T("Played on from a save. The time counts from the mission's start all the same.")}">${T("From a save")}</span>` : ""}`;

  function startPanel() {
    const can = H.canStart();
    const b = (how, cls, text, tip) => `<button type="button" class="btn ${cls}" data-campaign="${how}" title="${T(tip)}" ${can ? "" : "disabled"}>${T(text)}</button>`;
    return `<div class="panel"><div class="panel-head"><span class="panel-title">${T("Play")}</span></div><div class="panel-body"><div class="rs-row" style="margin-top:0">
      ${b("continue", "primary", "Continue the campaign", "The operation after the last one you finished (the first, if none)")}${b("select", "", "Choose an operation", "The game's list of operations")}${b("new", "ghost", "New campaign", "The first operation's briefing")}</div>
      <p class="faint rs-small">${T("Opens the game at the operation's briefing, where you choose your faction and difficulty.")}</p></div></div>`;
  }
  function lastPanel() {
    const r = st.runs[0];
    if (!r) return st.waiting ? `<div class="panel" data-camp-last="playing"><div class="panel-head"><span class="panel-title">${T("Last mission")}</span></div><div class="panel-body">${note(T("The game is running. A finished mission shows here when the game is closed."))}</div></div>` : "";
    const res = r.result || {}, won = r.why !== "lost";
    let line = "", acts = "";
    if (r.status === "not") line = note(T(WHY[r.why] || "This mission doesn't count."), "warn");
    else if (r.status === "sent") {
      const a = r.answer || {}, place = (label, n) => `<div class="rs-place"><span class="lbl">${T(label)}</span><b data-no-i18n>${n ? "#" + esc(n) : "-"}</b></div>`;
      line = `<div class="rs-answer">${place("Today", a.rank_today)}${place("This month", a.rank_month)}${place("Overall", a.rank_all)}${a.total_all ? place("Whole campaign", a.total_all) : ""}</div>${note(T("Your time is on the boards."), "ok")}`;
    } else {
      if (r.status === "failed") line = note(`<b>${T("Could not send it:")}</b> ${errLine(r.error)}`, "bad");
      if (sendable(r)) {
        line += signedIn() ? `<p class="faint rs-small">${T("Sending shows your name, this time and the mission's replay to everyone signed in.")}</p>` : note(T("Sign in to send this time to the boards."), "warn");
        acts += signedIn() ? `<button type="button" class="btn primary tiny" data-camp="send" data-v="${esc(r.id)}" ${st.sending ? "disabled" : ""}>${T(st.sending === r.id ? "Sending…" : "Send to the boards")}</button>` : `<button type="button" class="btn tiny" data-camp="signin">${T("Sign in")}</button>`;
      }
    }
    acts += `<button type="button" class="btn tiny ghost" data-camp="forget" data-v="${esc(r.id)}">${T("Dismiss")}</button>`;
    return `<div class="panel rs-last" data-camp-last="${esc(r.status)}"><div class="panel-head"><span class="panel-title">${T("Last mission")}</span></div><div class="panel-body">
      <div class="rs-mode-head"><b>${T(nameOf(res.mission))}</b><span class="tag mag">${T(levelOf(res.difficulty))}</span>${tags(res)}</div>
      ${won ? `<div class="rs-nums"><div><span class="lbl">${T("Time")}</span><b data-no-i18n>${esc(time(res.seconds))}</b></div></div>` : ""}${line}<div class="rs-row">${acts}</div></div></div>`;
  }
  function autoRow() {
    return `<label class="rs-row camp-auto"><input type="checkbox" data-camp="auto" ${auto() ? "checked" : ""}><span>${T("Send every counted time to the boards by itself")}</span></label>`;
  }
  function bestPanel() {
    const best = (st.me && st.me.best) || [];
    const cell = (m, l) => { const b = best.find((x) => x.mission === m && x.difficulty === l); return `<td class="rs-r" data-no-i18n>${b ? `<button type="button" class="link" data-camp="open" data-v="${m}" data-l="${l}">${esc(time(b.seconds))}</button>` : "-"}</td>`; };
    return `<div class="panel"><div class="panel-head"><span class="panel-title">${T("Your best times")}</span></div><div class="panel-body">
      <table class="slots rs-board" data-camp-best><thead><tr><th>${T("Mission")}</th>${LEVELS.map((l) => `<th class="rs-r">${T(l[1])}</th>`).join("")}</tr></thead><tbody>${MISSIONS.map(([m, n]) => `<tr><td>${T(n)}</td>${LEVELS.map((l) => cell(m, l[0])).join("")}</tr>`).join("")}</tbody></table>${autoRow()}</div></div>`;
  }
  function rulesPanel() {
    return `<div class="panel"><div class="panel-head"><span class="panel-title">${T("What counts")}</span></div><div class="panel-body"><ul class="camp-rules">
      <li>${T("The game's own time, from the mission's start to its end. The game speed and pauses change nothing.")}</li>
      <li>${T("The mission is won with all main objectives done, alone, in a Reforged game, without cheats and without mods that change the game.")}</li>
      <li>${T("Saves are allowed: a loaded mission keeps its time from the start. The board says who used one.")}</li>
      <li>${T("The mission's replay goes with the time. The server compares the two and refuses what doesn't fit; an administrator can take an entry off.")}</li></ul></div></div>`;
  }
  function row(e, sum) {
    const mine = e.name === own();
    const check = e.verified ? ` <span class="tag" title="${T("The replay was played again and the time holds.")}">${T("Checked")}</span>` : ` <span class="tag faint" title="${T("The replay has not been played again yet.")}">${T("Not checked yet")}</span>`;
    const acts = sum ? "" : `${e.replay || mine ? `<button type="button" class="btn tiny" data-camp="watch" data-v="${esc(e.run)}" ${st.watching ? "disabled" : ""}>${T("Watch")}</button>` : ""}${admin() ? ` <button type="button" class="btn tiny ghost" data-camp="remove" data-v="${esc(e.run)}">${T(st.ask === e.run ? "Really?" : "Remove")}</button>` : ""}`;
    return `<tr class="${mine ? "rs-own" : ""}" data-camp-row="${esc(e.rank)}"><td class="spot">${esc(e.rank)}</td><td>${H.nameIn(e.name)}${mine ? ` <span class="tag mag">${T("You")}</span>` : ""}${tags(e)}${check}</td><td class="rs-r" data-no-i18n>${esc(time(e.seconds))}</td><td class="rs-r" data-no-i18n>${esc(H.day(e.created))}</td><td class="rs-r">${acts}</td></tr>`;
  }
  function boardPanel() {
    const b = st.board, sum = st.mission === "sum";
    let body;
    if (!signedIn()) body = `<div class="list-state" data-liststate="empty"><b>${T(configured() ? "Sign in to see the boards." : "The boards need the game server. This copy has none set up.")}</b>${configured() ? `<button type="button" class="btn tiny" data-camp="signin">${T("Sign in")}</button>` : ""}</div>`;
    else if (st.unavailable) body = `<div class="list-state" data-liststate="unavailable"><b>${T("This server has no campaign boards yet. They come with the server's update; your times are kept here.")}</b></div>`;
    else if (!b && st.error) body = `<div class="list-state warn" data-liststate="unreachable" role="alert"><b>${errLine(st.error)}</b><button type="button" class="btn tiny" data-camp="refresh">${T("Try again")}</button></div>`;
    else if (!b) body = `<div class="list-state" data-liststate="loading" role="status"><span class="mp-spin" aria-hidden="true"></span>${T("Loading…")}</div>`;
    else {
      const list = b.entries || [], m = b.mine;
      const rows = list.map((e) => row(e, sum)).join("") + (m && !list.some((e) => e.rank === m.rank) ? `<tr class="rs-gap"><td colspan="5">…</td></tr>${row(m, sum)}` : "");
      body = `${sum && !m ? `<p class="faint rs-small">${esc(say("You have {#n} of the {#m} missions on this board.", { n: b.missions || 0, m: b.of || 6 }))}</p>` : ""}${list.length
        ? `<table class="slots rs-board" data-camp-board="${esc(b.mission)}"><thead><tr><th>#</th><th>${T("Player")}</th><th class="rs-r">${T("Time")}</th><th class="rs-r">${T("Date")}</th><th></th></tr></thead><tbody>${rows}</tbody></table>`
        : `<p class="faint" data-camp-empty>${T(sum ? "Nobody has finished all six missions here yet." : "Nobody has a time here yet.")}</p>`}`;
    }
    return `<div class="panel rs-boardp"><div class="panel-head"><span class="panel-title">${T("Best times")}</span><button type="button" class="btn tiny ghost" data-camp="refresh" ${st.loading ? "disabled" : ""}>${T("Refresh")}</button></div>
      <div class="panel-body"><div class="camp-pick">${MISSIONS.map(([k, n], i) => `<button type="button" class="chip ${st.mission === k ? "on" : ""}" aria-pressed="${st.mission === k}" data-camp="mission" data-v="${k}"><span class="faint" data-no-i18n>${i + 1}</span> ${T(n)}</button>`).join("")}<button type="button" class="chip ${sum ? "on" : ""}" aria-pressed="${sum}" data-camp="mission" data-v="sum">${T("Whole campaign")}</button></div>
        <div class="camp-pick">${seg("campLevel", LEVELS, st.level, "level")}${seg("campSpan", SPANS, st.span, "span")}</div>
        <p class="faint rs-small">${T(sum ? "The best times of all six missions added up, for players who finished every one." : "Each player's best time, the shortest first.")} ${T("Days and months go by UTC.")}</p>${body}</div></div>`;
  }
  const TABS = [["single", "Single player"], ["coop", "Co-op"]];
  function setTab(k) {
    if (!TABS.some((x) => x[0] === k)) return;
    tab = k;
    try { localStorage.setItem("sc64.campaign.tab", k); } catch { /* private mode */ }
  }
  function view() {
    const open = (H.S.missions || []).filter((g) => !g.in_game).length;
    const bar = `<div class="mp-tabs camp-tabs" role="tablist">${TABS.map(([k, n]) => `<button type="button" role="tab" class="mp-tab ${tab === k ? "on" : ""}" data-camp="tab" data-v="${k}" aria-selected="${tab === k}">${T(n)}${k === "coop" && open ? ` <span class="mp-count">${open}</span>` : ""}</button>`).join("")}</div>`;
    return `${H.pageHead("Campaign", T(tab === "coop" ? "Forged Alliance's own story, played together." : "Forged Alliance's own story, six operations, and who finishes them fastest."))}${bar}${tab === "coop" && window.Coop ? Coop.html() : single()}`;
  }
  function single() {
    return `
      <div class="rs-grid" data-camp-page><div class="rs-col">${startPanel()}${lastPanel()}${bestPanel()}${rulesPanel()}</div><div class="rs-col">${boardPanel()}</div></div>`;
  }

  // ---- clicks ----
  async function pick(o) {
    Object.assign(st, o, { board: null, error: "", ask: 0 });
    try { localStorage.setItem(KEY, JSON.stringify({ mission: st.mission, level: st.level, span: st.span })); } catch { /* private mode */ }
    draw(); await loadBoard(); draw();
  }
  function onClick(e) {
    const t = e.target.closest ? e.target.closest("[data-camp]") : null;
    if (!t || !H) return false;
    const a = t.dataset.camp, v = t.dataset.v;
    if (a === "auto") { try { localStorage.setItem(AUTO, t.checked ? "1" : "0"); } catch { /* private mode */ } return true; }
    if (a === "tab") { setTab(v); H.go("campaign"); const b = document.querySelector(`[data-camp=tab][data-v=${v}]`); if (b) b.focus(); }
    else if (a === "mission") pick({ mission: v });
    else if (a === "level") pick({ level: +v });
    else if (a === "span") pick({ span: v });
    else if (a === "open") pick({ mission: v, level: +t.dataset.l, span: "all" });
    else if (a === "refresh") refresh();
    else if (a === "signin") H.go("multiplayer");
    else if (a === "send") send(v);
    else if (a === "forget") H.Api.campaignForget(v).then(loadState).then(draw);
    else if (a === "watch") watch(+v);
    else if (a === "remove") remove(+v);
    return true;
  }
  function init(hooks) {
    H = hooks;
    document.addEventListener("click", (e) => { if (onClick(e)) e.stopPropagation(); }, true);
    loadState().then(draw);
    setInterval(tick, 5000);
  }
  return { init, view, enter: () => (tab === "single" ? refresh() : undefined), tab: () => tab, setTab, launched, state: st, MISSIONS, WHY, time };
})();
