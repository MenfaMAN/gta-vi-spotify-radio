//! YouTube Music as the station's sound: its own page in a browser window of its own, taken as the Spotify
//! app on this PC is taken (`desktop`).
//!
//! - A browser plays all its tabs through one process, so taking the listener's own browser would take
//!   every tab of it. The window is therefore opened with a profile folder of its own: a browser started
//!   with another profile folder is a set of processes of its own, with a sound process of its own. The
//!   listener's other tabs are not in it and are not touched.
//! - It is an ordinary window of the browser that is on this PC. The listener signs in there, or does not:
//!   nothing here sees or keeps a login. No API of the service is used and nothing of it is saved.
//! - What plays, pause, next and previous go over Windows' own media controls, as for the Spotify app.
//! - The service gives other programs no library, so there is none to browse: the panel shows what plays.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{EnumWindows, FindWindowExW, GetClassNameW, GetWindowTextLengthW, GetWindowThreadProcessId, HWND_MESSAGE, IsIconic, IsWindowVisible, PostMessageW, SW_RESTORE, SetForegroundWindow, ShowWindow, WM_CLOSE};
use windows::core::{BOOL, HSTRING, w};

use crate::paint::{Canvas, Color};
use crate::remote::{Needs, View};
use crate::setup::Row;

/// The station's name while this is its source.
pub const STATION: &str = "YouTube Music";
/// How the window is called in the log and to the listener.
pub const CALLED: &str = "the YouTube Music window";
pub const PAGE: &str = "https://music.youtube.com";
/// The window's profile folder, in the plugin's own; the browser puts its name into what it calls itself
/// to Windows' media controls.
pub const FOLDER: &str = "ytmusic";
/// Where the window's volume is noted while it is turned down. The guard knows by this name whose it is.
pub const NOTE: &str = "ytmusic-volume.txt";
/// The class of the window every browser of this family keeps, unseen, for each profile folder in use. Its
/// title is the folder: a second start finds the first by it, and so do we.
const KEEPER: windows::core::PCWSTR = w!("Chrome_MessageWindow");
/// The class of its windows on the screen.
const WINDOW: &str = "Chrome_WidgetWin_1";

/// The browsers that will do, in this order: where each is under the folders programs are put in.
const BROWSERS: [&str; 2] = [r"Microsoft\Edge\Application\msedge.exe", r"Google\Chrome\Application\chrome.exe"];
/// Their programs' names.
pub const PROGRAMS: [&str; 2] = ["msedge.exe", "chrome.exe"];
const PROGRAM_FOLDERS: [&str; 3] = ["ProgramFiles(x86)", "ProgramFiles", "LOCALAPPDATA"];

/// The browser the window is opened with; None when the PC has neither.
pub fn browser() -> Option<PathBuf> {
    let folders: Vec<PathBuf> = PROGRAM_FOLDERS.iter().filter_map(std::env::var_os).map(PathBuf::from).collect();
    browser_in(&folders, &|file| file.is_file())
}

fn browser_in(folders: &[PathBuf], there: &dyn Fn(&Path) -> bool) -> Option<PathBuf> {
    BROWSERS.iter().flat_map(|browser| folders.iter().map(move |folder| folder.join(browser))).find(|file| there(file))
}

/// What the browser is started with: the page as a window without tabs, in the profile folder `profile`.
pub fn arguments(profile: &Path) -> String {
    format!("--app={PAGE} --user-data-dir=\"{}\" --no-first-run --no-default-browser-check", profile.display())
}

/// Whether a program that names itself `id` to Windows' media controls is our window. A browser puts the
/// name of its profile folder into what it calls itself, unless that is the usual one: the window is
/// `MSEdge.music.youtube.com_/.ytmusic.Default`, the listener's own browser `MSEdge` or `Chrome`, and
/// YouTube Music opened or installed as an app in that has no `ytmusic` in it.
pub fn is_session(id: &str) -> bool {
    id.trim().to_ascii_lowercase().split('.').skip(1).any(|part| part == FOLDER)
}

