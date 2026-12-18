use std::io::{self, stdout};

use crossterm::event::{self, DisableBracketedPaste, EnableBracketedPaste, Event, KeyCode};
use crossterm::event::{KeyEvent, KeyEventKind, KeyModifiers};
use crossterm::execute;
use embrace_notes::application::editing::{
    CheckpointStore, EditorCommand, EditorOutcome, EditorSession,
};
use embrace_notes::infrastructure::filesystem::Notebook;
use ratatui::layout::{Constraint, Layout};
use ratatui::style::{Color, Style};
use ratatui::widgets::{Block, List, ListState, Paragraph, Wrap};
use ratatui::{DefaultTerminal, Frame};
use ratatui_textarea::{TextArea, WrapMode};

pub fn run(terminal: &mut DefaultTerminal, notebook: Notebook) -> io::Result<()> {
    let _paste = BracketedPaste::enable()?;
    let mut names = notebook.list()?;
    let mut selection = ListState::default().with_selected(Some(0));
    let mut title: Option<String> = None;
    let mut notice = String::new();

    loop {
        terminal.draw(|frame| {
            let [list, footer] =
                Layout::vertical([Constraint::Min(1), Constraint::Length(4)]).areas(frame.area());
            let notes = List::new(names.iter().map(String::as_str))
                .block(Block::bordered().title(" Embrace Notes · Notas locales "))
                .highlight_style(Style::default().fg(Color::Cyan))
                .highlight_symbol("› ");
            frame.render_stateful_widget(notes, list, &mut selection);
            let help = match &title {
                Some(text) => format!("Nueva nota: {text}▏\nEnter crear · Esc cancelar"),
                None => "n nueva · ↑ ↓ elegir · Enter abrir · Esc salir".to_owned(),
            };
            frame.render_widget(
                Paragraph::new(format!("{help}\n{notice}")).wrap(Wrap { trim: false }),
                footer,
            );
        })?;
        let Event::Key(key) = event::read()? else {
            continue;
        };
        if key.kind == KeyEventKind::Release
            || key
                .modifiers
                .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
        {
            continue;
        }
        notice.clear();
        let name = if let Some(input) = &mut title {
            match key.code {
                KeyCode::Esc => {
                    title = None;
                    continue;
                }
                KeyCode::Backspace => {
                    input.pop();
                    continue;
                }
                KeyCode::Char(c) => {
                    input.push(c);
                    continue;
                }
                KeyCode::Enter => {
                    let name = input.trim();
                    if name.ends_with(".md") {
                        name.to_owned()
                    } else {
                        format!("{name}.md")
                    }
                }
                _ => continue,
            }
        } else {
            match key.code {
                KeyCode::Esc => return Ok(()),
                KeyCode::Char('n') => {
                    title = Some(String::new());
                    continue;
                }
                KeyCode::Up => {
                    selection.select_previous();
                    continue;
                }
                KeyCode::Down => {
                    selection.select_next();
                    continue;
                }
                KeyCode::Enter if !names.is_empty() => {
                    names[selection.selected().unwrap_or(0).min(names.len() - 1)].clone()
                }
                _ => continue,
            }
        };
        match notebook.note(&name, title.is_some()) {
            Ok(file) => {
                title = None;
                let mut editor = NoteEditor::new(EditorSession::new(file));
                editor
                    .editor
                    .set_block(Block::bordered().title(format!(" {name} ")));
                loop {
                    terminal.draw(|frame| editor.render(frame))?;
                    if editor.handle(event::read()?) {
                        break;
                    }
                }
                names = notebook.list()?;
                selection.select(Some(names.iter().position(|n| n == &name).unwrap_or(0)));
            }
            Err(error) => notice = error.to_string(),
        }
    }
}

struct BracketedPaste;

impl BracketedPaste {
    fn enable() -> io::Result<Self> {
        execute!(stdout(), EnableBracketedPaste)?;
        Ok(Self)
    }
}

impl Drop for BracketedPaste {
    fn drop(&mut self) {
        let _ = execute!(stdout(), DisableBracketedPaste);
    }
}

struct NoteEditor<S> {
    editor: TextArea<'static>,
    session: EditorSession<S>,
    notice: String,
}

