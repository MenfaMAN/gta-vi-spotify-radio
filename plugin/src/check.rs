//! "Is it working?": a page of the settings with a line for each thing the station needs, green when it is known
//! to be right, red when something is to be done (and what), grey while it is not known. This says what the lines
//! are, from facts alone, and where the listener is on the page; `checker` reads the facts in the game and
//! `check_view` paints them.
//!
//! The page is opened from a chip at the right end of the row of kinds, which is there while the settings are in
//! view: the settings' own rows stay as they are.

use crate::browse::{Asked, Browser, Key, SETTINGS};
use crate::setup::{Login, Player};
use crate::soloist::App;

/// Where the listener is with the page. Anywhere but `Elsewhere` they are on nothing else in the panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum At {
    #[default]
    Elsewhere,
    /// On the chip that opens it.
    Chip,
    /// The page is open. There is nothing to walk on it.
    Page,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Good,
    /// Something is to be done, and the line says what.
    ToDo,
    NotKnown,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    pub title: &'static str,
    pub state: State,
    /// Where it stands, in a word or two.
    pub value: String,
    /// What to do, when something is; else what it is.
    pub about: String,
}

/// How many lines the page has.
pub const LINES: usize = 6;

/// What is known of the game's version.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Version {
    /// The one the station is made for.
    Ours,
    /// Another one; `whole`: all that is looked for in the game is there all the same.
    Other { whole: bool },
}

/// The headphones of whoever is played.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Headphones {
    NoneOwned,
    Off,
    On,
}

/// How the sound goes, as far as it can be told.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Sounds {
    /// Sound that is not silence was handed to the game for the listener's own radio a moment ago.
    Flows,
    NothingPicked,
    Paused,
    /// Spotify plays on this other device.
    Elsewhere(String),
    /// It should be heard, and that began only now.
    Waiting,
    /// It should be heard, and the listener's own radio does not ask for the station's sound.
    NotAsked,
    /// The radio asks, and only silence comes from Spotify.
    Silent,
}

/// What is known. None: not known yet.
#[derive(Debug, Clone, PartialEq)]
pub struct Facts {
    pub version: Option<Version>,
    pub vise: Option<bool>,
    pub app: App,
    pub player: Player,
    pub login: Login,
    /// Whether Spotify answered when it was last asked for the library.
    pub answered: Option<bool>,
    pub headphones: Option<Headphones>,
    pub sounds: Sounds,
    /// `demo = yes`: nothing is asked of Spotify, so nothing is known of it.
    pub demo: bool,
}

const NOT_KNOWN: &str = "Not known yet";

fn line(title: &'static str, state: State, value: impl Into<String>, about: impl Into<String>) -> Line {
    Line { title, state, value: value.into(), about: about.into() }
}

/// The page's lines. `take` names the button that takes a row, `device` the car in Spotify's device list.
pub fn lines(facts: &Facts, take: &str, device: &str) -> [Line; LINES] {
    [version(facts), vise(facts), player(facts, take, device), library(facts, take), headphones(facts), sounds(facts, device)]
}

fn version(facts: &Facts) -> Line {
    let (state, value, about) = match facts.version {
        Some(Version::Ours) => (State::Good, "1.0.2.1", "The version AuxVI is made for."),
        Some(Version::Other { whole: true }) => (State::NotKnown, "Another version", "AuxVI is made for 1.0.2.1. All it looks for is here too, but it was not tried with this one."),
        Some(Version::Other { whole: false }) => (State::ToDo, "Another version", "Use version 1.0.2.1 of the game: some of what AuxVI needs is not in this one."),
        None => (State::NotKnown, NOT_KNOWN, "The game's version could not be read."),
    };
    line("Game version", state, value, about)
}

fn vise(facts: &Facts) -> Line {
    let (state, value, about) = match facts.vise {
        Some(true) => (State::Good, "Working", "The loader AuxVI runs under."),
        Some(false) => (State::ToDo, "Not answering", "Put VISE 0.9.5 or later into the folder of the program that runs the game, then start again."),
        None => (State::NotKnown, NOT_KNOWN, "The loader AuxVI runs under."),
    };
    line("VISE loader", state, value, about)
}

