//! Pictures of ours drawn by the game itself, as its scripts draw theirs: a picture is given to the game
//! through VISE (it becomes a texture of the game's), and drawn each frame with the game's script sprite
//! call. Nothing is drawn over the game from outside, so frame generation sees it as any other game UI.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use super::hash::name_hash;
use super::vise;
use crate::vicehook;

/// GRAPHICS::_DRAW_SCRIPT_SPRITE_WITH_UV on 1.0.2.1.
const DRAW_SPRITE: u64 = 0x9F47_B86C_D5A2_8148;

/// A picture the game holds: drawn with `draw`, changed with `Picture::set`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Picture {
    key: u64,
    name: u32,
}

impl Picture {
    /// Gives the game `width` x `height` pixels (RGBA, rows from the top) under `name`; the same name
    /// again replaces the picture. On the game's script thread only.
    pub fn set(name: &str, width: u32, height: u32, pixels: &[u8]) -> Option<Picture> {
        if pixels.len() != width as usize * height as usize * 4 {
            return None;
        }
        let (key, name) = give(name, width, height, pixels)?;
        Some(Picture { key, name })
    }
}

/// How many pictures of the game's stand behind one name of ours. A picture given again under its name
/// is let go by the game at once, while the frame that draws from it may still be on its way to the
/// screen: on Tequila 0.5.2 the game then fell over in its own drawing (a read of nothing at
/// +0x4d9f055, one second after the panel's second painting). So a new painting goes into a picture the
/// game is not drawing from, and the ones behind a name take turns.
const TURNS: usize = 3;
/// A picture is given anew only when nothing was drawn from it for this long: several frames at any rate.
const REST: Duration = Duration::from_millis(300);
/// A picture behind a name that is no longer the one drawn from, left alone for this long, is given
/// again as a few pixels: three whole pictures behind the panel's page would be three times its video
/// memory. Several times `REST`: what may be painted over after `REST` may as well be made small.
const SPARE: Duration = Duration::from_secs(1);
/// The spare pictures are looked at this often.
const TIDY_EVERY: Duration = Duration::from_millis(250);
const SMALL: u32 = crate::mem::SMALL;
const NOTHING: [u8; (SMALL * SMALL * 4) as usize] = [0; (SMALL * SMALL * 4) as usize];

struct Turn {
    key: u64,
    name: u32,
    drawn: Option<Instant>,
    /// It was given again as a few pixels, and holds nothing to draw.
    small: bool,
}

struct Name {
    name: String,
    turns: Vec<Turn>,
    waits: bool,
    /// The picture the latest painting went into: the one that is drawn from.
    current: usize,
}

/// The name the game knows the picture of this turn by.
fn under(name: &str, turn: usize) -> String {
    if turn == 0 { name.to_string() } else { format!("{name}_{}", turn + 1) }
}

static NAMES: Mutex<Vec<Name>> = Mutex::new(Vec::new());
static IN_PLACE: AtomicBool = AtomicBool::new(false);

/// For a test only: pictures are given anew under their one name, as before the turns.
pub fn replace_in_place(on: bool) {
    IN_PLACE.store(on, Ordering::SeqCst);
}

/// Gives the game the pixels as the picture `name` and says which of the game's pictures (key, name) is
/// to be drawn for it from now on. None: not taken, or every picture behind the name was drawn a moment
/// ago and the painting has to be offered again at the next frame (what is held stays good to draw).
pub(super) fn give(name: &str, width: u32, height: u32, pixels: &[u8]) -> Option<(u64, u32)> {
    if IN_PLACE.load(Ordering::SeqCst) {
        return vise::picture(name, width, height, pixels).map(|key| (key, name_hash(name)));
    }
    let mut names = NAMES.lock().ok()?;
    let at = names.iter().position(|held| held.name == name).unwrap_or_else(|| {
        names.push(Name { name: name.to_string(), turns: Vec::new(), waits: false, current: 0 });
        names.len() - 1
    });
    let held = &mut names[at];
    let now = Instant::now();
    let rested: Vec<Option<Duration>> = held.turns.iter().map(|turn| turn.drawn.map(|drawn| now.saturating_duration_since(drawn))).collect();
    let Some(turn) = turn_for(&rested, TURNS, REST) else {
        if !held.waits {
            held.waits = true;
            vicehook::log(&format!("a new painting of {name} waits a moment: the game still draws from all {TURNS} pictures of it"));
        }
        return None;
    };
    held.waits = false;
    let under = under(name, turn);
    let key = vise::picture(&under, width, height, pixels)?;
    let given = Turn { key, name: name_hash(&under), drawn: None, small: false };
    let answer = (given.key, given.name);
    held.current = turn;
    if turn < held.turns.len() {
        held.turns[turn] = given;
    } else {
        held.turns.push(given);
    }
    Some(answer)
}

