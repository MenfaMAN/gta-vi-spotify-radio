-- Puts a four-door sedan a few metres in front of the player. Run once to ask for the model, again to place it.
local MODEL = "0xBF0A70C52349C98F"
if not vise.native.call("STREAMING::HAS_MODEL_LOADED", "u64->b", MODEL) then
    vise.native.call("STREAMING::REQUEST_MODEL", "u64->", MODEL)
    return "model asked for: run again"
end
local me = vise.native.call("PLAYER::PLAYER_PED_ID", "->h")
local x, y, z = vise.native.call("ENTITY::GET_ENTITY_COORDS", "h,b->v3", me, true)
local fx, fy = vise.native.call("ENTITY::GET_ENTITY_FORWARD_VECTOR", "h->v3", me)
-- side on to the player, driver's door towards them
local taken = vise.native.call("VISE::_CREATE_VEHICLE", "u64,v3,f32->i32", MODEL, x + fx * 3.2, y + fy * 3.2, z + 0.5, math.atan2(-fx, fy) + math.pi / 2)
return string.format("create: %d at %.1f %.1f %.1f", taken, x + fx * 3.2, y + fy * 3.2, z + 0.5)
