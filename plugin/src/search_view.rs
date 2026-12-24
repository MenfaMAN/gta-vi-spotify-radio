//! The search of the panel, painted: the words so far, the letters under them, and what was found
//! as tiles with their covers, a column for each kind. A part of `screen`, kept in a file of its own.

use super::*;
use crate::search::{self, CELLS, Cell, Found, KINDS, SHOWN, State, cell, spot};

/// The words so far, under the kinds.
const FIELD: [i32; 4] = [LEFT, GRID_TOP, RIGHT - LEFT, 48];
/// The keyboard: five rows across the whole page.
const KEYS_TOP: i32 = GRID_TOP + 56;
const KEY_TALL: i32 = 27;
const KEY_STEP: i32 = 32;
const KEY_GAP: i32 = 6;
const KEY_ROWS: i32 = 5;
/// What was found: the names of the kinds, then a tile each, its cover at its left and as tall as it is.
const HEADS_TOP: i32 = KEYS_TOP + KEY_ROWS * KEY_STEP + 4;
const HEAD: i32 = 30;
const FOUND: [i32; 2] = [280, 74];
const FOUND_GAP: [i32; 2] = [12, 8];
const DIM: Color = [110, 110, 110, 255];

/// Where the cell numbered `at` of the letters is in the panel.
pub(super) fn cell_rect(at: usize) -> [f32; 4] {
    let (spot, columns) = (spot(at), search::COLUMNS as f32);
    let step = ((RIGHT - LEFT + KEY_GAP) as f32) / columns;
    [(LEFT as f32 + spot.column as f32 * step).round(), (KEYS_TOP + spot.row as i32 * KEY_STEP) as f32, (spot.wide as f32 * step - KEY_GAP as f32).round(), KEY_TALL as f32]
}

/// Where the tile of the kind numbered `column`, the `row`th of it, is in the panel.
pub(super) fn found_rect(column: usize, row: usize) -> [f32; 4] {
    let (column, row) = (column as i32, row as i32);
    [(LEFT + column * (FOUND[0] + FOUND_GAP[0])) as f32, (HEADS_TOP + HEAD + row * (FOUND[1] + FOUND_GAP[1])) as f32, FOUND[0] as f32, FOUND[1] as f32]
}

/// What the page is painted for: it is painted anew when this changes. Walking the strip or what was found
/// changes nothing of it.
pub(super) fn painted_for(browser: &Browser, found: &Found, state: &State) -> String {
    format!("search {:?} {} {} {} {state:?} {}", browser.search.text, browser.search.in_results, browser.search.version(), found.len(), crate::grid::back_word(browser))
}

