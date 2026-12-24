//! What the window shows. The same drawing makes the window and the PNG pictures of it.
//!
//! Shapes are drawn by canvas.rs, text by Windows (GDI) into the same pixels. Sizes are written
//! for a screen at 100% and multiplied by the scale of the monitor.

use crate::{
    canvas::{self, Canvas, Color, Rect},
    checks::{Action, Check, IniState, Inside, Installed, Loader, Mark, State},
    loader::{self, InTheWay},
    names::{DISCLAIMER_TXT, LOADER_FILES, TITLE},
    payload::Payload,
    runners::{Engine, Found, Kind},
    text::{blocks, Block},
    win::wide,
};
use std::{ffi::c_void, path::PathBuf, ptr::null_mut};
use windows_sys::Win32::{
    Foundation::RECT,
    Graphics::Gdi::{
        BitBlt, CreateCompatibleDC, CreateDIBSection, CreateFontW, DeleteDC, DeleteObject, DrawTextW, GdiFlush, IntersectClipRect, RestoreDC, SaveDC,
        SelectObject, SetBkMode, SetTextColor, BITMAPINFO, HBITMAP, HDC, HFONT, HGDIOBJ, SRCCOPY,
    },
};

/// The size of the window's inside at 100%.
pub const WIDTH: f32 = 760.0;
pub const HEIGHT: f32 = 660.0;

const BACK: Color = Color(0x0E0F14);
const CARD: Color = Color(0x171922);
const EDGE: Color = Color(0x2A2D3A);
const TEXT: Color = Color(0xF1F2F6);
const SOFT: Color = Color(0xC9CDD9);
const MUTED: Color = Color(0x9AA0B4);
const FAINT: Color = Color(0x73788C);
const ACCENT: Color = Color(0xFF6EB4);
const ON_ACCENT: Color = Color(0x1D0A13);
const GOOD: Color = Color(0x35D07F);
const GOOD_DIM: Color = Color(0x12301F);
const BAD: Color = Color(0xFF6B6B);
const BAD_DIM: Color = Color(0x3A1D21);
const NOTE: Color = Color(0xF2B84B);
const NOTE_DIM: Color = Color(0x35290F);
const DANGER: Color = Color(0xE5484D);
const FOCUS: Color = Color(0x8AB4FF);

// How a text is laid into its box.
const WRAP: u32 = 1;
const CENTER: u32 = 2;
/// One line, in the middle of the box's height.
const MIDDLE: u32 = 4;
/// One line, a long path shortened in its middle.
const PATH: u32 = 8;

#[derive(Clone, Copy)]
pub enum Font {
    Title = 0,
    Body = 1,
    Strong = 2,
    Small = 3,
}

/// The pixels of the window, with the fonts to write into them.
pub struct Painter {
    dc: HDC,
    bitmap: HBITMAP,
    before: HGDIOBJ,
    bits: *mut u32,
    fonts: [HFONT; 4],
    pub width: i32,
    pub height: i32,
    pub scale: f32,
    clip: Option<Rect>,
    /// A text was wider or taller than the room it was given.
    cut_off: bool,
}

impl Painter {
    /// A picture of this many pixels, for a screen scaled by `scale` (1 is 100%).
    pub fn new(width: i32, height: i32, scale: f32) -> Option<Painter> {
        if width <= 0 || height <= 0 {
            return None;
        }
        // SAFETY: every handle is checked before it is used and is freed in `drop`. The picture's
        // memory belongs to the bitmap and lives as long as it.
        unsafe {
            let dc = CreateCompatibleDC(null_mut());
            if dc.is_null() {
                return None;
            }
            let mut info: BITMAPINFO = std::mem::zeroed();
            info.bmiHeader.biSize = std::mem::size_of_val(&info.bmiHeader) as u32;
            info.bmiHeader.biWidth = width;
            info.bmiHeader.biHeight = -height;
            info.bmiHeader.biPlanes = 1;
            info.bmiHeader.biBitCount = 32;
            let mut bits: *mut c_void = null_mut();
            let bitmap = CreateDIBSection(dc, &info, 0, &mut bits, null_mut(), 0);
            if bitmap.is_null() || bits.is_null() {
                DeleteDC(dc);
                return None;
            }
            let before = SelectObject(dc, bitmap);
            SetBkMode(dc, 1);
            let face = wide("Segoe UI");
            let font = |size: f32, weight: i32| CreateFontW(-(size * scale).round() as i32, 0, 0, 0, weight, 0, 0, 0, 1, 0, 0, 5, 0, face.as_ptr());
            let fonts = [font(26.0, 600), font(15.0, 400), font(15.0, 600), font(13.0, 400)];
            Some(Painter { dc, bitmap, before, bits: bits.cast(), fonts, width, height, scale, clip: None, cut_off: false })
        }
    }

