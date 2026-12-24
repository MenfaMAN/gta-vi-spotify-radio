use std::ffi::{CString, c_char, c_void};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Instant;

use super::memory::function;
use crate::vicehook;

type GetGameUi = extern "system" fn(*mut c_void, u32) -> i32;
type TextSet = extern "system" fn(u64, u32, *const c_char) -> i32;
type TextClear = extern "system" fn(u64, u32) -> i32;
type PictureRgba = extern "system" fn(u64, *const c_char, u32, u32, *const u8, usize, *mut u64) -> i32;

struct GameUi {
    ctx: u64,
    set: u64,
    clear: u64,
    picture: u64,
}

const MODULE: &str = "vise_core.dll";
const GET_GAME_UI: &[u8] = b"vise_core_get_gameui_api\0";
const TABLE_SIZE: usize = 632;
const AVAILABLE: usize = 8;
const CTX: usize = 16;
const PICTURE_RGBA: usize = 592;
const TEXT_SET: usize = 616;
const TEXT_CLEAR: usize = 624;
const TEXT_MAX: usize = 255;
const OK: i32 = 0;

static SET: Mutex<Vec<u32>> = Mutex::new(Vec::new());
static SAID: AtomicBool = AtomicBool::new(false);
static MISSED: AtomicBool = AtomicBool::new(false);
static PICTURE_MISSED: AtomicBool = AtomicBool::new(false);
/// Microseconds spent handing pictures to the game since the plugin started.
static GIVEN_MICROS: AtomicU64 = AtomicU64::new(0);

pub fn set_text(hash: u32, text: &str) -> bool {
    let Some(game_ui) = game_ui() else {
        if !MISSED.swap(true, Ordering::SeqCst) {
            vicehook::log("VISE 0.7.1 or later is not loaded yet: no station names nor songs on the wheel until it is");
        }
        return false;
    };
    let Ok(words) = CString::new(clean(text)) else {
        return false;
    };
    let set: TextSet = function(game_ui.set);
    if set(game_ui.ctx, hash, words.as_ptr()) != OK {
        return false;
    }
    let mut hashes = SET.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if !hashes.contains(&hash) {
        hashes.push(hash);
    }
    if !SAID.swap(true, Ordering::SeqCst) {
        vicehook::log("station names and songs go through VISE");
    }
    true
}

/// Gives the game a picture (RGBA, rows from the top) under `name`, or replaces the one of that name. Gives
/// its key. On the game's script thread only.
pub fn picture(name: &str, width: u32, height: u32, pixels: &[u8]) -> Option<u64> {
    let game_ui = game_ui().filter(|game_ui| game_ui.picture != 0)?;
    let text = CString::new(name).ok()?;
    let set: PictureRgba = function(game_ui.picture);
    let mut key = 0u64;
    let started = Instant::now();
    let status = set(game_ui.ctx, text.as_ptr(), width, height, pixels.as_ptr(), pixels.len(), &mut key);
    GIVEN_MICROS.fetch_add(started.elapsed().as_micros() as u64, Ordering::Relaxed);
    if status != OK {
        if !PICTURE_MISSED.swap(true, Ordering::SeqCst) {
            vicehook::log(&format!("VISE did not take a picture of {width} x {height} (status {status})"));
        }
        return None;
    }
    // What the game holds for us, as far as the plugin can see it: this many pixels under this name.
    crate::mem::texture(name, width, height);
    Some(key)
}

/// Microseconds spent handing pictures to the game since the plugin started.
pub fn given_micros() -> u64 {
    GIVEN_MICROS.load(Ordering::Relaxed)
}

/// Gives the game a picture of a few pixels in the place of every large one it holds under `name` (or
/// under `name_2`, `name_3`): there is no call to take a picture back, and one given again under its
/// name replaces it. Only for pictures nothing was drawn from for several frames. On the game's script
/// thread only. Gives how many were made small.
pub fn rest(name: &str) -> usize {
    const SIDE: u32 = crate::mem::SMALL;
    const NOTHING: [u8; (SIDE * SIDE * 4) as usize] = [0; (SIDE * SIDE * 4) as usize];
    crate::mem::textures_of(name).iter().filter(|held| picture(held, SIDE, SIDE, &NOTHING).is_some()).count()
}

pub fn clear_texts() {
    let hashes = std::mem::take(&mut *SET.lock().unwrap_or_else(|poisoned| poisoned.into_inner()));
    let Some(game_ui) = game_ui() else {
        return;
    };
    let clear: TextClear = function(game_ui.clear);
    for hash in hashes {
        clear(game_ui.ctx, hash);
    }
}

/// VISE is there and gives what the station takes from it: its words and its pictures.
pub fn answers() -> bool {
    game_ui().is_some_and(|game_ui| game_ui.picture != 0)
}

fn game_ui() -> Option<GameUi> {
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
    if (word(0) as usize) < TABLE_SIZE || word(AVAILABLE) == 0 {
        return None;
    }
    let game_ui = GameUi { ctx: pointer(CTX), set: pointer(TEXT_SET), clear: pointer(TEXT_CLEAR), picture: pointer(PICTURE_RGBA) };
    (game_ui.ctx != 0 && game_ui.set != 0 && game_ui.clear != 0).then_some(game_ui)
}

fn clean(text: &str) -> String {
    let words: String = text.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    let words = &words[..words.floor_char_boundary(TEXT_MAX)];
    if words.is_empty() { " ".to_string() } else { words.to_string() }
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetModuleHandleW(name: *const u16) -> *mut c_void;
    fn GetProcAddress(module: *mut c_void, name: *const c_char) -> *mut c_void;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_for_vise_are_never_empty_nor_too_long_nor_hold_control_characters() {
        assert_eq!(clean(""), " ");
        assert_eq!(clean("A\tB"), "A B");
        assert_eq!(clean(&"\u{e9}".repeat(200)).len(), 254);
    }
}
