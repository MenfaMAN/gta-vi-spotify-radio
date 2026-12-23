//! Where the listener is in the app on the game's phone, and what the phone's buttons do there. The app
//! is laid out as music apps on a phone are: a bar at the foot with three sections (Home, Search, Your
//! Library), what plays as a small bar above it that opens a page of its own, and for Search a keyboard
//! on the glass that the d-pad walks. Nothing is drawn here: `app_view` paints this. The older way (a row
//! of words along the top) is `glass::Nav`, which nothing needs any more.
//!
//! The rules the d-pad follows everywhere: Down from the last thing of a page goes to the small bar of
//! what plays (when something does), then to the bar at the foot; Left and Right on the foot change the
//! section; Up from the first thing of a page goes straight to the foot, so that the foot is never a long
//! list away; Back goes one level back and, from a section's own page, leaves the app.

use std::time::{Duration, Instant};

use crate::browse::{self, Asked, Detail, Kind, kind_of};
use crate::glass::{Did, PAGE, Press};
use crate::library::{Library, Source};
use crate::modes;
use crate::remote::View;
use crate::search::{Hit, Search, Typed, What};
use crate::webapi::{Entry, LIKED};

pub const SECTIONS: [&str; 3] = ["Home", "Search", "Your Library"];
pub const HOME: usize = 0;
pub const SEARCH: usize = 1;
pub const LIBRARY: usize = 2;
/// What Home can be narrowed to: all of it, what is music (playlists and albums), what is podcasts.
pub const HOME_CHIPS: [&str; 3] = ["All", "Music", "Podcasts"];
/// What the library can be narrowed to.
pub const CHIPS: [&str; 3] = ["Playlists", "Albums", "Podcasts"];
/// The tiles of Search before anything is typed: the liked songs, then the three kinds of the library.
pub const BROWSE: [&str; 4] = ["Liked Songs", "Playlists", "Albums", "Podcasts"];
/// Rows in view: of the library, of what was opened, of what was found, of the devices or the queue.
pub const LIBRARY_ROWS: usize = 6;
pub const DETAIL_ROWS: usize = 5;
pub const RESULT_ROWS: usize = 6;
pub const SUB_ROWS: usize = 8;
/// Searches kept to be made again.
pub const RECENT_MOST: usize = 3;
/// The buttons of the page of what plays: shuffle, the song before, pause, the next song, repeat.
pub const CONTROLS: usize = 5;
pub const PAUSE: usize = 2;
/// The button that takes, kept down this long on a song, queues the song instead of playing it.
pub const LONG: Duration = Duration::from_millis(600);

/// The keyboard: three rows of letters under one of digits, the last letters' row ending in the key that
/// takes a letter away, then a row with the space and the key that puts the keyboard away.
pub const KEY_ROWS: [&str; 4] = ["1234567890", "qwertyuiop", "asdfghjkl", "zxcvbnm"];
pub const KEYBOARD_ROWS: usize = 5;
/// The key the keyboard opens on: in its middle, so that no letter is far.
const FIRST_KEY: (usize, usize) = (2, 4);
/// How wide a letter's key is on the page.
const CELL: f32 = 53.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Cap {
    Letter(char),
    Delete,
    Space,
    Done,
}

/// The keys of the keyboard's row numbered `row`.
pub fn caps(row: usize) -> Vec<Cap> {
    match row {
        0..=2 => KEY_ROWS[row].chars().map(Cap::Letter).collect(),
        3 => KEY_ROWS[3].chars().map(Cap::Letter).chain([Cap::Delete]).collect(),
        _ => vec![Cap::Space, Cap::Done],
    }
}

/// Where a key is across the page: its left edge and its width.
pub fn key_span(row: usize, column: usize) -> [f32; 2] {
    let wide = |cap: &Cap| match cap {
        Cap::Letter(_) => 1.0,
        Cap::Delete => 2.0,
        Cap::Space => 6.0,
        Cap::Done => 3.0,
    };
    let caps = caps(row);
    let column = column.min(caps.len() - 1);
    let (all, before): (f32, f32) = (caps.iter().map(wide).sum(), caps[..column].iter().map(wide).sum());
    [(PAGE[0] as f32 - all * CELL) / 2.0 + before * CELL, wide(&caps[column]) * CELL]
}

/// What a press needs to know of the world: the library, the player's side, and whether anything plays
/// (the small bar of what plays is only there then).
pub struct Around<'a> {
    pub library: &'a Library,
    pub player: &'a View,
    pub playing: bool,
}

/// Where a press in a section's page ended: within it, past its last thing, or over its first.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Edge {
    Within,
    Past,
    Over,
}

/// The three parts of a page the highlight can be in.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum Zone {
    #[default]
    Content,
    /// The small bar of what plays; `button`: on its pause button, not on the bar itself.
    Mini { button: bool },
    /// The sign of the devices on that bar, between the bar itself and its pause button.
    MiniDevices,
    Footer,
}

/// A row of Home: two tiles side by side, or a titled shelf of covers that goes on sideways.
#[derive(Debug, Clone, PartialEq)]
pub enum HomeRow {
    Tiles(Vec<Entry>),
    Shelf(&'static str, Vec<Entry>),
}

impl HomeRow {
    pub fn cards(&self) -> &[Entry] {
        match self {
            HomeRow::Tiles(cards) | HomeRow::Shelf(_, cards) => cards,
        }
    }
}

/// Home as far as the library knows it: what was played lately as tiles, two to a row, then the shelves.
/// `filter`: all of it (0), what is music (1), or what is podcasts (2).
pub fn home_rows(library: &Library, filter: usize) -> Vec<HomeRow> {
    let wanted = |card: &Entry| {
        let podcast = card.uri.contains(":show:") || card.uri.contains(":episode:");
        match filter {
            1 => !podcast,
            2 => podcast,
            _ => true,
        }
    };
    let mut rows = Vec::new();
    for shelf in browse::home(library) {
        let cards: Vec<Entry> = shelf.cards.into_iter().filter(|card| wanted(card)).collect();
        if cards.is_empty() {
            continue;
        }
        if shelf.title.is_empty() {
            rows.extend(cards.chunks(2).map(|pair| HomeRow::Tiles(pair.to_vec())));
        } else {
            rows.push(HomeRow::Shelf(shelf.title, cards));
        }
    }
    rows
}

fn liked(uri: String) -> Entry {
    Entry { title: LIKED.into(), by: "Playlist".into(), uri, ..Entry::default() }
}

/// The rows of Your Library, all of it or one kind (0 playlists, 1 albums, 2 podcasts): the liked songs
/// first among the playlists.
pub fn library_rows(filter: Option<usize>, library: &Library) -> Vec<Entry> {
    let of = |source: Source| library.get(&source).rows.clone();
    let mut rows = Vec::new();
    if filter.is_none_or(|kind| kind == 0) {
        rows.extend(library.liked_songs().map(liked));
        rows.extend(of(Source::Playlists));
    }
    if filter.is_none_or(|kind| kind == 1) {
        rows.extend(of(Source::Albums));
    }
    if filter.is_none_or(|kind| kind == 2) {
        rows.extend(of(Source::Shows));
    }
    rows
}

/// Something under the field of Search.
#[derive(Debug, Clone, PartialEq)]
pub enum Item {
    /// Words looked for before.
    Recent(String),
    /// A tile for a kind of the library, numbered as `BROWSE`.
    Browse(usize),
    Hit(Hit),
}

/// Where each of `items` stands: its row, and its place in the row (the tiles stand two to a row).
pub fn places(items: &[Item]) -> Vec<(usize, usize)> {
    let (mut places, mut row, mut tiles) = (Vec::new(), 0, 0);
    for item in items {
        if let Item::Browse(_) = item {
            places.push((row + tiles / 2, tiles % 2));
            tiles += 1;
        } else {
            places.push((row, 0));
            row += 1;
        }
    }
    places
}

/// A page over the page of what plays.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Sub {
    Devices(usize),
    Queue(usize),
}

/// The page of what plays, open: the line the listener is on (0 the buttons, 1 the device, 2 what comes
/// next), and the button.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Player {
    pub row: usize,
    pub control: usize,
    pub sub: Option<Sub>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum LibAt {
    Chip(usize),
    Row(usize),
}

/// What the highlight is on. There is always one: every state of the app shows where the listener is.
#[derive(Debug, Clone, PartialEq)]
pub enum Focus {
    Footer(usize),
    Mini { button: bool },
    MiniDevices,
    /// Home: a kind over the page.
    HomeChip(usize),
    Key(usize, usize),
    Control(usize),
    DeviceLine,
    NextLine,
    Device(usize),
    Queued(usize),
    /// Home: the row, and the tile or cover in it.
    Card { row: usize, column: usize },
    /// Search: the field, or what stands under it.
    Field,
    Item(usize),
    Chip(usize),
    Row(usize),
    /// Something opened: Play or Shuffle, or a song or episode of it.
    Button(usize),
    Track(usize),
}