/// The first process of the window's browser: the one that keeps the profile folder `profile`.
pub fn first_process(profile: &Path) -> Option<u32> {
    // The title is the folder as the browser writes it: with Windows' own slashes only.
    let title = profile.display().to_string().replace('/', "\\");
    unsafe {
        let keeper = FindWindowExW(Some(HWND_MESSAGE), None, KEEPER, &HSTRING::from(title)).ok()?;
        let mut pid = 0u32;
        GetWindowThreadProcessId(keeper, Some(&raw mut pid));
        (pid != 0).then_some(pid)
    }
}

/// Process `first` and those of its program that it, or one of them, started: each process of the PC is
/// given as its id, its parent's id and its program's name. Another browser of the same make is not in it:
/// nothing of ours started it.
pub fn tree(first: u32, processes: &[(u32, u32, String)]) -> Vec<u32> {
    let Some((_, _, program)) = processes.iter().find(|(id, ..)| *id == first) else {
        return Vec::new();
    };
    let mut ours = vec![first];
    let mut at = 0;
    while at < ours.len() {
        let parent = ours[at];
        let started: Vec<u32> = processes.iter().filter(|(id, by, name)| *by == parent && !ours.contains(id) && name.eq_ignore_ascii_case(program)).map(|(id, ..)| *id).collect();
        ours.extend(started);
        at += 1;
    }
    ours
}

/// The processes of the listener's own browsers, `ours` being the window's.
pub fn others(ours: &[u32], processes: &[(u32, u32, String)]) -> Vec<u32> {
    processes.iter().filter(|(id, _, name)| !ours.contains(id) && PROGRAMS.iter().any(|program| name.eq_ignore_ascii_case(program))).map(|(id, ..)| *id).collect()
}

/// The windows on the screen (or minimised) of process `pid`.
fn windows_of(pid: u32) -> Vec<HWND> {
    struct Look {
        pid: u32,
        found: Vec<HWND>,
    }
    unsafe extern "system" fn each(window: HWND, look: LPARAM) -> BOOL {
        unsafe {
            let look = &mut *(look.0 as *mut Look);
            let mut pid = 0u32;
            GetWindowThreadProcessId(window, Some(&raw mut pid));
            if pid == look.pid && IsWindowVisible(window).as_bool() && GetWindowTextLengthW(window) > 0 {
                let mut class = [0u16; 64];
                let length = GetClassNameW(window, &mut class).max(0) as usize;
                if String::from_utf16_lossy(&class[..length]) == WINDOW {
                    look.found.push(window);
                }
            }
        }
        true.into()
    }
    let mut look = Look { pid, found: Vec::new() };
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM(&raw mut look as isize));
    }
    look.found
}

/// Whether process `pid` has a window, minimised or not.
pub fn has_window(pid: u32) -> bool {
    !windows_of(pid).is_empty()
}

/// Brings the window to the front, or opens it: at the listener's press, never by itself. Gives what was
/// done, for the log.
pub fn show(profile: &Path) -> Result<String, String> {
    if let Some(window) = first_process(profile).and_then(|pid| windows_of(pid).first().copied()) {
        unsafe {
            if IsIconic(window).as_bool() {
                let _ = ShowWindow(window, SW_RESTORE);
            }
            let front = SetForegroundWindow(window).as_bool();
            return Ok(format!("brought to the front{}", if front { "" } else { " (Windows only lit its button on the taskbar)" }));
        }
    }
    open(profile, 1)
}

/// Opens the window, coming up as `show` says (as Windows counts that: 1 as usual, 7 minimised and without
/// taking the front). The browser it is opened with is the first there is of `BROWSERS`.
pub fn open(profile: &Path, show: i32) -> Result<String, String> {
    let browser = browser().ok_or("neither Microsoft Edge nor Google Chrome is on this PC")?;
    std::fs::create_dir_all(profile).map_err(|error| format!("its folder {} could not be made: {error}", profile.display()))?;
    // Outside the game's job where the game is in one: it is the listener's window, and stays when the game goes.
    let how = crate::desktop::start_outside(&browser.display().to_string(), &arguments(profile), 0, show).map_err(|error| format!("{} did not start: {error}", browser.display()))?;
    Ok(format!("opened with {}, {how}", browser.display()))
}

