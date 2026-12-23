//! Looking for something on Spotify from the pad: a kind of the panel under the radio menu. The words are
//! put together on a strip of letters the triggers walk (a ring: past its end it begins again), the button
//! that takes adds the letter the listener is on, the button that goes back takes the last one away, and
//! leaves once there is none. A moment after the last letter Spotify is asked, on a thread of its own, and
//! what it finds (songs, albums, playlists, podcasts) stands under the strip; the strip's two arrows lead
//! down into it. Nothing is drawn here: `screen` paints this.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use serde_json::Value;

use crate::browse::Key;
use crate::library::{Library, Source};
use crate::webapi::{self, Api, Entry};

/// The cells of the strip: the letters, an arrow down to what was found, the digits, a space, the letter
/// taken away, and the arrow once more, so that it is never far.
pub const CELLS: usize = 40;
const FIRST_DIGIT: usize = 27;
const SPACE_CELL: usize = 37;
const DELETE_CELL: usize = 38;
/// Letters the words can have.
pub const LONGEST: usize = 30;
/// Fewer letters than this are not asked about.
const SHORTEST: usize = 2;
/// What is found, a column each, and how many of each are shown.
pub const KINDS: [&str; 4] = ["Songs", "Albums", "Playlists", "Podcasts"];
pub const OF_A_KIND: usize = 5;
/// Spotify gives ten of a kind at most to one question.
const ASKED_OF_A_KIND: usize = 10;

/// How long after the last letter Spotify is asked (the settings file's `search_pause`), and whether the
/// demo's library is looked through instead of Spotify.
static PAUSE_MS: AtomicU64 = AtomicU64::new(600);
static DEMO: AtomicBool = AtomicBool::new(false);

