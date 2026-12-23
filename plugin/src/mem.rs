//! How much memory the plugin holds inside the game, counted by the plugin itself: from outside its share
//! of the game's own gigabytes cannot be told apart.
//!
//! Three things are counted, and none of them is a guess. Every byte the plugin's own code asks the
//! system for goes through `Counting` (a Rust library has its own allocator, so that is all of its heap:
//! bytes now, the most there ever was, and in how many pieces). Every picture handed to the game is noted
//! with its size (`texture`): the pixels the game holds for us, which is all the plugin can see of what
//! becomes video memory. And beside the heap: the plugin's own file as it lies in memory, its threads and
//! the stack they have touched (`outside`). The large holders say what they hold (`hold`), so that one line
//! in the log shows where the heap is.

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::ffi::c_void;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

/// The system's allocator, counted.
pub struct Counting;

#[global_allocator]
static COUNTING: Counting = Counting;

static NOW: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);
static PIECES: AtomicUsize = AtomicUsize::new(0);

thread_local! {
    /// What this thread took less what it gave back: for `measured`.
    static OWN: Cell<isize> = const { Cell::new(0) };
}

fn took(bytes: usize) {
    let now = NOW.fetch_add(bytes, Ordering::Relaxed) + bytes;
    PEAK.fetch_max(now, Ordering::Relaxed);
    OWN.with(|own| own.set(own.get().wrapping_add(bytes as isize)));
}

fn gave(bytes: usize) {
    NOW.fetch_sub(bytes, Ordering::Relaxed);
    OWN.with(|own| own.set(own.get().wrapping_sub(bytes as isize)));
}

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let piece = unsafe { System.alloc(layout) };
        if !piece.is_null() {
            took(layout.size());
            PIECES.fetch_add(1, Ordering::Relaxed);
        }
        piece
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        let piece = unsafe { System.alloc_zeroed(layout) };
        if !piece.is_null() {
            took(layout.size());
            PIECES.fetch_add(1, Ordering::Relaxed);
        }
        piece
    }

    unsafe fn dealloc(&self, piece: *mut u8, layout: Layout) {
        unsafe { System.dealloc(piece, layout) };
        gave(layout.size());
        PIECES.fetch_sub(1, Ordering::Relaxed);
    }

    unsafe fn realloc(&self, piece: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        let moved = unsafe { System.realloc(piece, layout, size) };
        if !moved.is_null() {
            gave(layout.size());
            took(size);
        }
        moved
    }
}

/// The plugin's heap: bytes held now, the most ever held, and in how many pieces now.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Heap {
    pub now: usize,
    pub peak: usize,
    pub pieces: usize,
}

pub fn heap() -> Heap {
    Heap { now: NOW.load(Ordering::Relaxed), peak: PEAK.load(Ordering::Relaxed), pieces: PIECES.load(Ordering::Relaxed) }
}

/// Runs `run` and gives how many bytes this thread took meanwhile, less what it gave back.
pub fn measured<T>(run: impl FnOnce() -> T) -> (T, isize) {
    let before = OWN.with(Cell::get);
    let made = run();
    (made, OWN.with(Cell::get).wrapping_sub(before))
}

/// The cuts can be switched off (`memory_cuts = no` in the settings file) to measure what they save.
static CUTS: AtomicBool = AtomicBool::new(true);

pub fn cuts() -> bool {
    CUTS.load(Ordering::Relaxed)
}

pub fn set_cuts(on: bool) {
    CUTS.store(on, Ordering::Relaxed);
}

/// Takes `memory_cuts = yes|no` out of the settings file's lines nobody else knew.
pub fn take(unknown: Vec<String>) -> Vec<String> {
    let mut left = Vec::new();
    for line in unknown {
        match line.split_once('=').map(|(key, value)| (key.trim(), value.trim().to_ascii_lowercase())) {
            Some(("memory_cuts", value)) => set_cuts(!matches!(value.as_str(), "no" | "off" | "false" | "0")),
            _ => left.push(line),
        }
    }
    left
}

/// Who holds much of the heap.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Holder {
    /// Covers kept ready at the sizes they are drawn in.
    Covers,
    /// What the panel under the radio menu is painted on.
    Panel,
    /// What the phone app's page is painted on.
    Phone,
    /// The two fonts, as read from the PC.
    Fonts,
    /// Letters already drawn.
    Letters,
    /// The library's lists.
    Library,
}

