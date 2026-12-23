//! What the listener sets for the Spotify station on its Settings page in the radio menu: kept in a file
//! of its own in the plugin's folder, so that installing the plugin again does not undo it.

use std::path::Path;

pub type Color = [u8; 4];

/// Decibels the station is louder than the game's own level.
pub const BOOSTS: [(&str, f32); 4] = [("Off", 0.0), ("+3 dB", 3.0), ("+6 dB", 6.0), ("+9 dB", 9.0)];
/// How much of the game shows through the panel: the name, and how solid its ground is (of 255).
pub const GLASS: [(&str, u8); 4] = [("Solid", 245), ("Tinted", 205), ("Glass", 150), ("Clear", 100)];
/// The colour of what is chosen, playing or on.
pub const ACCENTS: [(&str, Color); 6] = [
    ("Green", [30, 215, 96, 255]),
    ("Blue", [70, 160, 255, 255]),
    ("Pink", [255, 110, 180, 255]),
    ("Orange", [255, 150, 30, 255]),
    ("Gold", [245, 200, 40, 255]),
    ("White", [236, 236, 236, 255]),
];
/// A trigger kept down: whether it walks on by itself, after how many milliseconds and then how often.
pub const REPEATS: [(&str, Option<(u64, u64)>); 3] = [("Off", None), ("Slow", Some((700, 280))), ("Fast", Some((450, 130)))];
/// Whose words go on the game's subtitle line: the name, then whether a podcast's episodes and whether songs.
/// Songs come second: their words are asked of a service outside (LRCLIB), so the listener switches them on.
pub const WORDS: [(&str, bool, bool); 4] = [("Podcasts", true, false), ("Podcasts and songs", true, true), ("Songs", false, true), ("Off", false, false)];
/// The panel kept open (LT and RT together) after the radio menu's button is let go, to be walked with the D-pad: not
/// at all, for this many seconds without a press, or until it is closed.
pub const STAYS: [(&str, Option<Option<u64>>); 5] = [("Off", None), ("10 s", Some(Some(10))), ("20 s", Some(Some(20))), ("40 s", Some(Some(40))), ("Until closed", Some(None))];
/// The rows of the page that are settings, in order (the account's rows come before them).
pub const ROWS: usize = 6;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Prefs {
    /// Which of `WORDS`.
    pub words: usize,
    pub boost: usize,
    pub glass: usize,
    pub accent: usize,
    pub repeat: usize,
    /// Which of `STAYS`.
    pub stay: usize,
}

/// One row of the page: what it is called, what it is set to, and what it is for.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub title: &'static str,
    pub value: &'static str,
    pub about: &'static str,
    /// The colours to choose from, when the row is one of colours.
    pub colours: bool,
}

impl Prefs {
    /// What holds before the listener set anything: `subtitles` and `gain` are the settings file's.
    pub fn first(subtitles: bool, gain: f32) -> Prefs {
        let boost = (0..BOOSTS.len()).min_by(|a, b| (BOOSTS[*a].1 - gain).abs().total_cmp(&(BOOSTS[*b].1 - gain).abs())).unwrap_or(0);
        // Songs' lyrics are off until asked for.
        Prefs { words: if subtitles { 0 } else { WORDS.len() - 1 }, boost, glass: 2, accent: 0, repeat: 1, stay: 2 }
    }

    /// What the listener set, from `file`; what it does not say stays as in `first`.
    pub fn load(file: &Path, first: Prefs) -> Prefs {
        let mut prefs = first;
        for line in std::fs::read_to_string(file).unwrap_or_default().lines() {
            let Some((name, value)) = line.split_once('=') else {
                continue;
            };
            let value = value.trim();
            let among = |names: &[&str]| names.iter().position(|name| name.eq_ignore_ascii_case(value));
            match name.trim() {
                // "on" is what was written before songs had words too: podcasts, as it meant then.
                "subtitles" => prefs.words = if value.eq_ignore_ascii_case("on") { 0 } else { among(&WORDS.map(|(name, ..)| name)).unwrap_or(prefs.words) },
                "boost" => prefs.boost = among(&BOOSTS.map(|(name, _)| name)).unwrap_or(prefs.boost),
                "glass" => prefs.glass = among(&GLASS.map(|(name, _)| name)).unwrap_or(prefs.glass),
                "accent" => prefs.accent = among(&ACCENTS.map(|(name, _)| name)).unwrap_or(prefs.accent),
                "repeat" => prefs.repeat = among(&REPEATS.map(|(name, _)| name)).unwrap_or(prefs.repeat),
                "stay" => prefs.stay = among(&STAYS.map(|(name, _)| name)).unwrap_or(prefs.stay),
                _ => {}
            }
        }
        prefs
    }

    pub fn save(&self, file: &Path) -> bool {
        let text = format!(
            "subtitles = {}\nboost = {}\nglass = {}\naccent = {}\nrepeat = {}\nstay = {}\n",
            WORDS[self.words].0,
            BOOSTS[self.boost].0,
            GLASS[self.glass].0,
            ACCENTS[self.accent].0,
            REPEATS[self.repeat].0,
            STAYS[self.stay].0
        );
        std::fs::write(file, text).is_ok()
    }

