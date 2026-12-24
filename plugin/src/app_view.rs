//! The app on the game's phone, painted: what `app` says the listener is on, as a page of 540 x 920. A
//! bar at the foot with the three sections, above it what plays as a small bar, and the section's page in
//! the room over them; the page of what plays, the devices and the queue lie over all of it, and so does
//! the keyboard of Search. Everything is painted into the one page picture, the highlight with it; only
//! what moves by itself (how far the song is, its clocks) is sprites from the pieces, so that a second
//! passing paints nothing. The signs (house, lens, shelves of a library, arrows) are drawn here from
//! lines and shapes: no picture file is used.
//!
//! Sizes: the phone is some 420 pixels tall on a 1080p picture, so the page is seen at less than half its
//! size. Names are 24 to 26 pixels, the grey lines under them 21 or 22, headings 28 to 34.

use std::sync::Arc;

use super::{CORNER, Glass, KNOB, PAGE, PAGE_LAYER, block, piece, skip_sign, whole};
use crate::app::{self, App, Around, BROWSE, CHIPS, Cap, DETAIL_ROWS, Focus, HOME, HomeRow, Item, KEYBOARD_ROWS, LIBRARY_ROWS, RESULT_ROWS, SEARCH, SECTIONS, SUB_ROWS, Sub};
use crate::browse::{Detail, Kind, kind_of};
use crate::covers::Covers;
use crate::cues::clean;
use crate::devices;
use crate::library::{Library, Listing, Source};
use crate::modes::Repeat;
use crate::paint::{Canvas, Color, Face, Fonts, WHITE, clock};
use crate::remote::View;
use crate::screen::{self, Layer, Look, Sprite};
use crate::search::{Found, State, What};
use crate::soloist::{self, Now};
use crate::webapi::{Entry, LIKED};

const W: i32 = PAGE[0] as i32;
const H: i32 = PAGE[1] as i32;

/// The page's own colours: a plain ground that is nearly black, two steps of it for what stands on it and
/// for what the listener is on, and greys for the words that say less. What is chosen is white with dark
/// letters; the listener's own colour marks only what is switched on or playing.
const GROUND: Color = [18, 18, 18, 255];
const RAISED: Color = [42, 42, 42, 255];
const LIFTED: Color = [62, 62, 62, 255];
const BAR: Color = [24, 24, 24, 255];
const EDGE: Color = [88, 88, 88, 255];
const GREY: Color = [179, 179, 179, 255];
const DIM: Color = [124, 124, 124, 255];
const INK: Color = [10, 10, 10, 255];
const PAPER: Color = [255, 255, 255, 255];
/// What the page darkens to under the bar at the foot.
const FOOT: Color = [8, 8, 8, 255];
/// The tiles of Search, a colour each.
const TILES: [Color; 4] = [[220, 20, 140, 255], [0, 100, 80, 255], [30, 50, 100, 255], [132, 0, 231, 255]];
/// The green of the app this page is modelled on: the phone app shows it whatever colour the car's panel has.
const SPOTIFY: Color = [30, 215, 96, 255];
/// The round badge of the listener.
const BADGE: Color = [232, 142, 74, 255];
/// The white line around what the listener is on.
const OUTLINE: f32 = 2.5;

const SIDE: i32 = 20;
/// The bar at the foot, and what plays above it: a bar of its own that floats over the page.
const FOOT_TOP: i32 = 822;
const MINI_TOP: i32 = 744;
const MINI_TALL: i32 = 70;
/// Letters: a page's heading, a shelf's, a name, the grey line under a name.
const HEAD: f32 = 32.0;
const SHELF: f32 = 28.0;
const NAME: f32 = 26.0;
const UNDER: f32 = 22.0;
const HEAD_BASE: i32 = 58;
/// Home: where its rows begin, a tile, a shelf (two covers and the start of a third across the page).
const HOME_TOP: i32 = 86;
const TILE: [i32; 2] = [245, 66];
const GAP: i32 = 10;
const SHELF_COVER: i32 = 210;
const SHELF_STEP: i32 = 226;
const SHELF_TALL: i32 = 344;
/// Lists: where they begin and how tall a row is.
const LIBRARY_TOP: i32 = 138;
const LIBRARY_ROW: i32 = 98;
const RESULTS_TOP: i32 = 150;
const RESULT_ROW: i32 = 92;
const DETAIL_TOP: i32 = 268;
const DETAIL_ROW: i32 = 88;
const SUB_TOP: i32 = 96;
const SUB_ROW: i32 = 92;
/// The keyboard.
const KEYS_TOP: i32 = 612;
const KEY_STEP: i32 = 60;
/// The page of what plays.
const NOW_COVER: i32 = 424;
const NOW_TOP: i32 = 70;
const NOW_BAR: [f32; 3] = [32.0, 588.0, 476.0];
const CONTROLS_Y: i32 = 690;
const CONTROLS_X: [i32; app::CONTROLS] = [54, 162, 270, 378, 486];
/// The clocks of the page of what plays, in the pieces' picture: larger digits than the older page's.
const BIG_AT: [f32; 2] = [288.0, 120.0];
const BIG: [f32; 2] = [16.0, 34.0];
const BIG_LETTERS: &str = "0123456789:-";
const BIG_COLON: f32 = 8.0;

/// The larger digits are painted into the pieces' picture, beside what the older page keeps there.
pub(super) fn pieces(canvas: &mut Canvas, fonts: &Fonts) {
    for (at, letter) in BIG_LETTERS.chars().enumerate() {
        canvas.text_mid(fonts, Face::Regular, 25.0, BIG_AT[0] + (at as f32 + 0.5) * BIG[0], BIG_AT[1] + 27.0, WHITE, &letter.to_string());
    }
}

/// How wide a letter of a clock stands: a digit its whole cell, the colon the middle of its own.
fn big_wide(letter: char) -> f32 {
    match letter {
        ':' => BIG_COLON,
        '-' => 10.0,
        _ => BIG[0] - 1.0,
    }
}

fn big_width(text: &str) -> f32 {
    text.chars().map(big_wide).sum()
}

fn big_digits(text: &str, x: f32, y: f32) -> Vec<Sprite> {
    let mut pen = x;
    text.chars()
        .filter_map(|letter| {
            let (cell, wide) = (BIG_LETTERS.find(letter)? as f32, big_wide(letter));
            let from = BIG_AT[0] + cell * BIG[0] + (BIG[0] - wide) / 2.0;
            pen += wide;
            Some(piece([from, BIG_AT[1], wide, BIG[1]], [pen - wide, y, wide, BIG[1]], GREY))
        })
        .collect()
}

/// The app's page. Painted anew only when something on it changed. `said`: what was just done, said for
/// a moment.
#[allow(clippy::too_many_arguments)]
pub(super) fn page(glass: &mut Glass, app: &App, library: &Library, player: &View, now: &Now, look: Look, tuned: bool, said: &str) -> Vec<Sprite> {
    let around = Around { library, player, playing: !now.uri.is_empty() };
    let focus = app.focus(&around);
    let fresh = glass.covers_due();
    // Asked every frame while Search is in view: this is what sends the words off once the typing rests.
    let found = (app.section == SEARCH && app.player.is_none()).then(|| app.search.found(library));
    let stamp = format!("app {} {} {focus:?} {} {} {} {} {} {} {} {} {:?} {tuned} {said} {:?} {} {:?} {}", crate::larp::on_headphones(), app.stamp(), library.version(), library.connected(), player.version, now.uri, now.title, now.paused, now.shuffle, now.cover, now.app, look.accent, app.search.version(), found.as_ref().map(|(_, state)| state), around.playing);
    if stamp != glass.painted_for || fresh {
        glass.painted_for = stamp;
        let Glass { fonts, covers, layers, .. } = glass;
        let Layer { canvas, version, .. } = &mut layers[PAGE_LAYER];
        let mut ink = Ink { canvas, fonts, covers, accent: SPOTIFY, me: library.user().unwrap_or_default() };
        paint(&mut ink, app, &around, now, &focus, tuned, said, found.as_ref());
        *version += 1;
    }

    let mut sprites = vec![whole(PAGE_LAYER)];
    if around.playing && app.keyboard.is_none() {
        let done = if now.length > 0.0 { (now.seconds / now.length).clamp(0.0, 1.0) as f32 } else { 0.0 };
        if app.player.is_none() {
            // A thin line along the foot of the small bar.
            let [x, y, width] = [18.0, (MINI_TOP + MINI_TALL - 3) as f32, (W - 36) as f32];
            sprites.extend([block([x, y, width, 3.0], [255, 255, 255, 70]), block([x, y, width * done, 3.0], WHITE)]);
        } else if app.sub(&around).is_none() {
            let [x, y, width] = NOW_BAR;
            sprites.extend([block([x, y, width, 5.0], [255, 255, 255, 70]), block([x, y, width * done, 5.0], WHITE), piece(KNOB, [x + width * done - 8.0, y - 5.5, 16.0, 16.0], WHITE)]);
            // How far it is at the left, how much is left of it at the right.
            let (elapsed, left) = (clock(now.seconds), format!("-{}", clock((now.length - now.seconds).max(0.0))));
            sprites.extend(big_digits(&elapsed, x, y + 12.0));
            sprites.extend(big_digits(&left, x + width - big_width(&left), y + 12.0));
        }
    }
    sprites
}

