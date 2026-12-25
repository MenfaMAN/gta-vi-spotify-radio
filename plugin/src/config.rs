//! The settings file next to the plugin. Written with its defaults when it is not there. What the listener
//! sets in the game (the Settings page of the panel) is kept apart, in `prefs`.

use std::path::{Path, PathBuf};

use crate::glass::{Pane, Place};
use crate::keys;
use crate::prefs::{BOOST, OLD_BOOST};

#[derive(Debug, Clone, PartialEq)]
pub struct Config {
    /// With the radio menu open: takes what is chosen. Without: pauses.
    pub play_pause: u32,
    /// With the radio menu open: move through the library. Without: back and forward in what plays.
    pub back: u32,
    pub forward: u32,
    pub previous: u32,
    pub next: u32,
    pub volume_down: u32,
    pub volume_up: u32,
    /// With the radio menu open: back, and on the grid the next kind.
    pub panel: u32,
    pub tune_in: u32,
    /// Saves the song a station of the game's plays to the Liked Songs; 0: no key does.
    pub save_song: u32,
    /// Milliseconds after the last letter of a search until Spotify is asked.
    pub search_pause: u64,
    pub seek_seconds: f64,
    /// Decibels on top of the game's radio level.
    pub volume: f32,
    pub subtitles: bool,
    /// Subtitle files for podcast episodes: a folder for each show, named as the show (see `subtitles`).
    pub subtitles_folder: PathBuf,
    /// Milliseconds the subtitles run behind the audio handed to the game, on top of what the game still holds.
    pub subtitle_delay: f64,
    /// Written before each subtitle line, as the game writes its speakers. Empty: none.
    pub speaker: String,
    /// Also when the game's own Speaker Name setting is off.
    pub speaker_always: bool,
    /// One of the game's colour names, without `COLOR_`.
    pub speaker_color: String,
    /// Writes the game's radio list to the log and its raw bytes to the plugin's folder, for working on the plugin.
    pub debug: bool,
    /// The station that plays Spotify, through Spotify's own player (Soloist) run beside the game.
    pub spotify: bool,
    pub spotify_name: String,
    /// Holds bin\\soloist.exe, data\\ and cache\\. Empty: the folder `soloist` in the plugin's own.
    pub spotify_folder: PathBuf,
    /// The name the car has in the Spotify app's device list.
    pub spotify_device: String,
    /// Played when the account has nothing to carry on with.
    pub spotify_start: String,
    /// Spotify's own volume of the device, 0 to 100.
    pub spotify_volume: u32,
    /// Decibels on top of the station until the listener sets a boost in the game: Spotify evens its
    /// loudness out low.
    pub spotify_gain: f32,
    /// Other radios near the listener that are on a station of ours play it too (their own car when
    /// they stepped out of it, a car going by): the stations are on the air, as the game's own are.
    pub other_radios: bool,
    /// A picture for the station's tile on the radio menu. Empty: the plugin's own.
    pub spotify_logo: PathBuf,
    /// The demo's library with something of it made out to play, and no Spotify at all: for a look at the
    /// panel before an account is set up, and for screenshots.
    pub demo: bool,
    /// With the demo: what the Spotify app on this PC plays is heard on the station, for filming.
    pub demo_sound: bool,
    /// Until the own player is set up, the station plays what the Spotify app on this PC plays.
    pub spotify_app: bool,
    /// Where the music comes from until the listener sets that in the game: which of `prefs::SOURCES`.
    pub source: usize,
    /// The Spotify app on the game's phone: a tile on its home screen.
    pub phone: bool,
    /// Where the phone's glass is on the screen, at the wheel and on foot, when the game cannot say where
    /// the phone is (or `phone_track` is off): the app's page is laid there.
    pub phone_car: Place,
    pub phone_foot: Place,
    /// Debug: a card with coloured corners is laid on the glass whenever the phone is up, to check where
    /// the page will lie.
    pub phone_card: bool,
    /// The glass is found on the screen in every frame from where the phone itself is (`phone_pane` says
    /// where the glass is on the phone); the two places above only serve when that fails.
    pub phone_track: bool,
    pub phone_pane: Pane,
    /// What is kept from the game while the app is open, beside the phone's own buttons key by key.
    pub phone_hold: Hold,
    /// The phone's buttons are also kept from the game between the loader's ticks, by a thread of ours.
    pub phone_guard: bool,
    /// The game is asked, frame by frame, not to act on the actions that leave the phone.
    pub phone_disable: bool,
    /// The app's page is shown by the phone's own screen (as the home screen's picture, the home's tiles
    /// taken away meanwhile), not laid over the game's picture.
    pub phone_inside: bool,
    /// Debug: how a changed page is told to the phone (0: the picture alone, 1: and the field told, 2: two
    /// pictures in turn), what of the home screen is taken away (1 its tiles, 2 the name under them, 4 its
    /// second list), and how much room the page leaves at its top for the phone's own line of time and weather.
    pub phone_hide: i32,
    pub phone_top: i32,
    pub phone_poke: [u64; 5],
    /// While the app is open the game lists prompts of ours (SELECT, BACK) where the home screen's were.
    pub phone_prompts: bool,
    /// Debug: four marks well inside the glass instead of the card, so that the glass's own edge and
    /// picture stay in view: for measuring how the page sits on the glass.
    pub phone_gauge: bool,
    /// How far ahead of the phone's last known place the page is laid, in turns of the game: the place the
    /// game gives is a turn old when the picture is shown.
    pub phone_lead: f32,
    /// Debug: the game's draw order for the page's sprites (0 to 11); -1 leaves it alone.
    pub phone_order: i32,
    /// Debug: tries at drawing into the phone's own render target (0: none).
    pub phone_rt: i32,
    /// Debug: every turn's places written to glass-trace.tsv.
    pub phone_trace: bool,
    /// The page is taken away while the glass moves faster than this (parts of the screen's height a
    /// second), and brought back when it is steady; 0: never.
    pub phone_fade: f32,
}

