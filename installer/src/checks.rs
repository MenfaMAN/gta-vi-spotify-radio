//! Looks at a game folder and says, in plain lines, what is there and what to do next.

use crate::{
    hash::HashCache,
    ini,
    install::Fail,
    loader::{self, InTheWay},
    manifest,
    names::*,
    payload::Payload,
    runners::{self, Engine},
};
use std::{
    cmp::Ordering,
    fs,
    path::{Path, PathBuf},
};

/// How a line of the list is marked.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mark {
    /// A tick: as it should be.
    Ok,
    /// A cross: this must be put right before the mod can be installed or can work.
    Bad,
    /// A dot: good to know, nothing to put right by hand.
    Note,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Check {
    pub mark: Mark,
    pub text: String,
}

/// The word on the main button.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    Install,
    Update,
    Reinstall,
}

impl Action {
    pub fn word(self) -> &'static str {
        match self {
            Action::Install => "Install",
            Action::Update => "Update",
            Action::Reinstall => "Reinstall",
        }
    }
}

/// The loader's settings file.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum IniState {
    Fine,
    Missing,
    NeedsChange,
}

/// The loader as found in the game folder.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Loader {
    /// Which of its two files are not there.
    pub missing: Vec<&'static str>,
    /// The bundle it is from, when its core is known or a list beside it says so.
    pub version: Option<String>,
    /// It is not whole, and what is there belongs to another loader.
    pub in_the_way: Option<InTheWay>,
    /// There is none here, and Vice Mods VI keeps one of its own in the game's files (its version).
    pub vice_mods: Option<String>,
}

impl Loader {
    pub fn present(&self) -> bool {
        self.missing.is_empty()
    }

    /// Whether the wanted loader may be fetched into this folder.
    pub fn can_fetch(&self) -> bool {
        !self.present() && self.in_the_way.is_none()
    }
}

/// The mod as found in the game folder.
#[derive(Clone, Debug, PartialEq)]
pub struct Installed {
    pub version: Option<String>,
    /// The SHA-256 of the plugin file that is there.
    pub plugin: Option<String>,
    /// The plugin file is on the list and is no longer the file that was installed.
    pub changed: bool,
}

/// The plugin this program carries.
#[derive(Clone, Debug, PartialEq)]
pub struct Inside {
    pub version: String,
    pub plugin: String,
}

impl Inside {
    pub fn of(payload: &Payload) -> Option<Inside> {
        Some(Inside { version: payload.version.to_string(), plugin: payload.plugin_hash()? })
    }
}

/// Everything the window and the commands need to know about a folder.
#[derive(Clone, Debug, PartialEq)]
pub struct State {
    pub folder: Option<PathBuf>,
    /// The program the game runs in, when the folder has one.
    pub engine: Option<Engine>,
    /// The folder has none because it is one Vice Mods VI looks after.
    pub vice_mods: bool,
    /// That program runs right now, from this folder.
    pub running: bool,
    pub loader: Loader,
    pub ini: IniState,
    pub installed: Option<Installed>,
    /// The disclaimer was accepted at an earlier install into this folder.
    pub accepted: bool,
    /// Our tools placed something here that Remove can take out.
    pub listed: bool,
    pub inside: Option<Inside>,
}

/// Which of two versions like "0.1.4" is the later one.
pub fn compare(one: &str, other: &str) -> Ordering {
    let numbers = |version: &str| -> Vec<u64> { version.split(|letter: char| !letter.is_ascii_digit()).filter_map(|part| part.parse().ok()).collect() };
    numbers(one).cmp(&numbers(other))
}

/// The version an unpacked zip names in the first line of its INSTALL.txt.
fn version_in_install_txt(app: &Path) -> Option<String> {
    let text = fs::read_to_string(app.join(INSTALL_TXT)).ok()?;
    let line = text.lines().next()?.trim();
    let word = line.strip_prefix(TITLE).or_else(|| line.strip_prefix(FORMER_TITLE))?.trim();
    word.chars().next().filter(char::is_ascii_digit).map(|_| word.to_string())
}

fn look_at_loader(app: &Path, engine: Engine, hashes: &mut HashCache) -> Loader {
    let missing: Vec<&'static str> = LOADER_FILES.into_iter().filter(|name| !app.join(name).is_file()).collect();
    if missing.is_empty() {
        return Loader { version: loader::version_in(app, hashes), ..Loader::default() };
    }
    Loader { missing, version: None, in_the_way: loader::in_the_way(app, hashes), vice_mods: runners::vice_mods_loader(app, engine) }
}

