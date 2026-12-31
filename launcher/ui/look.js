// How the launcher looks on this PC (TODO 301, a player's wish, 2026-12-30): its colour theme and its size. Loaded in the page's head,
// so the first picture has the theme already. Kept in this PC's launcher storage (sc64.theme, sc64.zoom).
//   The theme: data-theme on <html>; styles.css has each theme's values for the look's colour variables. None: the look as it always was.
//   The size: the web view's own zoom (as a browser's Ctrl and +), so the page's rules for narrow windows count and everything stays sharp.
//   Automatic is a zoom of 1: the page then follows Windows' own scale and nothing else, as before. A size the window has no room for is
//   not used: the biggest one that fits is, and the chosen one comes when the window grows. Ctrl+0 goes back to Automatic.
window.Look = (() => {
  const THEMES = [["reforged", "Reforged"], ["uef", "UEF"], ["aeon", "Aeon"], ["cybran", "Cybran"], ["seraphim", "Seraphim"]];
  const SIZES = [0.8, 0.9, 1, 1.1, 1.25, 1.5];
  // (the smallest page, in its own pixels, on which every page and window was looked at and works; pages scroll. The window itself is never
  // smaller than 1100 x 700, so every size fits there: this is for a small screen with a big Windows scale)
  const NEED = [680, 420];
  const get = (k, d) => { try { const v = localStorage.getItem("sc64." + k); return v === null ? d : JSON.parse(v); } catch { return d; } };
  const set = (k, v) => { try { localStorage.setItem("sc64." + k, JSON.stringify(v)); } catch { /* private mode */ } };

  // ---- the theme ----
  let theme = "reforged";
  function setTheme(id, keep) {
    theme = THEMES.some(([k]) => k === id) ? id : "reforged";
    if (theme === "reforged") document.documentElement.removeAttribute("data-theme");
    else document.documentElement.setAttribute("data-theme", theme);
    if (keep !== false) set("theme", theme);
  }
  setTheme(get("theme", "reforged"), false);

  // ---- the size ----
  const view = () => { const w = window.__TAURI__ && window.__TAURI__.webview; const v = w && w.getCurrentWebview ? w.getCurrentWebview() : null; return v && v.setZoom ? v : null; };
  const valid = (z) => (SIZES.includes(z) ? z : "auto");
  let chosen = valid(get("zoom", "auto")), now = 1, timer = 0, busy = false, failed = false;
  // (the window in the page's pixels at 100 %. The few pixels of play for the size in use: rounding never makes two sizes take turns)
  const fits = (z) => z <= 1 || [innerWidth, innerHeight].every((n, i) => (n * now) / z >= NEED[i] - (z === now ? 4 : 0));
  function wanted() {
    if (chosen === "auto") return 1;
    return SIZES.filter((z) => z <= chosen && fits(z)).pop() || 1;
  }
  async function apply() {
    const v = view(), z = wanted();
    if (!v || busy || z === now) return;
    busy = true;
    try { await v.setZoom(z); now = z; failed = false; } catch { failed = true; }
    busy = false;
    tell();
    if (!failed) later();  // (the window may have changed meanwhile)
  }
  const tell = () => window.dispatchEvent(new CustomEvent("sc64:look"));
  function later() { clearTimeout(timer); timer = setTimeout(() => { apply(); tell(); }, 200); }
  function setSize(z) {
    chosen = valid(z);
    set("zoom", chosen);
    apply();
    tell();
  }
  window.addEventListener("resize", () => { if (chosen !== "auto") later(); });
  // (not while the Hotkeys page waits for a key: it hears keys first and keeps them)
  document.addEventListener("keydown", (e) => {
    if (!e.ctrlKey || e.altKey || e.shiftKey || e.metaKey || (e.code !== "Digit0" && e.code !== "Numpad0") || chosen === "auto") return;
    e.preventDefault();
    setSize("auto");
  });
  apply();

  // ---- Settings > Look ----
  const pct = (z) => `${Math.round(z * 100)} %`;
  function panel() {
    const swatch = THEMES.map(([k, n]) => `<button type="button" class="look-pick ${k === theme ? "on" : ""}" data-theme="${k}" data-looktheme="${k}" aria-pressed="${k === theme}"><span class="look-bars" aria-hidden="true"><i></i><i></i><i></i></span><span data-no-i18n>${n}</span></button>`).join("");
    const none = !view();
    const small = !none && chosen !== "auto" && now < chosen;
    return `<div class="panel" id="lookPanel"><div class="panel-head"><span class="panel-title">Look of the launcher</span></div><div class="panel-body">
      <span class="lbl">Colours</span><div class="look-picks" role="group" aria-label="Colours">${swatch}</div>
      <label class="lbl" for="lookSize" style="margin-top:14px">Size</label>
      <select id="lookSize" ${none ? "disabled" : ""}><option value="auto" ${chosen === "auto" ? "selected" : ""}>Automatic</option>${SIZES.map((z) => `<option value="${z}" ${z === chosen ? "selected" : ""} data-no-i18n>${pct(z)}</option>`).join("")}</select>
      ${failed ? `<p class="look-note" role="status">The size could not be changed.</p>` : small ? `<p class="look-note" id="lookSmall" role="status">This window has room for ${pct(now)}. Make it bigger for ${pct(chosen)}.</p>` : ""}
      <p class="faint" style="font-size:12.5px; margin:10px 0 0">Automatic follows Windows' own scale. Ctrl+0 goes back to Automatic from any page. The game keeps its own look and size.</p></div></div>`;
  }
  return { THEMES, SIZES, NEED, panel, setTheme, setSize, apply, get theme() { return theme; }, get size() { return chosen; }, get now() { return now; } };
})();
