//! What the Spotify station looks like: a panel under the radio menu, in the room the menu leaves empty,
//! with what is playing on its left and the library on its right (Home as Spotify's own is laid out: tiles
//! of what was played lately, then shelves; covers in a grid; the songs of a playlist). It is painted here
//! into a picture and laid out as sprites; the game draws those itself.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use image::RgbaImage;

use crate::browse::{Browser, COLUMNS, Detail, GRID_ROWS, HOME, Kind, LIST_ROWS, SETTINGS, SHELF, Shelf, TABS, TILE_COLUMNS, home, kind_of, shelf_of};
use crate::check::At;
use crate::covers::Covers;
use crate::cues;
use crate::library::{Library, Listing};
use crate::paint::{Canvas, Color, Face, Fonts, WHITE, clock};
#[cfg(test)]
use crate::browse::TILE_ROWS;
use crate::prefs::{ACCENTS, Prefs};
use crate::setup;
use crate::soloist::{App, Now};
use crate::webapi::Entry;

#[path = "search_view.rs"]
mod search_view;
#[path = "check_view.rs"]
mod check_view;
#[path = "stay_view.rs"]
mod stay_view;
#[path = "screen_rest.rs"]
mod rest;

/// The screen as it is laid out here; the game stretches it over its own.
pub const WIDTH: f32 = 1920.0;
pub const HEIGHT: f32 = 1080.0;

const GREEN: Color = [30, 215, 96, 255];
pub(crate) const GREY: Color = [179, 179, 179, 255];
pub(crate) const BLACK: Color = [0, 0, 0, 255];
pub(crate) const CHIP: Color = [42, 42, 42, 255];
const EDGE: Color = [56, 56, 56, 255];
pub(crate) const NO_COVER: Color = [40, 40, 40, 255];
/// The panel itself, over the menu's blurred world; how solid it is the listener sets.
const GROUND: [u8; 3] = [12, 12, 12];
/// Something that still wants doing.
const AMBER: Color = [255, 176, 32, 255];
/// What lies under the cover or row the listener is on.
const FOCUS: Color = [255, 255, 255, 40];

/// The panel on the screen, under the radio menu's tiles and its line of text.
const PANEL_AT: [f32; 2] = [180.0, 296.0];
pub(crate) const PANEL: [u32; 2] = [1560, 756];
/// What is playing, on the left: the block the listener can be on, and the cover in it.
/// It begins under the row of chips (`modes`); under it is the strip of what comes next (`queue`).
pub(crate) const NOW: [i32; 4] = [16, 70, 348, 520];
const NOW_COVER: u32 = 316;
const NOW_PAD: i32 = 16;
/// The library, on the right.
pub(crate) const LEFT: i32 = 388;
pub(crate) const RIGHT: i32 = 1544;
const TAB_TOP: i32 = 24;
const TAB_HEIGHT: i32 = 40;
const GRID_TOP: i32 = 84;
const CARD: [i32; 2] = [220, 272];
const CARD_GAP: [i32; 2] = [14, 10];
const CARD_PAD: i32 = 10;
const COVER: u32 = 200;
const HEAD_COVER: u32 = 112;
const BUTTON: [i32; 2] = [150, 46];
const BUTTON_TOP: i32 = 34;
const LIST_TOP: i32 = 152;
const ROW: i32 = 68;
const THUMB: u32 = 48;
pub(crate) const HINTS_TOP: i32 = 672;
/// Home. A tile of what was played lately: its cover at its left, as tall as it is.
const TILE: [i32; 2] = [280, 64];
const TILE_GAP: [i32; 2] = [12, 10];
const TILE_GROUND: Color = [255, 255, 255, 26];
/// The room under the tiles; a shelf's title, a cover of it with its two lines, the room under a shelf.
const TILES_UNDER: i32 = 22;
const SHELF_HEAD: i32 = 44;
const SHELF_CARD: [i32; 2] = [184, 236];
const SHELF_COVER: u32 = 168;
const SHELF_PAD: i32 = 8;
const SHELF_UNDER: i32 = 12;
/// Home ends here; what goes on below thins out over the last of it.
const VIEW_BOTTOM: i32 = HINTS_TOP - 6;
const FADE: i32 = 56;
/// The tint behind the head of a page, of its first cover's colour.
const WASH: [i32; 4] = [376, 8, 1176, 250];
const WASH_ALPHA: u8 = 150;
const WASH_PLAIN: [u8; 3] = [83, 83, 83];
const WASH_LIKED: [u8; 3] = [80, 56, 160];
/// Letters of what was just done that the foot of the panel has room for.
const SAID_LETTERS: usize = 96;
/// Home while the Spotify app on this PC is the sound and no library is connected: what plays, large.
/// Its cover, where the words beside it begin, the bar of how far it is, and the line under it all.
const PLAYING_TOP: i32 = GRID_TOP + 60;
const PLAYING_COVER: u32 = 360;
const PLAYING_TEXT: i32 = LEFT + PLAYING_COVER as i32 + 40;
const PLAYING_BAR: i32 = PLAYING_TOP + PLAYING_COVER as i32 - 40;
const PLAYING_FOOT: i32 = PLAYING_TOP + PLAYING_COVER as i32 + 76;
/// The rows of the settings, under the tabs.
const SETTING: i32 = 73;
const SWATCH: i32 = 26;

/// The picture of small pieces the panel is put together with: a plain block, a rounded block and a
/// rounded outline to be stretched by their middles, and the digits of the clock.
const PARTS: [u32; 2] = [256, 128];
const BLOCK: [f32; 4] = [4.0, 4.0, 24.0, 24.0];
const SLICE: f32 = 48.0;
const CORNER: f32 = 16.0;
const ROUND_AT: [f32; 2] = [48.0, 0.0];
const RING_AT: [f32; 2] = [112.0, 0.0];
const DIGITS_AT: [f32; 2] = [0.0, 64.0];
const DIGIT: [f32; 2] = [11.0, 26.0];
const DIGIT_LETTERS: &str = "0123456789:";
/// The round play button that shows on what the listener is on, tinted with their colour.
const DISC_AT: [f32; 2] = [176.0, 8.0];
const DISC: f32 = 48.0;

/// Covers arrive one by one: the panel is painted again for them this often at most.
const COVERS_EVERY: Duration = Duration::from_millis(250);

pub const PAGE: usize = 0;
pub const PIECES: usize = 1;

/// A picture the game is to hold. `version` goes up when it was painted anew.
pub struct Layer {
    pub name: &'static str,
    pub canvas: Canvas,
    pub version: u32,
}

/// A part of a layer, drawn somewhere on the screen with a tint.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sprite {
    pub layer: usize,
    /// Left, top, width, height on the 1920 x 1080 screen.
    pub area: [f32; 4],
    pub color: Color,
    /// Left, top, right, bottom of the part, 0 to 1.
    pub part: [f32; 4],
}

/// The names of the buttons or keys that have a place of their own, for the line that says what they do.
#[derive(Debug, Clone, PartialEq)]
pub struct Hints {
    /// What takes: A, or Enter.
    pub take: String,
    /// A keyboard's own keys for pausing, for the previous and next, and for the volume.
    pub pause: String,
    pub track: [String; 2],
    pub volume: [String; 2],
    /// What was just done, said in their place for a moment. Empty: the buttons.
    pub said: String,
}

/// How the listener wants the panel: how solid its ground is, and the colour of what is chosen or on.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Look {
    pub ground: u8,
    pub accent: Color,
}

impl Look {
    pub fn of(prefs: &Prefs) -> Look {
        Look { ground: prefs.ground(), accent: prefs.colour() }
    }
}

