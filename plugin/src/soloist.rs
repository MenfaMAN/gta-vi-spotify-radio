//! Spotify as a station. Spotify's own headless Connect player (Soloist) runs beside the game as a child
//! process: it makes the sound, and this module moves that sound into the game's radio.
//!
//! - The child plays to Windows as any program does. Its audio session is turned down to `QUIET`, so nothing
//!   of it is heard on the speakers, and what it plays is taken by a process loopback capture of that one
//!   process and brought back to full level here.
//! - What plays and the controls go over Soloist's local WebSocket.
//! - Pairing with the account is done once, outside the game (`soloist.exe --pair`).

use std::ffi::c_void;
use std::io::ErrorKind;
use std::net::TcpStream;
use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};
use tungstenite::Message;
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use windows::Win32::System::JobObjects::{AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation, SetInformationJobObject};
use windows::Win32::System::Threading::{OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE, QueryFullProcessImageNameW, TerminateProcess};
use windows::core::PWSTR;

use crate::audio::{CHANNELS, RATE};
use crate::queued::{self, Added, Upcoming};
use crate::tap::{self, Held, QUIET};

const PROGRAM: &str = "soloist.exe";
const NO_WINDOW: u32 = 0x0800_0000;
/// How the sound flowed is written to the log this often while someone listens.
const FLOW_EVERY: Duration = Duration::from_secs(60);
/// With nothing gone wrong, only every so many of those.
const FLOW_CALM: u32 = 5;
/// Nobody listening for this long pauses Spotify; it carries on when someone listens again.
const LEFT_AFTER: Duration = Duration::from_millis(1500);
const TICK: Duration = Duration::from_millis(40);
const QUIET_EVERY: Duration = Duration::from_millis(250);
const ASK_EVERY: Duration = Duration::from_secs(3);
const PORT_WAIT: Duration = Duration::from_secs(15);
const RETRY: Duration = Duration::from_secs(10);
const VOLUME_STEP: i64 = 8;
/// With songs queued and nothing playing, the player is asked to carry on this often before the start of the
/// settings is played instead.
const CARRY_ON_TRIES: u32 = 3;
/// What the player says and ends with when it was never given a key.
const NO_KEY: &str = "API key setup is incomplete";
/// How long a running player is given to end before its key is written.
const KEY_WAIT: Duration = Duration::from_secs(4);
/// Spotify evens the loudness of songs out; of its levels the loudest, which is nearest to the game's radio.
const NORMALIZATION: &str = "loud";
/// What Soloist reports is this far ahead of what the capture has delivered.
const CAPTURE_BEHIND_MS: f64 = 60.0;

#[derive(Debug, Clone, PartialEq)]
pub enum Link {
    Starting,
    /// The folder has no Soloist in it.
    Missing(String),
    /// Soloist is there but was never given the listener's key.
    NeedsKey,
    /// Soloist runs but has no Spotify session: it has to be paired once.
    NeedsPairing,
    Ready,
    Down(String),
}

/// What Spotify plays right now.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Now {
    pub uri: String,
    pub title: String,
    /// The artists of a track, the show of an episode.
    pub by: String,
    pub episode: bool,
    pub seconds: f64,
    pub length: f64,
    pub paused: bool,
    pub shuffle: bool,
    /// 0 to 100, as the Spotify app shows it for this device.
    pub volume: u32,
    /// Where its cover is, some 300 pixels a side; empty when it has none.
    pub cover: String,
    /// The game took audio within the last moment: someone is listening.
    pub heard: bool,
    pub ready: bool,
    /// The record it is on, where that is known.
    pub album: String,
    /// Where the Spotify app on this PC stands, when the station takes its sound from it.
    pub app: App,
}

/// The Spotify app on this PC as the station's sound, for someone who has not set the own player up.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum App {
    /// The station plays through the own player, as it does once that is set up.
    #[default]
    NotUsed,
    /// The app is not running on this PC.
    Closed,
    /// The app runs: what it plays is what the station plays.
    Open,
    /// The same for the YouTube Music window, when the listener chose that as the source (`ytmusic`).
    WindowClosed,
    WindowOpen,
}

impl App {
    /// The source is the YouTube Music window, open or not.
    pub fn is_window(self) -> bool {
        matches!(self, App::WindowClosed | App::WindowOpen)
    }
}

pub struct Settings {
    /// Holds `bin\soloist.exe`, `data\` (the API key and the pairing) and `cache\`.
    pub folder: PathBuf,
    pub device: String,
    /// Played when the account has nothing to carry on with.
    pub start: String,
    pub volume: u32,
    /// Where the child's own output goes.
    pub log_file: PathBuf,
}

