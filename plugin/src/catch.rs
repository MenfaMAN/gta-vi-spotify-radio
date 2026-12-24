//! Catch that song: what one of the game's own stations is playing goes into the listener's Liked Songs on
//! Spotify at the press of one button. With the radio menu held open on such a station that is the pad's X,
//! which the menu has no use for there; the keyboard has a key of its own for it. On the stations of ours, on
//! adverts and talk, and in the menu's other rows the button does nothing of the kind.
//!
//! When a press counts is told here from the buttons alone, and what Spotify is asked through a function given
//! in, so that both are tried without the game and without an account.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::Value;

use crate::keys;
use crate::larp::OnAir;
use crate::library::Library;
use crate::same_song::{self, Found};

/// The menu's button down this long is the menu held open, as for the panel (`stay::HOLD`).
const HELD: Duration = crate::stay::HOLD;
/// Of one song this many of Spotify's versions are asked about at most, to see whether one is liked already.
const ASKED_MOST: usize = 20;

pub const NO_SONG: &str = "No song to save right now";
const UNREAD: &str = "The game does not say which song this is";
const CONNECT_FIRST: &str = "To save songs, connect your library: Settings on the Spotify station";
pub const LOG_IN_AGAIN: &str = "To save songs, log in once more: Settings on the Spotify station, Spotify library";
const STILL_LOOKING: &str = "Still looking for the last one";

/// The rows of the game's radio menu: the vehicle's, the radio's, the ones on demand.
const ROWS: std::ops::RangeInclusive<i32> = -1..=1;

/// The buttons as a frame has them.
pub struct Buttons<'a> {
    /// The radio menu is held open, on whichever station.
    pub menu: bool,
    /// What went down in this frame.
    pub fresh: &'a [u32],
    /// The keyboard's key for this; 0: none.
    pub key: u32,
    /// Debug: Space stands in for X.
    pub stand_in: bool,
}

/// When the button for this was pressed.
#[derive(Default)]
struct Press {
    menu_since: Option<Instant>,
    /// How many rows the right stick went from the one the menu opened on.
    row: i32,
}

impl Press {
    /// One frame: gives whether the listener wants the song that plays.
    fn frame(&mut self, buttons: &Buttons, now: Instant) -> bool {
        let fresh = |key: u32| buttons.fresh.contains(&key);
        if !buttons.menu {
            (self.menu_since, self.row) = (None, 0);
        } else {
            self.menu_since.get_or_insert(now);
            let moved = i32::from(fresh(keys::STICK_DOWN)) - i32::from(fresh(keys::STICK_UP));
            self.row = (self.row + moved).clamp(*ROWS.start(), *ROWS.end());
        }
        // In another row X is the game's: it pauses what plays on demand.
        let x = fresh(keys::PAD_X) || (buttons.stand_in && fresh(keys::SPACE));
        let by_pad = x && self.row == 0 && self.menu_since.is_some_and(|since| now.duration_since(since) >= HELD);
        by_pad || (buttons.key != 0 && fresh(buttons.key))
    }
}

/// What the radio is on, of what matters here.
pub struct Radio {
    /// The player listens to one of our own stations.
    pub ours: bool,
    /// The station is one of the menu's radio row; None when the game's list does not say.
    pub on_the_air: Option<bool>,
    pub song: Option<OnAir>,
}

