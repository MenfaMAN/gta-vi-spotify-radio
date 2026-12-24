//! The panel driven without the game: buttons pressed and let go at their times, frame by frame at the game's
//! 30 a second, and what is on screen and under the highlight after each.

use super::*;
use crate::browse::{ALBUMS, Asked, COLUMNS, HOME, Key, PLAYLISTS, PODCASTS, SEARCH, SETTINGS};
use crate::grid::Stop;
use crate::library::Source;
use crate::webapi::Entry;

const FRAME: Duration = Duration::from_millis(33);
const LEFT: Button = Button::Move(Way::Left);
const RIGHT: Button = Button::Move(Way::Right);
const UP: Button = Button::Move(Way::Up);
const DOWN: Button = Button::Move(Way::Down);
const L: u32 = keys::LEFT;
const R: u32 = keys::RIGHT;
const U: u32 = keys::UP;
const D: u32 = keys::DOWN;
const A: u32 = keys::ENTER;
const B: u32 = BACKSPACE;
/// The right stick, and B of a pad as the loader names it.
const SU: u32 = keys::STICK_UP;
const SD: u32 = keys::STICK_DOWN;
const SL: u32 = keys::STICK_LEFT;
const SR: u32 = keys::STICK_RIGHT;
const PB: u32 = keys::ESCAPE;

fn entries(kind: &str, count: usize) -> Vec<Entry> {
    (0..count).map(|number| Entry { title: format!("{kind} {number}"), uri: format!("spotify:{kind}:{number}"), ..Entry::default() }).collect()
}

/// A listener in a car on the station, with a keyboard or (`on_a_pad`) a pad.
struct Drive {
    stay: Stay,
    browser: Browser,
    library: Library,
    now: Instant,
    down: Vec<u32>,
    fresh: Vec<u32>,
    facts: Facts,
    acts: Vec<Act>,
    played: Vec<String>,
    pad: bool,
}

impl Drive {
    fn new() -> Drive {
        let library = Library::with(&[(Source::Recent, entries("album", 9)), (Source::Playlists, entries("playlist", 12)), (Source::Shows, entries("show", 3)), (Source::Albums, entries("album", 7)), (Source::Tracks("spotify:playlist:0".into()), entries("track", 30))]);
        Drive { stay: Stay::default(), browser: Browser::on(HOME, 7), library, now: Instant::now(), down: Vec::new(), fresh: Vec::new(), facts: Facts { tuned: true, in_car: true, on_phone: false, lasts: Some(10) }, acts: Vec::new(), played: Vec::new(), pad: false }
    }

    fn on_a_pad() -> Drive {
        Drive { pad: true, ..Drive::new() }
    }

    /// The game runs on for this many milliseconds, a frame at the least.
    fn wait(&mut self, ms: u64) -> &mut Drive {
        let until = self.now + Duration::from_millis(ms);
        loop {
            self.now += FRAME;
            let fresh = std::mem::take(&mut self.fresh);
            let down = self.down.clone();
            let input = Input { held: down.contains(&L) && !self.stay.is_inside(), fresh: &fresh, pad: self.pad, down: &|key| down.contains(&key), x: fresh.contains(&keys::PAD_X), y: fresh.contains(&keys::PAD_Y), toggle: fresh.contains(&keys::HOME) };
            for act in self.stay.frame(&mut self.browser, &self.library, &input, self.facts, self.now) {
                if act == Act::Take
                    && let Asked::Play { uri, .. } = grid::press(&mut self.browser, Key::Take, &self.library)
                {
                    self.played.push(uri);
                    self.stay.picked(self.now);
                }
                self.acts.push(act);
            }
            if self.now >= until {
                return self;
            }
        }
    }

    fn press(&mut self, key: u32) -> &mut Drive {
        self.down.push(key);
        self.fresh.push(key);
        self
    }

    fn let_go(&mut self, key: u32) -> &mut Drive {
        self.down.retain(|held| *held != key);
        self
    }

    /// Short presses one after the other, as a thumb gives them.
    fn tap(&mut self, keys: &[u32]) -> &mut Drive {
        for key in keys {
            self.press(*key).wait(90).let_go(*key).wait(120);
        }
        self
    }

    /// The radio menu held open, and Down pressed right after it was let go.
    fn go_in(&mut self) -> &mut Drive {
        self.press(L).wait(800).let_go(L).wait(150).tap(&[D])
    }

    fn at(&self) -> Stop {
        grid::stop(&self.browser, &self.library)
    }

