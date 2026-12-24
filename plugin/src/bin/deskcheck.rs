//! Tries the Spotify app as the station's sound without the game: listens as the game would, writes what
//! the game would be given to a WAV, and shows that the speakers stay silent meanwhile.
//!
//!   deskcheck <seconds> <out.wav>   says what plays, takes the app's sound for that long, pauses and
//!                                   carries on once in the middle, gives the app's volume back and
//!                                   leaves it playing or paused as it was found
//!   deskcheck <seconds> <out.wav> skip   the same, but in the middle one song on, then back again and
//!                                   to where it was in the song, instead of the pause
//!   deskcheck restore               only gives the app's volume back, where a run that ended badly
//!                                   left it turned down
//!   deskcheck now                   only says what the app plays; nothing of it is touched
//!   deskcheck crash                 takes the app's sound for a few seconds and then ends at once,
//!                                   without giving anything back, as a game that crashes does: the
//!                                   guard has to pause the app and give its volume back
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use spotify_radio::audio::{RATE, wav};
use spotify_radio::desktop::{self, Desktop, Repair};
use spotify_radio::soloist::{App, Now};
use windows::Win32::System::Console::SetConsoleCtrlHandler;

const BLOCK: usize = 480 * 2;
/// The note of the app's volume, beside this program.
const NOTE: &str = "deskcheck-spotify-volume.txt";

static STOP: AtomicBool = AtomicBool::new(false);
/// Ctrl+C was pressed: the run ends early, by its usual way out.
static ENOUGH: AtomicBool = AtomicBool::new(false);

