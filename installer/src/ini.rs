//! Reads and changes single settings of an ini file. Every other line stays as it was.

/// The section of vise.ini that holds the loader's settings.
pub const SECTION: &str = "vise";

/// The two settings without which the loader switches the game's frame generation off.
pub const WANTED: [(&str, &str); 2] = [("enable_overlay", "false"), ("frame_gen_compat", "safe")];

/// The file's text and whether it was read byte by byte because it is not UTF-8.
pub fn decode(bytes: &[u8]) -> (String, bool) {
    match std::str::from_utf8(bytes) {
        Ok(text) => (text.to_string(), false),
        Err(_) => (bytes.iter().map(|&byte| byte as char).collect(), true),
    }
}

/// The bytes to write back for a text that `decode` gave.
pub fn encode(text: &str, single_bytes: bool) -> Vec<u8> {
    if single_bytes {
        text.chars().map(|letter| letter as u32 as u8).collect()
    } else {
        text.as_bytes().to_vec()
    }
}

/// Whether both wanted settings are in the text.
pub fn settings_ok(text: &str) -> bool {
    WANTED.iter().all(|(key, wanted)| value(text, SECTION, key).is_some_and(|found| found.eq_ignore_ascii_case(wanted)))
}

/// The value of a key in a section. The last one counts when it is there more than once.
pub fn value(text: &str, section: &str, key: &str) -> Option<String> {
    let mut inside = false;
    let mut found = None;
    for line in without_mark(text).lines() {
        if let Some(name) = section_name(line) {
            inside = name.eq_ignore_ascii_case(section);
        } else if inside {
            if let Some((name, value)) = pair(line) {
                if name.eq_ignore_ascii_case(key) {
                    found = Some(value.to_string());
                }
            }
        }
    }
    found
}

/// The text with the key set to the value, or taken out when there is no value.
/// A key that is not there yet goes under the last line of its section. A section that is not
/// there yet goes to the end.
pub fn set(text: &str, section: &str, key: &str, value: Option<&str>) -> String {
    let newline = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let body = without_mark(text);
    let mut out = String::from(&text[..text.len() - body.len()]);
    let mut inside = false;
    let mut found = false;
    let mut insert_at = None;
    for line in body.split_inclusive('\n') {
        let words = line.trim_end_matches(['\r', '\n']);
        let ending = &line[words.len()..];
        if let Some(name) = section_name(words) {
            inside = name.eq_ignore_ascii_case(section);
            out.push_str(line);
            if inside {
                insert_at = Some(out.len());
            }
            continue;
        }
        let is_key = inside && pair(words).is_some_and(|(name, _)| name.eq_ignore_ascii_case(key));
        if is_key {
            if let (Some(value), false) = (value, found) {
                out.push_str(&format!("{key} = {value}{ending}"));
                insert_at = Some(out.len());
            }
            found = true;
            continue;
        }
        out.push_str(line);
        if inside && !words.trim().is_empty() {
            insert_at = Some(out.len());
        }
    }
    match (value, found) {
        (Some(value), false) => add(out, insert_at, section, key, value, newline),
        _ => out,
    }
}

/// Puts a new line at the place found, or a new section at the end.
fn add(mut out: String, insert_at: Option<usize>, section: &str, key: &str, value: &str, newline: &str) -> String {
    match insert_at {
        Some(at) if out[..at].ends_with('\n') => out.insert_str(at, &format!("{key} = {value}{newline}")),
        Some(at) => out.insert_str(at, &format!("{newline}{key} = {value}")),
        None => {
            if !out.is_empty() && !out.ends_with('\n') {
                out.push_str(newline);
            }
            if !out.is_empty() {
                out.push_str(newline);
            }
            out.push_str(&format!("[{section}]{newline}{key} = {value}{newline}"));
        }
    }
    out
}

/// The text after the byte order mark some editors put at the start of a file.
fn without_mark(text: &str) -> &str {
    text.strip_prefix('\u{feff}').unwrap_or(text)
}

/// The name between the brackets when the line opens a section.
fn section_name(line: &str) -> Option<&str> {
    let rest = line.trim().strip_prefix('[')?;
    rest.find(']').map(|end| rest[..end].trim())
}

/// The key and the value of a line that sets something. A note after the value is left out.
fn pair(line: &str) -> Option<(&str, &str)> {
    let line = line.trim_start();
    if line.starts_with('#') || line.starts_with(';') {
        return None;
    }
    let (key, value) = line.split_once('=')?;
    let end = [" #", " ;", "\t#", "\t;"].iter().filter_map(|mark| value.find(mark)).min().unwrap_or(value.len());
    Some((key.trim(), value[..end].trim()))
}

