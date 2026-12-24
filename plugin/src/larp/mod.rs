pub mod action;
pub mod phone;
mod block;
pub mod ears;
mod hash;
mod info;
mod memory;
mod radio;
mod ride;
mod song;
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
/// At most one in this many of the game functions may have been replaced by the runner.
const MOST_REPLACED: usize = 4;

pub fn install(base: u64, source: Source) -> bool {
    memory::set_base(base);
    let known = radio::KNOWN.iter().chain(&sound::KNOWN).chain(&tune::KNOWN);
    let mut replaced = Vec::new();
    for (at, code) in known.clone() {
        match memory::start(memory::image(*at), code) {
            memory::Start::Same => {}
            memory::Start::Replaced(to) => replaced.push((*at, to)),
            memory::Start::Other(found) => {
                let found: String = found.iter().map(|byte| format!("{byte:02x}")).collect();
                vicehook::log(&format!("the game function at {at:#x} does not match this game build (it begins {found}): no station"));
                return false;
            }
        }
    }
    // A function with a routine of the runner's in its place is called as the game itself calls it.
    // Most of them replaced is no build this was written for.
    let all = known.count();
    if replaced.len() > all / MOST_REPLACED {
        vicehook::log(&format!("{} of the {all} game functions the station needs begin with a jump out of the game: not a game this was written for, no station", replaced.len()));
        return false;
    }
    for (at, to) in &replaced {
        vicehook::log(&format!("the game function at {at:#x} has a routine of the program that runs the game in its place (a jump to {}): the station calls it as the game does", memory::place(*to)));
    }
    vicehook::log(&format!("the {all} game functions the station needs are there, {} of them replaced by the program that runs the game", replaced.len()));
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
pub use radio::{Heard, Listing, Radio, describe, is_ours, on_headphones, on_the_air};
pub use ride::{Ride, ride, told as ride_told};
pub use song::{OnAir, on_air};
pub use sound::Source;
pub use tune::{carried_on, tune_headphones, tune_in, tune_vehicle};
// For `rest`: the game's pictures of ours made small while nothing of ours is drawn, and how long
// handing pictures over has taken so far.
pub use sprite::{rest as rest_picture, tidy as tidy_pictures};
pub use vise::given_micros;
// For `checker`: the game's build by the stamp in its header, the one this is written for (1.0.2.1), and whether
// VISE gives what the station takes from it.
pub use memory::build;
pub use vise::answers as vise_answers;
pub const BUILD: u32 = 0x6AF7_83D4;

/// Frames of the station's audio the game holds and has not played yet.
pub fn buffered(hash: u32) -> u32 {
    radio::station_of(hash).map_or(0, sound::buffered)
}
