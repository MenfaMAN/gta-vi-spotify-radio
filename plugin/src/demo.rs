//! The demo: a library of well-known songs, albums and shows with something of it made out to play, for
//! screenshots and for a look at the panel before an account is set up (`demo = yes` in the settings).
//! It is nobody's own library, Spotify is not asked for anything, and nothing is played.
//!
//! The names, lengths and episodes are real (`assets/demo.tsv`, put together by tools/mkdemolib.py from
//! public catalogues), and each has the address where its catalogue shows its cover: the covers are loaded
//! from there when the demo is looked at, and are not part of the project. One show is made up and says so,
//! the one whose lines the demo puts on the subtitle line; its cover is drawn here.

use image::{Rgba, RgbaImage};

use crate::cues::Cue;
use crate::library::Source;
use crate::soloist::Now;
use crate::webapi::Entry;

/// What a drawn cover's address starts with; a number follows, and the cover is drawn from it.
pub const COVER: &str = "demo:";
/// The demo's liked songs, as something to open and to play.
pub const LIKED: &str = "demo:user:you:collection";
/// Between the addresses of the four covers that make a playlist's.
pub const AND: char = '|';
/// The side of a cover as the catalogue's address names it, and of the smaller one for lists and quarters.
const LARGE: &str = "600x600bb";
const SMALL: &str = "300x300bb";
/// A line each: `playlist`, `album`, `show`, and under them their `song`s and `episode`s, tab-separated.
const LIBRARY: &str = include_str!("../assets/demo.tsv");
/// The show that is made up, and what is said in it.
const MADE_UP: &str = "Ideas at Idle";
const LINES: [&str; 12] = [
    "Welcome back to Ideas at Idle, the show you can think along to at a red light.",
    "Today's question sounds simple: what is a road actually for?",
    "You might say it is for getting somewhere. Fair enough.",
    "But think of the last drive you really remember.",
    "Was it the arriving you remember, or the being on the way?",
    "The old answer is that a road is a means, and the place is the end.",
    "A second answer turns that around: the place is only an excuse for the road.",
    "And there is a third one, which I like best.",
    "A road is a promise that somebody else has been this way before you.",
    "Every lane, every sign, every worn patch is a small message from a stranger.",
    "So when you drive at night with the radio on, you are in very good company.",
    "Let's take those three answers one at a time.",
];
/// A line of the made-up show begins every so many milliseconds, after the first wait, and stays this long.
const LINE_EVERY: u64 = 5000;
const LINE_FIRST: u64 = 2000;
const LINE_STAYS: u64 = 4000;
/// What is made out to play when the game starts.
const FIRST: &str = "Let It Happen";
/// How much of an episode the demo's listener has heard, row after row.
const HEARD: [f64; 7] = [0.0, 1.0, 0.45, 0.0, 1.0, 0.0, 0.8];

