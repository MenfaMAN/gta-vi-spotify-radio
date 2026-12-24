//! Puts the mod into a game folder and takes it out again.
//!
//! The game folder is the one that has the engine. Everything put in place is written to the list there (see manifest.rs). A file
//! that is replaced is copied to `plugins/spotify_radio/backup/<time>/` first. Removing takes out
//! what the list names and nothing else.

use crate::{
    hash::{self, HashCache},
    ini,
    loader::{self, InTheWay},
    manifest::{self, same, Entry, IniChange, Manifest},
    names::*,
    payload::Payload,
    runners::{self, Kind as Runner},
    zip::Archive,
};
use std::{
    fs, io,
    path::{Path, PathBuf},
};

/// Why nothing was done.
#[derive(Clone, Debug, PartialEq)]
pub enum Fail {
    NoGame,
    /// The folder is one Vice Mods VI looks after, with a loader of its own.
    ViceMods,
    Running,
    NoPayload,
    NotAccepted,
    NoLoader,
    /// Another loader is there and not whole.
    OtherLoader(InTheWay),
    Download(String),
    Files(String),
}

impl Fail {
    /// What the program ends with when this stopped a command.
    pub fn code(&self) -> i32 {
        match self {
            Fail::Running => 3,
            Fail::NoGame | Fail::ViceMods => 4,
            Fail::NoPayload => 5,
            Fail::NotAccepted => 6,
            Fail::NoLoader | Fail::OtherLoader(_) => 7,
            Fail::Download(_) => 8,
            Fail::Files(_) => 9,
        }
    }

    /// What to tell the person, with what to do about it.
    pub fn sentence(&self) -> String {
        match self {
            Fail::NoGame => "No program that starts the game was found here. Choose the folder of the program you start the game with.".into(),
            Fail::ViceMods => "This folder is looked after by Vice Mods VI, which has a VISE loader of its own. Nothing was changed: add AuxVI in that app.".into(),
            Fail::Running => "The game is running. Close it and try again. Nothing was changed.".into(),
            Fail::NoPayload => "There is no plugin inside this installer. Get the full installer, or use the zip.".into(),
            Fail::NotAccepted => "Nothing was installed. Read the disclaimer and accept it first.".into(),
            Fail::NoLoader => "The VISE loader is missing. Get the loader first, then install.".into(),
            Fail::OtherLoader(what) => what.sentence(),
            Fail::Download(text) | Fail::Files(text) => text.clone(),
        }
    }
}

/// The moment of an install: the name of its backup folder and the time for the list.
#[derive(Clone, Debug)]
pub struct Stamp {
    pub folder: String,
    pub human: String,
}

impl Stamp {
    pub fn of(year: u16, month: u16, day: u16, hour: u16, minute: u16, second: u16) -> Stamp {
        Stamp {
            folder: format!("{year:04}{month:02}{day:02}-{hour:02}{minute:02}{second:02}"),
            human: format!("{year:04}-{month:02}-{day:02} {hour:02}:{minute:02}:{second:02}"),
        }
    }
}

/// What was done, line by line, for the person who wants to know.
#[derive(Debug, Default)]
pub struct Done {
    pub lines: Vec<String>,
}

pub fn has_game(app: &Path) -> bool {
    runners::engine_in(app).is_some()
}

/// What to say when a folder has no engine.
pub fn no_game(app: &Path) -> Fail {
    if runners::is_vice_mods(app) {
        Fail::ViceMods
    } else {
        Fail::NoGame
    }
}

pub fn has_loader(app: &Path) -> bool {
    LOADER_FILES.iter().all(|name| app.join(name).is_file())
}

/// The full path of a place given from the game folder. Nothing for a place that would lead
/// out of the game folder: such a line in a list is never followed.
pub fn inside(app: &Path, place: &str) -> Option<PathBuf> {
    if place.is_empty() || place.contains(':') || place.starts_with(['/', '\\']) {
        return None;
    }
    let mut path = app.to_path_buf();
    for part in place.split(['/', '\\']) {
        if part.is_empty() || part == "." || part == ".." {
            return None;
        }
        path.push(part);
    }
    Some(path)
}

/// What a listed file is to the person.
#[derive(PartialEq)]
enum Kind {
    /// The plugin and its text files.
    Mod,
    /// The plugin's settings file: kept unless the person asks otherwise.
    Settings,
    /// The loader's files and anything else our tools placed.
    Other,
}

fn kind(place: &str) -> Kind {
    let place = place.replace('\\', "/").to_ascii_lowercase();
    if place == PLUGIN_INI {
        Kind::Settings
    } else if place == PLUGIN || place.starts_with("plugins/spotify_radio/") {
        Kind::Mod
    } else {
        Kind::Other
    }
}

fn told(what: &str, path: &Path, error: io::Error) -> Fail {
    Fail::Files(format!("Could not {what} {}: {error}. Check that the folder can be written to, then try again.", path.display()))
}

fn read_list(app: &Path) -> Result<Option<Manifest>, Fail> {
    manifest::read(app).map_err(|error| {
        Fail::Files(format!(
            "The list of installed files ({}) cannot be read: {error}. Move that file away, then try again.",
            app.join(MANIFEST).display()
        ))
    })
}

fn write_list(app: &Path, list: &mut Manifest) -> Result<(), Fail> {
    note_folders(app, MANIFEST, list);
    manifest::write(app, list)
        .map_err(|error| Fail::Files(format!("Could not write the list of installed files: {error}. Check that the folder can be written to, then try again.")))
}

/// Writes a file under a spare name first and then moves it into place, so that a full disk
/// does not leave half a file. Folders that had to be made are noted in the list.
fn write_file(app: &Path, place: &str, bytes: &[u8], list: &mut Manifest) -> Result<(), Fail> {
    let path = inside(app, place).ok_or_else(|| Fail::Files(format!("{place} is not a place inside the game folder.")))?;
    note_folders(app, place, list);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|error| told("make the folder", parent, error))?;
    }
    let spare = path.with_file_name(format!("{}.new", path.file_name().unwrap_or_default().to_string_lossy()));
    fs::write(&spare, bytes).map_err(|error| told("write", &spare, error))?;
    fs::rename(&spare, &path).map_err(|error| {
        let _ = fs::remove_file(&spare);
        told("replace", &path, error)
    })
}