    fn gone(&self) -> Option<Why> {
        self.acts.iter().rev().find_map(|act| if let Act::Gone(why) = act { Some(*why) } else { None })
    }
}

#[test]
fn let_go_and_it_is_gone_within_half_a_second() {
    let mut drive = Drive::new();
    drive.press(L).wait(100);
    assert!(!drive.stay.is_shown(), "a press that may be a tap shows nothing");
    drive.wait(1500);
    assert!(drive.stay.is_shown() && !drive.stay.is_inside() && drive.stay.told() == Told { hidden: hold::DOWN, menu: false, stick: Stick::NoDown });
    assert_eq!((drive.stay.strength(drive.now), drive.stay.foot(true, Some(10))), (1.0, Foot::Peek { pad: true }));
    drive.let_go(L).wait(300);
    assert!(drive.stay.is_shown() && drive.stay.strength(drive.now) < 0.7);
    drive.wait(300);
    assert!(!drive.stay.is_shown() && drive.stay.told() == Told::default());
    assert_eq!(drive.gone(), Some(Why::LetGo));
    // And it does not come back by itself.
    drive.acts.clear();
    drive.wait(30_000);
    assert!(drive.acts.is_empty());
    // A tap of Left, whatever follows it, never shows it.
    drive.tap(&[L, D, L, U, L]).wait(2000);
    assert!(drive.acts.is_empty(), "{:?}", drive.acts);
}

/// Home scrolled down and the panel shut, by any way out: opened again it is at its top, as the highlight is,
/// and Down goes to the first tile, not to where the page was.
#[test]
fn opened_again_after_scrolling_the_page_is_back_at_its_top() {
    // On a keyboard: shut by its key, by B kept down, by time; opened again by the menu or by the key.
    for shut in 0..3 {
        let mut drive = Drive::new();
        drive.go_in().tap(&[D, D, D, D]);
        assert!(matches!(drive.at(), Stop::Card(card) if card >= 8), "far down Home: {:?}", drive.at());
        match shut {
            0 => drive.tap(&[keys::HOME]),
            1 => drive.press(B).wait(900).let_go(B).wait(100),
            _ => drive.wait(11_000),
        };
        assert!(!drive.stay.is_shown());
        if shut == 0 {
            drive.tap(&[keys::HOME]);
        } else {
            drive.press(L).wait(400);
            assert_eq!((drive.at(), drive.browser.at()), (Stop::Tab(HOME), 0), "at its top before anyone goes in");
            drive.let_go(L).wait(100).tap(&[D]);
        }
        assert_eq!((drive.at(), drive.browser.at()), (Stop::Tab(HOME), 0));
        drive.tap(&[D]);
        assert_eq!(drive.at(), Stop::Card(0));
    }
    // On a pad, Left let go and held again; the grid of another kind too.
    let mut drive = Drive::on_a_pad();
    drive.press(L).wait(400).tap(&[SD, SR, SR, SD, SD, SD]);
    assert_eq!((drive.at(), drive.browser.first_row()), (Stop::Card(10), 1));
    drive.let_go(L).wait(600).press(L).wait(400);
    assert_eq!((drive.at(), drive.browser.first_row()), (Stop::Tab(PLAYLISTS), 0));
    drive.tap(&[SD, SD]);
    assert_eq!(drive.at(), Stop::Card(0));
}

/// The owner's drive of 24 December, 23:47:11 to 23:47:59 in `vise.log`: how long Left was held each time,
/// and how long it was up before the next. The panel then stood on screen for 4 s after every one of them,
/// and the triggers pulled in the long hold walked it about.
#[test]
fn the_drive_that_was_complained_about_shows_the_panel_only_while_left_is_held() {
    let mut drive = Drive::new();
    for (held, up) in [(1676, 900), (9909, 900), (430, 14_800), (899, 900), (499, 12_000), (1341, 4000)] {
        drive.press(L);
        let place = drive.browser.place();
        for pull in 0..held / 200 {
            drive.press(if pull % 3 == 0 { keys::PAD_LT } else { keys::PAD_RT }).wait(100).let_go(keys::PAD_LT).let_go(keys::PAD_RT).wait(100);
        }
        drive.wait(held % 200);
        assert!(drive.stay.is_shown() && !drive.stay.is_inside(), "held {held} ms");
        assert!(drive.browser.place() == place || held == 1676, "the triggers move nothing");
        drive.let_go(L).wait(600);
        assert!(!drive.stay.is_shown(), "still there 0.6 s after a hold of {held} ms");
        drive.wait(up - 600);
        assert!(!drive.stay.is_shown());
    }
}

