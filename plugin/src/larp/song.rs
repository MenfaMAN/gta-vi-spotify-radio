//! What the game's own radio plays right now, where the player listens: the radio of the car they sit in, in
//! whichever seat, or on foot the one they carry, heard through headphones. Read in the exe of 1.0.2.1 and in
//! VISE's notes (docs/re-deep/explosions-radio-weapons-1.0.2.1.md). Everything here is for the script thread.
//!
//! `AUDIO::_FIND_ENTITY_RADIO_SONG_TEXT(entity)` (handler 0x04C0BBD0) and `_ARTIST_TEXT` (0x04C0BD00) give no
//! text but the hash of a text label, "<number>S" and "<number>A", as our own stations' songs are named too
//! (`text`); 0 while nothing with a name plays: an advert, the host talking. The entity may be a vehicle or the
//! player: for a person the game takes the radio they carry (0x01BE5130). What a label says, VISE tells.

use super::tune;
use crate::vicehook::native;

const SONG_TEXT: u64 = 0x2698_153D_BC2B_0B9A;
const ARTIST_TEXT: u64 = 0x4561_E0BA_4D1C_E9CA;
/// VISE::_GET_TEXT_LABEL(label, *out, size) -> length: the game's own words for a label, in the language it is
/// played in; words set by a mod are left out, so a station of a mod's reads as one without a name.
const WORDS_OF: u64 = 0x5649_5345_5458_4C47;
const ROOM: usize = 512;

/// The song that plays, as the game names it.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct OnAir {
    /// The station, by its hash.
    pub station: u32,
    /// The labels of the title and the artist, 0 without one.
    pub labels: [u32; 2],
    /// What they say; empty without one, or when it could not be read.
    pub title: String,
    pub artist: String,
}

/// What plays where the player listens; None when no radio does.
pub fn on_air() -> Option<OnAir> {
    let (radio, station) = tune::listened_to()?;
    let labels = [SONG_TEXT, ARTIST_TEXT].map(|ask| native(ask, &radio)[0] as u32);
    let [title, artist] = labels.map(words);
    Some(OnAir { station, labels, title, artist })
}

fn words(label: u32) -> String {
    if label == 0 {
        return String::new();
    }
    let mut out = [0u8; ROOM];
    let length = native(WORDS_OF, &[u64::from(label), out.as_mut_ptr() as u64, ROOM as u64])[0] as u32 as usize;
    // An older VISE does not know the question: nothing was written then, whatever is answered.
    let length = length.min(ROOM - 1).min(out.iter().position(|byte| *byte == 0).unwrap_or(0));
    unmarked(&String::from_utf8_lossy(&out[..length]))
}

/// A text of the game's without its marks (`~n~`, `~COLOR_GREEN~`).
fn unmarked(text: &str) -> String {
    let pieces: Vec<&str> = text.split('~').collect();
    // Marks come in pairs of tildes: every second piece is one, unless the last tilde has no partner.
    let marks = |at: usize| at % 2 == 1 && at + 1 < pieces.len();
    let kept: Vec<&str> = pieces.iter().enumerate().map(|(at, piece)| if marks(at) { " " } else { piece }).collect();
    kept.concat().split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_loses_the_games_marks_and_nothing_else() {
        assert_eq!(unmarked("~italic~Song~s~ of~n~two lines"), "Song of two lines");
        assert_eq!((unmarked("Plain"), unmarked("5 ~ 6"), unmarked("~s~")), ("Plain".to_string(), "5 6".to_string(), String::new()));
    }

    #[test]
    fn the_labels_are_named_as_the_games_format_strings_name_them() {
        // "%dS" and "%dA" in the exe, hashed as our own songs' labels are.
        assert_ne!(super::super::name_hash("1234S"), super::super::name_hash("1234A"));
        assert_eq!(super::super::name_hash("1234S"), super::super::name_hash("1234s"));
    }
}