fn look_at_ini(app: &Path) -> IniState {
    match fs::read(app.join(VISE_INI)) {
        Err(_) => IniState::Missing,
        Ok(bytes) if ini::settings_ok(&ini::decode(&bytes).0) => IniState::Fine,
        Ok(_) => IniState::NeedsChange,
    }
}

impl State {
    /// Looks at the folder. `running`: whether its engine runs right now.
    pub fn look(folder: Option<&Path>, running: bool, inside: Option<&Inside>, hashes: &mut HashCache) -> State {
        let mut state = State {
            folder: folder.map(Path::to_path_buf),
            engine: None,
            vice_mods: folder.is_some_and(runners::is_vice_mods),
            running,
            loader: Loader { missing: LOADER_FILES.to_vec(), ..Loader::default() },
            ini: IniState::Missing,
            installed: None,
            accepted: false,
            listed: false,
            inside: inside.cloned(),
        };
        let Some((app, engine)) = folder.and_then(|app| Some((app, runners::engine_in(app)?))) else { return state };
        state.engine = Some(engine);
        state.vice_mods = false;
        state.loader = look_at_loader(app, engine, hashes);
        state.ini = look_at_ini(app);
        let list = manifest::read(app).ok().flatten();
        state.accepted = list.as_ref().is_some_and(|list| list.accepted);
        state.listed = list.as_ref().is_some_and(|list| !list.files.is_empty());
        if app.join(PLUGIN).is_file() {
            let plugin = hashes.of(&app.join(PLUGIN));
            let entry = list.as_ref().and_then(|list| list.entry(PLUGIN));
            let noted = list.as_ref().filter(|_| entry.is_some()).and_then(|list| list.version.clone());
            state.installed = Some(Installed {
                version: noted.or_else(|| version_in_install_txt(app)),
                changed: entry.is_some_and(|entry| Some(&entry.sha256) != plugin.as_ref()),
                plugin,
            });
        }
        state
    }

    pub fn game(&self) -> bool {
        self.engine.is_some()
    }

    /// What the main button would do.
    pub fn action(&self) -> Action {
        let (Some(installed), Some(inside)) = (&self.installed, &self.inside) else {
            return if self.installed.is_some() { Action::Reinstall } else { Action::Install };
        };
        if installed.plugin.as_deref() == Some(inside.plugin.as_str()) {
            return Action::Reinstall;
        }
        match &installed.version {
            Some(version) if compare(&inside.version, version) != Ordering::Greater => Action::Reinstall,
            _ => Action::Update,
        }
    }

    /// What stands in the way of installing, if anything.
    pub fn blocker(&self) -> Option<Fail> {
        if !self.game() {
            Some(if self.vice_mods { Fail::ViceMods } else { Fail::NoGame })
        } else if self.inside.is_none() {
            Some(Fail::NoPayload)
        } else if self.running {
            Some(Fail::Running)
        } else if !self.loader.present() {
            Some(self.loader.in_the_way.clone().map(Fail::OtherLoader).unwrap_or(Fail::NoLoader))
        } else {
            None
        }
    }

    /// Whether the disclaimer has to be shown and ticked before the main button installs.
    pub fn needs_disclaimer(&self) -> bool {
        !self.accepted
    }

    /// Whether there is anything Remove could take out.
    pub fn can_remove(&self) -> bool {
        self.game() && (self.installed.is_some() || self.listed)
    }

    /// Whether the mod is in place and nothing stands in the way of playing with it.
    pub fn ready(&self) -> bool {
        self.game() && self.loader.present() && self.ini == IniState::Fine && self.installed.is_some()
    }

    /// One sentence that says what to do next.
    pub fn next_step(&self) -> String {
        let action = self.action();
        if self.folder.is_none() {
            return "Choose the folder of the program you start the game with.".into();
        }
        if self.ready() && action == Action::Reinstall {
            let first = if self.running { "In the game" } else { "Start the game" };
            return format!("All set. {first}, get in a car, hold the radio button and go to the Spotify tile.");
        }
        if let Some(fail) = self.blocker() {
            return match fail {
                Fail::Running => "Close the game, then come back to this window.".into(),
                Fail::NoLoader => format!("Press Get the loader, then {}.", action.word()),
                other => other.sentence(),
            };
        }
        match (&self.installed, action) {
            (None, _) => "Everything is ready. Press Install.".into(),
            (Some(_), Action::Update) => format!("Press Update to get version {}.", self.inside.as_ref().map(|inside| inside.version.as_str()).unwrap_or_default()),
            _ => "Press Reinstall to put the vise.ini settings right.".into(),
        }
    }