/// Asks the window to close, as its own close button does. For the check program, which closes what it
/// opened; the station never closes the listener's window.
pub fn close(profile: &Path) -> usize {
    let windows = first_process(profile).map(windows_of).unwrap_or_default();
    windows.iter().filter(|window| unsafe { PostMessageW(Some(**window), WM_CLOSE, WPARAM(0), LPARAM(0)).is_ok() }).count()
}

/// The two first rows of the Settings page while this is the source, in the place of the account's.
pub fn rows(open: bool, take: &str) -> [Row; 2] {
    let window = if open {
        ("Open", format!("Its sound goes to the car radio while you listen. {take} brings it to the front: pick your music there."))
    } else {
        ("Not open", format!("{take} opens it in a browser window of its own. Sign in there or not, and play something."))
    };
    [
        Row { title: "YouTube Music window", state: window.0.to_string(), about: window.1, good: open },
        Row { title: "Library", state: "In its window".to_string(), about: "YouTube Music gives other programs no library: songs, playlists and search are in its window.".to_string(), good: true },
    ]
}

/// Told to a listener who asks for something that is only in the window.
pub const IN_ITS_WINDOW: &str = "Shuffle, repeat and the queue are in the YouTube Music window";
pub const NO_LIBRARY: &str = "YouTube Music gives other programs no library: pick it in its window";
pub const OPENING: &str = "Opening YouTube Music: play something in it";
pub const PICK: &str = "Play something in its window";
pub const NO_BROWSER: &str = "YouTube Music needs Microsoft Edge or Google Chrome on this PC";
pub const OPEN_IT: &str = "YouTube Music is not open: open it in the radio menu's panel";

/// The player's side of the panel while this is the source: nothing is told of shuffle, repeat, the queue.
pub fn view() -> Arc<View> {
    Arc::new(View { version: u32::MAX, needs: Needs::Window, ..View::default() })
}

const INK: Color = [22, 20, 34, 255];
const FACE: Color = [255, 176, 120, 255];

/// The source's own sign, nobody's logo: a window with three level bars in it.
pub fn draw_sign(canvas: &mut Canvas, x: f32, y: f32, size: f32) {
    let area = |left: f32, top: f32, wide: f32, tall: f32| [(x + size * left).round() as i32, (y + size * top).round() as i32, (size * wide).round() as i32, (size * tall).round() as i32];
    canvas.round(area(0.02, 0.1, 0.96, 0.8), size * 0.1, FACE);
    canvas.round(area(0.07, 0.27, 0.86, 0.58), size * 0.06, INK);
    for at in [0.09, 0.17, 0.25] {
        canvas.circle(x + size * at, y + size * 0.185, size * 0.026, INK);
    }
    for (left, tall) in [(0.28, 0.22), (0.445, 0.4), (0.61, 0.14)] {
        canvas.round(area(left, 0.56 - tall / 2.0, 0.11, tall), size * 0.055, FACE);
    }
}

