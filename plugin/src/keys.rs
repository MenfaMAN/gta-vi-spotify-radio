//! Keys and pad buttons as ViceHook reports them. From ViceRadio's keys.rs, with letters and punctuation named.

use std::ffi::c_void;
use std::sync::Mutex;
use std::time::{Duration, Instant};

#[derive(Default)]
pub struct Keyboard {
    /// Presses of this frame, held arrows repeating.
    pressed: Vec<u32>,
    /// Presses of this frame without the repeats.
    fresh: Vec<u32>,
    down: Vec<u32>,
    held: Option<(u32, Instant)>,
    /// The last press came from a pad.
    pad: bool,
    /// The pad's buttons that are down, as we know them from its key events and from reading it.
    pad_bits: u16,
    /// Which way the right stick is pushed.
    stick: Option<u32>,
    /// What was already written to the log about the pad, so that it is written once.
    pad_said: PadSaid,
    /// A press Windows showed and the loader not yet, and what Windows showed the frame before.
    lag: Option<(u16, Instant)>,
    lag_before: u16,
    /// The game's radio menu is open, as `menu::Menu` tells it.
    menu: bool,
    /// Another window is in front: the keyboard is not the game's, the pad still is.
    away: bool,
}

#[derive(Default, Clone, Copy, PartialEq)]
struct PadSaid {
    seen: Option<(bool, bool)>,
    by_event: bool,
    by_reading: bool,
    lags: u8,
}

pub const ENTER: u32 = 0x0D;
pub const SHIFT: u32 = 0x10;
pub const CONTROL: u32 = 0x11;
pub const ALT: u32 = 0x12;
pub const ESCAPE: u32 = 0x1B;
pub const SPACE: u32 = 0x20;
pub const PAGE_UP: u32 = 0x21;
pub const PAGE_DOWN: u32 = 0x22;
pub const HOME: u32 = 0x24;
pub const LEFT: u32 = 0x25;
pub const UP: u32 = 0x26;
pub const RIGHT: u32 = 0x27;
pub const DOWN: u32 = 0x28;
pub const PAD_X: u32 = 0xC5;
pub const PAD_Y: u32 = 0xC6;
pub const PAD_RB: u32 = 0xC7;
pub const PAD_LB: u32 = 0xC8;
pub const PAD_LT: u32 = 0xC9;
pub const PAD_RT: u32 = 0xCA;
/// The right stick pushed up, down, right and left, as Windows names them.
pub const STICK_UP: u32 = 0xD7;
pub const STICK_DOWN: u32 = 0xD8;
pub const STICK_RIGHT: u32 = 0xD9;
pub const STICK_LEFT: u32 = 0xDA;
pub const STICK: [u32; 4] = [STICK_UP, STICK_DOWN, STICK_RIGHT, STICK_LEFT];
/// How far of 32767 the stick is pushed to count, and how far it comes back to count as let go.
const STICK_OUT: i32 = 18_000;
const STICK_BACK: i32 = 11_000;
const PAD_FIRST: u32 = 0xC3;
const PAD_LAST: u32 = 0xDA;

