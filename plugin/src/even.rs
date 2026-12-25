//! Makes up for a program's own volume slider.
//!
//! The station plays what the Spotify app gives to Windows, and by then the app's own slider has been at it:
//! half a decibel quieter for each percent it is down (measured: the radio was 12.5 dB quieter at 75%, 25 dB at
//! 50% and 37.5 dB at 25%), while the game said "Volume 100". Nothing outside the app tells where that slider
//! stands. But Spotify brings its songs to about one loudness, or as near to it as their peaks allow: what the
//! loud parts of songs lack to both is the slider, and that much is put back here.
//!
//! - The loudness is that of ITU-R BS.1770, over stretches of three seconds, looked at once a second.
//! - What is made up for goes by the loud tenth of the last two minutes, so that a quiet passage stays quiet.
//! - Nothing is made quieter than it came, and nothing made louder goes over the top.
//! - What it came to is kept (`found`, and `known` the next time): the first song then starts at its level.

use std::collections::VecDeque;

use crate::audio::{CHANNELS, RATE};

/// How loud the loud tenth of a song is at a full slider, in LUFS (measured on four songs: -13.7 to -15.8).
const USUAL: f32 = -14.0;
/// No peak is brought over this, in dB of full scale.
const PEAK: f32 = -1.0;
/// The most that is made up for, in dB: a slider at 20%.
const MOST: f32 = 40.0;
/// Frames in a block, blocks in a stretch, and blocks from one look to the next.
const BLOCK: usize = RATE as usize / 10;
const STRETCH: usize = 30;
const LOOK: usize = 10;
/// A block with no sample over this is silence, and tells nothing.
const SILENCE: f32 = 0.00003;
/// Louder than any program plays: the volume of its session was changed a moment ago and is not what we go by.
const WRONG: f32 = 2.0;
/// Stretches remembered: two minutes of sound.
const REMEMBERED: usize = 120;
/// Stretches heard before anything is made louder with nothing known from the last time, and before more is
/// made up for than was known: a song may begin quietly.
const FIRST: usize = 3;
const SURE: usize = 20;
/// A stretch that lacks this much less than is made up for: the slider was put up.
const MOVED: f32 = 4.0;
/// How fast it gets louder and quieter, in dB a second.
const UP: f32 = 6.0;
const DOWN: f32 = 30.0;
/// Frames over which one lot's level goes over into the next one's, so that nothing clicks.
const GLIDE: usize = RATE as usize / 500;

/// The two filters of BS.1770 at 48 kHz: the head's lift of the highs, and the ear's weakness for the lows.
const WEIGHTS: [([f64; 3], [f64; 2]); 2] = [
    ([1.53512485958697, -2.69169618940638, 1.19839281085285], [-1.69065929318241, 0.73248077421585]),
    ([1.0, -2.0, 1.0], [-1.99004745483398, 0.99007225036621]),
];

#[derive(Debug, Default, Clone, Copy)]
struct Filter(f64, f64);

impl Filter {
    fn next(&mut self, (b, a): &([f64; 3], [f64; 2]), sample: f64) -> f64 {
        let out = b[0] * sample + self.0;
        self.0 = b[1] * sample - a[0] * out + self.1;
        self.1 = b[2] * sample - a[1] * out;
        out
    }
}

fn linear(decibels: f32) -> f32 {
    10f32.powf(decibels / 20.0)
}

/// Of a sample; far down for silence.
fn decibels(sample: f32) -> f32 {
    20.0 * sample.max(1e-9).log10()
}

/// In LUFS, of the mean square of the weighted sound of both sides together.
fn loudness(mean: f64) -> f32 {
    (-0.691 + 10.0 * mean.max(1e-15).log10()) as f32
}

#[derive(Debug, Default)]
pub struct Evener {
    filters: [[Filter; 2]; CHANNELS],
    /// The block being heard: its weighted squares added up, its highest sample, its frames.
    squares: f64,
    highest: f32,
    frames: usize,
    /// The last blocks that were not silence: mean square and highest sample.
    stretch: VecDeque<(f64, f32)>,
    /// Blocks since it was last looked at.
    since: usize,
    /// What each of the last stretches lacked, in dB.
    lacks: VecDeque<f32>,
    /// What was made up for the last time.
    known: Option<f32>,
    /// What is made up for, in dB: where it is going, and where it is.
    wanted: f32,
    gain: f32,
}