unsafe extern "system" fn on_ctrl_c(_: u32) -> windows::core::BOOL {
    ENOUGH.store(true, Ordering::SeqCst);
    true.into()
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let note = std::env::current_exe().ok().and_then(|exe| exe.parent().map(PathBuf::from)).unwrap_or_default().join(NOTE);
    match args.get(1).map(String::as_str) {
        Some("restore") if args.len() == 2 => restore(&note),
        Some("now") if args.len() == 2 => say_now(&note),
        // Only reads how the app's sessions are set: safe beside a game that holds the app turned down
        // (every other way starts a watch of its own, which gives a turned-down app its volume back).
        Some("levels") if args.len() == 2 => {
            unsafe {
                let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
            }
            println!("the app's sessions: {}", levels());
        }
        Some("crash") if args.len() == 2 => crash(&note),
        // Has Windows' shell start a program, as the guard is started where the game's job lets none out.
        Some("shell") if args.len() == 4 => match desktop::through_the_shell(&args[2], &args[3], 0) {
            Ok(()) => println!("Windows' shell was asked to start it; this program runs {}", desktop::job().told()),
            Err(error) => {
                eprintln!("Windows' shell did not start it: {error}");
                std::process::exit(1);
            }
        },
        Some(seconds) if (args.len() == 3 || args.get(3).is_some_and(|word| word == "skip")) && seconds.parse::<f64>().is_ok_and(|seconds| (1.0..=120.0).contains(&seconds)) => listen(&note, seconds.parse().unwrap_or(10.0), &args[2], args.len() == 4),
        _ => {
            eprintln!("usage: deskcheck <seconds, 1 to 120> <out.wav> [skip]\n       deskcheck restore\n       deskcheck now
       deskcheck levels");
            std::process::exit(2);
        }
    }
}

fn restore(note: &std::path::Path) {
    let _ = wasapi::initialize_mta();
    println!("the app's sessions before: {}", levels());
    println!(
        "{}",
        match desktop::repair(note) {
            Repair::Fine => "nothing was left turned down".to_string(),
            Repair::Done(sessions, level) => format!("{sessions} session(s) set back to {:.0}%{}", level.volume * 100.0, if level.muted { ", muted" } else { "" }),
            Repair::Later => "a volume is owed, but the Spotify app is closed or has no sound session yet: the note is kept".to_string(),
            Repair::Plays => "it still plays: it stays turned down".to_string(),
        }
    );
    println!("the app's sessions after:  {}", levels());
}

fn levels() -> String {
    let levels = desktop::levels();
    if levels.is_empty() { "none".to_string() } else { levels.iter().map(|level| format!("{:.4}{}", level.volume, if level.muted { " muted" } else { "" })).collect::<Vec<_>>().join(", ") }
}

fn told(now: &Now) -> String {
    match now.app {
        App::Closed | App::WindowClosed => "the Spotify app is not running".to_string(),
        _ if now.uri.is_empty() => "the Spotify app runs and has nothing to play".to_string(),
        _ => format!("{} - {} ({})  {:.1} / {:.0} s  {}{}", now.by, now.title, now.album, now.seconds, now.length, if now.paused { "paused" } else { "playing" }, if now.shuffle { ", shuffle on" } else { "" }),
    }
}

/// Starts the two threads of the app's side, as the plugin does.
fn start(note: &std::path::Path) -> (Arc<Desktop>, Vec<std::thread::JoinHandle<()>>) {
    let app = Arc::new(Desktop::new(note.to_path_buf(), 100, |line| println!("  {line}")));
    // The plugin's own file lies beside this program when both were built: it is the guard.
    let library = note.with_file_name("spotify_radio.dll");
    if library.is_file() {
        app.guarded_by(library);
    }
    let (running, capturing) = (app.clone(), app.clone());
    (app, vec![std::thread::spawn(move || running.run(&STOP)), std::thread::spawn(move || capturing.capture(&STOP))])
}

/// Waits until `met` says yes of what plays, `most` at the longest. Gives what plays then.
fn wait(app: &Desktop, most: Duration, met: impl Fn(&Now) -> bool) -> Now {
    let since = Instant::now();
    loop {
        let now = app.now();
        if met(&now) || since.elapsed() >= most {
            return now;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Says what the app plays, its cover and how its sessions are set. Gives what plays.
fn say_found(app: &Desktop) -> Now {
    let found = wait(app, Duration::from_secs(4), |now| !now.uri.is_empty());
    // The cover comes a moment after the song.
    wait(app, Duration::from_secs(3), |now| now.uri.is_empty() || !now.cover.is_empty());
    println!("found: {}", told(&found));
    println!("the app's sessions before: {}", levels());
    if found.app == App::Closed {
        println!("Open Spotify on this PC and run this again.");
    }
    match app.take_cover() {
        Some((name, picture)) => {
            let size = image::load_from_memory(&picture).map(|image| format!("{} x {}", image.width(), image.height())).unwrap_or_else(|_| "not a picture we read".to_string());
            println!("its cover: {name}, {} bytes, {size}", picture.len());
        }
        None => println!("its cover: none"),
    }
    found
}

fn crash(note: &std::path::Path) {
    let (app, _threads) = start(note);
    say_found(&app);
    app.want(true);
    let started = Instant::now();
    let mut block = [0i16; BLOCK];
    let mut given = 0usize;
    while started.elapsed() < Duration::from_secs(4) {
        let due = (started.elapsed().as_secs_f64() * RATE as f64) as usize * 2;
        while given + BLOCK <= due {
            app.fill(&mut block, true);
            given += BLOCK;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    println!("now: {}", told(&app.now()));
    println!("the app's sessions: {}  (note there: {})", levels(), note.is_file());
    println!("ending at once, with nothing given back");
    std::process::exit(3);
}

fn say_now(note: &std::path::Path) {
    let (app, threads) = start(note);
    say_found(&app);
    STOP.store(true, Ordering::SeqCst);
    threads.into_iter().for_each(|thread| drop(thread.join()));
}

fn listen(note: &std::path::Path, seconds: f64, out: &str, skip: bool) {
    unsafe {
        let _ = SetConsoleCtrlHandler(Some(on_ctrl_c), true);
    }
    let (app, mut threads) = start(note);
    let found = say_found(&app);
    let speakers = Arc::new(std::sync::Mutex::new(Vec::<f32>::new()));
    threads.push(std::thread::spawn({
        let speakers = speakers.clone();
        move || {
            if let Err(error) = hear_speakers(&speakers) {
                println!("  the speakers could not be listened to: {error}");
            }
        }
    }));

    // From here the station takes its sound from the app, and the game asks in step with real time.
    app.want(true);
    let started = Instant::now();
    let mut pcm: Vec<i16> = Vec::new();
    let mut block = [0i16; BLOCK];
    let (pause_at, carry_on_at) = (seconds * 0.4, seconds * 0.4 + 2.5);
    let (mut said, mut paused, mut carried_on, mut heard_from) = (0u64, false, false, 0usize);
    // With `skip`: one song on at three tenths, back at half (early in that song, so that the app goes
    // back and does not start it over), and at seven tenths to where the first one was.
    let mut skips = if skip { vec![(seconds * 0.7, 0), (seconds * 0.5, -1), (seconds * 0.3, 1)] } else { Vec::new() };
    while started.elapsed().as_secs_f64() < seconds && !ENOUGH.load(Ordering::SeqCst) {
        let due = (started.elapsed().as_secs_f64() * RATE as f64) as usize * 2;
        while pcm.len() + BLOCK <= due {
            app.fill(&mut block, true);
            pcm.extend_from_slice(&block);
        }
        let at = started.elapsed().as_secs_f64();
        if skips.last().is_some_and(|(due, _)| at >= *due) {
            match skips.pop() {
                Some((_, 0)) => println!("back to where it was: {}", app.seek_by(found.seconds + at - app.now().seconds)),
                Some((_, way)) => {
                    println!("{}", if way > 0 { "one song on" } else { "one song back" });
                    app.skip(way > 0);
                }
                None => {}
            }
        }
        if !skip && !paused && at >= pause_at && seconds >= 8.0 {
            paused = true;
            println!("pausing: paused now = {}", app.toggle_pause());
        }
        if paused && !carried_on && at >= carry_on_at {
            carried_on = true;
            println!("carrying on: paused now = {}", app.toggle_pause());
        }
        if started.elapsed().as_secs() > said {
            said = started.elapsed().as_secs();
            let on_speakers = {
                let speakers = speakers.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
                let level = level_f32(&speakers[heard_from.min(speakers.len())..]);
                heard_from = speakers.len();
                level
            };
            let radio = level(&pcm[pcm.len().saturating_sub(RATE as usize * 2)..]);
            println!("{said:3} s  {}  |  radio rms {:.4} peak {:.4}  |  speakers rms {:.6} peak {:.6}  |  app's sessions {}", told(&app.now()), radio.0, radio.1, on_speakers.0, on_speakers.1, levels());
        }
        std::thread::sleep(Duration::from_millis(5));
    }

    // Nobody listens any more: the app is paused and gets its volume back, as when the car is left.
    println!("the game stops asking");
    let since = Instant::now();
    while app.holding() && since.elapsed() < Duration::from_secs(9) {
        std::thread::sleep(Duration::from_millis(50));
    }
    println!("let go after {:.1} s; the app's sessions: {}", since.elapsed().as_secs_f64(), levels());
    app.want(false);
    let left = wait(&app, Duration::from_secs(2), |now| now.paused);
    if !found.paused && left.paused {
        // It played when this began: it plays again, on the speakers as before.
        app.toggle_pause();
        wait(&app, Duration::from_secs(3), |now| !now.paused);
        std::thread::sleep(Duration::from_millis(300));
    }
    let flow = app.take_flow();
    let last = app.now();
    STOP.store(true, Ordering::SeqCst);
    threads.into_iter().for_each(|thread| drop(thread.join()));
    drop(app);
    println!("left:  {}", told(&last));
    println!("the app's sessions after:  {}  (note still there: {})", levels(), note.is_file());

    let (rms, peak) = level(&pcm);
    let silent = pcm.iter().filter(|sample| **sample == 0).count() as f64 / pcm.len().max(1) as f64;
    let (heard, loud_ms) = {
        let speakers = speakers.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        (level_f32(&speakers), speakers.chunks_exact(2).filter(|frame| frame[0].abs().max(frame[1].abs()) > 0.001).count() as f64 * 1000.0 / RATE as f64)
    };
    println!("the radio's sound: rms {rms:.4}, peak {peak:.4}, {:.0}% of it silence; asked {} times, ran dry {} times, {} ms thrown away", silent * 100.0, flow.asked, flow.dry, flow.thrown / 2 * 1000 / RATE as usize);
    println!("the speakers' sound over the same time (every program together, before the master volume): rms {:.6}, peak {:.6}, above -60 dB for {loud_ms:.1} ms", heard.0, heard.1);
    match std::fs::write(out, wav(&pcm)) {
        Ok(()) => println!("{:.1} s written to {out}", pcm.len() as f64 / 2.0 / RATE as f64),
        Err(error) => println!("{out} could not be written: {error}"),
    }
}

/// The rms and the peak of `samples`, 0 to 1.
fn level(samples: &[i16]) -> (f64, f64) {
    let rms = (samples.iter().map(|sample| f64::from(*sample).powi(2)).sum::<f64>() / samples.len().max(1) as f64).sqrt() / 32768.0;
    (rms, samples.iter().map(|sample| f64::from(*sample).abs()).fold(0.0, f64::max) / 32768.0)
}

fn level_f32(samples: &[f32]) -> (f64, f64) {
    let rms = (samples.iter().map(|sample| f64::from(*sample).powi(2)).sum::<f64>() / samples.len().max(1) as f64).sqrt();
    (rms, samples.iter().map(|sample| f64::from(*sample).abs()).fold(0.0, f64::max))
}

/// Listens to what the default output is given by all programs together, until the run is over.
fn hear_speakers(heard: &std::sync::Mutex<Vec<f32>>) -> Result<(), Box<dyn std::error::Error>> {
    wasapi::initialize_mta().ok()?;
    let device = wasapi::DeviceEnumerator::new()?.get_default_device(wasapi::Direction::Render)?;
    let mut client = device.get_iaudioclient()?;
    let format = wasapi::WaveFormat::new(32, 32, wasapi::SampleType::Float, RATE as usize, 2, None);
    client.initialize_client(&format, wasapi::Direction::Capture, wasapi::StreamMode::EventsShared { autoconvert: true, buffer_duration_hns: 0 }, None)?;
    let event = client.set_get_eventhandle()?;
    let capture = client.get_audiocaptureclient()?;
    let mut buffer = vec![0u8; RATE as usize * 8];
    client.start_stream()?;
    while !STOP.load(Ordering::SeqCst) {
        let _ = event.wait_for_event(50);
        while capture.get_next_packet_size()?.is_some_and(|frames| frames > 0) {
            let (frames, _) = capture.read_from_device(&mut buffer)?;
            if frames == 0 {
                break;
            }
            heard.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).extend(buffer[..frames as usize * 8].chunks_exact(4).map(|sample| f32::from_le_bytes([sample[0], sample[1], sample[2], sample[3]])));
        }
    }
    client.stop_stream()?;
    Ok(())
}
