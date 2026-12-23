//! The app's page shown by the phone's own screen, not laid over the game's picture: the page is the picture
//! behind the phone's home screen (its wallpaper, which the game draws on the glass itself: lit as the
//! phone is, slanted as it is held, behind the thumb, and moved with it in every picture the game makes),
//! and the home screen's tiles and the name under them are taken away while the app is open. Closing the
//! app puts all of it back; a phone put away is built anew by the game's script when it next comes up.

use std::time::{Duration, Instant};

use crate::glass::{self, Glass};
use crate::larp::phone as game;
use crate::paint::Canvas;
use crate::screen::Sprite;
use crate::vicehook;

/// The pictures the page is given to the game as, in turn: the phone's screen takes a changed page only
/// as another picture (the same picture given anew is not looked at again; seen in the game).
pub const NAMES: [&str; 2] = ["spotify_radio_phone_inside", "spotify_radio_phone_inside_b"];
/// A changed page is given to the game this often at most.
const EVERY: Duration = Duration::from_millis(80);
const GROUND: [u8; 4] = [18, 18, 18, 255];
/// A picture with nothing in it: what a tile of the home screen shows while it is made see-through.
const CLEAR: &str = "spotify_radio_phone_clear";

/// What of the home screen `Ways::hide` takes away, bit by bit: its tiles (out of its list), the name under
/// them, its second list, its box of reminders; then the fields of `FIELDS`; and `SEE_THROUGH`: the tiles
/// stay in the list and only show nothing (the home's focus then stays on the tile it was on).
pub const TILES: i32 = 1;
pub const NAME: i32 = 2;
pub const SECOND: i32 = 4;
pub const REMINDERS: i32 = 8;
pub const SEE_THROUGH: i32 = 512;
/// The home screen no longer takes the buttons while the app is open: the game then lists none of its
/// prompts (REMINDERS, SELECT, EXIT) at the screen's edge. Seen in the game.
pub const BUTTONS: i32 = 128;
/// What is taken away as the plugin comes.
pub const AS_IT_COMES: i32 = TILES | NAME | REMINDERS | BUTTONS;
/// The clock's words: what the game's script holds there is not ours to keep, so nothing is put back (the
/// script writes the time anew with every minute of the game).
const CLOCK: u64 = 0x78;
/// Fields of the home screen held at nothing while the app is open (the bit, where, how many bytes): the
/// weather's picture, the clock's words, whether X is offered, whether the home takes the buttons, a label.
const FIELDS: [(i32, u64, u64); 5] = [(16, 0x68, 8), (32, CLOCK, 8), (64, 0x99, 1), (128, 0x40, 4), (256, 0x94, 4)];

/// A field of the home screen held at nothing: what it last had, and how often it was emptied.
#[derive(Debug, Clone, Copy)]
struct Held {
    at: u64,
    size: u64,
    before: u64,
    times: u32,
}

/// How it is done: tried in the game with a debug build (`phone_hide`, `phone_top`, `phone_poke`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ways {
    /// What of the home screen is taken away: 1 its tiles, 2 the name under them, 4 its second list, 8 its
    /// box of reminders.
    pub hide: i32,
    /// The room left at the page's top for the phone's own line of time and weather, in the page's pixels.
    pub top: i32,
    /// Debug: a field of the home screen's object written while the app is open (how far from the
    /// object's base, how many bytes, what), to find what shows what; put back when another is tried.
    pub poke: [u64; 5],
    pub debug: bool,
}

pub struct Inside {
    home: u64,
    /// What was taken away, to be put back: the home's own picture, how many tiles, how many in the second
    /// list, whether the name showed, and the field tried.
    wallpaper: u64,
    tiles: Option<u32>,
    second: Option<u32>,
    name: Option<u8>,
    reminders: Option<u8>,
    held: Vec<Held>,
    /// The tiles made see-through: each one's number, picture and dot as they were.
    icons: Vec<(u32, u64, u8)>,
    /// What the picture the game has was made of, and when it was made.
    shown: Vec<[i32; 13]>,
    version: u32,
    made_at: Instant,
    flip: usize,
    given: u32,
}

