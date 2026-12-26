// LOUD mode, the launcher's tab (launcher 0.23.2, builder loud2, 2026-12-20; the first form was a panel on the Skirmish page, launcher
// 0.22.1, builder loudmode1). The program's side is src-tauri/src/loudmode.rs (loud_status, loud_set_dir, loud_browse, loud_fingerprint);
// the engine's side is launcher/engines/fa-remaster-fork-loud.json and the content manifest launcher/content/loud.json.
//
// LOUD is a complete reworking of Forged Alliance by the LOUD Project (its own AI, units and rules). It is never downloaded, hosted or
// changed here: the player installs it from LOUD's own download, and this tab starts the player's own install on Reforged's 64-bit
// engine, with LOUD's own list of files. Nothing on this tab has a price or a supporter perk, and none may ever have.
//
// The page: where LOUD is (found by itself, or the folder the player points at: "Use this folder"); Start a skirmish against LOUD's AIs
// (map, opponents, faction: the battle's session is written by this launcher with the options LOUD's scripts expect) and Open LOUD's
// own menus (LOUD's own lobby and everything else it has); the credit line and the link to LOUD's own page. app.js gives this file
// its hooks once (Loud.init); i18n.js puts ru.json's words in place of the English ones written here (WORDS and PATTERNS list them).
window.Loud = (() => {
  const esc = (s) => String(s == null ? "" : s).replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);
  let H = null;   // hooks: { S, Api, toast, render, plainError, go, pageHead, mapOf, engineOf, launchKind, installed, defaultColors }
  const ENGINE = "fa-remaster-fork-loud";
  const KEY = { map: "sc64.loud.map", opp: "sc64.loud.opp", faction: "sc64.loud.faction" };

  // the credit, as the content manifest has it; the same words wherever LOUD is named
  const CREDIT = "LOUD by the LOUD Project, with units and work by their original authors (see LOUD's credits)";

  // The options LOUD's own lobby gives a game (read from a run of its lobby by loud1, 2026-12-19: values only), then what this launcher fixes.
  // The original game's own lobby defaults are not used for LOUD: its scripts read their own.
  const LOUD_DEFAULTS = {
    TeamSpawn: "fixed", TeamLock: "locked", EvenFactions: "off", GameSpeed: "adjustable", NoRushOption: "Off", PrebuiltUnits: "Off", UnitCap: "800",
    CheatsEnabled: "false", Timeouts: "-1", Victory: "decapitation", TimeLimitSetting: "0", CivilianAlliance: "enemy", FogOfWar: "explored",
    MissileOption: "0", RelocateResources: "on", UnusedResources: "1", AIResourceSharing: "on", CapCheat: "cheatlevel", AIFactionColor: "off",
    RemasterSimOrder: "original",
  };
  const FACTIONS = [[0, "Random"], [1, "UEF"], [2, "Aeon"], [3, "Cybran"], [4, "Seraphim"]];
  const OPPONENTS = [1, 2, 3];

  const st = {
    s: null,            // what loud_status answered (null: not asked yet)
    loading: false, loaded: false,
    folderOpen: false,  // the folder box shown while LOUD is found
    busy: "",           // "skirmish" | "menu" while a game is being started
    startError: "", pickError: "",
    fp: "",             // the fingerprint of the player's LOUD (names and sizes of its files)
    maps: [],           // the maps of the player's LOUD folder (loudreal)
    mapsLoaded: false,
    running: false,
  };

  const get = (k, d) => { try { const v = localStorage.getItem(KEY[k]); return v == null ? d : v; } catch { return d; } };
  const put = (k, v) => { try { localStorage.setItem(KEY[k], String(v)); } catch { /* private mode */ } };
  const faction = () => { const v = parseInt(get("faction", "0"), 10); return v >= 0 && v <= 4 ? v : 0; };
  // (loudreal: no more AIs than the chosen scenario has places for; a 1v1 scenario has one: with more the game stops at "StartSpots")
  const maxOpp = () => { const m = mapChoice(); const n = m && m.players ? m.players - 1 : 3; return Math.max(1, Math.min(3, n)); };
  const opponents = () => { const v = parseInt(get("opp", "1"), 10); return Math.min(OPPONENTS.includes(v) ? v : 1, maxOpp()); };
  // The maps this tab offers: the ones LOUD's own list of files reaches, which are the maps of LOUD's own folder (its `maps` and `usermaps`) and NOT the
  // Forged Alliance folder's (loudreal, 2026-12-21: on a real LOUD install a map LOUD does not carry, SCMP_009 among them, made the game stop at
  // "NoConfig" with a black screen). Asked of the launcher when LOUD is found (st.maps); before that answer, none.
  const maps = () => (st.maps || []).filter((m) => (m.players || 0) >= 2);
  const mapChoice = () => {
    const list = maps();
    const want = get("map", "");
    return list.find((m) => m.scenario === want) || list.find((m) => /^\/maps\/setons clutch\/2v2_scenario\.lua$/i.test(m.scenario)) || list[0] || null;
  };
  const engineOk = () => !!(H.S.engines || []).find((x) => x.id === ENGINE);
  const T = (s) => esc(s);   // (English written here; i18n.js translates it as the page is drawn)
  const note = (m, cls) => (m ? `<div class="rs-note ${cls || ""}" data-loud-note>${Array.isArray(m) ? esc(m[0].replace(/\{#?(\w+)\}/g, (x, k) => (m[1] && k in m[1] ? m[1][k] : x))) : T(m)}</div>` : "");
  const say = (m) => (Array.isArray(m) ? (window.I18N ? I18N.t(m[0], m[1]) : m[0]) : window.I18N ? I18N.t(m) : m);

  // ---- asking ----
  async function load(quiet) {
    if (!H || !H.Api.loudStatus || st.loading) return;
    st.loading = true;
    const was = JSON.stringify(st.s);
    try { st.s = await H.Api.loudStatus(); } catch (e) { st.s = null; }
    st.loading = false; st.loaded = true;
    if (st.s && st.s.found && H.Api.loudFingerprint) {
      try { const r = await H.Api.loudFingerprint(); st.fp = r && r.ok ? r.fingerprint : ""; } catch (e) { st.fp = ""; }
    } else st.fp = "";
    if (!(st.s && st.s.found)) { st.maps = []; st.mapsLoaded = false; }
    if (H.S.view === "loud" && (!quiet || JSON.stringify(st.s) !== was)) H.render();
    // (loudreal: LOUD's own maps, asked after the page is drawn: it reads every scenario of the maps folder)
    if (st.s && st.s.found && H.Api.loudMaps) {
      const before = JSON.stringify((st.maps || []).map((m) => m.scenario));
      try { const r = await H.Api.loudMaps(); st.maps = r && r.ok ? r.maps.sort((a, b) => String(a.name).localeCompare(String(b.name))) : []; } catch (e) { st.maps = []; }
      st.mapsLoaded = true;
      if (H.S.view === "loud" && JSON.stringify(st.maps.map((m) => m.scenario)) !== before) H.render();
    }
  }
  function enter() { if (H) load(false); }

  // ---- starting a game ----
  // Why a game can't start now ("" when it can)
  function blocked() {
    const s = st.s;
    if (!s || !s.available || !engineOk()) return "This game build has no LOUD mode.";
    if (!s.found) return "LOUD isn't found yet.";
    if (!s.ready) return s.problem || "Can't start yet";
    const e = H.engineOf();
    if (e && H.installed && !H.installed(e)) return "The game isn't installed yet: use the button at the bottom first.";
    if (st.running) return "A game is running. Close it first.";
    return "";
  }
  async function play(kind) {
    if (st.busy) return;
    const why = blocked();
    if (why) return H.toast(say(why), 5000);
    const e = (H.S.engines || []).find((x) => x.id === ENGINE);
    st.busy = kind; st.startError = "";
    H.render();
    let config;
    if (kind === "menu") config = { engine: e.id, kind: "menu", fullscreen: H.S.fullscreen, size: H.S.size };
    else {
      const map = mapChoice();
      if (!map) { st.busy = ""; st.startError = st.mapsLoaded ? "LOUD's own maps folder has no map for a battle. Run LOUD's updater to fill it." : "Reading LOUD's maps. Try again in a moment."; return H.render(); }
      const n = opponents();
      if (window.MapScenarios) MapScenarios.note([map]);  // (the session names the scenario file as LOUD's own map folder has it)
      const colours = H.defaultColors || [1, 2, 3, 4];
      const slots = [{ spot: 1, kind: "human", ai: "easy", faction: faction(), team: 0, color: colours[0] }];
      for (let i = 0; i < n; i++) slots.push({ spot: 2 + i, kind: "ai", ai: "easy", faction: 0, team: 0, color: colours[(i + 1) % colours.length] });
      config = {
        map: map.folder, playerName: H.S.playerName, slots, mods: [], loud: true,
        loudDefaults: Object.assign({}, LOUD_DEFAULTS, { PlayerCount: slots.length }),
        options: {}, fullscreen: H.S.fullscreen, size: H.S.size, engine: e.id, kind: "skirmish",
      };
    }
    const r = await H.Api.launch(config).catch((e2) => ({ ok: false, error: String(e2) }));
    st.busy = "";
    if (r && r.ok && !r.preview) {
      H.toast(say(kind === "menu" ? "Opening LOUD's menus…" : "Starting the game…"), 3200);
    } else if (r && r.preview) {
      H.toast(say("Opened in a browser, so nothing starts."), 3000);
    } else {
      st.startError = H.plainError((r && r.error) || "", "try again in a moment.");
    }
    H.render();
  }
  // The folder the player points at
  async function setFolder(dir) {
    st.pickError = "";
    const r = await H.Api.loudSetDir(dir).catch((e) => ({ ok: false, error: String(e) }));
    if (!r.ok) { st.pickError = H.plainError(r.error, "Not saved"); return H.render(); }
    st.folderOpen = false; st.s = null;
    H.toast(say(dir ? "LOUD's folder saved" : "The launcher finds LOUD by itself again"), 3000);
    await load(false);
  }
  async function browse() {
    const r = await H.Api.loudBrowse().catch(() => null);
    if (r && r.ok && r.path) {
      const box = document.getElementById("loudDir");
      if (box) box.value = r.path;
      await setFolder(r.path);
    }
  }
  async function openLink() {
    const r = await H.Api.openLink("loud");
    if (!r || !r.ok) H.toast(say("The link could not be opened."), 4000);
  }
  // The footer's big button while this tab is open
  function dock() {
    const why = blocked();
    const s = st.s || {};
    if (why) return { ok: false, title: s.found ? "Can't start yet" : "LOUD isn't found yet", sub: say(why), label: "Play LOUD", disabled: true };
    const m = mapChoice();
    return { ok: true, title: "Ready to play", sub: ["LOUD mode", m ? m.name || m.folder : "", `Against ${opponents()} LOUD AI`].filter(Boolean).join(" · "), label: st.busy ? "Starting…" : "Play LOUD", disabled: !!st.busy };
  }
  function dockPlay() { play("skirmish"); }

  // ---- drawing ----
  const factionSeg = () => `<div class="rs-fac"><span class="lbl">${T("Faction")}</span><div class="seg" id="loudFaction">${FACTIONS.map(([n, name]) => `<button type="button" data-loud="faction" data-n="${n}" class="${faction() === n ? "on" : ""}">${T(name)}</button>`).join("")}</div></div>`;
  const oppSeg = () => `<div class="rs-fac"><span class="lbl">${T("LOUD AIs against you")}</span><div class="seg" id="loudOpp">${OPPONENTS.map((n) => `<button type="button" data-loud="opp" data-n="${n}" class="${opponents() === n ? "on" : ""}" ${n > maxOpp() ? "disabled" : ""} data-no-i18n>${n}</button>`).join("")}</div></div>`;
  function mapSelect() {
    const list = maps(), cur = mapChoice();
    if (!list.length) return note("LOUD's own maps folder has no map for a battle. Run LOUD's updater to fill it.", "warn");
    return `<div class="rs-fac"><span class="lbl">${T("Map")}</span><select id="loudMap" data-loud-change="map">${list.map((m) => `<option value="${esc(m.scenario)}" ${cur && cur.scenario === m.scenario ? "selected" : ""} data-no-i18n>${esc(m.name || m.folder)} (${esc(m.players)})</option>`).join("")}</select></div>`;
  }
  function folderRow(withForget) {
    const s = st.s || {};
    return `<div class="rs-row"><input type="text" id="loudDir" value="${esc(s.picked || "")}" placeholder="The folder LOUD is in" style="flex:1; min-width:min(220px, 100%)">
      <button type="button" class="btn" data-loud="browse">${T("Browse…")}</button>
      <button type="button" class="btn primary" data-loud="pick">${T("Use this folder")}</button>${withForget && s.picked ? `<button type="button" class="btn ghost" data-loud="forget">${T("Find it again")}</button>` : ""}</div>
      ${st.pickError ? note(st.pickError, "bad") : ""}${s.problem_kind ? note(s.problem_kind === "gone" ? "The folder you chose isn't there any more." : "The folder you chose doesn't look like LOUD's.", "bad") : ""}`;
  }
  function creditLine() {
    const s = st.s || {};
    return `<div class="rs-row loud-credit" data-loud-credit><span class="faint">${T(s.credit || CREDIT)}</span>${s.link !== "" ? `<button type="button" class="btn tiny" data-loud="link">${T("LOUD's own page")}</button>` : ""}</div>`;
  }
  function statusPanel() {
    const s = st.s;
    let body;
    if (!s) body = st.loaded ? note("LOUD mode isn't available in this copy.") : `<div class="list-state" data-liststate="loading" role="status"><span class="mp-spin" aria-hidden="true"></span>${T("Loading…")}</div>`;
    else if (!s.available) body = note("This game build has no LOUD mode.");
    else if (s.found) {
      body = `<div class="rs-row" style="margin-top:0"><span class="tag accent" data-loud-state="found">${T(s.ready ? "LOUD is installed" : "LOUD is installed, can't start yet")}</span>
          <button type="button" class="btn ghost tiny" data-loud="togglefolder">${T("Choose another folder")}</button></div>
        <div class="faint rs-small"><span>${T("Your LOUD folder:")}</span> <span data-no-i18n>${esc(s.dir)}</span></div>
        ${st.fp ? `<div class="faint rs-small"><span>${T("Your LOUD's fingerprint:")}</span> <span data-no-i18n data-loud-fp>${esc(st.fp)}</span></div>` : ""}
        ${!s.ready && s.problem ? note(s.problem, "warn") : ""}
        ${st.folderOpen ? folderRow(true) : ""}`;
    } else {
      body = `<div data-loud-state="missing"><p class="muted" style="margin:0">${T("LOUD has its own AI, units and rules. Reforged can start your own install of it on its 64-bit engine. Install LOUD from its own download first: the launcher never downloads it for you.")}</p>
        <div class="rs-row"><button type="button" class="btn primary" data-loud="link">${T("Open LOUD's download page")}</button></div>
        <p class="faint rs-small" style="margin-top:14px">${T("Installed already, in another folder?")}</p>${folderRow(true)}</div>`;
    }
    return `<div class="panel" id="loudStatus"><div class="panel-head"><span class="panel-title">${T("Your LOUD")}</span><button type="button" class="btn tiny ghost" data-loud="refresh" ${st.loading ? "disabled" : ""}>${T("Refresh")}</button></div><div class="panel-body">${body}</div></div>`;
  }
  function playPanel() {
    const s = st.s;
    if (!s || !s.available || !s.found) return "";
    const why = blocked();
    return `<div class="panel" id="loudPlay"><div class="panel-head"><span class="panel-title">${T("Play")}</span></div><div class="panel-body">
      <div class="rs-mode"><div class="rs-mode-head"><b>${T("Skirmish against LOUD's AI")}</b></div>
        <p class="muted">${T("A battle against LOUD's own AI on one of LOUD's own maps, started here with LOUD's rules and units.")}</p>
        ${mapSelect()}${oppSeg()}${factionSeg()}
        <div class="rs-row"><button type="button" class="btn primary big" data-loud="play" data-kind="skirmish" ${why || st.busy || !mapChoice() ? "disabled" : ""}>${T(st.busy === "skirmish" ? "Starting…" : "Start skirmish")}</button></div></div>
      <div class="rs-mode"><div class="rs-mode-head"><b>${T("LOUD's own menus")}</b></div>
        <p class="muted">${T("Opens LOUD's own main menu and lobby, with everything LOUD has: its own skirmish screen, options and mods.")}</p>
        <div class="rs-row"><button type="button" class="btn" data-loud="play" data-kind="menu" ${why || st.busy ? "disabled" : ""}>${T(st.busy === "menu" ? "Starting…" : "Open LOUD")}</button></div></div>
      ${why && !st.busy ? note(why, "warn") : ""}${st.startError ? note(["Could not start LOUD: {x}", { x: st.startError }], "bad") : ""}
      <p class="faint rs-small">${T("Skirmish only for now: Reforged's online games and its server are not used in LOUD mode. LOUD keeps its own game profile, so your Reforged settings stay as they are.")}</p>
      <p class="faint rs-small" data-loud-slow="1">${T("LOUD is a big game and starts slowly: after you press a button its window can stay dark for a minute or more. Wait for it, it has not crashed.")}</p>
    </div></div>`;
  }
  // (117, 2026-12-26: players looked for the LOUD AI on this tab and thought it needs LOUD installed; the game has it by itself)
  function aiPanel() {
    if (!H.loudAi || !H.loudAi.offered()) return "";
    return `<div class="panel" id="loudAiOnly"><div class="panel-head"><span class="panel-title">${T("Only LOUD's AI? It needs no install")}</span></div><div class="panel-body">
      <p class="muted" style="margin:0">${T("The AI from LOUD is part of Reforged. Pick AI: LOUD as an opponent in Skirmish or in an online lobby; this tab is for LOUD's own units, rules and maps.")}</p>
      <div class="rs-row"><button type="button" class="btn" data-loud="aionly">${T("Play against AI: LOUD")}</button></div></div></div>`;
  }
  function aboutPanel() {
    return `<div class="panel" id="loudAbout"><div class="panel-head"><span class="panel-title">${T("About LOUD")}</span></div><div class="panel-body">
      <p class="muted" style="margin:0 0 8px">${T("LOUD is a complete reworking of Forged Alliance by the LOUD Project: its own AI, units and rules, played here on Reforged's 64-bit engine.")}</p>
      <p class="muted" style="margin:0 0 8px">${T("It runs from your own LOUD install. Reforged does not host, copy or change any of LOUD, and charges nothing for it.")}</p>
      ${creditLine()}</div></div>`;
  }
  function view() {
    const head = H.pageHead("LOUD mode", T("Play LOUD's AI, units and rules, from your own LOUD install, on Reforged's 64-bit engine."));
    return `${head}<div class="rs-grid" data-loud-page>
      <div class="rs-col">${aiPanel()}${statusPanel()}${playPanel()}</div>
      <div class="rs-col">${aboutPanel()}</div></div>`;
  }

  // ---- clicks ----
  function onClick(e) {
    const t = e.target.closest ? e.target.closest("[data-loud]") : null;
    if (!t || !H) return false;
    const a = t.dataset.loud;
    if (a === "play") play(t.dataset.kind);
    else if (a === "dockplay") dockPlay();
    else if (a === "link") openLink();
    else if (a === "aionly") H.loudAi.play();
    else if (a === "pick") setFolder((document.getElementById("loudDir") || {}).value || "");
    else if (a === "forget") setFolder("");
    else if (a === "browse") browse();
    else if (a === "refresh") load(false);
    else if (a === "togglefolder") { st.folderOpen = !st.folderOpen; H.render(); }
    else if (a === "faction") { put("faction", t.dataset.n); H.render(); }
    else if (a === "opp") { put("opp", t.dataset.n); H.render(); }
    else return false;
    return true;
  }
  function onChange(e) {
    const t = e.target;
    if (t && t.dataset && t.dataset.loudChange === "map") { put("map", t.value); H.render(); }
  }
  function init(hooks) {
    H = hooks;
    document.addEventListener("click", (e) => { if (onClick(e)) e.stopPropagation(); }, true);
    document.addEventListener("change", onChange, true);
  }

  // The words written in English above: ru.json must have each (the tests read these lists)
  const WORDS = [
    "LOUD mode", "Play LOUD's AI, units and rules, from your own LOUD install, on Reforged's 64-bit engine.",
    "Only LOUD's AI? It needs no install", "The AI from LOUD is part of Reforged. Pick AI: LOUD as an opponent in Skirmish or in an online lobby; this tab is for LOUD's own units, rules and maps.", "Play against AI: LOUD",
    "Your LOUD", "Refresh", "Loading…", "LOUD mode isn't available in this copy.", "This game build has no LOUD mode.",
    "LOUD is installed", "LOUD is installed, can't start yet", "Choose another folder", "Your LOUD folder:", "Your LOUD's fingerprint:",
    "LOUD has its own AI, units and rules. Reforged can start your own install of it on its 64-bit engine. Install LOUD from its own download first: the launcher never downloads it for you.",
    "Open LOUD's download page", "Installed already, in another folder?", "The folder LOUD is in", "Browse…", "Use this folder", "Find it again",
    "The folder you chose isn't there any more.", "The folder you chose doesn't look like LOUD's.",
    "Play", "Skirmish against LOUD's AI", "A battle against LOUD's own AI on one of LOUD's own maps, started here with LOUD's rules and units.",
    "Map", "LOUD AIs against you", "Faction", "Random", "UEF", "Aeon", "Cybran", "Seraphim", "Start skirmish", "Starting…",
    "LOUD's own menus", "Opens LOUD's own main menu and lobby, with everything LOUD has: its own skirmish screen, options and mods.", "Open LOUD",
    "LOUD's own maps folder has no map for a battle. Run LOUD's updater to fill it.", "Reading LOUD's maps. Try again in a moment.",
    "Skirmish only for now: Reforged's online games and its server are not used in LOUD mode. LOUD keeps its own game profile, so your Reforged settings stay as they are.",
    "LOUD is a big game and starts slowly: after you press a button its window can stay dark for a minute or more. Wait for it, it has not crashed.",
    "About LOUD", "LOUD is a complete reworking of Forged Alliance by the LOUD Project: its own AI, units and rules, played here on Reforged's 64-bit engine.",
    "It runs from your own LOUD install. Reforged does not host, copy or change any of LOUD, and charges nothing for it.",
    CREDIT, "LOUD's own page",
    "LOUD isn't found yet.", "Can't start yet", "LOUD isn't found yet", "Ready to play", "Play LOUD",
    "The game isn't installed yet: use the button at the bottom first.", "A game is running. Close it first.",
    "Opening LOUD's menus…", "Starting the game…", "Opened in a browser, so nothing starts.", "The link could not be opened.",
    "LOUD's folder saved", "The launcher finds LOUD by itself again",
  ];
  const PATTERNS = ["Could not start LOUD: {x}", "Against {#n} LOUD AI"];

  return { init, view, enter, dock, WORDS, PATTERNS, CREDIT, state: st, blocked };
})();
