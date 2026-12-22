-- Seats the player at the wheel of the nearest sedan put down by car.luau.
local MODEL = "0xBF0A70C52349C98F"
local me = vise.native.call("PLAYER::PLAYER_PED_ID", "->h")
local x, y, z = vise.native.call("ENTITY::GET_ENTITY_COORDS", "h,b->v3", me, true)
local car = vise.native.call("VEHICLE::GET_CLOSEST_VEHICLE", "v3,f32,u64,i32->h", x, y, z, 25.0, MODEL, 70)
if not vise.native.call("ENTITY::DOES_ENTITY_EXIST", "h->b", car) then
    return "no such car near"
end
vise.native.call("PED::SET_PED_INTO_VEHICLE", "h,h,i32->", me, car, -1)
return "seated: " .. tostring(vise.native.call("PED::IS_PED_IN_ANY_VEHICLE", "h,b->b", me, false))