const NAMES: [(&str, u32); 35] = [
    ("LeftBracket", 0xDB),
    ("RightBracket", 0xDD),
    ("PageUp", PAGE_UP),
    ("PageDown", PAGE_DOWN),
    ("Home", HOME),
    ("End", 0x23),
    ("Insert", 0x2D),
    ("Delete", 0x2E),
    ("Pause", 0x13),
    ("Space", SPACE),
    ("Enter", ENTER),
    ("Left", LEFT),
    ("Up", UP),
    ("Right", RIGHT),
    ("Down", DOWN),
    ("Comma", 0xBC),
    ("Period", 0xBE),
    ("Minus", 0xBD),
    ("Equals", 0xBB),
    ("Semicolon", 0xBA),
    ("Slash", 0xBF),
    ("Backslash", 0xDC),
    ("Quote", 0xDE),
    ("F1", 0x70),
    ("F2", 0x71),
    ("F3", 0x72),
    ("F4", 0x73),
    ("F5", 0x74),
    ("F6", 0x75),
    ("F7", 0x76),
    ("F8", 0x77),
    ("F9", 0x78),
    ("F10", 0x79),
    ("F11", 0x7A),
    ("F12", 0x7B),
];
/// The pad's buttons as XInput's bits (LT and RT as 0x0400 and 0x0800) and as the keys ViceHook names them.
const PAD_BITS: [(u16, u32); 14] = [
    (0x0001, 0xCB),
    (0x0002, 0xCC),
    (0x0004, 0xCD),
    (0x0008, 0xCE),
    (0x0010, 0xCF),
    (0x0020, 0xD0),
    (0x0100, PAD_LB),
    (0x0200, PAD_RB),
    (0x0400, PAD_LT),
    (0x0800, PAD_RT),
    (0x1000, 0xC3),
    (0x2000, 0xC4),
    (0x4000, PAD_X),
    (0x8000, PAD_Y),
];
/// How far a trigger is pulled (of 255) to count as pressed, and how far it is let go to count as released:
/// well apart, so that a finger resting on it or a slow pull is one press and not several.
const TRIGGER_DOWN: u8 = 150;
const TRIGGER_UP: u8 = 60;
const LAGS_SAID: u8 = 5;
const LAG_LONGEST: Duration = Duration::from_secs(2);
const PAD: [(u32, u32); 6] = [(0xCB, UP), (0xCC, DOWN), (0xCD, LEFT), (0xCE, RIGHT), (0xC3, ENTER), (0xC4, ESCAPE)];
const SIDES: [(u32, u32); 6] = [(0xA0, SHIFT), (0xA1, SHIFT), (0xA2, CONTROL), (0xA3, CONTROL), (0xA4, ALT), (0xA5, ALT)];
const REPEATED: [u32; 2] = [UP, DOWN];
const REPEAT_AFTER: Duration = Duration::from_millis(400);
const REPEAT_EVERY: Duration = Duration::from_millis(60);
const EVENTS_MAX: usize = 64;

static EVENTS: Mutex<Vec<(u32, bool)>> = Mutex::new(Vec::new());

pub extern "C" fn on_key(key: u32, _repeats: u16, _scan: u8, _extended: i32, _alt: i32, was_down: i32, up_now: i32) {
    if up_now == 0 && was_down != 0 {
        return;
    }
    let mut events = EVENTS.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if events.len() < EVENTS_MAX {
        events.push((key, up_now == 0));
    }
}

impl Keyboard {
    pub fn update(&mut self) {
        let events = std::mem::take(&mut *EVENTS.lock().unwrap_or_else(|poisoned| poisoned.into_inner()));
        // With another window in front the keyboard is that window's. The pad is still the game's (the runner
        // reads it all the same), so it is still read here: a listener who had typed somewhere else found the
        // radio menu opening and the panel not coming with it.
        let away = !game_in_front();
        if away && !self.away {
            // Every key counts as let go; what is down on the pad is read anew below.
            *self = Keyboard { pad_said: self.pad_said, menu: self.menu, ..Keyboard::default() };
        }
        self.away = away;
        let events: Vec<(u32, bool)> = if away { Vec::new() } else { events.into_iter().map(|(key, down)| (stand_in(key), down)).collect() };
        let (held_lt, held_rt) = (self.pad_bits & 0x0400 != 0, self.pad_bits & 0x0800 != 0);
        let bits = |(buttons, lt, rt): (u16, u8, u8)| (buttons & 0xF3FF) | if pulled(lt, held_lt) { 0x0400 } else { 0 } | if pulled(rt, held_rt) { 0x0800 } else { 0 };
        let loader = crate::vicehook::pad_state();
        let by_loader = loader.as_ref().map(|pad| bits((pad.buttons, pad.left_trigger, pad.right_trigger)));
        let windows = xinput::read();
        let by_windows = windows.map(|(buttons, lt, rt, _)| bits((buttons, lt, rt)));
        let stick = windows.map(|(.., sticks)| sticks).or(loader.map(|pad| pad.sticks)).map(|[_, _, x, y]| (x, y));
        // One of them only: the two do not show a press at the same moment, and taken together a short
        // press counted twice.
        let level = by_windows.or(by_loader);
        if away && level.is_none() {
            *self = Keyboard { pad_said: self.pad_said, away: true, ..Keyboard::default() };
            return;
        }
        let seen = Some((by_loader.is_some(), by_windows.is_some()));
        if self.pad_said.seen != seen {
            self.pad_said.seen = seen;
            crate::vicehook::log(match (by_loader.is_some(), by_windows.is_some()) {
                (true, true) => "pad: the loader and Windows both see a pad: reading it from Windows",
                (true, false) => "pad: the loader sees a pad, Windows' XInput does not: reading it through the loader",
                (false, true) => "pad: the loader sees no pad, Windows does: reading it from Windows",
                (false, false) => "pad: neither the loader nor Windows sees a pad: only the loader's key events remain",
            });
        }
        self.note_lag(by_windows, by_loader, Instant::now());
        let before = self.pad_said;
        let mut events = self.with_pad(&events, level);
        if let Some(at) = stick {
            self.with_stick(&mut events, at);
        }
        if self.pad_said.by_event && !before.by_event {
            crate::vicehook::log("pad: a press arrived as a key event from the loader");
        }
        if self.pad_said.by_reading && !before.by_reading {
            crate::vicehook::log("pad: a press was read from the pad itself");
        }
        self.apply(&events, Instant::now());
    }

