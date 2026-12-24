//! The game's radio menu kept open while the listener is in the panel: the game goes on seeing the menu's
//! button (D-pad Left, the Left arrow) held, and does not see the presses that are the panel's.
//!
//! The game knows of the buttons only what its runner reads for it, and the runner reads them in three places:
//! SDL's `SDL_GetGamepadButton` and `SDL_GetGamepadAxis`, `XInputGetState`, and for a keyboard `GetAsyncKeyState`. Each is answered here
//! by a function that asks the real one and then edits the answer. The right stick is kept from the game so, too. Nothing of the game's own code is touched,
//! only a pointer each: SDL's exports jump through a table of their own, and the other two stand in the
//! runner's import table. They are put in when the panel is first shown and taken out with the plugin.
//!
//! What is wanted has to be asked for in every frame (`ask`): a game that stands still, or a plugin that
//! stopped, has its buttons back a moment later. The plugin itself reads the pad from Windows and the keys from
//! the loader, past all of this.

use std::ffi::{CStr, c_char, c_void};
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU16, AtomicU64, AtomicUsize, Ordering};
use std::time::Duration;

/// What was asked for holds this long.
const STALE: Duration = Duration::from_millis(200);

/// The pad's buttons as XInput's bits.
pub const UP: u16 = 0x0001;
pub const DOWN: u16 = 0x0002;
pub const LEFT: u16 = 0x0004;
pub const RIGHT: u16 = 0x0008;
pub const A: u16 = 0x1000;
pub const B: u16 = 0x2000;
pub const X: u16 = 0x4000;
pub const Y: u16 = 0x8000;
/// The same as a keyboard's keys, and as SDL numbers a gamepad's buttons.
const KEYS: [(u16, i32); 6] = [(UP, 0x26), (DOWN, 0x28), (LEFT, 0x25), (RIGHT, 0x27), (A, 0x0D), (B, 0x08)];
const SDL: [(u16, i32); 8] = [(A, 0), (B, 1), (X, 2), (Y, 3), (UP, 11), (DOWN, 12), (LEFT, 13), (RIGHT, 14)];

/// What the game does not see of the right stick.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[repr(u8)]
pub enum Stick {
    /// It sees all of it.
    #[default]
    Seen,
    /// Not that it is pushed down.
    NoDown,
    Hidden,
}

/// What the game is to be told of the buttons.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Told {
    /// Not seen by the game, whatever is pressed.
    pub hidden: u16,
    /// The menu's button seen held, whether it is or not.
    pub menu: bool,
    pub stick: Stick,
}

static HIDDEN: AtomicU16 = AtomicU16::new(0);
/// The menu's button held on the pad, and on the keyboard: only on what the listener uses, so that the game's
/// prompts do not change to the other.
static MENU_PAD: AtomicBool = AtomicBool::new(false);
static MENU_KEY: AtomicBool = AtomicBool::new(false);
static STICK: AtomicU8 = AtomicU8::new(0);
static ASKED_AT: AtomicU64 = AtomicU64::new(0);

static SDL_REAL: AtomicUsize = AtomicUsize::new(0);
static AXIS_REAL: AtomicUsize = AtomicUsize::new(0);
static XINPUT_REAL: AtomicUsize = AtomicUsize::new(0);
static KEYS_REAL: AtomicUsize = AtomicUsize::new(0);
/// Where each of the pointers stands.
static SDL_AT: AtomicUsize = AtomicUsize::new(0);
static AXIS_AT: AtomicUsize = AtomicUsize::new(0);
static XINPUT_AT: AtomicUsize = AtomicUsize::new(0);
static KEYS_AT: AtomicUsize = AtomicUsize::new(0);
static TRIED: AtomicBool = AtomicBool::new(false);

