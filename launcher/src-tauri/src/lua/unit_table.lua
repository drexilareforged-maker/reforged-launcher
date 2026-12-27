-- [unitdb] (2026-12-27, launcher 0.23.13) The launcher's unit database: run by the player's own game, without a window, in a game that ends
-- at once (unitdb.rs: --session ... --no-world --game-lua <this file> --log <file>). Every unit a player can build, with the numbers the game
-- has after its rules (Reforged's or Vanilla's), one JSON line each in the log: "UNITDB {...}"; then "UNITDB END <n>". Nothing is written
-- anywhere else and nothing of the game leaves this PC. The weapons' lines and the damage a second are the build menu's own
-- (/moho64ui/reforged/weapondetail.lua).
local function Str(s)
    s = string.gsub(tostring(s), '[%c"\\]', function(c)
        if c == '"' then return '\\"' elseif c == '\\' then return '\\\\' end
        return ' '
    end)
    return '"' .. s .. '"'
end
local function Num(x)
    if math.abs(x - math.floor(x + 0.5)) < 0.0001 then return string.format('%.0f', x) end
    local s = string.gsub(string.format('%.3f', x), '0+$', '')
    return s
end
local function Json(v)
    if type(v) == 'number' then return Num(v) end
    if type(v) == 'boolean' then return tostring(v) end
    if type(v) == 'string' then return Str(v) end
    local out = {}
    if v[1] ~= nil then
        for _, x in ipairs(v) do table.insert(out, Json(x)) end
        return '[' .. table.concat(out, ',') .. ']'
    end
    local keys = {}
    for k in v do table.insert(keys, k) end
    table.sort(keys)
    for _, k in keys do table.insert(out, Str(k) .. ':' .. Json(v[k])) end
    return '{' .. table.concat(out, ',') .. '}'
end
local function Text(s)
    if type(s) ~= 'string' or s == '' then return nil end
    local ok, t = pcall(LOC, s)
    if ok and type(t) == 'string' and t ~= '' then return t end
    return s
end
-- a number above 0 only (the page shows what there is)
local function Some(x)
    x = tonumber(x)
    if x and x > 0 then return x end
    return nil
end

local function Unit(id, bp, WD)
    local cats = {}
    for _, c in bp.Categories or {} do cats[c] = true end
    if cats.CIVILIAN or cats.OPERATION or cats.INSIGNIFICANTUNIT then return nil end
    local g, e, d, p, i = bp.General or {}, bp.Economy or {}, bp.Defense or {}, bp.Physics or {}, bp.Intel or {}
    local built = false
    for c in cats do if string.sub(c, 1, 7) == 'BUILTBY' or string.sub(c, 1, 16) == 'TRANSPORTBUILTBY' then built = true end end
    local from = g.UpgradesFrom
    if from == '' or from == 'none' then from = nil end
    if not built and not from and not cats.COMMAND then return nil end
    local u = { id = id, name = Text(g.UnitName), desc = Text(bp.Description) }
    for _, f in { 'UEF', 'AEON', 'CYBRAN', 'SERAPHIM' } do if cats[f] then u.faction = string.lower(f) end end
    u.tech = (cats.EXPERIMENTAL and 4) or (cats.TECH3 and 3) or (cats.TECH2 and 2) or (cats.TECH1 and 1) or 0
    u.kind = (cats.STRUCTURE and 'base') or (cats.AIR and 'air') or (cats.NAVAL and 'naval') or 'land'
    u.icon = string.lower(tostring((bp.Display or {}).IconName or id))
    u.hp, u.regen = Some(d.MaxHealth), Some(d.RegenRate)
    local s = d.Shield or {}
    u.shield, u.shieldRegen, u.shieldSize = Some(s.ShieldMaxHealth), Some(s.ShieldRegenRate), Some(s.ShieldSize)
    u.mass, u.energy, u.time, u.rate = Some(e.BuildCostMass), Some(e.BuildCostEnergy), Some(e.BuildTime), Some(e.BuildRate)
    u.makesMass, u.makesEnergy = Some(e.ProductionPerSecondMass), Some(e.ProductionPerSecondEnergy)
    u.usesMass, u.usesEnergy = Some(e.MaintenanceConsumptionPerSecondMass), Some(e.MaintenanceConsumptionPerSecondEnergy)
    u.storesMass, u.storesEnergy = Some(e.StorageMass), Some(e.StorageEnergy)
    u.speed = cats.AIR and Some((bp.Air or {}).MaxAirspeed) or Some(p.MaxSpeed)
    u.fuel = Some(p.FuelUseTime)
    u.vision, u.waterVision, u.radar, u.sonar, u.omni = Some(i.VisionRadius), Some(i.WaterVisionRadius), Some(i.RadarRadius), Some(i.SonarRadius), Some(i.OmniRadius)
    u.from = from and string.lower(from) or nil
    local range, dps = 0, 0
    for _, w in bp.Weapon or {} do
        local death = w.WeaponCategory == 'Death' or w.FireOnDeath or string.sub(string.lower(w.Label or ''), 1, 5) == 'death'
        if not death and not w.EnabledByEnhancement and not w.RequiresEnhancement and (w.Damage or 0) > 0 and (w.MaxRadius or 0) > range then range = w.MaxRadius end
        if not w.EnabledByEnhancement and not w.RequiresEnhancement and not w.OverChargeWeapon then dps = dps + (WD.Dps(w) or 0) end
    end
    u.range, u.dps = Some(range), Some(dps)
    local lines = {}
    for _, l in WD.Lines(bp) do table.insert(lines, l.text) end
    if lines[1] then u.lines = lines end
    local abilities = {}
    for _, a in (bp.Display or {}).Abilities or {} do table.insert(abilities, Text(a) or '') end
    if abilities[1] then u.abilities = abilities end
    return u
end

local ok, why = pcall(function()
    local WD = import('/moho64ui/reforged/weapondetail.lua')
    local ids = {}
    for id, bp in __blueprints do
        if type(id) == 'string' and type(bp) == 'table' and type(bp.Categories) == 'table' and bp.Economy and bp.General then table.insert(ids, id) end
    end
    table.sort(ids)
    local n, seen = 0, {}
    for _, id in ids do
        local lower = string.lower(id)
        if not seen[lower] then
            seen[lower] = true
            local good, u = pcall(Unit, lower, __blueprints[id], WD)
            if good and u then
                n = n + 1
                LOG('UNITDB ' .. Json(u))
            elseif not good then LOG('UNITDB LEFT OUT ' .. lower .. ': ' .. tostring(u)) end
        end
    end
    LOG('UNITDB END ' .. n)
end)
if not ok then LOG('UNITDB FAILED ' .. tostring(why)) end
ExitApplication()
