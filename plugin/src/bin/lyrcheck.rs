//! The words of a song as the station would show them, without the game:
//!
//!   lyrcheck <folder to keep them in> <title> <artists> <seconds> [spotify:track:<id>]
//!
//! Asks LRCLIB (or the folder, when the song was asked for before) and prints the first lines with their times.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use spotify_radio::lyrics::Lyrics;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [folder, title, by, seconds, rest @ ..] = args.as_slice() else {
        eprintln!("lyrcheck <folder> <title> <artists> <seconds> [uri]");
        std::process::exit(2);
    };
    let uri = rest.first().cloned().unwrap_or_else(|| "spotify:track:check".to_string());
    let length: f64 = seconds.parse().unwrap_or(0.0);
    let lyrics = Lyrics::new(PathBuf::from(folder), |line| println!("{line}"));
    let started = Instant::now();
    let lines = loop {
        if let Some(lines) = lyrics.of(&uri, title, by, length) {
            break lines;
        }
        if started.elapsed() > Duration::from_secs(40) {
            eprintln!("no answer in time");
            std::process::exit(1);
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    println!("{} lines after {} ms", lines.len(), started.elapsed().as_millis());
    for cue in lines.iter().take(6) {
        println!("  {:>7.2} to {:>7.2}  {}", cue.start as f64 / 1000.0, cue.end as f64 / 1000.0, cue.text);
    }
}
