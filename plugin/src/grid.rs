//! The panel under the radio menu as the eye sees it: which stop lies above, below, left and right of
//! which. The triggers walk the panel as one line (`browse`); the D-pad, once the panel stays open
//! (`stay`), moves over it in four directions, and this says where each press lands.
//!
//! The panel has two sides. On the left the chips (shuffle, repeat, devices) over what is playing. On the
//! right the row of kinds over what the kind shows: Home's tiles and shelves, a grid of covers, the rows
//! of the settings, the search's strip of letters over what it found; or, opened, a playlist's two
//! buttons over its songs, or the devices. Left of the right side is what is playing; above the first
//! row of a kind is the row of kinds, where Left and Right change the kind; left of Home on that row are
//! the chips. A press that has nowhere to go changes nothing: it never lands nowhere.

use std::sync::Arc;

use crate::browse::{Asked, BUTTONS, Browser, COLUMNS, HOME, Key, LIST_ROWS, SEARCH, SETTINGS, SHELF, Shelf, TABS, TILE_COLUMNS, home};
use crate::devices;
use crate::library::Library;
use crate::modes::CHIPS;
use crate::search::{CELLS, Found, KINDS, OF_A_KIND};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Way {
    Up,
    Down,
    Left,
    Right,
}

/// Where the highlight is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Stop {
    /// A chip above what is playing.
    Chip(usize),
    /// What is playing.
    Now,
    /// The row of kinds, on the kind in view.
    Tab(usize),
    /// A tile or cover of Home or of a grid, counted in reading order.
    Card(usize),
    Setting(usize),
    /// Play or Shuffle of what is opened, and a row of it.
    Button(usize),
    Row(usize),
    Device(usize),
    /// A cell of the search's strip, and one of what was found: its column and its row.
    Cell(usize),
    Found(usize, usize),
}

/// A row of cards as it lies across the page: the number of its first card, how many it has, how many
/// would fit across (a row of four tiles is as wide as a shelf of six covers), and the part of the page
/// it belongs to (the shelf of Home, the row of a grid).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Line {
    pub first: usize,
    pub len: usize,
    pub slots: usize,
    pub part: usize,
}

/// The rows of a grid of `count` covers, `columns` to a row.
pub fn grid_lines(count: usize, columns: usize) -> Vec<Line> {
    (0..count.div_ceil(columns.max(1))).map(|row| Line { first: row * columns, len: columns.min(count - row * columns), slots: columns, part: row }).collect()
}

/// The rows of Home: the tiles at its top in rows of four, then each shelf a row of up to six.
pub fn home_lines(shelves: &[Shelf]) -> Vec<Line> {
    let (mut lines, mut first) = (Vec::new(), 0);
    for (part, shelf) in shelves.iter().enumerate() {
        let slots = if shelf.title.is_empty() { TILE_COLUMNS } else { SHELF };
        lines.extend(grid_lines(shelf.cards.len(), slots).into_iter().map(|line| Line { first: first + line.first, part, ..line }));
        first += shelf.cards.len();
    }
    lines
}

fn line_of(lines: &[Line], at: usize) -> Option<usize> {
    lines.iter().position(|line| (line.first..line.first + line.len).contains(&at))
}

fn count_of(lines: &[Line]) -> usize {
    lines.last().map_or(0, |line| line.first + line.len)
}

/// The card of the row `to` that lies under (or over) the card numbered `slot` of the row `from`: the
/// one whose place across the page the middle of that card falls in, the last one where the row is short.
fn across(from: &Line, slot: usize, to: &Line) -> usize {
    let under = (2 * slot + 1) * to.slots / (2 * from.slots.max(1));
    to.first + under.min(to.len.saturating_sub(1))
}

/// From the card numbered `at`, the card one step that way; None at the edge of the page.
pub fn in_lines(lines: &[Line], at: usize, way: Way) -> Option<usize> {
    let on = line_of(lines, at)?;
    let (line, slot) = (&lines[on], at - lines[on].first);
    match way {
        Way::Left => (slot > 0).then(|| at - 1),
        Way::Right => (slot + 1 < line.len).then_some(at + 1),
        Way::Up => on.checked_sub(1).map(|above| across(line, slot, &lines[above])),
        Way::Down => lines.get(on + 1).map(|below| across(line, slot, below)),
    }
}

/// What the search found, a column for each kind with `lens` of them: from the one in `column` and `row`,
/// the one a step that way. A column with nothing in it is passed over; None at the edge.
pub fn in_found(lens: [usize; KINDS.len()], (column, row): (usize, usize), way: Way) -> Option<(usize, usize)> {
    let beside = |column: usize| (lens[column] > 0).then(|| (column, row.min(lens[column] - 1)));
    match way {
        Way::Up => row.checked_sub(1).map(|row| (column, row)),
        Way::Down => (row + 1 < lens[column]).then_some((column, row + 1)),
        Way::Left => (0..column).rev().find_map(beside),
        Way::Right => (column + 1..lens.len()).find_map(beside),
    }
}

/// What the right side of the panel shows.
enum View {
    Devices(usize),
    /// Something opened, with this many rows.
    Detail(usize),
    Settings(usize),
    Search(Arc<Found>),
    Cards(Vec<Line>),
}

