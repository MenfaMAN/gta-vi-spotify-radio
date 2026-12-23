//! Shuffle and repeat: what they are set to as Spotify itself says it, the two ways of asking for another
//! setting (the Web API for the own player, Windows' media controls for the Spotify app on this PC), and
//! the chips above what is playing that show them and let the listener flip them. A third chip opens the
//! devices. Nothing here waits on Spotify from the game's thread: `remote` asks on a thread of its own.

use serde_json::Value;
use windows::Media::Control::{GlobalSystemMediaTransportControlsSession as Session, GlobalSystemMediaTransportControlsSessionManager as Manager};
use windows::Media::MediaPlaybackAutoRepeatMode as AppRepeat;

use crate::browse::{Asked, Browser, Key};
use crate::paint::{Canvas, Color, Face, Fonts, WHITE};
use crate::remote::View;

/// The chips, from the left.
pub const SHUFFLE: usize = 0;
pub const REPEAT: usize = 1;
pub const DEVICES: usize = 2;
pub const CHIPS: usize = 3;
/// Where the row of chips is in the panel: above what is playing, level with the kinds on the right.
const CHIPS_AT: [i32; 2] = [32, 26];
const CHIP_TALL: i32 = 36;
const CHIP_WIDE: [i32; CHIPS] = [92, 116, 92];
const CHIP_GAP: i32 = 8;
const CHIP: Color = [42, 42, 42, 255];
/// A chip that cannot be flipped right now.
const DIM: Color = [118, 118, 118, 255];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Repeat {
    #[default]
    Off,
    /// The playlist or album over again.
    All,
    /// The one song over again.
    One,
}

impl Repeat {
    /// What a press goes to: off, all, one, off.
    pub fn next(self) -> Repeat {
        match self {
            Repeat::Off => Repeat::All,
            Repeat::All => Repeat::One,
            Repeat::One => Repeat::Off,
        }
    }

    /// As the Web API names it.
    pub fn api(self) -> &'static str {
        match self {
            Repeat::Off => "off",
            Repeat::All => "context",
            Repeat::One => "track",
        }
    }

    pub fn from_api(word: &str) -> Option<Repeat> {
        [Repeat::Off, Repeat::All, Repeat::One].into_iter().find(|repeat| repeat.api() == word)
    }

    /// On its chip.
    pub fn words(self) -> &'static str {
        match self {
            Repeat::Off => "Repeat",
            Repeat::All => "Repeat all",
            Repeat::One => "Repeat one",
        }
    }

    /// Told to the listener once it is so.
    pub fn said(self) -> &'static str {
        if self == Repeat::Off { "Repeat off" } else { self.words() }
    }

    fn app(self) -> AppRepeat {
        match self {
            Repeat::Off => AppRepeat::None,
            Repeat::All => AppRepeat::List,
            Repeat::One => AppRepeat::Track,
        }
    }
}

/// How shuffle and repeat stand, as read from Spotify, and whether they can be set for what plays.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Modes {
    pub shuffle: bool,
    pub repeat: Repeat,
    pub can_shuffle: bool,
    pub can_repeat: bool,
}

/// Read from the Web API's answer about the player (`GET /me/player`); None when it says nothing of them.
pub fn of_player(player: &Value) -> Option<Modes> {
    let shuffle = player["shuffle_state"].as_bool()?;
    let repeat = Repeat::from_api(player["repeat_state"].as_str()?)?;
    let not = |what: &str| player["actions"]["disallows"][what].as_bool() == Some(true);
    Some(Modes { shuffle, repeat, can_shuffle: !not("toggling_shuffle"), can_repeat: !(not("toggling_repeat_context") && not("toggling_repeat_track")) })
}

/// Windows' media controls, to be asked for once on the thread that uses them.
pub fn app_manager() -> Option<Manager> {
    Manager::RequestAsync().and_then(|asked| asked.join()).ok()
}

