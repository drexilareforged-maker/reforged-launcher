// Every lobby option's default as the original game's own lobby launches it (its /lua/ui/lobby/lobbyOptions.lua,
// globalOpts and teamOptions, with FA Remastered's Remaster* options added by ui/data/stock/hook): read from the game
// itself, 2026-12-01 (a headless run of the fork on the original's scripts; values only). The launcher starts from
// these, then sets its own (api.js) and the player's choices. Before 2026-12-01: another lobby's, from tools/lobby_defaults.py.
window.LOBBY_DEFAULTS = {
 "CheatsEnabled": "false",
 "CivilianAlliance": "enemy",
 "FogOfWar": "explored",
 "GameSpeed": "normal",
 "NoRushOption": "Off",
 "PrebuiltUnits": "Off",
 "RemasterDayLength": "20",
 "RemasterDayStart": "morning",
 "RemasterMapEdge": "beyond",
 "RemasterSimOrder": "parallel",
 "RemasterWatchAfterDefeat": "on",
 "RemasterWeather": "changing",
 "TeamLock": "locked",
 "TeamSpawn": "random",
 "Timeouts": "3",
 "UnitCap": "500",
 "Victory": "demoralization"
};
