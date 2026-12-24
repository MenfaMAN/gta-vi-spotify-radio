//! The volume Windows keeps for a program. Windows remembers how loud a program was set, by its file and
//! the output it plays on, and gives that to the next sound the program makes, in whichever process. The
//! YouTube Music window and the listener's own browser are the same file: with the window turned down for
//! the radio, a video opened in the browser meanwhile would come up as quiet as that. (Seen so: a second
//! Edge came up at 0.0001 and stayed there.) So what Windows keeps is put back to what it was right after
//! the window was turned down. The window itself stays down: a sound session goes by its own volume once
//! it is there.
//!
//! Where Windows keeps it is in the user's own part of the registry; only a volume that is as low as ours,
//! which nobody sets by hand, and only of the browsers the window is opened with is touched.

use windows::Win32::System::Registry::{HKEY, HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_READ, KEY_SET_VALUE, REG_BINARY, REG_SAM_FLAGS, REG_VALUE_TYPE, RegCloseKey, RegEnumKeyExW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW};
use windows::core::{HSTRING, PWSTR, w};

use crate::tap::DOWN;

const STORE: &str = r"Software\Microsoft\Internet Explorer\LowRegistry\Audio\PolicyConfig\PropertyStore";
/// Under each program and output: the volumes; and the name of the one the mixer shows.
const VOLUMES: &str = "{219ED5A0-9CBF-4F3A-B927-37C9E5C5F14F}";
const MASTER: windows::core::PCWSTR = w!("3");
/// A kept number begins with what kind it is (a `VT_R4`), and has its value at byte 8.
const KIND: u8 = 4;
const AT: usize = 8;

struct Key(HKEY);

impl Key {
    fn open(under: HKEY, name: &str, how: REG_SAM_FLAGS) -> Option<Key> {
        let mut key = HKEY::default();
        unsafe { RegOpenKeyExW(under, &HSTRING::from(name), None, how, &raw mut key).is_ok().then_some(Key(key)) }
    }

    fn names(&self) -> Vec<String> {
        let mut names = Vec::new();
        let mut name = [0u16; 260];
        for at in 0.. {
            let mut length = name.len() as u32;
            if unsafe { RegEnumKeyExW(self.0, at, Some(PWSTR(name.as_mut_ptr())), &raw mut length, None, None, None, None).is_err() } {
                break;
            }
            names.push(String::from_utf16_lossy(&name[..length as usize]));
        }
        names
    }

    fn value(&self, name: windows::core::PCWSTR) -> Option<(REG_VALUE_TYPE, Vec<u8>)> {
        let mut bytes = vec![0u8; 2048];
        let (mut kind, mut length) = (REG_BINARY, bytes.len() as u32);
        unsafe { RegQueryValueExW(self.0, name, None, Some(&raw mut kind), Some(bytes.as_mut_ptr()), Some(&raw mut length)).is_ok() }.then(|| {
            bytes.truncate(length as usize);
            (kind, bytes)
        })
    }
}

impl Drop for Key {
    fn drop(&mut self) {
        unsafe {
            let _ = RegCloseKey(self.0);
        }
    }
}

/// Whether what Windows keeps under the name `kept` is of one of `programs` (file names, in small
/// letters). Such a name is the output, then the program's file, then `%b` and a session's id.
fn is_of(kept: &str, programs: &[&str]) -> bool {
    let kept = kept.to_ascii_lowercase();
    kept.rsplit_once("%b").and_then(|(file, _)| file.rsplit_once('\\')).is_some_and(|(_, file)| programs.contains(&file))
}

/// The kept number `value` with `volume` in it, when it is one we turned down.
fn mended(value: &[u8], volume: f32) -> Option<Vec<u8>> {
    let now = f32::from_le_bytes(value.get(AT..AT + 4)?.try_into().ok()?);
    (value[0] == KIND && now > 0.0 && now <= DOWN).then(|| {
        let mut value = value.to_vec();
        value[AT..AT + 4].copy_from_slice(&volume.clamp(0.0, 1.0).to_le_bytes());
        value
    })
}

/// Puts what Windows keeps for `programs` back to `volume`, on every output, where it is as low as we turn
/// a program down. Gives how many were.
pub fn mend(programs: &[&str], volume: f32) -> usize {
    let Some(store) = Key::open(HKEY_CURRENT_USER, STORE, KEY_READ) else {
        return 0;
    };
    let mut count = 0;
    for name in store.names() {
        let Some(kept) = Key::open(store.0, &name, KEY_READ) else {
            continue;
        };
        let of = kept.value(windows::core::PCWSTR::null()).map(|(_, bytes)| String::from_utf16_lossy(&bytes.chunks_exact(2).map(|pair| u16::from_le_bytes([pair[0], pair[1]])).collect::<Vec<_>>())).unwrap_or_default();
        if !is_of(&of, programs) {
            continue;
        }
        let Some(volumes) = Key::open(kept.0, VOLUMES, KEY_QUERY_VALUE | KEY_SET_VALUE) else {
            continue;
        };
        if let Some((kind, value)) = volumes.value(MASTER)
            && let Some(value) = mended(&value, volume)
            && unsafe { RegSetValueExW(volumes.0, MASTER, None, kind, Some(&value)).is_ok() }
        {
            count += 1;
        }
    }
    count
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_volume_as_low_as_ours_of_the_named_browsers_is_put_back() {
        let edge = r"{2}.\\?\hdaudio#func_01&ven_10ec#{6994ad04}\topo/00010001|\Device\HarddiskVolume2\Program Files (x86)\Microsoft\Edge\Application\msedge.exe%b{00000000-0000-0000-0000-000000000000}";
        assert!(is_of(edge, &["msedge.exe", "chrome.exe"]) && !is_of(edge, &["chrome.exe"]) && !is_of(edge, &["edge.exe"]));
        for other in ["", r"{2}.x|\Device\HarddiskVolume2\Games\notmsedge.exe%b{0}", r"{2}.x|\Device\HarddiskVolume2\msedge.exe\other.exe%b{0}"] {
            assert!(!is_of(other, &["msedge.exe"]), "{other}");
        }
        let kept = |volume: f32| {
            let mut value = vec![0u8; 24];
            value[0] = KIND;
            value[AT..AT + 4].copy_from_slice(&volume.to_le_bytes());
            value
        };
        assert_eq!(mended(&kept(crate::tap::QUIET), 0.4), Some(kept(0.4)));
        // Set by the listener, silent by their hand, or nothing we know: left alone.
        for value in [kept(0.4), kept(1.0), kept(0.0), vec![4, 0, 0], vec![0; 24]] {
            assert_eq!(mended(&value, 1.0), None);
        }
    }
}