impl<S: CheckpointStore> NoteEditor<S> {
    fn new(session: EditorSession<S>) -> Self {
        let mut editor = TextArea::new(session.checkpoint().to_vec());
        editor.set_wrap_mode(WrapMode::Word);
        Self {
            session,
            editor,
            notice: String::new(),
        }
    }

    fn is_dirty(&self) -> bool {
        self.session.is_dirty(self.editor.lines())
    }

    fn handle(&mut self, event: Event) -> bool {
        match event {
            Event::Key(key) if key.kind != KeyEventKind::Release => self.handle_key(key),
            Event::Paste(text) if !self.session.confirming_exit() => {
                self.notice.clear();
                self.editor.insert_str(text);
                false
            }
            _ => false,
        }
    }

    fn handle_key(&mut self, key: KeyEvent) -> bool {
        if self.session.confirming_exit() {
            if key.kind == KeyEventKind::Press && key.modifiers.is_empty() {
                let command = match key.code {
                    KeyCode::Char('d') => Some(EditorCommand::DiscardAndExit),
                    KeyCode::Esc => Some(EditorCommand::ResumeEditing),
                    _ => None,
                };
                if let Some(command) = command {
                    return self.dispatch(command);
                }
            }
            return false;
        }

        match (key.code, key.modifiers) {
            (KeyCode::Char('g'), KeyModifiers::CONTROL) => {
                if key.kind == KeyEventKind::Press {
                    return self.dispatch(EditorCommand::CaptureCheckpoint);
                }
            }
            (KeyCode::Char('s'), KeyModifiers::CONTROL) => {
                self.notice = "Ctrl+S no guarda. Usá Ctrl+G.".into();
            }
            (KeyCode::Esc, KeyModifiers::NONE) => {
                if key.kind == KeyEventKind::Press {
                    return self.dispatch(EditorCommand::RequestExit);
                }
            }
            _ => {
                if self.editor.input(key) {
                    self.notice.clear();
                }
            }
        }
        false
    }

    fn dispatch(&mut self, command: EditorCommand) -> bool {
        match self.session.handle(command, self.editor.lines()) {
            EditorOutcome::CheckpointCaptured => {
                self.notice = "Guardada localmente.".into();
                false
            }
            EditorOutcome::SaveFailed(error) => {
                self.notice = format!("No se pudo guardar: {error}");
                false
            }
            EditorOutcome::Exit => true,
            EditorOutcome::Stay => false,
        }
    }