#[derive(Default)]
struct Inner {
    link: Option<Link>,
    /// What was taken of the child's sound and who asked for it: only the listener's own radio takes
    /// the account's playback over.
    sound: Held,
    /// The quality Spotify says it streams at.
    tier: String,
    logged_in: bool,
    /// Soloist said whether it has a session: until then nothing is known about the pairing.
    asked_in: bool,
    active: bool,
    status: String,
    item: Item,
    /// Position in ms, the Unix ms it was true at, and how fast it moves.
    position: (f64, f64, f64),
    volume: u32,
    shuffle: bool,
    /// What plays can be shuffled (an album or a playlist can, one episode cannot).
    can_shuffle: bool,
    /// How it repeats, as Soloist names it (`off`, `context`, `track`), and whether that can be set.
    repeat: String,
    can_repeat: bool,
    /// The listener sent what plays to another device: the car does not take it back by itself, until
    /// they pick the car again or tune in anew.
    away: bool,
    commands: Vec<Value>,
    /// The listener paused it themselves: it stays paused when they come back.
    held_by_listener: bool,
    wanted_volume: u32,
    /// The songs somebody put into the queue, and the last of them, to be told.
    queue: queued::Own,
    added: Option<Added>,
}

#[derive(Debug, Clone, Default, PartialEq)]
struct Item {
    uri: String,
    title: String,
    by: String,
    episode: bool,
    length_ms: f64,
    cover: String,
}

pub struct Soloist {
    settings: Settings,
    inner: Mutex<Inner>,
    /// The child's process id while it runs, for the capture.
    pid: AtomicU32,
    /// One over the child's session volume, as f32 bits: what brings the capture back to full level.
    gain: AtomicU32,
    /// The child is to be ended and not started until this is taken back: its key is being written.
    held: AtomicBool,
    /// The wait before the next start is cut short.
    woken: AtomicBool,
    log: fn(&str),
}

impl Soloist {
    pub fn new(settings: Settings, log: fn(&str)) -> Soloist {
        let inner = Inner { wanted_volume: settings.volume.min(100), ..Inner::default() };
        Soloist { settings, inner: Mutex::new(inner), pid: AtomicU32::new(0), gain: AtomicU32::new((1.0 / QUIET).to_bits()), held: AtomicBool::new(false), woken: AtomicBool::new(false), log }
    }

    /// The game wants `out.len() / 2` frames now, for the listener's `own` radio or for another one near
    /// them. Never waits: what is not ready is silence.
    pub fn fill(&self, out: &mut [i16], own: bool) {
        self.inner().sound.fill(out, own);
    }

    /// See `Held::hearing`.
    pub fn hearing(&self) -> (bool, bool) {
        self.inner().sound.hearing()
    }

    pub fn now(&self) -> Now {
        let inner = self.inner();
        let (at, stamp, speed) = inner.position;
        let moved = if inner.status == "playing" { (unix_ms() - stamp).max(0.0) * speed } else { 0.0 };
        let behind = CAPTURE_BEHIND_MS + (inner.sound.len() / CHANNELS) as f64 * 1000.0 / RATE as f64;
        Now {
            uri: inner.item.uri.clone(),
            title: inner.item.title.clone(),
            by: inner.item.by.clone(),
            episode: inner.item.episode,
            seconds: ((at + moved - behind).max(0.0) / 1000.0).min(if inner.item.length_ms > 0.0 { inner.item.length_ms / 1000.0 } else { f64::MAX }),
            length: inner.item.length_ms / 1000.0,
            paused: inner.status != "playing" && inner.status != "buffering",
            shuffle: inner.shuffle,
            volume: inner.wanted_volume,
            cover: inner.item.cover.clone(),
            heard: inner.sound.listening(),
            ready: inner.link == Some(Link::Ready),
            album: String::new(),
            app: App::NotUsed,
        }
    }

    pub fn link(&self) -> Link {
        self.inner().link.clone().unwrap_or(Link::Starting)
    }

    /// Pauses or carries on. Gives whether it is paused now.
    pub fn toggle_pause(&self) -> bool {
        let mut inner = self.inner();
        let pause = inner.status == "playing" || inner.status == "buffering";
        inner.held_by_listener = pause;
        inner.commands.push(command(if pause { "pause" } else { "play" }));
        pause
    }

    pub fn skip(&self, forward: bool) {
        self.inner().commands.push(command(if forward { "skip_next" } else { "skip_prev" }));
    }

    pub fn seek_by(&self, seconds: f64) {
        let now = self.now();
        let most = if now.length > 1.0 { now.length - 1.0 } else { f64::MAX };
        let to = ((now.seconds + seconds).clamp(0.0, most) * 1000.0) as u64;
        let mut inner = self.inner();
        // Shown at once; Soloist says where it really is when the seek is done.
        inner.position = (to as f64, unix_ms(), inner.position.2);
        inner.sound.clear();
        inner.commands.push(json!({ "type": "command", "command": "seek", "position_ms": to }));
    }

    /// One step louder or quieter on Spotify's own volume of this device. Gives the volume, 0 to 100.
    pub fn step_volume(&self, up: bool) -> u32 {
        let mut inner = self.inner();
        inner.wanted_volume = (i64::from(inner.wanted_volume) + if up { VOLUME_STEP } else { -VOLUME_STEP }).clamp(0, 100) as u32;
        inner.wanted_volume
    }

    /// Gives whether shuffle is on now; None when what plays cannot be shuffled.
    pub fn toggle_shuffle(&self) -> Option<bool> {
        let mut inner = self.inner();
        if !inner.can_shuffle {
            return None;
        }
        inner.shuffle = !inner.shuffle;
        let enabled = inner.shuffle;
        inner.commands.push(json!({ "type": "command", "command": "set_shuffle", "enabled": enabled }));
        Some(enabled)
    }