/// A row of the settings.
#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    pub title: String,
    pub about: String,
    pub value: Value,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    /// Where a part of the account stands, and whether that is as it should be.
    State(String, bool),
    /// What a setting is set to.
    Set(String),
    /// The colour chosen, of those there are.
    Colour(usize),
}

/// The rows of the settings: the account's two, then what can be set.
pub fn lines(account: &[setup::Row; 2], prefs: &Prefs) -> Vec<Line> {
    let mut lines: Vec<Line> = account.iter().map(|row| Line { title: row.title.to_string(), about: row.about.clone(), value: Value::State(row.state.clone(), row.good) }).collect();
    lines.extend(prefs.rows().into_iter().map(|row| Line { title: row.title.to_string(), about: row.about.to_string(), value: if row.colours { Value::Colour(prefs.accent) } else { Value::Set(row.value.to_string()) } }));
    lines
}

impl Hints {
    pub fn pad() -> Hints {
        Hints { take: "A".into(), pause: "X".into(), track: Default::default(), volume: Default::default(), said: String::new() }
    }

    pub fn keyboard(pause: String, track: [String; 2], volume: [String; 2]) -> Hints {
        Hints { take: "Enter".into(), pause, track, volume, said: String::new() }
    }
}

pub struct Screen {
    fonts: Fonts,
    covers: Arc<Covers>,
    pub layers: [Layer; 2],
    /// What the panel was last painted for.
    painted_for: String,
    covers_seen: u32,
    covers_at: Instant,
    /// The player's side as last read from Spotify: shuffle and repeat, what comes next, the devices.
    /// Whoever shows the panel sets it before `panel`.
    pub player: Arc<crate::remote::View>,
    /// Whether the panel is looked at with the menu held open, or walked. Whoever shows the panel sets it before `panel`.
    pub stay: crate::stay::Foot,
    /// The lines of "Is it working?". Whoever shows the panel sets them before `panel` while the settings are in view.
    pub checks: Vec<crate::check::Line>,
}

impl Screen {
    /// None when the PC has no font we know.
    pub fn new(covers: Arc<Covers>) -> Option<Screen> {
        let fonts = Fonts::load()?;
        let layer = |name, width, height| Layer { name, canvas: Canvas::new(width, height), version: 0 };
        let mut pieces = layer("spotify_radio_pieces", PARTS[0], PARTS[1]);
        paint_pieces(&mut pieces.canvas, &fonts);
        pieces.version = 1;
        Some(Screen { fonts, covers, layers: [layer("spotify_radio_panel", PANEL[0], PANEL[1]), pieces], painted_for: String::new(), covers_seen: 0, covers_at: Instant::now(), player: Arc::default(), stay: Default::default(), checks: Vec::new() })
    }

    /// Covers that arrived are painted now and then, not one by one.
    fn covers_due(&mut self) -> bool {
        let version = self.covers.version();
        if version == self.covers_seen || self.covers_at.elapsed() < COVERS_EVERY {
            return false;
        }
        (self.covers_seen, self.covers_at) = (version, Instant::now());
        true
    }

    /// The panel under the radio menu. Moving within what is in view paints nothing anew. `lines` are the
    /// rows of the settings, needed while those are in view.
    pub fn panel(&mut self, browser: &Browser, library: &Library, now: &Now, hints: &Hints, lines: &[Line], look: Look) -> Vec<Sprite> {
        let accent = look.accent;
        let settings = browser.tab == SETTINGS && browser.detail.is_none();
        let at_home = browser.tab == HOME && browser.detail.is_none();
        // On the search: what was found for the words as they stand (asked for when it is time).
        let sought = (browser.tab == crate::browse::SEARCH && browser.detail.is_none()).then(|| browser.search.found(library));
        let fresh = self.covers_due();
        let shelves = if at_home { home(library) } else { Vec::new() };
        // With the Spotify app as the sound and no library to show, Home is what the app plays.
        let playing_page = at_home && now.app != App::NotUsed && shelves.is_empty();
        let cards: Vec<Entry> = if at_home { shelves.iter().flat_map(|shelf| shelf.cards.iter().cloned()).collect() } else { browser.cards(library) };
        // On Home: the part the listener is in, which one of it they are on, and how far that scrolls the page.
        let (on_shelf, on_slot) = shelf_of(&shelves, browser.at().min(cards.len().saturating_sub(1)));
        let scroll = scrolled(&shelves, on_shelf);
        let listing = browser.detail.as_ref().map(|detail| library.get(&detail.source));
        let view = match (&browser.detail, &listing) {
            (Some(detail), Some(listing)) => format!("{:?} {} {} {}", detail.source, detail.first, listing.rows.len(), listing.done),
            _ if settings => format!("{lines:?} {:?} {:?}", self.checks, browser.check),
            _ if sought.is_some() => sought.as_ref().map(|(found, state)| search_view::painted_for(browser, found, state)).unwrap_or_default(),
            _ if at_home => format!("home {scroll} {}", library.lacks_recent()),
            _ => format!("{} {} {}", browser.tab, browser.first_row(), cards.len()),
        };
        // The devices' page, and whether the listener is on a song that a long press would queue.
        let (on_devices, on_song) = (browser.device.is_some(), crate::queue::song_on(browser, library).is_some());
        let painted_for = format!("{view} {} {} {} {} {} {} {} {:?} {playing_page} {hints:?} {accent:?} {} {on_devices} {on_song} {:?} {}", settings && !browser.on_now, library.version(), now.uri, now.paused, now.shuffle, now.cover, now.episode, now.app, self.player.version, self.stay, crate::grid::back_word(browser));
        if painted_for != self.painted_for || fresh {
            self.painted_for = painted_for;
            let Layer { canvas, version, .. } = &mut self.layers[PAGE];
            canvas.clear();
            paint_now(canvas, &self.fonts, &self.covers, now, accent);
            crate::modes::paint(canvas, &self.fonts, &self.player, accent);
            crate::queue::paint_strip(canvas, &self.fonts, &self.covers, &self.player);
            match (&browser.detail, &listing) {
                _ if on_devices => crate::devices::paint(canvas, &self.fonts, &self.player, accent),
                (Some(detail), Some(listing)) => {
                    paint_wash(canvas, &self.covers, &detail.head, HEAD_COVER);
                    paint_detail(canvas, &self.fonts, &self.covers, detail, listing, now, accent);
                }
                _ if settings && browser.check == At::Page => check_view::paint_page(canvas, &self.fonts, &self.checks),
                _ => {
                    if let Some(first) = cards.first().filter(|_| at_home) {
                        paint_wash(canvas, &self.covers, &small(first), TILE[1] as u32);
                    } else if playing_page && !now.cover.is_empty() {
                        paint_wash(canvas, &self.covers, &Entry { image: now.cover.clone(), ..Entry::default() }, NOW_COVER);
                    }
                    paint_tabs(canvas, &self.fonts, browser.kinds, browser.tab, accent);
                    if settings {
                        paint_settings(canvas, &self.fonts, lines, accent);
                        check_view::paint_chip(canvas, &self.fonts, &self.checks);
                    } else if let Some((found, state)) = &sought {
                        search_view::paint(canvas, &self.fonts, &self.covers, browser, found, state, accent);
                    } else if playing_page {
                        paint_playing(canvas, &self.fonts, &self.covers, now, accent, &hints.pause);
                    } else if at_home {
                        paint_home(canvas, &self.fonts, &self.covers, &shelves, scroll, library);
                    } else {
                        paint_grid(canvas, &self.fonts, &self.covers, browser, &cards, library);
                    }
                }
            }
            let take = match browser.check {
                At::Chip => "Open",
                At::Page => "Done",
                At::Elsewhere => if settings && !browser.on_now { "Change" } else { "Select" },
            };
            stay_view::paint(canvas, &self.fonts, &self.stay, hints, take, crate::grid::back_word(browser), now.episode, on_song);
            *version += 1;
        }

        let on_screen = |[x, y, w, h]: [f32; 4]| [PANEL_AT[0] + x, PANEL_AT[1] + y, w, h];
        let mut sprites = nine(ROUND_AT, on_screen([0.0, 0.0, PANEL[0] as f32, PANEL[1] as f32]), [GROUND[0], GROUND[1], GROUND[2], look.ground]);
        let mut over = Vec::new();
        if matches!(self.stay, crate::stay::Foot::Peek { .. }) {
            // Looked at from outside: nothing is under a highlight yet.
        } else if let Some((area, ring)) = crate::modes::focus(browser) {
            // On a chip above what is playing (a ring around it), or on a device of the devices' page.
            if ring {
                over.extend(nine(RING_AT, on_screen(area), WHITE));
            } else {
                sprites.extend(nine(ROUND_AT, on_screen(area), FOCUS));
            }
        } else if browser.check == At::Chip {
            over.extend(nine(RING_AT, on_screen(grown(check_view::chip_rect(&self.fonts), 5)), WHITE));
        } else if browser.check == At::Page {
            // Nothing on it is under a highlight.
        } else if browser.on_now {
            sprites.extend(nine(ROUND_AT, on_screen(NOW.map(|value| value as f32)), FOCUS));
        } else if browser.tabs && browser.detail.is_none() {
            // On the row of kinds, where the D-pad changes the kind.
            over.extend(nine(RING_AT, on_screen(grown(tab_rect(&self.fonts, browser.kinds, browser.tab), 5)), WHITE));
        } else {
            match &browser.detail {
                Some(detail) => match detail.button {
                    Some(button) => over.extend(nine(RING_AT, on_screen(grown(button_rect(button), 5)), WHITE)),
                    None if listing.as_ref().is_some_and(|listing| !listing.rows.is_empty()) => sprites.extend(nine(ROUND_AT, on_screen(row_rect(detail.at - detail.first)), FOCUS)),
                    None => {}
                },
                None if sought.is_some() => {
                    if let Some((found, _)) = &sought {
                        let (under, top) = search_view::sprites(browser, found, accent, on_screen);
                        sprites.extend(under);
                        over.extend(top);
                    }
                }
                None if settings && !lines.is_empty() => sprites.extend(nine(ROUND_AT, on_screen(setting_rect(browser.setting.min(lines.len() - 1))), FOCUS)),
                None if at_home && !cards.is_empty() => {
                    let [x, y, w, h] = home_rect(&shelves, on_shelf, on_slot, scroll);
                    sprites.extend(nine(ROUND_AT, on_screen([x, y, w, h]), FOCUS));
                    // At a tile's right end; at the foot of a cover.
                    let (pad, cover) = (SHELF_PAD as f32, SHELF_COVER as f32);
                    over.push(disc(on_screen(if shelves[on_shelf].title.is_empty() { [x + w - 52.0, y + (h - 40.0) / 2.0, 40.0, 40.0] } else { [x + pad + cover - 52.0, y + pad + cover - 52.0, 44.0, 44.0] }), accent));
                }
                None if !cards.is_empty() => {
                    let [x, y, w, h] = card_rect(browser.at().min(cards.len() - 1) - browser.first_row() * COLUMNS);
                    sprites.extend(nine(ROUND_AT, on_screen([x, y, w, h]), FOCUS));
                    over.push(disc(on_screen([x + (CARD_PAD + COVER as i32) as f32 - 56.0, y + (CARD_PAD + COVER as i32) as f32 - 56.0, DISC, DISC]), accent));
                }
                None => {}
            }
        }
        sprites.push(whole(PAGE, on_screen([0.0, 0.0, PANEL[0] as f32, PANEL[1] as f32])));
        sprites.extend(over);
        if !now.uri.is_empty() {
            let [x, y, w, _] = on_screen([(NOW[0] + NOW_PAD) as f32, (NOW[1] + NOW_PAD + NOW_COVER as i32 + 104) as f32, NOW_COVER as f32, 0.0]);
            sprites.extend(progress(now, [x, y, w], accent));
            // Not over the devices' page, which then lies where the large one would be.
            if playing_page && !on_devices {
                let [x, y, w, _] = on_screen([PLAYING_TEXT as f32, PLAYING_BAR as f32, (RIGHT - PLAYING_TEXT) as f32, 0.0]);
                sprites.extend(progress(now, [x, y, w], accent));
            }
        }
        sprites
    }
}

