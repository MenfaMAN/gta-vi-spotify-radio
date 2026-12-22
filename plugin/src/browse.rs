//! Where the listener is in their Spotify library, shown under the radio menu, and what the pad does there.
//! The menu is held open with the left thumb, so everything is in one line the triggers walk along: what
//! is playing, then the covers of a kind (playlists, podcasts, albums); inside one of them its Play and
//! Shuffle buttons, then its songs or episodes. Nothing is drawn here: `screen` paints this.

use crate::library::{Library, Source};
use crate::webapi::Entry;

pub const TABS: [&str; 4] = ["Playlists", "Podcasts", "Albums", "Settings"];
/// The last kind is no part of the library: the rows of the station's settings.
pub const SETTINGS: usize = 3;
/// Covers in a row of the grid, rows of the grid in view, rows of a list in view.
pub const COLUMNS: usize = 5;
pub const GRID_ROWS: usize = 2;
pub const LIST_ROWS: usize = 7;
pub const BUTTONS: usize = 2;
const LIKED: &str = "Liked Songs";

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
}

impl Default for Browser {
    fn default() -> Browser {
        Browser { tab: 0, on_now: true, at: [0; TABS.len()], first_row: [0; TABS.len()], detail: None, setting: 0, settings: 0 }
    }
}

impl Browser {
    /// A browser on the kind numbered `tab`, whose settings have `settings` rows.
    pub fn on(tab: usize, settings: usize) -> Browser {
        Browser { tab, settings, ..Browser::default() }
    }

    /// The radio menu was opened: the listener is on what is playing again, so that the button that takes
    /// pauses, as it always did. Where they were in the library is kept.
    pub fn rest(&mut self, library: &Library) {
        self.on_now = true;
        if let Some(source) = self.source() {
            library.get(&source);
        }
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
        if self.detail.is_some() { "Back" } else { TABS[(self.tab + 1) % TABS.len()] }
    }

    /// The list the kind in view is read from; the settings have none.
    fn source(&self) -> Option<Source> {
        [Source::Playlists, Source::Shows, Source::Albums].get(self.tab).cloned()
    }

    /// The covers of the kind in view, as far as they are known. The liked songs lead the playlists.
    pub fn cards(&self, library: &Library) -> Vec<Entry> {
        let mut cards = Vec::new();
        if self.tab == 0
            && let Some(uri) = library.liked_songs()
        {
            cards.push(Entry { title: LIKED.into(), by: "Playlist".into(), uri, ..Entry::default() });
        }
        if let Some(source) = self.source() {
            cards.extend(library.get(&source).rows.iter().cloned());
        }
        cards
    }

    pub fn press(&mut self, key: Key, library: &Library) -> Asked {
        if key == Key::Back {
            if self.detail.take().is_none() {
                self.tab = (self.tab + 1) % TABS.len();
                self.on_now = self.on_now && self.tab != SETTINGS && self.cards(library).is_empty();
            }
            return Asked::Nothing;
        }
        let cards = self.cards(library);
        if self.on_now {
            match key {
                Key::Take => return Asked::Pause,
                Key::Next => self.on_now = self.detail.is_none() && cards.is_empty() && (self.tab != SETTINGS || self.settings == 0),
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
                    let kind = match self.tab {
                        0 if card.uri.ends_with(":collection") => Kind::Liked,
                        0 => Kind::Playlist,
                        1 => Kind::Show,
                        _ => Kind::Album,
                    };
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
        let mut browser = Browser::default();
        assert_eq!(browser.press(Key::Take, &library), Asked::Pause);
        browser.press(Key::Previous, &library);
        assert!(browser.on_now);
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
        assert_eq!((browser.tab, browser.cards(&library).len(), browser.on_now), (1, 2, false));
        browser.press(Key::Back, &library);
        assert_eq!((browser.tab, browser.on_now, browser.back_goes_to()), (2, false, "Settings"));
        browser.press(Key::Back, &library);
        assert_eq!((browser.tab, browser.back_goes_to()), (SETTINGS, "Playlists"));
        browser.press(Key::Back, &library);
        assert_eq!(browser.tab, 0);
    }

    #[test]
    fn the_settings_are_rows_the_triggers_walk_and_the_button_takes() {
        let library = Library::with(&[(Source::Playlists, entries("playlist", 2))]);
        let mut browser = Browser { settings: 3, ..Browser::default() };
        for _ in 0..3 {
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
        assert_eq!((browser.tab, browser.on_now), (0, false));
    }

    #[test]
    fn a_playlist_opens_on_play_and_a_song_is_started_inside_it() {
        let songs = Source::Tracks("spotify:playlist:3".into());
        let library = Library::with(&[(Source::Playlists, entries("playlist", 5)), (songs, entries("track", 30))]);
        let mut browser = Browser::default();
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
        let mut browser = Browser { tab: 1, on_now: false, ..Browser::default() };
        browser.press(Key::Take, &library);
        assert_eq!(browser.press(Key::Take, &library), Asked::Play { uri: "spotify:episode:0".into(), context: Some("spotify:show:0".into()), title: "episode 0".into() });
        browser.press(Key::Previous, &library);
        assert_eq!(browser.detail.as_ref().unwrap().button, Some(1));
        browser.press(Key::Previous, &library);
        browser.press(Key::Previous, &library);
        assert!(browser.on_now);
    }
}
