mod ui;

use embrace_notes::infrastructure::filesystem::Notebook;

fn main() -> std::io::Result<()> {
    let notebook = match std::env::args_os().nth(1) {
        Some(root) => Notebook::open(root.as_ref())?,
        None => Notebook::open_default()?,
    };
    ratatui::run(|terminal| ui::editor::run(terminal, notebook))
}