    fn canvas(&mut self) -> Canvas<'_> {
        // SAFETY: the bitmap has width times height pixels of 32 bits, and Windows is told to
        // finish its own drawing before the pixels are touched.
        let pixels = unsafe {
            GdiFlush();
            std::slice::from_raw_parts_mut(self.bits, (self.width * self.height) as usize)
        };
        Canvas { pixels, width: self.width as usize, height: self.height as usize, clip: self.clip }
    }

    fn flags(how: u32) -> u32 {
        const NO_PREFIX: u32 = 0x800;
        let mut flags = NO_PREFIX;
        if how & WRAP != 0 {
            flags |= 0x10;
        }
        if how & CENTER != 0 {
            flags |= 0x1;
        }
        if how & (MIDDLE | PATH) != 0 {
            flags |= 0x20 | 0x4;
        }
        flags
    }

    /// The width and height a text takes when it may be `width` wide.
    fn measure(&self, font: Font, text: &str, width: f32, how: u32) -> (f32, f32) {
        let text = wide(text);
        let mut area = RECT { left: 0, top: 0, right: width.round() as i32, bottom: 0 };
        // SAFETY: the text ends in a zero, and the font and the picture are alive.
        unsafe {
            SelectObject(self.dc, self.fonts[font as usize]);
            DrawTextW(self.dc, text.as_ptr(), -1, &mut area, Self::flags(how & !PATH) | 0x400);
        }
        (area.right as f32, area.bottom as f32)
    }

    /// Writes a text into a box.
    fn text(&mut self, font: Font, color: Color, area: Rect, text: &str, how: u32) {
        if text.is_empty() {
            return;
        }
        let (width, height) = self.measure(font, text, if how & WRAP != 0 { area.w } else { 100_000.0 }, how);
        if self.clip.is_none() && how & PATH == 0 && (width > area.w + 1.0 || height > area.h + 1.0) {
            self.cut_off = true;
        }
        let words = wide(text);
        let mut place = RECT { left: area.x.round() as i32, top: area.y.round() as i32, right: area.right().round() as i32, bottom: area.bottom().round() as i32 };
        let ink = (color.0 & 0xFF) << 16 | (color.0 & 0xFF00) | (color.0 >> 16) & 0xFF;
        let path = if how & PATH != 0 { 0x4000 } else { 0 };
        // SAFETY: as in `measure`. The clip set here is undone by RestoreDC.
        unsafe {
            let saved = SaveDC(self.dc);
            if let Some(clip) = self.clip {
                IntersectClipRect(self.dc, clip.x.round() as i32, clip.y.round() as i32, clip.right().round() as i32, clip.bottom().round() as i32);
            }
            SelectObject(self.dc, self.fonts[font as usize]);
            SetTextColor(self.dc, ink);
            DrawTextW(self.dc, words.as_ptr(), -1, &mut place, Self::flags(how) | path);
            RestoreDC(self.dc, saved);
        }
    }

    /// Copies the picture onto the window.
    pub fn show(&self, window: HDC) {
        // SAFETY: both pictures are alive and the copy stays inside both.
        unsafe { BitBlt(window, 0, 0, self.width, self.height, self.dc, 0, 0, SRCCOPY) };
    }

    pub fn png(&mut self) -> Vec<u8> {
        let (width, height) = (self.width as usize, self.height as usize);
        canvas::png(self.canvas().pixels, width, height, false)
    }

    /// A box at 100% sizes, as pixels of this picture.
    fn at(&self, x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect::new(x * self.scale, y * self.scale, w * self.scale, h * self.scale)
    }
}

impl Drop for Painter {
    fn drop(&mut self) {
        // SAFETY: the handles were made in `new` and are freed once.
        unsafe {
            SelectObject(self.dc, self.before);
            DeleteObject(self.bitmap);
            for font in self.fonts {
                DeleteObject(font);
            }
            DeleteDC(self.dc);
        }
    }
}

/// What can be pressed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Id {
    Browse,
    /// Back to the list of the engines that were found.
    Others,
    /// One of that list.
    Pick(usize),
    Check,
    Remove,
    Main,
    GetLoader,
    Accept,
    Back,
    Confirm,
    Purge,
    DoRemove,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Page {
    Main,
    /// Several engines were found: which one?
    Choose,
    Disclaimer,
    Remove,
}

/// How the sentence over the buttons is coloured.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tone {
    Plain,
    Good,
    Bad,
}

/// Everything the drawing depends on.
pub struct View {
    pub page: Page,
    pub state: State,
    /// The engines to choose from, when there are several.
    pub choices: Vec<Found>,
    /// What the last action said. Without it the next step is shown.
    pub message: Option<(Tone, String)>,
    pub accept: bool,
    pub purge: bool,
    /// How far the disclaimer is scrolled, in pixels.
    pub scroll: f32,
    pub hover: Option<Id>,
    pub pressed: Option<Id>,
    pub focus: Option<Id>,
    /// What is being fetched, and how far it is (0 to 1).
    pub busy: Option<(String, f32)>,
    pub disclaimer: Vec<Block>,
}

