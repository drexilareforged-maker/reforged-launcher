// Static data for the launcher UI. Keys and values are the ones the engine's session file takes
// (FA-Remaster: sim/session.h SessionFromGameConfig; the original game's own lobby options, and ours in
// ui/data/stock/hook/lua/ui/lobby/lobbyOptions.lua). Since 2026-12-01 the game plays on the original game's own scripts
// alone, with our own layer on top (the maintainer's decision).
// Status: written 2026-11-27.

// M28AI by maudlin27, built into the game (the game's mods/M28AI-Reforged; CC BY-NC-SA 4.0, changed only to fit Reforged). Everything the
// pages know of it is here: the game build that first has it, its eighteen AIs, its options and its mod's uid.
window.M28 = (() => {
  // the game build that first has it, "ui-108": an older game does not know the keys (app.js m28Else says who plays such a seat there)
  const SINCE = 108;
  // the game build from which online lobbies offer it (0: Skirmish alone)
  const ONLINE_SINCE = 108;
  // the game adds the AI as a mod by itself when an army plays it: this uid is then in the game and in its replay (shared/sc64-replay leaves it
  // out of a replay's mods: nobody has to have it, or can turn it on)
  const UID = "7b0d2c54-1f7e-4c1b-9a35-m28reforged332";
  // (a player's own copy of M28AI, any version of it)
  const OWN_UID = /^fnewm028-/i;
  const CREDIT = "M28AI by maudlin27, CC BY-NC-SA 4.0, changed for Reforged.";
  // [key, name, what it does]. The name goes to the game as the army's name, in every language, and M28 looks for "AI: M28" or "AIx: M28" in
  // it: never translated (ru.json has each as it is)
  const FORMS = [
    ["m28ai", "M28", "Adapts to the map and the enemy and controls its units closely."],
    ["m28aie", "M28 Easy", "The same economy, with most of the close control of units switched off."],
    ["m28aiair", "M28 Air", "Prefers aircraft to land units."],
    ["m28ailand", "M28 Land", "Prefers land units to aircraft."],
    ["m28airush", "M28 Rush", "Prefers many land units of low tech."],
    ["m28aitech", "M28 Tech", "Tries to win by higher technology."],
    ["m28aiturtle", "M28 Turtle", "Prefers point defences and a strong base."],
    ["m28ainavy", "M28 Navy", "Prefers ships to land units and aircraft."],
    ["m28airandom", "M28 Random", "Takes one of the forms by chance when the game starts."],
  ];
  const row = (key, name, group, text) => ({ key, name, group, since: SINCE, onlineSince: ONLINE_SINCE || Infinity, help: `${text} ${CREDIT}` });
  const fair = FORMS.map(([k, n, t]) => row(k, `AI: ${n}`, "M28", t));
  const cheating = FORMS.map(([k, n, t]) => row(`${k}cheat`, `AIx: ${n}`, "M28, cheating", `${t} With twice the income and build speed.`));

  // Its game options, M28's own keys, values and defaults. Shown, and sent, only while a slot has an M28 AI; in Vanilla too. They go as text;
  // the game gives each the type M28 expects. The names are those of the game's own lobby (its ui/help/tooltips.lua). Not offered: the bonus
  // the cheating ones begin with (2.0, by the game's own rules) and what belongs to campaigns; the game sets those by itself. The three of
  // the bonus (how it changes as the game goes on) are there only while a slot has a cheating M28; of M28's 96 limits a choice.
  const opt = (key, label, def, values, help, needsAI = "m28*") => ({ key, label, group: "M28", def, since: SINCE, needsAI, help, values });
  const cheats = cheating.map((a) => a.key);
  const yesNo = [["1", "Yes"], ["2", "No"]];
  const micro = [["1", "Yes, no limit"], ["3", "One unit at a time"], ["4", "Two units at a time"], ["5", "Three units at a time"], ["2", "No"]];
  const plain = (list) => list.split(" ").map((v) => [v, v]);
  const options = [
    opt("M28Aggression", "M28: Enemy strength estimate", "1.0",
      [["0.1", "0.1 (attacks sooner)"]].concat(plain("0.2 0.3 0.4 0.5 0.6 0.7 0.8 0.9"), [["1.0", "1.0 (standard)"]], plain("1.1 1.2 1.3 1.4 1.5 1.6 1.7 1.8 1.9 2.0 2.5 3.0 4.0"), [["5.0", "5.0 (attacks later)"]]),
      "How strong M28 believes enemy units to be. Below 1.0 it attacks sooner, above 1.0 later."),
    opt("M28TimeBetweenOrders", "M28: Time between orders", "1.0",
      [["1.0", "1 second (standard)"]].concat("1.1 1.2 1.3 1.4 1.5 2.0 2.5 3.0 3.5 4.0 5.0 6.0 7.0 8.0 9.0 10.0".split(" ").map((v) => [v, `${v.replace(/\.0$/, "")} seconds`])),
      "The shortest time between two orders to most units. Higher makes M28 weaker."),
    opt("M28DodgeMicro", "M28: Dodging", "1", micro, "Whether M28 steps aside from slow shots and bombs, and with how many units at once. The Easy form never does."),
    opt("M28HoverMicro", "M28: Aircraft control", "1", micro, "Whether M28 slows aircraft down to use them better, and how many at once. The Easy form never does."),
    opt("M28PrioritiseBPs", "M28: Prefers strongest units", "1", yesNo, "Yes: M28 prefers the units it rates strongest. No: it builds a greater variety."),
    opt("M28Teammate", "M28: Helps teammates", "1", yesNo, "Whether M28 helps allied players, for example with experimentals and by giving them units and extractors."),
    opt("M28CPUPerformance", "M28: Simpler calculations", "2", [["2", "No"], ["1", "Yes"]], "Yes: M28 needs less of the processor and plays weaker."),
    opt("M28OvwR", "M28: Bonus change", "0.0",
      plain("-0.5 -0.4 -0.3 -0.2 -0.1 -0.05 -0.02 -0.01").concat([["0.0", "0.0 (never)"]], "0.01 0.02 0.05 0.1 0.2 0.3 0.4 0.5".split(" ").map((v) => [v, `+${v}`])),
      "How much the income and build speed bonus of the cheating AIs changes at every step. It begins at 2.0; with 0.0 it stays there.", cheats),
    opt("M28OvwT", "M28: Bonus change interval", "15",
      [["0.5", "30 seconds"], ["1", "1 minute"]].concat("2 3 4 5 6 8 10 12 15 20 25 30 40 50 60".split(" ").map((v) => [v, `${v} minutes`])),
      "The time between two changes of that bonus.", cheats),
    opt("M28OvwC", "M28: Bonus limit", "1.5",
      plain("0.5 0.8 1.0 1.2 1.5 1.8 2.0 2.2 2.5 3.0 3.5 4.0 5.0 6.0 8.0 10.0"),
      "The bonus at which the changes stop. For a bonus that rises, choose more than 2.0: with less it never changes.", cheats),
  ];
  const is = (key) => /^m28/.test(String(key || ""));
  return { SINCE, ONLINE_SINCE, UID, OWN_UID, CREDIT, fair, cheating, options, is };
})();

// THE NUMBER for Survival Surprises and Survival Enemy News: the first game build that knows them, the one after ui-108. If they go out with a
// later build, change it here only.
window.SURVIVAL_NEWS_SINCE = 109;