/// What a press comes to before Spotify is asked.
#[derive(Debug, PartialEq)]
enum Wanted {
    /// Nothing at all, and why, for the log.
    Nothing(&'static str),
    /// Only a word to the listener.
    Say(&'static str),
    Song { title: String, artist: String },
}

fn wanted(radio: Radio) -> Wanted {
    if radio.ours {
        return Wanted::Nothing("the radio is on a station of ours");
    }
    let Some(song) = radio.song else {
        return Wanted::Nothing("no radio is on");
    };
    if radio.on_the_air != Some(true) {
        return Wanted::Nothing("the station is none of the radio's own row");
    }
    if song.labels.contains(&0) {
        return Wanted::Say(NO_SONG);
    }
    if song.title.is_empty() || song.artist.is_empty() {
        return Wanted::Say(UNREAD);
    }
    Wanted::Song { title: song.title, artist: song.artist }
}

pub struct Catch {
    library: Arc<Library>,
    press: Press,
    /// A song is being looked for.
    busy: Arc<AtomicBool>,
    said: Arc<Mutex<Vec<String>>>,
    log: fn(&str),
}

impl Catch {
    pub fn new(library: Arc<Library>, log: fn(&str)) -> Catch {
        Catch { library, press: Press::default(), busy: Arc::default(), said: Arc::default(), log }
    }

    /// One frame of the game. `radio` looks at the radio and is only asked when the button was pressed. Gives a
    /// line for the listener: what an earlier press came to, or what this one has to say at once.
    pub fn frame(&mut self, buttons: &Buttons, radio: impl FnOnce() -> Radio) -> Option<String> {
        if self.press.frame(buttons, Instant::now())
            && let Some(said) = self.pressed(radio())
        {
            return Some(said);
        }
        let mut said = self.said.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        (!said.is_empty()).then(|| said.remove(0))
    }

    fn pressed(&self, radio: Radio) -> Option<String> {
        if let Some(song) = &radio.song {
            (self.log)(&format!("catch: pressed: station {:08x} plays \"{}\" by \"{}\" (labels {:08x} and {:08x}), ours: {}, in the radio's row: {:?}", song.station, song.title, song.artist, song.labels[0], song.labels[1], radio.ours, radio.on_the_air));
        }
        let (title, artist) = match wanted(radio) {
            Wanted::Nothing(why) => {
                (self.log)(&format!("catch: nothing done: {why}"));
                return None;
            }
            Wanted::Say(said) => return Some(said.to_string()),
            Wanted::Song { title, artist } => (title, artist),
        };
        let Some(api) = self.library.api() else {
            return Some(CONNECT_FIRST.to_string());
        };
        if !api.may_save() {
            (self.log)("catch: the login has no word for saving songs (user-library-modify): a new one is asked for");
            return Some(LOG_IN_AGAIN.to_string());
        }
        if self.busy.swap(true, Ordering::SeqCst) {
            return Some(STILL_LOOKING.to_string());
        }
        let (busy, said, library, log) = (self.busy.clone(), self.said.clone(), self.library.clone(), self.log);
        crate::plugin::work(move || {
            let started = Instant::now();
            let ask = |method: &str, path: &str| api.player(method, path, None);
            let outcome = save(&title, &artist, &|words| api.search(words, "track", 10), &ask);
            log(&format!("catch: after {} ms: {}", started.elapsed().as_millis(), outcome.logged()));
            if matches!(outcome, Outcome::Saved(_)) {
                library.liked_changed();
            }
            said.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).push(outcome.told(&title, &artist));
            busy.store(false, Ordering::SeqCst);
        });
        None
    }
}

/// What came of it.
#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    Saved(Found),
    Already(Found),
    /// Spotify has no song that surely is this one: nothing was saved.
    NoMatch,
    /// Spotify refused, with what it said.
    Refused(String),
}

impl Outcome {
    /// The line for the listener. A song that was found is named as Spotify names it: that is what is in their
    /// Liked Songs then.
    pub fn told(&self, title: &str, artist: &str) -> String {
        match self {
            Outcome::Saved(song) => format!("Saved to Liked Songs: {}", named(song)),
            Outcome::Already(song) => format!("Already in your Liked Songs: {}", named(song)),
            Outcome::NoMatch => format!("Not saved: Spotify has no sure match for {title}, {artist}"),
            Outcome::Refused(why) if why.starts_with("401") || why.to_lowercase().contains("scope") => LOG_IN_AGAIN.to_string(),
            Outcome::Refused(why) if why.contains("429") => "Not saved: Spotify is busy, try again in a moment".to_string(),
            Outcome::Refused(_) => "Not saved: Spotify did not take it".to_string(),
        }
    }

