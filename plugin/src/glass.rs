//! The Spotify app on the game's phone, as it looks: a portrait page laid over the phone's glass, with what
//! is playing and the library. The game cannot be made to draw onto the glass itself, so the page is flat
//! sprites put where the glass is: `Place` says where that is for a pose (in a car, on foot) and lays the
//! parts of the page out there, turned as the phone is held. `Nav` is where the listener is on the pages and
//! what the phone's buttons do; `Glass` paints the page into a picture and gives the sprites the game draws.

use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::browse::{self, Asked, Browser, Detail, Kind, kind_of};
use crate::covers::Covers;
use crate::cues;
use crate::library::{Library, Listing, Source};
use crate::paint::{Canvas, Color, Face, Fonts, WHITE, clock};
use crate::screen::{self, Layer, Look, Sprite};
use crate::soloist::{App, Now};
use crate::webapi::Entry;

/// The newer page (a bar at the foot, what plays above it, the sections' pages), painted for `app`.
#[path = "app_view.rs"]
pub mod app_view;
#[path = "glass_rest.rs"]
mod rest;

/// The page as it is painted; the game stretches it over the glass.
pub const PAGE: [u32; 2] = [540, 920];
const W: i32 = PAGE[0] as i32;
const H: i32 = PAGE[1] as i32;

/// Where the phone's glass is in the game's picture for one way of holding it: its middle, its width and
/// height (parts of a 16 to 9 picture), and how far its sides lean (degrees, clockwise). The game turns a
/// sprite in the screen's own measures, as if the screen were square: on a wide screen a turned page's
/// sides lean more than its top does, which is also how a phone held at a slant looks.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Place {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub turn: f32,
}

impl Place {
    /// At the wheel, seen with the driver's eyes: the phone is held upright at the right.
    pub const CAR: Place = Place { x: 0.688, y: 0.532, w: 0.218, h: 0.653, turn: 0.0 };
    /// On foot with the camera level: nearly where it is at the wheel (set in the game with the card).
    pub const FOOT: Place = Place { x: 0.707, y: 0.548, w: 0.201, h: 0.620, turn: 0.0 };
    /// "0.686 0.527 0.213 0.646 0": five numbers, with spaces or commas between them.
    pub fn read(text: &str) -> Option<Place> {
        let numbers: Vec<f32> = text.split([' ', ',', '\t']).filter(|part| !part.is_empty()).map(|part| part.parse().ok()).collect::<Option<_>>()?;
        let [x, y, w, h, turn] = numbers[..] else {
            return None;
        };
        let sound = (0.0..=1.0).contains(&x) && (0.0..=1.0).contains(&y) && (0.02..=1.0).contains(&w) && (0.02..=1.0).contains(&h) && (-90.0..=90.0).contains(&turn);
        sound.then_some(Place { x, y, w, h, turn })
    }

    pub fn written(&self) -> String {
        format!("{} {} {} {} {}", self.x, self.y, self.w, self.h, self.turn)
    }
}

/// The glass as it is seen: its four corners on the screen, and the way from the page onto them. Seen at a
/// slant the glass is no rectangle (the near side is longer), so each part of the page is laid where that
/// part of the glass is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Quad {
    /// Top left, top right, bottom right, bottom left, as parts of the screen.
    pub corners: [[f32; 2]; 4],
    /// Takes a point of the page (0 to 1 across, 0 to 1 down) to the screen measured in its own height:
    /// x = (a u + b v + c) / (g u + h v + 1), y = (d u + e v + f) / (g u + h v + 1).
    map: [f32; 8],
    /// How wide the game's picture is for its height.
    shape: f32,
}

impl Quad {
    /// The glass with its corners (top left, top right, bottom right, bottom left) at these parts of the
    /// screen. None when they are no glass to speak of: too small (the phone far off in the hand, as the
    /// camera behind the player shows it), too large, or folded over.
    pub fn from_corners(corners: [[f32; 2]; 4], shape: f32) -> Option<Quad> {
        let [tl, tr, br, bl] = corners.map(|[x, y]| [x * shape, y]);
        let side = |from: [f32; 2], to: [f32; 2]| (to[0] - from[0]).hypot(to[1] - from[1]);
        let (wide, tall) = ((side(tl, tr) + side(bl, br)) / 2.0 / shape, (side(tl, bl) + side(tr, br)) / 2.0);
        if !(0.02..=1.0).contains(&wide) || !(0.02..=1.0).contains(&tall) {
            return None;
        }
        Quad::through(corners, shape)
    }

    /// The glass at a place set by hand: a rectangle, turned about its middle.
    pub fn of(place: Place, shape: f32) -> Quad {
        let (sin, cos) = place.turn.to_radians().sin_cos();
        let (half_w, half_h) = (place.w * shape / 2.0, place.h / 2.0);
        let corner = |across: f32, down: f32| [place.x + (across * half_w * cos - down * half_h * sin) / shape, place.y + across * half_w * sin + down * half_h * cos];
        let corners = [corner(-1.0, -1.0), corner(1.0, -1.0), corner(1.0, 1.0), corner(-1.0, 1.0)];
        let upright = Quad { corners, map: [place.w * shape, 0.0, (place.x - place.w / 2.0) * shape, 0.0, place.h, place.y - place.h / 2.0, 0.0, 0.0], shape };
        Quad::through(corners, shape).unwrap_or(upright)
    }

    fn through(corners: [[f32; 2]; 4], shape: f32) -> Option<Quad> {
        let [tl, tr, br, bl] = corners.map(|[x, y]| [x * shape, y]);
        let (dx1, dy1, dx2, dy2) = (tr[0] - br[0], tr[1] - br[1], bl[0] - br[0], bl[1] - br[1]);
        let (sx, sy) = (tl[0] - tr[0] + br[0] - bl[0], tl[1] - tr[1] + br[1] - bl[1]);
        let det = dx1 * dy2 - dy1 * dx2;
        if det.abs() < 1e-9 {
            return None;
        }
        let (g, h) = ((sx * dy2 - sy * dx2) / det, (dx1 * sy - dy1 * sx) / det);
        // All of a glass that is looked at lies in front of the eye.
        if !(g.is_finite() && h.is_finite()) || g < -0.8 || h < -0.8 || g + h < -0.8 {
            return None;
        }
        Some(Quad { corners, map: [tr[0] - tl[0] + g * tr[0], bl[0] - tl[0] + h * bl[0], tl[0], tr[1] - tl[1] + g * tr[1], bl[1] - tl[1] + h * bl[1], tl[1], g, h], shape })
    }

    /// The four corners, for the log.
    pub fn written(&self) -> String {
        self.corners.iter().map(|[x, y]| format!("{x:.4} {y:.4}")).collect::<Vec<_>>().join(", ")
    }

    /// Where the page's point `u` across and `v` down is, the screen measured in its own height.
    fn at(&self, u: f32, v: f32) -> [f32; 2] {
        let [a, b, c, d, e, f, g, h] = self.map;
        let under = g * u + h * v + 1.0;
        [(a * u + b * v + c) / under, (d * u + e * v + f) / under]
    }

    /// Where a part of the page (left, top, width, height in the page's pixels) is on the screen: its
    /// middle and its size as parts of the screen, and the turn about its middle as the game's sprite call
    /// takes it (radians, counter-clockwise). The game turns a sprite in parts of the screen, as if the
    /// screen were square: on a wide screen a turned sprite's sides lean more than its top slopes. The
    /// turn given makes the sides lean as the glass's do; the top then slopes too little, which is why
    /// the page is drawn in narrow parts (`laid`), each at its own height.
    pub fn lay(&self, [x, y, w, h]: [f32; 4]) -> ([f32; 2], [f32; 2], f32) {
        let (page_w, page_h) = (PAGE[0] as f32, PAGE[1] as f32);
        let (u, v) = ((x + w / 2.0) / page_w, (y + h / 2.0) / page_h);
        // How the glass runs here: across the part and down it (a part without a size: a little of the page).
        let (du, dv) = (if w > 0.0 { w / page_w / 2.0 } else { 0.02 }, if h > 0.0 { h / page_h / 2.0 } else { 0.02 });
        let (left, right, top, bottom) = (self.at(u - du, v), self.at(u + du, v), self.at(u, v - dv), self.at(u, v + dv));
        let (across, down) = ([right[0] - left[0], right[1] - left[1]], [bottom[0] - top[0], bottom[1] - top[1]]);
        let lean = if down[1].abs() < 1e-6 { 0.0 } else { -down[0] / down[1] };
        let turn = (lean / self.shape).atan();
        let (sin, cos) = turn.sin_cos();
        // As wide as the glass is here between its two sides, so that parts side by side meet; as long as it is down them.
        let size = [if w > 0.0 { cos * (across[0] + across[1] * lean) / self.shape } else { 0.0 }, if h > 0.0 { down[0].hypot(down[1]) / (sin * self.shape).hypot(cos) } else { 0.0 }];
        let middle = self.at(u, v);
        ([middle[0] / self.shape, middle[1]], size, -turn)
    }
}

