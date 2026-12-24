//! The words of a song, in time with it, for the game's subtitle line.
//!
//! Spotify shows lyrics in its own apps but does not hand them to others: there is nothing for them in its
//! Web API. So they are asked of LRCLIB (lrclib.net), a free and open collection of timed lyrics kept by
//! its community, by the song's title, its first artist and its length. Nothing else is sent, and nothing
//! at all when the listener has songs' words switched off. What comes back is kept in a folder, so a song
//! is asked for once.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use serde_json::Value;

use crate::cues::{self, Cue};

const SERVICE: &str = "https://lrclib.net/api";
const AGENT: &str = concat!("AuxVI/", env!("CARGO_PKG_VERSION"), " (a car radio mod; lyrics on the subtitle line)");
const TIMEOUT: Duration = Duration::from_secs(10);
/// A song of which LRCLIB had nothing is asked for again after this long.
const ASK_AGAIN: Duration = Duration::from_secs(14 * 24 * 3600);
/// A line stays up until the next one, but no longer than this: a long stretch without singing is bare.
const LINE_MOST: u64 = 12_000;
/// A song found by searching counts as the same when its length is within this many seconds.
const SAME_LENGTH: f64 = 3.0;
/// Fewer lines than this for a song look like a stub someone began: a fuller one is searched for.
const FEW: usize = 8;

#[derive(Clone)]
enum Kept {
    Asking,
    /// The lines; none when there are none to be had.
    Here(Arc<Vec<Cue>>),
}

pub struct Lyrics {
    folder: PathBuf,
    kept: Arc<Mutex<HashMap<String, Kept>>>,
    log: fn(&str),
}

impl Lyrics {
    /// `folder` is where the words that were fetched are kept.
    pub fn new(folder: PathBuf, log: fn(&str)) -> Lyrics {
        let _ = std::fs::create_dir_all(&folder);
        Lyrics { folder, kept: Arc::default(), log }
    }

    /// The lines of the song `uri`, once they are known (none: it has none). Until then `None`; the first
    /// asking sets a thread to find them, from the folder or from LRCLIB.
    pub fn of(&self, uri: &str, title: &str, by: &str, length: f64) -> Option<Arc<Vec<Cue>>> {
        let mut kept = self.kept.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        match kept.get(uri) {
            Some(Kept::Here(lines)) => return Some(lines.clone()),
            Some(Kept::Asking) => return None,
            None => {}
        }
        let Some(name) = file_name(uri) else {
            kept.insert(uri.to_string(), Kept::Here(Arc::default()));
            return Some(Arc::default());
        };
        kept.insert(uri.to_string(), Kept::Asking);
        drop(kept);
        let (all, folder, log) = (self.kept.clone(), self.folder.clone(), self.log);
        let (uri, title, by) = (uri.to_string(), title.to_string(), by.to_string());
        std::thread::spawn(move || {
            let file = folder.join(format!("{name}.lrc"));
            let none = folder.join(format!("{name}.none"));
            let text = match std::fs::read_to_string(&file) {
                Ok(text) => text,
                Err(_) if asked_lately(&none) => String::new(),
                Err(_) => {
                    let found = fetch(&title, &by, length);
                    let _ = match &found {
                        Ok(text) if !text.is_empty() => std::fs::write(&file, text),
                        // Nothing there: not asked again for a while. A failed asking leaves no mark.
                        Ok(_) => std::fs::write(&none, ""),
                        Err(_) => Ok(()),
                    };
                    match found {
                        Ok(text) => {
                            log(&format!("Spotify: lyrics: {} for {title}", if text.is_empty() { "LRCLIB has none".to_string() } else { format!("{} lines from LRCLIB", parse(&text, length).len()) }));
                            text
                        }
                        Err(why) => {
                            log(&format!("Spotify: lyrics: LRCLIB did not answer for {title}: {why}"));
                            String::new()
                        }
                    }
                }
            };
            let lines = Arc::new(parse(&text, length));
            all.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).insert(uri, Kept::Here(lines));
        });
        None
    }
}

/// "spotify:track:4uLU6hMCjMI75M1A2tKUQC" is kept as "4uLU6hMCjMI75M1A2tKUQC"; what is no song has no words.
/// What plays in the Spotify app on the PC is known by its names alone ("app:title / artist / album"):
/// it is kept under a number made of them.
fn file_name(uri: &str) -> Option<String> {
    if let Some(names) = uri.strip_prefix("app:").or_else(|| uri.strip_prefix("demo:")) {
        let number = names.bytes().fold(0xcbf2_9ce4_8422_2325u64, |sum, byte| (sum ^ byte as u64).wrapping_mul(0x0000_0100_0000_01b3));
        return (!names.trim().is_empty()).then(|| format!("app-{number:016x}"));
    }
    let id = uri.strip_prefix("spotify:track:")?;
    (!id.is_empty() && id.chars().all(|letter| letter.is_ascii_alphanumeric())).then(|| id.to_string())
}

