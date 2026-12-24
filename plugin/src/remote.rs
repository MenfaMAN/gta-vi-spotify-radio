//! The player's side of Spotify, kept for the panel: how shuffle and repeat stand, what comes next, which
//! devices there are. Everything is asked on a thread of its own (`run`); the game's thread only queues
//! what the listener asked for and reads the last picture of it all (`view`). What is shown is what was
//! read back from Spotify, never what was asked for: after every command the answer is read again, and
//! only then is the listener told.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use serde_json::json;
use windows::Media::Control::{GlobalSystemMediaTransportControlsSession as Session, GlobalSystemMediaTransportControlsSessionManager as Manager};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};

use crate::devices::{self, Device};
use crate::library::Library;
use crate::modes::{self, Modes, Repeat};
use crate::queue;
use crate::queued::{Added, Listed};
use crate::soloist::Soloist;
use crate::webapi::{self, Api, Entry};

const TICK: Duration = Duration::from_millis(60);
/// While the panel is up: how often Spotify is asked how the player stands, what is queued, and (while
/// the devices are in view) which devices there are; and how often the Spotify app is read, which costs
/// nothing.
const PLAYER_EVERY: Duration = Duration::from_secs(3);
const QUEUE_EVERY: Duration = Duration::from_secs(6);
/// With the panel put away and the station heard: often enough to tell of a song queued on the phone.
const QUEUE_HEARD_EVERY: Duration = Duration::from_secs(15);
const DEVICES_EVERY: Duration = Duration::from_secs(4);
const APP_EVERY: Duration = Duration::from_millis(700);
/// After a command Spotify is read again until it says what was asked for, this often at most.
const SETTLE_TRIES: u32 = 6;
const SETTLE_EVERY: Duration = Duration::from_millis(300);
/// Spotify takes a few seconds to say that it plays on another device (seen: more than two).
const MOVE_TRIES: u32 = 14;
const MOVE_EVERY: Duration = Duration::from_millis(450);

/// Which way shuffle and repeat are read and set.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Way {
    /// Nothing to ask yet.
    #[default]
    None,
    /// The own player without the library's login: it says itself how it shuffles and repeats, and is
    /// asked over its own link.
    Own,
    /// The own player with the library's login: the Web API.
    Api,
    /// The Spotify app on this PC is the sound: Windows' media controls.
    App,
    /// `demo = yes`: nothing is asked of Spotify.
    Demo,
}

/// What the queue and the devices lack to be shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Needs {
    /// The library's login, made in Settings.
    #[default]
    Login,
    /// A login made anew: the saved one is from before the player could be asked.
    Again,
    /// Nothing can be had: the source is the YouTube Music window, which keeps them to itself.
    Window,
    Nothing,
}

/// The last picture of the player's side, for the panel.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct View {
    /// Goes up with every change.
    pub version: u32,
    /// None while Spotify says nothing of them: nothing plays, or nobody was asked yet.
    pub modes: Option<Modes>,
    pub needs: Needs,
    /// What comes next, the next first; `queue_known` once Spotify was heard on it.
    pub queue: Vec<Entry>,
    pub queue_known: bool,
    pub devices: Vec<Device>,
    pub devices_known: bool,
    /// Spotify plays on another device than the car's: its name.
    pub elsewhere: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
enum Job {
    Shuffle(bool),
    Repeat(Repeat),
    Queue(Entry),
    Move(Device),
}

#[derive(Default)]
struct Inner {
    view: Arc<View>,
    jobs: VecDeque<Job>,
    news: VecDeque<String>,
    way: Way,
    /// The panel is up; the devices are in view; what plays; the name of the car's own player.
    shown: bool,
    on_devices: bool,
    uri: String,
    ours: String,
    /// Something changed that wants Spotify asked at once.
    look: bool,
    /// The last thing that went wrong, so that it is written to the log once.
    failed: String,
    /// The station is heard, and only Spotify's list can tell of a song queued elsewhere.
    listening: bool,
    listed: Listed,
    /// Asked too often, Spotify is left alone until then.
    busy_until: Option<Instant>,
}

pub struct Remote {
    /// None in the demo and in tests: nothing is asked of Spotify.
    library: Option<Arc<Library>>,
    /// The own player, where there is one: asked itself when there is no login, or when the Web API
    /// refuses what the player would take.
    own: Option<Arc<Soloist>>,
    inner: Mutex<Inner>,
    log: fn(&str),
}

/// When each thing was last asked.
#[derive(Default)]
struct Asked {
    player: Option<Instant>,
    queue: Option<Instant>,
    devices: Option<Instant>,
    app: Option<Instant>,
}