impl Evener {
    /// `known` is what was `found` the last time.
    pub fn new(known: Option<f32>) -> Evener {
        let known = known.filter(|known| known.is_finite()).map(|known| known.clamp(0.0, MOST));
        let gain = known.unwrap_or(0.0);
        Evener { known, wanted: gain, gain, ..Evener::default() }
    }

    /// How far the slider is down, in dB. None: not enough was heard to say so.
    pub fn found(&self) -> Option<f32> {
        (self.lacks.len() >= if self.known.is_some() { SURE } else { FIRST }).then_some(self.wanted)
    }

    /// Evens `samples`, which are as the program gave them to Windows.
    pub fn even(&mut self, samples: &mut [f32]) {
        let highest = samples.iter().fold(0.0f32, |most, sample| most.max(sample.abs()));
        if highest > WRONG {
            return;
        }
        self.hear(samples);
        let seconds = (samples.len() / CHANNELS) as f32 / RATE as f32;
        let gain = if self.wanted > self.gain { (self.gain + UP * seconds).min(self.wanted) } else { (self.gain - DOWN * seconds).max(self.wanted) };
        // Up to here before its highest sample is at the top. The glide starts within it too.
        let room = (PEAK - decibels(highest)).max(0.0);
        let (from, to) = (linear(self.gain.min(room)), linear(gain.min(room)));
        self.gain = gain.min(room);
        if from == 1.0 && to == 1.0 {
            return;
        }
        for (at, frame) in samples.chunks_exact_mut(CHANNELS).enumerate() {
            let gain = if at < GLIDE { from + (to - from) * at as f32 / GLIDE as f32 } else { to };
            frame.iter_mut().for_each(|sample| *sample *= gain);
        }
    }

    fn hear(&mut self, samples: &[f32]) {
        for frame in samples.chunks_exact(CHANNELS) {
            for (sample, [first, second]) in frame.iter().zip(&mut self.filters) {
                let weighted = second.next(&WEIGHTS[1], first.next(&WEIGHTS[0], f64::from(*sample)));
                self.squares += weighted * weighted;
                self.highest = self.highest.max(sample.abs());
            }
            self.frames += 1;
            if self.frames == BLOCK {
                self.block();
            }
        }
    }

    /// A block is full.
    fn block(&mut self) {
        let block = (self.squares / BLOCK as f64, self.highest);
        (self.squares, self.highest, self.frames) = (0.0, 0.0, 0);
        if block.1 < SILENCE {
            return;
        }
        self.stretch.push_back(block);
        if self.stretch.len() > STRETCH {
            self.stretch.pop_front();
        }
        self.since += 1;
        if self.stretch.len() == STRETCH && self.since >= LOOK {
            self.since = 0;
            let mean = self.stretch.iter().map(|(mean, _)| mean).sum::<f64>() / STRETCH as f64;
            let highest = self.stretch.iter().fold(0.0f32, |most, (_, highest)| most.max(*highest));
            self.lacking((USUAL - loudness(mean)).min(PEAK - decibels(highest)).clamp(0.0, MOST));
        }
    }

