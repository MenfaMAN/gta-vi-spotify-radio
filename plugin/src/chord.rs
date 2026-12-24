//! The pad while the radio menu is held open on one of our stations: LT and RT alone, X or Y tapped, and LT
//! or RT together with X or Y held. Which of the two is pressed first does not matter: on a real pad the
//! trigger often goes down a moment before the button.

use std::time::{Duration, Instant};

use crate::keys::{self, Keyboard};

/// A trigger pressed alone waits this long for X or Y before it counts as alone.
pub const TOGETHER: Duration = Duration::from_millis(220);

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Asked {
    /// `PAD_X` or `PAD_Y` pressed and let go without a trigger.
    Tap(u32),
    /// LT (`up` false) or RT, with the button held meanwhile if any.
    Trigger { with: Option<u32>, up: bool },
    /// `PAD_X` or `PAD_Y` kept down this long without a trigger: only where a long press was asked for
    /// (`long`). It is no tap when let go.
    Hold(u32),
    /// LT and RT pulled together, in either order, with no button held: only where that was asked for
    /// (`both`). Neither counts as a trigger alone then.
    Both,
}

#[derive(Default)]
pub struct Chord {
    /// X or Y while it is held, and whether a trigger was pressed with it.
    held: Option<(u32, bool)>,
    /// A trigger pressed with no button held, and when.
    waiting: Option<(bool, Instant)>,
    /// When the held button went down.
    held_at: Option<Instant>,
    /// How long a button is kept down to count as a long press; None: there is none, as it always was.
    pub long: Option<Duration>,
    /// The two triggers pulled together are a press of their own; else each counts alone, as it always did.
    pub both: bool,
}

impl Chord {
    pub fn clear(&mut self) {
        *self = Chord { long: self.long, both: self.both, ..Chord::default() };
    }

    /// This frame's presses of the keyboard. With `debug`, the keyboard keys VODKA binds to the buttons
    /// (Space, F, U, O) stand in for X, Y, LT, RT, to try this without a pad.
    #[allow(dead_code)]
    pub fn read(&mut self, keyboard: &Keyboard, debug: bool) -> Vec<Asked> {
        let button = |key: u32| match key {
            keys::SPACE if debug => keys::PAD_X,
            0x46 if debug => keys::PAD_Y,
            0x55 if debug => keys::PAD_LT,
            0x4F if debug => keys::PAD_RT,
            key => key,
        };
        let fresh: Vec<u32> = keyboard.fresh().iter().map(|key| button(*key)).collect();
        let down = |wanted: u32| keyboard.is_down(wanted) || (debug && [keys::SPACE, 0x46].iter().any(|key| button(*key) == wanted && keyboard.is_down(*key)));
        self.update(&fresh, down, Instant::now())
    }