/// The bar of how far the song is, with its two clocks under its ends.
fn progress(now: &Now, [x, y, width]: [f32; 3], accent: Color) -> Vec<Sprite> {
    let done = if now.length > 0.0 { (now.seconds / now.length).clamp(0.0, 1.0) as f32 } else { 0.0 };
    let mut sprites = vec![block([x, y, width, 4.0], [90, 90, 90, 255]), block([x, y, width * done, 4.0], accent)];
    sprites.extend(nine(ROUND_AT, [x + width * done - 6.0, y - 4.0, 12.0, 12.0], WHITE));
    let (elapsed, length) = (clock(now.seconds), clock(now.length));
    sprites.extend(digits(&elapsed, x, y + 12.0));
    sprites.extend(digits(&length, x + width - length.len() as f32 * DIGIT[0], y + 12.0));
    sprites
}

fn digits(text: &str, x: f32, y: f32) -> Vec<Sprite> {
    text.chars()
        .enumerate()
        .filter_map(|(at, letter)| {
            let cell = DIGIT_LETTERS.find(letter)? as f32;
            let (left, top) = (DIGITS_AT[0] + cell * DIGIT[0], DIGITS_AT[1]);
            Some(Sprite { layer: PIECES, area: [x + at as f32 * DIGIT[0], y, DIGIT[0], DIGIT[1]], color: GREY, part: part(PIECES_SIZE, [left, top, DIGIT[0], DIGIT[1]]) })
        })
        .collect()
}

const PIECES_SIZE: [f32; 2] = [PARTS[0] as f32, PARTS[1] as f32];

fn part([width, height]: [f32; 2], [x, y, w, h]: [f32; 4]) -> [f32; 4] {
    [x / width, y / height, (x + w) / width, (y + h) / height]
}

fn whole(layer: usize, area: [f32; 4]) -> Sprite {
    Sprite { layer, area, color: WHITE, part: [0.0, 0.0, 1.0, 1.0] }
}

/// The round play button, in the listener's colour.
fn disc(area: [f32; 4], accent: Color) -> Sprite {
    Sprite { layer: PIECES, area, color: accent, part: part(PIECES_SIZE, [DISC_AT[0], DISC_AT[1], DISC, DISC]) }
}

/// A plain rectangle of one colour.
fn block(area: [f32; 4], color: Color) -> Sprite {
    Sprite { layer: PIECES, area, color, part: part(PIECES_SIZE, BLOCK) }
}

/// A rounded piece stretched over `area` by its middle, so that its corners keep their size.
fn nine(at: [f32; 2], [x, y, w, h]: [f32; 4], color: Color) -> Vec<Sprite> {
    let corner = CORNER.min(w / 2.0).min(h / 2.0);
    let from = [0.0, CORNER, SLICE - CORNER, SLICE];
    let (to_x, to_y) = ([0.0, corner, w - corner, w], [0.0, corner, h - corner, h]);
    let mut sprites = Vec::with_capacity(9);
    for row in 0..3 {
        for column in 0..3 {
            let area = [x + to_x[column], y + to_y[row], to_x[column + 1] - to_x[column], to_y[row + 1] - to_y[row]];
            if area[2] > 0.0 && area[3] > 0.0 {
                // Half a pixel in from the piece's edges, so that its neighbours do not bleed in.
                let inset = |low: f32, high: f32| if high - low > 2.0 { (low + 0.5, high - low - 1.0) } else { (low, high - low) };
                let ((left, wide), (top, tall)) = (inset(from[column], from[column + 1]), inset(from[row], from[row + 1]));
                sprites.push(Sprite { layer: PIECES, area, color, part: part(PIECES_SIZE, [at[0] + left, at[1] + top, wide, tall]) });
            }
        }
    }
    sprites
}

