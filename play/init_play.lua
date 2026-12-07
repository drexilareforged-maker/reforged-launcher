-- Init file for Reforged (our fork of FA-Remaster): the original game's own data and scripts, read from the player's
-- install, and nothing else of anyone's (since 2026-12-01).
-- paths.lua beside this file (written by the launcher) sets GameDir.
-- No game files are copied anywhere: everything is read in place from the player's install.
dofile(InitFileDir .. '\\paths.lua')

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
