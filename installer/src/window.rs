//! The window: one page at a time, drawn by ui.rs, worked with the mouse or the keys.

use crate::{
    checks::{Inside, State},
    find,
    hash::HashCache,
    install::{self, Done, Fail},
    loader,
    names::TITLE,
    payload::Payload,
    picker,
    runners,
    ui::{self, Frame, Id, Page, Painter, Tone, View},
    win::{self, from_wide, wide},
};
use std::{
    cell::RefCell,
    ffi::c_void,
    path::PathBuf,
    ptr::{null, null_mut},
    sync::{Arc, Mutex},
};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM},
    Graphics::{
        Dwm::DwmSetWindowAttribute,
        Gdi::{BeginPaint, EndPaint, GetMonitorInfoW, InvalidateRect, MonitorFromWindow, MONITORINFO, PAINTSTRUCT},
    },
    System::{Com::CoInitializeEx, LibraryLoader::GetModuleHandleW},
    UI::{
        HiDpi::{AdjustWindowRectExForDpi, GetDpiForWindow, SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2},
        Input::KeyboardAndMouse::{GetKeyState, ReleaseCapture, SetCapture, TrackMouseEvent, TRACKMOUSEEVENT},
        Shell::{DragFinish, DragQueryFileW},
        WindowsAndMessaging::{
            CreateIconFromResourceEx, CreateWindowExW, DefWindowProcW, DispatchMessageW, GetClientRect, GetMessageW, KillTimer, LoadCursorW, MessageBoxW,
            PostMessageW, PostQuitMessage, RegisterClassExW, SendMessageW, SetTimer, SetWindowPos, ShowWindow, TranslateMessage, IDC_ARROW, MSG, WNDCLASSEXW,
        },
    },
};

// The messages of Windows this window answers, by their numbers in the Windows headers.
const WM_DESTROY: u32 = 0x0002;
const WM_SIZE: u32 = 0x0005;
const WM_PAINT: u32 = 0x000F;
const WM_ERASEBKGND: u32 = 0x0014;
const WM_SETICON: u32 = 0x0080;
const WM_KEYDOWN: u32 = 0x0100;
const WM_TIMER: u32 = 0x0113;
const WM_MOUSEMOVE: u32 = 0x0200;
const WM_LBUTTONDOWN: u32 = 0x0201;
const WM_LBUTTONUP: u32 = 0x0202;
const WM_MOUSEWHEEL: u32 = 0x020A;
const WM_DROPFILES: u32 = 0x0233;
const WM_MOUSELEAVE: u32 = 0x02A3;
const WM_DPICHANGED: u32 = 0x02E0;
/// Our own: the download got further (bytes there, bytes expected).
const PROGRESS: u32 = 0x8001;
/// Our own: the download ended, well or not.
const FETCHED: u32 = 0x8002;

/// A window with a title bar, a close and a minimise button, and a fixed size.
const STYLE: u32 = 0x00C0_0000 | 0x0008_0000 | 0x0002_0000;
/// Files and folders can be dropped on it.
const EX_STYLE: u32 = 0x10;
const TIMER: usize = 1;

/// What is left to do after a message, once the window's data is no longer held.
enum Then {
    Nothing,
    /// Show the folder picker. It runs its own loop of messages, which must reach this window.
    Browse,
    Quit,
}

struct App {
    window: HWND,
    painter: Option<Painter>,
    view: View,
    frame: Frame,
    hashes: HashCache,
    inside: Option<Inside>,
    folder: Option<PathBuf>,
    /// Where on the scroll bar's handle the mouse holds it.
    grabbed: Option<f32>,
    /// Windows was asked to say when the mouse leaves.
    tracking: bool,
    /// Where the download thread leaves what it fetched.
    fetched: Arc<Mutex<Option<Result<Vec<u8>, String>>>>,
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

/// Works on the window's data, unless a message came in while an earlier one still holds it.
fn with_app<R>(work: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|cell| {
        let mut app = cell.try_borrow_mut().ok()?;
        app.as_mut().map(work)
    })
}

impl App {
    fn new(window: HWND, named: Option<PathBuf>) -> App {
        let payload = Payload::embedded();
        let inside = Inside::of(&payload);
        let mut hashes = HashCache::default();
        let state = State::look(None, false, inside.as_ref(), &mut hashes);
        let mut app =
            App { window, painter: None, view: View::new(state, &payload), frame: Frame::default(), hashes, inside, folder: None, grabbed: None, tracking: false, fetched: Arc::default() };
        match named {
            Some(folder) => app.choose(folder),
            None => app.offer(find::engines()),
        }
        app
    }