    fn logged(&self) -> String {
        match self {
            Outcome::Saved(song) => format!("saved {} ({}, on {})", named(song), song.uri, song.album),
            Outcome::Already(song) => format!("already liked: {} ({}, on {})", named(song), song.uri, song.album),
            Outcome::NoMatch => "no sure match: nothing saved".to_string(),
            Outcome::Refused(why) => format!("nothing saved: {why}"),
        }
    }
}

fn named(song: &Found) -> String {
    match song.artists.first() {
        Some(artist) => format!("{}, {artist}", song.title),
        None => song.title.clone(),
    }
}

type Ask<'a> = &'a dyn Fn(&str, &str) -> Result<Value, String>;

/// Finds the song on Spotify and saves it, unless it is there already in any of its versions. `search` asks for
/// songs by words; `ask` is one call of the Web API, by its method and path.
pub fn save(title: &str, artist: &str, search: &dyn Fn(&str) -> Result<Value, String>, ask: Ask) -> Outcome {
    let sure = match look_for(title, artist, search) {
        Ok(sure) => sure,
        Err(why) => return Outcome::Refused(why),
    };
    let Some(best) = sure.first() else {
        return Outcome::NoMatch;
    };
    // Not told whether it is there, it is saved all the same: once more is no second one.
    if let Some(liked) = liked_among(&sure, ask).ok().flatten() {
        return Outcome::Already(liked);
    }
    match put(best, ask) {
        Ok(()) => Outcome::Saved(best.clone()),
        Err(why) => Outcome::Refused(why),
    }
}

/// The songs on Spotify that surely are this one, the best first.
pub fn look_for(title: &str, artist: &str, search: &dyn Fn(&str) -> Result<Value, String>) -> Result<Vec<Found>, String> {
    for words in same_song::questions(title, artist) {
        let found = same_song::read(&search(&words)?);
        let sure: Vec<Found> = same_song::sure(title, artist, &found).into_iter().cloned().collect();
        if !sure.is_empty() {
            return Ok(sure);
        }
    }
    Ok(Vec::new())
}

/// The first of `songs` that is in the listener's Liked Songs.
pub fn liked_among(songs: &[Found], ask: Ask) -> Result<Option<Found>, String> {
    let songs = &songs[..songs.len().min(ASKED_MOST)];
    let answer = new_then_old("GET", "/me/library/contains", "/me/tracks/contains", songs, ask)?;
    let there = answer.as_array().ok_or("an answer that is no list")?;
    Ok(songs.iter().zip(there).find(|(_, there)| there.as_bool() == Some(true)).map(|(song, _)| song.clone()))
}

fn put(song: &Found, ask: Ask) -> Result<(), String> {
    new_then_old("PUT", "/me/library", "/me/tracks", std::slice::from_ref(song), ask).map(drop)
}