/// Notes that the game was asked to draw from this picture in this frame.
pub(super) fn drawn(key: u64, name: u32) {
    let Ok(mut names) = NAMES.lock() else {
        return;
    };
    if let Some(turn) = names.iter_mut().flat_map(|held| held.turns.iter_mut()).find(|turn| turn.key == key && turn.name == name) {
        turn.drawn = Some(Instant::now());
    }
}

/// Each frame: a spare picture (one behind a name that is not the one drawn from) that was left alone
/// for `SPARE` is given again as a few pixels, so that the game holds one whole picture for a name and
/// not three. On the game's script thread only.
pub fn tidy() {
    static LOOKED: Mutex<Option<Instant>> = Mutex::new(None);
    {
        let mut looked = LOOKED.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if looked.is_some_and(|at| at.elapsed() < TIDY_EVERY) {
            return;
        }
        *looked = Some(Instant::now());
    }
    let Ok(mut names) = NAMES.lock() else {
        return;
    };
    let now = Instant::now();
    for held in names.iter_mut() {
        let rested: Vec<Option<Duration>> = held.turns.iter().map(|turn| turn.drawn.map(|drawn| now.saturating_duration_since(drawn))).collect();
        for turn in spares(&rested, held.current, SPARE) {
            if !held.turns[turn].small
                && let Some(key) = vise::picture(&under(&held.name, turn), SMALL, SMALL, &NOTHING)
            {
                (held.turns[turn].key, held.turns[turn].small) = (key, true);
            }
        }
    }
}

/// Nothing of `name` was drawn for a good while (its page is put away): every picture behind it is given
/// again as a few pixels. Whoever holds one of them to draw from must forget it. Gives how many were
/// made small. On the game's script thread only.
pub fn rest(name: &str) -> usize {
    let mut made = 0;
    if let Ok(mut names) = NAMES.lock()
        && let Some(held) = names.iter_mut().find(|held| held.name == name)
    {
        for turn in 0..held.turns.len() {
            if !held.turns[turn].small
                && let Some(key) = vise::picture(&under(name, turn), SMALL, SMALL, &NOTHING)
            {
                (held.turns[turn].key, held.turns[turn].small) = (key, true);
                made += 1;
            }
        }
    }
    // And whatever else the game holds under the name (pictures given in place, for a test).
    made + vise::rest(name)
}

/// The pictures behind a name that may be made small: not the one drawn from (`current`), and left alone
/// for `spare` or never drawn from at all.
fn spares(rested: &[Option<Duration>], current: usize, spare: Duration) -> Vec<usize> {
    rested.iter().enumerate().filter(|(turn, rested)| *turn != current && rested.is_none_or(|rested| rested >= spare)).map(|(turn, _)| turn).collect()
}

/// Which of a name's pictures the next painting goes into, given how long ago each was drawn from (None:
/// never): the one left alone longest if that is `rest` or more, else a further one while fewer than
/// `most` are held. None: all are in use, later. So a picture that is never painted anew while it is
/// shown (the pieces, the phone's icon) stays one picture, and only a page that is painted again while
/// the game draws from it has others to take turns with.
fn turn_for(rested: &[Option<Duration>], most: usize, rest: Duration) -> Option<usize> {
    let longest = rested.iter().enumerate().max_by_key(|(_, rested)| rested.unwrap_or(Duration::MAX)).filter(|(_, rested)| rested.is_none_or(|rested| rested >= rest));
    longest.map(|(turn, _)| turn).or((rested.len() < most).then_some(rested.len()))
}

