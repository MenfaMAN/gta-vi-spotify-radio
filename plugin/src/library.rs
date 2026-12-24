//! What the listener has on Spotify, as lists fetched once and kept: playlists, saved podcasts and albums,
//! the songs of a playlist or album, the episodes of a show. Fetched on a thread of its own.

use std::collections::{HashMap, VecDeque};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use crate::webapi::{Api, Entry};

/// A list older than this is fetched again when it is asked for (what was there shows meanwhile).
const FRESH_FOR: Duration = Duration::from_secs(600);
/// What was played lately changes with every song.
const RECENT_FRESH_FOR: Duration = Duration::from_secs(60);
const IDLE: Duration = Duration::from_millis(50);

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Source {
    Playlists,
    Shows,
    Albums,
    /// The albums and playlists last played from, for Home.
    Recent,
    /// The episodes of the show with this URI.
    Episodes(String),
    /// The songs of the playlist or album with this URI, or the liked songs.
    Tracks(String),
}

#[derive(Debug, Clone, Default)]
pub struct Listing {
    pub rows: Vec<Entry>,
    /// All of it is there.
    pub done: bool,
    pub failed: Option<String>,
    fetched_at: Option<Instant>,
}

enum Job {
    Fetch(Source),
    Play { context: String, uri: String, device: String },
}

pub struct Library {
    /// The login. None until there is one: it can be made while the game runs.
    api: Mutex<Option<Arc<Api>>>,
    lists: Mutex<HashMap<Source, Arc<Listing>>>,
    jobs: Mutex<VecDeque<Job>>,
    /// What could not be started inside its playlist: to be started alone.
    not_started: Mutex<Vec<String>>,
    /// Goes up whenever a list changed, so that what is shown can follow.
    version: AtomicU32,
    /// The source has no library that other programs can read (the YouTube Music window).
    none: bool,
    log: fn(&str),
}

impl Library {
    /// `file` holds the login made by `spauth login`; without it there is no library to choose from.
    pub fn new(file: &Path, log: fn(&str)) -> Library {
        let api = Api::open(file);
        log(&match &api {
            Some(api) => format!("Spotify: the library of {} can be read{}", api.user(), if api.may_play() { "" } else { "; a song picked from a playlist plays alone until spauth login is run again" }),
            None => format!("Spotify: no library login in {} (spauth login makes it): nothing to choose from", file.display()),
        });
        Library { api: Mutex::new(api.map(Arc::new)), lists: Mutex::default(), jobs: Mutex::default(), not_started: Mutex::default(), version: AtomicU32::new(0), none: false, log }
    }

    /// The login, for those who ask Spotify other things than lists.
    pub fn api(&self) -> Option<Arc<Api>> {
        self.api.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone()
    }

    pub fn connected(&self) -> bool {
        self.api().is_some()
    }

    /// Whose library it is.
    pub fn user(&self) -> Option<String> {
        self.api().map(|api| api.user())
    }

    /// A login was made in `file`: the library is read with it from now on, from the start.
    pub fn connect(&self, file: &Path) -> bool {
        let Some(api) = Api::open(file) else {
            return false;
        };
        (self.log)(&format!("Spotify: the library of {} can be read", api.user()));
        *self.api.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(Arc::new(api));
        self.jobs().clear();
        self.lists().clear();
        self.version.fetch_add(1, Ordering::Relaxed);
        true
    }

    pub fn version(&self) -> u32 {
        self.version.load(Ordering::Relaxed)
    }

    /// Whether Spotify answered when it was last asked for one of the listener's own lists; None until it was.
    pub fn answered(&self) -> Option<bool> {
        let lists = self.lists();
        let own = [Source::Playlists, Source::Shows, Source::Albums, Source::Recent];
        let asked = own.iter().filter_map(|source| lists.get(source)).filter(|listing| listing.done && listing.fetched_at.is_some());
        asked.max_by_key(|listing| listing.fetched_at).map(|listing| listing.failed.is_none())
    }

    /// What was played lately, as far as it is known: asked of Spotify only when the listener agreed to
    /// that at their login.
    pub fn recent(&self) -> Arc<Listing> {
        if self.api().is_some_and(|api| api.may_recent()) { self.get(&Source::Recent) } else { self.lists().get(&Source::Recent).cloned().unwrap_or_default() }
    }

