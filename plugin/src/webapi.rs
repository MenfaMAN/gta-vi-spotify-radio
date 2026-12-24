//! Spotify's Web API, for what the listener's library holds: playlists, saved podcasts and their episodes,
//! albums. Read-only. The app's client id and the login are in one file made once by `spauth login`
//! (the listener agrees in their own browser); the access token is renewed from it as needed.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};
use sha2::{Digest, Sha256};

const ACCOUNTS: &str = "https://accounts.spotify.com";
const API: &str = "https://api.spotify.com/v1";
pub const REDIRECT: &str = "http://127.0.0.1:5588/login";
const LISTEN: &str = "127.0.0.1:5588";
/// Reading playlists, the saved library and how far episodes were heard; to start one song of a
/// playlist with the rest of it to follow, seeing the devices and starting playback on ours; and, for
/// Home, what was played lately. To save a song the game's radio plays, writing to the library.
pub const SCOPES: &str = "playlist-read-private playlist-read-collaborative user-library-read user-read-playback-position user-read-playback-state user-modify-playback-state user-read-recently-played user-library-modify";
/// Came with a later version and is for one thing only: a login without it is no older one.
const MAY_SAVE: &str = "user-library-modify";
const MAY_PLAY: &str = "user-modify-playback-state";
const MAY_RECENT: &str = "user-read-recently-played";
/// The public page of anything on Spotify says its name and picture here, without a login.
const EMBED: &str = "https://open.spotify.com/oembed";
/// What was played lately is shown as this many albums and playlists at most.
const RECENT_MOST: usize = 14;
pub const LIKED: &str = "Liked Songs";
const PAGE: usize = 50;
const PAGES_MOST: usize = 40;
const TIMEOUT: Duration = Duration::from_secs(15);
const EARLY: u64 = 60;

/// One thing of the library: a playlist, a show, an album, a song, an episode.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Entry {
    pub title: String,
    /// Who it is by, or for an episode its date.
    pub by: String,
    pub uri: String,
    /// Its cover, some 300 pixels a side, and a small one; empty when it has none.
    pub image: String,
    pub thumb: String,
    /// How long a song or an episode is; 0 for the rest.
    pub seconds: f64,
    /// How many songs or episodes are in it; 0 when not said.
    pub count: u64,
    /// How much of an episode was heard, 0 to 1.
    pub heard: f64,
}

#[derive(Debug, Clone, Default)]
struct Login {
    client_id: String,
    /// What the listener agreed to.
    scope: String,
    refresh_token: String,
    access_token: String,
    /// Unix seconds.
    expires_at: u64,
    user: String,
    user_id: String,
}

pub struct Api {
    file: PathBuf,
    login: Mutex<Login>,
    agent: ureq::Agent,
}

impl Api {
    /// The login saved in `file`; None when there is none yet.
    pub fn open(file: &Path) -> Option<Api> {
        let saved: Value = serde_json::from_str(&std::fs::read_to_string(file).ok()?).ok()?;
        let text = |name: &str| saved[name].as_str().unwrap_or_default().to_string();
        let login = Login { client_id: text("client_id"), scope: text("scope"), refresh_token: text("refresh_token"), access_token: text("access_token"), expires_at: saved["expires_at"].as_u64().unwrap_or(0), user: text("user"), user_id: text("user_id") };
        (!login.client_id.is_empty() && !login.refresh_token.is_empty()).then(|| Api { file: file.to_path_buf(), login: Mutex::new(login), agent: agent() })
    }

    pub fn user(&self) -> String {
        self.login().user.clone()
    }

    /// The account's liked songs as something to play.
    pub fn liked_songs(&self) -> Option<String> {
        let id = self.login().user_id.clone();
        (!id.is_empty()).then(|| format!("spotify:user:{id}:collection"))
    }

    fn agreed(&self, scope: &str) -> bool {
        self.login().scope.split_whitespace().any(|one| one == scope)
    }

    /// The listener agreed to our starting playback: a song can be started inside its playlist.
    pub fn may_play(&self) -> bool {
        self.agreed(MAY_PLAY)
    }

    /// The listener agreed to our seeing what they played lately.
    pub fn may_recent(&self) -> bool {
        self.agreed(MAY_RECENT)
    }

    /// The listener agreed to our saving songs to their Liked Songs.
    pub fn may_save(&self) -> bool {
        self.agreed(MAY_SAVE)
    }

    /// The login is an older one: something asked for now was not agreed to then. That songs cannot be saved
    /// with it is not among it: who never does that is not to be asked for anything (`may_save`).
    pub fn narrow(&self) -> bool {
        lacks(&self.login().scope)
    }

