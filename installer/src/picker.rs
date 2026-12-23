//! The folder picker of Windows.
//!
//! It is reached through a COM object. The few calls needed are made by their place in the
//! object's table of functions, as the Windows headers lay it out.

use crate::win::{from_wide, wide};
use std::{ffi::c_void, path::PathBuf, ptr::null_mut};
use windows_sys::{
    core::GUID,
    Win32::{
        Foundation::HWND,
        System::Com::{CoCreateInstance, CoTaskMemFree},
    },
};

const CLSID_FILE_OPEN_DIALOG: GUID = GUID { data1: 0xDC1C_5A9C, data2: 0xE88A, data3: 0x4DDE, data4: [0xA5, 0xA1, 0x60, 0xF8, 0x2A, 0x20, 0xAE, 0xF7] };
const IID_FILE_OPEN_DIALOG: GUID = GUID { data1: 0xD57C_7288, data2: 0xD4AD, data3: 0x4768, data4: [0xBE, 0x02, 0x9D, 0x96, 0x95, 0x32, 0xD9, 0x60] };
const CLSCTX_INPROC_SERVER: u32 = 1;
/// Pick folders, only ones that are real folders on a disk, and only ones that exist.
const OPTIONS: u32 = 0x20 | 0x40 | 0x800;
/// Ask a picked item for its full path.
const FILE_SYSTEM_PATH: u32 = 0x8005_8000;

// Places in the tables of functions. IUnknown: 2 is Release. IFileDialog: 3 Show, 9 SetOptions,
// 10 GetOptions, 17 SetTitle, 20 GetResult. IShellItem: 5 GetDisplayName.
type Release = unsafe extern "system" fn(*mut c_void) -> u32;
type Show = unsafe extern "system" fn(*mut c_void, HWND) -> i32;
type SetOptions = unsafe extern "system" fn(*mut c_void, u32) -> i32;
type GetOptions = unsafe extern "system" fn(*mut c_void, *mut u32) -> i32;
type SetTitle = unsafe extern "system" fn(*mut c_void, *const u16) -> i32;
type GetResult = unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> i32;
type GetDisplayName = unsafe extern "system" fn(*mut c_void, u32, *mut *mut u16) -> i32;

/// The function at a place in an object's table.
unsafe fn slot(object: *mut c_void, place: usize) -> *const c_void {
    let table = *(object as *const *const *const c_void);
    *table.add(place)
}

unsafe fn release(object: *mut c_void) {
    let release: Release = std::mem::transmute(slot(object, 2));
    release(object);
}

/// Shows the picker over the window. Gives the folder, or nothing when the person backs out.
pub fn folder(owner: HWND, title: &str) -> Option<PathBuf> {
    let title = wide(title);
    // SAFETY: the object comes from CoCreateInstance for exactly the interface whose table is
    // used here, every result is checked before the next call, and each object is released once.
    unsafe {
        let mut dialog: *mut c_void = null_mut();
        if CoCreateInstance(&CLSID_FILE_OPEN_DIALOG, null_mut(), CLSCTX_INPROC_SERVER, &IID_FILE_OPEN_DIALOG, &mut dialog) < 0 || dialog.is_null() {
            return None;
        }
        let picked = ask(dialog, owner, &title);
        release(dialog);
        picked
    }
}

unsafe fn ask(dialog: *mut c_void, owner: HWND, title: &[u16]) -> Option<PathBuf> {
    let get_options: GetOptions = std::mem::transmute(slot(dialog, 10));
    let set_options: SetOptions = std::mem::transmute(slot(dialog, 9));
    let set_title: SetTitle = std::mem::transmute(slot(dialog, 17));
    let show: Show = std::mem::transmute(slot(dialog, 3));
    let get_result: GetResult = std::mem::transmute(slot(dialog, 20));
    let mut options = 0u32;
    get_options(dialog, &mut options);
    if set_options(dialog, options | OPTIONS) < 0 {
        return None;
    }
    set_title(dialog, title.as_ptr());
    if show(dialog, owner) < 0 {
        return None;
    }
    let mut item: *mut c_void = null_mut();
    if get_result(dialog, &mut item) < 0 || item.is_null() {
        return None;
    }
    let get_name: GetDisplayName = std::mem::transmute(slot(item, 5));
    let mut name: *mut u16 = null_mut();
    let named = get_name(item, FILE_SYSTEM_PATH, &mut name) >= 0 && !name.is_null();
    let path = named.then(|| {
        let length = (0..32_768).take_while(|&at| *name.add(at) != 0).count();
        let path = PathBuf::from(from_wide(std::slice::from_raw_parts(name, length)));
        CoTaskMemFree(name.cast());
        path
    });
    release(item);
    path
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{thread, time::Duration};
    use windows_sys::Win32::{
        System::Com::CoInitializeEx,
        UI::WindowsAndMessaging::{FindWindowExW, GetWindowThreadProcessId, IsWindow, PostMessageW},
    };

    /// The picker's window of this very program, if it is open. Given as a number, so that
    /// another thread may hold it.
    fn open_picker() -> Option<isize> {
        let class = wide("#32770");
        let mut found: HWND = null_mut();
        loop {
            // SAFETY: the class name ends in a zero, and the handles come from Windows.
            found = unsafe { FindWindowExW(null_mut(), found, class.as_ptr(), std::ptr::null()) };
            if found.is_null() {
                return None;
            }
            let mut owner = 0u32;
            // SAFETY: the window handle was just given by Windows.
            unsafe { GetWindowThreadProcessId(found, &mut owner) };
            if owner == std::process::id() {
                return Some(found as isize);
            }
        }
    }

    /// Waits for the picker and presses its main button. Closes it if that did not end it.
    fn press_ok() -> bool {
        for _ in 0..100 {
            thread::sleep(Duration::from_millis(100));
            let Some(picker) = open_picker() else { continue };
            thread::sleep(Duration::from_millis(900));
            // SAFETY: posting to a window that is gone by then does nothing.
            unsafe {
                PostMessageW(picker as HWND, 0x0111, 1, 0);
                thread::sleep(Duration::from_millis(2500));
                if IsWindow(picker as HWND) != 0 {
                    PostMessageW(picker as HWND, 0x0010, 0, 0);
                }
            }
            return true;
        }
        false
    }

    /// Only when SETUP_TEST_PICKER is set, because the real picker shows on the screen for a
    /// moment. A helper presses its button, and the folder it was on must come back.
    #[test]
    fn the_real_picker_opens_and_gives_a_folder() {
        if std::env::var_os("SETUP_TEST_PICKER").is_none() {
            return;
        }
        // SAFETY: the call prepares this thread for the picker's object.
        unsafe { CoInitializeEx(std::ptr::null(), 2) };
        let helper = thread::spawn(press_ok);
        let picked = folder(null_mut(), "A test: this closes by itself");
        assert_eq!(helper.join().ok(), Some(true), "the picker never showed");
        let picked = picked.expect("the picker gave no folder");
        assert!(picked.is_dir(), "{}", picked.display());
    }
}
