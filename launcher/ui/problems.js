// Launcher 0.18.3: the problem window and the Report window (index.html's #problemDialog and #reportDialog).
//   Problems.raise(err, where, { retry, quiet }): an error the page met ("RF-NNN|detail", or words without a code,
//     which are RF-900). It goes in the launcher's log (diag_note, once per code and detail), becomes the pending
//     problem (Settings' Report a problem takes it), and the first time a code comes up in a session its window opens
//     by itself (quiet: never by itself; a list polled in the background). A code the player closed doesn't open again
//     by itself in that session; the dock's Help opens it whenever asked (Problems.help).
//   The problem window: the code and title, what it means, the detail (the launcher's own words), "Things to check"
//     (errors.js, filled with this PC's facts from pc_facts), "How to report it", and Try again (the raiser's retry),
//     Report, Close. RF-405's has "Use a file I downloaded" (Problems.fileButton; Settings' Downloads panel has it too).
//   Problems.report(ctx): the Report window. report_collect gathers what the report holds (the network tests take a
//     few seconds); the window shows the whole text that would be sent, as it is, and every change to the box or the
//     tick boxes shows at once. Nothing is sent before Send report (report_send: our server, then the website); Save
//     to file (report_save: launcher\reports\<id>.txt) and Copy work without a network.
// Both windows are written in the page's language (errors.js, RF.w) and drawn again when it changes; [data-no-i18n]
// keeps the translation pass off them, as their words are already the page's language.
window.Problems = (() => {
  const $ = (s) => document.querySelector(s);
  const esc = (s) => String(s == null ? "" : s).replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));
  const opened = new Set();   // codes whose window has opened this session
  const noted = new Map();    // code|detail -> when it went in the launcher's log
  const items = new Map();    // code -> its newest { code, detail, where, retry }
  let pending = null;         // the newest problem not put right yet
  let shown = null;           // the problem window's
  let pc = null, pcAt = 0, pcBusy = null;
  let rep = null;             // the Report window's state
  const hooks = { retry: null, contentFile: null, lang: null, facts: null };
  // (the player's last click or key: an error met within a few seconds of one is an answer to it; so is one met as a
  // call begun at that click comes back, however long its network took)
  let lastInput = 0, lastAnswer = 0;
  for (const ev of ["pointerdown", "keydown"]) window.addEventListener(ev, () => { lastInput = Date.now(); }, true);
  function track(p) {
    if (Date.now() - lastInput < 2000 && p && p.then) p.then(() => { lastAnswer = Date.now(); }, () => { lastAnswer = Date.now(); });
    return p;
  }

  // ---- this PC's facts (the steps' paths and names), asked once a minute at most ----
  function facts(fresh) {
    if (!window.Api || !Api.pcFacts) return Promise.resolve(pc || {});
    if (pc && !fresh && Date.now() - pcAt < 60000) return Promise.resolve(pc);
    if (!pcBusy) {
      pcBusy = Api.pcFacts().then((f) => { if (f && f.ok) { pc = f; pcAt = Date.now(); } return pc || {}; })
        .catch(() => pc || {}).finally(() => { pcBusy = null; });
    }
    return pcBusy;
  }
  const errLine = (err) => { const p = RF.parse(err); return `${p.code} · ${RF.title(p.code)}`; };

  // ---- raising, and the problem window ----
  // opts.auto: an error met as the page was drawn or polled (plainError): its window opens by itself only when it
  // answers the player's own click (within a few seconds of it, or of the answer to a call that click began)
  function raise(err, where, opts = {}) {
    const p = RF.parse(err);
    const old = items.get(p.code);
    // (the same problem said again (a toast's words, say) keeps the place it was met first: its own Clear finds it)
    const item = { code: p.code, detail: p.detail, where: (old && old.detail === p.detail && old.where) || where || (old && old.where) || "",
      retry: opts.retry || (old && old.detail === p.detail ? old.retry : null) };
    items.set(item.code, item);
    pending = item;
    const key = item.code + "|" + item.detail;
    if (window.Api && Api.diagNote && !(Date.now() - (noted.get(key) || -1e9) < 600000)) {
      noted.set(key, Date.now());
      Api.diagNote(item.code, item.detail, item.where).catch(() => {});
    }
    // (this PC's facts for the dock's words too: the drive, the folder; asked once, then the dock drawn again)
    if (!pc) facts().then(() => { if (hooks.facts) hooks.facts(); });
    const quiet = opts.quiet || (opts.auto && Date.now() - Math.max(lastInput, lastAnswer) > 3000);
    if (!quiet && !opened.has(item.code)) {
      opened.add(item.code);
      openProblem(item);
    }
    return item;
  }
  // (a problem put right: Settings' Report a problem no longer takes it)
  function clear(where) {
    if (pending && (!where || pending.where === where)) pending = null;
  }
  function help(code) {
    const it = (code && items.get(code)) || (!code && pending) || { code: code || "RF-900", detail: "", where: "" };
    opened.add(it.code);
    openProblem(it);
  }
  function openProblem(item) {
    const d = $("#problemDialog");
    if (!d) return;
    shown = item;
    drawProblem();
    if (!d.open) { try { d.showModal(); } catch { d.setAttribute("open", ""); } }
    facts().then(() => { if (shown === item && d.open) drawProblem(); });
  }
  function fileButton(id) {
    const name = (pc && pc.dxcName) || "dxc_2026_09_29.zip";
    return `<div class="pb-file"><p class="faint">${esc(RF.w("useFileNote", { name }))}</p>
      <div class="row" style="gap:10px; align-items:center"><button type="button" class="btn" data-pbfile="${esc(id)}">${esc(RF.w("useFile"))}</button>
      <span class="pb-file-state" role="status"></span></div></div>`;
  }
  function drawProblem() {
    if (Press.hold(drawProblem)) return;
    const d = $("#problemDialog");
    const it = shown;
    if (!d || !it) return;
    const f = RF.facts(it.code, it.detail, pc);
    d.innerHTML = `<form method="dialog" class="dlg problem-dlg" data-code="${esc(it.code)}">
      <h2><span class="pb-code">${esc(it.code)}</span> · ${esc(RF.title(it.code))}</h2>
      <p class="pb-mean">${esc(RF.mean(it.code, f))}</p>
      ${it.detail ? `<pre class="code pb-detail" data-no-i18n title="${esc(RF.w("detail"))}">${esc(it.detail.replace(/^\[[a-z]+\] /, ""))}</pre>` : ""}
      <h3 class="pb-h">${esc(RF.w("thingsToCheck"))}</h3>
      <ol class="pb-steps">${RF.steps(it.code, f).map((s) => `<li>${esc(s)}</li>`).join("")}</ol>
      ${it.code === "RF-405" && window.Api && Api.contentFile ? fileButton("dxc") : ""}
      <h3 class="pb-h">${esc(RF.w("howToReport"))}</h3>
      <p class="pb-how">${esc(RF.w("how"))}</p>
      <div class="dlg-actions"><button type="button" class="btn" data-pb="retry">${esc(RF.w("tryAgain"))}</button>
        <button type="button" class="btn" data-pb="report">${esc(RF.w("report"))}</button>
        <button type="button" class="btn primary" data-pb="close" autofocus>${esc(RF.w("close"))}</button></div></form>`;
  }
  function closeProblem() {
    const d = $("#problemDialog");
    if (d && d.open) d.close();
  }

  // ---- a file the player downloaded (the shader compiler when GitHub's file servers are blocked) ----
  function pickFile(id, state) {
    const input = document.createElement("input");
    input.type = "file";
    input.accept = ".zip";
    input.onchange = async () => {
      const file = input.files && input.files[0];
      if (!file) return;
      const say = (t, warn) => { if (state) { state.textContent = t; state.classList.toggle("warn", !!warn); } };
      say(RF.w("fileChecking"));
      let r;
      try { r = await Api.contentFile(id, new Uint8Array(await file.arrayBuffer())); } catch (e) { r = { ok: false, error: String(e) }; }
      if (!r || !r.ok) {
        const p = RF.parse(r && r.error);
        return say(p.code === "RF-302" ? `${RF.w("fileNotIt")} ${p.detail}` : `${errLine(r && r.error)}: ${p.detail}`, true);
      }
      say("");
      closeProblem();
      if (hooks.contentFile) hooks.contentFile(id, r);
    };
    input.click();
  }

  // ---- the Report window ----
  function report(ctx) {
    const c = ctx || pending || { code: "RF-900", detail: "", where: "settings" };
    rep = { ctx: { code: RF.parse(`${c.code || "RF-900"}|`).code, detail: c.detail || "", where: c.where || "" }, data: null, what: "", logs: true,
      hardware: true, account: false, status: RF.w("collecting"), kind: "busy", sent: null, busy: true };
    drawReport();
    const d = $("#reportDialog");
    if (d && !d.open) { try { d.showModal(); } catch { d.setAttribute("open", ""); } }
    const dpr = window.devicePixelRatio || 1;
    const display = `${Math.round(screen.width * dpr)}x${Math.round(screen.height * dpr)}, scale ${Math.round(dpr * 100)}% (the screen the launcher is on)`;
    const en = (window.RF_ERRORS[rep.ctx.code] || window.RF_ERRORS["RF-900"]).en.title;
    const mine = rep;
    facts();
    Api.reportCollect({ code: rep.ctx.code, title: en, detail: rep.ctx.detail, where: rep.ctx.where, display }).then((r) => {
      if (rep !== mine) return;
      rep.busy = false;
      if (!r || !r.ok) { rep.status = errLine(r && r.error); rep.kind = "warn"; return drawReport(); }
      rep.data = r;
      rep.account = !!r.signedIn;
      rep.status = "";
      rep.kind = "";
      drawReport();
    }).catch((e) => { if (rep === mine) { rep.busy = false; rep.status = String(e); rep.kind = "warn"; drawReport(); } });
  }
  // The text that is sent, saved or copied: the report's head, the player's words, the parts ticked
  function reportText() {
    const r = rep && rep.data;
    if (!r) return "";
    const what = rep.what.trim();
    const cut = r.head.indexOf("\n[Last errors]");
    const top = cut < 0 ? r.head : r.head.slice(0, cut);
    const rest = cut < 0 ? "" : r.head.slice(cut + 1);
    const words = "[What happened]\n" + (what ? what.split(/\r?\n/).map((l) => "  " + l).join("\n") : "  (nothing written)");
    const out = [top, words, rest];
    if (rep.hardware && r.hardware) out.push(r.hardware);
    if (rep.logs && r.logs) out.push(r.logs);
    if (rep.account && r.account) out.push(r.account);
    return out.filter(Boolean).join("\n") + "\n";
  }
  const parts = () => ["logs", "hardware", "account"].filter((k) => rep[k] && rep.data && rep.data[k]);
  function drawReport() {
    if (Press.hold(drawReport)) return;
    const d = $("#reportDialog");
    if (!d || !rep) return;
    const r = rep.data;
    const signed = !!(r && r.signedIn);
    const done = !!rep.sent;
    d.innerHTML = `<form method="dialog" class="dlg report-dlg">
      <h2>${esc(RF.w("reportTitle"))}${r ? ` <span class="rp-id">${esc(r.id)}</span>` : ""}</h2>
      <p class="muted rp-exact">${esc(RF.w("exact"))}</p>
      <label class="lbl" for="rpWhat">${esc(RF.w("whatHappened"))}</label>
      <textarea id="rpWhat" rows="3" maxlength="4000" placeholder="${esc(RF.w("whatPlaceholder"))}" ${done ? "disabled" : ""}>${esc(rep.what)}</textarea>
      <div class="rp-parts">
        <label><input type="checkbox" data-rppart="logs" ${rep.logs ? "checked" : ""} ${done ? "disabled" : ""}> ${esc(RF.w("partLogs"))}</label>
        <label><input type="checkbox" data-rppart="hardware" ${rep.hardware ? "checked" : ""} ${done ? "disabled" : ""}> ${esc(RF.w("partHardware"))}</label>
        <label class="${signed ? "" : "off"}"><input type="checkbox" data-rppart="account" ${rep.account ? "checked" : ""} ${signed && !done ? "" : "disabled"}> ${esc(RF.w("partAccount"))}</label>
      </div>
      <pre class="code tall rp-text" id="rpText" data-no-i18n tabindex="0">${esc(r ? reportText() : "")}</pre>
      <p class="rp-status ${rep.kind}" id="rpStatus" role="status">${rep.kind === "busy" ? `<span class="mp-spin" aria-hidden="true"></span>` : ""}${esc(rep.status)}</p>
      <details class="rp-privacy"><summary>${esc(RF.w("privacyLink"))}</summary><p>${esc(RF.w("privacy"))}</p></details>
      <div class="dlg-actions">
        <button type="button" class="btn ghost" data-rp="cancel">${esc(done ? RF.w("close") : RF.w("cancel"))}</button>
        <button type="button" class="btn ghost" data-rp="copy" ${r ? "" : "disabled"}>${esc(RF.w("copy"))}</button>
        <button type="button" class="btn ghost" data-rp="save" ${r ? "" : "disabled"}>${esc(RF.w("save"))}</button>
        <button type="button" class="btn primary" data-rp="send" ${r && !done && !rep.busy ? "" : "disabled"}>${esc(RF.w("send"))}</button></div></form>`;
  }
  function status(text, kind) {
    if (!rep) return;
    rep.status = text;
    rep.kind = kind || "";
    const s = $("#rpStatus");
    if (s) { s.className = `rp-status ${rep.kind}`; s.innerHTML = (rep.kind === "busy" ? `<span class="mp-spin" aria-hidden="true"></span>` : "") + esc(text); }
  }
  function showText() {
    const pre = $("#rpText");
    if (pre) pre.textContent = reportText();
  }
  async function send() {
    if (!rep || !rep.data || rep.busy || rep.sent) return;
    rep.busy = true;
    const btn = document.querySelector('[data-rp="send"]');
    if (btn) btn.disabled = true;
    status(RF.w("sending"), "busy");
    const r = rep.data;
    const res = await Api.reportSend({ id: r.id, code: r.code, created: r.created, text: reportText(),
      parts: { included: parts(), what_happened: rep.what.trim(), ui_language: (pc && pc.ui) || "", launcher_language: RF.lang() } }).catch((e) => ({ ok: false, error: String(e) }));
    rep.busy = false;
    if (res && res.ok) {
      rep.sent = res.id || r.id;
      rep.status = RF.w("sent", { id: rep.sent });
      rep.kind = "ok";
      return drawReport();
    }
    const p = RF.parse(res && res.error);
    rep.status = res && res.refused ? RF.w("refused", { why: p.detail.replace(/^the server refused the report: /, "") }) : RF.w("sendFailed", { what: errLine(res && res.error) });
    rep.kind = "warn";
    drawReport();
  }
  async function save() {
    if (!rep || !rep.data) return;
    const r = await Api.reportSave(rep.data.id, reportText()).catch((e) => ({ ok: false, error: String(e) }));
    if (r && r.ok) status(RF.w("saved", { file: r.file }), "ok");
    else status(errLine(r && r.error) + ": " + RF.parse(r && r.error).detail, "warn");
  }
  async function copy() {
    const t = reportText();
    try {
      await navigator.clipboard.writeText(t);
      return status(RF.w("copied"), "ok");
    } catch { /* (no clipboard API here: the selection's copy) */ }
    try {
      const ta = document.createElement("textarea");
      ta.value = t;
      ta.style.cssText = "position:fixed; left:-9999px; top:0";
      ($("#reportDialog") || document.body).appendChild(ta);
      ta.select();
      const ok = document.execCommand("copy");
      ta.remove();
      status(RF.w(ok ? "copied" : "copyFailed"), ok ? "ok" : "warn");
    } catch { status(RF.w("copyFailed"), "warn"); }
  }

  // ---- the windows' buttons and fields ----
  document.addEventListener("click", (e) => {
    const t = e.target.closest && e.target.closest("[data-pb], [data-rp], [data-pbfile]");
    if (!t) return;
    if (t.dataset.pbfile) { e.preventDefault(); return pickFile(t.dataset.pbfile, t.parentElement.querySelector(".pb-file-state")); }
    if (t.dataset.pb === "close") { e.preventDefault(); return closeProblem(); }
    if (t.dataset.pb === "report") { e.preventDefault(); const it = shown; closeProblem(); return report(it); }
    if (t.dataset.pb === "retry") {
      e.preventDefault();
      const it = shown;
      closeProblem();
      if (it && it.retry) return it.retry();
      if (hooks.retry) return hooks.retry(it);
      return;
    }
    if (t.dataset.rp === "cancel") { e.preventDefault(); const d = $("#reportDialog"); rep = null; if (d && d.open) d.close(); return; }
    if (t.dataset.rp === "copy") { e.preventDefault(); return copy(); }
    if (t.dataset.rp === "save") { e.preventDefault(); return save(); }
    if (t.dataset.rp === "send") { e.preventDefault(); return send(); }
  });
  document.addEventListener("input", (e) => {
    if (e.target.id === "rpWhat" && rep) { rep.what = e.target.value; showText(); }
  });
  document.addEventListener("change", (e) => {
    const k = e.target.dataset && e.target.dataset.rppart;
    if (k && rep) { rep[k] = e.target.checked; showText(); }
  });
  // (Esc closes a window: the report's state goes with it)
  document.addEventListener("close", (e) => { if (e.target && e.target.id === "reportDialog") rep = null; }, true);
  // The page's language changed (i18n.js sets <html lang>): both windows again in it, and the page's own parts
  new MutationObserver(() => {
    const p = $("#problemDialog"), r = $("#reportDialog");
    if (p && p.open) drawProblem();
    if (r && r.open && rep) {
      const a = document.activeElement && document.activeElement.id === "rpWhat";
      drawReport();
      if (a) { const t = $("#rpWhat"); if (t) { t.focus(); t.setSelectionRange(t.value.length, t.value.length); } }
    }
    if (hooks.lang) hooks.lang(RF.lang());
  }).observe(document.documentElement, { attributes: true, attributeFilter: ["lang"] });

  return {
    raise, clear, help, report, facts, fileButton, pickFile, track, factsNow: () => pc,
    pending: () => pending, seen: (code) => opened.has(code), item: (code) => items.get(code),
    onRetry: (f) => { hooks.retry = f; }, onContentFile: (f) => { hooks.contentFile = f; }, onLang: (f) => { hooks.lang = f; }, onFacts: (f) => { hooks.facts = f; },
    errLine,
    // (for the app test: what the windows say now)
    state: () => ({ problem: shown && { code: shown.code, where: shown.where }, report: rep && { id: rep.data && rep.data.id, status: rep.status, sent: rep.sent } }),
  };
})();