/// The Spotify app's part of them, when the app runs and has one.
pub fn app_session(manager: &Manager) -> Option<Session> {
    let sessions = manager.GetSessions().ok()?;
    (0..sessions.Size().ok()?).filter_map(|at| sessions.GetAt(at).ok()).find(|session| session.SourceAppUserModelId().is_ok_and(|id| crate::desktop::is_spotify(&id.to_string())))
}

/// How shuffle and repeat stand in the Spotify app, as it tells Windows.
pub fn app_read(session: &Session) -> Option<Modes> {
    let info = session.GetPlaybackInfo().ok()?;
    let controls = info.Controls().ok()?;
    let repeat = match info.AutoRepeatMode().and_then(|mode| mode.Value()) {
        Ok(AppRepeat::Track) => Repeat::One,
        Ok(AppRepeat::List) => Repeat::All,
        _ => Repeat::Off,
    };
    Some(Modes { shuffle: info.IsShuffleActive().and_then(|shuffle| shuffle.Value()).unwrap_or(false), repeat, can_shuffle: controls.IsShuffleEnabled().unwrap_or(false), can_repeat: controls.IsRepeatEnabled().unwrap_or(false) })
}

/// Asks the app for shuffle on or off. False when it did not take that.
pub fn app_set_shuffle(session: &Session, on: bool) -> bool {
    session.TryChangeShuffleActiveAsync(on).and_then(|asked| asked.join()).unwrap_or(false)
}

/// Asks the app for another way of repeating. False when it did not take that.
pub fn app_set_repeat(session: &Session, repeat: Repeat) -> bool {
    session.TryChangeAutoRepeatModeAsync(repeat.app()).and_then(|asked| asked.join()).unwrap_or(false)
}

/// Where the chip numbered `chip` is in the panel.
pub fn chip_rect(chip: usize) -> [f32; 4] {
    let before: i32 = CHIP_WIDE[..chip.min(CHIPS - 1)].iter().map(|wide| wide + CHIP_GAP).sum();
    [(CHIPS_AT[0] + before) as f32, CHIPS_AT[1] as f32, CHIP_WIDE[chip.min(CHIPS - 1)] as f32, CHIP_TALL as f32]
}

/// A press while the listener is on a chip or on the devices, or one that takes them there: gives what
/// was asked for. None: the press is the library's, as before.
///
/// The chips come before what is playing in the one line the triggers walk: from what is playing the
/// button that moves back goes to Devices, Repeat, Shuffle, and the one that moves on comes back. So the
/// way from what is playing into the library is as short as it was.
pub fn press(browser: &mut Browser, key: Key) -> Option<Asked> {
    if let Some(at) = browser.device {
        let last = browser.devices.saturating_sub(1).min(crate::devices::TILES - 1);
        let at = at.min(last);
        match key {
            Key::Previous => browser.device = Some(at.saturating_sub(1)),
            Key::Next => browser.device = Some((at + 1).min(last)),
            Key::Take if browser.devices > 0 => return Some(Asked::Device(at)),
            Key::Take => {}
            // Back on the chip the devices were opened from.
            Key::Back => browser.device = None,
        }
        return Some(Asked::Nothing);
    }
    match (browser.chip, key) {
        // The next kind, as from what is playing.
        (Some(_), Key::Back) => {
            (browser.chip, browser.on_now) = (None, true);
            None
        }
        (Some(chip), Key::Previous) => {
            browser.chip = Some(chip.saturating_sub(1));
            Some(Asked::Nothing)
        }
        (Some(chip), Key::Next) if chip + 1 < CHIPS => {
            browser.chip = Some(chip + 1);
            Some(Asked::Nothing)
        }
        (Some(_), Key::Next) => {
            (browser.chip, browser.on_now) = (None, true);
            Some(Asked::Nothing)
        }
        (Some(DEVICES), Key::Take) => {
            browser.device = Some(0);
            Some(Asked::Nothing)
        }
        (Some(chip), Key::Take) => Some(Asked::Chip(chip)),
        (None, Key::Previous) if browser.on_now => {
            (browser.chip, browser.on_now) = (Some(CHIPS - 1), false);
            Some(Asked::Nothing)
        }
        _ => None,
    }
}