/// What the game sees of the menu's button: its radio menu must not close between Left let go and the panel
/// left, or the world runs on at full speed under somebody choosing a song.
#[test]
fn the_games_radio_menu_stays_open_from_the_hold_until_the_panel_is_left() {
    let mut drive = Drive::new();
    let seen = |drive: &Drive| drive.stay.told().menu || (drive.down.contains(&L) && drive.stay.told().hidden & hold::LEFT == 0);
    let held = |drive: &mut Drive, ms: u64, what: &str| {
        for _ in 0..ms.div_ceil(33) {
            drive.wait(33);
            assert!(seen(drive), "the game's menu closed: {what}");
        }
    };
    drive.press(L);
    held(&mut drive, 700, "held");
    drive.let_go(L);
    held(&mut drive, 300, "let go, on the way to Down");
    for key in [D, R, R, D, R, A, D, D, U, B, B] {
        drive.press(key);
        held(&mut drive, 90, "a press");
        drive.let_go(key);
        held(&mut drive, 400, "between two presses");
    }
    // Left as a step, and Left kept down until the menu is handed back: held throughout.
    drive.press(L);
    held(&mut drive, 90, "a step to the left");
    drive.let_go(L);
    held(&mut drive, 200, "after it");
    drive.press(L);
    held(&mut drive, 1500, "handed back");
    drive.press(D);
    held(&mut drive, 60, "in again");
    drive.let_go(D).let_go(L);
    held(&mut drive, 3000, "reading");
    // Left by B: closed at once.
    drive.tap(&[B]);
    assert!(!seen(&drive) && !drive.stay.is_shown());
}

#[test]
fn down_goes_in_while_the_menu_is_held_and_just_after() {
    for between in [0, 100, 400] {
        let mut drive = Drive::new();
        drive.press(L).wait(700).let_go(L);
        drive.wait(between).press(D).wait(60);
        assert!(drive.stay.is_inside(), "Down {between} ms after Left");
        assert_eq!(drive.at(), Stop::Tab(HOME));
        drive.let_go(D).wait(3000);
        assert_eq!((drive.stay.is_inside(), drive.at()), (true, Stop::Tab(HOME)));
    }
    // Rolled over: Down lands before Left is let go. Left still down is neither a step nor the menu's button.
    let mut drive = Drive::new();
    drive.press(L).wait(700).press(D).wait(200).let_go(D).wait(1500);
    assert_eq!((drive.stay.is_inside(), drive.at()), (true, Stop::Tab(HOME)));
    drive.let_go(L).wait(100).tap(&[R]);
    assert_eq!(drive.at(), Stop::Tab(SEARCH));
    // Too late: Down is the game's. Another button while it fades is the game's too, and it goes at once.
    let mut drive = Drive::new();
    drive.press(L).wait(700).let_go(L).wait(700).tap(&[D]);
    assert!(!drive.stay.is_shown());
    drive.press(L).wait(700).let_go(L).wait(100).press(U).wait(33);
    assert!(!drive.stay.is_shown() && drive.stay.told() == Told::default());
}

#[test]
fn every_kind_is_a_press_or_two_from_the_way_in() {
    let mut drive = Drive::new();
    drive.go_in();
    let mut seen = vec![drive.at()];
    for _ in 0..5 {
        drive.tap(&[R]);
        seen.push(drive.at());
    }
    assert_eq!(seen, [HOME, SEARCH, PLAYLISTS, PODCASTS, ALBUMS, SETTINGS].map(Stop::Tab));
    // Into each and back up, with the same two buttons.
    for (kind, first) in [(SETTINGS, Stop::Setting(0)), (ALBUMS, Stop::Card(0)), (PODCASTS, Stop::Card(0)), (PLAYLISTS, Stop::Card(0)), (SEARCH, Stop::Cell(0)), (HOME, Stop::Card(0))] {
        assert_eq!(drive.at(), Stop::Tab(kind));
        drive.tap(&[D]);
        assert_eq!(drive.at(), first);
        drive.tap(&[B]);
        assert_eq!(drive.at(), Stop::Tab(kind));
        // A goes in as Down does.
        drive.tap(&[A]);
        assert_eq!(drive.at(), first);
        drive.tap(&[B]);
        if kind != HOME {
            drive.tap(&[L]);
        }
    }
    // From the row of kinds B leaves the panel; the way back in is at the same kind.
    drive.tap(&[R, R, B]);
    assert_eq!((drive.stay.is_shown(), drive.gone()), (false, Some(Why::Closed)));
    drive.go_in();
    assert_eq!(drive.at(), Stop::Tab(PLAYLISTS));
}

