//! The Spotify station in the game: its lines on the radio menu, the pad and the keys while it is tuned in,
//! and the subtitle line. The sound and the link to Spotify are `sound`: the own player, or until that is
//! set up the Spotify app on this PC.

use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use crate::browse::{Asked, Browser, Key, SETTINGS};
use crate::chord::{Asked as Pressed, Chord};
use crate::config::Config;
use crate::connect::Connect;
use crate::cues::{self, Cue};
use crate::audio::RATE;
use crate::keys::{self, Keyboard};
use crate::paint::clock;
use crate::covers::Covers;
use crate::glass::Did;
use crate::phone::Phone;
use crate::larp::sprite::Picture;
use crate::library::{Library, Source};
use crate::plugin::{FIRST, LINE, RADIO, SPOTIFY_GAIN, SPOTIFY_TUNED};
use crate::sound::Sound;
use crate::prefs::{self, Prefs};
use crate::remote::{Remote, Way};
use crate::screen::{self, HEIGHT, Hints, Look, Screen, WIDTH};
use crate::soloist::{App, Link, Now};
use crate::{folder, larp, subtitles, vicehook};
use crate::grid;
use crate::stay::{self, Stay};

const UPDATE_EVERY: Duration = Duration::from_millis(100);
const SAID_FOR: Duration = Duration::from_millis(2200);
const LINE_SHORTEST: f64 = 300.0;
const LINE_LONGEST: f64 = 30_000.0;
/// Debug: a file with `spotify` in it tunes the car in to this station.
const TUNE_FILE: &str = "tune.txt";
/// Letters of the song's name on the radio menu's own line: more would wrap into the panel.
const TITLE_LETTERS: usize = 40;
/// The rows of the settings that are the account's: the player's and the library's.
const ACCOUNT_ROWS: usize = 2;
/// X kept down this long on a song adds it to the queue.
const QUEUE_HOLD: Duration = Duration::from_millis(600);
/// The demo's name for the car's own player among its made-up devices.
const DEMO_DEVICE: &str = "GTA VI car radio";

pub struct Car {
    hash: u32,
    sound: Arc<Sound>,
    library: Arc<Library>,
    /// Given the cover the Spotify app shows for what it plays.
    covers: Arc<Covers>,
    /// Where the listener is in the library, under the radio menu.
    browser: Browser,
    /// None when nothing can be painted (the PC has none of the fonts): the radio menu's lines remain.
    screen: Option<Screen>,
    /// The pictures the game holds of the screen's layers, and which painting of each it has.
    pictures: [Option<(Picture, u32)>; 2],
    /// The radio menu was open on this station at the last frame.
    shown: bool,
    /// A trigger held down, and when it next counts again.
    repeat: Option<(bool, Instant)>,
    subtitles: bool,
    can_say: bool,
    tuned: bool,
    updated_at: Option<Instant>,
    /// What the radio menu's lines were last written for.
    named: Option<(String, bool, bool, Link, App)>,
    chord: Chord,
    /// What was last seen playing, to say what comes next.
    seen: Option<(String, bool)>,
    said_until: Option<Instant>,
    cues: (String, Vec<Cue>),
    /// The words of songs, and whether those of the song that plays are still being looked for.
    lyrics: crate::lyrics::Lyrics,
    awaited: bool,
    line: Option<usize>,
    handle: u32,
    /// `demo = yes`: what is made out to be playing, and since when it has run on from its place.
    demo: Option<(Now, Instant)>,
    /// The account's side of the settings: what is connected, and the steps to connect the rest.
    connect: Connect,
    /// The radio menu was open on the station once since the game started.
    landed: bool,
    /// Debug: the last key pressed was one that stands in for a button of the pad.
    stood_in: bool,
    /// What was just done, said at the foot of the panel until then.
    toast: Option<(String, Instant)>,
    /// What the listener set on the settings, and the file it is kept in.
    prefs: Prefs,
    prefs_file: std::path::PathBuf,
    /// The app on the game's phone; made when it is first wanted.
    phone: Option<Phone>,
    /// The player's side of Spotify: shuffle and repeat, the queue, the devices. Asked on its own thread.
    remote: Arc<Remote>,
    /// The panel kept open after the menu's button was let go, walked with the D-pad.
    stay: Stay,
}