/// Every list of the demo's library.
pub fn lists() -> Vec<(Source, Vec<Entry>)> {
    let drawn = |name: &str| format!("{COVER}{}", seed(name));
    // The cover the catalogue shows, large and small; without one, a drawn cover for the name.
    let cover = |address: &[&str], name: &str| match address.first().filter(|address| address.starts_with("https://")) {
        Some(address) => (address.to_string(), address.replace(LARGE, SMALL)),
        None => (drawn(name), drawn(name)),
    };
    let (mut playlists, mut albums, mut shows) = (Vec::new(), Vec::new(), Vec::new());
    let mut lists: Vec<(Source, Vec<Entry>)> = Vec::new();
    // The cover the songs that follow share, when they are an album's.
    let mut shared = None;
    for line in LIBRARY.lines() {
        let fields: Vec<&str> = line.split('\t').collect();
        match fields[..] {
            ["playlist", name] => {
                let uri = format!("demo:playlist:{}", playlists.len());
                playlists.push(Entry { title: name.into(), by: "you".into(), uri: uri.clone(), image: drawn(name), thumb: drawn(name), ..Entry::default() });
                lists.push((Source::Tracks(uri), Vec::new()));
                shared = None;
            }
            ["album", name, artist, ref address @ ..] => {
                let uri = format!("demo:album:{}", albums.len());
                let (image, thumb) = cover(address, name);
                albums.push(Entry { title: name.into(), by: artist.into(), uri: uri.clone(), image: image.clone(), thumb: thumb.clone(), ..Entry::default() });
                lists.push((Source::Tracks(uri), Vec::new()));
                shared = Some((image, thumb));
            }
            ["show", name, by, ref address @ ..] => {
                let uri = format!("demo:show:{}", shows.len());
                let (image, thumb) = cover(address, name);
                shows.push(Entry { title: name.into(), by: by.into(), uri: uri.clone(), image: image.clone(), thumb: thumb.clone(), ..Entry::default() });
                lists.push((Source::Episodes(uri), Vec::new()));
                shared = Some((image, thumb));
            }
            ["song", title, artist, seconds, ref address @ ..] => {
                let Some((Source::Tracks(of), rows)) = lists.last_mut() else {
                    continue;
                };
                // An album's songs have the album's cover; a playlist's have their own, or one drawn for
                // their artist.
                let (image, thumb) = shared.clone().unwrap_or_else(|| cover(address, artist));
                let uri = format!("{of}:{}", rows.len());
                rows.push(Entry { title: title.into(), by: artist.into(), uri, thumb, image, seconds: seconds.parse().unwrap_or(0.0), ..Entry::default() });
            }
            ["episode", title, date, seconds] => {
                let Some((Source::Episodes(of), rows)) = lists.last_mut() else {
                    continue;
                };
                let (image, thumb) = shared.clone().unwrap_or_default();
                let heard = HEARD[(rows.len() + of.len()) % HEARD.len()];
                let uri = format!("{of}:{}", rows.len());
                rows.push(Entry { title: title.into(), by: date.into(), uri, thumb, image, seconds: seconds.parse().unwrap_or(0.0), heard, ..Entry::default() });
            }
            _ => {}
        }
    }
    let inside = |uri: &str| lists.iter().find(|(source, _)| matches!(source, Source::Tracks(of) | Source::Episodes(of) if of == uri)).map(|(_, rows)| rows.as_slice()).unwrap_or_default();
    for card in playlists.iter_mut().chain(&mut albums).chain(&mut shows) {
        card.count = inside(&card.uri).len() as u64;
    }
    // A playlist has the covers of its first four different records in one, as Spotify makes them.
    for card in &mut playlists {
        let mut four: Vec<&str> = Vec::new();
        for song in inside(&card.uri) {
            if four.len() < 4 && song.thumb.starts_with("https://") && !four.contains(&song.thumb.as_str()) {
                four.push(&song.thumb);
            }
        }
        if four.len() == 4 {
            card.image = four.join(&AND.to_string());
            card.thumb = card.image.clone();
        }
    }
    // What the demo's listener played lately: records and playlists by turns.
    let recent: Vec<Entry> = albums.iter().zip(playlists.iter().skip(2)).flat_map(|(album, playlist)| [album.clone(), playlist.clone()]).take(11).collect();
    // The demo's listener liked a song or two of every record.
    let of_records = lists.iter().filter(|(source, _)| matches!(source, Source::Tracks(of) if of.contains(":album:")));
    let liked: Vec<Entry> = of_records.flat_map(|(_, rows)| rows.iter().skip(1).step_by(4).take(2)).enumerate().map(|(number, song)| Entry { uri: format!("{LIKED}:{number}"), ..song.clone() }).collect();
    lists.extend([(Source::Recent, recent), (Source::Playlists, playlists), (Source::Albums, albums), (Source::Shows, shows), (Source::Tracks(LIKED.into()), liked)]);
    lists
}

/// What plays once `uri` was picked: the song or episode itself, or the first one of a playlist, album
/// or show.
pub fn playing(uri: &str) -> Option<Now> {
    let lists = lists();
    let inside = |of: &str| lists.iter().find(|(source, _)| matches!(source, Source::Tracks(known) | Source::Episodes(known) if known == of));
    // The list it is in, and the row: a card's own list and its first row, or the list of the row.
    let (source, entry) = match inside(uri) {
        Some((source, rows)) => (source, rows.first()?),
        None => lists.iter().find_map(|(source, rows)| rows.iter().find(|row| row.uri == uri && matches!(source, Source::Tracks(_) | Source::Episodes(_))).map(|row| (source, row)))?,
    };
    // An episode is by its show; the list says when it came out instead.
    let show = match source {
        Source::Episodes(of) => lists.iter().flat_map(|(_, rows)| rows).find(|card| card.uri == *of).map(|card| card.title.clone()),
        _ => None,
    };
    Some(Now { uri: entry.uri.clone(), title: entry.title.clone(), episode: show.is_some(), by: show.unwrap_or_else(|| entry.by.clone()), length: entry.seconds, cover: entry.image.clone(), volume: 100, ready: true, heard: true, ..Now::default() })
}

