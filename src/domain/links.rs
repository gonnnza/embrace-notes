use std::ops::Range;
use std::path::{Component, Path, PathBuf};

use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, percent_decode_str, utf8_percent_encode};
use pulldown_cmark::{CowStr, Event, LinkType, Parser, Tag, TagEnd};

const PATH_ESCAPE: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'/')
    .remove(b'.')
    .remove(b'-')
    .remove(b'_')
    .remove(b'~');
const INVALID_LINK_SPAN: &str = "No se pudo identificar la ruta de un enlace Markdown";

/// Both paths are relative to the notebook root, not to the current browser folder.
pub fn markdown_link(source: &Path, target: &Path) -> Option<String> {
    let label = target
        .file_stem()?
        .to_str()?
        .replace('[', "\\[")
        .replace(']', "\\]");
    Some(format!("[{label}]({})", relative_url(source, target)?))
}

fn relative_url(source: &Path, target: &Path) -> Option<String> {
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
    Some(utf8_percent_encode(relative.to_str()?, PATH_ESCAPE).to_string())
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

/// Match actual Markdown links, including references, rather than mentions or images.
pub fn links_to(text: &str, source: &Path, target: &Path) -> bool {
    Parser::new(text).any(|event| {
        matches!(event, Event::Start(Tag::Link { dest_url, .. })
            if resolve_link(source, &dest_url).as_deref() == Some(target))
    })
}

/// Resolve every local Markdown link once, in path order.
pub fn link_targets(text: &str, source: &Path) -> Vec<PathBuf> {
    let mut targets = std::collections::BTreeSet::new();
    for event in Parser::new(text) {
        if let Event::Start(Tag::Link { dest_url, .. }) = event
            && let Some(target) = resolve_link(source, &dest_url)
        {
            targets.insert(target);
        }
    }
    targets.into_iter().collect()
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

/// Rebase local Markdown destinations without changing labels, titles or surrounding bytes.
pub fn rewrite_folder_links(
    text: &str,
    source: &Path,
    old_folder: &Path,
    new_folder: &Path,
) -> Result<Option<String>, &'static str> {
    let relocated = |path: &Path| match path.strip_prefix(old_folder) {
        Ok(suffix) if suffix.as_os_str().is_empty() => new_folder.to_path_buf(),
        Ok(suffix) => new_folder.join(suffix),
        Err(_) => path.to_path_buf(),
    };
    let new_source = relocated(source);
    let mut edits = Vec::new();
    let mut plan = |url: &str, range: Option<Range<usize>>| -> Result<(), &'static str> {
        let Some(target) = resolve_link(source, url) else {
            return Ok(());
        };
        let target = relocated(&target);
        if resolve_link(&new_source, url).as_ref() == Some(&target) {
            return Ok(());
        }
        let range = range.ok_or(INVALID_LINK_SPAN)?;
        let mut path = relative_url(&new_source, &target).ok_or(INVALID_LINK_SPAN)?;
        if let Some(start) = url.find(['?', '#']) {
            const SUFFIX_ESCAPE: &AsciiSet = &percent_encoding::CONTROLS
                .add(b' ')
                .add(b'(')
                .add(b')')
                .add(b'<')
                .add(b'>')
                .add(b'\\');
            let suffix = utf8_percent_encode(&url[start..], SUFFIX_ESCAPE).to_string();
            path.push_str(&suffix.replace('&', "&amp;"));
        }
        edits.push((range, path));
        Ok(())
    };

    let parser = Parser::new(text);
    for (_, definition) in parser.reference_definitions().iter() {
        if let Some(range) = borrowed_range(text, &definition.dest, &definition.span) {
            plan(&definition.dest, Some(range))?;
            continue;
        }
        let raw = &text[definition.span.clone()];
        // The parser has already validated the definition. Skip escaped label characters.
        let mut bytes = raw.bytes().enumerate();
        let mut destination = None;
        while let Some((i, byte)) = bytes.next() {
            if byte == b'\\' {
                bytes.next();
            } else if byte == b']' && raw.as_bytes().get(i + 1) == Some(&b':') {
                let start = definition.span.start + i + 2;
                destination = destination_range(text, start..definition.span.end, &definition.dest);
                break;
            }
        }
        plan(&definition.dest, destination)?;
    }

    let mut inline = Vec::<(CowStr<'_>, Range<usize>, usize)>::new();
    for (event, span) in parser.into_offset_iter() {
        if event == Event::End(TagEnd::Link)
            && inline.last().is_some_and(|(_, range, _)| *range == span)
        {
            let (url, range, label_end) = inline.pop().unwrap();
            let destination = borrowed_range(text, &url, &range).or_else(|| {
                text[label_end..range.end].find("](").and_then(|offset| {
                    destination_range(text, label_end + offset + 2..range.end, &url)
                })
            });
            plan(&url, destination)?;
            continue;
        }
        if let Some((_, range, label_end)) = inline.last_mut()
            && span.end < range.end
        {
            *label_end = (*label_end).max(span.end);
        }
        if let Event::Start(Tag::Link {
            link_type: LinkType::Inline,
            dest_url,
            ..
        }) = event
        {
            let start = span.start + 1;
            inline.push((dest_url, span, start));
        }
    }
    if edits.is_empty() {
        return Ok(None);
    }
    edits.sort_unstable_by_key(|(range, _)| range.start);
    if edits.windows(2).any(|pair| pair[0].0.end > pair[1].0.start) {
        return Err(INVALID_LINK_SPAN);
    }
    let mut updated = text.to_owned();
    for (range, replacement) in edits.into_iter().rev() {
        updated.replace_range(range, &replacement);
    }
    Ok(Some(updated))
}

fn borrowed_range(text: &str, url: &CowStr<'_>, span: &Range<usize>) -> Option<Range<usize>> {
    // Pulldown borrows unescaped destinations directly from the input.
    let CowStr::Borrowed(url) = url else {
        return None;
    };
    let start = (url.as_ptr() as usize).checked_sub(text.as_ptr() as usize)?;
    let end = start.checked_add(url.len())?;
    (span.start <= start && end <= span.end).then_some(start..end)
}

fn destination_range(text: &str, span: Range<usize>, url: &str) -> Option<Range<usize>> {
    let bytes = text.as_bytes();
    let mut start = span.start;
    let mut line_prefix = false;
    while start < span.end {
        match bytes[start] {
            b'\r' | b'\n' => line_prefix = true,
            b'>' if line_prefix => (),
            b' ' | b'\t' => (),
            _ => break,
        }
        start += 1
    }
    let angled = bytes.get(start) == Some(&b'<');
    start += usize::from(angled);
    let mut nesting = 0;
    let mut i = start;
    while i < span.end {
        match bytes[i] {
            b'\\' if bytes.get(i + 1).is_some_and(u8::is_ascii_punctuation) => i += 1,
            b'>' if angled => break,
            b'(' if !angled => nesting += 1,
            b')' if !angled && nesting == 0 => break,
            b')' if !angled => nesting -= 1,
            byte if !angled && byte.is_ascii_whitespace() => break,
            _ => (),
        }
        i += 1;
    }
    if i <= start {
        return None;
    }
    let raw = &text[start..i];
    let probe = if angled {
        format!("[x](<{raw}>)")
    } else {
        format!("[x]({raw})")
    };
    Parser::new(&probe)
        .any(|event| matches!(event, Event::Start(Tag::Link { dest_url, .. }) if &*dest_url == url))
        .then_some(start..i)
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

    #[test]
    fn rewriting_changes_destinations_but_preserves_markdown_and_line_endings() {
        let original = concat!(
            "[**Á** ![icon](icon.png)](<work/A (1).md#today> \"title\")\r\n",
            "[nested [label]](work/B.md?mode=1&x=2#section)\r\n",
            "[](work/B.md) [escape\\]](work/B.md)\r\n",
            "`[code](work/B.md)` ![image](work/B.md) [web](https://example.org/work/B.md)\r\n",
            "[via reference][ref]\r\n\r\n",
            "[ref]: <work/B.md> 'unchanged title'\r\n",
        );
        let rewritten = rewrite_folder_links(
            original,
            Path::new("Root.md"),
            Path::new("work"),
            Path::new("New folder"),
        )
        .unwrap()
        .unwrap();
        assert_eq!(
            rewritten,
            concat!(
                "[**Á** ![icon](icon.png)](<New%20folder/A%20%281%29.md#today> \"title\")\r\n",
                "[nested [label]](New%20folder/B.md?mode=1&amp;x=2#section)\r\n",
                "[](New%20folder/B.md) [escape\\]](New%20folder/B.md)\r\n",
                "`[code](work/B.md)` ![image](work/B.md) [web](https://example.org/work/B.md)\r\n",
                "[via reference][ref]\r\n\r\n",
                "[ref]: <New%20folder/B.md> 'unchanged title'\r\n",
            )
        );
    }

    #[test]
    fn rewriting_escaped_destinations_in_block_quotes_preserves_the_prefix() {
        let original = "> [a](\n> work/A\\(1\\).md)\n>\n> [ref]:\n> <work/A&amp;B.md>\n";
        let rewritten = rewrite_folder_links(
            original,
            Path::new("Root.md"),
            Path::new("work"),
            Path::new("new"),
        )
        .unwrap()
        .unwrap();
        assert_eq!(
            rewritten,
            "> [a](\n> new/A%281%29.md)\n>\n> [ref]:\n> <new/A%26B.md>\n"
        );
    }
}
