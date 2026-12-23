//! The Spotify app on the game's phone, as the game sees it: a tile of ours on the phone's home grid, the
//! app that opens from it, the phone's buttons while it is open, and its page drawn over the glass. The
//! page itself is `glass`; the phone's side of the game is `larp::phone`.

use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::app::{App, Around};
use crate::config::{self, Config, Hold};
use crate::covers::Covers;
use crate::glass::{self, Did, Glass, Pane, Place, Press, Quad};
use crate::inside::{Closed, Inside, Ways};
use crate::keys::{self, Keyboard};
use crate::larp::phone as game;
use crate::library::Library;
use crate::paint::Canvas;
use crate::remote::View;
use crate::screen::{self, Look};
use crate::soloist::Now;
use crate::{folder, guard, plugin, vicehook};

#[path = "phone_rest.rs"]
mod rest;

/// The tile's name for VISE, and what the phone writes under it.
const TILE: &str = "spotify_radio";
const LABEL: &str = "Spotify";
const ICON: u32 = 192;
const ICON_NAME: &str = "spotify_radio_phone_icon";
/// Until the tile is taken it is asked for again this often.
const ASK_EVERY: Duration = Duration::from_secs(2);
const SAID_FOR: Duration = Duration::from_millis(2200);
/// Debug: the places are read from the settings file again this often, to be set while the game runs.
const READ_EVERY: Duration = Duration::from_millis(500);
/// Nothing of ours is laid on the phone, and the game is not asked where it is, until it has been up for
/// this long: the hand is still bringing it up, and the one crash of the game seen with this app was in
/// that moment.
const SETTLE: Duration = Duration::from_secs(1);
/// A glass that is not found for less than this long is taken to be where it was last found.
const LOST_FOR: Duration = Duration::from_millis(400);
/// Trying `phone_hold = press`: the whole keyboard is kept from the game for this long after one of the
/// phone's buttons was last seen down.
const PRESS_HOLDS: Duration = Duration::from_millis(250);
/// Back counts as down for this long after it was last seen down.
const BACK_LINGERS: Duration = Duration::from_millis(350);
/// Debug: a phone that is in the hand for this long while VISE does not call it up is written down.
const NOT_CALLED_UP: Duration = Duration::from_millis(2500);
/// After Back the home screen's tiles are back in its list and the game has its focus on the first of them:
/// the focus is walked back to our tile with the game's own actions, for this long at most and with this
/// many presses at most. The tiles stand four to a row.
const REFOCUS_FOR: Duration = Duration::from_millis(2500);
const REFOCUS_PRESSES: u32 = 14;
/// Turns the game is given to say where its focus is, once the tiles are back (it puts it on the first of
/// them a turn or two later): until then VISE still names our tile, and that is not believed.
const REFOCUS_RESTS: u32 = 6;
const ACROSS: i32 = 4;

/// The walk of the home screen's focus back to our tile: since when, the slot of our tile, the slot the
/// focus is taken to be on, how many presses went out, how many turns to rest, and how many turns the
/// game's word on where the focus is was waited for.
#[derive(Debug, Clone, Copy)]
struct Refocus {
    since: Instant,
    to: i32,
    at: i32,
    presses: u32,
    rest: u32,
    waited: u32,
    /// Turns so far; the game has named another tile than ours since the tiles came back; and whether the
    /// name under the tiles showed, to be shown again at the walk's end.
    turns: u32,
    told: bool,
    left: Closed,
}

/// Which way the focus goes from `at` to reach `to` (0 up, 1 down, 2 left, 3 right), and where that takes it.
pub fn toward(at: i32, to: i32) -> Option<(usize, i32)> {
    let ((row, column), (to_row, to_column)) = ((at / ACROSS, at % ACROSS), (to / ACROSS, to % ACROSS));
    if at < 0 || to < 0 || at == to {
        None
    } else if row > to_row {
        Some((0, at - ACROSS))
    } else if row < to_row {
        // The last row may be short: the game then goes to its last tile.
        Some((1, (at + ACROSS).min(to.max(to_row * ACROSS))))
    } else if column > to_column {
        Some((2, at - 1))
    } else {
        Some((3, at + 1))
    }
}

/// The phone as the game's model of it.
const PHONE_MODEL: u64 = 0x27FF_07A6_69B1_98F4;
const BACKSPACE: u32 = 0x08;
const KEY_R: u32 = 0x52;
/// The keys that take, and those that go back, beside the pad's A and B (which arrive as Enter and Escape).
/// On the keyboard the game's own phone takes with Shift on foot and with Space in a car, and leaves with R.
const TAKES: [u32; 3] = [keys::ENTER, keys::SPACE, keys::SHIFT];
const BACKS: [u32; 3] = [keys::ESCAPE, BACKSPACE, KEY_R];
/// On foot the game's own exit from the phone is the crouch key (VODKA 0.9.1 sends the keyboard as the game's
/// actions, and the pad's B is crouch there): Ctrl goes back in the app as well, and is kept from the game.
const CTRLS: [u32; 3] = [0x11, 0xA2, 0xA3];

/// The key the phone's home screen opens its Reminders with: held back while the app is open over it.
const KEY_X: u32 = 0x58;
const BLOCKED_ON_FOOT: [u32; 16] = [KEY_X, keys::LEFT, keys::UP, keys::RIGHT, keys::DOWN, keys::ENTER, keys::SPACE, keys::ESCAPE, BACKSPACE, KEY_R, keys::SHIFT, 0xA0, 0xA1, 0x11, 0xA2, 0xA3];

/// Whether `key` goes back in the app: Ctrl only on foot (at the wheel it is the horn's).
fn goes_back(key: u32, in_car: bool) -> bool {
    BACKS.contains(&key) || (!in_car && CTRLS.contains(&key))
}
/// Kept from the game while the app is open, with the pad's d-pad, A and B.
const BLOCKED: [u32; 13] = [KEY_X, keys::LEFT, keys::UP, keys::RIGHT, keys::DOWN, keys::ENTER, keys::SPACE, keys::ESCAPE, BACKSPACE, KEY_R, keys::SHIFT, 0xA0, 0xA1];

/// Debug, with the card: how far from the phone's middle the marks along its axes are, in metres, and
/// how often a line about them is written.
const REACH: f32 = 0.05;
const PROBE_EVERY: Duration = Duration::from_secs(1);
/// The phone's middle in white, then a mark along each of its axes (red, green, blue), the far side darker.
const MARKS: [([f32; 3], [u8; 4]); 7] = [
    ([0.0, 0.0, 0.0], [255, 255, 255, 255]),
    ([REACH, 0.0, 0.0], [255, 0, 0, 255]),
    ([-REACH, 0.0, 0.0], [110, 0, 0, 255]),
    ([0.0, REACH, 0.0], [0, 255, 0, 255]),
    ([0.0, -REACH, 0.0], [0, 110, 0, 255]),
    ([0.0, 0.0, REACH], [0, 120, 255, 255]),
    ([0.0, 0.0, -REACH], [0, 50, 120, 255]),
];

