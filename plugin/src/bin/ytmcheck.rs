//! Tries the YouTube Music window as the station's sound without the game. `<folder>` stands for the plugin's
//! own: the window's profile folder is `<folder>\ytmusic`, the note of its volume lies beside that.
//!
//!   ytmcheck open <folder> [minimised]   opens the window, or brings it to the front, as a press in the panel
//!                                 does; `minimised`: opened out of the way
//!   ytmcheck close <folder>       asks the window to close, as its own close button does
//!   ytmcheck look <folder>        says which processes are the window's, which programs on the PC have a
//!                                 sound session and how loud, and who tells Windows' media controls what
//!                                 plays; nothing is touched
//!   ytmcheck now <folder>         what the station would show: title, artist, cover
//!   ytmcheck <seconds> <folder> <out.wav> [pause|next|close]
//!                                 listens as the game would: takes the window's sound for that long, writes
//!                                 what the game would be given to a WAV, says how loud the speakers are
//!                                 meanwhile, and in the middle pauses and carries on, or goes one on and
//!                                 one back; then gives the window its volume back. `close`: the window is asked to
//!                                 close in the middle, as with its own close button
//!   ytmcheck crash <folder>       the same for a few seconds, then ends at once as a game that crashes does:
//!                                 the guard has to pause the window and give its volume back
//!   ytmcheck watch <folder> <seconds>
//!                                 touches nothing: says when the window's sessions change (how loud they are
//!                                 set, whether they run, what they give), also those of its processes that
//!                                 live on without a window, and for how long it was heard on the speakers
//!   ytmcheck restore <folder>     only gives the window its volume back
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use spotify_radio::audio::{RATE, wav};
use spotify_radio::desktop::{self, Desktop, Program};
use spotify_radio::soloist::{App, Now};
use spotify_radio::{modes, tap, ytmusic};

const BLOCK: usize = 480 * 2;
/// Louder than this is sound that can be heard: -60 dB.
const HEARD: f64 = 0.001;

static STOP: AtomicBool = AtomicBool::new(false);

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let words: Vec<&str> = args.iter().skip(1).map(String::as_str).collect();
    let _ = wasapi::initialize_mta();
    match words[..] {
        ["open", folder] => match ytmusic::show(&profile(folder)) {
            Ok(how) => println!("the window is {how}"),
            Err(why) => println!("the window could not be opened: {why}"),
        },
        // For trying it beside someone at the PC: minimised, without taking the front.
        ["open", folder, "minimised"] => println!("{:?}", ytmusic::open(&profile(folder), 7)),
        ["close", folder] => println!("{} window(s) asked to close", ytmusic::close(&profile(folder))),
        ["look", folder] => look(&profile(folder)),
        ["now", folder] => {
            let (app, threads) = start(&note(folder));
            say_found(&app);
            end(threads);
        }
        ["crash", folder] => {
            let (app, _threads) = start(&note(folder));
            say_found(&app);
            app.want(true);
            let mut run = Run::default();
            while run.seconds() < 4.0 {
                run.ask(&app);
            }
            println!("the window's sessions: {}  (note there: {})", levels(folder), note(folder).is_file());
            println!("ending at once, with nothing given back");
            std::process::exit(3);
        }

        ["watch", folder, seconds] if seconds.parse::<f64>().is_ok() => watch(&profile(folder), seconds.parse().unwrap_or(10.0)),
        ["restore", folder] => {
            println!("before: {}", levels(folder));
            println!("{:?}", desktop::repair(&note(folder)));
            println!("after:  {}", levels(folder));
        }
        [seconds, folder, out, ref what @ ..] if seconds.parse::<f64>().is_ok_and(|seconds| (1.0..=120.0).contains(&seconds)) && what.len() < 2 => listen(folder, seconds.parse().unwrap_or(10.0), out, what.first().copied().unwrap_or_default()),
        _ => {
            eprintln!("usage: ytmcheck open|close|look|now|crash|restore <folder>\n       ytmcheck watch <folder> <seconds>\n       ytmcheck <seconds, 1 to 120> <folder> <out.wav> [pause|next|close]");
            std::process::exit(2);
        }
    }
}

