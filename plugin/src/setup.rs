//! Connecting a Spotify account from inside the game: what is still missing, what the two account rows of
//! the Settings page say about it, and what taking a row does next. Nothing is drawn or asked of Spotify
//! here; `connect` carries the steps out.
//!
//! Two things have to be there, each made once:
//! - the player (Spotify's Soloist): its program in the folder, the listener's own key for it, and the
//!   car picked once in the Spotify app's device list;
//! - the library: a login in the browser for an app of the listener's own, named by its client id.
//!
//! A row has one button. Where a step needs something copied from a web page, the first press opens the
//! page and the next one takes what was copied.

/// Where the listener gets a key for the player, makes their app, and gets the player itself.
pub const KEY_PAGE: &str = "https://developer.spotify.com/dashboard/soloist";
pub const APP_PAGE: &str = "https://developer.spotify.com/dashboard";
pub const PLAYER_DOWNLOAD: &str = "https://soloist-builds.spotifycdn.com/soloist_release_windows_x86_64.zip";
/// Where the browser comes back to after the login: the listener's app has to name it.
pub const REDIRECT: &str = "http://127.0.0.1:5588/login";

#[derive(Debug, Clone, PartialEq)]
pub enum Player {
    /// The folder has no player program in it.
    Missing,
    NeedsKey,
    Starting,
    /// It runs and waits to be picked in the Spotify app.
    NeedsPairing,
    Ready,
    Down,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Login {
    /// The library can be read: whose it is.
    Connected(String),
    /// The same, with a login made before something that is asked for now: logging in again mends it.
    Older(String),
    /// Connected, and all is well, but for saving songs heard on the game's stations: logging in again, for
    /// whoever wants that, adds it.
    NoSaving(String),
    /// The browser was opened; the listener has not agreed there yet.
    Waiting,
    Failed(String),
    /// The id of the listener's app is known; no login was made with it yet.
    HasClient,
    NoClient,
}

/// What taking a row does.
#[derive(Debug, Clone, PartialEq)]
pub enum Step {
    /// Nothing to do here: what to tell the listener instead.
    Nothing(&'static str),
    DownloadPlayer,
    OpenKeyPage,
    /// The key the listener copied on the key page.
    TakeKey(String),
    /// The page with the two ways of making the listener's app is shown: by themselves, or filled in.
    OpenAppPage,
    /// They chose, on that page, to have the developer page's form filled in for them.
    FillAppForm,
    /// The client id the listener copied on their app's page: it is kept and the login begins.
    TakeClient(String),
    LogIn,
}

/// What the button "Fill it in for me" of the page of the two ways puts on the clipboard: how the choice
/// made in the browser reaches the game. Several words, so that it is never taken for a key.
pub const FILL: &str = "car radio: fill in my app form";

/// A row of the page: what it is called, where it stands, and what to do about it.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub title: &'static str,
    pub state: String,
    pub about: String,
    /// It is as it should be.
    pub good: bool,
}

/// The player's row. `take` is the name of the button that takes a row, `device` the car's name in the
/// Spotify app, `folder` where the player's program belongs.
pub fn player_row(player: &Player, take: &str, device: &str, folder: &str) -> Row {
    let (state, about) = match player {
        Player::Missing => ("Not installed", format!("{take} downloads Spotify's player and opens {folder}: unpack it there.")),
        Player::NeedsKey => ("Needs your key", format!("{take} opens the key page. Copy your key there, come back and press {take} again.")),
        Player::Starting => ("Starting", "One moment.".to_string()),
        Player::NeedsPairing => ("Waiting to be picked", format!("In the Spotify app on your phone or PC, pick {device} in the device list.")),
        Player::Ready => ("Connected", format!("Plays through the car radio as {device}.")),
        Player::Down => ("Not answering", format!("It is started again every few seconds. {take} takes a new key, if you copied one.")),
    };
    Row { title: "Spotify player", state: state.to_string(), about, good: *player == Player::Ready }
}

/// The player's row while the station takes its sound from the Spotify app on this PC, `open` or not:
/// the own player is an extra then, and taking the row is still the next step towards it.
pub fn app_row(player: &Player, open: bool, take: &str) -> Row {
    let next = if *player == Player::NeedsKey { format!("{take} opens its key page") } else { format!("{take} downloads it") };
    let (state, about) = if open {
        ("Playing from the Spotify app", format!("Sound comes from the Spotify app on this PC. Optional: Spotify's own player needs no app and lets you pick here. {next}."))
    } else {
        ("Open Spotify on this PC", format!("The station plays what the Spotify app plays. Or set up Spotify's own player, which needs no app: {next}."))
    };
    Row { title: "Spotify player", state: state.to_string(), about, good: open }
}

pub fn library_row(login: &Login, take: &str) -> Row {
    let (state, about) = match login {
        Login::Connected(user) => (format!("Connected as {user}"), "Your playlists, podcasts and albums.".to_string()),
        Login::Older(user) => (format!("Connected as {user}: log in once more"), format!("Home's recently played needs your word for it. {take} opens your browser: press Continue to Spotify there, then Agree.")),
        Login::NoSaving(user) => (format!("Connected as {user}"), format!("To save songs from the game's own stations too, log in once more: {take} opens your browser.")),
        Login::Waiting => ("Waiting for you in the browser".to_string(), "Press Continue to Spotify there, then Agree, and come back.".to_string()),
        Login::Failed(why) => ("The login did not work".to_string(), format!("{why}. {take} tries again.")),
        Login::HasClient => ("Ready to log in".to_string(), format!("{take} opens your browser: press Continue to Spotify there, then Agree.")),
        Login::NoClient => ("Not connected".to_string(), format!("Spotify wants you to have an app of your own. {take} opens the steps in your browser: do them yourself or have them filled in, then {take} again.")),
    };
    Row { title: "Spotify library", state, about, good: matches!(login, Login::Connected(_) | Login::NoSaving(_)) }
}

/// What taking the player's row does, with `copied` on the clipboard.
pub fn player_step(player: &Player, copied: Option<&str>) -> Step {
    let copied_key = || copied.and_then(|copied| key(copied).ok());
    match player {
        Player::Missing => Step::DownloadPlayer,
        Player::NeedsKey => copied_key().map_or(Step::OpenKeyPage, Step::TakeKey),
        Player::Down => copied_key().map_or(Step::Nothing("The player is started again every few seconds"), Step::TakeKey),
        Player::Starting => Step::Nothing("The player is starting"),
        Player::NeedsPairing => Step::Nothing("Pick the car in the Spotify app's device list"),
        Player::Ready => Step::Nothing("The player is connected"),
    }
}

/// What taking the library's row does, with `copied` on the clipboard.
pub fn library_step(login: &Login, copied: Option<&str>) -> Step {
    let copied_id = copied.and_then(client_id);
    if *login == Login::NoClient && copied.map(str::trim) == Some(FILL) {
        return Step::FillAppForm;
    }
    match (login, copied_id) {
        (Login::Waiting, _) => Step::Nothing("Go on in your browser: Continue to Spotify, then Agree"),
        (Login::Connected(_), None) => Step::Nothing("The library is connected"),
        (Login::Older(_) | Login::NoSaving(_), None) => Step::LogIn,
        (_, Some(id)) => Step::TakeClient(id),
        (Login::NoClient, None) => Step::OpenAppPage,
        (Login::HasClient | Login::Failed(_), None) => Step::LogIn,
    }
}

/// The client id in what was copied: 32 letters a to f and digits, as Spotify's page shows it.
pub fn client_id(copied: &str) -> Option<String> {
    let id = copied.trim();
    (id.len() == 32 && id.bytes().all(|byte| byte.is_ascii_hexdigit())).then(|| id.to_ascii_lowercase())
}

/// The player's key in what was copied: one word of some length that is not a client id nor an address.
/// The player takes any text for a key and Spotify only refuses a wrong one later, so the shape is all
/// that can be told here.
pub fn key(copied: &str) -> Result<String, &'static str> {
    let key = copied.trim();
    if key.is_empty() {
        Err("Nothing is copied yet")
    } else if client_id(key).is_some() {
        Err("That is a Client ID, not a key")
    } else if !(20..=1024).contains(&key.len()) || !key.bytes().all(|byte| byte.is_ascii_graphic()) || key.contains("://") {
        Err("What is copied does not look like a key")
    } else {
        Ok(key.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: &str = "a-made-up-key_0123456789ABCDEFGH";
    const ID: &str = "0123456789abcdef0123456789abcdef";

    #[test]
    fn the_players_row_opens_the_page_first_and_then_takes_what_was_copied() {
        assert_eq!(player_step(&Player::Missing, Some(KEY)), Step::DownloadPlayer);
        assert_eq!(player_step(&Player::NeedsKey, None), Step::OpenKeyPage);
        // Something else is on the clipboard: an address, the id of the app.
        assert_eq!(player_step(&Player::NeedsKey, Some(KEY_PAGE)), Step::OpenKeyPage);
        assert_eq!(player_step(&Player::NeedsKey, Some(ID)), Step::OpenKeyPage);
        assert_eq!(player_step(&Player::NeedsKey, Some(KEY)), Step::TakeKey(KEY.into()));
        assert_eq!(player_step(&Player::Down, Some(KEY)), Step::TakeKey(KEY.into()));
        for player in [Player::Down, Player::Starting, Player::NeedsPairing, Player::Ready] {
            assert!(matches!(player_step(&player, None), Step::Nothing(_)));
        }
        // A connected player is not given another key by a stray press.
        assert!(matches!(player_step(&Player::Ready, Some(KEY)), Step::Nothing(_)));
    }

    #[test]
    fn the_librarys_row_goes_from_the_apps_page_to_the_id_to_the_login() {
        assert_eq!(library_step(&Login::NoClient, None), Step::OpenAppPage);
        assert_eq!(library_step(&Login::NoClient, Some(KEY)), Step::OpenAppPage);
        assert_eq!(library_step(&Login::NoClient, Some(ID)), Step::TakeClient(ID.into()));
        // The choice made on the page of the two ways; it means nothing once there is an app, nor to the player's row.
        assert_eq!(library_step(&Login::NoClient, Some(" car radio: fill in my app form\r\n")), Step::FillAppForm);
        assert_eq!(library_step(&Login::HasClient, Some(FILL)), Step::LogIn);
        assert_eq!(player_step(&Player::NeedsKey, Some(FILL)), Step::OpenKeyPage);
        assert_eq!(library_step(&Login::HasClient, None), Step::LogIn);
        assert_eq!(library_step(&Login::Failed("refused".into()), None), Step::LogIn);
        assert!(matches!(library_step(&Login::Waiting, Some(ID)), Step::Nothing(_)));
        assert!(matches!(library_step(&Login::Connected("ada".into()), None), Step::Nothing(_)));
        // Another app's id copied on purpose: the login is made anew with it.
        assert_eq!(library_step(&Login::Connected("ada".into()), Some(ID)), Step::TakeClient(ID.into()));
    }

    #[test]
    fn the_rows_say_where_things_stand_with_the_button_by_its_name() {
        let row = player_row(&Player::NeedsKey, "X", "GTA VI car radio", r"D:\Radio\soloist\bin");
        assert_eq!((row.title, row.state.as_str(), row.good), ("Spotify player", "Needs your key", false));
        assert_eq!(row.about, "X opens the key page. Copy your key there, come back and press X again.");
        assert!(player_row(&Player::Missing, "P", "car", r"D:\Radio\soloist\bin").about.starts_with(r"P downloads Spotify's player and opens D:\Radio\soloist\bin"));
        assert!(player_row(&Player::Ready, "X", "car", "").good);
        let row = library_row(&Login::NoClient, "X");
        assert!(row.about.contains("X opens the steps in your browser") && !row.good);
        assert_eq!(library_row(&Login::Connected("ada".into()), "X").state, "Connected as ada");
        let older = library_row(&Login::Older("ada".into()), "X");
        assert!(!older.good && older.state.starts_with("Connected as ada") && older.about.contains("X opens your browser"));
        assert_eq!(library_step(&Login::Older("ada".into()), None), Step::LogIn);
        // A login that only cannot save songs is as good as it ever was; whoever wants that takes the row.
        let row = library_row(&Login::NoSaving("ada".into()), "X");
        assert!(row.good && row.state == "Connected as ada" && row.about.contains("log in once more: X opens your browser"));
        assert_eq!(library_step(&Login::NoSaving("ada".into()), None), Step::LogIn);
        assert_eq!(library_row(&Login::Failed("Spotify refused the login".into()), "X").about, "Spotify refused the login. X tries again.");
    }

    #[test]
    fn with_the_spotify_app_as_the_sound_the_players_row_says_so_and_the_own_player_is_an_extra() {
        let row = app_row(&Player::Missing, true, "X");
        assert_eq!((row.title, row.state.as_str(), row.good), ("Spotify player", "Playing from the Spotify app", true));
        assert_eq!(row.about, "Sound comes from the Spotify app on this PC. Optional: Spotify's own player needs no app and lets you pick here. X downloads it.");
        assert!(app_row(&Player::NeedsKey, true, "P").about.ends_with("P opens its key page."));
        let closed = app_row(&Player::Missing, false, "X");
        assert_eq!((closed.state.as_str(), closed.good), ("Open Spotify on this PC", false));
        assert!(closed.about.starts_with("The station plays what the Spotify app plays."));
        // The row is taken as ever: the next step towards the own player.
        assert_eq!(player_step(&Player::Missing, None), Step::DownloadPlayer);
    }

    #[test]
    fn what_was_copied_is_told_apart() {
        assert_eq!(client_id("  0123456789ABCDEF0123456789abcdef\r\n").as_deref(), Some(ID));
        assert_eq!(client_id("0123456789abcdef0123456789abcde"), None);
        assert_eq!(client_id("0123456789abcdef0123456789abcdeg"), None);
        assert_eq!(key(&format!(" {KEY} \n")).as_deref(), Ok(KEY));
        assert_eq!(key("   "), Err("Nothing is copied yet"));
        assert_eq!(key(ID), Err("That is a Client ID, not a key"));
        assert_eq!(key("two words that are long enough"), Err("What is copied does not look like a key"));
        assert_eq!(key("short"), Err("What is copied does not look like a key"));
        assert_eq!(key(APP_PAGE), Err("What is copied does not look like a key"));
    }
}