/// What of the settings can be set while the game runs, in debug.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Tuning {
    car: Place,
    foot: Place,
    card: bool,
    track: bool,
    pane: Pane,
    hold: Hold,
    guard: bool,
    disable: bool,
    gauge: bool,
    lead: f32,
    order: i32,
    rt: i32,
    trace: bool,
    fade: f32,
    inside: bool,
    ways: Ways,
    nav: u32,
    prompts: bool,
}

impl Tuning {
    fn of(config: &Config) -> Tuning {
        Tuning { car: config.phone_car, foot: config.phone_foot, card: config.debug && config.phone_card, track: config.phone_track, pane: config.phone_pane, hold: config.phone_hold, guard: config.phone_guard, disable: config.phone_disable, gauge: config.debug && config.phone_gauge, lead: config.phone_lead, order: if config.debug { config.phone_order } else { -1 }, rt: if config.debug { config.phone_rt } else { 0 }, trace: config.debug && config.phone_trace, fade: config.phone_fade, inside: config.phone_inside, ways: if config.debug { Ways { hide: config.phone_hide, top: config.phone_top, poke: config.phone_poke, debug: true } } else { Ways { hide: crate::inside::AS_IT_COMES, top: 54, poke: [0; 5], debug: false } }, nav: config.phone_nav, prompts: config.phone_prompts }
    }
}

/// Where the glass is right now, from where the phone itself is: None when the player holds nothing, a
/// corner of the glass is off the screen, or the phone is too small to be the one held up to the eyes.
fn followed(pane: Pane, shape: f32) -> Option<Quad> {
    let (phone, _) = game::in_hands().into_iter().find(|(entity, _)| *entity != [0; 2])?;
    let corners = pane.corners().map(|corner| game::on_screen(phone, corner));
    Quad::from_corners([corners[0]?, corners[1]?, corners[2]?, corners[3]?], shape)
}

/// A place the game gave that is older than this is not built on.
const STALE: u64 = 150_000;
/// A page taken away because the glass moved too fast goes in this long, and comes back in this long once
/// the glass has been steady for `STEADY`.
const FADE_OUT: f32 = 0.07;
const FADE_IN: f32 = 0.22;
const STEADY: Duration = Duration::from_millis(120);

/// How fast the glass moves on the screen: its fastest corner, in heights of the screen a second.
pub fn speed(now: ([[f32; 2]; 4], u64), before: Option<([[f32; 2]; 4], u64)>, shape: f32) -> f32 {
    let Some((before, at)) = before.filter(|(_, at)| now.1 > *at && now.1 - *at < STALE) else {
        return 0.0;
    };
    let seconds = (now.1 - at) as f32 / 1e6;
    now.0.iter().zip(&before).map(|(here, there)| ((here[0] - there[0]) * shape).hypot(here[1] - there[1])).fold(0.0, f32::max) / seconds
}

/// How much of the page shows (0 to 1) a turn later: it goes quickly while the glass moves faster than
/// `limit`, and comes back when the glass has been steady for a moment. `limit` 0: it always shows.
pub fn faded(shows: f32, fast: bool, steady_for: Duration, turn: f32, limit: f32) -> f32 {
    if limit <= 0.0 {
        1.0
    } else if fast {
        (shows - turn / FADE_OUT).max(0.0)
    } else if steady_for >= STEADY {
        (shows + turn / FADE_IN).min(1.0)
    } else {
        shows
    }
}

/// Where the glass will be `lead` turns after `now`, going on as it went from `before` to `now` (each with
/// the time it was read at, in microseconds).
pub fn led(now: ([[f32; 2]; 4], u64), before: Option<([[f32; 2]; 4], u64)>, lead: f32) -> [[f32; 2]; 4] {
    let Some((before, at)) = before.filter(|(_, at)| now.1 > *at && now.1 - *at < STALE) else {
        return now.0;
    };
    let _ = at;
    let mut ahead = now.0;
    for (corner, (here, there)) in ahead.iter_mut().zip(now.0.iter().zip(&before)) {
        *corner = [here[0] + (here[0] - there[0]) * lead, here[1] + (here[1] - there[1]) * lead];
    }
    ahead
}

/// What is laid on the glass.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Shown {
    Page,
    Card,
    Gauge,
}

/// How the phone is held, which is where its glass is on the screen.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Pose {
    Car,
    Foot,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum Stage {
    /// The app is not open.
    #[default]
    Away,
    Open,
    /// Left with Back: nothing is shown, and the buttons are still kept from the game until Back is let
    /// go, so that the same press does not put the phone away.
    Leaving,
}

/// What a frame shows of the phone.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Seen {
    /// The phone is up.
    pub phone: bool,
    /// A call rings or is on.
    pub call: bool,
    /// Our tile was opened.
    pub launched: bool,
    /// A button that goes back is down.
    pub back_down: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Why {
    Back,
    PutAway,
    Call,
}

/// What a frame comes to.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Step {
    pub opened: bool,
    pub closed: Option<Why>,
    /// The phone's buttons are kept from the game this frame.
    pub block: bool,
    /// The page is drawn this frame.
    pub shown: bool,
}

/// Whether the app is open, frame by frame.
#[derive(Debug, Default)]
pub struct Life {
    pub stage: Stage,
}

impl Life {
    /// `leave`: Back was pressed with nothing open in the app.
    pub fn step(&mut self, seen: Seen, leave: bool) -> Step {
        match self.stage {
            Stage::Away if seen.launched && seen.phone && !seen.call => {
                self.stage = Stage::Open;
                Step { opened: true, block: true, shown: true, ..Step::default() }
            }
            Stage::Away => Step::default(),
            // The phone put away or taken by a call ends the app at once, whatever was pressed.
            Stage::Open | Stage::Leaving if !seen.phone || seen.call => {
                let closed = (self.stage == Stage::Open).then_some(if seen.phone { Why::Call } else { Why::PutAway });
                self.stage = Stage::Away;
                Step { closed, ..Step::default() }
            }
            Stage::Open if leave => {
                self.stage = Stage::Leaving;
                Step { closed: Some(Why::Back), block: true, ..Step::default() }
            }
            Stage::Open => Step { block: true, shown: true, ..Step::default() },
            Stage::Leaving if seen.back_down => Step { block: true, ..Step::default() },
            Stage::Leaving => {
                self.stage = Stage::Away;
                Step::default()
            }
        }
    }
}

/// Debug: what the log is told about the phone's buttons and what the game makes of them.
#[derive(Default)]
struct Facts {
    /// The game's actions that were pressed at the last frame, in its control sets 0, 1 and 2.
    actions: [u32; 3],
    /// Since the last line about them: frames, when the last turn of ours began, the time between two
    /// turns and the time from a turn's beginning to the asking for the hold, summed and at worst
    /// (microseconds).
    frames: u64,
    turn_at: u64,
    turns: (u64, u64),
    gaps: (u64, u64),
    /// Back was down on the keyboard itself at the last frame.
    back_held: bool,
    /// When Back last left the app.
    left_at: Option<Instant>,
    /// Since when the phone is in the hand while VISE does not call it up, and whether that was said.
    in_hand: Option<(Instant, bool)>,
}