const HOLDERS: usize = 6;
static HELD: [[AtomicUsize; 2]; HOLDERS] = [const { [const { AtomicUsize::new(0) }; 2] }; HOLDERS];

/// `holder` says what it holds now: bytes, and in how many things.
pub fn hold(holder: Holder, bytes: usize, things: usize) {
    HELD[holder as usize][0].store(bytes, Ordering::Relaxed);
    HELD[holder as usize][1].store(things, Ordering::Relaxed);
}

/// `holder` holds this much more (or, below zero, less).
pub fn hold_more(holder: Holder, bytes: isize, things: isize) {
    let add = |held: &AtomicUsize, by: isize| held.store(held.load(Ordering::Relaxed).saturating_add_signed(by), Ordering::Relaxed);
    add(&HELD[holder as usize][0], bytes);
    add(&HELD[holder as usize][1], things);
}

pub fn held(holder: Holder) -> (usize, usize) {
    (HELD[holder as usize][0].load(Ordering::Relaxed), HELD[holder as usize][1].load(Ordering::Relaxed))
}

/// A picture handed over only to take a large one's place while nothing of ours is drawn is this many
/// pixels a side: the game holds 64 bytes for it.
pub const SMALL: u32 = 4;

/// The pictures the game holds for us, by the names they were handed over under, with their sizes.
static TEXTURES: Mutex<Vec<(String, u32, u32)>> = Mutex::new(Vec::new());

/// The game took a picture of `width` x `height` under `name`: a new one, or in the place of the one it had.
pub fn texture(name: &str, width: u32, height: u32) {
    let mut textures = TEXTURES.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    match textures.iter_mut().find(|(known, _, _)| known == name) {
        Some(known) => (known.1, known.2) = (width, height),
        None => textures.push((name.to_string(), width, height)),
    }
    let now = textures.iter().map(|(_, width, height)| *width as usize * *height as usize * 4).sum();
    TEXTURES_MOST.fetch_max(now, Ordering::Relaxed);
}

/// The most bytes of pixels the game ever held for us at one time.
static TEXTURES_MOST: AtomicUsize = AtomicUsize::new(0);

pub fn textures_most() -> usize {
    TEXTURES_MOST.load(Ordering::Relaxed)
}

/// The pixels handed to the game, in bytes (four a pixel, as they are handed over), and in how many pictures.
pub fn textures() -> (usize, usize) {
    let textures = TEXTURES.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    (textures.iter().map(|(_, width, height)| *width as usize * *height as usize * 4).sum(), textures.len())
}

/// The pictures handed over under `name`, or under `name_2`, `name_3` (several of the game's pictures
/// can stand behind one name of ours), that are larger than a small one.
pub fn textures_of(name: &str) -> Vec<String> {
    let numbered = |rest: &str| rest.strip_prefix('_').is_some_and(|number| !number.is_empty() && number.bytes().all(|digit| digit.is_ascii_digit()));
    let textures = TEXTURES.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    textures.iter().filter(|(known, width, height)| (*width > SMALL || *height > SMALL) && known.strip_prefix(name).is_some_and(|rest| rest.is_empty() || numbered(rest))).map(|(known, _, _)| known.clone()).collect()
}

fn megabytes(bytes: usize) -> String {
    format!("{:.2} MB", bytes as f64 / 1_048_576.0)
}

/// Small amounts are said in bytes: "no video memory" may only be written where this says so.
fn exactly(bytes: usize) -> String {
    if bytes < 10_000 { format!("{bytes} bytes") } else { megabytes(bytes) }
}

/// The figures in one line.
pub fn line() -> String {
    let heap = heap();
    let (textures, pictures) = textures();
    let (covers, kept) = held(Holder::Covers);
    let (panel, phone, fonts) = (held(Holder::Panel).0, held(Holder::Phone).0, held(Holder::Fonts).0);
    let (letters, drawn) = held(Holder::Letters);
    let (library, rows) = held(Holder::Library);
    let named = covers + panel + phone + fonts + letters + library;
    format!(
        "heap {} (peak {}) in {} pieces | textures {} in {pictures} (most {}) | covers {} in {kept} | canvases {} panel, {} phone | fonts {} | letters {} in {drawn} | library {} in {rows} rows | the rest {}",
        megabytes(heap.now),
        megabytes(heap.peak),
        heap.pieces,
        exactly(textures),
        exactly(textures_most()),
        megabytes(covers),
        megabytes(panel),
        megabytes(phone),
        megabytes(fonts),
        megabytes(letters),
        megabytes(library),
        megabytes(heap.now.saturating_sub(named))
    )
}

