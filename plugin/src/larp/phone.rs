//! The game's phone, through VISE's game-UI table: a tile of ours on its home grid, the tile's opening,
//! whether the phone is up, whether a call holds it, and the claim that says a screen of ours is on it.
//! With it: pictures drawn turned (the phone is held at a slant on foot), and whether the player sits in
//! a vehicle. Everything here is for the game's script thread.

use std::ffi::{CString, c_char, c_void};

use super::hash::name_hash;
use crate::vicehook;

type GetGameUi = extern "system" fn(*mut c_void, u32) -> i32;
type AppAdd = extern "system" fn(u64, *const c_char, *const c_char, u64, *mut u32) -> i32;
type AppPoll = extern "system" fn(u64, u32, *mut u32) -> i32;
type IsOpen = extern "system" fn(u64, *mut i32) -> i32;
type OverlaySet = extern "system" fn(u64, u32, i32, *const c_char) -> i32;
type CallState = extern "system" fn(u64, *mut [u32; 8]) -> i32;

const MODULE: &str = "vise_core.dll";
const GET_GAME_UI: &[u8] = b"vise_core_get_gameui_api\0";
/// As much of the table as is asked for; the entries used here end at 648.
const TABLE_SIZE: usize = 752;
const AVAILABLE: usize = 8;
const CTX: usize = 16;
const APP_ADD: usize = 144;
const IS_OPEN: usize = 336;
const APP_POLL: usize = 384;
const CALL_STATE: usize = 504;
const SCREEN_STATE: usize = 632;
const OVERLAY_SET: usize = 640;
pub const OK: i32 = 0;
/// The phone is not up: a tile asked for now is kept and lands when it next comes up.
pub const NOT_NOW: i32 = 7;
/// A call that rings or is on, as VISE names the states of the call screen.
const RINGING: u32 = 1;
const CONNECTED: u32 = 2;

/// GRAPHICS::_DRAW_SCRIPT_SPRITE_WITH_UV on 1.0.2.1.
const DRAW_SPRITE: u64 = 0x9F47_B86C_D5A2_8148;
/// PLAYER::PLAYER_PED_ID and PED::GET_VEHICLE_PED_IS_IN, as `tune` uses them.
const PLAYER: u64 = 0x6471_F11F_F69D_8A77;
const VEHICLE_OF: u64 = 0xE5D1_5782_9F6B_52FE;
/// ENTITY::_GET_ENTITY_ATTACHED_TO_PED_RIGHT_HAND, ..._LEFT_HAND and PED::_GET_CURRENTLY_HELD_ENTITY: each
/// takes the ped and gives an entity (read in their handlers at 0x03C09990, 0x03C09920, 0x04A82A20).
const IN_RIGHT_HAND: u64 = 0x562E_4C2A_72A2_0A2F;
const IN_LEFT_HAND: u64 = 0xECDA_45FE_2912_BC38;
const HELD: u64 = 0x4B9A_8E71_9260_63E3;
/// ENTITY::GET_ENTITY_MODEL(entity) -> hash.
const MODEL_OF: u64 = 0x6DEF_2C9A_2589_560C;
/// ENTITY::GET_OFFSET_FROM_ENTITY_IN_WORLD_COORDS(entity, offset) -> place in the world. A place is three
/// floats packed into two cells (x and y in the first, z in the second), going in and coming out.
const TO_WORLD: u64 = 0x4F1E_D7B7_E766_0CD7;
/// GRAPHICS::GET_SCREEN_COORD_FROM_WORLD_COORD(place, *x, *y) -> whether it is on the screen.
const TO_SCREEN: u64 = 0x3374_F139_34AF_2850;
/// CAMERA::GET_GAMEPLAY_CAM_RELATIVE_PITCH() -> degrees, and CAMERA::_IS_IN_FULL_FIRST_PERSON_MODE().
const CAM_PITCH: u64 = 0x57FC_07D8_6655_2144;
const FULL_FIRST_PERSON: u64 = 0x6BA5_5EF6_A2A1_54F5;

/// MISC::GET_FRAME_TIME() -> seconds; GRAPHICS::SET_SCRIPT_GFX_DRAW_ORDER(0 to 11); HUD::SET_TEXT_RENDER_ID(id).
const FRAME_TIME: u64 = 0xEB31_C3C7_A18D_FDD6;
const DRAW_ORDER: u64 = 0xE374_C7EB_3033_87C6;
const TEXT_RENDER_ID: u64 = 0xD72A_98A8_1AAF_321E;
/// HUD::_GET_ENTITY_RENDER_TARGET_ID(entity, number) -> id (-1: none), ENTITY::_GET_RENDERTARGET_HASH_OF_ENTITY(entity,
/// number) -> hash, ENTITY::_ENTITY_IS_RENDER_TARGET_OF_TYPE_READY(entity, number) -> bool: read in their handlers.
const RENDER_TARGET_ID: u64 = 0x05DB_53CE_80F9_4EE6;
const RENDER_TARGET_HASH: u64 = 0x0966_BC4A_9F57_4FC6;
const RENDER_TARGET_READY: u64 = 0xDFBD_BA6E_C647_BCFA;
/// ENTITY::_GET_LAST_DRAWN_POSITION_OF_ENTITY_BONE(entity, bone) -> place in the world.
const LAST_DRAWN: u64 = 0x7F9A_6E15_A1DE_BEED;