fn view(browser: &Browser, library: &Library) -> View {
    if browser.device.is_some() {
        View::Devices(browser.devices.min(devices::TILES))
    } else if let Some(detail) = &browser.detail {
        View::Detail(library.get(&detail.source).rows.len())
    } else if browser.tab == SETTINGS {
        View::Settings(browser.settings)
    } else if browser.tab == SEARCH {
        View::Search(browser.search.found(library).0)
    } else if browser.tab == HOME {
        View::Cards(home_lines(&home(library)))
    } else {
        View::Cards(grid_lines(browser.cards(library).len(), COLUMNS))
    }
}

/// Nothing in it to be on.
fn empty(view: &View) -> bool {
    matches!(view, View::Settings(0)) || matches!(view, View::Cards(lines) if lines.is_empty())
}

fn lens(found: &Found) -> [usize; KINDS.len()] {
    std::array::from_fn(|kind| found.kinds[kind].len().min(OF_A_KIND))
}

/// Where the highlight is.
pub fn stop(browser: &Browser, library: &Library) -> Stop {
    stop_in(browser, &view(browser, library))
}

fn stop_in(browser: &Browser, view: &View) -> Stop {
    if let Some(at) = browser.device {
        return Stop::Device(at.min(browser.devices.min(devices::TILES).saturating_sub(1)));
    }
    if let Some(chip) = browser.chip {
        return Stop::Chip(chip.min(CHIPS - 1));
    }
    if browser.on_now {
        return Stop::Now;
    }
    if browser.tabs && browser.detail.is_none() {
        return Stop::Tab(browser.tab);
    }
    match view {
        View::Devices(_) => Stop::Device(0),
        View::Detail(rows) => match browser.detail.as_ref().map(|detail| (detail.button, detail.at)) {
            Some((Some(button), _)) => Stop::Button(button.min(BUTTONS - 1)),
            Some((None, at)) => Stop::Row(at.min(rows.saturating_sub(1))),
            None => Stop::Now,
        },
        View::Settings(count) => Stop::Setting(browser.setting.min(count.saturating_sub(1))),
        View::Search(found) if browser.search.in_results && !found.is_empty() => {
            let (column, row) = found.places()[browser.search.at.min(found.len() - 1)];
            Stop::Found(column, row)
        }
        View::Search(_) => Stop::Cell(browser.search.cell % CELLS),
        View::Cards(lines) => Stop::Card(browser.at().min(count_of(lines).saturating_sub(1))),
    }
}

fn to_now(browser: &mut Browser) {
    (browser.on_now, browser.tabs, browser.chip) = (true, false, None);
}

fn to_tabs(browser: &mut Browser) {
    (browser.on_now, browser.tabs, browser.chip) = (false, true, None);
}

fn to_chip(browser: &mut Browser, chip: usize) {
    (browser.on_now, browser.tabs, browser.chip) = (false, false, Some(chip));
}

/// Into what the right side shows. `from_top`: come from above, to its first row in view; else to where
/// the listener was in it. With nothing in it to be on, the row of kinds is as far as it goes.
fn into(browser: &mut Browser, view: &View, from_top: bool) {
    let tabs_shown = browser.detail.is_none() && browser.device.is_none();
    if empty(view) {
        return if tabs_shown { to_tabs(browser) } else { to_now(browser) };
    }
    (browser.on_now, browser.tabs, browser.chip) = (false, false, None);
    if !from_top {
        return;
    }
    match view {
        View::Devices(_) => {}
        View::Detail(_) => {
            if let Some(detail) = &mut browser.detail {
                detail.button = Some(0);
            }
        }
        View::Settings(_) => browser.setting = 0,
        View::Search(_) => browser.search.in_results = false,
        View::Cards(lines) => {
            let at = browser.at().min(count_of(lines) - 1);
            let Some(on) = line_of(lines, at) else {
                return;
            };
            // The first row in view: on Home the part before the listener's leads the page.
            let top = if browser.tab == HOME {
                let part = lines[on].part.saturating_sub(1);
                lines.iter().position(|line| line.part == part).unwrap_or(0)
            } else {
                browser.first_row().min(on)
            };
            browser.go_to(if top == on { at } else { across(&lines[on], at - lines[on].first, &lines[top]) });
        }
    }
}