    /// The listener sent what plays to another device (`away`), or wants it back in the car. While it is
    /// away the station does not take the account's playback over, as it otherwise does whenever the
    /// listener's own radio is on it.
    pub fn let_go(&self, away: bool) {
        self.inner().away = away;
    }

    pub fn away(&self) -> bool {
        self.inner().away
    }

    /// How shuffle and repeat stand, as the player itself last said; None until it said anything.
    pub fn modes(&self) -> Option<crate::modes::Modes> {
        let inner = self.inner();
        (!inner.status.is_empty()).then(|| crate::modes::Modes { shuffle: inner.shuffle, repeat: crate::modes::Repeat::from_api(&inner.repeat).unwrap_or_default(), can_shuffle: inner.can_shuffle, can_repeat: inner.can_repeat })
    }

    /// The player says itself what comes next and who put it there.
    pub fn tells_the_queue(&self) -> bool {
        self.inner().queue.heard()
    }

    /// What was queued elsewhere since this was last asked: the latest of it, while it is still waiting.
    pub fn take_added(&self) -> Option<Added> {
        self.inner().added.take()
    }

    /// The listener queues `uri` in the game (`refused`: Spotify did not take it): that is no news from elsewhere.
    pub fn queued_here(&self, uri: &str, refused: bool) {
        let mut inner = self.inner();
        if refused { inner.queue.ours.forget(uri) } else { inner.queue.ours.expect(uri) }
    }

    /// Asks the player for shuffle on or off. What `modes` gives changes only once the player says so.
    pub fn set_shuffle(&self, on: bool) {
        self.inner().commands.push(json!({ "type": "command", "command": "set_shuffle", "enabled": on }));
    }

    /// Asks the player for another way of repeating: its two switches, the one to be off first.
    pub fn set_repeat(&self, repeat: crate::modes::Repeat) {
        use crate::modes::Repeat;
        let switch = |name: &str, on: bool| json!({ "type": "command", "command": name, "enabled": on });
        let (first, second) = if repeat == Repeat::One { (switch("set_repeat_context", false), switch("set_repeat_track", true)) } else { (switch("set_repeat_track", false), switch("set_repeat_context", repeat == Repeat::All)) };
        self.inner().commands.extend([first, second]);
    }

    /// Starts `uri` (a track, episode, album, playlist or show) on this device.
    pub fn play(&self, uri: &str) {
        let mut inner = self.inner();
        inner.held_by_listener = false;
        inner.commands.push(json!({ "type": "command", "command": "play", "uri": uri }));
    }

    /// Something was started on this device from elsewhere at the listener's wish: a pause of theirs is over.
    pub fn started(&self) {
        self.inner().held_by_listener = false;
    }

    /// Runs Soloist and the link to it until `stop`; the child is closed on the way out.
    pub fn run(&self, stop: &AtomicBool) {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        while !stop.load(Ordering::SeqCst) {
            if self.held.load(Ordering::SeqCst) {
                std::thread::sleep(TICK);
                continue;
            }
            let wait = match self.life(stop) {
                Ok(()) => break,
                Err(link) => {
                    let link = if matches!(link, Link::Down(_)) && self.said_no_key() { Link::NeedsKey } else { link };
                    let wait = if matches!(link, Link::Missing(_)) { 6 * RETRY } else { RETRY };
                    self.set_link(link);
                    wait
                }
            };
            self.pid.store(0, Ordering::SeqCst);
            {
                let mut inner = self.inner();
                inner.sound.clear();
                (inner.logged_in, inner.asked_in, inner.active) = (false, false, false);
                inner.status.clear();
                inner.queue.active(false, Instant::now());
            }
            let until = Instant::now() + wait;
            while Instant::now() < until && !stop.load(Ordering::SeqCst) && !self.woken.swap(false, Ordering::SeqCst) {
                std::thread::sleep(TICK);
            }
        }
        self.pid.store(0, Ordering::SeqCst);
    }

    /// The player is tried again now, not after its usual wait: something it lacked may be there.
    pub fn wake(&self) {
        self.woken.store(true, Ordering::SeqCst);
    }

    /// Whether the player's last words were that it has no key.
    fn said_no_key(&self) -> bool {
        std::fs::read_to_string(&self.settings.log_file).is_ok_and(|said| said.contains(NO_KEY))
    }

    /// Gives the player the listener's key and starts it anew. The key goes to the player's own program on
    /// its input; it is not kept here and written to no log. Takes a moment: not for the game's thread.
    pub fn save_key(&self, key: &str) -> Result<(), String> {
        use std::io::Write;
        let program = self.settings.folder.join("bin").join(PROGRAM);
        self.held.store(true, Ordering::SeqCst);
        let since = Instant::now();
        while self.pid.load(Ordering::SeqCst) != 0 && since.elapsed() < KEY_WAIT {
            std::thread::sleep(TICK);
        }
        let saved = (|| {
            let mut child = Command::new(&program)
                .arg("setup-api-key")
                .arg("--data-dir")
                .arg(self.settings.folder.join("data"))
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .creation_flags(NO_WINDOW)
                .spawn()
                .map_err(|error| format!("the player cannot be started: {error}"))?;
            // Its input is closed after the key, as it waits for the end of the line.
            child.stdin.take().ok_or("the player has no input")?.write_all(format!("{key}\n").as_bytes()).map_err(|error| format!("the player did not take it: {error}"))?;
            let status = child.wait().map_err(|error| error.to_string())?;
            status.success().then_some(()).ok_or_else(|| format!("the player did not take it ({status})"))
        })();
        (self.log)(if saved.is_ok() { "Spotify: the player was given a key" } else { "Spotify: the player did not take the key" });
        self.held.store(false, Ordering::SeqCst);
        self.wake();
        saved
    }

