//! Reads in the game what the page "Is it working?" says (`check`). Asked only while the settings are in view,
//! on the game's script thread; nothing here waits on Spotify or asks it for anything.

use std::time::{Duration, Instant};

use crate::check::{self, Facts, Headphones, Line, Sounds, State, Version};
use crate::connect::Connect;
use crate::larp::{self, ears::Ears};
use crate::library::Library;
use crate::sound::Sound;
use crate::vicehook;

/// The wardrobe is gone through this often at most: it has hundreds of things.
const WARDROBE_EVERY: Duration = Duration::from_secs(5);
/// A song that plays and is not heard for this long is a fault; a start or a change of song takes less.
const PATIENCE: Duration = Duration::from_secs(4);

/// What is asked of the station each time.
pub struct Station<'a> {
    pub sound: &'a Sound,
    pub connect: &'a Connect,
    pub library: &'a Library,
    /// The other device Spotify plays on.
    pub elsewhere: Option<String>,
    pub tuned: bool,
    pub demo: bool,
}

#[derive(Default)]
pub struct Checker {
    version: Option<Version>,
    headphones: Option<Headphones>,
    looked_at: Option<Instant>,
    /// How long that took, for the log.
    took: Duration,
    /// Since when a song plays that is not heard.
    unheard: Option<Instant>,
    /// The page was open the last time, and what the log was last told of it.
    said: Option<Vec<(State, String)>>,
}

impl Checker {
    /// The page's lines as things stand now. `open`: the page itself is in view; what it says goes to the log
    /// then, for whoever is asked for help.
    pub fn lines(&mut self, station: &Station, take: &str, device: &str, open: bool, now: Instant) -> Vec<Line> {
        if self.version.is_none() {
            self.version = version(larp::build(), larp::subtitle::available());
        }
        if self.looked_at.is_none_or(|at| now.duration_since(at) >= WARDROBE_EVERY) {
            self.looked_at = Some(now);
            self.headphones = larp::ears::known().map(|ears| match ears {
                Ears::Without => Headphones::NoneOwned,
                Ears::Off => Headphones::Off,
                Ears::On => Headphones::On,
            });
            self.took = now.elapsed();
        }
        let playing = station.sound.now();
        let (asked, sounding) = station.sound.hearing();
        let sounds = self.sounds(&Heard { picked: !playing.uri.is_empty(), paused: playing.paused, elsewhere: station.elsewhere.clone(), asked: station.tuned && asked, sounding: station.tuned && sounding }, now);
        let (app, player, login) = station.connect.stands();
        let facts = Facts { version: self.version, vise: Some(larp::vise_answers()), app, player, login, answered: station.library.answered(), headphones: self.headphones, sounds, demo: station.demo };
        let lines = check::lines(&facts, take, device).to_vec();
        self.tell(&lines, open);
        lines
    }

    fn sounds(&mut self, heard: &Heard, now: Instant) -> Sounds {
        let should = heard.picked && !heard.paused && heard.elsewhere.is_none() && !heard.sounding;
        self.unheard = if should { self.unheard.or(Some(now)) } else { None };
        match (&heard.elsewhere, self.unheard) {
            (Some(other), _) => Sounds::Elsewhere(other.clone()),
            _ if !heard.picked => Sounds::NothingPicked,
            _ if heard.paused => Sounds::Paused,
            (None, None) => Sounds::Flows,
            (None, Some(since)) if now.duration_since(since) < PATIENCE => Sounds::Waiting,
            _ if heard.asked => Sounds::Silent,
            _ => Sounds::NotAsked,
        }
    }

    /// Never a name: whose library it is stays out of the log.
    fn tell(&mut self, lines: &[Line], open: bool) {
        if !open {
            self.said = None;
            return;
        }
        let said: Vec<(State, String)> = lines.iter().map(|line| (line.state, if line.value.starts_with("Connected as") { "Connected".to_string() } else { line.value.clone() })).collect();
        if self.said.as_ref() != Some(&said) {
            let words: Vec<String> = lines.iter().zip(&said).map(|(line, (state, value))| format!("{}: {state:?} ({value})", line.title)).collect();
            vicehook::log(&format!("Spotify: is it working: {}; the wardrobe was read in {:.1} ms", words.join("; "), self.took.as_secs_f64() * 1000.0));
            self.said = Some(said);
        }
    }
}

/// What is heard, as the station knows it.
struct Heard {
    picked: bool,
    paused: bool,
    elsewhere: Option<String>,
    /// The listener's own radio asks for the station's sound.
    asked: bool,
    /// It was given some that is not silence.
    sounding: bool,
}

/// By the stamp in the game's own header. `whole`: the last of what is looked for in the game, the subtitle line,
/// is there; without the rest there is no station at all, and no page to say so on.
fn version(build: Option<u32>, whole: bool) -> Option<Version> {
    build.map(|build| if build == larp::BUILD { Version::Ours } else { Version::Other { whole } })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sound_is_said_to_flow_only_while_the_listeners_radio_is_given_some() {
        let (mut checker, start) = (Checker::default(), Instant::now());
        let after = |seconds: u64| start + Duration::from_secs(seconds);
        let heard = |asked: bool, sounding: bool| Heard { picked: true, paused: false, elsewhere: None, asked, sounding };
        assert_eq!(checker.sounds(&heard(true, true), start), Sounds::Flows);
        // It stops: a moment's grace, then it is told by what is missing.
        assert_eq!(checker.sounds(&heard(true, false), after(1)), Sounds::Waiting);
        assert_eq!(checker.sounds(&heard(true, false), after(4)), Sounds::Waiting);
        assert_eq!(checker.sounds(&heard(true, false), after(5)), Sounds::Silent);
        assert_eq!(checker.sounds(&heard(false, false), after(6)), Sounds::NotAsked);
        assert_eq!(checker.sounds(&heard(true, true), after(7)), Sounds::Flows);
        // Paused, or playing elsewhere, nothing is expected, and the grace begins anew after it.
        assert_eq!(checker.sounds(&heard(true, false), after(8)), Sounds::Waiting);
        assert_eq!(checker.sounds(&Heard { paused: true, ..heard(false, false) }, after(20)), Sounds::Paused);
        assert_eq!(checker.sounds(&heard(false, false), after(21)), Sounds::Waiting);
        assert_eq!(checker.sounds(&Heard { elsewhere: Some("a phone".into()), paused: true, ..heard(false, false) }, after(30)), Sounds::Elsewhere("a phone".into()));
        assert_eq!(checker.sounds(&Heard { picked: false, paused: true, ..heard(false, false) }, after(31)), Sounds::NothingPicked);
    }

    #[test]
    fn the_version_is_told_by_the_stamp_and_not_by_guess() {
        assert_eq!((version(None, true), version(Some(larp::BUILD), false)), (None, Some(Version::Ours)));
        assert_eq!((version(Some(7), true), version(Some(7), false)), (Some(Version::Other { whole: true }), Some(Version::Other { whole: false })));
    }
}