/// The page as one picture: its layers and the pieces laid over them, as the game would draw them, under
/// `top` pixels of room for the phone's own line.
pub fn composed(glass: &Glass, sprites: &[Sprite], top: i32) -> Canvas {
    let page = &glass.layers[glass::PAGE_LAYER].canvas;
    let (wide, tall, top) = (page.width as i32, page.height as i32, top.max(0));
    let mut canvas = Canvas::new(page.width, page.height + top as u32);
    // The room at the top is of the colour the page has at its top, so that the two are of a piece; the
    // page's rounded corners are not the glass's, which has its own.
    let at = ((10 * page.width + page.width / 2) * 4) as usize;
    let head = if page.pixels.len() > at + 3 && page.pixels[at + 3] == 255 { [page.pixels[at], page.pixels[at + 1], page.pixels[at + 2], 255] } else { GROUND };
    canvas.fill([0, 0, wide, top + 48], head);
    canvas.fill([0, top + 48, wide, tall - 48], GROUND);
    let whole = [0.0, 0.0, page.width as f32, page.height as f32];
    for sprite in sprites {
        if sprite.layer == glass::PAGE_LAYER && sprite.area == whole && sprite.color == [255; 4] && sprite.part == [0.0, 0.0, 1.0, 1.0] {
            lay_whole(&mut canvas, page, top as usize);
            continue;
        }
        let [x, y, w, h] = sprite.area;
        canvas.sprite(&glass.layers[sprite.layer].canvas, [x, y + top as f32, w, h], sprite.color, sprite.part);
    }
    canvas
}

/// The whole page over `canvas` (which has no see-through part), `top` rows down: row by row, and a row
/// with nothing see-through in it at once.
fn lay_whole(canvas: &mut Canvas, page: &Canvas, top: usize) {
    let row_bytes = page.width as usize * 4;
    for row in 0..page.height as usize {
        let from = &page.pixels[row * row_bytes..(row + 1) * row_bytes];
        let to = &mut canvas.pixels[(row + top) * row_bytes..(row + top + 1) * row_bytes];
        if from.chunks_exact(4).all(|pixel| pixel[3] == 255) {
            to.copy_from_slice(from);
            continue;
        }
        for (over, under) in from.chunks_exact(4).zip(to.chunks_exact_mut(4)) {
            let alpha = u32::from(over[3]);
            for channel in 0..3 {
                under[channel] = ((u32::from(over[channel]) * alpha + u32::from(under[channel]) * (255 - alpha) + 127) / 255) as u8;
            }
        }
    }
}

/// What a picture is made of, to the pixel: a bar that crept on by less than one is the same picture.
fn told(sprites: &[Sprite]) -> Vec<[i32; 13]> {
    sprites
        .iter()
        .map(|sprite| {
            let ([x, y, w, h], [r, g, b, a], [u1, v1, u2, v2]) = (sprite.area.map(|value| value.round() as i32), sprite.color.map(i32::from), sprite.part.map(|value| (value * 4096.0).round() as i32));
            [sprite.layer as i32, x, y, w, h, r, g, b, a, u1, v1, u2, v2]
        })
        .collect()
}

