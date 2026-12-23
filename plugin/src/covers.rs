//! The covers of playlists, albums, shows and songs: fetched once from Spotify's picture servers, kept on
//! disk, and held in memory at the sizes they are drawn in. Only so many bytes of them are held: the ones
//! not asked for longest go first, and those of the page that is on the screen always stay.

use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use image::RgbaImage;
use image::imageops::FilterType;

use crate::mem::{self, Holder};

const IDLE: Duration = Duration::from_millis(40);
const TIMEOUT: Duration = Duration::from_secs(12);
const WAITING_MOST: usize = 300;
/// With the cuts switched off, as it was: more covers than this in memory, and all are let go.
const KEPT_MOST: usize = 900;
/// Covers held in memory, in bytes: three or four pages' worth, so that going back to a page just left
/// finds its covers there. A page of the panel needs up to about 2.5 MB of them.
pub const KEPT_BYTES: usize = 8 * 1024 * 1024;
const BYTES_MOST: u64 = 4 * 1024 * 1024;
/// Pictures handed over that are kept: what plays now and what played just before.
const GIVEN_MOST: usize = 4;
/// Covers asked for less than this long after one another are of one painting of a page.
const ONE_PAINTING: Duration = Duration::from_millis(40);
/// What a cover costs beside its pixels: its place in the list and its name there.
const BESIDE: usize = 96;

/// Who asks for covers: the panel under the radio menu, or the app on the phone. Each has a page of its
/// own, and the covers of both pages are kept.
pub const PANEL: usize = 0;
pub const PHONE: usize = 1;
const USERS: usize = 2;

type Wanted = (String, u32);

struct Held {
    /// None: it could not be had.
    image: Option<Arc<RgbaImage>>,
    /// When it was last asked for, as `Kept::clock` counts.
    used: u64,
    /// For whose page, and for which painting of it.
    user: usize,
    painting: u32,
}

#[derive(Default)]
struct Kept {
    held: HashMap<Wanted, Held>,
    bytes: usize,
    /// Goes up with every asking.
    clock: u64,
    /// Who is asking now, the number of each one's latest painting, and when a cover was last asked for.
    user: usize,
    paintings: [u32; USERS],
    asked_at: Option<Instant>,
}

impl Kept {
    fn weight((url, _): &Wanted, image: &Option<Arc<RgbaImage>>) -> usize {
        image.as_ref().map_or(0, |image| image.as_raw().len()) + url.len() + BESIDE
    }

    fn remove(&mut self, wanted: &Wanted) {
        if let Some(held) = self.held.remove(wanted) {
            self.bytes -= Kept::weight(wanted, &held.image);
        }
    }

    fn insert(&mut self, wanted: Wanted, user: usize, image: Option<Arc<RgbaImage>>) {
        self.remove(&wanted);
        self.bytes += Kept::weight(&wanted, &image);
        self.held.insert(wanted, Held { image, used: self.clock, user, painting: self.paintings[user] });
    }

    /// Lets go of the covers not asked for longest until `most` bytes are held, but of none that the
    /// latest painting of a page asked for: that page is on the screen, or will be when it is next shown.
    fn shrink(&mut self, most: usize) {
        while self.bytes > most {
            let oldest = self.held.iter().filter(|(_, held)| held.painting != self.paintings[held.user]).min_by_key(|(_, held)| held.used).map(|(wanted, _)| wanted.clone());
            match oldest {
                Some(wanted) => self.remove(&wanted),
                None => break,
            }
        }
    }

    fn tell(&self) {
        mem::hold(Holder::Covers, self.bytes, self.held.values().filter(|held| held.image.is_some()).count());
    }
}

pub struct Covers {
    folder: PathBuf,
    kept: Mutex<Kept>,
    waiting: Mutex<VecDeque<(Wanted, usize)>>,
    /// Pictures handed over as files, not fetched: the last few, by the names they were given under.
    given: Mutex<Vec<(String, Arc<Vec<u8>>)>>,
    /// Goes up with every cover that arrived.
    version: AtomicU32,
}