    /// Takes what the child plays and queues it for the game, until `stop`. On a thread of its own.
    pub fn capture(&self, stop: &AtomicBool) {
        if wasapi::initialize_mta().ok().is_err() {
            return (self.log)("Spotify: no COM on the capture thread, no sound");
        }
        while !stop.load(Ordering::SeqCst) {
            let pid = self.pid.load(Ordering::SeqCst);
            if pid != 0
                && let Err(error) = self.capture_of(pid, stop)
            {
                (self.log)(&format!("Spotify: the capture stopped: {error}"));
            }
            std::thread::sleep(Duration::from_millis(200));
        }
    }

    fn capture_of(&self, pid: u32, stop: &AtomicBool) -> Result<(), Box<dyn std::error::Error>> {
        let keep = || !stop.load(Ordering::SeqCst) && self.pid.load(Ordering::SeqCst) == pid;
        let gain = || f32::from_bits(self.gain.load(Ordering::Relaxed));
        let mut out: Vec<i16> = Vec::new();
        tap::capture(pid, &self.log, &keep, &gain, &mut |samples| {
            tap::whole(samples, 1.0, &mut out);
            self.inner().sound.take(&out);
        })
    }

    /// One life of the child: started, linked, served until `stop` (Ok) or until it fails (Err, with why).
    fn life(&self, stop: &AtomicBool) -> Result<(), Link> {
        let program = self.settings.folder.join("bin").join(PROGRAM);
        let data = self.settings.folder.join("data");
        if !program.is_file() {
            return Err(Link::Missing(format!("{} is not there", program.display())));
        }
        end_stale(&data);
        let _ = std::fs::remove_file(data.join("ws.port"));
        let output = || std::fs::File::create(&self.settings.log_file).map_or(Stdio::null(), Stdio::from);
        let mut child = Command::new(&program)
            .args(["-n", &self.settings.device, "--ws", "127.0.0.1:0", "--initial-volume", "0", "--cache-size", "500", "--volume-normalization", NORMALIZATION])
            .arg("--data-dir")
            .arg(&data)
            .arg("--cache-dir")
            .arg(self.settings.folder.join("cache"))
            .stdin(Stdio::null())
            .stdout(output())
            .stderr(Stdio::null())
            .creation_flags(NO_WINDOW)
            .spawn()
            .map_err(|error| Link::Down(format!("cannot start {}: {error}", program.display())))?;
        let job = Job::holding(&child);
        self.set_link(Link::Starting);
        let served = self.serve(&mut child, &data, stop);
        let _ = child.kill();
        let _ = child.wait();
        drop(job);
        served
    }