impl View {
    pub fn new(state: State, payload: &Payload) -> View {
        let words = String::from_utf8_lossy(payload.file(DISCLAIMER_TXT).unwrap_or_default()).to_string();
        View { page: Page::Main, state, choices: Vec::new(), message: None, accept: false, purge: false, scroll: 0.0, hover: None, pressed: None, focus: None, busy: None, disclaimer: blocks(&words) }
    }
}

pub struct Hit {
    pub id: Id,
    pub area: Rect,
    pub enabled: bool,
}

/// What the last drawing left for the mouse and the keys to work with.
#[derive(Default)]
pub struct Frame {
    pub hits: Vec<Hit>,
    /// How far the disclaimer can be scrolled.
    pub scroll_max: f32,
    /// The scroll bar's whole height, and its handle.
    pub track: Option<Rect>,
    pub thumb: Option<Rect>,
    pub cut_off: bool,
}

/// Draws the page the view is on.
pub fn draw(p: &mut Painter, view: &View) -> Frame {
    let mut frame = Frame::default();
    p.cut_off = false;
    p.clip = None;
    p.canvas().fill(BACK);
    match view.page {
        Page::Main => main_page(p, view, &mut frame),
        Page::Choose => choose_page(p, view, &mut frame),
        Page::Disclaimer => disclaimer_page(p, view, &mut frame),
        Page::Remove => remove_page(p, view, &mut frame),
    }
    frame.cut_off = p.cut_off;
    frame
}

/// The top of every page: the sign, a title and one line under it.
fn header(p: &mut Painter, title: &str, under: &str) {
    let tile = p.at(32.0, 28.0, 48.0, 48.0);
    sign(&mut p.canvas(), tile);
    p.text(Font::Title, TEXT, p.at(96.0, 22.0, 632.0, 36.0), title, MIDDLE);
    p.text(Font::Body, MUTED, p.at(96.0, 58.0, 632.0, 22.0), under, MIDDLE | PATH);
}

/// The program's sign: a green tile with four bars, like the level meter of a car radio.
fn sign(canvas: &mut Canvas, tile: Rect) {
    let unit = tile.w / 48.0;
    canvas.round_rect(tile, 13.0 * unit, ACCENT);
    for (index, height) in [14.0, 26.0, 19.0, 10.0].into_iter().enumerate() {
        let x = tile.x + (12.0 + index as f32 * 6.5) * unit;
        canvas.round_rect(Rect::new(x, tile.y + (37.0 - height) * unit, 4.5 * unit, height * unit), 2.25 * unit, ON_ACCENT);
    }
}

/// The sign alone, as a PNG with see-through corners, for the window's icon.
pub fn sign_png(size: usize) -> Vec<u8> {
    let mut pixels = vec![0u32; size * size];
    let mut canvas = Canvas { pixels: &mut pixels, width: size, height: size, clip: None };
    sign(&mut canvas, Rect::new(0.0, 0.0, size as f32, size as f32));
    canvas::png(&pixels, size, size, true)
}

/// A filled box with a thin edge.
fn panel(p: &mut Painter, area: Rect, radius: f32, fill: Color, edge: Color) {
    let s = p.scale;
    let mut canvas = p.canvas();
    canvas.round_rect(area, radius * s, fill);
    canvas.ring(area, radius * s, s.max(1.0), edge);
}

#[derive(Clone, Copy, PartialEq)]
enum Look {
    Main,
    Plain,
    Danger,
}

/// A button. `spot` is its left, top, width and height at 100% sizes.
fn button(p: &mut Painter, frame: &mut Frame, view: &View, id: Id, spot: [f32; 4], label: &str, look: Look, enabled: bool) {
    let s = p.scale;
    let area = p.at(spot[0], spot[1], spot[2], spot[3]);
    let hot = enabled && view.hover == Some(id);
    let down = enabled && view.pressed == Some(id);
    let (mut fill, mut ink, edge) = match look {
        Look::Main => (ACCENT, ON_ACCENT, None),
        Look::Danger => (DANGER, Color(0xFFFFFF), None),
        Look::Plain => (Color(0x1D2029), TEXT, Some(Color(0x363A49))),
    };
    if hot {
        fill = fill.mix(Color(0xFFFFFF), if look == Look::Plain { 0.06 } else { 0.16 });
    }
    if down {
        fill = fill.mix(Color(0x000000), 0.18);
    }
    if !enabled {
        fill = Color(0x1A1C24);
        ink = FAINT;
    }
    if view.focus == Some(id) && enabled {
        p.canvas().ring(area.grown(3.0 * s), 14.0 * s, 2.0 * s, FOCUS);
    }
    let mut canvas = p.canvas();
    canvas.round_rect(area, 11.0 * s, fill);
    if let Some(edge) = edge.filter(|_| enabled) {
        canvas.ring(area, 11.0 * s, s.max(1.0), edge);
    }
    p.text(Font::Strong, ink, area, label, MIDDLE | CENTER);
    frame.hits.push(Hit { id, area, enabled });
}

