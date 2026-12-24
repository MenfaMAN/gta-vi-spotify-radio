//! The set-up program of AuxVI: one window, or a few commands without one.
#![cfg_attr(not(test), windows_subsystem = "windows")]

mod canvas;
mod checks;
mod find;
mod hash;
mod headless;
mod ini;
mod install;
mod loader;
mod manifest;
mod names;
mod payload;
mod picker;
mod runners;
#[cfg(test)]
mod testing;
mod text;
mod ui;
mod win;
mod window;
mod zip;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let code = match args.first().map(String::as_str) {
        None => window::run(None),
        // The window, on a folder that is named instead of looked for.
        Some("--folder") if args.len() == 2 => window::run(Some(std::path::PathBuf::from(&args[1]))),
        Some(_) => headless::run(&args),
    };
    std::process::exit(code);
}