/// Since February 2026 one address takes everything by its URI, and since December's papers it is the only one
/// named for a listener's own app; the older one by ids is tried where Spotify does not know the first.
fn new_then_old(method: &str, new: &str, old: &str, songs: &[Found], ask: Ask) -> Result<Value, String> {
    let listed = |of: fn(&str) -> &str| songs.iter().map(|song| of(&song.uri).replace(':', "%3A")).collect::<Vec<_>>().join("%2C");
    let first = ask(method, &format!("{new}?uris={}", listed(|uri| uri)));
    match &first {
        // A login that may not, too many questions, no answer: the older address says the same.
        Err(why) if ["400", "403", "404", "405", "410", "501"].iter().any(|status| why.starts_with(status)) && !why.to_lowercase().contains("scope") => {
            ask(method, &format!("{old}?ids={}", listed(|uri| uri.rsplit(':').next().unwrap_or(uri)))).or(first)
        }
        _ => first,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::cell::RefCell;

    const FRAME: Duration = Duration::from_millis(33);

    /// Frames of the game with what goes down in each: gives in which the press counted.
    fn play(frames: &[(bool, &[u32])]) -> Vec<usize> {
        let (mut press, mut now) = (Press::default(), Instant::now());
        let mut counted = Vec::new();
        for (at, (menu, fresh)) in frames.iter().enumerate() {
            now += FRAME;
            if press.frame(&Buttons { menu: *menu, fresh, key: 0xBF, stand_in: false }, now) {
                counted.push(at);
            }
        }
        counted
    }

    #[test]
    fn x_counts_only_with_the_menu_held_open_and_on_the_row_it_opened_on() {
        let x: &[u32] = &[keys::PAD_X];
        let held = |then: &[(bool, &'static [u32])]| [vec![(true, &[][..]); 8], then.to_vec()].concat();
        assert_eq!(play(&held(&[(true, &[keys::PAD_X])])), [8]);
        // Shut, just opened, or let go a frame ago.
        assert_eq!(play(&[(false, x), (true, x), (true, &[]), (true, x)]), [0usize; 0]);
        assert_eq!(play(&held(&[(false, &[keys::PAD_X]), (true, &[keys::PAD_X])])), [0usize; 0]);
        // Down in the row on demand X pauses there; back up it is ours again; up in the vehicle's row it is not.
        assert_eq!(play(&held(&[(true, &[keys::STICK_DOWN]), (true, &[keys::PAD_X]), (true, &[keys::STICK_DOWN]), (true, &[keys::STICK_UP]), (true, &[keys::PAD_X])])), [12]);
        assert_eq!(play(&held(&[(true, &[keys::STICK_UP]), (true, &[keys::PAD_X])])), [0usize; 0]);
        // A new hold begins on its own row.
        let again = [held(&[(true, &[keys::STICK_DOWN]), (false, &[])]), held(&[(true, &[keys::PAD_X])])].concat();
        assert_eq!(play(&again), [18]);
        // Other buttons do nothing; the keyboard's key needs no menu, and none set is none.
        assert_eq!(play(&held(&[(true, &[keys::PAD_Y, keys::ENTER, keys::SPACE])])), [0usize; 0]);
        assert_eq!(play(&[(false, &[0xBF])]), [0]);
        assert!(!Press::default().frame(&Buttons { menu: false, fresh: &[0], key: 0, stand_in: false }, Instant::now()));
    }

    #[test]
    fn only_a_song_of_the_games_own_row_is_wanted() {
        let song = |labels: [u32; 2], title: &str| Some(OnAir { station: 7, labels, title: title.into(), artist: "B".into() });
        let radio = |ours: bool, on_the_air: Option<bool>, song: Option<OnAir>| wanted(Radio { ours, on_the_air, song });
        assert_eq!(radio(false, Some(true), song([1, 2], "A")), Wanted::Song { title: "A".into(), artist: "B".into() });
        assert!(matches!(radio(true, Some(true), song([1, 2], "A")), Wanted::Nothing(_)));
        for on_the_air in [Some(false), None] {
            assert!(matches!(radio(false, on_the_air, song([1, 2], "A")), Wanted::Nothing(_)));
        }
        assert!(matches!(radio(false, Some(true), None), Wanted::Nothing(_)));
        // An advert, or the host talking; and a name that could not be read.
        assert_eq!(radio(false, Some(true), song([0, 0], "")), Wanted::Say(NO_SONG));
        assert_eq!(radio(false, Some(true), song([5, 6], "")), Wanted::Say(UNREAD));
    }

    fn answer(songs: &[(&str, &str)]) -> Value {
        json!({"tracks": {"items": songs.iter().map(|(id, name)| json!({"uri": format!("spotify:track:{id}"), "name": name, "artists": [{"name": "Hall & Oates"}], "album": {"name": "H2O"}})).collect::<Vec<_>>()}})
    }

    /// Spotify made up: what it finds, and what it answers to each call. Gives the outcome and the calls made.
    fn tried(found: Value, answers: &dyn Fn(&str, &str) -> Result<Value, String>) -> (Outcome, Vec<String>) {
        let calls = RefCell::new(Vec::new());
        let ask = |method: &str, path: &str| {
            calls.borrow_mut().push(format!("{method} {path}"));
            answers(method, path)
        };
        let outcome = save("Maneater", "Hall & Oates", &|_| Ok(found.clone()), &ask);
        (outcome, calls.into_inner())
    }

    #[test]
    fn a_sure_match_is_saved_by_the_address_of_today() {
        let found = answer(&[("live", "Maneater - Live"), ("one", "Maneater"), ("two", "Maneater - Remastered")]);
        let (outcome, calls) = tried(found, &|method, _| Ok(if method == "GET" { json!([false, false]) } else { Value::Null }));
        assert_eq!(calls, ["GET /me/library/contains?uris=spotify%3Atrack%3Aone%2Cspotify%3Atrack%3Atwo", "PUT /me/library?uris=spotify%3Atrack%3Aone"]);
        assert_eq!(outcome.told("MANEATER", "HALL & OATES"), "Saved to Liked Songs: Maneater, Hall & Oates");
    }

    #[test]
    fn a_song_liked_in_another_version_is_not_saved_twice() {
        let found = answer(&[("one", "Maneater"), ("two", "Maneater - Remastered")]);
        let (outcome, calls) = tried(found, &|_, _| Ok(json!([false, true])));
        assert_eq!((outcome.told("", ""), calls.len()), ("Already in your Liked Songs: Maneater - Remastered, Hall & Oates".to_string(), 1));
    }

    #[test]
    fn without_a_sure_match_nothing_is_asked_but_the_search() {
        let (outcome, calls) = tried(answer(&[("live", "Maneater - Live"), ("other", "Maneaters")]), &|_, _| panic!("nothing is to be asked"));
        assert_eq!((outcome.clone(), calls.len()), (Outcome::NoMatch, 0));
        assert_eq!(outcome.told("Maneater", "Hall & Oates"), "Not saved: Spotify has no sure match for Maneater, Hall & Oates");
    }

    #[test]
    fn where_the_new_address_is_not_known_the_old_one_is_asked() {
        let old_only = |method: &str, path: &str| if path.starts_with("/me/library") { Err("404 Not found".to_string()) } else { Ok(if method == "GET" { json!([false]) } else { Value::Null }) };
        let (outcome, calls) = tried(answer(&[("one", "Maneater")]), &old_only);
        assert!(matches!(outcome, Outcome::Saved(_)));
        assert_eq!(calls[1..], ["GET /me/tracks/contains?ids=one", "PUT /me/library?uris=spotify%3Atrack%3Aone", "PUT /me/tracks?ids=one"]);
        // Neither: what the new one said is what is told.
        let (outcome, _) = tried(answer(&[("one", "Maneater")]), &|_, path| Err(if path.contains("library") { "403 new" } else { "403 old" }.to_string()));
        assert_eq!(outcome, Outcome::Refused("403 new".into()));
    }

    #[test]
    fn a_refusal_is_told_and_never_called_saved() {
        let refused = |why: &str| {
            let (outcome, calls) = tried(answer(&[("one", "Maneater")]), &|method, _| if method == "GET" { Ok(json!([false])) } else { Err(why.to_string()) });
            (outcome.told("Maneater", "Hall & Oates"), calls.len())
        };
        // A login without the word for it asks for a new one, and the older address is left alone.
        assert_eq!(refused("403 Insufficient client scope"), (LOG_IN_AGAIN.to_string(), 2));
        assert_eq!(refused("429 Too many requests (again after 7 s)"), ("Not saved: Spotify is busy, try again in a moment".to_string(), 2));
        assert_eq!(refused("/me/library: timed out"), ("Not saved: Spotify did not take it".to_string(), 2));
        let failed = save("A", "B", &|_| Err("/search: http status: 429".into()), &|_, _| panic!("nothing more is to be asked"));
        assert_eq!(failed.told("A", "B"), "Not saved: Spotify is busy, try again in a moment");
    }
}