impl Inside {
    /// The app was opened and `home` is the phone's home screen: the page becomes its picture, and its
    /// tiles and the name under them are taken away. None when the game is not the one this was made for,
    /// or it did not take the picture.
    pub fn open(glass: &Glass, sprites: &[Sprite], ways: Ways, home: u64) -> Option<Inside> {
        if !game::can_write_home() || !game::is_home(home) {
            vicehook::log("Spotify: phone: inside: the phone's home screen is not as it was read from the game: the page is laid over the picture");
            return None;
        }
        let wallpaper = game::home_wallpaper(home).filter(|key| *key != 0)?;
        if ways.debug {
            for (name, class, object) in game::registered() {
                vicehook::log(&format!("Spotify: phone: inside: registered {name:08x} class {class:08x} at {object:x}: {}", game::words(object, 26).iter().map(|word| format!("{word:x}")).collect::<Vec<_>>().join(" ")));
            }
        }
        let canvas = composed(glass, sprites, ways.top);
        let picture = game::Picture::set(NAMES[0], canvas.width, canvas.height, &canvas.pixels)?;
        if !game::set_home_wallpaper(home, picture.key()) {
            vicehook::log("Spotify: phone: inside: the home screen did not take the picture: the page is laid over the picture");
            return None;
        }
        let mut icons = Vec::new();
        if ways.hide & SEE_THROUGH != 0 {
            if let Some(clear) = game::Picture::set(CLEAR, 8, 8, &[0u8; 8 * 8 * 4]) {
                for tile in game::home_tiles(home) {
                    if let Some(look) = game::tile_look(tile).filter(|_| game::set_tile_look(tile, clear.key(), 0)) {
                        icons.push(look);
                    }
                }
            }
        }
        // Tiles that could not be made see-through are taken out of the list, as before.
        let tiles = (ways.hide & TILES != 0 && icons.is_empty()).then(|| game::empty_home_list(home, game::HOME_TILES)).flatten();
        let second = (ways.hide & SECOND != 0).then(|| game::empty_home_list(home, game::HOME_SECOND)).flatten();
        let name = (ways.hide & NAME != 0).then(|| game::home_shows_name(home)).flatten().filter(|_| game::set_home_shows_name(home, 0));
        let reminders = (ways.hide & REMINDERS != 0).then(|| game::home_shows_reminders(home)).flatten().filter(|shows| *shows != 0 && game::set_home_shows_reminders(home, 0));
        let held = FIELDS.iter().filter(|(bit, _, _)| ways.hide & bit != 0).map(|(_, at, size)| Held { at: *at, size: *size, before: 0, times: 0 }).collect();
        vicehook::log(&format!("Spotify: phone: inside: the page of {} x {} is the home screen's picture (it had {wallpaper:x}); taken away: {tiles:?} tiles, {} tiles made see-through, {second:?} in its second list, the name that showed {name:?}, the box of reminders that showed {reminders:?}", canvas.width, canvas.height, icons.len()));
        let mut inside = Inside { home, wallpaper, tiles, second, name, reminders, held, icons, shown: told(sprites), version: glass.layers[glass::PAGE_LAYER].version, made_at: Instant::now(), flip: 0, given: 1 };
        inside.hold(ways.debug);
        Some(inside)
    }

    /// The fields held at nothing are emptied whenever the game's script has written them anew.
    fn hold(&mut self, debug: bool) {
        for held in &mut self.held {
            let Some(now) = game::home_field(self.home, held.at, held.size).filter(|now| *now != 0) else {
                continue;
            };
            if game::poke_home(self.home, held.at, held.size, 0).is_some() {
                (held.before, held.times) = (now, held.times + 1);
                if debug && held.times <= 3 {
                    vicehook::log(&format!("Spotify: phone: inside: {} bytes at {:x} of the home screen are 0 (they were {now:x})", held.size, held.at));
                }
            }
        }
    }

    /// A turn with the app open. False: the home screen is gone, and the page has to be laid over the
    /// picture instead.
    pub fn keep(&mut self, glass: &Glass, sprites: &[Sprite], ways: Ways) -> bool {
        if !game::is_home(self.home) {
            vicehook::log("Spotify: phone: inside: the home screen is gone");
            return false;
        }
        self.hold(ways.debug);
        let (shown, version) = (told(sprites), glass.layers[glass::PAGE_LAYER].version);
        if (shown != self.shown || version != self.version) && self.made_at.elapsed() >= EVERY {
            let started = Instant::now();
            let canvas = composed(glass, sprites, ways.top);
            let made = started.elapsed();
            self.flip = 1 - self.flip;
            if let Some(picture) = game::Picture::set(NAMES[self.flip], canvas.width, canvas.height, &canvas.pixels) {
                let told = game::set_home_wallpaper(self.home, picture.key());
                self.given += 1;
                if ways.debug && (self.given <= 8 || self.given % 50 == 0) {
                    vicehook::log(&format!("Spotify: phone: inside: picture {} given (made in {:.1} ms, given in {:.1} ms, the home told: {told})", self.given, made.as_secs_f64() * 1000.0, (started.elapsed() - made).as_secs_f64() * 1000.0));
                }
            }
            (self.shown, self.version, self.made_at) = (shown, version, Instant::now());
        }
        true
    }

