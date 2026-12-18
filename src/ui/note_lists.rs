use std::io;
use std::path::Path;

use crossterm::event::{self, Event, KeyCode, KeyEventKind};
use embrace_notes::infrastructure::filesystem::Notebook;
use ratatui::DefaultTerminal;
use ratatui::layout::{Constraint, Layout};
use ratatui::style::{Color, Style};
use ratatui::widgets::{Block, List, ListState, Paragraph, Wrap};

pub(super) fn confirm_trash(terminal: &mut DefaultTerminal, path: &Path) -> io::Result<bool> {
    loop {
        terminal.draw(|frame| {
            let message = format!(
                "¿Enviar a la papelera?\n{}\n\ns confirmar · Esc cancelar",
                path.display()
            );
            frame.render_widget(
                Paragraph::new(message)
                    .block(Block::bordered().title(" Papelera "))
                    .wrap(Wrap { trim: false }),
                frame.area(),
            );
        })?;
        if let Event::Key(key) = event::read()?
            && key.kind == KeyEventKind::Press
            && key.modifiers.is_empty()
        {
            match key.code {
                KeyCode::Char('s') => return Ok(true),
                KeyCode::Esc | KeyCode::Char('n') => return Ok(false),
                _ => (),
            }
        }
    }
}

pub(super) fn restore(terminal: &mut DefaultTerminal, notebook: &Notebook) -> io::Result<String> {
    let notes = match notebook.trash_entries() {
        Ok(notes) if notes.is_empty() => return Ok("La papelera está vacía.".into()),
        Ok(notes) => notes,
        Err(error) => return Ok(format!("No se pudo abrir la papelera: {error}")),
    };
    let labels = notes
        .iter()
        .map(|note| note.original().display().to_string())
        .collect::<Vec<_>>();
    let Some(index) = choose(terminal, " Papelera · Ruta original ", "restaurar", &labels)? else {
        return Ok(String::new());
    };
    Ok(match notebook.restore_note(&notes[index]) {
        Ok(()) => format!("Restaurada: {}", labels[index]),
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
            "Ruta ocupada. La nota sigue en la papelera.".to_owned()
        }
        Err(error) => format!("No se pudo restaurar: {error}"),
    })
}

pub(super) fn choose(
    terminal: &mut DefaultTerminal,
    heading: &str,
    action: &str,
    items: &[String],
) -> io::Result<Option<usize>> {
    let mut selection = ListState::default().with_selected(Some(0));
    loop {
        terminal.draw(|frame| {
            let [body, footer] =
                Layout::vertical([Constraint::Min(1), Constraint::Length(3)]).areas(frame.area());
            let list = List::new(items.iter().map(String::as_str))
                .block(Block::bordered().title(heading))
                .highlight_symbol("› ")
                .highlight_style(Style::default().fg(Color::Cyan));
            frame.render_stateful_widget(list, body, &mut selection);
            let selected = items
                .get(selection.selected().unwrap_or(0))
                .map_or("", String::as_str);
            frame.render_widget(
                Paragraph::new(format!(
                    "↑ ↓ elegir · Enter {action} · Esc volver\n{selected}"
                ))
                .wrap(Wrap { trim: false }),
                footer,
            );
        })?;
        if let Event::Key(key) = event::read()?
            && key.kind != KeyEventKind::Release
        {
            match key.code {
                KeyCode::Up => selection.select_previous(),
                KeyCode::Down => selection.select_next(),
                KeyCode::Esc => return Ok(None),
                KeyCode::Enter if key.kind == KeyEventKind::Press => {
                    return Ok(selection.selected().filter(|&i| i < items.len()));
                }
                _ => (),
            }
        }
    }
}
