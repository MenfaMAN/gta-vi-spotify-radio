//! The covers of playlists, albums, shows and songs: fetched once from Spotify's picture servers, kept on
//! disk, and held in memory at the sizes they are drawn in.

use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use image::RgbaImage;
use image::imageops::FilterType;

const IDLE: Duration = Duration::from_millis(40);
const TIMEOUT: Duration = Duration::from_secs(12);
const WAITING_MOST: usize = 300;
/// More covers than this in memory, and all are let go (they come back from the disk).
const KEPT_MOST: usize = 900;
const BYTES_MOST: u64 = 4 * 1024 * 1024;

type Wanted = (String, u32);

pub struct Covers {
    folder: PathBuf,
    kept: Mutex<HashMap<Wanted, Option<Arc<RgbaImage>>>>,
    waiting: Mutex<VecDeque<Wanted>>,
    /// Goes up with every cover that arrived.
    version: AtomicU32,
}

impl Covers {
    /// `folder` is where the fetched files are kept.
    pub fn new(folder: PathBuf) -> Covers {
        let _ = std::fs::create_dir_all(&folder);
        Covers { folder, kept: Mutex::default(), waiting: Mutex::default(), version: AtomicU32::new(0) }
    }

    pub fn version(&self) -> u32 {
        self.version.load(Ordering::Relaxed)
    }

    /// The cover at `url` as a square of `size` pixels, once it is there; asked for when it is not.
    pub fn get(&self, url: &str, size: u32) -> Option<Arc<RgbaImage>> {
        if url.is_empty() {
            return None;
        }
        let wanted = (url.to_string(), size);
        if let Some(known) = self.kept.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).get(&wanted) {
            return known.clone();
        }
        let mut waiting = self.waiting.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if !waiting.contains(&wanted) {
            // What was asked for last is on screen now: it goes first.
            waiting.push_front(wanted);
            waiting.truncate(WAITING_MOST);
        }
        None
    }

    /// Fetches what is asked for, until `stop`. On a thread of its own.
    pub fn run(&self, stop: &AtomicBool) {
        let agent: ureq::Agent = ureq::Agent::config_builder().timeout_global(Some(TIMEOUT)).tls_config(ureq::tls::TlsConfig::builder().provider(ureq::tls::TlsProvider::NativeTls).build()).build().into();
        while !stop.load(Ordering::SeqCst) {
            let next = self.waiting.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).pop_front();
            let Some((url, size)) = next else {
                std::thread::sleep(IDLE);
                continue;
            };
            let image = if url.contains(crate::demo::AND) { self.four(&agent, &url, size) } else { self.one(&agent, &url, size) };
            let mut kept = self.kept.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            if kept.len() >= KEPT_MOST {
                kept.clear();
            }
            kept.insert((url, size), image);
            drop(kept);
            self.version.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// The cover at `url`, or the one the demo draws, as a square of `size` pixels.
    fn one(&self, agent: &ureq::Agent, url: &str, size: u32) -> Option<Arc<RgbaImage>> {
        match url.strip_prefix(crate::demo::COVER) {
            Some(seed) => Some(Arc::new(crate::demo::art(seed.parse().unwrap_or(0), size))),
            None => self.load(agent, url).and_then(|bytes| image::load_from_memory(&bytes).ok()).map(|image| Arc::new(image.resize_to_fill(size, size, FilterType::CatmullRom).to_rgba8())),
        }
    }

    /// Four covers in one, as Spotify shows a playlist that has no picture of its own: the demo's
    /// playlists name theirs one after the other.
    fn four(&self, agent: &ureq::Agent, urls: &str, size: u32) -> Option<Arc<RgbaImage>> {
        let half = size.div_ceil(2);
        let mut whole = RgbaImage::new(half * 2, half * 2);
        for (at, url) in urls.split(crate::demo::AND).take(4).enumerate() {
            let quarter = self.one(agent, url, half)?;
            image::imageops::replace(&mut whole, &*quarter, i64::from(at as u32 % 2 * half), i64::from(at as u32 / 2 * half));
        }
        Some(Arc::new(image::imageops::crop_imm(&whole, 0, 0, size, size).to_image()))
    }

    /// Nothing is waiting to be fetched.
    pub fn idle(&self) -> bool {
        self.waiting.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).is_empty()
    }

    fn load(&self, agent: &ureq::Agent, url: &str) -> Option<Vec<u8>> {
        let file = self.folder.join(format!("{:016x}", fnv(url)));
        if let Ok(bytes) = std::fs::read(&file) {
            return Some(bytes);
        }
        if !url.starts_with("https://") {
            return None;
        }
        let bytes = agent.get(url).call().ok()?.body_mut().with_config().limit(BYTES_MOST).read_to_vec().ok()?;
        let _ = std::fs::write(file, &bytes);
        Some(bytes)
    }
}

fn fnv(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn four_covers_make_one_a_quarter_each() {
        let folder = std::env::temp_dir().join(format!("radio-covers-{}", std::process::id()));
        let covers = Covers::new(folder.clone());
        let agent: ureq::Agent = ureq::Agent::config_builder().build().into();
        let whole = covers.four(&agent, "demo:1|demo:2|demo:3|demo:4", 63).unwrap();
        assert_eq!(whole.dimensions(), (63, 63));
        let quarter = |seed: u32| crate::demo::art(seed, 32);
        assert_eq!(whole.get_pixel(5, 5), quarter(1).get_pixel(5, 5));
        assert_eq!(whole.get_pixel(32 + 5, 5), quarter(2).get_pixel(5, 5));
        assert_eq!(whole.get_pixel(5, 32 + 5), quarter(3).get_pixel(5, 5));
        assert_eq!(whole.get_pixel(32 + 5, 32 + 5), quarter(4).get_pixel(5, 5));
        // One that cannot be had, and there is no picture rather than a hole in it.
        assert!(covers.four(&agent, "demo:1|nowhere|demo:3|demo:4", 64).is_none());
        let _ = std::fs::remove_dir_all(&folder);
    }
}