    /// Whether the engine in the chosen folder runs right now.
    fn running(&self) -> bool {
        self.folder.as_deref().is_some_and(find::engine_running)
    }

    fn repaint(&self) {
        // Without a window (in the tests) the call would redraw the whole screen.
        if self.window.is_null() {
            return;
        }
        // SAFETY: the window is alive as long as this data is.
        unsafe { InvalidateRect(self.window, null(), 0) };
    }

    fn scale(&self) -> f32 {
        self.painter.as_ref().map(|painter| painter.scale).unwrap_or(1.0)
    }

    /// Looks at the game folder again. Says whether anything changed.
    fn look(&mut self) -> bool {
        let running = self.running();
        let state = State::look(self.folder.as_deref(), running, self.inside.as_ref(), &mut self.hashes);
        let changed = state != self.view.state;
        self.view.state = state;
        changed
    }

    fn say(&mut self, tone: Tone, words: String) {
        self.view.message = Some((tone, words));
    }

    fn open(&mut self, page: Page) {
        self.view.page = page;
        self.view.scroll = 0.0;
        self.view.accept = false;
        self.view.purge = false;
        self.view.focus = None;
        self.view.message = None;
    }

    fn message(&mut self, message: u32, wparam: WPARAM, lparam: LPARAM) -> Option<(LRESULT, Then)> {
        let point = ((lparam & 0xFFFF) as i16 as f32, ((lparam >> 16) & 0xFFFF) as i16 as f32);
        let mut then = Then::Nothing;
        match message {
            WM_PAINT => self.paint(),
            WM_ERASEBKGND => return Some((1, Then::Nothing)),
            WM_SIZE => self.repaint(),
            WM_DPICHANGED => self.rescale(wparam, lparam),
            WM_TIMER => self.tick(),
            WM_MOUSEMOVE => self.mouse_move(point),
            WM_MOUSELEAVE => self.mouse_left(),
            WM_LBUTTONDOWN => self.mouse_down(point),
            WM_LBUTTONUP => then = self.mouse_up(point),
            WM_MOUSEWHEEL => self.scroll_to(self.view.scroll - ((wparam >> 16) & 0xFFFF) as i16 as f32 / 120.0 * 60.0 * self.scale()),
            WM_KEYDOWN => then = self.key(wparam as u32),
            WM_DROPFILES => self.dropped(wparam),
            PROGRESS => self.progress(wparam as u64, lparam as u64),
            FETCHED => self.fetched(),
            WM_DESTROY => {
                // SAFETY: the timer was set on this window.
                unsafe { KillTimer(self.window, TIMER) };
                then = Then::Quit;
            }
            _ => return None,
        }
        Some((0, then))
    }

    /// Draws the page into the picture and copies the picture onto the window.
    fn paint(&mut self) {
        // SAFETY: BeginPaint and EndPaint belong together, and the structures are plain data
        // that the calls fill.
        unsafe {
            let mut paint: PAINTSTRUCT = std::mem::zeroed();
            let target = BeginPaint(self.window, &mut paint);
            let mut inside = RECT { left: 0, top: 0, right: 0, bottom: 0 };
            GetClientRect(self.window, &mut inside);
            let size = (inside.right, inside.bottom);
            if self.painter.as_ref().map(|painter| (painter.width, painter.height)) != Some(size) {
                self.painter = Painter::new(size.0, size.1, size.0 as f32 / ui::WIDTH);
            }
            if let Some(painter) = self.painter.as_mut() {
                self.frame = ui::draw(painter, &self.view);
                if self.view.scroll > self.frame.scroll_max {
                    self.view.scroll = self.frame.scroll_max;
                    self.frame = ui::draw(painter, &self.view);
                }
                painter.show(target);
            }
            EndPaint(self.window, &paint);
        }
    }

    /// The window was moved to a monitor with another scale: it takes the size that fits there.
    fn rescale(&mut self, wparam: WPARAM, lparam: LPARAM) {
        let dpi = (wparam & 0xFFFF) as u32;
        // SAFETY: with this message Windows passes a rectangle that lives until the answer.
        unsafe {
            let suggested = &*(lparam as *const RECT);
            let (width, height) = outer_size(dpi);
            SetWindowPos(self.window, null_mut(), suggested.left, suggested.top, width, height, 0x4 | 0x10);
        }
        self.repaint();
    }

