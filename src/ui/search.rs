use std::io;
use std::path::PathBuf;

use crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
use embrace_notes::application::search::{Query, SearchField, SearchResults};
use embrace_notes::infrastructure::filesystem::Notebook;
use ratatui::DefaultTerminal;
use ratatui::layout::{Constraint, Layout};
use ratatui::style::{Color, Style};
use ratatui::widgets::{Block, List, ListState, Paragraph, Wrap};

pub(super) fn run(
    terminal: &mut DefaultTerminal,
    notebook: &Notebook,
    field: SearchField,
) -> io::Result<()> {
    search(terminal, notebook, Some(field)).map(|_| ())
}

pub(super) fn choose_link(
    terminal: &mut DefaultTerminal,
    notebook: &Notebook,
) -> io::Result<Option<PathBuf>> {
    search(terminal, notebook, None)
}

fn search(
    terminal: &mut DefaultTerminal,
    notebook: &Notebook,
    mode: Option<SearchField>,
) -> io::Result<Option<PathBuf>> {
    let (label, action, field) = match mode {
        Some(SearchField::Title) => ("Buscar por título", "abrir", SearchField::Title),
        Some(SearchField::Content) => ("Buscar en el contenido", "abrir", SearchField::Content),
        None => ("Enlazar nota por título", "enlazar", SearchField::Title),
    };
    let mut input = String::new();
    let mut results: Option<SearchResults> = None;
    let mut selection = ListState::default();
    let mut error = String::new();
    loop {
        terminal.draw(|frame| {
            let [prompt, body, footer] = Layout::vertical([
                Constraint::Length(3),
                Constraint::Min(1),
                Constraint::Length(3),
            ])
            .areas(frame.area());
            frame.render_widget(
                Paragraph::new(format!("{input}▏"))
                    .block(Block::bordered().title(format!(" {label} · Todas las carpetas "))),
                prompt,
            );
            let mut status = "Enter buscar · Esc volver".to_owned();
            if let Some(found) = &results {
                if found.hits.is_empty() {
                    frame.render_widget(Paragraph::new("Sin resultados"), body);
                } else {
                    let rows = found.hits.iter().map(|hit| match &hit.line {
                        Some((number, text)) => {
                            format!("{}:{}  {text}", hit.path.display(), number + 1)
                        }
                        None => hit.path.display().to_string(),
                    });
                    let list = List::new(rows)
                        .highlight_symbol("› ")
                        .highlight_style(Style::default().fg(Color::Cyan));
                    frame.render_stateful_widget(list, body, &mut selection);
                    status = format!(
                        "{} resultados · ↑ ↓ elegir · Enter {action} · Esc volver",
                        found.hits.len()
                    );
                }
                if found.skipped > 0 {
                    status.push_str(&format!(
                        "\nArchivos o carpetas sin leer: {}",
                        found.skipped
                    ));
                }
            }
            if !error.is_empty() {
                status = format!("{error}\nEnter volver a buscar · Esc volver");
            }
            frame.render_widget(Paragraph::new(status).wrap(Wrap { trim: false }), footer);
        })?;
        match event::read()? {
            Event::Paste(text) => input.extend(text.chars().filter(|c| !c.is_control())),
            Event::Key(key)
                if key.kind != KeyEventKind::Release
                    && !key
                        .modifiers
                        .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) =>
            {
                match key.code {
                    KeyCode::Esc => return Ok(None),
                    KeyCode::Char(c) => input.push(c),
                    KeyCode::Backspace => {
                        input.pop();
                    }
                    KeyCode::Up => {
                        selection.select_previous();
                        continue;
                    }
                    KeyCode::Down => {
                        selection.select_next();
                        continue;
                    }
                    KeyCode::Enter if key.kind == KeyEventKind::Press => {
                        let Some(query) = Query::new(field, &input) else {
                            error = "Escribí un texto para buscar.".into();
                            continue;
                        };
                        error.clear();
                        let index = selection.selected().unwrap_or(0);
                        if let Some(hit) = results.as_ref().and_then(|r| r.hits.get(index)) {
                            if mode.is_none() {
                                return Ok(Some(hit.path.clone()));
                            }
                            match notebook.open_result(hit) {
                                Ok(file) => {
                                    let line = hit.line.as_ref().map_or(0, |(number, _)| *number);
                                    super::editor::edit_note(
                                        terminal, notebook, file, &hit.path, line,
                                    )?;
                                }
                                Err(err) => {
                                    results = None;
                                    error = err.to_string();
                                    continue;
                                }
                            }
                        }
                        match notebook.search(&query) {
                            Ok(found) => {
                                selection
                                    .select(Some(index.min(found.hits.len().saturating_sub(1))));
                                results = Some(found);
                            }
                            Err(err) => {
                                results = None;
                                error = err.to_string();
                            }
                        }
                        continue;
                    }
                    _ => continue,
                }
            }
            _ => continue,
        }
        results = None;
        selection = ListState::default();
        error.clear();
    }
}
