// In a browser (the interim bridge, or the page opened as a file): the bridge's flag and the map catalog, loaded before
// the rest. The desktop app needs neither: its calls go to Rust (api.js), the catalog with them. A missing file is no
// error here: api.js treats a missing flag as no bridge and a missing catalog as no maps.
// Status: written 2026-11-28 (the desktop app; before, index.html loaded both itself).
if (!window.__TAURI__) {
  document.write('<script src="/api/bridge.js"><\/script><script src="../cache/maps-data.js"><\/script>');
}
