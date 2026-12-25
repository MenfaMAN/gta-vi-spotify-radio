//! Taking the sound of another program on this PC for the game's radio. Both of the station's sources do
//! it this way: Spotify's own player run beside the game (`soloist`) and the Spotify app (`desktop`).
//!
//! - The program plays to Windows as any program does. Its audio session is turned down to `QUIET`, so
//!   nothing of it is heard on the speakers.
//! - A process loopback capture takes what that program plays. Windows taps it after the session volume,
//!   so what is taken is brought back to full level by one over that volume.
//! - What was taken is held here for a moment (`Held`) until the game asks for it.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use windows::Win32::Media::Audio::Endpoints::IAudioMeterInformation;
use windows::Win32::Media::Audio::{AudioSessionStateActive, DEVICE_STATE_ACTIVE, IAudioSessionControl2, IAudioSessionManager2, IMMDeviceEnumerator, ISimpleAudioVolume, MMDeviceEnumerator, eRender};
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance};
use windows::core::{GUID, Interface};

use crate::audio::{CHANNELS, RATE};

/// The session volume a program is turned down to: 80 dB down, which no speaker makes audible.
pub const QUIET: f32 = 0.0001;
/// A session at this or less was turned down by us: nobody sets that by hand.
pub const DOWN: f32 = QUIET * 2.0;
/// Audio held before the game is given any, and after it ran dry.
pub const READY: usize = RATE as usize * 15 / 100;
/// More than this is never held: the oldest goes (the game stopped asking for a moment).
pub const HELD_MOST: usize = RATE as usize * 6 / 10;
/// The game asked within this: someone is listening.
pub const LISTENING: Duration = Duration::from_millis(400);
/// Samples up to this are silence; a pause within a song is shorter than `SOUNDED`.
const SILENCE: u16 = 8;
const SOUNDED: Duration = Duration::from_secs(2);

/// How the sound flowed to the game since this was last written to the log.
#[derive(Debug, Default, PartialEq)]
pub struct Flow {
    /// Times the game asked while the sound flowed.
    pub asked: u32,
    /// The least and the most that was held when it asked, in samples.
    pub held: (usize, usize),
    /// Times too little was held, so that the game got silence until enough was held again.
    pub dry: u32,
    /// Samples thrown away because too much was held.
    pub thrown: usize,
}

impl Flow {
    fn note(&mut self, held: usize) {
        self.held = if self.asked == 0 { (held, held) } else { (self.held.0.min(held), self.held.1.max(held)) };
        self.asked += 1;
    }

    pub fn told(&self) -> String {
        let ms = |samples: usize| samples / CHANNELS * 1000 / RATE as usize;
        format!("Spotify: sound: asked for {} times, {} to {} ms held, ran dry {} times, {} ms thrown away", self.asked, ms(self.held.0), ms(self.held.1), self.dry, ms(self.thrown))
    }
}

/// The sound taken from the program and not yet given to the game, and who asked for it when.
#[derive(Default)]
pub struct Held {
    queue: VecDeque<i16>,
    /// The game is being given audio (enough was held); false after it ran dry.
    flowing: bool,
    filled_at: Option<Instant>,
    /// When the listener's own radio last asked.
    own_at: Option<Instant>,
    /// When that was last given something that is not silence.
    sounded_at: Option<Instant>,
    flow: Flow,
    /// Times the game asked at all since this was last read, and how many of them for the listener's
    /// own radio: counted whether or not there was sound to give.
    calls: (u32, u32),
}

impl Held {
    /// The game wants `out.len() / 2` frames now, for the listener's `own` radio or for another one near
    /// them. Never waits: what is not ready is silence.
    pub fn fill(&mut self, out: &mut [i16], own: bool) {
        self.give(out, own);
        if own && out.iter().any(|sample| sample.unsigned_abs() > SILENCE) {
            self.sounded_at = Some(Instant::now());
        }
    }