#[test]
fn is_it_working_is_opened_and_left_with_a_pad_and_with_a_keyboard() {
    let mut drive = Drive::new();
    drive.go_in().tap(&[R, R, R, R, R, R]);
    assert_eq!(drive.at(), Stop::Check);
    drive.tap(&[A]);
    assert_eq!(drive.at(), Stop::CheckPage);
    // B: a step at a time, to the chip, to the kinds, out.
    drive.tap(&[D, R, B]);
    assert_eq!(drive.at(), Stop::Check);
    drive.tap(&[A, B, B]);
    assert_eq!((drive.at(), drive.played.len()), (Stop::Tab(SETTINGS), 0));
    // Left on the page, the panel opens on the kinds the next time.
    drive.tap(&[R, A]).press(B).wait(900).let_go(B).wait(100);
    assert!(!drive.stay.is_shown());
    drive.go_in();
    assert_eq!(drive.at(), Stop::Tab(SETTINGS));

    let mut drive = Drive::on_a_pad();
    drive.press(L).wait(700).tap(&[SD, SR, SR, SR, SR, SR, SR, A]);
    assert_eq!((drive.at(), drive.stay.is_inside()), (Stop::CheckPage, true));
    // Read for as long as Left is held; let go of, all of it is gone.
    drive.wait(20_000);
    assert_eq!(drive.at(), Stop::CheckPage);
    drive.tap(&[PB, SD]);
    assert_eq!(drive.at(), Stop::Setting(0));
    drive.let_go(L).wait(600);
    assert_eq!((drive.stay.is_shown(), drive.gone()), (false, Some(Why::LetGo)));
}

#[test]
fn a_song_is_picked_and_the_panel_goes_by_itself() {
    let mut drive = Drive::new();
    drive.go_in().tap(&[R, R, D, A]);
    assert_eq!(drive.at(), Stop::Button(0));
    drive.tap(&[D, D, D, A]);
    assert_eq!(drive.played, ["spotify:track:2"]);
    drive.wait(1500);
    assert!(drive.stay.is_inside());
    drive.wait(1200);
    assert_eq!((drive.stay.is_shown(), drive.gone()), (false, Some(Why::Picked)));
    // Whoever goes on browsing after picking is let.
    drive.go_in().tap(&[D, A, D, D, A, D, D]).wait(4000);
    assert_eq!((drive.played.len(), drive.stay.is_inside(), drive.at()), (2, true, Stop::Row(3)));
    // One step back at a time, and out.
    drive.tap(&[B]);
    assert_eq!(drive.at(), Stop::Card(0));
    drive.tap(&[B]);
    assert_eq!(drive.at(), Stop::Tab(PLAYLISTS));
    drive.tap(&[B]);
    assert!(!drive.stay.is_shown());
}

#[test]
fn it_goes_when_nothing_is_pressed_when_b_is_kept_down_and_when_the_drive_changes() {
    let mut drive = Drive::new();
    drive.go_in().wait(9500);
    assert!(drive.stay.is_inside());
    drive.tap(&[R]).wait(9500);
    assert!(drive.stay.is_inside(), "a press begins the time again");
    drive.wait(700);
    assert_eq!((drive.stay.is_shown(), drive.gone()), (false, Some(Why::Quiet)));
    // Down kept down through a long list is no quiet.
    drive.go_in().tap(&[R]).press(D).wait(14_000);
    assert!(drive.stay.is_inside());
    drive.let_go(D);
    // B kept down leaves from deep inside, and the game does not get that B.
    drive.tap(&[A]).press(B).wait(800);
    assert_eq!((drive.stay.is_shown(), drive.gone()), (false, Some(Why::Closed)));
    assert!(!drive.stay.told().menu && drive.stay.told().hidden & hold::B != 0);
    drive.let_go(B).wait(40);
    assert_eq!(drive.stay.told(), Told::default());
    // Until closed: nothing but the listener ends it.
    drive.facts.lasts = None;
    drive.go_in().tap(&[D, A, A]).wait(120_000);
    assert!(drive.stay.is_inside());
    let facts = drive.facts;
    for (now, why) in [(Facts { tuned: false, ..facts }, Why::TunedAway), (Facts { in_car: false, ..facts }, Why::OnFoot), (Facts { on_phone: true, ..facts }, Why::Phone)] {
        if !drive.stay.is_inside() {
            drive.go_in();
        }
        drive.facts = now;
        drive.wait(33);
        assert_eq!((drive.stay.is_shown(), drive.gone()), (false, Some(why)));
        drive.facts = facts;
        drive.wait(200);
    }
    // The game's pause menu: gone at the first frame after it, held open or inside.
    drive.go_in();
    drive.now += Duration::from_secs(3);
    drive.wait(33);
    assert_eq!((drive.stay.is_shown(), drive.gone()), (false, Some(Why::Paused)));
}