    pub fn update(&mut self, fresh: &[u32], down: impl Fn(u32) -> bool, now: Instant) -> Vec<Asked> {
        let mut asked = Vec::new();
        for key in fresh {
            match *key {
                key @ (keys::PAD_X | keys::PAD_Y) => match self.waiting.take() {
                    // The trigger of a moment ago was meant with this button.
                    Some((up, _)) => {
                        asked.push(Asked::Trigger { with: Some(key), up });
                        self.held = Some((key, true));
                    }
                    None => (self.held, self.held_at) = (Some((key, false)), Some(now)),
                },
                key @ (keys::PAD_LT | keys::PAD_RT) => {
                    let up = key == keys::PAD_RT;
                    match self.waiting.take() {
                        // The other trigger of a moment ago: the two were pulled together.
                        Some((before, _)) if self.both && before != up => {
                            asked.push(Asked::Both);
                            continue;
                        }
                        Some((before, _)) => asked.push(Asked::Trigger { with: None, up: before }),
                        None => {}
                    }
                    match self.held {
                        Some((button, _)) => {
                            asked.push(Asked::Trigger { with: Some(button), up });
                            self.held = Some((button, true));
                        }
                        None => self.waiting = Some((up, now)),
                    }
                }
                _ => {}
            }
        }
        if let Some((up, _)) = self.waiting.filter(|(_, at)| now.duration_since(*at) >= TOGETHER) {
            self.waiting = None;
            asked.push(Asked::Trigger { with: None, up });
        }
        if let (Some((button, false)), Some(at), Some(long)) = (self.held, self.held_at, self.long)
            && down(button)
            && now.duration_since(at) >= long
        {
            self.held = Some((button, true));
            asked.push(Asked::Hold(button));
        }
        if let Some((button, used)) = self.held.filter(|(button, _)| !down(*button)) {
            self.held = None;
            if !used {
                asked.push(Asked::Tap(button));
            }
        }
        asked
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keys::{PAD_LT, PAD_RT, PAD_X, PAD_Y};

    const FRAME: Duration = Duration::from_millis(33);

    #[test]
    fn a_trigger_alone_counts_after_a_moment_and_a_button_alone_when_let_go() {
        let (mut chord, start) = (Chord::default(), Instant::now());
        assert_eq!(chord.update(&[PAD_RT], |_| false, start), []);
        assert_eq!(chord.update(&[], |_| false, start + FRAME), []);
        assert_eq!(chord.update(&[], |_| false, start + TOGETHER), [Asked::Trigger { with: None, up: true }]);
        assert_eq!(chord.update(&[PAD_X], |key| key == PAD_X, start + 10 * FRAME), []);
        assert_eq!(chord.update(&[], |key| key == PAD_X, start + 11 * FRAME), []);
        assert_eq!(chord.update(&[], |_| false, start + 12 * FRAME), [Asked::Tap(PAD_X)]);
    }

    #[test]
    fn a_trigger_with_a_button_held_counts_at_once_and_the_button_is_no_tap_then() {
        let (mut chord, start) = (Chord::default(), Instant::now());
        assert_eq!(chord.update(&[PAD_Y], |key| key == PAD_Y, start), []);
        assert_eq!(chord.update(&[PAD_LT], |key| key == PAD_Y, start + 5 * FRAME), [Asked::Trigger { with: Some(PAD_Y), up: false }]);
        assert_eq!(chord.update(&[PAD_LT], |key| key == PAD_Y, start + 9 * FRAME), [Asked::Trigger { with: Some(PAD_Y), up: false }]);
        assert_eq!(chord.update(&[], |_| false, start + 12 * FRAME), []);
    }

    #[test]
    fn a_trigger_that_goes_down_just_before_the_button_is_meant_with_it() {
        let (mut chord, start) = (Chord::default(), Instant::now());
        // The same frame, the trigger reported first, as the loader reports them.
        assert_eq!(chord.update(&[PAD_RT, PAD_X], |key| key == PAD_X, start), [Asked::Trigger { with: Some(PAD_X), up: true }]);
        assert_eq!(chord.update(&[], |_| false, start + 3 * FRAME), []);
        // A few frames apart.
        assert_eq!(chord.update(&[PAD_LT], |_| false, start + 20 * FRAME), []);
        assert_eq!(chord.update(&[PAD_Y], |key| key == PAD_Y, start + 23 * FRAME), [Asked::Trigger { with: Some(PAD_Y), up: false }]);
        assert_eq!(chord.update(&[], |_| false, start + 40 * FRAME), []);
    }

    #[test]
    fn a_button_kept_down_is_a_long_press_where_one_was_asked_for_and_a_tap_where_not() {
        let (long, start) = (Duration::from_millis(600), Instant::now());
        let mut chord = Chord { long: Some(long), ..Chord::default() };
        assert_eq!(chord.update(&[PAD_X], |key| key == PAD_X, start), []);
        assert_eq!(chord.update(&[], |key| key == PAD_X, start + long - FRAME), []);
        assert_eq!(chord.update(&[], |key| key == PAD_X, start + long), [Asked::Hold(PAD_X)]);
        // Once only, and letting go is no tap; a trigger while it is still down goes with it as ever.
        assert_eq!(chord.update(&[], |key| key == PAD_X, start + 2 * long), []);
        assert_eq!(chord.update(&[PAD_RT], |key| key == PAD_X, start + 3 * long), [Asked::Trigger { with: Some(PAD_X), up: true }]);
        assert_eq!(chord.update(&[], |_| false, start + 4 * long), []);
        // Let go before that long: a tap. With a trigger meanwhile: neither.
        assert_eq!(chord.update(&[PAD_X], |key| key == PAD_X, start + 5 * long), []);
        assert_eq!(chord.update(&[], |_| false, start + 5 * long + 3 * FRAME), [Asked::Tap(PAD_X)]);
        assert_eq!(chord.update(&[PAD_X], |key| key == PAD_X, start + 6 * long), []);
        assert_eq!(chord.update(&[PAD_LT], |key| key == PAD_X, start + 6 * long + FRAME), [Asked::Trigger { with: Some(PAD_X), up: false }]);
        assert_eq!(chord.update(&[], |key| key == PAD_X, start + 8 * long), []);
        // Cleared (the menu was let go of), it still knows that long presses are wanted.
        chord.clear();
        assert_eq!(chord.long, Some(long));
        // Where none was asked for, a button kept down is a tap when let go, as it always was.
        let mut plain = Chord::default();
        assert_eq!(plain.update(&[PAD_Y], |key| key == PAD_Y, start), []);
        assert_eq!(plain.update(&[], |key| key == PAD_Y, start + 3 * long), []);
        assert_eq!(plain.update(&[], |_| false, start + 4 * long), [Asked::Tap(PAD_Y)]);
    }

    #[test]
    fn both_triggers_together_are_a_press_of_their_own_where_asked_for_whichever_lands_first() {
        let (mut chord, start) = (Chord { both: true, ..Chord::default() }, Instant::now());
        // In the same frame, and a few frames apart, either one first.
        assert_eq!(chord.update(&[PAD_LT, PAD_RT], |_| false, start), [Asked::Both]);
        assert_eq!(chord.update(&[], |_| false, start + TOGETHER), []);
        assert_eq!(chord.update(&[PAD_RT], |_| false, start + 20 * FRAME), []);
        assert_eq!(chord.update(&[PAD_LT], |_| false, start + 23 * FRAME), [Asked::Both]);
        assert_eq!(chord.update(&[], |_| false, start + 40 * FRAME), []);
        // The same trigger twice is two steps, and one long after the other is each alone.
        assert_eq!(chord.update(&[PAD_RT], |_| false, start + 50 * FRAME), []);
        assert_eq!(chord.update(&[PAD_RT], |_| false, start + 52 * FRAME), [Asked::Trigger { with: None, up: true }]);
        assert_eq!(chord.update(&[], |_| false, start + 52 * FRAME + TOGETHER), [Asked::Trigger { with: None, up: true }]);
        assert_eq!(chord.update(&[PAD_LT], |_| false, start + 80 * FRAME), []);
        assert_eq!(chord.update(&[], |_| false, start + 80 * FRAME + TOGETHER), [Asked::Trigger { with: None, up: false }]);
        assert_eq!(chord.update(&[PAD_RT], |_| false, start + 100 * FRAME), []);
        assert_eq!(chord.update(&[], |_| false, start + 100 * FRAME + TOGETHER), [Asked::Trigger { with: None, up: true }]);
        // With a button held the triggers go with the button, as ever.
        assert_eq!(chord.update(&[PAD_X], |key| key == PAD_X, start + 120 * FRAME), []);
        assert_eq!(chord.update(&[PAD_LT, PAD_RT], |key| key == PAD_X, start + 121 * FRAME), [Asked::Trigger { with: Some(PAD_X), up: false }, Asked::Trigger { with: Some(PAD_X), up: true }]);
        assert_eq!(chord.update(&[], |_| false, start + 125 * FRAME), []);
        // Cleared, it still knows; and where it was not asked for the two are a step each.
        chord.clear();
        assert!(chord.both);
        let mut plain = Chord::default();
        assert_eq!(plain.update(&[PAD_LT, PAD_RT], |_| false, start), [Asked::Trigger { with: None, up: false }]);
        assert_eq!(plain.update(&[], |_| false, start + TOGETHER), [Asked::Trigger { with: None, up: true }]);
    }

    #[test]
    fn triggers_pressed_quickly_one_after_the_other_all_count() {
        let (mut chord, start) = (Chord::default(), Instant::now());
        assert_eq!(chord.update(&[PAD_RT], |_| false, start), []);
        assert_eq!(chord.update(&[PAD_RT], |_| false, start + 3 * FRAME), [Asked::Trigger { with: None, up: true }]);
        assert_eq!(chord.update(&[], |_| false, start + 3 * FRAME + TOGETHER), [Asked::Trigger { with: None, up: true }]);
    }
}
