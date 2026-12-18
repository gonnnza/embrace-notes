use std::path::PathBuf;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SearchField {
    Title,
    Content,
}

#[derive(Debug)]
pub struct SearchHit {
    pub path: PathBuf,
    /// Zero-based line number and a display excerpt for content matches.
    pub line: Option<(usize, String)>,
}

#[derive(Default)]
pub struct SearchResults {
    pub hits: Vec<SearchHit>,
    pub skipped: usize,
}

pub struct Query {
    field: SearchField,
    needle: String,
}

impl Query {
    pub fn new(field: SearchField, text: &str) -> Option<Self> {
        let needle = text.trim().to_lowercase();
        (!needle.is_empty()).then_some(Self { field, needle })
    }

    pub fn field(&self) -> SearchField {
        self.field
    }

    pub fn matches_title(&self, name: &str) -> bool {
        name.strip_suffix(".md")
            .is_some_and(|title| title.to_lowercase().contains(&self.needle))
    }

    pub fn matching_lines<'a>(
        &'a self,
        text: &'a str,
    ) -> impl Iterator<Item = (usize, String)> + 'a {
        text.lines().enumerate().filter_map(|(number, line)| {
            let lower = line.to_lowercase();
            let offset = lower.find(&self.needle)?;
            let start = lower[..offset].chars().count().saturating_sub(28);
            let excerpt: String = line
                .chars()
                .skip(start)
                .take(100)
                .map(|c| if c.is_control() { ' ' } else { c })
                .collect();
            Some((number, excerpt))
        })
    }
}