fn profile(folder: &str) -> PathBuf {
    Path::new(folder).join(ytmusic::FOLDER)
}

fn note(folder: &str) -> PathBuf {
    Path::new(folder).join(ytmusic::NOTE)
}

fn told_levels(levels: &[tap::Level]) -> String {
    if levels.is_empty() { "none".to_string() } else { levels.iter().map(|level| format!("{:.4}{}", level.volume, if level.muted { " muted" } else { "" })).collect::<Vec<_>>().join(", ") }
}

fn levels(folder: &str) -> String {
    told_levels(&desktop::levels_of(&Program::of_note(&note(folder))))
}

/// Everything there is to tell the window by.
fn look(profile: &Path) {
    let processes = desktop::processes();
    let ours = match ytmusic::first_process(profile) {
        Some(first) => {
            let tree = ytmusic::tree(first, &processes);
            println!("the window's first process is {first}, {} processes in all: {tree:?}; a window on the screen: {}", tree.len(), ytmusic::has_window(first));
            tree
        }
        None => {
            println!("no browser keeps {}", profile.display());
            Vec::new()
        }
    };
    let pids = Mutex::new(Vec::new());
    tap::levels(&|pid| {
        pids.lock().unwrap().push(pid);
        false
    });
    let mut pids = pids.into_inner().unwrap();
    pids.sort_unstable();
    pids.dedup();
    println!("sound sessions:");
    for pid in pids {
        let (parent, name) = processes.iter().find(|(id, ..)| *id == pid).map_or((0, "?"), |(_, parent, name)| (*parent, name.as_str()));
        println!("  {pid:6} (started by {parent}) {name}: {}{}", told_levels(&tap::levels(&|other| other == pid)), if ours.contains(&pid) { "   <- the window's" } else { "" });
    }
    println!("media controls:");
    let sessions = modes::app_manager().and_then(|manager| manager.GetSessions().ok());
    for session in sessions.into_iter().flatten() {
        let id = session.SourceAppUserModelId().map(|id| id.to_string()).unwrap_or_default();
        // Only ours is read further: what the listener plays elsewhere is not our business.
        let ours = ytmusic::is_session(&id);
        println!("  {id}{}", if ours { "   <- the window's" } else { "" });
        if ours && let Ok(controls) = session.GetPlaybackInfo().and_then(|info| info.Controls()) {
            let can = |what: windows::core::Result<bool>| what.unwrap_or(false);
            println!("    lets be done: play {} pause {} next {} previous {} seek {} shuffle {} repeat {}", can(controls.IsPlayEnabled()), can(controls.IsPauseEnabled()), can(controls.IsNextEnabled()), can(controls.IsPreviousEnabled()), can(controls.IsPlaybackPositionEnabled()), can(controls.IsShuffleEnabled()), can(controls.IsRepeatEnabled()));
        }
    }
}

