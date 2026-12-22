//! Pictures of ours drawn by the game itself, as its scripts draw theirs: a picture is given to the game
//! through VISE (it becomes a texture of the game's), and drawn each frame with the game's script sprite
//! call. Nothing is drawn over the game from outside, so frame generation sees it as any other game UI.

use super::hash::name_hash;
use super::vise;
use crate::vicehook;

/// GRAPHICS::_DRAW_SCRIPT_SPRITE_WITH_UV on 1.0.2.1.
const DRAW_SPRITE: u64 = 0x9F47_B86C_D5A2_8148;

/// A picture the game holds: drawn with `draw`, changed with `Picture::set`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Picture {
    key: u64,
    name: u32,
}

impl Picture {
    /// Gives the game `width` x `height` pixels (RGBA, rows from the top) under `name`; the same name
    /// again replaces the picture. On the game's script thread only.
    pub fn set(name: &str, width: u32, height: u32, pixels: &[u8]) -> Option<Picture> {
        if pixels.len() != width as usize * height as usize * 4 {
            return None;
        }
        let key = vise::picture(name, width, height, pixels)?;
        Some(Picture { key, name: name_hash(name) })
    }
}

/// Draws the part `uv` (left, top, right, bottom, 0 to 1) of `picture` in `area` (left, top, width, height,
/// as parts of the screen), tinted with `color` (red, green, blue, alpha). For this frame only.
pub fn draw(picture: Picture, [x, y, w, h]: [f32; 4], color: [u8; 4], uv: [f32; 4]) {
    let real = |value: f32| u64::from(value.to_bits());
    let cells = [
        picture.key,
        u64::from(picture.name),
        real(x + w / 2.0),
        real(y + h / 2.0),
        real(w),
        real(h),
        real(0.0),
        u64::from(color[0]),
        u64::from(color[1]),
        u64::from(color[2]),
        u64::from(color[3]),
        real(uv[0]),
        real(uv[1]),
        real(uv[2]),
        real(uv[3]),
    ];
    vicehook::native(DRAW_SPRITE, &cells);
}