/// GRAPHICS::_SKIP_DEFAULT_RENDER_TARGET_ON_ENTITY(entity, bool).
const SKIP_DEFAULT_TARGET: u64 = 0x86F7_B27E_53A3_0C34;
const WALLPAPER_SET: usize = 184;
type WallpaperSet = extern "system" fn(u64, u64) -> i32;

/// Debug: asks the game to leave out (or not) what it draws itself into `entity`'s render target.
pub fn skip_default_target(entity: Entity, skip: bool) {
    if entity != [0; 2] {
        vicehook::native(SKIP_DEFAULT_TARGET, &[entity[0], entity[1], u64::from(skip)]);
    }
}

/// Debug: `picture` as the wallpaper of the phone's home screen (None: no wallpaper of ours). Gives what VISE answered.
pub fn wallpaper(picture: Option<Picture>) -> Option<i32> {
    let (ctx, set) = entry(WALLPAPER_SET)?;
    let set: WallpaperSet = function(set);
    Some(set(ctx, picture.map_or(0, |picture| picture.key)))
}

// ---- The phone's home screen itself: the object the phone's script shows it from. VISE writes its picture
// and its tiles the same way (its `game_ui.cpp`: the wallpaper field, the turning of pages); what is here is
// those few writes, for the time the app's page is the phone's own screen.

/// Where in the game's program the things used are (1.0.2.1), each with the bytes it must begin with: the
/// scripts' UI lock taken and given back, and what tells the UI that a field changed, that a list was
/// emptied, that a list got one more.
const UI_LOCK: (u64, &[u8]) = (0x4B40, &[0x41, 0x57, 0x41, 0x56, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xEC, 0x28, 0x8B, 0x69, 0x1C]);
const UI_UNLOCK: (u64, &[u8]) = (0x4D9_DAB0, &[0x48, 0x8B, 0x01, 0xFF, 0x49, 0x10, 0x75, 0x2A, 0x49, 0xB8, 0x00, 0x00, 0x00, 0x00, 0xFF, 0xFF]);
const FIELD_TOLD: (u64, &[u8]) = (0x151_7F10, &[0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x30, 0x48, 0x89, 0xCE, 0xE8]);
const LIST_EMPTIED: (u64, &[u8]) = (0x5A7_4BB0, &[0x56, 0x48, 0x83, 0xEC, 0x30, 0x48, 0x8D, 0x54, 0x24, 0x20, 0x48, 0xC7, 0x02, 0x00, 0x00, 0x00, 0x00, 0xE8]);
const LIST_GREW: (u64, &[u8]) = (0x44D_1310, &[0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x60, 0x48, 0x8D, 0x54, 0x24, 0x20, 0x48, 0xC7, 0x02, 0x00, 0x00, 0x00, 0x00, 0xE8]);
const UI_LOCK_OBJECT: u64 = 0xAAD_44E0;
/// The home object's class, and its fields (from the base VISE names `home`): the list of tiles, a second
/// list, the picture behind them, and whether the name of the tile in focus shows.
const HOME_CLASS: u32 = 0x910D_6A0F;
pub const HOME_TILES: u64 = 0x28;
pub const HOME_SECOND: u64 = 0x30;
const HOME_WALLPAPER: u64 = 0x50;
const HOME_SHOWS_NAME: u64 = 0x90;
/// Whether the box of reminders shows at the home screen's top (found in the game: 0 here and the box is
/// gone, 1 and it is back).
const HOME_SHOWS_REMINDERS: u64 = 0x80;
const LIST_COUNT: u64 = 0x10;
const LIST_CHANGES: u64 = 0x14;
const LIST_MOST: u32 = 64;
/// The picture the phone's home screen has behind its tiles as the game comes.
pub const STOCK_WALLPAPER: u64 = 0xC58E_8A5D_4654_2B25;

fn peek<T: Copy + Default>(address: u64) -> Option<T> {
    let mut value = T::default();
    let mut done = 0usize;
    let read = unsafe { ReadProcessMemory(GetCurrentProcess(), address as *const c_void, (&raw mut value).cast(), std::mem::size_of::<T>(), &mut done) };
    (address != 0 && read != 0 && done == std::mem::size_of::<T>()).then_some(value)
}

fn poke<T: Copy>(address: u64, value: T) -> bool {
    let mut done = 0usize;
    address != 0 && unsafe { WriteProcessMemory(GetCurrentProcess(), address as *mut c_void, (&raw const value).cast(), std::mem::size_of::<T>(), &mut done) } != 0 && done == std::mem::size_of::<T>()
}

/// Whether the game is the one these writes were read from: every piece of its program used begins as it
/// must. Looked at once.
pub fn can_write_home() -> bool {
    static CAN: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *CAN.get_or_init(|| {
        let Some(base) = vicehook::game_base() else {
            return false;
        };
        [UI_LOCK, UI_UNLOCK, FIELD_TOLD, LIST_EMPTIED, LIST_GREW].iter().all(|(at, begins)| begins.iter().enumerate().all(|(byte, value)| peek::<u8>(base + at + byte as u64) == Some(*value)))
    })
}

/// Whether `home` is the phone's home screen object, alive.
pub fn is_home(home: u64) -> bool {
    home > 0x10000 && home % 8 == 0 && peek::<u64>(home - 8).and_then(|class| peek::<u32>(class + 0x18)) == Some(HOME_CLASS)
}

