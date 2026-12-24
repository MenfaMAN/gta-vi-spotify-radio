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
//!   uishot window <covers folder> <backdrop.png> <out folder>    the pages with YouTube Music as the source:
//!                                                    its window playing, open with nothing in it, not open,
//!                                                    and the settings
//!   uishot demo <covers folder> <backdrop.png> <out folder> nav     the panel kept open and walked with
//!                                                    the D-pad: its foot, and a walk in four directions
//!   uishot demo <covers folder> <backdrop.png> <out folder> check   the page "Is it working?" and its chip,
//!                                                    in every colour
//!   uishot player <covers folder> <backdrop.png> <out folder>    the player's side: shuffle and repeat,
//!                                                    what comes next, the devices, in every state
//!   uishot player <covers folder> <backdrop.png> <out folder> <login file>   the same pages with what
//!                                                    Spotify says right now for that login (read only)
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
    // The player's pages are shown over the demo's library, or with a login over the listener's own.
    let player = args[1] == "player";
    let demo = args[1] == "demo" || (player && args.len() == 5);
    // The lite pages are those of someone with no login: a login file that is not there.
    let lite = args[1] == "lite" || args[1] == "window";
    let library = Arc::new(if demo { Library::with(&spotify_radio::demo::lists()) } else { Library::new(Path::new(if lite { "no login" } else if player { &args[5] } else { &args[1] }), |text| println!("{text}")) });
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

    if args[1] == "window" {
        use spotify_radio::browse::{HOME, NO_LIBRARY, SETTINGS};
        use spotify_radio::stay::Foot;
        use spotify_radio::ytmusic;
        let (pad, keyboard) = (Hints::pad(), Hints::keyboard("P".into(), ["PgUp".into(), "PgDn".into()], ["[".into(), "]".into()]));
        let none = Library::none();
        let chosen = Prefs { source: spotify_radio::prefs::WINDOW, ..prefs };
        // A cover drawn here stands in for the one the window gives.
        let cover = image::RgbaImage::from_fn(544, 544, |x, y| image::Rgba([(x / 3) as u8 + 60, 70, (y / 3) as u8 + 60, 255]));
        let mut file = std::io::Cursor::new(Vec::new());
        cover.write_to(&mut file, image::ImageFormat::Png).expect("a cover");
        covers.give("appcover:preview", Arc::new(file.into_inner()));
        let playing = Now { uri: "app:x".into(), title: "A Song From The Window".into(), by: "Its Artist".into(), album: "Its Album".into(), seconds: 71.0, length: 214.0, cover: "appcover:preview".into(), app: App::WindowOpen, volume: 100, ..Now::default() };
        let nothing = |app: App| Now { app, paused: true, ..Now::default() };
        let on = |tab: usize, rows: usize| {
            let mut browser = Browser::on(tab, rows);
            browser.only(&NO_LIBRARY);
            browser.enter();
            browser
        };
        let inside = |pad: bool| Foot::Inside { pad, lasts: Some(10) };
        let mut shoot = |name: &str, browser: &Browser, now: &Now, hints: &Hints, lines: &[screen::Line], foot: Foot, prefs: &Prefs| {
            screen.stay = foot;
            screen.player = if now.app == App::NotUsed { Arc::default() } else { ytmusic::view() };
            let library = if now.app == App::NotUsed { &*library } else { &none };
            let sprites = settle(&mut screen, &|screen| screen.panel(browser, library, now, hints, lines, Look::of(prefs)));
            save(name, &screen, &sprites);
        };
        let home = on(HOME, connected.len());
        shoot("w1-playing", &home, &playing, &pad, &[], Foot::Peek { pad: true }, &chosen);
        shoot("w2-paused-keyboard", &home, &Now { paused: true, ..playing.clone() }, &keyboard, &[], inside(false), &chosen);
        shoot("w3-not-open", &home, &nothing(App::WindowClosed), &pad, &[], inside(true), &chosen);
        shoot("w4-open-nothing-playing", &home, &nothing(App::WindowOpen), &pad, &[], inside(true), &chosen);
        let mut settings = on(SETTINGS, connected.len());
        spotify_radio::grid::step(&mut settings, spotify_radio::grid::Way::Down, &none);
        shoot("w5-settings-not-open", &settings, &nothing(App::WindowClosed), &pad, &screen::lines(&ytmusic::rows(false, "A"), &chosen), inside(true), &chosen);
        settings.setting = connected.len() - 1;
        shoot("w6-settings-open", &settings, &playing, &pad, &screen::lines(&ytmusic::rows(true, "A"), &chosen), inside(true), &chosen);
        let mut spotify = Browser::on(SETTINGS, connected.len());
        spotify.enter();
        (spotify.tabs, spotify.setting) = (false, connected.len() - 1);
        shoot("w7-settings-spotify", &spotify, &spotify_radio::demo::first(), &pad, &connected, inside(true), &prefs);
        std::fs::write(out.join("w8-tile.png"), ytmusic::tile().expect("a tile")).expect("saving");
        STOP.store(true, Ordering::SeqCst);
        return;
    }
    if lite {
        let pad = Hints::pad();
        let keyboard = Hints::keyboard("P".into(), ["PgUp".into(), "PgDn".into()], ["[".into(), "]".into()]);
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
    let keyboard = Hints::keyboard("P".into(), ["PgUp".into(), "PgDn".into()], ["[".into(), "]".into()]);

    if args.get(5).is_some_and(|word| word == "check") {
        // The settings with the chip at their right, then the page it opens, for one well set up and for others.
        use spotify_radio::check::{self, Facts, Headphones, Sounds, Version};
        use spotify_radio::grid::{self, Way};
        use spotify_radio::stay::Foot;
        const CAR: &str = "GTA VI car radio";
        let mut browser = Browser::on(spotify_radio::browse::SETTINGS, connected.len());
        browser.enter();
        let mut shoot = |name: &str, browser: &Browser, now: &Now, facts: &Facts, rows: &[screen::Line], with_pad: bool| {
            let hints = if with_pad { &pad } else { &keyboard };
            screen.stay = Foot::Inside { pad: with_pad, lasts: Some(10) };
            screen.checks = check::lines(facts, &hints.take, CAR).to_vec();
            let sprites = settle(&mut screen, &|screen| screen.panel(browser, &library, now, hints, rows, Look::of(&prefs)));
            save(name, &screen, &sprites);
        };
        let first_day = screen::lines(&account(Player::Missing, Login::NoClient, "Enter"), &prefs);
        shoot("c1-settings-all-well", &browser, &playing, &check::all_well(), &connected, true);
        grid::step(&mut browser, Way::Right, &library);
        shoot("c2-on-the-chip", &browser, &playing, &check::all_well(), &connected, true);
        shoot("c3-on-the-chip-something-to-do", &browser, &Now { paused: true, ..Now::default() }, &check::first_evening(), &first_day, false);
        grid::press(&mut browser, Key::Take, &library);
        shoot("c4-all-well", &browser, &playing, &check::all_well(), &connected, true);
        shoot("c5-first-evening-keyboard", &browser, &Now { paused: true, app: App::Closed, ..Now::default() }, &check::first_evening(), &first_day, false);
        let paused = Facts { headphones: Some(Headphones::Off), sounds: Sounds::Paused, ..check::all_well() };
        shoot("c6-paused", &browser, &Now { paused: true, ..playing.clone() }, &paused, &connected, true);
        let troubled = Facts { version: Some(Version::Other { whole: false }), vise: Some(false), player: Player::NeedsPairing, answered: Some(false), headphones: Some(Headphones::NoneOwned), sounds: Sounds::Elsewhere("Living room TV".into()), ..check::all_well() };
        shoot("c7-all-of-it-red", &browser, &playing, &troubled, &connected, true);
        let unknown = Facts { version: Some(Version::Other { whole: true }), vise: None, player: Player::Starting, answered: None, headphones: None, sounds: Sounds::Waiting, ..check::all_well() };
        shoot("c8-nothing-known-yet", &browser, &playing, &unknown, &connected, true);
        STOP.store(true, Ordering::SeqCst);
        return;
    }
    if args.get(5).is_some_and(|word| word == "nav") {
        // The panel kept open and walked with the D-pad: the offer at the foot, then a walk in four directions.
        use spotify_radio::grid::Way::{Down, Left, Right, Up};
        use spotify_radio::grid::{self, Way};
        use spotify_radio::stay::Foot;
        let inside = |pad: bool| Foot::Inside { pad, lasts: Some(10) };
        let walk = |browser: &mut Browser, ways: &[Way]| {
            for way in ways {
                grid::step(browser, *way, &library);
            }
            println!("on {:?}", grid::stop(browser, &library));
        };
        let mut shoot = |name: &str, browser: &Browser, hints: &Hints, foot: Foot| {
            screen.stay = foot;
            let sprites = settle(&mut screen, &|screen| screen.panel(browser, &library, &playing, hints, &connected, Look::of(&prefs)));
            save(name, &screen, &sprites);
        };
        spotify_radio::search::configure(300, true);
        let mut browser = Browser::on(spotify_radio::browse::HOME, connected.len());
        browser.look();
        shoot("n01-menu-held", &browser, &pad, Foot::Peek { pad: true });
        shoot("n02-menu-held-keyboard", &browser, &keyboard, Foot::Peek { pad: false });
        browser.enter();
        shoot("n03-gone-in", &browser, &pad, inside(true));
        walk(&mut browser, &[Down, Down, Down, Right, Right]);
        shoot("n04-home-on-a-shelf", &browser, &pad, inside(true));
        grid::back(&mut browser);
        walk(&mut browser, &[Right, Right]);
        shoot("n05-on-playlists", &browser, &pad, inside(true));
        walk(&mut browser, &[Down, Right, Right]);
        grid::press(&mut browser, Key::Take, &library);
        walk(&mut browser, &[Down, Down, Down, Down]);
        shoot("n06-on-a-song", &browser, &pad, inside(true));
        shoot("n07-on-a-song-keyboard", &browser, &keyboard, inside(false));
        walk(&mut browser, &[Left, Up, Right]);
        shoot("n08-on-a-chip-until-closed", &browser, &pad, Foot::Inside { pad: true, lasts: None });
        let mut search = Browser::on(spotify_radio::browse::SEARCH, connected.len());
        search.enter();
        walk(&mut search, &[Down, Down, Right, Right, Right]);
        shoot("n09-search-letters", &search, &pad, inside(true));
        search.search.text = "the".into();
        for _ in 0..40 {
            search.search.found(&library);
            std::thread::sleep(Duration::from_millis(25));
        }
        shoot("n10-search-found", &search, &pad, inside(true));
        walk(&mut search, &[Down, Down, Down, Down]);
        shoot("n11-search-on-a-song", &search, &pad, inside(true));
        let mut settings = Browser::on(spotify_radio::browse::SETTINGS, connected.len());
        settings.enter();
        walk(&mut settings, &[Down, Down, Down, Down, Down, Down, Down, Down]);
        shoot("n12-settings", &settings, &pad, inside(true));
        STOP.store(true, Ordering::SeqCst);
        return;
    }
    if let Some(words) = args.get(5).and_then(|word| word.strip_prefix("search")) {
        // The search, state by state, and the liked songs: `search` alone looks for "the", `search:<words>` for those.
        use spotify_radio::browse::{PLAYLISTS, SEARCH};
        use spotify_radio::search::{self, Cell, State};
        let words = words.strip_prefix(':').unwrap_or("the").to_lowercase();
        search::configure(300, demo);
        let type_in = |browser: &mut Browser, text: &str| {
            for letter in text.chars() {
                let wanted = if letter == ' ' { Cell::Space } else { Cell::Letter(letter) };
                for _ in 0..search::CELLS {
                    if search::cell(browser.search.cell) != wanted {
                        browser.press(Key::Next, &library);
                    }
                }
                browser.press(Key::Take, &library);
            }
        };
        let shoot = |name: &str, screen: &mut Screen, browser: &Browser, hints: &Hints, wait: bool| {
            // The answer first, then its covers.
            let asked = Instant::now();
            while wait && browser.search.found(&library).1 == State::Looking && asked.elapsed() < Duration::from_secs(20) {
                std::thread::sleep(Duration::from_millis(50));
            }
            let sprites = if wait { settle(screen, &|screen| screen.panel(browser, &library, &playing, hints, &connected, Look::of(&prefs))) } else { screen.panel(browser, &library, &playing, hints, &connected, Look::of(&prefs)) };
            save(name, screen, &sprites);
        };
        let mut browser = Browser::on(SEARCH, connected.len());
        browser.press(Key::Next, &library);
        shoot("s1-search-nothing-typed", &mut screen, &browser, &pad, true);
        let (first, rest) = words.split_at(1);
        type_in(&mut browser, first);
        shoot("s2-one-letter", &mut screen, &browser, &pad, true);
        type_in(&mut browser, rest);
        shoot("s3-just-typed-searching", &mut screen, &browser, &pad, false);
        shoot("s4-found", &mut screen, &browser, &pad, true);
        let (found, state) = browser.search.found(&library);
        println!("search for {words:?}: {state:?}, {:?} of songs, albums, playlists, podcasts", found.kinds.each_ref().map(Vec::len));
        // Down into what was found, along it, and one of it opened.
        browser.search.key(search::Typed::Enter, &library);
        shoot("s6-in-what-was-found", &mut screen, &browser, &pad, true);
        for _ in 0..5 {
            browser.press(Key::Next, &library);
        }
        shoot("s7-further-along", &mut screen, &browser, &pad, true);
        let other = found.places().iter().position(|(column, _)| *column != 0).unwrap_or(0);
        browser.search.at = other;
        shoot("s8-on-something-to-open", &mut screen, &browser, &pad, true);
        browser.press(Key::Take, &library);
        shoot("s9-opened", &mut screen, &browser, &pad, true);
        browser.press(Key::Back, &library);
        browser.press(Key::Back, &library);
        shoot("s10-back-on-the-letters-keyboard", &mut screen, &browser, &keyboard, true);
        // Words Spotify has nothing for; and the menu opened again later, the words still there.
        let mut nothing = Browser::on(SEARCH, connected.len());
        nothing.press(Key::Next, &library);
        type_in(&mut nothing, "zzqxj");
        shoot("s11-nothing-found", &mut screen, &nothing, &pad, true);
        browser.rest(&library);
        shoot("s12-opened-again-on-what-plays", &mut screen, &browser, &pad, true);
        // Someone with no library connected.
        search::configure(300, false);
        let nobody = Arc::new(Library::new(Path::new("no login"), |_| {}));
        let mut asking = Browser::on(SEARCH, connected.len());
        asking.press(Key::Next, &nobody);
        let sprites = settle(&mut screen, &|screen| screen.panel(&asking, &nobody, &playing, &pad, &connected, Look::of(&prefs)));
        save("s13-no-library", &screen, &sprites);
        search::configure(300, demo);
        // The liked songs: first among the playlists, opened, and a song of them.
        let mut liked = Browser::on(PLAYLISTS, connected.len());
        liked.press(Key::Next, &library);
        shoot("l1-liked-songs-first-among-playlists", &mut screen, &liked, &pad, true);
        liked.press(Key::Take, &library);
        shoot("l2-liked-songs-opened", &mut screen, &liked, &pad, true);
        for _ in 0..5 {
            liked.press(Key::Next, &library);
        }
        shoot("l3-on-a-liked-song", &mut screen, &liked, &pad, true);
        let mut home = Browser::on(spotify_radio::browse::HOME, connected.len());
        for _ in 0..12 {
            home.press(Key::Next, &library);
        }
        shoot("l4-home-your-playlists", &mut screen, &home, &pad, true);
        STOP.store(true, Ordering::SeqCst);
        return;
    }
    if player {
        use spotify_radio::devices::Device;
        use spotify_radio::modes::{CHIPS, DEVICES, Modes, REPEAT, Repeat, SHUFFLE};
        use spotify_radio::remote::{Check, Needs, View, Way};
        const CAR: &str = "GTA VI car radio";
        let set = |shuffle: bool, repeat: Repeat| Some(Modes { shuffle, repeat, can_shuffle: true, can_repeat: true });
        let on_chip = |chip: usize| {
            let mut browser = Browser::on(spotify_radio::browse::HOME, connected.len());
            (browser.chip, browser.on_now) = (Some(chip), false);
            browser
        };
        let on_device = |at: usize, of: usize| {
            let mut browser = on_chip(DEVICES);
            (browser.device, browser.devices) = (Some(at), of);
            browser
        };
        let home = Browser::on(spotify_radio::browse::HOME, connected.len());
        let mut shot = |name: &str, browser: &Browser, library: &Library, now: &Now, hints: &Hints, view: &View| {
            screen.player = Arc::new(view.clone());
            let sprites = settle(&mut screen, &|screen| screen.panel(browser, library, now, hints, &connected, Look::of(&prefs)));
            save(name, &screen, &sprites);
        };
        let said = |text: &str| Hints { said: text.into(), ..Hints::pad() };
        if !demo {
            // What Spotify says right now, read as the panel reads it; nothing is changed.
            let mut check = Check::new(library.clone(), None, Way::Api, CAR, |text| println!("{text}"));
            let view = check.look();
            println!("read from Spotify: shuffle and repeat {:?}; {} next; {} devices; plays elsewhere: {}", view.modes.map(|modes| (modes.shuffle, modes.repeat)), view.queue.len(), view.devices.len(), view.elsewhere.is_some());
            shot("r1-real-next-up", &home, &library, &playing, &pad, &view);
            shot("r2-real-devices", &on_device(view.devices.iter().position(|device| device.active).unwrap_or(0), view.devices.len()), &library, &playing, &pad, &view);
            STOP.store(true, Ordering::SeqCst);
            return;
        }
        let songs: Vec<_> = spotify_radio::demo::lists().into_iter().filter(|(source, _)| matches!(source, Source::Tracks(_))).flat_map(|(_, rows)| rows).collect();
        let device = |name: &str, kind: &str, active: bool| Device { id: name.into(), name: name.into(), kind: kind.into(), active, restricted: false, ours: name == CAR };
        let devices = |playing_on: &str| vec![device(CAR, "Speaker", playing_on == CAR), device("Kitchen", "Speaker", playing_on == "Kitchen"), device("Living room TV", "TV", false), device("My phone", "Smartphone", playing_on == "My phone"), device("This PC", "Computer", false)];
        let base = View { version: 1, modes: set(false, Repeat::Off), needs: Needs::Nothing, queue: songs.iter().skip(1).take(9).cloned().collect(), queue_known: true, devices: devices(CAR), devices_known: true, elsewhere: None };
        shot("p01-chips-and-next-up", &home, &library, &playing, &pad, &base);
        shot("p02-on-devices-chip", &on_chip(CHIPS - 1), &library, &playing, &pad, &base);
        shot("p03-shuffle-on", &on_chip(SHUFFLE), &library, &playing, &said("Shuffle on"), &View { modes: set(true, Repeat::Off), ..base.clone() });
        shot("p04-repeat-all", &on_chip(REPEAT), &library, &playing, &said("Repeat all"), &View { modes: set(true, Repeat::All), ..base.clone() });
        shot("p05-repeat-one", &on_chip(REPEAT), &library, &playing, &pad, &View { modes: set(false, Repeat::One), ..base.clone() });
        shot("p06-devices", &on_device(0, 5), &library, &playing, &pad, &base);
        let moved = View { devices: devices("My phone"), elsewhere: Some("My phone".into()), ..base.clone() };
        shot("p07-devices-moved-to-the-phone", &on_device(3, 5), &library, &playing, &said("Playing on My phone"), &moved);
        shot("p08-playing-elsewhere", &home, &library, &playing, &pad, &moved);
        // On a song of an opened playlist: the long press is offered at the foot, and then said.
        let mut browser = Browser::on(spotify_radio::browse::PLAYLISTS, connected.len());
        browser.press(Key::Next, &library);
        browser.press(Key::Take, &library);
        settle(&mut screen, &|screen| screen.panel(&browser, &library, &playing, &pad, &connected, Look::of(&prefs)));
        for _ in 0..4 {
            browser.press(Key::Next, &library);
        }
        let mut shot = |name: &str, browser: &Browser, library: &Library, now: &Now, hints: &Hints, view: &View| {
            screen.player = Arc::new(view.clone());
            let sprites = settle(&mut screen, &|screen| screen.panel(browser, library, now, hints, &connected, Look::of(&prefs)));
            save(name, &screen, &sprites);
        };
        shot("p09-on-a-song-hold-to-queue", &browser, &library, &playing, &pad, &base);
        let song = spotify_radio::queue::song_on(&browser, &library).expect("on a song");
        let added = View { queue: std::iter::once(song.clone()).chain(base.queue.iter().cloned()).collect(), ..base.clone() };
        shot("p10-added-to-the-queue", &browser, &library, &playing, &said(&format!("Added to the queue: {}", song.title)), &added);
        shot("p11-on-a-song-keyboard", &browser, &library, &playing, &keyboard, &base);
        // Someone who has set nothing up: the Spotify app says how it shuffles and repeats; the queue and
        // the devices say what they need.
        let nobody = Library::new(Path::new("no login"), |_| {});
        let from_app = Now { album: "Currents".into(), app: App::Open, ..spotify_radio::demo::first() };
        let lite = View { version: 1, modes: Some(Modes { shuffle: true, repeat: Repeat::All, can_shuffle: true, can_repeat: true }), needs: Needs::Login, ..View::default() };
        shot("p12-nothing-set-up", &on_chip(REPEAT), &nobody, &from_app, &said("Repeat all"), &lite);
        shot("p13-nothing-set-up-devices", &on_device(0, 0), &nobody, &from_app, &pad, &lite);
        shot("p14-older-login", &on_device(0, 0), &library, &playing, &pad, &View { needs: Needs::Again, ..base.clone() });
        // The own player without the library: it says itself how it shuffles and repeats.
        shot("p15-own-player-no-library", &on_chip(SHUFFLE), &nobody, &playing, &pad, &View { version: 1, modes: set(true, Repeat::One), needs: Needs::Login, ..View::default() });
        // Nothing plays: Spotify says nothing of shuffle and repeat, and nothing is queued.
        shot("p16-nothing-playing", &on_chip(SHUFFLE), &library, &Now::default(), &said("Nothing is playing on Spotify to set shuffle for"), &View { modes: None, queue: Vec::new(), ..base.clone() });
        shot("p17-devices-none-listed", &on_device(0, 0), &library, &playing, &pad, &View { devices: Vec::new(), ..base.clone() });
        STOP.store(true, Ordering::SeqCst);
        return;
    }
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
                Asked::Nothing | Asked::Chip(_) | Asked::Device(_) => {}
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
