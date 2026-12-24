//! Carries out the steps of `setup` for the listener: opens the pages in their browser, takes what they
//! copied, gives the player its key and makes the library's login. Slow steps run on threads of their own;
//! what they came to is told on the next frame.

use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::clipboard;
use crate::library::Library;
use crate::setup::{self, Login, Player, Row, Step};
use crate::soloist::{App, Link};
use crate::sound::Sound;
use crate::webapi;

const NO_WINDOW: u32 = 0x0800_0000;
/// How long the listener has to agree in the browser.
const LOGIN_WAIT: Duration = Duration::from_secs(600);
/// The id of the listener's app, kept beside the player so that it is asked for once.
const CLIENT_FILE: &str = "client_id.txt";
/// The helper that makes the listener's app with them (see the file's own head), written beside the
/// player and run from there: it opens Spotify's developer page, fills in the form and, once the app is
/// there, writes its id into `CLIENT_FILE`.
const APP_HELPER: &str = include_str!("../assets/connect-app.ps1");
const APP_HELPER_FILE: &str = "connect-app.ps1";
/// The page with the two ways of making the app: by hand, step by step, or filled in by the helper.
const APP_STEPS: &str = include_str!("../assets/make-app.html");
const APP_STEPS_FILE: &str = "make-your-spotify-app.html";
/// While the player's program is missing its folder is looked into this often.
const LOOK_EVERY: Duration = Duration::from_secs(3);

#[derive(Default)]
struct Work {
    /// The login: under way, or how the last one failed.
    login: Option<Login>,
    /// What a finished step has to tell the listener.
    news: Vec<String>,
}

pub struct Connect {
    /// The station's sound: the own player these steps set up, and the Spotify app that serves until then.
    sound: Arc<Sound>,
    library: Arc<Library>,
    /// Holds the player (`bin`, `data`), the login file and the client id.
    folder: PathBuf,
    login_file: PathBuf,
    device: String,
    client: Option<String>,
    /// The app helper, while it runs.
    helper: Option<Child>,
    work: Arc<Mutex<Work>>,
    looked_at: Instant,
    /// `demo = yes`: everything is made out to be connected and no step does anything.
    demo: bool,
    log: fn(&str),
}

impl Connect {
    pub fn new(sound: Arc<Sound>, library: Arc<Library>, folder: PathBuf, login_file: PathBuf, device: String, demo: bool, log: fn(&str)) -> Connect {
        let client = std::fs::read_to_string(folder.join(CLIENT_FILE)).ok().and_then(|text| setup::client_id(&text));
        Connect { sound, library, folder, login_file, device, client, helper: None, work: Arc::default(), looked_at: Instant::now(), demo, log }
    }

    fn player(&self) -> Player {
        if self.demo {
            return Player::Ready;
        }
        match self.sound.link() {
            Link::Missing(_) => Player::Missing,
            Link::NeedsKey => Player::NeedsKey,
            Link::Starting => Player::Starting,
            Link::NeedsPairing => Player::NeedsPairing,
            Link::Ready => Player::Ready,
            Link::Down(_) => Player::Down,
        }
    }

    fn login(&self) -> Login {
        if self.demo {
            return Login::Connected("you".into());
        }
        let work = self.work.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).login.clone();
        match (work, self.library.user()) {
            (Some(Login::Waiting), _) => Login::Waiting,
            (_, Some(user)) if self.library.narrow() => Login::Older(user),
            (_, Some(user)) if !self.library.may_save() => Login::NoSaving(user),
            (_, Some(user)) => Login::Connected(user),
            (Some(failed), None) => failed,
            (None, None) if self.client.is_some() => Login::HasClient,
            (None, None) => Login::NoClient,
        }
    }

    /// Where the sound comes from, and how the own player and the library's login stand.
    pub fn stands(&self) -> (App, Player, Login) {
        (self.sound.from(), self.player(), self.login())
    }

    /// Something is missing that only the listener can bring: the settings are where they should look.
    /// A player that is starting, or a login under way, is no such thing; nor is anything while the
    /// station takes its sound from the Spotify app: Home says what plays, or to open the app.
    pub fn wants_the_listener(&self) -> bool {
        needs_the_listener(self.sound.from(), &self.player(), &self.login())
    }

    /// The two account rows of the Settings page. `take` names the button that takes a row.
    pub fn rows(&self, take: &str) -> [Row; 2] {
        let folder = self.folder.join("bin");
        let player = match self.sound.from() {
            App::NotUsed => setup::player_row(&self.player(), take, &self.device, &folder.display().to_string()),
            app => setup::app_row(&self.player(), app == App::Open, take),
        };
        [player, setup::library_row(&self.login(), take)]
    }
}

