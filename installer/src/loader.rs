//! The VISE loader: which bundle is wanted, where it comes from, and the download itself.
//!
//! This is the only place where the program uses the network, and it asks for one fixed address.

use crate::{hash, win::wide};
use std::{ffi::c_void, ptr::null, ptr::null_mut};
use windows_sys::Win32::{
    Foundation::GetLastError,
    Networking::WinHttp::{
        WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest, WinHttpQueryDataAvailable, WinHttpQueryHeaders, WinHttpReadData,
        WinHttpReceiveResponse, WinHttpSendRequest, WinHttpSetTimeouts, WINHTTP_FLAG_SECURE, WINHTTP_QUERY_CONTENT_LENGTH, WINHTTP_QUERY_FLAG_NUMBER,
        WINHTTP_QUERY_STATUS_CODE,
    },
};

/// The bundle the mod was tried with.
pub const VERSION: &str = "0.9.5";
/// The name of the bundle, which is also the folder inside its zip.
pub const BUNDLE: &str = "VISE-Runner-Bundle-0.9.5-windows-x64";
pub const HOST: &str = "github.com";
pub const PATH: &str = "/letilav0/VISE/releases/download/v0.9.5/VISE-Runner-Bundle-0.9.5-windows-x64.zip";
/// Of the release's own SHA256SUMS.txt. Anything else is not unpacked.
pub const SHA256: &str = "d4295e512904354bd1932d01a71ea2cd91a9fd6718635e68794f2c75e584622e";
/// About how big the download is, for the line that says what is fetched.
pub const SIZE_MB: u32 = 16;

/// The files of the bundle that go into the game folder, and where. The same list as
/// tools/install.py: the loader, its hook, the two profiles of the game build, the licences.
pub const FILES: [(&str, &str); 7] = [
    ("xinput1_4.dll", "xinput1_4.dll"),
    ("vise_core.dll", "vise_core.dll"),
    ("ViceHook.dll", "ViceHook.dll"),
    ("profiles/1.0.2.1.json", "profiles/1.0.2.1.json"),
    ("profiles/natives.1.0.2.1.json", "profiles/natives.1.0.2.1.json"),
    ("licenses/VISE.txt", "licenses/VISE-VISE.txt"),
    ("licenses/vicehook.txt", "licenses/VISE-vicehook.txt"),
];

/// The SHA-256 of vise_core.dll in each bundle this program knows by name.
pub const KNOWN_CORES: [(&str, &str); 1] = [("e6be3dd322d589592863e6fe5fc70bd42a1553fd83cb18dc6ecc103776349cf3", "0.9.5")];

/// The settings file written when the game folder has none. As tools/install.py writes it.
pub const VISE_INI: &str = "[vise]\r\ntick_hz = 60\r\ngame_tick = frame\r\nlog_level = info\r\nenable_luau_watch = false\r\n# No DX12 hook at all: DLSS frame generation and frame pacing stay as VODKA runs them.\r\nenable_overlay = false\r\nframe_gen_compat = safe\r\ncheck_updates = false\r\nenable_save_blob = false\r\n";

pub fn url() -> String {
    format!("https://{HOST}{PATH}")
}

/// Which bundle a vise_core.dll with this hash belongs to.
pub fn version_of_core(sha256: &str) -> Option<&'static str> {
    KNOWN_CORES.iter().find(|(known, _)| *known == sha256).map(|(_, version)| *version)
}

/// Refuses bytes that are not the wanted download.
pub fn checked(bytes: &[u8], wanted: &str) -> Result<(), String> {
    let found = hash::sha256_hex(bytes);
    if found == wanted {
        return Ok(());
    }
    Err(format!("The download is not the file it should be (its SHA-256 is {found}, not {wanted}). Nothing was unpacked. Try again later."))
}

/// A WinHTTP handle that is closed when it goes out of use.
struct Handle(*mut c_void);

impl Drop for Handle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: the handle came from WinHTTP and is closed once.
            unsafe { WinHttpCloseHandle(self.0) };
        }
    }
}