/// Looks at the window's sessions every few milliseconds, from outside the program that takes its sound. Its
/// processes are remembered: they may play on for a moment after its window, or its first process, has gone.
fn watch(profile: &Path, seconds: f64) {
    let (started, mut known, mut looked_at, mut last) = (Instant::now(), Vec::<u32>::new(), None::<Instant>, String::new());
    let (mut before, mut aloud_ms, mut ran_ms) = (Instant::now(), 0.0, 0.0);
    while started.elapsed().as_secs_f64() < seconds {
        if looked_at.is_none_or(|at| at.elapsed() >= Duration::from_millis(200)) {
            looked_at = Some(Instant::now());
            let first = ytmusic::first_process(profile);
            for pid in first.map(|first| ytmusic::tree(first, &desktop::processes())).unwrap_or_default() {
                if !known.contains(&pid) {
                    known.push(pid);
                }
            }
        }
        let ours = |pid: u32| known.contains(&pid);
        let (levels, sounding) = (tap::levels(&ours), tap::sounding(&ours));
        let past = before.elapsed().as_secs_f64() * 1000.0;
        before = Instant::now();
        let loud = levels.iter().any(|level| level.volume > tap::DOWN && !level.muted);
        ran_ms += if sounding.running && sounding.peak > 0.0 { past } else { 0.0 };
        aloud_ms += if sounding.running && sounding.peak > 0.0 && loud { past } else { 0.0 };
        let line = format!("window {}, sessions {}, {}{}", if ytmusic::first_process(profile).is_some_and(ytmusic::has_window) { "there" } else { "gone " }, told_levels(&levels), if sounding.running { "running" } else { "not running" }, if sounding.peak > 0.0 { ", gives sound" } else { "" });
        if line != last {
            println!("{:7.2} s  {line}  (peak {:.6})", started.elapsed().as_secs_f64(), sounding.peak);
            last = line;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    println!("the window gave sound for {ran_ms:.0} ms, and was heard on the speakers for {aloud_ms:.0} ms of them");
}

fn told(now: &Now) -> String {
    match now.app {
        App::WindowClosed => "the YouTube Music window is not open".to_string(),
        _ if now.uri.is_empty() => "the window is open and has nothing to play".to_string(),
        _ => format!("{} - {} ({})  {:.1} / {:.0} s  {}", now.by, now.title, now.album, now.seconds, now.length, if now.paused { "paused" } else { "playing" }),
    }
}

type Threads = Vec<std::thread::JoinHandle<()>>;

/// Starts the two threads of the window's side, as the plugin does.
fn start(note: &Path) -> (Arc<Desktop>, Threads) {
    let app = Arc::new(Desktop::new(note.to_path_buf(), 100, |line| println!("  {line}")));
    // The plugin's own file lies beside this program when both were built: it is the guard.
    let library = std::env::current_exe().map(|exe| exe.with_file_name("spotify_radio.dll")).unwrap_or_default();
    if library.is_file() {
        app.guarded_by(library);
    }
    let (running, capturing) = (app.clone(), app.clone());
    (app, vec![std::thread::spawn(move || running.run(&STOP)), std::thread::spawn(move || capturing.capture(&STOP))])
}

fn end(threads: Threads) {
    STOP.store(true, Ordering::SeqCst);
    threads.into_iter().for_each(|thread| drop(thread.join()));
}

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

fn say_found(app: &Desktop) {
    let found = wait(app, Duration::from_secs(4), |now| !now.uri.is_empty());
    wait(app, Duration::from_secs(3), |now| now.uri.is_empty() || !now.cover.is_empty());
    println!("found: {}", told(&found));
    say_cover(app);
}

fn say_cover(app: &Desktop) {
    match app.take_cover() {
        Some((name, picture)) => {
            let size = image::load_from_memory(&picture).map(|image| format!("{} x {}", image.width(), image.height())).unwrap_or_else(|_| "not a picture we read".to_string());
            println!("its cover: {name}, {} bytes, {size}", picture.len());
        }
        None => println!("its cover: none"),
    }
}

/// The game asking for sound in step with real time.
struct Run {
    started: Instant,
    pcm: Vec<i16>,
}

impl Default for Run {
    fn default() -> Run {
        Run { started: Instant::now(), pcm: Vec::new() }
    }
}

impl Run {
    fn seconds(&self) -> f64 {
        self.started.elapsed().as_secs_f64()
    }

    fn ask(&mut self, app: &Desktop) {
        let due = (self.seconds() * RATE as f64) as usize * 2;
        let mut block = [0i16; BLOCK];
        while self.pcm.len() + BLOCK <= due {
            app.fill(&mut block, true);
            self.pcm.extend_from_slice(&block);
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn listen(folder: &str, seconds: f64, out: &str, what: &str) {
    let (app, mut threads) = start(&note(folder));
    say_found(&app);
    println!("the window's sessions before: {}", levels(folder));
    let speakers = Arc::new(Mutex::new(Vec::<f32>::new()));
    threads.push(std::thread::spawn({
        let speakers = speakers.clone();
        move || {
            if let Err(error) = hear_speakers(&speakers) {
                println!("  the speakers could not be listened to: {error}");
            }
        }
    }));
    app.want(true);
    // What is done when, the last first.
    let mut steps = match what {
        "pause" => vec![(seconds * 0.4 + 3.0, "carry on"), (seconds * 0.4, "pause")],
        "close" => vec![(seconds * 0.5, "close")],
        "next" => vec![(seconds * 0.7, "one back"), (seconds * 0.35, "one on")],
        _ => Vec::new(),
    };
    let (mut run, mut said, mut heard_from, mut title) = (Run::default(), 0u64, 0usize, app.now().title);
    while run.seconds() < seconds {
        run.ask(&app);
        if steps.last().is_some_and(|(due, _)| run.seconds() >= *due) {
            let (_, step) = steps.pop().unwrap_or_default();
            println!("{:5.1} s  {step}", run.seconds());
            match step {
                "one on" | "one back" => app.skip(step == "one on"),
                "close" => println!("         {} window(s) asked to close", ytmusic::close(&profile(folder))),
                _ => println!("         paused now = {}", app.toggle_pause()),
            }
        }
        let now = app.now();
        if now.title != title && !now.cover.is_empty() {
            println!("{:5.1} s  now: {}", run.seconds(), told(&now));
            say_cover(&app);
            title = now.title.clone();
        }
        if run.started.elapsed().as_secs() > said {
            said = run.started.elapsed().as_secs();
            let on_speakers = {
                let speakers = speakers.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
                let level = level_f32(&speakers[heard_from.min(speakers.len())..]);
                heard_from = speakers.len();
                level
            };
            let radio = level(&run.pcm[run.pcm.len().saturating_sub(RATE as usize * 2)..]);
            println!("{said:3} s  {}  |  radio rms {:.4} peak {:.4}  |  speakers rms {:.6} peak {:.6}  |  sessions {}", told(&now), radio.0, radio.1, on_speakers.0, on_speakers.1, levels(folder));
        }
    }
    println!("the game stops asking");
    let since = Instant::now();
    while app.holding() && since.elapsed() < Duration::from_secs(9) {
        std::thread::sleep(Duration::from_millis(50));
    }
    println!("let go after {:.1} s: {}; its sessions: {}", since.elapsed().as_secs_f64(), told(&app.now()), levels(folder));
    app.want(false);
    let flow = app.take_flow();
    end(threads);
    drop(app);
    println!("the window's sessions after: {}  (note still there: {})", levels(folder), note(folder).is_file());
    let (rms, peak) = level(&run.pcm);
    let silent = run.pcm.iter().filter(|sample| **sample == 0).count() as f64 / run.pcm.len().max(1) as f64;
    let speakers = speakers.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let loud_ms = speakers.chunks_exact(2).filter(|frame| f64::from(frame[0].abs().max(frame[1].abs())) > HEARD).count() as f64 * 1000.0 / RATE as f64;
    println!("the radio's sound: rms {rms:.4}, peak {peak:.4}, {:.0}% of it silence; asked {} times, ran dry {} times, {} ms thrown away", silent * 100.0, flow.asked, flow.dry, flow.thrown / 2 * 1000 / RATE as usize);
    println!("the speakers over the same time (every program together): rms {:.6}, peak {:.6}, above -60 dB for {loud_ms:.1} ms", level_f32(&speakers).0, level_f32(&speakers).1);
    match std::fs::write(out, wav(&run.pcm)) {
        Ok(()) => println!("{:.1} s written to {out}", run.pcm.len() as f64 / 2.0 / RATE as f64),
        Err(error) => println!("{out} could not be written: {error}"),
    }
}

/// The rms and the peak of `samples`, 0 to 1.
fn level(samples: &[i16]) -> (f64, f64) {
    level_of(samples.iter().map(|sample| f64::from(*sample) / 32768.0))
}

fn level_f32(samples: &[f32]) -> (f64, f64) {
    level_of(samples.iter().map(|sample| f64::from(*sample)))
}

fn level_of(samples: impl Iterator<Item = f64>) -> (f64, f64) {
    let (mut sum, mut peak, mut count) = (0.0, 0.0f64, 0usize);
    for sample in samples {
        (sum, peak, count) = (sum + sample * sample, peak.max(sample.abs()), count + 1);
    }
    ((sum / count.max(1) as f64).sqrt(), peak)
}

/// Listens to what the default output is given by all programs together, until the run is over.
fn hear_speakers(heard: &Mutex<Vec<f32>>) -> Result<(), Box<dyn std::error::Error>> {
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
