mod ui;

use embrace_notes::infrastructure::filesystem::Notebook;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let root = match std::env::args_os().nth(1) {
        Some(root) => std::fs::canonicalize(root)?,
        None => Notebook::default_root()?,
    };
    if !root.is_dir() {
        return Err(std::io::Error::other("Se esperaba una carpeta de notas").into());
    }
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_inner_size([1180., 780.])
            .with_min_inner_size([780., 560.]),
        ..Default::default()
    };
    eframe::run_native(
        "Embrace Notes",
        options,
        Box::new(move |cc| Ok(Box::new(ui::App::new(&cc.egui_ctx, root)?))),
    )?;
    Ok(())
}
