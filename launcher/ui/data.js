// Static data for the launcher UI. Keys and values are the ones the engine's session file takes
// (FA-Remaster: sim/session.h SessionFromGameConfig; the original game's own lobby options, and ours in
// ui/data/stock/hook/lua/ui/lobby/lobbyOptions.lua). Since 2026-12-01 the game plays on the original game's own scripts
// alone, with our own layer on top (the user's decision).
// Status: written 2026-11-27.

window.LAUNCHER_DATA = {
  // (the name: "Reforged", the user, 2026-12-01; one place to change it. Unofficial and fan-made, said wherever it shows)
  appName: "Reforged",
  appTagline: "Unofficial · Fan-made · 64-bit",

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

  // AIPersonality keys: the Reforged AI, ours (the fork's ui/data/reforged/ai.lua; Extreme is in its code, not
  // offered), then the original game's own AIs (its own keys: every game build plays them). The classic ones were
  // listed from ui-29 to ui-30, out from launcher 0.11.0 (the user, 2026-12-01) and back from launcher 0.14.0 (the user,
  // 2026-12-05: "drop back in the games classic ai"). since: the game build that has the AI.
  // out (launcher 0.16.5, game ui-48; 2026-12-08, the user: "our reforged ai is broken and causing the game to crash
  // after sometime ... remove the reforged AI for now. We will bring it back once fixed"): not offered; kept so that old
  // games and lobbies still name it, and `now` is the game's own AI that plays such a seat (the game build does the same
  // for any launcher). Take `out` away to offer it again.
  ais: [
    { key: "reforged_novice", name: "Reforged AI: Novice", group: "Reforged", since: 27, out: true, now: "easy" },
    { key: "reforged_apprentice", name: "Reforged AI: Apprentice", group: "Reforged", since: 27, out: true, now: "medium" },
    { key: "reforged", name: "Reforged AI: Intermediate", group: "Reforged", since: 25, out: true, now: "medium" },
    { key: "reforged_advanced", name: "Reforged AI: Advanced", group: "Reforged", since: 27, out: true, now: "adaptive" },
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
  ],

  // Game options shown in the skirmish setup. `def` is the default value key.
  options: [
    // (2026-12-06, the user: "add a toggle into multiplayer and skirmish to play vanilla FA without my additional scripts. So
    // it will be reforged or vanilla": the fork's ui/data/reforged/mode.lua and its data/fixes-stock hooks; ui-43. In Vanilla
    // the options marked `reforged`, a value marked "reforged" (4th item) and the Reforged AIs are not offered)
    { key: "ReforgedMode", label: "Game Mode", group: "Mode", def: "reforged", since: 43,
      help: "Reforged: the game with Reforged's additions (the score board and economy panel, attack-move, reclaim labels, area reclaim, hotbuild, Share on Defeat and the rest). Vanilla: Forged Alliance as it shipped, on the new engine: the game's own interface, rules and AIs.",
      values: [["reforged", "Reforged"], ["vanilla", "Vanilla Forged Alliance"]] },
    { key: "RemasterSimOrder", label: "Simulation", group: "Performance", def: "parallel",
      help: "Multi-core uses every processor core. Classic runs on one core, exactly as the original game did.",
      values: [["parallel", "Multi-core"], ["original", "Classic (one core)"]] },
    { key: "UnitCap", label: "Unit Cap", group: "Game", def: "1000",
      help: "Per army. Built for very large battles.",
      values: [["500", "500"], ["1000", "1000"], ["1500", "1500"], ["2000", "2000"], ["4000", "4000"], ["8000", "8000"]] },
    // (a value's third item: the game build that has it, ui-n or later; Decapitation is our victory.lua hook, ui-36)
    { key: "Victory", label: "Victory Condition", group: "Game", def: "demoralization",
      help: "Assassination: an army is out when its commander dies. Decapitation: a team plays on until every commander on it is dead. Supremacy: until its buildings and engineers are gone. Annihilation: until every unit is gone.",
      values: [["demoralization", "Assassination"], ["decapitation", "Decapitation", 36, "reforged"], ["domination", "Supremacy"], ["eradication", "Annihilation"], ["sandbox", "Sandbox"]] },
    { key: "FogOfWar", label: "Fog of War", group: "Game", def: "explored",
      values: [["explored", "Explored"], ["none", "None"]] },
    // (the original game's own option, read by the engine: sim/session.cpp; the user, 2026-12-01: "selecting time slowing
    // or increasing as an option in the lobby is gone and I would like it back". Adjustable first: the original's own
    // single-player games always were, and the launcher had sent Normal, so + and - did nothing)
    { key: "GameSpeed", label: "Game Speed", group: "Game", def: "adjustable",
      help: "Adjustable: speed the game up or slow it down while you play, with the + and - keys (Increase / Decrease Game Speed in Key Bindings). Normal and Fast keep one speed for the whole game.",
      values: [["adjustable", "Adjustable"], ["normal", "Normal"], ["fast", "Fast (+4)"]] },
    // (online lobbies only: the user, 2026-11-30, "have an AI take over someones spot if they leave or disconnect";
    // our fixes' aibrain.lua hook)
    // (out: not offered while the Reforged AI is out, launcher 0.16.5; the game build then lets no AI take over)
    { key: "SC64AITakeover", label: "When a Player Leaves", group: "Game", def: "on", online: true, reforged: true, out: true,
      help: "An AI takes over the army of a player who leaves or loses their connection, or their army is defeated (the game's own rule).",
      values: [["on", "An AI takes over"], ["off", "Their army is defeated"]] },
    // (ours, 2026-12-01: the fork's data/fixes-stock aibrain.lua hook)
    { key: "ReforgedShare", label: "Share on Defeat", group: "Game", def: "allies", reforged: true,
      help: "What becomes of a defeated player's units: given to a teammate still in the game (all but the commander), or destroyed as in the original game.",
      values: [["allies", "Given to a teammate"], ["off", "Destroyed (original)"]] },
    // (ours, 2026-12-01; the user: "the little helper drones exclusive to UEF should be made an option in the lobby to apply
    // to every faction": the fork's data/fixes-stock SimCallbacks.lua ReforgedDrone and its orders panel button)
    { key: "ReforgedDrones", label: "Engineering Drones", group: "Game", def: "uef", reforged: true,
      help: "Every Faction: each commander may have two helper drones like the UEF commander's. The others buy them with the Drone button in the orders panel, at the UEF upgrade's cost (120 mass, 2,400 energy). Their drones assist, repair, reclaim and capture.",
      values: [["uef", "UEF only (original)"], ["all", "Every faction"]] },
    // (ours, 2026-12-01, the QoL list's "Overflow switch": the fork's data/fixes-stock simInit.lua; ui-36)
    { key: "ReforgedOverflow", label: "Overflow to Allies", group: "Game", def: "on", since: 36, reforged: true,
      help: "On: what a player can't store goes to allies with room (each player can still switch theirs off in Diplomacy). Off: it is lost, and nobody can switch it on.",
      values: [["on", "Shared with allies"], ["off", "Lost"]] },
    // (ours, the QoL list's "A longer reconnect window": the engine's network game, sim/session.cpp; ui-36)
    { key: "ReforgedReconnect", label: "Reconnect Window", group: "Game", def: "60", online: true, since: 36,
      help: "How long a player whose connection drops may take to come back before the game goes on without them. Every player can still eject them sooner from the game's own waiting dialog.",
      values: [["10", "10 seconds (original)"], ["30", "30 seconds"], ["60", "1 minute"], ["120", "2 minutes"], ["300", "5 minutes"]] },
    { key: "NoRushOption", label: "No Rush", group: "Game", def: "Off",
      values: [["Off", "Off"], ["5", "5 min"], ["10", "10 min"], ["20", "20 min"]] },
    { key: "RemasterDayStart", label: "Time of Day", group: "World", def: "morning",
      values: [["map", "Map's own light"], ["dawn", "Dawn"], ["morning", "Morning"], ["noon", "Noon"], ["afternoon", "Afternoon"],
               ["dusk", "Dusk"], ["night", "Night"], ["random", "Random"]] },
    { key: "RemasterDayLength", label: "Length of Day", group: "World", def: "20",
      values: [["still", "Time stands still"], ["5", "5 min"], ["10", "10 min"], ["20", "20 min"], ["30", "30 min"],
               ["45", "45 min"], ["60", "60 min"], ["90", "90 min"], ["120", "120 min"]] },
    { key: "RemasterWeather", label: "Weather", group: "World", def: "changing",
      values: [["changing", "Changing"], ["cold", "Changing, cold"], ["dry", "Changing, dry"], ["none", "None"], ["clear", "Always clear"],
               ["cloudy", "Always cloudy"], ["overcast", "Always overcast"], ["rain", "Always rain"], ["storm", "Always storm"],
               ["fog", "Always fog"], ["snow", "Always snow"]] },
    { key: "RemasterMapEdge", label: "Map Edge", group: "World", def: "beyond",
      values: [["beyond", "No machinery"], ["frame", "Machinery (original)"], ["mirror", "Mirrored map"]] },
  ],

  // Units that can't be built (the user, 2026-11-30: "select units to prevent them from being built just like in the
  // original game. Example is nuke and experimental"): presets of our own (built in the fork's data/fixes-stock simInit.lua),
  // kept in the options as RestrictedCategories, "T4,NUKET3ML", and handed to the game as its list.
  restrictions: [
    ["T4", "Experimentals"], ["NUKET3ML", "Nuke launchers"], ["NUKENAVAL", "Nuke submarines"], ["NUKET4ML", "Experimental missile launcher"],
    ["NUKET3DEF", "Anti-nuke defense"], ["TMLBASE", "Tactical missile launchers"], ["TMLMOBILE", "Mobile missile launchers"],
    ["T3ARTY", "Heavy artillery"], ["T4ARTY", "Experimental artillery"], ["SATELLITE", "Satellites"], ["PARAGON", "Paragon"],
    // (tier presets leave engineers, factories and economy buildings buildable, so a game can still be played: the
    // user, 2026-11-30, "tier one can't be built")
    ["T3", "All tech 3"], ["T2", "All tech 2"], ["T1", "All tech 1"], ["AIR", "All air units"], ["NAVAL", "All navy"],
  ],

  // The engine (a browser's preview only; the app reads launcher/engines/*.json). One engine, fixed: the user,
  // 2026-11-30, "lock the option to change the engine".
  engines: [
    { id: "fa-remaster-fork", name: "Reforged", version: "ui-48", build: "09dc0047", bits: 64, default: true,
      launches: ["skirmish", "replay", "menu", "online", "continue", "lan", "join"] },
  ],

  // The patch notes page: what is different from the original Supreme Commander: Forged Alliance, by area (the user,
  // 2026-12-01: "list out the changes from the original game and the incorporation of the engine ... engine, quality of
  // life, AI, multiplayer"). Only what this build has. `who`: whose work it is (the Credits page says more).
  version: "Preview · launcher 0.16.5 · game build ui-48",
  changes: [
    { area: "Engine", who: "FA Remastered, and our fork of it", items: [
      ["A new 64-bit engine", "The game runs on FA Remastered's engine instead of the 2007 one. No 4 GB memory limit, so no out-of-memory crashes in long or huge games."],
      ["Battles of 50,000 units", "Measured on our test PC: a 50,000-unit battle holds normal game speed, at about 22 frames a second in a 1600x900 window."],
      ["Every processor core", "The simulation spreads big battles over all your cores, and every player's game stays exactly the same. Classic (one core) is still an option."],
      ["Bigger armies", "Unit cap up to 8,000 per army."],
      ["A modern renderer", "Direct3D 12 or Vulkan. The game's own graphics settings still apply, and Upscaling (FSR 1 and 3), Render Scale and frame-rate caps are added."],
      ["Your own copy of the game", "Reforged reads your Supreme Commander: Forged Alliance install and never copies or changes it."],
    ] },
    { area: "Graphics and world", who: "FA Remastered", items: [
      ["Day and night", "A real sky with sun, moon and stars. Pick the time of day and how long a day lasts in the lobby."],
      ["Weather", "Clouds, rain, storms with lightning, fog and snow, the same for every player. Rain wets the ground; snow settles and melts."],
      ["Beyond the map's edge", "The land and sea go on past the edge of the map, instead of the machinery frame (still a choice)."],
      ["Remastered effects", "Remade effects, hot shell tracers, and light from shots and explosions in the dark."],
      ["Your choice", "Every new look can be switched back to the original in Options, under Remastered."],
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
      ["Hotkey labels and upgrades on one bar", "Order buttons show their keys, and a commander's upgrades of every slot show together."],
      ["Range rings for any unit", "Hover an enemy to see its weapon and intel ranges. Strategic icons can be made up to twice as big, mass markers three times."],
      ["Hotbuild keys", "Alt and a letter places a building family (Alt+E extractor, Alt+R power, Alt+F land factory...): press again for the next tier. Every build icon shows its key; change them in Key Bindings."],
      ["Chat tools", "/mute, /unmute, /report and /help in the game's chat; nobody can flood it (5 lines in 10 seconds, a taunt in 15)."],
    ] },
    { area: "AI", who: "Ours", items: [
      ["The Reforged AI is out for now", "It could crash long games, so this update takes it out until it is fixed. The original game's AIs play in the meantime (Easy, Normal, Adaptive, Rush, Turtle, Tech and the cheating ones), also in any setup or rehost that names the Reforged AI."],
      ["Advanced", "Reclaims whole fields of wrecks, rocks and trees with crews of engineers and sends a few after the big wrecks; takes every mass point on its half of the map and guards the outer ones; sends its commander forward with an escort against the engineers and extractors that come onto its side; flies bombers behind its scouts over your outer mass points, away from your main base; builds shields and experimentals, and goes for your commander once it is far ahead."],
    ] },
    { area: "Multiplayer", who: "Ours", items: [
      ["Online play", "Make an account with an invite code and host a lobby open to everyone or locked with a code. No port forwarding: games connect through our server."],
      ["The lobby in the launcher", "Set up an online game like a skirmish: map, options, AIs, every player's start, faction, team and colour, with chat and Ready. The battle starts straight away."],
      ["A player who leaves", "A player who quits or loses their connection no longer stops the game for the others. Their army is defeated by the game's own rule, and with Share on Defeat their units go to a teammate. (The AI takeover comes back with the Reforged AI.)"],
      ["Share on defeat", "A lobby option: a defeated player's units (all but the commander) go to a teammate still in the game, instead of being destroyed."],
      ["Engineering drones for every faction", "A lobby option: every commander may have two helper drones like the UEF commander's, bought with a Drone button in the orders panel."],
      ["Saves online", "Save an online game, then Resume online from a lobby: everyone takes their seat back."],
      ["Replay vault", "Every online game's replay goes to the vault. Search it by words, player, map, date or length, watch any game, or Rehost it: a battle set up as that one was."],
      ["Ratings", "Rated games move a rating for every player: two sides of players, no AI, no sim mods, three minutes at least, and both sides' games agreeing on who won. Team games and free-for-alls count too."],
      ["Players and match history", "A page for every player: their rating, record, factions and last games, each with its replay. The best rated on the Players page."],
      ["Live games", "Watch an online game while it's played, a few minutes behind so nobody learns what the other side is doing now."],
      ["The real game speed", "The clock on the score panel says the speed you asked for and the one the game really keeps, as 12:34 (+20, real +13)."],
      ["Reports and moderation", "Report a player from their page, with the lobby's last chat lines. Mute anyone's chat for yourself. The server's admins can mute, ban and read reports."],
      ["A warning before maintenance", "When the server is about to restart, every launcher and lobby says so beforehand."],
      ["LAN and direct connect", "Host or join on your own network or by address. Every game checks the others' version, so nobody falls out of step."],
      ["Friends", "Add friends from their page: see who is online and where, and their games come first in the lobby list."],
      ["Ranked 1v1", "Join the queue and the server finds you an opponent of about your rating, picks a map, and starts the game."],
      ["Balanced teams", "The host can set a lobby's teams in one click: by rating, top against bottom, left against right, four corners, or free for all. Every player's ping and PC speed show."],
      ["Decapitation", "A victory condition: a team plays on until every commander on it is dead."],
      ["Overflow to allies", "A lobby option: share the resources you can't store with your allies, or lose them."],
      ["Reconnect window", "A player whose connection drops gets up to five minutes (a lobby option) to come back before the game goes on without them."],
      ["Rejoin a battle", "Left a battle, or crashed? Rejoin from the Multiplayer page: your game catches up while the others play on. For now a player who leaves loses their army (above), so rejoining comes into its own again with the Reforged AI."],
      ["In-battle notices", "The server's warning before maintenance shows in a running game too."],
    ] },
    { area: "Launcher", who: "Ours", items: [
      ["Reforged", "Finds your game, sets up and updates the engine, and keeps itself up to date (every update signed)."],
      ["Skirmish setup", "Every option, factions, teams and colours, quick battles, and spectating, before the game starts."],
      ["Faction logos", "Each faction's own logo as a hologram on its button, lit in the faction's colour when picked. The logos come from your own game."],
      ["Fatboy hologram", "mochegonni's new model of the UEF's Fatboy turns as a hologram on the home page."],
      ["Twenty colours", "The original game's ten army colours and ten more of ours."],
      ["Unit restrictions", "Forbid experimentals, nukes, artillery, air, navy or whole tech tiers, in Skirmish and online lobbies."],
      ["Maps, mods and replays", "Your maps with previews, mods in a window, and your replays and saves in one place."],
      ["Map vault", "Community maps shared by their makers, or with their leave; never the original game's. Get one in a click, or share your own: an admin looks at each first."],
      ["Mod manager", "Install a mod by dropping its .zip or folder on the window, remove one, and see what each needs or can't be on with. Lobbies say which games have mods, and you can hide them."],
      ["Connection test", "Twenty trips to the game's server before you host: how long they take, how many were lost, and what to do about a poor connection."],
      ["Discord status", "Show your Discord friends what you're doing: in a lobby, in a battle, on which map. Off unless you turn it on."],
      ["Community links", "Ko-fi, Patreon, Discord and YouTube a click away, at the bottom of every page and on the About page."],
      ["Notifications and more", "A desktop notification when your lobby fills or the game starts; saved setups; password change and reset; send a crash to the developers in one click; UI mods turned on from the Mods window."],
    ] },
    { area: "Gameplay", who: "The original game", items: [
      ["The original game, as it was", "Reforged plays Supreme Commander: Forged Alliance by its own original scripts and balance, read from your install. Our additions above are our own scripts, laid on top."],
    ] },
  ],

  // The Credits page (the user, 2026-12-01: "make a credits section"). Whose work each part is, and its licence.
  // The Credits page's first and largest panel (the user, 2026-12-06: "the credits page [must] thank invictus-1 and his
  // work on fa-remastered ... a huge creditation ... since the project wouldn't be possible without it")
  tribute: {
    title: "Built on FA Remastered, by invictus-1",
    lead: "Reforged would not exist without FA Remastered, the open-source 64-bit engine for Supreme Commander: Forged Alliance made by invictus-1 and contributors.",
    paragraphs: [
      "Its engine is the heart of ours: the 64-bit simulation that plays the original game faithfully, beat for beat; the modern renderer; and the simulation that uses many cores, which is what makes battles of tens of thousands of units possible. In our own tests on the same PC, it was the only engine of four that held real time at 50,000 units.",
      "invictus-1 shared all of it under the MIT licence, so that anyone could take it and build on it. Reforged is built on that generosity.",
    ],
    thanks: "Thank you, invictus-1.",
    link: { key: "faremastered", label: "FA Remastered on GitHub" },
  },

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
    ] },
    // (2026-12-08, the user: the Fatboy model's maker "said its fine to post and give credit to mochegonni for it")
    { title: "Art", lines: [
      ["The Fatboy model", "mochegonni: the new model of the UEF's Fatboy, in the game and as the hologram on the home page. Thank you!"],
    ] },
    { title: "AI", lines: [
      ["Reforged AI", "Ours, in four levels. Out for now while we fix a crash; back in a later update."],
      ["The original game's AIs", "Gas Powered Games, from your own install."],
    ] },
    { title: "Ratings", lines: [
      ["The method", "Ruby C. Weng and Chih-Jen Lin, “A Bayesian Approximation Method for Online Ranking” (Journal of Machine Learning Research, 2011). Our own code, written from the paper."],
    ] },
    // (2026-12-05, the user's review: every library compiled into the game named; the licence texts ship in the game
    // build's licenses folder, tools/release_licenses.py, and the launcher's in licenses/THIRD-PARTY-NOTICES.txt)
    { title: "Open-source software in the game", lines: [
      ["Lua 5.0", "Tecgraf, PUC-Rio (MIT-style licence)"],
      ["mimalloc 2.1.7", "Microsoft Corporation, Daan Leijen (MIT)"],
      ["zlib 1.3.1", "Jean-loup Gailly and Mark Adler (zlib licence)"],
      ["AMD FidelityFX Super Resolution 1 and 3", "Advanced Micro Devices, Inc. (MIT)"],
      ["The Vulkan headers", "The Khronos Group Inc. (Apache 2.0 or MIT)"],
      ["pl_mpeg", "Dominic Szablewski (MIT)"],
      ["stb_image and stb_truetype", "Sean Barrett (MIT or public domain)"],
      ["DirectX Shader Compiler 1.9.2609", "Microsoft Corporation and the LLVM project (University of Illinois/NCSA licence and Microsoft's terms). The launcher fetches Microsoft's official release from GitHub, checks it, and keeps it beside the game."],
    ] },
    { title: "Open-source software in the launcher", lines: [
      ["Tauri", "The Tauri Programme (MIT or Apache 2.0)"],
      ["Rust libraries", "264 crates, each under its own licence (MIT, Apache 2.0, BSD, MPL 2.0 and others): every one listed with its licence text in licenses/THIRD-PARTY-NOTICES.txt"],
      ["NSIS", "The installer (zlib/libpng licence)"],
      ["Microsoft Edge WebView2", "Microsoft, under Microsoft's terms (installed by Windows or from Microsoft)"],
    ] },
  ],

  // The About page (the user, 2026-12-01: "an about section of how I loved the game growing up and reforged is an
  // extension of Supreme Commander Forged Alliance"). In the creator's own voice: edit freely.
  about: {
    title: "About Reforged",
    paragraphs: [
      "I grew up playing Supreme Commander: Forged Alliance, and I loved it. Huge armies, experimentals, and battles you could zoom out to see whole. Few games ever gave me that feeling, and I never stopped coming back to it.",
      "Reforged is my extension of Supreme Commander: Forged Alliance. It is not a new game and not a replacement: it plays the game you already own on a modern 64-bit engine, so battles can be far bigger than the original could ever handle, with online play, saved games, a new AI and a launcher that ties it all together.",
      "You need your own copy of Supreme Commander: Forged Alliance to play. Reforged reads it from your install and never changes it.",
    ],
    signature: "Drexila",
    // (the user, 2026-12-06: "put them in the about page asking for tips to support the project")
    support: {
      title: "Support Reforged",
      paragraphs: [
        "Reforged is free, and it stays free. Nothing in the game is sold or unlocked: every player gets the same game.",
        "If you enjoy it, a tip helps keep the online server running and the project going. Every bit is appreciated.",
      ],
    },
  },

  // The project's pages (2026-12-06, the user's links). The launcher opens only these: the Rust side reads the same keys'
  // addresses from launcher/online.json ("links"), so a change goes in both places. `url` is for a browser preview.
  links: [
    { key: "kofi", name: "Ko-fi", label: "Leave a tip on Ko-fi", url: "https://ko-fi.com/reforgedprojects" },
    { key: "patreon", name: "Patreon", label: "Support on Patreon", url: "https://www.patreon.com/cw/ReforgedProjects" },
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