fn player(facts: &Facts, take: &str, device: &str) -> Line {
    let (state, value, about) = match (facts.app, &facts.player) {
        _ if facts.demo => (State::NotKnown, "Not used in the demo", "The demo does not start Spotify.".to_string()),
        (App::Open, _) => (State::Good, "The Spotify app is open", "The station plays what the Spotify app on this PC plays.".to_string()),
        (App::Closed, _) => (State::ToDo, "The Spotify app is closed", "Open the Spotify app on this PC.".to_string()),
        (App::WindowOpen, _) => (State::Good, "The YouTube Music window is open", "The station plays what that window plays.".to_string()),
        (App::WindowClosed, _) => (State::ToDo, "The YouTube Music window is closed", format!("Go back and press {take} on the first row of Settings: it opens it.")),
        (App::NotUsed, Player::Ready) => (State::Good, "Connected", "Spotify's own player runs beside the game.".to_string()),
        (App::NotUsed, Player::Starting) => (State::NotKnown, "Starting", "One moment.".to_string()),
        (App::NotUsed, Player::NeedsPairing) => (State::ToDo, "Waiting to be picked", format!("In the Spotify app on your phone or PC, pick {device} in the device list.")),
        (App::NotUsed, Player::Missing | Player::NeedsKey) => (State::ToDo, "Not set up", format!("Go back and press {take} on Spotify player, the first row of Settings: it takes you through it.")),
        (App::NotUsed, Player::Down) => (State::ToDo, "Not answering", "It is started again every few seconds. If this stays red, restart the game.".to_string()),
    };
    line(if facts.app.is_window() { "YouTube Music" } else { "Spotify player" }, state, value, about)
}

fn library(facts: &Facts, take: &str) -> Line {
    let row = "Spotify library, the second row of Settings";
    let (state, value, about) = match (&facts.login, facts.answered) {
        _ if facts.demo => (State::NotKnown, "Not used in the demo".to_string(), "The demo shows a library of its own.".to_string()),
        _ if facts.app.is_window() => (State::Good, "Not needed".to_string(), "With YouTube Music you pick the music in its window.".to_string()),
        (Login::NoClient | Login::HasClient, _) => (State::ToDo, "Not connected".to_string(), format!("Go back and press {take} on {row}: it takes you through it.")),
        (Login::Failed(_), _) => (State::ToDo, "The login did not work".to_string(), format!("Go back and press {take} on {row}, to try again.")),
        (Login::Waiting, _) => (State::NotKnown, "Waiting for you in the browser".to_string(), "Press Continue to Spotify there, then Agree.".to_string()),
        (Login::Connected(_) | Login::Older(_) | Login::NoSaving(_), Some(false)) => (State::ToDo, "Spotify did not answer".to_string(), "Look at your internet connection, then restart the game.".to_string()),
        (Login::Connected(user) | Login::Older(user) | Login::NoSaving(user), None) => (State::NotKnown, NOT_KNOWN.to_string(), format!("There is a login for {user}. Spotify has not answered yet.")),
        (Login::Connected(user) | Login::Older(user) | Login::NoSaving(user), Some(true)) => (State::Good, format!("Connected as {user}"), "Spotify answered with your library.".to_string()),
    };
    line("Library login", state, value, about)
}

fn headphones(facts: &Facts) -> Line {
    let (state, value, about) = match facts.headphones {
        Some(Headphones::On) => (State::Good, "On", "You hear the station through them on foot and on rides without a radio."),
        Some(Headphones::Off) => (State::Good, "Owned", "They go on by themselves: press play in the phone app, or on a ride without a radio."),
        Some(Headphones::NoneOwned) => (State::ToDo, "None owned", "Buy a pair at one of the game's Electronics shops. A car with a radio needs none."),
        None => (State::NotKnown, NOT_KNOWN, "What your character owns could not be read yet."),
    };
    line("Headphones", state, value, about)
}

fn sounds(facts: &Facts, device: &str) -> Line {
    let (state, value, about) = match &facts.sounds {
        _ if facts.demo => (State::NotKnown, "Not used in the demo", "The demo plays nothing.".to_string()),
        Sounds::Flows => (State::Good, "Flowing", "The game is taking the station's sound right now.".to_string()),
        Sounds::NothingPicked => (State::NotKnown, NOT_KNOWN, "Nothing is playing. Play a song, then look here again.".to_string()),
        Sounds::Paused => (State::NotKnown, NOT_KNOWN, "The music is paused. Press play, then look here again.".to_string()),
        Sounds::Elsewhere(other) => (State::ToDo, "Playing somewhere else", format!("Spotify plays on {other}. Open Devices, at the top left, and pick {device}.")),
        Sounds::Waiting => (State::NotKnown, NOT_KNOWN, "Listening for it. One moment.".to_string()),
        Sounds::NotAsked => (State::ToDo, "Not heard in the game", "Switch the radio on, or press play with your headphones, on this station.".to_string()),
        Sounds::Silent => (State::ToDo, "Only silence", "No sound comes from the player. If the Spotify app's own volume is at 0, turn it up. Else try the next song, then restart the game.".to_string()),
    };
    line("Sound", state, value, about)
}

