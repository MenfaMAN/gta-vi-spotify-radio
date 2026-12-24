//! The game's own bottom-centre subtitle line (its `SubtitleData` singleton), as VISE documents it for 1.0.2.1
//! (docs/re-deep/ambient-speech-1.0.2.1.md, section 9). Checked against the code before the first call, apart
//! from the radio's functions: a build where these differ plays the station without subtitles.

use std::collections::VecDeque;
use std::ffi::{CString, c_char};
use std::sync::Mutex;

use super::memory::{game, image, matches, read};

type Get = extern "system" fn() -> u64;
type Add = extern "system" fn(u64, u32, *const c_char) -> u32;
type Remove = extern "system" fn(u64, *mut u32);

const GET: u64 = 0x022D_3360;
const ADD: u64 = 0x027F_76F0;
const REMOVE: u64 = 0x027F_7D40;
const GET_CODE: [u8; 8] = [0x48, 0x8B, 0x05, 0x61, 0x0A, 0x8B, 0x08, 0xC3];
const ADD_CODE: [u8; 16] = [0x41, 0x56, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xEC, 0x20, 0x4D, 0x89, 0xC6, 0x89, 0xD5, 0x48];
const REMOVE_CODE: [u8; 16] = [0x44, 0x8B, 0x02, 0x45, 0x85, 0xC0, 0x0F, 0x84, 0x9B, 0x00, 0x00, 0x00, 0x8B, 0x81, 0xC8, 0x00];
const TEXT_MAX: usize = 500;
/// `SubtitleData`: the game's Speaker Name setting, as its own speaker lines check it.
const SPEAKER_NAMES: u64 = 0xE0;
const KEPT: usize = 8;

/// The last texts handed to the game, kept alive in case it reads one after the call returns.
static TEXTS: Mutex<VecDeque<CString>> = Mutex::new(VecDeque::new());

pub fn available() -> bool {
    matches(image(GET), &GET_CODE) && matches(image(ADD), &ADD_CODE) && matches(image(REMOVE), &REMOVE_CODE)
}

/// Shows `text` for `ms` milliseconds. Returns the line's handle, 0 when nothing was shown. Script thread only.
pub fn show(text: &str, ms: u32) -> u32 {
    let text = &text[..text.floor_char_boundary(TEXT_MAX)];
    let (Some(data), Ok(words)) = (data(), CString::new(text.replace('\0', " "))) else {
        return 0;
    };
    if text.trim().is_empty() {
        return 0;
    }
    let add: Add = game(ADD);
    let handle = add(data, ms.max(1), words.as_ptr());
    let mut texts = TEXTS.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    texts.push_back(words);
    if texts.len() > KEPT {
        texts.pop_front();
    }
    handle
}

/// Shows a song's line: the station's name in green, the words in italics and light yellow, so that nobody takes
/// them for something said in the game. `~italic~`, and that COLOR_YELLOW is the light one: seen on 1.0.2.1.
pub fn show_sung(station: &str, text: &str, ms: u32) -> u32 {
    show(&sung(station, text), ms)
}

pub fn sung(station: &str, text: &str) -> String {
    format!("~COLOR_GREEN~{station}:~s~ ~COLOR_YELLOW~~italic~{text}")
}

/// Shows `text` as said by `speaker`, the way the game writes its own speaker lines: the name in a colour,
/// a colon, the text (`~HC_0x%08x~%s:~s~ %s` in `SubtitleData::AddSubtitleSpeaker`, where the number is the
/// hash of a colour's name; `~COLOR_NAME~` is the same colour by its name). `color` is such a name without
/// `COLOR_`: seen working on 1.0.2.1 are BLUE, ORANGE, RED, GREEN, YELLOW, PURPLE, PINK, GOLD, TEAL, GREY.
pub fn show_spoken(speaker: &str, color: &str, text: &str, ms: u32) -> u32 {
    show(&spoken(speaker, color, text), ms)
}

pub fn spoken(speaker: &str, color: &str, text: &str) -> String {
    let color: String = color.chars().filter(|letter| letter.is_ascii_alphanumeric() || *letter == '_').collect();
    format!("~COLOR_{}~{speaker}:~s~ {text}", color.to_ascii_uppercase())
}

/// The game's Speaker Name setting is on.
pub fn speaker_names() -> bool {
    data().and_then(|data| read::<u8>(data + SPEAKER_NAMES)).is_some_and(|on| on != 0)
}

/// Takes the line `handle` off the screen (nothing for 0) and zeroes it.
pub fn clear(handle: &mut u32) {
    let Some(data) = data().filter(|_| *handle != 0) else {
        *handle = 0;
        return;
    };
    let remove: Remove = game(REMOVE);
    remove(data, handle);
    *handle = 0;
}

fn data() -> Option<u64> {
    if !available() {
        return None;
    }
    let get: Get = game(GET);
    Some(get()).filter(|data| *data != 0)
}
