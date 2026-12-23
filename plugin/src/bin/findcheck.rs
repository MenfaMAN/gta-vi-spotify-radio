//! The search and the liked songs, asked of Spotify for real with the saved login. Counts and names only.
//!
//!   findcheck <login file> <words>     what a search finds, and what is in the first album, playlist and
//!                                      podcast of it; then how many songs are liked and how many of them
//!                                      the pages give
use std::path::Path;

use spotify_radio::search::{self, KINDS};
use spotify_radio::webapi::Api;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 3 {
        eprintln!("usage: findcheck <login file> <words>");
        std::process::exit(1);
    }
    let Some(api) = Api::open(Path::new(&args[1])) else {
        eprintln!("findcheck: no login in {}", args[1]);
        std::process::exit(1);
    };
    let words = args[2..].join(" ");
    let started = std::time::Instant::now();
    let found = match api.search(&words, "track,album,playlist,show", 10) {
        Ok(got) => search::read(&got),
        Err(error) => {
            eprintln!("findcheck: the search failed: {error}");
            std::process::exit(1);
        }
    };
    println!("search for {words:?}: answered in {} ms", started.elapsed().as_millis());
    for (name, hits) in KINDS.iter().zip(&found.kinds) {
        println!("{name}: {}", hits.len());
        for hit in hits {
            println!("   {}  -  {}  (cover: {}, inside: {})", hit.entry.title, hit.entry.by, !hit.entry.image.is_empty(), hit.inside.is_some());
        }
    }
    // What opening one of them lists.
    for (name, hits) in KINDS.iter().zip(&found.kinds).skip(1) {
        let Some(hit) = hits.first() else {
            continue;
        };
        let (mut rows, mut pages) = (0, 0);
        let mut count = |page: Vec<spotify_radio::webapi::Entry>| {
            rows += page.len();
            pages += 1;
        };
        let listed = if *name == "Podcasts" { api.episodes(&hit.entry.uri, &mut count) } else { api.tracks(&hit.entry.uri, &mut count) };
        match listed {
            Ok(()) => println!("opened, the first of {name} ({}) lists {rows} in {pages} pages; it says it has {}", hit.entry.title, hit.entry.count),
            Err(error) => println!("opened, the first of {name} ({}) is not listed: {error}", hit.entry.title),
        }
    }
    match api.liked_count() {
        Ok(total) => {
            let (mut rows, mut pages, mut with_cover) = (0, 0, 0);
            let listed = api.tracks(&api.liked_songs().unwrap_or_default(), |page| {
                rows += page.len();
                with_cover += page.iter().filter(|song| !song.image.is_empty()).count();
                pages += 1;
            });
            println!("liked songs: Spotify says {total}; the pages gave {rows} in {pages} pages ({with_cover} with a cover): {listed:?}");
            println!("liked songs play as a context: {}", api.liked_songs().is_some_and(|uri| uri.starts_with("spotify:user:") && uri.ends_with(":collection")));
        }
        Err(error) => println!("liked songs: not answered: {error}"),
    }
    // A song picked while the liked songs are still arriving: how long until Spotify is asked to start it.
    // The device named does not exist, so nothing is started; the refusal is what is waited for.
    let library = std::sync::Arc::new(spotify_radio::library::Library::new(Path::new(&args[1]), |_| {}));
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let worker = std::thread::spawn({
        let (library, stop) = (library.clone(), stop.clone());
        move || library.run(&stop)
    });
    let liked = library.liked_songs().unwrap_or_default();
    let songs = spotify_radio::library::Source::Tracks(liked.clone());
    library.get(&songs);
    let began = std::time::Instant::now();
    while library.get(&songs).rows.is_empty() && began.elapsed().as_secs() < 20 {
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let (first_page, picked) = (began.elapsed(), std::time::Instant::now());
    let song = library.get(&songs).rows.first().map(|song| song.uri.clone()).unwrap_or_default();
    library.play_in(&liked, &song, "a device that is not there");
    while library.take_not_started().is_empty() && picked.elapsed().as_secs() < 30 {
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let asked_after = picked.elapsed();
    while !library.get(&songs).done && began.elapsed().as_secs() < 60 {
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    println!("liked songs: first page after {} ms, all {} after {} ms; a song picked on the first page was asked for {} ms after the pick", first_page.as_millis(), library.get(&songs).rows.len(), began.elapsed().as_millis(), asked_after.as_millis());
    stop.store(true, std::sync::atomic::Ordering::SeqCst);
    let _ = worker.join();
}