/// Whether the menu opens on the settings: with the sound coming from the own player (`app` not used),
/// when something of the account is missing that only the listener can bring.
fn needs_the_listener(app: App, player: &Player, login: &Login) -> bool {
    app == App::NotUsed && (matches!(player, Player::Missing | Player::NeedsKey | Player::NeedsPairing) || matches!(login, Login::NoClient | Login::HasClient | Login::Failed(_)))
}

impl Connect {
    /// Once a frame: what steps on other threads came to, to be told to the listener.
    pub fn frame(&mut self) -> Option<String> {
        if self.looked_at.elapsed() >= LOOK_EVERY {
            self.looked_at = Instant::now();
            if self.player() == Player::Missing {
                // The listener may have unpacked the player by now.
                self.sound.own().wake();
            }
            // The helper has the app's id: the login follows without another press.
            if self.client.is_none() && self.helper.is_some() {
                if let Some(id) = std::fs::read_to_string(self.folder.join(CLIENT_FILE)).ok().and_then(|text| setup::client_id(&text)) {
                    (self.log)("Spotify: settings: the app's id was read off the developer page; the login is opened");
                    self.client = Some(id);
                    self.helper = None;
                    return Some(self.log_in());
                }
            }
        }
        let mut work = self.work.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        (!work.news.is_empty()).then(|| work.news.remove(0))
    }

    /// The row numbered `row` (0 the player's, 1 the library's) was taken. Gives what to tell the listener.
    pub fn take(&mut self, row: usize) -> String {
        if self.demo {
            return "This is the demo: nothing to connect".to_string();
        }
        let copied = clipboard::text();
        let step = if row == 0 { setup::player_step(&self.player(), copied.as_deref()) } else { setup::library_step(&self.login(), copied.as_deref()) };
        (self.log)(&format!(
            "Spotify: settings: {} row taken: {}",
            if row == 0 { "the player's" } else { "the library's" },
            // Never what was copied: a key is among it.
            match &step {
                Step::Nothing(why) => why,
                Step::DownloadPlayer => "the player's download is opened",
                Step::OpenKeyPage => "the key page is opened",
                Step::TakeKey(_) => "a copied key is given to the player",
                Step::OpenAppPage => "the steps for making the app are opened",
                Step::FillAppForm => "the form of the developer page is filled in for them",
                Step::TakeClient(_) => "a copied client id is taken",
                Step::LogIn => "the login is opened",
            }
        ));
        match step {
            Step::Nothing(why) => why.to_string(),
            Step::DownloadPlayer => {
                let folder = self.folder.join("bin");
                let _ = std::fs::create_dir_all(&folder);
                let _ = Command::new("explorer").arg(&folder).spawn();
                open(setup::PLAYER_DOWNLOAD);
                "The download and the folder are open: unpack the player there".to_string()
            }
            Step::OpenKeyPage => {
                open(setup::KEY_PAGE);
                "The key page is open in your browser: copy your key there".to_string()
            }
            Step::TakeKey(key) => {
                // The key does not stay on the clipboard for the next paste.
                clipboard::clear();
                let (soloist, work) = (self.sound.own().clone(), self.work.clone());
                std::thread::spawn(move || {
                    let said = match soloist.save_key(&key) {
                        Ok(()) => "The key is saved: the player starts".to_string(),
                        Err(why) => format!("The key was not saved: {why}"),
                    };
                    work.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).news.push(said);
                });
                "The key is taken".to_string()
            }
            Step::OpenAppPage => {
                // Both files are put there now: the page names the helper, for whoever wants to read it first.
                let page = self.folder.join(APP_STEPS_FILE);
                let written = std::fs::create_dir_all(&self.folder).is_ok()
                    && std::fs::write(self.folder.join(APP_HELPER_FILE), APP_HELPER).is_ok()
                    && std::fs::write(&page, APP_STEPS.replace("{fill}", setup::FILL)).is_ok();
                if written {
                    open(&page.display().to_string());
                    "The steps are open in your browser: choose there, then press again".to_string()
                } else {
                    open(setup::APP_PAGE);
                    format!("Make an app on Spotify's developer page with the redirect address {}", webapi::REDIRECT)
                }
            }
            Step::FillAppForm => {
                clipboard::clear();
                if self.start_helper() {
                    "Your browser fills in the form for your app: tick the terms box there and press Save".to_string()
                } else {
                    "The form could not be filled in: do the steps of the page yourself".to_string()
                }
            }
            Step::TakeClient(id) => {
                let _ = std::fs::write(self.folder.join(CLIENT_FILE), &id);
                self.client = Some(id);
                self.log_in()
            }
            Step::LogIn => self.log_in(),
        }
    }

    /// Starts the app helper (anew, when it runs already: the listener asked again). False when it cannot
    /// be started: the page is then opened as it is, for making the app by hand.
    fn start_helper(&mut self) -> bool {
        if let Some(mut old) = self.helper.take() {
            let _ = old.kill();
            let _ = old.wait();
        }
        let script = self.folder.join(APP_HELPER_FILE);
        if std::fs::create_dir_all(&self.folder).is_err() || std::fs::write(&script, APP_HELPER).is_err() {
            return false;
        }
        let said = std::fs::File::create(self.folder.join("connect-app.log")).map(Stdio::from).unwrap_or_else(|_| Stdio::null());
        let started = Command::new("powershell.exe")
            .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-WindowStyle", "Hidden", "-File"])
            .arg(&script)
            .arg("-Out")
            .arg(self.folder.join(CLIENT_FILE))
            .stdin(Stdio::null())
            .stdout(said)
            .stderr(Stdio::null())
            .creation_flags(NO_WINDOW)
            .spawn();
        match started {
            Ok(child) => {
                self.helper = Some(child);
                true
            }
            Err(why) => {
                (self.log)(&format!("Spotify: settings: the app helper did not start: {why}"));
                false
            }
        }
    }

    fn log_in(&mut self) -> String {
        // A login made outside the game left no note of the app's id here: the login itself has it.
        let Some(client) = self.client.clone().or_else(|| self.library.client_id()) else {
            return "Copy your app's Client ID first".to_string();
        };
        let mut work = self.work.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if work.login == Some(Login::Waiting) {
            return "Go on in your browser: Continue to Spotify, then Agree".to_string();
        }
        work.login = Some(Login::Waiting);
        drop(work);
        let (work, library, file, log) = (self.work.clone(), self.library.clone(), self.login_file.clone(), self.log);
        std::thread::spawn(move || {
            let done = webapi::login(&client, &file, LOGIN_WAIT, open);
            let mut work = work.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            match done {
                Ok(user) => {
                    library.connect(&file);
                    work.login = None;
                    work.news.push(format!("The library of {user} is connected"));
                }
                Err(why) => {
                    log(&format!("Spotify: settings: the login did not work: {why}"));
                    work.login = Some(Login::Failed(short(&why)));
                    work.news.push("The login did not work".to_string());
                }
            }
        });
        "Your browser is open: press Continue to Spotify there, then Agree".to_string()
    }
}

