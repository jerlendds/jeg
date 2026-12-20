//! Feed text is plain text. Only the separate media field can create an image.
//! MarkdownPreview's per-view image cache loads it independently of the notes.
use serde::Deserialize;
use std::fmt::Write as _;

#[derive(Deserialize)]
struct Notes {
    #[serde(default)]
    new: Vec<String>,
    #[serde(default)]
    fixed: Vec<String>,
    #[serde(default)]
    media: serde_json::Value,
}

fn parse(bytes: &[u8]) -> Option<String> {
    let notes: Notes = serde_json::from_slice(bytes).ok()?;
    let mut markdown = String::new();
    for (heading, items) in [("New", notes.new), ("Fixed", notes.fixed)] {
        let mut first = true;
        for item in items {
            let item = item.split_whitespace().collect::<Vec<_>>().join(" ");
            if item.is_empty() {
                continue;
            }
            if first {
                writeln!(markdown, "## {heading}\n").ok()?;
                first = false;
            }
            markdown.push_str("- ");
            for c in item.chars() {
                if c.is_ascii_punctuation() {
                    markdown.push('\\');
                }
                markdown.push(c);
            }
            markdown.push('\n');
        }
        if !first {
            markdown.push('\n');
        }
    }
    if markdown.is_empty() {
        return None;
    }
    if let Some(url) = notes
        .media
        .as_str()
        .and_then(auto_update::jeg_updates::media_url)
    {
        writeln!(markdown, "![Release illustration](<{url}>)").ok()?;
    }
    Some(markdown)
}

pub(super) fn render(fresh: Option<&[u8]>, cached: Option<&str>) -> Option<(String, bool)> {
    if let Some(text) = fresh.and_then(parse) {
        return Some((text, true));
    }
    Some((parse(cached?.as_bytes())?, false))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bad_cache_and_bad_media_leave_text_visible() {
        let fresh = br#"{"new":["Search"],"fixed":["Focus"],"media":"file:///x"}"#;
        let (text, save) = render(Some(fresh), Some("broken")).unwrap();
        assert!(save);
        assert_eq!(text, "## New\n\n- Search\n\n## Fixed\n\n- Focus\n\n");
        assert!(render(None, Some("broken")).is_none());
        let cached = r#"{"fixed":["Focus"],"media":"https://invalid.example/p.png"}"#;
        let (text, save) = render(Some(b"broken"), Some(cached)).unwrap();
        assert!(!save);
        assert!(text.contains("Focus") && text.contains("![Release illustration]"));
        assert!(
            parse(br#"{"new":["![x](file:///x)"],"media":42}"#)
                .unwrap()
                .contains("\\!\\[")
        );
    }
}
