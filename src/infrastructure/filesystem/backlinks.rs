use std::io;
use std::path::{Path, PathBuf};

use super::Notebook;

impl Notebook {
    /// Read resolved incoming links from the shared index, refreshed before querying.
    pub fn backlinks(&self, target: &Path) -> io::Result<Vec<PathBuf>> {
        self.refresh_index()?;
        Ok(self.index.borrow().backlinks(target))
    }
}