/// All of it in one: something to do before something not known before all well. Nothing looked at is not known.
pub fn worst(lines: &[Line]) -> State {
    let any = |state: State| lines.iter().any(|line| line.state == state);
    if any(State::ToDo) {
        State::ToDo
    } else if lines.is_empty() || any(State::NotKnown) {
        State::NotKnown
    } else {
        State::Good
    }
}

/// The line under the page's name.
pub fn summary(lines: &[Line]) -> String {
    let count = |state: State| lines.iter().filter(|line| line.state == state).count();
    let unknown = match count(State::NotKnown) {
        0 => String::new(),
        1 => "1 is not known yet".to_string(),
        more => format!("{more} are not known yet"),
    };
    match (count(State::ToDo), unknown.is_empty()) {
        (0, true) if !lines.is_empty() => "Everything AuxVI needs is there.".to_string(),
        (0, true) => "Nothing was looked at yet.".to_string(),
        (0, false) => format!("Nothing to do. {unknown}."),
        (1, true) => "1 thing to do, in red.".to_string(),
        (1, false) => format!("1 thing to do, in red. {unknown}."),
        (more, true) => format!("{more} things to do, in red."),
        (more, false) => format!("{more} things to do, in red. {unknown}."),
    }
}

/// On to the chip, from the row of kinds with the settings in view.
pub fn to_chip(browser: &mut Browser) {
    if browser.tab == SETTINGS {
        (browser.on_now, browser.tabs, browser.chip, browser.check) = (false, false, None, At::Chip);
    }
}

/// A press while the listener is on the chip or on the page; None when they are elsewhere.
pub fn press(browser: &mut Browser, key: Key) -> Option<Asked> {
    browser.check = match (browser.check, key) {
        (At::Elsewhere, _) => return None,
        (At::Chip, Key::Take) => At::Page,
        // Read: the button that takes puts it away as the one that goes back does.
        (At::Page, Key::Take | Key::Back) => At::Chip,
        (at, _) => at,
    };
    Some(Asked::Nothing)
}

/// The button that goes back, on the page: to the chip. False when the page is not open.
pub fn back(browser: &mut Browser) -> bool {
    let open = browser.check == At::Page;
    if open {
        browser.check = At::Chip;
    }
    open
}

/// The lines of someone for whom all is well, and of someone's first evening: for the previews and the tests.
pub fn all_well() -> Facts {
    Facts { version: Some(Version::Ours), vise: Some(true), app: App::NotUsed, player: Player::Ready, login: Login::Connected("ada".into()), answered: Some(true), headphones: Some(Headphones::On), sounds: Sounds::Flows, demo: false }
}

