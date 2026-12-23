//! Tries the player's side of Spotify without the game, by the same code the panel uses: how shuffle and
//! repeat stand, what comes next, the devices. Prints names and counts, never a token or a device's id.
//!
//!   playcheck state <login file> [the car's device name]   only reads
//!   playcheck flip <login file>     shuffle the other way and back, repeat once round, by the Web API,
//!                                   reading what Spotify says after each
//!   playcheck queue <login file>    adds the first liked song to the queue; refused while something plays
//!   playcheck move <login file>     moves what would play to another device and back; refused while
//!                                   something plays
//!   playcheck app                   reads shuffle and repeat of the Spotify app on this PC (Windows'
//!                                   media controls)
//!   playcheck app flip              the same, then each flipped and put back
//!   playcheck own <soloist folder> <login file> [queue]   starts the own player as the game does (its
//!                                   sound is taken, the speakers stay silent), lets it carry on what the
//!                                   account last played, and tries on it: shuffle and repeat by the Web
//!                                   API while it plays and while it is paused, the devices (to another
//!                                   and back, paused), and the player's own link alone; with `queue`
//!                                   also adds the first liked song to the queue. Everything is put back;
//!                                   refused while something plays, a game runs or another player runs
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use spotify_radio::library::Library;
use spotify_radio::modes::Modes;
use spotify_radio::remote::{Check, Remote, View, Way};
use spotify_radio::soloist::{Link, Now, Settings, Soloist};
use spotify_radio::webapi::Entry;

const CAR: &str = "GTA VI car radio";

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let done = match (args.get(1).map(String::as_str), args.len()) {
        (Some("app"), 2 | 3) => app(args.get(2).is_some_and(|word| word == "flip")),
        (Some("own"), 4 | 5) => own(Path::new(&args[2]), Path::new(&args[3]), args.get(4).is_some_and(|word| word == "queue")),
        (Some(what @ ("state" | "flip" | "queue" | "move")), 3 | 4) => with_login(what, Path::new(&args[2]), args.get(3).map_or(CAR, String::as_str)),
        _ => Err("usage: playcheck state|flip|queue|move <login file> | playcheck app [flip]".to_string()),
    };
    if let Err(error) = done {
        eprintln!("playcheck: {error}");
        std::process::exit(1);
    }
}

fn told(modes: Option<Modes>) -> String {
    modes.map_or("Spotify says nothing of them (nothing is active)".to_string(), |modes| format!("shuffle {}, {}; can be set: shuffle {}, repeat {}", if modes.shuffle { "on" } else { "off" }, modes.repeat.said(), modes.can_shuffle, modes.can_repeat))
}

fn say(view: &View) {
    println!("shuffle and repeat: {}", told(view.modes));
    println!("plays on another device than the car's: {}", view.elsewhere.as_deref().unwrap_or("no"));
    println!("next up: {} (heard from Spotify: {})", view.queue.len(), view.queue_known);
    for entry in view.queue.iter().take(6) {
        println!("   {}  -  {}  (cover: {})", entry.title, entry.by, !entry.image.is_empty());
    }
    println!("devices: {} (heard from Spotify: {})", view.devices.len(), view.devices_known);
    for device in &view.devices {
        println!("   {}  [{}]{}{}{}", device.name, device.kind, if device.active { "  plays" } else { "" }, if device.ours { "  the car's own" } else { "" }, if device.restricted { "  cannot be moved to" } else { "" });
    }
}

/// Flips shuffle and puts it back, steps repeat once round: what is told and what is read after each.
fn flip(check: &mut Check) -> Result<(), String> {
    let before = check.look().modes.ok_or("nothing to flip: Spotify says nothing of shuffle and repeat right now")?;
    println!("before: {}", told(Some(before)));
    let steps: [(&str, fn(&Remote) -> Option<String>); 5] = [("shuffle", Remote::flip_shuffle), ("shuffle back", Remote::flip_shuffle), ("repeat", Remote::step_repeat), ("repeat", Remote::step_repeat), ("repeat back", Remote::step_repeat)];
    for (what, step) in steps {
        let said = check.ask(step);
        println!("{what}: told \"{said}\"; read back: {}", told(check.look().modes));
    }
    let after = check.look().modes;
    println!("after: {}", told(after));
    if after.map(|modes| (modes.shuffle, modes.repeat)) == Some((before.shuffle, before.repeat)) { Ok(()) } else { Err("it is NOT as it was found".to_string()) }
}