/// A box to tick with its words beside it. Pressing the words ticks it too.
fn tick_box(p: &mut Painter, frame: &mut Frame, view: &View, id: Id, x: f32, y: f32, label: &str, ticked: bool) {
    let s = p.scale;
    let square = p.at(x, y + 2.0, 24.0, 24.0);
    let (width, _) = p.measure(Font::Body, label, 100_000.0, MIDDLE);
    let area = Rect::new(square.x, p.at(0.0, y, 0.0, 0.0).y, square.w + 12.0 * s + width, 28.0 * s);
    if view.focus == Some(id) {
        p.canvas().ring(area.grown(5.0 * s), 9.0 * s, 2.0 * s, FOCUS);
    }
    let mut canvas = p.canvas();
    if ticked {
        canvas.round_rect(square, 7.0 * s, ACCENT);
        canvas.line((square.x + 6.5 * s, square.y + 12.5 * s), (square.x + 10.5 * s, square.y + 16.5 * s), 2.4 * s, ON_ACCENT);
        canvas.line((square.x + 10.5 * s, square.y + 16.5 * s), (square.x + 17.5 * s, square.y + 8.0 * s), 2.4 * s, ON_ACCENT);
    } else {
        canvas.round_rect(square, 7.0 * s, Color(0x1D2029));
        canvas.ring(square, 7.0 * s, 1.5 * s, if view.hover == Some(id) { MUTED } else { Color(0x4A4F63) });
    }
    p.text(Font::Body, TEXT, Rect::new(square.right() + 12.0 * s, area.y, width + 2.0, area.h), label, MIDDLE);
    frame.hits.push(Hit { id, area, enabled: true });
}

/// The round sign before a line of the list: a tick, a cross or a dot.
fn mark(canvas: &mut Canvas, kind: Mark, x: f32, y: f32, s: f32) {
    let (ink, ground) = match kind {
        Mark::Ok => (GOOD, GOOD_DIM),
        Mark::Bad => (BAD, BAD_DIM),
        Mark::Note => (NOTE, NOTE_DIM),
    };
    canvas.circle(x, y, 11.0 * s, ground);
    match kind {
        Mark::Ok => {
            canvas.line((x - 5.0 * s, y + 0.5 * s), (x - 1.5 * s, y + 4.0 * s), 2.0 * s, ink);
            canvas.line((x - 1.5 * s, y + 4.0 * s), (x + 5.0 * s, y - 3.5 * s), 2.0 * s, ink);
        }
        Mark::Bad => {
            canvas.line((x - 4.0 * s, y - 4.0 * s), (x + 4.0 * s, y + 4.0 * s), 2.0 * s, ink);
            canvas.line((x + 4.0 * s, y - 4.0 * s), (x - 4.0 * s, y + 4.0 * s), 2.0 * s, ink);
        }
        Mark::Note => canvas.circle(x, y, 3.0 * s, ink),
    }
}

/// The list of checks in its box. `top` is at 100% sizes. Gives the box's bottom, likewise.
fn checks_card(p: &mut Painter, checks: &[Check], top: f32) -> f32 {
    let s = p.scale;
    let heights: Vec<f32> = checks.iter().map(|check| (p.measure(Font::Body, &check.text, 628.0 * s, WRAP).1 / s + 14.0).max(34.0)).collect();
    let height = heights.iter().sum::<f32>() + 16.0;
    let card = p.at(32.0, top, 696.0, height);
    panel(p, card, 14.0, CARD, EDGE);
    let mut y = top + 8.0;
    for (check, height) in checks.iter().zip(heights) {
        mark(&mut p.canvas(), check.mark, 59.0 * s, (y + height / 2.0) * s, s);
        let ink = if check.mark == Mark::Bad { TEXT } else { SOFT };
        p.text(Font::Body, ink, p.at(84.0, y + 7.0, 628.0, height - 14.0), &check.text, WRAP);
        y += height;
    }
    top + height
}

/// Says where the loader comes from, with the button that fetches it. Gives its bottom.
fn loader_strip(p: &mut Painter, frame: &mut Frame, view: &View, top: f32) -> f32 {
    let s = p.scale;
    let words = format!(
        "The loader is fetched from {}{} (about {} MB). Its SHA-256 is checked before anything is unpacked.",
        loader::HOST,
        loader::PATH.rsplit_once('/').map(|(folder, _)| folder).unwrap_or_default(),
        loader::SIZE_MB
    );
    let needed = p.measure(Font::Small, &words, 492.0 * s, WRAP).1 / s;
    let height = (needed + 24.0).max(64.0);
    let strip = p.at(32.0, top, 696.0, height);
    panel(p, strip, 14.0, Color(0x1E1A10), Color(0x4A3B17));
    p.text(Font::Small, SOFT, p.at(48.0, top + (height - needed) / 2.0, 492.0, needed), &words, WRAP);
    button(p, frame, view, Id::GetLoader, [556.0, top + (height - 40.0) / 2.0, 156.0, 40.0], "Get the loader", Look::Plain, view.busy.is_none() && !view.state.running);
    top + height
}