fn grown([x, y, w, h]: [f32; 4], by: i32) -> [f32; 4] {
    let by = by as f32;
    [x - by, y - by, w + 2.0 * by, h + 2.0 * by]
}

fn paint_pieces(canvas: &mut Canvas, fonts: &Fonts) {
    canvas.fill([0, 0, 32, 32], WHITE);
    canvas.round([ROUND_AT[0] as i32, ROUND_AT[1] as i32, SLICE as i32, SLICE as i32], CORNER, WHITE);
    canvas.ring([RING_AT[0] as i32, RING_AT[1] as i32, SLICE as i32, SLICE as i32], CORNER, 3.0, WHITE);
    // White, to take the listener's colour as its tint; the sign stays black under any tint.
    canvas.circle(DISC_AT[0] + DISC / 2.0, DISC_AT[1] + DISC / 2.0, DISC / 2.0 - 0.5, WHITE);
    canvas.play_sign(DISC_AT[0] + DISC / 2.0 - 8.4, DISC_AT[1] + DISC / 2.0 - 10.0, 20.0, BLACK);
    for (at, letter) in DIGIT_LETTERS.chars().enumerate() {
        let text = letter.to_string();
        let middle = DIGITS_AT[0] + (at as f32 + 0.5) * DIGIT[0];
        canvas.text_mid(fonts, Face::Regular, 19.0, middle, DIGITS_AT[1] + 20.0, WHITE, &text);
    }
}

/// Where the cover numbered `slot` of those in view is in the panel (0 is the top left one).
fn card_rect(slot: usize) -> [f32; 4] {
    let (column, row) = ((slot % COLUMNS) as i32, (slot / COLUMNS) as i32);
    [(LEFT + column * (CARD[0] + CARD_GAP[0])) as f32, (GRID_TOP + row * (CARD[1] + CARD_GAP[1])) as f32, CARD[0] as f32, CARD[1] as f32]
}

/// How tall a part of Home is, with the room under it.
fn shelf_height(shelf: &Shelf) -> i32 {
    if shelf.title.is_empty() {
        let rows = shelf.cards.len().div_ceil(TILE_COLUMNS) as i32;
        rows * TILE[1] + (rows - 1).max(0) * TILE_GAP[1] + TILES_UNDER
    } else {
        SHELF_HEAD + SHELF_CARD[1] + SHELF_UNDER
    }
}

/// Where each part of Home begins, down the page from its top.
fn shelf_tops(shelves: &[Shelf]) -> Vec<i32> {
    let mut top = 0;
    let mut begins = |shelf: &Shelf| {
        let at = top;
        top += shelf_height(shelf);
        at
    };
    shelves.iter().map(&mut begins).collect()
}

/// How far down Home is scrolled with the listener in the part numbered `on`: the part before it leads
/// the view, so that where they came from stays in sight.
fn scrolled(shelves: &[Shelf], on: usize) -> i32 {
    shelf_tops(shelves).get(on.saturating_sub(1)).copied().unwrap_or(0)
}

/// Where the card numbered `slot` of the part numbered `shelf` of Home is in the panel.
fn home_rect(shelves: &[Shelf], shelf: usize, slot: usize, scroll: i32) -> [f32; 4] {
    let top = GRID_TOP + shelf_tops(shelves)[shelf] - scroll;
    if shelves[shelf].title.is_empty() {
        let (column, row) = ((slot % TILE_COLUMNS) as i32, (slot / TILE_COLUMNS) as i32);
        [(LEFT + column * (TILE[0] + TILE_GAP[0])) as f32, (top + row * (TILE[1] + TILE_GAP[1])) as f32, TILE[0] as f32, TILE[1] as f32]
    } else {
        let step = (RIGHT - LEFT - SHELF_CARD[0]) as f32 / (SHELF - 1) as f32;
        [LEFT as f32 + (slot as f32 * step).round(), (top + SHELF_HEAD) as f32, SHELF_CARD[0] as f32, SHELF_CARD[1] as f32]
    }
}

/// Where the row numbered `slot` of the settings is in the panel.
fn setting_rect(slot: usize) -> [f32; 4] {
    [LEFT as f32, (GRID_TOP + slot as i32 * SETTING) as f32, (RIGHT - LEFT) as f32, (SETTING - 4) as f32]
}

fn row_rect(slot: usize) -> [f32; 4] {
    [LEFT as f32, (LIST_TOP + slot as i32 * ROW) as f32, (RIGHT - LEFT) as f32, (ROW - 4) as f32]
}

fn tab_rect(fonts: &Fonts, kinds: &[usize], tab: usize) -> [f32; 4] {
    let wide = |name: &str| fonts.width(Face::Bold, 19.0, name).round() + 44.0;
    let x: f32 = kinds.iter().take_while(|kind| **kind != tab).map(|kind| wide(TABS[*kind]) + 10.0).sum();
    [LEFT as f32 + x, TAB_TOP as f32, wide(TABS[tab]), TAB_HEIGHT as f32]
}

/// Play (0) and Shuffle (1), at the right of what was opened.
fn button_rect(button: usize) -> [f32; 4] {
    [(RIGHT - (2 - button as i32) * BUTTON[0] - (1 - button as i32) * 14) as f32, BUTTON_TOP as f32, BUTTON[0] as f32, BUTTON[1] as f32]
}

fn rect(area: [f32; 4]) -> [i32; 4] {
    area.map(|value| value.round() as i32)
}

/// What is playing: its cover, its name, who it is by, and whether it is paused or shuffled. The bar of
/// how far it is and the clocks are sprites laid over this.
fn paint_now(canvas: &mut Canvas, fonts: &Fonts, covers: &Covers, now: &Now, accent: Color) {
    let (x, y) = (NOW[0] + NOW_PAD, NOW[1] + NOW_PAD);
    let (left, room) = (x as f32, NOW_COVER as f32);
    let under = (y + NOW_COVER as i32) as f32;
    if now.uri.is_empty() {
        canvas.round([x, y, NOW_COVER as i32, NOW_COVER as i32], 10.0, NO_COVER);
        sign(canvas, now.app, left + (room - 120.0) / 2.0, y as f32 + (room - 120.0) / 2.0, 120.0);
        let (what, how) = match now.app {
            App::NotUsed => ("Nothing is playing", "Pick something on the right"),
            App::Open => ("Nothing is playing", "Play something in the Spotify app"),
            App::Closed => ("Spotify is not open", "Open Spotify on this PC"),
            App::WindowOpen => ("Nothing is playing", "Play something in its window"),
            App::WindowClosed => ("YouTube Music is not open", "Its window opens from here"),
        };
        canvas.text(fonts, Face::Bold, 24.0, left, under + 40.0, WHITE, what);
        canvas.text(fonts, Face::Regular, 18.0, left, under + 70.0, GREY, how);
        return;
    }
    let playing = Entry { image: now.cover.clone(), ..Entry::default() };
    cover(canvas, covers, &playing, x, y, NOW_COVER, 10.0);
    canvas.text_in(fonts, Face::Bold, 24.0, left, under + 40.0, room, WHITE, &cues::clean(&now.title));
    canvas.text_in(fonts, Face::Regular, 18.0, left, under + 70.0, room, GREY, &cues::clean(&now.by));
    canvas.text_mid(fonts, Face::Bold, 17.0, left + room / 2.0, under + 170.0, if now.paused { WHITE } else { accent }, state_of(now));
}

