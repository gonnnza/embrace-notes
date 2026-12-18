use std::io::{self, stdout};
use std::path::Path;

use crossterm::event::{self, DisableBracketedPaste, EnableBracketedPaste, Event, KeyCode};
use crossterm::event::{KeyEvent, KeyEventKind, KeyModifiers};
use crossterm::execute;
use embrace_notes::application::editing::{
    CheckpointStore, EditorCommand, EditorOutcome, EditorSession,
};
use embrace_notes::application::search::SearchField;
use embrace_notes::application::sync::SyncStatus;
use embrace_notes::domain::links::{link_at, markdown_link, resolve_link};
use embrace_notes::infrastructure::filesystem::{Entry, NoteFile, Notebook};
use ratatui::layout::{Constraint, Layout};
use ratatui::style::{Color, Style};
use ratatui::widgets::{Block, List, ListState, Paragraph, Wrap};
use ratatui::{DefaultTerminal, Frame};
use ratatui_textarea::{CursorMove, TextArea, WrapMode};

fn sync_label(status: SyncStatus) -> &'static str {
    match status {
        SyncStatus::LocalOnly => "Solo local · sin remoto embrace",
        SyncStatus::Ready => "Remoto configurado · sin envíos registrados",
        SyncStatus::Sending => "Guardado local · enviando…",
        SyncStatus::Synced => "Cambios guardados sincronizados",
        SyncStatus::Pending => "Envío pendiente · revisá la conexión y el remoto",
        SyncStatus::Rejected => "Envío pendiente · revisá los cambios remotos",
        SyncStatus::AccessDenied => "Envío pendiente · revisá el acceso SSH",
        SyncStatus::QueueError => {
            "Solo local · no se pudo registrar el envío, revisá el repositorio"
        }
    }
}

fn next_event(status: SyncStatus) -> io::Result<Option<Event>> {
    if status == SyncStatus::Sending && !event::poll(std::time::Duration::from_millis(150))? {
        return Ok(None);
    }
    event::read().map(Some)
}

pub fn run(terminal: &mut DefaultTerminal, mut notebook: Notebook) -> io::Result<()> {
    let _paste = BracketedPaste::enable()?;
    let github = notebook.linked_account();
    let mut entries = notebook.list()?;
    let mut selection = ListState::default().with_selected(Some(0));
    let mut title: Option<String> = None;
    let mut notice = String::new();

    loop {
        let status = notebook.sync_status();
        terminal.draw(|frame| {
            let [list, footer] =
                Layout::vertical([Constraint::Min(1), Constraint::Length(4)]).areas(frame.area());
            let mut block = Block::bordered().title(format!(
                " Embrace Notes · /{} ",
                notebook.current().display()
            ));
            if let Some(label) = &github {
                block = block.title_bottom(format!(" GitHub · {label} "));
            }
            if entries.is_empty() {
                frame.render_widget(
                    Paragraph::new("Carpeta vacía · n para crear una nota").block(block),
                    list,
                );
            } else {
                let notes = List::new(entries.iter().map(|entry| match entry {
                    Entry::Folder(name) => format!("{name}/"),
                    Entry::Note(name) => name.clone(),
                }))
                .block(block)
                .highlight_style(Style::default().fg(Color::Cyan))
                .highlight_symbol("› ");
                frame.render_stateful_widget(notes, list, &mut selection);
            }
            let help = match &title {
                Some(text) => format!("Nueva nota: {text}▏\nEnter crear · Esc cancelar"),
                None => "n nueva · ↑ ↓ elegir · Enter abrir · ← subir · Esc salir\n/ buscar título · Ctrl+F buscar contenido".to_owned(),
            };
            frame.render_widget(
                Paragraph::new(format!("{help}\n{}\n{notice}", sync_label(status))).wrap(Wrap { trim: false }),
                footer,
            );
        })?;
        let Some(Event::Key(key)) = next_event(status)? else {
            continue;
        };
        if title.is_none() && key.kind == KeyEventKind::Press {
            let field = match (key.code, key.modifiers) {
                (KeyCode::Char('/'), KeyModifiers::NONE | KeyModifiers::SHIFT) => {
                    Some(SearchField::Title)
                }
                (KeyCode::Char('f'), KeyModifiers::CONTROL) => Some(SearchField::Content),
                _ => None,
            };
            if let Some(field) = field {
                notice.clear();
                super::search::run(terminal, &notebook, field)?;
                continue;
            }
        }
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
                KeyCode::Left | KeyCode::Backspace => {
                    let Some(folder) = notebook.current().file_name() else {
                        continue;
                    };
                    let previous = Entry::Folder(folder.to_string_lossy().into_owned());
                    match notebook.up() {
                        Ok(parent) => {
                            entries = parent;
                            selection.select(Some(
                                entries.iter().position(|e| e == &previous).unwrap_or(0),
                            ));
                        }
                        Err(error) => notice = error.to_string(),
                    }
                    continue;
                }
                KeyCode::Enter | KeyCode::Right => {
                    match entries.get(selection.selected().unwrap_or(0)) {
                        Some(Entry::Folder(folder)) => {
                            match notebook.enter(folder) {
                                Ok(children) => {
                                    entries = children;
                                    selection.select(Some(0));
                                }
                                Err(error) => notice = error.to_string(),
                            }
                            continue;
                        }
                        Some(Entry::Note(name)) if key.code == KeyCode::Enter => name.clone(),
                        _ => continue,
                    }
                }
                _ => continue,
            }
        };
        match notebook.note(&name, title.is_some()) {
            Ok(file) => {
                title = None;
                edit_note(
                    terminal,
                    &notebook,
                    file,
                    &notebook.current().join(&name),
                    0,
                )?;
                match notebook.list() {
                    Ok(updated) => {
                        entries = updated;
                        let previous = Entry::Note(name);
                        selection.select(Some(
                            entries.iter().position(|e| e == &previous).unwrap_or(0),
                        ));
                    }
                    Err(error) => notice = error.to_string(),
                }
            }
            Err(error) => notice = error.to_string(),
        }
    }
}