    fn serve(&self, child: &mut Child, data: &Path, stop: &AtomicBool) -> Result<(), Link> {
        let exited = |child: &mut Child| child.try_wait().ok().flatten().map(|status| Link::Down(format!("Soloist ended ({status}); see {}", self.settings.log_file.display())));
        let started = Instant::now();
        let port = loop {
            if stop.load(Ordering::SeqCst) {
                return Ok(());
            }
            if self.held.load(Ordering::SeqCst) {
                return Err(Link::Starting);
            }
            if let Some(ended) = exited(child) {
                return Err(ended);
            }
            if let Some(port) = std::fs::read_to_string(data.join("ws.port")).ok().and_then(|port| port.trim().parse::<u16>().ok()) {
                break port;
            }
            if started.elapsed() > PORT_WAIT {
                return Err(Link::Down("Soloist did not open its local port".into()));
            }
            std::thread::sleep(TICK);
        };
        let stream = TcpStream::connect(("127.0.0.1", port)).map_err(|error| Link::Down(format!("no link to Soloist: {error}")))?;
        let (mut socket, _) = tungstenite::client(format!("ws://127.0.0.1:{port}"), stream).map_err(|error| Link::Down(format!("no link to Soloist: {error}")))?;
        let _ = socket.get_mut().set_read_timeout(Some(TICK));
        self.pid.store(child.id(), Ordering::SeqCst);

        let mut quieted_at: Option<Instant> = None;
        // The child's session on Windows was seen and is turned down: only then is it given a volume.
        let mut quiet = false;
        let mut asked_at: Option<Instant> = None;
        let mut volume_asked_at: Option<Instant> = None;
        let mut left_at: Option<Instant> = None;
        let mut unheard_at: Option<Instant> = None;
        let mut paused_by_us = true;
        let mut started_own = false;
        let mut carried_on = 0;
        let mut flow_at = Instant::now();
        let mut calm = 0;
        while !stop.load(Ordering::SeqCst) {
            if let Some(ended) = exited(child) {
                return Err(ended);
            }
            if self.held.load(Ordering::SeqCst) {
                return Err(Link::Starting);
            }
            match socket.read() {
                Ok(Message::Text(text)) => self.heard_from(&text),
                Ok(_) => {}
                Err(tungstenite::Error::Io(error)) if matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {}
                Err(error) => return Err(Link::Down(format!("the link to Soloist dropped: {error}"))),
            }
            if quieted_at.is_none_or(|at| at.elapsed() >= QUIET_EVERY) {
                quieted_at = Some(Instant::now());
                let child = child.id();
                if let Some(volume) = tap::turn_down(&|pid| pid == child).map(|down| down.now) {
                    self.gain.store((1.0 / volume.max(QUIET / 10.0)).to_bits(), Ordering::Relaxed);
                    if !quiet && volume <= QUIET * 2.0 {
                        quiet = true;
                        (self.log)("Spotify: the player is silent on the speakers, its sound goes to the radio");
                    }
                }
            }
            let mut send: Vec<Value> = Vec::new();
            let mut flowed: Option<String> = None;
            {
                let mut inner = self.inner();
                let link = if inner.logged_in { Link::Ready } else if inner.asked_in { Link::NeedsPairing } else { Link::Starting };
                drop(inner);
                self.set_link(link);
                inner = self.inner();
                let listening = inner.sound.listening();
                let playing = inner.status == "playing" || inner.status == "buffering";
                let may_ask = asked_at.is_none_or(|at| at.elapsed() >= ASK_EVERY);
                // Another radio than the listener's own plays what the device plays, but does not take
                // the account's playback over from wherever else it is: only their own radio does.
                let own = inner.sound.own();
                // Sent to another device by the listener, it stays there until the station was left for
                // a moment: tuning in anew takes it over, as ever.
                if listening {
                    unheard_at = None;
                } else if unheard_at.get_or_insert_with(Instant::now).elapsed() >= LEFT_AFTER && inner.away {
                    inner.away = false;
                    (self.log)("Spotify: the station was left: the next tuning in takes what plays back into the car");
                }
                if flow_at.elapsed() >= FLOW_EVERY {
                    flow_at = Instant::now();
                    let flow = inner.sound.take_flow();
                    if flow.asked > 0 {
                        calm += 1;
                        if flow.dry > 0 || flow.thrown > 0 || calm >= FLOW_CALM {
                            calm = 0;
                            flowed = Some(flow.told());
                        }
                    }
                }
                if inner.logged_in && listening {
                    left_at = None;
                    if !inner.active && own && may_ask && !inner.away {
                        asked_at = Some(Instant::now());
                        send.push(command("activate"));
                        if !inner.held_by_listener {
                            send.push(command("play"));
                        }
                    } else if inner.active && !playing && paused_by_us && !inner.held_by_listener && may_ask {
                        asked_at = Some(Instant::now());
                        // Nothing to carry on with: the start of the settings, once. Songs waiting in the
                        // queue are something: they are given their chance before it.
                        let idle = inner.status == "idle" || inner.item.uri.is_empty();
                        if idle && inner.queue.waiting() && carried_on < CARRY_ON_TRIES {
                            carried_on += 1;
                            send.push(command("play"));
                        } else if idle && !started_own && !self.settings.start.is_empty() {
                            started_own = true;
                            send.push(json!({ "type": "command", "command": "play", "uri": self.settings.start }));
                        } else {
                            send.push(command("play"));
                        }
                    }
                    if playing {
                        paused_by_us = false;
                    }
                } else if inner.logged_in && playing && inner.active {
                    let left = *left_at.get_or_insert_with(Instant::now);
                    if left.elapsed() >= LEFT_AFTER && may_ask {
                        asked_at = Some(Instant::now());
                        paused_by_us = true;
                        send.push(command("pause"));
                        // Back to where the listener stopped hearing it, so nothing is missed.
                        let heard_until = (position_now(&inner) - left.elapsed().as_secs_f64() * 1000.0 - CAPTURE_BEHIND_MS).max(0.0);
                        send.push(json!({ "type": "command", "command": "seek", "position_ms": heard_until as u64 }));
                    }
                }
                // Loud only once Windows holds it down; until then Soloist's own volume stays at nothing.
                let wanted = if quiet { inner.wanted_volume } else { 0 };
                if inner.logged_in && inner.volume != wanted && volume_asked_at.is_none_or(|at| at.elapsed() >= Duration::from_millis(700)) {
                    volume_asked_at = Some(Instant::now());
                    send.push(json!({ "type": "command", "command": "set_volume", "volume": wanted }));
                }
                send.append(&mut inner.commands);
            }
            if let Some(flowed) = flowed {
                (self.log)(&flowed);
            }
            for message in send {
                if let Err(error) = socket.send(Message::text(message.to_string())) {
                    return Err(Link::Down(format!("the link to Soloist dropped: {error}")));
                }
            }
        }
        for name in ["pause", "deactivate"] {
            let _ = socket.send(Message::text(command(name).to_string()));
        }
        std::thread::sleep(Duration::from_millis(300));
        Ok(())
    }