    /// The id of the listener's app the login was made with.
    pub fn client_id(&self) -> String {
        self.login().client_id.clone()
    }

    /// The albums and playlists last played from, the latest first, each once. `known` are the listener's
    /// own playlists, which need not be asked about. A playlist nobody will name (Spotify keeps its own
    /// mixes from apps) is told by its public page, or else shown as the album of the song played.
    pub fn recent(&self, known: &[Entry]) -> Result<Vec<Entry>, String> {
        let got = self.get("/me/player/recently-played?limit=50")?;
        let plays = got["items"].as_array().cloned().unwrap_or_default();
        let liked = self.liked_songs();
        let mut entries: Vec<Entry> = Vec::new();
        for (uri, album) in last_played(&plays, RECENT_MOST) {
            let entry = if uri.ends_with(":collection") {
                liked.clone().map(|uri| Entry { title: LIKED.into(), by: "Playlist".into(), uri, ..Entry::default() })
            } else if uri.contains(":playlist:") {
                known.iter().find(|playlist| playlist.uri == uri).cloned().or_else(|| self.playlist(&uri)).or_else(|| self.named_by_its_page(&uri))
            } else {
                None
            };
            let entry = entry.unwrap_or(album);
            if !entries.iter().any(|known| known.uri == entry.uri) {
                entries.push(entry);
            }
        }
        Ok(entries)
    }

    fn playlist(&self, uri: &str) -> Option<Entry> {
        let id = uri.rsplit(':').next()?;
        let got = self.get(&format!("/playlists/{id}?fields=name,uri,images,owner(display_name)")).ok()?;
        entry(&got, &got["owner"]["display_name"])
    }

    fn named_by_its_page(&self, uri: &str) -> Option<Entry> {
        let mut response = self.agent.get(format!("{EMBED}?url={}", percent(uri))).call().ok()?;
        let got: Value = serde_json::from_str(&response.body_mut().read_to_string().ok()?).ok()?;
        let image = got["thumbnail_url"].as_str().unwrap_or_default().to_string();
        Some(Entry { title: got["title"].as_str()?.to_string(), uri: uri.to_string(), thumb: image.clone(), image, ..Entry::default() })
    }

    pub fn playlists(&self) -> Result<Vec<Entry>, String> {
        self.all("/me/playlists", |item| Some(Entry { count: item["tracks"]["total"].as_u64().or(item["items"]["total"].as_u64()).unwrap_or(0), ..entry(item, &item["owner"]["display_name"])? }))
    }

    pub fn shows(&self) -> Result<Vec<Entry>, String> {
        self.all("/me/shows", |item| Some(Entry { count: item["show"]["total_episodes"].as_u64().unwrap_or(0), ..entry(&item["show"], &item["show"]["publisher"])? }))
    }

    pub fn albums(&self) -> Result<Vec<Entry>, String> {
        self.all("/me/albums", |item| Some(Entry { count: item["album"]["total_tracks"].as_u64().unwrap_or(0), ..entry(&item["album"], &Value::String(artists(&item["album"])))? }))
    }

    /// The episodes of a show, newest first, a page at a time: `more` is given each page as it arrives.
    pub fn episodes(&self, show_uri: &str, mut more: impl FnMut(Vec<Entry>)) -> Result<(), String> {
        let id = show_uri.rsplit(':').next().unwrap_or_default();
        self.pages(&format!("/shows/{id}/episodes"), "", episode, &mut more)
    }

    /// The songs of a playlist or an album, or the liked songs (the URI `liked_songs` gives), a page at a time.
    pub fn tracks(&self, uri: &str, mut more: impl FnMut(Vec<Entry>)) -> Result<(), String> {
        let id = uri.rsplit(':').next().unwrap_or_default();
        if uri.ends_with(":collection") {
            self.pages("/me/tracks", "", |item| track(&item["track"]), &mut more)
        } else if uri.contains(":album:") {
            self.pages(&format!("/albums/{id}/tracks"), "", track, &mut more)
        } else {
            // Only what a row shows is asked for: a song otherwise comes with every country it is sold in.
            let also = "&additional_types=track,episode&fields=next,items(item(name,uri,type,duration_ms,artists(name),album(images),show(name),images))";
            self.pages(&format!("/playlists/{id}/items"), also, |item| track(if item["item"].is_object() { &item["item"] } else { &item["track"] }), &mut more)
        }
    }