fn with_login(what: &str, file: &Path, car: &str) -> Result<(), String> {
    let library = Arc::new(Library::new(file, |_| {}));
    let api = library.api().ok_or_else(|| format!("no login in {}", file.display()))?;
    println!("the login may read and command the player: {}", api.may_play());
    let player = api.player("GET", "/me/player?additional_types=episode", None)?;
    let playing = player["is_playing"].as_bool() == Some(true);
    println!("Spotify: active: {}; playing: {playing}; on: {} [{}]; what: {}", !player.is_null(), player["device"]["name"].as_str().unwrap_or("-"), player["device"]["type"].as_str().unwrap_or("-"), player["item"]["name"].as_str().unwrap_or("-"));
    let mut check = Check::new(library.clone(), None, Way::Api, car, |text| println!("  log: {text}"));
    let view = check.look();
    match what {
        "state" => say(&view),
        "flip" => flip(&mut check)?,
        "queue" => {
            if playing {
                return Err("something is playing for the account: not adding to its queue now".to_string());
            }
            queue_one(&mut check, &library)?;
        }
        _ => {
            if playing {
                return Err("something is playing for the account: not moving it now".to_string());
            }
            there_and_back(&mut check)?;
        }
    }
    Ok(())
}

/// Adds the first liked song to the queue and says whether Spotify lists it then.
fn queue_one(check: &mut Check, library: &Library) -> Result<(), String> {
    let api = library.api().ok_or("no login")?;
    let mut songs: Vec<Entry> = Vec::new();
    let liked = api.liked_songs().ok_or("no liked songs")?;
    // The first page is enough; the rest is not looked at.
    let _ = api.tracks(&liked, |mut page| {
        if songs.is_empty() {
            songs.append(&mut page);
        }
    });
    let song = songs.first().ok_or("no liked song to try with")?.clone();
    let before = check.look();
    println!("before: {} next up, the first: {}", before.queue.len(), before.queue.first().map_or("-", |entry| entry.title.as_str()));
    let said = check.ask(|remote| remote.add(&song));
    let after = check.look();
    println!("told \"{said}\"; after: {} next up, the first: {}; the song is among them: {}", after.queue.len(), after.queue.first().map_or("-", |entry| entry.title.as_str()), after.queue.iter().any(|entry| entry.uri == song.uri));
    Ok(())
}

/// Moves to another device and back to the one that had it.
fn there_and_back(check: &mut Check) -> Result<(), String> {
    let view = check.look();
    say(&view);
    let from = view.devices.iter().position(|device| device.active);
    let to = view.devices.iter().position(|device| !device.active && !device.restricted).ok_or("no other device to move to")?;
    let said = check.ask(|remote| remote.move_to(to));
    println!("moved to {}: told \"{said}\"", view.devices[to].name);
    let there = check.look();
    say(&there);
    let Some(from) = from else {
        println!("nothing was active before: there is nowhere to move back to");
        return Ok(());
    };
    let name = view.devices[from].name.clone();
    let back = there.devices.iter().position(|device| device.name == name).ok_or("the first device is gone")?;
    let said = check.ask(|remote| remote.move_to(back));
    println!("moved back to {name}: told \"{said}\"");
    say(&check.look());
    Ok(())
}