/// One press of the D-pad. Gives whether the highlight moved (or the kind changed).
pub fn step(browser: &mut Browser, way: Way, library: &Library) -> bool {
    let before = browser.place();
    let view = view(browser, library);
    let tabs_shown = browser.detail.is_none() && browser.device.is_none();
    let mut at = stop_in(browser, &view);
    // In a kind with nothing in it there is nothing to be on but the row of kinds.
    if matches!(at, Stop::Card(_) | Stop::Setting(_)) && empty(&view) {
        to_tabs(browser);
        at = Stop::Tab(browser.tab);
    }
    match (at, way) {
        (Stop::Device(on), way) => {
            if let View::Devices(count) = view
                && let Some(to) = in_lines(&grid_lines(count, devices::COLUMNS), on, way)
            {
                browser.device = Some(to);
            }
        }
        (Stop::Chip(chip), Way::Left) => browser.chip = Some(chip.saturating_sub(1)),
        (Stop::Chip(chip), Way::Right) if chip + 1 < CHIPS => browser.chip = Some(chip + 1),
        (Stop::Chip(_), Way::Right) if tabs_shown => to_tabs(browser),
        (Stop::Chip(_), Way::Right) => into(browser, &view, true),
        (Stop::Chip(_), Way::Down) => to_now(browser),
        (Stop::Chip(_), Way::Up) => {}
        (Stop::Now, Way::Up) => to_chip(browser, 0),
        (Stop::Now, Way::Right) => into(browser, &view, false),
        (Stop::Now, _) => {}
        (Stop::Tab(0), Way::Left) => to_chip(browser, CHIPS - 1),
        (Stop::Tab(tab), Way::Left) => browser.tab = tab - 1,
        (Stop::Tab(tab), Way::Right) => browser.tab = (tab + 1).min(TABS.len() - 1),
        (Stop::Tab(_), Way::Down) => into(browser, &view, true),
        (Stop::Tab(_), Way::Up) => {}
        (Stop::Button(0), Way::Left) | (Stop::Row(_), Way::Left) | (Stop::Setting(_), Way::Left) | (Stop::Cell(0), Way::Left) => to_now(browser),
        (Stop::Button(_) | Stop::Row(_), way) => {
            let View::Detail(rows) = view else {
                return false;
            };
            let Some(detail) = &mut browser.detail else {
                return false;
            };
            match (at, way) {
                (Stop::Button(button), Way::Left) => detail.button = Some(button - 1),
                (Stop::Button(button), Way::Right) => detail.button = Some((button + 1).min(BUTTONS - 1)),
                (Stop::Button(_), Way::Down) if rows > 0 => (detail.button, detail.at) = (None, detail.at.min(rows - 1)),
                (Stop::Row(0), Way::Up) => detail.button = Some(0),
                (Stop::Row(row), Way::Up) => detail.at = row - 1,
                (Stop::Row(row), Way::Down) => detail.at = (row + 1).min(rows.saturating_sub(1)),
                _ => {}
            }
            detail.first = detail.first.clamp((detail.at + 1).saturating_sub(LIST_ROWS), detail.at);
        }
        (Stop::Setting(0), Way::Up) | (Stop::Cell(_), Way::Up) => to_tabs(browser),
        (Stop::Setting(row), Way::Up) => browser.setting = row - 1,
        (Stop::Setting(row), Way::Down) => browser.setting = (row + 1).min(browser.settings.saturating_sub(1)),
        (Stop::Setting(_), Way::Right) => {}
        (Stop::Card(on), way) => {
            let View::Cards(lines) = &view else {
                return false;
            };
            match in_lines(lines, on, way) {
                Some(to) => browser.go_to(to),
                None if way == Way::Up => to_tabs(browser),
                None if way == Way::Left => to_now(browser),
                None => {}
            }
        }
        (Stop::Cell(_), Way::Left) => {
            browser.search.press(Key::Previous, library);
        }
        (Stop::Cell(cell), Way::Right) => {
            // The strip's last cell is the arrow down, which is passed over while nothing was found.
            let found = matches!(&view, View::Search(found) if !found.is_empty());
            if cell + if found { 1 } else { 2 } < CELLS {
                browser.search.press(Key::Next, library);
            }
        }
        (Stop::Cell(cell), Way::Down) => {
            if let View::Search(found) = &view {
                // The column under the cell, or the nearest one with something in it.
                let (lens, under) = (lens(found), cell * KINDS.len() / CELLS);
                let nearest = (0..KINDS.len()).filter(|column| lens[*column] > 0).min_by_key(|column| column.abs_diff(under));
                if let Some(to) = nearest.and_then(|column| found.places().iter().position(|place| *place == (column, 0))) {
                    (browser.search.in_results, browser.search.at) = (true, to);
                }
            }
        }
        (Stop::Found(column, row), way) => {
            let View::Search(found) = &view else {
                return false;
            };
            match in_found(lens(found), (column, row), way) {
                Some(to) => browser.search.at = found.places().iter().position(|place| *place == to).unwrap_or(browser.search.at),
                None if way == Way::Up => browser.search.in_results = false,
                None if way == Way::Left => to_now(browser),
                None => {}
            }
        }
    }
    browser.place() != before
}

/// One press of the line the triggers walk, or of the buttons that take and go back. On the row of kinds
/// (which only the D-pad comes to) the line goes on as from what is playing; elsewhere it is `browse`'s.
pub fn press(browser: &mut Browser, key: Key, library: &Library) -> Asked {
    if !browser.tabs || browser.detail.is_some() {
        browser.tabs = false;
        return browser.press(key, library);
    }
    match key {
        Key::Previous => to_now(browser),
        Key::Next | Key::Take => {
            step(browser, Way::Down, library);
        }
        // The next kind, still on the row of kinds.
        Key::Back => {
            browser.press(Key::Back, library);
            to_tabs(browser);
        }
    }
    Asked::Nothing
}

/// Nothing is opened that the button that goes back would leave (or, on the search's strip, no letter
/// it would take away): with the panel staying open, it closes the panel here.
pub fn at_the_top(browser: &Browser) -> bool {
    let typing = browser.chip.is_none() && browser.searching() && browser.search.back_word().is_some();
    browser.detail.is_none() && browser.device.is_none() && !typing
}

/// The cells the strip's groups begin with: the letters, the digits, the space.
const GROUPS: [usize; 3] = [0, 27, 37];

