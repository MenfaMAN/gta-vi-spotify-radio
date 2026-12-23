//! Turns the disclaimer's Markdown into plain blocks of text the window can draw.

#[derive(Clone, Debug, PartialEq)]
pub enum Block {
    /// The line at the very top.
    Title(String),
    /// The line over a part.
    Heading(String),
    /// A paragraph.
    Text(String),
    /// A paragraph with a dot before it.
    Point(String),
}

impl Block {
    pub fn words(&self) -> &str {
        match self {
            Block::Title(words) | Block::Heading(words) | Block::Text(words) | Block::Point(words) => words,
        }
    }
}

/// The blocks of a Markdown text. Lines of one paragraph are joined into one.
pub fn blocks(markdown: &str) -> Vec<Block> {
    let mut done = Vec::new();
    let mut open: Option<Block> = None;
    for line in markdown.trim_start_matches('\u{feff}').lines() {
        let line = line.trim();
        let starts = if line.is_empty() {
            None
        } else if let Some(words) = line.strip_prefix("## ") {
            Some(Block::Heading(plain(words)))
        } else if let Some(words) = line.strip_prefix("# ") {
            Some(Block::Title(plain(words)))
        } else {
            line.strip_prefix("- ").map(|words| Block::Point(plain(words)))
        };
        match (&mut open, starts, line.is_empty()) {
            (Some(Block::Text(words) | Block::Point(words)), None, false) => {
                words.push(' ');
                words.push_str(&plain(line));
            }
            (_, None, false) => open = Some(Block::Text(plain(line))),
            (_, starts, _) => {
                done.extend(open.take());
                match starts {
                    Some(Block::Point(words)) => open = Some(Block::Point(words)),
                    other => done.extend(other),
                }
            }
        }
    }
    done.extend(open);
    done
}

/// The words without the marks for bold letters and without the address of a link.
fn plain(words: &str) -> String {
    let mut text = words.replace("**", "");
    while let Some(open) = text.find('[') {
        let Some(middle) = text[open..].find("](").map(|at| at + open) else { break };
        let Some(close) = text[middle..].find(')').map(|at| at + middle) else { break };
        text = format!("{}{}{}", &text[..open], &text[open + 1..middle], &text[close + 1..]);
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn headings_paragraphs_and_points() {
        let text = "# Disclaimer\n\nRead this before\nyou install.\n\n## Unofficial\n\nIt is **not** made by\nanyone. See the [licence](LICENSE).\n\n- **Your game.** One\n  two.\n- Three.\n\nThe end.\n";
        assert_eq!(
            blocks(text),
            [
                Block::Title("Disclaimer".into()),
                Block::Text("Read this before you install.".into()),
                Block::Heading("Unofficial".into()),
                Block::Text("It is not made by anyone. See the licence.".into()),
                Block::Point("Your game. One two.".into()),
                Block::Point("Three.".into()),
                Block::Text("The end.".into()),
            ]
        );
    }

    #[test]
    fn windows_line_endings_and_odd_brackets() {
        assert_eq!(blocks("# A\r\n\r\nb [c\r\n"), [Block::Title("A".into()), Block::Text("b [c".into())]);
        assert!(blocks("").is_empty());
        assert_eq!(blocks("- one")[0].words(), "one");
    }
}
