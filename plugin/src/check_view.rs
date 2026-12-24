//! The page "Is it working?" and the chip that opens it, painted. A part of `screen`, kept in a file of its own.

use super::*;
use crate::check::{self, State};

const RED: Color = [255, 107, 84, 255];
const CHIP_WORDS: &str = "Is it working?";
const CHIP_SIZE: f32 = 17.0;
/// The room at the chip's left end for its dot.
const DOT: f32 = 20.0;
const TOP: i32 = 148;
const STEP: i32 = 86;
const TALL: i32 = 78;
const GROUND: Color = [255, 255, 255, 14];
/// The sign at a line's left, and where its words begin.
const SIGN: f32 = 15.0;
const WORDS: i32 = 72;
const EDGE_ROOM: i32 = 24;

fn colour(state: State) -> Color {
    match state {
        State::Good => GREEN,
        State::ToDo => RED,
        State::NotKnown => GREY,
    }
}

/// Where the chip is: at the right end of the row of kinds.
pub(super) fn chip_rect(fonts: &Fonts) -> [f32; 4] {
    let wide = (fonts.width(Face::Bold, CHIP_SIZE, CHIP_WORDS) + DOT + 36.0).round();
    [RIGHT as f32 - wide, TAB_TOP as f32, wide, TAB_HEIGHT as f32]
}

/// The chip, its dot in the colour of the worst line.
pub(super) fn paint_chip(canvas: &mut Canvas, fonts: &Fonts, lines: &[check::Line]) {
    let area = chip_rect(fonts);
    let [x, y, _, h] = area;
    canvas.round(rect(area), h / 2.0, CHIP);
    canvas.circle(x + 23.0, y + h / 2.0, 6.0, colour(check::worst(lines)));
    canvas.text(fonts, Face::Bold, CHIP_SIZE, x + 18.0 + DOT, y + 26.0, WHITE, CHIP_WORDS);
}

fn line_rect(slot: usize) -> [i32; 4] {
    [LEFT, TOP + slot as i32 * STEP, RIGHT - LEFT, TALL]
}

pub(super) fn paint_page(canvas: &mut Canvas, fonts: &Fonts, lines: &[check::Line]) {
    let left = LEFT as f32;
    canvas.text(fonts, Face::Bold, 14.0, left, 46.0, GREY, "SETTINGS");
    canvas.text(fonts, Face::Bold, 38.0, left, 90.0, WHITE, CHIP_WORDS);
    canvas.text(fonts, Face::Regular, 18.0, left, 122.0, GREY, &check::summary(lines));
    for (slot, line) in lines.iter().enumerate() {
        let [x, y, w, h] = line_rect(slot);
        let tint = colour(line.state);
        canvas.round([x, y, w, h], 10.0, GROUND);
        sign(canvas, fonts, line.state, (x + 38) as f32, (y + h / 2) as f32);
        let (words, right) = ((x + WORDS) as f32, (x + w - EDGE_ROOM) as f32);
        canvas.text(fonts, Face::Bold, 20.0, words, (y + 33) as f32, WHITE, line.title);
        let room = right - words - fonts.width(Face::Bold, 20.0, line.title) - 40.0;
        let value = fonts.fit(Face::Bold, 18.0, &cues::clean(&line.value), room);
        canvas.text(fonts, Face::Bold, 18.0, right - fonts.width(Face::Bold, 18.0, &value), (y + 33) as f32, tint, &value);
        // What is to be done is to be read first; what only explains stands back.
        canvas.text_in(fonts, Face::Regular, 17.0, words, (y + 60) as f32, right - words, if line.state == State::ToDo { WHITE } else { GREY }, &cues::clean(&line.about));
    }
}

/// A tick, an exclamation mark or a question mark on a disc: the colour is not all there is to tell them by.
fn sign(canvas: &mut Canvas, fonts: &Fonts, state: State, x: f32, y: f32) {
    canvas.circle(x, y, SIGN, colour(state));
    match state {
        State::Good => {
            let mut stroke = |from: [f32; 2], to: [f32; 2]| {
                for step in 0..=16 {
                    let along = step as f32 / 16.0;
                    canvas.circle(x + from[0] + (to[0] - from[0]) * along, y + from[1] + (to[1] - from[1]) * along, 1.7, BLACK);
                }
            };
            stroke([-6.5, 0.5], [-2.0, 5.0]);
            stroke([-2.0, 5.0], [6.5, -4.5]);
        }
        State::ToDo => canvas.text_mid(fonts, Face::Bold, 22.0, x, y + 8.0, BLACK, "!"),
        State::NotKnown => canvas.text_mid(fonts, Face::Bold, 20.0, x, y + 7.0, BLACK, "?"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::check::{Facts, LINES, Sounds, all_well, first_evening};
    use crate::setup::{Login, Player};

    #[test]
    fn the_chip_stands_clear_of_the_kinds_and_the_lines_over_the_foot() {
        let fonts = Fonts::load().expect("a font");
        let (kind, chip) = (tab_rect(&fonts, &crate::browse::ORDER, SETTINGS), chip_rect(&fonts));
        // With the ring of the highlight around each.
        assert!(kind[0] + kind[2] + 5.0 < chip[0] - 5.0, "{kind:?} {chip:?}");
        assert_eq!(chip[0] + chip[2], RIGHT as f32);
        let last = line_rect(LINES - 1);
        assert!(last[1] + last[3] <= HINTS_TOP - 6 && TOP > 122 + 6 && TALL < STEP);
    }

    #[test]
    fn every_line_is_said_whole_with_a_pads_names_and_with_a_keyboards() {
        let fonts = Fonts::load().expect("a font");
        let room = (RIGHT - LEFT - EDGE_ROOM - WORDS) as f32;
        let mut every = vec![all_well(), first_evening(), Facts { demo: true, ..all_well() }];
        every.extend([Player::NeedsPairing, Player::NeedsKey, Player::Down].map(|player| Facts { player, ..all_well() }));
        every.extend([Login::Failed("refused".into()), Login::Waiting, Login::HasClient].map(|login| Facts { login, ..all_well() }));
        every.extend([None, Some(false)].map(|answered| Facts { answered, ..all_well() }));
        every.extend([Some(check::Version::Other { whole: true }), Some(check::Version::Other { whole: false }), None].map(|version| Facts { version, vise: Some(false), headphones: None, ..all_well() }));
        every.extend([Sounds::Elsewhere("Living room television".into()), Sounds::Silent, Sounds::NotAsked, Sounds::Waiting, Sounds::Paused].map(|sounds| Facts { sounds, ..all_well() }));
        for (facts, take) in every.iter().flat_map(|facts| [(facts, "A"), (facts, "Enter")]) {
            for line in check::lines(facts, take, "GTA VI car radio") {
                assert!(fonts.width(Face::Regular, 17.0, &line.about) <= room, "{}", line.about);
                assert!(fonts.width(Face::Bold, 20.0, line.title) + fonts.width(Face::Bold, 18.0, &line.value) + 40.0 <= room, "{}", line.value);
            }
        }
    }
}