/// Whether what plays is paused or shuffled, in a word or two; nothing when it just plays.
pub(crate) fn state_with_shuffle(now: &Now) -> &'static str {
    match (now.paused, now.shuffle) {
        (true, true) => "Paused  \u{2022}  Shuffle on",
        (true, false) => "Paused",
        (false, true) => "Shuffle on",
        (false, false) => "",
    }
}

/// Whether what plays is paused, in a word; nothing when it just plays. (Whether it is shuffled is on
/// the chips above it.)
fn state_of(now: &Now) -> &'static str {
    if now.paused { "Paused" } else { "" }
}

/// Home while the Spotify app on this PC is the station's sound and no library is connected: what the app
/// plays, large, or what to do so that it plays. The bar of how far it is and its clocks are sprites laid
/// over this.
fn paint_playing(canvas: &mut Canvas, fonts: &Fonts, covers: &Covers, now: &Now, accent: Color, pause: &str) {
    let (left, right, middle) = (LEFT as f32, RIGHT as f32, (LEFT + RIGHT) as f32 / 2.0);
    let foot = if now.app.is_window() { "YouTube Music gives other programs no library to browse: songs and playlists are picked in its own window." } else { "Your playlists, podcasts and albums appear here once the library is connected in Settings." };
    canvas.text_mid(fonts, Face::Regular, 18.0, middle, PLAYING_FOOT as f32, GREY, foot);
    if now.uri.is_empty() {
        let opens = format!("{pause} opens its window on this PC. Play something in it, then come back to the game.");
        let (what, how) = match now.app {
            App::Closed => ("Open Spotify on this PC", "The station plays what the Spotify app plays: start the app and pick something in it."),
            App::WindowClosed => ("Open YouTube Music", opens.as_str()),
            App::WindowOpen => ("Play something in YouTube Music", "The station plays what the YouTube Music window on this PC plays."),
            _ => ("Play something in the Spotify app", "The station plays what the Spotify app on this PC plays."),
        };
        sign(canvas, now.app, middle - 48.0, (PLAYING_TOP + 56) as f32, 96.0);
        canvas.text_mid(fonts, Face::Bold, 34.0, middle, (PLAYING_TOP + 216) as f32, WHITE, what);
        canvas.text_mid(fonts, Face::Regular, 20.0, middle, (PLAYING_TOP + 256) as f32, GREY, how);
        return;
    }
    canvas.text(fonts, Face::Bold, 24.0, left, (GRID_TOP + 30) as f32, WHITE, "Now playing");
    let from = if now.app.is_window() { "From the YouTube Music window on this PC" } else { "From the Spotify app on this PC" };
    canvas.text(fonts, Face::Regular, 16.0, right - fonts.width(Face::Regular, 16.0, from), (GRID_TOP + 30) as f32, GREY, from);
    cover(canvas, covers, &Entry { image: now.cover.clone(), ..Entry::default() }, LEFT, PLAYING_TOP, PLAYING_COVER, 12.0);
    let (x, room) = (PLAYING_TEXT as f32, (RIGHT - PLAYING_TEXT) as f32);
    let title = cues::clean(&now.title);
    let size = if fonts.width(Face::Bold, 44.0, &title) <= room { 44.0 } else { 32.0 };
    canvas.text_in(fonts, Face::Bold, size, x, (PLAYING_TOP + 64) as f32, room, WHITE, &title);
    canvas.text_in(fonts, Face::Regular, 26.0, x, (PLAYING_TOP + 112) as f32, room, WHITE, &cues::clean(&now.by));
    canvas.text_in(fonts, Face::Regular, 20.0, x, (PLAYING_TOP + 150) as f32, room, GREY, &cues::clean(&now.album));
    canvas.text(fonts, Face::Bold, 17.0, x, (PLAYING_BAR - 28) as f32, if now.paused { WHITE } else { accent }, state_of(now));
}

/// The kinds along the top, the one in view filled.
fn paint_tabs(canvas: &mut Canvas, fonts: &Fonts, kinds: &[usize], chosen: usize, accent: Color) {
    for (tab, name) in kinds.iter().map(|kind| (*kind, TABS[*kind])) {
        let area = tab_rect(fonts, kinds, tab);
        canvas.round(rect(area), TAB_HEIGHT as f32 / 2.0, if tab == chosen { accent } else { CHIP });
        canvas.text_mid(fonts, Face::Bold, 19.0, area[0] + area[2] / 2.0, area[1] + 27.0, if tab == chosen { BLACK } else { WHITE }, name);
    }
}

/// The settings: a row each, its name and what it is for on the left, where it stands on the right.
fn paint_settings(canvas: &mut Canvas, fonts: &Fonts, lines: &[Line], accent: Color) {
    for (slot, line) in lines.iter().enumerate() {
        let [x, y, w, h] = rect(setting_rect(slot));
        let (left, right, middle) = ((x + 22) as f32, (x + w - 22) as f32, y + h / 2);
        canvas.text(fonts, Face::Bold, 20.0, left, (y + 33) as f32, WHITE, &line.title);
        let mut room = w as f32 - 44.0;
        match &line.value {
            Value::State(state, good) => {
                // Where it stands is said beside the name: what to do about it has the whole row.
                let colour = if *good { accent } else { AMBER };
                let wide = fonts.width(Face::Bold, 17.0, state);
                canvas.text(fonts, Face::Bold, 17.0, right - wide, (y + 32) as f32, colour, state);
                canvas.circle(right - wide - 16.0, (y + 26) as f32, 5.0, colour);
            }
            Value::Set(value) => {
                let on = value != "Off";
                let wide = (fonts.width(Face::Bold, 17.0, value) + 40.0).round().max(96.0);
                let chip = [(right - wide) as i32, middle - 19, wide as i32, 38];
                canvas.round(chip, 19.0, CHIP);
                if on {
                    canvas.ring(chip, 19.0, 2.0, accent);
                }
                canvas.text_mid(fonts, Face::Bold, 17.0, right - wide / 2.0, (middle + 6) as f32, if on { WHITE } else { GREY }, value);
                room -= wide + 24.0;
            }
            Value::Colour(chosen) => {
                let all = ACCENTS.len() as i32;
                for (at, (_, colour)) in ACCENTS.iter().enumerate() {
                    let centre = right - ((all - 1 - at as i32) * (SWATCH + 14)) as f32 - SWATCH as f32 / 2.0;
                    if at == *chosen {
                        canvas.circle(centre, middle as f32, SWATCH as f32 / 2.0 + 5.0, WHITE);
                        canvas.circle(centre, middle as f32, SWATCH as f32 / 2.0 + 2.5, [24, 24, 24, 255]);
                    }
                    canvas.circle(centre, middle as f32, SWATCH as f32 / 2.0, *colour);
                }
                let swatches = (all * (SWATCH + 14)) as f32;
                let name = ACCENTS[*chosen].0;
                canvas.text(fonts, Face::Bold, 17.0, right - swatches - 10.0 - fonts.width(Face::Bold, 17.0, name), (middle + 6) as f32, WHITE, name);
                room -= swatches + 120.0;
            }
        }
        canvas.text_in(fonts, Face::Regular, 15.0, left, (y + 58) as f32, room, GREY, &line.about);
    }
}

/// The colour a cover is of on the whole, made lively enough to tint a page with and never glaring.
pub(crate) fn tone(image: &RgbaImage) -> [u8; 3] {
    let mut sum = [0u64; 3];
    for pixel in image.pixels() {
        for (channel, sum) in sum.iter_mut().enumerate() {
            *sum += u64::from(pixel.0[channel]);
        }
    }
    let count = (u64::from(image.width()) * u64::from(image.height())).max(1);
    let mean = sum.map(|sum| (sum / count) as f32);
    let grey = (mean[0] + mean[1] + mean[2]) / 3.0;
    let lively = mean.map(|channel| (grey + (channel - grey) * 1.5).max(0.0));
    let most = lively.iter().fold(1.0f32, |most, channel| most.max(*channel));
    let scale = (150.0 / most).clamp(0.5, 2.5);
    lively.map(|channel| (channel * scale).min(255.0) as u8)
}