    /// Writes to the log, a few times, how long after Windows the loader shows the same press: what made
    /// presses count twice when both were listened to.
    fn note_lag(&mut self, windows: Option<u16>, loader: Option<u16>, now: Instant) {
        let (Some(windows), Some(loader)) = (windows, loader) else {
            return;
        };
        if self.pad_said.lags >= LAGS_SAID {
            return;
        }
        match self.lag {
            None => {
                let pressed = windows & !self.lag_before;
                if pressed != 0 && loader & pressed == 0 {
                    self.lag = Some((pressed & pressed.wrapping_neg(), now));
                }
            }
            Some((bit, at)) if loader & bit != 0 => {
                crate::vicehook::log(&format!("pad: the loader showed a press {} ms after Windows did", now.duration_since(at).as_millis()));
                self.pad_said.lags += 1;
                self.lag = None;
            }
            Some((_, at)) if now.duration_since(at) > LAG_LONGEST => {
                crate::vicehook::log("pad: the loader did not show a press that Windows showed");
                self.pad_said.lags += 1;
                self.lag = None;
            }
            Some(_) => {}
        }
        self.lag_before = windows;
    }

    /// The frame's key events, and the pad's presses and releases. With the pad read (`level`: its buttons
    /// down right now) they come from that alone and the loader's key events for the pad are left out;
    /// without, the loader's key events are all there is.
    fn with_pad(&mut self, events: &[(u32, bool)], level: Option<u16>) -> Vec<(u32, bool)> {
        let mut all = Vec::with_capacity(events.len() + 2);
        for (raw, down) in events {
            if let Some((bit, _)) = PAD_BITS.iter().find(|(_, key)| key == raw) {
                if level.is_some() || (self.pad_bits & bit != 0) == *down {
                    continue;
                }
                self.pad_bits ^= bit;
                self.pad_said.by_event |= *down;
            }
            all.push((*raw, *down));
        }
        if let Some(level) = level {
            for (bit, key) in PAD_BITS {
                let down = level & bit != 0;
                if (self.pad_bits & bit != 0) != down {
                    self.pad_bits ^= bit;
                    self.pad_said.by_reading |= down;
                    all.push((key, down));
                }
            }
        }
        all
    }

    /// The right stick's pushes, read from where it stands; the loader's own key events for it are left out.
    fn with_stick(&mut self, events: &mut Vec<(u32, bool)>, at: (i16, i16)) {
        if !STICK_KEYS.load(std::sync::atomic::Ordering::Relaxed) {
            events.retain(|(key, _)| !STICK.contains(key));
        }
        let way = pushed(at, self.stick);
        if way != self.stick {
            events.extend(self.stick.map(|before| (before, false)));
            events.extend(way.map(|way| (way, true)));
            self.stick = way;
        }
    }

    /// Every press of this frame, those of a key kept down among them.
    #[allow(dead_code)]
    pub fn pressed(&self) -> &[u32] {
        &self.pressed
    }

    pub fn fresh(&self) -> &[u32] {
        &self.fresh
    }

    pub fn pad(&self) -> bool {
        self.pad
    }

    /// The pad is read from Windows itself, past whatever the runner is told.
    pub fn pad_from_windows(&self) -> bool {
        self.pad_said.seen.is_some_and(|(_, windows)| windows)
    }

    /// The game's radio menu is open: its button is held where the game takes it for the radio.
    pub fn menu(&self) -> bool {
        self.menu
    }

    pub fn set_menu(&mut self, open: bool) {
        self.menu = open;
    }

    pub fn is_down(&self, key: u32) -> bool {
        self.down.contains(&key)
    }