    /// Starts `uri` inside `context` (a song in its playlist or album, an episode in its show) on the device
    /// named `device`, so that the rest follows.
    pub fn play_in(&self, context: &str, uri: &str, device: &str) -> Result<(), String> {
        let devices = self.get("/me/player/devices")?;
        let id = devices["devices"].as_array().and_then(|devices| devices.iter().find(|one| one["name"].as_str() == Some(device))).and_then(|one| one["id"].as_str()).ok_or_else(|| format!("Spotify does not list the device {device}"))?.to_string();
        let token = self.token()?;
        let body = json!({ "context_uri": context, "offset": { "uri": uri } });
        self.agent.put(format!("{API}/me/player/play?device_id={id}")).header("Authorization", format!("Bearer {token}")).header("Content-Type", "application/json").send(body.to_string()).map(|_| ()).map_err(|error| format!("play: {error}"))
    }

    fn all(&self, path: &str, read: impl Fn(&Value) -> Option<Entry>) -> Result<Vec<Entry>, String> {
        let mut entries = Vec::new();
        self.pages(path, "", read, &mut |mut page| entries.append(&mut page))?;
        Ok(entries)
    }

    fn pages(&self, path: &str, also: &str, read: impl Fn(&Value) -> Option<Entry>, more: &mut dyn FnMut(Vec<Entry>)) -> Result<(), String> {
        for page in 0..PAGES_MOST {
            let got = self.get(&format!("{path}?limit={PAGE}&offset={}{also}", page * PAGE))?;
            let items = got["items"].as_array().cloned().unwrap_or_default();
            more(items.iter().filter_map(&read).collect());
            if items.len() < PAGE || got["next"].is_null() {
                break;
            }
        }
        Ok(())
    }

    fn get(&self, path: &str) -> Result<Value, String> {
        let token = self.token()?;
        let mut response = self.agent.get(format!("{API}{path}")).header("Authorization", format!("Bearer {token}")).call().map_err(|error| format!("{path}: {error}"))?;
        let text = response.body_mut().read_to_string().map_err(|error| format!("{path}: {error}"))?;
        serde_json::from_str(&text).map_err(|error| format!("{path}: {error}"))
    }

    /// An access token that still holds, renewed and saved when the last one ran out.
    fn token(&self) -> Result<String, String> {
        let mut login = self.login();
        if !login.access_token.is_empty() && now() + EARLY < login.expires_at {
            return Ok(login.access_token.clone());
        }
        // A login made anew meanwhile (spauth login) replaces ours rather than being written over.
        if let Some(newer) = Api::open(&self.file).map(|api| api.login().clone()).filter(|newer| newer.refresh_token != login.refresh_token) {
            *login = newer;
            if now() + EARLY < login.expires_at {
                return Ok(login.access_token.clone());
            }
        }
        let form = [("grant_type", "refresh_token"), ("refresh_token", login.refresh_token.as_str()), ("client_id", login.client_id.as_str())];
        let got = token_call(&self.agent, &form)?;
        take(&mut login, &got)?;
        save(&self.file, &login)?;
        Ok(login.access_token.clone())
    }