/// The tint behind the head of a page: the colour of `of`'s cover, in the `size` the page shows it at
/// (so that nothing more is fetched for it), plain grey until that has come.
fn paint_wash(canvas: &mut Canvas, covers: &Covers, of: &Entry, size: u32) {
    let colour = if kind_of(&of.uri) == Kind::Liked { WASH_LIKED } else { covers.get(&of.image, size).map_or(WASH_PLAIN, |image| tone(&image)) };
    canvas.wash(WASH, 12.0, colour, WASH_ALPHA);
}

/// The line under a card's name: what it is, and who it is by.
pub(crate) fn card_under(card: &Entry) -> String {
    match kind_of(&card.uri) {
        Kind::Liked => "Playlist".to_string(),
        Kind::Playlist if card.by.is_empty() => "Playlist".to_string(),
        Kind::Playlist => format!("Playlist \u{2022} {}", card.by),
        Kind::Show => card.by.clone(),
        Kind::Album => format!("Album \u{2022} {}", card.by),
    }
}

/// Said in the middle of a page that has nothing to show.
fn paint_nothing(canvas: &mut Canvas, fonts: &Fonts, library: &Library) {
    let words = if !library.connected() { "Not connected yet: Settings leads you through it" } else if library.version() < 3 { "Loading..." } else { "Nothing saved here yet" };
    canvas.text_mid(fonts, Face::Regular, 24.0, (LEFT + RIGHT) as f32 / 2.0, 360.0, GREY, words);
}

/// Home, as Spotify's own is laid out: tiles of what was played lately, then shelves of covers under their
/// titles. `scroll` is how far down the page the view begins; a part that goes on below it thins out.
fn paint_home(canvas: &mut Canvas, fonts: &Fonts, covers: &Covers, shelves: &[Shelf], scroll: i32, library: &Library) {
    if library.lacks_recent() {
        let words = "Log in once more in Settings to see what you played lately";
        canvas.text(fonts, Face::Regular, 16.0, RIGHT as f32 - fonts.width(Face::Regular, 16.0, words), (TAB_TOP + 26) as f32, GREY, words);
    }
    if shelves.is_empty() {
        return paint_nothing(canvas, fonts, library);
    }
    let tops = shelf_tops(shelves);
    let across = [LEFT - 12, RIGHT - LEFT + 24];
    for (number, shelf) in shelves.iter().enumerate() {
        let top = GRID_TOP + tops[number] - scroll;
        if top < GRID_TOP {
            continue;
        }
        if top >= VIEW_BOTTOM {
            break;
        }
        if !shelf.title.is_empty() {
            canvas.text(fonts, Face::Bold, 24.0, LEFT as f32, (top + 30) as f32, WHITE, shelf.title);
        }
        for (slot, card) in shelf.cards.iter().enumerate() {
            let [x, y, w, h] = rect(home_rect(shelves, number, slot, scroll));
            if shelf.title.is_empty() {
                canvas.round([x, y, w, h], 6.0, TILE_GROUND);
                cover(canvas, covers, &small(card), x, y, h as u32, 6.0);
                canvas.text_in(fonts, Face::Bold, 17.0, (x + h + 14) as f32, (y + 38) as f32, (w - h - 26) as f32, WHITE, &cues::clean(&card.title));
            } else {
                let (left, under) = (x + SHELF_PAD, y + SHELF_PAD + SHELF_COVER as i32);
                cover(canvas, covers, card, left, y + SHELF_PAD, SHELF_COVER, 6.0);
                canvas.text_in(fonts, Face::Bold, 16.0, left as f32, (under + 25) as f32, SHELF_COVER as f32, WHITE, &cues::clean(&card.title));
                canvas.text_in(fonts, Face::Regular, 14.0, left as f32, (under + 45) as f32, SHELF_COVER as f32, GREY, &cues::clean(&card_under(card)));
            }
        }
        let foot = top + shelf_height(shelf);
        if foot > VIEW_BOTTOM {
            let from = top.max(VIEW_BOTTOM - FADE);
            canvas.fade([across[0], from, across[1], VIEW_BOTTOM - from]);
        }
    }
    canvas.erase([across[0], VIEW_BOTTOM, across[1], PANEL[1] as i32 - VIEW_BOTTOM]);
}

fn paint_grid(canvas: &mut Canvas, fonts: &Fonts, covers: &Covers, browser: &Browser, cards: &[Entry], library: &Library) {
    if cards.is_empty() {
        return paint_nothing(canvas, fonts, library);
    }
    if cards.len() > GRID_ROWS * COLUMNS {
        let words = format!("{} - {} of {}", browser.first_row() * COLUMNS + 1, ((browser.first_row() + GRID_ROWS) * COLUMNS).min(cards.len()), cards.len());
        let wide = fonts.width(Face::Regular, 18.0, &words);
        canvas.text(fonts, Face::Regular, 18.0, RIGHT as f32 - wide, (TAB_TOP + 27) as f32, GREY, &words);
    }
    for (slot, card) in cards.iter().skip(browser.first_row() * COLUMNS).take(GRID_ROWS * COLUMNS).enumerate() {
        let [x, y, ..] = rect(card_rect(slot));
        cover(canvas, covers, card, x + CARD_PAD, y + CARD_PAD, COVER, 8.0);
        let room = COVER as f32;
        canvas.text_in(fonts, Face::Bold, 18.0, (x + CARD_PAD) as f32, (y + CARD_PAD + COVER as i32 + 27) as f32, room, WHITE, &cues::clean(&card.title));
        canvas.text_in(fonts, Face::Regular, 15.0, (x + CARD_PAD) as f32, (y + CARD_PAD + COVER as i32 + 49) as f32, room, GREY, &cues::clean(&card_under(card)));
    }
}

