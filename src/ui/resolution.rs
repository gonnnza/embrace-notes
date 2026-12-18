use std::io;

use crossterm::event::{self, Event, KeyCode, KeyEventKind};
use ratatui::DefaultTerminal;
use ratatui::widgets::{Block, Paragraph, Wrap};

pub(super) fn confirm_recovery(terminal: &mut DefaultTerminal) -> io::Result<bool> {
    loop {
        terminal.draw(|frame| {
            frame.render_widget(Paragraph::new(
                "Se interrumpió una integración. Se comprobarán todas las rutas antes de continuar.\n\
                Si hay cambios inesperados se detendrá la recuperación.\n\ns verificar y continuar · Esc cancelar"
            ).block(Block::bordered().title(" Recuperación ")).wrap(Wrap { trim: false }), frame.area());
        })?;
        if let Event::Key(key) = event::read()?
            && key.kind == KeyEventKind::Press
        {
            match key.code {
                KeyCode::Char('s') => return Ok(true),
                KeyCode::Esc => return Ok(false),
                _ => (),
            }
        }
    }
}