/// How much of the keyboard is kept from the game while the app is open.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Hold {
    /// At the wheel only the phone's own buttons, so that the keyboard still drives the car; on foot all of it.
    Auto,
    /// All of it, in every frame.
    All,
    /// Only the phone's own buttons, key by key.
    Keys,
    /// All of it only while one of the phone's buttons is down.
    Press,
    /// Nothing at all: for counting what the game does with a button when it gets every press.
    Nothing,
}

pub const FILE: &str = "spotify_radio.ini";

impl Default for Config {
    fn default() -> Config {
        Config {
            play_pause: 0x50,
            back: 0xBC,
            forward: 0xBE,
            previous: keys::PAGE_UP,
            next: keys::PAGE_DOWN,
            volume_down: 0xDB,
            volume_up: 0xDD,
            panel: keys::HOME,
            tune_in: 0x23,
            save_song: 0xBF,
            search_pause: 600,
            seek_seconds: 10.0,
            volume: 0.0,
            subtitles: true,
            subtitles_folder: PathBuf::new(),
            subtitle_delay: 60.0,
            speaker: String::new(),
            speaker_always: true,
            speaker_color: "YELLOW".into(),
            debug: false,
            spotify: true,
            spotify_name: "Spotify".into(),
            spotify_folder: PathBuf::new(),
            spotify_device: "GTA VI car radio".into(),
            spotify_start: String::new(),
            spotify_volume: 100,
            spotify_gain: BOOST,
            other_radios: true,
            spotify_logo: PathBuf::new(),
            demo: false,
            demo_sound: false,
            spotify_app: true,
            source: 0,
            phone: false,
            phone_car: Place::CAR,
            phone_foot: Place::FOOT,
            phone_card: false,
            phone_track: true,
            phone_pane: Pane::PHONE,
            phone_hold: Hold::Auto,
            phone_guard: true,
            phone_disable: false,
            phone_inside: true,
            phone_hide: crate::inside::AS_IT_COMES,
            phone_top: 54,
            phone_poke: [0; 5],
            phone_prompts: true,
            phone_gauge: false,
            phone_lead: 0.0,
            phone_order: -1,
            phone_rt: 0,
            phone_trace: false,
            phone_fade: 0.0,
        }
    }
}

impl Config {
    pub fn load(file: &Path) -> (Config, Vec<String>) {
        match std::fs::read_to_string(file) {
            Ok(text) => parse(&text),
            Err(_) => {
                let config = Config::default();
                let _ = std::fs::write(file, config.write());
                (config, Vec::new())
            }
        }
    }