fn paint_detail(canvas: &mut Canvas, fonts: &Fonts, covers: &Covers, detail: &Detail, listing: &Listing, now: &Now, accent: Color) {
    let left = (LEFT + HEAD_COVER as i32 + 20) as f32;
    let play = rect(button_rect(0));
    let room = play[0] as f32 - 24.0 - left;
    cover(canvas, covers, &detail.head, LEFT, 24, HEAD_COVER, 8.0);
    let (kind, things) = match detail.kind {
        Kind::Playlist | Kind::Liked => ("PLAYLIST", "songs"),
        Kind::Album => ("ALBUM", "songs"),
        Kind::Show => ("PODCAST", "episodes"),
    };
    canvas.text(fonts, Face::Bold, 14.0, left, 46.0, GREY, kind);
    let size = if fonts.width(Face::Bold, 38.0, &detail.head.title) <= room { 38.0 } else { 28.0 };
    canvas.text_in(fonts, Face::Bold, size, left, 90.0, room, WHITE, &cues::clean(&detail.head.title));
    let count = if listing.done { listing.rows.len() as u64 } else { detail.head.count.max(listing.rows.len() as u64) };
    let by = if detail.kind == Kind::Liked { String::new() } else { detail.head.by.clone() };
    let counted = if count > 0 { format!("{count} {}", if count == 1 { things.trim_end_matches('s') } else { things }) } else { String::new() };
    let under = [by, counted].into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join("  \u{2022}  ");
    canvas.text_in(fonts, Face::Regular, 18.0, left, 122.0, room, GREY, &cues::clean(&under));

    canvas.round(play, BUTTON[1] as f32 / 2.0, accent);
    canvas.play_sign(play[0] as f32 + 36.0, play[1] as f32 + 15.0, 16.0, BLACK);
    canvas.text(fonts, Face::Bold, 19.0, play[0] as f32 + 62.0, play[1] as f32 + 30.0, BLACK, "Play");
    let shuffle = rect(button_rect(1));
    canvas.round(shuffle, BUTTON[1] as f32 / 2.0, CHIP);
    if now.shuffle {
        canvas.ring(shuffle, BUTTON[1] as f32 / 2.0, 2.0, accent);
    }
    canvas.text_mid(fonts, Face::Bold, 19.0, shuffle[0] as f32 + BUTTON[0] as f32 / 2.0, shuffle[1] as f32 + 30.0, if now.shuffle { accent } else { WHITE }, if now.shuffle { "Shuffle on" } else { "Shuffle" });

    let middle = (LEFT + RIGHT) as f32 / 2.0;
    if listing.rows.is_empty() {
        let words = match (&listing.failed, listing.done) {
            (Some(_), _) => "Spotify does not list what is in this one. Play still starts it.",
            (None, false) => "Loading...",
            (None, true) => "Nothing in here",
        };
        canvas.text_mid(fonts, Face::Regular, 22.0, middle, (LIST_TOP + 120) as f32, GREY, words);
        return;
    }
    // Which rows are in view is painted, so the place is said by those rows, not by the one the listener is on.
    let shown = format!("{} - {} of {}{}", detail.first + 1, (detail.first + LIST_ROWS).min(listing.rows.len()), listing.rows.len(), if listing.done { "" } else { "+" });
    canvas.text(fonts, Face::Regular, 16.0, RIGHT as f32 - fonts.width(Face::Regular, 16.0, &shown), (BUTTON_TOP + BUTTON[1] + 30) as f32, GREY, &shown);
    for (at, row) in listing.rows.iter().enumerate().skip(detail.first).take(LIST_ROWS) {
        let slot = at - detail.first;
        let [x, y, w, _] = rect(row_rect(slot));
        let playing = !now.uri.is_empty() && now.uri == row.uri;
        let mut text_left = (x + 18) as f32;
        if detail.kind == Kind::Album {
            let number = (at + 1).to_string();
            canvas.text_mid(fonts, Face::Regular, 18.0, (x + 36) as f32, (y + 39) as f32, if playing { accent } else { GREY }, &number);
            text_left = (x + 76) as f32;
        } else if detail.kind != Kind::Show {
            thumb(canvas, covers, row, x + 12, y + 8);
            text_left = (x + 76) as f32;
        }
        let length = if row.seconds > 0.0 { if detail.kind == Kind::Show { format!("{} min", (row.seconds / 60.0).round() as u64) } else { clock(row.seconds) } } else { String::new() };
        let length_wide = fonts.width(Face::Regular, 17.0, &length);
        canvas.text(fonts, Face::Regular, 17.0, (x + w - 20) as f32 - length_wide, (y + 39) as f32, GREY, &length);
        let room = (x + w) as f32 - text_left - 120.0;
        canvas.text_in(fonts, Face::Bold, 19.0, text_left, (y + 28) as f32, room, if playing { accent } else { WHITE }, &cues::clean(&row.title));
        let under = if detail.kind == Kind::Show {
            let heard = if row.heard >= 0.97 { "  \u{2022}  Played".to_string() } else if row.heard > 0.02 { format!("  \u{2022}  {} min left", ((1.0 - row.heard) * row.seconds / 60.0).ceil() as u64) } else { String::new() };
            format!("{}{heard}", date(&row.by))
        } else {
            row.by.clone()
        };
        let end = canvas.text_in(fonts, Face::Regular, 15.0, text_left, (y + 51) as f32, room, GREY, &cues::clean(&under));
        if detail.kind == Kind::Show && row.heard > 0.02 && row.heard < 0.97 {
            canvas.round([end as i32 + 14, y + 44, 110, 4], 2.0, [90, 90, 90, 255]);
            canvas.round([end as i32 + 14, y + 44, (110.0 * row.heard) as i32, 4], 2.0, accent);
        }
    }
}

/// A button of the pad as a coloured disc with its letter, or a key as a small plate with its name.
fn key(canvas: &mut Canvas, fonts: &Fonts, name: &str, x: f32, y: f32) {
    let colour = match name {
        "A" => Some([107, 190, 69, 255]),
        "B" => Some([228, 58, 47, 255]),
        "X" => Some([47, 127, 222, 255]),
        "Y" => Some([243, 183, 0, 255]),
        _ => None,
    };
    match colour {
        Some(colour) => {
            canvas.circle(x + 13.0, y + 13.0, 13.0, colour);
            canvas.text_mid(fonts, Face::Bold, 17.0, x + 13.0, y + 19.0, BLACK, name);
        }
        None => {
            let wide = key_width(fonts, name);
            canvas.round([x as i32, y as i32, wide as i32, 26], 6.0, [230, 230, 230, 255]);
            canvas.text_mid(fonts, Face::Bold, 15.0, x + wide / 2.0, y + 19.0, BLACK, name);
        }
    }
}

fn key_width(fonts: &Fonts, name: &str) -> f32 {
    if matches!(name, "A" | "B" | "X" | "Y") { 26.0 } else { (fonts.width(Face::Bold, 15.0, name) + 16.0).round() }
}

/// The cover of `entry` as a square of `size`, a plain square until it has come, a heart for the liked songs.
pub(crate) fn cover(canvas: &mut Canvas, covers: &Covers, entry: &Entry, x: i32, y: i32, size: u32, radius: f32) {
    if entry.uri.ends_with(":collection") {
        return canvas.image(&drawn_once(("liked", size), || liked(size)), x, y, radius);
    }
    match covers.get(&entry.image, size) {
        Some(image) => canvas.image(&image, x, y, radius),
        None => {
            canvas.round([x, y, size as i32, size as i32], radius, NO_COVER);
            canvas.circle(x as f32 + size as f32 / 2.0, y as f32 + size as f32 / 2.0, size as f32 * 0.16, [70, 70, 70, 255]);
            canvas.circle(x as f32 + size as f32 / 2.0, y as f32 + size as f32 / 2.0, size as f32 * 0.05, NO_COVER);
        }
    }
}

/// `entry` with its small picture for its cover, for where it is shown small.
pub(crate) fn small(entry: &Entry) -> Entry {
    Entry { image: if entry.thumb.is_empty() { entry.image.clone() } else { entry.thumb.clone() }, uri: entry.uri.clone(), ..Entry::default() }
}

fn thumb(canvas: &mut Canvas, covers: &Covers, entry: &Entry, x: i32, y: i32) {
    cover(canvas, covers, &Entry { uri: String::new(), ..small(entry) }, x, y, THUMB, 4.0);
}

/// The liked songs' cover: violet running to pale green, with a white heart.
fn liked(size: u32) -> RgbaImage {
    let side = size as f32;
    RgbaImage::from_fn(size, size, |x, y| {
        let along = (x as f32 + y as f32) / (2.0 * side);
        let mix = |from: f32, to: f32| (from + (to - from) * along) as u8;
        // Four looks at each pixel smooth the heart's edge.
        let inside = [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)].iter().filter(|(dx, dy)| {
            let (hx, hy) = (((x as f32 + dx) / side - 0.5) * 4.6, (0.47 - (y as f32 + dy) / side) * 4.6);
            (hx * hx + hy * hy - 1.0).powi(3) - hx * hx * hy.powi(3) < 0.0
        });
        let heart = inside.count() as f32 / 4.0;
        let over = |under: u8| (f32::from(under) + (255.0 - f32::from(under)) * heart) as u8;
        image::Rgba([over(mix(69.0, 142.0)), over(mix(10.0, 200.0)), over(mix(245.0, 190.0)), 255])
    })
}