/// What the log was last told, and when.
struct Said {
    at: Instant,
    figures: [usize; 3],
}

static SAID: Mutex<Option<Said>> = Mutex::new(None);
const LOOK_EVERY: Duration = Duration::from_secs(60);
/// A figure that moved by less than this since the last line is not worth another.
const WORTH_SAYING: usize = 512 * 1024;

fn figures() -> [usize; 3] {
    [heap().now, textures().0, held(Holder::Covers).0]
}

/// Writes the figures to the log, with `when` they are of.
pub fn log(when: &str) {
    *SAID.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(Said { at: Instant::now(), figures: figures() });
    crate::vicehook::log(&format!("memory ({when}): {}", line()));
}

/// When the plugin had started, and whether the line of ten seconds later was written.
static STARTED: Mutex<Option<(Instant, bool)>> = Mutex::new(None);
const STARTED_SETTLES: Duration = Duration::from_secs(10);

/// The plugin has started: the figures are written now, and once more when the lists have come.
pub fn started() {
    *STARTED.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some((Instant::now(), false));
    log(if cuts() { "loaded" } else { "loaded, memory_cuts = no" });
    log_outside("loaded");
}

/// Each frame: once a minute the figures are written again, if one of them has moved since the last line.
pub fn tick() {
    let settled = {
        let mut started = STARTED.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        started.as_mut().is_some_and(|(at, said)| !*said && at.elapsed() >= STARTED_SETTLES && !std::mem::replace(said, true))
    };
    if settled {
        log("10 s after loading");
    }
    let mut said = SAID.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let Some(last) = said.as_mut().filter(|last| last.at.elapsed() >= LOOK_EVERY) else {
        return;
    };
    last.at = Instant::now();
    let now = figures();
    if now.iter().zip(&last.figures).any(|(now, then)| now.abs_diff(*then) > WORTH_SAYING) {
        drop(said);
        log("a minute on");
    }
}

/// What the plugin takes beside its heap.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Outside {
    /// The plugin's file as it lies in the game's memory once loaded, and as it lies on the disk.
    pub image: usize,
    pub file: u64,
    /// Threads started by the plugin's own code, and the stack they have touched so far.
    pub threads: usize,
    pub stacks: usize,
}

impl Outside {
    pub fn written(&self) -> String {
        format!("the plugin's file is {} on the disk and {} in memory once loaded; {} threads of its own, with {} of stack touched", megabytes(self.file as usize), megabytes(self.image), self.threads, megabytes(self.stacks))
    }
}

const FROM_ADDRESS: u32 = 4;
const UNCHANGED_REFCOUNT: u32 = 2;
const SNAP_THREADS: u32 = 4;
const THREAD_QUERY: u32 = 0x40;
const START_ADDRESS: u32 = 9;
const BASIC: u32 = 0;
const INVALID: isize = -1;

#[repr(C)]
#[derive(Default)]
struct ThreadEntry {
    size: u32,
    usage: u32,
    thread: u32,
    process: u32,
    priority: i32,
    delta: i32,
    flags: u32,
}

#[repr(C)]
#[derive(Default)]
struct ThreadBasics {
    exit: isize,
    teb: usize,
    process: usize,
    thread: usize,
    affinity: usize,
    priority: i32,
    base_priority: i32,
}

/// The plugin's own file in memory: where it starts and how large it is.
fn image() -> Option<(usize, usize)> {
    let mut module = std::ptr::null_mut();
    if unsafe { GetModuleHandleExW(FROM_ADDRESS | UNCHANGED_REFCOUNT, image as *const u16, &mut module) } == 0 || module.is_null() {
        return None;
    }
    let base = module as usize;
    // The file's own header says how large it is once loaded.
    let header = unsafe { ((base + 0x3C) as *const i32).read_unaligned() } as usize;
    let size = unsafe { ((base + header + 0x50) as *const u32).read_unaligned() } as usize;
    Some((base, size))
}