/// Windows' media controls, held by the thread that asks.
#[derive(Default)]
struct AppSide {
    manager: Option<Manager>,
}

impl AppSide {
    fn session(&mut self) -> Option<Session> {
        if self.manager.is_none() {
            self.manager = modes::app_manager();
        }
        self.manager.as_ref().and_then(modes::app_session)
    }
}

impl Remote {
    pub fn new(library: Arc<Library>, own: Option<Arc<Soloist>>, log: fn(&str)) -> Remote {
        Remote { library: Some(library), own, inner: Mutex::default(), log }
    }

    /// The demo's: a queue of `next`, a few devices, and every press taken at once.
    pub fn demo(next: Vec<Entry>, ours: &str) -> Remote {
        let device = |name: &str, kind: &str| Device { id: name.to_string(), name: name.to_string(), kind: kind.to_string(), active: name == ours, restricted: false, ours: name == ours };
        let view = View { version: 1, modes: Some(Modes { shuffle: false, repeat: Repeat::Off, can_shuffle: true, can_repeat: true }), needs: Needs::Nothing, queue: next, queue_known: true, devices: vec![device(ours, "Speaker"), device("Living room", "Speaker"), device("My phone", "Smartphone"), device("This PC", "Computer")], devices_known: true, elsewhere: None };
        Remote { library: None, own: None, inner: Mutex::new(Inner { view: Arc::new(view), way: Way::Demo, ours: ours.to_string(), ..Inner::default() }), log: |_| {} }
    }

    pub fn view(&self) -> Arc<View> {
        self.inner().view.clone()
    }

    /// What there is to tell the listener since this was last asked: what Spotify said to a command.
    pub fn take_news(&self) -> Option<String> {
        self.inner().news.pop_front()
    }

    /// Every frame, from the game's thread: which way the player is asked, whether the panel is up and
    /// the devices in view, what plays, the name of the car's own player, and how that player says it
    /// shuffles and repeats (in the demo: what is made out). Nothing is asked of Spotify here.
    pub fn frame(&self, way: Way, shown: bool, on_devices: bool, uri: &str, ours: &str, own: Option<Modes>) {
        let mut inner = self.inner();
        if inner.way != way || (shown && !inner.shown) || (on_devices && !inner.on_devices) || inner.uri != uri {
            inner.look = true;
        }
        if inner.way != way {
            // What the other way said is not this one's.
            change(&mut inner, |view| view.modes = None);
            inner.listed.restart();
        }
        (inner.way, inner.shown, inner.on_devices) = (way, shown, on_devices);
        if inner.uri != uri {
            inner.uri = uri.to_string();
        }
        if inner.ours != ours {
            inner.ours = ours.to_string();
        }
        // The picture is only made anew when this changes something: this runs every frame.
        let said = match way {
            Way::Own => own,
            Way::Demo => inner.view.modes.map(|modes| Modes { shuffle: own.is_some_and(|own| own.shuffle), ..modes }),
            _ => inner.view.modes,
        };
        if said != inner.view.modes {
            change(&mut inner, |view| view.modes = said);
        }
    }

    /// Every frame: whether the listener hears the station and the queue is to be looked at now and then for
    /// what was put into it elsewhere. The own player tells that by itself, without anything being asked.
    pub fn listen(&self, heard: bool) {
        let told = self.own_tells();
        self.inner().listening = heard && !told;
    }

    /// The own player is the one that plays, and says what is queued.
    fn own_tells(&self) -> bool {
        let own_way = matches!(self.inner().way, Way::Own | Way::Api);
        own_way && self.own.as_ref().is_some_and(|own| own.tells_the_queue())
    }

    /// The listener wants shuffle the other way round. Gives what to tell them at once; None when
    /// Spotify is asked and its answer comes as news.
    pub fn flip_shuffle(&self) -> Option<String> {
        let mut inner = self.inner();
        let Some(modes) = inner.view.modes else {
            return Some(nothing_to_set(inner.way, "shuffle"));
        };
        // The Web API's word on what can be set is not final (it forbids both while paused, among other
        // things): there Spotify is asked all the same, and its own answer is what the listener is told.
        if !modes.can_shuffle && inner.way != Way::Api {
            return Some("No shuffle for what is playing".to_string());
        }
        inner.jobs.push_back(Job::Shuffle(!modes.shuffle));
        None
    }