/// The time for a line of facts: seconds since the plugin started, to the millisecond.
fn stamp() -> String {
    format!("t={:.3}", plugin::micros() as f64 / 1e6)
}

pub struct Phone {
    /// None when nothing can be painted (the PC has none of the fonts): no tile is asked for then.
    glass: Option<Glass>,
    icon: Option<game::Picture>,
    tile: Option<u32>,
    asked_at: Option<Instant>,
    life: Life,
    /// Where the listener is in the app.
    app: App,
    /// The player's side of Spotify as it was last told: shuffle and repeat, the queue, the devices.
    player: Arc<View>,
    /// The press that opened the app was let go: until then nothing is taken.
    armed: bool,
    /// The pictures the game holds of the glass's layers, and which painting of each it has.
    pictures: [Option<(game::Picture, u32)>; 3],
    /// What was just done, said on the page until then.
    said: Option<(String, Instant)>,
    /// The phone was up at the last frame, and since when.
    up: bool,
    up_since: Option<Instant>,
    /// Where the glass was last found by following the phone, and when.
    last: Option<(Quad, Instant)>,
    /// When one of the phone's buttons was last seen down with the app open, and when Back was.
    pressed_at: Option<Instant>,
    back_at: Option<Instant>,
    /// How the page was last drawn: the pose, and whether it followed the phone.
    drawn_as: Option<(Pose, bool)>,
    /// Debug: the places and the card as the settings file has them now.
    read: Option<Tuning>,
    read_at: Option<Instant>,
    probed_at: Option<Instant>,
    facts: Facts,
    /// The glass's corners as the game gave them at the turn before this one, and when.
    before: Option<([[f32; 2]; 4], u64)>,
    /// Debug: the file every turn's places go to, and when the render targets were last written down.
    trace: Option<std::io::BufWriter<std::fs::File>>,
    targets_at: Option<Instant>,
    walled_at: Option<Instant>,
    walls: u32,
    /// The page as the phone's own screen shows it, while the app is open that way.
    inside: Option<Inside>,
    /// The phone was not found on the screen at the last turn, with nothing drawn for it: said once.
    unseen: bool,
    /// The way of the render-target tries at the last turn: what a way changed is put back when it is left.
    way: i32,
    /// Debug: the field tried with `phone_poke` and what it had; the home screen's words as last written
    /// down, and when they were last looked at.
    poked: Option<([u64; 5], u64)>,
    /// The slot our tile has on the home screen (as VISE said when the app was opened from it), and the walk
    /// of the home's focus back to it after Back.
    slot: i32,
    refocus: Option<Refocus>,
    /// The prompts of ours the game lists while the app is open.
    prompts: Vec<u32>,
    home_said: Vec<u64>,
    home_looked_at: Option<Instant>,
    /// How much of the page shows (it is taken away while the glass moves too fast to follow), since when
    /// the glass is steady, and when the last turn was.
    shows: f32,
    steady_since: Option<Instant>,
    turned_at: Option<Instant>,
}

impl Phone {
    pub fn new(covers: Arc<Covers>) -> Phone {
        let glass = Glass::new(covers);
        if glass.is_none() {
            vicehook::log("Spotify: phone: none of the fonts we draw with is on this PC: no app on the phone");
        }
        Phone { glass, icon: None, tile: None, asked_at: None, life: Life::default(), app: App::default(), player: Arc::default(), armed: false, pictures: [None; 3], said: None, up: false, up_since: None, last: None, pressed_at: None, back_at: None, drawn_as: None, read: None, read_at: None, probed_at: None, facts: Facts::default(), before: None, trace: None, targets_at: None, walled_at: None, walls: 0, inside: None, unseen: false, way: 0, poked: None, slot: -1, refocus: None, prompts: Vec::new(), home_said: Vec::new(), home_looked_at: None, shows: 1.0, steady_since: None, turned_at: None }
    }

    pub fn is_open(&self) -> bool {
        self.life.stage != Stage::Away
    }

    /// What was just done is said on the page for a moment.
    pub fn say(&mut self, text: String) {
        self.said = Some((text, Instant::now() + SAID_FOR));
    }

    /// The player's side of Spotify for this frame: what the page of what plays shows.
    pub fn set_player(&mut self, view: Arc<View>) {
        self.player = view;
    }

    /// The page of what plays is up on the phone: its line of the device opens the devices, so they are
    /// asked for from then on (asked only once that list is in view, the line would never have one to open).
    pub fn on_devices(&self) -> bool {
        self.is_open() && self.app.player.is_some()
    }

    /// The plugin is going: the home screen gets back what the app took of it.
    pub fn leave(&mut self) {
        for prompt in self.prompts.drain(..) {
            game::prompt_gone(prompt);
        }
        if let Some(inside) = self.inside.take() {
            inside.close(game::is_up().unwrap_or(false), false);
        }
        if let Some(walk) = self.refocus.take() {
            walk.left.show_name();
        }
    }

    /// The tile is asked for until VISE has taken it; it lands on the grid when the phone next comes up.
    fn ask_for_tile(&mut self) {
        if self.tile.is_some() || self.asked_at.is_some_and(|at| at.elapsed() < ASK_EVERY) {
            return;
        }
        let first = self.asked_at.replace(Instant::now()).is_none();
        if self.icon.is_none() {
            // The station's own sign, round as the phone's icons are.
            let mut icon = Canvas::new(ICON, ICON);
            screen::draw_logo(&mut icon, 0.0, 0.0, ICON as f32);
            self.icon = game::Picture::set(ICON_NAME, ICON, ICON, &icon.pixels);
        }
        match self.icon.and_then(|icon| game::add_tile(TILE, LABEL, icon)) {
            Some((id, status)) => {
                self.tile = Some(id);
                vicehook::log(&format!("Spotify: phone: the tile is asked for (number {id}{}): it is on the phone's home screen when the phone next comes up", if status == game::NOT_NOW { ", the phone is down" } else { "" }));
            }
            None if first => vicehook::log("Spotify: phone: no tile yet (VISE's phone is not ready, or it is older than 0.9): asking again"),
            None => {}
        }
    }

    /// Where the glass is for each pose, and whether the card is shown: as the game started with, or in
    /// debug as the settings file says now.
    fn tuning(&mut self, config: &Config) -> Tuning {
        if !config.debug {
            return Tuning::of(config);
        }
        if self.read_at.is_none_or(|at| at.elapsed() >= READ_EVERY) {
            self.read_at = Some(Instant::now());
            let (now, _) = Config::load(&folder::plugin().join(config::FILE));
            let read = Tuning { card: now.phone_card, ..Tuning::of(&now) };
            if self.read.is_some_and(|before| before != read) {
                vicehook::log(&format!("Spotify: phone: debug: phone_car = {}, phone_foot = {}, card {}, track {}, hold {:?}, guard {}, disable {}, phone_pane = {}", read.car.written(), read.foot.written(), read.card, read.track, read.hold, read.guard, read.disable, read.pane.written()));
            }
            self.read = Some(read);
        }
        self.read.unwrap_or(Tuning::of(config))
    }