    pub fn rows(&self) -> [Row; ROWS] {
        let row = |title, value, about| Row { title, value, about, colours: false };
        [
            row("Subtitles", WORDS[self.words].0, "Podcast episodes you have a subtitle file for. With songs: their lyrics in time, asked of lrclib.net by title and artist."),
            row("Volume boost", BOOSTS[self.boost].0, "Spotify plays quieter than the game's own stations: this makes up for it."),
            row("Panel", GLASS[self.glass].0, "How much of the game shows through this panel."),
            Row { title: "Colour", value: ACCENTS[self.accent].0, about: "The colour of what is chosen, playing or switched on.", colours: true },
            row("Held trigger", REPEATS[self.repeat].0, "Whether a trigger kept down walks on through the library, and how fast. It speeds up after a second."),
            row("Stay open", STAYS[self.stay].0, "LT and RT together keep this panel up with the D-pad let go, to move in it with the D-pad: how long without a press."),
        ]
    }

    /// The row numbered `row` was taken: it goes to its next value. Gives what to tell the listener.
    pub fn step(&mut self, row: usize) -> Option<String> {
        match row {
            0 => self.words = (self.words + 1) % WORDS.len(),
            1 => self.boost = (self.boost + 1) % BOOSTS.len(),
            2 => self.glass = (self.glass + 1) % GLASS.len(),
            3 => self.accent = (self.accent + 1) % ACCENTS.len(),
            4 => self.repeat = (self.repeat + 1) % REPEATS.len(),
            5 => self.stay = (self.stay + 1) % STAYS.len(),
            _ => return None,
        }
        let rows = self.rows();
        Some(format!("{}: {}", rows[row].title, rows[row].value))
    }

    /// A podcast's episodes get their lines.
    pub fn episodes(&self) -> bool {
        WORDS[self.words].1
    }

    /// Songs get their lyrics.
    pub fn songs(&self) -> bool {
        WORDS[self.words].2
    }

    pub fn gain(&self) -> f32 {
        BOOSTS[self.boost].1
    }

    pub fn ground(&self) -> u8 {
        GLASS[self.glass].1
    }

    pub fn colour(&self) -> Color {
        ACCENTS[self.accent].1
    }

    pub fn repeat(&self) -> Option<(u64, u64)> {
        REPEATS[self.repeat].1
    }

    /// Whether the panel can be kept open (None: no), and for how many seconds without a press (None: until closed).
    pub fn stay(&self) -> Option<Option<u64>> {
        STAYS[self.stay].1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_was_set_is_kept_and_read_back_and_a_spoilt_file_changes_nothing() {
        let first = Prefs::first(true, 3.0);
        assert_eq!(first, Prefs { words: 0, boost: 1, glass: 2, accent: 0, repeat: 1, stay: 2 });
        assert_eq!((first.stay(), Prefs { stay: 0, ..first }.stay(), Prefs { stay: 4, ..first }.stay()), (Some(Some(20)), None, Some(None)));
        assert!(first.episodes() && !first.songs());
        let off = Prefs::first(false, 3.0);
        assert!(!off.episodes() && !off.songs());
        assert_eq!(Prefs::first(false, 10.0).boost, 3);
        let file = std::env::temp_dir().join(format!("radio-prefs-{}.txt", std::process::id()));
        let _ = std::fs::remove_file(&file);
        assert_eq!(Prefs::load(&file, first), first);
        let mut prefs = first;
        for row in 0..ROWS {
            assert!(prefs.step(row).is_some());
        }
        assert_eq!(prefs.step(ROWS), None);
        assert_eq!(prefs, Prefs { words: 1, boost: 2, glass: 3, accent: 1, repeat: 2, stay: 3 });
        assert!(prefs.episodes() && prefs.songs());
        assert!(prefs.save(&file));
        assert_eq!(Prefs::load(&file, first), prefs);
        std::fs::write(&file, "accent = Purple\nboost\nglass = solid\nsomething = else\n").unwrap();
        assert_eq!(Prefs::load(&file, first), Prefs { glass: 0, ..first });
        // What an earlier version wrote, and each of the names.
        std::fs::write(&file, "subtitles = on\n").unwrap();
        assert_eq!(Prefs::load(&file, off).words, 0);
        std::fs::write(&file, "subtitles = off\n").unwrap();
        assert_eq!(Prefs::load(&file, first).words, 3);
        std::fs::write(&file, "subtitles = Songs\n").unwrap();
        assert_eq!(Prefs::load(&file, first).words, 2);
        std::fs::write(&file, "subtitles = Podcasts and songs\n").unwrap();
        assert_eq!(Prefs::load(&file, first).words, 1);
        let _ = std::fs::remove_file(&file);
    }

    #[test]
    fn every_value_comes_round_again_and_is_said() {
        let mut prefs = Prefs::first(true, 0.0);
        assert_eq!(prefs.step(1).as_deref(), Some("Volume boost: +3 dB"));
        assert_eq!((prefs.gain(), prefs.ground(), prefs.colour(), prefs.repeat()), (3.0, 150, ACCENTS[0].1, Some((700, 280))));
        for _ in 0..ACCENTS.len() {
            prefs.step(3);
        }
        assert_eq!(prefs.accent, 0);
        assert_eq!(prefs.step(4).as_deref(), Some("Held trigger: Fast"));
        assert_eq!(prefs.step(4).as_deref(), Some("Held trigger: Off"));
        assert_eq!(prefs.repeat(), None);
        assert!(prefs.rows().iter().all(|row| row.about.ends_with('.')) && prefs.rows()[3].colours);
    }
}
