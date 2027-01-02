// A start refused because of the game's own files (TODO 359): pure functions, no page. The host's game compares every player's archives
// with its own and sends one line to all of them, as "Bob's game differs from the host's: the game code [gamedata/lua.scd differs / ...].
// Changed archive: ...". It does not say on which PC the work is. Read here: whose files, which ones, and who does what; the page says it
// to each player in their own words (app.js calledOff).
window.FileDiff = (() => {
  // (the archives the game ships: one of them that is not as the host's is repaired by the store's check; any other came with a mod)
  const STOCK = /^(ambience|editor|effects|env|lua|meshes|mods|mohodata|moholua|objects|projectiles|props|schook|skins|textures|units|loc_[^/]*)$/i;
  const AT = /'s game differs from the host's: |The host's game differs from everyone else's: /g;
  // (the game's own advice, every length of it in both languages: said better here)
  const HINT = new RegExp([
    "Everyone needs the same version\\.", "Fix: the PC that has the extra [^]*?game's folder\\)\\.", "A changed game archive is repaired[^]*?Repair\\)\\.",
    "Reforged has its own Unit cap option[^]*?not needed\\.", "Reforged has a lobby Unit cap option\\.", "Delete the mod's \\.scd (?:files from the game's gamedata folder|from gamedata)\\.",
    "Changed archive: Verify[^]*?\\(Steam/GOG\\)\\.", "Verify game files \\(Steam/GOG\\)\\.", "Что делать: на ПК[^]*?папку игры\\)\\.", "Изменённый архив игры чинит[^]*?Repair\\)\\.",
    "В лобби Reforged есть свой параметр[^]*?не нужен\\.", "В лобби Reforged есть «Лимит юнитов»\\.", "Удалите \\.scd мода из (?:папки gamedata игры|gamedata)\\.",
    "Start without unit restrictions: [^]*?lists of them\\.", "Начните без запретов юнитов: [^]*?списки запретов\\.",
    "Изменённый архив: проверьте[^]*?\\(Steam/GOG\\)\\.", "Проверьте файлы игры \\(Steam/GOG\\)\\."].join("|"), "g");
  const stock = (file) => { const m = /^gamedata\/([^/]+)\.scd(\/|$)/i.exec(file); return !!m && STOCK.test(m[1]); };

  // The line read: { diffs: [{ host, names, code, build, files: [{ kind: "differs" | "extra" | "missing", name }], more, hint }], rest }, or null
  // when it is not about the game's files. host: only the host's files are not as everyone else's (kinds are then the host's).
  function parse(text) {
    const s = String(text || ""), at = [...s.matchAll(AT)];
    const diffs = [];
    let rest = "", from = 0;
    at.forEach((m, i) => {
      const host = m[0].startsWith("The host");
      // (the names stand after the sentence before)
      const before = s.slice(from, m.index), cut = host ? before.length : /^(?:[^]*[.\]] )?/.exec(before)[0].length;
      const names = host ? [] : before.slice(cut).trim().split(", ").filter(Boolean);
      rest += before.slice(0, cut);
      const tail = s.slice(m.index + m[0].length, i + 1 < at.length ? at[i + 1].index : s.length);
      const w = /^((?:\[[^\]]*(?:\]|$)|[^.[])*)\.?/.exec(tail);
      const br = /\[([^\]]*)\]?/.exec(w[1]);
      const files = [];
      let more = 0;
      if (br) {
        let en = br[1].split(" / ")[0];
        const n = / \+(\d+)$/.exec(en);
        if (n) { more = +n[1]; en = en.slice(0, n.index); }
        for (const x of en.split("; ")) {
          const a = /^(.+) differs$/.exec(x), b = /^(extra|missing): (.+)$/.exec(x);
          if (a) files.push({ kind: "differs", name: a[1] }); else if (b) files.push({ kind: b[1], name: b[2] });
        }
      }
      const words = w[1].replace(/\[[^\]]*\]?/, ""), advice = tail.slice(w[0].length);
      diffs.push({ host, names, code: words.includes("the game code"), limits: words.includes("the list of unit restrictions"), build: /the program|our scripts|the version check/.test(words), files, more,
        hint: { verify: /Verify/.test(advice), remove: /Delete the mod|extra \.scd/.test(advice) } });
      from = m.index + m[0].length + w[0].length;
    });
    if (!diffs.length || !diffs.every((d) => d.code || d.limits)) return null;  // (only another build: the game's own sentence says it)
    rest = (rest + s.slice(from)).replace(HINT, "").replace(/(^|\s)\/(?=\s|$)/g, " ").replace(/\s+/g, " ").trim();
    return { diffs, rest };
  }

  // What is to be done, and where: [{ who: "them" | "host" | "both", what: "verify" | "remove", files }]. agree: some other player has the
  // host's files, so the changed ones are surely not the host's.
  function steps(d, agree) {
    const out = [], them = d.host ? "host" : "them";
    const add = (who, what, file) => {
      let x = out.find((y) => y.who === who && y.what === what);
      if (!x) out.push(x = { who, what, files: [] });
      if (file) x.files.push(file);
    };
    for (const f of d.files) {
      if (f.kind === "missing") stock(f.name) ? add(them, "verify", f.name) : add(d.host ? "others" : "host", "remove", f.name);
      else if (stock(f.name)) add(d.host || agree ? them : "both", "verify", f.name);
      else add(f.kind === "extra" || d.host || agree ? them : "both", "remove", f.name);
    }
    if (d.limits) add("host", "limits");  // (TODO 375: another edition's list of unit restrictions: it counts only while the lobby forbids units)
    if (d.code && (!d.files.length || d.more)) {  // (files not named: the game's advice says of which kind they are)
      const unsure = d.host || agree ? them : "both";
      if (d.hint.verify && !out.some((x) => x.what === "verify")) add(unsure, "verify");
      if (d.hint.remove && !out.some((x) => x.what === "remove")) add(unsure, "remove");
      if (!out.length) add(unsure, "verify");
    }
    return out;
  }
  return { parse, steps };
})();
