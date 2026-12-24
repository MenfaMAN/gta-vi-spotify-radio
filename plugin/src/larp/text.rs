use super::hash::name_hash;
use super::vise;

const FIRST_ID: u32 = 1_986_722_000;
/// The numbers a station's songs take in turn. The radio menu reads a song's words again only when its number is
/// another than the one it last showed; with two in turn, two changes while it was shut left the old song there.
const SONGS: u32 = 8;

pub fn show_song(id: u32, title: &str, artist: &str) -> bool {
    vise::set_text(name_hash(&format!("{id}S")), title) && vise::set_text(name_hash(&format!("{id}A")), artist)
}

pub fn next_song_id(station: u32, shown: u32) -> u32 {
    let first = FIRST_ID + SONGS * station;
    if (first..first + SONGS - 1).contains(&shown) { shown + 1 } else { first }
}

pub fn show_name(station: u32, name: &str) -> bool {
    vise::set_text(name_label(station), name)
}

pub fn name_label(station: u32) -> u32 {
    name_hash(&format!("{}N", FIRST_ID + SONGS * station))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_song_has_another_label_than_the_seven_before_it_and_no_other_station_has_it() {
        for station in 0..300 {
            let mut ids = vec![next_song_id(station, 0)];
            (1..SONGS).for_each(|_| ids.push(next_song_id(station, ids[ids.len() - 1])));
            assert_eq!(next_song_id(station, ids[ids.len() - 1]), ids[0]);
            assert!(ids.windows(2).all(|pair| pair[1] == pair[0] + 1));
            assert!(ids[ids.len() - 1] < next_song_id(station + 1, 0));
        }
    }
}
