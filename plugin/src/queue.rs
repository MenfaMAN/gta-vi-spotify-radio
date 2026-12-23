//! What plays next: the queue as Spotify's Web API tells it, shown as a strip of covers under what is
//! playing, and the song the listener is on in a playlist, album or show, which a long press adds to it.
//! Asked of Spotify by `remote`, on a thread of its own; this needs the library's login.

use serde_json::Value;

use crate::browse::Browser;
use crate::covers::Covers;
use crate::cues;
use crate::library::Library;
use crate::paint::{Canvas, Color, Face, Fonts, WHITE};
use crate::remote::{Needs, View};
use crate::screen::{HINTS_TOP, Hints, NOW, PANEL};
use crate::webapi::Entry;

/// The covers of the strip, and where it is in the panel: under the block of what is playing.
pub const STRIP: usize = 6;
const STRIP_COVER: u32 = 48;
const STRIP_LEFT: i32 = NOW[0] + 16;
const STRIP_WIDE: i32 = NOW[2] - 32;
const LABEL_BASE: i32 = NOW[1] + NOW[3] + 19;
const STRIP_TOP: i32 = LABEL_BASE + 9;
const GREY: Color = [179, 179, 179, 255];
const NO_COVER: Color = [40, 40, 40, 255];
/// Where the long press is offered at the panel's foot: after the pad's other buttons, and left of where
/// the game lays its own card of the car over the panel's corner (from about 1280 on).
const HINT_LEFT: f32 = 1030.0;
const HINT_MOST: f32 = 1270.0;

/// What comes next, from the answer of `GET /me/player/queue`: songs and episodes, the next one first.
pub fn of_answer(answer: &Value) -> Vec<Entry> {
    answer["queue"].as_array().map(|items| items.iter().filter_map(item).collect()).unwrap_or_default()
}

fn item(item: &Value) -> Option<Entry> {
    let episode = item["type"].as_str() == Some("episode");
    let by = if episode { item["show"]["name"].as_str().unwrap_or_default().to_string() } else { item["artists"].as_array().map(|artists| artists.iter().filter_map(|artist| artist["name"].as_str()).collect::<Vec<_>>().join(", ")).unwrap_or_default() };
    let pictures = if item["album"]["images"].is_array() { &item["album"]["images"] } else { &item["images"] };
    let all: Vec<(u64, &str)> = pictures.as_array().map(|pictures| pictures.iter().filter_map(|picture| Some((picture["width"].as_u64().unwrap_or(300), picture["url"].as_str()?))).collect()).unwrap_or_default();
    let url = |pick: Option<&(u64, &str)>| pick.map(|(_, url)| (*url).to_string()).unwrap_or_default();
    Some(Entry {
        title: item["name"].as_str()?.to_string(),
        by,
        uri: item["uri"].as_str()?.to_string(),
        image: url(all.iter().min_by_key(|(width, _)| width.abs_diff(300))),
        thumb: url(all.iter().min_by_key(|(width, _)| *width)),
        seconds: item["duration_ms"].as_f64().unwrap_or(0.0) / 1000.0,
        ..Entry::default()
    })
}

/// Spotify queues songs and episodes, nothing that holds several.
pub fn takes(uri: &str) -> bool {
    uri.starts_with("spotify:track:") || uri.starts_with("spotify:episode:")
}

/// The song or episode the listener is on, in what they have opened; None when they are anywhere else.
pub fn song_on(browser: &Browser, library: &Library) -> Option<Entry> {
    let detail = browser.detail.as_ref()?;
    if browser.on_now || browser.chip.is_some() || browser.device.is_some() || detail.button.is_some() {
        return None;
    }
    library.get(&detail.source).rows.get(detail.at).cloned()
}

/// Where the cover numbered `slot` of the strip is in the panel.
pub fn cover_rect(slot: usize) -> [f32; 4] {
    let step = (STRIP_WIDE - STRIP_COVER as i32) as f32 / (STRIP - 1) as f32;
    [STRIP_LEFT as f32 + (slot as f32 * step).round(), STRIP_TOP as f32, STRIP_COVER as f32, STRIP_COVER as f32]
}

/// "Next up" under what is playing: the name of what comes next, and the covers of the next few. Without
/// the library's login it says what is missing.
pub fn paint_strip(canvas: &mut Canvas, fonts: &Fonts, covers: &Covers, view: &View) {
    let (left, room) = (STRIP_LEFT as f32, STRIP_WIDE as f32);
    let after = canvas.text(fonts, Face::Bold, 14.0, left, LABEL_BASE as f32, WHITE, "Next up") + 10.0;
    let lines = match view.needs {
        Needs::Login => Some(["The queue needs your library:", "connect it in Settings"]),
        Needs::Again => Some(["The queue needs a newer login:", "log in once more in Settings"]),
        Needs::Nothing => None,
    };
    if let Some(lines) = lines {
        for (at, line) in lines.iter().enumerate() {
            canvas.text_in(fonts, Face::Regular, 14.0, left, (STRIP_TOP + 18 + at as i32 * 20) as f32, room, GREY, line);
        }
        return;
    }
    let said = match view.queue.first() {
        Some(next) if next.by.is_empty() => next.title.clone(),
        Some(next) => format!("{}  \u{2022}  {}", next.title, next.by),
        None if !view.queue_known => "...".to_string(),
        None => "Nothing queued".to_string(),
    };
    canvas.text_in(fonts, Face::Regular, 14.0, after, LABEL_BASE as f32, room - (after - left), GREY, &cues::clean(&said));
    for (slot, entry) in view.queue.iter().take(STRIP).enumerate() {
        let [x, y, ..] = cover_rect(slot).map(|value| value as i32);
        let small = if entry.thumb.is_empty() { &entry.image } else { &entry.thumb };
        match covers.get(small, STRIP_COVER) {
            Some(image) => canvas.image(&image, x, y, 4.0),
            None => canvas.round([x, y, STRIP_COVER as i32, STRIP_COVER as i32], 4.0, NO_COVER),
        }
    }
}