    /// Once a second: the folder and the running game are looked at again.
    fn tick(&mut self) {
        if self.view.busy.is_none() && self.look() {
            self.view.message = None;
            self.repaint();
        }
    }

    /// What can be pressed at a point.
    fn under(&self, point: (f32, f32)) -> Option<Id> {
        self.frame.hits.iter().rev().find(|hit| hit.enabled && hit.area.contains(point.0, point.1)).map(|hit| hit.id)
    }

    fn enabled(&self, id: Id) -> bool {
        self.frame.hits.iter().any(|hit| hit.id == id && hit.enabled)
    }

    fn mouse_move(&mut self, point: (f32, f32)) {
        if !self.tracking {
            let mut ask = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: 2, hwndTrack: self.window, dwHoverTime: 0 };
            // SAFETY: the structure is filled in full and names this window.
            self.tracking = unsafe { TrackMouseEvent(&mut ask) } != 0;
        }
        if let Some(hold) = self.grabbed {
            self.drag(point.1 - hold);
            return;
        }
        let hover = self.under(point);
        if hover != self.view.hover {
            self.view.hover = hover;
            self.repaint();
        }
    }

    fn mouse_left(&mut self) {
        self.tracking = false;
        if self.view.hover.take().is_some() {
            self.repaint();
        }
    }

    /// Moves the scroll bar's handle so that its top is at `top`.
    fn drag(&mut self, top: f32) {
        if let (Some(track), Some(thumb)) = (self.frame.track, self.frame.thumb) {
            self.scroll_to((top - track.y) / (track.h - thumb.h).max(1.0) * self.frame.scroll_max);
        }
    }

    fn scroll_to(&mut self, to: f32) {
        let to = to.clamp(0.0, self.frame.scroll_max.max(0.0));
        if to != self.view.scroll {
            self.view.scroll = to;
            self.repaint();
        }
    }

    fn mouse_down(&mut self, point: (f32, f32)) {
        // SAFETY: the window is alive.
        unsafe { SetCapture(self.window) };
        let reach = 8.0 * self.scale();
        if let (Some(track), Some(thumb)) = (self.frame.track, self.frame.thumb) {
            if thumb.grown(reach).contains(point.0, point.1) {
                self.grabbed = Some(point.1 - thumb.y);
                return;
            }
            if track.grown(reach).contains(point.0, point.1) {
                self.grabbed = Some(thumb.h / 2.0);
                self.drag(point.1 - thumb.h / 2.0);
                return;
            }
        }
        self.view.pressed = self.under(point);
        self.view.focus = None;
        self.repaint();
    }

    fn mouse_up(&mut self, point: (f32, f32)) -> Then {
        // SAFETY: the call takes nothing.
        unsafe { ReleaseCapture() };
        self.grabbed = None;
        let pressed = self.view.pressed.take();
        self.repaint();
        match pressed {
            Some(id) if self.under(point) == Some(id) => self.press(id),
            _ => Then::Nothing,
        }
    }

    /// The keys: Tab walks the buttons, Enter and Space press, Esc goes back, the arrows scroll.
    fn key(&mut self, key: u32) -> Then {
        let (line, page) = (40.0 * self.scale(), 330.0 * self.scale());
        match key {
            // SAFETY: the call takes a key's number.
            0x09 => self.move_focus(unsafe { GetKeyState(0x10) } < 0),
            0x0D => return self.press_if_enabled(self.view.focus.or(self.main_button())),
            0x20 => return self.press_if_enabled(self.view.focus),
            0x1B if self.view.page != Page::Main => return self.press(Id::Back),
            0x26 => self.scroll_to(self.view.scroll - line),
            0x28 => self.scroll_to(self.view.scroll + line),
            0x21 => self.scroll_to(self.view.scroll - page),
            0x22 => self.scroll_to(self.view.scroll + page),
            0x24 => self.scroll_to(0.0),
            0x23 => self.scroll_to(f32::MAX),
            _ => {}
        }
        Then::Nothing
    }

    /// The button Enter presses when no button is chosen. Removing is never pressed that way.
    fn main_button(&self) -> Option<Id> {
        match self.view.page {
            Page::Main => Some(Id::Main),
            Page::Disclaimer => Some(Id::Confirm),
            Page::Remove | Page::Choose => None,
        }
    }

    fn press_if_enabled(&mut self, id: Option<Id>) -> Then {
        match id {
            Some(id) if self.enabled(id) => self.press(id),
            _ => Then::Nothing,
        }
    }

    fn move_focus(&mut self, back: bool) {
        let ids: Vec<Id> = self.frame.hits.iter().filter(|hit| hit.enabled).map(|hit| hit.id).collect();
        if ids.is_empty() {
            return;
        }
        let at = self.view.focus.and_then(|focus| ids.iter().position(|id| *id == focus));
        let next = match (at, back) {
            (None, false) => 0,
            (None, true) => ids.len() - 1,
            (Some(at), false) => (at + 1) % ids.len(),
            (Some(at), true) => (at + ids.len() - 1) % ids.len(),
        };
        self.view.focus = Some(ids[next]);
        self.repaint();
    }

    fn press(&mut self, id: Id) -> Then {
        if self.view.busy.is_some() {
            return Then::Nothing;
        }
        match id {
            Id::Browse => return Then::Browse,
            Id::Others => self.open(Page::Choose),
            Id::Pick(index) => {
                self.folder = self.view.choices.get(index).map(|found| found.folder.clone());
                self.open(Page::Main);
                self.look();
            }
            Id::Check => {
                self.look();
                let tone = if self.view.state.ready() { Tone::Good } else { Tone::Plain };
                self.say(tone, self.view.state.next_step());
            }
            Id::Main => match self.view.state.blocker() {
                Some(fail) => self.say(Tone::Bad, fail.sentence()),
                None if self.view.state.needs_disclaimer() => self.open(Page::Disclaimer),
                None => self.install(false),
            },
            Id::Confirm if self.view.accept => self.install(true),
            Id::Confirm => {}
            Id::Accept => self.view.accept = !self.view.accept,
            Id::Purge => self.view.purge = !self.view.purge,
            Id::Remove => self.open(Page::Remove),
            Id::DoRemove => self.remove(),
            Id::Back => self.open(Page::Main),
            Id::GetLoader => self.fetch(),
        }
        self.repaint();
        Then::Nothing
    }

    fn install(&mut self, accepted: bool) {
        let Some(folder) = self.folder.clone() else { return };
        let outcome = install::install(&folder, &Payload::embedded(), accepted, self.running(), &win::now());
        self.finish(outcome, true);
    }

    fn remove(&mut self) {
        let Some(folder) = self.folder.clone() else { return };
        let outcome = install::remove(&folder, self.view.purge, self.running());
        self.finish(outcome, false);
    }

    /// Back to the first page, with a sentence that says how it went.
    fn finish(&mut self, outcome: Result<Done, Fail>, name_next_step: bool) {
        self.open(Page::Main);
        self.look();
        match outcome {
            Ok(done) => {
                let mut words = done.lines.last().cloned().unwrap_or_default();
                if name_next_step {
                    let next = self.view.state.next_step();
                    words = format!("{words} {}", next.strip_prefix("All set. ").unwrap_or(&next));
                }
                self.say(Tone::Good, words);
            }
            Err(fail) => self.say(Tone::Bad, fail.sentence()),
        }
    }

    /// Starts the download of the loader on a thread of its own, so that the window stays alive.
    fn fetch(&mut self) {
        if let Some(fail) = self.view.state.blocker().filter(|fail| matches!(fail, Fail::NoGame | Fail::ViceMods | Fail::Running | Fail::OtherLoader(_))) {
            self.say(Tone::Bad, fail.sentence());
            return;
        }
        let place = self.fetched.clone();
        let window = self.window as isize;
        let work = move || {
            // SAFETY: posting to a window that is gone by then does nothing.
            let fetched = loader::download(&mut |there, expected| unsafe {
                PostMessageW(window as HWND, PROGRESS, there as usize, expected as isize);
            });
            if let Ok(mut slot) = place.lock() {
                *slot = Some(fetched);
            }
            // SAFETY: as above.
            unsafe { PostMessageW(window as HWND, FETCHED, 0, 0) };
        };
        match std::thread::Builder::new().spawn(work) {
            Ok(_) => {
                self.view.message = None;
                self.progress(0, 0);
            }
            Err(error) => self.say(Tone::Bad, format!("The download could not be started: {error}. Close other programs and try again.")),
        }
    }

    fn progress(&mut self, there: u64, expected: u64) {
        let total = if expected > 0 { expected } else { (loader::SIZE_MB as u64) << 20 };
        let words = format!("Fetching the VISE loader from {}: {} of {} MB.", loader::HOST, there >> 20, (total + (1 << 19)) >> 20);
        self.view.busy = Some((words, there as f32 / total as f32));
        self.repaint();
    }

    /// The download ended: its hash is checked and the loader is unpacked into the game folder.
    fn fetched(&mut self) {
        self.view.busy = None;
        let fetched = self.fetched.lock().ok().and_then(|mut slot| slot.take());
        let outcome = match (fetched, self.folder.clone()) {
            (Some(Ok(bundle)), Some(folder)) => install::add_loader(&folder, &bundle, loader::SHA256, self.running(), &win::now()),
            (Some(Err(words)), _) => Err(Fail::Download(words)),
            _ => return,
        };
        self.finish(outcome, true);
    }

    /// A folder was named, picked or dropped: the engine in it or near it is taken. Of several the
    /// person chooses. Without one the folder stays, so that the page can say what is missing.
    fn choose(&mut self, picked: PathBuf) {
        let search = runners::search(&picked, runners::local_app_data().as_deref());
        if search.found.is_empty() {
            self.view.choices.clear();
            self.folder = Some(picked);
            self.open(Page::Main);
            self.look();
            if search.cut {
                self.say(Tone::Plain, "There are too many folders in this one to look through them all. Choose the folder of the program you start the game with.".into());
            }
            self.repaint();
        } else {
            self.offer(search.found);
        }
    }

    /// Takes the one engine that was found, or shows them all to choose from.
    fn offer(&mut self, found: Vec<runners::Found>) {
        self.folder = match &found[..] {
            [one] => Some(one.folder.clone()),
            _ => None,
        };
        self.open(if found.len() > 1 { Page::Choose } else { Page::Main });
        self.view.choices = found;
        self.look();
        self.repaint();
    }

    fn dropped(&mut self, drop: WPARAM) {
        let mut name = [0u16; 1024];
        // SAFETY: with this message Windows passes a handle to what was dropped. It is asked
        // for the first name, into a buffer of the length given, and then freed.
        unsafe {
            DragQueryFileW(drop as *mut c_void, 0, name.as_mut_ptr(), name.len() as u32);
            DragFinish(drop as *mut c_void);
        }
        let path = PathBuf::from(from_wide(&name));
        if path.as_os_str().is_empty() || self.view.busy.is_some() {
            return;
        }
        self.choose(path);
    }
}