    fn give(&mut self, out: &mut [i16], own: bool) {
        let now = Instant::now();
        self.filled_at = Some(now);
        self.calls.0 = self.calls.0.saturating_add(1);
        if own {
            self.own_at = Some(now);
            self.calls.1 = self.calls.1.saturating_add(1);
        }
        let reserve = READY * CHANNELS;
        if !self.flowing && self.queue.len() >= reserve {
            self.flowing = true;
        }
        if !self.flowing {
            return out.fill(0);
        }
        let held = self.queue.len();
        self.flow.note(held);
        let wanted = out.len();
        if held >= wanted {
            for (to, from) in out.iter_mut().zip(self.queue.drain(..wanted)) {
                *to = from;
            }
            return;
        }
        // More is asked for than is held (a radio just switched on asks for half a second at once):
        // silence first, then what is held beyond the reserve, so that it joins what comes after it.
        // With the reserve gone too, the flow starts over once enough is held again.
        let give = held.saturating_sub(reserve) / CHANNELS * CHANNELS;
        let silent = out.len() - give;
        out[..silent].fill(0);
        for (to, from) in out[silent..].iter_mut().zip(self.queue.drain(..give)) {
            *to = from;
        }
        if self.queue.len() < reserve {
            self.flowing = false;
            self.flow.dry += 1;
        }
    }

    /// The capture has `samples` more. With nobody listening nothing is kept, so that what is heard next
    /// is what plays then.
    pub fn take(&mut self, samples: &[i16]) {
        if !self.listening() {
            return self.clear();
        }
        self.queue.extend(samples);
        if self.queue.len() > HELD_MOST * CHANNELS {
            let over = self.queue.len() - READY * CHANNELS;
            self.queue.drain(..over);
            self.flow.thrown += over;
        }
    }

    /// The game took audio within the last moment: someone is listening.
    pub fn listening(&self) -> bool {
        self.filled_at.is_some_and(|at| at.elapsed() < LISTENING)
    }

    /// The listener's own radio did.
    pub fn own(&self) -> bool {
        self.own_at.is_some_and(|at| at.elapsed() < LISTENING)
    }

    /// Whether the listener's own radio asks for sound now, and whether it was given some within the last
    /// moments that is more than silence.
    pub fn hearing(&self) -> (bool, bool) {
        (self.own(), self.sounded_at.is_some_and(|at| at.elapsed() < SOUNDED))
    }

    /// Lets go of what is held: the flow starts over once enough is held again.
    pub fn clear(&mut self) {
        self.queue.clear();
        self.flowing = false;
    }

    /// Samples held now.
    pub fn len(&self) -> usize {
        self.queue.len()
    }

    pub fn is_empty(&self) -> bool {
        self.queue.is_empty()
    }

    /// How the sound flowed since this was last asked.
    pub fn take_flow(&mut self) -> Flow {
        std::mem::take(&mut self.flow)
    }

    /// How often the game asked since this was last read: at all, and for the listener's own radio.
    pub fn take_calls(&mut self) -> (u32, u32) {
        std::mem::take(&mut self.calls)
    }
}

pub fn to_i16(sample: f32) -> i16 {
    (sample * 32767.0).clamp(-32768.0, 32767.0) as i16
}

/// `samples` as the game takes them, at `volume`, in place of what was in `out`.
pub fn whole(samples: &[f32], volume: f32, out: &mut Vec<i16>) {
    out.clear();
    out.extend(samples.iter().map(|sample| to_i16(sample * volume)));
}

/// Takes what process `pid` and the processes it started play, as 48 kHz stereo, while `keep` says so. On
/// a thread of its own, with COM started on it. Each lot is multiplied by `gain` and handed to `take`, which
/// makes of it what the game takes with `whole`.
pub fn capture(pid: u32, log: &dyn Fn(&str), keep: &dyn Fn() -> bool, gain: &dyn Fn() -> f32, take: &mut dyn FnMut(&mut [f32])) -> Result<(), Box<dyn std::error::Error>> {
    let format = wasapi::WaveFormat::new(32, 32, wasapi::SampleType::Float, RATE as usize, CHANNELS, None);
    let mut client = wasapi::AudioClient::new_application_loopback_client(pid, true)?;
    client.initialize_client(&format, wasapi::Direction::Capture, wasapi::StreamMode::EventsShared { autoconvert: true, buffer_duration_hns: 0 }, None)?;
    let event = client.set_get_eventhandle()?;
    let capture = client.get_audiocaptureclient()?;
    let block = CHANNELS * 4;
    let mut buffer = vec![0u8; RATE as usize * block];
    let mut samples: Vec<f32> = Vec::new();
    client.start_stream()?;
    log(&format!("Spotify: taking the sound of process {pid}"));
    while keep() {
        let _ = event.wait_for_event(50);
        let gain = gain();
        samples.clear();
        while capture.get_next_packet_size()?.is_some_and(|frames| frames > 0) {
            let (frames, _) = capture.read_from_device(&mut buffer)?;
            if frames == 0 {
                break;
            }
            samples.extend(buffer[..frames as usize * block].chunks_exact(4).map(|sample| f32::from_le_bytes([sample[0], sample[1], sample[2], sample[3]]) * gain));
        }
        if !samples.is_empty() {
            take(&mut samples);
        }
    }
    client.stop_stream()?;
    Ok(())
}