    /// Debug, with the card: marks on the screen where the game says the thing in the player's hand is,
    /// and a line in the log about it each second. From a picture of the marks over the phone, where the
    /// glass is on the phone (`phone_pane`) is worked out.
    fn probe(&mut self, shape: f32) {
        let hands = game::in_hands();
        let phone = hands.iter().map(|(entity, _)| *entity).find(|entity| *entity != [0; 2]).unwrap_or_default();
        let points = MARKS.map(|(offset, _)| game::on_screen(phone, offset));
        if let Some((picture, _)) = self.pictures[glass::PIECES_LAYER] {
            for ((_, colour), point) in MARKS.iter().zip(&points) {
                if let Some(point) = point {
                    game::draw(picture, *point, [0.006, 0.006 * shape], 0.0, *colour, glass::block_part());
                }
            }
        }
        if self.probed_at.is_none_or(|at| at.elapsed() >= PROBE_EVERY) {
            self.probed_at = Some(Instant::now());
            let (pitch, first_person) = game::camera();
            let hand = |(entity, model): (game::Entity, u64)| format!("{:x}:{:x} model {model:08x}", entity[0], entity[1]);
            let at = |point: Option<[f32; 2]>| point.map_or("off".to_string(), |[x, y]| format!("{x:.4} {y:.4}"));
            vicehook::log(&format!("Spotify: phone: probe: the camera looks {pitch:.1} up, first person {first_person}; right hand {}, left hand {}, held {}; on the screen: middle {}; x {} and {}; y {} and {}; z {} and {}", hand(hands[0]), hand(hands[1]), hand(hands[2]), at(points[0]), at(points[1]), at(points[2]), at(points[3]), at(points[4]), at(points[5]), at(points[6])));
        }
    }

    /// Debug: the facts of this frame for the log: what the game's actions are, whether Back is down on
    /// the keyboard itself, and a phone that is in the hand while VISE does not call it up.
    fn note(&mut self, up: bool, held_back: bool) {
        let in_hand = game::in_hands()[0].1 == PHONE_MODEL;
        match (in_hand && !up, self.facts.in_hand) {
            (true, None) => self.facts.in_hand = Some((Instant::now(), false)),
            (true, Some((since, false))) if since.elapsed() >= NOT_CALLED_UP => {
                self.facts.in_hand = Some((since, true));
                vicehook::log(&format!("Spotify: phone: facts: {}: the phone is in the hand and VISE does not call it up; VISE: {}; registered with the game's UI: {}", stamp(), game::screen().map_or("says nothing".to_string(), |screen| screen.written()), game::registered().iter().map(|(name, class, _)| format!("{name:08x}/{class:08x}")).collect::<Vec<_>>().join(" ")));
            }
            (false, Some((_, said))) => {
                self.facts.in_hand = None;
                if said {
                    vicehook::log(&format!("Spotify: phone: facts: {}: that phone is {}", stamp(), if up { "called up now" } else { "out of the hand" }));
                }
            }
            _ => {}
        }
        if !up && !in_hand && self.life.stage == Stage::Away {
            return;
        }
        let actions = [0u64, 1, 2].map(game::actions);
        if actions != self.facts.actions {
            self.facts.actions = actions;
            vicehook::log(&format!("Spotify: phone: facts: {}: the game's actions: set 0: {}; set 1: {}; set 2: {} ({:?}, {})", stamp(), game::action_names(actions[0]), game::action_names(actions[1]), game::action_names(actions[2]), self.life.stage, if held_back { "held back" } else { "not held back" }));
        }
        let back_held = BACKS.iter().any(|key| guard::is_down(*key));
        if back_held != self.facts.back_held {
            self.facts.back_held = back_held;
            vicehook::log(&format!("Spotify: phone: facts: {}: Back is {} on the keyboard ({:?}, {})", stamp(), if back_held { "down" } else { "up" }, self.life.stage, if held_back { "held back" } else { "not held back" }));
        }
    }

    /// Debug, with the phone up: a field of something registered with the game's UI is written as
    /// `phone_poke` says (and put back when another is tried), and the home screen's own words are written
    /// down whenever they change (the clock's and the temperature aside).
    fn tried(&mut self, poke: [u64; 5]) {
        if self.poked.map(|(poke, _)| poke) != Some(poke).filter(|poke| poke != &[0; 5]) {
            if let Some(([name, at, size, _, inner], before)) = self.poked.take() {
                if size != 0 {
                    let _ = game::poke_deep(name as u32, at, size, before, inner.checked_sub(1));
                }
            }
            if poke != [0; 5] {
                let [name, at, size, value, inner] = poke;
                let before = game::poke_deep(name as u32, at, size, value, inner.checked_sub(1));
                vicehook::log(&format!("Spotify: phone: tried: {size} bytes at {at:x} of {name:x}{} are {value:x}: {before:x?}", inner.checked_sub(1).map_or(String::new(), |inner| format!(", {inner:x} into what that points to,"))));
                self.poked = Some((poke, before.unwrap_or(0)));
            }
        }
        if self.home_looked_at.is_none_or(|at| at.elapsed() >= Duration::from_millis(300)) {
            self.home_looked_at = Some(Instant::now());
            let words = game::home().map(|home| game::home_words(home, 22)).unwrap_or_default();
            let mut told = words.clone();
            for word in [15, 16] {
                if let Some(word) = told.get_mut(word) {
                    *word = 0;
                }
            }
            if told != self.home_said {
                self.home_said = told;
                vicehook::log(&format!("Spotify: phone: home: {}; VISE: {}", if words.is_empty() { "none registered".to_string() } else { words.iter().skip(6).map(|word| format!("{word:x}")).collect::<Vec<_>>().join(" ") }, game::screen().map_or("says nothing".to_string(), |screen| screen.written())));
            }
        }
    }

    /// Debug: how the turns of ours ran since the last such line, and what the guard did.
    fn timing(&mut self, why: &str) {
        let facts = &mut self.facts;
        let frames = facts.frames.max(1);
        let (asked, worst) = guard::told();
        vicehook::log(&format!("Spotify: phone: facts: {}: {why}: over {} frames a turn of ours came every {:.1} ms (at worst {:.1}), and the hold was asked for {:.2} ms into it (at worst {:.2}); the guard asked {asked} times, at worst {worst:.2} ms apart with a button down; VISE: {}", stamp(), facts.frames, facts.turns.0 as f64 / frames as f64 / 1000.0, facts.turns.1 as f64 / 1000.0, facts.gaps.0 as f64 / frames as f64 / 1000.0, facts.gaps.1 as f64 / 1000.0, game::screen().map_or("says nothing".to_string(), |screen| screen.written())));
        (facts.frames, facts.turns, facts.gaps) = (0, (0, 0), (0, 0));
    }

