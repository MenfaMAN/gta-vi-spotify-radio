use std::ffi::{CString, c_char, c_void};
use std::sync::OnceLock;

struct Api {
    script_register: unsafe extern "C" fn(*mut c_void, extern "C" fn()),
    script_unregister: unsafe extern "C" fn(*mut c_void),
    script_wait: unsafe extern "C" fn(u32),
    get_game_base: Option<unsafe extern "C" fn() -> *mut c_void>,
    log_line: unsafe extern "C" fn(*const c_char),
    show_notification: Option<unsafe extern "C" fn(*const c_char)>,
    keyboard_register: Option<unsafe extern "C" fn(KeyHandler)>,
    keyboard_unregister: Option<unsafe extern "C" fn(KeyHandler)>,
    block_game_input: Option<unsafe extern "C" fn(u32)>,
    block_game_key: Option<unsafe extern "C" fn(i32)>,
    draw_rect: Option<unsafe extern "C" fn(f32, f32, f32, f32, u32)>,
    draw_text: Option<unsafe extern "C" fn(*const c_char, f32, f32, f32, u32, i32)>,
    draw_image: Option<unsafe extern "C" fn(i32, f32, f32, f32, f32, f32)>,
    create_texture: Option<unsafe extern "C" fn(*const c_char) -> i32>,
    get_pad_state: Option<unsafe extern "C" fn(*mut PadState) -> i32>,
    native_init: Option<unsafe extern "C" fn(u64)>,
    native_push: Option<unsafe extern "C" fn(u64)>,
    native_call: Option<unsafe extern "C" fn() -> *const u64>,
}

pub type KeyHandler = extern "C" fn(u32, u16, u8, i32, i32, i32, i32);

const KEYBOARD_AND_PAD: u32 = 3;
const KEYBOARD: u32 = 1;
const PAD_NAV: u32 = 2;

static API: OnceLock<Option<Api>> = OnceLock::new();

pub fn register(module: *mut c_void, main: extern "C" fn()) -> bool {
    let Some(api) = api() else {
        return false;
    };
    unsafe { (api.script_register)(module, main) };
    true
}

pub fn unregister(module: *mut c_void) {
    let Some(api) = api() else {
        return;
    };
    unsafe { (api.script_unregister)(module) };
}

pub fn on_keys(handler: KeyHandler) -> bool {
    let Some(register) = api().and_then(|a| a.keyboard_register) else {
        return false;
    };
    unsafe { register(handler) };
    true
}

pub fn off_keys(handler: KeyHandler) {
    if let Some(unregister) = api().and_then(|a| a.keyboard_unregister) {
        unsafe { unregister(handler) };
    }
}

pub fn wait(ms: u32) {
    let Some(api) = api() else {
        return;
    };
    unsafe { (api.script_wait)(ms) };
}

pub fn game_base() -> Option<u64> {
    let base = unsafe { api()?.get_game_base?() } as u64;
    (base != 0).then_some(base)
}

pub fn notify(text: &str) {
    let (Some(show), Some(text)) = (api().and_then(|api| api.show_notification), c_text(text)) else {
        return;
    };
    unsafe { show(text.as_ptr()) };
}

pub fn can_draw() -> bool {
    api().is_some_and(|api| api.draw_rect.is_some() && api.draw_text.is_some())
}

pub fn keep_input_from_game() {
    if let Some(block) = api().and_then(|api| api.block_game_input) {
        unsafe { block(KEYBOARD_AND_PAD) };
    }
}

/// Keeps these keys, and the pad's d-pad, A and B, from the game for this frame. With a ViceHook that cannot
/// hold back single keys, the whole keyboard is held back.
pub fn keep_keys_from_game(keys: &[u32]) {
    let Some(api) = api() else {
        return;
    };
    match (api.block_game_key, api.block_game_input) {
        (Some(block_key), block) => unsafe {
            keys.iter().for_each(|key| block_key(*key as i32));
            if let Some(block) = block {
                block(PAD_NAV);
            }
        },
        (None, Some(block)) => unsafe { block(KEYBOARD_AND_PAD) },
        (None, None) => {}
    }
}

/// Keeps these keys (with `whole`, the whole keyboard) from the game until the loader's next tick. Unlike
/// `keep_keys_from_game` this leaves the pad alone and may be called from any thread: the loader keeps
/// the keys it holds back in atomics, and takes a lock of its own where it looks at its hooks.
pub fn keep_keys_from_game_now(keys: &[u32], whole: bool) {
    let Some(api) = api() else {
        return;
    };
    if let Some(block_key) = api.block_game_key {
        unsafe { keys.iter().for_each(|key| block_key(*key as i32)) };
    }
    if (whole || api.block_game_key.is_none())
        && let Some(block) = api.block_game_input
    {
        unsafe { block(KEYBOARD) };
    }
}