    fn apply(&mut self, events: &[(u32, bool)], now: Instant) {
        self.pressed.clear();
        self.fresh.clear();
        for (raw, down) in events {
            let (raw, key) = (*raw, plain(*raw));
            self.down.retain(|held| *held != key);
            if !down {
                self.held = self.held.filter(|(held, _)| *held != key);
                continue;
            }
            self.pad = (PAD_FIRST..=PAD_LAST).contains(&raw);
            self.down.push(key);
            self.pressed.push(key);
            self.fresh.push(key);
            self.held = REPEATED.contains(&key).then_some((key, now + REPEAT_AFTER));
        }
        if let Some((key, at)) = self.held
            && now >= at
        {
            self.pressed.push(key);
            self.held = Some((key, now + REPEAT_EVERY));
        }
    }
}

/// The key a name in the settings file stands for: a letter, a digit, or one of NAMES.
pub fn code(name: &str) -> Option<u32> {
    let name = name.replace([' ', '_', '-'], "");
    if let [letter] = name.as_bytes()
        && letter.is_ascii_alphanumeric()
    {
        return Some(u32::from(letter.to_ascii_uppercase()));
    }
    NAMES.iter().find(|(known, _)| known.eq_ignore_ascii_case(&name)).map(|(_, code)| *code)
}

pub fn name(code: u32) -> String {
    match NAMES.iter().find(|(_, known)| *known == code) {
        Some((name, _)) => (*name).to_string(),
        None => char::from_u32(code).filter(char::is_ascii_alphanumeric).map_or(format!("key {code:#x}"), String::from),
    }
}

/// How a key is written on a hint line: its name, or its sign for punctuation.
pub fn label(code: u32) -> String {
    match code {
        0xBC => ",".into(),
        0xBE => ".".into(),
        0xBD => "-".into(),
        0xBB => "=".into(),
        0xDB => "[".into(),
        0xDD => "]".into(),
        PAGE_UP => "PgUp".into(),
        PAGE_DOWN => "PgDn".into(),
        code => name(code),
    }
}

/// Whether a trigger at `value` (of 255) is down, given whether it was.
fn pulled(value: u8, was_down: bool) -> bool {
    value > if was_down { TRIGGER_UP } else { TRIGGER_DOWN }
}

/// Debug: U, O, J and L stand in for the right stick pushed up, down, left and right.
pub static STICK_KEYS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn stand_in(key: u32) -> u32 {
    const STANDS_IN: [(u32, u32); 4] = [(0x55, STICK_UP), (0x4F, STICK_DOWN), (0x4A, STICK_LEFT), (0x4C, STICK_RIGHT)];
    if !STICK_KEYS.load(std::sync::atomic::Ordering::Relaxed) {
        return key;
    }
    STANDS_IN.iter().find(|(stands, _)| *stands == key).map_or(key, |(_, stick)| *stick)
}

/// Which way a stick at `at` (right and up are more) is pushed, given which way it was: one way at a time, the
/// one it is pushed furthest, so that a thumb a little off the straight is no second press.
fn pushed((x, y): (i16, i16), before: Option<u32>) -> Option<u32> {
    let (x, y) = (i32::from(x), i32::from(y));
    let far = |way: u32| match way {
        STICK_UP => y,
        STICK_DOWN => -y,
        STICK_RIGHT => x,
        _ => -x,
    };
    let most = STICK.into_iter().max_by_key(|way| far(*way))?;
    match before {
        // Held on while it is not well back and no other way is clearly meant.
        Some(way) if far(way) > STICK_BACK && (most == way || far(most) < STICK_OUT || far(most) < far(way) * 3 / 2) => Some(way),
        _ => (far(most) >= STICK_OUT).then_some(most),
    }
}

/// How wide the game's picture is for its height (16 / 9 when it cannot be told).
pub fn game_shape() -> f32 {
    let mut area = [0i32; 4];
    let window = unsafe { GetForegroundWindow() };
    if !game_in_front() || unsafe { GetClientRect(window, &mut area) } == 0 || area[3] <= 0 {
        return 16.0 / 9.0;
    }
    area[2] as f32 / area[3] as f32
}

fn game_in_front() -> bool {
    let mut process = 0;
    unsafe { GetWindowThreadProcessId(GetForegroundWindow(), &mut process) };
    process == std::process::id()
}

fn plain(key: u32) -> u32 {
    PAD.iter().chain(&SIDES).find(|(other, _)| *other == key).map_or(key, |(_, key)| *key)
}

