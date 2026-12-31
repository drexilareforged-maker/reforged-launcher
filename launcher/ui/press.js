// A press on a button and the page's own redraws (a reported fault, 2026-12-29: buttons "sometimes don't respond on the first click").
// The page is drawn by writing its parts anew: the lobby's bottom bar once a second, a page when a field is left or an answer comes. One such
// drawing between a mouse button going down and coming up takes the pressed button away and puts a new one in its place, and the browser then
// sends no click at all. So while a press is on, no part of the page is drawn: it is noted, and drawn as soon as the click was dealt with.
//   Press.hold(draw, arg): true while a press is on: the drawing function returns at once, and is called later with arg (an arg that is
//     true once stays true). Every function that writes a part of the page anew begins with it.
// Not held: a press in a text field, a list or a slider (they draw while they are used) and on the Map Maker's map. Never longer than LIMIT.
window.Press = (() => {
  const LIMIT = 5000;
  const FREE = "input:not([type=checkbox]):not([type=radio]):not([type=button]):not([type=submit]), select, textarea, #mmStage";
  const waiting = new Map();
  let on = false, stop = 0;
  function begin() {
    on = true;
    clearTimeout(stop);
    stop = setTimeout(end, LIMIT);
  }
  function end() {
    clearTimeout(stop);
    on = false;
    const list = [...waiting];
    waiting.clear();
    for (const [draw, arg] of list) try { draw(arg); } catch (e) { setTimeout(() => { throw e; }); }  // (one that fails doesn't keep the others)
  }
  // (the click comes in the same turn as the mouse button's release, a finger's a little later: what waits is drawn after it)
  const soon = (ms) => { if (on) { clearTimeout(stop); stop = setTimeout(end, ms); } };
  const el = (e) => (e.target && e.target.closest ? e.target : null);
  window.addEventListener("pointerdown", (e) => { const t = el(e); if (e.button === 0 && t && !t.closest(FREE)) begin(); }, true);
  window.addEventListener("pointerup", (e) => soon(e.pointerType === "mouse" ? 0 : 120), true);
  window.addEventListener("pointercancel", () => soon(0), true);
  window.addEventListener("pointermove", (e) => { if (on && e.pointerType === "mouse" && !e.buttons) soon(0); }, true);  // (let go outside, or on a scroll bar)
  window.addEventListener("blur", () => soon(0));
  // (the space bar presses a button when it comes up)
  window.addEventListener("keydown", (e) => { const t = el(e); if (e.key === " " && !e.repeat && t && t.closest("button, summary, input[type=checkbox], input[type=radio]")) begin(); }, true);
  window.addEventListener("keyup", (e) => { if (e.key === " ") soon(0); }, true);
  // (what the click itself draws is drawn at once)
  window.addEventListener("click", (e) => { if (on && e.isTrusted) { on = false; clearTimeout(stop); stop = setTimeout(end, 0); } }, true);
  return {
    hold(draw, arg) {
      if (!on) { waiting.delete(draw); return false; }
      waiting.set(draw, waiting.get(draw) || arg);
      return true;
    },
  };
})();
