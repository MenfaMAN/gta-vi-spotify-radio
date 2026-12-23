//! The commands that work without the window, for scripts and for checking the program itself.

use crate::{
    checks::{Inside, Mark, State},
    find,
    hash::HashCache,
    install::{self, Done, Fail},
    loader,
    names::TITLE,
    payload::Payload,
    ui, win,
};
use std::{
    io::Write,
    path::{Path, PathBuf},
};

const USAGE: &str = "Spotify-for-GTA-VI-Setup.exe                 opens the window
  --folder <game folder>                       opens the window on that folder
  --check <game folder>                        prints what is there and what to do next
  --install <game folder> --accept-disclaimer  installs or updates (the game must be closed)
  --remove <game folder> [--settings-too]      removes; with --settings-too also your settings and login
  --get-loader <game folder> [--from <zip>]    downloads the VISE loader (or takes the bundle's zip
                                               you downloaded), checks its hash and unpacks it
  --find                                       prints the game folder this program finds by itself
  --picture <out.png> [--state <name>] [--scale <number>]   draws the window into a PNG file;
                                               states: fresh, installed, missing-loader, update, running, no-folder,
                                               wrong-folder, no-plugin, downloading, disclaimer, disclaimer-end, remove
  --version                                    prints the version of the mod inside

Lines start with OK, MISSING, NOTE or DO. The program ends with 0 when all went well, 1 for a
wrong command, 2 when --check finds the mod not ready, 3 game running, 4 no vodka.exe in the
folder, 5 no plugin inside this installer, 6 disclaimer not accepted, 7 loader missing,
8 download failed, 9 a file could not be read or written.";

#[derive(Debug, PartialEq)]
pub enum Command {
    Help,
    Version,
    Find,
    Check(PathBuf),
    Install { folder: PathBuf, accepted: bool },
    Remove { folder: PathBuf, purge: bool },
    GetLoader { folder: PathBuf, from: Option<PathBuf> },
    Picture { out: PathBuf, state: String, scale: f32 },
}

/// The value that follows a word like `--state`.
fn after<'a>(args: &'a [String], word: &str) -> Option<&'a str> {
    let at = args.iter().position(|arg| arg == word)?;
    args.get(at + 1).map(String::as_str).filter(|value| !value.starts_with("--"))
}

pub fn parse(args: &[String]) -> Result<Command, String> {
    let has = |word: &str| args.iter().any(|arg| arg == word);
    let folder = |word: &str| after(args, word).map(PathBuf::from).ok_or(format!("{word} needs the game folder after it."));
    match args.first().map(String::as_str) {
        Some("--help" | "-h" | "/?") => Ok(Command::Help),
        Some("--version") => Ok(Command::Version),
        Some("--find") => Ok(Command::Find),
        Some("--check") => Ok(Command::Check(folder("--check")?)),
        Some("--install") => Ok(Command::Install { folder: folder("--install")?, accepted: has("--accept-disclaimer") }),
        Some("--remove") => Ok(Command::Remove { folder: folder("--remove")?, purge: has("--settings-too") }),
        Some("--get-loader") => Ok(Command::GetLoader { folder: folder("--get-loader")?, from: after(args, "--from").map(PathBuf::from) }),
        Some("--picture") => {
            let out = after(args, "--picture").map(PathBuf::from).ok_or("--picture needs the name of the PNG file after it.")?;
            let scale = match after(args, "--scale") {
                Some(text) => text.parse::<f32>().ok().filter(|scale| (0.5..=4.0).contains(scale)).ok_or("--scale needs a number from 0.5 to 4.")?,
                None => 1.0,
            };
            Ok(Command::Picture { out, state: after(args, "--state").unwrap_or("fresh").to_string(), scale })
        }
        Some(other) => Err(format!("{other} is not a command of this program.")),
        None => Err("No command was given.".into()),
    }
}

/// Where the lines go. A closed or missing output is not an error.
pub struct Out<'a>(pub &'a mut dyn Write);

impl Out<'_> {
    pub fn say(&mut self, kind: &str, text: &str) {
        let _ = writeln!(self.0, "{kind}: {text}");
        let _ = self.0.flush();
    }

    fn done(&mut self, done: &Done) {
        let Some((last, notes)) = done.lines.split_last() else { return };
        for note in notes {
            self.say("NOTE", note);
        }
        self.say("OK", last);
    }
}

/// Runs the command given on the command line. Gives the number the program ends with.
pub fn run(args: &[String]) -> i32 {
    win::attach_console();
    let mut stdout = std::io::stdout();
    let mut out = Out(&mut stdout);
    match parse(args) {
        Ok(command) => execute(command, &Payload::embedded(), find::game_running(), &mut out),
        Err(text) => {
            out.say("MISSING", &text);
            let _ = writeln!(out.0, "{USAGE}");
            1
        }
    }
}

