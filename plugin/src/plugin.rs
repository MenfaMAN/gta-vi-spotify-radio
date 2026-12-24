//! The plugin in the game: the stations on the radio, and the frame that keeps them there.

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use crate::car::Car;
use crate::config::{self, Config};
use crate::connect::Connect;
use crate::covers::Covers;
use crate::demo;
use crate::desktop::{self, Desktop};
use crate::keys::{self, Keyboard};
use crate::larp::{self, Listing, Radio, Source};
use crate::library::Library;
use crate::menu::Menu;
use crate::prefs::Prefs;
use crate::soloist::{Settings, Soloist};
use crate::sound::Sound;
use crate::{folder, logo, vicehook, ytmusic};

const SPOTIFY_STATION: &str = "spotify_in_the_car";
const SPOTIFY_FOLDER: &str = "soloist";
const SPOTIFY_LOG: &str = "soloist.log";
/// The login for reading the library, in the Soloist folder.
const SPOTIFY_LIBRARY: &str = "library.json";
const SPOTIFY_COVERS: &str = "covers";
const SPOTIFY_SETTINGS: &str = "spotify-settings.txt";
/// Where the Spotify app's own volume is noted while the station holds it down.
const SPOTIFY_APP_NOTE: &str = "spotify-app-volume.txt";
/// Covers fetched at once: a screenful comes in a second or so.
const COVER_FETCHERS: usize = 4;
const RETRY: Duration = Duration::from_secs(1);
const UPDATE_EVERY: Duration = Duration::from_millis(100);
const STOP_CHECKS: u32 = 500;
const STOP_CHECK: Duration = Duration::from_millis(10);
const DESCRIBE_AFTER: Duration = Duration::from_secs(20);
const TUNE_TRIES: u32 = 24;
const TUNE_EVERY: Duration = Duration::from_secs(5);
/// No frame of the game for this long: it is paused (its menu is open) and its radio is not heard.
const GAME_STOPPED_AFTER: u64 = 500;
const DLL_PROCESS_DETACH: u32 = 0;
const DLL_PROCESS_ATTACH: u32 = 1;

pub(crate) static SHUTDOWN: AtomicBool = AtomicBool::new(false);
static WORKERS: AtomicU32 = AtomicU32::new(0);
pub(crate) static RADIO: Mutex<Option<Radio>> = Mutex::new(None);
/// The first of our stations on the radio: the one the tune-in key goes to.
pub(crate) static FIRST: AtomicU32 = AtomicU32::new(0);
static SPOTIFY: OnceLock<Arc<Sound>> = OnceLock::new();
static SPOTIFY_HASH: AtomicU32 = AtomicU32::new(0);
/// Decibels on top of the Spotify station, as f32 bits: the listener sets it in the game.
pub static SPOTIFY_GAIN: AtomicU32 = AtomicU32::new(0);
static SPOTIFY_LOGO: Mutex<Option<u64>> = Mutex::new(None);
/// The station's tile while the YouTube Music window is its source.
static WINDOW_LOGO: Mutex<Option<u64>> = Mutex::new(None);
/// The player's own radio is on the Spotify station: the account's playback is only taken over then.
pub(crate) static SPOTIFY_TUNED: AtomicBool = AtomicBool::new(false);
/// Radios other than the player's own are given the stations' sound as well (the settings file's).
pub(crate) static OTHER_RADIOS: AtomicBool = AtomicBool::new(true);
/// The line of ours on the game's subtitle line, to take it off when the plugin goes.
pub(crate) static LINE: AtomicU32 = AtomicU32::new(0);
static STARTED: OnceLock<Instant> = OnceLock::new();
/// Milliseconds since STARTED of the game's last frame.
static FRAME_AT: AtomicU64 = AtomicU64::new(0);
/// Microseconds since STARTED at which this frame's turn of ours began.
static TURN_AT: AtomicU64 = AtomicU64::new(0);

#[unsafe(no_mangle)]
pub extern "system" fn DllMain(module: *mut c_void, reason: u32, process_ending: *mut c_void) -> i32 {
    match reason {
        DLL_PROCESS_ATTACH => load(module),
        DLL_PROCESS_DETACH => {
            SHUTDOWN.store(true, Ordering::SeqCst);
            if process_ending.is_null() {
                unload(module);
            }
        }
        _ => {}
    }
    1
}

