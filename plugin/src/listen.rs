//! What the listener hears the station through when they press play: the radio of what they drive, or, on foot
//! and on every ride without a radio (a bicycle, a scooter, a kayak, some motorbikes), their headphones. Only the
//! choice is here; `car` asks the game and carries it out.

use crate::larp::Ride;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Through {
    /// They hear it already.
    Already,
    /// The vehicle's radio is to be tuned.
    Vehicle,
    /// The headphones are to be on, and tuned.
    Headphones,
}

/// Whether the listener has something on that they could hear the station through. `carried`: the radio they
/// carry, which headphones are for, is on.
pub fn hears(ride: Ride, carried: bool) -> bool {
    ride == Ride::Radio || carried
}

/// `tuned`: the station is the one the game keeps as theirs. It can still be the one of the car they left, so on
/// a ride without a radio it counts only with the headphones on. `heard`: the game takes the station's sound.
pub fn through(ride: Ride, carried: bool, tuned: bool, heard: bool) -> Through {
    if tuned && heard && hears(ride, carried) {
        Through::Already
    } else if ride == Ride::Radio {
        Through::Vehicle
    } else {
        Through::Headphones
    }
}

/// Play was pressed with the station not tuned: whether that is a press for the headphones. In a car the radio
/// is tuned by hand, and headphones that are on have a station of their own.
pub fn plays_untuned(ride: Ride, carried: bool) -> bool {
    ride == Ride::Silent && !carried
}

#[cfg(test)]
mod tests {
    use super::*;

    const BOTH: [bool; 2] = [false, true];

    #[test]
    fn on_a_ride_without_a_radio_play_goes_to_the_headphones_as_on_foot() {
        for ride in [Ride::Silent, Ride::OnFoot] {
            for (tuned, heard) in BOTH.into_iter().flat_map(|tuned| BOTH.map(|heard| (tuned, heard))) {
                // Headphones off: they go on, whatever the car they came from was tuned to.
                assert_eq!(through(ride, false, tuned, heard), Through::Headphones, "{ride:?} {tuned} {heard}");
                // On: they are tuned, unless the station is what is heard.
                assert_eq!(through(ride, true, tuned, heard), if tuned && heard { Through::Already } else { Through::Headphones });
            }
            assert!(!hears(ride, false) && hears(ride, true));
        }
    }

    #[test]
    fn in_a_vehicle_with_a_radio_all_is_as_it_was() {
        for (carried, tuned, heard) in BOTH.into_iter().flat_map(|carried| BOTH.into_iter().flat_map(move |tuned| BOTH.map(|heard| (carried, tuned, heard)))) {
            assert_eq!(through(Ride::Radio, carried, tuned, heard), if tuned && heard { Through::Already } else { Through::Vehicle });
            assert!(hears(Ride::Radio, carried) && !plays_untuned(Ride::Radio, carried));
        }
    }

    #[test]
    fn the_key_that_plays_starts_the_music_on_a_silent_ride_and_nowhere_else() {
        assert!(plays_untuned(Ride::Silent, false));
        assert!(!plays_untuned(Ride::Silent, true) && !plays_untuned(Ride::OnFoot, false) && !plays_untuned(Ride::OnFoot, true));
    }
}