impl Quad {
    /// As `lay`, for a part that is long and thin (a line along the page, a side of the border): one sprite
    /// from the line's one end on the glass to its other, turned so that its long sides run as the line
    /// does. A straight line on the page is a straight line on the glass however it is held, so the sprite
    /// lies exactly along it; its short ends lean a little wrongly, which does not show on something thin.
    pub fn lay_line(&self, [x, y, w, h]: [f32; 4]) -> ([f32; 2], [f32; 2], f32) {
        let (page_w, page_h) = (PAGE[0] as f32, PAGE[1] as f32);
        let wide = w >= h;
        let (from, to) = if wide { ([x / page_w, (y + h / 2.0) / page_h], [(x + w) / page_w, (y + h / 2.0) / page_h]) } else { ([(x + w / 2.0) / page_w, y / page_h], [(x + w / 2.0) / page_w, (y + h) / page_h]) };
        let (start, end) = (self.at(from[0], from[1]), self.at(to[0], to[1]));
        let (run, middle) = ([end[0] - start[0], end[1] - start[1]], [(start[0] + end[0]) / 2.0, (start[1] + end[1]) / 2.0]);
        let long = run[0].hypot(run[1]);
        // As thick as the glass's band is at the line's middle, measured straight across the line.
        let (um, vm) = ((from[0] + to[0]) / 2.0, (from[1] + to[1]) / 2.0);
        let (one, other) = if wide { (self.at(um, vm - h / page_h / 2.0), self.at(um, vm + h / page_h / 2.0)) } else { (self.at(um - w / page_w / 2.0, vm), self.at(um + w / page_w / 2.0, vm)) };
        let thick = if long > 0.0 { (run[0] * (other[1] - one[1]) - run[1] * (other[0] - one[0])).abs() / long } else { 0.0 };
        let centre = [middle[0] / self.shape, middle[1]];
        if wide {
            let turn = (if run[0].abs() < 1e-6 { 0.0 } else { run[1] / run[0] } * self.shape).atan();
            let (sin, cos) = turn.sin_cos();
            let along = (self.shape * cos).hypot(sin);
            (centre, [long / along, thick * along / self.shape], -turn)
        } else {
            let turn = (if run[1].abs() < 1e-6 { 0.0 } else { -run[0] / run[1] } / self.shape).atan();
            let (sin, cos) = turn.sin_cos();
            let along = (self.shape * sin).hypot(cos);
            (centre, [thick * along / self.shape, long / along], -turn)
        }
    }
}

/// A sprite as the game is to draw it: its middle and size (parts of the screen), its turn, its tint and
/// the part of its layer's picture.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Drawn {
    pub layer: usize,
    pub centre: [f32; 2],
    pub size: [f32; 2],
    pub heading: f32,
    pub color: Color,
    pub part: [f32; 4],
}

/// The widest and the tallest part of the page that is drawn as one sprite, in the page's pixels: narrow,
/// because a turned sprite's top slopes too little (each narrow part is at its own height instead), and
/// not too tall, because the far end of a glass seen at a slant is shorter than the near one. And how far
/// each part of the page's ground reaches into its neighbours, so that no line of the glass shows between
/// two of them.
const CELL: [f32; 2] = [27.0, 154.0];
const LAP: f32 = 3.0;
/// A piece laid over the page that is no wider than this is drawn whole.
const WHOLE: f32 = 130.0;
/// A piece no thicker than this (a line, a side of the border) is drawn whole along its length: one
/// sprite lies exactly along a line of the glass, where parts side by side would show a step each.
const THIN: f32 = 10.0;

/// The sprites of a page as the game draws them on the glass. A sprite is a rectangle, the glass seen at
/// a slant is not: whatever is wider or taller than a part is cut into parts, each laid where its part of
/// the glass is. The pieces laid over the page do not reach into each other (some are see-through, which
/// would show).
pub fn laid(sprites: &[Sprite], quad: &Quad) -> Vec<Drawn> {
    let mut drawn = Vec::new();
    for sprite in sprites {
        let [x, y, w, h] = sprite.area;
        // A small piece (a button's ring, a digit) stays whole: cut, its thin lines would show a step at each cut.
        let thin = sprite.layer == PIECES_LAYER && w.min(h) <= THIN && w.max(h) > WHOLE;
        if thin {
            let (centre, size, heading) = quad.lay_line(sprite.area);
            drawn.push(Drawn { layer: sprite.layer, centre, size, heading, color: sprite.color, part: sprite.part });
            continue;
        }
        let cut = w > 0.0 && h > 0.0 && (sprite.layer != PIECES_LAYER || w > WHOLE);
        let lap = if sprite.layer == PIECES_LAYER { 0.0 } else { LAP };
        let (columns, rows) = if cut { ((w / CELL[0]).ceil().max(1.0) as usize, (h / CELL[1]).ceil().max(1.0) as usize) } else { (1, 1) };
        // From the `at`th cut of `of` along a side of `length` from `from`, reaching `lap` into the neighbour.
        let edge = |from: f32, length: f32, at: usize, of: usize, lap: f32| from + length * at as f32 / of as f32 + if at == 0 || at == of { 0.0 } else { lap };
        for row in 0..rows {
            for column in 0..columns {
                let (left, right) = (edge(x, w, column, columns, -lap), edge(x, w, column + 1, columns, lap));
                let (top, bottom) = (edge(y, h, row, rows, -lap), edge(y, h, row + 1, rows, lap));
                let [u1, v1, u2, v2] = sprite.part;
                let part = if cut { [u1 + (u2 - u1) * (left - x) / w, v1 + (v2 - v1) * (top - y) / h, u1 + (u2 - u1) * (right - x) / w, v1 + (v2 - v1) * (bottom - y) / h] } else { sprite.part };
                let (centre, size, heading) = quad.lay([left, top, right - left, bottom - top]);
                drawn.push(Drawn { layer: sprite.layer, centre, size, heading, color: sprite.color, part });
            }
        }
    }
    drawn
}

/// The glass in the phone's own measures: its middle (metres from the middle of the phone's model, along
/// the model's axes), and from there to the middle of its right edge and of its top edge. With it the
/// glass is found on the screen in every frame, wherever the hand holds the phone.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pane {
    pub middle: [f32; 3],
    pub right: [f32; 3],
    pub up: [f32; 3],
}

impl Pane {
    /// Not measured.
    pub const NONE: Pane = Pane { middle: [0.0; 3], right: [0.0; 3], up: [0.0; 3] };
    /// The phone of 1.0.2.1 (model 0x27FF07A669B198F4), worked out from the probe's marks in the game: the
    /// glass faces along the model's y, is some 8.4 cm wide (x) and 14.3 cm tall (z), a centimetre above
    /// the model's middle.
    pub const PHONE: Pane = Pane { middle: [0.0026, 0.0, 0.0096], right: [0.0418, 0.0, 0.0], up: [0.0, 0.0, 0.0714] };

    pub fn is_set(&self) -> bool {
        self.right != [0.0; 3] && self.up != [0.0; 3]
    }

    /// Nine numbers: the middle, to the right edge, to the top edge.
    pub fn read(text: &str) -> Option<Pane> {
        let numbers: Vec<f32> = text.split([' ', ',', '\t']).filter(|part| !part.is_empty()).map(|part| part.parse().ok()).collect::<Option<_>>()?;
        let [a, b, c, d, e, f, g, h, i] = numbers[..] else {
            return None;
        };
        numbers.iter().all(|number| number.abs() <= 1.0).then_some(Pane { middle: [a, b, c], right: [d, e, f], up: [g, h, i] })
    }

    pub fn written(&self) -> String {
        [self.middle, self.right, self.up].iter().flatten().map(f32::to_string).collect::<Vec<_>>().join(" ")
    }

    /// The glass's corners in the phone's measures: top left, top right, bottom right, bottom left.
    pub fn corners(&self) -> [[f32; 3]; 4] {
        let at = |across: f32, upwards: f32| [0, 1, 2].map(|axis| self.middle[axis] + across * self.right[axis] + upwards * self.up[axis]);
        [at(-1.0, 1.0), at(1.0, 1.0), at(1.0, -1.0), at(-1.0, -1.0)]
    }
}

pub const TABS: [&str; 5] = ["Playing", "Home", "Playlists", "Albums", "Podcasts"];
pub const PLAYING: usize = 0;
/// The kinds of `browse` the tabs after the first show: Home, playlists, albums, podcasts.
const KINDS: [usize; 4] = [browse::HOME, browse::PLAYLISTS, 3, 2];
/// Rows of a list in view, and of what was opened.
pub const LIST_ROWS: usize = 9;
pub const DETAIL_ROWS: usize = 7;
/// The buttons under what plays: the song before, pause, the next song.
pub const CONTROLS: usize = 3;

/// A button of the phone.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Press {
    Up,
    Down,
    Left,
    Right,
    Take,
    Back,
}

/// What a press asks of the station.
#[derive(Debug, Clone, PartialEq)]
pub enum Did {
    Nothing,
    Asked(Asked),
    /// The next song (true) or the one before.
    Skip(bool),
    /// Back with nothing open: the app is left.
    Leave,
    /// The song or episode is to play after what plays: the button that takes was kept down on it.
    Queue(Entry),
}

/// A row of a tab: a title over a part of Home, or something to open.
#[derive(Debug, Clone, PartialEq)]
pub enum Row {
    Head(&'static str),
    Card(Entry),
}

/// The rows of the tab numbered `tab`, as far as the library knows them.
pub fn rows(tab: usize, library: &Library) -> Vec<Row> {
    let Some(kind) = tab.checked_sub(1).and_then(|kind| KINDS.get(kind)) else {
        return Vec::new();
    };
    if *kind != browse::HOME {
        return Browser::on(*kind, 0).cards(library).into_iter().map(Row::Card).collect();
    }
    let mut rows = Vec::new();
    for shelf in browse::home(library) {
        rows.push(Row::Head(if shelf.title.is_empty() { "Jump back in" } else { shelf.title }));
        rows.extend(shelf.cards.into_iter().map(Row::Card));
    }
    rows
}

/// Where the listener is in the app.
#[derive(Debug, Clone, PartialEq)]
pub struct Nav {
    pub tab: usize,
    /// On the row of tabs, not in the page under it.
    pub on_tabs: bool,
    /// The button under what plays that they are on.
    pub control: usize,
    /// Per tab: the row they are on, and the first row in view.
    at: [usize; TABS.len()],
    first: [usize; TABS.len()],
    /// A playlist, album or show, opened.
    pub detail: Option<Detail>,
}

impl Default for Nav {
    /// As the app opens: on what plays, on its pause button.
    fn default() -> Nav {
        Nav { tab: PLAYING, on_tabs: false, control: 1, at: [0; TABS.len()], first: [0; TABS.len()], detail: None }
    }
}

impl Nav {
    pub fn at(&self) -> usize {
        self.at[self.tab]
    }

    pub fn first(&self) -> usize {
        self.first[self.tab]
    }