/// This frame's wish. `pad`: the listener uses a pad.
pub fn ask(told: Told, pad: bool) {
    HIDDEN.store(told.hidden, Ordering::Relaxed);
    STICK.store(told.stick as u8, Ordering::Relaxed);
    MENU_PAD.store(told.menu && pad, Ordering::Relaxed);
    MENU_KEY.store(told.menu && !pad, Ordering::Relaxed);
    ASKED_AT.store(if told == Told::default() { 0 } else { now() }, Ordering::Release);
}

fn now() -> u64 {
    unsafe { GetTickCount64() }
}

fn wanted() -> bool {
    let at = ASKED_AT.load(Ordering::Acquire);
    at != 0 && now().saturating_sub(at) < STALE.as_millis() as u64
}

/// The buttons that are down, as the game is told of them.
fn edited(buttons: u16, hidden: u16, menu: bool) -> u16 {
    (buttons & !hidden) | if menu { LEFT } else { 0 }
}

fn one(down: bool, bit: u16, menu: bool) -> bool {
    if !wanted() {
        return down;
    }
    edited(if down { bit } else { 0 }, HIDDEN.load(Ordering::Relaxed), menu && bit == LEFT) != 0
}

/// The right stick as the game is told of it; `down` is more in `y`, as SDL has it.
fn stick(x: i16, y: i16, kept: u8) -> (i16, i16) {
    if kept == Stick::Hidden as u8 {
        (0, 0)
    } else if kept == Stick::NoDown as u8 {
        (x, y.min(0))
    } else {
        (x, y)
    }
}

type SdlAxis = extern "C" fn(*mut c_void, i32) -> i16;
type SdlButton = extern "C" fn(*mut c_void, i32) -> bool;
type XInputState = extern "system" fn(u32, *mut State) -> u32;
type KeyState = extern "system" fn(i32) -> i16;

#[repr(C)]
struct State {
    packet: u32,
    buttons: u16,
    triggers: [u8; 2],
    left: [i16; 2],
    right: [i16; 2],
}

extern "C" fn sdl_button(pad: *mut c_void, button: i32) -> bool {
    let real: SdlButton = unsafe { std::mem::transmute(SDL_REAL.load(Ordering::Acquire)) };
    let down = real(pad, button);
    match SDL.iter().find(|(_, number)| *number == button) {
        Some((bit, _)) => one(down, *bit, MENU_PAD.load(Ordering::Relaxed)),
        None => down,
    }
}

extern "C" fn sdl_axis(pad: *mut c_void, axis: i32) -> i16 {
    let real: SdlAxis = unsafe { std::mem::transmute(AXIS_REAL.load(Ordering::Acquire)) };
    let value = real(pad, axis);
    match axis {
        2 if wanted() => stick(value, 0, STICK.load(Ordering::Relaxed)).0,
        3 if wanted() => stick(0, value, STICK.load(Ordering::Relaxed)).1,
        _ => value,
    }
}

extern "system" fn xinput_state(slot: u32, state: *mut State) -> u32 {
    let real: XInputState = unsafe { std::mem::transmute(XINPUT_REAL.load(Ordering::Acquire)) };
    let answer = real(slot, state);
    if answer == 0 && !state.is_null() && wanted() {
        let state = unsafe { &mut *state };
        state.buttons = edited(state.buttons, HIDDEN.load(Ordering::Relaxed), MENU_PAD.load(Ordering::Relaxed));
        // Up is more here.
        let (x, y) = stick(state.right[0], state.right[1].saturating_neg(), STICK.load(Ordering::Relaxed));
        state.right = [x, y.saturating_neg()];
        // A reader that looks at the packet's number first must not take the edited answer for an old one.
        state.packet = state.packet.wrapping_mul(2).wrapping_add(u32::from(MENU_PAD.load(Ordering::Relaxed)));
    }
    answer
}

extern "system" fn key_state(key: i32) -> i16 {
    let real: KeyState = unsafe { std::mem::transmute(KEYS_REAL.load(Ordering::Acquire)) };
    let state = real(key);
    let Some((bit, _)) = KEYS.iter().find(|(_, code)| *code == key).filter(|_| wanted()) else {
        return state;
    };
    if one(state < 0, *bit, MENU_KEY.load(Ordering::Relaxed)) { i16::MIN } else { 0 }
}