impl Car {
    #[allow(clippy::too_many_arguments)]
    pub fn new(hash: u32, sound: Arc<Sound>, library: Arc<Library>, covers: Arc<Covers>, can_say: bool, demo: bool, connect: Connect, prefs: Prefs, prefs_file: std::path::PathBuf) -> Car {
        let screen = Screen::new(covers.clone());
        if screen.is_none() {
            vicehook::log("Spotify: none of the fonts we draw with is on this PC: no library on screen, only the radio menu's lines");
        }
        // Asked for now, the lists are there when the radio menu is first opened.
        for source in [Source::Playlists, Source::Shows, Source::Albums] {
            library.get(&source);
        }
        library.recent();
        let browser = Browser::on(0, ACCOUNT_ROWS + prefs::ROWS);
        SPOTIFY_GAIN.store(prefs.gain().to_bits(), Ordering::SeqCst);
        let remote = Arc::new(if demo {
            // What follows the song the demo makes out to play.
            let next = crate::demo::lists().into_iter().filter(|(source, _)| matches!(source, Source::Tracks(_))).flat_map(|(_, rows)| rows).skip(1).take(8).collect();
            Remote::demo(next, DEMO_DEVICE)
        } else {
            Remote::new(library.clone(), Some(sound.own().clone()), vicehook::log)
        });
        if !demo {
            let remote = remote.clone();
            crate::plugin::work(move || remote.run(&crate::plugin::SHUTDOWN));
        }
        let mut chord = Chord::default();
        chord.long = Some(QUEUE_HOLD);
        chord.both = true;
        Car { hash, sound, library, covers, browser, screen, pictures: [None; 2], shown: false, repeat: None, subtitles: prefs.episodes() || prefs.songs(), can_say, tuned: false, updated_at: None, named: None, chord, seen: None, said_until: None, cues: Default::default(), lyrics: crate::lyrics::Lyrics::new(folder::data().join("lyrics"), vicehook::log), awaited: false, line: None, handle: 0, demo: demo.then(|| (crate::demo::first(), Instant::now())), connect, landed: false, stood_in: false, toast: None, prefs, prefs_file, phone: None, remote, stay: Stay::default() }
    }

    /// What plays right now: what Spotify says, or in the demo what is made out to play.
    fn now(&self) -> Now {
        match &self.demo {
            Some((now, since)) if !now.paused => Now { seconds: (now.seconds + since.elapsed().as_secs_f64()) % now.length.max(1.0), ..now.clone() },
            Some((now, _)) => now.clone(),
            None => self.sound.now(),
        }
    }

    /// One frame of the game.
    pub fn frame(&mut self, keyboard: &Keyboard, config: &Config) {
        let now = self.now();
        // With the app on the phone open the d-pad is the app's: the radio menu is not open then.
        let on_phone = self.on_phone(keyboard, config, &now);
        // The panel kept open after the menu's button was let go: whether it still is.
        let facts = stay::Facts { tuned: self.tuned, in_car: !self.stay.is_open() || larp::phone::in_vehicle(), on_phone, lasts: self.prefs.stay() };
        if let Some(why) = self.stay.frame(Instant::now(), facts) {
            vicehook::log(&format!("Spotify: stay: the panel no longer stays open: {why:?}"));
        }
        let staying = self.stay.is_open();
        if staying {
            // The D-pad, A and B (the arrows, Enter and Backspace) are the panel's now and not the game's.
            vicehook::keep_keys_from_game(&stay::KEYS);
            crate::guard::ask(&stay::KEYS, false);
        }
        let wheel_held = keyboard.menu() && !on_phone && !staying;
        if self.updated_at.is_none_or(|at| at.elapsed() >= UPDATE_EVERY) {
            self.updated_at = Some(Instant::now());
            self.update(config, &now, wheel_held);
        }
        for uri in self.library.take_not_started() {
            self.sound.play(&uri);
        }
        let shown = (wheel_held || staying) && self.tuned;
        if shown != self.shown {
            self.shown = shown;
            vicehook::log(if shown { "Spotify: the radio menu is open on the station: the library is shown" } else { "Spotify: the library is put away" });
            if shown {
                // The first time, with something missing only the listener can bring: the settings, where
                // the account is connected. Later they are where they were.
                if !std::mem::replace(&mut self.landed, true) && self.connect.wants_the_listener() {
                    self.browser = Browser::on(SETTINGS, ACCOUNT_ROWS + prefs::ROWS);
                    vicehook::log("Spotify: settings: something is not connected yet: the menu opens on the settings");
                }
                self.browser.rest(&self.library);
            }
        }
        // What the player's side is asked while the panel is up; nothing is asked of Spotify on this thread.
        let own = if self.demo.is_some() { Some(crate::modes::Modes { shuffle: now.shuffle, repeat: Default::default(), can_shuffle: true, can_repeat: true }) } else { self.sound.own().modes() };
        // With the app on the phone open its page of what plays shows the same things.
        self.remote.frame(self.way(), shown || on_phone, self.browser.device.is_some() || self.phone.as_ref().is_some_and(Phone::on_devices), &now.uri, if self.demo.is_some() { DEMO_DEVICE } else { &config.spotify_device }, own);
        self.browser.devices = self.remote.view().devices.len();
        let said = self.act(keyboard, config, wheel_held);
        let news = self.connect.frame().or_else(|| self.remote.take_news()).or_else(|| self.take_news(&now, config));
        if let Some(text) = said.or(news) {
            // With the panel up it is said at the panel's foot: the game's subtitle line lies across it.
            if shown && self.screen.is_some() {
                self.toast = Some((text, Instant::now() + SAID_FOR));
            } else {
                self.say(&text);
            }
        }
        // While the panel is put away its page is let go; an opening is timed.
        let opening = crate::rest::panel(shown, self.tuned, self.screen.as_mut(), &mut self.pictures, &self.covers);
        if shown {
            self.show(keyboard, config, &now);
        } else {
            self.toast = None;
        }
        crate::rest::opened(opening, self.screen.as_ref());
        self.lines(config, &self.now());
    }