fn load(module: *mut c_void) {
    folder::set_module(module);
    if vicehook::register(module, run) && !vicehook::on_keys(keys::on_key) {
        vicehook::log("this ViceHook has no key events: the keys of the station will not work");
    }
}

fn unload(module: *mut c_void) {
    crate::hold::uninstall();
    vicehook::off_keys(keys::on_key);
    let mut line = LINE.swap(0, Ordering::SeqCst);
    larp::subtitle::clear(&mut line);
    if let Some(radio) = RADIO.try_lock().ok().and_then(|mut radio| radio.take()) {
        radio.leave();
    }
    larp::uninstall();
    for _ in 0..STOP_CHECKS {
        if WORKERS.load(Ordering::SeqCst) == 0 {
            break;
        }
        std::thread::sleep(STOP_CHECK);
    }
    std::thread::sleep(5 * STOP_CHECK);
    vicehook::unregister(module);
}

extern "C" fn run() {
    let Some(base) = vicehook::game_base() else {
        vicehook::log("no game base from ViceHook: not started");
        return;
    };
    if !larp::install(base, Source { fill }) {
        return;
    }
    let (config, unknown) = Config::load(&folder::plugin().join(config::FILE));
    let unknown = crate::mem::take(unknown);
    for line in unknown {
        vicehook::log(&format!("{}: cannot read \"{line}\"", config::FILE));
    }
    for folder in [folder::data(), folder::logos()] {
        let _ = std::fs::create_dir_all(folder);
    }
    OTHER_RADIOS.store(config.other_radios, Ordering::SeqCst);
    let subtitles = config.subtitles && larp::subtitle::available();
    if config.subtitles && !subtitles {
        vicehook::log("subtitles are not available on this game build");
    }
    if config.debug {
        vicehook::log(&format!("the game's Speaker Name setting is {}", if larp::subtitle::speaker_names() { "on" } else { "off" }));
    }

    let spotify_hash = larp::name_hash(SPOTIFY_STATION);
    let mut car = config.spotify.then(|| {
        SPOTIFY_HASH.store(spotify_hash, Ordering::SeqCst);
        let folder = if config.spotify_folder.as_os_str().is_empty() { folder::data().join(SPOTIFY_FOLDER) } else { config.spotify_folder.clone() };
        let library = Arc::new(if config.demo { Library::with(&demo::lists()) } else { Library::new(&folder.join(SPOTIFY_LIBRARY), vicehook::log) });
        if config.demo {
            vicehook::log("Spotify: demo = yes: the demo's library is shown, Spotify is not started and nothing is played");
        }
        {
            let library = library.clone();
            work(move || library.run(&SHUTDOWN));
        }
        let covers = Arc::new(Covers::new(folder::data().join(SPOTIFY_COVERS)));
        for _ in 0..COVER_FETCHERS {
            let covers = covers.clone();
            work(move || covers.run(&SHUTDOWN));
        }
        let login_file = folder.join(SPOTIFY_LIBRARY);
        let settings = Settings { folder: folder.clone(), device: config.spotify_device.clone(), start: config.spotify_start.clone(), volume: config.spotify_volume, log_file: folder::data().join(SPOTIFY_LOG) };
        // Until the own player is set up, the Spotify app on this PC is the station's sound.
        let note = folder::data().join(SPOTIFY_APP_NOTE);
        let app = (config.spotify_app && (!config.demo || config.demo_sound)).then(|| Arc::new(Desktop::new(note.clone(), config.spotify_volume, vicehook::log)));
        // The YouTube Music window's side: nothing of it runs until the listener chooses it (`Car::take_source`).
        let window_note = folder::data().join(ytmusic::NOTE);
        let window = (!config.demo).then(|| Arc::new(Desktop::new(window_note.clone(), config.spotify_volume, vicehook::log)));
        let sound = SPOTIFY
            .get_or_init(|| {
                let sound = Sound::new(Arc::new(Soloist::new(settings, vicehook::log)), app);
                Arc::new(match window {
                    Some(window) => sound.and_window(window),
                    None => sound,
                })
            })
            .clone();
        if let Some(window) = sound.window_itself() {
            window.guarded_by(folder::file());
            if window_note.is_file() {
                work(move || {
                    if let desktop::Repair::Done(..) = desktop::repair_alone(&window_note) {
                        vicehook::log("YouTube Music: its window was left turned down the last time: it has its volume back");
                    }
                });
            }
        }
        if !config.demo {
            let (running, capturing) = (sound.own().clone(), sound.own().clone());
            work(move || running.run(&SHUTDOWN));
            work(move || capturing.capture(&SHUTDOWN));
        } else if config.demo_sound {
            sound.from_the_app();
        }
        if !config.demo || config.demo_sound {
            match sound.app_itself() {
                Some(app) => {
                    // Should the game end without the plugin's way out, the guard gives the app its volume back.
                    app.guarded_by(folder::file());
                    let (running, capturing) = (app.clone(), app.clone());
                    work(move || running.run(&SHUTDOWN));
                    work(move || capturing.capture(&SHUTDOWN));
                }
                // Switched off since it last ran: a volume it left turned down is still given back.
                None => work(move || {
                    if let desktop::Repair::Done(..) = desktop::repair_alone(&note) {
                        vicehook::log("Spotify: the Spotify app was left turned down the last time: it has its volume back");
                    }
                }),
            }
        }
        let own = (!config.spotify_logo.as_os_str().is_empty()).then(|| config.spotify_logo.clone());
        work(move || {
            let key = logo::prepare(own.as_deref(), logo::STREAM, &folder::logos());
            if let Some(key) = key {
                logo::make_pool(&folder::logos(), key);
            }
            *SPOTIFY_LOGO.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = key;
            let key = ytmusic::tile().and_then(|tile| logo::keep(&tile, &folder::logos()));
            if let Some(key) = key {
                logo::make_pool(&folder::logos(), key);
            }
            *WINDOW_LOGO.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = key;
        });
        let connect = Connect::new(sound.clone(), library.clone(), folder, login_file, config.spotify_device.clone(), config.demo, vicehook::log);
        let prefs_file = folder::data().join(SPOTIFY_SETTINGS);
        let prefs = Prefs::load(&prefs_file, Prefs { source: config.source, ..Prefs::first(subtitles, config.spotify_gain) });
        Car::new(spotify_hash, sound, library, covers, larp::subtitle::available(), config.demo, connect, prefs, prefs_file)
    });
    // What the plugin holds as it starts: the lists and the player are still coming.
    crate::mem::started();
    let mut keyboard = Keyboard::default();
    keys::STICK_KEYS.store(config.debug, Ordering::Relaxed);
    let mut menu = Menu::default();
    let mut kept = Kept::default();
    while !SHUTDOWN.load(Ordering::SeqCst) {
        vicehook::wait(0);
        FRAME_AT.store(since_start(), Ordering::Relaxed);
        TURN_AT.store(micros(), Ordering::Relaxed);
        keyboard.update();
        // While the panel stays open by itself, or the app on the phone is open, the d-pad's Left is theirs:
        // no hold of the radio menu's button.
        let staying = car.as_ref().is_some_and(Car::staying);
        let on_phone = car.as_ref().is_some_and(Car::on_the_phone);
        let (open, said) = menu.open(keyboard.is_down(keys::LEFT) && !staying && !on_phone, larp::action::radio, Instant::now());
        // With the app on the phone open, the d-pad is the app's and no radio menu is open.
        keyboard.set_menu(open && !car.as_ref().is_some_and(Car::on_the_phone));
        if let Some(said) = said {
            vicehook::log(&said);
        }
        if kept.is_due() {
            let mut listings = Vec::new();
            if config.spotify {
                // The same station under the name and the tile of where its music comes from.
                let (name, tile) = if SPOTIFY.get().is_some_and(|sound| sound.is_window()) { (ytmusic::STATION.to_string(), &WINDOW_LOGO) } else { (config.spotify_name.clone(), &SPOTIFY_LOGO) };
                listings.push(Listing { hash: spotify_hash, name, logo: *tile.lock().unwrap_or_else(|poisoned| poisoned.into_inner()), gain: f32::from_bits(SPOTIFY_GAIN.load(Ordering::SeqCst)) });
            }
            kept.update(listings, &config);
        }
        if let Some(car) = &mut car {
            car.frame(&keyboard, &config);
        }
    }
    // The plugin is going while the game runs on: an app open on the phone gives the home screen back.
    if let Some(car) = &mut car {
        car.leave_phone();
    }
}