    fn render(&self, frame: &mut Frame) {
        let [editor, status] =
            Layout::vertical([Constraint::Min(1), Constraint::Length(4)]).areas(frame.area());
        frame.render_widget(&self.editor, editor);

        let message = if self.session.confirming_exit() {
            "Cambios sin guardar: Esc vuelve al editor · d descarta y vuelve a la lista".to_owned()
        } else {
            let state = if self.is_dirty() {
                "Borrador modificado"
            } else {
                "Sin cambios en el borrador"
            };
            format!(
                "{state} · Ctrl+G guardar · Esc volver a la lista\n{}",
                self.notice
            )
        };
        frame.render_widget(Paragraph::new(message).wrap(Wrap { trim: false }), status);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use embrace_notes::infrastructure::memory_checkpoint::MemoryCheckpoint;

    fn preview() -> NoteEditor<MemoryCheckpoint> {
        NoteEditor::new(EditorSession::new(MemoryCheckpoint::new(vec![
            String::new(),
        ])))
    }

    fn key(code: KeyCode, modifiers: KeyModifiers) -> Event {
        Event::Key(KeyEvent::new(code, modifiers))
    }

    #[test]
    fn create_save_reopen_and_edit_markdown() {
        let folder = tempfile::tempdir().unwrap();
        let notebook = Notebook::open(folder.path()).unwrap();
        let path = folder.path().join("Ideas.md");
        let mut editor =
            NoteEditor::new(EditorSession::new(notebook.note("Ideas.md", true).unwrap()));
        editor.handle(Event::Paste("¡Hola!\nSegunda línea\n".into()));
        editor.handle(key(KeyCode::Char('s'), KeyModifiers::CONTROL));
        assert!(!path.exists());
        editor.handle(key(KeyCode::Char('g'), KeyModifiers::CONTROL));
        assert_eq!(notebook.list().unwrap(), ["Ideas.md"]);
        let mut reopened = NoteEditor::new(EditorSession::new(
            notebook.note("Ideas.md", false).unwrap(),
        ));
        assert_eq!(reopened.editor.lines(), ["¡Hola!", "Segunda línea", ""]);
        reopened.handle(key(KeyCode::Char('X'), KeyModifiers::NONE));
        reopened.handle(key(KeyCode::Char('g'), KeyModifiers::CONTROL));
        assert_eq!(
            std::fs::read_to_string(path).unwrap(),
            "X¡Hola!\nSegunda línea\n"
        );
    }

    #[test]
    fn concurrent_change_preserves_the_file_and_the_unsaved_draft() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("note.md");
        std::fs::write(&path, "Original").unwrap();
        let notebook = Notebook::open(folder.path()).unwrap();
        let mut editor =
            NoteEditor::new(EditorSession::new(notebook.note("note.md", false).unwrap()));
        editor.handle(Event::Paste("Draft ".into()));
        std::fs::write(&path, "External").unwrap();
        editor.handle(key(KeyCode::Char('g'), KeyModifiers::CONTROL));
        assert!(editor.is_dirty());
        assert!(!editor.notice.is_empty());
        assert_eq!(editor.editor.lines(), ["Draft Original"]);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "External");
        editor.handle(key(KeyCode::Esc, KeyModifiers::NONE));
        assert!(editor.handle(key(KeyCode::Char('d'), KeyModifiers::NONE)));
        assert_eq!(std::fs::read_to_string(path).unwrap(), "External");
    }

    #[test]
    fn new_notes_cannot_escape_the_folder_or_overwrite_a_name_taken_later() {
        let folder = tempfile::tempdir().unwrap();
        let notebook = Notebook::open(folder.path()).unwrap();
        assert!(notebook.note("../outside.md", true).is_err());
        let mut note = notebook.note("Ideas.md", true).unwrap();
        let path = folder.path().join("Ideas.md");
        std::fs::write(&path, "Other").unwrap();
        assert!(notebook.note("Ideas.md", true).is_err());
        assert!(note.replace(&["Draft".into()]).is_err());
        assert_eq!(std::fs::read_to_string(path).unwrap(), "Other");
    }

    #[test]
    fn only_ctrl_g_updates_the_in_memory_checkpoint() {
        let mut preview = preview();
        preview.handle(Event::Paste("¡Hola!\nOtra línea".into()));
        assert!(preview.is_dirty());

        preview.handle(key(KeyCode::Char('s'), KeyModifiers::CONTROL));
        assert!(preview.is_dirty());
        assert_eq!(preview.session.checkpoint(), [""]);

        preview.handle(key(KeyCode::Char('g'), KeyModifiers::CONTROL));
        assert!(!preview.is_dirty());
        assert_eq!(preview.session.checkpoint(), ["¡Hola!", "Otra línea"]);
    }

    #[test]
    fn returning_from_exit_keeps_the_draft_without_saving() {
        let mut preview = preview();
        preview.handle(Event::Paste("Borrador".into()));
        assert!(!preview.handle(key(KeyCode::Esc, KeyModifiers::NONE)));
        assert!(preview.session.confirming_exit());
        assert!(!preview.handle(key(KeyCode::Char('g'), KeyModifiers::CONTROL)));
        assert!(!preview.handle(key(KeyCode::Esc, KeyModifiers::NONE)));
        assert!(!preview.session.confirming_exit());
        assert_eq!(preview.editor.lines(), ["Borrador"]);
        assert_eq!(preview.session.checkpoint(), [""]);
    }

    #[test]
    fn discarding_exits_without_updating_the_checkpoint() {
        let mut preview = preview();
        preview.handle(Event::Paste("Borrador".into()));
        preview.handle(key(KeyCode::Esc, KeyModifiers::NONE));
        assert!(preview.handle(key(KeyCode::Char('d'), KeyModifiers::NONE)));
        assert_eq!(preview.session.checkpoint(), [""]);
    }
}
