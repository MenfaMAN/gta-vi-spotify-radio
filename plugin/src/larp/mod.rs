pub mod action;
pub mod phone;
mod block;
mod hash;
mod info;
mod memory;
mod radio;
mod sound;
pub mod sprite;
pub mod subtitle;
mod text;
mod tune;
mod vise;

use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use crate::vicehook;

type Signature = (u64, [u8; 8]);

static INFLIGHT: AtomicU32 = AtomicU32::new(0);

pub fn install(base: u64, source: Source) -> bool {
    memory::set_base(base);
    let known = radio::KNOWN.iter().chain(&sound::KNOWN).chain(&tune::KNOWN);
    if let Some((at, _)) = known.clone().find(|(at, code)| !memory::matches(memory::image(*at), code)) {
        vicehook::log(&format!("the game function at {at:#x} does not match this game build: no station"));
        return false;
    }
    sound::set_source(source);
    true
}

pub fn uninstall() {
    vise::clear_texts();
    for _ in 0..100 {
        if INFLIGHT.load(Ordering::SeqCst) == 0 {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    std::thread::sleep(Duration::from_millis(50));
}

fn called_by_game<R>(run: impl FnOnce() -> R) -> R {
    INFLIGHT.fetch_add(1, Ordering::SeqCst);
    let result = run();
    INFLIGHT.fetch_sub(1, Ordering::SeqCst);
    result
}

pub use hash::name_hash;
pub use radio::{Listing, Radio, describe};
pub use sound::Source;
pub use tune::tune_in;

/// Frames of the station's audio the game holds and has not played yet.
pub fn buffered(hash: u32) -> u32 {
    radio::station_of(hash).map_or(0, sound::buffered)
}
