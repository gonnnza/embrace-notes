mod ui;

fn main() -> std::io::Result<()> {
    ratatui::run(ui::editor::run)
}
