//! The phone's buttons kept from the game between the loader's ticks.
//!
//! ViceHook drops every hold on a key at the start of each of its ticks, and the plugin's script can only
//! ask for it again when its own turn in that tick has come, a moment later. The runner reads the keyboard
//! on a thread of its own: a read that falls into that gap gives the game the key, and so a press of Back
//! that left the app also put the phone away now and then. While the script wants the hold, a thread
//! here asks for it again and again: every millisecond, and without a pause while one of the buttons is
//! down. It ends by itself a moment after the script stops asking.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use crate::{plugin, vicehook};

/// The script asked this long ago at most, or the hold is no longer wanted (a game that stands still
/// must get its keyboard back).
const STALE: Duration = Duration::from_millis(200);
const PAUSE: Duration = Duration::from_millis(1);

static RUNNING: AtomicBool = AtomicBool::new(false);
static WHOLE: AtomicBool = AtomicBool::new(false);
static WANTED: Mutex<Option<(&'static [u32], Instant)>> = Mutex::new(None);
/// For the log: how often the hold was asked for from here, and the longest time between two askings
/// (microseconds) while a button was down.
static ASKED: AtomicU64 = AtomicU64::new(0);
static WORST: AtomicU64 = AtomicU64::new(0);

/// The script wants `keys` (and with `whole` the whole keyboard) kept from the game: called in every
/// frame in which it does.
pub fn ask(keys: &'static [u32], whole: bool) {
    WHOLE.store(whole, Ordering::Relaxed);
    *WANTED.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some((keys, Instant::now()));
    if !RUNNING.swap(true, Ordering::SeqCst) {
        plugin::work(run);
    }
}

/// How often the hold was asked for from here since this was last called, and the longest time between
/// two askings while a button was down, in milliseconds.
pub fn told() -> (u64, f64) {
    (ASKED.swap(0, Ordering::Relaxed), WORST.swap(0, Ordering::Relaxed) as f64 / 1000.0)
}

fn run() {
    let mut last: Option<Instant> = None;
    loop {
        let wanted = *WANTED.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let Some((keys, _)) = wanted.filter(|(_, at)| at.elapsed() < STALE) else {
            break;
        };
        vicehook::keep_keys_from_game_now(keys, WHOLE.load(Ordering::Relaxed));
        ASKED.fetch_add(1, Ordering::Relaxed);
        if keys.iter().any(|key| is_down(*key)) {
            if let Some(before) = last {
                WORST.fetch_max(before.elapsed().as_micros() as u64, Ordering::Relaxed);
            }
            last = Some(Instant::now());
            std::thread::yield_now();
        } else {
            last = None;
            std::thread::sleep(PAUSE);
        }
    }
    RUNNING.store(false, Ordering::SeqCst);
}

/// Whether the key is down on the keyboard itself, whatever the game is told.
pub fn is_down(key: u32) -> bool {
    unsafe { GetAsyncKeyState(key as i32) as u16 & 0x8000 != 0 }
}

#[link(name = "user32")]
unsafe extern "system" {
    fn GetAsyncKeyState(key: i32) -> i16;
}