pub fn execute(command: Command, payload: &Payload, running: bool, out: &mut Out) -> i32 {
    match command {
        Command::Help => {
            let _ = writeln!(out.0, "{USAGE}");
            0
        }
        Command::Version => version(payload, out),
        Command::Find => found(out),
        Command::Check(folder) => check(&folder, payload, running, out),
        Command::Install { folder, accepted } => report(install::install(&folder, payload, accepted, running, &win::now()), &folder, payload, out),
        Command::Remove { folder, purge } => report(install::remove(&folder, purge, running), &folder, payload, out),
        Command::GetLoader { folder, from } => get_loader(&folder, from.as_deref(), payload, running, out),
        Command::Picture { out: file, state, scale } => picture(&file, &state, scale, payload, out),
    }
}

fn version(payload: &Payload, out: &mut Out) -> i32 {
    if payload.is_empty() {
        out.say("MISSING", &Fail::NoPayload.sentence());
        return Fail::NoPayload.code();
    }
    out.say("OK", &format!("{TITLE} {} is inside this installer.", payload.version));
    0
}

fn found(out: &mut Out) -> i32 {
    match find::game_folder() {
        Some(folder) => {
            out.say("OK", &format!("the game folder is {}", folder.display()));
            0
        }
        None => {
            out.say("MISSING", "No game folder was found. Give the folder that has vodka.exe.");
            Fail::NoGame.code()
        }
    }
}

/// Prints the six lines and the next step.
fn check(folder: &Path, payload: &Payload, running: bool, out: &mut Out) -> i32 {
    let state = State::look(Some(folder), running, Inside::of(payload).as_ref(), &mut HashCache::default());
    for check in state.checks() {
        let kind = match check.mark {
            Mark::Ok => "OK",
            Mark::Bad => "MISSING",
            Mark::Note => "NOTE",
        };
        out.say(kind, &check.text);
    }
    out.say("DO", &state.next_step());
    match (state.game, state.ready()) {
        (false, _) => Fail::NoGame.code(),
        (true, true) => 0,
        (true, false) => 2,
    }
}

/// Prints how an install or a removal went, and what to do next.
fn report(outcome: Result<Done, Fail>, folder: &Path, payload: &Payload, out: &mut Out) -> i32 {
    match outcome {
        Ok(done) => {
            out.done(&done);
            let state = State::look(Some(folder), false, Inside::of(payload).as_ref(), &mut HashCache::default());
            out.say("DO", &state.next_step());
            0
        }
        Err(fail) => {
            out.say("MISSING", &fail.sentence());
            fail.code()
        }
    }
}

fn get_loader(folder: &Path, from: Option<&Path>, payload: &Payload, running: bool, out: &mut Out) -> i32 {
    if !install::has_game(folder) {
        return report(Err(Fail::NoGame), folder, payload, out);
    }
    if running {
        return report(Err(Fail::Running), folder, payload, out);
    }
    let fetched = match from {
        Some(file) => std::fs::read(file).map_err(|error| format!("Could not read {}: {error}. Give the bundle's zip file.", file.display())),
        None => {
            out.say("DO", &format!("downloading {} (about {} MB)", loader::url(), loader::SIZE_MB));
            loader::download(&mut |_, _| {})
        }
    };
    let bundle = match fetched {
        Ok(bundle) => bundle,
        Err(text) => return report(Err(Fail::Download(text)), folder, payload, out),
    };
    out.say("OK", &format!("{} bytes are there", bundle.len()));
    report(install::add_loader(folder, &bundle, loader::SHA256, running, &win::now()), folder, payload, out)
}