pub struct App {
    pub section: usize,
    pub zone: Zone,
    /// What is opened in each section: a playlist, an album or a show.
    pub detail: [Option<Detail>; 3],
    /// The page of what plays lies over everything.
    pub player: Option<Player>,
    pub home_row: usize,
    /// The kind Home is narrowed to (as `HOME_CHIPS`), and the kind the listener is on when they are on those.
    pub home_filter: usize,
    pub home_chip: Option<usize>,
    /// What was last started from here, and its name: said on the page of what plays while a song of it plays.
    pub from: Option<(Source, String)>,
    /// Per row of Home: the tile or cover the listener is on.
    home_columns: Vec<usize>,
    pub search: Search,
    /// The keyboard is up: the row and the key the listener is on.
    pub keyboard: Option<(usize, usize)>,
    /// 0: on the field; otherwise the number of what stands under it, from 1.
    pub search_at: usize,
    pub search_first: usize,
    pub recent: Vec<String>,
    /// The kind the library is narrowed to.
    pub filter: Option<usize>,
    pub lib_at: LibAt,
    pub lib_first: usize,
    /// The section Back returns to: Your Library was come to from a tile of Search.
    back_to: Option<usize>,
    /// The button that takes is down: since when, and whether it has done its work already.
    held: Option<(Instant, bool)>,
}

impl Default for App {
    fn default() -> App {
        App { section: HOME, zone: Zone::Content, detail: [None, None, None], player: None, home_row: 0, home_filter: 0, home_chip: None, from: None, home_columns: Vec::new(), search: Search::default(), keyboard: None, search_at: 0, search_first: 0, recent: Vec::new(), filter: None, lib_at: LibAt::Row(0), lib_first: 0, back_to: None, held: None }
    }
}

impl App {
    /// The app was opened from its tile: it begins on Home. What was looked for before is kept.
    pub fn opened(&mut self) {
        let (recent, from) = (std::mem::take(&mut self.recent), self.from.take());
        *self = App { recent, from, ..App::default() };
    }

    pub fn home_column(&self, row: usize) -> usize {
        self.home_columns.get(row).copied().unwrap_or(0)
    }

    /// Everything of this that a page shows, in a line: the page is painted anew when it changes.
    pub fn stamp(&self) -> String {
        format!("{} {:?} {:?} {:?} {} {:?} [{}] {:?} {} {} {:?} {:?} {:?} {}", self.section, self.zone, self.detail, self.player, self.home_row, self.home_columns, self.search.text, self.keyboard, self.search_at, self.search_first, self.recent, self.filter, self.lib_at, self.lib_first) + &format!(" {} {:?} {:?}", self.home_filter, self.home_chip, self.from)
    }

    /// Where the listener is, in words, for the log.
    pub fn place(&self, around: &Around) -> String {
        let over = if self.keyboard.is_some() { ", keyboard" } else if self.player.is_some() { ", what plays" } else if self.detail[self.section].is_some() { ", something opened" } else { "" };
        format!("{}{over}, on {:?}", SECTIONS[self.section], self.focus(around))
    }

    /// The lists a section is made of are asked for, so that they are there when it is entered.
    fn warm(&self, around: &Around) {
        match self.section {
            HOME => drop(home_rows(around.library, self.home_filter)),
            SEARCH => {}
            _ => drop(library_rows(self.filter, around.library)),
        }
    }

    /// What stands under the field of Search: before anything is typed what was looked for lately and a
    /// tile for each kind of the library, afterwards what was found.
    pub fn search_items(&self, library: &Library) -> Vec<Item> {
        if self.search.text.trim().is_empty() {
            let liked = library.liked_songs().is_some();
            return self.recent.iter().cloned().map(Item::Recent).chain((0..BROWSE.len()).filter(|kind| *kind != 0 || liked).map(Item::Browse)).collect();
        }
        let (found, _) = self.search.found(library);
        (0..found.len()).filter_map(|at| found.at(at).cloned()).map(Item::Hit).collect()
    }

    /// The page over the page of what plays, as far as it has anything to show.
    pub fn sub(&self, around: &Around) -> Option<Sub> {
        let (devices, queue) = (around.player.devices.len(), around.player.queue.len());
        match self.player?.sub? {
            Sub::Devices(at) if devices > 0 => Some(Sub::Devices(at.min(devices - 1))),
            Sub::Queue(at) if queue > 0 => Some(Sub::Queue(at.min(queue - 1))),
            _ => None,
        }
    }

    /// The section's page has something the highlight can be on.
    fn has_content(&self, around: &Around) -> bool {
        match (&self.detail[self.section], self.section) {
            (Some(detail), _) => detail.button.is_some() || !around.library.get(&detail.source).rows.is_empty(),
            // The kinds over Home are a place to be on as soon as the library has anything.
            (None, HOME) => !home_rows(around.library, 0).is_empty(),
            (None, _) => true,
        }
    }

    /// The part of the page the highlight is in, as things stand: not on a bar that is not there, and not
    /// in a page with nothing in it.
    pub fn zone_now(&self, around: &Around) -> Zone {
        match self.zone {
            Zone::Mini { .. } | Zone::MiniDevices if !around.playing => Zone::Footer,
            Zone::Content if !self.has_content(around) => Zone::Footer,
            zone => zone,
        }
    }

    /// What the highlight is on.
    pub fn focus(&self, around: &Around) -> Focus {
        if let Some((row, column)) = self.keyboard {
            return Focus::Key(row, column);
        }
        if let Some(player) = &self.player {
            return match self.sub(around) {
                Some(Sub::Devices(at)) => Focus::Device(at),
                Some(Sub::Queue(at)) => Focus::Queued(at),
                None => match player.row {
                    0 => Focus::Control(player.control),
                    1 => Focus::DeviceLine,
                    _ if around.player.queue.is_empty() => Focus::DeviceLine,
                    _ => Focus::NextLine,
                },
            };
        }
        match self.zone_now(around) {
            Zone::Footer => Focus::Footer(self.section),
            Zone::Mini { button } => Focus::Mini { button },
            Zone::MiniDevices => Focus::MiniDevices,
            Zone::Content => self.content_focus(around),
        }
    }

    fn content_focus(&self, around: &Around) -> Focus {
        if let Some(detail) = &self.detail[self.section] {
            let count = around.library.get(&detail.source).rows.len();
            return match detail.button {
                Some(button) => Focus::Button(button),
                None => Focus::Track(detail.at.min(count.saturating_sub(1))),
            };
        }
        match self.section {
            HOME => {
                let rows = home_rows(around.library, self.home_filter);
                match self.home_chip {
                    Some(chip) => Focus::HomeChip(chip.min(HOME_CHIPS.len() - 1)),
                    None if rows.is_empty() => Focus::HomeChip(self.home_filter),
                    None => {
                        let row = self.home_row.min(rows.len() - 1);
                        Focus::Card { row, column: self.home_column(row).min(rows[row].cards().len().saturating_sub(1)) }
                    }
                }
            }
            SEARCH => {
                let items = self.search_items(around.library);
                if self.search_at == 0 || items.is_empty() { Focus::Field } else { Focus::Item(self.search_at.min(items.len()) - 1) }
            }
            _ => {
                let rows = library_rows(self.filter, around.library);
                match self.lib_at {
                    LibAt::Row(row) if !rows.is_empty() => Focus::Row(row.min(rows.len() - 1)),
                    LibAt::Row(_) => Focus::Chip(self.filter.unwrap_or(0)),
                    LibAt::Chip(chip) => Focus::Chip(chip.min(CHIPS.len() - 1)),
                }
            }
        }
    }

    /// The name of what the song that plays was started from here, for as long as it is a song of that.
    pub fn playing_from(&self, uri: &str, library: &Library) -> Option<String> {
        let (source, name) = self.from.as_ref()?;
        library.get(source).rows.iter().any(|row| row.uri == uri).then(|| name.clone())
    }

    /// The song or episode the highlight is on: what a long press would queue. None anywhere else.
    pub fn on_song(&self, around: &Around) -> Option<Entry> {
        if self.keyboard.is_some() || self.player.is_some() || self.zone_now(around) != Zone::Content {
            return None;
        }
        if let Some(detail) = &self.detail[self.section] {
            return if detail.button.is_some() { None } else { around.library.get(&detail.source).rows.get(detail.at).cloned() };
        }
        if self.section != SEARCH {
            return None;
        }
        match (self.content_focus(around), self.search_items(around.library)) {
            (Focus::Item(at), items) => match items.get(at) {
                Some(Item::Hit(hit)) if hit.what == What::Song => Some(hit.entry.clone()),
                _ => None,
            },
            _ => None,
        }
    }