/// The table of everything the game's scripts have registered with its UI under a name, and what gives the
/// object for an entry's handle (VISE finds the phone's contacts and its call screen through the same two).
const REGISTRY: u64 = 0x9E2_4948;
const RESOLVE: (u64, &[u8]) = (0x154_0FD0, &[0x56, 0x48, 0x83, 0xEC, 0x30, 0x85, 0xC9, 0x0F, 0x84]);
/// The home screen's name in that table.
const HOME_NAME: u32 = 0x5AF9_E133;

/// Everything registered with the game's UI right now: the name's hash, the class, and the object.
pub fn registered() -> Vec<(u32, u32, u64)> {
    let Some(base) = vicehook::game_base().filter(|_| can_write_home()) else {
        return Vec::new();
    };
    if !RESOLVE.1.iter().enumerate().all(|(byte, value)| peek::<u8>(base + RESOLVE.0 + byte as u64) == Some(*value)) {
        return Vec::new();
    }
    let (Some(groups), Some(storage)) = (peek::<u32>(base + REGISTRY).filter(|groups| *groups != 0 && *groups <= 4096 && groups & (groups - 1) == 0), peek::<u64>(base + REGISTRY + 8).filter(|storage| *storage != 0)) else {
        return Vec::new();
    };
    locked(|base| {
        let resolve: extern "system" fn(u32) -> u64 = function(base + RESOLVE.0);
        let mut found = Vec::new();
        for group in (0..u64::from(groups)).map(|index| storage + index * 0x190) {
            for slot in 0..16u64 {
                if peek::<u8>(group + slot).is_none_or(|control| control & 0x80 != 0) {
                    continue;
                }
                let entry = group + 0x10 + slot * 0x18;
                let (Some(name), Some(binding)) = (peek::<u32>(entry), peek::<u64>(entry + 8).filter(|binding| *binding != 0)) else {
                    continue;
                };
                let (Some(handle), Some(class)) = (peek::<u32>(binding + 0x4C0).filter(|handle| handle & 0x8000_000F == 0x8000_0002), peek::<u32>(binding + 0x4C8)) else {
                    continue;
                };
                let object = resolve(handle);
                // The object is of the class its entry names.
                if object != 0 && peek::<u64>(object).and_then(|class_at| peek::<u32>(class_at + 0x18)) == Some(class) {
                    found.push((name, class, object));
                }
            }
        }
        found
    })
    .unwrap_or_default()
}

/// The phone's home screen object, from the game's own table of what is registered with its UI: the base
/// its fields are counted from. None with the phone down.
pub fn home() -> Option<u64> {
    registered().into_iter().find(|(name, class, _)| *name == HOME_NAME && *class == HOME_CLASS).map(|(_, _, object)| object + 8).filter(|home| is_home(*home))
}

/// Debug: `count` words of an object, from its class on.
pub fn words(object: u64, count: u64) -> Vec<u64> {
    (0..count).map(|word| peek::<u64>(object + word * 8).unwrap_or(0xDEAD)).collect()
}

/// Debug: writes `size` bytes (1, 4 or 8) of `value` at `at` of the registered object named `name` (0: the
/// home screen), counted as the scripts count (from 8 past its class), and tells the UI that the field
/// changed. Gives what was there.
pub fn poke_named(name: u32, at: u64, size: u64, value: u64) -> Option<u64> {
    let name = if name == 0 { HOME_NAME } else { name };
    let (_, _, object) = registered().into_iter().find(|(known, _, _)| *known == name)?;
    if at > 0x400 {
        return None;
    }
    let field = object + 8 + at;
    let before = match size {
        1 => u64::from(peek::<u8>(field)?),
        4 => u64::from(peek::<u32>(field)?),
        8 => peek::<u64>(field)?,
        _ => return None,
    };
    locked(|base| {
        let told: extern "system" fn(u64) = function(base + FIELD_TOLD.0);
        let wrote = match size {
            1 => poke(field, value as u8),
            4 => poke(field, value as u32),
            _ => poke(field, value),
        };
        if wrote {
            told(field);
        }
        wrote
    })
    .filter(|wrote| *wrote)
    .map(|_| before)
}

/// Where the phone's home screen object is, as VISE knows it right now: asked for the tile numbered `tile`
/// again (which changes nothing: it is the same tile), VISE writes a line into its log that says where the
/// home screen is, and that line is read. None with the phone down, or when no such line came.
pub fn home_of(tile: u32) -> Option<u64> {
    use std::io::{Read, Seek, SeekFrom};
    let mut file = std::fs::File::open(crate::folder::plugin().parent()?.join("vise.log")).ok()?;
    let length = file.metadata().ok()?.len();
    file.seek(SeekFrom::Start(length.saturating_sub(16 * 1024))).ok()?;
    let mut tail = Vec::new();
    file.read_to_end(&mut tail).ok()?;
    let tail = String::from_utf8_lossy(&tail);
    let wanted = format!("app add id=0x{tile:08X} home=");
    let line = tail.lines().rev().find(|line| line.contains(&wanted))?;
    let home = u64::from_str_radix(line.split("home=").nth(1)?.split(' ').next()?, 16).ok()?;
    is_home(home).then_some(home)
}

/// How far VISE's log has got, to tell a line written from now on from the ones before.
pub fn log_length() -> u64 {
    crate::folder::plugin().parent().and_then(|folder| std::fs::metadata(folder.join("vise.log")).ok()).map_or(0, |file| file.len())
}

/// The picture behind the home screen's tiles.
pub fn home_wallpaper(home: u64) -> Option<u64> {
    is_home(home).then(|| peek::<u64>(home + HOME_WALLPAPER)).flatten()
}