/// What is painted with: the page, the letters, the covers, and the listener's colour.
struct Ink<'a> {
    canvas: &'a mut Canvas,
    fonts: &'a Fonts,
    covers: &'a Covers,
    accent: Color,
    /// The listener's name, where the library says it.
    me: String,
}

impl Ink<'_> {
    fn text(&mut self, face: Face, size: f32, x: i32, baseline: i32, color: Color, text: &str) {
        self.canvas.text(self.fonts, face, size, x as f32, baseline as f32, color, text);
    }

    /// Cut with dots when it is longer than `room`.
    #[allow(clippy::too_many_arguments)]
    fn text_in(&mut self, face: Face, size: f32, x: i32, baseline: i32, room: i32, color: Color, text: &str) {
        self.canvas.text_in(self.fonts, face, size, x as f32, baseline as f32, room as f32, color, &clean(text));
    }

    fn text_mid(&mut self, face: Face, size: f32, middle: i32, baseline: i32, color: Color, text: &str) {
        self.canvas.text_mid(self.fonts, face, size, middle as f32, baseline as f32, color, text);
    }

    fn text_right(&mut self, face: Face, size: f32, right: i32, baseline: i32, color: Color, text: &str) -> i32 {
        let wide = self.fonts.width(face, size, text).ceil() as i32;
        self.text(face, size, right - wide, baseline, color, text);
        wide
    }

    /// A name in `room`, on two lines when it needs them: the baselines are `baseline` and `step` under it.
    #[allow(clippy::too_many_arguments)]
    fn two_lines(&mut self, face: Face, size: f32, x: i32, baseline: i32, step: i32, room: i32, color: Color, text: &str) -> bool {
        let (first, second) = wrap(self.fonts, face, size, &clean(text), room as f32);
        self.text(face, size, x, baseline, color, &first);
        if !second.is_empty() {
            self.text(face, size, x, baseline + step, color, &second);
        }
        !second.is_empty()
    }

    fn cover(&mut self, entry: &Entry, x: i32, y: i32, size: i32, radius: f32) {
        screen::cover(self.canvas, self.covers, entry, x, y, size as u32, radius);
    }

    /// The ground of what the listener is on: lighter than the rest, with a white line around it.
    fn lifted(&mut self, area: [i32; 4], radius: f32) {
        self.canvas.round(area, radius, LIFTED);
        self.canvas.ring(area, radius, OUTLINE, WHITE);
    }

    /// A white line around something the listener is on, `by` pixels out from it.
    fn ringed(&mut self, [x, y, w, h]: [i32; 4], radius: f32, by: i32) {
        self.canvas.ring([x - by, y - by, w + 2 * by, h + 2 * by], radius + by as f32, OUTLINE, WHITE);
    }
}

/// A small cover leaning in a tile's lower right corner and cut by the tile's sides.
fn leaning_cover(ink: &mut Ink, entry: &Entry, [x, y, w, h]: [i32; 4], side: i32) {
    let mut small = Canvas::new(side as u32, side as u32);
    screen::cover(&mut small, ink.covers, entry, 0, 0, side as u32, 4.0);
    let (sin, cos) = 25f32.to_radians().sin_cos();
    let half = side as f32 / 2.0;
    let (cx, cy) = ((x + w) as f32 - half - 2.0, (y + h) as f32 - half + 6.0);
    let reach = (half * 1.5) as i32;
    let (corner_x, corner_y, corner) = ((x + w - 8) as f32, (y + h - 8) as f32, 8.0f32);
    for py in (cy as i32 - reach).max(y)..(cy as i32 + reach).min(y + h) {
        for px in (cx as i32 - reach).max(x)..(cx as i32 + reach).min(x + w) {
            let (fx, fy) = (px as f32 + 0.5, py as f32 + 0.5);
            if fx > corner_x && fy > corner_y && (fx - corner_x).hypot(fy - corner_y) > corner {
                continue;
            }
            let (dx, dy) = (fx - cx, fy - cy);
            let (u, v) = (dx * cos + dy * sin + half, dy * cos - dx * sin + half);
            if u < 0.0 || v < 0.0 || u >= side as f32 || v >= side as f32 {
                continue;
            }
            let at = (v as usize * side as usize + u as usize) * 4;
            let alpha = small.pixels[at + 3];
            if alpha > 0 {
                ink.canvas.blend(px, py, [small.pixels[at], small.pixels[at + 1], small.pixels[at + 2], 255], f32::from(alpha) / 255.0);
            }
        }
    }
}

/// `text` on one line, or broken between two words into two, the second cut with dots when it is too long.
fn wrap(fonts: &Fonts, face: Face, size: f32, text: &str, room: f32) -> (String, String) {
    if fonts.width(face, size, text) <= room {
        return (text.to_string(), String::new());
    }
    let words: Vec<&str> = text.split_whitespace().collect();
    let (mut first, mut used) = (String::new(), 0);
    for word in &words {
        let tried = if first.is_empty() { word.to_string() } else { format!("{first} {word}") };
        if fonts.width(face, size, &tried) > room {
            break;
        }
        (first, used) = (tried, used + 1);
    }
    if used == 0 {
        return (fonts.fit(face, size, text, room), String::new());
    }
    (first, fonts.fit(face, size, &words[used..].join(" "), room))
}

/// A line from point to point through `points`, `thick` wide, its ends round.
fn stroke(canvas: &mut Canvas, points: &[[f32; 2]], thick: f32, color: Color) {
    for pair in points.windows(2) {
        let ([ax, ay], [bx, by]) = (pair[0], pair[1]);
        let (dx, dy) = (bx - ax, by - ay);
        let long = (dx * dx + dy * dy).max(1e-6);
        for y in (ay.min(by) - thick).floor() as i32..=(ay.max(by) + thick).ceil() as i32 {
            for x in (ax.min(bx) - thick).floor() as i32..=(ax.max(bx) + thick).ceil() as i32 {
                let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                let along = (((px - ax) * dx + (py - ay) * dy) / long).clamp(0.0, 1.0);
                let away = ((px - ax - along * dx).powi(2) + (py - ay - along * dy).powi(2)).sqrt();
                let covered = thick / 2.0 - away + 0.5;
                if covered > 0.0 {
                    canvas.blend(x, y, color, covered.min(1.0));
                }
            }
        }
    }
}

/// A filled triangle.
fn triangle(canvas: &mut Canvas, [a, b, c]: [[f32; 2]; 3], color: Color) {
    let turn = ((b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])).signum();
    let inside = |from: [f32; 2], to: [f32; 2], px: f32, py: f32| ((to[0] - from[0]) * (py - from[1]) - (to[1] - from[1]) * (px - from[0])) / (to[0] - from[0]).hypot(to[1] - from[1]).max(1e-6) * turn;
    let (left, right) = (a[0].min(b[0]).min(c[0]).floor() as i32, a[0].max(b[0]).max(c[0]).ceil() as i32);
    let (top, bottom) = (a[1].min(b[1]).min(c[1]).floor() as i32, a[1].max(b[1]).max(c[1]).ceil() as i32);
    for y in top..=bottom {
        for x in left..=right {
            let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
            let depth = inside(a, b, px, py).min(inside(b, c, px, py)).min(inside(c, a, px, py));
            if depth > -0.5 {
                canvas.blend(x, y, color, depth + 0.5);
            }
        }
    }
}