    /// There is a login, and the listener did not agree in it to our seeing what they played lately.
    pub fn lacks_recent(&self) -> bool {
        self.api().is_some_and(|api| !api.may_recent())
    }

    /// The login is an older one, made before something that is asked for now: logging in again mends it.
    pub fn narrow(&self) -> bool {
        self.api().is_some_and(|api| api.narrow())
    }

    /// The login can save songs to the Liked Songs.
    pub fn may_save(&self) -> bool {
        self.api().is_some_and(|api| api.may_save())
    }

    /// A song was added to the liked songs: their list is fetched anew when it is next looked at, and what is
    /// known of it stays in view until then.
    pub fn liked_changed(&self) {
        let mut lists = self.lists();
        for (_, listing) in lists.iter_mut().filter(|(source, _)| matches!(source, Source::Tracks(of) if of.ends_with(":collection"))) {
            *listing = Arc::new(Listing { fetched_at: None, ..listing.as_ref().clone() });
        }
    }

    /// The id of the listener's app, as the login has it.
    pub fn client_id(&self) -> Option<String> {
        self.api().map(|api| api.client_id()).filter(|id| !id.is_empty())
    }

    /// The liked songs as something to play and to list.
    pub fn liked_songs(&self) -> Option<String> {
        match self.api() {
            Some(api) => api.liked_songs(),
            // A library kept here (the demo's) has them when it has their list.
            None => self.lists().keys().find_map(|source| match source {
                Source::Tracks(of) if of.ends_with(":collection") => Some(of.clone()),
                _ => None,
            }),
        }
    }

    /// The list as far as it is known, asking for it when it is not there or old.
    pub fn get(&self, source: &Source) -> Arc<Listing> {
        let known = self.lists().get(source).cloned();
        let fresh_for = if *source == Source::Recent { RECENT_FRESH_FOR } else { FRESH_FOR };
        if known.as_ref().and_then(|listing| listing.fetched_at).is_none_or(|at| at.elapsed() >= fresh_for) {
            let mut jobs = self.jobs();
            if !jobs.iter().any(|job| matches!(job, Job::Fetch(wanted) if wanted == source)) {
                jobs.push_back(Job::Fetch(source.clone()));
            }
        }
        known.unwrap_or_default()
    }

    /// Starts `uri` inside `context` on `device`, so that the rest of the playlist, album or show follows.
    /// False when that cannot be asked of Spotify: the caller starts `uri` alone.
    pub fn play_in(&self, context: &str, uri: &str, device: &str) -> bool {
        if !self.api().is_some_and(|api| api.may_play()) {
            return false;
        }
        self.jobs().push_front(Job::Play { context: context.to_string(), uri: uri.to_string(), device: device.to_string() });
        true
    }

    /// What `play_in` took but Spotify then refused: to be started alone.
    pub fn take_not_started(&self) -> Vec<String> {
        std::mem::take(&mut *self.not_started.lock().unwrap_or_else(|poisoned| poisoned.into_inner()))
    }