/// A picture that takes a while to work out, worked out once.
fn drawn_once(key: (&'static str, u32), draw: impl FnOnce() -> RgbaImage) -> Arc<RgbaImage> {
    static DRAWN: Mutex<Vec<((&str, u32), Arc<RgbaImage>)>> = Mutex::new(Vec::new());
    let mut drawn = DRAWN.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some((_, image)) = drawn.iter().find(|(known, _)| *known == key) {
        return image.clone();
    }
    let image = Arc::new(draw());
    drawn.push((key, image.clone()));
    image
}

/// The station's own sign, or with the YouTube Music window as its source that one's.
fn sign(canvas: &mut Canvas, app: App, x: f32, y: f32, size: f32) {
    if app.is_window() { crate::ytmusic::draw_sign(canvas, x, y, size) } else { logo(canvas, x, y, size) }
}

/// A green disc with three level bars: the station's own sign.
pub(crate) fn logo(canvas: &mut Canvas, x: f32, y: f32, size: f32) {
    let image = drawn_once(("logo", size as u32), || {
        let mut own = Canvas::new(size as u32, size as u32);
        draw_logo(&mut own, 0.0, 0.0, size);
        RgbaImage::from_raw(own.width, own.height, own.pixels).unwrap_or_default()
    });
    for (column, row, pixel) in image.enumerate_pixels() {
        canvas.blend(x as i32 + column as i32, y as i32 + row as i32, pixel.0, 1.0);
    }
}

pub(crate) fn draw_logo(canvas: &mut Canvas, x: f32, y: f32, size: f32) {
    canvas.circle(x + size / 2.0, y + size / 2.0, size / 2.0, GREEN);
    let wide = size * 0.11;
    for (at, tall) in [(0.28, 0.24), (0.445, 0.5), (0.61, 0.14)] {
        let (left, top) = (x + size * at, y + size * (0.5 - tall / 2.0));
        canvas.round([left.round() as i32, top.round() as i32, wide.round() as i32, (size * tall).round() as i32], wide / 2.0, [18, 18, 18, 255]);
    }
}

/// "2026-01-02" as "Jan 2, 2026".
pub(crate) fn date(text: &str) -> String {
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let parts: Vec<u32> = text.split('-').filter_map(|part| part.parse().ok()).collect();
    match parts[..] {
        [year, month, day] if (1..=12).contains(&month) => format!("{} {day}, {year}", MONTHS[month as usize - 1]),
        _ => text.to_string(),
    }
}

/// The frame as the game would draw it, over `under`: for the previews made without the game.
pub fn preview(under: &Canvas, layers: &[Layer; 2], sprites: &[Sprite]) -> Canvas {
    let mut frame = under.clone();
    for sprite in sprites {
        frame.sprite(&layers[sprite.layer].canvas, sprite.area, sprite.color, sprite.part);
    }
    frame
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rounded_piece_keeps_its_corners_and_covers_the_whole_area() {
        let sprites = nine(ROUND_AT, [100.0, 200.0, 300.0, 80.0], WHITE);
        assert_eq!(sprites.len(), 9);
        assert_eq!(sprites[0].area, [100.0, 200.0, 16.0, 16.0]);
        assert_eq!(sprites[4].area, [116.0, 216.0, 268.0, 48.0]);
        assert_eq!(sprites[8].area, [384.0, 264.0, 16.0, 16.0]);
        assert_eq!(nine(ROUND_AT, [0.0, 0.0, 12.0, 12.0], WHITE).len(), 4);
    }

    #[test]
    fn everything_fits_in_the_panel_and_the_panel_on_the_screen_and_a_date_reads_as_one() {
        let last = card_rect(GRID_ROWS * COLUMNS - 1);
        assert!(last[0] + last[2] <= RIGHT as f32 && last[1] + last[3] <= HINTS_TOP as f32);
        let row = row_rect(LIST_ROWS - 1);
        assert!(row[1] + row[3] <= HINTS_TOP as f32);
        assert_eq!(button_rect(1)[0] + BUTTON[0] as f32, RIGHT as f32);
        assert!(button_rect(0)[0] + (BUTTON[0] as f32) < button_rect(1)[0]);
        assert!(NOW[1] + NOW[3] <= HINTS_TOP && NOW[0] + NOW[2] <= LEFT);
        let setting = setting_rect(2 + crate::prefs::ROWS - 1);
        assert!(setting[1] + setting[3] <= HINTS_TOP as f32 && setting_rect(0)[1] >= (TAB_TOP + TAB_HEIGHT) as f32);
        assert!(PANEL_AT[0] + PANEL[0] as f32 <= WIDTH && PANEL_AT[1] + PANEL[1] as f32 <= HEIGHT);
        // What the Spotify app plays, large: the clocks end with the cover, the line under it is clear of both it and the hints.
        let cover_foot = PLAYING_TOP + PLAYING_COVER as i32;
        assert!(PLAYING_BAR + 12 + DIGIT[1] as i32 <= cover_foot && cover_foot + 40 <= PLAYING_FOOT && PLAYING_FOOT + 20 <= HINTS_TOP && PLAYING_TEXT + 600 <= RIGHT);
        assert_eq!((state_of(&Now::default()), state_of(&Now { paused: true, ..Now::default() })), ("", "Paused"));
        assert_eq!(date("2026-01-02"), "Jan 2, 2026");
        assert_eq!(date("2026"), "2026");
    }

    #[test]
    fn home_fits_its_tiles_and_shelves_and_scrolls_a_part_at_a_time() {
        let cards = |count: usize| vec![Entry::default(); count];
        let shelves = [Shelf { title: "", cards: cards(TILE_COLUMNS * TILE_ROWS) }, Shelf { title: "One", cards: cards(SHELF) }, Shelf { title: "Two", cards: cards(SHELF) }, Shelf { title: "Three", cards: cards(2) }];
        // At the top: the tiles and the first shelf whole, the second beginning under them.
        let last_tile = home_rect(&shelves, 0, TILE_COLUMNS * TILE_ROWS - 1, 0);
        assert_eq!((last_tile[0] + last_tile[2], home_rect(&shelves, 0, 0, 0)[1]), (RIGHT as f32, GRID_TOP as f32));
        let last_cover = home_rect(&shelves, 1, SHELF - 1, 0);
        assert_eq!(last_cover[0] + last_cover[2], RIGHT as f32);
        assert!(last_cover[1] + last_cover[3] <= (VIEW_BOTTOM - FADE) as f32 && home_rect(&shelves, 2, 0, 0)[1] < VIEW_BOTTOM as f32);
        assert_eq!((scrolled(&shelves, 0), scrolled(&shelves, 1)), (0, 0));
        // Further down, the shelf before the listener's leads and theirs is whole under it.
        for on in 2..shelves.len() {
            let scroll = scrolled(&shelves, on);
            let (before, theirs) = (home_rect(&shelves, on - 1, 0, scroll), home_rect(&shelves, on, 0, scroll));
            assert_eq!(before[1], (GRID_TOP + SHELF_HEAD) as f32);
            assert!(theirs[1] + theirs[3] <= VIEW_BOTTOM as f32);
        }
        assert!(WASH[0] >= NOW[0] + NOW[2] && WASH[0] + WASH[2] <= PANEL[0] as i32 && (DISC_AT[0] + DISC) as u32 <= PARTS[0] && DISC_AT[0] >= RING_AT[0] + SLICE && DISC_AT[1] + DISC <= DIGITS_AT[1]);
        let [red, green, blue] = tone(&RgbaImage::from_pixel(4, 4, image::Rgba([200, 40, 40, 255])));
        assert!((148..=150).contains(&red) && green == blue && green < 12);
    }
}