window.LAUNCHER_DATA = {
  // (the name: "Reforged"; one place to change it. Unofficial and fan-made, said wherever it shows)
  appName: "Reforged",
  appTagline: "Unofficial · Fan-made",

  factions: [
    { id: 1, key: "uef", name: "UEF", color: "#2f6fe0" },
    { id: 2, key: "aeon", name: "Aeon", color: "#3fbf5a" },
    { id: 3, key: "cybran", name: "Cybran", color: "#e0343a" },
    { id: 4, key: "seraphim", name: "Seraphim", color: "#d9a92b" },
    { id: 0, key: "random", name: "Random", color: "#8a94a6" },
  ],

  // The army colours, 1-based: the original game's ten in its own order (its /lua/GameColors.lua ArmyColors), then our
  // ten (2026-12-01; the fork's ui/data/reforged/colors.lua, which our hook adds to the game's lists). A session's
  // ArmyColor / PlayerColor is an index into them; the server allows as many (server/src/setup.rs COLORS).
  colors: [
    "#e80a0a", "#006400", "#131cd3", "#daa520", "#a7a7a7", "#2f4f4f", "#202020", "#4d0505", "#2e8b57", "#8a2be2",
    "#f07818", "#20b8e0", "#e040a0", "#f0e040", "#f4f4f4", "#8b5a2b", "#8ce03c", "#1a2a6c", "#188c8c", "#b48ce8",
  ],
  // (TODO 192, 0.23.16) Colours no player is offered any more, by number: 7, black (nothing can be seen on it). It keeps its place in the
  // list, because saved setups, replays, older launchers and the game count by it: whoever has it is shown with it.
  colorsOut: [7],

  // AIPersonality keys: the Reforged AI, ours (the fork's ui/data/reforged/ai.lua; Extreme is in its code, not
  // offered), then the original game's own AIs (its own keys: every game build plays them). The classic ones were
  // listed from ui-29 to ui-30, out from launcher 0.11.0 (by request) and back from launcher 0.14.0 (by
  // request: the game's classic AIs offered again). since: the game build that has the AI.
  // out (launcher 0.16.5, game ui-48: the Reforged AI out for now, by request,
  // while long games crashed; it comes back once fixed): not offered; kept so that old
  // games and lobbies still name it, and `now` is the game's own AI that plays such a seat (the game build does the same
  // for any launcher). Take `out` away to offer it again.
  // (launcher 0.17.0, game ui-51: the Reforged AI back. since 51: game builds ui-48 to ui-50 play the game's own AI in
  // its seats, so it is offered from ui-51 on)
  ais: [
    { key: "reforged_novice", name: "Reforged AI: Novice", group: "Reforged", since: 51 },
    { key: "reforged_apprentice", name: "Reforged AI: Apprentice", group: "Reforged", since: 51 },
    { key: "reforged", name: "Reforged AI: Intermediate", group: "Reforged", since: 51 },
    { key: "reforged_advanced", name: "Reforged AI: Advanced", group: "Reforged", since: 51 },
    // (fix-loudsetup, 2026-12-21; game ui-79 has it) The LOUD AI, as the game's own lobby lists it: its code is in the game (/moho64ui/loud/),
    // started by the key "loud" in Reforged games only (Vanilla: the game's Adaptive AI; a map without AI path markers gets them made when the
    // game starts; a start less than 20 units from the map's edge: the Reforged AI Advanced). `onlineSince: 83` (loudonline): an online lobby
    // offers it only when the lobby's game build is ui-83 or later (the build whose LOUD games were tested to stay in step on PCs of different
    // speeds and thread counts, with the markers made by the game); an older build's lobby never has it (app.js aiList, onlineAI, api.js fromLobby). Its two options are below (needsAI).
    { key: "loud", name: "AI: LOUD", group: "Reforged", since: 79, onlineSince: 83,
      help: "The LOUD project's AI, for Reforged: it builds several bases, keeps a strong economy and attacks in waves. Its strength and how it adapts are the game options \"LOUD AI Strength\" and \"LOUD AI Adaptive\". Reforged games only, on any map: where a map has no AI path markers the game makes them when it starts (the map file is not changed); a start less than 20 units from the map's edge gets the Reforged AI instead. LOUD AI by Sprouto and the LOUD team, used with permission." },
    // M28AI by maudlin27: its nine forms here, their cheating twins under the classic cheating ones (window.M28 above). In Vanilla games too
    ...window.M28.fair,
    { key: "easy", name: "Classic AI: Easy", group: "Classic" },
    { key: "medium", name: "Classic AI: Normal", group: "Classic" },
    { key: "adaptive", name: "Classic AI: Adaptive", group: "Classic" },
    { key: "rush", name: "Classic AI: Rush", group: "Classic" },
    { key: "turtle", name: "Classic AI: Turtle", group: "Classic" },
    { key: "tech", name: "Classic AI: Tech", group: "Classic" },
    { key: "random", name: "Classic AI: Random", group: "Classic" },
    { key: "adaptivecheat", name: "Classic AIx: Adaptive (cheating)", group: "Classic, cheating" },
    { key: "rushcheat", name: "Classic AIx: Rush (cheating)", group: "Classic, cheating" },
    { key: "turtlecheat", name: "Classic AIx: Turtle (cheating)", group: "Classic, cheating" },
    { key: "techcheat", name: "Classic AIx: Tech (cheating)", group: "Classic, cheating" },
    { key: "randomcheat", name: "Classic AIx: Random (cheating)", group: "Classic, cheating" },
    ...window.M28.cheating,
  ],

  // Game options shown in the skirmish setup. `def` is the default value key.
  options: [
    // (requested: a switch in multiplayer and skirmish to play the original game without Reforged's additions, so a game
    // is either Reforged or Vanilla: the fork's ui/data/reforged/mode.lua and its data/fixes-stock hooks; ui-43. In Vanilla
    // the options marked `reforged`, a value marked "reforged" (4th item) and the Reforged AIs are not offered)
    { key: "ReforgedMode", label: "Game mode", group: "Mode", def: "reforged", since: 43,
      help: "Reforged: the game with Reforged's additions (the score board and economy panel, attack-move, reclaim labels, area reclaim, hotbuild, share on defeat and the rest). Vanilla: Forged Alliance as it shipped, on the new engine: the game's own interface, rules and AIs.",
      values: [["reforged", "Reforged"], ["vanilla", "Vanilla Forged Alliance"]] },
    { key: "RemasterSimOrder", label: "Simulation", group: "Performance", def: "parallel",
      help: "Multi-core spreads the simulation over several processor cores. Classic runs on one core, as the original game did.",
      values: [["parallel", "Multi-core"], ["original", "Classic (one core)"]] },
    // (flow fields, 2026-12-09) Pathfinding, Skirmish only (requested: flow fields as an experimental option in Skirmish
    // only): game ui-52's engine reads Options.ReforgedPathing ('classic' or 'flowfield') and stamps the flow-field version
    // into the game itself, so nothing else is sent. `skirmishOnly`: shown and sent by the Skirmish page alone; an online
    // lobby, the host's setup, a lobby's battle and LAN never show or send it (app.js skirmishOptions / offlineOnly, api.js
    // fromLobby). `reforged`: not offered in Vanilla, and then left out of the battle, so the game plays Classic. The engine
    // also plays Classic in any game with more than one human player, and with Simulation set to Classic (one core).
    { key: "ReforgedPathing", label: "Pathfinding", group: "Performance", def: "classic", since: 52, reforged: true, skirmishOnly: true,
      help: "Flow Fields (experimental): a group move of 8 or more units shares one flow field, so big armies start moving at once and pass through crowds better. Skirmish only. Flow fields need the Multi-core simulation: with Simulation set to Classic (one core) the game plays Classic pathfinding. Classic: the original game's path searches, one unit at a time.",
      values: [["classic", "Classic"], ["flowfield", "Flow Fields (experimental)"]] },
    // (U3, 2026-12-11) Start positions: Fixed as the lobby set them; every other value drawn by the launcher when the battle
    // is launched (lobby-teams.js drawStarts; an online lobby's draw is the host's, sent to the server first: setup.rs
    // draw), so the game itself always gets "fixed" (api.js build). The revealed values also label who starts where at
    // the battle's start: the game's (ui-59) ReforgedReveal, Reforged only.
    { key: "TeamSpawn", label: "Start positions", group: "Game", def: "fixed",
      help: "Fixed: every army starts where the lobby put it. The others are drawn when the battle is launched. Random: every army to a start at random, each keeping its team. Autobalance: two teams of equal skill by rating, as Balance teams' By rating. Balanced: the two teams with the best game quality, each team's players in its side's starts at random; with tolerance, one of the splits within 5% of the best; mirrored, the two teams' players face each other in mirrored starts by rating. Revealed: every army's name is shown at its start when the battle begins; otherwise you find out by scouting.",
      values: [["fixed", "Fixed"], ["random", "Random"], ["autobalance", "Autobalance"], ["balanced", "Balanced"], ["balanced_flex", "Balanced with tolerance"],
               ["random_reveal", "Random, revealed", 59, "reforged"], ["balanced_reveal", "Balanced, revealed", 59, "reforged"],
               ["balanced_mirror_reveal", "Balanced mirrored, revealed", 59, "reforged"], ["balanced_flex_reveal", "Balanced with tolerance, revealed", 59, "reforged"]] },
    // (U3: the steps of 125 to 1500 added; the engine takes any number)
    { key: "UnitCap", label: "Unit cap", group: "Game", def: "1000",
      help: "The most units each army may have at once.",
      values: [["125", "125"], ["250", "250"], ["375", "375"], ["500", "500"], ["625", "625"], ["750", "750"], ["875", "875"], ["1000", "1000"],
               ["1250", "1250"], ["1500", "1500"], ["2000", "2000"], ["4000", "4000"], ["8000", "8000"]] },
    // (U3) the defeated army's unit cap: the game's (ui-59) share hook, Reforged only
    { key: "ReforgedCapShare", label: "Unit cap on defeat", group: "Game", def: "allies", since: 59, reforged: true,
      help: "What becomes of a defeated army's unit cap: shared out among its teammates still in the game, among every army still in the game, or nobody's (the original game's).",
      values: [["allies", "Shared among teammates"], ["all", "Shared among everyone"], ["none", "Nobody's (original)"]] },
    // (85, 2026-12-26; the game build after ui-94 has it: ui/data/stock/hook/lua/ui/lobby/lobbyOptions.lua, the same key and values)
    { key: "ReforgedScores", label: "Scores of enemies", group: "Game", def: "all", since: 95, reforged: true,
      help: "Whether players see the enemies' scores during the game. Hidden: only their own team's until the game is over; watchers and replays always see all.",
      values: [["all", "Shown (original)"], ["team", "Hidden"]] },
    // (72, 2026-12-26; the game build after ui-94: ui/data/stock/hook/lua/ui/lobby/lobbyOptions.lua and the hook package mapsettings,
    // the same keys and values. For every map; a map's own options stay beside them)
    { key: "ReforgedEmptyStarts", label: "Mass points of empty starts", group: "Game", def: "map", since: 95, reforged: true,
      help: "Stay: the map as it is. Removed: starts nobody plays have no mass points and no hydrocarbon, so no player gets a free second base. A mass point belongs to the start it lies beside; the others on the map stay.",
      values: [["map", "Stay"], ["none", "Removed"]] },
    { key: "ReforgedMapReclaim", label: "Reclaim in rocks and trees", group: "Game", def: "100", since: 95, reforged: true,
      help: "How much mass and energy engineers get from rocks and trees. 100% is the map as it is.",
      values: [["0", "None"], ["50", "50%"], ["100", "100%"], ["150", "150%"], ["200", "200%"], ["300", "300%"]] },
    { key: "ReforgedMapWrecks", label: "Wrecks on the map", group: "Game", def: "100", since: 95, reforged: true,
      help: "How much the wrecks that lie on the map from the start give. None: they are not there. Wrecks made during the game always give the usual.",
      values: [["0", "None"], ["50", "50%"], ["100", "100%"], ["150", "150%"], ["200", "200%"]] },
    // (fix-loudsetup, 2026-12-21; game ui-79) The LOUD AI's two game options, as the game's lobby has them (keys and values the same:
    // ui/data/stock/hook/lua/ui/lobby/lobbyOptions.lua). Shown, and sent, only while a slot has the AI "AI: LOUD" (`needsAI`), Reforged
    // only (`reforged`); in an online lobby too (loudonline: the AI itself is offered there only on game builds that have it).
    { key: "LOUDMult", label: "LOUD AI Strength", group: "Game", def: "1.0", since: 79, reforged: true, needsAI: "loud",
      help: "How much faster the LOUD AI builds and gathers than a player. 1.0 is equal terms; above that the AI cheats. LOUD AI by Sprouto and the LOUD team, used with permission.",
      values: [["0.8", "0.8"], ["0.9", "0.9"], ["1.0", "1.0 (equal)"], ["1.1", "1.1"], ["1.2", "1.2"], ["1.4", "1.4"], ["1.6", "1.6"], ["2.0", "2.0"]] },
    { key: "LOUDAdaptive", label: "LOUD AI Adaptive", group: "Game", def: "off", since: 79, reforged: true, needsAI: "loud",
      help: "How the LOUD AI's bonus changes as the game goes on: by how its army compares to its enemies', by time, or both. LOUD AI by Sprouto and the LOUD team, used with permission.",
      values: [["off", "Fixed bonus"], ["feedback", "By Ratio"], ["time", "By Time"], ["both", "Both"]] },
    // (M28AI's options, a group of their own: window.M28 above; `needsAI: "m28*"`, a star at the end: any key that begins so)
    ...window.M28.options,
    // (U3) Random map at launch: the lobby's own, never the game's (`lobbyOnly`). An online lobby's draws among the official
    // maps alone (every player has them); "All maps" (a 5th item "offline") is the Skirmish page's alone.
    { key: "LobbyRandomMap", label: "Random map", group: "Game", def: "off", lobbyOnly: true,
      help: "Off: the map chosen. Official maps: one of the original game's maps with enough starts, drawn when the battle is launched. All maps: any map you have with enough starts (Skirmish only).",
      values: [["off", "Off"], ["official", "Official maps"], ["all", "All maps", 0, "", "offline"]] },
    // (a value's third item: the game build that has it, ui-n or later; Decapitation is our victory.lua hook, ui-36)
    { key: "Victory", label: "Victory condition", group: "Game", def: "demoralization",
      help: "Assassination: an army is out when its commander dies. Decapitation: a team plays on until every commander on it is dead. Supremacy: until its buildings and engineers are gone. Annihilation: until every unit is gone.",
      values: [["demoralization", "Assassination"], ["decapitation", "Decapitation", 36, "reforged"], ["domination", "Supremacy"], ["eradication", "Annihilation"], ["sandbox", "Sandbox"]] },
    { key: "FogOfWar", label: "Fog of war", group: "Game", def: "explored",
      values: [["explored", "Explored"], ["none", "None"]] },
    // (the original game's own option, read by the engine: sim/session.cpp; requested: the game
    // speed back as a lobby option. Adjustable first: the original's own
    // single-player games always were, and the launcher had sent Normal, so + and - did nothing)
    { key: "GameSpeed", label: "Game speed", group: "Game", def: "adjustable",
      help: "Adjustable: speed the game up or slow it down while you play, with the + and - keys (Increase / Decrease Game Speed in Key Bindings). Normal and Fast keep one speed for the whole game.",
      values: [["adjustable", "Adjustable"], ["normal", "Normal"], ["fast", "Fast (+4)"]] },
    // (online lobbies only, by request: an AI takes over the start of a player who leaves or drops;
    // our fixes' aibrain.lua hook)
    // (out: not offered while the Reforged AI is out, launcher 0.16.5; the game build then lets no AI take over.
    // Launcher 0.17.0: offered again from game ui-51, which has the AI back)
    // (2026-12-10, requested by a player: a teammate takes over a player who leaves. Game ui-54: our fixes' aibrain.lua
    // gives the army to a human ally still in the game, who commands it beside their own; with no such ally left an AI
    // takes over as with "on"; a player who rejoins gets it back. Reforged only, as the option)
    { key: "SC64AITakeover", label: "When a player leaves", group: "Game", def: "on", online: true, reforged: true, since: 51,
      help: "An AI takes over the army of a player who leaves or loses their connection. A teammate takes over: a teammate still in the game commands it beside their own army (buttons at the top of the screen, or a click on its line in the score board, switch between the armies); with no teammate left an AI takes over. Either way a player who rejoins gets their army back. Or their army is defeated (the game's own rule).",
      values: [["on", "An AI takes over"], ["teammate", "A teammate takes over", 54, "reforged"], ["off", "Their army is defeated"]] },
    // (net1, 2026-12-19, players' suggestion "return to the game": rejoining by replaying the whole game at game speed was too
    // slow for a 30-50 minute game. Game ui-75: a player coming back catches up with the replay as fast as the PC goes, with
    // a progress bar, while the others play on, and asks to be let in when it is nearly there, so that the others wait a
    // moment at most. Off: the old way, the others wait for the whole catch-up. A Vanilla game does not have it: `reforged`)
    { key: "ReforgedFastRejoin", label: "Fast rejoin", group: "Game", def: "on", online: true, reforged: true, since: 75,
      help: "A player who comes back into the game catches up with it as fast as their PC can, with a progress bar, while the others keep playing, and is let in when they are nearly there, so that the others wait a moment at most. Off: the game waits for them from the start of the catch-up.",
      values: [["on", "On"], ["off", "Off"]] },
    // (ours, 2026-12-01: the fork's data/fixes-stock aibrain.lua hook)
    { key: "ReforgedShare", label: "Share on defeat", group: "Game", def: "allies", reforged: true,
      help: "What becomes of a defeated player's units (never the commander, nor walls): given to a teammate still in the game. Given until death: what they lent to teammates dies with them, what teammates lent them goes back, the rest is destroyed. Partial: their structures and engineers go to a teammate, the rest is destroyed. Traitors: everything goes to whoever killed them. Defectors: to an enemy still in the game. Civilians: to the map's civilians. Or everything is destroyed, as in the original game.",
      // (U3, 2026-12-11: the five values from "untildeath" on, game ui-59's share hook)
      values: [["allies", "Given to a teammate"], ["untildeath", "Given until death", 59, "reforged"], ["partial", "Partial: structures and engineers", 59, "reforged"],
               ["traitors", "Traitors: to the killer", 59, "reforged"], ["defectors", "Defectors: to an enemy", 59, "reforged"],
               ["civilians", "Civilians: to the map's civilians", 59, "reforged"], ["off", "Destroyed (original)"]] },
    // (U3) Giving units to teammates: the game's (ui-59) give guard, Reforged only
    { key: "ReforgedGive", label: "Giving units", group: "Game", def: "all", since: 59, reforged: true,
      help: "Whether players may give their units to teammates during the battle: any unit, any but builders (engineers, factories and commanders stay), or none.",
      values: [["all", "Any unit"], ["nobuilders", "Any but builders"], ["none", "None"]] },
    // (U8) How long a player who stops answering is waited for: the game's connectivity window (ui-59, Reforged only)
    { key: "DisconnectionDelay", label: "Disconnection delay", group: "Game", def: "regular", since: 59, reforged: true,
      help: "How long a player who stops answering is waited for. Tournament: the others may eject them after 5 seconds, the game does after 85. Quick: 25 and 85 seconds. Regular: 85 and 170 seconds.",
      values: [["tournament", "Tournament"], ["quick", "Quick"], ["regular", "Regular"]] },
    // (ours, 2026-12-01; requested: the UEF's helper drones as a lobby option that applies to
    // every faction: the fork's data/fixes-stock SimCallbacks.lua ReforgedDrone and its orders panel button)
    { key: "ReforgedDrones", label: "Engineering drones", group: "Game", def: "uef", reforged: true,
      help: "Every Faction: each commander may have two helper drones like the UEF commander's. The others buy them with the Drone button in the orders panel, at the UEF upgrade's cost (120 mass, 2,400 energy). Their drones assist, repair, reclaim and capture.",
      values: [["uef", "UEF only (original)"], ["all", "Every faction"]] },
    // (ours, 2026-12-01, the QoL list's "Overflow switch": the fork's data/fixes-stock simInit.lua; ui-36)
    { key: "ReforgedOverflow", label: "Overflow to allies", group: "Game", def: "on", since: 36, reforged: true,
      help: "On: what a player can't store goes to allies with room (each player can still switch theirs off in Diplomacy). Off: it is lost, and nobody can switch it on.",
      values: [["on", "Shared with allies"], ["off", "Lost"]] },
    // (ours, the QoL list's "A longer reconnect window": the engine's network game, sim/session.cpp; ui-36)
    // (U1, 2026-12-11) Observers: an online lobby's own, never the game's. `online`: not on the Skirmish page (nor LAN's, which
    // takes that page's options); `lobbyOnly`: Session.build leaves it out of every game's options. The server holds the
    // launch while it says "none" and anyone watches (lobby.rs observers_allowed), and Launch offers to send them away.
    { key: "LobbyObservers", label: "Observers", group: "Game", def: "all", online: true, lobbyOnly: true,
      help: "Allowed: members without a start watch the battle. Not allowed: nobody watches, so Launch waits until the watchers have left or been removed.",
      values: [["all", "Allowed"], ["none", "Not allowed"]] },
    { key: "ReforgedReconnect", label: "Reconnect window", group: "Game", def: "60", online: true, since: 36,
      help: "How long a player whose connection drops may take to come back before the game goes on without them. Every player can still eject them sooner from the game's own waiting dialog.",
      values: [["10", "10 seconds (original)"], ["30", "30 seconds"], ["60", "1 minute"], ["120", "2 minutes"], ["300", "5 minutes"]] },
    { key: "NoRushOption", label: "No rush", group: "Game", def: "Off",
      values: [["Off", "Off"], ["5", "5 min"], ["10", "10 min"], ["20", "20 min"]] },
    // (2026-12-10, requested by a player: "can you enable cheat-menu in lobby setting? This setting is available by
    // default in the game itself. I just wanted to spawn some experimental units for footage") The original game's own
    // option (its LAN lobby's "Cheating"; the engine reads it: sim/session.cpp). `skirmishOnly`: no setup a
    // lobby is made from has it, nor does a lobby's battle take it from there (api.js fromLobby). `lobbySwitch: n` (0.23.22,
    // TODO 300): the one Skirmish-only option a host may switch in the lobby itself, of game build ui-n or later, where every
    // player sees it; there the server's word "cheats" counts, not the option (app.js lobbyCheats). Not `reforged`: Vanilla has the game's own cheats too. Since 54: game ui-54 maps
    // the cheat keys in a game the launcher starts and builds the create-unit menu's command.
    { key: "CheatsEnabled", label: "Cheats", group: "Game", def: "false", since: 54, skirmishOnly: true, lobbySwitch: 110,
      help: "On: the game's own cheat tools, for everyone in the game. Alt+F2 opens the create-unit menu: tick units and press Create, or double-click one, and they appear where the mouse was (click an army's name in it to choose whose they are). Alt+T teleports the selection to the mouse, Ctrl+Alt+B gives 10,000 mass and energy, Alt+Delete removes the selection, Alt+N stops all damage to units, Ctrl+Alt+Z reveals the map; more typed in the command palette (Ctrl+Shift+P): ai_InstaBuild, ai_FreeBuild, KillAll. With the Reforged (Alt) key preset, the debug keys replace its Alt+T, N, D, B, V, A, Q and W orders in this game. In an online lobby only the host can turn them on, every player sees it, and the game is not rated.",
      values: [["false", "Off"], ["true", "On"]] },
    { key: "RemasterDayStart", label: "Time of day", group: "World", def: "morning",
      values: [["map", "Map's own light"], ["dawn", "Dawn"], ["morning", "Morning"], ["noon", "Noon"], ["afternoon", "Afternoon"],
               ["dusk", "Dusk"], ["night", "Night"], ["random", "Random"]] },
    { key: "RemasterDayLength", label: "Length of day", group: "World", def: "20",
      values: [["still", "Time stands still"], ["5", "5 min"], ["10", "10 min"], ["20", "20 min"], ["30", "30 min"],
               ["45", "45 min"], ["60", "60 min"], ["90", "90 min"], ["120", "120 min"]] },
    { key: "RemasterWeather", label: "Weather", group: "World", def: "changing",
      values: [["changing", "Changing"], ["cold", "Changing, cold"], ["dry", "Changing, dry"], ["none", "None"], ["clear", "Always clear"],
               ["cloudy", "Always cloudy"], ["overcast", "Always overcast"], ["rain", "Always rain"], ["storm", "Always storm"],
               ["fog", "Always fog"], ["snow", "Always snow"]] },
    { key: "RemasterMapEdge", label: "Map edge", group: "World", def: "beyond",
      values: [["beyond", "No machinery"], ["frame", "Machinery (original)"], ["mirror", "Mirrored map"]] },
    // (Survival, 2026-12-19: the game's wave mode, Reforged only; game build ui-71, the one with data/reforged/survival*.lua:
    // the seven options are the game's own lobby options, same keys and values, so Skirmish, an online lobby and the game's
    // own lobby agree. `needs`: ["key", "value"]: the option is shown only while that option has that value (app.js
    // optShown); a hidden one still goes to the game at its value, which the game ignores while Survival is off.
    // Default Off. The enemy AI slots are the wave army: app.js survivalNote says so in the page and in the lobby.)
    { key: "ReforgedSurvival", label: "Survival", group: "Survival", def: "off", since: 71, reforged: true,
      help: "Play together against waves of enemy units from the map's edges. The enemy AI slots become the wave army: add at least one AI slot on another team. Survive the waves: the last wave destroyed wins, every commander dead loses.",
      values: [["off", "Off"], ["on", "On"]] },
    { key: "ReforgedSurvivalDifficulty", label: "Survival difficulty", group: "Survival", def: "normal", since: 71, reforged: true, needs: ["ReforgedSurvival", "on"],
      help: "How big the waves are and how soon the stronger units come.",
      values: [["easy", "Easy"], ["normal", "Normal"], ["hard", "Hard"], ["brutal", "Brutal"]] },
    { key: "ReforgedSurvivalFirstWave", label: "First wave", group: "Survival", def: "180", since: 71, reforged: true, needs: ["ReforgedSurvival", "on"],
      help: "How long before the first wave arrives.",
      values: [["30", "30 seconds"], ["60", "1 minute"], ["120", "2 minutes"], ["180", "3 minutes"], ["300", "5 minutes"], ["600", "10 minutes"]] },
    { key: "ReforgedSurvivalInterval", label: "Time between waves", group: "Survival", def: "90", since: 71, reforged: true, needs: ["ReforgedSurvival", "on"],
      help: "How long from one wave to the next.",
      values: [["30", "30 seconds"], ["45", "45 seconds"], ["60", "1 minute"], ["90", "1.5 minutes"], ["120", "2 minutes"], ["180", "3 minutes"]] },
    { key: "ReforgedSurvivalWaves", label: "Number of waves", group: "Survival", def: "20", since: 71, reforged: true, needs: ["ReforgedSurvival", "on"],
      help: "How many waves there are. The last one is a boss wave; destroying it wins. Endless: the waves never end, with a boss wave every 10 waves; the score is the waves survived.",
      values: [["5", "5 waves"], ["10", "10 waves"], ["15", "15 waves"], ["20", "20 waves"], ["30", "30 waves"], ["50", "50 waves"], ["endless", "Endless"]] },
    { key: "ReforgedSurvivalSide", label: "Waves come from", group: "Survival", def: "all", since: 71, reforged: true, needs: ["ReforgedSurvival", "on"],
      help: "Where on the map's edge the waves come from. All edges: every wave from several places round the edge. Far side: only from the side farthest from the players. Random: each wave from one place picked by chance.",
      values: [["all", "All edges"], ["far", "Far side"], ["random", "Random"]] },
    { key: "ReforgedSurvivalNests", label: "Nests", group: "Survival", def: "on", since: 71, reforged: true, needs: ["ReforgedSurvival", "on"],
      help: "Enemy forts near the edge that add units to every wave. Destroying one makes later waves weaker. Off: the waves are the same all game.",
      values: [["on", "On"], ["off", "Off"]] },
    // (Survival second round, 2026-12-19: sent from game build ui-75 on (the first after the ui-74 freeze), the one with the squads, the enemy sites and adaptive waves)
    { key: "ReforgedSurvivalAdaptive", label: "Adaptive difficulty", group: "Survival", def: "on", since: 75, reforged: true, needs: ["ReforgedSurvival", "on"],
      help: "The waves follow how the players are doing: a little smaller when they struggle, a little bigger when they have it easy. The enemy never gives up. The wave panel shows the change.",
      values: [["on", "On"], ["off", "Off"]] },
    // (Survival third round, 2026-12-30: known to the game builds from window.SURVIVAL_NEWS_SINCE on, the top of this file. `picked`: goes to the game,
    // and into a lobby's setup, only as D.optSent says: while Survival is on, when it is not the default, and to a build that knows it)
    { key: "ReforgedSurvivalSurprises", label: "Survival Surprises", group: "Survival", def: "off", since: window.SURVIVAL_NEWS_SINCE, reforged: true, picked: true, needs: ["ReforgedSurvival", "on"],
      help: "The enemy does more than send waves: artillery landings, hidden Fire Beetles, tactical missiles, a commander flown in. Nothing announces them. Its waves go first for energy storages, mass fabricators and engineers. From wave 15 on their wrecks are worth less and less, down to half; from minute 40 the enemy builds guns near the map's edge, and from minute 60 the breaks get shorter. Off: only the waves and the enemy sites, as before. Some: one every 4 to 6 minutes, on Normal from about minute 6. Many: one every 2 to 4 minutes, on Normal from about minute 5.",
      values: [["off", "Off"], ["some", "Some"], ["many", "Many"]] },
    { key: "ReforgedSurvivalNews", label: "Survival Enemy News", group: "Survival", def: "full", since: window.SURVIVAL_NEWS_SINCE, reforged: true, picked: true, needs: ["ReforgedSurvival", "on"],
      help: "How much you are told of the enemy without scouting. Full: the size of each wave, what the enemy builds, where and how far away, and the missile countdown. Short: that a wave comes and from where, how many enemies are alive, and that the enemy builds something: scout to learn more. None: only the wave clock, the nests left and a missile launch: everything else is up to your scouts and radars.",
      values: [["full", "Full"], ["short", "Short"], ["none", "None"]] },
  ],

  // Units that can't be built (requested: units that can be kept from being built, as in the original
  // game, for example nukes and experimentals): presets of our own (built in the fork's data/fixes-stock simInit.lua),
  // kept in the options as RestrictedCategories, "T4,NUKET3ML", and handed to the game as its list.
  restrictions: [
    ["T4", "Experimentals"], ["NUKET3ML", "Nuke launchers"], ["NUKENAVAL", "Nuke submarines"], ["NUKET4ML", "Experimental missile launcher"],
    ["NUKET3DEF", "Anti-nuke defense"], ["TMLBASE", "Tactical missile launchers"], ["TMLMOBILE", "Mobile missile launchers"],
    ["T3ARTY", "Heavy artillery"], ["T4ARTY", "Experimental artillery"], ["SATELLITE", "Satellites"], ["PARAGON", "Paragon"],
    // (tier presets leave engineers, factories and economy buildings buildable, so a game can still be played (a reported
    // fault: with a tier preset on, tier one could not be built)
    ["T3", "All tech 3"], ["T2", "All tech 2"], ["T1", "All tech 1"], ["AIR", "All air units"], ["NAVAL", "All navy"],
  ],

  // (U4, 2026-12-11) The Unit Manager of a Reforged game: 93 presets in groups (the game's /moho64ui/reforged/
  // restrictions.lua, the same keys in the same order), [key, label, what it forbids]. A Vanilla game keeps the 16 above.
  restrictionGroups: [
    ["Tech levels", [
      ["T1", "Tech 1", "Tech 1 units and structures. Engineers, factories and economy buildings stay, so a game can still be played."],
      ["T2", "Tech 2", "Tech 2 units and structures. Engineers, factories and economy buildings stay."],
      ["T3", "Tech 3", "Tech 3 units and structures, and support commanders. Engineers, factories and economy buildings stay."],
      ["T4", "Experimentals", "Every experimental unit and structure."]]],
    ["Kinds of unit", [
      ["LANDUNITS", "Land units", "Every land unit but engineers."], ["AIR", "Air units", "Every aircraft."],
      ["NAVAL", "Navy", "Every ship and submarine, and naval structures."], ["BASE", "Base structures", "Every structure but factories and economy buildings: defences, intel, shields, launchers."],
      ["HOVER", "Hover units", "Hovering units, engineers aside."], ["AMPHIBIOUS", "Amphibious units", "Land units that walk under water."],
      ["SUBS", "Submarines", "Every submarine."], ["BOTS", "Bots", "Walking land units, engineers aside."]]],
    ["Spam by tech", [
      ["LANDT1", "Land T1", "Tech 1 land units, engineers aside."], ["LANDT2", "Land T2", "Tech 2 land units, engineers aside."], ["LANDT3", "Land T3", "Tech 3 land units, engineers aside."],
      ["AIRT1", "Air T1", "Tech 1 aircraft."], ["AIRT2", "Air T2", "Tech 2 aircraft."], ["AIRT3", "Air T3", "Tech 3 aircraft."],
      ["NAVALT1", "Navy T1", "Tech 1 ships."], ["NAVALT2", "Navy T2", "Tech 2 ships."], ["NAVALT3", "Navy T3", "Tech 3 ships."],
      ["BASET1", "Structures T1", "Tech 1 base structures (not factories or economy)."], ["BASET2", "Structures T2", "Tech 2 base structures (not factories or economy)."],
      ["BASET3", "Structures T3", "Tech 3 base structures (not factories or economy)."]]],
    ["Shields", [
      ["SHIELDLAND", "Mobile shields", "Land units with a shield, and the field shield upgrade."],
      ["SHIELDAIR", "Air shields", "Aircraft with a shield."], ["SHIELDNAVAL", "Naval shields", "Ships with a shield."], ["SHIELDBASE", "Shield generators", "Shield structures."]]],
    ["Stealth", [
      ["STEALTHLAND", "Land stealth", "Mobile stealth and cloak units, and the stealth and cloak upgrades."],
      ["STEALTHAIR", "Air stealth", "Aircraft that hide others."], ["STEALTHNAVAL", "Naval stealth", "Ships that hide others."], ["STEALTHBASE", "Stealth structures", "Stealth field generators."]]],
    ["Intel", [
      ["INTELLAND", "Land scouts", "Land scouts."], ["INTELAIR", "Air scouts", "Scout and spy planes."],
      ["INTELNAVAL", "Naval intel", "Mobile sonar."], ["INTELBASE", "Intel structures", "Radar, sonar, omni and the other intel structures."]]],
    ["Snipers", [
      ["SNIPEAIR", "Tech 3 strike aircraft", "Tech 3 bombers and gunships."], ["MINES", "Mines", "Mines."],
      ["SNIPERBOTS", "Sniper bots", "Sniper bots."], ["MOBILEBOMBS", "Mobile bombs", "Crawling bombs."]]],
    ["Anti-air", [
      ["AALAND", "Mobile anti-air", "Land anti-air units."], ["AAAIR", "Fighters", "Fighters and interceptors."],
      ["AANAVAL", "Anti-air ships", "Ships with anti-air weapons."], ["AABASE", "Anti-air defences", "Anti-air structures."]]],
    ["Torpedoes", [
      ["TORPLAND", "Land torpedoes", "Land units with torpedoes."], ["TORPAIR", "Torpedo bombers", "Torpedo bombers."],
      ["TORPNAVAL", "Torpedo ships", "Ships and submarines with torpedoes."], ["TORPBASE", "Torpedo defences", "Torpedo launchers."]]],
    ["Direct fire", [
      ["DFLAND", "Land direct fire", "Tanks, bots and other direct-fire land units."], ["DFBOTS", "Direct-fire bots", "Direct-fire bots."],
      ["DFAIR", "Bombers", "Bombers."], ["GUNSHIPS", "Gunships", "Gunships."], ["DFNAVAL", "Direct-fire ships", "Ships with direct-fire guns."],
      ["DFBASE", "Point defences", "Every point defence."], ["PDT1", "Point defence T1", "Tech 1 point defences."],
      ["PDT2", "Point defence T2", "Tech 2 point defences."], ["PDT3", "Point defence T3", "Tech 3 point defences."]]],
    ["Missiles", [
      ["TMD", "Tactical missile defence", "Tactical missile defences."], ["TMLBASE", "Tactical missile launchers", "Tactical missile launcher structures."],
      ["TMLMOBILE", "Mobile missile launchers", "Mobile tactical missile launchers."], ["TMLNAVAL", "Missile ships", "Ships and submarines with tactical missiles or artillery."],
      ["NUKET3DEF", "Strategic missile defence", "Anti-nuke structures."], ["NUKET3ML", "Nuke launchers", "Strategic missile launchers."],
      ["NUKENAVAL", "Nuke submarines", "Submarines with nukes."], ["NUKET4ML", "Experimental missile launcher", "The experimental missile launcher."]]],
    ["Artillery", [
      ["ARTYT1", "Artillery T1", "Tech 1 artillery."], ["ARTYT2", "Artillery T2", "Tech 2 artillery."],
      ["T3ARTY", "Heavy artillery", "Tech 3 artillery structures."], ["T4ARTY", "Experimental artillery", "Experimental artillery."]]],
    ["Big hitters", [
      ["SATELLITE", "Satellites", "The satellite and its uplink."], ["BOMBERST3", "Strategic bombers", "Tech 3 bombers."],
      ["GUNSHIPST3", "Heavy gunships", "Tech 3 gunships."], ["AAT3MOBILE", "Tech 3 mobile anti-air", "Tech 3 mobile anti-air units, and the Megalith's anti-air egg."],
      ["ARTYT3MOBILE", "Tech 3 mobile artillery", "Tech 3 mobile artillery."]]],
    ["Economy", [
      ["MEX", "Mass extractors", "Mass extractors."], ["PGEN", "Power generators", "Power generators (the Paragon aside)."],
      ["MASSFAB", "Mass fabricators", "Mass fabricators (the Paragon aside)."], ["PARAGON", "Paragon", "The Paragon."]]],
    ["Builders and transport", [
      ["ENGINEERS", "Engineers", "Engineers (commanders and support commanders stay)."], ["ENGSTATIONS", "Engineering stations", "Engineering stations."],
      ["ENGDRONES", "Engineering drones", "Engineering drones, and the commanders' drone upgrades."], ["SACU", "Support commanders", "Support commanders and the quantum gateway."],
      ["SUPPORTFACTORIES", "Support factories", "Support factories: tech 2 and 3 factories come only from HQs."], ["TRANSPORTS", "Transports", "Air transports."]]],
    ["Upgrades", [
      ["ENHTELEPORT", "Teleporter", "The teleporter upgrade."], ["ENHRAS", "Resource allocation", "The resource allocation upgrades."],
      ["ENHTML", "Missile upgrades", "The tactical missile upgrades."], ["ENHNUKE", "Tactical nuke", "The UEF commander's tactical nuke upgrade."],
      ["ENHCLOAK", "Cloak", "The cloaking upgrade."]]],
    ["Factions", [
      ["UEF", "UEF", "Every UEF unit (the commander is never built anyway)."], ["AEON", "Aeon", "Every Aeon unit."],
      ["CYBRAN", "Cybran", "Every Cybran unit."], ["SERAPHIM", "Seraphim", "Every Seraphim unit."]]],
  ],

  // (U4) Reforged's own units for the Unit Manager's grid (the game makes them at run time, so they are no blueprint of
  // the player's game): [id, name, faction, tech, kind, the id of the unit whose icon they show].
  reforgedUnits: [
    ["rel0311", "UEF Flak Tank", "uef", 3, "land", "uel0205"], ["ral0311", "Aeon Missile Walker", "aeon", 3, "land", "ual0205"],
    ["rrl0311", "Cybran Missile Walker", "cybran", 3, "land", "url0205"], ["rsl0311", "Seraphim Anti-Air Tank", "seraphim", 3, "land", "xsl0205"],
    ...(() => {  // (the 24 support factories: <faction>0211..0213 and 0311..0313, each with its HQ's icon)
      const list = [];
      for (const [p, f] of [["ueb", "uef"], ["uab", "aeon"], ["urb", "cybran"], ["xsb", "seraphim"]])
        for (const t of [2, 3]) for (const l of [1, 2, 3]) list.push([`${p}0${t}1${l}`, `Support ${["", "land", "air", "naval"][l]} factory`, f, t, "base", `${p}0${t}0${l}`]);
      return list;
    })(),
  ],

  // The engine (a browser's preview only; the app reads launcher/engines/*.json). One engine,
  // fixed, by request.
  engines: [
    { id: "fa-remaster-fork", name: "Reforged", version: "ui-116", build: "", bits: 64, default: true,
      launches: ["skirmish", "replay", "menu", "online", "continue", "lan", "join"] },
  ],

  // The home page's news: the latest updates, newest first (plain facts; the patch notes below have the whole list)
  updates: [
    // (0.23.8, TODO 36: the news was stuck at 2026-12-10. Add an entry here, and its Russian lines in lang/ru.json, at every release)
    { date: "2027-01-02", title: "Launcher 0.24.1", items: [
      "The graphics pack now also downloads from a server in Russia, for players who can't reach it on GitHub.",
      "A graphics pack download that hardly moves goes on from another address by itself.",
      "Online lobby: Balance teams goes by the map's starts. The open ones get their team too, and the list shows it.",
    ] },
    { date: "2027-01-02", title: "Game ui-116 · launcher 0.24.0", items: [
      "Graphics: start a game to find out.",
      "The mods Reforged Icons, Portraits and Interface: the launcher's moving light and flicker are now in the game and its menus too.",
      "With the mod Reforged Interface on, the game no longer crashes after long use.",
      "Drawing on the map: a line always belongs to the player who drew it, also in games with cheats allowed.",
      "Launcher: the chat no longer jumps to the top by itself.",
    ] },
    { date: "2027-01-02", title: "Game ui-115 · launcher 0.23.26", items: [
      "Four new mods come with the game, all off until you turn them on in Mods: Reforged Icons (map symbols), Reforged Portraits (unit portraits as holograms), Reforged Interface (panels, menus and windows) and Reforged Battlefield (planned buildings, marks and mouse pointers). They change only what you see.",
      "In Reforged games, units in the water near a shore can be picked up by transports.",
      "In Reforged games, a building placed under units that a transport is dropping no longer kills them. The builder waits until they have landed.",
      "In Reforged games, extractors can upgrade by themselves: right-click Upgrade T1 or Upgrade T2 under the economy bar. Off in every new game.",
      "Replays of Reforged games: Enter opens the chat to read what the players wrote, for games played on this PC from now on.",
      "In Reforged games with No Rush, the clock shows the time played, and the rest of No Rush has a line of its own.",
      "The interface can stand at the bottom, left or right again: Alt+Up and Alt+Down.",
      "With FSR 3, selection brackets, building previews and aimed targets no longer leave dots behind when they move.",
      "Online: a player with another edition of the game or an extra language pack is no longer refused at the start.",
      "Launcher: units have new map symbols and portraits on the pages that show them. This belongs to the launcher, no mod needed.",
      "Launcher: a start refused for different game files says whose files differ, which ones, and what to do on which PC.",
      "Launcher: Skirmish and the lobby show more maps at once.",
    ] },
    { date: "2027-01-01", title: "Game ui-114 · launcher 0.23.25", items: [
      "Campaign co-op: choose whether you all command one army together, or each player has their own commander, army and faction (UEF, Aeon or Cybran).",
      "Campaign co-op: the host sets the unit limit of a mission, from 500 to 1,500.",
      "Campaign co-op: Watch the briefing plays a mission's briefing film before the start, for every player in the lobby.",
      "In Reforged games, Cybran build drones come home when their job is done. They could hang around a finished unit for the rest of the game.",
      "In Reforged games, the button that saves a factory's queue as a template no longer covers the queue.",
      "In Reforged games, the build panel can show its icons in two or three rows when they do not all fit in one: Options, Interface, Build Bar Rows.",
      "In Reforged games, the mouse wheel over the build icons or the queue scrolls through them. It can be turned off in the options.",
      "In Reforged games, the middle mouse button also changes the formation's shape while you hold the right one.",
      "In Reforged games, a new key action locks the selected units together, so they always move in formation at one speed. Give it a key with F1.",
      "In Reforged games, buildings from unit mods show their range and shield rings while you place them.",
      "Generated maps with nearly black ground are drawn brighter in the modern look.",
      "Launcher: an update whose download breaks off goes on by itself from where it stopped.",
    ] },
    { date: "2027-01-01", title: "Game ui-113", items: [
      "In Reforged games, the anti-air of the Cybran tier 3 aircraft carrier does 560 damage a second, about the same as the Aeon and Seraphim carriers. It was more than four times too strong.",
      "Reforged AI, Advanced and Extreme: engineers pick up rocks and wrecks beside their way, and the main army goes forward sooner and takes an even fight.",
      "A unit that is destroyed in the middle of an upgrade no longer leaves a script error behind.",
    ] },
    { date: "2026-12-31", title: "Game ui-112 · launcher 0.23.24", items: [
      "Reforged AI, Advanced and Extreme: the main army goes forward from point to point like a moving fortress. Engineers behind it build each point up with guns, anti-air, artillery and a factory, and scouts go ahead in small waves.",
      "Reforged AI, Advanced and Extreme: takes mass points before it gathers wrecks, does not run from a single aircraft, and puts fewer engineers on power when it has enough.",
      "In Reforged games, the tier 3 mobile anti-air units do the damage they should: the UEF's was too strong, the Cybran and Seraphim ones far too weak.",
      "In Reforged games, hotkeys go on working while Scenario, Notify Management, the network window or the team kill question is open, and a window's own key closes it again. You can type in the text boxes of Notify Management.",
      "The key presets Hotbuild and Alternative have a key for the tier 3 mobile anti-air, and the air factory key no longer offers the UEF's Novax Center.",
      "With FSR 3, range and build rings no longer leave dots behind when their unit moves.",
      "Launcher: on a PC with a slow Documents drive an update could end with the words that nothing was changed. It no longer does.",
    ] },
    { date: "2026-12-31", title: "Game ui-111 · launcher 0.23.23", items: [
      "In Reforged games, aircraft that fly just outside the map's edge can be seen, ordered on and shot down.",
      "Replays: switch to a player's view while the replay is paused, and after it has ended. Restart Replay in the game menu works again.",
      "In Reforged games, with Draggable Build Queue on, a factory's upgrade can be dragged to another place too, and nothing is lost.",
      "In Reforged games, the first press of Dive takes every boat of a mixed group below, the next one brings all of them up.",
      "Score table: a new choice in Options > Interface, One, always full, for those who do not want it to grow under the mouse.",
      "With Ray Tracing on, the glowing strip of the machinery at the map's edge no longer flickers or shows star shapes.",
      "Reforged AI, Advanced and Extreme: puts its mass where it pays back soonest, gathers rocks and wrecks earlier, and guards its outer extractors on small maps. It answers tier 3 bombers with tier 3 fighters, and its first experimental comes earlier.",
      "The first start: one card for your language, the screen the game runs on, and your settings and keys from another client. Settings opens it again.",
      "Downloaded updates are deleted once they are installed.",
      "Chat: the lists stay where you scrolled to. In Russian, lists and logs stay at their end.",
    ] },
    { date: "2026-12-31", title: "Game ui-110 · launcher 0.23.22", items: [
      "When a game stood still for ten seconds, our own freeze report could hold it much longer, on a slow PC for good. It no longer does.",
      "Campaign with friends: two to four players lead one army together through the Forged Alliance missions. Open Campaign, then Co-op.",
      "Esc skips a cinematic in a campaign mission. With friends, the player who leads the mission skips it for everyone.",
      "Reforged Survival, new waves: they come by the clock, with ever shorter pauses. From round 8 on the units come from three or four factions and change every game. You find them under Practice.",
      "In Reforged games, one score table at the top right in place of two (Options > Interface > Score Table brings the old pair back).",
      "In Reforged games, the first satellite of a Novax Center comes free with the centre.",
      "In Reforged games, guns and missile silos under construction can be given their first target.",
      "In Reforged games, tier 3 power generators beside tier 3 artillery make it fire faster, as on tier 2.",
      "Unloading a transport: choose units in its cargo row and the unload order starts by itself.",
      "A planned building dragged to a new place stands there at once.",
      "Cheats with friends: the host can switch them on in an unrated online lobby, and everyone sees it. The cheat window can be moved.",
      "AI: LOUD finds its way on many more maps, with transports too.",
      "AI: M28: the halt at the start of a game is much shorter. It plays exactly as before.",
      "Reforged AI, Advanced and Extreme: more engineers in the first minutes, and mass that lies unused goes into more factories.",
      "Boards for campaign missions by time: today, this month and all time.",
      "Launcher: its own size, colour themes and sounds (all in Settings), avatars and emblems.",
      "Lobbies with a generated map: the players can vote for a new map.",
      "Map Vault and Mod Vault list only the newest version of a map or mod.",
    ] },
    { date: "2026-12-30", title: "Game ui-109 · launcher 0.23.21", items: [
      "Reforged AI, Advanced and Extreme: takes free mass points faster, upgrades earlier on small maps, plays island maps with an air force and a missile, and keeps room under a low unit limit.",
      "Survival surprises: a new option, off at first: between waves the enemy lands artillery, sends hidden Fire Beetles, fires missiles or flies in a commander. A second option sets how much you are told.",
      "AI: LOUD builds the units and buildings of mods that offer them to it.",
      "F11 in an online game shows who holds the game up: each player's PC speed, and whose connection loses packets (Reforged games).",
      "Select Building Sites: a new option, off at first: a click selects your own building that is not finished yet.",
      "Score board: the switch beside Mass and Energy now says Income, Balance or Stored.",
      "Online start: a game whose network port another program holds no longer waits without a word.",
      "Players: click a name in the replays, a lobby or the chat to open that player's statistics and replays.",
      "Lobby: the chat is wide, under the players; the map is larger, with the settings under it.",
      "Lobbies that start by themselves: two more: 6 vs 6 on Dual Gap, and 3 vs 3 on a map generated anew for each game.",
      "Your online name: change it in Settings, once in 30 days.",
      "Launcher, lobby code: hide it for a stream, click it to copy.",
      "Launcher opens once: a second start brings the open window to the front.",
      "Launcher lists say when they could not be loaded and offer Try again.",
      "Replays: the window about an online replay shows the AIs' colours and places too.",
      "Chat: a bell on each private chat.",
    ] },
    { date: "2026-12-30", title: "Game ui-108 · launcher 0.23.20", items: [
      "New opponent in Skirmish: AI: M28, that is M28AI by maudlin27, in nine forms and with its own game options. In Reforged and Vanilla games. In online lobbies too. CC BY-NC-SA 4.0, changed for Reforged.",
      "Reforged's own folders, mods-reforged and maps-reforged, are now the normal place for your mods and maps. You can switch off the folders you share with other game clients (Map Vault or Mod Vault, Installed).",
      "Lobby: a Balance by rating button beside Fill with AI, and Invite to my lobby at a player's name. Public chat rooms have a bell: all messages, only when your name is written, or none.",
      "In Reforged games, the UEF commander's Nano-Repair System is back in the upgrade menu.",
      "In Reforged games, nuke targets given with Shift stay queued: one missile to each, in the order given. The launch mode ends when you let go of Shift, so the next click no longer throws the queue away.",
      "A planned building no longer gives away enemy buildings you do not see at that moment. In Reforged games, an engineer who finds one on his site reclaims it and then builds.",
      "The mouse pointer no longer flickers between the pictures of other orders when the Interface Scale isn't 100 %.",
      "Water no longer stands over steep banks when seen from far out.",
      "In Reforged games, the reload bars of your own artillery and missile launchers can always be shown (Options > Interface > Reload Bars).",
      "Photo mode saves JPEG files too, if you choose it. Its PNG files are smaller.",
      "Reforged Survival: a last enemy that does no harm for a minute joins the next wave. With the game option Survival, all wave armies have one colour that no player has.",
      "In Reforged games, planes shot down keep giving sight until they hit the ground.",
      "Battles saved in ui-107 or older go on in the version that made them. The game offers it.",
    ] },
    { date: "2026-12-29", title: "Game ui-107 · launcher 0.23.19", items: [
      "Mods from the Mod Vault and from lobbies go into a folder of Reforged's own, mods-reforged. Your own mods folder is only read: nothing in it is changed or deleted. A battle uses exactly the host's copy of a mod.",
      "Maps the same way: they go into maps-reforged, and a joining player gets exactly the host's map, also when another map of that name is there.",
      "Move a group in formation: hold the right mouse button for half a second. A left click meanwhile changes the shape. Ctrl + right click does it at once.",
      "G or Shift + G shares queued orders out among the selected units, in every key preset (WASD: Shift + Z). A key you set yourself stays as it is. The Key Bindings window is clearer.",
      "Upgrades clicked one after another are done in a row. In Reforged games, a right click on one in the queue takes it out.",
      "In Reforged games, planes on formation patrols and formation attack-moves go to refuel and repair by themselves when a staging platform is near.",
      "Shells and missiles in flight are easier to see from far out: larger marks with a dark edge (Options > Interface > Projectile Marks).",
      "Every commander shows its player's name. An enemy's unit under the mouse shows its life bar and its name, as in the original game.",
      "AI: LOUD on a team with one of the game's own AIs plans its attacks again.",
      "No dark bands past the map's edge any more, and lines drawn on the map follow the hills.",
      "In Reforged games, the anti-nuke hits the nuke on its first pass. Standing artillery keeps its old order when you click a place out of its range. The Mantis has the symbol of a tier 1 tank.",
      "Area reclaim no longer ends when you click fast with Shift held. A commander's or support commander's earlier upgrade is no longer offered again. A Cybran sonar finished without energy no longer causes a script error.",
      "Mission 2 of the Forged Alliance campaign no longer freezes for seconds. In missions, support commanders with a preset have the mission's numbers.",
      "Skirmish says when the start positions are drawn anew at every launch, and one button sets them back. The spawn window's search ignores capital letters.",
      "Battles saved in ui-106 or older go on in the version that made them. The game offers it.",
    ] },
    { date: "2026-12-29", title: "Game ui-106 · launcher 0.23.18", items: [
      "Online: when a player comes back into a battle but can't connect to everybody, the others no longer stand still for good. Coming back also works while somebody is watching. While a player is away, the others still wait until they vote the player out or the player returns.",
      "Online: the lobby says which game server the game uses, and the launcher keeps measuring the way to both. Large games can also start when some players reach only one of them.",
      "The connection test counts every answer: it could call a good line \"poor\". On a busy PC the launcher no longer stops half-way at its start, before it offers the game or an update.",
      // (the next two lines, about the AI, follow the final build; their Russian ones are in lang/ru.json)
      "Reforged AI, level Advanced: an economy that grows faster, one large, planned attack with waves behind it, and anti-air guns and fighters by what the enemy flies.",
      "The new AI is least tested in team games and on maps with much water. With ideas from M28AI by maudlin27.",
      "New button \"Fill with AI\": the same AI on every open start, in lobbies and in Skirmish. Skirmish can also be started with only you on the map.",
      "Choose the game's language in Options, Interface. Mass and hydrocarbon icons keep their size when you zoom out.",
      "In Reforged games, a launch order to an empty silo is kept until the missile is ready, and a radar, sonar or stealth building without energy says \"Low power\".",
      "If the graphics card drops out during a game, the picture comes back with simpler graphics in more cases. If it can't, the game says what to do.",
      "Lobby option Survival: attack waves march facing their target, with tanks in front.",
      "The launcher names more of the mods that stop the game from starting, and says before the battle when AI: LOUD can't play a start near the map's edge.",
      "Battles saved in ui-105 or older go on in the version that made them. The game offers it.",
    ] },
    { date: "2026-12-28", title: "Game ui-105 · launcher 0.23.17", items: [
      "The unit panel no longer stretches over the whole screen after the pointer was over a unit without abilities.",
      "Actions can be put on mouse buttons: the wheel's, 4 and 5, in the game and on the launcher's Hotkeys page.",
      "Stop halts a missile under construction, its helpers too. The repair key rebuilds a factory when other wrecks lie on it.",
      "Torpedo launchers and sea experimentals are built side by side in a row again. Reclaiming wreck after wreck with Shift no longer stops at a small slip of the hand.",
      "Self-starting lobbies: when a player leaves, a teammate takes over their army.",
    ] },
    { date: "2026-12-27", title: "Game ui-102 · launcher 0.23.16", items: [
      "Making a lobby: all your maps with search, filters and the map generator, and the options, teams and mods, on one page. It starts with the settings of your last lobby.",
      "When two players drop out of an online game, both can come back at the same time.",
      "Mod Vault > Installed: switch your mods on and off there. Mods made for another client that do not work here are marked, with the reason.",
      "Percival, Brick, Salvation and every experimental have map icons of their own.",
      "Selected ships and flying planes show their selection frame.",
      "Saved games load faster, and a campaign saved in an older version can be continued with that version.",
      "LOUD's AI builds its shipyard even where its naval base lies close to the edge of the map.",
      "Black is no longer offered as a player colour: it was hard to see.",
    ] },
    { date: "2026-12-27", title: "Game ui-101", items: [
      "Fog of war: units on radar no longer give away their size, and the ground no longer shows where an enemy has built.",
      "The two games that start by themselves now play with full share, 1,500 units per player, normal speed and hidden enemy scores.",
      "Shots no longer show as solid white or blue bars when Texture Detail is below High.",
      "Transports: the ferry works again, and several groups load at the same time.",
      "Factories on wheels, tracks and water have a place in the factory list.",
    ] },
    { date: "2026-12-27", title: "Game ui-100 · launcher 0.23.14", items: [
      "The lobby: the players are the big part of the page now. Each row has its team, and a button to add, close or take out; drag a row to move a player or an AI. The chat is a small window beside them.",
      "Flags beside the names, if you want one: choose yours in Settings.",
      "Replays as cards with the map, both teams, flags and ratings. Click one for everything about that game; who won stays hidden until you ask.",
      "The ping in the lobby is now the one you will have in the game.",
      "The original look: shields no longer turn the screen white. Smooth shores from far away.",
      "Shots, engine glows and the glow under hovering units sit where they belong.",
      "Survival: very high scores are saved, waves no longer land on cliffs, and stuck enemies no longer hold up a round.",
      "The speed keys work again after loading a saved game.",
    ] },
    { date: "2026-12-27", title: "Game ui-99 · launcher 0.23.13", items: [
      "Two games are always open and start by themselves: no host needed. Join, press Ready when it is full, and it begins. With fewer players you can vote to start.",
      "A new lobby page: the players on the left, a large chat in the middle, the map and the rules on the right.",
      "Library > Units: every unit with its numbers, Reforged and Vanilla side by side.",
      "A Hotkeys page: see and change every key in the launcher.",
      "Explosions light up the ground and the units around them, and artillery shells flash where they land.",
      "Engineers repair units that are moving, and hold Alt in the reclaim box to take only trees, only rocks or only wrecks.",
      "Small comforts: healing speed beside the health, a green frame on automatic overcharge, extractors snap to free deposits from further away.",
    ] },
    { date: "2026-12-27", title: "Game ui-98", items: [
      "A broken mod no longer stops the game from starting: it is left out of the interface and the screen names it.",
      "Reforged Survival: first boss in round 7 on Ranked and Hard, shorter breaks from round 5, mixed waves.",
      "Campaign: a factory placed on a destroyed factory is rebuilt from the wreck. Range circles show the real reach.",
    ] },
    { date: "2026-12-26", title: "Game ui-97", items: [
      "LOUD's AI plays more like it does in LOUD: its ships go out, and its mass goes into more factories.",
    ] },
    { date: "2026-12-26", title: "Game ui-96 · launcher 0.23.12", items: [
      "Watch on a replay from another game version now plays it on that version, so it goes as it was played. For replays from ui-95 on.",
      "LOUD's AI: every AI now builds its own gateways, support commanders and experimentals; before, allied AIs held each other back.",
      "Shots are easier to see by day, and muzzle flashes and hits no longer light up the ground so strongly.",
      "Units from Total Mayhem have their pictures when another unit mod is on too.",
      "A mass fabricator that switched itself off to save energy now says \"Low power\".",
      "When a mod stops a game from loading, the message names the mod, the file line and the fault.",
    ] },
    { date: "2026-12-26", title: "Game ui-95 · launcher 0.23.11", items: [
      "New lobby settings for the map: leave out the mass points of empty starts, and set how much the rocks, trees and wrecks give.",
      "Give a move order in formation and hold the button: you see where each unit will stand.",
      "Search in the game's Options, a frame counter, frame limits of 30 and 45, and a unit limit for the campaign.",
      "Missing maps and mods download by themselves for lobbies, replays and live games. Settings > Maps and mods turns it off.",
      "Replays show who played, their ratings, the mods and the game version.",
      "The Map Vault can be filtered by players and size, the Mod Vault by kind.",
      "LOUD's AI can be picked with one click, also without LOUD installed.",
    ] },
    { date: "2026-12-26", title: "Game ui-93 · launcher 0.23.10", items: [
      "A fix for Windows 10 before version 2004 and for old graphics drivers: the game closed there as soon as a map was opened. Tell us if it still does.",
      "A game update is installed even when another program holds the game's folder; if it can't be, the launcher names that program.",
      "More frames in big battles, and online games no longer wait for the picture.",
      "Launch orders for tactical missiles and nukes are no longer lost.",
      "Settings changed during a game are kept when you leave it with Exit Game.",
    ] },
    { date: "2026-12-24", title: "Game ui-88 · launcher 0.23.9", items: [
      "Watch on a replay gets the map from the vault first when it isn't on your PC.",
      "Area reclaim takes everything the box touches, and areas given with Shift are cleared one after the other.",
      "Pings keep working after an allied LOUD AI is defeated.",
      "Reforged Survival: shields under the dome can be seen, and the buildings the mode doesn't allow are no longer offered.",
      "Target Priority Menu: choose what your selected units shoot first (Reforged games).",
    ] },
    { date: "2026-12-23", title: "Launcher 0.23.8 · server 0.9.1", items: [
      "Installing and updating the game no longer needs Windows' own unpacking tool, and an antivirus that holds a folder for a moment no longer breaks it.",
      "The Connection test tries every game relay, Moscow included, and judges by the best one.",
      "The lobby says which player has an old launcher, before the game starts.",
      "When a start fails, the launcher says whose game closed and why, or which files differ and what to do.",
      "Hotkeys imported from another client get their building keys back with the next game update (ui-87). If any are still missing after it, import once more.",
    ] },
    { date: "2026-12-23", title: "Game ui-86 · launcher 0.23.7", items: [
      "When the main server can't be reached, the launcher connects through Moscow by itself. Settings, Server connection, has the choice.",
      "Online games can go through a relay nearer to the players, and their data is encrypted between the launchers.",
      "The clear look of mass marks keeps one size at every zoom.",
      "A game started from the launcher closes when you leave it, without the original game's menu.",
      "The mod vault has 36 mods now: interface mods, gameplay mods, BrewLAN and unit packs.",
    ] },
    { date: "2026-12-22", title: "Game ui-84 and ui-85", items: [
      "Jumping back in a replay is much faster: the game keeps a save point every 5 minutes.",
      "Fewer lag spikes on big maps with the Reforged AI.",
      "AI: LOUD, by Sprouto and the LOUD team, plays on any map and online, and really moves its units.",
      "Clearer mass point marks and planned buildings, as options.",
    ] },
    { date: "2026-12-21", title: "Reforged Survival and the Survival Playground", items: [
      "Reforged Survival: hold the dome alone against waves that grow every round, with a weekly Ranked board.",
      "Nine more survival maps are built into the game, to play alone or with others.",
    ] },
    // (2026-12-10: game ui-55 and launcher 0.18.2, fixes from players' reports)
    { date: "2026-12-10", title: "Game ui-55 · launcher 0.18.2", items: [
      "Cheats in Skirmish: a Game option, Off by default. Alt+F2 opens the game's create-unit menu, and the game's other cheat keys work. Online games never have cheats.",
      "When a player leaves has a new choice, A teammate takes over: a teammate still in the game commands that army beside their own. A player who rejoins gets their army back.",
      "Strategic icons grow with the screen on big screens, and Strategic Icon Size (Options, Interface) goes up to 300%. Icons no longer flicker at 125% and 175%.",
      "A fourth hotkey preset, Hotbuild: the classic hotbuild keyboard. The Stop key now stops units in every preset.",
      "SACUs assist a factory or a building you right-click, alone or in a group.",
      "Aeon buildings rise out of their pool while they are built.",
      "LAN games open again when a maps folder holds a map the game can't read: that map is left out. When the LAN screen can't open, or its port is in use, a box says why.",
      "LAN: players with different versions of the game can no longer start a game together; the joiner is told. The LAN tab has a help card for when a LAN game doesn't work.",
    ] },
    // (2026-12-09 night: game ui-53 and launcher 0.18.0, the mod vault)
    { date: "2026-12-10", title: "Game ui-53 · launcher 0.18.0", items: [
      "Mods from the vault: the Mods window lists the mods published for Reforged, starting with Total Mayhem (Reforged edition) by Burnie22. Install, update or remove one with a click; each download is checked before it is unpacked.",
      "In an online lobby, a player who is missing a mod from the vault gets a Get it from the vault button.",
      "Mods can bring their own sounds: Total Mayhem's weapons and explosions are heard now.",
    ] },
    // (flow fields, 2026-12-09: game ui-52 and launcher 0.17.1)
    { date: "2026-12-09", title: "Game ui-52 · launcher 0.17.1", items: [
      "Pathfinding in Skirmish's Performance options: Classic, or Flow Fields (experimental), where a group move of 8 or more units shares one flow field so big armies start moving at once. Skirmish only: online and LAN games play Classic.",
    ] },
    { date: "2026-12-09", title: "Game ui-51", items: [
      "The Reforged AI is back: Novice, Apprentice, Intermediate and Advanced, in Skirmish and online, beside the original game's AIs. It takes over a player who leaves an online game again.",
      "With an engineer or commander selected, the reclaim cursor shows over the wreck, tree or rock you point at, and a right click reclaims it.",
      "Holding Ctrl+Shift for the reclaim labels no longer slows the game, even over a forest or a field of wrecks.",
      "Shot trails start at the gun and keep their own width: no more bent white streaks or long yellow lines behind tank and artillery shells.",
      "Birds and grass are drawn at the units' scale. Options, Remastered, Ground & Weather has a row for each.",
      "Each tab of a commander's upgrades lists its own slot's upgrades again. Every slot on one bar is an option in Options, Interface, off unless you choose it.",
      "The idle engineers button shows the engineer's picture and counts engineers only, without the commander.",
      "Skirmish from the game's own main menu opens its lobby again.",
      "Fatboy Model in Options, Video: Original (the default) or Community (by mochegonni). Only your own picture changes. Replays and saved games from ui-46 to ui-50 that have a Fatboy in them play out differently on ui-51.",
    ] },
    { date: "2026-12-09", title: "Launcher 0.17.0", items: [
      "A side bar for every page, with the number of open games, friends online and unread chat messages.",
      "Multiplayer: games as cards or a list, with search, filters and sorting. Click a game to see its map, armies, options and mods before you join.",
      "The lobby shows the armies by team with their colours, factions and ratings, the map with every start, and the options and mods as a list.",
      "Every list says when it is loading, when it is empty and what to do next, and when the game server can't be reached.",
      "No two armies can have the same colour, in skirmish and online: a colour that is taken can't be picked.",
    ] },
    { date: "2026-12-09", title: "Game ui-50", items: [
      "No rush holds: until its timer ends, units refuse orders outside their army's circle and weapons ignore targets outside it.",
      "Opening the minimap no longer crashes the game, and games with AI players run smoother.",
      "Hotkey presets in Options, Interface: Original, Reforged (Alt) or Reforged (single key); any action can go on any key.",
    ] },
    { date: "2026-12-09", title: "Game ui-49", items: [
      "Fixes a crash that could close the game in long battles.",
    ] },
    { date: "2026-12-08", title: "Game ui-48 · launcher 0.16.5", items: [
      "The UEF Fatboy model by mochegonni, in the game and on the home page.",
      "The Reforged AI is out for now; the original game's AIs play in its place.",
      "Fixes from players' reports.",
    ] },
  ],

  // The patch notes page: what is different from the original Supreme Commander: Forged Alliance, by area (requested:
  // the changes from the original game and the engine listed by area: engine, quality of life,
  // AI, multiplayer). Only what this build has. `who`: whose work it is (the Credits page says more).
  version: "Launcher 0.24.1",  // (0.23.8: the news and this page brought up to date; 2026-12-10: 0.18.2, players' reports: Cheats in Skirmish, a teammate takes over, the LAN help; 0.18.0 the mod vault)
  changes: [
    { area: "Engine", who: "FA Remastered, and our fork of it", items: [
      ["64-bit engine", "The game runs on FA Remastered's engine instead of the 2007 one. It has no 4 GB memory limit, so long games no longer run out of memory."],
      ["Multi-core simulation", "The simulation can use several processor cores, and every player's game stays exactly the same. Classic (one core) is still an option."],
      ["Bigger armies", "Unit cap up to 8,000 per army."],
      ["Renderer", "Direct3D 12 or Vulkan. The game's own graphics settings still apply, and Upscaling (FSR 1 and 3), Render Scale and frame-rate caps are added."],
      ["Your own copy of the game", "Reforged reads your Supreme Commander: Forged Alliance install and never copies or changes it."],
    ] },
    { area: "Graphics and world", who: "FA Remastered", items: [
      ["Day and night", "A real sky with sun, moon and stars. Pick the time of day and how long a day lasts in the lobby."],
      ["Weather", "Clouds, rain, storms with lightning, fog and snow, the same for every player. Rain wets the ground; snow settles and melts."],
      ["Beyond the map's edge", "The land and sea go on past the edge of the map, instead of the machinery frame (still a choice)."],
      ["Remastered effects", "Remade effects, hot shell tracers, and light from shots and explosions in the dark."],
      ["Your choice", "Every new look can be switched back to the original in Options, under Remastered. Birds and Grass have rows of their own there."],
    ] },
    { area: "Quality of life", who: "FA Remastered and ours", items: [
      ["Attack-move", "A button in the orders panel, or Alt and a right click on the ground: your units move there and fight whatever they meet on the way. Hold Shift to queue it."],
      ["Reclaim labels", "Hold Ctrl and Shift to see how much mass the wrecks, rocks and trees in view would give; ones close together share a label. A key in Key Bindings keeps them on."],
      ["Area reclaim", "Drag a box in reclaim mode: engineers clear it one wreck at a time, and look for more until it is empty."],
      ["Build range", "Select a commander or an engineer: a ring on the ground shows how far it can build without walking."],
      ["Ready to build at the start", "Your commander's build menu is there as soon as it has warped in, with no need to click it again."],
      ["Game speed", "Adjustable by default: speed the game up or slow it down with the + and - keys. Normal and Fast are lobby options too."],
      ["Saved games that work", "Save from the game's menu; Continue plays back to that point as fast as your PC goes, then the game is yours."],
      ["Every replay kept", "Every game's replay is kept, not only the last one. A timeline lets you jump around a replay (Ctrl+T)."],
      ["Spectate", "Watch any battle as an observer, with the whole map in view."],
      ["Photo mode and cameras", "Photo mode (Alt+P), a cinematic camera for replays (Ctrl+Alt+C) and a follow camera (Ctrl+Alt+V)."],
      ["Command palette and pings", "Find any command by name (Ctrl+Shift+P); a radial ping menu (Y)."],
      ["Report a Problem", "One click (or Ctrl+F1) packs your logs for a bug report; a crash makes its report by itself."],
      ["Fewer stalls and hangs", "Saving no longer hangs, a fast game no longer stutters after a victory or a pause, and the first frame comes at once."],
      ["Score board", "Under the score panel: your own and your allies' income, units, army value and kills. Observers and replays see every army."],
      ["Economy panel", "Under the economy bar: your extractors by tier, how many are upgrading, and one click to upgrade every idle tech 1 or tech 2 extractor."],
      ["Stall warning", "A sound and a note when you run out of mass or energy while more is wanted."],
      ["Notify", "A note when an ally's commander starts or finishes an upgrade (/notify off turns it off)."],
      ["Map painting", "Hold Ctrl and Alt and drag with the right mouse button to draw on the map for your allies; replays keep it."],
      ["Hotkey labels and upgrades on one bar", "Order buttons show their keys. A commander's upgrades of every slot can show together on one bar (Options, Interface; off unless you choose it)."],
      ["The Fatboy's model", "Options, Video, Fatboy Model: the original game's model (the default) or the community model by mochegonni. Only your own picture changes; the Fatboy fights the same for everyone."],
      ["Range rings for any unit", "Hover an enemy to see its weapon and intel ranges. Strategic icons grow with the screen on big screens and can be made up to three times as big; mass markers up to three times."],
      ["Hotbuild keys", "Alt and a letter places a building family (Alt+E extractor, Alt+R power, Alt+F land factory...): press again for the next tier. Every build icon shows its key; change them in Key Bindings. Four presets in Options, Interface: Original, Reforged (Alt), Reforged (single key) and Hotbuild, the classic hotbuild keyboard."],
      ["Cheats", "A game option, Off by default: the game's own cheat keys, and its create-unit menu (Alt+F2) to place any unit. In Skirmish, and in an online lobby when its host turns them on: every player sees it, and the game is not rated."],
      ["Chat tools", "/mute, /unmute, /report and /help in the game's chat; nobody can flood it (5 lines in 10 seconds, a taunt in 15)."],
      ["Formation preview", "Hold the button while you order a move in formation: marks on the ground show where each unit will stand."],
      ["Search in the options", "Type a word at the top of the game's Options and only the settings it fits are listed."],
      ["Campaign unit limit", "Your own army in the campaign can have 500, 750, 1,000 or 1,500 units."],
    ] },
    { area: "AI", who: "Ours and others'", items: [
      ["AI: LOUD", "The AI from LOUD, by Sprouto and the LOUD team, used with their permission. On any map, in Skirmish and online, with its own strength setting."],
      ["AI: M28", "M28AI by maudlin27, in Skirmish and online: nine forms, from Easy to Navy, each also with twice the income and build speed, and with its own game options. In Reforged and Vanilla games. In an online lobby everyone should have the newest launcher: an older one shows these AIs only as “AI”."],
      ["Reforged AI", "Our own AI, in four levels: Novice, Apprentice, Intermediate and Advanced, beside the original game's AIs. It also takes over a player who leaves an online game."],
      ["Advanced", "Reclaims whole fields of wrecks, rocks and trees with crews of engineers and sends a few after the big wrecks; takes every mass point on its half of the map and guards the outer ones; sends its commander forward with an escort against the engineers and extractors that come onto its side; flies bombers behind its scouts over your outer mass points, away from your main base; builds shields and experimentals, and goes for your commander once it is far ahead."],
    ] },
    { area: "Multiplayer", who: "Ours", items: [
      ["Two ways to the server", "When the main server can't be reached, the launcher connects through Moscow by itself, and games can go through a relay nearer to the players. Their data is encrypted between the launchers."],
      ["Online play", "Make an account and host a lobby open to everyone or locked with a code. No port forwarding: games connect through the game server."],
      ["The lobby in the launcher", "Set up an online game like a skirmish: map, options, AIs, every player's start, faction, team and colour, with chat and Ready. The battle starts straight away."],
      ["A player who leaves", "A player who quits or loses their connection no longer stops the game for the others. An AI or a teammate takes over their army until they rejoin (a lobby option), or their army is defeated by the game's own rule, and with the Share on defeat option their units go to a teammate."],
      ["Share on defeat", "A lobby option: a defeated player's units (all but the commander) go to a teammate still in the game, instead of being destroyed."],
      ["Engineering drones for every faction", "A lobby option: every commander may have two helper drones like the UEF commander's, bought with a Drone button in the orders panel."],
      ["Saves online", "Save an online game, then Resume online from a lobby: everyone takes their seat back."],
      ["Replay vault", "Every online game's replay is kept on the server for the players who were in it. Search yours by words, player, map, date or length, watch it, or Rehost it: a battle set up as that one was."],
      ["Ratings", "Rated games move a rating for every player: two sides of players, no AI, no sim mods, three minutes at least, and both sides' games agreeing on who won. Team games and free-for-alls count too."],
      ["Players and match history", "A page for every player: their rating, record, factions and last games, each with its replay. The leaderboard on the Players page."],
      ["Live games", "Watch an online game while it's played, a few minutes behind so nobody learns what the other side is doing now."],
      ["The real game speed", "The clock on the score panel says the speed you asked for and the one the game really keeps, as 12:34 (+20, real +13)."],
      ["Chat rooms", "The Chat page has two public rooms, English and Русский. Join one or both: until you choose, the room in your launcher's language opens. The same rules, mutes, blocks and word filter apply in both."],
      ["Reports and moderation", "Report a player from their page, with the lobby's last chat lines. Mute anyone's chat for yourself. The server's admins can mute, ban and read reports."],
      ["A warning before maintenance", "When the server is about to restart, every launcher and lobby says so beforehand."],
      ["LAN and direct connect", "Host or join on your own network or by address. Every game checks the others' version, so nobody falls out of step."],
      ["Friends", "Add friends from their page: see who is online and where, and their games come first in the lobby list."],
      ["Ranked 1v1", "Join the queue and the server finds you an opponent of about your rating, picks a map, and starts the game."],
      ["Balanced teams", "The host can set a lobby's teams in one click: by rating, top against bottom, left against right, four corners, or free for all. Every player's ping and PC speed show."],
      ["Decapitation", "A victory condition: a team plays on until every commander on it is dead."],
      ["Overflow to allies", "A lobby option: share the resources you can't store with your allies, or lose them."],
      ["Reconnect window", "A player whose connection drops gets up to five minutes (a lobby option) to come back before the game goes on without them."],
      ["Rejoin a battle", "Left a battle, or crashed? Rejoin from the Multiplayer page: your game catches up while the others play on, they wait a few seconds, and the AI hands your army back."],
      ["In-battle notices", "The server's warning before maintenance shows in a running game too."],
      ["Map settings", "The host can leave out the mass points of empty starts, and set how much the map's rocks, trees and wrecks give."],
    ] },
    { area: "Launcher", who: "Ours", items: [
      ["Reforged Survival", "One player against waves that grow every round, with a weekly board of checked runs, and nine more survival maps in the Survival Playground."],
      ["Reforged", "Finds your game, sets up and updates the engine, and keeps itself up to date (every update signed)."],
      ["Skirmish setup", "Every option, factions, teams and colours, quick battles, and spectating, before the game starts."],
      ["Faction logos", "Each faction's own logo as a hologram on its button, lit in the faction's colour when picked. The logos come from your own game."],
      ["Fatboy hologram", "mochegonni's new model of the UEF's Fatboy turns as a hologram on the home page."],
      ["Twenty colours", "The original game's ten army colours and ten more of ours."],
      ["One colour per army", "No two armies can have the same colour, in Skirmish, online lobbies, saved setups and resumed games. A colour another army has shows as taken; a setup that comes with two the same is mended to the first free colours."],
      ["Side bar", "Every page in a bar on the left, grouped, with the open games, friends online and unread chat counted. Your name, rating and state at its foot."],
      ["Games list", "The Multiplayer page shows open games as cards or as a list: search by name, map or host; hide full, modded, other-build or running games; sort by players, newest or rating. A click shows a game's armies, options and mods beside the list; a double click joins it."],
      ["Unit restrictions", "Forbid experimentals, nukes, artillery, air, navy or whole tech tiers, in Skirmish and online lobbies."],
      ["Maps, mods and replays", "Your maps with previews, mods in a window, and your replays and saves in one place."],
      ["Map vault", "Community maps shared by their makers, or with their leave; never the original game's. Get one in a click, or share your own: an admin looks at each first."],
      ["Mod manager", "Install a mod by dropping its .zip or folder on the window, or from the vault in a click; remove one, and see what each needs or can't be on with. Lobbies say which games have mods, and you can hide them; a player missing a vault mod gets it from the lobby."],
      ["Connection test", "Twenty trips to the game's server before you host: how long they take, how many were lost, and what to do about a poor connection."],
      ["Discord status", "Show your Discord friends what you're doing: in a lobby, in a battle, on which map. Off unless you turn it on."],
      ["Community links", "Ko-fi, Patreon, Boosty, Discord and YouTube a click away, at the bottom of every page and on the About page."],
      ["Notifications and more", "A desktop notification when your lobby fills or the game starts; saved setups; password change and reset; send a crash to the developers in one click; UI mods turned on from the Mods window."],
      ["Replay details", "Each replay shows the players by side, their ratings in online games, the mods and the game version it was played on."],
      ["Old replays", "Watch gets the game version a replay was played on and uses it for that replay only (replays from ui-95 on)."],
    ] },
    { area: "Gameplay", who: "The original game", items: [
      ["The original game, as it was", "Reforged plays Supreme Commander: Forged Alliance by its own original scripts and balance, read from your install. Our additions above are our own scripts, laid on top."],
    ] },
  ],

  // The Credits page (requested). Whose work each part is, and its licence.
  // The Credits page's first and largest panel (requested: a large thank-you to invictus-1
  // for FA Remastered, without which the project would not exist)
  tribute: {
    title: "Built on FA Remastered, by invictus-1",
    lead: "Reforged would not exist without FA Remastered, the open-source 64-bit engine for Supreme Commander: Forged Alliance made by invictus-1 and contributors.",
    paragraphs: [
      "Its engine is the base of ours: the 64-bit simulation that plays the original game beat for beat, the Direct3D 12 and Vulkan renderer, and the multi-core simulation.",
      "invictus-1 shared all of it under the MIT licence, so that anyone could take it and build on it. Reforged is built on that generosity.",
    ],
    thanks: "Thank you, invictus-1.",
    link: { key: "faremastered", label: "FA Remastered on GitHub" },
  },

  // (vaultpolish1) The picture of a mod the update manifest lists (Total Mayhem): shipped in the launcher, by the mod's folder name
  vaultModPics: { "total-mayhem-reforged": "media/vault/total-mayhem-reforged.jpg" },

  credits: [
    { title: "Reforged", lines: [
      ["Created by", "Drexila"],
      ["What it is", "An unofficial fan project. Not affiliated with or endorsed by Square Enix, Gas Powered Games or the makers of the software it builds on."],
    ] },
    { title: "The game", lines: [
      ["Supreme Commander: Forged Alliance", "Gas Powered Games, 2007; originally published by THQ. You need your own copy: Reforged plays it from your install and never copies or changes it."],
      ["Trademarks", "\u201CSupreme Commander\u201D and \u201CForged Alliance\u201D are trademarks of their owners."],
    ] },
    { title: "The engine", lines: [
      ["FA Remastered", "invictus-1 and contributors, MIT licence. Reforged's engine is our fork of it."],
      ["Unit models", "FA Remastered by invictus-1 (free for any use)"],
    ] },
    // (2026-12-08: the Fatboy model's maker agreed to its publication with credit to mochegonni)
    { title: "Art", lines: [
      ["The Fatboy model", "mochegonni: the new model of the UEF's Fatboy, in the game (Options, Video, Fatboy Model) and as the hologram on the home page. Thank you!"],
    ] },
    // (0.23.14: the flags beside players' names)
    { title: "Flags", lines: [
      ["country-flag-icons", "catamphetamine and contributors, MIT licence: the flags beside players' names."],
    ] },
    // (2026-12-09 night: the mod vault's first mod, MIT; its readme's credits)
    { title: "Mods in the vault", lines: [
      ["Total Mayhem (Reforged edition)", "Burnie22 (author); OrangeKnight and Brandon (models, textures); adamstrange (custom sounds); Domino (scripts); with thanks to DDDX; and the community maintainers of its MIT copy. MIT licence. Our edition only makes it play on the original game's scripts: no balance changes."],
      ["Commander Survival Kit", "CDRMV, MIT licence. Credited in it: Illumination (the Second Construction Panel the windows grew from), FBP Orbital and SupremeWarfare4k (the Space window), Uveso (thanks for help), Sean “Balthazar” Wheeldon (BrewLAN, the idea of the beacons). Their work has no licence stated and is used with credit. Ported to Reforged by the Reforged project."],
      ["Cinematics - Live Camera Control", "Jip · MIT licence"],
      ["Gesture to delete engineering commands", "Jip · MIT licence"],
      ["Keybind Trainer", "Lightningbulb · Apache-2.0 licence"],
      ["BlackOps Unleashed Units", "Lt_hawkeye. No licence stated: used with credit, and removed if its maker asks. Taken from LOUD’s public repository; the CREDITS.md inside names everyone its files credit. Ported to Reforged by the Reforged project."],
      ["BlackOps Advanced Command Units", "Exavier Macbeth. No licence stated: used with credit, and removed if its maker asks. Taken from LOUD’s public repository; the CREDITS.md inside names everyone its files credit. Ported to Reforged by the Reforged project."],
    ] },
    // (vaultpolish1: the maps in the community vault, each with its maker(s) and licence as the vault records them; versions of one map are one line)
    { title: "Maps in the vault", lines: [
      ["Reforged generated maps", "Basalt Crown, Broken Anchorage, Cinder Shelf, Copper Basin, Glasswater, Juniper Cut, Long Divide, Night Ferry, Salt Meridian, Split Current, Twin Escarpments, Whitecap Reach: made by the Reforged project with the Neroxis Map Generator (MIT licence), several sizes."],
      ["Survival Arena, Survival Arena: River, Reforged Survival: Crater", "Made by the Reforged project · CC BY-NC-SA 4.0"],
      ["Survival Horde EE", "Mikzau (original Survival Horde map); EntropyWins (Entropy Edition changes) · GPL-2.0"],
      ["Survival 5th Dimension Center EE", "Gurzil, Duck_41, Phelom, Spoon and EntropyWins (named in the map’s own description and README) · BSD-3-Clause"],
      ["Beach Survival EE", "Satan_ (modification of Desert Swarm v1c Beta) and EntropyWins (named in the map’s own description) · BSD-3-Clause"],
      ["Survival Versus", "Commander-Chronicles, TV-Nobby and Diegobah (original Final Rush Pro 4); ozonex (fixes); EntropyWins (Survival Versus, version 5 and later); JuiceBoy (version 5 preview image); other contributors are named in its README.md · GPL-2.0"],
      ["Supreme Tower Defence", "brgmnn (map and scripts; the copyright holder is named in its LICENSE); the scripting is based on Packer’s Survival Genesis script · MIT"],
      ["Genesis of the Order Survival", "Jammer (the map’s own script header and README); special thanks to Jip · CC BY-NC-SA 4.0"],
      ["Project Tabula", "IndexLibrorum (also named Prohibitorum) · CC BY-NC-SA 4.0"],
      ["Project Luminary", "IndexLibrorum (also named Prohibitorum) · CC BY-NC-SA 4.0"],
      ["Project Albus", "IndexLibrorum (also named Prohibitorum) · CC BY-NC-SA 4.0"],
      ["Project Luminary Maxima", "IndexLibrorum (also named Prohibitorum) · CC BY-NC-SA 4.0"],
      ["Archsimkats Valley (1v1)", "Jip (map), designed in collaboration with Archsimkat (named in the repository README) · CC BY-NC-SA 4.0"],
      ["Distortion", "Not named in the map’s files · CC BY-NC-SA 4.0"],
      ["Lily Pads", "Jip (map); made on the request of a community member named in the map description · CC BY-NC-SA 4.0"],
      ["Battle of the Craters", "Jip (map, made from scratch); inspired by the map Astro Crater by BRS_Astro, as the map description says · CC BY-NC-SA 4.0"],
      ["Islet", "Jip · CC BY-NC-SA 4.0"],
      ["Pool of Entropy", "Jip · CC BY-NC-SA 4.0"],
      ["Rainmakers Survival", "Jip · CC BY-NC-SA 4.0"],
      ["Caldera", "Tanksy · CC0-1.0"],
      ["Hills of Havoc", "Unknown author (the source names none); tailored for the source project by Axle · CC0-1.0"],
      ["Shards (80 km)", "Not named in the source (an upscale of the map “Shards”) · CC0-1.0"],
      ["Aeon Illuminate Survival", "Jammer (map); EntropyWins (script enhancements); script based on Extreme V3FA · no licence stated"],
    ] },
    // ([mapgen] launcher 0.19.0: the map generator, used as it is; each player's launcher downloads it)
    { title: "Generated maps", lines: [
      ["Neroxis Map Generator", "The Neroxis Map Generator project's contributors, MIT licence. Each player's launcher downloads it from the project's own release the first time a generated map is needed, and checks it before use. It brings its own Java runtime (OpenJDK, GPLv2 with the Classpath Exception)."],
    ] },
    { title: "AI", lines: [
      ["Reforged AI", "Ours, in four levels."],
      ["The original game's AIs", "Gas Powered Games, from your own install."],
      // (2026-12-21: LOUD AI and its makers)
      ["LOUD AI", "Sprouto and the LOUD team: LOUD’s skirmish AI, in the game as “AI: LOUD”, used and changed for Reforged with the LOUD developer’s permission (not under the MIT licence; see ui/data/loud/NOTICE.md and CREDITS in the game build). Its full contributor list ships with it."],
      ["M28AI", "maudlin27 (github.com/maudlin27/M28AI), CC BY-NC-SA 4.0, changed for Reforged: in the game as “AI: M28”. Not under this project’s MIT licence; non-commercial. The licence, the people its files thank and the list of changes are in mods/M28AI-Reforged of the game build."],
      ["LOUD mode", "The launcher’s LOUD tab plays your own LOUD install. LOUD by Sprouto and the LOUD team."],
    ] },
    { title: "Ratings", lines: [
      ["The method", "Ruby C. Weng and Chih-Jen Lin, “A Bayesian Approximation Method for Online Ranking” (Journal of Machine Learning Research, 2011). Our own code, written from the paper."],
    ] },
    // (2026-12-05, the review: every library compiled into the game named; the licence texts ship in the game
    // build's licenses folder, tools/release_licenses.py, and the launcher's in licenses/THIRD-PARTY-NOTICES.txt)
    { title: "Open-source software in the game", lines: [
      ["Lua 5.0", "Tecgraf, PUC-Rio (MIT-style licence)"],
      ["mimalloc 2.1.7", "Microsoft Corporation, Daan Leijen (MIT)"],
      ["zlib 1.3.1", "Jean-loup Gailly and Mark Adler (zlib licence)"],
      ["AMD FidelityFX Super Resolution 1 and 3", "Advanced Micro Devices, Inc. (MIT)"],
      ["The Vulkan headers", "The Khronos Group Inc. (Apache 2.0 or MIT)"],
      ["pl_mpeg", "Dominic Szablewski (MIT)"],
      ["stb_image and stb_truetype", "Sean Barrett (MIT or public domain)"],
      ["DirectX Shader Compiler 1.9.2609", "Microsoft Corporation and the LLVM project (University of Illinois/NCSA licence), with SPIRV-Tools (Apache 2.0), SPIRV-Headers (MIT-style), DirectX-Headers (MIT) and the HLSL standard headers (Apache 2.0 with LLVM Exceptions). Built by the Reforged project from Microsoft's open-source code; it comes with the game build."],
    ] },
    { title: "Open-source software in the launcher", lines: [
      ["Tauri", "The Tauri Programme (MIT or Apache 2.0)"],
      ["Rust libraries", "264 crates, each under its own licence (MIT, Apache 2.0, BSD, MPL 2.0 and others): every one listed with its licence text in licenses/THIRD-PARTY-NOTICES.txt"],
      ["NSIS", "The installer (zlib/libpng licence)"],
      ["Microsoft Edge WebView2", "Microsoft, under Microsoft's terms (installed by Windows or from Microsoft)"],
    ] },
  ],

  // The About page (requested: an About page on what the game means to its creator and how Reforged
  // extends Supreme Commander: Forged Alliance). In the creator's own voice: edit freely.
  about: {
    title: "About Reforged",
    paragraphs: [
      "I grew up playing Supreme Commander: Forged Alliance, and I loved it. Huge armies, experimentals, and battles you could zoom out to see whole. Few games ever gave me that feeling, and I never stopped coming back to it.",
      "Reforged is my extension of Supreme Commander: Forged Alliance. It is not a new game and not a replacement: it plays the game you already own on a 64-bit engine, with online play, saved games and this launcher.",
      "You need your own copy of Supreme Commander: Forged Alliance to play. Reforged reads it from your install and never changes it.",
    ],
    signature: "Drexila",
    // (requested: the links on the About page with a request for tips to support the project)
    support: {
      title: "Support Reforged",
      paragraphs: [
        "Reforged is free, and it stays free. Nothing in the game is sold or unlocked: every player gets the same game.",
        "If you enjoy it, a tip helps keep the online server running and the project going. Every bit is appreciated.",
      ],
    },
  },

  // The project's pages (2026-12-06). The launcher opens only these: the Rust side reads the same keys'
  // addresses from launcher/online.json ("links"), so a change goes in both places. `url` is for a browser preview.
  links: [
    { key: "kofi", name: "Ko-fi", label: "Leave a tip on Ko-fi", url: "https://ko-fi.com/reforgedprojects" },
    { key: "patreon", name: "Patreon", label: "Support on Patreon", url: "https://www.patreon.com/cw/ReforgedProjects" },
    { key: "boosty", name: "Boosty", label: "Support on Boosty", url: "https://boosty.to/reforgedprojects" },
    { key: "discord", name: "Discord", label: "Join the Discord", url: "https://discord.gg/Jf9KnfsHf" },
    { key: "youtube", name: "YouTube", label: "Watch on YouTube", url: "https://www.youtube.com/channel/UC1tOkNCsOZBtmi5TR_DjiDg" },
  ],

  // Found by the engine at its last start (its log); the backend reads them live later.
  mods: [
    { uid: "ultra-shields-fix", name: "Ultra Shields fix", version: "1", kind: "Fix",
      note: "For the Ultra Shields mod: its two experimental UEF shields become one. Used by itself when that mod is on." },
    { uid: "campaignbranch", name: "Campaign Branch", version: "1", kind: "Game", note: "Ships with the game data." },
    { uid: "chess", name: "Chess", version: "1", kind: "Game", note: "Ships with the game data." },
    { uid: "nothingbuttime", name: "Nothing But Time", version: "1", kind: "Game", note: "Ships with the game data." },
    { uid: "resourcerich", name: "Resource Rich", version: "1", kind: "Game", note: "Ships with the game data." },
    { uid: "retirement", name: "Retirement", version: "1", kind: "Game", note: "Ships with the game data." },
  ],
};

// Whether an AI is one an option asks for (`needsAI`): a key, a key's beginning with a star behind it ("m28*"), or a list of either
window.LAUNCHER_DATA.aiFits = (needs, key) => [].concat(needs).some((n) => (n.endsWith("*") ? String(key || "").startsWith(n.slice(0, -1)) : key === n));

// Whether an option marked `picked` goes to a game of build ui-`build` played with `options`: the build knows it, the option it needs is on
// (not asked with `anyway`: a lobby's setup keeps the pick while Survival is off, as it keeps the other wave settings), it is not for
// Reforged in a Vanilla game, and the value is one of its own and not the default (the game's own default is the same)
window.LAUNCHER_DATA.optSent = (o, options, build, anyway) => !!build && build >= (o.since || 0) && (anyway || ((!o.needs || String(options[o.needs[0]]) === o.needs[1]) && !(o.reforged && options.ReforgedMode === "vanilla")))
  && String(options[o.key]) !== String(o.def) && o.values.some(([v]) => v === String(options[o.key]));