/// The station's tile on the radio menu while this is the source, as a PNG.
pub fn tile() -> Option<Vec<u8>> {
    const SIDE: u32 = crate::logo::SIZE;
    // Drawn large and made small: smooth edges.
    let mut canvas = Canvas::new(SIDE * 4, SIDE * 4);
    canvas.fill([0, 0, SIDE as i32 * 4, SIDE as i32 * 4], INK);
    let side = (SIDE * 4) as f32;
    draw_sign(&mut canvas, side * 0.16, side * 0.16, side * 0.68);
    let large = image::RgbaImage::from_raw(canvas.width, canvas.height, canvas.pixels)?;
    let small = image::imageops::resize(&large, SIDE, SIDE, image::imageops::FilterType::Triangle);
    let mut png = std::io::Cursor::new(Vec::new());
    small.write_to(&mut png, image::ImageFormat::Png).ok()?;
    Some(png.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn process(id: u32, parent: u32, name: &str) -> (u32, u32, String) {
        (id, parent, name.to_string())
    }

    #[test]
    fn the_windows_processes_are_told_from_the_listeners_own_browser_of_the_same_make() {
        let all = [
            process(4, 0, "System"),
            process(900, 700, "explorer.exe"),
            // The listener's own Edge, with a sound process of its own.
            process(100, 900, "msedge.exe"),
            process(110, 100, "msedge.exe"),
            process(120, 100, "msedge.exe"),
            // The window's, started by the game, which another browser's process happens to be older than.
            process(200, 50, "msedge.exe"),
            process(210, 200, "msedge.exe"),
            process(220, 200, "MSEDGE.EXE"),
            process(221, 220, "msedge.exe"),
            process(230, 200, "identity_helper.exe"),
            process(300, 900, "chrome.exe"),
        ];
        let mut ours = tree(200, &all);
        ours.sort_unstable();
        assert_eq!(ours, [200, 210, 220, 221]);
        assert_eq!(others(&ours, &all), [100, 110, 120, 300]);
        assert!(BROWSERS.iter().zip(PROGRAMS).all(|(file, name)| file.ends_with(name)));
        assert_eq!(tree(999, &all), Vec::<u32>::new());
        // Numbers used over again so that two name each other as their parent: it ends all the same.
        assert_eq!(tree(1, &[process(1, 2, "msedge.exe"), process(2, 1, "msedge.exe")]), [1, 2]);
    }

    #[test]
    fn the_window_is_told_from_the_listeners_own_browser_by_its_name_for_the_media_controls() {
        // The first two as Edge and Chrome 159 were seen to name it.
        for id in ["MSEdge.music.youtube.com_/.ytmusic.Default", "Chrome.music.youtube.com_/.ytmusic.Default", "MSEdge.ytmusic.Profile1"] {
            assert!(is_session(id), "{id}");
        }
        for id in ["MSEdge", "Chrome", "Chrome.music.youtube.com_/", "MSEdge.music.youtube.com_/.UserData.Profile1", "Chrome._crx_cinhimbnkkaeohfgghhklpknlkffjgod", "SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify", "ytmusic", "Chrome.ytmusic2.Default", ""] {
            assert!(!is_session(id), "{id}");
        }
    }

    #[test]
    fn the_browser_is_edge_or_else_chrome_and_is_given_a_profile_folder_of_its_own() {
        let folders = [PathBuf::from(r"C:\Program Files (x86)"), PathBuf::from(r"C:\Program Files")];
        let edge = PathBuf::from(r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe");
        let chrome = PathBuf::from(r"C:\Program Files\Google\Chrome\Application\chrome.exe");
        assert_eq!(browser_in(&folders, &|_| true), Some(edge));
        assert_eq!(browser_in(&folders, &|file| file == chrome), Some(chrome.clone()));
        assert_eq!(browser_in(&folders, &|_| false), None);
        let line = arguments(Path::new(r"D:\My Games\plugins\radio\ytmusic"));
        assert!(line.starts_with("--app=https://music.youtube.com ") && line.contains(r#"--user-data-dir="D:\My Games\plugins\radio\ytmusic""#) && line.contains("--no-first-run"), "{line}");
    }

    #[test]
    fn the_rows_name_the_button_and_say_that_there_is_no_library() {
        let [window, library] = rows(false, "A");
        assert_eq!((window.state.as_str(), window.good), ("Not open", false));
        assert!(window.about.starts_with("A opens it"));
        assert!(library.about.contains("no library"));
        assert!(rows(true, "Enter")[0].good && rows(true, "Enter")[0].about.contains("Enter brings it to the front"));
    }

    #[test]
    fn the_tile_is_a_picture_of_the_size_the_game_wants() {
        let image = image::load_from_memory(&tile().expect("a tile")).expect("a picture").into_rgba8();
        assert_eq!(image.dimensions(), (crate::logo::SIZE, crate::logo::SIZE));
        // Dark ground at the corner, the window's face at its head.
        assert_eq!(image.get_pixel(3, 3).0, INK);
        assert_eq!(image.get_pixel(128, 72).0, FACE);
    }
}