#[test]
fn with_the_menu_held_the_station_can_be_changed_and_x_and_y_do_the_two_usual_things() {
    let mut drive = Drive::new();
    drive.press(L).wait(500).tap(&[keys::PAD_X, keys::PAD_Y]);
    assert_eq!(drive.acts, [Act::Shown, Act::Pause, Act::Track(true)]);
    // On to the next station and back with the menu still open: it goes with the station and comes with it.
    drive.facts.tuned = false;
    drive.wait(500);
    assert!(!drive.stay.is_shown());
    drive.facts.tuned = true;
    drive.wait(300);
    assert!(drive.stay.is_shown());
    // Inside, X and Y are the game's.
    drive.press(D).wait(50).let_go(D).let_go(L).wait(50);
    drive.acts.clear();
    drive.tap(&[keys::PAD_X, keys::PAD_Y]);
    assert!(drive.acts.is_empty() && drive.stay.is_inside());
}

#[test]
fn left_kept_down_inside_gives_the_radio_menu_back_with_the_panel_under_it() {
    let mut drive = Drive::new();
    drive.go_in().tap(&[R, R, D, R]);
    assert_eq!(drive.at(), Stop::Card(1));
    drive.press(L).wait(700);
    assert!(drive.stay.is_shown() && !drive.stay.is_inside() && !drive.stay.told().menu);
    drive.wait(2000);
    assert!(drive.stay.is_shown());
    drive.let_go(L).wait(600);
    assert!(!drive.stay.is_shown());
}

#[test]
fn the_keyboards_key_opens_and_closes_it_without_the_menu() {
    let mut drive = Drive::new();
    drive.tap(&[keys::HOME]);
    assert_eq!((drive.stay.is_inside(), drive.at()), (true, Stop::Tab(HOME)));
    drive.tap(&[keys::HOME]);
    assert!(!drive.stay.is_shown());
    drive.facts.in_car = false;
    drive.tap(&[keys::HOME]);
    assert!(!drive.stay.is_shown());
}

#[test]
fn backspace_takes_a_letter_away_while_typing_and_kept_down_it_closes() {
    let mut drive = Drive::new();
    drive.pad = false;
    drive.tap(&[keys::HOME, R, D, A, A]);
    assert_eq!((drive.browser.search.text.as_str(), drive.at()), ("qq", Stop::Cell(0)));
    drive.tap(&[BACKSPACE]);
    assert_eq!((drive.browser.search.text.as_str(), drive.at()), ("q", Stop::Cell(0)));
    drive.press(BACKSPACE).wait(800);
    assert_eq!((drive.stay.is_shown(), drive.browser.search.text.as_str()), (false, "q"));
    drive.let_go(BACKSPACE);
    // A pad's B goes back whatever stands there.
    drive.pad = true;
    drive.press(L).wait(500).tap(&[SD, SD, PB]);
    assert_eq!((drive.browser.search.text.as_str(), drive.at()), ("q", Stop::Tab(SEARCH)));
}

