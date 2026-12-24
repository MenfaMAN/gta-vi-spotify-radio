//! Where the station's sound comes from: Spotify's own player run beside the game (`soloist`), which the
//! listener sets up once, or, until they have, the Spotify app on this PC (`desktop`). The rest of the
//! station asks here and does not care which.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::desktop::Desktop;
use crate::soloist::{App, Link, Now, Soloist};

/// Whether the station takes its sound from the Spotify app, with the own player standing like `link`.
/// `lite`: the app may be used at all. `was`: it is used now.
///
/// The app serves while the own player is not set up (no program, or no key). A player that is starting
/// or does not answer changes nothing: one without a key is started over every few seconds. A player
/// that runs takes over.
pub fn from_app(lite: bool, link: &Link, was: bool) -> bool {
    lite && match link {
        Link::Missing(_) | Link::NeedsKey => true,
        Link::Starting | Link::Down(_) => was,
        Link::NeedsPairing | Link::Ready => false,
    }
}

pub struct Sound {
    own: Arc<Soloist>,
    /// None when the settings file says the app is not to be used.
    app: Option<Arc<Desktop>>,
    from_app: AtomicBool,
}

impl Sound {
    pub fn new(own: Arc<Soloist>, app: Option<Arc<Desktop>>) -> Sound {
        Sound { own, app, from_app: AtomicBool::new(false) }
    }

    /// The own player is not started at all (the demo with sound): the app serves from the first moment.
    pub fn from_the_app(&self) {
        self.from_app.store(true, Ordering::Relaxed);
    }

    /// The own player: what is set up on the Settings page.
    pub fn own(&self) -> &Arc<Soloist> {
        &self.own
    }

    /// Chooses where the sound comes from, as the own player stands now. Asked now and then, never by the
    /// game's audio. Gives whether it is the app.
    pub fn choose(&self) -> bool {
        let from = from_app(self.app.is_some(), &self.own.link(), self.from_app.load(Ordering::Relaxed));
        self.from_app.store(from, Ordering::Relaxed);
        if let Some(app) = &self.app {
            app.want(from);
        }
        from
    }

    /// The Spotify app's side, used or not; None when it is switched off.
    pub fn app_itself(&self) -> Option<&Arc<Desktop>> {
        self.app.as_ref()
    }

    /// The app, while the sound is taken from it.
    fn app(&self) -> Option<&Arc<Desktop>> {
        self.app.as_ref().filter(|_| self.from_app.load(Ordering::Relaxed))
    }

    /// Where the Spotify app stands, when the station takes its sound from it.
    pub fn from(&self) -> App {
        self.app().map_or(App::NotUsed, |app| app.app())
    }

    /// The game wants `out.len() / 2` frames now. Never waits: what is not ready is silence.
    pub fn fill(&self, out: &mut [i16], own: bool) {
        match self.app() {
            Some(app) => app.fill(out, own),
            None => self.own.fill(out, own),
        }
    }

    pub fn now(&self) -> Now {
        self.app().map_or_else(|| self.own.now(), |app| app.now())
    }

    /// How the own player stands.
    pub fn link(&self) -> Link {
        self.own.link()
    }

    /// The cover of what the app plays, once after it changed: its name and the picture's file.
    pub fn take_cover(&self) -> Option<(String, Arc<Vec<u8>>)> {
        self.app()?.take_cover()
    }

    /// Pauses or carries on. Gives whether it is paused now.
    pub fn toggle_pause(&self) -> bool {
        self.app().map_or_else(|| self.own.toggle_pause(), |app| app.toggle_pause())
    }

    pub fn skip(&self, forward: bool) {
        match self.app() {
            Some(app) => app.skip(forward),
            None => self.own.skip(forward),
        }
    }

    /// False when what plays cannot be moved in.
    pub fn seek_by(&self, seconds: f64) -> bool {
        match self.app() {
            Some(app) => app.seek_by(seconds),
            None => {
                self.own.seek_by(seconds);
                true
            }
        }
    }