/// Which of the runner's ways of reading the buttons are answered here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ways {
    pub sdl: bool,
    pub xinput: bool,
    pub keys: bool,
}

impl Ways {
    /// The game can be told of the listener's buttons: of a pad's, or of a keyboard's.
    pub fn serve(self, pad: bool) -> bool {
        if pad { self.sdl || self.xinput } else { self.keys }
    }
}

pub fn ways() -> Ways {
    let there = |at: &AtomicUsize| at.load(Ordering::Acquire) != 0;
    Ways { sdl: there(&SDL_AT) && there(&AXIS_AT), xinput: there(&XINPUT_AT), keys: there(&KEYS_AT) }
}

/// Puts them in, once: the loader hides keys in the same import table and puts its own function there
/// once too, so whichever came second goes on to the first.
pub fn install() -> Ways {
    if !TRIED.swap(true, Ordering::SeqCst) {
        unsafe {
            if let Some(place) = sdl_place(c"SDL_GetGamepadAxis") {
                put(place, sdl_axis as SdlAxis as usize, &AXIS_REAL, &AXIS_AT);
            }
            if let Some(place) = sdl_place(c"SDL_GetGamepadButton") {
                put(place, sdl_button as SdlButton as usize, &SDL_REAL, &SDL_AT);
            }
            if let Some(place) = import(c"XInputGetState") {
                put(place, xinput_state as XInputState as usize, &XINPUT_REAL, &XINPUT_AT);
            }
            if let Some(place) = import(c"GetAsyncKeyState") {
                put(place, key_state as KeyState as usize, &KEYS_REAL, &KEYS_AT);
            }
        }
    }
    ways()
}

/// Takes them out again, each where it still stands as it was put in.
pub fn uninstall() {
    ASKED_AT.store(0, Ordering::SeqCst);
    for (at, ours, real) in [(&SDL_AT, sdl_button as SdlButton as usize, &SDL_REAL), (&AXIS_AT, sdl_axis as SdlAxis as usize, &AXIS_REAL), (&XINPUT_AT, xinput_state as XInputState as usize, &XINPUT_REAL), (&KEYS_AT, key_state as KeyState as usize, &KEYS_REAL)] {
        let place = at.swap(0, Ordering::SeqCst) as *mut usize;
        if !place.is_null() {
            unsafe {
                if (*place.cast::<AtomicUsize>()).load(Ordering::SeqCst) == ours {
                    write(place, real.load(Ordering::SeqCst));
                }
            }
        }
    }
}

unsafe fn put(place: *mut usize, ours: usize, real: &AtomicUsize, at: &AtomicUsize) {
    unsafe {
        let before = (*place.cast::<AtomicUsize>()).load(Ordering::SeqCst);
        if before == 0 || before == ours {
            return;
        }
        // The real one is known before anybody can come to ours.
        real.store(before, Ordering::SeqCst);
        if write(place, ours) {
            at.store(place as usize, Ordering::SeqCst);
        }
    }
}

unsafe fn write(place: *mut usize, value: usize) -> bool {
    const READWRITE: u32 = 4;
    let mut before = 0;
    unsafe {
        if VirtualProtect(place.cast(), size_of::<usize>(), READWRITE, &mut before) == 0 {
            return false;
        }
        (*place.cast::<AtomicUsize>()).store(value, Ordering::SeqCst);
        VirtualProtect(place.cast(), size_of::<usize>(), before, &mut before);
    }
    true
}