    /// One frame of the game. Gives what the listener asked of the station with the phone's buttons.
    pub fn frame(&mut self, keyboard: &Keyboard, config: &Config, library: &Library, now: &Now, look: Look, tuned: bool) -> Vec<Did> {
        if self.glass.is_none() {
            return Vec::new();
        }
        self.ask_for_tile();
        // While the phone is put away its page is let go, and had back as the phone comes up.
        self.rest();
        let up = game::is_up().unwrap_or(false);
        if up != self.up {
            self.up = up;
            self.up_since = up.then(Instant::now);
            self.last = None;
            vicehook::log(if up { "Spotify: phone: the phone is up" } else { "Spotify: phone: the phone is put away" });
            if config.debug {
                let after = self.facts.left_at.filter(|at| !up && at.elapsed() < Duration::from_secs(5)).map_or(String::new(), |at| format!(", {} ms after Back left the app", at.elapsed().as_millis()));
                self.timing(&format!("the phone is {}{after}", if up { "up" } else { "put away" }));
            }
        }
        let launched = self.tile.is_some_and(game::opened);
        let at_wheel = up && game::in_vehicle();
        // Back counts as down for a moment after it was last seen down: the game reads the keys at another
        // moment than this does, and a Back that left the app also put the phone away now and then.
        if BACKS.iter().chain(&CTRLS).any(|key| goes_back(*key, at_wheel) && keyboard.is_down(*key)) || (self.life.stage == Stage::Open && keyboard.fresh().iter().any(|key| goes_back(*key, at_wheel))) {
            self.back_at = Some(Instant::now());
        }
        let seen = Seen { phone: up, call: up && game::call_live(), launched, back_down: self.back_at.is_some_and(|at| at.elapsed() < BACK_LINGERS) };

        let (mut asked, mut leave) = (Vec::new(), false);
        if self.life.stage == Stage::Open {
            self.armed |= !TAKES.iter().any(|key| keyboard.is_down(*key));
            let ups_and_downs = keyboard.pressed().iter().filter_map(|key| match *key {
                keys::UP => Some(Press::Up),
                keys::DOWN => Some(Press::Down),
                _ => None,
            });
            let rest = keyboard.fresh().iter().filter_map(|key| match *key {
                keys::LEFT => Some(Press::Left),
                keys::RIGHT => Some(Press::Right),
                key if goes_back(key, at_wheel) => Some(Press::Back),
                _ => None,
            });
            let player = self.player.clone();
            let around = Around { library, player: &player, playing: !now.uri.is_empty() };
            // The button that takes is followed for as long as it is down: kept down on a song, it queues the song.
            let taking = self.armed && TAKES.iter().any(|key| keyboard.is_down(*key));
            let took = self.armed && keyboard.fresh().iter().any(|key| TAKES.contains(key));
            let mut presses = ups_and_downs.chain(rest).collect::<Vec<_>>();
            presses.dedup_by(|one, other| *one == Press::Back && *other == Press::Back);
            let mut done: Vec<(Option<Press>, Did)> = presses.into_iter().map(|press| (Some(press), self.app.press(press, &around))).collect();
            done.push((None, self.app.take_button(taking, Instant::now(), &around)));
            for (press, did) in done {
                if config.debug && (press.is_some() || took || did != Did::Nothing) {
                    vicehook::log(&format!("Spotify: phone: {}: {}, {did:?}", press.map_or("Take".to_string(), |press| format!("{press:?}")), self.app.place(&around)));
                }
                if config.debug && press == Some(Press::Back) {
                    self.timing("Back pressed in the app");
                }
                match did {
                    Did::Leave => leave = true,
                    Did::Nothing => {}
                    did => asked.push(did),
                }
            }
        }

        let step = self.life.step(seen, leave);
        if leave {
            self.facts.left_at = Some(Instant::now());
        }
        // Asked only while there is something to lay on the glass.
        let in_car = at_wheel;
        let pose = if in_car { Pose::Car } else { Pose::Foot };
        if step.opened {
            self.app.opened();
            self.armed = false;
            self.said = None;
            self.drawn_as = None;
            (self.shows, self.steady_since) = (1.0, None);
            // Where our tile is on the home screen: the focus is on it, since it was opened from there.
            self.slot = game::screen().filter(|screen| Some(screen.focus_tile) == self.tile).map_or(-1, |screen| screen.focus_slot);
            self.refocus = None;
            let claimed = self.tile.and_then(|tile| game::claim(tile, true, LABEL));
            vicehook::log(&format!("Spotify: phone: the app is open (VISE answered the claim with {claimed:?})"));
        }
        if let Some(why) = step.closed {
            if let Some(tile) = self.tile {
                game::claim(tile, false, LABEL);
            }
            vicehook::log(match why {
                Why::Back => "Spotify: phone: the app is closed: back",
                Why::PutAway => "Spotify: phone: the app is closed: the phone was put away",
                Why::Call => "Spotify: phone: the app is closed: a call has the phone",
            });
        }
        let tuning = self.tuning(config);
        if config.debug && up {
            self.tried(tuning.ways.poke);
        } else if !up {
            (self.poked, self.home_looked_at) = (None, None);
            self.home_said.clear();
        }
        // The page inside the phone's own screen: given at the opening, kept while the app shows, and
        // everything put back the turn it no longer does.
        if step.opened && tuning.inside {
            // Where the home screen is: from the game's own table of what its scripts registered with the UI;
            // failing that, VISE says it in its log when it is asked for our tile again.
            let home = game::home().or_else(|| self.icon.and_then(|icon| game::add_tile(TILE, LABEL, icon)).and_then(|(tile, _)| game::home_of(tile)));
            match (&mut self.glass, home) {
                (Some(glass), Some(home)) => {
                    let sprites = glass.app_page(&self.app, library, &self.player, now, look, tuned, "");
                    self.inside = Inside::open(glass, &sprites, tuning.ways, home);
                    if self.inside.is_some() && tuning.prompts {
                        self.prompts = [("BACK", "INPUT_GAME_MENU_CANCEL"), ("SELECT", "INPUT_GAME_MENU_ACCEPT")].iter().filter_map(|(word, action)| game::prompt(word, action)).collect();
                        vicehook::log(&format!("Spotify: phone: prompts of ours in the game's list: {:?}", self.prompts));
                    }
                }
                _ => vicehook::log("Spotify: phone: inside: VISE did not say where the phone's home screen is: the page is laid over the picture"),
            }
        }
        if !step.shown {
            for prompt in self.prompts.drain(..) {
                game::prompt_gone(prompt);
            }
            if let Some(inside) = self.inside.take() {
                let walks = step.closed == Some(Why::Back) && self.slot > 0 && tuning.nav & 7 != 0;
                let left = inside.close(up, walks);
                if left.refilled && walks {
                    self.refocus = Some(Refocus { since: Instant::now(), to: self.slot, at: 0, presses: 0, rest: 0, waited: 0, turns: 0, told: false, left });
                }
            }
        } else if self.inside.is_some() {
            let said = self.said.as_ref().filter(|(_, until)| Instant::now() < *until).map(|(text, _)| text.clone()).unwrap_or_default();
            let kept = match (&mut self.glass, &mut self.inside) {
                (Some(glass), Some(inside)) => {
                    let sprites = glass.app_page(&self.app, library, &self.player, now, look, tuned, &said);
                    inside.keep(glass, &sprites, tuning.ways)
                }
                _ => false,
            };
            if !kept {
                if let Some(inside) = self.inside.take() {
                    inside.close(up, false);
                }
            }
        }
        if let Some(mut walk) = self.refocus.take() {
            let on = game::screen().map(|screen| (screen.focus_kind, screen.focus_tile, screen.focus_slot));
            let ours = matches!((on, self.tile), (Some((1, tile, _)), Some(ours)) if tile == ours);
            walk.turns += 1;
            walk.told |= !ours && on.is_some_and(|(kind, _, slot)| kind != 0 && slot >= 0);
            // Until the game has put its focus on the first tile, VISE still names ours: not believed at first.
            let sure = walk.told || walk.turns > REFOCUS_RESTS;
            let there = ours && sure;
            if !up || there || walk.since.elapsed() > REFOCUS_FOR || walk.presses > REFOCUS_PRESSES {
                if up {
                    walk.left.show_name();
                }
                vicehook::log(&format!("Spotify: phone: the home screen's focus is {} our tile (slot {}) after {} presses, {} turns and {} ms; VISE: {on:?}", if there { "back on" } else { "NOT on" }, walk.to, walk.presses, walk.turns, walk.since.elapsed().as_millis()));
            } else {
                // The listener's own presses are kept from the game until the focus is where it was.
                vicehook::keep_keys_from_game(if at_wheel { &BLOCKED } else { &BLOCKED_ON_FOOT });
                walk.left.keep_name_away();
                if !sure || walk.rest > 0 {
                    walk.rest = walk.rest.saturating_sub(1);
                } else if let Some((way, next)) = toward(if walk.presses == 0 { on.filter(|(kind, _, slot)| *kind != 0 && *slot >= 0).map_or(walk.at, |(_, _, slot)| slot) } else { walk.at }, walk.to) {
                    game::press_action(game::WALKS[usize::from(tuning.nav & 8 != 0)][way], tuning.nav & 7);
                    if config.debug {
                        vicehook::log(&format!("Spotify: phone: refocus: press {} ({}) from slot {} towards {}; VISE: {on:?}", walk.presses + 1, ["up", "down", "left", "right"][way], walk.at, walk.to));
                    }
                    (walk.at, walk.presses, walk.rest, walk.waited) = (next, walk.presses + 1, 1, 0);
                } else {
                    // Walked as far as reckoned: the game's own word decides, after a moment for it to come.
                    walk.waited += 1;
                    if walk.waited >= 6 {
                        (walk.at, walk.waited) = (on.map_or(0, |(_, _, slot)| slot.max(0)), 0);
                        if walk.at == walk.to {
                            walk.at = 0;
                        }
                    }
                }
                self.refocus = Some(walk);
            }
        }
        if step.block {
            // The phone's own buttons are kept from the game key by key, with the pad's d-pad, A and B. On foot
            // the whole keyboard as well.
            if BLOCKED.iter().any(|key| keyboard.is_down(*key)) {
                self.pressed_at = Some(Instant::now());
            }
            let pressing = self.pressed_at.is_some_and(|at| at.elapsed() < PRESS_HOLDS);
            // At the wheel the phone's own buttons key by key were enough in the game (R kept from it 16
            // times of 16), and the rest of the keyboard still drives the car.
            let hold = match tuning.hold {
                Hold::Auto if in_car => Hold::Keys,
                Hold::Auto => Hold::All,
                set => set,
            };
            if hold != Hold::Nothing {
                let whole = hold == Hold::All || (hold == Hold::Press && pressing);
                // On foot Ctrl is the game's exit from the phone: kept from it with the rest.
                let blocked: &'static [u32] = if in_car { &BLOCKED } else { &BLOCKED_ON_FOOT };
                vicehook::keep_keys_from_game(blocked);
                if whole {
                    vicehook::keep_input_from_game();
                }
                // The loader drops the hold at the start of each of its ticks: a thread of ours asks again
                // meanwhile, so that the runner does not read the keyboard in between.
                if tuning.guard {
                    guard::ask(blocked, whole);
                }
            }
            if tuning.disable {
                game::disable_leaving();
            }
            let (now, began) = (plugin::micros(), plugin::turn_began());
            let (turn, gap) = (if self.facts.turn_at == 0 { 0 } else { began.saturating_sub(self.facts.turn_at) }, now.saturating_sub(began));
            self.facts.frames += 1;
            self.facts.turn_at = began;
            self.facts.turns = (self.facts.turns.0 + turn, self.facts.turns.1.max(turn));
            self.facts.gaps = (self.facts.gaps.0 + gap, self.facts.gaps.1.max(gap));
        } else {
            self.facts.turn_at = 0;
        }
        if config.debug {
            self.note(up, step.block);
        }
        // Nothing of ours is laid on a phone that is still on its way up.
        let settled = self.up_since.is_some_and(|since| since.elapsed() >= SETTLE);
        if settled && ((step.shown && self.inside.is_none()) || ((tuning.card || tuning.gauge) && up && !step.shown)) {
            let shape = keys::game_shape();
            let fixed = if in_car { tuning.car } else { tuning.foot };
            let given = if tuning.track && tuning.pane.is_set() { followed(tuning.pane, shape) } else { None };
            // The place the game gives is where the phone was drawn last: the page is laid where it goes.
            let read_at = plugin::micros();
            let found = given.map(|quad| if tuning.lead == 0.0 { quad } else { Quad::from_corners(led((quad.corners, read_at), self.before, tuning.lead), shape).unwrap_or(quad) });
            if tuning.trace {
                self.traced(given.as_ref(), found.as_ref(), read_at, in_car, tuning);
            }
            // What cannot be followed is not shown beside the phone: the page goes while the glass is fast.
            let fast = given.is_some_and(|quad| tuning.fade > 0.0 && speed((quad.corners, read_at), self.before, shape) > tuning.fade);
            if fast {
                self.steady_since = None;
            } else if self.steady_since.is_none() {
                self.steady_since = Some(Instant::now());
            }
            let turn = self.turned_at.replace(Instant::now()).map_or(0.05, |at| at.elapsed().as_secs_f32().min(0.2));
            self.shows = faded(self.shows, fast, self.steady_since.map_or(Duration::ZERO, |since| since.elapsed()), turn, tuning.fade);
            self.before = given.map(|quad| (quad.corners, read_at));
            // Lost for a moment (a corner off the screen's edge for a frame), the glass is where it just was.
            if let Some(quad) = found {
                self.last = Some((quad, Instant::now()));
            }
            let tracked = found.or(self.last.filter(|(_, at)| tuning.track && at.elapsed() < LOST_FOR).map(|(quad, _)| quad));
            let quad = tracked.unwrap_or(Quad::of(fixed, shape));
            let pose_name = if in_car { "car" } else { "foot" };
            if self.drawn_as != Some((pose, tracked.is_some())) {
                self.drawn_as = Some((pose, tracked.is_some()));
                vicehook::log(&format!("Spotify: phone: drawn {}, {}, its corners (top left, top right, bottom right, bottom left) at {}", if in_car { "in a car" } else { "on foot" }, if tracked.is_some() { "following the phone" } else { "at the pose's set place" }, quad.written()));
            }
            let said = self.said.as_ref().filter(|(_, until)| Instant::now() < *until).map(|(text, _)| text.clone()).unwrap_or_default();
            // A place that follows the phone changes with every frame: the card does not say it.
            let label = if tracked.is_some() { format!("{pose_name}, following the phone") } else { format!("{pose_name} {}", fixed.written()) };
            let what = if step.shown { Shown::Page } else if tuning.gauge { Shown::Gauge } else { Shown::Card };
            let unseen = step.shown && tuning.track && tuning.pane.is_set() && tracked.is_none();
            if unseen != self.unseen {
                self.unseen = unseen;
                vicehook::log(if unseen { "Spotify: phone: the phone is not found on the screen: the page is not drawn (it is never laid beside the phone)" } else { "Spotify: phone: the phone is found again" });
            }
            if unseen {
                return asked;
            }
            if tuning.rt != self.way {
                // What the way before changed is put back.
                let phone = game::in_hands().into_iter().map(|(entity, _)| entity).find(|entity| *entity != [0; 2]).unwrap_or_default();
                match self.way {
                    3 => game::skip_default_target(phone, false),
                    4 => drop(game::wallpaper(None)),
                    _ => {}
                }
                vicehook::log(&format!("Spotify: phone: targets: way {} follows way {}", tuning.rt, self.way));
                self.way = tuning.rt;
            }
            if tuning.rt != 0 && !step.shown {
                if tuning.order >= 0 {
                    game::draw_order(tuning.order);
                }
                self.into_target(tuning.rt, &label);
                if tuning.order >= 0 {
                    game::draw_order(4);
                }
            } else {
                if tuning.order >= 0 {
                    game::draw_order(tuning.order);
                }
                self.draw(&quad, what, self.shows, &label, library, now, look, tuned, &said, config.debug);
                if tuning.order >= 0 {
                    game::draw_order(4);
                }
            }
            // The marks ask the game where the thing in the hand is, as following does: only when asked for.
            if tuning.card && tuning.track {
                self.probe(shape);
            }
        }
        asked
    }