#[test]
fn left_kept_down_hands_the_menu_back_and_a_tap_of_it_is_a_step() {
    let (mut pad, start) = (Pad::default(), Instant::now());
    assert_eq!(pad.update(&[LEFT], |button| button == LEFT, start), [Did::Move(Way::Left)]);
    assert_eq!(pad.update(&[], |_| false, start + 5 * FRAME), []);
    assert_eq!(pad.update(&[], |_| false, start + HAND_BACK + FRAME), []);
    // Kept down: the step is taken back and the menu handed back, once; no walking on to the left.
    let later = start + Duration::from_secs(2);
    assert_eq!(pad.update(&[LEFT], |button| button == LEFT, later), [Did::Move(Way::Left)]);
    assert_eq!(pad.update(&[], |button| button == LEFT, later + HAND_BACK - FRAME), []);
    assert_eq!(pad.update(&[], |button| button == LEFT, later + HAND_BACK), [Did::Unmove, Did::HandBack]);
    assert_eq!(pad.update(&[], |button| button == LEFT, later + Duration::from_secs(1)), []);
    // Left with A held is the track before, however long it is held.
    let (mut pad, held) = (Pad::default(), |button: Button| button == LEFT || button == Button::Take);
    assert_eq!(pad.update(&[Button::Take], held, start), []);
    assert_eq!(pad.update(&[LEFT], held, start + 2 * FRAME), [Did::Track(false)]);
    assert_eq!(pad.update(&[], held, start + Duration::from_millis(500)), []);
}

#[test]
fn a_direction_kept_down_moves_on_and_a_and_b_count_when_let_go() {
    let (mut pad, start) = (Pad::default(), Instant::now());
    let held = |button| button == DOWN;
    assert_eq!(pad.update(&[DOWN], held, start), [Did::Move(Way::Down)]);
    assert_eq!(pad.update(&[], held, start + REPEAT_AFTER - FRAME), []);
    assert_eq!(pad.update(&[], held, start + REPEAT_AFTER), [Did::Move(Way::Down)]);
    assert_eq!(pad.update(&[], held, start + REPEAT_AFTER + FRAME), []);
    assert_eq!(pad.update(&[], held, start + REPEAT_AFTER + REPEAT_EVERY), [Did::Move(Way::Down)]);
    assert_eq!(pad.update(&[], |_| false, start + REPEAT_AFTER + 2 * REPEAT_EVERY), []);
    let start = start + Duration::from_secs(3);
    assert_eq!(pad.update(&[Button::Take], |button| button == Button::Take, start), []);
    assert_eq!(pad.update(&[], |_| false, start + 3 * FRAME), [Did::Take]);
    assert_eq!(pad.update(&[Button::Back], |button| button == Button::Back, start + 10 * FRAME), []);
    assert_eq!(pad.update(&[], |_| false, start + 12 * FRAME), [Did::Back]);
    // Pressed and let go within one frame: it still counts.
    assert_eq!(pad.update(&[Button::Take], |_| false, start + 40 * FRAME), [Did::Take]);
    // A kept down queues and is no take; B kept down closes and is no step back.
    let start = start + Duration::from_secs(3);
    let a = |button| button == Button::Take;
    assert_eq!((pad.update(&[Button::Take], a, start), pad.update(&[], a, start + LONG), pad.update(&[], a, start + 2 * LONG), pad.update(&[], |_| false, start + 3 * LONG)), (vec![], vec![Did::Queue], vec![], vec![]));
    let start = start + Duration::from_secs(3);
    let b = |button| button == Button::Back;
    assert_eq!((pad.update(&[Button::Back], b, start), pad.update(&[], b, start + CLOSE_HOLD), pad.update(&[], |_| false, start + 2 * CLOSE_HOLD)), (vec![], vec![Did::Close], vec![]));
}

#[test]
fn a_held_with_left_or_right_is_the_track_and_b_with_up_or_down_the_volume_whichever_lands_first() {
    let (mut pad, start) = (Pad::default(), Instant::now());
    // The button first, as one holds a modifier.
    assert_eq!(pad.update(&[Button::Take], |button| button == Button::Take, start), []);
    assert_eq!(pad.update(&[RIGHT], |button| button == Button::Take || button == RIGHT, start + 5 * FRAME), [Did::Track(true)]);
    assert_eq!(pad.update(&[LEFT], |button| button == Button::Take || button == LEFT, start + 9 * FRAME), [Did::Track(false)]);
    assert_eq!(pad.update(&[], |_| false, start + 12 * FRAME), []);
    assert_eq!(pad.update(&[Button::Back], |button| button == Button::Back, start + 30 * FRAME), []);
    assert_eq!(pad.update(&[UP], |button| button == Button::Back, start + 32 * FRAME), [Did::Volume(true)]);
    // The volume turned for as long as one likes: that B closes nothing.
    assert_eq!(pad.update(&[DOWN], |button| button == Button::Back, start + 90 * FRAME), [Did::Volume(false)]);
    assert_eq!(pad.update(&[], |_| false, start + 96 * FRAME), []);
    // The direction a moment before the button, and still down: the move is taken back and it is the chord.
    let later = start + Duration::from_secs(5);
    assert_eq!(pad.update(&[RIGHT], |button| button == RIGHT, later), [Did::Move(Way::Right)]);
    assert_eq!(pad.update(&[Button::Take], |button| button == RIGHT || button == Button::Take, later + 3 * FRAME), [Did::Unmove, Did::Track(true)]);
    assert_eq!(pad.update(&[], |_| false, later + 9 * FRAME), []);
    // In the same frame, either order.
    assert_eq!(pad.update(&[UP, Button::Back], |button| button == UP || button == Button::Back, later + 20 * FRAME), [Did::Move(Way::Up), Did::Unmove, Did::Volume(true)]);
    assert_eq!(pad.update(&[], |_| false, later + 22 * FRAME), []);
    // A direction let go before the button was a move of its own.
    assert_eq!(pad.update(&[RIGHT], |button| button == RIGHT, later + 40 * FRAME), [Did::Move(Way::Right)]);
    assert_eq!(pad.update(&[Button::Take], |button| button == Button::Take, later + 42 * FRAME), []);
    assert_eq!(pad.update(&[], |_| false, later + 44 * FRAME), [Did::Take]);
}

