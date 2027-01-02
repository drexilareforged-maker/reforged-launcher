// [unitdb] (2026-12-27, launcher 0.23.13; TODO 89) Library > Units: every unit a player can build with its current numbers, Reforged's and
// Vanilla's side by side. The numbers are the player's own game's, asked for once per game version (src-tauri/src/unitdb.rs); this file
// draws, searches, sorts and compares them.
window.UnitDb = (() => {
  let H = {};
  const st = { phase: "new", data: null, error: "", mode: "reforged", q: "", faction: "", tech: "", kind: "", sort: "tech", down: false, open: "" };
  const esc = (s) => String(s == null ? "" : s).replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);

  // the numbers of a unit: [field, label, how it is written]
  const VALUES = [
    ["hp", "Health"], ["regen", "Health a second"], ["shield", "Shield"], ["shieldRegen", "Shield a second"], ["shieldSize", "Shield size"],
    ["mass", "Mass cost"], ["energy", "Energy cost"], ["time", "Build time"], ["rate", "Build power"],
    ["makesMass", "Makes mass a second"], ["makesEnergy", "Makes energy a second"], ["usesMass", "Uses mass a second"], ["usesEnergy", "Uses energy a second"],
    ["storesMass", "Stores mass"], ["storesEnergy", "Stores energy"], ["dps", "Damage a second"], ["range", "Range"], ["speed", "Speed"], ["fuel", "Fuel, seconds"],
    ["vision", "Vision"], ["waterVision", "Vision under water"], ["radar", "Radar"], ["sonar", "Sonar"], ["omni", "Omni"],
  ];
  const FACTIONS = [["", "All"], ["uef", "UEF"], ["aeon", "Aeon"], ["cybran", "Cybran"], ["seraphim", "Seraphim"]];
  const TECHS = [["", "All"], ["1", "T1"], ["2", "T2"], ["3", "T3"], ["4", "Experimental"]];
  const KINDS = [["", "All"], ["land", "Land"], ["air", "Air"], ["naval", "Naval"], ["base", "Buildings"]];
  const COLS = [["name", "Unit"], ["tech", "Tier"], ["hp", "Health"], ["dps", "Damage a second"], ["range", "Range"], ["speed", "Speed"], ["mass", "Mass cost"], ["energy", "Energy cost"], ["time", "Build time"]];
  const WORDS = [
    "Units", "Every unit you can build, with the numbers of the game version you have. They come from your own game.", "Reading the units from your game...", "The first time after a game update this takes a few seconds.",
    "The units could not be read.", "Try again", "Search a unit", "No unit matches", "Only in Reforged", "Weapons", "Abilities", "Upgrade of", "Upgrades to", "Close",
    "Changed values are marked.", "Commander", ...new Set([...VALUES.map((v) => v[1]), ...FACTIONS.map((v) => v[1]), ...TECHS.map((v) => v[1]), ...KINDS.map((v) => v[1]), ...COLS.map((v) => v[1])]),
  ];
  const PATTERNS = ["{#n} units"];

  const num = (x) => (x == null ? "–" : Number(x).toLocaleString("en-US", { maximumFractionDigits: 2 }).replace(/,/g, " "));
  const title = (u) => u.name || u.desc || u.id;
  const faction = (u) => (FACTIONS.find((f) => f[0] && f[0] === u.faction) || ["", ""])[1];
  const tier = (u) => (u.tech === 4 ? "Exp" : u.tech ? `T${u.tech}` : "");
  const list = (mode) => (st.data && st.data[mode]) || [];
  const byId = (mode, id) => list(mode).find((u) => u.id === id) || null;

  const fold = (s) => String(s || "").toLowerCase().replace(/\s+/g, " ").trim();
  // the units shown: every word of the search in the name, the description or the id, and the three choices; sorted
  function shown(units, f) {
    const words = fold(f.q).split(" ").filter(Boolean);
    const out = units.filter((u) => (!f.faction || u.faction === f.faction) && (!f.tech || String(u.tech) === f.tech) && (!f.kind || u.kind === f.kind)
      && words.every((w) => fold(`${u.name || ""} ${u.desc || ""} ${u.id} ${u.faction} ${tier(u)}`).includes(w)));
    const text = (u) => fold(title(u));
    const order = { land: 0, air: 1, naval: 2, base: 3 };
    out.sort((a, b) => {
      if (f.sort === "name") return (f.down ? -1 : 1) * text(a).localeCompare(text(b));
      if (f.sort === "tech") return (f.down ? -1 : 1) * (a.tech - b.tech) || order[a.kind] - order[b.kind] || (a.faction || "").localeCompare(b.faction || "") || text(a).localeCompare(text(b));
      const x = a[f.sort], y = b[f.sort];
      if (x == null || y == null) return x == null && y == null ? text(a).localeCompare(text(b)) : x == null ? 1 : -1;  // (none: always last)
      return (f.down ? y - x : x - y) || text(a).localeCompare(text(b));
    });
    return out;
  }

  // both games' numbers of a unit: [label, Reforged's, Vanilla's, differs]
  function compare(r, v) {
    return VALUES.filter(([k]) => (r && r[k] != null) || (v && v[k] != null)).map(([k, label]) => {
      const a = r ? r[k] : null, b = v ? v[k] : null;
      return [label, a == null ? null : a, b == null ? null : b, !!r && !!v && (a == null ? null : a) !== (b == null ? null : b)];
    });
  }

  const seg = (id, choices, now) => `<div class="seg" role="group">${choices.map(([k, n]) => `<button type="button" data-ud="${id}" data-v="${k}" class="${now === k ? "on" : ""}" aria-pressed="${now === k}">${esc(n)}</button>`).join("")}</div>`;
  // (the unit's portrait, and beside it its symbol on the map in its faction's colour: symbols.js; a mod's unit has none)
  const icon = (u) => (u.icon ? Portraits.html(u.icon, u.faction) : `<i></i>`) + (Symbols.unit(u.id, u.faction) || `<i class="sym"></i>`);

  function card() {
    const r = byId("reforged", st.open), v = byId("vanilla", st.open);
    const u = (st.mode === "vanilla" ? v : r) || r || v;
    if (!u) return "";
    const link = (x) => `<button type="button" class="link" data-ud="open" data-v="${esc(x.id)}" data-no-i18n>${esc(title(x))}</button>`;
    const from = u.from ? byId(st.mode, u.from) : null;
    const to = list(st.mode).filter((x) => x.from === u.id);
    const rows = compare(r, v);
    const weapons = (u.lines || []).filter((l) => l !== "Weapons:").map((l) => (/^ {4}/.test(l) ? `<div class="ud-wd">${esc(l.trim())}</div>` : `<div class="ud-wh">${esc(l)}</div>`)).join("");
    return `<aside class="panel ud-card" id="udCard"><div class="panel-head"><span class="ud-name">${icon(u)}<span data-no-i18n><b>${esc(title(u))}</b><br><span class="faint">${esc([faction(u), tier(u), u.name ? u.desc : "", u.id].filter(Boolean).join(" · "))}</span></span></span>
        <button type="button" class="btn tiny ghost" data-ud="open" data-v="">Close</button></div><div class="panel-body">
      ${r && !v ? `<p class="tag accent">Only in Reforged</p>` : ""}
      <table class="ud-cmp"><thead><tr><th></th><th data-no-i18n>Reforged</th>${v ? `<th data-no-i18n>Vanilla</th>` : ""}</tr></thead><tbody>${rows.map(([l, a, b, d]) => `<tr class="${d ? "diff" : ""}"><td>${esc(l)}</td><td>${num(a)}</td>${v ? `<td>${num(b)}</td>` : ""}</tr>`).join("")}</tbody></table>
      ${rows.some((x) => x[3]) ? `<p class="faint ud-small">Changed values are marked.</p>` : ""}
      ${from ? `<p class="ud-small"><span class="faint">Upgrade of</span> ${link(from)}</p>` : ""}${to.length ? `<p class="ud-small"><span class="faint">Upgrades to</span> ${to.map(link).join(", ")}</p>` : ""}
      ${(u.abilities || []).length ? `<h4>Abilities</h4><p class="ud-small" data-no-i18n>${esc(u.abilities.join(", "))}</p>` : ""}
      ${weapons ? `<h4>Weapons</h4><div class="ud-weapons" data-no-i18n>${weapons}</div>` : ""}</div></aside>`;
  }

  function view() {
    const head = H.pageHead("Units", "", st.data ? seg("mode", [["reforged", "Reforged"], ["vanilla", "Vanilla"]], st.mode) : "");
    const lead = `<p class="faint hk-lead">Every unit you can build, with the numbers of the game version you have. They come from your own game.</p>`;
    if (st.phase === "error") return `${head}${lead}<p class="ki-err">The units could not be read.</p><p class="faint ud-small" data-no-i18n>${esc(st.error)}</p><div class="ki-actions"><button type="button" class="btn" data-ud="again">Try again</button></div>`;
    if (!st.data) return `${head}${lead}<div class="list-state" data-liststate="loading" role="status"><span class="mp-spin" aria-hidden="true"></span>Reading the units from your game...</div><p class="faint">The first time after a game update this takes a few seconds.</p>`;
    const rows = shown(list(st.mode), st);
    const cols = st.open ? COLS.filter(([k]) => ["name", "tech", "hp", "dps", "mass"].includes(k)) : COLS;  // (beside a card: the ones that fit)
    const arrow = (k) => (st.sort === k ? (st.down ? " ▾" : " ▴") : "");
    return `${head}${lead}<div class="ud-bar"><input type="search" id="udSearch" placeholder="Search a unit" value="${esc(st.q)}" autocomplete="off" spellcheck="false">
        ${seg("faction", FACTIONS, st.faction)}${seg("tech", TECHS, st.tech)}${seg("kind", KINDS, st.kind)}<span class="faint ud-small">${rows.length} units</span></div>
      <div class="ud-body${st.open ? " open" : ""}"><div class="ud-list" id="udList">${rows.length ? `<table class="ud-table"><thead><tr>${cols.map(([k, n]) => `<th${k === "name" ? "" : ` class="n"`}><button type="button" data-ud="sort" data-v="${k}">${esc(n)}</button>${arrow(k)}</th>`).join("")}</tr></thead><tbody>${rows.map((u) =>
        `<tr data-ud="open" data-v="${esc(u.id)}" class="${u.id === st.open ? "sel" : ""}" tabindex="0"><td class="ud-u" data-no-i18n>${icon(u)}<span><b>${esc(title(u))}</b><br><span class="faint">${esc([faction(u), u.name ? u.desc : ""].filter(Boolean).join(" · "))}</span></span></td><td class="n" data-no-i18n>${esc(tier(u))}</td>${cols.slice(2).map(([k]) => `<td class="n" data-no-i18n>${num(u[k])}</td>`).join("")}</tr>`).join("")}</tbody></table>`
        : `<p class="faint">No unit matches</p>`}</div>${st.open ? card() : ""}</div>`;
  }

  async function enter() {
    if (st.phase === "busy" || (st.data && st.build === H.build())) return;
    Object.assign(st, { phase: "busy", error: "", data: null });
    H.render();
    const build = H.build();
    const r = await H.Api.unitTable(H.engine()).catch((e) => ({ ok: false, error: String(e) }));  // (else "Reading the units…" for ever)
    if (r && r.ok) Object.assign(st, { phase: "ready", data: { reforged: r.reforged || [], vanilla: r.vanilla || [] }, build });
    else Object.assign(st, { phase: "error", error: (r && r.error) || "" });
    if (H.S.view === "units") H.render();
  }

  function act(what, v) {
    if (what === "again") { st.data = null; return enter(); }
    if (what === "sort") { if (st.sort === v) st.down = !st.down; else { st.sort = v; st.down = !["name", "tech"].includes(v); } } else if (what === "open") st.open = st.open === v ? "" : v;
    else if (["mode", "faction", "tech", "kind"].includes(what)) { st[what] = v; if (what === "mode" && st.open && !byId(v, st.open)) st.open = ""; }
    H.render();
    return null;
  }

  function init(h) {
    H = h;
    document.addEventListener("click", (e) => { const b = e.target.closest && e.target.closest("[data-ud]"); if (b) act(b.dataset.ud, b.dataset.v); });
    document.addEventListener("keydown", (e) => { const b = e.target; if (e.key === "Enter" && b.tagName === "TR" && b.dataset.ud) act(b.dataset.ud, b.dataset.v); });
    document.addEventListener("input", (e) => { if (e.target.id === "udSearch") { st.q = e.target.value; H.render(); } });
  }
  return { init, view, enter, state: st, shown, compare, WORDS, PATTERNS };
})();
