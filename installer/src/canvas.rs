//! Smooth shapes drawn straight into a picture's pixels, and the picture written as a PNG file.
//!
//! A pixel is `0xAARRGGBB`. The window ignores the top byte. The program's icon uses it.

use crate::zip::crc32;

/// A colour as `0xRRGGBB`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Color(pub u32);

impl Color {
    fn parts(self) -> [f32; 3] {
        [((self.0 >> 16) & 0xFF) as f32, ((self.0 >> 8) & 0xFF) as f32, (self.0 & 0xFF) as f32]
    }

    /// This colour moved towards another one. `part` 0 is this colour, 1 is the other.
    pub fn mix(self, other: Color, part: f32) -> Color {
        let (one, two) = (self.parts(), other.parts());
        let at = |index: usize| (one[index] + (two[index] - one[index]) * part.clamp(0.0, 1.0)).round() as u32;
        Color(at(0) << 16 | at(1) << 8 | at(2))
    }
}

/// A box in pixels. Parts of a pixel count.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect { x, y, w, h }
    }

    pub fn right(&self) -> f32 {
        self.x + self.w
    }

    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }

    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.right() && y >= self.y && y < self.bottom()
    }

    /// The box made bigger by `by` on every side (smaller when `by` is below 0).
    pub fn grown(&self, by: f32) -> Rect {
        Rect::new(self.x - by, self.y - by, self.w + 2.0 * by, self.h + 2.0 * by)
    }

    /// The part both boxes share.
    pub fn shared(&self, other: &Rect) -> Rect {
        let (x, y) = (self.x.max(other.x), self.y.max(other.y));
        Rect::new(x, y, (self.right().min(other.right()) - x).max(0.0), (self.bottom().min(other.bottom()) - y).max(0.0))
    }
}

/// The pixels to draw into, row by row from the top.
pub struct Canvas<'a> {
    pub pixels: &'a mut [u32],
    pub width: usize,
    pub height: usize,
    /// Nothing is drawn outside this box.
    pub clip: Option<Rect>,
}

impl Canvas<'_> {
    pub fn fill(&mut self, color: Color) {
        self.pixels.fill(0xFF00_0000 | color.0);
    }

    /// Lays the colour over one pixel, as strongly as `part` says (0 to 1).
    fn blend(&mut self, x: usize, y: usize, color: Color, part: f32) {
        let pixel = &mut self.pixels[y * self.width + x];
        let alpha = (*pixel >> 24) as f32;
        if alpha == 0.0 {
            *pixel = ((part * 255.0).round() as u32) << 24 | color.0;
            return;
        }
        let mixed = Color(*pixel & 0xFF_FFFF).mix(color, part);
        *pixel = ((alpha + (255.0 - alpha) * part).round() as u32) << 24 | mixed.0;
    }

    /// Colours every pixel of the bounds by how much of it the shape covers. `distance` gives
    /// how far a point is outside the shape's edge (below 0: inside).
    fn cover(&mut self, bounds: Rect, color: Color, distance: impl Fn(f32, f32) -> f32) {
        let whole = Rect::new(0.0, 0.0, self.width as f32, self.height as f32);
        let area = bounds.grown(1.0).shared(&self.clip.unwrap_or(whole)).shared(&whole);
        let (left, top) = (area.x.floor() as usize, area.y.floor() as usize);
        let (right, bottom) = ((area.right().ceil() as usize).min(self.width), (area.bottom().ceil() as usize).min(self.height));
        for y in top..bottom {
            for x in left..right {
                let part = (0.5 - distance(x as f32 + 0.5, y as f32 + 0.5)).clamp(0.0, 1.0);
                if part > 0.0 {
                    self.blend(x, y, color, part);
                }
            }
        }
    }

    /// A filled box with round corners.
    pub fn round_rect(&mut self, rect: Rect, radius: f32, color: Color) {
        self.cover(rect, color, |x, y| box_distance(x, y, rect, radius));
    }

    /// The outline of a box with round corners, drawn inside its edge.
    pub fn ring(&mut self, rect: Rect, radius: f32, thickness: f32, color: Color) {
        self.cover(rect, color, |x, y| {
            let distance = box_distance(x, y, rect, radius);
            distance.max(-distance - thickness)
        });
    }

    /// A line with round ends.
    pub fn line(&mut self, from: (f32, f32), to: (f32, f32), thickness: f32, color: Color) {
        let bounds = Rect::new(from.0.min(to.0), from.1.min(to.1), (from.0 - to.0).abs(), (from.1 - to.1).abs()).grown(thickness);
        let (dx, dy) = (to.0 - from.0, to.1 - from.1);
        let length = (dx * dx + dy * dy).max(0.0001);
        self.cover(bounds, color, |x, y| {
            let along = (((x - from.0) * dx + (y - from.1) * dy) / length).clamp(0.0, 1.0);
            let (nx, ny) = (from.0 + dx * along - x, from.1 + dy * along - y);
            (nx * nx + ny * ny).sqrt() - thickness / 2.0
        });
    }

    pub fn circle(&mut self, x: f32, y: f32, radius: f32, color: Color) {
        self.round_rect(Rect::new(x - radius, y - radius, radius * 2.0, radius * 2.0), radius, color);
    }
}