    /// Does what was asked, until `stop`. On a thread of its own.
    pub fn run(&self, stop: &AtomicBool) {
        while !stop.load(Ordering::SeqCst) {
            // Without a login there is nothing to ask; one may come.
            let Some(api) = self.api() else {
                std::thread::sleep(IDLE * 4);
                continue;
            };
            let api = &*api;
            let next = self.jobs().pop_front();
            match next {
                None => std::thread::sleep(IDLE),
                Some(Job::Play { context, uri, device }) => {
                    if let Err(error) = api.play_in(&context, &uri, &device) {
                        (self.log)(&format!("Spotify: could not start it inside {context}: {error}"));
                        self.not_started.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).push(uri);
                    }
                }
                Some(Job::Fetch(source)) => self.fetch(api, &source),
            }
        }
    }

    fn fetch(&self, api: &Api, source: &Source) {
        let before = self.lists().get(source).cloned().unwrap_or_default();
        // What was there stays in view until the first page of the new list has come.
        let mut fresh = Listing { fetched_at: Some(Instant::now()), ..Listing::default() };
        let fetched = match source {
            Source::Playlists => api.playlists().map(|rows| fresh.rows = rows),
            Source::Shows => api.shows().map(|rows| fresh.rows = rows),
            Source::Albums => api.albums().map(|rows| fresh.rows = rows),
            Source::Recent => {
                let playlists = self.lists().get(&Source::Playlists).map(|listing| listing.rows.clone()).unwrap_or_default();
                api.recent(&playlists).map(|rows| fresh.rows = rows)
            }
            Source::Episodes(show) => api.episodes(show, |mut page| {
                fresh.rows.append(&mut page);
                self.set(source, fresh.clone());
                self.play_waiting(api);
            }),
            Source::Tracks(of) => api.tracks(of, |mut page| {
                fresh.rows.append(&mut page);
                self.set(source, fresh.clone());
                self.play_waiting(api);
            }),
        };
        match fetched {
            Ok(()) => fresh.done = true,
            Err(error) => {
                (self.log)(&format!("Spotify: the library did not answer: {error}"));
                fresh = Listing { rows: if fresh.rows.is_empty() { before.rows.clone() } else { fresh.rows }, done: true, failed: Some(error), fetched_at: Some(Instant::now()) };
            }
        }
        self.set(source, fresh);
    }

    pub(crate) fn set(&self, source: &Source, listing: Listing) {
        let mut lists = self.lists();
        lists.insert(source.clone(), Arc::new(listing));
        // What the lists hold of the heap, about: each row's fields and its texts.
        let rows = lists.values().flat_map(|listing| &listing.rows);
        let bytes = rows.clone().map(|row| size_of::<Entry>() + row.title.len() + row.by.len() + row.uri.len() + row.image.len() + row.thumb.len()).sum();
        crate::mem::hold(crate::mem::Holder::Library, bytes, rows.count());
        drop(lists);
        self.version.fetch_add(1, Ordering::Relaxed);
    }

    fn lists(&self) -> MutexGuard<'_, HashMap<Source, Arc<Listing>>> {
        self.lists.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn jobs(&self) -> MutexGuard<'_, VecDeque<Job>> {
        self.jobs.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// What was picked while a long list is still arriving (the liked songs come in many pages) is started
    /// between its pages, not after its last.
    fn play_waiting(&self, api: &Api) {
        loop {
            let next = {
                let mut jobs = self.jobs();
                if matches!(jobs.front(), Some(Job::Play { .. })) { jobs.pop_front() } else { None }
            };
            let Some(Job::Play { context, uri, device }) = next else {
                return;
            };
            if let Err(error) = api.play_in(&context, &uri, &device) {
                (self.log)(&format!("Spotify: could not start it inside {context}: {error}"));
                self.not_started.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).push(uri);
            }
        }
    }

    /// The library of a source that gives other programs none: always empty.
    pub fn none() -> Library {
        Library { none: true, ..Library::with(&[]) }
    }

    /// What the phone says where a library that is not connected would be, and what to do about it.
    pub fn why_not(&self) -> (&'static str, &'static str) {
        if self.none { ("YouTube Music has no library here", "Pick your music in its window on the PC") } else { ("Your library is not connected", "The radio menu's Settings lead you through it") }
    }

    /// A library with these lists and no Spotify behind it, for tests and previews.
    pub fn with(lists: &[(Source, Vec<Entry>)]) -> Library {
        let library = Library { api: Mutex::new(None), lists: Mutex::default(), jobs: Mutex::default(), not_started: Mutex::default(), version: AtomicU32::new(0), none: false, log: |_| {} };
        for (source, rows) in lists {
            library.set(source, Listing { rows: rows.clone(), done: true, failed: None, fetched_at: Some(Instant::now()) });
        }
        library
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spotify_answered_only_when_a_list_of_the_listeners_came_and_the_last_one_counts() {
        let library = Library::with(&[]);
        assert_eq!(library.answered(), None);
        let start = Instant::now();
        let came = |after: u64, failed: Option<&str>, done: bool| Listing { rows: Vec::new(), done, failed: failed.map(str::to_string), fetched_at: Some(start + Duration::from_secs(after)) };
        // Someone's playlist that Spotify does not list says nothing of the login; nor does a list still coming.
        library.set(&Source::Tracks("spotify:playlist:1".into()), came(1, Some("404"), true));
        library.set(&Source::Playlists, came(1, None, false));
        assert_eq!(library.answered(), None);
        library.set(&Source::Playlists, came(1, None, true));
        assert_eq!(library.answered(), Some(true));
        library.set(&Source::Albums, came(2, Some("no answer"), true));
        assert_eq!(library.answered(), Some(false));
        library.set(&Source::Shows, came(3, None, true));
        assert_eq!(library.answered(), Some(true));
    }
}
