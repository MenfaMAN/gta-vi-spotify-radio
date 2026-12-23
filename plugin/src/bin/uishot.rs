//! Pictures of the Spotify screens as the game would draw them, made without the game: the real library and
//! covers, painted by the plugin's own code, laid over a screenshot.
//!
//!   uishot <login file> <covers folder> <backdrop.png> <out folder>
//!   uishot demo <covers folder> <backdrop.png> <out folder>      the made-up library of `demo = yes`
//!   uishot demo <covers folder> <backdrop.png> <out folder> <walk>   one picture per press of a walk:
//!                                                    n next, p previous, t take, b back
//!   uishot lite <covers folder> <backdrop.png> <out folder>      the pages of someone who has set nothing
//!                                                    up: the Spotify app on the PC is the sound
//!   uishot lite <covers folder> <backdrop.png> <out folder> real   the same, with what the Spotify app
//!                                                    on this PC plays right now and its own cover
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use spotify_radio::browse::{Asked, Browser, Key};
use spotify_radio::covers::Covers;
use spotify_radio::desktop::Desktop;
use spotify_radio::library::{Library, Source};
use spotify_radio::paint::Canvas;
use spotify_radio::prefs::Prefs;
use spotify_radio::screen::{self, HEIGHT, Hints, Look, Screen, Sprite, WIDTH, preview};
use spotify_radio::setup::{self, Login, Player};
use spotify_radio::soloist::{App, Now};

