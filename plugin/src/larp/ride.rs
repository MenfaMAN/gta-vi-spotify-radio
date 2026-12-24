//! Whether what the player rides has a radio of its own. A bicycle, a kayak or a mobility scooter has none,
//! and neither have some motorbikes: there the music is their headphones', as on foot.
//!
//! The game is asked through its own native. Asking the routine behind it directly was refused in the running game.
//! Seen there: no on a BMX, yes at the wheel of a car. Script thread only.

use super::tune::{in_car, vehicle_body};
use crate::vicehook;

/// `AUDIO::DOES_PLAYER_VEH_HAVE_RADIO() -> bool`.
const HAS_RADIO: u64 = 0x0045_375E_EF69_681D;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ride {
    OnFoot,
    /// A vehicle whose radio is what is listened to.
    Radio,
    /// A ride with no radio in it.
    Silent,
}

pub fn ride() -> Ride {
    vehicle_body().map_or(Ride::OnFoot, |body| of(in_car().is_some(), has_radio(body)))
}

/// `plays`: its radio is on a station right now. `says`: what the game says of it. Only a plain no, of one that
/// plays nothing, makes a ride silent: a game build that cannot be asked leaves every vehicle as it was.
fn of(plays: bool, says: Option<bool>) -> Ride {
    if says == Some(false) && !plays { Ride::Silent } else { Ride::Radio }
}

/// None: there is no vehicle to ask about.
fn has_radio(body: u64) -> Option<bool> {
    (body != 0).then(|| vicehook::native(HAS_RADIO, &[])[0] & 0xFF != 0)
}

/// For the log: what the answer rests on.
pub fn told() -> String {
    match vehicle_body() {
        None => "on foot".to_string(),
        Some(body) => {
            let (station, says) = (in_car(), has_radio(body));
            format!("{:?}: its radio plays {}, the game says it {}", of(station.is_some(), says), station.map_or("nothing".to_string(), |station| format!("{station:08x}")), match says { Some(true) => "has one", Some(false) => "has none", None => "cannot be asked" })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_ride_is_silent_only_when_the_game_plainly_says_so_and_nothing_plays_in_it() {
        assert_eq!(of(false, Some(false)), Ride::Silent);
        // A car with its radio switched off, one that plays, and a game that cannot be asked.
        for (plays, says) in [(false, Some(true)), (true, Some(true)), (true, Some(false)), (false, None), (true, None)] {
            assert_eq!(of(plays, says), Ride::Radio, "{plays} {says:?}");
        }
    }
}