fn asked_lately(none: &std::path::Path) -> bool {
    let written = std::fs::metadata(none).and_then(|file| file.modified()).ok();
    written.is_some_and(|written| SystemTime::now().duration_since(written).unwrap_or_default() < ASK_AGAIN)
}

/// The timed words of a song from LRCLIB, as it gives them ("[01:02.50] a line" a row); empty when it has
/// none in time. Asked by the exact names first, then by the title without its "Remastered" and "feat."
/// parts, then by a search among which the one of the same length is taken.
fn fetch(title: &str, by: &str, length: f64) -> Result<String, String> {
    // Windows' own list of whom to trust: the list built into the library does not know LRCLIB's certificate.
    let tls = ureq::tls::TlsConfig::builder().provider(ureq::tls::TlsProvider::NativeTls).root_certs(ureq::tls::RootCerts::PlatformVerifier).build();
    let agent: ureq::Agent = ureq::Agent::config_builder().timeout_global(Some(TIMEOUT)).tls_config(tls).http_status_as_error(false).build().into();
    let ask = |address: String| -> Result<Option<Value>, String> {
        let mut response = agent.get(&address).header("User-Agent", AGENT).call().map_err(|error| error.to_string())?;
        match response.status().as_u16() {
            200 => {
                let text = response.body_mut().read_to_string().map_err(|error| error.to_string())?;
                serde_json::from_str(&text).map(Some).map_err(|error| error.to_string())
            }
            404 => Ok(None),
            other => Err(format!("http status {other}")),
        }
    };
    let artist = first_artist(by);
    let plain = plain_title(title);
    let mut titles = vec![title];
    if plain != title {
        titles.push(&plain);
    }
    let mut best = String::new();
    for title in titles {
        let address = format!("{SERVICE}/get?track_name={}&artist_name={}&duration={}", percent(title), percent(artist), length.round() as u64);
        best = fuller(best, ask(address)?.as_ref().and_then(timed).unwrap_or_default(), length);
        if parse(&best, length).len() >= FEW {
            return Ok(best);
        }
    }
    let found = ask(format!("{SERVICE}/search?track_name={}&artist_name={}", percent(&plain), percent(artist)))?;
    let among = found.as_ref().and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
    for text in among.iter().filter(|song| (song["duration"].as_f64().unwrap_or(0.0) - length).abs() <= SAME_LENGTH).filter_map(timed) {
        best = fuller(best, text, length);
    }
    Ok(best)
}

/// Of two sets of lyrics for a song, the one with more lines.
fn fuller(one: String, other: String, length: f64) -> String {
    if parse(&other, length).len() > parse(&one, length).len() { other } else { one }
}

fn timed(song: &Value) -> Option<String> {
    song["syncedLyrics"].as_str().filter(|text| !text.trim().is_empty()).map(str::to_string)
}

/// "Tame Impala, Someone Else" is asked for as "Tame Impala".
fn first_artist(by: &str) -> &str {
    by.split(", ").next().unwrap_or(by).trim()
}

/// "Song - Remastered 2011" and "Song (feat. Someone)" are "Song" where lyrics are kept.
fn plain_title(title: &str) -> String {
    let mut plain = title.to_string();
    if let Some((before, after)) = plain.split_once(" - ") {
        let after = after.to_ascii_lowercase();
        if ["remaster", "version", "edit", "mono", "stereo", "live", "single", "bonus", "deluxe", "mix"].iter().any(|word| after.contains(word)) {
            plain = before.to_string();
        }
    }
    for open in [" (feat.", " (with ", " [feat.", " (ft."] {
        if let Some(at) = plain.to_ascii_lowercase().find(open) {
            plain.truncate(at);
        }
    }
    plain.trim().to_string()
}