/// The sign of a section, `size` across with its middle at `cx`, `cy`: a house, a lens, the backs of
/// three books; `filled` for the section in view, drawn in thin lines for the others. `ground` is what
/// it stands on, for what is cut out of it.
#[allow(clippy::too_many_arguments)]
fn section_sign(canvas: &mut Canvas, section: usize, cx: f32, cy: f32, size: f32, color: Color, ground: Color, filled: bool) {
    let at = |x: f32, y: f32| [cx + x * size, cy + y * size];
    let rect = |x: f32, y: f32, w: f32, h: f32| [(cx + x * size).round() as i32, (cy + y * size).round() as i32, (w * size).round() as i32, (h * size).round() as i32];
    let thin = 0.08 * size;
    match section {
        HOME if filled => {
            triangle(canvas, [at(0.0, -0.52), at(-0.54, -0.02), at(0.54, -0.02)], color);
            canvas.round(rect(-0.38, -0.08, 0.76, 0.56), 3.0, color);
            canvas.round(rect(-0.11, 0.14, 0.22, 0.36), 2.0, ground);
        }
        HOME => stroke(canvas, &[at(-0.38, 0.45), at(-0.38, -0.1), at(0.0, -0.46), at(0.38, -0.1), at(0.38, 0.45), at(-0.38, 0.45)], thin, color),
        SEARCH => {
            let thick = if filled { 0.13 * size } else { thin };
            canvas.ring(rect(-0.08 - 0.34, -0.08 - 0.34, 0.68, 0.68), 0.34 * size, thick, color);
            stroke(canvas, &[at(0.20, 0.20), at(0.44, 0.44)], thick * 1.15, color);
        }
        _ if filled => {
            canvas.round(rect(-0.46, -0.44, 0.15, 0.88), 2.0, color);
            canvas.round(rect(-0.19, -0.44, 0.15, 0.88), 2.0, color);
            stroke(canvas, &[at(0.14, -0.36), at(0.40, 0.36)], 0.15 * size, color);
        }
        _ => {
            stroke(canvas, &[at(-0.38, -0.4), at(-0.38, 0.4)], thin, color);
            stroke(canvas, &[at(-0.12, -0.4), at(-0.12, 0.4)], thin, color);
            stroke(canvas, &[at(0.14, -0.36), at(0.40, 0.36)], thin, color);
        }
    }
}

/// Two lines that cross and end in arrows: shuffle.
fn shuffle_sign(canvas: &mut Canvas, cx: f32, cy: f32, size: f32, color: Color) {
    let at = |x: f32, y: f32| [cx + x * size, cy + y * size];
    let thick = 0.09 * size;
    for way in [1.0, -1.0] {
        stroke(canvas, &[at(-0.46, -0.26 * way), at(-0.2, -0.26 * way), at(0.12, 0.26 * way), at(0.3, 0.26 * way)], thick, color);
        triangle(canvas, [at(0.5, 0.26 * way), at(0.26, 0.26 * way - 0.17), at(0.26, 0.26 * way + 0.17)], color);
    }
}

/// A loop with two arrows on it: repeat; with a 1 in it for the one song over again.
fn repeat_sign(canvas: &mut Canvas, fonts: &Fonts, cx: f32, cy: f32, size: f32, color: Color, one: bool) {
    let at = |x: f32, y: f32| [cx + x * size, cy + y * size];
    let area = [(cx - 0.46 * size).round() as i32, (cy - 0.3 * size).round() as i32, (0.92 * size).round() as i32, (0.6 * size).round() as i32];
    canvas.ring(area, 0.24 * size, 0.09 * size, color);
    triangle(canvas, [at(0.2, -0.26), at(-0.02, -0.44), at(-0.02, -0.08)], color);
    triangle(canvas, [at(-0.2, 0.26), at(0.02, 0.44), at(0.02, 0.08)], color);
    if one {
        canvas.text_mid(fonts, Face::Bold, size * 0.44, cx, cy + size * 0.15, color, "1");
    }
}

/// A box with a cone in it: something that plays sound.
fn speaker_sign(canvas: &mut Canvas, cx: f32, cy: f32, size: f32, color: Color) {
    let area = [(cx - 0.3 * size).round() as i32, (cy - 0.46 * size).round() as i32, (0.6 * size).round() as i32, (0.92 * size).round() as i32];
    canvas.ring(area, 0.12 * size, 0.08 * size, color);
    canvas.circle(cx, cy + 0.14 * size, 0.15 * size, color);
    canvas.circle(cx, cy - 0.24 * size, 0.06 * size, color);
}

/// An arrowhead of two lines: pointing down (what closes a page) or right (what opens one).
fn chevron(canvas: &mut Canvas, cx: f32, cy: f32, size: f32, down: bool, color: Color) {
    let half = size / 2.0;
    let points = if down { [[cx - half, cy - half / 2.0], [cx, cy + half / 2.0], [cx + half, cy - half / 2.0]] } else { [[cx - half / 2.0, cy - half], [cx + half / 2.0, cy], [cx - half / 2.0, cy + half]] };
    stroke(canvas, &points, size * 0.2, color);
}

/// The key that takes a letter away: a box pointed at its left with a cross in it.
fn delete_sign(canvas: &mut Canvas, cx: f32, cy: f32, size: f32, color: Color) {
    let at = |x: f32, y: f32| [cx + x * size, cy + y * size];
    stroke(canvas, &[at(-0.5, 0.0), at(-0.2, -0.32), at(0.5, -0.32), at(0.5, 0.32), at(-0.2, 0.32), at(-0.5, 0.0)], 0.09 * size, color);
    stroke(canvas, &[at(0.0, -0.14), at(0.28, 0.14)], 0.09 * size, color);
    stroke(canvas, &[at(0.28, -0.14), at(0.0, 0.14)], 0.09 * size, color);
}

/// The page's corners are rounded as the glass's are: whatever was painted into them is taken away.
fn round_off(canvas: &mut Canvas, radius: f32) {
    let reach = radius.ceil() as i32;
    for row in 0..reach {
        for column in 0..reach {
            let away = ((radius - column as f32 - 0.5).powi(2) + (radius - row as f32 - 0.5).powi(2)).sqrt();
            let keep = (radius - away + 0.5).clamp(0.0, 1.0);
            if keep < 1.0 {
                for (x, y) in [(column, row), (W - 1 - column, row), (column, H - 1 - row), (W - 1 - column, H - 1 - row)] {
                    let at = (y as usize * W as usize + x as usize) * 4 + 3;
                    canvas.pixels[at] = (f32::from(canvas.pixels[at]) * keep) as u8;
                }
            }
        }
    }
}

/// The page darkens from `from` down to the bar at the foot, which so needs no box of its own.
fn shade(canvas: &mut Canvas, from: i32) {
    let full = (FOOT_TOP + 14 - from).max(1) as f32;
    for y in from.max(0)..H {
        let part = ((y - from) as f32 / full).clamp(0.0, 1.0).powf(0.85) * 0.97;
        let row = y as usize * W as usize * 4;
        for at in (row..row + W as usize * 4).step_by(4) {
            for channel in 0..3 {
                let under = f32::from(canvas.pixels[at + channel]);
                canvas.pixels[at + channel] = (under + (f32::from(FOOT[channel]) - under) * part) as u8;
            }
        }
    }
}

/// A darker tone of a cover's colour, for a ground white letters stand on.
fn dark(tone: [u8; 3], part: f32) -> Color {
    [(f32::from(tone[0]) * part) as u8, (f32::from(tone[1]) * part) as u8, (f32::from(tone[2]) * part) as u8, 255]
}

/// The grey line under a name in a list: what it is, and who it is by or how much is in it.
fn under(card: &Entry, me: &str) -> String {
    let kind = kind_of(&card.uri);
    let what = match kind {
        Kind::Liked | Kind::Playlist => "Playlist",
        Kind::Album => "Album",
        Kind::Show => "Podcast",
    };
    let rest = if kind != Kind::Liked && !card.by.is_empty() {
        // A playlist of the listener's own is by "you".
        if kind == Kind::Playlist && !me.is_empty() && card.by == me { "you".to_string() } else { card.by.clone() }
    } else if card.count > 0 {
        format!("{} songs", card.count)
    } else {
        String::new()
    };
    if rest.is_empty() { what.to_string() } else { format!("{what} \u{2022} {rest}") }
}

