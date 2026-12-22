//! Subtitle lines of an episode (.srt) and which one is due at a time.

use std::path::Path;

#[derive(Debug, Clone, PartialEq)]
pub struct Cue {
    /// Milliseconds into the episode.
    pub start: u64,
    pub end: u64,
    pub text: String,
}

pub fn load(path: &Path) -> Vec<Cue> {
    parse(&std::fs::read_to_string(path).unwrap_or_default())
}

pub fn parse(text: &str) -> Vec<Cue> {
    let mut cues: Vec<Cue> = Vec::new();
    let mut lines = text.lines().map(|line| line.trim_end_matches('\r'));
    while let Some(line) = lines.next() {
        let Some((start, end)) = line.split_once(" --> ").and_then(|(start, end)| Some((time(start)?, time(end)?))) else {
            continue;
        };
        let words: Vec<&str> = lines.by_ref().take_while(|line| !line.trim().is_empty()).collect();
        let text = clean(&words.join(" "));
        if end > start && !text.is_empty() {
            cues.push(Cue { start, end, text });
        }
    }
    cues.sort_by_key(|cue| cue.start);
    cues
}

/// The cue shown at `ms`, if any.
pub fn at(cues: &[Cue], ms: u64) -> Option<usize> {
    let next = cues.partition_point(|cue| cue.start <= ms);
    next.checked_sub(1).filter(|at| ms < cues[*at].end)
}

/// Text the game's subtitle line can show: plain quotes and dashes, and none of the characters its text
/// markup reads as commands.
pub fn clean(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for letter in text.chars() {
        match letter {
            '\u{2018}' | '\u{2019}' | '\u{2032}' => out.push('\''),
            '\u{201c}' | '\u{201d}' | '\u{2033}' => out.push('"'),
            '\u{2013}' | '\u{2014}' | '\u{2212}' => out.push('-'),
            '\u{2026}' => out.push_str("..."),
            '\u{a0}' | '\t' => out.push(' '),
            '~' => out.push('-'),
            '<' => out.push('('),
            '>' => out.push(')'),
            letter if letter.is_control() => {}
            letter => out.push(letter),
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn time(text: &str) -> Option<u64> {
    let (clock, ms) = text.trim().split_once([',', '.'])?;
    let mut parts = clock.split(':').map(|part| part.parse::<u64>().ok());
    let (hours, minutes, seconds) = (parts.next()??, parts.next()??, parts.next()??);
    Some(((hours * 60 + minutes) * 60 + seconds) * 1000 + ms.parse::<u64>().ok()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_srt_file_gives_its_lines_and_the_one_due() {
        let cues = parse("1\r\n00:00:01,000 --> 00:00:03,500\r\nIt\u{2019}s me \u{2014} Stephen.\r\n\r\n2\n00:01:00,250 --> 00:01:02,000\nTwo\nlines ~here~\n\n3\nbroken\n");
        assert_eq!(cues, [Cue { start: 1000, end: 3500, text: "It's me - Stephen.".into() }, Cue { start: 60_250, end: 62_000, text: "Two lines -here-".into() }]);
        assert_eq!([at(&cues, 999), at(&cues, 1000), at(&cues, 3499), at(&cues, 3500), at(&cues, 61_000), at(&cues, 70_000)], [None, Some(0), Some(0), None, Some(1), None]);
    }
}
