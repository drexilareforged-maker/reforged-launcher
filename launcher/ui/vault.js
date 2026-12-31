// The community vault's part of the page (launcher 0.22.0, vault3, 2026-12-19): maps AND mods shared by players, each with
// the vault's upload terms accepted and the right to share it claimed; a Report button on every item (copyright notices
// included) and what follows (hidden at once, the uploader's counter-notice, the admins' Restore / Hide / Remove); and the
// lobby's notice that offers the vault's copy of the map or mod the lobby uses (or downloads it, when the player chose
// "always"). The Rust side is src-tauri/src/communityvault.rs, the server's server/src/community.rs (0.7.7).
// app.js gives this file its hooks once (CVault.init) and calls the draw functions below; the clicks of everything drawn
// here are taken by this file itself (data-cv="..."). i18n.js puts ru.json's words in place of the English ones written
// here (WORDS lists them: launcher/checks keep ru.json whole). The terms' text is ui/legal/vault-terms-1.md and .ru.md.
window.CVault = (() => {
  const esc = (s) => String(s == null ? "" : s).replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);
  let H = null;                     // hooks from app.js: { S, render, toast, plainError, afterInstall, verHere }
  const KEY_AUTO = "sc64.cv.auto", KEY_WARNED = "sc64.cv.modwarned", KEY_TERMS = "sc64.cv.terms";
  const ls = { get: (k) => { try { return localStorage.getItem(k); } catch { return null; } }, set: (k, v) => { try { localStorage.setItem(k, v); } catch { /* private mode */ } } };

  const st = {
    info: null,                     // { terms_version, email, licences } from the program
    status: null,                   // the server's { uploads, ... }: players' uploads are a switch there (off: only admins add)
    mods: null, modsError: "", modSearch: "", modPreviews: {},
    mine: null, mineError: "", mineTried: false, admin: null, adminError: "",
    share: null,                    // the mod share form: { folder, author, permission, note, description, licence, terms, rights, busy }
    lobby: { id: 0, items: [] },    // what the open lobby uses that the vault has
    auto: ls.get(KEY_AUTO) !== "0",  // (0.23.11: on unless the player turned it off; for lobbies, replays and live games)
  };

  const REASONS = [
    ["copyright", "It copies someone else's work (a copyright notice)"],
    ["game_files", "It contains files from the original game"],
    ["harmful", "It is harmful (malware, or it damages saved games or the PC)"],
    ["offensive", "It is offensive or unlawful"],
    ["broken", "It is broken: it doesn't work"],
    ["other", "Something else"],
  ];
  const reasonName = (r) => (REASONS.find((x) => x[0] === r) || [r, r])[1];
  const OUTCOME = { restored: "Restored", removed: "Removed", dismissed: "Dismissed" };
  const STATUS_TEXT = {
    pending: "Waiting for an admin",
    approved: "In the vault",
    rejected: "Rejected",
    hidden: "Hidden after a report: an admin will look at it",
    removed: "Removed from the vault",
    withdrawn: "You took it out of the vault",
  };

  // The words this file writes in English: ru.json must have each (launcher/checks). Words with a name or a number in
  // them are written around inline elements, so each piece is a key of its own.
  const WORDS = [
    "Community mods", "Mods made by players, shared with their authors' leave. One you get goes in Reforged's own mods folder. Mods run code in the game: get only mods from people you trust.",
    "Search the vault", "Looking in the mod vault…", "No mods in the vault yet", "Share a mod you made, or one whose author allows it, from Your mods below.",
    "No mod matches", "Try another name.", "Get it", "You have it", "Report", "Approve", "Reject",
    "Shared by", ", who states they have the right to share it.", "Author's leave:", "Waiting for an admin", "Rejected", "In the vault",
    "Hidden after a report: an admin will look at it", "Removed from the vault", "You took it out of the vault",
    "Share one of your own mods to the vault", "Share", "There are no mods of yours in the mods folder yet.",
    "Share to the vault", "Sending…", "Cancel", "Its author", "Who made it", "Leave to share it",
    "I made this", "Its author allows sharing it", "Where they allow it", "A link to their words, or their words", "About it (optional)",
    "Before you share", "Read the terms", "I made this, or I have the right to share it, and it holds no file of the original game.",
    "Licence", "No licence beyond the terms", "Others may not change it and share changed copies.", "Optional: let others change it",
    "Only mods and maps you made, or may share, go in the vault. Files of the original game are never shared: the launcher compares your files with your game's and stops if one is the game's. An admin looks at each item before other players see it.",
    "Your uploads", "Nothing shared yet.", "Looking for your uploads…", "Withdraw", "Send a counter-notice", "Reports", "A copyright notice from", "who says this work is copied:", "Their address:",
    "You can answer with a counter-notice if you believe it was hidden by mistake.", "Counter-notice sent: an admin will decide.",
    "Reports to look at", "No reports waiting.", "Restore", "Hide", "Remove", "Strikes (copyright removals)", "The uploader's counter-notice:", "Note (optional)",
    "Report this", "Why are you reporting it?", "What is wrong (a few words)", "The work you say is copied: its name, and where the original is", "Your e-mail address (the uploader and the admins can answer you)",
    "Your full name, typed, as your signature", "I believe in good faith that this use is not authorised by the owner, the owner's agent or the law.",
    "The information in this notice is accurate, and I am the owner of the work or authorised to act for the owner.",
    "A copyright notice, with your name and e-mail address, is passed to the uploader. Knowingly false notices can have legal consequences. Copyright, game-file and harmful reports hide the item at once, until an admin has looked at it. You can also write to",
    "Send the report", "Reported: thank you. An admin will look at it.", "Reported and hidden for now: an admin will look at it.",
    "Counter-notice", "Why the notice is mistaken", "Your name", "Your e-mail address", "I believe in good faith that the item was hidden by mistake or misidentification.",
    "The information in this counter-notice is accurate.", "Send the counter-notice",
    "Upload terms", "Close", "Version", "Draft: not yet reviewed by a lawyer.", "The terms are shown in English when no translation is shown.",
    "This lobby uses", "from the vault", "a map", "a mod", "Download", "Downloading…", "Installed", "Taken out of the vault after a report: the host's launcher can't pass it on either.",
    "Download missing maps and mods automatically", "Mods run code on your computer. Download only mods from people you trust. This note is shown until you have downloaded one.",
    "Download and don't ask again about mods", "Shared by", "It didn't come through", "Looking for it in the vault…",
    "Your account must be signed in to use the vault.", "Sign in on the Multiplayer page to share to the vault.",
    "Accept the terms and tick that you may share it first.", "Name the author.", "Say where its author allows sharing it.",
    "Shared: it shows in the vault once an admin has looked at it.", "Installed: ", "Not shared.", "Not got.", "That didn't work.",
    "Uploads open soon.", "Original author:", "Licence:", "Source:", "Copy the link", "Copied.", "Added: it is in the vault now.", "Mods will show here once the Reforged team has added some.", "Name the original's author, its licence and a link to its source (or tick that it was made here).", "Where it came from (shown to every player)", "Made here: there is no original to credit.", "Original author", "Licence of the original (its name)", "Link to the source", "It copies someone else's work (a copyright notice)", "It contains files from the original game", "It is harmful (malware, or it damages saved games or the PC)", "It is offensive or unlawful", "It is broken: it doesn't work", "Something else", "Restored", "Removed", 
    "Reported:", "Dismissed", "You took it out of the vault", "Reported and hidden for now: an admin will look at it.",
    // (0.22.1)
    "The Reforged team adds maps made here and community maps under open licences, each credited. One you get goes in Reforged's own maps folder.",
    "The Reforged team adds mods made here and community mods under open licences, each credited. One you get goes in Reforged's own mods folder. Mods run code in the game: get only mods from people you trust.",
    "Made by Reforged", "Community mods are not available on this server yet.", "Maps will show here once the Reforged team has added some.",
  ];
  // (the words with a number in them: ru.json's "patterns")
  const PATTERNS = ["I have read the vault's upload terms and accept them (version {#n})", "Share {x} to the vault", "Your uploads ({#n})", "Reports to look at ({#n})"];

  // ---- starting ----
  function init(hooks) {
    H = hooks;
    document.addEventListener("click", onClick);
    document.addEventListener("input", onInput);
    document.addEventListener("change", onChange);
    if (window.Api && Api.cvInfo) Api.cvInfo().then((i) => { if (i && i.ok) st.info = i; }).catch(() => {});
    loadStatus();
  }
  // Whether the server takes players' uploads (it says; a server that doesn't answer, or an old one, takes none)
  function loadStatus() {
    if (!window.Api || !Api.cvStatus) return Promise.resolve();
    return Api.cvStatus().then((r) => { const was = uploadsOpen(), first = !st.status; st.status = r && r.ok ? r : { uploads: false }; if (first || was !== uploadsOpen()) refresh(); }).catch(() => { const first = !st.status; st.status = { uploads: false }; if (first) refresh(); });
  }
  const uploadsOpen = () => !!(st.status && st.status.uploads);
  // An admin may add while players' uploads are off
  const canShare = () => uploadsOpen() || !!(H && S().vaultAdmin);
  // (0.22.1) Said to every signed-in player while uploads are off, also one with no maps or mods of their own; not before the
  // server has said whether they are open and whether this account is an admin (no flash of it for an admin or when open)
  const soonLine = () => (!st.status || !st.mineTried ? "" : `<p class="faint cv-soon" style="margin:10px 0 14px">Uploads open soon.</p>`);
  // (0.22.1) The line under the tabs: while only the team adds items, it says so; once players may upload, it says that
  const introMaps = () => (uploadsOpen()
    ? "Maps made by players, shared with their authors' leave. One you get goes in Reforged's own maps folder."
    : "The Reforged team adds maps made here and community maps under open licences, each credited. One you get goes in Reforged's own maps folder.");
  const introMods = () => (uploadsOpen()
    ? "Mods made by players, shared with their authors' leave. One you get goes in Reforged's own mods folder. Mods run code in the game: get only mods from people you trust."
    : "The Reforged team adds mods made here and community mods under open licences, each credited. One you get goes in Reforged's own mods folder. Mods run code in the game: get only mods from people you trust.");
  // (0.22.1) What the Community mods tab says when the server doesn't know the call (a server before 0.7.7)
  const modsErrorText = (e) => (/answered (404|405)/i.test(e || "") ? "Community mods are not available on this server yet." : e);
  // What an admin's addition says of where it came from, for the program to send; null for anyone else
  function creditOf(f) {
    if (!(H && S().vaultAdmin)) return null;
    return f.credit_none ? { none: true } : { orig_author: (f.orig_author || "").trim(), licence_name: (f.licence_name || "").trim(), source_url: (f.source_url || "").trim() };
  }
  const creditMissing = (f) => !!(H && S().vaultAdmin && !f.credit_none && (!(f.orig_author || "").trim() || !(f.licence_name || "").trim() || !/^https?:\/\/\S+$/.test((f.source_url || "").trim())));
  const S = () => H.S;
  const info = () => st.info || { terms_version: "1", email: "", licences: [{ id: "cc-by-sa-4.0", name: "CC BY-SA 4.0", what: "Others may change it and share the changed copies, with credit to you, under the same licence." },
    { id: "cc-by-nc-sa-4.0", name: "CC BY-NC-SA 4.0", what: "As CC BY-SA 4.0, and the changed copies may not be sold or used commercially." }] };
  const signedIn = () => !!(S().online && S().online.user);
  const mine = (v) => signedIn() && v.uploader === S().online.user;
  const mbOf = (n) => (n >= 1048576 ? (n / 1048576).toFixed(1) + " MB" : Math.max(1, Math.round(n / 1024)) + " KB");
  const fmtDate = (t) => (t ? new Date(t * 1000).toISOString().slice(0, 10) : "");
  const refresh = () => { if (H) H.render(); };

  // ---- the terms and the claim, drawn into either share form ----
  // `f` is the form's state (the map's S.share or this file's st.share): { terms, rights, licence }; `which` "map" | "mod"
  function shareBlock(f, which) {
    const i = info();
    const choice = i.licences.find((x) => x.id === f.licence);
    return `<div class="panel cv-terms" style="margin-top:14px; background:var(--bg-3)"><div class="panel-head"><span class="panel-title">Before you share</span></div><div class="panel-body">
      <p class="muted" style="margin:0 0 8px; font-size:13px; line-height:1.5">Only mods and maps you made, or may share, go in the vault. Files of the original game are never shared: the launcher compares your files with your game's and stops if one is the game's. An admin looks at each item before other players see it.</p>
      <label class="gen-check"><input type="checkbox" data-cv-field="terms" data-cv-for="${which}" ${f.terms ? "checked" : ""}> <span>I have read the vault's upload terms and accept them (version ${esc(i.terms_version)})</span></label>
      <div style="margin:0 0 6px"><button type="button" class="btn ghost tiny" data-cv="terms">Read the terms</button></div>
      <label class="gen-check"><input type="checkbox" data-cv-field="rights" data-cv-for="${which}" ${f.rights ? "checked" : ""}> <span>I made this, or I have the right to share it, and it holds no file of the original game.</span></label>
      <span class="lbl" style="margin-top:8px">Optional: let others change it</span>
      <div class="seg" style="margin:6px 0"><button type="button" data-cv-licence="" data-cv-for="${which}" class="${f.licence ? "" : "on"}">No licence beyond the terms</button>${i.licences.map((x) => `<button type="button" data-cv-licence="${esc(x.id)}" data-cv-for="${which}" class="${f.licence === x.id ? "on" : ""}">${esc(x.name)}</button>`).join("")}</div>
      <p class="faint" style="font-size:12.5px; margin:0 0 4px">${choice ? esc(choice.what) : "Others may not change it and share changed copies."}</p>
      ${H && S().vaultAdmin ? `<div style="margin-top:10px; padding-top:8px; border-top:1px solid var(--line-2)"><span class="lbl">Where it came from (shown to every player)</span>
        <label class="gen-check"><input type="checkbox" data-cv-field="credit_none" data-cv-for="${which}" ${f.credit_none ? "checked" : ""}> <span>Made here: there is no original to credit.</span></label>
        ${f.credit_none ? "" : `<div class="share-grid"><label class="lbl" for="cvOrig${which}">Original author</label><input type="text" id="cvOrig${which}" data-cv-field="orig_author" data-cv-for="${which}" maxlength="80" value="${esc(f.orig_author || "")}" data-no-i18n>
          <label class="lbl" for="cvLicName${which}">Licence of the original (its name)</label><input type="text" id="cvLicName${which}" data-cv-field="licence_name" data-cv-for="${which}" maxlength="80" value="${esc(f.licence_name || "")}" placeholder="MIT, CC BY-SA 4.0 ..." data-no-i18n>
          <label class="lbl" for="cvSrc${which}">Link to the source</label><input type="text" id="cvSrc${which}" data-cv-field="source_url" data-cv-for="${which}" maxlength="300" value="${esc(f.source_url || "")}" placeholder="https://..." data-no-i18n></div>`}</div>` : ""}</div></div>`;
  }
  const formFor = (which) => (which === "mod" ? st.share : S().share);

  // ---- an item's own line on a card ----
  // (vaultpolish1) The credit lines of a card, for an item that is not in the community vault's list (a mod from the update manifest)
  function creditBlock(author, licence, source) {
    return `<div class="faint" style="font-size:12px; margin-top:2px">${author ? `<div><span>Original author:</span> <b data-no-i18n>${esc(author)}</b></div>` : ""}${licence ? `<div><span>Licence:</span> <span data-no-i18n>${esc(licence)}</span></div>` : ""}${source ? `<div><span>Source:</span> <span data-no-i18n style="user-select:text; word-break:break-all">${esc(source)}</span> <button type="button" class="btn ghost tiny" data-cv="copylink" data-url="${esc(source)}">Copy the link</button></div>` : ""}</div>`;
  }
  function sharedLine(v) {
    const leave = v.permission === "allowed" ? ` · <span>Author's leave:</span> <span data-no-i18n>${esc(v.note)}</span>` : "";
    const lic = v.licence ? ` · <span class="tag accent" data-no-i18n>${esc((info().licences.find((x) => x.id === v.licence) || { name: v.licence }).name)}</span>` : "";
    const credit = v.orig_author || v.source_url
      ? `<div class="faint" style="font-size:12px; margin-top:2px">${v.orig_author ? `<div><span>Original author:</span> <b data-no-i18n>${esc(v.orig_author)}</b></div>` : ""}${v.licence_name ? `<div><span>Licence:</span> <span data-no-i18n>${esc(v.licence_name)}</span></div>` : ""}${v.source_url ? `<div><span>Source:</span> <span data-no-i18n style="user-select:text; word-break:break-all">${esc(v.source_url)}</span> <button type="button" class="btn ghost tiny" data-cv="copylink" data-url="${esc(v.source_url)}">Copy the link</button></div>` : ""}</div>` : "";
    // (0.22.1) an addition of the team's own with nothing to credit (the server says made_here): a label, no "shared by"
    if (v.made_here) return `<div style="font-size:12px; margin-top:2px"><span class="tag accent">Made by Reforged</span>${lic}</div>`;
    return `${credit}<div class="faint" style="font-size:12px"><span>Shared by</span> <span data-no-i18n>${esc(v.uploader)}</span><span>, who states they have the right to share it.</span>${leave}${lic}</div>`;
  }
  const reportButton = (v) => (signedIn() && !mine(v) && v.status === "approved" ? `<button type="button" class="btn ghost tiny" data-cv="report" data-id="${v.id}" title="Report this ${v.kind === "mod" ? "mod" : "map"}">Report</button>` : "");
  const statusTag = (v) => (v.status !== "approved" ? `<span class="tag ${v.status === "pending" ? "gold" : "warn"}">${esc(STATUS_TEXT[v.status] || v.status)}${v.status === "rejected" && v.review ? ` <span data-no-i18n>${esc(v.review)}</span>` : ""}</span>` : "");

  // ---- the Community mods tab ----
  // (vaultpolish1) `extra`: cards of the mods the update manifest lists (Total Mayhem), drawn by app.js in this same card layout; they come
  // first in the grid and are filtered by the same search box
  function modsView(tabs, extra) {
    // (0.23.11, a player's wish) by kind; the server says it from 0.9.2 on (ui_only: true, false, null = not known). The mods the
    // update manifest lists change the game
    const kindKnown = (st.mods || []).some((v) => typeof v.ui_only === "boolean"), kind = kindKnown ? st.modKind || "all" : "all";
    const list = st.mods && st.mods.filter((v) => kind === "all" || v.ui_only === (kind === "ui")), s = S();
    const exCards = kind === "ui" ? "" : (extra || []).join("");
    // (TODO 245: the vault's own copy; one the player put there may be another client's with the same name and version)
    const copies = (v) => (s.mods || []).filter((m) => m.uid === v.uid).flatMap((m) => m.copies || [m]).filter((c) => String(c.version) === String(v.version_text || v.version));
    const have = (v) => copies(v).some((c) => c.ours || c.vault);
    const upd = (v) => (window.VaultUpd ? VaultUpd.updateFor("mod", v.id) : null);
    const pic = (v) => (st.modPreviews[v.id] ? `<img loading="lazy" src="${esc(st.modPreviews[v.id])}" alt="" onerror="this.replaceWith(Object.assign(document.createElement('div'),{className:'noimg'}))">` : `<div class="noimg"></div>`);
    const card = (v) => `<div class="vault-map vm-mod panel"><div class="vm-img">${pic(v)}</div>
        <div class="vm-body"><b data-no-i18n>${esc(v.name)}</b> <span class="faint" style="font-size:12px" data-no-i18n>v${esc(v.version_text || v.version)}</span>
          <div class="faint" style="font-size:12px"><span data-no-i18n>${esc(v.author)}</span> · ${mbOf(v.bytes)} · ${v.downloads} download${v.downloads === 1 ? "" : "s"}</div>
          ${sharedLine(v)}
          ${v.description ? `<div style="font-size:12.5px; margin-top:4px" data-no-i18n>${esc(v.description)}</div>` : ""}
          <div class="row" style="gap:6px; margin-top:8px; flex-wrap:wrap">${statusTag(v)}
            ${typeof v.ui_only === "boolean" ? `<span class="tag">${v.ui_only ? "Interface only" : "Changes the game"}</span>` : ""}${upd(v) ? `<button type="button" class="btn primary" data-vupd="${esc(VaultUpd.keyOf(upd(v)))}" title="You have ${esc(upd(v).from)}: Update replaces it">Update</button>` : have(v) ? `<span class="tag accent">You have it</span>` : v.status === "approved" ? `${copies(v).length ? `<span class="tag" title="The vault's copy goes beside it: yours stays as it is">You have your own copy</span>` : ""}<button type="button" class="btn primary" data-cv="getmod" data-id="${v.id}">Get it</button>` : ""}
            ${reportButton(v)}
            ${s.vaultAdmin && v.status === "pending" ? `<button type="button" class="btn" data-cv="approve" data-id="${v.id}" data-status="approved">Approve</button><button type="button" class="btn ghost" data-cv="approve" data-id="${v.id}" data-status="rejected">Reject</button>` : ""}</div></div></div>`;
    return `${tabs}<p class="ph-note">${introMods()}</p>
      <div class="filters"><input type="search" autocomplete="off" id="cvModSearch" placeholder="Search the vault" value="${esc(st.modSearch)}">
        ${kindKnown ? `<select id="cvModKind" aria-label="Kind of mod">${[["all", "All mods"], ["sim", "Changes the game"], ["ui", "Interface only"]].map(([k, t]) => `<option value="${k}" ${st.modKind === k ? "selected" : ""}>${t}</option>`).join("")}</select>` : ""}</div>
      ${panels("mod")}
      ${exCards || (list && list.length) ? `<div class="vault-grid">${exCards}${list ? list.map(card).join("") : ""}</div>` : ""}
      ${!list ? (st.modsError ? (modsErrorText(st.modsError) !== st.modsError ? `<p class="gen-hint bad" style="color:var(--warn)">${esc(modsErrorText(st.modsError))}</p>` : H.failState(st.modsError, "The vault's mods", "vaultmods")) : `<p class="faint">Looking in the mod vault…</p>`)
        : !list.length && !exCards ? `<div class="empty"><b>${st.modSearch || kind !== "all" ? "No mod matches" : "No mods in the vault yet"}</b><div class="faint">${kind !== "all" ? "Try another kind of mod." : st.modSearch ? "Try another name." : canShare() ? "Share a mod you made, or one whose author allows it, from Your mods below." : "Mods will show here once the Reforged team has added some."}</div></div>` : ""}
      ${shareFormHtml()}${ownModsHtml()}`;
  }

  // (TODO 268: one the player put in Reforged's own folder himself is his too; one the vault gave is not)
  const ownCopy = (m) => { const l = m.copies && m.copies.length ? m.copies : [m]; return l.find((c) => !c.ours) || (window.VaultUpd && VaultUpd.isVaultMod(m) ? null : l[0]); };
  function ownModsHtml() {
    const s = S();
    if (st.share || !signedIn()) return "";
    if (!canShare()) return soonLine();
    const own = (s.mods || []).filter((m) => m.removable && !m.builtin && ownCopy(m)).map((m) => Object.assign({}, m, { version: ownCopy(m).version, name: ownCopy(m).name || m.name }));
    return `<details class="more" style="margin:14px 0" open><summary>Share one of your own mods to the vault</summary>
      ${own.length ? `<table class="slots" style="margin-top:10px"><tbody>${own.map((m) => `<tr><td><b data-no-i18n>${esc(m.name)}</b> <span class="faint" style="font-size:12px" data-no-i18n>v${esc(m.version)}${m.author ? " · " + esc(m.author) : ""}</span></td><td style="text-align:right"><button type="button" class="btn ghost tiny" data-cv="sharemod" data-uid="${esc(m.uid)}">Share</button></td></tr>`).join("")}</tbody></table>`
      : `<p class="faint" style="margin:10px 0 0">There are no mods of yours in the mods folder yet.</p>`}</details>`;
  }

  function shareFormHtml() {
    const f = st.share;
    if (!f) return "";
    const m = (S().mods || []).find((x) => x.uid === f.uid) || {};
    return `<div class="panel" style="margin:14px 0" id="cvShareForm"><div class="panel-head"><span class="panel-title">Share ${esc(m.name || f.folder)} to the vault</span></div><div class="panel-body">
      <div class="share-grid"><label class="lbl" for="cvAuthor">Its author</label><input type="text" id="cvAuthor" data-cv-field="author" data-cv-for="mod" maxlength="60" value="${esc(f.author || "")}" placeholder="Who made it">
        <span class="lbl">Leave to share it</span><div class="seg"><button type="button" data-cv-perm="author" class="${f.permission === "author" ? "on" : ""}">I made this</button><button type="button" data-cv-perm="allowed" class="${f.permission === "allowed" ? "on" : ""}">Its author allows sharing it</button></div>
        ${f.permission === "allowed" ? `<label class="lbl" for="cvNote">Where they allow it</label><input type="text" id="cvNote" data-cv-field="note" data-cv-for="mod" maxlength="300" value="${esc(f.note || "")}" placeholder="A link to their words, or their words">` : ""}
        <label class="lbl" for="cvDesc">About it (optional)</label><input type="text" id="cvDesc" data-cv-field="description" data-cv-for="mod" maxlength="1000" value="${esc(f.description || "")}"></div>
      ${shareBlock(f, "mod")}
      <div class="row" style="gap:8px; margin-top:12px"><button type="button" class="btn primary" data-cv="sendmod" ${f.busy || !f.terms || !f.rights ? "disabled" : ""}>${f.busy ? "Sending…" : "Share to the vault"}</button><button type="button" class="btn ghost" data-cv="cancelmod">Cancel</button></div></div></div>`;
  }

  // ---- your uploads, and the admins' reports (above either vault list) ----
  function panels(kind) {
    const s = S();
    if (!signedIn()) return "";
    const items = (st.mine || []).filter((x) => x.kind === kind), lost = !st.mine && st.mineError;  // (no answer: no "0", and it says so)
    const upl = !items.length && !canShare() ? "" : `<details class="more" style="margin:0 0 12px" ${items.some((x) => x.status === "hidden" || (x.reports || []).some((r) => !r.outcome)) || lost ? "open" : ""}><summary>${st.mine ? `Your uploads (${items.length})` : "Your uploads"}</summary>
      ${items.length ? `<div style="margin-top:10px">${items.map(uploadRow).join("")}</div>` : lost ? H.failState(st.mineError, "Your uploads", "vaultmine") : `<p class="faint" style="margin:10px 0 0">${st.mine ? "Nothing shared yet." : "Looking for your uploads…"}</p>`}</details>`;
    const rep = s.vaultAdmin && st.admin ? `<details class="more" style="margin:0 0 12px" ${st.admin.length ? "open" : ""}><summary>Reports to look at (${st.admin.filter((x) => x.kind === kind).length})</summary>
      ${st.admin.filter((x) => x.kind === kind).length ? `<div style="margin-top:10px">${st.admin.filter((x) => x.kind === kind).map(adminRow).join("")}</div>` : `<p class="faint" style="margin:10px 0 0">No reports waiting.</p>`}</details>` : "";
    return upl + rep;
  }
  function uploadRow(v) {
    const reps = (v.reports || []);
    return `<div class="dl-item cv-up" data-cvitem="${v.id}"><div style="min-width:0"><b data-no-i18n>${esc(v.name)}</b> <span class="faint" style="font-size:12px" data-no-i18n>${esc(v.folder)}</span>
        <div style="margin:4px 0"><span class="tag ${v.status === "approved" ? "accent" : v.status === "pending" ? "gold" : "warn"}">${esc(STATUS_TEXT[v.status] || v.status)}</span></div>
        ${reps.map((r) => `<div class="faint" style="font-size:12.5px; margin:4px 0">${r.reason === "copyright"
          ? `<span>A copyright notice from</span> <b data-no-i18n>${esc(r.signature)}</b> (<span data-no-i18n>${esc(r.contact)}</span>), <span>who says this work is copied:</span> <span data-no-i18n>${esc(r.work)}</span>${r.details ? ` — <span data-no-i18n>${esc(r.details)}</span>` : ""}`
          : `<span>Reported:</span> <span>${esc(reasonName(r.reason))}</span>`}${r.counter ? ` · <span class="tag accent">Counter-notice sent: an admin will decide.</span>` : ""}${r.outcome ? ` · <span class="tag">${esc(OUTCOME[r.outcome] || r.outcome)}</span>` : ""}
          ${r.reason === "copyright" && !r.counter && !r.outcome ? `<div><button type="button" class="btn tiny" data-cv="counter" data-id="${v.id}" data-report="${r.id}">Send a counter-notice</button> <span class="faint">You can answer with a counter-notice if you believe it was hidden by mistake.</span></div>` : ""}</div>`).join("")}</div>
      <div>${["withdrawn", "removed"].includes(v.status) ? "" : `<button type="button" class="btn ghost tiny" data-cv="withdraw" data-id="${v.id}">Withdraw</button>`}</div></div>`;
  }
  function adminRow(v) {
    return `<div class="dl-item cv-adm" data-cvitem="${v.id}"><div style="min-width:0"><b data-no-i18n>${esc(v.name)}</b> <span class="faint" style="font-size:12px" data-no-i18n>${esc(v.folder)} · ${esc(v.uploader)}</span>
        <div style="margin:4px 0"><span class="tag warn">${esc(STATUS_TEXT[v.status] || v.status)}</span> <span class="faint" style="font-size:12px"><span>Strikes (copyright removals)</span>: ${v.strikes || 0}</span></div>
        ${(v.reports || []).map((r) => `<div class="faint" style="font-size:12.5px; margin:4px 0"><b>${esc(reasonName(r.reason))}</b> <span data-no-i18n>${esc(r.reporter)}</span>${r.outcome ? ` · <span>${esc(OUTCOME[r.outcome] || r.outcome)}</span>` : ""}
          ${r.reason === "copyright" ? `<div data-no-i18n>${esc(r.signature)} &lt;${esc(r.contact)}&gt;: ${esc(r.work)}</div>` : ""}${r.details ? `<div data-no-i18n>${esc(r.details)}</div>` : ""}
          ${r.counter ? `<div><span>The uploader's counter-notice:</span> <span data-no-i18n>${esc(r.counter.body)} (${esc(r.counter.name)}, ${esc(r.counter.contact)})</span></div>` : ""}</div>`).join("")}
        <input type="text" class="cv-note" data-cvnote="${v.id}" maxlength="300" placeholder="Note (optional)" style="width:100%; margin-top:4px"></div>
      <div class="row" style="gap:6px; align-items:flex-start"><button type="button" class="btn tiny" data-cv="admin" data-act="restore" data-id="${v.id}">Restore</button><button type="button" class="btn ghost tiny" data-cv="admin" data-act="hide" data-id="${v.id}">Hide</button><button type="button" class="btn ghost tiny" data-cv="admin" data-act="remove" data-id="${v.id}">Remove</button></div></div>`;
  }

  // ---- loading ----
  let modsAsked = 0;
  const retryMods = () => { st.modsError = ""; refresh(); return loadMods(); };
  async function loadMods() {
    if (!window.Api || !Api.cvMods || !signedIn()) return;
    const n = ++modsAsked;
    const r = await H.askList(Api.cvMods(st.modSearch), "mods");
    if (n !== modsAsked) return;  // (a later search is under way: its answer is the one shown)
    st.modsError = r.ok ? "" : r.error || "No answer.";
    if (r.ok) { st.mods = r.mods.filter((m) => !m.old); S().vaultAdmin = !!r.admin; }  // (TODO 309: the newest version only)
    if (S().view === "mods") refresh();
    if (S().view === "mods" || S().view === "maps") loadModPreviews();
  }
  // (vault5, 0.22.3) the mod cards' pictures: the same preview the map cards use (maps and mods share one id space in the vault)
  async function loadModPreviews() {
    if (!window.Api || !Api.vaultMapPreview) return;
    for (const v of (st.mods || []).filter((x) => x.preview && !(x.id in st.modPreviews))) {
      st.modPreviews[v.id] = "";
      try {
        const p = await Api.vaultMapPreview(v.id);
        if (p && p.url) { st.modPreviews[v.id] = p.url; if (S().view === "mods") refresh(); }
      } catch { /* a card with no picture stays as it is */ }
    }
  }
  async function loadMine() {
    if (!window.Api || !Api.cvMine || !signedIn()) return;
    const r = await Api.cvMine().catch((e) => ({ ok: false, error: String(e) }));
    st.mineError = r.ok ? "" : r.error || "No answer.";
    if (r.ok) st.mine = r.items;
    if (r.ok && r.admin) S().vaultAdmin = true;   // (the server says it here too: the lists may not have answered yet)
    st.mineTried = true;
    if (S().vaultAdmin && Api.cvAdmin) {
      const a = await Api.cvAdmin("reports", {}).catch((e) => ({ ok: false, error: String(e) }));
      if (a.ok) st.admin = a.items;
    }
    if (S().view === "maps" || S().view === "mods") refresh();
  }
  // (called by app.js when a vault tab opens)
  function enter(tab) {
    loadStatus();
    if (tab === "cmods") { loadMods(); }
    else if (st.mods) loadModPreviews();
    loadMine();
  }

  // ---- a modal of our own ----
  function modal(id, html, cls) {
    let d = document.getElementById(id);
    if (d) d.remove();
    d = document.createElement("dialog");
    d.id = id;
    d.className = cls || "";
    d.innerHTML = `<form method="dialog" class="dlg">${html}</form>`;
    document.body.appendChild(d);
    d.addEventListener("close", () => d.remove());
    d.showModal();
    return d;
  }
  const closeModal = (id) => { const d = document.getElementById(id); if (d) { try { d.close(); } catch { d.remove(); } } };

  // ---- the terms' text (ui/legal), as the page's language: simple Markdown (headings, lists, paragraphs, bold) ----
  function mdToHtml(md) {
    const lines = String(md).replace(/\r/g, "").split("\n");
    const inline = (t) => esc(t).replace(/\*\*(.+?)\*\*/g, "<b>$1</b>");
    let out = "", list = false;
    for (const raw of lines) {
      const l = raw.trimEnd();
      const li = /^- (.*)$/.exec(l);
      if (li) { if (!list) { out += "<ul>"; list = true; } out += `<li>${inline(li[1])}</li>`; continue; }
      if (list) { out += "</ul>"; list = false; }
      if (!l) continue;
      if (l.startsWith("## ")) out += `<h3>${inline(l.slice(3))}</h3>`;
      else if (l.startsWith("# ")) out += `<h2>${inline(l.slice(2))}</h2>`;
      else out += `<p>${inline(l)}</p>`;
    }
    return out + (list ? "</ul>" : "");
  }
  // The designated agent for copyright notices, as one line: its facts come from the launcher (cv_info.agent), in one place
  function agentLine(ru) {
    const a = info().agent || {};
    return ru
      ? `${a.title === "Developer" ? "Разработчик" : a.title || ""}, ${a.org || ""}, e-mail ${a.email || info().email || ""}, Бюро авторских прав США (U.S. Copyright Office) ${a.registration || ""}`
      : `${a.title || ""}, ${a.org || ""}, e-mail ${a.email || info().email || ""}, U.S. Copyright Office ${a.registration || ""}`;
  }
  async function showTerms() {
    const ru = window.I18N && I18N.lang === "ru";
    const file = `legal/vault-terms-${info().terms_version}${ru ? ".ru" : ""}.md`;
    const d = modal("cvTermsDialog", `<h2>Upload terms</h2><p class="faint" style="font-size:12.5px"><span>Version</span> ${esc(info().terms_version)} · <span>Draft: not yet reviewed by a lawyer.</span></p><div class="cv-terms-text" data-no-i18n style="max-height:60vh; overflow:auto; font-size:13px; line-height:1.5; padding-right:8px">…</div>
      <div class="dlg-actions" style="margin-top:12px"><button class="btn primary" autofocus>Close</button></div>`, "report");
    try {
      const r = await fetch(file);
      const text = r.ok ? await r.text() : "";
      d.querySelector(".cv-terms-text").innerHTML = mdToHtml(text.replace(/\{\{AGENT\}\}/g, agentLine(ru))) || "<p>The terms' text could not be read.</p>";
    } catch (e) { d.querySelector(".cv-terms-text").textContent = "The terms' text could not be read."; }
  }

  // ---- the Report window ----
  function reportDialog(id) {
    const v = findItem(id) || {};
    const i = info();
    const d = modal("cvReportDialog", `<h2>Report this</h2><p class="muted" style="margin:0 0 8px"><b data-no-i18n>${esc(v.name || "")}</b></p>
      <div class="share-grid"><label class="lbl" for="cvReason">Why are you reporting it?</label><select id="cvReason">${REASONS.map(([k, t]) => `<option value="${k}">${esc(t)}</option>`).join("")}</select>
        <label class="lbl" for="cvDetails">What is wrong (a few words)</label><textarea id="cvDetails" maxlength="2000" rows="3" data-no-i18n></textarea></div>
      <div id="cvCopyright" style="display:none; margin-top:10px"><div class="share-grid">
        <label class="lbl" for="cvWork">The work you say is copied: its name, and where the original is</label><input type="text" id="cvWork" maxlength="500" data-no-i18n>
        <label class="lbl" for="cvContact">Your e-mail address (the uploader and the admins can answer you)</label><input type="text" id="cvContact" maxlength="120" data-no-i18n>
        <label class="lbl" for="cvSign">Your full name, typed, as your signature</label><input type="text" id="cvSign" maxlength="100" data-no-i18n></div>
        <label class="gen-check"><input type="checkbox" id="cvGood"> <span>I believe in good faith that this use is not authorised by the owner, the owner's agent or the law.</span></label>
        <label class="gen-check"><input type="checkbox" id="cvAuth"> <span>The information in this notice is accurate, and I am the owner of the work or authorised to act for the owner.</span></label></div>
      <p class="faint" style="font-size:12.5px; margin:10px 0 0; line-height:1.5"><span>A copyright notice, with your name and e-mail address, is passed to the uploader. Knowingly false notices can have legal consequences. Copyright, game-file and harmful reports hide the item at once, until an admin has looked at it. You can also write to</span> <span data-no-i18n>${esc(i.email)}</span>.</p>
      <p class="gen-status bad" id="cvReportError" role="status" style="color:var(--warn); min-height:18px; margin:6px 0 0"></p>
      <div class="dlg-actions"><button type="button" class="btn ghost" data-cv="closemodal" data-modal="cvReportDialog">Cancel</button><button type="button" class="btn primary" data-cv="sendreport" data-id="${id}">Send the report</button></div>`, "report");
    const sel = d.querySelector("#cvReason");
    const show = () => { d.querySelector("#cvCopyright").style.display = sel.value === "copyright" ? "block" : "none"; };
    sel.addEventListener("change", show);
    show();
  }
  async function sendReport(id) {
    const d = document.getElementById("cvReportDialog");
    if (!d) return;
    const g = (s) => (d.querySelector(s) || {});
    const reason = g("#cvReason").value;
    const body = { reason, details: g("#cvDetails").value, work: g("#cvWork").value, contact: g("#cvContact").value, signature: g("#cvSign").value, good_faith: !!g("#cvGood").checked, authorised: !!g("#cvAuth").checked };
    const r = await Api.cvReport(id, body).catch((e) => ({ ok: false, error: String(e) }));
    if (!r.ok) { g("#cvReportError").textContent = H.plainError(r.error, "That didn't work."); return; }
    closeModal("cvReportDialog");
    H.toast(r.hidden ? "Reported and hidden for now: an admin will look at it." : "Reported: thank you. An admin will look at it.", 6000);
    loadMods();
    if (H.loadVaultMaps) H.loadVaultMaps();
    refresh();
  }
  const findItem = (id) => [...(st.mods || []), ...(S().vaultMaps || []), ...(st.mine || [])].find((x) => x.id === id);

  // ---- the counter-notice ----
  function counterDialog(id, report) {
    const v = findItem(id) || {};
    modal("cvCounterDialog", `<h2>Counter-notice</h2><p class="muted" style="margin:0 0 8px"><b data-no-i18n>${esc(v.name || "")}</b></p>
      <div class="share-grid"><label class="lbl" for="cvCBody">Why the notice is mistaken</label><textarea id="cvCBody" maxlength="3000" rows="4" data-no-i18n></textarea>
        <label class="lbl" for="cvCName">Your name</label><input type="text" id="cvCName" maxlength="100" data-no-i18n>
        <label class="lbl" for="cvCContact">Your e-mail address</label><input type="text" id="cvCContact" maxlength="120" data-no-i18n></div>
      <label class="gen-check"><input type="checkbox" id="cvCGood"> <span>I believe in good faith that the item was hidden by mistake or misidentification.</span></label>
      <label class="gen-check"><input type="checkbox" id="cvCAcc"> <span>The information in this counter-notice is accurate.</span></label>
      <p class="gen-status bad" id="cvCounterError" role="status" style="color:var(--warn); min-height:18px; margin:6px 0 0"></p>
      <div class="dlg-actions"><button type="button" class="btn ghost" data-cv="closemodal" data-modal="cvCounterDialog">Cancel</button><button type="button" class="btn primary" data-cv="sendcounter" data-id="${id}" data-report="${report}">Send the counter-notice</button></div>`, "report");
  }
  async function sendCounter(id, report) {
    const d = document.getElementById("cvCounterDialog");
    if (!d) return;
    const g = (s) => (d.querySelector(s) || {});
    const body = { report_id: report, body: g("#cvCBody").value, name: g("#cvCName").value, contact: g("#cvCContact").value, good_faith: !!g("#cvCGood").checked, accurate: !!g("#cvCAcc").checked };
    const r = await Api.cvCounter(id, body).catch((e) => ({ ok: false, error: String(e) }));
    if (!r.ok) { g("#cvCounterError").textContent = H.plainError(r.error, "That didn't work."); return; }
    closeModal("cvCounterDialog");
    H.toast("Counter-notice sent: an admin will decide.", 6000);
    loadMine();
  }

  // ---- actions ----
  async function getMod(id, button) {
    if (button) button.disabled = true;
    H.toast("Getting the mod…", 4000);
    const r = await Api.cvModGet(id).catch((e) => ({ ok: false, error: String(e) }));
    if (!r.ok) { if (button) button.disabled = false; return H.toast(H.plainError(r.error, "Not got."), 7000); }
    await H.afterInstall();
    H.toast("Installed: " + r.folder + ". Turn it on in your sim mods.", 6000);
  }
  async function sendMod() {
    const f = st.share;
    if (!(f.author || "").trim()) return H.toast("Name the author.", 3500);
    if (f.permission === "allowed" && (f.note || "").trim().length < 4) return H.toast("Say where its author allows sharing it.", 4000);
    if (!f.terms || !f.rights) return H.toast("Accept the terms and tick that you may share it first.", 3500);
    if (creditMissing(f)) return H.toast("Name the original's author, its licence and a link to its source (or tick that it was made here).", 6000);
    f.busy = true;
    refresh();
    const r = await Api.cvModShare({ folder: f.folder, ours: !!f.ours, author: f.author, permission: f.permission, note: f.note || "", description: f.description || "", licence: f.licence || "", terms: String(info().terms_version), rights: true, credit: creditOf(f) })
      .catch((e) => ({ ok: false, error: String(e) }));
    f.busy = false;
    if (!r.ok) { refresh(); return H.toast(H.plainError(r.error, "Not shared."), 9000); }
    st.share = null;
    H.toast(r.status === "approved" ? "Added: it is in the vault now." : "Shared: it shows in the vault once an admin has looked at it.", 6000);
    loadMods();
    loadMine();
    refresh();
  }
  async function admin(id, act, note) {
    const r = await Api.cvAdmin("action", { id, action: act, note: note || "" }).catch((e) => ({ ok: false, error: String(e) }));
    H.toast(r.ok ? (act === "restore" ? "Restored." : act === "hide" ? "Hidden." : r.strike ? `Removed: a copyright strike (${r.strikes} in all for its uploader).` : "Removed.") : H.plainError(r.error, "That didn't work."), 5000);
    loadMods();
    if (H.loadVaultMaps) H.loadVaultMaps();
    loadMine();
  }
  async function review(id, status) {
    const r = await Api.onlineAdmin("map", { id, status });
    H.toast(r.ok ? (status === "approved" ? "Approved: everyone sees it now." : "Rejected.") : H.plainError(r.error, "That didn't work."), 4000);
    loadMods();
  }

  // ---- the lobby: what it uses that the vault has ----
  const modKey = (x) => ({ kind: "mod", uid: x.uid, version: (x.version != null ? String(x.version) : ""), content: x.content || x.files || "" });  // (which of the two: app.js lobbyHash)
  function listFor(id) {
    if (st.lobby.id !== id) st.lobby = { id, items: [] };
    return st.lobby.items;
  }
  // The lobby's map when this PC lacks it: asked of the vault. "vault" (offered), "taken" (a report took it out), "none".
  // (TODO 253) `want`: the hash of the host's files, "" when his launcher gives none; one in the player's folder with other files is
  // left alone, the host's is fetched beside it. "none" too when the vault's was looked at and is not the host's
  async function lobbyMap(folder, want) {
    const s = S();
    if (!s.online || !s.online.lobby || !Api.cvLookup) return { state: "none" };
    const lobby = s.online.lobby.id;
    want = want || "";
    const row = listFor(lobby).find((x) => x.kind === "map" && x.key === folder);
    if (row && row.want !== want) {  // (the hash came after the map's name, or the host changed his files)
      if (row.run) await row.run;
      if (!(await H.mapLacks(folder))) { row.want = want; return { state: "vault" }; }
      st.lobby.items = st.lobby.items.filter((x) => x !== row);
    }
    const r = await Api.cvLookup({ kind: "map", folder }).catch((e) => ({ ok: false, error: String(e) }));
    if (!r.ok) return { state: "none" };
    const items = listFor(lobby);
    if (r.item) { if (!items.some((x) => x.kind === "map" && x.key === folder)) items.push({ kind: "map", key: folder, want, id: r.item.id, name: r.item.name, uploader: r.item.uploader, bytes: r.item.bytes, state: "offer" }); }
    else if (r.hidden) { if (!items.some((x) => x.kind === "map" && x.key === folder)) items.push({ kind: "map", key: folder, want, name: folder, state: "taken" }); }
    else return { state: "none" };
    refresh();
    maybeAuto();
    return { state: r.item ? "vault" : "taken" };
  }
  const modWant = (x) => String(x.version != null ? x.version : "") + "|" + (x.content || x.files || "");
  // What the notice has for this mod of the lobby, in this version: { state: offer|busy|done|error|taken } or null
  const lobbyItem = (x) => st.lobby.items.find((y) => y.kind === "mod" && y.key === x.uid && y.want === modWant(x)) || null;
  // One of the lobby's mods that this PC lacks, or has in another version or with other files
  // (verHere: a copy of its version is here)
  async function lobbyMod(x, verHere) {
    const s = S();
    if (!s.online || !s.online.lobby || !Api.cvLookup) return { state: "none" };
    const lobby = s.online.lobby.id;
    const ask = (q) => Api.cvLookup(q).catch((e) => ({ ok: false, error: String(e) }));
    let r = await ask(modKey(x)), near = false;
    // (the host put his copy in by hand and the vault has not those files; nothing of that version is here: the vault's own of that
    // version, as before the hash was sent. The game's check at the start decides)
    if (r.ok && !r.item && !r.hidden && x.files && !x.content && !verHere) { r = await ask(Object.assign(modKey(x), { content: "" })); near = true; }
    if (!r.ok) return { state: "none" };
    const items = listFor(lobby);
    // (TODO 245: the lobby's mod is another version now: the row for the one before goes)
    const v = modWant(x), now = (((s.online && s.online.lobby) || {}).setup || {}).mods || [];
    // (the host changed it while the vault was asked: this answer is an old one, the page asks again for what it is now)
    if (!now.some((y) => y.uid === x.uid && modWant(y) === v)) return { state: "old" };
    // (it came, and another version took its place since, from the Vault page for one: offered again)
    const gone = items.findIndex((y) => y.kind === "mod" && y.key === x.uid && y.want === v && y.state === "done" && !H.verHere(x));
    if (gone >= 0) items.splice(gone, 1);
    const old = items.findIndex((y) => y.kind === "mod" && y.key === x.uid && y.want !== v), row = items[old];
    // (the host's hash came after his entry, and it is the same item of the vault: its download goes on, it is not begun again)
    if (row && r.item && row.id === r.item.id && (row.state === "busy" || (row.state === "done" && H.verHere(x)))) { row.want = v; row.near = near; }
    else if (old >= 0) items.splice(old, 1);
    if (r.item) { if (!items.some((y) => y.kind === "mod" && y.key === x.uid)) items.push({ want: v, near, kind: "mod", key: x.uid, id: r.item.id, name: r.item.name, uploader: r.item.uploader, bytes: r.item.bytes, state: "offer" }); }
    else if (r.hidden) { if (!items.some((y) => y.kind === "mod" && y.key === x.uid)) items.push({ want: v, kind: "mod", key: x.uid, name: (x.info && x.info.name) || x.uid, state: "taken" }); }
    else return { state: "none", asked: true };
    refresh();
    maybeAuto();
    return { state: r.item ? "vault" : "taken" };
  }
  const warned = () => ls.get(KEY_WARNED) === "1";
  // (automatic downloads: only what an admin approved for the vault, its SHA-256 checked by the program)
  function maybeAuto() {
    if (!st.auto) return;
    for (const it of st.lobby.items.filter((x) => x.state === "offer")) downloadItem(it);
  }
  function setAuto(on) {
    st.auto = !!on;
    ls.set(KEY_AUTO, st.auto ? "1" : "0");
    if (st.auto) maybeAuto();
  }
  // (TODO 245) One mod at a time: another item waits for the running one, the same item shares its answer. null: while it waited
  // the lobby went on to something else
  let modGet = null;  // { id, run }
  async function getLobbyMod(it) {
    while (modGet && modGet.id !== it.id) await modGet.run;
    if (!st.lobby.items.includes(it)) return null;
    if (!modGet) {
      const g = modGet = { id: it.id };
      g.run = Api.cvModGet(it.id).catch((e) => ({ ok: false, error: String(e) })).then((r) => { modGet = null; return r; });
    }
    return modGet.run;
  }
  function downloadItem(it) {
    if (it.state !== "offer" && it.state !== "error") return null;
    return (it.run = getItem(it));
  }
  async function getItem(it) {
    it.state = "busy";
    refresh();
    const r = await (it.kind === "mod" ? getLobbyMod(it) : Api.vaultMapGet(it.id, it.want).catch((e) => ({ ok: false, error: String(e) })));
    if (!r) return;
    if (r.ok && r.differs) { it.state = "other"; refresh(); H.mapNotInVault(it.key, it.want); return; }  // (TODO 253: the vault's is not the host's)
    if (!r.ok) { it.state = "error"; it.error = H.plainError(r.error, "It didn't come through"); refresh(); return; }
    // ("done" once the page's list has it: until then it is still on its way)
    try { await H.afterInstall(); } finally { it.state = "done"; refresh(); }
  }
  function lobbyNotice() {
    const s = S();
    if (!s.online || !s.online.lobby || st.lobby.id !== s.online.lobby.id || !st.lobby.items.length) return "";
    const items = st.lobby.items;
    const row = (it) => `<div class="cv-row" style="margin:4px 0"><span>This lobby uses</span> <b data-no-i18n>${esc(it.name)}</b> <span class="faint">(<span>${it.kind === "mod" ? "a mod" : "a map"}</span>)</span> <span>from the vault</span>${it.uploader ? ` · <span>Shared by</span> <span data-no-i18n>${esc(it.uploader)}</span>` : ""}.
      ${it.state === "offer" ? `<button type="button" class="btn primary tiny" data-cv="lobbyget" data-key="${esc(it.kind + ":" + it.key)}">Download</button>`
      : it.state === "busy" ? `<span class="tag gold">Downloading…</span>` : it.state === "done" ? `<span class="tag accent">Installed</span>`
      : it.state === "other" ? `<span class="tag warn">The vault's copy of this map is not the host's</span>`
      : it.state === "taken" ? `<span class="tag warn">Taken out of the vault after a report: the host's launcher can't pass it on either.</span>`
      : `<span class="tag warn" data-no-i18n>${esc(it.error || "")}</span> <button type="button" class="btn ghost tiny" data-cv="lobbyget" data-key="${esc(it.kind + ":" + it.key)}">Download</button>`}</div>`;
    const modOffer = items.some((x) => x.kind === "mod" && x.state === "offer") && !warned();
    return `<div class="panel cv-notice" id="cvNotice" role="status" style="margin-bottom:12px; border-color:var(--cyan-2)"><div class="panel-body" style="padding:10px 14px">
      ${items.map(row).join("")}
      ${modOffer ? `<p class="faint" style="font-size:12.5px; margin:6px 0">Mods run code on your computer. Download only mods from people you trust. This note is shown until you have downloaded one.</p>` : ""}
      <label class="gen-check" style="margin:6px 0 0"><input type="checkbox" id="cvAuto" data-cv-auto="1" ${st.auto ? "checked" : ""}> <span>Download missing maps and mods automatically</span></label></div></div>`;
  }

  // ---- the clicks and fields of everything drawn here ----
  function onClick(e) {
    if (!H) return;
    const t = e.target.closest && e.target.closest("[data-cv], [data-cv-licence], [data-cv-perm]");
    if (!t) return;
    if (t.dataset.cvLicence !== undefined) { const f = formFor(t.dataset.cvFor); if (f) { f.licence = t.dataset.cvLicence; refresh(); } return; }
    if (t.dataset.cvPerm !== undefined) { if (st.share) { st.share.permission = t.dataset.cvPerm; refresh(); } return; }
    const id = +t.dataset.id;
    switch (t.dataset.cv) {
      case "terms": e.preventDefault(); return showTerms();
      case "copylink": e.preventDefault(); try { navigator.clipboard.writeText(t.dataset.url || ""); H.toast("Copied.", 2000); } catch (x) { /* the link is shown as text too */ } return;
      case "report": e.preventDefault(); return reportDialog(id);
      case "sendreport": e.preventDefault(); return sendReport(id);
      case "counter": e.preventDefault(); return counterDialog(id, +t.dataset.report);
      case "sendcounter": e.preventDefault(); return sendCounter(id, +t.dataset.report);
      case "closemodal": e.preventDefault(); return closeModal(t.dataset.modal);
      case "getmod": return getMod(id, t);
      case "approve": return review(id, t.dataset.status);
      case "sharemod": {
        const m = (S().mods || []).find((x) => x.uid === t.dataset.uid);
        if (!m) return;
        const folder = String((ownCopy(m) || {}).path || m.folder || "").split(/[\\/]/).filter(Boolean).pop() || "";
        st.share = { uid: m.uid, folder, ours: !!(ownCopy(m) || {}).ours, author: m.author || (S().online && S().online.user) || "", permission: "author", note: "", description: "", licence: "", terms: false, rights: false, busy: false };
        return refresh();
      }
      case "cancelmod": st.share = null; return refresh();
      case "sendmod": return sendMod();
      case "withdraw": return Api.cvWithdraw(id).then((r) => { H.toast(r.ok ? "You took it out of the vault" : H.plainError(r.error, "That didn't work."), 4000); loadMine(); loadMods(); if (H.loadVaultMaps) H.loadVaultMaps(); });
      case "admin": { const n = document.querySelector(`[data-cvnote="${id}"]`); return admin(id, t.dataset.act, n ? n.value : ""); }
      case "lobbyget": {
        const [kind, ...rest] = t.dataset.key.split(":");
        const it = st.lobby.items.find((x) => x.kind === kind && x.key === rest.join(":"));
        if (!it) return;
        if (it.kind === "mod" && !warned()) ls.set(KEY_WARNED, "1");
        return downloadItem(it);
      }
      default:
    }
  }
  function onInput(e) {
    const t = e.target;
    if (!H || !t || !t.dataset) return;
    if (t.id === "cvModSearch") { st.modSearch = t.value; clearTimeout(onInput.h); onInput.h = setTimeout(loadMods, 250); return; }
    if (t.dataset.cvField && t.type !== "checkbox") { const f = formFor(t.dataset.cvFor); if (f) f[t.dataset.cvField] = t.value; }
  }
  function onChange(e) {
    const t = e.target;
    if (!H || !t || !t.dataset) return;
    if (t.id === "cvModKind") { st.modKind = t.value; refresh(); return; }
    if (t.dataset.cvField && t.type === "checkbox") { const f = formFor(t.dataset.cvFor); if (f) { f[t.dataset.cvField] = t.checked; refresh(); } return; }
    if (t.dataset.cvAuto) setAuto(t.checked);
  }

  return { init, creditBlock, WORDS, PATTERNS, canShare, soonLine, introMaps, creditMissing, creditOf, loadStatus, termsVersion: () => String(info().terms_version), shareBlock, sharedLine, reportButton, statusTag, modsView, panels, enter, retryMods, lobbyMap, lobbyMod, lobbyItem, lobbyNotice, loadMine, reasonName, mdToHtml, state: st };
})();
