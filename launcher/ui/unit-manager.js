// The Unit Manager's own rules (U4, launcher 0.19, 2026-12-11; the clean-room notes' F-ui-137), apart from the page so
// that they can be checked without one (work\bugs1\checks\tests\unit_manager_u4.js). A game's unit restrictions are one
// option, RestrictedCategories: names joined by commas, "T4,NUKET3ML,uel0201". A name is one of the 93 presets
// (data.js restrictionGroups, the game's /moho64ui/reforged/restrictions.lua), a unit's id (the per-unit grid, lower
// case) or an enhancement's name. A Vanilla game reads only the 16 presets it always had (data.js restrictions): the
// others stay in the list and count again when the game is Reforged.
// window.UnitMgr = { keys, join, label, stats, vanilla, grid, KINDS }
(() => {
  const NAME = /^[A-Za-z0-9_]{1,40}$/;
  const MAX = 400;  // (the server's limit: setup.rs MAX_RESTRICTIONS)
  const D = () => window.LAUNCHER_DATA || {};

  // the names of an option's value, each once, in their order (a name that is no name is left out)
  function keys(value) {
    const seen = new Set();
    return String(value || "").split(",").map((s) => s.trim()).filter((s) => NAME.test(s) && !seen.has(s) && seen.add(s)).slice(0, MAX);
  }

  const presetOrder = () => {
    const o = new Map();
    (D().restrictionGroups || []).forEach(([, list]) => list.forEach(([k]) => o.set(k, o.size)));
    (D().restrictions || []).forEach(([k]) => { if (!o.has(k)) o.set(k, o.size); });
    return o;
  };

  // the option's value of a set of names: the presets in the Unit Manager's order, then the units by id, then the
  // others as they came; "" for none
  function join(names) {
    const order = presetOrder();
    const list = keys([...names].join(","));
    const presets = list.filter((k) => order.has(k)).sort((a, b) => order.get(a) - order.get(b));
    const units = list.filter((k) => !order.has(k) && /^[a-z0-9_]+$/.test(k)).sort();
    const other = list.filter((k) => !order.has(k) && !/^[a-z0-9_]+$/.test(k));
    return [...presets, ...units, ...other].join(",");
  }

  // a name in words: a preset's label, a unit's name (its id when the units are not known yet), else the name itself
  function label(k, units) {
    for (const [, list] of D().restrictionGroups || []) { const p = list.find(([x]) => x === k); if (p) return p[1]; }
    const old = (D().restrictions || []).find(([x]) => x === k);
    if (old) return old[1];
    const u = (units || []).find((x) => x.id === k);
    if (u) return u.name ? `${u.name} (${u.id})` : u.id;
    const r = (D().reforgedUnits || []).find(([x]) => x === k);
    return r ? r[1] : k;
  }

  // how many presets, units and other names a list holds
  function stats(names) {
    const order = presetOrder();
    const list = keys([...names].join(","));
    const presets = list.filter((k) => order.has(k)).length;
    const units = list.filter((k) => !order.has(k) && /^[a-z0-9_]+$/.test(k)).length;
    return { presets, units, other: list.length - presets - units, total: list.length };
  }

  // the names a Vanilla game reads (its 16 presets), and the others
  function vanilla(names) {
    const old = new Set((D().restrictions || []).map(([k]) => k));
    const list = keys([...names].join(","));
    return { read: list.filter((k) => old.has(k)), left: list.filter((k) => !old.has(k)) };
  }

  // the grid: one column per faction (UEF, Aeon, Cybran, Seraphim, then Other when a mod brings one), each in kinds
  // (land, air, navy, structures), each kind by tech level and id; Reforged's own units added to their faction
  const KINDS = [["land", "Land"], ["air", "Air"], ["naval", "Navy"], ["base", "Structures"]];
  const FACTIONS = [["uef", "UEF"], ["aeon", "Aeon"], ["cybran", "Cybran"], ["seraphim", "Seraphim"], ["other", "Other"]];
  function grid(units, iconOf) {
    const all = (units || []).slice();
    const ids = new Set(all.map((u) => u.id));
    for (const [id, name, faction, tech, kind, like] of D().reforgedUnits || []) {
      if (ids.has(id)) continue;
      all.push({ id, name, desc: "", faction, tech, kind, icon: iconOf ? iconOf(like) : "", reforged: true });
    }
    return FACTIONS.map(([f, title]) => ({
      faction: f, title,
      kinds: KINDS.map(([k, kt]) => ({
        kind: k, title: kt,
        units: all.filter((u) => (FACTIONS.some(([x]) => x === u.faction) ? u.faction : "other") === f && u.kind === k)
          .sort((a, b) => (a.tech || 0) - (b.tech || 0) || (a.id < b.id ? -1 : a.id > b.id ? 1 : 0)),
      })).filter((k) => k.units.length),
    })).filter((c) => c.kinds.length);
  }

  window.UnitMgr = { keys, join, label, stats, vanilla, grid, KINDS, MAX };
})();