fn wait(soloist: &Soloist, most: Duration, met: impl Fn(&Now) -> bool) -> Result<Now, String> {
    let started = Instant::now();
    loop {
        let now = soloist.now();
        if met(&now) {
            return Ok(now);
        }
        if started.elapsed() > most {
            return Err(format!("waited {} s in vain; the player's link: {:?}; paused {}; something loaded: {}", most.as_secs(), soloist.link(), now.paused, !now.uri.is_empty()));
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

fn own(folder: &Path, file: &Path, queue_too: bool) -> Result<(), String> {
    // Never beside a game or another player of ours: two of them on one pairing fight.
    let running = std::process::Command::new("tasklist").output().map(|out| String::from_utf8_lossy(&out.stdout).to_lowercase()).map_err(|error| error.to_string())?;
    if running.contains("soloist.exe") || running.contains("vodka.exe") {
        return Err("a game or a Spotify player of ours runs: not now".to_string());
    }
    let library = Arc::new(Library::new(file, |_| {}));
    let api = library.api().ok_or_else(|| format!("no login in {}", file.display()))?;
    let before = api.player("GET", "/me/player?additional_types=episode", None)?;
    if before["is_playing"].as_bool() == Some(true) {
        return Err("something is playing for the account: not now".to_string());
    }
    println!("before: active {}; on {}; what: {}; shuffle {}; repeat {}", !before.is_null(), before["device"]["name"].as_str().unwrap_or("-"), before["item"]["name"].as_str().unwrap_or("-"), before["shuffle_state"], before["repeat_state"]);
    let settings = Settings { log_file: folder.join("playcheck-soloist.log"), folder: folder.to_path_buf(), device: CAR.into(), start: String::new(), volume: 100 };
    let soloist = Arc::new(Soloist::new(settings, |line| println!("  player: {line}")));
    let stop = Arc::new(AtomicBool::new(false));
    let threads = [
        std::thread::spawn({
            let (soloist, stop) = (soloist.clone(), stop.clone());
            move || soloist.run(&stop)
        }),
        std::thread::spawn({
            let (soloist, stop) = (soloist.clone(), stop.clone());
            move || soloist.capture(&stop)
        }),
        // The game asking for the station's sound for the listener's own radio: that is what tunes in.
        std::thread::spawn({
            let (soloist, stop) = (soloist.clone(), stop.clone());
            move || {
                let mut block = [0i16; 960];
                while !stop.load(Ordering::SeqCst) {
                    soloist.fill(&mut block, true);
                    std::thread::sleep(Duration::from_millis(10));
                }
            }
        }),
    ];
    let tried = (|| -> Result<(), String> {
        let now = wait(&soloist, Duration::from_secs(70), |now| now.ready && !now.uri.is_empty() && !now.paused)?;
        println!("the own player plays: {} - {}; its own word: {}", now.by, now.title, told(soloist.modes()));
        let log: fn(&str) = |text| println!("  log: {text}");
        let mut check = Check::new(library.clone(), Some(soloist.clone()), Way::Api, CAR, log);
        // The Web API hears of a player that just started a moment later than the player itself.
        let started = Instant::now();
        while check.look().modes.is_none() && started.elapsed() < Duration::from_secs(15) {
            std::thread::sleep(Duration::from_millis(700));
        }
        println!("the Web API knew of it after {:.1} s", started.elapsed().as_secs_f64());
        say(&check.look());
        println!("--- while it plays, by the Web API");
        let playing = flip(&mut check);
        println!("{}", playing.as_ref().map_or_else(|error| format!("NOT put back: {error}"), |()| "as it was found".to_string()));
        if queue_too {
            println!("--- the queue");
            queue_one(&mut check, &library)?;
        }
        println!("--- paused");
        soloist.toggle_pause();
        wait(&soloist, Duration::from_secs(15), |now| now.paused)?;
        let paused = flip(&mut check);
        println!("{}", paused.as_ref().map_or_else(|error| format!("NOT put back: {error}"), |()| "as it was found".to_string()));
        println!("--- the devices, paused: to another and back");
        if let Err(error) = there_and_back(&mut check) {
            println!("devices: {error}");
        }
        println!("--- the player's own link alone, as without a library login");
        let mut alone = Check::new(Arc::new(Library::with(&[])), Some(soloist.clone()), Way::Own, CAR, log);
        let own = flip(&mut alone);
        println!("{}", own.as_ref().map_or_else(|error| format!("NOT put back: {error}"), |()| "as it was found".to_string()));
        playing.and(paused).and(own)
    })();
    // Left paused whatever happened, and the player closed as the game closes it.
    if !soloist.now().paused {
        soloist.toggle_pause();
        let _ = wait(&soloist, Duration::from_secs(10), |now| now.paused);
    }
    stop.store(true, Ordering::SeqCst);
    for thread in threads {
        let _ = thread.join();
    }
    if soloist.link() != Link::Ready {
        println!("the player's link at the end: {:?}", soloist.link());
    }
    let after = api.player("GET", "/me/player?additional_types=episode", None).unwrap_or_default();
    println!("after: active {}; playing {}; on {}; what: {}; shuffle {}; repeat {}", !after.is_null(), after["is_playing"], after["device"]["name"].as_str().unwrap_or("-"), after["item"]["name"].as_str().unwrap_or("-"), after["shuffle_state"], after["repeat_state"]);
    tried
}

fn app(flip_them: bool) -> Result<(), String> {
    let mut check = Check::new(Arc::new(Library::with(&[])), None, Way::App, CAR, |text| println!("  log: {text}"));
    let view = check.look();
    println!("the Spotify app, by Windows' media controls: {}", told(view.modes));
    if flip_them { flip(&mut check) } else { Ok(()) }
}