    /// One event of Soloist.
    fn heard_from(&self, text: &str) {
        let Ok(event) = serde_json::from_str::<Value>(text) else {
            return;
        };
        let mut inner = self.inner();
        let kind = event["type"].as_str().unwrap_or_default();
        if let Some(active) = event["is_active"].as_bool() {
            inner.active = active;
            inner.queue.active(active, Instant::now());
        }
        match kind {
            "auth_state" => {
                inner.logged_in = event["logged_in"].as_bool().unwrap_or(false);
                inner.asked_in = true;
                if inner.logged_in && inner.status.is_empty() {
                    inner.commands.push(command("get_state"));
                    inner.commands.push(command("get_queue"));
                }
            }
            "queue_changed" => {
                let uids = |entries: &Value| entries.as_array().map(|entries| entries.iter().map(uid).collect::<Vec<_>>()).unwrap_or_default();
                let upcoming: Vec<Upcoming> = event["upcoming"].as_array().map(|entries| entries.iter().map(upcoming).collect()).unwrap_or_default();
                inner.added = inner.added.take().and_then(|added| added.still(&upcoming));
                let added = inner.queue.changed(&upcoming, &uids(&event["previous"]), Instant::now());
                if let Some(added) = added {
                    (self.log)(&format!("Spotify: queue: the player says somebody queued {} (next: {}, more with it: {})", added.title, added.next, added.more));
                    inner.added = Some(added);
                }
            }
            "playback_state" | "playback_changed" | "track_changed" | "position_sync" | "volume_changed" | "options_changed" => {
                if let Some(status) = event["status"].as_str() {
                    if status != inner.status {
                        // Set playing again from the phone, or anywhere: the listener's pause is over.
                        if status == "playing" && inner.status == "paused" {
                            inner.held_by_listener = false;
                        }
                        // Frozen where it is when it stops, running from there when it starts.
                        let at = position_now(&inner);
                        inner.position = (at, unix_ms(), inner.position.2);
                    }
                    inner.status = status.to_string();
                }
                if event["item"].is_object() {
                    let item = item(&event["item"]);
                    if item.uri != inner.item.uri {
                        (self.log)(&format!("Spotify: {} - {}", item.by, item.title));
                        inner.position = (0.0, unix_ms(), 1.0);
                    }
                    inner.item = item;
                }
                let position = &event["position"];
                if let (Some(at), Some(stamp)) = (position["position_ms"].as_f64(), position["timestamp_ms"].as_f64()) {
                    let speed = position["speed"].as_f64().unwrap_or(1.0);
                    inner.position = (at, stamp, if speed > 0.0 { speed } else { 1.0 });
                    if speed == 0.0 && inner.status == "playing" {
                        inner.position.1 = unix_ms();
                    }
                }
                if let Some(volume) = event["volume"].as_u64() {
                    inner.volume = volume as u32;
                }
                if let Some(tier) = event["audio_quality"]["tier"].as_str()
                    && tier != inner.tier
                {
                    inner.tier = tier.to_string();
                    (self.log)(&format!("Spotify: the stream's quality is \"{tier}\" (of low, normal, high, very_high, lossless)"));
                }
                if let Some(actions) = event["available_actions"].as_object() {
                    inner.can_shuffle = actions.contains_key("shuffle");
                    inner.can_repeat = actions.contains_key("set_repeat");
                }
                if let Some(repeat) = event["options"]["repeat"].as_str() {
                    inner.repeat = repeat.to_string();
                }
                if let Some(shuffle) = event["options"]["shuffle"].as_bool() {
                    inner.shuffle = shuffle;
                }
            }
            "error" => (self.log)(&format!("Spotify: Soloist says: {}", event["message"].as_str().unwrap_or(text))),
            _ => {}
        }
    }

    fn set_link(&self, link: Link) {
        let mut inner = self.inner();
        if inner.link.as_ref() != Some(&link) {
            (self.log)(&match &link {
                Link::Starting => "Spotify: starting Soloist".to_string(),
                Link::Missing(why) => format!("Spotify: {why}: no Spotify station sound"),
                Link::NeedsKey => "Spotify: Soloist has no key yet: the Settings page of the station in the radio menu takes one".to_string(),
                Link::NeedsPairing => format!("Spotify: Soloist is not paired with an account; pick \"{}\" once in the Spotify app's device list", self.settings.device),
                Link::Ready => format!("Spotify: \"{}\" is up", self.settings.device),
                Link::Down(why) => format!("Spotify: {why}"),
            });
            inner.link = Some(link);
        }
    }

