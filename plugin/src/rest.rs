//! While nothing of ours is on the screen, nothing is held for the screen: some seconds after the panel
//! under the radio menu is put away, the game is given a picture of a few pixels in the place of each of
//! the panel's (there is no call to take a picture back, but one given again under its name replaces
//! it), what the panel is painted on is let go, and of the covers only those of the page as it was last
//! painted are kept. Opening the panel paints the page and hands it over again, in the frame that first
//! draws it; how long that took is written to the log at every opening.
//!
//! The same for the phone app's page is `phone::rest` (the phone knows when it is put away).

use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::covers::{self, Covers};
use crate::mem::{self, Holder};
use crate::screen::Screen;
use crate::{larp, vicehook};

/// Put away for this long, a page's pictures are let go. Long enough that the last frame that drew from
/// them is long on the screen, and that a menu let go and opened again at once finds all as it was.
pub const AFTER: Duration = Duration::from_secs(8);
/// Open for this long, the page and its covers are there: the memory is written to the log.
pub const SETTLED: Duration = Duration::from_secs(3);

#[derive(Default)]
struct Panel {
    shown: bool,
    away_since: Option<Instant>,
    resting: bool,
    tuned_once: bool,
    openings: u32,
    opened_at: Option<Instant>,
    said_open: bool,
}

static PANEL: Mutex<Panel> = Mutex::new(Panel { shown: false, away_since: None, resting: false, tuned_once: false, openings: 0, opened_at: None, said_open: false });

/// An opening of the panel being timed.
pub struct Opening {
    started: Instant,
    given: u64,
    first: bool,
    rested: bool,
}

/// Each frame, before the panel is drawn or not: `shown` says which. `pictures` are the game's pictures
/// of the panel as the caller holds them: forgotten when the game is given small ones in their place.
/// Gives the opening to time, in the frame that shows the panel after it was away.
pub fn panel<P>(shown: bool, tuned: bool, screen: Option<&mut Screen>, pictures: &mut [Option<P>], covers: &Covers) -> Option<Opening> {
    mem::tick();
    // Of the pictures that take turns behind a name, the spare ones are made small.
    if mem::cuts() {
        larp::tidy_pictures();
    }
    let mut panel = PANEL.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if tuned && !std::mem::replace(&mut panel.tuned_once, true) {
        mem::log("tuned in for the first time");
        mem::log_outside("tuned in");
    }
    let screen = screen?;
    let now = Instant::now();
    if shown {
        if !std::mem::replace(&mut panel.shown, true) {
            covers.user(covers::PANEL);
            let rested = std::mem::replace(&mut panel.resting, false);
            panel.openings += 1;
            if panel.openings == 1 {
                mem::log("before the panel is first shown");
            }
            screen.wake();
            (panel.opened_at, panel.said_open) = (Some(now), false);
            return Some(Opening { started: now, given: larp::given_micros(), first: panel.openings == 1, rested });
        }
        if !panel.said_open && panel.opened_at.is_some_and(|at| at.elapsed() >= SETTLED) {
            panel.said_open = true;
            mem::hold(Holder::Panel, screen.held(), screen.layers.len());
            mem::log("the panel open for 3 s");
        }
        return None;
    }
    if std::mem::replace(&mut panel.shown, false) {
        panel.away_since = Some(now);
        mem::hold(Holder::Panel, screen.held(), screen.layers.len());
        mem::log("the panel put away");
    }
    // Never shown yet, it holds nothing from the start.
    if mem::cuts() && !panel.resting && panel.away_since.is_none_or(|since| since.elapsed() >= AFTER) {
        panel.resting = true;
        screen.rest();
        let small: usize = screen.layers.iter().map(|layer| larp::rest_picture(layer.name)).sum();
        pictures.iter_mut().for_each(|picture| *picture = None);
        mem::hold(Holder::Panel, screen.held(), 0);
        if panel.away_since.is_some() {
            vicehook::log(&format!("Spotify: the library was away for {} s: its page is let go, and the game has small pictures in the place of {small} of its", AFTER.as_secs()));
            mem::log("the panel let go");
        }
    }
    None
}

/// After the frame's drawing: the opening that began this frame is written to the log.
pub fn opened(opening: Option<Opening>, screen: Option<&Screen>) {
    let (Some(opening), Some(screen)) = (opening, screen) else {
        return;
    };
    let whole = opening.started.elapsed().as_secs_f64() * 1000.0;
    let given = larp::given_micros().saturating_sub(opening.given) as f64 / 1000.0;
    vicehook::log(&format!("Spotify: the library opened in {whole:.1} ms: painted in {:.1} ms, given to the game in {given:.1} ms ({})", (whole - given).max(0.0), if opening.rested { "its page had been let go" } else { "its page was kept" }));
    mem::hold(Holder::Panel, screen.held(), screen.layers.len());
    mem::log(if opening.first { "the panel shown for the first time" } else { "the panel shown" });
}
