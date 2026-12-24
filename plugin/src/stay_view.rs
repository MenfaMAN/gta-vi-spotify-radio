//! The foot of the panel: with the menu held open, how to go in; inside, what the buttons do. A part of
//! `screen`, kept in a file of its own.

use super::*;
use crate::stay::Foot;

/// The small line under the line of buttons.
const NOTE_BASE: i32 = HINTS_TOP + 74;
const NOTE_SIZE: f32 = 14.0;
const NOTE_LEFT: f32 = 40.0;

/// `take` and `back` are what A and B do where the listener is.
#[allow(clippy::too_many_arguments)]
pub(super) fn paint(canvas: &mut Canvas, fonts: &Fonts, foot: &Foot, hints: &Hints, take: &str, back: &str, episode: bool, on_song: bool) {
    canvas.fill([24, HINTS_TOP, PANEL[0] as i32 - 48, 1], EDGE);
    canvas.text(fonts, Face::Regular, NOTE_SIZE, NOTE_LEFT, NOTE_BASE as f32, GREY, &note(foot));
    if !hints.said.is_empty() {
        let said: String = hints.said.chars().take(SAID_LETTERS).collect();
        canvas.text_mid(fonts, Face::Bold, 18.0, PANEL[0] as f32 / 2.0, (HINTS_TOP + 48) as f32, WHITE, &said);
        return;
    }
    line(canvas, fonts, &entries(foot, hints, take, back, episode, on_song));
}

fn note(foot: &Foot) -> String {
    match foot {
        Foot::Peek { pad: true } => "Keep Left held and push the right stick down to go in. Let go of Left and this goes away.".into(),
        Foot::Peek { pad: false } => "Press the Down arrow to go in. Let go of the Left arrow and this goes away.".into(),
        Foot::Inside { pad: true, .. } => "Keep Left held while you browse. Let go of it and this goes away.".into(),
        Foot::Inside { pad: false, lasts } => {
            let by_itself = lasts.map(|seconds| format!(" It closes by itself after {seconds} s without a press.")).unwrap_or_default();
            format!("Hold Backspace to close from anywhere.{by_itself}")
        }
    }
}

/// A button's part of the line: what is held with it, the buttons, what they do.
type Entry3 = (String, Vec<String>, String);

fn entries(foot: &Foot, hints: &Hints, take: &str, back: &str, episode: bool, on_song: bool) -> Vec<Entry3> {
    let track = if episode { "Episode" } else { "Track" };
    let one = |name: &str| vec![name.to_string()];
    let alone = |names: Vec<String>, does: &str| (String::new(), names, does.to_string());
    let pad = match foot {
        Foot::Peek { pad } => {
            let next = if *pad { "Y" } else { &hints.track[1] };
            return vec![alone(one(if *pad { "R-stick \u{2193}" } else { "\u{2193}" }), "Browse"), alone(one(&hints.pause), "Pause / play"), alone(one(next), &format!("Next {}", track.to_lowercase()))];
        }
        Foot::Inside { pad, .. } => *pad,
    };
    let (a, b) = if pad { ("A", "B") } else { ("Enter", "Backspace") };
    let mut entries = vec![alone(one(if pad { "R-stick" } else { "Arrows" }), "Move"), alone(one(a), take), alone(one(b), back)];
    if pad {
        entries.push(alone(one("X"), "Pause"));
        entries.push(alone(one("Y"), "Next"));
        entries.push((b.to_string(), vec!["\u{2191}".to_string(), "\u{2193}".to_string()], "Volume".to_string()));
    } else {
        // A keyboard has keys of its own for these, whatever is open.
        entries.push(alone(hints.track.to_vec(), track));
        entries.push(alone(hints.volume.to_vec(), "Volume"));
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
        let keyboard = Hints::keyboard("P".into(), ["PgUp".into(), "PgDn".into()], ["[".into(), "]".into()]);
        for (pad, hints) in [(true, Hints::pad()), (false, keyboard)] {
            for foot in [Foot::Peek { pad }, Foot::Inside { pad, lasts: Some(20) }, Foot::Inside { pad, lasts: None }] {
                for (take, back) in [("Select", "Back"), ("Change", "Close")] {
                    let end = line(&mut canvas, &fonts, &entries(&foot, &hints, take, back, true, true));
                    assert!(end <= room, "{foot:?}: {end}");
                }
                assert!(NOTE_LEFT + fonts.width(Face::Regular, NOTE_SIZE, &note(&foot)) <= room);
            }
        }
        assert!(NOTE_BASE + 6 <= PANEL[1] as i32);
    }
}
