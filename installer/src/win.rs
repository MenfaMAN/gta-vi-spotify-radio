//! Small helpers around Windows calls that several parts use.

use crate::install::Stamp;
use windows_sys::Win32::{
    Foundation::SYSTEMTIME,
    System::{
        Console::{AttachConsole, GetStdHandle, ATTACH_PARENT_PROCESS, STD_OUTPUT_HANDLE},
        SystemInformation::GetLocalTime,
    },
};

/// The text as Windows wants it: 16-bit units with a zero at the end.
pub fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

/// The text of a 16-bit buffer, up to its first zero.
pub fn from_wide(buffer: &[u16]) -> String {
    let end = buffer.iter().position(|&unit| unit == 0).unwrap_or(buffer.len());
    String::from_utf16_lossy(&buffer[..end])
}

/// The time on this PC's clock, for the list of installed files and the name of the backup folder.
pub fn now() -> Stamp {
    let mut time = SYSTEMTIME { wYear: 0, wMonth: 0, wDayOfWeek: 0, wDay: 0, wHour: 0, wMinute: 0, wSecond: 0, wMilliseconds: 0 };
    // SAFETY: the call only fills the structure it is given.
    unsafe { GetLocalTime(&mut time) };
    Stamp::of(time.wYear, time.wMonth, time.wDay, time.wHour, time.wMinute, time.wSecond)
}

/// A program without a console window has nowhere to print when it is started from one.
/// This joins the console it was started from, if there is one and nothing else takes the lines.
pub fn attach_console() {
    // SAFETY: both calls take no pointers of ours.
    unsafe {
        if GetStdHandle(STD_OUTPUT_HANDLE).is_null() {
            AttachConsole(ATTACH_PARENT_PROCESS);
        }
    }
}