    /// The lines of the list, always six, in the same order.
    pub fn checks(&self) -> Vec<Check> {
        vec![self.folder_line(), self.running_line(), self.loader_line(), self.ini_line(), self.installed_line(), self.inside_line()]
    }

    fn folder_line(&self) -> Check {
        match (&self.folder, &self.engine) {
            (None, _) => line(Mark::Bad, "No folder is chosen yet."),
            (_, None) => line(Mark::Bad, &format!("None of these is in this folder or near it: {}.", runners::NAMES)),
            (_, Some(engine)) => line(Mark::Ok, &format!("{} is in this folder ({}).", engine.name(), engine.exe)),
        }
    }

    fn running_line(&self) -> Check {
        if !self.game() {
            line(Mark::Note, "Whether the game is closed: looked at once the folder is known.")
        } else if self.running {
            line(Mark::Bad, "The game is running from this folder. Close it before anything is changed.")
        } else {
            line(Mark::Ok, "The game is closed.")
        }
    }

    fn loader_line(&self) -> Check {
        if !self.game() {
            return line(Mark::Note, "The VISE loader: looked for once the folder is known.");
        }
        let missing = self.loader.missing.join(", ");
        match (&self.loader.version, &self.loader.in_the_way, &self.loader.vice_mods) {
            (Some(version), ..) if version == loader::VERSION => line(Mark::Ok, &format!("The VISE loader is here (bundle {version}).")),
            (Some(version), ..) => line(Mark::Note, &format!("The VISE loader {version} is here and stays as it is. The mod was tried with {}.", loader::VERSION)),
            _ if self.loader.present() => line(Mark::Note, &format!("A VISE loader of an unknown version is here and stays as it is. The mod was tried with {}.", loader::VERSION)),
            (_, Some(_), _) => line(Mark::Bad, &format!("The VISE loader here is not whole ({missing} is missing).")),
            (_, _, Some(version)) => line(Mark::Bad, &format!("The VISE loader is missing here. Vice Mods VI has its own ({version}), which stays as it is: if you play through that app, add {TITLE} there instead.")),
            _ => line(Mark::Bad, &format!("The VISE loader is missing ({missing}).")),
        }
    }

    fn ini_line(&self) -> Check {
        if !self.game() || !self.loader.present() {
            return line(Mark::Note, "vise.ini: set when the loader is there.");
        }
        match self.ini {
            IniState::Fine => line(Mark::Ok, "vise.ini keeps the game's frame generation on."),
            IniState::Missing => line(Mark::Note, &format!("vise.ini is missing. {} writes it.", self.action().word())),
            IniState::NeedsChange => line(Mark::Note, &format!("vise.ini needs two settings to keep frame generation on. {} sets them.", self.action().word())),
        }
    }

    fn installed_line(&self) -> Check {
        match &self.installed {
            None => line(Mark::Note, &format!("{TITLE} is not installed yet.")),
            Some(Installed { changed: true, .. }) => line(Mark::Note, &format!("{TITLE} is installed, but its plugin file was changed since.")),
            Some(Installed { version: Some(version), .. }) => line(Mark::Ok, &format!("{TITLE} {version} is installed.")),
            Some(_) => line(Mark::Ok, &format!("{TITLE} is installed. Its version is not known.")),
        }
    }

    fn inside_line(&self) -> Check {
        let Some(inside) = &self.inside else {
            return line(Mark::Bad, "There is no plugin inside this installer.");
        };
        let version = &inside.version;
        let Some(installed) = &self.installed else {
            return line(Mark::Ok, &format!("This installer carries version {version}."));
        };
        if installed.plugin.as_deref() == Some(inside.plugin.as_str()) {
            return line(Mark::Ok, &format!("This installer carries the same version, {version}."));
        }
        match installed.version.as_deref().map(|there| compare(version, there)) {
            Some(Ordering::Less) => line(Mark::Note, &format!("This installer carries an older version, {version}.")),
            Some(Ordering::Equal) => line(Mark::Note, &format!("This installer carries another build of version {version}.")),
            _ => line(Mark::Ok, &format!("This installer carries a newer version, {version}.")),
        }
    }
}

