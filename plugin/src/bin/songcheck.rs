//! Which of Spotify's songs is taken for one the game's radio names, asked for real with the saved login.
//! Reads only: nothing is saved, queued or started.
//!
//!   songcheck <login file> "<title> | <artist>" ...    what the search gives, what of it is sure, and whether one
//!                                                      of those is liked already
//!   songcheck <login file> --queue                     the shape of Spotify's answer on what comes next
use std::path::Path;

use spotify_radio::webapi::Api;
use spotify_radio::{catch, queue, same_song};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 3 {
        eprintln!("usage: songcheck <login file> \"<title> | <artist>\" ... | --queue");
        std::process::exit(1);
    }
    let Some(api) = Api::open(Path::new(&args[1])) else {
        eprintln!("songcheck: no login in {}", args[1]);
        std::process::exit(1);
    };
    println!("the login may save songs: {}; it is an older one: {}", api.may_save(), api.narrow());
    if args[2] == "--queue" {
        match api.player("GET", "/me/player/queue", None) {
            Ok(answer) => println!("something plays: {}; {} come next", answer["currently_playing"].is_object(), queue::of_answer(&answer).len()),
            Err(error) => println!("the queue was not told: {error}"),
        }
        return;
    }
    for song in &args[2..] {
        let (title, artist) = song.split_once('|').map_or((song.trim(), ""), |(title, artist)| (title.trim(), artist.trim()));
        let started = std::time::Instant::now();
        let asked = std::cell::Cell::new((0, 0));
        let search = |words: &str| {
            let answer = api.search(words, "track", 10)?;
            asked.set((asked.get().0 + 1, asked.get().1 + same_song::read(&answer).len()));
            Ok(answer)
        };
        match catch::look_for(title, artist, &search) {
            Err(error) => println!("{title} | {artist}: {error}"),
            Ok(sure) => {
                let liked = if sure.is_empty() { Ok(None) } else { catch::liked_among(&sure, &|method, path| api.player(method, path, None)) };
                let best = sure.first().map_or("NO SURE MATCH".to_string(), |song| format!("{}  -  {}  [{}]", song.title, song.artists.join(", "), song.album));
                println!("{title} | {artist}\n    -> {best}\n    {} sure of {} found by {} searches, {} ms; liked already: {}", sure.len(), asked.get().1, asked.get().0, started.elapsed().as_millis(), match liked {
                    Ok(liked) => liked.is_some().to_string(),
                    Err(error) => format!("not told ({error})"),
                });
            }
        }
    }
}
