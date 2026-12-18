mod ui;

use embrace_notes::infrastructure::filesystem::Notebook;

fn main() -> std::io::Result<()> {
    let root = match std::env::args_os().nth(1) {
        Some(root) => std::fs::canonicalize(root)?,
        None => Notebook::default_root()?,
    };
    if !root.is_dir() {
        return Err(std::io::Error::other("Se esperaba una carpeta de notas"));
    }
    ratatui::run(|terminal| {
        ui::setup::run(terminal, &root)?;
        ui::editor::run(terminal, Notebook::open(&root)?)
    })
}