/// Debug: `count` words of the home screen's object, from 8 bytes before its base.
pub fn home_words(home: u64, count: u64) -> Vec<u64> {
    (0..count).map(|word| peek::<u64>(home - 8 + word * 8).unwrap_or(0xDEAD)).collect()
}

/// Debug: writes `size` bytes (1, 4 or 8) of `value` at `at` of the home screen's object and tells the UI
/// that the field changed. Gives what was there.
pub fn poke_home(home: u64, at: u64, size: u64, value: u64) -> Option<u64> {
    if !is_home(home) || at < 0x28 || at > 0xC0 {
        return None;
    }
    let before = match size {
        1 => u64::from(peek::<u8>(home + at)?),
        4 => u64::from(peek::<u32>(home + at)?),
        8 => peek::<u64>(home + at)?,
        _ => return None,
    };
    locked(|base| {
        let told: extern "system" fn(u64) = function(base + FIELD_TOLD.0);
        let wrote = match size {
            1 => poke(home + at, value as u8),
            4 => poke(home + at, value as u32),
            _ => poke(home + at, value),
        };
        if wrote {
            told(home + at);
        }
        wrote
    })
    .filter(|wrote| *wrote)
    .map(|_| before)
}

/// Runs `work` with the scripts' UI lock held, as the game's own natives do around such calls.
fn locked<R>(work: impl FnOnce(u64) -> R) -> Option<R> {
    if !can_write_home() {
        return None;
    }
    let base = vicehook::game_base()?;
    let (lock, unlock): (extern "system" fn(u64), extern "system" fn(u64)) = (function(base + UI_LOCK.0), function(base + UI_UNLOCK.0));
    lock(base + UI_LOCK_OBJECT);
    let result = work(base);
    unlock(base + UI_LOCK_OBJECT);
    Some(result)
}

/// The picture behind the home screen's tiles is `key` from now on.
pub fn set_home_wallpaper(home: u64, key: u64) -> bool {
    is_home(home) && key != 0 && locked(|base| {
        let told: extern "system" fn(u64) = function(base + FIELD_TOLD.0);
        poke(home + HOME_WALLPAPER, key) && {
            told(home + HOME_WALLPAPER);
            true
        }
    }) == Some(true)
}

/// Whether the name of the tile in focus shows under the tiles; and that set.
pub fn home_shows_name(home: u64) -> Option<u8> {
    is_home(home).then(|| peek::<u8>(home + HOME_SHOWS_NAME)).flatten()
}

pub fn set_home_shows_name(home: u64, shows: u8) -> bool {
    is_home(home) && locked(|base| {
        let told: extern "system" fn(u64) = function(base + FIELD_TOLD.0);
        poke(home + HOME_SHOWS_NAME, shows) && {
            told(home + HOME_SHOWS_NAME);
            true
        }
    }) == Some(true)
}

/// Whether the box of reminders shows at the home screen's top; and that set.
pub fn home_shows_reminders(home: u64) -> Option<u8> {
    is_home(home).then(|| peek::<u8>(home + HOME_SHOWS_REMINDERS)).flatten()
}

pub fn set_home_shows_reminders(home: u64, shows: u8) -> bool {
    is_home(home) && locked(|base| {
        let told: extern "system" fn(u64) = function(base + FIELD_TOLD.0);
        poke(home + HOME_SHOWS_REMINDERS, shows) && {
            told(home + HOME_SHOWS_REMINDERS);
            true
        }
    }) == Some(true)
}

/// Takes everything out of the home's list at `field` (its tiles are `HOME_TILES`) as far as the screen
/// goes: the things stay where they are, the list only says it has none. Gives how many it had.
pub fn empty_home_list(home: u64, field: u64) -> Option<u32> {
    if !is_home(home) {
        return None;
    }
    let list = peek::<u64>(home + field).filter(|list| *list > 0x10000 && list % 8 == 0)?;
    let (count, changes) = (peek::<u32>(list + LIST_COUNT)?, peek::<u32>(list + LIST_CHANGES)?);
    if count == 0 || count > LIST_MOST {
        return None;
    }
    locked(|base| {
        let emptied: extern "system" fn(u64) = function(base + LIST_EMPTIED.0);
        (poke(list + LIST_COUNT, 0u32) && poke(list + LIST_CHANGES, changes.wrapping_add(1))).then(|| emptied(home + field)).map(|()| count)
    })?
}

/// Puts the `count` things back into the home's list at `field`, one by one as the game's script fills it.
pub fn fill_home_list(home: u64, field: u64, count: u32) -> bool {
    if !is_home(home) || count == 0 || count > LIST_MOST {
        return false;
    }
    let Some(list) = peek::<u64>(home + field).filter(|list| *list > 0x10000 && list % 8 == 0) else {
        return false;
    };
    let (Some(now), Some(mut changes)) = (peek::<u32>(list + LIST_COUNT), peek::<u32>(list + LIST_CHANGES)) else {
        return false;
    };
    // Only a list that still says it has none is ours to fill.
    now == 0 && locked(|base| {
        let grew: extern "system" fn(u64) = function(base + LIST_GREW.0);
        (1..=count).all(|so_far| {
            changes = changes.wrapping_add(1);
            poke(list + LIST_COUNT, so_far) && poke(list + LIST_CHANGES, changes) && {
                grew(home + field);
                true
            }
        })
    }) == Some(true)
}