/// Draws the part `uv` (left, top, right, bottom, 0 to 1) of `picture` in `area` (left, top, width, height,
/// as parts of the screen), tinted with `color` (red, green, blue, alpha). For this frame only.
pub fn draw(picture: Picture, [x, y, w, h]: [f32; 4], color: [u8; 4], uv: [f32; 4]) {
    let real = |value: f32| u64::from(value.to_bits());
    let cells = [
        picture.key,
        u64::from(picture.name),
        real(x + w / 2.0),
        real(y + h / 2.0),
        real(w),
        real(h),
        real(0.0),
        u64::from(color[0]),
        u64::from(color[1]),
        u64::from(color[2]),
        u64::from(color[3]),
        real(uv[0]),
        real(uv[1]),
        real(uv[2]),
        real(uv[3]),
    ];
    vicehook::native(DRAW_SPRITE, &cells);
    drawn(picture.key, picture.name);
}

#[cfg(test)]
mod tests {
    use super::*;

    const REST: Duration = Duration::from_millis(300);

    fn ms(ms: u64) -> Option<Duration> {
        Some(Duration::from_millis(ms))
    }

    #[test]
    fn the_first_paintings_of_a_name_each_get_a_picture_of_their_own() {
        assert_eq!(turn_for(&[], 3, REST), Some(0));
        assert_eq!(turn_for(&[ms(0)], 3, REST), Some(1));
        assert_eq!(turn_for(&[ms(120), ms(0)], 3, REST), Some(2));
        // One left alone long enough is taken again before a third is made.
        assert_eq!(turn_for(&[ms(500), ms(0)], 3, REST), Some(0));
    }

    #[test]
    fn a_picture_never_painted_anew_while_it_is_shown_stays_one_picture() {
        // The pieces and the phone's icon: given once, drawn, put away, given again much later.
        assert_eq!(turn_for(&[ms(9000)], 3, REST), Some(0));
        assert_eq!(turn_for(&[None], 3, REST), Some(0));
    }

    #[test]
    fn spare_pictures_are_made_small_and_the_one_drawn_from_never_is() {
        const SPARE: Duration = Duration::from_secs(1);
        // The page was painted three times in a second: the third painting is on the screen.
        assert_eq!(spares(&[ms(700), ms(400), ms(0)], 2, SPARE), Vec::<usize>::new());
        assert_eq!(spares(&[ms(1300), ms(1000), ms(0)], 2, SPARE), [0, 1]);
        // One that was given and never drawn from (a painting overtaken by the next) is spare at once.
        assert_eq!(spares(&[ms(0), None, ms(20)], 0, SPARE), [1]);
        // The one drawn from stays whole however long ago that was: its page is put away, and whoever
        // holds it will draw from it again. Only `rest` makes it small, and tells its holder.
        assert_eq!(spares(&[ms(60_000), ms(60_200)], 0, SPARE), [1]);
    }

    #[test]
    fn a_later_painting_goes_into_the_picture_left_alone_longest() {
        assert_eq!(turn_for(&[ms(900), ms(450), ms(0)], 3, REST), Some(0));
        assert_eq!(turn_for(&[ms(10), ms(700), ms(350)], 3, REST), Some(1));
        // One that was given and never drawn from is as rested as can be.
        assert_eq!(turn_for(&[ms(900), None, ms(0)], 3, REST), Some(1));
    }

    #[test]
    fn the_picture_on_the_screen_is_never_the_one_replaced() {
        // The one drawn this frame has rested 0 ms: with the others drawn a moment ago too, the painting waits.
        assert_eq!(turn_for(&[ms(120), ms(40), ms(0)], 3, REST), None);
        assert_eq!(turn_for(&[ms(299), ms(40), ms(0)], 3, REST), None);
        assert_eq!(turn_for(&[ms(300), ms(40), ms(0)], 3, REST), Some(0));
    }
}