    /// Which way shuffle and repeat are read and set: by the Spotify app while that is the sound, by the
    /// Web API once the library is connected, else over the own player's link.
    fn way(&self) -> Way {
        if self.demo.is_some() {
            Way::Demo
        } else if self.sound.from() != App::NotUsed {
            Way::App
        } else if self.library.api().is_some_and(|api| api.may_play()) {
            Way::Api
        } else {
            Way::Own
        }
    }

    /// X was kept down: the song or episode the listener is on is to play after what plays.
    fn queue_it(&mut self) -> Option<String> {
        let browser = &self.browser;
        match crate::queue::song_on(browser, &self.library) {
            Some(song) => {
                vicehook::log(&format!("Spotify: queue: asked to add {}", song.title));
                self.remote.add(&song)
            }
            // On a cover, which holds several.
            None if browser.detail.is_none() && !browser.on_now && browser.chip.is_none() && browser.device.is_none() && browser.tab != SETTINGS => Some("Open it and hold on a song to queue that one".to_string()),
            None => None,
        }
    }

    /// Notes whether the car is tuned in to the station and keeps its two lines on the radio menu.
    fn update(&mut self, config: &Config, now: &Now, wheel_held: bool) {
        // Where the sound comes from is chosen anew: the own player may have come up, or gone.
        self.sound.choose();
        crate::search::configure(config.search_pause, self.demo.is_some());
        if let Some((name, file)) = self.sound.take_cover() {
            self.covers.give(&name, file);
        }
        if config.debug
            && let Ok(asked) = std::fs::read_to_string(folder::data().join(TUNE_FILE))
        {
            let _ = std::fs::remove_file(folder::data().join(TUNE_FILE));
            if asked.trim() == "inplace" {
                vicehook::log("debug: from now on a new painting replaces the picture the game draws from, as before the pictures took turns");
                larp::sprite::replace_in_place(true);
            }
            if asked.trim() == "spotify" {
                vicehook::log(&format!("debug: tuning the car in to Spotify: {}", larp::tune_in(self.hash)));
                // A test begins where a listener begins: on the first kind, nothing opened.
                self.browser = Browser::on(0, ACCOUNT_ROWS + prefs::ROWS);
            }
        }
        let Ok(radio) = RADIO.lock() else {
            return;
        };
        let Some(radio) = radio.as_ref() else {
            return;
        };
        let tuned = radio.tuned() == Some(self.hash);
        if tuned != self.tuned {
            self.tuned = tuned;
            SPOTIFY_TUNED.store(tuned, Ordering::SeqCst);
            vicehook::log(if tuned { "Spotify: tuned in" } else { "Spotify: tuned out" });
        }
        let link = if self.demo.is_some() { Link::Ready } else { self.sound.link() };
        // The menu reads its lines when it opens: they are written again then.
        let named = Some((now.uri.clone(), now.paused, wheel_held, link.clone(), now.app));
        if self.named == named {
            return;
        }
        let first = first_line(now, &link, &config.spotify_device);
        // What the buttons do is said in the panel; without one (no font), who it is by.
        let second = if self.screen.is_some() { " ".to_string() } else { now.by.clone() };
        if radio.show_song(self.hash, &cues::clean(&first), &second) {
            self.named = named;
        }
    }