    fn write(&self) -> String {
        let key = keys::name;
        let yes = |on: bool| if on { "yes" } else { "no" };
        [
            "# The Spotify station on the car radio. Restart the game after a change. What you set on the".to_string(),
            "# Settings page in the game is kept apart from this file.".to_string(),
            "#".to_string(),
            "# Keys, working while the station is tuned in. A letter, a digit, or: Comma Period Minus Equals".to_string(),
            "# LeftBracket RightBracket Space Enter Home End Insert Delete PageUp PageDown Left Right Up Down F1..F12.".to_string(),
            "# Pause.".to_string(),
            format!("play_pause = {}", key(self.play_pause)),
            "# Back and forward in what plays.".to_string(),
            format!("back = {}", key(self.back)),
            format!("forward = {}", key(self.forward)),
            format!("seek_seconds = {}", self.seek_seconds),
            "# The previous and the next song or episode.".to_string(),
            format!("previous = {}", key(self.previous)),
            format!("next = {}", key(self.next)),
            format!("volume_down = {}", key(self.volume_down)),
            format!("volume_up = {}", key(self.volume_up)),
            "# Opens the panel (your library) in the car, and closes it. With the radio menu held open the Down arrow goes in\n# too. In it the arrows move, Enter takes, Backspace goes back. On a pad: the D-pad, A and B.".to_string(),
            format!("panel = {}", key(self.panel)),
            "# Tunes the radio of the car you sit in to the station, without the radio menu.".to_string(),
            format!("tune_in = {}", key(self.tune_in)),
            "# Saves the song one of the game's own stations is playing to your Liked Songs on Spotify. On a pad it is X".to_string(),
            "# with the radio menu held open. Empty: no key.".to_string(),
            format!("save_song = {}", if self.save_song == 0 { String::new() } else { key(self.save_song) }),
            "# Search: milliseconds after the last letter until Spotify is asked, 100 to 5000.".to_string(),
            format!("search_pause = {}", self.search_pause),
            String::new(),
            "# Decibels on top of the game's radio level, -40 to 10.".to_string(),
            format!("volume = {}", self.volume),
            String::new(),
            "# Subtitles for podcast episodes, on the game's own subtitle line. They come from .srt files of".to_string(),
            "# yours: a folder for each show, named as the show, holding <episode number>.srt or".to_string(),
            "# <episode title>.srt. Name the folder that holds those folders here.".to_string(),
            format!("subtitles = {}", yes(self.subtitles)),
            format!("subtitles_folder = {}", self.subtitles_folder.display()),
            "# Later (more) or earlier (less, also below 0) subtitles, in milliseconds.".to_string(),
            format!("subtitle_delay = {}", self.subtitle_delay),
            "# The name before each subtitle line, written as the game writes its speakers. Empty: none.".to_string(),
            format!("speaker = {}", self.speaker),
            "# yes: always. no: only when the game's own Speaker Name setting is on.".to_string(),
            format!("speaker_always = {}", yes(self.speaker_always)),
            "# Its colour, one of the game's: BLUE ORANGE RED GREEN YELLOW PURPLE PINK GOLD TEAL GREY.".to_string(),
            format!("speaker_color = {}", self.speaker_color),
            String::new(),
            "# The station plays whatever the account plays, picked in the game (the panel under the radio".to_string(),
            "# menu) or in the Spotify app, where the car is a device. Spotify's own player, Soloist, runs".to_string(),
            "# beside the game for it; its sound goes to the radio only, not to the speakers.".to_string(),
            format!("spotify = {}", yes(self.spotify)),
            format!("spotify_name = {}", self.spotify_name),
            "# Until that player is set up (the Settings page in the game), the station plays what the".to_string(),
            "# Spotify app on this PC plays: its sound goes to the radio, not to the speakers, while you".to_string(),
            "# listen to the station. no: the Spotify app is never used.".to_string(),
            format!("spotify_app = {}", yes(self.spotify_app)),
            "# Where the music comes from until you set it on the Settings page: Spotify, or YouTube Music (what".to_string(),
            "# its own page plays in a browser window on this PC, opened from the panel in the game).".to_string(),
            format!("source = {}", crate::prefs::SOURCES[self.source]),
            "# The folder with bin\\soloist.exe, data\\ and cache\\. Empty: the folder soloist in the plugin's own.".to_string(),
            format!("spotify_folder = {}", self.spotify_folder.display()),
            "# The name of the car in the Spotify app's device list.".to_string(),
            format!("spotify_device = {}", self.spotify_device),
            "# Played when the account has nothing to carry on with: a Spotify URI.".to_string(),
            format!("spotify_start = {}", self.spotify_start),
            "# Spotify's own volume of the car, 0 to 100.".to_string(),
            format!("spotify_volume = {}", self.spotify_volume),
            "# Decibels on top of the station, -20 to 10, until a boost is set on the Settings page. (3 counts as".to_string(),
            "# not set: earlier versions wrote it here by themselves.)".to_string(),
            format!("spotify_gain = {}", self.spotify_gain),
            "# Whether other radios near you play the station too (your car when you step out of it, a car".to_string(),
            "# going by), as they do the game's own stations: yes or no.".to_string(),
            format!("other_radios = {}", yes(self.other_radios)),
            "# Your own picture for the tile on the radio menu (a square PNG or JPEG). Empty: the plugin's.".to_string(),
            format!("spotify_logo = {}", self.spotify_logo.display()),
            String::new(),
            "# The Spotify app on the game's phone: a tile on its home screen that opens Home, Search, Your".to_string(),
            "# Library and what is playing, worked with the phone's own buttons. Off as it comes: yes switches it on.".to_string(),
            format!("phone = {}", yes(self.phone)),
            "# The app's page is shown by the phone's own screen (the game draws it on the glass). no, or a".to_string(),
            "# game this was not made for: the page is laid over the game's picture where the phone is, as follows.".to_string(),
            format!("phone_inside = {}", yes(self.phone_inside)),
            "# Laid over the picture, the page lies on the glass wherever the hand holds the phone: the game is".to_string(),
            "# asked where the phone is in every frame (not found, the page is not drawn). phone_pane says where".to_string(),
            "# the glass is on the phone (nine numbers in metres along the phone's own axes: the glass's middle,".to_string(),
            "# from there to its right edge, and to its top edge). phone_track = no: a set place on the screen instead.".to_string(),
            format!("phone_track = {}", yes(self.phone_track)),
            format!("phone_pane = {}", self.phone_pane.written()),
            "# Those set places, also used when the game does not say where the phone is: at the wheel (seen".to_string(),
            "# with the driver's eyes) and on foot. Five numbers: the glass's middle from the left and from".to_string(),
            "# the top, its width and its height (all as parts of a 16:9 picture, 0 to 1), and how far it".to_string(),
            "# is turned in degrees (clockwise).".to_string(),
            format!("phone_car = {}", self.phone_car.written()),
            format!("phone_foot = {}", self.phone_foot.written()),
            "# With debug = yes: a card with coloured corners where the page would lie, whenever the phone is".to_string(),
            "# up; and the four lines above are read again while the game runs.".to_string(),
            format!("phone_card = {}", yes(self.phone_card)),
            String::new(),
            "# yes: the demo's library with something of it made out to play, and no Spotify at all. For a".to_string(),
            "# look at the panel before an account is set up, and for screenshots.".to_string(),
            format!("demo = {}", yes(self.demo)),
            "# yes: the demo with the sound of the Spotify app on this PC, for filming.".to_string(),
            format!("demo_sound = {}", yes(self.demo_sound)),
            format!("debug = {}", yes(self.debug)),
            String::new(),
        ]
        .join("\r\n")
    }
}

