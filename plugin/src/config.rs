//! The settings file next to the plugin. Written with its defaults when it is not there. What the listener
//! sets in the game (the Settings page of the panel) is kept apart, in `prefs`.

use std::path::{Path, PathBuf};

use crate::keys;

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
    /// Until the own player is set up, the station plays what the Spotify app on this PC plays.
    pub spotify_app: bool,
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
            spotify_gain: 3.0,
            other_radios: true,
            spotify_logo: PathBuf::new(),
            demo: false,
            spotify_app: true,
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
            "# Pause. With the radio menu open: take what is chosen.".to_string(),
            format!("play_pause = {}", key(self.play_pause)),
            "# Back and forward in what plays. With the radio menu open: move through the library.".to_string(),
            format!("back = {}", key(self.back)),
            format!("forward = {}", key(self.forward)),
            format!("seek_seconds = {}", self.seek_seconds),
            "# The previous and the next song or episode.".to_string(),
            format!("previous = {}", key(self.previous)),
            format!("next = {}", key(self.next)),
            format!("volume_down = {}", key(self.volume_down)),
            format!("volume_up = {}", key(self.volume_up)),
            "# With the radio menu open: back, and on the grid the next kind (Playlists, Podcasts, Albums, Settings).".to_string(),
            format!("panel = {}", key(self.panel)),
            "# Tunes the radio of the car you sit in to the station, without the radio menu.".to_string(),
            format!("tune_in = {}", key(self.tune_in)),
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
            "# The folder with bin\\soloist.exe, data\\ and cache\\. Empty: the folder soloist in the plugin's own.".to_string(),
            format!("spotify_folder = {}", self.spotify_folder.display()),
            "# The name of the car in the Spotify app's device list.".to_string(),
            format!("spotify_device = {}", self.spotify_device),
            "# Played when the account has nothing to carry on with: a Spotify URI.".to_string(),
            format!("spotify_start = {}", self.spotify_start),
            "# Spotify's own volume of the car, 0 to 100.".to_string(),
            format!("spotify_volume = {}", self.spotify_volume),
            "# Decibels on top of the station, -20 to 10, until a boost is set on the Settings page.".to_string(),
            format!("spotify_gain = {}", self.spotify_gain),
            "# Whether other radios near you play the station too (your car when you step out of it, a car".to_string(),
            "# going by), as they do the game's own stations: yes or no.".to_string(),
            format!("other_radios = {}", yes(self.other_radios)),
            "# Your own picture for the tile on the radio menu (a square PNG or JPEG). Empty: the plugin's.".to_string(),
            format!("spotify_logo = {}", self.spotify_logo.display()),
            String::new(),
            "# yes: the demo's library with something of it made out to play, and no Spotify at all. For a".to_string(),
            "# look at the panel before an account is set up, and for screenshots.".to_string(),
            format!("demo = {}", yes(self.demo)),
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
            "spotify_gain" => config.spotify_gain = value.parse().ok().map_or(config.spotify_gain, |gain: f32| gain.clamp(-20.0, 10.0)),
            "spotify_logo" => config.spotify_logo = PathBuf::from(value),
            "spotify_app" => config.spotify_app = unless_no,
            "other_radios" => config.other_radios = only_yes,
            "demo" => config.demo = only_yes,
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
        let config = Config { play_pause: keys::SPACE, volume: -3.5, subtitles: false, subtitles_folder: "D:\\Subtitles".into(), debug: true, speaker: "Host".into(), speaker_always: false, speaker_color: "TEAL".into(), spotify: false, spotify_folder: "F:\\Soloist".into(), spotify_volume: 60, spotify_gain: -2.5, other_radios: false, spotify_logo: "D:\\Art\\mine.png".into(), demo: true, spotify_app: false, ..Config::default() };
        assert_eq!(parse(&config.write()), (config, Vec::new()));
        assert_eq!(parse(&Config::default().write()), (Config::default(), Vec::new()));
    }

    #[test]
    fn what_cannot_be_read_is_named_and_left_at_its_default() {
        let (config, unknown) = parse("next = Banana\nvolume = 99\n; note\nwhat = this\nback=j");
        assert_eq!(unknown, ["next = Banana", "what = this"]);
        assert_eq!((config.next, config.volume, config.back), (keys::PAGE_DOWN, 10.0, 0x4A));
    }
}