    /// The listener wants the next way of repeating: off, all, one.
    pub fn step_repeat(&self) -> Option<String> {
        let mut inner = self.inner();
        let Some(modes) = inner.view.modes else {
            return Some(nothing_to_set(inner.way, "repeat"));
        };
        if !modes.can_repeat && inner.way != Way::Api {
            return Some("No repeat for what is playing".to_string());
        }
        let next = modes.repeat.next();
        if inner.way == Way::Demo {
            change(&mut inner, |view| view.modes = Some(Modes { repeat: next, ..modes }));
            return Some(next.said().to_string());
        }
        inner.jobs.push_back(Job::Repeat(next));
        None
    }

    /// The listener wants `entry` played after what plays.
    pub fn add(&self, entry: &Entry) -> Option<String> {
        let mut inner = self.inner();
        if inner.way == Way::Demo {
            let entry = entry.clone();
            change(&mut inner, |view| view.queue.insert(0, entry));
            return Some(format!("Added to the queue: {}", entry_title(&inner.view.queue[0])));
        }
        match inner.view.needs {
            Needs::Login => return Some("The queue needs your library: connect it in Settings".to_string()),
            Needs::Again => return Some("The queue needs a newer login: log in once more in Settings".to_string()),
            Needs::Window => return Some(crate::ytmusic::IN_ITS_WINDOW.to_string()),
            Needs::Nothing => {}
        }
        if !queue::takes(&entry.uri) {
            return Some("Only a song or an episode can be queued".to_string());
        }
        inner.jobs.push_back(Job::Queue(entry.clone()));
        None
    }

    /// The listener took the device numbered `at` of those in view: what plays is to move there.
    pub fn move_to(&self, at: usize) -> Option<String> {
        let mut inner = self.inner();
        let device = inner.view.devices.get(at)?.clone();
        if device.active {
            return Some(format!("Already playing on {}", device.name));
        }
        if device.restricted {
            return Some(format!("Spotify lets nothing be moved to {}", device.name));
        }
        if inner.way == Way::Demo {
            let name = device.name.clone();
            change(&mut inner, |view| {
                for one in &mut view.devices {
                    one.active = one.name == name;
                }
                view.elsewhere = (!device.ours).then(|| name.clone());
            });
            return Some(format!("Playing on {}", device.name));
        }
        inner.jobs.push_back(Job::Move(device));
        None
    }

    /// Asks Spotify what the panel shows and does what the listener asked, until `stop`. On a thread of
    /// its own.
    pub fn run(&self, stop: &AtomicBool) {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let (mut asked, mut app) = (Asked::default(), AppSide::default());
        while !stop.load(Ordering::SeqCst) {
            std::thread::sleep(TICK);
            self.round(&mut asked, &mut app);
        }
    }

    /// One look at what there is to do. `run` does this over and over; a check program once at a time.
    fn round(&self, asked: &mut Asked, app: &mut AppSide) {
        let library = self.library.as_ref();
        let api = library.and_then(|library| library.api());
        let needs = match &api {
            None => Needs::Login,
            Some(api) if !api.may_play() => Needs::Again,
            Some(_) => Needs::Nothing,
        };
        let api = api.filter(|_| needs == Needs::Nothing);
        let (job, way, shown, on_devices, look, ours, listening, busy) = {
            let mut inner = self.inner();
            if inner.way == Way::Demo {
                return;
            }
            if inner.view.needs != needs {
                change(&mut inner, |view| view.needs = needs);
            }
            (inner.jobs.pop_front(), inner.way, inner.shown, inner.on_devices, std::mem::take(&mut inner.look), inner.ours.clone(), inner.listening, inner.busy_until.is_some_and(|until| Instant::now() < until))
        };
        if let Some(job) = job {
            self.carry_out(job, way, api.as_deref(), app, &ours);
            *asked = Asked::default();
        }
        if !shown && !listening {
            return;
        }
        if look {
            *asked = Asked::default();
        }
        let due = |at: &mut Option<Instant>, every: Duration| {
            let due = at.is_none_or(|at| at.elapsed() >= every);
            if due {
                *at = Some(Instant::now());
            }
            due
        };
        match way {
            Way::Api if shown && !busy && due(&mut asked.player, PLAYER_EVERY) => {
                if let Some(api) = &api {
                    self.read_player(api, &ours);
                }
            }
            Way::App if due(&mut asked.app, if shown { APP_EVERY } else { QUEUE_HEARD_EVERY }) => drop(self.read_app(app)),
            _ => {}
        }
        if let Some(api) = api.as_ref().filter(|_| !busy) {
            if due(&mut asked.queue, if shown { QUEUE_EVERY } else { QUEUE_HEARD_EVERY }) {
                self.read_queue(api);
            }
            if shown && on_devices && due(&mut asked.devices, DEVICES_EVERY) {
                self.read_devices(api, &ours);
            }
        }
    }

