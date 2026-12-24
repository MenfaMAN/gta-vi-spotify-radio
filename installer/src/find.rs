//! Finds the folder of the program that starts the game without asking, and tells whether the
//! game runs.
//!
//! Looked at: the folder this program lies in, running engines and launchers, the place VODKA's
//! own installer noted in the registry, shortcuts on the desktop and in the Start menu, and the
//! folder victory-bogdy's launcher keeps in the user's profile. Everything here only reads.

use crate::{
    runners::{self, Found},
    win::{from_wide, wide},
};
use std::{
    env, fs,
    path::{Path, PathBuf},
    ptr::null_mut,
};
use windows_sys::Win32::{
    Foundation::{CloseHandle, INVALID_HANDLE_VALUE},
    System::{
        Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS},
        Registry::{RegGetValueW, HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ},
        Threading::{OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION},
    },
};

const UNINSTALL_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\VODKA";

/// Whether an engine runs from this folder right now. One whose folder Windows does not tell
/// counts as this one. Another runner's game, in another folder, is not in the way.
pub fn engine_running(folder: &Path) -> bool {
    program_running(&runners::engine_names(), folder)
}

fn program_running(names: &[&str], folder: &Path) -> bool {
    processes(names).into_iter().any(|id| process_folder(id).is_none_or(|place| runners::same_folder(&place, folder)))
}

/// Every engine found without asking. If this program lies beside one, only that one.
pub fn engines() -> Vec<Found> {
    let own = env::current_exe().ok().and_then(|exe| exe.parent().map(Path::to_path_buf));
    let beside_us = own.iter().flat_map(|folder| folder.ancestors().take(2)).map(runners::beside).find(|found| !found.is_empty());
    if let Some(found) = beside_us {
        return found;
    }
    let mut found: Vec<Found> = candidates().iter().flat_map(|folder| runners::beside(folder)).collect();
    found.extend(runners::bogdy(runners::local_app_data().as_deref()));
    runners::distinct(found)
}

/// The names that lead to an engine: its own and its launchers'.
fn leading_names() -> Vec<&'static str> {
    [runners::engine_names(), runners::LAUNCHERS.to_vec()].concat()
}

fn candidates() -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = processes(&leading_names()).into_iter().filter_map(process_folder).collect();
    for root in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
        found.extend(registry_text(root, UNINSTALL_KEY, "InstallLocation").map(PathBuf::from));
    }
    for file in shortcut_files() {
        if let Ok(data) = fs::read(&file) {
            found.extend(folders_in_shortcut(&data).into_iter().map(PathBuf::from));
        }
    }
    found
}

/// The ids of the running programs with one of the names.
fn processes(names: &[&str]) -> Vec<u32> {
    let mut found = Vec::new();
    // SAFETY: the snapshot handle is checked and closed, and the entry is a plain structure
    // whose size field is set as the calls ask.
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snapshot == INVALID_HANDLE_VALUE {
            return found;
        }
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut more = Process32FirstW(snapshot, &mut entry) != 0;
        while more {
            let name = from_wide(&entry.szExeFile);
            if names.iter().any(|wanted| name.eq_ignore_ascii_case(wanted)) {
                found.push(entry.th32ProcessID);
            }
            more = Process32NextW(snapshot, &mut entry) != 0;
        }
        CloseHandle(snapshot);
    }
    found
}

/// The folder of a running program's file.
fn process_folder(id: u32) -> Option<PathBuf> {
    let mut buffer = [0u16; 1024];
    let mut length = buffer.len() as u32;
    // SAFETY: the handle is checked and closed. The buffer and its length belong together.
    let known = unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, id);
        if process.is_null() {
            return None;
        }
        let known = QueryFullProcessImageNameW(process, 0, buffer.as_mut_ptr(), &mut length) != 0;
        CloseHandle(process);
        known
    };
    if !known {
        return None;
    }
    PathBuf::from(from_wide(&buffer)).parent().map(Path::to_path_buf)
}

/// A text value from the registry.
fn registry_text(root: HKEY, key: &str, name: &str) -> Option<String> {
    let mut buffer = [0u16; 1024];
    let mut bytes = (buffer.len() * 2) as u32;
    let (key, name) = (wide(key), wide(name));
    // SAFETY: the texts end in a zero and the buffer is as long as the call is told.
    let status = unsafe { RegGetValueW(root, key.as_ptr(), name.as_ptr(), RRF_RT_REG_SZ, null_mut(), buffer.as_mut_ptr().cast(), &mut bytes) };
    let text = from_wide(&buffer);
    (status == 0 && !text.trim().is_empty()).then(|| text.trim().trim_matches('"').to_string())
}

/// The shortcut files on the desktop and in the Start menu, one folder deep.
fn shortcut_files() -> Vec<PathBuf> {
    let mut folders = Vec::new();
    for (variable, below) in [
        ("USERPROFILE", "Desktop"),
        ("USERPROFILE", "OneDrive\\Desktop"),
        ("PUBLIC", "Desktop"),
        ("APPDATA", "Microsoft\\Windows\\Start Menu\\Programs"),
        ("PROGRAMDATA", "Microsoft\\Windows\\Start Menu\\Programs"),
    ] {
        if let Some(base) = env::var_os(variable) {
            folders.push(PathBuf::from(base).join(below));
        }
    }
    let mut files = Vec::new();
    for folder in folders {
        for entry in list(&folder) {
            if entry.is_dir() {
                files.extend(list(&entry).into_iter().filter(|file| is_shortcut(file)));
            } else if is_shortcut(&entry) {
                files.push(entry);
            }
        }
    }
    files
}