    /// The lists the tab in view is made of are asked for, so that they are there when it is entered.
    fn warm(&self, library: &Library) {
        rows(self.tab, library);
    }

    /// From the row of tabs into the page: onto its first row that can be opened, when it has one.
    fn enter(&mut self, library: &Library) {
        if self.tab == PLAYING {
            self.on_tabs = false;
            return;
        }
        let rows = rows(self.tab, library);
        let card = |at: usize| matches!(rows.get(at), Some(Row::Card(_)));
        if !card(self.at[self.tab]) {
            let Some(first) = (0..rows.len()).find(|at| card(*at)) else {
                return;
            };
            self.at[self.tab] = first;
        }
        self.on_tabs = false;
        self.keep_in_view(&rows);
    }

    /// The row the listener is on stays in view, and a title over it with it.
    fn keep_in_view(&mut self, rows: &[Row]) {
        let at = self.at[self.tab];
        let lead = if at > 0 && matches!(rows.get(at - 1), Some(Row::Head(_))) { at - 1 } else { at };
        self.first[self.tab] = self.first[self.tab].clamp((at + 1).saturating_sub(LIST_ROWS), lead);
    }

    pub fn press(&mut self, press: Press, library: &Library) -> Did {
        if press == Press::Back {
            return if self.detail.take().is_some() { Did::Nothing } else { Did::Leave };
        }
        if let Some(detail) = &mut self.detail {
            let listing = library.get(&detail.source);
            let count = listing.rows.len();
            let buttons = if detail.kind == Kind::Show { 0 } else { browse::BUTTONS };
            match (press, detail.button) {
                (Press::Left, Some(button)) => detail.button = Some(button.saturating_sub(1)),
                (Press::Right, Some(button)) => detail.button = Some((button + 1).min(buttons.saturating_sub(1))),
                (Press::Down, Some(_)) if count > 0 => detail.button = None,
                (Press::Take, Some(0)) => return Did::Asked(Asked::Play { uri: detail.head.uri.clone(), context: None, title: detail.head.title.clone() }),
                (Press::Take, Some(_)) => return Did::Asked(Asked::Shuffle),
                (Press::Up, None) if detail.at == 0 && buttons > 0 => detail.button = Some(0),
                (Press::Up, None) => detail.at = detail.at.saturating_sub(1),
                (Press::Down, None) => detail.at = (detail.at + 1).min(count.saturating_sub(1)),
                (Press::Take, None) => {
                    if let Some(row) = listing.rows.get(detail.at) {
                        return Did::Asked(Asked::Play { uri: row.uri.clone(), context: Some(detail.head.uri.clone()), title: row.title.clone() });
                    }
                }
                _ => {}
            }
            detail.first = detail.first.clamp((detail.at + 1).saturating_sub(DETAIL_ROWS), detail.at);
            return Did::Nothing;
        }
        if self.on_tabs {
            match press {
                Press::Left => self.tab = self.tab.saturating_sub(1),
                Press::Right => self.tab = (self.tab + 1).min(TABS.len() - 1),
                Press::Down | Press::Take => self.enter(library),
                _ => {}
            }
            self.warm(library);
            return Did::Nothing;
        }
        if self.tab == PLAYING {
            match press {
                Press::Left => self.control = self.control.saturating_sub(1),
                Press::Right => self.control = (self.control + 1).min(CONTROLS - 1),
                Press::Up => self.on_tabs = true,
                Press::Take => {
                    return match self.control {
                        0 => Did::Skip(false),
                        1 => Did::Asked(Asked::Pause),
                        _ => Did::Skip(true),
                    };
                }
                _ => {}
            }
            return Did::Nothing;
        }
        let rows = rows(self.tab, library);
        let at = self.at[self.tab].min(rows.len().saturating_sub(1));
        let card = |at: usize| matches!(rows.get(at), Some(Row::Card(_)));
        match press {
            Press::Up => match (0..at).rev().find(|above| card(*above)) {
                Some(above) => self.at[self.tab] = above,
                None => self.on_tabs = true,
            },
            Press::Down => self.at[self.tab] = (at + 1..rows.len()).find(|below| card(*below)).unwrap_or(at),
            // Sideways in a list is the tab beside it.
            Press::Left | Press::Right => {
                self.tab = if press == Press::Left { self.tab - 1 } else { (self.tab + 1).min(TABS.len() - 1) };
                self.on_tabs = true;
                self.warm(library);
                return Did::Nothing;
            }
            Press::Take => {
                if let Some(Row::Card(card)) = rows.get(at) {
                    let kind = kind_of(&card.uri);
                    let source = if kind == Kind::Show { Source::Episodes(card.uri.clone()) } else { Source::Tracks(card.uri.clone()) };
                    library.get(&source);
                    // A show is opened to pick an episode; the rest to be played.
                    self.detail = Some(Detail { kind, head: card.clone(), source, at: 0, first: 0, button: (kind != Kind::Show).then_some(0) });
                }
            }
            Press::Back => {}
        }
        self.keep_in_view(&rows);
        Did::Nothing
    }
}

const GROUND: Color = [18, 18, 18, 255];
const BAR: Color = [40, 40, 40, 255];
const GREY: Color = screen::GREY;
const BLACK: Color = screen::BLACK;
/// What lies over the row the listener is on.
const FOCUS: Color = [255, 255, 255, 40];
/// The glass's corners are rounded; so are the page's.
const CORNER: f32 = 30.0;
const SIDE: i32 = 24;
const TAB_TOP: i32 = 58;
const TAB_HEIGHT: i32 = 36;
const BODY_TOP: i32 = 110;
const ROW: i32 = 76;
const THUMB: u32 = 60;
/// What plays, large: its cover, its two lines, the bar, the buttons, the two lines at the foot.
const NOW_COVER: u32 = 372;
const NOW_TOP: i32 = 122;
const NOW_BAR: [i32; 3] = [40, 614, 460];
const CONTROLS_Y: f32 = 724.0;
const CONTROLS_X: [f32; CONTROLS] = [150.0, 270.0, 390.0];
/// What was opened: its cover, its buttons, its rows.
const HEAD_COVER: u32 = 104;
const HEAD_TOP: i32 = 56;
const BUTTON: [i32; 2] = [150, 46];
const BUTTON_TOP: i32 = 176;
const DETAIL_TOP: i32 = 240;
/// What plays, small, at the foot of the other pages.
const MINI_TOP: i32 = 812;
const MINI: i32 = 84;

/// The picture of small pieces laid over the page: a plain block, the knob of the bar, what lies over a
/// row, the ring around a round button and around a long one, and the digits of the clocks.
const PARTS: [u32; 2] = [512, 256];
const PARTS_SIZE: [f32; 2] = [PARTS[0] as f32, PARTS[1] as f32];
const BLOCK: [f32; 4] = [4.0, 4.0, 24.0, 24.0];
const KNOB: [f32; 4] = [40.0, 8.0, 16.0, 16.0];
const ROW_PIECE: [f32; 4] = [0.0, 40.0, 508.0, 72.0];
const RING: [f32; 4] = [0.0, 120.0, 104.0, 104.0];
const LONG_RING: [f32; 4] = [120.0, 160.0, 158.0, 54.0];
const DIGITS_AT: [f32; 2] = [120.0, 120.0];
const DIGIT: [f32; 2] = [13.0, 30.0];
const DIGIT_LETTERS: &str = "0123456789:";
/// The dark border a display has along its edge, drawn around the page: it reaches `RIM_OUT` over the
/// page's edge (onto the glass's own border, soft there) and `RIM - RIM_OUT` into the page. The page's own
/// edge, which is laid in parts and steps a little from part to part, lies under it.
const RIM: f32 = 9.0;
const RIM_OUT: f32 = 2.0;
const RIM_FEATHER: f32 = 2.5;
const RIM_COLOR: Color = [7, 7, 9, 255];
/// Its pieces in the picture: a length of each side (top, foot, left, right) and the four corners (top
/// left, top right, foot right, foot left), each `CORNER + RIM_OUT` square.
const RIM_LONG: f32 = 64.0;
const RIM_SIDES: [[f32; 2]; 4] = [[296.0, 120.0], [296.0, 134.0], [296.0, 150.0], [312.0, 150.0]];
const RIM_CORNERS: [[f32; 2]; 4] = [[330.0, 150.0], [372.0, 150.0], [414.0, 150.0], [456.0, 150.0]];

const COVERS_EVERY: Duration = Duration::from_millis(250);

pub const PAGE_LAYER: usize = 0;
pub const PIECES_LAYER: usize = 1;
pub const CARD_LAYER: usize = 2;

pub struct Glass {
    fonts: Fonts,
    covers: Arc<Covers>,
    pub layers: [Layer; 3],
    /// What the page was last painted for, and the card.
    painted_for: String,
    carded_for: Option<String>,
    covers_seen: u32,
    covers_at: Instant,
}

impl Glass {
    /// None when the PC has no font we know.
    pub fn new(covers: Arc<Covers>) -> Option<Glass> {
        let fonts = Fonts::load()?;
        let layer = |name, [width, height]: [u32; 2]| Layer { name, canvas: Canvas::new(width, height), version: 0 };
        let mut pieces = layer("spotify_radio_phone_pieces", PARTS);
        paint_pieces(&mut pieces.canvas, &fonts);
        pieces.version = 1;
        Some(Glass { fonts, covers, layers: [layer("spotify_radio_phone_page", PAGE), pieces, layer("spotify_radio_phone_card", PAGE)], painted_for: String::new(), carded_for: None, covers_seen: 0, covers_at: Instant::now() })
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

    /// A card for finding where the glass is: a frame along the page's edge, a square of its own colour
    /// in each corner (red and green at the top, blue and yellow at the foot), a cross through its
    /// middle, and `label` on it. The glass shows through the rest.
    pub fn card(&mut self, label: &str) -> Vec<Sprite> {
        if self.carded_for.as_deref() != Some(label) {
            self.carded_for = Some(label.to_string());
            let Layer { canvas, version, .. } = &mut self.layers[CARD_LAYER];
            canvas.clear();
            const FRAME: Color = [255, 0, 255, 255];
            for edge in [[0, 0, W, 6], [0, H - 6, W, 6], [0, 0, 6, H], [W - 6, 0, 6, H]] {
                canvas.fill(edge, FRAME);
            }
            canvas.fill([W / 2 - 1, 0, 2, H], [255, 255, 255, 200]);
            canvas.fill([0, H / 2 - 1, W, 2], [255, 255, 255, 200]);
            for (corner, colour) in [([0, 0], [255, 0, 0, 255]), ([W - 48, 0], [0, 255, 0, 255]), ([0, H - 48], [0, 0, 255, 255]), ([W - 48, H - 48], [255, 255, 0, 255])] {
                canvas.fill([corner[0], corner[1], 48, 48], colour);
            }
            canvas.round([70, H / 2 - 60, W - 140, 44], 10.0, [0, 0, 0, 200]);
            canvas.text_mid(&self.fonts, Face::Bold, 22.0, W as f32 / 2.0, H as f32 / 2.0 - 30.0, WHITE, label);
            *version += 1;
        }
        vec![whole(CARD_LAYER)]
    }

    /// Debug: a picture of the size the phone's wallpapers have, with bands of colour and `label` on it.
    pub fn wall(&self, label: &str) -> Canvas {
        let mut canvas = Canvas::new(512, 1024);
        for (band, colour) in [[200, 30, 30, 255], [30, 160, 60, 255], [40, 70, 200, 255], [200, 180, 30, 255]].into_iter().enumerate() {
            canvas.fill([0, band as i32 * 256, 512, 256], colour);
        }
        canvas.fill([0, 0, 512, 8], [255, 0, 255, 255]);
        canvas.fill([0, 1016, 512, 8], [255, 0, 255, 255]);
        canvas.fill([0, 0, 8, 1024], [255, 0, 255, 255]);
        canvas.fill([504, 0, 8, 1024], [255, 0, 255, 255]);
        canvas.text_mid(&self.fonts, Face::Bold, 44.0, 256.0, 900.0, WHITE, label);
        canvas
    }

    /// The app's page as `app` walks it and `app_view` paints it: a bar at the foot with the sections,
    /// what plays above it, the section's page over them. The page below this one is the older one.
    #[allow(clippy::too_many_arguments)]
    pub fn app_page(&mut self, app: &crate::app::App, library: &Library, player: &crate::remote::View, now: &Now, look: Look, tuned: bool, said: &str) -> Vec<Sprite> {
        app_view::page(self, app, library, player, now, look, tuned, said)
    }

    /// The app's page. Moving within what is in view paints nothing anew. `tuned`: the listener's radio is
    /// on the station, so that they hear what plays. `said`: what was just done, said for a moment.
    pub fn page(&mut self, nav: &Nav, library: &Library, now: &Now, look: Look, tuned: bool, said: &str) -> Vec<Sprite> {
        let accent = look.accent;
        let fresh = self.covers_due();
        let playing = nav.tab == PLAYING && nav.detail.is_none();
        let rows = if playing || nav.detail.is_some() { Vec::new() } else { rows(nav.tab, library) };
        let listing = nav.detail.as_ref().map(|detail| library.get(&detail.source));
        let view = match (&nav.detail, &listing) {
            (Some(detail), Some(listing)) => format!("{:?} {} {} {}", detail.source, detail.first, listing.rows.len(), listing.done),
            _ => format!("{} {} {}", nav.tab, nav.first(), rows.len()),
        };
        let painted_for = format!("{view} {} {} {} {} {} {} {} {:?} {tuned} {said} {accent:?} {}", crate::larp::on_headphones(), library.version(), now.uri, now.paused, now.shuffle, now.cover, now.episode, now.app, library.connected());
        if painted_for != self.painted_for || fresh {
            self.painted_for = painted_for;
            let Layer { canvas, version, .. } = &mut self.layers[PAGE_LAYER];
            canvas.clear();
            canvas.round([0, 0, W, H], CORNER, GROUND);
            match (&nav.detail, &listing) {
                (Some(detail), Some(listing)) => paint_detail(canvas, &self.fonts, &self.covers, detail, listing, now, accent),
                _ => {
                    paint_top(canvas, &self.fonts);
                    paint_tabs(canvas, &self.fonts, nav.tab, accent);
                    if playing {
                        paint_playing(canvas, &self.fonts, &self.covers, now, accent, tuned);
                    } else {
                        paint_rows(canvas, &self.fonts, &self.covers, &rows, nav.first(), library);
                    }
                }
            }
            if !playing {
                paint_mini(canvas, &self.fonts, &self.covers, now);
            }
            if !said.is_empty() {
                let said = self.fonts.fit(Face::Bold, 16.0, said, (W - 96) as f32);
                let wide = (self.fonts.width(Face::Bold, 16.0, &said) + 40.0).round() as i32;
                canvas.round([(W - wide) / 2, 764, wide, 40], 20.0, [60, 60, 60, 255]);
                canvas.text_mid(&self.fonts, Face::Bold, 16.0, W as f32 / 2.0, 790.0, WHITE, &said);
            }
            *version += 1;
        }

        let mut sprites = vec![whole(PAGE_LAYER)];
        match (&nav.detail, &listing) {
            (Some(detail), Some(listing)) => match detail.button {
                Some(button) => sprites.push(piece(LONG_RING, grown(button_rect(button), 4.0), WHITE)),
                None if !listing.rows.is_empty() => sprites.push(piece(ROW_PIECE, row_rect(DETAIL_TOP, detail.at.saturating_sub(detail.first)), FOCUS)),
                None => {}
            },
            _ if nav.on_tabs => {
                let [x, y, w, h] = tab_rect(&self.fonts, nav.tab);
                sprites.push(block([x + 8.0, y + h + 4.0, w - 16.0, 3.0], WHITE));
            }
            _ if playing => {
                let reach = if nav.control == 1 { 52.0 } else { 40.0 };
                sprites.push(piece(RING, [CONTROLS_X[nav.control] - reach, CONTROLS_Y - reach, reach * 2.0, reach * 2.0], WHITE));
            }
            _ if !rows.is_empty() => {
                sprites.push(piece(ROW_PIECE, row_rect(BODY_TOP, nav.at().min(rows.len() - 1).saturating_sub(nav.first())), FOCUS));
                if rows.len() > LIST_ROWS {
                    let (track, all) = ((LIST_ROWS as i32 * ROW) as f32, rows.len() as f32);
                    sprites.push(block([(W - 9) as f32, BODY_TOP as f32 + track * nav.first() as f32 / all, 4.0, track * LIST_ROWS as f32 / all], [255, 255, 255, 80]));
                }
            }
            _ => {}
        }
        if !now.uri.is_empty() {
            let done = if now.length > 0.0 { (now.seconds / now.length).clamp(0.0, 1.0) as f32 } else { 0.0 };
            if playing {
                let [x, y, width] = NOW_BAR.map(|value| value as f32);
                sprites.extend([block([x, y, width, 4.0], [90, 90, 90, 255]), block([x, y, width * done, 4.0], accent), piece(KNOB, [x + width * done - 7.0, y - 5.0, 14.0, 14.0], WHITE)]);
                let (elapsed, length) = (clock(now.seconds), clock(now.length));
                sprites.extend(digits(&elapsed, x, y + 12.0));
                sprites.extend(digits(&length, x + width - length.len() as f32 * DIGIT[0], y + 12.0));
            } else {
                let [x, y, width] = [28.0, (MINI_TOP + MINI - 7) as f32, (W - 56) as f32];
                sprites.extend([block([x, y, width, 3.0], [90, 90, 90, 255]), block([x, y, width * done, 3.0], accent)]);
            }
        }
        sprites
    }
}

/// Debug: where the four marks of the gauge are on the page (their middles), and how large they are.
pub const GAUGE: [[f32; 2]; 4] = [[70.0, 70.0], [470.0, 70.0], [470.0, 850.0], [70.0, 850.0]];
pub const GAUGE_MARK: f32 = 30.0;

/// Debug: four marks of one colour well inside the glass. The glass's own edge and its picture stay in
/// view around them, so a film of the game shows both where the page is laid and where the glass is.
pub fn gauge() -> Vec<Sprite> {
    GAUGE.iter().map(|[x, y]| block([x - GAUGE_MARK / 2.0, y - GAUGE_MARK / 2.0, GAUGE_MARK, GAUGE_MARK], [255, 0, 255, 255])).collect()
}

/// The display's dark border around the page: a sprite along each side and one in each corner.
pub fn rim() -> Vec<Sprite> {
    let (w, h, corner, long) = (W as f32, H as f32, CORNER + RIM_OUT, RIM_LONG - 8.0);
    // The sides reach a little under the corners, so that no line of the glass shows where they meet.
    let (from, lap) = (CORNER - 1.5, 3.0);
    let [top, foot, left, right] = RIM_SIDES;
    let [top_left, top_right, foot_right, foot_left] = RIM_CORNERS;
    vec![
        piece([top[0] + 4.0, top[1], long, RIM], [from, -RIM_OUT, w - 2.0 * CORNER + lap, RIM], WHITE),
        piece([foot[0] + 4.0, foot[1], long, RIM], [from, h + RIM_OUT - RIM, w - 2.0 * CORNER + lap, RIM], WHITE),
        piece([left[0], left[1] + 4.0, RIM, long], [-RIM_OUT, from, RIM, h - 2.0 * CORNER + lap], WHITE),
        piece([right[0], right[1] + 4.0, RIM, long], [w + RIM_OUT - RIM, from, RIM, h - 2.0 * CORNER + lap], WHITE),
        piece([top_left[0], top_left[1], corner, corner], [-RIM_OUT, -RIM_OUT, corner, corner], WHITE),
        piece([top_right[0], top_right[1], corner, corner], [w - CORNER, -RIM_OUT, corner, corner], WHITE),
        piece([foot_right[0], foot_right[1], corner, corner], [w - CORNER, h - CORNER, corner, corner], WHITE),
        piece([foot_left[0], foot_left[1], corner, corner], [-RIM_OUT, h - CORNER, corner, corner], WHITE),
    ]
}

/// The plain block of the pieces' picture, as a part of it: for marks drawn straight onto the screen.
pub fn block_part() -> [f32; 4] {
    block([0.0; 4], WHITE).part
}

fn whole(layer: usize) -> Sprite {
    Sprite { layer, area: [0.0, 0.0, PAGE[0] as f32, PAGE[1] as f32], color: WHITE, part: [0.0, 0.0, 1.0, 1.0] }
}

/// A piece of the pieces' picture (left, top, width, height in it) over `area` of the page.
fn piece([x, y, w, h]: [f32; 4], area: [f32; 4], color: Color) -> Sprite {
    Sprite { layer: PIECES_LAYER, area, color, part: [x / PARTS_SIZE[0], y / PARTS_SIZE[1], (x + w) / PARTS_SIZE[0], (y + h) / PARTS_SIZE[1]] }
}

/// A plain rectangle of one colour.
fn block(area: [f32; 4], color: Color) -> Sprite {
    piece(BLOCK, area, color)
}

fn digits(text: &str, x: f32, y: f32) -> Vec<Sprite> {
    text.chars()
        .enumerate()
        .filter_map(|(at, letter)| {
            let cell = DIGIT_LETTERS.find(letter)? as f32;
            Some(piece([DIGITS_AT[0] + cell * DIGIT[0], DIGITS_AT[1], DIGIT[0], DIGIT[1]], [x + at as f32 * DIGIT[0], y, DIGIT[0], DIGIT[1]], GREY))
        })
        .collect()
}

fn grown([x, y, w, h]: [f32; 4], by: f32) -> [f32; 4] {
    [x - by, y - by, w + 2.0 * by, h + 2.0 * by]
}

fn rect(area: [f32; 4]) -> [i32; 4] {
    area.map(|value| value.round() as i32)
}

/// Where the row numbered `slot` of those in view is, in a list that begins at `top`.
fn row_rect(top: i32, slot: usize) -> [f32; 4] {
    [16.0, (top + slot as i32 * ROW + 2) as f32, ROW_PIECE[2], ROW_PIECE[3]]
}

fn tab_rect(fonts: &Fonts, tab: usize) -> [f32; 4] {
    let wide = |name: &str| fonts.width(Face::Bold, 16.0, name).round() + 22.0;
    let x: f32 = TABS[..tab].iter().map(|name| wide(name) + 6.0).sum();
    [SIDE as f32 + x, TAB_TOP as f32, wide(TABS[tab]), TAB_HEIGHT as f32]
}

/// Play (0) and Shuffle (1), under the head of what was opened.
fn button_rect(button: usize) -> [f32; 4] {
    [(SIDE + button as i32 * (BUTTON[0] + 14)) as f32, BUTTON_TOP as f32, BUTTON[0] as f32, BUTTON[1] as f32]
}

fn paint_pieces(canvas: &mut Canvas, fonts: &Fonts) {
    canvas.fill([0, 0, 32, 32], WHITE);
    canvas.circle(KNOB[0] + 8.0, KNOB[1] + 8.0, 7.5, WHITE);
    canvas.round(rect(ROW_PIECE), 12.0, WHITE);
    canvas.ring(rect(RING), RING[2] / 2.0, 4.0, WHITE);
    canvas.ring(rect(LONG_RING), LONG_RING[3] / 2.0, 3.0, WHITE);
    let (page, corner) = ([W as f32, H as f32], (CORNER + RIM_OUT) as i32);
    let side = |canvas: &mut Canvas, at: [f32; 2], size: [i32; 2], origin: [f32; 2]| canvas.rim([at[0] as i32, at[1] as i32, size[0], size[1]], origin, page, CORNER, RIM_OUT, RIM, RIM_FEATHER, RIM_COLOR);
    let (long, thick) = (RIM_LONG as i32, RIM as i32);
    side(canvas, RIM_SIDES[0], [long, thick], [200.0, -RIM_OUT]);
    side(canvas, RIM_SIDES[1], [long, thick], [200.0, H as f32 + RIM_OUT - RIM]);
    side(canvas, RIM_SIDES[2], [thick, long], [-RIM_OUT, 300.0]);
    side(canvas, RIM_SIDES[3], [thick, long], [W as f32 + RIM_OUT - RIM, 300.0]);
    side(canvas, RIM_CORNERS[0], [corner, corner], [-RIM_OUT, -RIM_OUT]);
    side(canvas, RIM_CORNERS[1], [corner, corner], [W as f32 - CORNER, -RIM_OUT]);
    side(canvas, RIM_CORNERS[2], [corner, corner], [W as f32 - CORNER, H as f32 - CORNER]);
    side(canvas, RIM_CORNERS[3], [corner, corner], [-RIM_OUT, H as f32 - CORNER]);
    for (at, letter) in DIGIT_LETTERS.chars().enumerate() {
        let middle = DIGITS_AT[0] + (at as f32 + 0.5) * DIGIT[0];
        canvas.text_mid(fonts, Face::Regular, 21.0, middle, DIGITS_AT[1] + 23.0, WHITE, &letter.to_string());
    }
    app_view::pieces(canvas, fonts);
}

/// The station's sign and its name, along the top.
fn paint_top(canvas: &mut Canvas, fonts: &Fonts) {
    screen::logo(canvas, SIDE as f32, 14.0, 30.0);
    canvas.text(fonts, Face::Bold, 22.0, (SIDE + 40) as f32, 37.0, WHITE, "Spotify");
}

fn paint_tabs(canvas: &mut Canvas, fonts: &Fonts, chosen: usize, accent: Color) {
    for (tab, name) in TABS.iter().enumerate() {
        let area = tab_rect(fonts, tab);
        canvas.round(rect(area), TAB_HEIGHT as f32 / 2.0, if tab == chosen { accent } else { screen::CHIP });
        canvas.text_mid(fonts, Face::Bold, 16.0, area[0] + area[2] / 2.0, area[1] + 24.0, if tab == chosen { BLACK } else { WHITE }, name);
    }
}

/// The sign of the next song (a triangle and a bar), or mirrored that of the one before, `side` wide
/// with its middle at `cx`, `cy`.
fn skip_sign(canvas: &mut Canvas, cx: f32, cy: f32, side: u32, forward: bool, color: Color) {
    let mut sign = Canvas::new(side, side);
    sign.play_sign(0.0, 0.0, side as f32 * 0.86, WHITE);
    let bar = (side as f32 * 0.14).round() as i32;
    sign.fill([side as i32 - bar, 0, bar, (side as f32 * 0.86) as i32], WHITE);
    let (left, top) = ((cx - side as f32 / 2.0).round() as i32, (cy - side as f32 * 0.43).round() as i32);
    for row in 0..side {
        for column in 0..side {
            let alpha = sign.pixels[((row * side + column) * 4 + 3) as usize];
            if alpha > 0 {
                let across = if forward { column } else { side - 1 - column };
                canvas.blend(left + across as i32, top + row as i32, color, f32::from(alpha) / 255.0);
            }
        }
    }
}

/// What is playing, large: its cover, its name, who it is by, the three buttons. The bar of how far it
/// is, its clocks and the ring around the button the listener is on are sprites laid over this.
fn paint_playing(canvas: &mut Canvas, fonts: &Fonts, covers: &Covers, now: &Now, accent: Color, tuned: bool) {
    let (x, middle) = ((W - NOW_COVER as i32) / 2, W as f32 / 2.0);
    let (left, room) = (NOW_BAR[0] as f32, NOW_BAR[2] as f32);
    if now.uri.is_empty() {
        canvas.round([x, NOW_TOP, NOW_COVER as i32, NOW_COVER as i32], 14.0, screen::NO_COVER);
        screen::logo(canvas, middle - 60.0, NOW_TOP as f32 + (NOW_COVER as f32 - 120.0) / 2.0, 120.0);
        let (what, how) = match now.app {
            App::NotUsed => ("Nothing is playing", "Pick something in Home or your playlists"),
            App::Open => ("Nothing is playing", "Play something in the Spotify app"),
            App::Closed => ("Spotify is not open", "Open Spotify on this PC"),
            App::WindowOpen => ("Nothing is playing", "Play something in its window"),
            App::WindowClosed => ("YouTube Music is not open", "Open it in the radio menu"),
        };
        canvas.text_mid(fonts, Face::Bold, 28.0, middle, 546.0, WHITE, what);
        canvas.text_mid(fonts, Face::Regular, 19.0, middle, 580.0, GREY, how);
    } else {
        if let Some(image) = covers.get(&now.cover, NOW_COVER) {
            canvas.wash([0, 0, W, 520], CORNER, screen::tone(&image), 130);
            // The wash lies over the top of the page: its sign, name and tabs go on top again.
            paint_top(canvas, fonts);
            paint_tabs(canvas, fonts, PLAYING, accent);
        }
        screen::cover(canvas, covers, &Entry { image: now.cover.clone(), ..Entry::default() }, x, NOW_TOP, NOW_COVER, 14.0);
        let title = cues::clean(&now.title);
        let size = if fonts.width(Face::Bold, 30.0, &title) <= room { 30.0 } else { 24.0 };
        canvas.text_in(fonts, Face::Bold, size, left, 546.0, room, WHITE, &title);
        canvas.text_in(fonts, Face::Regular, 21.0, left, 580.0, room, GREY, &cues::clean(&now.by));
    }
    let dim = if now.uri.is_empty() { GREY } else { WHITE };
    skip_sign(canvas, CONTROLS_X[0], CONTROLS_Y, 34, false, dim);
    skip_sign(canvas, CONTROLS_X[2], CONTROLS_Y, 34, true, dim);
    canvas.circle(CONTROLS_X[1], CONTROLS_Y, 40.0, if now.uri.is_empty() { GREY } else { accent });
    if now.paused || now.uri.is_empty() {
        canvas.play_sign(CONTROLS_X[1] - 12.0, CONTROLS_Y - 17.0, 34.0, BLACK);
    } else {
        canvas.pause_sign(CONTROLS_X[1] - 15.0, CONTROLS_Y - 15.0, 30.0, BLACK);
    }
    canvas.text_mid(fonts, Face::Bold, 17.0, middle, 812.0, if now.paused { WHITE } else { accent }, screen::state_with_shuffle(now));
    let foot = match now.app {
        App::Open | App::Closed => "From the Spotify app on this PC",
        App::WindowOpen | App::WindowClosed => "From the YouTube Music window",
        App::NotUsed if tuned && crate::larp::on_headphones() => "Playing on your headphones",
        App::NotUsed if tuned => "Playing on the car radio",
        App::NotUsed => "Press play to hear it",
    };
    canvas.text_mid(fonts, Face::Regular, 16.0, middle, 872.0, GREY, foot);
}

/// A list: a row each, its cover at the left, its name and what it is beside it; the titles of Home's
/// parts between them.
fn paint_rows(canvas: &mut Canvas, fonts: &Fonts, covers: &Covers, rows: &[Row], first: usize, library: &Library) {
    if rows.is_empty() {
        let (what, how) = if !library.connected() {
            library.why_not()
        } else if library.version() < 3 {
            ("Loading...", "")
        } else {
            ("Nothing saved here yet", "")
        };
        canvas.text_mid(fonts, Face::Bold, 22.0, W as f32 / 2.0, 380.0, WHITE, what);
        canvas.text_mid(fonts, Face::Regular, 17.0, W as f32 / 2.0, 412.0, GREY, how);
        return;
    }
    for (slot, row) in rows.iter().skip(first).take(LIST_ROWS).enumerate() {
        let y = BODY_TOP + slot as i32 * ROW;
        match row {
            Row::Head(title) => drop(canvas.text(fonts, Face::Bold, 23.0, SIDE as f32, (y + 54) as f32, WHITE, title)),
            Row::Card(card) => {
                screen::cover(canvas, covers, &screen::small(card), SIDE + 4, y + 8, THUMB, 6.0);
                let (left, room) = ((SIDE + 4 + THUMB as i32 + 14) as f32, (W - SIDE * 2 - THUMB as i32 - 30) as f32);
                canvas.text_in(fonts, Face::Bold, 19.0, left, (y + 33) as f32, room, WHITE, &cues::clean(&card.title));
                canvas.text_in(fonts, Face::Regular, 15.0, left, (y + 56) as f32, room, GREY, &cues::clean(&screen::card_under(card)));
            }
        }
    }
}

/// A playlist, album or show, opened: its head, Play and Shuffle, then its songs or episodes.
fn paint_detail(canvas: &mut Canvas, fonts: &Fonts, covers: &Covers, detail: &Detail, listing: &Listing, now: &Now, accent: Color) {
    let colour = if detail.kind == Kind::Liked { [80, 56, 160] } else { covers.get(&detail.head.image, HEAD_COVER).map_or([83, 83, 83], |image| screen::tone(&image)) };
    canvas.wash([0, 0, W, 236], CORNER, colour, 150);
    screen::cover(canvas, covers, &detail.head, SIDE, HEAD_TOP, HEAD_COVER, 8.0);
    let left = (SIDE + HEAD_COVER as i32 + 16) as f32;
    let room = W as f32 - SIDE as f32 - left;
    let (kind, things) = match detail.kind {
        Kind::Playlist | Kind::Liked => ("PLAYLIST", "songs"),
        Kind::Album => ("ALBUM", "songs"),
        Kind::Show => ("PODCAST", "episodes"),
    };
    canvas.text(fonts, Face::Bold, 13.0, left, (HEAD_TOP + 20) as f32, GREY, kind);
    let title = cues::clean(&detail.head.title);
    let size = if fonts.width(Face::Bold, 26.0, &title) <= room { 26.0 } else { 20.0 };
    canvas.text_in(fonts, Face::Bold, size, left, (HEAD_TOP + 56) as f32, room, WHITE, &title);
    let count = if listing.done { listing.rows.len() as u64 } else { detail.head.count.max(listing.rows.len() as u64) };
    let by = if detail.kind == Kind::Liked { String::new() } else { detail.head.by.clone() };
    let counted = if count > 0 { format!("{count} {}", if count == 1 { things.trim_end_matches('s') } else { things }) } else { String::new() };
    let under = [by, counted].into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join("  \u{2022}  ");
    canvas.text_in(fonts, Face::Regular, 16.0, left, (HEAD_TOP + 84) as f32, room, GREY, &cues::clean(&under));

    if detail.kind != Kind::Show {
        let play = rect(button_rect(0));
        canvas.round(play, BUTTON[1] as f32 / 2.0, accent);
        canvas.play_sign(play[0] as f32 + 36.0, play[1] as f32 + 15.0, 16.0, BLACK);
        canvas.text(fonts, Face::Bold, 19.0, play[0] as f32 + 62.0, play[1] as f32 + 30.0, BLACK, "Play");
        let shuffle = rect(button_rect(1));
        canvas.round(shuffle, BUTTON[1] as f32 / 2.0, screen::CHIP);
        if now.shuffle {
            canvas.ring(shuffle, BUTTON[1] as f32 / 2.0, 2.0, accent);
        }
        canvas.text_mid(fonts, Face::Bold, 18.0, shuffle[0] as f32 + BUTTON[0] as f32 / 2.0, shuffle[1] as f32 + 30.0, if now.shuffle { accent } else { WHITE }, if now.shuffle { "Shuffle on" } else { "Shuffle" });
    }
    if listing.rows.is_empty() {
        let words = match (&listing.failed, listing.done) {
            (Some(_), _) => "Spotify does not list what is in this one",
            (None, false) => "Loading...",
            (None, true) => "Nothing in here",
        };
        canvas.text_mid(fonts, Face::Regular, 19.0, W as f32 / 2.0, (DETAIL_TOP + 120) as f32, GREY, words);
        return;
    }
    // Which rows are in view is painted, so the place is said by those rows, not by the one the listener is on.
    let shown = format!("{} - {} of {}{}", detail.first + 1, (detail.first + DETAIL_ROWS).min(listing.rows.len()), listing.rows.len(), if listing.done { "" } else { "+" });
    canvas.text(fonts, Face::Regular, 15.0, (W - SIDE) as f32 - fonts.width(Face::Regular, 15.0, &shown), (BUTTON_TOP + 30) as f32, GREY, &shown);
    for (at, row) in listing.rows.iter().enumerate().skip(detail.first).take(DETAIL_ROWS) {
        let y = DETAIL_TOP + (at - detail.first) as i32 * ROW;
        let playing = !now.uri.is_empty() && now.uri == row.uri;
        let mut left = (SIDE + 8) as f32;
        if detail.kind == Kind::Album {
            canvas.text_mid(fonts, Face::Regular, 18.0, (SIDE + 26) as f32, (y + 45) as f32, if playing { accent } else { GREY }, &(at + 1).to_string());
            left = (SIDE + 60) as f32;
        } else if detail.kind != Kind::Show {
            screen::cover(canvas, covers, &Entry { uri: String::new(), ..screen::small(row) }, SIDE + 4, y + 10, 56, 4.0);
            left = (SIDE + 76) as f32;
        }
        let length = if row.seconds > 0.0 { if detail.kind == Kind::Show { format!("{} min", (row.seconds / 60.0).round() as u64) } else { clock(row.seconds) } } else { String::new() };
        let length_wide = fonts.width(Face::Regular, 15.0, &length);
        canvas.text(fonts, Face::Regular, 15.0, (W - SIDE - 4) as f32 - length_wide, (y + 45) as f32, GREY, &length);
        let room = (W - SIDE) as f32 - left - length_wide - 22.0;
        canvas.text_in(fonts, Face::Bold, 18.0, left, (y + 33) as f32, room, if playing { accent } else { WHITE }, &cues::clean(&row.title));
        let under = if detail.kind == Kind::Show {
            let heard = if row.heard >= 0.97 { "  \u{2022}  Played".to_string() } else if row.heard > 0.02 { format!("  \u{2022}  {} min left", ((1.0 - row.heard) * row.seconds / 60.0).ceil() as u64) } else { String::new() };
            format!("{}{heard}", screen::date(&row.by))
        } else {
            row.by.clone()
        };
        canvas.text_in(fonts, Face::Regular, 15.0, left, (y + 56) as f32, room, GREY, &cues::clean(&under));
    }
}

/// What plays, small, at the foot of a page: its cover, its name, who it is by, and whether it runs. The
/// line of how far it is is sprites laid over this.
fn paint_mini(canvas: &mut Canvas, fonts: &Fonts, covers: &Covers, now: &Now) {
    canvas.round([16, MINI_TOP, W - 32, MINI], 12.0, BAR);
    if now.uri.is_empty() {
        canvas.text_mid(fonts, Face::Regular, 17.0, W as f32 / 2.0, (MINI_TOP + 48) as f32, GREY, "Nothing is playing");
        return;
    }
    screen::cover(canvas, covers, &Entry { image: now.cover.clone(), ..Entry::default() }, 28, MINI_TOP + 9, THUMB, 6.0);
    let (left, room) = (102.0, (W - 102 - 76) as f32);
    canvas.text_in(fonts, Face::Bold, 17.0, left, (MINI_TOP + 34) as f32, room, WHITE, &cues::clean(&now.title));
    canvas.text_in(fonts, Face::Regular, 14.0, left, (MINI_TOP + 56) as f32, room, GREY, &cues::clean(&now.by));
    let (x, y) = ((W - 64) as f32, (MINI_TOP + 27) as f32);
    if now.paused {
        canvas.play_sign(x, y, 24.0, WHITE);
    } else {
        canvas.pause_sign(x, y, 22.0, WHITE);
    }
}

/// The frame as the game would draw it over `under`, with the page on the glass `quad`: for the previews
/// made without the game. Each sprite is turned about its own middle, as the game turns it.
pub fn preview(under: &Canvas, layers: &[Layer], sprites: &[Sprite], quad: &Quad) -> Canvas {
    let mut frame = under.clone();
    let (wide, tall) = (frame.width as f32, frame.height as f32);
    for sprite in laid(sprites, quad) {
        let source = &layers[sprite.layer].canvas;
        // The game turns in parts of the screen, not in pixels: so is this turned back.
        let (sin, cos) = (-sprite.heading).sin_cos();
        let (centre, size) = (sprite.centre, sprite.size);
        let (cx, cy, w, h) = (centre[0] * wide, centre[1] * tall, size[0] * wide, size[1] * tall);
        let reach = (w.hypot(h) / 2.0 * (wide / tall)).ceil() as i32 + 1;
        for row in (cy as i32 - reach).max(0)..(cy as i32 + reach).min(frame.height as i32) {
            for column in (cx as i32 - reach).max(0)..(cx as i32 + reach).min(frame.width as i32) {
                // Four looks at each pixel, each turned back into the sprite.
                let (mut sum, mut weight) = ([0.0f32; 3], 0.0f32);
                for (ox, oy) in [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)] {
                    let (dx, dy) = ((column as f32 + ox - cx) / wide, (row as f32 + oy - cy) / tall);
                    let (u, v) = ((dx * cos + dy * sin) / size[0] + 0.5, (dy * cos - dx * sin) / size[1] + 0.5);
                    if !(0.0..1.0).contains(&u) || !(0.0..1.0).contains(&v) {
                        continue;
                    }
                    let (pu, pv) = (sprite.part[0] + (sprite.part[2] - sprite.part[0]) * u, sprite.part[1] + (sprite.part[3] - sprite.part[1]) * v);
                    let (sx, sy) = (((pu * source.width as f32) as usize).min(source.width as usize - 1), ((pv * source.height as f32) as usize).min(source.height as usize - 1));
                    let at = (sy * source.width as usize + sx) * 4;
                    let alpha = f32::from(source.pixels[at + 3]) / 255.0 * f32::from(sprite.color[3]) / 255.0;
                    for channel in 0..3 {
                        sum[channel] += f32::from(source.pixels[at + channel]) * f32::from(sprite.color[channel]) / 255.0 * alpha;
                    }
                    weight += alpha;
                }
                if weight > 0.0 {
                    frame.blend(column, row, [(sum[0] / weight) as u8, (sum[1] / weight) as u8, (sum[2] / weight) as u8, 255], weight / 4.0);
                }
            }
        }
    }
    frame
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entries(kind: &str, count: usize) -> Vec<Entry> {
        (0..count).map(|number| Entry { title: format!("{kind} {number}"), uri: format!("spotify:{kind}:{number}"), ..Entry::default() }).collect()
    }