    /// How the player stands, from the Web API. Gives the modes read.
    fn read_player(&self, api: &Api, ours: &str) -> Option<Modes> {
        match api.player("GET", "/me/player?additional_types=episode", None) {
            Ok(player) => {
                let read = modes::of_player(&player);
                let on = player["device"]["name"].as_str().filter(|name| !ours.is_empty() && *name != ours).map(str::to_string);
                change(&mut self.inner(), |view| (view.modes, view.elsewhere) = (read, on));
                self.went_well();
                read
            }
            Err(error) => {
                self.failed("how the player stands", &error);
                None
            }
        }
    }

    /// How the Spotify app stands, from Windows' media controls.
    fn read_app(&self, app: &mut AppSide) -> Option<Modes> {
        let read = app.session().as_ref().and_then(modes::app_read);
        change(&mut self.inner(), |view| (view.modes, view.elsewhere) = (read, None));
        read
    }

    fn read_queue(&self, api: &Api) -> Vec<Entry> {
        match api.player("GET", "/me/player/queue", None) {
            Ok(answer) => {
                let next = queue::of_answer(&answer);
                self.look_for_added(answer["currently_playing"]["uri"].as_str().unwrap_or_default(), &next);
                change(&mut self.inner(), |view| (view.queue, view.queue_known) = (next.clone(), true));
                next
            }
            Err(error) => {
                self.failed("the queue", &error);
                Vec::new()
            }
        }
    }

    /// Spotify's list was read: a song in it that somebody queued elsewhere is told.
    fn look_for_added(&self, playing: &str, next: &[Entry]) {
        if self.own_tells() {
            return;
        }
        let own = self.own.as_ref().and_then(|own| own.modes());
        let mut inner = self.inner();
        let modes = if inner.way == Way::App { inner.view.modes } else { own.or(inner.view.modes) };
        let added: Option<Added> = inner.listed.read(playing, next, modes.map(|modes| modes.shuffle));
        if let Some(added) = added.filter(|_| inner.listening || inner.shown) {
            (self.log)(&format!("Spotify: queue: Spotify's list has a song put in: {} (next: {}, more with it: {})", added.title, added.next, added.more));
            inner.news.push_back(added.told());
        }
    }

    /// The listener queues `uri` here (`refused`: Spotify did not take it): no news from elsewhere.
    fn queued_here(&self, uri: &str, refused: bool) {
        if self.own_tells() {
            if let Some(own) = &self.own {
                own.queued_here(uri, refused);
            }
            return;
        }
        let mut inner = self.inner();
        if refused { inner.listed.ours.forget(uri) } else { inner.listed.ours.expect(uri) }
    }

    fn read_devices(&self, api: &Api, ours: &str) -> Vec<Device> {
        match api.player("GET", "/me/player/devices", None) {
            Ok(answer) => {
                let found = devices::of_answer(&answer, ours);
                change(&mut self.inner(), |view| (view.devices, view.devices_known) = (found.clone(), true));
                found
            }
            Err(error) => {
                self.failed("the devices", &error);
                Vec::new()
            }
        }
    }

