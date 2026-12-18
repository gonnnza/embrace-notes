use crate::application::editing::CheckpointStore;

pub struct MemoryCheckpoint(Vec<String>);

impl MemoryCheckpoint {
    pub fn new(lines: Vec<String>) -> Self {
        Self(lines)
    }
}

impl CheckpointStore for MemoryCheckpoint {
    fn lines(&self) -> &[String] {
        &self.0
    }

    fn replace(&mut self, draft: &[String]) -> std::io::Result<()> {
        self.0.clear();
        self.0.extend_from_slice(draft);
        Ok(())
    }
}
