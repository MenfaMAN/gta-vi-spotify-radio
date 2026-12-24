//! Songs somebody put into the queue from elsewhere, the Spotify app on their phone most of all: which they
//! are, so that the car can say so. What is said has to be true, and two things are easily taken for a queued
//! song that are none: what follows in the playlist, and a song the listener queued in the game itself.
//!
//! There are two ways to know. The own player names where each upcoming entry comes from (`Own`). For the Spotify
//! app there is only Spotify's list of what comes next, with queued songs and the playlist's in one line
//! (`Listed`): a song counts as queued when it stands between songs that were next to each other before.
//! Neither says on which device it was queued, so that is not claimed.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use crate::webapi::Entry;

/// The own player tells this many of what comes next.
const TOLD: usize = 10;
/// After playback came to the car its queue arrives in pieces: for this long what is seen is only noted.
const ARRIVING: Duration = Duration::from_secs(5);
/// Entries remembered as seen.
const KNOWN_MOST: usize = 200;
/// This many songs after the new ones have to be the ones that were expected there.
const FOLLOW: usize = 2;

/// One entry of what the own player says comes next.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Upcoming {
    /// The entry's own name, or its song's address where it has none.
    pub uid: String,
    /// Put into the queue by somebody, not the playlist's or Spotify's own.
    pub queued: bool,
    pub uri: String,
    pub title: String,
    pub by: String,
}

/// What was queued since the last look, to be told.
#[derive(Debug, Clone, PartialEq)]
pub struct Added {
    pub uri: String,
    pub title: String,
    pub by: String,
    /// How many more came with it.
    pub more: usize,
    /// It is what plays next.
    pub next: bool,
}

impl Added {
    /// Told later than it was seen: as it stands now, or not at all when it is no longer waiting.
    pub fn still(self, upcoming: &[Upcoming]) -> Option<Added> {
        let at = upcoming.iter().position(|entry| entry.queued && entry.uri == self.uri)?;
        Some(Added { next: at == 0, ..self })
    }

    pub fn told(&self) -> String {
        let song = if self.by.is_empty() { self.title.clone() } else { format!("{}, {}", self.title, self.by) };
        let more = if self.more > 0 { format!(" and {} more", self.more) } else { String::new() };
        format!("{}: {song}{more}", if self.next { "Next up, added to your queue" } else { "Added to the queue" })
    }
}

/// Songs the listener queued in the game: they were told of those already.
#[derive(Debug, Default)]
pub struct Ours(Vec<String>);

impl Ours {
    pub fn expect(&mut self, uri: &str) {
        self.0.push(uri.to_string());
    }

    /// Spotify refused it.
    pub fn forget(&mut self, uri: &str) {
        self.take(uri);
    }

    fn take(&mut self, uri: &str) -> bool {
        self.0.iter().position(|one| one == uri).map(|at| self.0.remove(at)).is_some()
    }
}

/// The queue as the own player tells it.
#[derive(Default)]
pub struct Own {
    pub ours: Ours,
    /// Since when the car is the device that plays.
    active_since: Option<Instant>,
    known: VecDeque<String>,
    /// All of the queue was in view the last time, the playlist's next song after it: only then can an entry
    /// not seen before not have been there.
    whole: bool,
    queued: bool,
    heard: bool,
}

impl Own {
    /// The car became the device that plays, or is it no more.
    pub fn active(&mut self, active: bool, now: Instant) {
        if active != self.active_since.is_some() {
            (self.active_since, self.whole) = (active.then_some(now), false);
        }
    }

    /// The player tells its queue at all.
    pub fn heard(&self) -> bool {
        self.heard
    }

    /// Songs somebody queued are waiting.
    pub fn waiting(&self) -> bool {
        self.queued
    }

    /// The player said what comes next, and what played before (as entries' names).
    pub fn changed(&mut self, upcoming: &[Upcoming], played: &[String], now: Instant) -> Option<Added> {
        self.heard = true;
        self.queued = upcoming.iter().any(|entry| entry.queued);
        let whole = std::mem::replace(&mut self.whole, upcoming.len() < TOLD || upcoming.iter().any(|entry| !entry.queued));
        let settled = self.active_since.is_some_and(|since| now.duration_since(since) >= ARRIVING);
        let mut new: Vec<(usize, &Upcoming)> = Vec::new();
        for (at, entry) in upcoming.iter().enumerate().filter(|(_, entry)| entry.queued) {
            // Its name is still coming: looked at again then.
            if entry.title.is_empty() {
                continue;
            }
            // Gone back a song, what played comes up again.
            if self.known.contains(&entry.uid) || played.contains(&entry.uid) {
                continue;
            }
            if self.known.len() >= KNOWN_MOST {
                self.known.pop_front();
            }
            self.known.push_back(entry.uid.clone());
            if !self.ours.take(&entry.uri) {
                new.push((at, entry));
            }
        }
        let (at, first) = new.first().filter(|_| whole && settled)?;
        Some(Added { uri: first.uri.clone(), title: first.title.clone(), by: first.by.clone(), more: new.len() - 1, next: *at == 0 })
    }
}