#[cfg(test)]
mod tests {
    use super::*;

    const THEIRS: &str = "[vise]\r\ntick_hz = 60\r\n# The overlay.\r\nenable_overlay = true\r\n\r\n[dev_bridge]\r\nenabled = true\r\n";

    #[test]
    fn reads_a_value_in_its_section_only() {
        assert_eq!(value(THEIRS, "vise", "enable_overlay").as_deref(), Some("true"));
        assert_eq!(value(THEIRS, "VISE", "Enable_Overlay").as_deref(), Some("true"));
        assert_eq!(value(THEIRS, "vise", "enabled"), None);
        assert_eq!(value(THEIRS, "dev_bridge", "enabled").as_deref(), Some("true"));
        assert_eq!(value(THEIRS, "vise", "frame_gen_compat"), None);
    }

    #[test]
    fn a_note_after_a_value_is_not_part_of_it() {
        let text = "[vise]\nframe_gen_compat = safe  # keeps frame generation\n#enable_overlay = true\n";
        assert_eq!(value(text, "vise", "frame_gen_compat").as_deref(), Some("safe"));
        assert_eq!(value(text, "vise", "enable_overlay"), None);
    }

    #[test]
    fn changes_one_line_and_keeps_the_rest() {
        let changed = set(THEIRS, "vise", "enable_overlay", Some("false"));
        assert_eq!(changed, THEIRS.replace("enable_overlay = true", "enable_overlay = false"));
    }

    #[test]
    fn a_new_key_goes_under_the_last_line_of_its_section() {
        let changed = set(THEIRS, "vise", "frame_gen_compat", Some("safe"));
        assert_eq!(
            changed,
            "[vise]\r\ntick_hz = 60\r\n# The overlay.\r\nenable_overlay = true\r\nframe_gen_compat = safe\r\n\r\n[dev_bridge]\r\nenabled = true\r\n"
        );
        assert_eq!(set(&changed, "vise", "frame_gen_compat", None), THEIRS);
    }

    #[test]
    fn a_missing_section_goes_to_the_end() {
        assert_eq!(set("", "vise", "enable_overlay", Some("false")), "[vise]\nenable_overlay = false\n");
        assert_eq!(set("[other]\na = 1", "vise", "k", Some("v")), "[other]\na = 1\n\n[vise]\nk = v\n");
    }

    #[test]
    fn a_last_line_without_an_ending_is_handled() {
        assert_eq!(set("[vise]\ntick_hz = 60", "vise", "k", Some("v")), "[vise]\ntick_hz = 60\nk = v");
        assert_eq!(set("[vise]", "vise", "k", Some("v")), "[vise]\nk = v");
    }

    #[test]
    fn a_key_written_twice_ends_up_once() {
        let text = "[vise]\nenable_overlay = true\nenable_overlay = true\n";
        assert_eq!(set(text, "vise", "enable_overlay", Some("false")), "[vise]\nenable_overlay = false\n");
    }

    #[test]
    fn knows_when_both_settings_are_right() {
        assert!(!settings_ok(THEIRS));
        let mut text = THEIRS.to_string();
        for (key, wanted) in WANTED {
            text = set(&text, SECTION, key, Some(wanted));
        }
        assert!(settings_ok(&text));
        assert!(settings_ok("[vise]\nenable_overlay=False\nframe_gen_compat = SAFE\n"));
        assert!(!settings_ok("enable_overlay = false\nframe_gen_compat = safe\n"));
    }

    #[test]
    fn the_mark_at_the_start_of_a_file_is_kept() {
        let text = "\u{feff}[vise]\r\nenable_overlay = true\r\n";
        assert_eq!(value(text, "vise", "enable_overlay").as_deref(), Some("true"));
        assert_eq!(set(text, "vise", "enable_overlay", Some("false")), "\u{feff}[vise]\r\nenable_overlay = false\r\n");
    }

    #[test]
    fn bytes_that_are_not_utf8_come_back_unchanged() {
        let bytes = b"[vise]\r\n# caf\xe9\r\nenable_overlay = true\r\n".to_vec();
        let (text, single) = decode(&bytes);
        assert!(single);
        assert_eq!(encode(&text, single), bytes);
        let changed = encode(&set(&text, "vise", "enable_overlay", Some("false")), single);
        assert_eq!(changed, b"[vise]\r\n# caf\xe9\r\nenable_overlay = false\r\n".to_vec());
    }
}