    /// Has the game draw the panel under the radio menu.
    fn show(&mut self, keyboard: &Keyboard, config: &Config, now: &Now) {
        let Some(screen) = &mut self.screen else {
            return;
        };
        let mut hints = if keyboard.pad() || self.stood_in {
            Hints::pad()
        } else {
            let pair = |first: u32, second: u32| [keys::label(first), keys::label(second)];
            Hints { moves: pair(config.back, config.forward), take: keys::label(config.play_pause), back: keys::label(config.panel), hold: Default::default(), track: pair(config.previous, config.next), volume: pair(config.volume_down, config.volume_up), said: String::new() }
        };
        hints.said = self.toast.as_ref().filter(|(_, until)| Instant::now() < *until).map(|(text, _)| text.clone()).unwrap_or_default();
        // Shuffle shows as Spotify says it stands, wherever it shows.
        screen.player = self.remote.view();
        screen.stay = self.stay.foot(keyboard.pad() || self.stood_in, &keys::label(config.keep), self.prefs.stay());
        let now = &Now { shuffle: screen.player.modes.map_or(now.shuffle, |modes| modes.shuffle), ..now.clone() };
        // The settings' rows are put together only while they are in view.
        let lines = if self.browser.tab == SETTINGS { screen::lines(&self.connect.rows(&hints.take), &self.prefs) } else { Vec::new() };
        let sprites = screen.panel(&self.browser, &self.library, now, &hints, &lines, Look::of(&self.prefs));
        for (layer, held) in screen.layers.iter().zip(&mut self.pictures) {
            if held.is_none_or(|(_, version)| version != layer.version) {
                let started = Instant::now();
                let picture = Picture::set(layer.name, layer.canvas.width, layer.canvas.height, &layer.canvas.pixels);
                if config.debug {
                    vicehook::log(&format!("Spotify: {} of {} x {} given to the game in {:.1} ms: {}", layer.name, layer.canvas.width, layer.canvas.height, started.elapsed().as_secs_f64() * 1000.0, picture.is_some()));
                }
                // Not taken now (the game still draws from every picture of the layer): the one held
                // stays on the screen and the painting is offered again at the next frame.
                if let Some(picture) = picture {
                    *held = Some((picture, layer.version));
                }
            }
        }
        // The panel is laid out for 16 to 9: on a wider game it keeps its shape in the middle.
        let shape = keys::game_shape() / (WIDTH / HEIGHT);
        let (across, down) = if shape >= 1.0 { (1.0 / shape, 1.0) } else { (1.0, shape) };
        for sprite in sprites {
            let Some((picture, _)) = self.pictures[sprite.layer] else {
                continue;
            };
            let [x, y, w, h] = sprite.area;
            larp::sprite::draw(picture, [0.5 + (x / WIDTH - 0.5) * across, 0.5 + (y / HEIGHT - 0.5) * down, w / WIDTH * across, h / HEIGHT * down], sprite.color, sprite.part);
        }
    }

    /// The panel can be kept open: there is one, and the listener has not switched that off.
    fn can_stay(&self) -> bool {
        self.screen.is_some() && self.prefs.stay().is_some()
    }

    /// The panel stays open by itself: the menu's button is the panel's.
    pub fn staying(&self) -> bool {
        self.stay.is_open()
    }

    /// The plugin is going: the phone's home screen gets back what the app took of it.
    pub fn leave_phone(&mut self) {
        if let Some(phone) = &mut self.phone {
            phone.leave();
        }
    }

    /// The app on the game's phone was open at the last frame.
    pub fn on_the_phone(&self) -> bool {
        self.phone.as_ref().is_some_and(Phone::is_open)
    }

    /// The app on the game's phone, for this frame: gives whether it is open.
    fn on_phone(&mut self, keyboard: &Keyboard, config: &Config, now: &Now) -> bool {
        if !config.phone {
            return false;
        }
        let phone = self.phone.get_or_insert_with(|| Phone::new(self.covers.clone()));
        phone.set_player(self.remote.view());
        let asked = phone.frame(keyboard, config, &self.library, now, Look::of(&self.prefs), self.tuned);
        for did in asked {
            let said = match did {
                Did::Asked(asked) => self.ask(asked, config),
                Did::Skip(forward) => {
                    if self.demo.is_none() {
                        self.sound.skip(forward);
                    }
                    Some((if forward { "Next" } else { "Previous" }).to_string())
                }
                Did::Queue(song) => {
                    vicehook::log(&format!("Spotify: queue: asked to add {}", song.title));
                    self.remote.add(&song)
                }
                Did::Nothing | Did::Leave => None,
            };
            if let (Some(said), Some(phone)) = (said, &mut self.phone) {
                vicehook::log(&format!("Spotify: phone: {said}"));
                phone.say(said);
            }
        }
        self.on_the_phone()
    }

    /// One press in the library: gives what to tell the listener.
    fn press(&mut self, key: Key, config: &Config) -> Option<String> {
        let opening = self.browser.device.is_none();
        let asked = grid::press(&mut self.browser, key, &self.library);
        if opening && self.browser.device.is_some() {
            // The devices open on the one that plays.
            self.browser.device = Some(self.remote.view().devices.iter().position(|device| device.active).unwrap_or(0));
        }
        self.ask(asked, config)
    }

