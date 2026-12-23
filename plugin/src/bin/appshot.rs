//! Pictures of the app on the game's phone, page by page, made without the game: the demo's library, the
//! phone's buttons pressed as a listener would, each page saved as it is painted (540 x 920), once more
//! at the size it has in the game (250 x 426), and all of them on one sheet.
//!
//!   appshot <covers folder> <out folder> [<backdrop.png> <car | foot>]
//!
//! With a backdrop (a picture of the game with the phone up) a few pages are also laid on its glass.
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use spotify_radio::app::{App, Around, LIBRARY, SEARCH};
use spotify_radio::browse::Asked;
use spotify_radio::covers::Covers;
use spotify_radio::glass::{self, Did, Glass, PAGE, Place, Press, Quad};
use spotify_radio::library::{Library, Source};
use spotify_radio::modes::{Modes, Repeat};
use spotify_radio::paint::{Canvas, Face, Fonts, WHITE};
use spotify_radio::prefs::Prefs;
use spotify_radio::remote::{Remote, View};
use spotify_radio::screen::{Look, Sprite};
use spotify_radio::search;
use spotify_radio::soloist::Now;

static STOP: AtomicBool = AtomicBool::new(false);
/// The page as large as the game shows it on a 1080p picture.
const SMALL: [u32; 2] = [250, 426];
const SHEET_COLUMNS: u32 = 7;

struct Shots<'a> {
    glass: Glass,
    library: &'a Library,
    covers: &'a Covers,
    look: Look,
    out: &'a Path,
    kept: Vec<(String, image::RgbaImage)>,
    under: Option<(Canvas, Place, Quad)>,
}