    /// The button that takes, frame by frame: `down` while it is held. Anywhere but on a song it takes the
    /// moment it goes down. On a song it waits: let go soon, the song is played; kept down for `LONG`, the
    /// song is queued.
    pub fn take_button(&mut self, down: bool, now: Instant, around: &Around) -> Did {
        match (down, self.held) {
            (true, None) if self.on_song(around).is_some() => {
                self.held = Some((now, false));
                Did::Nothing
            }
            (true, None) => {
                self.held = Some((now, true));
                self.press(Press::Take, around)
            }
            (true, Some((since, false))) if now.saturating_duration_since(since) >= LONG => {
                self.held = Some((since, true));
                self.on_song(around).map_or(Did::Nothing, Did::Queue)
            }
            (true, Some(_)) => Did::Nothing,
            (false, Some((_, false))) => {
                self.held = None;
                self.press(Press::Take, around)
            }
            (false, _) => {
                self.held = None;
                Did::Nothing
            }
        }
    }

    /// One press of the phone's buttons.
    pub fn press(&mut self, press: Press, around: &Around) -> Did {
        if self.keyboard.is_some() {
            return self.on_keys(press, around);
        }
        if self.player.is_some() {
            return self.on_player(press, around);
        }
        self.zone = self.zone_now(around);
        if press == Press::Back {
            return self.back();
        }
        let before = self.zone;
        match self.zone {
            Zone::Footer => match press {
                Press::Left | Press::Right => {
                    self.section = if press == Press::Left { self.section.saturating_sub(1) } else { (self.section + 1).min(SECTIONS.len() - 1) };
                    self.back_to = None;
                    self.warm(around);
                }
                Press::Up => self.zone = if around.playing { Zone::Mini { button: false } } else { Zone::Content },
                // As a tap on the bar does: the section's own page, from its top.
                Press::Take => {
                    self.detail[self.section] = None;
                    (self.home_row, self.search_at, self.search_first, self.lib_at, self.lib_first) = (0, 0, 0, LibAt::Row(0), 0);
                    self.home_chip = None;
                    self.zone = Zone::Content;
                }
                _ => {}
            },
            // The small bar's three stops from left to right: the bar itself, the devices' sign, pause.
            Zone::Mini { .. } | Zone::MiniDevices => {
                let at: usize = match self.zone {
                    Zone::MiniDevices => 1,
                    Zone::Mini { button: true } => 2,
                    _ => 0,
                };
                let stop = |at: usize| match at {
                    0 => Zone::Mini { button: false },
                    1 => Zone::MiniDevices,
                    _ => Zone::Mini { button: true },
                };
                match (press, at) {
                    (Press::Left, _) => self.zone = stop(at.saturating_sub(1)),
                    (Press::Right, _) => self.zone = stop(at + 1),
                    (Press::Up, _) => self.zone = Zone::Content,
                    (Press::Down, _) => self.zone = Zone::Footer,
                    (Press::Take, 2) => return Did::Asked(Asked::Pause),
                    // The devices, on the one that plays; until Spotify has told of them, the page of what
                    // plays on its line of the device.
                    (Press::Take, 1) => self.player = Some(Player { row: 1, control: PAUSE, sub: Some(Sub::Devices(around.player.devices.iter().position(|device| device.active).unwrap_or(0))) }),
                    (Press::Take, _) => self.player = Some(Player { row: 0, control: PAUSE, sub: None }),
                    (Press::Back, _) => {}
                }
            }
            Zone::Content => {
                let (did, edge) = match (self.detail[self.section].is_some(), self.section) {
                    (true, _) => self.in_detail(press, around),
                    (false, HOME) => self.in_home(press, around),
                    (false, SEARCH) => self.in_search(press, around),
                    (false, _) => self.in_library(press, around),
                };
                match edge {
                    // Past the last thing of the page: what plays, then the foot.
                    Edge::Past => self.zone = if around.playing { Zone::Mini { button: false } } else { Zone::Footer },
                    // Over the first: the foot at once, however long the page is.
                    Edge::Over => self.zone = Zone::Footer,
                    Edge::Within => {}
                }
                return did;
            }
        }
        // A page with nothing in it is not entered: the highlight stays where it can be seen.
        if self.zone == Zone::Content && !self.has_content(around) {
            self.zone = before;
        }
        Did::Nothing
    }

    /// One level back: out of what was opened, back to where a tile led from, or out of the app.
    fn back(&mut self) -> Did {
        if self.detail[self.section].take().is_some() {
            self.zone = Zone::Content;
            return Did::Nothing;
        }
        match self.back_to.take() {
            Some(section) => {
                (self.section, self.zone) = (section, Zone::Content);
                Did::Nothing
            }
            None => Did::Leave,
        }
    }

    fn open(&mut self, card: &Entry, library: &Library) {
        let kind = kind_of(&card.uri);
        let source = if kind == Kind::Show { Source::Episodes(card.uri.clone()) } else { Source::Tracks(card.uri.clone()) };
        library.get(&source);
        // A show is opened to pick an episode; the rest to be played.
        self.detail[self.section] = Some(Detail { kind, head: card.clone(), source, at: 0, first: 0, button: (kind != Kind::Show).then_some(0) });
        self.zone = Zone::Content;
    }

    /// In something opened: Play and Shuffle, then its songs or episodes. Gives what was asked, and
    /// whether the press went past the last row.
    fn in_detail(&mut self, press: Press, around: &Around) -> (Did, Edge) {
        let Some(detail) = &mut self.detail[self.section] else {
            return (Did::Nothing, Edge::Within);
        };
        let listing = around.library.get(&detail.source);
        let count = listing.rows.len();
        let buttons = if detail.kind == Kind::Show { 0 } else { browse::BUTTONS };
        let mut edge = Edge::Within;
        match (press, detail.button) {
            (Press::Left, Some(button)) => detail.button = Some(button.saturating_sub(1)),
            (Press::Right, Some(button)) => detail.button = Some((button + 1).min(buttons.saturating_sub(1))),
            (Press::Down, Some(_)) if count > 0 => detail.button = None,
            (Press::Down, Some(_)) => edge = Edge::Past,
            (Press::Up, Some(_)) => edge = Edge::Over,
            (Press::Take, Some(0)) => {
                self.from = Some((detail.source.clone(), detail.head.title.clone()));
                return (Did::Asked(Asked::Play { uri: detail.head.uri.clone(), context: None, title: detail.head.title.clone() }), Edge::Within);
            }
            (Press::Take, Some(_)) => return (Did::Asked(Asked::Shuffle), Edge::Within),
            (Press::Up, None) if detail.at == 0 && buttons > 0 => detail.button = Some(0),
            (Press::Up, None) if detail.at == 0 => edge = Edge::Over,
            (Press::Up, None) => detail.at -= 1,
            (Press::Down, None) if detail.at + 1 >= count => edge = Edge::Past,
            (Press::Down, None) => detail.at += 1,
            (Press::Take, None) => {
                if let Some(row) = listing.rows.get(detail.at) {
                    self.from = Some((detail.source.clone(), detail.head.title.clone()));
                    return (Did::Asked(Asked::Play { uri: row.uri.clone(), context: Some(detail.head.uri.clone()), title: row.title.clone() }), Edge::Within);
                }
            }
            _ => {}
        }
        detail.at = detail.at.min(count.saturating_sub(1));
        detail.first = detail.first.clamp((detail.at + 1).saturating_sub(DETAIL_ROWS), detail.at);
        (Did::Nothing, edge)
    }

    fn in_home(&mut self, press: Press, around: &Around) -> (Did, Edge) {
        let rows = home_rows(around.library, self.home_filter);
        // On the kinds over the page, or on a page that has nothing of the kind chosen.
        if self.home_chip.is_some() || rows.is_empty() {
            let chip = self.home_chip.unwrap_or(self.home_filter).min(HOME_CHIPS.len() - 1);
            self.home_chip = Some(chip);
            match press {
                Press::Left => self.home_chip = Some(chip.saturating_sub(1)),
                Press::Right => self.home_chip = Some((chip + 1).min(HOME_CHIPS.len() - 1)),
                Press::Take => {
                    (self.home_filter, self.home_row) = (chip, 0);
                    self.home_columns.clear();
                    self.warm(around);
                }
                Press::Down if rows.is_empty() => return (Did::Nothing, Edge::Past),
                Press::Down => (self.home_chip, self.home_row) = (None, 0),
                Press::Up => return (Did::Nothing, Edge::Over),
                Press::Back => {}
            }
            return (Did::Nothing, Edge::Within);
        }
        self.home_columns.resize(rows.len(), 0);
        let row = self.home_row.min(rows.len() - 1);
        let last = |row: usize| rows[row].cards().len().saturating_sub(1);
        let column = self.home_columns[row].min(last(row));
        // From a row of tiles to the next the listener stays on their side; a shelf keeps its own place.
        let to = match press {
            Press::Up if row > 0 => Some(row - 1),
            Press::Down if row + 1 < rows.len() => Some(row + 1),
            _ => None,
        };
        self.home_row = to.unwrap_or(row);
        match (press, to) {
            (_, Some(to)) => {
                if let (HomeRow::Tiles(_), HomeRow::Tiles(_)) = (&rows[row], &rows[to]) {
                    self.home_columns[to] = column.min(last(to));
                }
            }
            (Press::Down, None) => return (Did::Nothing, Edge::Past),
            // Over the first row: the kinds.
            (Press::Up, None) => self.home_chip = Some(self.home_filter),
            (Press::Left, None) => self.home_columns[row] = column.saturating_sub(1),
            (Press::Right, None) => self.home_columns[row] = (column + 1).min(last(row)),
            (Press::Take, None) => {
                if let Some(card) = rows[row].cards().get(column) {
                    self.open(card, around.library);
                }
            }
            _ => {}
        }
        (Did::Nothing, Edge::Within)
    }

