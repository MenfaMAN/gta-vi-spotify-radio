//! The VISE loader: which bundle is wanted, where it comes from, and the download itself.
//!
//! This is the only place where the program uses the network, and it asks for one fixed address.

use crate::{
    hash::{self, HashCache},
    win::wide,
};
use std::{ffi::c_void, fs, path::Path, ptr::null, ptr::null_mut};
use windows_sys::Win32::{
    Foundation::GetLastError,
    Networking::WinHttp::{
        WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest, WinHttpQueryDataAvailable, WinHttpQueryHeaders, WinHttpReadData,
        WinHttpReceiveResponse, WinHttpSendRequest, WinHttpSetTimeouts, WINHTTP_FLAG_SECURE, WINHTTP_QUERY_CONTENT_LENGTH, WINHTTP_QUERY_FLAG_NUMBER,
        WINHTTP_QUERY_STATUS_CODE,
    },
};

/// The bundle the mod was tried with, on every program runners.rs knows.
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

/// The bundle's own list. larp-more-better's launcher takes the loader for a stranger's without it.
pub const LIST: &str = "vise-bundle.json";

/// The SHA-256 of vise_core.dll in each bundle this program knows by name.
pub const KNOWN_CORES: [(&str, &str); 5] = [
    ("e6be3dd322d589592863e6fe5fc70bd42a1553fd83cb18dc6ecc103776349cf3", "0.9.5"),
    ("db3e5c593e59865d51eb7619873fc8bd6bfc9089377f1534d3e2aa052b435c0e", "0.9.7"),
    ("8e641290aebf516e4e10d52fa46ba48d5a5fdf8c528e8936376d9a52ed12a1e4", "0.9.8"),
    ("58c038159242ef6f3aab2c6a4696c35003e51ed8e3e24057beb38e0a2039312c", "0.9.9"),
    ("1f0f980ab49d5ff4bcabae4640a5522fea93af3e78b51cf9c56e7c9fad50cbee", "0.9.10"),
];
/// The SHA-256 of xinput1_4.dll in the wanted bundle.
const PROXY_SHA256: &str = "ccc77abc8a6218f569892cdd03187a24827c39c20e79e6403f654e48fbc9dfdd";

/// The settings file written when the game folder has none, with the settings the mod was tried with.
pub const VISE_INI: &str = "[vise]\r\ntick_hz = 60\r\ngame_tick = frame\r\nlog_level = info\r\nenable_luau_watch = false\r\n# No DX12 hook at all: DLSS frame generation and frame pacing stay as the program that starts the game runs them.\r\nenable_overlay = false\r\nframe_gen_compat = safe\r\ncheck_updates = false\r\nenable_save_blob = false\r\n";

pub fn url() -> String {
    format!("https://{HOST}{PATH}")
}

/// Which bundle a vise_core.dll with this hash belongs to.
pub fn version_of_core(sha256: &str) -> Option<&'static str> {
    KNOWN_CORES.iter().find(|(known, _)| *known == sha256).map(|(_, version)| *version)
}

/// The bundle the loader in a folder is from: by its core's hash, else as the list beside it says.
pub fn version_in(app: &Path, hashes: &mut HashCache) -> Option<String> {
    if let Some(known) = hashes.of(&app.join("vise_core.dll")).and_then(|hash| version_of_core(&hash)) {
        return Some(known.to_string());
    }
    let list: serde_json::Value = serde_json::from_slice(&fs::read(app.join(LIST)).ok()?).ok()?;
    let version = list.get("version")?.as_str()?;
    let plain = !version.is_empty() && version.len() <= 20 && version.chars().all(|letter| letter.is_ascii_alphanumeric() || ".-+".contains(letter));
    plain.then(|| version.to_string())
}

/// Why the loader is not fetched although it is not whole: what is there is another loader's.
#[derive(Clone, Debug, PartialEq)]
pub enum InTheWay {
    /// Its first file was renamed by a launcher's switch for mods.
    SwitchedOff,
    /// Files of another bundle, with its version if that is known.
    Part(Option<String>),
}

