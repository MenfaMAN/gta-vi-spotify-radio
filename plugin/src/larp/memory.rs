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
}