    /// Debug: one line a turn in glass-trace.tsv: the time, how long the game's last frame took, the pose, the
    /// settings tried, where the phone's middle is and where it was last drawn, the glass's corners as the
    /// game gave them and as the page was laid.
    fn traced(&mut self, given: Option<&Quad>, laid: Option<&Quad>, at: u64, in_car: bool, tuning: Tuning) {
        use std::io::Write;
        if self.trace.is_none() {
            self.trace = std::fs::OpenOptions::new().create(true).append(true).open(folder::plugin().join("glass-trace.tsv")).ok().map(std::io::BufWriter::new);
        }
        let phone = game::in_hands().into_iter().map(|(entity, _)| entity).find(|entity| *entity != [0; 2]).unwrap_or_default();
        let point = |point: Option<[f32; 2]>| point.map_or("- -".to_string(), |[x, y]| format!("{x:.5} {y:.5}"));
        let corners = |quad: Option<&Quad>| quad.map_or("-".to_string(), |quad| quad.corners.iter().map(|[x, y]| format!("{x:.5} {y:.5}")).collect::<Vec<_>>().join(" "));
        let wall = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |since| since.as_secs_f64());
        let line = format!("{wall:.4}\t{at}\t{:.5}\t{}\t{} {} {}\t{}\t{}\t{}\t{}\n", game::frame_time(), if in_car { "car" } else { "foot" }, tuning.lead, tuning.order, tuning.rt, point(game::on_screen(phone, [0.0; 3])), point(game::last_drawn(phone, 0)), corners(given), corners(laid));
        if let Some(file) = &mut self.trace {
            let _ = file.write_all(line.as_bytes());
            let _ = file.flush();
        }
    }

    /// Debug: tries to have the game draw the card into the phone's own render target, and writes down what
    /// the game says of the phone's targets. `way` 1: only writes; 2: the first id the game gives; 100 and
    /// up: the id `way - 100`.
    fn into_target(&mut self, way: i32, label: &str) {
        let phone = game::in_hands().into_iter().map(|(entity, _)| entity).find(|entity| *entity != [0; 2]).unwrap_or_default();
        let targets = [0, 1, 2, 3].map(|number| game::render_target(phone, number));
        if self.targets_at.is_none_or(|at| at.elapsed() >= PROBE_EVERY) {
            self.targets_at = Some(Instant::now());
            vicehook::log(&format!("Spotify: phone: targets: way {way}: the phone {:x}:{:x}: (id, hash, ready) for numbers 0 to 3: {targets:x?}", phone[0], phone[1]));
        }
        let id = if way >= 100 { way - 100 } else { targets.iter().map(|(id, _, _)| *id).find(|id| *id > 0).unwrap_or(-1) };
        let Some(glass) = &mut self.glass else {
            return;
        };
        if way == 4 {
            // The home screen's wallpaper: a picture of ours, painted anew each second, to see whether it changes.
            if self.walled_at.is_none_or(|at| at.elapsed() >= PROBE_EVERY) {
                self.walled_at = Some(Instant::now());
                self.walls += 1;
                let canvas = glass.wall(&format!("wall {}", self.walls));
                let picture = game::Picture::set("spotify_radio_phone_wall", canvas.width, canvas.height, &canvas.pixels);
                let answer = game::wallpaper(picture);
                vicehook::log(&format!("Spotify: phone: targets: wallpaper {} given ({}), VISE answered {answer:?}", self.walls, picture.is_some()));
            }
            return;
        }
        if way < 2 || id < 0 {
            return;
        }
        if way == 3 {
            game::skip_default_target(phone, true);
        }
        glass.card(label);
        let layer = &glass.layers[glass::CARD_LAYER];
        if self.pictures[glass::CARD_LAYER].is_none_or(|(_, version)| version != layer.version) {
            self.pictures[glass::CARD_LAYER] = game::Picture::set(layer.name, layer.canvas.width, layer.canvas.height, &layer.canvas.pixels).map(|picture| (picture, layer.version));
        }
        if let Some((picture, _)) = self.pictures[glass::CARD_LAYER] {
            game::text_render_id(id);
            game::draw(picture, [0.5, 0.5], [1.0, 1.0], 0.0, [255, 255, 255, 255], [0.0, 0.0, 1.0, 1.0]);
            game::text_render_id(0);
        }
    }

    /// Has the game draw the page (or the card, or the gauge's marks) on the glass.
    #[allow(clippy::too_many_arguments)]
    fn draw(&mut self, quad: &Quad, what: Shown, shows: f32, label: &str, library: &Library, now: &Now, look: Look, tuned: bool, said: &str, debug: bool) {
        let Some(glass) = &mut self.glass else {
            return;
        };
        let sprites = match what {
            Shown::Card => glass.card(label),
            Shown::Gauge => glass::gauge(),
            // Laid over the game's picture, the page gets the dark border a display has along its edge.
            Shown::Page => glass.app_page(&self.app, library, &self.player, now, look, tuned, said).into_iter().chain(glass::rim()).collect(),
        };
        for (layer, held) in glass.layers.iter().zip(&mut self.pictures) {
            if layer.version != 0 && held.is_none_or(|(_, version)| version != layer.version) {
                let started = Instant::now();
                let picture = game::Picture::set(layer.name, layer.canvas.width, layer.canvas.height, &layer.canvas.pixels);
                if debug {
                    vicehook::log(&format!("Spotify: phone: {} of {} x {} given to the game in {:.1} ms: {}", layer.name, layer.canvas.width, layer.canvas.height, started.elapsed().as_secs_f64() * 1000.0, picture.is_some()));
                }
                if let Some(picture) = picture {
                    *held = Some((picture, layer.version));
                }
            }
        }
        for sprite in glass::laid(&sprites, quad) {
            let Some((picture, _)) = self.pictures[sprite.layer] else {
                continue;
            };
            let [red, green, blue, alpha] = sprite.color;
            game::draw(picture, sprite.centre, sprite.size, sprite.heading, [red, green, blue, (f32::from(alpha) * shows).round() as u8], sprite.part);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const UP: Seen = Seen { phone: true, call: false, launched: false, back_down: false };

    #[test]
    fn the_app_opens_from_its_tile_and_is_shown_until_it_is_left() {
        let mut life = Life::default();
        assert_eq!(life.step(UP, false), Step::default());
        // A launch with the phone down, or during a call, opens nothing.
        assert_eq!(life.step(Seen { phone: false, launched: true, ..UP }, false), Step::default());
        assert_eq!(life.step(Seen { call: true, launched: true, ..UP }, false), Step::default());
        assert_eq!(life.step(Seen { launched: true, ..UP }, false), Step { opened: true, block: true, shown: true, closed: None });
        assert_eq!(life.step(UP, false), Step { block: true, shown: true, ..Step::default() });
        assert_eq!(life.stage, Stage::Open);
    }

    #[test]
    fn back_closes_it_and_the_buttons_stay_ours_until_back_is_let_go() {
        let mut life = Life { stage: Stage::Open };
        let held = Seen { back_down: true, ..UP };
        assert_eq!(life.step(held, true), Step { closed: Some(Why::Back), block: true, ..Step::default() });
        assert_eq!((life.step(held, false), life.stage), (Step { block: true, ..Step::default() }, Stage::Leaving));
        // A tile opened meanwhile (it cannot be: the buttons are held back) opens nothing.
        assert_eq!(life.step(Seen { launched: true, ..held }, false), Step { block: true, ..Step::default() });
        assert_eq!((life.step(UP, false), life.stage), (Step::default(), Stage::Away));
        // And from there it opens again.
        assert!(life.step(Seen { launched: true, ..UP }, false).opened);
    }

    #[test]
    fn the_page_is_laid_ahead_of_a_moving_glass_and_goes_while_it_is_too_fast() {
        let at = |x: f32, y: f32| [[x, y], [x + 0.2, y], [x + 0.2, y + 0.6], [x, y + 0.6]];
        // A turn ago the glass was 0.01 further left: one turn ahead it is 0.01 further right, half a turn 0.005.
        let (now, before) = ((at(0.50, 0.2), 250_000), Some((at(0.49, 0.2), 200_000)));
        assert!((led(now, before, 1.0)[0][0] - 0.51).abs() < 1e-6 && (led(now, before, 0.5)[2][0] - 0.705).abs() < 1e-6 && led(now, before, 1.0)[0][1] == 0.2);
        // Nothing to go by (the first turn, or a place too old): where it is.
        assert_eq!((led(now, None, 1.0), led(now, Some((at(0.1, 0.2), 1)), 1.0), led(now, before, 0.0)), (now.0, now.0, now.0));
        // 0.01 of the width in 50 ms on a 16 to 9 screen: 0.356 heights a second.
        assert!((speed(now, before, 16.0 / 9.0) - 0.3556).abs() < 1e-3 && speed(now, None, 16.0 / 9.0) == 0.0);
        // Too fast: gone within two turns; steady again for a moment: back within five; no limit: always there.
        let turn = 0.05;
        let gone = faded(faded(1.0, true, Duration::ZERO, turn, 0.3), true, Duration::ZERO, turn, 0.3);
        assert_eq!((gone, faded(0.0, false, Duration::from_millis(50), turn, 0.3)), (0.0, 0.0));
        let back = (0..5).fold(0.0, |shows, _| faded(shows, false, Duration::from_millis(200), turn, 0.3));
        assert_eq!((back, faded(0.4, true, Duration::ZERO, turn, 0.0)), (1.0, 1.0));
        // The home's focus is walked down to our tile's row first, then along it; a short last row is reckoned with.
        assert_eq!((toward(0, 14), toward(4, 14), toward(8, 14), toward(12, 14), toward(13, 14), toward(14, 14)), (Some((1, 4)), Some((1, 8)), Some((1, 12)), Some((3, 13)), Some((3, 14)), None));
        assert_eq!((toward(3, 14), toward(11, 14), toward(15, 5), toward(6, 5), toward(-1, 3)), (Some((1, 7)), Some((1, 14)), Some((0, 11)), Some((2, 5)), None));
        // Ctrl goes back on foot only.
        assert!(goes_back(0x11, false) && !goes_back(0x11, true) && goes_back(KEY_R, true) && !goes_back(keys::SPACE, false));
    }

    #[test]
    fn the_homes_focus_is_walked_to_our_tile_by_rows_then_along_the_row() {
        // From the first tile to the fifteenth of a grid four across: three down, two right, and there.
        let (mut at, mut ways) = (0, Vec::new());
        while let Some((way, next)) = toward(at, 14) {
            ways.push(way);
            at = next;
        }
        assert_eq!((ways, at), (vec![1, 1, 1, 3, 3], 14));
        // From anywhere, every tile is reached in six presses at most, and the walk never leaves the grid.
        for (from, to) in (0..16).flat_map(|from| (0..16).map(move |to| (from, to))) {
            let (mut at, mut presses) = (from, 0);
            while let Some((_, next)) = toward(at, to) {
                assert!((0..16).contains(&next), "{from} to {to} went to {next}");
                (at, presses) = (next, presses + 1);
                assert!(presses <= 6, "{from} to {to} takes more than six presses");
            }
            assert_eq!(at, to);
        }
    }

    #[test]
    fn the_phone_put_away_or_a_call_closes_it_at_once() {
        let mut life = Life { stage: Stage::Open };
        assert_eq!(life.step(Seen { phone: false, ..UP }, false), Step { closed: Some(Why::PutAway), ..Step::default() });
        assert_eq!(life.stage, Stage::Away);
        let mut life = Life { stage: Stage::Open };
        assert_eq!(life.step(Seen { call: true, ..UP }, false), Step { closed: Some(Why::Call), ..Step::default() });
        assert_eq!(life.stage, Stage::Away);
        // Put away in the same frame as Back: put away, and nothing is held back any more.
        let mut life = Life { stage: Stage::Open };
        assert_eq!(life.step(Seen { phone: false, back_down: true, ..UP }, true), Step { closed: Some(Why::PutAway), ..Step::default() });
        // Put away while Back is still held after leaving: no second closing is told.
        let mut life = Life { stage: Stage::Leaving };
        assert_eq!((life.step(Seen { phone: false, back_down: true, ..UP }, false), life.stage), (Step::default(), Stage::Away));
    }
}