#[test]
fn the_keys_are_the_buttons_and_a_keyboards_escape_is_not_b() {
    assert_eq!((button(keys::LEFT, false), button(keys::ENTER, true), button(BACKSPACE, false)), (Some(LEFT), Some(Button::Take), Some(Button::Back)));
    assert_eq!((button(keys::ESCAPE, true), button(keys::ESCAPE, false), button(keys::SPACE, true)), (Some(Button::Back), None, None));
    assert!(is_down(Button::Back, |key| key == keys::ESCAPE) && is_down(UP, |key| key == keys::UP) && !is_down(Button::Take, |key| key == keys::SPACE));
    assert!(KEYS.iter().all(|key| button(*key, false).is_some()) && !KEYS.contains(&keys::ESCAPE));
}

#[test]
fn on_a_pad_left_is_held_the_right_stick_moves_and_letting_go_ends_it() {
    let mut drive = Drive::on_a_pad();
    drive.press(L).wait(700).tap(&[SD]);
    assert_eq!((drive.stay.is_inside(), drive.at()), (true, Stop::Tab(HOME)));
    // To a song in a playlist and back up, Left held throughout; nothing closes it, however long it takes.
    drive.tap(&[SR, SR, SD, SR, SL, A, SD, SD]);
    assert_eq!(drive.at(), Stop::Row(1));
    drive.wait(60_000).tap(&[SU, A]).wait(5000);
    assert_eq!((drive.played.as_slice(), drive.stay.is_inside(), drive.at()), (["spotify:track:0".to_string()].as_slice(), true, Stop::Row(0)));
    assert_eq!((drive.stay.told().menu, drive.stay.told().stick), (true, Stick::Hidden));
    drive.tap(&[PB]);
    assert_eq!(drive.at(), Stop::Card(0));
    drive.acts.clear();
    drive.tap(&[keys::PAD_X, keys::PAD_Y]);
    assert_eq!(drive.acts, [Act::Pause, Act::Track(true)]);
    // Let go: gone at once, and the game has everything back.
    drive.let_go(L).wait(400);
    assert_eq!((drive.stay.is_shown(), drive.gone(), drive.stay.told()), (false, Some(Why::LetGo), Told::default()));
    drive.acts.clear();
    drive.tap(&[SD, SU, A, PB, D]).wait(3000);
    assert!(drive.acts.is_empty(), "{:?}", drive.acts);
}

#[test]
fn on_a_pad_the_game_sees_left_held_all_through_and_none_of_the_presses() {
    let mut drive = Drive::on_a_pad();
    drive.press(L).wait(700);
    for key in [SD, SR, SR, SD, SR, A, SD, SD, SU, PB, SL, keys::PAD_X] {
        drive.press(key).wait(60);
        let told = drive.stay.told();
        assert!(told.menu && told.stick == Stick::Hidden && told.hidden & (hold::A | hold::B | hold::X | hold::Y) == hold::A | hold::B | hold::X | hold::Y, "{key:#x}: {told:?}");
        assert_eq!(told.hidden & hold::LEFT, 0);
        drive.let_go(key).wait(300);
        assert!(drive.stay.is_inside());
    }
}

