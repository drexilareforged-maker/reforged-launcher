// A map's own settings as controls (pg-launcher, 2026-12-21, launcher 0.23.3). Used by the Skirmish page's "Map options" box, an online lobby's
// (the host's choices, the others' read-only) and the survival playground's cards (playground.js).
// A map's settings are the ones its maker wrote (the catalog reads <map>_options.lua: src-tauri/src/mapoptions.rs): each has a `key` the
// game is handed, a label, a list of values each with a text and a `key`, and `default`, the 1-based POSITION of the value that is
// the maker's default. What a control hands the game is the chosen value's `key`, typed as the file types it: the map's script compares
// what it receives (`opt_defeat_conditions == 2`), so a number must not become text on the way. A control never shows a raw key.
//   spec    { options: [{ key, label, help, default, values: [{ text, key, help }], ru?: { label, help, values: { <key>: text } } }],
//             presets?: [{ id, label, help, values: { <option key>: <value key> }, ru?: { label, help } }] }
//   current { <option key>: <value key> }   (what the player picked; a missing or no longer valid one is the maker's default)
// The words of a map's maker are theirs (data-no-i18n); a spec may carry a Russian text of its own (`ru`), used in the Russian launcher.
window.MapOpts = (() => {
  const esc = (s) => String(s == null ? "" : s).replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);
  const ru = () => !!(window.I18N && window.I18N.lang === "ru");
  const same = (a, b) => String(a) === String(b);
  const T = (s) => (window.I18N ? window.I18N.t(s) : s);

  // The spec of a catalog entry (S.maps[i].map_options: { options, presets: { default, sets: [{ key, label, help, options }] } }), or null
  function fromCatalog(entry) {
    const mo = entry && entry.map_options;
    if (!mo || !Array.isArray(mo.options) || !mo.options.length) return null;
    const spec = { options: mo.options };
    if (mo.presets && Array.isArray(mo.presets.sets) && mo.presets.sets.length) {
      spec.presets = mo.presets.sets.map((s) => ({ id: String(s.key), label: s.label || "Preset " + s.key, help: s.help || "", values: s.options || {} }));
      spec.presetDefault = mo.presets.default != null ? String(mo.presets.default) : "";
    }
    return spec;
  }
  // The launcher's own game options (data.js: [value, text] pairs, string values) as a spec; used for the wave mode's options on the cards of our own maps
  function fromGameOptions(defs) {
    return { options: defs.map((o) => ({ key: o.key, label: o.label, help: o.help || "", ours: true,
      default: Math.max(1, o.values.findIndex(([k]) => String(k) === String(o.def)) + 1), values: o.values.map(([k, t]) => ({ text: t, key: k })) })) };
  }

  const optOf = (spec, key) => (spec.options || []).find((o) => o.key === key);
  const idxOf = (o, v) => o.values.findIndex((x) => same(x.key, v));
  const defaultOf = (o) => o.values[Math.min(Math.max(1, o.default | 0), o.values.length) - 1].key;
  // The value of one option: the picked one when it is still in the list, else the maker's default
  const valueOf = (o, current) => { const c = current && o.key in current ? current[o.key] : undefined; return c !== undefined && idxOf(o, c) >= 0 ? o.values[idxOf(o, c)].key : defaultOf(o); };
  // Every option of the spec as { key: value }: what goes to the game (the values typed as the file types them)
  function values(spec, current) {
    const out = {};
    ((spec && spec.options) || []).forEach((o) => { out[o.key] = valueOf(o, current); });
    return out;
  }
  const defaults = (spec) => values(spec, {});
  const changed = (spec, current) => (spec.options || []).filter((o) => !same(valueOf(o, current), defaultOf(o)));
  // A preset applied: the options it names set, the others the maker's defaults
  function applyPreset(spec, preset) {
    const out = defaults(spec);
    Object.keys(preset.values || {}).forEach((k) => { const o = optOf(spec, k); if (o && idxOf(o, preset.values[k]) >= 0) out[k] = o.values[idxOf(o, preset.values[k])].key; });
    return out;
  }
  const presetOn = (spec, current) => (spec.presets || []).find((p) => { const v = applyPreset(spec, p), c = values(spec, current); return Object.keys(v).every((k) => same(v[k], c[k])); });

  const words = (o, what, fallback) => (ru() && o.ru && o.ru[what] ? o.ru[what] : fallback);
  const labelOf = (o) => words(o, "label", o.label);
  // The readable text of the value picked (or the default): the maker's own, or the Russian one a spec carries
  function text(o, current) { const i = idxOf(o, valueOf(o, current)); const r = ru() && o.ru && o.ru.values ? o.ru.values[String(o.values[i].key)] : null; return r != null ? r : o.values[i].text; }

  // One option's control. `scope` names the box (data-mo): a click or a change carries it with the option's key and the value's position.
  // 4 values or fewer, all short: buttons in a row; else a menu. Ours (the launcher's own words) are translated by the page; the maker's are not.
  function control(o, current, scope, disabled) {
    // (an option with one value only: the game's lobby hands it over and offers no choice; here a row of text)
    if (o.values.length === 1) return `<div class="mo-row mo-fixed" data-mo-row="${esc(o.key)}"><span class="mo-k"><span class="lo-k"${o.ours ? "" : " data-no-i18n"}>${esc(labelOf(o))}</span></span><span class="lo-v"${o.ours ? "" : " data-no-i18n"}>${esc(text(o, current))}</span></div>`;
    const v = valueOf(o, current), at = idxOf(o, v), d = defaultOf(o), mark = !same(v, d);
    const shortAll = o.values.length <= 4 && o.values.every((x) => String(x.text).length <= 22);
    const t = (x, i) => (o.ours ? esc(x.text) : esc(ru() && o.ru && o.ru.values && o.ru.values[String(x.key)] != null ? o.ru.values[String(x.key)] : x.text));
    const wrap = o.ours ? "" : " data-no-i18n";
    const help = words(o, "help", o.help);
    const label = o.ours ? `<span class="lo-k">${esc(o.label)}</span>` : `<span class="lo-k" data-no-i18n>${esc(labelOf(o))}</span>`;
    const body = shortAll
      ? `<div class="seg mo-seg"${wrap}>${o.values.map((x, i) => `<button type="button" data-mo="${esc(scope)}" data-key="${esc(o.key)}" data-i="${i}" class="${i === at ? "on" : ""}" ${disabled ? "disabled" : ""}>${t(x, i)}</button>`).join("")}</div>`
      : `<select data-mo-sel="${esc(scope)}" data-key="${esc(o.key)}" ${disabled ? "disabled" : ""}${wrap}>${o.values.map((x, i) => `<option value="${i}" ${i === at ? "selected" : ""}>${t(x, i)}</option>`).join("")}</select>`;
    return `<div class="mo-row${mark ? " changed" : ""}" data-mo-row="${esc(o.key)}"${help ? ` title="${esc(help)}"` : ""}><span class="mo-k">${mark ? `<i class="lo-dot" aria-hidden="true"></i>` : ""}${label}</span>${body}</div>`;
  }
  // The whole box's controls: presets first (a row of buttons), then the main options, then "More settings" (kept open as `more` says)
  function controls(spec, current, scope, o = {}) {
    const main = o.main ? spec.options.filter((x) => o.main.includes(x.key)) : spec.options;
    const rest = o.main ? spec.options.filter((x) => !o.main.includes(x.key)) : [];
    const pre = spec.presets && spec.presets.length ? presetRow(spec, current, scope, o.disabled) : "";
    const more = rest.length ? `<details class="mo-more" data-mo-more="${esc(scope)}" ${o.more ? "open" : ""}><summary>${esc(T("More settings"))} <span class="faint">${rest.length}</span></summary>${rest.map((x) => control(x, current, scope, o.disabled)).join("")}</details>` : "";
    return `${pre}<div class="mo-list">${main.map((x) => control(x, current, scope, o.disabled)).join("")}</div>${more}`;
  }
  function presetRow(spec, current, scope, disabled) {
    const on = presetOn(spec, current);
    const lab = (p) => (ru() && p.ru && p.ru.label ? p.ru.label : p.label);
    return `<div class="mo-presets" role="group" aria-label="${esc(T("Presets"))}"><span class="mo-k">${esc(T("Presets"))}</span><div class="seg">${spec.presets.map((p) => `<button type="button" data-mo-preset="${esc(scope)}" data-id="${esc(p.id)}" class="${on && on.id === p.id ? "on" : ""}" ${disabled ? "disabled" : ""} ${p.help ? `title="${esc(p.help)}"` : ""} data-no-i18n>${esc(lab(p))}</button>`).join("")}</div></div>`;
  }

  // A click or a change on a control: the option and the typed value it stands for: { key, value } or null
  function picked(spec, el) {
    const o = spec && optOf(spec, el.dataset.key);
    const i = o ? parseInt(el.tagName === "SELECT" ? el.value : el.dataset.i, 10) : -1;
    return o && i >= 0 && i < o.values.length ? { key: o.key, value: o.values[i].key } : null;
  }
  return { fromCatalog, fromGameOptions, values, defaults, valueOf, changed, applyPreset, presetOn, controls, control, picked, optOf, text, labelOf, defaultOf };
})();
