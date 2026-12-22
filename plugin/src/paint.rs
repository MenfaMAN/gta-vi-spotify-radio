//! Painting pictures of ours in memory: rounded shapes, covers, and words in a font of the PC. What is
//! painted here is handed to the game as a texture and drawn by the game.

use std::collections::HashMap;
use std::sync::Mutex;

use fontdue::{Font, FontSettings};
use image::RgbaImage;

/// Red, green, blue, alpha.
pub type Color = [u8; 4];

pub const WHITE: Color = [255, 255, 255, 255];
pub const CLEAR: Color = [0, 0, 0, 0];

const FONT_FOLDER: &str = r"C:\Windows\Fonts";
const REGULAR: [&str; 2] = ["segoeui.ttf", "arial.ttf"];
const BOLD: [&str; 2] = ["segoeuib.ttf", "arialbd.ttf"];
const ELLIPSIS: &str = "...";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Face {
    Regular,
    Bold,
}

pub struct Fonts {
    regular: Font,
    bold: Font,
    /// Letters already drawn, by face, letter and size in quarter pixels.
    drawn: Mutex<HashMap<(Face, char, u32), Glyph>>,
}

#[derive(Clone)]
struct Glyph {
    width: usize,
    height: usize,
    left: i32,
    /// From the baseline up to the top of the letter's picture.
    top: i32,
    advance: f32,
    coverage: std::sync::Arc<Vec<u8>>,
}

impl Fonts {
    /// The PC's fonts; None when it has none of the ones we know.
    pub fn load() -> Option<Fonts> {
        let read = |names: &[&str]| names.iter().find_map(|name| Font::from_bytes(std::fs::read(format!("{FONT_FOLDER}\\{name}")).ok()?, FontSettings::default()).ok());
        Some(Fonts { regular: read(&REGULAR)?, bold: read(&BOLD)?, drawn: Mutex::default() })
    }

    fn glyph(&self, face: Face, letter: char, size: f32) -> Glyph {
        let key = (face, letter, (size * 4.0) as u32);
        let mut drawn = self.drawn.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(glyph) = drawn.get(&key) {
            return glyph.clone();
        }
        let font = if face == Face::Bold { &self.bold } else { &self.regular };
        // A letter the font does not have takes no room, rather than showing as an empty box.
        let (metrics, coverage) = if font.lookup_glyph_index(letter) == 0 && !letter.is_whitespace() { (fontdue::Metrics::default(), Vec::new()) } else { font.rasterize(letter, size) };
        let glyph = Glyph { width: metrics.width, height: metrics.height, left: metrics.xmin, top: metrics.ymin + metrics.height as i32, advance: metrics.advance_width, coverage: std::sync::Arc::new(coverage) };
        drawn.insert(key, glyph.clone());
        glyph
    }

    /// How wide `text` is at `size`.
    pub fn width(&self, face: Face, size: f32, text: &str) -> f32 {
        text.chars().map(|letter| self.glyph(face, letter, size).advance).sum()
    }

    /// `text`, or its start with dots, in `room` pixels.
    pub fn fit(&self, face: Face, size: f32, text: &str, room: f32) -> String {
        if self.width(face, size, text) <= room {
            return text.to_string();
        }
        let dots = self.width(face, size, ELLIPSIS);
        let (mut used, mut kept) = (0.0, String::new());
        for letter in text.chars() {
            used += self.glyph(face, letter, size).advance;
            if used + dots > room {
                break;
            }
            kept.push(letter);
        }
        format!("{}{ELLIPSIS}", kept.trim_end())
    }
}

/// A picture being painted: `width` x `height` pixels, rows from the top, alpha not multiplied in.
#[derive(Clone, PartialEq)]
pub struct Canvas {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

impl Canvas {
    pub fn new(width: u32, height: u32) -> Canvas {
        Canvas { width, height, pixels: vec![0; width as usize * height as usize * 4] }
    }

    pub fn clear(&mut self) {
        self.pixels.fill(0);
    }

