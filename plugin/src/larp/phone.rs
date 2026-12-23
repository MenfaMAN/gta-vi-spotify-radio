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
}