fn percent(text: &str) -> String {
    let mut out = String::with_capacity(text.len() * 3);
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// The lines of timed lyrics ("[mm:ss.xx] words", a line may carry several times): each from its time
/// until the next line's, a row without words ending the one before it. `length` is the song's, in seconds.
pub fn parse(text: &str, length: f64) -> Vec<Cue> {
    let mut rows: Vec<(u64, String)> = Vec::new();
    for line in text.lines() {
        let mut rest = line.trim();
        let mut times = Vec::new();
        while let Some((time, after)) = rest.strip_prefix('[').and_then(|inner| inner.split_once(']')) {
            match stamp(time) {
                Some(ms) => times.push(ms),
                // "[ar: someone]" and the like say things about the song, not words of it.
                None => break,
            }
            rest = after.trim_start();
        }
        // A row of notes alone ("♪") stands for music without words.
        let words = Some(cues::clean(rest)).filter(|words| words.chars().any(char::is_alphanumeric)).unwrap_or_default();
        rows.extend(times.into_iter().map(|ms| (ms, words.clone())));
    }
    rows.sort_by_key(|row| row.0);
    let end_of_song = if length > 0.0 { (length * 1000.0) as u64 } else { u64::MAX };
    let mut lines = Vec::new();
    for (at, (start, words)) in rows.iter().enumerate() {
        if words.is_empty() {
            continue;
        }
        let next = rows.get(at + 1).map_or(end_of_song, |row| row.0);
        let end = next.min(start + LINE_MOST);
        if end > *start {
            lines.push(Cue { start: *start, end, text: words.clone() });
        }
    }
    lines
}

/// "01:02.50" or "1:02" in milliseconds.
fn stamp(text: &str) -> Option<u64> {
    let (minutes, seconds) = text.split_once(':')?;
    let minutes: u64 = minutes.trim().parse().ok()?;
    let seconds: f64 = seconds.trim().parse().ok()?;
    (seconds >= 0.0 && seconds < 60.0).then(|| minutes * 60_000 + (seconds * 1000.0).round() as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timed_lyrics_become_lines_that_last_until_the_next() {
        let text = "[ar: Someone]\n[00:10.00] First line\n[00:12.50]Second \u{201c}line\u{201d}\n[00:15.00]\n[01:00.00][02:00.00] Again\nno time here\n";
        let lines = parse(text, 130.0);
        assert_eq!(lines.len(), 4);
        assert_eq!(lines[0], Cue { start: 10_000, end: 12_500, text: "First line".into() });
        // A row without words ends the line before it and shows nothing itself.
        assert_eq!(lines[1], Cue { start: 12_500, end: 15_000, text: "Second \"line\"".into() });
        // A line with two times is sung twice; a long wait does not keep a line up, nor does the song's end.
        assert_eq!((lines[2].start, lines[2].end), (60_000, 72_000));
        assert_eq!((lines[3].start, lines[3].end, lines[3].text.as_str()), (120_000, 130_000, "Again"));
        assert!(parse("", 100.0).is_empty() && parse("[00:01.00]", 100.0).is_empty());
        assert_eq!(parse("[00:01.00] one\n[00:03.00] \u{266a}\n[00:09.00] two", 20.0).iter().map(|line| (line.end, line.text.as_str())).collect::<Vec<_>>(), [(3000, "one"), (20_000, "two")]);
        assert_eq!(fuller("[00:01.00] a".into(), "[00:01.00] a\n[00:02.00] b".into(), 10.0).lines().count(), 2);
        assert_eq!(fuller("[00:01.00] a".into(), String::new(), 10.0), "[00:01.00] a");
        assert_eq!(cues::at(&lines, 11_000), Some(0));
        assert_eq!(cues::at(&lines, 16_000), None);
    }

    #[test]
    fn a_song_is_asked_for_by_plain_names() {
        assert_eq!(plain_title("Let It Happen"), "Let It Happen");
        assert_eq!(plain_title("Heroes - 2017 Remaster"), "Heroes");
        assert_eq!(plain_title("One More Time (feat. Someone) - Radio Edit"), "One More Time");
        // A dash that belongs to the title stays.
        assert_eq!(plain_title("Song - Part Two"), "Song - Part Two");
        assert_eq!(first_artist("Tame Impala, Someone Else"), "Tame Impala");
        assert_eq!(percent("AC/DC & you"), "AC%2FDC%20%26%20you");
        assert_eq!(stamp("01:02.50"), Some(62_500));
        assert_eq!((stamp("1:02"), stamp("ar: x"), stamp("00:75.00")), (Some(62_000), None, None));
    }

    #[test]
    fn only_songs_have_words_and_they_are_kept_by_their_id() {
        assert_eq!(file_name("spotify:track:4uLU6hMCjMI75M1A2tKUQC").as_deref(), Some("4uLU6hMCjMI75M1A2tKUQC"));
        assert_eq!(file_name("spotify:episode:4uLU6hMCjMI75M1A2tKUQC"), None);
        assert_eq!(file_name("spotify:track:../x"), None);
        // A song of the Spotify app: the same names give the same file, other names another.
        let one = file_name("app:Let It Happen / Tame Impala / Currents");
        assert!(one.as_deref().is_some_and(|name| name.starts_with("app-") && name.len() == 20 && name.chars().all(|letter| letter.is_ascii_alphanumeric() || letter == '-')));
        assert_eq!(one, file_name("app:Let It Happen / Tame Impala / Currents"));
        assert_ne!(one, file_name("app:Elephant / Tame Impala / Lonerism"));
        assert_eq!(file_name("app:"), None);
        let lyrics = Lyrics::new(std::env::temp_dir().join(format!("radio-lyrics-{}", std::process::id())), |_| {});
        // What is no song is answered at once, with nothing, and nobody is asked.
        assert_eq!(lyrics.of("spotify:episode:1", "An episode", "A show", 600.0).map(|lines| lines.len()), Some(0));
        let _ = std::fs::remove_dir_all(&lyrics.folder);
    }
}