/// At the panel's foot, after the other buttons, while the listener is on a song: what a long press does.
pub fn paint_hint(canvas: &mut Canvas, fonts: &Fonts, hints: &Hints, on_song: bool) {
    // The long press is the pad's; while something is being said the foot is taken.
    if !on_song || !hints.said.is_empty() || hints.hold[0].is_empty() {
        return;
    }
    let (top, baseline, does) = ((HINTS_TOP + 28) as f32, (HINTS_TOP + 48) as f32, "Add to queue");
    let wide = fonts.width(Face::Regular, 16.0, "Hold") + 8.0 + 26.0 + 10.0 + fonts.width(Face::Bold, 17.0, does);
    let left = HINT_LEFT.min(HINT_MOST - wide).min(PANEL[0] as f32 - 40.0 - wide);
    let x = canvas.text(fonts, Face::Regular, 16.0, left, baseline, GREY, "Hold") + 8.0;
    canvas.circle(x + 13.0, top + 13.0, 13.0, [47, 127, 222, 255]);
    canvas.text_mid(fonts, Face::Bold, 17.0, x + 13.0, top + 19.0, [0, 0, 0, 255], &hints.hold[0]);
    canvas.text(fonts, Face::Bold, 17.0, x + 36.0, baseline, WHITE, does);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::browse::Key;
    use crate::library::Source;
    use serde_json::json;

    #[test]
    fn the_queue_is_read_as_songs_and_episodes_the_next_first() {
        let answer = json!({"currently_playing": {"name": "Now", "uri": "spotify:track:0"}, "queue": [
            {"name": "Song", "uri": "spotify:track:1", "type": "track", "duration_ms": 187000, "artists": [{"name": "A"}, {"name": "B"}],
             "album": {"images": [{"url": "big", "width": 640}, {"url": "mid", "width": 300}, {"url": "small", "width": 64}]}},
            {"name": "Talk", "uri": "spotify:episode:2", "type": "episode", "show": {"name": "A show"}, "images": [{"url": "one", "width": 300}]},
            {"uri": "spotify:track:3"},
        ]});
        let queue = of_answer(&answer);
        assert_eq!(queue.len(), 2);
        assert_eq!(queue[0], Entry { title: "Song".into(), by: "A, B".into(), uri: "spotify:track:1".into(), image: "mid".into(), thumb: "small".into(), seconds: 187.0, ..Entry::default() });
        assert_eq!((queue[1].by.as_str(), queue[1].image.as_str(), queue[1].thumb.as_str()), ("A show", "one", "one"));
        assert!(of_answer(&Value::Null).is_empty() && of_answer(&json!({"queue": []})).is_empty());
        assert!(takes("spotify:track:1") && takes("spotify:episode:2") && !takes("spotify:album:3") && !takes("spotify:playlist:4") && !takes("demo:track:5"));
    }

    #[test]
    fn only_a_song_the_listener_is_on_can_be_queued() {
        let songs = Source::Tracks("spotify:playlist:0".into());
        let entry = |kind: &str, number: usize| Entry { title: format!("{kind} {number}"), uri: format!("spotify:{kind}:{number}"), ..Entry::default() };
        let library = Library::with(&[(Source::Playlists, vec![entry("playlist", 0)]), (songs, (0..4).map(|number| entry("track", number)).collect())]);
        let mut browser = Browser::on(crate::browse::PLAYLISTS, 0);
        assert_eq!(song_on(&browser, &library), None);
        browser.press(Key::Next, &library);
        // On a cover, then on the opened playlist's buttons: nothing to queue.
        assert_eq!(song_on(&browser, &library), None);
        browser.press(Key::Take, &library);
        assert_eq!(song_on(&browser, &library), None);
        for _ in 0..3 {
            browser.press(Key::Next, &library);
        }
        assert_eq!(song_on(&browser, &library).map(|song| song.uri), Some("spotify:track:1".to_string()));
        // The menu opened again: on what is playing, not on the song.
        browser.rest(&library);
        assert_eq!(song_on(&browser, &library), None);
    }

    #[test]
    fn the_strip_fits_under_what_is_playing_and_over_the_foot() {
        let (first, last) = (cover_rect(0), cover_rect(STRIP - 1));
        assert_eq!((first[0], last[0] + last[2]), (STRIP_LEFT as f32, (STRIP_LEFT + STRIP_WIDE) as f32));
        assert!(cover_rect(1)[0] >= first[0] + first[2] + 4.0);
        assert!(LABEL_BASE - 14 >= NOW[1] + NOW[3] && first[1] + first[3] + 6.0 <= HINTS_TOP as f32);
    }
}