/// The sentence over the buttons, written upwards from `bottom`. Gives its top.
fn sentence(p: &mut Painter, view: &View, bottom: f32) -> f32 {
    let s = p.scale;
    let (tone, words) = match (&view.busy, &view.message) {
        (Some((words, _)), _) => (Tone::Plain, words.clone()),
        (None, Some((tone, words))) => (*tone, words.clone()),
        (None, None) => (Tone::Plain, view.state.next_step()),
    };
    let ink = match tone {
        Tone::Plain => TEXT,
        Tone::Good => GOOD,
        Tone::Bad => BAD,
    };
    let height = p.measure(Font::Body, &words, 696.0 * s, WRAP).1 / s;
    p.text(Font::Body, ink, p.at(32.0, bottom - height, 696.0, height), &words, WRAP);
    if let Some((_, part)) = &view.busy {
        let bar = p.at(32.0, bottom + 6.0, 696.0, 4.0);
        let mut canvas = p.canvas();
        canvas.round_rect(bar, 2.0 * s, EDGE);
        canvas.round_rect(Rect::new(bar.x, bar.y, bar.w * part.clamp(0.0, 1.0), bar.h), 2.0 * s, ACCENT);
    }
    bottom - height
}

fn main_page(p: &mut Painter, view: &View, frame: &mut Frame) {
    let state = &view.state;
    let idle = view.busy.is_none();
    let under = match &state.inside {
        Some(inside) => format!("Your Spotify on the car radio. This installer carries version {}.", inside.version),
        None => "Your Spotify on the car radio.".to_string(),
    };
    header(p, TITLE, &under);
    p.text(Font::Small, MUTED, p.at(32.0, 100.0, 696.0, 20.0), "The folder of the program you start the game with", MIDDLE);
    let several = view.choices.len() > 1;
    let room = if several { 432.0 } else { 564.0 };
    let field = p.at(32.0, 124.0, room, 44.0);
    panel(p, field, 11.0, CARD, EDGE);
    let (words, ink) = match &state.folder {
        Some(folder) => (folder.display().to_string(), TEXT),
        None => ("Not chosen yet".to_string(), FAINT),
    };
    p.text(Font::Body, ink, p.at(48.0, 124.0, room - 32.0, 44.0), &words, MIDDLE | PATH);
    if several {
        button(p, frame, view, Id::Others, [476.0, 124.0, 120.0, 44.0], &format!("Found: {}", view.choices.len()), Look::Plain, idle);
    }
    button(p, frame, view, Id::Browse, [608.0, 124.0, 120.0, 44.0], "Browse...", Look::Plain, idle);
    p.text(Font::Small, FAINT, p.at(32.0, 172.0, 696.0, 20.0), "You can also drop the folder, or the program itself, on this window.", MIDDLE);
    let mut bottom = checks_card(p, &state.checks(), 202.0);
    if state.game() && state.loader.can_fetch() {
        bottom = loader_strip(p, frame, view, bottom + 12.0);
    }
    let action = state.action();
    let label = match (action, &state.inside) {
        (Action::Update, Some(inside)) => format!("Update to {}", inside.version),
        _ => action.word().to_string(),
    };
    button(p, frame, view, Id::Check, [32.0, 586.0, 164.0, 46.0], "Check my setup", Look::Plain, idle);
    button(p, frame, view, Id::Remove, [208.0, 586.0, 112.0, 46.0], "Remove", Look::Plain, idle && state.can_remove() && !state.running);
    button(p, frame, view, Id::Main, [528.0, 586.0, 200.0, 46.0], &label, Look::Main, idle && state.blocker().is_none());
    if sentence(p, view, 568.0) < bottom + 8.0 {
        p.cut_off = true;
    }
}

/// How many engines the list has room for.
const ROWS: usize = 6;

/// The engines that were found, each one to press.
fn choose_page(p: &mut Painter, view: &View, frame: &mut Frame) {
    let s = p.scale;
    header(p, "Which one?", "Several programs that start the game were found. Choose the one you play with.");
    for (index, found) in view.choices.iter().take(ROWS).enumerate() {
        let id = Id::Pick(index);
        let top = 100.0 + index as f32 * 72.0;
        let area = p.at(32.0, top, 696.0, 62.0);
        if view.focus == Some(id) {
            p.canvas().ring(area.grown(3.0 * s), 16.0 * s, 2.0 * s, FOCUS);
        }
        let fill = if view.pressed == Some(id) { CARD.mix(Color(0x000000), 0.18) } else if view.hover == Some(id) { CARD.mix(Color(0xFFFFFF), 0.06) } else { CARD };
        panel(p, area, 14.0, fill, if view.hover == Some(id) { ACCENT } else { EDGE });
        let chosen = if found.chosen { ", the version its launcher starts" } else { "" };
        p.text(Font::Strong, TEXT, p.at(50.0, top + 8.0, 660.0, 22.0), &format!("{} ({}{chosen})", found.engine.name(), found.engine.exe), MIDDLE);
        p.text(Font::Small, MUTED, p.at(50.0, top + 32.0, 660.0, 20.0), &found.folder.display().to_string(), MIDDLE | PATH);
        frame.hits.push(Hit { id, area, enabled: true });
    }
    let more = view.choices.len().saturating_sub(ROWS);
    if more > 0 {
        p.text(Font::Small, NOTE, p.at(32.0, 540.0, 696.0, 20.0), &format!("And {more} more. With Browse you can show the folder of the one you want."), MIDDLE);
    }
    button(p, frame, view, Id::Back, [32.0, 586.0, 112.0, 46.0], "Back", Look::Plain, true);
    button(p, frame, view, Id::Browse, [608.0, 586.0, 120.0, 46.0], "Browse...", Look::Plain, true);
}

