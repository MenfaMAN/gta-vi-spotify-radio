//! Pictures of the Spotify app on the game's phone as the game would draw it, made without the game: the
//! pages painted by the plugin's own code, laid over a screenshot with the phone up.
//!
//!   phoneshot <login file | demo | lite | card> <covers folder> <backdrop.png> <out folder> <car | foot | down | "x y w h turn">
//!
//! `demo` is the made-up library of `demo = yes`; `lite` the pages of someone who has set nothing up (the
//! Spotify app on the PC is the sound, no library); `card` only the card that shows where the page lies.
//! Each picture is cut to the phone; those named `-whole` are saved as the whole screen too.
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use spotify_radio::browse::Asked;
use spotify_radio::covers::Covers;
use spotify_radio::glass::{self, Did, Glass, Nav, Place, Press, Quad};
use spotify_radio::library::Library;
use spotify_radio::paint::Canvas;
use spotify_radio::prefs::Prefs;
use spotify_radio::screen::{Look, Sprite};
use spotify_radio::soloist::{App, Now};

static STOP: AtomicBool = AtomicBool::new(false);
const WIDTH: u32 = 1920;
const HEIGHT: u32 = 1080;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() != 6 {
        eprintln!("usage: phoneshot <login file | demo | lite> <covers folder> <backdrop.png> <out folder> <car | foot | \"x y w h turn\">");
        std::process::exit(1);
    }
    let (demo, lite) = (args[1] == "demo" || args[1] == "card", args[1] == "lite");
    // The glass: one of the two set places, five numbers of such a place, or its four corners as the
    // plugin's log gives them (top left, top right, bottom right, bottom left: eight numbers).
    let numbers: Vec<f32> = args[5].split([' ', ',']).filter(|part| !part.is_empty()).filter_map(|part| part.parse().ok()).collect();
    let shape = WIDTH as f32 / HEIGHT as f32;
    let (place, quad) = match (args[5].as_str(), &numbers[..]) {
        ("car", _) => (Place::CAR, Quad::of(Place::CAR, shape)),
        ("foot", _) => (Place::FOOT, Quad::of(Place::FOOT, shape)),
        (_, &[a, b, c, d, e, f, g, h]) => {
            let quad = Quad::from_corners([[a, b], [c, d], [e, f], [g, h]], shape).expect("a glass: four corners, top left first, clockwise");
            (Place { x: (a + c + e + g) / 4.0, y: (b + d + f + h) / 4.0, w: (c - a + e - g) / 2.0, h: (h - b + f - d) / 2.0, turn: 0.0 }, quad)
        }
        (numbers, _) => {
            let place = Place::read(numbers).expect("a place: car, foot, five numbers, or the eight of four corners");
            (place, Quad::of(place, shape))
        }
    };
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
    let backdrop = image::open(&args[3]).expect("the backdrop").resize_exact(WIDTH, HEIGHT, image::imageops::FilterType::Triangle).to_rgba8();
    let under = Canvas { width: WIDTH, height: HEIGHT, pixels: backdrop.into_raw() };
    let out = Path::new(&args[4]);
    std::fs::create_dir_all(out).expect("the out folder");
    let mut glass = Glass::new(covers.clone()).expect("a font");
    let look = Look::of(&Prefs::first(true, 3.0));

    // Until everything asked for has come, a page is painted again and again; then it is saved.
    let settle = |glass: &mut Glass, paint: &dyn Fn(&mut Glass) -> Vec<Sprite>| {
        let started = Instant::now();
        let mut seen = (u32::MAX, u32::MAX);
        let mut quiet_since = Instant::now();
        loop {
            paint(glass);
            let state = (library.version(), covers.version());
            if state != seen || !covers.idle() {
                (seen, quiet_since) = (state, Instant::now());
            }
            if quiet_since.elapsed() > Duration::from_millis(1500) || started.elapsed() > Duration::from_secs(40) {
                std::thread::sleep(Duration::from_millis(300));
                return paint(glass);
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    };
    let save = |name: &str, glass: &Glass, sprites: &[Sprite]| {
        let frame = glass::preview(&under, &glass.layers, sprites, &quad);
        let whole = image::RgbaImage::from_raw(frame.width, frame.height, frame.pixels).expect("a frame");
        // Cut to the phone, with room around it for the hand and for a turn.
        let (cx, cy, half_w, half_h) = (place.x * WIDTH as f32, place.y * HEIGHT as f32, place.w * WIDTH as f32 / 2.0 + 150.0, place.h * HEIGHT as f32 / 2.0 + 90.0);
        let (left, top) = ((cx - half_w).max(0.0) as u32, (cy - half_h).max(0.0) as u32);
        let cut = image::imageops::crop_imm(&whole, left, top, ((half_w * 2.0) as u32).min(WIDTH - left), ((half_h * 2.0) as u32).min(HEIGHT - top)).to_image();
        cut.save(out.join(format!("{name}.png"))).expect("saving");
        if name.ends_with("whole") {
            whole.save(out.join(format!("{name}-screen.png"))).expect("saving");
        }
        println!("{name}.png  ({} sprites)", sprites.len());
    };
    let go = |nav: &mut Nav, presses: &[Press]| {
        let mut asked = Vec::new();
        for press in presses {
            if let Did::Asked(Asked::Play { uri, .. }) = nav.press(*press, &library) {
                asked.push(uri);
            }
        }
        asked
    };
    use Press::{Down, Left, Right, Take, Up};

    let label = format!("{} {}", args[5].split(' ').next().unwrap_or_default(), place.written());
    let sprites = glass.card(&label);
    save("00-card-whole", &glass, &sprites);
    if args[1] == "card" {
        return;
    }

    if lite {
        let nav = Nav::default();
        let playing = Now { album: "Currents".into(), app: App::Open, ..spotify_radio::demo::first() };
        let sprites = settle(&mut glass, &|glass| glass.page(&nav, &library, &playing, look, true, ""));
        save("01-lite-playing-whole", &glass, &sprites);
        let nothing = |app: App| Now { app, paused: true, ..Now::default() };
        let sprites = settle(&mut glass, &|glass| glass.page(&nav, &library, &nothing(App::Open), look, false, ""));
        save("02-lite-nothing-playing", &glass, &sprites);
        let sprites = settle(&mut glass, &|glass| glass.page(&nav, &library, &nothing(App::Closed), look, false, ""));
        save("03-lite-spotify-closed", &glass, &sprites);
        let mut home = Nav::default();
        go(&mut home, &[Up, Right, Down]);
        let sprites = settle(&mut glass, &|glass| glass.page(&home, &library, &playing, look, true, "Pick it in the Spotify app, or set up the Spotify player in Settings"));
        save("04-lite-no-library", &glass, &sprites);
        STOP.store(true, Ordering::SeqCst);
        return;
    }

    let mut playing = if demo {
        spotify_radio::demo::first()
    } else {
        // Nothing is asked of Spotify's player here: the first of what was played lately stands in.
        library.recent();
        std::thread::sleep(Duration::from_secs(4));
        let card = library.recent().rows.first().cloned().unwrap_or_default();
        Now { uri: "spotify:track:preview".into(), title: card.title, by: card.by, seconds: 72.0, length: 215.0, cover: card.image, ready: true, ..Now::default() }
    };
    let mut nav = Nav::default();
    let sprites = settle(&mut glass, &|glass| glass.page(&nav, &library, &playing, look, true, ""));
    save("01-playing-whole", &glass, &sprites);
    go(&mut nav, &[Right]);
    let paused = Now { paused: true, shuffle: true, ..playing.clone() };
    let sprites = settle(&mut glass, &|glass| glass.page(&nav, &library, &paused, look, false, ""));
    save("02-paused-on-next", &glass, &sprites);
    go(&mut nav, &[Up, Right]);
    let sprites = settle(&mut glass, &|glass| glass.page(&nav, &library, &playing, look, true, ""));
    save("03-home-on-the-tabs", &glass, &sprites);
    go(&mut nav, &[Down, Down, Down]);
    let started = Instant::now();
    let sprites = glass.page(&nav, &library, &playing, look, true, "");
    println!("a move within what is in view: {:.1} ms", started.elapsed().as_secs_f64() * 1000.0);
    save("04-home-on-a-row", &glass, &sprites);
    go(&mut nav, &[Down; 9]);
    let started = Instant::now();
    glass.page(&nav, &library, &playing, look, true, "");
    println!("a move that scrolls: {:.1} ms", started.elapsed().as_secs_f64() * 1000.0);
    let sprites = settle(&mut glass, &|glass| glass.page(&nav, &library, &playing, look, true, ""));
    save("05-home-further", &glass, &sprites);
    go(&mut nav, &[Right, Down, Down, Down]);
    let sprites = settle(&mut glass, &|glass| glass.page(&nav, &library, &playing, look, true, ""));
    save("06-playlists", &glass, &sprites);
    go(&mut nav, &[Take]);
    let sprites = settle(&mut glass, &|glass| glass.page(&nav, &library, &playing, look, true, ""));
    save("07-playlist-opened", &glass, &sprites);
    let asked = go(&mut nav, &[Down, Down, Down, Take]);
    if let Some(now) = asked.last().and_then(|uri| spotify_radio::demo::playing(uri)) {
        playing = now;
    }
    let sprites = settle(&mut glass, &|glass| glass.page(&nav, &library, &Now { seconds: 12.0, ..playing.clone() }, look, true, &format!("Playing {}", playing.title)));
    save("08-a-song-picked", &glass, &sprites);
    go(&mut nav, &[Down; 8]);
    let sprites = settle(&mut glass, &|glass| glass.page(&nav, &library, &Now { seconds: 40.0, shuffle: true, ..playing.clone() }, look, true, ""));
    save("09-further-in-it", &glass, &sprites);
    go(&mut nav, &[Press::Back, Right, Down, Take, Down, Down]);
    let sprites = settle(&mut glass, &|glass| glass.page(&nav, &library, &playing, look, true, ""));
    save("10-album-opened", &glass, &sprites);
    go(&mut nav, &[Press::Back, Right, Down]);
    let sprites = settle(&mut glass, &|glass| glass.page(&nav, &library, &playing, look, true, ""));
    save("11-podcasts", &glass, &sprites);
    go(&mut nav, &[Take, Down, Down]);
    let episode = Now { paused: true, episode: true, ..playing.clone() };
    let sprites = settle(&mut glass, &|glass| glass.page(&nav, &library, &episode, look, true, ""));
    save("12-episodes", &glass, &sprites);
    let mut nav = Nav::default();
    go(&mut nav, &[Left]);
    let sprites = settle(&mut glass, &|glass| glass.page(&nav, &library, &Now::default(), look, false, ""));
    save("13-nothing-playing", &glass, &sprites);
    STOP.store(true, Ordering::SeqCst);
}
