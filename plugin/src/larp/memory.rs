use std::ffi::c_void;
use std::sync::atomic::{AtomicU64, Ordering};

const COMMIT: u32 = 0x3000;
const READ_WRITE: u32 = 0x04;
const EXECUTE_READ_WRITE: u32 = 0x40;

static BASE: AtomicU64 = AtomicU64::new(0);

pub fn set_base(base: u64) {
    BASE.store(base, Ordering::SeqCst);
}

pub fn image(offset: u64) -> u64 {
    BASE.load(Ordering::Relaxed) + offset
}

pub fn game<F: Copy>(offset: u64) -> F {
    function(image(offset))
}

pub fn function<F: Copy>(address: u64) -> F {
    const { assert!(size_of::<F>() == size_of::<u64>()) };
    unsafe { std::mem::transmute_copy(&address) }
}

pub fn read<T: Copy + Default>(at: u64) -> Option<T> {
    let mut value = [T::default()];
    read_into(at, &mut value).then_some(value[0])
}

pub fn peek<T: Copy>(at: u64) -> T {
    unsafe { (at as *const T).read_unaligned() }
}

pub fn read_all<T: Copy + Default>(at: u64, count: usize) -> Option<Vec<T>> {
    let mut values = vec![T::default(); count];
    read_into(at, &mut values).then_some(values)
}

pub fn write<T: Copy>(at: u64, value: T) -> bool {
    write_all(at, &[value])
}

pub fn write_all<T: Copy>(at: u64, values: &[T]) -> bool {
    let size = size_of_val(values);
    let mut done = 0usize;
    unsafe { WriteProcessMemory(GetCurrentProcess(), at as *mut c_void, values.as_ptr().cast(), size, &mut done) != 0 && done == size }
}

pub fn matches(at: u64, code: &[u8]) -> bool {
    read_all::<u8>(at, code.len()).is_some_and(|found| found == code)
}

/// What stands where a function of the game begins.
#[derive(Debug, Clone, PartialEq)]
pub enum Start {
    /// The bytes of the game build this was written for.
    Same,
    /// A jump out of the game to this address: the program that runs the game has put a routine of its
    /// own in the function's place (larp-more-better and Tequila do so with the game's lock). Every caller
    /// of the game's goes through it, so ours may too.
    Replaced(u64),
    /// Other code (these bytes): another build of the game.
    Other(Vec<u8>),
}

/// The bytes read of a function's start: enough for any jump put there.
const START: usize = 16;
/// A jump is followed through this many more (a near jump to a far one is the usual pair).
const HOPS: usize = 3;
/// The size of the game's image when its header cannot be read (1.0.2.1).
const IMAGE_SIZE: u64 = 184_995_840;

pub fn start(at: u64, code: &[u8]) -> Start {
    let Some(found) = read_all::<u8>(at, START.max(code.len())) else {
        return Start::Other(Vec::new());
    };
    if found[..code.len()] == *code {
        return Start::Same;
    }
    let base = image(0);
    match leaves(at, &found, base..base + image_size(), &|at| read_all::<u8>(at, START)) {
        Some(to) => Start::Replaced(to),
        None => Start::Other(found[..code.len()].to_vec()),
    }
}

/// Where the code at `at` jumps to when it begins with a jump that ends outside `game`; `read` gives the
/// code at an address.
fn leaves(at: u64, code: &[u8], game: std::ops::Range<u64>, read: &dyn Fn(u64) -> Option<Vec<u8>>) -> Option<u64> {
    let mut to = jump(at, code)?;
    for _ in 0..HOPS {
        match read(to).and_then(|next| jump(to, &next)) {
            Some(further) => to = further,
            None => break,
        }
    }
    (!game.contains(&to)).then_some(to)
}

/// Where the jump that `code` (standing at `at`) begins with goes: `jmp rel32`, `jmp [rip+0]` with the
/// address after it, or `mov rax, address; jmp rax`.
fn jump(at: u64, code: &[u8]) -> Option<u64> {
    let word = |from: usize| code.get(from..from + 8).map(|bytes| u64::from_le_bytes(bytes.try_into().unwrap_or_default()));
    match code {
        [0xe9, a, b, c, d, ..] => Some(at.wrapping_add(5).wrapping_add(i32::from_le_bytes([*a, *b, *c, *d]) as i64 as u64)),
        [0xff, 0x25, 0, 0, 0, 0, ..] => word(6),
        [0x48, 0xb8, _, _, _, _, _, _, _, _, 0xff, 0xe0, ..] => word(2),
        _ => None,
    }
}

/// How large the game's image is, from its own header.
fn image_size() -> u64 {
    header().and_then(|at| read::<u32>(at + 0x50)).map_or(IMAGE_SIZE, u64::from)
}

/// The stamp of the game's build, from its own header.
pub fn build() -> Option<u32> {
    header().and_then(|at| read::<u32>(at + 8))
}

fn header() -> Option<u64> {
    let base = image(0);
    let header = read::<u16>(base).filter(|mark| *mark == 0x5a4d).and_then(|_| read::<u32>(base + 0x3c)).map(|at| base + u64::from(at));
    header.filter(|at| read::<u32>(*at) == Some(0x4550))
}