/// Y kept down with the menu held open: on to the first card of the next row or shelf (a page of rows on
/// in a list; into what the search found), and after the last one to the first again. From what is
/// playing, into the library. Gives whether the highlight moved.
pub fn leap(browser: &mut Browser, library: &Library) -> bool {
    if browser.device.is_some() {
        return false;
    }
    let before = browser.place();
    let view = view(browser, library);
    if empty(&view) {
        return false;
    }
    let outside = browser.chip.is_some() || browser.on_now || browser.tabs;
    (browser.on_now, browser.tabs, browser.chip) = (false, false, None);
    match &view {
        View::Devices(_) => {}
        View::Cards(lines) => {
            let on = line_of(lines, browser.at().min(count_of(lines) - 1)).unwrap_or(0);
            browser.go_to(if outside { 0 } else { lines[(on + 1) % lines.len()].first });
        }
        View::Detail(rows) => {
            if let Some(detail) = &mut browser.detail {
                match detail.button {
                    _ if outside || *rows == 0 => {}
                    Some(_) => (detail.button, detail.at) = (None, detail.at.min(rows - 1)),
                    None => detail.at = if detail.at + 1 >= *rows { 0 } else { (detail.at + LIST_ROWS).min(rows - 1) },
                }
                detail.first = detail.first.clamp((detail.at + 1).saturating_sub(LIST_ROWS), detail.at);
            }
        }
        View::Settings(count) => {
            if !outside {
                browser.setting = (browser.setting + 1) % count;
            }
        }
        View::Search(found) => {
            let search = &mut browser.search;
            if outside {
            } else if search.in_results && !found.is_empty() {
                let places = found.places();
                let row = places[search.at.min(places.len() - 1)].1;
                match places.iter().position(|place| place.1 > row) {
                    Some(next) => search.at = next,
                    None => search.in_results = false,
                }
            } else if !found.is_empty() {
                (search.in_results, search.at) = (true, 0);
            } else {
                search.cell = GROUPS.into_iter().find(|first| *first > search.cell % CELLS).unwrap_or(0);
            }
        }
    }
    browser.place() != before
}

