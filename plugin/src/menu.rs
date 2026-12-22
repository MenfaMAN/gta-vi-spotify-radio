//! Whether the game's radio menu is open, as far as the plugin can tell.
//!
//! The menu is held open with a button (D-pad Left, the Left arrow), but that button being down does not
//! mean the menu is: in a garage, a shop or a cutscene the game gives the button another meaning or none.
//! The game's own radio actions tell the two apart: they are pressed only where the game takes the button
//! for its radio. So the menu counts as open while the button is held and, since it went down, one of
//! those actions was pressed.
//!
//! Until an action has been seen pressed once in a session the button alone decides, as it always did: a
//! game build that names its actions otherwise then loses nothing.

use std::time::Instant;

/// The actions that go with the menu's button: the next and the previous station.
pub const STATION: u8 = 0b0011;

#[derive(Default)]
pub struct Menu {
    /// An action was seen pressed while the button was held: the actions can be trusted.
    proven: bool,
    /// This hold of the button: since when, the actions seen in it, and whether the menu counted as open.
    hold: Option<Hold>,
}

struct Hold {
    since: Instant,
    seen: u8,
    open: bool,
}

impl Menu {
    /// `button`: the menu's button is down. `actions`: the game's radio actions pressed right now, one
    /// bit each (see `STATION`); only asked for while the button is down. Gives whether the menu counts as
    /// open, and when the button is let go a line for the log about that hold.
    pub fn open(&mut self, button: bool, actions: impl FnOnce() -> u8, now: Instant) -> (bool, Option<String>) {
        if !button {
            let said = self.hold.take().map(|hold| {
                format!(
                    "menu: its button was held {} ms; the game's radio actions in that time: {}; the menu counted as {}",
                    now.duration_since(hold.since).as_millis(),
                    named(hold.seen),
                    if hold.open { "open" } else { "not open" }
                )
            });
            return (false, said);
        }
        let hold = self.hold.get_or_insert(Hold { since: now, seen: 0, open: false });
        hold.seen |= actions();
        self.proven |= hold.seen & STATION != 0;
        let open = hold.seen & STATION != 0 || !self.proven;
        hold.open |= open;
        (open, None)
    }
}

fn named(actions: u8) -> String {
    let names = ["next station", "previous station", "next track", "previous track"];
    let pressed: Vec<&str> = names.iter().enumerate().filter(|(bit, _)| actions & (1 << bit) != 0).map(|(_, name)| *name).collect();
    if pressed.is_empty() { "none".into() } else { pressed.join(", ") }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn the_button_alone_opens_it_until_the_game_has_shown_its_radio_action_once() {
        let (mut menu, start) = (Menu::default(), Instant::now());
        // The game never shows an action: as before, the button decides.
        assert!(menu.open(true, || 0, start).0);
        let (open, said) = menu.open(false, || unreachable!(), start + Duration::from_millis(400));
        assert!(!open);
        assert_eq!(said.unwrap(), "menu: its button was held 400 ms; the game's radio actions in that time: none; the menu counted as open");
        assert!(menu.open(true, || 0, start).0);
        assert!(menu.open(false, || 0, start).1.is_some());
        assert!(menu.open(false, || 0, start).1.is_none());
    }

    #[test]
    fn once_the_action_was_seen_a_hold_without_it_does_not_open_the_menu() {
        let (mut menu, start) = (Menu::default(), Instant::now());
        // In the car: the action comes a frame after the button, and goes while the menu is still held.
        assert!(menu.open(true, || 0, start).0);
        assert!(menu.open(true, || 0b0010, start).0);
        assert!(menu.open(true, || 0, start).0);
        assert!(menu.open(false, || 0, start).1.unwrap().ends_with("previous station; the menu counted as open"));
        // In a garage: the button is held, the game does not take it for the radio.
        assert!(!menu.open(true, || 0, start).0);
        assert!(!menu.open(true, || 0b1100, start).0);
        assert!(menu.open(false, || 0, start).1.unwrap().ends_with("next track, previous track; the menu counted as not open"));
        // Back on the road.
        assert!(!menu.open(true, || 0, start).0);
        assert!(menu.open(true, || 0b0001, start).0);
    }
}
