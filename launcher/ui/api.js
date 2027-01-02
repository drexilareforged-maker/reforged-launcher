// The launcher UI's only door to the outside: every call the views make goes through here.
// In Tauri (window.__TAURI__) each call is a Rust command of the same name (launcher/src-tauri, step 2).
// In a plain browser it answers from the bundled data and the map catalog, and Launch shows the
// session file it would write, so the UI can be designed and checked before the Rust side exists.
// Status: written 2026-11-27.

// [B1] (0.18.5, a player's report: a community map dropped into the maps folder never showed) Each map's scenario file
// as the map list found it (a community map's "name.v0012/name_scenario.lua", not always <folder>/<folder>_scenario.lua):
// the battle's session names that one. Filled from every map list the page reads.
window.MapScenarios = (() => {
  const known = {};
  return {
    note(list) { (list || []).forEach((m) => { if (m && m.folder && m.scenario) known[String(m.folder).toLowerCase()] = m.scenario; }); return list; },
    of(folder) { return known[String(folder || "").toLowerCase()] || `/maps/${folder}/${folder}_scenario.lua`; },
  };
})();

window.Api = (() => {
  // (TODO 245) Another mod that made room for a fetched one (modcopies.rs put): the page says where it is kept (app.js)
  const tellAside = (r, kind) => { if (r && r.aside) window.dispatchEvent(new CustomEvent(kind === "map" ? "map-aside" : "mod-aside", { detail: r.aside })); return r; };
  const tauri = window.__TAURI__ && window.__TAURI__.core;
  // (0.18.3: a call begun at the player's click is watched, so its error's window opens when it comes back)
  const invoke = (cmd, args) => { const p = tauri.invoke(cmd, args || {}); return window.Problems ? Problems.track(p) : p; };
  const bridged = !tauri && window.SC64_BRIDGE === true;  // (launcher/bridge/serve.py, until Tauri is built)
  const D = window.LAUNCHER_DATA;

  const mock = {
    async install() {
      return { gameDir: "C:\\Games\\Supreme Commander Forged Alliance", source: "preview", gameVersion: "1.6.6", ok: true, extraScd: [] };
    },
    async engines() { return D.engines; },
    async maps() { return MapScenarios.note((window.MAP_CATALOG || []).filter((m) => m.players >= 2)); },
    async mods() { return D.mods.map((m) => Object.assign({ builtin: true }, m)); },
    async replays() { return []; },
    async saves() { return []; },
    async logs() { return []; },
    async content() { return []; },
    // [mapgen] (in a browser no map is made)
    async mapgenInfo() { return { ok: true, versions: [], newest: null, safe_biomes: [], left_out: [], keep_days: 30 }; },
    async mapgenMake() { return { ok: false, error: "Opened in a browser: no map is made." }; },
    async lanInfo() { return { address: null, port: 16010, network: null }; },
    async lanGames() { return { ok: true, games: [] }; },
    async mapShare() { return { ok: false, error: "Opened in a browser." }; },
    async mapFetch() { return { ok: false, error: "Opened in a browser." }; },
    async internetInfo() { return { upnp: false, error: "Opened in a browser: the router isn't asked.", port: 16010 }; },
    async internetPort() { return { ok: false, error: "Opened in a browser." }; },
    // (in a browser the project's pages open in a new tab, from D.links)
    async openLink(which) {
      const l = (D.links || []).find((x) => x.key === which);
      if (l) window.open(l.url, "_blank", "noopener");
      return { ok: !!l };
    },
    async onlineInfo() { return { ok: true, configured: false, user: null, lobby: null, lines: [], running: false, dev: true }; },
    async updateCheck() { return { ok: true, configured: false }; },
    async factionLogos() { return Object.fromEntries(["uef", "aeon", "cybran", "seraphim"].map((k) => [k, "../cache/factions/" + k + ".png"])); },
    // (U4: the Unit Manager's units, a few of the game's for the page alone)
    async unitCatalog() {
      const u = (id, name, desc, faction, tech, kind) => ({ id, name, desc, faction, tech, kind });
      return { ok: true, units: [u("uel0201", "MA12 Striker", "Medium Tank", "uef", 1, "land"), u("ual0201", "Aurora", "Light Tank", "aeon", 1, "land"),
        u("url0107", "Mantis", "Assault Bot", "cybran", 1, "land"), u("xsl0201", "Thaam", "Medium Tank", "seraphim", 1, "land"),
        u("uea0305", "Broadsword", "Heavy Gunship", "uef", 3, "air"), u("ueb1103", "Mass Extractor", "Mass Extractor", "uef", 1, "base"),
        u("ueb1202", "Mass Extractor", "Mass Extractor", "uef", 2, "base"), u("uel0401", "Fatboy", "Experimental Mobile Factory", "uef", 4, "land")] };
    },
    async launch(config) {
      return { ok: true, preview: true, session: Session.forLaunch(config), command: Session.command(config) };
    },
  };

  // (a replay's time, from the file's: the PC's own clock, in the launcher's language (0.18.3))
  const loc = () => (window.I18N && window.I18N.lang === "ru" ? "ru-RU" : []);
  const dated = (list) =>
    (list || []).map((r) => Object.defineProperty(Object.assign({}, r), "date", {
      // (written each time it is shown: in the language of that moment)
      get: () => r.date || (r.modified ? new Date(r.modified).toLocaleString(loc(), { dateStyle: "medium", timeStyle: "short" }) : ""),
      enumerable: true, configurable: true,
    }));
  // The desktop app (launcher/src-tauri, 2026-11-28): engines are its manifests (launcher/engines/*.json: installed or
  // not, the build on disk, what each can start); mods stay the bundled list until the mod manager; map previews come
  // over the app's sc64cache scheme. A launch carries the AIs' names, for the notes on what an engine had to change.
  // [mapgen] (0.19.0) a blind or unexplored generated map (the catalog's "hidden"): its preview and starts not shown before
  // the battle, on any page
  const blind = (list) => (list || []).map((m) => (m && m.hidden ? Object.assign({}, m, { preview: null, spots: null }) : m));
  const withNames = (config) => Object.assign({}, config, { aiNames: Object.fromEntries(D.ais.map((a) => [a.key, a.name])), scenario: MapScenarios.of(config.map) });
  const real = {
    install: () => invoke("install"),
    engines: () => invoke("engines"),
    maps: () => invoke("maps").then((l) => MapScenarios.note(blind(l))),
    // ([B1] 0.18.5) the player's maps folder looked at again; the catalog made again when it changed
    // (fix-launcher2) `settle`: a change is acted on only when two looks, a few seconds apart, saw the same folder (a map still being copied in)
    mapsCheck: (settle) => invoke("maps_check", { settle: !!settle }),
    // (the bundled list: the mods our fork brings and uses by itself (the fixes); then the player's
    // own, from their mods folder, each a sim mod they turn on here or a UI mod the game's Mods menu turns on)
    // (the bundled list's "Game" entries are the original game's own mods, which the app now reads from its mods.scd)
    mods: () => invoke("mods").then((own) => D.mods.filter((m) => m.kind !== "Game").map((m) => Object.assign({ builtin: true }, m)).concat(own || [])),
    setMod: (uid, on, anyway) => invoke("set_mod", { uid, on, anyway: !!anyway }),  // (TODO 156: anyway: also one that does not work here)
    modsFolder: () => invoke("mods_folder"),
    // (TODO 245, src-tauri/src/modcopies.rs: Reforged's own mods folder beside the player's, and a mod that is in both)
    modsOwnFolder: () => invoke("mods_own_folder"),
    modContents: (uids) => invoke("mod_contents", { uids }),
    mapContents: (folders) => invoke("map_contents", { folders }),
    mapCopy: (folder, which) => invoke("map_copy", { folder, which }),
    mapsOwnFolder: () => invoke("maps_own_folder"),
    // (TODO 268, src-tauri/src/folders.rs: Reforged's own folders, and the ones shared with other game clients, which can be switched off)
    sharedFolders: () => invoke("shared_folders"),
    sharedRemovable: () => invoke("shared_removable"),
    sharedAbout: (kind) => invoke("shared_about", { kind }),
    sharedUse: (kind, on) => invoke("shared_use", { kind, on }),
    sharedCopy: (kind, id) => invoke("shared_copy", { kind, id: id || null }),
    sharedHas: (kind, ids) => invoke("shared_has", { kind, ids }),
    modCopy: (uid, which) => invoke("mod_copy", { uid, which }),
    setMuted: (names) => invoke("set_muted", { names }),
    openFolder: (which) => invoke("open_folder", { which }),  // (a maps or mods folder, in Explorer: "maps", "mods" are ours, "shared-maps", "shared-mods" the shared ones)
    openLink: (which) => invoke("open_link", { which }),  // (Ko-fi, Patreon, Discord, YouTube in the browser: online.json's links; 2026-12-06)
    refreshMaps: () => invoke("refresh_maps"),
    factionLogos: () => invoke("faction_logos"),  // (0.16.3: the factions' logos from the player's own game, src/factions.rs)
    unitCatalog: (mods) => invoke("unit_catalog", { mods: mods || [] }),  // (U4: the Unit Manager's units, src/units.rs)
    engineInstall: (id) => invoke("engine_install", { id }),
    content: () => invoke("content"),
    contentInstall: (id) => invoke("content_install", { id }),
    lanInfo: () => invoke("lan_info"),
    lanGames: () => invoke("lan_games"),
    mapShare: (on) => invoke("map_share", { on }),
    mapFetch: (address, folder) => invoke("map_fetch", { address, folder }),
    internetInfo: () => invoke("internet_info"),
    internetPort: (open) => invoke("internet_port", { open }),
    engineRemove: (id) => invoke("engine_remove", { id }),
    replays: () => invoke("replays").then(dated),
    saves: () => invoke("saves").then(dated),
    // (2026-12-08, a reported fault: nothing happened on a click of the Campaign buttons: the session file is a
    // battle's, made from its players; a launch without players (the campaign, a replay, a saved game) has none and
    // the app writes none for it, so it is sent empty. Until 0.16.2 its making threw on the missing players and
    // nothing started.)
    launch: (config) => invoke("launch", { config: withNames(config), session: Session.forLaunch(config) }),
    launchPreview: (config) => invoke("launch_preview", { config: withNames(config) }),
    setGameDir: (dir) => invoke("set_game_dir", { dir }),
    // (0.23.3: the Windows Open window for the game's own program, SupremeCommander.exe or a disc copy's ForgedAlliance.exe; only a path comes back)
    gameBrowse: () => invoke("game_browse"),
    // (0.22.1, LOUD mode: whether the player's own LOUD install is found, and the folder the player chose for it; src/loudmode.rs)
    loudStatus: () => invoke("loud_status"),
    loudSetDir: (dir) => invoke("loud_set_dir", { dir }),
    loudBrowse: () => invoke("loud_browse"),
    loudFingerprint: () => invoke("loud_fingerprint"),
    loudRule: () => invoke("loud_rule"),   // (TODO 226: how far from the map's edge the installed game's AI: LOUD needs its start)
    loudMaps: () => invoke("loud_maps"),   // (loudreal: the maps LOUD's own install carries, not the Forged Alliance folder's)
    // (a log's start: the launch's stamp in its name, YYYYMMDD-HHMMSS; its file's time is when it was last written)
    logs: () => invoke("logs").then((list) => dated(list).map((l) => {
      const m = /^(\d{4})(\d\d)(\d\d)-(\d\d)(\d\d)(\d\d)$/.exec(l.stamp || "");
      const started = m ? new Date(+m[1], +m[2] - 1, +m[3], +m[4], +m[5], +m[6]) : null;
      return Object.defineProperty(l, "started", {
        get: () => (started ? started.toLocaleString(loc(), { dateStyle: "medium", timeStyle: "short" }) : l.date), enumerable: true, configurable: true,
      });
    })),
    readLog: (file) => invoke("read_log", { file }),
    // Online play and updates (step 6, 2026-11-30: src-tauri/src/online.rs)
    onlineInfo: () => invoke("online_info"),
    onlineSignup: (invite, name, password) => invoke("online_signup", { invite, name, password }),
    onlineSignin: (name, password) => invoke("online_signin", { name, password }),
    onlineSignout: () => invoke("online_signout"),
    onlineLobbies: () => invoke("online_lobbies"),
    // (launcher 0.17 with server 0.7.1: one open game as a player sees it before joining: its starts, ratings, options and
    // mods; an older server has no such call and the page shows the list's part)
    onlineLobbyView: (id) => invoke("online_lobby_view", { id }),
    onlineHost: (config) => invoke("online_host", { config }),
    onlineJoin: (config) => invoke("online_join", { config }),
    onlineLeave: () => invoke("online_leave"),
    onlineRejoinable: () => invoke("online_rejoinable"),
    onlineRejoin: (id, config) => invoke("online_rejoin", { id, config }),
    // (the launcher's lobby, task E: a change, the host's or the player's own; a chat line; the host's Launch with the
    // session made from the setup it saw; a player sent away)
    onlineChange: (op, mine) => invoke("online_change", { op, mine: !!mine }),
    onlineChat: (text) => invoke("online_chat", { text }),
    onlineLaunch: (session, rev) => invoke("online_launch", { session, rev }),
    onlineVote: (vote) => invoke("online_vote", { vote }),
    onlineSession: (session) => invoke("online_session", { session }),
    onlineKick: (user, reason) => invoke("online_kick", { user, reason: reason || null }),
    onlineDraw: (op) => invoke("online_draw", { op }),  // (U3, 2026-12-11: the host's draw at launch, op with the setup's rev)
    onlineResume: (config) => invoke("online_resume", { config }),  // (a saved online game in a lobby of its own: task F)
    onlineReplays: () => invoke("online_replays"),
    reopenWatch: () => invoke("reopen_watch"),  // ([oldsave] the game's Load window asked for a save's own version)
    replayGame: (file, get) => invoke("replay_game", { file, get }),  // ([oldgame] TODO 97: the game version a replay was played on)
    onlineReplayGet: (id, engine) => invoke("online_replay_get", { id, engine }),
    updateCheck: () => invoke("update_check"),
    updateInstall: (kind) => invoke("update_install", { kind }),
    // Launcher 0.12.0 (2026-12-01: src-tauri/src/extras.rs, discord.rs): players and ratings, the match history, the
    // vault searched, live games, reports and the admins' tools, the notice and the server's state, the connection
    // test, the map vault, mods installed and removed, a replay's setup (Rehost), Discord status
    onlineMe: () => invoke("online_me"),
    onlinePlayers: (search) => invoke("online_players", { search }),
    onlinePlayer: (name) => invoke("online_player", { name }),
    onlineGames: (player) => invoke("online_games", { player }),
    onlineReplaySearch: (filter) => invoke("online_replay_search", { filter }),
    // (relay3) Settings, Server connection: Automatic / Direct / Through Moscow (src-tauri online.rs server_route)
    serverRoute: () => invoke("server_route"),
    serverRouteSet: (mode) => invoke("server_route_set", { mode }),
    onlineSettings: () => invoke("online_settings"),  // (replays1: the account's sharing choice, server 0.8.1)
    onlineSettingsSet: (shareReplays) => invoke("online_settings_set", { shareReplays: !!shareReplays }),
    onlineFlagSet: (country) => invoke("online_settings_set", { country }),  // (the flag beside one's name: two letters, "" for none; server 0.9.4)
    onlineLookSet: (avatar, emblem) => invoke("online_settings_set", { avatar, emblem }),  // (names of ui/avatars.js, "" for none; a server that has them says so)
    windowsCountry: () => invoke("windows_country"),  // (Windows' own region setting, only to offer that flag first)
    onlineReplayAbout: (id) => invoke("online_replay_about", { id }),  // (what a replay's file says of its game; server 0.9.4)
    onlineReport: (name, reason) => invoke("online_report", { name, reason }),
    onlineAdmin: (action, body) => invoke("online_admin", { action, body: body || {} }),
    onlineNotice: () => invoke("online_notice"),
    onlineStatus: () => invoke("online_status"),
    onlineLive: () => invoke("online_live"),
    onlineLiveWatch: (game, engine) => invoke("online_live_watch", { game, engine }),
    onlineLiveState: () => invoke("online_live_state"),
    onlineLiveStop: () => invoke("online_live_stop"),
    netTest: () => invoke("net_test"),
    vaultMaps: (search) => invoke("vault_maps", { search }),
    vaultMapGet: (id, want, chosen) => invoke("vault_map_get", { id, want: want || "", chosen: !!chosen }).then((r) => tellAside(r, "map")),
    vaultMapPreview: (id) => invoke("vault_map_preview", { id }),
    vaultMapShare: (o) => invoke("vault_map_share", o),
    // vault3 (src-tauri/src/communityvault.rs): the community vault for maps and mods; terms, reports, the lobby's notice
    cvInfo: () => invoke("cv_info"),
    cvStatus: () => invoke("cv_status"),
    cvMods: (search) => invoke("cv_mods", { search }),
    cvLookup: (query) => invoke("cv_lookup", { query }),
    cvMine: () => invoke("cv_mine"),
    cvReport: (id, body) => invoke("cv_report", { id, body }),
    cvCounter: (id, body) => invoke("cv_counter", { id, body }),
    cvWithdraw: (id) => invoke("cv_withdraw", { id }),
    cvAdmin: (action, body) => invoke("cv_admin", { action, body: body || {} }),
    cvModGet: (id) => invoke("cv_mod_get", { id }).then((r) => tellAside(r)),
    cvModShare: (req) => invoke("cv_mod_share", { req }),
    modInstall: (path) => invoke("mod_install", { path }),
    modRemove: (uid) => invoke("mod_remove", { uid }),
    // Launcher 0.18.0 (src-tauri/src/vaultmods.rs): the mod vault (mods too large to pass on in a lobby, published once)
    vaultMods: () => invoke("vault_mods"),
    vaultModGet: (folder) => invoke("vault_mod_get", { folder }),
    vaultModState: () => invoke("vault_mod_state"),
    vaultModCancel: () => invoke("vault_mod_cancel"),
    vaultModRemove: (folder, uid) => invoke("vault_mod_remove", { folder, uid }),
    // vault5 (0.22.3, src-tauri/src/vaultupdates.rs): what the vault has newer than what is installed, and putting it in place
    vaultUpdates: () => invoke("vault_updates"),
    vaultUpdateApply: (kind, id, installed) => invoke("vault_update_apply", { kind, id, installed }).then((r) => tellAside(r, kind)),
    vaultMapRemove: (folder) => invoke("vault_map_remove", { folder }),
    vaultMapRecord: () => invoke("vault_map_record"),
    // rsurv1 (0.23.0, src-tauri/src/survival.rs): the Reforged Survival tab: the server's seed, boards and the player's own results,
    // the games started from the tab and their results, a Ranked result sent with its replay, a kept run's replay fetched
    survivalGet: (what, scope, week, table) => invoke("survival_get", { what, scope: scope || null, week: week == null ? null : week, table: table == null ? null : table }),
    survivalLaunched: (o) => invoke("survival_launched", o),
    survivalState: () => invoke("survival_state"),
    survivalForget: (id) => invoke("survival_forget", { id }),
    survivalSend: (id) => invoke("survival_send", { id }),
    survivalReplayGet: (id, engine) => invoke("survival_replay_get", { id, engine }),
    campaignMaps: () => invoke("campaign_maps"),  // (TODO 265: the missions' pictures, of the player's own install)
    // (0.24.0, src-tauri/src/unitpacks.rs) the graphics pack: how each faction's download stands, asked for, paused, removed, used or not
    unitPacks: () => invoke("unit_packs"),
    unitPacksGet: (ids) => invoke("unit_packs_get", { ids }),
    unitPacksPause: (on) => invoke("unit_packs_pause", { on }),
    unitPacksRemove: (id) => invoke("unit_packs_remove", { id }),
    unitPacksUse: (id, on) => invoke("unit_packs_use", { id, on }),
    unitPacksHide: () => invoke("unit_packs_hide"),
    // (src-tauri/src/campaign.rs) the campaign's missions: their times, sent with the replay, and the boards
    campaignGet: (what, mission, difficulty, scope) => invoke("campaign_get", { what, mission: mission || null, difficulty: difficulty || null, scope: scope || null }),
    campaignLaunched: (log, build) => invoke("campaign_launched", { log, build: build || null }),
    campaignState: () => invoke("campaign_state"),
    campaignForget: (id) => invoke("campaign_forget", { id }),
    campaignSend: (id) => invoke("campaign_send", { id }),
    campaignRemove: (run) => invoke("campaign_remove", { run }),
    campaignReplayGet: (id, engine) => invoke("campaign_replay_get", { id, engine }),
    modsHidden: () => invoke("mods_hidden"),
    replaySetup: (file) => invoke("replay_setup", { file }),
    discordState: () => invoke("discord_state"),
    discordSet: (on) => invoke("discord_set", { on }),
    discordActivity: (activity) => invoke("discord_activity", { activity }),
    // Launcher 0.13.0 (src-tauri/src/extras2.rs, online.rs, discord.rs): passwords, crash reports, friends, the lobby's
    // missing map and mods, the 1v1 queue, a Discord friend's Join
    onlinePassword: (old, nw) => invoke("online_password", { old, new: nw }),
    onlineName: (name, password) => invoke("online_name", { name, password }),  // (TODO 293)
    onlinePasswordReset: (name, code, nw) => invoke("online_password_reset", { name, code, new: nw }),
    crashPreview: (file) => invoke("crash_preview", { file }),
    crashSend: (file, note) => invoke("crash_send", { file, note }),
    onlineFriends: () => invoke("online_friends"),
    onlineFriend: (name, add) => invoke("online_friend", { name, add }),
    onlineWant: (kind, name) => invoke("online_want", { kind, name }),
    onlineQueue: (join, config) => invoke("online_queue", { join, config }),
    onlineQueuePoll: (config) => invoke("online_queue_poll", { config }),
    discordTakeJoin: () => invoke("discord_take_join"),
    // Launcher 0.15.0 (src-tauri/src/chat.rs): the Chat page (the Reforged chat, private chats, blocks, friends)
    chatCall: (method, path, body) => invoke("chat_call", { method, path, body: body || null }),
    // Launcher 0.18.3 (src-tauri/src/diag.rs): a launch watched for its first seconds; this PC's facts for the problem
    // window; an error the page showed, logged; the report collected, sent (only on Send), saved; a content's archive
    // the player downloaded (its bytes as the raw body, or its path); the update routes' last results
    launchWatch: () => invoke("launch_watch"),
    pcFacts: () => invoke("pc_facts"),
    diagNote: (code, detail, place) => invoke("diag_note", { code, detail: String(detail || ""), place: String(place || "") }),
    reportCollect: (ctx) => invoke("report_collect", { ctx }),
    reportSend: (report) => invoke("report_send", { report }),
    reportSave: (id, text) => invoke("report_save", { id, text }),
    contentFile: (id, bytes) => tauri.invoke("content_file", bytes, { headers: { "x-content-id": id } }),
    contentFilePath: (id, path) => invoke("content_file_path", { id, path }),
    routesInfo: () => invoke("routes_info"),
    // Launcher 0.20.4 (PR-144): the game's own current profile name, from its Game.prefs
    gameProfile: () => invoke("game_profile"),
    // Launcher 0.20.1 (src-tauri/src/keyimport.rs): Settings > "Import settings from another client". `text`: the
    // [keypage] 0.23.13 (src-tauri/src/hotkeys.rs): the game's list of its keys, and the page's changes for its next start
    // [unitdb] 0.23.13 (src-tauri/src/unitdb.rs): every unit with its numbers in both games, made by the installed game
    unitTable: (engine) => invoke("unit_table", { engine }),
    hotkeysRead: () => invoke("hotkeys_read"),
    gameRunning: () => invoke("game_running"),  // (TODO 302: the notification sounds are silent while a game runs)
    hotkeysSave: (edits) => invoke("hotkeys_save", { edits }),
    // text of a file the player chose (read on the page), or null for the other client's default file; read as data only
    keyImportPreview: (text) => invoke("keyimport_preview", { text: text == null ? null : String(text) }),
    keyImportApply: (text, keys, settings) => invoke("keyimport_apply", { text: text == null ? null : String(text), keys: !!keys, settings: !!settings }),
    // Launcher 0.21.2 (src-tauri/src/settingsbackup.rs, PR-151): Settings > "Back up and restore my settings". `page`: the page's own
    // choices (what it keeps in its storage); the backup asks where to save in a Windows "Save as" window; a restore is read first
    // (settingsRestorePreview: nothing written), then written for the parts ticked (settingsRestoreApply)
    settingsBackup: (page) => invoke("settings_backup", { page: page || {} }),
    settingsRestorePreview: (text, page) => invoke("settings_restore_preview", { text: String(text), page: page || {} }),
    settingsRestoreApply: (text, keys, settings, launcher) => invoke("settings_restore_apply", { text: String(text), keys: !!keys, settings: !!settings, launcher: !!launcher }),
    // [mapgen] Launcher 0.19.0 (src-tauri/src/mapgen.rs): the map generator: its versions (downloaded or not), its own
    // option lists, a map made (new, or the one a generated map's name names, as a lobby's or a replay's), a map played
    mapgenInfo: () => invoke("mapgen_info"),
    mapgenLists: (version) => invoke("mapgen_lists", { version }),
    mapgenMake: (config) => invoke("mapgen_make", { config }),
    mapgenUsed: (name) => invoke("mapgen_used", { name }),
    // [mapmaker] Launcher 0.21.0 (src-tauri/src/mapmaker.rs): the Map Maker: a map's markers read, an adjusted map saved as
    // the player's own, the maps folder and the vault's sharing licence
    mapmakerOpen: (folder) => invoke("mapmaker_open", { folder }),
    mapmakerSave: (req) => invoke("mapmaker_save", { req }),
    mapmakerInfo: () => invoke("mapmaker_info"),
  };

  const get = (path) => fetch(path, { cache: "no-store" }).then((r) => r.json());
  const bridge = Object.assign({}, mock, {
    install: () => get("/api/install"),
    replays: () => get("/api/replays").then(dated),
    launch: (config) =>
      fetch("/api/launch", {
        method: "POST",
        headers: { "Content-Type": "application/json", "X-SC64": "1" },
        body: JSON.stringify({ config, session: Session.forLaunch(config) }),
      }).then((r) => r.json()),
  });

  return Object.assign({ isPreview: !tauri && !bridged }, tauri ? real : bridged ? bridge : mock);
})();