/// The place in SDL's own table that its export jumps through: `jmp [rip + n]`, with or without a prefix. None
/// with an SDL that is made otherwise.
unsafe fn sdl_place(export: &CStr) -> Option<*mut usize> {
    let name: Vec<u16> = "SDL3.dll\0".encode_utf16().collect();
    unsafe {
        let module = GetModuleHandleW(name.as_ptr());
        if module.is_null() {
            return None;
        }
        let export = GetProcAddress(module, export.as_ptr()) as *const u8;
        if export.is_null() {
            return None;
        }
        let jump = if *export == 0x48 { export.add(1) } else { export };
        if [*jump, *jump.add(1)] != [0xFF, 0x25] {
            return None;
        }
        let place = jump.add(6).offset(jump.add(2).cast::<i32>().read_unaligned() as isize) as usize;
        let inside = (module as usize..module as usize + image_size(module)?).contains(&place);
        (inside && place % size_of::<usize>() == 0).then_some(place as *mut usize)
    }
}

unsafe fn image_size(module: *const c_void) -> Option<usize> {
    unsafe {
        let base = module.cast::<u8>();
        let header = base.add(base.add(0x3C).cast::<u32>().read_unaligned() as usize);
        (header.cast::<u32>().read_unaligned() == 0x4550).then(|| header.add(24 + 56).cast::<u32>().read_unaligned() as usize)
    }
}

/// Where the runner's own program keeps the address of the function it imports by this name.
unsafe fn import(wanted: &CStr) -> Option<*mut usize> {
    unsafe {
        let base = GetModuleHandleW(std::ptr::null()).cast::<u8>();
        let size = image_size(base.cast())?;
        let inside = |rva: u32| rva != 0 && (rva as usize) < size;
        let header = base.add(base.add(0x3C).cast::<u32>().read_unaligned() as usize);
        let imports = header.add(24 + 120).cast::<u32>().read_unaligned();
        if !inside(imports) {
            return None;
        }
        let mut entry = base.add(imports as usize).cast::<[u32; 5]>();
        loop {
            let [names, _, _, library, addresses] = entry.read_unaligned();
            if library == 0 {
                return None;
            }
            if inside(names) && inside(addresses) {
                let (mut name, mut address) = (base.add(names as usize).cast::<u64>(), base.add(addresses as usize).cast::<usize>());
                while name.read() != 0 {
                    let at = name.read();
                    if at >> 63 == 0 && inside(at as u32) && CStr::from_ptr(base.add(at as usize + 2).cast::<c_char>()) == wanted {
                        return Some(address);
                    }
                    (name, address) = (name.add(1), address.add(1));
                }
            }
            entry = entry.add(1);
        }
    }
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetTickCount64() -> u64;
    fn GetModuleHandleW(name: *const u16) -> *mut c_void;
    fn GetProcAddress(module: *mut c_void, name: *const c_char) -> *mut c_void;
    fn VirtualProtect(at: *mut c_void, size: usize, protect: u32, before: *mut u32) -> i32;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_game_sees_the_menus_button_held_and_not_the_presses_that_are_the_panels() {
        let panels = UP | DOWN | RIGHT | A | B;
        // In the panel: whatever the thumb does, Left alone is seen; the other buttons as they are.
        for pressed in [0, UP, DOWN, LEFT, RIGHT, A, B, A | RIGHT, B | UP] {
            assert_eq!(edited(pressed, panels, true), LEFT);
            assert_eq!(edited(pressed | 0x0200 | 0x4000, panels, true), LEFT | 0x0200 | 0x4000);
        }
        // Looked at from outside: only Down is the panel's, and Left is the listener's own.
        assert_eq!((edited(LEFT | DOWN | A, DOWN, false), edited(0, DOWN, false)), (LEFT | A, 0));
        // Just closed: none of them until they are let go.
        assert_eq!(edited(LEFT | B, panels | LEFT, false), 0);
        assert_eq!([Stick::Seen, Stick::NoDown, Stick::Hidden].map(|kept| (stick(5, 9, kept as u8), stick(5, -9, kept as u8))), [((5, 9), (5, -9)), ((5, 0), (5, -9)), ((0, 0), (0, 0))]);
        assert!(KEYS.iter().all(|(bit, _)| SDL.iter().any(|(other, _)| other == bit)));
    }
}
