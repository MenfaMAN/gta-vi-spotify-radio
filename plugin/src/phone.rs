//! The Spotify app on the game's phone, as the game sees it: a tile of ours on the phone's home grid, the
//! app that opens from it, the phone's buttons while it is open, and its page drawn over the glass. The
//! page itself is `glass`; the phone's side of the game is `larp::phone`.

use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::config::{self, Config, Hold};
use crate::covers::Covers;
use crate::glass::{self, Did, Glass, Nav, Pane, Place, Press, Quad};
use crate::keys::{self, Keyboard};
use crate::larp::phone as game;
use crate::library::Library;
use crate::paint::Canvas;
use crate::screen::{self, Look};
use crate::soloist::Now;
use crate::{folder, guard, plugin, vicehook};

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
/// The phone as the game's model of it.
const PHONE_MODEL: u64 = 0x27FF_07A6_69B1_98F4;
const BACKSPACE: u32 = 0x08;
const KEY_R: u32 = 0x52;
/// The keys that take, and those that go back, beside the pad's A and B (which arrive as Enter and Escape).
/// On the keyboard the game's own phone takes with Shift on foot and with Space in a car, and leaves with R.
const TAKES: [u32; 3] = [keys::ENTER, keys::SPACE, keys::SHIFT];
const BACKS: [u32; 3] = [keys::ESCAPE, BACKSPACE, KEY_R];
/// Kept from the game while the app is open, with the pad's d-pad, A and B.
const BLOCKED: [u32; 12] = [keys::LEFT, keys::UP, keys::RIGHT, keys::DOWN, keys::ENTER, keys::SPACE, keys::ESCAPE, BACKSPACE, KEY_R, keys::SHIFT, 0xA0, 0xA1];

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
}

impl Tuning {
    fn of(config: &Config) -> Tuning {
        Tuning { car: config.phone_car, foot: config.phone_foot, card: config.debug && config.phone_card, track: config.phone_track, pane: config.phone_pane, hold: config.phone_hold, guard: config.phone_guard, disable: config.phone_disable }
    }
}

/// Where the glass is right now, from where the phone itself is: None when the player holds nothing, a
/// corner of the glass is off the screen, or the phone is too small to be the one held up to the eyes.
fn followed(pane: Pane, shape: f32) -> Option<Quad> {
    let (phone, _) = game::in_hands().into_iter().find(|(entity, _)| *entity != [0; 2])?;
    let corners = pane.corners().map(|corner| game::on_screen(phone, corner));
    Quad::from_corners([corners[0]?, corners[1]?, corners[2]?, corners[3]?], shape)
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
    nav: Nav,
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
}

impl Phone {
    pub fn new(covers: Arc<Covers>) -> Phone {
        let glass = Glass::new(covers);
        if glass.is_none() {
            vicehook::log("Spotify: phone: none of the fonts we draw with is on this PC: no app on the phone");
        }
        Phone { glass, icon: None, tile: None, asked_at: None, life: Life::default(), nav: Nav::default(), armed: false, pictures: [None; 3], said: None, up: false, up_since: None, last: None, pressed_at: None, back_at: None, drawn_as: None, read: None, read_at: None, probed_at: None, facts: Facts::default() }
    }

    pub fn is_open(&self) -> bool {
        self.life.stage != Stage::Away
    }

    /// What was just done is said on the page for a moment.
    pub fn say(&mut self, text: String) {
        self.said = Some((text, Instant::now() + SAID_FOR));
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
                vicehook::log(&format!("Spotify: phone: facts: {}: the phone is in the hand and VISE does not call it up; VISE: {}", stamp(), game::screen().map_or("says nothing".to_string(), |screen| screen.written())));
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
        // Back counts as down for a moment after it was last seen down: the game reads the keys at another
        // moment than this does, and a Back that left the app also put the phone away now and then.
        if BACKS.iter().any(|key| keyboard.is_down(*key)) || (self.life.stage == Stage::Open && keyboard.fresh().iter().any(|key| BACKS.contains(key))) {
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
                key if TAKES.contains(&key) && self.armed => Some(Press::Take),
                key if BACKS.contains(&key) => Some(Press::Back),
                _ => None,
            });
            for press in ups_and_downs.chain(rest).collect::<Vec<_>>() {
                let did = self.nav.press(press, library);
                if config.debug {
                    vicehook::log(&format!("Spotify: phone: {press:?}: tab {}, {}, row {}, {did:?}", crate::glass::TABS[self.nav.tab], if self.nav.on_tabs { "on the tabs" } else { "in the page" }, self.nav.detail.as_ref().map_or(self.nav.at(), |detail| detail.at)));
                }
                if config.debug && press == Press::Back {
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
        let in_car = up && game::in_vehicle();
        let pose = if in_car { Pose::Car } else { Pose::Foot };
        if step.opened {
            self.nav = Nav::default();
            self.armed = false;
            self.said = None;
            self.drawn_as = None;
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
                vicehook::keep_keys_from_game(&BLOCKED);
                if whole {
                    vicehook::keep_input_from_game();
                }
                // The loader drops the hold at the start of each of its ticks: a thread of ours asks again
                // meanwhile, so that the runner does not read the keyboard in between.
                if tuning.guard {
                    guard::ask(&BLOCKED, whole);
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
        if settled && (step.shown || (tuning.card && up)) {
            let shape = keys::game_shape();
            let fixed = if in_car { tuning.car } else { tuning.foot };
            let found = if tuning.track && tuning.pane.is_set() { followed(tuning.pane, shape) } else { None };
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
            self.draw(&quad, tuning.card && !step.shown, &label, library, now, look, tuned, &said, config.debug);
            // The marks ask the game where the thing in the hand is, as following does: only when asked for.
            if tuning.card && tuning.track {
                self.probe(shape);
            }
        }
        asked
    }

    /// Has the game draw the page (or the card) on the glass.
    #[allow(clippy::too_many_arguments)]
    fn draw(&mut self, quad: &Quad, card: bool, label: &str, library: &Library, now: &Now, look: Look, tuned: bool, said: &str, debug: bool) {
        let Some(glass) = &mut self.glass else {
            return;
        };
        let sprites = if card { glass.card(label) } else { glass.page(&self.nav, library, now, look, tuned, said) };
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
            game::draw(picture, sprite.centre, sprite.size, sprite.heading, sprite.color, sprite.part);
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
