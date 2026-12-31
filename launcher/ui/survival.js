// Reforged Survival, the launcher's tab (launcher 0.23.0, builder rsurv1, 2026-12-20). The mode itself is in the game (ui/data/reforged/rsurv*.lua, game
// build ui-76); the server's side is server 0.8.0 (server/src/survival.rs: the weekly seed, results with their replay, the boards); the program's
// side is src-tauri/src/survival.rs (survival_get, survival_launched, survival_state, survival_send, survival_forget, survival_replay_get).
//
// The page: Play Ranked (this week's seed, from the server), Practice (Easy, Hard), the rules in short, the player's own best, this week's board
// and the all-time board (top 100, the player's own place marked, Watch for a kept replay). A game starts straight from here: one human army in
// the middle of Reforged Survival: Crater and one AI slot (which the mode turns into the wave army), the mode's options, a Victory option that
// is not sandbox, no mods. When the game ends the program reads the game's log for its result line, copies the game's own replay, and a Ranked
// result is sent with it; the page shows the server's answer (or its refusal in its own words).
// Needs: server 0.8.0 for the seed and the boards (an older server answers 404: "not available yet", and Practice still works); a signed-in
// account for Ranked only; the game build that has the mode (SINCE). app.js gives this file its hooks once (Survival.init); i18n.js puts ru.json's
// words in place of the English ones written here (WORDS and PATTERNS list them).
// The wave tables (2026-12-30, game build ui-110): 1 = the old waves, 2 = the new ones (the next wave comes by the clock). The server says which one
// this week's Ranked is played on (none said: the old ones); Practice has a choice from ui-110 on, the new ones unless picked otherwise. The boards
// never mix them: in a week on the new waves there is a third board, "All time, old waves".
window.Survival = (() => {
  const esc = (s) => String(s == null ? "" : s).replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);
  let H = null;   // hooks: { S, Api, toast, render, plainError, go, mapOf, engineOf, launchKind, installed, gameBuild, buildNo, refreshMaps, loc, defaultColors }
  const SINCE = 76;                       // the first game build that has the mode
  const MAP = "reforged_survival_crater"; // the map's name in the vault, without its version
  const KEY_FACTION = "sc64.rsurv.faction";
  const KEY_COLOUR = "sc64.rsurv.colour"; // [surv47] (a player: his icons were hard to see on blue ground)
  const TABLES_SINCE = 110;               // the first game build that has the new waves
  const KEY_WAVES = "sc64.rsurv.waves";   // Practice's waves: "old", else the new ones
  const KEY_PRACTICE = "sc64.rsurv.practice";  // (0.23.1: the Practice difficulty last started on this tab; the footer Play uses it)

  const st = {
    seed: null,          // the server's { week, seed, starts, ends, now, ... }
    seedAt: 0,           // when it was read (ms), for the clock
    seedError: "",       // why there is none (the server's words)
    unavailable: false,  // the server has no such routes (older than 0.8.0)
    boards: { week: null, all: null, old: null },
    boardError: { week: "", all: "", old: "" }, meError: "",
    me: null,
    tab: "week",
    rules: 0,            // "How it plays": the wave table picked there (0: this week's)
    runs: [],            // the games started here: the program's records, newest first
    running: false,      // a game of this copy runs now
    loaded: false, loading: false,
    sending: {},         // record id -> true while its result is being sent
    installing: false, installError: "",
    busy: "",            // "ranked" | "easy" | "hard" while a game is being started
    startError: "",
    watching: 0,         // a run's number while its replay is being fetched
  };

  // The words this file writes in English: ru.json must have each. PATTERNS: the ones with a number or a name in them.
  const WORDS = [
    "Reforged Survival", "Hold the dome against waves that grow every round. One player, one commander, no allies.",
    "Play", "Play Ranked", "Practice", "Easy", "Hard", "Weekly challenge", "Ranked", "Faction", "Colour", "Random", "UEF", "Aeon", "Cybran", "Seraphim",
    "Everyone plays the same waves this week: the same seed, any faction. Your result goes on the boards with its replay.",
    "Not ranked and nothing is sent. The waves follow how you are doing: softer on Easy, harder on Hard. Strategic missiles are allowed.",
    "A new seed every Monday at 00:00 UTC.", "Seed", "Week", "Players",
    "Ranked needs a sign-in: it gets this week's seed from the server and sends your result. Practice works without one.",
    "Sign in", "Ranked needs the game server. This copy has none set up. Practice works.",
    "This server has no Reforged Survival boards yet (it needs server 0.8.0). Practice works; Ranked and the boards come with the server's update.",
    "The game server can't be reached. Practice works; Ranked needs it for this week's seed.", "Try again",
    "The map Reforged Survival: Crater isn't in your maps yet.", "Get the map from the vault", "Getting the map…", "You have the map now.",
    "Sign in to get the map from the vault, or put it in Reforged's maps folder by hand.",
    "The vault has no Reforged Survival: Crater yet.", "The game isn't installed yet: use the button at the bottom first.",
    "A game is running. Close it first.", "Starting…", "Starting the game…",
    "Ranked can't start without this week's seed.", "How it plays",
    "You start in the middle of a dark map under a dome, with four mass extractors.",
    "Build while the dome is up. When it drops, a wave comes out of the dark from every side.",
    "Every wave has a time limit; when it runs out the dome closes and what is left of the wave is destroyed. Ranked can't be paused.",
    "Destroy every enemy and the dome comes back a little bigger, taking in 1 to 4 more mass points.",
    "Anything still outside the dome when it closes is destroyed. The Recall button sends your units home.",
    "The run ends when your commander dies. Rank: most rounds, then the shortest time, then the score.",
    "You can't build radar, sonar, map-revealing buildings, the Paragon, tier 2 and 3 mass fabricators or the biggest guns; in Ranked no nuke launchers either.",
    "With friends: host an online or LAN game as usual and pick a survival map.",
    "Your best", "This week", "All time", "Rank", "Rounds", "Time", "Score", "Player", "Watch", "Nothing yet. Play a Ranked run.",
    "Leaderboard", "Top 100, best run of each player. A run that is in the top keeps its replay, and you can watch it.",
    "Loading…", "Nobody has a run yet this week.", "Nobody has a run yet.", "Your place", "Refresh",
    "You", "Last run", "Practice run", "Ranked run", "The game is running. The result shows here when the run ends.",
    "Sending your result…", "Sent.", "A new best this week.", "A new best of all time.", "Not sent: Practice runs are not ranked.",
    "The game closed before the run was over, so there is no result.", "You left before your commander died: the rounds cleared so far count.", "Sent again.", "Send again", "Dismiss",
    "Could not send it:", "Sign in to send this result.", "The result is kept and will go once you are signed in.",
    "Your result is kept here and will go when the server can be reached.",
    "Opening the replay…", "Fetching the replay…", "Install the map to watch it.",
    "Play Survival", "Get the map", "Reforged Survival needs its map",
    "Your run", "Best this week", "Best of all time", "Last Ranked run", "The game server can't be reached. Try again in a moment.",
    "Waves", "New waves", "Old waves", "All time, old waves", "Best of all time, old waves", "Ranked can't be paused.",
    "This week is still played on the old waves. The new ones start on Monday.",
    "Build while the dome is up. After four minutes it drops and the first wave comes out of the dark.",
    "The waves come by the clock, whether the last one is dead or not. The pauses get shorter every round until there are none (Hard: from round 10, Ranked: 12, Easy: 18).",
    "Destroy every enemy before the next wave and the dome comes back until then. Otherwise it stays down and your buildings outside its new edge are lost.",
    "From round 8 on nobody can tell what comes: mixed factions, land and air, any experimental, and special waves. Every game is different; in Ranked everybody has the same waves for a week.",
    "In a long game the enemy builds heavy artillery and missile launchers. You are told where and when they fire. Destroy them, or use shields and strategic missile defence. While one stands the dome stays open.",
    "The run ends when your commander dies. Rank: most rounds, then the longest time, then the score.",
  ];
  // The server's sentences about the waves (server/src/survival.rs): these are translated too
  const SERVER_WORDS = [
    "This week's Ranked is played on new waves. Update the launcher and the game first (game build ui-110 or later).",
    "That run was played on other waves than this week's.",
  ];
  const PATTERNS = [
    "This week's Ranked needs game build ui-{#n} or later. Update the game first.",
    "Needs game build ui-{#n} or later. This copy has {x}.", "{#n} rounds", "{#n} round", "Week {#n}", "Seed {#n}", "{#n} players", "{#n} player",
    "Could not start it: {x}", "{x} survived {#n} rounds", "This week: place {#n}", "All time: place {#n}", "Place {#n} of {#m}", "{#n} rounds in {x}",
    "Round {#n}", "{#n} points",
  ];

  const signedIn = () => !!(H && H.S.online && H.S.online.configured && H.S.online.user);
  const configured = () => !!(H && H.S.online && H.S.online.configured);
  const me = () => (H && H.S.online && H.S.online.user) || "";
  const loc = () => (H && H.loc ? H.loc() : []);
  const fmtTime = (sec) => {
    sec = Math.max(0, Math.round(sec || 0));
    const h = Math.floor(sec / 3600), m = Math.floor((sec % 3600) / 60), s = sec % 60;
    return h ? `${h}:${String(m).padStart(2, "0")}:${String(s).padStart(2, "0")}` : `${m}:${String(s).padStart(2, "0")}`;
  };
  const verOf = (folder) => { const m = /\.v(\d+)$/i.exec(folder || ""); return m ? +m[1] : 0; };
  const baseOf = (folder) => String(folder || "").toLowerCase().replace(/\.v\d+$/, "");
  // The Crater the game has: the newest version in the player's maps, or the one inside the game build (game ui-77 and later:
  // it comes with the game and is always there, so there is nothing to get from the vault; app.js builtinMaps lists what a
  // build has, and none for an older game, where this stays as it was). A newer one in the player's maps still wins.
  const crater = () => {
    const own = (H.S.maps || []).filter((m) => baseOf(m.folder) === MAP).sort((a, b) => verOf(b.folder) - verOf(a.folder))[0] || null;
    const built = (H.builtinMaps ? H.builtinMaps() : []).filter((m) => baseOf(m.folder) === MAP).sort((a, b) => verOf(b.folder) - verOf(a.folder))[0] || null;
    return built && (!own || verOf(built.folder) >= verOf(own.folder)) ? built : own;
  };
  const faction = () => { try { const v = parseInt(localStorage.getItem(KEY_FACTION), 10); return v >= 0 && v <= 4 ? v : 0; } catch { return 0; } };
  const setFaction = (n) => { try { localStorage.setItem(KEY_FACTION, String(n)); } catch { /* private mode */ } };
  // the player's colour: one of the Skirmish page's first twelve; the enemy takes the first other one
  const colourList = () => (H.defaultColors || [1, 2]).slice(0, 12);
  const colour = () => { const l = colourList(); try { const v = parseInt(localStorage.getItem(KEY_COLOUR), 10); return l.includes(v) ? v : l[0]; } catch { return l[0]; } };
  const setColour = (n) => { try { localStorage.setItem(KEY_COLOUR, String(n)); } catch { /* private mode */ } };
  const lastPractice = () => { try { return localStorage.getItem(KEY_PRACTICE) === "hard" ? "hard" : "easy"; } catch { return "easy"; } };
  const setPractice = (m) => { try { localStorage.setItem(KEY_PRACTICE, m === "hard" ? "hard" : "easy"); } catch { /* private mode */ } };
  const hasTables = () => H.buildNo() >= TABLES_SINCE;
  const waves = () => { try { return localStorage.getItem(KEY_WAVES) === "old" ? 1 : 2; } catch { return 2; } };
  const setWaves = (n) => { try { localStorage.setItem(KEY_WAVES, n === 1 ? "old" : "new"); } catch { /* private mode */ } };
  const weekTable = () => (st.seed && st.seed.table) || 1;
  const wavesName = (n) => (n === 2 ? "New waves" : "Old waves");
  const FACTIONS = [[0, "Random"], [1, "UEF"], [2, "Aeon"], [3, "Cybran"], [4, "Seraphim"]];
  // (an error as the page shows it: a server out of reach said so, in the page's own words (no problem window opens by itself); the server's own refusal kept as it came)
  const errLine = (e) => (!e || /^RF-\d{3}\|/.test(String(e)) || RF.isNet(e) ? T("The game server can't be reached. Try again in a moment.") : SERVER_WORDS.includes(String(e)) ? T(e) : `<span data-no-i18n>${esc(e)}</span>`);
  const pending = () => st.runs.some((r) => r.status === "playing" || r.status === "result" || (r.status === "failed" && !r.final));

  // ---- asking ----
  const answerOf = (r) => {
    if (r && r.ok) return { ok: true, v: r };
    if (r && r.unavailable) { st.unavailable = true; return { ok: false, error: r.error }; }
    return { ok: false, error: (r && r.error) || "No answer." };
  };
  async function loadServer() {
    if (!H.Api.survivalGet) return;
    if (!signedIn()) { st.seed = null; st.me = null; st.boards = { week: null, all: null, old: null }; st.seedError = ""; return; }
    const [seed, week, all, mine] = await Promise.all([
      H.Api.survivalGet("seed").catch((e) => ({ ok: false, error: String(e) })),
      H.Api.survivalGet("board", "week").catch((e) => ({ ok: false, error: String(e) })),
      H.Api.survivalGet("board", "all").catch((e) => ({ ok: false, error: String(e) })),
      H.Api.survivalGet("me").catch((e) => ({ ok: false, error: String(e) })),
    ]);
    st.unavailable = false;
    const a = answerOf(seed), b = answerOf(week), c = answerOf(all), d = answerOf(mine);
    if (a.ok) { st.seed = a.v; st.seedAt = Date.now(); st.seedError = ""; } else { st.seed = null; st.seedError = st.unavailable ? "" : a.error; }
    // (each board, and the player's own results, by itself: one that did not come stayed at "Loading…" when the other had)
    const why = (x) => (x.ok || st.unavailable ? "" : x.error);
    // (a week on the new waves: the old ones' all-time board beside)
    const o = a.ok && a.v.table === 2 ? answerOf(await H.Api.survivalGet("board", "all", null, 1).catch((e) => ({ ok: false, error: String(e) }))) : null;
    st.boardError = { week: why(b), all: why(c), old: o ? why(o) : "" };
    st.meError = why(d);
    if (b.ok) st.boards.week = b.v;
    if (c.ok) st.boards.all = c.v;
    if (!o) st.boards.old = null;
    else if (o.ok) st.boards.old = o.v;
    if (d.ok) st.me = d.v;
    if (st.unavailable) { st.boards = { week: null, all: null, old: null }; st.me = null; }
  }
  async function loadState() {
    if (!H.Api.survivalState) return [];
    const r = await H.Api.survivalState().catch(() => null);
    if (!r || !r.ok) return [];
    const before = JSON.stringify(st.runs.map((x) => [x.id, x.status]));
    st.runs = r.runs || [];
    st.running = !!r.running;
    return JSON.stringify(st.runs.map((x) => [x.id, x.status])) !== before ? st.runs : [];
  }
  // A Ranked result waiting is sent at once (when the player is signed in); one that could not go because the connection failed goes again
  async function autoSend() {
    for (const r of st.runs) {
      if (st.sending[r.id] || !signedIn()) continue;
      if (!(r.mode === "ranked" && (r.status === "result" || (r.status === "failed" && !r.final)))) continue;
      if (r.status === "failed" && st.retried && st.retried[r.id] && Date.now() - st.retried[r.id] < 60000) continue;
      await sendRun(r.id, true);
    }
  }
  async function sendRun(id, auto) {
    if (!H.Api.survivalSend || st.sending[id]) return;
    st.sending[id] = true;
    st.retried = st.retried || {};
    st.retried[id] = Date.now();
    if (H.S.view === "survival") H.render();
    const r = await H.Api.survivalSend(id).catch((e) => ({ ok: false, error: String(e) }));
    st.sending[id] = false;
    await loadState();
    if (r && r.ok) {
      const a = r.answer || {};
      H.toast(`${window.I18N ? I18N.t("Sent.") : "Sent."} ${a.rank_week ? (window.I18N ? I18N.t("This week: place {#n}", { n: a.rank_week }) : `This week: place ${a.rank_week}`) : ""}`.trim(), 6000);
      await loadServer();
    } else if (!auto && r) {
      H.toast(H.plainError(r.error, "Not sent."), 6000);
    }
    if (H.S.view === "survival") H.render();
  }
  async function refresh(quiet) {
    if (st.loading) return;
    st.loading = true;
    if (!quiet && H.S.view === "survival") H.render();
    try {
      await Promise.all([loadServer(), loadState()]);
      st.loaded = true;
    } finally { st.loading = false; }
    if (H.S.view === "survival") H.render();
    autoSend();
  }
  function enter() {
    if (!H) return;
    refresh(false);
  }
  // The start and a timer: a game that ended, its result, its sending
  async function tick() {
    if (!H || !H.Api.survivalState || !pending()) return;
    const changed = await loadState();
    if (changed.length && H.S.view === "survival") H.render();
    if (changed.some((r) => r.status === "sent")) await loadServer();
    autoSend();
  }
  async function boot() {
    if (!H || !H.Api.survivalState) return;
    const r = await loadState();
    if (r.length || pending()) autoSend();
    setInterval(tick, 5000);
  }

  // ---- starting a game ----
  function blocked(mode) {
    const e = H.engineOf();
    if (!H.installed(e)) return "The game isn't installed yet: use the button at the bottom first.";
    if (H.buildNo() < SINCE) return ["Needs game build ui-{#n} or later. This copy has {x}.", { n: SINCE, x: H.gameBuild() || "?" }];
    if (st.running) return "A game is running. Close it first.";
    if (!crater()) return "The map Reforged Survival: Crater isn't in your maps yet.";
    if (mode === "ranked") {
      if (!configured()) return "Ranked needs the game server. This copy has none set up. Practice works.";
      if (!signedIn()) return "Ranked needs a sign-in: it gets this week's seed from the server and sends your result. Practice works without one.";
      if (st.unavailable) return "This server has no Reforged Survival boards yet (it needs server 0.8.0). Practice works; Ranked and the boards come with the server's update.";
      if (!st.seed) return st.seedError ? "The game server can't be reached. Practice works; Ranked needs it for this week's seed." : "Ranked can't start without this week's seed.";
      const need = st.seed.min_build || TABLES_SINCE;
      if (weekTable() === 2 && H.buildNo() < need) return ["This week's Ranked needs game build ui-{#n} or later. Update the game first.", { n: need }];
    }
    return "";
  }
  const say = (m) => (Array.isArray(m) ? (window.I18N ? I18N.t(m[0], m[1]) : m[0]) : window.I18N ? I18N.t(m) : m);
  async function play(mode) {
    if (st.busy) return;
    const why = blocked(mode);
    if (why) return H.toast(say(why), 5000);
    if (mode === "easy" || mode === "hard") setPractice(mode);
    const D = window.LAUNCHER_DATA;
    const map = crater();
    const seed = mode === "ranked" ? String(st.seed.seed) : "off";
    // (every option at the Skirmish page's default, then what the mode needs: the same game for every player but the faction)
    const options = Object.assign(Object.fromEntries(D.options.map((o) => [o.key, o.def])), window.LOBBY_DEFAULTS || {}, {
      ReforgedMode: "reforged", ReforgedRSurvival: "on", ReforgedRSurvivalMode: mode, ReforgedRSurvivalSeed: seed,
      Victory: "demoralization", CheatsEnabled: "false", UnitCap: "1000",
    });
    // (an older game knows no other waves than the old ones, and no such option)
    if (hasTables()) options.ReforgedRSurvivalTable = String(mode === "ranked" ? weekTable() : waves());
    delete options.RestrictedCategories;
    const mine = colour(), theirs = colourList().find((c) => c !== mine);
    const slots = [
      { spot: 1, kind: "human", ai: "easy", faction: faction(), team: 0, color: mine },
      { spot: 2, kind: "ai", ai: "easy", faction: 3, team: 0, color: theirs },
    ];
    const e = H.engineOf();
    const config = { map: map.folder, playerName: H.S.playerName, slots, options, fullscreen: H.S.fullscreen, size: H.S.size, engine: H.S.engine, kind: H.launchKind(e), mods: [] };
    st.busy = mode; st.startError = "";
    H.render();
    const r = await H.Api.launch(config).catch((e2) => ({ ok: false, error: String(e2) }));
    st.busy = "";
    if (r && r.ok && !r.preview) {
      if (H.Api.survivalLaunched) await H.Api.survivalLaunched({ log: r.log || "", mode, seed: mode === "ranked" ? seed : "", week: mode === "ranked" ? st.seed.week : null, map: map.folder }).catch(() => {});
      st.running = true;
      await loadState();
      H.toast(say("Starting the game…"), 3000);
    } else if (r && r.preview) {
      st.startError = "";
      st.preview = { session: r.session, command: r.command };
    } else {
      st.startError = H.plainError((r && r.error) || "", "try again in a moment.");
    }
    H.render();
  }
  // (0.23.1) The footer's big button while this tab is open: it starts the mode as the tab's Practice button does (the Practice difficulty
  // last started here, Easy before any); with the map missing it does what the tab's "Get the map from the vault" does. app.js draws it.
  function dock() {
    const m = crater();
    if (!m) return { title: "Reforged Survival needs its map", sub: "The map Reforged Survival: Crater isn't in your maps yet.", label: st.installing ? "Getting the map…" : "Get the map", disabled: st.installing };
    const mode = lastPractice();
    return { title: "Ready to play", sub: ["Reforged Survival", m.name || m.folder, mode === "hard" ? "Hard" : "Easy"].join(" · "), label: st.busy ? "Starting…" : "Play Survival", disabled: !!st.busy, mode };
  }
  function dockPlay() { if (!crater()) installMap(); else play(lastPractice()); }
  // The map from the vault (the newest approved version of Reforged Survival: Crater), then the lists read again
  async function installMap() {
    if (st.installing) return;
    st.installing = true; st.installError = "";
    H.render();
    try {
      const v = await H.Api.vaultMaps(MAP);
      const hits = v && v.ok ? (v.maps || []).filter((x) => baseOf(x.folder) === MAP && x.status === "approved").sort((a, b) => verOf(b.folder) - verOf(a.folder)) : [];
      if (!v || !v.ok) st.installError = H.plainError(v && v.error, "The vault can't be reached.");
      else if (!hits.length) st.installError = "The vault has no Reforged Survival: Crater yet.";
      else {
        H.toast(say("Getting the map…"), 4000);
        const r = await H.Api.vaultMapGet(hits[0].id);
        if (!r.ok) st.installError = H.plainError(r.error, "Not got.");
        else { await H.refreshLists(); H.toast(say("You have the map now."), 3000); }
      }
    } catch (e) { st.installError = String(e); }
    st.installing = false;
    H.render();
  }
  async function watch(id) {
    if (st.watching || !H.Api.survivalReplayGet) return;
    if (!crater()) return H.toast(say("Install the map to watch it."), 4000);
    st.watching = id; H.render();
    H.toast(say("Fetching the replay…"), 3000);
    const got = await H.Api.survivalReplayGet(id, H.S.engine).catch((e) => ({ ok: false, error: String(e) }));
    st.watching = 0;
    if (!got.ok) { H.render(); return H.toast(H.plainError(got.error, "Not got."), 6000); }
    const res = await H.Api.launch({ engine: got.engine, kind: "replay", replay: got.file, game_build: H.gameForReplay ? await H.gameForReplay(got.file) : "", fullscreen: H.S.fullscreen, size: H.S.size });
    H.toast(res.ok ? say("Opening the replay…") : H.plainError(res.error, "Could not open it."), res.ok ? 2600 : 6000);
    H.render();
  }

  // ---- drawing ----
  const dome = `<svg class="rs-dome" viewBox="0 0 120 70" aria-hidden="true"><path d="M10 62a50 50 0 0 1 100 0z" fill="rgba(63,140,255,.10)" stroke="#3f8cff" stroke-width="2"/><path d="M26 62a34 34 0 0 1 68 0" fill="none" stroke="#ffc533" stroke-width="1.5" stroke-dasharray="4 3"/><circle cx="60" cy="56" r="3" fill="#ffc533"/><circle cx="48" cy="58" r="1.8" fill="#38ffb0"/><circle cx="72" cy="58" r="1.8" fill="#38ffb0"/><circle cx="60" cy="48" r="1.8" fill="#38ffb0"/><circle cx="86" cy="52" r="1.8" fill="#38ffb0" opacity=".55"/><circle cx="34" cy="52" r="1.8" fill="#38ffb0" opacity=".55"/></svg>`;
  const T = (s) => esc(s);   // (English written here; i18n.js translates it as the page is drawn)
  const fillPattern = (tpl, vars) => esc(tpl.replace(/\{#?(\w+)\}/g, (x, k) => (vars && k in vars ? vars[k] : x)));
  const note = (m, cls) => (m ? `<div class="rs-note ${cls || ""}" data-rs-note>${Array.isArray(m) ? fillPattern(m[0], m[1]) : T(m)}</div>` : "");

  function playPanel() {
    const rankedWhy = blocked("ranked"), practiceWhy = blocked("practice");
    const seed = st.seed;
    const facts = seed ? `<div class="rs-facts"><span class="tag accent">${T("Week")} <b data-no-i18n>${esc(seed.week)}</b></span><span class="tag mag">${T("Seed")} <b data-no-i18n>${esc(seed.seed)}</b></span></div>` : "";
    const mapMissing = !crater();
    const getMap = mapMissing ? (signedIn()
      ? `<div class="rs-row"><button type="button" class="btn primary" data-rs="getmap" ${st.installing ? "disabled" : ""}>${T(st.installing ? "Getting the map…" : "Get the map from the vault")}</button></div>${st.installError ? note(st.installError, "bad") : ""}`
      : note("Sign in to get the map from the vault, or put it in Reforged's maps folder by hand.")) : "";
    const facSeg = `<div class="rs-fac"><span class="lbl">${T("Faction")}</span><div class="seg" id="rsFaction">${FACTIONS.map(([n, name]) => `<button type="button" data-rs="faction" data-n="${n}" class="${faction() === n ? "on" : ""}">${T(name)}</button>`).join("")}</div></div>`;
    const paint = (window.LAUNCHER_DATA || {}).colors || [];
    const colourRow = `<div class="rs-fac"><span class="lbl">${T("Colour")}</span>${colourList().map((c) => `<button type="button" class="swatch" data-rs="colour" data-n="${c}" aria-pressed="${colour() === c}" title="${T("Colour")} ${c}" style="background:${paint[c - 1] || "#888"};${colour() === c ? "outline:2px solid #fff;outline-offset:2px" : "opacity:.75"}"></button>`).join("")}</div>`;
    const startingNote = st.busy ? note("Starting…") : "";
    const offer = rankedWhy && JSON.stringify(rankedWhy) !== JSON.stringify(practiceWhy);
    const server = st.unavailable ? "" : st.seedError && signedIn() ? `<div class="rs-row"><button type="button" class="btn tiny" data-rs="refresh">${T("Try again")}</button></div>` : "";
    return `<div class="panel rs-play"><div class="panel-head"><span class="panel-title">${T("Play")}</span><button type="button" class="btn tiny ghost" data-rs="refresh" ${st.loading ? "disabled" : ""}>${T("Refresh")}</button></div>
      <div class="panel-body">
        ${facSeg}
        ${colourRow}
        <div class="rs-mode"><div class="rs-mode-head"><b>${T("Weekly challenge")}</b><span class="tag mag">${T("Ranked")}</span></div>
          <p class="muted">${T("Everyone plays the same waves this week: the same seed, any faction. Your result goes on the boards with its replay.")}</p>
          ${facts}<p class="faint rs-small">${T("A new seed every Monday at 00:00 UTC.")}</p>${seed && weekTable() === 1 && seed.table_from === seed.week + 1 ? note("This week is still played on the old waves. The new ones start on Monday.") : ""}
          <div class="rs-row"><button type="button" class="btn mag big" data-rs="play" data-mode="ranked" ${rankedWhy || st.busy ? "disabled" : ""}>${T("Play Ranked")}</button>
            ${!signedIn() && configured() ? `<button type="button" class="btn" data-rs="signin">${T("Sign in")}</button>` : ""}</div>
          ${offer ? note(rankedWhy, "warn") : ""}${server}</div>
        <div class="rs-mode"><div class="rs-mode-head"><b>${T("Practice")}</b><span class="tag">${T("Easy")}</span><span class="tag">${T("Hard")}</span></div>
          <p class="muted">${T("Not ranked and nothing is sent. The waves follow how you are doing: softer on Easy, harder on Hard. Strategic missiles are allowed.")}</p>${hasTables() ? `
          <div class="rs-fac"><span class="lbl">${T("Waves")}</span><div class="seg" id="rsWaves">${[2, 1].map((n) => `<button type="button" data-rs="waves" data-n="${n}" class="${waves() === n ? "on" : ""}">${T(wavesName(n))}</button>`).join("")}</div></div>` : ""}
          <div class="rs-row"><button type="button" class="btn primary" data-rs="play" data-mode="easy" ${practiceWhy || st.busy ? "disabled" : ""}>${T("Easy")}</button>
            <button type="button" class="btn" data-rs="play" data-mode="hard" ${practiceWhy || st.busy ? "disabled" : ""}>${T("Hard")}</button></div>
          ${practiceWhy ? note(practiceWhy, "warn") : ""}</div>
        <p class="faint rs-small rs-timer" data-rs-timer>${T(rulesTable() === 2 ? "Ranked can't be paused." : "Every wave has a time limit; when it runs out the dome closes and what is left of the wave is destroyed. Ranked can't be paused.")}</p>
        ${getMap}${startingNote}${st.startError ? note(["Could not start it: {x}", { x: st.startError }], "bad") : ""}
      </div></div>`;
  }

  function runPanel() {
    const r = st.runs.find((x) => ["playing", "result", "sent", "failed", "done", "nores"].includes(x.status));
    if (!r) return "";
    const ranked = r.mode === "ranked";
    const res = r.result || {};
    const head = `<b>${T(ranked ? "Ranked run" : "Practice run")}</b>${!ranked ? `<span class="tag">${T(r.mode === "hard" ? "Hard" : "Easy")}</span>` : `<span class="tag mag" data-no-i18n>${T("Seed")} ${esc(r.seed)}</span>`}`;
    const nums = r.result ? `<div class="rs-nums"><div><span class="lbl">${T("Rounds")}</span><b data-no-i18n>${esc(res.rounds)}</b></div><div><span class="lbl">${T("Time")}</span><b data-no-i18n>${esc(fmtTime(res.seconds))}</b></div><div><span class="lbl">${T("Score")}</span><b data-no-i18n>${esc(res.score)}</b></div></div>` : "";
    let line = "", acts = "";
    // (a run that ended with the game, not with the commander: the mode writes the rounds cleared so far, and they count as a death's)
    const left = r.result && res.ended === "quit" && r.status !== "playing" ? note("You left before your commander died: the rounds cleared so far count.") : "";
    if (r.status === "playing") line = note("The game is running. The result shows here when the run ends.");
    else if (r.status === "result") line = signedIn() ? note("Sending your result…") : note("Sign in to send this result.", "warn") + note("The result is kept and will go once you are signed in.");
    else if (r.status === "sent") {
      const a = r.answer || {};
      line = `<div class="rs-answer" data-rs-answer><div class="rs-place"><span class="lbl">${T("This week")}</span><b data-no-i18n>${a.rank_week ? "#" + esc(a.rank_week) : "-"}</b>${a.best_week ? `<span class="tag accent">${T("A new best this week.")}</span>` : ""}</div>
        <div class="rs-place"><span class="lbl">${T("All time")}</span><b data-no-i18n>${a.rank_all ? "#" + esc(a.rank_all) : "-"}</b>${a.best_all ? `<span class="tag mag">${T("A new best of all time.")}</span>` : ""}</div></div>${note("Sent.", "ok")}`;
    } else if (r.status === "failed") {
      const connection = !r.final;
      line = `<div class="rs-note bad" data-rs-note><b>${T("Could not send it:")}</b> ${errLine(r.error)}</div>${connection ? note("Your result is kept here and will go when the server can be reached.") : ""}`;
      if (connection) acts += `<button type="button" class="btn primary tiny" data-rs="send" data-id="${esc(r.id)}" ${st.sending[r.id] ? "disabled" : ""}>${T("Send again")}</button>`;
    } else if (r.status === "done") line = note("Not sent: Practice runs are not ranked.");
    else if (r.status === "nores") line = note("The game closed before the run was over, so there is no result.");
    if (!["playing"].includes(r.status)) acts += `<button type="button" class="btn tiny ghost" data-rs="dismiss" data-id="${esc(r.id)}">${T("Dismiss")}</button>`;
    return `<div class="panel rs-last" data-rs-run="${esc(r.status)}"><div class="panel-head"><span class="panel-title">${T("Last run")}</span></div>
      <div class="panel-body"><div class="rs-mode-head">${head}</div>${nums}${left}${line}${acts ? `<div class="rs-row">${acts}</div>` : ""}</div></div>`;
  }

  // (server 0.8.4: the replay check. "verified" is true once the server's checker has played the run's replay and it holds; false while it has
  // not been played (every run from before the check, and every new one until the checker has looked at it); an older server sends neither)
  const checkTag = (e) => e.verified === true ? ` <span class="tag" title="${T("The replay of this run was played again by the server's checker and it holds.")}">${T("Checked")}</span>`
    : e.verified === false ? ` <span class="tag faint" title="${T("This run's replay has not been played by the checker yet.")}">${T("Not checked yet")}</span>` : "";
  const entryHtml = (e) => {
    const own = e.name === me();
    const watch = e.replay || own ? `<button type="button" class="btn tiny" data-rs="watch" data-run="${esc(e.run)}" ${st.watching ? "disabled" : ""}>${T("Watch")}</button>` : "";
    return `<tr class="${own ? "rs-own" : ""}" data-rs-row="${esc(e.rank)}"><td class="spot">${esc(e.rank)}</td><td>${H.nameIn(e.name)}${own ? ` <span class="tag mag">${T("You")}</span>` : ""}${checkTag(e)}</td><td class="rs-r" data-no-i18n>${esc(e.rounds)}</td><td class="rs-r" data-no-i18n>${esc(fmtTime(e.seconds))}</td><td class="rs-r" data-no-i18n>${esc(e.score)}</td><td class="rs-r">${watch}</td></tr>`;
  };
  function boardPanel() {
    const two = weekTable() === 2;
    const key = st.tab === "all" || (st.tab === "old" && two) ? st.tab : "week";
    const b = st.boards[key];
    const tabs = `<div class="seg" id="rsTabs"><button type="button" data-rs="tab" data-tab="week" class="${key === "week" ? "on" : ""}">${T("This week")}</button><button type="button" data-rs="tab" data-tab="all" class="${key === "all" ? "on" : ""}">${T("All time")}</button>${two ? `<button type="button" data-rs="tab" data-tab="old" class="${key === "old" ? "on" : ""}">${T("All time, old waves")}</button>` : ""}</div>`;
    let body;
    if (!signedIn()) body = `<div class="list-state" data-liststate="empty"><b>${T(configured() ? "Sign in" : "Ranked needs the game server. This copy has none set up. Practice works.")}</b>${configured() ? `<span>${T("Ranked needs a sign-in: it gets this week's seed from the server and sends your result. Practice works without one.")}</span><button type="button" class="btn tiny" data-rs="signin">${T("Sign in")}</button>` : ""}</div>`;
    else if (st.unavailable) body = `<div class="list-state" data-liststate="unavailable"><b>${T("This server has no Reforged Survival boards yet (it needs server 0.8.0). Practice works; Ranked and the boards come with the server's update.")}</b></div>`;
    else if (!b && st.boardError[key]) body = `<div class="list-state warn" data-liststate="unreachable" role="alert"><b>${errLine(st.boardError[key])}</b><button type="button" class="btn tiny" data-rs="refresh">${T("Try again")}</button></div>`;
    else if (!b) body = `<div class="list-state" data-liststate="loading" role="status"><span class="mp-spin" aria-hidden="true"></span>${T("Loading…")}</div>`;
    else {
      const list = b.entries || [];
      const mine = b.mine;
      const inList = mine && list.some((e) => e.rank === mine.rank && e.name === mine.name);
      const rows = list.map(entryHtml).join("") + (mine && !inList ? `<tr class="rs-gap"><td colspan="6">…</td></tr>${entryHtml(mine)}` : "");
      const head = `<div class="rs-boardhead">${key === "week" && b.week != null ? `<span class="tag accent">${T("Week")} <b data-no-i18n>${esc(b.week)}</b></span>` : ""}${key === "week" && b.seed ? `<span class="tag mag">${T("Seed")} <b data-no-i18n>${esc(b.seed)}</b></span>` : ""}${b.table ? `<span class="tag" data-rs-waves="${esc(b.table)}">${T(wavesName(b.table))}</span>` : ""}<span class="tag"><b data-no-i18n>${esc(b.total || 0)}</b> ${T("Players")}</span></div>`;
      body = `${head}${list.length ? `<table class="slots rs-board" data-rs-board="${key}"><thead><tr><th>#</th><th>${T("Player")}</th><th class="rs-r">${T("Rounds")}</th><th class="rs-r">${T("Time")}</th><th class="rs-r">${T("Score")}</th><th></th></tr></thead><tbody>${rows}</tbody></table>`
        : `<p class="faint">${T(key === "week" ? "Nobody has a run yet this week." : "Nobody has a run yet.")}</p>`}`;
    }
    return `<div class="panel rs-boardp"><div class="panel-head"><span class="panel-title">${T("Leaderboard")}</span>${tabs}</div>
      <div class="panel-body"><p class="faint rs-small">${T("Top 100, best run of each player. A run that is in the top keeps its replay, and you can watch it.")}</p>${body}</div></div>`;
  }
  function bestPanel() {
    const line = (label, e) => `<div class="rs-bestline" data-rs-best="${esc(label)}"><span class="lbl">${T(label)}</span>${e ? `<b data-no-i18n>#${esc(e.rank)}</b><span data-no-i18n>${esc(e.rounds)}</span> <span>${T("Rounds")}</span> <span data-no-i18n>${esc(fmtTime(e.seconds))}</span> <span data-no-i18n>${esc(e.score)}</span> <span>${T("Score")}</span>` : `<span class="faint">-</span>`}</div>`;
    const m = st.me;
    const body = !signedIn() || st.unavailable ? `<p class="faint">${T("Nothing yet. Play a Ranked run.")}</p>`
      : m ? line("Best this week", m.best_week) + line("Best of all time", m.best_all) + (m.best_all_old !== undefined ? line("Best of all time, old waves", m.best_all_old) : "") : `<p class="faint">${st.meError ? errLine(st.meError) : T("Loading…")}</p>`;
    return `<div class="panel"><div class="panel-head"><span class="panel-title">${T("Your best")}</span></div><div class="panel-body">${body}</div></div>`;
  }
  // The waves "How it plays" (and the line under the play buttons) speak of: the ones picked there, else this week's, else what the game plays by default
  const rulesTable = () => (hasTables() && st.rules) || (st.seed ? weekTable() : hasTables() ? 2 : 1);
  function rulesPanel() {
    const now = rulesTable();
    const pick = hasTables() ? `<div class="seg" id="rsRules">${[2, 1].map((n) => `<button type="button" data-rs="rules" data-n="${n}" class="${now === n ? "on" : ""}">${T(wavesName(n))}</button>`).join("")}</div>` : "";
    const outside = `<li>${T("Anything still outside the dome when it closes is destroyed. The Recall button sends your units home.")}</li>`;
    const wave = now === 2 ? `<li>${T("Build while the dome is up. After four minutes it drops and the first wave comes out of the dark.")}</li>
      <li>${T("The waves come by the clock, whether the last one is dead or not. The pauses get shorter every round until there are none (Hard: from round 10, Ranked: 12, Easy: 18).")}</li>
      <li>${T("Destroy every enemy before the next wave and the dome comes back until then. Otherwise it stays down and your buildings outside its new edge are lost.")}</li>
      ${outside}
      <li>${T("From round 8 on nobody can tell what comes: mixed factions, land and air, any experimental, and special waves. Every game is different; in Ranked everybody has the same waves for a week.")}</li>
      <li>${T("In a long game the enemy builds heavy artillery and missile launchers. You are told where and when they fire. Destroy them, or use shields and strategic missile defence. While one stands the dome stays open.")}</li>
      <li>${T("The run ends when your commander dies. Rank: most rounds, then the longest time, then the score.")}</li>`
      : `<li>${T("Build while the dome is up. When it drops, a wave comes out of the dark from every side.")}</li>
      <li>${T("Destroy every enemy and the dome comes back a little bigger, taking in 1 to 4 more mass points.")}</li>
      ${outside}
      <li>${T("The run ends when your commander dies. Rank: most rounds, then the shortest time, then the score.")}</li>`;
    return `<div class="panel"><div class="panel-head"><span class="panel-title">${T("How it plays")}</span>${pick}</div><div class="panel-body rs-rules">${dome}<ol>
      <li>${T("You start in the middle of a dark map under a dome, with four mass extractors.")}</li>
      ${wave}
      <li>${T("You can't build radar, sonar, map-revealing buildings, the Paragon, tier 2 and 3 mass fabricators or the biggest guns; in Ranked no nuke launchers either.")}</li></ol>
      <p class="faint">${T("With friends: host an online or LAN game as usual and pick a survival map.")}</p></div></div>`;  // (0.23.8, TODO 69)
  }
  function view() {
    const head = H.pageHead("Reforged Survival", T("Hold the dome against waves that grow every round. One player, one commander, no allies."));
    return `${head}<div class="rs-grid" data-rs-page>
      <div class="rs-col">${playPanel()}${runPanel()}${rulesPanel()}</div>
      <div class="rs-col">${boardPanel()}${bestPanel()}</div></div>${window.Playground ? Playground.view() : ""}`;  // (0.23.3, pg-launcher: the survival playground under the page, playground.js; 0.23.7: "How it plays" is Reforged Survival's, in its left column, not below the playground's list)
  }

  // ---- clicks ----
  function onClick(e) {
    const t = e.target.closest ? e.target.closest("[data-rs]") : null;
    if (!t || !H) return false;
    const a = t.dataset.rs;
    if (a === "play") play(t.dataset.mode);
    else if (a === "dockplay") dockPlay();
    else if (a === "getmap") installMap();
    else if (a === "faction") { setFaction(+t.dataset.n); H.render(); }
    else if (a === "colour") { setColour(+t.dataset.n); H.render(); }
    else if (a === "tab") { st.tab = ["all", "old"].includes(t.dataset.tab) ? t.dataset.tab : "week"; H.render(); }
    else if (a === "waves") { setWaves(+t.dataset.n); H.render(); }
    else if (a === "rules") { st.rules = +t.dataset.n; H.render(); }
    else if (a === "refresh") refresh(false);
    else if (a === "signin") H.go("multiplayer");
    else if (a === "watch") watch(+t.dataset.run);
    else if (a === "send") sendRun(t.dataset.id, false);
    else if (a === "dismiss") { H.Api.survivalForget(t.dataset.id).then(() => loadState()).then(() => H.render()); }
    else return false;
    return true;
  }
  function init(hooks) {
    H = hooks;
    document.addEventListener("click", (e) => { if (onClick(e)) e.stopPropagation(); }, true);
    boot();
  }
  return { init, view, enter, refresh, WORDS, SERVER_WORDS, PATTERNS, SINCE, state: st, crater, blocked, faction, dock };
})();