    /// The last stretch lacked `lack` dB to what songs have at a full slider.
    fn lacking(&mut self, lack: f32) {
        if lack < self.wanted - MOVED {
            // Louder than it can be with the slider where it was: what was heard before tells nothing any more.
            self.lacks.clear();
            self.known = Some(lack);
        }
        self.lacks.push_back(lack);
        if self.lacks.len() > REMEMBERED {
            self.lacks.pop_front();
        }
        let mut sorted: Vec<f32> = self.lacks.iter().copied().collect();
        sorted.sort_by(f32::total_cmp);
        let loud = sorted[sorted.len() / 10];
        self.wanted = match self.known {
            Some(known) if self.lacks.len() < SURE => known.min(loud),
            None if self.lacks.len() < FIRST => self.wanted,
            _ => loud,
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Noise as loud as a song at a full slider, `quieter` dB down.
    fn song(seconds: f32, quieter: f32) -> Vec<f32> {
        let mut seed = 0x2545_f491u32;
        let most = 0.173 * linear(-quieter);
        (0..(seconds * RATE as f32) as usize * CHANNELS)
            .map(|_| {
                seed ^= seed << 13;
                seed ^= seed >> 17;
                seed ^= seed << 5;
                (seed as f32 / u32::MAX as f32 * 2.0 - 1.0) * most
            })
            .collect()
    }

    /// What comes out, given in lots of ten milliseconds as the capture brings them.
    fn through(evener: &mut Evener, mut samples: Vec<f32>) -> Vec<f32> {
        samples.chunks_mut(RATE as usize / 100 * CHANNELS).for_each(|lot| evener.even(lot));
        samples
    }

    fn level(samples: &[f32]) -> f32 {
        10.0 * (samples.iter().map(|sample| f64::from(*sample).powi(2)).sum::<f64>() / samples.len() as f64).log10() as f32
    }

    fn at(samples: &[f32], from: f32, to: f32) -> f32 {
        let place = |seconds: f32| (seconds * RATE as f32) as usize * CHANNELS;
        level(&samples[place(from)..place(to)])
    }

    #[test]
    fn a_full_slider_changes_nothing() {
        let (mut evener, song) = (Evener::new(None), song(30.0, 0.0));
        let out = through(&mut evener, song.clone());
        assert!((level(&out) - level(&song)).abs() < 1.0, "{} {}", level(&out), level(&song));
        assert!(evener.found().is_some_and(|found| found < 1.0), "{:?}", evener.found());
        // Louder than usual, as with Spotify's evening-out switched off: left as it came, to the sample.
        let loud: Vec<f32> = song.iter().map(|sample| sample * 5.0).collect();
        assert_eq!(through(&mut Evener::new(None), loud.clone()), loud);
    }

    #[test]
    fn a_slider_that_is_down_is_made_up_for_and_known_the_next_time() {
        let full = level(&song(5.0, 0.0));
        for quieter in [12.5, 25.0, 37.5] {
            let mut evener = Evener::new(None);
            let out = through(&mut evener, song(20.0, quieter));
            assert!((at(&out, 0.0, 4.0) - (full - quieter)).abs() < 0.5, "nothing is guessed from the first seconds");
            assert!((at(&out, 14.0, 20.0) - full).abs() < 1.0, "{quieter}: {} for {full}", at(&out, 14.0, 20.0));
            let found = evener.found().unwrap();
            assert!((found - quieter).abs() < 1.0, "{quieter}: {found}");
            let out = through(&mut Evener::new(Some(found)), song(2.0, quieter));
            assert!((level(&out) - full).abs() < 1.0, "the next time it is right from the first sound");
        }
        // At 5% more is missing than is ever made up for.
        let mut evener = Evener::new(None);
        through(&mut evener, song(20.0, 47.5));
        assert_eq!(evener.found(), Some(MOST));
    }

    #[test]
    fn a_quiet_passage_stays_quiet() {
        // At the beginning, with a full slider known from the last time.
        let mut evener = Evener::new(Some(0.0));
        let quiet = song(12.0, 20.0);
        assert_eq!(through(&mut evener, quiet.clone()), quiet);
        assert_eq!(evener.found(), None);
        // After a minute of the usual, three quarters of a minute of it.
        let mut evener = Evener::new(None);
        through(&mut evener, song(60.0, 25.0));
        let out = through(&mut evener, song(45.0, 40.0));
        assert!((level(&out) - (level(&song(5.0, 0.0)) - 15.0)).abs() < 1.5, "{}", level(&out));
    }

    #[test]
    fn a_slider_put_up_is_followed_at_once_and_nothing_goes_over_the_top() {
        let mut evener = Evener::new(Some(25.0));
        let out = through(&mut evener, song(8.0, 0.0));
        let highest = out.iter().fold(0.0f32, |most, sample| most.max(sample.abs()));
        assert!(highest <= 1.0, "{highest}");
        assert!((at(&out, 6.0, 8.0) - level(&song(5.0, 0.0))).abs() < 1.0, "{}", at(&out, 6.0, 8.0));
        assert!(evener.found().is_none_or(|found| found < 1.0));
    }

    #[test]
    fn silence_and_a_session_at_another_volume_tell_nothing() {
        let mut evener = Evener::new(Some(25.0));
        through(&mut evener, vec![0.0; RATE as usize * CHANNELS * 30]);
        assert_eq!((evener.found(), evener.gain), (None, 25.0));
        let burst: Vec<f32> = song(5.0, -60.0);
        assert_eq!(through(&mut evener, burst.clone())[..], burst[..]);
        let out = through(&mut evener, song(2.0, 25.0));
        assert!((level(&out) - level(&song(5.0, 0.0))).abs() < 1.0);
        assert_eq!((Evener::new(Some(f32::NAN)).gain, Evener::new(Some(90.0)).gain, Evener::new(Some(-3.0)).gain), (0.0, MOST, 0.0));
    }
}