/// A tile of the home screen's list is of this class, and the list holds each in a wrapper of that one
/// (as VISE reads them: the list's storage at 8, its things from 0x28 of that, a wrapper's tile at 8).
const TILE_CLASS: u32 = 0x5E56_4F80;
const WRAPPER_CLASS: u32 = 0x3300_F2B0;
const LIST_STORAGE: u64 = 0x8;
const ARRAY_THINGS: u64 = 0x28;
const TILE_ICON: u64 = 0x8;
const TILE_DOT: u64 = 0x10;

fn class_of(object: u64) -> Option<u32> {
    peek::<u64>(object).and_then(|class| peek::<u32>(class + 0x18))
}

/// The tiles of the home screen as they are now, each as the base its fields are counted from. None of
/// them when one is not what a tile was read to be.
pub fn home_tiles(home: u64) -> Vec<u64> {
    let sound = |address: &u64| *address > 0x10000 && address % 8 == 0;
    let Some(list) = is_home(home).then(|| peek::<u64>(home + HOME_TILES)).flatten().filter(sound) else {
        return Vec::new();
    };
    let (Some(storage), Some(count)) = (peek::<u64>(list + LIST_STORAGE).filter(sound), peek::<u32>(list + LIST_COUNT).filter(|count| *count != 0 && *count <= LIST_MOST)) else {
        return Vec::new();
    };
    let tiles: Vec<u64> = (0..u64::from(count))
        .filter_map(|index| {
            let wrapper = peek::<u64>(storage + ARRAY_THINGS + index * 8).filter(sound).filter(|wrapper| class_of(*wrapper) == Some(WRAPPER_CLASS))?;
            peek::<u64>(wrapper + 8).filter(sound).filter(|tile| class_of(*tile) == Some(TILE_CLASS)).map(|tile| tile + 8)
        })
        .collect();
    if tiles.len() == count as usize { tiles } else { Vec::new() }
}

/// A tile's number, its picture and whether its red dot shows.
pub fn tile_look(tile: u64) -> Option<(u32, u64, u8)> {
    (class_of(tile - 8) == Some(TILE_CLASS)).then(|| Some((peek::<u32>(tile)?, peek::<u64>(tile + TILE_ICON)?, peek::<u8>(tile + TILE_DOT)?))).flatten()
}

/// A tile's picture and its dot set, and the UI told of both.
pub fn set_tile_look(tile: u64, icon: u64, dot: u8) -> bool {
    class_of(tile - 8) == Some(TILE_CLASS) && icon != 0 && locked(|base| {
        let told: extern "system" fn(u64) = function(base + FIELD_TOLD.0);
        poke(tile + TILE_ICON, icon) && poke(tile + TILE_DOT, dot) && {
            told(tile + TILE_ICON);
            told(tile + TILE_DOT);
            true
        }
    }) == Some(true)
}

/// `size` bytes (1, 4 or 8) at `at` of the home screen's object.
pub fn home_field(home: u64, at: u64, size: u64) -> Option<u64> {
    if !is_home(home) || at < 0x28 || at > 0xC0 {
        return None;
    }
    match size {
        1 => peek::<u8>(home + at).map(u64::from),
        4 => peek::<u32>(home + at).map(u64::from),
        8 => peek::<u64>(home + at),
        _ => None,
    }
}

const PROMPT_HIDE: usize = 80;
const PROMPT_SHOW_FOR: usize = 688;
type PromptShowFor = extern "system" fn(u64, *const std::ffi::c_char, u32, *mut u32) -> i32;
type PromptHide = extern "system" fn(u64, u32) -> i32;

/// A prompt in the game's own list of them (a word and the button of the action named `action`, as the
/// listener has it bound): gives its number, to take it away with. None when VISE has no such prompts.
pub fn prompt(text: &str, action: &str) -> Option<u32> {
    let (ctx, show) = entry(PROMPT_SHOW_FOR)?;
    let text = CString::new(text).ok()?;
    let show: PromptShowFor = function(show);
    let mut id = 0u32;
    (show(ctx, text.as_ptr(), name_hash(action), &mut id) == OK && id != 0).then_some(id)
}

pub fn prompt_gone(id: u32) {
    if let Some((ctx, hide)) = entry(PROMPT_HIDE) {
        let hide: PromptHide = function(hide);
        hide(ctx, id);
    }
}

/// PAD::SET_CONTROL_VALUE_NEXT_FRAME(set, action, value): the game takes the action as pressed that far in
/// its next frame.
const SET_CONTROL_VALUE: u64 = 0x045C_4FA1_175D_A798;
/// The actions the phone's home screen is walked with (up, down, left, right), as the game's menus name
/// them and as its front end does.
pub const WALKS: [[&str; 4]; 2] = [["INPUT_GAME_MENU_UP", "INPUT_GAME_MENU_DOWN", "INPUT_GAME_MENU_LEFT", "INPUT_GAME_MENU_RIGHT"], ["INPUT_FRONTEND_UP", "INPUT_FRONTEND_DOWN", "INPUT_FRONTEND_LEFT", "INPUT_FRONTEND_RIGHT"]];

/// One press of `action` for the game's next frame, in each of the control sets whose bit is set in `sets`.
pub fn press_action(action: &str, sets: u32) {
    for set in (0..3u64).filter(|set| sets & (1 << set) != 0) {
        vicehook::native(SET_CONTROL_VALUE, &[set, u64::from(name_hash(action)), u64::from(1.0f32.to_bits())]);
    }
}