/// Looks at the plugin's file and threads. Takes a few milliseconds: not for the game's own thread.
pub fn outside() -> Outside {
    let Some((base, size)) = image() else {
        return Outside::default();
    };
    let mut name = [0u16; 1024];
    let length = unsafe { GetModuleFileNameW(base as *mut c_void, name.as_mut_ptr(), name.len() as u32) } as usize;
    let file = std::fs::metadata(String::from_utf16_lossy(&name[..length.min(name.len())])).map_or(0, |file| file.len());
    let mut found = Outside { image: size, file, ..Outside::default() };
    let (process, me) = (unsafe { GetCurrentProcessId() }, unsafe { GetCurrentProcess() });
    let snapshot = unsafe { CreateToolhelp32Snapshot(SNAP_THREADS, 0) };
    if snapshot as isize == INVALID || snapshot.is_null() {
        return found;
    }
    let mut entry = ThreadEntry { size: size_of::<ThreadEntry>() as u32, ..ThreadEntry::default() };
    let mut more = unsafe { Thread32First(snapshot, &mut entry) } != 0;
    while more {
        if entry.process == process {
            let thread = unsafe { OpenThread(THREAD_QUERY, 0, entry.thread) };
            if !thread.is_null() {
                let mut start = 0usize;
                let asked = unsafe { NtQueryInformationThread(thread, START_ADDRESS, (&raw mut start).cast(), size_of::<usize>() as u32, std::ptr::null_mut()) };
                // A thread of ours began in the plugin's own code.
                if asked >= 0 && start >= base && start < base + size {
                    found.threads += 1;
                    let mut basics = ThreadBasics::default();
                    let mut stack = [0usize; 3];
                    let mut read = 0usize;
                    // The thread's own block says how far down its stack has been touched. Read the careful
                    // way: a thread that ends meanwhile gives nothing instead of a fault.
                    if unsafe { NtQueryInformationThread(thread, BASIC, (&raw mut basics).cast(), size_of::<ThreadBasics>() as u32, std::ptr::null_mut()) } >= 0
                        && basics.teb != 0
                        && unsafe { ReadProcessMemory(me, basics.teb as *const c_void, stack.as_mut_ptr().cast(), size_of_val(&stack), &mut read) } != 0
                        && read == size_of_val(&stack)
                    {
                        found.stacks += stack[1].saturating_sub(stack[2]);
                    }
                }
                unsafe { CloseHandle(thread) };
            }
        }
        more = unsafe { Thread32Next(snapshot, &mut entry) } != 0;
    }
    unsafe { CloseHandle(snapshot) };
    found
}

