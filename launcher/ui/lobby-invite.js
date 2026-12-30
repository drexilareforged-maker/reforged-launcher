// An invitation to a lobby (launcher, TODO 273): pure functions, no page. It is an ordinary private message, so the server needs
// nothing new and an older launcher shows a sentence that says where to go. This launcher reads it back: only a line written exactly
// so is an invitation, and all that is taken from it is the lobby's number, or a locked lobby's code (their form checked). The name
// in it is for older launchers: the page shows the one the server gives (app.js inviteCheck).
window.LobbyInvite = (() => {
  // (the "L" keeps the server's word filter, which reads digits as letters, from putting stars in place of a number like 455)
  const RE = /^(?:Come and play in my lobby|Заходи ко мне в лобби) “[^“”]{1,40}”: (?:Multiplayer, Custom games|Multiplayer, its code is ([A-HJKMNP-Z2-9]{6})|«Сетевая игра», «Пользовательские игры»|«Сетевая игра», код ([A-HJKMNP-Z2-9]{6})) \[L([1-9][0-9]{0,8})\]$/;
  function text(lobby, lang) {
    const name = String(lobby.name || "").replace(/[“”\u0000-\u001f]/g, "").trim().slice(0, 40).trim() || "Reforged";
    const code = lobby.locked ? lobby.code : "";
    return lang === "ru" ? `Заходи ко мне в лобби “${name}”: «Сетевая игра», ${code ? "код " + code : "«Пользовательские игры»"} [L${lobby.id}]`
      : `Come and play in my lobby “${name}”: Multiplayer, ${code ? "its code is " + code : "Custom games"} [L${lobby.id}]`;
  }
  // -> { id, code } (code "" for an open lobby), or null
  function parse(s) {
    const m = RE.exec(typeof s === "string" ? s : "");
    return m ? { id: +m[3], code: m[1] || m[2] || "" } : null;
  }
  return { text, parse };
})();