/// The window's outer size for a monitor's dots per inch.
fn outer_size(dpi: u32) -> (i32, i32) {
    let scale = dpi.max(96) as f32 / 96.0;
    let mut frame = RECT { left: 0, top: 0, right: (ui::WIDTH * scale).round() as i32, bottom: (ui::HEIGHT * scale).round() as i32 };
    // SAFETY: the call changes the rectangle it is given.
    unsafe { AdjustWindowRectExForDpi(&mut frame, STYLE, 0, EX_STYLE, dpi.max(96)) };
    (frame.right - frame.left, frame.bottom - frame.top)
}

/// Sizes the window for its monitor and puts it in the middle of it.
unsafe fn place(window: HWND) {
    let (width, height) = outer_size(GetDpiForWindow(window));
    let mut monitor: MONITORINFO = std::mem::zeroed();
    monitor.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
    let (mut left, mut top) = (80, 60);
    if GetMonitorInfoW(MonitorFromWindow(window, 2), &mut monitor) != 0 {
        let work = monitor.rcWork;
        left = work.left + ((work.right - work.left - width) / 2).max(0);
        top = work.top + ((work.bottom - work.top - height) / 2).max(0);
    }
    SetWindowPos(window, null_mut(), left, top, width, height, 0x4 | 0x10);
}