#[allow(clippy::too_many_arguments)]
fn paint(ink: &mut Ink, app: &App, around: &Around, now: &Now, focus: &Focus, tuned: bool, said: &str, found: Option<&(Arc<Found>, State)>) {
    ink.canvas.clear();
    ink.canvas.round([0, 0, W, H], CORNER, GROUND);
    let mut said_at = if around.playing { MINI_TOP - 62 } else { FOOT_TOP - 62 };
    if app.player.is_some() {
        match app.sub(around) {
            Some(Sub::Devices(at)) => paint_devices(ink, around.player, at),
            Some(Sub::Queue(at)) => paint_queue(ink, around.player, at),
            None => paint_player(ink, app, around, now, focus, tuned),
        }
        said_at = 12;
    } else {
        match (&app.detail[app.section], app.section) {
            (Some(detail), _) => paint_detail(ink, detail, &around.library.get(&detail.source), now, focus),
            (None, HOME) => paint_home(ink, app, around, focus),
            (None, SEARCH) => paint_search(ink, app, around, focus, found),
            (None, _) => paint_library(ink, app, around, focus),
        }
        if app.keyboard.is_some() {
            paint_keys(ink, focus);
            said_at = KEYS_TOP - 62;
        } else {
            // The page goes on under the two bars and darkens towards the foot.
            shade(ink.canvas, if around.playing { MINI_TOP - 44 } else { FOOT_TOP - 70 });
            if around.playing {
                paint_mini(ink, now, focus);
            }
            paint_footer(ink, app.section, focus);
        }
    }
    if !said.is_empty() {
        let said = ink.fonts.fit(Face::Bold, UNDER, &clean(said), (W - 80) as f32);
        let wide = (ink.fonts.width(Face::Bold, UNDER, &said) + 44.0).round() as i32;
        ink.canvas.round([(W - wide) / 2, said_at, wide, 48], 24.0, PAPER);
        ink.text_mid(Face::Bold, UNDER, W / 2, said_at + 32, INK, &said);
    }
    round_off(ink.canvas, CORNER);
}

/// The round badge of the listener at the left of a page's top row: a disc with their initial (the demo's
/// listener, who has no name: D).
fn badge(ink: &mut Ink, y: i32) {
    let letter = ink.me.chars().next().map_or("D".to_string(), |letter| letter.to_uppercase().to_string());
    ink.canvas.circle((SIDE + 22) as f32, (y + 22) as f32, 22.0, BADGE);
    ink.text_mid(Face::Bold, 24.0, SIDE + 22, y + 31, INK, &letter);
}

/// A pill with a name in it: dark with a thin lighter line around it, and in the listener's colour with dark
/// letters when it is the chosen one. Gives its width.
fn chip(ink: &mut Ink, name: &str, x: i32, y: i32, chosen: bool, on: bool) -> i32 {
    let wide = ink.fonts.width(Face::Bold, 22.0, name).round() as i32 + 36;
    let area = [x, y, wide, 44];
    ink.canvas.round(area, 22.0, if chosen { ink.accent } else { RAISED });
    if !chosen {
        ink.canvas.ring(area, 22.0, 1.5, EDGE);
    }
    ink.text_mid(if chosen { Face::Bold } else { Face::Regular }, 22.0, x + wide / 2, y + 30, if chosen { INK } else { WHITE }, name);
    if on {
        ink.ringed(area, 22.0, 4);
    }
    wide
}

/// Where each row of Home begins on a page that is not scrolled, and where the last one ends.
fn home_tops(rows: &[HomeRow]) -> (Vec<i32>, i32) {
    let (mut tops, mut y) = (Vec::new(), HOME_TOP);
    for row in rows {
        tops.push(y);
        y += match row {
            HomeRow::Tiles(_) => TILE[1] + GAP,
            HomeRow::Shelf(..) => SHELF_TALL,
        };
    }
    (tops, y)
}

/// How far Home is moved up so that the row the listener is on is in view: not at all among the tiles,
/// and a shelf with its title at the top of the page (the last ones with their foot at the room's foot).
fn home_scroll(rows: &[HomeRow], on: usize, room: i32) -> i32 {
    let (tops, end) = home_tops(rows);
    match rows.get(on) {
        Some(HomeRow::Shelf(..)) => (tops[on] - 14).min(end - room).max(0),
        _ => 0,
    }
}

fn paint_home(ink: &mut Ink, app: &App, around: &Around, focus: &Focus) {
    let rows = app::home_rows(around.library, app.home_filter);
    let room = if around.playing { MINI_TOP - 6 } else { FOOT_TOP };
    let on = match focus {
        Focus::Card { row, .. } => *row,
        _ if app.home_chip.is_some() => 0,
        _ => app.home_row.min(rows.len().saturating_sub(1)),
    };
    let scroll = home_scroll(&rows, on, room);
    // The top row: the listener's badge, then the kinds the page can be narrowed to.
    badge(ink, 22 - scroll);
    let mut x = SIDE + 58;
    for (number, name) in app::HOME_CHIPS.iter().enumerate() {
        x += chip(ink, name, x, 22 - scroll, app.home_filter == number, *focus == Focus::HomeChip(number)) + 10;
    }
    if rows.is_empty() {
        if app.home_filter == 0 {
            return paint_nothing(ink, around.library);
        }
        return ink.text_mid(Face::Bold, NAME, W / 2, 360, WHITE, "Nothing of this kind here yet");
    }
    let (tops, _) = home_tops(&rows);
    for (number, (row, top)) in rows.iter().zip(tops).enumerate() {
        let y = top - scroll;
        if y > FOOT_TOP || y + SHELF_TALL < 0 {
            continue;
        }
        let at = |column: usize| *focus == Focus::Card { row: number, column };
        match row {
            // A tile: the cover its whole height at its left edge, the name beside it on one line or two.
            HomeRow::Tiles(cards) => {
                for (column, card) in cards.iter().enumerate() {
                    let x = SIDE + column as i32 * (TILE[0] + GAP);
                    let area = [x, y, TILE[0], TILE[1]];
                    ink.canvas.round(area, 6.0, if at(column) { LIFTED } else { RAISED });
                    ink.cover(&screen::small(card), x, y, TILE[1], 6.0);
                    if at(column) {
                        ink.ringed(area, 6.0, 1);
                    }
                    let (left, wide) = (x + TILE[1] + 10, TILE[0] - TILE[1] - 16);
                    let (first, second) = wrap(ink.fonts, Face::Bold, 21.0, &clean(&card.title), wide as f32);
                    if second.is_empty() {
                        ink.text(Face::Bold, 21.0, left, y + 41, WHITE, &first);
                    } else {
                        ink.text(Face::Bold, 21.0, left, y + 28, WHITE, &first);
                        ink.text(Face::Bold, 21.0, left, y + 53, WHITE, &second);
                    }
                    // An episode begun: how far it was heard, as a thin line along the tile's foot.
                    if card.heard > 0.02 {
                        let top = y + TILE[1] - 6;
                        ink.canvas.fill([left, top, wide, 3], [255, 255, 255, 60]);
                        ink.canvas.fill([left, top, (f64::from(wide) * card.heard.min(1.0)) as i32, 3], ink.accent);
                    }
                }
            }
            HomeRow::Shelf(title, cards) => {
                ink.text(Face::Bold, SHELF, SIDE, y + 40, WHITE, title);
                // The cover the listener is on is the second in view, so that what comes before and after shows.
                let first = app.home_column(number).min(cards.len() - 1).saturating_sub(1);
                for (column, card) in cards.iter().enumerate().skip(first) {
                    let (x, top) = (SIDE + (column - first) as i32 * SHELF_STEP, y + 56);
                    if x >= W {
                        break;
                    }
                    ink.cover(card, x, top, SHELF_COVER, 6.0);
                    if at(column) {
                        ink.ringed([x, top, SHELF_COVER, SHELF_COVER], 6.0, 4);
                    }
                    ink.text_in(Face::Bold, 23.0, x, top + SHELF_COVER + 30, SHELF_COVER, if at(column) { WHITE } else { GREY }, &card.title);
                    ink.text_in(Face::Regular, 21.0, x, top + SHELF_COVER + 58, SHELF_COVER, GREY, &under(card, &ink.me));
                }
            }
        }
    }
}

/// Said in the middle of a page that has nothing to show.
fn paint_nothing(ink: &mut Ink, library: &Library) {
    let (what, how) = if !library.connected() {
        library.why_not()
    } else if library.version() < 3 {
        ("Loading...", "")
    } else {
        ("Nothing saved here yet", "")
    };
    ink.text_mid(Face::Bold, NAME, W / 2, 360, WHITE, what);
    let (first, second) = wrap(ink.fonts, Face::Regular, UNDER, how, (W - 80) as f32);
    ink.text_mid(Face::Regular, UNDER, W / 2, 398, GREY, &first);
    ink.text_mid(Face::Regular, UNDER, W / 2, 428, GREY, &second);
}

