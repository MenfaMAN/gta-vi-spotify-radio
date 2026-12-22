//! The subtitle file for an episode that Spotify plays, looked for in a folder the listener keeps:
//!
//! ```text
//! <subtitles_folder>\<the show's name>\<episode number>.srt        12.srt, 012.srt, 012 - Maps.srt
//! <subtitles_folder>\<the show's name>\<the episode's title>.srt
//! ```
//!
//! A folder named `subtitles` inside the show's folder is looked into as well. Names are compared by their
//! letters and digits alone, so "Ideas at Idle!" on Spotify finds the folder "Ideas at Idle".

use std::path::{Path, PathBuf};

const ENDING: &str = "srt";
const INNER: &str = "subtitles";

/// The file with the subtitles of the episode `title` of `show`, when the folder has one.
pub fn file(folder: &Path, show: &str, title: &str) -> Option<PathBuf> {
    if folder.as_os_str().is_empty() || plain(show).is_empty() {
        return None;
    }
    let shows = std::fs::read_dir(folder).ok()?.flatten().map(|entry| entry.path()).find(|path| path.is_dir() && path.file_name().is_some_and(|name| plain(&name.to_string_lossy()) == plain(show)))?;
    let number = number(title);
    [shows.join(INNER), shows].iter().find_map(|folder| {
        let files: Vec<PathBuf> = std::fs::read_dir(folder).ok()?.flatten().map(|entry| entry.path()).filter(|path| path.extension().is_some_and(|ending| ending.eq_ignore_ascii_case(ENDING))).collect();
        let stem = |path: &PathBuf| path.file_stem().map(|stem| stem.to_string_lossy().into_owned()).unwrap_or_default();
        // "12.srt", "012.srt", and "012 - Maps.srt" as well.
        let leading = |path: &PathBuf| stem(path).trim_start().chars().take_while(char::is_ascii_digit).collect::<String>().parse::<u32>().ok();
        let by_number = files.iter().find(|path| number.is_some() && leading(path) == number);
        by_number.or_else(|| files.iter().find(|path| plain(&stem(path)) == plain(title))).cloned()
    })
}

/// The episode's number as its title gives it: "Episode #004 ...", "#12 ...", "Episode 7: ...", "Ep. 31 ...".
fn number(title: &str) -> Option<u32> {
    let digits = |text: &str| text.trim_start().chars().take_while(char::is_ascii_digit).collect::<String>().parse::<u32>().ok();
    if let Some((_, after)) = title.split_once('#') {
        return digits(after);
    }
    let lower = title.to_lowercase();
    ["episode", "ep."].iter().find_map(|word| lower.split_once(word).and_then(|(_, after)| digits(after)))
}

/// A name by its letters and digits alone, in small letters.
fn plain(name: &str) -> String {
    name.to_lowercase().chars().filter(|letter| letter.is_alphanumeric()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_episodes_number_is_read_from_its_title() {
        assert_eq!(number("Episode #004 ... On Roads"), Some(4));
        assert_eq!(number("#231 The Long Way Round"), Some(231));
        assert_eq!(number("Episode 7: Maps"), Some(7));
        assert_eq!(number("Ep. 31 - Strangers"), Some(31));
        assert_eq!(number("A special"), None);
        assert_eq!(number("Episode One"), None);
    }

    #[test]
    fn the_file_is_found_by_the_shows_name_and_the_episodes_number_or_title() {
        let folder = std::env::temp_dir().join(format!("radio-subtitles-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(folder.join("Ideas at Idle").join("subtitles")).unwrap();
        std::fs::create_dir_all(folder.join("Garage Talk")).unwrap();
        for file in ["Ideas at Idle/subtitles/004 - On Roads.srt", "Ideas at Idle/12.SRT", "Ideas at Idle/notes.txt", "Garage Talk/A Special - Live.srt"] {
            std::fs::write(folder.join(file), "").unwrap();
        }
        let found = |show: &str, title: &str| file(&folder, show, title).map(|path| path.strip_prefix(&folder).unwrap().to_string_lossy().replace('\\', "/"));
        assert_eq!(found("Ideas at Idle!", "Episode #004 ... On Roads").as_deref(), Some("Ideas at Idle/subtitles/004 - On Roads.srt"));
        assert_eq!(found("IDEAS AT IDLE", "Episode 12: Maps").as_deref(), Some("Ideas at Idle/12.SRT"));
        assert_eq!(found("Ideas at Idle", "Episode #5"), None);
        assert_eq!(found("Garage Talk", "A special: live!").as_deref(), Some("Garage Talk/A Special - Live.srt"));
        assert_eq!(found("Garage Talk", "Episode #4"), None);
        assert_eq!(found("Another Show", "Episode #004"), None);
        assert_eq!(file(Path::new(""), "Ideas at Idle", "Episode #004"), None);
        // The listener's own folder, when one is named: RADIO_SUBTITLES=<folder>;<show>;<title>
        if let Ok(asked) = std::env::var("RADIO_SUBTITLES") {
            let parts: Vec<&str> = asked.split(';').collect();
            let found = file(Path::new(parts[0]), parts[1], parts[2]).expect("no file for it");
            assert!(found.is_file() && !crate::cues::load(&found).is_empty(), "{}", found.display());
        }
        let _ = std::fs::remove_dir_all(&folder);
    }
}
