// The survival playground (pg-launcher, 2026-12-21, launcher 0.23.3; Phase 1 of work/design/game-modes.md). A section of the Reforged Survival tab,
// under the Ranked and Practice cards: one card per map that plays as a survival or tower defence game, each with its picture, its maker's
// credit and licence, a short description, the map's own settings as controls (mapopts.js), a fixed army setup, Play, and Host online.
// Nothing here is ranked and nothing is sent anywhere: a game started here is a plain game of the launcher (a session file, the game).
//
// The maps come with the game from build ui-82 (data/maps, as the Crater since ui-77). A game older than that has none: the card says
// "Comes with the next game update", and offers the Map Vault's copy when the player has an account (the same maps are in the vault, which is
// also how an older game, and a lobby's guest, get them). The data (playground-data.js, window.PLAYGROUND_DATA) is made from the game builder's
// list of the built-in maps (work/pg-game/out/playground-maps.json) by work/pg-launcher/out/mkdata.py; its shape, per map:
//   id, base (the folder without .vNNNN), folder (the built-in one), scenario (its file name), scenarioFile (its whole path as the game list gives it: not always <folder>/<base>_scenario.lua), since (the first game build that has it), name,
//   kind (survival, tower, versus, objective), group (which heading), makers (the credit line), makersList (the names only, for the Russian page), licence (a short id, or "" when none is stated),
//   desc { en, ru }, hint { en, ru }? (a line of advice: very heavy late game), players [min, max], km, picture (media/playground/<base>.jpg),
//   online (true when friends can host it), setup { ally (true: the card offers an AI teammate; solo then holds the player only), solo: [slot], online: { spots, slots: [slot] }, options: { fixed game options } } with a
//   slot { kind: human | ai | open, ai?, faction?, team }, options [the map's, as the catalog reads them], presets [{ id, label, help, values, ru }],
//   main [the keys shown first], gameOptions (true: the options are the launcher's own wave mode options, data.js group Survival).
// app.js gives this file its hooks once (Playground.init); survival.js draws view() under its page; i18n.js puts ru.json's words in place of the
// English ones written here (the makers' words and the maps' own are theirs: data-no-i18n; where the data has a Russian text it is used).
window.Playground = (() => {
  const esc = (s) => String(s == null ? "" : s).replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);
  let H = null;   // hooks: { S, Api, toast, render, plainError, go, engineOf, launchKind, installed, gameBuild, buildNo, defaultColors, builtinMaps, refreshLists, hostOnline }
  const KEY = "sc64.pg.v1";
  const ru = () => !!(window.I18N && window.I18N.lang === "ru");
  const T = (s) => esc(s);   // (English written here; i18n.js translates it as the page is drawn)
  const data = () => (window.PLAYGROUND_DATA && window.PLAYGROUND_DATA.maps) || [];
  const verOf = (folder) => { const m = /\.v(\d+)$/i.exec(folder || ""); return m ? +m[1] : 0; };
  const baseOf = (folder) => String(folder || "").toLowerCase().replace(/\.v\d+$/, "");
  const say = (m) => (Array.isArray(m) ? (window.I18N ? I18N.t(m[0], m[1]) : m[0]) : window.I18N ? I18N.t(m) : m);

  // ---- what the player picked (kept on this PC): { vals: { <map id>: { <option key>: <value> } }, open: <map id>|"" } ----
  const load = () => { try { const v = JSON.parse(localStorage.getItem(KEY) || "{}"); return v && typeof v === "object" ? v : {}; } catch { return {}; } };
  const keep = () => { try { localStorage.setItem(KEY, JSON.stringify({ vals: st.vals, ally: st.ally })); } catch { /* private mode */ } };
  const st = { vals: (load().vals || {}), ally: (load().ally || {}), open: "", more: "", busy: "", installing: "", error: {}, hosting: "" };

  // ---- the maps as the lists show them (app.js builtinMaps) ----
  const specOfData = (m) => {
    if (m.gameOptions) return MapOpts.fromGameOptions(window.LAUNCHER_DATA.options.filter((o) => o.group === "Survival" && o.key !== "ReforgedSurvival" && (!o.since || H.buildNo() >= o.since)));
    const spec = { options: m.options || [] };
    if (m.presets && m.presets.length) spec.presets = m.presets;
    return spec.options.length ? spec : null;
  };
  // (the catalog's own shape, so the Skirmish list's options box reads them the same: map_options { options, presets: { default, sets } })
  const mapOptionsOf = (m) => {
    if (m.gameOptions || !(m.options || []).length) return null;
    const mo = { options: m.options };
    if ((m.presets || []).length) mo.presets = { default: null, sets: m.presets.map((p) => ({ key: p.id, label: p.label, help: p.help || "", options: p.values })) };
    return mo;
  };
  function builtins() {
    return data().map((m) => {
      const e = { folder: m.folder, name: m.name, since: m.since, players: m.players[1], size: m.km + " km", km: m.km, kind: m.kind === "objective" ? "scripted" : m.kind, listed: true, preview: m.picture,
        scenario: m.scenarioFile || `/maps/${m.folder}/${m.scenario}`, playground: m.id, description: (ru() && m.desc.ru) || m.desc.en };
      const mo = mapOptionsOf(m);
      if (mo) e.map_options = mo;
      return e;
    });
  }

  // ---- where a map is: built into the game, in the player's maps (from the vault), or not at all ----
  // The newest version wins (as the Crater: a newer one in the player's maps beats the built-in one).
  function where(m) {
    const own = (H.S.maps || []).filter((x) => baseOf(x.folder) === m.base).sort((a, b) => verOf(b.folder) - verOf(a.folder))[0] || null;
    const built = H.buildNo() >= m.since ? { folder: m.folder, builtin: true } : null;
    return built && (!own || verOf(built.folder) >= verOf(own.folder)) ? built : own;
  }
  const signedIn = () => !!(H && H.S.online && H.S.online.configured && H.S.online.user);
  const configured = () => !!(H && H.S.online && H.S.online.configured);
  // Why a card can't start a game now ("" when it can): a sentence or [pattern, vars]
  function blocked(m) {
    if (!H.installed(H.engineOf())) return "The game isn't installed yet: use the button at the bottom first.";
    if (!where(m)) return H.buildNo() < m.since ? "Comes with the next game update." : "The map isn't in your maps yet.";
    return "";
  }

  // ---- the card's settings ----
  const valsOf = (m) => st.vals[m.id] || {};
  const specs = {};
  const specOf = (m) => (m.id in specs ? specs[m.id] : (specs[m.id] = specOfData(m)));
  const optionValues = (m) => { const sp = specOf(m); return sp ? MapOpts.values(sp, valsOf(m)) : {}; };
  const setVals = (m, patch) => { st.vals[m.id] = Object.assign({}, valsOf(m), patch); keep(); };
  // the presets as the card shows them: the maker's settings first, then the project's own
  const withDefault = (sp) => (sp && sp.presets ? Object.assign({}, sp, { presets: [{ id: "maker", label: "Maker's settings", values: {}, ru: { label: "Настройки автора" } }].concat(sp.presets) }) : sp);

  // ---- the armies ----
  // The AI teammate (a card's own setting, not a game option): None (default), Easy, Medium, Hard; Hard is the game's Classic AI: Adaptive
  const ALLY_AI = { easy: "easy", medium: "medium", hard: "adaptive" };
  const ALLY = [["none", "None", "Нет"], ["easy", "Easy", "Лёгкий"], ["medium", "Medium", "Средний"], ["hard", "Hard", "Сложный"]];
  const allyOf = (m) => (ALLY.some(([k]) => k === st.ally[m.id]) ? st.ally[m.id] : "none");
  function slotsOf(m, mode) {
    const set = m.setup || {};
    const list = mode === "online" ? (set.online && set.online.slots) || set.solo || [] : set.solo || [];
    const colours = H.defaultColors || [1, 2, 3, 4, 5, 6, 7, 8];
    const fac = window.Survival ? Survival.faction() : 0;
    // (the AI teammate a card offers, alone: none by default; a map whose list says `ally` takes one on the player's team, as the player picks)
    const mate = mode === "solo" && set.ally && allyOf(m) !== "none" ? [{ kind: "ai", ai: ALLY_AI[allyOf(m)], faction: 0, team: (list[0] || {}).team || 0 }] : [];
    return list.concat(mate).map((s, i) => ({ spot: i + 1, kind: s.kind || "open", ai: s.ai || "medium", faction: s.kind === "human" ? fac : s.faction == null ? 0 : s.faction, team: s.team || 0, color: colours[i % colours.length] }));
  }
  // The game's options for a card: every Skirmish option at its default, what the project fixes for these games, the map's own fixed ones, and its settings
  function gameOptions(m) {
    const D = window.LAUNCHER_DATA;
    const o = Object.assign(Object.fromEntries(D.options.map((x) => [x.key, x.def])), window.LOBBY_DEFAULTS || {},
      { ReforgedMode: "reforged", ReforgedSurvival: "off", CheatsEnabled: "false", UnitCap: "1000" }, (m.setup || {}).options || {}, optionValues(m));
    delete o.RestrictedCategories;
    return o;
  }

  // ---- starting ----
  async function play(id) {
    const m = data().find((x) => x.id === id);
    if (!m || st.busy) return;
    const why = blocked(m);
    if (why) return H.toast(say(why), 5000);
    const at = where(m);
    const e = H.engineOf();
    const config = { map: at.folder, playerName: H.S.playerName, slots: slotsOf(m, "solo"), allowSingle: true, options: gameOptions(m), fullscreen: H.S.fullscreen, size: H.S.size, engine: H.S.engine, kind: H.launchKind(e), mods: [] };
    st.busy = id; delete st.error[id];
    H.render();
    const r = await H.Api.launch(config).catch((e2) => ({ ok: false, error: String(e2) }));
    st.busy = "";
    if (r && r.ok && !r.preview) H.toast(say("Starting the game…"), 3000);
    else if (r && r.preview) st.preview = { session: r.session, command: r.command, map: id };
    else st.error[id] = H.plainError((r && r.error) || "", "try again in a moment.");
    H.render();
  }
  async function host(id) {
    const m = data().find((x) => x.id === id);
    if (!m || st.busy || !m.online) return;
    const why = blocked(m);
    if (why) return H.toast(say(why), 5000);
    if (!signedIn()) return H.toast(say("Hosting needs a sign-in: use Multiplayer."), 4000);
    const at = where(m), set = (m.setup && m.setup.online) || {};
    st.busy = id; H.render();
    const r = await H.hostOnline({ name: m.name, map: at.folder, spots: set.spots || Math.max(2, m.players[1]), options: gameOptions(m), slots: slotsOf(m, "online").map((s) => ({ kind: s.kind, ai: s.ai, faction: s.faction, team: s.team, color: s.color })) }).catch((e2) => ({ ok: false, error: String(e2) }));
    st.busy = "";
    if (r && !r.ok) st.error[id] = H.plainError(r.error, "That didn't work.");
    H.render();
  }
  // The map from the vault (the newest approved version of its name), then the lists read again
  async function install(id) {
    const m = data().find((x) => x.id === id);
    if (!m || st.installing) return;
    st.installing = id; delete st.error[id];
    H.render();
    try {
      const v = await H.Api.vaultMaps(m.base);
      const hits = v && v.ok ? (v.maps || []).filter((x) => baseOf(x.folder) === m.base && x.status === "approved").sort((a, b) => verOf(b.folder) - verOf(a.folder)) : [];
      if (!v || !v.ok) st.error[id] = H.plainError(v && v.error, "The vault can't be reached.");
      else if (!hits.length) st.error[id] = "The vault doesn't have this map yet.";
      else {
        H.toast(say("Getting the map…"), 4000);
        const r = await H.Api.vaultMapGet(hits[0].id);
        if (!r.ok) st.error[id] = H.plainError(r.error, "Not got.");
        else { await H.refreshLists(); H.toast(say("The map is in your maps folder."), 3000); }
      }
    } catch (e) { st.error[id] = String(e); }
    st.installing = "";
    H.render();
  }

  // ---- drawing ----
  const lic = (m) => (m.licence ? `<span class="tag" data-no-i18n title="Licence">${esc(m.licence)}</span>` : `<span class="tag">No licence stated, used with credit</span>`);
  const kindName = { survival: "Survival", tower: "Tower defence", versus: "Versus", objective: "Objective" };
  const players = (m) => (m.players[1] === 1 ? ["1 player", {}] : m.players[0] === m.players[1] ? ["{#n} players", { n: m.players[1] }] : ["{#a} to {#b} players", { a: m.players[0], b: m.players[1] }]);
  const fill = (tpl, v) => esc(tpl.replace(/\{#?(\w+)\}/g, (x, k) => (v && k in v ? v[k] : x)));
  const note = (m, cls) => (m ? `<div class="rs-note ${cls || ""}" data-pg-note>${Array.isArray(m) ? fill(m[0], m[1]) : T(m)}</div>` : "");

  // (the AI teammate row: alone by default, as the maker made the map; an AI on your team changes how many armies the map counts)
  const allyRow = (m) => `<div class="rs-row pg-ally" data-pg-ally="${esc(m.id)}"><span class="lbl">${T("AI teammate")}</span><div class="seg">${ALLY.map(([k, en, rus]) => `<button type="button" data-pg="ally" data-id="${esc(m.id)}" data-v="${k}" class="${allyOf(m) === k ? "on" : ""}" data-no-i18n>${esc(ru() ? rus : en)}</button>`).join("")}</div></div>
    <p class="faint pg-ally-note">${T("Plays alone by default. Many survival maps scale their waves by the number of armies, so a teammate changes the game.")}</p>`;
  function card(m) {
    const at = where(m), why = blocked(m), open = st.open === m.id, sp = withDefault(specOf(m));
    const busy = st.busy === m.id;
    const state = at ? (at.builtin ? "builtin" : "installed") : H.buildNo() < m.since ? "old" : "missing";
    const desc = (ru() && m.desc.ru) || m.desc.en, hint = m.hint ? (ru() && m.hint.ru) || m.hint.en : "";
    const settings = sp ? `<button type="button" class="btn tiny ${open ? "primary" : "ghost"}" data-pg="toggle" data-id="${esc(m.id)}" aria-expanded="${open}">${T(open ? "Hide settings" : "Settings")}</button>` : "";
    const controls = open && sp ? `<div class="pg-settings" data-pg-settings="${esc(m.id)}">${MapOpts.controls(sp, valsOf(m), "pg:" + m.id, { main: m.main && m.main.length && m.main.length < sp.options.length ? m.main : null, more: st.more === m.id })}
        <div class="rs-row"><button type="button" class="btn tiny ghost" data-pg="reset" data-id="${esc(m.id)}">${T("Reset to the maker's settings")}</button></div></div>` : "";
    // the old-game way: the vault's copy
    let fallback = "";
    if (state === "old" || state === "missing") {
      const canGet = signedIn();
      fallback = `${note(state === "old" ? "Comes with the next game update." : "The map isn't in your maps yet.")}
        ${canGet ? `<div class="rs-row"><button type="button" class="btn" data-pg="install" data-id="${esc(m.id)}" ${st.installing ? "disabled" : ""}>${T(st.installing === m.id ? "Getting the map…" : "Get it from the vault")}</button></div>`
          : configured() ? note("Sign in to get it from the vault, or wait for the game update.") : ""}`;
    }
    const hostTitle = !m.online ? "" : !signedIn() ? "Hosting needs a sign-in: use Multiplayer." : "Opens a lobby with this map and these settings; friends join it from Multiplayer.";
    return `<article class="pg-card" data-pg-card="${esc(m.id)}" data-pg-state="${state}" data-kind="${esc(m.kind)}">
      <div class="pg-pic">${m.picture ? `<img src="${esc(m.picture)}" alt="" loading="lazy">` : `<div class="noimg"></div>`}</div>
      <div class="pg-body">
        <div class="pg-title"><h3 data-no-i18n>${esc(m.name)}</h3><span class="tag accent">${T("Unranked")}</span></div>
        <div class="pg-tags"><span class="tag">${T(kindName[m.kind] || "Survival")}</span><span class="tag">${fill(...players(m))}</span>${lic(m)}<span class="tag">${m.km} km</span></div>
        <p class="pg-credit"><span class="faint">${T("Map by")}</span> <span data-no-i18n>${esc(ru() && m.makersList && m.makersList.length ? m.makersList.join(", ") : m.makers)}</span></p>
        <p class="pg-desc" data-no-i18n>${esc(desc)}</p>
        ${hint ? `<p class="pg-hint" data-no-i18n>${esc(hint)}</p>` : ""}
        ${m.setup && m.setup.ally ? allyRow(m) : ""}
        ${state === "installed" ? `<div class="faint pg-where">${T("From your maps folder")}</div>` : ""}
        ${controls}
        <div class="rs-row pg-actions">
          <button type="button" class="btn primary" data-pg="play" data-id="${esc(m.id)}" ${why || st.busy ? "disabled" : ""}>${T(busy ? "Starting…" : "Play")}</button>
          ${m.online ? `<button type="button" class="btn" data-pg="host" data-id="${esc(m.id)}" ${why || st.busy || !signedIn() ? "disabled" : ""} title="${esc(hostTitle)}">${T("Host online")}</button>` : ""}
          ${settings}
        </div>
        ${fallback}${st.error[m.id] ? note(["Could not start it: {x}", { x: st.error[m.id] }], "bad") : ""}
      </div></article>`;
  }
  const GROUPS = [["survival", "Survival"], ["tower", "Tower defence"], ["versus", "Versus"], ["objective", "Objective"], ["reforged", "Reforged Survival maps"]];
  function view() {
    if (!H || !data().length) return "";
    const groups = GROUPS.map(([g, name]) => {
      const list = data().filter((m) => (m.group || m.kind) === g);
      return list.length ? `<div class="pg-group" data-pg-group="${g}"><h3 class="pg-group-title">${T(name)}</h3><div class="pg-grid">${list.map(card).join("")}</div></div>` : "";
    }).join("");
    const fac = window.Survival ? Survival.faction() : 0;
    const facSeg = `<div class="rs-fac"><span class="lbl">${T("Faction")}</span><div class="seg">${[[0, "Random"], [1, "UEF"], [2, "Aeon"], [3, "Cybran"], [4, "Seraphim"]].map(([n, name]) => `<button type="button" data-rs="faction" data-n="${n}" class="${fac === n ? "on" : ""}">${T(name)}</button>`).join("")}</div></div>`;
    return `<section class="pg" data-pg-page>
      <div class="pg-head"><div><h2 class="pg-h">${T("Survival Playground")}</h2><span class="tag mag">${T("Unranked")}</span></div>
        <p class="muted">${T("Survival maps by the community and by us, each with its maker's credit. Unranked.")}</p>${facSeg}</div>
      ${groups}</section>`;
  }

  // ---- clicks ----
  function scopeOf(el) { const s = el.dataset.mo || el.dataset.moSel || el.dataset.moPreset || el.dataset.moReset || ""; return s.startsWith("pg:") ? s.slice(3) : ""; }
  function onClick(e) {
    const t = e.target.closest ? e.target.closest("button[data-pg], button[data-mo], button[data-mo-preset], button[data-mo-reset]") : null;
    if (!t || !H) return false;
    const id = scopeOf(t) || t.dataset.id;
    const m = data().find((x) => x.id === id);
    if (t.dataset.pg === "play") play(id);
    else if (t.dataset.pg === "host") host(id);
    else if (t.dataset.pg === "install") install(id);
    else if (t.dataset.pg === "ally") { st.ally[id] = t.dataset.v; keep(); H.render(); }
    else if (t.dataset.pg === "toggle") { st.open = st.open === id ? "" : id; H.render(); }
    else if (t.dataset.pg === "reset" && m) { st.vals[id] = {}; keep(); H.render(); }
    else if (scopeOf(t) && m) {
      const sp = withDefault(specOf(m));
      let patch = null;
      if (t.dataset.moPreset !== undefined) { const p = sp.presets.find((x) => x.id === t.dataset.id); if (p) patch = MapOpts.applyPreset(sp, p); }
      else { const pk = MapOpts.picked(sp, t); if (pk) patch = { [pk.key]: pk.value }; }
      if (patch) { setVals(m, patch); H.render(); }
    } else return false;
    return true;
  }
  function onChange(e) {
    const t = e.target;
    if (!t || !t.dataset || !t.dataset.moSel || !t.dataset.moSel.startsWith("pg:") || !H) return;
    const m = data().find((x) => x.id === t.dataset.moSel.slice(3));
    const pk = m && MapOpts.picked(withDefault(specOf(m)), t);
    if (pk) { setVals(m, { [pk.key]: pk.value }); H.render(); e.stopPropagation(); }
  }
  function init(hooks) {
    H = hooks;
    document.addEventListener("click", (e) => { if (onClick(e)) e.stopPropagation(); }, true);
    document.addEventListener("change", onChange, true);
    document.addEventListener("toggle", (e) => { const d = e.target; if (d && d.dataset && d.dataset.moMore && d.dataset.moMore.startsWith("pg:")) st.more = d.open ? d.dataset.moMore.slice(3) : ""; }, true);
  }
  return { init, view, builtins, data, state: st, where, blocked, gameOptions, slotsOf, optionValues, play, host, install };
})();
