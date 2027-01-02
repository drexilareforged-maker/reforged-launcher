// The unit portraits as holograms (TODO 364): each picture, read from the player's own game as before (src/units.rs), is shown in its faction's
// colour on dark glass with a lit edge. Only the page's drawing changes, by one SVG filter a faction; no picture is kept or changed. The game's
// mod "Reforged Portraits" shows the same look in the game's build menus (ui/draw/portrait.cpp there: the same curve from brightness to colour).
window.Portraits = (() => {
  const COLOURS = { uef: [63, 140, 255], cybran: [232, 48, 38], aeon: [70, 200, 90], seraphim: [255, 197, 51], plain: [56, 189, 248] };
  const fix = (v) => Math.min(Math.max(v, 0), 1).toFixed(3);
  function curve(c) {  // the channel's value for a brightness of 0, 1/16 ... 1
    return Array.from({ length: 17 }, (_, i) => { const v = i / 16; return fix(c * (.22 + v * .85) + v * v * v * .55); }).join(" ");
  }
  // Each picture's own range of brightness is spread over the whole curve first (a pale tank would be one white patch, a dark walker one dark one)
  const spread = (dark, bright) => { const k = 1 + 2 * dark / (bright - dark); return `brightness(${(1 / ((bright - dark) * k)).toFixed(3)}) contrast(${k.toFixed(3)})`; };
  const ranges = new Map(), SIDE = 32;
  let pad = null;
  function range(img) {
    const known = ranges.get(img.src);
    if (known) return known;
    let out = spread(.08, .6);
    try {
      if (!pad) { const c = document.createElement("canvas"); c.width = c.height = SIDE; pad = c.getContext("2d", { willReadFrequently: true }); }
      pad.clearRect(0, 0, SIDE, SIDE); pad.drawImage(img, 0, 0, SIDE, SIDE);
      const px = pad.getImageData(0, 0, SIDE, SIDE).data, all = [];
      for (let i = 0; i < px.length; i += 4) if (px[i + 3] > 153) all.push((px[i] * .3 + px[i + 1] * .59 + px[i + 2] * .11) / 255);
      if (all.length > 16) { all.sort((a, b) => a - b); const dark = all[Math.floor(all.length * .04)]; out = spread(dark, Math.max(all[Math.floor(all.length * .97)], dark + .25)); }
    } catch { /* (a picture that may not be read keeps the usual range) */ }
    ranges.set(img.src, out);
    return out;
  }
  document.addEventListener("load", (e) => {
    const img = e.target;
    if (img instanceof HTMLImageElement && img.dataset.holo) img.style.filter = `${range(img)} url(#holo-${img.dataset.holo})`;
  }, true);
  function filters() {
    const one = ([name, rgb]) => {
      const c = rgb.map((x) => x / 255), light = c.map((x) => Math.round((x * .5 + .5) * 255)).join(",");
      return `<filter id="holo-${name}" x="0" y="0" width="1" height="1" color-interpolation-filters="sRGB">
        <feColorMatrix in="SourceGraphic" result="grey" values=".3 .59 .11 0 0 .3 .59 .11 0 0 .3 .59 .11 0 0 0 0 0 1 0"/>
        <feComponentTransfer in="grey" result="lit"><feFuncR type="table" tableValues="${curve(c[0])}"/><feFuncG type="table" tableValues="${curve(c[1])}"/><feFuncB type="table" tableValues="${curve(c[2])}"/></feComponentTransfer>
        <feGaussianBlur in="SourceAlpha" stdDeviation=".8" result="soft"/><feFlood flood-color="rgb(${light})" flood-opacity=".6"/><feComposite operator="in" in2="soft" result="halo"/>
        <feMerge><feMergeNode in="halo"/><feMergeNode in="lit"/></feMerge></filter>`;
    };
    const svg = document.createElement("div");
    svg.innerHTML = `<svg width="0" height="0" style="position:absolute" aria-hidden="true">${Object.entries(COLOURS).map(one).join("")}</svg>`;
    document.body.append(svg.firstChild);
  }
  if (document.body) filters(); else document.addEventListener("DOMContentLoaded", filters);
  const esc = (s) => String(s).replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]);
  // the picture at `icon`, as HTML; `faction` as the launcher names it, any other in the launcher's cyan
  const html = (icon, faction) => {
    const f = COLOURS[faction] && faction !== "plain" ? faction : "plain";
    return `<span class="holo s-${f}"><span><img src="${esc(icon)}" alt="" loading="lazy" data-holo="${f}" style="filter:${spread(.08, .6)} url(#holo-${f})"></span></span>`;
  };
  return { html };
})();