    /// The app is closed: the home screen gets its tiles, its name and its picture back. `up`: the phone
    /// is still up (put away, its home screen is gone and the game's script builds it anew next time).
    /// Says whether the tiles were put back into the home's list (the game then has its focus on the first
    /// of them). With `name_later` the name under the tiles then stays away, for the caller to show again
    /// once the focus is where it was.
    pub fn close(self, up: bool, name_later: bool) -> Closed {
        if !up || !game::is_home(self.home) {
            vicehook::log("Spotify: phone: inside: closed with the phone away: the game builds its home screen anew");
            return Closed { refilled: false, home: 0, name: None };
        }
        let picture = game::set_home_wallpaper(self.home, self.wallpaper);
        // Each tile gets its own picture and dot back: found by its number, wherever the game has it now.
        let mut shown = 0;
        if !self.icons.is_empty() {
            for tile in game::home_tiles(self.home) {
                let before = game::tile_look(tile).and_then(|(id, _, _)| self.icons.iter().find(|(known, _, _)| *known == id));
                if let Some((_, icon, dot)) = before {
                    shown += u32::from(game::set_tile_look(tile, *icon, *dot));
                }
            }
        }
        let fields: Vec<String> = self.held.iter().filter(|held| held.at != CLOCK && held.before != 0).map(|held| format!("{:x}: {}", held.at, game::poke_home(self.home, held.at, held.size, held.before).is_some())).collect();
        let tiles = self.tiles.map(|count| game::fill_home_list(self.home, game::HOME_TILES, count));
        let second = self.second.map(|count| game::fill_home_list(self.home, game::HOME_SECOND, count));
        let later = name_later && tiles == Some(true);
        let name = self.name.filter(|_| !later).map(|shows| game::set_home_shows_name(self.home, shows));
        let reminders = self.reminders.map(|shows| game::set_home_shows_reminders(self.home, shows));
        vicehook::log(&format!("Spotify: phone: inside: closed after {} pictures; put back: the home's own picture {picture}, its tiles {tiles:?}, {shown} of {} tiles shown again, its second list {second:?}, the name {name:?}, the box of reminders {reminders:?}, the fields {fields:?}", self.given, self.icons.len()));
        Closed { refilled: tiles == Some(true), home: self.home, name: self.name.filter(|_| later) }
    }
}

/// What closing the app left: whether the home's tiles were put back into its list, the home screen, and
/// whether the name under the tiles showed when it is still to be shown again.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Closed {
    pub refilled: bool,
    pub home: u64,
    pub name: Option<u8>,
}

impl Closed {
    /// The name under the tiles is kept away (the game's script shows it at every move of the focus).
    pub fn keep_name_away(&self) {
        if self.name.is_some() && game::home_shows_name(self.home).is_some_and(|shows| shows != 0) {
            game::set_home_shows_name(self.home, 0);
        }
    }

    /// The name under the tiles shows again, as it did before the app was opened.
    pub fn show_name(&self) {
        if let Some(shows) = self.name {
            game::set_home_shows_name(self.home, shows);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::paint::WHITE;

    #[test]
    fn a_bar_that_crept_on_by_less_than_a_pixel_is_the_same_picture() {
        let bar = |wide: f32| Sprite { layer: 1, area: [40.0, 614.0, wide, 4.0], color: WHITE, part: [0.0, 0.0, 0.1, 0.1] };
        assert_eq!(told(&[bar(100.2)]), told(&[bar(100.4)]));
        assert_ne!(told(&[bar(100.2)]), told(&[bar(101.2)]));
        assert_ne!(told(&[bar(100.0)]), told(&[Sprite { color: [255, 255, 255, 40], ..bar(100.0) }]));
    }

    #[test]
    fn the_whole_page_is_laid_over_the_ground_with_its_see_through_parts_mixed() {
        let mut page = Canvas::new(4, 2);
        page.fill([0, 0, 4, 1], [200, 100, 0, 255]);
        page.fill([0, 1, 2, 1], [255, 255, 255, 128]);
        let mut canvas = Canvas::new(4, 3);
        canvas.fill([0, 0, 4, 3], [10, 10, 10, 255]);
        lay_whole(&mut canvas, &page, 1);
        let pixel = |x: usize, y: usize| canvas.pixels[(y * 4 + x) * 4..][..4].to_vec();
        assert_eq!((pixel(0, 0), pixel(3, 1), pixel(3, 2)), (vec![10, 10, 10, 255], vec![200, 100, 0, 255], vec![10, 10, 10, 255]));
        assert_eq!(pixel(0, 2), vec![133, 133, 133, 255]);
    }
}
