// Avatars and emblems (2026-12-30, TODO 304; server emblems.rs). All of these pictures are drawn here, in code, for this launcher: nothing of
// the game's art or of its factions' signs, nothing from another project.
//   An avatar is picked in Settings out of PICS; its name goes to the server, the picture never does. An unknown name (a newer server's) or
//   none: nothing is drawn, and the side bar keeps the letter.
//   An emblem is given by the server ("games:2": the kind and its step); one of them may stand beside the name.
window.Avatars = (() => {
  // (48 x 48, inside a six-sided plate. "a" is the picture's light colour, "b" its second one, "k" the plate's dark: styles.css .av)
  // m(x): a half drawn on the left and the same mirrored on the right
  const m = (s) => s + `<g transform="matrix(-1 0 0 1 48 0)">${s}</g>`;
  const p = (d, c = "a") => `<path class="${c}" d="${d}"/>`;
  const l = (d, c = "a", w = 2.4) => `<path class="l${c}" stroke-width="${w}" d="${d}"/>`;
  const c = (x, y, r, k = "a") => `<circle class="${k}" cx="${x}" cy="${y}" r="${r}"/>`;
  const o = (x, y, r, k = "a", w = 2.4) => `<circle class="l${k}" stroke-width="${w}" cx="${x}" cy="${y}" r="${r}"/>`;
  // name: [what it is called, its tint (styles.css .t0 to .t5), the drawing]
  const PICS = {
    chevron: ["Chevrons", 0, p("M24 10 36 19v6L24 16 12 25v-6z") + p("M24 19 36 28v6L24 25 12 34v-6z", "b") + p("M24 28 32 34 24 39 16 34z")],
    star: ["Star", 3, p("M24 8l4.3 10.6L39.700 19.400 31 26.700 33.800 37.800 24 31.700 14.200 37.800 17 26.700 8.300 19.400 19.700 18.600z") + p("M24 8l4.300 10.600L24 24zM39.700 19.400 31 26.700 24 24zM33.800 37.800 24 31.700V24zM14.200 37.800 17 26.700 24 24zM8.300 19.400 19.700 18.600 24 24z", "b")],
    bastion: ["Bastion", 1, p("M11 14h5v3h5v-3h6v3h5v-3h5v9c0 8-5 12-13 16-8-4-13-8-13-16z") + p("M24 21l7 4v3c0 4-3 6-7 8z", "b") + p("M24 21l-7 4v3c0 4 3 6 7 8z", "k")],
    crosshair: ["Crosshair", 5, o(24, 24, 11) + o(24, 24, 5, "b") + l("M24 8v9M24 31v9M8 24h9M31 24h9") + c(24, 24, 1.8)],
    hexcore: ["Core", 2, l("M24 9 37 16.500v15L24 39 11 31.500v-15z") + p("M24 16 31 20v8l-7 4-7-4v-8z", "b") + l("M24 9v7M37 31.500 31 28M11 31.500 17 28", "a", 2) + c(24, 24, 2.6)],
    orbit: ["Orbit", 4, `<g transform="rotate(-28 24 24)"><ellipse class="la" stroke-width="2.2" cx="24" cy="24" rx="16" ry="6.500"/></g>` + c(24, 24, 7.5, "b") + p("M17.200 27.500C22 26 28 22.500 31.300 22.400A7.500 7.500 0 0 1 17.200 27.500z") + c(37.6, 17, 2.6)],
    wave: ["Wave", 0, l("M9 18c5-6 10-6 15 0s10 6 15 0", "b", 3) + l("M9 25c5-6 10-6 15 0s10 6 15 0", "a", 3) + l("M9 32c5-6 10-6 15 0s10 6 15 0", "b", 3)],
    prism: ["Prism", 1, p("M24 9 38 34H10z") + p("M24 9 27 27 38 34z", "b") + p("M10 34 27 27 38 34z", "k") + l("M24 9 38 34H10z", "a", 1.8)],
    fox: ["Fox", 3, m(p("M10 10 20 17h4v23L15 30 10 22z") + p("M10 22 15 30 24 40v-7L18 27z", "b") + p("M12.500 14 17.500 18 13.500 21z", "k") + p("M16 23.500l5 2.300-4 .800z", "k")) + c(24, 38.5, 1.8, "k")],
    wolf: ["Wolf", 0, m(p("M13 8 19 16l5-1v25l-5-4-2-6-6-4 2-5z") + p("M14.500 12.500 18 17.500 14.500 20z", "k") + p("M11 26 17 30l2 6 5 4v-6l-3-8z", "b") + p("M16.500 22.500 21.500 25l-4 .800z", "k")) + p("M21.500 33.500h5L24 37z", "k")],
    owl: ["Owl", 4, m(p("M11 9c3 3 8 4 13 4v27c-8 0-13-6-13-14z") + p("M12 27c4 1 8 4 12 13-7 0-12-5-12-13z", "b")) + m(c(18.2, 22, 5.2, "k") + o(18.2, 22, 5.2, "b", 1.6) + c(18.2, 22, 2.2)) + p("M24 24l2.500 4L24 31.500 21.500 28z", "b")],
    raven: ["Raven", 5, p("M8 21 19 14c6-3 13 0 14 7l6 15-10-4c-7 2-13-1-14-8z") + p("M8 21l10-3.500L16 25z", "b") + p("M22 25c5 0 9 4 11 9l6 2-10-4c-5 1-8-2-7-7z", "b") + c(23, 19, 1.8, "k")],
    bear: ["Bear", 3, m(c(14.5, 15, 4.8) + c(14.5, 15, 2.2, "k") + p("M24 13c-8 0-13 6-13 13s6 12 13 12z") + c(18.5, 23, 1.7, "k")) + `<ellipse class="b" cx="24" cy="31" rx="6.500" ry="5"/>` + p("M21 28.500h6L24 32z", "k")],
    shark: ["Shark", 2, p("M7 27C14 19 20 18 23 17l5-8 2 9c4 1 8 3 11 6l-6 2 5 8-9-5c-7 4-16 3-24-2z") + p("M7 27c10 1 18 1 24 2-7 4-16 3-24-2z", "b") + c(15, 23.6, 1.5, "k") + l("M22 21.500v4.500M25 21.500v4.500", "k", 1.3)],
    beetle: ["Beetle", 1, m(l("M15 20 9 16M14 26H8M15 32 9 36", "b", 2.2) + l("M21 12 17 8", "a", 1.8) + p("M23.200 18v21c-6-1-9-6-9-12 0-4 2-7 4-9z")) + p("M18 17a6 5.500 0 0 1 12 0z", "b") + m(c(19.5, 27, 1.8, "k"))],
    octopus: ["Octopus", 4, m(l("M20 27c0 6-4 7-9 5M22 28c0 6-2 9-6 11M16 25c-3 3-5 2-7 0", "b", 2.6)) + p("M24 8c-7 0-11 5-11 11 0 5 3 8 6 10h10c3-2 6-5 6-10 0-6-4-11-11-11z") + m(c(19.8, 21, 2, "k"))],
    walker: ["Walker", 0, p("M15 11h18l3 6-3 6H15l-3-6z") + p("M18 15h12v3H18z", "k") + m(l("M17 23 12 30l3 9", "b", 3) + p("M10 38h8v2.500h-8z")) + p("M36 15h5v3h-5zM7 15h5v3H7z", "b")],
    tank: ["Tank", 2, p("M16 17h13l3 7H13z") + p("M29 18.500h11v2.800H30z", "b") + p("M9 25h30l2 5-4 6H11l-4-6z", "b") + m(c(14, 31, 2.6, "k") + c(21, 31, 2.6, "k"))],
    drone: ["Drone", 5, l("M14 14 34 34M34 14 14 34", "b", 2.6) + m(o(13, 13, 4.6) + o(13, 35, 4.6)) + p("M24 17l7 7-7 7-7-7z") + c(24, 24, 2.4, "k")],
    gunship: ["Gunship", 3, p("M24 8l4 9v18l-4 5-4-5V17z") + m(p("M20 19v10L8 33v-4z", "b") + p("M12 23h3v7h-3z") + p("M20 34v4l-5 2v-2z")) + p("M22.300 15h3.400L25 20h-2z", "k")],
    submarine: ["Submarine", 0, p("M12 21h23c4 0 6 3 6 5s-2 5-6 5H12c-3 0-5-2-5-5s2-5 5-5z") + p("M20 14h8l2 7H18z", "b") + l("M24 14V9h5", "a", 2) + c(16, 26, 1.7, "k") + c(23, 26, 1.7, "k") + c(30, 26, 1.7, "k") + l("M10 37c4-3 7-3 10 0s7 3 10 0 6-3 8-1", "b", 1.8)],
    radar: ["Radar", 2, p("M10 14c2 12 10 19 22 19z") + l("M22 22 33 11", "b", 2.4) + c(34, 10, 2.6) + p("M19 30l-6 9h18l-5-7z", "b") + l("M30 20a8 8 0 0 0-5-6", "a", 1.8)],
    reactor: ["Reactor", 1, o(24, 24, 14, "b", 2.2) + [0, 120, 240].map((r) => `<g transform="rotate(${r} 24 24)">${p("M24 19.500 19 12.200a12 12 0 0 1 10 0z")}</g>`).join("") + c(24, 24, 3)],
    rocket: ["Rocket", 5, p("M24 7c5 5 7 11 7 17l-2 8H19l-2-8c0-6 2-12 7-17z") + m(p("M17 24l-5 6v6l6-4z", "b")) + c(24, 20, 3, "k") + p("M20.500 34h7L24 42z", "b")],
  };
  const attr = (s) => String(s).replace(/[&<>"]/g, (x) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" }[x]));
  const has = (id) => typeof id === "string" && Object.prototype.hasOwnProperty.call(PICS, id);
  const svg = (id) => `<svg viewBox="0 0 48 48" aria-hidden="true"><path class="plate" d="M24 1.500 44 12.750v22.500L24 46.500 4 35.250v-22.500z"/>${PICS[id][2]}</svg>`;
  // the small one beside a name ("" for none)
  const html = (id, cls = "") => (has(id) ? `<span class="av t${PICS[id][1]}${cls ? " " + cls : ""}" title="${attr(PICS[id][0])}">${svg(id)}</span>` : "");

  // ---- the emblems (16 x 16) ----
  const PLACE = ["", "bronze", "silver", "gold"];
  const up = (n, f) => Array.from({ length: Math.max(1, Math.min(3, n)) }, (_, i) => f(i)).join("");
  // kind: [its tint by step, the drawing by step, its name by step, what it is for by step and number]
  const nth = (step, a) => a[Math.max(1, Math.min(3, step)) - 1];
  const KINDS = {
    early: [() => "gold", () => `<path d="M1.500 12h13M4 12a4 4 0 0 1 8 0M8 3v2.500M2.800 5.800l1.700 1.700M13.200 5.800l-1.700 1.700M4.500 14.500h7"/>`, () => "Early supporter", () => "Supports Reforged since its early days. Given by the project."],
    contributor: [() => "cy", () => `<path d="M8 13.500C4 10.800 2 8.700 2 6.200A3.100 3.100 0 0 1 8 4.800a3.100 3.100 0 0 1 6 1.400c0 2.500-2 4.600-6 7.300z"/>`, () => "Contributor", () => "Helped to make Reforged. Given by the project."],
    tester: [() => "gr", () => `<path d="M6 2h4M6.800 2v4L3 12.500c-.500 1 .200 1.700 1 1.700h8c.800 0 1.500-.700 1-1.700L9.200 6V2M4.800 10h6.400"/>`, () => "Tester", () => "Tries new versions before they come out. Given by the project."],
    games: [() => "cy", (s) => up(s, (i) => `<path d="M3 ${[13, 9.500, 6][i]}l5-3.500 5 3.500"/>`), (s) => `${nth(s, [10, 50, 200])} online games`, (s, n) => `Online games played to the end: ${n || nth(s, [10, 50, 200])}`],
    rating: [(s) => PLACE[s], () => `<path d="M4.500 2.500h7V7a3.500 3.500 0 0 1-7 0zM4.500 4H2.300c0 2.200 1 3.400 2.500 3.600M11.500 4h2.200c0 2.200-1 3.400-2.500 3.600M8 10.500V13M5 13.700h6"/>`, (s) => nth(s, ["Third in the ratings", "Second in the ratings", "First in the ratings"]), () => "A place among the first three of the rating list, from ten rated games on. It goes when the place does."],
    survival: [(s) => PLACE[s], () => `<path d="M2 12.500a6 6 0 0 1 12 0zM5.300 12.500a2.700 2.700 0 0 1 5.400 0M8 4.500V2"/>`, (s) => nth(s, ["Third on the Survival board", "Second on the Survival board", "First on the Survival board"]), () => "A place among the first three of the all-time Reforged Survival board. It goes when the place does."],
    week: [(s) => PLACE[s], () => `<path d="M2.500 3.500h11v10h-11zM2.500 6.500h11M5.500 2v2.500M10.500 2v2.500M5.300 10l2 2 3.500-3.600"/>`, (s) => nth(s, ["Third in a Survival week", "Second in a Survival week", "First in a Survival week"]), () => "A place among the first three of a weekly Reforged Survival board when its week ended."],
    rounds: [() => "mg", (s) => `<path d="M8 1.800l5.500 2v4c0 3.300-2.300 5.300-5.500 6.500-3.200-1.200-5.500-3.200-5.500-6.500v-4z"/>` + up(s, (i) => `<path d="M5.700 ${[10.300, 8, 5.700][i]}h4.600"/>`), (s) => `${nth(s, [10, 20, 30])} Survival rounds`, (s, n) => `Rounds cleared in one Ranked Reforged Survival run: ${n || nth(s, [10, 20, 30])}`],
    maps: [() => "gr", () => `<path d="M2 4.200 6 2.500l4 1.700 4-1.700v9.300l-4 1.700-4-1.700-4 1.700zM6 2.500v9.300M10 4.200v9.300"/>`, () => "Map maker", (s, n) => (n ? `Own maps in the Map Vault: ${n}` : "Own maps in the Map Vault")],
    mods: [() => "gr", () => `<path d="M13.700 4.600a3.600 3.600 0 0 1-4.800 4.300l-4.600 4.600a1.300 1.300 0 0 1-1.900-1.900L7 7.100a3.600 3.600 0 0 1 4.400-4.800L9.300 4.400l.400 1.900 1.900.400z"/>`, () => "Mod maker", (s, n) => (n ? `Own mods in the Mod Vault: ${n}` : "Own mods in the Mod Vault")],
  };
  const parse = (e) => { const x = /^([a-z]+):(\d)$/.exec(e || ""); return x && Object.prototype.hasOwnProperty.call(KINDS, x[1]) ? [x[1], +x[2]] : null; };
  const label = (kind, step) => KINDS[kind][2](step);
  const about = (kind, step, n) => KINDS[kind][3](step, n);
  // "games:2" -> the small sign, its name on the pointer ("" for none, or one this launcher doesn't know)
  function emblem(e, cls = "") {
    const x = parse(e);
    return x ? `<span class="em ${KINDS[x[0]][0](x[1])}${cls ? " " + cls : ""}" title="${attr(label(x[0], x[1]))}"><svg viewBox="0 0 16 16" aria-hidden="true">${KINDS[x[0]][1](x[1])}</svg></span>` : "";
  }
  const known = (list) => (Array.isArray(list) ? list : []).filter((e) => e && parse(`${e.kind}:${e.step}`));
  // all of a player's, on their page: each with what it is for
  const list = (all) => known(all).map((e) => `<div class="em-row">${emblem(`${e.kind}:${e.step}`, "big")}<span><b>${attr(label(e.kind, e.step))}</b><br><span class="faint">${attr(about(e.kind, e.step, e.n))}</span></span></div>`).join("");

  // ---- Settings: `look` = { avatar, emblem, emblems } as the server says ----
  function panel(look, name) {
    const mine = known(look.emblems), now = mine.find((e) => e.kind === look.emblem);
    const pick = (on, data, inside, title) => `<button type="button" class="av-pick ${on ? "on" : ""}" ${data} aria-pressed="${on}" title="${attr(title)}" aria-label="${attr(title)}">${inside}</button>`;
    return `<div class="panel wide" id="avatarPanel"><div class="panel-head"><span class="panel-title">Your avatar and emblem</span><span class="av-now">${html(look.avatar)}${now ? emblem(`${now.kind}:${now.step}`) : ""}<span data-no-i18n>${attr(name)}</span></span></div><div class="panel-body">
      <span class="lbl">Avatar</span><div class="av-grid" role="group" aria-label="Avatar">${pick(!look.avatar, `data-avatar=""`, `<span class="av-none" aria-hidden="true"></span>`, "No avatar")}${Object.keys(PICS).map((id) => pick(id === look.avatar, `data-avatar="${id}"`, html(id, "mid"), PICS[id][0])).join("")}</div>
      <span class="lbl" style="margin-top:14px">Emblem beside your name</span>${mine.length ? `<div class="em-grid" role="group" aria-label="Emblem beside your name">${pick(!now, `data-emblem=""`, `<span>None</span>`, "No emblem")}${mine.map((e) => pick(e === now, `data-emblem="${attr(e.kind)}"`, `${emblem(`${e.kind}:${e.step}`)}<span>${attr(label(e.kind, e.step))}</span>`, about(e.kind, e.step, e.n))).join("")}</div>`
      : `<p class="faint" style="font-size:12.5px; margin:0">You have none yet. They come by themselves: for online games played, a place on a board, Survival rounds, maps and mods in the vault.</p>`}
      <p class="faint" style="font-size:12.5px; margin:10px 0 0">Shown beside your name in lobbies, the chat, the players' list and your games. All your emblems are on your page.</p></div></div>`;
  }
  return { PICS, KINDS, has, html, emblem, list, panel, known };
})();