fn disclaimer_page(p: &mut Painter, view: &View, frame: &mut Frame) {
    let s = p.scale;
    header(p, "Before you install", "Read this first. Nothing is installed until you tick the box.");
    let outer = p.at(32.0, 100.0, 696.0, 408.0);
    panel(p, outer, 14.0, CARD, EDGE);
    let inner = Rect::new(outer.x + 22.0 * s, outer.y + 12.0 * s, outer.w - 56.0 * s, outer.h - 24.0 * s);
    p.clip = Some(inner);
    let mut y = inner.y - view.scroll;
    for block in &view.disclaimer {
        let (font, ink, indent, before, after) = match block {
            Block::Title(_) => (Font::Strong, TEXT, 0.0, 4.0, 8.0),
            Block::Heading(_) => (Font::Strong, TEXT, 0.0, 14.0, 6.0),
            Block::Text(_) => (Font::Body, SOFT, 0.0, 0.0, 8.0),
            Block::Point(_) => (Font::Body, SOFT, 18.0 * s, 0.0, 8.0),
        };
        y += before * s;
        let height = p.measure(font, block.words(), inner.w - indent, WRAP).1;
        if y + height > inner.y && y < inner.bottom() {
            if indent > 0.0 {
                p.text(Font::Body, MUTED, Rect::new(inner.x + 2.0 * s, y, indent, height), "\u{2022}", 0);
            }
            p.text(font, ink, Rect::new(inner.x + indent, y, inner.w - indent, height), block.words(), WRAP);
        }
        y += height + after * s;
    }
    p.clip = None;
    let content = y + view.scroll - inner.y;
    frame.scroll_max = (content - inner.h).max(0.0);
    if frame.scroll_max > 0.0 {
        let track = Rect::new(outer.right() - 16.0 * s, inner.y, 6.0 * s, inner.h);
        let length = (inner.h * inner.h / content).max(32.0 * s);
        let thumb = Rect::new(track.x, track.y + (track.h - length) * (view.scroll / frame.scroll_max).clamp(0.0, 1.0), track.w, length);
        let mut canvas = p.canvas();
        canvas.round_rect(track, 3.0 * s, Color(0x20232E));
        canvas.round_rect(thumb, 3.0 * s, Color(0x565C72));
        frame.track = Some(track);
        frame.thumb = Some(thumb);
    }
    tick_box(p, frame, view, Id::Accept, 32.0, 528.0, "I have read this and accept it", view.accept);
    button(p, frame, view, Id::Back, [32.0, 586.0, 112.0, 46.0], "Back", Look::Plain, true);
    button(p, frame, view, Id::Confirm, [528.0, 586.0, 200.0, 46.0], view.state.action().word(), Look::Main, view.accept);
}

fn remove_page(p: &mut Painter, view: &View, frame: &mut Frame) {
    let from = view.state.folder.as_ref().map(|folder| format!("From {}", folder.display())).unwrap_or_default();
    header(p, &format!("Remove {TITLE}"), &from);
    let lines = [
        (Mark::Note, "Taken out: the plugin and its text files. The VISE loader too, if this installer put it there and no other plugin needs it."),
        (Mark::Ok, "Put back: every file that was replaced, and your old vise.ini settings."),
        (Mark::Ok, "Kept: your saves and everything else in the game folder."),
        (Mark::Ok, "Kept unless you tick the box: your settings, your Spotify login and the covers."),
    ];
    let checks: Vec<Check> = lines.iter().map(|(mark, words)| Check { mark: *mark, text: words.to_string() }).collect();
    let bottom = checks_card(p, &checks, 100.0);
    tick_box(p, frame, view, Id::Purge, 32.0, bottom + 22.0, "Also remove my settings and login", view.purge);
    button(p, frame, view, Id::Back, [32.0, 586.0, 112.0, 46.0], "Back", Look::Plain, true);
    button(p, frame, view, Id::DoRemove, [528.0, 586.0, 200.0, 46.0], "Remove", Look::Danger, !view.state.running);
    if view.state.running || view.message.is_some() {
        sentence(p, view, 568.0);
    }
}

/// The names `--state` takes.
pub const SAMPLES: [&str; 18] = [
    "fresh", "installed", "missing-loader", "update", "running", "no-folder", "wrong-folder", "no-plugin", "downloading", "disclaimer", "disclaimer-end", "remove",
    "choose", "choose-many", "other-loader", "loader-off", "vice-mods", "vice-mods-folder",
];

