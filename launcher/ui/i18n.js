// The launcher in English or Russian (launcher 0.18.3; Settings, Language). Every word of the page is written in
// English (index.html, app.js, data.js); in Russian this file puts lang/ru.json's words in their place as the page is
// drawn: a pass over the page after each change (a MutationObserver) translates each piece of text, and the title,
// placeholder, aria-label, label and alt of each element, whose words are a key of ru.json. Kept out:
// [data-no-i18n] (what players made: names, chat, lobby titles, map, mod and replay names), scripts, styles, <pre>,
// <code> and <textarea>. Back in English, every piece is put back as it was.
// ru.json:
//   "strings":  "English": "Русский", the whole piece of text (its spaces folded to one);
//   "patterns": the same with parts that vary: {x} any words, {#n} a number; in the Russian {x}, {x:t} (that part
//               translated too, when it is a key), {n|одна|две|пять} (the word for that number: 1, 2-4, 5+);
//   "mixed":    an element whose text runs around inline elements (<b>, <i>, <span>, <a>, <button>...), written with
//               them, "Click <b>Play</b> now": "Нажмите <b>Играть</b>"; the elements themselves are kept (moved, not
//               remade), so the page's handlers on them still work;
//   "scoped":   { "css selector": { "English": "Русский" } }, for words whose Russian depends on where they stand (the
//               home page's "Online" tile is «Онлайн», a friend "Online" is «В сети»): tried first, inside that selector;
//   "_css":     style rules for the Russian page (longer words), under html[lang="ru"].
// A text of parts joined by " · " is translated part by part when the whole is no key (then its sentences, then the
// parts of a sentence around ": "); a pattern's part kept as it is ({x} in the Russian, not {x:t}) never runs across " · ".
// window.I18N = { lang, t(text, vars), setLang(lang) }: t() for words the page's code builds and shows outside the page
// (notifications); setLang switches at once and keeps the choice (launcher/settings.json "lang", ui_lang / set_lang),
// and tells the page: window event "sc64:lang" ({ detail: { lang } }), for a window that writes its own words.
// The first start, before any choice, follows Windows' display language: ru-* gives Russian.
(() => {
  const invoke = window.__TAURI__ && window.__TAURI__.core ? window.__TAURI__.core.invoke : null;
  const ATTRS = ["title", "placeholder", "aria-label", "label", "alt"];
  const SKIP = new Set(["SCRIPT", "STYLE", "TEXTAREA", "PRE", "CODE", "NOSCRIPT"]);
  const SKIP_SEL = "[data-no-i18n], script, style, textarea, pre, code";
  const INLINE = new Set(["B", "I", "EM", "STRONG", "SPAN", "A", "KBD", "BR", "SMALL", "U", "S", "SUP", "SUB", "BUTTON", "MARK", "LABEL"]);
  const LETTERS = /[A-Za-z]/;
  const norm = (s) => String(s).replace(/\s+/g, " ").trim();
  const escRe = (s) => s.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");

  let lang = "en";
  let dict = null;          // { strings: Map, patterns: [...], mixed: Map, mixedPatterns: [...], byKey: Map }
  let cache = new Map();    // (a text's translation, or null: the same pieces come again with every redraw)
  const orig = new WeakMap();      // text node -> { en, ru }
  const origAttr = new WeakMap();  // element -> { attribute: { en, ru } }
  const origMixed = new WeakMap(); // element -> { nodes, texts, ours }
  const done = new WeakSet();      // text nodes a "mixed" entry wrote

  // ---- the words ----
  function plural(n, forms) {
    const x = Math.abs(parseFloat(String(n).replace(/[,\s ]/g, "")));
    if (!isFinite(x)) return forms[forms.length - 1];
    if (forms.length === 2) return x === 1 ? forms[0] : forms[1];  // (English: one, other)
    if (!Number.isInteger(x)) return forms[1];
    const d = x % 10, h = x % 100;
    return d === 1 && h !== 11 ? forms[0] : d >= 2 && d <= 4 && (h < 12 || h > 14) ? forms[1] : forms[2];
  }
  function fill(tpl, vars) {
    return tpl.replace(/\{#?(\w+)(?::(t))?(?:\|([^}]*))?\}/g, (m, k, tr, forms) => {
      if (!vars || !(k in vars)) return m;
      const v = vars[k];
      if (forms !== undefined) return plural(v, forms.split("|"));
      if (tr) { const r = lookup(norm(v)); return r === undefined ? String(v) : r; }
      return String(v);
    });
  }
  function compile(key, out) {
    const names = [];
    let src = "", last = 0;
    const re = /\{(#?)(\w+)\}/g;
    let m;
    while ((m = re.exec(key))) {
      // (a part kept as it is, a name or a number, never runs across " · ": "{x} licence" is not "1 KB to download · MIT licence")
      const kept = !new RegExp("\\{#?" + m[2] + ":t\\}").test(out);
      src += escRe(key.slice(last, m.index)) + (m[1] ? "(\\d[\\d,.]*)" : kept ? "([^·]+?)" : "([\\s\\S]+?)");
      names.push(m[2]);
      last = m.index + m[0].length;
    }
    src += escRe(key.slice(last));
    const first = key.indexOf("{"), lastClose = key.lastIndexOf("}");
    return { key, out, names, re: new RegExp("^" + src + "$"), head: first < 0 ? key : key.slice(0, first), tail: lastClose < 0 ? "" : key.slice(lastClose + 1) };
  }
  // (the longer a pattern's own words, the earlier it is tried: "{n} open games" before "{x} games")
  const bySize = (a, b) => (b.head.length + b.tail.length) - (a.head.length + a.tail.length);
  function load(json) {
    const d = typeof json === "string" ? JSON.parse(json) : json;
    const strings = new Map(Object.entries(d.strings || {}).map(([k, v]) => [norm(k), v]));
    const patterns = Object.entries(d.patterns || {}).map(([k, v]) => compile(norm(k), v)).sort(bySize);
    const mixedAll = Object.entries(d.mixed || {}).map(([k, v]) => [norm(k), v]);
    const mixed = new Map(mixedAll.filter(([k]) => !/\{#?\w+\}/.test(k)));
    const mixedPatterns = mixedAll.filter(([k]) => /\{#?\w+\}/.test(k)).map(([k, v]) => compile(k, v)).sort(bySize);
    const byKey = new Map(Object.entries(d.patterns || {}).map(([k, v]) => [norm(k), v]));
    const isPattern = (k) => /\{#?\w+\}/.test(k);
    const scoped = Object.entries(d.scoped || {}).map(([sel, m]) => [sel, new Map(Object.entries(m).filter(([k]) => !isPattern(k)).map(([k, v]) => [norm(k), v])),
      Object.entries(m).filter(([k]) => isPattern(k)).map(([k, v]) => compile(norm(k), v)).sort(bySize)]);
    const scopedKeys = new Set(scoped.flatMap(([, m]) => [...m.keys()]));
    const scopedPatterns = scoped.some(([, , p]) => p.length);
    dict = { strings, patterns, mixed, mixedPatterns, byKey, scoped, scopedKeys, scopedPatterns, css: d._css || "" };
    cache = new Map();
    let st = document.getElementById("i18nCss");
    if (!st) { st = document.createElement("style"); st.id = "i18nCss"; document.head.appendChild(st); }
    st.textContent = dict.css;
  }
  function viaPatterns(list, text) {
    for (const p of list) {
      if (!text.startsWith(p.head) || !text.endsWith(p.tail)) continue;
      const m = p.re.exec(text);
      if (!m) continue;
      const vars = {};
      p.names.forEach((n, i) => { vars[n] = m[i + 1]; });
      return fill(p.out, vars);
    }
    return undefined;
  }
  const one = (text) => { const s = dict.strings.get(text); return s !== undefined ? s : viaPatterns(dict.patterns, text); };
  function lookup(text) {
    if (!dict || !text) return undefined;
    const c = cache.get(text);
    if (c !== undefined) return c === null ? undefined : c;
    let out = one(text);
    // (parts joined by " · ", each translated; then sentences, each translated; then a sentence's parts around ": ")
    if (out === undefined && text.includes("·")) out = parts(text.split(/(\s*·\s*)/), 0);
    if (out === undefined) out = piece(text, 0, true);
    // (a list, "Experimentals, Nuke launchers": only when every item is a key)
    if (out === undefined && text.includes(", ")) {
      const items = text.split(", ").map(one);
      if (items.every((r) => r !== undefined)) out = items.join(", ");
    }
    if (cache.size > 20000) cache = new Map();
    cache.set(text, out === undefined ? null : out);
    return out;
  }
  function piece(p, depth, tried) {
    let r = tried ? undefined : one(p);
    if (r === undefined && depth < 1 && /[.!?]\s+\S/.test(p)) r = parts(p.split(/((?<=[.!?])\s+)/), 1);
    if (r === undefined && depth < 2 && /:\s+\S/.test(p)) r = parts(p.split(/((?<=:)\s+)/), 2);
    return r;
  }
  function parts(list, depth) {
    let any = false;
    const out = list.map((p, i) => {
      if (i % 2 || !p) return p;
      const r = piece(p, depth);
      if (r === undefined) return p;
      any = true;
      return r;
    });
    return any ? out.join("") : undefined;
  }
  // t("Text") or t("{n} open games", { n: 3 }): the words in the launcher's language
  function t(text, vars) {
    if (text == null) return "";
    const s = String(text);
    if (lang !== "ru" || !dict) return vars ? fill(s, vars) : s;
    if (vars) {
      const own = dict.byKey.get(norm(s));
      if (own !== undefined) return fill(own, vars);
      const en = fill(s, vars);
      const r = lookup(norm(en));
      return r === undefined ? en : r;
    }
    const r = lookup(norm(s));
    return r === undefined ? s : r;
  }

  // ---- the page ----
  // (a word whose Russian depends on where it stands: the first selector around it that has it)
  function scopedOf(el, key) {
    if (!el) return undefined;
    if (dict.scopedKeys.has(key)) for (const [sel, m] of dict.scoped) if (m.has(key) && el.closest(sel)) return m.get(key);
    if (dict.scopedPatterns) {
      for (const [sel, , pats] of dict.scoped) {
        if (!pats.length) continue;
        const r = viaPatterns(pats, key);
        if (r !== undefined && el.closest(sel)) return r;
      }
    }
    return undefined;
  }
  const skipped = (el) => !el || (el.nodeType === 1 && !!el.closest(SKIP_SEL));
  function doText(node) {
    const v = node.nodeValue;
    if (!v || !LETTERS.test(v)) return;
    const was = orig.get(node);
    if (was && was.ru === v) return;
    const key = norm(v);
    let ru = scopedOf(node.parentElement, key);
    if (ru === undefined) ru = lookup(key);
    if (ru === undefined) return;
    const out = v.match(/^\s*/)[0] + ru + v.match(/\s*$/)[0];
    orig.set(node, { en: v, ru: out });
    if (out !== v) node.nodeValue = out;
  }
  function doAttrs(el) {
    if (!el.hasAttribute) return;
    for (const a of ATTRS) {
      const v = el.getAttribute(a);
      if (!v || !LETTERS.test(v)) continue;
      let rec = origAttr.get(el);
      if (rec && rec[a] && rec[a].ru === v) continue;
      let ru = scopedOf(el, norm(v));
      if (ru === undefined) ru = lookup(norm(v));
      if (ru === undefined) continue;
      if (!rec) { rec = {}; origAttr.set(el, rec); }
      rec[a] = { en: v, ru };
      el.setAttribute(a, ru);
    }
  }
  // An element whose words run around inline elements: its text with them, "Press <b>Play</b> now"
  function mixedKey(el) {
    let text = false, inner = false;
    for (const c of el.childNodes) {
      if (c.nodeType === 3) { if (LETTERS.test(c.nodeValue)) text = true; }
      else if (c.nodeType === 1) { if (!INLINE.has(c.tagName)) return null; inner = true; }
    }
    if (!text || !inner) return null;
    let s = "";
    for (const c of el.childNodes) {
      if (c.nodeType === 3) s += c.nodeValue;
      else if (c.nodeType === 1) { const tg = c.tagName.toLowerCase(); s += tg === "br" ? " <br> " : `<${tg}>${norm(c.textContent)}</${tg}>`; }
    }
    return norm(s);
  }
  const soleText = (e) => (e.childNodes.length === 1 && e.firstChild.nodeType === 3 ? e.firstChild : null);
  function doMixed(el, ru) {
    const kids = [...el.childNodes];
    const segs = [];
    const re = /\s*<br>\s*|<(\w+)>([\s\S]*?)<\/\1>/g;
    let m, last = 0;
    while ((m = re.exec(ru))) {
      if (m.index > last) segs.push({ text: ru.slice(last, m.index) });
      segs.push(m[1] ? { tag: m[1], inner: m[2] } : { tag: "br" });
      last = re.lastIndex;
    }
    if (last < ru.length) segs.push({ text: ru.slice(last) });
    const pool = {};
    kids.filter((c) => c.nodeType === 1).forEach((e) => (pool[e.tagName.toLowerCase()] = pool[e.tagName.toLowerCase()] || []).push(e));
    for (const s of segs) if (s.tag) { s.el = (pool[s.tag] || []).shift(); if (!s.el) return false; }
    if (Object.values(pool).some((l) => l.length)) return false;
    const rec = { nodes: kids, texts: kids.map((c) => (c.nodeType === 3 ? c.nodeValue : null)), inner: [], ours: [] };
    for (const s of segs) {
      if (s.text !== undefined) {
        const tn = document.createTextNode(s.text);
        done.add(tn);
        rec.ours.push(tn);
      } else {
        const tn = s.tag !== "br" && soleText(s.el);
        if (tn) {
          if (norm(tn.nodeValue) !== s.inner) { rec.inner.push([tn, tn.nodeValue]); tn.nodeValue = s.inner; }
          done.add(tn);
        }
        rec.ours.push(s.el);
      }
    }
    el.replaceChildren(...rec.ours);
    origMixed.set(el, rec);
    return true;
  }
  function walk(el) {
    doAttrs(el);
    const mk = mixedKey(el);
    if (mk) {
      const ru = dict.mixed.has(mk) ? dict.mixed.get(mk) : viaPatterns(dict.mixedPatterns, mk);
      if (ru !== undefined) doMixed(el, ru);
    }
    for (const c of [...el.childNodes]) {
      if (c.nodeType === 3) { if (!done.has(c)) doText(c); }
      else if (c.nodeType === 1 && !SKIP.has(c.tagName) && !c.hasAttribute("data-no-i18n")) walk(c);
    }
  }
  function pass(root) {
    if (lang !== "ru" || !dict || !root || !root.isConnected) return;
    if (root.nodeType === 3) { if (!done.has(root) && !skipped(root.parentElement)) doText(root); return; }
    if (root.nodeType === 1 && !skipped(root)) walk(root);
  }
  // Back in English: every text, attribute and mixed element as the page wrote it (unless the page has changed it since)
  function restore(el) {
    const rec = origMixed.get(el);
    if (rec) {
      const now = [...el.childNodes];
      if (now.length === rec.ours.length && now.every((n, i) => n === rec.ours[i])) {
        rec.inner.forEach(([tn, v]) => { tn.nodeValue = v; });
        rec.nodes.forEach((n, i) => { if (n.nodeType === 3) n.nodeValue = rec.texts[i]; });
        el.replaceChildren(...rec.nodes);
      }
      origMixed.delete(el);
    }
    const ra = origAttr.get(el);
    if (ra) {
      for (const [a, v] of Object.entries(ra)) if (el.getAttribute(a) === v.ru) el.setAttribute(a, v.en);
      origAttr.delete(el);
    }
    for (const c of [...el.childNodes]) {
      if (c.nodeType === 3) { const o = orig.get(c); if (o) { if (c.nodeValue === o.ru) c.nodeValue = o.en; orig.delete(c); } }
      else if (c.nodeType === 1) restore(c);
    }
  }
  const changed = (records) => {
    if (lang !== "ru" || !dict) return;
    const roots = new Set();
    for (const r of records) {
      if (r.type === "childList") roots.add(r.target);
      else if (r.type === "characterData") { if (!done.has(r.target)) roots.add(r.target); }
      else if (r.type === "attributes") { if (r.target.isConnected && !skipped(r.target)) doAttrs(r.target); }
    }
    // (the outermost changed parts only: a part inside another is walked with it)
    const list = [...roots];
    for (const n of list) {
      let p = n.parentNode, inside = false;
      while (p) { if (roots.has(p)) { inside = true; break; } p = p.parentNode; }
      if (!inside) pass(n);
    }
    observer.takeRecords();  // (our own changes)
  };
  const observer = new MutationObserver(changed);
  // What the page has just written, translated at once: before a place scrolled to is given back (TODO 322). The Russian text can take more
  // lines, and a place near the end was cut to the shorter English page's end.
  function now() { const r = observer.takeRecords(); if (r.length) changed(r); }

  function fetchDict() {
    try {
      const x = new XMLHttpRequest();
      x.open("GET", "lang/ru.json", false);
      x.send();
      if (x.status === 200 || (x.status === 0 && x.responseText)) { load(x.responseText); return true; }
    } catch (e) { console.error("i18n: lang/ru.json", e); }
    return false;
  }
  const marks = () => document.querySelectorAll("[data-setlang]").forEach((b) => b.classList.toggle("on", b.dataset.setlang === lang));
  function setLang(l, keep = true) {
    l = l === "ru" ? "ru" : "en";
    if (l === "ru" && !dict && !fetchDict()) {
      // (no answer at once: the words fetched as a page fetches, then Russian)
      fetch("lang/ru.json").then((r) => r.json()).then((j) => { load(j); setLang("ru", keep); }).catch((e) => console.error("i18n: lang/ru.json", e));
      return lang;
    }
    const was = lang;
    lang = l;
    I18N.lang = l;
    document.documentElement.lang = l;
    try { localStorage.setItem("sc64.lang", l); } catch { /* private mode */ }
    if (keep && invoke) invoke("set_lang", { lang: l }).catch(() => {});
    if (l !== was) {
      if (l === "ru") pass(document.documentElement);
      else restore(document.documentElement);
      observer.takeRecords();
      // (for a window that writes its own words in both languages and draws them again: window "sc64:lang")
      try { window.dispatchEvent(new CustomEvent("sc64:lang", { detail: { lang: l } })); } catch { /* old engine */ }
    }
    marks();
    return l;
  }
  // (Settings, Language: the two buttons; drawn by app.js, data-setlang)
  document.addEventListener("click", (e) => {
    const b = e.target.closest && e.target.closest("[data-setlang]");
    if (b) setLang(b.dataset.setlang);
  });

  const I18N = { lang, t, setLang, now, reload(json) { load(json); cache = new Map(); if (lang === "ru") pass(document.documentElement); observer.takeRecords(); } };
  window.I18N = I18N;
  observer.observe(document.documentElement, { childList: true, subtree: true, characterData: true, attributes: true, attributeFilter: ATTRS });
  // (the language this PC had last, at once, so the first picture is in it; then the launcher's own setting, or Windows')
  let first = "en";
  try { first = localStorage.getItem("sc64.lang") === "ru" ? "ru" : "en"; } catch { /* private mode */ }
  if (first === "ru") setLang("ru", false);
  const fromWindows = (sys) => (/^ru(\b|[-_])/i.test(sys || "") ? "ru" : "en");
  if (invoke) {
    invoke("ui_lang").then((r) => {
      const want = r && (r.lang === "en" || r.lang === "ru") ? r.lang : fromWindows(r && r.system);
      if (want !== lang) setLang(want, false);
    }).catch(() => {});
  } else {
    const saved = (() => { try { return localStorage.getItem("sc64.lang"); } catch { return null; } })();
    if (!saved) setLang(fromWindows((navigator.languages || [navigator.language])[0]), false);
  }
})();