    fn login(&self) -> MutexGuard<'_, Login> {
        self.login.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

/// Logs in once: gives the address to open in the listener's browser through `open`, waits for them to agree
/// there for as long as `wait`, and saves the login in `file`. Gives the account's name.
pub fn login(client_id: &str, file: &Path, wait: Duration, open: impl FnOnce(&str)) -> Result<String, String> {
    login_for(SCOPES, client_id, file, wait, open)
}

/// The same, asking the listener for `scopes` only.
pub fn login_for(scopes: &str, client_id: &str, file: &Path, wait: Duration, open: impl FnOnce(&str)) -> Result<String, String> {
    let listener = TcpListener::bind(LISTEN).map_err(|error| format!("cannot listen on {LISTEN}: {error}"))?;
    let verifier = random_text(64)?;
    let state = random_text(16)?;
    let challenge = base64_url(&Sha256::digest(verifier.as_bytes()));
    let address = format!(
        "{ACCOUNTS}/en/authorize?response_type=code&client_id={client_id}&scope={}&redirect_uri={}&state={state}&code_challenge_method=S256&code_challenge={challenge}",
        percent(scopes),
        percent(REDIRECT)
    );
    // The browser is sent to a page of ours first, not straight to Spotify's: see `first_page`.
    open(&format!("http://{LISTEN}/"));
    let code = wait_for_code(&listener, &state, wait, &address)?;
    let agent = agent();
    let form = [("grant_type", "authorization_code"), ("code", code.as_str()), ("redirect_uri", REDIRECT), ("client_id", client_id), ("code_verifier", verifier.as_str())];
    let mut login = Login { client_id: client_id.to_string(), ..Login::default() };
    take(&mut login, &token_call(&agent, &form)?)?;
    save(file, &login)?;
    let api = Api { file: file.to_path_buf(), login: Mutex::new(login), agent };
    let me = api.get("/me")?;
    {
        let mut login = api.login();
        login.user = me["display_name"].as_str().or(me["id"].as_str()).unwrap_or_default().to_string();
        login.user_id = me["id"].as_str().unwrap_or_default().to_string();
        save(file, &login)?;
    }
    Ok(api.user())
}

/// The browser comes back to us with `?code=…&state=…` once the listener agreed, or with `?error=…`.
/// The code the browser comes back with once the listener agreed. A browser coming back from the page of
/// an earlier try (its tab was left open and agreed in) is sent on to this try's page at `address`, a few
/// times at most: Spotify, having their word already, sends it straight back with the right answer.
fn wait_for_code(listener: &TcpListener, state: &str, wait: Duration, address: &str) -> Result<String, String> {
    listener.set_nonblocking(true).map_err(|error| error.to_string())?;
    let started = std::time::Instant::now();
    let mut sent_on = 0;
    loop {
        let mut stream = match listener.accept() {
            Ok((stream, _)) => stream,
            Err(_) if started.elapsed() < wait => {
                std::thread::sleep(Duration::from_millis(100));
                continue;
            }
            Err(_) => return Err("nobody agreed in the browser in time".into()),
        };
        let _ = stream.set_nonblocking(false);
        let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
        let mut request = [0u8; 4096];
        let length = stream.read(&mut request).unwrap_or(0);
        let request = String::from_utf8_lossy(&request[..length]).to_string();
        let asked = request.split_whitespace().nth(1).unwrap_or_default().to_string();
        if asked == "/" {
            let _ = stream.write_all(format!("HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n{}", first_page(address)).as_bytes());
            continue;
        }
        let query = asked.split_once('?').map(|(_, query)| query.to_string()).unwrap_or_default();
        let value = |name: &str| query.split('&').filter_map(|pair| pair.split_once('=')).find(|(key, _)| *key == name).map(|(_, value)| value.to_string());
        let answer = |text: &str| format!("HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nConnection: close\r\n\r\n<html><body style=\"font-family:sans-serif;background:#121212;color:#fff;padding:3em\"><h2>{text}</h2>{TELLS_THE_FIRST_PAGE}</body></html>");
        if let Some(error) = value("error") {
            let _ = stream.write_all(answer("Not connected. You can close this tab.").as_bytes());
            return Err(format!("Spotify said: {error}"));
        }
        match came_back(value("code"), value("state").as_deref(), state, sent_on) {
            Back::Agreed(code) => {
                let _ = stream.write_all(answer("The car radio can read your Spotify library now. You can close this tab.").as_bytes());
                return Ok(code);
            }
            Back::FromAnEarlierTry => {
                sent_on += 1;
                eprintln!("the browser came back from the page of an earlier try: sent on to this one's");
                let _ = stream.write_all(format!("HTTP/1.1 302 Found\r\nLocation: {address}\r\nConnection: close\r\n\r\n").as_bytes());
            }
            Back::StaleForGood => {
                let _ = stream.write_all(answer("This tab is from an earlier try. Close every Spotify tab, then start the login once more.").as_bytes());
            }
            // The browser also asks for the favicon and the like.
            Back::Other => {
                let _ = stream.write_all(b"HTTP/1.1 404 Not Found\r\nConnection: close\r\n\r\n");
            }
        }
    }
}

fn token_call(agent: &ureq::Agent, form: &[(&str, &str)]) -> Result<Value, String> {
    let mut response = agent.post(format!("{ACCOUNTS}/api/token")).send_form(form.iter().copied()).map_err(|error| format!("the login was refused: {error}"))?;
    let text = response.body_mut().read_to_string().map_err(|error| error.to_string())?;
    serde_json::from_str(&text).map_err(|error| error.to_string())
}

/// Takes the tokens of an answer of the token endpoint. A refresh token is only sometimes given anew.
fn take(login: &mut Login, got: &Value) -> Result<(), String> {
    login.access_token = got["access_token"].as_str().ok_or("no access token in Spotify's answer")?.to_string();
    login.expires_at = now() + got["expires_in"].as_u64().unwrap_or(3600);
    if let Some(refresh) = got["refresh_token"].as_str() {
        login.refresh_token = refresh.to_string();
    }
    if let Some(scope) = got["scope"].as_str() {
        login.scope = scope.to_string();
    }
    Ok(())
}

fn save(file: &Path, login: &Login) -> Result<(), String> {
    let saved = json!({ "client_id": login.client_id, "scope": login.scope, "refresh_token": login.refresh_token, "access_token": login.access_token, "expires_at": login.expires_at, "user": login.user, "user_id": login.user_id });
    let part = file.with_extension("part");
    std::fs::write(&part, saved.to_string()).and_then(|()| std::fs::rename(&part, file)).map_err(|error| format!("cannot save {}: {error}", file.display()))
}

/// The page the browser is sent to first, with one button that goes on to Spotify's page at `address`.
///
/// Why not straight there: the Agree button of Spotify's page fails the first time that page is loaded in
/// a tab ("Something went wrong"; its request is answered 400 "errorCSRF") and works once the same tab has
/// loaded it a second time. Seen in Chrome, logged in to Spotify, in December 2026: every first load
/// failed, every second one worked; loading it in another tab before, or another of Spotify's pages in
/// the same tab, did not help. So the button opens Spotify's page in a new tab and, as soon as it has
/// arrived, sends that tab there once more: what the listener sees is the second load, and Agree works at
/// the first press. A button and not at once, since a browser lets a page open a tab only on a press.
fn first_page(address: &str) -> String {
    let address = address.replace('\\', "").replace('"', "%22").replace('<', "%3C").replace('>', "%3E");
    FIRST_PAGE.replace("{address}", &address)
}

/// In the page the browser comes back to: when the first page is still there (it opened this tab), the
/// answer is shown on it and this tab closes itself, so that one tab is left and not two.
const TELLS_THE_FIRST_PAGE: &str = r#"<script>try { if (window.opener && window.opener.heard) { window.opener.heard(document.querySelector("h2").textContent); window.close(); } } catch (error) {}</script>"#;

const FIRST_PAGE: &str = r##"<!doctype html><html lang="en"><head><meta charset="utf-8"><title>Connect Spotify to the car radio</title>
<style>body{font-family:system-ui,sans-serif;background:#121212;color:#fff;margin:0;display:flex;min-height:100vh;align-items:center;justify-content:center}
main{max-width:30em;padding:2em}h1{font-size:1.7em;margin:0 0 .6em}p{color:#b3b3b3;line-height:1.5}
button{font:inherit;font-weight:700;background:#1ed760;color:#000;border:0;border-radius:2em;padding:.9em 2.2em;margin:1em 0;cursor:pointer}
button:disabled{background:#535353;color:#b3b3b3;cursor:default}small{color:#7a7a7a}</style></head><body><main>
<h1>Connect Spotify to the car radio</h1>
<p id="what">Spotify asks you next whether the radio may read your playlists, podcasts, albums and what you played lately, start playback on your devices, and save a song you hear in the game to your Liked Songs when you press the button for it. Nothing leaves your PC but those requests to Spotify.</p>
<button id="go">Continue to Spotify</button>
<p id="note"></p>
<small id="hint">If Spotify's page ever says "Something went wrong": reload it (F5) and press Agree again.</small>
<script>
var address = "{address}";
var go = document.getElementById("go"), note = document.getElementById("note");
// Called by the page the browser comes back to, with what it has to say.
window.heard = function (text) {
  document.querySelector("h1").textContent = text;
  ["what", "go", "note", "hint"].forEach(function (id) { document.getElementById(id).style.display = "none"; });
};
go.onclick = function () {
  go.disabled = true;
  note.textContent = "Opening Spotify in a new tab.";
  var first = window.open(address, "_blank");
  // The browser did not let the tab open: on in this one, where the line below about F5 may be needed.
  if (!first) { location.assign(address); return; }
  var started = Date.now(), arrived = 0;
  var timer = setInterval(function () {
    if (!arrived) {
      var there = false;
      try { there = first.closed || first.location.href !== "about:blank"; } catch (error) { there = true; }
      if (there || Date.now() - started > 15000) { arrived = Date.now(); }
    } else if (Date.now() - arrived > 400) {
      clearInterval(timer);
      try { first.location.replace(address); } catch (error) {}
      note.textContent = "Spotify is open in the other tab: press Agree there.";
    }
  }, 100);
};
</script></main></body></html>"##;

/// What a request to the login's address is.
#[derive(Debug, PartialEq)]
enum Back {
    Agreed(String),
    /// A code for another try's question: of no use here, but the browser can be sent on.
    FromAnEarlierTry,
    /// The same, after it was sent on often enough.
    StaleForGood,
    Other,
}

const SENT_ON_MOST: u32 = 3;

fn came_back(code: Option<String>, state: Option<&str>, wanted: &str, sent_on: u32) -> Back {
    match code {
        Some(code) if state == Some(wanted) => Back::Agreed(code),
        Some(_) if sent_on < SENT_ON_MOST => Back::FromAnEarlierTry,
        Some(_) => Back::StaleForGood,
        None => Back::Other,
    }
}

pub(crate) fn entry(item: &Value, by: &Value) -> Option<Entry> {
    let (image, thumb) = images(&item["images"]);
    Some(Entry { title: item["name"].as_str()?.to_string(), by: by.as_str().unwrap_or_default().to_string(), uri: item["uri"].as_str()?.to_string(), image, thumb, ..Entry::default() })
}

/// What the plays were played from, the latest first, each once, `most` at most: the URI of the playlist
/// (or of the liked songs) or else of the song's album, and that album, to show when the playlist cannot
/// be named.
fn last_played(plays: &[Value], most: usize) -> Vec<(String, Entry)> {
    let mut from: Vec<(String, Entry)> = Vec::new();
    for play in plays {
        let album = &play["track"]["album"];
        let Some(album) = entry(album, &Value::String(artists(album))) else {
            continue;
        };
        let context = play["context"]["uri"].as_str().unwrap_or_default();
        let uri = if context.contains(":playlist:") || context.ends_with(":collection") { context.to_string() } else { album.uri.clone() };
        if from.len() < most && !from.iter().any(|(known, _)| *known == uri) {
            from.push((uri, album));
        }
    }
    from
}

pub(crate) fn track(item: &Value) -> Option<Entry> {
    let by = if item["type"].as_str() == Some("episode") { item["show"]["name"].as_str().unwrap_or_default().to_string() } else { artists(item) };
    let (image, thumb) = images(if item["album"]["images"].is_array() { &item["album"]["images"] } else { &item["images"] });
    Some(Entry { seconds: item["duration_ms"].as_f64().unwrap_or(0.0) / 1000.0, image, thumb, ..entry(item, &Value::String(by))? })
}

fn episode(item: &Value) -> Option<Entry> {
    let seconds = item["duration_ms"].as_f64().unwrap_or(0.0) / 1000.0;
    let point = &item["resume_point"];
    let heard = if point["fully_played"].as_bool() == Some(true) { 1.0 } else if seconds > 0.0 { (point["resume_position_ms"].as_f64().unwrap_or(0.0) / 1000.0 / seconds).clamp(0.0, 1.0) } else { 0.0 };
    Some(Entry { seconds, heard, ..entry(item, &item["release_date"])? })
}

pub(crate) fn artists(item: &Value) -> String {
    item["artists"].as_array().map(|artists| artists.iter().filter_map(|artist| artist["name"].as_str()).collect::<Vec<_>>().join(", ")).unwrap_or_default()
}

/// Of the sizes a cover comes in, the one nearest 300 pixels and the smallest.
fn images(images: &Value) -> (String, String) {
    let all: Vec<(u64, &str)> = images.as_array().map(|images| images.iter().filter_map(|image| Some((image["width"].as_u64().unwrap_or(300), image["url"].as_str()?))).collect()).unwrap_or_default();
    let url = |pick: Option<&(u64, &str)>| pick.map(|(_, url)| (*url).to_string()).unwrap_or_default();
    (url(all.iter().min_by_key(|(width, _)| width.abs_diff(300))), url(all.iter().min_by_key(|(width, _)| *width)))
}

fn agent() -> ureq::Agent {
    let tls = ureq::tls::TlsConfig::builder().provider(ureq::tls::TlsProvider::NativeTls).build();
    // Connections left open hold their buffers for good (half a megabyte each as they come): few are
    // kept, with small ones.
    let builder = ureq::Agent::config_builder();
    let builder = if crate::mem::cuts() { builder.max_idle_connections(2).max_idle_connections_per_host(1).input_buffer_size(32 * 1024).output_buffer_size(16 * 1024) } else { builder };
    builder.timeout_global(Some(TIMEOUT)).tls_config(tls).build().into()
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |time| time.as_secs())
}

fn random_text(length: usize) -> Result<String, String> {
    const LETTERS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";
    let mut bytes = vec![0u8; length];
    getrandom::fill(&mut bytes).map_err(|error| format!("no random numbers: {error}"))?;
    Ok(bytes.iter().map(|byte| LETTERS[usize::from(*byte) % LETTERS.len()] as char).collect())
}

fn base64_url(bytes: &[u8]) -> String {
    const LETTERS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let bits = chunk.iter().enumerate().fold(0u32, |bits, (at, byte)| bits | u32::from(*byte) << (16 - 8 * at));
        for at in 0..=chunk.len() {
            out.push(LETTERS[(bits >> (18 - 6 * at) & 63) as usize] as char);
        }
    }
    out
}

fn percent(text: &str) -> String {
    text.bytes().map(|byte| if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) { (byte as char).to_string() } else { format!("%{byte:02X}") }).collect()
}

impl Api {
    /// What Spotify finds for `words` among `kinds` (as "track,album,playlist,show"), `most` of each: its
    /// answer as it comes. `search` reads it.
    pub fn search(&self, words: &str, kinds: &str, most: usize) -> Result<Value, String> {
        self.get(&format!("/search?q={}&type={kinds}&limit={most}", percent(words)))
    }

    /// How many songs the listener has liked.
    pub fn liked_count(&self) -> Result<u64, String> {
        Ok(self.get("/me/tracks?limit=1")?["total"].as_u64().unwrap_or(0))
    }

    /// One call to the player's side of the API (how it stands, what comes next, the devices, and the
    /// commands to it): `method` on `path`, with `body` when there is one. Gives what Spotify says, Null
    /// when it says nothing (nothing plays; a command was taken). A refusal is given as its status and
    /// Spotify's reason, as in "404 NO_ACTIVE_DEVICE: Player command failed: No active device found".
    pub fn player(&self, method: &str, path: &str, body: Option<&Value>) -> Result<Value, String> {
        let token = self.token()?;
        let (address, bearer) = (format!("{API}{path}"), format!("Bearer {token}"));
        let sent = if method == "GET" {
            self.agent.get(&address).config().http_status_as_error(false).build().header("Authorization", &bearer).call()
        } else {
            let request = if method == "PUT" { self.agent.put(&address) } else { self.agent.post(&address) };
            let request = request.config().http_status_as_error(false).build().header("Authorization", &bearer);
            match body {
                Some(body) => request.header("Content-Type", "application/json").send(body.to_string()),
                None => request.send_empty(),
            }
        };
        // Where the address is not said: a queued song's name is the listener's own business in a log.
        let place = path.split('?').next().unwrap_or(path);
        let mut response = sent.map_err(|error| format!("{place}: {error}"))?;
        let status = response.status().as_u16();
        let wait = response.headers().get("retry-after").and_then(|wait| wait.to_str().ok()).and_then(|wait| wait.trim().parse::<u64>().ok());
        let text = response.body_mut().read_to_string().unwrap_or_default();
        let said: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
        if (200..300).contains(&status) {
            return Ok(said);
        }
        let error = &said["error"];
        let reason = error["reason"].as_str().map(|reason| format!("{reason}: ")).unwrap_or_default();
        let again = wait.map(|seconds| format!("{AGAIN_AFTER}{seconds} s)")).unwrap_or_default();
        Err(format!("{status} {reason}{}{again}", error["message"].as_str().unwrap_or("no reason given")))
    }
}

/// In a refusal of `Api::player`, before the seconds Spotify wants to be left alone for.
const AGAIN_AFTER: &str = " (again after ";

/// How long Spotify wants to be left alone, when a refusal says that it was asked too often: what it said
/// itself, or a minute.
pub fn left_alone_for(error: &str) -> Option<Duration> {
    let said = || error.split_once(AGAIN_AFTER)?.1.split(' ').next()?.parse().ok();
    error.starts_with("429").then(|| Duration::from_secs(said().unwrap_or(60).clamp(1, 24 * 3600)))
}

/// Whether a login with these words lacks one that the library, the player or Home needs.
fn lacks(agreed: &str) -> bool {
    SCOPES.split_whitespace().filter(|scope| *scope != MAY_SAVE).any(|scope| !agreed.split_whitespace().any(|one| one == scope))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_challenge_is_written_as_the_login_wants_it() {
        // RFC 7636, appendix B.
        let verifier = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
        assert_eq!(base64_url(&Sha256::digest(verifier.as_bytes())), "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM");
        assert_eq!(base64_url(b"a"), "YQ");
        assert_eq!(base64_url(b"ab"), "YWI");
        assert_eq!(percent("a b:/"), "a%20b%3A%2F");
        // A tab of an earlier try comes back with another answer: sent on, but not for ever.
        assert_eq!(came_back(Some("c".into()), Some("now"), "now", 0), Back::Agreed("c".into()));
        assert_eq!(came_back(Some("c".into()), Some("before"), "now", 0), Back::FromAnEarlierTry);
        assert_eq!(came_back(Some("c".into()), None, "now", SENT_ON_MOST), Back::StaleForGood);
        assert_eq!(came_back(None, None, "now", 0), Back::Other);
        // The first page carries the address once, in its script, and nothing of it can end the script.
        let page = first_page("https://accounts.spotify.com/en/authorize?a=1&b=\"</script><x>");
        assert!(page.contains("var address = \"https://accounts.spotify.com/en/authorize?a=1&b=%22%3C/script%3E%3Cx%3E\";"));
        assert_eq!(page.matches("</script>").count(), 1);
        assert!(page.contains("window.heard = ") && TELLS_THE_FIRST_PAGE.contains("window.opener.heard("));
    }

    #[test]
    fn a_login_from_before_songs_could_be_saved_is_no_older_one() {
        // As every login made with 0.6.0 has it.
        let before = "playlist-read-private playlist-read-collaborative user-library-read user-read-playback-position user-read-playback-state user-modify-playback-state user-read-recently-played";
        assert!(!lacks(before) && !lacks(SCOPES) && lacks("") && lacks(&before.replace(MAY_RECENT, "")));
        assert_eq!(SCOPES.split_whitespace().filter(|scope| !before.contains(scope)).collect::<Vec<_>>(), [MAY_SAVE]);
    }

    #[test]
    fn asked_too_often_it_is_said_for_how_long_to_wait() {
        assert_eq!(left_alone_for("429 API rate limit exceeded (again after 7 s)"), Some(Duration::from_secs(7)));
        assert_eq!((left_alone_for("429 no reason given"), left_alone_for("403 UNKNOWN: x (again after 7 s)"), left_alone_for("/me: timed out")), (Some(Duration::from_secs(60)), None, None));
    }

    #[test]
    fn entries_are_read_from_what_the_api_gives() {
        let playlist = json!({"name": "Gym", "uri": "spotify:playlist:1", "owner": {"display_name": "someone"}});
        assert_eq!(entry(&playlist, &playlist["owner"]["display_name"]), Some(Entry { title: "Gym".into(), by: "someone".into(), uri: "spotify:playlist:1".into(), ..Entry::default() }));
        let song = json!({"name": "Song", "uri": "spotify:track:1", "duration_ms": 187000, "artists": [{"name": "A"}, {"name": "B"}],
            "album": {"images": [{"url": "big", "width": 640}, {"url": "mid", "width": 300}, {"url": "small", "width": 64}]}});
        assert_eq!(track(&song), Some(Entry { title: "Song".into(), by: "A, B".into(), uri: "spotify:track:1".into(), image: "mid".into(), thumb: "small".into(), seconds: 187.0, ..Entry::default() }));
        let heard = json!({"name": "E", "uri": "spotify:episode:1", "duration_ms": 1000000, "release_date": "2026-01-02", "resume_point": {"fully_played": false, "resume_position_ms": 250000}});
        assert_eq!(episode(&heard).map(|entry| (entry.by, entry.heard)), Some(("2026-01-02".to_string(), 0.25)));
        assert_eq!(entry(&json!({"name": "No uri"}), &Value::Null), None);
    }

    #[test]
    fn what_was_played_lately_is_its_playlists_and_albums_each_once_the_latest_first() {
        let play = |album: u32, context: Option<(&str, &str)>| {
            let album = json!({"name": format!("Album {album}"), "uri": format!("spotify:album:{album}"), "artists": [{"name": "A"}], "images": [{"url": "cover", "width": 300}]});
            json!({"track": {"name": "Song", "uri": "spotify:track:1", "album": album}, "context": context.map(|(kind, uri)| json!({"type": kind, "uri": uri}))})
        };
        let plays = [
            play(1, Some(("playlist", "spotify:playlist:mix"))),
            play(2, Some(("playlist", "spotify:playlist:mix"))),
            play(3, Some(("album", "spotify:album:3"))),
            play(3, Some(("album", "spotify:album:3"))),
            play(4, None),
            play(5, Some(("artist", "spotify:artist:9"))),
            play(6, Some(("collection", "spotify:user:ada:collection"))),
            json!({"track": null}),
        ];
        let from = last_played(&plays, 10);
        let uris: Vec<&str> = from.iter().map(|(uri, _)| uri.as_str()).collect();
        assert_eq!(uris, ["spotify:playlist:mix", "spotify:album:3", "spotify:album:4", "spotify:album:5", "spotify:user:ada:collection"]);
        // A playlist comes with the album of its latest song, to be shown when nobody names the playlist.
        assert_eq!(from[0].1, Entry { title: "Album 1".into(), by: "A".into(), uri: "spotify:album:1".into(), image: "cover".into(), thumb: "cover".into(), ..Entry::default() });
        assert_eq!(last_played(&plays, 2).len(), 2);
        assert!(SCOPES.split_whitespace().any(|scope| scope == MAY_RECENT) && SCOPES.split_whitespace().any(|scope| scope == MAY_PLAY));
    }
}
