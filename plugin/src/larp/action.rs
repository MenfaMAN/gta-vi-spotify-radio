//! The game's own control actions, read as the game reads them: an action is pressed only where the game
//! gives its button that meaning, whichever pad or key it is on.

use crate::vicehook;

/// `PAD::IS_CONTROL_PRESSED(pad, action) -> bool` on 1.0.2.1.
const IS_CONTROL_PRESSED: u64 = 0x6A8D_A5B5_0C5D_E432;
/// The radio's actions, by the hash of their names: INPUT_VEH_NEXT_RADIO, INPUT_VEH_PREV_RADIO,
/// INPUT_VEH_NEXT_RADIO_TRACK, INPUT_VEH_PREV_RADIO_TRACK. All four stand in the exe's action table
/// (`tools/actions.py`); the build has no action for the radio menu itself.
const RADIO: [u32; 4] = [0x22E0_F7E7, 0x9785_CE13, 0xF7FA_2DDC, 0x0A94_C4FF];

/// The radio's actions that are pressed right now, one bit each in the order above. Script thread only.
/// Nothing pressed is also the answer where natives cannot be called.
pub fn radio() -> u8 {
    RADIO.iter().enumerate().fold(0, |pressed, (bit, action)| pressed | (u8::from(vicehook::native(IS_CONTROL_PRESSED, &[0, u64::from(*action)])[0] & 0xFF != 0) << bit))
}