/// Opens an address in the listener's browser.
fn open(address: &str) {
    let _ = Command::new("rundll32").args(["url.dll,FileProtocolHandler", address]).creation_flags(NO_WINDOW).spawn();
}

/// Why something failed, short enough for a row: its first sentence, without a full stop.
fn short(why: &str) -> String {
    let first = why.split(['.', ':', '\n']).next().unwrap_or(why).trim();
    let mut text: String = first.chars().take(70).collect();
    if let Some(letter) = text.get_mut(..1) {
        letter.make_ascii_uppercase();
    }
    if text.is_empty() { "Spotify did not answer".to_string() } else { text }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_menu_opens_on_the_settings_only_when_the_own_player_is_the_sound_and_lacks_something() {
        let (connected, none) = (Login::Connected("ada".into()), Login::NoClient);
        // The first day as it was: nothing set up and no Spotify app to play from.
        assert!(needs_the_listener(App::NotUsed, &Player::Missing, &none));
        assert!(needs_the_listener(App::NotUsed, &Player::Ready, &none) && needs_the_listener(App::NotUsed, &Player::NeedsPairing, &connected));
        assert!(!needs_the_listener(App::NotUsed, &Player::Ready, &connected) && !needs_the_listener(App::NotUsed, &Player::Starting, &Login::Waiting));
        assert!(!needs_the_listener(App::NotUsed, &Player::Ready, &Login::NoSaving("ada".into())));
        // The Spotify app is the sound: Home, whether the app plays or has to be opened first.
        for app in [App::Open, App::Closed] {
            assert!(!needs_the_listener(app, &Player::Missing, &none) && !needs_the_listener(app, &Player::NeedsKey, &Login::Failed("refused".into())));
        }
    }

    #[test]
    fn a_failure_is_said_in_a_few_words() {
        assert_eq!(short("the port is taken: another login waits. Close it"), "The port is taken");
        assert_eq!(short(""), "Spotify did not answer");
        assert_eq!(short(&"x".repeat(200)).len(), 70);
    }
}