impl Covers {
    /// `folder` is where the fetched files are kept.
    pub fn new(folder: PathBuf) -> Covers {
        let _ = std::fs::create_dir_all(&folder);
        Covers { folder, kept: Mutex::default(), waiting: Mutex::default(), given: Mutex::default(), version: AtomicU32::new(0) }
    }

    fn kept(&self) -> MutexGuard<'_, Kept> {
        self.kept.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Hands over the picture `file` (a JPEG or a PNG as it is) under `name`: `get` gives it from then on
    /// as it gives a fetched one. For the cover the Spotify app on this PC shows, which has no address.
    pub fn give(&self, name: &str, file: Arc<Vec<u8>>) {
        let mut given = self.given.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        given.retain(|(known, _)| known != name);
        given.push((name.to_string(), file));
        if given.len() > GIVEN_MOST {
            given.remove(0);
        }
        drop(given);
        // Asked for before it was handed over, it was noted as not to be had: it is asked for anew.
        let mut kept = self.kept();
        let stale: Vec<Wanted> = kept.held.keys().filter(|(url, _)| url == name).cloned().collect();
        stale.iter().for_each(|wanted| kept.remove(wanted));
        kept.tell();
        drop(kept);
        self.version.fetch_add(1, Ordering::Relaxed);
    }

    pub fn version(&self) -> u32 {
        self.version.load(Ordering::Relaxed)
    }

    /// Who asks for covers from now on: `PANEL` or `PHONE`.
    pub fn user(&self, user: usize) {
        self.kept().user = user.min(USERS - 1);
    }

    /// The cover at `url` as a square of `size` pixels, once it is there; asked for when it is not.
    pub fn get(&self, url: &str, size: u32) -> Option<Arc<RgbaImage>> {
        self.get_at(url, size, Instant::now())
    }

    fn get_at(&self, url: &str, size: u32, now: Instant) -> Option<Arc<RgbaImage>> {
        if url.is_empty() {
            return None;
        }
        let wanted = (url.to_string(), size);
        let mut kept = self.kept();
        // A page is painted in one go: a cover asked for after a pause begins the next painting.
        let user = kept.user;
        if kept.asked_at.is_none_or(|at| now.saturating_duration_since(at) >= ONE_PAINTING) {
            kept.paintings[user] += 1;
        }
        kept.asked_at = Some(now);
        kept.clock += 1;
        let (clock, painting) = (kept.clock, kept.paintings[user]);
        if let Some(known) = kept.held.get_mut(&wanted) {
            (known.used, known.user, known.painting) = (clock, user, painting);
            return known.image.clone();
        }
        drop(kept);
        let mut waiting = self.waiting.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if !waiting.iter().any(|(known, _)| *known == wanted) {
            // What was asked for last is on screen now: it goes first.
            waiting.push_front((wanted, user));
            waiting.truncate(WAITING_MOST);
        }
        None
    }