    /// One step louder or quieter. Gives the volume, 0 to 100.
    pub fn step_volume(&self, up: bool) -> u32 {
        self.app().map_or_else(|| self.own.step_volume(up), |app| app.step_volume(up))
    }

    /// Gives whether shuffle is on now; None when what plays cannot be shuffled.
    pub fn toggle_shuffle(&self) -> Option<bool> {
        self.app().map_or_else(|| self.own.toggle_shuffle(), |app| app.toggle_shuffle())
    }

    /// Starts `uri` on the own player. False while the sound is the app's: it plays what is picked in it.
    pub fn play(&self, uri: &str) -> bool {
        if self.app().is_some() {
            return false;
        }
        self.own.play(uri);
        true
    }

    /// Something was started on the own player from elsewhere at the listener's wish.
    pub fn started(&self) {
        self.own.started();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::soloist::Settings;

    #[test]
    fn the_app_serves_until_the_own_player_runs_and_never_when_it_is_switched_off() {
        let (missing, down) = (Link::Missing("not there".into()), Link::Down("ended".into()));
        for link in [&missing, &Link::NeedsKey] {
            assert!(from_app(true, link, false) && from_app(true, link, true));
        }
        // A player without a key is started over every few seconds: the app stays the source meanwhile.
        for link in [&Link::Starting, &down] {
            assert!(from_app(true, link, true) && !from_app(true, link, false));
        }
        // A player that runs takes over, also one that waits to be picked in the Spotify app.
        for link in [&Link::NeedsPairing, &Link::Ready] {
            assert!(!from_app(true, link, true) && !from_app(true, link, false));
        }
        for link in [&missing, &Link::NeedsKey, &Link::Starting, &down, &Link::NeedsPairing, &Link::Ready] {
            assert!(!from_app(false, link, true) && !from_app(false, link, false));
        }
    }

    #[test]
    fn with_the_app_switched_off_everything_goes_to_the_own_player() {
        let settings = Settings { folder: Default::default(), device: String::new(), start: String::new(), volume: 80, log_file: Default::default() };
        let sound = Sound::new(Arc::new(Soloist::new(settings, |_| {})), None);
        assert!(!sound.choose());
        assert_eq!((sound.from(), sound.now().volume, sound.step_volume(true)), (App::NotUsed, 80, 88));
        assert!(sound.take_cover().is_none() && sound.play("spotify:track:1") && sound.seek_by(5.0));
        let mut out = [7i16; 4];
        sound.fill(&mut out, true);
        assert_eq!((out, sound.now().heard), ([0; 4], true));
    }

    #[test]
    fn with_no_own_player_the_app_is_asked_and_a_closed_app_plays_nothing() {
        let settings = Settings { folder: Default::default(), device: String::new(), start: String::new(), volume: 80, log_file: Default::default() };
        let app = Arc::new(Desktop::new(std::env::temp_dir().join("radio-sound-test-no-such-note.txt"), 64, |_| {}));
        let sound = Sound::new(Arc::new(Soloist::new(settings, |_| {})), Some(app.clone()));
        // Nothing is known of the own player yet: it is not passed over.
        assert!(!sound.choose());
        assert_eq!(sound.from(), App::NotUsed);
        // Nobody looks for the app in this test: it counts as closed, and nothing crashes or plays.
        app.want(true);
        let now = app.now();
        assert_eq!((now.app, now.uri.as_str(), now.paused, now.volume), (App::Closed, "", true, 64));
        // Asked to carry on with nobody hearing the station, it stays paused: the app is not set playing aloud.
        assert!(app.toggle_pause() && !app.seek_by(5.0) && app.toggle_shuffle().is_none() && app.take_cover().is_none());
        assert_eq!(app.step_volume(false), 56);
        let mut out = [7i16; 4];
        app.fill(&mut out, true);
        assert_eq!((out, app.now().heard, app.holding()), ([0; 4], true, false));
    }
}