    /// Does one thing the listener asked for, reads back how Spotify stands then, and tells them that.
    fn carry_out(&self, job: Job, way: Way, api: Option<&Api>, app: &mut AppSide, ours: &str) {
        let said = match (&job, way, api) {
            (Job::Shuffle(_) | Job::Repeat(_), Way::App, _) => self.set_in_app(&job, app),
            (Job::Shuffle(_) | Job::Repeat(_), Way::Own, _) => self.set_by_own(&job),
            (Job::Shuffle(_) | Job::Repeat(_), _, Some(api)) => self.set_by_api(&job, api, ours),
            (Job::Queue(entry), _, Some(api)) => match {
                // Expected from now on: the player may show it before Spotify has answered.
                self.queued_here(&entry.uri, false);
                api.player("POST", &format!("/me/player/queue?uri={}", percent(&entry.uri)), None)
            } {
                Ok(_) => {
                    let seen = settle(SETTLE_TRIES, SETTLE_EVERY, || self.read_queue(api).iter().any(|next| next.uri == entry.uri));
                    (self.log)(&format!("Spotify: queue: Spotify took {}; it is {} the next it lists", entry.title, if seen { "among" } else { "not among" }));
                    format!("Added to the queue: {}", entry_title(entry))
                }
                Err(error) => {
                    self.queued_here(&entry.uri, true);
                    self.refused("queue", &error)
                }
            },
            (Job::Move(device), _, Some(api)) => {
                // Sent away, the car's own player must not take it straight back (it does whenever the
                // listener's radio is on the station); picked again, it may, and does so by itself too.
                if let Some(own) = &self.own {
                    own.let_go(!device.ours);
                }
                match api.player("PUT", "/me/player", Some(&json!({ "device_ids": [device.id] }))) {
                    Ok(_) => {
                        let moved = settle(MOVE_TRIES, MOVE_EVERY, || self.read_devices(api, ours).iter().any(|one| one.id == device.id && one.active));
                        self.read_player(api, ours);
                        (self.log)(&format!("Spotify: devices: asked to move to {}; Spotify says it plays there: {moved}", device.name));
                        if moved { format!("Playing on {}", device.name) } else { format!("Spotify did not move it to {}", device.name) }
                    }
                    Err(error) => {
                        if let Some(own) = &self.own {
                            own.let_go(false);
                        }
                        self.refused("devices", &error)
                    }
                }
            }
            (_, _, None) => "That needs your library: connect it in Settings".to_string(),
        };
        self.inner().news.push_back(said);
    }

    fn set_by_api(&self, job: &Job, api: &Api, ours: &str) -> String {
        let (what, path) = match job {
            Job::Shuffle(on) => ("shuffle", format!("/me/player/shuffle?state={on}")),
            Job::Repeat(repeat) => ("repeat", format!("/me/player/repeat?state={}", repeat.api())),
            _ => return String::new(),
        };
        if let Err(error) = api.player("PUT", &path, None) {
            // The Web API forbids both while Spotify is paused, for one; the own player takes them then.
            if error.starts_with("403") && self.own.as_ref().is_some_and(|own| own.modes().is_some()) {
                (self.log)(&format!("Spotify: {what}: the Web API refused ({error}): the player is asked itself"));
                let said = self.set_by_own(job);
                self.read_player(api, ours);
                return said;
            }
            return self.refused(what, &error);
        }
        let mut read = None;
        settle(SETTLE_TRIES, SETTLE_EVERY, || {
            read = self.read_player(api, ours);
            read.is_some_and(|modes| is_so(job, modes))
        });
        self.told(job, what, read, "Spotify")
    }

    /// Over the own player's link: asked, then read from what the player itself says next.
    fn set_by_own(&self, job: &Job) -> String {
        let Some(own) = &self.own else {
            return "The Spotify player is not running".to_string();
        };
        let what = match job {
            Job::Shuffle(on) => {
                own.set_shuffle(*on);
                "shuffle"
            }
            Job::Repeat(repeat) => {
                own.set_repeat(*repeat);
                "repeat"
            }
            _ => return String::new(),
        };
        let mut read = None;
        settle(SETTLE_TRIES, SETTLE_EVERY, || {
            read = own.modes();
            read.is_some_and(|modes| is_so(job, modes))
        });
        change(&mut self.inner(), |view| view.modes = read);
        self.told(job, what, read, "Spotify")
    }

    fn set_in_app(&self, job: &Job, app: &mut AppSide) -> String {
        let Some(session) = app.session() else {
            return "The Spotify app is not open on this PC".to_string();
        };
        let (what, took) = match job {
            Job::Shuffle(on) => ("shuffle", modes::app_set_shuffle(&session, *on)),
            Job::Repeat(repeat) => ("repeat", modes::app_set_repeat(&session, *repeat)),
            _ => return String::new(),
        };
        let mut read = None;
        settle(SETTLE_TRIES, SETTLE_EVERY, || {
            read = modes::app_read(&session);
            read.is_some_and(|modes| is_so(job, modes))
        });
        change(&mut self.inner(), |view| view.modes = read);
        if !took {
            (self.log)(&format!("Spotify: {what}: the Spotify app answered no to {job:?}"));
        }
        self.told(job, what, read, "The Spotify app")
    }

    /// What to tell the listener after `job`: how it stands now, as read back.
    fn told(&self, job: &Job, what: &str, read: Option<Modes>, who: &str) -> String {
        (self.log)(&format!("Spotify: {what}: asked for {job:?}, read back {}", read.map_or("nothing".to_string(), |modes| format!("shuffle {} and {}", on_off(modes.shuffle), modes.repeat.said()))));
        match read {
            None => format!("{who} does not say how {what} stands now"),
            Some(modes) if is_so(job, modes) => said_of(job, modes),
            Some(modes) => format!("{who} kept it: {}", said_of(job, modes)),
        }
    }