/// What plays, small: its cover, its name, who it is by, and pause or play. The line of how far it is is
/// sprites laid over this.
fn paint_mini(ink: &mut Ink, now: &Now, focus: &Focus) {
    let area = [10, MINI_TOP, W - 20, MINI_TALL];
    let ground = ink.covers.get(&now.cover, 54).map_or(RAISED, |image| dark(screen::tone(&image), 0.42));
    ink.canvas.round(area, 8.0, ground);
    ink.cover(&Entry { image: now.cover.clone(), ..Entry::default() }, 18, MINI_TOP + 7, 54, 5.0);
    let (left, room) = (84, W - 84 - 138);
    ink.text_in(Face::Bold, 23.0, left, MINI_TOP + 30, room, WHITE, &now.title);
    ink.text_in(Face::Regular, 21.0, left, MINI_TOP + 56, room, GREY, &now.by);
    let (cx, cy) = ((W - 48) as f32, (MINI_TOP + 33) as f32);
    // Where it plays: a sign that opens the devices.
    let devices = cx - 58.0;
    speaker_sign(ink.canvas, devices, cy, 28.0, WHITE);
    if now.paused {
        ink.canvas.play_sign(cx - 11.0, cy - 14.0, 28.0, WHITE);
    } else {
        ink.canvas.pause_sign(cx - 13.0, cy - 13.0, 26.0, WHITE);
    }
    match focus {
        Focus::Mini { button: false } => ink.ringed(area, 8.0, 2),
        Focus::Mini { button: true } => ink.canvas.ring([cx as i32 - 26, cy as i32 - 26, 52, 52], 26.0, OUTLINE, WHITE),
        Focus::MiniDevices => ink.canvas.ring([devices as i32 - 26, cy as i32 - 26, 52, 52], 26.0, OUTLINE, WHITE),
        _ => {}
    }
}

/// The bar at the foot: the three sections, with no box around them (the page darkens under them).
fn paint_footer(ink: &mut Ink, section: usize, focus: &Focus) {
    let cell = W / SECTIONS.len() as i32;
    for (number, name) in SECTIONS.iter().enumerate() {
        let cx = cell / 2 + number as i32 * cell;
        let on = *focus == Focus::Footer(number);
        if on {
            ink.lifted([cx - 80, FOOT_TOP + 2, 160, 92], 14.0);
        }
        // The section in view: white, its sign filled, its name bold. The others: grey and drawn in lines.
        let chosen = number == section;
        let color = if chosen { WHITE } else { GREY };
        section_sign(ink.canvas, number, cx as f32, (FOOT_TOP + 32) as f32, 34.0, color, if on { LIFTED } else { FOOT }, chosen);
        ink.text_mid(if chosen { Face::Bold } else { Face::Regular }, 21.0, cx, FOOT_TOP + 80, color, name);
    }
}

fn paint_search(ink: &mut Ink, app: &App, around: &Around, focus: &Focus, found: Option<&(Arc<Found>, State)>) {
    badge(ink, 22);
    ink.text(Face::Bold, HEAD, SIDE + 58, HEAD_BASE - 2, WHITE, "Search");
    let field = [SIDE, 78, W - 2 * SIDE, 58];
    ink.canvas.round(field, 6.0, PAPER);
    if *focus == Focus::Field || app.keyboard.is_some() {
        let [x, y, w, h] = field;
        ink.canvas.ring([x - 6, y - 6, w + 12, h + 12], 12.0, 3.0, ink.accent);
    }
    section_sign(ink.canvas, SEARCH, (SIDE + 30) as f32, 108.0, 28.0, INK, PAPER, true);
    let (left, room) = (SIDE + 58, W - 2 * SIDE - 76);
    if app.search.text.is_empty() {
        ink.text(Face::Regular, 24.0, left, 116, [92, 92, 92, 255], "What do you want to listen to?");
    } else {
        // The end of long words is what is being typed: that end is kept in view.
        let mut shown = app.search.text.clone();
        while ink.fonts.width(Face::Bold, NAME, &shown) > room as f32 && !shown.is_empty() {
            shown.remove(0);
        }
        ink.text(Face::Bold, NAME, left, 116, INK, &shown);
    }
    if app.keyboard.is_some() {
        let end = left + ink.fonts.width(Face::Bold, NAME, &app.search.text).min(room as f32).ceil() as i32;
        ink.canvas.fill([end + 3, 91, 3, 32], INK);
    }
    let items = app.search_items(around.library);
    if app.search.text.trim().is_empty() {
        return paint_browse(ink, around.library, &items, focus);
    }
    if items.is_empty() {
        let (what, how) = match found.map(|(_, state)| state) {
            Some(State::Looking) => ("Searching...".to_string(), ""),
            Some(State::Done) => (format!("Nothing found for \"{}\"", app.search.text.trim()), "Try other words"),
            Some(State::Failed(_)) => ("The search did not get through".to_string(), "Check the connection and try again"),
            Some(State::NotConnected) => ("No library to search".to_string(), around.library.why_not().1),
            _ => ("Type one more letter".to_string(), ""),
        };
        let what = ink.fonts.fit(Face::Bold, NAME, &what, (W - 48) as f32);
        ink.text_mid(Face::Bold, NAME, W / 2, 290, WHITE, &what);
        let (first, second) = wrap(ink.fonts, Face::Regular, UNDER, how, (W - 80) as f32);
        ink.text_mid(Face::Regular, UNDER, W / 2, 328, GREY, &first);
        ink.text_mid(Face::Regular, UNDER, W / 2, 358, GREY, &second);
        return;
    }
    // Under the keyboard there is room for fewer.
    let (first, fit) = if app.keyboard.is_some() { (0, 4) } else { (app.search_first.min(items.len() - 1), RESULT_ROWS + 1) };
    for (slot, (number, item)) in items.iter().enumerate().skip(first).take(fit).enumerate() {
        let Item::Hit(hit) = item else {
            continue;
        };
        let y = RESULTS_TOP + slot as i32 * RESULT_ROW;
        if *focus == Focus::Item(number) {
            ink.lifted([8, y + 3, W - 16, RESULT_ROW - 6], 12.0);
        }
        ink.cover(&Entry { uri: String::new(), ..screen::small(&hit.entry) }, SIDE, y + 12, 68, 6.0);
        let what = match hit.what {
            What::Song => "Song",
            What::Album => "Album",
            What::Playlist => "Playlist",
            What::Show => "Podcast",
        };
        let (left, room) = (SIDE + 84, W - 2 * SIDE - 92);
        ink.text_in(Face::Regular, NAME, left, y + 41, room, WHITE, &hit.entry.title);
        let by = if hit.entry.by.is_empty() { what.to_string() } else { format!("{what} \u{2022} {}", hit.entry.by) };
        ink.text_in(Face::Regular, 21.0, left, y + 71, room, GREY, &by);
    }
    if app.keyboard.is_none() && items.len() > RESULT_ROWS {
        scroll_mark(ink, RESULTS_TOP, RESULT_ROWS as i32 * RESULT_ROW, first, RESULT_ROWS, items.len());
    }
}

/// Search before anything is typed: what was looked for lately, and a tile for each kind of the library.
fn paint_browse(ink: &mut Ink, library: &Library, items: &[Item], focus: &Focus) {
    let places = app::places(items);
    let recents = items.iter().filter(|item| matches!(item, Item::Recent(_))).count();
    let mut y = 152;
    if recents > 0 {
        ink.text(Face::Bold, NAME, SIDE, y + 34, WHITE, "Recent searches");
        y += 48;
    }
    let tiles_top = y + recents as i32 * 58 + 54;
    for (number, (item, (row, column))) in items.iter().zip(&places).enumerate() {
        let on = *focus == Focus::Item(number);
        match item {
            Item::Recent(words) => {
                let top = y + *row as i32 * 58;
                if on {
                    ink.lifted([8, top, W - 16, 52], 12.0);
                }
                section_sign(ink.canvas, SEARCH, (SIDE + 20) as f32, (top + 27) as f32, 22.0, GREY, GROUND, false);
                ink.text_in(Face::Regular, 25.0, SIDE + 50, top + 35, W - 2 * SIDE - 60, WHITE, words);
            }
            Item::Browse(kind) => {
                if number == recents {
                    ink.text(Face::Bold, NAME, SIDE, tiles_top - 16, WHITE, "Browse your library");
                }
                let (x, top) = (SIDE + *column as i32 * (TILE[0] + GAP), tiles_top + (*row - recents) as i32 * 100);
                let area = [x, top, TILE[0], 90];
                ink.canvas.round(area, 8.0, TILES[*kind % TILES.len()]);
                ink.text(Face::Bold, 24.0, x + 14, top + 36, WHITE, BROWSE[*kind]);
                // A cover of that kind, in the tile's corner.
                let of = match kind {
                    0 => library.liked_songs().map(|uri| Entry { title: LIKED.into(), uri, ..Entry::default() }),
                    1 => library.get(&Source::Playlists).rows.first().map(screen::small),
                    2 => library.get(&Source::Albums).rows.first().map(screen::small),
                    _ => library.get(&Source::Shows).rows.first().map(screen::small),
                };
                if let Some(of) = of {
                    leaning_cover(ink, &of, area, 66);
                }
                if on {
                    ink.ringed(area, 8.0, 4);
                }
            }
            Item::Hit(_) => {}
        }
    }
}

