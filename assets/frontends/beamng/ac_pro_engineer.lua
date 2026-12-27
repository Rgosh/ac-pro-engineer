-- AC Pro Engineer's own protocol for BeamNG.drive.
-- Copyright (c) 2026 Rgosh. GNU AGPL v3 or later: https://github.com/Rgosh/ac-pro-engineer
--
-- The game loads every file of lua/vehicle/protocols by itself, and sends what
-- it is told to send. This one sends what the engineer needs and the two that
-- come with the game leave out: the tyres, the brakes, the fuel in litres and
-- the laps. It reads and never writes: nothing about the car is changed.
-- To take it away, delete this file.
--
-- Everything is a 32-bit float but the names. One table says the order, here
-- and in core/src/games/beamng/ours.rs; a change needs a new marker.

local M = {}

local MARKER = "ACP1"
local ADDRESS, PORT, RATE = "127.0.0.1", 4444, 100
local KELVIN, PSI = 273.15, 0.000145038
local CORNERS = { "FL", "FR", "RL", "RR" }

-- What only the game's other half knows: the names and the laps. Asked for ten
-- times a second, and it answers when it can.
local EVERY = 0.1
local ASK = [[
  local me = getObjectByID(%d)
  if me then
    local times = core_hotlapping and core_hotlapping.getTimeInfoRaw and core_hotlapping.getTimeInfoRaw() or {}
    local laps = #times
    local now, last, best, sector = 0, 0, 0, 0
    if laps > 0 then
      now, sector = times[laps].duration or 0, #times[laps]
      for i = 1, laps - 1 do
        local took = not times[i].skipped and times[i].duration or 0
        last = took
        if took > 0 and (best == 0 or took < best) then best = took end
      end
    end
    local here = getCurrentLevelIdentifier() or ""
    local level = core_levels and core_levels.getLevelByName(here)
    local map = level and level.title and translateLanguage(level.title, here) or here
    local car = ""
    if core_vehicles and core_vehicles.getCurrentVehicleDetails then
      local about = core_vehicles.getCurrentVehicleDetails()
      local model, config = about and about.model, about and about.configs
      if model and model.Name then
        car = (model.Brand and model.Brand .. " " or "") .. (config and config.Name or model.Name)
      end
    end
    me:queueLuaCommand(string.format("if acProEngineer then acProEngineer(%%d, %%.3f, %%.3f, %%.3f, %%d, %%q, %%q) end",
      laps, now, last, best, sector, map, car))
  end
]]

local heard = { laps = 0, now = 0, last = 0, best = 0, sector = 0, map = "", car = "" }
local asked = 1
-- Since the last answer, so that the clock of the lap does not go in steps.
local since = 0

rawset(_G, "acProEngineer", function(laps, now, last, best, sector, map, car)
  since = now > heard.now and 0 or since
  heard.laps, heard.now, heard.last, heard.best, heard.sector = laps, now, last, best, sector
  heard.map, heard.car = map, car
end)

local function getAddress() return ADDRESS end
local function getPort() return PORT end
local function getMaxUpdateRate() return RATE end
local function isPhysicsStepUsed() return false end

local function getStructDefinition()
  return [[
    char  marker[4];
    float speed, rpm, rpmMax, gear;
    float throttle, brake, clutch, steering;
    float fuel, tank, air, wheelForce;
    float abs, tc, limiter, running;
    float accLeft, accUp, accForward;
    float velLeft, velUp, velForward;
    float x, y, z;
    float laps, lapNow, lapLast, lapBest, sector;
    float slip[4], load[4], pressure[4];
    float core[4], surface[4], brakes[4], camber[4];
    char  car[48];
    char  map[32];
  ]]
end

local function number(value)
  if value == true then return 1 end
  value = tonumber(value) or 0
  return (value ~= value or value == math.huge or value == -math.huge) and 0 or value
end

local function pressureOf(wheel)
  local groups = v.data.pressureGroups
  local group = wheel.pressureGroup and groups and groups[wheel.pressureGroup]
  -- What the group holds has the air outside in it, and a gauge has not.
  return group and math.max((obj:getGroupPressure(group) - obj:getEnvPressure()) * PSI, 0) or 0
end

-- An electric car's "volume" is kilowatt-hours, and those are no litres.
local function burnsFuel()
  for _, storage in pairs(energyStorage.getStorages()) do
    if storage.type == "fuelTank" then return true end
  end
  return false
end

local function fillStruct(o, dt)
  local e = electrics.values
  if not e.watertemp then return end

  asked, since = asked + dt, since + dt
  if asked > EVERY then
    asked = 0
    obj:queueGameEngineLua(string.format(ASK, objectId))
  end

  local forward, up = obj:getDirectionVector(), obj:getDirectionVectorUp()
  local left = up:cross(forward)
  local velocity = obj:getVelocity()

  o.marker = MARKER
  o.speed = number(e.airspeed)
  o.rpm, o.rpmMax = number(e.rpm), number(e.maxrpm)
  o.gear = number(e.gearIndex)
  o.throttle, o.brake, o.clutch = number(e.throttle), number(e.brake), number(e.clutch)
  o.steering = number(e.steering)
  o.fuel, o.tank = 0, 0
  if burnsFuel() then o.fuel, o.tank = number(e.fuelVolume), number(e.fuelCapacity) end
  o.air = number(obj:getEnvTemperature() - KELVIN)
  o.wheelForce = number(hydros and hydros.forceAtDriverNorm)
  o.abs, o.tc = number(e.absActive), number(e.tcsActive)
  o.limiter, o.running = 0, number(e.engineRunning)

  local s = sensors.ffiSensors
  o.accLeft, o.accUp, o.accForward = number(s.sensorX), number(s.sensorZ), number(-s.sensorY)
  o.velLeft, o.velUp, o.velForward =
    number(velocity:dot(left)), number(velocity:dot(up)), number(velocity:dot(forward))
  o.x, o.y, o.z = obj:getPositionXYZ()

  o.laps, o.lapNow, o.lapLast, o.lapBest, o.sector =
    heard.laps, heard.now, heard.last, heard.best, heard.sector
  if heard.now > 0 and since < 0.5 then o.lapNow = heard.now + since * 1000 end

  local right = forward:cross(up)
  for _, wheel in pairs(wheels.wheels) do
    for i, name in ipairs(CORNERS) do
      if wheel.name == name then
        local at = i - 1
        o.slip[at] = number(wheel.lastSlip)
        o.load[at] = number(wheel.downForceRaw)
        o.pressure[at] = number(pressureOf(wheel))
        o.core[at] = number(obj:getWheelCoreTemperature(wheel.wheelID) - KELVIN)
        o.surface[at] = number(obj:getWheelAvgTemperature(wheel.wheelID) - KELVIN)
        o.brakes[at] = number(wheel.brakeSurfaceTemperature)
        o.camber[at] = number(90 - math.deg(math.acos(obj:nodeVecPlanarCos(wheel.node2, wheel.node1, up, right))))
      end
    end
  end

  local car = heard.car ~= "" and heard.car or (vehiclePath or ""):match("vehicles/([^/]+)") or "BeamNG"
  o.car, o.map = car:sub(1, 47), heard.map:sub(1, 31)
end

M.init = nop
M.reset = nop
M.getAddress = getAddress
M.getPort = getPort
M.getMaxUpdateRate = getMaxUpdateRate
M.getStructDefinition = getStructDefinition
M.fillStruct = fillStruct
M.isPhysicsStepUsed = isPhysicsStepUsed

return M