/// Where the highlight is while the listener is on a chip (a ring around it: true) or on a device (a
/// ground under it); None when they are elsewhere.
pub fn focus(browser: &Browser) -> Option<([f32; 4], bool)> {
    if let Some(at) = browser.device {
        let tile = if browser.devices == 0 { [0.0; 4] } else { crate::devices::tile_rect(at.min(browser.devices - 1).min(crate::devices::TILES - 1)) };
        return Some((tile, false));
    }
    browser.chip.map(|chip| {
        let [x, y, w, h] = chip_rect(chip);
        ([x - 4.0, y - 4.0, w + 8.0, h + 8.0], true)
    })
}

/// The chips: lit in the listener's colour when on, grey when they cannot be set right now.
pub fn paint(canvas: &mut Canvas, fonts: &Fonts, view: &View, accent: Color) {
    let repeat = view.modes.map_or(Repeat::Off, |modes| modes.repeat);
    let chips = [
        ("Shuffle", view.modes.is_some_and(|modes| modes.shuffle), view.modes.is_some_and(|modes| modes.can_shuffle)),
        (repeat.words(), repeat != Repeat::Off, view.modes.is_some_and(|modes| modes.can_repeat)),
        ("Devices", view.elsewhere.is_some(), view.needs == crate::remote::Needs::Nothing),
    ];
    for (chip, (words, lit, can)) in chips.into_iter().enumerate() {
        let [x, y, w, h] = chip_rect(chip).map(|value| value as i32);
        canvas.round([x, y, w, h], h as f32 / 2.0, CHIP);
        if lit {
            canvas.ring([x, y, w, h], h as f32 / 2.0, 2.0, accent);
        }
        canvas.text_mid(fonts, Face::Bold, 15.0, x as f32 + w as f32 / 2.0, (y + 24) as f32, if lit { accent } else if can { WHITE } else { DIM }, words);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::{Library, Source};
    use crate::screen::{LEFT, NOW};
    use crate::webapi::Entry;
    use serde_json::json;

    #[test]
    fn repeat_goes_round_and_is_named_as_the_api_names_it() {
        assert_eq!((Repeat::Off.next(), Repeat::All.next(), Repeat::One.next()), (Repeat::All, Repeat::One, Repeat::Off));
        for repeat in [Repeat::Off, Repeat::All, Repeat::One] {
            assert_eq!(Repeat::from_api(repeat.api()), Some(repeat));
        }
        assert_eq!((Repeat::All.api(), Repeat::One.api(), Repeat::from_api("loud")), ("context", "track", None));
        assert_eq!((Repeat::Off.said(), Repeat::One.said(), Repeat::Off.words()), ("Repeat off", "Repeat one", "Repeat"));
    }

    #[test]
    fn the_modes_are_read_from_what_the_player_says_and_what_it_forbids() {
        let player = json!({"shuffle_state": true, "repeat_state": "context", "actions": {"disallows": {"resuming": true}}});
        assert_eq!(of_player(&player), Some(Modes { shuffle: true, repeat: Repeat::All, can_shuffle: true, can_repeat: true }));
        let episode = json!({"shuffle_state": false, "repeat_state": "off", "actions": {"disallows": {"toggling_shuffle": true, "toggling_repeat_context": true, "toggling_repeat_track": true}}});
        assert_eq!(of_player(&episode), Some(Modes { shuffle: false, repeat: Repeat::Off, can_shuffle: false, can_repeat: false }));
        assert_eq!((of_player(&Value::Null), of_player(&json!({"shuffle_state": true}))), (None, None));
    }

    #[test]
    fn the_chips_come_before_what_is_playing_and_the_way_into_the_library_is_as_short_as_ever() {
        let library = Library::with(&[(Source::Playlists, vec![Entry { title: "One".into(), uri: "spotify:playlist:1".into(), ..Entry::default() }])]);
        let mut browser = Browser::on(crate::browse::PLAYLISTS, 0);
        // One press from what is playing into the library, as before.
        browser.press(Key::Next, &library);
        assert_eq!((browser.on_now, browser.chip, browser.at()), (false, None, 0));
        browser.press(Key::Previous, &library);
        assert!(browser.on_now);
        // Back from what is playing: Devices, Repeat, Shuffle, and no further.
        let mut seen = Vec::new();
        for _ in 0..4 {
            browser.press(Key::Previous, &library);
            seen.push((browser.chip, browser.on_now));
        }
        assert_eq!(seen, [(Some(DEVICES), false), (Some(REPEAT), false), (Some(SHUFFLE), false), (Some(SHUFFLE), false)]);
        assert_eq!(browser.press(Key::Take, &library), Asked::Chip(SHUFFLE));
        browser.press(Key::Next, &library);
        assert_eq!(browser.press(Key::Take, &library), Asked::Chip(REPEAT));
        browser.press(Key::Next, &library);
        // Devices opens its page; there the triggers walk the devices and the button takes one.
        browser.devices = 3;
        assert_eq!(browser.press(Key::Take, &library), Asked::Nothing);
        assert_eq!((browser.device, browser.back_goes_to()), (Some(0), "Back"));
        for _ in 0..5 {
            browser.press(Key::Next, &library);
        }
        assert_eq!(browser.press(Key::Take, &library), Asked::Device(2));
        assert_eq!(focus(&browser), Some((crate::devices::tile_rect(2), false)));
        browser.press(Key::Previous, &library);
        assert_eq!(browser.device, Some(1));
        browser.press(Key::Back, &library);
        assert_eq!((browser.device, browser.chip, browser.tab), (None, Some(DEVICES), crate::browse::PLAYLISTS));
        // On from the last chip: what is playing, where the button pauses as ever.
        browser.press(Key::Next, &library);
        assert_eq!((browser.chip, browser.on_now, browser.press(Key::Take, &library)), (None, true, Asked::Pause));
        // The button that goes to the next kind does so from a chip too.
        browser.press(Key::Previous, &library);
        browser.press(Key::Back, &library);
        assert_eq!((browser.chip, browser.tab), (None, crate::browse::PLAYLISTS + 1));
        // The menu opened again: on what is playing, the devices put away.
        browser.press(Key::Previous, &library);
        browser.press(Key::Take, &library);
        browser.rest(&library);
        assert_eq!((browser.on_now, browser.chip, browser.device), (true, None, None));
        // With no device listed there is nothing to take.
        browser.device = Some(4);
        browser.devices = 0;
        assert_eq!((browser.press(Key::Take, &library), focus(&browser)), (Asked::Nothing, Some(([0.0; 4], false))));
    }

    #[test]
    fn the_chips_fill_the_room_above_what_is_playing() {
        let (first, last) = (chip_rect(0), chip_rect(CHIPS - 1));
        // As wide as the cover under them, and clear of the block of what is playing with their ring on.
        assert_eq!((first[0], last[0] + last[2]), ((NOW[0] + 16) as f32, (NOW[0] + NOW[2] - 16) as f32));
        assert!(last[0] + last[2] < LEFT as f32 && first[1] + first[3] + 4.0 <= NOW[1] as f32 && first[1] - 4.0 >= 16.0);
        for chip in 1..CHIPS {
            assert_eq!(chip_rect(chip)[0], chip_rect(chip - 1)[0] + chip_rect(chip - 1)[2] + CHIP_GAP as f32);
        }
        let mut browser = Browser::default();
        (browser.chip, browser.on_now) = (Some(REPEAT), false);
        assert_eq!(focus(&browser), Some(([128.0, 22.0, 124.0, 44.0], true)));
        assert_eq!(focus(&Browser::default()), None);
    }
}