/// Debug: as `poke_named`, and further: with `follow` the field at `at` is taken as a pointer and the write
/// goes `follow` bytes into what it points to. `size` 0 writes nothing and gives the 28 words found there
/// as text (and what of them reads as letters).
pub fn poke_deep(name: u32, at: u64, size: u64, value: u64, follow: Option<u64>) -> Result<u64, String> {
    let name = if name == 0 { HOME_NAME } else { name };
    let (_, _, object) = registered().into_iter().find(|(known, _, _)| *known == name).ok_or("not registered")?;
    if at > 0x400 {
        return Err("too far".to_string());
    }
    let field = match follow {
        Some(inner) if inner <= 0x400 => peek::<u64>(object + 8 + at).filter(|to| *to > 0x10000 && to % 8 == 0).ok_or("no pointer there")? + inner,
        Some(_) => return Err("too far".to_string()),
        None => object + 8 + at,
    };
    if size == 0 {
        let words: Vec<u64> = (0..28).map(|word| peek::<u64>(field + word * 8).unwrap_or(0xDEAD)).collect();
        let letters: String = words.iter().flat_map(|word| word.to_le_bytes()).map(|byte| if (0x20..0x7F).contains(&byte) { byte as char } else { '.' }).collect();
        return Err(format!("at {field:x} (class {:x?}): {} | {letters}", class_of(field), words.iter().map(|word| format!("{word:x}")).collect::<Vec<_>>().join(" ")));
    }
    let before = match size {
        1 => peek::<u8>(field).map(u64::from),
        4 => peek::<u32>(field).map(u64::from),
        8 => peek::<u64>(field),
        _ => None,
    }
    .ok_or("not readable")?;
    locked(|base| {
        let told: extern "system" fn(u64) = function(base + FIELD_TOLD.0);
        let wrote = match size {
            1 => poke(field, value as u8),
            4 => poke(field, value as u32),
            _ => poke(field, value),
        };
        if wrote {
            told(field);
        }
        wrote
    })
    .filter(|wrote| *wrote)
    .map(|_| before)
    .ok_or("not written".to_string())
}

/// How long the game's last frame took, in seconds.
pub fn frame_time() -> f32 {
    f32::from_bits(vicehook::native(FRAME_TIME, &[])[0] as u32)
}

/// The game's draw order for the script sprites that follow in this turn.
pub fn draw_order(order: i32) {
    vicehook::native(DRAW_ORDER, &[order as u32 as u64]);
}

/// Which render target the script draws that follow go to; 0 is the screen.
pub fn text_render_id(id: i32) {
    vicehook::native(TEXT_RENDER_ID, &[id as u32 as u64]);
}

/// What the game says of `entity`'s render target numbered `number`: its id, its hash, and whether it is ready.
pub fn render_target(entity: Entity, number: i32) -> (i32, u32, bool) {
    if entity == [0; 2] {
        return (-1, 0, false);
    }
    let cells = [entity[0], entity[1], number as u32 as u64];
    (vicehook::native(RENDER_TARGET_ID, &cells)[0] as i32, vicehook::native(RENDER_TARGET_HASH, &cells)[0] as u32, vicehook::native(RENDER_TARGET_READY, &cells)[0] & 0xFF != 0)
}

/// Where `entity`'s bone numbered `bone` was last drawn, on the screen; None when it is not on it.
pub fn last_drawn(entity: Entity, bone: i32) -> Option<[f32; 2]> {
    if entity == [0; 2] {
        return None;
    }
    let world = vicehook::native(LAST_DRAWN, &[entity[0], entity[1], bone as u32 as u64]);
    let (mut across, mut down) = (0f32, 0f32);
    let seen = vicehook::native(TO_SCREEN, &[world[0], world[1], &raw mut across as u64, &raw mut down as u64]);
    (seen[0] & 0xFF != 0 && across.is_finite() && down.is_finite()).then_some([across, down])
}

/// Something in the game's world, as the game hands it out.
pub type Entity = [u64; 2];

/// The entry at `at` of VISE's game-UI table with the table's context; None when VISE is not loaded, its
/// game UI is not up, or its table is older than the entry.
fn entry(at: usize) -> Option<(u64, u64)> {
    let name: Vec<u16> = MODULE.encode_utf16().chain([0]).collect();
    let module = unsafe { GetModuleHandleW(name.as_ptr()) };
    if module.is_null() {
        return None;
    }
    let get = unsafe { GetProcAddress(module, GET_GAME_UI.as_ptr().cast()) };
    if get.is_null() {
        return None;
    }
    let get: GetGameUi = unsafe { std::mem::transmute(get) };
    let mut table = [0u8; TABLE_SIZE];
    if get(table.as_mut_ptr().cast(), TABLE_SIZE as u32) == 0 {
        return None;
    }
    let word = |at: usize| u32::from_le_bytes(table[at..at + 4].try_into().unwrap_or_default());
    let pointer = |at: usize| u64::from_le_bytes(table[at..at + 8].try_into().unwrap_or_default());
    if (word(0) as usize) < at + 8 || word(AVAILABLE) == 0 {
        return None;
    }
    let (ctx, entry) = (pointer(CTX), pointer(at));
    (ctx != 0 && entry != 0).then_some((ctx, entry))
}

fn function<F: Copy>(address: u64) -> F {
    unsafe { std::mem::transmute_copy(&address) }
}

/// A picture the game holds, as `sprite::Picture`, with its key to hand to the phone.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Picture {
    key: u64,
    name: u32,
}