/// What to tell the person when a step of the download fails.
fn failed(step: &str) -> String {
    // SAFETY: the call takes nothing and reads the thread's last error number.
    let code = unsafe { GetLastError() };
    format!("Could not {step} (Windows error {code}). Check the internet connection and try again.")
}

/// Fetches the bundle over HTTPS into memory. `progress` hears how many bytes are there and how
/// many are expected (0 when the server does not say).
pub fn download(progress: &mut dyn FnMut(u64, u64)) -> Result<Vec<u8>, String> {
    const LIMIT: usize = 64 << 20;
    let (agent, host, path, verb) = (wide("Spotify-for-GTA-VI-Setup"), wide(HOST), wide(PATH), wide("GET"));
    // SAFETY: every text ends in a zero and outlives its call, every handle is checked before
    // use and closed by `Handle`, and every buffer is passed with its own length.
    unsafe {
        let session = Handle(WinHttpOpen(agent.as_ptr(), 4, null(), null(), 0));
        if session.0.is_null() {
            return Err(failed("start the download"));
        }
        WinHttpSetTimeouts(session.0, 15_000, 15_000, 30_000, 30_000);
        let connection = Handle(WinHttpConnect(session.0, host.as_ptr(), 443, 0));
        if connection.0.is_null() {
            return Err(failed("reach github.com"));
        }
        let request = Handle(WinHttpOpenRequest(connection.0, verb.as_ptr(), path.as_ptr(), null(), null(), null(), WINHTTP_FLAG_SECURE));
        if request.0.is_null() {
            return Err(failed("ask github.com for the loader"));
        }
        if WinHttpSendRequest(request.0, null(), 0, null(), 0, 0, 0) == 0 || WinHttpReceiveResponse(request.0, null_mut()) == 0 {
            return Err(failed("reach github.com"));
        }
        let status = number(request.0, WINHTTP_QUERY_STATUS_CODE).unwrap_or(0);
        if status != 200 {
            return Err(format!("github.com answered {status} instead of sending the loader. Try again later."));
        }
        let expected = number(request.0, WINHTTP_QUERY_CONTENT_LENGTH).unwrap_or(0) as u64;
        let mut data = Vec::new();
        let mut buffer = vec![0u8; 1 << 16];
        loop {
            let mut waiting = 0u32;
            if WinHttpQueryDataAvailable(request.0, &mut waiting) == 0 {
                return Err(failed("read the download"));
            }
            if waiting == 0 {
                break;
            }
            let mut read = 0u32;
            let ask = waiting.min(buffer.len() as u32);
            if WinHttpReadData(request.0, buffer.as_mut_ptr().cast(), ask, &mut read) == 0 {
                return Err(failed("read the download"));
            }
            data.extend_from_slice(&buffer[..read as usize]);
            if data.len() > LIMIT {
                return Err("The download is far bigger than the loader should be. It was stopped.".into());
            }
            progress(data.len() as u64, expected);
        }
        Ok(data)
    }
}

/// A number from the answer's headers.
unsafe fn number(request: *mut c_void, which: u32) -> Option<u32> {
    let mut value = 0u32;
    let mut size = 4u32;
    let ok = WinHttpQueryHeaders(request, which | WINHTTP_QUERY_FLAG_NUMBER, null(), (&mut value as *mut u32).cast(), &mut size, null_mut());
    (ok != 0).then_some(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_right_bytes_pass_the_check() {
        let good = b"the bundle";
        assert_eq!(checked(good, &hash::sha256_hex(good)), Ok(()));
        let told = checked(b"something else", &hash::sha256_hex(good)).expect_err("other bytes");
        assert!(told.contains("Nothing was unpacked"));
        assert!(checked(b"", SHA256).is_err());
    }

    #[test]
    fn the_address_is_the_one_release_file() {
        assert_eq!(url(), "https://github.com/letilav0/VISE/releases/download/v0.9.5/VISE-Runner-Bundle-0.9.5-windows-x64.zip");
        assert_eq!(SHA256.len(), 64);
    }

    #[test]
    fn a_known_core_file_names_its_bundle() {
        assert_eq!(version_of_core(KNOWN_CORES[0].0), Some("0.9.5"));
        assert_eq!(version_of_core("00"), None);
    }
}