    /// The words that were looked for are kept, the last first.
    fn remember(&mut self) {
        let words = self.search.text.split_whitespace().collect::<Vec<_>>().join(" ");
        if !words.is_empty() {
            self.recent.retain(|known| *known != words);
            self.recent.insert(0, words);
            self.recent.truncate(RECENT_MOST);
        }
    }

    fn in_search(&mut self, press: Press, around: &Around) -> (Did, Edge) {
        let items = self.search_items(around.library);
        let at = self.search_at.min(items.len());
        if at == 0 {
            match press {
                Press::Take => self.keyboard = Some(FIRST_KEY),
                Press::Up => return (Did::Nothing, Edge::Over),
                Press::Down if items.is_empty() => return (Did::Nothing, Edge::Past),
                Press::Down => self.search_at = 1,
                _ => {}
            }
            return (Did::Nothing, Edge::Within);
        }
        let places = places(&items);
        let (row, column) = places[at - 1];
        let find = |row: usize, column: usize| places.iter().position(|place| *place == (row, column));
        match press {
            Press::Up if row == 0 => self.search_at = 0,
            Press::Up => self.search_at = find(row - 1, column).or(find(row - 1, 0)).map_or(0, |found| found + 1),
            Press::Down => match find(row + 1, column).or(find(row + 1, 0)) {
                Some(found) => self.search_at = found + 1,
                None => return (Did::Nothing, Edge::Past),
            },
            Press::Left if column > 0 => self.search_at = at - 1,
            Press::Right => self.search_at = find(row, column + 1).map_or(at, |found| found + 1),
            Press::Take => match items[at - 1].clone() {
                Item::Recent(words) => {
                    self.search.text = words;
                    (self.search_at, self.search_first) = (0, 0);
                }
                Item::Browse(0) => {
                    if let Some(uri) = around.library.liked_songs() {
                        self.open(&liked(uri), around.library);
                    }
                }
                // A kind of the library: Your Library, narrowed to it. Back returns here.
                Item::Browse(kind) => {
                    (self.back_to, self.section, self.filter, self.lib_at, self.lib_first) = (Some(SEARCH), LIBRARY, Some(kind - 1), LibAt::Row(0), 0);
                    self.detail[LIBRARY] = None;
                    self.warm(around);
                }
                Item::Hit(hit) => {
                    self.remember();
                    if hit.what == What::Song {
                        return (Did::Asked(Asked::Play { uri: hit.entry.uri, context: hit.inside, title: hit.entry.title }), Edge::Within);
                    }
                    self.open(&hit.entry, around.library);
                }
            },
            _ => {}
        }
        if self.search_at > 0 {
            self.search_first = self.search_first.clamp(self.search_at.saturating_sub(RESULT_ROWS), self.search_at - 1);
        }
        (Did::Nothing, Edge::Within)
    }

    fn in_library(&mut self, press: Press, around: &Around) -> (Did, Edge) {
        let rows = library_rows(self.filter, around.library);
        let at = match self.lib_at {
            LibAt::Row(row) if !rows.is_empty() => LibAt::Row(row.min(rows.len() - 1)),
            LibAt::Row(_) => LibAt::Chip(self.filter.unwrap_or(0)),
            LibAt::Chip(chip) => LibAt::Chip(chip.min(CHIPS.len() - 1)),
        };
        self.lib_at = at;
        match (at, press) {
            (LibAt::Chip(chip), Press::Left) => self.lib_at = LibAt::Chip(chip.saturating_sub(1)),
            (LibAt::Chip(chip), Press::Right) => self.lib_at = LibAt::Chip((chip + 1).min(CHIPS.len() - 1)),
            // A chip narrows the library to its kind; taken again, all of it is back.
            (LibAt::Chip(chip), Press::Take) => {
                self.filter = if self.filter == Some(chip) { None } else { Some(chip) };
                self.lib_first = 0;
                self.warm(around);
            }
            (LibAt::Chip(_), Press::Up) => return (Did::Nothing, Edge::Over),
            (LibAt::Chip(_), Press::Down) if rows.is_empty() => return (Did::Nothing, Edge::Past),
            (LibAt::Chip(_), Press::Down) => self.lib_at = LibAt::Row(self.lib_first.min(rows.len() - 1)),
            (LibAt::Row(0), Press::Up) => self.lib_at = LibAt::Chip(self.filter.unwrap_or(0)),
            (LibAt::Row(row), Press::Up) => self.lib_at = LibAt::Row(row - 1),
            (LibAt::Row(row), Press::Down) if row + 1 >= rows.len() => return (Did::Nothing, Edge::Past),
            (LibAt::Row(row), Press::Down) => self.lib_at = LibAt::Row(row + 1),
            (LibAt::Row(row), Press::Take) => self.open(&rows[row], around.library),
            _ => {}
        }
        if let LibAt::Row(row) = self.lib_at {
            self.lib_first = self.lib_first.clamp((row + 1).saturating_sub(LIBRARY_ROWS), row);
        }
        (Did::Nothing, Edge::Within)
    }

    /// The keyboard: the d-pad walks its keys, the button that takes types the one the listener is on,
    /// Back puts the keyboard away.
    fn on_keys(&mut self, press: Press, around: &Around) -> Did {
        let Some((row, column)) = self.keyboard else {
            return Did::Nothing;
        };
        let middle = |row: usize, column: usize| key_span(row, column)[0] + key_span(row, column)[1] / 2.0;
        // The key of another row that stands over or under this one. The rows are set half a key apart:
        // between two keys as near, Up takes the left one and Down the right one, so that Up and then
        // Down comes back to the key it began on.
        let away = |to: usize, key: usize| (middle(to, key) - middle(row, column)).abs();
        let nearest = |to: usize| {
            let keys = 0..caps(to).len();
            let pick = |a: &usize, b: &usize| away(to, *a).total_cmp(&away(to, *b));
            if to < row { keys.min_by(pick) } else { keys.rev().min_by(pick) }.unwrap_or(0)
        };
        match press {
            Press::Left => self.keyboard = Some((row, column.saturating_sub(1))),
            Press::Right => self.keyboard = Some((row, (column + 1).min(caps(row).len() - 1))),
            Press::Up if row > 0 => self.keyboard = Some((row - 1, nearest(row - 1))),
            Press::Down if row + 1 < KEYBOARD_ROWS => self.keyboard = Some((row + 1, nearest(row + 1))),
            Press::Take => {
                (self.search_at, self.search_first) = (0, 0);
                match caps(row)[column.min(caps(row).len() - 1)] {
                    Cap::Letter(letter) => drop(self.search.key(Typed::Letter(letter), around.library)),
                    Cap::Space => drop(self.search.key(Typed::Letter(' '), around.library)),
                    Cap::Delete => drop(self.search.key(Typed::Backspace, around.library)),
                    // Done: onto the first thing that was found, when there is one.
                    Cap::Done => {
                        self.keyboard = None;
                        self.search_at = usize::from(!self.search.text.trim().is_empty() && !self.search_items(around.library).is_empty());
                    }
                }
            }
            Press::Back => self.keyboard = None,
            _ => {}
        }
        Did::Nothing
    }