/// What plays when the game starts.
pub fn first() -> Now {
    let lists = lists();
    let songs = || lists.iter().filter(|(source, _)| matches!(source, Source::Tracks(_))).flat_map(|(_, rows)| rows);
    let uri = songs().find(|row| row.title == FIRST).or_else(|| songs().next()).map(|row| row.uri.clone()).unwrap_or_default();
    Now { seconds: 47.0, ..playing(&uri).unwrap_or_default() }
}

/// The subtitle lines of what plays: the made-up show has some, nothing else has.
pub fn cues(now: &Now) -> Vec<Cue> {
    if !now.episode || now.by != MADE_UP {
        return Vec::new();
    }
    let count = ((now.length * 1000.0) as u64).saturating_sub(LINE_FIRST) / LINE_EVERY;
    (0..count).map(|at| Cue { start: LINE_FIRST + at * LINE_EVERY, end: LINE_FIRST + at * LINE_EVERY + LINE_STAYS, text: LINES[at as usize % LINES.len()].to_string() }).collect()
}

/// A number for a name, the same every time: the cover drawn for it.
fn seed(name: &str) -> u32 {
    name.bytes().fold(0x811C_9DC5_u32, |hash, byte| (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193))
}

/// The drawn cover numbered `seed`, as a square of `size` pixels: two colours running into each other
/// with a plain shape on them.
pub fn art(seed: u32, size: u32) -> RgbaImage {
    let hue = (seed.wrapping_mul(47) % 360) as f32;
    let from = colour(hue, 0.62, 0.88);
    let to = colour(hue + 35.0 + (seed % 3) as f32 * 55.0, 0.78, 0.32);
    let ink = colour(hue + 180.0, 0.18, 0.98);
    let side = size as f32;
    let shape = |u: f32, v: f32| {
        let from_middle = (u - 0.5).hypot(v - 0.5);
        // Which shape: mixed up, so that neighbours differ.
        match (seed.wrapping_mul(2_654_435_761) >> 11) % 5 {
            0 => (u - 0.5).hypot(v - 0.44) < 0.25 && !(v > 0.44 && (v * 26.0) as u32 % 2 == 0),
            1 => from_middle < 0.4 && (from_middle * 12.0) as u32 % 2 == 1,
            2 => (0.16..0.84).contains(&u) && (0.16..0.84).contains(&v) && ((u - v + 1.0) * 6.0) as u32 % 2 == 0,
            3 => u.hypot(1.0 - v) < 0.62 || (u - 0.74).hypot(v - 0.27) < 0.11,
            _ => (v - 0.5 - 0.13 * (u * 9.0).sin()).abs() < 0.05 || (v - 0.72 - 0.09 * (u * 7.0 + 1.0).sin()).abs() < 0.03 || (v - 0.3 - 0.07 * (u * 11.0 + 2.0).sin()).abs() < 0.025,
        }
    };
    RgbaImage::from_fn(size, size, |x, y| {
        // Four looks at each pixel smooth the shape's edge.
        let inked = [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)].iter().filter(|(dx, dy)| shape((x as f32 + dx) / side, (y as f32 + dy) / side)).count() as f32 / 4.0;
        let along = (x as f32 + y as f32) / (2.0 * side);
        let mix = |channel: usize| {
            let ground = from[channel] + (to[channel] - from[channel]) * along;
            ((ground + (ink[channel] - ground) * inked * 0.88) * 255.0) as u8
        };
        Rgba([mix(0), mix(1), mix(2), 255])
    })
}

