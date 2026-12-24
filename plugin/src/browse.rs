//! Where the listener is in their Spotify library, shown under the radio menu, and what the pad does there.
//! The menu is held open with the left thumb, so everything is in one line the triggers walk along: what
//! is playing, then the covers of a kind (Home, playlists, podcasts, albums); inside one of them its Play
//! and Shuffle buttons, then its songs or episodes. Nothing is drawn here: `screen` paints this.

use crate::library::{Library, Source};
use crate::search::{Did, What};
use crate::webapi::{Entry, LIKED};

pub const TABS: [&str; 6] = ["Home", "Playlists", "Podcasts", "Albums", "Settings", "Search"];
/// The first kind is a page as Spotify's own Home is: what was played lately, then shelves of the library.
pub const HOME: usize = 0;
pub const PLAYLISTS: usize = 1;
pub const PODCASTS: usize = 2;
pub const ALBUMS: usize = 3;
/// The last kind is no part of the library: the rows of the station's settings.
pub const SETTINGS: usize = 4;
/// Home: the tiles at its top in a row and the rows of them, and the covers of a shelf.
pub const TILE_COLUMNS: usize = 4;
pub const TILE_ROWS: usize = 2;
pub const SHELF: usize = 6;
/// Covers in a row of the grid, rows of the grid in view, rows of a list in view.
pub const COLUMNS: usize = 5;
pub const GRID_ROWS: usize = 2;
pub const LIST_ROWS: usize = 7;
pub const BUTTONS: usize = 2;
/// Looking for something on all of Spotify: `search` holds what is typed and found.
pub const SEARCH: usize = 5;
/// The kinds as they stand along the top.
pub const ORDER: [usize; TABS.len()] = [HOME, SEARCH, PLAYLISTS, PODCASTS, ALBUMS, SETTINGS];
/// Those of a source that has no library to browse (the YouTube Music window): what plays, and the settings.
pub const NO_LIBRARY: [usize; 2] = [HOME, SETTINGS];

/// A part of Home: the tiles at its top (they have no title), or a titled row of covers.
#[derive(Debug, Clone, PartialEq)]
pub struct Shelf {
    pub title: &'static str,
    pub cards: Vec<Entry>,
}

/// Home, as far as its lists are known: what was played lately as tiles (while that is not known, the
/// playlists stand in), what was played before that, then the first of each kind of the library.
pub fn home(library: &Library) -> Vec<Shelf> {
    let tiles = TILE_COLUMNS * TILE_ROWS;
    let first = |source: &Source| library.get(source).rows.iter().take(SHELF).cloned().collect::<Vec<_>>();
    let recent = library.recent().rows.clone();
    let mut playlists: Vec<Entry> = library.liked_songs().map(liked).into_iter().chain(library.get(&Source::Playlists).rows.iter().cloned()).collect();
    let mut shelves = Vec::new();
    if recent.is_empty() {
        let rest = playlists.split_off(tiles.min(playlists.len()));
        shelves.push(Shelf { title: "", cards: std::mem::replace(&mut playlists, rest) });
    } else {
        shelves.push(Shelf { title: "", cards: recent.iter().take(tiles).cloned().collect() });
        shelves.push(Shelf { title: "Recently played", cards: recent.iter().skip(tiles).take(SHELF).cloned().collect() });
    }
    playlists.truncate(SHELF);
    shelves.extend([Shelf { title: "Your playlists", cards: playlists }, Shelf { title: "Your shows", cards: first(&Source::Shows) }, Shelf { title: "Your albums", cards: first(&Source::Albums) }]);
    shelves.retain(|shelf| !shelf.cards.is_empty());
    shelves
}

/// The part of Home the card numbered `at` is in, and which one of that part it is.
pub fn shelf_of(shelves: &[Shelf], at: usize) -> (usize, usize) {
    let mut before = 0;
    for (number, shelf) in shelves.iter().enumerate() {
        if at < before + shelf.cards.len() {
            return (number, at - before);
        }
        before += shelf.cards.len();
    }
    (shelves.len().saturating_sub(1), shelves.last().map_or(0, |shelf| shelf.cards.len().saturating_sub(1)))
}

fn liked(uri: String) -> Entry {
    Entry { title: LIKED.into(), by: "Playlist".into(), uri, ..Entry::default() }
}