/// A made-up view for a picture. Nothing on the disk is looked at.
pub fn sample(name: &str, payload: &Payload) -> Option<View> {
    let version = if payload.is_empty() { "0.1.4" } else { payload.version };
    let inside = Inside { version: version.to_string(), plugin: "new".into() };
    let installed = |version: &str, plugin: &str| Some(Installed { version: Some(version.to_string()), plugin: Some(plugin.to_string()), changed: false });
    let ready = State {
        folder: Some(PathBuf::from("D:\\Games\\Larp\\bin")),
        engine: Some(Engine { kind: Kind::LarpCity, exe: "larp.exe" }),
        vice_mods: false,
        running: false,
        loader: Loader { version: Some(loader::VERSION.into()), ..Loader::default() },
        ini: IniState::NeedsChange,
        installed: None,
        accepted: false,
        listed: false,
        inside: Some(inside),
    };
    let none = Loader { missing: LOADER_FILES.to_vec(), ..Loader::default() };
    let one = |kind, exe, folder: &str, chosen| Found { folder: PathBuf::from(folder), engine: Engine { kind, exe }, chosen };
    let bogdy = "C:\\Users\\you\\AppData\\Local\\VIctoryBogdy\\launcher\\versions";
    let choices = vec![
        one(Kind::LarpCity, "larp.exe", "D:\\Games\\Larp\\bin", false),
        one(Kind::VictoryBogdy, "victory-amd.exe", &format!("{bogdy}\\v3.1.0"), true),
        one(Kind::VictoryBogdy, "victory-amd.exe", &format!("{bogdy}\\v2.5.0"), false),
        one(Kind::Larp, "larp.exe", "E:\\A folder with a rather long name for what is in it\\and another long one below that\\some-larp\\bin", false),
    ];
    let done = State { ini: IniState::Fine, installed: installed(version, "new"), accepted: true, listed: true, ..ready.clone() };
    let mut view = View::new(ready.clone(), payload);
    if view.disclaimer.is_empty() {
        view.disclaimer = blocks("# Disclaimer\n\nThis installer was built without the mod, so its disclaimer is not inside either.\n");
    }
    match name {
        "fresh" => {}
        "installed" => {
            view.state = done;
            view.message = Some((Tone::Good, format!("{TITLE} {version} is installed. Start the game, get in a car, hold the radio button and go to the Spotify tile.")));
        }
        "missing-loader" => view.state = State { loader: none, ini: IniState::Missing, ..ready },
        "other-loader" => view.state = State { loader: Loader { version: Some("0.9.10".into()), ..Loader::default() }, ..ready },
        "loader-off" => view.state = State { loader: Loader { missing: vec!["xinput1_4.dll"], in_the_way: Some(InTheWay::SwitchedOff), ..Loader::default() }, ..ready },
        "vice-mods" => {
            let engine = Some(Engine { kind: Kind::VictoryBogdy, exe: "victory-amd.exe" });
            view.state = State { folder: Some(PathBuf::from(format!("{bogdy}\\v3.1.0"))), engine, loader: Loader { vice_mods: Some("0.9.7".into()), ..none }, ini: IniState::Missing, ..ready };
        }
        "vice-mods-folder" => view.state = State { folder: Some(PathBuf::from("D:\\Games\\game files")), engine: None, vice_mods: true, ..ready },
        "choose" => {
            view.choices = choices;
            view.page = Page::Choose;
            view.hover = Some(Id::Pick(1));
        }
        "choose-many" => {
            view.choices = [choices.clone(), choices].concat();
            view.page = Page::Choose;
            view.focus = Some(Id::Pick(0));
        }
        "update" => view.state = State { installed: installed("0.1.0", "old"), ..done },
        "running" => {
            view.choices = choices;
            view.state = State { running: true, ..ready };
        }
        "no-folder" => view.state = State { folder: None, engine: None, ..ready },
        "wrong-folder" => view.state = State { folder: Some(PathBuf::from("C:\\Program Files\\Some Other Game With A Rather Long Name\\binaries\\win64\\shipping")), engine: None, ..ready },
        "no-plugin" => view.state = State { inside: None, ..ready },
        "downloading" => {
            view.state = State { loader: none, ini: IniState::Missing, ..ready };
            view.busy = Some(("Fetching the VISE loader from github.com: 7 of 16 MB.".into(), 0.44));
        }
        "disclaimer" => {
            view.page = Page::Disclaimer;
            view.focus = Some(Id::Accept);
        }
        "disclaimer-end" => {
            view.page = Page::Disclaimer;
            view.accept = true;
            view.scroll = 100_000.0;
        }
        "remove" => {
            view.state = done;
            view.page = Page::Remove;
            view.purge = true;
        }
        _ => return None,
    }
    Some(view)
}