    /// Fetches what is asked for, until `stop`. On a thread of its own.
    pub fn run(&self, stop: &AtomicBool) {
        // A connection is kept for the next cover of a page, but only one, and with small buffers: as the
        // library comes, each connection left open holds a quarter of a megabyte, for good.
        let lean = ureq::Agent::config_builder().max_idle_connections(1).max_idle_connections_per_host(1).max_idle_age(Duration::from_secs(20)).input_buffer_size(16 * 1024).output_buffer_size(8 * 1024);
        let builder = if mem::cuts() { lean } else { ureq::Agent::config_builder() };
        let agent: ureq::Agent = builder.timeout_global(Some(TIMEOUT)).tls_config(ureq::tls::TlsConfig::builder().provider(ureq::tls::TlsProvider::NativeTls).build()).build().into();
        while !stop.load(Ordering::SeqCst) {
            let next = self.waiting.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).pop_front();
            let Some(((url, size), user)) = next else {
                std::thread::sleep(IDLE);
                continue;
            };
            let image = if url.contains(crate::demo::AND) { self.four(&agent, &url, size) } else { self.one(&agent, &url, size) };
            self.keep((url, size), user, image);
        }
    }

    /// A cover has come (or cannot be had): it is kept, and older ones make room for it.
    fn keep(&self, wanted: Wanted, user: usize, image: Option<Arc<RgbaImage>>) {
        let mut kept = self.kept();
        if !mem::cuts() && kept.held.len() >= KEPT_MOST {
            kept.held.clear();
            kept.bytes = 0;
        }
        kept.insert(wanted, user, image);
        if mem::cuts() {
            kept.shrink(KEPT_BYTES);
        }
        kept.tell();
        drop(kept);
        self.version.fetch_add(1, Ordering::Relaxed);
    }

    /// Nothing of ours is on the screen: only the covers of the pages as they were last painted are
    /// kept, so that a page shown again has its covers at once. Gives the bytes held before and after.
    pub fn rest(&self) -> (usize, usize) {
        let mut kept = self.kept();
        let before = kept.bytes;
        kept.shrink(0);
        kept.held.shrink_to_fit();
        kept.tell();
        (before, kept.bytes)
    }

    /// Bytes of covers held, and how many covers that is.
    pub fn held(&self) -> (usize, usize) {
        let kept = self.kept();
        (kept.bytes, kept.held.values().filter(|held| held.image.is_some()).count())
    }

    /// The cover at `url`, or the one the demo draws, as a square of `size` pixels.
    fn one(&self, agent: &ureq::Agent, url: &str, size: u32) -> Option<Arc<RgbaImage>> {
        match url.strip_prefix(crate::demo::COVER) {
            Some(seed) => Some(Arc::new(crate::demo::art(seed.parse().unwrap_or(0), size))),
            None => {
                let given = self.given.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).iter().find(|(name, _)| name == url).map(|(_, file)| file.clone());
                let file = match given {
                    Some(file) => file,
                    None => Arc::new(self.load(agent, url)?),
                };
                // Kept no larger than it is drawn: the file's own size is only held while it is read.
                image::load_from_memory(&file).ok().map(|image| Arc::new(image.resize_to_fill(size, size, FilterType::CatmullRom).to_rgba8()))
            }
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

    #[test]
    fn a_picture_handed_over_is_given_as_a_fetched_one_is() {
        let folder = std::env::temp_dir().join(format!("radio-covers-given-{}", std::process::id()));
        let covers = Covers::new(folder.clone());
        let agent: ureq::Agent = ureq::Agent::config_builder().build().into();
        let mut file = std::io::Cursor::new(Vec::new());
        image::RgbaImage::from_pixel(30, 20, image::Rgba([200, 40, 40, 255])).write_to(&mut file, image::ImageFormat::Png).unwrap();
        // Asked for before it is there: not to be had, and noted so.
        assert!(covers.one(&agent, "appcover:1", 16).is_none());
        covers.keep(("appcover:1".to_string(), 16), PANEL, None);
        let version = covers.version();
        covers.give("appcover:1", Arc::new(file.into_inner()));
        assert!(covers.version() > version);
        {
            let kept = covers.kept();
            assert!(kept.held.is_empty() && kept.bytes == 0);
        }
        let picture = covers.one(&agent, "appcover:1", 16).unwrap();
        assert_eq!((picture.dimensions(), picture.get_pixel(8, 8).0), ((16, 16), [200, 40, 40, 255]));
        // Only the last few are kept.
        for number in 2..=GIVEN_MOST + 1 {
            covers.give(&format!("appcover:{number}"), Arc::new(Vec::new()));
        }
        assert!(covers.one(&agent, "appcover:1", 16).is_none());
        let _ = std::fs::remove_dir_all(&folder);
    }

    /// A cover of 200 pixels a side, as the panel's grid draws them: 160,000 bytes.
    fn cover() -> Option<Arc<RgbaImage>> {
        Some(Arc::new(RgbaImage::new(200, 200)))
    }

    /// Paints a page: asks for each of its covers in one go, and has those that were not there arrive.
    /// Gives how many were there.
    fn paint(covers: &Covers, page: &[String], at: Instant) -> usize {
        let there = page.iter().filter(|url| covers.get_at(url, 200, at).is_some()).count();
        loop {
            let next = covers.waiting.lock().unwrap().pop_front();
            let Some((wanted, user)) = next else {
                return there;
            };
            covers.keep(wanted, user, cover());
        }
    }

    #[test]
    fn the_covers_kept_stay_under_their_bound_and_the_page_on_the_screen_keeps_all_of_its_own() {
        let covers = Covers::new(std::env::temp_dir().join(format!("radio-covers-bound-{}", std::process::id())));
        let page = |number: usize| (0..12).map(|cover| format!("page {number} cover {cover}")).collect::<Vec<String>>();
        let start = Instant::now();
        let mut at = start;
        // Sixty pages walked through, one a second: 115 MB of covers if all were kept.
        for number in 0..60 {
            at = start + Duration::from_secs(number as u64);
            assert_eq!(paint(&covers, &page(number), at), 0);
            // Painted again a moment later (the covers have come): every one of the page is there.
            at += Duration::from_millis(250);
            assert_eq!(paint(&covers, &page(number), at), 12, "page {number}");
            let (bytes, count) = covers.held();
            assert!(bytes <= KEPT_BYTES && count >= 12, "{bytes} bytes in {count} after page {number}");
        }
        // The pages just left are still there (going back shows them at once), the first ones are not.
        let (bytes, count) = covers.held();
        assert!(bytes > KEPT_BYTES - 200_000 && count == 52, "{bytes} bytes in {count}");
        assert_eq!(paint(&covers, &page(58), at + Duration::from_secs(1)), 12);
        assert_eq!(paint(&covers, &page(0), at + Duration::from_secs(2)), 0);
        let _ = std::fs::remove_dir_all(&covers.folder);
    }

    #[test]
    fn a_page_larger_than_the_bound_still_has_all_its_covers() {
        let covers = Covers::new(std::env::temp_dir().join(format!("radio-covers-large-{}", std::process::id())));
        let page: Vec<String> = (0..80).map(|cover| format!("cover {cover}")).collect();
        let at = Instant::now();
        paint(&covers, &page, at);
        assert_eq!(paint(&covers, &page, at + Duration::from_secs(1)), 80);
        assert!(covers.held().0 > KEPT_BYTES);
        let _ = std::fs::remove_dir_all(&covers.folder);
    }

    #[test]
    fn at_rest_only_the_pages_as_last_painted_keep_their_covers_the_panels_and_the_phones() {
        let covers = Covers::new(std::env::temp_dir().join(format!("radio-covers-rest-{}", std::process::id())));
        let page = |name: &str| (0..6).map(|cover| format!("{name} {cover}")).collect::<Vec<String>>();
        let start = Instant::now();
        let second = |seconds: u64| start + Duration::from_secs(seconds);
        covers.user(PANEL);
        for (at, name) in ["playlists", "albums", "home"].iter().enumerate() {
            paint(&covers, &page(name), second(at as u64));
        }
        // Covers come in while a page is up: painted again, it is still one page.
        assert_eq!(paint(&covers, &page("home"), second(3)), 6);
        covers.user(PHONE);
        paint(&covers, &page("phone library"), second(10));
        paint(&covers, &page("phone playing"), second(11));
        assert_eq!(covers.held().1, 30);
        let (before, after) = covers.rest();
        // What a cover weighs: its pixels, its name, and its place in the list.
        let names: usize = ["playlists", "albums", "home", "phone library", "phone playing"].iter().map(|name| 6 * (name.len() + 2)).sum();
        assert_eq!((covers.held(), before), ((after, 12), 30 * (160_000 + BESIDE) + names));
        // Each page shown again has its covers at the first painting.
        assert_eq!(paint(&covers, &page("phone playing"), second(60)), 6);
        covers.user(PANEL);
        assert_eq!(paint(&covers, &page("home"), second(70)), 6);
        assert_eq!(paint(&covers, &page("albums"), second(71)), 0);
        let _ = std::fs::remove_dir_all(&covers.folder);
    }
}
