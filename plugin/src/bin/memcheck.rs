//! What the plugin holds in memory, measured without the game: the panel's pages and the phone app's page
//! are walked as a listener walks them, and after each step the same line is printed that the plugin
//! writes to the game's log. No game takes the pictures here: handing one over is only noted, with the
//! size the game would be given.
//!
//!   memcheck <covers folder>                      the demo's library (`demo = yes`), with the cuts
//!   memcheck <covers folder> nocuts               the same as it was before the cuts
//!   memcheck <covers folder> [nocuts] <login file>   the listener's own library, read from Spotify
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use spotify_radio::browse::{Browser, HOME, Key, PLAYLISTS, SEARCH};
use spotify_radio::covers::Covers;
use spotify_radio::glass::{Glass, Nav, Press};
use spotify_radio::library::{Library, Source};
use spotify_radio::mem;
use spotify_radio::prefs::Prefs;
use spotify_radio::screen::{Hints, Layer, Look, Screen};
use spotify_radio::search::{self, Cell, State};
use spotify_radio::soloist::Now;

static STOP: AtomicBool = AtomicBool::new(false);
const PODCASTS: usize = 2;
const ALBUMS: usize = 3;

fn say(step: &str) {
    println!("{step}: {}", mem::line());
}

/// As the plugin notes what its canvases hold before it writes a line.
fn note(screen: &Screen, glass: &Glass) {
    mem::hold(mem::Holder::Panel, screen.held(), screen.layers.len());
    mem::hold(mem::Holder::Phone, glass.held(), glass.layers.len());
}

fn ms(since: Instant) -> f64 {
    since.elapsed().as_secs_f64() * 1000.0
}

/// As the plugin hands a page's pictures to the game: noted with their sizes.
fn give(layers: &[Layer]) {
    for layer in layers.iter().filter(|layer| layer.version != 0 && !layer.canvas.rested()) {
        mem::texture(layer.name, layer.canvas.width, layer.canvas.height);
    }
}