fn line(mark: Mark, text: &str) -> Check {
    Check { mark, text: text.to_string() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::install::{install, no_game, remove};
    use crate::testing::{stamp, with_payload, Folder};

    fn look(folder: &Folder, running: bool, version: Option<&str>) -> State {
        let mut hashes = HashCache::default();
        match version {
            Some(version) => with_payload(version, |payload| State::look(Some(folder.root()), running, Inside::of(payload).as_ref(), &mut hashes)),
            None => State::look(Some(folder.root()), running, None, &mut hashes),
        }
    }

    fn marks(state: &State) -> Vec<Mark> {
        state.checks().iter().map(|check| check.mark).collect()
    }

    #[test]
    fn versions_compare_by_their_numbers() {
        assert_eq!(compare("0.1.10", "0.1.9"), Ordering::Greater);
        assert_eq!(compare("0.1.4", "0.1.4"), Ordering::Equal);
        assert_eq!(compare("0.1.4", "v0.2"), Ordering::Less);
        assert_eq!(compare("1.0", "1.0.1"), Ordering::Less);
    }

    #[test]
    fn no_folder_and_a_wrong_folder() {
        let mut hashes = HashCache::default();
        let none = State::look(None, false, None, &mut hashes);
        assert_eq!(none.checks().len(), 6);
        assert_eq!(none.checks()[0].text, "No folder is chosen yet.");
        assert!(none.next_step().starts_with("Choose the folder of the program you start the game with"));
        let empty = Folder::new("checks-empty");
        let wrong = look(&empty, false, Some("1.0.0"));
        assert_eq!(wrong.checks()[0], line(Mark::Bad, "None of these is in this folder or near it: vodka.exe, larp.exe, clancy.exe, tequila.exe, victory-amd.exe."));
        assert_eq!(wrong.blocker(), Some(Fail::NoGame));
        assert!(!wrong.can_remove());
    }

    #[test]
    fn a_fresh_game_folder_without_the_loader() {
        let folder = Folder::game("checks-fresh");
        let state = look(&folder, false, Some("1.0.0"));
        assert_eq!(marks(&state), [Mark::Ok, Mark::Ok, Mark::Bad, Mark::Note, Mark::Note, Mark::Ok]);
        assert_eq!(state.checks()[2].text, "The VISE loader is missing (xinput1_4.dll, vise_core.dll).");
        assert_eq!(state.blocker(), Some(Fail::NoLoader));
        assert_eq!(state.next_step(), "Press Get the loader, then Install.");
        assert_eq!(state.action(), Action::Install);
        assert!(state.needs_disclaimer());
    }

    #[test]
    fn ready_to_install_then_installed_then_an_update() {
        let folder = Folder::with_loader("checks-flow");
        let state = look(&folder, false, Some("1.0.0"));
        assert_eq!(marks(&state), [Mark::Ok, Mark::Ok, Mark::Note, Mark::Note, Mark::Note, Mark::Ok]);
        assert_eq!(state.blocker(), None);
        assert_eq!(state.next_step(), "Everything is ready. Press Install.");
        assert!(!state.ready());

        with_payload("1.0.0", |payload| install(folder.root(), payload, true, false, &stamp(0))).expect("installs");
        let state = look(&folder, false, Some("1.0.0"));
        assert_eq!(marks(&state), [Mark::Ok, Mark::Ok, Mark::Note, Mark::Ok, Mark::Ok, Mark::Ok]);
        assert_eq!(state.action(), Action::Reinstall);
        assert_eq!(state.checks()[4].text, "AuxVI 1.0.0 is installed.");
        assert_eq!(state.checks()[5].text, "This installer carries the same version, 1.0.0.");
        assert!(state.next_step().starts_with("All set. Start the game"));
        assert!(state.ready() && state.can_remove() && !state.needs_disclaimer());

        let newer = look(&folder, false, Some("1.1.0"));
        assert_eq!(newer.action(), Action::Update);
        assert_eq!(newer.checks()[5].text, "This installer carries a newer version, 1.1.0.");
        assert_eq!(newer.next_step(), "Press Update to get version 1.1.0.");
        let older = look(&folder, false, Some("0.9.0"));
        assert_eq!(older.action(), Action::Reinstall);
        assert_eq!(older.checks()[5].mark, Mark::Note);

        remove(folder.root(), false, false).expect("removes");
        let state = look(&folder, false, Some("1.0.0"));
        assert_eq!(state.action(), Action::Install);
        assert!(!state.can_remove());
    }

    #[test]
    fn a_running_game_blocks_and_is_said_first() {
        let folder = Folder::with_loader("checks-running");
        let state = look(&folder, true, Some("1.0.0"));
        assert_eq!(state.checks()[1].mark, Mark::Bad);
        assert_eq!(state.blocker(), Some(Fail::Running));
        assert_eq!(state.next_step(), "Close the game, then come back to this window.");
        with_payload("1.0.0", |payload| install(folder.root(), payload, true, false, &stamp(0))).expect("installs");
        let playing = look(&folder, true, Some("1.0.0"));
        assert_eq!(playing.next_step(), "All set. In the game, get in a car, hold the radio button and go to the Spotify tile.");
    }

    #[test]
    fn an_installer_without_a_plugin_says_so() {
        let folder = Folder::with_loader("checks-empty-installer");
        let state = look(&folder, false, None);
        assert_eq!(state.checks()[5], line(Mark::Bad, "There is no plugin inside this installer."));
        assert_eq!(state.blocker(), Some(Fail::NoPayload));
        assert!(state.next_step().contains("no plugin inside this installer"));
    }

    #[test]
    fn a_zip_unpacked_by_hand_is_seen_with_its_version() {
        let folder = Folder::with_loader("checks-zip");
        with_payload("0.9.0", |payload| {
            for (name, bytes) in payload.files {
                folder.put(name, bytes);
            }
        });
        let state = look(&folder, false, Some("1.0.0"));
        assert_eq!(state.installed.as_ref().and_then(|installed| installed.version.as_deref()), Some("0.9.0"));
        assert_eq!(state.action(), Action::Update);
        assert!(state.can_remove());
        assert!(state.needs_disclaimer());
    }

    #[test]
    fn the_known_loader_is_named_by_its_bundle() {
        let folder = Folder::with_loader("checks-loader");
        let state = look(&folder, false, Some("1.0.0"));
        assert!(state.checks()[2].text.starts_with("A VISE loader of an unknown version is here and stays as it is."));
        folder.put(loader::LIST, br#"{"version": "0.9.10"}"#);
        let state = look(&folder, false, Some("1.0.0"));
        assert_eq!(state.checks()[2], line(Mark::Note, "The VISE loader 0.9.10 is here and stays as it is. The mod was tried with 0.9.5."));
        assert_eq!(state.blocker(), None);
        let known = Loader { version: Some("0.9.5".into()), ..Loader::default() };
        let state = State { loader: known, ..state };
        assert_eq!(state.checks()[2], line(Mark::Ok, "The VISE loader is here (bundle 0.9.5)."));
    }

    #[test]
    fn a_loader_that_is_switched_off_is_not_fetched_over() {
        let folder = Folder::game("checks-off");
        folder.put("vise_core.dll", b"their core");
        folder.put("xinput1_4.dll.off", b"their loader");
        let state = look(&folder, false, Some("1.0.0"));
        assert!(!state.loader.can_fetch());
        assert_eq!(state.checks()[2], line(Mark::Bad, "The VISE loader here is not whole (xinput1_4.dll is missing)."));
        assert_eq!(state.blocker(), Some(Fail::OtherLoader(InTheWay::SwitchedOff)));
        assert!(state.next_step().starts_with("Mods are switched off here"));
    }

    #[test]
    fn each_runner_is_said_by_its_name() {
        for layout in crate::testing::LAYOUTS {
            let root = Folder::layout("checks-names", &layout);
            let state = State::look(Some(&root.path(layout.engine)), false, None, &mut HashCache::default());
            let text = &state.checks()[0].text;
            assert!(text.starts_with(&format!("{} is in this folder (", layout.name)), "{text}");
        }
    }

    #[test]
    fn vice_mods_vi_is_told_apart_and_left_alone() {
        let folder = Folder::game("checks-vice-mods");
        folder.put("game/vicemods/plugins/vicemods/vise-menu/vise/vise_core.dll", b"theirs");
        let game = folder.path("game").display().to_string().replace('\\', "/");
        folder.put("launcher-config.json", format!(r#"{{"paths": {{"gameDir": "{game}"}}}}"#).as_bytes());
        let state = look(&folder, false, Some("1.0.0"));
        assert!(state.checks()[2].text.contains("Vice Mods VI has its own (version not known)"));
        assert!(state.loader.can_fetch());
        let theirs = State::look(Some(&folder.path("game")), false, None, &mut HashCache::default());
        assert_eq!(theirs.blocker(), Some(Fail::ViceMods));
        assert_eq!(no_game(&folder.path("game")), Fail::ViceMods);
    }

    #[test]
    fn a_changed_plugin_file_is_noticed() {
        let folder = Folder::with_loader("checks-changed");
        with_payload("1.0.0", |payload| install(folder.root(), payload, true, false, &stamp(0))).expect("installs");
        folder.put(PLUGIN, b"something else");
        let state = look(&folder, false, Some("1.0.0"));
        assert!(state.checks()[4].text.contains("was changed since"));
        assert_eq!(state.checks()[5].text, "This installer carries another build of version 1.0.0.");
    }
}
