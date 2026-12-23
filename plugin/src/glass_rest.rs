//! The phone app's pictures let go while the phone is put away, and had back when it comes up again.

use super::{Glass, Layer, PIECES_LAYER, paint_pieces};
use crate::covers;

impl Glass {
    /// Lets go of what the page (and the card) is painted on, and of the covers no page needs: gives the
    /// bytes let go.
    pub fn rest(&mut self) -> usize {
        let held = self.held();
        self.layers.iter_mut().for_each(|layer| layer.canvas.rest());
        // Page and card are painted anew when they are next shown: a canvas comes back with its painting.
        self.painted_for.clear();
        self.carded_for = None;
        let (before, after) = self.covers.rest();
        held + (before - after)
    }

    /// Before the page is shown after a rest: the pieces are painted again.
    pub fn wake(&mut self) {
        let Layer { canvas, version, .. } = &mut self.layers[PIECES_LAYER];
        if canvas.rested() {
            canvas.clear();
            paint_pieces(canvas, &self.fonts);
            *version += 1;
        }
    }

    /// Bytes of canvas held now.
    pub fn held(&self) -> usize {
        self.layers.iter().map(|layer| layer.canvas.pixels.len()).sum()
    }

    /// The covers asked for from now on are for the phone's page.
    pub fn asks_for_covers(&self) {
        self.covers.user(covers::PHONE);
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::super::{CARD_LAYER, Nav, PAGE, PAGE_LAYER, PARTS};
    use super::*;
    use crate::covers::Covers;
    use crate::library::Library;
    use crate::screen::Look;

    #[test]
    fn a_phone_page_let_go_holds_no_canvas_and_is_painted_again_just_as_it_was() {
        let folder = std::env::temp_dir().join(format!("radio-glass-rest-{}", std::process::id()));
        let library = Library::with(&crate::demo::lists());
        let mut glass = Glass::new(Arc::new(Covers::new(folder.clone()))).expect("a font");
        let (nav, now, look) = (Nav::default(), crate::demo::first(), Look { ground: 205, accent: [30, 215, 96, 255] });
        let sprites = glass.page(&nav, &library, &now, look, true, "");
        let card = glass.card("car");
        let (page, pieces) = ((PAGE[0] * PAGE[1] * 4) as usize, (PARTS[0] * PARTS[1] * 4) as usize);
        assert_eq!(glass.held(), 2 * page + pieces);
        let before: Vec<_> = glass.layers.iter().map(|layer| (layer.canvas.clone(), layer.version)).collect();

        assert!(glass.rest() >= 2 * page + pieces);
        assert_eq!(glass.held(), 0);

        // The page alone comes back: the card, which only a test of the phone's place shows, stays away.
        glass.wake();
        assert_eq!(glass.page(&nav, &library, &now, look, true, ""), sprites);
        assert_eq!(glass.held(), page + pieces);
        assert!(glass.layers[PAGE_LAYER].canvas == before[PAGE_LAYER].0 && glass.layers[PIECES_LAYER].canvas == before[PIECES_LAYER].0);
        assert!(glass.layers[PAGE_LAYER].version > before[PAGE_LAYER].1 && glass.layers[PIECES_LAYER].version > before[PIECES_LAYER].1);
        assert_eq!(glass.card("car"), card);
        assert!(glass.layers[CARD_LAYER].canvas == before[CARD_LAYER].0 && glass.layers[CARD_LAYER].version > before[CARD_LAYER].1);
        let _ = std::fs::remove_dir_all(&folder);
    }
}