/// Notes in the list the folders on the way to a place that are not there yet, so that they can
/// be taken away again. The mod's own folder is not noted: it goes whenever it is empty.
fn note_folders(app: &Path, place: &str, list: &mut Manifest) {
    let parts: Vec<&str> = place.split(['/', '\\']).collect();
    for depth in 1..parts.len() {
        let folder = parts[..depth].join("/");
        let own = same(&folder, OWN_FOLDER) || folder.to_ascii_lowercase().starts_with("plugins/spotify_radio/");
        if !own && !app.join(&folder).is_dir() {
            list.note_folder(&folder);
        }
    }
}

/// Copies a file of the game folder into the backup folder of this install. Gives the copy's place.
fn copy_aside(app: &Path, place: &str, stamp: &Stamp, list: &mut Manifest) -> Result<String, Fail> {
    let kept = format!("{BACKUP}/{}/{}", stamp.folder, place.replace('\\', "/"));
    note_folders(app, &kept, list);
    let (from, to) = (app.join(place), app.join(&kept));
    if let Some(parent) = to.parent() {
        fs::create_dir_all(parent).map_err(|error| told("make the folder", parent, error))?;
    }
    fs::copy(&from, &to).map_err(|error| told("keep a copy of", &from, error))?;
    Ok(kept)
}

/// How a file is put in place.
#[derive(Clone, Copy)]
struct How {
    /// Put the replaced file back when the mod is removed. Not for the mod's own files: an
    /// older copy of the mod is not something to go back to.
    restore: bool,
    /// List a file that is there already with the same bytes. Yes for the mod's own files, no
    /// for the loader's: the person's own loader stays theirs.
    adopt: bool,
}

/// Puts one file in place and lists it. A file that is there and is not ours is copied aside first.
fn place(app: &Path, place: &str, bytes: &[u8], old: Option<&Manifest>, list: &mut Manifest, stamp: &Stamp, how: How, done: &mut Done) -> Result<(), Fail> {
    let target = inside(app, place).ok_or_else(|| Fail::Files(format!("{place} is not a place inside the game folder.")))?;
    let new_hash = hash::sha256_hex(bytes);
    let known = old.and_then(|list| list.entry(place)).cloned();
    let mut backup = known.as_ref().and_then(|entry| entry.backup.clone());
    if target.is_file() {
        let there = hash::file_sha256(&target).map_err(|error| told("read", &target, error))?;
        let ours = known.as_ref().is_some_and(|entry| entry.sha256 == there);
        if known.is_none() && there == new_hash && !how.adopt {
            return Ok(());
        }
        if !ours && there != new_hash {
            let kept = copy_aside(app, place, stamp, list)?;
            done.lines.push(format!("{place} was there already. A copy is kept in {kept}."));
            if how.restore && known.is_none() {
                backup = Some(kept);
            }
        }
    }
    write_file(app, place, bytes, list)?;
    list.set(Entry { path: place.to_string(), sha256: new_hash, backup });
    Ok(())
}

/// Makes sure vise.ini carries the two settings that keep frame generation on. A file of the
/// person's own is changed in place, with a copy of the old one kept. A missing file is written.
fn fix_vise_ini(app: &Path, list: &mut Manifest, stamp: &Stamp, done: &mut Done) -> Result<(), Fail> {
    let path = app.join(VISE_INI);
    if !path.is_file() {
        write_file(app, VISE_INI, loader::VISE_INI.as_bytes(), list)?;
        list.set(Entry { path: VISE_INI.into(), sha256: hash::sha256_hex(loader::VISE_INI.as_bytes()), backup: None });
        done.lines.push("vise.ini was missing and was written.".into());
        return Ok(());
    }
    let bytes = fs::read(&path).map_err(|error| told("read", &path, error))?;
    let (text, single_bytes) = ini::decode(&bytes);
    if ini::settings_ok(&text) {
        return Ok(());
    }
    if bytes.contains(&0) {
        return Err(Fail::Files(
            "vise.ini is saved in a form this program cannot change. Open it and put these two lines under [vise] yourself: enable_overlay = false and frame_gen_compat = safe. Then try again.".into(),
        ));
    }
    let was_drawing = ini::value(&text, ini::SECTION, "enable_overlay").is_none_or(|value| !value.eq_ignore_ascii_case("false"));
    let kept = copy_aside(app, VISE_INI, stamp, list)?;
    let mut changed = text.clone();
    let mut was = Vec::new();
    for (key, wanted) in ini::WANTED {
        was.push((key.to_string(), ini::value(&text, ini::SECTION, key)));
        changed = ini::set(&changed, ini::SECTION, key, Some(wanted));
    }
    let bytes = ini::encode(&changed, single_bytes);
    write_file(app, VISE_INI, &bytes, list)?;
    let after = hash::sha256_hex(&bytes);
    if list.entry(VISE_INI).is_some() {
        list.set(Entry { path: VISE_INI.into(), sha256: after, backup: list.entry(VISE_INI).and_then(|entry| entry.backup.clone()) });
    } else {
        let first = list.vise_ini.take();
        list.vise_ini = Some(match first {
            Some(first) => IniChange { after, ..first },
            None => IniChange { backup: kept.clone(), after, was },
        });
    }
    done.lines.push(format!("vise.ini now keeps frame generation on. The old file is kept in {kept}."));
    if was_drawing && drawing_plugins(app) {
        done.lines.push("Other mods that draw with ViceHook's overlay stay hidden with these settings. Removing AuxVI brings the old ones back.".into());
    }
    Ok(())
}

/// Installs the payload, or puts it in the place of the version that is there.
pub fn install(app: &Path, payload: &Payload, accepted: bool, running: bool, stamp: &Stamp) -> Result<Done, Fail> {
    if !has_game(app) {
        return Err(no_game(app));
    }
    if payload.is_empty() {
        return Err(Fail::NoPayload);
    }
    if running {
        return Err(Fail::Running);
    }
    let old = read_list(app)?;
    if !accepted && !old.as_ref().is_some_and(|list| list.accepted) {
        return Err(Fail::NotAccepted);
    }
    if !has_loader(app) {
        return Err(Fail::NoLoader);
    }
    let mut list = old.clone().unwrap_or_else(|| Manifest::new(app));
    let mut done = Done::default();
    let outcome = put_payload(app, payload, old.as_ref(), &mut list, stamp, &mut done);
    list.app = app.display().to_string();
    list.at = stamp.human.clone();
    if outcome.is_ok() {
        list.version = Some(payload.version.to_string());
        list.accepted = true;
    }
    // Also after a failure: what did get placed must be on the list, so that it can be removed.
    let written = write_list(app, &mut list);
    outcome?;
    written?;
    done.lines.push(format!("{TITLE} {} is installed.", payload.version));
    Ok(done)
}