pub fn draw_rect(x: f32, y: f32, w: f32, h: f32, color: u32) {
    if let Some(draw) = api().and_then(|api| api.draw_rect) {
        unsafe { draw(x, y, w, h, color) };
    }
}

pub fn draw_text(text: &str, x: f32, y: f32, size: f32, color: u32, align: i32) {
    let (Some(draw), Some(text)) = (api().and_then(|api| api.draw_text), c_text(text)) else {
        return;
    };
    unsafe { draw(text.as_ptr(), x, y, size, color, align) };
}

pub fn draw_image(image: i32, x: f32, y: f32, w: f32, h: f32) {
    if let Some(draw) = api().and_then(|api| api.draw_image) {
        unsafe { draw(image, x, y, w, h, 1.0) };
    }
}

pub fn load_image(path: &str) -> Option<i32> {
    let (create, path) = (api()?.create_texture?, c_text(path)?);
    Some(unsafe { create(path.as_ptr()) }).filter(|image| *image >= 0)
}

/// The pad as ViceHook reads it: XInput's buttons, the triggers 0 to 255, the sticks.
#[repr(C)]
#[derive(Default, Clone, Copy)]
pub struct PadState {
    pub buttons: u16,
    pub left_trigger: u8,
    pub right_trigger: u8,
    pub sticks: [i16; 4],
}

/// The pad right now; None when the loader sees no pad (or cannot say). On the script thread only.
pub fn pad_state() -> Option<PadState> {
    let read = api()?.get_pad_state?;
    let mut state = PadState::default();
    (unsafe { read(&mut state) } != 0).then_some(state)
}

pub fn native(id: u64, cells: &[u64]) -> [u64; 2] {
    let Some((init, push, call)) = api().and_then(|api| Some((api.native_init?, api.native_push?, api.native_call?))) else {
        return [0; 2];
    };
    unsafe {
        init(id);
        cells.iter().for_each(|cell| push(*cell));
        let result = call();
        if result.is_null() { [0; 2] } else { [*result, *result.add(1)] }
    }
}

/// A line in the loader's log, with the time of day (UTC, as the launcher's log has it): the loader's
/// lines carry none.
pub fn log(text: &str) {
    let (Some(api), Some(text)) = (api(), c_text(&format!("spotify_radio: {} {text}", clock(std::time::SystemTime::now())))) else {
        return;
    };
    unsafe { (api.log_line)(text.as_ptr()) };
}

fn clock(at: std::time::SystemTime) -> String {
    let seconds = at.duration_since(std::time::UNIX_EPOCH).map_or(0, |since| since.as_secs()) % 86_400;
    format!("{:02}:{:02}:{:02}", seconds / 3600, seconds / 60 % 60, seconds % 60)
}

fn api() -> Option<&'static Api> {
    API.get_or_init(resolve).as_ref()
}

fn resolve() -> Option<Api> {
    let name: Vec<u16> = "ViceHook.dll\0".encode_utf16().collect();
    let module = unsafe { GetModuleHandleW(name.as_ptr()) };
    if module.is_null() {
        return None;
    }
    let find = |symbol: &str| -> Option<*mut c_void> {
        let symbol = CString::new(symbol).ok()?;
        let address = unsafe { GetProcAddress(module, symbol.as_ptr()) };
        (!address.is_null()).then_some(address)
    };
    unsafe {
        Some(Api {
            script_register: cast(find("scriptRegister")?),
            script_unregister: cast(find("scriptUnregister")?),
            script_wait: cast(find("scriptWait")?),
            get_game_base: find("getGameBase").map(|a| cast(a)),
            log_line: cast(find("logLine")?),
            show_notification: find("showNotification").map(|a| cast(a)),
            keyboard_register: find("keyboardHandlerRegister").map(|a| cast(a)),
            keyboard_unregister: find("keyboardHandlerUnregister").map(|a| cast(a)),
            block_game_input: find("blockGameInput").map(|a| cast(a)),
            block_game_key: find("blockGameKey").map(|a| cast(a)),
            draw_rect: find("drawRect").map(|a| cast(a)),
            draw_text: find("drawText").map(|a| cast(a)),
            draw_image: find("drawImage").map(|a| cast(a)),
            create_texture: find("createTexture").map(|a| cast(a)),
            get_pad_state: find("getPadState").map(|a| cast(a)),
            native_init: find("nativeInit").map(|a| cast(a)),
            native_push: find("nativePush64").map(|a| cast(a)),
            native_call: find("nativeCall").map(|a| cast(a)),
        })
    }
}

unsafe fn cast<F: Copy>(address: *mut c_void) -> F {
    unsafe { std::mem::transmute_copy(&address) }
}

fn c_text(text: &str) -> Option<CString> {
    CString::new(text.replace('\0', " ")).ok()
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetModuleHandleW(name: *const u16) -> *mut c_void;
    fn GetProcAddress(module: *mut c_void, name: *const c_char) -> *mut c_void;
}