pub(super) fn edit_note(
    terminal: &mut DefaultTerminal,
    notebook: &Notebook,
    file: NoteFile,
    path: &Path,
    line: usize,
) -> io::Result<()> {
    let mut path = path.to_owned();
    let mut editor = NoteEditor::open(file, &path);
    editor
        .editor
        .move_cursor(CursorMove::Jump(line.min(u16::MAX as usize) as u16, 0));
    let mut pending = None;
    loop {
        let status = notebook.sync_status();
        terminal.draw(|frame| editor.render(frame, status))?;
        let Some(event) = next_event(status)? else {
            continue;
        };
        if let Event::Key(key) = &event
            && !editor.session.confirming_exit()
            && key.modifiers == KeyModifiers::CONTROL
            && matches!(key.code, KeyCode::Char('l' | 'o'))
        {
            if key.kind != KeyEventKind::Press {
                continue;
            }
            if key.code == KeyCode::Char('l') {
                if let Some(target) = super::search::choose_link(terminal, notebook)? {
                    editor.insert_link(&path, &target);
                }
                continue;
            }
            let Some(target) = editor.link_target(&path) else {
                continue;
            };
            if editor.is_dirty() {
                if let Err(error) = notebook.open_relative(&target) {
                    editor.show_link_error(&target, error);
                    continue;
                }
                pending = Some(target);
                editor.dispatch(EditorCommand::RequestExit);
                continue;
            }
            pending = Some(target);
        } else if !editor.handle(event) {
            if !editor.session.confirming_exit() {
                pending = None;
            }
            continue;
        }
        let Some(target) = pending.take() else {
            return Ok(());
        };
        match notebook.open_relative(&target) {
            Ok(file) => {
                path = target;
                editor = NoteEditor::open(file, &path);
            }
            Err(error) => {
                editor.dispatch(EditorCommand::ResumeEditing);
                editor.show_link_error(&target, error);
            }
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

impl NoteEditor<NoteFile> {
    fn open(file: NoteFile, path: &Path) -> Self {
        let mut editor = Self::new(EditorSession::new(file));
        editor
            .editor
            .set_block(Block::bordered().title(format!(" {} ", path.display())));
        editor
    }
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

    fn insert_link(&mut self, source: &Path, target: &Path) {
        if let Some(link) = markdown_link(source, target) {
            self.editor.insert_str(link);
            self.notice = "Enlace insertado · Ctrl+G para guardar".into();
        }
    }

    fn link_target(&mut self, source: &Path) -> Option<std::path::PathBuf> {
        let ratatui_textarea::DataCursor(row, column) = self.editor.cursor();
        let Some(url) = link_at(self.editor.lines(), (row, column)) else {
            self.notice = "Colocá el cursor sobre un enlace Markdown.".into();
            return None;
        };
        let target = resolve_link(source, &url);
        if target.is_none() {
            self.notice = "El enlace no apunta a una nota .md dentro de la carpeta raíz.".into();
        }
        target
    }

    fn show_link_error(&mut self, target: &Path, error: io::Error) {
        self.notice = if error.kind() == io::ErrorKind::NotFound {
            format!("No existe la nota de destino: {}", target.display())
        } else {
            format!("No se pudo abrir {}: {error}", target.display())
        };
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

    fn render(&self, frame: &mut Frame, sync: SyncStatus) {
        let [editor, status] =
            Layout::vertical([Constraint::Min(1), Constraint::Length(4)]).areas(frame.area());
        frame.render_widget(&self.editor, editor);

        let message = if self.session.confirming_exit() {
            "Cambios sin guardar: Esc vuelve al editor · d descarta y continúa".to_owned()
        } else {
            let state = if self.is_dirty() {
                "Borrador modificado"
            } else {
                "Sin cambios en el borrador"
            };
            format!(
                "{state} · Ctrl+G guardar · Esc volver\nCtrl+L insertar enlace · Ctrl+O seguir enlace\n{}\n{}",
                sync_label(sync),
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
    fn links_are_only_persisted_by_manual_save_and_missing_targets_are_reported() {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path();
        std::fs::create_dir(root.join("work")).unwrap();
        std::fs::write(root.join("work/Ideas.md"), "Work").unwrap();
        std::fs::write(root.join("Ideas.md"), "Personal").unwrap();
        let notebook = Notebook::open(root).unwrap();
        let source = Path::new("Index.md");
        let target = Path::new("work/Ideas.md");
        let mut editor = NoteEditor::open(notebook.note("Index.md", true).unwrap(), source);
        editor.insert_link(source, target);
        assert!(editor.is_dirty());
        assert!(!root.join(source).exists());
        let selected = editor.link_target(source).unwrap();
        assert_eq!(notebook.open_relative(&selected).unwrap().lines(), ["Work"]);
        editor.handle(key(KeyCode::Char('g'), KeyModifiers::CONTROL));
        assert_eq!(
            std::fs::read_to_string(root.join(source)).unwrap(),
            "[Ideas](work/Ideas.md)"
        );
        std::fs::remove_file(root.join(target)).unwrap();
        let error = notebook.open_relative(&selected).err().unwrap();
        editor.show_link_error(&selected, error);
        assert!(editor.notice.contains("No existe"));
        assert!(!root.join(target).exists());
        assert_eq!(editor.editor.lines(), ["[Ideas](work/Ideas.md)"]);
    }

    #[test]
    fn failed_save_preserves_the_draft_and_allows_retry_without_retyping() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("Ideas.md");
        std::fs::write(&path, "Original").unwrap();
        let notebook = Notebook::open(folder.path()).unwrap();
        let file = notebook.note("Ideas.md", false).unwrap();
        let mut editor = NoteEditor::open(file, Path::new("Ideas.md"));
        editor.handle(Event::Paste("Updated ".into()));
        let permissions = path.metadata().unwrap().permissions();
        let mut readonly = permissions.clone();
        readonly.set_readonly(true);
        std::fs::set_permissions(&path, readonly).unwrap();

        editor.handle(key(KeyCode::Char('g'), KeyModifiers::CONTROL));
        assert!(editor.notice.contains("No se pudo guardar"));
        assert!(editor.is_dirty());
        assert_eq!(editor.editor.lines(), ["Updated Original"]);
        assert_eq!(editor.session.checkpoint(), ["Original"]);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "Original");

        std::fs::set_permissions(&path, permissions).unwrap();
        editor.handle(key(KeyCode::Char('s'), KeyModifiers::CONTROL));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "Original");
        editor.handle(key(KeyCode::Char('g'), KeyModifiers::CONTROL));
        assert!(!editor.is_dirty());
        assert_eq!(std::fs::read_to_string(path).unwrap(), "Updated Original");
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
        assert_eq!(notebook.list().unwrap(), [Entry::Note("Ideas.md".into())]);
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