/// How loud an audio session is set, and whether it is muted.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Level {
    pub volume: f32,
    pub muted: bool,
}

/// The volume controls of the audio sessions of the processes `ours` says yes to, on every output.
fn sessions(ours: &dyn Fn(u32) -> bool) -> Vec<ISimpleAudioVolume> {
    let mut found = Vec::new();
    unsafe {
        let Ok(enumerator) = CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL) else {
            return found;
        };
        let Ok(devices) = enumerator.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE) else {
            return found;
        };
        for at in 0..devices.GetCount().unwrap_or(0) {
            let Ok(sessions) = devices.Item(at).and_then(|device| device.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None)).and_then(|manager| manager.GetSessionEnumerator()) else {
                continue;
            };
            for at in 0..sessions.GetCount().unwrap_or(0) {
                let Ok(session) = sessions.GetSession(at) else {
                    continue;
                };
                if !session.cast::<IAudioSessionControl2>().and_then(|session| session.GetProcessId()).is_ok_and(ours) {
                    continue;
                }
                if let Ok(volume) = session.cast::<ISimpleAudioVolume>() {
                    found.push(volume);
                }
            }
        }
    }
    found
}

/// What a program's audio sessions do right now, on every output.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Sounding {
    /// It has a session that is running, be it with silence.
    pub running: bool,
    /// The loudest sample of the last moment, 0 to 1, as the program gave it to Windows: the volume its session is
    /// set to does not count (measured: the same at 1.0 and at `QUIET`).
    pub peak: f32,
}

/// The loudest sample of the last moment of the programs `ours`, 0 to 1, whatever volume they are set to.
pub fn peak(ours: &dyn Fn(u32) -> bool) -> f32 {
    sounding(ours).peak
}

pub fn sounding(ours: &dyn Fn(u32) -> bool) -> Sounding {
    let mut found = Sounding::default();
    for session in sessions(ours) {
        unsafe {
            found.running |= session.cast::<IAudioSessionControl2>().and_then(|session| session.GetState()).is_ok_and(|state| state == AudioSessionStateActive);
            found.peak = found.peak.max(session.cast::<IAudioMeterInformation>().and_then(|meter| meter.GetPeakValue()).unwrap_or(0.0));
        }
    }
    found
}

fn level_of(session: &ISimpleAudioVolume) -> Level {
    unsafe { Level { volume: session.GetMasterVolume().unwrap_or(1.0), muted: session.GetMute().is_ok_and(|mute| mute.as_bool()) } }
}

/// How the sessions of `ours` are set now, one for each session; empty while they have none.
pub fn levels(ours: &dyn Fn(u32) -> bool) -> Vec<Level> {
    sessions(ours).iter().map(level_of).collect()
}

/// What turning a program down came to.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Down {
    /// The session volume now in force: the loudest of its sessions.
    pub now: f32,
    /// How the loudest of its sessions was set before.
    pub was: Level,
}

/// Turns the audio sessions of `ours` down to `QUIET` on every output and unmutes them (a muted session
/// gives the capture nothing). None while they have no session.
pub fn turn_down(ours: &dyn Fn(u32) -> bool) -> Option<Down> {
    let mut found: Option<Down> = None;
    for session in sessions(ours) {
        let was = level_of(&session);
        unsafe {
            if (was.volume - QUIET).abs() > QUIET / 100.0 {
                let _ = session.SetMasterVolume(QUIET, &GUID::zeroed());
            }
            if was.muted {
                let _ = session.SetMute(false, &GUID::zeroed());
            }
            let now = session.GetMasterVolume().unwrap_or(1.0);
            found = Some(found.map_or(Down { now, was }, |other| Down { now: other.now.max(now), was: if was.volume > other.was.volume { was } else { other.was } }));
        }
    }
    found
}

/// Sets the sessions of `ours` that were turned down back to `level`: those the listener set themselves
/// are left alone. Gives how many were set back.
pub fn give_back(ours: &dyn Fn(u32) -> bool, level: Level) -> usize {
    let mut given = 0;
    for session in sessions(ours) {
        unsafe {
            if session.GetMasterVolume().unwrap_or(1.0) > DOWN {
                continue;
            }
            if session.SetMasterVolume(level.volume.clamp(0.0, 1.0), &GUID::zeroed()).is_ok() {
                given += 1;
            }
            if level.muted {
                let _ = session.SetMute(true, &GUID::zeroed());
            }
        }
    }
    given
}