pub fn configure(pause_ms: u64, demo: bool) {
    PAUSE_MS.store(pause_ms, Ordering::Relaxed);
    DEMO.store(demo, Ordering::Relaxed);
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Cell {
    Letter(char),
    Space,
    Delete,
    /// Down into what was found.
    Down,
}

pub fn cell(at: usize) -> Cell {
    match at {
        0..=25 => Cell::Letter((b'a' + at as u8) as char),
        FIRST_DIGIT..=36 => Cell::Letter((b'0' + (at - FIRST_DIGIT) as u8) as char),
        SPACE_CELL => Cell::Space,
        DELETE_CELL => Cell::Delete,
        _ => Cell::Down,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum What {
    Song,
    Album,
    Playlist,
    Show,
}

/// One thing that was found.
#[derive(Debug, Clone, PartialEq)]
pub struct Hit {
    pub what: What,
    pub entry: Entry,
    /// A song's album: the song is started inside it, so that the album goes on after it.
    pub inside: Option<String>,
}

/// What was found, a list for each of `KINDS`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Found {
    pub kinds: [Vec<Hit>; 4],
}

impl Found {
    /// Where everything stands, in the order the triggers walk it: across the kinds, the best of each
    /// first. Gives the column and the row of each.
    pub fn places(&self) -> Vec<(usize, usize)> {
        (0..OF_A_KIND).flat_map(|row| (0..KINDS.len()).map(move |column| (column, row))).filter(|(column, row)| *row < self.kinds[*column].len()).collect()
    }

    pub fn len(&self) -> usize {
        self.kinds.iter().map(Vec::len).sum()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The one the triggers come to as number `at`.
    pub fn at(&self, at: usize) -> Option<&Hit> {
        let (column, row) = *self.places().get(at)?;
        self.kinds[column].get(row)
    }
}

/// Where the looking stands.
#[derive(Debug, Clone, PartialEq)]
pub enum State {
    /// Too few letters to ask about.
    Idle,
    /// Asked, or about to be.
    Looking,
    Done,
    Failed(String),
    /// There is no login to ask Spotify with.
    NotConnected,
}

/// What a press did here that is the panel's to carry out.
#[derive(Debug, Clone, PartialEq)]
pub enum Did {
    Nothing,
    /// The button that goes back had nothing to take away: on to the next kind.
    Left,
    Play(Hit),
    Open(Hit),
}

/// A key of the keyboard, for someone who types.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Typed {
    Letter(char),
    Backspace,
    Enter,
}

/// What the key with this code types, if anything.
pub fn typed(code: u32) -> Option<Typed> {
    match code {
        0x08 => Some(Typed::Backspace),
        0x0D => Some(Typed::Enter),
        0x20 => Some(Typed::Letter(' ')),
        0x30..=0x39 => Some(Typed::Letter((b'0' + (code - 0x30) as u8) as char)),
        0x41..=0x5A => Some(Typed::Letter((b'a' + (code - 0x41) as u8) as char)),
        _ => None,
    }
}

#[derive(Default)]
struct Answers {
    /// The words Spotify is being asked about right now.
    asking: Option<String>,
    /// The words the answer in hand is for.
    answered: String,
    found: Arc<Found>,
    failed: Option<String>,
    version: u32,
}

#[derive(Default)]
pub struct Search {
    /// The words so far, in small letters.
    pub text: String,
    /// The cell of the strip the listener is on.
    pub cell: usize,
    /// Down in what was found, and on which one of it.
    pub in_results: bool,
    pub at: usize,
    edited_at: Option<Instant>,
    answers: Arc<Mutex<Answers>>,
}

impl Search {
    /// The kind was come to. True when words of an earlier search stand there: the listener then stays on
    /// what is playing, so that the button that goes back goes on to the next kind and does not start
    /// taking those words apart.
    pub fn arrive(&self) -> bool {
        !self.text.is_empty()
    }

    /// What the button that goes back does here, in a word; None when it leaves for the next kind.
    pub fn back_word(&self) -> Option<&'static str> {
        if self.in_results { Some("Letters") } else { (!self.text.is_empty()).then_some("Delete") }
    }

    /// The words as they are asked about.
    fn words(&self) -> String {
        self.text.split_whitespace().collect::<Vec<_>>().join(" ")
    }

    fn answers(&self) -> MutexGuard<'_, Answers> {
        self.answers.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Goes up with every answer, so that what is shown can follow.
    pub fn version(&self) -> u32 {
        self.answers().version
    }

    fn add(&mut self, letter: char) {
        // No space before the first letter, and no two in a row.
        let idle_space = letter == ' ' && (self.text.is_empty() || self.text.ends_with(' '));
        if self.text.chars().count() < LONGEST && !idle_space {
            self.text.push(letter);
            self.edited();
        }
    }

    fn delete(&mut self) {
        if self.text.pop().is_some() {
            self.edited();
        }
    }

    fn edited(&mut self) {
        self.edited_at = Some(Instant::now());
        self.at = 0;
    }

    /// The next cell along the ring; the arrows are passed over while there is nothing to go down to.
    fn step(&self, forward: bool, found: usize) -> usize {
        let mut at = self.cell % CELLS;
        loop {
            at = if forward { (at + 1) % CELLS } else { (at + CELLS - 1) % CELLS };
            if found > 0 || cell(at) != Cell::Down {
                return at;
            }
        }
    }

    /// One press of the pad.
    pub fn press(&mut self, key: Key, library: &Library) -> Did {
        let (found, _) = self.found(library);
        let count = found.len();
        self.in_results = self.in_results && count > 0;
        if self.in_results {
            let at = self.at.min(count - 1);
            match key {
                Key::Previous if at == 0 => self.in_results = false,
                Key::Previous => self.at = at - 1,
                Key::Next => self.at = (at + 1).min(count - 1),
                Key::Back => self.in_results = false,
                Key::Take => {
                    self.at = at;
                    return match found.at(at) {
                        Some(hit) if hit.what == What::Song => Did::Play(hit.clone()),
                        Some(hit) => Did::Open(hit.clone()),
                        None => Did::Nothing,
                    };
                }
            }
            return Did::Nothing;
        }
        match key {
            Key::Previous => self.cell = self.step(false, count),
            Key::Next => self.cell = self.step(true, count),
            Key::Back if self.text.is_empty() => return Did::Left,
            Key::Back => self.delete(),
            Key::Take => match cell(self.cell) {
                Cell::Letter(letter) => self.add(letter),
                Cell::Space => self.add(' '),
                Cell::Delete => self.delete(),
                Cell::Down if count > 0 => {
                    self.in_results = true;
                    self.at = self.at.min(count - 1);
                }
                Cell::Down => {}
            },
        }
        Did::Nothing
    }

    /// A key of the keyboard while the listener is on the strip. False when it was not for here.
    pub fn key(&mut self, typed: Typed, library: &Library) -> bool {
        if self.in_results {
            return false;
        }
        match typed {
            Typed::Letter(letter) => self.add(letter),
            Typed::Backspace => self.delete(),
            Typed::Enter => {
                let count = self.found(library).0.len();
                self.in_results = count > 0;
                self.at = self.at.min(count.saturating_sub(1));
            }
        }
        true
    }

    /// The words to ask Spotify about now, if it is time: they changed since the last answer, nothing is
    /// being asked, and the listener has paused for `pause`.
    fn wants(&self, now: Instant, pause: Duration) -> Option<String> {
        let words = self.words();
        let answers = self.answers();
        let rested = self.edited_at.is_none_or(|at| now.saturating_duration_since(at) >= pause);
        (words.chars().count() >= SHORTEST && answers.asking.is_none() && answers.answered != words && rested).then_some(words)
    }

    /// What was found for the words as they stand, and where the looking is; asks Spotify when it is time.
    /// What was found before stays in view until the next answer has come.
    pub fn found(&self, library: &Library) -> (Arc<Found>, State) {
        let demo = DEMO.load(Ordering::Relaxed);
        let api = library.api();
        let words = self.words();
        if words.chars().count() < SHORTEST {
            return (Arc::default(), if api.is_none() && !demo { State::NotConnected } else { State::Idle });
        }
        if api.is_none() && !demo && self.answers().answered != words {
            return (Arc::default(), State::NotConnected);
        }
        if let Some(words) = self.wants(Instant::now(), Duration::from_millis(PAUSE_MS.load(Ordering::Relaxed))) {
            self.answers().asking = Some(words.clone());
            let (answers, asked_for) = (self.answers.clone(), words.clone());
            // Never on the game's own thread: Spotify takes its time.
            let asked = std::thread::Builder::new().name("spotify search".into()).spawn(move || {
                let result = match &api {
                    Some(api) => ask(api, &asked_for),
                    None => Ok(in_lists(&crate::demo::lists(), &asked_for)),
                };
                answer(&answers, &asked_for, result);
            });
            if let Err(error) = asked {
                answer(&self.answers, &words, Err(format!("no thread to ask on: {error}")));
            }
        }
        let answers = self.answers();
        let state = match &answers.failed {
            _ if answers.answered != words => State::Looking,
            Some(error) => State::Failed(error.clone()),
            None => State::Done,
        };
        (answers.found.clone(), state)
    }

    /// Gives the answer for `words` without asking anybody: for tests and previews.
    pub fn answer(&self, words: &str, result: Result<Found, String>) {
        answer(&self.answers, words, result);
    }
}

fn answer(answers: &Mutex<Answers>, words: &str, result: Result<Found, String>) {
    let mut answers = answers.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    answers.asking = None;
    answers.answered = words.to_string();
    answers.version += 1;
    match result {
        Ok(found) => (answers.found, answers.failed) = (Arc::new(found), None),
        Err(error) => (answers.found, answers.failed) = (Arc::default(), Some(error)),
    }
}

/// Asks Spotify for `words`.
fn ask(api: &Api, words: &str) -> Result<Found, String> {
    Ok(read(&api.search(words, "track,album,playlist,show", ASKED_OF_A_KIND)?))
}

/// What Spotify's answer to a search holds, the first few of each kind. A playlist that may not be shown
/// comes as nothing in its place and is passed over.
pub fn read(got: &Value) -> Found {
    let items = |name: &str| got[name]["items"].as_array().cloned().unwrap_or_default();
    let first = |hits: Vec<Hit>| hits.into_iter().take(OF_A_KIND).collect::<Vec<_>>();
    let hit = |what, entry: Option<Entry>, inside: Option<&str>| entry.map(|entry| Hit { what, entry, inside: inside.map(str::to_string) });
    let songs = items("tracks").iter().filter_map(|item| hit(What::Song, webapi::track(item), item["album"]["uri"].as_str())).collect();
    let albums = items("albums").iter().filter_map(|item| hit(What::Album, webapi::entry(item, &Value::String(webapi::artists(item))).map(|entry| Entry { count: item["total_tracks"].as_u64().unwrap_or(0), ..entry }), None)).collect();
    let playlists = items("playlists")
        .iter()
        .filter_map(|item| hit(What::Playlist, webapi::entry(item, &item["owner"]["display_name"]).map(|entry| Entry { count: item["items"]["total"].as_u64().or(item["tracks"]["total"].as_u64()).unwrap_or(0), ..entry }), None))
        .collect();
    let shows = items("shows").iter().filter_map(|item| hit(What::Show, webapi::entry(item, &item["publisher"]).map(|entry| Entry { count: item["total_episodes"].as_u64().unwrap_or(0), ..entry }), None)).collect();
    Found { kinds: [first(songs), first(albums), first(playlists), first(shows)] }
}

/// What of `lists` (a library kept here, as the demo's is) has every one of `words` in its name or in who
/// it is by: those whose name begins with the words first.
pub fn in_lists(lists: &[(Source, Vec<Entry>)], words: &str) -> Found {
    let wanted: Vec<String> = words.to_lowercase().split_whitespace().map(str::to_string).collect();
    let fits = |entry: &Entry| {
        let said = format!("{} {}", entry.title, entry.by).to_lowercase();
        !wanted.is_empty() && wanted.iter().all(|word| said.contains(word.as_str()))
    };
    let mut found = Found::default();
    for (source, rows) in lists {
        let (column, what, inside) = match source {
            Source::Tracks(of) => (0, What::Song, Some(of.clone())),
            Source::Albums => (1, What::Album, None),
            Source::Playlists => (2, What::Playlist, None),
            Source::Shows => (3, What::Show, None),
            _ => continue,
        };
        for entry in rows.iter().filter(|entry| fits(entry)) {
            // A song stands in its album and in playlists: it is found once.
            if !found.kinds[column].iter().any(|known: &Hit| known.entry.title == entry.title && known.entry.by == entry.by) {
                found.kinds[column].push(Hit { what, entry: entry.clone(), inside: inside.clone() });
            }
        }
    }
    let begins = |hit: &Hit| !hit.entry.title.to_lowercase().starts_with(&words.to_lowercase());
    for kind in &mut found.kinds {
        kind.sort_by_key(begins);
        kind.truncate(OF_A_KIND);
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn hits(what: What, count: usize) -> Vec<Hit> {
        (0..count).map(|number| Hit { what, entry: Entry { title: format!("{what:?} {number}"), uri: format!("spotify:{what:?}:{number}").to_lowercase(), ..Entry::default() }, inside: (what == What::Song).then(|| format!("spotify:album:of{number}")) }).collect()
    }

    fn found() -> Found {
        Found { kinds: [hits(What::Song, 3), hits(What::Album, 1), Vec::new(), hits(What::Show, 2)] }
    }

    /// A search with `text` typed on the strip, by the pad.
    fn typing(search: &mut Search, library: &Library, text: &str) {
        for letter in text.chars() {
            let wanted = if letter == ' ' { Cell::Space } else { Cell::Letter(letter) };
            let mut presses = 0;
            while cell(search.cell) != wanted {
                search.press(Key::Next, library);
                presses += 1;
                assert!(presses <= CELLS);
            }
            search.press(Key::Take, library);
        }
    }

    #[test]
    fn the_strip_is_a_ring_of_letters_digits_space_and_delete_and_the_buttons_type_on_it() {
        configure(600, true);
        let library = Library::with(&[]);
        let mut search = Search::default();
        let all: String = (0..CELLS).filter_map(|at| if let Cell::Letter(letter) = cell(at) { Some(letter) } else { None }).collect();
        assert_eq!(all, "abcdefghijklmnopqrstuvwxyz0123456789");
        assert_eq!((cell(26), cell(37), cell(38), cell(39)), (Cell::Down, Cell::Space, Cell::Delete, Cell::Down));
        // Back from the first letter the ring goes on at its end; with nothing found the arrows are passed over.
        search.press(Key::Previous, &library);
        assert_eq!(cell(search.cell), Cell::Delete);
        search.press(Key::Next, &library);
        assert_eq!(cell(search.cell), Cell::Letter('a'));
        for _ in 0..26 {
            search.press(Key::Next, &library);
        }
        assert_eq!(cell(search.cell), Cell::Letter('0'));
        search.cell = 0;
        // A space does not lead, nor double; the words end at their longest.
        typing(&mut search, &library, " daft  punk 2");
        assert_eq!(search.text, "daft punk 2");
        assert_eq!(search.back_word(), Some("Delete"));
        assert_eq!(search.press(Key::Back, &library), Did::Nothing);
        assert_eq!(search.text, "daft punk ");
        assert_eq!(search.words(), "daft punk");
        search.cell = DELETE_CELL;
        search.press(Key::Take, &library);
        search.press(Key::Take, &library);
        assert_eq!(search.text, "daft pun");
        for _ in 0..8 {
            assert_eq!(search.press(Key::Back, &library), Did::Nothing);
        }
        // With nothing left to take away the button that goes back leaves for the next kind.
        assert_eq!((search.text.as_str(), search.back_word(), search.arrive()), ("", None, false));
        assert_eq!(search.press(Key::Back, &library), Did::Left);
        search.cell = 0;
        for _ in 0..LONGEST + 5 {
            search.press(Key::Take, &library);
        }
        assert_eq!(search.text.len(), LONGEST);
        assert!(search.arrive());
    }

    #[test]
    fn spotify_is_asked_a_pause_after_the_last_letter_and_once_for_the_same_words() {
        let pause = Duration::from_millis(600);
        let mut search = Search::default();
        let start = Instant::now();
        search.text = "d".into();
        search.edited_at = Some(start);
        // One letter is not asked about, however long ago.
        assert_eq!(search.wants(start + pause * 5, pause), None);
        search.text = "da ".into();
        assert_eq!(search.wants(start + pause / 2, pause), None);
        assert_eq!(search.wants(start + pause, pause), Some("da".into()));
        // While one question is out no other is put; its answer in, the same words are not asked again.
        search.answers().asking = Some("da".into());
        assert_eq!(search.wants(start + pause * 2, pause), None);
        search.answer("da", Ok(found()));
        assert_eq!((search.wants(start + pause * 2, pause), search.version()), (None, 1));
        // Other words are asked about, also after an answer that failed.
        search.text = "daf".into();
        assert_eq!(search.wants(start + pause * 2, pause), Some("daf".into()));
        search.answer("daf", Err("no".into()));
        assert_eq!(search.wants(start + pause * 2, pause), None);
        assert_eq!(search.found(&Library::with(&[])).1, State::Failed("no".into()));
        // An answer that comes for words typed on from: shown until the next, and the next is asked for.
        search.text = "daft".into();
        search.edited_at = Some(start + pause * 2);
        assert_eq!(search.wants(start + pause * 4, pause), Some("daft".into()));
    }

    #[test]
    fn what_was_found_is_walked_across_its_kinds_and_a_song_plays_while_the_rest_opens() {
        configure(600, true);
        let library = Library::with(&[]);
        let mut search = Search { text: "da".into(), ..Search::default() };
        search.answer("da", Ok(found()));
        assert_eq!(search.found(&library), (Arc::new(found()), State::Done));
        assert_eq!(found().places(), [(0, 0), (1, 0), (3, 0), (0, 1), (3, 1), (0, 2)]);
        // The nearest arrow from the first letter is one step back; the other stands after the letters.
        search.press(Key::Previous, &library);
        assert_eq!((search.cell, cell(search.cell)), (CELLS - 1, Cell::Down));
        search.cell = 25;
        search.press(Key::Next, &library);
        assert_eq!(cell(search.cell), Cell::Down);
        search.press(Key::Take, &library);
        assert_eq!((search.in_results, search.at, search.back_word()), (true, 0, Some("Letters")));
        assert_eq!(search.press(Key::Take, &library), Did::Play(found().kinds[0][0].clone()));
        search.press(Key::Next, &library);
        assert_eq!(search.press(Key::Take, &library), Did::Open(found().kinds[1][0].clone()));
        for _ in 0..9 {
            search.press(Key::Next, &library);
        }
        assert_eq!(search.at, 5);
        assert_eq!(search.press(Key::Take, &library), Did::Play(found().kinds[0][2].clone()));
        // Back up to the letters: by the button that goes back, or by walking off the first one.
        assert_eq!(search.press(Key::Back, &library), Did::Nothing);
        assert_eq!((search.in_results, search.text.as_str()), (false, "da"));
        search.press(Key::Take, &library);
        assert_eq!((search.in_results, search.at), (true, 5));
        for _ in 0..6 {
            search.press(Key::Previous, &library);
        }
        assert_eq!((search.in_results, search.at), (false, 0));
        // A letter more: what was found stays in view until the next answer, and the first one leads again.
        search.cell = 0;
        search.press(Key::Take, &library);
        assert_eq!((search.text.as_str(), search.at), ("daa", 0));
        search.answers().asking = Some("daa".into());
        assert_eq!(search.found(&library), (Arc::new(found()), State::Looking));
        // The words taken away again: nothing is shown, and the listener is not left down there.
        search.in_results = true;
        search.text.clear();
        assert_eq!(search.found(&library), (Arc::default(), State::Idle));
        assert_eq!(search.press(Key::Next, &library), Did::Nothing);
        assert!(!search.in_results);
    }

    #[test]
    fn someone_at_a_keyboard_types_straight_in() {
        configure(600, true);
        let library = Library::with(&[]);
        let mut search = Search::default();
        assert_eq!((typed(0x44), typed(0x39), typed(0x20), typed(0x08), typed(0x0D), typed(0x70)), (Some(Typed::Letter('d')), Some(Typed::Letter('9')), Some(Typed::Letter(' ')), Some(Typed::Backspace), Some(Typed::Enter), None));
        for code in [0x44, 0x41, 0x46, 0x54, 0x58, 0x08] {
            assert!(search.key(typed(code).unwrap(), &library));
        }
        assert_eq!(search.text, "daft");
        // Enter goes down once something was found; down there the keys are the panel's own again.
        assert!(search.key(Typed::Enter, &library));
        assert!(!search.in_results);
        search.answer("daft", Ok(found()));
        assert!(search.key(Typed::Enter, &library));
        assert!(search.in_results && !search.key(Typed::Letter('x'), &library));
        assert_eq!(search.text, "daft");
    }

    #[test]
    fn spotifys_answer_is_read_and_a_library_kept_here_is_looked_through() {
        let got = json!({
            "tracks": {"items": [{"name": "One More Time", "uri": "spotify:track:1", "duration_ms": 320000, "artists": [{"name": "Daft Punk"}], "album": {"uri": "spotify:album:9", "images": [{"url": "cover", "width": 300}]}}]},
            "albums": {"items": [{"name": "Discovery", "uri": "spotify:album:9", "total_tracks": 14, "artists": [{"name": "Daft Punk"}], "images": [{"url": "cover", "width": 300}]}]},
            "playlists": {"items": [null, {"name": "Best of", "uri": "spotify:playlist:3", "owner": {"display_name": "someone"}, "items": {"total": 40}}, null]},
            "shows": {"items": (0..8).map(|number| json!({"name": format!("Show {number}"), "uri": format!("spotify:show:{number}"), "publisher": "Them", "total_episodes": 5})).collect::<Vec<_>>()},
        });
        let found = read(&got);
        assert_eq!(found.kinds.each_ref().map(Vec::len), [1, 1, 1, OF_A_KIND]);
        let song = &found.kinds[0][0];
        assert_eq!((song.what, song.entry.title.as_str(), song.entry.by.as_str(), song.entry.image.as_str(), song.entry.seconds, song.inside.as_deref()), (What::Song, "One More Time", "Daft Punk", "cover", 320.0, Some("spotify:album:9")));
        assert_eq!((found.kinds[1][0].entry.count, found.kinds[2][0].entry.by.as_str(), found.kinds[2][0].entry.count, found.kinds[3][4].entry.count), (14, "someone", 40, 5));
        assert_eq!(read(&json!({"error": {"status": 400}})), Found::default());
        assert_eq!((found.len(), found.is_empty(), found.at(0).map(|hit| hit.what), found.at(99)), (8, false, Some(What::Song), None));

        let entry = |title: &str, by: &str, uri: &str| Entry { title: title.into(), by: by.into(), uri: uri.into(), ..Entry::default() };
        let lists = [
            (Source::Albums, vec![entry("Discovery", "Daft Punk", "demo:album:0"), entry("Currents", "Tame Impala", "demo:album:1")]),
            (Source::Tracks("demo:album:0".into()), vec![entry("One More Time", "Daft Punk", "demo:album:0:0"), entry("Aerodynamic", "Daft Punk", "demo:album:0:1")]),
            (Source::Tracks("demo:playlist:0".into()), vec![entry("One More Time", "Daft Punk", "demo:playlist:0:0"), entry("Punk Rock Daft", "Others", "demo:playlist:0:1")]),
            (Source::Playlists, vec![entry("Daft evenings", "you", "demo:playlist:0")]),
            (Source::Recent, vec![entry("Discovery", "Daft Punk", "demo:album:0")]),
        ];
        let found = in_lists(&lists, "daft pu");
        let names = |column: usize| found.kinds[column].iter().map(|hit| hit.entry.title.as_str()).collect::<Vec<_>>();
        assert_eq!((names(0), names(1), names(2), names(3)), (vec!["One More Time", "Aerodynamic", "Punk Rock Daft"], vec!["Discovery"], Vec::<&str>::new(), Vec::<&str>::new()));
        assert_eq!(found.kinds[0][0].inside.as_deref(), Some("demo:album:0"));
        assert_eq!(names(0).len(), in_lists(&lists, "DAFT").kinds[0].len());
        assert_eq!(in_lists(&lists, "one").kinds[0][0].entry.uri, "demo:album:0:0");
        assert!(in_lists(&lists, "zz").is_empty());
    }
}