    /// Does what was asked of the station, in the panel or on the phone: gives what to tell the listener.
    fn ask(&mut self, asked: Asked, config: &Config) -> Option<String> {
        if let Asked::Chip(_) | Asked::Device(_) = asked {
            vicehook::log(&format!("Spotify: panel: {asked:?}"));
        }
        // Shuffle is one thing, on its chip and on an opened playlist's button.
        let asked = if asked == Asked::Chip(crate::modes::SHUFFLE) { Asked::Shuffle } else { asked };
        match asked {
            Asked::Setting(row) => return self.set(row),
            Asked::Chip(_) => return self.remote.step_repeat(),
            Asked::Device(at) => return self.remote.move_to(at),
            // Asked of Spotify on the other thread: what it says then comes as news.
            Asked::Shuffle if self.way() != Way::Demo => return self.remote.flip_shuffle(),
            _ => {}
        }
        if self.demo.is_some() {
            // Nothing is asked of Spotify: what is made out to play follows the press.
            let now = self.now();
            let (playing, since) = self.demo.as_mut()?;
            let (next, said) = match asked {
                Asked::Play { uri, title, .. } => (Now { shuffle: now.shuffle, ..crate::demo::playing(&uri)? }, format!("Playing {title}")),
                Asked::Shuffle => {
                    let on = !now.shuffle;
                    (Now { shuffle: on, ..now }, format!("Shuffle {}", if on { "on" } else { "off" }))
                }
                Asked::Pause => {
                    let next = Now { paused: !now.paused, ..now };
                    let said = format!("{}  -  {}", if next.paused { "Paused" } else { "Playing" }, place(&next));
                    (next, said)
                }
                Asked::Nothing | Asked::Setting(_) | Asked::Chip(_) | Asked::Device(_) => return None,
            };
            (*playing, *since) = (next, Instant::now());
            return Some(said);
        }
        match asked {
            // The Spotify app plays what is picked in it: Windows' media controls start nothing by name.
            Asked::Play { .. } if self.sound.from() != App::NotUsed => Some("Pick it in the Spotify app, or set up the Spotify player in Settings".to_string()),
            Asked::Play { uri, context, title } => {
                vicehook::log(&format!("Spotify: picked {title} ({uri}){}", context.as_ref().map(|context| format!(" in {context}")).unwrap_or_default()));
                if context.is_some_and(|context| self.library.play_in(&context, &uri, &config.spotify_device)) {
                    self.sound.started();
                } else {
                    self.sound.play(&uri);
                }
                Some(format!("Playing {title}"))
            }
            Asked::Shuffle => Some(match self.sound.toggle_shuffle() {
                Some(on) => format!("Shuffle {}", if on { "on" } else { "off" }),
                None => "No shuffle for what is playing".to_string(),
            }),
            Asked::Pause => {
                let paused = self.sound.toggle_pause();
                Some(format!("{}  -  {}", if paused { "Paused" } else { "Playing" }, place(&self.sound.now())))
            }
            Asked::Nothing | Asked::Setting(_) | Asked::Chip(_) | Asked::Device(_) => None,
        }
    }

    /// The row of the settings numbered `row` was taken: a step of the account, or a setting's next value.
    fn set(&mut self, row: usize) -> Option<String> {
        if row < ACCOUNT_ROWS {
            return Some(self.connect.take(row));
        }
        let said = self.prefs.step(row - ACCOUNT_ROWS)?;
        if !self.prefs.save(&self.prefs_file) {
            vicehook::log(&format!("Spotify: settings: could not be written to {}", self.prefs_file.display()));
        }
        vicehook::log(&format!("Spotify: settings: {said}"));
        self.subtitles = self.prefs.episodes() || self.prefs.songs();
        // Whose words are wanted may have changed: what plays is looked at anew.
        self.cues.0.clear();
        if !self.subtitles && self.said_until.is_none() {
            self.take_off();
            self.line = None;
        }
        SPOTIFY_GAIN.store(self.prefs.gain().to_bits(), Ordering::SeqCst);
        Some(said)
    }