/// Writes what the plugin takes beside its heap to the log, a moment from now and from a thread of its
/// own (which is not counted).
pub fn log_outside(when: &'static str) {
    crate::plugin::work(move || {
        for _ in 0..40 {
            if crate::plugin::SHUTDOWN.load(Ordering::SeqCst) {
                return;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        let mut found = outside();
        found.threads = found.threads.saturating_sub(1);
        crate::vicehook::log(&format!("memory ({when}): beside the heap: {}", found.written()));
    });
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetModuleHandleExW(flags: u32, address: *const u16, module: *mut *mut c_void) -> i32;
    fn GetModuleFileNameW(module: *mut c_void, name: *mut u16, size: u32) -> u32;
    fn GetCurrentProcessId() -> u32;
    fn GetCurrentProcess() -> *mut c_void;
    fn CreateToolhelp32Snapshot(flags: u32, process: u32) -> *mut c_void;
    fn Thread32First(snapshot: *mut c_void, entry: *mut ThreadEntry) -> i32;
    fn Thread32Next(snapshot: *mut c_void, entry: *mut ThreadEntry) -> i32;
    fn OpenThread(access: u32, inherit: i32, thread: u32) -> *mut c_void;
    fn CloseHandle(handle: *mut c_void) -> i32;
    fn ReadProcessMemory(process: *mut c_void, from: *const c_void, into: *mut c_void, size: usize, read: *mut usize) -> i32;
}

#[link(name = "ntdll")]
unsafe extern "system" {
    fn NtQueryInformationThread(thread: *mut c_void, class: u32, into: *mut c_void, size: u32, returned: *mut u32) -> i32;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_taken_is_counted_and_what_is_given_back_is_taken_off() {
        // Other tests run beside this one: what this thread itself took is what can be told exactly.
        let (kept, taken) = measured(|| vec![7u8; 3_000_000]);
        assert!((3_000_000..3_000_100).contains(&taken), "{taken}");
        assert!(heap().now >= 3_000_000 && heap().peak >= heap().now.min(3_000_000) && heap().pieces > 0);
        let ((), given) = measured(move || drop(kept));
        assert_eq!(given, -taken);
        // Grown in its place, it counts as what it is now.
        let ((), grown) = measured(|| {
            let mut list = Vec::<u8>::with_capacity(1000);
            list.reserve_exact(1_000_000);
            std::hint::black_box(&list);
        });
        assert_eq!(grown, 0);
        // What is taken and given back within a measure leaves nothing, and the peak remembers it.
        let peak_before = heap().peak;
        let ((), nothing) = measured(|| drop(std::hint::black_box(vec![1u8; 64_000_000])));
        assert_eq!(nothing, 0);
        assert!(heap().peak >= peak_before && heap().peak >= 64_000_000);
    }

    #[test]
    fn the_pictures_handed_over_are_summed_and_one_given_again_counts_once() {
        texture("test_mem_page", 1560, 756);
        texture("test_mem_page_2", 1560, 756);
        texture("test_mem_pieces", 256, 128);
        texture("test_mem_page_icon", 192, 192);
        let of = |name: &str| TEXTURES.lock().unwrap().iter().filter(|(known, _, _)| known.starts_with(name)).map(|(_, width, height)| *width as usize * *height as usize * 4).sum::<usize>();
        assert_eq!(of("test_mem_"), 2 * 1560 * 756 * 4 + 256 * 128 * 4 + 192 * 192 * 4);
        // Those behind one name of ours: the name itself and its numbered turns, not a longer name.
        assert_eq!(textures_of("test_mem_page"), ["test_mem_page", "test_mem_page_2"]);
        // Given again small, the large one is gone from the sum and from those still to make small.
        texture("test_mem_page", SMALL, SMALL);
        texture("test_mem_page_2", SMALL, SMALL);
        assert_eq!(of("test_mem_page"), 2 * 64 + 192 * 192 * 4);
        assert!(textures_of("test_mem_page").is_empty());
        assert!(textures().0 >= of("test_mem_") && textures().1 >= 4);
        // The most there ever was at one time is remembered.
        assert!(textures_most() >= 2 * 1560 * 756 * 4 + 256 * 128 * 4 + 192 * 192 * 4);
    }

    #[test]
    fn the_settings_line_for_the_cuts_is_taken_and_the_others_are_left() {
        // Only read here, never switched: other tests rely on the cuts being on.
        let left = take(vec!["something = else".to_string(), "memory_cuts = yes".to_string()]);
        assert_eq!(left, ["something = else"]);
        assert!(cuts());
    }

    #[test]
    fn the_line_names_every_holder_and_small_amounts_are_said_in_bytes() {
        assert_eq!((exactly(320), exactly(4_717_440)), ("320 bytes".to_string(), "4.50 MB".to_string()));
        let line = line();
        for word in ["heap", "peak", "textures", "covers", "canvases", "fonts", "letters", "library", "the rest"] {
            assert!(line.contains(word), "{line}");
        }
    }

    #[test]
    fn the_file_and_the_threads_of_this_very_program_are_found() {
        let stop = std::sync::Arc::new(AtomicBool::new(false));
        let threads: Vec<_> = (0..3)
            .map(|_| {
                let stop = stop.clone();
                std::thread::spawn(move || {
                    while !stop.load(Ordering::SeqCst) {
                        std::thread::sleep(Duration::from_millis(5));
                    }
                })
            })
            .collect();
        std::thread::sleep(Duration::from_millis(50));
        let found = outside();
        stop.store(true, Ordering::SeqCst);
        threads.into_iter().for_each(|thread| drop(thread.join()));
        assert!(found.image > 100_000 && found.file > 100_000, "{found:?}");
        assert!(found.threads >= 3 && found.stacks >= 3 * 4096, "{found:?}");
    }
}