/// How long until a trigger kept down walks on again: `every` milliseconds at first, twice as fast once
/// it has walked for a second, three times after two and a half (never under a twentieth of a second).
pub fn quicker(every: u64, walked_ms: u64) -> u64 {
    let by = match walked_ms {
        0..1000 => 1,
        1000..2500 => 2,
        _ => 3,
    };
    (every / by).max(50.min(every))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::browse::{PLAYLISTS, Place};
    use crate::library::Source;
    use crate::modes::DEVICES;
    use crate::search::{Hit, What};
    use crate::webapi::Entry;
    use std::collections::HashSet;

    const WAYS: [Way; 4] = [Way::Up, Way::Down, Way::Left, Way::Right];

    fn entries(kind: &str, count: usize) -> Vec<Entry> {
        (0..count).map(|number| Entry { title: format!("{kind} {number}"), uri: format!("spotify:{kind}:{number}"), ..Entry::default() }).collect()
    }

    /// Home of eight tiles and shelves of 3, 6, 2 and 6; 9 playlists, 2 shows, 7 albums; a playlist of 30.
    fn library() -> Library {
        let recent: Vec<Entry> = entries("album", 9).into_iter().chain(entries("playlist", 2)).collect();
        Library::with(&[(Source::Recent, recent), (Source::Playlists, entries("playlist", 9)), (Source::Shows, entries("show", 2)), (Source::Albums, entries("album", 7)), (Source::Tracks("spotify:playlist:3".into()), entries("track", 30))])
    }

    fn found() -> Found {
        let hits = |what: What, count: usize| (0..count).map(|number| Hit { what, entry: Entry { title: format!("{what:?} {number}"), uri: format!("spotify:{what:?}:{number}").to_lowercase(), ..Entry::default() }, inside: None }).collect::<Vec<_>>();
        Found { kinds: [hits(What::Song, 3), hits(What::Album, 1), Vec::new(), hits(What::Show, 2)] }
    }

    /// A browser whose search has words and an answer to them.
    fn browser(settings: usize) -> Browser {
        let mut browser = Browser::on(HOME, settings);
        browser.search.text = "the".into();
        browser.search.answer("the", Ok(found()));
        browser
    }

    /// Every stop the D-pad comes to from where `browser` is, with the kind it is in. From every one of
    /// them each direction must leave the highlight on something that is there.
    fn reached(browser: &mut Browser, library: &Library) -> HashSet<(usize, Stop)> {
        let mut seen = HashSet::new();
        // Each stop is walked on from once, from the place it was first come to at.
        let mut known: HashSet<(usize, Stop)> = HashSet::from([(browser.tab, stop(browser, library))]);
        let mut open: Vec<Place> = vec![browser.place()];
        while let Some(place) = open.pop() {
            for way in WAYS {
                browser.return_to(&place);
                let from = stop(browser, library);
                let moved = step(browser, way, library);
                let at = stop(browser, library);
                assert!(there(browser, library, at), "{from:?} {way:?} lands on {at:?}, which is not there");
                assert_eq!(moved, browser.place() != place, "{from:?} {way:?}");
                assert_eq!([browser.on_now, browser.tabs, browser.chip.is_some()].iter().filter(|on| **on).count() <= 1, true, "{from:?} {way:?}");
                seen.insert((browser.tab, at));
                if known.insert((browser.tab, at)) {
                    open.push(browser.place());
                }
            }
        }
        seen
    }

    /// Whether `at` is something the panel shows right now.
    fn there(browser: &Browser, library: &Library, at: Stop) -> bool {
        match at {
            Stop::Chip(chip) => chip < CHIPS,
            Stop::Now => true,
            Stop::Tab(tab) => tab == browser.tab && browser.detail.is_none() && browser.device.is_none(),
            Stop::Card(card) => browser.detail.is_none() && card < browser.cards(library).len(),
            Stop::Setting(row) => browser.tab == SETTINGS && row < browser.settings,
            Stop::Button(button) => browser.detail.is_some() && button < BUTTONS,
            Stop::Row(row) => browser.detail.as_ref().is_some_and(|detail| row < library.get(&detail.source).rows.len()),
            Stop::Device(device) => device < browser.devices,
            Stop::Cell(cell) => browser.tab == SEARCH && cell < CELLS,
            Stop::Found(column, row) => browser.tab == SEARCH && row < found().kinds[column].len(),
        }
    }

    #[test]
    fn in_a_grid_each_direction_lands_on_the_neighbour_and_the_edges_lead_nowhere() {
        let lines = grid_lines(23, 5);
        assert_eq!((lines.len(), lines[4]), (5, Line { first: 20, len: 3, slots: 5, part: 4 }));
        let go = |at, way| in_lines(&lines, at, way);
        assert_eq!((go(12, Way::Up), go(12, Way::Down), go(12, Way::Left), go(12, Way::Right)), (Some(7), Some(17), Some(11), Some(13)));
        assert_eq!((go(2, Way::Up), go(10, Way::Left), go(14, Way::Right), go(22, Way::Right), go(21, Way::Down)), (None, None, None, None, None));
        // The last row is short: from over its gap the way down is to its last cover, and back up is straight.
        assert_eq!((go(19, Way::Down), go(18, Way::Down), go(16, Way::Down), go(22, Way::Up)), (Some(22), Some(22), Some(21), Some(17)));
        for count in [1, 4, 5, 6, 10, 23] {
            let lines = grid_lines(count, 5);
            for at in 0..count {
                for way in WAYS {
                    assert!(in_lines(&lines, at, way).is_none_or(|to| to < count && to != at));
                }
                // There and back again along a row; up and down again comes back to the same row.
                assert!(in_lines(&lines, at, Way::Right).is_none_or(|to| in_lines(&lines, to, Way::Left) == Some(at)));
                assert!(in_lines(&lines, at, Way::Up).is_none_or(|to| in_lines(&lines, to, Way::Down).is_some_and(|back| back / 5 == at / 5)));
            }
        }
        assert_eq!((in_lines(&[], 0, Way::Down), grid_lines(0, 5).len()), (None, 0));
    }

    #[test]
    fn on_home_the_tiles_and_the_shelves_lie_under_each_other_as_the_eye_sees_them() {
        let cards = |count: usize| vec![Entry::default(); count];
        let lines = home_lines(&[Shelf { title: "", cards: cards(8) }, Shelf { title: "One", cards: cards(3) }, Shelf { title: "Two", cards: cards(6) }]);
        let shape: Vec<(usize, usize, usize, usize)> = lines.iter().map(|line| (line.first, line.len, line.slots, line.part)).collect();
        assert_eq!(shape, [(0, 4, 4, 0), (4, 4, 4, 0), (8, 3, 6, 1), (11, 6, 6, 2)]);
        let go = |at, way| in_lines(&lines, at, way);
        // Down the left edge and down the right edge.
        assert_eq!((go(0, Way::Down), go(4, Way::Down), go(8, Way::Down), go(11, Way::Down)), (Some(4), Some(8), Some(11), None));
        assert_eq!((go(3, Way::Down), go(7, Way::Down), go(10, Way::Down)), (Some(7), Some(10), Some(13)));
        // A tile is as wide as a cover and a half: the four tiles lie over covers 1, 3, 4 and 6 of a shelf.
        assert_eq!([4, 5, 6, 7].map(|tile| across(&lines[1], tile - 4, &lines[3])), [11, 13, 14, 16]);
        // Up from the six covers: two under each of the outer tiles, one under each of the inner.
        assert_eq!([0, 1, 2, 3, 4, 5].map(|cover| across(&lines[3], cover, &lines[1])), [4, 5, 5, 6, 7, 7]);
        // From under the gap of a short shelf, up lands on its last cover.
        assert_eq!((go(16, Way::Up), go(12, Way::Up), go(10, Way::Right), go(8, Way::Left)), (Some(10), Some(9), None, None));
        // Every card is come to from the first, and none leads off the page.
        let (mut seen, mut open) = (HashSet::from([0]), vec![0]);
        while let Some(at) = open.pop() {
            for to in WAYS.into_iter().filter_map(|way| go(at, way)) {
                assert!(to < 17);
                if seen.insert(to) {
                    open.push(to);
                }
            }
        }
        assert_eq!(seen.len(), 17);
    }

    #[test]
    fn what_the_search_found_is_walked_by_its_columns_and_an_empty_one_is_passed_over() {
        let lens = [3, 1, 0, 2];
        assert_eq!((in_found(lens, (0, 0), Way::Down), in_found(lens, (0, 2), Way::Down), in_found(lens, (0, 2), Way::Up), in_found(lens, (0, 0), Way::Up)), (Some((0, 1)), None, Some((0, 1)), None));
        // To a shorter column: its last one. Over the empty column to the next.
        assert_eq!((in_found(lens, (0, 2), Way::Right), in_found(lens, (1, 0), Way::Right), in_found(lens, (3, 1), Way::Left), in_found(lens, (3, 1), Way::Right)), (Some((1, 0)), Some((3, 0)), Some((1, 0)), None));
        assert_eq!((in_found(lens, (0, 1), Way::Left), in_found([0, 0, 2, 0], (2, 1), Way::Left), in_found([0, 0, 2, 0], (2, 1), Way::Right)), (None, None, None));
    }

    #[test]
    fn every_stop_of_every_kind_is_come_to_with_the_d_pad_and_no_press_lands_nowhere() {
        let library = library();
        let mut browser = browser(8);
        let seen = reached(&mut browser, &library);
        let mut wanted: HashSet<(usize, Stop)> = HashSet::new();
        for tab in 0..TABS.len() {
            wanted.extend((0..CHIPS).map(|chip| (tab, Stop::Chip(chip))));
            wanted.extend([(tab, Stop::Now), (tab, Stop::Tab(tab))]);
        }
        for (tab, cards) in [(HOME, 25), (PLAYLISTS, 9), (PLAYLISTS + 1, 2), (PLAYLISTS + 2, 7)] {
            wanted.extend((0..cards).map(|card| (tab, Stop::Card(card))));
        }
        wanted.extend((0..8).map(|row| (SETTINGS, Stop::Setting(row))));
        wanted.extend((0..CELLS).map(|cell| (SEARCH, Stop::Cell(cell))));
        wanted.extend(found().places().into_iter().map(|(column, row)| (SEARCH, Stop::Found(column, row))));
        let missed: Vec<_> = wanted.difference(&seen).collect();
        let more: Vec<_> = seen.difference(&wanted).collect();
        assert!(missed.is_empty() && more.is_empty(), "not come to: {missed:?}; come to and not there: {more:?}");

        // Something opened: its two buttons, every one of its rows, what is playing and the chips.
        let mut browser = Browser::on(PLAYLISTS, 8);
        for way in [Way::Right, Way::Right, Way::Right, Way::Right] {
            step(&mut browser, way, &library);
        }
        assert_eq!(stop(&browser, &library), Stop::Card(3));
        press(&mut browser, Key::Take, &library);
        assert_eq!((stop(&browser, &library), at_the_top(&browser)), (Stop::Button(0), false));
        let seen = reached(&mut browser, &library);
        assert_eq!(seen.len(), CHIPS + 1 + BUTTONS + 30);
        assert!((0..30).all(|row| seen.contains(&(PLAYLISTS, Stop::Row(row)))) && seen.contains(&(PLAYLISTS, Stop::Button(1))));

        // The devices: the page is walked alone until the button that goes back leaves it.
        let mut browser = Browser::on(HOME, 8);
        (browser.chip, browser.on_now, browser.device, browser.devices) = (Some(DEVICES), false, Some(0), 7);
        let seen = reached(&mut browser, &library);
        assert_eq!(seen, (0..7).map(|device| (HOME, Stop::Device(device))).collect());

        // A library with nothing in it: the chips, what is playing and the kinds remain, and the settings.
        let nothing = Library::with(&[]);
        let mut browser = Browser::on(HOME, 8);
        let seen = reached(&mut browser, &nothing);
        assert!(seen.iter().all(|(tab, at)| !matches!(at, Stop::Card(_)) && (*tab == SEARCH || !matches!(at, Stop::Cell(_)))) && seen.contains(&(SETTINGS, Stop::Setting(7))) && seen.contains(&(PLAYLISTS, Stop::Tab(PLAYLISTS))));
    }

    #[test]
    fn the_d_pad_goes_where_the_eye_expects_between_the_parts_of_the_panel() {
        let library = library();
        let mut browser = browser(8);
        let go = |browser: &mut Browser, ways: &[Way]| {
            for way in ways {
                step(browser, *way, &library);
            }
            stop(browser, &library)
        };
        use Way::{Down, Left, Right, Up};
        // From what is playing: right into Home, down its tiles and shelves, and back up another way.
        assert_eq!(go(&mut browser, &[]), Stop::Now);
        assert_eq!((go(&mut browser, &[Left]), go(&mut browser, &[Down])), (Stop::Now, Stop::Now));
        assert_eq!(go(&mut browser, &[Right]), Stop::Card(0));
        assert_eq!((go(&mut browser, &[Down]), go(&mut browser, &[Down])), (Stop::Card(4), Stop::Card(8)));
        assert_eq!((go(&mut browser, &[Right, Right]), go(&mut browser, &[Right])), (Stop::Card(10), Stop::Card(10)));
        assert_eq!((go(&mut browser, &[Down]), go(&mut browser, &[Up]), go(&mut browser, &[Up]), go(&mut browser, &[Up])), (Stop::Card(13), Stop::Card(10), Stop::Card(5), Stop::Card(1)));
        // Above the first row: the row of kinds, where left and right change the kind.
        assert_eq!((go(&mut browser, &[Up]), go(&mut browser, &[Up])), (Stop::Tab(HOME), Stop::Tab(HOME)));
        assert_eq!((go(&mut browser, &[Right]), browser.tab), (Stop::Tab(PLAYLISTS), PLAYLISTS));
        assert_eq!(go(&mut browser, &[Right, Right, Right, Right, Right, Right]), Stop::Tab(SEARCH));
        assert_eq!(go(&mut browser, &[Left, Left, Left, Left]), Stop::Tab(PLAYLISTS));
        // Down into the grid, to its last cover and out at its left edge.
        assert_eq!((go(&mut browser, &[Down]), go(&mut browser, &[Right, Right, Right, Right, Right])), (Stop::Card(0), Stop::Card(4)));
        assert_eq!((go(&mut browser, &[Down]), go(&mut browser, &[Down]), go(&mut browser, &[Left, Left, Left])), (Stop::Card(8), Stop::Card(8), Stop::Card(5)));
        assert_eq!((go(&mut browser, &[Left]), go(&mut browser, &[Right])), (Stop::Now, Stop::Card(5)));
        // Left of Home on the row of kinds are the chips; under them what is playing; over it the first.
        assert_eq!(go(&mut browser, &[Up, Up, Left, Left]), Stop::Chip(DEVICES));
        assert_eq!((go(&mut browser, &[Left, Left, Left]), go(&mut browser, &[Up]), go(&mut browser, &[Right, Right, Right])), (Stop::Chip(0), Stop::Chip(0), Stop::Tab(HOME)));
        assert_eq!((go(&mut browser, &[Left, Down]), go(&mut browser, &[Up])), (Stop::Now, Stop::Chip(0)));
        // Coming down from the kinds lands on the first row in view, under where the listener was.
        let mut browser = Browser::on(PLAYLISTS, 8);
        go(&mut browser, &[Right, Down, Right, Right, Right]);
        assert_eq!((stop(&browser, &library), browser.first_row()), (Stop::Card(8), 0));
        assert_eq!(go(&mut browser, &[Up, Up, Down]), Stop::Card(3));
        let mut browser = Browser::on(HOME, 8);
        assert_eq!(go(&mut browser, &[Right, Down, Down, Down, Down, Right, Right, Right, Right, Right]), Stop::Card(18));
        to_tabs(&mut browser);
        // On Home the shelf before the listener's leads the page: that one is the first in view.
        assert_eq!(go(&mut browser, &[Down]), Stop::Card(12));
    }

    #[test]
    fn the_settings_the_search_and_what_is_opened_are_walked_in_four_directions() {
        let library = library();
        let mut browser = browser(8);
        browser.tab = SETTINGS;
        let go = |browser: &mut Browser, ways: &[Way]| {
            for way in ways {
                step(browser, *way, &library);
            }
            stop(browser, &library)
        };
        use Way::{Down, Left, Right, Up};
        assert_eq!((go(&mut browser, &[Right]), go(&mut browser, &[Down, Down, Right])), (Stop::Setting(0), Stop::Setting(2)));
        assert_eq!((go(&mut browser, &[Down, Down, Down, Down, Down, Down, Down]), go(&mut browser, &[Left]), go(&mut browser, &[Right])), (Stop::Setting(7), Stop::Now, Stop::Setting(7)));
        to_tabs(&mut browser);
        assert_eq!((go(&mut browser, &[Down]), go(&mut browser, &[Up])), (Stop::Setting(0), Stop::Tab(SETTINGS)));
        // The search: along the strip, down into what was found under the cell, back up to the strip.
        assert_eq!(go(&mut browser, &[Right, Down]), Stop::Cell(0));
        assert_eq!((go(&mut browser, &[Right, Right]), go(&mut browser, &[Left, Left, Left])), (Stop::Cell(2), Stop::Now));
        assert_eq!(go(&mut browser, &[Right, Down]), Stop::Found(0, 0));
        assert_eq!((go(&mut browser, &[Down, Down, Down]), go(&mut browser, &[Right]), go(&mut browser, &[Right]), go(&mut browser, &[Right])), (Stop::Found(0, 2), Stop::Found(1, 0), Stop::Found(3, 0), Stop::Found(3, 0)));
        assert_eq!((go(&mut browser, &[Down]), go(&mut browser, &[Up, Up]), browser.search.cell), (Stop::Found(3, 1), Stop::Cell(0), 0));
        // The strip does not go round under the D-pad: its ends are ends.
        for _ in 0..60 {
            step(&mut browser, Right, &library);
        }
        assert_eq!((stop(&browser, &library), go(&mut browser, &[Down])), (Stop::Cell(CELLS - 1), Stop::Found(3, 0)));
        assert_eq!((go(&mut browser, &[Left, Left]), go(&mut browser, &[Left])), (Stop::Found(0, 0), Stop::Now));
        browser.on_now = false;
        assert!(!at_the_top(&browser));
        // With nothing found the arrows down are passed over and the strip ends on the cell before.
        browser.search.in_results = false;
        browser.search.answer("the", Ok(Found::default()));
        browser.search.cell = 0;
        for _ in 0..60 {
            step(&mut browser, Right, &library);
        }
        assert_eq!((stop(&browser, &library), go(&mut browser, &[Down]), go(&mut browser, &[Up])), (Stop::Cell(CELLS - 2), Stop::Cell(CELLS - 2), Stop::Tab(SEARCH)));

        // A playlist opened: its buttons at the top right, its songs under them, what is playing at the left.
        let mut browser = Browser::on(PLAYLISTS, 8);
        go(&mut browser, &[Right, Right, Right, Right]);
        press(&mut browser, Key::Take, &library);
        assert_eq!((go(&mut browser, &[Up]), go(&mut browser, &[Right]), go(&mut browser, &[Right]), go(&mut browser, &[Left])), (Stop::Button(0), Stop::Button(1), Stop::Button(1), Stop::Button(0)));
        assert_eq!(go(&mut browser, &[Down, Down, Down, Down, Down, Down, Down, Down, Down, Down]), Stop::Row(9));
        assert_eq!(browser.detail.as_ref().map(|detail| detail.first), Some(3));
        assert_eq!((go(&mut browser, &[Right]), go(&mut browser, &[Left]), go(&mut browser, &[Right])), (Stop::Row(9), Stop::Now, Stop::Row(9)));
        for _ in 0..40 {
            step(&mut browser, Down, &library);
        }
        assert_eq!(stop(&browser, &library), Stop::Row(29));
        for _ in 0..29 {
            step(&mut browser, Up, &library);
        }
        assert_eq!((stop(&browser, &library), go(&mut browser, &[Up]), go(&mut browser, &[Left])), (Stop::Row(0), Stop::Button(0), Stop::Now));
        // From the chips, right of the last one is what was opened: there is no row of kinds over it.
        assert_eq!(go(&mut browser, &[Up, Right, Right, Right]), Stop::Button(0));
        // The button that goes back leaves it; then, at the top, it would close the panel.
        press(&mut browser, Key::Back, &library);
        assert!(at_the_top(&browser) && stop(&browser, &library) == Stop::Card(3));
    }

    #[test]
    fn the_line_the_triggers_walk_goes_on_from_the_row_of_kinds() {
        let library = library();
        let mut browser = Browser::on(PLAYLISTS, 8);
        to_tabs(&mut browser);
        assert_eq!((press(&mut browser, Key::Back, &library), stop(&browser, &library)), (Asked::Nothing, Stop::Tab(PLAYLISTS + 1)));
        press(&mut browser, Key::Next, &library);
        assert_eq!(stop(&browser, &library), Stop::Card(0));
        to_tabs(&mut browser);
        press(&mut browser, Key::Previous, &library);
        assert_eq!((stop(&browser, &library), press(&mut browser, Key::Take, &library)), (Stop::Now, Asked::Pause));
        // Taking on the row of kinds goes down into the kind.
        to_tabs(&mut browser);
        assert_eq!((press(&mut browser, Key::Take, &library), stop(&browser, &library)), (Asked::Nothing, Stop::Card(0)));
        // Anywhere else the presses are the line's own, as they always were.
        press(&mut browser, Key::Next, &library);
        assert_eq!((stop(&browser, &library), browser.tabs), (Stop::Card(1), false));
        // The menu opened again: on what is playing, as ever.
        to_tabs(&mut browser);
        browser.rest(&library);
        assert_eq!(stop(&browser, &library), Stop::Now);
    }

    #[test]
    fn y_kept_down_leaps_to_the_next_row_or_shelf_and_round_again() {
        let library = library();
        let mut browser = Browser::on(HOME, 8);
        let leaps = |browser: &mut Browser, times: usize| {
            for _ in 0..times {
                leap(browser, &library);
            }
            stop(browser, &library)
        };
        // Home: the tiles' two rows, then shelf by shelf, then the first tile again.
        assert_eq!([1, 1, 1, 1, 1, 1, 1].map(|times| leaps(&mut browser, times)), [0, 4, 8, 11, 17, 19, 0].map(Stop::Card));
        browser.tab = PLAYLISTS;
        browser.rest(&library);
        assert_eq!([1, 1, 1].map(|times| leaps(&mut browser, times)), [0, 5, 0].map(Stop::Card));
        // In a playlist: from its buttons to its songs, then a page of them at a time.
        press(&mut browser, Key::Next, &library);
        press(&mut browser, Key::Next, &library);
        press(&mut browser, Key::Next, &library);
        press(&mut browser, Key::Take, &library);
        assert_eq!([1, 1, 4, 1].map(|times| leaps(&mut browser, times)), [Stop::Row(0), Stop::Row(7), Stop::Row(29), Stop::Row(0)]);
        // The search: into what was found, down its rows, and back to the strip.
        let mut browser = self::browser(8);
        (browser.tab, browser.on_now) = (SEARCH, false);
        assert_eq!([1, 1, 1, 1].map(|times| leaps(&mut browser, times)), [Stop::Found(0, 0), Stop::Found(0, 1), Stop::Found(0, 2), Stop::Cell(0)]);
        browser.search.answer("the", Ok(Found::default()));
        assert_eq!([1, 1, 1].map(|times| leaps(&mut browser, times)), [Stop::Cell(27), Stop::Cell(37), Stop::Cell(0)]);
        // Nothing to leap to: nothing changes.
        let mut browser = Browser::on(PLAYLISTS, 8);
        assert!(!leap(&mut browser, &Library::with(&[])) && browser.on_now);
    }

    #[test]
    fn a_trigger_kept_down_walks_faster_after_a_second() {
        assert_eq!((quicker(280, 0), quicker(280, 999), quicker(280, 1000), quicker(280, 2499), quicker(280, 2500), quicker(280, 60_000)), (280, 280, 140, 140, 93, 93));
        assert_eq!((quicker(130, 3000), quicker(100, 3000), quicker(40, 3000)), (50, 50, 40));
    }
}