static STOP: AtomicBool = AtomicBool::new(false);
/// Ends the look at the Spotify app that `lite ... real` takes.
static STOP_APP: AtomicBool = AtomicBool::new(false);

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() != 5 && args.len() != 6 {
        eprintln!("usage: uishot <login file, or the word demo> <covers folder> <backdrop.png> <out folder>");
        std::process::exit(1);
    }
    let demo = args[1] == "demo";
    // The lite pages are those of someone with no login: a login file that is not there.
    let lite = args[1] == "lite";
    let library = Arc::new(if demo { Library::with(&spotify_radio::demo::lists()) } else { Library::new(Path::new(if lite { "no login" } else { &args[1] }), |text| println!("{text}")) });
    let covers = Arc::new(Covers::new(args[2].clone().into()));
    for _ in 0..4 {
        let covers = covers.clone();
        std::thread::spawn(move || covers.run(&STOP));
    }
    {
        let library = library.clone();
        std::thread::spawn(move || library.run(&STOP));
    }
    let backdrop = image::open(&args[3]).expect("the backdrop").resize_exact(WIDTH as u32, HEIGHT as u32, image::imageops::FilterType::Triangle).to_rgba8();
    let under = Canvas { width: WIDTH as u32, height: HEIGHT as u32, pixels: backdrop.into_raw() };
    let out = Path::new(&args[4]);
    std::fs::create_dir_all(out).expect("the out folder");
    let mut screen = Screen::new(covers.clone()).expect("a font");
    let mut prefs = Prefs::first(true, 3.0);
    // The settings as someone sees them who has everything connected, and as on the first day.
    let account = |player: Player, login: Login, take: &str| [setup::player_row(&player, take, "GTA VI car radio", r"D:\Games\Radio\soloist\bin"), setup::library_row(&login, take)];
    let connected = screen::lines(&account(Player::Ready, Login::Connected(if demo { "you".into() } else { "the listener".into() }), "X"), &prefs);
    let mut browser = Browser::on(0, connected.len());
    browser.rest(&library);

    // Until everything asked for has come, a screen is painted again and again; then it is saved.
    let settle = |screen: &mut Screen, paint: &dyn Fn(&mut Screen) -> Vec<Sprite>| {
        let started = Instant::now();
        let mut seen = (u32::MAX, u32::MAX);
        let mut quiet_since = Instant::now();
        loop {
            paint(screen);
            let state = (library.version(), covers.version());
            if state != seen || !covers.idle() {
                (seen, quiet_since) = (state, Instant::now());
            }
            if quiet_since.elapsed() > Duration::from_millis(1500) || started.elapsed() > Duration::from_secs(40) {
                std::thread::sleep(Duration::from_millis(300));
                return paint(screen);
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    };
    let save = |name: &str, screen: &Screen, sprites: &[Sprite]| {
        let frame = preview(&under, &screen.layers, sprites);
        let file = out.join(format!("{name}.png"));
        image::RgbaImage::from_raw(frame.width, frame.height, frame.pixels).expect("a frame").save(&file).expect("saving");
        println!("{}  ({} sprites)", file.display(), sprites.len());
    };

    if lite {
        let pad = Hints::pad();
        let keyboard = Hints { moves: [",".into(), ".".into()], take: "P".into(), back: "F8".into(), hold: Default::default(), track: ["PgUp".into(), "PgDn".into()], volume: ["[".into(), "]".into()], said: String::new() };
        let rows = |open: bool, take: &str| screen::lines(&[setup::app_row(&Player::Missing, open, take), setup::library_row(&Login::NoClient, take)], &prefs);
        let mut playing = Now { album: "Currents".into(), app: App::Open, ..spotify_radio::demo::first() };
        if args.get(5).is_some_and(|word| word == "real") {
            // The app is only read: it is not turned down, started or paused for this.
            let app = Arc::new(Desktop::new(out.join("no-note.txt"), 100, |text| println!("{text}")));
            let reader = std::thread::spawn({
                let app = app.clone();
                move || app.run(&STOP_APP)
            });
            std::thread::sleep(Duration::from_secs(3));
            playing = app.now();
            if let Some((name, file)) = app.take_cover() {
                covers.give(&name, file);
            }
            STOP_APP.store(true, Ordering::SeqCst);
            let _ = reader.join();
            println!("the Spotify app plays: {} - {} ({})", playing.by, playing.title, playing.album);
        }
        let home = Browser::on(spotify_radio::browse::HOME, connected.len());
        let mut settings = Browser::on(spotify_radio::browse::SETTINGS, connected.len());
        settings.press(Key::Next, &library);
        let nothing = |app: App| Now { app, paused: true, ..Now::default() };
        let sprites = settle(&mut screen, &|screen| screen.panel(&home, &library, &playing, &pad, &[], Look::of(&prefs)));
        save("1-now-playing", &screen, &sprites);
        let paused = Now { paused: true, ..playing.clone() };
        let sprites = settle(&mut screen, &|screen| screen.panel(&home, &library, &paused, &keyboard, &[], Look::of(&prefs)));
        save("2-now-playing-paused-keyboard", &screen, &sprites);
        let lines = rows(true, "X");
        let sprites = settle(&mut screen, &|screen| screen.panel(&settings, &library, &playing, &pad, &lines, Look::of(&prefs)));
        save("3-settings", &screen, &sprites);
        let sprites = settle(&mut screen, &|screen| screen.panel(&home, &library, &nothing(App::Closed), &pad, &[], Look::of(&prefs)));
        save("4-open-spotify", &screen, &sprites);
        let lines = rows(false, "P");
        let sprites = settle(&mut screen, &|screen| screen.panel(&settings, &library, &nothing(App::Closed), &keyboard, &lines, Look::of(&prefs)));
        save("5-settings-spotify-closed", &screen, &sprites);
        let sprites = settle(&mut screen, &|screen| screen.panel(&home, &library, &nothing(App::Open), &pad, &[], Look::of(&prefs)));
        save("6-nothing-playing", &screen, &sprites);
        // A library connected while the sound is still the app's: Home is the library's, as ever.
        let own = Arc::new(Library::with(&spotify_radio::demo::lists()));
        let sprites = settle(&mut screen, &|screen| screen.panel(&home, &own, &playing, &pad, &[], Look::of(&prefs)));
        save("7-with-a-library", &screen, &sprites);
        STOP.store(true, Ordering::SeqCst);
        return;
    }
    let playing = if demo {
        spotify_radio::demo::first()
    } else {
        let songs = Source::Tracks(library.liked_songs().unwrap_or_default());
        library.get(&songs);
        std::thread::sleep(Duration::from_secs(4));
        let song = library.get(&songs).rows.first().cloned().unwrap_or_default();
        Now { uri: song.uri, title: song.title, by: song.by, seconds: 72.0, length: song.seconds.max(100.0), cover: song.image, ready: true, ..Now::default() }
    };
    let pad = Hints::pad();
    let keyboard = Hints { moves: [",".into(), ".".into()], take: "P".into(), back: "F8".into(), hold: Default::default(), track: ["PgUp".into(), "PgDn".into()], volume: ["[".into(), "]".into()], said: String::new() };

    if let Some(walk) = args.get(5) {
        let mut playing = playing;
        let sprites = settle(&mut screen, &|screen| screen.panel(&browser, &library, &playing, &pad, &connected, Look::of(&prefs)));
        save("walk-00", &screen, &sprites);
        for (step, letter) in walk.chars().enumerate() {
            let key = match letter {
                'n' => Key::Next,
                'p' => Key::Previous,
                't' => Key::Take,
                _ => Key::Back,
            };
            match browser.press(key, &library) {
                Asked::Play { uri, .. } => playing = Now { shuffle: playing.shuffle, ..spotify_radio::demo::playing(&uri).unwrap_or_else(|| playing.clone()) },
                Asked::Shuffle => playing.shuffle = !playing.shuffle,
                Asked::Pause => playing.paused = !playing.paused,
                Asked::Setting(row) => drop(row.checked_sub(2).and_then(|row| prefs.step(row))),
                Asked::Nothing => {}
            }
            let lines = screen::lines(&account(Player::Ready, Login::Connected("you".into()), "X"), &prefs);
            let sprites = settle(&mut screen, &|screen| screen.panel(&browser, &library, &playing, &pad, &lines, Look::of(&prefs)));
            save(&format!("walk-{:02}", step + 1), &screen, &sprites);
        }
        STOP.store(true, Ordering::SeqCst);
        return;
    }
    // Home, as the menu opens on it: at its top, on a tile, down its shelves, and one of its cards opened.
    let sprites = settle(&mut screen, &|screen| screen.panel(&browser, &library, &playing, &pad, &connected, Look::of(&prefs)));
    save("0a-home", &screen, &sprites);
    for (presses, name) in [(3, "0b-home-on-a-tile"), (8, "0c-home-on-a-shelf"), (7, "0d-home-further"), (12, "0e-home-its-foot")] {
        for _ in 0..presses {
            browser.press(Key::Next, &library);
        }
        let sprites = settle(&mut screen, &|screen| screen.panel(&browser, &library, &playing, &pad, &connected, Look::of(&prefs)));
        save(name, &screen, &sprites);
    }
    browser = Browser::on(spotify_radio::browse::HOME, connected.len());
    browser.press(Key::Next, &library);
    browser.press(Key::Take, &library);
    let sprites = settle(&mut screen, &|screen| screen.panel(&browser, &library, &playing, &pad, &connected, Look::of(&prefs)));
    save("0f-home-one-opened", &screen, &sprites);
    browser = Browser::on(spotify_radio::browse::PLAYLISTS, connected.len());
    browser.rest(&library);
    let sprites = settle(&mut screen, &|screen| screen.panel(&browser, &library, &playing, &pad, &connected, Look::of(&prefs)));
    save("1-opened", &screen, &sprites);
    for _ in 0..4 {
        browser.press(Key::Next, &library);
    }
    let started = Instant::now();
    let sprites = screen.panel(&browser, &library, &playing, &pad, &connected, Look::of(&prefs));
    println!("a move within what is in view: painted in {:.1} ms", started.elapsed().as_secs_f64() * 1000.0);
    save("2-on-a-playlist", &screen, &sprites);
    for _ in 0..9 {
        browser.press(Key::Next, &library);
    }
    let started = Instant::now();
    screen.panel(&browser, &library, &playing, &pad, &connected, Look::of(&prefs));
    println!("a move to the next rows: painted in {:.1} ms", started.elapsed().as_secs_f64() * 1000.0);
    let sprites = settle(&mut screen, &|screen| screen.panel(&browser, &library, &playing, &pad, &connected, Look::of(&prefs)));
    save("3-further-playlists", &screen, &sprites);
    browser.press(Key::Take, &library);
    let sprites = settle(&mut screen, &|screen| screen.panel(&browser, &library, &playing, &pad, &connected, Look::of(&prefs)));
    save("4-playlist-opened", &screen, &sprites);
    for _ in 0..6 {
        browser.press(Key::Next, &library);
    }
    let sprites = settle(&mut screen, &|screen| screen.panel(&browser, &library, &Now { shuffle: true, ..playing.clone() }, &pad, &connected, Look::of(&prefs)));
    save("5-on-a-song", &screen, &sprites);
    browser.press(Key::Back, &library);
    browser.press(Key::Back, &library);
    let sprites = settle(&mut screen, &|screen| screen.panel(&browser, &library, &playing, &pad, &connected, Look::of(&prefs)));
    save("6-podcasts", &screen, &sprites);
    browser.press(Key::Take, &library);
    settle(&mut screen, &|screen| screen.panel(&browser, &library, &playing, &pad, &connected, Look::of(&prefs)));
    for _ in 0..9 {
        browser.press(Key::Next, &library);
    }
    let episode = Now { paused: true, episode: true, ..playing.clone() };
    let sprites = settle(&mut screen, &|screen| screen.panel(&browser, &library, &episode, &keyboard, &connected, Look::of(&prefs)));
    save("7-episodes-keyboard", &screen, &sprites);
    browser.press(Key::Back, &library);
    browser.press(Key::Back, &library);
    browser.press(Key::Next, &library);
    let sprites = settle(&mut screen, &|screen| screen.panel(&browser, &library, &playing, &pad, &connected, Look::of(&prefs)));
    save("8-albums", &screen, &sprites);
    browser.press(Key::Take, &library);
    settle(&mut screen, &|screen| screen.panel(&browser, &library, &playing, &pad, &connected, Look::of(&prefs)));
    browser.press(Key::Next, &library);
    browser.press(Key::Next, &library);
    browser.press(Key::Next, &library);
    let sprites = settle(&mut screen, &|screen| screen.panel(&browser, &library, &playing, &pad, &connected, Look::of(&prefs)));
    save("9-album-opened", &screen, &sprites);
    let sprites = settle(&mut screen, &|screen| screen.panel(&Browser::default(), &library, &Now::default(), &pad, &connected, Look::of(&prefs)));
    save("10-nothing-playing", &screen, &sprites);
    let mut settings = Browser::on(spotify_radio::browse::SETTINGS, connected.len());
    settings.press(Key::Next, &library);
    for _ in 0..4 {
        settings.press(Key::Next, &library);
    }
    let sprites = settle(&mut screen, &|screen| screen.panel(&settings, &library, &playing, &pad, &connected, Look::of(&prefs)));
    save("11-settings", &screen, &sprites);
    // The first day: nothing connected, on the player's row, with the keyboard's names.
    let first_day = screen::lines(&account(Player::NeedsKey, Login::NoClient, "P"), &prefs);
    let mut settings = Browser::on(spotify_radio::browse::SETTINGS, first_day.len());
    settings.press(Key::Next, &library);
    let sprites = settle(&mut screen, &|screen| screen.panel(&settings, &library, &Now::default(), &keyboard, &first_day, Look::of(&prefs)));
    save("12-settings-first-day", &screen, &sprites);
    // Set otherwise: another colour, more of the game showing through.
    prefs.step(3);
    prefs.step(3);
    prefs.step(2);
    let other = screen::lines(&account(Player::NeedsPairing, Login::Waiting, "X"), &prefs);
    let sprites = settle(&mut screen, &|screen| screen.panel(&settings, &library, &playing, &pad, &other, Look::of(&prefs)));
    save("13-settings-other-colour", &screen, &sprites);
    // What was just done, at the foot of the panel.
    let said = Hints { said: "Playing Let It Happen".into(), ..Hints::pad() };
    let sprites = settle(&mut screen, &|screen| screen.panel(&Browser::default(), &library, &playing, &said, &connected, Look::of(&prefs)));
    save("14-said", &screen, &sprites);
    STOP.store(true, Ordering::SeqCst);
}
