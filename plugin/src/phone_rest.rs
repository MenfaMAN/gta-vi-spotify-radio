//! The phone app's page while the phone is put away: after some seconds the game is given a picture of a
//! few pixels in the place of each of the page's, and what the page is painted on is let go. All of it
//! is back before the phone has come up (nothing of ours is laid on it in its first second).

use std::sync::Mutex;
use std::time::Instant;

use super::{Phone, Stage};
use crate::mem::{self, Holder};
use crate::rest::{AFTER, SETTLED};
use crate::{larp, vicehook};

struct Rest {
    /// Not yet let go once: what was made at the start is let go at the first frame.
    started: bool,
    resting: bool,
    down_since: Option<Instant>,
    open: bool,
    opened_at: Option<Instant>,
    said_open: bool,
}

static REST: Mutex<Rest> = Mutex::new(Rest { started: false, resting: false, down_since: None, open: false, opened_at: None, said_open: false });

impl Phone {
    /// Each frame, before anything else: as the phone and the app were at the frame before.
    pub(super) fn rest(&mut self) {
        let Some(glass) = &mut self.glass else {
            return;
        };
        let mut rest = REST.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let open = self.life.stage == Stage::Open;
        if open {
            glass.asks_for_covers();
        }
        if open != rest.open {
            rest.open = open;
            (rest.opened_at, rest.said_open) = (open.then(Instant::now), false);
            if !open {
                mem::hold(Holder::Phone, glass.held(), glass.layers.len());
                mem::log("the phone app closed");
            }
        }
        if open && !rest.said_open && rest.opened_at.is_some_and(|at| at.elapsed() >= SETTLED) {
            rest.said_open = true;
            mem::hold(Holder::Phone, glass.held(), glass.layers.len());
            mem::log("the phone app open for 3 s");
        }
        if self.up {
            rest.down_since = None;
            if std::mem::replace(&mut rest.resting, false) {
                glass.wake();
                mem::hold(Holder::Phone, glass.held(), glass.layers.len());
            }
            return;
        }
        let since = *rest.down_since.get_or_insert_with(Instant::now);
        if mem::cuts() && !rest.resting && (!rest.started || since.elapsed() >= AFTER) {
            rest.resting = true;
            let first = !std::mem::replace(&mut rest.started, true);
            glass.rest();
            let laid: usize = glass.layers.iter().map(|layer| larp::rest_picture(layer.name)).sum();
            // The page as the phone's own screen shows it: the home screen has its own picture back by now.
            let own: usize = if self.inside.is_none() { crate::inside::NAMES.iter().map(|name| larp::rest_picture(name)).sum() } else { 0 };
            let small = laid + own;
            self.pictures = [None; 3];
            mem::hold(Holder::Phone, glass.held(), 0);
            if !first {
                vicehook::log(&format!("Spotify: phone: put away for {} s: the app's page is let go, and the game has small pictures in the place of {small} of its", AFTER.as_secs()));
                mem::log("the phone let go");
            }
        }
    }
}
