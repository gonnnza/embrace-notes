use std::path::{Component, Path, PathBuf};

use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, percent_decode_str, utf8_percent_encode};
use pulldown_cmark::{Event, LinkType, Parser, Tag};

const PATH_ESCAPE: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'/')
    .remove(b'.')
    .remove(b'-')
    .remove(b'_')
    .remove(b'~');

/// Both paths are relative to the notebook root, not to the current browser folder.
pub fn markdown_link(source: &Path, target: &Path) -> Option<String> {
    let parent = source.parent()?;
    let common = parent
        .components()
        .zip(target.parent()?.components())
        .take_while(|(a, b)| a == b)
        .count();
    let mut relative = PathBuf::new();
    for _ in parent.components().skip(common) {
        relative.push("..");
    }
    relative.extend(target.components().skip(common));
    let label = target
        .file_stem()?
        .to_str()?
        .replace('[', "\\[")
        .replace(']', "\\]");
    let path = utf8_percent_encode(relative.to_str()?, PATH_ESCAPE);
    Some(format!("[{label}]({path})"))
}

/// The widget reports character positions, whereas Markdown offsets are bytes.
pub fn link_at(lines: &[String], (row, column): (usize, usize)) -> Option<String> {
    let line = lines.get(row)?;
    let offset = lines[..row].iter().map(|s| s.len() + 1).sum::<usize>()
        + line
            .char_indices()
            .nth(column)
            .map_or(line.len(), |(i, _)| i);
    let text = lines.join("\n");
    let mut previous = None;
    for (event, range) in Parser::new(&text).into_offset_iter() {
        if let Event::Start(Tag::Link {
            link_type: LinkType::Inline,
            dest_url,
            ..
        }) = event
        {
            if range.contains(&offset) {
                return Some(dest_url.into_string());
            }
            // Immediately after insertion the cursor sits just beyond the closing ')'.
            if range.end == offset {
                previous = Some(dest_url.into_string());
            }
        }
    }
    previous
}

/// Normalize relative links without allowing parent traversal past the notebook root.
pub fn resolve_link(source: &Path, destination: &str) -> Option<PathBuf> {
    let path = destination.split(['#', '?']).next()?;
    if path.split('/').next()?.contains(':') {
        return None;
    }
    let decoded = percent_decode_str(path).decode_utf8().ok()?;
    if !decoded.ends_with(".md") || decoded.contains('\\') || decoded.chars().any(char::is_control)
    {
        return None;
    }
    let mut target = source.parent()?.to_path_buf();
    for component in Path::new(decoded.as_ref()).components() {
        match component {
            Component::CurDir => (),
            Component::ParentDir if target.pop() => (),
            Component::Normal(part) if part != ".git" => target.push(part),
            _ => return None,
        }
    }
    Some(target)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_round_trip_between_folders_with_special_characters() {
        let source = Path::new("notes/work/Index.md");
        let target = Path::new("notes/personal/Ideas [día] #1 (50%).md");
        let link = markdown_link(source, target).unwrap();
        assert!(link.contains("(../personal/Ideas%20"));
        let lines = vec!["Inicio".into(), format!("Más: {link}")];
        let destination = link_at(&lines, (1, lines[1].chars().count())).unwrap();
        assert_eq!(resolve_link(source, &destination).unwrap(), target);
    }

    #[test]
    fn cursor_selects_the_right_link_and_ignores_code_and_images() {
        let lines = vec![
            "á [A](a.md)[B](b.md)".into(),
            "`[C](c.md)`".into(),
            "![D](d.md)".into(),
        ];
        assert_eq!(link_at(&lines, (0, 3)).as_deref(), Some("a.md"));
        assert_eq!(link_at(&lines, (0, 11)).as_deref(), Some("b.md"));
        assert_eq!(link_at(&lines, (1, 4)), None);
        assert_eq!(link_at(&lines, (2, 4)), None);
    }

    #[test]
    fn only_local_notes_within_the_root_are_allowed() {
        let source = Path::new("folder/Source.md");
        for url in [
            "../../outside.md",
            "%2e%2e/../outside.md",
            "/outside.md",
            "https://site/Notes.md",
            "../.git/a.md",
            "photo.png",
        ] {
            assert!(resolve_link(source, url).is_none(), "{url}");
        }
        assert_eq!(
            resolve_link(source, "../Ideas.md#section").unwrap(),
            Path::new("Ideas.md")
        );
    }
}
