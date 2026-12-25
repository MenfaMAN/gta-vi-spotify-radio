//! What the listener sets for the Spotify station on its Settings page in the radio menu: kept in a file
//! of its own in the plugin's folder, so that installing the plugin again does not undo it.

use std::path::Path;

pub type Color = [u8; 4];

/// Decibels the station is louder than the game's own level.
pub const BOOSTS: [(&str, f32); 4] = [("Off", 0.0), ("+3 dB", 3.0), ("+6 dB", 6.0), ("+9 dB", 9.0)];
/// What the boost is until the listener sets one.
pub const BOOST: f32 = 6.0;
/// What it was up to 0.8.0, which wrote it into both files by itself: found there, it was nobody's wish.
pub const OLD_BOOST: f32 = 3.0;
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
/// Whose words go on the game's subtitle line: the name, then whether a podcast's episodes and whether songs.
/// Songs come second: their words are asked of a service outside (LRCLIB), so the listener switches them on.
pub const WORDS: [(&str, bool, bool); 4] = [("Podcasts", true, false), ("Podcasts and songs", true, true), ("Songs", false, true), ("Off", false, false)];
/// The listener is in the panel: for how many seconds without a press it stays, or until it is closed.
pub const STAYS: [(&str, Option<u64>); 4] = [("5 s", Some(5)), ("10 s", Some(10)), ("20 s", Some(20)), ("Until closed", None)];
/// Where the station's music comes from: Spotify (the own player, or the app on this PC), or the YouTube
/// Music window (`ytmusic`).
pub const SOURCES: [&str; 2] = ["Spotify", "YouTube Music"];
pub const WINDOW: usize = 1;
/// The rows of the page that are settings, in order (the account's rows come before them).
pub const ROWS: usize = 6;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Prefs {
    /// Which of `WORDS`.
    pub words: usize,
    pub boost: usize,
    pub glass: usize,
    pub accent: usize,
    /// Which of `STAYS`.
    pub stay: usize,
    /// Which of `SOURCES`.
    pub source: usize,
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
        Prefs { words: if subtitles { 0 } else { WORDS.len() - 1 }, boost, glass: 2, accent: 0, stay: 1, source: 0 }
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
                // Its name up to 0.8.0, when any other row set wrote the default with it.
                "boost" => prefs.boost = among(&BOOSTS.map(|(name, _)| name)).filter(|boost| BOOSTS[*boost].1 != OLD_BOOST).unwrap_or(prefs.boost),
                "volume_boost" => prefs.boost = among(&BOOSTS.map(|(name, _)| name)).unwrap_or(prefs.boost),
                "glass" => prefs.glass = among(&GLASS.map(|(name, _)| name)).unwrap_or(prefs.glass),
                "accent" => prefs.accent = among(&ACCENTS.map(|(name, _)| name)).unwrap_or(prefs.accent),
                "stay" => prefs.stay = among(&STAYS.map(|(name, _)| name)).unwrap_or(prefs.stay),
                "source" => prefs.source = source(value).unwrap_or(prefs.source),
                _ => {}
            }
        }
        prefs
    }

    pub fn save(&self, file: &Path) -> bool {
        let text = format!(
            "subtitles = {}\nvolume_boost = {}\nglass = {}\naccent = {}\nstay = {}\nsource = {}\n",
            WORDS[self.words].0,
            BOOSTS[self.boost].0,
            GLASS[self.glass].0,
            ACCENTS[self.accent].0,
            STAYS[self.stay].0,
            SOURCES[self.source]
        );
        std::fs::write(file, text).is_ok()
    }

    pub fn rows(&self) -> [Row; ROWS] {
        let row = |title, value, about| Row { title, value, about, colours: false };
        let boost = if self.window() { "Makes the music louder beside the game's own stations." } else { "Spotify plays quieter than the game's own stations: this makes up for it." };
        [
            row("Subtitles", WORDS[self.words].0, "Podcast episodes you have a subtitle file for. With songs: their lyrics in time, asked of lrclib.net by title and artist."),
            row("Volume boost", BOOSTS[self.boost].0, boost),
            row("Panel", GLASS[self.glass].0, "How much of the game shows through this panel."),
            Row { title: "Colour", value: ACCENTS[self.accent].0, about: "The colour of what is chosen, playing or switched on.", colours: true },
            row("Closes by itself", STAYS[self.stay].0, "With a keyboard: how long this panel stays without a press. On a controller it stays while you hold Left."),
            row("Music from", SOURCES[self.source], "Spotify, or what a YouTube Music window on this PC plays: no library here for that one, its songs are picked in its window."),
        ]
    }

    /// The row numbered `row` was taken: it goes to its next value. Gives what to tell the listener.
    pub fn step(&mut self, row: usize) -> Option<String> {
        match row {
            0 => self.words = (self.words + 1) % WORDS.len(),
            1 => self.boost = (self.boost + 1) % BOOSTS.len(),
            2 => self.glass = (self.glass + 1) % GLASS.len(),
            3 => self.accent = (self.accent + 1) % ACCENTS.len(),
            4 => self.stay = (self.stay + 1) % STAYS.len(),
            5 => self.source = (self.source + 1) % SOURCES.len(),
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

    /// The music comes from the YouTube Music window.
    pub fn window(&self) -> bool {
        self.source == WINDOW
    }

    /// For how many seconds without a press the panel stays; None: until closed.
    pub fn stay(&self) -> Option<u64> {
        STAYS[self.stay].1
    }
}

/// Which of `SOURCES` a settings file names, however it is written: `YouTube Music`, `youtube_music`.
pub fn source(name: &str) -> Option<usize> {
    let bare = |name: &str| name.chars().filter(|letter| letter.is_ascii_alphanumeric()).collect::<String>().to_ascii_lowercase();
    SOURCES.iter().position(|known| bare(known) == bare(name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_was_set_is_kept_and_read_back_and_a_spoilt_file_changes_nothing() {
        let first = Prefs::first(true, 3.0);
        assert_eq!(first, Prefs { words: 0, boost: 1, glass: 2, accent: 0, stay: 1, source: 0 });
        assert_eq!((first.stay(), Prefs { stay: 3, ..first }.stay()), (Some(10), None));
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
        assert_eq!(prefs, Prefs { words: 1, boost: 2, glass: 3, accent: 1, stay: 2, source: 1 });
        assert!(prefs.window() && !first.window());
        assert!(prefs.episodes() && prefs.songs());
        assert!(prefs.save(&file));
        assert_eq!(Prefs::load(&file, first), prefs);
        // With what 0.4.0 wrote and is no more among it.
        std::fs::write(&file, "accent = Purple\nboost\nglass = solid\nsomething = else\nrepeat = Off\nstay = 40 s\n").unwrap();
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
        // A file from before there was a choice leaves it at Spotify; a source we do not know changes nothing.
        assert_eq!(Prefs::load(&file, first).source, 0);
        for (text, is) in [("source = YouTube Music\n", 1), ("source = youtube_music\n", 1), ("source = spotify\n", 0), ("source = SoundCloud\n", 0)] {
            std::fs::write(&file, text).unwrap();
            assert_eq!(Prefs::load(&file, first).source, is, "{text}");
        }
        let _ = std::fs::remove_file(&file);
    }

    #[test]
    fn the_old_boost_is_not_taken_for_a_wish_but_a_set_one_is() {
        let first = Prefs::first(true, BOOST);
        assert_eq!((first.gain(), BOOST), (6.0, 6.0));
        let file = std::env::temp_dir().join(format!("radio-prefs-boost-{}.txt", std::process::id()));
        for (text, gain) in [("boost = +3 dB\n", 6.0), ("boost = Off\n", 0.0), ("boost = +9 dB\n", 9.0), ("volume_boost = +3 dB\n", 3.0), ("volume_boost = loud\n", 6.0)] {
            std::fs::write(&file, text).unwrap();
            assert_eq!(Prefs::load(&file, first).gain(), gain, "{text}");
        }
        // Set back to +3 dB on the page, it stays there.
        let set = Prefs { boost: 1, ..first };
        assert!(set.save(&file));
        assert_eq!(Prefs::load(&file, first), set);
        let _ = std::fs::remove_file(&file);
    }

    #[test]
    fn every_value_comes_round_again_and_is_said() {
        let mut prefs = Prefs::first(true, 0.0);
        assert_eq!(prefs.step(1).as_deref(), Some("Volume boost: +3 dB"));
        assert_eq!((prefs.gain(), prefs.ground(), prefs.colour()), (3.0, 150, ACCENTS[0].1));
        for _ in 0..ACCENTS.len() {
            prefs.step(3);
        }
        assert_eq!(prefs.accent, 0);
        assert_eq!(prefs.step(4).as_deref(), Some("Closes by itself: 20 s"));
        assert_eq!((prefs.step(5).as_deref(), prefs.step(5).as_deref()), (Some("Music from: YouTube Music"), Some("Music from: Spotify")));
        assert!(prefs.rows().iter().all(|row| row.about.ends_with('.')) && prefs.rows()[3].colours);
    }
}
