// Campaign > Co-op (r110-camp, 2026-12-30, TODO 265): a campaign mission for two to four players who command one army together. Two pages: the one
// a mission is hosted or joined on, and its lobby. The lobby is the server's as any other (app.js follows it, and its chat, Ready, Launch, kick,
// invitations and Rejoin are the ordinary ones), but with a page of its own: a mission has no teams, colours, AIs, mods or watchers to choose.
// The server says that it has such lobbies ("campaign": true in the list's answer, server/src/mission.rs); one that doesn't is said so here.
// campaign.js draws this under its second tab; app.js gives the hooks once (Coop.init); i18n.js puts ru.json's words in.
window.Coop = (() => {
  const esc = (s) => String(s == null ? "" : s).replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);
  const LEVELS = [["1", "Easy"], ["2", "Normal"], ["3", "Hard"]];
  const FACTIONS = [[1, "UEF"], [2, "Aeon"], [3, "Cybran"]];
  const SEATS = [2, 3, 4];
  const FIRST_BUILD = 110;   // (server/src/mission.rs BUILD)
  const KEY = "sc64.campaign.host";
  let H = null;
  // what a mission is hosted with, kept on this PC; the code typed; the map pictures of this PC's own install
  const st = { host: { mission: "X1CA_001", level: "2", seats: 2, faction: 1, locked: false }, code: "", busy: false, pictures: {}, km: {} };
  const missions = () => window.Campaign.MISSIONS;
  const isMission = (m) => missions().some((x) => x[0] === m);
  try {
    const k = JSON.parse(localStorage.getItem(KEY) || "{}"), h = st.host;
    if (/^X1CA_00[1-6]$/.test(k.mission)) h.mission = k.mission;
    if (LEVELS.some((l) => l[0] === k.level)) h.level = k.level;
    if (SEATS.includes(k.seats)) h.seats = k.seats;
    if (FACTIONS.some((f) => f[0] === k.faction)) h.faction = k.faction;
    h.locked = k.locked === true;
  } catch { /* private mode */ }
  const keep = () => { try { localStorage.setItem(KEY, JSON.stringify(st.host)); } catch { /* private mode */ } };

  const nameOf = (m) => (missions().find((x) => x[0] === m) || [0, m])[1];
  const noOf = (m) => missions().findIndex((x) => x[0] === m) + 1;
  const levelOf = (v) => (LEVELS.find((l) => l[0] === String(v)) || [0, "?"])[1];
  const facOf = (v) => (FACTIONS.find((f) => f[0] === v) || FACTIONS[0])[1];
  const online = () => H.S.online || {};
  const lobby = () => (H.inMission() ? online().lobby : null);
  const picture = (m, cls) => { const p = st.pictures[m]; return p ? `<img class="${cls}" src="${esc(H.preview({ preview: p }))}" alt="">` : `<span class="${cls} none" data-no-i18n>${noOf(m)}</span>`; };
  const seg = (what, list, on, off) => `<div class="seg" data-coop-seg="${what}">${list.map(([k, n]) => `<button type="button" data-coop="${what}" data-v="${k}" class="${String(on) === String(k) ? "on" : ""}" aria-pressed="${String(on) === String(k)}" ${off && off(k) ? "disabled" : ""}>${esc(n)}</button>`).join("")}</div>`;
  const line = (label, html) => `<div class="coop-line"><span class="lbl">${label}</span>${html}</div>`;
  const tiles = (on) => `<div class="coop-tiles" role="group" aria-label="Mission">${missions().map(([m, n], i) => `<button type="button" class="coop-tile ${on === m ? "on" : ""}" aria-pressed="${on === m}" data-coop="mission" data-v="${m}">${picture(m, "coop-pic")}<span class="coop-tile-name"><span class="faint" data-no-i18n>${i + 1}</span> <span>${esc(n)}</span></span></button>`).join("")}</div>`;
  // (mission 1 asks its leader for the faction in the game; the others begin with the one set before)
  const faction = (m, on) => (m === "X1CA_001" ? `<span class="faint">The host picks it in the mission.</span>` : seg("faction", FACTIONS, on));
  const buildNo = () => +((/ui-(\d+)/.exec(online().game || "") || [0, 0])[1]) || H.buildNo();

  // ---- the page of the open missions ----
  // why nothing can be hosted or joined from here now ("" when it can)
  function cannot() {
    if (H.inLobby()) return "You're in a lobby already. Leave it to host or join a mission.";
    if (online().running) return "Your online game is running. When it ends, its replay goes to the vault.";   // (come back into a mission: no lobby then)
    if (!H.gameReady()) return "The game isn't ready on this PC yet: press Continue below.";
    if (buildNo() && buildNo() < FIRST_BUILD) return `Playing the campaign together needs game version ui-${FIRST_BUILD} or newer. Update the game first.`;
    return "";
  }
  function hostPanel(why) {
    const h = st.host, off = !!why || st.busy;
    return `<div class="panel" data-coop-host><div class="panel-head"><span class="panel-title">Host a mission</span></div><div class="panel-body">${tiles(h.mission)}
      ${line("Difficulty", seg("level", LEVELS, h.level))}${line("Players", seg("seats", SEATS.map((n) => [n, n]), h.seats))}${line("Faction", faction(h.mission, h.faction))}
      <div class="coop-go"><button type="button" class="btn primary" data-coop="host" ${off ? "disabled" : ""}>Host the mission</button>
        <label class="check"><input type="checkbox" data-coop="locked" ${h.locked ? "checked" : ""}> Only with the code</label></div></div></div>`;
  }
  function rowHtml(g, why) {
    const free = g.open || 0, busy = g.in_game;
    return `<div class="coop-row" data-coop-row="${esc(g.id)}">${picture(g.map, "coop-pic")}<div class="coop-row-main"><b>${esc(nameOf(g.map))}</b>
        <div class="coop-row-sub"><span class="tag mag">${levelOf(g.difficulty)}</span><span class="faint">${H.nameIn(g.host)}</span><span class="faint" data-no-i18n>${esc(g.players)}/${esc(g.max_players)}</span>${g.resume ? `<span class="tag">Saved mission</span>` : ""}</div></div>
      ${busy ? `<span class="faint">Under way</span>` : free ? `<button type="button" class="btn tiny" data-coop="join" data-v="${esc(g.id)}" ${why || st.busy ? "disabled" : ""}>Join</button>` : `<span class="faint">Full</span>`}</div>`;
  }
  function listPanel(why) {
    const list = H.S.missions || [];
    const body = !H.S.missions ? `<div class="list-state" role="status"><span class="mp-spin" aria-hidden="true"></span>Looking for missions…</div>`
      : list.length ? list.map((g) => rowHtml(g, why)).join("") : `<p class="faint" data-coop-empty>No open missions now. Host one, or join a friend's with its code.</p>`;
    return `<div class="panel" data-coop-list><div class="panel-head"><span class="panel-title">Open lobbies</span></div><div class="panel-body">${body}
      <div class="coop-code"><input type="text" id="coopCode" placeholder="Code" spellcheck="false" maxlength="8" value="${esc(st.code)}" aria-label="A mission's code"><button type="button" class="btn" data-coop="code" ${why || st.busy ? "disabled" : ""}>Join by code</button></div></div></div>`;
  }
  function savesPanel(why) {
    const list = H.saves().filter((r) => isMission((r.online || {}).map)).slice(0, 5);
    if (!list.length) return "";
    return `<div class="panel" data-coop-saves><div class="panel-head"><span class="panel-title">Saved missions</span></div><div class="panel-body">${list.map((r) => `<div class="coop-row"><div class="coop-row-main"><b data-no-i18n>${esc(r.name)}</b>
        <div class="coop-row-sub"><span class="faint">${esc(nameOf(r.online.map))}</span><span class="faint">${H.seats(r.online)}</span></div></div><button type="button" class="btn tiny" data-resume="${esc(r.file)}" ${why ? "disabled" : ""}>Resume</button></div>`).join("")}
      <p class="faint rs-small">A saved mission goes on with the players who began it.</p></div></div>`;
  }
  const state = (what, html) => `<div class="panel"><div class="panel-body"><div class="list-state" data-coop-state="${what}">${html}</div></div></div>`;
  function hub() {
    const o = online();
    if (!o.configured) return state("none", `<b>Playing together needs the game server. This copy has none set up.</b>`);
    if (!o.user) return state("signin", `<b>Sign in to play the campaign together.</b><button type="button" class="btn tiny" data-go="multiplayer">Sign in</button>`);
    if (!H.S.missions && H.S.lobbiesError) return state("unreachable", `<b>The game server can't be reached. Trying again every few seconds.</b><span class="faint">Single player works without it.</span>`);
    if (H.S.missions && !H.S.missionServer) return state("old", `<b>This server can't host campaign missions yet. They come with the server's update.</b><span class="faint">Single player works without it.</span>`);
    const why = cannot();
    return `${why ? `<div class="mp-banner warn" data-coop-why><span>${esc(why)}</span>${H.inLobby() ? `<button type="button" class="btn tiny" data-go="multiplayer">Back to your lobby</button>` : ""}</div>` : ""}${H.rejoinHtml()}
      <div class="rs-grid"><div class="rs-col">${hostPanel(why)}</div><div class="rs-col">${listPanel(why)}${savesPanel(why)}
        <div class="panel coop-rules"><div class="panel-body"><ul class="camp-rules"><li>Two to four players command one army together: everyone can give orders to all of it.</li>
          <li>Only the host can skip the cinematics.</li><li>A mission won together counts in every player's campaign, not on the boards of best times.</li></ul></div></div></div></div>`;
  }

  // ---- a mission's lobby ----
  function playerRow(x, l, i) {
    const o = online(), mem = (l.members || []).find((m) => m.id === x.user), save = !!l.setup.resume, host = H.lobbyHost();
    if (!mem) return `<div class="lr open" data-coop-seat="${i}"><div class="lr-main"><span class="ls-name"><span class="ls-who faint"${save && x.seat_name ? " data-no-i18n" : ""}>${save && x.seat_name ? esc(x.seat_name) : "Open"}</span></span>${save ? `<span class="tag soon">Not here yet</span>` : ""}</div></div>`;
    const own = mem.id === o.me, leads = mem.id === l.host_id, going = l.starting || o.running;
    const lamp = leads ? ["host", "Host"] : mem.ready ? ["on", "Ready"] : ["off", "Not ready"];
    const chips = [mem.campaign_old && ["Old launcher", "This player's launcher is too old for a mission together."], mem.build_old && ["Old game", "This player's game is too old for a mission together."]].filter(Boolean);
    H.memberNeeds(mem).filter((n) => !(mem.build_old && n.kind === "build")).forEach((n) => chips.push([n.text, n.tip]));
    const asked = host && !leads && !going && H.S.lrOpen === i;
    return `<div class="lr ${own ? "you" : ""}" data-coop-seat="${i}"><div class="lr-main"><span class="ls-name"><span class="ls-who">${H.flagOf(mem)}${own ? `<b data-no-i18n>${esc(mem.name)}</b>` : H.chatName(mem.name)}</span></span>${leads ? `<span class="tag accent" title="Launches the mission, and skips its cinematics">Leads</span>` : ""}
        ${mem.ping != null ? `<span class="lr-ms faint" data-no-i18n>${esc(mem.ping)} ms</span>` : ""}<i class="lr-lamp ${lamp[0]}" role="img" aria-label="${lamp[1]}" title="${lamp[1]}"></i>${host && !leads && !going ? `<button type="button" class="lr-x" data-lkickask="${i}" title="Send this player away" aria-label="Send this player away">×</button>` : ""}</div>
      ${chips.length ? `<div class="ls-need">${chips.map(([t, tip]) => `<span class="need-chip build" title="${esc(tip)}"><i aria-hidden="true"></i>${esc(t)}</span>`).join("")}</div>` : ""}
      ${asked ? `<div class="lr-edit"><div class="lr-kick"><input type="text" id="kickReason" maxlength="120" placeholder="Reason (they are told)" value="${esc(H.S.kickReason || "")}" aria-label="Reason for removing someone"><button type="button" class="btn ghost tiny ls-kick" data-lkick="${mem.id}">Remove</button></div></div>` : ""}</div>`;
  }
  function lobbyPage(l) {
    const o = online(), s = l.setup, host = H.lobbyHost() && !s.resume, going = !!(l.starting || o.running), m = s.map;
    const level = String((s.options || {}).Difficulty || "2"), fac = (s.slots[0] || {}).faction || 1, seated = s.slots.filter((x) => x.user).length;
    const problems = H.lobbyProblems(l), missing = H.lobbyMissing(), me = (l.members || []).find((x) => x.id === o.me) || {};
    const words = going ? "The mission is starting." : H.lobbyHost() ? problems[0] || "Everyone is ready. Press Launch below." : missing[0] || (me.ready ? "You're ready. Waiting for the host to launch." : "Press Ready below when you're set.");
    const ok = going || (H.lobbyHost() ? !problems.length : !!me.ready && !missing.length);
    const change = host && !going;
    const about = change ? `${tiles(m)}${line("Difficulty", seg("level", LEVELS, level))}${line("Players", seg("seats", SEATS.map((n) => [n, n]), s.slots.length, (n) => n < seated))}${line("Faction", faction(m, fac))}`
      : `${line("Difficulty", `<b>${levelOf(level)}</b>`)}${line("Players", `<b data-no-i18n>${s.slots.length}</b>`)}${line("Faction", m === "X1CA_001" ? faction(m) : `<b>${facOf(fac)}</b>`)}`;
    return `<div class="coop-head"><div class="ph-title"><h2>${esc(nameOf(m))}</h2>${l.locked ? `<span class="tag" title="Only players with its code can join">Locked</span>` : `<span class="tag accent">Open</span>`}${s.resume ? `<span class="tag">Saved mission</span>` : ""}<span class="tag">Not rated</span></div>
        <div class="row">${H.codeBox(l.code, true)}<button type="button" class="btn" id="onLeave">Leave lobby</button></div></div>
      ${o.notice ? `<div class="mp-banner warn" role="alert"><b>The last start was called off.</b><span>${esc(H.plainError(o.notice, "Try again."))}</span></div>` : ""}
      ${going ? `<div class="panel lobby-starting"><div class="panel-head"><span class="panel-title">The game</span><span class="tag accent">Starting</span></div><div class="panel-body"><ul class="online-lines">${(o.lines || []).slice(-6).map((t) => `<li>${esc(t)}</li>`).join("") || `<li class="faint">Starting…</li>`}</ul></div></div>` : ""}
      <div class="lobby-bar" id="lobbyBar"><div class="lobby-bar-state ${ok ? "ok" : "wait"}" id="lobbyState" role="status"><i class="led ${ok ? "ok" : "update"}" aria-hidden="true"></i><span>${esc(words)}</span>${H.gameServerHtml(l)}</div></div>
      <div class="rs-grid" data-coop-lobby="${esc(l.id)}"><div class="rs-col"><section class="panel" aria-label="Mission"><div class="panel-head"><span class="panel-title">Mission</span>${change ? "" : `<span class="faint rs-small">Set by the host</span>`}</div>
          <div class="panel-body">${change ? "" : `<div class="coop-big">${picture(m, "coop-pic")}</div>`}${about}</div></section></div>
        <div class="rs-col"><section class="panel lobby-armies" aria-label="Players"><div class="panel-head"><span class="panel-title">Players</span><span class="faint rs-small" data-no-i18n>${seated}/${s.slots.length}</span></div>
          <div class="panel-body"><div class="lr-list">${s.slots.map((x, i) => playerRow(x, l, i)).join("")}</div>${!going && seated < s.slots.length ? `<p class="faint rs-small">Give a friend the code, or invite them from Players or Chat.</p>` : ""}</div></section>${H.chatPanel(l)}</div></div>`;
  }

  // ---- what campaign.js and app.js ask for ----
  const html = () => { const l = lobby(); return l ? lobbyPage(l) : `<div id="coopHub">${hub()}</div>`; };
  // (the list has changed: only this part of the page is drawn again, what is typed kept)
  function draw(force) { const e = document.getElementById("coopHub"); if (e && !lobby()) H.putHtml(e, hub(), force); else H.render(); }
  // a mission as the pages know a map (its name and picture), for the lobby's, the replays' and the match history's lines
  const asMap = (folder) => { const m = missions().find((x) => x[0].toLowerCase() === String(folder || "").toLowerCase()); return m ? { folder: m[0], name: m[1], players: 4, km: st.km[m[0]] || 0, description: "", preview: st.pictures[m[0]] || null, mission: true } : undefined; };
  async function loadPictures() {
    if (!H.Api.campaignMaps) return;
    const list = await H.Api.campaignMaps().catch(() => []);
    (list || []).forEach((m) => { if (m.preview) st.pictures[m.folder] = m.preview; if (m.km) st.km[m.folder] = m.km; });
    if (list && list.length && H.onPage()) H.render();
  }

  // ---- clicks ----
  async function busy(what) { if (st.busy) return; st.busy = true; draw(true); try { await what(); } finally { st.busy = false; if (H.onPage()) H.render(); } }
  function onClick(e) {
    const t = e.target.closest ? e.target.closest("[data-coop]") : null;
    if (!t || !H || t.disabled) return false;
    const a = t.dataset.coop, v = t.dataset.v, h = st.host, inside = !!lobby();
    const pick = { mission: () => ({ mission: v }), level: () => ({ level: v }), seats: () => ({ seats: +v }), faction: () => ({ faction: +v }) }[a];
    if (pick) {
      // (in a lobby the choice is the host's change to it; it is also what the next mission is hosted with)
      Object.assign(h, pick()); keep();
      if (inside) H.lobbyChange({ mission: { map: v }, level: { options: { Difficulty: v } }, seats: { seats: +v }, faction: { faction: +v } }[a], false);
      else draw(true);
    } else if (a === "locked") { h.locked = t.checked; keep(); }
    else if (a === "host") busy(() => H.onlineDo({ mission: Object.assign({}, h) }));
    else if (a === "join") busy(() => H.onlineDo({ id: +v }));
    else if (a === "code") join();
    return true;
  }
  const join = () => { const f = document.getElementById("coopCode"); st.code = ((f && f.value) || st.code).trim(); return busy(() => H.onlineDo({ code: st.code })); };
  function init(hooks) {
    H = hooks;
    document.addEventListener("click", (e) => { if (onClick(e)) e.stopPropagation(); }, true);
    document.addEventListener("input", (e) => { if (e.target.id === "coopCode") st.code = e.target.value; });
    document.addEventListener("keydown", (e) => { if (e.target.id === "coopCode" && e.key === "Enter") join(); });
    loadPictures();
  }
  return { init, html, draw, asMap, isMission, state: st, FIRST_BUILD };
})();