impl Picture {
    /// The picture's key, as the phone's own pictures are named by.
    pub fn key(&self) -> u64 {
        self.key
    }

    /// Gives the game `width` x `height` pixels (RGBA, rows from the top) under `name`; the same name
    /// again replaces the picture.
    pub fn set(name: &str, width: u32, height: u32, pixels: &[u8]) -> Option<Picture> {
        if pixels.len() != width as usize * height as usize * 4 {
            return None;
        }
        let (key, name) = super::sprite::give(name, width, height, pixels)?;
        Some(Picture { key, name })
    }
}

/// Draws the part `uv` (left, top, right, bottom, 0 to 1) of `picture` with its middle at `centre` and of
/// `size` (parts of the screen), turned by `turn` about its middle, tinted with `color`. For this frame
/// only. The game takes the turn in radians, counter-clockwise, and makes it in parts of the screen (so a
/// turned sprite is sheared on a screen that is not square): `glass::Place::heading` gives it.
pub fn draw(picture: Picture, centre: [f32; 2], size: [f32; 2], turn: f32, color: [u8; 4], uv: [f32; 4]) {
    let real = |value: f32| u64::from(value.to_bits());
    let cells = [
        picture.key,
        u64::from(picture.name),
        real(centre[0]),
        real(centre[1]),
        real(size[0]),
        real(size[1]),
        real(turn),
        u64::from(color[0]),
        u64::from(color[1]),
        u64::from(color[2]),
        u64::from(color[3]),
        real(uv[0]),
        real(uv[1]),
        real(uv[2]),
        real(uv[3]),
    ];
    vicehook::native(DRAW_SPRITE, &cells);
    super::sprite::drawn(picture.key, picture.name);
}

/// Asks for a tile named `label` with `icon` on the phone's home grid. Gives the tile's number and what
/// VISE answered (`OK`, or `NOT_NOW` while the phone is down: the tile then lands when it comes up); None
/// when there is no such VISE or it refused.
pub fn add_tile(name: &str, label: &str, icon: Picture) -> Option<(u32, i32)> {
    let (ctx, add) = entry(APP_ADD)?;
    let (name, label) = (CString::new(name).ok()?, CString::new(label).ok()?);
    let add: AppAdd = function(add);
    let mut id = 0u32;
    let status = add(ctx, name.as_ptr(), label.as_ptr(), icon.key, &mut id);
    ((status == OK || status == NOT_NOW) && id != 0).then_some((id, status))
}

/// Whether the tile numbered `id` was opened since this was last asked.
pub fn opened(id: u32) -> bool {
    let Some((ctx, poll)) = entry(APP_POLL) else {
        return false;
    };
    let poll: AppPoll = function(poll);
    let mut opened = 0u32;
    poll(ctx, id, &mut opened) == OK && opened != 0
}

/// Whether the phone is up (its home screen is alive); None when VISE cannot say.
pub fn is_up() -> Option<bool> {
    let (ctx, is_open) = entry(IS_OPEN)?;
    let is_open: IsOpen = function(is_open);
    let mut open = 0i32;
    (is_open(ctx, &mut open) == OK).then_some(open != 0)
}

/// A call rings or is on, or the game's call screen is up: the phone is the game's then.
pub fn call_live() -> bool {
    let Some((ctx, state)) = entry(CALL_STATE) else {
        return false;
    };
    let state: CallState = function(state);
    // size, state, active id, screen registered, applied, on a call, can launch, reserved
    let mut info = [0u32; 8];
    info[0] = std::mem::size_of_val(&info) as u32;
    state(ctx, &mut info) == OK && (info[1] == RINGING || info[1] == CONNECTED || info[3] != 0)
}

/// What VISE knows of the phone's home screen: whether it is alive, what has the focus on it, and how
/// often it was cleared and filled.
#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Screen {
    size: u32,
    pub home: u32,
    pub filling: u32,
    pub claimed: u32,
    pub focus: u32,
    /// 0 nothing, 1 a tile of a mod, 2 a claimed screen, 3 one of the game's own apps.
    pub focus_kind: u32,
    pub focus_tile: u32,
    pub focus_slot: i32,
    pub fills: u64,
    pub clears: u64,
    pub changes: u64,
    pub token: u32,
    reserved: u32,
    label: [u8; 32],
    label_rest: [u8; 32],
}

type ScreenState = extern "system" fn(u64, *mut Screen) -> i32;

/// The phone's home screen as VISE sees it now; None when VISE cannot say.
pub fn screen() -> Option<Screen> {
    let (ctx, state) = entry(SCREEN_STATE)?;
    let state: ScreenState = function(state);
    let mut screen = Screen { size: std::mem::size_of::<Screen>() as u32, ..Screen::default() };
    (state(ctx, &mut screen) == OK).then_some(screen)
}

impl Screen {
    /// For the log.
    pub fn written(&self) -> String {
        format!("home {}, filling {}, claimed {} (token {:x}), focus {:x} kind {} tile {:x} slot {}, fills {}, clears {}, changes {}", self.home, self.filling, self.claimed, self.token, self.focus, self.focus_kind, self.focus_tile, self.focus_slot, self.fills, self.clears, self.changes)
    }
}

