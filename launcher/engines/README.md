# Engine manifests (format 1)

One JSON file per engine. The launcher's core (`launcher/src-tauri/src/main.rs`) knows nothing about any engine. It reads these files, fills in their placeholders from the player's setup, and starts what they describe. Adding an engine means adding a file here. Game code and other content the engines mount are described the same way in `launcher/content/`.

Written 2026-11-28, step 2. The design it follows is `design/launcher-architecture-draft.md`.

## Fields

| Field | Meaning |
|---|---|
| `manifest_version` | `1` |
| `id`, `name`, `version`, `bits`, `license`, `note` | What the launcher shows. `default: true` marks the engine picked first. |
| `update_of` | The id of the older version this one updates (`rts-core-engine-0.3.json` names `rts-core-engine`). Settings shows "Update to <version>" on the older one while this one isn't installed. Once it is, both are listed side by side, and games that started on the old one start on this one. |
| `exe` | The engine's program. Its presence is what "installed" means. |
| `source` | How to install it: `{ "kind": "zip", "url", "sha256", "bytes", "folder", "extract_to" }`. The `url` is https (or `file:///` for tests). The `folder` must be in the project's `engines/<name>/<version>/`. Install downloads into `<folder>/download/`, deletes a file whose SHA-256 (or size) doesn't match, keeps the archive untouched with its digest in `SHA256.txt`, then unpacks into `<folder>/<extract_to>`. Remove deletes only the unpacked folder, so installing again needs no download. A newer version is a new manifest with its own folder, so versions sit side by side. |
| `version_from_exe` | `true`: the version comes from the exe's own version resource. |
| `build_from_hash` | `true`: the build is named by the first 8 hex digits of the exe's SHA-256, as `fork/fa-remaster/CHANGES.md` names builds. |
| `process` | The program's name while it runs. Only one game runs at a time. |
| `needs.content` | Content ids from `launcher/content/`, each available as `{content:<id>}`. A content manifest's `files` and `folders` are checked before every launch, and its `repair` text is shown when any are missing. `fa-game-data` is the player's own game folder. |
| `replays` | `{ "dir": ..., "ext": ... }`: where its replays are, one folder per profile. A `launch.replay` gets `{replay}`, the chosen file, only from that folder. |
| `logs` | `{ "ended_well": ..., "crash": [...] }`: the line a clean exit ends with, and the lines a crash writes. The Logs list on Settings reads its launches' `log` files, with `{stamp}` as the wildcard, and marks each as closed, crashed, running, or ended without closing. |
| `write` | Files written before every launch: `[{ "path", "text" }]`. The path must be inside the project folder. |
| `make_dirs` | Folders made before every launch (top level or in a `launch.<kind>`): a list of paths, each inside the project folder or the player's local app-data folder. LOUD mode uses it for its own profile folder. |
| `launch.<kind>` | How to start it. `skirmish` starts straight into a battle set up in the launcher; `menu` opens the engine's own menus. |

A `launch.<kind>` has these fields:

| Field | Meaning |
|---|---|
| `takes` | `"gameconfig"`: the launcher writes the lobby's `GameConfig` as a Lua session file, which is `{session}`. `"options"`: the engine takes the setup as arguments only. |
| `players` | What the engine can take from the armies table. The launcher tells the player what it had to change. `factions`, `colors`, `open_slots`: true or false. `teams`: `true`, or the layouts it has (`"ffa"`, `"odd-even"`). `ai`: `"any"`, or `{ "keys": [...], "fallback": "<key>" }`. `mods`: true when it takes the player's sim mods: a gameconfig engine in its session's `GameMods`, others through `{ "each": "mods" }`. Without it, the launcher says which mods it plays without. `spectate`: true when it can start the player as an observer (no slot of his: a gameconfig engine gets him in its session's `Observers`); without it, a setup with no slot of the player's is refused. |
| `via` | Run this program instead of `exe`, such as `{steam_exe}` for a Steam game. |
| `cwd` | The folder it runs in. The default is the exe's folder. A folder inside the project is created when it's missing. |
| `env` | Environment variables for it, `{ "NAME": "value" }`, with placeholders filled. Allowed at the top level too. For example, `"WGPU_BACKEND": "dx12"` makes RTS Core use Direct3D 12 instead of Vulkan. |
| `log` | The log file, which is `{log}`. |
| `write` | More files, as above. |
| `args` | The command line: a list of the items below. |
| `notes` | Lines the launcher shows after the start. |

## Args

- **A string** has its placeholders filled. A string that starts with a path placeholder (`{project}`, `{exe_dir}`, `{game_dir}`, `{localappdata}`, `{content:...}`, `{steam_dir}`) gets Windows separators. Write `{{` for a literal `{`.
- `{ "if": "<flag>", "then": [...], "else": [...] }`. The flags are `fullscreen` and `windowed`.
- `{ "pick": "<name>", "<value>": [...], "else": [...] }` picks by a placeholder's value.
- `{ "each": "ai_slots", "args": [...] }` repeats `args` for every AI army, with `{index}`, `{spot}` and `{ai}`. `{ "each": "mods", ... }` does the same for every sim mod the player turned on, with `{uid}` and `{name}`. The `vault` flag is set when the player's FAF vault folder exists (`{documents}/My Games/Gas Powered Games/Supreme Commander Forged Alliance`).

## Placeholders

| Placeholder | Value |
|---|---|
| `{project}` | The project folder |
| `{exe}`, `{exe_dir}` | The engine's program and its folder |
| `{game_dir}` | The player's Forged Alliance folder, as the launcher found it |
| `{steam_exe}`, `{steam_dir}` | Steam's program and folder |
| `{localappdata}` | `%LOCALAPPDATA%` |
| `{documents}` | The player's Documents folder, as Windows has it (OneDrive may hold it) |
| `{content:<id>}` | A content's folder |
| `{stamp}` | The launch time, `YYYYMMDD-HHMMSS` |
| `{session}`, `{log}` | The session file (gameconfig engines) and the log file |
| `{map}`, `{map_scenario}` | The map's folder name, and its scenario file as the map list found it (`/maps/<map>/<map>_scenario.lua`, or a community map's `/maps/name.v0012/name_scenario.lua`; 0.18.5) |
| `{width}`, `{height}` | The window size |
| `{seed}` | A random seed for the battle |
| `{armies}` | How many armies play |
| `{player}`, `{player_spot}` | The player's army, counting only filled slots, and the player's start spot |
| `{teams_layout}` | `ffa`, `odd-even` (odd start spots against even), or `custom` |
| `{victory}`, `{fog}`, `{unit_cap}` | The game options `Victory`, `FogOfWar` and `UnitCap` |

## Content manifests (launcher/content/)

Besides `files` and `folders` (checked inside `path`), a content manifest may have these fields:

| Field | Meaning |
|---|---|
| `path_setting` | The launcher setting (in `settings.json`) that holds a folder the player picked. When it is set it replaces `path`; when it is not, `path` is used. |
| `one_of` | A list of files of which at least one must exist. |
| `one_of_has` | A word the `one_of` file that exists must contain. LOUD mode uses it to tell LOUD's init file from the original game's, which has the same names. |
| `credit`, `link` | The credit line the page shows, and the key of the link (in `launcher/online.json` `links`) it points to. |