    /// The pad in the radio menu held open on the station, and the keys: gives what to tell the listener.
    fn act(&mut self, keyboard: &Keyboard, config: &Config, wheel_held: bool) -> Option<String> {
        if !self.tuned {
            self.chord.clear();
            self.repeat = None;
            // The key that tunes the car in, when this is the station it goes to.
            let asked = keyboard.fresh().contains(&config.tune_in) && FIRST.load(Ordering::SeqCst) == self.hash;
            return (asked && !larp::tune_in(self.hash)).then(|| format!("{}: get in a vehicle with a radio first", config.spotify_name));
        }
        let sound = self.sound.clone();
        let seek = |forward: bool| {
            if !sound.seek_by(if forward { config.seek_seconds } else { -config.seek_seconds }) {
                return "The Spotify app does not let this be moved in".to_string();
            }
            format!("{}{} s  -  {}", if forward { '+' } else { '-' }, config.seek_seconds, time(&sound.now()))
        };
        let skip = |forward: bool| {
            sound.skip(forward);
            (if forward { "Next" } else { "Previous" }).to_string()
        };
        let volume = |up: bool| format!("Volume {}", sound.step_volume(up));
        let mut said = None;
        let staying = self.stay.is_open();
        // The panel is up, held open or staying: the keys that move through a song move through it.
        let panel_up = wheel_held || staying;
        for key in keyboard.fresh() {
            let key = *key;
            // The key that keeps the panel, with the menu held open: the arrows are the panel's from here on.
            // (A pad keeps it with both triggers, further down. Not with A: the game's radio menu takes A
            // for switching the radio off.)
            if wheel_held && key == config.keep && self.can_stay() {
                self.stay.open(Instant::now());
                vicehook::log("Spotify: stay: the panel stays open (its key): the D-pad moves, A takes, B goes back and closes");
                continue;
            }
            // The panel's own buttons while it stays are read further down.
            if staying && stay::button(key, keyboard.pad()).is_some() {
                continue;
            }
            if panel_up && self.types(key, config) {
                continue;
            }
            if key == config.previous || key == config.next {
                said = Some(skip(key == config.next));
            } else if key == config.volume_down || key == config.volume_up {
                said = Some(volume(key == config.volume_up));
            } else if panel_up && (key == config.back || key == config.forward) {
                // With the menu open the keys that move through a song move through the library.
                said = self.press(if key == config.forward { Key::Next } else { Key::Previous }, config);
            } else if panel_up && (key == config.play_pause || key == config.panel) {
                said = self.press(if key == config.panel { Key::Back } else { Key::Take }, config);
            } else if key == config.play_pause {
                let paused = sound.toggle_pause();
                said = Some(format!("{}  -  {}", if paused { "Paused" } else { "Playing" }, place(&sound.now())));
            } else if key == config.back || key == config.forward {
                said = Some(seek(key == config.forward));
            }
        }
        if staying {
            // The triggers and X and Y are the game's while the panel stays: the car is driven on.
            self.chord.clear();
            self.repeat = None;
            let at = Instant::now();
            let fresh: Vec<stay::Button> = keyboard.fresh().iter().filter_map(|key| stay::button(*key, keyboard.pad())).collect();
            if !fresh.is_empty() {
                self.stay.pressed(at);
                self.stood_in = false;
            }
            for did in self.stay.pad.update(&fresh, |button| stay::is_down(button, |key| keyboard.is_down(key)), at) {
                let told = match did {
                    stay::Did::Move(way) => {
                        self.stay.before = Some(self.browser.place());
                        grid::step(&mut self.browser, way, &self.library);
                        None
                    }
                    stay::Did::Unmove => {
                        if let Some(place) = self.stay.before.take() {
                            self.browser.return_to(&place);
                        }
                        None
                    }
                    stay::Did::Take => self.press(Key::Take, config),
                    stay::Did::Back if grid::at_the_top(&self.browser) => {
                        self.stay.close();
                        vicehook::log("Spotify: stay: the panel no longer stays open: closed with B");
                        None
                    }
                    stay::Did::Back => self.press(Key::Back, config),
                    stay::Did::Queue => self.queue_it(),
                    stay::Did::Track(next) => Some(skip(next)),
                    stay::Did::Volume(up) => Some(volume(up)),
                };
                vicehook::log(&format!("Spotify: stay: {did:?}: on {:?}", grid::stop(&self.browser, &self.library)));
                said = told.or(said);
            }
            return said;
        }
        if !wheel_held {
            self.chord.clear();
            self.repeat = None;
            self.stay.let_go();
            return said;
        }
        // Debug: the keys that stand in for the pad's buttons are named as the pad's, as a listener
        // with a pad sees them.
        if config.debug && !keyboard.fresh().is_empty() {
            self.stood_in = keyboard.fresh().iter().all(|key| [keys::SPACE, 0x46, 0x55, 0x4F].contains(key));
        }
        let down = |key: u32, stand_in: u32| keyboard.is_down(key) || (config.debug && keyboard.is_down(stand_in));
        let (lt, rt) = (down(keys::PAD_LT, 0x55), down(keys::PAD_RT, 0x4F));
        let mut pulled = false;
        for asked in self.chord.read(keyboard, config.debug) {
            vicehook::log(&format!("Spotify: pad: {asked:?}"));
            said = match asked {
                // Both triggers together keep the panel (the second may come late, with the first still
                // down). It stays once both are let go: the game then does not get them as brake and throttle.
                Pressed::Both => {
                    (pulled, self.repeat) = (self.can_stay(), None);
                    None
                }
                Pressed::Trigger { with: None, .. } if lt && rt => {
                    (pulled, self.repeat) = (self.can_stay(), None);
                    None
                }
                Pressed::Trigger { with: Some(keys::PAD_X), up } => Some(skip(up)),
                Pressed::Trigger { with: Some(_), up } => Some(volume(up)),
                Pressed::Trigger { with: None, up } => {
                    self.repeat = self.prefs.repeat().map(|(after, _)| (up, Instant::now() + Duration::from_millis(after)));
                    self.stay.walking = Some(Instant::now());
                    self.press(if up { Key::Next } else { Key::Previous }, config)
                }
                Pressed::Hold(keys::PAD_X) => self.queue_it(),
                // Y kept down: on to the next row or shelf, and on again while it is kept down.
                Pressed::Hold(_) => {
                    self.stay.leaping = Some(Instant::now() + stay::LEAP_EVERY);
                    grid::leap(&mut self.browser, &self.library);
                    None
                }
                Pressed::Tap(keys::PAD_X) => self.press(Key::Take, config),
                Pressed::Tap(_) => self.press(Key::Back, config),
            };
        }
        // Both triggers were pulled and are let go again: the panel stays.
        if self.stay.pull(pulled, lt, rt, Instant::now()) {
            vicehook::log("Spotify: stay: the panel stays open (LT + RT): the D-pad moves, A takes, B goes back and closes");
        }
        // A trigger kept down walks on through the library.
        let with_button = keyboard.is_down(keys::PAD_X) || keyboard.is_down(keys::PAD_Y);
        self.repeat = self.repeat.filter(|(up, _)| !with_button && if *up { rt && !lt } else { lt && !rt });
        if let Some((up, at)) = self.repeat
            && Instant::now() >= at
        {
            // The longer it has walked, the faster it walks.
            let walked = self.stay.walking.map_or(0, |since| since.elapsed().as_millis() as u64);
            self.repeat = self.prefs.repeat().map(|(_, every)| (up, Instant::now() + Duration::from_millis(grid::quicker(every, walked))));
            self.press(if up { Key::Next } else { Key::Previous }, config);
        }
        let y_down = keyboard.is_down(keys::PAD_Y) || (config.debug && keyboard.is_down(0x46));
        self.stay.leaping = self.stay.leaping.filter(|_| y_down);
        if let Some(at) = self.stay.leaping
            && Instant::now() >= at
        {
            self.stay.leaping = Some(Instant::now() + stay::LEAP_EVERY);
            grid::leap(&mut self.browser, &self.library);
        }
        said
    }