/// The pad as Windows itself gives it, for when the loader sees none.
mod xinput {
    use std::ffi::c_void;
    use std::sync::OnceLock;
    use std::sync::atomic::{AtomicU32, Ordering};

    #[repr(C)]
    #[derive(Default)]
    struct State {
        packet: u32,
        buttons: u16,
        left_trigger: u8,
        right_trigger: u8,
        sticks: [i16; 4],
    }

    type GetState = unsafe extern "system" fn(u32, *mut State) -> u32;

    const SLOTS: u32 = 4;
    /// A slot without a pad is slow to ask: the others are asked again only now and then.
    const LOOK_AGAIN_EVERY: u32 = 120;

    static GET: OnceLock<Option<GetState>> = OnceLock::new();
    static SLOT: AtomicU32 = AtomicU32::new(u32::MAX);
    static CALLS: AtomicU32 = AtomicU32::new(0);

    /// The buttons down on the first pad Windows has, how far its triggers are pulled (of 255), its sticks; None
    /// without a pad.
    #[allow(clippy::type_complexity)]
    pub fn read() -> Option<(u16, u8, u8, [i16; 4])> {
        let get = (*GET.get_or_init(|| unsafe {
            let name: Vec<u16> = "C:\\Windows\\System32\\XInput1_4.dll\0".encode_utf16().collect();
            let module = LoadLibraryW(name.as_ptr());
            if module.is_null() {
                return None;
            }
            let get = GetProcAddress(module, c"XInputGetState".as_ptr());
            (!get.is_null()).then(|| std::mem::transmute::<*mut c_void, GetState>(get))
        }))?;
        let ask = |slot: u32| {
            let mut state = State::default();
            (unsafe { get(slot, &mut state) } == 0).then_some((state.buttons, state.left_trigger, state.right_trigger, state.sticks))
        };
        let known = SLOT.load(Ordering::Relaxed);
        if known < SLOTS
            && let Some(buttons) = ask(known)
        {
            return Some(buttons);
        }
        if CALLS.fetch_add(1, Ordering::Relaxed) % LOOK_AGAIN_EVERY != 0 {
            return None;
        }
        let found = (0..SLOTS).find_map(|slot| ask(slot).map(|buttons| (slot, buttons)));
        SLOT.store(found.map_or(u32::MAX, |(slot, _)| slot), Ordering::Relaxed);
        found.map(|(_, buttons)| buttons)
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn LoadLibraryW(name: *const u16) -> *mut c_void;
        fn GetProcAddress(module: *mut c_void, name: *const std::ffi::c_char) -> *mut c_void;
    }
}

