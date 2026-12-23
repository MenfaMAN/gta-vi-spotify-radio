//! The foot of the panel where it says how the panel is kept open, and, once it stays, what its own
//! buttons do. A part of `screen`, kept in a file of its own.

use super::*;
use crate::stay::Foot;

/// The small line under the line of buttons.
const NOTE_BASE: i32 = HINTS_TOP + 74;
const NOTE_SIZE: f32 = 14.0;
const NOTE_LEFT: f32 = 40.0;

/// With the menu held open: what keeps the panel, under the line of buttons. Gives where the words end.
pub(super) fn offer(canvas: &mut Canvas, fonts: &Fonts, foot: &Foot) -> f32 {
    let Foot::Offer { pad, key } = foot else {
        return 0.0;
    };
    let x = canvas.text(fonts, Face::Bold, NOTE_SIZE, NOTE_LEFT, NOTE_BASE as f32, WHITE, key) + 6.0;
    let words = if *pad { "together keep this open with the D-pad let go: then the D-pad moves in all four directions, A selects, B goes back" } else { "keeps this open with the key let go: then the arrows move in all four directions, Enter selects, Backspace goes back" };
    canvas.text(fonts, Face::Regular, NOTE_SIZE, x, NOTE_BASE as f32, GREY, words)
}

/// With the panel staying open: the foot is its own. False when it does not stay (the foot is the usual
/// one then). `take` and `back` are what A and B do where the listener is.
#[allow(clippy::too_many_arguments)]
pub(super) fn paint(canvas: &mut Canvas, fonts: &Fonts, foot: &Foot, hints: &Hints, take: &str, back: &str, episode: bool, on_song: bool) -> bool {
    let Foot::Open { pad, lasts } = foot else {
        return false;
    };
    canvas.fill([24, HINTS_TOP, PANEL[0] as i32 - 48, 1], EDGE);
    let closer = if *pad { "B" } else { "Backspace" };
    let note = match lasts {
        Some(seconds) => format!("Stays open. Closes with {closer}, or by itself after {seconds} s without a press. The triggers and sticks still drive."),
        None => format!("Stays open until {closer} closes it. The triggers and sticks still drive."),
    };
    canvas.text(fonts, Face::Regular, NOTE_SIZE, NOTE_LEFT, NOTE_BASE as f32, GREY, &note);
    let baseline = (HINTS_TOP + 48) as f32;
    if !hints.said.is_empty() {
        let said: String = hints.said.chars().take(SAID_LETTERS).collect();
        canvas.text_mid(fonts, Face::Bold, 18.0, PANEL[0] as f32 / 2.0, baseline, WHITE, &said);
        return true;
    }
    line(canvas, fonts, &entries(*pad, hints, take, back, episode, on_song));
    true
}

/// A button's part of the line: what is held with it, the buttons, what they do.
type Entry3 = (String, Vec<String>, String);

fn entries(pad: bool, hints: &Hints, take: &str, back: &str, episode: bool, on_song: bool) -> Vec<Entry3> {
    let track = if episode { "Episode" } else { "Track" };
    let one = |name: &str| vec![name.to_string()];
    let (a, b) = if pad { ("A", "B") } else { ("Enter", "Backspace") };
    let mut entries = vec![(String::new(), one(if pad { "D-pad" } else { "Arrows" }), "Move".to_string()), (String::new(), one(a), take.to_string()), (String::new(), one(b), back.to_string())];
    if pad {
        entries.push((a.to_string(), vec!["\u{2190}".to_string(), "\u{2192}".to_string()], track.to_string()));
        entries.push((b.to_string(), vec!["\u{2191}".to_string(), "\u{2193}".to_string()], "Volume".to_string()));
    } else {
        // A keyboard has keys of its own for these, whatever is open.
        entries.push((String::new(), hints.track.to_vec(), track.to_string()));
        entries.push((String::new(), hints.volume.to_vec(), "Volume".to_string()));
    }
    if on_song {
        entries.push((a.to_string(), Vec::new(), "Queue".to_string()));
    }
    entries
}

/// The line of buttons, as the usual foot draws it. Gives where it ends.
fn line(canvas: &mut Canvas, fonts: &Fonts, entries: &[Entry3]) -> f32 {
    let (top, baseline) = ((HINTS_TOP + 28) as f32, (HINTS_TOP + 48) as f32);
    let mut x = 40.0;
    for (hold, names, does) in entries {
        if !hold.is_empty() {
            x = canvas.text(fonts, Face::Regular, 16.0, x, baseline, GREY, "Hold") + 8.0;
            key(canvas, fonts, hold, x, top);
            x += key_width(fonts, hold) + 6.0;
            if !names.is_empty() {
                x = canvas.text(fonts, Face::Bold, 16.0, x, baseline, GREY, "+") + 6.0;
            }
        }
        for name in names {
            key(canvas, fonts, name, x, top);
            x += key_width(fonts, name) + 6.0;
        }
        x = canvas.text(fonts, Face::Bold, 17.0, x + 4.0, baseline, WHITE, does) + 34.0;
    }
    x - 34.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_foot_fits_the_panel_with_a_pads_names_and_with_a_keyboards() {
        let fonts = Fonts::load().expect("a font");
        let mut canvas = Canvas::new(PANEL[0], PANEL[1]);
        let room = PANEL[0] as f32 - 40.0;
        let keyboard = Hints { moves: [",".into(), ".".into()], take: "P".into(), back: "F8".into(), hold: Default::default(), track: ["PgUp".into(), "PgDn".into()], volume: ["[".into(), "]".into()], said: String::new() };
        // The longest words A and B have: on a song of something opened, and on the search's strip.
        for (take, back) in [("Select", "Back"), ("Change", "Close"), ("Select", "Letters"), ("Select", "Delete")] {
            let end = line(&mut canvas, &fonts, &entries(true, &Hints::pad(), take, back, true, true));
            assert!(end <= room, "a pad's: {end}");
            let end = line(&mut canvas, &fonts, &entries(false, &keyboard, take, back, true, true));
            assert!(end <= room, "a keyboard's: {end}");
        }
        for (pad, key) in [(true, "LT + RT"), (false, "Insert"), (false, "RightBracket")] {
            assert!(offer(&mut canvas, &fonts, &Foot::Offer { pad, key: key.into() }) <= room);
        }
        assert_eq!(offer(&mut canvas, &fonts, &Foot::Plain), 0.0);
        assert!(NOTE_BASE + 6 <= PANEL[1] as i32);
        for foot in [Foot::Open { pad: true, lasts: Some(20) }, Foot::Open { pad: false, lasts: None }] {
            assert!(paint(&mut canvas, &fonts, &foot, &keyboard, "Select", "Close", false, false));
        }
        assert!(!paint(&mut canvas, &fonts, &Foot::Offer { pad: true, key: "LT + RT".into() }, &keyboard, "Select", "Close", false, false));
    }
}