/// Red, green and blue (0 to 1) of a hue in degrees, a saturation and a brightness.
fn colour(hue: f32, saturation: f32, value: f32) -> [f32; 3] {
    let sector = hue.rem_euclid(360.0) / 60.0;
    let chroma = value * saturation;
    let second = chroma * (1.0 - (sector % 2.0 - 1.0).abs());
    let [r, g, b] = match sector as u32 {
        0 => [chroma, second, 0.0],
        1 => [second, chroma, 0.0],
        2 => [0.0, chroma, second],
        3 => [0.0, second, chroma],
        4 => [second, 0.0, chroma],
        _ => [chroma, 0.0, second],
    };
    [r + value - chroma, g + value - chroma, b + value - chroma]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(wanted: &Source) -> Vec<Entry> {
        lists().into_iter().find(|(source, _)| source == wanted).map(|(_, rows)| rows).unwrap_or_default()
    }

    #[test]
    fn every_playlist_album_and_show_of_the_demo_has_what_is_in_it() {
        for card in rows(&Source::Playlists).iter().chain(&rows(&Source::Albums)) {
            let songs = rows(&Source::Tracks(card.uri.clone()));
            assert!(songs.len() >= 8 && songs.len() as u64 == card.count, "{}", card.title);
            assert!(songs.iter().all(|song| song.seconds > 30.0 && !song.by.is_empty() && !song.image.is_empty() && !song.thumb.is_empty()), "{}", card.title);
            assert!(!card.image.is_empty() && card.image.split(AND).all(|address| address.starts_with("https://") || address.starts_with(COVER)), "{}", card.title);
        }
        for show in rows(&Source::Shows) {
            let episodes = rows(&Source::Episodes(show.uri.clone()));
            assert!(episodes.len() >= 6 && episodes.iter().all(|episode| episode.seconds >= 600.0 && episode.by.len() == 10), "{}", show.title);
        }
        // A screenful of each kind, and nothing twice.
        assert!(rows(&Source::Playlists).len() >= 8 && rows(&Source::Albums).len() >= 6 && rows(&Source::Shows).len() >= 6);
        // What was played lately is of the library, and says it again; nothing else is there twice.
        let recent = rows(&Source::Recent);
        assert!(recent.len() == 11 && recent.iter().all(|card| rows(&Source::Playlists).contains(card) || rows(&Source::Albums).contains(card)));
        let mut uris: Vec<String> = lists().iter().filter(|(source, _)| *source != Source::Recent).flat_map(|(_, rows)| rows.iter().map(|row| row.uri.clone())).collect();
        let all = uris.len();
        uris.sort();
        uris.dedup();
        assert_eq!(uris.len(), all);
    }

    #[test]
    fn what_was_picked_is_what_plays() {
        let playlist = &rows(&Source::Playlists)[2];
        let songs = rows(&Source::Tracks(playlist.uri.clone()));
        let song = playing(&songs[4].uri).unwrap();
        assert!(!song.episode && song.title == songs[4].title && song.by == songs[4].by && song.length > 0.0 && song.cover == songs[4].image);
        // A playlist starts with its first song, a show with its newest episode, which is by the show.
        assert_eq!(playing(&playlist.uri).unwrap().uri, songs[0].uri);
        let show = &rows(&Source::Shows)[1];
        let episode = playing(&show.uri).unwrap();
        assert!(episode.episode && episode.by == show.title && episode.title == rows(&Source::Episodes(show.uri.clone()))[0].title);
        assert!(playing("demo:nothing").is_none() && playing("demo:playlist:999").is_none());
        assert_eq!(first().title, FIRST);
        assert_eq!(colour(0.0, 1.0, 1.0), [1.0, 0.0, 0.0]);
        assert_eq!(art(7, 8).dimensions(), (8, 8));
    }

    #[test]
    fn only_the_made_up_show_has_lines_and_they_follow_each_other() {
        let shows = rows(&Source::Shows);
        let made_up = shows.iter().find(|show| show.title == MADE_UP).expect("the made-up show is in the library");
        let lines = cues(&playing(&made_up.uri).unwrap());
        assert!(lines.len() > 100 && lines.windows(2).all(|pair| pair[0].end <= pair[1].start));
        assert_eq!((lines[0].start, lines[0].text.as_str()), (LINE_FIRST, LINES[0]));
        for show in shows.iter().filter(|show| show.title != MADE_UP) {
            assert!(cues(&playing(&show.uri).unwrap()).is_empty(), "{}", show.title);
        }
        assert!(cues(&first()).is_empty());
    }
}