#[link(name = "user32")]
unsafe extern "system" {
    fn GetForegroundWindow() -> *mut c_void;
    fn GetWindowThreadProcessId(window: *mut c_void, process: *mut u32) -> u32;
    fn GetClientRect(window: *mut c_void, area: *mut [i32; 4]) -> i32;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pad_button_counts_once_however_many_tell_of_it() {
        let mut keyboard = Keyboard::default();
        // The pad is read: its presses come from that, and the loader's key events for it are left out,
        // even when they come after the button was let go again.
        assert_eq!(keyboard.with_pad(&[], Some(0x4000)), [(PAD_X, true)]);
        assert_eq!(keyboard.with_pad(&[(PAD_X, true)], Some(0x4000)), []);
        assert_eq!(keyboard.with_pad(&[], Some(0x4400)), [(PAD_LT, true)]);
        assert_eq!(keyboard.with_pad(&[], Some(0)), [(PAD_LT, false), (PAD_X, false)]);
        assert_eq!(keyboard.with_pad(&[(PAD_X, true), (PAD_LT, true)], Some(0)), []);
        assert_eq!(keyboard.with_pad(&[(PAD_X, false), (PAD_LT, false), (LEFT, true)], Some(0)), [(LEFT, true)]);
        assert!(keyboard.pad_said.by_reading && !keyboard.pad_said.by_event);
        // No pad to read: the loader's key events alone, each once.
        assert_eq!(keyboard.with_pad(&[(PAD_RT, true), (LEFT, false)], None), [(PAD_RT, true), (LEFT, false)]);
        assert_eq!(keyboard.with_pad(&[(PAD_RT, true)], None), []);
        assert_eq!(keyboard.with_pad(&[(PAD_RT, false)], None), [(PAD_RT, false)]);
        assert!(keyboard.pad_said.by_event);
    }

    #[test]
    fn the_right_stick_is_one_press_a_push_and_a_thumb_off_the_straight_is_no_second() {
        assert_eq!(pushed((0, 0), None), None);
        assert_eq!(pushed((3000, -14000), None), None, "a stick touched is not pushed");
        assert_eq!(pushed((9000, -20000), None), Some(STICK_DOWN));
        assert_eq!(pushed((16000, -15000), Some(STICK_DOWN)), Some(STICK_DOWN), "on its way back, askew");
        assert_eq!(pushed((2000, -9000), Some(STICK_DOWN)), None);
        assert_eq!(pushed((32000, -12000), Some(STICK_DOWN)), Some(STICK_RIGHT), "rolled round to the right");
        let (mut keyboard, mut events) = (Keyboard::default(), vec![(STICK_DOWN, true), (ENTER, true)]);
        keyboard.with_stick(&mut events, (0, 32767));
        assert_eq!(events, [(ENTER, true), (STICK_UP, true)], "the loader's word for the stick is not counted too");
        let mut events = Vec::new();
        keyboard.with_stick(&mut events, (0, 32000));
        assert!(events.is_empty());
        keyboard.with_stick(&mut events, (-32000, 0));
        assert_eq!(events, [(STICK_UP, false), (STICK_LEFT, true)]);
    }

    #[test]
    fn a_trigger_is_one_press_from_a_firm_pull_until_it_is_well_let_go() {
        assert!(!pulled(100, false) && pulled(151, false));
        // Wavering around where it went down does not let it go, nor press it again.
        assert!(pulled(120, true) && pulled(61, true) && !pulled(60, true));
        assert!(!pulled(120, false));
    }

    #[test]
    fn how_far_the_loader_runs_behind_windows_is_noted_a_few_times() {
        let (mut keyboard, start) = (Keyboard::default(), Instant::now());
        let later = |ms: u64| start + Duration::from_millis(ms);
        keyboard.note_lag(Some(0), Some(0), start);
        keyboard.note_lag(Some(0x4000), Some(0), later(33));
        assert_eq!(keyboard.lag.map(|(bit, _)| bit), Some(0x4000));
        keyboard.note_lag(Some(0), Some(0), later(100));
        keyboard.note_lag(Some(0), Some(0x4000), later(233));
        assert_eq!((keyboard.lag, keyboard.pad_said.lags), (None, 1));
        // Shown by both at once: nothing to note.
        keyboard.note_lag(Some(0x0800), Some(0x0800), later(400));
        assert_eq!((keyboard.lag, keyboard.pad_said.lags), (None, 1));
    }

    #[test]
    fn a_held_arrow_repeats_after_a_moment_and_the_pad_moves_too() {
        let start = Instant::now();
        let mut keyboard = Keyboard::default();
        keyboard.apply(&[(0xCC, true)], start);
        assert_eq!((keyboard.pressed(), keyboard.fresh()), (&[DOWN][..], &[DOWN][..]));
        keyboard.apply(&[], start + REPEAT_EVERY);
        assert!(keyboard.pressed().is_empty());
        keyboard.apply(&[], start + REPEAT_AFTER);
        assert_eq!(keyboard.pressed(), [DOWN]);
        assert!(keyboard.fresh().is_empty() && keyboard.is_down(DOWN));
        keyboard.apply(&[(0xCC, false)], start + 2 * REPEAT_AFTER);
        assert!(keyboard.pressed().is_empty() && !keyboard.is_down(DOWN));
    }

    #[test]
    fn a_held_wheel_key_is_down_without_repeating() {
        let start = Instant::now();
        let mut keyboard = Keyboard::default();
        keyboard.apply(&[(0xCD, true)], start);
        keyboard.apply(&[], start + 2 * REPEAT_AFTER);
        assert!(keyboard.pressed().is_empty() && keyboard.is_down(LEFT));
    }

    #[test]
    fn key_names_are_read_back() {
        for (name, key) in NAMES {
            assert_eq!((code(name), self::name(key)), (Some(key), name.to_string()));
        }
        assert_eq!((code("page down"), code("p"), code("7"), code("comma")), (Some(PAGE_DOWN), Some(0x50), Some(0x37), Some(0xBC)));
        assert_eq!((name(0x50), label(0xBC), code("??")), ("P".to_string(), ",".to_string(), None));
    }
}