/// The program file an address belongs to and how far into it, as `larp.exe+0x1234`.
pub fn place(address: u64) -> String {
    let mut module = std::ptr::null_mut();
    let mut name = [0u16; 520];
    let known = unsafe { GetModuleHandleExW(FROM_ADDRESS | UNCHANGED_REFCOUNT, address as *const u16, &mut module) } != 0 && !module.is_null();
    let length = if known { (unsafe { GetModuleFileNameW(module, name.as_mut_ptr(), name.len() as u32) }) as usize } else { 0 };
    if length == 0 {
        return format!("{address:#x}, in no program file");
    }
    let path = String::from_utf16_lossy(&name[..length.min(name.len())]);
    let file = path.rsplit(['\\', '/']).next().unwrap_or(&path);
    format!("{file}+{:#x}", address.wrapping_sub(module as u64))
}

pub fn allocate(size: usize) -> Option<u64> {
    reserve(size, READ_WRITE)
}

pub fn allocate_code(size: usize) -> Option<u64> {
    reserve(size, EXECUTE_READ_WRITE)
}

fn read_into<T: Copy>(at: u64, out: &mut [T]) -> bool {
    let size = size_of_val(out);
    let mut done = 0usize;
    unsafe { ReadProcessMemory(GetCurrentProcess(), at as *const c_void, out.as_mut_ptr().cast(), size, &mut done) != 0 && done == size }
}

fn reserve(size: usize, protect: u32) -> Option<u64> {
    let memory = unsafe { VirtualAlloc(std::ptr::null_mut(), size, COMMIT, protect) } as u64;
    (memory != 0).then_some(memory)
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn VirtualAlloc(at: *mut c_void, size: usize, kind: u32, protect: u32) -> *mut c_void;
    fn ReadProcessMemory(process: *mut c_void, at: *const c_void, out: *mut c_void, size: usize, done: *mut usize) -> i32;
    fn WriteProcessMemory(process: *mut c_void, at: *mut c_void, data: *const c_void, size: usize, done: *mut usize) -> i32;
    fn GetCurrentProcess() -> *mut c_void;
    fn GetModuleHandleExW(flags: u32, address: *const u16, module: *mut *mut c_void) -> i32;
    fn GetModuleFileNameW(module: *mut c_void, name: *mut u16, size: u32) -> u32;
}

const FROM_ADDRESS: u32 = 0x4;
const UNCHANGED_REFCOUNT: u32 = 0x2;

#[cfg(test)]
mod tests {
    use super::*;

    const GAME: std::ops::Range<u64> = 0x1_4000_0000..0x1_4b00_0000;
    const LOCK: u64 = 0x1_4000_4b40;

    fn nothing(_: u64) -> Option<Vec<u8>> {
        None
    }

    #[test]
    fn a_near_jump_to_a_far_one_outside_the_game_is_a_replaced_function() {
        // What larp-more-better 0.8.1 and Tequila 0.5.2 leave at the game's lock: `jmp rel32` to a relay
        // of theirs below the game, `jmp [rip+0]` there, the rest of the old start filled with int3.
        let relay = GAME.start - 0x1_0000;
        let hook = 0x7ff6_1234_5678u64;
        let mut start = vec![0xe9];
        start.extend(((relay as i64 - (LOCK as i64 + 5)) as i32).to_le_bytes());
        start.extend([0xcc; 11]);
        let mut far = vec![0xff, 0x25, 0, 0, 0, 0];
        far.extend(hook.to_le_bytes());
        far.extend([0xcc; 2]);
        let read = move |at: u64| (at == relay).then(|| far.clone());
        assert_eq!(leaves(LOCK, &start, GAME, &read), Some(hook));
    }

    #[test]
    fn a_jump_that_stays_in_the_game_is_the_games_own_code() {
        // One of the game's own functions begins with a jump (`e9 0b 00 00 00`): another build may too.
        let start = [0xe9, 0x0b, 0, 0, 0, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc];
        assert_eq!(leaves(LOCK, &start, GAME, &nothing), None);
    }

    #[test]
    fn code_that_begins_with_no_jump_is_not_a_replaced_function() {
        let start = [0x41, 0x57, 0x41, 0x56, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xec, 0x30, 0x90, 0x90, 0x90, 0x90];
        assert_eq!(leaves(LOCK, &start, GAME, &nothing), None);
    }

    #[test]
    fn the_far_forms_of_a_jump_are_read_too() {
        let hook = 0x7ff6_0000_1000u64;
        let mut by_memory = vec![0xff, 0x25, 0, 0, 0, 0];
        by_memory.extend(hook.to_le_bytes());
        assert_eq!(leaves(LOCK, &by_memory, GAME, &nothing), Some(hook));
        let mut by_register = vec![0x48, 0xb8];
        by_register.extend(hook.to_le_bytes());
        by_register.extend([0xff, 0xe0]);
        assert_eq!(leaves(LOCK, &by_register, GAME, &nothing), Some(hook));
    }
}