/// A dark title bar, and the sign as the window's icon.
unsafe fn dress(window: HWND) {
    let dark: i32 = 1;
    DwmSetWindowAttribute(window, 20, (&dark as *const i32).cast(), 4);
    for (which, size) in [(1usize, 48usize), (0, 24)] {
        let file = ui::sign_png(size);
        let icon = CreateIconFromResourceEx(file.as_ptr(), file.len() as u32, 1, 0x0003_0000, size as i32, size as i32, 0);
        if !icon.is_null() {
            SendMessageW(window, WM_SETICON, which, icon as isize);
        }
    }
}

fn browse(window: HWND) {
    if let Some(picked) = picker::folder(window, "Choose the folder of the program you start the game with") {
        with_app(|app| app.choose(picked));
    }
}

unsafe extern "system" fn procedure(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match with_app(|app| app.message(message, wparam, lparam)).flatten() {
        Some((answer, then)) => {
            match then {
                Then::Browse => browse(window),
                Then::Quit => PostQuitMessage(0),
                Then::Nothing => {}
            }
            answer
        }
        None => DefWindowProcW(window, message, wparam, lparam),
    }
}

/// Opens the window and stays until it is closed. Gives the number the program ends with.
/// `folder`: the game folder to start with. Without one it is looked for.
pub fn run(folder: Option<PathBuf>) -> i32 {
    let (class, title) = (wide("SpotifyForGtaViSetup"), wide(&format!("{TITLE} Setup")));
    // SAFETY: the texts end in a zero and outlive the window, the class names the procedure
    // above, and every handle is checked before it is used.
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        CoInitializeEx(null(), 2);
        let instance = GetModuleHandleW(null());
        let mut kind: WNDCLASSEXW = std::mem::zeroed();
        kind.cbSize = std::mem::size_of::<WNDCLASSEXW>() as u32;
        kind.style = 3;
        kind.lpfnWndProc = Some(procedure);
        kind.hInstance = instance;
        kind.hCursor = LoadCursorW(null_mut(), IDC_ARROW);
        kind.lpszClassName = class.as_ptr();
        let registered = RegisterClassExW(&kind) != 0;
        let window = CreateWindowExW(EX_STYLE, class.as_ptr(), title.as_ptr(), STYLE, i32::MIN, i32::MIN, 800, 700, null_mut(), null_mut(), instance, null());
        if !registered || window.is_null() {
            let words = wide("The window could not be opened. Restart the PC and try again, or use the zip.");
            MessageBoxW(null_mut(), words.as_ptr(), title.as_ptr(), 0x10);
            return 1;
        }
        place(window);
        dress(window);
        APP.with(|cell| *cell.borrow_mut() = Some(App::new(window, folder)));
        SetTimer(window, TIMER, 1000, None);
        // Shown the way the shortcut or the program that started this one asks for.
        ShowWindow(window, 10);
        let mut message: MSG = std::mem::zeroed();
        while GetMessageW(&mut message, null_mut(), 0, 0) > 0 {
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
        APP.with(|cell| cell.borrow_mut().take());
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Folder;

    /// Draws the page as WM_PAINT does, so that there is something to press.
    fn drawn(app: &mut App) {
        let mut painter = Painter::new(ui::WIDTH as i32, ui::HEIGHT as i32, 1.0).expect("a picture");
        app.frame = ui::draw(&mut painter, &app.view);
        assert!(!app.frame.cut_off);
    }

    /// Presses the middle of a button, as the mouse does.
    fn press(app: &mut App, id: Id) {
        drawn(app);
        let area = app.frame.hits.iter().find(|hit| hit.id == id && hit.enabled).map(|hit| hit.area).expect("it can be pressed");
        let point = (area.x + area.w / 2.0, area.y + area.h / 2.0);
        assert_eq!(app.under(point), Some(id));
        app.press(id);
    }

    #[test]
    fn of_several_the_person_chooses_and_can_choose_again() {
        let root = Folder::new("window-several");
        root.put("a/bin/clancy.exe", b"engine");
        root.put("b/tequila.exe", b"engine");
        let mut app = App::new(null_mut(), Some(root.root().to_path_buf()));
        assert!(app.view.page == Page::Choose && app.folder.is_none());
        press(&mut app, Id::Pick(0));
        assert_eq!(app.folder, Some(root.path("a").join("bin")));
        assert_eq!(app.view.page, Page::Main);
        assert_eq!(app.view.state.checks()[0].text, "Clancy is in this folder (clancy.exe).");
        press(&mut app, Id::Others);
        press(&mut app, Id::Pick(1));
        assert_eq!(app.folder, Some(root.path("b")));
        // Back without a choice keeps what was chosen.
        press(&mut app, Id::Others);
        press(&mut app, Id::Back);
        assert_eq!(app.folder, Some(root.path("b")));
    }

    #[test]
    fn one_near_the_shown_folder_is_taken_at_once() {
        let root = Folder::new("window-one");
        root.put("Larp/bin/larp.exe", b"engine");
        root.put("empty/readme.txt", b"nothing");
        let mut app = App::new(null_mut(), Some(root.path("Larp")));
        assert_eq!((app.view.page, app.folder.clone()), (Page::Main, Some(root.path("Larp").join("bin"))));
        app.choose(root.path("Larp/bin/larp.exe"));
        assert!(app.view.state.game() && app.view.choices.len() == 1);
        app.choose(root.path("empty"));
        assert!(!app.view.state.game() && app.view.choices.is_empty());
        assert_eq!(app.folder, Some(root.path("empty")));
    }
}
