// Update notices for what the player got from the vault (launcher 0.22.3, vault5): maps and mods installed from the vault
// that have a newer version there. The program side is src-tauri/src/vaultupdates.rs (vault_updates, vault_update_apply);
// this file asks it when the launcher starts, when a vault page opens and every half hour, keeps the answer, draws the notice
// ("2 maps/mods have updates" with Update and Update all), the badge numbers of the side bar, and puts an update in place one
// item at a time. app.js gives it its hooks once (VaultUpd.init). Items the player put in by hand are never in the list.
window.VaultUpd = (() => {
  const esc = (s) => String(s == null ? "" : s).replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);
  let H = null;   // { S, Api, toast, render, plainError, refreshLists }
  const st = {
    items: [],           // [{ kind: map|mod|vaultmod, id, name, folder, installed, from, to, bytes }]
    maps: {},            // the maps the vault gave this PC: { folder: { id, ver } }
    modRec: {},          // the mods the vault gave this PC: { folder: { uid, version } } ("reforged:<folder>": in our own mods folder, TODO 245)
    checked: 0, error: "", busy: false,
    run: null,           // { text, done, total } while an update is being put in place
    said: "", saidBad: false, saidAt: 0,
    errors: {},          // why an update did not go, by item key: kept on its row until it is tried again
    asked: false,
    shared: { mods: [], maps: [] },   // (TODO 273) the folders of the shared ones that an earlier launcher put there, still as they came
  };

  // The words this file writes in English: ru.json must have each. PATTERNS: the ones with a number or a name in them.
  const WORDS = [
    "1 map has an update", "1 mod has an update", "Update", "Update all", "Map", "Mod", "Everything was updated.",
    "Open the Map Vault or Mod Vault.", "Map Vault: 1 update", "Mod Vault: 1 update",
    "A map or mod you got from the vault has a newer version. An update replaces the old one: it is downloaded and checked first, and your old copy stays if anything goes wrong.",
  ];
  const PATTERNS = [
    "{#n} maps have updates", "{#n} mods have updates", "{#n} maps/mods have updates", "Map Vault: {#n} updates", "Mod Vault: {#n} updates",
    "Updating {x} ({#n} of {#m})…", "{a} updated ({b} to {c}).", "{#n} updated, {#m} did not.",
  ];

  const signedIn = () => !!(H && H.S.online && H.S.online.configured && H.S.online.user);
  const kindName = (it) => (it.kind === "map" ? "map" : "mod");
  const key = (it) => it.kind + ":" + it.id + ":" + it.installed;
  const counts = () => ({ maps: st.items.filter((i) => i.kind === "map").length, mods: st.items.filter((i) => i.kind !== "map").length });
  const count = () => st.items.length;

  function words() {
    const c = counts(), n = count();
    if (!n) return "";
    if (n === 1) return c.maps ? "1 map has an update" : "1 mod has an update";
    return c.maps && !c.mods ? `${n} maps have updates` : c.mods && !c.maps ? `${n} mods have updates` : `${n} maps/mods have updates`;
  }

  // The badge numbers on the side bar's two vault entries
  function badges() {
    if (!H || !H.setCount) return;
    const c = counts();
    H.setCount("maps", c.maps, c.maps === 1 ? "1 update" : `${c.maps} updates`);
    H.setCount("mods", c.mods, c.mods === 1 ? "1 update" : `${c.mods} updates`);
  }

  // Ask the program what has a newer version. `quiet`: no toast. Never throws; a failed check keeps the list it had.
  async function check(quiet) {
    askShared();
    if (!H || !H.Api.vaultUpdates || !signedIn() || st.busy) return;
    if (st.checking) return st.checking;
    st.checking = (async () => {
      try {
        const r = await H.Api.vaultUpdates();
        if (!r || !r.ok) { st.error = (r && r.error) || "No answer."; return; }
        const before = count();
        st.items = r.items || [];
        st.error = "";
        st.checked = Date.now();
        if (H.Api.vaultMapRecord) { const m = await H.Api.vaultMapRecord(); if (m && m.ok) { st.maps = m.maps || {}; st.modRec = m.mods || {}; } }
        badges();
        // (new whole-map pictures came: the maps lists are read again, the catalog having been made again with them)
        if (r.pictures > 0) { try { await H.refreshLists(); } catch { /* kept as it was */ } }
        // (told once when a check finds more than before, on any page)
        if (!quiet && count() > before && count() > 0) H.toast(words() + ". Open the Map Vault or Mod Vault.", 7000);
        if (H.S.view === "maps" || H.S.view === "mods") H.render();
      } catch (e) {
        st.error = String(e);
      } finally {
        st.checking = null;
      }
    })();
    return st.checking;
  }

  // (TODO 273) Asked when the lists of installed mods or maps are looked at; the page is drawn again when the answer is another one
  async function askShared() {
    if (!H || !H.Api.sharedRemovable) return;
    const r = await H.Api.sharedRemovable().catch(() => null);
    if (!r || !Array.isArray(r.mods) || !Array.isArray(r.maps) || JSON.stringify(r) === JSON.stringify(st.shared)) return;
    st.shared = r;
    if (H.S.view === "maps" || H.S.view === "mods") H.render();
  }
  // Has the shared folder's copy of this folder a Remove button?
  const sharedRemovable = (kind, folder) => (st.shared[kind] || []).includes(baseName(folder));

  // The update (if any) that this vault item is the newer version of: for its card's button
  const updateFor = (kind, id) => st.items.find((i) => i.kind === kind && i.id === id) || null;
  // A vault map of this name's family that is installed from the vault in another folder (so another version would be a second copy)
  // (TODO 253: the record's key of a map: "reforged:" before one in our own maps folder; the page's map m says which with m.ours)
  const bareKey = (f) => String(f).replace(/^reforged:/, "");
  const mapKey = (m) => (m.ours ? "reforged:" : "") + m.folder;
  function installedFamily(folder) {
    const base = (f) => bareKey(f).toLowerCase().replace(/\.v\d{1,6}$/, "");
    return Object.keys(st.maps || {}).find((f) => bareKey(f).toLowerCase() !== String(folder).toLowerCase() && base(f) === base(folder)) || "";
  }
  const isVaultMap = (folder) => !!(st.maps && Object.keys(st.maps).some((f) => f.toLowerCase() === String(folder).toLowerCase()));
  const baseName = (p) => String(p || "").split(/[\\/]/).filter(Boolean).pop() || "";
  const modKey = (m) => ((m.ours ? "reforged:" : "") + baseName(m.folder)).toLowerCase();
  const isVaultMod = (m) => !!(m && Object.keys(st.modRec || {}).some((f) => f.toLowerCase() === modKey(m)));
  const updateOfMod = (m) => st.items.find((i) => i.kind !== "map" && modKey(m) === String(i.installed).toLowerCase()) || null;
  const updateOfInstalled = (kind, folder) => st.items.find((i) => (kind === "map" ? i.kind === "map" : i.kind !== "map") && String(i.installed).toLowerCase() === String(folder).toLowerCase()) || null;

  async function sleep(ms) { return new Promise((r) => setTimeout(r, ms)); }
  // One update put in place: the program fetches, checks and swaps; the signed mod vault's goes through its own job
  async function applyOne(it) {
    if (it.kind === "vaultmod") {
      const r = await H.startVaultMod(it.folder);   // (app.js: the signed vault's own download job, watched there)
      if (!r || !r.ok) return { ok: false, error: (r && r.error) || "It didn't start." };
      for (let i = 0; i < 24000; i++) {
        await sleep(400);
        const j = H.S.modJob;
        if (j && j.folder === it.folder) {
          if (st.run) { st.run.done = j.done || 0; st.run.total = j.total || 0; }
          if (!j.running) return j.phase === "done" ? { ok: true } : { ok: false, error: j.error || "Stopped." };
        }
      }
      return { ok: false, error: "It took too long." };
    }
    return H.Api.vaultUpdateApply(it.kind, it.id, it.installed);
  }

  // `list`: the items to put in place one after the other; the lists and the notices are made again after each
  async function apply(list) {
    if (!H || st.busy || !list.length) return;
    st.busy = true;
    st.said = ""; st.saidBad = false; st.saidAt = 0;
    let ok = 0;
    const bad = [];
    for (let i = 0; i < list.length; i++) {
      const it = list[i];
      st.run = { text: `Updating ${it.name} (${i + 1} of ${list.length})…`, done: 0, total: 0 };
      H.render();
      let r;
      try { r = await applyOne(it); } catch (e) { r = { ok: false, error: String(e) }; }
      if (r && r.ok) { ok++; delete st.errors[key(it)]; }
      else { const why = H.plainError((r && r.error) || "", "It didn't work."); st.errors[key(it)] = why; bad.push(it.name); }
      // (the page's lists made again: the maps catalog, the mods)
      try { await H.refreshLists(); } catch { /* the page keeps what it had */ }
    }
    st.run = null;
    st.busy = false;
    if (bad.length) { st.said = `${ok} updated, ${bad.length} did not.`; st.saidBad = true; }   // (the why is on each row)
    else st.said = list.length === 1 ? `${list[0].name} updated (${list[0].from} to ${list[0].to}).` : "Everything was updated.";
    st.saidAt = Date.now();
    H.toast(st.said, bad.length ? 9000 : 4500);
    st.busy = false;
    await check(true);
    H.render();
  }
  const applyKey = (k) => apply(st.items.filter((i) => key(i) === k));
  const applyAll = () => apply(st.items.slice());

  // The notice, at the top of both vault pages
  function barHtml() {
    if (!signedIn() && !count()) return "";
    const said = st.said && Date.now() - st.saidAt < 120000 ? `<div class="vupd-said ${st.saidBad ? "bad" : ""}" role="status">${esc(st.said)}</div>` : "";
    if (st.run) {
      return `<div class="panel vupd" role="status"><div class="panel-body"><b>${esc(st.run.text)}</b>${st.run.total ? ` <span class="faint">${Math.round((100 * st.run.done) / st.run.total)}%</span>` : ""}</div></div>`;
    }
    if (!count()) return said ? `<div class="panel vupd"><div class="panel-body">${said}</div></div>` : "";
    const rows = st.items.map((i) => `<div class="vupd-row"><span><b data-no-i18n>${esc(i.name)}</b> <span class="faint" data-no-i18n>${esc(i.from)} → ${esc(i.to)}</span> <span class="tag">${kindName(i) === "map" ? "Map" : "Mod"}</span></span>
        <button type="button" class="btn primary tiny" data-vupd="${esc(key(i))}">Update</button></div>${st.errors[key(i)] ? `<div class="vupd-err">${esc(st.errors[key(i)])}</div>` : ""}`).join("");
    return `<div class="panel vupd" id="vupdBar" role="status"><div class="panel-body">
      <div class="row" style="gap:12px; flex-wrap:wrap; align-items:center"><b class="vupd-line">${words()}</b>
        <button type="button" class="btn primary" data-vupd="all">${count() === 1 ? "Update" : "Update all"}</button></div>
      <p class="faint" style="font-size:12.5px; margin:6px 0 0">A map or mod you got from the vault has a newer version. An update replaces the old one: it is downloaded and checked first, and your old copy stays if anything goes wrong.</p>
      <div class="vupd-rows">${rows}</div>${said}</div></div>`;
  }

  function onClick(e) {
    const t = e.target.closest && e.target.closest("[data-vupd]");
    if (!t || !H) return false;
    e.preventDefault();
    if (t.dataset.vupd === "all") applyAll(); else applyKey(t.dataset.vupd);
    return true;
  }
  function init(hooks) {
    H = hooks;
    document.addEventListener("click", (e) => { if (onClick(e)) e.stopPropagation(); }, true);
  }
  return { init, WORDS, PATTERNS, check, askShared, sharedRemovable, count, counts, items: () => st.items, words, barHtml, badges, updateFor, installedFamily, mapKey, isVaultMap, isVaultMod, updateOfInstalled, updateOfMod, keyOf: key, apply, applyAll, state: st };
})();