/// How far a point is outside a box with round corners (below 0: inside).
fn box_distance(x: f32, y: f32, rect: Rect, radius: f32) -> f32 {
    let radius = radius.min(rect.w / 2.0).min(rect.h / 2.0).max(0.0);
    let qx = (x - (rect.x + rect.w / 2.0)).abs() - (rect.w / 2.0 - radius);
    let qy = (y - (rect.y + rect.h / 2.0)).abs() - (rect.h / 2.0 - radius);
    (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() + qx.max(qy).min(0.0) - radius
}

/// The picture as a PNG file. `alpha`: keep how see-through each pixel is.
pub fn png(pixels: &[u32], width: usize, height: usize, alpha: bool) -> Vec<u8> {
    let mut rows = Vec::with_capacity((width * 4 + 1) * height);
    for row in pixels.chunks(width.max(1)).take(height) {
        rows.push(0);
        for &pixel in row {
            rows.extend([(pixel >> 16) as u8, (pixel >> 8) as u8, pixel as u8]);
            if alpha {
                rows.push((pixel >> 24) as u8);
            }
        }
    }
    let mut head = Vec::new();
    head.extend((width as u32).to_be_bytes());
    head.extend((height as u32).to_be_bytes());
    head.extend([8, if alpha { 6 } else { 2 }, 0, 0, 0]);
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    chunk(&mut out, b"IHDR", &head);
    chunk(&mut out, b"IDAT", &miniz_oxide::deflate::compress_to_vec_zlib(&rows, 6));
    chunk(&mut out, b"IEND", &[]);
    out
}

fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    let mut body = kind.to_vec();
    body.extend(data);
    out.extend((data.len() as u32).to_be_bytes());
    out.extend(&body);
    out.extend(crc32(&body).to_be_bytes());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn canvas(pixels: &mut [u32], width: usize) -> Canvas<'_> {
        let height = pixels.len() / width;
        Canvas { pixels, width, height, clip: None }
    }

    #[test]
    fn a_round_box_fills_its_middle_and_leaves_its_corners() {
        let mut pixels = vec![0u32; 40 * 40];
        let mut canvas = canvas(&mut pixels, 40);
        canvas.fill(Color(0x000000));
        canvas.round_rect(Rect::new(4.0, 4.0, 32.0, 32.0), 10.0, Color(0xFFFFFF));
        assert_eq!(pixels[20 * 40 + 20], 0xFFFF_FFFF);
        assert_eq!(pixels[4 * 40 + 4], 0xFF00_0000);
        assert_eq!(pixels[2 * 40 + 20], 0xFF00_0000);
        assert_eq!(pixels[4 * 40 + 20], 0xFFFF_FFFF);
        // The edge of the round corner is neither black nor white.
        let edge = pixels[6 * 40 + 7] & 0xFF;
        assert!(edge > 0 && edge < 255, "{edge}");
    }

    #[test]
    fn a_ring_is_hollow_and_a_line_has_its_thickness() {
        let mut pixels = vec![0u32; 40 * 40];
        let mut canvas = canvas(&mut pixels, 40);
        canvas.fill(Color(0x000000));
        canvas.ring(Rect::new(4.0, 4.0, 32.0, 32.0), 6.0, 2.0, Color(0xFFFFFF));
        canvas.line((10.0, 30.5), (30.0, 30.5), 3.0, Color(0xFF0000));
        assert_eq!(pixels[20 * 40 + 20], 0xFF00_0000);
        assert_eq!(pixels[20 * 40 + 4], 0xFFFF_FFFF);
        assert_eq!(pixels[30 * 40 + 20], 0xFFFF_0000);
        assert_eq!(pixels[27 * 40 + 20], 0xFF00_0000);
    }

    #[test]
    fn nothing_is_drawn_outside_the_clip() {
        let mut pixels = vec![0u32; 20 * 20];
        let mut canvas = canvas(&mut pixels, 20);
        canvas.fill(Color(0x000000));
        canvas.clip = Some(Rect::new(0.0, 0.0, 10.0, 20.0));
        canvas.round_rect(Rect::new(0.0, 0.0, 20.0, 20.0), 0.0, Color(0xFFFFFF));
        assert_eq!(pixels[10 * 20 + 5], 0xFFFF_FFFF);
        assert_eq!(pixels[10 * 20 + 15], 0xFF00_0000);
    }

    #[test]
    fn colours_mix_by_parts() {
        assert_eq!(Color(0x000000).mix(Color(0xFFFFFF), 0.5), Color(0x808080));
        assert_eq!(Color(0x102030).mix(Color(0xFFFFFF), 0.0), Color(0x102030));
    }

    #[test]
    fn a_png_has_its_frame_and_checksums() {
        let file = png(&[0xFFFF_0000, 0xFF00_FF00, 0xFF00_00FF, 0xFFFF_FFFF], 2, 2, false);
        assert!(file.starts_with(b"\x89PNG\r\n\x1a\n"));
        assert_eq!(&file[12..16], b"IHDR");
        assert_eq!(&file[16..24], &[0, 0, 0, 2, 0, 0, 0, 2]);
        assert_eq!(u32::from_be_bytes([file[29], file[30], file[31], file[32]]), crc32(&file[12..29]));
        assert!(file.ends_with(&[0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82]));
        let packed_at = file.windows(4).position(|part| part == b"IDAT").expect("has its data") + 4;
        let rows = miniz_oxide::inflate::decompress_to_vec_zlib(&file[packed_at..file.len() - 16]).expect("unpacks");
        assert_eq!(rows, [0, 255, 0, 0, 0, 255, 0, 0, 0, 0, 255, 255, 255, 255]);
    }
}