    /// Spotify refused a command: written to the log in full, told to the listener in their words.
    fn refused(&self, what: &str, error: &str) -> String {
        (self.log)(&format!("Spotify: {what}: Spotify refused: {error}"));
        in_words(error).to_string()
    }

    fn failed(&self, what: &str, error: &str) {
        let line = format!("Spotify: {what} could not be read: {error}");
        let mut inner = self.inner();
        if let Some(wait) = webapi::left_alone_for(error) {
            inner.busy_until = Some(Instant::now() + wait);
        }
        if inner.failed != line {
            (self.log)(&line);
            inner.failed = line;
        }
    }

    fn went_well(&self) {
        self.inner().failed.clear();
    }

    fn inner(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

/// A check program's way in: the same reads and commands as the panel's, one at a time and waited for.
pub struct Check {
    remote: Remote,
    asked: Asked,
    app: AppSide,
    way: Way,
    ours: String,
}

impl Check {
    pub fn new(library: Arc<Library>, own: Option<Arc<Soloist>>, way: Way, ours: &str, log: fn(&str)) -> Check {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let remote = Remote::new(library, own, log);
        remote.frame(way, true, true, "", ours, None);
        Check { remote, asked: Asked::default(), app: AppSide::default(), way, ours: ours.to_string() }
    }

    /// Reads everything anew and gives the picture.
    pub fn look(&mut self) -> Arc<View> {
        self.asked = Asked::default();
        // As the game's thread does every frame: what the own player says itself.
        self.remote.frame(self.way, true, true, "", &self.ours, self.remote.own.as_ref().and_then(|own| own.modes()));
        self.remote.round(&mut self.asked, &mut self.app);
        self.remote.view()
    }

    /// Asks for something as the panel does (`ask` gives what is said at once, if anything), waits for
    /// Spotify, and gives what the listener is told.
    pub fn ask(&mut self, ask: impl FnOnce(&Remote) -> Option<String>) -> String {
        if let Some(said) = ask(&self.remote) {
            return said;
        }
        self.remote.round(&mut self.asked, &mut self.app);
        self.remote.take_news().unwrap_or_default()
    }
}

/// Changes the picture and counts the change, when it is one.
fn change(inner: &mut Inner, with: impl FnOnce(&mut View)) {
    let mut next = (*inner.view).clone();
    with(&mut next);
    if next != *inner.view {
        next.version = inner.view.version.wrapping_add(1);
        inner.view = Arc::new(next);
    }
}

/// Reads again until `is_so`, a few times at most. Gives whether it came to be so.
fn settle(tries: u32, every: Duration, mut is_so: impl FnMut() -> bool) -> bool {
    for _ in 0..tries {
        std::thread::sleep(every);
        if is_so() {
            return true;
        }
    }
    false
}

fn is_so(job: &Job, modes: Modes) -> bool {
    match job {
        Job::Shuffle(on) => modes.shuffle == *on,
        Job::Repeat(repeat) => modes.repeat == *repeat,
        _ => true,
    }
}

fn said_of(job: &Job, modes: Modes) -> String {
    match job {
        Job::Shuffle(_) => format!("Shuffle {}", on_off(modes.shuffle)),
        _ => modes.repeat.said().to_string(),
    }
}

fn on_off(on: bool) -> &'static str {
    if on { "on" } else { "off" }
}

fn entry_title(entry: &Entry) -> String {
    crate::cues::clean(&entry.title)
}

fn nothing_to_set(way: Way, what: &str) -> String {
    match way {
        Way::App => format!("The Spotify app does not say how {what} stands: play something in it"),
        _ => format!("Nothing is playing on Spotify to set {what} for"),
    }
}

/// A refusal of Spotify's (`Api::player` gives its status and reason) in the listener's words.
pub fn in_words(error: &str) -> &'static str {
    if error.contains("NO_ACTIVE_DEVICE") || error.starts_with("404") {
        "Nothing is playing on Spotify: start something first"
    } else if error.contains("PREMIUM_REQUIRED") {
        "Spotify allows this with Premium only"
    } else if error.starts_with("401") {
        "Spotify wants a new login: log in once more in Settings"
    } else if error.starts_with("403") {
        "Spotify does not allow that for what is playing"
    } else if error.starts_with("429") {
        "Spotify is busy: try again in a moment"
    } else {
        "Spotify did not answer"
    }
}