impl InTheWay {
    pub fn sentence(&self) -> String {
        match self {
            InTheWay::SwitchedOff => "Mods are switched off here: the VISE loader's xinput1_4.dll is named xinput1_4.dll.off. Switch mods on in the launcher, then come back.".into(),
            InTheWay::Part(version) => {
                let version = version.as_ref().map(|version| format!(" {version}")).unwrap_or_default();
                format!("Part of another VISE loader{version} is here and was left alone. Make that one whole again, or take its files out, then come back.")
            }
        }
    }
}

/// Looks for another loader's files where the loader is not whole. Fetching ours over them would
/// mix two versions, or put an older one in the place of a newer one.
pub fn in_the_way(app: &Path, hashes: &mut HashCache) -> Option<InTheWay> {
    let (core, proxy) = (app.join("vise_core.dll"), app.join("xinput1_4.dll"));
    if core.is_file() && proxy.is_file() {
        return None;
    }
    if core.is_file() && app.join("xinput1_4.dll.off").is_file() {
        return Some(InTheWay::SwitchedOff);
    }
    let version = version_in(app, hashes);
    let ours = version.as_deref() == Some(VERSION);
    let theirs = core.is_file() || version.is_some() || fs::read(&proxy).is_ok_and(|bytes| hash::sha256_hex(&bytes) != PROXY_SHA256 && names_the_core(&bytes));
    (theirs && !ours).then_some(InTheWay::Part(version))
}

/// Whether an xinput1_4.dll is one of VISE's: those name the core they load.
fn names_the_core(bytes: &[u8]) -> bool {
    bytes.windows(9).any(|part| part == b"vise_core")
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
    let (agent, host, path, verb) = (wide("AuxVI-Setup"), wide(HOST), wide(PATH), wide("GET"));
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
    use crate::testing::Folder;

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

    #[test]
    fn a_bundles_list_names_the_version_of_a_core_that_is_not_known() {
        let folder = Folder::new("loader-list");
        let version = || version_in(folder.root(), &mut HashCache::default());
        assert_eq!(version(), None);
        folder.put("vise_core.dll", b"a core of tomorrow");
        assert_eq!(version(), None);
        folder.put(LIST, br#"{"version": "0.12.0"}"#);
        assert_eq!(version().as_deref(), Some("0.12.0"));
        folder.put(LIST, br#"{"version": "a line\nwith more"}"#);
        assert_eq!(version(), None);
    }

    #[test]
    fn another_loaders_files_are_in_the_way() {
        let look = |files: &[(&str, &[u8])]| {
            let folder = Folder::new("loader-way");
            for (name, bytes) in files {
                folder.put(name, bytes);
            }
            in_the_way(folder.root(), &mut HashCache::default())
        };
        let list: &[u8] = br#"{"version": "0.9.10"}"#;
        assert_eq!(look(&[]), None);
        assert_eq!(look(&[("vise_core.dll", b"a"), ("xinput1_4.dll", b"b"), (LIST, list)]), None, "whole: nothing to fetch");
        assert_eq!(look(&[("vise_core.dll", b"a"), ("xinput1_4.dll.off", b"b"), (LIST, list)]), Some(InTheWay::SwitchedOff));
        assert_eq!(look(&[("vise_core.dll", b"a"), (LIST, list)]), Some(InTheWay::Part(Some("0.9.10".into()))));
        assert_eq!(look(&[("vise_core.dll", b"a")]), Some(InTheWay::Part(None)));
        assert_eq!(look(&[("xinput1_4.dll", b"loads vise_core.dll")]), Some(InTheWay::Part(None)));
        assert_eq!(look(&[("xinput1_4.dll", b"another tool")]), None);
        assert_eq!(look(&[(LIST, br#"{"version": "0.9.5"}"#)]), None, "the wanted bundle may be made whole");
    }
}