/// The game's actions that the phone's Back button (B on the pad, R on the keyboard) may stand for, and a
/// few others to tell whether the game answers at all: for the log.
pub const ACTIONS: [&str; 12] = ["INPUT_CELLPHONE_CANCEL", "INPUT_FRONTEND_CANCEL", "INPUT_FRONTEND_RRIGHT", "INPUT_SCRIPT_RRIGHT", "INPUT_GAME_MENU_CANCEL", "INPUT_RELOAD", "INPUT_PHONE", "INPUT_FRONTEND_ACCEPT", "INPUT_FRONTEND_UP", "INPUT_FRONTEND_DOWN", "INPUT_SPRINT", "INPUT_JUMP"];
/// Those of them that leave the phone or one of its screens.
pub const LEAVING: [&str; 5] = ["INPUT_CELLPHONE_CANCEL", "INPUT_FRONTEND_CANCEL", "INPUT_FRONTEND_RRIGHT", "INPUT_SCRIPT_RRIGHT", "INPUT_GAME_MENU_CANCEL"];
/// PAD::IS_CONTROL_PRESSED(set, action) -> bool and PAD::DISABLE_CONTROL_ACTION(set, action, for this frame).
const IS_CONTROL_PRESSED: u64 = 0x6A8D_A5B5_0C5D_E432;
const DISABLE_CONTROL_ACTION: u64 = 0xF863_0943_0166_4992;

/// Which of `ACTIONS` the game calls pressed right now in the control set `set`, one bit each.
pub fn actions(set: u64) -> u32 {
    ACTIONS.iter().enumerate().fold(0, |pressed, (bit, action)| pressed | (u32::from(vicehook::native(IS_CONTROL_PRESSED, &[set, u64::from(name_hash(action))])[0] & 0xFF != 0) << bit))
}

/// The names of the actions whose bits are set in `pressed`.
pub fn action_names(pressed: u32) -> String {
    let names: Vec<&str> = ACTIONS.iter().enumerate().filter(|(bit, _)| pressed & (1 << bit) != 0).map(|(_, name)| name.trim_start_matches("INPUT_")).collect();
    if names.is_empty() { "none".to_string() } else { names.join(" ") }
}

/// Asks the game not to act on the actions that leave the phone, for this frame, in the control sets of
/// the player and of the menus.
pub fn disable_leaving() {
    for set in [0u64, 2] {
        for action in LEAVING {
            vicehook::native(DISABLE_CONTROL_ACTION, &[set, u64::from(name_hash(action)), 1]);
        }
    }
}

/// Says that a screen of ours is on the phone (`shown`) or no longer, under the tile's number, so that
/// VISE keeps the home's pages still meanwhile. Gives what VISE answered.
pub fn claim(token: u32, shown: bool, label: &str) -> Option<i32> {
    let (ctx, set) = entry(OVERLAY_SET)?;
    let label = CString::new(label).ok()?;
    let set: OverlaySet = function(set);
    Some(set(ctx, token, i32::from(shown), label.as_ptr()))
}

/// Whether the player sits in a vehicle, in whichever seat.
pub fn in_vehicle() -> bool {
    let ped = vicehook::native(PLAYER, &[]);
    ped != [0; 2] && vicehook::native(VEHICLE_OF, &[ped[0], ped[1], 0]) != [0; 2]
}

/// What the player has in the right hand, in the left hand, and what the game calls held, each with its
/// model's hash; nothing is `[0, 0]`. One of them is the phone while it is up (which, the game must show).
pub fn in_hands() -> [(Entity, u64); 3] {
    let ped = vicehook::native(PLAYER, &[]);
    [IN_RIGHT_HAND, IN_LEFT_HAND, HELD].map(|asked| {
        if ped == [0; 2] {
            return ([0; 2], 0);
        }
        let entity = vicehook::native(asked, &[ped[0], ped[1]]);
        (entity, if entity == [0; 2] { 0 } else { vicehook::native(MODEL_OF, &[entity[0], entity[1]])[0] })
    })
}

/// Where the point `offset` (metres from `entity`'s middle, along its own axes) is on the screen, as
/// parts of it from the left and from the top; None when it is not on it.
pub fn on_screen(entity: Entity, [x, y, z]: [f32; 3]) -> Option<[f32; 2]> {
    if entity == [0; 2] {
        return None;
    }
    let pack = |low: f32, high: f32| u64::from(low.to_bits()) | (u64::from(high.to_bits()) << 32);
    let world = vicehook::native(TO_WORLD, &[entity[0], entity[1], pack(x, y), pack(z, 0.0)]);
    let (mut across, mut down) = (0f32, 0f32);
    let seen = vicehook::native(TO_SCREEN, &[world[0], world[1], &raw mut across as u64, &raw mut down as u64]);
    (seen[0] & 0xFF != 0 && across.is_finite() && down.is_finite()).then_some([across, down])
}

/// How far the camera looks up (degrees, down is negative), and whether it is the first-person one.
pub fn camera() -> (f32, bool) {
    (f32::from_bits(vicehook::native(CAM_PITCH, &[])[0] as u32), vicehook::native(FULL_FIRST_PERSON, &[])[0] & 0xFF != 0)
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetModuleHandleW(name: *const u16) -> *mut c_void;
    fn GetProcAddress(module: *mut c_void, name: *const c_char) -> *mut c_void;
    fn GetCurrentProcess() -> *mut c_void;
    fn ReadProcessMemory(process: *mut c_void, from: *const c_void, to: *mut c_void, size: usize, done: *mut usize) -> i32;
    fn WriteProcessMemory(process: *mut c_void, to: *mut c_void, from: *const c_void, size: usize, done: *mut usize) -> i32;
}