    /// What the listener is told without having pressed anything: just tuned in, or the next item began.
    fn take_news(&mut self, now: &Now, config: &Config) -> Option<String> {
        let state = Some((now.uri.clone(), self.tuned));
        let before = std::mem::replace(&mut self.seen, state.clone())?;
        if !self.tuned || Some(&before) == state.as_ref() || now.uri.is_empty() {
            return None;
        }
        let (uri, tuned) = before;
        if !tuned {
            return Some(format!("{}  -  {}", config.spotify_name, place(now)));
        }
        (uri != now.uri).then(|| place(now))
    }

    fn say(&mut self, text: &str) {
        if !self.can_say {
            vicehook::notify(text);
            return;
        }
        self.take_off();
        self.handle = larp::subtitle::show(&cues::clean(text), SAID_FOR.as_millis() as u32);
        LINE.store(self.handle, Ordering::SeqCst);
        self.said_until = Some(Instant::now() + SAID_FOR);
    }

    /// A podcast episode the listener has a subtitle file for gets its lines on the game's subtitle line,
    /// and a song its lyrics, timed by where Spotify is.
    fn lines(&mut self, config: &Config, now: &Now) {
        if self.said_until.is_some_and(|until| Instant::now() < until) {
            return;
        }
        if self.said_until.take().is_some() {
            self.take_off();
        }
        // Under the panel an episode's lines would lie across its foot: they wait until it is put away.
        if !self.subtitles || (self.shown && self.screen.is_some()) {
            self.take_off();
            return;
        }
        if self.cues.0 != now.uri {
            let file = if now.episode && self.prefs.episodes() { subtitles::file(&config.subtitles_folder, &now.by, &now.title) } else { None };
            let lines = if self.demo.is_some() { crate::demo::cues(now) } else { file.as_deref().map(cues::load).unwrap_or_default() };
            if !lines.is_empty() {
                vicehook::log(&format!("Spotify: {} subtitle lines for {}{}", lines.len(), now.title, file.map(|file| format!(", from {}", file.display())).unwrap_or_default()));
            }
            self.cues = (now.uri.clone(), lines);
            // A song's words come from elsewhere and take a moment the first time.
            self.awaited = self.demo.is_none() && !now.episode && !now.uri.is_empty() && self.prefs.songs();
            self.take_off();
        }
        if self.awaited
            && let Some(lines) = self.lyrics.of(&now.uri, &now.title, &now.by, now.length)
        {
            self.cues.1 = lines.as_ref().clone();
            self.awaited = false;
        }
        if !(self.tuned && now.heard && !now.paused) || self.cues.1.is_empty() {
            self.take_off();
            return;
        }
        let behind = f64::from(larp::buffered(self.hash)) / RATE as f64 + config.subtitle_delay / 1000.0;
        let at = ((now.seconds - behind).max(0.0) * 1000.0) as u64;
        let due = cues::at(&self.cues.1, at);
        if due == self.line {
            return;
        }
        self.take_off();
        if let Some(cue) = due.and_then(|due| self.cues.1.get(due)) {
            let shown = ((cue.end - at) as f64).clamp(LINE_SHORTEST, LINE_LONGEST);
            // A song is sung by nobody in particular: the speaker's name is for episodes.
            let named = now.episode && !config.speaker.is_empty() && (config.speaker_always || larp::subtitle::speaker_names());
            self.handle = if named { larp::subtitle::show_spoken(&config.speaker, &config.speaker_color, &cue.text, shown as u32) } else { larp::subtitle::show(&cue.text, shown as u32) };
            LINE.store(self.handle, Ordering::SeqCst);
            if config.debug {
                vicehook::log(&format!("Spotify: line at {:.2}s for {:.0} ms, handle {}: {}", at as f64 / 1000.0, shown, self.handle, cue.text));
            }
        }
        self.line = due;
    }