/// Keeping our stations on the game's radio.
#[derive(Default)]
struct Kept {
    updated_at: Option<Instant>,
    settled_at: Option<Instant>,
    described: u32,
    /// Debug: tries made to tune the car in without anyone asking, and when the last one was.
    tune_tries: (u32, Option<Instant>),
    /// What was last written to the log as heard.
    heard: Option<larp::Heard>,
}

impl Kept {
    fn is_due(&self) -> bool {
        self.updated_at.is_none_or(|at| at.elapsed() >= UPDATE_EVERY)
    }

    /// Keeps the stations on the radio with their names and logos.
    fn update(&mut self, listings: Vec<Listing>, config: &Config) {
        self.updated_at = Some(Instant::now());
        let ours: Vec<u32> = listings.iter().map(|listing| listing.hash).collect();
        let Some(first) = ours.first().copied() else {
            return;
        };
        FIRST.store(first, Ordering::SeqCst);
        let Ok(mut radio) = RADIO.lock() else {
            return;
        };
        let radio = radio.get_or_insert_default();
        radio.show(listings, config.volume);
        if radio.show_next_logo(&folder::logos()) {
            self.settled_at = None;
        }
        if !radio.settled() && self.settled_at.is_none_or(|at| at.elapsed() >= RETRY) {
            self.settled_at = Some(Instant::now());
            radio.settle();
        }
        if config.debug && radio.settled() && self.described < 2 && self.settled_at.is_none_or(|at| at.elapsed() >= DESCRIBE_AFTER * self.described) {
            self.described += 1;
            let dump = folder::data().join(format!("dump{}", self.described));
            let _ = std::fs::create_dir_all(&dump);
            larp::describe(Some(&dump)).iter().for_each(|line| vicehook::log(line));
        }
        // Where the two ways of knowing what is heard part (a passenger's seat), the log says so.
        let heard = radio.heard();
        if self.heard != Some(heard) && (heard.0 != heard.1 || heard.2.is_some() || self.heard.is_some_and(|(own, car, carried)| own != car || carried.is_some())) {
            let name = |station: Option<u32>| station.map_or("none".to_string(), |hash| format!("{hash:08x}{}", if ours.contains(&hash) { " (ours)" } else { "" }));
            vicehook::log(&format!("radio: the player's own station is {}, the car they sit in plays {}, their headphones {}", name(heard.0), name(heard.1), name(heard.2)));
        }
        self.heard = Some(heard);
        // Debug: the car is tuned in to the first station by itself; once it was on one of ours it is left
        // alone, so that another station can be tried.
        let on_ours = radio.tuned().is_some_and(|tuned| ours.contains(&tuned));
        if config.debug && !on_ours && radio.settled() && self.tune_tries.0 < TUNE_TRIES && self.tune_tries.1.is_none_or(|at| at.elapsed() >= TUNE_EVERY) {
            self.tune_tries = (self.tune_tries.0 + 1, Some(Instant::now()));
            vicehook::log(&format!("debug: tuning the car in, try {}: {}", self.tune_tries.0, larp::tune_in(first)));
        }
        if on_ours {
            self.tune_tries.0 = TUNE_TRIES;
        }
    }
}