fn put_payload(app: &Path, payload: &Payload, old: Option<&Manifest>, list: &mut Manifest, stamp: &Stamp, done: &mut Done) -> Result<(), Fail> {
    let how = How { restore: false, adopt: true };
    for (name, bytes) in payload.files {
        place(app, name, bytes, old, list, stamp, how, done)?;
    }
    // A text file of an older version that the new one no longer has.
    let gone: Vec<String> = list.files.iter().filter(|entry| kind(&entry.path) == Kind::Mod && payload.file(&entry.path).is_none()).map(|entry| entry.path.clone()).collect();
    for name in gone {
        if let Some(path) = inside(app, &name) {
            delete(&path)?;
        }
        list.forget(&name);
    }
    fix_vise_ini(app, list, stamp, done)
}

/// Whether the loader that is there stays as it is: any whole one that is not the wanted bundle.
/// It is newer, or the runner's own, or the person's choice.
pub fn loader_that_stays(app: &Path) -> Option<Done> {
    let version = loader::version_in(app, &mut HashCache::default());
    if !has_loader(app) || version.as_deref() == Some(loader::VERSION) {
        return None;
    }
    let version = version.map(|version| format!(" {version}")).unwrap_or_default();
    Some(Done { lines: vec![format!("A VISE loader{version} is here already and was left as it is.")] })
}

/// The files of the bundle this folder gets: from where in the bundle, and to where.
fn loader_files(app: &Path, old: Option<&Manifest>, done: &mut Done) -> Vec<(&'static str, &'static str)> {
    let runner = runners::engine_in(app).map(|engine| engine.kind);
    let mut files = loader::FILES.to_vec();
    if runner == Some(Runner::LarpMoreBetter) {
        files.push((loader::LIST, loader::LIST));
    }
    // victory-bogdy's launcher puts a ViceHook of its own there, for its own menu.
    let theirs = app.join("ViceHook.dll").is_file() && old.and_then(|list| list.entry("ViceHook.dll")).is_none();
    if runner == Some(Runner::VictoryBogdy) && theirs {
        files.retain(|(_, to)| *to != "ViceHook.dll");
        done.lines.push("ViceHook.dll is victory-bogdy's own and was left as it is.".into());
    }
    files
}

/// Unpacks the loader out of its bundle into the game folder, once the bundle's hash is right.
/// A whole loader of another version stays, and nothing is written over parts of one.
pub fn add_loader(app: &Path, bundle: &[u8], wanted_sha256: &str, running: bool, stamp: &Stamp) -> Result<Done, Fail> {
    if !has_game(app) {
        return Err(no_game(app));
    }
    if running {
        return Err(Fail::Running);
    }
    if let Some(done) = loader_that_stays(app) {
        return Ok(done);
    }
    if let Some(what) = loader::in_the_way(app, &mut HashCache::default()) {
        return Err(Fail::OtherLoader(what));
    }
    loader::checked(bundle, wanted_sha256).map_err(Fail::Download)?;
    // Everything is read out before anything is written: a damaged archive changes nothing.
    let archive = Archive::open(bundle).map_err(Fail::Download)?;
    let old = read_list(app)?;
    let mut done = Done::default();
    let mut files = Vec::new();
    for (from, to) in loader_files(app, old.as_ref(), &mut done) {
        files.push((to, archive.read(&format!("{}/{from}", loader::BUNDLE)).map_err(Fail::Download)?));
    }
    let mut list = old.clone().unwrap_or_else(|| Manifest::new(app));
    let how = How { restore: true, adopt: false };
    let mut outcome = Ok(());
    for (name, bytes) in &files {
        outcome = place(app, name, bytes, old.as_ref(), &mut list, stamp, how, &mut done);
        if outcome.is_err() {
            break;
        }
    }
    if outcome.is_ok() {
        outcome = fix_vise_ini(app, &mut list, stamp, &mut done);
    }
    list.at = stamp.human.clone();
    let written = write_list(app, &mut list);
    outcome?;
    written?;
    done.lines.push(format!("The VISE loader {} is in the game folder.", loader::VERSION));
    Ok(done)
}

/// Takes the mod out. `purge`: also the person's settings, login and covers.
pub fn remove(app: &Path, purge: bool, running: bool) -> Result<Done, Fail> {
    if !has_game(app) {
        return Err(no_game(app));
    }
    if running {
        return Err(Fail::Running);
    }
    let old = read_list(app)?;
    let listed = old.as_ref().map(|list| list.files.clone()).unwrap_or_else(|| unpacked(app));
    let mut done = Done::default();
    let keep_loader = other_plugins(app, &listed);
    let replaced = loader_replaced(app, &listed);
    let mut left = Vec::new();
    let mut removed = 0;
    for entry in &listed {
        let Some(path) = inside(app, &entry.path) else {
            done.lines.push(format!("{} is not inside the game folder and was left alone.", entry.path));
            continue;
        };
        match kind(&entry.path) {
            Kind::Settings => {}
            Kind::Mod => removed += delete(&path)? as usize,
            Kind::Other if replaced => {}
            Kind::Other if keep_loader => left.push(entry.clone()),
            Kind::Other => removed += take_out(app, entry, &path, &mut done)? as usize,
        }
    }
    if replaced {
        done.lines.push("The VISE loader was replaced since by another one and was left in place, with everything it uses.".into());
    }
    if let Some(change) = old.as_ref().and_then(|list| list.vise_ini.as_ref()) {
        undo_vise_ini(app, change, &mut done)?;
    }
    if purge {
        delete(&app.join(PLUGIN_INI))?;
        let own = app.join(OWN_FOLDER);
        if own.is_dir() {
            fs::remove_dir_all(&own).map_err(|error| told("remove", &own, error))?;
        }
    } else {
        delete(&app.join(MANIFEST))?;
    }
    finish_removal(app, old.as_ref(), left, &mut done)?;
    done.lines.push(match (removed, purge) {
        (0, false) => format!("{TITLE} was not installed here. Nothing was removed."),
        (_, false) => format!("{TITLE} is removed. Your settings and your login are kept."),
        (_, true) => format!("{TITLE} is removed, with your settings and your login."),
    });
    Ok(done)
}

