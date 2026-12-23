//! Lyrics in TTML, as Apple Music and AMLL TTML DB write them: a `<p>` per
//! line, holding a timed `<span>` per syllable or only text.

use std::time::Duration;

use anyhow::{Context as _, Result};
use roxmltree::{Document, Node};

use super::text::{Line, Lyrics, Syllable};

const METADATA: &str = "http://www.w3.org/ns/ttml#metadata";

pub fn parse(source: &str) -> Result<Lyrics> {
    let document = Document::parse(source)?;
    let body = document
        .descendants()
        .find(|node| node.has_tag_name("body") || node.tag_name().name() == "body")
        .context("the lyrics have no body")?;
    let lines = body
        .descendants()
        .filter(|node| node.tag_name().name() == "p")
        .filter_map(read_line)
        .collect();
    Ok(Lyrics::new(lines))
}

fn read_line(paragraph: Node) -> Option<Line> {
    let mut line = Line {
        at: time(paragraph, "begin")?,
        end: time(paragraph, "end"),
        ..Line::default()
    };
    for node in paragraph.children() {
        // Background vocals, translations and romanizations carry a role.
        if node.has_attribute((METADATA, "role")) {
            continue;
        }
        let text: String = node
            .descendants()
            .filter(Node::is_text)
            .filter_map(|node| node.text())
            .collect();
        push_words(&mut line.text, &text);
        if let (Some(start), Some(end)) = (time(node, "begin"), time(node, "end")) {
            line.syllables.push(Syllable {
                start,
                end,
                text_end: line.text.len(),
            });
        }
    }
    line.text.truncate(line.text.trim_end().len());
    for syllable in &mut line.syllables {
        syllable.text_end = syllable.text_end.min(line.text.len());
    }
    Some(line)
}

/// Appends `text` with every run of white space as one space, because
/// indented files have line breaks between their elements.
fn push_words(line: &mut String, text: &str) {
    for character in text.chars() {
        if !character.is_whitespace() {
            line.push(character);
        } else if !line.is_empty() && !line.ends_with(' ') {
            line.push(' ');
        }
    }
}

/// `5.2`, `1:05.2` or `1:01:05.2`, with an optional `s`.
fn time(node: Node, attribute: &str) -> Option<Duration> {
    let value = node.attribute(attribute)?;
    let seconds = value
        .trim_end_matches('s')
        .split(':')
        .try_fold(0., |total, part| {
            Some(total * 60. + part.parse::<f64>().ok()?)
        })?;
    Duration::try_from_secs_f64(seconds).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SONG: &str = r#"<tt xmlns="http://www.w3.org/ns/ttml" xmlns:ttm="http://www.w3.org/ns/ttml#metadata">
        <head><metadata><x>ignored</x></metadata></head>
        <body dur="1:10.0"><div>
          <p begin="1.5" end="3.5"><span begin="1.5" end="2.0">Hel</span><span begin="2.0" end="2.5">lo</span> <span begin="3.0" end="3.5">you</span><span ttm:role="x-bg"><span begin="3.0" end="3.4">(ooh)</span></span></p>
          <p begin="1:01.25" end="1:03">whole
             line</p>
        </div></body></tt>"#;

    #[test]
    fn syllables_join_into_a_line() {
        let lyrics = parse(SONG).unwrap();
        assert_eq!(lyrics.text(0), Some("Hello you"));
        let fill = lyrics.fill(0, Duration::from_millis(2250)).unwrap();
        assert_eq!((fill.from, fill.to), (3, 5));
        assert!((fill.fraction - 0.5).abs() < 0.01);
    }

    #[test]
    fn lines_without_syllables_have_no_fill() {
        let lyrics = parse(SONG).unwrap();
        let index = lyrics.index_at(Duration::from_secs(62)).unwrap();
        assert_eq!(lyrics.text(index), Some("whole line"));
        assert_eq!(lyrics.fill(index, Duration::from_secs(62)), None);
    }

    #[test]
    fn other_documents_are_errors() {
        assert!(parse("<html/>").is_err());
        assert!(parse("not xml").is_err());
    }
}