    /// Lays `color` over the pixel, as much as `coverage` (0 to 1) says.
    pub fn blend(&mut self, x: i32, y: i32, color: Color, coverage: f32) {
        if x < 0 || y < 0 || x >= self.width as i32 || y >= self.height as i32 {
            return;
        }
        let over = f32::from(color[3]) / 255.0 * coverage.clamp(0.0, 1.0);
        if over <= 0.0 {
            return;
        }
        let at = (y as usize * self.width as usize + x as usize) * 4;
        let under = f32::from(self.pixels[at + 3]) / 255.0 * (1.0 - over);
        let alpha = over + under;
        for channel in 0..3 {
            self.pixels[at + channel] = ((f32::from(color[channel]) * over + f32::from(self.pixels[at + channel]) * under) / alpha).round() as u8;
        }
        self.pixels[at + 3] = (alpha * 255.0).round() as u8;
    }

    pub fn fill(&mut self, [x, y, w, h]: [i32; 4], color: Color) {
        for row in y.max(0)..(y + h).min(self.height as i32) {
            for column in x.max(0)..(x + w).min(self.width as i32) {
                self.put(column, row, color);
            }
        }
    }

    /// Lays `color` over the pixel; one that hides what is under it is simply written.
    fn put(&mut self, x: i32, y: i32, color: Color) {
        if color[3] == 255 {
            let at = (y as usize * self.width as usize + x as usize) * 4;
            self.pixels[at..at + 4].copy_from_slice(&color);
        } else {
            self.blend(x, y, color, 1.0);
        }
    }

    /// A rectangle with its corners rounded by `radius`.
    pub fn round(&mut self, [x, y, w, h]: [i32; 4], radius: f32, color: Color) {
        let edge = radius.min(w as f32 / 2.0).min(h as f32 / 2.0).ceil() as i32 + 1;
        for row in y.max(0)..(y + h).min(self.height as i32) {
            for column in x.max(0)..(x + w).min(self.width as i32) {
                // Only the corners are rounded: the rest is simply filled.
                let (from_left, from_top) = (column - x, row - y);
                if (from_left >= edge && from_left < w - edge) || (from_top >= edge && from_top < h - edge) {
                    self.put(column, row, color);
                    continue;
                }
                let depth = rounded(from_left as f32 + 0.5, from_top as f32 + 0.5, w as f32, h as f32, radius);
                if depth > -0.5 {
                    self.blend(column, row, color, depth + 0.5);
                }
            }
        }
    }

    /// `color` over the rectangle, as strong as `alpha` at its top and thinning to nothing at its foot, the
    /// top corners rounded by `radius`: the tint Spotify's pages have behind their heads.
    pub fn wash(&mut self, [x, y, w, h]: [i32; 4], radius: f32, color: [u8; 3], alpha: u8) {
        for row in y.max(0)..(y + h).min(self.height as i32) {
            let strength = (1.0 - (row - y) as f32 / h as f32).powf(1.6) * f32::from(alpha);
            for column in x.max(0)..(x + w).min(self.width as i32) {
                // Taller than it is, so that only the top corners are rounded.
                let depth = rounded((column - x) as f32 + 0.5, (row - y) as f32 + 0.5, w as f32, h as f32 + radius * 4.0, radius);
                if depth > -0.5 {
                    self.blend(column, row, [color[0], color[1], color[2], strength.round() as u8], depth + 0.5);
                }
            }
        }
    }

    /// Takes away what is in the rectangle.
    pub fn erase(&mut self, [x, y, w, h]: [i32; 4]) {
        for row in y.max(0)..(y + h).min(self.height as i32) {
            let (from, to) = (x.clamp(0, self.width as i32) as usize, (x + w).clamp(0, self.width as i32) as usize);
            let line = row as usize * self.width as usize * 4;
            self.pixels[line + from * 4..line + to * 4].fill(0);
        }
    }

    /// Thins what is in the rectangle out towards its foot, to nothing: what goes on below the view.
    pub fn fade(&mut self, [x, y, w, h]: [i32; 4]) {
        for row in y.max(0)..(y + h).min(self.height as i32) {
            let keep = 1.0 - (row - y + 1) as f32 / h as f32;
            for column in x.max(0)..(x + w).min(self.width as i32) {
                let at = (row as usize * self.width as usize + column as usize) * 4 + 3;
                self.pixels[at] = (f32::from(self.pixels[at]) * keep) as u8;
            }
        }
    }