    fn inner(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

fn position_now(inner: &Inner) -> f64 {
    let (at, stamp, speed) = inner.position;
    if inner.status == "playing" { at + (unix_ms() - stamp).max(0.0) * speed } else { at }
}

fn command(name: &str) -> Value {
    json!({ "type": "command", "command": name })
}

/// An entry of the player's queue by its own name, or by its song's address where it has none.
fn uid(entry: &Value) -> String {
    entry["uid"].as_str().filter(|uid| !uid.is_empty()).or(entry["item"]["uri"].as_str()).unwrap_or_default().to_string()
}

fn upcoming(entry: &Value) -> Upcoming {
    let song = item(&entry["item"]);
    Upcoming { uid: uid(entry), queued: entry["source"].as_str() == Some("queue"), uri: song.uri, title: song.title, by: song.by }
}

fn item(entity: &Value) -> Item {
    let name = |entity: &Value| entity["decorations"]["identity"]["name"].as_str().unwrap_or_default().to_string();
    let decorations = &entity["decorations"];
    let episode = entity["entity_type"].as_str() == Some("episode");
    let creators: Vec<String> = decorations["creators"].as_array().map(|creators| creators.iter().map(|creator| name(&creator["entity"])).filter(|name| !name.is_empty()).collect()).unwrap_or_default();
    let parent = name(&decorations["parent"]["entity"]);
    Item {
        uri: entity["uri"].as_str().unwrap_or_default().to_string(),
        title: name(entity),
        by: if episode && !parent.is_empty() { parent } else if creators.is_empty() { parent } else { creators.join(", ") },
        episode,
        length_ms: decorations["playback"]["duration_ms"].as_f64().unwrap_or(0.0),
        cover: cover(&decorations["visual_identity"]["cover"]),
    }
}

/// Of the sizes a cover comes in, the middle one, or else the nearest to it.
fn cover(covers: &Value) -> String {
    let all: Vec<(&str, &str)> = covers.as_array().map(|covers| covers.iter().filter_map(|cover| Some((cover["size"].as_str().unwrap_or_default(), cover["url"].as_str()?))).collect()).unwrap_or_default();
    ["default", "large", "xlarge", "small"].iter().find_map(|size| all.iter().find(|(of, _)| of == size)).or(all.first()).map(|(_, url)| (*url).to_string()).unwrap_or_default()
}

fn unix_ms() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0.0, |time| time.as_secs_f64() * 1000.0)
}

/// A Soloist left over on this data folder (the game crashed) would keep the next one from starting.
fn end_stale(data: &Path) {
    let Some(pid) = std::fs::read_to_string(data.join("soloist.pid")).ok().and_then(|pid| pid.trim().parse::<u32>().ok()) else {
        return;
    };
    unsafe {
        let Ok(process) = OpenProcess(PROCESS_TERMINATE | PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return;
        };
        let mut name = [0u16; 1024];
        let mut length = name.len() as u32;
        if QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(name.as_mut_ptr()), &mut length).is_ok() && String::from_utf16_lossy(&name[..length as usize]).to_ascii_lowercase().ends_with(PROGRAM) {
            let _ = TerminateProcess(process, 1);
            std::thread::sleep(Duration::from_millis(300));
        }
        let _ = CloseHandle(process);
    }
}

/// Ends the child with the game, however the game ends: Windows closes the job when its last handle goes.
struct Job(isize);