pub fn first_evening() -> Facts {
    Facts { app: App::Closed, player: Player::Missing, login: Login::NoClient, answered: None, headphones: Some(Headphones::NoneOwned), sounds: Sounds::NothingPicked, ..all_well() }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn states(facts: &Facts) -> [State; LINES] {
        lines(facts, "A", "the car").map(|line| line.state)
    }

    /// Every fact there can be, each with all else well.
    pub(crate) fn every() -> Vec<Facts> {
        let mut every = vec![all_well(), first_evening(), Facts { demo: true, ..all_well() }];
        every.extend([None, Some(Version::Other { whole: true }), Some(Version::Other { whole: false })].map(|version| Facts { version, ..all_well() }));
        every.extend([None, Some(false)].map(|vise| Facts { vise, ..all_well() }));
        every.extend([App::Open, App::Closed, App::WindowOpen, App::WindowClosed].map(|app| Facts { app, player: Player::Missing, ..all_well() }));
        every.extend([Player::Missing, Player::NeedsKey, Player::Starting, Player::NeedsPairing, Player::Down].map(|player| Facts { player, ..all_well() }));
        every.extend([Login::Older("ada".into()), Login::NoSaving("ada".into()), Login::Waiting, Login::Failed("refused".into()), Login::HasClient, Login::NoClient].map(|login| Facts { login, ..all_well() }));
        every.extend([None, Some(false)].map(|answered| Facts { answered, ..all_well() }));
        every.extend([None, Some(Headphones::NoneOwned), Some(Headphones::Off)].map(|headphones| Facts { headphones, ..all_well() }));
        every.extend([Sounds::NothingPicked, Sounds::Paused, Sounds::Elsewhere("a phone".into()), Sounds::Waiting, Sounds::NotAsked, Sounds::Silent].map(|sounds| Facts { sounds, ..all_well() }));
        every
    }

    #[test]
    fn a_line_is_green_only_when_it_is_known_to_be_right() {
        assert_eq!(states(&all_well()), [State::Good; LINES]);
        // Nothing known: nothing green, and nothing red either.
        let nothing = Facts { version: None, vise: None, app: App::NotUsed, player: Player::Starting, login: Login::Connected("ada".into()), answered: None, headphones: None, sounds: Sounds::Waiting, demo: false };
        assert_eq!(states(&nothing), [State::NotKnown; LINES]);
        // A login that is only in its file is not one that works.
        let line = &lines(&Facts { answered: None, ..all_well() }, "A", "the car")[3];
        assert_eq!((line.state, line.value.as_str()), (State::NotKnown, "Not known yet"));
        // The demo's account is made up.
        assert_eq!(states(&Facts { demo: true, ..all_well() }), [State::Good, State::Good, State::NotKnown, State::NotKnown, State::Good, State::NotKnown]);
        // The Spotify app stands in for the own player.
        assert_eq!(states(&Facts { app: App::Open, player: Player::Missing, ..all_well() })[2], State::Good);
        assert_eq!(states(&Facts { headphones: Some(Headphones::Off), ..all_well() })[4], State::Good);
    }

    #[test]
    fn every_red_line_says_what_to_do_and_each_thing_wrong_makes_one_line_red() {
        assert_eq!(states(&first_evening()), [State::Good, State::Good, State::ToDo, State::ToDo, State::ToDo, State::NotKnown]);
        let doing = ["Use ", "Put ", "Open ", "Go back", "In the Spotify app", "It is started again", "Look at", "Buy ", "Spotify plays on", "Switch ", "No sound comes"];
        for facts in every() {
            let lines = lines(&facts, "A", "the car");
            for line in &lines {
                assert!(!line.value.is_empty() && line.about.ends_with('.'), "{line:?}");
                assert!(line.state != State::ToDo || doing.iter().any(|words| line.about.starts_with(words)), "{line:?}");
            }
            assert!(facts == first_evening() || lines.iter().filter(|line| line.state != State::Good).count() <= 1 || facts.demo, "{facts:?}");
        }
        assert!(lines(&Facts { player: Player::NeedsPairing, ..all_well() }, "A", "the car")[2].about.contains("pick the car"));
        assert!(lines(&first_evening(), "Enter", "the car")[3].about.contains("press Enter on"));
    }

    #[test]
    fn the_whole_is_as_good_as_its_worst_line_and_is_said_in_a_line() {
        let of = |facts: &Facts| {
            let lines = lines(facts, "A", "the car");
            (worst(&lines), summary(&lines))
        };
        assert_eq!(of(&all_well()), (State::Good, "Everything AuxVI needs is there.".into()));
        assert_eq!(of(&Facts { sounds: Sounds::Paused, ..all_well() }), (State::NotKnown, "Nothing to do. 1 is not known yet.".into()));
        assert_eq!(of(&Facts { vise: Some(false), ..all_well() }), (State::ToDo, "1 thing to do, in red.".into()));
        assert_eq!(of(&first_evening()), (State::ToDo, "3 things to do, in red. 1 is not known yet.".into()));
        assert_eq!((worst(&[]), summary(&[])), (State::NotKnown, "Nothing was looked at yet.".into()));
    }

    #[test]
    fn the_page_opens_from_its_chip_and_both_buttons_lead_back_to_it() {
        let mut browser = Browser::on(crate::browse::HOME, 7);
        to_chip(&mut browser);
        assert_eq!((browser.check, press(&mut browser, Key::Take)), (At::Elsewhere, None));
        browser.tab = SETTINGS;
        to_chip(&mut browser);
        assert!(browser.check == At::Chip && !browser.on_now && !back(&mut browser));
        assert_eq!((press(&mut browser, Key::Take), browser.check), (Some(Asked::Nothing), At::Page));
        assert!(back(&mut browser) && browser.check == At::Chip);
        press(&mut browser, Key::Take);
        assert_eq!((press(&mut browser, Key::Take), browser.check), (Some(Asked::Nothing), At::Chip));
        // The menu opened anew: the page is put away.
        press(&mut browser, Key::Take);
        browser.look();
        assert_eq!(browser.check, At::Elsewhere);
    }
}