/// Writes the list anew when the loader stays, and clears the folders that are empty now.
fn finish_removal(app: &Path, old: Option<&Manifest>, left: Vec<Entry>, done: &mut Done) -> Result<(), Fail> {
    prune(&app.join(BACKUP));
    if !left.is_empty() {
        let mut list = Manifest::new(app);
        list.at = old.map(|list| list.at.clone()).unwrap_or_default();
        list.folders = old.and_then(|list| list.folders.clone());
        list.files = left;
        done.lines.push("The VISE loader was left in place: other plugins in the plugins folder need it.".into());
        return write_list(app, &mut list);
    }
    let _ = fs::remove_dir(app.join(OWN_FOLDER));
    // An empty plugins folder is of no use to anyone. A list the Python tool wrote names no
    // folders: that tool clears the profiles folder too when it is empty.
    let mut folders = old.and_then(|list| list.folders.clone()).unwrap_or_else(|| if old.is_some() { vec!["profiles".into()] } else { Vec::new() });
    folders.push("plugins".into());
    folders.sort_by_key(|folder| std::cmp::Reverse(folder.len()));
    for folder in folders {
        if let Some(path) = inside(app, &folder) {
            let _ = fs::remove_dir(path);
        }
    }
    Ok(())
}

/// Whether somebody put another loader in the place of the one our tools placed (a launcher's own
/// update does that). Its profiles have the same bytes as ours, so going by each file's hash
/// would take them from under it.
fn loader_replaced(app: &Path, listed: &[Entry]) -> bool {
    let changed = |entry: &Entry| hash::file_sha256(&app.join(&entry.path)).is_ok_and(|there| !entry.sha256.is_empty() && there != entry.sha256);
    listed.iter().any(|entry| LOADER_FILES.iter().any(|name| same(name, &entry.path)) && changed(entry))
}

/// Removes a file our tools placed and puts back what it replaced. A file that was changed
/// since is no longer the one we placed and stays. Says whether it was removed.
fn take_out(app: &Path, entry: &Entry, path: &Path, done: &mut Done) -> Result<bool, Fail> {
    // A launcher that switches mods off renames the loader's first file.
    let off = PathBuf::from(format!("{}.off", path.display()));
    if !path.is_file() && !entry.sha256.is_empty() && hash::file_sha256(&off).is_ok_and(|there| there == entry.sha256) {
        return delete(&off);
    }
    if path.is_file() {
        let there = hash::file_sha256(path).map_err(|error| told("read", path, error))?;
        if !entry.sha256.is_empty() && there != entry.sha256 {
            done.lines.push(format!("{} was changed since it was installed and was left alone.", entry.path));
            return Ok(false);
        }
    }
    let removed = delete(path)?;
    if let Some(kept) = entry.backup.as_deref().and_then(|backup| inside(app, backup)).filter(|kept| kept.is_file()) {
        fs::rename(&kept, path).map_err(|error| told("put back", path, error))?;
        done.lines.push(format!("{} is back as it was before.", entry.path));
    }
    Ok(removed)
}

/// Puts vise.ini back. Untouched since the install: the old file itself returns. Changed since:
/// only the two settings go back to what they were, where they still have our values.
fn undo_vise_ini(app: &Path, change: &IniChange, done: &mut Done) -> Result<(), Fail> {
    let path = app.join(VISE_INI);
    let Ok(bytes) = fs::read(&path) else { return Ok(()) };
    let kept = inside(app, &change.backup).filter(|kept| kept.is_file());
    if let (Some(kept), true) = (&kept, hash::sha256_hex(&bytes) == change.after) {
        fs::copy(kept, &path).map_err(|error| told("put back", &path, error))?;
        let _ = fs::remove_file(kept);
        done.lines.push("vise.ini is back as it was before.".into());
        return Ok(());
    }
    let (mut text, single_bytes) = ini::decode(&bytes);
    for (key, was) in &change.was {
        let ours = ini::WANTED.iter().find(|(name, _)| name == key).map(|(_, wanted)| *wanted);
        let now = ini::value(&text, ini::SECTION, key);
        if ours.is_some() && now.as_deref().map(str::to_ascii_lowercase) == ours.map(str::to_ascii_lowercase) {
            text = ini::set(&text, ini::SECTION, key, was.as_deref());
        }
    }
    fs::write(&path, ini::encode(&text, single_bytes)).map_err(|error| told("write", &path, error))?;
    done.lines.push("vise.ini was changed since the install: only the two settings were put back.".into());
    Ok(())
}

/// The mod's files of a zip that was unpacked by hand, when there is no list.
fn unpacked(app: &Path) -> Vec<Entry> {
    let names = [PLUGIN, "plugins/spotify_radio/LICENSE.txt", DISCLAIMER_TXT, INSTALL_TXT];
    names.iter().filter(|name| app.join(name).is_file()).map(|name| Entry { path: name.to_string(), sha256: String::new(), backup: None }).collect()
}

/// Whether the plugins folder has a plugin that is neither ours nor on our list.
fn other_plugins(app: &Path, listed: &[Entry]) -> bool {
    let Ok(entries) = fs::read_dir(app.join("plugins")) else { return false };
    entries.flatten().any(|entry| {
        let name = entry.file_name().to_string_lossy().to_string();
        let place = format!("plugins/{name}");
        name.to_ascii_lowercase().ends_with(".asi") && !same(&place, PLUGIN) && !listed.iter().any(|known| same(&known.path, &place))
    })
}

/// Whether there are mods that may draw through ViceHook. VISE's own have other ways to draw.
fn drawing_plugins(app: &Path) -> bool {
    let Ok(entries) = fs::read_dir(app.join("plugins")) else { return false };
    entries.flatten().any(|entry| {
        let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
        name.ends_with(".asi") && !name.starts_with("vise-") && !same(&format!("plugins/{name}"), PLUGIN)
    })
}

/// Deletes a file if it is there. Says whether it was.
fn delete(path: &Path) -> Result<bool, Fail> {
    if !path.is_file() {
        return Ok(false);
    }
    fs::remove_file(path).map_err(|error| told("remove", path, error))?;
    Ok(true)
}