/// The queue as Spotify's list of what comes next shows it.
#[derive(Default)]
pub struct Listed {
    pub ours: Ours,
    last: Option<Seen>,
}

struct Seen {
    playing: String,
    next: Vec<String>,
    shuffle: Option<bool>,
}

impl Listed {
    /// Nothing is known any more: another player, or nobody listened for a while.
    pub fn restart(&mut self) {
        self.last = None;
    }

    /// Spotify said what plays and what comes next. Shuffle counts because it lays the list anew.
    pub fn read(&mut self, playing: &str, next: &[Entry], shuffle: Option<bool>) -> Option<Added> {
        let uris: Vec<String> = next.iter().map(|entry| entry.uri.clone()).collect();
        let before = self.last.replace(Seen { playing: playing.to_string(), next: uris.clone(), shuffle })?;
        if before.shuffle != shuffle || playing.is_empty() {
            return None;
        }
        // What would follow now had nobody touched it. A song that was not to come: they went elsewhere.
        let expected = if before.playing == playing { &before.next[..] } else { &before.next[before.next.iter().position(|uri| uri == playing)? + 1..] };
        let (from, count) = put_in(expected, &uris)?;
        let block = &next[from..from + count];
        // Gone back: what played stands before the rest again, and nobody queued it.
        if block.iter().any(|entry| entry.uri == before.playing || entry.uri == playing) {
            return None;
        }
        let theirs: Vec<(usize, &Entry)> = block.iter().enumerate().filter(|(_, entry)| !self.ours.take(&entry.uri)).map(|(at, entry)| (from + at, entry)).collect();
        let (at, first) = theirs.first()?;
        Some(Added { uri: first.uri.clone(), title: first.title.clone(), by: first.by.clone(), more: theirs.len() - 1, next: *at == 0 })
    }
}

