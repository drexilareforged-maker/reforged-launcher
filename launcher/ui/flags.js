// The flags players show beside their names (launcher 0.23.14, server 0.9.4). A flag is the player's own choice, made in
// Settings or when asked once on the Multiplayer page; it is never worked out from an internet address. The pictures:
// media/flags, from country-flag-icons 1.6.20 (MIT; media/flags/LICENSE.txt). A country's name comes from the browser's own list,
// in the launcher's language.
window.Flags = (() => {
  const CODES = "ac ad ae af ag ai al am ao aq ar as at au aw ax az ba bb bd be bf bg bh bi bj bl bm bn bo bq br bs bt bv bw by bz ca cc cd cf cg ch ci ck cl cm cn co cr cu cv cw cx cy cz de dj dk dm do dz ec ee eg eh er es et eu fi fj fk fm fo fr ga gb gd ge gf gg gh gi gl gm gn gp gq gr gs gt gu gw gy hk hm hn hr ht hu ic id ie il im in io iq ir is it je jm jo jp ke kg kh ki km kn kp kr kw ky kz la lb lc li lk lr ls lt lu lv ly ma mc md me mf mg mh mk ml mm mn mo mp mq mr ms mt mu mv mw mx my mz na nc ne nf ng ni nl no np nr nu nz om pa pe pf pg ph pk pl pm pn pr ps pt pw py qa re ro rs ru rw sa sb sc sd se sg sh si sj sk sl sm sn so sr ss st sv sx sy sz ta tc td tf tg th tj tk tl tm tn to tr tt tv tw tz ua ug um us uy uz va vc ve vg vi vn vu wf ws xa xc xk xo ye yt za zm zw".split(" ");
  const has = (c) => typeof c === "string" && CODES.includes(c);
  const NOT = ["ac", "cp", "dg", "ea", "eu", "ic", "ta", "un"];  // (no country of their own in the picker's list)
  let lang = "", names = {};
  function name(c) {
    const now = window.I18N && window.I18N.lang === "ru" ? "ru" : "en";
    if (now !== lang) { lang = now; names = {}; }
    if (!names[c]) { try { names[c] = new Intl.DisplayNames([now], { type: "region" }).of(c.toUpperCase()); } catch { names[c] = c.toUpperCase(); } }
    return names[c] || c.toUpperCase();
  }
  const attr = (s) => String(s).replace(/[&<>"]/g, (x) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" }[x]));
  // (a code the pictures don't have, or none: nothing)
  const html = (c) => (has(c) ? `<img class="flag" src="media/flags/${c}.svg" alt="${attr(name(c))}" title="${attr(name(c))}" data-no-i18n>` : "");
  const list = () => CODES.filter((c) => !NOT.includes(c)).map((c) => [c, name(c)]).sort((a, b) => a[1].localeCompare(b[1], lang));
  return { has, name, html, list };
})();