    fn take_off(&mut self) {
        if self.handle != 0 {
            larp::subtitle::clear(&mut self.handle);
            LINE.store(0, Ordering::SeqCst);
        }
        self.line = None;
    }

    /// Someone at a keyboard, on the letters of the search: a key that has no job of its own here types
    /// its letter, Backspace takes one away, Enter goes down to what was found.
    fn types(&mut self, key: u32, config: &Config) -> bool {
        let has_a_job = [config.previous, config.next, config.volume_down, config.volume_up, config.back, config.forward, config.play_pause, config.panel, config.tune_in, config.keep].contains(&key);
        let stands_in = config.debug && [keys::SPACE, 0x46, 0x55, 0x4F].contains(&key);
        if !self.browser.searching() || has_a_job || stands_in {
            return false;
        }
        crate::search::typed(key).is_some_and(|typed| self.browser.search.key(typed, &self.library))
    }
}

/// The radio menu's own line for the station: the song, or what has to be done before there is one.
fn first_line(now: &Now, link: &Link, device: &str) -> String {
    // One line at most: the panel under the menu says the rest.
    let title = || now.title.chars().take(TITLE_LETTERS).collect::<String>();
    match (now.app, link) {
        (App::Closed, _) => "Open Spotify on this PC".to_string(),
        (App::Open, _) if now.uri.is_empty() => "Play something in the Spotify app".to_string(),
        (App::Open, _) => title(),
        (App::NotUsed, Link::Ready) if now.uri.is_empty() => "Pick something to play".to_string(),
        (App::NotUsed, Link::Ready) => title(),
        (App::NotUsed, Link::Starting) => "Starting Spotify".to_string(),
        (App::NotUsed, Link::NeedsPairing) => format!("Pick {device} once in the Spotify app's device list"),
        (App::NotUsed, Link::Missing(_)) => "Set up the Spotify player in Settings".to_string(),
        (App::NotUsed, Link::NeedsKey) => "Give Spotify its key in Settings".to_string(),
        (App::NotUsed, Link::Down(_)) => "Spotify is not answering".to_string(),
    }
}

/// "Tame Impala  -  Let It Happen"
fn place(now: &Now) -> String {
    if now.by.is_empty() { now.title.clone() } else { format!("{}  -  {}", now.by, now.title) }
}

/// "1:02 / 7:47"
fn time(now: &Now) -> String {
    format!("{} / {}", clock(now.seconds), clock(now.length))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_radio_menus_line_is_the_song_or_what_has_to_be_done_first() {
        let song = Now { uri: "x".into(), title: "A song with a name that goes on and on and on for ever".into(), ..Now::default() };
        let line = |now: &Now, link: Link| first_line(now, &link, "the car");
        assert_eq!(line(&song, Link::Ready), "A song with a name that goes on and on a");
        assert_eq!(line(&Now::default(), Link::Ready), "Pick something to play");
        assert_eq!(line(&Now::default(), Link::Missing("gone".into())), "Set up the Spotify player in Settings");
        assert_eq!(line(&Now::default(), Link::NeedsPairing), "Pick the car once in the Spotify app's device list");
        // With the Spotify app as the sound, the own player missing is nothing to say.
        let from_app = |app: App, now: &Now| Now { app, ..now.clone() };
        assert_eq!(line(&from_app(App::Open, &song), Link::Missing("gone".into())), "A song with a name that goes on and on a");
        assert_eq!(line(&from_app(App::Open, &Now::default()), Link::NeedsKey), "Play something in the Spotify app");
        assert_eq!(line(&from_app(App::Closed, &Now::default()), Link::Missing("gone".into())), "Open Spotify on this PC");
        assert_eq!((place(&song).len(), time(&Now { seconds: 62.0, length: 467.0, ..Now::default() })), (54, "1:02 / 7:47".to_string()));
    }
}