/// The keyboard: digits over three rows of letters, then the space and Done.
fn paint_keys(ink: &mut Ink, focus: &Focus) {
    ink.canvas.fill([0, KEYS_TOP, W, H - KEYS_TOP], BAR);
    ink.canvas.fill([0, KEYS_TOP, W, 1], EDGE);
    for row in 0..KEYBOARD_ROWS {
        for (column, cap) in app::caps(row).into_iter().enumerate() {
            let [left, wide] = app::key_span(row, column);
            let area = [left.round() as i32 + 3, KEYS_TOP + 8 + row as i32 * KEY_STEP, wide.round() as i32 - 6, KEY_STEP - 6];
            let on = *focus == Focus::Key(row, column);
            ink.canvas.round(area, 9.0, if on { PAPER } else { RAISED });
            if on {
                ink.canvas.ring(area, 9.0, 3.0, WHITE);
            }
            let (color, middle, base) = (if on { INK } else { WHITE }, area[0] + area[2] / 2, area[1] + 37);
            match cap {
                Cap::Letter(letter) => ink.text_mid(Face::Bold, 28.0, middle, base, color, &letter.to_ascii_uppercase().to_string()),
                Cap::Space => ink.text_mid(Face::Regular, 23.0, middle, base - 1, color, "space"),
                Cap::Done => ink.text_mid(Face::Bold, 24.0, middle, base - 1, color, "Done"),
                Cap::Delete => delete_sign(ink.canvas, middle as f32, (area[1] + area[3] / 2) as f32, 40.0, color),
            }
        }
    }
}

/// A thin mark at the right of a list longer than its room: where the rows in view are in all of it.
fn scroll_mark(ink: &mut Ink, top: i32, tall: i32, first: usize, fit: usize, all: usize) {
    let (from, long) = (tall as f32 * first as f32 / all as f32, tall as f32 * fit as f32 / all as f32);
    ink.canvas.round([W - 7, top + from.round() as i32, 4, long.round() as i32], 2.0, [255, 255, 255, 90]);
}

fn paint_library(ink: &mut Ink, app: &App, around: &Around, focus: &Focus) {
    badge(ink, 22);
    ink.text(Face::Bold, HEAD, SIDE + 58, HEAD_BASE - 2, WHITE, SECTIONS[app::LIBRARY]);
    let mut x = SIDE;
    for (number, name) in CHIPS.iter().enumerate() {
        x += chip(ink, name, x, 82, app.filter == Some(number), *focus == Focus::Chip(number)) + 10;
    }
    let rows = app::library_rows(app.filter, around.library);
    if rows.is_empty() {
        return paint_nothing(ink, around.library);
    }
    // Rows with nothing around them; one more than fits shows under the bars, so that a longer list is seen to go on.
    let first = app.lib_first.min(rows.len() - 1);
    for (slot, (number, card)) in rows.iter().enumerate().skip(first).take(LIBRARY_ROWS + 1).enumerate() {
        let y = LIBRARY_TOP + slot as i32 * LIBRARY_ROW;
        if *focus == Focus::Row(number) {
            ink.lifted([8, y + 2, W - 16, LIBRARY_ROW - 4], 8.0);
        }
        ink.cover(&screen::small(card), SIDE, y + 9, 80, 4.0);
        let (left, room) = (SIDE + 96, W - 2 * SIDE - 106);
        ink.text_in(Face::Regular, NAME, left, y + 43, room, WHITE, &card.title);
        ink.text_in(Face::Regular, 21.0, left, y + 73, room, GREY, &under(card, &ink.me));
    }
    if rows.len() > LIBRARY_ROWS {
        scroll_mark(ink, LIBRARY_TOP, LIBRARY_ROWS as i32 * LIBRARY_ROW, first, LIBRARY_ROWS, rows.len());
    }
}

/// A playlist, album or show, opened: its cover and name, Play and Shuffle, then its songs or episodes.
fn paint_detail(ink: &mut Ink, detail: &Detail, listing: &Listing, now: &Now, focus: &Focus) {
    const COVER: i32 = 150;
    let colour = if detail.kind == Kind::Liked { [92, 70, 190] } else { ink.covers.get(&detail.head.image, COVER as u32).map_or([78, 82, 96], |image| screen::tone(&image)) };
    ink.canvas.wash([0, 0, W, 260], CORNER, colour, 150);
    ink.cover(&detail.head, SIDE, 34, COVER, 8.0);
    let left = SIDE + COVER + 16;
    let room = W - SIDE - left;
    let (kind, things) = match detail.kind {
        Kind::Playlist | Kind::Liked => ("PLAYLIST", "songs"),
        Kind::Album => ("ALBUM", "songs"),
        Kind::Show => ("PODCAST", "episodes"),
    };
    ink.text(Face::Bold, 20.0, left, 60, GREY, kind);
    let two = ink.two_lines(Face::Bold, SHELF, left, 98, 34, room, WHITE, &detail.head.title);
    let count = if listing.done { listing.rows.len() as u64 } else { detail.head.count.max(listing.rows.len() as u64) };
    let by = if detail.kind == Kind::Liked { String::new() } else { detail.head.by.clone() };
    let counted = if count > 0 { format!("{count} {}", if count == 1 { things.trim_end_matches('s') } else { things }) } else { String::new() };
    let (by_base, count_base) = if two { (164, 0) } else { (134, 164) };
    if count_base == 0 {
        let both = [by, counted].into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(" \u{2022} ");
        ink.text_in(Face::Regular, 21.0, left, by_base, room, GREY, &both);
    } else {
        ink.text_in(Face::Regular, 21.0, left, by_base, room, GREY, &by);
        ink.text_in(Face::Regular, 21.0, left, if by.is_empty() { by_base } else { count_base }, room, GREY, &counted);
    }

    let buttons = detail.kind != Kind::Show;
    if buttons {
        let play = [SIDE, 200, 168, 56];
        ink.canvas.round(play, 28.0, PAPER);
        ink.canvas.play_sign(play[0] as f32 + 38.0, play[1] as f32 + 17.0, 22.0, INK);
        ink.text(Face::Bold, 25.0, play[0] + 72, play[1] + 37, INK, "Play");
        let shuffle = [SIDE + 180, 200, 190, 56];
        ink.canvas.round(shuffle, 28.0, RAISED);
        let color = if now.shuffle { ink.accent } else { WHITE };
        shuffle_sign(ink.canvas, shuffle[0] as f32 + 40.0, shuffle[1] as f32 + 28.0, 30.0, color);
        ink.text(Face::Bold, 24.0, shuffle[0] + 68, shuffle[1] + 37, color, "Shuffle");
        if now.shuffle {
            ink.canvas.ring(shuffle, 28.0, 2.0, ink.accent);
        }
        match focus {
            Focus::Button(0) => ink.ringed(play, 28.0, 5),
            Focus::Button(_) => ink.ringed(shuffle, 28.0, 5),
            _ => {}
        }
    }
    let top = if buttons { DETAIL_TOP } else { DETAIL_TOP - 64 };
    if listing.rows.is_empty() {
        let words = match (&listing.failed, listing.done) {
            (Some(_), _) => "Spotify does not list what is in this one",
            (None, false) => "Loading...",
            (None, true) => "Nothing in here",
        };
        return ink.text_mid(Face::Regular, UNDER, W / 2, top + 120, GREY, words);
    }
    let first = detail.first.min(listing.rows.len() - 1);
    for (number, row) in listing.rows.iter().enumerate().skip(first).take(DETAIL_ROWS + 1) {
        let y = top + (number - first) as i32 * DETAIL_ROW;
        if *focus == Focus::Track(number) {
            ink.lifted([8, y + 3, W - 16, DETAIL_ROW - 6], 12.0);
        }
        let playing = !now.uri.is_empty() && now.uri == row.uri;
        let mut left = SIDE + 4;
        if detail.kind == Kind::Album {
            ink.text_mid(Face::Regular, 24.0, SIDE + 22, y + 53, if playing { ink.accent } else { GREY }, &(number + 1).to_string());
            left = SIDE + 54;
        } else if detail.kind != Kind::Show {
            ink.cover(&Entry { uri: String::new(), ..screen::small(row) }, SIDE, y + 12, 64, 5.0);
            left = SIDE + 78;
        }
        let length = if row.seconds <= 0.0 {
            String::new()
        } else if detail.kind == Kind::Show {
            format!("{} min", (row.seconds / 60.0).round() as u64)
        } else {
            clock(row.seconds)
        };
        let length_wide = ink.text_right(Face::Regular, 21.0, W - SIDE - 4, y + 53, GREY, &length);
        let room = W - SIDE - left - length_wide - 20;
        ink.text_in(Face::Bold, 25.0, left, y + 40, room, if playing { ink.accent } else { WHITE }, &row.title);
        let under = if detail.kind == Kind::Show {
            let heard = if row.heard >= 0.97 {
                " \u{2022} Played".to_string()
            } else if row.heard > 0.02 {
                format!(" \u{2022} {} min left", ((1.0 - row.heard) * row.seconds / 60.0).ceil() as u64)
            } else {
                String::new()
            };
            format!("{}{heard}", screen::date(&row.by))
        } else {
            row.by.clone()
        };
        ink.text_in(Face::Regular, 21.0, left, y + 70, room, GREY, &under);
    }
    if listing.rows.len() > DETAIL_ROWS {
        scroll_mark(ink, top, DETAIL_ROWS as i32 * DETAIL_ROW, first, DETAIL_ROWS, listing.rows.len());
    }
}