    /// The page of what plays: its five buttons, the line of the device, the line of what comes next;
    /// and the pages those two open.
    fn on_player(&mut self, press: Press, around: &Around) -> Did {
        let sub = self.sub(around);
        let (devices, queue) = (around.player.devices.len(), around.player.queue.len());
        let Some(mut player) = self.player else {
            return Did::Nothing;
        };
        player.sub = sub;
        let mut did = Did::Nothing;
        let mut closed = false;
        match (player.sub, press) {
            (Some(_), Press::Back) => player.sub = None,
            (Some(Sub::Devices(at)), Press::Up) => player.sub = Some(Sub::Devices(at.saturating_sub(1))),
            (Some(Sub::Devices(at)), Press::Down) => player.sub = Some(Sub::Devices((at + 1).min(devices - 1))),
            (Some(Sub::Devices(at)), Press::Take) => did = Did::Asked(Asked::Device(at)),
            (Some(Sub::Queue(at)), Press::Up) => player.sub = Some(Sub::Queue(at.saturating_sub(1))),
            (Some(Sub::Queue(at)), Press::Down) => player.sub = Some(Sub::Queue((at + 1).min(queue - 1))),
            // The first of what comes next is one skip away; the rest is to look at.
            (Some(Sub::Queue(0)), Press::Take) => did = Did::Skip(true),
            (Some(_), _) => {}
            (None, Press::Back) => closed = true,
            (None, _) => {
                let rows = if queue > 0 { 3 } else { 2 };
                let row = player.row.min(rows - 1);
                player.row = row;
                match (row, press) {
                    (0, Press::Left) => player.control = player.control.saturating_sub(1),
                    (0, Press::Right) => player.control = (player.control + 1).min(CONTROLS - 1),
                    (0, Press::Take) => {
                        did = match player.control {
                            0 => Did::Asked(Asked::Chip(modes::SHUFFLE)),
                            1 => Did::Skip(false),
                            PAUSE => Did::Asked(Asked::Pause),
                            3 => Did::Skip(true),
                            _ => Did::Asked(Asked::Chip(modes::REPEAT)),
                        }
                    }
                    (_, Press::Up) => player.row = row.saturating_sub(1),
                    (_, Press::Down) => player.row = (row + 1).min(rows - 1),
                    // The devices open on the one that plays.
                    (1, Press::Take) if devices > 0 => player.sub = Some(Sub::Devices(around.player.devices.iter().position(|device| device.active).unwrap_or(0))),
                    (2, Press::Take) => player.sub = Some(Sub::Queue(0)),
                    _ => {}
                }
            }
        }
        self.player = (!closed).then_some(player);
        did
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::devices::Device;
    use crate::search::Found;
    use Press::{Back, Down, Left, Right, Take, Up};

    fn entries(kind: &str, count: usize) -> Vec<Entry> {
        (0..count).map(|number| Entry { title: format!("{kind} {number}"), by: "someone".into(), uri: format!("spotify:{kind}:{number}"), ..Entry::default() }).collect()
    }

    /// A library with something of every kind: 10 played lately, 7 playlists (the third with 30 songs), 3
    /// albums, 2 shows (the first with 3 episodes) and liked songs.
    fn library() -> Library {
        Library::with(&[
            (Source::Recent, entries("album", 10)),
            (Source::Playlists, entries("playlist", 7)),
            (Source::Albums, entries("album", 3)),
            (Source::Shows, entries("show", 2)),
            (Source::Tracks("spotify:playlist:2".into()), entries("track", 30)),
            (Source::Tracks("spotify:album:0".into()), entries("track", 4)),
            (Source::Episodes("spotify:show:0".into()), entries("episode", 3)),
            (Source::Tracks("spotify:user:me:collection".into()), entries("track", 12)),
        ])
    }

    fn player() -> View {
        let device = |name: &str, active: bool| Device { id: name.into(), name: name.into(), kind: "Speaker".into(), active, restricted: false, ours: active };
        View { devices: vec![device("Car", true), device("Kitchen", false), device("Phone", false)], devices_known: true, queue: entries("track", 4), queue_known: true, ..View::default() }
    }

    fn go(app: &mut App, around: &Around, presses: &[Press]) -> Did {
        presses.iter().fold(Did::Nothing, |_, press| app.press(*press, around))
    }

    /// The same press until the highlight is in `zone`; the count of presses it took.
    fn until(app: &mut App, around: &Around, press: Press, zone: Zone) -> usize {
        (0..500).find(|_| app.zone_now(around) == zone || app.press(press, around) == Did::Leave).expect("never came there")
    }

    #[test]
    fn it_opens_on_home_and_every_section_is_reached_from_the_foot() {
        let (library, player) = (library(), player());
        let around = Around { library: &library, player: &player, playing: true };
        let mut app = App::default();
        assert_eq!((app.section, app.focus(&around)), (HOME, Focus::Card { row: 0, column: 0 }));
        // Down the page: four rows of tiles, the shelves, then what plays, then the foot.
        let rows = home_rows(&library, 0);
        assert_eq!(rows.len(), 4 + 4);
        assert_eq!(until(&mut app, &around, Down, Zone::Mini { button: false }), rows.len());
        assert_eq!(go(&mut app, &around, &[Down]), Did::Nothing);
        assert_eq!(app.focus(&around), Focus::Footer(HOME));
        // Left and Right on the foot change the section, and stop at its ends.
        go(&mut app, &around, &[Left, Right]);
        assert_eq!(app.focus(&around), Focus::Footer(SEARCH));
        go(&mut app, &around, &[Right, Right]);
        assert_eq!(app.focus(&around), Focus::Footer(LIBRARY));
        // Up: what plays, then the section's page; Down again: the same way back.
        go(&mut app, &around, &[Up]);
        assert_eq!(app.focus(&around), Focus::Mini { button: false });
        go(&mut app, &around, &[Up]);
        assert_eq!(app.focus(&around), Focus::Row(0));
        // The button that takes, on the foot, enters the section at its top.
        go(&mut app, &around, &[Up, Down, Down, Down]);
        assert_eq!(until(&mut app, &around, Down, Zone::Footer), 10 + 2);
        go(&mut app, &around, &[Left, Take]);
        assert_eq!((app.section, app.focus(&around)), (SEARCH, Focus::Field));
        // Up from the first thing of a page is the short way to the foot: from Search's field, Home's first
        // tiles, the library's chips, and the buttons or first row of something opened.
        go(&mut app, &around, &[Up]);
        assert_eq!(app.focus(&around), Focus::Footer(SEARCH));
        go(&mut app, &around, &[Left, Take, Down, Up, Up]);
        assert_eq!(app.focus(&around), Focus::HomeChip(0));
        go(&mut app, &around, &[Up]);
        assert_eq!(app.focus(&around), Focus::Footer(HOME));
        go(&mut app, &around, &[Right, Right, Take, Up, Up]);
        assert_eq!(app.focus(&around), Focus::Footer(LIBRARY));
        go(&mut app, &around, &[Take, Take, Up]);
        assert_eq!((app.detail[LIBRARY].is_some(), app.focus(&around)), (true, Focus::Footer(LIBRARY)));
        go(&mut app, &around, &[Up, Up, Back, Down, Down, Down, Down, Down, Down, Down, Down, Down, Down, Down, Take, Up]);
        assert_eq!((app.detail[LIBRARY].as_ref().map(|detail| detail.kind), app.focus(&around)), (Some(Kind::Show), Focus::Footer(LIBRARY)));
        // Back from the foot closes what was opened and puts the highlight back on its row.
        go(&mut app, &around, &[Back]);
        assert_eq!(app.focus(&around), Focus::Row(11));
        until(&mut app, &around, Down, Zone::Footer);
        go(&mut app, &around, &[Left, Take]);
        assert_eq!((app.section, app.focus(&around)), (SEARCH, Focus::Field));
        // Back from a section's own page leaves the app, wherever the highlight is.
        assert_eq!(go(&mut app, &around, &[Back]), Did::Leave);
        go(&mut app, &around, &[Down, Down, Down, Down, Down]);
        assert_eq!((app.zone_now(&around), go(&mut app, &around, &[Back])), (Zone::Footer, Did::Leave));
    }

    #[test]
    fn with_nothing_playing_there_is_no_small_bar_on_the_way() {
        let (library, player) = (library(), View::default());
        let around = Around { library: &library, player: &player, playing: false };
        let mut app = App::default();
        assert_eq!(until(&mut app, &around, Down, Zone::Footer), 8);
        go(&mut app, &around, &[Up]);
        assert_eq!(app.focus(&around), Focus::Card { row: 7, column: 0 });
        // What stopped playing while the highlight was on its bar: the highlight is on the foot.
        let playing = Around { playing: true, ..around };
        go(&mut app, &playing, &[Down]);
        assert_eq!((app.focus(&playing), app.focus(&around)), (Focus::Mini { button: false }, Focus::Footer(HOME)));
        // A library that is not there yet: the highlight is on the foot, and Up does not lose it.
        let empty = Library::with(&[]);
        let nothing = Around { library: &empty, player: &player, playing: false };
        let mut app = App::default();
        assert_eq!(app.focus(&nothing), Focus::Footer(HOME));
        go(&mut app, &nothing, &[Up, Up, Take]);
        assert_eq!(app.focus(&nothing), Focus::Footer(HOME));
        go(&mut app, &nothing, &[Right, Up]);
        assert_eq!(app.focus(&nothing), Focus::Field);
        // Search still has its tiles for the kinds; past them the foot, and Your Library's chips are there to be on.
        assert_eq!(until(&mut app, &nothing, Down, Zone::Footer), 3);
        go(&mut app, &nothing, &[Right, Up]);
        assert_eq!((app.section, app.focus(&nothing)), (LIBRARY, Focus::Chip(0)));
    }

    #[test]
    fn home_is_walked_down_its_rows_and_sideways_along_a_shelf() {
        let (library, player) = (library(), player());
        let around = Around { library: &library, player: &player, playing: true };
        let mut app = App::default();
        // Tiles: two to a row; the side is kept from row to row.
        go(&mut app, &around, &[Right, Right, Down]);
        assert_eq!(app.focus(&around), Focus::Card { row: 1, column: 1 });
        go(&mut app, &around, &[Left, Left, Down, Down, Down]);
        // The first shelf holds what was played before the tiles: two of the ten.
        assert_eq!((app.focus(&around), &home_rows(&library, 0)[4]), (Focus::Card { row: 4, column: 0 }, &HomeRow::Shelf("Recently played", entries("album", 10)[8..].to_vec())));
        go(&mut app, &around, &[Down]);
        for _ in 0..9 {
            go(&mut app, &around, &[Right]);
        }
        // "Your playlists": the liked songs and five playlists; Right stops at the last.
        assert_eq!(app.focus(&around), Focus::Card { row: 5, column: 5 });
        // A shelf keeps its place while the listener is elsewhere.
        go(&mut app, &around, &[Down, Right, Up]);
        assert_eq!(app.focus(&around), Focus::Card { row: 5, column: 5 });
        // Its first cover is the liked songs: opened, with Play and Shuffle.
        for _ in 0..9 {
            go(&mut app, &around, &[Left]);
        }
        go(&mut app, &around, &[Take]);
        assert_eq!((app.detail[HOME].as_ref().map(|detail| detail.kind), app.focus(&around)), (Some(Kind::Liked), Focus::Button(0)));
        assert_eq!(go(&mut app, &around, &[Back]), Did::Nothing);
        assert_eq!((app.focus(&around), go(&mut app, &around, &[Back])), (Focus::Card { row: 5, column: 0 }, Did::Leave));
    }

    #[test]
    fn the_library_is_narrowed_by_its_chips_and_a_playlist_is_opened_and_played() {
        let (library, player) = (library(), player());
        let around = Around { library: &library, player: &player, playing: true };
        let mut app = App { section: LIBRARY, ..App::default() };
        let all = library_rows(None, &library);
        assert_eq!((all.len(), all[0].title.as_str(), all[1].title.as_str(), all[8].title.as_str()), (1 + 7 + 3 + 2, LIKED, "playlist 0", "album 0"));
        assert_eq!((library_rows(Some(0), &library).len(), library_rows(Some(1), &library).len(), library_rows(Some(2), &library).len()), (8, 3, 2));
        // Up from the first row: the chips. The second one narrows to albums; taken again, all is back.
        go(&mut app, &around, &[Up, Right, Take]);
        assert_eq!((app.filter, app.focus(&around)), (Some(1), Focus::Chip(1)));
        go(&mut app, &around, &[Down, Down, Down, Down]);
        assert_eq!(app.focus(&around), Focus::Mini { button: false });
        go(&mut app, &around, &[Up, Up, Up, Up]);
        assert_eq!(app.focus(&around), Focus::Chip(1));
        go(&mut app, &around, &[Take, Down]);
        assert_eq!((app.filter, app.focus(&around)), (None, Focus::Row(0)));
        // A long list is kept in view.
        for _ in 0..9 {
            go(&mut app, &around, &[Down]);
        }
        assert_eq!((app.focus(&around), app.lib_first), (Focus::Row(9), 4));
        for _ in 0..6 {
            go(&mut app, &around, &[Up]);
        }
        assert_eq!((app.focus(&around), app.lib_first), (Focus::Row(3), 3));
        // The third playlist, opened: Play, Shuffle, then its songs, each played inside it.
        assert_eq!(go(&mut app, &around, &[Take]), Did::Nothing);
        assert_eq!(go(&mut app, &around, &[Take]), Did::Asked(Asked::Play { uri: "spotify:playlist:2".into(), context: None, title: "playlist 2".into() }));
        assert_eq!(go(&mut app, &around, &[Right, Take]), Did::Asked(Asked::Shuffle));
        for _ in 0..8 {
            go(&mut app, &around, &[Down]);
        }
        assert_eq!((app.focus(&around), app.detail[LIBRARY].as_ref().map(|detail| detail.first)), (Focus::Track(7), Some(3)));
        assert_eq!(go(&mut app, &around, &[Take]), Did::Asked(Asked::Play { uri: "spotify:track:7".into(), context: Some("spotify:playlist:2".into()), title: "track 7".into() }));
        // Down past its last song: what plays, the foot; and Up comes back to that song.
        assert_eq!(until(&mut app, &around, Down, Zone::Footer), 22 + 2);
        go(&mut app, &around, &[Up, Up]);
        assert_eq!(app.focus(&around), Focus::Track(29));
        // Back: out of the playlist, onto the row it was opened from; then out of the app.
        assert_eq!(go(&mut app, &around, &[Back]), Did::Nothing);
        assert_eq!((app.focus(&around), go(&mut app, &around, &[Back])), (Focus::Row(3), Did::Leave));
        // A show opens on its episodes, with no buttons over them.
        let mut app = App { section: LIBRARY, filter: Some(2), ..App::default() };
        go(&mut app, &around, &[Take, Down]);
        assert_eq!(app.focus(&around), Focus::Track(1));
        assert_eq!(go(&mut app, &around, &[Take]), Did::Asked(Asked::Play { uri: "spotify:episode:1".into(), context: Some("spotify:show:0".into()), title: "episode 1".into() }));
    }

    #[test]
    fn the_keyboard_types_and_deletes_and_what_is_found_is_played_or_opened() {
        let (library, player) = (library(), player());
        let around = Around { library: &library, player: &player, playing: true };
        let mut app = App { section: SEARCH, ..App::default() };
        // Before anything is typed: a tile for the liked songs and each kind of the library.
        assert_eq!(app.search_items(&library), (0..4).map(Item::Browse).collect::<Vec<_>>());
        assert_eq!(go(&mut app, &around, &[Take]), Did::Nothing);
        assert_eq!((app.focus(&around), caps(2)[4]), (Focus::Key(2, 4), Cap::Letter('g')));
        // Up and then Down comes back to the same key, from every key of the letters' rows.
        for (row, column) in (1..3).flat_map(|row| (0..caps(row).len()).map(move |column| (row, column))) {
            app.keyboard = Some((row, column));
            go(&mut app, &around, &[Up, Down]);
            assert_eq!(app.keyboard, Some((row, column)));
        }
        app.keyboard = Some((2, 4));
        // The d-pad walks the keys: up to "t", left to "r"; it stops at the keyboard's edges.
        go(&mut app, &around, &[Up, Left, Take]);
        go(&mut app, &around, &[Left, Left, Left, Left, Left, Take, Up, Up, Up, Take]);
        assert_eq!((app.search.text.as_str(), app.focus(&around)), ("rq1", Focus::Key(0, 0)));
        // Down to the last letters' row and right to its end: the key that takes a letter away.
        go(&mut app, &around, &[Down, Down, Down]);
        for _ in 0..12 {
            go(&mut app, &around, &[Right]);
        }
        assert_eq!(caps(3)[7], Cap::Delete);
        go(&mut app, &around, &[Take, Take]);
        assert_eq!((app.focus(&around), app.search.text.as_str()), (Focus::Key(3, 7), "r"));
        // Under it: Done; left of that the space, which is not typed twice in a row.
        go(&mut app, &around, &[Down]);
        assert_eq!((app.focus(&around), caps(4)[1]), (Focus::Key(4, 1), Cap::Done));
        go(&mut app, &around, &[Left, Take, Take, Up, Take]);
        assert_eq!(app.search.text, "r c");
        for _ in 0..5 {
            go(&mut app, &around, &[Down]);
        }
        go(&mut app, &around, &[Right, Up, Take, Take, Take, Take, Take]);
        assert_eq!((app.search.text.as_str(), app.focus(&around)), ("", Focus::Key(3, 7)));
        // Back puts the keyboard away and leaves nothing else: the highlight is on the field.
        assert_eq!(go(&mut app, &around, &[Back]), Did::Nothing);
        assert_eq!((app.keyboard, app.focus(&around)), (None, Focus::Field));

        // Words typed, and what Spotify found for them: Done goes onto the first of it.
        go(&mut app, &around, &[Take, Take, Take]);
        assert_eq!(app.search.text, "gg");
        let hit = |what, kind: &str, inside: Option<&str>| Hit { what, entry: entries(kind, 1).remove(0), inside: inside.map(str::to_string) };
        let found = Found { kinds: [vec![hit(What::Song, "track", Some("spotify:album:0")), hit(What::Song, "track", None)], vec![hit(What::Album, "album", None)], vec![], vec![hit(What::Show, "show", None)]] };
        app.search.answer("gg", Ok(found));
        go(&mut app, &around, &[Down, Down, Right, Take]);
        assert_eq!((app.keyboard, app.focus(&around)), (None, Focus::Item(0)));
        // The best of each kind first: a song, the album, the show, then the second song.
        let items = app.search_items(&library);
        assert_eq!(items.iter().map(|item| matches!(item, Item::Hit(hit) if hit.what == What::Song)).collect::<Vec<_>>(), [true, false, false, true]);
        // A song is played inside its album; an album is opened.
        assert_eq!(go(&mut app, &around, &[Take]), Did::Asked(Asked::Play { uri: "spotify:track:0".into(), context: Some("spotify:album:0".into()), title: "track 0".into() }));
        go(&mut app, &around, &[Down, Take]);
        assert_eq!((app.detail[SEARCH].as_ref().map(|detail| detail.kind), app.focus(&around)), (Some(Kind::Album), Focus::Button(0)));
        // Back: the results again, on the album; Up twice: the field.
        go(&mut app, &around, &[Back]);
        assert_eq!(app.focus(&around), Focus::Item(1));
        go(&mut app, &around, &[Up, Up]);
        assert_eq!(app.focus(&around), Focus::Field);
        // The words are kept: with the field emptied they stand under it, to be looked for again.
        go(&mut app, &around, &[Take, Down, Right, Right, Right, Take, Take, Back]);
        assert_eq!((app.search.text.as_str(), app.search_items(&library)[0].clone()), ("", Item::Recent("gg".into())));
        go(&mut app, &around, &[Down, Take]);
        assert_eq!((app.search.text.as_str(), app.focus(&around)), ("gg", Focus::Field));
    }

    #[test]
    fn a_tile_of_search_leads_into_the_library_and_back_returns() {
        let (library, player) = (library(), player());
        let around = Around { library: &library, player: &player, playing: false };
        let mut app = App { section: SEARCH, ..App::default() };
        // The tiles stand two to a row.
        go(&mut app, &around, &[Down, Right, Down, Left]);
        assert_eq!((app.focus(&around), app.search_items(&library)[2].clone()), (Focus::Item(2), Item::Browse(2)));
        go(&mut app, &around, &[Take]);
        assert_eq!((app.section, app.filter, app.focus(&around)), (LIBRARY, Some(1), Focus::Row(0)));
        assert_eq!(go(&mut app, &around, &[Back]), Did::Nothing);
        assert_eq!((app.section, app.focus(&around), go(&mut app, &around, &[Back])), (SEARCH, Focus::Item(2), Did::Leave));
        // The first tile opens the liked songs where the listener is.
        go(&mut app, &around, &[Up, Take]);
        assert_eq!((app.section, app.detail[SEARCH].as_ref().map(|detail| detail.kind)), (SEARCH, Some(Kind::Liked)));
        // Past the last tile: the foot (nothing plays).
        go(&mut app, &around, &[Back, Down, Down]);
        assert_eq!(app.focus(&around), Focus::Footer(SEARCH));
    }

    #[test]
    fn what_plays_opens_from_its_bar_with_its_buttons_devices_and_queue() {
        let (library, player) = (library(), player());
        let around = Around { library: &library, player: &player, playing: true };
        let mut app = App::default();
        until(&mut app, &around, Down, Zone::Mini { button: false });
        // The bar's own button pauses; the bar opens the page.
        assert_eq!(go(&mut app, &around, &[Right, Right, Take]), Did::Asked(Asked::Pause));
        assert_eq!(go(&mut app, &around, &[Left, Left, Take]), Did::Nothing);
        assert_eq!(app.focus(&around), Focus::Control(PAUSE));
        assert_eq!(go(&mut app, &around, &[Take]), Did::Asked(Asked::Pause));
        assert_eq!(go(&mut app, &around, &[Right, Take]), Did::Skip(true));
        assert_eq!(go(&mut app, &around, &[Right, Right, Take]), Did::Asked(Asked::Chip(modes::REPEAT)));
        assert_eq!(go(&mut app, &around, &[Left, Left, Left, Take]), Did::Skip(false));
        assert_eq!(go(&mut app, &around, &[Left, Left, Take]), Did::Asked(Asked::Chip(modes::SHUFFLE)));
        // Under the buttons: the device, then what comes next.
        go(&mut app, &around, &[Down]);
        assert_eq!((app.focus(&around), go(&mut app, &around, &[Take])), (Focus::DeviceLine, Did::Nothing));
        assert_eq!(app.focus(&around), Focus::Device(0));
        assert_eq!(go(&mut app, &around, &[Down, Down, Down, Take]), Did::Asked(Asked::Device(2)));
        assert_eq!(go(&mut app, &around, &[Back]), Did::Nothing);
        go(&mut app, &around, &[Down, Down]);
        assert_eq!((app.focus(&around), go(&mut app, &around, &[Take])), (Focus::NextLine, Did::Nothing));
        assert_eq!((app.focus(&around), go(&mut app, &around, &[Take])), (Focus::Queued(0), Did::Skip(true)));
        assert_eq!(go(&mut app, &around, &[Down, Take]), Did::Nothing);
        // Back: the queue, the page, and the highlight is on the bar again; once more leaves the app.
        assert_eq!(go(&mut app, &around, &[Back, Back]), Did::Nothing);
        assert_eq!((app.player, app.focus(&around), go(&mut app, &around, &[Back])), (None, Focus::Mini { button: false }, Did::Leave));
        // With no devices and nothing queued those lines open nothing, and the highlight stays in view.
        let bare = View::default();
        let around = Around { library: &library, player: &bare, playing: true };
        let mut app = App { player: Some(Player { row: 0, control: PAUSE, sub: None }), ..App::default() };
        go(&mut app, &around, &[Down, Down, Down, Take]);
        assert_eq!(app.focus(&around), Focus::DeviceLine);
    }

    #[test]
    fn a_long_press_on_a_song_queues_it_and_a_short_one_plays_it() {
        let (library, player) = (library(), player());
        let around = Around { library: &library, player: &player, playing: true };
        let mut app = App { section: LIBRARY, ..App::default() };
        let start = Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);
        // On a row of the library the button takes the moment it goes down, and once.
        go(&mut app, &around, &[Down, Down, Down]);
        assert_eq!(app.take_button(true, at(0), &around), Did::Nothing);
        assert!(app.detail[LIBRARY].is_some());
        assert_eq!((app.take_button(true, at(700), &around), app.take_button(false, at(800), &around)), (Did::Nothing, Did::Nothing));
        // On Play as well.
        assert!(matches!(app.take_button(true, at(1000), &around), Did::Asked(Asked::Play { context: None, .. })));
        app.take_button(false, at(1100), &around);
        // On a song it waits: let go soon, the song is played inside the playlist.
        go(&mut app, &around, &[Down, Down]);
        assert_eq!(app.on_song(&around).map(|song| song.uri), Some("spotify:track:1".into()));
        assert_eq!((app.take_button(true, at(2000), &around), app.take_button(true, at(2300), &around)), (Did::Nothing, Did::Nothing));
        assert_eq!(app.take_button(false, at(2350), &around), Did::Asked(Asked::Play { uri: "spotify:track:1".into(), context: Some("spotify:playlist:2".into()), title: "track 1".into() }));
        // Kept down: queued once, and nothing more when it is let go.
        assert_eq!((app.take_button(true, at(3000), &around), app.take_button(true, at(3590), &around)), (Did::Nothing, Did::Nothing));
        assert_eq!(app.take_button(true, at(3600), &around), Did::Queue(entries("track", 2).remove(1)));
        assert_eq!((app.take_button(true, at(4500), &around), app.take_button(false, at(4600), &around), app.take_button(false, at(4700), &around)), (Did::Nothing, Did::Nothing, Did::Nothing));
        // A song that was found is queued the same way; an album that was found is not.
        let mut app = App { section: SEARCH, search_at: 1, ..App::default() };
        app.search.text = "tr".into();
        let hit = |what, kind: &str| Hit { what, entry: entries(kind, 1).remove(0), inside: None };
        app.search.answer("tr", Ok(Found { kinds: [vec![hit(What::Song, "track")], vec![hit(What::Album, "album")], vec![], vec![]] }));
        app.take_button(true, at(0), &around);
        assert_eq!(app.take_button(true, at(600), &around), Did::Queue(entries("track", 1).remove(0)));
        app.take_button(false, at(700), &around);
        go(&mut app, &around, &[Down]);
        assert_eq!((app.on_song(&around), app.take_button(true, at(1000), &around)), (None, Did::Nothing));
        assert!(app.detail[SEARCH].is_some());
    }

