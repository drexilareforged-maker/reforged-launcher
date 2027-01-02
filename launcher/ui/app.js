// Supreme Commander Reforged launcher: views and state. Plain script, no build step (it runs in Tauri's webview and
// in a browser). Written 2026-11-27; the game-launcher look of 2026-11-30 (requested: the look of a real game's
// launcher): a title bar of its own, the pages, and a dock with the one big button (Play, Launch, or Continue for an
// update or a download).
(() => {
  const D = window.LAUNCHER_DATA;
  const $ = (sel, root = document) => root.querySelector(sel);
  const esc = (s) => String(s ?? "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));
  const store = {
    get: (k, d) => { try { const v = localStorage.getItem("sc64." + k); return v === null ? d : JSON.parse(v); } catch { return d; } },
    set: (k, v) => { try { localStorage.setItem("sc64." + k, JSON.stringify(v)); } catch { /* private mode */ } },
  };
  // ---- the project's pages (requested: these pages as buttons in the launcher and on the About page with
  // a request for tips, and a small reminder in the launcher to support the project): D.links, opened
  // by the Rust side from launcher/online.json's own list (open_link), so a page can only name one of them ----
  const LINK_ICONS = {
    kofi: `<svg viewBox="0 0 24 24"><path d="M4 9h12v5a5 5 0 0 1-5 5H9a5 5 0 0 1-5-5z"/><path d="M16 11h1.5a2.5 2.5 0 0 1 0 5H16"/><path d="M8 4.5v2M12 4.5v2"/></svg>`,
    patreon: `<svg viewBox="0 0 24 24"><path d="M12 20s-7-4.4-7-10a4 4 0 0 1 7-2.6A4 4 0 0 1 19 10c0 5.6-7 10-7 10z"/></svg>`,
    boosty: `<svg viewBox="0 0 24 24"><path d="M13 3 5 13.5h6L10 21l9-11h-6.5z"/></svg>`,  // (a bolt of our own drawing; the owner's Boosty page, 2027-01-01)
    discord: `<svg viewBox="0 0 24 24"><path d="M4 5h16v10H10l-6 4z"/><path d="M9 10h.01M12 10h.01M15 10h.01"/></svg>`,
    youtube: `<svg viewBox="0 0 24 24"><rect x="3" y="5" width="18" height="14" rx="3"/><path d="M10 9.2l5 2.8-5 2.8z"/></svg>`,
  };
  async function openLink(key) {
    if (!Api.openLink) return;
    const r = await Api.openLink(key).catch((e) => ({ ok: false, error: String(e) }));
    if (r && r.ok === false) toast(plainError(r.error, "That page could not be opened."), 4000);
  }
  // The support reminder: 20 s after the launcher opens, at most once every three days. Since 0.17.0-test.3 a row of
  // its own under the title bar that pushes the page down, so it covers nothing. Its X hides it until next time;
  // "Don't show again" for good (both kept in this PC's launcher storage).
  const REMIND_EVERY = 3 * 24 * 3600 * 1000;
  function supportReminder() {
    if (store.get("supportNever", false) || Date.now() - store.get("supportShownAt", 0) < REMIND_EVERY) return;
    if (document.getElementById("supportDrop") || !(D.links || []).length) return;
    // (launcher 0.23.2, loud2: nothing about money on the LOUD mode tab, so no tip ask while it is open; a suppressed
    //  reminder is not counted as shown, so its every-three-days timing is unchanged)
    if (noMoney()) return;
    store.set("supportShownAt", Date.now());
    const el = document.createElement("div");
    el.id = "supportDrop";
    el.className = "support-drop";
    el.setAttribute("role", "status");
    el.innerHTML = `<div class="support-drop-body"><span class="support-drop-icon">${LINK_ICONS.patreon}</span>
        <span class="support-drop-text">Reforged is free. Tips pay for the online server.</span>
        <button type="button" class="btn mag tiny" data-link="kofi" data-support="hide">Tip on Ko-fi</button>
        <button type="button" class="btn tiny" data-link="patreon" data-support="hide">Patreon</button>
        <button type="button" class="btn tiny" data-link="boosty" data-support="hide">Boosty</button>
        <button type="button" class="support-drop-never" data-support="never">Don't show again</button>
        <button type="button" class="support-drop-close" data-support="hide" title="Hide" aria-label="Hide"><svg viewBox="0 0 24 24"><path d="M7 7l10 10M17 7 7 17"/></svg></button></div>`;
    document.querySelector(".app").appendChild(el);
    el.classList.add("show");
  }
  // (nothing about money beside work that others gave for no money: the LOUD mode tab, and every page that names M28 as it is drawn: a
  // battle or a lobby with one of its AIs, the credits, the patch notes, a replay. Not counted: a menu's choices nobody has made, chat,
  // and the older news of the Reforged AI "with ideas from M28AI", which is ours)
  const m28Named = () => {
    const v = $("#view");
    if (!v || S.view === "chat" || !v.textContent.includes("M28")) return false;
    const w = document.createTreeWalker(v, NodeFilter.SHOW_TEXT);
    while (w.nextNode()) {
      const p = w.currentNode.parentElement;
      if (/\bM28/.test(w.currentNode.data.replace(/(ideas from|идеями из) M28AI/g, "")) && (p.tagName !== "OPTION" || p.selected) && !p.closest(".chat-log")) return true;
    }
    return false;
  };
  const noMoney = () => S.view === "loud" || m28Named();
  // (a page's parts are also drawn again on their own, a list that came or a game picked: the bar's links and the tip ask follow)
  let moneyOff = false, moneyLook = 0;
  new MutationObserver(() => { if (!moneyLook) moneyLook = setTimeout(() => { moneyLook = 0; if (noMoney() !== moneyOff) drawDock(); }, 50); })
    .observe($("#view"), { childList: true, subtree: true, characterData: true });
  function supportHide(never) {
    if (never) {
      store.set("supportNever", true);
      toast("It won't show again. The links stay at the bottom of every page and on the About page.", 4500);
    }
    // (0.17.0-test.3: a row of the window's own, so it goes at once and the page moves back up)
    const el = document.getElementById("supportDrop");
    if (el) el.remove();
  }
  // (new armies' colours, the original game's ten first, LAUNCHER_DATA.colors: blue, red, green, gold, violet, sea green,
  // ...; then the free ones, ours among them; TODO 192: black, 7, last: only when all the others are taken)
  const DEFAULT_COLORS = [3, 1, 2, 4, 10, 9, 5, 8, 6, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 7];
  const TITLES = { home: "Home", play: "Skirmish", multiplayer: "Multiplayer", chat: "Chat", players: "Players", replays: "Replays", maps: "Map Vault", mods: "Mod Vault", units: "Units", survival: "Reforged Survival", campaign: "Campaign", loud: "LOUD mode", settings: "Settings", hotkeys: "Hotkeys", about: "About", patch: "Patch notes", credits: "Credits" };
  // The one engine games start on (requested: the engine fixed, with no choice offered): our own build.
  // There is no picker; other manifests (a developer's PC has some) are never offered.
  const ENGINE = "fa-remaster-fork";
  // (the game's window: Settings, Display, and the first-start card)
  const GAME_SIZES = ["1600x900", "1920x1080", "2304x1253", "2560x1440", "3440x1440", "3840x2160"];

  const S = {
    view: "home",
    install: null, engines: [], maps: [], mods: [], replays: [], saves: [], logs: [], content: [], logos: {},
    playerName: store.get("playerName", "Commander"),
    lan: null, net: null, joinAddr: store.get("joinAddr", ""),
    engine: ENGINE,
    map: store.get("map", "SCMP_009"),
    options: Object.assign(Object.fromEntries(D.options.map((o) => [o.key, o.def])), store.get("options", {})),
    slots: store.get("slots", null),
    // (spectating: no slot is the player's, who watches every army as an observer; by request)
    spectate: store.get("spectate", false),
    // (online play, step 6: the server's view of this copy; its open lobbies; the vault; an update there is)
    rp: null, rpMore: 60,  // (0.23.14: the window on one replay; how many of this PC's replays show as cards)
    online: null, onlineLobbies: null, vault: null, update: null, updating: "", contentBusy: "",
    hostLocked: store.get("hostLocked", false), hostName: store.get("hostName", ""), kickReason: store.get("kickReason", ""), paint: null, swapFrom: null,
    fullscreen: store.get("fullscreen", false),
    size: store.get("size", "1920x1080"),
    // (U2, 2026-12-11: the map lists' filters, kept on this PC: size (a km, and exactly / at least / at most), official or custom
    // maps, old versions hidden; the search text is not kept)
    // (pg-launcher, 0.23.3: `type`: Standard, Survival, Tower defence, Versus, Scripted or All types, see MAP_TYPES; Standard until the player chooses)
    filter: Object.assign({ q: "", players: 0, size: 0, sizeCmp: "eq", kind: "all", hideOld: true, type: "standard" }, store.get("mapFilter", {}), { q: "" }),
    // (pg-launcher, 0.23.3: what the player picked of each map's own options, by the map's name without its version: { name: { key: value } }; a value is typed as the map's file types it)
    mapOpts: store.get("mapOpts", {}),
    showRes: store.get("showRes", true), bigMap: false,
    mpMore: false,  // (the Multiplayer page's "Direct connect and troubleshooting", kept open across redraws)
    // (launcher 0.12.0: players and ratings; the connection test; live games; the vault's search; the map vault; local
    // mutes; Discord; the notice before maintenance)
    me: null, players: null, playerSearch: "", profile: null, profileData: null, reportFor: null, reportText: "", adminReports: null,
    // (TODO 294: the replays on a player's page; the places a player's page was opened from, the last one last)
    pr: null, back: [],
    netCheck: null, hostCheck: false, status: null, live: null, liveError: "", liveDelay: 0,
    vaultFilter: Object.assign({ q: "", player: "", map: "", days: 0, min_minutes: 0, scope: "mine", from: "", to: "", page: 0 }, store.get("vaultFilter", {})),
    mapTab: "vault", modTab: "vault", vaultMaps: null, vaultAdmin: false, vaultMapSearch: "", vmFilter: { players: 0, size: 0 }, vaultPreviews: {}, share: null,
    mutedNames: store.get("mutedNames", []), hideModded: store.get("hideModded", false), discord: null, notice: null,
    // (launcher 0.20.1, PR-15: Settings > Import settings from another client; keyimport.js)
    keyImport: KeyImport.newState(),
    // (launcher 0.21.2, PR-151: Settings > Back up and restore my settings; settingsbackup.js)
    sbk: SettingsBackup.newState(),
    // (launcher 0.13.0)
    friends: null, friendDraft: "", queue: null, presets: store.get("presets", []), presetDraft: "", crash: null, forgot: false, chatSeen: 0,
    // (launcher 0.17: the Multiplayer page's tab, search, filters, sort and grid or list, kept on this PC; the game picked
    // and what the server says of it (mpViews, server 0.7.1); the host's form open; the list browsed from a lobby; the
    // lobby list's last error, when the server can't be reached; the 1v1 queue's size)
    mp: Object.assign({ tab: "custom", q: "", sort: "players", layout: "grid", hideFull: false, hideOther: false, hidePlaying: false, friendsOnly: false }, store.get("mp", {})),
    mpSel: null, mpViews: {}, mpViewOld: false, mpHost: false, mpBrowse: false, lobbiesError: "", queueInfo: null,
    // (lobby6, PR-109: the "Other games" panel in a lobby's page, shown or put away; kept on this PC)
    lobbyGames: store.get("lobbyGames", true),
    // (launcher 0.18.0: the mod vault's list, and its one download's state)
    modVault: null, modJob: null,
  };

  // (a catalog's own path under launcher/cache; the desktop app gives a whole address, its sc64cache scheme)
  // (0.23.3: a picture that is the launcher's own, ui/media/..., as a playground map built into the game has)
  // (TODO 360) the place of a picture that is not there: for a generated map, the die with three maps on it
  const dieCls = (folder, m) => ((m && m.generated) || isGen(folder) ? " gen-die" : "");
  const preview = (m) => (m && m.preview ? (/^([a-z][a-z0-9+.-]*:|media\/)/i.test(m.preview) ? m.preview : "../cache/" + m.preview) : "");
  // (0.23.1, game ui-77: the map for survival is built in) Maps that come inside the game build itself
  // (releases/play/data/maps, which the game mounts at /maps before the player's own maps folder): a game build ui-<since> or
  // later has each, so none is fetched from the vault or asked of a lobby's host, and one the player also has from the vault
  // is the same files. They are found by mapOf, not put in the lists (the catalog is of the folders on disk). An older game
  // build has none of them: nothing changes there.
  // (pg-launcher, 0.23.3, game ui-82: the survival playground's maps are built in too; playground.js lists them from playground-data.js,
  // `listed`: the Skirmish and lobby lists show them under their Type, with their own options)
  const BUILTIN_MAPS = [{ folder: "reforged_survival_crater.v0002", name: "Reforged Survival: Crater", since: 77, players: 2, size: "20 km", km: 20, kind: "survival", listed: true,
    preview: "media/playground/reforged_survival_crater.jpg", scenario: "/maps/reforged_survival_crater.v0002/reforged_survival_crater_scenario.lua" }];
  const builtinMaps = () => {
    const list = BUILTIN_MAPS.concat(window.Playground ? Playground.builtins() : []).filter((b) => buildNo() >= b.since).map((b) => Object.assign({ source: "builtin", builtin: true, preview: null, spots: null }, b));
    return window.MapScenarios ? MapScenarios.note(list) : list;  // (the battle's session names the map's own scenario file)
  };
  const mapOf = (folder) => S.maps.find((m) => m.folder === folder) || builtinMaps().find((m) => m.folder === folder) || missionMap(folder);
  // (coop.js: a campaign mission as the pages know a map: its name and picture; it is in no list of maps)
  const missionMap = (folder) => (window.Coop ? Coop.asMap(folder) : undefined);
  // (vault5, 0.22.3) A map's picture is the whole map, square (a map that is not square sits in the middle, its long side
  // filling the picture). A map that is played in a smaller playable area (the catalog's "area": x0, z0, x1, z1 in map
  // units, as the start markers are) is shown CROPPED to that area, as any normal map is, and every marker (start, mass,
  // hydrocarbon) is put in the cropped picture: mapView gives the window, picAttrs the picture's crop, markAt a point's
  // place in the box that holds it. A map with no such area is drawn as before.
  function mapView(m) {
    if (!m || !m.size || !Array.isArray(m.area) || m.area.length !== 4) return null;
    const [w, h] = m.size, [x0, z0, x1, z1] = m.area, L = Math.max(w, h), pw = x1 - x0, ph = z1 - z0;
    if (!(w > 0 && h > 0 && pw > 0 && ph > 0)) return null;
    return { w, h, L, x0, z0, pw, ph, s: Math.max(pw, ph) };
  }
  function picAttrs(m) {
    const v = mapView(m);
    if (!v) return "";
    const f = (a) => (a * 100).toFixed(3);
    const l = ((v.L - v.w) / 2 + v.x0) / v.L, t = ((v.L - v.h) / 2 + v.z0) / v.L, r = ((v.L - v.w) / 2 + v.x0 + v.pw) / v.L, b = ((v.L - v.h) / 2 + v.z0 + v.ph) / v.L;
    // (clip-path: object-view-box does not clip what lies outside the box where a picture sits in a bigger one, the bars of a
    // playable area that is wider than it is high; the clip keeps the picture to the strip)
    const cx = ((v.s - v.pw) / 2 / v.s) * 100, cy = ((v.s - v.ph) / 2 / v.s) * 100;
    return ` class="cropped" style="object-view-box: inset(${f(t)}% ${f(1 - r)}% ${f(1 - b)}% ${f(l)}%); object-fit: contain; clip-path: inset(${cy.toFixed(3)}% ${cx.toFixed(3)}%)"`;
  }
  // (a point of the map: its place in the picture's box in per cent; inside is false when it lies outside the playable
  // area, which the cropped picture does not show; with strict false it is held at the picture's edge)
  function markAt(m, x, z, strict) {
    const v = mapView(m);
    const [w, h] = m.size, L = Math.max(w, h);
    if (!v) return { left: (((L - w) / 2 + x) / L) * 100, top: (((L - h) / 2 + z) / L) * 100, inside: true };
    const inside = x >= v.x0 && x <= v.x0 + v.pw && z >= v.z0 && z <= v.z0 + v.ph;
    const cl = (a, lo, hi) => (strict ? a : Math.min(Math.max(a, lo), hi));
    const left = ((cl(x, v.x0, v.x0 + v.pw) - v.x0 + (v.s - v.pw) / 2) / v.s) * 100, top = ((cl(z, v.z0, v.z0 + v.ph) - v.z0 + (v.s - v.ph) / 2) / v.s) * 100;
    return { left, top, inside };
  }
  // (launcher 0.18.3: words shown outside the page, in the launcher's language; i18n.js does the page itself)
  const tr = (s, v) => (window.I18N ? window.I18N.t(s, v) : s);
  const toast = (msg, ms = 2600) => { const t = $("#toast"); t.textContent = msg; t.classList.add("show"); clearTimeout(t._h); t._h = setTimeout(() => t.classList.remove("show"), ms); };
  // (2026-12-08: a button's work that fails says so. The Campaign buttons' launch threw in the page, unseen, and the
  // player saw nothing happen: an error the page does not catch is now a line on the screen, and in the console.)
  // (the same error again within half a minute, as from a page's repeated checks, is not shown again)
  let lastWrong = { why: "", at: 0 };
  window.addEventListener("unhandledrejection", (e) => {
    const why = (e.reason && e.reason.message) || String(e.reason || "unknown error");
    console.error("launcher:", e.reason);
    if (why === lastWrong.why && Date.now() - lastWrong.at < 30000) return;
    lastWrong = { why, at: Date.now() };
    toast("Something went wrong. Try again, and if it keeps happening, send the launcher's log with a bug report.", 6000);
  });
  // (the engine, and how it starts a battle: straight in, or only its own menus when its manifest has no skirmish launch)
  const engineOf = () => S.engines.find((e) => e.id === S.engine) || {};
  const launchKind = (e) => (!e.launches || e.launches.includes("skirmish") ? "skirmish" : e.launches.includes("menu") ? "menu" : "");
  const installed = (e) => !!e.id && e.built !== false;
  const canDo = (kind) => { const e = engineOf(); return (e.launches || []).includes(kind) ? e : null; };
  const lanEngine = () => canDo("lan");
  const onlineEngine = () => canDo("online");
  const missingFor = (e) => S.content.filter((c) => !c.installed && (c.neededBy || []).includes(`${e.name} ${e.version || ""}`.trim()));
  const ready = (e) => !!e && installed(e) && !missingFor(e).length;
  // (the game build this copy has: its releases/play/VERSION.json, as the server's update check reads it; the engine
  // manifest's version is the one the installer shipped with, so an updated copy's would be out of date)
  const testing = () => S.engine !== ENGINE;  // (Launcher-Test.bat: the test game build; see start)
  const gameBuild = () => (testing() ? engineOf().version : "") || (S.online && S.online.game) || (installed(engineOf()) ? engineOf().version || "" : "");
  // (the AIs this game build has: one marked `since: n` needs build ui-n or later; the launcher can be newer than the game)
  const buildNo = () => { const m = /ui-(\d+)/.exec(gameBuild() || ""); return m ? +m[1] : 0; };
  // (2026-12-06, Reforged or Vanilla: the option ReforgedMode of the page or the lobby, `mode`. In Vanilla no Reforged AI, no
  // option marked `reforged`, no value marked "reforged"; vanillaAI is the game's own AI of about a Reforged one's strength)
  const isVanilla = (mode) => mode === "vanilla";
  const vanillaAI = { reforged_novice: "easy", reforged_apprentice: "medium", reforged: "medium", reforged_advanced: "adaptive", reforged_extreme: "adaptive", loud: "adaptive" };
  // (0.16.5: the Reforged AI is out for now, data.js `out`: the game's Normal AI is the default, and a seat that names an
  // AI that is out shows and plays the game's own one in its place, `now`)
  const defaultAI = (mode) => "medium";
  // (loudonline, 2026-12-21: `online`: an online lobby's list, without the AIs marked `onlineSince: n` while the lobby's game build is older than ui-n
  // (AI: LOUD: ui-83 on); the build is the lobby's own, S.online.game, so every player of the lobby has the AI's online fixes)
  const aiList = (mode, online = false) => D.ais.filter((x) => !x.out && (!x.since || buildNo() >= x.since) && !(isVanilla(mode) && x.group === "Reforged") && !(online && x.onlineSince && buildNo() < x.onlineSince));
  // (the AI a seat of an online lobby gets for one this game build does not have online: the strongest Reforged level)
  // (an M28 seat, in Vanilla too, where no Reforged AI plays: m28Else)
  const onlineAI = (key, mode) => { const a = D.ais.find((x) => x.key === key); return a && a.onlineSince && buildNo() < a.onlineSince ? (M28.is(key) ? m28Else(mode) : "reforged_advanced") : key; };
  // (who plays an M28 seat where this game build, or an online lobby, has no M28: as the game itself does with the key)
  const m28Else = (mode) => (isVanilla(mode) ? "adaptive" : "reforged_advanced");
  const nowAI = (key) => { const a = D.ais.find((x) => x.key === key); return a && a.out && a.now ? a.now : key; };
  // (0.13.0: the game options this game build has, and of each the values it has: `since: n` / a value's third item)
  const optList = (mode) => D.options.filter((o) => !o.out && (!o.since || buildNo() >= o.since) && !(isVanilla(mode) && o.reforged));
  // (Survival, 2026-12-19: an option marked `needs: [key, value]` is shown only while that other option has that value: the
  // wave settings while Survival is on. `opts` is the page's or the lobby's options.)
  // (fix-loudsetup: an option marked `needsAI: key` is shown only while a slot of `slots` has that AI: the LOUD AI's two settings)
  const optShown = (o, opts, slots) => (!o.needs || String((opts || {})[o.needs[0]] ?? (D.options.find((x) => x.key === o.needs[0]) || {}).def) === o.needs[1])
    && (!o.needsAI || (slots || []).some((s) => s.kind === "ai" && D.aiFits(o.needsAI, s.ai)));
  // (the line under the Survival options while it is on: the game turns the enemy AI slots into the wave army)
  const survivalOn = (opts) => String((opts || {}).ReforgedSurvival) === "on" && !isVanilla((opts || {}).ReforgedMode) && optList((opts || {}).ReforgedMode).some((o) => o.key === "ReforgedSurvival");
  const survivalNote = (opts) => survivalOn(opts) ? `<div class="survival-note" data-survnote="1">Survival is on: the enemy AI slots become the wave army. Players, and AIs on a player's team, defend; add at least one AI slot on another team.</div>` : "";
  // (U3: a value whose 5th item is "offline" is the Skirmish page's alone, never an online lobby's: `online`)
  const optValues = (o, mode, online = false) => o.values.filter((v) => (!v[2] || buildNo() >= v[2]) && !(isVanilla(mode) && v[3] === "reforged") && !(online && v[4] === "offline"));
  // (flow fields, 2026-12-09) An option marked `skirmishOnly` (Pathfinding) is the Skirmish page's alone: a battle from that
  // page gets it only while the page offers it (this game build has it; not in Vanilla when it is `reforged`), else it is
  // left out and the game plays as it always did; an online lobby never shows it and a host's setup never carries it.
  // (loudonline: `seats`, when given, are the lobby's seats: an option marked `needsAI` goes along only while a seat has that AI)
  const offlineOnly = (options, seats) => { const o = Object.assign({}, options); D.options.forEach((x) => { if (x.skirmishOnly || (seats && x.needsAI && !seats.some((s) => s.kind === "ai" && D.aiFits(x.needsAI, s.ai)))) delete o[x.key]; }); return o; };
  // (Survival Surprises and Enemy News: into a lobby's setup only when picked, and when this game build knows them)
  const lobbySent = (options) => { const o = Object.assign({}, options); D.options.forEach((x) => { if (x.picked && !D.optSent(x, o, buildNo(), true)) delete o[x.key]; }); return o; };
  Session.buildNo = buildNo;  // (api.js build: what a game started here knows)
  // (TODO 175, 0.23.15, a player: "lobby settings don't get saved. I have to set everything up again after every game") The last lobby this
  // player hosted is kept as it was changed there (its options, mods and starts), and the next one starts as it was; the host's form lets them
  // start from the Skirmish page instead. Not kept: a playground's lobby, a resumed game's, one that starts by itself.
  const hostLast = () => { const h = store.get("hostLast", null); return h && h.options && Array.isArray(h.slots) ? h : null; };
  const hostFromLast = () => !!hostLast() && store.get("hostFrom", "last") !== "skirmish";
  // (0.23.22, TODO 300) A lobby's cheats: `on` by the server's own word, the one its members' launchers start their games by; `offered`
  // where its host may switch them: a server that knows them (0.9.9 says "cheats", true or false, of every lobby), a game build that does,
  // and neither a ranked 1v1 nor a lobby that starts by itself. Never kept for the next lobby (hostKeep) and never part of a setup.
  const lobbyCheats = (l) => ({ on: !!l && l.cheats === true,
    offered: !!l && typeof l.cheats === "boolean" && !l.campaign && !l.queue && !l.auto && !(l.setup || {}).resume
      && +((/ui-(\d+)/.exec(l.version || "") || [0, 0])[1]) >= D.options.find((x) => x.key === "CheatsEnabled").lobbySwitch });
  // (an option of the online lobby `l`; none: the page a lobby is made on)
  const lobbyHas = (x, l) => !x.skirmishOnly || (!!x.lobbySwitch && (lobbyCheats(l).on || lobbyCheats(l).offered));
  const cheatsTag = (l) => lobbyCheats(l).on ? `<span class="tag warn" data-cheats="1" title="The host turned the game's cheat tools on, for everyone in it. The game is not rated.">Cheats on</span><span class="tag">Not rated</span>` : "";
  function hostKeep(l) {
    const st = l && l.setup;
    if (!st || !st.options || l.host_id !== (S.online || {}).me || l.auto || l.campaign || st.resume || S.hostPg) return;
    store.set("hostLast", { map: st.map, options: Object.assign({}, st.options, { CheatsEnabled: undefined }), mods: (st.mods || []).map((x) => x.uid),
      slots: st.slots.map((x) => ({ kind: x.kind === "player" ? (x.user === S.online.me ? "human" : "open") : x.kind, ai: x.ai || "", faction: x.faction || 0, team: x.team || 0, color: x.color || 0 })) });
  }
  // The setup a new lobby starts with: { options, mods, slots } for the map picked
  function hostSetup() {
    const h = hostFromLast() ? hostLast() : null, m = mapOf(S.map), sp = mapSpec(m);
    if (!h) {
      // (the lobby starts as the Skirmish page is set: its map, options, mods and starts, the player in theirs; flow fields, 2026-12-09: offlineOnly,
      // the Skirmish page's options without the Skirmish-only ones)
      const seats = S.slots.map((s) => ({ kind: s.kind, ai: onlineAI(s.ai, S.options.ReforgedMode), faction: s.kind === "human" ? myFaction() : s.faction, team: s.team, color: s.color }));
      const options = Object.assign(offlineOnly(S.options, seats), mapOptValues(m));
      // (TODO 189: the first lobby hides the enemies' scores, as most hosts want it; its host changes that in the lobby, and it stays so)
      if (!hostLast() && optList(options.ReforgedMode).some((o) => o.key === "ReforgedScores")) options.ReforgedScores = S.hostScores || "team";
      return { options, mods: modsOn().map(lobbyModEntry), slots: seats };
    }
    const mode = h.options.ReforgedMode, ais = aiList(mode, true);
    const slots = Array.from({ length: Math.max(2, (m || {}).players || 8) }, (_, i) => Object.assign({ kind: "open", ai: "", faction: 0, team: 0, color: 0 }, h.slots[i] || {}));
    // (a map with fewer starts: the host, if theirs is gone, takes the first)
    if (h.slots.some((x) => x.kind === "human") && !slots.some((x) => x.kind === "human")) slots[0].kind = "human";
    slots.forEach((x) => {
      if (x.kind === "human") x.faction = myFaction();
      if (x.kind === "ai") { x.ai = onlineAI(nowAI(x.ai), mode); if (!ais.some((a) => a.key === x.ai)) x.ai = vanillaAI[x.ai] && isVanilla(mode) ? vanillaAI[x.ai] : defaultAI(mode); }
    });
    const options = {};
    optList(mode).forEach((o) => { const v = h.options[o.key]; options[o.key] = optValues(o, mode, true).some(([k]) => k === String(v)) ? String(v) : o.def; });
    if (h.options.RestrictedCategories) options.RestrictedCategories = h.options.RestrictedCategories;
    if (sp) Object.assign(options, MapOpts.values(sp, mapOptKey({ folder: h.map }) === mapOptKey(m) ? h.options : mapOptNow(m)));
    return { options: offlineOnly(options, slots), mods: h.mods.map((u) => S.mods.find((x) => x.uid === u && !x.builtin && !x.ui_only && x.info && (!x.broken || x.enabled))).filter(Boolean).map(lobbyModEntry), slots };
  }
  // (TODO 187, 0.23.16) The page a lobby is made on changes that setup before there is a lobby: the last lobby's, as it is kept, or the
  // Skirmish page's own, whichever the host starts from. { options: { key: value }, teams: { start: team }, mods: [uid] }
  const hosting = () => S.view === "multiplayer" && !!S.mpHost && !inLobby() && S.mp.tab === "custom" && !!(S.online && S.online.user);
  function hostChange(c) {
    const h = hostFromLast() ? hostLast() : null;
    if (h) {
      Object.assign(h.options, c.options || {});
      if (c.teams) hostSetup().slots.forEach((x, i) => { h.slots[i] = Object.assign({}, x, h.slots[i] || {}, i + 1 in c.teams ? { team: c.teams[i + 1] } : {}); });
      if (c.mods) h.mods = c.mods;
      store.set("hostLast", h);
    } else {
      for (const [k, v] of Object.entries(c.options || {})) {
        if (k === "ReforgedScores" && !hostLast()) S.hostScores = v;  // (TODO 189's first choice for a first lobby gives way to theirs)
        S.options[k] = v;
        if (k === "ReforgedMode" && isVanilla(v)) S.slots.forEach((x) => { if (x.kind === "ai" && vanillaAI[x.ai]) x.ai = vanillaAI[x.ai]; });
      }
      if (c.teams) S.slots.forEach((x) => { if (x.spot in c.teams) x.team = c.teams[x.spot]; });
      save();
    }
    render();
  }
  async function hostMod(uid, on) {
    if (!hostFromLast()) return toggleMod(uid, on);  // (the Skirmish page's own mods)
    hostChange({ mods: hostLast().mods.filter((x) => x !== uid).concat(on ? [uid] : []) });
    drawMods();
  }
  // A battle alone on the map: the player's army and no other. The original game's lobby starts one only with the victory condition Sandbox, as
  // any other ends it within seconds; so this page sends Sandbox and says so (the choice in Game options stays for the next battle). Not with
  // Survival on, which needs an AI slot for its waves. Online lobbies keep their two armies.
  const soloBattle = () => { const a = S.slots.filter(isArmy); return a.length === 1 && a[0].kind === "human" && !survivalOn(S.options); };
  const soloNote = () => soloBattle() ? `<div class="spectate-note" data-solo-note="1">You are alone on the map: no AI and no enemy. The victory condition of this battle is Sandbox, so it goes on until you leave it. For an opponent, pick an AI in one of the slots.</div>` : "";
  // (TODO 239) Start positions other than Fixed are drawn again at every launch, and a balancing one makes the two teams too: said over the
  // armies, with the way back, as an online lobby says it. Before, the page showed its own starts and teams as if the battle would have them.
  const drawnNote = () => S.slots.filter(isArmy).length < 2 || !drawnNow(S.options.TeamSpawn, S.slots) ? "" : `<div class="spectate-note" data-draw-note="1" style="margin:0 0 10px"><div><b>Start positions:</b> <b>${esc(optText("TeamSpawn"))}</b></div>
    <div>${balancingSpawn(S.options.TeamSpawn) ? "The starts and the teams are set anew at every launch, so the battle may differ from what you see here." : "The starts are drawn anew at every launch, so the battle may differ from what you see here."}</div>
    <button type="button" class="btn tiny" data-fixstarts="1" style="margin-top:6px" title="Sets Start positions, in Game options, to Fixed">Start as shown here</button></div>`;
  const skirmishOptions = () => {
    const offered = new Set(optList(S.options.ReforgedMode).map((x) => x.key));
    const o = Object.assign({}, S.options);
    D.options.forEach((x) => { if (x.skirmishOnly && !offered.has(x.key)) delete o[x.key]; });
    return Object.assign(o, mapOptValues(mapOf(S.map)));  // (pg-launcher, 0.23.3: and the map's own, each at the player's pick or the maker's default)
  };
  // ---- (pg-launcher, 0.23.3) A map's own options (its <name>_options.lua, read by the catalog; mapopts.js draws and types them) ----
  // The player's picks are kept by the map's name without its version, so a newer version of the map keeps them; a pick that is no longer
  // one of the values is the maker's default again. The game gets every option of the map (the original game's lobby does the same).
  const mapSpec = (m) => (m && window.MapOpts ? MapOpts.fromCatalog(m) : null);
  const mapOptKey = (m) => String(m.folder).toLowerCase().replace(/\.v\d+$/, "");
  const mapOptNow = (m) => S.mapOpts[mapOptKey(m)] || {};
  const mapOptValues = (m) => { const sp = mapSpec(m); return sp ? MapOpts.values(sp, mapOptNow(m)) : {}; };
  const mapOptSet = (m, patch) => { S.mapOpts[mapOptKey(m)] = Object.assign({}, mapOptNow(m), patch); store.set("mapOpts", S.mapOpts); };
  // (more than eight options: the first eight, as the maker lists them, and the rest under "More settings")
  const mapOptMain = (sp) => (sp.options.length > 8 ? sp.options.slice(0, 8).map((x) => x.key) : null);
  // The Skirmish page's box, and a lobby's (`scope` "lobby": `current` the lobby's options, the host's controls, the others read)
  function mapOptionsHtml(m, scope, current, canChange) {
    const sp = mapSpec(m);
    if (!sp) return "";
    const chg = MapOpts.changed(sp, current).length;
    const rows = canChange ? MapOpts.controls(sp, current, scope, { main: mapOptMain(sp), more: S.mapOptMore === scope })
      : `<div class="mo-list mo-read">${sp.options.map((o) => `<div class="mo-row${MapOpts.valueOf(o, current) !== MapOpts.defaultOf(o) ? " changed" : ""}"><span class="mo-k" data-no-i18n>${esc(MapOpts.labelOf(o))}</span><span class="lo-v" data-no-i18n>${esc(MapOpts.text(o, current))}</span></div>`).join("")}</div>`;
    return `<section class="panel mapopts" data-mapopts="${esc(scope)}" aria-label="Map options"><div class="panel-head"><span class="panel-title">Map options</span>
        ${canChange ? `<button type="button" class="btn tiny ghost" data-mo-reset="${esc(scope)}" ${chg ? "" : "disabled"}>Reset to the maker's settings</button>` : ""}</div>
      <div class="panel-body"><p class="faint mo-note">Settings the map's maker made for it.${canChange ? "" : " The host chooses them."}</p>${rows}</div></section>`;
  }
  // A click or a change on a Skirmish box's or a lobby's control
  function mapOptClick(el) {
    const scope = el.dataset.mo || el.dataset.moSel || el.dataset.moPreset || el.dataset.moReset;
    const lobby = scope === "lobby";
    const m = lobby ? mapOf(S.online.lobby.setup.map) : mapOf(S.map);
    const sp = mapSpec(m);
    if (!sp) return;
    const cur = lobby ? Object.assign({}, S.online.lobby.setup.options || {}) : mapOptNow(m);
    let patch = null;
    if (el.dataset.moReset !== undefined) patch = MapOpts.defaults(sp);
    else if (el.dataset.moPreset !== undefined) { const p = (sp.presets || []).find((x) => x.id === el.dataset.id); if (p) patch = MapOpts.applyPreset(sp, p); }
    else { const pk = MapOpts.picked(sp, el); if (pk) patch = { [pk.key]: pk.value }; }
    if (!patch) return;
    if (lobby) return lobbyChange({ options: patch }, false);
    mapOptSet(m, patch);
    render();
  }
  const ours = (list) => (list || []).filter((r) => !r.engine || r.engine === S.engine);  // (this engine's replays, saves, logs)
  const modsOn = () => S.mods.filter((m) => !m.builtin && m.enabled && !m.ui_only);  // (the player's sim mods turned on)
  const mb = (bytes) => (bytes ? `${Math.round(bytes / 1048576)} MB` : "a download");
  const loc = () => (window.I18N && window.I18N.lang === "ru" ? "ru-RU" : []);  // (0.18.3: dates in the launcher's language)
  // (TODO 301, 302) Settings' look and sound panels, drawn on their own: what is typed elsewhere on the page stays
  function panelDraw(id, html) {
    const p = S.view === "settings" && document.getElementById(id);
    if (!p) return;
    const a = document.activeElement, own = a && p.contains(a) && (a.id ? "#" + a.id : ["looktheme", "snd", "sndtry", "avatar", "emblem"].filter((k) => a.dataset[k] !== undefined).map((k) => `[data-${k}="${a.dataset[k]}"]`)[0]);
    p.outerHTML = html;
    if (own) { const n = document.querySelector(`#${id} ${own}`); if (n) n.focus({ preventScroll: true }); }
  }
  const lookDraw = () => panelDraw("lookPanel", Look.panel()), soundsDraw = () => panelDraw("soundPanel", Sounds.panel());
  window.addEventListener("sc64:look", lookDraw);
  // (a game of ours on this PC, or this launcher's online game; its start itself is told while no game's program runs yet)
  Sounds.battle(async (kind) => (kind !== "start" && !!(S.online && S.online.running)) || (!!Api.gameRunning && (await Api.gameRunning()) === true));
  // This player's lobby, each time it is asked for, on any page: its sounds, and this player's name in its chat (not while it is read)
  let lobbyRead = null;
  function lobbySounds(o) {
    Sounds.lobby(o);
    const chat = o.chat || [], id = o.member && o.lobby ? o.lobby.id : null, from = lobbyRead && lobbyRead.id === id ? Math.min(lobbyRead.n, chat.length) : chat.length;
    lobbyRead = { id, n: chat.length };
    if (id === null || (onlinePage() && !S.mpBrowse && document.hasFocus())) return;
    if (chat.slice(from).some((c) => c.kind === "chat" && !isMe(c.name) && !S.mutedNames.includes(c.name) && namesMe(c.text))) Sounds.say("name");
  }
  window.addEventListener("sc64:lang", () => render());  // (0.18.3: the page drawn again in the new language, its dates too)
  const mbOf = (bytes) => (bytes >= 1048576 ? `${Math.round(bytes / 1048576)} MB` : `${Math.max(1, Math.round(bytes / 1024))} KB`);
  const fileSize = (b) => (b >= 1048576 ? (b / 1048576).toFixed(1) + " MB" : Math.max(1, Math.round(b / 1024)) + " KB");
  // A page's head (0.17.0-test.2: the Multiplayer page's on every page): its name, or its tabs, on the left, marked as
  // the Multiplayer page's tab is, a count or a mark beside it (`after`), its actions on the right, a line under it; one
  // short line under that only where the page needs one (`note`, HTML). The side bar and the title bar say where it is,
  // so there is no eyebrow over it.
  const pageHead = (title, note = "", right = "", after = "", own = false) => `<div class="ph"><div class="ph-title"><h1${own ? " data-no-i18n" : ""}>${esc(title)}</h1>${after}</div>${right ? `<div class="ph-right">${right}</div>` : ""}</div>${note ? `<p class="ph-note">${note}</p>` : ""}`;
  const phCount = (n) => (n == null ? "" : `<span class="mp-count">${n}</span>`);
  const noMapHtml = () => listState("empty", "No map matches", "Try another name, or All.", `<button type="button" class="btn tiny" data-mapclear="1">Clear the search</button>`);
  // A list's state when it has nothing to show (0.17.0-test.2: every list): looking, nothing yet and what to do next, or
  // the server out of reach (`kind`: loading, empty, unreachable; data-liststate, for the app test)
  const listState = (kind, title, text = "", action = "") => kind === "loading"
    ? `<div class="list-state" data-liststate="loading" role="status"><span class="mp-spin" aria-hidden="true"></span>${esc(title)}</div>`
    : `<div class="list-state ${kind === "unreachable" ? "warn" : ""}" data-liststate="${kind}"${kind === "unreachable" ? ` role="alert"` : ""}><b>${esc(title)}</b>${text ? `<span>${text}</span>` : ""}${action}</div>`;
  const UNREACHABLE = "The game server can't be reached";
  // (an answer's error as a player reads it: a server out of reach said so, the server's own words kept, a program's not)
  // (launcher 0.18.3: an error with a code (errors.js) is said as "RF-NNN · title. what to try", and its window opens the
  // first time when it answers the player's own click; a server out of reach is RF-2xx or RF-601)
  const coded = (why) => /^RF-\d{3}\|/.test(String(why || ""));
  const isNetError = (why) => RF.isNet(why);
  // (0.23.8, TODO 53: the version check's words come from the host's game in English and Russian, "[en / ru]" and "en. / ru.":
  // the reader's language only. Their square brackets made plainError drop the whole message: "Try again.")
  const DIFFERS = /game differs from (the host's|everyone else's): /;
  const oneLanguage = (s, ru = !!(window.I18N && window.I18N.lang === "ru")) => s
    .replace(/\[([^\]]*?) \/ ([^\]]*?)\]/g, (m, en, r) => `[${ru ? r : en}]`)
    .replace(/(\. )((?:(?! \/ [А-ЯЁ])[^])*) \/ ([А-ЯЁ][^]*?)(?= [^.]*'s game differs from |$)/g, (m, dot, en, r) => dot + (ru ? r : en));
  const plainError = (why, fallback = "That didn't work.") => {
    const s = String(why || "");
    if (!s) return fallback;
    if (coded(s)) {
      const p = RF.parse(s);
      if (window.Problems) Problems.raise(s, S.view, { auto: true });
      return `${p.code} · ${RF.title(p.code)}. ${RF.tryit(p.code, RF.facts(p.code, p.detail, window.Problems && Problems.factsNow()))}`;
    }
    if (DIFFERS.test(s)) return oneLanguage(s);
    if (isNetError(s)) return UNREACHABLE + ". Try again in a moment.";
    if (/^[\w:]+Error\b|panicked|invalid type|expected .* at line|\bat line \d+ column\b|unknown variant|missing field|\bHTTP\b|status code|answered \d{3}|^\d{3}\b|[{}[\]]/i.test(s)) return fallback;
    return s;
  };
  // (TODO 359, filediff.js) A start refused because of the game's own files, as each player reads it: whose files and which, then what is to
  // be done and on which PC. Any other reason is the sentence it was.
  const fileWords = (d) => {
    const files = d.files.map((f) => f.name.replace(/\.\.$/, "…")).join(", ") + (d.more ? ` (+${d.more})` : "") || "files in the gamedata folder";
    const mine = S.online && S.online.user, isHost = lobbyHost(), others = d.names.filter((n) => n !== mine);
    if (!d.code) return [d.host ? (isHost ? "Your game has another list of unit restrictions than everyone else's." : "The host's game has another list of unit restrictions than everyone else's.")
      : others.length === d.names.length ? `Another list of unit restrictions than the host's: ${others.join(", ")}.` : "Your game has another list of unit restrictions than the host's."];
    if (d.host) return [isHost ? `Your game files differ from everyone else's: ${files}.` : `The host's game files differ from everyone else's: ${files}.`];
    if (others.length === d.names.length) return [others.length === 1 ? `${others[0]}'s game files differ from the host's: ${files}.` : `The game files of ${others.join(", ")} differ from the host's: ${files}.`];
    return [`Your game files differ from the host's: ${files}.`].concat(others.length ? [`It is the same for ${others.join(", ")}.`] : []);
  };
  function calledOff(why) {
    const p = FileDiff.parse(why);
    const head = `<b>The last start was called off.</b>`;
    if (!p) return `<div class="mp-banner warn" role="alert">${head}<span>${esc(plainError(why, "Try again."))}</span></div>`;
    const mine = S.online.user, isHost = lobbyHost(), host = (S.online.lobby || {}).host_id;
    const named = p.diffs.flatMap((d) => d.names);
    // (a player whose files are the host's: then the changed ones are not the host's)
    const agree = ((S.online.lobby || {}).members || []).some((m) => m.id !== host && !named.includes(m.name));
    const tag = (t) => `<span class="tag soon">${esc(t)}</span>`, hostPc = tag(isHost ? "This PC" : "The host's PC");
    const row = (d, x) => {
      const them = d.names.map((n) => tag(n === mine ? "This PC" : `${n}'s PC`)).join("");
      const where = x.who === "host" ? hostPc : x.who === "others" ? tag("Every PC but the host's") : x.who === "both" ? hostPc + them : them;
      const list = x.files.map((f) => f.replace(/^gamedata\//, "").replace(/\.\.$/, "…")).join(", ");
      const what = x.what === "limits" ? "Take the unit restrictions out of this lobby: the players' copies of the game have different lists of them, and without them the game starts." : x.what === "verify" ? "Steam: Library, right-click Supreme Commander: Forged Alliance, Properties, Installed Files, “Verify integrity of game files”. GOG Galaxy: Manage installation, Verify / Repair."
        : list ? `Delete ${list} from the game's gamedata folder: a mod put it there, and Steam's check leaves it.` : "Delete the .scd files that a mod put into the game's gamedata folder: Steam's check leaves them.";
      return `<div class="fd-do"><span class="fd-pc">${where}</span><span>${esc(what)}</span></div>${x.who === "both" ? `<div class="fd-note">Either copy can be the changed one: check both.</div>` : ""}`;
    };
    return `<div class="mp-banner warn" id="fileDiff" role="alert">${head}
      ${p.diffs.map((d) => `<div class="fd-who">${fileWords(d).map((t) => `<span>${esc(t)}</span>`).join(" ")}</div>${FileDiff.steps(d, agree).map((x) => row(d, x)).join("")}`).join("")}
      ${p.diffs.some((d) => d.build) ? `<div class="fd-note">The version of Reforged differs too: everyone presses Check for updates.</div>` : ""}${p.rest ? `<div class="fd-note">${esc(plainError(p.rest, ""))}</div>` : ""}
      <div class="fd-note">Then everyone presses Ready again.</div></div>`;
  }
  // (the same in the lobby's chat, a line each: whose files and which; "Back in the lobby" says it a second time, so without them)
  const lobbyLines = (text) => {
    const m = /^(The start was called off|Back in the lobby): ([^]*)$/.exec(text || "");
    if (!m || !DIFFERS.test(m[2])) return [text || ""];
    const p = FileDiff.parse(m[2]);
    if (!p) return [`${m[1]}: ${oneLanguage(m[2])}`];
    if (m[1] === "Back in the lobby") return ["Back in the lobby."];
    const [first, ...more] = p.diffs.flatMap(fileWords);
    return [`${m[1]}: ${first}`, ...more];
  };
  // (a list asked for: always an answer, { ok: true } with a list under `key`, or { ok: false, error }: a call that broke off, or came without
  // the list, left a page at "Looking…" for ever (TODO 285))
  const askList = async (call, key) => {
    const r = await Promise.resolve(call).catch((e) => ({ ok: false, error: String(e) }));
    return r && r.ok && Array.isArray(r[key]) ? r : { ok: false, error: (r && !r.ok && r.error) || "No answer." };
  };
  // (a list that could not be had: the server out of reach, or its own words; Try again calls for it once more)
  const failState = (why, what, retry, title = "That list could not be loaded") => coded(why) ? listState("unreachable", Problems.errLine(why), esc(RF.tryit(RF.parse(why).code)),
    (retry ? `<button type="button" class="btn tiny" data-retry="${retry}">${esc(RF.w("tryAgain"))}</button>` : "") + `<button type="button" class="btn tiny ghost" data-dockact="help" data-code="${RF.parse(why).code}">${esc(RF.w("help"))}</button>`)
    : listState("unreachable", isNetError(why) || !why ? UNREACHABLE : title,
    isNetError(why) || !why ? `${what} show here once it answers.` : esc(plainError(why, "Try again in a moment.")),
    retry ? `<button type="button" class="btn tiny" data-retry="${retry}">Try again</button>` : "");

  // ---- slots ----
  function defaultSlot(spot) {
    return { spot, kind: spot === 1 ? "human" : spot === 2 ? "ai" : "open", ai: defaultAI(), faction: spot === 1 ? 1 : 3, team: 0, color: DEFAULT_COLORS[(spot - 1) % DEFAULT_COLORS.length] };
  }
  // ---- one colour, one army (launcher 0.17; requested: no two armies may share a colour, a taken
  // one is locked out) ----
  // An army is a start with a player or an AI in it (the Skirmish page's "human" and "ai", a lobby's "player" and "ai"); an
  // open or closed start has none. The server (0.7.1, src/setup.rs unique_colors) keeps the same rule for online lobbies.
  const isArmy = (s) => !!s && (s.kind === "human" || s.kind === "ai" || s.kind === "player");
  // (the first colour in the game's own order no other army holds: a newcomer's, so the armies already there keep theirs)
  function freeColor(slots, except) {
    const used = slots.filter((o) => o !== except && isArmy(o)).map((o) => o.color);
    return DEFAULT_COLORS.find((c) => !used.includes(c)) || 1;
  }
  // Repairs a setup that arrives with two armies of one colour (a setup saved before 0.17, a preset, a replay's, a map
  // with more starts): the armies in start order, the first of a colour keeps it, a later one takes the first colour that
  // no army holds yet, nor holds later. Returns the starts it changed.
  function uniqueColors(slots) {
    const used = [], changed = [];
    slots.forEach((s, i) => {
      if (!isArmy(s)) return;
      if (s.color >= 1 && s.color <= D.colors.length && !used.includes(s.color)) { used.push(s.color); return; }
      const later = slots.slice(i + 1).filter(isArmy).map((o) => o.color);
      s.color = DEFAULT_COLORS.find((c) => !used.includes(c) && !later.includes(c)) || DEFAULT_COLORS.find((c) => !used.includes(c)) || 1;
      used.push(s.color);
      changed.push(s.spot || i + 1);
    });
    return changed;
  }
  // (who holds each colour now: the colour picker shows them taken)
  function colorOwners(slots, except, nameOf) {
    const owners = {};
    slots.forEach((s, k) => { if (k !== except && isArmy(s) && s.color) owners[s.color] = nameOf(s, k); });
    return owners;
  }
  function fitSlots() {
    const m = mapOf(S.map);
    const old = Array.isArray(S.slots) ? S.slots : [];
    // (0.23.18: a map not known, as before the maps' list is loaded: the starts stay as they are; until then a button of the
    // Skirmish page pressed right after the launcher's start cut the saved setup to two)
    const n = Math.max(2, m ? m.players : old.length);
    S.slots = Array.from({ length: n }, (_, i) => Object.assign(defaultSlot(i + 1), old[i] || {}, { spot: i + 1 }));
    // (an AI this launcher no longer offers, as the Reforged AI kept in a player's saved setup: the default AI instead)
    // (0.23.18: not before the game's build is known: until then every AI with a minimum build counts as not offered, and the
    // page opened right after the launcher's start turned a saved setup's LOUD and Reforged AIs into the classic one)
    if (buildNo() > 0) S.slots.forEach((s) => { if (!aiList(S.options.ReforgedMode).some((x) => x.key === s.ai)) s.ai = M28.is(s.ai) ? m28Else(S.options.ReforgedMode) : nowAI(s.ai) !== s.ai ? nowAI(s.ai) : vanillaAI[s.ai] && isVanilla(S.options.ReforgedMode) ? vanillaAI[s.ai] : defaultAI(S.options.ReforgedMode); });
    // (a colour past the list, or another army's: before 0.17 only the first was mended, so a saved setup, a preset or a
    // map with more starts could give two armies one colour)
    uniqueColors(S.slots);
    // Spectating: no slot is the player's (each one they had goes to an AI). Playing: one is, the first if none is
    // (a smaller map may have cut theirs).
    if (S.spectate) S.slots.forEach((s) => { if (s.kind === "human") Object.assign(s, { kind: "ai", ai: s.ai || defaultAI() }); });
    else if (!S.slots.some((s) => s.kind === "human")) {
      const was = isArmy(S.slots[0]);
      S.slots[0].kind = "human";
      if (!was && S.slots.some((o) => o !== S.slots[0] && isArmy(o) && o.color === S.slots[0].color)) S.slots[0].color = freeColor(S.slots, S.slots[0]);
    }
  }
  // (a start that has just become an army, from open: a colour no other army holds, the others keeping theirs)
  function joinColor(s) {
    if (S.slots.some((o) => o !== s && isArmy(o) && o.color === s.color)) s.color = freeColor(S.slots, s);
  }
  // Spectate on: the player's slot goes to the AI (its army stays in the game). Off: they take the first slot that
  // is not open, else the first.
  function setSpectate(on) {
    S.spectate = !!on;
    if (!S.spectate) {
      const k = S.slots.findIndex((s) => s.kind !== "open");
      S.slots[k < 0 ? 0 : k].kind = "human";
    }
    fitSlots();
    save();
  }
  function save() {
    store.set("map", S.map); store.set("options", S.options); store.set("slots", S.slots); store.set("spectate", S.spectate);
    store.set("playerName", S.playerName); store.set("fullscreen", S.fullscreen); store.set("size", S.size);
  }

  // (launcher 0.20.4, PR-144: the name in skirmish and LAN games follows the account's while the player has never typed one of
  // their own, so the name this launcher shows is the name the game plays under; the game's own profile name is said in Settings)
  function syncPlayerName(o) {
    const was = S.online && S.online.user;
    if (was && o && o.user && was !== o.user) nameFollows(was, o.user);
    if (!o || !o.user || store.get("playerNameSet", false)) return;
    if (S.playerName && S.playerName !== "Commander" && S.playerName !== o.user) { store.set("playerNameSet", true); return; }
    if (S.playerName !== o.user) { S.playerName = o.user; save(); if (S.view === "play" || S.view === "settings") render(); }
  }
  // (TODO 293) The account's name changed, here or from another PC: what this PC keeps under it goes with it
  function nameFollows(was, now) {
    if (S.playerName === was) { S.playerName = now; save(); }
    const m = store.get("facByAccount", {}), a = was.toLowerCase(), b = now.toLowerCase();
    if (a in m && a !== b) { m[b] = m[a]; delete m[a]; store.set("facByAccount", m); }
    if (S.vaultMaps) loadVaultMaps();  // (whose uploads are one's own is told by the name)
    if (S.profile === was) { S.profile = now; S.profileData = null; loadProfile(); }
  }
  async function loadGameProfile() {
    if (!Api.gameProfile) return;
    const r = await Api.gameProfile().catch(() => null);
    const was = S.gameProfile;
    S.gameProfile = r && r.ok ? r.name || "" : "";
    if (was !== S.gameProfile && ["settings", "replays"].includes(S.view)) render();
  }

  // ---- views ----
  const views = {
    home() {
      // (the last game crashed: said first, with its log a click away; G1)
      const last = ours(S.logs)[0];
      const crashed = last && last.status === "crashed" ? `<div class="panel crash-note"><div class="panel-body row" style="justify-content:space-between; gap:12px; padding-top:14px">
          <span><b>Your last game crashed.</b> <span class="muted">Started ${esc(last.started)}</span></span>
          <span class="row" style="gap:8px"><button class="btn" data-log="${esc(last.file)}">View its log</button>${Api.crashSend && S.online && S.online.user ? `<button class="btn primary" data-crash="${esc(last.file)}">Send it to the developers</button>` : ""}</span></div></div>` : "";
      // (launcher 0.17; requested: no promotional claims, such as the 50,000 units at normal speed, anywhere
      // in the launcher; it reads as the launcher of a real game, all of its text included: the game's name, the
      // ways to play, the state of this copy and the server, the news; no claims)
      const o = S.online;
      const e = engineOf();
      const u = S.update && S.update.configured && !S.update.dev ? S.update : null;
      const st = S.status && S.status.ok ? S.status : null;
      const gameState = !installed(e) ? ["Not installed", "See the bar below", "soon"] : u && u.game ? ["Update ready", `${esc(u.game.version)} to download`, "gold"]
        : [esc(gameBuild() || "Installed"), testing() ? "Test build" : "Up to date", testing() ? "gold" : "accent"];
      const serverState = !o || !o.configured ? ["Offline only", "This copy has no server", ""]
        : !o.user ? ["Signed out", "Sign in on Multiplayer", ""]
        : S.lobbiesError ? ["Unreachable", "Skirmish and LAN still work", "warn"]
        : [st ? `${st.online} online` : "Connected", st ? `${st.lobbies} open game${st.lobbies === 1 ? "" : "s"} · ${st.games_running} battle${st.games_running === 1 ? "" : "s"} under way` : `Signed in as ${esc(o.user)}`, "accent"];
      const lastState = !last ? ["None yet", "Your last game shows here", ""] : [esc(last.started || last.date || ""), (LOG_STATUS[last.status] || [last.status])[0], last.status === "crashed" ? "warn" : ""];
      const tile = (k, [v, s, tone]) => `<div class="panel home-tile"><div class="k">${k}</div><div class="v ${tone}">${v}</div><div class="s">${s}</div></div>`;
      const friendsOn = (S.friends || []).filter((f) => f.online);
      // (0.20.4, PR-145: the panel's two ways on, in one row at its foot: the friends' own page and the games list)
      const friendActs = `<div class="row friend-acts"><button type="button" class="btn tiny" data-go="players">${S.friends && S.friends.length ? "All friends" : "Add friends"}</button><button type="button" class="btn tiny ghost" data-go="multiplayer">Find a game</button></div>`;
      const onlineCard = !o || !o.configured ? "" : `<div class="panel"><div class="panel-head"><span class="panel-title">Friends</span>
          ${o.user && S.friends ? `<span class="faint" style="font-size:12px">${friendsOn.length} online</span>` : o.user ? "" : `<span class="tag">Signed out</span>`}</div>
        <div class="panel-body">${!o.user ? `<p class="muted" style="margin:0 0 14px; font-size:13.5px">Sign in to play online and see your friends.</p><button class="btn mag" data-go="multiplayer">Sign in</button>`
          : !S.friends ? (S.friendsError ? failState(S.friendsError, "Your friends", "friends") : listState("loading", "Looking for your friends…"))
          : !friendsOn.length ? `<p class="faint" style="margin:0; font-size:13px">${S.friends.length ? "None of your friends is online." : "No friends yet. Add one on the Players page."}</p>${friendActs}`
          : friendsOn.slice(0, 6).map((f) => `<div class="mod-row"><div>${pdot(true)} ${flagOf(f)}${nameLink(f.name)}<div class="faint" style="font-size:12px">${f.lobby ? (f.lobby.in_game ? "In a battle" : `In ${esc(f.lobby.name || "a lobby")}`) : "Online"}</div></div>
              ${f.lobby && !f.lobby.in_game && !f.lobby.locked && !f.lobby.queue && !inLobby() ? `<button type="button" class="btn primary tiny" data-joinlobby="${f.lobby.id}">Join</button>` : ""}${inviteBtn(f.name)}</div>`).join("") + friendActs}</div></div>`;
      const news = (D.updates || []).slice(0, 3).map((n) => `<div class="news-item"><div class="news-date">${esc(n.date)}</div><div><h3>${esc(n.title)}</h3><ul class="news-list">${n.items.map((x) => `<li>${esc(x)}</li>`).join("")}</ul></div></div>`).join("");
      return `${crashed}${extraScdHtml()}${crashHtml()}
      <section class="hero home-hero">
        <div class="hero-copy">
          <div class="kicker">Supreme Commander: Forged Alliance</div>
          <h1><span class="glitch" data-text="Reforged">Reforged</span></h1>
          <div class="hero-small" id="homeSmall">Unofficial fan extension · Not affiliated with or endorsed by the owners of Supreme Commander</div>
          <p>Plays your own copy of Forged Alliance. Skirmish, campaign, online and LAN games, replays and saved games.</p>
          <div class="hero-actions">
            <button class="btn primary big" data-go="play">Skirmish</button>
            <button class="btn big" data-go="multiplayer">Multiplayer</button>
            <button class="btn ghost big" data-go="campaign">Campaign</button>
          </div>
        </div>
        <div class="holo"><div class="uh-slot"></div>
          <div class="holo-label"><span class="faint">UEF experimental</span><b>Fatboy</b>Model by mochegonni</div>
        </div>
      </section>
      ${window.UnitModels && Api.unitPacks ? UnitModels.home() : ""}
      <div class="home-tiles">
        ${tile("Game", gameState)}${tile("Online", serverState)}${tile("Maps", [String(S.maps.length), "In your game and maps folder", ""])}${tile("Last game", lastState)}
      </div>
      <div class="home-grid">
        <div class="panel"><div class="panel-head"><span class="panel-title">News</span>${gameBuild() ? `<span class="tag mag">${testing() ? "Test build" : "Build"} ${esc(gameBuild())}</span>` : ""}</div>
          <div class="panel-body">${news || `<p class="faint">No news.</p>`}
            <div class="row" style="margin-top:12px; gap:10px"><button class="btn" data-go="patch">Patch notes</button><button class="btn ghost" data-go="credits">Credits</button></div></div></div>
        <div class="side-stack">
          ${onlineCard}
          <div class="panel"><div class="panel-head"><span class="panel-title">Quick battle</span></div>
            <div class="panel-body"><p class="muted" style="margin:0 0 14px; font-size:13.5px; line-height:1.5">A skirmish set up for you on the map you last picked. Change anything on the Skirmish page before you launch.</p>
              <div class="presets"><button class="btn" data-preset="duel" data-go="play">1v1 vs AI</button><button class="btn" data-preset="ffa" data-go="play">Free for all</button><button class="btn" data-preset="big" data-go="play">Big battle</button></div></div></div>
        </div>
      </div>`;
    },

    // (launcher 0.23.0, rsurv1: Reforged Survival, drawn by survival.js)
    survival() { return window.Survival ? Survival.view() : ""; },
    // (campaign.js: the campaign and its boards by time; coop.js: missions for several players)
    campaign() { return window.Campaign ? Campaign.view() : ""; },
    // (launcher 0.23.2, loud2: LOUD mode, drawn by loud.js)
    loud() { return window.Loud ? Loud.view() : ""; },
    units() { return window.UnitDb ? UnitDb.view() : ""; },  // ([unitdb] 0.23.13)
    hotkeys() { return window.Hotkeys ? Hotkeys.view() : ""; },  // ([keypage] 0.23.13)

    play() {
      fitSlots();
      const m = mapOf(S.map);
      const maps = filteredMaps();
      const groups = [...new Set(D.options.map((o) => o.group))];
      return `${pageHead("Skirmish", "", `<span class="faint ph-meta">${S.fullscreen ? "Full screen" : "Window " + esc(S.size)} · <button type="button" class="link" data-go="settings">Change in Settings</button></span>
        <button class="btn" id="openMods" title="The mods in this battle">Mods${modsOn().length ? ` · ${modsOn().length} on` : ""}</button><button class="btn ghost" data-go="campaign" title="It has its own page now">Campaign</button>`)}
      <div class="play skirmish">
        <div class="panel">${mapPickHtml("play", maps)}</div>
        <div style="display:grid; gap:16px">
          <div class="panel"><div class="setup-top">
            ${m && !m.preview ? `<div><div class="map-spots gen-noimg${dieCls(m.folder, m)}"><span>${m.hidden ? "Hidden until the battle" : "No preview"}</span></div></div>` /* [mapgen] (a blind generated map has none) */ : m ? `<div><div class="map-spots"><img src="${esc(preview(m))}" alt=""${picAttrs(m)}>${spotMarkers(m)}</div>
              <div class="spot-hint">Numbers are teams. Pick a player, then click a start to move them.</div></div>` : `<div></div>`}
            <div>
              <div class="panel-title">Selected map</div>
              <h2 data-no-i18n>${esc(m ? m.name : S.map)}</h2>
              <div class="desc" data-no-i18n>${esc(m ? m.description : "")}</div>
              <div class="facts">${m ? `<span class="tag accent">${m.km} km</span><span class="tag">${m.players} start spots</span>${m.source === "yours" ? `<span class="tag mag">${m.ours || m.twice ? mapWhose(m) : "Your map"}</span>` : ""}${m.generated ? `<span class="tag gold">Generated${m.generated.visibility && m.generated.visibility !== "casual" ? " · " + esc(genWord(m.generated.visibility)) : ""}</span>` : ""}` : ""}</div>
            </div></div></div>
          ${m ? mapOptionsHtml(m, "skirmish", mapOptNow(m), true) : ""}
          <div class="panel"><div class="panel-head"><span class="panel-title">Armies</span>
            <div class="presets"><button class="btn ghost" data-preset="duel">1v1 vs AI</button><button class="btn ghost" data-preset="ffa">Free for all</button><button class="btn ghost" data-preset="big">Big battle</button><button class="btn ghost" data-preset="fill" title="An AI on every open start: the kind chosen last in the list. Teams and factions stay as they are.">Fill with AI</button>
              <button class="btn ${S.spectate ? "primary" : "ghost"}" id="spectate" title="Watch the battle instead of playing: no slot is yours">${S.spectate ? "Spectating ✓" : "Spectate"}</button></div></div>
            <div class="panel-body" style="padding-bottom:0">${presetsHtml()}</div>
            <div class="panel-body">${drawnNote()}<table class="slots armies"><thead><tr><th title="Start">#</th><th>Player</th><th>Faction</th><th>Team</th><th aria-label="Colour"></th></tr></thead>
              <tbody>${S.slots.map(slotRow).join("")}</tbody></table>
              ${loudNote()}${m28Note(S.slots)}${soloNote()}
              ${S.spectate ? `<div class="spectate-note"><b>You're spectating.</b> You'll see the whole map. In the game, click a player's name in the score list (top right) to see only what they see; click <i>Observer</i> to see everything again. To play, pick yourself in a slot, or press Spectating ✓.</div>` : ""}</div></div>
          <div class="panel"><div class="panel-head"><span class="panel-title">Game options</span></div>
            <div class="panel-body"><div class="opts">${groups.map((g) => { const rows = optList(S.options.ReforgedMode).filter((o) => o.group === g && !o.online && optShown(o, S.options, S.slots)).map(optField).join(""); return rows || !["Survival", "M28"].includes(g) ? `<div class="opt-group">${esc(g)}</div>` + rows + (g === "Survival" ? survivalNote(S.options) : "") : ""; }).join("")}</div>
              ${restrictHtml(S.options.RestrictedCategories, true, S.options.ReforgedMode)}</div></div>
        </div>
      </div>`;
    },

    multiplayer() {
      // (2026-11-29: the game's own LAN screen and lobby, opened by --open lan and --join; 2026-11-30: online play
      // through our server first, LAN below it, direct connection folded away; in an online lobby, the lobby itself,
      // laid out as the Skirmish page, as requested)
      // (launcher 0.17; requested: multiplayer games shown as the community client shows them: tabs with
      // counts, Host game, search, filters, sort, the games as cards or a list, a pane with the picked game's details; our
      // own layout and words. In a lobby, the lobby, unless the player chose to browse the list from it.)
      if (inLobby() && !S.mpBrowse) return lobbyView();
      return mpPageHtml();
    },

    // (launcher 0.12.0: the rated players and a player's page with their last games)
    // (launcher 0.15.0: the chat; its parts drawn on their own by drawChat)
    chat() {
      const o = S.online;
      if (!Api.chatCall) return pageHead("Chat") + `<div class="panel empty"><h2>Chat is in the desktop launcher</h2><p class="muted">This page was opened in a browser.</p></div>`;
      if (!o || !o.configured) return pageHead("Chat") + `<div class="panel empty"><h2>Online play isn't set up</h2><p class="muted">This copy has no server's address.</p></div>`;
      if (!o.user) return pageHead("Chat") + `<div class="panel empty"><h2>Sign in first</h2><p class="muted">The Reforged chat, private chats and your friends are for players signed in.</p><div style="margin-top:16px"><button class="btn primary" data-go="multiplayer">Sign in</button></div></div>`;
      return `${pageHead("Chat", "Two rooms are open to everyone signed in, English and Русский: join one or both. Start a private chat with any player, and bring more players into it.")}
        <div class="chat-page">
          <div class="panel chat-rooms"><div class="panel-head"><span class="panel-title">Chats</span><button type="button" class="btn tiny" id="chatNewToggle">${S.chat.newOpen ? "Close" : "New chat"}</button></div><div class="panel-body" id="chatRooms">${chatRoomsHtml()}</div></div>
          <div class="panel chat-main"><div class="chat-head" id="chatHead">${chatHeadHtml()}</div><div class="chat-lines" id="chatLines">${chatLogHtml()}</div>
            <div class="chat-say"><input type="text" id="chatText" maxlength="500" placeholder="Say something to ${esc(chatTitle(chatRoom(S.chat.room)) || "the chat")}" value="${esc(S.chat.draft)}" autocomplete="off"><button type="button" class="btn primary" id="chatSend">Send</button></div></div>
          <div class="chat-side" id="chatSide">${chatSideHtml()}</div>
        </div>`;
    },
    players() {
      const o = S.online;
      if (!o || !o.configured) return pageHead("Players") + `<div class="panel empty"><h2>Online play isn't set up</h2><p class="muted">This copy has no server's address.</p></div>`;
      if (!o.user) return pageHead("Players") + `<div class="panel empty"><h2>Sign in first</h2><p class="muted">Ratings, players' pages and their games are for players signed in.</p><div style="margin-top:16px"><button class="btn primary" data-go="multiplayer">Sign in</button></div></div>`;
      const list = S.players;
      const board = !list ? (S.playersError ? failState(S.playersError, "The ratings", "players") : listState("loading", "Looking for players…"))
        : !list.length ? (S.playerSearch ? listState("empty", "No player found", "No player's name starts with that.") : listState("empty", "Nobody is rated yet", "Play a rated game to be the first: two sides of players, no AI, no sim mods."))
        : `<table class="slots"><thead><tr><th>#</th><th>Player</th><th>Rating</th><th>Games</th><th>Wins</th></tr></thead><tbody>${list.map((p, i) => `<tr><td class="spot">${S.playerSearch ? "" : i + 1}</td><td class="cut">${flagOf(p)}${nameLink(p.name)}</td><td><b>${p.rated ? p.rating : "—"}</b></td><td>${p.games}</td><td>${p.wins}</td></tr>`).join("")}</tbody></table>`;
      return `${pageHead("Players", "A rated game: two sides of players, no AI, no sim mods, three minutes or longer. A new player starts unrated.", backHtml())}${rpWindowHtml()}
        <div class="play ${S.profile ? "one-player" : ""}">
          <div style="display:grid; gap:16px; align-content:start">${friendsHtml()}
          <div class="panel"><div class="panel-head"><span class="panel-title">${S.playerSearch ? "Found" : "Leaderboard"}</span>${S.me && S.me.rated ? `<span class="faint" style="font-size:12px">You: ${S.me.rating}</span>` : ""}</div>
            <div class="panel-body" id="plBoard"><div class="filters"><input type="search" autocomplete="off" id="plSearch" placeholder="Find a player" value="${esc(S.playerSearch)}"></div>${board}</div></div>
          </div>
          <div style="display:grid; gap:16px; align-content:start; min-width:0">${profileHtml()}${playerReplaysHtml()}${adminHtml()}</div>
        </div>`;
    },

    replays() {
      // (the app's list: newest first; 2026-11-28. Saved games, 2026-11-29: Continue is the engine's own "continue"
      // launch. Only this engine's: one engine, by request)
      const e = engineOf();
      const can = (kind) => installed(e) && (e.launches || []).includes(kind);
      const saves = ours(S.saves), replays = ours(S.replays);
      // (an online game's save: Resume online, in a lobby of its own; task F)
      const signedIn = S.online && S.online.user;
      const saveAction = (r) => r.online ? (signedIn ? `<button class="btn primary" data-resume="${esc(r.file)}" title="Host a lobby of it: its players take their seats back">Resume online</button>` : `<span class="faint">Sign in to resume it</span>`)
        : can("continue") ? `<button class="btn primary" data-continue="${esc(r.file)}">Continue</button>` : "";
      const savesHtml = saves.length ? `<div class="panel" style="margin-bottom:16px"><div class="panel-head"><span class="panel-title">Saved games</span><span class="tag">${saves.length}</span></div>
          <div class="panel-body"><table class="slots"><thead><tr><th>Name</th><th title="The game's own profile: the folder the game files this under. Games started here are played under your account's name (online) or the name in Settings (skirmish and LAN).">Game profile</th><th>Saved</th><th>Size</th><th></th></tr></thead><tbody>
          ${saves.map((r) => `<tr title="${esc(r.file || "")}"><td><b data-no-i18n>${esc(r.name)}</b>${r.online ? `<br><span class="faint" style="font-size:12px"><span>Online</span> · ${seatLinks(r.online)}</span>` : ""}</td><td class="muted" data-no-i18n>${esc(r.profile || "")}</td>
            <td>${esc(r.date || "")}</td><td class="muted">${esc(fileSize(r.bytes || 0))}</td>
            <td style="text-align:right">${saveAction(r)}</td></tr>`).join("")}
          </tbody></table>
          <p class="faint" style="font-size:12.5px; margin-top:12px">Save a game from its menu (Save Game). Continue plays it back to where you saved, as fast as it goes, then it's yours again. An online game's save resumes online: its players take their seats back, and an AI plays any seat nobody takes.</p></div></div>` : "";
      const head = pageHead("Replays", "Every game is recorded. Online games are also kept on the server, and anyone signed in can watch them.", "", phCount(replays.length)) + rpWindowHtml();
      if (replays.length && rpCards()) {
        const shown = replays.slice(0, S.rpMore);
        return head + vaultHtml() + savesHtml + `<div class="panel"><div class="panel-head"><span class="panel-title">Your replays</span><span class="row" style="gap:10px"><span class="tag">${replays.length}</span>${rpViewSeg()}</span></div>
          <div class="panel-body"><div class="rp-grid">${shown.map((r) => rpCardHtml(rpOfFile(r))).join("")}</div>
          ${replays.length > shown.length ? `<div class="row" style="margin-top:12px; gap:10px; align-items:center"><button type="button" class="btn ghost" id="rpMore">Show more</button><span class="faint" style="font-size:12.5px">${shown.length} of ${replays.length} replays</span></div>` : ""}
          <p class="faint" style="font-size:12.5px; margin-top:12px">The last game is kept as LastGame, the ones before it by their date.</p></div></div>`;
      }
      if (replays.length) {
        return head + vaultHtml() + savesHtml + `<div class="panel"><div class="panel-head"><span class="panel-title">Your replays</span><span class="row" style="gap:10px"><span class="tag">${replays.length}</span>${rpViewSeg()}</span></div>
          <div class="panel-body"><table class="slots"><thead><tr><th>Name</th><th title="The game's own profile: the folder the game files this under. Games started here are played under your account's name (online) or the name in Settings (skirmish and LAN).">Game profile</th><th>Recorded</th><th>Size</th><th></th></tr></thead><tbody>
          ${replays.map((r) => `<tr title="${esc(r.file || "")}"><td><b data-no-i18n>${esc(r.name)}</b>${r.about ? `<div class="rp-about"><span data-no-i18n>${esc(mapTitle(r.about.map))}</span></div>${replayWho(r.about.players, 1)}${replayTags(r.about)}` : ""}</td><td class="muted" data-no-i18n>${esc(r.profile || "")}</td>
            <td>${esc(r.date || "")}</td><td class="muted">${esc(fileSize(r.bytes || 0))}</td>
            <td style="text-align:right; white-space:nowrap">${Api.replaySetup ? `<button class="btn ghost" data-rehost="${esc(r.file)}" title="A battle set up as this one was: its map, options, mods and armies">Rehost</button> ` : ""}${can("replay") ? `<button class="btn ghost" data-watch="${esc(r.file)}">Watch</button>` : ""}</td></tr>`).join("")}
          </tbody></table>
          <p class="faint" style="font-size:12.5px; margin-top:12px">The last game is kept as LastGame, the ones before it by their date.</p></div></div>`;
      }
      return head + vaultHtml() + savesHtml + `<div class="panel empty">
        <svg viewBox="0 0 24 24"><path d="M4 12a8 8 0 1 0 2.4-5.7M4 4v4h4M12 8v4l3 2"/></svg>
        <h2>No replays yet</h2><p class="muted">Your replays show here, ready to watch, after your first battle.</p>
        <div style="margin-top:16px"><button class="btn primary" data-go="play">Play a skirmish</button></div></div>`;
    },

    // (requested: a patch notes page with the changes from the original game and the engine,
    // by area; D.changes)
    patch() {
      return `${pageHead("Patch notes", "What is different from the original Supreme Commander: Forged Alliance, by area. Who made each part: see Credits.", `<span class="tag">${esc(S.online && S.online.launcher ? "Launcher " + S.online.launcher : D.version)}</span>${gameBuild() ? `<span class="tag accent">Game ${esc(gameBuild())}</span>` : ""}`)}
        <div class="patch-grid">${D.changes.map((c) => `<div class="panel"><div class="panel-head"><span class="panel-title">${esc(c.area)}</span><span class="tag">${esc(c.who)}</span></div>
          <div class="panel-body"><ul class="change-list">${c.items.map(([h, b]) => `<li><b>${esc(h)}</b><span>${esc(b)}</span></li>`).join("")}</ul></div></div>`).join("")}</div>`;
    },

    // (requested: an About page; D.about, in the creator's own voice)
    about() {
      const a = D.about, s = a.support;
      // (2026-12-06: the tip ask and the project's pages under it; Ko-fi first, the one-click tip)
      const support = s ? `<div class="panel about support-panel"><div class="panel-head"><span class="panel-title">${esc(s.title)}</span></div>
          <div class="panel-body">${s.paragraphs.map((x) => `<p>${esc(x)}</p>`).join("")}
            <div class="support-links">${(D.links || []).map((l) => `<button type="button" class="btn ${l.key === "kofi" ? "mag" : l.key === "patreon" || l.key === "boosty" ? "primary" : "ghost"}" data-link="${esc(l.key)}">${LINK_ICONS[l.key] || ""}<span>${esc(l.label)}</span></button>`).join("")}</div></div></div>` : "";
      return `${pageHead(a.title)}
        <div class="panel about"><div class="panel-body">${a.paragraphs.map((x) => `<p>${esc(x)}</p>`).join("")}
          <p class="about-sign">\u2014 ${esc(a.signature)}</p></div></div>${support}`;
    },

    // (requested: a Credits page; D.credits)
    credits() {
      const t = D.tribute;
      const tribute = t ? `<div class="panel tribute"><div class="panel-head"><span class="panel-title">${esc(t.title)}</span></div>
          <div class="panel-body"><p class="tribute-lead">${esc(t.lead)}</p>${t.paragraphs.map((p) => `<p>${esc(p)}</p>`).join("")}
            <p class="tribute-thanks">${esc(t.thanks)}</p>${t.link ? `<button type="button" class="btn primary" data-link="${esc(t.link.key)}">${esc(t.link.label)}</button>` : ""}</div></div>` : "";
      return `${pageHead("Credits", "Who made what Reforged is built from, and under which licence. The licence texts are in the licenses folder of your install.")}
        ${tribute}<div class="credits">${D.credits.map((c) => `<div class="panel"><div class="panel-head"><span class="panel-title">${esc(c.title)}</span></div>
          <div class="panel-body"><dl class="credit-list">${c.lines.map(([k, v]) => `<dt>${esc(k)}</dt><dd>${esc(v)}</dd>`).join("")}</dl></div></div>`).join("")}</div>`;
    },

    // (vault5, 0.22.3) The Map Vault: the menu's Maps opens on the vault's list. Its Installed tab holds what the player
    // got from the vault or put in their maps folder; the game's own maps are only in a game's setup (the map pickers)
    maps() {
      const o = S.online;
      const vaultOk = !!(Api.vaultMaps && o && o.configured && o.user);
      const here = S.mapTab === "maker" && mmOffered() ? "maker" : S.mapTab === "yours" || !vaultOk ? "yours" : "vault";
      const own = S.maps.filter((m) => m.source === "yours");
      const right = here !== "yours" ? "" : `${genButton("maps")}${Api.openFolder ? `<button class="btn" data-folder="maps" title="Reforged's own maps folder">Open maps folder</button>` : ""}${Api.refreshMaps ? `<button class="btn ghost" id="refreshMaps">Look for new maps</button>` : ""}`;
      const vn = S.vaultMaps ? S.vaultMaps.filter((v) => v.status === "approved").length : null;
      const tabList = (vaultOk ? [["vault", "Map vault", vn]] : []).concat([["yours", "Installed", own.length]], mmOffered() ? [["maker", "Map Maker", null]] : []);
      const tabs = `<div class="mp-head"><div class="mp-tabs" role="tablist" aria-label="Map Vault">${tabList.map(([k, t, n]) => `<button type="button" role="tab" class="mp-tab ${k === here ? "on" : ""}" data-maptab="${k}" aria-selected="${k === here}">${t}${phCount(n)}</button>`).join("")}</div>${right ? `<div class="mp-head-right">${right}</div>` : ""}</div>`;
      if (here === "maker") return mapMakerView(tabs);
      const bar = window.VaultUpd ? VaultUpd.barHtml() : "";
      if (here === "vault") return mapVaultView(tabs + bar);
      const q = S.filter.q.trim().toLowerCase();
      const list = own.filter((m) => !q || m.name.toLowerCase().includes(q) || m.folder.toLowerCase().includes(q));
      return `${tabs}${bar}<p class="ph-note">${vaultOk ? "The maps on this PC: those you got from the vault and those you put there yourself. To play on a map, pick it when you set up a battle (Skirmish, or a lobby)." : "The maps on this PC. Sign in on the Multiplayer page to see the Map Vault. To play on a map, pick it when you set up a battle (Skirmish, or a lobby)."}</p>
        ${foldersHtml("maps")}${(S.mapsAside || []).map((t) => `<div class="mod-warn" data-mapaside="1">${esc(t)}</div>`).join("")}
        ${mapProblemsHtml()}${shareFormHtml()}${S.share ? "" : ownMapsHtml()}
        <div class="filters"><input type="search" autocomplete="off" id="mapSearch" placeholder="Search ${own.length} maps" value="${esc(S.filter.q)}"></div>
        <div class="map-grid" style="grid-template-columns:repeat(auto-fill,minmax(170px,1fr)); max-height:none">${list.map(installedMapCard).join("") || (own.length ? noMapHtml() : listState("empty", "No maps installed yet", vaultOk ? "Get one in the Map vault tab, or put a map's folder in Reforged's maps folder." : "Put a map's folder in Reforged's maps folder, then press Look for new maps."))}</div>`;
    },

    // (vault5, 0.22.3) The Mod Vault: the community vault's mods (and the signed vault's) with an Installed tab. The mods
    // window is only in a game's setup: there each mod is picked
    mods() {
      const o = S.online;
      const vaultOk = !!(window.CVault && Api.cvMods && o && o.configured && o.user);
      const here = S.modTab === "yours" || !vaultOk ? "yours" : "vault";
      const own = S.mods.filter((m) => !m.builtin && (m.removable || m.shipped));  // (the player's mods and those that come with Reforged, SHIPPED_MODS: not the game's own)
      const right = here !== "yours" ? "" : `${Api.openFolder ? `<button class="btn" data-folder="mods" title="Reforged's own mods folder">Open mods folder</button>` : ""}<button class="btn ghost" id="modsRescan">Look for new mods</button>`;
      const tabList = (vaultOk ? [["vault", "Mod vault", null]] : []).concat([["yours", "Installed", own.length]]);
      const tabs = `<div class="mp-head"><div class="mp-tabs" role="tablist" aria-label="Mod Vault">${tabList.map(([k, t, n]) => `<button type="button" role="tab" class="mp-tab ${k === here ? "on" : ""}" data-modtab="${k}" aria-selected="${k === here}">${t}${phCount(n)}</button>`).join("")}</div>${right ? `<div class="mp-head-right">${right}</div>` : ""}</div>`;
      const bar = window.VaultUpd ? VaultUpd.barHtml() : "";
      if (here === "vault") { const sg = signedModCards(); return CVault.modsView(tabs + bar + sg.note, sg.cards); }
      return `${tabs}${bar}${installedModsHtml(own, vaultOk)}`;
    },

    settings() {
      const i = S.install || {};
      const e = engineOf();
      const o = S.online || {};
      return `${pageHead("Settings")}<div class="settings">
        ${Api.onlinePassword && o.user ? `<div class="panel"><div class="panel-head"><span class="panel-title">Your account</span><span class="faint" style="font-size:12px" data-no-i18n>${esc(o.user)}</span></div><div class="panel-body">
          ${nameHtml()}<label class="lbl">Change your password</label><div class="fields" style="display:grid; gap:8px; max-width:320px"><input type="password" id="pwOld" placeholder="Your password now" autocomplete="current-password">
          <input type="password" id="pwNew" placeholder="A new one (8 or more)" autocomplete="new-password"><input type="password" id="pwNew2" placeholder="The new one again" autocomplete="new-password"></div>
          <div style="margin-top:10px"><button class="btn" id="pwChange">Change it</button></div></div></div>` : ""}
        ${Api.onlineSettings && o.user ? `<div class="panel"><div class="panel-head"><span class="panel-title">Privacy</span></div><div class="panel-body">
          ${S.shareReplays == null ? S.shareError ? failState(S.shareError, "Your privacy choices", "share", "Your privacy choices could not be loaded") : `<p class="faint" style="font-size:12.5px; margin:0">${S.shareReplaysAsked ? "This choice isn't available from the server just now (an older server doesn't have it)." : "Asking the server…"}</p>`
            : `<button type="button" class="btn ${S.shareReplays ? "primary" : ""}" id="shareReplaysToggle" style="white-space:normal; height:auto; min-height:36px; padding-top:8px; padding-bottom:8px; text-align:left; max-width:100%">${S.shareReplays ? "Share my online replays with everyone: on" : "Share my online replays with everyone: off"}</button>
          <p class="faint" style="font-size:12.5px; margin:10px 0 0">On: any signed-in player can watch the online games you play, live (a few minutes behind) and as replays afterwards. Off: only the players of the game can, in both. When another player of a game has it off, that game stays private to its players. It counts for your earlier games too.</p>`}</div></div>` : ""}
        ${flagSettingHtml()}
        ${lookSettingHtml()}
        ${window.CVault && Api.cvLookup ? `<div class="panel"><div class="panel-head"><span class="panel-title">Maps and mods</span></div><div class="panel-body">
          <label class="gen-check" style="margin:0"><input type="checkbox" id="setAutoGet" data-cv-auto="1" ${CVault.state.auto ? "checked" : ""}> <span>Download missing maps and mods automatically</span></label>
          <p class="faint" style="font-size:12.5px; margin:10px 0 0">For lobbies you join, replays and live games: what you don't have comes from the vault, where an admin approves every map and mod. Mods run code on your computer. Off: you are asked before a mod is downloaded.</p></div></div>` : ""}
        <div class="panel"><div class="panel-head"><span class="panel-title">Language</span></div><div class="panel-body">
          <div class="seg" id="langSeg" data-no-i18n>${[["en", "English"], ["ru", "Русский"]].map(([k, n]) => `<button type="button" data-setlang="${k}" lang="${k}" class="${(window.I18N ? window.I18N.lang : "en") === k ? "on" : ""}">${n}</button>`).join("")}</div>
          <p class="faint" style="font-size:12.5px; margin:10px 0 0">The launcher's words. The game keeps its own language.</p>
          <p style="font-size:12.5px; margin:8px 0 0"><button type="button" class="link" id="welcomeAgain">Show the first-start card again</button></p></div></div>
        ${Look.panel()}
        ${Sounds.panel()}
        ${serverRouteHtml()}
        <div class="panel"><div class="panel-head"><span class="panel-title">You</span></div><div class="panel-body">
          <label class="lbl" for="playerName">Name in skirmish and LAN games</label><div class="row" style="gap:8px; flex-wrap:wrap"><input type="text" id="playerName" value="${esc(S.playerName)}" maxlength="24" style="width:260px">
            ${o.user && S.playerName !== o.user ? `<button type="button" class="btn tiny" id="useAccountName">Use my account's name</button>` : ""}</div>
          <p class="faint" style="font-size:12.5px; margin:10px 0 0">Online, you play under your account's name.${o.user ? ` <span class="name-line" data-no-i18n>${esc(o.user)}</span>` : ""}</p>
          ${S.gameProfile ? `<p class="faint" style="font-size:12.5px; margin:8px 0 0">The game's own profile: <span class="name-line" data-no-i18n>${esc(S.gameProfile)}</span></p>
          <p class="faint" style="font-size:12.5px; margin:4px 0 0">The game's profile is its own name for you: it shows in the game's menus, and your replays and saved games are filed under it (the Game profile column). Games started here are played under the names above.</p>` : ""}</div></div>
        <div class="panel"><div class="panel-head"><span class="panel-title">Display</span></div><div class="panel-body">
          <div class="row"><div class="seg" id="modeSeg"><button data-mode="window" class="${S.fullscreen ? "" : "on"}">Window</button><button data-mode="full" class="${S.fullscreen ? "on" : ""}">Full screen</button></div>
          <select id="sizeSel" ${S.fullscreen ? "disabled" : ""}>${GAME_SIZES.map((s) => `<option ${s === S.size ? "selected" : ""}>${s}</option>`).join("")}</select></div>
          <p class="faint" style="font-size:12.5px; margin:10px 0 0">Graphics options (upscaling, frame rate, the remastered looks) are in the game's own Options menu. The units' icons: Options, Interface tab, Strategic Icon Size.</p>
          <p class="faint" style="font-size:12.5px; margin:6px 0 0">Text and panels too small in the game? Options, Interface tab, Interface Scale (100% to 250%). The search box at the top of Options finds it.</p></div></div>
        <div class="panel wide"><div class="panel-head"><span class="panel-title">Your game</span><span class="tag ${i.ok ? "accent" : "soon"}">${i.ok ? "Found" : "Not found"}</span></div><div class="panel-body">
          <dl class="kv"><dt>Game folder</dt><dd>${esc(i.gameDir || "Not found")}</dd>${i.gameVersion ? `<dt>Game version</dt><dd>${esc(i.gameVersion)}</dd>` : ""}${i.ok && i.gameStore ? `<dt>Copy</dt><dd id="gameCopy">${esc(i.gameStore)}</dd>` : ""}${i.ok && i.gameExe ? `<dt>Game program</dt><dd data-no-i18n>bin\\${esc(i.gameExe)}</dd>` : ""}${i.ok && (i.gameLanguages || []).length ? `<dt>Languages</dt><dd data-no-i18n>${esc(i.gameLanguages.join(", "))}</dd>` : ""}
          ${Api.setGameDir ? `<dt>Your own folder</dt><dd><div class="row" style="gap:8px; flex-wrap:wrap">
            <input type="text" id="gameDir" value="${esc(i.setDir || "")}" placeholder="Leave empty: found by itself" style="flex:1; min-width:min(220px, 100%)">
            <button class="btn" id="useGameDir">Use</button>${Api.gameBrowse ? `<button class="btn" id="browseGameDir">Browse…</button>` : ""}${i.setDir ? `<button class="btn ghost" id="autoGameDir">Find it again</button>` : ""}</div></dd>` : ""}</dl>
          ${gameWhyErr(i) ? `<p class="faint" id="gameWhy" data-no-i18n style="font-size:12.5px; margin:10px 0 0">${esc(gameWhy(gameWhyErr(i)))}</p>` : ""}
          <p class="faint" style="font-size:12.5px; margin-top:12px">You need your own copy of Supreme Commander: Forged Alliance. The launcher only reads its folder: it never changes or copies the game's files.</p></div></div>
        ${window.UnitModels && Api.unitPacks ? UnitModels.panel() : ""}
        ${Api.hotkeysRead && window.Hotkeys ? Hotkeys.panel() : ""}
        ${Api.keyImportPreview ? KeyImport.panel(S.keyImport) : ""}
        ${Api.settingsBackup ? SettingsBackup.panel(S.sbk) : ""}
        ${S.content.length ? `<div class="panel"><div class="panel-head"><span class="panel-title">Downloads</span></div><div class="panel-body">
          ${S.content.map((c) => `<div class="dl-item"><span><b>${esc(c.name)}</b><br><span class="faint" style="font-size:12.5px">${c.downloadBytes ? esc(mb(c.downloadBytes)) + ", once" : ""}</span></span>
            <span>${c.installed ? `<span class="tag accent">Ready</span>` : c.installable ? `<button type="button" class="btn" data-content="${esc(c.id)}" ${S.contentBusy ? "disabled" : ""}>Get it</button>` : `<span class="tag soon">Missing</span>`}</span></div>
            ${!c.installed && c.installable && Api.contentFile ? Problems.fileButton(c.id) : ""}`).join("")}
          <p class="faint" style="font-size:12.5px; margin-top:10px">Each player's launcher downloads these itself, from their makers, and checks each one before it's used.</p></div></div>` : ""}
        ${Api.discordState ? `<div class="panel"><div class="panel-head"><span class="panel-title">Discord</span></div><div class="panel-body">
          ${S.discord && S.discord.configured ? `<button class="btn ${S.discord.on ? "primary" : ""}" id="discordToggle">${S.discord.on ? "Showing your game on Discord: on" : "Show your game on Discord: off"}</button>
            <p class="faint" style="font-size:12.5px; margin:10px 0 0">Your Discord profile shows what you're doing here: in a lobby, in a battle, on which map. Only while Discord's own app runs on this PC.${S.discord.on && S.discord.error ? " Now: " + esc(plainError(S.discord.error, "Discord's app isn't running.")) : ""}</p>`
          : `<p class="faint" style="font-size:12.5px; margin:0">Showing your game on Discord isn't available in this version yet.</p>`}</div></div>` : ""}
        ${S.online && S.online.configured ? `<div class="panel"><div class="panel-head"><span class="panel-title">Muted players</span></div><div class="panel-body">
          ${S.mutedNames.length ? S.mutedNames.map((n) => `<div class="mod-row"><b>${nameIn(n)}</b><button class="btn ghost tiny" data-mutename="${esc(n)}">Show their chat</button></div>`).join("")
            : `<p class="faint" style="font-size:12.5px; margin:0">Nobody. Mute a player from their page (Players) to hide their lines in your lobby chat, on this PC only.</p>`}</div></div>` : ""}
        ${Api.readLog ? logsPanel() : ""}
        ${Api.reportCollect ? `<div class="panel" data-no-i18n><div class="panel-head"><span class="panel-title">${esc(RF.w("settingsReport"))}</span></div><div class="panel-body">
          <p class="faint" style="font-size:12.5px; margin:0 0 10px">${esc(RF.w("settingsReportNote"))}</p>
          <button type="button" class="btn" id="reportProblem">${esc(RF.w("settingsReport"))}</button>
          <p class="faint" style="font-size:12px; margin:10px 0 0" id="routeLine">${esc(S.routes && S.routes.lastUsed ? RF.w("routeLast", { route: RF.w("route_" + S.routes.lastUsed) }) : RF.w("routeNone"))}</p></div></div>` : ""}
        ${Api.updateCheck && S.online && S.online.configured ? updPanelHtml() : ""}
        <div class="panel"><div class="panel-head"><span class="panel-title">About</span></div><div class="panel-body">
          <dl class="kv"><dt>Launcher version</dt><dd>${esc(o.launcher || D.version.replace(/^Launcher /, ""))}</dd><dt>Game version</dt><dd>${esc(gameBuild() || "Not installed")}${testing() ? ` <span class="tag gold">Test build</span>` : ""}</dd></dl>
          <p class="faint" style="font-size:12.5px; margin-top:12px; line-height:1.5">An unofficial fan project, free, and not affiliated with or endorsed by the owners of Supreme Commander. Third-party credits and licences: <b>licenses\\NOTICE.txt</b> in the install folder.</p></div></div>
      </div>`;
    },
  };

  // ---- pieces ----
  // The Fatboy as a hologram on the home page, in the featured map's place (requested: the Fatboy's render
  // made into a hologram in place of the map picture on the home page, turning as the
  // map did): a community model of the UEF's experimental, rendered turning once in Blender and made into blue light on
  // black (media/fatboy-holo.webm, 15 s a turn, 0.8 MB; the page lays it on as light), over a projector pad drawn here.
  // One stage for the whole session, put back in its slot each time the page is drawn, so the turn never restarts (a
  // video taken out of the page and put back in the same task plays on).
  let unitHolo = null;
  function holoUnit() {
    if (!unitHolo) {
      unitHolo = document.createElement("div");
      unitHolo.className = "uh-stage";
      unitHolo.setAttribute("aria-hidden", "true");
      unitHolo.innerHTML = `<i class="uh-beam"></i><i class="uh-pad"></i><i class="uh-ring r12"></i><i class="uh-ring r21"></i><i class="uh-ticks"><b></b></i>
        <video class="uh-video" src="media/fatboy-holo.webm" muted loop playsinline preload="auto" disablepictureinpicture disableremoteplayback tabindex="-1"></video>`;
    }
    return unitHolo;
  }
  // (it turns only on the home page, in a window looked at, and not for players who asked for less motion)
  function holoPlay() {
    const v = unitHolo && unitHolo.querySelector("video");
    if (!v) return;
    const still = !document.contains(v) || document.body.classList.contains("calm") || matchMedia("(prefers-reduced-motion: reduce)").matches;
    if (still) v.pause();
    else v.play().catch(() => { /* (not loaded yet: its first picture stays) */ });
  }
  // The game's recent logs (G1: the last after a crash): newest first, each with how it ended
  const LOG_STATUS = { closed: ["Closed normally", "accent"], crashed: ["Crashed", "warn"], running: ["Running", "accent"], ended: ["Ended without closing", "soon"] };
  function logsPanel() {
    const logs = ours(S.logs);
    const rows = logs.slice(0, 12).map((l) => {
      const [text, cls] = LOG_STATUS[l.status] || [l.status, ""];
      return `<tr title="${esc(l.file)}"><td>${esc(l.started)}</td><td><span class="tag ${cls}">${esc(text)}</span></td>
        <td class="muted">${esc(Math.max(1, Math.round((l.bytes || 0) / 1024)))} KB</td><td style="text-align:right"><button class="btn ghost" data-log="${esc(l.file)}">View</button></td></tr>`;
    }).join("");
    return `<div class="panel" style="grid-column:1 / -1"><div class="panel-head"><span class="panel-title">Game logs</span><span class="tag">${logs.length}</span></div>
      <div class="panel-body">${rows ? `<table class="slots"><thead><tr><th>Started</th><th>How it ended</th><th>Size</th><th></th></tr></thead><tbody>${rows}</tbody></table>`
        : `<p class="muted">No logs yet: every game the launcher starts writes one.</p>`}
      <p class="faint" style="font-size:12.5px; margin-top:12px">"Ended without closing" means the game was closed by force, froze, or lost power. Send the log with a bug report.</p></div></div>`;
  }
  async function showLog(file) {
    const r = await Api.readLog(file);
    if (!r.ok) return toast(plainError(r.error, "The log could not be read"), 6000);
    const [text] = LOG_STATUS[r.status] || [r.status];
    $("#logTitle").textContent = `Game log: ${text}`;
    $("#logNote").textContent = (r.cut ? "The end of the log. " : "") + r.file;
    $("#logText").textContent = r.text;
    $("#logDialog").showModal();
    const pre = $("#logText");
    pre.scrollTop = pre.scrollHeight;  // (the end first: a crash is there)
  }
  async function watch(file) {
    const r = ours(S.replays).find((x) => x.file === file);
    if (!r) return;
    if (!(await filesForReplay(r.file))) return;
    const res = await Api.launch({ engine: r.engine, kind: "replay", replay: r.file, game_build: await gameForReplay(r.file), fullscreen: S.fullscreen, size: S.size });
    toast(res.ok ? `Opening ${r.name}…` : "Could not open it: " + plainError(res.error, "try again in a moment."), res.ok ? 2600 : 6000);
  }
  async function continueSave(file) {  // (a saved game: the engine's "continue" launch, its --load)
    const r = ours(S.saves).find((x) => x.file === file);
    if (!r) return;
    const setup = Api.replaySetup ? await Api.replaySetup(r.file).catch(() => null) : null;
    const lies = await saveInSharedOff(setup);
    if (lies) return toast(lies, 14000);
    await mapUnsaid(setup, true);
    const build = await gameForReplay(r.file, true);  // ([oldsave] the version that wrote it)
    const res = await Api.launch({ engine: r.engine, kind: "continue", save: r.file, game_build: build, fullscreen: S.fullscreen, size: S.size });
    if (res.ok && !res.preview && window.Campaign) Campaign.launched(res.log, build);  // (it may be a mission's)
    toast(res.ok ? (build ? `Continuing ${r.name} with game version ${build}, which saved it: it catches up first…` : `Continuing ${r.name}: it catches up first…`) : "Could not continue it: " + plainError(res.error, "try again in a moment."), res.ok ? 3200 : 6000);
  }
  // (TODO 268) What this saved game was played with lies in a shared folder that is switched off, and not here: said, and it isn't started
  // (without its map it can't go on, without its mods it goes another way). "" when nothing is missing there
  async function saveInSharedOff(r) {
    if (!r || !r.ok) return "";
    const map = String(r.map || ""), same = (m) => m.folder.toLowerCase() === map.toLowerCase(), hash = mapHashIn(r.options, map);
    let offMap = [];
    if (sharedOf("maps") && !sharedOf("maps").on && map && !isGen(map) && !builtinMaps().some(same)) {
      S.maps = await Api.maps();
      const i = hash && S.maps.some(same) ? await readMapInfo(S.maps.find(same).folder, true) : null;
      if (!S.maps.some(same)) offMap = await sharedOff("maps", [map]);
      else if (i && i.copies.length && !i.copies.some((c) => c.files === hash)) offMap = await sharedOff("maps", [`${map}|${hash}`]);
    }
    let mods = [];
    if (sharedOf("mods") && !sharedOf("mods").on && (r.mods || []).length) {
      S.mods = await Api.mods();
      mods = await modsInSharedOff((r.mods || []).filter(modLacking));
    }
    if (!offMap.length && !mods.length) return "";
    return `This saved game can't go on yet. ${offMap.length ? `Its map (${map}) is in the shared folder, which is switched off (Map Vault, Installed). ` : ""}${mods.length ? `Its mods (${mods.map((x) => x.name || x.uid).join(", ")}) are in the shared folder, which is switched off (Mod Vault, Installed). ` : ""}Turn the folder on there, then continue.`;
  }
  // (a sim mod of a replay or saved game that isn't here, or only in another version)
  function modLacking(x) {
    const m = S.mods.find((y) => y.uid === x.uid), v = modVer(x.version);
    return !!x.uid && x.ui_only !== true && !(m && (m.builtin || !m.removable || !v || copiesOf(m).some((c) => sameVer(c.version, v))));
  }
  // (of these, those a switched-off shared folder has: in that version when ours has another)
  async function modsInSharedOff(list) {
    const key = (x) => (S.mods.some((m) => m.uid === x.uid) ? `${x.uid}|${f32Ver(x.version)}` : x.uid);
    const off = await sharedOff("mods", list.map(key));
    return list.filter((x) => off.includes(key(x)));
  }
  // (U2, 2026-12-11: size, official or custom, old versions hidden)
  // A custom map's folder "name.v0003": its name and its version. The newest version of a name is the one kept when old versions
  // are hidden; the map picked now is always listed.
  const mapVersion = (folder) => { const v = /^(.*)\.v(\d+)$/i.exec(folder); return v ? [v[1].toLowerCase(), +v[2]] : [String(folder).toLowerCase(), 0]; };
  // (pg-launcher, 0.23.3) The types of map the lists can show (the catalog's `kind`, src-tauri/src/catalog.rs kind_of). Standard first, and
  // the one the lists show until the player chooses: survival and the like are in the survival playground (Reforged Survival).
  const MAP_TYPES = [["standard", "Standard"], ["survival", "Survival"], ["tower", "Tower defence"], ["versus", "Versus"], ["scripted", "Scripted"]];
  const mapType = (m) => (m && MAP_TYPES.some(([k]) => k === m.kind) ? m.kind : "standard");
  // The maps of the survival playground that come with the game build (playground-data.js) as the catalog would list them, for the Type
  // filter and the map's own options; not in S.maps, which is of the folders on disk. A folder the player also has is theirs.
  const builtinListing = () => builtinMaps().filter((b) => b.listed && !S.maps.some((m) => m.folder.toLowerCase() === b.folder.toLowerCase()));
  const listedMaps = () => S.maps.concat(builtinListing());
  function filteredMaps(skipType) {
    const f = S.filter;
    const q = f.q.trim().toLowerCase();
    const p = f.players;
    const newest = {};
    const pool = listedMaps();
    if (f.hideOld) pool.forEach((m) => { if (m.source === "yours" || m.playground) { const [n, v] = mapVersion(m.folder); newest[n] = Math.max(newest[n] || 0, v); } });
    const sizeOk = (m) => !f.size || (f.sizeCmp === "ge" ? m.km >= f.size : f.sizeCmp === "le" ? m.km <= f.size : m.km === f.size);
    const kindOk = (m) => f.kind === "all" || (f.kind === "official" ? m.source !== "yours" && !m.builtin : m.source === "yours");
    const current = (m) => f.hideOld && m.source === "yours" && m.folder !== S.map && mapVersion(m.folder)[1] < newest[mapVersion(m.folder)[0]];
    // (the map picked now is always listed, whatever its type: an old choice of a survival map keeps working; in a lobby, the lobby's map)
    const lobbyMap = S.view === "multiplayer" && inLobby() ? S.online.lobby.setup.map : null;
    const typeOk = (m) => skipType || f.type === "all" || !MAP_TYPES.some(([k]) => k === f.type) ? true : mapType(m) === f.type || m.folder === S.map || m.folder === lobbyMap;
    return pool.filter((m) => (!q || m.name.toLowerCase().includes(q) || m.folder.toLowerCase().includes(q)) &&
      (!p || (p === 8 ? m.players >= 8 : m.players === p)) && sizeOk(m) && kindOk(m) && !current(m) && typeOk(m));
  }
  // The maps that match the search and the other filters but are of a type the list is not showing, counted by type: { survival: 2, ... }
  function otherTypeCounts() {
    const f = S.filter;
    if (f.type === "all" || !MAP_TYPES.some(([k]) => k === f.type)) return {};
    const shown = new Set(filteredMaps().map((m) => m.folder));
    const out = {};
    filteredMaps(true).forEach((m) => { if (!shown.has(m.folder)) out[mapType(m)] = (out[mapType(m)] || 0) + 1; });
    return out;
  }
  const typeName = (k) => (MAP_TYPES.find(([x]) => x === k) || [0, k])[1];
  // (under the lists: what the type filter keeps out: a line per type while a name is searched; a hint to the playground on Standard)
  function typeNotes() {
    const f = S.filter, n = otherTypeCounts();
    const lines = f.q.trim() ? Object.keys(n).map((k) => `<div class="map-more" data-maptype-more="${esc(k)}"><span>${n[k]} more in ${esc(typeName(k))}</span><button type="button" class="btn ghost tiny" data-maptype="${esc(k)}">Show them</button></div>`).join("") : "";
    const hint = f.type === "standard" ? `<p class="faint map-type-hint" data-maptype-hint="1">Survival and tower defence maps are in Reforged Survival, in the Playground.</p>` : "";
    return lines + hint;
  }
  const mapFilterSave = () => { const { players, size, sizeCmp, kind, hideOld, type } = S.filter; store.set("mapFilter", { players, size, sizeCmp, kind, hideOld, type }); };
  // The picker's other filters and its Random map button (the same in Skirmish, Maps and the lobby's list)
  function mapFilterHtml() {
    const f = S.filter;
    return `<span class="map-filters2"><select id="mapSizeCmp" aria-label="Map size: how to compare">${[["eq", "Exactly"], ["ge", "At least"], ["le", "At most"]].map(([k, t]) => `<option value="${k}" ${f.sizeCmp === k ? "selected" : ""}>${t}</option>`).join("")}</select>
      <select id="mapSize" aria-label="Map size">${[0, 5, 10, 20, 40, 81].map((k) => `<option value="${k}" ${f.size === k ? "selected" : ""}>${k ? k + " km" : "Any size"}</option>`).join("")}</select>
      <select id="mapKind" aria-label="Official or custom maps">${[["all", "All maps"], ["official", "Official maps"], ["custom", "Custom maps"]].map(([k, t]) => `<option value="${k}" ${f.kind === k ? "selected" : ""}>${t}</option>`).join("")}</select>
      <select id="mapType" aria-label="Type of map">${MAP_TYPES.concat([["all", "All types"]]).map(([k, t]) => `<option value="${k}" ${f.type === k ? "selected" : ""}>${t}</option>`).join("")}</select>
      <label class="check mp-filter" title="A custom map with a newer version installed is not listed"><input type="checkbox" id="mapHideOld" ${f.hideOld ? "checked" : ""}> Hide old versions</label>
      <button type="button" class="btn ghost tiny" id="mapRandom" title="Pick one of the maps listed here">Random map</button></span>`;
  }
  // A map picked at random from those the filters list: in the host's lobby one with starts enough for its armies (when there is
  // one), and not the map it has; elsewhere the Skirmish page's, as a click on its card
  function randomMap() {
    const list = filteredMaps();
    if (!list.length) return toast("No map matches the filters.", 3000);
    const pick = (xs) => xs[Math.floor(Math.random() * xs.length)];
    if (S.view === "multiplayer" && inLobby() && lobbyHost()) {
      const st = S.online.lobby.setup, armies = st.slots.filter(isArmy).length;
      const fit = list.filter((m) => m.players >= armies && m.folder !== st.map);
      const m = pick(fit.length ? fit : list);
      S.lobbyMaps = false;
      return lobbyChange({ map: m.folder, spots: Math.max(2, m.players || 2) }, false);
    }
    const m = pick(list.length > 1 ? list.filter((x) => x.folder !== S.map) : list);
    S.map = m.folder; fitSlots(); save();
    toast(`Map: ${m.name}`, 2500);
    return S.view === "play" || hosting() ? render() : go("play");
  }
  // (attr: what a click does: data-map picks it for Skirmish, data-lmap for an online lobby's host)
  // (TODO 253) whose copy it is: a map in the shared folder and in Reforged's, with other files, is on the list once
  const mapWhose = (m) => (m.twice ? (m.ours ? "Reforged's copy" : "The shared folder's copy") : "Yours");
  function mapCard(m, picked = S.map, attr = "data-map") {
    return `<button class="map-card ${m.folder === picked ? "sel" : ""}" ${attr}="${esc(m.folder)}" title="${esc(m.name)}">
      ${m.preview ? `<img loading="lazy" src="${esc(preview(m))}" alt=""${picAttrs(m)}>` : `<div class="noimg${dieCls(m.folder, m)}"></div>`}
      <div class="mc"><div class="mn" data-no-i18n>${esc(m.name)}</div><div class="mm">${m.players} players · ${m.km} km${m.source === "yours" ? ` · <span style="color:var(--mag)">${mapWhose(m)}</span>` : ""}${m.generated ? ` · <span class="gen-mark">Generated</span>` : ""}${mapType(m) !== "standard" ? ` · <span class="kind-tag" data-kind="${esc(mapType(m))}">${esc(typeName(mapType(m)))}</span>` : ""}</div></div></button>`;
  }
  // (TODO 187, 0.23.16) The map chooser, one for the Skirmish page ("play"), a lobby ("lobby") and the page a lobby is made on ("host"): the
  // generator's button, the search and the filters, and every map that matches them
  const mapGridHtml = (maps, picked, attr) => maps.map((x) => mapCard(x, picked, attr)).join("") || noMapHtml();
  function mapPickHtml(where, maps, picked = S.map, attr = "data-map") {
    return `<div class="panel-head"><span class="panel-title">Choose a map</span><span class="row" style="gap:10px">${genButton(where)}<span class="faint" style="font-size:12px" id="mapCount">${maps.length} of ${listedMaps().length}</span></span></div>
      <div class="panel-body"><div class="filters"><input type="search" autocomplete="off" id="mapSearch" placeholder="Search maps" value="${esc(S.filter.q)}" aria-label="Search maps">
          <div class="seg" id="playerSeg">${[0, 2, 4, 6, 8].map((p) => `<button data-players="${p}" class="${S.filter.players === p ? "on" : ""}">${p ? p + (p === 8 ? "+" : "") : "All"}</button>`).join("")}</div>
          ${mapFilterHtml()}</div>
        <div class="map-grid ${where === "play" ? "" : "lobby-map-grid"}" id="mapGrid">${mapGridHtml(maps, picked, attr)}</div><div id="mapNotes">${typeNotes()}</div></div>`;
  }
  // The start positions on the map preview (the map catalog's start markers, in the order the engine hands armies
  // to the players). Row i of the armies table is start position i + 1. A map's preview is square: a map that is not
  // is centred in it, its long side filling it.
  // A marker shows the army's team number (a reported fault: five players on team 1 all showed 1); an FFA army
  // has no team and shows its colour only; an open start is an empty ring. The selected player's start is ringed.
  const humanIndex = () => S.slots.findIndex((s) => s.kind === "human");
  function selected() {
    const i = S.selSlot;
    return Number.isInteger(i) && S.slots[i] && S.slots[i].kind !== "open" ? i : humanIndex();
  }
  function spotMarkers(m) {
    if (!m.spots || !m.size) return "";
    const sel = selected();
    return m.spots.map((p, k) => {
      if (p.x === undefined) return "";
      const s = S.slots[k];
      if (!s) return "";
      const { left, top } = markAt(m, p.x, p.z);
      const open = s.kind === "open", you = s.kind === "human";
      const ai = s.kind === "ai" ? D.ais.find((a) => a.key === s.ai) : null;
      const who = open ? "Open" : you ? S.playerName + " (you)" : (ai ? ai.name : "AI");
      const team = !open && s.team > 0 ? String(s.team) : "";
      const style = `left:${left.toFixed(2)}%; top:${top.toFixed(2)}%;${open ? "" : ` background:${D.colors[s.color - 1]}`}`;
      const title = `Start ${k + 1}: ${who}${open ? "" : team ? " · Team " + team : " · free for all"}`;
      const cls = ["spot-mark", open ? "open" : "", you ? "you" : "", k === sel ? "sel" : ""].join(" ");
      return `<button class="${cls}" data-spot="${k}" style="${style}" title="${esc(title)}">${team}</button>`;
    }).join("");
  }
  // The selected player (you, unless another row was picked) moves to start position k; whoever was there takes the
  // old one (the rows swap, their start numbers stay). The selection follows the player.
  function moveToSpot(k) {
    const h = selected();
    if (h < 0 || !S.slots[k]) return;
    if (h !== k) {
      const a = S.slots[h], b = S.slots[k];
      S.slots[h] = Object.assign({}, b, { spot: a.spot });
      S.slots[k] = Object.assign({}, a, { spot: b.spot });
      save();
    }
    S.selSlot = k;
    render();
  }
  // The selection shown without drawing the page again (a select being opened must stay open).
  function applySelection() {
    const sel = selected();
    document.querySelectorAll("table.slots tr[data-row]").forEach((r) => r.classList.toggle("sel", +r.dataset.row === sel));
    document.querySelectorAll(".spot-mark").forEach((b) => b.classList.toggle("sel", +b.dataset.spot === sel));
  }
  // The faction buttons, a skirmish slot's and an online lobby's (launcher 0.16.3, 2026-12-08; a player's
  // suggestion, the factions shown by their logos in place of letters, made to look holographic like the map
  // on the home page): each faction's logo as a small hologram, lit in the faction's colour when picked. The
  // logos are the player's own game's (S.logos, loadLogos); Random's is ours. The letters until the logos load.
  const RANDOM_LOGO = "data:image/svg+xml," + encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 60 60">'
    + '<polygon points="30,5 52,17.5 52,42.5 30,55 8,42.5 8,17.5" fill="none" stroke="#fff" stroke-width="4.5"/>'
    + '<path d="M22.5 24a7.5 7.5 0 1 1 11 6.6c-2.4 1.3-3.5 2.6-3.5 5.4v1.5" fill="none" stroke="#fff" stroke-width="5" stroke-linecap="round"/>'
    + '<circle cx="30" cy="44.5" r="3.3" fill="#fff"/></svg>');
  function facButtons(current, attrs) {
    const any = Object.keys(S.logos).length > 0;
    return D.factions.map((f) => {
      const logo = any ? (f.key === "random" ? RANDOM_LOGO : S.logos[f.key]) : "";
      const face = logo ? `<span class="fac-holo"><i class="fac-logo" style="--logo:url('${logo}')"></i></span>` : `<span class="fac-letter">${f.name[0]}</span>`;
      return `<button class="fac ${current === f.id ? "on" : ""}" ${attrs(f)} title="${f.name}" style="--fc:${f.color}">${face}</button>`;
    }).join("");
  }
  // (each logo kept once it has loaded; the page drawn again if it shows faction buttons)
  async function loadLogos() {
    const got = Api.factionLogos ? await Api.factionLogos().catch(() => ({})) : {};
    let again = null;
    for (const [key, url] of Object.entries(got || {})) {
      const img = new Image();
      img.onload = () => {
        S.logos[key] = url;
        clearTimeout(again);
        again = setTimeout(() => { if (S.view === "play" || S.view === "multiplayer") render(); }, 60);
      };
      img.src = url;
    }
  }
  // (fix-loudsetup, 2026-12-21) What the Skirmish page says while a slot has "AI: LOUD": the credit, where it plays, and, when this
  // page can tell from the map's catalog entry (path nodes counted in its save, the starts and the map's size), which slots will
  // play the Reforged AI Advanced instead (the game's rule, ui/data/loud/canplay.lua, CanPlay: an army's start less than 20 units from the
  // map's edge; a map without AI path markers gets them made when the game starts). Not shown in Vanilla (the slots there are the game's own AI).
  // (TODO 226) The game's own number (MinEdge in that file), read from the installed game each time the Skirmish or Multiplayer page opens:
  // what is said here is what the game will do.
  const isLoud = (s) => s.kind === "ai" && nowAI(s.ai) === "loud";
  const loudEdge = () => S.loudEdge || 20;
  async function readLoudRule() {
    const r = Api.loudRule ? await Api.loudRule().catch(() => null) : null;
    if (!r || !(r.min_edge >= 0) || r.min_edge === loudEdge()) return;
    S.loudEdge = r.min_edge;
    if (S.view === "play" || S.view === "multiplayer") render();
  }
  // The starts where the Reforged AI Advanced will play for an AI: LOUD, for the Skirmish page's setup and a lobby's: { drawn, spots }.
  // Fixed starts: those an AI: LOUD sits in; drawn ones: every start near the edge it may get (drawn: true). None when there is no AI: LOUD,
  // in Vanilla, for a map drawn at the launch, and for a map whose starts aren't known. With Survival on an enemy AI slot plays no AI at all:
  // it is the wave army (the game's rule, survival_sim.lua, RolesOf: every AI that is not on a human's team, once a human plays).
  function loudEdges(options, slots, folder) {
    const drawn = drawnNow(options.TeamSpawn || "fixed", slots), m = mapOf(folder);
    const humans = slots.filter((s) => s.kind === "human" || s.kind === "player"), waves = survivalOn(options) && humans.length > 0;
    const plays = (s) => isLoud(s) && !(waves && !(s.team > 0 && humans.some((h) => h.team === s.team)));
    if (isVanilla(options.ReforgedMode) || !slots.some(plays) || (options.LobbyRandomMap || "off") !== "off" || !m || !Array.isArray(m.size) || !(m.size[0] > 0)) return { drawn, spots: [] };
    const [w, h] = m.size;
    const near = (k) => { const p = (m.spots || [])[k - 1]; return !!p && p.x !== undefined && p.z !== undefined && Math.min(p.x, p.z, w - p.x, h - p.z) < loudEdge(); };
    return { drawn, spots: slots.map((s, i) => [s, s.spot || i + 1]).filter(([s, k]) => (drawn ? s.kind !== "closed" : plays(s)) && near(k)).map(([, k]) => k) };
  }
  // (the same as one sentence, "" when LOUD plays everywhere it sits)
  function loudEdgeLine(options, slots, folder) {
    const { drawn, spots } = loudEdges(options, slots, folder);
    return !spots.length ? "" : drawn ? `Start ${spots.join(", ")}: within ${loudEdge()} units of the map's edge. An AI: LOUD drawn there is played by the Reforged AI (Advanced) instead.`
      : `Start ${spots.join(", ")}: within ${loudEdge()} units of the map's edge, so the Reforged AI (Advanced) will play it instead of LOUD.`;
  }
  const loudSlotWords = () => `Start too near the map's edge (under ${loudEdge()} units): the Reforged AI (Advanced) plays this slot.`;
  // (the same, in the slot's own cell: one short line under the choice)
  function loudSlotNote(s, i) {
    const { drawn, spots } = loudEdges(S.options, S.slots, S.map);
    return isLoud(s) && !drawn && spots.includes(s.spot || i + 1) ? `<div class="faint" data-loud-slot-note="edge" style="font-size:12px; margin-top:4px">${loudSlotWords()}</div>` : "";
  }
  // (117, 2026-12-26) The LOUD tab's "Play against AI: LOUD": the Skirmish page in the Reforged mode with LOUD's AI in every AI slot (in the
  // first slot that is not the player's when there is none). Nothing starts: the player sees the setup and presses Play.
  const loudAi = {
    offered: () => aiList("reforged").some((a) => a.key === "loud"),
    play() {
      S.options.ReforgedMode = "reforged";
      if (!S.slots.some((s) => s.kind === "ai")) {
        const s = S.slots.find((x) => x.kind !== "human");
        if (s) { s.kind = "ai"; joinColor(s); }
      }
      S.slots.forEach((s) => { if (s.kind === "ai") s.ai = "loud"; });
      save(); go("play");
    },
  };
  function loudNote() {
    if (!S.slots.some(isLoud) || isVanilla(S.options.ReforgedMode)) return "";
    const line = loudEdgeLine(S.options, S.slots, S.map);
    return `<div class="spectate-note" data-loud-ai-note="1"><div><b>AI: LOUD</b></div>
      <div data-loud-credit="1">LOUD AI by Sprouto and the LOUD team, used with permission.</div>
      <div>Reforged games only. It plays on any map: a map without AI path markers gets them made when the game starts (the map file is not changed), and a start less than ${loudEdge()} units from the map's edge is played by the Reforged AI (Advanced) instead. Its two settings, LOUD AI Strength and LOUD AI Adaptive, are in Game options.</div>
      ${line ? `<div class="loud-ai-fallback" data-loud-fallback="1">${esc(line)}</div>` : ""}</div>`;
  }
  // (what the Skirmish page, and a lobby, `lobby`, say while a slot has an M28 AI: whose it is and where it plays)
  function m28Note(slots, lobby) {
    if (!slots.some((s) => s.kind === "ai" && M28.is(s.ai))) return "";
    return `<div class="spectate-note" data-m28-note="1"><div><b>AI: M28</b></div>
      <div data-m28-credit="1">${esc(M28.CREDIT)}</div>
      <div>Its own settings are in Game options, under M28.${lobby || M28.ONLINE_SINCE ? "" : " For now it plays in Skirmish only: in an online lobby another AI takes its place."}</div></div>`;
  }
  function slotRow(s, i) {
    const aiGroups = [...new Set(aiList(S.options.ReforgedMode).map((a) => a.group))];
    // (an AI with words of its own, LOUD's and M28's: they show under the mouse)
    const aiHere = (s.kind === "ai" && D.ais.find((a) => a.key === s.ai && a.help)) || null;
    // (117: in Vanilla the list says where the LOUD AI is, instead of nothing)
    const loudAway = isVanilla(S.options.ReforgedMode) && loudAi.offered() ? `<option value="" disabled data-loud-away>AI: LOUD (Reforged game mode only)</option>` : "";
    const who = `<select data-slot="${i}" data-field="who"${aiHere ? ` title="${esc(aiHere.help)}"` : s.kind === "ai" ? ` title="${esc((D.ais.find((a) => a.key === s.ai) || {}).name || "")}"` : ""}>
      <option value="human" ${s.kind === "human" ? "selected" : ""}>${esc(S.playerName)} (you)</option>
      ${aiGroups.map((g) => `<optgroup label="${esc(g)}">${aiList(S.options.ReforgedMode).filter((a) => a.group === g).map((a) => `<option value="ai:${a.key}" ${s.kind === "ai" && s.ai === a.key ? "selected" : ""}${a.help ? ` title="${esc(a.help)}"` : ""}>${esc(a.name)}</option>`).join("")}</optgroup>`).join("")}
      ${loudAway}<option value="open" ${s.kind === "open" ? "selected" : ""}>Open</option></select>`;
    const off = s.kind === "open" ? "style=\"opacity:.35; pointer-events:none\"" : "";
    const facs = `<div class="factions" ${off}>${facButtons(s.faction, (f) => `data-slot="${i}" data-faction="${f.id}"`)}</div>`;
    const team = `<select data-slot="${i}" data-field="team" ${off}>${["FFA", "1", "2", "3", "4"].map((t, k) => `<option value="${k}" ${s.team === k ? "selected" : ""}>${k ? "Team " + t : t}</option>`).join("")}</select>`;
    const sw = `<button class="swatch" data-slot="${i}" data-swatch="1" style="background:${D.colors[s.color - 1]}" ${off} title="Colour"></button>`;
    return `<tr data-row="${i}" class="${i === selected() ? "sel" : ""}"><td class="spot">${s.spot}</td><td>${who}${loudSlotNote(s, i)}</td><td>${facs}</td><td class="team">${team}</td><td class="colour">${sw}</td></tr>`;
  }
  // Units that can't be built (the option RestrictedCategories, ui/unit-manager.js). A Reforged game: what is restricted,
  // and the Unit Manager (U4: 93 presets and a grid of every unit); a Vanilla game: its 16 presets as chips, lit when that
  // kind is forbidden, as before (the Unit Manager's other names stay in the list, for a Reforged game again).
  function restrictHtml(value, editable, mode) {
    const M = window.UnitMgr, list = M.keys(value);
    if (isVanilla(mode)) {
      const on = new Set(list), left = M.vanilla(list).left.length;
      return `<div class="opt-group" style="margin-top:14px">Unit restrictions <span class="faint" style="text-transform:none; letter-spacing:0; font-size:12px">· lit: can't be built</span></div>
      <div class="restrict">${D.restrictions.map(([k, t]) => `<button class="chip ${on.has(k) ? "on" : ""}" ${editable ? `data-restrict="${k}"` : "disabled"} title="${on.has(k) ? "Can't be built" : "Allowed"}">${esc(t)}</button>`).join("")}</div>
      ${left ? `<p class="faint um-note">More restrictions from the Unit Manager: ${left}. Only a Reforged game reads them.</p>` : ""}`;
    }
    if (list.some((k) => /^[a-z0-9_]+$/.test(k)) && !S.unitCat) setTimeout(() => umLoad(), 0);  // (the units' names)
    return `<div class="opt-group" style="margin-top:14px">Unit restrictions</div>
      <div class="um-sum"><span class="um-sum-t">${list.length ? restrictLabelsHtml(list, 14) : "None: every unit can be built"}</span>
        <button type="button" class="btn ${editable ? "primary" : "ghost"} tiny" data-unitmgr="${editable ? "edit" : "view"}">Unit Manager</button></div>`;
  }
  // the names of a list in words, each its own piece (a preset's words are translated, a unit's name is the game's)
  function restrictLabelsHtml(list, most) {
    const units = (S.unitCat && S.unitCat.units) || [];
    const shown = list.slice(0, most || list.length).map((k) => /^[a-z0-9_]+$/.test(k) ? `<span data-no-i18n>${esc(window.UnitMgr.label(k, units))}</span>` : `<span>${esc(window.UnitMgr.label(k, units))}</span>`);
    return shown.join(", ") + (list.length > shown.length ? `, <span>and ${list.length - shown.length} more</span>` : "");
  }
  async function toggleRestrict(key) {
    const lobby = S.view === "multiplayer" && inLobby();
    const now = umNow();
    const on = new Set(window.UnitMgr.keys(now));
    if (on.has(key)) on.delete(key); else on.add(key);
    const value = window.UnitMgr.join(on);
    if (lobby) return lobbyChange({ options: { RestrictedCategories: value || null } }, false);
    if (hosting()) return hostChange({ options: { RestrictedCategories: value } });
    S.options.RestrictedCategories = value;
    save();
    render();
  }

  // (U4, 2026-12-11) The Unit Manager (F-ui-137): what can't be built in a Reforged game, as presets in groups and as
  // single units, a column per faction (the units of the player's own game and of the sim mods in this game, read by
  // the launcher, src/units.rs; Reforged's own from data.js). Its own window (#unitsDialog), drawn apart from the page,
  // so a lobby's updates leave it as it is. Skirmish's choice and the host's are a draft until OK (Reset clears it,
  // Cancel or Escape leaves the game's list as it was); the other players and watchers see the lobby's list, Close only.
  const umWhere = () => (S.view === "multiplayer" && inLobby() ? "lobby" : hosting() ? "host" : "skirmish");
  const umNow = () => (umWhere() === "lobby" ? (S.online.lobby.setup.options || {}).RestrictedCategories : umWhere() === "host" ? hostSetup().options.RestrictedCategories : S.options.RestrictedCategories);
  function umMods() {
    if (umWhere() === "lobby") return (S.online.lobby.setup.mods || []).map((x) => x.uid).filter(Boolean);
    if (umWhere() === "host") return hostSetup().mods.map((x) => x.uid).filter(Boolean);
    return (S.mods || []).filter((m) => m.enabled && !m.ui_only).map((m) => m.uid);
  }
  async function umLoad() {
    const mods = umMods(), key = mods.slice().sort().join(",");
    if (S.unitCat && S.unitCat.key === key && !S.unitCat.error) return;
    S.unitCat = { key, loading: true };
    let r;
    try { r = await Api.unitCatalog(mods); } catch (e) { r = { ok: false, error: String(e) }; }
    if (!S.unitCat || S.unitCat.key !== key) return;
    S.unitCat = r && r.ok ? { key, units: r.units || [] } : { key, error: (r && r.error) || "The units could not be read." };
    if ($("#unitsDialog").open) drawUnitMgr();
    else render();  // (the units' names in the page's list)
  }
  function openUnitMgr(edit) {
    S.um = { edit: !!edit, where: umWhere(), draft: new Set(window.UnitMgr.keys(umNow())), find: "" };
    $("#unitsDialog").showModal();
    drawUnitMgr();
    umLoad();
  }
  function umOn() { return S.um.edit ? S.um.draft : new Set(window.UnitMgr.keys(umNow())); }
  function umStatsText() {
    const st = window.UnitMgr.stats(umOn());
    return st.total ? `Presets restricted: ${st.presets} · units restricted: ${st.units}${st.other ? ` · other: ${st.other}` : ""}` : "Nothing restricted: every unit can be built.";
  }
  function umUnitHtml(u, on, edit) {
    const tech = u.tech === 4 ? "EX" : u.tech ? "T" + u.tech : "";
    const what = [u.name, u.desc].filter(Boolean).join(": ") + (tech ? (tech === "EX" ? " · Experimental" : ` · Tech ${u.tech}`) : "") + (u.mod ? ` · ${u.mod}` : u.reforged ? " · Reforged" : "") + ` · ${u.id}`;
    return `<button type="button" class="um-u ${on.has(u.id) ? "on" : ""} ${u.mod ? "mod" : ""}" ${edit ? `data-umu="${esc(u.id)}"` : "disabled"} title="${esc(what)}" aria-label="${esc(u.name || u.id)}" data-no-i18n>${u.icon ? Portraits.html(u.icon, u.faction) : `<span class="um-id">${esc(u.id)}</span>`}${tech ? `<b class="um-t">${tech}</b>` : ""}${u.mod ? `<i class="um-m">M</i>` : ""}</button>`;
  }
  function umGridHtml() {
    const cat = S.unitCat || {}, um = S.um, on = umOn();
    if (cat.error) return `<p class="faint">${esc(plainError(cat.error, "The units could not be read."))}</p>`;
    if (!cat.units) return `<div class="um-wait"><div class="um-bar"><i></i></div><span>Reading the game's units…</span></div>`;
    const units = cat.units, icons = new Map(units.map((u) => [u.id, u.icon || ""]));
    const find = um.find.trim().toLowerCase();
    const cols = window.UnitMgr.grid(units, (id) => icons.get(id) || "").map((c) => {
      const kinds = c.kinds.map((k) => {
        const shown = k.units.filter((u) => !find || [u.id, u.name, u.desc, u.mod].join(" ").toLowerCase().includes(find));
        return shown.length ? `<div class="um-kt">${esc(k.title)}</div><div class="um-units">${shown.map((u) => umUnitHtml(u, on, um.edit)).join("")}</div>` : "";
      }).join("");
      return kinds ? `<div class="um-col"><div class="um-ft">${esc(c.title)}</div>${kinds}</div>` : "";
    }).join("");
    return cols ? `<div class="um-grid">${cols}</div>` : `<p class="faint">No unit by that name.</p>`;
  }
  function drawUnitMgr() {
    if (Press.hold(drawUnitMgr)) return;
    const d = $("#unitsDialog");
    if (!d || !d.open || !S.um) return;
    const um = S.um, on = umOn(), body = $("#umBody"), top = body.scrollTop;
    $("#umNote").textContent = um.edit ? "What can't be built in this game: presets, or single units below. Every army gets the same list; units given or captured keep working."
      : "Set by the host. Lit: can't be built.";
    const presets = D.restrictionGroups.map(([g, list]) => `<div class="um-group"><div class="um-gt">${esc(g)}</div><div class="restrict">${list.map(([k, t, help]) =>
      `<button type="button" class="chip ${on.has(k) ? "on" : ""}" ${um.edit ? `data-umk="${k}"` : "disabled"} title="${esc(help)}">${Symbols.group(k)}${esc(t)}</button>`).join("")}</div></div>`).join("");
    body.innerHTML = `<div class="um-sec">Presets</div>${presets}
      <div class="um-sec um-sec2"><span>Units</span><input id="umFind" type="search" placeholder="Find a unit" value="${esc(um.find)}" autocomplete="off" spellcheck="false"></div>
      <div id="umGrid">${umGridHtml()}</div>`;
    inWords();
    body.scrollTop = top;
    $("#umStats").textContent = umStatsText();
    $("#umActions").innerHTML = um.edit
      ? `<button type="button" class="btn ghost" id="umReset">Reset</button><button type="button" class="btn ghost" id="umCancel">Cancel</button><button type="button" class="btn primary" id="umOk">OK</button>`
      : `<button type="button" class="btn primary" id="umCancel">Close</button>`;
  }
  function umToggle(t) {
    const k = t.dataset.umk || t.dataset.umu, d = S.um.draft;
    if (d.has(k)) d.delete(k);
    else if (d.size >= window.UnitMgr.MAX) return toast(`At most ${window.UnitMgr.MAX} restrictions.`, 4000);
    else d.add(k);
    t.classList.toggle("on", d.has(k));
    $("#umStats").textContent = umStatsText();
  }
  async function umSave() {
    const value = window.UnitMgr.join(S.um.draft), where = S.um.where;
    $("#unitsDialog").close();
    if (where === "lobby") {
      if (inLobby() && lobbyHost()) await lobbyChange({ options: { RestrictedCategories: value || null } }, false);
      return;
    }
    if (where === "host") return hostChange({ options: { RestrictedCategories: value } });
    S.options.RestrictedCategories = value;
    save();
    render();
  }
  function closeUnitMgr() { const d = $("#unitsDialog"); if (d && d.open) d.close(); }
  function optField(o) {
    if (buildNo() > 0 && !optValues(o, S.options.ReforgedMode).some(([k]) => k === S.options[o.key])) S.options[o.key] = o.def;  // (a value this build lacks; not before the build is known)
    return `<div class="opt ${o.key === "RemasterSimOrder" ? "hl" : ""}"><label class="lbl" title="${esc(o.help || "")}">${esc(o.label)}</label>
      <select data-opt="${esc(o.key)}">${optValues(o, S.options.ReforgedMode).map(([k, t]) => `<option value="${esc(k)}" ${S.options[o.key] === k ? "selected" : ""}>${esc(t)}</option>`).join("")}</select></div>`;
  }
  function optText(key) {
    const o = D.options.find((x) => x.key === key);
    const v = o && o.values.find(([k]) => k === S.options[key]);
    return v ? v[1] : S.options[key];
  }

  // (the battle presets; "Watch the AIs" was taken out on 2026-11-30, requested: Spectate is the one way to watch)
  function applyPreset(name) {
    if (name !== "fill") S.spectate = false;
    fitSlots();
    const n = S.slots.length;
    if (name === "fill") {  // (0.23.18, TODO 221) the open starts only: the AI chosen last in the list; teams and factions stay
      const last = S.slots.filter((s) => s.kind === "ai").map((s) => s.ai).pop() || defaultAI();
      S.slots.forEach((s) => { if (s.kind === "open") Object.assign(s, { kind: "ai", ai: last }); });
    } else if (name === "duel") {
      S.slots.forEach((s, i) => Object.assign(s, i === 0 ? { kind: "human", team: 0 } : i === 1 ? { kind: "ai", ai: defaultAI(), team: 0 } : { kind: "open" }));
      S.options.UnitCap = "1000";
    } else if (name === "ffa") {
      S.slots.forEach((s, i) => Object.assign(s, i === 0 ? { kind: "human", team: 0 } : { kind: "ai", ai: i % 2 ? defaultAI() : "adaptive", team: 0 }));
    } else if (name === "big") {
      S.slots.forEach((s, i) => Object.assign(s, i === 0 ? { kind: "human" } : { kind: "ai", ai: defaultAI() }, { team: i < Math.ceil(n / 2) ? 1 : 2 }));
      S.options.UnitCap = "8000";
      S.options.RemasterSimOrder = "parallel";
    }
    // (0.17: the starts filled by the preset keep a colour each; before, an open start's colour could be one the player
    // had picked for themselves)
    uniqueColors(S.slots);
    save();
  }

  // ---- the dock: what the launcher is doing, and the one big button ----
  // In order: a download running; the game build or the launcher to update (Continue: as requested);
  // what the game still needs downloaded once; no game found; else ready (Launch on the Skirmish page, Play elsewhere).
  function dockState() {
    const u = S.update && S.update.configured && !S.update.dev ? S.update : null;
    const e = engineOf();
    const armies = (S.slots || []).filter((s) => s.kind !== "open").length;
    const nAi = (S.slots || []).filter((s) => s.kind === "ai").length;
    if (S.updating) return { led: "busy", title: S.updating === "game" ? "Downloading the game" : "Updating the launcher", sub: `<span id="updateProgress">Downloading…</span>`, bar: true, banner: true, button: { label: "Working", disabled: true } };
    if (S.contentBusy) return { led: "busy", title: "Downloading", sub: esc(S.contentBusy), bar: true, button: { label: "Working", disabled: true } };
    // (launcher 0.18.0: a mod coming from the vault)
    if (S.modJob && S.modJob.running) return { led: "busy", title: `Getting ${S.modJob.name || "a mod"} from the vault`, sub: `<span class="vault-job-text">${esc(vaultJobText(S.modJob))}</span>`, bar: true, button: { label: "Cancel", id: "vaultModCancel" } };
    // (lobby5, PR-117: in the ranked search: said on every page, with the time, and the way out)
    if (queueOn() && !inLobby() && !(S.online && S.online.running)) return { led: "busy", title: "Searching for a match", sub: `<span data-qsub="dock">Ranked 1v1 · ${esc(queueSubText())}</span>`, button: { label: "Cancel search", id: "queueLeave" } };
    // (an online lobby: the host's Launch, or the player's Ready; the game's steps once it starts)
    if (inLobby()) {
      const l = S.online.lobby, st = l.setup;
      const armiesHere = st.slots.filter((x) => x.kind === "player" || x.kind === "ai").length;
      const sub = `${esc(mapTitle(st.map))}${inMission() ? "" : ` · ${armiesHere} armies`} · ${l.members.length} in the lobby`;
      if (S.online.running || l.starting) {
        const last = (S.online.lines || []).slice(-1)[0] || "Starting every player's game";
        return { led: "busy", title: "Starting the game", sub: esc(last), bar: true, button: { label: "In game", disabled: true } };
      }
      const problems = lobbyProblems(l);
      if (lobbyHost()) {
        return { led: problems.length ? "warn" : "ok", title: problems.length ? "Not ready to launch" : "Ready to launch", sub: problems.length ? esc(problems[0]) : sub,
          button: { label: "Launch", id: "lobbyLaunch", disabled: problems.length > 0 } };
      }
      const me = lobbyMe();
      const missing = lobbyMissing();
      // (launcher 0.18.0: a missing mod the vault has: fetched from there with one press)
      const fromVault = lobbyVaultMissing()[0];
      // (launcher 0.18.4: a mod here in another version than the lobby's: Update when the vault has the lobby's)
      const diffs = lobbyModBlocks();
      const upd = (diffs.find((d) => d.vault) || {}).vault;
      // (lobby8: the game build differs from the lobby's: the update is the button when the launcher has it)
      const gap = buildGap(l.version);
      const button = gap && gap.update && !me.ready ? { label: "Update the game", update: "game" }
        : fromVault && !me.ready ? { label: "Get it from the vault", vault: fromVault.folder }
        : upd && !me.ready ? { label: "Get it from the vault", vault: upd.folder }
        : { label: me.ready ? "Not ready" : "Ready", id: "lobbyReady", disabled: missing.length > 0 && !me.ready };
      if (gap && !me.ready) return { led: "warn", title: "Game build differs", sub: esc(buildGapText(gap)), button };
      if (diffs.length && missing.length === diffs.length && !me.ready) {
        const said = diffs.map((d) => d.text).join(" ");
        return { led: "warn", title: `RF-604 · ${RF.title("RF-604")}`, sub: diffs.map((d) => `<span>${esc(d.text)}</span>`).join(" "), button, err: { code: "RF-604", detail: said, coded: true }, retry: "" };
      }
      return { led: me.ready ? "ok" : missing.length ? "warn" : "update", title: missing.length ? (genState(st.map) === "make" ? "Making the map" : !mapOf(st.map) ? "Missing the map" : mapDiffers() ? "Another copy of the map" : "Missing a mod") : me.ready ? "You're ready" : "Not ready",
        sub: missing.length ? missing.map((x) => `<span>${esc(x)}</span>`).join(" ") : me.ready ? (S.online.lobby.auto ? sub : `Waiting for the host to launch · ${sub}`) : `Press Ready when you're set · ${sub}`, button };
    }
    // (0.18.3: an install that failed says why, with Try again; a game program that was installed and is gone now is
    // RF-404, with its download offered again)
    if (S.installError && u && u[S.installError.kind]) return dockError(S.installError.error, { label: RF.w("tryAgain"), update: S.installError.kind });
    if (S.gameVanished && S.engines.length && !installed(e)) return dockError(S.gameVanished, u && u.game ? { label: RF.w("downloadAgain"), update: "game" } : { label: RF.w("tryAgain"), dockact: "retry" }, "retry");
    if (u && (u.game || u.launcher)) {
      const kind = u.game ? "game" : "launcher";
      const x = u[kind];
      const what = kind === "game" ? (x.have ? `The game: ${esc(x.version)} (you have ${esc(x.have)})` : `The game isn't on this PC yet: ${esc(x.version)}`)
        : `The launcher: ${esc(x.version)} (you have ${esc(x.have)})`;
      return { led: "update", title: x.have || kind === "launcher" ? "Update available" : "One more download", banner: true,
        sub: `${what} · ${esc(mbOf(x.bytes))}${x.notes ? ` · ${esc(x.notes)}` : ""}${u.game && u.launcher ? " · then the launcher's own" : ""}`,
        button: { label: "Continue", update: kind } };
    }
    // (0.18.3: no game build here, and its check running or failed: that first, as the shader compiler alone plays
    // nothing; a coded game folder problem waits for Forged Alliance's own below)
    const noBuild = S.engines.length && !installed(e) && !coded(e.error) ? noBuildState() : null;
    if (noBuild) return noBuild;
    const missing = S.content.filter((c) => !c.installed && c.installable && (c.neededBy || []).length);
    if (missing.length) {
      if (S.contentError) return dockError(S.contentError, { label: RF.w("tryAgain"), content: "all" });
      const bytes = missing.reduce((t, c) => t + (c.downloadBytes || 0), 0);
      return { led: "update", title: "One more download", sub: `${esc(missing.map((c) => c.name).join(" and "))} · ${esc(mb(bytes))}, once`, button: { label: "Continue", content: "all" } };
    }
    if (S.install && !S.install.ok) return dockError(S.install.error || "RF-101|Forged Alliance was not found on this PC.", { label: RF.w("settings"), go: "settings" }, "retry");
    // (0.16.1) the reason when there is one (a file missing from the game's folder, say), not only "not installed";
    // (0.18.3) and no game build here: the check running, or what stopped it, never a Play button with nothing to do
    if (S.engines.length && !installed(e)) {
      // (a coded one is the game's folder's: RF-101/102/103; another, as a content not fetched yet, waits on the build)
      if (coded(e.error)) return dockError(e.error, { label: RF.w("settings"), go: "settings" }, "retry");
      return noBuildState() || dockError("RF-900|" + RF.w("noBuild"), { label: RF.w("tryAgain"), dockact: "retry" });
    }
    // (0.17.0-test.3: on the Multiplayer page, the server out of reach is the dock's line too: Host game waits for it)
    if (S.view === "multiplayer" && S.online && S.online.user && S.lobbiesError && S.mp.tab !== "lan") {
      return { led: "warn", title: "Server unreachable", sub: "Hosting and joining wait until the game server answers. Skirmish and LAN games still work.", button: { label: "Play", go: "play" } };
    }
    const ready = readyState(e, armies, nAi);
    // (0.18.3: a game that didn't start, or ended at once, says why until the next start; an update check that failed
    // says so under Ready to play, as Skirmish still works)
    if (S.launchError) return dockError(S.launchError, ready.button, "launch");
    if (S.updateError) {
      const p = RF.parse(S.updateError);
      return Object.assign({}, ready, { led: "warn", err: p, retry: "retry",
        sub: esc(RF.w("updatesFailed", { code: p.code, title: RF.title(p.code), tryit: RF.tryit(p.code, RF.facts(p.code, p.detail, Problems.factsNow())) })) });
    }
    return ready;
  }
  // The dock with no game build here: the check for it running, or what stopped it (null: neither)
  function noBuildState() {
    if (S.updateChecking || !S.updateDone) return { led: "busy", title: RF.w("checking"), sub: esc(RF.w("checkingSub")), bar: true, button: { label: RF.w("working"), disabled: true } };
    if (S.installError) return dockError(S.installError.error, { label: RF.w("tryAgain"), dockact: "retry" });
    if (S.updateError) return dockError(S.updateError, { label: RF.w("tryAgain"), dockact: "retry" });
    return null;
  }
  // The dock's Ready state, by the page
  function readyState(e, armies, nAi) {
    if (S.view === "play") {
      return { led: "ok", title: "Ready", sub: `${soloBattle() ? "you are alone · Sandbox" : `${armies} armies · ${nAi} AI`}${S.spectate ? " · you spectate" : ""} · ${esc(optText("RemasterSimOrder"))} · unit cap ${esc(S.options.UnitCap)}${skirmishOptions().CheatsEnabled === "true" ? " · cheats on" : ""}${modsOn().length ? ` · ${modsOn().length} mod${modsOn().length > 1 ? "s" : ""} on` : ""}`,
        button: { label: launchKind(e) === "menu" ? "Open" : "Launch", id: "launch", disabled: !launchKind(e) || (launchKind(e) === "skirmish" && armies < 2 && !soloBattle()) } };
    }
    // (0.23.1: on the Reforged Survival tab the footer's Play starts the mode, never the Skirmish page's game)
    if (S.view === "survival" && window.Survival && Survival.dock) {
      const d = Survival.dock();
      return { led: d.mode ? "ok" : "warn", title: d.title, sub: esc(d.sub), button: { label: d.label, rs: "dockplay", disabled: d.disabled } };
    }
    // (0.23.2: on the LOUD mode tab the footer's Play starts a skirmish against LOUD's AI, as the tab's Start skirmish does)
    if (S.view === "loud" && window.Loud && Loud.dock) {
      const d = Loud.dock();
      return { led: d.ok ? "ok" : "warn", title: d.title, sub: esc(d.sub), button: { label: d.label, loud: "dockplay", disabled: d.disabled } };
    }
    return { led: "ok", title: "Ready to play", sub: `${esc((mapOf(S.map) || {}).name || "")}${mapOf(S.map) ? " · " : ""}${S.fullscreen ? "Full screen" : "Window " + esc(S.size)}`, button: { label: "Play", go: "play" } };
  }
  // An error in the dock: "RF-NNN · title", what to try, its big button, and beside it Try again (`retry`: what the
  // small Try again runs, when the big button isn't Try again already), Report and Help
  function dockError(err, button, retry = "") {
    const p = RF.parse(err);
    return { led: "warn", title: `${p.code} · ${RF.title(p.code)}`, sub: esc(RF.tryit(p.code, RF.facts(p.code, p.detail, Problems.factsNow()))), button, err: p, retry };
  }
  function drawDock() {
    if (Press.hold(drawDock)) return;
    moneyOff = noMoney();
    if (moneyOff) supportHide(false);
    const d = dockState();
    const b = d.button;
    S.dockErr = d.err ? Object.assign({ where: d.retry === "launch" ? "launch" : "dock" }, d.err) : null;
    const acts = d.err ? `<div class="dock-acts">${d.retry && !(b.dockact || b.update || b.content) ? `<button type="button" class="btn tiny" data-dockact="${d.retry}">${esc(RF.w("tryAgain"))}</button>` : ""}<button type="button" class="btn tiny" data-dockact="report">${esc(RF.w("report"))}</button><button type="button" class="btn tiny ghost" data-dockact="help" data-code="${d.err.code}">${esc(RF.w("help"))}</button></div>` : "";
    const attrs = [b.id ? `id="${b.id}"` : "", b.update ? `data-update="${b.update}"` : "", b.content ? `data-content="${b.content}"` : "", b.go ? `data-go="${b.go}"` : "",
      b.dockact ? `data-dockact="${b.dockact}"` : "", b.rs ? `data-rs="${b.rs}"` : "", b.loud ? `data-loud="${b.loud}"` : "",
      b.vault ? `data-vaultget="${esc(b.vault)}"` : "", b.disabled ? "disabled" : ""].join(" ");
    const tone = d.led === "update" ? "update" : "";
    const upd = d.err || d.bar || S.updating || !Api.updateCheck || !(S.online && S.online.configured) ? "" : updRowHtml();
    const o = S.online || {};
    const e = engineOf();
    // (0.17: the build numbers are at the side bar's foot now, drawBuild) (0.23.2: on the LOUD mode tab the footer shows no tip or supporter link: nothing about money is near LOUD, ever)
    $("#dock").innerHTML = `<div class="dock-status ${d.banner ? "update-banner" : ""}"><i class="led ${d.led}"></i>
        <div class="dock-text"><div class="dock-title" ${d.err ? `data-code="${d.err.code}"` : ""}>${esc(d.title)}</div><div class="dock-sub">${d.sub}</div>${d.bar ? `<div class="dock-bar"><i></i></div>` : ""}${acts}${upd}</div></div>
      <div class="dock-links">${(D.links || []).filter((l) => !(moneyOff && (l.key === "kofi" || l.key === "patreon" || l.key === "boosty"))).map((l) => `<button type="button" class="dock-link" data-link="${esc(l.key)}" title="${esc(l.label)}" aria-label="${esc(l.label)}">${LINK_ICONS[l.key] || ""}</button>`).join("")}</div>
      ${testing() ? `<div class="dock-meta"><span style="color:var(--mag)">TEST BUILD ${esc(gameBuild())}</span></div>` : ""}
      <div class="play-wrap ${tone} ${b.disabled ? "off" : ""}"><button class="play-btn ${tone}${b.rs || b.loud ? " rs-dock" : ""}" ${attrs}>${esc(b.label)}</button></div>`;
  }
  // ---- the side bar (launcher 0.17; requested: a side bar menu): every page, grouped, with
  // counts (open games, friends online, unread chat), and at its foot the player, their rating and state, and the build
  // numbers. Drawn once (drawSidebar); its marks and counts after (sbUpdate), so a key's focus stays where it is. Below
  // about 1240 px of page (a small window, or Windows' scaling) it folds to its icons. Up and Down move along it.
  const SVG = (d) => `<svg class="sb-ico" viewBox="0 0 24 24" aria-hidden="true">${d}</svg>`;
  const SB_ICONS = {
    home: SVG(`<path d="M4 11 12 4l8 7"/><path d="M6 10v10h12V10"/><path d="M10 20v-6h4v6"/>`),
    play: SVG(`<path d="M12 3 4 7v6c0 4 3.5 7 8 8 4.5-1 8-4 8-8V7z"/><path d="M9 12l2 2 4-4"/>`),
    campaign: SVG(`<path d="M6 21V4"/><path d="M6 4.5c4-2.5 8 2.5 13 0v9c-5 2.5-9-2.5-13 0"/>`),
    multiplayer: SVG(`<circle cx="8" cy="8" r="3"/><circle cx="16.5" cy="9.5" r="2.5"/><path d="M2.5 19c.6-3.2 2.8-5 5.5-5s4.9 1.8 5.5 5"/><path d="M14 14.6c.8-.4 1.6-.6 2.5-.6 2.3 0 4.2 1.6 4.8 4.5"/>`),
    chat: SVG(`<path d="M4 5h16v11H10l-5 4v-4H4z"/><path d="M8 10h8M8 13h5"/>`),
    players: SVG(`<path d="M7 4h10v4a5 5 0 0 1-10 0z"/><path d="M7 6H4v1a3 3 0 0 0 3 3M17 6h3v1a3 3 0 0 1-3 3"/><path d="M12 13v4M8.5 20h7M9.5 17h5"/>`),
    replays: SVG(`<path d="M4 12a8 8 0 1 0 2.4-5.7"/><path d="M4 4v4h4"/><path d="M10.5 9v6l4.5-3z"/>`),
    maps: SVG(`<path d="M3 6.5 9 4l6 2.5L21 4v13.5L15 20l-6-2.5L3 20z"/><path d="M9 4v13.5M15 6.5V20"/>`),
    mods: SVG(`<path d="M9 3h6v3.5a2 2 0 1 0 0 4V14h-3.5a2 2 0 1 1-4 0H4V9h2.5a2 2 0 1 0 0-4H4"/><path d="M15 14v7H4v-7"/>`),
    units: SVG(`<path d="M12 3l8 4.5v9L12 21l-8-4.5v-9z"/><path d="M8.5 11h7M8.5 14h7"/>`),  // ([unitdb] 0.23.13)
    patch: SVG(`<path d="M6 3h9l4 4v14H6z"/><path d="M14 3v5h5"/><path d="M9 12h7M9 15.5h7M9 9h3"/>`),
    about: SVG(`<circle cx="12" cy="12" r="9"/><path d="M12 11v6"/><path d="M12 7.5v.5"/>`),
    credits: SVG(`<path d="M12 3.5l2.6 5.3 5.9.9-4.3 4.1 1 5.8L12 16.9l-5.2 2.7 1-5.8L3.5 9.7l5.9-.9z"/>`),
    survival: SVG(`<path d="M4 18a8 8 0 0 1 16 0z"/><path d="M8.5 18a3.5 3.5 0 0 1 7 0"/><path d="M12 6.5V4M5.6 9.4 4 8M18.4 9.4 20 8"/>`),
    loud: SVG(`<path d="M4 9.5v5h3.5L12 18.5v-13L7.5 9.5z"/><path d="M15.5 9a4 4 0 0 1 0 6M18 6.5a7.5 7.5 0 0 1 0 11"/>`),
    settings: SVG(`<circle cx="12" cy="12" r="3"/><path d="M12 2.5v3M12 18.5v3M2.5 12h3M18.5 12h3M5.3 5.3l2.1 2.1M16.6 16.6l2.1 2.1M5.3 18.7l2.1-2.1M16.6 7.4l2.1-2.1"/>`),
  };
  const SB_GROUPS = [["Play", ["home", "play", "campaign", "survival", "loud", "multiplayer"]], ["Community", ["chat", "players"]], ["Library", ["replays", "maps", "mods", "units"]], ["Reforged", ["patch", "about", "credits"]]];
  function drawSidebar() {
    // (vault5, 0.22.3: Maps and Mods are the Map Vault and the Mod Vault; the mods window is only in a game's setup)
    const item = (k) => `<button type="button" class="nav sb-item" data-view="${k}" title="${TITLES[k]}">${SB_ICONS[k]}<span class="sb-label">${TITLES[k]}</span>${k === "chat" ? `<span class="nav-badge" id="chatBadge" hidden></span>` : `<span class="sb-count" id="sbCount-${k}" hidden></span>`}</button>`;
    $("#sbNav").innerHTML = SB_GROUPS.map(([g, keys]) => `<div class="sb-group" role="group" aria-label="${g}"><div class="sb-group-name" aria-hidden="true">${g}</div>${keys.map(item).join("")}</div>`).join("");
    $("#sbBottom").innerHTML = `<button type="button" class="nav sb-item" data-view="settings" title="Settings">${SB_ICONS.settings}<span class="sb-label">Settings</span></button>
      <button type="button" class="sb-user" id="userChip"></button><div class="sb-build" id="sbBuild"></div>`;
    sbUpdate();
  }
  function setCount(view, n, title) {
    const c = document.getElementById("sbCount-" + view);
    if (!c) return;
    c.hidden = !n;
    c.textContent = n ? (n > 99 ? "99+" : String(n)) : "";
    c.closest(".sb-item").title = TITLES[view] + (n ? `: ${title}` : "");
  }
  function sbUpdate() {
    if (Press.hold(sbUpdate)) return;
    document.querySelectorAll(".sb-item.nav").forEach((b) => {
      const on = b.dataset.view === S.view;
      b.classList.toggle("active", on);
      if (on) b.setAttribute("aria-current", "page"); else b.removeAttribute("aria-current");
    });
    const o = S.online || {};
    const signed = !!(o.configured && o.user);
    const open = signed && S.onlineLobbies ? S.onlineLobbies.filter((g) => !g.in_game).length : 0;
    setCount("multiplayer", open, `${open} open game${open === 1 ? "" : "s"}`);
    const camp = signed ? (S.missions || []).filter((g) => !g.in_game).length : 0;
    setCount("campaign", camp, `${camp} open mission${camp === 1 ? "" : "s"}`);
    const friends = signed && S.friends ? S.friends.filter((f) => f.online).length : 0;
    setCount("players", friends, `${friends} friend${friends === 1 ? "" : "s"} online`);
    const pc = document.getElementById("sbCount-players");
    if (pc) pc.classList.add("ok");
    chatBadge();
    drawUserChip();
    drawBuild();
  }
  // The player at the side bar's foot: their name, rating and state; a click opens their page (or the sign-in)
  function drawUserChip() {
    const c = $("#userChip");
    if (!c) return;
    const o = S.online;
    let html, title;
    if (!o || !o.configured) {
      html = `<span class="avatar off">${esc((S.playerName || "?").slice(0, 1).toUpperCase())}</span><span class="sb-user-text"><b data-no-i18n>${esc(S.playerName)}</b><span class="sb-user-state">Offline only</span></span>`;
      title = "Your name in skirmish and LAN games (Settings)";
    } else if (!o.user) {
      html = `<span class="avatar off">?</span><span class="sb-user-text"><b>Sign in</b><span class="sb-user-state">${pdot(false)} Signed out</span></span>`;
      title = "Sign in to play online";
    } else {
      const r = S.me && S.me.rated ? S.me.rating : null;
      const [up, state] = S.lobbiesError ? [false, "Server unreachable"] : inLobby() ? [true, o.running || (o.lobby && o.lobby.starting) ? "In a battle" : "In a lobby"] : [true, "Online"];
      html = `${S.me && Avatars.html(S.me.avatar, "chip") || `<span class="avatar">${esc(o.user.slice(0, 1).toUpperCase())}</span>`}<span class="sb-user-text"><b data-no-i18n>${esc(o.user)}</b><span class="sb-user-state">${pdot(up)} ${esc(state)}<span class="sb-rating">${r != null ? `Rating ${r}` : S.me ? "Unrated" : ""}</span></span></span>`;
      title = `${o.user}: ${r != null ? "rating " + r : "not rated yet"}, ${state.toLowerCase()}. Your page.`;
    }
    if (c._html !== html) { c.innerHTML = html; c._html = html; }
    c.title = title;
    c.setAttribute("aria-label", title);
  }
  // (the launcher's and the game's builds, small; a test build marked)
  function drawBuild() {
    const el = $("#sbBuild");
    if (!el) return;
    const lv = (S.online && S.online.launcher) || "";
    const g = gameBuild();
    const lt = !!(S.install && S.install.testBuild);  // (0.17.0-test.3: Launcher-Test.bat's SC64_TEST_BUILD, not the version's name)
    const html = `${lv ? `<span class="${lt ? "test" : ""}">Launcher ${esc(lv)}${lt ? ` <b>TEST</b>` : ""}</span>` : ""}${g ? `<span class="${testing() ? "test" : ""}">Game ${esc(g)}${testing() ? ` <b>TEST</b>` : ""}</span>` : ""}`;
    if (el._html !== html) { el.innerHTML = html; el._html = html; }
    el.title = [lv && `Launcher ${lv}${lt ? " (a test build)" : ""}`, g && `Game build ${g}${testing() ? " (the test build)" : ""}`].filter(Boolean).join(" · ");
  }
  // (every 20 s while signed in on another page: the open games for the side bar's count, the server's state for Home)
  let sbBusy = false;
  async function sbRefresh() {
    const o = S.online;
    if (!o || !o.configured || !o.user || onlinePage() || sbBusy) return;
    sbBusy = true;
    try { await sbRefreshNow(o); } finally { sbBusy = false; }
  }
  async function sbRefreshNow(o) {
    if (Api.onlineLobbies) {
      const r = await askList(Api.onlineLobbies(), "lobbies");
      if (r.ok) { S.onlineLobbies = takeLobbies(r); S.lobbiesError = ""; } else if (!/sign in/i.test(r.error || "")) S.lobbiesError = r.error || "No answer.";
    }
    if (Api.onlineStatus && !S.lobbiesError) {
      const st = await Api.onlineStatus().catch(() => null);
      const was = JSON.stringify(S.status && [S.status.online, S.status.lobbies, S.status.games_running]);
      S.status = st;
      if (S.view === "home" && was !== JSON.stringify(st && [st.online, st.lobbies, st.games_running])) render();
    }
    sbUpdate();
  }

  // ---- render and events ----
  // (launcher 0.11.1; a reported fault: any change of a selection scrolled the launcher
  // back to the top. A redraw of the same page keeps where the page and its own lists (the map grid, ...) were
  // scrolled to; only a move to another page starts at its top.)
  let renderedView = null;
  // (TODO 187: the inside of a map's card is passed over: nothing scrolls there, and a list of a thousand cards took a second to look through)
  function scrollBoxes(root) {
    const out = [], walk = document.createTreeWalker(root, NodeFilter.SHOW_ELEMENT, (e) => (e.parentElement && e.parentElement.classList.contains("map-grid") ? NodeFilter.FILTER_REJECT : NodeFilter.FILTER_ACCEPT));
    while (walk.nextNode()) out.push(walk.currentNode);
    return out;
  }
  function scrollsIn(root) {
    const kept = [], count = {}, owed = owedPlaces.get(root.id) || [];
    scrollBoxes(root).forEach((e) => {
      const key = e.tagName + "." + (e.id || e.className || "");
      const n = (count[key] = (count[key] || 0) + 1);  // (every box counted, as restoreScrolls does: TODO 379)
      if (owed.some((k) => k.key === key && k.n === n && k.got === e.scrollTop)) return;
      if (e.scrollHeight <= e.clientHeight && e.scrollWidth <= e.clientWidth) return;
      if (e.scrollTop || e.scrollLeft) kept.push({ key, n, top: e.scrollTop, left: e.scrollLeft });
    });
    // (a list that was empty or short for a moment, or away, and has not been scrolled since: the place it had before)
    for (const k of owed) if (Date.now() < k.until && !kept.some((m) => m.key === k.key && m.n === k.n)) kept.push({ key: k.key, n: k.n, top: k.top, left: k.left, until: k.until });
    return kept;
  }
  const owedPlaces = new Map();  // (TODO 379) places a drawing could not give back yet, by the id of the part of the page, for two minutes (the chat asks for its lists every 45 s)
  function restoreScrolls(root, kept) {
    owedPlaces.delete(root.id);
    if (!kept.length) return;
    const owed = [];
    const count = {}, at = {};
    scrollBoxes(root).forEach((e) => {
      const key = e.tagName + "." + (e.id || e.className || "");
      const n = (count[key] = (count[key] || 0) + 1);
      at[key + "#" + n] = e;
    });
    for (const k of kept) {
      const e = at[k.key + "#" + k.n];
      if (e) { e.scrollTop = k.top; e.scrollLeft = k.left; }
      if (!e || e.scrollTop < k.top - 2) owed.push({ key: k.key, n: k.n, top: k.top, left: k.left, got: e ? e.scrollTop : 0, until: k.until || Date.now() + 120000 });
    }
    if (owed.length) owedPlaces.set(root.id, owed);
  }
  const inWords = () => { if (window.I18N && I18N.now) I18N.now(); };  // (what was just drawn, in the launcher's language: i18n.js now)
  // (TODO 287) The lobby's chat drawn anew: a reader at its newest line follows it, one who scrolled up to read stays there
  const chatEnd = (log) => log.scrollHeight - log.scrollTop - log.clientHeight < 12;
  function lobbyChatAt() {
    const log = document.getElementById("chatLog");
    return log ? { lobby: log.dataset.lobby, top: chatEnd(log) ? null : log.scrollTop } : null;
  }
  function lobbyChatTo(was) {
    const log = document.getElementById("chatLog");
    if (!log) return;
    log.scrollTop = was && was.lobby === log.dataset.lobby && was.top != null ? was.top : log.scrollHeight;
    chatFollow(log);
  }
  // (its height goes with the window's: made lower, the newest line stays in sight too)
  function chatFollow(log) {
    let end = chatEnd(log), high = log.clientHeight;
    log.addEventListener("scroll", () => { if (log.clientHeight === high) end = chatEnd(log); }, { passive: true });
    new ResizeObserver(() => { high = log.clientHeight; if (end) log.scrollTop = log.scrollHeight; }).observe(log);
  }
  // Where the chat stands in a lobby of two columns: under the players when its heading, five lines and its field fit there above the bottom
  // bar, else at the top of the right column, beside them (styles.css, .chat-side). Reckoned from the number of starts and the window alone and
  // kept until one of those changes, so that it never jumps when a row is opened or somebody joins. The page is not drawn anew for it.
  const chatPlace = { key: "", side: false };
  function lobbyFit(translated = false) {
    const view = $("#view"), box = view.querySelector(":scope > .lobby.l9"), log = document.getElementById("chatLog");
    if (!box || !log || !inLobby()) return;
    const n = S.online.lobby.setup.slots.length, key = [log.dataset.lobby, n, innerWidth, innerHeight, loc()].join("|");
    if (chatPlace.key !== key) {
      // (the Russian words, which can take a row more, come right after the drawing (i18n.js): measured again then, before it is shown)
      if (!translated && loc() === "ru-RU") queueMicrotask(() => { chatPlace.key = ""; lobbyFit(true); });
      // (what stands over the players for a while only does not count: the lines of a start)
      const passing = [...view.querySelectorAll(":scope > .lobby-starting")].reduce((h, e) => h + e.offsetHeight + 12, 0);
      const top = box.getBoundingClientRect().top - view.getBoundingClientRect().top + view.scrollTop - passing;
      // (the players' panel: its headings, two starts a row, the own row open, which is higher in a narrow panel)
      const players = 113 + 39 * Math.ceil(n / 2) + (box.querySelector(".lobby-armies").offsetWidth < 800 ? 62 : 38);
      Object.assign(chatPlace, { key, side: top + players + 14 + 234 > view.clientHeight - 6 });
    }
    box.classList.toggle("chat-side", chatPlace.side);
  }
  window.addEventListener("resize", () => lobbyFit(true));
  function render() {
    if (Press.hold(render)) return;  // (press.js: never while a button is being pressed; so the other drawing functions)
    if (S.view === "multiplayer" && inMission()) return go("campaign");  // (a mission's lobby is on the Campaign page, however it was come to)
    closePop();
    document.title = `${D.appName} · ${TITLES[S.view]}`;
    $("#tbPage").textContent = S.view === "multiplayer" && inLobby() && !S.mpBrowse ? "Multiplayer · Lobby" : TITLES[S.view];
    const view = $("#view");
    const same = renderedView === S.view;
    const top = view.scrollTop;
    const inner = same ? scrollsIn(view) : [];
    // (the field being typed in keeps its focus and cursor when the page is drawn again: searches draw as you type)
    const a = document.activeElement;
    const typing = a && a.id && view.contains(a) && /^(INPUT|TEXTAREA)$/.test(a.tagName) ? [a.id, a.selectionStart, a.selectionEnd] : null;
    // (TODO 170) what a player has typed in the sign-in and sign-up fields stays when the page is drawn again (the end of the first
    // game download drew it, and the form was empty)
    const signFields = ["onName", "onPass", "onInvite", "onNewName", "onNewPass", "onCode"], typedIn = {}, searchIn = {};
    if (same) for (const id of S.view === "multiplayer" ? signFields : S.view === "settings" ? ["acName", "acPass"] : []) { const i = document.getElementById(id); if (i && i.value) typedIn[id] = i.value; }
    // (the same for the online replays' search: its words count from Search on, and the lists come in one after the other)
    if (same && S.view === "replays") for (const id of ["vfQ", "vfPlayer", "vfMap", "replayNo"]) { const i = document.getElementById(id); if (i && i.value !== i.defaultValue) searchIn[id] = i.value; }
    const chatWas = lobbyChatAt();
    view.innerHTML = (S.notice ? `<div class="notice-bar"><b>Server notice</b> <span data-no-i18n>${esc(S.notice.line || S.notice.text || "")}</span></div>` : "") + views[S.view]();
    const holoSlot = view.querySelector(".uh-slot");
    if (holoSlot) holoSlot.replaceWith(holoUnit());
    holoPlay();
    for (const [id, value] of Object.entries(typedIn)) { const i = document.getElementById(id); if (i && !i.value) i.value = value; }
    for (const [id, value] of Object.entries(searchIn)) { const i = document.getElementById(id); if (i) i.value = value; }
    if (typing) { const n = document.getElementById(typing[0]); if (n) { n.focus(); try { n.setSelectionRange(typing[1], typing[2]); } catch { /* not a text field */ } } }
    inWords();
    view.scrollTop = same ? top : 0;
    if (same) restoreScrolls(view, inner); else owedPlaces.clear();
    lobbyFit();
    lobbyChatTo(chatWas);
    renderedView = S.view;
    drawDock();
    sbUpdate();
    if (S.view === "multiplayer") { mpShape = mpShapeNow(); mpMarkDrawn(); }  // (its "signed in as" line)
    discordUpdate();
  }
  // (at: the place gone back to, or {} on the way to a player's page: TODO 294)
  function go(view, at = null) {
    if (inMission() && (view === "multiplayer" || (view === "campaign" && S.view === "multiplayer"))) { view = "campaign"; S.mpBrowse = false; Campaign.setTab("coop"); }
    closeChatMenu();
    if (!at) { S.back = []; S.pr = null; }
    S.rp = (at && at.rp) || null;
    // (vault5, 0.22.3) the menu's Maps and Mods open straight on the vault's list (not on to the Installed tab or the Map Maker
    // the player was last in), when the player is coming from another page
    if (S.view === "settings" && view !== "settings") Welcome.leave();
    if (S.view !== view && view === "maps") S.mapTab = "vault";
    if (S.view !== view && view === "mods") { S.modTab = "vault"; S.modAnyway = ""; }
    S.view = view;
    if (location.hash !== "#" + view) history.replaceState(null, "", "#" + view);
    render();
    if (view === "chat") chatEnter(!!(at && at.up));
    if (view === "play" || view === "multiplayer") readLoudRule();
    if (view === "maps" || view === "play" || view === "survival") checkMaps(true);  // ([B1] 0.18.5: maps added to the folder meanwhile)
    if (view === "survival" && window.Survival) Survival.enter();
    if (view === "campaign" && window.Campaign) Campaign.enter();
    if (view === "loud" && window.Loud) Loud.enter();
    if (view === "hotkeys" && window.Hotkeys) Hotkeys.enter();
    if (view === "units" && window.UnitDb) UnitDb.enter();
    if (view === "play") {  // (mods added to the folder meanwhile)
      Api.mods().then((mods) => {
        const changed = JSON.stringify(mods) !== JSON.stringify(S.mods);
        S.mods = mods;
        if (changed && S.view === view) render();
      });
    }
    // (the network's games: looked for every 4 s while this page is open, not otherwise)
    clearInterval(S.lanTimer);
    S.lanTimer = null;
    clearInterval(S.onlineTimer);
    S.onlineTimer = null;
    if (view === "campaign") {  // (its Co-op tab: the open missions and the lobby, as below)
      if (onlinePage()) refreshOnline(true);
      S.onlineTimer = setInterval(() => { if (onlinePage()) refreshOnline(); }, 1000);
    }
    if (view === "multiplayer") {
      refreshLanGames();
      S.lanTimer = setInterval(refreshLanGames, 4000);
      refreshOnline(true);  // (this copy's own lobby every second, the server's list every 3 s, while the page is open)
      S.onlineTimer = setInterval(refreshOnline, 1000);
    }
    if (view === "replays") loadVault();
    if (view === "settings") { loadMe(); loadShareSetting(); loadServerRoute(); }
    if (view === "multiplayer" && S.flag == null) loadShareSetting();  // (0.23.14: whether to offer a flag)
    if (view === "players") { loadMe(); loadPlayers(); if (S.profile) loadProfile(); }
    if (view === "maps") { loadMe(); loadShared(); if (S.mapTab === "vault") loadVaultMaps(); if (window.CVault) CVault.enter(S.mapTab); if (S.mapTab === "maker" && mmOffered()) mmEnter(); if (window.VaultUpd) VaultUpd.check(true); }
    if (view === "mods") enterMods();
    if (view === "multiplayer") refreshLive();
    if (view === "multiplayer" && Api.lanInfo) {  // (this PC's address: it can change between visits, as on a laptop)
      Api.lanInfo().then((lan) => {
        const changed = JSON.stringify(lan) !== JSON.stringify(S.lan);
        S.lan = lan;
        if (changed && S.view === view) render();
      });
    }
    // (the replays and logs again when their pages open: a game played meanwhile has added to both)
    if (view === "settings" && Api.routesInfo) {  // (0.18.3: the route updates came over last)
      Api.routesInfo().then((r) => {
        const changed = JSON.stringify(r) !== JSON.stringify(S.routes);
        S.routes = r;
        if (changed && S.view === view) render();
      }).catch(() => {});
    }
    if (["home", "replays", "settings", "multiplayer", "campaign"].includes(view)) {
      Promise.all([Api.replays(), Api.logs ? Api.logs() : [], Api.saves ? Api.saves() : []]).then(([replays, logs, saves]) => {
        const changed = JSON.stringify([replays, logs, saves]) !== JSON.stringify([S.replays, S.logs, S.saves]);
        S.replays = replays, S.logs = logs, S.saves = saves;
        if (!changed || S.view !== view) return;
        // (the Multiplayer page: only its online panel, which lists the saved online games once signed in, and not
        // while a field of it is typed in; the whole page drawn again would empty the sign-in form)
        if (view === "multiplayer") { if (S.online && S.online.user && !inLobby()) drawOnline(false); }
        else render();
      });
    }
  }

  // The window's own frame (tauri.conf.json: no Windows frame): its empty title bar drags the window, a double click
  // there maximises it, and its three buttons. A browser has none of this.
  const win = window.__TAURI__ && window.__TAURI__.window && window.__TAURI__.window.getCurrentWindow ? window.__TAURI__.window.getCurrentWindow() : null;
  const dragWindow = (e) => {
    if (!win || e.button !== 0 || e.target.closest("button, input, select, a")) return;
    e.preventDefault();
    (e.detail === 2 ? win.toggleMaximize() : win.startDragging()).catch(() => {});
  };
  $("#titlebar").addEventListener("mousedown", dragWindow);
  $("#sbLogo").addEventListener("mousedown", dragWindow);  // (0.17: the side bar's logo drags it too)

  // (lobby8) The host drags an army's marker on the lobby's map onto another start: the two swap places (an open start takes it).
  // Pointer events, not the page's own drag and drop (the window may take that for a file drop). A press that moved is not a click.
  let lobbyDrag = null;
  document.addEventListener("pointerdown", (e) => {
    const t = e.target.closest && e.target.closest("[data-ldrag]");
    if (!t || e.button > 0) return;
    const box = t.closest(".lobby-spots");
    if (box) lobbyDrag = { k: +t.dataset.ldrag, el: t, box, x: e.clientX, y: e.clientY, moved: false };
  });
  const dragNear = (d, e) => {
    let best = null, bd = 26;
    for (const n of d.box.querySelectorAll("[data-lspot]")) {
      if (+n.dataset.lspot === d.k) continue;
      const r = n.getBoundingClientRect(), dist = Math.hypot(e.clientX - (r.left + r.width / 2), e.clientY - (r.top + r.height / 2));
      if (dist < bd) { bd = dist; best = n; }
    }
    return best;
  };
  document.addEventListener("pointermove", (e) => {
    const d = lobbyDrag;
    if (!d) return;
    if (!d.moved) {
      if (Math.hypot(e.clientX - d.x, e.clientY - d.y) < 6) return;
      d.moved = true; S.dragging = true; d.el.classList.add("dragging");
      try { d.el.setPointerCapture(e.pointerId); } catch (x) { /* the move events still come */ }
    }
    const r = d.box.getBoundingClientRect();
    d.el.style.left = (((e.clientX - r.left) / r.width) * 100).toFixed(2) + "%";
    d.el.style.top = (((e.clientY - r.top) / r.height) * 100).toFixed(2) + "%";
    const near = dragNear(d, e);
    if (d.hot !== near) { if (d.hot) d.hot.classList.remove("hover"); d.hot = near; if (near) near.classList.add("hover"); }
  });
  const dragEnd = (e) => {
    const d = lobbyDrag;
    lobbyDrag = null;
    if (!d || !d.moved) return;
    S.dragging = false; S.noClickUntil = Date.now() + 350;
    const near = e.type === "pointerup" ? dragNear(d, e) : null, slots = (S.online && S.online.lobby && S.online.lobby.setup.slots) || [];
    const to = near ? +near.dataset.lspot : -1;
    if (to >= 0 && slots[d.k] && slots[to]) lobbyChange({ swap: [slots[d.k].spot, slots[to].spot] }, false);
    else render();
  };
  document.addEventListener("pointerup", dragEnd);
  document.addEventListener("pointercancel", dragEnd);
  // (0.23.14) The host drags a player's or an AI's row in the list: the same pointer events
  let rowDrag = null;
  document.addEventListener("pointerdown", (e) => {
    const t = e.target.closest && e.target.closest("[data-lgrab]");
    if (!t || e.button > 0 || e.target.closest("button:not([data-chatname]), select, input, a, label")) return;  // (a row is dragged by its name too)
    rowDrag = { k: +t.dataset.lgrab, el: t, lobby: t.closest(".lobby"), x: e.clientX, y: e.clientY, moved: false, hot: null };
  });
  document.addEventListener("pointermove", (e) => {
    const d = rowDrag;
    if (!d) return;
    if (!d.moved) {
      if (Math.hypot(e.clientX - d.x, e.clientY - d.y) < 6) return;
      d.moved = true; S.dragging = true; d.el.classList.add("grabbed");
      if (d.lobby) d.lobby.classList.add("grabbing");
      const s = window.getSelection && window.getSelection(); if (s) s.removeAllRanges();
    }
    d.el.style.transform = `translate(${e.clientX - d.x}px, ${e.clientY - d.y}px)`;
    const at = document.elementFromPoint(e.clientX, e.clientY);
    let hot = at && at.closest ? at.closest(".lobby [data-ldropteam], .lobby [data-lrow]") : null;
    if (hot === d.el) hot = null;
    if (d.hot !== hot) { if (d.hot) d.hot.classList.remove("drop"); d.hot = hot; if (hot) hot.classList.add("drop"); }
  });
  const rowEnd = (e) => {
    const d = rowDrag;
    rowDrag = null;
    if (!d || !d.moved) return;
    S.dragging = false; S.noClickUntil = Date.now() + 350;
    d.el.classList.remove("grabbed"); d.el.style.transform = "";
    if (d.lobby) d.lobby.classList.remove("grabbing");
    if (d.hot) d.hot.classList.remove("drop");
    if (!(e.type === "pointerup" && lobbyDrop(d.k, d.hot))) render();
  };
  document.addEventListener("pointerup", rowEnd);
  document.addEventListener("pointercancel", rowEnd);
  document.addEventListener("click", (e) => { if (S.noClickUntil && Date.now() < S.noClickUntil) { e.stopPropagation(); e.preventDefault(); S.noClickUntil = 0; } }, true);
  document.addEventListener("click", async (e) => {
    if (e.target.id === "onSignout") { e.preventDefault(); return onlineDo("signout"); }  // (a link, not a button)
    if (e.target.id === "forgotToggle") { e.preventDefault(); S.forgot = !S.forgot; return drawOnline(true); }
    if (S.rp && e.target.classList && e.target.classList.contains("rpwin")) { S.rp = null; return render(); }  // (a click outside the replay's window)
    if (S.rp === null && ["replays", "players"].includes(S.view) && e.target.closest && !e.target.closest("button, a, .name-in")) { const c = e.target.closest("[data-rpopen]"); if (c) return rpOpen(c.dataset.rpopen); }  // (anywhere on a card)
    if (S.bigMap && e.target.classList && e.target.classList.contains("bigmap")) { S.bigMap = false; return render(); }  // (U2: a click outside the large preview)
    if (e.target.dataset && e.target.dataset.sharedsw) { e.preventDefault(); return sharedPressed(e.target.dataset.sharedsw); }  // (TODO 268: a checkbox; drawn again once it is so)
    // a click anywhere in a player's row picks that player: their start is ringed on the map
    const row = e.target.closest("table.slots tr[data-row]");
    if (row && +row.dataset.row !== S.selSlot) { S.selSlot = +row.dataset.row; applySelection(); }
    if (!e.target.closest("[data-chatname], [data-chatbell]")) closeChatMenu();
    // (lobby6, PR-110: a battle card's own Watch live, which sits inside the card's button)
    const lw = e.target.closest && e.target.closest("span[data-live]");
    if (lw) { e.preventDefault(); e.stopPropagation(); return watchLive(lw.dataset.live); }
    const t = e.target.closest("button, [data-map], .name-in");  // (a name in a card's button: the name's click wins)
    if (!t) { closePop(); return; }
    if (t.dataset.mo === "skirmish" || t.dataset.mo === "lobby" || t.dataset.moPreset === "skirmish" || t.dataset.moPreset === "lobby" || t.dataset.moReset === "skirmish" || t.dataset.moReset === "lobby") return mapOptClick(t);  // (pg-launcher, 0.23.3)
    // (the project's pages and the support reminder's buttons, 2026-12-06)
    if (t.dataset.support) supportHide(t.dataset.support === "never");
    if (t.dataset.link) return openLink(t.dataset.link);
    if (t.dataset.support) return;
    if (t.dataset.win && win) return (t.dataset.win === "min" ? win.minimize() : t.dataset.win === "max" ? win.toggleMaximize() : win.close()).catch(() => {});
    if (t.classList.contains("nav")) return go(t.dataset.view);
    // (0.17: the side bar's Mods, the window; the player at its foot: their page, or the sign-in)
    if (t.id === "userChip") { const o = S.online; return o && o.user ? openProfile(o.user) : go(o && o.configured ? "multiplayer" : "settings"); }
    // (0.17: the Multiplayer page)
    if (t.dataset.gcard !== undefined) return mpSelect(+t.dataset.gcard);
    if (t.dataset.mptab) return mpTab(t.dataset.mptab);
    if (t.dataset.mplayout) { S.mp.layout = t.dataset.mplayout; mpSave(); document.querySelectorAll("[data-mplayout]").forEach((b) => { const on = b.dataset.mplayout === S.mp.layout; b.classList.toggle("on", on); b.setAttribute("aria-pressed", on); }); return drawOnline(true); }
    if (t.id === "onHostOpen" || t.dataset.mphost) { S.mpHost = true; fitSlots(); render(); $("#view").scrollTop = 0; const n = $("#onGameName"); if (n) n.focus({ preventScroll: true }); checkMaps(true); return; }
    if (t.id === "mpHostClose" || t.id === "mpHostBack") { S.mpHost = false; return render(); }
    if (t.dataset.hmap) {  // (only the card and the form drawn again: the list may be a thousand maps long)
      S.map = t.dataset.hmap; fitSlots(); save();
      document.querySelectorAll("#mapGrid .map-card.sel").forEach((x) => x.classList.remove("sel"));
      t.classList.add("sel");
      return putHtml($("#hostForm"), hostFormHtml(), true);
    }
    if (t.dataset.hmod) return hostMod(t.dataset.hmod, t.dataset.on === "1");
    if (t.id === "mpUnpick") { S.mpSel = null; return drawOnline(true); }
    if (t.id === "mpClear") { Object.assign(S.mp, { q: "", hideFull: false, hideOther: false, hidePlaying: false, friendsOnly: false }); S.hideModded = false; store.set("hideModded", false); mpSave(); return render(); }
    if (t.id === "mpBackLobby" || t.dataset.backlobby) { S.mpBrowse = false; return render(); }
    // (0.17.0-test.2: a list's Try again, and a map search cleared)
    if (t.dataset.retry) {
      const k = t.dataset.retry;
      if (k === "chat") { S.chat.overviewAt = 0; S.chat.error = ""; S.chat.linesError = null; drawChat(); return chatEnter(); }
      if (k === "friends") { S.friendsError = ""; render(); return loadFriends(); }
      if (k === "players") { S.playersError = ""; render(); return loadPlayers(); }
      if (k === "playerreplays") return prMore();
      if (k === "profile") { S.profileData = null; render(); return loadProfile(); }
      if (k === "live") {  // (no key: the same error is drawn again)
        S.live = null; S.liveError = S.liveKey = "";
        if (S.view === "replays") render(); else drawOnline(true);
        return refreshLive();
      }
      if (k === "rp") return S.rp && rpOpen(S.rp.key);
      if (k === "share") { S.shareError = ""; S.shareReplaysAsked = false; render(); return loadShareSetting(); }
      if (k === "vaultmine" && window.CVault) { CVault.state.mineError = ""; render(); return CVault.loadMine(); }
      if (k === "vaultmods" && window.CVault) return CVault.retryMods();
      if (k === "vault") { S.vaultError = ""; render(); return loadVault(); }
      if (k === "reports") { S.reportsError = ""; render(); return loadReports(); }
      if (k === "vaultmaps") { S.vaultMapsError = ""; render(); return loadVaultMaps(); }
      return;
    }
    if (t.dataset.maptype) { S.filter.type = t.dataset.maptype; mapFilterSave(); return render(); }  // (pg-launcher, 0.23.3: "Show them" under a search that the Type filter kept maps out of)
    if (t.dataset.mapclear) { Object.assign(S.filter, { q: "", players: 0, size: 0, sizeCmp: "eq", kind: "all" }); mapFilterSave(); return render(); }
    if (t.id === "mapRandom") return randomMap();
    // (U2, 2026-12-11) the lobby's map preview: its large window, and its resource icons shown or not
    if (t.dataset.lbig !== undefined) { S.bigMap = t.dataset.lbig === "1"; return render(); }
    if (t.dataset.lres !== undefined) { S.showRes = !S.showRes; store.set("showRes", S.showRes); return render(); }
    if (t.dataset.lcode === "copy") {  // (TODO 290; the page never shows the code of a hidden box, not in the message either)
      const c = ((S.online || {}).lobby || {}).code;
      if (!c || !navigator.clipboard) return;
      return navigator.clipboard.writeText(c).then(() => toast("The lobby's code is copied.", 2500), () => toast("The code could not be copied.", 3000));
    }
    if (t.dataset.lcode) { store.set("hideCode", t.dataset.lcode === "hide"); return render(); }
    if (t.id === "mpBrowse" || t.dataset.lgbrowse !== undefined) return lobbyBrowse(null);  // (the picked game's details fresh at once)
    // (lobby6, PR-109: the lobby page's own games list)
    if (t.dataset.lgopen !== undefined) return lobbyBrowse(+t.dataset.lgopen);
    if (t.id === "lgToggle") { S.lobbyGames = S.lobbyGames === false; store.set("lobbyGames", S.lobbyGames); return drawLobbyGames(); }
    if (t.dataset.leavejoin) return leaveAndJoin(+t.dataset.leavejoin);
    if (t.dataset.fixstarts) { S.options.TeamSpawn = "fixed"; save(); return render(); }  // (TODO 239)
    if (t.dataset.preset) { applyPreset(t.dataset.preset); if (t.dataset.go) return go(t.dataset.go); return render(); }
    // (0.18.3: the dock's Try again, Report and Help; Settings' Report a problem)
    if (t.dataset.dockact) {
      const k = t.dataset.dockact;
      if (k === "help") return Problems.help(t.dataset.code || (S.dockErr && S.dockErr.code));
      if (k === "report") return Problems.report(S.dockErr ? Object.assign({}, Problems.item(S.dockErr.code) || {}, S.dockErr) : null);
      if (k === "launch") { S.launchError = null; drawDock(); return S.lastLaunch ? S.lastLaunch() : null; }
      if (k === "checkupd") return checkUpdate(true);
      return recheckAll();
    }
    if (t.id === "reportProblem") return Problems.report(Problems.pending() || { code: "RF-900", detail: "", where: "settings" });
    if (t.dataset.update) return installUpdate(t.dataset.update);
    if (t.dataset.content) { e.preventDefault(); return installContent(t.dataset.content); }
    if (t.dataset.go) return go(t.dataset.go);
    if (t.dataset.map) { S.map = t.dataset.map; fitSlots(); save(); return S.view === "play" ? render() : go("play"); }
    if (t.dataset.spot !== undefined) return moveToSpot(+t.dataset.spot);
    if (t.dataset.players !== undefined) { S.filter.players = +t.dataset.players; mapFilterSave(); return render(); }
    if (t.dataset.faction !== undefined) { const sl = S.slots[+t.dataset.slot]; sl.faction = +t.dataset.faction; if (sl.kind === "human") rememberFaction(sl.faction); save(); return render(); }
    if (t.dataset.swatch) return openPop(t, +t.dataset.slot);
    if (t.dataset.color) {
      const k = +t.dataset.slot, c = +t.dataset.color;
      closePop();
      // (0.17: another army's colour is never taken, whatever the button said)
      if (S.slots.some((o, j) => j !== k && isArmy(o) && o.color === c)) return toast("Another army has that colour.", 3000);
      S.slots[k].color = c; save(); return render();
    }
    if (t.dataset.mode) { S.fullscreen = t.dataset.mode === "full"; save(); return render(); }
    if (t.dataset.sharedoff) return sharedAnswer(t.dataset.sharedoff);  // (TODO 268)
    if (t.dataset.toours) return toOurs(t.dataset.toours, t.dataset.id, t);
    if (t.dataset.folder) return openFolder(t.dataset.folder);
    if (t.id === "spectate") { setSpectate(!S.spectate); return render(); }
    // (online play)
    if (t.id === "balanceRating") return balanceTeams("rating");
    if (t.id === "onSignin") return onlineDo("signin");
    if (t.id === "useAccountName") { S.playerName = (S.online || {}).user || S.playerName; store.set("playerNameSet", true); save(); return render(); }
    if (t.id === "onSignup") return onlineDo("signup");
    if (t.id === "onHost") return onlineDo("host");
    if (t.id === "onLeave") return onlineDo("leave");
    if (t.id === "onJoinCode") return onlineDo({ code: ($("#onCode") ? $("#onCode").value.trim() : "") });
    if (t.dataset.joinlobby !== undefined) return onlineDo({ id: +t.dataset.joinlobby });
    if (t.dataset.rejoin !== undefined) return onlineDo({ rejoin: +t.dataset.rejoin });
    if (t.dataset.hostfrom) { store.set("hostFrom", t.dataset.hostfrom); return render(); }
    if (t.dataset.lock !== undefined) { S.hostLocked = t.dataset.lock === "1"; store.set("hostLocked", S.hostLocked); return drawOnline(true); }
    if (t.dataset.vault !== undefined) return watchVault(+t.dataset.vault);
    if (t.dataset.rpclose) { S.rp = null; return render(); }
    if (t.dataset.rpwon) { S.rp.won = !S.rp.won; return render(); }
    if (t.dataset.rpview) { store.set("rpView", t.dataset.rpview); return render(); }
    if (t.dataset.rpsave) return rpSave(+t.dataset.rpsave);
    if (t.id === "rpMore") { S.rpMore += 60; return render(); }
    if (t.dataset.rpopen !== undefined) return rpOpen(t.dataset.rpopen);
    // (launcher 0.12.0)
    if (t.id === "goBack") return goBack();
    if (t.id === "prMore") return prMore();
    if (t.dataset.profile !== undefined) return openProfile(t.dataset.profile);
    if (t.dataset.mutename !== undefined) return toggleMuteName(t.dataset.mutename);
    if (t.dataset.report !== undefined) { S.reportFor = t.dataset.report; S.reportText = ""; return render(); }
    if (t.id === "reportCancel") { S.reportFor = null; return render(); }
    if (t.id === "reportSend") return sendReport();
    if (t.dataset.admin) return adminDo(t.dataset.admin, { name: t.dataset.name, hours: +(t.dataset.hours || 0), days: +(t.dataset.days || 0), reason: "" });
    if (t.dataset.repdone) return adminDo("report-done", { id: +t.dataset.repdone });
    if (t.id === "noticeSend") return adminDo("notice", { text: S.noticeText || "", minutes: +(S.noticeMinutes || 0) });
    if (t.id === "noticeClear") return adminDo("notice", { clear: true });
    if (t.id === "netTest") return runNetTest();
    if (t.id === "onHostAnyway") return onlineDo("hostAnyway");
    if (t.dataset.live) return watchLive(t.dataset.live);
    if (t.dataset.rehost !== undefined) return rehost(t.dataset.rehost);
    if (t.dataset.vaultrehost) return rehostVault(+t.dataset.vaultrehost);
    if (t.id === "vfGo") return searchVault();
    if (t.dataset.vscope) return vaultScope(t.dataset.vscope, 0);
    if (t.id === "vfPrev") return vaultScope("online", (+S.vaultFilter.page || 0) - 1);
    if (t.id === "vfNext") return vaultScope("online", (+S.vaultFilter.page || 0) + 1);
    if (t.dataset.maptab) { S.mapTab = t.dataset.maptab; if (S.mapTab === "vault") loadVaultMaps(); if (window.CVault) CVault.enter(S.mapTab); if (S.mapTab === "maker") mmEnter(); if (window.VaultUpd) VaultUpd.check(true); return render(); }
    if (t.dataset.modtab) { S.modTab = t.dataset.modtab; enterMods(); return render(); }
    if (t.dataset.vmremove) return removeVaultMap(t.dataset.vmremove);
    // ([mapmaker] 0.21.0) the Map Maker's buttons
    if (t.id === "mmMake" || t.id === "mmAnother") return mmMake();
    if (t.dataset.mmtool) { S.mm.tool = t.dataset.mmtool; return render(); }
    if (t.id === "mmSave") return mmSave();
    if (t.id === "mmPlay") return mmPlay();
    if (t.id === "mmShare") return mmShare();
    if (t.dataset.vmget) return getVaultMap(+t.dataset.vmget, t);
    if (t.dataset.vmreview) return reviewMap(+t.dataset.vmreview, t.dataset.status);
    if (t.dataset.share) { S.share = { folder: t.dataset.share, author: (S.online && S.online.user) || "", permission: "author", note: "", description: "", terms: false, rights: false, licence: "" }; mmInfo().then(() => { if (S.share) render(); }); return render(); }
    if (t.dataset.shperm) { S.share.permission = t.dataset.shperm; return render(); }
    if (t.id === "shCancel") { S.share = null; return render(); }
    if (t.id === "shSend") return shareMap();
    if (t.id === "modInstall") return installMods([($("#modPath") || {}).value || ""]);
    if (t.dataset.modremove) return removeMod(t.dataset.modremove);
    if (t.dataset.modcopy) return useModCopy(t.dataset.uid, t.dataset.modcopy);
    if (t.dataset.mapcopy) return useMapCopy(t.dataset.mapfolder, t.dataset.mapcopy);
    if (t.dataset.hostmap) return hostVaultMap(t.dataset.hostmap);
    if (t.dataset.hostvault) return hostVaultCopy(t.dataset.hostvault);
    // (launcher 0.18.0: the mod vault)
    if (t.dataset.vaultget) return getVaultMod(t.dataset.vaultget);
    if (t.dataset.vaultremove) return removeVaultMod(t.dataset.vaultremove, t.dataset.uid || "");
    if (t.id === "vaultModCancel" || t.dataset.vaultcancel) return Api.vaultModCancel ? Api.vaultModCancel() : null;
    if (t.id === "discordToggle") return toggleDiscord();
    if (t.dataset.avatar !== undefined) return lookPick({ avatar: t.dataset.avatar });
    if (t.dataset.emblem !== undefined) return lookPick({ emblem: t.dataset.emblem });
    if (t.dataset.golook) { go("settings"); const e = $("#avatarPanel"); if (e) e.scrollIntoView({ block: "start" }); else S.lookSoon = true; return; }
    if (t.dataset.looktheme) { Look.setTheme(t.dataset.looktheme); return lookDraw(); }
    if (t.dataset.sndtry) return Sounds.play(t.dataset.sndtry).then((ok) => { if (!ok) toast("No sound could be played.", 4000); });
    if (t.id === "shareReplaysToggle") return toggleShareReplays();
    if (t.dataset.flagset !== undefined) return setFlag(t.dataset.flagset);
    if (t.dataset.route && t.closest("#routeSeg")) return setServerRoute(t.dataset.route);
    // (launcher 0.20.1, PR-15)
    if (t.id === "kiDefault") return keyImportLook(null);
    if (t.id === "kiChoose") { const f = $("#kiFile"); if (f) f.click(); return; }
    if (t.id === "kiApply") return keyImportApply();
    if (t.id === "kiCancel") { S.keyImport = KeyImport.newState(); render(); return Welcome.back(); }
    if (t.id === "welcomeAgain") return Welcome.again();
    // (launcher 0.21.2, PR-151)
    if (t.id === "sbBackup") return settingsBackupMake();
    if (t.id === "sbChoose") { const f = $("#sbFile"); if (f) f.click(); return; }
    if (t.id === "sbApply") return settingsRestoreApply();
    if (t.id === "sbCancel") { S.sbk = SettingsBackup.newState(); return render(); }
    // (launcher 0.13.0)
    if (t.id === "friendAdd") return friendChange((($("#friendName") || {}).value || "").trim(), true);
    // (launcher 0.15.0: the chat)
    if (t.dataset.chatname !== undefined) {
      chatMenu(t, t.dataset.chatname);
      if (!e.detail) { const b = document.querySelector("#chatMenu > button"); if (b) { b.focus(); document.getElementById("chatMenu")._from = t; } }  // (opened with the keyboard: on into the menu)
      return;
    }
    if (t.dataset.chatroom !== undefined) return chatOpen(+t.dataset.chatroom);
    if (t.dataset.lobbyinvite) return inviteSend(t.dataset.lobbyinvite);
    if (t.dataset.invitejoin) return inviteJoin(+t.dataset.invitejoin);
    if (t.dataset.inviteno) { S.inv.bar = null; return drawInviteBar(); }
    if (t.dataset.chatbell !== undefined) return bellMenu(t, +t.dataset.chatbell);
    if (t.dataset.bellset) return bellSet(+t.dataset.room, t.dataset.bellset);
    if (t.dataset.chatwith !== undefined) return chatWith([t.dataset.chatwith]);
    if (t.dataset.chatinvite !== undefined) return chatInvite(t.dataset.chatinvite);
    if (t.dataset.chatfriend !== undefined) return friendChange(t.dataset.chatfriend, t.dataset.add === "1");
    if (t.dataset.chatblock !== undefined) return chatBlock(t.dataset.chatblock, t.dataset.add === "1");
    if (t.id === "chatSend") return chatSend();
    if (t.id === "chatNewToggle") { S.chat.newOpen = !S.chat.newOpen; t.textContent = S.chat.newOpen ? "Close" : "New chat"; drawChat(); const n = $("#chatNewNames"); if (n) n.focus(); return; }
    if (t.id === "chatNewGo") return chatWith(S.chat.newNames.split(",").map((x) => x.trim()).filter(Boolean));
    if (t.id === "chatInviteGo") return chatInvite(S.chat.invite.trim());
    if (t.id === "chatLeave") return chatLeave();
    if (t.id === "chatPubLeave") return chatPubLeave();
    if (t.id === "chatOlder") return chatHistory(S.chat.room, true);
    if (t.dataset.friend !== undefined) return friendChange(t.dataset.friend, t.dataset.add === "1");
    if (t.id === "queueJoin") return queueDo(true);
    if (t.id === "queueLeave") return queueDo(false);
    if (t.id === "pwChange") return changePassword();
    if (t.id === "acNameDo") return changeName();
    if (t.id === "rsSend") return resetPassword();
    if (t.dataset.crash) return crashOpen(t.dataset.crash);
    if (t.dataset.campaign) return launchCampaign(t.dataset.campaign);  // (the Skirmish page's Campaign panel)
    if (t.id === "crashSend") return crashSend();
    if (t.id === "crashCancel") { S.crash = null; return render(); }
    if (t.id === "presetLoad") return presetLoad();
    if (t.id === "presetSave") return presetSave();
    if (t.id === "presetDel") return presetDel();
    if (t.dataset.copyreplay) { navigator.clipboard?.writeText(`Reforged replay #${t.dataset.copyreplay}`); return toast(`Copied: Reforged replay #${t.dataset.copyreplay}`, 3000); }
    if (t.id === "replayNoWatch") return openReplayNumber("watch");
    if (t.id === "replayNoRehost") return openReplayNumber("rehost");
    if (t.dataset.adminreset) { const r = await Api.onlineAdmin("reset", { name: t.dataset.adminreset }); return toast(r.ok ? `Reset code for ${t.dataset.adminreset}: ${r.code} (good for a day, once)` : plainError(r.error, "That didn't work."), 20000); }
    // (the online lobby: task E)
    if (t.id === "lobbyMaps") { S.lobbyMaps = !S.lobbyMaps; render(); const n = S.lobbyMaps && $("#mapSearch"); if (n) n.focus(); return; }
    if (t.dataset.lmap) { S.lobbyMaps = false; return lobbyChange({ map: t.dataset.lmap, spots: Math.max(2, (mapOf(t.dataset.lmap) || {}).players || 2) }, false); }
    if (t.dataset.ltake !== undefined) return lobbyChange({ slot: +t.dataset.ltake }, true);
    // (U1, 2026-12-11: the host's quick tools: a start's number, then another's, swaps them; a team painted, then each army's
    // marker; every open start closed or every closed one opened)
    if (t.dataset.lswap !== undefined) {
      const k = +t.dataset.lswap, slots = S.online.lobby.setup.slots, from = S.swapFrom;
      if (from == null || from === k || !slots[from]) { S.swapFrom = from === k ? null : k; return render(); }
      S.swapFrom = null;
      return lobbyChange({ swap: [slots[from].spot, slots[k].spot] }, false);
    }
    if (t.dataset.lset !== undefined) {  // (0.23.14: a row's own buttons)
      const x = S.online.lobby.setup.slots[+t.dataset.lset], kind = t.dataset.kind;
      if (!x) return;
      return lobbyChange(kind === "ai" ? { slot: x.spot, kind, ai: lobbyNextAi() } : { slot: x.spot, kind }, false);
    }
    if (t.dataset.lkickask !== undefined) { S.lrOpen = +t.dataset.lkickask; render(); const n = $("#kickReason"); if (n) n.focus(); return; }
    if (t.dataset.lpaint !== undefined) { S.paint = t.dataset.lpaint === "off" ? null : +t.dataset.lpaint; return render(); }
    if (t.dataset.lpaintspot !== undefined) return lobbyChange({ slot: +t.dataset.lpaintspot, team: S.paint }, false);
    if (t.dataset.lstarts) return lobbyChange({ starts: t.dataset.lstarts }, false);
    if (t.dataset.lfill) return lobbyFill();
    if (t.id === "lobserve") return lobbyChange({ observe: true }, true);
    if (t.id === "lvoteStart") return lobbyVote({ start: t.dataset.on === "1" });
    if (t.id === "lvoteMap") return lobbyVote({ map: t.dataset.on === "1" });
    if (t.dataset.lvote !== undefined) return lobbyVote({ out: +t.dataset.lvote, on: t.dataset.on === "1" });
    if (t.dataset.lropen !== undefined) { const k = +t.dataset.lropen; S.lrOpen = t.getAttribute("aria-expanded") === "true" ? -1 : k; return render(); }
    if (t.id === "lobbyAllOpts") { lobbyAllOpts(!lobbyAllOpts()); return render(); }
    if (t.dataset.lfaction !== undefined) {
      const sl = S.online.lobby.setup.slots[+t.dataset.lslot];
      if (sl && sl.kind === "player" && sl.user === S.online.me) {  // (PR-105: the player's own pick is remembered, and is their Skirmish start's too)
        rememberFaction(+t.dataset.lfaction);
        const h = (S.slots || []).find((s) => s.kind === "human"); if (h) { h.faction = +t.dataset.lfaction; save(); }
      }
      return slotChange(+t.dataset.lslot, { faction: +t.dataset.lfaction });
    }
    if (t.dataset.lswatch) return openPop(t, +t.dataset.lslot, true);
    if (t.dataset.lcolor) {
      closePop();
      const k = +t.dataset.lslot, c = +t.dataset.lcolor;
      if (S.online.lobby.setup.slots.some((o, j) => j !== k && isArmy(o) && o.color === c)) return toast("Another army has that colour.", 3000);
      return slotChange(k, { color: c });
    }
    if (t.dataset.lkick !== undefined) { const r = await Api.onlineKick(+t.dataset.lkick, ($("#kickReason") || {}).value || S.kickReason || ""); if (!r.ok) toast(plainError(r.error, "That didn't work."), 5000); return refreshOnline(true); }
    if (t.id === "lchatSend") return lobbySend();
    if (t.id === "lobbyLaunch") return lobbyLaunch();
    if (t.id === "lobbyReady") return lobbyReady();
    if (t.id === "launch") return launch();
    if (t.id === "lanOpen") return lanLaunch("lan");
    if (t.id === "lanJoin") return lanLaunch("join");
    if (t.dataset.joingame) return lanLaunch("join", t.dataset.joingame);
    if (t.dataset.getmap !== undefined) return getMap(t);
    // [mapgen] (0.19.0) the Generate a map window, its buttons; a LAN game's generated map made here
    if (t.dataset.genopen) return openGen(t.dataset.genopen);
    if (t.id === "genGo") return genGo();
    if (t.id === "genReroll") { S.gen.cfg.seed = genSeed(); genSave(); return drawGen(); }
    if (t.dataset.genagain) { genFromName(t.dataset.genagain); lobbyNeedWatch(); return redrawLobby(); }  // (TODO 254)
    if (t.dataset.genmap) { t.disabled = true; t.textContent = "Making…"; return genFromName(t.dataset.genmap).then(() => { S.lanGames = null; refreshLanGames(); }); }
    if (t.id === "mapShare") return toggleShare();
    if (t.id === "netCheck") return netCheck();
    if (t.id === "netOpen") return netPort(true);
    if (t.id === "netClose") return netPort(false);
    if (t.dataset.watch !== undefined) return watch(t.dataset.watch);
    if (t.dataset.continue !== undefined) return continueSave(t.dataset.continue);
    if (t.dataset.modanyway) {  // (TODO 156: two presses: not by accident)
      const uid = t.dataset.modanyway;
      if (S.modAnyway === uid) return toggleMod(uid, true, true);
      S.modAnyway = uid;
      return render();
    }
    if (t.dataset.mod) return toggleMod(t.dataset.mod, t.dataset.on === "1");
    if (t.dataset.lmod) return lobbyMod(t.dataset.lmod, t.dataset.on === "1");
    if (t.dataset.restrict) return toggleRestrict(t.dataset.restrict);
    // (U4: the Unit Manager)
    if (t.dataset.unitmgr) return openUnitMgr(t.dataset.unitmgr === "edit");
    if (t.dataset.umk || t.dataset.umu) return umToggle(t);
    if (t.id === "umReset") { S.um.draft.clear(); return drawUnitMgr(); }
    if (t.id === "umCancel") return closeUnitMgr();
    if (t.id === "umOk") return umSave();
    if (t.dataset.resume) { if (S.view !== "multiplayer") go("multiplayer"); return onlineDo({ resume: t.dataset.resume }); }
    if (t.id === "openMods") return openMods(t.dataset.for || "skirmish");
    if (t.id === "modsRescan") return rescanMods(t);
    if (t.dataset.gomods) { const d = $("#modsDialog"); if (d && d.open) d.close(); return go("mods"); }
    if (t.id === "extraScdRecheck") { t.disabled = true; S.install = await Api.install(); return render(); }
    if (t.id === "refreshMaps") return refreshMaps(t);
    if (t.dataset.log) return showLog(t.dataset.log);
    if (t.id === "useGameDir") return setGameDir($("#gameDir").value);
    if (t.id === "browseGameDir") return browseGameDir();
    if (t.id === "autoGameDir") return setGameDir("");
    if (t.id === "copySession") { navigator.clipboard?.writeText($("#launchSession").textContent); return toast("Session copied"); }
  });
  // (pg-launcher, 0.23.3: "More settings" of a map's options kept open or shut across redraws)
  document.addEventListener("toggle", (e) => { const d = e.target; if (d && d.dataset && d.dataset.moMore && /^(skirmish|lobby)$/.test(d.dataset.moMore)) S.mapOptMore = d.open ? d.dataset.moMore : ""; }, true);
  document.addEventListener("change", (e) => {
    const t = e.target;
    if (t.id === "flagPick") return setFlag(t.value);
    if (t.id === "kiFile") return keyImportChosen(t);  // (0.20.1, PR-15)
    if (t.id === "sbFile") return settingsRestoreChosen(t);  // (0.21.2, PR-151)
    if (t.id === "sbKeys" || t.id === "sbSettings" || t.id === "sbLauncher") { S.sbk[t.id === "sbKeys" ? "keys" : t.id === "sbSettings" ? "settings" : "launcher"] = t.checked; return render(); }
    if (t.id === "kiKeys" || t.id === "kiSettings") { S.keyImport[t.id === "kiKeys" ? "keys" : "settings"] = t.checked; return render(); }
    if (t.dataset.gen) return genField(t, false);  // ([mapgen] 0.19.0)
    if (t.dataset.mmcfg) return mmCfgField(t);  // ([mapmaker] 0.21.0)
    if (t.id === "mmOpenOwn") return t.value ? mmLoad(t.value) : undefined;
    if (t.dataset.opt) {
      S.options[t.dataset.opt] = t.value;
      if (t.dataset.opt === "ReforgedMode" && isVanilla(t.value)) S.slots.forEach((x) => { if (x.kind === "ai" && vanillaAI[x.ai]) x.ai = vanillaAI[x.ai]; });
      save(); return render();
    }
    if (t.dataset.field === "who") {
      const s = S.slots[+t.dataset.slot];
      // (the player's own slot given to an AI or left open: they spectate, as requested; picking
      // themselves in a slot again: they play)
      const was = isArmy(s);
      if (t.value === "human") { S.slots.forEach((o) => { if (o.kind === "human") o.kind = "ai"; }); s.kind = "human"; S.spectate = false; }
      else {
        if (s.kind === "human") S.spectate = true;
        if (t.value === "open") s.kind = "open";
        else { s.kind = "ai"; s.ai = t.value.slice(3); }
      }
      // (0.17: an AI or the player put in an open start takes a colour no army holds)
      if (!was && isArmy(s)) joinColor(s);
      save(); return render();
    }
    if (t.dataset.field === "team") { S.slots[+t.dataset.slot].team = +t.value; save(); return render(); }  // (the map's team numbers)
    // (the online lobby: the host's options and starts; a player's own team)
    if (t.dataset.lopt) {
      // (the host's Vanilla: the Reforged AIs seated become the game's own, one start after the other)
      if (t.dataset.lopt === "ReforgedMode" && isVanilla(t.value)) {
        const seats = S.online.lobby.setup.slots.filter((x) => x.kind === "ai" && vanillaAI[x.ai]);
        return (async () => {
          await lobbyChange({ options: { ReforgedMode: t.value } }, false);
          for (const x of seats) await lobbyChange({ slot: x.spot, kind: "ai", ai: vanillaAI[x.ai] }, false);
        })();
      }
      return lobbyChange({ options: { [t.dataset.lopt]: t.value } }, false);
    }
    if (t.dataset.lfield === "team") return slotChange(+t.dataset.lslot, { team: +t.value });
    if (t.dataset.lfield === "who") {
      const x = S.online.lobby.setup.slots[+t.dataset.lslot];
      if (t.value === "keep") return;
      if (t.value.startsWith("move:")) return lobbyChange({ swap: [x.spot, +t.value.slice(5)] }, false);  // (U1: to another start)
      return lobbyChange(t.value.startsWith("ai:") ? { slot: x.spot, kind: "ai", ai: t.value.slice(3) } : { slot: x.spot, kind: t.value }, false);
    }
    if (t.id === "sizeSel") { S.size = t.value; save(); return drawDock(); }
    if (t.id === "lookSize") return Look.setSize(t.value === "auto" ? "auto" : +t.value);
    if (t.dataset.snd) { Sounds.tick(t.dataset.snd, t.checked); return soundsDraw(); }
    if (t.id === "sndVol") { Sounds.volume(t.value, true); return Sounds.play("message"); }
    // (U2: the map lists' filters, kept on this PC)
    if (t.id === "vmPlayers") { S.vmFilter.players = +t.value; return render(); }  // (0.23.11: the Map Vault's own)
    if (t.id === "vmSize") { S.vmFilter.size = +t.value; return render(); }
    if (t.id === "mapSize") { S.filter.size = +t.value; mapFilterSave(); return render(); }
    if (t.id === "mapSizeCmp") { S.filter.sizeCmp = t.value; mapFilterSave(); return render(); }
    if (t.id === "mapKind") { S.filter.kind = t.value; mapFilterSave(); return render(); }
    if (t.dataset.moSel === "skirmish" || t.dataset.moSel === "lobby") return mapOptClick(t);  // (pg-launcher, 0.23.3: a map option's menu)
    if (t.id === "mapType") { S.filter.type = t.value; mapFilterSave(); return render(); }  // (pg-launcher, 0.23.3)
    if (t.id === "mapHideOld") { S.filter.hideOld = t.checked; mapFilterSave(); return render(); }
    if (t.id === "hideModded") { S.hideModded = t.checked; store.set("hideModded", S.hideModded); return drawOnline(true); }
    // (0.17: the games list's filters and sort, kept on this PC)
    const mpFilter = MP_FILTERS.find(([, id]) => id === t.id);
    if (mpFilter && mpFilter[0] !== "hideModded") { S.mp[mpFilter[0]] = t.checked; mpSave(); return drawOnline(true); }
    if (t.id === "mpSort") { S.mp.sort = t.value; mpSave(); return drawOnline(true); }
    if (t.id === "vfDays" || t.id === "vfMin" || t.id === "vfFrom" || t.id === "vfTo") return searchVault();
    if (t.id === "noticeMinutes") S.noticeMinutes = +t.value;
    if (t.id === "balanceSel" && t.value) { const how = t.value; t.value = ""; return hosting() ? balanceStarts(how) : balanceTeams(how); }
    if (t.dataset.hopt) return hostChange({ options: { [t.dataset.hopt]: t.value } });
  });
  document.addEventListener("input", (e) => {
    const t = e.target;
    if (t.id === "sndVol") { Sounds.volume(t.value); $("#sndVolNow").textContent = `${t.value} %`; return; }
    if (t.dataset.gen && (t.type === "text")) return genField(t, true);  // ([mapgen] 0.19.0)
    if (t.id === "mapSearch") {
      S.filter.q = t.value;
      if (hosting()) {  // (only the list)
        const maps = filteredMaps();
        $("#mapGrid").innerHTML = mapGridHtml(maps, S.map, "data-hmap");
        $("#mapGrid").scrollTop = 0;
        $("#mapNotes").innerHTML = typeNotes();
        $("#mapCount").textContent = `${maps.length} of ${listedMaps().length}`;
        return;
      }
      const pos = t.selectionStart;
      render();
      const n = $("#mapSearch"); n.focus(); n.setSelectionRange(pos, pos);
    }
    if (t.id === "playerName") { S.playerName = t.value || "Commander"; store.set("playerNameSet", true); save(); }
    if (t.id === "joinAddr") { S.joinAddr = t.value.trim(); store.set("joinAddr", S.joinAddr); }
    if (t.id === "onGameName") { S.hostName = t.value; store.set("hostName", S.hostName); }  // (kept when the panel is drawn again)
    if (t.id === "mpSearch") { S.mp.q = t.value; mpSave(); putHtml($("#mpList"), mpListHtml(), true); }
    if (t.id === "umFind" && S.um) { S.um.find = t.value; const g = $("#umGrid"); if (g) g.innerHTML = umGridHtml(); }  // (U4)
    if (t.id === "lchat") S.chatDraft = t.value;
    if (t.id === "kickReason") { S.kickReason = t.value; store.set("kickReason", S.kickReason); }  // (U1: kept for the next one)
    // (launcher 0.12.0: searches that draw as you type; fields kept when the page is drawn again)
    if (t.id === "plSearch") { S.playerSearch = t.value; clearTimeout(S.plTimer); S.plTimer = setTimeout(loadPlayers, 300); }
    if (t.id === "vmSearch") { S.vaultMapSearch = t.value; clearTimeout(S.vmTimer); S.vmTimer = setTimeout(loadVaultMaps, 350); }
    if (t.id === "reportText") S.reportText = t.value;
    if (t.id === "noticeText") S.noticeText = t.value;
    if (t.id === "mmName") { S.mm.name = t.value; S.mm.dirty = true; }  // ([mapmaker] 0.21.0)
    if (t.id === "mmDesc") { S.mm.desc = t.value; S.mm.dirty = true; }
    if (S.share && t.id === "shAuthor") S.share.author = t.value;
    if (S.share && t.id === "shNote") S.share.note = t.value;
    if (S.share && t.id === "shDesc") S.share.description = t.value;
    if (t.id === "friendName") S.friendDraft = t.value;
    if (t.id === "chatText") S.chat.draft = t.value;
    if (t.id === "chatInvite") S.chat.invite = t.value;
    if (t.id === "chatNewNames") S.chat.newNames = t.value;
    if (t.id === "presetName") S.presetDraft = t.value;
  });
  // (the Multiplayer page's folded part kept open or shut when the page is drawn again: toggle doesn't bubble)
  document.addEventListener("toggle", (e) => { if (e.target.id === "mpMore") S.mpMore = e.target.open; }, true);
  // (0.17) A game card: a double click or Enter joins it. The keys: Up and Down along the side bar, Left and Right along the
  // Multiplayer page's tabs, the arrows (and Home, End) along the game cards, the details following.
  document.addEventListener("dblclick", (e) => {
    const c = e.target.closest && !e.target.closest(".name-in") && e.target.closest("[data-gcard]");
    if (c) { e.preventDefault(); mpJoin(+c.dataset.gcard); }
  });
  document.addEventListener("keydown", (e) => {
    const t = e.target;
    if (!t || !t.closest || e.altKey || e.ctrlKey || e.metaKey) return;
    if (t.classList.contains("name-in") && (e.key === "Enter" || e.key === " ")) { e.preventDefault(); return t.click(); }
    const along = (all, i, keys) => {
      const [back, fwd] = keys;
      const k = e.key === back ? i - 1 : e.key === fwd ? i + 1 : e.key === "Home" ? 0 : e.key === "End" ? all.length - 1 : null;
      if (k === null) return null;
      e.preventDefault();
      return all[Math.max(0, Math.min(all.length - 1, k))];
    };
    if (t.classList.contains("sb-item") || t.id === "userChip") {
      const all = [...document.querySelectorAll("#sidebar .sb-item, #userChip")];
      const n = along(all, all.indexOf(t), ["ArrowUp", "ArrowDown"]);
      if (n) n.focus();
      return;
    }
    if (t.dataset.mptab) {
      const all = [...document.querySelectorAll("[data-mptab]")];
      const n = along(all, all.indexOf(t), ["ArrowLeft", "ArrowRight"]);
      if (n) mpTab(n.dataset.mptab);
      return;
    }
    if (t.dataset.gcard !== undefined) {
      if (e.key === "Enter") { e.preventDefault(); return mpJoin(+t.dataset.gcard); }
      const all = [...document.querySelectorAll("#mpList [data-gcard]")];
      const i = all.indexOf(t);
      // (in the cards' grid Up and Down go a row, by the cards across it; in the list, one)
      const across = S.mp.layout === "list" ? 1 : Math.max(1, all.filter((c) => c.offsetTop === t.offsetTop).length);
      const k = e.key === "ArrowLeft" ? i - 1 : e.key === "ArrowRight" ? i + 1 : e.key === "ArrowUp" ? i - across : e.key === "ArrowDown" ? i + across : e.key === "Home" ? 0 : e.key === "End" ? all.length - 1 : null;
      if (k === null) return;
      e.preventDefault();
      const n = all[Math.max(0, Math.min(all.length - 1, k))];
      if (n && n !== t) { n.focus(); mpSelect(+n.dataset.gcard); }
    }
  });
  // (0.17.0-test.2) Escape closes what is open over the page: the colours, a name's menu, the lobby's maps, the host's form
  // (the dialogs close by themselves); the focus goes back where it was
  document.addEventListener("keydown", (e) => {
    if (e.key !== "Escape" || document.querySelector("dialog[open]")) return;
    if (pop) { const from = pop._from; closePop(); if (from && document.contains(from)) from.focus(); return e.preventDefault(); }
    if (S.rp) { S.rp = null; render(); return e.preventDefault(); }
    if (S.bigMap) { S.bigMap = false; render(); return e.preventDefault(); }  // (U2: the lobby preview's large window)
    const menu = document.getElementById("chatMenu");
    if (menu) { const from = menu._from; closeChatMenu(); if (from && document.contains(from)) from.focus(); return e.preventDefault(); }
    if (S.view === "multiplayer" && inLobby() && !S.mpBrowse && S.lobbyMaps) { S.lobbyMaps = false; render(); const b = $("#lobbyMaps"); if (b) b.focus(); return e.preventDefault(); }
    if (hosting()) { S.mpHost = false; render(); const b = $("#onHostOpen"); if (b) b.focus(); return e.preventDefault(); }
  });
  // (U2, 2026-12-11) The host's right click on an open or closed start of the lobby's map: closes it, or opens it again
  document.addEventListener("contextmenu", (e) => {
    const b = e.target.closest && e.target.closest(".spot-mark[data-lspot]");
    if (!b || !inLobby() || !lobbyHost()) return;
    const st = S.online.lobby.setup, x = st.slots[+b.dataset.lspot];
    if (st.resume || S.online.lobby.starting || S.online.running) return;
    e.preventDefault();
    if (x && (x.kind === "open" || x.kind === "closed")) lobbyChange({ slot: x.spot, kind: x.kind === "open" ? "closed" : "open" }, false);
    else toast("Only an open or a closed start is closed or opened this way.", 3000);
  });
  // Enter in a sign-in or join field presses its button
  document.addEventListener("keydown", (e) => {
    if (e.key !== "Enter" || !e.target.id) return;
    if (e.target.id === "lchat") { e.preventDefault(); return lobbySend(); }
    const map = { onName: "#onSignin", onPass: "#onSignin", onInvite: "#onSignup", onNewName: "#onSignup", onNewPass: "#onSignup", onCode: "#onJoinCode", joinAddr: "#lanJoin", gameDir: "#useGameDir",
      vfQ: "#vfGo", vfPlayer: "#vfGo", vfMap: "#vfGo", reportText: "#reportSend", noticeText: "#noticeSend", modPath: "#modInstall",
      friendName: "#friendAdd", chatText: "#chatSend", chatInvite: "#chatInviteGo", chatNewNames: "#chatNewGo", replayNo: "#replayNoWatch", pwNew2: "#pwChange", rsNew: "#rsSend", presetName: "#presetSave" };
    const b = map[e.target.id] && $(map[e.target.id]);
    if (b && !b.disabled) { e.preventDefault(); b.click(); }
  });

  // hovering a player's row lifts their start on the map
  document.addEventListener("mouseover", (e) => {
    const row = e.target.closest ? e.target.closest("table.slots tr[data-row]") : null;
    const k = row ? +row.dataset.row : -1;
    document.querySelectorAll(".spot-mark[data-spot]").forEach((b) => b.classList.toggle("hover", +b.dataset.spot === k));
    // (0.17.0-test.2: a lobby start's card too)
    const card = e.target.closest ? e.target.closest("[data-lrow]") : null;
    const j = card ? +card.dataset.lrow : -1;
    document.querySelectorAll(".spot-mark[data-lspot]").forEach((b) => b.classList.toggle("hover", +b.dataset.lspot === j));
  });

  let pop = null;
  $("#view").addEventListener("scroll", () => closePop(), { passive: true });  // (the colours stay by their swatch)

  // The window at rest while nobody looks at it (minimised, or another window in front, as the game is): its
  // animations stopped. Open and idle they took one or two of the processor's 16 threads and 14% of the card on this
  // PC's 540 Hz screen, which a 50,000-unit battle then lacked (step 4, 2026-11-30).
  const calm = () => { document.body.classList.toggle("calm", document.hidden || !document.hasFocus()); holoPlay(); };
  window.addEventListener("blur", calm);
  window.addEventListener("focus", calm);
  document.addEventListener("visibilitychange", calm);
  calm();
  // (lobby: the online lobby's start, whose colours the server keeps one army's each)
  // The colours over the whole window, beside the swatch: inside a panel they were cut off at its edge (the panels'
  // cut corners clip what they hold), so the bottom row's showed only a part (by request). Below the swatch,
  // or above it when there's no room below; closed when the page scrolls or is drawn again.
  // (0.17: the Skirmish page's too: before, every colour could be picked there, another army's as well) A colour another
  // army holds is shown taken, crossed and named, and can't be picked.
  function openPop(anchor, slot, lobby) {
    closePop();
    pop = document.createElement("div");
    pop.className = "color-pop";
    pop.setAttribute("role", "listbox");
    pop.setAttribute("aria-label", "Army colour");
    const owners = lobby
      ? colorOwners(S.online.lobby.setup.slots, slot, (x) => (x.kind === "ai" ? aiName(nowAI(x.ai)) : (lobbyMember(x.user) || {}).name || x.seat_name || "A player"))
      : colorOwners(S.slots, slot, (x) => (x.kind === "human" ? S.playerName + " (you)" : aiName(x.ai)));
    const mine = lobby ? (S.online.lobby.setup.slots[slot] || {}).color : (S.slots[slot] || {}).color;
    pop.innerHTML = D.colors.map((c, i) => (D.colorsOut || []).includes(i + 1) ? "" : owners[i + 1] ? `<button class="taken" disabled aria-disabled="true" style="--c:${c}" title="Taken: ${esc(owners[i + 1])}" aria-label="Colour ${i + 1}, taken by ${esc(owners[i + 1])}"></button>`
      : lobby ? `<button data-lslot="${slot}" data-lcolor="${i + 1}" class="${mine === i + 1 ? "mine" : ""}" style="--c:${c}" title="Colour ${i + 1}" aria-label="Colour ${i + 1}"></button>`
      : `<button data-slot="${slot}" data-color="${i + 1}" class="${mine === i + 1 ? "mine" : ""}" style="--c:${c}" title="Colour ${i + 1}" aria-label="Colour ${i + 1}"></button>`).join("");
    document.body.appendChild(pop);
    pop._from = anchor;
    const r = anchor.getBoundingClientRect();
    const w = pop.offsetWidth, h = pop.offsetHeight;
    // (under the swatch, ending at it as in Skirmish's colour column; one at a page's left, as a lobby's, opens to the
    // right instead of over the side bar)
    const pageLeft = ($("#view") || document.body).getBoundingClientRect().left + 8;
    const left = Math.max(8, Math.min(window.innerWidth - w - 8, r.right - w < pageLeft ? r.left : r.right - w));
    const top = r.bottom + 6 + h <= window.innerHeight - 8 ? r.bottom + 6 : Math.max(8, r.top - h - 6);
    pop.style.left = left + "px"; pop.style.top = top + "px";
    const first = pop.querySelector("button.mine") || pop.querySelector("button:not(:disabled)");
    if (first) first.focus({ preventScroll: true });
  }
  function closePop() { if (pop) { pop.remove(); pop = null; } }

  // (the LAN tab: the game's own LAN screen, a friend's address, the games on this network, direct connection)
  function lanTabHtml() {
    const e = lanEngine();
    const ok = ready(e);
    const why = !e ? "This copy can't play LAN games." : !installed(e) ? "The game isn't installed yet: press Continue below."
      : missingFor(e).length ? "One more download first: press Continue below." : "";
    const port = (S.lan && S.lan.port) || 16010;
    const addr = S.lan && S.lan.address;
    return `<div class="panel"><div class="panel-head"><span class="panel-title">Local network</span>
      <span class="faint" style="font-size:12px">Games on your network are looked for every few seconds</span></div>
      <div class="panel-body">
        <div class="cards" style="margin-bottom:16px">
          <div class="card" style="padding:0"><span class="tag accent">Host or find</span><h3>The LAN screen</h3>
            <p>Opens the game's LAN screen. Press Create to host: friends on your network see your game in the list.</p>
            <div style="margin-top:12px"><button class="btn primary" id="lanOpen" ${ok ? "" : "disabled"}>Open the LAN screen</button></div></div>
          <div class="card" style="padding:0"><span class="tag accent">Join</span><h3>By address</h3>
            <p>Your friend's address and port. The game opens with them filled in: press Connect.</p>
            <div class="row" style="margin-top:12px"><input type="text" id="joinAddr" placeholder="192.168.1.20:${port}" value="${esc(S.joinAddr || "")}" spellcheck="false">
              <button class="btn" id="lanJoin" ${ok ? "" : "disabled"}>Join</button></div></div>
        </div>
        ${why ? `<div class="faint" style="margin-bottom:10px">${esc(why)}</div>` : ""}
        <div class="lbl">Games on your network</div>
        <div id="lanGames">${lanGamesHtml(ok)}</div></div></div>
    <details class="more" id="mpMore" ${S.mpMore ? "open" : ""}><summary>Direct connect and troubleshooting</summary>
      <div class="cards" style="margin-top:12px">
        <div class="panel card"><span class="tag accent">Internet</span><h3>Host without the server</h3>${internetCard(port)}</div>
        <div class="panel card"><span class="tag">This PC</span><h3>Your network</h3>
          <p>${addr ? `Your address on this network: <b>${esc(addr)}</b>. A friend on it joins your game at <b>${esc(addr)}:${port}</b>. For friends who join by address, untick Auto Port in the LAN screen so your game uses port ${port}.` : "Your address on this network wasn't found. Windows' <b>ipconfig</b> shows it, as IPv4 Address."}</p>
          <p class="faint" style="margin-top:8px">${firewallNote(S.lan && S.lan.network)} Every player needs the same version of this launcher and their own copy of Forged Alliance: the lobby checks, and says what differs.</p></div>
        <div class="panel card"><span class="tag">Maps</span><h3>Share your maps</h3>
          <p>While on, players on this network can fetch the maps you added to this PC from this launcher (port 16012). The game's own maps are never passed on: every player has them.</p>
          <div style="margin-top:12px"><button class="btn ${S.sharing ? "primary" : ""}" id="mapShare">${S.sharing ? "Sharing your maps: on" : "Share your maps: off"}</button></div></div>
        <div class="panel card" id="lanHelp"><span class="tag">Help</span><h3>If a LAN game doesn't work</h3>${lanHelpHtml(port)}</div>
      </div></details>`;
  }
  // (2026-12-10, a player's report: hosting showed the game's menu for a second, then only its background) What goes
  // wrong with LAN games on a player's PC, and what to try. The game itself says so too from game build ui-54 on:
  // the maps it can't read are left out of its lists (its log names them), a LAN screen that can't open leaves a box
  // with the reason, and a port another program holds gets a box over Connecting…
  function lanHelpHtml(port) {
    return `<p><b>The LAN screen doesn't open, only the menu's background shows:</b> a map you added yourself can stop it, in
        Documents\\My Games\\Gas Powered Games\\Supreme Commander Forged Alliance\\maps, in maps-reforged beside it, or in the game's own maps folder. Move the newest out and try again.</p>
      <p style="margin-top:8px"><b>Your friend doesn't see your game:</b> both PCs need the same network, and Windows' firewall must allow the game (moho64ui.exe).
        A VPN or a second network adapter can send the game's search to the wrong network: join by address instead.</p>
      <p style="margin-top:8px"><b>The lobby stays on Connecting…:</b> another program uses the port (${port} with Auto Port unticked).
        Press Abort Connect, then host again with Auto Port ticked.</p>
      <p class="faint" style="margin-top:8px">Still stuck? Report a Problem on the game's main menu (Ctrl+F1) saves the details in a zip on your Desktop that you can send us.</p>`;
  }
  // The games the network's hosts answered with (lan_games, every 4 s while the page is open): only that list is
  // drawn again, so that typing in the address field goes on
  function lanGamesHtml(ok) {
    const list = S.lanGames;
    if (S.lanError) return listState("unreachable", "This network could not be searched", `The launcher tries again every few seconds. <span>${esc(S.lanError)}</span>`);
    if (!list) return listState("loading", "Looking for games on this network…");
    if (!list.length) return listState("empty", "No LAN games right now", "A game hosted from the game's LAN screen on this network shows here. Host one with Open the LAN screen.");
    return `<table class="slots"><thead><tr><th>Game</th><th>Host</th><th>Map</th><th>Players</th><th>Address</th><th></th></tr></thead><tbody>
      ${list.map((g) => {
        const m = S.maps.find((x) => (x.folder || "").toLowerCase() === (g.map || "").toLowerCase());
        return `<tr><td class="cut"${g.name ? " data-no-i18n" : ""}>${esc(g.name || "Unnamed game")}</td><td data-no-i18n>${esc(g.host || "")}</td>
          <td>${m ? esc(m.name) : isGen(g.map) && genOffered() ? `<span data-no-i18n>${esc(g.map)}</span> <span class="tag soon">A generated map</span>
            <button class="btn ghost" data-genmap="${esc(g.map)}" title="Made on this PC from its name: the same map as the host's">Make it</button>` : `${esc(g.map || "?")} <span class="tag soon">You don't have it</span>
            <button class="btn ghost" data-getmap="${esc(g.map || "")}" data-from="${esc(g.address)}" title="From the host's launcher, if it shares its maps">Get it</button>`}</td>
          <td>${g.players != null ? esc(String(g.players)) : ""}</td><td class="faint">${esc(g.address)}${g.thisPc || (S.lan && S.lan.address && g.address.startsWith(S.lan.address + ":")) ? " (this PC)" : ""}</td>
          <td style="text-align:right"><button class="btn ghost" data-joingame="${esc(g.address)}" ${ok ? "" : "disabled"}>Join</button></td></tr>`;
      }).join("")}</tbody></table>`;
  }
  async function refreshLanGames() {
    if (S.view !== "multiplayer" || !Api.lanGames) return;
    // (a search that failed is said, not shown as "no games"; the games found before go: they
    // may be over, and the search runs again in a few seconds)
    const r = await askList(Api.lanGames(), "games"), was = JSON.stringify([S.lanGames, S.lanError]);
    S.lanGames = r.ok ? r.games : null;
    S.lanError = r.ok ? "" : String(r.error).replace(/^The network couldn't be asked: /, "");
    if (JSON.stringify([S.lanGames, S.lanError]) === was) return;
    drawLanGames();
  }
  function drawLanGames() {
    if (Press.hold(drawLanGames)) return;
    const el = $("#lanGames");
    if (el && S.view === "multiplayer") el.innerHTML = lanGamesHtml(ready(lanEngine()));
    if (S.view === "multiplayer") putHtml($("#mpTabs"), mpTabsHtml(), true);  // (0.17: the LAN tab's count)
  }
  // ---- the online lobby, in the launcher (step 6 task E, 2026-11-30: "It should be just like skirmish") ----
  // The server holds its setup (map, options, starts); this page shows it as Skirmish shows a battle. The host changes
  // the map, the options, the AIs and any start's team; each player their own start, faction, team and colour, and
  // Ready. The host's Launch starts every player's game straight into the battle. Every change goes to the server,
  // which answers with the lobby as it is now; the other players' changes come in its events (refreshOnline).
  const inLobby = () => !!(S.online && S.online.member && S.online.lobby && S.online.lobby.setup);
  // (TODO 265) ... a campaign mission's; and the pages that show open lobbies and one's own: Multiplayer, and Campaign > Co-op
  const inMission = () => inLobby() && S.online.lobby.campaign === true && !!window.Coop;
  const onlinePage = () => S.view === "multiplayer" || (S.view === "campaign" && !!window.Coop && Campaign.tab() === "coop");
  // (the server's list: the missions' lobbies apart from the battles', and whether it has such lobbies at all)
  const takeLobbies = (r) => { S.missionServer = r.campaign === true; S.missionEach = r.campaign_each === true; S.missions = (r.lobbies || []).filter((g) => g.campaign === true); return (r.lobbies || []).filter((g) => g.campaign !== true); };
  // (a saved online game's seats in a line: "Alice, Bob and 1 AI")
  const seatLinks = (o) => {
    const ais = (o.seats || []).filter((x) => x.kind === "ai").length;
    return (o.seats || []).filter((x) => x.kind === "player").map((x) => nameIn(x.name)).join(", ") + (ais ? ` <span>and ${ais} AI</span>` : "");
  };
  // The saved online games, to resume on the Multiplayer page (task F)
  function resumeHtml() {
    const list = ours(S.saves).filter((r) => r.online).slice(0, 6);
    if (!list.length) return "";
    return `<div><div class="lbl">Resume a saved online game</div>
      <table class="slots"><tbody>${list.map((r) => `<tr><td><b data-no-i18n>${esc(r.name)}</b><br><span class="faint resume-line" style="font-size:12px">${seatLinks(r.online)} · <span>on ${esc((mapOf(r.online.map) || {}).name || r.online.map || "")}${r.date ? ` · ${esc(r.date)}` : ""}</span></span></td>
        <td style="text-align:right"><button class="btn primary" data-resume="${esc(r.file)}">Resume online</button></td></tr>`).join("")}</tbody></table>
      <div class="faint" style="font-size:12.5px; margin-top:6px">Its players take their seats back in the lobby.</div></div>`;
  }
  const lobbyHost = () => inLobby() && S.online.lobby.host_id === S.online.me;
  const lobbyMember = (id) => ((S.online.lobby || {}).members || []).find((m) => m.id === id);
  // (U1, 2026-12-11) A rating as the lobby shows it: rounded to 100, with the number of rated games it stands on; an
  // unrated player as such
  const r100 = (r) => Math.round((+r || 0) / 100) * 100;
  const rateHtml = (x, cls = "") => x && x.rated
    ? `<b class="${cls}" title="Rating, rounded to 100">${r100(x.rating)}</b> <span class="faint ls-games" title="Rated games played">${x.rated} game${x.rated === 1 ? "" : "s"}</span>`
    : `<span class="faint" title="No rated game yet">Unrated</span>`;
  const lobbyMe = () => lobbyMember(S.online.me) || {};
  // (lobby8: whether the full list of settings is open in the lobby; null until the player chooses: then the host sees it, a guest does not)
  const lobbyAllOpts = (v) => { if (v === undefined) return store.get("lobbyAllOpts", null); store.set("lobbyAllOpts", !!v); return !!v; };
  const aiName = (key) => (D.ais.find((a) => a.key === key) || { name: "AI" }).name;
  // (the server calls an AI's seat of an online game "AI: " and its key, "AI: m28aiair": shown by the AI's name)
  const seatName = (n) => { const m = /^AI: ([a-z0-9_]+)$/.exec(n || ""), a = m && D.ais.find((x) => x.key === m[1]); return a ? a.name : n; };
  // (a replay's mods without the game's built-in M28: by its uid, or, in a list of names alone, one "M28AI" in a game that an M28 AI played)
  // (players: seats; the server's record of an online game also has `players`, but as one line of text, "Alice, Bob")
  const modsShown = (mods, players) => {
    const m28 = (Array.isArray(players) ? players : []).some((p) => p && (M28.is(p.ai) || /^AIx?: m28/i.test(p.name || "")));
    const list = (mods || []).filter((x) => (x && x.uid) !== M28.UID), i = m28 ? list.findIndex((x) => (typeof x === "string" ? x : x && !x.uid && x.name) === "M28AI") : -1;
    return i < 0 ? list : list.filter((_, k) => k !== i);
  };
  // ---- (lobby8) WHO is missing what: each member's launcher says what its PC lacks for the lobby (server 0.7.9: the member's
  // "need": { map, mods[], how: "vault" | "host" | "", pct }); the lobby shows it on the member's card, in the host's bar and
  // in the sentence that says why Launch waits. A member's game build that is not the lobby's is said in plain words, with
  // the update offered to the player it is true of. ----
  // (the game build this PC has against another: null when they are the same, or either is unknown)
  function buildGap(theirs) {
    const mine = (S.online && S.online.game) || "";
    if (!theirs || !mine || theirs === mine) return null;
    const num = (s) => { const m = /(\d+)\s*$/.exec(String(s)); return m ? +m[1] : null; };
    const a = num(mine), b = num(theirs);
    const g = S.update && S.update.configured && !S.update.dev ? S.update.game : null;
    // (older: this PC's build is behind; update: the update the launcher already knows is at least the other's build)
    return { mine, theirs, older: a != null && b != null ? a < b : null, update: !!(g && a != null && b != null && a < b && num(g.version) != null && num(g.version) >= b), newest: g ? g.version : "" };
  }
  // (a plain sentence for this PC's own gap)
  const buildGapText = (gap) => (gap.older === false
    ? `This game runs build ${gap.theirs}; yours is newer (${gap.mine}). The host needs to update their game: players on different builds cannot start together.`
    : `Your game is build ${gap.mine}; this game runs build ${gap.theirs}. ${gap.update ? "Update your game first (the button here), then you can get ready." : "Press Check for updates, then Continue: players on different builds cannot start together."}`);
  // What a member of the lobby lacks, from their launcher: [{ kind: "map" | "mod" | "build" | "modver", text, tip }]
  function memberNeeds(m) {
    const l = S.online.lobby, out = [];
    const n = m && m.need;
    if (n && n.map && n.how === "make") out.push({ kind: "map", text: "Making the map", tip: "The launcher is making this generated map there." });
    else if (n && n.map && n.how === "failed") out.push({ kind: "map", text: "Can't make the map", tip: "This generated map couldn't be made there." });
    else if (n && n.map) out.push({ kind: "map", text: "Missing the map", tip: `${m.name} doesn't have this map yet.` });
    if (n && n.mods && n.mods.length) {
      const names = n.mods.join(", ");
      out.push({ kind: "mod", text: n.mods.length === 1 ? `Missing mod ${n.mods[0]}` : `Missing ${n.mods.length} mods`, tip: `${m.name} is missing: ${names}.` });
    }
    if (m && l.version && m.version !== l.version) out.push({ kind: "build", text: `Game ${m.version || "?"}`, tip: `${m.name}'s game is build ${m.version || "unknown"}; this lobby runs build ${l.version}. They need to update their game before the start.` });
    lobbyModNotes().filter((d) => m && d.id === m.id).forEach((d) => out.push({ kind: "modver", text: d.newer ? "Newer mod" : "Mod out of date", tip: d.text }));
    return out;
  }
  // (0.23.8, TODO 51: a launcher before 0.23.7 in the lobby keeps the whole game on the main relay; whose it is, as the server says)
  function oldLaunchersHtml(l) {
    const names = l.members.filter((m) => m.old_launcher).map((m) => m.name);
    return names.length ? `<span class="faint">${esc(`Old launcher: ${names.join(", ")}. The game can't use the nearest relay until they update.`)}</span>` : "";
  }
  // Which way the lobby's game will take, in one line. The server's "relay" is the relay of the game, and "relay_split" whether
  // the two relays are joined for it. A server that does not send "relay_split" calls a joined game "main" before its start and by
  // the remote relay's name after it, so then only a remote relay named before the start is sure: nothing is said otherwise.
  // Before the start one relay is named only when every member's trip to it is known: the server leaves out a member who has said
  // none yet, but its start counts them, and may then join the two relays.
  function gameServer(l) {
    const place = { main: "USA", moscow: "Moscow" }[l.relay] || l.relay;
    if (!l.relay || !l.members.some((m) => m.ping != null)) return "";
    const begun = l.starting || l.in_game;
    const sure = begun || l.members.every((m) => m.ping != null);
    if (l.relay_split === undefined) return l.relay !== "main" && !begun && sure ? `Game server: ${place}` : "";
    if (l.relay_split) return "Game server: USA and Moscow, joined";
    return sure ? `Game server: ${place}` : "";
  }
  function gameServerHtml(l) {
    const way = gameServer(l);
    return (way ? `<span class="faint" id="gameServer" title="Chosen for this game from the trips its players' launchers measured">${esc(way)}</span>` : "")
      + (S.online && S.online.no_relay ? `<span class="tag warn" id="noRelay">This PC reaches neither game server. A VPN may help.</span>` : "");
  }
  function lobbyProblems(l) {
    const st = l.setup;
    const out = [];
    if (st.slots.filter((x) => x.kind === "player" || x.kind === "ai").length < 2) out.push(l.campaign ? "A mission together needs two players at least." : "A battle needs two armies: add an AI or wait for a player.");
    // (TODO 265: a mission's lobby: whose launcher or game is too old, and who of a saved one is missing; the server refuses the start as well)
    if (l.campaign) {
      const need = Coop.needs(l);  // (TODO 340: an army each, or a higher unit limit, needs newer ones)
      l.members.filter((m) => m.campaign_old).forEach((m) => out.push(`${m.name}'s launcher is too old for ${need.what}: it needs an update.`));
      l.members.filter((m) => m.build_old).forEach((m) => out.push(`${m.name}'s game is too old for ${need.what}: it needs version ui-${need.build} or newer.`));
      if (st.resume) st.slots.filter((x) => x.kind === "player" && !x.user).forEach((x) => out.push(`${x.seat_name || "?"} isn't here: a saved mission goes on with the players who began it.`));
    }
    // (lobby8: who lacks the map or a mod, by name, before the general "waiting")
    const others = l.members.filter((m) => m.id !== l.host_id);
    const lack = others.map((m) => ({ m, n: memberNeeds(m).filter((x) => x.kind === "map" || x.kind === "mod") })).filter((x) => x.n.length);
    lack.forEach(({ m, n }) => n.forEach((x) => out.push(`${m.name} is missing ${x.kind === "map" ? "the map" : x.text.replace(/^Missing /, "")}.`)));
    // (0.18.4: a member whose copy of a lobby mod differs, as their launcher said in the lobby chat)
    lobbyModNotes().forEach((n) => out.push(n.text));
    const lacking = new Set(lack.map((x) => x.m.id));
    const waiting = others.filter((m) => !m.ready && !lacking.has(m.id)).map((m) => m.name);
    if (waiting.length) out.push(`Waiting for ${waiting.join(", ")} to press Ready.`);
    // (lobby8: a member on another game build: said plainly, with what to do, not as the game's "differs" at the start)
    others.filter((m) => l.version && m.version !== l.version && !m.build_old).forEach((m) => out.push(`${m.name}'s game is build ${m.version || "unknown"}; this lobby runs build ${l.version}. They need to update their game before the start.`));
    // (0.23.22: with cheats on, whose launcher would start its game without them; the server refuses the start as well)
    l.members.filter((m) => m.cheats_old).forEach((m) => out.push(`Cheats are on, and ${m.name}'s launcher is too old for them: it needs an update.`));
    if (!mapOf(st.map)) out.push(isGen(st.map) ? genMissingText(st.map) : `You don't have this map.${inSharedOff("maps", st.map) ? " " + OFF_MAP : ""}`);  // ([mapgen] 0.19.0)
    if (st.resume && !l.save_ready) out.push("The saved game is still going to the server.");
    return out;
  }
  // The lobby (0.17.0-test.2, laid out as the Multiplayer page's details of a game, as the community client presents
  // them): its head (name, marks, code, Browse games, Leave); one bar with what the host changes (the map, the teams'
  // balance, the mods) and where the lobby stands (who is not Ready yet); the armies as columns by team, each start a card
  // (colour, faction, name, rating, Ready or not), the open starts under them; the chat with who is here; beside them the
  // map with its starts and the options and mods as a list, the host's as choices. Launch or Ready is the dock's button.
  // (the options of an online game as rows, for the lobby and the page a lobby is made on; attr: what a choice does, "" for words only)
  // (l: the online lobby they are of, for the one option only a lobby itself can have: lobbyHas)
  function optRowsHtml(options, slots, attr, l) {
    return [...new Set(D.options.map((x) => x.group))].map((g) => {
      // (flow fields, 2026-12-09: no Skirmish-only option in an online lobby)
      const rows = optList(options.ReforgedMode).filter((x) => x.group === g && lobbyHas(x, l) && optShown(x, options, slots)).map((x) => {
        const v = String(options[x.key]);
        const changed = v !== String(x.def);
        const text = (optValues(x, options.ReforgedMode, true).find(([k]) => k === v) || x.values.find(([k]) => k === v) || [v, v])[1];
        // (lobby5, PR-107) a setting that differs from the standard: a mark before its name, and "Standard: X" as the row's tooltip
        const stdText = (x.values.find(([k]) => k === String(x.def)) || [x.def, x.def])[1];
        const mark = changed ? `<i class="lo-dot" aria-hidden="true"></i>` : "", tip = changed ? ` title="${esc("Standard: " + stdText)}" data-changed="1"` : "";
        return attr
          ? `<label class="lo-row ${changed ? "changed" : ""}"${tip}><span class="lo-k" title="${esc(x.help || "")}">${mark}${esc(x.label)}</span><select ${attr}="${esc(x.key)}">${optValues(x, options.ReforgedMode, true).map(([k, t]) => `<option value="${esc(k)}" ${v === k ? "selected" : ""}>${esc(t)}</option>`).join("")}</select></label>`
          : `<div class="lo-row ${changed ? "changed" : ""}"${tip}><span class="lo-k" title="${esc(x.help || "")}">${mark}${esc(x.label)}</span><span class="lo-v">${esc(text)}</span></div>`;
      }).join("");
      return rows ? `<div class="opt-group">${esc(g)}</div>${rows}${g === "Survival" ? survivalNote(options) : ""}` : "";
    }).join("");
  }
  // (the chat of a lobby's page, a battle's or a mission's)
  function lobbyChatPanel(o, l, watchers) {
    const chatLines = (o.chat || []).filter((c) => !(c.kind === "chat" && S.mutedNames.includes(c.name))).slice(-80).map((c) => c.kind === "chat" && modChatText(c) ? `<div class="cl info">${esc(modChatText(c))}</div>` : c.kind === "chat" ? `<div class="cl" data-no-i18n>${markOf(l.members.find((x) => x.name === c.name))}<b>${cnWrap(nameIn(c.name, true), memberColorByName(c.name))}:</b> ${esc(c.text)}</div>` : lobbyLines(c.text).map((t) => `<div class="cl ${c.kind}">${esc(t)}</div>`).join("")).join("");
    return `<section class="panel lobby-chat" aria-label="Lobby chat"><div class="panel-head"><span class="panel-title">Chat</span><span class="faint" style="font-size:12px">${l.members.length} in the lobby${watchers.length ? ` · ${watchers.length} watching` : ""}</span></div>
        <div class="panel-body"><div class="chat-log" id="chatLog" data-lobby="${l.id}" aria-live="polite">${chatLines}</div>
          <div class="row lobby-say"><input type="text" id="lchat" placeholder="Say something to the lobby" maxlength="300" value="${esc(S.chatDraft || "")}" aria-label="Chat to the lobby"><button class="btn" id="lchatSend">Send</button></div></div></section>`;
  }
  function lobbyView() {
    const o = S.online, l = o.lobby, st = l.setup;
    const resume = st.resume || null;  // (a saved game resumed: its map, options and armies the save's; task F)
    const host = lobbyHost() && !resume;
    const m = mapOf(st.map);
    const starting = !!(l.starting || o.running);
    const maps = filteredMaps();
    const options = Object.assign(Object.fromEntries(D.options.map((x) => [x.key, x.def])), st.options || {}, { CheatsEnabled: String(lobbyCheats(l).on) });
    const mine = st.slots.find((x) => x.kind === "player" && x.user === o.me);
    const watchers = st.observers || [];
    const hostName = (lobbyMember(l.host_id) || {}).name || l.host || "";
    const lines = (o.lines || []).slice(-6);
    const problems = lobbyProblems(l);
    const missing = lobbyMissing();  // (a guest's own: Ready waits for these)
    const others = l.members.filter((x) => x.id !== l.host_id);
    const readyN = others.filter((x) => x.ready).length;
    const me = lobbyMe();
    // (the head: the lobby's name and marks; its code, the games list a click away, the player staying in their lobby)
    const marks = `${l.locked ? `<span class="tag" title="Only players with its code can join">Locked</span>` : `<span class="tag accent" title="Listed in Custom games">Open</span>`}${l.auto ? `<span class="tag mag" title="Nobody is its host: the game starts when every start is taken and everyone is ready">Starts by itself</span>` : ""}${l.queue ? `<span class="tag mag">Ranked 1v1</span>` : ""}${resume ? `<span class="tag mag">Resumed</span>` : ""}${cheatsTag(l)}${starting ? `<span class="tag accent">Starting</span>` : ""}`;
    const right = `${codeBox(l.code, true)}${starting || l.queue ? "" : `<button class="btn ghost" id="mpBrowse" title="The games list; you stay in this lobby">${browseLabel()}</button>`}<button class="btn" id="onLeave">Leave lobby</button>`;
    const auto = l.auto && !starting ? l.auto : null;
    const note = `${l.auto ? "Starts by itself" : `Host ${chatName(hostName)}`} · ${esc(mapTitle(st.map))} · ${l.locked ? "only players with the code can join" : "listed in Custom games, and the code works too"}${l.version ? ` · Game ${esc(l.version)}` : ""}`;
    // (where the lobby stands, in words, beside the host's controls)
    const waitFor = auto ? l.members.filter((x) => !x.ready).map((x) => x.name) : [];
    const making = genState(st.map);  // (TODO 254)
    const autoState = !auto ? "" : !mine ? "You're watching. Take an open start to play."
      : missing.length ? missing[0] + (making === "make" && auto.ready_in != null ? " Your place is kept while the clock runs." : "")
      : auto.go_in != null ? "Everyone is ready. The game is about to start."
      : auto.ready_in != null ? (me.ready ? `Waiting for ${waitFor.join(", ")} to press Ready.` : "The game can begin: press Ready before the time runs out, or you lose your place.")
      : `${st.slots.filter(isArmy).length} of ${st.slots.filter((x) => x.kind !== "closed").length} starts taken. The game starts by itself when all of them are.`;
    const clock = auto && (auto.go_in != null || auto.ready_in != null) ? `<span class="auto-clock ${auto.go_in != null ? "go" : ""}" id="autoClock" data-no-i18n>${autoLeft()}</span>` : "";
    const nSit = st.slots.filter((x) => x.kind === "player" && x.user).length, votedStart = auto ? (auto.start || []).includes(o.me) : false;
    const startVote = auto && mine && nSit >= 2 && auto.go_in == null && st.slots.some((x) => x.kind === "open")
      ? `<button type="button" class="btn ${votedStart ? "primary" : ""}" id="lvoteStart" data-on="${votedStart ? 0 : 1}" aria-pressed="${votedStart}" title="Begin without waiting for the other starts: more than half of the players must vote for it">${votedStart ? "Voted to start now" : "Vote to start now"}</button><span class="faint" data-startvotes="${(auto.start || []).length}">${(auto.start || []).length} of ${auto.need_start} votes</span>` : "";
    // (TODO 307, server 0.9.9: only the lobbies whose map is made from its name say who votes for another one)
    const votedMap = !!auto && (auto.map || []).includes(o.me);
    const mapVote = auto && Array.isArray(auto.map) && mine && auto.go_in == null
      ? `<button type="button" class="btn ${votedMap ? "primary" : ""}" id="lvoteMap" data-on="${votedMap ? 0 : 1}" aria-pressed="${votedMap}" title="Another generated map in place of this one: more than half of the players must vote for it">${votedMap ? "Voted for a new map" : "Vote for a new map"}</button><span class="faint" data-mapvotes="${auto.map.length}">${auto.map.length} of ${auto.need_map} votes</span>` : "";
    const state = starting ? "The game is starting." : auto ? autoState : lobbyHost() ? (problems.length ? problems[0] : "Everyone is ready. Press Launch below.")
      : !mine ? "You're watching. Take an open start to play." : missing.length ? missing[0] : me.ready ? "You're ready. Waiting for the host to launch." : "Press Ready below when you're set.";
    const ok = starting || (auto ? !!mine && !missing.length && (me.ready || auto.ready_in == null) : lobbyHost() ? !problems.length : !!me.ready && !missing.length);
    // (launcher 0.18.0: a missing mod the vault has: one press, and its progress here while it comes)
    const vJob = S.modJob && S.modJob.running ? S.modJob : null, vMiss = !lobbyHost() && mine ? lobbyVaultMissing()[0] : null;
    // (0.18.4: a mod here in another version than the lobby's (a member's), or older than the vault's (the host's))
    const diffs = lobbyHost() ? [] : lobbyModDiffs();
    const vUpd = !vMiss && !starting ? (diffs.find((d) => d.vault) || {}).vault : null;
    const hUpd = lobbyHost() && !starting && !resume ? hostVaultNewer()[0] : null;
    const hOdd = lobbyHost() && !starting && !resume ? hostForeign() : null;  // (TODO 245)
    const vaultHere = vJob ? `<span class="vault-inline"><span class="vault-job-text">${esc(vaultJobText(vJob))}</span><span class="vault-bar" data-vaultbar="${esc(vJob.folder)}"><i style="width:${vaultPct(vJob)}%"></i></span><button type="button" class="btn ghost tiny" data-vaultcancel="1">Cancel</button></span>`
      : vMiss ? `<button type="button" class="btn primary tiny" data-vaultget="${esc(vMiss.folder)}" title="${esc(vMiss.name)}: ${esc(mbOf(vMiss.bytes))} to download">Get it from the vault</button>`
      : vUpd ? `<button type="button" class="btn primary tiny" data-vaultget="${esc(vUpd.folder)}" title="${esc(vUpd.name)} ${esc(vUpd.version)}: ${esc(mbOf(vUpd.bytes))} to download">Get it from the vault</button>`
      : hUpd ? `<span class="faint lobby-mod-old">The vault has “${esc(hUpd.v.name)}” version ${esc(modVer(hUpd.v.version))}; you have ${esc(hUpd.have)}.</span><button type="button" class="btn primary tiny" data-vaultget="${esc(hUpd.v.folder)}" title="${esc(mbOf(hUpd.v.bytes))} to download">Update</button>`
      : hOdd ? (hOdd.none ? `<span class="faint lobby-mod-odd">“${esc(hOdd.name)}” is not in the Mod Vault: only players who have the same version of it can join in.</span>`
        : `<span class="faint lobby-mod-odd">Your copy of “${esc(hOdd.name)}” is not the one in the Mod Vault: other players can't get yours.</span><button type="button" class="btn primary tiny" data-hostvault="${esc(hOdd.x.uid)}" title="It goes beside yours, which stays as it is">Use the vault's</button>`) : "";
    const hMap = lobbyHost() && !starting && !resume && !vaultHere ? hostMapOdd() : null;  // (TODO 253)
    const genAgain = making === "failed" && !starting ? `<button type="button" class="btn primary tiny" data-genagain="${esc(st.map)}">Try again</button>` : "";
    const mapOdd = genAgain ? genAgain : hMap ? `<span class="faint lobby-mod-odd">Your copy of this map is not the one in the Map Vault: other players can't get yours.</span><button type="button" class="btn primary tiny" data-hostmap="${esc(st.map)}" title="It goes beside yours, which stays as it is">Use the vault's</button>` : "";
    // (TODO 245: a line of its own under the bar: in the bar the sentence pushed the others out of the window)
    const softHere = starting ? "" : diffs.filter((d) => d.soft).map((d) => `<div class="faint lobby-mod-soft" style="flex-basis:100%; font-size:12.5px">${esc(d.text)}</div>`).join("");
    const modsN = (st.mods || []).length;
    const bar = `<div class="lobby-bar" id="lobbyBar">
        <div class="lobby-bar-do">${host && !starting ? `<span class="lobby-bar-lbl">Host</span><button type="button" class="btn ${S.lobbyMaps ? "primary" : ""}" id="lobbyMaps" aria-expanded="${!!S.lobbyMaps}">${S.lobbyMaps ? "Close the maps" : "Change map"}</button>${l.queue ? "" : balanceHtml()}${startsHtml(st)}` : ""}${startVote}${mapVote}
          <button type="button" class="btn ${host && !starting ? "" : "ghost"}" id="openMods" data-for="lobby" title="${host && !starting ? "The mods in this battle: you pick, every player needs them" : "The mods in this battle"}">Mods${modsN ? ` · ${modsN} on` : ""}</button>
          ${mine && !starting && !l.queue ? `<button type="button" class="btn ghost" id="lobserve" title="Watch the battle instead: your start opens">Watch instead</button>` : ""}</div>
        <div class="lobby-bar-state ${ok ? "ok" : "wait"}" id="lobbyState" role="status"><i class="led ${ok ? "ok" : "update"}" aria-hidden="true"></i><span>${esc(state)}</span>${clock}${gameServerHtml(l)}${oldLaunchersHtml(l)}${vaultHere}${mapOdd}${others.length ? `<span class="faint">${readyN} of ${others.length} ready</span>` : ""}</div>${softHere}
      </div>`;
    const chooser = host && !starting && S.lobbyMaps ? `<section class="panel lobby-maps" id="lobbyMapsPanel" aria-label="The map">${mapPickHtml("lobby", maps, st.map, "data-lmap")}</section>` : "";
    // (the armies by team, one row each, the team's average rating beside its name; the open and closed starts under them, or, in a
    // lobby whose starts have their teams, among them)
    const inTeam = (x) => isArmy(x) || (!!l.auto && x.kind === "open" && x.team > 0);
    const all = st.slots.map((x, i) => [x, i]);
    const armies = all.filter(([x]) => isArmy(x));
    const keys = [...new Set(all.filter(([x]) => inTeam(x)).map(([x]) => x.team || 0))].sort((a, b) => (a || 9) - (b || 9));
    const rows = (list) => `<div class="lr-list">${list.map(([x, i]) => lobbySlotCard(x, i, host, starting)).join("")}</div>`;
    const average = (list) => { const r = list.map(([x]) => lobbyMember(x.user)).filter((x) => x && x.rated); return r.length ? `<span class="faint" title="The team's average rating"> · ${r100(r.reduce((a, x) => a + x.rating, 0) / r.length)}</span>` : ""; };
    const cols = keys.map((k) => { const list = all.filter(([x]) => inTeam(x) && (x.team || 0) === k); return `<div class="lt-col" data-team="${k}"><div class="pt-head"${host && !starting && !l.auto ? ` data-ldropteam="${k}"` : ""}>${k ? "Team " + k : keys.length === 1 ? "Free for all" : "No team"}${k ? average(list) : ""}</div>${rows(list)}</div>`; }).join("");
    const open = all.filter(([x]) => !inTeam(x));
    const nextTeam = host && !starting && !l.auto ? [1, 2, 3, 4].find((k) => !keys.includes(k)) || 0 : 0;  // (a team nobody is on yet: shown while a row is dragged)
    // (TODO 392: an open start with a team stands under it: whoever sits down there is on that team)
    const openTeam = ([x]) => (x.kind === "open" ? x.team || 0 : 0);
    const openHtml = [...new Set(open.map(openTeam))].sort((a, b) => (a || 9) - (b || 9)).map((k) => `<div class="lt-open" data-openteam="${k}"><div class="pt-head">${k ? "Open starts · Team " + k : "Open starts"}</div>${rows(open.filter((e) => openTeam(e) === k))}</div>`).join("");
    const watchRow = (x) => `<div class="lr watch"><div class="lr-main"><span class="ls-name"><span class="ls-who">${flagOf(x)}${cnWrap(chatName(x.name), memberColor(x.id))}</span></span>${memberNeeds(x).slice(0, 1).map((n) => `<span class="need-chip ${n.kind}" title="${esc(n.tip)}"><i aria-hidden="true"></i>${esc(n.text)}</span>`).join("")}${lobbyHost() && x.id !== l.host_id && !starting ? `<button class="btn ghost tiny" data-lkick="${x.id}" title="Send ${esc(x.name)} away">Remove</button>` : ""}<i class="lr-lamp ${x.id === l.host_id ? "host" : x.ready ? "on" : "off"}" role="img" aria-label="${x.id === l.host_id ? "Host" : x.ready ? "Ready" : "Not ready"}" title="${x.id === l.host_id ? "Host" : x.ready ? "Ready" : "Not ready"}"></i></div></div>`;
    const watching = watchers.map(lobbyMember).filter(Boolean);
    const armiesPanel = `<section class="panel lobby-armies" aria-label="Armies"><div class="panel-head"><span class="panel-title">Players</span><span class="row" style="gap:12px">${nextTeam ? `<span class="lt-new" data-ldropteam="${nextTeam}">Drop here: Team ${nextTeam}</span>` : ""}<span class="faint" style="font-size:12px">${armies.length} of ${st.slots.length} starts</span></span></div>
        <div class="panel-body"><div class="lobby-teams">${cols}</div>${openHtml}
          ${watching.length ? `<div class="lt-open"><div class="pt-head">Watching</div><div class="lr-list">${watching.map(watchRow).join("")}</div></div>` : ""}${m28Note(st.slots, true)}</div></section>`;
    // (the chat, under the players and as wide: TODO 287)
    const chatPanel = lobbyChatPanel(o, l, watchers);
    // (U2, 2026-12-11: the preview's large window, and its resource icons shown or hidden)
    const mapTools = m && m.preview ? `<div class="map-tools"><button type="button" class="btn ghost tiny" data-lbig="1" title="The map's preview large, with its starts">Large preview</button>${m.mass || m.hydro ? `<button type="button" class="btn ghost tiny" data-lres="1" aria-pressed="${!!S.showRes}" title="Mass points and hydrocarbon vents on the preview">${S.showRes ? "Hide resources" : "Show resources"}</button>` : ""}</div>` : "";
    // (U1, 2026-12-11: the host paints teams: a team picked here, then a click on each army's marker on the map puts it there)
    const paintBar = host && !starting && m && m.preview ? `<div class="paint-bar" role="group" aria-label="Paint teams"><span class="lobby-bar-lbl">Paint teams</span>${[[null, "Off"], [0, "FFA"], [1, "1"], [2, "2"], [3, "3"], [4, "4"]].map(([k, t]) => `<button type="button" class="btn tiny ${S.paint === k ? "primary" : "ghost"}" data-lpaint="${k === null ? "off" : k}" aria-pressed="${S.paint === k}" title="${k === null ? "Clicking a marker takes an open start" : k === 0 ? "Clicking an army's marker puts it on no team" : "Clicking an army's marker puts it on team " + k}">${t}</button>`).join("")}</div>` : "";
    // (U3, 2026-12-11: the game quality with Fixed starts and two teams, F-ui-125; or what the launch will draw)
    const quality = resume ? null : lobbyQuality(st);
    const ffaOnly = !resume && LobbyTeams.drawn(options.TeamSpawn) && !drawnNow(options.TeamSpawn, st.slots);
    const drawNote = resume ? "" : [drawnNow(options.TeamSpawn, st.slots) ? "The start positions are drawn when the host launches." : "",
      ffaOnly ? "Every army is on its own team, so there is nothing to balance: the starts stay as shown here." : "",
      options.LobbyRandomMap && options.LobbyRandomMap !== "off" ? "The map is drawn when the host launches." : "",
      st.slots.some(isLoud) ? `AI: LOUD runs on every player's PC; a game with an AI is never rated. On a map without AI path markers the game makes them when it starts; a start less than ${loudEdge()} units from the map's edge gets the Reforged AI (Advanced) instead.` : ""].filter(Boolean).map((t) => `<span>${t}</span>`).join(" ");
    // (TODO 226: which starts those are on this map, to everyone in the lobby, before the start)
    const loudLine = resume ? "" : loudEdgeLine(options, st.slots, st.map);
    // (the map with its starts: an open one taken with a click)
    const gf = m ? null : genFacts(st.map);
    const mapPanel = `<section class="panel lobby-map" aria-label="The map">${m && m.preview ? `<div class="map-spots lobby-spots"><img src="${esc(preview(m))}" alt=""${picAttrs(m)}>${resourceMarks(m, st)}${lobbySpots(m, st, starting)}</div>` : dieCls(st.map, m) ? `<div class="pane-map noimg gen-die"></div>` : `<div class="pane-map noimg"><span data-no-i18n>${esc(mapTitle(st.map))}</span></div>`}
        <div class="pane-body"><h2 class="pane-title" data-no-i18n title="${esc(m ? m.description : "")}">${esc(mapTitle(st.map))}</h2>
          <div class="pane-sub">${m || gf ? `${(m || gf).km} km · ${(m || gf).players} starts` : ""}</div>
          ${quality != null ? `<div class="lobby-quality" data-quality="${(quality * 100).toFixed(2)}" title="The chance of a draw between the two teams as the ratings see them: the higher, the more even the game"><span>Game quality</span> <b data-no-i18n>${(quality * 100).toFixed(2)}%</b></div>` : ""}
          ${drawNote ? `<div class="faint lobby-draw-note" data-drawnote="1">${drawNote}</div>` : ""}
          ${loudLine ? `<div class="spectate-note loud-ai-fallback" data-loud-fallback="1">${esc(loudLine)}</div>` : ""}
          ${m && !host && mapDiffers() ? `<div class="lobby-desc" id="lobbyMapDiffers"><b style="color:var(--warn)">${esc(mapDiffersText())}</b></div>` : m ? `<div class="lobby-desc of-map" data-no-i18n>${esc(m.description)}</div>` : gf ? `<div class="lobby-desc"><b${making === "failed" ? ` style="color:var(--warn)"` : ""}>${esc(genMissingText(st.map))}</b><br><span>Every player's launcher makes the same map from its name.</span></div>` : `<div class="lobby-desc"><b style="color:var(--warn)">You don't have this map.</b> ${inSharedOff("maps", st.map) ? OFF_MAP : "It is fetched from the host's launcher when it can be; or put it in Reforged's maps folder (Maps, Open maps folder), then Look for new maps."}</div>`}
          ${mapTools}
          ${paintBar}
          <div class="spot-hint${host && !starting && S.paint != null ? " now" : ""}">${host && !starting && S.paint != null ? "Click an army's marker to put it on the team you painted." : host && !starting ? "Numbers are teams. Click an open start to take it; drag an army onto another start to swap them (or click one, then the other); right-click a start to close or open it." : "Numbers are teams. Click an open start to take it."}</div></div></section>${bigMapHtml(m, st, starting)}`;
    // (the options and mods as a list: the host's as choices, the others' as words; a changed one marked)
    const optRows = optRowsHtml(options, st.slots, host && !starting ? "data-lopt" : "", l);
    const rc = window.UnitMgr.vanilla(window.UnitMgr.keys(options.RestrictedCategories)).read;
    const restrict = host && !starting ? restrictHtml(options.RestrictedCategories, true, options.ReforgedMode)
      : !isVanilla(options.ReforgedMode) ? restrictHtml(options.RestrictedCategories, false, options.ReforgedMode)
      : `<div class="opt-group">Unit restrictions</div><div class="lo-row ${rc.length ? "changed" : ""}"${rc.length ? ` title="Standard: no restrictions" data-changed="1"` : ""}><span class="lo-v lo-wide">${rc.length ? `<i class="lo-dot" aria-hidden="true"></i>` : ""}${rc.length ? restrictLabelsHtml(rc) : "None: every unit can be built"}</span></div>`;
    const modList = (st.mods || []).map((x) => {
      const d = diffs.find((y) => y.uid === x.uid), want = lobbyModVer(x);
      const mineTag = !S.mods.some((y) => y.uid === x.uid) ? ` <span class="tag soon">You don't have it</span>`
        : d ? ` <span class="tag soon" title="${esc(d.text)}">${d.content ? "Your copy differs" : `You have version ${esc(d.have || "?")}`}</span>${d.vault && !starting ? ` <button type="button" class="btn primary tiny" data-vaultget="${esc(d.vault.folder)}" ${vJob ? "disabled" : ""}>Get it</button>` : ""}` : "";
      return `<div class="pane-mod" data-lobbymod="${esc(x.uid)}"><b data-no-i18n>${esc(lobbyModName(x))}</b>${want ? ` <span class="faint">v${esc(want)}</span>` : ""}${mineTag}</div>`;
    }).join("");
    // (lobby8: the rules at a glance: only what differs from the standard, the unit restrictions and the mods; "All settings" opens the
    // full list below it (the host's choices are there). The host sees it open until they choose otherwise.)
    const allOn = !!lobbyAllOpts();  // (0.23.13: closed until the player opens it, the host's too: the page stays as the draft has it)
    const glance = optList(options.ReforgedMode).filter((x) => lobbyHas(x, l) && optShown(x, options, st.slots) && String(options[x.key]) !== String(x.def)).map((x) => {
      const v = String(options[x.key]);
      const text = x.key === "CheatsEnabled" ? "On, not rated" : (optValues(x, options.ReforgedMode, true).find(([k]) => k === v) || x.values.find(([k]) => k === v) || [v, v])[1];
      const stdText = (x.values.find(([k]) => k === String(x.def)) || [x.def, x.def])[1];
      return `<div class="rg-row" data-rg="${esc(x.key)}" title="${esc("Standard: " + stdText)}"><span class="rg-k">${esc(x.label)}</span><span class="rg-v">${esc(text)}</span></div>`;
    });
    if (rc.length) glance.push(`<div class="rg-row" data-rg="restrict"><span class="rg-k">Unit restrictions</span><span class="rg-v">${restrictLabelsHtml(rc)}</span></div>`);
    if (modsN) glance.push(`<div class="rg-row" data-rg="mods"><span class="rg-k">Mods</span><span class="rg-v" data-no-i18n>${(st.mods || []).map((x) => esc(lobbyModName(x))).join(", ")}</span></div>`);
    const rulesPanel = `<section class="panel lobby-rules" id="lobbyRules" aria-label="Rules at a glance"><div class="panel-head"><span class="panel-title">Rules at a glance</span></div>
        <div class="panel-body">${glance.length ? `<div class="rg-list">${glance.join("")}</div>` : `<p class="faint pane-p">The standard rules: nothing is changed.</p>`}${glance.length ? `<p class="faint rg-note">Only what differs from the standard is listed.</p>` : ""}
          <div class="rg-all"><button type="button" class="btn tiny ${allOn ? "primary" : "ghost"}" id="lobbyAllOpts" aria-pressed="${allOn}" title="${allOn ? "Hide the full list of settings" : "Every setting of this game"}">${host && !starting ? "Change the settings" : "All settings"}</button></div></div></section>`;
    const optsPanel = `<section class="panel lobby-opts" aria-label="Options and mods"><div class="panel-head"><span class="panel-title">Options</span><span class="faint" style="font-size:12px">${host && !starting ? "Yours to set, as the host" : "Set by the host"}</span></div>
        <div class="panel-body"><div class="lo-list">${optRows}</div>${restrict}
          <div class="opt-group">Mods</div>${modList || `<p class="faint pane-p">None: the game as it is.</p>`}</div></section>`;
    const notes = `${lobbyCheats(l).on ? `<div class="mp-banner warn" id="lobbyCheats"><b>Cheats are on in this game.</b><span>Every player in it can use the game's cheat tools: make units (Alt+F2), teleport them, take resources. It is not rated.</span></div>` : ""}${resume ? `<div class="mp-banner"><b>Resuming a saved game: <span data-no-i18n>${esc(resume.name || "")}</span></b><span>${resume.saved ? `Saved ${esc(new Date(resume.saved * 1000).toLocaleString(loc(), { dateStyle: "medium", timeStyle: "short" }))}` : ""}${resume.saved_by ? ` by ${esc(resume.saved_by)}` : ""}. Each player takes their seat back; anyone may take an empty one. Every player's game catches up from the save first${l.save_ready ? "" : " (the save is still going to the server)"}.</span></div>` : ""}
      ${o.notice ? calledOff(o.notice) : ""}
      ${starting ? `<div class="panel lobby-starting"><div class="panel-head"><span class="panel-title">The game</span><span class="tag accent">Starting</span></div>
        <div class="panel-body"><ul class="online-lines">${lines.map((t) => `<li>${esc(t)}</li>`).join("") || `<li class="faint">Starting…</li>`}</ul></div></div>` : ""}`;
    return `${pageHead(l.name || "Online game", note, right, marks, !!l.name)}${notes}${window.CVault ? CVault.lobbyNotice() : ""}${bar}
      <div class="lobby l9${chooser ? " choosing" : ""}">${chooser}<div class="l9-main">${armiesPanel}${chatPanel}</div><div class="l9-side">${mapPanel}${mapOptionsHtml(m, "lobby", Object.assign({}, st.options || {}), host && !starting)}${rulesPanel}${allOn ? optsPanel : ""}${starting || l.queue ? "" : `<section class="panel lobby-games" id="lobbyGames" aria-label="Other games">${lobbyGamesHtml()}</section>`}</div></div>`;
  }
  // (0.23.13) The clock of a lobby that starts by itself (server 0.9.3, "auto": { ready_in, go_in }): the server tells the seconds left
  // with each change, this PC counts them down; and a player whose window is behind another is called when the time to press Ready begins
  function autoSync() {
    const l = S.online && S.online.lobby, a = l && !l.starting ? l.auto : null;
    const key = a ? [l.id, l.seq, a.go_in, a.ready_in].join("|") : "";
    if (key === (S.autoKey || "")) return;
    const phase = a ? (a.go_in != null ? "go" : a.ready_in != null ? "ready" : "") : "";
    if (phase === "ready" && S.autoPhase !== "ready" && lobbyMe().id && !lobbyMe().ready && genState(l.setup.map) !== "make") notify("Reforged", tr("Your game can begin: press Ready"));  // (a map being made: called when it is there, genFromName)
    S.autoKey = key;
    S.autoPhase = phase;
    S.autoEnd = phase ? Date.now() + 1000 * (phase === "go" ? a.go_in : a.ready_in) : 0;
  }
  const autoLeft = () => { const s = Math.max(0, Math.ceil(((S.autoEnd || 0) - Date.now()) / 1000)); return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`; };
  setInterval(() => { const e = document.getElementById("autoClock"); if (e) { const t = autoLeft(); if (e.textContent !== t) e.textContent = t; } }, 250);
  // (lobby6, PR-109) The games list inside the lobby's page, so a host or a guest sees the open games, and the battles to
  // watch, without leaving their lobby: a short list kept fresh while it is on the page (refreshOnline asks the server every
  // 3 s), a game's row opening the full list on it (Browse games), a battle's Watch live as on the list's cards. It is drawn
  // on its own, so the lobby page is not drawn again for each change of the games.
  const LG_ROWS = 6;
  // (the other games the list holds, for the Browse games button's count: null before the list has come)
  const otherGamesN = () => (S.onlineLobbies ? S.onlineLobbies.filter((g) => !ownLobby(g)).length + liveOnly().length : null);
  const browseLabel = () => { const n = otherGamesN(); return `Browse games${n ? `<span class="mp-count" data-bcount="${n}">${n}</span>` : ""}`; };
  function lobbyGamesHtml() {
    const open = S.lobbyGames !== false, all = S.onlineLobbies;
    const friendly = (g) => (g.friend || friendsIn(g).length ? 1 : 0);
    const games = (all || []).filter((g) => !ownLobby(g)).sort((a, b) => friendly(b) - friendly(a) || (b.armies != null ? b.armies : b.players) - (a.armies != null ? a.armies : a.players) || b.id - a.id);
    const extra = liveOnly();
    const n = games.length + extra.length;
    const canWatch = buildNo() >= 35;
    const row = (g) => {
      const m = gameMap(g), d = seatDots(g), lv = g.in_game ? liveOf(g) : null;
      const watch = lv ? (canWatch && lv.watchable ? `<button type="button" class="btn primary tiny" id="lgw-${esc(lv.game)}" data-live="${esc(lv.game)}">Watch live</button>` : `<span class="faint lg-wait">${canWatch ? "Watchable in a few minutes" : ""}</span>`) : "";
      return `<div class="lg-row ${g.in_game ? "playing" : ""} ${g.auto ? "auto" : ""}" data-lgrow="${g.id}"><button type="button" class="lg-main" id="lgo-${g.id}" data-lgopen="${g.id}" title="Its details, in the games list">
          <span class="lg-title" data-no-i18n>${esc(g.name)}</span><span class="lg-sub"><span data-no-i18n>${esc(mapTitle(g.map))}</span>${g.auto ? "" : ` · ${nameIn(g.host, true)}`}</span>
          <span class="gc-tags">${gameTags(g)}</span><span class="lg-seats" title="${esc(d.title)}">${esc(d.text)}</span></button>${watch}</div>`;
    };
    const live = (x) => {
      const m = mapByFolder(x.map);
      return `<div class="lg-row playing live" data-lgrow="live"><div class="lg-main static"><span class="lg-title" data-no-i18n>${esc(x.name)}</span><span class="lg-sub"><span data-no-i18n>${esc(mapTitle(x.map))}</span> · ${namesIn(x.players, true)}</span>
          <span class="gc-tags"><span class="tag accent">Live</span></span><span class="lg-seats">${Math.max(1, Math.round(x.seconds / 60))} min</span></div>
        ${!canWatch ? "" : x.watchable ? `<button type="button" class="btn primary tiny" id="lgw-${esc(x.game)}" data-live="${esc(x.game)}">Watch live</button>` : `<span class="faint lg-wait">Watchable in a few minutes</span>`}</div>`;
    };
    const shown = games.slice(0, LG_ROWS), shownLive = extra.slice(0, Math.max(0, LG_ROWS - shown.length));
    const rest = n - shown.length - shownLive.length;
    let body;
    if (!open) body = "";
    else if (!all) body = S.lobbiesError ? `<div class="mp-empty" data-mpstate="unreachable"><p class="muted">The game server can't be reached</p></div>` : `<div class="mp-empty" data-mpstate="loading"><span class="mp-spin" aria-hidden="true"></span> Looking for games…</div>`;
    else if (!n) body = `<div class="mp-empty" data-mpstate="empty"><p class="muted">No other open game right now.</p></div>`;
    else body = `<div class="lg-list">${shown.map(row).join("")}${shownLive.map(live).join("")}</div>${rest > 0 ? `<p class="faint lg-more">${rest} more in Browse games.</p>` : ""}`;
    return `<div class="panel-head"><span class="panel-title">Other games</span><span class="row" style="gap:8px">${all ? `<span class="tag" data-lgcount="${n}">${n}</span>` : ""}<button type="button" class="btn ghost tiny" id="lgBrowse" data-lgbrowse="1" title="The games list; you stay in this lobby">Browse games</button><button type="button" class="btn ghost tiny" id="lgToggle" aria-expanded="${open}">${open ? "Hide" : "Show"}</button></span></div>${open ? `<div class="panel-body" id="lgBody">${body}</div>` : ""}`;
  }
  function drawLobbyGames() {
    if (Press.hold(drawLobbyGames)) return;
    if (!(S.view === "multiplayer" && inLobby() && !S.mpBrowse)) return;
    putHtml($("#lobbyGames"), lobbyGamesHtml(), true);
    const b = $("#mpBrowse"), h = browseLabel();
    if (b && b._lbl !== h) { b.innerHTML = h; b._lbl = h; }
  }
  // (a game's row: the games list with that game picked, the lobby kept)
  function lobbyBrowse(id) {
    S.mpBrowse = true;
    if (id != null) { S.mpSel = id; if (S.mp.tab !== "custom") { S.mp.tab = "custom"; mpSave(); } }
    render();
    if (S.mpSel != null) loadMpView(S.mpSel);
    return refreshOnline(true);
  }
  // A start's faction as a badge (its logo in the faction's colour), where it can't be changed
  function facBadge(id) {
    const f = D.factions.find((y) => y.id === id) || D.factions.find((y) => y.id === 0) || D.factions[0];
    const logo = f.key === "random" ? (Object.keys(S.logos).length ? RANDOM_LOGO : "") : S.logos[f.key];
    return `<span class="pt-fac" style="--fc:${f.color}" title="${esc(f.name)}">${logo ? `<i class="fac-logo" style="--logo:url('${logo}')"></i>` : esc(f.name[0])}</span>`;
  }
  // (0.23.13) A start is one row: its number, colour, faction, who is in it and a lamp
  // (Ready or not); a row's "..." opens what the viewer may change of it under the row (S.lrOpen; their own is open until closed).
  // A start's row: its colour, faction, who is in it, their rating and Ready or not; what the viewer may change of it is a
  // control (the host: who sits there, an AI's faction, every army's team; a player: their own faction, team and colour)
  function lobbySlotCard(x, i, host, starting) {
    const o = S.online, l = o.lobby;
    const resume = !!l.setup.resume;  // (a saved game resumed: its armies fixed, only who sits where; task F)
    const own = x.kind === "player" && x.user === o.me;
    const army = isArmy(x);
    const mem = lobbyMember(x.user);
    const sitter = (mem || {}).name;
    const who = resume && x.kind === "player"
      ? (x.seat_name || "Player") + (x.user ? (x.user !== x.seat_of ? ` · played by ${sitter || "?"}` : "") + (own ? " (you)" : "") : " · empty seat")
      : x.kind === "player" ? (sitter || "Player") + (own ? " (you)" : "") : x.kind === "ai" ? aiName(nowAI(x.ai)) : x.kind === "closed" ? "Closed" : "Open";
    const mode = (l.setup.options || {}).ReforgedMode;
    const aiGroups = [...new Set(aiList(mode, true).map((a) => a.group))];
    const free = resume ? x.kind === "player" && !x.user : x.kind === "open";
    const sit = free && !starting ? `<button class="btn ghost tiny" data-ltake="${x.spot}">Sit here</button>` : "";
    if (resume) host = false;  // (nothing of a resumed game's armies is the host's to change)
    const ncol = army ? D.colors[(x.color || 1) - 1] || "" : "";  // (PR-106: the name in the colour chosen)
    // (0.23.14: an AI's short name on the rows, which stand two beside each other: its group's heading in the list says the rest)
    const aiShort = (n) => n.replace(/^(Reforged|Classic) AI: /, "$1: ").replace(/^Classic AIx: (.*) \(cheating\)$/, "AIx: $1");
    const pick = host && !starting ? `<select class="${cnCls(ncol)}"${cnSty(ncol)} data-lslot="${i}" data-lfield="who" title="${esc(who)}" aria-label="Start ${x.spot}: who plays">
        ${x.kind === "player" ? `<option value="keep" selected>${esc(who)}</option>` : ""}
        ${aiGroups.map((g) => `<optgroup label="${esc(g)}">${aiList(mode, true).filter((a) => a.group === g).map((a) => `<option value="ai:${a.key}" ${x.kind === "ai" && nowAI(x.ai) === a.key ? "selected" : ""}>${esc(aiShort(a.name))}</option>`).join("")}</optgroup>`).join("")}
        <option value="open" ${x.kind === "open" ? "selected" : ""}>${x.kind === "player" ? "Open (they watch)" : "Open"}</option>
        <option value="closed" ${x.kind === "closed" ? "selected" : ""}>Closed</option>
        ${army ? `<optgroup label="Move to start">${l.setup.slots.map((y, j) => (j === i ? "" : `<option value="move:${y.spot}">Move to start ${y.spot}${isArmy(y) ? " (swap)" : ""}</option>`)).join("")}</optgroup>` : ""}</select>` : "";
    // (0.23.14) an AI's row is its own choice of AI: no "..." needed to change it
    const picked = pick && (!army || x.kind === "ai");
    const name = picked ? pick : `<span class="ls-who ${army ? "" : "faint"} ${x.kind === "ai" ? "ai" : ""}" title="${esc(who)}">${x.kind === "player" && x.user ? flagOf(mem) : ""}${cnWrap(x.kind === "player" && x.user && !own && sitter ? chatName(sitter) : esc(who), ncol)}</span>`;
    const canFaction = !starting && !resume && (own || (host && x.kind === "ai"));
    const canTeam = !starting && !resume && !l.auto && (own || (host && army));
    const colour = army ? (canFaction ? `<button class="swatch" data-lslot="${i}" data-lswatch="1" style="background:${D.colors[(x.color || 1) - 1]}" title="Colour: pick another" aria-label="Start ${x.spot}'s colour"></button>`
      : `<span class="swatch still" style="background:${D.colors[(x.color || 1) - 1]}" title="Colour ${x.color}"></span>`) : `<span class="swatch none" aria-hidden="true"></span>`;
    const rating = x.kind === "player" && x.user ? rateHtml(mem) : x.kind === "ai" && !/\bAI\b/.test(who) ? `<span class="tag" title="A computer player">AI</span>` : "";
    // (the lamp: Ready, not yet, or the host; its word is its tooltip and its name for a screen reader)
    const lamp = (cls, t, tip) => `<i class="lr-lamp ${cls}" role="img" aria-label="${esc(t)}" title="${esc(tip || t)}" data-lamp="${cls}"></i>`;
    const state = x.kind === "player" && !x.user ? `<span class="tag soon" title="An AI plays it unless someone sits here">AI</span>`
      : x.kind === "player" ? (x.user === l.host_id ? lamp("host", "Host", "The host launches the game") : (mem || {}).ready ? lamp("on", "Ready") : lamp("off", "Not ready")) : "";
    // (lobby8: the factions as a small triangle, two over three; read-only, the one chosen as a badge)
    const facs = canFaction ? `<div class="fac-tri" role="group" aria-label="Start ${x.spot}'s faction">${facButtons(x.faction, (f) => `data-lslot="${i}" data-lfaction="${f.id}"`)}</div>` : "";
    const team = canTeam ? `<select class="lr-team" data-lslot="${i}" data-lfield="team" title="Team (– is none)" aria-label="Start ${x.spot}'s team">${["–", "1", "2", "3", "4"].map((t, k) => `<option value="${k}" ${x.team === k ? "selected" : ""} data-no-i18n>${t}</option>`).join("")}</select>` : "";
    const here = mem && x.kind === "player" && x.user;
    // (a slow way to the relay is said on the row, a usual one under it)
    // (0.23.14, server 0.9.4: the trip counted is to the relay the game goes over. Another player's row says the ping between that
    // player and this one, as the game will show it: both trips together; one's own row, one's own trip)
    const mine = lobbyMember(o.me);
    const pair = here && l.relay && !own && mem.ping != null && mine && mine.ping != null ? mem.ping + mine.ping : null;
    const ms = pair != null ? pair : here ? mem.ping : null;
    const msTip = pair != null ? "The ping between you and this player in the game" : l.relay ? "Your trip to the relay the game goes over" : "Trips to the server's relay";
    const slow = ms != null && ms >= (pair != null ? 300 : 180) ? `<span class="lr-slow" title="${msTip}">${ms} ms</span>` : "";
    const facts = here ? `<div class="lr-facts">${rating}${ms != null ? `<span class="faint" title="${msTip}">${ms} ms</span>` : ""}${mem.cpu != null ? `<span class="faint" title="This PC's speed: a score its launcher measures (higher is faster)">CPU ${mem.cpu}</span>` : ""}</div>` : "";
    // (lobby8: what this player's PC lacks, from their launcher: chips with the reason as their tooltip)
    const needs = mem && x.kind === "player" && x.user ? memberNeeds(mem) : [];
    const chips = needs.length ? `<div class="ls-need">${needs.map((n) => `<span class="need-chip ${n.kind}" title="${esc(n.tip)}"><i aria-hidden="true"></i>${esc(n.text)}</span>`).join("")}${needs.some((n) => n.kind === "map" || n.kind === "mod") && ["vault", "host"].includes((mem.need || {}).how) ? `<span class="faint need-how">${(mem.need || {}).how === "vault" ? "Getting it from the vault" : "Getting it from the host"}</span>${(mem.need || {}).pct != null ? `<b class="need-pct" data-no-i18n>${(mem.need || {}).pct}%</b>` : ""}` : ""}</div>` : "";
    const kick = host && !starting && !resume && here && x.user !== l.host_id ? `<div class="lr-kick"><input type="text" id="kickReason" maxlength="120" placeholder="Reason (they are told)" value="${esc(S.kickReason || "")}" aria-label="Reason for removing someone"><button class="btn ghost tiny ls-kick" data-lkick="${x.user}" title="Send ${esc(sitter || "this player")} away, with the reason beside it (if any)">Remove</button></div>` : "";
    // (a lobby that starts by itself: its players vote one of them out; the votes there are, said on the row)
    const auto = l.auto && !starting && here && !own && l.members.length >= 3 ? l.auto : null;
    const outs = auto ? ((auto.out || []).find((v) => v.user === x.user) || {}).votes || [] : [];
    const voted = outs.includes(o.me);
    const vote = auto ? `<button type="button" class="btn tiny ${voted ? "primary" : "ghost"}" data-lvote="${x.user}" data-on="${voted ? 0 : 1}" aria-pressed="${voted}" title="More than half of the other players must vote for it">${voted ? "Take the vote back" : "Vote to remove"}</button>` : "";
    const outChip = outs.length ? `<span class="need-chip build" data-outs="${outs.length}"><i aria-hidden="true"></i>${outs.length} of ${auto.need_out} votes to remove</span>` : "";
    // (TODO 226: an AI: LOUD the game will replace here is said on its row)
    const loudAt = resume || !isLoud(x) ? null : loudEdges(l.setup.options || {}, l.setup.slots, l.setup.map);
    const loudChip = loudAt && !loudAt.drawn && loudAt.spots.includes(x.spot) ? `<div class="ls-need"><span class="need-chip" data-loud-slot-note="edge" title="${esc(loudSlotWords())}"><i aria-hidden="true"></i>Reforged AI (Advanced) plays here</span></div>` : "";
    const edit = kick + (army && pick && !picked && !own ? `<label class="lr-pick"><span class="faint">Who plays</span>${pick}</label>` : "") + (facs || "") + facts + vote;
    const can = !!(pick && army && !picked && !own) || !!facs || !!facts || !!vote;
    // (0.23.14, a player: "quite inconvenient to close or move bots/players") what the host does most is on the row itself: its team, taking
    // it out, closing or filling an open start; and the row is dragged onto another one, or onto a team's name (lobbyDrop)
    const does = host && !starting;
    const set = (kind, cls, text, tip) => `<button type="button" class="${cls}" data-lset="${i}" data-kind="${kind}" title="${esc(tip)}" aria-label="Start ${x.spot}: ${esc(tip)}">${text}</button>`;
    const quick = !does ? "" : x.kind === "ai" ? set("open", "lr-x", "×", "Take this AI out: the start opens")
      : x.kind === "open" ? set("ai", "btn ghost tiny", "Add AI", "An AI sits here; which one is chosen on its row") + set("closed", "lr-x", "×", "Close this start: nobody can sit here")
      : x.kind === "closed" ? set("open", "btn ghost tiny", "Open it", "Open this start again")
      : kick ? `<button type="button" class="lr-x" data-lkickask="${i}" title="Send this player away" aria-label="Start ${x.spot}: send this player away">×</button>` : "";
    const grab = does && army;
    const badge = !army ? "" : facs ? `<button type="button" class="lr-fac" data-lropen="${i}" aria-expanded="${S.lrOpen === undefined ? own && !starting : S.lrOpen === i}" title="Pick the faction" aria-label="Start ${x.spot}: pick the faction">${facBadge(x.faction)}</button>` : facBadge(x.faction);
    const rated = x.kind === "player" && x.user ? (mem && mem.rated ? `<b class="lr-rate" title="Rating, rounded to 100: ${mem.rated} rated game${mem.rated === 1 ? "" : "s"}">${r100(mem.rating)}</b>` : "") : x.kind === "ai" && !picked ? rating : "";
    const trip = !slow && ms != null ? `<span class="lr-ms faint" title="${msTip}">${ms} ms</span>` : "";
    const openRow = can && (S.lrOpen === undefined ? own && !starting : S.lrOpen === i);
    const pc = army ? D.colors[(x.color || 1) - 1] || "" : "";
    return `<div class="lr ${own ? "you" : ""} ${army ? "" : "open"} ${openRow ? "shown" : ""}" data-lrow="${i}"${grab ? ` data-lgrab="${i}"` : ""}${pc ? ` style="--pc:${pc}"` : ""}>
        <div class="lr-main"${grab ? ` title="Drag it onto another row to change places, or onto a team's name"` : ""}>${does ? `<i class="lr-grip${grab ? "" : " none"}" aria-hidden="true"></i>` : ""}${does ? `<button type="button" class="ls-spot ls-swap ${S.swapFrom === i ? "on" : ""}" data-lswap="${i}" title="${S.swapFrom === i ? "Press another start's number to swap with it" : "Swap with another start: press this number, then the other's"}" aria-label="Start ${x.spot}: swap">${x.spot}</button>` : `<span class="ls-spot" title="Start ${x.spot}">${x.spot}</span>`}${colour}${badge}<span class="ls-name">${name}</span>${rated}${trip}${slow}${team}${sit}${state}${quick}${can ? `<button type="button" class="lr-more${does && !own ? " extra" : ""}" id="lrm-${i}" data-lropen="${i}" aria-expanded="${openRow}" title="${openRow ? "Close" : own ? "Your faction, colour and team" : "More about this start"}" aria-label="Start ${x.spot}: more">${openRow ? "–" : "⋯"}</button>` : does && !army ? "" : `<span class="lr-more" aria-hidden="true"></span>`}</div>
        ${outChip ? `<div class="ls-need">${outChip}</div>` : ""}${loudChip}${chips}${openRow ? `<div class="lr-edit">${edit}</div>` : ""}</div>`;
  }
  // The starts on the map's preview, as the Skirmish page shows them; an open one taken with a click
  // (U2, 2026-12-11) The map's mass points and hydrocarbon vents as small icons under the start markers (the catalog's "x,z x,z" lists)
  // (72, 2026-12-26: with "Mass points of empty starts" Removed the lobby's picture leaves out what the game will leave out: a point
  // whose nearest start nobody plays, mass within 30 and a hydrocarbon within 60; the game's rule is the hook package mapsettings)
  function resourceMarks(m, st) {
    if (!m.size || !S.showRes || !(m.mass || m.hydro)) return "";
    const starts = st && (st.options || {}).ReforgedEmptyStarts === "none" && (st.options || {}).ReforgedMode !== "vanilla"
      ? (m.spots || []).map((p, k) => ({ x: p.x, z: p.z, played: ["player", "ai"].includes((st.slots[k] || {}).kind) })).filter((p) => p.x !== undefined) : [];
    const gone = (x, z, near) => {
      let best = Infinity, played = true;
      starts.forEach((s) => { const d = (x - s.x) ** 2 + (z - s.z) ** 2; if (d < best || (d === best && s.played)) { best = d; played = s.played; } });
      return !played && best <= near * near;
    };
    const dots = (list, cls) => (list || "").split(" ").filter(Boolean).map((p) => {
      const [x, z] = p.split(",").map(Number);
      if (starts.length && gone(x, z, cls === "mass" ? 30 : 60)) return "";
      const at = markAt(m, x, z, true);
      return at.inside ? `<i class="res ${cls}" style="left:${at.left.toFixed(2)}%; top:${at.top.toFixed(2)}%" aria-hidden="true"></i>` : "";
    }).join("");
    return dots(m.mass, "mass") + dots(m.hydro, "hydro");
  }
  function lobbySpots(m, st, starting) {
    if (!m.spots || !m.size) return "";
    // (U3, 2026-12-11: starts drawn at launch and not revealed: once drawn, while the game starts, the map shows only the
    // player's own; the others are found by scouting)
    const spawn = (st.options || {}).TeamSpawn;
    const hidden = starting && drawnNow(spawn, st.slots) && !LobbyTeams.revealed(spawn);
    return m.spots.map((p, k) => {
      const x0 = st.slots[k];
      if (p.x === undefined || !x0) return "";
      const { left, top } = markAt(m, p.x, p.z);
      const you = x0.kind === "player" && x0.user === S.online.me;
      const x = hidden && !you && x0.kind !== "closed" ? { kind: "open", spot: x0.spot } : x0;
      const army = x.kind === "player" || x.kind === "ai";
      const who = x.kind === "player" ? ((lobbyMember(x.user) || {}).name || "Player") : x.kind === "ai" ? aiName(nowAI(x.ai)) : x.kind === "closed" ? "Closed" : "Open";
      const team = x.kind !== "closed" && x.team > 0 ? String(x.team) : "";
      const style = `left:${left.toFixed(2)}%; top:${top.toFixed(2)}%;${army ? ` background:${D.colors[(x.color || 1) - 1]}` : ""}`;
      const cls = ["spot-mark", army ? "" : "open", you ? "you sel" : S.swapFrom === k ? "sel" : ""].join(" ");
      // (U1: with a team painted, a click on an army's marker sets its team; an open start isn't taken then)
      const paint = S.paint != null && lobbyHost() && !st.resume && !starting;
      // (U2: the host's click on an army's marker picks it, a click on another start then swaps the two: U1's data-lswap)
      const tools = lobbyHost() && !st.resume && !starting;
      const take = paint ? (army ? `data-lpaintspot="${x.spot}"` : "") : tools && (army || S.swapFrom != null) ? `data-lswap="${k}"` : (st.resume ? x.kind === "player" && !x.user : x.kind === "open") && !starting ? `data-ltake="${x.spot}"` : "";
      // (lobby8: every army's name at its start, on the side that keeps it inside the picture; the host drags an army's marker to
      // another start (a swap), pointer events in lobby-drag below)
      const nameTag = army ? `<span class="spot-name${left > 62 ? " left" : ""}" style="--pc:${D.colors[(x.color || 1) - 1]}"${x.kind === "player" ? " data-no-i18n" : ""}>${esc(who)}</span>` : "";
      const drag = lobbyHost() && !st.resume && !starting && army ? ` data-ldrag="${k}"` : "";
      return `<button class="${cls}" ${take}${drag} data-lspot="${k}" style="${style}" title="${esc(`Start ${k + 1}: ${who}${team ? " · Team " + team : army ? " · free for all" : ""}`)}" aria-label="${esc(`Start ${k + 1}: ${who}`)}">${team}${nameTag}</button>`;
    }).join("");
  }
  // (U2) The preview large: a window over the lobby with the same markers (they work as the small ones do); closed by its button, a
  // click outside it, or Escape
  function bigMapHtml(m, st, starting) {
    if (!S.bigMap || !m || !m.preview) return "";
    return `<div class="bigmap" role="dialog" aria-label="Large map preview"><div class="bigmap-in"><div class="bigmap-head"><b data-no-i18n>${esc(m.name)}</b><span class="faint">${m.km} km · ${m.players} starts</span><button type="button" class="btn tiny" data-lbig="0">Close</button></div>
      <div class="map-spots lobby-spots big"><img src="${esc(preview(m))}" alt=""${picAttrs(m)}>${resourceMarks(m, st)}${lobbySpots(m, st, starting)}</div></div></div>`;
  }
  async function lobbyChange(op, mine) {
    const r = await Api.onlineChange(op, mine);
    if (!r.ok) toast(plainError(r.error, "That didn't work."), 6000);
    else if (r.lobby && S.online) {
      S.online.lobby = r.lobby;
      hostKeep(r.lobby);
      if (op.map && lobbyHost() && !S.hostPg && mapOf(op.map)) { S.map = op.map; store.set("map", S.map); }  // (TODO 175: the next lobby is on it too)
      autoSync();
    }
    if (onlinePage()) render();
  }
  // (0.23.14) "Add AI": the kind of the last AI in this lobby, else the list's first
  function lobbyNextAi() {
    const st = S.online.lobby.setup, list = aiList((st.options || {}).ReforgedMode, true).map((a) => a.key);
    const last = st.slots.filter((x) => x.kind === "ai").map((x) => nowAI(x.ai)).filter((k) => list.includes(k)).pop();
    return last || list.find((k) => !M28.is(k)) || "easy";  // (in Vanilla the list begins with M28: the first is the game's Easy, as ever)
  }
  // (0.23.18, TODO 221) every open start gets that AI too, one change each (looked at again before each: a player may have sat down)
  async function lobbyFill() {
    const ai = lobbyNextAi(), id = S.online.lobby.id;
    for (const spot of S.online.lobby.setup.slots.filter((x) => x.kind === "open").map((x) => x.spot)) {
      const l = S.online && S.online.lobby, x = l && l.id === id && l.setup.slots.find((y) => y.spot === spot);
      if (!l || l.id !== id) return;
      if (x && x.kind === "open") await lobbyChange({ slot: spot, kind: "ai", ai }, false);
    }
  }
  // (0.23.14) A row dropped: on a team's name it joins that team; on another army of another team the two change places whole, start and
  // team; on one of its own team, or on an open or closed start, it changes starts and keeps its team. False: nothing to change.
  function lobbyDrop(k, el) {
    const slots = (S.online && S.online.lobby && S.online.lobby.setup.slots) || [], a = slots[k];
    if (!a || !el) return false;
    if (el.dataset.ldropteam !== undefined) {
      const team = +el.dataset.ldropteam;
      if ((a.team || 0) === team) return false;
      slotChange(k, { team });
      return true;
    }
    const b = slots[+el.dataset.lrow];
    if (!b || b === a) return false;
    const other = isArmy(b) && (a.team || 0) !== (b.team || 0);
    lobbyChange(other ? { arrange: [[b.spot, a.spot, b.team || 0], [a.spot, b.spot, a.team || 0]] } : { swap: [a.spot, b.spot] }, false);
    return true;
  }
  // A start's change: the player's own, or the host's for that start
  function slotChange(i, fields) {
    const x = S.online.lobby.setup.slots[i];
    const own = x.kind === "player" && x.user === S.online.me;
    return own ? lobbyChange(fields, true) : lobbyChange(Object.assign({ slot: x.spot }, fields), false);
  }
  async function lobbySend() {
    const el = $("#lchat");
    const text = el ? el.value.trim() : "";
    if (!text) return;
    S.chatDraft = "";
    el.value = "";
    const r = await Api.onlineChat(text);
    if (!r.ok) { toast(plainError(r.error, "Not sent."), 4000); S.chatDraft = text; }
    else { const log = $("#chatLog"); if (log) log.scrollTop = log.scrollHeight; }  // (one's own line is always followed)
    refreshOnline(true);
  }
  async function lobbyReady() {
    const me = lobbyMe();
    // (0.18.4: never Ready while the lobby's map or a mod is missing, or a mod's version differs)
    const missing = me.ready ? [] : lobbyMissing();
    if (missing.length) return toast(missing[0], 6000);
    const r = await Api.onlineChange({ ready: !me.ready }, true);
    if (!r.ok) toast(plainError(r.error, "That didn't work."), 5000);
    else if (r.lobby) { S.online.lobby = r.lobby; autoSync(); }
    render();
  }
  // (0.23.13) A vote in a lobby that starts by itself: begin with the players there are, or one of them out
  async function lobbyVote(vote) {
    const r = await Api.onlineVote(vote);
    if (!r.ok) toast(plainError(r.error, "That didn't work."), 5000);
    else if (r.lobby) { S.online.lobby = r.lobby; autoSync(); }
    render();
  }
  // The host's Launch: the game configuration made from the setup as it is on this page (the server refuses it if
  // the setup has changed since), as the Skirmish page makes its own
  // (U1, 2026-12-11) The window that offers to send the watchers away when the lobby's Observers option says none: true to do it
  function watchersChoice(names) {
    return new Promise((resolve) => {
      const d = $("#watchDialog");
      $("#watchNames").textContent = names.join(", ");
      const done = (yes) => { d.close(); resolve(yes); };
      $("#watchYes").onclick = () => done(true);
      $("#watchNo").onclick = () => done(false);
      d.oncancel = () => resolve(false);
      d.showModal();
    });
  }
  // (lobby8) The window that tells a player their game build is not the lobby's, before they join: "update" (the update is known and
  // reaches it), "join" (anyway, to wait there) or "cancel"
  function buildChoice(gap, refused) {
    return new Promise((resolve) => {
      const d = $("#buildDialog");
      // ("refused": the server's join was already turned away for it: no Join anyway)
      $("#buildText").textContent = gap.older === false
        ? `This game runs build ${gap.theirs}; yours is newer (${gap.mine}). Its host needs to update their game: players on different builds cannot start together.${refused ? "" : " You can still join and wait."}`
        : `Your game is build ${gap.mine}; this game runs build ${gap.theirs}. Players on different builds cannot start together. ${gap.update ? "Update your game now, then you join." : refused ? "Press Check for updates first." : "Press Check for updates first; you can still join and wait."}`;
      $("#buildJoin").hidden = !!refused;
      $("#buildUpdate").hidden = !gap.update;
      let out = "cancel";
      const done = (v) => { out = v; d.close(); };
      $("#buildUpdate").onclick = () => done("update");
      $("#buildJoin").onclick = () => done("join");
      $("#buildNo").onclick = () => done("cancel");
      d.onclose = () => resolve(out);
      d.showModal();
    });
  }
  // (0.23.13) A lobby that starts by itself has no Launch to press: the launcher of the player who has the host's part asks
  // for the game configuration here when the start comes (src-tauri online.rs ask_session), on whichever page they are
  window.autoSession = async () => {
    const o = await Api.onlineInfo();
    if (!o || !o.lobby || !o.lobby.setup || !o.lobby.auto) return;
    if (isGen(o.lobby.setup.map) && Api.mapgenUsed) Api.mapgenUsed(o.lobby.setup.map).catch(() => {});
    await Api.onlineSession(Session.toLua(Session.fromLobby(o.lobby)));
  };
  async function lobbyLaunch() {
    let l = S.online.lobby;
    // (U1: "Observers: not allowed" and members watching: the server holds the launch; the host may send them away here and go on)
    const watching = l.setup.observers || [];
    if (!l.setup.resume && (l.setup.options || {}).LobbyObservers === "none" && watching.length) {
      if (watching.includes(S.online.me)) return toast("You are watching, and this game allows no observers: take a start, or allow observers.", 6000);
      const names = watching.map((u) => (lobbyMember(u) || {}).name || "?");
      if (!(await watchersChoice(names))) return;
      for (const u of watching) {
        const r = await Api.onlineKick(u, "This game allows no observers.");
        if (!r.ok) return toast(plainError(r.error, "That didn't work."), 6000);
      }
      await refreshOnline(true);
      l = S.online.lobby;
      if (!l || !l.setup) return;
    }
    const problems = lobbyProblems(l);
    if (problems.length) return toast(problems.join(" "), 6000);
    // (U3, 2026-12-11) Start positions or the map drawn at launch: the host's draw goes to the server first, as one change
    // that keeps everyone Ready (lobby.rs draw), and the battle is launched from the setup it made
    if (!l.setup.resume && Api.onlineDraw) {
      const op = lobbyDrawOp(l);
      if (op && op.error) return toast(op.error, 6000);
      if (op) {
        const d = await Api.onlineDraw(Object.assign({ rev: l.setup.rev }, op));
        if (!d.ok) return toast(plainError(d.error, "The starts could not be drawn."), 6000);
        if (!d.lobby || !d.lobby.setup) return refreshOnline(true);
        S.online.lobby = l = d.lobby;
      }
    }
    // (a resumed game's setup is the save's: the launcher writes it with its own copy of the save; task F)
    const session = l.setup.resume ? "GameConfig = {}\n" : Session.toLua(Session.fromLobby(l));
    if (isGen(l.setup.map) && Api.mapgenUsed) Api.mapgenUsed(l.setup.map).catch(() => {});  // ([mapgen] 0.19.0)
    const r = await Api.onlineLaunch(session, l.setup.rev);
    if (!r.ok) toast(plainError(r.error, "Not launched."), 8000);
    else { hostKeep(l); toast("Launching: every player's game starts…", 4000); }
    refreshOnline(true);
  }

  // ---- online play (step 6, 2026-11-30): our server's lobbies, open or locked with a code ----
  // ---- the Multiplayer page (launcher 0.17, 2026-12-09) ----
  // Its tabs: Custom games (the server's open lobbies, as cards or a list, and the picked one's details), Ranked 1v1 (the
  // queue), Live (battles watched a few minutes behind) and LAN. Each part is drawn on its own as things change
  // (drawOnline), never one with a field being typed in; a change of its shape (signed in or out, another tab) draws the
  // whole page.
  // The sign-in and sign-up forms, signed out
  function signinHtml() {
    return `<div class="signin-grid">
        <div class="signin-card"><h3>Sign in</h3><div class="faint" style="font-size:12.5px">With the account you made here.</div>
          <div class="fields"><input type="text" id="onName" placeholder="Name" spellcheck="false" autocomplete="username">
            <input type="password" id="onPass" placeholder="Password" autocomplete="current-password"></div>
          <button class="btn primary" id="onSignin">Sign in</button>
          ${Api.onlinePasswordReset ? `<div style="margin-top:10px"><a href="#" id="forgotToggle" class="faint" style="font-size:12.5px">${S.forgot ? "Back to signing in" : "Forgot your password?"}</a></div>` : ""}
          ${S.forgot ? `<div class="faint" style="font-size:12.5px; margin-top:8px">Ask the server's admin for a reset code, then set a new password with it.</div>
            <div class="fields"><input type="text" id="rsName" placeholder="Your name" spellcheck="false"><input type="text" id="rsCode" placeholder="Reset code (XXXX-XXXX)" spellcheck="false">
            <input type="password" id="rsNew" placeholder="A new password (8 or more)" autocomplete="new-password"></div><button class="btn" id="rsSend">Set the new password</button>` : ""}</div>
        <div class="signin-card"><h3>New here?</h3><div class="faint" style="font-size:12.5px">Make an account. If the server asks for one, use an invite code from a friend.</div>
          <div class="fields"><input type="text" id="onInvite" placeholder="Invite code, if you have one (XXXX-XXXX)" spellcheck="false">
            <input type="text" id="onNewName" placeholder="Name (3 to 20 letters or digits)" spellcheck="false" autocomplete="username">
            <input type="password" id="onNewPass" placeholder="Password (8 or more)" autocomplete="new-password"></div>
          <button class="btn mag" id="onSignup">Sign up</button></div>
        <div class="faint" style="font-size:12.5px; grid-column:1 / -1">Your password goes only to the game's server, which keeps a scrambled form of it.
          Privacy: the server keeps your account name and the names it had before, the flag you chose, your games and their replays, your friends list, chat lines (each public room's newest 1,000; a private chat's for 90 days), reports, and the
          internet address you connect from (to stop abuse). Nothing is sold. Your online games' replays, and watching those games live, are open to every signed-in player unless you turn that off in Settings. Ask the server's admin to delete your account and its data.
          <p id="privacyReports" data-no-i18n style="margin:8px 0 0">${esc(RF.w("privacy"))}</p></div></div>`;
  }
  // The lobby's code: a click copies it. Hide (TODO 290: a streamer's viewers read it off the picture) puts dots in its place, here and
  // in every lobby after it, until Show; a click copies the code all the same. Kept on this PC ("hideCode").
  function codeBox(code, small) {
    if (!code) return "";
    const hid = !!store.get("hideCode", false);
    return `<button type="button" class="code-box${small ? " small" : ""}${hid ? " hid" : ""}" data-lcode="copy" title="${hid ? "The lobby's code is hidden. A click copies it" : "Friends join with this code. A click copies it"}"${hid ? ` aria-label="The lobby's code is hidden. A click copies it"` : ""}>${hid ? "••••••" : esc(code)}</button><button type="button" class="btn tiny ghost code-hide" data-lcode="${hid ? "show" : "hide"}" title="${hid ? "Show the lobby's code" : "Hide the lobby's code, for a stream or a screenshot"}">${hid ? "Show" : "Hide"}</button>`;
  }
  // A game of this copy's that runs outside a lobby page (its steps), as before 0.17
  function runningHtml() {
    const o = S.online, l = o.lobby || {};
    const lines = (o.lines || []).slice(-8);
    const lm = mapByFolder(l.map);
    return `<div class="online-lobby">
        <div><div class="lbl">${l.locked ? "Locked lobby" : "Open lobby"}</div><h3 style="margin:2px 0 6px; font-size:22px; text-transform:uppercase; letter-spacing:.06em"${l.name ? " data-no-i18n" : ""}>${esc(l.name || "Online game")}</h3>
          <div class="muted">${esc(lm ? lm.name : l.map || "")} · host ${esc(l.host || "")}</div>
          ${l.code ? `<div>${codeBox(l.code)}</div>
            <div class="faint" style="font-size:12.5px">${l.locked ? "Only players with this code can join. Give it to your friends." : "Anyone signed in can join from the games list. The code works too."}</div>` : ""}
          <div style="margin-top:14px"><button class="btn" id="onLeave">Leave and close the game</button></div></div>
        <div><div class="lbl">What's happening</div>
          <ul class="online-lines">${lines.map((t) => `<li>${esc(t)}</li>`).join("") || `<li class="faint">Starting…</li>`}</ul>
          <div class="faint" style="font-size:12.5px">Your online game is running. When it ends, its replay goes to the vault.</div></div></div>`;
  }

  const MP_TABS = [["custom", "Custom games"], ["ranked", "Ranked 1v1"], ["live", "Live"], ["lan", "LAN"]];
  const MP_FILTERS = [["hideFull", "mpHideFull", "Hide full"], ["hideModded", "hideModded", "Hide modded"], ["hideOther", "mpHideOther", "Hide other builds"],
    ["hidePlaying", "mpHidePlaying", "Hide battles under way"], ["friendsOnly", "mpFriends", "Friends' games only"]];
  const MP_SORTS = [["players", "Most players"], ["newest", "Newest"], ["rating", "Highest rating"]];
  const ICON_GRID = `<svg viewBox="0 0 16 16" aria-hidden="true"><rect x="2" y="2" width="5" height="5"/><rect x="9" y="2" width="5" height="5"/><rect x="2" y="9" width="5" height="5"/><rect x="9" y="9" width="5" height="5"/></svg>`;
  const ICON_LIST = `<svg viewBox="0 0 16 16" aria-hidden="true"><path d="M2 3.5h12M2 8h12M2 12.5h12"/></svg>`;
  // (the tab, filters, sort and cards-or-list kept on this PC; the search only while the launcher is open)
  const mpSave = () => store.set("mp", Object.assign({}, S.mp, { q: "" }));
  const mapByFolder = (folder) => S.maps.find((x) => (x.folder || "").toLowerCase() === String(folder || "").toLowerCase()) || missionMap(folder);
  const gameMap = (g) => mapByFolder(g.map);
  const clock = (sec) => {
    const t = Math.max(0, Math.floor(sec || 0)), h = Math.floor(t / 3600), m = Math.floor(t / 60) % 60, s = t % 60;
    return (h ? h + ":" + String(m).padStart(2, "0") : String(m)) + ":" + String(s).padStart(2, "0");
  };
  const ago = (sec) => (sec == null ? "" : sec < 60 ? "just now" : sec < 3600 ? `${Math.floor(sec / 60)} min ago` : `${Math.floor(sec / 3600)} h ago`);
  const mpGame = (id) => (S.onlineLobbies || []).concat(S.missions || []).find((g) => g.id === id);
  // (a game's starts, from server 0.7.1's list: the armies in it, how many of them AIs, the open starts; null from 0.7.0)
  const seats = (g) => (g.armies != null ? { armies: g.armies, ais: g.ais || 0, open: g.open || 0, max: g.max_players || g.armies + (g.open || 0) } : null);
  const isFull = (g) => { const s = seats(g); return s ? s.open === 0 : g.players >= g.max_players; };
  const otherBuild = (g) => !!(g.version && S.online && S.online.game && g.version !== S.online.game);
  // (the average rating of its seated players, 0.7.1; the host's from an older server)
  const gameRating = (g) => (g.rating != null ? r100(g.rating) : g.host_rated ? r100(g.host_rating) : null);  // (U1: rounded to 100)
  // (the player's friends in a game: the friends list says in which lobby each one is; its host may be one)
  function friendsIn(g) {
    return (S.friends || []).filter((f) => (f.lobby && f.lobby.id === g.id) || (g.host && f.name.toLowerCase() === String(g.host).toLowerCase())).map((f) => f.name);
  }
  const ownLobby = (g) => inLobby() && S.online.lobby.id === g.id;
  function mpCounts() {
    const signed = !!(S.online && S.online.user);
    return { custom: signed && S.onlineLobbies ? S.onlineLobbies.length + liveOnly().length : null, ranked: signed && S.queueInfo ? S.queueInfo.in_queue || 0 : null,
      live: signed && S.live ? S.live.length : null, lan: S.lanGames ? S.lanGames.length : null };
  }
  function mpTabsHtml() {
    const n = mpCounts();
    return MP_TABS.map(([k, t]) => `<button type="button" role="tab" class="mp-tab ${S.mp.tab === k ? "on" : ""}" data-mptab="${k}" aria-selected="${S.mp.tab === k}" tabindex="${S.mp.tab === k ? 0 : -1}">${t}${k === "ranked" && queueOn() ? `<span class="mp-count mp-search" data-qtab="1" title="Searching for a ranked game">${queueClock()}</span>` : n[k] != null ? `<span class="mp-count" data-count="${k}">${n[k]}</span>` : ""}</button>`).join("");
  }
  // (Host game: off until the game is ready here, and while the game server can't be reached (0.17.0-test.3), its
  // tooltip saying why; the dock's line says it too)
  function hostState() {
    if (S.lobbiesError) return { off: true, why: "The game server can't be reached: hosting waits until it answers" };
    if (!ready(onlineEngine())) return { off: true, why: "The game isn't ready on this PC yet: press Continue below" };
    return { off: false, why: hostFromLast() ? "Host a game: set up as your last lobby, changed in the lobby" : "Host a game: set up as your Skirmish page, changed in the lobby" };
  }
  function mpPageHtml() {
    const o = S.online;
    const signed = !!(o && o.configured && o.user);
    const tab = S.mp.tab;
    const hs = hostState();
    const host = signed && !inLobby() && tab === "custom" ? hosting() ? `<button type="button" class="btn ghost" id="mpHostBack">Back to the games</button>` : `<button type="button" class="btn primary" id="onHostOpen" ${hs.off ? "disabled" : ""} title="${esc(hs.why)}">Host game</button>` : "";
    let body;
    if (tab === "lan") body = lanTabHtml();
    else if (!o) body = `<div class="mp-empty" data-mpstate="loading" role="status"><span class="mp-spin" aria-hidden="true"></span> Connecting to the game server…</div>`;
    else if (!o.configured) body = `<div class="panel empty"><h2>Online play isn't set up</h2><p class="muted">This copy has no server's address. LAN games still work: see the LAN tab.</p></div>`;
    else if (!o.user) body = `<div class="panel"><div class="panel-body" id="onlinePanel" style="padding-top:16px">${signinHtml()}</div></div>`;
    else if (!inLobby() && (o.running || o.lobby)) body = `<div class="panel"><div class="panel-body" id="onlinePanel" style="padding-top:16px">${runningHtml()}</div></div>`;
    else if (tab === "ranked") body = `<div id="mpRanked">${rankedHtml()}</div>`;
    else if (tab === "live") body = `<div id="mpLive">${liveTabHtml()}</div>`;
    else if (hosting()) body = hostPageHtml();
    else body = `${mpToolbarHtml()}<div class="mp-main"><div class="mp-games"><div id="mpList" class="mp-list ${S.mp.layout === "list" ? "list" : "grid"}" role="listbox" aria-label="Games">${mpListHtml()}</div>
        <div class="mp-hint faint">Click a game for its details. Double-click it, or press Enter on it, to join.</div></div>
        <aside class="panel mp-pane" id="mpPane" aria-label="The game's details">${mpPaneHtml()}</aside></div>`;
    return `<div class="mp-head"><div class="mp-tabs" role="tablist" aria-label="Multiplayer" id="mpTabs">${mpTabsHtml()}</div>
        <div class="mp-head-right"><span class="faint mp-who" id="onlineWho"></span>${host}</div></div>${flagAskHtml()}
      <div id="mpBanner">${mpBannerHtml()}</div>${body}`;
  }
  // ([gamecode4] .scd files in the game's gamedata folder that the game doesn't ship (the launcher's install call lists them, read
  // only): a mod copied there makes this PC's game code differ, and online starts are refused. Said on Home and Multiplayer, with
  // what to do; a button reads the folder again. Nothing is changed in the game's folder.)
  function extraScdHtml() {
    const x = (S.install && S.install.extraScd) || [];
    if (!x.length) return "";
    const cap = x.some((n) => /cap/i.test(n));
    return `<div class="mp-banner warn" id="extraScd" role="alert"><b>Extra files in your game's gamedata folder</b>
      <span>These .scd files are not part of Forged Alliance:</span><span class="extra-scd" data-no-i18n>${x.map(esc).join(", ")}</span>
      <span class="faint">A mod copied into the game's own folder stops online games from starting ("the game code differs"). Move the files out of the gamedata folder, to your Desktop for example, then check again.</span>
      ${cap ? `<span class="faint">Reforged has its own Unit cap option in the lobby, so a unit cap mod isn't needed.</span>` : ""}
      <button type="button" class="btn tiny" id="extraScdRecheck">Check again</button></div>`;
  }
  // (above the list: back to the player's lobby, the server out of reach, the game not ready here, a battle to rejoin)
  function mpBannerHtml() {
    const o = S.online || {};
    const out = [];
    if (S.mp.tab !== "lan") out.push(extraScdHtml());
    if (inLobby() && S.mpBrowse) out.push(`<div class="mp-banner"><span>You're in the lobby <b data-no-i18n>${esc(o.lobby.name || "")}</b>.</span><button type="button" class="btn primary tiny" id="mpBackLobby">Back to your lobby</button></div>`);
    if (o.user && S.lobbiesError && S.mp.tab !== "lan") out.push(`<div class="mp-banner warn" id="mpUnreachable" role="alert"><b>The game server can't be reached.</b><span>Skirmish and LAN games still work. Trying again every few seconds.</span></div>`);
    const e = onlineEngine();
    if (o.user && S.mp.tab !== "lan" && !ready(e)) out.push(`<div class="mp-banner"><span>${!e ? "This copy can't play online." : !installed(e) ? "The game isn't installed yet: press Continue below." : "One more download first: press Continue below."}</span></div>`);
    out.push(rejoinHtml());
    return out.join("");
  }
  // (0.13.0) a battle under way that this player left: back into it
  function rejoinHtml() {
    const o = S.online || {}, e = onlineEngine();
    if (o.user && !inLobby() && (S.rejoinable || []).length) {
      return `<div class="rejoin-card"><div class="lbl">Your battle is still going</div>${S.rejoinable.map((g) => {
        const gm = mapByFolder(g.map);
        return `<div class="row" style="gap:12px; align-items:center"><span><b data-no-i18n>${esc(g.name)}</b> on ${esc(gm ? gm.name : g.map)} · ${g.players} still in it</span>
          <button class="btn primary" data-rejoin="${g.id}" ${ready(e) ? "" : "disabled"} title="Your game catches up with the battle, then you play on">Rejoin</button></div>`; }).join("")}</div>`;
    }
    return "";
  }
  function mpToolbarHtml() {
    const on = (key) => (key === "hideModded" ? S.hideModded : S.mp[key]);
    return `<div class="mp-toolbar">
        <input type="search" autocomplete="off" id="mpSearch" placeholder="Search by name, map or host" value="${esc(S.mp.q)}" aria-label="Search the games">
        <div class="mp-filters" role="group" aria-label="Filters">${MP_FILTERS.map(([k, id, t]) => `<label class="check mp-filter"><input type="checkbox" id="${id}" ${on(k) ? "checked" : ""}> ${t}</label>`).join("")}</div>
        <label class="mp-sort"><span class="faint">Sort</span><select id="mpSort" aria-label="Sort the games">${MP_SORTS.map(([v, t]) => `<option value="${v}" ${S.mp.sort === v ? "selected" : ""}>${t}</option>`).join("")}</select></label>
        <div class="seg mp-layout" role="group" aria-label="Show as">${[["grid", "Cards", ICON_GRID], ["list", "List", ICON_LIST]].map(([v, t, ic]) => `<button type="button" data-mplayout="${v}" class="${(S.mp.layout === "list" ? "list" : "grid") === v ? "on" : ""}" title="${t}" aria-label="${t}" aria-pressed="${(S.mp.layout === "list" ? "list" : "grid") === v}">${ic}</button>`).join("")}</div>
        <div class="mp-code"><input type="text" id="onCode" placeholder="Code" spellcheck="false" maxlength="8" aria-label="A locked game's code"><button type="button" class="btn" id="onJoinCode" ${ready(onlineEngine()) && !inLobby() ? "" : "disabled"}>Join by code</button></div>
      </div>`;
  }
  // The list as searched, filtered and sorted (friends' games first, as the server sends them, then by the sort)
  function mpFiltered() {
    const q = S.mp.q.trim().toLowerCase().split(/\s+/).filter(Boolean);
    const list = (S.onlineLobbies || []).filter((g) => {
      if (q.length) { const m = gameMap(g); const hay = [g.name, g.host, g.map, m && m.name].join(" ").toLowerCase(); if (!q.every((w) => hay.includes(w))) return false; }
      if (S.mp.hideFull && isFull(g)) return false;
      if (S.hideModded && g.mods) return false;
      if (S.mp.hideOther && otherBuild(g)) return false;
      if (S.mp.hidePlaying && g.in_game) return false;
      if (S.mp.friendsOnly && !friendsIn(g).length && !g.friend) return false;
      return true;
    });
    const filled = (g) => (g.armies != null ? g.armies : g.players);
    const by = {
      players: (a, b) => filled(b) - filled(a) || (a.age != null && b.age != null ? a.age - b.age : b.id - a.id),
      newest: (a, b) => (a.age != null && b.age != null ? a.age - b.age : 0) || b.id - a.id,
      rating: (a, b) => (gameRating(b) ?? -1) - (gameRating(a) ?? -1) || b.id - a.id,
    };
    const friendly = (g) => (g.friend || friendsIn(g).length ? 1 : 0);
    return list.sort((a, b) => friendly(b) - friendly(a) || (by[S.mp.sort] || by.players)(a, b));
  }
  function mpListHtml() {
    const all = S.onlineLobbies;
    // (no list, or an empty one the server can no longer be asked about: it can't be reached, not "no games")
    if (!all || (!all.length && S.lobbiesError)) return S.lobbiesError ? `<div class="mp-empty" data-mpstate="unreachable"><h3>The game server can't be reached</h3><p class="muted">The games list comes back by itself once it answers. Skirmish and LAN games still work.</p></div>`
      : `<div class="mp-empty" data-mpstate="loading"><span class="mp-spin" aria-hidden="true"></span> Looking for games…</div>`;
    const extra = mpLiveFiltered();
    if (!all.length && !liveOnly().length) return `<div class="mp-empty" data-mpstate="empty"><h3>No open games right now</h3><p class="muted">Host one, or join a friend's locked game with its code.</p>${!inLobby() && ready(onlineEngine()) ? `<button type="button" class="btn primary" data-mphost="1">Host game</button>` : ""}</div>`;
    const list = mpFiltered();
    if (!list.length && !extra.length) return `<div class="mp-empty" data-mpstate="nomatch"><h3>No game matches</h3><p class="muted">${all.length} open, none with this search and these filters.</p><button type="button" class="btn" id="mpClear">Clear the search and filters</button></div>`;
    // (lobby6, PR-110: the battles the list has no card for, after the open games)
    const canWatch = buildNo() >= 35;
    // (lobby8: the open lobbies first; the battles under way, watchable or not, in their own section below them: "Hide battles under way" takes it all away)
    const openGames = list.filter((g) => !g.in_game), playing = list.filter((g) => g.in_game), under = playing.length + extra.length;
    return openGames.map(gameCardHtml).join("") + (under ? `<div class="mp-sep" data-mpsep="live">Battles under way <b class="mp-sep-n" data-no-i18n>${under}</b></div>` + playing.map(gameCardHtml).join("") : "") + (extra.length ? extra.map((g) => liveCardHtml(g, canWatch, `<span class="tag accent" title="A battle under way: watched a few minutes behind">Live</span>`)).join("") : "");
  }
  // The starts as dots: a player's, an AI's, an open one's (0.7.1); from an older server, the players in the lobby of its starts
  function seatDots(g) {
    const s = seats(g);
    if (!s) {
      const n = Math.min(g.players, g.max_players);
      return { html: Array.from({ length: Math.min(16, g.max_players) }, (_, i) => `<i class="dot ${i < n ? "p" : ""}"></i>`).join(""), text: `${g.players}/${g.max_players}`, title: `${g.players} in the lobby, ${g.max_players} starts` };
    }
    const humans = Math.max(0, s.armies - s.ais), closed = Math.max(0, s.max - s.armies - s.open);
    const dots = [].concat(Array(humans).fill("p"), Array(s.ais).fill("a"), Array(s.open).fill(""));
    return { html: dots.map((c) => `<i class="dot ${c}"></i>`).join(""), text: `${s.armies}/${s.armies + s.open}`,
      title: `${humans} player${humans === 1 ? "" : "s"}, ${s.ais} AI, ${s.open} open start${s.open === 1 ? "" : "s"}${closed ? `, ${closed} closed` : ""}${g.watching ? `, ${g.watching} watching` : ""}` };
  }
  function gameTags(g) {
    const t = [];
    if (ownLobby(g)) t.push(`<span class="tag mag">Your lobby</span>`);
    if (g.in_game) t.push(`<span class="tag accent" title="The battle has started">${g.playing_for != null ? "Playing " + clock(g.playing_for) : "Playing"}</span>`);
    if (g.auto) t.push(`<span class="tag mag" title="Nobody is its host: the game starts when every start is taken and everyone is ready">Starts by itself</span>`);
    if (g.queue) t.push(`<span class="tag mag">Ranked</span>`);
    if (g.resume) t.push(`<span class="tag mag" title="A saved game resumed: its players take their seats back">Resumed</span>`);
    if (lobbyCheats(g).on) t.push(cheatsTag(g));
    if (g.mods) t.push(`<span class="tag" title="Sim mods on">Mods${typeof g.mods === "number" ? " " + g.mods : ""}</span>`);
    if (g.friend || friendsIn(g).length) t.push(`<span class="tag accent" title="${esc(friendsIn(g).join(", ") || "Your friend hosts it")}">Friend</span>`);
    if (otherBuild(g)) t.push(`<span class="tag soon" title="Its game build is not yours: the lobby says what differs">Build ${esc(g.version)}</span>`);
    if (g.mode !== 2) t.push(`<span class="tag soon" title="Its host's launcher is older: they need to update">Older launcher</span>`);
    if (!gameMap(g) && isGen(g.map)) t.push(`<span class="tag" title="A new map each game. Your launcher makes it when you join: a few seconds, and the map generator's download the first time">Generated map</span>`);
    else if (!gameMap(g)) t.push(`<span class="tag soon" title="You don't have its map: it is fetched when you join">New map</span>`);
    return t.join("");
  }
  function gameCardHtml(g) {
    const m = gameMap(g);
    const d = seatDots(g);
    const r = gameRating(g);
    const sel = S.mpSel === g.id;
    const age = g.in_game ? (g.playing_for != null ? `Battle ${clock(g.playing_for)}` : "Battle under way") : g.age != null ? `Open ${ago(g.age)}` : "";
    // (lobby6, PR-110: a battle under way says on its card whether it can be watched live: a span, as a button can't hold one)
    const lv = g.in_game ? liveOf(g) : null;
    const watch = lv && buildNo() >= 35 ? (lv.watchable ? `<span class="gc-watch" role="link" data-live="${esc(lv.game)}" title="Watch it live, a few minutes behind">Watch live</span>` : `<span class="gc-watch wait" title="It can be watched a few minutes after its start">Live soon</span>`) : "";
    const pic = m && m.preview ? `<img loading="lazy" src="${esc(preview(m))}" alt=""${picAttrs(m)}>` : `<span class="gc-noimg${dieCls(g.map, m)}" aria-hidden="true"></span>`;
    return `<button type="button" class="gcard ${sel ? "sel" : ""} ${g.in_game ? "playing" : ""} ${g.auto ? "auto" : ""}" role="option" aria-selected="${sel}" data-gcard="${g.id}" title="${esc(g.name)}">
        <span class="gc-map">${pic}<span class="gc-mapname" data-no-i18n>${esc(mapTitle(g.map))}</span></span>
        <span class="gc-body"><span class="gc-title" data-no-i18n>${esc(g.name)}</span>
          <span class="gc-host">${g.auto ? `<span>No host: it starts when it is full</span>` : `${flagOf(g)}${nameIn(g.host)}`}${g.host_rated ? ` <span class="faint" title="The host's rating">${g.host_rating}</span>` : ""}</span>
          <span class="gc-tags">${gameTags(g)}${watch}</span>
          <span class="gc-foot"><span class="gc-dots" title="${esc(d.title)}">${d.html}<b>${d.text}</b></span>
            <span class="gc-rating" title="${g.rating != null ? (g.rated_players === 0 ? "None of its players is rated yet" : "The average rating of its players") : "The host's rating"}">${r == null ? "" : g.rating != null && g.rated_players === 0 ? "Unrated" : "Avg " + r}</span><span class="gc-age">${esc(age)}</span></span></span></button>`;
  }
  // What a player can do with a game: join it (to watch, when every start is taken), watch it live, or go back to their own
  function joinState(g) {
    if (ownLobby(g)) return { mine: true };
    // (lobby6, PR-109: from the list browsed in a lobby, a game this player could join is offered as Leave and join)
    if (inLobby()) return { why: "Leave your lobby first.", swap: ready(onlineEngine()) && !g.in_game && g.mode === 2 && g.players < 16 };
    if (!ready(onlineEngine())) return { why: "The game isn't ready on this PC yet: press Continue below." };
    if (g.in_game) return { why: "The battle has started." };
    if (g.mode !== 2) return { why: "Its host's launcher is older: they need to update." };
    if (g.players >= 16) return { why: "The lobby is full." };
    return { ok: true, watch: isFull(g) };
  }
  const liveOf = (g) => (S.live || []).find((x) => (g.game ? x.game === g.game : x.name === g.name && x.map === g.map));
  // (lobby6, PR-110) The battles under way that the Live tab lists and the games list has no card for (a locked game's, or
  // one whose lobby is gone): Custom games shows them too, after the open games, as the Live tab's cards. Not an ended one.
  const liveOnly = () => (S.live || []).filter((x) => !x.ended && !(S.onlineLobbies || []).some((g) => g.game && g.game === x.game));
  // (... as searched and filtered like the list: the search over its name, map and players; "Hide battles under way" hides
  // them; "Friends' games only" keeps those a friend plays in)
  function mpLiveFiltered() {
    const q = S.mp.q.trim().toLowerCase().split(/\s+/).filter(Boolean);
    const friends = (S.friends || []).map((f) => f.name.toLowerCase());
    return liveOnly().filter((x) => {
      if (S.mp.hidePlaying) return false;
      if (q.length) { const m = mapByFolder(x.map); const hay = [x.name, x.map, m && m.name].concat((x.players || []).map(seatName)).join(" ").toLowerCase(); if (!q.every((w) => hay.includes(w))) return false; }
      if (S.mp.friendsOnly && !(x.players || []).some((n) => friends.includes(String(n).toLowerCase()))) return false;
      return true;
    });
  }
  function liveCardHtml(g, canWatch, tag) {
    const m = mapByFolder(g.map);
    return `<div class="gcard live" data-livecard="${esc(g.game)}">
        <span class="gc-map">${m && m.preview ? `<img loading="lazy" src="${esc(preview(m))}" alt=""${picAttrs(m)}>` : `<span class="gc-noimg${dieCls(g.map, m)}" aria-hidden="true"></span>`}<span class="gc-mapname" data-no-i18n>${esc(mapTitle(g.map))}</span></span>
        <span class="gc-body"><span class="gc-title" data-no-i18n>${esc(g.name)}</span><span class="gc-host">${namesIn(g.players)}</span>${tag ? `<span class="gc-tags">${tag}</span>` : ""}
          <span class="gc-foot"><span class="gc-age">${Math.max(1, Math.round(g.seconds / 60))} min${g.ended ? " · ended" : ""}</span>
          ${!canWatch ? `<span class="tag soon" title="Watching live needs game build ui-35 or later">Update to watch</span>` : g.watchable ? `<button type="button" class="btn primary tiny" data-live="${esc(g.game)}">Watch live</button>` : `<span class="faint">Watchable in a few minutes</span>`}</span></span></div>`;
  }
  function paneMapHtml(g, v, m, openTeams) {
    if (!m || !m.preview) return `<div class="pane-map noimg${dieCls(g.map, m)}"><span>${esc(mapTitle(g.map))}${m ? "" : isGen(g.map) ? "<br><small>Your launcher makes it when you join</small>" : "<br><small>Not on this PC: it is fetched when you join</small>"}</span></div>`;
    let marks = "";
    if (v && v.slots && m.spots && m.size) {
      marks = m.spots.map((p, k) => {
        const x = v.slots[k];
        if (p.x === undefined || !x) return "";
        const army = isArmy(x);
        const { left, top } = markAt(m, p.x, p.z);
        return `<i class="spot-mark ${army ? "" : "open"}" style="left:${left.toFixed(2)}%; top:${top.toFixed(2)}%;${army ? ` background:${D.colors[(x.color || 1) - 1]}` : ""}">${(army || openTeams) && x.team > 0 ? x.team : ""}</i>`;
      }).join("");
    }
    return `<div class="pane-map"><img src="${esc(preview(m))}" alt=""${picAttrs(m)}>${marks}</div>`;
  }
  // Its armies by team: each one's colour, faction, name (an AI named as one) and rating; the open starts; who watches
  function paneTeamsHtml(g, v) {
    if (!v || !v.slots) return S.mpViewOld ? `<p class="faint">This server shows a game's players only to those in its lobby: join to see them.</p>` : listState("loading", "Looking for its players…");
    const armies = v.slots.filter(isArmy);
    const teams = {};
    armies.forEach((x) => { const k = x.team || 0; (teams[k] = teams[k] || []).push(x); });
    const keys = Object.keys(teams).map(Number).sort((a, b) => (a || 9) - (b || 9));
    const row = (x) => {
      const f = D.factions.find((y) => y.id === x.faction) || D.factions.find((y) => y.id === 0);
      const logo = f.key === "random" ? (Object.keys(S.logos).length ? RANDOM_LOGO : "") : S.logos[f.key];
      const fac = `<span class="pt-fac" style="--fc:${f.color}" title="${esc(f.name)}">${logo ? `<i class="fac-logo" style="--logo:url('${logo}')"></i>` : esc(f.name[0])}</span>`;
      const who = x.kind === "ai" ? `${esc(aiName(nowAI(x.ai)))} <span class="tag" title="A computer player">AI</span>`
        : x.user ? `${flagOf(x)}${nameLink(x.name || "Player")}${x.friend ? ` <span class="tag accent">Friend</span>` : ""}` : `<span class="faint">${esc(x.name || "Player")} · empty seat</span>`;
      const rate = x.kind === "player" && x.user ? rateHtml(x) : "";
      return `<div class="pt-row"><span class="pt-color" style="background:${D.colors[(x.color || 1) - 1]}" title="Colour ${x.color}"></span>${fac}<span class="pt-name">${who}</span><span class="pt-rating">${rate}</span></div>`;
    };
    const blocks = keys.map((k) => `<div class="pt-team"><div class="pt-head">${k ? "Team " + k : keys.length === 1 ? "Free for all" : "No team"}</div>${teams[k].map(row).join("")}</div>`).join("");
    const open = v.resume ? 0 : v.slots.filter((x) => x.kind === "open").length;
    return (blocks || `<p class="faint">No army yet.</p>`)
      + (open ? `<div class="pt-team"><div class="pt-head">Open</div><div class="pt-row open"><span class="pt-name faint">${open} open start${open === 1 ? "" : "s"}</span></div></div>` : "")
      + ((v.observers || []).length ? `<div class="pt-team"><div class="pt-head">Watching</div><div class="pt-row"><span class="pt-name">${v.observers.map(nameLink).join(", ")}</span></div></div>` : "");
  }
  // The options the host changed from the defaults, by their names in the game's lobby
  function paneOptionsHtml(v) {
    if (!v || !v.options) return "";
    const diff = [];
    for (const o of D.options) {
      if (!lobbyHas(o, v)) continue;  // (flow fields, 2026-12-09: an online game never has it)
      const val = o.key === "CheatsEnabled" ? String(lobbyCheats(v).on) : v.options[o.key];
      if (val == null || String(val) === String(o.def)) continue;
      diff.push([o.label, (o.values.find(([k]) => k === String(val)) || [])[1] || String(val)]);
    }
    const rcAll = window.UnitMgr.keys(v.options.RestrictedCategories);
    const rc = isVanilla(v.options.ReforgedMode) ? window.UnitMgr.vanilla(rcAll).read : rcAll;
    if (rc.length) diff.push(["Unit restrictions", rc.map((k) => window.UnitMgr.label(k, (S.unitCat && S.unitCat.units) || [])).join(", ")]);
    return `<div class="lbl pane-lbl">Options</div>${diff.length ? `<dl class="kv pane-kv">${diff.map(([k, t]) => `<dt>${esc(k)}</dt><dd>${esc(t)}</dd>`).join("")}</dl>` : `<p class="faint pane-p">Every option at its default.</p>`}`;
  }
  function paneModsHtml(g, v) {
    const list = v && Array.isArray(v.mods) ? v.mods : null;
    if (!list) return g.mods ? `<div class="lbl pane-lbl">Mods</div><p class="faint pane-p">${g.mods} sim mod${g.mods === 1 ? "" : "s"} on.</p>` : "";
    if (!list.length) return "";
    return `<div class="lbl pane-lbl">Mods</div>${list.map((x) => {
      const mine = S.mods.find((m) => m.uid === x.uid), want = modVer(x.version), have = !mine ? "" : copiesOf(mine).some((c) => sameVer(c.version, want)) ? want : modVer(mine.version);
      // (0.18.4: this PC's copy in another version: named, as the lobby asks for the game's version)
      const tag = !mine ? ` <span class="tag soon">You don't have it</span>` : want && have !== want ? ` <span class="tag soon">You have version ${esc(have || "?")}</span>` : "";
      return `<div class="pane-mod"><b data-no-i18n>${esc(x.name || x.uid)}</b>${x.version != null ? ` <span class="faint">v${esc(x.version)}</span>` : ""}${tag}</div>`;
    }).join("")}`;
  }
  function mpPaneHtml() {
    if (S.mpSel == null) return `<div class="mp-pane-empty"><svg viewBox="0 0 24 24" aria-hidden="true"><rect x="3" y="4" width="18" height="13" rx="1"/><path d="M8 21h8M12 17v4"/></svg><h3>Pick a game</h3><p class="faint">Its players, teams, options and mods show here.</p></div>`;
    const g = mpGame(S.mpSel);
    const got = S.mpViews[S.mpSel] || {};
    if (!g || got.gone) return `<div class="mp-pane-empty"><h3>That game has closed</h3><p class="faint">It started, or its host left.</p><button type="button" class="btn ghost" id="mpUnpick">Back to the list</button></div>`;
    const v = got.data && got.data.id === g.id ? got.data : null;
    const m = gameMap(g);
    const j = joinState(g);
    const d = seatDots(g);
    const r = gameRating(g);
    let act;
    if (j.mine) act = `<button type="button" class="btn primary" data-backlobby="1">Open your lobby</button>`;
    else if (g.in_game) {
      const lv = liveOf(g);
      act = lv && lv.watchable && buildNo() >= 35 ? `<button type="button" class="btn primary" data-live="${esc(lv.game)}">Watch live</button>`
        : `<span class="faint">${buildNo() < 35 && lv ? "Watching live needs a newer game build." : "It can be watched live a few minutes after its start (the Live tab)."}</span>`;
    } else act = `<button type="button" class="btn primary" data-joinlobby="${g.id}" ${j.ok ? "" : "disabled"} title="${esc(j.why || (j.watch ? "Every start is taken: you join to watch, and take a start if one opens" : "Join the lobby"))}">${j.watch ? "Join to watch" : "Join"}</button>${j.why ? `<span class="faint">${esc(j.why)}</span>` : ""}${j.swap && (!lobbyHost() || S.online.lobby.members.length <= 1) ? `<button type="button" class="btn ghost" data-leavejoin="${g.id}" title="Leave your lobby, then join this one">Leave my lobby and join</button>` : ""}`;
    return `${paneMapHtml(g, v, m)}<div class="pane-body">
        <h2 class="pane-title" data-no-i18n>${esc(g.name)}</h2>
        <div class="pane-sub">${g.auto ? "Starts by itself" : `Host ${flagOf(g)}${nameLink(g.host)}`}${g.host_rated ? ` <span class="faint">${g.host_rating}</span>` : ""} · ${esc(mapTitle(g.map))}${m || genFacts(g.map) ? ` · ${(m || genFacts(g.map)).km} km · ${(m || genFacts(g.map)).players} starts` : ""}</div>
        <div class="gc-tags">${gameTags(g)}</div>
        <div class="pane-facts"><span title="${esc(d.title)}"><b>${d.text}</b> ${seats(g) ? "armies" : "players"}</span>${r == null ? "" : g.rating != null && g.rated_players === 0 ? `<span>No player rated yet</span>` : `<span><b>${r}</b> ${g.rating != null ? "average rating" : "host's rating"}</span>`}<span>${esc(g.in_game ? (g.playing_for != null ? "Battle " + clock(g.playing_for) : "Battle under way") : g.age != null ? "Open " + ago(g.age) : "")}</span>${g.version ? `<span>Game ${esc(g.version)}</span>` : ""}</div>
        <div class="pane-actions">${act}</div>
        <div class="lbl pane-lbl">Armies</div>${paneTeamsHtml(g, v)}
        ${paneOptionsHtml(v)}${paneModsHtml(g, v)}
        ${S.mpViewOld ? `<p class="faint pane-p" style="font-size:12px">This server sends a game's options and mods only to its lobby: its newer version does.</p>` : got.error ? `<p class="faint pane-p" style="font-size:12px">${esc(plainError(got.error, "Its details could not be loaded."))}</p>` : ""}
      </div>`;
  }
  // The host's form, in the pane: the game's name, open or locked, the map and armies of the Skirmish page; the
  // connection test; a saved online game to resume
  // (lobby5, PR-108; TODO 187, 0.23.16: a page of its own instead of the narrow pane, whose list ended at 60 maps) All of a new lobby on one
  // page: every map with the search, the filters and the map generator; the options; and beside them the name, who can join, the map picked
  // with its starts, the teams' balance, the mods and Host. The parts are the lobby's own (mapPickHtml, optRowsHtml, restrictHtml, balanceHtml,
  // the mods window); what is changed is the setup the lobby then starts with (hostChange).
  function hostPageHtml() {
    const st = hostSetup();
    const options = Object.assign(Object.fromEntries(D.options.map((x) => [x.key, x.def])), st.options);
    return `<div class="host-page"><div class="hp-main">
        <section class="panel lobby-maps" id="hostMapsPanel" aria-label="The map">${mapPickHtml("host", filteredMaps(), S.map, "data-hmap")}</section>
        <section class="panel lobby-opts" aria-label="Options"><div class="panel-head"><span class="panel-title">Options</span></div>
          <div class="panel-body"><div class="lo-list">${optRowsHtml(options, st.slots, "data-hopt")}</div>${restrictHtml(options.RestrictedCategories, true, options.ReforgedMode)}</div></section></div>
      <aside class="panel hp-side" id="hostForm" aria-label="Host a game">${hostFormHtml()}</aside></div>`;
  }
  function hostFormHtml() {
    const o = S.online, m = mapOf(S.map), ok = ready(onlineEngine()), hs = hostState();
    const last = hostFromLast(), st = hostSetup();
    const armies = st.slots.filter((s) => s.kind === "human" || s.kind === "ai").length, ais = st.slots.filter((s) => s.kind === "ai").length;
    return `<div class="panel-head"><span class="panel-title">Host a game</span><button type="button" class="btn ghost tiny" id="mpHostClose">Close</button></div>
      <div class="panel-body host-form">
        <label class="lbl" for="onGameName">Name</label><input type="text" id="onGameName" placeholder="${esc(o.user)}'s game" value="${esc(S.hostName)}" maxlength="40">
        <div class="lbl">Who can join</div><div class="seg"><button type="button" data-lock="0" class="${S.hostLocked ? "" : "on"}" title="In the games list: anyone signed in can join">Open</button><button type="button" data-lock="1" class="${S.hostLocked ? "on" : ""}" title="Not in the list: joined only with its code">Locked with a code</button></div>
        ${hostLast() ? `<div class="lbl">Settings from</div><div class="seg"><button type="button" data-hostfrom="last" class="${last ? "on" : ""}" title="The options, mods and starts of the last game you hosted">My last lobby</button><button type="button" data-hostfrom="skirmish" class="${last ? "" : "on"}" title="The options, mods and starts of your Skirmish page">Skirmish page</button></div>` : ""}
        <div class="host-map">${paneMapHtml({ map: S.map }, st, m, true)}<div><b data-no-i18n>${esc(m ? m.name : S.map)}</b>
          <div class="faint hm-facts">${m ? `${m.km} km · ${m.players} starts` : ""}</div>
          <div class="faint hm-facts">${armies} armies, ${ais} of them AI. Change them in the lobby.</div></div></div>
        <div class="lbl">Teams</div>${balanceHtml(true)}
        <div class="lbl">Mods</div><div class="host-mods"><span class="hm-list">${st.mods.length ? `<span data-no-i18n>${st.mods.map((x) => esc(lobbyModName(x))).join(", ")}</span>` : `<span class="faint">None: the game as it is.</span>`}</span>
          <button type="button" class="btn tiny" id="openMods" data-for="host" title="The mods in this battle: you pick, every player needs them">Choose mods</button></div>
        <button type="button" class="btn primary" id="onHost" ${ok && !hs.off ? "" : "disabled"} title="${esc(hs.off ? hs.why : "")}">Host</button>
        ${netCardHtml()}
        ${ok ? resumeHtml() : ""}
      </div>`;
  }
  function rankedHtml() {
    const q = S.queueInfo;
    return `<div class="panel"><div class="panel-head"><span class="panel-title">Ranked 1v1</span>${q ? `<span class="faint" style="font-size:12px">${q.in_queue || 0} in the queue now</span>` : ""}</div>
      <div class="panel-body">${queueHtml()}</div></div>`;
  }
  function liveTabHtml() {
    const l = S.live;
    if (S.liveError && !(l && l.length)) return `<div class="mp-empty" data-mpstate="unreachable">${failState(S.liveError, "The live games", "live")}</div>`;
    if (!l) return `<div class="mp-empty" data-mpstate="loading"><span class="mp-spin" aria-hidden="true"></span> Looking for live games…</div>`;
    if (!l.length) return `<div class="mp-empty" data-mpstate="empty"><h3>No battle is being played online now</h3><p class="muted">Online battles show here while they are played, to watch a few minutes behind.</p></div>`;
    const canWatch = buildNo() >= 35;
    return `<p class="faint mp-note">Watched ${S.liveDelay ? Math.round(S.liveDelay / 60) + " minutes" : "a few minutes"} behind, so watching tells nobody what the other side is doing now.</p>
      <div class="mp-list grid">${l.map((g) => liveCardHtml(g, canWatch, "")).join("")}</div>`;
  }

  // The page's parts drawn again: each only when its text changed, and one with a field being typed in only when asked
  // (force). The field typed in keeps its focus and cursor; a game card or a tab in focus keeps it.
  let mpShape = "";
  const mpShapeNow = () => { const o = S.online || {}; return [S.mp.tab, !!o.configured, !!o.user, !inLobby() && !!(o.running || o.lobby), inLobby(), S.mpBrowse, hosting()].join("|"); };
  function putHtml(el, html, force) {
    if (!el || el._html === html) return;
    const a = document.activeElement;
    const inside = !!a && el.contains(a);
    if (!force && inside && /^(INPUT|SELECT|TEXTAREA)$/.test(a.tagName)) return;
    const typed = {};
    el.querySelectorAll("input[id]").forEach((i) => { if (i.value && i.type !== "checkbox") typed[i.id] = i.value; });
    const back = !inside ? null : a.id ? "#" + a.id : a.dataset.gcard ? `[data-gcard="${a.dataset.gcard}"]` : a.dataset.mptab ? `[data-mptab="${a.dataset.mptab}"]` : null;
    const caret = inside && a.id ? [a.selectionStart, a.selectionEnd] : null;
    el.innerHTML = html;
    el._html = html;
    for (const [id, value] of Object.entries(typed)) { const i = el.querySelector("#" + id); if (i && !i.value) i.value = value; }
    const n = back && el.querySelector(back);
    if (n) { n.focus(); if (caret) try { n.setSelectionRange(caret[0], caret[1]); } catch { /* not a text field */ } }
  }
  function drawOnline(force) {
    if (Press.hold(drawOnline, force)) return;
    if (S.view === "campaign" && onlinePage() && !inLobby()) return Coop.draw(force);
    if (S.view !== "multiplayer" || (inLobby() && !S.mpBrowse)) return;
    if (mpShapeNow() !== mpShape) return render();
    const o = S.online || {};
    putHtml($("#mpTabs"), mpTabsHtml(), true);
    putHtml($("#mpBanner"), mpBannerHtml(), force);
    if ($("#onlinePanel")) putHtml($("#onlinePanel"), o.user ? runningHtml() : signinHtml(), force);
    const list = $("#mpList");
    if (list) { putHtml(list, mpListHtml(), true); list.className = `mp-list ${S.mp.layout === "list" ? "list" : "grid"}`; }
    putHtml($("#mpPane"), mpPaneHtml(), force);
    if (hosting()) putHtml($("#hostForm"), hostFormHtml(), force);
    const hb = $("#onHostOpen");
    if (hb) { const hs = hostState(); hb.disabled = hs.off; hb.title = hs.why; }
    putHtml($("#mpRanked"), rankedHtml(), force);
    putHtml($("#mpLive"), liveTabHtml(), force);
    drawWho();
    sbUpdate();
  }
  function drawWho() {
    const who = $("#onlineWho"), o = S.online || {};
    if (who) who.innerHTML = o.user ? `Signed in as <b data-no-i18n>${esc(o.user)}</b> · <a href="#" id="onSignout">Sign out</a>` : "";
  }
  // (the page just drawn whole: each part's text noted, so the next drawOnline changes only what changed, and the lists
  // keep where they were scrolled to)
  function mpMarkDrawn() {
    if (inLobby() && !S.mpBrowse) return;
    const parts = [["mpTabs", mpTabsHtml], ["mpBanner", mpBannerHtml], ["mpList", mpListHtml], ["mpPane", mpPaneHtml], ["hostForm", hostFormHtml], ["mpRanked", rankedHtml], ["mpLive", liveTabHtml]];
    for (const [id, f] of parts) { const el = document.getElementById(id); if (el) el._html = f(); }
    const op = $("#onlinePanel");
    if (op) op._html = S.online && S.online.user ? runningHtml() : signinHtml();
    drawWho();
  }
  // A game picked: its card lit, its details asked for (server 0.7.1) and drawn in the pane
  function mpSelect(id) {
    S.mpSel = id;
    S.mpHost = false;
    document.querySelectorAll("#mpList [data-gcard]").forEach((c) => { const on = +c.dataset.gcard === id; c.classList.toggle("sel", on); c.setAttribute("aria-selected", on); });
    putHtml($("#mpPane"), mpPaneHtml(), true);
    loadMpView(id);
  }
  async function loadMpView(id) {
    if (!Api.onlineLobbyView || S.mpViewOld) return;
    const cur = S.mpViews[id] || {};
    if (cur.busy) return;
    cur.busy = true;
    S.mpViews[id] = cur;
    const r = await Api.onlineLobbyView(id).catch((e) => ({ ok: false, error: String(e) }));
    const got = { at: Date.now() };
    if (r.ok) got.data = r.lobby;
    else if (/no longer open/i.test(r.error || "")) got.gone = true;
    else if (/answered 404|answered 405/i.test(r.error || "")) S.mpViewOld = true;  // (server 0.7.0: no such call)
    else got.error = r.error || "";
    if (cur.data && !got.data && !got.gone) got.data = cur.data;  // (a call that failed keeps what was shown)
    S.mpViews[id] = got;
    if (S.view === "multiplayer" && S.mpSel === id) putHtml($("#mpPane"), mpPaneHtml(), false);
  }
  // Double-click or Enter on a card: join it, watch it, or back to the player's own lobby
  function mpJoin(id) {
    const g = mpGame(id);
    if (!g) return;
    const j = joinState(g);
    if (j.mine) { S.mpBrowse = false; return render(); }
    if (g.in_game) {
      const lv = liveOf(g);
      if (lv && lv.watchable && buildNo() >= 35) return watchLive(lv.game);
      return toast("Its battle has started. It can be watched live a few minutes in, from the Live tab.", 5000);
    }
    if (!j.ok) return toast(j.why, 4000);
    return onlineDo({ id });
  }
  // (lobby6, PR-109) From the list browsed in a lobby: leave it, then join the game picked (a host alone in theirs, or a guest)
  async function leaveAndJoin(id) {
    const g = mpGame(id), j = g && joinState(g);
    if (!g || !j.swap || (lobbyHost() && S.online.lobby.members.length > 1)) return;
    const r = await Api.onlineLeave();
    if (r && !r.ok) return toast(plainError(r.error, "That didn't work."), 7000);
    S.mpBrowse = false; S.lobbyMaps = false;
    await refreshOnline(true);
    return onlineDo({ id });
  }
  function mpTab(tab) {
    if (!MP_TABS.some(([k]) => k === tab)) return;
    S.mp.tab = tab;
    S.mpHost = false;  // (the tab pressed again leads back from making a lobby to the games)
    mpSave();
    render();
    if (tab === "live") refreshLive();
    if (tab === "lan") refreshLanGames();
    const b = $(`[data-mptab="${tab}"]`);
    if (b) b.focus();
  }
  async function refreshOnline(force) {
    if (!Api.onlineInfo) return;
    const o = await Api.onlineInfo();
    syncPlayerName(o);
    let lobbies = S.onlineLobbies;
    const missionsWas = JSON.stringify([S.missions, S.missionServer, S.missionEach]);
    const errorWas = S.lobbiesError;
    // (the lobby list from the server every 3 s at most; this copy's own lobby is followed by the launcher itself; 0.17:
    // also while the player browses the list from their lobby. A list that can't be had keeps the last one, and says why.)
    // (lobby6, PR-109: also while the lobby page's Other games panel is on it, shown or put away: its count is on the Browse games button)
    const lgPanel = !!(o.member && o.lobby && !o.lobby.starting && !o.lobby.queue && !S.mpBrowse);
    if (o.configured && o.user && !o.running && (!o.member || S.mpBrowse || lgPanel) && Api.onlineLobbies && onlinePage() && (force || !S.lobbiesAt || Date.now() - S.lobbiesAt > 2800)) {
      S.lobbiesAt = Date.now();
      const r = await askList(Api.onlineLobbies(), "lobbies");
      if (r.ok) { lobbies = takeLobbies(r); S.lobbiesError = ""; }
      else if (/sign in/i.test(r.error || "")) { lobbies = S.missions = null; o.user = null; S.lobbiesError = ""; }
      else S.lobbiesError = r.error || "No answer.";
    }
    if (!o.user) S.lobbiesError = "";
    // (0.17: browsing ends when the lobby does, or its battle starts)
    if (S.mpBrowse && (!(o.member && o.lobby) || o.running || (o.lobby && o.lobby.starting))) S.mpBrowse = false;
    // (0.17: the picked game's details every 3 s; the 1v1 queue's size every 10 s, while not in it)
    if (o.configured && o.user && S.view === "multiplayer" && S.mpSel != null && !S.lobbiesError && (!S.mpViews[S.mpSel] || Date.now() - (S.mpViews[S.mpSel].at || 0) > 2800)) loadMpView(S.mpSel);
    if (o.configured && o.user && S.view === "multiplayer" && !o.member && Api.onlineQueuePoll && !(S.queue && S.queue.queued) && (!S.queueAt || Date.now() - S.queueAt > 10000)) {
      S.queueAt = Date.now();
      Api.onlineQueuePoll({ engine: (onlineEngine() || {}).id || S.engine, fullscreen: S.fullscreen, size: S.size }).then((r) => {
        if (!r || !r.ok) return;
        if (r.matched) return refreshOnline(true);
        if (r.queued && !queueOn()) { queueSet(r); drawDock(); drawOnline(true); return; }
        const n = r.in_queue || 0;
        if (!S.queueInfo || S.queueInfo.in_queue !== n) { S.queueInfo = { in_queue: n }; drawOnline(false); }
      });
    }
    if (o.configured && o.user && S.view === "multiplayer" && (!o.member || S.mpBrowse || lgPanel) && (!S.liveAt || Date.now() - S.liveAt > 10000)) refreshLive();
    // (0.13.0: a battle this player left that is still going, every 10 s)
    if (o.configured && o.user && !o.running && !o.member && Api.onlineRejoinable && (!S.rejoinAt || Date.now() - S.rejoinAt > 10000)) {
      S.rejoinAt = Date.now();
      Api.onlineRejoinable().then((r) => {
        if (!r || !r.ok) return;  // (no answer: the way back into the battle stays on the page)
        const list = r.battles || [];
        if (JSON.stringify(list) !== JSON.stringify(S.rejoinable || [])) { S.rejoinable = list; if (onlinePage() && !inLobby()) drawOnline(true); }
      });
    }
    const wasLobby = inLobby() && !S.mpBrowse;
    const changed = JSON.stringify([o, lobbies]) !== JSON.stringify([S.online, S.onlineLobbies]) || errorWas !== S.lobbiesError || missionsWas !== JSON.stringify([S.missions, S.missionServer, S.missionEach]);
    // (lobby6, PR-109: nothing changed but the games list: only the lobby page's panel is drawn again, not the whole lobby)
    const listOnly = changed && JSON.stringify(o) === JSON.stringify(S.online) && errorWas === S.lobbiesError;
    // (a game that ended: its replay is in the lists now)
    if (S.online && S.online.running && !o.running) { Api.replays().then((r) => { S.replays = r; }); S.vault = null; }
    const who = JSON.stringify([o.user, o.launcher]) !== JSON.stringify([S.online && S.online.user, S.online && S.online.launcher]);
    if (who && o.user) loadMe();
    const wasIn = inLobby(), wasOn = !!(S.online && S.online.running);
    S.online = o, S.onlineLobbies = lobbies;
    autoSync();
    lobbySounds(o);
    // (U1, 2026-12-11: a member the host sent away is told so, and the host's reason)
    if (wasIn && !(o.member && o.lobby) && !o.running) {
      const gone = (o.chat || []).slice(-4).reverse().find((c) => c.kind === "warn" && (/^(The host removed you|You were moved out)/.test(c.text) || (!wasOn && c.text === "The lobby closed.")));  // (closed before a start: the host left)
      if (gone) toast(gone.text, 12000);
    }
    if (!o.user) { S.mpSel = null; S.mpViews = {}; S.mpHost = false; }
    if (!inLobby()) { S.paint = null; S.swapFrom = null; }  // (U1: the host tools of one lobby aren't the next one's)
    const lobbyNow = inLobby() && !S.mpBrowse;
    if (onlinePage() && (wasLobby || lobbyNow)) {
      if ((changed && !(listOnly && wasLobby && lobbyNow)) || force || wasLobby !== lobbyNow) redrawLobby();
      else if (changed) drawLobbyGames();
    } else if (changed || force) drawOnline(force);
    // (U4: an open Unit Manager of a lobby: a player's or watcher's view follows the host's list; it closes when the
    // lobby goes or its battle starts, and the host's draft when they are no longer the host)
    if (S.um && S.um.where === "lobby" && $("#unitsDialog").open) {
      if (!inLobby() || o.running || (o.lobby && o.lobby.starting) || (S.um.edit && !lobbyHost())) closeUnitMgr();
      else if (!S.um.edit && changed) drawUnitMgr();
    }
    if (who || wasLobby || inLobby() || changed) { sbUpdate(); if (!S.updating) drawDock(); }
    discordUpdate();
    // (launcher 0.13.0)
    if (inLobby()) { queueAutoLaunch(); fetchMissing(); lobbyModWatch(); lobbyNeedWatch(); lobbyMapWatch(); } else { S.modWatch = null; S.needSent = null; }  // (0.18.4: a lobby joined again is compared afresh)
    if (o.fetched && o.fetched !== S.fetchedSeen) {
      S.fetchedSeen = o.fetched;
      Promise.all([Api.maps(), Api.mods()]).then(([m, d]) => { S.maps = m.sort((a, b) => a.name.localeCompare(b.name)); S.mods = d; render(); });
    }
    const chat = o.chat || [];
    if (chat.length > S.chatSeen && S.chatSeen > 0) {
      for (const c of chat.slice(S.chatSeen)) {
        if (c.kind === "chat" && o.user && c.name !== o.user && new RegExp("\\b" + o.user.replace(/[^A-Za-z0-9_-]/g, "") + "\\b", "i").test(c.text) && !S.mutedNames.includes(c.name)) notify("Reforged", `${c.name}: ${c.text}`);
        else if (c.kind === "info" && /joined$/.test(c.text) && lobbyHost()) notify("Reforged", tr(c.text + " your lobby"));
        else if (c.kind === "info" && /launched the game/.test(c.text)) notify("Reforged", tr("The game is starting"));
      }
    }
    S.chatSeen = chat.length;
  }
  // The lobby page drawn again as it changes, where the player was: not while one of its lists is open (the next
  // change draws it), the page's scroll kept, the chat field's text and cursor kept (the chat's own scroll: lobbyChatTo)
  function redrawLobby() {
    if (Press.hold(redrawLobby)) return;
    const a = document.activeElement;
    if (S.dragging || pop || (a && a.tagName === "SELECT" && $("#view").contains(a))) return;  // (the colours open, or an army is being dragged: drawn after)
    const typing = a && (a.id === "lchat" || a.id === "kickReason") ? [a.selectionStart, a.selectionEnd, a.id] : null;
    // (0.17.0-test.2: the button in the keyboard's focus keeps it, found again by its id or its data)
    const kept = a && a !== document.body && $("#view").contains(a) ? (a.id ? "#" + CSS.escape(a.id)
      : (() => { const d = [...a.attributes].filter((x) => x.name.startsWith("data-")).map((x) => `[${x.name}="${CSS.escape(x.value)}"]`).join(""); return d ? a.tagName.toLowerCase() + d : null; })()) : null;
    const scroll = $("#view").scrollTop;
    render();
    if (kept && !typing) { const n = document.querySelector("#view " + kept); if (n && document.activeElement !== n) n.focus({ preventScroll: true }); }
    $("#view").scrollTop = scroll;
    if (typing && $("#" + typing[2])) { const c = $("#" + typing[2]); c.focus(); c.setSelectionRange(typing[0], typing[1]); }
  }
  async function onlineDo(what) {
    const val = (id) => ($(id) ? $(id).value.trim() : "");
    const game = { engine: (onlineEngine() || {}).id || S.engine, fullscreen: S.fullscreen, size: S.size };
    let r;
    if (what === "signin") r = await Api.onlineSignin(val("#onName"), $("#onPass").value);
    else if (what === "signup") r = await Api.onlineSignup(val("#onInvite"), val("#onNewName"), $("#onNewPass").value);
    else if (what === "signout") r = await Api.onlineSignout();
    else if (what && what.playground) {
      // (pg-launcher, 0.23.3: a survival playground card's Host online: a lobby with that map, its settings and its fixed armies, listed in Custom games; no
      // Skirmish page setup is touched. The host sits in the first human start, as a lobby made from the Skirmish page does.)
      const pg = what.playground;
      r = await Api.onlineHost(Object.assign({ name: pg.name, map: pg.map, locked: false, spots: pg.spots,
        setup: { options: lobbySent(offlineOnly(pg.options)), mods: [], slots: pg.slots }, faction: myFaction() }, game));
      if (r && r.ok) { S.hostPg = true; S.mpBrowse = false; S.mpHost = false; S.lobbyMaps = false; go("multiplayer"); }
    } else if (what && what.mission) {
      // (coop.js: a campaign mission for two to four players; server/src/mission.rs)
      const h = what.mission;
      r = await Api.onlineHost(Object.assign({ campaign: true, name: `${S.online.user}'s mission`, map: h.mission, locked: h.locked, spots: h.seats, setup: { options: Object.assign({ Difficulty: h.level }, h.options) }, faction: h.faction }, game));
    } else if (what === "host" || what === "hostAnyway") {
      // (launcher 0.12.0: the connection tested first, unless it was in the last ten minutes; a poor one is said, with
      // Host anyway)
      if (what === "host" && Api.netTest && (!S.netCheck || !S.netCheck.ok || Date.now() - S.netCheck.at > 600000)) {
        toast("Testing your connection first…", 3000);
        await runNetTest();
      }
      if (what === "host" && S.netCheck && S.netCheck.ok && S.netCheck.verdict === "poor") {
        S.hostCheck = true;
        drawOnline(true);
        return toast("Your connection tested poor: see why above, or press Host anyway.", 7000);
      }
      S.hostCheck = false;
      S.hostName = val("#onGameName"); store.set("hostName", S.hostName);
      fitSlots();
      const setup = hostSetup();
      setup.options = lobbySent(await withMapHash(setup.options, S.map));  // (TODO 253)
      r = await Api.onlineHost(Object.assign({ name: S.hostName, map: S.map, locked: S.hostLocked, spots: Math.max(2, (mapOf(S.map) || {}).players || 8),
        setup, faction: myFaction() }, game));
      if (r && r.ok) S.hostPg = false;
    } else if (what.rejoin !== undefined) {  // (0.13.0: back into a battle under way)
      toast("Back into the battle: your game catches up, then you play on…", 6000);
      r = await Api.onlineRejoin(what.rejoin, game);
      S.rejoinable = null;
    } else if (what.resume) {
      toast("Opening a lobby of the saved game…", 4000);
      r = await Api.onlineResume(Object.assign({ file: what.resume, locked: S.hostLocked, name: S.hostName }, game));
    } else if (what === "leave") r = await Api.onlineLeave();
    else if (what.code !== undefined || what.id !== undefined) {
      if (what.code !== undefined && !what.code) return toast("Type the lobby's code first.", 3000);
      // (lobby8: a game on another build than this PC's: told before joining, with the update offered, not as "X's game differs from the host's" at the start)
      const lg = what.id !== undefined ? mpGame(what.id) : null, gap = lg ? buildGap(lg.version) : null;
      if (gap) {
        const c = await buildChoice(gap);
        if (c === "cancel") return;
        if (c === "update") { await installUpdate("game"); if (buildGap(lg.version)) return; }
      }
      toast("Joining…", 4000);
      r = await Api.onlineJoin(Object.assign({ faction: myFaction() }, what, game));
    }
    // (lobby8: a join by code turned away for the game build: the same window, with the update offered, not a line that says "update first")
    if (r && !r.ok && what && what.code !== undefined) {
      const mm = /plays game version (\S+?),? and you have/.exec(String(r.error || "")), gap = mm ? buildGap(mm[1].replace(/[,.]$/, "")) : null;
      if (gap) {
        if ((await buildChoice(gap, true)) === "update") { await installUpdate("game"); if (!buildGap(mm[1])) return onlineDo(what); }
        return;
      }
    }
    if (r && !r.ok) toast(plainError(r.error, "That didn't work."), 7000);
    else if (what === "signup") toast("Your account is made, and you're signed in.", 3500);
    // (0.17: into a lobby, the lobby's page; signed out, nothing of the list is kept)
    if (r && r.ok && what !== "signin" && what !== "signup" && what !== "signout") { S.mpBrowse = false; S.mpHost = false; S.lobbyMaps = false; }
    if (what === "signout") { queueSet(null); S.onlineLobbies = S.missions = null; S.live = null; S.liveError = S.liveKey = ""; S.mpSel = null; S.mpViews = {}; S.mpHost = false; S.me = null; S.profileData = S.pr = null; S.back = []; S.queueInfo = null; S.shareReplays = null; S.shareReplaysAsked = false; S.shareError = ""; S.flag = undefined; }
    refreshOnline(true);
    if (r && r.ok && (what === "signin" || what === "signup")) Api.onlineInfo().then((o) => { S.online = o; return loadShareSetting(); }).catch(() => {});  // (0.23.14: whether to offer a flag)
    return r;
  }
  // (the faction a player starts with in a lobby: theirs on the Skirmish page)
  // (lobby5, PR-105) The faction the player last chose, kept per account on this PC (the launcher's own storage): a lobby
  // joined or hosted starts with it, the ranked queue too; the choice in a lobby or on the Skirmish page's own start sets it.
  const facAcct = () => String((S.online && S.online.user) || "").toLowerCase();
  const facRemembered = () => { const a = facAcct(), v = a ? store.get("facByAccount", {})[a] : undefined; return Number.isInteger(v) && v >= 0 && v <= 4 ? v : null; };
  const rememberFaction = (id) => {
    const a = facAcct();
    if (!a || !Number.isInteger(id) || id < 0 || id > 4) return;
    const m = store.get("facByAccount", {}); m[a] = id; store.set("facByAccount", m);
  };
  const myFaction = () => { const r = facRemembered(); return r != null ? r : ((S.slots || []).find((s) => s.kind === "human") || { faction: 1 }).faction; };
  // The replay vault (the Replays page): the online games' replays, kept on the server. Watch fetches one into the
  // game's own replays folder and opens it as any replay.
  // (0.23.11) The replay lists' lines: who played, by side, with the ratings they had (online games), then the mods' number
  // (their names under the mouse) and the game version it was played on. `none`: the team number that means "no team"
  // (1 in a replay's file, 0 in the server's record).
  const mapTitle = (folder) => { const m = mapByFolder(folder); return m ? m.name : isGen(folder) ? tr("A new generated map") : folder || ""; };
  function replayWho(players, none) {
    if (!players || !players.length) return "";
    const sides = [];
    players.forEach((p) => {
      const side = p.team !== none && sides.find((x) => x.team === p.team);
      if (side) side.list.push(p); else sides.push({ team: p.team, list: [p] });
    });
    const name = (p) => rpName(p, none === 1) + (p.rating != null ? ` <span class="faint">(${esc(p.rating)})</span>` : "");
    // (many players with no teams: a plain list, not a row of "vs")
    const plain = sides.length > 2 && sides.every((x) => x.list.length === 1);
    return `<div class="rp-about" data-no-i18n>${sides.map((x) => x.list.map(name).join(", ")).join(plain ? ", " : ` <span class="rp-vs">vs</span> `)}</div>`;
  }
  function replayTags(r) {
    const mods = modsShown(Array.isArray(r.mods) ? r.mods : [], Array.isArray(r.players) ? r.players : r.seats), mine = gameBuild();
    const other = r.build && mine && r.build !== mine;
    return (mods.length ? `<span class="tag rp-tag" title="${esc(mods.join(", "))}">${mods.length} mod${mods.length === 1 ? "" : "s"}</span>` : "")
      + (r.build ? `<span class="tag rp-tag ${other ? "soon" : ""}"${other ? ` title="Played on another game version than yours: it can go differently from how the game went."` : ""}>Game ${esc(r.build)}</span>` : "");
  }

  // ---- launcher 0.23.14 (a player's wish, 2026-12-27: "more convenient than just a list"): the replays as cards, the map's
  // picture with both sides beside it, and a window on one replay with all that is known of its game. The list stays, a
  // click away. Who won is behind a button there: a replay is watched to find out.
  const rpCards = () => store.get("rpView", "cards") !== "list";
  const rpViewSeg = () => `<span class="seg rp-seg" role="group" aria-label="Replays as">${[["cards", "Cards"], ["list", "List"]].map(([k, t]) => `<button type="button" data-rpview="${k}" class="${(k === "cards") === rpCards() ? "on" : ""}">${t}</button>`).join("")}</span>`;
  // One replay as both lists have it: the server's record of an online game (a team of 0 is none), a file of this PC (1 is none)
  const rpOfVault = (r) => ({ key: "v" + r.id, id: r.id, title: r.title || "Online game", named: !!r.title, map: r.map, players: r.seats || [], none: 0, minutes: r.minutes || 0, at: r.started || r.created, made: r.created,
    real: r.started && r.ended > r.started ? Math.round((r.ended - r.started) / 60) : 0, mods: r.mods || [], build: r.build || "", rated: r.rated, online: true, private: r.mine && r.public === false });
  const rpOfFile = (r) => { const a = r.about || {}; return { key: "f" + r.file, file: r.file, title: r.name, named: true, map: a.map || "", players: a.players || [], none: 1, minutes: 0, date: r.date || "", mods: a.mods || [], build: a.build || "", bytes: r.bytes || 0, profile: r.profile || "" }; };
  // Its sides: the teams in their order, then those with no team (each alone); { team, list }
  function rpSides(x) {
    const teams = [...new Set(x.players.map((p) => p.team).filter((t) => t !== x.none && t > 0))].sort((a, b) => a - b);
    const sides = teams.map((t) => ({ name: `Team ${t - x.none}`, list: x.players.filter((p) => p.team === t) }));
    const alone = x.players.filter((p) => p.team === x.none || !(p.team > 0));
    if (alone.length) sides.push({ name: teams.length ? "No team" : alone.length === 2 ? "One against one" : "Free for all", list: alone });
    return sides;
  }
  const rpAverage = (list) => { const r = list.map((p) => p.rating).filter((v) => v != null); return r.length ? Math.round(r.reduce((a, v) => a + v, 0) / r.length) : null; };
  const rpWho = (p) => esc(seatName(p.name) || (p.ai ? aiName(nowAI(p.ai)) : "") || "?");
  // (TODO 294) A person's name in a replay opens their page. Not an AI's, and in a file of this PC not the name this launcher plays
  // under without an account: another player could have it
  const rpName = (p, file) => {
    const own = file && p.name !== S.online?.user && ["Commander", S.playerName, S.gameProfile].includes(p.name);
    return p.name && !p.ai && p.human !== false && !own ? nameIn(p.name) : `<span data-no-i18n>${rpWho(p)}</span>`;
  };
  const rpLen = (min) => (min >= 60 ? `${Math.floor(min / 60)} h ${String(Math.round(min % 60)).padStart(2, "0")} min` : `${min < 10 ? min : Math.round(min)} min`);
  const rpPic = (m, name, folder) => (m && m.preview ? `<img loading="lazy" src="${esc(preview(m))}" alt=""${picAttrs(m)}>` : `<span class="gc-noimg${dieCls(folder, m)}" aria-hidden="true"></span>`) + (name ? `<span class="gc-mapname" data-no-i18n>${esc(name)}</span>` : "");
  const rpWatch = (x, cls) => { const can = x.online || (installed(engineOf()) && (engineOf().launches || []).includes("replay")); return can ? `<button type="button" class="btn primary ${cls || ""}" ${x.online ? `data-vault="${x.id}"` : `data-watch="${esc(x.file)}"`}>Watch</button>` : ""; };
  const rpMapName = (m, x) => (m ? m.name : isGen(x.map) ? tr("Generated map") : x.map);  // (TODO 254: not its long file name)
  function rpCardHtml(x) {
    const m = mapByFolder(x.map), mapName = rpMapName(m, x);
    const sides = rpSides(x), avg = rpAverage(x.players), most = sides.length > 2 ? 3 : 5;
    const row = (p) => `<div class="rc-p">${facBadge(p.faction || 0)}<span class="rc-n">${flagOf(p)}${rpName(p, !x.online)}</span>${p.rating != null ? `<span class="rc-r">${esc(p.rating)}</span>` : ""}</div>`;
    const side = (s) => `<div class="rc-side"><div class="rc-t"><span>${esc(s.name)}</span></div>${s.list.slice(0, most).map(row).join("")}${s.list.length > most ? `<div class="faint rc-more">${s.list.length - most} more</div>` : ""}</div>`;
    return `<article class="rcard" data-rpopen="${esc(x.key)}">
        <div class="rc-map">${rpPic(m, mapName, x.map)}</div>
        <div class="rc-body">
          <div class="rc-head"><button type="button" class="rc-title" data-rpopen="${esc(x.key)}" title="All about this game"${x.named ? " data-no-i18n" : ""}>${esc(x.title)}</button>${rpWatch(x, "tiny")}</div>
          <div class="rc-sides">${sides.slice(0, 4).map(side).join("")}</div>
          <div class="rc-foot">${x.at ? `<span>${esc(when(x.at))}</span>` : x.date ? `<span>${esc(x.date)}</span>` : ""}${x.minutes ? `<span title="Game time">${rpLen(x.minutes)}</span>` : ""}${avg != null ? `<span title="The average rating of its players">Avg ${avg}</span>` : ""}${x.id ? `<span>#${x.id}</span>` : ""}${x.rated ? `<span class="tag mag">Rated</span>` : ""}${x.private ? `<span class="tag" title="Only the players of this game can see it: a player of it stopped sharing, or it is not public yet.">Private</span>` : ""}${replayTags(x)}</div>
        </div></article>`;
  }
  const rpFind = (key) => { const v = key[0] === "v" ? (S.vault || []).concat(S.pr ? S.pr.list : []).find((r) => "v" + r.id === key) : null; const f = key[0] === "f" ? (S.replays || []).find((r) => "f" + r.file === key) : null; return v ? rpOfVault(v) : f ? rpOfFile(f) : null; };
  // The window's own reading of the replay: its options, its mods with their versions, each army's start (the server reads it for
  // an online game, this PC for a file of its own)
  async function rpOpen(key) {
    S.rp = { key, about: null, error: "", won: false };
    render();
    const x = rpFind(key);
    if (!x) return;
    const r = x.online ? (Api.onlineReplayAbout ? await Api.onlineReplayAbout(x.id).catch((e) => ({ ok: false, error: String(e) })) : null) : Api.replaySetup ? await Api.replaySetup(x.file).catch(() => null) : null;
    if (!S.rp || S.rp.key !== key) return;
    if (r && r.ok) S.rp.about = r; else { S.rp.error = "none"; S.rp.why = x.online && r ? r.error || "No answer." : ""; }
    render();
  }
  // The file's army of each seat of the record, for its start and colour. A player is found by the name; an AI by its key or its name (the
  // server calls it "AI: m28aiair", the file "AI: M28 Air"). Each army is given once, the same team and faction first: two equal AIs of one
  // battle are two armies (TODO 282). The file's team is one more than the server's (x.none: the number that means "no team"). A seat without
  // a team takes no army alone in its team when that team is another seat's: with two equal AIs, one in a team, each had the other's start
  function rpArmies(x, armies) {
    const left = (armies || []).slice(), got = new Map(), up = 1 - x.none;
    const key = (p) => p.ai || (/^AI: ([a-z0-9_]+)$/.exec(p.name || "") || [])[1] || "";
    const isAi = (p) => p.human === false || !!key(p);
    const same = (p, q) => ((p.name || "") !== "" && p.name === q.name) || (isAi(p) && isAi(q) && ((key(p) && (key(p) === q.ai || nowAI(key(p)) === q.ai)) || seatName(p.name) === q.name));
    const team = (p, q) => p.team > x.none ? q.team === p.team + up : !left.some((o) => o !== q && o.team === q.team) && !x.players.some((o) => o.team > x.none && o.team + up === q.team);
    const kind = (p, q) => q.faction === p.faction, spot = (p, q) => !p.spot || q.spot === p.spot;
    for (const fits of [(p, q) => same(p, q) && team(p, q) && kind(p, q) && spot(p, q), (p, q) => same(p, q) && team(p, q), same]) {
      for (const p of x.players) {
        const i = got.has(p) ? -1 : left.findIndex((q) => fits(p, q));
        if (i >= 0) got.set(p, left.splice(i, 1)[0]);
      }
    }
    return got;
  }
  function rpWindowHtml() {
    const w = S.rp, x = w && rpFind(w.key);
    if (!x) return "";
    const a = w.about, m = mapByFolder(x.map);
    // (the file knows each army's start and colour; the server's record its rating, result and flag)
    const armies = rpArmies(x, a && a.players), more = (p) => armies.get(p) || {};
    const sides = rpSides(x), avg = rpAverage(x.players), minutes = x.minutes || (a && a.minutes) || 0;
    const known = x.players.some((p) => p.result);
    const row = (p) => { const q = more(p), col = (p.color || q.color) ? D.colors[(p.color || q.color) - 1] : ""; const spot = p.spot || q.spot;
      return `<div class="pt-row">${col ? `<span class="pt-color" style="background:${col}"></span>` : ""}${facBadge(p.faction || q.faction || 0)}<span class="pt-name">${flagOf(p)}${rpName(p, !x.online)}${p.ai ? ` <span class="tag" title="A computer player">AI</span>` : ""}</span>${w.won && p.result ? resultTag(p.result) : ""}<span class="pt-rating">${p.rating != null ? `<b>${esc(p.rating)}</b>` : ""}</span>${spot ? `<span class="faint rw-spot">Start ${spot}</span>` : ""}</div>`; };
    const facts = [["Played", x.at ? when(x.at) : x.date], ["Game time", minutes ? rpLen(minutes) : ""], ["Real time", x.real ? rpLen(x.real) : ""], ["Players", x.players.length || ""], ["Average rating", avg != null ? avg : ""],
      ["Map size", m && m.km ? `${m.km} km` : ""], ["Game version", x.build], ["Rated", x.online ? (x.rated ? "Yes" : "No") : ""], ["File size", x.bytes ? fileSize(x.bytes) : ""]].filter(([, v]) => v !== "" && v != null);
    const mods = modsShown(a && Array.isArray(a.mods) ? a.mods : x.mods.map((n) => ({ name: n })), x.players);
    return `<div class="bigmap rpwin" role="dialog" aria-label="Replay"><div class="bigmap-in rw">
        <div class="rw-head"><div class="rw-map">${rpPic(m, "", x.map)}</div><div class="rw-title"><h2${x.named ? " data-no-i18n" : ""}>${esc(x.title)}</h2>
          <div class="muted"><span data-no-i18n>${esc(rpMapName(m, x))}</span>${m ? "" : ` <span class="faint">Not on this PC: it is fetched when you watch</span>`}</div>
          <div class="row" style="gap:8px; margin-top:10px; flex-wrap:wrap">${rpWatch(x)}${Api.replaySetup ? `<button type="button" class="btn ghost" ${x.online ? `data-vaultrehost="${x.id}"` : `data-rehost="${esc(x.file)}"`} title="A battle set up as this one was: its map, options, mods and armies">Rehost</button>` : ""}${x.online ? `<button type="button" class="btn ghost" data-rpsave="${x.id}" title="Puts it with your own replays on this PC">Download</button><button type="button" class="btn ghost" data-copyreplay="${x.id}" title="Copy its number, to share">#${x.id}</button>` : ""}</div></div>
          <button type="button" class="btn ghost tiny rw-close" data-rpclose="1" aria-label="Close">Close</button></div>
        <div class="rw-body">
          <dl class="rw-facts">${facts.map(([k, v]) => `<div><dt>${k}</dt><dd>${esc(v)}</dd></div>`).join("")}</dl>
          <div class="rw-sides">${sides.map((s) => { const r = rpAverage(s.list); return `<div class="pt-team"><div class="pt-head">${esc(s.name)}${r != null && s.list.length > 1 ? ` <span class="faint" title="The team's average rating">${r}</span>` : ""}</div>${s.list.map(row).join("")}</div>`; }).join("") || `<p class="faint">This replay doesn't say who played.</p>`}</div>
          ${known ? `<button type="button" class="btn tiny ghost" data-rpwon="1" aria-pressed="${w.won}">${w.won ? "Hide who won" : "Show who won"}</button>` : ""}
          <div class="rw-more"><div>${a ? paneOptionsHtml({ options: a.options || {} }) : `<div class="lbl pane-lbl">Options</div>${w.why ? failState(w.why, "The game's options", "rp", "The game's options could not be loaded") : `<p class="faint pane-p">${w.error ? "The game's options aren't available for this replay." : "Reading the replay…"}</p>`}`}</div>
            <div><div class="lbl pane-lbl">Mods</div>${mods.length ? mods.map((y) => `<div class="pane-mod"><b data-no-i18n>${esc(y.name || y.uid || "?")}</b>${y.version != null && y.version !== "" ? ` <span class="faint">v${esc(y.version)}</span>` : ""}</div>`).join("") : `<p class="faint pane-p">No mods.</p>`}</div></div>
        </div></div></div>`;
  }
  async function rpSave(id) {
    toast("Fetching the replay…", 3000);
    const got = await Api.onlineReplayGet(id, (onlineEngine() || {}).id || S.engine);
    if (!got.ok) return toast("Could not fetch it: " + plainError(got.error, "try again in a moment."), 6000);
    S.replays = await Api.replays();
    toast("It is with your replays on this PC now.", 4000);
    render();
  }

  function vaultHtml() {
    const o = S.online;
    if (!o || !o.configured || !o.user) return "";
    const list = S.vault;
    const f = S.vaultFilter;
    const searched = !!(f.q || f.player || f.map || +f.days || +f.min_minutes || f.from || f.to);
    // (replays1) "All online games": everyone's online games the server shares (0.8.1), newest first, paged; "Mine" is the old list
    const all = f.scope === "online" && !!Api.onlineReplaySearch;
    const body = !list ? (S.vaultError ? failState(S.vaultError, "The online games' replays", "vault") : listState("loading", "Looking for replays…"))
      : all && S.vaultOld ? listState("empty", "This server doesn't share online games yet", "The list of all online games comes with the server's update. Your own games are under Mine.")
      : !list.length ? (searched ? listState("empty", "No replay matches", "Try fewer words, or Any time.") : all ? listState("empty", "No online games yet", "Online games played from now on show up here, for everyone signed in.") : listState("empty", "No online replays yet", "Games you play online show up here."))
      : rpCards() ? `<div class="rp-grid">${list.map((r) => rpCardHtml(rpOfVault(r))).join("")}</div>${all && !S.vaultOld ? vaultPager(list.length) : ""}`
      : `<table class="slots"><thead><tr><th>Game</th><th>Map</th><th>Length</th><th>Played</th><th></th></tr></thead><tbody>
        ${list.map((r) => { const gm = S.maps.find((x) => (x.folder || "").toLowerCase() === (r.map || "").toLowerCase());
          return `<tr><td><b${r.title ? " data-no-i18n" : ""}>${esc(r.title || "Online game")}</b>${r.rated ? ` <span class="tag mag">Rated</span>` : ""}${all && r.mine && r.public === false ? ` <span class="tag" title="Only the players of this game can see it: a player of it stopped sharing, or it is not public yet.">Private</span>` : ""}${replayWho(r.seats, 0)}${replayTags(r)}</td><td>${esc(gm ? gm.name : r.map)}</td><td>${r.minutes ? esc(r.minutes + " min") : ""}</td>
          <td style="white-space:nowrap">${esc(when(r.created))}</td>
          <td style="text-align:right; white-space:nowrap">${Api.replaySetup ? `<button class="btn ghost" data-vaultrehost="${r.id}" title="A battle set up as this one was: its map, options, mods and armies">Rehost</button> ` : ""}<button class="btn primary" data-vault="${r.id}">Watch</button> <button class="btn ghost tiny" data-copyreplay="${r.id}" title="Copy its number, to share">#${r.id}</button></td></tr>`; }).join("")}</tbody></table>${all && !S.vaultOld ? vaultPager(list.length) : ""}`;
    const search = Api.onlineReplaySearch ? `<div class="filters vault-filters">
        <input type="search" autocomplete="off" id="vfQ" placeholder="Words in its name" value="${esc(f.q)}">
        <input type="search" autocomplete="off" id="vfPlayer" placeholder="A player" value="${esc(f.player)}">
        <input type="search" autocomplete="off" id="vfMap" placeholder="A map" value="${esc(f.map)}">
        <select id="vfDays">${[[0, "Any time"], [1, "Today"], [7, "This week"], [30, "This month"]].map(([v, t]) => `<option value="${v}" ${+f.days === v ? "selected" : ""}>${t}</option>`).join("")}</select>
        <select id="vfMin">${[[0, "Any length"], [5, "5 minutes or more"], [15, "15 minutes or more"], [30, "30 minutes or more"]].map(([v, t]) => `<option value="${v}" ${+f.min_minutes === v ? "selected" : ""}>${t}</option>`).join("")}</select>
        <input type="date" id="vfFrom" value="${esc(f.from || "")}" title="Played on or after this day"><input type="date" id="vfTo" value="${esc(f.to || "")}" title="Played on or before this day">
        <button class="btn" id="vfGo">Search</button></div>
        <div class="row" style="gap:8px; margin:-4px 0 12px"><input type="text" id="replayNo" placeholder="Replay number, as #123" style="width:200px"><button class="btn ghost" id="replayNoWatch">Watch</button><button class="btn ghost" id="replayNoRehost">Rehost</button></div>` : "";
    const tabs = Api.onlineReplaySearch ? `<div class="mp-head" style="margin-bottom:12px"><div class="mp-tabs" role="tablist" aria-label="Online replays">${[["mine", "Mine"], ["online", "All online games"]].map(([k, t]) => `<button type="button" role="tab" class="mp-tab ${(k === "online") === all ? "on" : ""}" data-vscope="${k}" aria-selected="${(k === "online") === all}">${t}</button>`).join("")}</div></div>
      <p class="faint" style="font-size:12.5px; margin:0 0 12px">Online games are public. <button type="button" class="link" data-go="settings">Settings</button> → stop sharing yours.</p>` : "";
    return `<div class="panel" style="margin-bottom:16px"><div class="panel-head"><span class="panel-title">${all ? "All online games" : "Your online replays"}</span><span class="faint" style="font-size:12px">${list && list.length ? `${list.length} online game${list.length === 1 ? "" : "s"}` : all ? "Every online game that is shared" : "Your online games, kept on the server"}</span>${list && list.length ? rpViewSeg() : ""}</div>
      <div class="panel-body">${tabs}${search}${liveHtml()}${body}</div></div>`;
  }
  // (replays1) Newer / Older under the list of all online games: VAULT_PAGE games a page, newest first
  const VAULT_PAGE = 50;
  function vaultPager(n) {
    const page = +S.vaultFilter.page || 0;
    if (!page && !S.vaultMore) return "";
    return `<div class="row" style="gap:8px; margin-top:12px; align-items:center"><button type="button" class="btn ghost" id="vfPrev" ${page ? "" : "disabled"}>Newer</button><span class="faint" style="font-size:12.5px">Page ${page + 1}</span><button type="button" class="btn ghost" id="vfNext" ${S.vaultMore ? "" : "disabled"}>Older</button></div>`;
  }
  async function loadVault() {
    if (!Api.onlineReplays) return;
    S.online = S.online || await Api.onlineInfo();
    if (!S.online.configured || !S.online.user) return;
    // (the search's map by its name too: a map of this PC's whose name holds the words, else the words as a folder)
    const f = S.vaultFilter;
    const mapQ = f.map ? ((S.maps.find((m) => (m.name || "").toLowerCase().includes(f.map.toLowerCase())) || {}).folder || f.map) : "";
    const all = f.scope === "online" && !!Api.onlineReplaySearch;
    // (a day typed in the date boxes: from the start of that day, to the end of it, this PC's time)
    const dayStart = (d) => (d ? Math.floor(new Date(d + "T00:00:00").getTime() / 1000) : 0) || 0;
    const ask = Object.assign({}, f, { map: mapQ, since: dayStart(f.from), until: f.to ? dayStart(f.to) + 86400 : 0 });
    if (all) Object.assign(ask, { limit: VAULT_PAGE, offset: (+f.page || 0) * VAULT_PAGE });
    // (the live games on their own: a slow answer of theirs does not hold the replays back)
    if (Api.onlineLive) refreshLive();
    const n = ++vaultAsked;
    const r = await askList(Api.onlineReplaySearch ? Api.onlineReplaySearch(ask) : Api.onlineReplays(), "replays");
    if (n !== vaultAsked) return;  // (Mine / All online games, a page or a search asked for since: its answer is the one shown)
    // (0.17.0-test.2: no answer keeps the list it had, and says so when it had none)
    const errorWas = S.vaultError;
    S.vaultError = r.ok ? "" : r.error || "No answer.";
    const list = r.ok ? r.replays : S.vault;
    if (r.ok) { S.vaultMore = !!r.more; S.vaultOld = all && r.more === undefined; }  // (no "more": a server before 0.8.1, which has no list of all)
    const changed = JSON.stringify(list) !== JSON.stringify(S.vault) || errorWas !== S.vaultError || S.vaultSeen !== JSON.stringify([f.scope, f.page, S.vaultMore, S.vaultOld]);
    S.vaultSeen = JSON.stringify([f.scope, f.page, S.vaultMore, S.vaultOld]);
    S.vault = list;
    if (changed && S.view === "replays") render();
  }
  async function watchVault(id) {
    toast("Fetching the replay…", 3000);
    const got = await Api.onlineReplayGet(id, (onlineEngine() || {}).id || S.engine);
    if (!got.ok) return toast("Could not fetch it: " + plainError(got.error, "try again in a moment."), 6000);
    if (!(await filesForReplay(got.file))) return;
    const res = await Api.launch({ engine: got.engine, kind: "replay", replay: got.file, game_build: await gameForReplay(got.file), fullscreen: S.fullscreen, size: S.size });
    toast(res.ok ? "Opening the replay…" : "Could not open it: " + plainError(res.error, "try again in a moment."), res.ok ? 2600 : 6000);
  }
  // ---- launcher 0.12.0 (2026-12-01): players and ratings, the match history, live replays, Rehost, the map vault,
  // the connection test, reports and the admins' tools, Discord status, the notice before maintenance ----
  const when = (t) => (t ? new Date(t * 1000).toLocaleString(loc(), { dateStyle: "medium", timeStyle: "short" }) : "");
  const resultTag = (r) => r === "victory" ? `<span class="tag accent">Won</span>` : r === "defeat" ? `<span class="tag soon">Lost</span>` : r === "draw" ? `<span class="tag">Draw</span>` : `<span class="faint">—</span>`;
  const isFriend = (name) => (S.friends || []).some((f) => f.name === name);
  // What stands before a player's name: the avatar they picked, their flag, their emblem ("" for who has none; an older server tells of none)
  const flagOf = (x) => (x ? Avatars.html(x.avatar) + (window.Flags ? window.Flags.html(x.country || x.host_country || "") : "") + Avatars.emblem(x.emblem) : "");  // (0.23.14; TODO 304)
  const markOf = (x) => (x ? Avatars.html(x.avatar) + Avatars.emblem(x.emblem) : "");  // (where there was never a flag)
  const nameLink = (name) => `<button type="button" class="link" data-no-i18n data-profile="${esc(name)}">${esc(name)}</button>`;
  // (TODO 294) The same in a line or a card that is a button itself: a span, so that a long line still ends in "…". In the lobby it opens
  // the small menu (menu). Plain text for what can be no account's name (an AI's) and while nobody is signed in: nobody can be looked up.
  const nameIn = (name, menu = false) => /^[A-Za-z0-9_-]{3,20}$/.test(name || "") && Api.onlinePlayer && S.online && S.online.configured && S.online.user
    ? `<span class="name-in" role="link" tabindex="0" data-no-i18n data-${menu ? "chatname" : "profile"}="${esc(name)}">${esc(name)}</span>` : `<span data-no-i18n>${esc(seatName(name) || "")}</span>`;
  const namesIn = (list, menu) => (list || []).map((n) => nameIn(n, menu)).join(", ");
  // (lobby5, PR-106) A player's name in the colour they chose. A colour too dark for the lobby's dark page (contrast under
  // about 3.8:1) gets a light backing; any other a dark outline, so every colour reads. The swatch beside the name stays.
  const lumOf = (hex) => {
    const c = [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16) / 255).map((v) => (v <= 0.03928 ? v / 12.92 : Math.pow((v + 0.055) / 1.055, 2.4)));
    return 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
  };
  const cnCls = (hex) => (hex ? `cn${lumOf(hex) < 0.15 ? " dark" : ""}` : "");
  const cnSty = (hex) => (hex ? ` style="--nc:${hex}"` : "");
  const cnWrap = (html, hex) => (hex ? `<span class="${cnCls(hex)}"${cnSty(hex)}>${html}</span>` : html);
  // The colour of the start a lobby member (by id, or by name) sits in; "" when they hold none
  const memberColor = (id) => {
    const l = S.online && S.online.lobby; if (!l || !l.setup) return "";
    const s = l.setup.slots.find((x) => x.kind === "player" && x.user === id);
    return s ? D.colors[(s.color || 1) - 1] || "" : "";
  };
  const memberColorByName = (name) => { const l = S.online && S.online.lobby; const m = l && (l.members || []).find((x) => x.name === name); return m ? memberColor(m.id) : ""; };
  // A list of online games: when, where, who (the winners starred), how this player did, rated or not, its replay
  function gameRows(games, who) {
    return games.map((g) => {
      const mine = g.armies.find((a) => a.name === who) || {};
      const sides = g.armies.map((a) => `${a.user ? Avatars.html(a.avatar) + nameLink(a.name) : esc(aiName(a.ai))}${a.result === "victory" ? " ★" : ""}`).join(" · ");
      const change = g.rated && mine.before != null && mine.after != null ? `${mine.after - mine.before >= 0 ? "+" : ""}${mine.after - mine.before}` : "";
      const gm = mapOf(g.map);
      const state = g.status === "playing" ? `<span class="tag">Playing</span>` : who ? resultTag(mine.result) : `<span class="faint">${esc(g.status)}</span>`;
      return `<tr><td style="white-space:nowrap">${esc(when(g.started))}</td><td>${esc(gm ? gm.name : g.map)}</td><td style="font-size:12.5px">${sides}</td><td>${state}</td>
        <td>${g.rated ? `<span class="tag mag">Rated ${esc(change)}</span>` : `<span class="faint" style="font-size:12px" title="${esc(g.why || "")}">Unrated</span>`}</td>
        <td style="text-align:right">${g.replay ? `<button type="button" class="btn ghost tiny" data-vault="${g.replay}">Watch</button>` : ""}</td></tr>`;
    }).join("");
  }
  function profileHtml() {
    const p = S.profileData;
    if (!S.profile) return `<div class="panel"><div class="panel-body faint" style="padding-top:14px">Click a player's name for their page: their rating, their record and the games you played together.</div></div>`;
    if (!p) return `<div class="panel"><div class="panel-body" style="padding-top:14px">${listState("loading", `Looking for ${S.profile}…`)}</div></div>`;
    if (p.error) return `<div class="panel"><div class="panel-body" style="padding-top:14px">${isNetError(p.error) ? listState("unreachable", UNREACHABLE, `${esc(S.profile)}'s page shows once it answers.`, `<button type="button" class="btn tiny" data-retry="profile">Try again</button>`)
      : /No player has that name/.test(p.error) ? listState("empty", "No player has that name", `<b data-no-i18n>${esc(S.profile)}</b><br><span>It can be a name from an offline game, or one its player has changed since.</span>`) : listState("empty", plainError(p.error, "No player has that name."))}</div></div>`;
    const facs = D.factions.map((f) => ({ f, n: (p.factions || {})[f.id] || 0 })).filter((x) => x.n);
    const total = facs.reduce((t, x) => t + x.n, 0);
    const muted = S.mutedNames.includes(p.name);
    const admin = S.me && S.me.admin && !p.you;
    const report = S.reportFor === p.name ? `<div class="row" style="gap:8px; margin-top:10px"><input type="text" id="reportText" placeholder="What happened (the lobby's last chat lines go with it)" maxlength="500" value="${esc(S.reportText || "")}" style="flex:1">
      <button type="button" class="btn mag" id="reportSend">Send the report</button><button type="button" class="btn ghost" id="reportCancel">Cancel</button></div>` : "";
    return `<div class="panel"><div class="panel-head"><span class="panel-title">${flagOf(Object.assign({}, p, { avatar: "" }))}<span data-no-i18n>${esc(p.name)}</span>${p.you ? " (you)" : ""}</span><span class="row" style="gap:6px">${p.online ? `<span class="tag accent">Online</span>` : ""}${p.in_lobby ? `<span class="tag">In a lobby</span>` : ""}${p.admin ? `<span class="tag gold">Admin</span>` : ""}${p.banned ? `<span class="tag warn">Banned</span>` : ""}${p.muted ? `<span class="tag soon">Muted</span>` : ""}</span></div>
      <div class="panel-body">
        <div class="profile-top">${Avatars.html(p.avatar, "big")}<div class="big-rating">${p.rated ? p.rating : "—"}<span>${p.rated ? `rating · ${p.rated} rated game${p.rated === 1 ? "" : "s"}` : "not rated yet"}</span></div>
          <dl class="kv">${(p.formerly || []).length ? `<dt>Formerly</dt><dd id="formerly" data-no-i18n>${esc(p.formerly.join(", "))}</dd>` : ""}<dt>Record</dt><dd>${p.wins} won · ${p.losses} lost${p.draws ? ` · ${p.draws} drawn` : ""} (${p.games} game${p.games === 1 ? "" : "s"})</dd><dt>Joined</dt><dd>${esc(when(p.created))}</dd>${p.last_seen && !p.online ? `<dt>Last here</dt><dd>${esc(when(p.last_seen))}</dd>` : ""}</dl></div>
        ${total ? `<div class="lbl" style="margin-top:12px">Factions played</div><div class="fac-bar">${facs.map((x) => `<i style="flex:${x.n}; background:${x.f.color}" title="${esc(x.f.name)}: ${x.n}"></i>`).join("")}</div>
          <div class="faint" style="font-size:12px; margin-top:4px">${facs.map((x) => `${esc(x.f.name)} ${Math.round((x.n * 100) / total)}%`).join(" · ")}</div>` : ""}
        ${Avatars.known(p.emblems).length ? `<div class="lbl" style="margin-top:12px">Emblems</div><div class="em-list">${Avatars.list(p.emblems)}</div>` : ""}
        ${p.you && Array.isArray(p.emblems) ? `<div class="row" style="margin-top:12px"><button type="button" class="btn ghost tiny" data-golook="1">Choose avatar and emblem</button></div>` : ""}
        ${p.you ? "" : `<div class="row" style="gap:8px; margin-top:14px; flex-wrap:wrap">${Api.onlineFriend ? `<button type="button" class="btn ${isFriend(p.name) ? "ghost" : "primary"}" data-friend="${esc(p.name)}" data-add="${isFriend(p.name) ? 0 : 1}">${isFriend(p.name) ? "Remove friend" : "Add friend"}</button>` : ""}<button type="button" class="btn ghost" data-mutename="${esc(p.name)}" title="On this PC only: their lines are hidden in your lobby chat">${muted ? "Show their chat" : "Mute their chat"}</button><button type="button" class="btn ghost" data-report="${esc(p.name)}">Report</button>
          ${admin ? `<button type="button" class="btn ghost" data-admin="mute" data-name="${esc(p.name)}" data-hours="${p.muted ? 0 : 24}">${p.muted ? "Unmute (admin)" : "Mute 24 hours (admin)"}</button>${p.banned ? `<button type="button" class="btn ghost" data-admin="unban" data-name="${esc(p.name)}">Unban</button>`
            : `<button type="button" class="btn ghost" data-admin="ban" data-name="${esc(p.name)}" data-days="7">Ban 7 days</button><button type="button" class="btn ghost" data-admin="ban" data-name="${esc(p.name)}" data-days="0">Ban for good</button>`}<button type="button" class="btn ghost" data-adminreset="${esc(p.name)}" title="A one-time code they set a new password with">Reset code</button>` : ""}</div>`}
        ${report}
        ${(() => {
          // (0.18.3: a player sees only the games they played in; on another player's page, the games played together; an admin sees all of theirs)
          const rows = p.recent || [];
          const table = `<table class="slots"><thead><tr><th>Played</th><th>Map</th><th>Armies</th><th>Result</th><th></th><th></th></tr></thead><tbody>${gameRows(rows, p.name)}</tbody></table>`;
          if (p.you) return `<div class="lbl" style="margin-top:16px">Your games</div>${rows.length ? table
            : listState("empty", "No online games yet", "Games you play online show up here.", `<button type="button" class="btn tiny" data-go="multiplayer">Find a game</button>`)}`;
          return rows.length ? `<div class="lbl" style="margin-top:16px">${admin ? "Their games (admin)" : "Games together"}</div>${table}` : "";
        })()}
      </div></div>`;
  }
  // (TODO 294) The player's online games' replays, below their statistics: the server's list of all online games asked for this player.
  // It has only what the one who asks may see: the public ones and their own. Newest first, PR_PAGE at a time.
  const PR_PAGE = 10;
  function playerReplaysHtml() {
    const p = S.profileData, pr = S.pr;
    if (!S.profile || !p || p.error || !pr) return "";
    const more = pr.from.some((f) => f.more || f.buf.length);
    const body = (pr.list.length ? `<div class="rp-grid">${pr.list.map((r) => rpCardHtml(rpOfVault(r))).join("")}</div>` : "")
      + (pr.error ? failState(pr.error, "This player's replays", "playerreplays")
        : pr.busy ? listState("loading", "Looking for replays…")
        : more ? `<div class="row" style="margin-top:12px"><button type="button" class="btn ghost" id="prMore">Show more</button></div>`
        : pr.list.length ? "" : listState("empty", "No replays to show", "Online games show up here, unless one of their players doesn't share them."));
    return `<div class="panel" id="playerReplays"><div class="panel-head"><span class="panel-title">Replays</span><span class="faint" style="font-size:12px">Online games, newest first</span></div><div class="panel-body">${body}</div></div>`;
  }
  // (the server finds the words anywhere in a replay's players and in its title, "Bob" in "Bobby" too: only the games with this very name
  // stay. A name changed lately: the games under the old name are asked for as well, and the lists go together by date)
  function prStart(p) {
    const was = S.pr;
    if (was && was.name === p.name && (was.list.length || !was.from.some((f) => f.more))) return;
    S.pr = { name: p.name, list: [], busy: false, error: "", from: [p.name, ...(p.formerly || [])].map((name) => ({ name, offset: 0, more: true, buf: [] })) };
    prMore();
  }
  const prPlayed = (r, name) => (Array.isArray(r.seats) && r.seats.length ? r.seats.filter((s) => !s.ai).map((s) => s.name) : String(r.players || "").split(",")).some((n) => String(n).trim().toLowerCase() === name.toLowerCase());
  async function prMore() {
    const pr = S.pr;
    if (!pr || pr.busy || !Api.onlineReplaySearch) return;
    const draw = () => { if (S.view === "players" && S.pr === pr) render(); };
    const keys = document.activeElement && document.activeElement.id === "prMore";
    Object.assign(pr, { busy: true, error: "" });
    draw();
    const want = pr.list.length + PR_PAGE;
    // (at most 8 questions for one press: a short name found in many titles would go on for long)
    for (let asks = 0; pr.list.length < want;) {
      const dry = pr.from.find((f) => !f.buf.length && f.more);
      if (dry) {
        if (++asks > 8) break;
        const r = await askList(Api.onlineReplaySearch({ scope: "online", player: dry.name, limit: 50, offset: dry.offset }), "replays");
        if (S.pr !== pr) { pr.busy = false; return; }
        if (!r.ok) { pr.error = r.error || "No answer."; break; }
        dry.offset += r.replays.length;
        dry.more = !!r.more && r.replays.length > 0;
        dry.buf = r.replays.filter((x) => prPlayed(x, dry.name) && !pr.list.some((y) => y.id === x.id));
        continue;
      }
      const next = pr.from.filter((f) => f.buf.length).sort((a, b) => b.buf[0].created - a.buf[0].created || b.buf[0].id - a.buf[0].id)[0];
      if (!next) break;
      pr.list.push(next.buf.shift());
    }
    pr.busy = false;
    draw();
    const b = keys && S.pr === pr && document.getElementById("prMore");
    if (b) b.focus();
  }
  function adminHtml() {
    if (!S.me || !S.me.admin) return "";
    const reps = S.adminReports;
    return `<div class="panel"><div class="panel-head"><span class="panel-title">Admin</span><span class="tag gold">You're an admin</span></div><div class="panel-body">
      <div class="lbl">A notice before maintenance (every launcher shows it, and every open lobby)</div>
      <div class="row" style="gap:8px; flex-wrap:wrap"><input type="text" id="noticeText" placeholder="What's happening" maxlength="300" value="${esc(S.noticeText || "")}" style="flex:1; min-width:220px">
        <select id="noticeMinutes">${[0, 5, 10, 15, 30, 60].map((m) => `<option value="${m}" ${+S.noticeMinutes === m ? "selected" : ""}>${m ? "in " + m + " minutes" : "no time"}</option>`).join("")}</select>
        <button type="button" class="btn" id="noticeSend">Send</button><button type="button" class="btn ghost" id="noticeClear">Take it away</button></div>
      <div class="lbl" style="margin-top:14px">Reports</div>
      ${!reps ? (S.reportsError ? failState(S.reportsError, "The reports", "reports") : listState("loading", "Looking for reports…")) : !reps.length ? listState("empty", "No open reports", "New reports show here.")
        : reps.map((r) => `<div class="report"><b>${nameIn(r.by)}</b> reported ${nameLink(r.about)} <span class="faint">${esc(when(r.created))}${r.context ? " · " + esc(r.context) : ""}</span><div data-no-i18n>${esc(r.reason)}</div>${r.chat ? `<pre class="report-chat">${esc(r.chat)}</pre>` : ""}<button type="button" class="btn ghost tiny" data-repdone="${r.id}">Done</button></div>`).join("")}
      <p class="faint" style="font-size:12.5px; margin-top:10px">Maps waiting for you are on the Maps page, under Map vault.</p></div></div>`;
  }
  async function loadMe() {
    if (!Api.onlineMe || !S.online || !S.online.user) return;
    const r = await Api.onlineMe();
    if (!r.ok) return;
    const changed = JSON.stringify([r.admin, r.rating, r.rated]) !== JSON.stringify(S.me ? [S.me.admin, S.me.rating, S.me.rated] : null);
    const nameWas = JSON.stringify([S.online.user, S.me && S.me.name_from]);
    S.me = r;
    accountNamed(r.user);
    if (S.view === "settings" && nameWas !== JSON.stringify([S.online.user, r.name_from])) render();
    if (r.admin && S.view === "players" && !S.adminReports) loadReports();
    if (changed && ["players", "maps"].includes(S.view)) render();
    drawUserChip();
  }
  // (0.18.5, the release checks: the page asks with no search as it opens and with the typed one 300 ms later; the first
  // answer could come back last and put the whole list over the search's, "No player found". Each ask is numbered and
  // only the latest one's answer is taken.)
  let playersAsked = 0, vaultMapsAsked = 0, vaultAsked = 0;
  async function loadPlayers() {
    if (!Api.onlinePlayers || !S.online || !S.online.user) return;
    const n = ++playersAsked;
    const r = await askList(Api.onlinePlayers(S.playerSearch || ""), "players");
    if (n !== playersAsked) return;  // (a later ask is under way: its answer is the one shown)
    // (0.17.0-test.2: no answer keeps the list it had, and says so when it had none)
    S.playersError = r.ok ? "" : r.error || "No answer.";
    if (r.ok) S.players = r.players;
    if (S.view === "players") render();
  }
  async function loadProfile() {
    const name = S.profile;
    if (!name || !Api.onlinePlayer) return;
    const r = await Api.onlinePlayer(name).catch((e) => ({ ok: false, error: String(e) }));
    if (S.profile !== name) return;
    S.profileData = r.ok ? r : { error: r.error || "No answer." };
    if (r.ok) prStart(r);
    if (S.view === "players") render();
  }
  function openProfile(name) {
    const view = $("#view"), again = S.view === "players" && S.profile === name && S.profileData && !S.profileData.error;
    if (!again) {
      const log = $("#chatLines");
      S.back.push({ view: S.view, top: view.scrollTop, inner: scrollsIn(view), chat: lobbyChatAt(), up: !!log && log.scrollHeight - log.scrollTop - log.clientHeight >= 48, rp: S.rp, profile: S.profile, profileData: S.profileData, pr: S.pr });
      if (S.back.length > 20) S.back.shift();
      Object.assign(S, { profile: name, profileData: null, pr: null, reportFor: null });
    }
    if (S.view !== "players") return go("players", {});
    closeChatMenu();
    S.rp = null;
    render();
    view.scrollTop = 0;
    if (!again) loadProfile();
  }
  // (TODO 294) From a player's page back to where it was opened: the page as it was left, its lists' places too
  const BACK_TO = { campaign: "Back to the campaign", home: "Back to Home", replays: "Back to the replays", chat: "Back to the chat", survival: "Back to Reforged Survival", settings: "Back to Settings", players: "Back to the players" };
  function backHtml() {
    const at = S.back[S.back.length - 1];
    if (!at) return "";
    const to = at.view === "players" && at.profile ? `Back to ${esc(at.profile)}` : at.view === "multiplayer" ? (inLobby() && !S.mpBrowse ? "Back to the lobby" : "Back to the games") : BACK_TO[at.view] || "Back";
    return `<button type="button" class="btn" id="goBack">${to}</button>`;
  }
  function goBack() {
    const at = S.back.pop(), view = $("#view");
    if (!at) return;
    if (at.view === "players") Object.assign(S, { profile: at.profile, profileData: at.profileData, pr: at.pr, reportFor: null });
    go(at.view, at);
    view.scrollTop = at.top;
    restoreScrolls(view, at.inner);
    if (at.chat) lobbyChatTo(at.chat);
  }
  async function loadReports() {
    if (!S.me || !S.me.admin) return;
    const r = await askList(Api.onlineAdmin("reports", {}), "reports");
    S.reportsError = r.ok ? "" : r.error;  // (no answer is not "No open reports")
    if (r.ok) S.adminReports = r.reports;
    if (S.view === "players") render();
  }
  function toggleMuteName(name) {
    const i = S.mutedNames.indexOf(name);
    if (i >= 0) S.mutedNames.splice(i, 1);
    else S.mutedNames.push(name);
    store.set("mutedNames", S.mutedNames);
    if (Api.setMuted) Api.setMuted(S.mutedNames);  // (0.13.0: in battle too)
    toast(i >= 0 ? `${name}'s lines show in your lobby chat again.` : `${name}'s lines are hidden in your lobby chat and in battle, on this PC.`, 3500);
    render();
  }
  async function sendReport() {
    const text = (S.reportText || "").trim();
    if (text.length < 3) return toast("Say what happened.", 3000);
    const r = await Api.onlineReport(S.reportFor, text);
    toast(r.ok ? "Reported: an admin will look at it." : plainError(r.error, "Not sent."), 5000);
    if (r.ok) { S.reportFor = null; S.reportText = ""; render(); }
  }
  async function adminDo(action, body) {
    const r = await Api.onlineAdmin(action, body);
    toast(r.ok ? (action === "notice" ? (body.clear ? "The notice is taken away." : "The notice is out: every launcher shows it within a minute.") : "Done.") : plainError(r.error, "That didn't work."), 4500);
    if (action === "report-done") loadReports();
    if (["mute", "ban", "unban"].includes(action) && S.profile) { S.profileData = null; render(); loadProfile(); }
    if (action === "notice" && r.ok) { S.noticeText = ""; pollNotice(); }
  }

  // The connection test: the server's API timed, twenty trips to the relay (round trips, losses), a verdict and advice
  // (0.23.8, TODO 52: every relay's result beside the best one's)
  const relayName = (id) => id === "" ? tr("Main relay (USA)") : id === "moscow" ? tr("Moscow relay") : id;
  function netCardHtml() {
    if (!Api.netTest) return "";
    const n = S.netCheck;
    const st = S.status && S.status.ok ? S.status : null;
    const result = !n ? `<span class="faint">Test it before you host: twenty trips to each of the game's relays.</span>` : n.busy ? `<span class="faint">Testing…</span>` : !n.ok ? `<span class="tag warn">Failed</span> <span class="faint">${esc(plainError(n.error, "The test could not be run. Try again in a moment."))}</span>`
      : `<span class="tag ${n.verdict === "good" ? "accent" : n.verdict === "fair" ? "gold" : "warn"}">${n.verdict === "good" ? "Good" : n.verdict === "fair" ? "Fair" : "Poor"}</span>
         <span class="muted" style="font-size:13px">${n.relay.back ? `${n.relay.median} ms to the relay · ${Math.round(n.relay.loss)}% lost · ${n.relay.jitter} ms jitter` : "the relay didn't answer"}</span>
         ${(n.relays || []).length > 1 ? n.relays.map((x) => `<div class="faint" style="font-size:12.5px; margin-top:4px">${esc(relayName(x.id))}: <span>${x.back ? `${x.median} ms · ${Math.round(x.loss)}% lost` : "no answer"}</span></div>`).join("") + `<div class="faint" style="font-size:12.5px; margin-top:4px">A game goes over the relay that suits all its players best.</div>` : ""}
         ${(n.advice || []).map((a) => `<div class="faint" style="font-size:12.5px; margin-top:4px">${esc(a)}</div>`).join("")}`;
    return `<div class="net-card"><div class="row" style="justify-content:space-between; gap:12px; flex-wrap:wrap; align-items:flex-start"><div style="flex:1; min-width:240px"><div class="lbl">Your connection</div>${result}</div>
      <div class="row" style="gap:8px">${S.hostCheck ? `<button type="button" class="btn mag" id="onHostAnyway">Host anyway</button>` : ""}<button type="button" class="btn" id="netTest" ${n && n.busy ? "disabled" : ""}>Test my connection</button></div></div>
      ${st ? `<div class="faint" style="font-size:12px; margin-top:8px">The server: ${st.online} online · ${st.lobbies} lobb${st.lobbies === 1 ? "y" : "ies"} · ${st.games_running} battle${st.games_running === 1 ? "" : "s"} under way${st.live ? ` · ${st.live} live` : ""}</div>` : ""}</div>`;
  }
  async function runNetTest() {
    if (!Api.netTest) return null;
    S.netCheck = { busy: true };
    drawOnline(true);
    const r = await Api.netTest();
    S.netCheck = Object.assign(r, { at: Date.now() });
    drawOnline(true);
    return r;
  }

  // Live games: watched a few minutes behind (the server's delay), in the game's replay player as the file grows
  function liveHtml() {
    const l = S.live;
    // (said here too, but not beside the same words about the replays)
    if (S.liveError && !(l && l.length) && !(S.vaultError && !S.vault)) return `<div class="row live-fail" role="alert" style="gap:10px; margin-bottom:12px; flex-wrap:wrap"><span>The live games could not be loaded.</span> <span class="faint">${coded(S.liveError) ? esc(Problems.errLine(S.liveError)) : esc(plainError(S.liveError, "Try again in a moment."))}</span> <button type="button" class="btn tiny" data-retry="live">Try again</button></div>`;
    if (!l || !l.length) return "";
    const canWatch = buildNo() >= 35;
    return `<div style="margin-bottom:12px"><div class="lbl">Live games <span style="text-transform:none; letter-spacing:0">(${S.liveDelay ? Math.round(S.liveDelay / 60) + " minutes" : "a few minutes"} behind, so watching tells nobody what the other side is doing now)</span></div>
      <table class="slots"><tbody>${l.map((g) => { const gm = mapOf(g.map); return `<tr><td><b data-no-i18n>${esc(g.name)}</b><br><span class="faint" style="font-size:12px">${namesIn(g.players)} · on ${esc(gm ? gm.name : g.map)} · ${Math.max(1, Math.round(g.seconds / 60))} min${g.ended ? " · ended" : ""}</span></td>
        <td style="text-align:right">${!canWatch ? `<span class="tag soon" title="Watching live needs game build ui-35 or later">Update to watch</span>` : g.watchable ? `<button type="button" class="btn primary" data-live="${esc(g.game)}">Watch live</button>` : `<span class="faint" style="font-size:12px">Watchable in a few minutes</span>`}</td></tr>`; }).join("")}</tbody></table></div>`;
  }
  // (TODO 285: no answer keeps the list it had, and says so when it had none; until then the Live tab stayed at "Looking for live games…")
  function liveTake(l) {
    S.liveError = l.ok ? "" : l.error;
    if (l.ok) { S.live = l.live; S.liveDelay = l.delay || 0; }
  }
  async function refreshLive() {
    if (!Api.onlineLive || !S.online || !S.online.user) return;
    S.liveAt = Date.now();
    const [l, st] = await Promise.all([askList(Api.onlineLive(), "live"), Api.onlineStatus ? Api.onlineStatus().catch(() => null) : null]);
    const changed = JSON.stringify([l, st && st.online, st && st.lobbies, st && st.games_running]) !== S.liveKey;
    S.liveKey = JSON.stringify([l, st && st.online, st && st.lobbies, st && st.games_running]);
    const shown = liveHtml();
    liveTake(l);
    S.status = st;
    if (S.view === "replays" && shown !== liveHtml()) render();
    if (!changed) return;
    if (S.view === "multiplayer") { drawOnline(false); drawLobbyGames(); }
  }
  async function watchLive(game) {
    toast("Fetching the live game…", 4000);
    const got = await Api.onlineLiveWatch(game, (onlineEngine() || {}).id || S.engine);
    if (!got.ok) return toast(plainError(got.error, "It can't be watched."), 7000);
    if (!(await filesForReplay(got.file))) return;
    const res = await Api.launch({ engine: got.engine, kind: "replay", replay: got.file, game_build: await gameForReplay(got.file), live: true, fullscreen: S.fullscreen, size: S.size });
    toast(res.ok ? "Opening the live game: it plays as it comes in, a few minutes behind." : "Could not open it: " + plainError(res.error, "try again in a moment."), res.ok ? 5000 : 7000);
  }

  // Rehost: a battle set up as a replay's was (its map, options, mods, armies), on the Skirmish page: launched there, or
  // hosted online from Multiplayer (a lobby starts as the Skirmish page is). Other players' armies become open starts.
  async function rehost(file) {
    if (!Api.replaySetup) return;
    const r = await Api.replaySetup(file);
    if (!r.ok) return toast("That replay couldn't be read: " + plainError(r.error, "try again in a moment."), 6000);
    await filesForReplay(file, true);  // (0.23.11: its map, generated or the vault's, and its mods; what can't be had is named below)
    const m = mapOf(r.map);
    S.map = r.map;
    const known = new Set(D.options.map((o) => o.key));
    // (0.23.18: a battle played alone was Sandbox because it was alone: the player's own victory condition stays, or a battle
    // with an AI added would never end)
    const alone = (r.players || []).length < 2;
    for (const [k, v] of Object.entries(r.options || {})) if (known.has(k) && v != null && typeof v !== "object" && !(alone && k === "Victory")) S.options[k] = String(v);
    const players = (r.players || []).slice();
    const teams = players.map((p) => p.team);
    const ffa = new Set(teams).size === teams.length;
    const me = S.online && S.online.user;
    let mine = players.findIndex((p) => p.human && me && p.name === me);
    if (mine < 0) mine = players.findIndex((p) => p.human);
    const n = Math.max(2, m ? m.players : players.length);
    S.slots = Array.from({ length: n }, (_, i) => Object.assign(defaultSlot(i + 1), { kind: "open" }));
    players.forEach((p, k) => {
      const i = (p.spot >= 1 && p.spot <= n ? p.spot : k + 1) - 1;
      const s = S.slots[i];
      if (!s) return;
      s.faction = p.faction >= 1 && p.faction <= 4 ? p.faction : 0;
      s.team = ffa ? 0 : Math.max(0, Math.min(4, (p.team || 1) - 1));
      if (p.color >= 1 && p.color <= D.colors.length) s.color = p.color;
      if (k === mine) s.kind = "human";
      else if (!p.human && p.ai) Object.assign(s, { kind: "ai", ai: aiList(S.options.ReforgedMode).some((a) => a.key === p.ai) ? p.ai : M28.is(p.ai) ? m28Else(S.options.ReforgedMode) : defaultAI(S.options.ReforgedMode) });
      else s.kind = "open";
    });
    S.spectate = mine < 0;
    fitSlots();
    // (the replay's sim mods turned on, those this PC has; the others named)
    const want = (r.mods || []).map((x) => x.uid);
    const refused = await simModsTo(want);
    const missing = want.filter((u) => !S.mods.some((x) => x.uid === u)).map((u) => ((r.mods || []).find((x) => x.uid === u) || {}).name || u);
    save();
    go("play");
    const mapOff = !m && (await sharedOff("maps", [r.map])).length;
    const modOff = missing.length ? (await sharedOff("mods", want.filter((u) => !S.mods.some((x) => x.uid === u)))).length : 0;
    toast(`${m ? "" : `You don't have its map (${r.map}): get it from the Map vault first. ${mapOff ? OFF_MAP + " " : ""}`}Set up as the replay was${missing.length ? `; you don't have the mods ${missing.join(", ")}` : ""}. ${modOff ? (missing.length > 1 ? "Some are in the shared folder, which is switched off (Mod Vault, Installed)." : OFF_MOD) + " " : ""}Launch it here, or host it online from Multiplayer.`, 8000);
    if (refused.length) toast(refusedText(refused), 8000);
  }
  // The sim mods of the battles started here turned on or off, as a replay or a saved setup has them. One that does not work with this
  // game stays off (TODO 156); the names of those are given back
  async function simModsTo(want) {
    const refused = [];
    for (const x of S.mods.filter((y) => !y.builtin && !y.ui_only && y.selectable !== false)) {
      const on = want.includes(x.uid);
      if (on === !!x.enabled || !Api.setMod) continue;
      const res = await Api.setMod(x.uid, on);
      if (res.ok) x.enabled = on; else if (res.broken) refused.push(x.name);
    }
    return refused;
  }
  const refusedText = (names) => `Left off, not working with this game: ${names.join(", ")}.`;
  async function rehostVault(id) {
    toast("Fetching the replay…", 3000);
    const got = await Api.onlineReplayGet(id, (onlineEngine() || {}).id || S.engine);
    if (!got.ok) return toast("Could not fetch it: " + plainError(got.error, "try again in a moment."), 6000);
    return rehost(got.file);
  }
  function searchVault() {
    const v = (id) => ($(id) ? $(id).value.trim() : "");
    S.vaultFilter = { q: v("#vfQ"), player: v("#vfPlayer"), map: v("#vfMap"), days: +v("#vfDays") || 0, min_minutes: +v("#vfMin") || 0, scope: S.vaultFilter.scope === "online" ? "online" : "mine", from: v("#vfFrom"), to: v("#vfTo"), page: 0 };
    store.set("vaultFilter", S.vaultFilter);
    S.vault = null;
    render();
    loadVault();
  }
  // (replays1) Mine / All online games, and the pages of the second
  function vaultScope(scope, page) {
    S.vaultFilter = Object.assign({}, S.vaultFilter, { scope: scope === "online" ? "online" : "mine", page: Math.max(0, page | 0) });
    store.set("vaultFilter", S.vaultFilter);
    S.vault = null;
    S.vaultMore = false;
    render();
    loadVault();
  }

  // The map vault: community maps, each shared by its author or with their leave, each looked at by an admin first
  function mapVaultView(tabs) {
    const list = S.vaultMaps;
    const admin = S.vaultAdmin;
    // (0.23.11, a player's wish) by players, as the map picker counts them, and by size: the longer side ("20x20", in km)
    const vf = S.vmFilter, kmOf = (v) => Math.max(0, ...(String(v.size || "").match(/\d+/g) || []).map(Number));
    const shown = (list || []).filter((v) => (!vf.players || (vf.players === 8 ? v.players >= 8 : v.players === vf.players)) && (!vf.size || kmOf(v) === vf.size));
    const card = (v) => {
      // (TODO 253: only a copy of the player's own of that name, which is not the vault's: the vault's goes beside it)
      const hm = mapOf(v.folder), beside = !!(hm && hm.source === "yours" && !hm.ours && !hm.twice && window.VaultUpd && VaultUpd.state.checked && !VaultUpd.isVaultMap(hm.folder));
      const have = !!hm && !beside;
      const img = S.vaultPreviews[v.id];
      // (vault5) the vault's newer version of a map you got from it: Update (it replaces the old folder); another version of
      // it already installed: no second copy from here
      const up = window.VaultUpd ? VaultUpd.updateFor("map", v.id) : null;
      const other = !have && !beside && !up && window.VaultUpd ? VaultUpd.installedFamily(v.folder) : "";
      return `<div class="vault-map panel"><div class="vm-img">${img ? `<img loading="lazy" src="${esc(img)}" alt="">` : `<div class="noimg"></div>`}</div>
        <div class="vm-body"><b data-no-i18n>${esc(v.name)}</b><div class="faint" style="font-size:12px"><span data-no-i18n>${esc(v.author)}</span> · ${v.players || "?"} players${v.size ? " · " + esc(v.size) + " km" : ""} · ${fileSize(v.bytes)} · ${v.downloads} download${v.downloads === 1 ? "" : "s"}</div>
          ${CVault.sharedLine(v)}
          ${v.description ? `<div style="font-size:12.5px; margin-top:4px" data-no-i18n>${esc(v.description)}</div>` : ""}
          <div class="row" style="gap:6px; margin-top:8px; flex-wrap:wrap">${CVault.statusTag(v)}${CVault.reportButton(v)}
            ${up ? `<button type="button" class="btn primary" data-vupd="${esc(VaultUpd.keyOf(up))}" title="You have ${esc(up.from)}: Update replaces it">Update</button>`
              : have ? `<span class="tag accent">You have it</span>`
              : other ? `<span class="tag" title="${esc(other)} is installed from the vault">You have another version</span>`
              : v.status === "approved" ? `${beside ? `<span class="tag" title="The vault's copy goes beside it: yours stays as it is">You have your own copy</span>` : ""}<button type="button" class="btn primary" data-vmget="${v.id}">Get it</button>` : ""}
            ${admin && v.status !== "approved" ? `<button type="button" class="btn" data-vmreview="${v.id}" data-status="approved">Approve</button>` : ""}${admin && v.status !== "rejected" ? `<button type="button" class="btn ghost" data-vmreview="${v.id}" data-status="rejected">Reject</button>` : ""}</div></div></div>`;
    };
    return `${tabs}<p class="ph-note">${CVault.introMaps()}</p>
      <div class="filters"><input type="search" autocomplete="off" id="vmSearch" placeholder="Search the vault" value="${esc(S.vaultMapSearch || "")}">
        <select id="vmPlayers" aria-label="How many players">${[0, 2, 4, 6, 8].map((k) => `<option value="${k}" ${S.vmFilter.players === k ? "selected" : ""}>${k ? k === 8 ? "8 players or more" : k + " players" : "Any number of players"}</option>`).join("")}</select>
        <select id="vmSize" aria-label="Map size">${[0, 5, 10, 20, 40, 81].map((k) => `<option value="${k}" ${S.vmFilter.size === k ? "selected" : ""}>${k ? k + " km" : "Any size"}</option>`).join("")}</select></div>
      ${CVault.panels("map")}
      ${!list ? (S.vaultMapsError ? failState(S.vaultMapsError, "The vault's maps", "vaultmaps") : listState("loading", "Looking in the map vault…"))
        : !list.length ? (S.vaultMapSearch ? listState("empty", "No map matches", "Try another name.") : listState("empty", "No maps in the vault yet", CVault.canShare() ? "Share a map you made, or one whose author allows it, from the Installed tab." : "Maps will show here once the Reforged team has added some."))
        : !shown.length ? listState("empty", "No map matches", "Try another size or number of players.")
        : `<div class="vault-grid">${shown.map(card).join("")}</div>`}`;
  }
  // [B1] (0.18.5) The maps in the player's maps folder that the game couldn't play, each with what to do (the launcher's
  // own map check, main.rs maps_check: a zip it won't unpack, a map in a folder inside a folder it couldn't move up, a
  // map whose files aren't there)
  function mapProblemsHtml() {
    const list = S.mapProblems || [];
    if (!list.length) return "";
    return `<div class="panel" id="mapProblems" style="margin-bottom:14px; border-color:var(--warn)"><div class="panel-head"><span class="panel-title">Maps on this PC the game can't use (${list.length})</span></div><div class="panel-body">
      <table class="slots"><tbody>${list.map((p) => `<tr data-mapproblem="${esc(p.folder)}"><td style="vertical-align:top; width:30%"><b data-no-i18n>${esc(p.folder)}</b></td><td><div>${esc(p.problem || "")}</div><div class="faint" style="font-size:12.5px">${esc(p.fix || "")}</div></td></tr>`).join("")}</tbody></table>
      <p class="faint" style="font-size:12.5px; margin:10px 0 0">A map's folder holds its _scenario.lua, _save.lua, _script.lua and .scmap files, straight inside Reforged's maps folder (Open maps folder).</p></div></div>`;
  }
  // [B1] (0.18.5, a player's report: a map dropped into the maps folder never showed) The maps folder looked at again:
  // at the start, when the window comes back to the front, and when Maps or Skirmish opens. A change since the map list
  // was made (a map added, removed, a zip dropped in) makes the list again, at once; what the launcher did to the folder
  // (a zip unpacked, a map moved up out of a folder too deep) is said.
  // (fix-launcher2, item 25) `settle`: the lobby page's own look (below), which waits for a folder that has stopped changing
  let mapsChecking = null, mapsCheckedAt = 0;
  function checkMaps(force, settle) {
    if (!Api.mapsCheck) return Promise.resolve();
    if (mapsChecking) return mapsChecking;
    if (!force && Date.now() - mapsCheckedAt < 2500) return Promise.resolve();
    mapsChecking = (async () => {
      try {
        const r = await Api.mapsCheck(settle);
        if (!r || !r.ok) return;
        const before = JSON.stringify(S.mapProblems || []);
        S.mapProblems = r.problems || [];
        if (r.changed) {
          const had = new Set(S.maps.map((m) => m.folder));
          S.maps = (await Api.maps()).sort((a, b) => a.name.localeCompare(b.name));
          const added = S.maps.filter((m) => !had.has(m.folder));
          const notes = (r.notes || []).slice();
          if (added.length) notes.unshift((added.length === 1 ? "New map: " : "New maps: ") + added.map((m) => m.name).join(", "));
          if (notes.length) toast(notes.join(" · "), 6000);
          if (!mapOf(S.map) && S.maps.length) S.map = S.maps[0].folder;
        }
        if ((r.changed || before !== JSON.stringify(S.mapProblems)) && (S.view === "maps" || S.view === "play" || S.view === "home" || hosting())) render();
        // (fix-launcher2, item 25: an open lobby page drew its "You don't have this map" from the list as it was; now it is
        // drawn again when the list changed, and the lobby's own map is said to be found)
        else if (r.changed && S.view === "multiplayer" && inLobby() && !S.mpBrowse) {
          const lm = S.online.lobby.setup && S.online.lobby.setup.map;
          if (lm && mapOf(lm) && S.lobbyMapMissing === lm) { S.lobbyMapMissing = null; toast(`Found the lobby's map: ${mapOf(lm).name}`, 4000); }
          redrawLobby();
        }
      } finally {
        mapsCheckedAt = Date.now();
        mapsChecking = null;
      }
    })();
    return mapsChecking;
  }
  // (fix-launcher2, item 25: "a map copied in shows as missing until reload") While a lobby is open and its map is not on the
  // list (not a generated one: those are made from their name), the maps folder is looked at again every 3 seconds. The look is
  // cheap (the folder's listing against the one the list was made from; the list is made again only when it differs, and then
  // only once the folder has stayed the same for two looks, so a map still being copied in is not touched half done). A copy
  // the launcher itself is fetching from the vault is not waited for here. Coming back to the window looks at once (focus).
  function lobbyMapWatch() {
    const l = S.online && S.online.lobby, st = l && l.setup;
    lobbyMapFiles();
    if (!st || !st.map || isGen(st.map) || l.campaign) { S.lobbyMapMissing = null; return; }
    if (mapOf(st.map)) return;
    S.lobbyMapMissing = st.map;
    if (S.needHow && S.needHow.map === "vault") return;
    if (Date.now() - (S.lobbyMapAt || 0) < 3000) return;
    S.lobbyMapAt = Date.now();
    checkMaps(false, true);
  }
  function ownMapsHtml() {
    if (!Api.vaultMapShare || !(S.online && S.online.user)) return "";
    // (TODO 253: not those the vault gave; TODO 268: one the player put in Reforged's own folder is his)
    const own = S.maps.filter((m) => m.source === "yours" && !(m.ours && (m.generated || (window.VaultUpd && VaultUpd.isVaultMap(VaultUpd.mapKey(m))))));
    // (vault3: players' uploads are off on the server for now; 0.22.1: every signed-in player is told, also one with no maps of their own)
    if (window.CVault && !CVault.canShare()) return CVault.soonLine();
    if (!own.length) return "";
    return `<details class="more" style="margin-bottom:14px" ${S.share ? "open" : ""}><summary>Share one of your own maps to the map vault (${own.length} on this PC)</summary>
      <table class="slots" style="margin-top:10px"><tbody>${own.map((m) => `<tr><td><b data-no-i18n>${esc(m.name)}</b> <span class="faint" style="font-size:12px"><span data-no-i18n>${esc(m.folder)}</span> · ${m.players} players</span></td><td style="text-align:right"><button type="button" class="btn ghost tiny" data-share="${esc(m.folder)}">Share</button></td></tr>`).join("")}</tbody></table></details>`;
  }
  // (vault5, 0.22.3) A map of the Installed tab: where it came from, its Update (a newer version in the vault) and Remove
  // (only for what the vault gave: a map you put there yourself is not the launcher's to delete)
  function installedMapCard(m) {
    const fromVault = !!(window.VaultUpd && VaultUpd.isVaultMap(VaultUpd.mapKey(m)));
    const up = window.VaultUpd ? VaultUpd.updateOfInstalled("map", VaultUpd.mapKey(m)) : null;
    return `<div class="map-card inst" title="${esc(m.name)}" data-instmap="${esc(m.folder)}">
      ${m.preview ? `<img loading="lazy" src="${esc(preview(m))}" alt=""${picAttrs(m)}>` : `<div class="noimg${dieCls(m.folder, m)}"></div>`}
      <div class="mc"><div class="mn" data-no-i18n>${esc(m.name)}</div><div class="mm">${m.players} players · ${m.km} km · ${fromVault ? `<span>From the vault</span>` : ""}${fromVault && (m.ours || m.twice) ? "" : `${fromVault ? " · " : ""}<span style="color:var(--mag)">${m.twice ? mapWhose(m) : m.ours ? "In Reforged's folder" : "In the shared folder"}</span>`}${m.generated ? ` · <span class="gen-mark">Generated</span>` : ""}</div>
        ${up ? `<div class="mm" style="color:var(--gold, #e8b84a)">${esc(up.from)} → ${esc(up.to)}</div>` : ""}
        <div class="row" style="gap:6px; margin-top:6px; flex-wrap:wrap">${up ? `<button type="button" class="btn primary tiny" data-vupd="${esc(VaultUpd.keyOf(up))}">Update</button>` : ""}${!m.ours && !m.twice && !m.generated ? toOursBtn("maps", m.folder) : ""}${fromVault && m.ours ? `<button type="button" class="btn ghost tiny" data-vmremove="${esc(VaultUpd.mapKey(m))}" title="Taken off this PC: the vault has it whenever you want it again">Remove</button>`
          : !m.ours && sharedOld("maps", m.folder) ? `<button type="button" class="btn ghost tiny" data-vmremove="${esc(m.folder)}" title="${SHARED_REMOVE}">Remove</button>` : ""}</div>${mapCopiesHtml(m)}</div></div>`;
  }
  // (TODO 215) Back from the game: a mod the game's log names since (it was left out, or it stopped the start) is told at once, by its
  // name; until now the player found it only on the Installed tab. Asked only while a mod of the player's own is on, here or in the lobby.
  let brokenAsked = 0;
  async function tellBrokenMods() {
    const inUse = (m) => !m.builtin && (m.enabled || (inLobby() && (S.online.lobby.setup.mods || []).some((x) => x.uid === m.uid)));
    if (Date.now() - brokenAsked < 3000 || !S.mods.some(inUse)) return;
    brokenAsked = Date.now();
    const was = modsSwitched, mods = await Api.mods().catch(() => null);
    if (!mods || was !== modsSwitched) return;
    const knew = new Set(S.mods.filter((m) => m.broken && m.broken.seen).map((m) => m.uid));
    const now = mods.filter((m) => m.broken && m.broken.seen && !knew.has(m.uid) && inUse(m));
    if (JSON.stringify(mods) !== JSON.stringify(S.mods)) { S.mods = mods; drawMods(); if (S.view === "mods") render(); }
    if (now.length) toast(`Not working with this game: ${now.map((m) => m.name).join(", ")}. The Mod Vault's Installed tab says why.`, 10000);
  }
  // The Mod Vault opens: the community vault's list, the signed vault's, the mods folder read again, the updates asked for
  function enterMods() {
    if (window.CVault) CVault.enter("cmods");
    loadModVault();
    Api.mods().then((mods) => { if (JSON.stringify(mods) !== JSON.stringify(S.mods)) { S.mods = mods; if (S.view === "mods") render(); } });
    if (Api.modsHidden) Api.modsHidden().then((h) => { const k = JSON.stringify(h); if (k !== JSON.stringify(S.modsHidden || [])) { S.modsHidden = h; if (S.view === "mods") render(); } }).catch(() => {});
    loadShared();
    if (window.VaultUpd) VaultUpd.check(true);
  }
  async function removeVaultMap(key) {
    const folder = key.replace(/^reforged:/, ""), m = mapOf(folder);
    const r = await Api.vaultMapRemove(key).catch((e) => ({ ok: false, error: String(e) }));
    toast(r.ok ? `${m ? m.name : folder} is removed. The vault has it whenever you want it again.` : plainError(r.error, "Not removed."), 6000);
    S.maps = (await Api.maps()).sort((a, b) => a.name.localeCompare(b.name));
    if (!mapOf(S.map) && S.maps.length) S.map = S.maps[0].folder;
    if (window.VaultUpd) await VaultUpd.check(true);
    render();
  }
  // ---- (TODO 268) Reforged's own folders are the normal place for mods and maps; the folders beside them are shared with other game
  // clients, only read, and used while their switch is on (folders.rs). kind: "mods" or "maps" ----
  // (TODO 273: what an earlier launcher put in a shared folder, unchanged since, has its Remove there)
  const sharedOld = (kind, folder) => !!(window.VaultUpd && VaultUpd.sharedRemovable(kind, folder));
  const SHARED_REMOVE = "An earlier Reforged launcher put it in the shared folder. Removed, it is gone for other game clients too.";
  const sharedOf = (kind) => (S.shared || {})[kind] || null;
  const plural = (n, one, many) => (n === 1 ? `1 ${one}` : `${n} ${many}`);
  async function loadShared() {
    if (!Api.sharedFolders) return;
    if (window.VaultUpd) VaultUpd.askShared();
    const r = await Api.sharedFolders().catch(() => null);
    if (!r || JSON.stringify(r) === JSON.stringify(S.shared)) return;
    S.shared = r;
    if (S.view === "maps" || S.view === "mods") render();
  }
  function foldersHtml(kind) {
    const f = sharedOf(kind);
    if (!f) return "";
    const mods = kind === "mods", ask = S.sharedAsk && S.sharedAsk.kind === kind ? S.sharedAsk : null;
    const both = (n) => (mods ? (n === 1 ? "1 mod is in both folders, and the shared folder's copy is used now. Reforged's copy will be used instead." : `${n} mods are in both folders, and the shared folder's copies are used now. Reforged's copies will be used instead.`)
      : n === 1 ? "1 map is in both folders, and the shared folder's copy is used now. Reforged's copy will be used instead." : `${n} maps are in both folders, and the shared folder's copies are used now. Reforged's copies will be used instead.`);
    const word = (n) => (mods ? plural(n, "mod is", "mods are") : plural(n, "map is", "maps are"));
    const askBox = !ask ? "" : `<div class="own-ask" id="${kind}SharedAsk" role="alert">${[ask.count ? `${word(ask.count)} only in the shared folder and will no longer be used.${ask.launchers ? (ask.launchers === 1 ? " The launcher itself put 1 of them there earlier." : ` The launcher itself put ${ask.launchers} of them there earlier.`) : ""}` : "", ask.swapped ? both(ask.swapped) : "", ask.generated ? `${ask.generated === 1 ? "1 generated map in the shared folder will no longer be listed." : `${ask.generated} generated maps in the shared folder will no longer be listed.`} A battle or replay that needs one makes it again from its name.` : ""].filter(Boolean).map((t, i) => `<p>${t}${i ? "" : " Nothing is deleted."}</p>`).join("")}
        <div class="row">${ask.launchers ? `<button type="button" class="btn primary" data-sharedoff="copy" ${ask.busy ? "disabled" : ""}>${ask.busy ? "Copying…" : ask.launchers === 1 ? "Copy it to Reforged's folder and turn off" : `Copy those ${ask.launchers} to Reforged's folder and turn off`}</button>` : ""}
          <button type="button" class="btn" data-sharedoff="off" ${ask.busy ? "disabled" : ""}>Turn it off</button><button type="button" class="btn ghost" data-sharedoff="no" ${ask.busy ? "disabled" : ""}>Cancel</button></div></div>`;
    return `<div class="own-folders" id="${kind}Folders">
      <p id="${kind}WhereOwn"><span>${mods ? "Reforged's mods folder, for the mods you download and those you put there yourself:" : "Reforged's maps folder, for the maps you download and those you put there yourself:"}</span> <span class="path" data-no-i18n>${esc(f.own)}</span></p>
      <label class="check"><input type="checkbox" data-sharedsw="${kind}" ${f.on ? "checked" : ""} ${ask && ask.busy ? "disabled" : ""}> <span>${mods ? "Also use the mods in the shared folder" : "Also use the maps in the shared folder"}</span></label>
      <p class="faint" id="${kind}Where"><span>${mods ? "Other game clients put their mods there too. Reforged only reads that folder." : "Other game clients put their maps there too. Reforged only reads that folder."}</span>${mods && !f.on ? ` <span>While this is off, its UI mods don't load either, also those you turned on in the game's own Mods menu.</span>` : ""}${f.on && window.VaultUpd && VaultUpd.state.shared[kind].length ? ` <span>What an earlier Reforged launcher put there can still be removed here.</span>` : ""}</p>
      <p class="faint"><span>The shared folder:</span> <span class="path" data-no-i18n>${esc(f.shared)}</span></p>
      ${Api.openFolder ? `<div><button type="button" class="btn ghost tiny" data-folder="shared-${kind}">Open the shared folder</button></div>` : ""}${askBox}</div>`;
  }
  async function sharedPressed(kind) {
    const f = sharedOf(kind);
    if (!f || (S.sharedAsk && S.sharedAsk.busy)) return render();
    if (!f.on) return sharedSwitch(kind, true);
    const r = await Api.sharedAbout(kind).catch((e) => ({ ok: false, error: String(e) }));
    if (r.ok && !r.count && !r.swapped && !r.generated) return sharedSwitch(kind, false);
    if (!r.ok) { render(); return toast(plainError(r.error, "Not saved"), 6000); }
    S.sharedAsk = { kind, count: r.count, launchers: r.launchers, swapped: r.swapped, generated: r.generated, busy: false };
    render();
  }
  async function sharedAnswer(how) {
    const a = S.sharedAsk;
    if (!a || a.busy) return;
    if (how === "no") { S.sharedAsk = null; return render(); }
    a.busy = true;
    render();
    if (how === "copy") {
      const r = await Api.sharedCopy(a.kind).catch((e) => ({ ok: false, error: String(e) }));
      // (one that couldn't be copied: the folder stays on, and why is said)
      const bad = r.ok ? r.failed || [] : null;
      if (!r.ok || bad.length) {
        S.sharedAsk = null;
        await sharedReread(a.kind);
        return toast(r.ok ? `Not copied: ${bad.map((x) => x.name).join(", ")}. ${plainError(bad[0].why, "")} The shared folder is still used.` : plainError(r.error, "Not copied."), 10000);
      }
    }
    await sharedSwitch(a.kind, false, how === "copy" ? a.launchers : 0);
  }
  async function sharedSwitch(kind, on, copied) {
    const r = await Api.sharedUse(kind, on).catch((e) => ({ ok: false, error: String(e) }));
    if (window.VaultUpd) VaultUpd.askShared();
    S.sharedAsk = null;
    if (!r.ok) { render(); return toast(plainError(r.error, "Not saved"), 6000); }
    await sharedReread(kind);
    const mods = kind === "mods";
    toast(on ? (mods ? "The mods in the shared folder are used again." : "The maps in the shared folder are used again.")
      : `${copied ? `${plural(copied, mods ? "mod" : "map", mods ? "mods" : "maps")} copied. ` : ""}${mods ? "The mods in the shared folder are no longer used." : "The maps in the shared folder are no longer used."}`, 6000);
  }
  // (the lists as they are now; a lobby's map or mod that went with the folder is fetched as for anybody who hasn't got it)
  async function sharedReread(kind) {
    S.shared = await Api.sharedFolders().catch(() => S.shared);
    S.sharedHad = {};
    if (kind === "maps") {
      S.maps = (await Api.maps()).sort((a, b) => a.name.localeCompare(b.name));
      if (!mapOf(S.map) && S.maps.length) { S.map = S.maps[0].folder; fitSlots(); save(); }
      await checkMaps(true);
    } else {
      S.mods = await Api.mods();
      if (Api.modsHidden) S.modsHidden = await Api.modsHidden().catch(() => []);
      drawMods();
    }
    S.askedFor = "";
    if (window.VaultUpd) VaultUpd.check(true);
    render();
  }
  // One that only the shared folder has, copied to ours
  async function toOurs(kind, id, button) {
    if (button) button.disabled = true;
    const r = await Api.sharedCopy(kind, id).catch((e) => ({ ok: false, error: String(e) }));
    if (r.ok) await sharedReread(kind); else if (button) button.disabled = false;
    toast(r.ok ? "Copied. The one in the shared folder stays as it is." : plainError(r.error, "Not copied."), 6000);
  }
  const toOursBtn = (kind, id) => (Api.sharedCopy ? `<button type="button" class="btn ghost tiny" data-toours="${kind}" data-id="${esc(id)}" title="The one in the shared folder stays as it is">Copy to Reforged's folder</button>` : "");
  // Of these (maps' folders, mods' uids), those that lie in a shared folder that is switched off: a message about a missing one says so
  async function sharedOff(kind, ids) {
    const f = sharedOf(kind);
    if (!Api.sharedHas || !f || f.on || !ids.length) return [];
    return (await Api.sharedHas(kind, ids).catch(() => [])) || [];
  }
  const OFF_MAP = "It is in the shared folder, which is switched off (Map Vault, Installed).", OFF_MOD = "It is in the shared folder, which is switched off (Mod Vault, Installed).";
  // (the same for a page as it is drawn: asked once, drawn again with the answer)
  function inSharedOff(kind, id) {
    const f = sharedOf(kind), had = (S.sharedHad = S.sharedHad || {}), k = kind + "|" + id;
    if (!id || !f || f.on) return false;
    if (had[k] === undefined) { had[k] = false; sharedOff(kind, [id]).then((l) => { if (l.length && S.sharedHad === had) { had[k] = true; if (inLobby()) redrawLobby(); drawMods(); } }); }
    return had[k];
  }
  // The Mod Vault's Installed tab: the mods in Reforged's mods folder and in the shared one (the game's own built-in ones are not here), what
  // came from the vault, Update and Remove, the install box, and the folders the launcher can't use, with why
  // (TODO 193, 0.23.16) Each is switched on or off here, what is on is said first, sim and UI mods apart. (TODO 156) One that does not work
  // with this game is marked, with why (brokenmods.rs): off, it goes on only with two presses; on, it stays so until the player turns it off
  function installedModsHtml(own, vaultOk) {
    const hid = S.modsHidden || [];
    const sim = own.filter((m) => !m.ui_only && m.selectable !== false), ui = own.filter((m) => m.ui_only && m.selectable !== false), rest = own.filter((m) => m.selectable === false);
    // (with the game's own mods turned on in the mods window)
    const onSim = S.mods.filter((m) => !m.builtin && !m.ui_only && m.enabled), onUi = S.mods.filter((m) => !m.builtin && m.ui_only && m.enabled);
    const names = (list) => (list.length ? `<b data-no-i18n>${list.map((m) => esc(m.name)).join(", ")}</b>` : `<span class="faint">none</span>`);
    const sw = (m) => (m.broken && !m.enabled
      ? `<button type="button" class="btn ghost tiny" data-modanyway="${esc(m.uid)}">${S.modAnyway === m.uid ? "Press again to turn it on" : "Turn it on anyway"}</button><button type="button" class="btn" disabled>Off</button>`
      : `<button type="button" class="btn ${m.enabled ? "primary" : ""}" data-mod="${esc(m.uid)}" data-on="${m.enabled ? 0 : 1}" aria-pressed="${!!m.enabled}">${m.enabled ? "On" : "Off"}</button>`);
    const group = (title, note, list) => (list.length ? `<div class="im-group" data-imgroup="${esc(title)}"><div class="lbl">${title}${phCount(list.length)}</div>${note ? `<p class="faint">${note}</p>` : ""}${list.map(row).join("")}</div>` : "");
    const row = (m) => {
      const fromVault = !!(window.VaultUpd && VaultUpd.isVaultMod(m));
      const up = window.VaultUpd ? VaultUpd.updateOfMod(m) : null;
      return `<div class="mod-row" data-instmod="${esc(m.uid)}"><div><b data-no-i18n>${esc(m.name)}</b> <span class="faint" style="font-size:12px" data-no-i18n>v${esc(m.version)}${m.author ? " · " + esc(m.author) : ""}</span>${copiesOf(m).length > 1 ? "" : m.shipped ? ` <span class="tag accent">Comes with Reforged</span>` : m.ours ? ` <span class="tag accent">In Reforged's folder</span>` : ` <span class="tag">In the shared folder</span>`}${modMark(m)}${m.broken ? ` <span class="tag warn">Does not work here</span>` : ""}
        ${m.broken ? `<div class="mod-warn"><span>${esc(m.broken.why)}</span>${m.broken.seen ? ` <span>The game said so the last time it was on.</span>` : ""}${m.enabled ? ` <span>It is on: turn it off.</span>` : ""}</div>` : ""}
        ${fromVault ? `<div class="faint" style="font-size:12.5px">From the vault</div>` : ""}
        ${copiesHtml(m)}
        ${M28.OWN_UID.test(m.uid) && buildNo() >= M28.SINCE ? `<div class="faint" style="font-size:12.5px" data-m28-builtin="1">M28 is built in now: pick “AI: M28” for a slot, no mod is needed. Your own copy stays as it is; in a game with one of the built-in M28 AIs the game uses the built-in one.</div>` : ""}
        ${m.note ? `<div class="faint" style="font-size:12.5px"${m.shipped ? "" : " data-no-i18n"}>${esc(m.note)}</div>` : ""}
        ${up ? `<div class="mod-warn">${esc(up.from)} → ${esc(up.to)}: the vault has a newer version.</div>` : ""}</div>
        <div class="row im-act">${up ? `<button type="button" class="btn primary tiny" data-vupd="${esc(VaultUpd.keyOf(up))}">Update</button>` : ""}${m.selectable === false || !Api.setMod ? "" : sw(m)}${m.removable && !copiesOf(m).some((c) => c.ours) ? toOursBtn("mods", m.uid) : ""}${m.removable && Api.modRemove && copiesOf(m).some((c) => c.ours) ? `<button type="button" class="btn ghost tiny" data-modremove="${esc(m.uid)}" title="Reforged's copy: kept in mods-removed, beside its mods folder">Remove</button>`
          : m.removable && Api.modRemove && sharedOld("mods", m.folder) ? `<button type="button" class="btn ghost tiny" data-modremove="${esc(m.uid)}" title="${SHARED_REMOVE}">Remove</button>` : ""}</div></div>`;
    };
    const install = Api.modInstall ? `<div class="mod-install" style="margin-bottom:14px"><div class="lbl">Install a mod</div><div class="row" style="gap:8px"><input type="text" id="modPath" placeholder="Drop a mod's .zip or folder on this window, or paste its path here" style="flex:1"><button type="button" class="btn" id="modInstall">Install</button></div></div>` : "";
    return `<p class="ph-note">Switch your mods on and off here.${vaultOk ? "" : " Sign in on the Multiplayer page to see the Mod Vault."}</p>
      <div class="im-now" id="modsNow"><div><span class="lbl">Sim mods on now</span> ${names(onSim)}</div><div><span class="lbl">UI mods on now</span> ${names(onUi)}</div></div>
      ${foldersHtml("mods")}
      ${(S.modsAside || []).map((t) => `<div class="mod-warn" data-modaside="1">${esc(t)}</div>`).join("")}
      ${install}
      <p class="faint" id="modsRescanLine" role="status" aria-live="polite" style="font-size:12.5px; margin:0 0 10px"><span>${esc(S.modsRescanNote || "")}</span>${S.modsRescanNote && hid.length ? ` <span>${hid.length === 1 ? "1 folder can't be used (see below)." : `${hid.length} folders can't be used (see below).`}</span>` : ""}</p>
      ${hid.length ? `<div class="mod-missing" id="modsHiddenBox"><b>${hid.length === 1 ? "1 folder of your mods can't be used:" : `${hid.length} folders of your mods can't be used:`}</b>
        ${hid.map((h) => `<div><span data-no-i18n>${esc(h.folder)}</span><span>: </span><span>${esc(h.why)}</span></div>`).join("")}</div>` : ""}
      ${own.length ? group("Sim mods", "They change the battle. Those on here are in every skirmish you start; in an online lobby the host picks them.", sim) + group("UI mods", "They change only your own screen, in every game you start from here (online too), with any you turned on in the game's own Mods menu.", ui) + group("Others", "The game uses them by itself.", rest) : listState("empty", "No mods installed yet", vaultOk ? "Get one in the Mod vault tab, or put a mod's folder in Reforged's mods folder and press Look for new mods." : "Put a mod's folder in Reforged's mods folder, then press Look for new mods.")}`;
  }
  // (TODO 245) A mod that is here twice, in the player's folder and in Reforged's: which one the games started here use
  function copiesHtml(m) {
    if (copiesOf(m).length < 2) return "";
    return `<div class="faint" style="font-size:12.5px; margin-top:4px" data-modcopies="${esc(m.uid)}"><span>You have two copies.</span> ${copiesOf(m).map((c) => `<button type="button" class="btn tiny ${c.path === m.folder ? "primary" : "ghost"}" data-modcopy="${c.ours ? "reforged" : "mine"}" data-uid="${esc(m.uid)}" aria-pressed="${c.path === m.folder}" title="${esc(c.path)}">${c.ours ? "Reforged's copy" : "The shared folder's copy"} · v${esc(c.version)}</button>`).join(" ")} <span>An online game always uses the host's version.</span></div>`;
  }
  async function useModCopy(uid, which) {
    const r = await Api.modCopy(uid, which).catch((e) => ({ ok: false, error: String(e) }));
    if (!r.ok) return toast(plainError(r.error, "Not saved"), 6000);
    S.mods = await Api.mods();
    drawMods();
    render();
  }
  function shareFormHtml() {
    const f = S.share;
    if (!f) return "";
    const m = mapOf(f.folder) || {};
    return `<div class="panel" style="margin-bottom:16px"><div class="panel-head"><span class="panel-title">Share ${esc(m.name || f.folder)} to the map vault</span></div><div class="panel-body">
      <p class="muted" style="margin-top:0; font-size:13px">Only community maps go in the vault, and only where their author allows it. The original game's maps never do. An admin looks at each map before other players see it.</p>
      <div class="share-grid"><label class="lbl" for="shAuthor">Its author</label><input type="text" id="shAuthor" maxlength="60" value="${esc(f.author || "")}" placeholder="Who made the map">
        <span class="lbl">Leave to share it</span><div class="seg"><button type="button" data-shperm="author" class="${f.permission === "author" ? "on" : ""}">I made this map</button><button type="button" data-shperm="allowed" class="${f.permission === "allowed" ? "on" : ""}">Its author allows sharing it</button></div>
        ${f.permission === "allowed" ? `<label class="lbl" for="shNote">Where they allow it</label><input type="text" id="shNote" maxlength="300" value="${esc(f.note || "")}" placeholder="A link to their words, or their words">` : ""}
        <label class="lbl" for="shDesc">About it (optional)</label><input type="text" id="shDesc" maxlength="1000" value="${esc(f.description || "")}"></div>
      ${CVault.shareBlock(f, "map")}
      <div class="row" style="gap:8px; margin-top:12px"><button type="button" class="btn primary" id="shSend" ${f.busy || !f.terms || !f.rights ? "disabled" : ""}>${f.busy ? "Sending…" : "Share to the vault"}</button><button type="button" class="btn ghost" id="shCancel">Cancel</button></div></div></div>`;
  }
  async function loadVaultMaps() {
    if (!Api.vaultMaps || !S.online || !S.online.user) return;
    const n = ++vaultMapsAsked;  // (0.18.5: the map vault's search, as the players' above)
    const r = await askList(Api.vaultMaps(S.vaultMapSearch || ""), "maps");
    if (n !== vaultMapsAsked) return;
    // (0.17.0-test.2: no answer keeps the list it had, and says so on the page when it had none)
    S.vaultMapsError = r.ok ? "" : r.error || "No answer.";
    if (r.ok) { S.vaultMaps = r.maps.filter((m) => !m.old); S.vaultAdmin = !!r.admin; }  // (TODO 309: the newest version only)
    if (S.view === "maps") render();
    for (const v of (S.vaultMaps || []).filter((x) => x.preview && !S.vaultPreviews[x.id])) {
      const p = await Api.vaultMapPreview(v.id);
      if (p.url) { S.vaultPreviews[v.id] = p.url; if (S.view === "maps" && S.mapTab === "vault") render(); }
    }
  }
  async function getVaultMap(id, button) {
    button.disabled = true;
    toast("Getting the map…", 4000);
    const r = await Api.vaultMapGet(id, "", true);
    if (!r.ok) { button.disabled = false; return toast(plainError(r.error, "Not got."), 7000); }
    S.maps = await Api.maps();
    toast(`It's in Reforged's maps folder: ${r.folder}.`, 4000);
    render();
  }
  async function reviewMap(id, status) {
    const r = await Api.onlineAdmin("map", { id, status });
    toast(r.ok ? (status === "approved" ? "Approved: everyone sees it now." : "Rejected.") : plainError(r.error, "That didn't work."), 4000);
    loadVaultMaps();
  }
  async function shareMap() {
    const f = S.share;
    if (!(f.author || "").trim()) return toast("Name the map's author.", 3500);
    if (f.permission === "allowed" && (f.note || "").trim().length < 4) return toast("Say where its author allows sharing it.", 4000);
    if (!f.terms || !f.rights) return toast("Accept the terms and tick that you may share it first.", 3500);
    if (CVault.creditMissing(f)) return toast("Name the original's author, its licence and a link to its source (or tick that it was made here).", 6000);
    f.busy = true;
    render();
    const r = await Api.vaultMapShare({ folder: f.folder, author: f.author, permission: f.permission, note: f.note || "", description: f.description || "", terms: CVault.termsVersion(), rights: true, licence: f.licence || "", credit: CVault.creditOf(f) });
    f.busy = false;
    if (!r.ok) { render(); return toast(plainError(r.error, "Not shared."), 8000); }
    S.share = null;
    S.mapTab = "vault";
    toast(r.status === "approved" ? "Added: it is in the vault now." : "Shared: it shows in the vault once an admin has looked at it.", 6000);
    render();
    loadVaultMaps();
  }

  // Mods put in Reforged's mods folder from a .zip or a folder (dropped on the window, or a path), or taken out
  async function installMods(paths) {
    const put = [];
    for (const p of paths.filter((x) => x && x.trim())) {
      const r = await Api.modInstall(p);
      if (r.ok) put.push(r.folder);
      toast(r.ok ? `Installed: ${r.folder}. Pick it when you set up a battle.` : plainError(r.error, "Not installed."), 6000);
    }
    S.mods = await Api.mods();
    const bad = S.mods.filter((m) => m.broken && put.includes(String(m.folder).split(/[\\/]/).pop()));
    if (bad.length) toast(`Installed, but not working with this game: ${bad.map((m) => m.name).join(", ")}.`, 8000);
    if (Api.modsHidden) S.modsHidden = await Api.modsHidden().catch(() => []);
    drawMods();
    if (S.view === "mods") render();
  }
  async function removeMod(uid) {
    const m = S.mods.find((x) => x.uid === uid);
    const r = await Api.modRemove(uid);
    toast(r.ok ? `${m ? m.name : "The mod"} is removed (kept in mods-removed, beside Reforged's mods folder).` : plainError(r.error, "Not removed."), 6000);
    S.mods = await Api.mods();
    drawMods();
    if (S.view === "mods") { render(); if (window.VaultUpd) VaultUpd.check(true); }
  }

  // Discord status: what the player is doing, on their Discord profile, when they turned it on (Settings)
  let discordLast = "";
  function discordUpdate() {
    if (!Api.discordActivity || !S.discord || !S.discord.on || !S.discord.configured) return;
    const o = S.online || {};
    let a = { details: "In the launcher" };
    if (o.running && o.lobby) {
      const l = o.lobby, map = (l.setup || {}).map || l.map, gm = mapOf(map);
      S.battleStart = S.battleStart || Math.floor(Date.now() / 1000);
      a = { details: "In an online battle", state: gm ? gm.name : map, start: S.battleStart };
    } else if (inLobby()) {
      const l = o.lobby, gm = mapOf(l.setup.map);
      S.battleStart = 0;
      a = { details: "In a lobby", state: gm ? gm.name : l.setup.map, size: l.members.length, max: Math.max(l.members.length, l.setup.slots.length), party: String(l.id), join: l.queue ? "" : l.code || "" };
    } else S.battleStart = 0;
    const key = JSON.stringify(a);
    if (key === discordLast) return;
    discordLast = key;
    Api.discordActivity(a);
  }
  // --- Settings: back up and restore my settings (launcher 0.21.2, PR-151; src-tauri/src/settingsbackup.rs) ---
  // The page's own choices, as the backup keeps them (the Rust side drops what it does not know and checks the rest)
  const settingsPageNow = () => ({ showRes: S.showRes, hideModded: S.hideModded, lobbyGames: S.lobbyGames, fullscreen: S.fullscreen, size: S.size, mp: S.mp, presets: S.presets,
    theme: Look.theme, zoom: Look.size, sounds: Sounds.kept() });
  async function settingsBackupMake() {
    const st = S.sbk;
    Object.assign(st, { phase: "busy", working: "backup", error: null, saved: null });
    render();
    const r = await Api.settingsBackup(settingsPageNow());
    if (!r.ok) { Object.assign(st, { phase: "idle", error: SettingsBackup.errorOf(r) }); return render(); }
    Object.assign(st, { phase: "idle", saved: r, error: null });
    render();
  }
  async function settingsRestoreChosen(input) {
    const file = input.files && input.files[0];
    input.value = "";
    const st = S.sbk;
    const got = await SettingsBackup.readFile(file);
    if (got.code) { S.sbk = Object.assign(SettingsBackup.newState(), { error: { code: got.code, detail: "" } }); return render(); }
    Object.assign(st, { phase: "busy", working: "look", error: null, saved: null, text: got.text, report: null });
    render();
    const r = await Api.settingsRestorePreview(got.text, settingsPageNow());
    if (!r.ok) { S.sbk = Object.assign(SettingsBackup.newState(), { error: SettingsBackup.errorOf(r) }); return render(); }
    const g = r.game;
    Object.assign(st, { phase: "preview", report: r, error: null, keys: !!g && (((g.keys || {}).file || 0) + ((g.debugKeys || {}).file || 0)) > 0, settings: !!g && g.settings.file > 0, launcher: !!r.launcher });
    render();
  }
  async function settingsRestoreApply() {
    const st = S.sbk;
    Object.assign(st, { phase: "busy", working: "apply", error: null });
    render();
    const r = await Api.settingsRestoreApply(st.text, st.keys, st.settings, st.launcher);
    if (!r.ok) { Object.assign(st, { phase: "preview", error: SettingsBackup.errorOf(r) }); return render(); }
    // the launcher's own part: the page keeps its choices and tells the rest of the launcher
    if (r.wroteLauncher) {
      if (r.lang && window.I18N && window.I18N.lang !== r.lang) window.I18N.setLang(r.lang);
      if (Array.isArray(r.muted)) { S.mutedNames = r.muted; store.set("mutedNames", r.muted); }
      const pg = r.page || {};
      for (const k of ["showRes", "hideModded", "lobbyGames", "fullscreen", "size"]) if (k in pg) { S[k] = pg[k]; store.set(k, pg[k]); }
      if (pg.mp) { Object.assign(S.mp, pg.mp); mpSave(); }
      if (Array.isArray(pg.presets)) { S.presets = pg.presets; store.set("presets", S.presets); }
      if ("theme" in pg) Look.setTheme(pg.theme);
      if ("zoom" in pg) Look.setSize(pg.zoom);
      if (pg.sounds) Sounds.take(pg.sounds);
      if (r.mods) { try { S.mods = await Api.mods(); } catch { /* the list is read again later */ } }
      if (typeof r.discord === "boolean" && Api.discordSet && S.discord && S.discord.configured && !!S.discord.on !== r.discord) {
        await Api.discordSet(r.discord);
        S.discord = await Api.discordState();
        discordLast = "";
        discordUpdate();
      }
    }
    Object.assign(st, { phase: "done", result: r, error: null, text: null });
    render();
  }
  // --- Settings: import settings from another client (launcher 0.20.1, PR-15; src-tauri/src/keyimport.rs reads the file as data only) ---
  async function keyImportLook(text) {
    const st = S.keyImport;
    Object.assign(st, { phase: "busy", working: "look", error: null, text, report: null });
    render();
    const r = await Api.keyImportPreview(text);
    if (!r.ok) { Object.assign(st, { phase: "idle", error: KeyImport.errorOf(r) }); return render(); }
    Object.assign(st, { phase: "preview", report: r, keys: (r.keys || 0) + (r.debugKeys || 0) > 0, settings: (r.settings || []).length > 0, error: null });
    render();
  }
  // (TODO 313) The first-start card: its import is this panel, looked at at once when the other client's file is there
  Welcome.init({ S, Api, sizes: GAME_SIZES,
    setDisplay: (d) => { Object.assign(S, d); save(); render(); },
    toImport: (found) => {
      go("settings");
      const show = () => { const p = $("#kiPanel"); if (p) p.scrollIntoView({ block: "center" }); };
      S.keyImport = KeyImport.newState();
      if (found) keyImportLook(null).then(show); else { render(); show(); }
    } });
  async function keyImportChosen(input) {
    const file = input.files && input.files[0];
    input.value = "";
    const got = await KeyImport.readFile(file);
    if (got.code) { S.keyImport = Object.assign(KeyImport.newState(), { error: { code: got.code, detail: "" } }); return render(); }
    return keyImportLook(got.text);
  }
  async function keyImportApply() {
    const st = S.keyImport;
    Object.assign(st, { phase: "busy", working: "apply", error: null });
    render();
    const r = await Api.keyImportApply(st.text, st.keys, st.settings);
    if (!r.ok) { Object.assign(st, { phase: "preview", error: KeyImport.errorOf(r) }); return render(); }
    Object.assign(st, { phase: "done", result: r, error: null, text: null });
    render();
  }
  // (relay3) Settings, Server connection: Automatic (the main server; through Moscow when it can't be reached), Direct, Through
  // Moscow. Shown when this copy's online.json lists a mirror, or when SC64_SERVER names the server (said, no choice then).
  function serverRouteHtml() {
    const r = S.serverRoute;
    if (!Api.serverRoute || !r || !(r.mirrors > 0 || r.env)) return "";
    const now = r.using === "mirror" ? "Now: through Moscow." : r.using === "direct" ? "Now: direct." : (r.checks || []).length ? "Now: neither route answered. The launcher tries again at its next call." : "";
    return `<div class="panel"><div class="panel-head"><span class="panel-title">Server connection</span></div><div class="panel-body">
      ${r.env ? `<p class="faint" style="font-size:12.5px; margin:0">This PC names its own server (the SC64_SERVER setting): the launcher uses that one.</p>`
        : `<div class="seg" id="routeSeg">${[["auto", "Automatic"], ["direct", "Direct"], ["mirror", "Through Moscow"]].map(([k, n]) => `<button type="button" data-route="${k}" class="${r.mode === k ? "on" : ""}">${n}</button>`).join("")}</div>
      <p class="faint" style="font-size:12.5px; margin:10px 0 0">This choice is only for your account, the lobbies and updates. It does not move your games: the way of each game is chosen for that game, from the trips its players' launchers measured.</p>
      <p class="faint" style="font-size:12.5px; margin:6px 0 0">Automatic: the main server, and through Moscow when the main server can't be reached from here. Your account and updates are the same either way.</p>
      <p class="faint" style="font-size:12.5px; margin:6px 0 0">Direct: the main server only. Through Moscow: account, lobbies and updates always go through Moscow (for a network that slows the main server down).</p>
      ${now ? `<p class="faint" style="font-size:12.5px; margin:6px 0 0">${now}</p>` : ""}`}</div></div>`;
  }
  async function loadServerRoute() {
    if (!Api.serverRoute) return;
    const r = await Api.serverRoute();
    const was = JSON.stringify(S.serverRoute || null);
    S.serverRoute = r && r.ok ? r : null;
    if (was !== JSON.stringify(S.serverRoute) && S.view === "settings") render();
  }
  async function setServerRoute(mode) {
    const r = await Api.serverRouteSet(mode);
    if (!r.ok) return toast("That didn't change: " + plainError(r.error, "try again in a moment."), 5000);
    toast("Server connection saved.", 3000);
    await loadServerRoute();
    render();
  }
  // (replays1) The account's choice to share its online games' replays, and watching them live, with everyone signed in
  async function loadShareSetting() {
    if (!Api.onlineSettings || !S.online || !S.online.user) return;
    const now = () => JSON.stringify([S.shareReplays, S.shareError, S.shareReplaysAsked, S.look]), was = now(), flagWas = S.flag;
    const r = await Promise.resolve(Api.onlineSettings()).catch((e) => ({ ok: false, error: String(e) }));
    S.shareReplaysAsked = true;
    // (an older server has no such address; any other failed answer is said, with Try again, and changes nothing known before)
    const old = r && !r.ok && /^the server answered 404$/i.test(r.error || "");  // (online/src/api.rs fail_text; not any "not found")
    S.shareError = (r && r.ok) || old ? "" : (r && r.error) || "No answer.";
    if (S.shareError) { if (was !== now() && S.view === "settings") render(); return; }
    S.shareReplays = r.ok && typeof r.share_replays === "boolean" ? r.share_replays : null;
    // (0.23.14: the flag beside one's name. undefined: not known, or a server before 0.9.4, which has none; null: never chosen)
    S.flag = r.ok && "country" in r ? r.country : undefined;
    // (TODO 304: null: a server that knows no avatars. A choice still on its way to the server stays as it was made)
    if (!lookTimer) S.look = r.ok && Array.isArray(r.emblems) ? { avatar: r.avatar || "", emblem: r.emblem || "", emblems: r.emblems } : null;
    if (S.look) lookMine();
    if (S.flag === null && S.flagHere === undefined && Api.windowsCountry) S.flagHere = await Api.windowsCountry().catch(() => "");
    if (was !== now() && S.view === "settings" || flagWas !== S.flag && ["settings", "multiplayer"].includes(S.view)) render();
    if (S.lookSoon) { S.lookSoon = false; const e = S.view === "settings" && $("#avatarPanel"); if (e) e.scrollIntoView({ block: "start" }); }
  }
  // (0.23.14) The flag beside one's name: chosen in Settings, or offered once on the Multiplayer page with the country Windows is
  // set to. Nothing is shown until the player says so, and "No flag" is an answer.
  const flagRow = (c) => `${window.Flags.html(c)}<span data-no-i18n>${esc(window.Flags.name(c))}</span>`;
  function flagAskHtml() {
    if (S.flag !== null || !window.Flags || !Api.onlineFlagSet || !(S.online && S.online.user)) return "";
    const c = window.Flags.has(S.flagHere) ? S.flagHere : "";
    return `<div class="flag-ask" role="region" aria-label="Your flag"><span>Show a flag beside your name? Other players see it in lobbies, the games list and replays.</span>
      ${c ? `<button type="button" class="btn primary tiny" data-flagset="${c}">${flagRow(c)}</button>` : ""}<button type="button" class="btn tiny" data-go="settings">${c ? "Another flag" : "Choose a flag"}</button><button type="button" class="btn ghost tiny" data-flagset="">No flag</button></div>`;
  }
  function flagSettingHtml() {
    if (S.flag === undefined || !window.Flags || !Api.onlineFlagSet || !(S.online && S.online.user)) return "";
    const now = S.flag || "";
    return `<div class="panel" id="flagPanel"><div class="panel-head"><span class="panel-title">Your flag</span>${now ? `<span>${window.Flags.html(now)}</span>` : ""}</div><div class="panel-body">
      <select id="flagPick" aria-label="Your flag" style="width:260px"><option value="">No flag</option>${window.Flags.list().map(([c, n]) => `<option value="${c}" ${c === now ? "selected" : ""} data-no-i18n>${esc(n)}</option>`).join("")}</select>
      <p class="faint" style="font-size:12.5px; margin:10px 0 0">Shown beside your name in lobbies, the games list and replays. You choose it: it is never read from your internet address.</p></div></div>`;
  }
  async function setFlag(c) {
    const r = await Api.onlineFlagSet(c);
    if (!r.ok) return toast("That didn't change: " + plainError(r.error, "try again in a moment."), 5000);
    S.flag = r.country || "";
    toast(S.flag ? "Your flag shows beside your name now." : "No flag shows beside your name.", 3200);
    if (S.view === "multiplayer") refreshOnline(true);
    render();
  }
  // (TODO 304) The avatar and the emblem beside one's name. Seen at once; the server is told when the player stops clicking through them.
  let lookTimer = 0;
  const lookSettingHtml = () => (S.look && Api.onlineLookSet && S.online && S.online.user ? Avatars.panel(S.look, S.online.user) : "");
  function lookPick(change) {
    if (!S.look) return;
    Object.assign(S.look, change);
    lookMine();
    panelDraw("avatarPanel", lookSettingHtml());
    clearTimeout(lookTimer);
    lookTimer = setTimeout(async () => {
      const user = S.online && S.online.user, at = lookTimer, r = await Api.onlineLookSet(S.look.avatar, S.look.emblem).catch((e) => ({ ok: false, error: String(e) }));
      if (lookTimer !== at) return;  // (picked again meanwhile: that one's answer counts)
      lookTimer = 0;
      if (!S.online || S.online.user !== user) return;
      if (!r.ok) { toast("That didn't change: " + plainError(r.error, "try again in a moment."), 5000); return loadShareSetting(); }
      S.look = { avatar: r.avatar || "", emblem: r.emblem || "", emblems: r.emblems || [] };
      lookMine();
      panelDraw("avatarPanel", lookSettingHtml());
    }, 700);
  }
  // (one's own picture in the side bar)
  function lookMine() { if (S.me) { S.me.avatar = S.look.avatar; drawUserChip(); } }
  async function toggleShareReplays() {
    const r = await Api.onlineSettingsSet(!S.shareReplays);
    if (!r.ok) return toast("That didn't change: " + plainError(r.error, "try again in a moment."), 5000);
    S.shareReplays = !!r.share_replays;
    toast(S.shareReplays ? "Your online games are public again, earlier ones too." : "Your online games are private to their players now, earlier ones too.", 4200);
    render();
  }
  async function toggleDiscord() {
    await Api.discordSet(!(S.discord && S.discord.on));
    S.discord = await Api.discordState();
    discordLast = "";
    discordUpdate();
    render();
  }

  // The notice before maintenance: asked for every minute, shown above every page
  let noticeBusy = false;
  async function pollNotice() {
    if (!Api.onlineNotice || !S.online || !S.online.configured || noticeBusy) return;
    noticeBusy = true;
    let r;
    try { r = await Api.onlineNotice(); } finally { noticeBusy = false; }
    const n = r.ok ? r.notice || null : S.notice;
    if (JSON.stringify(n) === JSON.stringify(S.notice)) return;
    S.notice = n;
    render();
  }

  // ---- launcher 0.13.0 (2026-12-01 night): friends, the 1v1 queue, passwords, crash reports, presets, auto-teams,
  // ping and PC speed, the lobby's map and mods passed on, a replay by its number, desktop notifications, Discord's Join ----
  // A desktop notification while the window is away (minimised, or another in front), and the taskbar button flashed
  function notify(title, body) {
    if (!document.hidden && document.hasFocus()) return;
    const n = window.__TAURI__ && window.__TAURI__.notification;
    if (n && n.sendNotification) {
      Promise.resolve(n.isPermissionGranted ? n.isPermissionGranted() : true)
        .then((ok) => ok || (n.requestPermission ? n.requestPermission().then((p) => p === "granted") : false))
        .then((ok) => { if (ok) n.sendNotification({ title, body }); })
        .catch(() => {});
    }
    if (win && win.requestUserAttention) win.requestUserAttention(2).catch(() => {});
  }

  // --- the chat (launcher 0.15.0 with server 0.7.0; requested: a Chat page with the
  // Reforged chat open to everyone, private chats with anyone, friend or not,
  // to which several people can be invited, and on the friends list a green
  // or orange dot for who is online) ---
  // While signed in, on any page, one long poll (25 s) brings the lines of every chat this player is in; the tab's badge
  // counts private lines not read (a dot: the Reforged chat has new lines). The page's parts are drawn on their own
  // (drawChat), so the line being typed is never touched. The server stars words that aren't allowed (its src/words.rs).
  S.chat = { on: false, gen: 0, user: null, seq: null, rooms: [], online: [], onlineCount: 0, blocked: [], me: null, lines: {}, more: {}, loaded: {},
    room: 0, draft: "", newOpen: false, newNames: "", invite: "", pubNew: {}, pub: store.get("chatPub", null), overviewAt: 0, sending: false, stick: false, leaveArmed: 0 };
  // (launcher 0.20.0 with server 0.7.6, players' report PR-14: two public rooms, English and Русский, instead of one. The player
  // picks one or both; until they pick, the launcher's language does (Russian: Русский, else English); the pick is kept in this
  // PC's launcher storage (sc64.chatPub). A server older than 0.7.6 has one room, room 0, with no language: it is always joined.)
  const chatPubNow = () => {
    const p = S.chat.pub;
    if (p && (p.ru || p.en)) return { ru: !!p.ru, en: !!p.en };
    return window.I18N && window.I18N.lang === "ru" ? { ru: true, en: false } : { ru: false, en: true };
  };
  const chatJoined = (r) => r.kind !== "global" || !r.lang || !!chatPubNow()[r.lang];
  const chatPubQuery = () => { const p = chatPubNow(); return `&ru=${p.ru ? 1 : 0}&en=${p.en ? 1 : 0}`; };
  const chatPubDot = () => Object.values(S.chat.pubNew).some(Boolean);
  // the public room to be in when none is picked: the one in the launcher's language, if joined, else the first joined
  const chatHome = () => {
    const l = window.I18N && window.I18N.lang === "ru" ? "ru" : "en";
    const g = S.chat.rooms.filter((r) => r.kind === "global" && chatJoined(r));
    return (g.find((r) => r.lang === l) || g[0] || { id: 0 }).id;
  };
  const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
  const chatRoom = (id) => S.chat.rooms.find((r) => r.id === id);
  const isMe = (name) => { const me = (S.chat.me && S.chat.me.name) || (S.online && S.online.user); return !!me && me.toLowerCase() === String(name).toLowerCase(); };
  const chatTitle = (r) => !r ? "" : r.kind === "global" ? (r.lang ? r.name : "Reforged chat") : (r.name || r.members.filter((m) => !isMe(m.name)).map((m) => m.name).join(", ") || "Just you");
  // (green: online; orange: not)
  const pdot = (on) => `<i class="pdot ${on ? "on" : ""}" title="${on ? "Online" : "Offline"}"></i>`;
  const chatName = (name) => `<button type="button" class="link" data-no-i18n data-chatname="${esc(name)}">${esc(name)}</button>`;
  const chatApi = (method, path, body) => (Api.chatCall ? Api.chatCall(method, path, body) : Promise.resolve({ ok: false, error: "Chat is in the desktop launcher." }));

  // (TODO 273, a player's wish) What the launcher tells of a public room while its window is away: every line, only those with this
  // player's name (as long as nothing is chosen), or none. The bell of each room; kept on this PC. A muted player is never told of.
  const BELLS = [["all", "All messages"], ["me", "Only when my name is written"], ["off", "No notices"]];
  // (a private chat has a bell too: every message, as long as nothing is chosen, or none. It is still marked new, and an
  // invitation still shows its bar in the launcher)
  const bellsOf = (room) => (room > 0 ? BELLS.filter(([k]) => k !== "me") : BELLS);
  const bellOf = (room) => { const b = store.get("chatBell", {})[room]; return bellsOf(room).some(([k]) => k === b) ? b : room > 0 ? "all" : "me"; };
  const BELL_GAP = 5000;  // (one Windows notice of the rooms in this time; the last line that came too soon follows at its end)
  let bellAt = 0, bellNext = null;
  // the name as a word of its own: "Kes" is not in "Kestrel", nor in "Kes-2"
  function namesMe(text) {
    const me = (S.chat.me && S.chat.me.name || "").replace(/[^A-Za-z0-9_-]/g, "");
    return !!me && new RegExp(`(?<![\\p{L}\\p{N}_]|[\\p{L}\\p{N}_]-)${me}(?!-?[\\p{L}\\p{N}_])`, "iu").test(text);
  }
  function roomTell(l) {
    const how = bellOf(l.room), mine = namesMe(l.text);
    if ((!document.hidden && document.hasFocus()) || S.mutedNames.includes(l.name) || how === "off" || (how === "me" && !mine)) return;
    const say = (x) => { bellAt = Date.now(); notify(`# ${chatTitle(chatRoom(x.room))} · ${x.name}`, x.text); };
    const wait = bellAt + BELL_GAP - Date.now();
    if (wait <= 0 && !bellNext) return say(l);
    if (bellNext) { if (mine || !bellNext.mine) Object.assign(bellNext, { l, mine }); return; }
    bellNext = { l, mine };
    setTimeout(() => {
      const n = bellNext;
      bellNext = null;
      // (what was chosen or muted meanwhile counts)
      if (S.chat.user && bellOf(n.l.room) !== "off" && !S.mutedNames.includes(n.l.name)) say(n.l);
    }, Math.max(0, wait));
  }
  // (TODO 302) the sound of a chat's line, one for one line: a private message, or this player's name where a chat's bell lets it through
  function chatSound(l) {
    if (S.mutedNames.includes(l.name) || bellOf(l.room) === "off") return;
    if (l.room > 0 && Sounds.state.kinds.message) Sounds.say("message", l.id);
    else if (namesMe(l.text)) Sounds.say("name", l.id);
  }
  function bellSet(room, how) {
    const b = store.get("chatBell", {});
    b[room] = how;
    store.set("chatBell", b);
    closeChatMenu();
    drawChat();
  }
  const bellSvg = (how) => `<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M6 16V11a6 6 0 0 1 12 0v5l1.5 2h-15z"/><path d="M10 20.5h4"/>${how === "off" ? `<path d="M4 4l16 17"/>` : ""}</svg>${how === "me" ? `<i aria-hidden="true">@</i>` : ""}`;
  function bellMenu(anchor, room) {
    const open = document.getElementById("chatMenu"), again = open && open.dataset.bell === String(room);
    closeChatMenu();
    if (again) return;
    const m = menuAt(anchor, `<div class="chat-menu-head"><span class="chat-menu-name">Tell me when the launcher is minimised</span></div>`
      + bellsOf(room).map(([k, t]) => `<button type="button" role="menuitemradio" aria-checked="${k === bellOf(room)}" class="${k === bellOf(room) ? "on" : ""}" data-bellset="${k}" data-room="${room}">${t}</button>`).join(""));
    m.dataset.bell = room;
    m.setAttribute("role", "menu");
    m.querySelector(".on").focus();
  }

  async function chatOverview() {
    const r = await chatApi("GET", "/api/v1/chat?v=2");
    const c = S.chat;
    // (a server older than 0.7.0 has no chat: said on the page, not "Looking…" for ever)
    c.error = r.ok ? "" : /404|not found/i.test(r.error || "") ? "This server has no chat yet: it comes with its next update." : r.error || "No answer.";
    if (!r.ok) { drawChat(); return r; }
    c.rooms = r.rooms || [];
    c.online = r.online || [];
    c.onlineCount = r.online_count || 0;
    c.blocked = r.blocked || [];
    c.me = r.me || null;
    if (c.seq === null) c.seq = r.seq;
    c.overviewAt = Date.now();
    const cur = chatRoom(c.room);
    if (!cur || !chatJoined(cur)) c.room = chatHome();
    drawChat();
    return r;
  }
  function chatMerge(a, b) {
    return a.concat(b).sort((x, y) => x.id - y.id).filter((l, i, all) => i === 0 || all[i - 1].id !== l.id).slice(-400);
  }
  async function chatHistory(room, older) {
    const c = S.chat;
    const have = c.lines[room] || [];
    const before = older && have.length ? have[0].id : 0;
    const r = await chatApi("GET", `/api/v1/chat/rooms/${room}/messages?limit=60${before ? "&before=" + before : ""}`);
    c.linesError = r.ok || c.loaded[room] ? null : { room, why: r.error || "No answer." };  // (it stayed at "Looking for the chat's lines…")
    if (!r.ok) return drawChat();
    c.lines[room] = chatMerge(r.lines || [], c.lines[room] || []);
    c.more[room] = !!r.more;
    if (!older) c.stick = true;
    c.loaded[room] = true;
    drawChat();
  }
  // a line kept for its chat (one not opened yet is fetched whole when it is); false when it was here already
  function chatAdd(line) {
    const c = S.chat;
    if (!c.loaded[line.room]) return true;
    const list = c.lines[line.room] || (c.lines[line.room] = []);
    if (list.some((l) => l.id === line.id)) return false;
    list.push(line);
    if (list.length > 400) list.splice(0, list.length - 400);
    return true;
  }
  function chatReset() {
    const c = S.chat;
    c.gen++;
    Object.assign(S.inv, { sent: {}, heard: {}, looks: {}, bar: null });
    drawInviteBar();
    Object.assign(c, { on: false, seq: null, rooms: [], online: [], onlineCount: 0, blocked: [], me: null, lines: {}, more: {}, loaded: {}, room: 0, pubNew: {} });
    chatBadge();
  }
  async function chatLoop() {
    const c = S.chat;
    if (c.on) return;
    c.on = true;
    const gen = c.gen;
    let fails = 0;
    while (c.gen === gen && S.online && S.online.user) {
      if (c.seq === null) {
        const o = await chatOverview();
        if (c.gen !== gen) return;
        if (!o.ok) { if (/sign in/i.test(o.error || "")) break; await sleep(Math.min(30000, 3000 * ++fails)); continue; }
        await chatHistory(c.room);
      }
      const r = await chatApi("GET", `/api/v1/chat/events?after=${c.seq}&wait=25${chatPubQuery()}`);
      if (c.gen !== gen) return;
      if (!r.ok) {
        if (/sign in/i.test(r.error || "")) break;
        await sleep(Math.min(30000, 2000 * ++fails));
        continue;
      }
      fails = 0;
      if (r.resync) { c.seq = null; c.lines = {}; c.loaded = {}; continue; }
      c.seq = r.seq;
      let rooms = false;
      // (TODO 273: the first line of a chat not known here yet is an invitation: who is in the chat is asked first)
      if ((r.lines || []).some((l) => l.room > 0 && !chatRoom(l.room) && LobbyInvite.parse(l.text))) {
        rooms = true;
        await chatOverview();
        if (c.gen !== gen) return;
      }
      for (const l of r.lines || []) {
        if (l.info || !chatRoom(l.room)) rooms = true;
        if (!chatAdd(l)) continue;
        if ((c.me && l.user === c.me.id) || l.info || c.blocked.includes(l.name)) continue;
        const looking = S.view === "chat" && c.room === l.room && document.hasFocus();
        if (l.room <= 0) { if (!(S.view === "chat" && c.room === l.room)) c.pubNew[l.room] = true; roomTell(l); if (!looking) chatSound(l); continue; }
        if (looking) continue;
        const rm = chatRoom(l.room);
        if (rm) rm.unread = (rm.unread || 0) + 1;
        const quiet = bellOf(l.room) === "off", inv = inviteOf(l);
        if (inv) inviteHeard(l, inv, quiet);
        else if (!quiet && !S.mutedNames.includes(l.name)) { notify(`Reforged · ${l.name}`, l.text); chatSound(l); }
      }
      if (S.view === "chat") await chatMarkRead();
      if (rooms) await chatOverview();
      else drawChat();
    }
    if (c.gen === gen) c.on = false;
  }
  // the open chat read up to now (the server's unread counts); lines that come while the window is away stay unread,
  // but a chat opened with a click (`now`) is read
  async function chatMarkRead(now) {
    const c = S.chat;
    const rm = chatRoom(c.room);
    if (!rm || S.view !== "chat" || (!now && !document.hasFocus())) return;
    if (rm.kind === "global") { c.pubNew[rm.id] = false; return; }
    if (!rm.unread) return;
    rm.unread = 0;
    await chatApi("POST", `/api/v1/chat/rooms/${rm.id}/read`, { to: c.seq || 0 });
  }
  // (every few seconds: the chat follows the sign-in; the page's dots kept fresh while it is open)
  function chatEnsure() {
    const user = S.online && S.online.user && Api.chatCall ? S.online.user : null;
    const c = S.chat;
    if (user !== c.user) { chatReset(); c.user = user; }
    if (user && !c.on) chatLoop();
    inviteTick();
    if (user && S.view === "chat" && document.hasFocus() && Date.now() - c.overviewAt > 45000) chatOverview();
  }
  function chatBadge() {
    const b = $("#chatBadge");
    if (!b) return;
    const n = S.chat.rooms.reduce((t, r) => t + (r.unread || 0), 0);
    b.hidden = !n && !chatPubDot();
    b.textContent = n ? (n > 99 ? "99+" : String(n)) : "";
    b.classList.toggle("dot", !n);
  }
  // the page's parts drawn again; a field being typed in keeps its focus and cursor (its text is kept in S.chat)
  function drawChat() {
    if (Press.hold(drawChat)) return;
    chatBadge();
    if (S.view !== "chat") return;
    const log = $("#chatLines");
    if (!log) return;
    const set = (id, html) => {
      const e = document.getElementById(id);
      if (!e) return;
      const a = document.activeElement;
      const keep = a && a.id && e.contains(a) ? [a.id, a.selectionStart, a.selectionEnd] : null;
      const top = e.scrollTop, inner = scrollsIn(e);  // (TODO 319: the lists stay where they were scrolled to)
      e.innerHTML = html;
      inWords();
      restoreScrolls(e, inner);
      e.scrollTop = top;
      if (keep) { const n = document.getElementById(keep[0]); if (n) { n.focus({ preventScroll: true }); try { n.setSelectionRange(keep[1], keep[2]); } catch { /* not a text field */ } } }
    };
    set("chatRooms", chatRoomsHtml());
    set("chatHead", chatHeadHtml());
    set("chatSide", chatSideHtml());
    const atEnd = log.scrollHeight - log.scrollTop - log.clientHeight < 48;
    const top = log.scrollTop;
    log.innerHTML = chatLogHtml();
    inWords();
    log.scrollTop = atEnd || S.chat.stick ? log.scrollHeight : top;
    S.chat.stick = false;
    if (log !== S.chat.log) { S.chat.log = log; chatFollow(log); }
  }
  // (up: come back to it, scrolled up as it was left)
  async function chatEnter(up = false) {
    const c = S.chat;
    if (!(S.online && S.online.user && Api.chatCall)) return;
    c.stick = !up;
    loadFriends();
    if (Date.now() - c.overviewAt > 20000) await chatOverview();
    if (!c.loaded[c.room]) await chatHistory(c.room);
    await chatMarkRead(true);
    drawChat();
  }
  // the picked public rooms changed (the choice kept when `keep`): the poll in the air belongs to the old pick, so a new one
  // starts from the same line; the public rooms' lines are fetched again
  function chatPubSet(p, keep) {
    const c = S.chat;
    if (keep) { c.pub = p; store.set("chatPub", p); }
    c.pubNew = {};
    if (!c.user) return;
    c.gen++;
    c.on = false;
    for (const r of c.rooms) if (r.kind === "global") { delete c.loaded[r.id]; delete c.lines[r.id]; }
    const cur = chatRoom(c.room);
    if (!cur || !chatJoined(cur)) c.room = chatHome();
    drawChat();
    chatHistory(c.room);
    chatLoop();
  }
  function chatOpen(id) {
    const c = S.chat;
    const r = chatRoom(id);
    // (a public room not joined is joined by opening it)
    if (r && !chatJoined(r)) chatPubSet({ ...chatPubNow(), [r.lang]: true }, true);
    c.room = id;
    c.invite = "";
    c.leaveArmed = 0;
    if (S.view !== "chat") return go("chat");
    render();
    chatEnter();
    const i = $("#chatText");
    if (i) i.focus();
  }
  async function chatSend() {
    const c = S.chat;
    const text = c.draft.trim();
    if (!text || c.sending) return;
    c.sending = true;
    const r = await chatApi("POST", `/api/v1/chat/rooms/${c.room}/messages`, { text });
    c.sending = false;
    if (!r.ok) return toast(plainError(r.error, "That wasn't sent."), 5000);
    c.draft = "";
    const i = $("#chatText");
    if (i) i.value = "";
    if (r.line) chatAdd(r.line);
    c.stick = true;
    drawChat();
  }
  async function chatWith(names) {
    if (!names.length) return toast("Type at least one player's name.", 3000);
    const r = await chatApi("POST", "/api/v1/chat/rooms", { names });
    if (!r.ok) return toast(plainError(r.error, "The chat couldn't be started."), 5000);
    S.chat.newOpen = false;
    S.chat.newNames = "";
    await chatOverview();
    chatOpen(r.room);
  }
  async function chatInvite(name) {
    const c = S.chat;
    const rm = chatRoom(c.room);
    if (!name) return toast("Type a player's name.", 3000);
    if (!rm || rm.kind !== "private") return toast("Open a private chat first, then bring players into it.", 4000);
    const r = await chatApi("POST", `/api/v1/chat/rooms/${rm.id}/invite`, { name });
    if (!r.ok) return toast(plainError(r.error, "That didn't work."), 5000);
    c.invite = "";
    toast(`${r.name} is in the chat now.`, 3000);
    await chatOverview();
  }
  function chatPubLeave() {
    const c = S.chat;
    const r = chatRoom(c.room);
    const p = chatPubNow();
    if (!r || r.kind !== "global" || !r.lang || !p.ru || !p.en) return;
    c.room = chatHome();
    chatPubSet({ ...p, [r.lang]: false }, true);
    c.room = chatHome();
    render();
    chatEnter();
  }
  async function chatLeave() {
    const c = S.chat;
    const rm = chatRoom(c.room);
    if (!rm || rm.kind !== "private") return;
    // (a second press within 4 s leaves)
    if (Date.now() - c.leaveArmed > 4000) { c.leaveArmed = Date.now(); drawChat(); setTimeout(drawChat, 4100); return; }
    c.leaveArmed = 0;
    const r = await chatApi("POST", `/api/v1/chat/rooms/${rm.id}/leave`);
    if (!r.ok) return toast(plainError(r.error, "That didn't work."), 5000);
    delete c.lines[rm.id];
    delete c.loaded[rm.id];
    c.room = chatHome();
    await chatOverview();
    render();
    chatEnter();
  }
  async function chatBlock(name, block) {
    const r = await chatApi("POST", "/api/v1/chat/block", { name, block });
    if (!r.ok) return toast(plainError(r.error, "That didn't work."), 5000);
    toast(block ? `${r.name} is blocked: their lines are hidden from you, and they can't bring you into a chat.` : `${r.name} isn't blocked any more.`, 6000);
    const c = S.chat;
    if (block) for (const k of Object.keys(c.lines)) c.lines[k] = c.lines[k].filter((l) => l.name !== r.name);
    else c.loaded = {};
    await chatOverview();
    if (!block && S.view === "chat") chatHistory(c.room);
  }
  // a player's name clicked: what can be done with them
  function chatMenu(anchor, name) {
    closeChatMenu();
    const c = S.chat;
    const low = name.toLowerCase();
    const rm = chatRoom(c.room);
    const canInvite = S.view === "chat" && rm && rm.kind === "private" && !rm.members.some((m) => m.name.toLowerCase() === low);
    const friend = (S.friends || []).some((f) => f.name.toLowerCase() === low);
    const blocked = c.blocked.some((b) => b.toLowerCase() === low);
    const online = !blocked && [...c.online, ...(S.friends || []).filter((f) => f.online), ...c.rooms.flatMap((r) => r.members || []).filter((x) => x.online)].some((x) => x.name.toLowerCase() === low);
    // (0.20.4, PR-146: a cross in the panel's head closes it; any click away or Escape already did)
    menuAt(anchor, `<div class="chat-menu-head"><span class="chat-menu-name" data-no-i18n>${esc(name)}</span><button type="button" class="chat-menu-x" id="chatMenuX" title="Close" aria-label="Close">×</button></div>` + (isMe(name) ? `<button type="button" data-profile="${esc(name)}">Your page</button>`
      : `<button type="button" data-chatwith="${esc(name)}">Message</button>`
        + (online ? inviteBtn(name, "") : "")
        + (canInvite ? `<button type="button" data-chatinvite="${esc(name)}">Invite to this chat</button>` : "")
        + `<button type="button" data-chatfriend="${esc(name)}" data-add="${friend ? 0 : 1}">${friend ? "Remove friend" : "Add friend"}</button>`
        + `<button type="button" data-profile="${esc(name)}">Their page · Report</button>`
        + `<button type="button" data-chatblock="${esc(name)}" data-add="${blocked ? 0 : 1}" class="${blocked ? "" : "warn"}">${blocked ? "Unblock" : "Block"}</button>`));
  }
  function menuAt(anchor, html) {
    const m = document.createElement("div");
    m.className = "chat-menu";
    m.id = "chatMenu";
    m.innerHTML = html;
    document.body.appendChild(m);
    const b = anchor.getBoundingClientRect();
    m.style.left = Math.max(8, Math.min(b.left, window.innerWidth - m.offsetWidth - 8)) + "px";
    m.style.top = (b.bottom + 4 + m.offsetHeight > window.innerHeight - 8 ? Math.max(8, b.top - m.offsetHeight - 4) : b.bottom + 4) + "px";
    return m;
  }
  function closeChatMenu() { const m = document.getElementById("chatMenu"); if (m) m.remove(); }

  function chatRoomsHtml() {
    const c = S.chat;
    const form = c.newOpen ? `<div class="chat-new"><input type="text" id="chatNewNames" placeholder="Players' names, commas between" maxlength="400" value="${esc(c.newNames)}"><button type="button" class="btn primary tiny" id="chatNewGo">Start</button>
      <div class="faint" style="font-size:11.5px">Anyone, friend or not; two or more names make a group chat.</div></div>` : "";
    if (!c.rooms.length) return form + (!c.error ? listState("loading", "Looking for your chats…")
      : /no chat yet/.test(c.error) ? listState("empty", "No chat on this server yet", "It comes with the server's next update.")
      : failState(c.error, "Your chats", "chat"));
    return form + c.rooms.map((r) => {
      const others = r.kind === "global" ? [] : r.members.filter((m) => !isMe(m.name));
      const off = !chatJoined(r);
      const badge = r.kind === "global" ? (c.pubNew[r.id] && c.room !== r.id && !off ? `<span class="chat-unread dot"></span>` : "") : r.unread ? `<span class="chat-unread">${r.unread > 99 ? "99+" : r.unread}</span>` : "";
      const sub = r.kind === "global" ? (off ? "not joined · click to join" : `everyone · ${c.onlineCount} online`) : others.length > 1 ? `${others.length + 1} players · ${others.filter((m) => m.online).length} online` : others.length ? (others[0].online ? "online" : "offline") : "just you";
      const icon = r.kind === "global" ? `<i class="chat-hash">#</i>` : pdot(others.some((m) => m.online));
      const how = bellOf(r.id);
      const bell = off ? "" : `<button type="button" class="chat-bell ${r.kind !== "global" && how === "all" ? "" : how}" data-chatbell="${r.id}" aria-haspopup="menu" title="Notices: ${BELLS.find(([k]) => k === how)[1]}" aria-label="Notices: ${BELLS.find(([k]) => k === how)[1]}">${bellSvg(how)}</button>`;
      return `<div class="chat-room-row"><button type="button" class="chat-room ${r.id === c.room ? "on" : ""} ${off ? "off" : ""}" data-chatroom="${r.id}">${icon}<span class="chat-room-name"><b${r.kind === "global" && !r.lang ? "" : " data-no-i18n"}>${esc(chatTitle(r))}</b><span class="faint">${esc(sub)}</span></span>${badge}</button>${bell}</div>`;
    }).join("");
  }
  function chatHeadHtml() {
    const c = S.chat;
    const r = chatRoom(c.room);
    if (!r) return "";
    if (r.kind === "global") {
      const p = chatPubNow();
      const both = r.lang && p.ru && p.en;
      return `<div style="min-width:0"><div class="chat-title">${r.lang ? `<span data-no-i18n># ${esc(r.name)}</span>` : "# Reforged chat"}</div><div class="faint" style="font-size:12.5px">Everyone signed in · ${c.onlineCount} online now · words that aren't allowed show as stars · click a name to message, befriend, report or block</div></div>`
        + (both ? `<div class="chat-head-do"><button type="button" class="btn tiny ghost" id="chatPubLeave">Leave this room</button></div>` : "");
    }
    const who = r.members.map((m) => `<span class="chat-who">${pdot(m.online)}${isMe(m.name) ? "You" : markOf(m) + chatName(m.name)}</span>`).join("");
    const armed = Date.now() - c.leaveArmed < 4000;
    return `<div style="min-width:0"><div class="chat-title" data-no-i18n>${esc(chatTitle(r))}</div><div class="chat-whos">${who}</div></div>
      <div class="chat-head-do"><input type="text" id="chatInvite" placeholder="Bring in a player" maxlength="20" value="${esc(c.invite)}"><button type="button" class="btn tiny" id="chatInviteGo">Invite</button>
      <button type="button" class="btn tiny ${armed ? "warn" : "ghost"}" id="chatLeave">${armed ? "Sure? Leave" : "Leave"}</button></div>`;
  }
  function chatLogHtml() {
    const c = S.chat;
    const why = c.error || (c.linesError && c.linesError.room === c.room && c.linesError.why);
    if (!c.loaded[c.room]) return `<div class="chat-state">${why ? failState(why, "The chat's lines", "chat") : listState("loading", "Looking for the chat's lines…")}</div>`;
    const list = (c.lines[c.room] || []).filter((l) => l.info || !S.mutedNames.includes(l.name));
    if (!list.length) return `<div class="chat-state">${listState("empty", "Nothing said yet", c.room <= 0 ? "Say hello below." : "Type below to start.")}</div>`;
    let day = "";
    return (c.more[c.room] ? `<div class="chat-older"><button type="button" class="btn tiny ghost" id="chatOlder">Older lines</button></div>` : "") + list.map((l) => {
      const d = new Date(l.at * 1000);
      const today = d.toLocaleDateString(loc(), { dateStyle: "medium" });
      const sep = today !== day ? `<div class="chat-day">${esc(today)}</div>` : "";
      day = today;
      const t = d.toLocaleTimeString(loc(), { hour: "2-digit", minute: "2-digit" });
      if (l.info) return sep + `<div class="chat-line info"><span class="chat-time">${t}</span><span class="chat-text">${esc(l.text)}</span></div>`;
      const mine = c.me && l.user === c.me.id;
      const inv = inviteOf(l);
      return sep + `<div class="chat-line ${mine ? "mine" : ""}" data-no-i18n><span class="chat-time">${t}</span>${markOf(l)}<button type="button" class="chat-name" data-chatname="${esc(l.name)}">${esc(l.name)}</button>${inv ? inviteLineHtml(l, inv, list) : `<span class="chat-text">${esc(l.text)}</span>`}</div>`;
    }).join("");
  }
  function chatSideHtml() {
    const c = S.chat;
    const r = chatRoom(c.room);
    const priv = r && r.kind === "private";
    const inRoom = (name) => priv && r.members.some((m) => m.name.toLowerCase() === name.toLowerCase());
    const f = S.friends;
    const row = (name, online, sub, flag) => `<div class="chat-person">${pdot(online)}<span class="chat-person-name"><span class="cp-n">${flag || ""}${chatName(name)}</span>${sub ? `<span class="faint">${esc(sub)}</span>` : ""}</span>
      <span class="chat-person-do">${priv && !inRoom(name) ? `<button type="button" class="btn tiny" data-chatinvite="${esc(name)}">Invite</button>` : ""}<button type="button" class="btn tiny ghost" data-chatwith="${esc(name)}">Message</button></span>${online ? inviteBtn(name, "btn tiny chat-to-lobby") : ""}</div>`;
    const where = (x) => (x.lobby ? (x.lobby.in_game ? "in a battle" : x.lobby.queue ? "in a ranked match" : "in a lobby") : x.online ? "online" : x.last_seen ? `last here ${when(x.last_seen)}` : "offline");
    const friends = !f ? (S.friendsError ? failState(S.friendsError, "Your friends", "friends") : listState("loading", "Looking for your friends…"))
      : !f.length ? listState("empty", "No friends yet", "Add one by name below, or click a name in the chat.")
      : f.slice().sort((a, b) => (b.online - a.online) || a.name.localeCompare(b.name)).map((x) => row(x.name, x.online, where(x), flagOf(x))).join("");
    const fn = new Set((f || []).map((x) => x.name.toLowerCase()));
    const others = c.online.filter((p) => !isMe(p.name) && !fn.has(p.name.toLowerCase()));
    return `<div class="panel"><div class="panel-head"><span class="panel-title">Friends</span>${f ? `<span class="faint" style="font-size:12px">${f.filter((x) => x.online).length} of ${f.length} online</span>` : ""}</div>
        <div class="panel-body">${friends}
          <div class="row" style="gap:8px; margin-top:12px"><input type="text" id="friendName" placeholder="Add a friend by name" maxlength="20" value="${esc(S.friendDraft || "")}" style="flex:1; min-width:0"><button type="button" class="btn tiny" id="friendAdd">Add</button></div>
          <div class="chat-legend faint">${pdot(true)} online <span style="width:10px"></span>${pdot(false)} offline</div></div></div>
      <div class="panel"><div class="panel-head"><span class="panel-title">Online now</span>${c.rooms.length ? `<span class="faint" style="font-size:12px">${c.onlineCount}</span>` : ""}</div>
        <div class="panel-body chat-online">${!c.rooms.length ? (c.error ? `<div class="faint">Shows once the game server answers.</div>` : listState("loading", "Looking for who is online…"))
          : others.length ? others.map((p) => row(p.name, true, "", markOf(p))).join("") : `<div class="faint">${c.onlineCount > 1 ? "Only your friends, above." : "Just you for now."}</div>`}
          ${c.onlineCount > c.online.length ? `<div class="faint" style="font-size:12px; margin-top:8px">and ${c.onlineCount - c.online.length} more</div>` : ""}</div></div>`;
  }

  // (the launcher's language changed and no rooms were picked yet: the default room follows it)
  window.addEventListener("sc64:lang", () => { if (!S.chat.pub && S.chat.on && S.chat.rooms.some((r) => r.lang)) chatPubSet(chatPubNow(), false); });

  // --- an invitation to the player's lobby (TODO 273): a private message (lobby-invite.js). The one invited gets a bar with Join on
  // any page and a Windows notice; the line in the chat has Join too. ---
  const INVITE_GAP = 30000;  // (one invitation per person in this time, sent and heard)
  const INVITE_LIFE = 2 * 3600;  // (seconds: an older line has no Join; a server started again counts its lobbies from 1)
  S.inv = { sent: {}, heard: {}, looks: {}, bar: null };
  const inviteLobby = (o) => (o && o.member && o.lobby && o.lobby.setup && !o.running && !o.lobby.starting && !o.lobby.in_game && !o.lobby.queue ? o.lobby : null);
  const inLobbyNow = (l, name) => (l.members || []).some((m) => String(m.name).toLowerCase() === name.toLowerCase());
  const invitedNow = (name) => Date.now() - (S.inv.sent[name.toLowerCase()] || 0) < INVITE_GAP;
  // the button on a player's row: only while this player is in a lobby that has not started, and the other is online and not in it
  function inviteBtn(name, cls = "btn tiny") {
    const l = inviteLobby(S.online);
    if (!l || !Api.chatCall || isMe(name) || name === S.online.user || inLobbyNow(l, name)) return "";
    return `<button type="button" class="${cls}" data-lobbyinvite="${esc(name)}" ${invitedNow(name) ? "disabled" : ""} title="They get a private message with a Join button">${invitedNow(name) ? "Invited" : "Invite to my lobby"}</button>`;
  }
  const drawInviteBtns = () => { if (S.view === "chat") drawChat(); else if (S.view === "players" || S.view === "home") render(); };
  async function inviteSend(name) {
    if (invitedNow(name)) return;
    const l = inviteLobby(await Api.onlineInfo().catch(() => null));
    if (!l) return toast("You are not in a lobby now, or its game has started.", 4000);
    if (inLobbyNow(l, name)) return toast(`${name} is in your lobby already.`, 4000);
    const key = name.toLowerCase();
    if (invitedNow(name)) return;
    S.inv.sent[key] = Date.now();
    drawInviteBtns();
    const failed = (why) => { delete S.inv.sent[key]; drawInviteBtns(); toast(plainError(why, "That wasn't sent."), 6000); };
    const room = await chatApi("POST", "/api/v1/chat/rooms", { names: [name] });
    if (!room.ok) return failed(room.error);
    const r = await chatApi("POST", `/api/v1/chat/rooms/${room.room}/messages`, { text: LobbyInvite.text(l, window.I18N ? I18N.lang : "en") });
    if (!r.ok) return failed(r.error);
    setTimeout(drawInviteBtns, INVITE_GAP + 200);
    if (!chatRoom(room.room)) await chatOverview();
    if (r.line) chatAdd(r.line);
    drawChat();
    // (the server's word filter changed it, a code perhaps: it reached them as a line without a button)
    toast(r.line && LobbyInvite.parse(r.line.text) ? `${name} is invited to your lobby.` : `${name} got your message, but without a Join button.`, 4000);
  }
  // An invitation in this line: only in a private chat of two, from the other one
  function inviteOf(l) {
    const r = l.info || l.room <= 0 ? null : chatRoom(l.room);
    return r && r.kind === "private" && r.members.length === 2 ? LobbyInvite.parse(l.text) : null;
  }
  // What the server says of that lobby: { name, map, locked }, or null: it is closed or has started, or the one who invites isn't in it
  async function inviteCheck(from, inv) {
    if (inv.code) return { locked: true };  // (the server tells nothing of a locked lobby before its code is given)
    const r = await Api.onlineLobbyView(inv.id).catch(() => null);
    const v = r && r.ok && r.lobby;
    const there = v && (v.slots || []).filter((x) => x.kind === "player").map((x) => x.name).concat(v.observers || []).some((n) => String(n).toLowerCase() === from.toLowerCase());
    return there && v.id === inv.id && !v.in_game && !v.queue ? { name: String(v.name || ""), map: String(v.map || "") } : null;
  }
  // (quiet: that chat's bell is off. No Windows notice then, but the bar in the launcher shows)
  async function inviteHeard(l, inv, quiet) {
    const key = l.name.toLowerCase() + (quiet ? "|quiet" : "");  // (one heard quietly doesn't silence the next from another chat)
    if (S.mutedNames.includes(l.name) || Date.now() - (S.inv.heard[key] || 0) < INVITE_GAP) return;
    S.inv.heard[key] = Date.now();
    const user = S.chat.user, about = await inviteCheck(l.name, inv);
    if (S.chat.user !== user || S.mutedNames.includes(l.name)) return;
    if (!quiet) { if (about) Sounds.say("invite", l.id); else chatSound(l); }
    if (!about) return quiet ? undefined : notify(`Reforged · ${l.name}`, l.text);  // (over already: told as any private message is)
    if (!quiet) notify("Reforged", tr("{name} invites you to their lobby", { name: l.name }));
    if (S.view === "chat" && S.chat.room === l.room && document.hasFocus()) return;  // (the line itself has Join)
    S.inv.bar = { line: l.id, from: l.name, inv, about, user, at: Date.now(), looked: Date.now() };
    drawInviteBar();
  }
  const inviteAbout = (a) => (a.locked ? `<span>A locked lobby: its name shows once you are in it.</span>` : `<b data-no-i18n>${esc(a.name)}</b> <span class="faint" data-no-i18n>${esc((mapByFolder(a.map) || {}).name || a.map)}</span>`);
  const inviteJoinBtn = (line) => `<button type="button" class="btn primary tiny" data-invitejoin="${line}">${inLobby() ? "Leave and join" : "Join"}</button>`;
  function drawInviteBar() {
    if (Press.hold(drawInviteBar)) return;
    const b = S.inv.bar, old = document.getElementById("inviteBar");
    if (b && (S.chat.user !== b.user || S.mutedNames.includes(b.from) || (S.online && S.online.running) || (inLobby() && S.online.lobby.id === b.inv.id) || Date.now() - b.at > 600000)) S.inv.bar = null;
    if (!S.inv.bar) { if (old) old.remove(); return; }
    const html = `<div class="invite-text"><div><span>${esc(b.from)} invites you to their lobby</span></div><div>${inviteAbout(b.about)}</div></div><div class="row">${inviteJoinBtn(b.line)}<button type="button" class="btn ghost tiny" data-inviteno="1">Not now</button></div>`;
    if (old && old._html === html) return;
    const e = old || document.createElement("div");
    e.id = "inviteBar"; e.className = "invite-bar"; e.setAttribute("role", "alert");
    e._html = html;
    e.innerHTML = html;
    if (!old) document.body.appendChild(e);
  }
  // (with chatEnsure: the bar goes when the lobby closes, starts, or the one who invited has left it)
  async function inviteTick() {
    const b = S.inv.bar;
    if (b && !b.inv.code && Date.now() - b.looked > 15000) {
      b.looked = Date.now();
      const about = await inviteCheck(b.from, b.inv);
      if (S.inv.bar !== b) return;
      if (about) b.about = about; else S.inv.bar = null;
    }
    drawInviteBar();
  }
  // The invitation as the chat shows it. The newest of the other one has the lobby's name and Join, as long as it can be joined
  function inviteLineHtml(l, inv, list) {
    if (S.chat.me && l.user === S.chat.me.id) return `<span class="chat-text"><i>${esc(tr("You sent an invitation to your lobby."))}</i></span>`;
    const said = `<i>${esc(tr("{name} invites you to their lobby", { name: l.name }))}</i>`;
    const last = list.filter((x) => x.user === l.user && LobbyInvite.parse(x.text)).pop();
    if (last !== l || Date.now() / 1000 - l.at > INVITE_LIFE) return `<span class="chat-text">${said}</span>`;
    const k = S.inv.looks[l.id];
    if (!k || (!k.busy && Date.now() - k.at > 15000)) {
      const was = k && JSON.stringify(k.about);
      const now = S.inv.looks[l.id] = { at: Date.now(), busy: true, about: k && k.about, from: l.name, inv };
      inviteCheck(l.name, inv).then((about) => { Object.assign(now, { about, busy: false, at: Date.now() }); if (JSON.stringify(about) !== was) drawChat(); });
    }
    const a = (S.inv.looks[l.id] || {}).about;
    return `<span class="chat-text">${said}${a ? ` <span class="invite-in">${a.locked ? esc(tr("A locked lobby: its name shows once you are in it.")) : `<b>${esc(a.name)}</b>`} <button type="button" class="btn primary tiny" data-invitejoin="${l.id}">${esc(tr(inLobby() ? "Leave and join" : "Join"))}</button></span>` : ""}</span>`;
  }
  async function inviteJoin(line) {
    const b = S.inv.bar && S.inv.bar.line === line ? S.inv.bar : S.inv.looks[line];
    if (!b || S.inv.joining) return;
    S.inv.joining = true;
    try {
      const o = await Api.onlineInfo().catch(() => null);
      if (!o || !o.user) return;
      if (o.running) return toast("Finish your battle first.", 4000);
      const mine = o.member && o.lobby;
      if (mine && (b.inv.code ? mine.code === b.inv.code : mine.id === b.inv.id)) { S.inv.bar = null; drawInviteBar(); return go("multiplayer"); }
      if (mine && (mine.starting || (mine.host_id === o.me && (mine.members || []).length > 1))) return toast("Others are in your lobby: leave it first, then join.", 5000);
      if (!(await inviteCheck(b.from, b.inv))) {
        if (S.inv.looks[line]) S.inv.looks[line].about = null;
        if (S.inv.bar === b) S.inv.bar = null;
        drawInviteBar();
        drawChat();
        return toast(`That lobby is closed, or ${b.from} is not in it any more.`, 5000);
      }
      if (mine) { const r = await Api.onlineLeave(); if (r && !r.ok) return toast(plainError(r.error, "That didn't work."), 6000); }
      if (S.inv.bar && S.inv.bar.line === line) S.inv.bar = null;
      drawInviteBar();
      S.mpBrowse = false;
      go("multiplayer");
      await refreshOnline(true);  // (the games list: a lobby on another game version is told of before the join)
      await onlineDo(b.inv.code ? { code: b.inv.code } : { id: b.inv.id });
    } finally { S.inv.joining = false; }
  }

  // --- friends ---
  function friendsHtml() {
    if (!Api.onlineFriends) return "";
    const f = S.friends;
    const row = (x) => {
      const l = x.lobby;
      const where = l ? (l.in_game ? `in a battle on ${esc((mapOf(l.map) || {}).name || l.map)}` : `in ${l.queue ? "a ranked match" : "the lobby " + esc(l.name)} (${l.players})`) : x.online ? "online" : x.last_seen ? `last here ${esc(when(x.last_seen))}` : "offline";
      const join = l && !l.in_game && !l.locked && !l.queue && !inLobby() ? `<button type="button" class="btn primary tiny" data-joinlobby="${l.id}">Join</button>` : "";
      return `<div class="mod-row"><div>${nameLink(x.name)} ${x.rated ? `<span class="faint">${x.rating}</span>` : ""}<div class="faint" style="font-size:12px">${pdot(x.online)} ${where}</div></div>${join}${x.online ? inviteBtn(x.name) : ""}</div>`;
    };
    const list = !f ? (S.friendsError ? failState(S.friendsError, "Your friends", "friends") : listState("loading", "Looking for your friends…"))
      : !f.length ? listState("empty", "No friends yet", "Add one by name below, or from their page.")
      : f.slice().sort((a, b) => (b.online - a.online) || a.name.localeCompare(b.name)).map(row).join("");
    return `<div class="panel"><div class="panel-head"><span class="panel-title">Friends</span>${f ? `<span class="faint" style="font-size:12px">${f.filter((x) => x.online).length} online</span>` : ""}</div>
      <div class="panel-body">${list}<div class="row" style="gap:8px; margin-top:12px"><input type="text" id="friendName" placeholder="Add a friend by name" maxlength="20" value="${esc(S.friendDraft || "")}" style="flex:1"><button type="button" class="btn" id="friendAdd">Add</button></div></div></div>`;
  }
  let friendsBusy = false;
  async function loadFriends(quiet) {
    if (!Api.onlineFriends || !S.online || !S.online.user || (quiet && friendsBusy)) return;
    friendsBusy = true;
    let r;
    try { r = await askList(Api.onlineFriends(), "friends"); } finally { friendsBusy = false; }
    if (!r.ok) {
      // (0.17.0-test.2: no answer and no list yet: the Friends panels say so)
      if (!S.friends && !S.friendsError) { S.friendsError = r.error || "No answer."; if (S.view === "players" || S.view === "home") render(); }
      return;
    }
    S.friendsError = "";
    // (a friend just online: said, when the window is away)
    if (S.friends && quiet) {
      const was = Object.fromEntries(S.friends.map((x) => [x.name, x.online]));
      r.friends.filter((x) => x.online && was[x.name] === false).forEach((x) => notify("Reforged", tr("{name} is online", { name: x.name })));
    }
    const changed = JSON.stringify(r.friends) !== JSON.stringify(S.friends);
    S.friends = r.friends;
    if (changed && S.view === "players") render();
    if (changed && S.view === "chat") drawChat();
    // (0.17: the side bar's count of friends online, Home's friends, the games list's Friend marks)
    if (changed) { sbUpdate(); if (S.view === "home") render(); if (S.view === "multiplayer") drawOnline(false); }
  }
  async function friendChange(name, add) {
    if (!name) return toast("Type a player's name.", 3000);
    const r = await Api.onlineFriend(name, add);
    toast(r.ok ? (add ? `${r.name} is on your friends list.` : `${r.name} is off your friends list.`) : plainError(r.error, "That didn't work."), 4000);
    if (r.ok) { S.friendDraft = ""; await loadFriends(); if (S.profileData && S.profileData.name === r.name) render(); }
  }

  // --- the 1v1 queue ---
  // (lobby5, PR-117) While the player is in the search the launcher says so wherever they are: the dock (with Cancel), the
  // Ranked tab's clock and the Ranked page; the time is counted here, each second, from the server's seconds at the last answer.
  const queueOn = () => !!(S.queue && S.queue.queued);
  const queueSecs = () => (queueOn() ? Math.max(0, Math.floor((Date.now() - (S.queueSince || Date.now())) / 1000)) : 0);
  const queueClock = () => { const s = queueSecs(); return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`; };
  const queueSubText = () => { const q = S.queue || {}; return `${queueClock()} · ${q.in_queue || 1} in the queue · ratings within ${q.window || 200}`; };
  function queueSet(q) {  // the search as the server says it stands (null or not queued: out of it)
    clearInterval(S.queueTick);
    if (q && q.queued) {
      S.queue = q;
      S.queueSince = Date.now() - (q.seconds || 0) * 1000;
      S.queueTick = setInterval(() => {
        if (!queueOn()) return clearInterval(S.queueTick);
        document.querySelectorAll("[data-qsub]").forEach((n) => { n.textContent = (n.dataset.qsub === "dock" ? "Ranked 1v1 · " : "") + queueSubText(); });
        document.querySelectorAll("[data-qtab]").forEach((n) => { n.textContent = queueClock(); });
      }, 1000);
    } else S.queue = null;
    clearInterval(S.queueTimer);
    if (queueOn()) S.queueTimer = setInterval(queuePoll, 3000);
  }
  function queueHtml() {
    if (!Api.onlineQueue) return "";
    const q = S.queue;
    const ok = ready(onlineEngine());
    if (q && q.queued) {
      return `<div class="net-card" data-searching="1"><div class="row" style="justify-content:space-between; gap:12px"><div><div class="lbl">Ranked 1v1</div><b>Looking for an opponent…</b> <span class="muted" data-qsub="1">${queueSubText()}</span></div>
        <button type="button" class="btn" id="queueLeave">Cancel</button></div></div>`;
    }
    return `<div class="net-card"><div class="row" style="justify-content:space-between; gap:12px; flex-wrap:wrap"><div><div class="lbl">Ranked 1v1</div><span class="muted">An opponent near your rating, on one of the game's two-player maps; a rated game. ${S.me && S.me.rated ? `Your rating: <b>${S.me.rating}</b>.` : ""}</span></div>
      <button type="button" class="btn primary" id="queueJoin" ${ok ? "" : "disabled"}>Find a match</button></div></div>`;
  }
  async function queueDo(join) {
    const game = { engine: (onlineEngine() || {}).id || S.engine, fullscreen: S.fullscreen, size: S.size, faction: myFaction() };
    const r = await Api.onlineQueue(join, game);
    if (!r.ok) return toast(plainError(r.error, "That didn't work."), 6000);
    queueSet(join ? { queued: true, seconds: 0, in_queue: r.in_queue } : null);
    if (r.in_queue != null) S.queueInfo = { in_queue: r.in_queue };
    drawOnline(true);
    drawDock();
  }
  async function queuePoll() {
    const game = { engine: (onlineEngine() || {}).id || S.engine, fullscreen: S.fullscreen, size: S.size };
    const r = await Api.onlineQueuePoll(game);
    if (!r.ok) return;
    if (r.matched) {
      queueSet(null);
      toast("Match found: into its lobby", 5000);
      Sounds.say("start");
      notify("Reforged", tr("Match found: your ranked game is starting"));
      if (S.view !== "multiplayer") go("multiplayer");
      return refreshOnline(true);
    }
    const was = queueOn();
    queueSet(r.queued ? r : null);
    if (r.in_queue != null) S.queueInfo = { in_queue: r.in_queue };
    if (was !== queueOn()) drawDock();
    if (S.view === "multiplayer") drawOnline(false);
  }
  // (a ranked lobby: the host's launcher launches it as soon as both are Ready, nobody clicks)
  function queueAutoLaunch() {
    const l = S.online && S.online.lobby;
    if (!inLobby() || !l.queue || !lobbyHost() || l.starting || S.online.running || S.queueLaunched === l.id) return;
    if (lobbyProblems(l).length) return;
    S.queueLaunched = l.id;
    lobbyLaunch();
  }

  // --- the account's name (TODO 293) ---
  // (the server's word on it: the page follows, as the account file has already)
  function accountNamed(user) {
    if (!user || !user.name || !S.online || !S.online.user || user.name === S.online.user) return;
    const o = Object.assign({}, S.online, { user: user.name });
    syncPlayerName(o);
    S.online = o;
  }
  // (shown only when the server knows it: its answer about the account names the day, "name_from", 0 for now)
  function nameHtml() {
    if (!Api.onlineName || !S.me || typeof S.me.name_from !== "number") return "";
    const wait = S.me.name_from * 1000 > Date.now();
    return `<div id="acNameBox" style="margin-bottom:18px"><label class="lbl" ${wait ? "" : `for="acName"`}>Change your name</label>${wait
      ? `<p class="faint" style="font-size:12.5px; margin:0">You can change your name again from ${esc(when(S.me.name_from))}.</p>`
      : `<div class="fields" style="display:grid; gap:8px; max-width:320px"><input type="text" id="acName" placeholder="Your new name" maxlength="20" autocomplete="off" spellcheck="false">
          <input type="password" id="acPass" placeholder="Your password" autocomplete="current-password"></div>
          <div style="margin-top:10px"><button class="btn" id="acNameDo">Change the name</button></div>
          <p class="faint" style="font-size:12.5px; margin:10px 0 0">Once in 30 days. Your friends, rating and games stay yours. Your old name stays kept for you, and your page shows it for 60 days.</p>`}</div>`;
  }
  async function changeName() {
    const name = $("#acName").value.trim(), pass = $("#acPass").value, b = $("#acNameDo");
    if (!/^[A-Za-z0-9_-]{3,20}$/.test(name)) return toast("A name is 3 to 20 letters, digits, _ or -.", 5000);
    if (!pass) return toast("Type your password too.", 4000);
    b.disabled = true;
    const r = await Promise.resolve(Api.onlineName(name, pass)).catch((e) => ({ ok: false, error: String(e) }));
    if (!r.ok) {
      b.disabled = false;
      toast(plainError(r.error, "Not changed."), 7000);
      return loadMe();  // (changed meanwhile from another PC: the day is shown)
    }
    S.me = Object.assign({}, S.me, { user: r.user, name_from: r.name_from });
    accountNamed(r.user);
    if (S.view === "settings") { for (const i of document.querySelectorAll("#acName, #acPass")) i.value = ""; render(); }
    toast("Your name is changed.", 5000);
    refreshOnline(true);
  }

  // --- passwords ---
  async function changePassword() {
    const v = (id) => ($(id) ? $(id).value : "");
    if (v("#pwNew") !== v("#pwNew2")) return toast("The two new passwords differ.", 4000);
    const r = await Api.onlinePassword(v("#pwOld"), v("#pwNew"));
    toast(r.ok ? "Your password is changed." : plainError(r.error, "Not changed."), 5000);
    if (r.ok) ["#pwOld", "#pwNew", "#pwNew2"].forEach((id) => { if ($(id)) $(id).value = ""; });
  }
  async function resetPassword() {
    const v = (id) => ($(id) ? $(id).value.trim() : "");
    const r = await Api.onlinePasswordReset(v("#rsName"), v("#rsCode"), $("#rsNew") ? $("#rsNew").value : "");
    toast(r.ok ? "Your new password is set, and you're signed in." : plainError(r.error, "Not set."), 6000);
    if (r.ok) { S.forgot = false; refreshOnline(true); }
  }

  // --- crash reports ---
  async function crashOpen(file) {
    S.crash = { file, busy: false, preview: null };
    render();
    const r = await Api.crashPreview(file);
    S.crash.preview = r.ok ? r : { error: r.error };
    render();
  }
  function crashHtml() {
    const c = S.crash;
    if (!c) return "";
    const p = c.preview;
    return `<div class="panel" style="margin-bottom:16px"><div class="panel-head"><span class="panel-title">Send the crash to the developers</span></div><div class="panel-body">
      <p class="muted" style="margin-top:0; font-size:13px">The game's log goes to our server, with your Windows user name and your PC's name taken out. Only the server's admins read it.</p>
      ${!p ? `<div class="faint">Reading the log…</div>` : p.error ? `<div class="faint">${esc(plainError(p.error, "The log could not be read."))}</div>` : `<div class="faint" style="font-size:12px">${fileSize(p.bytes)}, ending:</div><pre class="report-chat">${esc(p.tail)}</pre>`}
      <div class="row" style="gap:8px; margin-top:10px"><input type="text" id="crashNote" placeholder="What were you doing? (optional)" maxlength="500" style="flex:1">
        <button type="button" class="btn primary" id="crashSend" ${!p || p.error || c.busy ? "disabled" : ""}>Send</button><button type="button" class="btn ghost" id="crashCancel">Cancel</button></div></div></div>`;
  }
  async function crashSend() {
    S.crash.busy = true;
    render();
    const r = await Api.crashSend(S.crash.file, ($("#crashNote") || {}).value || "");
    toast(r.ok ? `Sent (report #${r.id}). Thank you!` : plainError(r.error, "Not sent."), 6000);
    S.crash = r.ok ? null : Object.assign(S.crash, { busy: false });
    render();
  }

  // --- presets: a Skirmish setup saved by name ---
  function presetsHtml() {
    const list = S.presets;
    return `<div class="row" style="gap:6px; flex-wrap:wrap; margin-top:8px"><select id="presetSel" title="Your saved setups"><option value="">Saved setups…</option>${list.map((p, i) => `<option value="${i}" data-no-i18n>${esc(p.name)}</option>`).join("")}</select>
      <button type="button" class="btn ghost tiny" id="presetLoad">Load</button><input type="text" id="presetName" placeholder="Name to save as" maxlength="40" value="${esc(S.presetDraft || "")}" style="width:150px"><button type="button" class="btn ghost tiny" id="presetSave">Save</button><button type="button" class="btn ghost tiny" id="presetDel">Delete</button></div>`;
  }
  function presetSave() {
    const name = ((S.presetDraft || "").trim() || (mapOf(S.map) || {}).name || S.map).trim();
    if (!name) return;
    const p = { name: name.slice(0, 40), map: S.map, options: Object.assign({}, S.options), slots: JSON.parse(JSON.stringify(S.slots)), spectate: S.spectate,
      mods: modsOn().map((m) => m.uid) };
    S.presets = S.presets.filter((x) => x.name !== p.name).concat([p]).slice(-30);
    store.set("presets", S.presets);
    S.presetDraft = "";
    toast(`Saved: ${p.name}`, 3000);
    render();
  }
  async function presetLoad() {
    const p = S.presets[+(($("#presetSel") || {}).value)];
    if (!p) return toast("Pick a saved setup first.", 3000);
    S.map = p.map;
    S.options = Object.assign({}, S.options, p.options);
    S.slots = JSON.parse(JSON.stringify(p.slots));
    S.spectate = !!p.spectate;
    fitSlots();
    const refused = await simModsTo(p.mods || []);
    save();
    toast(refused.length ? refusedText(refused) : `Loaded: ${p.name}${mapOf(p.map) ? "" : " (you don't have its map)"}`, 3500);
    render();
  }
  function presetDel() {
    const i = +(($("#presetSel") || {}).value);
    if (!S.presets[i]) return;
    S.presets.splice(i, 1);
    store.set("presets", S.presets);
    render();
  }

  // An AI's rating for the balance, the drawn starts and the game quality (U3: from balanceTeams): one that never moves
  const AI_RATING = { reforged_novice: 0, reforged_apprentice: 200, reforged: 400, reforged_advanced: 700, reforged_extreme: 900,
    easy: 100, medium: 250, adaptive: 400, rush: 400, turtle: 400, tech: 400, random: 400,
    adaptivecheat: 600, rushcheat: 600, turtlecheat: 600, techcheat: 600, randomcheat: 600 };
  // (M28's: a guess until games have measured them)
  D.ais.filter((a) => M28.is(a.key)).forEach((a) => { const easy = /^m28aie/.test(a.key), cheats = /cheat$/.test(a.key); AI_RATING[a.key] = cheats ? (easy ? 700 : 1300) : easy ? 400 : 1000; });
  // An army's skill: an online lobby player's mean and uncertainty from the server; an AI's from AI_RATING, certain (100); a
  // Skirmish page's player a new player's (rating 0: 1500 ± 500)
  function skillOf(x) {
    if (x.kind === "ai") return { mu: (AI_RATING[x.ai] ?? 400) + 900, sigma: 100 };
    const mem = (x.kind === "player" && lobbyMember(x.user)) || {};
    const sigma = mem.sigma ?? 500;
    return { mu: mem.mu ?? (mem.rating || 0) + 3 * sigma, sigma };
  }
  // (U3, 2026-12-11) The start positions and the map drawn when a battle is launched (F-ui-125, F-ui-141): the page's or the
  // lobby's TeamSpawn and LobbyRandomMap. slots: the setup's starts ({ spot, kind, team, ... }, an army's kind human, player
  // or ai; closed ones not taken), map: its folder, online: an online lobby's (official maps only).
  // -> { map, spots, placed: [{ id, to, team }] } (id: the army's start now; map null when it stays), null when nothing is
  // drawn, or { error }
  const balancingSpawn = (v) => v === "autobalance" || /^balanced/.test(v || "");
  const drawnNow = (spawn, slots) => LobbyTeams.drawn(spawn) && !(balancingSpawn(spawn) && slots.filter(isArmy).length > 1 && slots.filter(isArmy).every((x) => !x.team));
  function drawBattle(options, slots, map, online) {
    // (lobby8: Autobalance and Balanced make two teams: with every army on its own team nothing is balanced, and the starts stay as
    // the lobby shows them. Before, those values put everyone on two teams although all had chosen "free for all".)
    const spawn = drawnNow(options.TeamSpawn || "fixed", slots) ? options.TeamSpawn : "fixed", pickMap = options.LobbyRandomMap || "off";
    if (!LobbyTeams.drawn(spawn) && pickMap === "off") return null;
    const armies = slots.filter(isArmy);
    let m = mapOf(map), newMap = null;
    if (pickMap !== "off") {
      const fit = S.maps.filter((x) => (x.players || 0) >= Math.max(2, armies.length) && (pickMap === "all" && !online ? true : x.source !== "yours"));
      if (!fit.length) return { error: "No map has starts enough for these armies." };
      m = fit[Math.floor(Math.random() * fit.length)];
      newMap = m.folder;
    }
    const n = newMap ? Math.max(2, m.players || 2) : slots.length;
    const place = (k) => (m && m.spots && m.spots[k - 1]) || {};
    // the starts an army may take: on a drawn map every one; else the setup's that aren't closed
    const starts = (newMap ? Array.from({ length: n }, (_, k) => k + 1) : slots.filter((x) => x.kind !== "closed").map((x) => x.spot))
      .map((spot) => ({ spot, x: place(spot).x, z: place(spot).z }));
    // where each army is before the draw: its own start (on a drawn map the same number when it has it, else the first free)
    const taken = new Set();
    const at = armies.map((x) => (!newMap || (x.spot <= n && !taken.has(x.spot)) ? (taken.add(x.spot), x.spot) : 0));
    armies.forEach((x, k) => { if (!at[k]) { at[k] = starts.map((s) => s.spot).find((s) => !taken.has(s)); taken.add(at[k]); } });
    const plain = armies.map((x, k) => Object.assign({ id: x.spot, at: at[k], team: x.team || 0 }, skillOf(x)));
    const placed = LobbyTeams.drawStarts(spawn, starts, plain) || plain.map((a) => ({ id: a.id, to: a.at, team: a.team }));
    return { map: newMap, spots: n, placed };
  }
  // The Skirmish page's battle with its draw: the page's own setup stays as it is
  function skirmishDrawn(config) {
    const d = drawBattle(config.options, S.slots, S.map, false);
    if (!d || d.error) return d;
    const by = Object.fromEntries(d.placed.map((p) => [p.id, p]));
    const slots = S.slots.filter(isArmy).map((s) => Object.assign({}, s, { spot: by[s.spot].to, team: by[s.spot].team })).sort((a, b) => a.spot - b.spot);
    return Object.assign({}, config, { map: d.map || config.map, slots });
  }
  // An online lobby's draw as the server's op (lobby.rs draw)
  function lobbyDrawOp(l) {
    const d = drawBattle(l.setup.options || {}, l.setup.slots, l.setup.map, true);
    if (!d || d.error) return d;
    return d.map ? { map: d.map, spots: d.spots, place: d.placed.map((p) => [p.to, p.id, p.team]) } : { arrange: LobbyTeams.asArrange(d.placed) };
  }
  // The game quality under the lobby's map (F-ui-125): Fixed starts, exactly two teams; null otherwise
  function lobbyQuality(st) {
    if (((st.options || {}).TeamSpawn || "fixed") !== "fixed") return null;
    return LobbyTeams.gameQuality(st.slots.filter(isArmy).map((x) => Object.assign({ team: x.team || 0 }, skillOf(x))));
  }

  // --- auto-teams in an online lobby (the host's): by rating, by the map's halves, or in quarters ---
  // (U1, 2026-12-11) The host's "close every open start" / "open every closed one": one change each, for the starts there are
  function startsHtml(st) {
    const open = st.slots.filter((x) => x.kind === "open").length, closed = st.slots.filter((x) => x.kind === "closed").length;
    // (TODO 273: the list's "By rating, two equal halves" as a button of its own; players had not found it there)
    const balance = !st.resume && !S.online.lobby.queue && st.slots.filter(isArmy).length > 1 ? `<button type="button" class="btn ghost" id="balanceRating" title="Two teams as equal as can be, by the players' ratings">Balance by rating</button>` : "";
    return `${open && !st.resume ? `<button type="button" class="btn ghost" data-lfill="1" title="An AI on ${open === 1 ? "the open start" : "each of the " + open + " open starts"}: the kind used last in this lobby">Fill with AI</button>` : ""}${balance}${open ? `<button type="button" class="btn ghost" data-lstarts="close" title="Close the ${open} open start${open === 1 ? "" : "s"}: nobody can sit there">Close open starts</button>` : ""}${closed ? `<button type="button" class="btn ghost" data-lstarts="open" title="Open the ${closed} closed start${closed === 1 ? "" : "s"}">Open closed starts</button>` : ""}`;
  }
  // (starts: the page a lobby is made on: the teams of the starts, before anybody sits there; by rating only once the players are here)
  function balanceHtml(starts = false) {
    return `<select id="balanceSel" title="${starts ? "Set every start's team" : "Set every army's team"}"><option value="">Balance teams…</option>${starts ? "" : `<option value="rating">By rating, two equal halves</option>`}<option value="oddeven">Odd starts against even</option><option value="topbottom">Top against bottom</option>
      <option value="leftright">Left against right</option><option value="quadrants">Four corners, four teams</option><option value="ffa">Free for all</option></select>`;
  }
  // Teams by where the starts are: [{ spot, x, z }] -> Map start -> team; null for a way it doesn't know
  function teamsByPlace(how, list) {
    const map = (f) => new Map(list.map((p, k) => [p.spot, f(p, k)]));
    if (how === "ffa") return map(() => 0);
    if (how === "oddeven") return map((p) => (p.spot % 2 ? 1 : 2));
    if (how === "topbottom" || how === "leftright") {
      const key = how === "topbottom" ? "z" : "x";
      return new Map(list.slice().sort((a, b) => a[key] - b[key]).map((p, k) => [p.spot, k < list.length / 2 ? 1 : 2]));
    }
    if (how !== "quadrants") return null;
    const xs = list.map((p) => p.x).sort((a, b) => a - b), zs = list.map((p) => p.z).sort((a, b) => a - b);
    const mx = xs[Math.floor(xs.length / 2)], mz = zs[Math.floor(zs.length / 2)];
    return map((p) => 1 + (p.x >= mx ? 1 : 0) + (p.z >= mz ? 2 : 0));
  }
  const startAt = (m, i) => ({ spot: i + 1, x: i, z: i, ...((m && m.spots && m.spots[i] && m.spots[i].x !== undefined) ? { x: m.spots[i].x, z: m.spots[i].z } : {}) });
  function balanceStarts(how) {
    const m = mapOf(S.map), list = hostSetup().slots.map((x, i) => [x, i]).filter(([x]) => x.kind !== "closed").map(([, i]) => startAt(m, i));
    const teams = teamsByPlace(how, list);
    if (!teams) return;
    hostChange({ teams: Object.fromEntries(teams) });
    toast("Teams set.", 2500);
  }
  // The host's balance, as one "arrange" change of the server's (U1, 2026-12-11; lobby-teams.js): the teams of every army, and,
  // By rating, which army sits in which start (two equal halves by rating's mean and uncertainty, every split tried)
  async function balanceTeams(how) {
    const l = S.online.lobby, st = l.setup, m = mapOf(st.map);
    const armies = st.slots.map((x, i) => ({ x, i })).filter((a) => a.x.kind === "player" || a.x.kind === "ai");
    if (how === "rating" && armies.length < 2) return toast("Two armies first.", 3000);
    let plain = armies.map((a) => Object.assign({ spot: a.x.spot, team: a.x.team || 0 }, skillOf(a.x)));
    let arrange;
    if (how === "rating") {
      const r = LobbyTeams.byRating(plain);
      if (!r) return toast("Two armies first.", 3000);
      arrange = r.arrange;
    } else {
      // (TODO 392: by where the map's starts are, the free ones too: whoever sits down there later is on the right side. By the
      // armies alone two players on the same side of the map were set against each other, and a free start kept its old team)
      const seats = st.slots.map((x, i) => ({ x, i })).filter((a) => a.x.kind !== "closed");
      const t = teamsByPlace(how, seats.map((a) => Object.assign(startAt(m, a.i), { spot: a.x.spot })));
      if (!t) return;
      plain = seats.map((a) => ({ spot: a.x.spot, team: a.x.team || 0 }));
      arrange = LobbyTeams.teamsOf(plain, (p) => t.get(p.spot));
    }
    if (!LobbyTeams.changes(plain, arrange)) return toast("The teams are balanced already.", 2500);
    const r = await Api.onlineChange({ arrange }, false);
    if (!r.ok) return toast(plainError(r.error, "That didn't work."), 6000);
    if (r.lobby && S.online) S.online.lobby = r.lobby;
    toast("Teams set.", 2500);
    refreshOnline(true);
  }

  // ---- [mapgen] (launcher 0.19.0, 2026-12-11) The map generator (src-tauri/src/mapgen.rs): a new map from a few
  // choices (the Generate a map window: from the Skirmish page, the Maps page and the lobby host's map list), or the map
  // a generated map's name names (a lobby's, a LAN game's, a replay's). The same name makes the same map on every PC, so
  // only the name travels and each player's launcher makes the map itself. The generator is downloaded the first time a
  // map is made (about 60 MB, its SHA-256 checked before it is unpacked); after that it needs no internet. ----
  const GEN_PREFIX = "neroxis_map_generator_";
  const isGen = (name) => /^neroxis_map_generator_\d{1,4}\.\d{1,4}\.\d{1,4}_[a-z2-7]{1,13}_[a-z2-7]{1,20}(_[a-z2-7]{1,13})?$/.test(String(name || ""));
  const GEN_SIZES = [256, 320, 384, 448, 512, 576, 640, 704, 768, 832, 896, 960, 1024];
  const genKm = (s) => String(Math.round((s / 51.2) * 100) / 100);
  const GEN_KINDS = [
    ["casual", "Casual", "Everything below can be chosen. The map and its preview show in the launcher."],
    ["tournament", "Tournament", "All random but the spawns, teams and size; the time it was made is mixed in."],
    ["blind", "Blind", "As Tournament, and its preview, starts and resources stay hidden until the battle."],
    ["unexplored", "Unexplored", "As Blind, and the map stays dark until your units explore it."],
  ];
  const GEN_DEFAULT = { kind: "casual", spawns: 6, teams: 2, size: 512, symmetry: "", fixedSeed: false, seed: "", style: "", custom: false,
    biome: "", terrain: "", resource: "", prop: "", reclaim: "", resources: "", count: 1, name: "" };
  S.gen = { cfg: Object.assign({}, GEN_DEFAULT, store.get("genCfg", {})), info: null, lists: null, busy: "", error: "", for: "play", made: {}, job: null };
  const genSave = () => store.set("genCfg", S.gen.cfg);
  const genVersion = () => (S.gen.info && S.gen.info.newest) || null;
  const genOf = (v) => ((S.gen.info && S.gen.info.versions) || []).find((x) => x.version === v);
  const genOffered = () => !!(Api.mapgenMake && S.gen.info && (S.gen.info.versions || []).length);
  // (TODO 254: what the name of a generated map says of it before it is made: its options are base-32, starts, size / 64, teams first)
  function genFacts(name) {
    if (!isGen(name)) return null;
    let bits = "";
    for (const c of name.slice(GEN_PREFIX.length).split("_")[2]) bits += "abcdefghijklmnopqrstuvwxyz234567".indexOf(c).toString(2).padStart(5, "0");
    const at = (i, d) => (bits.length >= 8 * i + 8 ? parseInt(bits.slice(8 * i, 8 * i + 8), 2) : d);
    return { players: at(0, 6), km: Math.round(at(1, 8) * 1.25), teams: at(2, 2) };
  }
  // (a generator's words said as they are; a download's coded error as the page says those)
  const genError = (e) => (coded(e) ? plainError(e, "try again in a moment.") : String(e || "That didn't work."));
  const GEN_WORDS = { EARLYAUTUMN: "Early Autumn", WINDINGRIVER: "Winding River" };
  const genWord = (w) => GEN_WORDS[w] || String(w).toLowerCase().replace(/_/g, " ").replace(/^\w/, (c) => c.toUpperCase());
  const genButton = (where) => (genOffered() ? `<button type="button" class="btn ghost ${where === "maps" ? "" : "tiny"}" data-genopen="${where}" title="A new map from the map generator">Generate a map</button>` : "");

  // (what the launcher knows of the generator: its versions, downloaded or not; the first ask a start also clears
  // generated maps unused for 30 days, and the map list is read again when it did)
  async function genInfo() {
    if (!Api.mapgenInfo) return null;
    const r = await Api.mapgenInfo().catch(() => null);
    if (r && r.ok) {
      S.gen.info = r;
      if (r.catalog) S.maps = (await Api.maps()).sort((a, b) => a.name.localeCompare(b.name));
    }
    return S.gen.info;
  }
  // (the generator `version` downloaded and checked, when it isn't here yet)
  async function genEnsure(version) {
    const v = genOf(version);
    if (!v || v.installed) return { ok: true };  // (a version this launcher doesn't know: mapgen_make says so)
    S.gen.busy = `Downloading the map generator (${mb(v.bytes)}, once)…`;
    genStatus();
    const r = await Api.contentInstall(v.id).catch((e) => ({ ok: false, error: String(e) }));
    await genInfo();
    if (Api.content) S.content = await Api.content().catch(() => S.content);
    if (!r.ok) S.gen.busy = "";
    return r;
  }
  // A map made, one after another (the generator takes a few GB of memory while it runs): from the window's choices, or
  // from a name ({ name }). The map list is read again after.
  function genMake(config) {
    const run = async () => {
      if (!S.gen.info) await genInfo();
      const version = config.name ? config.name.slice(GEN_PREFIX.length).split("_")[0] : genVersion();
      const got = await genEnsure(version);
      if (!got.ok) return got;
      S.gen.busy = config.name ? "Making the map from its name… A few seconds; a 20 km map up to half a minute."
        : config.count > 1 ? `Making ${config.count} maps… A few seconds each.` : "Making the map… A few seconds; a 20 km map up to half a minute.";
      genStatus();
      const r = await Api.mapgenMake(Object.assign({ version }, config)).catch((e) => ({ ok: false, error: String(e) }));
      S.gen.busy = "";
      if (r.ok) S.maps = (await Api.maps()).sort((a, b) => a.name.localeCompare(b.name));
      return r;
    };
    const p = (S.gen.job || Promise.resolve()).then(run, run);
    S.gen.job = p.catch(() => null);
    return p;
  }
  // The generated map `name` made on this PC when it isn't here (a lobby's, a LAN game's, a replay's): true once it is.
  // One at a time; its state for the lobby's words (genMissingText).
  const genRuns = {};
  function genFromName(name) {
    if (mapOf(name)) return Promise.resolve(true);
    if (!isGen(name) || !Api.mapgenMake) return Promise.resolve(false);
    if (genRuns[name]) return genRuns[name];
    S.gen.made[name] = { state: "making" };
    genRuns[name] = (async () => {
      const r = await genMake({ name });
      if (!r.ok) delete genRuns[name];  // (TODO 254: tried again when the lobby is joined again, or by its Try again)
      S.gen.made[name] = r.ok ? { state: "done" } : { state: "failed", error: genError(r.error) };
      if (!r.ok) toast("The generated map couldn't be made: " + genError(r.error), 9000);
      else toast("The generated map is made.", 3000);
      if (S.view === "multiplayer" && inLobby()) redrawLobby(); else render();
      if (inLobby() && S.online.lobby.setup.map === name) {
        lobbyNeedWatch();
        if (r.ok && S.autoPhase === "ready" && !lobbyMe().ready) notify("Reforged", tr("Your game can begin: press Ready"));
      }
      return !!r.ok;
    })();
    return genRuns[name];
  }
  // (a lobby's generated map not here yet, in words)
  // (TODO 254: how making the map of this name stands: "" here already or not one, "make", "failed")
  const genState = (name) => (!isGen(name) || mapOf(name) || !Api.mapgenMake ? "" : (S.gen.made[name] || {}).state === "failed" ? "failed" : "make");
  function genMissingText(name) {
    const s = S.gen.made[name];
    if (s && s.state === "failed") return `This generated map couldn't be made here: ${s.error}`;
    return S.gen.busy && s && s.state === "making" ? S.gen.busy : "Making this generated map from its name…";
  }
  // (TODO 253) Nothing says which copy of its map this replay or saved game was played on (an older launcher's, another player's), and
  // two different ones are here: it opens with the player's own, as always, and that is said
  async function mapUnsaid(r, save) {
    const i = r && r.ok && r.map && !mapHashIn(r.options, r.map) ? await readMapInfo(r.map, true) : null;
    if (!i || i.copies.length < 2 || i.copies[0].files === i.copies[1].files) return;
    toast(save ? "This saved game doesn't say which of your two copies of its map it was played on. It opens with the shared folder's copy."
      : "This replay doesn't say which of your two copies of its map it was played on. It opens with the shared folder's copy.", 9000);
    await new Promise((done) => setTimeout(done, 2500));  // (read before "Opening…" takes its place)
  }
  // (a replay's map, when it isn't here: a generated one is made first, one the map vault has is fetched from there.
  // false: said why, and the replay isn't opened. A map neither can give goes on to the game, as before.)
  async function mapForReplay(file, quiet) {
    if (!Api.replaySetup) return true;
    const r = await Api.replaySetup(file).catch(() => null);
    if (!quiet) await mapUnsaid(r);
    // (TODO 253: the copy it was played on is here, or the vault's is looked at; not had: the one here plays it, as before)
    const played = r && r.ok && r.map && !isGen(r.map) ? mapHashIn(r.options, r.map) : "";
    if (played && mapOf(r.map)) {
      const i = await readMapInfo(r.map, true);
      if (!i || !i.copies.length || i.copies.some((c) => c.files === played)) return true;
      const v = Api.vaultMaps && S.online && S.online.user ? await Api.vaultMaps(r.map).catch(() => null) : null;
      const hit = v && v.ok && (v.maps || []).find((x) => String(x.folder).toLowerCase() === r.map.toLowerCase() && x.status === "approved");
      const got = hit ? await toastWhile(() => "Getting the replay's map from the vault first…", Api.vaultMapGet(hit.id, played).catch(() => ({ ok: false }))) : null;
      if (got && got.ok && !got.differs) { S.maps = await Api.maps(); return true; }
      toast((await sharedOff("maps", [`${r.map}|${played}`])).length ? `This replay was played on another copy of its map. ${OFF_MAP} It opens with your copy and can go differently from how the game went.`
        : "This replay was played on another copy of its map, which isn't on this PC. It opens with your copy and can go differently from how the game went.", 9000);
      await new Promise((done) => setTimeout(done, 2500));
      return true;
    }
    if (!r || !r.ok || !r.map || mapOf(r.map) || /^(SCMP|X1MP|SCCA|X1CA)_/i.test(r.map)) return true;  // (the game's own maps and missions are in the install)
    if (isGen(r.map)) {
      if (!Api.mapgenMake) return true;
      toast("Making the replay's generated map first…", 5000);
      return genFromName(r.map);
    }
    const same = (a) => String(a || "").toLowerCase() === r.map.toLowerCase();
    S.maps = await Api.maps();  // (a map put in the folder since the list was read)
    if (S.maps.some((m) => same(m.folder)) || !Api.vaultMaps || !Api.vaultMapGet) return true;
    const v = await Api.vaultMaps(r.map).catch(() => null);
    const hit = v && v.ok && (v.maps || []).find((x) => same(x.folder) && x.status === "approved");
    if (!hit) {
      toast(`This replay's map (${r.map}) isn't on this PC${v && v.ok ? " and isn't in the map vault" : ""}.${(await sharedOff("maps", [r.map])).length ? " " + OFF_MAP : ""}`, 8000);
      return true;
    }
    toast("Getting the replay's map from the vault first…", 6000);
    const got = await Api.vaultMapGet(hit.id).catch((e) => ({ ok: false, error: String(e) }));
    if (!got.ok) { toast("The replay's map couldn't be fetched: " + plainError(got.error, "try again in a moment."), 8000); return false; }
    S.maps = await Api.maps();
    return true;
  }

  // ([replaymods] TODO 109) a replay's map, then its mods: false when the replay is not to be opened
  // (one at a time: a second press while files come only says so)
  async function filesForReplay(file, quiet) {
    if (S.replayFiles) { toast("Still getting the files of the replay you opened before.", 4000); return false; }
    S.replayFiles = true;
    try { return (await mapForReplay(file, quiet)) && (await modsForReplay(file, quiet)); } finally { S.replayFiles = false; }
  }
  // ([oldgame] TODO 97, part 3) The game version this replay is to be watched with: "" the installed one. A replay of another
  // version gets that version, fetched once by itself (about 45 MB; the last few are kept). With automatic downloads off, or
  // when it can't be had, the installed one plays it as before, and that is said.
  async function gameForReplay(file, save) {
    if (!Api.replayGame) return "";
    let r = await Api.replayGame(file, false).catch(() => null);
    if (!r || !r.ok || !r.build || r.ready) return (r && r.ok && r.ready && r.build) || "";
    const build = r.build;
    if (!window.CVault || CVault.state.auto) {
      r = await toastWhile(() => `${save ? `This game was saved with version ${build}. Getting that version to continue it…` : `This replay is from game version ${build}. Getting that version to watch it…`}${S.online && S.online.progress ? ` ${S.online.progress}` : ""}`, Api.replayGame(file, true).catch((e) => ({ ok: false, error: String(e) })));
      if (r.ok && r.ready) return build;
    }
    toast(save ? `This game was saved with version ${build}, which isn't on this PC. It opens with your version and can go differently from what you played.`
      : `This replay is from game version ${build}, which isn't on this PC. It opens with your version and can go differently from how the game went.`, 9000);
    await new Promise((done) => setTimeout(done, 2500));  // (read before "Opening…" takes its place)
    return "";
  }
  // (a toast that stays while `job` runs; `text` is asked again every 2 seconds)
  async function toastWhile(text, job) {
    toast(text(), 4000);
    const h = setInterval(() => toast(text(), 4000), 2000);
    try { return await job; } finally { clearInterval(h); }
  }
  // (TODO 245) A mod that made room for a fetched one of the same folder name: said once the fetch's own words were read, and kept
  // on the Installed page until the launcher closes
  function tellAside(text) {
    if (!(S.modsAside = S.modsAside || []).includes(text)) S.modsAside.push(text);
    setTimeout(() => toast(text, 12000), 3500);
  }
  window.addEventListener("mod-aside", (e) => tellAside(e.detail));
  window.addEventListener("map-aside", (e) => { S.mapsAside = (S.mapsAside || []).concat(e.detail); setTimeout(() => toast(e.detail, 12000), 3500); });
  // (0.23.11) A mod of the signed list (vaultmods.rs), fetched and waited for: { ok, error }
  async function signedModNow(folder) {
    const wait = () => new Promise((r) => setTimeout(r, 300));
    while (S.modJob && S.modJob.running) await wait();
    if (!(await getVaultMod(folder))) return { ok: false, said: true };
    while (S.modJob && S.modJob.folder === folder && S.modJob.running) await wait();
    const j = S.modJob || {};
    return j.folder === folder && j.phase === "done" ? { ok: true } : { ok: false, said: true };  // (watchVaultMod says why)
  }
  // The replay's sim mods that are not here: fetched by themselves (0.23.11), from the signed list or the
  // community vault; with automatic downloads off the player is asked first. One nobody has is named, and the player may
  // still try. `quiet` (Rehost): nothing asked, what is missing is named by the caller.
  async function modsForReplay(file, quiet) {
    if (!Api.replaySetup || !Api.cvLookup || !Api.cvModGet) return true;
    const r = await Api.replaySetup(file).catch(() => null);
    if (!r || !r.ok || !(r.mods || []).length) return true;
    // (TODO 245: one that is here in another version only is lacking too: the replay plays out wrong with it)
    const mineOf = (x) => S.mods.find((m) => m.uid === x.uid);
    // (but not one the lobby this player sits in uses: our folder holds one version, and the lobby's would go for the replay's)
    const inUse = (x) => inLobby() && (S.online.lobby.setup.mods || []).some((y) => y.uid === x.uid);
    const lacks = () => r.mods.filter((x) => modLacking(x) && !(mineOf(x) && inUse(x)));
    S.mods = await Api.mods();  // (the folder as it is now: a mod put in or taken out since the list was read)
    const missing = lacks();
    if (!missing.length) return true;
    const found = [], none = [], unasked = [], off = [], there = await modsInSharedOff(missing);  // (TODO 268)
    if (Api.vaultMods && !(S.modVault && S.modVault.ok)) await loadModVault();
    const look = (x, version) => Api.cvLookup({ kind: "mod", uid: x.uid, version, content: "" }).catch(() => null);
    for (const x of missing) {
      const played = f32Ver(x.version), mine = mineOf(x), signed = vaultModOf(x.uid);  // (the version played first, else the vault's newest when there is none here)
      if (signed && (!mine || sameVer(signed.version, played))) { found.push({ name: signed.name, signed: signed.folder }); continue; }
      let v = played ? await look(x, played) : null;
      if (!(v && v.ok && v.item) && !mine) v = await look(x, "");
      if (v && v.ok && v.item) found.push(v.item); else (there.includes(x) ? off : v && v.ok ? none : unasked).push(`${x.name || x.uid}${played ? ` v${played}` : ""}`);
    }
    const auto = !!(window.CVault && CVault.state.auto);
    let without = false;
    if (!quiet && (!auto || none.length || unasked.length || off.length)) {
      const said = await askReplayMods(found, none, unasked, off);
      if (!said) return false;
      without = said === "without";
    } else if (quiet && !auto) without = true;
    if (without) return true;
    for (const it of found) {
      const pct = () => (it.signed && S.modJob && S.modJob.running && S.modJob.folder === it.signed ? ` ${vaultPct(S.modJob)}%` : "");
      const got = await toastWhile(() => `Getting the mod ${it.name}${pct()}…`, it.signed ? signedModNow(it.signed) : Api.cvModGet(it.id).catch((e) => ({ ok: false, error: String(e) })));
      if (!got.ok) { if (!got.said) toast("The replay's mod couldn't be fetched: " + plainError(got.error, "try again in a moment."), 8000); return false; }
    }
    S.mods = await Api.mods();
    return true;
  }
  // "get", "without" or "" (closed)
  function askReplayMods(found, none, unasked, off) {
    const d = $("#replayModsDialog"), names = (l) => l.map((x) => `<li data-no-i18n>${esc(x)}</li>`).join("");
    $("#replayModsBody").innerHTML = `<p>This replay was played with mods you don't have, or have in another version. Without them it plays out wrong.</p>
      ${found.length ? `<p class="muted">In the Mod Vault:</p><ul>${names(found.map((x) => x.name))}</ul>` : ""}
      ${none.length ? `<p class="muted">Not in the Mod Vault:</p><ul>${names(none)}</ul>` : ""}
      ${unasked.length ? `<p class="muted">The Mod Vault can't be reached now, so these were not looked for:</p><ul>${names(unasked)}</ul>` : ""}
      ${off.length ? `<p class="muted">In the shared folder, which is switched off (Mod Vault, Installed):</p><ul>${names(off)}</ul>` : ""}
      ${found.length ? `<p class="faint">Mods run code on your computer. Download only mods from people you trust.</p>` : ""}`;
    $("#replayModsGet").hidden = !found.length;
    return new Promise((done) => {
      d.returnValue = "";
      d.addEventListener("close", () => done(d.returnValue === "get" || d.returnValue === "without" ? d.returnValue : ""), { once: true });
      d.showModal();
    });
  }

  // --- the Generate a map window ---
  async function openGen(where) {
    S.gen.for = where || "play";
    S.gen.error = "";
    const d = $("#genDialog");
    // (Enter in a field makes the map, as the window's button: not the form's Close)
    d.onkeydown = (e) => { if (e.key === "Enter" && e.target.tagName === "INPUT") { e.preventDefault(); genGo(); } };
    d.showModal();
    drawGen();
    await genInfo();
    if (genOf(genVersion()) && genOf(genVersion()).installed && !S.gen.lists) await genLists();
    drawGen();
  }
  async function genLists() {
    const r = await Api.mapgenLists(genVersion()).catch(() => null);
    if (r && r.ok) S.gen.lists = r;
  }
  const genOpt = (value, label, current) => `<option value="${esc(value)}" ${String(value) === String(current) ? "selected" : ""}>${esc(label)}</option>`;
  // (a list's choice: Random first, then the generator's own words)
  const genSelect = (key, label, list, extra = "") => {
    const c = S.gen.cfg;
    const words = list || [];
    const have = !c[key] || words.includes(c[key]);
    return `<label><span class="lbl">${label}</span><select data-gen="${key}" ${extra}>${genOpt("", "Random", c[key])}${words.map((w) => genOpt(w, genWord(w), c[key])).join("")}${have ? "" : genOpt(c[key], genWord(c[key]), c[key])}</select></label>`;
  };
  const genDensity = (key, label) => {
    const c = S.gen.cfg;
    return `<label><span class="lbl">${label}</span><select data-gen="${key}">${genOpt("", "Random", c[key])}${[0, 0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8, 0.9, 1].map((d) => genOpt(String(d), d === 0 ? "0 (least)" : d === 1 ? "1 (most)" : String(d), c[key])).join("")}</select></label>`;
  };
  function drawGen() {
    if (Press.hold(drawGen)) return;
    const d = $("#genDialog");
    if (!d || !d.open) return;
    const c = S.gen.cfg, info = S.gen.info, lists = S.gen.lists || {};
    const v = genOf(genVersion());
    const byName = !!c.name.trim();
    const casual = c.kind === "casual" && !byName;
    const spawns = [];
    for (let n = 2; n <= 16; n++) if (!c.teams || n % c.teams === 0) spawns.push(n);
    const teams = [0, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16];
    const kind = GEN_KINDS.find((k) => k[0] === c.kind) || GEN_KINDS[0];
    const left = (info && info.left_out) || [];
    $("#genNote").innerHTML = !info ? "Looking for the map generator…"
      : !v ? "This launcher has no map generator for this PC."
      : `<span>The community's map generator, version ${esc(v.version)}.</span> <span>${v.installed ? "It's on this PC: maps are made without the internet." : `It's downloaded the first time you make a map (${esc(mb(v.bytes))}, once) and checked before it's used.`}</span> <span>Every player makes the same map from its name, so other players get it without a download.</span>`;  // (each sentence on its own, for the translation: lang/ru.json)
    $("#genBody").innerHTML = `
      <fieldset class="gen-fs" ${byName ? "disabled" : ""}>
        <div class="gen-grid">
          <label><span class="lbl">Spawns</span><select data-gen="spawns">${spawns.map((n) => genOpt(n, String(n), c.spawns)).join("")}</select></label>
          <label><span class="lbl">Teams</span><select data-gen="teams">${teams.map((n) => genOpt(n, n ? String(n) : "No teams", c.teams)).join("")}</select></label>
          <label><span class="lbl">Map size</span><select data-gen="size">${GEN_SIZES.map((s) => genOpt(s, genKm(s) + " km", c.size)).join("")}</select></label>
          <label><span class="lbl">Type</span><select data-gen="kind" title="${esc(kind[2])}">${GEN_KINDS.map(([k, n]) => genOpt(k, n, c.kind)).join("")}</select></label>
        </div>
        <p class="faint gen-hint">${esc(kind[2])}</p>
        <fieldset class="gen-fs" ${casual ? "" : "disabled"}>
          <div class="gen-grid">
            ${genSelect("symmetry", "Symmetry", lists.symmetries)}
            <label class="gen-wide"><span class="lbl">Seed</span><span class="row gen-seed"><input type="checkbox" data-gen="fixedSeed" ${c.fixedSeed ? "checked" : ""} aria-label="Use a fixed seed" title="Use a fixed seed">
              <input type="text" data-gen="seed" value="${esc(c.seed)}" placeholder="Random" maxlength="20" ${c.fixedSeed ? "" : "disabled"} inputmode="numeric">
              <button type="button" class="btn ghost tiny" id="genReroll" ${c.fixedSeed ? "" : "disabled"} title="A new random seed">Reroll</button></span></label>
            ${genSelect("style", "Map style", lists.styles, c.custom ? "disabled" : "")}
            <label><span class="lbl">How many</span><select data-gen="count" ${c.fixedSeed ? "disabled" : ""}>${[1, 2, 3, 4, 5, 6, 7, 8, 9, 10].map((n) => genOpt(n, String(n), c.fixedSeed ? 1 : c.count)).join("")}</select></label>
          </div>
          <label class="gen-check"><input type="checkbox" data-gen="custom" ${c.custom ? "checked" : ""}> Use a custom style instead</label>
          <fieldset class="gen-fs" ${c.custom ? "" : "disabled"}>
            <div class="gen-grid">
              ${genSelect("terrain", "Terrain", lists.terrain_styles)}
              ${genSelect("biome", "Biome", lists.biomes || (info && info.safe_biomes))}
              ${genSelect("resource", "Resources", lists.resource_styles)}
              ${genDensity("resources", "Resource density")}
              ${genSelect("prop", "Props", lists.prop_styles)}
              ${genDensity("reclaim", "Reclaim density")}
            </div>
          </fieldset>
          ${v && !v.installed ? `<p class="faint gen-hint">The styles, terrains and the rest are listed once the generator is here; until then each is random.</p>` : ""}
        </fieldset>
      </fieldset>
      <div class="gen-name">
        <label><span class="lbl">Or make a map again from its name</span>
          <input type="text" data-gen="name" value="${esc(c.name)}" placeholder="neroxis_map_generator_(version)_(seed)_(options)" maxlength="100" spellcheck="false" data-no-i18n
            title="The name of a generated map: neroxis_map_generator_(version)_(seed)_(options). The same name makes the same map."></label>
      </div>
      ${left.length ? `<p class="faint gen-hint"><span>Not offered: the biomes ${esc(left.map(genWord).join(", "))}.</span> <span>They need art the original game doesn't have.</span> <span>A map that would need it isn't kept: a random one is made again with another seed.</span></p>` : ""}`;
    genStatus();
  }
  function genStatus() {
    if (inLobby() && S.view === "multiplayer" && !S.mpBrowse && genState(S.online.lobby.setup.map)) redrawLobby();  // (TODO 254: the download's words, then the making's)
    const s = $("#genStatus"), go = $("#genGo");
    if (!s || !go) return;
    s.textContent = S.gen.busy || S.gen.error || "";
    s.classList.toggle("bad", !S.gen.busy && !!S.gen.error);
    const v = genOf(genVersion());
    go.disabled = !!S.gen.busy || !v;
    go.textContent = S.gen.cfg.name.trim() ? "Make this map" : (v && !v.installed ? "Download and generate" : "Generate");
  }
  // (a field changed: kept, and the rows that hang on it drawn again; a text field's only kept, so typing isn't broken)
  function genField(t, typing) {
    const c = S.gen.cfg, k = t.dataset.gen;
    if (t.type === "checkbox") c[k] = t.checked;
    else if (["spawns", "teams", "size", "count"].includes(k)) c[k] = +t.value;
    else c[k] = t.value;
    if (k === "teams" && c.teams && c.spawns % c.teams) c.spawns = Math.max(c.teams, Math.min(16, Math.ceil(c.spawns / c.teams) * c.teams));
    if (k === "fixedSeed" && c.fixedSeed && !String(c.seed).trim()) c.seed = genSeed();
    S.gen.error = "";
    genSave();
    if (typing) {
      // (the name field turns the rest off as soon as it has text)
      if (k === "name") { const f = $("#genBody .gen-fs"); if (f) f.disabled = !!c.name.trim(); genStatus(); }
      return;
    }
    drawGen();
  }
  // (a random seed: a whole number, as the generator's own are, 64 bits signed)
  function genSeed() {
    const a = new Uint32Array(2);
    crypto.getRandomValues(a);
    return BigInt.asIntN(64, (BigInt(a[0]) << 32n) | BigInt(a[1])).toString();
  }
  // (the window's choices as the launcher's command takes them)
  function genConfig() {
    const c = S.gen.cfg;
    if (c.name.trim()) return { name: c.name.trim() };
    const out = { spawns: c.spawns, teams: c.teams, size: c.size, count: c.kind === "casual" && c.fixedSeed ? 1 : c.count };
    if (c.kind !== "casual") return Object.assign(out, { visibility: c.kind });
    if (c.fixedSeed) {
      if (!/^-?\d{1,19}$/.test(String(c.seed).trim())) return { error: "The seed is a whole number (up to 19 digits)." };
      out.seed = String(c.seed).trim();
    }
    if (c.symmetry) out.symmetry = c.symmetry;
    if (c.custom) {
      const num = (x) => (x === "" || x == null ? null : +x);
      out.custom = { biome: c.biome || null, terrain: c.terrain || null, resource: c.resource || null, prop: c.prop || null,
        reclaim: num(c.reclaim), resources: num(c.resources) };
    } else if (c.style) out.style = c.style;
    return out;
  }
  async function genGo() {
    if (S.gen.busy) return;
    const config = genConfig();
    if (config.error) { S.gen.error = config.error; return genStatus(); }
    if (config.name && !isGen(config.name)) { S.gen.error = "That isn't a generated map's name: neroxis_map_generator_(version)_(seed)_(options), in small letters."; return genStatus(); }
    S.gen.error = "";
    const r = await genMake(config);
    if (!r.ok) {
      S.gen.error = genError(r.error);
      genStatus();
      if (!genOf(genVersion()) || !S.gen.lists) { await genLists(); drawGen(); }
      return;
    }
    if (!S.gen.lists) await genLists();
    const made = r.maps || [];
    const first = made[0];
    $("#genDialog").close();
    if (first && S.gen.for === "lobby" && lobbyHost()) {
      S.lobbyMaps = false;
      await lobbyChange({ map: first, spots: Math.max(2, (mapOf(first) || {}).players || 2) }, false);
    } else if (first) {
      S.map = first;
      fitSlots();
      save();
      if (made.length > 1) S.filter.q = "Generated";
      if (S.gen.for === "maps") go("play"); else render();
    }
    const m = mapOf(first);
    toast(`${made.length > 1 ? `${made.length} maps made: the list shows the generated ones, the first picked` : `Made: ${m ? m.name : first}`}${r.dropped ? ` (${r.dropped} made again: they needed art the game doesn't have)` : ""}.`, 6000);
  }

  // ---- [mapmaker] (launcher 0.21.0, 2026-12-18) The Map Maker (src-tauri/src/mapmaker.rs), a tab of the Maps page: a map
  // made by the generator from a few choices (a fixed random seed each time, so "Another one" is the same choices with a
  // new seed), then adjusted on its preview: the starts dragged, mass and hydrocarbon spots added or taken away, a name and
  // a description given; saved as a copy in the player's own maps folder (a normal custom map from then on: the generator's
  // name no longer makes it); played at once as a skirmish against the AI; shared to the vault with the sharing licence. ----
  const MM_DEFAULT = { players: 4, teams: 2, size: 512, terrain: "", biome: "", resources: "" };
  const MM_RESOURCES = [["", "Random"], ["few", "Few"], ["normal", "Normal"], ["many", "Plenty"]];
  const MM_TOOLS = [["move", "Move", "Drag a start or a spot to move it."], ["mass", "Add mass", "Click the map to add a mass spot."],
    ["hydro", "Add hydrocarbon", "Click the map to add a hydrocarbon spot."], ["erase", "Remove", "Click a mass or hydrocarbon spot to take it away."]];
  S.mm = { cfg: Object.assign({}, MM_DEFAULT, store.get("mmCfg", {})), busy: "", error: "", folder: "", data: null, ed: null, tool: "move", name: "", desc: "",
    saved: null, dirty: false, warnings: [], info: null, drag: null };
  const mmOffered = () => !!(Api.mapmakerOpen && Api.mapmakerSave && genOffered());
  const mmSaveCfg = () => store.set("mmCfg", S.mm.cfg);
  // (the folder's path and the licence's words: from the program, so the page and the record are one text)
  async function mmInfo() {
    if (!Api.mapmakerInfo || S.mm.info) return S.mm.info;
    const r = await Api.mapmakerInfo().catch(() => null);
    if (r && r.ok) S.mm.info = r;
    return S.mm.info;
  }
  async function mmEnter() {
    await genInfo();
    const v = genOf(genVersion());
    if (v && v.installed && !S.gen.lists) await genLists();
    await mmInfo();
    if (S.view === "maps" && S.mapTab === "maker") render();
  }
  function mmCfgField(t) {
    const c = S.mm.cfg, k = t.dataset.mmcfg;
    c[k] = ["players", "teams", "size"].includes(k) ? +t.value : t.value;
    // (as the Generate a map window: teams that don't divide the players move the players to the next that do)
    if (k === "teams" && c.teams && c.players % c.teams) c.players = Math.max(c.teams, Math.min(16, Math.ceil(c.players / c.teams) * c.teams));
    S.mm.error = "";
    mmSaveCfg();
    render();
  }
  // A map made from the choices, with a new random seed; then its markers read for the page.
  async function mmMake() {
    const m = S.mm, c = m.cfg;
    if (m.busy || S.gen.busy) return;
    if (m.dirty && m.ed && !m.sure) { m.sure = true; render(); return toast("You have changes that aren't saved. Press Make map or Another one again to make a new map anyway.", 6000); }
    m.sure = false;
    const custom = { biome: c.biome || null, terrain: c.terrain || null };
    if (c.resources === "few") custom.resource = "LOW_MEX";
    else if (c.resources === "normal" || c.resources === "many") custom.resource = "BASIC";
    if (c.resources === "many") custom.resources = 1;
    m.busy = "Making the map…";
    m.error = "";
    render();
    const r = await genMake({ spawns: c.players, teams: c.teams, size: c.size, seed: genSeed(), count: 1, custom });
    m.busy = "";
    if (!r.ok) { m.error = genError(r.error); return render(); }
    if (!S.gen.lists) await genLists();
    await mmLoad((r.maps || [])[0]);
  }
  // A map's markers read (a map just made, or one of the player's own), the page's edit copy made
  async function mmLoad(folder) {
    const m = S.mm;
    if (!folder) return render();
    const r = await Api.mapmakerOpen(folder).catch((e) => ({ ok: false, error: String(e) }));
    if (!r.ok) { m.error = plainError(r.error, "That map can't be opened."); return render(); }
    const own = r.source !== "generated";
    Object.assign(m, { folder, data: r, tool: "move", dirty: false, warnings: [], error: "", drag: null,
      name: own ? r.name : "My new map", desc: own ? r.description : "",
      saved: r.saved_by_maker ? { folder, name: r.name } : null,
      ed: { starts: r.starts.map((p) => ({ id: p.id, x: p.x, z: p.z })), mass: r.mass.map((p) => ({ id: p.id, x: p.x, z: p.z })), hydro: r.hydro.map((p) => ({ id: p.id, x: p.x, z: p.z })) } });
    render();
  }
  const mmCounts = () => ({ s: S.mm.ed.starts.length, m: S.mm.ed.mass.length, h: S.mm.ed.hydro.length });
  // (a spot's place on the picture, as the start markers are: the preview is the map's square, a map not square centred)
  function mmAt(p) {
    const [w, h] = S.mm.data.size, L = Math.max(w, h);
    return `left:${((((L - w) / 2 + p.x) / L) * 100).toFixed(3)}%; top:${((((L - h) / 2 + p.z) / L) * 100).toFixed(3)}%`;
  }
  function mmMarks() {
    const ed = S.mm.ed;
    return ed.mass.map((p, i) => `<span class="mm-pt mm-mass" data-mmk="m:${i}" style="${mmAt(p)}" title="Mass spot"></span>`).join("")
      + ed.hydro.map((p, i) => `<span class="mm-pt mm-hydro" data-mmk="h:${i}" style="${mmAt(p)}" title="Hydrocarbon spot"></span>`).join("")
      + ed.starts.map((p, k) => `<button type="button" class="spot-mark mm-start" data-mmk="s:${k}" style="${mmAt(p)}; background:${D.colors[k % D.colors.length]}" title="Start ${k + 1}">${k + 1}</button>`).join("");
  }
  // Pointer work on the picture: a drag moves a marker (only its element while the pointer is down, the lists when it is
  // up); with an Add tool a click on the map adds a spot; with Remove a click on a spot takes it away.
  function mmPlace(stage, e, margin) {
    const m = S.mm, [w, h] = m.data.size, L = Math.max(w, h), a = m.data.area;
    const r = stage.getBoundingClientRect();
    const x = ((e.clientX - r.left) / r.width) * L - (L - w) / 2, z = ((e.clientY - r.top) / r.height) * L - (L - h) / 2;
    const snap = (v) => Math.floor(v) + 0.5;
    return { x: Math.min(Math.max(snap(x), a[0] + margin + 0.5), a[2] - margin - 0.5), z: Math.min(Math.max(snap(z), a[1] + margin + 0.5), a[3] - margin - 0.5) };
  }
  document.addEventListener("pointerdown", (e) => {
    const stage = e.target.closest && e.target.closest("#mmStage");
    const m = S.mm;
    if (!stage || !m.ed || m.busy || e.button !== 0) return;
    const mark = e.target.closest("[data-mmk]");
    if (mark) {
      const [kind, i] = mark.dataset.mmk.split(":");
      if (m.tool === "erase") {
        if (kind === "s") return toast("A start can't be removed: every army needs one.", 3500);
        (kind === "m" ? m.ed.mass : m.ed.hydro).splice(+i, 1);
        m.dirty = true;
        e.preventDefault();
        return render();
      }
      m.drag = { kind, idx: +i, el: mark, stage };
      try { stage.setPointerCapture(e.pointerId); } catch { /* the pointer is gone */ }
      e.preventDefault();
      return;
    }
    if (m.tool === "mass" || m.tool === "hydro") {
      const list = m.tool === "mass" ? m.ed.mass : m.ed.hydro;
      if (list.length >= (m.tool === "mass" ? m.data.limits.mass : m.data.limits.hydro)) return toast("That's as many as a map holds.", 3000);
      list.push(Object.assign({ id: "" }, mmPlace(stage, e, 1)));
      m.dirty = true;
      e.preventDefault();
      render();
    }
  });
  document.addEventListener("pointermove", (e) => {
    const d = S.mm.drag;
    if (!d) return;
    d.at = mmPlace(d.stage, e, d.kind === "s" ? 3 : 1);
    d.el.style.cssText = d.el.style.cssText.replace(/left:[^;]*;\s*top:[^;]*/, mmAt(d.at));
  });
  const mmDrop = (e) => {
    const m = S.mm, d = m.drag;
    if (!d) return;
    m.drag = null;
    try { d.stage.releasePointerCapture(e.pointerId); } catch { /* already released */ }
    if (!d.at) return;
    const p = (d.kind === "s" ? m.ed.starts : d.kind === "m" ? m.ed.mass : m.ed.hydro)[d.idx];
    if (p) { p.x = d.at.x; p.z = d.at.z; m.dirty = true; }
    render();
  };
  document.addEventListener("pointerup", mmDrop);
  document.addEventListener("pointercancel", mmDrop);
  // The adjusted map saved as the player's own: a new folder the first time, the same one after (the Map Maker's own
  // copies are written over, nothing else is).
  async function mmSave() {
    const m = S.mm;
    if (m.busy || !m.ed) return null;
    if (!m.name.trim()) { toast("Give the map a name.", 3500); return null; }
    m.busy = "Saving…";
    m.error = "";
    render();
    const pick = (l) => l.map((p) => ({ id: p.id || undefined, x: p.x, z: p.z }));
    const r = await Api.mapmakerSave({ source: m.folder, name: m.name.trim(), description: m.desc, starts: pick(m.ed.starts), mass: pick(m.ed.mass), hydro: pick(m.ed.hydro),
      replace: m.saved ? m.saved.folder : undefined }).catch((e) => ({ ok: false, error: String(e) }));
    m.busy = "";
    if (!r.ok) { m.error = plainError(r.error, "Not saved."); render(); toast(m.error, 8000); return null; }
    S.maps = (await Api.maps()).sort((a, b) => a.name.localeCompare(b.name));
    m.saved = { folder: r.folder, name: r.name };
    m.dirty = false;
    m.warnings = r.warnings || [];
    toast(`Saved as your map: ${r.name}`, 4000);
    render();
    return r;
  }
  // A skirmish on the map, 1v1 against the AI as the Skirmish page's preset does it; the map saved first when it isn't
  async function mmPlay() {
    const m = S.mm;
    if (!m.saved || m.dirty) { if (!(await mmSave())) return; }
    const f = m.saved.folder;
    if (!mapOf(f)) return toast("The map isn't on the list yet: press Look for new maps.", 5000);
    S.map = f;
    applyPreset("duel");
    go("play");
    const b = dockState().button;
    if (b && b.id === "launch" && !b.disabled) return launch();
    toast("The battle is set up on your map: press Launch when the game is ready.", 6000);
  }
  // The map in the vault's share form (the Installed tab), saved first when it isn't
  async function mmShare() {
    const m = S.mm;
    if (!(S.online && S.online.user)) return toast("Sign in on the Multiplayer page to share a map.", 4500);
    if (!m.saved || m.dirty) { if (!(await mmSave())) return; }
    S.share = { folder: m.saved.folder, author: S.online.user, permission: "author", note: "", description: m.desc || "", terms: false, rights: false, licence: "" };
    S.mapTab = "yours";
    mmInfo().then(() => { if (S.share) render(); });
    render();
  }
  function mapMakerView(tabs) {
    const m = S.mm, c = m.cfg, lists = S.gen.lists || {}, info = S.gen.info;
    const v = genOf(genVersion());
    const busy = S.gen.busy || m.busy;
    const spawns = [];
    for (let n = 2; n <= 16; n++) if (!c.teams || n % c.teams === 0) spawns.push(n);
    const teams = [0, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16];
    const pick = (key, label, words) => `<label><span class="lbl">${label}</span><select data-mmcfg="${key}" ${busy ? "disabled" : ""}>${genOpt("", "Random", c[key])}${(words || []).map((w) => genOpt(w, genWord(w), c[key])).join("")}${!c[key] || (words || []).includes(c[key]) ? "" : genOpt(c[key], genWord(c[key]), c[key])}</select></label>`;
    const own = S.maps.filter((x) => x.source === "yours");
    const folder = m.info && m.info.maps_folder ? `<p class="faint" style="font-size:12.5px; margin:8px 0 0"><span>Reforged's maps folder:</span> <span data-no-i18n>${esc(m.info.maps_folder)}</span></p>` : "";
    const help = `<div class="panel" style="margin-bottom:16px"><div class="panel-head"><span class="panel-title">Make a map</span></div><div class="panel-body">
        <p class="muted" style="margin:0 0 8px; font-size:13px; line-height:1.5">The Map Maker below makes a new map and lets you move its starts and resource spots, then play it or share it. To shape the terrain itself you need a map editor.</p>
        <p style="margin:0 0 8px; font-size:13px">Reforged Map Editor, coming later</p>
        <p class="muted" style="margin:0; font-size:13px; line-height:1.5">A map is one folder with its .scmap, _scenario.lua, _save.lua and _script.lua files. Put a map's folder in Reforged's maps folder and it shows in the Installed tab by itself.</p>${folder}
        ${Api.openFolder ? `<div style="margin-top:10px"><button class="btn ghost tiny" data-folder="maps">Open maps folder</button></div>` : ""}</div></div>`;
    const left = `<div class="panel"><div class="panel-head"><span class="panel-title">1. Make a map</span></div><div class="panel-body">
        <div class="gen-grid" style="grid-template-columns: 1fr 1fr">
          <label><span class="lbl">Players</span><select data-mmcfg="players" ${busy ? "disabled" : ""}>${spawns.map((n) => genOpt(n, String(n), c.players)).join("")}</select></label>
          <label><span class="lbl">Teams</span><select data-mmcfg="teams" ${busy ? "disabled" : ""}>${teams.map((n) => genOpt(n, n ? String(n) : "No teams", c.teams)).join("")}</select></label>
          <label><span class="lbl">Map size</span><select data-mmcfg="size" ${busy ? "disabled" : ""}>${GEN_SIZES.map((s) => genOpt(s, genKm(s) + " km", c.size)).join("")}</select></label>
          <label><span class="lbl">Resources</span><select data-mmcfg="resources" ${busy ? "disabled" : ""}>${MM_RESOURCES.map(([k, n]) => genOpt(k, n, c.resources)).join("")}</select></label>
          ${pick("terrain", "Terrain style", lists.terrain_styles)}
          ${pick("biome", "Biome", lists.biomes || (info && info.safe_biomes))}
        </div>
        ${v && !v.installed ? `<p class="faint gen-hint">The map generator is downloaded the first time you make a map (${esc(mb(v.bytes))}, once). The terrain styles are listed after that; until then each is random.</p>` : ""}
        <div class="row" style="gap:8px; margin-top:12px"><button type="button" class="btn primary" id="mmMake" ${busy || !v ? "disabled" : ""}>Make map</button>
          <button type="button" class="btn" id="mmAnother" ${busy || !m.ed ? "disabled" : ""} title="A new map with the same choices and a new seed">Another one</button></div>
        <p class="gen-status ${!busy && m.error ? "bad" : ""}" style="margin:10px 0 0" role="status">${esc(busy || m.error || "")}</p>
        ${own.length ? `<div style="margin-top:14px; border-top:1px solid var(--line); padding-top:12px"><label><span class="lbl">Or adjust a map of yours</span><select id="mmOpenOwn" ${busy ? "disabled" : ""}><option value="">Choose one…</option>${own.map((x) => `<option value="${esc(x.folder)}" ${x.folder === m.folder ? "selected" : ""} data-no-i18n>${esc(x.name)}</option>`).join("")}</select></label></div>` : ""}
      </div></div>`;
    let right;
    if (!m.ed) {
      right = `<div class="panel"><div class="panel-head"><span class="panel-title">2. Adjust it</span></div><div class="panel-body"><p class="faint" style="margin:0">Make a map to see it here. Then drag its starts, add or remove mass and hydrocarbon spots, name it, and play it or share it.</p></div></div>`;
    } else {
      const k = mmCounts(), pv = preview(mapOf(m.folder));
      const tool = MM_TOOLS.find((x) => x[0] === m.tool) || MM_TOOLS[0];
      const note = m.data.source === "generated" ? "This map was made by the generator. Once you save your changes it is a map of your own, and its name no longer makes it again." : "";
      right = `<div class="panel"><div class="panel-head"><span class="panel-title">2. Adjust it</span><span class="faint" style="font-size:12px">${m.saved ? `<span>Saved as</span> <span data-no-i18n>${esc(m.saved.name)}</span>${m.dirty ? " · <span>changes not saved</span>" : ""}` : "<span>Not saved yet</span>"}</span></div><div class="panel-body">
        <div class="row" style="gap:10px; flex-wrap:wrap; margin-bottom:10px"><div class="seg" role="group" aria-label="Tool">${MM_TOOLS.map(([key, n]) => `<button type="button" data-mmtool="${key}" class="${m.tool === key ? "on" : ""}" aria-pressed="${m.tool === key}">${n}</button>`).join("")}</div>
          <span class="faint" style="font-size:12.5px">${tool[2]}</span></div>
        <div class="mm-stage tool-${m.tool}" id="mmStage">${pv ? `<img src="${esc(pv)}" alt="" draggable="false">` : `<div class="map-spots gen-noimg${dieCls(m.folder, mapOf(m.folder))}" style="width:100%; height:100%"><span>No preview</span></div>`}${mmMarks()}</div>
        <p class="spot-hint"><span class="mm-key mm-key-s"></span> <span>start</span> <span class="mm-key mm-key-m"></span> <span>mass</span> <span class="mm-key mm-key-h"></span> <span>hydrocarbon</span> · <span>${k.s} starts, ${k.m} mass spots, ${k.h} hydrocarbon spots</span></p>
        ${m.warnings.length ? `<p class="gen-hint bad" style="color:var(--warn)">${m.warnings.map(esc).join(" ")}</p>` : ""}
        <div class="share-grid" style="margin-top:8px"><label class="lbl" for="mmName">Name</label><input type="text" id="mmName" maxlength="80" value="${esc(m.name)}" data-no-i18n>
          <label class="lbl" for="mmDesc">Description</label><input type="text" id="mmDesc" maxlength="1000" value="${esc(m.desc)}" placeholder="Optional" data-no-i18n></div>
        ${note ? `<p class="faint gen-hint">${note}</p>` : ""}
        <div class="row" style="gap:8px; margin-top:10px; flex-wrap:wrap"><button type="button" class="btn primary" id="mmSave" ${busy ? "disabled" : ""}>Save as my map</button>
          <button type="button" class="btn" id="mmPlay" ${busy ? "disabled" : ""}>Play it</button>
          <button type="button" class="btn" id="mmShare" ${busy || (window.CVault && !CVault.canShare()) ? "disabled" : ""} title="${window.CVault && !CVault.canShare() ? "Uploads open soon." : S.online && S.online.user ? "" : "Sign in on the Multiplayer page to share a map."}">Share to the vault</button></div>
      </div></div>`;
    }
    return `${tabs}${help}<div class="mm-grid">${left}${right}</div>`;
  }

  // --- the lobby's map and mods: from the vault, or from the host's launcher ---
  const lobbyAskKey = () => { const l = S.online.lobby, st = l.setup; return l.id + ":" + st.map + "|" + lobbyMapWant() + ":" + (st.mods || []).map(modAskKey).join(","); };
  async function fetchMissing() {
    if (!inLobby() || !Api.onlineWant || inMission()) return;  // (a mission is in every player's own game)
    const st = S.online.lobby.setup, key = lobbyAskKey();
    if (S.askedFor === key) return;
    S.askedFor = key;
    S.modsAsking = (S.modsAsking || 0) + 1;
    try { await fetchMissingNow(st, key); } finally { S.modsAsking--; render(); }
  }
  async function fetchMissingNow(st, key) {
    S.needHow = { map: "", mods: "" };  // (lobby8: where the missing things come from, for the "need" the server shows the others)
    // [mapgen] (a generated map: made here from its name, never asked of the vault or the host's launcher)
    if (mapOf(st.map)) await readMapInfo(st.map);
    if (!mapOf(st.map) && isGen(st.map) && Api.mapgenMake) genFromName(st.map);
    else if (!mapOf(st.map) || mapDiffers()) {  // (TODO 253: one of that name with other files is here: the host's is fetched beside it)
      const want = lobbyMapWant();
      let fromVault = false;
      // (vault3: the community vault's copy is offered in a notice in the lobby, or fetched when the player chose "always";
      // one a report took out is said so; any other answer goes on as before)
      const offered = window.CVault && Api.cvLookup ? await CVault.lobbyMap(st.map, want) : { state: "none" };
      if (offered.state !== "none") fromVault = true;
      if (!fromVault && Api.vaultMaps) {
        const v = await Api.vaultMaps(st.map);
        const hit = v.ok && v.maps.find((x) => x.folder.toLowerCase() === st.map.toLowerCase() && x.status === "approved");
        if (hit) {
          toast(`Getting ${hit.name} from the map vault…`, 4000);
          const r = await Api.vaultMapGet(hit.id, want);
          if (r.ok && r.differs) { fromVault = true; mapNotInVault(st.map, want); }  // (the host's launcher is not asked: the server passes on the vault's copy only)
          else if (r.ok) { fromVault = true; S.maps = await Api.maps(); render(); }
        }
      }
      if (!fromVault) {
        const r = await Api.onlineWant("map", st.map);
        if (r.ok && !mapOf(st.map)) toast("You don't have this map: asking the host's launcher for it…", 5000);
        if (want) mapNotInVault(st.map, want);
        S.needHow.map = "host";
      } else S.needHow.map = "vault";
    }
    // (TODO 245: a mod that is here with another version or other files is fetched too, beside the player's own copy)
    await lobbyHashes();
    const lacking = (st.mods || []).filter((x) => (lobbyHost() ? !S.mods.some((m) => m.uid === x.uid) : !modHere(x)));
    // (launcher 0.18.0: a mod the vault has is fetched from there, by the player's press: not asked of the host's launcher)
    if (lacking.length && Api.vaultMods && !(S.modVault && S.modVault.ok)) await loadModVault();
    const signed = [];
    for (const x of lacking) {
      // (TODO 245: the signed list's copy has the host's version but not his files: his exact ones first, if the community vault has them)
      const near = signedOf(x);
      if (near && lobbyHash(x) && lobbyHash(x) !== near.content && window.CVault && Api.cvLookup) {
        while (S.modJob && S.modJob.running) await new Promise((r) => setTimeout(r, 500));  // (the signed copy already on its way would take the exact one's place)
        if (S.askedFor !== key || !inLobby()) return;
        if ((await CVault.lobbyMod(x, true)).state === "vault") { S.needHow.mods = "vault"; continue; }
      }
      if (signedOf(x)) { S.needHow.mods = "vault"; signed.push(x); continue; }
      const cv = window.CVault && Api.cvLookup ? await CVault.lobbyMod(x, verHere(x)) : { state: "none" };
      if (cv.state !== "none") { S.needHow.mods = "vault"; continue; }  // (vault3: the community vault has it, or took it out)
      const folder = ((x.info || {}).location || "").split("/").filter(Boolean).pop();
      // (the same version with other files is here: played with, so the host's launcher is not made to send its copy, nor an admin
      // asked to approve it, for what may be a stray file)
      if (folder && !verHere(x)) { await Api.onlineWant("mod", folder); S.needHow.mods = S.needHow.mods || "host"; }
      if (cv.asked) S.modNoVault = Object.assign({}, S.modNoVault, { [modAskKey(x)]: true });  // (it answered; not: it can't be reached)
    }
    // (0.23.11: those of the signed list by themselves too, one after another, while the player is still in this lobby; one
    // cancelled is not begun again)
    if (!(window.CVault && CVault.state.auto)) return;
    for (const x of signed) {
      while (S.modJob && S.modJob.running) await new Promise((r) => setTimeout(r, 500));
      const v = signedOf(x);
      if (!v || modHere(x) || S.askedFor !== key || !inLobby()) continue;
      // (the list read again before "asking" ends: the copy that is there now was said to differ)
      if ((await signedModNow(v.folder)).ok) S.mods = await Api.mods();
    }
  }
  // (lobby8, server 0.7.9) What this PC lacks for the lobby, said to the server so every member's card shows it: the map and the
  // mods missing, where they come from (the vault, or the host's launcher) and how far a vault download is. Sent only when it
  // changes, and only to a server that knows the word ("need_ok"); an older one is not told (it would take it for a move).
  function lobbyNeedWatch() {
    if (!inLobby() || !Api.onlineChange) return;
    const l = S.online.lobby, st = l.setup;
    if (!l.need_ok || S.online.running || l.starting) return;
    // (TODO 254: a generated map that this launcher is making, or could not: the server then gives its player longer to press Ready, or
    // the lobby another map)
    const gen = genState(st.map);
    const mapMiss = !mapOf(st.map) || mapDiffers();
    const lack = (st.mods || []).filter((x) => !S.mods.some((m) => m.uid === x.uid));
    const diff = lobbyHost() ? [] : lobbyModBlocks().filter((d) => !lack.some((x) => x.uid === d.uid));
    const names = lack.map((x) => lobbyModName(x)).concat(diff.map((d) => d.name || d.uid)).slice(0, 8);
    const how = (mapMiss && gen) || (S.needHow && (mapMiss ? S.needHow.map : S.needHow.mods)) || "";
    const job = S.modJob && S.modJob.running ? vaultPct(S.modJob) : null;
    const need = mapMiss || names.length ? { map: mapMiss, mods: names, how, pct: job != null && how === "vault" ? Math.floor(job / 10) * 10 : undefined } : null;
    const key = l.id + "|" + (need ? JSON.stringify(need) : "");
    if (S.needSent === key) return;
    if (!need && !S.needSent && !isGen(st.map)) { S.needSent = key; return; }  // (nothing lacked, nothing said before: nothing to clear; with a generated map the server is told that it is here)
    S.needSent = key;
    Api.onlineChange({ need: need || { map: false, mods: [] } }, true).catch(() => {});
  }

  // --- the mod vault (launcher 0.18.0): mods too large to pass on in a lobby, published once, each checked before it is
  // unpacked (src-tauri/src/vaultmods.rs); one download at a time, its state asked for twice a second while it runs ---
  const vaultModOf = (uid) => ((S.modVault && S.modVault.ok && S.modVault.mods) || []).find((v) => v.uid === uid);
  // (a player's wish, 2027-01-01) Whether a mod works with this game, as far as the launcher can tell: the Reforged team's own edition of it, or a battle
  // here with it on that went well (brokenmods.rs). One that does not work has its own mark and reason; of the others nothing is known yet, and that is said
  const modMark = (m) => {
    if (m.builtin || m.shipped || m.broken || m.selectable === false) return "";
    const v = vaultModOf(m.uid), tag = (cls, text, tip) => ` <span class="tag ${cls}" data-modmark="${cls || "none"}" style="font-size:10.5px" title="${tip}">${text}</span>`;
    if (v && sameVer(v.version, m.version)) return tag("accent", "Works in Reforged", "The Reforged team's own edition: made for this game and tried with it.");
    if (m.worked) return tag("accent", "Worked here", "It was on in a battle on this PC that began and had no error from it.");
    return tag("", "Not tried yet", "Nothing is known about it yet: it is not one of the Reforged team's editions, and no battle on this PC has had it on since it or the game changed.");
  };
  // (the lobby's mods this PC lacks that the vault has)
  const lobbyVaultMissing = () => (inLobby() ? (S.online.lobby.setup.mods || []) : []).filter((x) => !S.mods.some((m) => m.uid === x.uid)).map(signedOf).filter(Boolean);
  const vaultJobText = (j) => (j.phase === "download" ? `Downloading: ${mbOf(j.done || 0)} of ${mbOf(j.total || 0)}` : j.phase === "check" ? "Checking the download"
    : j.phase === "unpack" ? `Unpacking: ${mbOf(j.done || 0)} of ${mbOf(j.total || 0)}` : "");
  const vaultPct = (j) => (j && j.total ? Math.min(100, Math.round((j.done * 100) / j.total)) : 0);
  // (a download that didn't come through (its server's answer, the connection) said as such: not as the game server's)
  const vaultError = (why) => (/server answered|can't be reached|broke off|sent another part|too many times/i.test(String(why || ""))
    ? "The download didn't come through. Try again later: what came is kept." : plainError(why, "Not installed."));
  async function loadModVault() {
    if (!Api.vaultMods) return;
    S.modVault = await Api.vaultMods().catch((e) => ({ ok: false, error: String(e) }));
    drawMods();
    if (inLobby() || S.view === "mods") render();
  }
  async function getVaultMod(folder) {
    if (!Api.vaultModGet) return;
    const r = await Api.vaultModGet(folder);
    if (!r.ok) { toast(plainError(r.error, "Not installed."), 9000); return false; }
    const v = ((S.modVault && S.modVault.mods) || []).find((x) => x.folder === folder) || {};
    S.modJob = { folder, name: v.name || folder, phase: "download", done: 0, total: v.bytes || 0, running: true };
    drawMods();
    render();
    watchVaultMod();
    return true;
  }
  // (the bars and their words changed in place while it runs; the windows drawn again when it ends)
  function drawVaultProgress() {
    const j = S.modJob;
    if (!j) return;
    document.querySelectorAll(".vault-job-text").forEach((e) => { e.textContent = vaultJobText(j); });
    document.querySelectorAll(".vault-bar i").forEach((e) => { e.style.width = vaultPct(j) + "%"; });
  }
  function watchVaultMod() {
    if (S.modJobTimer) return;
    S.modJobTimer = setInterval(async () => {
      const j = await Api.vaultModState().catch(() => null);
      if (!j) return;
      S.modJob = j;
      if (j.running) return drawVaultProgress();
      clearInterval(S.modJobTimer);
      S.modJobTimer = null;
      if (j.phase === "done") { toast(`${j.name} is installed.${inLobby() ? "" : " Turn it on in your sim mods."}`, 6000); if (j.aside) tellAside(j.aside); }
      else if (j.phase === "error") toast(vaultError(j.error), 10000);
      else if (j.phase === "cancelled") toast("Stopped. What was downloaded is kept: Install takes it up from there.", 6000);
      S.mods = await Api.mods();
      await loadModVault();
      render();
    }, 500);
  }
  async function removeVaultMod(folder, uid) {
    const v = ((S.modVault && S.modVault.mods) || []).find((x) => x.folder === folder) || {};
    const r = await Api.vaultModRemove(folder, uid);
    if (window.VaultUpd) VaultUpd.askShared();
    toast(r.ok ? `${v.name || folder} is deleted from this PC. The vault has it whenever you want it again.` : plainError(r.error, "Not removed."), 6000);
    S.mods = await Api.mods();
    await loadModVault();
  }

  // --- a replay by its number ---
  async function openReplayNumber(how) {
    const n = parseInt((($("#replayNo") || {}).value || "").replace(/[^0-9]/g, ""), 10);
    if (!n) return toast("Type a replay's number (as #123).", 3000);
    if (how === "rehost") return rehostVault(n);
    return watchVault(n);
  }
  // ---- (vault3) the community vault's part of the page: its hooks ----
  if (window.CVault) {
    CVault.init({ S, render, toast, plainError, askList, failState, loadVaultMaps,
      afterInstall: async () => { S.maps = (await Api.maps()).sort((a, b) => a.name.localeCompare(b.name)); S.mods = await Api.mods(); drawMods(); render(); },
      mapLacks: async (f) => { if (!mapOf(f)) return true; await readMapInfo(f); return mapDiffers(); }, mapNotInVault: (f, w) => mapNotInVault(f, w),  // (TODO 253)
      verHere: (x) => verHere(x) });  // (an arrow: verHere is made further down)
  }
  // ---- (vault5, 0.22.3) update notices for what came from the vault: vaultupd.js asks, draws and applies; these are its hooks ----
  // ---- (launcher 0.23.0, rsurv1) the Reforged Survival tab: survival.js draws it and starts its games; these are its hooks ----
  if (window.Survival) {
    Survival.init({ nameIn, S, Api, toast, render, plainError, gameForReplay, go, mapOf, engineOf, launchKind, installed, gameBuild, buildNo, pageHead, loc, defaultColors: DEFAULT_COLORS, builtinMaps,
      refreshLists: async () => { S.maps = (await Api.maps()).sort((a, b) => a.name.localeCompare(b.name)); } });
  }
  // ---- (campaign.js) the campaign page: the missions' times and their boards ----
  if (window.Campaign) {
    Campaign.init({ nameIn, S, Api, toast, render, plainError, gameForReplay, go, pageHead, canStart: () => canDo("campaign") && buildNo() >= 43,
      day: (t) => new Date(t * 1000).toLocaleDateString(loc(), { dateStyle: "medium" }) });
  }
  // ---- (coop.js, TODO 265) Campaign > Co-op: a mission for several players ----
  if (window.Coop) {
    Coop.init({ S, Api, render, plainError, calledOff, preview, putHtml, nameIn, chatName, codeBox, flagOf, memberNeeds, gameServerHtml, lobbyProblems, lobbyMissing, lobbyHost, lobbyChange, onlineDo, inLobby, inMission, buildNo, toast, refreshOnline,
      engineFor: canDo,
      onPage: onlinePage, gameReady: () => ready(onlineEngine()), chatPanel: (l) => lobbyChatPanel(S.online, l, []), rejoinHtml, saves: () => ours(S.saves).filter((r) => r.online), seats: seatLinks });
  }
  // ---- (launcher 0.23.3, pg-launcher) the survival playground under the Reforged Survival tab: playground.js draws the cards and starts the games ----
  if (window.Playground) {
    Playground.init({ S, Api, toast, render, plainError, go, engineOf, launchKind, installed, gameBuild, buildNo, defaultColors: DEFAULT_COLORS, builtinMaps,
      refreshLists: async () => { S.maps = (await Api.maps()).sort((a, b) => a.name.localeCompare(b.name)); },
      hostOnline: (spec) => onlineDo({ playground: spec }) });
  }
  // ---- ([keypage] launcher 0.23.13) Settings > Hotkeys: hotkeys.js ----
  if (window.Hotkeys) Hotkeys.init({ S, Api, toast, render, pageHead });
  // ---- (launcher 0.24.0) the graphics pack: a card on Home, a panel in Settings: unitmodels.js ----
  if (window.UnitModels) UnitModels.init({ S, Api, toast, buildNo, putHtml, plainError });
  // ---- ([unitdb] launcher 0.23.13) Library > Units: unitdb.js ----
  if (window.UnitDb) UnitDb.init({ S, Api, render, pageHead, engine: () => S.engine, build: () => gameBuild() || "" });
  // ---- (launcher 0.23.2, loud2) the LOUD mode tab: loud.js draws it and starts its games; these are its hooks ----
  if (window.Loud) {
    Loud.init({ loudAi, S, Api, toast, render, plainError, go, pageHead, mapOf, engineOf, launchKind, installed, defaultColors: DEFAULT_COLORS });
  }
  if (window.VaultUpd) {
    VaultUpd.init({ S, Api, toast, render, plainError, setCount,
      // (an update of the signed mod vault's: its own download job, watched by watchVaultMod; the notice waits for it)
      startVaultMod: async (folder) => {
        if (!Api.vaultModGet) return { ok: false, error: "Not available." };
        const r = await Api.vaultModGet(folder);
        if (!r.ok) return r;
        const v = ((S.modVault && S.modVault.mods) || []).find((x) => x.folder === folder) || {};
        S.modJob = { folder, name: v.name || folder, phase: "download", done: 0, total: v.bytes || 0, running: true };
        drawMods();
        watchVaultMod();
        return { ok: true };
      },
      // (the lists the pages draw, read again after an update)
      refreshLists: async () => {
        S.maps = (await Api.maps()).sort((a, b) => a.name.localeCompare(b.name));
        if (!mapOf(S.map) && S.maps.length) S.map = S.maps[0].folder;
        S.mods = await Api.mods();
        S.modsHidden = Api.modsHidden ? await Api.modsHidden().catch(() => []) : [];
        await loadModVault();
        drawMods();
      } });
  }
  // ---- launches watched (0.18.3): a launch refused says its code (RF-501/502); a game that ends in its first seconds
  // says why from its exit code and log (RF-502/503/504); the dock keeps it until the next start ----
  if (Api.launchWatch) {
    const rawLaunch = Api.launch;
    Api.launch = async (config) => {
      S.launchError = null;
      const again = () => Api.launch(config);
      const r = await rawLaunch(config).catch((e) => ({ ok: false, error: String(e) }));
      if (r && !r.ok && !r.preview) {
        if (coded(r.error)) { S.launchError = r.error; S.lastLaunch = again; Problems.raise(r.error, "launch", { retry: again }); drawDock(); }
      } else if (r && r.ok && !r.preview) {
        S.lastLaunch = again;
        reopenLater();
        Api.launchWatch().then((w) => {
          if (!w || !w.verdict) return;
          S.launchError = w.verdict;
          Problems.raise(w.verdict, "launch", { retry: again });
          toast(plainError(w.verdict), 9000);
          drawDock();
        }).catch(() => {});
      }
      return r;
    };
  }
  // ([oldsave]) The game's Load window, asked for a save another version wrote, closes the game and leaves the save's name: it is
  // continued here with that version. One look at a time, until the game has ended.
  let reopening = false;
  async function reopenLater() {
    if (reopening || !Api.reopenWatch) return;
    reopening = true;
    const r = await Api.reopenWatch().catch(() => null);
    reopening = false;
    if (!r || !r.ok || !r.file) return;
    if (Api.saves) S.saves = await Api.saves().catch(() => S.saves);
    const same = (a, b) => String(a).replace(/\//g, "\\").toLowerCase() === String(b).replace(/\//g, "\\").toLowerCase();
    const save = ours(S.saves).find((x) => same(x.file, r.file));
    if (save) continueSave(save.file);
    else toast("The saved game the game asked for wasn't found. Continue it on the Replays page.", 7000);
  }
  // ---- updates for an installed copy: the dock says so, with Continue ----
  // (0.18.3: "Checking for the game…" while it runs; a failure kept in S.updateError with its code, shown in the dock
  // and its window opened the first time; a game program gone after a good install is RF-404, S.gameVanished)
  // (launcher 0.20.4, PR-79: the check never holds the window: it runs in the background with a few seconds for each route,
  // says so in the dock and in Settings, and runs on demand from the Check for updates button; one at a time)
  let updateRun = null;
  function checkUpdate(byHand) {
    if (window.VaultUpd) VaultUpd.check(false);  // (vault5: the vault's maps and mods with a newer version: at the start and every half hour)
    if (updateRun) return updateRun;
    updateRun = checkUpdateNow(byHand).finally(() => { updateRun = null; });
    return updateRun;
  }
  async function checkUpdateNow(byHand) {
    if (!Api.updateCheck) { S.updateDone = true; return; }
    const before = JSON.stringify([S.update, S.updateError, S.gameVanished]);
    S.updateChecking = true;
    if (!S.updating) { drawDock(); updStatusDraw(); }
    const u = await Api.updateCheck().catch((e) => ({ ok: false, error: String(e) }));
    S.updateChecking = false;
    S.updateDone = true;
    S.updateAt = Date.now();
    S.updateRoute = u.ok && u.route ? u.route : "";
    if (u.ok) { S.update = u; S.updateError = null; Problems.clear("update"); }
    else S.updateError = coded(u.error) ? u.error : "RF-900|" + (u.error || "The update check gave no answer.");
    S.gameVanished = u.vanished || null;
    if (S.updateError) Problems.raise(S.updateError, "update", { retry: recheckAll });
    if (S.gameVanished) Problems.raise(S.gameVanished, "install", { retry: recheckAll });
    if (!S.updating) { drawDock(); updStatusDraw(); }
    if (byHand && !S.updateError && !S.updating) {
      const x = S.update || {};
      toast(x.game || x.launcher ? "An update is ready: press Continue." : "Everything is up to date.", 4000);
    }
  }
  // The update line: what the check is doing or did (the dock's small line, Settings' Updates panel)
  function updStatusText() {
    if (S.updateChecking || !S.updateDone) return "Checking for updates in the background. The launcher works meanwhile.";
    if (S.updateError) return "The last check didn't get an answer.";
    const x = S.update || {};
    return x.game || x.launcher ? "An update is ready." : "Up to date.";
  }
  const hhmm = (ms) => new Date(ms).toLocaleTimeString(loc(), { hour: "2-digit", minute: "2-digit" });
  function updRowHtml() {
    const busy = S.updateChecking || !S.updateDone;
    return `<div class="dock-upd"><button type="button" class="btn tiny ghost" data-dockact="checkupd" ${busy ? "disabled" : ""}>${busy ? "Checking…" : "Check for updates"}</button>`
      + `<span class="faint">${busy ? "Checking for updates…" : S.updateError ? "Updates not checked" : "Updates checked"}${!busy && S.updateAt ? ` <span data-no-i18n>${esc(hhmm(S.updateAt))}</span>` : ""}</span></div>`;
  }
  function updPanelHtml() {
    const busy = S.updateChecking || !S.updateDone;
    const route = S.updateRoute ? `<p class="faint" style="font-size:12px; margin:10px 0 0">${esc(RF.w("routeLast", { route: RF.w("route_" + S.updateRoute) }))}</p>` : "";
    return `<div class="panel" id="updPanel"><div class="panel-head"><span class="panel-title">Updates</span></div><div class="panel-body">
      <p class="muted" style="margin:0 0 12px; font-size:13.5px">${esc(updStatusText())}${!busy && S.updateAt ? ` <span class="faint" data-no-i18n>${esc(hhmm(S.updateAt))}</span>` : ""}</p>
      <button type="button" class="btn" data-dockact="checkupd" ${busy ? "disabled" : ""}>${busy ? "Checking…" : "Check for updates"}</button>${route}
      <p class="faint" style="font-size:12.5px; margin:10px 0 0">The launcher checks when it starts and every half hour, over our server, the website and GitHub in turn. A route that doesn't answer is given a few seconds, never longer than that for the window.</p></div></div>`;
  }
  function updStatusDraw() {
    if (S.view === "settings" && $("#updPanel")) $("#updPanel").outerHTML = updPanelHtml();
  }
  // Try again for the game's own state: the game's folder, the builds, the content, then the server's offer
  async function recheckAll() {
    [S.install, S.engines, S.content] = await Promise.all([Api.install(), Api.engines(), Api.content ? Api.content() : []]);
    S.launchError = null;
    render();
    gameProblems();
    await checkUpdate(true);
    render();
  }
  // (the game's folder not found or not whole: said at the start and after Try again)
  function gameProblems() {
    const e = engineOf();
    if (S.install && !S.install.ok) return Problems.raise(S.install.error || "RF-101|Forged Alliance was not found on this PC.", "game", { retry: recheckAll });
    if (S.engines.length && !installed(e) && coded(e.error)) return Problems.raise(e.error, "game", { retry: recheckAll });
    Problems.clear("game");
  }
  // (fix-install) What the game's install does after the download (placegame.rs)
  const UPDATE_PHASE = {
    unpack: "Unpacking the game…",
    scanner: "Waiting for the virus scanner: it is checking the new files…",
    held: "Waiting: a file of the installed game is open…",
    copy: "Copying the game into place…",
  };
  async function installUpdate(kind) {
    if (S.updating) return;
    S.updating = kind;
    drawDock();
    const tick = setInterval(async () => {
      const o = await Api.onlineInfo();
      const el = $("#updateProgress");
      if (el && UPDATE_PHASE[o.phase]) el.textContent = UPDATE_PHASE[o.phase];
      else if (el && o.progress) el.textContent = `Downloading… ${o.progress}`;
    }, 700);
    const r = await Api.updateInstall(kind).catch((e) => ({ ok: false, error: String(e) }));
    clearInterval(tick);
    S.updating = "";
    // (0.18.3: a failure keeps its code, the offer stays, and the dock's Try again runs it again)
    if (r.ok) { S.installError = null; Problems.clear("install"); }
    else {
      S.installError = { kind, error: coded(r.error) ? r.error : "RF-900|" + (r.error || "") };
      Problems.raise(S.installError.error, "install", { retry: () => installUpdate(kind) });
    }
    toast(r.ok ? r.said : "The update wasn't installed: " + plainError(S.installError.error, "try again in a moment."), r.ok ? 5000 : 10000);
    if (r.ok && kind === "game") {
      [S.engines, S.content] = await Promise.all([Api.engines(), Api.content ? Api.content() : []]);
      S.online = await Api.onlineInfo();
    }
    if (r.ok) S.update = null;
    render();
    checkUpdate();
  }
  // What the game needs once (the game's scripts; the shader compiler comes with the game build since ui-56), each checked before use: one Continue gets
  // every one still missing, one after another ("all"), or a single one from Settings
  async function installContent(id) {
    if (S.contentBusy) return;
    const todo = S.content.filter((c) => !c.installed && c.installable && (id === "all" ? (c.neededBy || []).length : c.id === id));
    for (const [k, c] of todo.entries()) {
      S.contentBusy = `${todo.length > 1 ? `${k + 1} of ${todo.length}: ` : ""}${c.name}, ${mb(c.downloadBytes)} and checked. A big one takes a few minutes.`;
      render();
      const r = await Api.contentInstall(c.id).catch((e) => ({ ok: false, error: String(e) }));
      if (!r.ok) {
        // (0.18.3: kept with its code for the dock; RF-405's window has "Use a file I downloaded")
        S.contentError = coded(r.error) ? r.error : (c.code || "RF-405") + "|" + (r.error || "");  // ([mapgen] 0.19.0: its own code)
        Problems.raise(S.contentError, "content", { retry: () => installContent(id) });
        toast("Not done: " + plainError(S.contentError, "try again in a moment."), 9000);
        break;
      }
      S.contentError = null;
      Problems.clear("content");
      toast(r.said, 4000);
    }
    S.contentBusy = "";
    [S.content, S.engines] = await Promise.all([Api.content(), Api.engines()]);
    render();
  }
  async function openFolder(which) {
    const r = await Api.openFolder(which);
    if (!r.ok) toast(plainError(r.error, "The folder couldn't be opened."), 6000);
  }

  // Your own maps shared with this network (map_share), and a listed game's map fetched from its host (map_fetch)
  async function toggleShare() {
    const r = await Api.mapShare(!S.sharing);
    if (!r.ok) return toast(plainError(r.error, "Couldn't share your maps."), 6000);
    S.sharing = r.on;
    toast(r.on ? "Your maps are shared with this network while the launcher is open." : "Your maps aren't shared any more.", 3000);
    if (S.view === "multiplayer") render();
  }
  async function getMap(button) {
    button.disabled = true;
    button.textContent = "Fetching…";
    const r = await Api.mapFetch(button.dataset.from, button.dataset.getmap);
    if (!r.ok) {
      button.disabled = false;
      button.textContent = "Get it";
      return toast(plainError(r.error, "The map couldn't be fetched."), 7000);
    }
    toast(`The map is in Reforged's maps folder (${r.files} files, ${mb(r.bytes)}).`, 3500);
    S.maps = await Api.maps();
    S.lanGames = null;
    refreshLanGames();
  }
  // Windows' firewall question, by the network's profile (lan_info's network: Windows calls a new Wi-Fi Public)
  function firewallNote(kind) {
    if (kind === "Public") return "Windows treats this network as <b>Public</b>. The first time a game is hosted or joined, Windows asks whether the game (moho64ui.exe) may use the network: tick <b>Public networks</b>, or first make this network Private (Windows Settings, Network &amp; internet, your Wi-Fi or Ethernet, Network profile type).";
    if (kind === "Private") return "The first time a game is hosted or joined, Windows asks whether the game (moho64ui.exe) may use the network: allow it on private networks (this network is Private).";
    return "The first time a game is hosted or joined, Windows asks whether the game (moho64ui.exe) may use the network: allow it for the kind of network you're on.";
  }
  // The internet card: the router asked only when the player clicks (it sends a search on this network), its port
  // opened or closed only on a click (that changes the router's settings)
  function internetCard(port) {
    const n = S.net;
    if (!n) return `<p>Online lobbies need none of this. To host a LAN game for a friend over the internet instead, your router can forward port ${port} to this PC; they join with your internet address.</p>
      <div style="margin-top:12px"><button class="btn" id="netCheck">Check my router</button></div>`;
    if (n.checking) return `<p class="faint">Asking your router…</p>`;
    if (!n.upnp) return `<p>${esc(n.error || "Your router didn't answer.")}</p>
      <p class="faint">Forward <b>UDP port ${port}</b> to <b>${esc(n.local || "this PC")}</b> in your router's settings by hand, then give a friend your internet address and port ${port}.</p>
      <div style="margin-top:8px"><button class="btn ghost" id="netCheck">Check again</button></div>`;
    const ext = n.external ? `<b>${esc(n.external)}:${port}</b>` : "";
    const reach = !n.external ? `<p class="faint">${esc(n.externalError || "The router gave no internet address.")}</p>`
      : n.reachable ? `<p>A friend joins at ${ext}${n.open ? "." : " once the port is open."}</p>`
      : `<p>Your router's internet address (${esc(n.external)}) is itself behind another router or your provider's, so a friend can't reach it from the internet. Use an online lobby instead: it goes through the server.</p>`;
    return `<p>Router: <b>${esc(n.router || "found")}</b>. Port ${port}: <b>${n.open ? "open to this PC" : "closed"}</b>.</p>${reach}
      <div class="row" style="margin-top:8px">${n.open ? `<button class="btn" id="netClose">Close the port</button>` : `<button class="btn primary" id="netOpen">Open the port</button>`}
        <button class="btn ghost" id="netCheck">Check again</button></div>`;
  }
  async function netCheck() {
    S.net = { checking: true };
    if (S.view === "multiplayer") render();
    S.net = await Api.internetInfo();
    if (S.view === "multiplayer") render();
  }
  async function netPort(open) {
    const r = await Api.internetPort(open);
    toast(r.ok ? (open ? `Port ${r.port} is forwarded to this PC.` : `Port ${r.port} is closed again.`) : plainError(r.error, "The router refused."), r.ok ? 3000 : 7000);
    return netCheck();
  }
  // The Multiplayer page's two LAN buttons: the game's LAN screen, or that screen with a friend's address filled in
  // (a port left out is the hosted game's usual one)
  async function lanLaunch(kind, given) {
    const e = lanEngine();
    if (!e) return;
    let address = "";
    if (kind === "join") {
      address = (given || S.joinAddr || "").trim();
      if (!address) return toast("Type your friend's address first, as 192.168.1.20:16010.", 4000);
      if (!/:\d+$/.test(address)) address += ":" + ((S.lan && S.lan.port) || 16010);
    }
    const r = await Api.launch({ engine: e.id, kind, address, fullscreen: S.fullscreen, size: S.size });
    if (r.preview) return toast("Opened in a browser, so nothing starts.", 3000);
    toast(r.ok ? (kind === "join" ? `Opening the LAN screen with ${address} filled in: press Connect.` : "Opening the LAN screen…")
      : "Could not start it: " + plainError(r.error, "try again in a moment."), r.ok ? 3200 : 6000);
  }
  // (requested: a campaign option to start or continue: the game's own campaign screens, opened by
  // the fork's uimain.lua hook from game build ui-43 on; the engine's manifest names the launch "campaign")
  async function launchCampaign(how) {
    const e = canDo("campaign");
    if (!e) return toast("This game build has no campaign start.", 4000);
    const r = await Api.launch({ engine: e.id, kind: "campaign", campaign: how, fullscreen: S.fullscreen, size: S.size });
    if (r.ok && !r.preview && window.Campaign) Campaign.launched(r.log);
    if (r.preview) return toast("Opened in a browser, so nothing starts.", 3000);
    toast(r.ok ? (how === "select" ? "Opening the campaign's operations…" : "Opening the operation's briefing…") : "Could not start it: " + plainError(r.error, "try again in a moment."), r.ok ? 3200 : 6000);
  }
  async function launch() {
    const e = engineOf();
    // (flow fields, 2026-12-09: skirmishOptions, the options this page offers; Pathfinding left out where it is not offered)
    let config = { map: S.map, playerName: S.playerName, slots: S.slots, options: skirmishOptions(), fullscreen: S.fullscreen, size: S.size,
      engine: S.engine, kind: launchKind(e), mods: modsOn().map((m) => ({ uid: m.uid, info: m.info })) };
    if (soloBattle()) { config.allowSingle = true; config.options.Victory = "sandbox"; }
    // (U3, 2026-12-11: the start positions and the map drawn now, when the page's options say so; the page keeps its setup)
    const drawnConfig = skirmishDrawn(config);
    if (drawnConfig && drawnConfig.error) return toast(drawnConfig.error, 6000);
    if (drawnConfig) config = drawnConfig;
    if (Api.mapContents) config = Object.assign({}, config, { options: await withMapHash(config.options, config.map) });  // (TODO 253: so the replay finds its copy)
    const drawnMap = config.map !== S.map ? `Map: ${(mapOf(config.map) || {}).name || config.map}. ` : "";
    const drawnSaid = drawnNote() ? "The start positions were drawn. " : "";  // (TODO 239)
    if (isGen(config.map) && Api.mapgenUsed) Api.mapgenUsed(config.map).catch(() => {});  // ([mapgen] 0.19.0)
    const r = await Api.launch(config);
    if (r.preview) {
      $("#launchNote").textContent = "Opened in a browser, so nothing starts. In the installed launcher this session file is written and the game starts straight into the battle.";
      $("#launchCommand").textContent = r.command;
      $("#launchSession").textContent = r.session;
      $("#launchDialog").showModal();
    } else if (r.ok) {
      // (what the engine could not take from the setup, said: its manifest's limits)
      const notes = r.notes || [];
      toast(drawnMap + drawnSaid + "Launching the battle…" + (notes.length ? " " + notes.join(" ") : ""), notes.length ? 9000 : 2600);
    } else {
      toast("Could not start: " + plainError(r.error, "try again in a moment."), 6000);
    }
  }

  async function refreshMaps(button) {
    button.disabled = true;
    button.textContent = "Looking…";
    const r = await Api.refreshMaps();
    if (!r.ok) {
      toast(plainError(r.error, "The maps could not be read"), 6000);
    } else {
      S.maps = (await Api.maps()).sort((a, b) => a.name.localeCompare(b.name));
      S.mapProblems = r.problems || S.mapProblems || [];  // ([B1] 0.18.5)
      toast([r.said || "Maps read again"].concat(r.notes || []).join(" · "), (r.notes || []).length ? 6000 : 2600);
    }
    render();
  }

  let modsSwitched = 0;
  async function toggleMod(uid, on, anyway) {
    if (!Api.setMod) return;
    modsSwitched++;
    S.modAnyway = "";
    const r = await Api.setMod(uid, on, anyway);
    if (!r.ok) return toast(plainError(r.error, "Not saved"), 6000);
    S.mods = await Api.mods();
    render();
    drawMods();
  }

  // ---- the mods window (requested: the mods as a window, to pick them in a multiplayer lobby
  // and in a skirmish lobby): the Skirmish page's (each sim mod on or off, kept for the battles started here) or
  // an online lobby's (the host's to pick; the others see them, and each player needs them)
  // ---- (TODO 253) A map may be here twice: in the player's maps folder, which other game clients use too, and in Reforged's own. The
  // host's launcher puts the hash of his copy's files that count in a battle among the lobby's options ("<map>|<hash>"); launchers
  // before this pass it over, and so does the server. It goes into the game's options with the others, so a replay names its copy too.
  // A map every player has (the game's own, a generated one) has no hash. (mapcopies.rs)
  const MAP_KEY = "ReforgedMapFiles";
  const mapHashIn = (options, folder) => { const v = String((options || {})[MAP_KEY] || ""), i = v.indexOf("|"); return i > 0 && v.slice(0, i).toLowerCase() === String(folder).toLowerCase() ? v.slice(i + 1) : ""; };
  const lobbyMapWant = () => { const st = (S.online && S.online.lobby && S.online.lobby.setup) || {}; return mapHashIn(st.options, st.map); };
  // What this PC has of a map: { copies: [{ ours, files, content }], ours }. Read again when the maps list was, and every 10 s in a lobby
  const mapInfoOf = (folder) => (S.mapInfo && S.mapInfo.maps === S.maps && S.mapInfo.of[folder]) || null;
  function readMapInfo(folder, again) {
    if (!Api.mapContents || !mapOf(folder) || isGen(folder)) return Promise.resolve(null);
    if (!S.mapInfo || S.mapInfo.maps !== S.maps) S.mapInfo = { maps: S.maps, of: {}, run: {}, at: {} };
    const i = S.mapInfo;
    if (i.run[folder]) return i.run[folder];
    if (i.of[folder] && !again) return Promise.resolve(i.of[folder]);
    i.at[folder] = Date.now();
    return (i.run[folder] = Api.mapContents([folder]).catch(() => null).then((r) => {
      const now = (r || {})[folder] || { copies: [] }, was = JSON.stringify(i.of[folder]);
      i.of[folder] = now;
      delete i.run[folder];
      if (was !== JSON.stringify(now) && S.mapInfo === i && S.view === "multiplayer" && inLobby()) render();
      return now;
    }));
  }
  const usedMapCopy = (i) => (i && (i.copies.find((c) => !!c.ours === !!i.ours) || i.copies[0])) || null;
  // (the lobby's map is here, but no copy has the host's files)
  function mapDiffers() {
    if (!inLobby() || lobbyHost() || inMission()) return false;
    const folder = S.online.lobby.setup.map, want = lobbyMapWant(), i = want && mapOf(folder) ? mapInfoOf(folder) : null;
    return !!i && i.copies.length > 0 && !i.copies.some((c) => c.files === want);
  }
  function mapNotInVault(folder, want) { S.mapNoVault = Object.assign({}, S.mapNoVault, { [folder + "|" + want]: true }); render(); }
  const mapDiffersText = () => ((S.mapNoVault || {})[S.online.lobby.setup.map + "|" + lobbyMapWant()]
    ? "Your copy of this map differs from the host's, and the host's is not in the Map Vault, so it can't be downloaded: ask the host to use the vault's copy."
    : "Your copy of this map differs from the host's. The host's goes beside yours, which stays as it is.");
  // (a new game's options with the hash of the map's copy in use; a big map's is waited for 1 s at most)
  async function withMapHash(options, folder) {
    const c = usedMapCopy(await Promise.race([readMapInfo(folder), new Promise((r) => setTimeout(r, 1000))]).catch(() => null));
    const out = Object.assign({}, options);
    delete out[MAP_KEY];
    return c && c.files ? Object.assign(out, { [MAP_KEY]: `${folder}|${c.files}` }) : out;
  }
  // Each refresh in a lobby: this PC's copies read; the host's word on his kept right; a member's Ready taken back while his differs
  function lobbyMapFiles() {
    if (!inLobby() || S.online.running || S.online.lobby.starting) return;
    const l = S.online.lobby, st = l.setup;
    if (!st || !st.map || st.resume || l.campaign) return;
    const seen = S.mapInfo && S.mapInfo.maps === S.maps && S.mapInfo.at[st.map];
    if (!seen || Date.now() - seen > 10000) readMapInfo(st.map, true);
    if (lobbyHost()) {
      const c = usedMapCopy(mapInfoOf(st.map));
      if (!c || !c.files || l.auto || l.queue) return;
      hostMapCheck(st.map, c);
      if (lobbyMapWant() === c.files || Date.now() - (S.hostMapSyncAt || 0) < 5000) return;
      S.hostMapSyncAt = Date.now();
      return lobbyChange({ options: { [MAP_KEY]: `${st.map}|${c.files}` } }, false);
    }
    if (mapDiffers() && (lobbyMe() || {}).ready && Date.now() - (S.mapUnreadyAt || 0) > 3000) {
      S.mapUnreadyAt = Date.now();
      Api.onlineChange({ ready: false }, true).catch(() => {});
    }
  }
  // (the host's: the vault has this map with other files than his, so players who lack it get another one than his)
  async function hostMapCheck(folder, c) {
    const k = folder + "|" + c.content;
    S.hostMapAsked = S.hostMapAsked || {};
    if (!Api.cvLookup || k in S.hostMapAsked) return;
    S.hostMapAsked[k] = null;
    const r = await Api.cvLookup({ kind: "map", folder }).catch(() => null);
    if (r && r.ok && r.item && r.item.content && r.item.content !== c.content) { S.hostMapAsked[k] = r.item; render(); }
  }
  function hostMapOdd() {
    const folder = S.online.lobby.setup.map, c = usedMapCopy(mapInfoOf(folder));
    return (c && (S.hostMapAsked || {})[folder + "|" + c.content]) || null;
  }
  async function hostVaultMap(folder) {
    const item = inLobby() && S.online.lobby.setup.map === folder ? hostMapOdd() : null;
    if (!item) return;
    if ((mapInfoOf(folder) || { copies: [] }).copies.some((c) => c.ours && c.content === item.content)) return useMapCopy(folder, "reforged");
    const r = await toastWhile(() => `Getting ${item.name} from the map vault…`, Api.vaultMapGet(item.id, "", true).catch((e) => ({ ok: false, error: String(e) })));
    if (!r.ok) return toast(plainError(r.error, "Not got."), 8000);
    S.maps = await Api.maps();
    render();
  }
  async function useMapCopy(folder, which) {
    const r = await Api.mapCopy(folder, which).catch((e) => ({ ok: false, error: String(e) }));
    if (!r.ok) return toast(plainError(r.error, "Not saved"), 6000);
    S.maps = (await Api.maps()).sort((a, b) => a.name.localeCompare(b.name));
    render();
  }
  function mapCopiesHtml(m) {
    if (!m.twice) return "";
    const b = (which, on, text) => `<button type="button" class="btn tiny ${on ? "primary" : "ghost"}" data-mapcopy="${which}" data-mapfolder="${esc(m.folder)}" aria-pressed="${on}">${text}</button>`;
    return `<div class="faint" style="font-size:12.5px; margin-top:4px" data-mapcopies="${esc(m.folder)}"><span>You have two copies.</span> ${b("reforged", !!m.ours, "Reforged's copy")} ${b("mine", !m.ours, "The shared folder's copy")} <span>An online game always uses the host's version.</span></div>`;
  }

  const lobbyModName = (x) => (S.mods.find((m) => m.uid === x.uid) || x.info || {}).name || x.uid;
  // What this PC lacks for the lobby's battle: its map, its mods (sentences)
  function lobbyMissing() {
    const st = S.online.lobby.setup;
    const out = [];
    // (lobby8: another game build than the lobby's: said first, with the update; Ready waits for it)
    const gap = buildGap(S.online.lobby.version);
    if (gap) out.push(buildGapText(gap));
    if (!mapOf(st.map)) out.push(isGen(st.map) ? genMissingText(st.map) : `You don't have this map.${inSharedOff("maps", st.map) ? " " + OFF_MAP : ""}`);  // ([mapgen] 0.19.0)
    else if (mapDiffers()) out.push(mapDiffersText());
    (st.mods || []).filter((x) => !S.mods.some((m) => m.uid === x.uid)).forEach((x) => {
      const v = signedOf(x), ver = lobbyModVer(x);
      out.push(v ? `You don't have the mod “${v.name}”: get it from the vault (${mbOf(v.bytes)}).` : `You don't have the mod “${lobbyModName(x)}”${ver ? ` (version ${ver})` : ""}.${inSharedOff("mods", x.uid) ? " " + OFF_MOD : noVaultText(x)}`);
    });
    // (0.18.4) one here in another version than the lobby's
    lobbyModBlocks().forEach((d) => out.push(d.text));
    return out;
  }
  // ---- (launcher 0.18.4) A lobby's sim mods checked by version, and by content hash where both sides know it, not by uid
  // alone: two versions of a mod in one battle fall out of sync (Total Mayhem 1 and 2: a hangar's docking, three
  // bombers' refuelling). The host's lobby lists each mod's uid, version and content (setup.mods: { uid, info, version,
  // content }; a 0.18.3 host's has info.version, checked the same way; TODO 245: "files" in place of "content", lobbyHash). A member whose copy differs sees both versions,
  // Update when the vault has the lobby's version, and Ready only once it matches; newer than the host's: the host must
  // update (no downgrade). Each member's launcher says it once in the lobby chat ("[mods] ..."): a 0.18.3 host reads the
  // line as it is, a 0.18.4 one turns it into its own words (lobbyModNotes, modChatText). UI mods change one screen only:
  // not checked. ----
  const modVer = (v) => (v == null ? "" : String(v).trim().replace(/\.0+$/, ""));
  // (which of two versions is newer: by number, or numbers with dots; 0 when they aren't numbers)
  function verCmp(a, b) {
    const pa = String(a).split("."), pb = String(b).split(".");
    if (![...pa, ...pb].every((x) => /^\d+$/.test(x))) return 0;
    for (let i = 0; i < Math.max(pa.length, pb.length); i++) { const d = (+pa[i] || 0) - (+pb[i] || 0); if (d) return d > 0 ? 1 : -1; }
    return 0;
  }
  // ---- (TODO 245) A mod may be here twice: the player's own (which another game client may have put there, with the same uid and
  // other files) and Reforged's, in its own folder. The lobby's mod is here when one of them is the host's: the same files where
  // the host's launcher says their hash, else the same version. The game started for the lobby finds that copy (modcopies.rs). ----
  // (a replay keeps a version as a 32-bit number: 1.1 comes back as 1.10000002384)
  const sameVer = (a, b) => { const x = modVer(a), y = modVer(b); return x === y || (x !== "" && y !== "" && !isNaN(+x) && !isNaN(+y) && Math.fround(+x) === Math.fround(+y)); };
  const f32Ver = (v) => (typeof v === "number" ? String(+v.toPrecision(7)) : modVer(v));
  const copiesOf = (m) => (m && m.copies && m.copies.length ? m.copies : m ? [{ ours: !!m.ours, version: m.version, content: m.content, path: m.folder }] : []);
  const contentOf = (c) => (S.modHash || {})[c.path] || c.content || "";
  // (the hash of the host's files. "content": a copy the vault gave, as every launcher since 0.18.4 says it. "files": any other copy;
  // a launcher before this one does not know the word. It would hold Ready back over it with nothing to fetch: it has a hash only for
  // what it unpacked from the vault itself, so a hand-installed copy's hash under "content" always differs from its own)
  const lobbyHash = (x) => x.content || x.files || "";
  // (a copy of the lobby's version is here, whatever its files)
  const verHere = (x) => { const m = S.mods.find((y) => y.uid === x.uid); return !!m && copiesOf(m).some((c) => sameVer(c.version, lobbyModVer(x))); };
  const fitsLobby = (x, c) => (lobbyHash(x) && contentOf(c) ? lobbyHash(x) === contentOf(c) : !lobbyModVer(x) || sameVer(c.version, lobbyModVer(x)));
  const modHere = (x) => { const m = S.mods.find((y) => y.uid === x.uid); return !!m && copiesOf(m).some((c) => fitsLobby(x, c)); };
  // (the community vault has the host's very files: they go before a signed copy that has only the version in common)
  const exactOffered = (x) => { const it = window.CVault && CVault.lobbyItem ? CVault.lobbyItem(x) : null; return !!it && !it.near && ["offer", "busy"].includes(it.state); };
  const signedOf = (x) => { const v = vaultModOf(x.uid), want = lobbyModVer(x); return v && (!want || sameVer(v.version, want)) && (!lobbyHash(x) || lobbyHash(x) === v.content || (!x.content && !verHere(x) && !exactOffered(x))) ? v : null; };  // (the last: the host put his in by hand, and nothing of that version is here: the vault's own is the nearest there is, as before "files")
  const modAskKey = (x) => `${x.uid}|${lobbyModVer(x)}|${lobbyHash(x)}`;
  const noVaultText = (x) => ((S.modNoVault || {})[modAskKey(x)] ? " The host's copy is not in the Mod Vault, so it can't be downloaded: ask the host." : "");
  // The hashes of this PC's copies of the lobby's mods, read again when the mods list was
  async function lobbyHashes() {
    if (!inLobby() || !Api.modContents) return;
    const uids = (S.online.lobby.setup.mods || []).map((x) => x.uid).filter((u) => S.mods.some((m) => m.uid === u && m.removable));
    const key = uids.join(","), h = S.hashFor;
    if (!uids.length) return;
    if (h && h.mods === S.mods && h.key === key) return h.run;
    const now = S.hashFor = { mods: S.mods, key };
    now.run = Api.modContents(uids).then((r) => {
      const all = Object.assign({}, S.modHash, r || {});
      if (JSON.stringify(all) !== JSON.stringify(S.modHash || {})) { S.modHash = all; render(); }
    }).catch(() => {});
    return now.run;
  }
  // The host's mods that joiners can't get: this PC's copy is not the vault's. { x, name, item | signed (the vault's own of that version) | none }
  async function hostVaultCheck() {
    if (!Api.cvLookup || (Api.vaultMods && !(S.modVault && S.modVault.ok))) return;  // (both lists are needed to say what is in neither)
    S.hostAsked = S.hostAsked || {};
    for (const x of S.online.lobby.setup.mods || []) {
      const m = S.mods.find((y) => y.uid === x.uid), k = modAskKey(x);
      if (!m || !m.removable || !lobbyHash(x) || S.hostAsked[k]) continue;
      const signed = vaultModOf(x.uid), say = S.hostAsked[k] = {};
      if (signed && signed.content === lobbyHash(x)) continue;
      const look = (content) => Api.cvLookup({ kind: "mod", uid: x.uid, version: lobbyModVer(x), content }).catch(() => ({ ok: false }));
      const r = await look(lobbyHash(x));
      if (!r.ok || r.item) continue;
      const other = signed && sameVer(signed.version, lobbyModVer(x)) ? null : await look("");
      if (other && !other.ok) continue;
      Object.assign(say, other && other.item ? { item: other.item } : signed && !other ? { signed } : { none: true });
      render();
    }
  }
  function hostForeign() {
    for (const x of (inLobby() && lobbyHost() && S.online.lobby.setup.mods) || []) {
      const s = (S.hostAsked || {})[modAskKey(x)];
      if (s && (s.item || s.signed || s.none)) return Object.assign({ x, name: lobbyModName(x) }, s);
    }
    return null;
  }
  async function hostVaultCopy(uid) {
    const f = hostForeign();
    if (!f || f.x.uid !== uid) return;
    const got = await toastWhile(() => `Getting the mod ${f.name}…`, f.signed ? signedModNow(f.signed.folder) : Api.cvModGet(f.item.id).catch((e) => ({ ok: false, error: String(e) })));
    if (!got.ok) { if (!got.said) toast(plainError(got.error, "Not got."), 8000); return; }
    await useModCopy(uid, "reforged");
  }
  const lobbyModVer = (x) => modVer(x.version != null ? x.version : (x.info || {}).version);
  // (one of the host's mods as the lobby lists it)
  const lobbyModEntry = (m) => {
    const hash = contentOf({ path: m.folder, content: m.content });
    return Object.assign({ uid: m.uid, info: m.info, version: modVer(m.version) }, !hash ? {} : hash === m.content ? { content: hash } : { files: hash });
  };
  // This PC's copy of each of the lobby's sim mods that isn't the lobby's: [{ uid, name, have, want, newer, content, vault, soft, text }]
  // (soft, TODO 245: the same version with other files, and the host's can't be had from the vault: said, and Ready works. The
  // hash covers every file, a readme or a Thumbs.db too; the game's own check at the start only the kinds that count, and it decides)
  function lobbyModDiffs() {
    if (!inLobby()) return [];
    const out = [];
    for (const x of S.online.lobby.setup.mods || []) {
      if ((x.info || {}).ui_only) continue;
      const m = S.mods.find((y) => y.uid === x.uid);
      if (!m || modHere(x)) continue;  // (not here at all: lobbyMissing's own sentence)
      const want = lobbyModVer(x), content = copiesOf(m).some((c) => sameVer(c.version, want)), have = content ? want : modVer(m.version);
      const v = vaultModOf(x.uid);
      // (TODO 245: the vault has the lobby's own version (and files): it goes beside the player's copy, an older one too)
      const vault = signedOf(x), item = window.CVault && CVault.lobbyItem ? CVault.lobbyItem(x) : null;
      const failed = !!(vault && S.modJob && S.modJob.folder === vault.folder && S.modJob.phase === "error") || !!(item && item.state === "error");
      const offered = !!vault || !!(item && item.state !== "taken" && !(item.near && item.state === "done"));
      const newer = !content && !offered && verCmp(have, want) > 0;
      const coming = !!(vault && S.modJob && S.modJob.running && S.modJob.folder === vault.folder) || !!(item && item.state === "busy");
      const name = (v && v.name) || m.name || lobbyModName(x);
      const soft = content && (failed || (!offered && !S.modsAsking && S.askedFor === lobbyAskKey()));
      const text = soft ? `“${name}”: your files are not all the same as the host's (both version ${have}). You can play: the game checks the files that count when the battle starts.`
        : (content ? `“${name}”: your copy differs from the host's (both version ${have}).` : `“${name}”: you have version ${have || "?"}; this lobby uses version ${want}.`)
        + (offered ? " The Mod Vault has the lobby's copy: it goes beside yours, which stays as it is." : noVaultText(x) || (newer ? " The host needs to update it." : ""));
      out.push({ uid: x.uid, name, have, want, newer, content, vault, coming, soft, text });
    }
    return out;
  }
  const lobbyModBlocks = () => lobbyModDiffs().filter((d) => !d.soft);  // (those Ready waits for)
  // (the host's: a lobby mod the vault has a newer version of than the host's own copy)
  function hostVaultNewer() {
    const out = [];
    for (const x of (inLobby() && S.online.lobby.setup.mods) || []) {
      const v = vaultModOf(x.uid), m = S.mods.find((y) => y.uid === x.uid);
      if (v && m && (m.ours || copiesOf(m).length < 2) && v.state === "update" && verCmp(modVer(v.version), modVer(m.version)) > 0) out.push({ v, have: modVer(m.version) });
    }
    return out;
  }
  // A "[mods]" line of a member's launcher, read: [{ name, have, want, content }], "match" when it says all match now, or null
  function modChatParts(text) {
    const t = String(text || "");
    if (!t.startsWith("[mods] ")) return null;
    const body = t.slice(7);
    if (body === "my mods match the lobby's now") return "match";
    const parts = [];
    for (const part of body.split("; ")) {
      let r = /^(.+): I have v(\S*), the lobby has v(\S+)$/.exec(part);
      if (r) { parts.push({ name: r[1], have: r[2], want: r[3], content: false }); continue; }
      r = /^(.+): my copy differs from the lobby's \(v(\S+)\)$/.exec(part);
      if (r) parts.push({ name: r[1], have: r[2], want: r[2], content: true });
    }
    return parts.length ? parts : null;
  }
  // (such a line in the lobby chat, in the reader's words; "" for any other line)
  function modChatText(c) {
    const p = modChatParts(c.text);
    if (!p) return "";
    if (p === "match") return `${c.name}: mods match the lobby's now.`;
    return p.map((x) => x.content ? `${c.name}: “${x.name}” differs from the lobby's copy (both version ${x.want}).`
      : `${c.name}: “${x.name}” version ${x.have || "?"}; the lobby uses version ${x.want}.`).join(" ");
  }
  // The members whose copy of a lobby mod differs: each one's newest "[mods]" line, while it names the lobby's version
  // of now and they aren't Ready: [{ who, id, name, have, want, newer, content, text }]
  function lobbyModNotes() {
    if (!inLobby()) return [];
    const l = S.online.lobby, st = l.setup;
    const said = new Map();
    for (const c of (S.online && S.online.chat) || []) {
      const p = c.kind === "chat" ? modChatParts(c.text) : null;
      if (p) said.set(c.name, p);
    }
    const same = (a, b) => String(a || "").toLowerCase() === String(b || "").toLowerCase();
    const out = [];
    for (const m of l.members) {
      const p = said.get(m.name);
      if (m.id === l.host_id || m.ready || !Array.isArray(p)) continue;
      for (const d of p) {
        const x = (st.mods || []).find((y) => same(lobbyModName(y), d.name) || same((y.info || {}).name, d.name) || same((vaultModOf(y.uid) || {}).name, d.name));
        if (!x || lobbyModVer(x) !== d.want) continue;  // (said of another version of the lobby's: old news)
        const newer = !d.content && verCmp(d.have, d.want) > 0;
        const text = d.content ? `${m.name}'s copy of “${d.name}” differs from yours (both version ${d.want}).`
          : newer ? `${m.name} has “${d.name}” version ${d.have}, newer than yours (${d.want}): update yours.`
          : `${m.name} has “${d.name}” version ${d.have || "?"}, not ${d.want}: waiting for them to update.`;
        out.push({ who: m.name, id: m.id, name: d.name, have: d.have, want: d.want, newer, content: d.content, text });
      }
    }
    return out;
  }
  // (a member's tag in the lobby's list of who is here)
  function modTag(x) {
    const n = lobbyModNotes().filter((d) => d.id === x.id);
    if (!n.length) return "";
    return `<span class="tag soon" title="${esc(n.map((d) => d.text).join(" "))}">${n.some((d) => d.newer) ? "Newer mod" : "Mod out of date"}</span>`;
  }
  // Each refresh in a lobby: a member's copies compared with the lobby's (said once in the chat, its problem window,
  // Ready taken back); the host's own versions kept in the lobby's list (after an Update from the vault, say)
  function lobbyModWatch() {
    if (!inLobby() || S.online.running || S.online.lobby.starting) return;
    const l = S.online.lobby;
    if (S.modWatch && S.modWatch.lobby !== l.id) S.modWatch = null;
    if (!S.modWatch) S.modWatch = { lobby: l.id, key: "", said: false, vaultAt: 0 };
    const w = S.modWatch;
    // (the vault's list, for Update: asked once, again after half a minute if it couldn't be had)
    const want = (l.setup.mods || []).length && Api.vaultMods && !(S.modVault && S.modVault.ok) && Date.now() - w.vaultAt > 30000;
    if (want) { w.vaultAt = Date.now(); loadModVault(); }
    lobbyHashes();
    if (lobbyHost()) { hostVaultCheck(); return hostModSync(); }
    const diffs = lobbyModBlocks();
    // (Ready taken back while a copy differs, however it was set: at most every 3 s)
    if (diffs.length && lobbyMe().ready && Date.now() - (w.unreadyAt || 0) > 3000) {
      w.unreadyAt = Date.now();
      Api.onlineChange({ ready: false }, true).catch(() => {});
    }
    const key = diffs.map((d) => `${d.uid}:${d.have}:${d.want}:${d.content ? 1 : 0}`).join(",");
    // (TODO 245: nothing is said while the lobby's copy is looked for or on its way)
    if (key === w.key || (diffs.length && (S.modsAsking || diffs.every((d) => d.coming)))) return;
    w.key = key;
    const say = (t) => (Api.onlineChat ? Api.onlineChat(t.slice(0, 300)).catch(() => {}) : null);
    if (diffs.length) {
      // (its Try again: the mods folder and the vault read again, for a copy put right by hand)
      Problems.raise("RF-604|" + diffs.map((d) => d.text).join(" "), "lobby", { auto: true, retry: async () => { S.askedFor = ""; S.mods = await Api.mods(); await loadModVault(); render(); } });
      say("[mods] " + diffs.map((d) => (d.content ? `${d.name}: my copy differs from the lobby's (v${d.want})` : `${d.name}: I have v${d.have || "?"}, the lobby has v${d.want}`)).join("; "));
      w.said = true;
    } else if (w.said) {
      say("[mods] my mods match the lobby's now");  // (or are near enough for Ready: the word takes the "differs" back)
      w.said = false;
      Problems.clear("lobby");
    }
  }
  // (one of the lobby's mods as the host's copy is now)
  const asHere = (x) => { const m = S.mods.find((y) => y.uid === x.uid); return m && m.info ? lobbyModEntry(m) : x; };
  // (the host's: the lobby's list of mods as the host's copies are now: a version changed by an Update is sent, so the
  // members compare with it; at most every 5 s)
  function hostModSync() {
    const st = S.online.lobby.setup;
    if (st.resume || !(st.mods || []).length) return;
    const list = st.mods.map(asHere);
    const key = (a) => JSON.stringify(a.map((x) => [x.uid, lobbyModVer(x), x.content || "", x.files || ""]));
    if (key(list) === key(st.mods) || Date.now() - (S.hostModSyncAt || 0) < 5000) return;
    S.hostModSyncAt = Date.now();
    lobbyChange({ mods: list }, false);
  }
  // (launcher 0.18.0) The Mods window's Vault part: each mod the vault has, with Install, Update or Remove, and the
  // download's bar while it comes
  function modVaultHtml(lobby) {
    if (!Api.vaultMods) return "";
    const V = S.modVault;
    if (!V) return `<div class="lbl">From the vault</div><p class="faint">Looking at the vault…</p>`;
    if (!V.ok) return `<div class="lbl">From the vault</div><p class="faint">The vault can't be reached now${V.error ? ` (${esc(plainError(V.error, ""))})` : ""}. Your own mods are below.</p>`;
    if (!V.mods.length) return "";
    const job = S.modJob && S.modJob.running ? S.modJob : null;
    const row = (v) => {
      const mine = job && job.folder === v.folder;
      const remove = !lobby && (v.ours !== false || sharedOld("mods", v.folder)) && (v.state === "installed" || v.state === "update") ? `<button type="button" class="btn ghost tiny" data-vaultremove="${esc(v.folder)}" data-uid="${esc(v.uid)}" title="Deleted from this PC: the vault has it whenever you want it again">Remove</button>` : "";
      const act = mine ? `<button type="button" class="btn ghost tiny" data-vaultcancel="1">Cancel</button>`
        : v.state === "absent" ? `<button type="button" class="btn primary" data-vaultget="${esc(v.folder)}" ${job ? "disabled" : ""}>${v.cached ? "Resume" : "Install"}</button>`
        : v.state === "update" ? `${remove}<button type="button" class="btn primary" data-vaultget="${esc(v.folder)}" ${job ? "disabled" : ""}>Update</button>`
        : v.state === "installed" ? `${remove}<span class="tag accent">Installed</span>` : "";
      const note = v.state === "update" ? `<div class="mod-warn">You have an older version: Update replaces it.</div>` : "";
      const bar = mine ? `<div class="vault-progress"><span class="vault-bar" data-vaultbar="${esc(v.folder)}"><i style="width:${vaultPct(job)}%"></i></span><span class="vault-job-text faint">${esc(vaultJobText(job))}</span></div>` : "";
      return `<div class="mod-row vault-row" data-vaultmod="${esc(v.folder)}"><div><b data-no-i18n>${esc(v.name)}</b> <span class="faint" style="font-size:12px">v${esc(v.version)}</span>
        ${v.description ? `<div class="faint" style="font-size:12.5px" data-no-i18n>${esc(v.description)}</div>` : ""}
        ${v.authors ? `<div class="faint vault-credits" data-no-i18n>${esc(v.authors)}</div>` : ""}
        <div class="faint vault-facts">${esc(mbOf(v.bytes))} to download · ${esc(mbOf(v.unpacked))} on disk${v.licence ? ` · ${esc(v.licence)} licence` : ""}${v.source ? ` · source ${esc(v.source.replace(/^https:\/\//, ""))}` : ""}</div>
        ${note}${bar}</div>
        <div class="row" style="gap:6px">${act}</div></div>`;
    };
    return `<div class="lbl">From the vault${V.free != null ? ` <span class="faint" style="font-weight:400; text-transform:none; letter-spacing:0">· ${esc(mbOf(V.free))} free where your mods are</span>` : ""}</div>
      ${V.mods.map(row).join("")}<div style="height:12px"></div>`;
  }
  // (vaultpolish1, 2026-12-21) The mods the update manifest lists (Total Mayhem) on the Mod Vault page, as cards of the same layout as the
  // community vault's (picture, name, version, maker, size, credit lines, buttons). Their data is still the manifest's (signed, fetched from
  // the project's own release; nothing about install, update or the lobby's "Get it from the vault" changes: the buttons carry the same
  // data-vaultget / data-vaultremove / data-vaultcancel); the picture is shipped with the launcher (D.vaultModPics, by folder). A mod the
  // community vault also lists (same uid) is shown only there.
  function signedModCards() {
    if (!Api.vaultMods) return { cards: [], note: "" };
    const V = S.modVault;
    if (!V) return { cards: [], note: "" };
    if (!V.ok) return { cards: [], note: `<p class="faint" style="font-size:12.5px; margin:0 0 10px" role="status">The mods the Reforged team publishes can't be reached now${V.error ? ` (${esc(plainError(V.error, ""))})` : ""}. Try again in a moment.</p>` };
    const q = ((window.CVault && CVault.state.modSearch) || "").trim().toLowerCase();
    const community = (window.CVault && CVault.state.mods) || [];
    const job = S.modJob && S.modJob.running ? S.modJob : null;
    const pics = D.vaultModPics || {};
    const maker = (a) => String(a || "").split(/[;(]/)[0].trim();
    const card = (v) => {
      const mine = job && job.folder === v.folder;
      const remove = (v.ours !== false || sharedOld("mods", v.folder)) && (v.state === "installed" || v.state === "update") ? `<button type="button" class="btn ghost tiny" data-vaultremove="${esc(v.folder)}" data-uid="${esc(v.uid)}" title="Deleted from this PC: the vault has it whenever you want it again">Remove</button>` : "";
      const act = mine ? `<button type="button" class="btn ghost tiny" data-vaultcancel="1">Cancel</button>`
        : v.state === "absent" ? `<button type="button" class="btn primary" data-vaultget="${esc(v.folder)}" ${job ? "disabled" : ""}>${v.cached ? "Resume" : "Install"}</button>`
        : v.state === "update" ? `${remove}<button type="button" class="btn primary" data-vaultget="${esc(v.folder)}" ${job ? "disabled" : ""}>Update</button>`
        : v.state === "installed" ? `${remove}<span class="tag accent">You have it</span>` : "";
      const note = v.state === "update" ? `<div class="mod-warn">You have an older version: Update replaces it.</div>` : "";
      const bar = mine ? `<div class="vault-progress"><span class="vault-bar" data-vaultbar="${esc(v.folder)}"><i style="width:${vaultPct(job)}%"></i></span><span class="vault-job-text faint">${esc(vaultJobText(job))}</span></div>` : "";
      const img = pics[v.folder] ? `<img loading="lazy" src="${esc(pics[v.folder])}" alt="" onerror="this.replaceWith(Object.assign(document.createElement('div'),{className:'noimg'}))">` : `<div class="noimg"></div>`;
      const src = v.source ? String(v.source) : "";
      return `<div class="vault-map vm-mod panel" data-vaultmod="${esc(v.folder)}"><div class="vm-img">${img}</div>
        <div class="vm-body"><b data-no-i18n>${esc(v.name)}</b> <span class="faint" style="font-size:12px" data-no-i18n>v${esc(v.version)}</span>
          <div class="faint" style="font-size:12px"><span data-no-i18n>${esc(maker(v.authors))}</span> · ${esc(mbOf(v.bytes))} to download · ${esc(mbOf(v.unpacked))} on disk</div>
          ${window.CVault ? CVault.creditBlock(v.authors, v.licence, src) : ""}
          <div style="font-size:12px; margin-top:2px"><span class="tag accent">Reforged edition</span>${v.licence ? ` <span class="tag accent" data-no-i18n>${esc(v.licence)}</span>` : ""}</div>
          ${v.description ? `<div style="font-size:12.5px; margin-top:4px" data-no-i18n>${esc(v.description)}</div>` : ""}
          ${note}
          <div class="row" style="gap:6px; margin-top:8px; flex-wrap:wrap">${act}</div>${bar}</div></div>`;
    };
    const list = (V.mods || []).filter((v) => !community.some((c) => c.uid === v.uid))
      .filter((v) => !q || [v.name, v.authors, v.description].some((x) => String(x || "").toLowerCase().includes(q)));
    return { cards: list.map(card), note: "" };
  }
  function modsHtml() {
    const lobby = S.modsFor === "lobby" && inLobby();
    const host = lobby && lobbyHost() && !S.online.lobby.starting && !S.online.running && !S.online.lobby.setup.resume;
    const making = !lobby && S.modsFor === "host" && hosting();  // (TODO 187: the lobby being made: the mods it starts with)
    const lobbyMods = lobby ? S.online.lobby.setup.mods || [] : making ? hostSetup().mods : [];
    const isOn = (m, mine) => ((lobby || making) && !mine ? lobbyMods.some((x) => x.uid === m.uid) : m.enabled);
    // (vault5, 0.22.3) Only the mods usable now are listed: downloaded and readable (S.mods has no others), not needing a mod that
    // isn't here, not for Reforged only while the battle is Vanilla. A mod that is on stays listed so it can be turned off.
    const mode = (lobby ? S.online.lobby.setup.options || {} : making ? hostSetup().options : S.options).ReforgedMode;
    const why = (m) => {
      const needs = (m.requires || []).filter((u) => !S.mods.some((x) => x.uid === u));
      if (needs.length) return `needs ${needs.join(", ")}`;
      if (m.reforged_only && isVanilla(mode)) return "works only in a Reforged battle";
      if (m.broken) return "it does not work with this game";  // (TODO 156: why, and turning it on all the same, are on the Installed tab)
      return "";
    };
    const all = S.mods.filter((m) => !m.builtin);
    const cant = all.filter((m) => why(m) && !isOn(m, m.ui_only));
    const own = all.filter((m) => !cant.includes(m));
    const folderHid = S.modsHidden || [];
    const hiddenN = cant.length + folderHid.length;
    const sim = own.filter((m) => !m.ui_only && m.selectable !== false);
    const row = (m, mine) => {
      const on = isOn(m, mine);
      // (what it can't be on with that is on; what it needs that isn't here is why() above)
      const clashes = (m.conflicts || []).filter((u) => S.mods.some((x) => x.uid === u && isOn(x)));
      const control = lobby && !host && !mine ? `<span class="tag ${on ? "accent" : ""}">${on ? "On" : "Off"}</span>`
        : `<button type="button" class="btn ${on ? "primary" : ""}" ${lobby && !mine ? "data-lmod" : making && !mine ? "data-hmod" : "data-mod"}="${esc(m.uid)}" data-on="${on ? 0 : 1}">${on ? "On" : "Off"}</button>`;
      return `<div class="mod-row"><div><b data-no-i18n>${esc(m.name)}</b> <span class="faint" style="font-size:12px" data-no-i18n>v${esc(m.version)}${m.author ? " · " + esc(m.author) : ""}</span>${modMark(m)}
        ${m.note ? `<div class="faint" style="font-size:12.5px"${m.builtin || m.shipped ? "" : " data-no-i18n"}>${esc(m.note)}</div>` : ""}
        ${why(m) ? `<div class="mod-warn">Not usable here: ${esc(why(m))}</div>` : ""}${on && clashes.length ? `<div class="mod-warn">Can't be on with ${esc(clashes.map((u) => (S.mods.find((x) => x.uid === u) || { name: u }).name).join(", "))}</div>` : ""}</div>
        <div class="row" style="gap:6px">${control}</div></div>`;
    };
    const missing = lobby ? lobbyMods.filter((x) => !S.mods.some((m) => m.uid === x.uid)) : [];
    const uiMods = own.filter((m) => m.ui_only && m.selectable !== false);  // (0.13.0: on from here; 0.22.3: each player's own, in an online lobby too)
    const others = own.filter((m) => !sim.includes(m) && !uiMods.includes(m));
    const install = "";
    // (0.18.0: those the vault has are one press away, in its part below)
    const fromVault = missing.filter(signedOf);
    const where = fromVault.length === missing.length ? `Get ${missing.length > 1 ? "them" : "it"} from the vault below.`
      : `Put ${missing.length > 1 ? "them" : "it"} in Reforged's mods folder${fromVault.length ? " (or get those the vault has, below)" : ""}, then press Look for new mods.${missing.some((x) => inSharedOff("mods", x.uid)) ? " " + (missing.length > 1 ? "Some are in the shared folder, which is switched off (Mod Vault, Installed)." : OFF_MOD) : ""}`;
    // (0.18.4: those here in another version than the lobby's)
    const diffs = lobby && !lobbyHost() ? lobbyModDiffs() : [];
    return `${install}${missing.length ? `<div class="mod-missing">The lobby's battle has ${missing.length > 1 ? "mods" : "a mod"} you don't have: <b data-no-i18n>${missing.map((x) => esc((vaultModOf(x.uid) || {}).name || lobbyModName(x))).join(", ")}</b>. ${where}</div>` : ""}${diffs.map((d) => `<div class="mod-missing" data-moddiff="${esc(d.uid)}">${esc(d.text)}</div>`).join("")}
      ${lobby ? modVaultHtml(lobby) : ""}
      <div class="lbl">${lobby ? "Sim mods (the battle's)" : "Sim mods"}</div>
      ${sim.length ? sim.map((m) => row(m, false)).join("") : `<p class="faint">No sim mods you can use yet. Get some in the Mod Vault.</p>`}
      ${uiMods.length ? `<div class="lbl" style="margin-top:14px">UI mods${lobby ? " (yours only)" : ""}</div><p class="faint" style="font-size:12.5px; margin:0 0 6px">They change only your own screen, in every game you start from here (online too), with any you turned on in the game's own Mods menu.</p>${uiMods.map((m) => row(m, true)).join("")}` : ""}
      ${others.length ? `<div class="lbl" style="margin-top:14px">Others</div>${others.map((m) => `<div class="mod-row"><div><b data-no-i18n>${esc(m.name)}</b><div class="faint" style="font-size:12.5px">The game uses it by itself: nothing to turn on.</div></div></div>`).join("")}` : ""}
      ${hiddenN ? `<p class="faint" id="modsHiddenNote" style="font-size:12.5px; margin:12px 0 0" title="${esc(cant.map((m) => `${m.name}: ${why(m)}`).concat(folderHid.map((h) => `${h.folder}: ${h.why}`)).join("\n"))}">${hiddenN === 1 ? "1 mod hidden: not usable here" : `${hiddenN} mods hidden: not usable here`}</p><details class="mods-cant"><summary>Show them, with why</summary>${cant.map((m) => `<div class="mod-row"><div><b data-no-i18n>${esc(m.name)}</b>${m.broken ? ` <span class="tag warn">Does not work here</span>` : ""}<div class="mod-warn"><span>${m.broken ? esc(m.broken.why) : `Not usable here: ${esc(why(m))}`}</span></div></div></div>`).join("")}${folderHid.map((h) => `<div class="mod-row"><div><b data-no-i18n>${esc(h.folder)}</b><div class="mod-warn"><span>${esc(h.why)}</span></div></div></div>`).join("")}</details>` : ""}
      <p style="margin:10px 0 0"><button type="button" class="btn ghost tiny" data-gomods="1">Open the Mod Vault</button></p>
      <div class="lbl" style="margin-top:14px">Built in, used when needed</div>
      ${S.mods.filter((m) => m.builtin).map((m) => `<div class="mod-row"><div><b>${esc(m.name)}</b> <span class="tag ${m.kind === "AI" ? "accent" : "gold"}">${esc(m.kind)}</span><div class="faint" style="font-size:12.5px">${esc(m.note || "")}</div></div></div>`).join("")}`;
  }
  function drawMods() {
    if (Press.hold(drawMods)) return;
    const d = $("#modsDialog");
    if (!d || !d.open) return;
    const lobby = S.modsFor === "lobby" && inLobby();
    const rn = $("#modsRescanNote");
    if (rn) rn.textContent = S.modsRescanNote || "";
    $("#modsNote").textContent = S.modsFor === "host" && hosting() ? "The mods your lobby starts with. Every player needs them too: the games check before the battle starts." : !lobby ? "The sim mods turned on here are in every skirmish you start, and each game's replay names them."
      : lobbyHost() ? "The mods in this online battle. Every player needs them too: the games check before the battle starts."
      : "The host picks the mods in this battle. You need each of them too: the games check before the battle starts.";
    const cantOpen = !!$("#modsList details.mods-cant[open]");  // (drawn again: the list of the hidden ones stays as it was)
    $("#modsList").innerHTML = modsHtml();
    if (cantOpen && $("#modsList details.mods-cant")) $("#modsList details.mods-cant").open = true;
  }
  async function openMods(where) {
    S.modsFor = where;
    S.modsRescanNote = "";
    $("#modsDialog").showModal();
    drawMods();
    const was = modsSwitched;
    const mods = await Api.mods();  // (mods put in the folder meanwhile)
    const hid = Api.modsHidden ? await Api.modsHidden().catch(() => []) : [];
    if (was === modsSwitched && (JSON.stringify(mods) !== JSON.stringify(S.mods) || JSON.stringify(hid) !== JSON.stringify(S.modsHidden || []))) { S.mods = mods; S.modsHidden = hid; drawMods(); }
    loadModVault();  // (0.18.0: the vault's list, asked for each time the window opens)
  }
  // "Look for new mods": the mods folder read again, and what it found said on the page where the player is looking (a toast
  // hides behind the open window), the folders it can't use listed with why
  async function rescanMods(button) {
    if (button) button.disabled = true;
    S.modsRescanNote = "Looking…";
    drawMods(); if (S.view === "mods") render();
    let note = "";
    try {
      const had = new Set(S.mods.map((m) => m.uid));
      const [mods, hid] = await Promise.all([Api.mods(), Api.modsHidden ? Api.modsHidden() : []]);
      S.mods = mods;
      S.modsHidden = Array.isArray(hid) ? hid : [];
      const added = mods.filter((m) => !m.builtin && !had.has(m.uid));
      const gone = [...had].filter((u) => !mods.some((m) => m.uid === u));
      note = added.length ? `Found ${added.length === 1 ? "a new mod" : added.length + " new mods"}: ${added.map((m) => m.name).join(", ")}.` : gone.length ? "A mod that was here is gone." : "Nothing new: the mods folder is read again.";
    } catch (e) {
      note = "Not read: " + plainError(String(e), "try again in a moment.");
    }
    S.modsRescanNote = note;
    if (button) button.disabled = false;
    drawMods();
    if (S.view === "mods") render();
    if (window.VaultUpd) VaultUpd.check(true);
  }
  // (TODO 245) The hash of the host's files goes with the entry: sent after it, it is a second change of the setup, which takes
  // back everybody's Ready. A large mod is not waited for longer than this; its hash follows (hostModSync).
  const HASH_WAIT = 1000;
  let lobbyModRun = Promise.resolve();  // (one click after another: each sends the whole list)
  function lobbyMod(uid, on) {
    const id = S.online.lobby.id, run = lobbyModRun.then(() => lobbyModNow(id, uid, on));
    lobbyModRun = run.catch(() => {});
    return run;
  }
  async function lobbyModNow(id, uid, on) {
    const here = S.mods.find((x) => x.uid === uid);
    if (on && here && here.removable && Api.modContents) {
      const read = Api.modContents([uid]).then((r) => { S.modHash = Object.assign({}, S.modHash, r || {}); }).catch(() => {});
      await Promise.race([read, new Promise((r) => setTimeout(r, HASH_WAIT))]);
    }
    if (!inLobby() || S.online.lobby.id !== id) return;
    const st = S.online.lobby.setup, list = (st.mods || []).filter((x) => x.uid !== uid).map((x) => (st.resume ? x : asHere(x)));
    if (on) list.push(asHere({ uid }));
    await lobbyChange({ mods: list }, false);
    drawMods();
  }

  // (0.23.3) Why the game is not usable, in the page's language: what it means and what to try (errors.js), for Settings' Your game
  // (the folder just tried and refused, else the saved one gone bad, else why none was found)
  function gameWhyErr(i) {
    const e = S.gameTried || i.setError || (!i.ok && i.error) || "";
    return coded(e) ? e : "";
  }
  function gameWhy(err) {
    const p = RF.parse(err);
    const f = RF.facts(p.code, p.detail, window.Problems && Problems.factsNow());
    return `${RF.mean(p.code, f)} ${RF.tryit(p.code, f)}`;
  }
  async function browseGameDir() {
    const r = await Api.gameBrowse().catch(() => null);
    if (r && r.ok && r.path) {
      const box = $("#gameDir");
      if (box) box.value = r.path;
      await setGameDir(r.path);
    }
  }
  async function setGameDir(dir) {
    const r = await Api.setGameDir(dir);
    if (!r.ok) {
      if (coded(r.error)) { S.gameTried = r.error; render(); }   // (0.23.3: why, under the box, whatever the problem window did before)
      return toast(plainError(r.error, "Not saved"), 6000);
    }
    S.gameTried = "";
    [S.install, S.engines] = await Promise.all([Api.install(), Api.engines()]);
    render();
    toast(dir ? "Game folder saved" : "The launcher finds the game by itself again");
  }

  async function start() {
    if (win) $("#winctl").hidden = false;
    $("#chipPreview").hidden = !Api.isPreview;
    drawSidebar();  // (0.17: the side bar first, so the window has its navigation while the rest loads)
    [S.install, S.engines, S.maps, S.mods, S.replays, S.logs, S.content] = await Promise.all([Api.install(), Api.engines(), Api.maps(), Api.mods(), Api.replays(),
      Api.logs ? Api.logs() : [], Api.content ? Api.content() : []]);
    if (Api.onlineInfo) S.online = await Api.onlineInfo();
    loadShared();
    syncPlayerName(S.online);
    loadGameProfile();
    loadMe();  // (0.17: the player's rating at the side bar's foot)
    genInfo().then((g) => { if (g && (g.catalog || (g.versions || []).length) && (["play", "maps", "home"].includes(S.view) || hosting())) render(); });  // ([mapgen] 0.19.0)
    // (Launcher-Test.bat, for the developer, 2026-12-08: battles and the campaign start the test game build, with its own
    // settings, replays and saves (releases/test-profile), when the test engine's manifest is here; players have none)
    const testEngine = S.engines.find((e) => e.id === ENGINE + "-test" && installed(e));
    if (S.install && S.install.testBuild && testEngine) S.engine = testEngine.id;
    S.maps.sort((a, b) => a.name.localeCompare(b.name));
    if (!mapOf(S.map) && S.maps.length) S.map = S.maps[0].folder;
    fitSlots();
    const fromHash = location.hash.slice(1);
    if (views[fromHash] && TITLES[fromHash]) S.view = fromHash;  // (#play etc.: a view straight away)
    go(S.view);
    loadLogos();
    // (0.18.3: the problem windows' Try again for a file given by hand, the page again in a new language; the game's
    // folder's problems said now)
    Problems.onContentFile((id) => installContent(id));
    Problems.onRetry(() => recheckAll());
    Problems.onLang(() => render());
    Problems.onFacts(() => { if (!S.updating) drawDock(); });
    gameProblems();
    Welcome.atStart();
    // (an update on our server: asked at the start, then every half hour)
    checkUpdate();
    setInterval(checkUpdate, 30 * 60 * 1000);
    // (2026-12-06: the support reminder, now and then; see supportReminder)
    setTimeout(supportReminder, 20 * 1000);
    // (launcher 0.12.0: the notice before maintenance every minute; Discord's setting; mods dropped on the window)
    pollNotice();
    setInterval(pollNotice, 60 * 1000);
    if (Api.discordState) { S.discord = await Api.discordState(); discordUpdate(); }
    // (launcher 0.13.0: a Discord friend's Join taken; friends looked at every minute; the queue's state)
    if (Api.discordTakeJoin) setInterval(async () => {
      if (!S.discord || !S.discord.on) return;
      const j = await Api.discordTakeJoin();
      if (j.ok && j.code && !inLobby()) { if (S.view !== "multiplayer") go("multiplayer"); onlineDo({ code: j.code }); }
    }, 3000);
    loadFriends();
    setInterval(() => loadFriends(true), 60 * 1000);
    // (0.17: the side bar's count of open games and Home's server state, every 20 s on the other pages)
    sbRefresh();
    setInterval(sbRefresh, 20 * 1000);
    // (0.23.16: on the other pages only a lobby or a battle that begins or ends is noticed; before, the footer said "In game" until the Multiplayer page was opened again)
    const lobbyStage = (o) => [!!o.running, !!o.member, !!(o.lobby && o.lobby.starting)].join();
    setInterval(async () => {
      const was = S.online;
      if (onlinePage() || !was || !was.user || !(was.running || was.member)) return;
      const o = await Api.onlineInfo().catch(() => null);
      if (o && !onlinePage()) lobbySounds(o);  // (TODO 302)
      if (o && !onlinePage() && S.online === was && lobbyStage(o) !== lobbyStage(was)) refreshOnline();
    }, 3000);
    // (0.15.0: the chat follows the sign-in; the open chat is read when the window comes back)
    chatEnsure();
    setInterval(chatEnsure, 4000);
    window.addEventListener("focus", () => { if (S.view === "chat") chatMarkRead().then(drawChat); });
    // ([B1] 0.18.5) the maps folder looked at now (maps dropped in while the launcher was closed) and each time the window
    // comes back (the player was in Explorer)
    checkMaps(true);
    window.addEventListener("focus", () => checkMaps(false));
    window.addEventListener("focus", tellBrokenMods);
    readLoudRule();
    // (0.13.0: the players muted here are hidden in battle too: the game gets them at the launch)
    if (Api.setMuted) Api.setMuted(S.mutedNames);
    const wv =window.__TAURI__ && window.__TAURI__.webview && window.__TAURI__.webview.getCurrentWebview ? window.__TAURI__.webview.getCurrentWebview() : null;
    if (wv && wv.onDragDropEvent && Api.modInstall) {
      wv.onDragDropEvent((e) => {
        const p = e.payload || {};
        if (p.type !== "drop" || !(p.paths || []).length) return;
        if (S.view !== "mods") return toast("To install a mod, open the Mod Vault (in the side bar) and drop it there.", 5000);
        installMods(p.paths);
      }).catch(() => {});
    }
  }
  start();
})();