/// Where what plays is heard, in a line.
fn playing_on(around: &Around, now: &Now, tuned: bool) -> String {
    let headphones = tuned && crate::larp::on_headphones();
    if let Some(name) = &around.player.elsewhere {
        return format!("Playing on {name}");
    }
    if headphones && now.app == soloist::App::NotUsed {
        return "Playing on your headphones".to_string();
    }
    if let Some(device) = around.player.devices.iter().find(|device| device.active) {
        return format!("Playing on {}", device.name);
    }
    match now.app {
        soloist::App::Open | soloist::App::Closed => "From the Spotify app on this PC".to_string(),
        soloist::App::WindowOpen | soloist::App::WindowClosed => "From the YouTube Music window".to_string(),
        soloist::App::NotUsed if tuned => "Playing on the car radio".to_string(),
        soloist::App::NotUsed => "Press play to hear it".to_string(),
    }
}

/// What plays, large: its cover, its name, who it is by, the five buttons, where it plays and what comes
/// next. The bar of how far it is and its clocks are sprites laid over this.
fn paint_player(ink: &mut Ink, app: &App, around: &Around, now: &Now, focus: &Focus, tuned: bool) {
    let (x, middle) = ((W - NOW_COVER) / 2, W / 2);
    let (left, room) = (NOW_BAR[0] as i32, NOW_BAR[2] as i32);
    let playing = !now.uri.is_empty();
    if playing {
        // The whole page takes the cover's colour and darkens downwards.
        if let Some(image) = ink.covers.get(&now.cover, NOW_COVER as u32) {
            let tone = screen::tone(&image);
            ink.canvas.round([0, 0, W, H], CORNER, dark(tone, 0.2));
            ink.canvas.wash([0, 0, W, 760], CORNER, tone, 120);
        }
        // Where it plays from: the playlist, album or show it was started from here, else its record.
        let from = app.playing_from(&now.uri, around.library).or_else(|| (!now.album.is_empty()).then(|| now.album.clone())).unwrap_or_else(|| "From your library".to_string());
        let from = ink.fonts.fit(Face::Bold, 21.0, &clean(&from), 380.0);
        ink.text_mid(Face::Bold, 21.0, middle, 50, WHITE, &from);
        ink.cover(&Entry { image: now.cover.clone(), ..Entry::default() }, x, NOW_TOP, NOW_COVER, 8.0);
        let title = clean(&now.title);
        let size = if ink.fonts.width(Face::Bold, 30.0, &title) <= room as f32 { 30.0 } else { NAME };
        ink.text_in(Face::Bold, size, left, 532, room, WHITE, &title);
        ink.text_in(Face::Regular, 23.0, left, 562, room, GREY, &now.by);
    } else {
        ink.canvas.round([x, NOW_TOP, NOW_COVER, NOW_COVER], 8.0, RAISED);
        speaker_sign(ink.canvas, middle as f32, (NOW_TOP + NOW_COVER / 2) as f32, 150.0, LIFTED);
        let (what, how) = match now.app {
            soloist::App::NotUsed => ("Nothing is playing", "Pick something in Home or Your Library"),
            soloist::App::Open => ("Nothing is playing", "Play something in the Spotify app"),
            soloist::App::Closed => ("Spotify is not open", "Open Spotify on this PC"),
            soloist::App::WindowOpen => ("Nothing is playing", "Play something in its window"),
            soloist::App::WindowClosed => ("YouTube Music is not open", "Open it in the radio menu"),
        };
        ink.text(Face::Bold, 30.0, left, 532, WHITE, what);
        ink.text(Face::Regular, UNDER, left, 562, GREY, how);
    }
    chevron(ink.canvas, 42.0, 42.0, 22.0, true, WHITE);

    let modes = around.player.modes;
    let (shuffle, repeat) = (modes.map_or(now.shuffle, |modes| modes.shuffle), modes.map_or(Repeat::Off, |modes| modes.repeat));
    let plain = if playing { WHITE } else { DIM };
    let cy = CONTROLS_Y as f32;
    let [first, before, pause, next, last] = CONTROLS_X.map(|x| x as f32);
    shuffle_sign(ink.canvas, first, cy, 38.0, if shuffle { ink.accent } else { plain });
    skip_sign(ink.canvas, before, cy, 36, false, plain);
    // A white disc with the sign cut dark into it.
    ink.canvas.circle(pause, cy, 40.0, plain);
    if now.paused || !playing {
        ink.canvas.play_sign(pause - 12.0, cy - 17.0, 34.0, INK);
    } else {
        ink.canvas.pause_sign(pause - 14.0, cy - 14.0, 28.0, INK);
    }
    skip_sign(ink.canvas, next, cy, 36, true, plain);
    repeat_sign(ink.canvas, ink.fonts, last, cy, 38.0, if repeat == Repeat::Off { plain } else { ink.accent }, repeat == Repeat::One);
    // A dot under what is switched on, so that it is told apart without the colour.
    for (on, x) in [(shuffle, first), (repeat != Repeat::Off, last)] {
        if on {
            ink.canvas.circle(x, cy + 30.0, 3.5, ink.accent);
        }
    }
    if let Focus::Control(control) = focus {
        let reach = if *control == app::PAUSE { 49 } else { 40 };
        let cx = CONTROLS_X[(*control).min(app::CONTROLS - 1)];
        ink.canvas.ring([cx - reach, CONTROLS_Y - reach, reach * 2, reach * 2], reach as f32, 3.0, WHITE);
    }

    let line = [20, 742, W - 40, 50];
    if *focus == Focus::DeviceLine {
        ink.lifted(line, 25.0);
    }
    speaker_sign(ink.canvas, 52.0, 767.0, 26.0, ink.accent);
    ink.text_in(Face::Bold, 22.0, 76, 775, W - 76 - 70, ink.accent, &playing_on(around, now, tuned));
    if !around.player.devices.is_empty() {
        chevron(ink.canvas, (W - 46) as f32, 767.0, 16.0, false, GREY);
    }

    ink.text(Face::Bold, 21.0, 32, 818, GREY, "Next up");
    match around.player.queue.first() {
        Some(next) => {
            let row = [20, 828, W - 40, 78];
            if *focus == Focus::NextLine {
                ink.lifted(row, 10.0);
            }
            ink.cover(&Entry { uri: String::new(), ..screen::small(next) }, 30, 837, 60, 4.0);
            ink.text_in(Face::Bold, 23.0, 104, 862, W - 104 - 70, WHITE, &next.title);
            ink.text_in(Face::Regular, 21.0, 104, 889, W - 104 - 70, GREY, &next.by);
            chevron(ink.canvas, (W - 46) as f32, 867.0, 16.0, false, GREY);
        }
        None => ink.text(Face::Regular, UNDER, 32, 866, DIM, if around.player.queue_known { "Nothing is queued" } else { "The queue shows once your library is connected" }),
    }
}