impl Job {
    fn holding(child: &Child) -> Option<Job> {
        unsafe {
            let job = CreateJobObjectW(None, None).ok()?;
            let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            let set = SetInformationJobObject(job, JobObjectExtendedLimitInformation, (&raw const limits).cast::<c_void>(), size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32);
            if set.is_err() || AssignProcessToJobObject(job, HANDLE(child.as_raw_handle())).is_err() {
                let _ = CloseHandle(job);
                return None;
            }
            Some(Job(job.0 as isize))
        }
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(HANDLE(self.0 as *mut c_void));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shuffle_and_repeat_are_what_the_player_says_and_are_asked_for_by_its_two_switches() {
        use crate::modes::{Modes, Repeat};
        let settings = Settings { folder: Default::default(), device: String::new(), start: String::new(), volume: 80, log_file: Default::default() };
        let soloist = Soloist::new(settings, |_| {});
        // Until the player said anything, nothing is known.
        assert_eq!(soloist.modes(), None);
        soloist.heard_from(r#"{"type": "playback_state", "status": "playing", "options": {"shuffle": true, "repeat": "context"}, "available_actions": {"shuffle": {}, "set_repeat": {}, "pause": {}}}"#);
        assert_eq!(soloist.modes(), Some(Modes { shuffle: true, repeat: Repeat::All, can_shuffle: true, can_repeat: true }));
        // Asking changes nothing by itself: only what the player says next does.
        soloist.set_shuffle(false);
        soloist.set_repeat(Repeat::One);
        soloist.set_repeat(Repeat::Off);
        assert_eq!(soloist.modes().map(|modes| (modes.shuffle, modes.repeat)), Some((true, Repeat::All)));
        let asked: Vec<(String, bool)> = soloist.inner().commands.iter().map(|command| (command["command"].as_str().unwrap_or_default().to_string(), command["enabled"].as_bool().unwrap_or(false))).collect();
        let named: Vec<(&str, bool)> = asked.iter().map(|(name, on)| (name.as_str(), *on)).collect();
        assert_eq!(named, [("set_shuffle", false), ("set_repeat_context", false), ("set_repeat_track", true), ("set_repeat_track", false), ("set_repeat_context", false)]);
        soloist.heard_from(r#"{"type": "options_changed", "options": {"shuffle": false, "repeat": "track"}}"#);
        assert_eq!(soloist.modes().map(|modes| (modes.shuffle, modes.repeat)), Some((false, Repeat::One)));
        // Sent to another device, it is let go of until picked again.
        assert!(!soloist.away());
        soloist.let_go(true);
        assert!(soloist.away());
        soloist.let_go(false);
        // An episode: neither can be set.
        soloist.heard_from(r#"{"type": "playback_state", "status": "paused", "options": {"shuffle": false, "repeat": "off"}, "available_actions": {"play": {}}}"#);
        assert_eq!(soloist.modes(), Some(Modes { shuffle: false, repeat: Repeat::Off, can_shuffle: false, can_repeat: false }));
    }

    #[test]
    fn what_is_queued_from_elsewhere_is_told_once_and_a_pause_ends_where_it_is_set_playing() {
        let settings = Settings { folder: Default::default(), device: String::new(), start: String::new(), volume: 80, log_file: Default::default() };
        let soloist = Soloist::new(settings, |_| {});
        let entry = |uid: &str, source: &str| json!({"uid": uid, "source": source, "item": {"uri": format!("spotify:track:{uid}"), "entity_type": "track", "decorations": {"identity": {"name": uid.to_uppercase()}, "creators": [{"entity": {"decorations": {"identity": {"name": "Somebody"}}}}]}}});
        let queue = |entries: &[Value]| json!({"type": "queue_changed", "previous": [], "upcoming": entries}).to_string();
        soloist.heard_from(r#"{"type": "auth_state", "logged_in": true, "is_active": true}"#);
        let asked: Vec<String> = soloist.inner().commands.iter().map(|command| command["command"].as_str().unwrap_or_default().to_string()).collect();
        assert_eq!(asked, ["get_state", "get_queue"]);
        // The car has been the one that plays for a while.
        soloist.inner().queue = queued::Own::default();
        soloist.inner().queue.active(true, Instant::now() - Duration::from_secs(60));
        assert!(!soloist.tells_the_queue());
        soloist.heard_from(&queue(&[entry("a", "context"), entry("b", "autoplay")]));
        assert!(soloist.tells_the_queue() && soloist.take_added().is_none());
        soloist.heard_from(&queue(&[entry("x", "queue"), entry("a", "context")]));
        assert_eq!(soloist.take_added().map(|added| added.told()), Some("Next up, added to your queue: X, Somebody".to_string()));
        soloist.heard_from(&queue(&[entry("x", "queue"), entry("a", "context")]));
        // Queued in the game itself: the listener knows.
        soloist.queued_here("spotify:track:y", false);
        soloist.heard_from(&queue(&[entry("x", "queue"), entry("y", "queue"), entry("a", "context")]));
        assert!(soloist.take_added().is_none());
        // Paused in the game, then set playing from the phone: it carries on when they come back to the station.
        soloist.heard_from(r#"{"type": "playback_changed", "status": "playing"}"#);
        assert!(soloist.toggle_pause() && soloist.inner().held_by_listener);
        soloist.heard_from(r#"{"type": "playback_state", "status": "playing"}"#);
        assert!(soloist.inner().held_by_listener, "a word from before the pause does not end it");
        soloist.heard_from(r#"{"type": "playback_changed", "status": "paused"}"#);
        soloist.heard_from(r#"{"type": "playback_changed", "status": "playing"}"#);
        assert!(!soloist.inner().held_by_listener);
    }

    #[test]
    fn a_track_is_by_its_artists_and_an_episode_by_its_show() {
        let track = json!({"uri": "spotify:track:1", "entity_type": "track", "decorations": {"identity": {"name": "Song"}, "parent": {"entity": {"decorations": {"identity": {"name": "Album"}}}},
            "creators": [{"entity": {"decorations": {"identity": {"name": "A"}}}}, {"entity": {"decorations": {"identity": {"name": "B"}}}}], "playback": {"duration_ms": 210000}}});
        assert_eq!(item(&track), Item { uri: "spotify:track:1".into(), title: "Song".into(), by: "A, B".into(), episode: false, length_ms: 210000.0, cover: String::new() });
        let covers = json!([{"url": "s", "size": "small"}, {"url": "d", "size": "default"}, {"url": "l", "size": "large"}]);
        assert_eq!((cover(&covers), cover(&json!([{"url": "x", "size": "xlarge"}])), cover(&Value::Null)), ("d".to_string(), "x".to_string(), String::new()));
        let episode = json!({"uri": "spotify:episode:2", "entity_type": "episode", "decorations": {"identity": {"name": "Episode #001 ... X"}, "parent": {"entity": {"decorations": {"identity": {"name": "Show"}}}}}});
        assert_eq!(item(&episode), Item { uri: "spotify:episode:2".into(), title: "Episode #001 ... X".into(), by: "Show".into(), episode: true, length_ms: 0.0, cover: String::new() });
    }

    #[test]
    fn the_game_asking_is_noted_as_listening_and_only_its_own_radio_as_the_listeners() {
        let soloist = Soloist::new(Settings { folder: PathBuf::new(), device: String::new(), start: String::new(), volume: 80, log_file: PathBuf::new() }, |_| {});
        let mut out = [7i16; 8];
        assert!(!soloist.now().heard);
        soloist.fill(&mut out, false);
        let asked = |soloist: &Soloist| {
            let inner = soloist.inner();
            (inner.sound.listening(), inner.sound.own())
        };
        assert_eq!((out, asked(&soloist), soloist.now().heard), ([0; 8], (true, false), true));
        soloist.fill(&mut out, true);
        assert_eq!(asked(&soloist), (true, true));
        assert_eq!((soloist.now().app, soloist.now().volume), (App::NotUsed, 80));
    }
}
