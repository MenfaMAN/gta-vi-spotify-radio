//! The panel's pictures let go while the panel is put away, and had back when it is shown again.

use super::{Layer, PIECES, Screen, paint_pieces};

impl Screen {
    /// Lets go of what the panel is painted on, and of the covers no page needs: gives the bytes let go.
    pub fn rest(&mut self) -> usize {
        let held = self.held();
        self.layers.iter_mut().for_each(|layer| layer.canvas.rest());
        // The page is painted anew when it is next shown: its canvas comes back with that painting.
        self.painted_for.clear();
        let (before, after) = self.covers.rest();
        held + (before - after)
    }

    /// Before the panel is shown after a rest: the pieces are painted again.
    pub fn wake(&mut self) {
        let Layer { canvas, version, .. } = &mut self.layers[PIECES];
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
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::super::{Hints, Look, PAGE, PANEL, PARTS};
    use super::*;
    use crate::browse::{Browser, PLAYLISTS};
    use crate::covers::Covers;
    use crate::library::Library;

    #[test]
    fn a_panel_let_go_holds_no_canvas_and_is_painted_again_just_as_it_was() {
        let folder = std::env::temp_dir().join(format!("radio-screen-rest-{}", std::process::id()));
        let library = Library::with(&crate::demo::lists());
        let mut screen = Screen::new(Arc::new(Covers::new(folder.clone()))).expect("a font");
        let browser = Browser::on(PLAYLISTS, 9);
        let (now, hints, look) = (crate::demo::first(), Hints::pad(), Look { ground: 205, accent: [30, 215, 96, 255] });
        let sprites = screen.panel(&browser, &library, &now, &hints, &[], look);
        let whole = (PANEL[0] * PANEL[1] * 4 + PARTS[0] * PARTS[1] * 4) as usize;
        assert_eq!(screen.held(), whole);
        let before = (screen.layers[PAGE].canvas.clone(), screen.layers[PIECES].canvas.clone(), screen.layers[PAGE].version, screen.layers[PIECES].version);
        assert!(before.0.pixels.iter().any(|byte| *byte != 0));

        assert!(screen.rest() >= whole);
        assert_eq!(screen.held(), 0);
        // Let go twice, nothing more happens.
        assert_eq!(screen.rest(), 0);

        screen.wake();
        let again = screen.panel(&browser, &library, &now, &hints, &[], look);
        assert_eq!(again, sprites);
        assert!(screen.layers[PAGE].canvas == before.0 && screen.layers[PIECES].canvas == before.1);
        // Both count as new paintings: whoever holds the game's pictures hands them over again.
        assert!(screen.layers[PAGE].version > before.2 && screen.layers[PIECES].version > before.3);
        assert_eq!(screen.held(), whole);
        let _ = std::fs::remove_dir_all(&folder);
    }
}