    /// The outline, `thick` pixels inwards, of a rectangle with rounded corners.
    pub fn ring(&mut self, [x, y, w, h]: [i32; 4], radius: f32, thick: f32, color: Color) {
        self.shape([x, y, w, h], color, |px, py| {
            let outer = rounded(px, py, w as f32, h as f32, radius);
            outer.min(thick - outer)
        });
    }

    pub fn circle(&mut self, cx: f32, cy: f32, radius: f32, color: Color) {
        let side = (radius * 2.0).ceil() as i32 + 2;
        let (x, y) = ((cx - radius).floor() as i32 - 1, (cy - radius).floor() as i32 - 1);
        self.shape([x, y, side, side], color, |px, py| radius - ((px + x as f32 - cx).powi(2) + (py + y as f32 - cy).powi(2)).sqrt());
    }

    /// A triangle pointing right (the play sign), in the square of `side` at `x`, `y`.
    pub fn play_sign(&mut self, x: f32, y: f32, side: f32, color: Color) {
        let (left, tip) = (side * 0.16, side * 0.94);
        let slope = side / 2.0 / (tip - left);
        let norm = (1.0 + slope * slope).sqrt();
        self.shape([x as i32, y as i32, side as i32 + 1, side as i32 + 1], color, |px, py| {
            let (px, py) = (px + x.floor() - x, py + y.floor() - y);
            let along = (px - left) * slope;
            (px - left).min((py - along) / norm).min((side - along - py) / norm)
        });
    }

    /// Two upright bars (the pause sign), in the square of `side` at `x`, `y`.
    pub fn pause_sign(&mut self, x: f32, y: f32, side: f32, color: Color) {
        let bar = (side * 0.3).round() as i32;
        self.fill([(x + side * 0.12) as i32, y as i32, bar, side as i32], color);
        self.fill([(x + side * 0.88) as i32 - bar, y as i32, bar, side as i32], color);
    }

    /// Paints where `inside` (given a pixel's middle, from the rectangle's corner) is positive; its value
    /// within a pixel of the edge is how far inside the middle is, which smooths the edge.
    fn shape(&mut self, [x, y, w, h]: [i32; 4], color: Color, inside: impl Fn(f32, f32) -> f32) {
        for row in y.max(0)..(y + h).min(self.height as i32) {
            for column in x.max(0)..(x + w).min(self.width as i32) {
                let depth = inside((column - x) as f32 + 0.5, (row - y) as f32 + 0.5);
                if depth > -0.5 {
                    self.blend(column, row, color, depth + 0.5);
                }
            }
        }
    }

    /// `image` as it is, its corners rounded by `radius`, its top left at `x`, `y`.
    pub fn image(&mut self, image: &RgbaImage, x: i32, y: i32, radius: f32) {
        let (w, h) = image.dimensions();
        let edge = radius.ceil() as u32 + 1;
        for (column, row, pixel) in image.enumerate_pixels() {
            let (px, py) = (x + column as i32, y + row as i32);
            if px < 0 || py < 0 || px >= self.width as i32 || py >= self.height as i32 {
                continue;
            }
            // Only the corners are rounded: the rest is laid down as it is.
            let in_corner = radius > 0.0 && (column < edge || column >= w.saturating_sub(edge)) && (row < edge || row >= h.saturating_sub(edge));
            if !in_corner {
                self.put(px, py, pixel.0);
                continue;
            }
            let depth = rounded(column as f32 + 0.5, row as f32 + 0.5, w as f32, h as f32, radius);
            if depth > -0.5 {
                self.blend(px, py, pixel.0, depth + 0.5);
            }
        }
    }

    /// Writes `text` from `x`, with its baseline at `baseline`. Gives where it ended.
    pub fn text(&mut self, fonts: &Fonts, face: Face, size: f32, x: f32, baseline: f32, color: Color, text: &str) -> f32 {
        let mut pen = x;
        for letter in text.chars() {
            let glyph = fonts.glyph(face, letter, size);
            let (left, top) = (pen.round() as i32 + glyph.left, baseline.round() as i32 - glyph.top);
            for row in 0..glyph.height {
                for column in 0..glyph.width {
                    let coverage = glyph.coverage[row * glyph.width + column];
                    if coverage > 0 {
                        self.blend(left + column as i32, top + row as i32, color, f32::from(coverage) / 255.0);
                    }
                }
            }
            pen += glyph.advance;
        }
        pen
    }