/// The head of a page that lies over the page of what plays.
fn paint_sub_head(ink: &mut Ink, title: &str) {
    chevron(ink.canvas, 44.0, 52.0, 22.0, true, GREY);
    ink.text(Face::Bold, HEAD, 76, HEAD_BASE, WHITE, title);
}

/// The devices Spotify can play on: the one that plays in the listener's colour.
fn paint_devices(ink: &mut Ink, player: &View, on: usize) {
    paint_sub_head(ink, "Devices");
    let first = on.saturating_sub(SUB_ROWS - 1);
    for (number, device) in player.devices.iter().enumerate().skip(first).take(SUB_ROWS) {
        let y = SUB_TOP + (number - first) as i32 * SUB_ROW;
        if number == on {
            ink.lifted([8, y + 3, W - 16, SUB_ROW - 6], 12.0);
        }
        let color = if device.active { ink.accent } else if device.restricted { DIM } else { WHITE };
        speaker_sign(ink.canvas, (SIDE + 34) as f32, (y + SUB_ROW / 2) as f32, 44.0, color);
        ink.text_in(Face::Bold, NAME, SIDE + 78, y + 42, W - 2 * SIDE - 90, color, &device.name);
        ink.text_in(Face::Regular, UNDER, SIDE + 78, y + 72, W - 2 * SIDE - 90, GREY, &devices::under(device));
    }
}

/// What comes next, the next first.
fn paint_queue(ink: &mut Ink, player: &View, on: usize) {
    paint_sub_head(ink, "Next up");
    let first = on.saturating_sub(SUB_ROWS - 1);
    for (number, entry) in player.queue.iter().enumerate().skip(first).take(SUB_ROWS) {
        let y = SUB_TOP + (number - first) as i32 * SUB_ROW;
        if number == on {
            ink.lifted([8, y + 3, W - 16, SUB_ROW - 6], 12.0);
        }
        ink.cover(&Entry { uri: String::new(), ..screen::small(entry) }, SIDE, y + 12, 68, 6.0);
        ink.text_in(Face::Bold, 25.0, SIDE + 84, y + 41, W - 2 * SIDE - 92, WHITE, &entry.title);
        ink.text_in(Face::Regular, 21.0, SIDE + 84, y + 71, W - 2 * SIDE - 92, GREY, &entry.by);
    }
    ink.text_mid(Face::Regular, 21.0, W / 2, H - 34, DIM, "Hold the select button on a song to queue it");
}

#[cfg(test)]
mod tests {
    use super::super::PARTS_SIZE;
    use super::*;

    #[test]
    fn what_is_said_to_a_listener_with_nothing_to_hear_it_on_fits_the_phone_whole() {
        let fonts = Fonts::load().expect("a font");
        for said in [crate::car::NO_HEADPHONES, crate::car::NO_RADIO, crate::car::PUTTING_ON, crate::car::PUT_THEM_ON, crate::car::NOT_TUNED] {
            assert_eq!(fonts.fit(Face::Bold, UNDER, &clean(said), (W - 80) as f32), said);
        }
    }

    #[test]
    fn every_part_of_a_page_has_its_room() {
        // Under the heading: the library's chips and rows, what was found, what was opened; all over the small bar.
        let room = MINI_TOP - 6;
        assert!(LIBRARY_TOP + LIBRARY_ROWS as i32 * LIBRARY_ROW <= room && RESULTS_TOP + RESULT_ROWS as i32 * RESULT_ROW <= room && DETAIL_TOP + DETAIL_ROWS as i32 * DETAIL_ROW <= room);
        assert!(RESULTS_TOP + 4 * RESULT_ROW <= KEYS_TOP && KEYS_TOP + 8 + KEYBOARD_ROWS as i32 * KEY_STEP <= H);
        assert!(MINI_TOP + MINI_TALL <= FOOT_TOP && SUB_TOP + SUB_ROWS as i32 * SUB_ROW <= H - 60);
        // Home: two tiles fill the width; a shelf shows two covers whole and the start of a third.
        assert_eq!(SIDE * 2 + TILE[0] * 2 + GAP, W);
        assert!(SIDE + 2 * SHELF_STEP + 40 < W && SHELF_COVER + 54 + 66 <= SHELF_TALL);
        // What plays: cover, two lines, bar and clocks, buttons, device, next; nothing reaches into the next.
        assert!(NOW_TOP + NOW_COVER < 500 && NOW_BAR[1] + 12.0 + BIG[1] <= (CONTROLS_Y - 50) as f32 && CONTROLS_Y + 50 <= 742 && 828 + 78 <= H - 12);
        assert!(CONTROLS_X[0] - 42 >= 0 && CONTROLS_X[4] + 42 <= W);
        // The larger digits lie in the pieces' picture, clear of the older pieces.
        assert!(BIG_AT[0] + BIG[0] * BIG_LETTERS.len() as f32 <= PARTS_SIZE[0] && BIG_AT[1] + BIG[1] <= PARTS_SIZE[1] && BIG_AT[0] >= 120.0 + 158.0 && BIG_AT[1] >= 40.0 + 72.0);
    }

    #[test]
    fn home_keeps_the_row_the_listener_is_on_in_view() {
        let card = |name: &str| Entry { title: name.into(), ..Entry::default() };
        let rows = vec![HomeRow::Tiles(vec![card("a"), card("b")]), HomeRow::Tiles(vec![card("c")]), HomeRow::Shelf("One", vec![card("d")]), HomeRow::Shelf("Two", vec![card("e")]), HomeRow::Shelf("Three", vec![card("f")])];
        let room = MINI_TOP - 6;
        let (tops, end) = home_tops(&rows);
        assert_eq!((tops[0], tops[2] - tops[1], tops[3] - tops[2], end - tops[4]), (HOME_TOP, TILE[1] + GAP, SHELF_TALL, SHELF_TALL));
        // Among the tiles nothing moves; a shelf comes to the top; the last one stands on the room's foot.
        assert_eq!((home_scroll(&rows, 0, room), home_scroll(&rows, 1, room)), (0, 0));
        for on in 2..rows.len() {
            let scroll = home_scroll(&rows, on, room);
            assert!(tops[on] - scroll >= 0 && tops[on] + SHELF_TALL - scroll <= room, "shelf {on} at {scroll}");
        }
        assert_eq!(home_scroll(&rows, 4, room), end - room);
        // A page that ends before its room does is not moved.
        assert_eq!(home_scroll(&rows[..3], 2, room), 0);
    }

    #[test]
    fn a_name_is_broken_between_words_and_the_bars_names_fit() {
        let Some(fonts) = Fonts::load() else {
            return;
        };
        assert_eq!(wrap(&fonts, Face::Bold, 22.0, "Short", 150.0), ("Short".to_string(), String::new()));
        let (first, second) = wrap(&fonts, Face::Bold, 22.0, "After Hours Deluxe Edition", 150.0);
        assert!(first == "After Hours" && second.starts_with("Deluxe") && fonts.width(Face::Bold, 22.0, &second) <= 150.0, "{first} / {second}");
        let (first, second) = wrap(&fonts, Face::Bold, 22.0, "Supercalifragilistic", 100.0);
        assert!(first.ends_with("...") && second.is_empty());
        // The foot's three names fit their thirds of the bar.
        for name in SECTIONS {
            assert!(fonts.width(Face::Bold, 21.0, name) <= 152.0, "{name}");
        }
        let chips: f32 = CHIPS.iter().map(|name| fonts.width(Face::Bold, 22.0, name).round() + 36.0 + 10.0).sum();
        assert!(SIDE as f32 + chips <= W as f32, "the chips end at {chips}");
        let kinds: f32 = app::HOME_CHIPS.iter().map(|name| fonts.width(Face::Bold, 22.0, name).round() + 36.0 + 10.0).sum();
        assert!((SIDE + 58) as f32 + kinds <= W as f32, "Home's kinds end at {kinds}");
    }
}
