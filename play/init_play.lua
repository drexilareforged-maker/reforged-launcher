-- Init file for Reforged (our fork of FA-Remaster): the original game's own data and scripts, read from the player's
-- install, and nothing else of anyone's (since 2026-12-01).
-- play\paths.lua (written by the launcher) sets GameDir.
-- No game files are copied anywhere: everything is read in place from the player's install.
-- (launcher 0.20.3, PR-59) Looked for, not counted: beside this file (the install's own play\init_play.lua), then in a
-- play folder one, two and three folders up (<install>\releases\play\init_play.lua, the game build the launcher runs:
-- <install>\play\paths.lua; a build unpacked one folder deeper by hand). Until ui-68 the published build named
-- ..\..\play\paths.lua and the source tree paths.lua beside it, each right in one place only; a player who moved a
-- line by hand got "the game ended at once: exit code 1". The first file that loads and sets GameDir is taken.
do
    local tried = {}
    for _, where in ipairs({ '', '\\..\\play', '\\..\\..\\play', '\\..\\..\\..\\play' }) do
        local file = InitFileDir .. where .. '\\paths.lua'
        local chunk = loadfile(file)
        if chunk then
            GameDir = nil
            chunk()
            if GameDir then break end
        end
        table.insert(tried, file)
    end
    if not GameDir then
        error('play\\paths.lua (the launcher writes it, naming your Forged Alliance folder) was not found; looked in: ' .. table.concat(tried, ', '))
    end
end

path = {}

local function mount_dir(dir, mountpoint)
    table.insert(path, { dir = dir, mountpoint = mountpoint })
end

-- The game's own order (its bin\SupComDataPath.lua): every archive in gamedata (its language's too), then its folders.
mount_dir(GameDir .. '\\gamedata\\*.scd', '/')
mount_dir(GameDir .. '\\movies', '/movies')
mount_dir(GameDir .. '\\sounds', '/sounds')
mount_dir(GameDir .. '\\maps', '/maps')
mount_dir(GameDir .. '\\fonts', '/fonts')

-- (game ui-77) The maps that come inside this game build: <build>\data\maps (Reforged's own, made here: Reforged Survival:
-- Crater). Mounted before the player's own maps folder on purpose: the engine takes a path from the FIRST search path
-- that has it, so every player of this build plays the same bytes of a built-in map (a copy of it in the player's own
-- folder, from the vault, is left behind it; an older version there stays and still plays old replays). A build with no
-- data\maps folder (a source tree, an older build) skips the line.
mount_dir(InitFileDir .. '\\data\\maps', '/maps')

-- The player's own maps and mods, where the game looks for them: Documents\My Games\Gas Powered Games\Supreme
-- Commander Forged Alliance\maps and \mods. After the game's own, so those win a clash. A folder that isn't there is
-- skipped. The launcher lists the same mods folder (launcher/content/player-mods.json).
local mine = SHGetFolderPath('PERSONAL') .. 'My Games\\Gas Powered Games\\Supreme Commander Forged Alliance'
mount_dir(mine .. '\\maps', '/maps')
mount_dir(mine .. '\\mods', '/mods')

hook = {
    '/schook',
}

protocols = {
    'http',
    'https',
    'mailto',
}
