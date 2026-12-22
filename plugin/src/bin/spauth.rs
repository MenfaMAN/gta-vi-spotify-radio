//! The login for reading the Spotify library, made once, and a look at what it gives.
//!
//!   spauth login <client id> <login file> [minutes]   opens the browser; the account's owner agrees there
//!                                                      (waits 5 minutes for that, or as many as given)
//!   spauth list <login file> [show name]     what the radio menu will offer
use std::path::Path;

use spotify_radio::webapi::{self, Api, Entry};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let done = match (args.get(1).map(String::as_str), args.len()) {
        (Some("login"), 4 | 5) => login(&args[2], Path::new(&args[3]), args.get(4).and_then(|minutes| minutes.parse().ok()).unwrap_or(5)),
        (Some("list"), 3 | 4) => list(Path::new(&args[2]), args.get(3).map(String::as_str)),
        _ => Err("usage: spauth login <client id> <login file> | spauth list <login file> [show name]".to_string()),
    };
    if let Err(error) = done {
        eprintln!("spauth: {error}");
        std::process::exit(1);
    }
}

fn login(client_id: &str, file: &Path, minutes: u64) -> Result<(), String> {
    // SPAUTH_SCOPES asks for other things than the plugin does: to find out which of them Spotify refuses.
    let scopes = std::env::var("SPAUTH_SCOPES").unwrap_or_else(|_| webapi::SCOPES.to_string());
    println!("asking for: {scopes}");
    let user = webapi::login_for(&scopes, client_id, file, std::time::Duration::from_secs(minutes * 60), |address| {
        println!("waiting for the agreement in the browser ({minutes} minutes at most)");
        if std::process::Command::new("rundll32").args(["url.dll,FileProtocolHandler", address]).spawn().is_err() {
            println!("open this address yourself: {address}");
        }
    })?;
    println!("the library of {user} can be read; the login is saved in {}", file.display());
    Ok(())
}

fn list(file: &Path, show: Option<&str>) -> Result<(), String> {
    let api = Api::open(file).ok_or_else(|| format!("no login in {}: run spauth login first", file.display()))?;
    println!("account: {}; liked songs can be played: {}", api.user(), api.liked_songs().is_some());
    let print = |name: &str, entries: &[Entry]| {
        println!("{name}: {}", entries.len());
        for entry in entries.iter().take(6) {
            println!("   {}  -  {}  [{}]", entry.title, entry.by, entry.uri);
        }
    };
    let playlists = api.playlists()?;
    print("playlists", &playlists);
    if api.may_recent() {
        let recent = api.recent(&playlists)?;
        println!("played lately: {}", recent.len());
        for entry in &recent {
            println!("   {}  -  {}  [{}]  picture: {}", entry.title, entry.by, entry.uri, !entry.image.is_empty());
        }
    } else {
        println!("played lately: not agreed to at this login (spauth login again)");
    }
    let shows = api.shows()?;
    print("podcasts", &shows);
    print("albums", &api.albums()?);
    let wanted = shows.iter().find(|entry| show.is_none_or(|name| entry.title.to_lowercase().contains(&name.to_lowercase())));
    if let Some(show) = wanted {
        let (mut episodes, mut pages) = (Vec::new(), 0);
        api.episodes(&show.uri, |mut page| {
            pages += 1;
            episodes.append(&mut page);
        })?;
        print(&format!("episodes of {} ({pages} pages)", show.title), &episodes);
    }
    Ok(())
}