/// Draws a view into a PNG. Gives the file's bytes and whether any text did not fit.
pub fn picture(view: &mut View, scale: f32) -> Option<(Vec<u8>, bool)> {
    let mut painter = Painter::new((WIDTH * scale).round() as i32, (HEIGHT * scale).round() as i32, scale)?;
    let mut frame = draw(&mut painter, view);
    if view.scroll > frame.scroll_max {
        view.scroll = frame.scroll_max;
        frame = draw(&mut painter, view);
    }
    Some((painter.png(), frame.cut_off))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::with_payload;

    #[test]
    fn every_sample_draws_without_cut_off_text_at_every_scale() {
        with_payload("0.1.4", |payload| {
            for name in SAMPLES {
                for scale in [1.0, 1.25, 1.5, 1.75, 2.0] {
                    let mut view = sample(name, payload).expect("a known name");
                    let (file, cut_off) = picture(&mut view, scale).expect("draws");
                    assert!(file.starts_with(b"\x89PNG"));
                    assert!(!cut_off, "{name} at {scale}");
                }
            }
            assert!(sample("nonsense", payload).is_none());
        });
    }

    #[test]
    fn the_buttons_follow_the_state() {
        with_payload("0.1.4", |payload| {
            let hits = |name: &str| {
                let view = sample(name, payload).expect("a known name");
                let mut painter = Painter::new(WIDTH as i32, HEIGHT as i32, 1.0).expect("a picture");
                draw(&mut painter, &view).hits
            };
            let enabled = |hits: &[Hit], id: Id| hits.iter().find(|hit| hit.id == id).map(|hit| hit.enabled);
            let fresh = hits("fresh");
            assert_eq!(enabled(&fresh, Id::Main), Some(true));
            assert_eq!(enabled(&fresh, Id::Remove), Some(false));
            assert_eq!(enabled(&fresh, Id::GetLoader), None);
            let missing = hits("missing-loader");
            assert_eq!(enabled(&missing, Id::Main), Some(false));
            assert_eq!(enabled(&missing, Id::GetLoader), Some(true));
            let running = hits("running");
            assert_eq!(enabled(&running, Id::Main), Some(false));
            assert_eq!(enabled(&running, Id::Remove), Some(false));
            assert_eq!(enabled(&hits("installed"), Id::Remove), Some(true));
            assert_eq!(enabled(&hits("disclaimer"), Id::Confirm), Some(false));
            assert_eq!(enabled(&hits("disclaimer-end"), Id::Confirm), Some(true));
            assert_eq!(enabled(&hits("downloading"), Id::Browse), Some(false));
            // The loader is only offered where none would be written over.
            for name in ["other-loader", "loader-off", "vice-mods-folder"] {
                assert_eq!(enabled(&hits(name), Id::GetLoader), None, "{name}");
            }
            assert_eq!(enabled(&hits("other-loader"), Id::Main), Some(true));
            assert_eq!(enabled(&hits("loader-off"), Id::Main), Some(false));
            assert_eq!(enabled(&fresh, Id::Others), None);
            assert_eq!(enabled(&running, Id::Others), Some(true));
            let choose = hits("choose");
            assert_eq!(enabled(&choose, Id::Pick(3)), Some(true));
            assert_eq!(enabled(&choose, Id::Pick(4)), None);
            assert_eq!(enabled(&hits("choose-many"), Id::Pick(5)), Some(true));
            assert_eq!(enabled(&hits("choose-many"), Id::Pick(6)), None);
        });
    }

    #[test]
    fn a_text_that_does_not_fit_is_noticed() {
        let mut painter = Painter::new(200, 100, 1.0).expect("a picture");
        painter.text(Font::Body, TEXT, Rect::new(0.0, 0.0, 190.0, 30.0), "Short", MIDDLE);
        assert!(!painter.cut_off);
        painter.text(Font::Body, TEXT, Rect::new(0.0, 0.0, 60.0, 30.0), "Far too many words for this little room", MIDDLE);
        assert!(painter.cut_off);
    }

    #[test]
    fn the_disclaimer_scrolls_as_far_as_its_end() {
        with_payload("0.1.4", |payload| {
            let mut view = sample("disclaimer", payload).expect("a known name");
            view.disclaimer = blocks(&"A paragraph of some words that fills a line or two.\n\n".repeat(60));
            let mut painter = Painter::new(WIDTH as i32, HEIGHT as i32, 1.0).expect("a picture");
            let frame = draw(&mut painter, &view);
            assert!(frame.scroll_max > 500.0);
            let (track, thumb) = (frame.track.expect("a bar"), frame.thumb.expect("a handle"));
            assert_eq!(thumb.y, track.y);
            view.scroll = frame.scroll_max;
            let frame = draw(&mut painter, &view);
            let thumb = frame.thumb.expect("a handle");
            assert!((thumb.bottom() - track.bottom()).abs() < 0.01);
        });
    }

    #[test]
    fn the_sign_is_a_square_png() {
        let file = sign_png(32);
        assert!(file.starts_with(b"\x89PNG"));
        assert_eq!(&file[16..24], &[0, 0, 0, 32, 0, 0, 0, 32]);
    }
}