#[test]
fn on_a_pad_b_on_the_top_row_gives_the_stick_back_to_the_radio_menu() {
    let mut drive = Drive::on_a_pad();
    drive.press(L).wait(700).tap(&[SD, SR]).press(PB).wait(60).let_go(PB).wait(33);
    assert!(drive.stay.is_shown() && !drive.stay.is_inside());
    drive.wait(100);
    assert_eq!(drive.stay.told(), Told { hidden: hold::DOWN, menu: false, stick: Stick::NoDown });
    // Up, left and right are the game's now, and down goes in again, where one was.
    drive.tap(&[SU, SR]);
    assert!(!drive.stay.is_inside());
    drive.tap(&[SD]);
    assert_eq!((drive.stay.is_inside(), drive.at()), (true, Stop::Tab(SEARCH)));
    // B kept down from deep inside: out, and that B does not reach the game.
    drive.tap(&[SD]).press(PB).wait(800);
    assert!(!drive.stay.is_inside() && drive.stay.told().hidden & hold::B != 0);
    drive.wait(500);
    assert!(drive.stay.is_shown() && drive.stay.told().hidden & hold::B != 0);
    drive.let_go(PB).wait(60);
    assert_eq!(drive.stay.told().hidden & hold::B, 0);
}

#[test]
fn on_a_pad_a_thumb_that_slips_or_rolls_has_not_let_go() {
    let mut drive = Drive::on_a_pad();
    drive.press(L).wait(700).tap(&[SD, SR, SR, SD]);
    drive.let_go(L).wait(150).press(L).wait(500);
    assert_eq!((drive.stay.is_inside(), drive.at()), (true, Stop::Card(0)));
    // Askew on the D-pad, Left still down: no step.
    drive.tap(&[D, U]);
    assert_eq!(drive.at(), Stop::Card(0));
    // Rolled from Left over the corner on to Down: one step, and rolled back none.
    drive.press(D).wait(60).let_go(L).wait(200);
    assert_eq!((drive.stay.is_inside(), drive.at()), (true, Stop::Card(COLUMNS)));
    drive.press(L).wait(60).let_go(D).wait(800);
    assert_eq!((drive.stay.is_inside(), drive.at()), (true, Stop::Card(COLUMNS)));
    // Rolled in: Down that goes in is no second step when Left comes up.
    let mut drive = Drive::on_a_pad();
    drive.press(L).wait(700).press(D).wait(100).let_go(L).wait(200).press(L).wait(50).let_go(D).wait(500);
    assert_eq!((drive.stay.is_inside(), drive.at()), (true, Stop::Tab(HOME)));
    // While it is let go the stick is the camera's: it moves nothing.
    drive.let_go(L).wait(33).press(SR).wait(66).let_go(SR).press(L).wait(100);
    assert_eq!((drive.stay.is_inside(), drive.at()), (true, Stop::Tab(HOME)));
}

#[test]
fn on_the_stick_left_walks_on_and_a_right_after_a_push_is_a_press() {
    let (mut pad, start) = (Pad { holding: true, ..Pad::default() }, Instant::now());
    let left = |button| button == LEFT;
    assert_eq!((pad.update(&[LEFT], left, start), pad.update(&[], left, start + REPEAT_AFTER)), (vec![Did::Move(Way::Left)], vec![Did::Move(Way::Left)]));
    assert_eq!(pad.update(&[], left, start + 3 * HAND_BACK), [Did::Move(Way::Left)]);
    // Right and A on its heels, the stick still out: a step and a take, not the next track.
    let start = start + Duration::from_secs(5);
    assert_eq!(pad.update(&[RIGHT], |button| button == RIGHT, start), [Did::Move(Way::Right)]);
    assert_eq!(pad.update(&[Button::Take], |button| button == RIGHT || button == Button::Take, start + 2 * FRAME), []);
    // The stick moves on before A is quite let go: the take counts, and so does the step.
    assert_eq!(pad.update(&[DOWN], |button| button == DOWN || button == Button::Take, start + 5 * FRAME), [Did::Take, Did::Move(Way::Down)]);
    assert_eq!(pad.update(&[], |_| false, start + 7 * FRAME), []);
    // B held first, then the stick: the volume.
    let start = start + Duration::from_secs(5);
    assert_eq!(pad.update(&[Button::Back], |button| button == Button::Back, start), []);
    assert_eq!(pad.update(&[UP], |button| button == Button::Back || button == UP, start + 9 * FRAME), [Did::Volume(true)]);
    assert_eq!(pad.update(&[], |_| false, start + 12 * FRAME), []);
}