/// One run of entries put into `expected`, giving `now`: where it stands and how long it is. After it the
/// expected ones have to go on to the end of what is seen, `FOLLOW` of them at least. None when nothing was put
/// in, or when more than that changed.
fn put_in(expected: &[String], now: &[String]) -> Option<(usize, usize)> {
    let same = expected.iter().zip(now).take_while(|(one, other)| one == other).count();
    let (rest, new) = (&expected[same..], &now[same..]);
    let follows = |count: usize| {
        let seen = rest.len().min(new.len() - count);
        seen >= FOLLOW && rest[..seen] == new[count..count + seen]
    };
    (1..new.len()).find(|count| follows(*count)).map(|count| (same, count))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(uri: &str) -> Entry {
        Entry { title: uri.to_uppercase(), by: "Somebody".into(), uri: uri.into(), ..Entry::default() }
    }

    fn list(uris: &str) -> Vec<Entry> {
        uris.split_whitespace().map(entry).collect()
    }

    /// What each look after the first came to: "next X", "later X", "next X+1" or "-".
    fn looks(listed: &mut Listed, looks: &[(&str, &str)]) -> Vec<String> {
        looks.iter().map(|(playing, next)| short(listed.read(playing, &list(next), Some(false)))).collect()
    }

    fn short(added: Option<Added>) -> String {
        added.map_or("-".to_string(), |added| format!("{} {}{}", if added.next { "next" } else { "later" }, added.title, if added.more > 0 { format!("+{}", added.more) } else { String::new() }))
    }

    #[test]
    fn in_spotifys_list_a_song_put_before_the_expected_ones_was_queued() {
        let mut listed = Listed::default();
        // The first look tells nothing; then x is put in front, y behind it, and the list goes on.
        assert_eq!(looks(&mut listed, &[("a", "b c d e"), ("a", "b c d e"), ("a", "x b c d"), ("a", "x y b c"), ("x", "y b c d"), ("y", "b c d e"), ("b", "c d e f")]), ["-", "-", "next X", "later Y", "-", "-", "-"]);
        // The song changed between two looks; two at once; one queued and already playing is told by its own start.
        assert_eq!(looks(&mut listed, &[("c", "x d e f"), ("c", "x y z d e"), ("q", "d e f g")]), ["next X", "later Y+1", "-"]);
    }

    #[test]
    fn what_only_looks_queued_is_not_told() {
        for (what, second) in [
            ("the next song of the list, further down the view", ("a", "b c d e f")),
            ("on by one", ("b", "c d e f")),
            ("back by one", ("z", "a b c d")),
            ("back by two", ("y", "z a b c")),
            ("another playlist", ("p", "q r s t")),
            ("another playlist from the same song", ("a", "q r s t")),
            ("a song taken out of the queue", ("a", "c d e f")),
            ("shuffled anew", ("a", "d b e c")),
            ("songs mixed in all over (Smart Shuffle)", ("a", "x b y c")),
            ("only one of the expected ones in view", ("a", "x y z b")),
            ("at the end, where a list may simply go on", ("a", "b c d e x")),
            ("nothing plays", ("", "x b c d")),
        ] {
            let mut listed = Listed::default();
            assert_eq!(looks(&mut listed, &[("a", "b c d e"), second]), ["-", "-"], "{what}");
        }
        let mut listed = Listed::default();
        listed.read("a", &list("b c d"), Some(false));
        assert_eq!(listed.read("a", &list("x b c d"), Some(true)), None, "shuffle was switched");
        // Nobody listened for a while: what is there then was there.
        listed.restart();
        assert_eq!(listed.read("a", &list("x y b c d"), Some(true)), None);
    }

    #[test]
    fn a_song_queued_in_the_game_is_not_told_as_one_from_elsewhere() {
        let mut listed = Listed::default();
        listed.ours.expect("x");
        assert_eq!(looks(&mut listed, &[("a", "b c d"), ("a", "x b c d"), ("a", "x y b c d")]), ["-", "-", "later Y"]);
        // The same song queued on the phone later counts; one Spotify refused is not waited for.
        listed.ours.expect("z");
        listed.ours.forget("z");
        assert_eq!(looks(&mut listed, &[("x", "y b c d"), ("x", "y z b c d")]), ["-", "later Z"]);
    }

    /// Entries as "q:x" (queued) and "b" (the playlist's).
    fn upcoming(entries: &str) -> Vec<Upcoming> {
        entries.split_whitespace().map(|entry| (entry.strip_prefix("q:"), entry)).map(|(queued, entry)| Upcoming { uid: queued.unwrap_or(entry).into(), queued: queued.is_some(), uri: queued.unwrap_or(entry).into(), title: queued.unwrap_or(entry).to_uppercase(), by: String::new() }).collect()
    }

    fn told(own: &mut Own, entries: &str, now: Instant) -> String {
        short(own.changed(&upcoming(entries), &[], now))
    }

    #[test]
    fn the_own_player_says_which_are_queued() {
        let (mut own, start) = (Own::default(), Instant::now());
        assert!(!own.heard());
        own.active(true, start);
        // The queue that came along with playback is no news, whichever way it arrives.
        let soon = start + Duration::from_secs(1);
        assert_eq!([told(&mut own, "", soon), told(&mut own, "q:old b c", soon)], ["-", "-"]);
        let later = start + Duration::from_secs(20);
        assert_eq!([told(&mut own, "q:old b c", later), told(&mut own, "q:old q:x b c", later), told(&mut own, "q:x b c d", later), told(&mut own, "b c d", later)], ["-", "later X", "-", "-"]);
        assert!(own.heard() && !own.waiting());
        assert_eq!([told(&mut own, "q:y b c", later), told(&mut own, "c d", later), told(&mut own, "q:y c d", later)], ["next Y", "-", "-"], "a list that comes in pieces is no second song");
        assert!(own.waiting());
        // The playlist's own songs never are, whatever else changes.
        assert_eq!([told(&mut own, "k l m", later), told(&mut own, "n k l", later)], ["-", "-"]);
        // Queued in the game: the listener was told then.
        own.ours.expect("mine");
        assert_eq!(told(&mut own, "q:mine q:theirs k", later), "later THEIRS");
        // Away and back: noted anew.
        own.active(false, later);
        own.active(true, later);
        assert_eq!(told(&mut own, "q:while-away k", later), "-");
    }

    #[test]
    fn of_a_queue_longer_than_is_told_nothing_is_claimed() {
        let (mut own, start) = (Own::default(), Instant::now());
        own.active(true, start);
        let later = start + Duration::from_secs(20);
        let queue = |from: usize| (from..from + TOLD).map(|number| format!("q:{number}")).collect::<Vec<_>>().join(" ");
        assert_eq!(told(&mut own, "b", later), "-");
        assert_eq!(told(&mut own, &queue(0), later), "next 0+9");
        // One has played and the eleventh comes into view: it may have waited there all along.
        assert_eq!(told(&mut own, &queue(1), later), "-");
        // Gone back a song: what played is up again.
        assert_eq!(short(own.changed(&upcoming("q:back q:1 b"), &["back".to_string()], later)), "-");
    }

    #[test]
    fn what_is_told_names_no_device() {
        let added = Added { uri: "x".into(), title: "Song".into(), by: "Somebody".into(), more: 0, next: true };
        assert_eq!(added.told(), "Next up, added to your queue: Song, Somebody");
        // Told only later (the game was paused meanwhile), it is told as it stands then.
        assert_eq!(added.clone().still(&upcoming("q:y q:x b")).map(|added| added.next), Some(false));
        assert_eq!((added.clone().still(&upcoming("b")), added.clone().still(&upcoming("x b"))), (None, None));
        assert_eq!(Added { more: 2, next: false, by: String::new(), ..added }.told(), "Added to the queue: Song and 2 more");
    }
}