impl Shots<'_> {
    /// Paints until everything asked for has come, then saves the page.
    fn save(&mut self, name: &str, app: &App, player: &View, now: &Now, said: &str) {
        let (started, mut seen, mut quiet_since) = (Instant::now(), (u32::MAX, u32::MAX, u32::MAX), Instant::now());
        let sprites = loop {
            let sprites = self.glass.app_page(app, self.library, player, now, self.look, true, said);
            let state = (self.library.version(), self.covers.version(), app.search.version());
            if state != seen || !self.covers.idle() {
                (seen, quiet_since) = (state, Instant::now());
            }
            if quiet_since.elapsed() > Duration::from_millis(900) || started.elapsed() > Duration::from_secs(40) {
                break sprites;
            }
            std::thread::sleep(Duration::from_millis(40));
        };
        let page = self.flat(&sprites);
        page.save(self.out.join(format!("{name}.png"))).expect("saving");
        let small = image::imageops::resize(&page, SMALL[0], SMALL[1], image::imageops::FilterType::Lanczos3);
        small.save(self.out.join("small").join(format!("{name}.png"))).expect("saving");
        if let (Some((under, place, quad)), true) = (&self.under, name.ends_with("-whole")) {
            let frame = glass::preview(under, &self.glass.layers, &sprites, quad);
            let whole = image::RgbaImage::from_raw(frame.width, frame.height, frame.pixels).expect("a frame");
            let (cx, cy, half_w, half_h) = (place.x * whole.width() as f32, place.y * whole.height() as f32, place.w * whole.width() as f32 / 2.0 + 150.0, place.h * whole.height() as f32 / 2.0 + 90.0);
            let (left, top) = ((cx - half_w).max(0.0) as u32, (cy - half_h).max(0.0) as u32);
            image::imageops::crop_imm(&whole, left, top, ((half_w * 2.0) as u32).min(whole.width() - left), ((half_h * 2.0) as u32).min(whole.height() - top)).to_image().save(self.out.join("in-the-game").join(format!("{name}.png"))).expect("saving");
        }
        println!("{name}.png  ({} sprites)", sprites.len());
        self.kept.push((name.to_string(), page));
    }

    /// The page with its sprites laid on it, on black: what the glass shows.
    fn flat(&self, sprites: &[Sprite]) -> image::RgbaImage {
        let mut page = Canvas::new(PAGE[0], PAGE[1]);
        page.fill([0, 0, PAGE[0] as i32, PAGE[1] as i32], [0, 0, 0, 255]);
        for sprite in sprites {
            page.sprite(&self.glass.layers[sprite.layer].canvas, sprite.area, sprite.color, sprite.part);
        }
        image::RgbaImage::from_raw(page.width, page.height, page.pixels).expect("a page")
    }

    /// Every page on one sheet, half size, its name under it.
    fn sheet(&self, fonts: &Fonts) {
        let (cell_w, cell_h, pad) = (PAGE[0] / 2, PAGE[1] / 2, 16);
        let rows = (self.kept.len() as u32).div_ceil(SHEET_COLUMNS);
        let mut sheet = Canvas::new(pad + SHEET_COLUMNS * (cell_w + pad), pad + rows * (cell_h + 34 + pad));
        sheet.fill([0, 0, sheet.width as i32, sheet.height as i32], [34, 36, 44, 255]);
        for (number, (name, page)) in self.kept.iter().enumerate() {
            let (x, y) = (pad + number as u32 % SHEET_COLUMNS * (cell_w + pad), pad + number as u32 / SHEET_COLUMNS * (cell_h + 34 + pad));
            let half = image::imageops::resize(page, cell_w, cell_h, image::imageops::FilterType::Lanczos3);
            sheet.image(&half, x as i32, y as i32, 0.0);
            sheet.text_in(fonts, Face::Regular, 17.0, x as f32, (y + cell_h + 24) as f32, cell_w as f32, WHITE, name);
        }
        image::RgbaImage::from_raw(sheet.width, sheet.height, sheet.pixels).expect("a sheet").save(self.out.join("00-contact-sheet.png")).expect("saving");
        println!("00-contact-sheet.png  ({} pages)", self.kept.len());
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() != 3 && args.len() != 5 {
        eprintln!("usage: appshot <covers folder> <out folder> [<backdrop.png> <car | foot>]");
        std::process::exit(1);
    }
    let library = Arc::new(Library::with(&spotify_radio::demo::lists()));
    let covers = Arc::new(Covers::new(args[1].clone().into()));
    for _ in 0..4 {
        let covers = covers.clone();
        std::thread::spawn(move || covers.run(&STOP));
    }
    let out = Path::new(&args[2]);
    for folder in ["small", "in-the-game"] {
        std::fs::create_dir_all(out.join(folder)).expect("the out folder");
    }
    let under = (args.len() == 5).then(|| {
        let backdrop = image::open(&args[3]).expect("the backdrop").resize_exact(1920, 1080, image::imageops::FilterType::Triangle).to_rgba8();
        let place = if args[4] == "foot" { Place::FOOT } else { Place::CAR };
        (Canvas { width: 1920, height: 1080, pixels: backdrop.into_raw() }, place, Quad::of(place, 1920.0 / 1080.0))
    });
    // The demo's library is looked through at once.
    search::configure(0, true);
    let fonts = Fonts::load().expect("a font");
    // The listener's colour: the second of those the settings offer, unless APPSHOT_ACCENT names another.
    let accent = std::env::var("APPSHOT_ACCENT").ok().and_then(|number| number.parse::<usize>().ok()).unwrap_or(1).min(spotify_radio::prefs::ACCENTS.len() - 1);
    let mut shots = Shots { glass: Glass::new(covers.clone()).expect("a font"), library: &library, covers: &covers, look: Look { accent: spotify_radio::prefs::ACCENTS[accent].1, ..Look::of(&Prefs::first(true, 3.0)) }, out, kept: Vec::new(), under };

    let next: Vec<_> = spotify_radio::demo::lists().into_iter().filter(|(source, _)| matches!(source, Source::Tracks(_))).flat_map(|(_, rows)| rows).skip(1).take(8).collect();
    let player = Remote::demo(next, "GTA VI car radio").view();
    let player: &View = &player;
    let mut now = Now { album: "Currents".into(), ..spotify_radio::demo::first() };
    let nothing = Now { paused: true, ..Now::default() };
    let mut app = App::default();
    // Presses the buttons; what was started is what plays from then on.
    let go = |app: &mut App, now: &mut Now, player: &View, presses: &[Press]| {
        for press in presses {
            let around = Around { library: &library, player, playing: !now.uri.is_empty() };
            if let Did::Asked(Asked::Play { uri, .. }) = app.press(*press, &around)
                && let Some(started) = spotify_radio::demo::playing(&uri)
            {
                *now = started;
            }
        }
    };
    use Press::{Back, Down, Left, Right, Take, Up};

    // Home.
    shots.save("01-home-whole", &app, player, &now, "");
    go(&mut app, &mut now, player, &[Up, Right]);
    shots.save("01b-home-on-the-kinds", &app, player, &now, "");
    go(&mut app, &mut now, player, &[Right, Take]);
    shots.save("01c-home-podcasts", &app, player, &now, "");
    go(&mut app, &mut now, player, &[Left, Take, Down]);
    shots.save("01d-home-music", &app, player, &now, "");
    go(&mut app, &mut now, player, &[Up, Left, Take, Down]);
    go(&mut app, &mut now, player, &[Right, Down, Down]);
    let started = Instant::now();
    shots.glass.app_page(&app, &library, player, &now, shots.look, true, "");
    println!("a move of the highlight paints the page in {:.1} ms", started.elapsed().as_secs_f64() * 1000.0);
    shots.save("02-home-on-a-tile", &app, player, &now, "");
    go(&mut app, &mut now, player, &[Down, Down, Down, Right]);
    shots.save("03-home-shelf-sideways", &app, player, &now, "");
    go(&mut app, &mut now, player, &[Down, Down, Right, Right]);
    shots.save("04-home-last-shelf", &app, player, &now, "");
    go(&mut app, &mut now, player, &[Down]);
    shots.save("05-on-the-mini-player", &app, player, &now, "");
    go(&mut app, &mut now, player, &[Right]);
    shots.save("05b-on-its-devices-sign", &app, player, &now, "");
    go(&mut app, &mut now, player, &[Right]);
    shots.save("06-on-its-pause-button", &app, player, &Now { paused: true, ..now.clone() }, "");
    go(&mut app, &mut now, player, &[Down]);
    shots.save("07-on-the-footer", &app, player, &now, "");

    // Search.
    go(&mut app, &mut now, player, &[Right]);
    shots.save("08-search-from-the-footer", &app, player, &now, "");
    go(&mut app, &mut now, player, &[Take, Down, Right]);
    shots.save("09-search-browse-tiles", &app, player, &now, "");
    go(&mut app, &mut now, player, &[Up, Take]);
    shots.save("10-search-keyboard", &app, player, &now, "");
    // "the": up to t and take, right to h (one row down), e.
    go(&mut app, &mut now, player, &[Up, Take, Down, Right, Take, Up, Left, Left, Left, Take]);
    shots.save("11-search-typing-whole", &app, player, &now, "");
    // Down to the foot of the keyboard, right to Done.
    go(&mut app, &mut now, player, &[Down, Down, Down, Right, Take]);
    shots.save("12-search-results", &app, player, &now, "");
    go(&mut app, &mut now, player, &[Down, Down, Down, Down, Down, Down, Down]);
    shots.save("13-search-results-further", &app, player, &now, "");
    go(&mut app, &mut now, player, &[Up, Up, Up, Up, Up, Up]);
    go(&mut app, &mut now, player, &[Take]);
    shots.save("14-search-opened-or-played", &app, player, &now, "");
    go(&mut app, &mut now, player, &[Back]);
    app.search.text.clear();
    app.search_at = 0;
    go(&mut app, &mut now, player, &[Down]);
    shots.save("15-search-recent", &app, player, &now, "");
    app.search.text = "zzzz".into();
    go(&mut app, &mut now, player, &[Up]);
    shots.save("16-search-nothing-found", &app, player, &now, "");
    app.search.text.clear();

    // Your Library.
    let recent = app.recent.clone();
    let mut app = App::default();
    (app.section, app.recent) = (LIBRARY, recent);
    shots.save("17-library-whole", &app, player, &now, "");
    go(&mut app, &mut now, player, &[Up, Right, Take]);
    shots.save("18-library-albums-chip", &app, player, &now, "");
    go(&mut app, &mut now, player, &[Right, Take, Down]);
    shots.save("19-library-podcasts", &app, player, &now, "");
    go(&mut app, &mut now, player, &[Up, Take, Down]);
    go(&mut app, &mut now, player, &[Down; 9]);
    shots.save("20-library-further", &app, player, &now, "");
    go(&mut app, &mut now, player, &[Up; 9]);
    go(&mut app, &mut now, player, &[Take]);
    shots.save("21-liked-songs", &app, player, &now, "");
    go(&mut app, &mut now, player, &[Back, Down, Down, Take]);
    shots.save("22-playlist-opened", &app, player, &now, "");
    go(&mut app, &mut now, player, &[Right]);
    shots.save("23-playlist-on-shuffle", &app, player, &Now { shuffle: true, ..now.clone() }, "Shuffle on");
    go(&mut app, &mut now, player, &[Down, Down, Down, Take]);
    shots.save("24-a-song-picked", &app, player, &Now { seconds: 12.0, ..now.clone() }, "");
    let queued = app.on_song(&Around { library: &library, player, playing: true }).map(|song| song.title).unwrap_or_default();
    shots.save("25-a-song-queued", &app, player, &Now { seconds: 31.0, ..now.clone() }, &format!("Added to the queue: {queued}"));
    go(&mut app, &mut now, player, &[Down; 7]);
    shots.save("26-playlist-further", &app, player, &Now { seconds: 64.0, ..now.clone() }, "");
    go(&mut app, &mut now, player, &[Back, Up, Up, Up, Right, Take, Down, Take, Down, Down, Take]);
    shots.save("27-album-opened", &app, player, &Now { seconds: 5.0, ..now.clone() }, "");
    go(&mut app, &mut now, player, &[Back, Up, Right, Take, Down, Take, Down]);
    shots.save("28-podcast-episodes", &app, player, &now, "");

    // What plays.
    let around = Around { library: &library, player, playing: true };
    while app.focus(&around) != (spotify_radio::app::Focus::Mini { button: false }) {
        go(&mut app, &mut now, player, &[Down]);
    }
    go(&mut app, &mut now, player, &[Take]);
    shots.save("29-now-playing-whole", &app, player, &Now { seconds: 83.0, ..now.clone() }, "");
    go(&mut app, &mut now, player, &[Left, Left]);
    let modes = View { modes: Some(Modes { shuffle: true, repeat: Repeat::One, can_shuffle: true, can_repeat: true }), version: 2, ..player.clone() };
    shots.save("30-now-playing-shuffle-and-repeat-one", &app, &modes, &Now { seconds: 140.0, paused: true, shuffle: true, ..now.clone() }, "");
    go(&mut app, &mut now, player, &[Down]);
    shots.save("31-now-playing-on-the-device", &app, player, &Now { seconds: 150.0, ..now.clone() }, "");
    go(&mut app, &mut now, player, &[Take, Down]);
    shots.save("32-devices", &app, player, &now, "");
    go(&mut app, &mut now, player, &[Back, Down]);
    shots.save("33-now-playing-on-next-up", &app, player, &Now { seconds: 165.0, ..now.clone() }, "");
    go(&mut app, &mut now, player, &[Take, Down, Down]);
    shots.save("34-queue", &app, player, &now, "");
    go(&mut app, &mut now, player, &[Back]);
    let bare = View::default();
    shots.save("35-now-playing-nothing", &app, &bare, &nothing, "");

    // Nothing plays: no small bar, and the highlight goes from the page to the foot.
    let mut app = App::default();
    let mut silent = nothing.clone();
    shots.save("36-home-nothing-playing", &app, &bare, &silent, "");
    go(&mut app, &mut silent, &bare, &[Down; 12]);
    go(&mut app, &mut silent, &bare, &[Right, Right]);
    shots.save("37-footer-nothing-playing", &app, &bare, &silent, "");
    // A library that is not connected.
    let empty = Library::new(Path::new("no login"), |_| {});
    let mut app = App::default();
    let (kept, sheet_library) = (std::mem::take(&mut shots.kept), shots.library);
    shots.library = &empty;
    shots.save("38-home-not-connected", &app, &bare, &silent, "");
    let around = Around { library: &empty, player: &bare, playing: false };
    app.press(Right, &around);
    app.press(Right, &around);
    app.press(Up, &around);
    shots.save("39-library-not-connected", &app, &bare, &silent, "");
    let last = std::mem::replace(&mut shots.kept, kept);
    shots.kept.extend(last);
    shots.library = sheet_library;
    let _ = SEARCH;

    shots.sheet(&fonts);
    STOP.store(true, Ordering::SeqCst);
}
