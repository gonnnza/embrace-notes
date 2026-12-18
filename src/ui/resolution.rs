use std::io;

use crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
use embrace_notes::application::sync::Conflict;
use embrace_notes::infrastructure::filesystem::Notebook;
use ratatui::DefaultTerminal;
use ratatui::layout::{Constraint, Layout};
use ratatui::widgets::{Block, Paragraph, Wrap};
use ratatui_textarea::{TextArea, WrapMode};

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

enum Choice {
    Deleted,
    Edit(Box<TextArea<'static>>),
}

impl Choice {
    fn from_text(text: Option<&str>) -> Self {
        let Some(text) = text else {
            return Self::Deleted;
        };
        let mut area = TextArea::new(
            text.replace("\r\n", "\n")
                .split('\n')
                .map(str::to_owned)
                .collect(),
        );
        area.set_wrap_mode(WrapMode::Word);
        area.set_block(Block::bordered().title(" Resolución · podés editar el texto "));
        Self::Edit(Box::new(area))
    }
}

pub(super) fn run(terminal: &mut DefaultTerminal, notebook: &Notebook) -> io::Result<bool> {
    let conflicts = notebook.conflicts()?;
    let mut choices = Vec::new();
    for (i, conflict) in conflicts.iter().enumerate() {
        let Some(choice) = compare(terminal, conflict, i + 1, conflicts.len())? else {
            return Ok(false);
        };
        let text = match choice {
            Choice::Deleted => None,
            Choice::Edit(area) => Some(area.lines().join("\n")),
        };
        choices.push((conflict.path.clone(), text));
    }
    loop {
        let Err(error) = notebook.resolve(&choices) else {
            return Ok(true);
        };
        // Once the recovery journal is published the candidate is already durable.
        if notebook.sync_status() == embrace_notes::application::sync::SyncStatus::Recovery {
            return Err(error);
        }
        loop {
            terminal.draw(|frame| {
                frame.render_widget(
                    Paragraph::new(format!(
                        "No se pudo guardar: {error}\nLas elecciones siguen en memoria.\n\
                    Ctrl+G reintentar · Esc cancelar sin resolver"
                    ))
                    .block(Block::bordered().title(" Resolución pendiente "))
                    .wrap(Wrap { trim: false }),
                    frame.area(),
                );
            })?;
            if let Event::Key(key) = event::read()?
                && key.kind == KeyEventKind::Press
            {
                match (key.code, key.modifiers) {
                    (KeyCode::Char('g'), KeyModifiers::CONTROL) => break,
                    (KeyCode::Esc, _) => return Ok(false),
                    _ => (),
                }
            }
        }
    }
}

fn compare(
    terminal: &mut DefaultTerminal,
    conflict: &Conflict,
    number: usize,
    total: usize,
) -> io::Result<Option<Choice>> {
    let mut scroll = 0_u16;
    let mut choice = None;
    let local = conflict.local.as_deref();
    let remote = conflict.remote.as_deref();
    loop {
        terminal.draw(|frame| {
            let [title, content, footer] = Layout::vertical([
                Constraint::Length(2),
                Constraint::Min(1),
                Constraint::Length(3),
            ])
            .areas(frame.area());
            frame.render_widget(
                Paragraph::new(format!(
                    "Conflicto {number}/{total} · {}",
                    conflict.path.display()
                )),
                title,
            );
            let help = match &choice {
                None => {
                    let [left, right] =
                        Layout::horizontal([Constraint::Percentage(50); 2]).areas(content);
                    for (region, label, text) in
                        [(left, " Local ", local), (right, " Remota ", remote)]
                    {
                        frame.render_widget(
                            Paragraph::new(text.unwrap_or("(nota eliminada)"))
                                .block(Block::bordered().title(label))
                                .wrap(Wrap { trim: false })
                                .scroll((scroll, 0)),
                            region,
                        );
                    }
                    "↑ ↓ desplazar · l local · r remota · b combinar y editar · Esc cancelar todo"
                }
                Some(selection) => {
                    match selection {
                        Choice::Deleted => frame.render_widget(
                            Paragraph::new("La resolución eliminará esta nota."),
                            content,
                        ),
                        Choice::Edit(area) => frame.render_widget(area.as_ref(), content),
                    }
                    if number == total {
                        "Ctrl+G guardar todas las resoluciones · Esc volver a comparar"
                    } else {
                        "F2 siguiente (sin guardar) · Esc volver a comparar"
                    }
                }
            };
            frame.render_widget(Paragraph::new(help).wrap(Wrap { trim: false }), footer);
        })?;
        let input = event::read()?;
        if let Event::Paste(text) = input {
            if let Some(Choice::Edit(area)) = &mut choice {
                area.insert_str(text);
            }
            continue;
        }
        let Event::Key(key) = input else { continue };
        if key.kind == KeyEventKind::Release {
            continue;
        }
        if let Some(selection) = &mut choice {
            match (key.code, key.modifiers) {
                (KeyCode::Esc, _) => choice = None,
                (KeyCode::Char('g'), KeyModifiers::CONTROL)
                    if number == total && key.kind == KeyEventKind::Press =>
                {
                    return Ok(choice);
                }
                (KeyCode::F(2), _) if number < total && key.kind == KeyEventKind::Press => {
                    return Ok(choice);
                }
                (KeyCode::Char('s' | 'g'), KeyModifiers::CONTROL) => (),
                _ => {
                    if let Choice::Edit(area) = selection {
                        area.input(key);
                    }
                }
            }
        } else if key.modifiers.is_empty() {
            match key.code {
                KeyCode::Esc => return Ok(None),
                KeyCode::Up => scroll = scroll.saturating_sub(1),
                KeyCode::Down => scroll = scroll.saturating_add(1),
                KeyCode::Char('l') => choice = Some(Choice::from_text(local)),
                KeyCode::Char('r') => choice = Some(Choice::from_text(remote)),
                KeyCode::Char('b') => {
                    let text = [local, remote]
                        .into_iter()
                        .flatten()
                        .collect::<Vec<_>>()
                        .join("\n");
                    choice = Some(Choice::from_text(Some(&text)));
                }
                _ => (),
            }
        }
    }
}