// The game configuration a lobby hands the engine (FA-Remaster: --session <file>), written as Lua.
window.Session = (() => {
  const luaStr = (s) => "'" + String(s).replace(/\\/g, "\\\\").replace(/'/g, "\\'") + "'";
  const luaKey = (k) => (/^[A-Za-z_][A-Za-z0-9_]*$/.test(k) ? k : "[" + luaStr(k) + "]");
  const val = (v) =>
    typeof v === "boolean" || typeof v === "number" ? String(v)
    : Array.isArray(v) ? "{" + v.map((x) => ` ${val(x)},`).join("") + " }"
    : v && typeof v === "object" ? "{" + Object.keys(v).map((k) => ` ${luaKey(k)} = ${val(v[k])},`).join("") + " }"
    : luaStr(v);

  const LOUD_WHEEL = [[255, 60, 60], [60, 120, 255], [60, 200, 60], [255, 200, 40], [200, 80, 255], [60, 220, 220], [255, 140, 40], [230, 230, 230]];
  function build(config) {
    const D = window.LAUNCHER_DATA;
    const factionIds = [1, 2, 3, 4];
    const mods = new Set();
    // ([online4] PR-87) the game's Team of a free-for-all army is its own: i + 2 (as before) when no army is on a numbered team;
    // else i + 6, since the numbered teams 1 to 4 are the game's 2 to 5, and a free-for-all army's i + 2 was one of those (the
    // first army, free for all, with an army on "Team 1": both Team 2, allies)
    const numbered = config.slots.some((s) => s.kind !== "open" && s.team > 0);
    const players = config.slots
      .filter((s) => s.kind !== "open")
      .map((s, i) => {
        // (an AI this launcher doesn't list, as an online lobby made by an older launcher may hold: the Reforged AI)
        let ai = s.kind === "ai" ? (D.ais.find((a) => a.key === s.ai) || D.ais.find((a) => a.key === "medium")) : null;
        // (0.16.5: an AI that is out, as the Reforged AI for now, data.js: the game's own AI in its place, by key and name)
        if (ai && ai.out) ai = D.ais.find((a) => a.key === ai.now) || D.ais.find((a) => a.key === "medium");
        if (ai && ai.mod) mods.add(ai.mod);
        const faction = s.faction === 0 ? factionIds[Math.floor(Math.random() * 4)] : s.faction;
        // (an online lobby's: each player by their account's id and name, the AIs the host's, as a game lobby owns
        // them; a skirmish's one player is owner 1)
        return {
          // (0.23.2, LOUD mode: config.loud is the set LOUD's own lobby gives each army: its AI is the one named "loud" and its nickname has
          // "AI: LOUD" in it, or the AI does not start; Mult, ACT and WheelColor are per-army fields LOUD's scripts read)
          AIPersonality: config.loud && s.kind === "ai" ? "loud" : ai ? ai.key : "",
          // (the colours are twenty since launcher 0.10.0, the original game's ten and ours: a number past them, as a
          // lobby made by an older launcher may hold, is brought within them)
          ArmyColor: ((Math.max(1, s.color || 1) - 1) % D.colors.length) + 1,
          PlayerColor: ((Math.max(1, s.color || 1) - 1) % D.colors.length) + 1,
          Civilian: false,
          Faction: faction,
          Human: s.kind === "human",
          OwnerID: s.kind === "human" ? (s.owner || "1") : (config.aiOwner || ""),
          PlayerName: s.kind === "human" ? (s.name || config.playerName) : (config.loud ? "AI: LOUD " + (s.spot || i + 1) : ai ? ai.name : "AI"),
          ...(config.loud ? { Mult: "1.0", ACT: 1, WheelColor: LOUD_WHEEL[i % LOUD_WHEEL.length] } : {}),
          StartSpot: s.spot,
          Team: s.team === 0 ? i + (numbered ? 6 : 2) : s.team + 1,
          Ready: true,
        };
      });
    // (launcher 0.17; requested: no two armies may share a colour, a taken one is locked out: the pages and
    // the server already keep one colour per army; this is the last guard, so that no battle starts with two. A later army
    // that repeats a colour takes the first one in the game's own order that nobody holds.)
    const order = [3, 1, 2, 4, 10, 9, 5, 8, 6, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 7].filter((c) => c <= D.colors.length);
    const used = [];
    players.forEach((p) => {
      if (used.includes(p.ArmyColor)) {
        const all = players.map((q) => q.ArmyColor);
        p.ArmyColor = p.PlayerColor = order.find((c) => !used.includes(c) && !all.includes(c)) || order.find((c) => !used.includes(c)) || p.ArmyColor;
      }
      used.push(p.ArmyColor);
    });
    // As the game's lobby launches: every option at its default (lobby-defaults.js: the original game's own lobby
    // options), then what this launcher fixes, then the player's choices.
    // (0.23.2, LOUD mode: LOUD's own lobby's defaults, not the original game's: config.loudDefaults, from loud.js)
    const options = Object.assign(
      {},
      config.loud ? config.loudDefaults || {} : window.LOBBY_DEFAULTS || {},
      {
        ScenarioFile: MapScenarios.of(config.map),  // ([B1] 0.18.5: the map list's, as the map's own files name it)
        // (observing allowed, as a game lobby sets it in every single-player game: a player who spectates may switch
        // between the armies' views and the whole map, and one defeated may watch on; false before 2026-11-29)
        AllowObservers: true,
        Timeouts: "-1",
        // (starts as the launcher sets them: the original's own default would shuffle them)
        TeamSpawn: "fixed",
      },
      config.options
    );
    // (U1, 2026-12-11: an option marked `lobbyOnly` (Observers) is the lobby's own: never in a game's options)
    D.options.forEach((o) => { if (o.lobbyOnly) delete options[o.key]; });
    // (fix-loudsetup, 2026-12-21: an option marked `needsAI` (the LOUD AI's strength and adaptive settings) goes to the game only while an
    // army has that AI; LOUD mode has its own set)
    if (!config.loud) D.options.forEach((o) => { if (o.needsAI && !players.some((p) => D.aiFits(o.needsAI, p.AIPersonality))) delete options[o.key]; });
    // (the Survival options of the build after ui-108: data.js optSent; config.build: a lobby's, else this PC's game)
    const gameNo = config.build != null ? config.build : window.Session.buildNo ? window.Session.buildNo() : 0;
    D.options.forEach((o) => { if (o.picked && !D.optSent(o, options, gameNo)) delete options[o.key]; });
    // (U3, 2026-12-11: the start positions are the launcher's, drawn before the launch when TeamSpawn says so (app.js
    // drawBattle): the game always gets "fixed", which the original's AIs read, and a revealed value as ReforgedReveal,
    // with which game ui-59 labels every army's start when the battle begins)
    if (/_reveal$/.test(String(options.TeamSpawn || ""))) options.ReforgedReveal = "on";
    options.TeamSpawn = "fixed";
    // (units that can't be built: kept as "T4,NUKET3ML,uel0201", the game takes its list: presets, and since U4 unit ids
    // (lower case) and enhancement names; none: no restriction)
    const restricted = String(options.RestrictedCategories || "").split(",").map((s) => s.trim()).filter((s) => /^[A-Za-z0-9_]{1,40}$/.test(s)).slice(0, 400);
    if (restricted.length) options.RestrictedCategories = restricted;
    else delete options.RestrictedCategories;
    // (the player's sim mods turned on, as a lobby's host puts his in GameMods: config.mods, [{uid, info}] from the
    // app's mods list; 2026-11-28)
    const modInfo = {};
    (config.mods || []).forEach((m) => { if (m && m.uid) { mods.add(m.uid); if (m.info) modInfo[m.uid] = m.info; } });
    // Spectating (no slot is the player's): he is the game's one observer, owner 1 as a player would be (the engine
    // gives him the session's first command source, which commands no army, and no focus army: the whole map).
    // An online lobby's observers are its members without a start.
    const observers = config.observers ? config.observers.map((o) => ({ PlayerName: o.name, OwnerID: o.owner, Human: true, Ready: true }))
      : players.some((p) => p.Human) ? [] : [{ PlayerName: config.playerName, OwnerID: "1", Human: true, Ready: true }];
    return { GameMods: [...mods], GameOptions: options, Observers: observers, PlayerOptions: players, modInfo };
  }

  // A launcher lobby's setup (the server's, step 6 task E) as build() takes a battle: a player's start theirs (owner:
  // their account's id), the AIs the host's, the members without a start observers. The options are the Skirmish
  // page's defaults with the host's choices over them.
  function fromLobby(lobby) {
    const D = window.LAUNCHER_DATA;
    const s = lobby.setup || {};
    const names = Object.fromEntries((lobby.members || []).map((m) => [m.id, m.name]));
    // (flow fields, 2026-12-09: an option marked `skirmishOnly`, Pathfinding, is never in an online battle: not as a
    // default, and not if a lobby's setup holds it)
    // (loudonline: an AI marked `onlineSince: n` plays in a lobby of game build ui-n or later; in an older one it is the Reforged AI Advanced)
    const build = +((/ui-(\d+)/.exec(lobby.version || "") || [0, 0])[1]);
    // (M28's seat then: that, or in Vanilla the game's Adaptive)
    const older = (key) => (window.M28.is(key) && (s.options || {}).ReforgedMode === "vanilla" ? "adaptive" : "reforged_advanced");
    // (TODO 265: a campaign mission's lobby has no game options but its own three, server/src/mission.rs; the mission brings its rules)
    const options = lobby.campaign === true ? Object.assign({ UnitCap: "500", GameSpeed: "adjustable", SC64AITakeover: "teammate" }, s.options || {})
      : Object.assign(Object.fromEntries(D.options.filter((o) => !o.skirmishOnly).map((o) => [o.key, o.def])), s.options || {});
    D.options.forEach((o) => { if (o.skirmishOnly) delete options[o.key]; });
    // (0.23.22, TODO 300) ... but for the cheats its host switched on in it, by the server's word on the lobby: the word every
    // member's launcher starts its own game by (online/src/session.rs cheats_told)
    if (lobby.cheats === true) options.CheatsEnabled = "true";
    return {
      map: s.map,
      build,
      options,
      mods: s.mods || [],
      slots: (s.slots || []).map((x) => ({
        // (loudonline: an AI this lobby's game build has not got online (AI: LOUD before ui-83): the Reforged AI Advanced)
        spot: x.spot, kind: x.kind === "player" ? "human" : x.kind === "ai" ? "ai" : "open", ai: ((D.ais.find((a) => a.key === x.ai) || {}).onlineSince || 0) > build ? older(x.ai) : x.ai, faction: x.faction, team: x.team, color: x.color,
        owner: x.kind === "player" ? String(x.user) : "", name: x.kind === "player" ? names[x.user] || "Player" : "",
      })),
      // (the AIs belong to nobody: with the host's command source they were defeated when the host left, the game's
      // rule for an abandoned army; task F)
      aiOwner: "",
      observers: (s.observers || []).map((u) => ({ name: names[u] || "Observer", owner: String(u) })),
      playerName: names[lobby.host_id] || "Host",
    };
  }

  function toLua(config) {
    const g = build(config);
    const lines = ["-- Written by the SupCom 64 launcher. The game configuration a lobby hands the engine.", "GameConfig = {"];
    lines.push("  GameMods = {");
    g.GameMods.forEach((uid) => {
      const info = g.modInfo[uid] || { uid };
      const body = Object.keys(info).sort().map((k) => `${k} = ${val(info[k])}`).join(", ");
      lines.push(`    { ${body} },`);
    });
    lines.push("  },", "  GameOptions = {");
    Object.keys(g.GameOptions).sort().forEach((k) => lines.push(`    ${k} = ${val(g.GameOptions[k])},`));
    lines.push("  },", "  Observers = {");
    g.Observers.forEach((o, k) => {
      const body = Object.keys(o).sort().map((key) => `${key} = ${val(o[key])}`).join(", ");
      lines.push(`    [${k + 1}] = { ${body} },`);
    });
    lines.push("  },", "  PlayerOptions = {");
    // Keyed by start position, as a game lobby keys them: the engine gives PlayerOptions[n] the map's n-th army
    // (sim/session.cpp). (Before 2026-11-28 they were numbered 1, 2, 3 with the open slots left out, so an open
    // slot shifted every army after it to another start.)
    g.PlayerOptions.forEach((p) => {
      const body = Object.keys(p).sort().map((k) => `${k} = ${val(p[k])}`).join(", ");
      lines.push(`    [${p.StartSpot}] = { ${body} },`);
    });
    lines.push("  },", "}");
    return lines.join("\n") + "\n";
  }

  function command(config) {
    const mode = config.fullscreen ? "--fullscreen" : "--window --size " + config.size;
    return `moho64ui.exe --init play\\init_play.lua --session <this file> ${mode}`;
  }

  // The session a launch sends: a battle's (it has players), else none.
  const forLaunch = (config) => (Array.isArray(config.slots) ? toLua(config) : "");

  return { build, toLua, forLaunch, command, fromLobby };
})();