fn parse(text: &str) -> (Config, Vec<String>) {
    let mut config = Config::default();
    let mut unknown = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        let Some((name, value)) = line.split_once('=').filter(|_| !line.starts_with(['#', ';'])) else {
            continue;
        };
        let (name, value) = (name.trim().to_ascii_lowercase(), value.trim());
        let key = |to: &mut u32, unknown: &mut Vec<String>| match keys::code(value) {
            Some(code) => *to = code,
            None => unknown.push(format!("{name} = {value}")),
        };
        let lower = value.to_ascii_lowercase();
        // Off only when it says so, and on only when it says so.
        let unless_no = !matches!(lower.as_str(), "no" | "off" | "0" | "false");
        let only_yes = matches!(lower.as_str(), "yes" | "on" | "1" | "true");
        match name.as_str() {
            "play_pause" => key(&mut config.play_pause, &mut unknown),
            "back" => key(&mut config.back, &mut unknown),
            "forward" => key(&mut config.forward, &mut unknown),
            "previous" => key(&mut config.previous, &mut unknown),
            "next" => key(&mut config.next, &mut unknown),
            "volume_down" => key(&mut config.volume_down, &mut unknown),
            "volume_up" => key(&mut config.volume_up, &mut unknown),
            "panel" => key(&mut config.panel, &mut unknown),
            "tune_in" => key(&mut config.tune_in, &mut unknown),
            "save_song" if matches!(lower.as_str(), "" | "none" | "no" | "off") => config.save_song = 0,
            "save_song" => key(&mut config.save_song, &mut unknown),
            // A key of 0.4.0 that is no more: not worth a word in the log.
            "keep" => {}
            "search_pause" => config.search_pause = value.parse().ok().map_or(config.search_pause, |pause: u64| pause.clamp(100, 5000)),
            "seek_seconds" => config.seek_seconds = value.parse().ok().filter(|seconds| (1.0..=600.0).contains(seconds)).unwrap_or(config.seek_seconds),
            "volume" => config.volume = value.parse().ok().map_or(config.volume, |volume: f32| volume.clamp(-40.0, 10.0)),
            "subtitles" => config.subtitles = unless_no,
            "subtitles_folder" => config.subtitles_folder = PathBuf::from(value),
            "subtitle_delay" => config.subtitle_delay = value.parse().ok().map_or(config.subtitle_delay, |delay: f64| delay.clamp(-2000.0, 5000.0)),
            "speaker" => config.speaker = value.to_string(),
            "speaker_always" => config.speaker_always = unless_no,
            "speaker_color" if !value.is_empty() => config.speaker_color = value.to_ascii_uppercase(),
            "speaker_color" => {}
            "spotify" => config.spotify = unless_no,
            "spotify_name" if !value.is_empty() => config.spotify_name = value.to_string(),
            "spotify_device" if !value.is_empty() => config.spotify_device = value.to_string(),
            "spotify_name" | "spotify_device" => {}
            "spotify_folder" => config.spotify_folder = PathBuf::from(value),
            "spotify_start" => config.spotify_start = value.to_string(),
            "spotify_volume" => config.spotify_volume = value.parse().ok().map_or(config.spotify_volume, |volume: u32| volume.min(100)),
            "spotify_gain" => config.spotify_gain = value.parse().ok().filter(|gain| *gain != OLD_BOOST).map_or(config.spotify_gain, |gain: f32| gain.clamp(-20.0, 10.0)),
            "spotify_logo" => config.spotify_logo = PathBuf::from(value),
            "spotify_app" => config.spotify_app = unless_no,
            "source" => match crate::prefs::source(value) {
                Some(source) => config.source = source,
                None => unknown.push(format!("{name} = {value}")),
            },
            "phone" => config.phone = only_yes,
            "phone_car" | "phone_foot" => match Place::read(value) {
                Some(place) if name == "phone_car" => config.phone_car = place,
                Some(place) => config.phone_foot = place,
                None => unknown.push(format!("{name} = {value}")),
            },
            // Of an earlier build, when the page did not follow the phone: read over.
            "phone_foot_down" | "phone_look_down" => {}
            "phone_card" => config.phone_card = only_yes,
            "phone_track" => config.phone_track = unless_no,
            // For trying in the game only (not written into the file): auto, all, keys, press.
            "phone_hold" => {
                config.phone_hold = match lower.as_str() {
                    "all" => Hold::All,
                    "keys" => Hold::Keys,
                    "press" => Hold::Press,
                    "none" => Hold::Nothing,
                    _ => Hold::Auto,
                }
            }
            // For trying in the game only: `no` leaves the hold to the script's own asking, once a tick.
            "phone_guard" => config.phone_guard = unless_no,
            "phone_disable" => config.phone_disable = only_yes,
            "phone_gauge" => config.phone_gauge = only_yes,
            "phone_inside" => config.phone_inside = unless_no,
            // Debug: "0:90:1:0" writes one byte 0 at 0x90 of the home screen's object (name 0; another registered
            // object by its name's hash), all four in hex.
            "phone_poke" => {
                let parts: Vec<u64> = value.split(':').filter_map(|part| u64::from_str_radix(part.trim(), 16).ok()).collect();
                // A fifth number: the field is a pointer, and the write goes that far into what it points to
                // (kept as one more, 0 being none). A size of 0 only writes down what is there.
                config.phone_poke = match parts[..] {
                    [name, at, size, what] => [name, at, size, what, 0],
                    [name, at, size, what, inner] => [name, at, size, what, inner + 1],
                    _ => [0; 5],
                };
            }
            "phone_prompts" => config.phone_prompts = unless_no,
            "phone_hide" => config.phone_hide = value.parse().unwrap_or(crate::inside::AS_IT_COMES),
            "phone_top" => config.phone_top = value.parse().ok().map_or(54, |top: i32| top.clamp(0, 200)),
            "phone_trace" => config.phone_trace = only_yes,
            "phone_lead" => config.phone_lead = value.parse().ok().map_or(config.phone_lead, |lead: f32| lead.clamp(-1.0, 3.0)),
            "phone_fade" => config.phone_fade = value.parse().ok().map_or(config.phone_fade, |fade: f32| fade.clamp(0.0, 10.0)),
            "phone_order" => config.phone_order = value.parse().ok().map_or(config.phone_order, |order: i32| order.clamp(-1, 11)),
            "phone_rt" => config.phone_rt = value.parse().unwrap_or(0),
            "phone_pane" => match Pane::read(value) {
                Some(pane) => config.phone_pane = pane,
                None => unknown.push(format!("{name} = {value}")),
            },
            "other_radios" => config.other_radios = only_yes,
            "demo" => config.demo = only_yes,
            "demo_sound" => config.demo_sound = only_yes,
            "debug" => config.debug = only_yes,
            _ => unknown.push(line.to_string()),
        }
    }
    (config, unknown)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_file_written_reads_back_as_itself() {
        let config = Config { play_pause: keys::SPACE, volume: -3.5, subtitles: false, subtitles_folder: "D:\\Subtitles".into(), debug: true, speaker: "Host".into(), speaker_always: false, speaker_color: "TEAL".into(), spotify: false, spotify_folder: "F:\\Soloist".into(), spotify_volume: 60, spotify_gain: -2.5, other_radios: false, spotify_logo: "D:\\Art\\mine.png".into(), demo: true, demo_sound: true, spotify_app: false, source: 1, phone: false, phone_car: Place { x: 0.7, y: 0.5, w: 0.2, h: 0.6, turn: -2.5 }, phone_foot: Place { turn: 12.0, ..Place::FOOT }, phone_card: true, phone_track: false, phone_pane: Pane { middle: [0.0, 0.004, 0.01], right: [0.035, 0.0, 0.0], up: [0.0, 0.0, 0.07] }, ..Config::default() };
        assert_eq!(parse(&config.write()), (config, Vec::new()));
        assert_eq!(parse(&Config::default().write()), (Config::default(), Vec::new()));
        let gain = |text: &str| parse(text).0.spotify_gain;
        assert_eq!((gain(""), gain("spotify_gain = 3"), gain("spotify_gain = 0"), gain("spotify_gain = 40")), (6.0, 6.0, 0.0, 10.0));
    }

    #[test]
    fn what_cannot_be_read_is_named_and_left_at_its_default() {
        let (config, unknown) = parse("next = Banana\nvolume = 99\n; note\nwhat = this\nback=j");
        assert_eq!(unknown, ["next = Banana", "what = this"]);
        // A place that is not five sound numbers is named and the built-in one stays.
        let (places, named) = parse("phone_car = 0.7 0.5 0.2\nphone_foot = 0.4,0.5,0.2,0.6,8\nphone = no\nphone_look_down = -10 -30\nphone_pane = 1 2 3");
        assert_eq!(named, ["phone_car = 0.7 0.5 0.2", "phone_pane = 1 2 3"]);
        assert_eq!((places.phone_car, places.phone_foot, places.phone), (Place::CAR, Place { x: 0.4, y: 0.5, w: 0.2, h: 0.6, turn: 8.0 }, false));
        assert_eq!((config.next, config.volume, config.back), (keys::PAGE_DOWN, 10.0, 0x4A));
        let (sources, named) = parse("source = youtube music\nsource = Deezer");
        assert_eq!((sources.source, named), (1, vec!["source = Deezer".to_string()]));
        assert_eq!(config.source, 0);
        // The key that saves a song can be none at all.
        for (text, key) in [("save_song =", 0), ("save_song = none", 0), ("save_song = F7", 0x76), ("", 0xBF)] {
            let (config, unknown) = parse(text);
            assert_eq!((config.save_song, unknown.len(), parse(&config.write()).0.save_song), (key, 0, key));
        }
    }
}