    #[test]
    fn a_place_is_read_as_five_numbers_and_written_back() {
        assert_eq!(Place::read(&Place::CAR.written()), Some(Place::CAR));
        assert_eq!(Place::read(&Place::FOOT.written()), Some(Place::FOOT));
        assert_eq!(Place::read("0.5, 0.5, 0.2, 0.6, -8.5"), Some(Place { x: 0.5, y: 0.5, w: 0.2, h: 0.6, turn: -8.5 }));
        for wrong in ["", "0.5 0.5 0.2 0.6", "0.5 0.5 0.2 0.6 0 1", "0.5 0.5 0 0.6 0", "1.5 0.5 0.2 0.6 0", "a b c d e", "0.5 0.5 0.2 0.6 120"] {
            assert_eq!(Place::read(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn the_page_is_laid_where_the_glass_is_and_turned_about_its_middle() {
        let near = |a: f32, b: f32| (a - b).abs() < 1e-5;
        let shape = 16.0 / 9.0;
        let whole = [0.0, 0.0, PAGE[0] as f32, PAGE[1] as f32];
        let (centre, size, heading) = Quad::of(Place::CAR, shape).lay(whole);
        assert!(near(centre[0], Place::CAR.x) && near(centre[1], Place::CAR.y) && near(size[0], Place::CAR.w) && near(size[1], Place::CAR.h) && heading == 0.0);
        // Upright, the top right quarter of the page is up and to the right of the middle.
        let quarter = [PAGE[0] as f32 / 2.0, 0.0, PAGE[0] as f32 / 2.0, PAGE[1] as f32 / 2.0];
        let (centre, size, _) = Quad::of(Place::CAR, shape).lay(quarter);
        assert!(near(centre[0], Place::CAR.x + Place::CAR.w / 4.0) && near(centre[1], Place::CAR.y - Place::CAR.h / 4.0) && near(size[0], Place::CAR.w / 2.0));
        // Leaning 10 degrees to the right: the middle of the page's top and of its right side are that far
        // round as the screen shows them. A part of it is told a turn to the left of less: the game turns
        // in parts of the screen, where this turn leans the part's sides by the 10 degrees (and slopes its
        // top by 3.2 only).
        let leaning = Place { turn: 10.0, ..Place::CAR };
        let glass = Quad::of(leaning, shape);
        let (top, size, _) = glass.lay([PAGE[0] as f32 / 2.0, 0.0, 0.0, 0.0]);
        let seen = ((top[0] - leaning.x) * shape).atan2(leaning.y - top[1]).to_degrees();
        assert!((seen - 10.0).abs() < 1e-3 && size == [0.0, 0.0], "{seen}");
        let (right, _, _) = glass.lay([PAGE[0] as f32, PAGE[1] as f32 / 2.0, 0.0, 0.0]);
        let slope = (right[1] - leaning.y).atan2((right[0] - leaning.x) * shape).to_degrees();
        assert!((slope - 10.0).abs() < 1e-3, "{slope}");
        let (_, size, heading) = glass.lay([200.0, 400.0, 27.0, 154.0]);
        assert!((heading.to_degrees() + 5.66).abs() < 0.02, "{}", heading.to_degrees());
        // The part is as long down its sides as the glass is there, and as wide between them.
        let (sin, cos) = (-heading).sin_cos();
        let (between, down) = (size[0] * shape / cos, size[1] * (sin * shape).hypot(cos));
        assert!(near(between, 27.0 / PAGE[0] as f32 * leaning.w * shape / 10f32.to_radians().cos()) && near(down, 154.0 / PAGE[1] as f32 * leaning.h), "{between} {down}");
    }

    #[test]
    fn a_glass_seen_at_a_slant_has_each_part_of_the_page_where_that_part_of_it_is() {
        let (page_w, page_h, shape) = (PAGE[0] as f32, PAGE[1] as f32, 16.0 / 9.0);
        // Narrow at the top, wide at the foot: as a phone held leaning away from the eye.
        let corners = [[0.40, 0.20], [0.60, 0.20], [0.62, 0.80], [0.38, 0.80]];
        let glass = Quad::from_corners(corners, shape).unwrap();
        for (corner, [x, y]) in corners.iter().zip([[0.0, 0.0], [page_w, 0.0], [page_w, page_h], [0.0, page_h]]) {
            let (at, _, _) = glass.lay([x, y, 0.0, 0.0]);
            assert!((at[0] - corner[0]).abs() < 1e-5 && (at[1] - corner[1]).abs() < 1e-5, "{at:?} for {corner:?}");
        }
        // The page's middle is where the glass's is: where its diagonals cross, above half its height.
        let (middle, _, _) = glass.lay([page_w / 2.0, page_h / 2.0, 0.0, 0.0]);
        assert!((middle[0] - 0.5).abs() < 1e-5 && (middle[1] - 0.47273).abs() < 1e-4, "{middle:?}");
        // The page is cut into narrow parts; each lies within the glass, the top ones narrower than the foot's.
        let drawn = laid(&[whole(PAGE_LAYER)], &glass);
        assert_eq!(drawn.len(), 20 * 6);
        assert!(drawn.iter().all(|part| (0.38..=0.62).contains(&part.centre[0]) && (0.2..=0.8).contains(&part.centre[1]) && part.part.iter().all(|at| (0.0..=1.0).contains(at))));
        assert!(drawn[0].size[0] < drawn[drawn.len() - 1].size[0] && drawn[0].part[0] == 0.0 && drawn[drawn.len() - 1].part[2] == 1.0);
        // Its first part's outer corner (the part turned as the game turns it) is on the glass's corner.
        let first = drawn[0];
        let (sin, cos) = (-first.heading).sin_cos();
        let corner = [first.centre[0] - first.size[0] / 2.0 * cos + first.size[1] / 2.0 * sin, first.centre[1] - first.size[0] / 2.0 * sin - first.size[1] / 2.0 * cos];
        assert!((corner[0] - 0.40).abs() * shape < 1e-3 && (corner[1] - 0.20).abs() < 1e-3, "{corner:?} of {first:?}");
        // A piece laid over the page is cut as well, its parts side by side without reaching into each other.
        let piece = laid(&[Sprite { layer: PIECES_LAYER, area: [0.0, 300.0, 508.0, 72.0], color: WHITE, part: [0.0, 0.0, 1.0, 0.5] }], &glass);
        assert!(piece.len() == 19 && piece[0].part[2] == piece[1].part[0] && piece[0].part[1] == 0.0 && piece[0].part[3] == 0.5, "{}", piece.len());
        // A thin line across the page is one sprite, lying along the glass's own line: its two ends are where
        // the glass has them, and it is as thick as the glass's band is there.
        let line = laid(&[Sprite { layer: PIECES_LAYER, area: [40.0, 614.0, 460.0, 4.0], color: WHITE, part: [0.0, 0.0, 0.1, 0.1] }], &glass);
        assert_eq!(line.len(), 1);
        let (sin, cos) = (-line[0].heading).sin_cos();
        let end = |side: f32| [line[0].centre[0] + side * line[0].size[0] / 2.0 * cos, line[0].centre[1] + side * line[0].size[0] / 2.0 * sin];
        let (left, right) = (glass.lay([40.0, 616.0, 0.0, 0.0]).0, glass.lay([500.0, 616.0, 0.0, 0.0]).0);
        assert!((end(-1.0)[0] - left[0]).abs() < 2e-4 && (end(-1.0)[1] - left[1]).abs() < 2e-4 && (end(1.0)[0] - right[0]).abs() < 2e-4 && (end(1.0)[1] - right[1]).abs() < 2e-4, "{:?} {:?} against {left:?} {right:?}", end(-1.0), end(1.0));
        // The border: four sides, each one sprite, and four corners; all of it within the pieces' picture.
        let border = laid(&rim(), &glass);
        assert_eq!(border.len(), 8);
        assert!(rim().iter().all(|sprite| sprite.part.iter().all(|at| (0.0..=1.0).contains(at))) && RIM_CORNERS[3][0] + CORNER + RIM_OUT <= PARTS_SIZE[0] && RIM_CORNERS[0][1] + CORNER + RIM_OUT <= PARTS_SIZE[1]);
        // On a glass that is a plain rectangle nothing is turned, and the page's parts do reach into each other.
        let upright = laid(&[whole(PAGE_LAYER)], &Quad::of(Place::CAR, shape));
        assert!(upright.iter().all(|part| part.heading == 0.0));
        let (left, right) = (upright[0], upright[1]);
        assert!((left.centre[0] + left.size[0] / 2.0 - (right.centre[0] - right.size[0] / 2.0) - 2.0 * LAP / page_w * Place::CAR.w).abs() < 1e-5);
        // No glass to speak of: a point, the phone far off in the hand, a folded one.
        assert_eq!(Quad::from_corners([[0.5, 0.5]; 4], shape), None);
        assert_eq!(Quad::from_corners([[0.50, 0.50], [0.51, 0.50], [0.51, 0.53], [0.50, 0.53]], shape), None);
        assert_eq!(Quad::from_corners([[0.40, 0.20], [0.60, 0.20], [0.40, 0.80], [0.60, 0.80]], shape), None);
        let pane = Pane::read("0 0.004 0.01  0.035 0 0  0 0 0.07").unwrap();
        let near = |a: [f32; 3], b: [f32; 3]| (0..3).all(|axis| (a[axis] - b[axis]).abs() < 1e-6);
        assert!(near(pane.corners()[0], [-0.035, 0.004, 0.08]) && near(pane.corners()[2], [0.035, 0.004, -0.06]));
        assert_eq!((Pane::read(&pane.written()), Pane::NONE.is_set(), pane.is_set(), Pane::read("1 2 3")), (Some(pane), false, true, None));
    }

    #[test]
    fn the_app_opens_on_what_plays_and_its_three_buttons() {
        let library = Library::with(&[]);
        let mut nav = Nav::default();
        assert_eq!(nav.press(Press::Take, &library), Did::Asked(Asked::Pause));
        nav.press(Press::Right, &library);
        nav.press(Press::Right, &library);
        assert_eq!(nav.press(Press::Take, &library), Did::Skip(true));
        for _ in 0..3 {
            nav.press(Press::Left, &library);
        }
        assert_eq!((nav.control, nav.press(Press::Take, &library)), (0, Did::Skip(false)));
        nav.press(Press::Down, &library);
        assert!(!nav.on_tabs);
        nav.press(Press::Up, &library);
        assert!(nav.on_tabs);
        // A tab with nothing in it is not entered.
        nav.press(Press::Right, &library);
        nav.press(Press::Down, &library);
        assert_eq!((nav.tab, nav.on_tabs), (1, true));
        nav.press(Press::Left, &library);
        nav.press(Press::Left, &library);
        nav.press(Press::Take, &library);
        assert_eq!((nav.tab, nav.on_tabs), (PLAYING, false));
        assert_eq!(nav.press(Press::Back, &library), Did::Leave);
    }

    #[test]
    fn a_list_is_walked_past_its_titles_and_kept_in_view() {
        let library = Library::with(&[(Source::Recent, entries("album", 10)), (Source::Playlists, entries("playlist", 20)), (Source::Shows, entries("show", 2)), (Source::Albums, entries("album", 3))]);
        let home = rows(1, &library);
        assert_eq!((home.len(), &home[0], &home[9]), (26, &Row::Head("Jump back in"), &Row::Head("Recently played")));
        let mut nav = Nav { on_tabs: true, ..Nav::default() };
        nav.press(Press::Right, &library);
        nav.press(Press::Down, &library);
        assert_eq!((nav.tab, nav.on_tabs, nav.at(), nav.first()), (1, false, 1, 0));
        for _ in 0..8 {
            nav.press(Press::Down, &library);
        }
        // Over the title of the next part: onto its first card, with the view following.
        assert_eq!((nav.at(), nav.first()), (10, 2));
        for _ in 0..40 {
            nav.press(Press::Down, &library);
        }
        assert_eq!((nav.at(), nav.first()), (25, 17));
        for _ in 0..40 {
            nav.press(Press::Up, &library);
        }
        assert_eq!((nav.at(), nav.first(), nav.on_tabs), (1, 0, true));
        // Sideways in a list is the tab beside it; the place in each is kept.
        nav.press(Press::Down, &library);
        nav.press(Press::Down, &library);
        nav.press(Press::Right, &library);
        assert_eq!((nav.tab, nav.on_tabs), (2, true));
        nav.press(Press::Take, &library);
        assert_eq!((nav.on_tabs, nav.at()), (false, 0));
        nav.press(Press::Left, &library);
        nav.press(Press::Down, &library);
        assert_eq!((nav.tab, nav.at()), (1, 2));
        assert_eq!((rows(2, &library).len(), rows(3, &library).len(), rows(4, &library).len(), rows(PLAYING, &library).len()), (20, 3, 2, 0));
    }

    #[test]
    fn a_playlist_is_opened_and_a_song_of_it_is_played_inside_it() {
        let songs = Source::Tracks("spotify:playlist:2".into());
        let library = Library::with(&[(Source::Playlists, entries("playlist", 5)), (songs, entries("track", 30)), (Source::Shows, entries("show", 1)), (Source::Episodes("spotify:show:0".into()), entries("episode", 3))]);
        let mut nav = Nav { tab: 2, on_tabs: true, ..Nav::default() };
        nav.press(Press::Down, &library);
        nav.press(Press::Down, &library);
        nav.press(Press::Down, &library);
        assert_eq!(nav.press(Press::Take, &library), Did::Nothing);
        assert_eq!(nav.detail.as_ref().map(|detail| (detail.kind, detail.button)), Some((Kind::Playlist, Some(0))));
        assert_eq!(nav.press(Press::Take, &library), Did::Asked(Asked::Play { uri: "spotify:playlist:2".into(), context: None, title: "playlist 2".into() }));
        nav.press(Press::Right, &library);
        assert_eq!(nav.press(Press::Take, &library), Did::Asked(Asked::Shuffle));
        for _ in 0..10 {
            nav.press(Press::Down, &library);
        }
        let detail = nav.detail.clone().unwrap();
        assert_eq!((detail.at, detail.first, detail.button), (9, 3, None));
        assert_eq!(nav.press(Press::Take, &library), Did::Asked(Asked::Play { uri: "spotify:track:9".into(), context: Some("spotify:playlist:2".into()), title: "track 9".into() }));
        for _ in 0..10 {
            nav.press(Press::Up, &library);
        }
        assert_eq!(nav.detail.as_ref().unwrap().button, Some(0));
        // Back leaves what was opened first, and the app only then.
        assert_eq!(nav.press(Press::Back, &library), Did::Nothing);
        assert_eq!((nav.detail.is_none(), nav.at(), nav.press(Press::Back, &library)), (true, 2, Did::Leave));
        // A show opens on its episodes, with no buttons over them.
        let mut nav = Nav { tab: 4, on_tabs: true, ..Nav::default() };
        nav.press(Press::Down, &library);
        nav.press(Press::Take, &library);
        nav.press(Press::Up, &library);
        assert_eq!(nav.detail.as_ref().map(|detail| (detail.kind, detail.button, detail.at)), Some((Kind::Show, None, 0)));
        assert_eq!(nav.press(Press::Take, &library), Did::Asked(Asked::Play { uri: "spotify:episode:0".into(), context: Some("spotify:show:0".into()), title: "episode 0".into() }));
    }

    #[test]
    fn everything_fits_on_the_page_and_in_the_pieces() {
        assert!(BODY_TOP + LIST_ROWS as i32 * ROW <= MINI_TOP && DETAIL_TOP + DETAIL_ROWS as i32 * ROW <= MINI_TOP && MINI_TOP + MINI <= H - 16);
        let last = row_rect(BODY_TOP, LIST_ROWS - 1);
        assert!(last[0] + last[2] <= W as f32 && last[1] + last[3] <= MINI_TOP as f32);
        assert!(button_rect(1)[0] + (BUTTON[0] as f32) < (W - SIDE) as f32 && BUTTON_TOP + BUTTON[1] <= DETAIL_TOP && HEAD_TOP + HEAD_COVER as i32 <= BUTTON_TOP);
        assert!(NOW_TOP + NOW_COVER as i32 <= 520 && NOW_BAR[1] + 12 + DIGIT[1] as i32 <= (CONTROLS_Y - 52.0) as i32 && NOW_BAR[0] + NOW_BAR[2] <= W - SIDE);
        assert!(TAB_TOP + TAB_HEIGHT + 8 <= BODY_TOP);
        for [x, y, w, h] in [BLOCK, KNOB, ROW_PIECE, RING, LONG_RING, [DIGITS_AT[0], DIGITS_AT[1], DIGIT[0] * DIGIT_LETTERS.len() as f32, DIGIT[1]]] {
            assert!(x + w <= PARTS_SIZE[0] && y + h <= PARTS_SIZE[1]);
        }
        assert!(ROW_PIECE[1] + ROW_PIECE[3] < RING[1] && RING[0] + RING[2] < DIGITS_AT[0] && DIGITS_AT[1] + DIGIT[1] < LONG_RING[1]);
        if let Some(fonts) = Fonts::load() {
            let last = tab_rect(&fonts, TABS.len() - 1);
            assert!(last[0] + last[2] <= (W - SIDE) as f32, "the tabs end at {}", last[0] + last[2]);
        }
    }
}