pub(super) fn paint(canvas: &mut Canvas, fonts: &Fonts, covers: &Covers, browser: &Browser, found: &Found, state: &State, accent: Color) {
    let search = &browser.search;
    let [x, y, w, h] = FIELD;
    canvas.round(FIELD, h as f32 / 2.0, CHIP);
    // A looking glass: a ring and its handle.
    canvas.ring([x + 18, y + 13, 18, 18], 9.0, 2.5, GREY);
    for step in 0..6 {
        canvas.circle((x + 34 + step) as f32, (y + 29 + step) as f32, 1.6, GREY);
    }
    let (left, baseline) = ((x + 54) as f32, (y + 32) as f32);
    let said = match state {
        State::Looking => "Searching...".to_string(),
        State::Done if !found.is_empty() => format!("{} found", found.len()),
        _ => String::new(),
    };
    let said_wide = fonts.width(Face::Regular, 16.0, &said);
    canvas.text(fonts, Face::Regular, 16.0, (x + w - 24) as f32 - said_wide, baseline - 2.0, GREY, &said);
    if search.text.is_empty() {
        canvas.text(fonts, Face::Regular, 22.0, left, baseline, DIM, "What do you want to play?");
        canvas.fill([left as i32 - 4, y + 11, 2, 26], accent);
    } else {
        let end = canvas.text_in(fonts, Face::Bold, 24.0, left, baseline, (w - 54 - 48) as f32 - said_wide, WHITE, &search.text);
        canvas.fill([end as i32 + 3, y + 11, 2, 26], accent);
    }

    // The keys: thin enough for what marks the listener's one to show through from under the page.
    for at in 0..CELLS {
        let [x, y, w, h] = rect(cell_rect(at));
        canvas.round([x, y, w, h], 8.0, TILE_GROUND);
        let (middle, base) = (x as f32 + w as f32 / 2.0, y as f32);
        match cell(at) {
            Cell::Letter(letter) => canvas.text_mid(fonts, Face::Bold, 18.0, middle, base + 20.0, WHITE, &letter.to_ascii_uppercase().to_string()),
            Cell::Space => canvas.text_mid(fonts, Face::Bold, 15.0, middle, base + 18.0, WHITE, "space"),
            Cell::Delete => canvas.text_mid(fonts, Face::Bold, 15.0, middle, base + 18.0, WHITE, "delete"),
        }
    }

    let middle = (LEFT + RIGHT) as f32 / 2.0;
    if found.is_empty() {
        let (what, how) = match state {
            State::NotConnected => ("Search needs your library", "Connect it in Settings, then all of Spotify can be searched from here.".to_string()),
            State::Idle => ("Search Spotify", "Pick letters above: songs, albums, playlists and podcasts appear here as you type.".to_string()),
            State::Looking => ("Searching...", String::new()),
            State::Failed(_) => ("Spotify did not answer", "Change the words to ask again.".to_string()),
            State::Done => ("Nothing found", format!("Spotify has nothing for \"{}\".", search.text.trim())),
        };
        canvas.text_mid(fonts, Face::Bold, 30.0, middle, (HEADS_TOP + 130) as f32, WHITE, what);
        canvas.text_mid(fonts, Face::Regular, 19.0, middle, (HEADS_TOP + 168) as f32, GREY, &how);
        return;
    }
    for (column, hits) in found.kinds.iter().enumerate() {
        let [x, ..] = found_rect(column, 0);
        canvas.text(fonts, Face::Bold, 17.0, x, (HEADS_TOP + 21) as f32, if hits.is_empty() { DIM } else { WHITE }, KINDS[column]);
        for (row, hit) in hits.iter().take(SHOWN).enumerate() {
            let [x, y, w, h] = rect(found_rect(column, row));
            canvas.round([x, y, w, h], 6.0, TILE_GROUND);
            cover(canvas, covers, &Entry { image: hit.entry.image.clone(), uri: hit.entry.uri.clone(), ..Entry::default() }, x, y, h as u32, 6.0);
            let (left, room) = ((x + h + 14) as f32, (w - h - 24) as f32);
            canvas.text_in(fonts, Face::Bold, 17.0, left, (y + 32) as f32, room, WHITE, &cues::clean(&hit.entry.title));
            canvas.text_in(fonts, Face::Regular, 14.0, left, (y + 55) as f32, room, GREY, &cues::clean(&hit.entry.by));
        }
    }
}

/// What marks where the listener is: laid under the page, and over it.
pub(super) fn sprites(browser: &Browser, found: &Found, accent: Color, on_screen: impl Fn([f32; 4]) -> [f32; 4]) -> (Vec<Sprite>, Vec<Sprite>) {
    let search = &browser.search;
    if !browser.searching() {
        return Default::default();
    }
    if search.in_results
        && let Some((column, row)) = found.places().get(search.at.min(found.places().len().saturating_sub(1))).copied()
    {
        let [x, y, w, h] = found_rect(column, row);
        return (nine(ROUND_AT, on_screen([x, y, w, h]), FOCUS), vec![disc(on_screen([x + w - 50.0, y + (h - 40.0) / 2.0, 40.0, 40.0]), accent)]);
    }
    let area = cell_rect(search.cell % CELLS);
    // The listener's colour, darkened so that the white letter reads on any of them.
    let ground = [accent[0] / 2, accent[1] / 2, accent[2] / 2, 255];
    (nine(ROUND_AT, on_screen(area), ground), nine(RING_AT, on_screen(grown(area, 3)), WHITE))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_strip_and_what_was_found_fit_under_the_kinds_and_over_the_hints() {
        let last = cell_rect(CELLS - 1);
        assert!((last[0] + last[2] - RIGHT as f32).abs() <= 1.0 && cell_rect(0)[0] == LEFT as f32);
        assert!((0..CELLS - 1).all(|at| spot(at).row != spot(at + 1).row || cell_rect(at)[0] + cell_rect(at)[2] < cell_rect(at + 1)[0]));
        assert!(FIELD[1] >= TAB_TOP + TAB_HEIGHT && FIELD[1] + FIELD[3] < KEYS_TOP && (0..CELLS).map(cell_rect).all(|key| key[1] + key[3] < HEADS_TOP as f32 && key[0] >= LEFT as f32));
        let foot = found_rect(KINDS.len() - 1, SHOWN - 1);
        assert_eq!(foot[0] + foot[2], RIGHT as f32);
        assert!(foot[1] + foot[3] <= HINTS_TOP as f32 - 8.0);
        // The kinds along the top leave room at their right for what a grid says there.
        let fonts = Fonts::load().expect("a font");
        let tabs = tab_rect(&fonts, &crate::browse::ORDER, SETTINGS);
        assert!(tabs[0] + tabs[2] <= (RIGHT - 240) as f32, "{tabs:?}");
    }
}