    /// Whatever is pressed, in whatever order: the highlight is on something that is there, Back gets out
    /// of the app in a few presses, and without Back the foot is reached by Down alone (the keyboard by
    /// its Done key, the page of what plays only by Back).
    #[test]
    fn no_run_of_presses_loses_the_highlight_or_ends_somewhere_without_a_way_out() {
        let (library, player) = (library(), player());
        let bare = View::default();
        let mut seed = 0x2545_F491u32;
        let mut next = |of: u32| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 16) % of
        };
        let presses = [Up, Down, Left, Right, Take, Take, Down, Right];
        let mut app = App::default();
        let mut seen = std::collections::HashSet::new();
        for step in 0..30_000 {
            let around = Around { library: &library, player: if step % 2000 < 1500 { &player } else { &bare }, playing: step % 3000 < 2200 };
            let press = if next(40) == 0 { Back } else { presses[next(presses.len() as u32) as usize] };
            if app.press(press, &around) == Did::Leave {
                app.opened();
            }
            // What the highlight is on is there.
            let focus = app.focus(&around);
            let there = match &focus {
                Focus::Footer(section) => *section < SECTIONS.len(),
                Focus::Mini { .. } | Focus::MiniDevices => around.playing,
                Focus::HomeChip(chip) => *chip < HOME_CHIPS.len() && app.section == HOME,
                Focus::Key(row, column) => *column < caps(*row).len(),
                Focus::Control(control) => *control < CONTROLS,
                Focus::DeviceLine => app.player.is_some(),
                Focus::NextLine => !around.player.queue.is_empty(),
                Focus::Device(at) => *at < around.player.devices.len(),
                Focus::Queued(at) => *at < around.player.queue.len(),
                Focus::Card { row, column } => home_rows(&library, app.home_filter).get(*row).is_some_and(|row| *column < row.cards().len()),
                Focus::Field => app.section == SEARCH,
                Focus::Item(at) => *at < app.search_items(&library).len(),
                Focus::Chip(chip) => *chip < CHIPS.len() && app.section == LIBRARY,
                Focus::Row(row) => *row < library_rows(app.filter, &library).len(),
                Focus::Button(button) => *button < browse::BUTTONS && app.detail[app.section].is_some(),
                Focus::Track(at) => app.detail[app.section].as_ref().is_some_and(|detail| *at < library.get(&detail.source).rows.len()),
            };
            assert!(there, "step {step}: {focus:?} is not there ({})", app.place(&around));
            seen.insert(std::mem::discriminant(&focus));
            if step % 97 == 0 {
                // Down alone reaches the foot from any page; the keyboard is left by its Done key first.
                if app.keyboard.is_some() {
                    go(&mut app, &around, &[Down, Down, Down, Down, Right, Take]);
                    assert_eq!(app.keyboard, None);
                }
                if app.player.is_none() {
                    until(&mut app, &around, Down, Zone::Footer);
                    for section in [HOME, SEARCH, LIBRARY] {
                        go(&mut app, &around, &[Left, Left]);
                        for _ in 0..section {
                            go(&mut app, &around, &[Right]);
                        }
                        assert_eq!(app.focus(&around), Focus::Footer(section));
                    }
                }
            }
            if step % 61 == 0 {
                // Back gets out: the keyboard, a page over what plays, what plays, something opened, a
                // section come to from a tile, and then the app.
                let out = (0..6).position(|_| app.press(Back, &around) == Did::Leave);
                assert!(out.is_some(), "step {step}: Back does not get out of {}", app.place(&around));
                app.opened();
                assert_eq!((app.section, app.keyboard, app.player), (HOME, None, None));
            }
        }
        // The run came to every kind of thing the highlight can be on.
        assert_eq!(seen.len(), 17);
    }

    #[test]
    fn home_is_narrowed_by_the_kinds_over_it() {
        let (library, player) = (library(), player());
        let around = Around { library: &library, player: &player, playing: true };
        let mut app = App::default();
        // Up from the first tiles: the kinds; Left and Right walk them and stop at the ends.
        go(&mut app, &around, &[Up]);
        assert_eq!(app.focus(&around), Focus::HomeChip(0));
        go(&mut app, &around, &[Left, Right, Right, Right]);
        assert_eq!((app.focus(&around), app.home_filter), (Focus::HomeChip(2), 0));
        // Podcasts: the shows alone.
        go(&mut app, &around, &[Take]);
        let rows = home_rows(&library, 2);
        assert_eq!((app.home_filter, rows.len(), rows[0].cards().len()), (2, 1, 2));
        assert!(rows.iter().flat_map(|row| row.cards()).all(|card| card.uri.contains(":show:")));
        go(&mut app, &around, &[Down]);
        assert_eq!(app.focus(&around), Focus::Card { row: 0, column: 0 });
        go(&mut app, &around, &[Take]);
        assert_eq!(app.detail[HOME].as_ref().map(|detail| detail.kind), Some(Kind::Show));
        // Back to the page, up to the kinds; Music: everything but the shows.
        go(&mut app, &around, &[Back, Up, Left, Take]);
        let rows = home_rows(&library, 1);
        assert_eq!((app.home_filter, rows.len(), home_rows(&library, 0).len()), (1, 7, 8));
        assert!(rows.iter().flat_map(|row| row.cards()).all(|card| !card.uri.contains(":show:")));
        // Down all the way: its rows, what plays, the foot. Up from the kinds: the foot at once.
        assert_eq!(until(&mut app, &around, Down, Zone::Footer), 1 + 7 + 1);
        go(&mut app, &around, &[Take, Up]);
        assert_eq!(app.focus(&around), Focus::HomeChip(1));
        go(&mut app, &around, &[Up]);
        assert_eq!(app.focus(&around), Focus::Footer(HOME));
        // A kind the library has nothing of: the highlight stays on the kinds, and Down still leads on.
        let bare = Library::with(&[(Source::Playlists, entries("playlist", 3))]);
        let around = Around { library: &bare, player: &player, playing: false };
        let mut app = App::default();
        go(&mut app, &around, &[Up, Right, Right, Take, Down]);
        assert_eq!((home_rows(&bare, 2).len(), app.focus(&around)), (0, Focus::Footer(HOME)));
        go(&mut app, &around, &[Up]);
        assert_eq!(app.focus(&around), Focus::HomeChip(2));
        assert_eq!(go(&mut app, &around, &[Left, Left, Take, Down, Back]), Did::Leave);
    }

    #[test]
    fn the_small_bar_has_three_stops_and_its_devices_sign_opens_the_devices() {
        let (library, player) = (library(), player());
        let around = Around { library: &library, player: &player, playing: true };
        let mut app = App::default();
        until(&mut app, &around, Down, Zone::Mini { button: false });
        go(&mut app, &around, &[Right]);
        assert_eq!(app.focus(&around), Focus::MiniDevices);
        go(&mut app, &around, &[Right, Right]);
        assert_eq!(app.focus(&around), Focus::Mini { button: true });
        go(&mut app, &around, &[Left]);
        assert_eq!((app.focus(&around), go(&mut app, &around, &[Take])), (Focus::MiniDevices, Did::Nothing));
        // The devices, on the one that plays; one of them taken; Back twice: the bar again.
        assert_eq!(app.focus(&around), Focus::Device(0));
        assert_eq!(go(&mut app, &around, &[Down, Take]), Did::Asked(Asked::Device(1)));
        go(&mut app, &around, &[Back]);
        assert_eq!(app.focus(&around), Focus::DeviceLine);
        go(&mut app, &around, &[Back]);
        assert_eq!((app.focus(&around), go(&mut app, &around, &[Down])), (Focus::MiniDevices, Did::Nothing));
        assert_eq!(app.focus(&around), Focus::Footer(HOME));
        // Before Spotify has told of any device the page of what plays opens instead, on its line of the device.
        let bare = View::default();
        let around = Around { library: &library, player: &bare, playing: true };
        let mut app = App { zone: Zone::MiniDevices, ..App::default() };
        go(&mut app, &around, &[Take]);
        assert_eq!(app.focus(&around), Focus::DeviceLine);
    }

    #[test]
    fn what_was_started_here_is_named_while_one_of_its_songs_plays() {
        let (library, player) = (library(), player());
        let around = Around { library: &library, player: &player, playing: true };
        let mut app = App { section: LIBRARY, ..App::default() };
        assert_eq!(app.playing_from("spotify:track:3", &library), None);
        go(&mut app, &around, &[Down, Down, Down, Take, Take]);
        assert_eq!(app.playing_from("spotify:track:3", &library), Some("playlist 2".into()));
        assert_eq!(app.playing_from("spotify:track:99", &library), None);
        // It is kept when the app is opened anew: what plays goes on.
        app.opened();
        assert_eq!(app.playing_from("spotify:track:29", &library), Some("playlist 2".into()));
    }

    #[test]
    fn the_keyboard_has_every_letter_and_digit_and_its_keys_fit_the_page() {
        let all: String = (0..KEYBOARD_ROWS).flat_map(caps).filter_map(|cap| if let Cap::Letter(letter) = cap { Some(letter) } else { None }).collect();
        for letter in ('a'..='z').chain('0'..='9') {
            assert!(all.contains(letter), "{letter}");
        }
        for row in 0..KEYBOARD_ROWS {
            let caps = caps(row);
            let (first, last) = (key_span(row, 0), key_span(row, caps.len() - 1));
            assert!(first[0] >= 0.0 && last[0] + last[1] <= PAGE[0] as f32, "row {row}");
            for column in 1..caps.len() {
                assert_eq!(key_span(row, column - 1)[0] + key_span(row, column - 1)[1], key_span(row, column)[0]);
            }
        }
        assert_eq!((0..KEYBOARD_ROWS).flat_map(caps).filter(|cap| matches!(cap, Cap::Delete | Cap::Space | Cap::Done)).count(), 3);
    }
}
