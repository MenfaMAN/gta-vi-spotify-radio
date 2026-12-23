//! What makes the plugin a VISE plugin by VISE's own rule: an exported `vise_plugin_init`.
//!
//! The plugin starts itself when it is loaded (`DllMain`) and reaches the game through VISE's `ViceHook.dll`
//! and `vise_core.dll` by itself, so VISE has nothing to call. Without this export VISE lists it as a "plain
//! ASI" and mod sites that check packages for VISE refuse the file. The entry only says who we are.
//!
//! A plugin that VISE started may be unloaded by VISE when its session ends, while our workers still run:
//! the module is pinned first, so that it stays for the life of the process, as a plain ASI does.

use std::ffi::c_void;

const OK: i32 = 0;
const INVALID_ARGUMENT: i32 = 1;
/// VISE's ABI as this entry speaks it: major 1, and no minor, since nothing of the host's table is used.
const ABI_MAJOR: u16 = 1;
const ABI_MINOR: u16 = 0;

const NAME: &str = "Spotify for GTA VI";
const VERSION: &str = env!("CARGO_PKG_VERSION");
const AUTHOR: &str = "mat.nikola";

/// `vise_str_view_t`: borrowed text, not ended by a zero.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct View {
    data: *const u8,
    len: usize,
}

/// `vise_plugin_info_v1`.
#[repr(C)]
pub struct Info {
    size: u32,
    abi_major: u16,
    abi_minor: u16,
    name: View,
    version: View,
    author: View,
}

fn view(text: &'static str) -> View {
    View { data: text.as_ptr(), len: text.len() }
}

/// Fills in what VISE asks of a plugin. Apart from the game, for the tests.
fn fill(info: &mut Info) {
    info.size = std::mem::size_of::<Info>() as u32;
    info.abi_major = ABI_MAJOR;
    info.abi_minor = ABI_MINOR;
    info.name = view(NAME);
    info.version = view(VERSION);
    info.author = view(AUTHOR);
}

/// Called by VISE once, after the plugin's file is loaded.
///
/// # Safety
/// `info` is VISE's own record, or null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vise_plugin_init(_host: *const c_void, info: *mut Info) -> i32 {
    let Some(info) = (unsafe { info.as_mut() }) else { return INVALID_ARGUMENT };
    pin();
    fill(info);
    OK
}

/// Keeps this file loaded until the process ends, whoever asks for it to be freed.
fn pin() {
    #[cfg(windows)]
    unsafe {
        const FROM_ADDRESS: u32 = 0x4;
        const PIN: u32 = 0x1;
        let mut module: *mut c_void = std::ptr::null_mut();
        GetModuleHandleExW(FROM_ADDRESS | PIN, pin as *const u16, &mut module);
    }
}

#[cfg(windows)]
#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetModuleHandleExW(flags: u32, name: *const u16, module: *mut *mut c_void) -> i32;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_record_is_laid_out_as_vise_has_it() {
        // uint32 size, two uint16, then three views of a pointer and a length each.
        assert_eq!(std::mem::size_of::<View>(), 16);
        assert_eq!(std::mem::size_of::<Info>(), 56);
        assert_eq!(std::mem::offset_of!(Info, name), 8);
    }

    #[test]
    fn init_says_who_we_are_and_refuses_no_record() {
        let empty = View { data: std::ptr::null(), len: 0 };
        let mut info = Info { size: 0, abi_major: 0, abi_minor: 0, name: empty, version: empty, author: empty };
        assert_eq!(unsafe { vise_plugin_init(std::ptr::null(), &mut info) }, OK);
        assert_eq!(info.size, 56);
        assert_eq!((info.abi_major, info.abi_minor), (1, 0));
        let name = unsafe { std::slice::from_raw_parts(info.name.data, info.name.len) };
        assert_eq!(name, NAME.as_bytes());
        assert_eq!(info.version.len, VERSION.len());
        assert_eq!(unsafe { vise_plugin_init(std::ptr::null(), std::ptr::null_mut()) }, INVALID_ARGUMENT);
    }
}