fn percent(text: &str) -> String {
    text.bytes().map(|byte| if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) { (byte as char).to_string() } else { format!("%{byte:02X}") }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn song(number: u32) -> Entry {
        Entry { title: format!("Song {number}"), uri: format!("spotify:track:{number}"), ..Entry::default() }
    }

    #[test]
    fn in_the_demo_every_press_is_taken_at_once_and_shown() {
        let remote = Remote::demo(vec![song(1), song(2)], "GTA VI car radio");
        let before = remote.view();
        assert_eq!((before.modes.map(|modes| modes.repeat), before.queue.len(), before.devices.len(), before.needs), (Some(Repeat::Off), 2, 4, Needs::Nothing));
        assert_eq!(remote.step_repeat(), Some("Repeat all".to_string()));
        assert_eq!(remote.step_repeat(), Some("Repeat one".to_string()));
        assert_eq!(remote.step_repeat(), Some("Repeat off".to_string()));
        assert_eq!(remote.add(&song(3)), Some("Added to the queue: Song 3".to_string()));
        assert_eq!(remote.view().queue.iter().map(|entry| entry.uri.as_str()).collect::<Vec<_>>(), ["spotify:track:3", "spotify:track:1", "spotify:track:2"]);
        // The car plays; moving to the phone says so and marks it, and the car's tile brings it back.
        assert_eq!(remote.move_to(0), Some("Already playing on GTA VI car radio".to_string()));
        assert_eq!(remote.move_to(2), Some("Playing on My phone".to_string()));
        let moved = remote.view();
        assert_eq!((moved.elsewhere.as_deref(), moved.devices.iter().filter(|device| device.active).count(), moved.devices[2].active), (Some("My phone"), 1, true));
        assert_eq!((remote.move_to(0), remote.view().elsewhere.clone(), remote.move_to(9)), (Some("Playing on GTA VI car radio".to_string()), None, None));
        // The demo's shuffle is the one made out to play.
        remote.frame(Way::Demo, true, false, "x", "GTA VI car radio", Some(Modes { shuffle: true, repeat: Repeat::One, can_shuffle: true, can_repeat: true }));
        assert_eq!(remote.view().modes.map(|modes| (modes.shuffle, modes.repeat)), Some((true, Repeat::Off)));
        assert!(remote.view().version > before.version && remote.take_news().is_none());
    }

    #[test]
    fn nothing_is_shown_as_set_before_spotify_said_so() {
        let remote = Remote::new(Arc::new(Library::with(&[])), None, |_| {});
        // Nobody was asked yet: the chips have nothing to flip, and say why.
        remote.frame(Way::Api, true, false, "", "the car", None);
        assert_eq!((remote.view().modes, remote.flip_shuffle()), (None, Some("Nothing is playing on Spotify to set shuffle for".to_string())));
        remote.frame(Way::App, true, false, "", "the car", None);
        assert_eq!(remote.step_repeat(), Some("The Spotify app does not say how repeat stands: play something in it".to_string()));
        // Read from Spotify, a flip is queued for the thread that asks, and the picture stays as read.
        {
            let mut inner = remote.inner();
            change(&mut inner, |view| view.modes = Some(Modes { shuffle: false, repeat: Repeat::All, can_shuffle: true, can_repeat: false }));
        }
        let version = remote.view().version;
        assert_eq!((remote.flip_shuffle(), remote.step_repeat()), (None, Some("No repeat for what is playing".to_string())));
        // One lock at a time: a second one in the same statement would wait on the first for ever.
        let jobs = remote.inner().jobs.clone();
        let view = remote.view();
        assert_eq!((jobs, view.modes.map(|modes| modes.shuffle), view.version), (VecDeque::from([Job::Shuffle(true)]), Some(false), version));
        // Another way of asking: what the first one said is not shown for it. There the Web API's word
        // on what can be set is not final: Spotify is asked all the same.
        remote.frame(Way::Api, true, false, "", "the car", None);
        assert_eq!(remote.view().modes, None);
        {
            let mut inner = remote.inner();
            change(&mut inner, |view| view.modes = Some(Modes { shuffle: false, repeat: Repeat::Off, can_shuffle: false, can_repeat: false }));
        }
        assert_eq!((remote.flip_shuffle(), remote.step_repeat()), (None, None));
        let jobs = remote.inner().jobs.clone();
        assert_eq!(jobs, VecDeque::from([Job::Shuffle(true), Job::Shuffle(true), Job::Repeat(Repeat::All)]));
        // Without the library's login the own player says itself how it stands; before it said anything,
        // nothing is shown as set.
        remote.frame(Way::Own, true, false, "", "the car", None);
        assert_eq!((remote.view().modes, remote.step_repeat()), (None, Some("Nothing is playing on Spotify to set repeat for".to_string())));
        let said = Some(Modes { shuffle: true, repeat: Repeat::One, can_shuffle: true, can_repeat: false });
        remote.frame(Way::Own, true, false, "", "the car", said);
        assert_eq!((remote.view().modes, remote.step_repeat()), (said, Some("No repeat for what is playing".to_string())));
        // Without the library's login nothing is queued and no device is moved to.
        assert_eq!(remote.add(&song(1)), Some("The queue needs your library: connect it in Settings".to_string()));
        assert_eq!(remote.move_to(0), None);
    }

    #[test]
    fn a_song_queued_elsewhere_is_told_while_the_station_is_heard_and_one_queued_here_is_not() {
        let remote = Remote::new(Arc::new(Library::with(&[])), None, |_| {});
        remote.frame(Way::App, false, false, "", "the car", None);
        let list = |numbers: &[u32]| numbers.iter().map(|number| song(*number)).collect::<Vec<_>>();
        remote.look_for_added("spotify:track:1", &list(&[2, 3, 4]));
        // Nobody hears the station: noted, not told.
        remote.look_for_added("spotify:track:1", &list(&[8, 2, 3, 4]));
        assert_eq!(remote.take_news(), None);
        remote.listen(true);
        remote.look_for_added("spotify:track:1", &list(&[8, 9, 2, 3, 4]));
        assert_eq!(remote.take_news(), Some("Added to the queue: Song 9".to_string()));
        remote.queued_here("spotify:track:7", false);
        remote.look_for_added("spotify:track:1", &list(&[8, 9, 7, 2, 3, 4]));
        assert_eq!(remote.take_news(), None);
        // Another player's list is not held against this one's.
        remote.frame(Way::Api, false, false, "", "the car", None);
        remote.look_for_added("spotify:track:1", &list(&[5, 8, 9, 7, 2, 3, 4]));
        assert_eq!(remote.take_news(), None);
        // Asked too often: the time Spotify names is waited out.
        remote.failed("the queue", "429 API rate limit exceeded (again after 40 s)");
        let until = remote.inner().busy_until;
        assert!(until.is_some_and(|until| until > Instant::now() + Duration::from_secs(35)));
    }

    #[test]
    fn what_is_read_back_is_what_is_told() {
        let remote = Remote::new(Arc::new(Library::with(&[])), None, |_| {});
        let modes = |shuffle: bool, repeat: Repeat| Some(Modes { shuffle, repeat, can_shuffle: true, can_repeat: true });
        assert_eq!(remote.told(&Job::Shuffle(true), "shuffle", modes(true, Repeat::Off), "Spotify"), "Shuffle on");
        assert_eq!(remote.told(&Job::Shuffle(true), "shuffle", modes(false, Repeat::Off), "Spotify"), "Spotify kept it: Shuffle off");
        assert_eq!(remote.told(&Job::Repeat(Repeat::One), "repeat", modes(false, Repeat::One), "The Spotify app"), "Repeat one");
        assert_eq!(remote.told(&Job::Repeat(Repeat::Off), "repeat", modes(false, Repeat::All), "The Spotify app"), "The Spotify app kept it: Repeat all");
        assert_eq!(remote.told(&Job::Repeat(Repeat::Off), "repeat", None, "Spotify"), "Spotify does not say how repeat stands now");
        assert_eq!(in_words("404 NO_ACTIVE_DEVICE: Player command failed: No active device found"), "Nothing is playing on Spotify: start something first");
        assert_eq!((in_words("403 PREMIUM_REQUIRED: x"), in_words("403 UNKNOWN: Restriction violated")), ("Spotify allows this with Premium only", "Spotify does not allow that for what is playing"));
        assert_eq!((in_words("401 The access token expired"), in_words("429 slow down"), in_words("/me/player: timed out")), ("Spotify wants a new login: log in once more in Settings", "Spotify is busy: try again in a moment", "Spotify did not answer"));
        assert_eq!(percent("spotify:track:4uLU6hMCjMI75M1A2tKUQC"), "spotify%3Atrack%3A4uLU6hMCjMI75M1A2tKUQC");
        // A change counts once; the same again is none.
        let mut inner = remote.inner();
        let before = inner.view.version;
        change(&mut inner, |view| view.queue_known = true);
        change(&mut inner, |view| view.queue_known = true);
        assert_eq!(inner.view.version, before + 1);
    }
}
