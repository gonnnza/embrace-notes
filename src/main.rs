mod ui;

use embrace_notes::infrastructure::filesystem::Notebook;

fn main() -> std::io::Result<()> {
    let root = std::env::args_os().nth(1).unwrap_or_else(|| ".".into());
    let notebook = Notebook::open(root.as_ref())?;
    ratatui::run(|terminal| ui::editor::run(terminal, notebook))
}