/// Draws the window in a made-up state into a PNG file, without showing it.
fn picture(file: &Path, state: &str, scale: f32, payload: &Payload, out: &mut Out) -> i32 {
    let Some(mut view) = ui::sample(state, payload) else {
        out.say("MISSING", &format!("{state} is not a state. The states are: {}.", ui::SAMPLES.join(", ")));
        return 1;
    };
    let Some((bytes, cut_off)) = ui::picture(&mut view, scale) else {
        out.say("MISSING", "The picture could not be drawn. Try a smaller --scale.");
        return 9;
    };
    if let Err(error) = std::fs::write(file, bytes) {
        out.say("MISSING", &format!("Could not write {}: {error}. Give a file name in a folder that can be written to.", file.display()));
        return 9;
    }
    let size = format!("{} x {}", (ui::WIDTH * scale).round(), (ui::HEIGHT * scale).round());
    if cut_off {
        out.say("MISSING", &format!("{}: {state} at {size}, and some text does not fit its room.", file.display()));
        return 2;
    }
    out.say("OK", &format!("{}: {state} at {size}, every text fits its room.", file.display()));
    0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{with_payload, Folder};

    fn args(words: &[&str]) -> Vec<String> {
        words.iter().map(|word| word.to_string()).collect()
    }

    /// Runs a command line against a made-up version of the mod. Gives the end number and the lines.
    fn run_with(words: &[&str], running: bool) -> (i32, String) {
        let mut lines = Vec::new();
        let code = with_payload("1.0.0", |payload| match parse(&args(words)) {
            Ok(command) => execute(command, payload, running, &mut Out(&mut lines)),
            Err(_) => 1,
        });
        (code, String::from_utf8_lossy(&lines).to_string())
    }

    #[test]
    fn reads_the_command_lines() {
        assert_eq!(parse(&args(&["--check", "D:/g"])), Ok(Command::Check("D:/g".into())));
        assert_eq!(parse(&args(&["--install", "D:/g"])), Ok(Command::Install { folder: "D:/g".into(), accepted: false }));
        assert_eq!(parse(&args(&["--install", "D:/g", "--accept-disclaimer"])), Ok(Command::Install { folder: "D:/g".into(), accepted: true }));
        assert_eq!(parse(&args(&["--remove", "D:/g", "--settings-too"])), Ok(Command::Remove { folder: "D:/g".into(), purge: true }));
        assert_eq!(parse(&args(&["--picture", "a.png", "--state", "installed", "--scale", "1.5"])), Ok(Command::Picture { out: "a.png".into(), state: "installed".into(), scale: 1.5 }));
        assert!(parse(&args(&["--install", "--accept-disclaimer"])).is_err());
        assert!(parse(&args(&["--picture", "a.png", "--scale", "40"])).is_err());
        assert!(parse(&args(&["--frobnicate"])).is_err());
        assert!(parse(&[]).is_err());
    }

    #[test]
    fn a_whole_life_through_the_commands() {
        let folder = Folder::with_loader("headless");
        let place = folder.root().display().to_string();
        let before = folder.snapshot();

        let (code, lines) = run_with(&["--check", &place], false);
        assert_eq!(code, 2);
        assert_eq!(lines.lines().count(), 7);
        assert!(lines.starts_with("OK: vodka.exe is in this folder.\n"));
        assert!(lines.ends_with("DO: Everything is ready. Press Install.\n"));

        let (code, lines) = run_with(&["--install", &place], false);
        assert_eq!((code, lines.as_str()), (6, "MISSING: Nothing was installed. Read the disclaimer and accept it first.\n"));
        assert_eq!(folder.snapshot(), before);

        let (code, lines) = run_with(&["--install", &place, "--accept-disclaimer"], true);
        assert_eq!(code, 3);
        assert!(lines.contains("The game is running"));
        assert_eq!(folder.snapshot(), before);

        let (code, lines) = run_with(&["--install", &place, "--accept-disclaimer"], false);
        assert_eq!(code, 0, "{lines}");
        assert!(lines.contains("NOTE: vise.ini now keeps frame generation on."));
        assert!(lines.contains("OK: Spotify for GTA VI 1.0.0 is installed.\n"));
        assert!(lines.ends_with("go to the Spotify tile.\n"));

        let (code, lines) = run_with(&["--check", &place], false);
        assert_eq!(code, 0, "{lines}");
        assert!(lines.contains("OK: Spotify for GTA VI 1.0.0 is installed."));

        let (code, lines) = run_with(&["--remove", &place], false);
        assert_eq!(code, 0, "{lines}");
        assert!(lines.contains("OK: Spotify for GTA VI is removed. Your settings and your login are kept."));
        assert_eq!(folder.snapshot(), before);
    }

    #[test]
    fn a_folder_without_the_game_ends_with_4() {
        let folder = Folder::new("headless-no-game");
        let place = folder.root().display().to_string();
        assert_eq!(run_with(&["--check", &place], false).0, 4);
        assert_eq!(run_with(&["--install", &place, "--accept-disclaimer"], false).0, 4);
        assert_eq!(run_with(&["--remove", &place], false).0, 4);
        assert_eq!(run_with(&["--get-loader", &place], false).0, 4);
    }

    #[test]
    fn the_version_inside_is_told() {
        let (code, lines) = run_with(&["--version"], false);
        assert_eq!((code, lines.as_str()), (0, "OK: Spotify for GTA VI 1.0.0 is inside this installer.\n"));
        let mut lines = Vec::new();
        let code = execute(Command::Version, &Payload { version: "", files: &[] }, false, &mut Out(&mut lines));
        assert_eq!(code, 5);
        assert!(String::from_utf8_lossy(&lines).contains("no plugin inside this installer"));
    }
}