fn list(folder: &Path) -> Vec<PathBuf> {
    fs::read_dir(folder).map(|entries| entries.flatten().map(|entry| entry.path()).collect()).unwrap_or_default()
}

/// A small shortcut file. Big ones are not read.
fn is_shortcut(file: &Path) -> bool {
    let named = file.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("lnk"));
    named && fs::metadata(file).is_ok_and(|meta| meta.is_file() && meta.len() < 64 * 1024)
}

/// The folders of every path to an engine or a launcher written in a shortcut file.
/// A shortcut holds its target as plain text, in 8-bit or in 16-bit letters, among other bytes.
pub fn folders_in_shortcut(data: &[u8]) -> Vec<String> {
    let narrow: Vec<u16> = data.iter().map(|&byte| byte as u16).collect();
    let pairs = |from: usize| -> Vec<u16> { data[from.min(data.len())..].chunks_exact(2).map(|pair| u16::from_le_bytes([pair[0], pair[1]])).collect() };
    let mut found = Vec::new();
    for units in [narrow, pairs(0), pairs(1)] {
        for run in units.split(|&unit| !in_a_path(unit)) {
            for folder in folders_in_text(&String::from_utf16_lossy(run)) {
                if !found.contains(&folder) {
                    found.push(folder);
                }
            }
        }
    }
    found
}

/// Whether a letter can be part of a path.
fn in_a_path(unit: u16) -> bool {
    match unit {
        0x20..=0x7E => !b"\"<>|*?".contains(&(unit as u8)),
        _ => (0xA0..0xD800).contains(&unit),
    }
}

/// The folders of the paths in a run of text that end in the file name of an engine or a launcher.
fn folders_in_text(text: &str) -> Vec<String> {
    let lower = text.to_ascii_lowercase();
    let mut found = Vec::new();
    for name in leading_names() {
        let ending = format!("\\{name}");
        let mut from = 0;
        while let Some(at) = lower[from..].find(&ending).map(|at| at + from) {
            from = at + ending.len();
            let Some(colon) = lower[..at].rfind(":\\") else { continue };
            let drive = lower[..colon].chars().next_back();
            if colon >= 1 && drive.is_some_and(|letter| letter.is_ascii_alphabetic()) && text.is_char_boundary(colon - 1) {
                found.push(text[colon - 1..at].to_string());
            }
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_folder_in_8_bit_text() {
        let mut data = vec![0x4C, 0, 0, 0, 1, 20, 2, 0];
        data.extend(b"\x00\x10D:\\Games\\VODKA\\app\\vodka-launcher.exe\x00\x00rest");
        assert_eq!(folders_in_shortcut(&data), ["D:\\Games\\VODKA\\app"]);
    }

    #[test]
    fn finds_the_folder_in_16_bit_text_at_any_offset() {
        let text: Vec<u8> = "E:\\My Games\\VODKA\\Vodka.exe".encode_utf16().flat_map(u16::to_le_bytes).collect();
        for lead in [vec![0u8, 0, 7, 0], vec![7u8, 0, 0]] {
            let mut data = lead;
            data.extend(&text);
            data.extend([0, 0, 9, 9]);
            assert_eq!(folders_in_shortcut(&data), ["E:\\My Games\\VODKA"]);
        }
    }

    #[test]
    fn the_other_runners_shortcuts_are_read_too() {
        assert_eq!(folders_in_text("D:\\Games\\Clancy\\Clancy Launcher.exe"), ["D:\\Games\\Clancy"]);
        assert_eq!(folders_in_text("D:\\Larp\\series-x.cmd"), ["D:\\Larp"]);
        assert_eq!(folders_in_text("D:\\lmb\\larp-launcher.exe"), ["D:\\lmb"]);
        assert_eq!(folders_in_text("D:\\t\\Tequila.exe"), ["D:\\t"]);
    }

    /// This test program stands in for an engine: it runs, from a folder that is known.
    #[test]
    fn only_a_program_running_from_the_same_folder_counts() {
        let me = env::current_exe().expect("a path");
        let name = me.file_name().map(|name| name.to_string_lossy().to_string()).expect("a name");
        let folder = me.parent().expect("a folder");
        assert!(program_running(&[&name], folder));
        assert!(program_running(&[&name.to_uppercase()], &folder.join("..").join(folder.file_name().expect("a name"))));
        assert!(!program_running(&[&name], folder.parent().expect("a folder")));
        assert!(!program_running(&["no-such-engine.exe"], folder));
    }

    #[test]
    fn other_programs_are_not_taken() {
        assert!(folders_in_shortcut(b"C:\\Tools\\notvodka.exe.txt C:\\Tools\\other.exe").is_empty());
        assert!(folders_in_shortcut(b"\\vodka.exe").is_empty());
        assert_eq!(folders_in_text("x F:\\a\\vodka.exe"), ["F:\\a"]);
    }

    #[test]
    fn the_real_process_list_can_be_read() {
        // This test program itself is in the list under its own name.
        let me = env::current_exe().ok().and_then(|exe| exe.file_name().map(|name| name.to_string_lossy().to_string()));
        let ids = processes(&[me.as_deref().unwrap_or("")]);
        assert!(ids.contains(&std::process::id()));
        assert!(ids.into_iter().filter_map(process_folder).any(|folder| folder.is_dir()));
    }
}
