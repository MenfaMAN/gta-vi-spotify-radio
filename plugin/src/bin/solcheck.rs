//! Tries the Spotify station without the game: starts Soloist as the plugin does, listens as the game would
//! and writes what the game would be given to a WAV.
//!
//!   solcheck <soloist folder> <seconds> <out.wav> [uri] [pause-at seconds]
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use spotify_radio::soloist::{Settings, Soloist};

const RATE: u32 = 48_000;
const BLOCK: usize = 480 * 2;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 4 {
        eprintln!("usage: solcheck <soloist folder> <seconds> <out.wav> [uri] [pause-at seconds]");
        std::process::exit(2);
    }
    let folder = PathBuf::from(&args[1]);
    let seconds: f64 = args[2].parse().expect("seconds");
    let pause_at: Option<f64> = args.get(5).and_then(|at| at.parse().ok());
    let settings = Settings { log_file: folder.join("solcheck-soloist.log"), folder, device: "GTA VI car radio".into(), start: "spotify:show:2Shpxw7dPoxRJCdfFXTWLE".into(), volume: 100 };
    let soloist = Arc::new(Soloist::new(settings, |line| println!("{line}")));
    let stop = Arc::new(AtomicBool::new(false));
    let threads = [
        std::thread::spawn({
            let (soloist, stop) = (soloist.clone(), stop.clone());
            move || soloist.run(&stop)
        }),
        std::thread::spawn({
            let (soloist, stop) = (soloist.clone(), stop.clone());
            move || soloist.capture(&stop)
        }),
    ];
    let started = Instant::now();
    let mut pcm: Vec<i16> = Vec::new();
    let mut block = [0i16; BLOCK];
    let (mut said, mut asked, mut paused) = (0u64, false, false);
    while started.elapsed().as_secs_f64() < seconds {
        // The game asks in step with real time.
        let due = (started.elapsed().as_secs_f64() * f64::from(RATE)) as usize * 2;
        while pcm.len() + BLOCK <= due {
            soloist.fill(&mut block, true);
            pcm.extend_from_slice(&block);
        }
        let now = soloist.now();
        if let (Some(uri), true, false) = (args.get(4).filter(|uri| uri.starts_with("spotify:")), now.ready, asked) {
            asked = true;
            soloist.play(uri);
        }
        if let (Some(at), false) = (pause_at, paused)
            && started.elapsed().as_secs_f64() >= at
        {
            paused = true;
            println!("pausing: now paused = {}", soloist.toggle_pause());
        }
        if started.elapsed().as_secs() > said {
            said = started.elapsed().as_secs();
            let tail = &pcm[pcm.len().saturating_sub(RATE as usize * 2)..];
            let rms = (tail.iter().map(|sample| f64::from(*sample).powi(2)).sum::<f64>() / tail.len().max(1) as f64).sqrt() / 32768.0;
            println!("{said:3} s  {:?}  {} - {}  {:.1} / {:.0} s  paused {}  volume {}  last second rms {rms:.4}", soloist.link(), now.by, now.title, now.seconds, now.length, now.paused, now.volume);
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    stop.store(true, Ordering::SeqCst);
    for thread in threads {
        let _ = thread.join();
    }
    let data: Vec<u8> = pcm.iter().flat_map(|sample| sample.to_le_bytes()).collect();
    let mut wav = Vec::with_capacity(44 + data.len());
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&2u16.to_le_bytes());
    wav.extend_from_slice(&RATE.to_le_bytes());
    wav.extend_from_slice(&(RATE * 4).to_le_bytes());
    wav.extend_from_slice(&4u16.to_le_bytes());
    wav.extend_from_slice(&16u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&(data.len() as u32).to_le_bytes());
    wav.extend_from_slice(&data);
    std::fs::write(&args[3], wav).expect("cannot write the WAV");
    let silent = pcm.iter().filter(|sample| **sample == 0).count() as f64 / pcm.len().max(1) as f64;
    println!("{:.1} s written to {}, {:.0}% of it silence", pcm.len() as f64 / 2.0 / f64::from(RATE), args[3], silent * 100.0);
}