    /// `text` in `room` pixels at most, cut with dots when longer.
    pub fn text_in(&mut self, fonts: &Fonts, face: Face, size: f32, x: f32, baseline: f32, room: f32, color: Color, text: &str) -> f32 {
        self.text(fonts, face, size, x, baseline, color, &fonts.fit(face, size, text, room))
    }

    /// `text` with its middle at `middle`.
    pub fn text_mid(&mut self, fonts: &Fonts, face: Face, size: f32, middle: f32, baseline: f32, color: Color, text: &str) {
        self.text(fonts, face, size, middle - fonts.width(face, size, text) / 2.0, baseline, color, text);
    }

    /// Lays `part` (left, top, right, bottom, 0 to 1) of `other` into `area` of this picture, tinted with
    /// `color`: what the game does with a sprite. For the previews made without the game.
    pub fn sprite(&mut self, other: &Canvas, [x, y, w, h]: [f32; 4], color: Color, part: [f32; 4]) {
        let (x0, y0, x1, y1) = (x.round() as i32, y.round() as i32, (x + w).round() as i32, (y + h).round() as i32);
        for row in y0.max(0)..y1.min(self.height as i32) {
            for column in x0.max(0)..x1.min(self.width as i32) {
                let u = part[0] + (part[2] - part[0]) * ((column - x0) as f32 + 0.5) / (x1 - x0) as f32;
                let v = part[1] + (part[3] - part[1]) * ((row - y0) as f32 + 0.5) / (y1 - y0) as f32;
                let sx = ((u * other.width as f32) as usize).min(other.width as usize - 1);
                let sy = ((v * other.height as f32) as usize).min(other.height as usize - 1);
                let at = (sy * other.width as usize + sx) * 4;
                let tinted = [0, 1, 2, 3].map(|channel| (u16::from(other.pixels[at + channel]) * u16::from(color[channel]) / 255) as u8);
                self.blend(column, row, tinted, 1.0);
            }
        }
    }
}

/// How far inside a rectangle of `w` x `h` with corners rounded by `radius` the point is (negative: outside).
fn rounded(px: f32, py: f32, w: f32, h: f32, radius: f32) -> f32 {
    let radius = radius.min(w / 2.0).min(h / 2.0);
    let (dx, dy) = ((px - w / 2.0).abs() - (w / 2.0 - radius), (py - h / 2.0).abs() - (h / 2.0 - radius));
    let outside = (dx.max(0.0).powi(2) + dy.max(0.0).powi(2)).sqrt();
    radius - outside - dx.max(dy).min(0.0)
}

/// "3:07", "1:02:45"
pub fn clock(seconds: f64) -> String {
    let seconds = seconds.max(0.0) as u64;
    if seconds >= 3600 { format!("{}:{:02}:{:02}", seconds / 3600, seconds / 60 % 60, seconds % 60) } else { format!("{}:{:02}", seconds / 60, seconds % 60) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rounded_rectangle_is_full_in_the_middle_and_empty_in_its_corners() {
        let mut canvas = Canvas::new(40, 20);
        canvas.round([0, 0, 40, 20], 8.0, [10, 20, 30, 255]);
        let alpha = |x: usize, y: usize| canvas.pixels[(y * 40 + x) * 4 + 3];
        assert_eq!(alpha(20, 10), 255);
        assert_eq!(alpha(0, 0), 0);
        assert_eq!(alpha(39, 19), 0);
        assert_eq!(alpha(0, 10), 255);
        assert_eq!(&canvas.pixels[(10 * 40 + 20) * 4..][..3], &[10, 20, 30]);
    }

    #[test]
    fn colour_laid_over_colour_mixes_by_its_alpha() {
        let mut canvas = Canvas::new(1, 1);
        canvas.fill([0, 0, 1, 1], [0, 0, 0, 255]);
        canvas.fill([0, 0, 1, 1], [255, 255, 255, 128]);
        assert_eq!(canvas.pixels, [128, 128, 128, 255]);
        assert_eq!(clock(187.4), "3:07");
        assert_eq!(clock(3765.0), "1:02:45");
    }
}
