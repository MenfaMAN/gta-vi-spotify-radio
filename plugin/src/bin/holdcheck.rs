//! `hold` tried without the game, on the runner's own SDL: a made-up gamepad is plugged into SDL, its buttons
//! are pressed, and what the runner would be told is read the way the runner reads it.
//!
//!   holdcheck <SDL3.dll>
use std::ffi::{c_char, c_void};
use std::time::Duration;

use spotify_radio::hold::{self, A, B, DOWN, RIGHT, Stick, Told, UP};

#[repr(C)]
#[derive(Default)]
struct Desc {
    version: u32,
    kind: u16,
    padding: u16,
    vendor: u16,
    product: u16,
    axes: u16,
    buttons: u16,
    balls: u16,
    hats: u16,
    touchpads: u16,
    sensors: u16,
    padding2: [u16; 2],
    button_mask: u32,
    axis_mask: u32,
    pointers: [usize; 12],
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn LoadLibraryW(name: *const u16) -> *mut c_void;
    fn GetProcAddress(module: *mut c_void, name: *const c_char) -> *mut c_void;
}

#[link(name = "user32")]
unsafe extern "system" {
    fn GetAsyncKeyState(key: i32) -> i16;
}

fn main() {
    let path: Vec<u16> = std::env::args().nth(1).expect("the SDL3.dll").encode_utf16().chain([0]).collect();
    unsafe {
        let sdl = LoadLibraryW(path.as_ptr());
        assert!(!sdl.is_null(), "SDL3.dll did not load");
        macro_rules! sdl {
            ($name:literal, $kind:ty) => {
                std::mem::transmute::<*mut c_void, $kind>(GetProcAddress(sdl, $name.as_ptr()))
            };
        }
        const GAMEPAD: u32 = 0x2000;
        assert!(sdl!(c"SDL_Init", extern "C" fn(u32) -> bool)(GAMEPAD));
        let desc = Desc { version: size_of::<Desc>() as u32, kind: 1, axes: 6, buttons: 15, button_mask: 0x7FFF, axis_mask: 0x3F, ..Desc::default() };
        let id = sdl!(c"SDL_AttachVirtualJoystick", extern "C" fn(*const Desc) -> u32)(&desc);
        assert!(id != 0, "no made-up gamepad");
        let pad = sdl!(c"SDL_OpenGamepad", extern "C" fn(u32) -> *mut c_void)(id);
        let stick = sdl!(c"SDL_GetGamepadJoystick", extern "C" fn(*mut c_void) -> *mut c_void)(pad);
        let press = sdl!(c"SDL_SetJoystickVirtualButton", extern "C" fn(*mut c_void, i32, bool) -> bool);
        let update = sdl!(c"SDL_UpdateGamepads", extern "C" fn());
        // As the runner asks: the export's own address.
        let read = sdl!(c"SDL_GetGamepadButton", extern "C" fn(*mut c_void, i32) -> bool);
        let push = sdl!(c"SDL_SetJoystickVirtualAxis", extern "C" fn(*mut c_void, i32, i16) -> bool);
        let axis = sdl!(c"SDL_GetGamepadAxis", extern "C" fn(*mut c_void, i32) -> i16);
        // The left stick, and the right one, pushed right and down (or up).
        let sticks = |y: i16| {
            [(0, 7000), (1, 8000), (2, 9000), (3, y)].iter().for_each(|(number, value)| assert!(push(stick, *number, *value)));
            update();
            [0, 1, 2, 3].map(|number| axis(pad, number))
        };
        let down = |pressed: &[i32]| -> Vec<i32> {
            (0..15).for_each(|button| assert!(press(stick, button, pressed.contains(&button))));
            update();
            (0..15).filter(|button| read(pad, *button)).collect()
        };
        assert_eq!(down(&[0, 12, 10]), [0, 10, 12], "as SDL has it, before anything is put in");

        let ways = hold::install();
        println!("{ways:?}");
        assert!(ways.sdl && ways.keys);
        assert_eq!(down(&[0, 12, 10]), [0, 10, 12], "put in, and nothing asked for");
        let panel = Told { hidden: UP | DOWN | RIGHT | A | B, menu: true, stick: Stick::Hidden };
        hold::ask(panel, true);
        assert_eq!(down(&[]), [13], "in the panel with no thumb on the pad: Left is held");
        assert_eq!(down(&[0, 1, 11, 12, 14]), [13], "the panel's own presses are not seen");
        assert_eq!(down(&[13, 2, 3, 9, 10]), [2, 3, 9, 10, 13], "the other buttons are");
        assert_eq!(GetAsyncKeyState(0x25), 0, "on a pad the keyboard is left alone");
        assert_eq!(sticks(20000), [7000, 8000, 0, 0], "the right stick is the panel's, the left one the game's");
        hold::ask(panel, false);
        assert_eq!((GetAsyncKeyState(0x25), down(&[])), (i16::MIN, vec![]), "on a keyboard the arrow is held, not the pad's");
        hold::ask(Told { hidden: DOWN, menu: false, stick: Stick::NoDown }, true);
        assert_eq!((sticks(20000), sticks(-20000)), ([7000, 8000, 9000, 0], [7000, 8000, 9000, -20000]), "only its push down is the panel's");
        assert_eq!(down(&[13, 12, 0]), [0, 13], "looked at from outside");
        hold::ask(panel, true);
        std::thread::sleep(Duration::from_millis(260));
        assert_eq!(down(&[0, 12]), [0, 12], "no longer asked for: the game has its buttons back by itself");
        hold::ask(panel, true);
        hold::uninstall();
        assert_eq!(down(&[0, 12]), [0, 12], "taken out");
        assert_eq!(sticks(20000), [7000, 8000, 9000, 20000]);
        println!("the runner's SDL tells what it is asked to: all good");
    }
}