#[cfg(test)]
mod tests {
    use super::*;

    fn listened(held: &mut Held) {
        held.fill(&mut [0i16; 2], false);
    }

    #[test]
    fn the_game_gets_audio_only_once_enough_is_held_and_silence_when_it_runs_dry() {
        let mut held = Held::default();
        let mut out = [7i16; 8];
        held.queue.extend([1i16; 100]);
        held.fill(&mut out, true);
        assert_eq!(out, [0; 8]);
        held.queue.extend(std::iter::repeat_n(2i16, READY * CHANNELS));
        held.fill(&mut out, true);
        assert_eq!(out, [1; 8]);
        // Too little held: silence, and what is held stays for when the flow starts over.
        held.queue.truncate(4);
        held.fill(&mut out, true);
        assert_eq!((out, held.len(), held.flow.dry), ([0; 8], 4, 1));
        held.queue.extend([3i16; 100]);
        held.fill(&mut out, true);
        assert_eq!(out, [0; 8]);
    }

    #[test]
    fn a_radio_just_switched_on_gets_silence_first_and_the_sound_joined_to_what_follows() {
        let mut held = Held::default();
        // The reserve and four samples more are held; the game asks for far more than that at once.
        held.queue.extend([5i16; 4]);
        held.queue.extend(std::iter::repeat_n(6i16, READY * CHANNELS));
        let mut out = vec![7i16; READY * CHANNELS * 3];
        held.fill(&mut out, false);
        let (silent, sound) = out.split_at(out.len() - 4);
        assert!(silent.iter().all(|sample| *sample == 0));
        assert_eq!(sound, [5; 4]);
        // The reserve is still there and the flow goes on: the next, usual, question is answered in full.
        assert_eq!((held.len(), held.flowing, held.flow.dry), (READY * CHANNELS, true, 0));
        let mut out = [7i16; 8];
        held.fill(&mut out, false);
        assert_eq!(out, [6; 8]);
    }

    #[test]
    fn only_the_listeners_own_radio_is_noted_as_theirs_and_the_flow_is_told() {
        let mut held = Held::default();
        let mut out = [0i16; 8];
        assert_eq!((held.listening(), held.own()), (false, false));
        held.fill(&mut out, false);
        assert_eq!((held.listening(), held.own()), (true, false));
        held.fill(&mut out, true);
        assert_eq!((held.listening(), held.own()), (true, true));
        let flow = Flow { asked: 1800, held: (9600, 19200), dry: 2, thrown: 48_000 };
        assert_eq!(flow.told(), "Spotify: sound: asked for 1800 times, 100 to 200 ms held, ran dry 2 times, 500 ms thrown away");
    }

    #[test]
    fn sound_counts_as_heard_when_the_own_radio_was_given_more_than_silence() {
        let mut out = [0i16; 8];
        for (sample, own, heard) in [(0i16, true, (true, false)), (8, true, (true, false)), (900, false, (false, false)), (900, true, (true, true)), (-900, true, (true, true))] {
            let mut held = Held::default();
            assert_eq!(held.hearing(), (false, false));
            held.queue.extend(std::iter::repeat_n(sample, READY * CHANNELS));
            held.fill(&mut out, own);
            assert_eq!(held.hearing(), heard, "{sample} {own}");
        }
        // Asked for with nothing there yet: silence.
        let mut held = Held::default();
        held.fill(&mut out, true);
        assert_eq!(held.hearing(), (true, false));
    }

    #[test]
    fn nothing_is_kept_while_nobody_listens_and_never_more_than_the_most() {
        let mut held = Held::default();
        held.take(&[1i16; 64]);
        assert!(held.is_empty());
        listened(&mut held);
        held.take(&[1i16; 64]);
        assert_eq!(held.len(), 64);
        // Too much: the oldest goes, down to what the flow starts with.
        held.take(&vec![2i16; HELD_MOST * CHANNELS]);
        assert_eq!((held.len(), held.take_flow().thrown), (READY * CHANNELS, HELD_MOST * CHANNELS + 64 - READY * CHANNELS));
        held.clear();
        assert_eq!((held.len(), held.flowing), (0, false));
        assert_eq!((to_i16(1.5), to_i16(-1.5), to_i16(0.5)), (32767, -32768, 16383));
    }
}