/// Removes the folder and the folders in it, as far as they are empty.
fn prune(folder: &Path) {
    if let Ok(entries) = fs::read_dir(folder) {
        for entry in entries.flatten() {
            if entry.path().is_dir() {
                prune(&entry.path());
            }
        }
    }
    let _ = fs::remove_dir(folder);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{stamp, with_payload, Folder, LAYOUTS, TEXTS};
    use crate::zip;

    fn install_version(folder: &Folder, version: &str, accepted: bool, second: u16) -> Result<Done, Fail> {
        with_payload(version, |payload| install(folder.root(), payload, accepted, false, &stamp(second)))
    }

    /// A bundle like the real one, with made-up contents, and its hash.
    fn bundle() -> (Vec<u8>, String) {
        let names: Vec<String> = loader::FILES.iter().map(|(from, _)| format!("{}/{from}", loader::BUNDLE)).collect();
        let bodies: Vec<Vec<u8>> = loader::FILES.iter().map(|(from, _)| format!("bundle file {from} ").repeat(40).into_bytes()).collect();
        let mut files: Vec<(&str, &[u8])> = names.iter().map(String::as_str).zip(bodies.iter().map(Vec::as_slice)).collect();
        files.push(("VISE-Runner-Bundle-0.9.5-windows-x64/plugins/vise-menu.asi", b"not wanted"));
        files.push(("VISE-Runner-Bundle-0.9.5-windows-x64/vise-bundle.json", br#"{"version": "0.9.5"}"#));
        let packed = zip::pack(&files, true);
        let sha256 = hash::sha256_hex(&packed);
        (packed, sha256)
    }

    #[test]
    fn a_folder_without_the_game_is_refused() {
        let folder = Folder::new("no-game");
        assert_eq!(install_version(&folder, "1.0.0", true, 0).err(), Some(Fail::NoGame));
        assert_eq!(remove(folder.root(), false, false).err(), Some(Fail::NoGame));
        assert!(folder.snapshot().is_empty());
    }

    #[test]
    fn nothing_changes_while_the_game_runs() {
        let folder = Folder::with_loader("running");
        let before = folder.snapshot();
        let tried = with_payload("1.0.0", |payload| install(folder.root(), payload, true, true, &stamp(0)));
        assert_eq!(tried.err(), Some(Fail::Running));
        assert_eq!(remove(folder.root(), true, true).err(), Some(Fail::Running));
        let (packed, sha256) = bundle();
        assert_eq!(add_loader(folder.root(), &packed, &sha256, true, &stamp(0)).err(), Some(Fail::Running));
        assert_eq!(folder.snapshot(), before);
    }

    #[test]
    fn nothing_is_installed_without_the_tick() {
        let folder = Folder::with_loader("no-tick");
        let before = folder.snapshot();
        assert_eq!(install_version(&folder, "1.0.0", false, 0).err(), Some(Fail::NotAccepted));
        assert_eq!(folder.snapshot(), before);
    }

    #[test]
    fn an_installer_without_a_plugin_installs_nothing() {
        let folder = Folder::with_loader("no-payload");
        let before = folder.snapshot();
        let empty = Payload { version: "", files: &[] };
        assert_eq!(install(folder.root(), &empty, true, false, &stamp(0)).err(), Some(Fail::NoPayload));
        assert_eq!(folder.snapshot(), before);
    }

    #[test]
    fn the_loader_must_be_there_first() {
        let folder = Folder::game("no-loader");
        let before = folder.snapshot();
        assert_eq!(install_version(&folder, "1.0.0", true, 0).err(), Some(Fail::NoLoader));
        assert_eq!(folder.snapshot(), before);
    }

    #[test]
    fn a_first_install_places_the_files_and_lists_them() {
        let folder = Folder::with_loader("fresh");
        install_version(&folder, "1.0.0", true, 0).expect("installs");
        assert_eq!(folder.text(PLUGIN), "the plugin, version 1.0.0");
        for name in TEXTS {
            assert!(folder.has(name), "{name}");
        }
        let list = manifest::read(folder.root()).expect("readable").expect("there");
        assert_eq!(list.version.as_deref(), Some("1.0.0"));
        assert!(list.accepted);
        assert_eq!(list.at, "2026-12-23 14:15:00");
        assert_eq!(list.files.len(), 4);
        for entry in &list.files {
            assert_eq!(Some(entry.sha256.clone()), folder.get(&entry.path).map(|bytes| hash::sha256_hex(&bytes)), "{}", entry.path);
        }
        // The loader was the person's own: it is not on the list.
        assert!(list.entry("xinput1_4.dll").is_none());
        assert_eq!(folder.text("data/7952987A/saves/v26/save.bin"), "a save that must never change");
    }

    #[test]
    fn vise_ini_is_changed_in_place_and_the_old_file_is_kept() {
        let folder = Folder::with_loader("ini");
        let before = folder.text("vise.ini");
        install_version(&folder, "1.0.0", true, 7).expect("installs");
        let after = folder.text("vise.ini");
        assert!(ini::settings_ok(&after));
        assert_eq!(after, "[vise]\r\ntick_hz = 30\r\nenable_overlay = false\r\nframe_gen_compat = safe\r\n\r\n[dev_bridge]\r\nenabled = false\r\n");
        assert_eq!(folder.text("plugins/spotify_radio/backup/20261223-141507/vise.ini"), before);
        let list = manifest::read(folder.root()).expect("readable").expect("there");
        let change = list.vise_ini.expect("the change is noted");
        assert_eq!(change.was, [("enable_overlay".to_string(), Some("true".to_string())), ("frame_gen_compat".to_string(), None)]);
        assert!(list.files.iter().all(|entry| entry.path != "vise.ini"));
    }

    #[test]
    fn install_then_remove_leaves_the_folder_as_it_was() {
        let folder = Folder::with_loader("round-trip");
        let before = folder.snapshot();
        install_version(&folder, "1.0.0", true, 0).expect("installs");
        assert_ne!(folder.snapshot(), before);
        remove(folder.root(), false, false).expect("removes");
        assert_eq!(folder.snapshot(), before);
    }

    #[test]
    fn an_update_replaces_the_plugin_and_needs_no_second_tick() {
        let folder = Folder::with_loader("update");
        let before = folder.snapshot();
        install_version(&folder, "1.0.0", true, 0).expect("installs");
        install_version(&folder, "1.1.0", false, 1).expect("updates without the tick");
        assert_eq!(folder.text(PLUGIN), "the plugin, version 1.1.0");
        let list = manifest::read(folder.root()).expect("readable").expect("there");
        assert_eq!(list.version.as_deref(), Some("1.1.0"));
        assert_eq!(list.files.len(), 4);
        // Our own older file is not worth a copy.
        assert!(!folder.has("plugins/spotify_radio/backup/20261223-141501"));
        install_version(&folder, "1.1.0", false, 2).expect("installs again");
        remove(folder.root(), false, false).expect("removes");
        assert_eq!(folder.snapshot(), before);
    }

    #[test]
    fn settings_login_and_covers_stay_unless_asked() {
        let folder = Folder::with_loader("keep");
        let before = folder.snapshot();
        install_version(&folder, "1.0.0", true, 0).expect("installs");
        folder.put(PLUGIN_INI, b"volume = 3\r\n");
        folder.put("plugins/spotify_radio/spotify-settings.txt", b"glass = Solid");
        folder.put("plugins/spotify_radio/covers/a.jpg", b"a cover");
        remove(folder.root(), false, false).expect("removes");
        assert!(!folder.has(PLUGIN));
        assert!(!folder.has(MANIFEST));
        assert!(!folder.has(INSTALL_TXT));
        assert_eq!(folder.text(PLUGIN_INI), "volume = 3\r\n");
        assert_eq!(folder.text("plugins/spotify_radio/spotify-settings.txt"), "glass = Solid");
        assert_eq!(folder.text("plugins/spotify_radio/covers/a.jpg"), "a cover");
        // A second go with the box ticked clears those too.
        remove(folder.root(), true, false).expect("removes the rest");
        assert_eq!(folder.snapshot(), before);
    }

    #[test]
    fn removing_with_the_box_ticked_takes_the_settings_at_once() {
        let folder = Folder::with_loader("purge");
        let before = folder.snapshot();
        install_version(&folder, "1.0.0", true, 0).expect("installs");
        folder.put(PLUGIN_INI, b"volume = 3\r\n");
        folder.put("plugins/spotify_radio/login/token.json", b"{}");
        remove(folder.root(), true, false).expect("removes");
        assert_eq!(folder.snapshot(), before);
    }

    #[test]
    fn a_zip_unpacked_by_hand_is_taken_over_and_can_be_removed() {
        let folder = Folder::with_loader("zip");
        folder.put(PLUGIN, b"the plugin from an older zip");
        folder.put(INSTALL_TXT, b"Spotify for GTA VI 0.9.0\r\n");
        install_version(&folder, "1.0.0", true, 3).expect("installs over it");
        assert_eq!(folder.text("plugins/spotify_radio/backup/20261223-141503/plugins/spotify_radio.asi"), "the plugin from an older zip");
        remove(folder.root(), false, false).expect("removes");
        // The older copy is not put back in place.
        assert!(!folder.has(PLUGIN));
        assert!(folder.has("plugins/spotify_radio/backup/20261223-141503/plugins/spotify_radio.asi"));
    }

    #[test]
    fn a_zip_install_without_a_list_can_be_removed() {
        let folder = Folder::with_loader("zip-remove");
        let before = folder.snapshot();
        with_payload("1.0.0", |payload| {
            for (name, bytes) in payload.files {
                folder.put(name, bytes);
            }
        });
        let done = remove(folder.root(), false, false).expect("removes");
        assert!(done.lines.iter().any(|line| line.contains("is removed")));
        assert_eq!(folder.snapshot(), before);
        let again = remove(folder.root(), false, false).expect("nothing to do");
        assert!(again.lines.iter().any(|line| line.contains("Nothing was removed")));
    }

    #[test]
    fn a_wrong_download_is_not_unpacked() {
        let folder = Folder::game("bad-hash");
        let before = folder.snapshot();
        let (mut packed, sha256) = bundle();
        packed[100] ^= 1;
        let tried = add_loader(folder.root(), &packed, &sha256, false, &stamp(0));
        assert!(matches!(tried, Err(Fail::Download(text)) if text.contains("Nothing was unpacked")));
        assert_eq!(folder.snapshot(), before);
    }

    #[test]
    fn a_damaged_archive_with_the_right_hash_changes_nothing() {
        let folder = Folder::game("bad-zip");
        let before = folder.snapshot();
        let packed = zip::pack(&[("VISE-Runner-Bundle-0.9.5-windows-x64/xinput1_4.dll", b"only one file")], false);
        let tried = add_loader(folder.root(), &packed, &hash::sha256_hex(&packed), false, &stamp(0));
        assert!(matches!(tried, Err(Fail::Download(_))));
        assert_eq!(folder.snapshot(), before);
    }

    #[test]
    fn the_loader_is_unpacked_listed_and_removed_again() {
        let folder = Folder::game("loader");
        let before = folder.snapshot();
        let (packed, sha256) = bundle();
        add_loader(folder.root(), &packed, &sha256, false, &stamp(0)).expect("unpacks");
        assert!(has_loader(folder.root()));
        for (_, to) in loader::FILES {
            assert!(folder.has(to), "{to}");
        }
        assert!(!folder.has("plugins/vise-menu.asi"));
        assert_eq!(folder.text("vise.ini"), loader::VISE_INI);
        let list = manifest::read(folder.root()).expect("readable").expect("there");
        assert_eq!(list.files.len(), 8);
        assert!(!list.has_mod());
        install_version(&folder, "1.0.0", true, 1).expect("installs");
        remove(folder.root(), false, false).expect("removes");
        assert_eq!(folder.snapshot(), before);
    }

    /// Only when SETUP_TEST_BUNDLE names a downloaded bundle: the real archive, with its real hash.
    #[test]
    fn the_real_bundle_unpacks_when_one_is_given() {
        let Some(file) = std::env::var_os("SETUP_TEST_BUNDLE") else { return };
        let packed = fs::read(file).expect("the bundle can be read");
        let folder = Folder::game("real-bundle");
        let before = folder.snapshot();
        add_loader(folder.root(), &packed, loader::SHA256, false, &stamp(0)).expect("unpacks");
        let core = hash::file_sha256(&folder.path("vise_core.dll")).expect("the core is there");
        assert_eq!(loader::version_of_core(&core), Some(loader::VERSION));
        assert!(folder.get("profiles/natives.1.0.2.1.json").is_some_and(|bytes| bytes.len() > 100_000));
        assert!(ini::settings_ok(&folder.text("vise.ini")));
        remove(folder.root(), false, false).expect("removes");
        assert_eq!(folder.snapshot(), before);
    }

    #[test]
    fn a_replaced_loader_file_comes_back_on_removal() {
        let folder = Folder::game("replace");
        folder.put("xinput1_4.dll", b"another tool's file");
        let before = folder.snapshot();
        let (packed, sha256) = bundle();
        add_loader(folder.root(), &packed, &sha256, false, &stamp(4)).expect("unpacks");
        assert_eq!(folder.text("plugins/spotify_radio/backup/20261223-141504/xinput1_4.dll"), "another tool's file");
        assert_ne!(folder.text("xinput1_4.dll"), "another tool's file");
        remove(folder.root(), false, false).expect("removes");
        assert_eq!(folder.snapshot(), before);
    }

    #[test]
    fn the_loader_stays_while_another_plugin_needs_it() {
        let folder = Folder::game("shared");
        let (packed, sha256) = bundle();
        add_loader(folder.root(), &packed, &sha256, false, &stamp(0)).expect("unpacks");
        install_version(&folder, "1.0.0", true, 1).expect("installs");
        folder.put("plugins/other-mod.asi", b"someone else's plugin");
        let done = remove(folder.root(), false, false).expect("removes");
        assert!(done.lines.iter().any(|line| line.contains("left in place")));
        assert!(!folder.has(PLUGIN));
        assert!(has_loader(folder.root()));
        assert_eq!(folder.text("plugins/other-mod.asi"), "someone else's plugin");
        let list = manifest::read(folder.root()).expect("readable").expect("still there");
        assert!(!list.has_mod());
        assert_eq!(list.files.len(), 8);
        // Once the other plugin is gone, the loader goes too.
        fs::remove_file(folder.path("plugins/other-mod.asi")).expect("deletes");
        remove(folder.root(), false, false).expect("removes the loader");
        assert!(!has_loader(folder.root()));
        assert!(!folder.has("plugins"));
    }

    #[test]
    fn a_loader_that_is_there_already_stays_the_persons_own() {
        let folder = Folder::game("same-loader");
        let (packed, sha256) = bundle();
        let archive = Archive::open(&packed).expect("a good archive");
        folder.put("xinput1_4.dll", &archive.read("VISE-Runner-Bundle-0.9.5-windows-x64/xinput1_4.dll").expect("in it"));
        add_loader(folder.root(), &packed, &sha256, false, &stamp(0)).expect("unpacks");
        let list = manifest::read(folder.root()).expect("readable").expect("there");
        assert!(list.entry("xinput1_4.dll").is_none());
        remove(folder.root(), false, false).expect("removes");
        assert!(folder.has("xinput1_4.dll"));
        assert!(!folder.has("vise_core.dll"));
    }

    #[test]
    fn a_list_from_the_python_tool_is_taken_over() {
        let folder = Folder::game("python");
        folder.put("xinput1_4.dll", b"loader");
        folder.put("vise_core.dll", b"core");
        folder.put("vise.ini", loader::VISE_INI.as_bytes());
        folder.put(PLUGIN, b"the python tool's build");
        folder.put(PLUGIN_INI, b"debug = no\r\n");
        let names = ["xinput1_4.dll", "vise_core.dll", "vise.ini", PLUGIN, PLUGIN_INI];
        let mut list = Manifest::new(folder.root());
        for name in names {
            list.set(Entry { path: name.into(), sha256: hash::sha256_hex(&folder.get(name).expect("there")), backup: None });
        }
        list.folders = None;
        manifest::write(folder.root(), &list).expect("writes");
        // The Python tool's list does not say the disclaimer was accepted.
        assert_eq!(install_version(&folder, "1.0.0", false, 0).err(), Some(Fail::NotAccepted));
        install_version(&folder, "1.0.0", true, 0).expect("installs over it");
        let list = manifest::read(folder.root()).expect("readable").expect("there");
        assert_eq!(list.files.len(), 8);
        assert!(list.entry("xinput1_4.dll").is_some());
        assert!(!folder.has("plugins/spotify_radio/backup"));
        remove(folder.root(), false, false).expect("removes");
        // As with the Python tool: everything listed goes, the settings file stays.
        assert!(!folder.has("xinput1_4.dll"));
        assert!(!folder.has("vise.ini"));
        assert!(!folder.has(PLUGIN));
        assert_eq!(folder.text(PLUGIN_INI), "debug = no\r\n");
    }

    #[test]
    fn a_line_that_points_out_of_the_game_folder_is_never_followed() {
        let outer = Folder::new("outside");
        outer.put("precious.txt", b"not ours");
        outer.put("game/vodka.exe", b"game");
        let app = outer.path("game");
        let mut list = Manifest::new(&app);
        list.set(Entry { path: "../precious.txt".into(), sha256: String::new(), backup: None });
        list.set(Entry { path: outer.path("precious.txt").display().to_string(), sha256: String::new(), backup: None });
        manifest::write(&app, &list).expect("writes");
        let done = remove(&app, true, false).expect("removes");
        assert_eq!(done.lines.iter().filter(|line| line.contains("left alone")).count(), 2);
        assert_eq!(outer.text("precious.txt"), "not ours");
        assert_eq!(inside(&app, "plugins/../../x"), None);
        assert_eq!(inside(&app, "/x"), None);
        assert_eq!(inside(&app, "plugins\\a.asi"), Some(app.join("plugins").join("a.asi")));
    }

    /// Loader, first install, update and removal beside the engine of every runner.
    #[test]
    fn every_layout_gets_the_loader_and_the_mod_and_is_the_same_afterwards() {
        for layout in LAYOUTS {
            let root = Folder::layout("layouts", &layout);
            let before = root.snapshot();
            let app = root.path(layout.engine);
            let there = |name: &str| app.join(name).is_file();
            let (packed, sha256) = bundle();
            add_loader(&app, &packed, &sha256, false, &stamp(0)).expect("unpacks");
            assert!(has_loader(&app), "{}", layout.name);
            assert_eq!(there(loader::LIST), layout.name == "larp-more-better", "{}", layout.name);
            for (version, second) in [("1.0.0", 1), ("1.1.0", 2)] {
                with_payload(version, |payload| install(&app, payload, true, false, &stamp(second))).expect("installs");
                assert_eq!(fs::read_to_string(app.join(PLUGIN)).ok(), Some(format!("the plugin, version {version}")));
            }
            // Nothing lands outside the engine's folder.
            for name in root.snapshot().keys().filter(|name| !before.contains_key(*name)) {
                assert!(name.starts_with(layout.engine), "{name}");
            }
            remove(&app, false, false).expect("removes");
            assert_eq!(root.snapshot(), before, "{}", layout.name);
        }
    }

    #[test]
    fn the_hook_victory_bogdy_brings_stays() {
        let root = Folder::new("bogdy-hook");
        root.put("victory-amd.exe", b"engine");
        root.put("ViceHook.dll", b"their hook");
        let (packed, sha256) = bundle();
        let done = add_loader(root.root(), &packed, &sha256, false, &stamp(0)).expect("unpacks");
        assert!(done.lines.iter().any(|line| line.contains("victory-bogdy's own")));
        assert_eq!(root.text("ViceHook.dll"), "their hook");
        // Elsewhere the loader brings its own and the old one is kept aside.
        let other = Folder::game("vodka-hook");
        other.put("ViceHook.dll", b"some hook");
        add_loader(other.root(), &packed, &sha256, false, &stamp(0)).expect("unpacks");
        assert_ne!(other.text("ViceHook.dll"), "some hook");
    }

    #[test]
    fn a_loader_of_another_version_is_not_touched() {
        let folder = Folder::with_loader("newer-loader");
        folder.put(loader::LIST, br#"{"version": "0.9.10"}"#);
        let (packed, sha256) = bundle();
        let before = folder.snapshot();
        let done = add_loader(folder.root(), &packed, &sha256, false, &stamp(0)).expect("nothing to do");
        assert_eq!(done.lines, ["A VISE loader 0.9.10 is here already and was left as it is."]);
        assert_eq!(folder.snapshot(), before);
        install_version(&folder, "1.0.0", true, 1).expect("installs beside it");
        assert_eq!(folder.text("vise_core.dll"), "their core");
        remove(folder.root(), false, false).expect("removes");
        assert_eq!(folder.snapshot(), before);
        fs::remove_file(folder.path("xinput1_4.dll")).expect("deletes");
        let before = folder.snapshot();
        let tried = add_loader(folder.root(), &packed, &sha256, false, &stamp(2));
        assert_eq!(tried.err(), Some(Fail::OtherLoader(InTheWay::Part(Some("0.9.10".into())))));
        assert_eq!(folder.snapshot(), before);
    }

    /// A launcher's own update of the loader keeps files whose bytes did not change. They must not go
    /// with the mod.
    #[test]
    fn a_loader_replaced_since_the_install_stays_whole() {
        let folder = Folder::game("loader-updated");
        let (packed, sha256) = bundle();
        add_loader(folder.root(), &packed, &sha256, false, &stamp(0)).expect("unpacks");
        install_version(&folder, "1.0.0", true, 1).expect("installs");
        for name in LOADER_FILES {
            folder.put(name, b"a newer one");
        }
        let done = remove(folder.root(), false, false).expect("removes");
        assert!(done.lines.iter().any(|line| line.contains("replaced since")));
        assert!(!folder.has(PLUGIN) && !folder.has(MANIFEST));
        for (_, to) in loader::FILES {
            assert!(folder.has(to), "{to}");
        }
    }

    #[test]
    fn a_loader_that_was_switched_off_since_is_removed_too() {
        let folder = Folder::game("loader-off");
        let before = folder.snapshot();
        let (packed, sha256) = bundle();
        add_loader(folder.root(), &packed, &sha256, false, &stamp(0)).expect("unpacks");
        install_version(&folder, "1.0.0", true, 1).expect("installs");
        fs::rename(folder.path("xinput1_4.dll"), folder.path("xinput1_4.dll.off")).expect("renames");
        remove(folder.root(), false, false).expect("removes");
        assert_eq!(folder.snapshot(), before);
    }

    #[test]
    fn mods_that_draw_through_the_overlay_are_named_when_it_goes_off() {
        let folder = Folder::with_loader("overlay");
        folder.put("plugins/vise-menu.asi", b"draws its own way");
        let told = |done: Done| done.lines.iter().any(|line| line.contains("stay hidden"));
        assert!(!told(install_version(&folder, "1.0.0", true, 0).expect("installs")));
        remove(folder.root(), false, false).expect("removes");
        folder.put("plugins/kerosene.asi", b"draws through it");
        assert!(told(install_version(&folder, "1.0.0", true, 1).expect("installs")));
        assert!(!told(install_version(&folder, "1.1.0", true, 2).expect("already off")));
    }

    #[test]
    fn a_vise_ini_edited_after_the_install_keeps_the_edits() {
        let folder = Folder::with_loader("ini-edited");
        install_version(&folder, "1.0.0", true, 0).expect("installs");
        let edited = folder.text("vise.ini").replace("tick_hz = 30", "tick_hz = 120");
        folder.put("vise.ini", edited.as_bytes());
        remove(folder.root(), false, false).expect("removes");
        assert_eq!(folder.text("vise.ini"), "[vise]\r\ntick_hz = 120\r\nenable_overlay = true\r\n\r\n[dev_bridge]\r\nenabled = false\r\n");
    }

    #[test]
    fn a_broken_list_stops_the_work_and_says_so() {
        let folder = Folder::with_loader("broken-list");
        folder.put(MANIFEST, b"{ not json");
        let tried = install_version(&folder, "1.0.0", true, 0);
        assert!(matches!(tried, Err(Fail::Files(text)) if text.contains("cannot be read")));
        assert!(!folder.has(PLUGIN));
    }

    #[test]
    fn every_failure_has_its_own_code_and_a_sentence() {
        let all = [Fail::Running, Fail::NoGame, Fail::NoPayload, Fail::NotAccepted, Fail::NoLoader, Fail::Download("d.".into()), Fail::Files("f.".into())];
        let codes: Vec<i32> = all.iter().map(Fail::code).collect();
        assert_eq!(codes, [3, 4, 5, 6, 7, 8, 9]);
        assert!(all.iter().all(|fail| fail.sentence().ends_with('.')));
    }
}
