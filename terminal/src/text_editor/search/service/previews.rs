use std::sync::Arc;

use crate::text_editor::fsio::CursorPosition;
use crate::text_editor::search::SearchMatch;

/// One node per matching line, with original indentation retained only in context.
/// Count UTF-16 offsets in the same pass for CodeMirror navigation, normalizing CRLF to CodeMirror’s single line separator.
pub(super) fn matching_lines(text: &str, input: &str, limit: usize) -> Vec<SearchMatch> {
    if input.is_empty() || limit == 0 {
        return vec![];
    }
    let lines = text.split_inclusive('\n').collect::<Vec<_>>();
    let mut offset = 0;
    let mut matches = vec![];
    for (index, raw) in lines.iter().enumerate() {
        let line = raw.trim_end_matches('\n').trim_end_matches('\r');
        if let Some(column) = line.find(input) {
            let anchor = offset + line[..column].encode_utf16().count();
            let head = anchor + input.encode_utf16().count();
            let (Ok(anchor), Ok(head)) = (u32::try_from(anchor), u32::try_from(head)) else {
                break;
            };
            let start = index.saturating_sub(2);
            matches.push(SearchMatch {
                line: index + 1,
                text: line.trim().into(),
                context_start: start + 1,
                context: lines[start..(index + 3).min(lines.len())]
                    .iter()
                    .map(|line| Arc::from(line.trim_end_matches('\n').trim_end_matches('\r')))
                    .collect(),
                cursor: CursorPosition { anchor, head },
            });
            if matches.len() == limit {
                break;
            }
        }
        offset += line.encode_utf16().count() + usize::from(raw.ends_with('\n'));
    }
    matches
}

#[cfg(test)]
mod tests {
    use super::matching_lines;

    #[test]
    fn matching_rows_preserve_context_and_utf16_positions() {
        let text = "🦀 header\r\n  certificate_sha256 first\r\nnot a match\r\n\tcertificate_sha256 certificate_sha256\r\nlast";
        let matches = matching_lines(text, "certificate_sha256", 10);
        assert_eq!(matches.iter().map(|m| m.line).collect::<Vec<_>>(), [2, 4]);
        assert_eq!(&*matches[0].text, "certificate_sha256 first");
        assert_eq!(&*matches[1].text, "certificate_sha256 certificate_sha256");
        assert_eq!(matches[0].context_start, 1);
        assert_eq!(&*matches[0].context[2], "not a match");
        assert_eq!(
            matches[0].cursor.anchor,
            "🦀 header\n  ".encode_utf16().count() as u32
        );
        assert_eq!(matching_lines(text, "certificate_sha256", 1).len(), 1);
        assert!(matching_lines(text, "certificate_sha256", 0).is_empty());
        assert!(matching_lines(text, "", 10).is_empty());
    }
}