/// What a card is, told by its URI.
pub fn kind_of(uri: &str) -> Kind {
    if uri.ends_with(":collection") {
        Kind::Liked
    } else if uri.contains(":show:") {
        Kind::Show
    } else if uri.contains(":album:") {
        Kind::Album
    } else {
        Kind::Playlist
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Key {
    Previous,
    Next,
    Take,
    Back,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    Playlist,
    Album,
    Show,
    Liked,
}

/// One playlist, album or show, opened.
#[derive(Debug, Clone, PartialEq)]
pub struct Detail {
    pub kind: Kind,
    /// What was opened: its name, cover and URI.
    pub head: Entry,
    pub source: Source,
    /// The row the listener is on, and the first row in view.
    pub at: usize,
    pub first: usize,
    /// On Play (0) or Shuffle (1) instead of on a row.
    pub button: Option<usize>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Asked {
    Nothing,
    /// Start `uri`; inside `context` when it is one song or episode of it.
    Play { uri: String, context: Option<String>, title: String },
    Shuffle,
    /// Pause, or play on.
    Pause,
    /// The row of the settings with this number was taken.
    Setting(usize),
    /// A chip above what is playing was taken: shuffle (0) or repeat (1). See `modes`.
    Chip(usize),
    /// The device with this number was taken on the devices' page.
    Device(usize),
}

pub struct Browser {
    pub tab: usize,
    /// On what is playing, not in the library.
    pub on_now: bool,
    /// Per kind: the cover the listener is on, and the first row of covers in view.
    at: [usize; TABS.len()],
    first_row: [usize; TABS.len()],
    pub detail: Option<Detail>,
    /// The row the listener is on in the settings, and how many rows those have.
    pub setting: usize,
    pub settings: usize,
    /// What is being looked for, on the kind for that.
    pub search: crate::search::Search,
    /// On a chip above what is playing (shuffle, repeat, devices) instead of anywhere else.
    pub chip: Option<usize>,
    /// The devices' page is open, on the device with this number; and how many devices there are.
    pub device: Option<usize>,
    pub devices: usize,
    /// On the row of kinds along the top, on the kind in view: only the D-pad comes here (see `grid`).
    pub tabs: bool,
    /// On the settings' page "Is it working?" or the chip that opens it: see `check`.
    pub check: crate::check::At,
    /// The kinds there are, as they stand along the top: `ORDER`, or `NO_LIBRARY`.
    pub kinds: &'static [usize],
}

/// Where the listener is in the panel, to come back to: see `grid` and `stay`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Place {
    pub tab: usize,
    pub on_now: bool,
    pub tabs: bool,
    pub chip: Option<usize>,
    pub device: Option<usize>,
    at: [usize; TABS.len()],
    first_row: [usize; TABS.len()],
    pub setting: usize,
    /// In what is opened: the row, the first row in view, the button.
    pub detail: Option<(usize, usize, Option<usize>)>,
    /// In the search: the cell of the strip, whether down in what was found, and on which of it.
    pub search: (usize, bool, usize),
    pub check: crate::check::At,
}

impl Default for Browser {
    fn default() -> Browser {
        Browser { tab: 0, on_now: true, at: [0; TABS.len()], first_row: [0; TABS.len()], detail: None, setting: 0, settings: 0, search: Default::default(), chip: None, device: None, devices: 0, tabs: false, check: Default::default(), kinds: &ORDER }
    }
}

impl Browser {
    /// A browser on the kind numbered `tab`, whose settings have `settings` rows.
    pub fn on(tab: usize, settings: usize) -> Browser {
        Browser { tab, settings, ..Browser::default() }
    }

    /// Shows only `kinds` from now on. Whoever is on, or in, one that is no more there is on the first.
    pub fn only(&mut self, kinds: &'static [usize]) {
        if self.kinds == kinds {
            return;
        }
        self.kinds = kinds;
        if !kinds.contains(&self.tab) {
            self.tab = kinds[0];
            (self.on_now, self.tabs) = (false, true);
        }
        (self.detail, self.chip, self.device) = (None, None, None);
    }

    /// The radio menu was opened: the listener is on what is playing again, so that the button that takes
    /// pauses, as it always did. Where they were in the library is kept.
    pub fn rest(&mut self, library: &Library) {
        self.on_now = true;
        (self.chip, self.device, self.tabs) = (None, None, false);
        self.check = Default::default();
        if self.tab == HOME {
            home(library);
        } else if let Some(source) = self.source() {
            library.get(&source);
        }
    }

    /// The radio menu was opened: the kind in view is shown from outside, with nothing opened in it, and each
    /// kind from its top, so that Down from the row of kinds goes to what lies right under it.
    pub fn look(&mut self) {
        (self.at, self.first_row, self.setting) = Default::default();
        (self.chip, self.device, self.detail) = (None, None, None);
        self.check = Default::default();
        (self.on_now, self.tabs) = (false, true);
        self.search.in_results = false;
    }

    /// The listener goes into the panel: always on the row of kinds, on the kind in view.
    pub fn enter(&mut self) {
        self.look();
    }

    /// The cover the listener is on in the grid, and the first row in view.
    pub fn at(&self) -> usize {
        self.at[self.tab]
    }

    pub fn first_row(&self) -> usize {
        self.first_row[self.tab]
    }

    /// What the button that goes back does here: leaves what is open, or shows the next kind.
    pub fn back_goes_to(&self) -> &'static str {
        if let Some(word) = self.search.back_word().filter(|_| self.searching()) {
            return word;
        }
        if self.detail.is_some() || self.device.is_some() { "Back" } else { TABS[(self.tab + 1) % TABS.len()] }
    }

    /// The list the kind in view is read from; the settings have none.
    fn source(&self) -> Option<Source> {
        self.tab.checked_sub(PLAYLISTS).and_then(|kind| [Source::Playlists, Source::Shows, Source::Albums].get(kind).cloned())
    }

    /// The covers of the kind in view, as far as they are known. The liked songs lead the playlists; Home
    /// is its parts one after the other.
    pub fn cards(&self, library: &Library) -> Vec<Entry> {
        if self.tab == HOME {
            return home(library).into_iter().flat_map(|shelf| shelf.cards).collect();
        }
        let mut cards = Vec::new();
        if self.tab == PLAYLISTS
            && let Some(uri) = library.liked_songs()
        {
            cards.push(liked(uri));
        }
        if let Some(source) = self.source() {
            cards.extend(library.get(&source).rows.iter().cloned());
        }
        cards
    }

    /// On the letters of the search or on what it found: the presses are `search`'s.
    pub fn searching(&self) -> bool {
        self.tab == SEARCH && self.detail.is_none() && !self.on_now && !self.tabs
    }

    /// On the letters of the search: a keyboard's letters are typed.
    pub fn typing(&self) -> bool {
        self.searching() && self.chip.is_none() && self.device.is_none() && !self.search.in_results
    }

    /// Puts the listener on the cover numbered `at` of the kind in view, and keeps that cover in view.
    pub fn go_to(&mut self, at: usize) {
        self.at[self.tab] = at;
        let row = at / COLUMNS;
        self.first_row[self.tab] = self.first_row[self.tab].clamp((row + 1).saturating_sub(GRID_ROWS), row);
    }

    /// Where the listener is, to come back to with `return_to`.
    pub fn place(&self) -> Place {
        let search = (self.search.cell, self.search.in_results, self.search.at);
        Place { tab: self.tab, on_now: self.on_now, tabs: self.tabs, chip: self.chip, device: self.device, at: self.at, first_row: self.first_row, setting: self.setting, detail: self.detail.as_ref().map(|detail| (detail.at, detail.first, detail.button)), search, check: self.check }
    }

    /// Back to where the listener was. What is opened stays opened: only the place in it is put back.
    pub fn return_to(&mut self, place: &Place) {
        (self.tab, self.on_now, self.tabs, self.chip, self.device) = (place.tab, place.on_now, place.tabs, place.chip, place.device);
        (self.at, self.first_row, self.setting) = (place.at, place.first_row, place.setting);
        self.check = place.check;
        (self.search.cell, self.search.in_results, self.search.at) = place.search;
        if let (Some(detail), Some((at, first, button))) = (&mut self.detail, place.detail) {
            (detail.at, detail.first, detail.button) = (at, first, button);
        }
    }

    pub fn press(&mut self, key: Key, library: &Library) -> Asked {
        // The chips above what is playing and the devices' page come first: see `modes::press`.
        if let Some(asked) = crate::modes::press(self, key) {
            return asked;
        }
        if self.searching() {
            match self.search.press(key, library) {
                Did::Nothing => return Asked::Nothing,
                Did::Play(hit) => return Asked::Play { uri: hit.entry.uri, context: hit.inside, title: hit.entry.title },
                Did::Open(hit) => {
                    let kind = match hit.what {
                        What::Show => Kind::Show,
                        What::Album => Kind::Album,
                        _ => Kind::Playlist,
                    };
                    let source = if kind == Kind::Show { Source::Episodes(hit.entry.uri.clone()) } else { Source::Tracks(hit.entry.uri.clone()) };
                    library.get(&source);
                    self.detail = Some(Detail { kind, head: hit.entry, source, at: 0, first: 0, button: (kind != Kind::Show).then_some(0) });
                    return Asked::Nothing;
                }
                // Nothing typed: the button that goes back goes on to the next kind, as below.
                Did::Left => {}
            }
        }
        if key == Key::Back {
            if self.detail.take().is_none() {
                self.tab = (self.tab + 1) % TABS.len();
                self.on_now = self.on_now && self.tab != SETTINGS && self.cards(library).is_empty();
                if self.tab == SEARCH {
                    self.on_now = self.search.arrive();
                }
            }
            return Asked::Nothing;
        }
        let cards = self.cards(library);
        if self.on_now {
            match key {
                Key::Take => return Asked::Pause,
                Key::Next => self.on_now = self.detail.is_none() && cards.is_empty() && (self.tab != SETTINGS || self.settings == 0) && self.tab != SEARCH,
                _ => {}
            }
            return Asked::Nothing;
        }
        if self.tab == SETTINGS && self.detail.is_none() {
            let row = self.setting.min(self.settings.saturating_sub(1));
            match key {
                Key::Previous if row == 0 => self.on_now = true,
                Key::Previous => self.setting = row - 1,
                Key::Next => self.setting = (row + 1).min(self.settings.saturating_sub(1)),
                Key::Take if self.settings > 0 => return Asked::Setting(row),
                _ => {}
            }
            return Asked::Nothing;
        }
        if let Some(detail) = &mut self.detail {
            let count = library.get(&detail.source).rows.len();
            match (key, detail.button) {
                (Key::Previous, Some(0)) => self.on_now = true,
                (Key::Previous, Some(button)) => detail.button = Some(button - 1),
                (Key::Next, Some(button)) if button + 1 < BUTTONS => detail.button = Some(button + 1),
                (Key::Next, Some(_)) if count > 0 => detail.button = None,
                (Key::Take, Some(0)) => return Asked::Play { uri: detail.head.uri.clone(), context: None, title: detail.head.title.clone() },
                (Key::Take, Some(_)) => return Asked::Shuffle,
                (Key::Previous, None) if detail.at == 0 => detail.button = Some(BUTTONS - 1),
                (Key::Previous, None) => detail.at -= 1,
                (Key::Next, None) => detail.at = (detail.at + 1).min(count.saturating_sub(1)),
                (Key::Take, None) => {
                    if let Some(row) = library.get(&detail.source).rows.get(detail.at) {
                        return Asked::Play { uri: row.uri.clone(), context: Some(detail.head.uri.clone()), title: row.title.clone() };
                    }
                }
                _ => {}
            }
            detail.first = detail.first.clamp((detail.at + 1).saturating_sub(LIST_ROWS), detail.at);
            return Asked::Nothing;
        }
        let at = self.at[self.tab].min(cards.len().saturating_sub(1));
        match key {
            Key::Previous if at == 0 => self.on_now = true,
            Key::Previous => self.at[self.tab] = at - 1,
            Key::Next => self.at[self.tab] = (at + 1).min(cards.len().saturating_sub(1)),
            Key::Take => {
                if let Some(card) = cards.get(at) {
                    let kind = kind_of(&card.uri);
                    let source = if kind == Kind::Show { Source::Episodes(card.uri.clone()) } else { Source::Tracks(card.uri.clone()) };
                    library.get(&source);
                    // A show is opened to pick an episode; the rest to be played.
                    self.detail = Some(Detail { kind, head: card.clone(), source, at: 0, first: 0, button: (kind != Kind::Show).then_some(0) });
                }
            }
            Key::Back => {}
        }
        let row = self.at[self.tab] / COLUMNS;
        self.first_row[self.tab] = self.first_row[self.tab].clamp((row + 1).saturating_sub(GRID_ROWS), row);
        Asked::Nothing
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entries(kind: &str, count: usize) -> Vec<Entry> {
        (0..count).map(|number| Entry { title: format!("{kind} {number}"), uri: format!("spotify:{kind}:{number}"), ..Entry::default() }).collect()
    }

    #[test]
    fn the_triggers_walk_from_what_is_playing_through_the_covers_and_keep_the_cover_in_view() {
        let library = Library::with(&[(Source::Playlists, entries("playlist", 23)), (Source::Shows, entries("show", 2)), (Source::Albums, vec![])]);
        let mut browser = Browser::on(PLAYLISTS, 0);
        assert_eq!(browser.press(Key::Take, &library), Asked::Pause);
        // Back from what is playing are the chips above it; on from them, what is playing again.
        browser.press(Key::Previous, &library);
        assert_eq!((browser.on_now, browser.chip), (false, Some(crate::modes::DEVICES)));
        browser.press(Key::Next, &library);
        assert!(browser.on_now && browser.chip.is_none());
        browser.press(Key::Next, &library);
        assert_eq!((browser.on_now, browser.at(), browser.first_row()), (false, 0, 0));
        for _ in 0..12 {
            browser.press(Key::Next, &library);
        }
        assert_eq!((browser.at(), browser.first_row()), (12, 1));
        for _ in 0..30 {
            browser.press(Key::Next, &library);
        }
        assert_eq!((browser.at(), browser.first_row()), (22, 3));
        for _ in 0..22 {
            browser.press(Key::Previous, &library);
        }
        assert_eq!((browser.at(), browser.first_row(), browser.on_now), (0, 0, false));
        browser.press(Key::Previous, &library);
        assert!(browser.on_now);
        assert_eq!(browser.back_goes_to(), "Podcasts");
        browser.press(Key::Back, &library);
        assert_eq!((browser.tab, browser.cards(&library).len(), browser.on_now), (2, 2, false));
        browser.press(Key::Back, &library);
        assert_eq!((browser.tab, browser.on_now, browser.back_goes_to()), (3, false, "Settings"));
        browser.press(Key::Back, &library);
        assert_eq!((browser.tab, browser.back_goes_to()), (SETTINGS, "Search"));
        // With nothing typed the search is passed through like any kind.
        browser.press(Key::Back, &library);
        assert_eq!((browser.tab, browser.on_now, browser.back_goes_to()), (SEARCH, false, "Home"));
        browser.press(Key::Back, &library);
        assert_eq!((browser.tab, browser.back_goes_to()), (HOME, "Playlists"));
    }

    #[test]
    fn home_is_what_was_played_lately_then_shelves_of_the_library_walked_as_one_line() {
        let recent: Vec<Entry> = entries("album", 9).into_iter().chain(entries("playlist", 2)).collect();
        let library = Library::with(&[(Source::Recent, recent), (Source::Playlists, entries("playlist", 9)), (Source::Shows, entries("show", 2)), (Source::Albums, entries("album", 7)), (Source::Tracks("spotify:album:8".into()), entries("track", 3))]);
        let shelves = home(&library);
        let shape: Vec<(&str, usize)> = shelves.iter().map(|shelf| (shelf.title, shelf.cards.len())).collect();
        assert_eq!(shape, [("", 8), ("Recently played", 3), ("Your playlists", 6), ("Your shows", 2), ("Your albums", 6)]);
        assert_eq!((shelf_of(&shelves, 0), shelf_of(&shelves, 7), shelf_of(&shelves, 8), shelf_of(&shelves, 11), shelf_of(&shelves, 99)), ((0, 0), (0, 7), (1, 0), (2, 0), (4, 5)));
        let mut browser = Browser::default();
        assert_eq!((browser.tab, browser.cards(&library).len()), (HOME, 25));
        for _ in 0..9 {
            browser.press(Key::Next, &library);
        }
        assert_eq!((browser.on_now, browser.at()), (false, 8));
        // A card of Home opens as what it is, whichever shelf it stands on.
        browser.press(Key::Take, &library);
        assert_eq!(browser.detail.as_ref().map(|detail| (detail.kind, detail.head.uri.as_str(), detail.button)), Some((Kind::Album, "spotify:album:8", Some(0))));
        assert_eq!(browser.press(Key::Take, &library), Asked::Play { uri: "spotify:album:8".into(), context: None, title: "album 8".into() });
        browser.press(Key::Back, &library);
        for _ in 0..40 {
            browser.press(Key::Next, &library);
        }
        assert_eq!(browser.at(), 24);
        // With nothing known of what was played, the playlists stand in at the top and are not said twice.
        let library = Library::with(&[(Source::Playlists, entries("playlist", 10)), (Source::Albums, entries("album", 1))]);
        let shape: Vec<(&str, usize)> = home(&library).iter().map(|shelf| (shelf.title, shelf.cards.len())).collect();
        assert_eq!(shape, [("", 8), ("Your playlists", 2), ("Your albums", 1)]);
        assert_eq!((kind_of("spotify:user:ada:collection"), kind_of("demo:show:1"), kind_of("spotify:playlist:1")), (Kind::Liked, Kind::Show, Kind::Playlist));
    }

    #[test]
    fn the_settings_are_rows_the_triggers_walk_and_the_button_takes() {
        let library = Library::with(&[(Source::Playlists, entries("playlist", 2))]);
        let mut browser = Browser { settings: 3, ..Browser::default() };
        for _ in 0..4 {
            browser.press(Key::Back, &library);
        }
        // Come to from what is playing: the listener is on the first row at once, as on a kind with covers.
        assert_eq!((browser.tab, browser.on_now, browser.cards(&library).len()), (SETTINGS, false, 0));
        browser.press(Key::Previous, &library);
        assert_eq!(browser.press(Key::Take, &library), Asked::Pause);
        browser.press(Key::Next, &library);
        assert_eq!((browser.on_now, browser.setting), (false, 0));
        assert_eq!(browser.press(Key::Take, &library), Asked::Setting(0));
        for _ in 0..5 {
            browser.press(Key::Next, &library);
        }
        assert_eq!(browser.setting, 2);
        assert_eq!(browser.press(Key::Take, &library), Asked::Setting(2));
        browser.press(Key::Previous, &library);
        browser.press(Key::Previous, &library);
        assert_eq!((browser.setting, browser.on_now), (0, false));
        browser.press(Key::Previous, &library);
        assert!(browser.on_now);
        // The menu opened again later: the row they were on is kept.
        browser.press(Key::Next, &library);
        browser.press(Key::Next, &library);
        browser.rest(&library);
        browser.press(Key::Next, &library);
        assert_eq!((browser.on_now, browser.setting), (false, 1));
        browser.press(Key::Back, &library);
        browser.press(Key::Back, &library);
        assert_eq!((browser.tab, browser.on_now), (0, false));
    }

    #[test]
    fn a_playlist_opens_on_play_and_a_song_is_started_inside_it() {
        let songs = Source::Tracks("spotify:playlist:3".into());
        let library = Library::with(&[(Source::Playlists, entries("playlist", 5)), (songs, entries("track", 30))]);
        let mut browser = Browser::on(PLAYLISTS, 0);
        for _ in 0..4 {
            browser.press(Key::Next, &library);
        }
        assert_eq!(browser.press(Key::Take, &library), Asked::Nothing);
        assert_eq!(browser.back_goes_to(), "Back");
        assert_eq!(browser.press(Key::Take, &library), Asked::Play { uri: "spotify:playlist:3".into(), context: None, title: "playlist 3".into() });
        browser.press(Key::Next, &library);
        assert_eq!(browser.press(Key::Take, &library), Asked::Shuffle);
        for _ in 0..10 {
            browser.press(Key::Next, &library);
        }
        let detail = browser.detail.clone().unwrap();
        assert_eq!((detail.at, detail.first, detail.button), (9, 3, None));
        assert_eq!(browser.press(Key::Take, &library), Asked::Play { uri: "spotify:track:9".into(), context: Some("spotify:playlist:3".into()), title: "track 9".into() });
        // The menu opened again: the button that takes pauses, and the way back in is where they were.
        browser.rest(&library);
        assert_eq!(browser.press(Key::Take, &library), Asked::Pause);
        browser.press(Key::Next, &library);
        assert_eq!(browser.press(Key::Take, &library), Asked::Play { uri: "spotify:track:9".into(), context: Some("spotify:playlist:3".into()), title: "track 9".into() });
        browser.press(Key::Back, &library);
        assert!(browser.detail.is_none() && browser.at() == 3);
    }

    #[test]
    fn a_show_opens_on_its_episodes_with_its_buttons_before_them() {
        let library = Library::with(&[(Source::Shows, entries("show", 1)), (Source::Episodes("spotify:show:0".into()), entries("episode", 3))]);
        let mut browser = Browser { tab: 2, on_now: false, ..Browser::default() };
        browser.press(Key::Take, &library);
        assert_eq!(browser.press(Key::Take, &library), Asked::Play { uri: "spotify:episode:0".into(), context: Some("spotify:show:0".into()), title: "episode 0".into() });
        browser.press(Key::Previous, &library);
        assert_eq!(browser.detail.as_ref().unwrap().button, Some(1));
        browser.press(Key::Previous, &library);
        browser.press(Key::Previous, &library);
        assert!(browser.on_now);
    }
}
