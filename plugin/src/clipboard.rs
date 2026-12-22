//! The text the listener copied, read when they ask for it (a key or an id copied from a web page), and the
//! clipboard emptied again after a key was taken from it.

use std::ffi::c_void;

const UNICODE_TEXT: u32 = 13;
/// More than any key or id: what is longer is not for us.
const LETTERS_MOST: usize = 4096;

/// The clipboard's text, or None when it holds none (or another program has it open).
pub fn text() -> Option<String> {
    unsafe {
        if OpenClipboard(std::ptr::null_mut()) == 0 {
            return None;
        }
        let handle = GetClipboardData(UNICODE_TEXT);
        let text = if handle.is_null() {
            None
        } else {
            let words = GlobalLock(handle).cast::<u16>();
            let text = if words.is_null() {
                None
            } else {
                let length = (0..LETTERS_MOST).take_while(|at| *words.add(*at) != 0).count();
                Some(String::from_utf16_lossy(std::slice::from_raw_parts(words, length)))
            };
            GlobalUnlock(handle);
            text
        };
        CloseClipboard();
        text
    }
}

/// Empties the clipboard: a key that was copied does not stay there for the next paste.
pub fn clear() {
    unsafe {
        if OpenClipboard(std::ptr::null_mut()) != 0 {
            EmptyClipboard();
            CloseClipboard();
        }
    }
}

#[link(name = "user32")]
unsafe extern "system" {
    fn OpenClipboard(owner: *mut c_void) -> i32;
    fn CloseClipboard() -> i32;
    fn EmptyClipboard() -> i32;
    fn GetClipboardData(format: u32) -> *mut c_void;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GlobalLock(handle: *mut c_void) -> *mut c_void;
    fn GlobalUnlock(handle: *mut c_void) -> i32;
}