/// As the plugin gives the game small pictures in the place of a page's.
fn give_small(layers: &[Layer]) {
    for layer in layers {
        for name in mem::textures_of(layer.name) {
            mem::texture(&name, mem::SMALL, mem::SMALL);
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 2 {
        eprintln!("usage: memcheck <covers folder> [nocuts] [login file]");
        std::process::exit(1);
    }
    let cuts = !args.iter().any(|word| word == "nocuts");
    let login = args.iter().skip(2).find(|word| *word != "nocuts");
    mem::set_cuts(cuts);
    println!("{}, {}", if cuts { "with the cuts" } else { "as it was before the cuts (memory_cuts = no)" }, if login.is_some() { "the listener's own library" } else { "the demo's library" });
    say("nothing made yet");

    let library = Arc::new(match login {
        Some(file) => Library::new(Path::new(file), |_| {}),
        None => Library::with(&spotify_radio::demo::lists()),
    });
    let covers = Arc::new(Covers::new(args[1].clone().into()));
    for _ in 0..4 {
        let covers = covers.clone();
        std::thread::spawn(move || covers.run(&STOP));
    }
    {
        let library = library.clone();
        std::thread::spawn(move || library.run(&STOP));
    }
    search::configure(300, login.is_none());
    // As the plugin asks for the lists when it starts.
    for source in [Source::Playlists, Source::Shows, Source::Albums] {
        library.get(&source);
    }
    library.recent();

    let started = Instant::now();
    let mut screen = Screen::new(covers.clone()).expect("a font");
    println!("  the fonts read and the panel's screen made in {:.1} ms", ms(started));
    say("the panel's screen made");
    let started = Instant::now();
    let mut glass = Glass::new(covers.clone()).expect("a font");
    println!("  the phone's page made in {:.1} ms", ms(started));
    note(&screen, &glass);
    say("the phone's page made (phone = yes)");
    // The plugin's first frame: nothing is shown yet, so nothing is held for the screen.
    if cuts {
        screen.rest();
        glass.rest();
    }
    if login.is_some() {
        std::thread::sleep(Duration::from_secs(6));
    }
    note(&screen, &glass);
    say("(a) loaded, nothing shown yet");

    let prefs = Prefs::first(true, 3.0);
    let look = Look::of(&prefs);
    let pad = Hints::pad();
    let playing = match login {
        // Nothing is asked of Spotify's player: the first of what was played lately stands in.
        Some(_) => {
            let card = library.recent().rows.first().cloned().unwrap_or_default();
            Now { uri: "spotify:track:memcheck".into(), title: card.title, by: card.by, seconds: 72.0, length: 215.0, cover: card.image, ready: true, ..Now::default() }
        }
        None => spotify_radio::demo::first(),
    };
    // Until everything asked for has come, a page is painted again and again, as the game's frames do.
    let settle = |paint: &mut dyn FnMut()| {
        let started = Instant::now();
        let (mut seen, mut quiet_since) = ((u32::MAX, u32::MAX), Instant::now());
        loop {
            paint();
            let state = (library.version(), covers.version());
            if state != seen || !covers.idle() {
                (seen, quiet_since) = (state, Instant::now());
            }
            if quiet_since.elapsed() > Duration::from_millis(1200) || started.elapsed() > Duration::from_secs(40) {
                std::thread::sleep(Duration::from_millis(300));
                return paint();
            }
            std::thread::sleep(Duration::from_millis(33));
        }
    };
    let show = |screen: &mut Screen, browser: &Browser| {
        settle(&mut || {
            screen.panel(browser, &library, &playing, &pad, &[], look);
            give(&screen.layers);
        })
    };

    // The panel opens on Home.
    covers.user(spotify_radio::covers::PANEL);
    let mut browser = Browser::on(HOME, 9);
    browser.rest(&library);
    let started = Instant::now();
    screen.wake();
    screen.panel(&browser, &library, &playing, &pad, &[], look);
    println!("  the panel's first opening: pieces and page painted in {:.1} ms (covers still to come)", ms(started));
    give(&screen.layers);
    show(&mut screen, &browser);
    note(&screen, &glass);
    say("(c) the panel open on Home");

    // Playlists, one of them opened and walked down, Albums, Podcasts, the search with what it found.
    browser = Browser::on(PLAYLISTS, 9);
    browser.rest(&library);
    show(&mut screen, &browser);
    for _ in 0..3 {
        browser.press(Key::Next, &library);
    }
    show(&mut screen, &browser);
    browser.press(Key::Take, &library);
    show(&mut screen, &browser);
    for _ in 0..14 {
        browser.press(Key::Next, &library);
        screen.panel(&browser, &library, &playing, &pad, &[], look);
    }
    show(&mut screen, &browser);
    note(&screen, &glass);
    say("    Playlists and one opened");
    for tab in [ALBUMS, PODCASTS] {
        browser = Browser::on(tab, 9);
        browser.rest(&library);
        show(&mut screen, &browser);
        for _ in 0..12 {
            browser.press(Key::Next, &library);
        }
        show(&mut screen, &browser);
    }
    note(&screen, &glass);
    say("    Albums and Podcasts");
    browser = Browser::on(SEARCH, 9);
    browser.press(Key::Next, &library);
    for letter in "the".chars() {
        for _ in 0..search::CELLS {
            if search::cell(browser.search.cell) != Cell::Letter(letter) {
                browser.press(Key::Next, &library);
            }
        }
        browser.press(Key::Take, &library);
    }
    let asked = Instant::now();
    while browser.search.found(&library).1 == State::Looking && asked.elapsed() < Duration::from_secs(20) {
        std::thread::sleep(Duration::from_millis(50));
    }
    show(&mut screen, &browser);
    let found = browser.search.found(&library).0;
    println!("  the search for \"the\" found {:?} songs, albums, playlists, podcasts", found.kinds.each_ref().map(Vec::len));
    note(&screen, &glass);
    say("(d) after Playlists, one opened, Albums, Podcasts and a search");

    // Back on Home, as the listener leaves it; then the menu is let go.
    browser = Browser::on(HOME, 9);
    browser.rest(&library);
    show(&mut screen, &browser);
    note(&screen, &glass);
    say("    back on Home, the menu let go this moment");
    if cuts {
        screen.rest();
        give_small(&screen.layers);
    }
    note(&screen, &glass);
    say("(e) the panel put away for more than 8 s");
    let (held, kept) = covers.held();
    let started = Instant::now();
    screen.wake();
    screen.panel(&browser, &library, &playing, &pad, &[], look);
    let painted = ms(started);
    give(&screen.layers);
    println!("  the panel opened again: pieces and page painted in {painted:.1} ms; {} covers were kept for it ({held} bytes), {} are held after the painting and {} are still to come", kept, covers.held().1, if covers.idle() { "none" } else { "some" });
    if cuts {
        screen.rest();
        give_small(&screen.layers);
    }

    // The phone comes up and the app is opened: what plays, Home, the playlists, one of them opened.
    covers.user(spotify_radio::covers::PHONE);
    let mut nav = Nav::default();
    let started = Instant::now();
    glass.wake();
    glass.page(&nav, &library, &playing, look, true, "");
    println!("  the phone app's first opening: pieces and page painted in {:.1} ms (covers still to come)", ms(started));
    let show = |glass: &mut Glass, nav: &Nav| {
        settle(&mut || {
            glass.page(nav, &library, &playing, look, true, "");
            give(&glass.layers);
        })
    };
    show(&mut glass, &nav);
    note(&screen, &glass);
    say("(f) the phone app open on what plays");
    use Press::{Down, Right, Take, Up};
    for presses in [&[Up, Right][..], &[Down, Down, Down], &[Down; 9], &[Up; 12], &[Right, Down, Down, Down], &[Take], &[Down; 8]] {
        for press in presses {
            nav.press(*press, &library);
        }
        show(&mut glass, &nav);
    }
    note(&screen, &glass);
    say("    after its Home, its playlists and one opened");
    if cuts {
        glass.rest();
        give_small(&glass.layers);
    }
    note(&screen, &glass);
    say("(g) the phone put away for more than 8 s");
    let started = Instant::now();
    glass.wake();
    glass.page(&nav, &library, &playing, look, true, "");
    println!("  the phone app opened again: pieces and page painted in {:.1} ms", ms(started));

    // A title in another script: its letters are read from the fonts when they are first drawn.
    let fonts = spotify_radio::paint::Fonts::load().expect("a font");
    for (script, word) in [("Cyrillic", "\u{416}\u{438}\u{437}\u{43d}\u{44c}"), ("Greek", "\u{396}\u{3c9}\u{3ae}"), ("Polish and Turkish", "\u{142}\u{15f}"), ("Japanese (the fonts have none)", "\u{97f3}\u{697d}")] {
        let started = Instant::now();
        let width = fonts.width(spotify_radio::paint::Face::Bold, 20.0, word);
        println!("  a first word in {script}: {:.1} ms, {width:.0} pixels wide, fonts {:.2} MB", ms(started), mem::held(mem::Holder::Fonts).0 as f64 / 1_048_576.0);
    }
    println!("  the library holds {} rows", mem::held(mem::Holder::Library).1);
    println!("  this program (not the plugin's file): {}", mem::outside().written());
    STOP.store(true, Ordering::SeqCst);
}