/// Called by the game for audio of a station, which it does while a radio that is heard is on it: the
/// player's own, or another one near them (their car when they stepped out, a car going by). All of them
/// are given the station, as with the game's own; with `other_radios = no` only the player's own is.
fn fill(station: u32, _stream: u32, samples: &mut [i16]) {
    // In the game's pause menu the radio is asked for audio but not heard: nothing is played into it.
    if since_start().saturating_sub(FRAME_AT.load(Ordering::Relaxed)) > GAME_STOPPED_AFTER {
        return samples.fill(0);
    }
    if station == SPOTIFY_HASH.load(Ordering::Relaxed) && station != 0 {
        let own = SPOTIFY_TUNED.load(Ordering::Relaxed);
        return match SPOTIFY.get() {
            Some(sound) if own || OTHER_RADIOS.load(Ordering::Relaxed) => sound.fill(samples, own),
            _ => samples.fill(0),
        };
    }
    samples.fill(0);
}

fn since_start() -> u64 {
    STARTED.get_or_init(Instant::now).elapsed().as_millis() as u64
}

/// Microseconds since the plugin started.
pub(crate) fn micros() -> u64 {
    STARTED.get_or_init(Instant::now).elapsed().as_micros() as u64
}

/// When this frame's turn of ours began, as `micros` counts.
pub(crate) fn turn_began() -> u64 {
    TURN_AT.load(Ordering::Relaxed)
}

pub(crate) fn work(run: impl FnOnce() + Send + 'static) {
    WORKERS.fetch_add(1, Ordering::SeqCst);
    std::thread::spawn(move || {
        run();
        WORKERS.fetch_sub(1, Ordering::SeqCst);
    });
}
