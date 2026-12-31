// Notification sounds (TODO 302, a player's wish, 2026-12-30): short soft tones the page makes itself (Web Audio), one for each kind; no
// sound file, nothing from a game. Off until the player switches them on. Kept in this PC's launcher storage (sc64.sounds).
//   app.js says what happened: Sounds.say(kind, key), and Sounds.lobby(o) with each look at this player's lobby. What is muted, a
//   chat whose bell is off, a chat being read: app.js does not say those.
//   A sound comes once for one thing (its key), and one kind not again within a few seconds: ten messages at once are one sound.
//   While a game runs nothing sounds, but an invitation if the player chose that.
window.Sounds = (() => {
  const KINDS = [
    ["full", "The lobby is full", "Or, in a lobby that starts by itself, the time to press Ready"],
    ["message", "A private message", ""],
    ["name", "My name in a chat", ""],
    ["invite", "An invitation to a lobby", ""],
    ["start", "The game starts", ""],
  ];
  // each tone: [starts after s, Hz, lasts s, loudness 0..1]
  const TONES = {
    full: [[0, 523.25, 0.3, 0.8], [0.13, 659.25, 0.3, 0.8], [0.26, 783.99, 0.55, 1]],
    message: [[0, 880, 0.18, 0.7], [0.09, 1174.66, 0.3, 0.7]],
    name: [[0, 987.77, 0.2, 0.8], [0.18, 987.77, 0.34, 0.8]],
    invite: [[0, 587.33, 0.25, 0.9], [0.16, 783.99, 0.25, 0.9], [0.42, 587.33, 0.25, 0.9], [0.58, 783.99, 0.5, 0.9]],
    start: [[0, 196, 0.5, 1], [0.2, 293.66, 0.5, 1], [0.4, 392, 0.8, 1]],
  };
  const GAP = { full: 10000, message: 4000, name: 4000, invite: 3000, start: 30000 };
  const get = () => { try { return JSON.parse(localStorage.getItem("sc64.sounds")) || {}; } catch { return {}; } };
  const kept = get();
  const st = { on: kept.on === true, volume: Number.isFinite(kept.volume) ? Math.max(5, Math.min(100, kept.volume)) : 50, inGame: kept.inGame === true, kinds: {} };
  for (const [k] of KINDS) st.kinds[k] = !(kept.kinds && kept.kinds[k] === false);
  const save = () => { try { localStorage.setItem("sc64.sounds", JSON.stringify(st)); } catch { /* private mode */ } };

  // ---- making a sound ----
  let ctx = null, busyTo = 0;
  async function play(kind) {
    const C = window.AudioContext || window.webkitAudioContext;
    if (!C || !TONES[kind]) return false;
    try {
      ctx = ctx || new C();
      if (ctx.state !== "running") {
        // (a web view that wants a click first: this sound is left out, not kept to come out of nowhere later)
        await Promise.race([ctx.resume(), new Promise((r) => setTimeout(r, 400))]);
        if (ctx.state !== "running") return false;
      }
      const at = Math.max(ctx.currentTime + 0.02, busyTo);  // (two kinds at once: one after the other)
      if (at - ctx.currentTime > 3) return false;
      const loud = 0.4 * (st.volume / 100) ** 2;  // (the ear's steps, not the number's)
      for (const [after, hz, long, part] of TONES[kind]) {
        const o = ctx.createOscillator(), g = ctx.createGain(), t = at + after;
        o.type = "triangle";
        o.frequency.value = hz;
        g.gain.setValueAtTime(0, t);
        g.gain.linearRampToValueAtTime(loud * part, t + 0.015);
        g.gain.exponentialRampToValueAtTime(0.0001, t + long);
        o.connect(g).connect(ctx.destination);
        o.start(t);
        o.stop(t + long + 0.02);
        busyTo = Math.max(busyTo, t + long);
      }
      return true;
    } catch { return false; }
  }

  // ---- when ----
  const last = {}, seen = new Set();
  let inBattle = () => false;  // (app.js: does a game run on this PC now?)
  async function say(kind, key) {
    if (!st.on || !st.kinds[kind]) return false;
    if (key !== undefined) {
      const k = kind + "|" + key;
      if (seen.has(k)) return false;
      seen.add(k);
      if (seen.size > 500) seen.delete(seen.values().next().value);
    }
    if (Date.now() - (last[kind] || 0) < GAP[kind]) return false;
    const before = last[kind];
    last[kind] = Date.now();
    if (!(kind === "invite" && st.inGame) && await Promise.resolve(inBattle(kind)).catch(() => false)) { last[kind] = before; return false; }
    return play(kind);
  }

  // Each look at this player's own lobby. Full: no start is open any more, and a player's coming did it (not the host's own hand: a
  // start closed, a computer player set). Starts: this lobby's start begins while this launcher is in it.
  let was = null;
  function lobby(o) {
    const l = o && o.member && o.lobby;
    if (!l || !l.setup || !Array.isArray(l.setup.slots)) { was = null; return; }
    const slots = l.setup.slots, people = slots.filter((x) => x.kind === "player").length;
    const a = !l.starting && l.auto;
    const now = { id: l.id, people, full: people > 1 && !slots.some((x) => x.kind === "open"), going: !!(o.running || l.starting || l.in_game), ready: !!(a && (a.ready_in != null || a.go_in != null)) };
    const b = was;
    was = now;
    if (!b || b.id !== now.id) return;  // (just come in: what is there is seen)
    if (now.going) { if (!b.going) say("start"); return; }
    if (b.going) return;  // (a start that was called off)
    if ((now.full && !b.full && now.people > b.people) || (now.ready && !b.ready)) say("full");
  }

  // ---- Settings > Notification sounds ----
  function panel() {
    const box = (id, on, text, note, off) => `<label class="gen-check snd-row"><input type="checkbox" data-snd="${id}" ${on ? "checked" : ""} ${off ? "disabled" : ""}> <span>${text}${note ? `<br><span class="faint">${note}</span>` : ""}</span></label>`;
    return `<div class="panel" id="soundPanel"><div class="panel-head"><span class="panel-title">Notification sounds</span></div><div class="panel-body">
      ${box("on", st.on, "Play sounds")}
      <div class="snd-vol"><label class="lbl" for="sndVol">Loudness</label><input type="range" id="sndVol" min="5" max="100" step="5" value="${st.volume}" ${st.on ? "" : "disabled"}><span id="sndVolNow" data-no-i18n>${st.volume} %</span></div>
      <div class="snd-kinds">${KINDS.map(([k, t, note]) => `<div class="snd-kind">${box(k, st.kinds[k], t, note, !st.on)}<button type="button" class="btn ghost tiny" data-sndtry="${k}">Try it</button></div>`).join("")}
      ${box("inGame", st.inGame, "Invitations also while a game runs", "", !st.on || !st.kinds.invite)}</div>
      <p class="faint" style="font-size:12.5px; margin:10px 0 0">Everything else is silent while a game runs. Players you muted and chats whose bell is off stay silent.</p></div></div>`;
  }
  function tick(id, on) {
    if (id === "on" || id === "inGame") st[id] = on;
    else if (id in st.kinds) st.kinds[id] = on;
    save();
  }
  // (the settings backup: what is kept, and a backup's put in its place; what it doesn't name stays)
  const copy = () => ({ on: st.on, volume: st.volume, inGame: st.inGame, kinds: Object.assign({}, st.kinds) });
  function take(b) {
    for (const k of ["on", "inGame"]) if (typeof b[k] === "boolean") st[k] = b[k];
    if (Number.isFinite(b.volume)) st.volume = Math.max(5, Math.min(100, b.volume));
    for (const k of Object.keys(st.kinds)) if (b.kinds && typeof b.kinds[k] === "boolean") st.kinds[k] = b.kinds[k];
    save();
  }
  function volume(v, done) { st.volume = Math.max(5, Math.min(100, +v || 50)); if (done) save(); }
  return { KINDS, TONES, state: st, say, lobby, play, panel, tick, volume, kept: copy, take, battle: (f) => { inBattle = f; } };
})();
