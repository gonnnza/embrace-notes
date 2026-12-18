use std::io::{self, stdout};
use std::path::{Path, PathBuf};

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

fn sync_label(status: &SyncStatus) -> String {
    match status {
        SyncStatus::LocalOnly => "Solo local · sin remoto embrace",
        SyncStatus::Ready => "Remoto configurado · sin envíos registrados",
        SyncStatus::Sending => "Guardado local · enviando…",
        SyncStatus::Receiving => "Consultando cambios remotos…",
        SyncStatus::Incoming => "Cambios remotos pendientes · terminá la edición para aplicarlos",
        SyncStatus::Recovery => "Integración interrumpida · F4 revisar y continuar desde la lista",
        SyncStatus::Review => "Recepción detenida · revisá la copia local y pulsá F4",
        SyncStatus::Offline => "Fallo de conexión · revisá la red · F5 o reintento automático",
        SyncStatus::Synced => "Cambios guardados sincronizados",
        SyncStatus::Pending => "Sincronización pendiente · revisá el remoto · F5 reintentar",
        SyncStatus::Rejected => "Envío rechazado · revisá el remoto · F5 reintentar",
        SyncStatus::AccessDenied => "Envío pendiente · revisá el acceso SSH · F5 reintentar",
        SyncStatus::Conflicted(paths) => {
            return format!("Conflicto · F6 ver notas ({}) · {}", paths.len(), paths[0]);
        }
        SyncStatus::QueueError => {
            "Solo local · no se pudo registrar el envío, revisá el repositorio"
        }
    }
    .into()
}

fn next_event(status: &SyncStatus) -> io::Result<Option<Event>> {
    let timeout = if matches!(status, SyncStatus::Sending | SyncStatus::Receiving) {
        150
    } else {
        1000
    };
    if *status != SyncStatus::LocalOnly && !event::poll(std::time::Duration::from_millis(timeout))?
    {
        return Ok(None);
    }
    event::read().map(Some)
}

fn sync_shortcut(
    terminal: &mut DefaultTerminal,
    notebook: &Notebook,
    key: KeyEvent,
) -> io::Result<bool> {
    if key.kind != KeyEventKind::Press || !key.modifiers.is_empty() {
        return Ok(false);
    }
    match key.code {
        KeyCode::F(4) => {
            notebook.receive();
        }
        KeyCode::F(5) => {
            notebook.retry_sync();
        }
        KeyCode::F(6) => {
            if let SyncStatus::Conflicted(paths) = notebook.sync_status() {
                let mut selection = ListState::default().with_selected(Some(0));
                loop {
                    terminal.draw(|frame| {
                        let [body, footer] =
                            Layout::vertical([Constraint::Min(1), Constraint::Length(4)])
                                .areas(frame.area());
                        let list = List::new(paths.iter().map(String::as_str))
                            .block(Block::bordered().title(" Notas en conflicto · envío en pausa "))
                            .highlight_symbol("› ")
                            .highlight_style(Style::default().fg(Color::Cyan));
                        frame.render_stateful_widget(list, body, &mut selection);
                        let path = paths
                            .get(selection.selected().unwrap_or(0))
                            .map_or("", String::as_str);
                        frame.render_widget(
                            Paragraph::new(format!(
                                "Ambas versiones conservadas. F6 en la lista para resolver · Esc volver\n{path}"
                            ))
                            .wrap(Wrap { trim: false }),
                            footer,
                        );
                    })?;
                    if let Event::Key(key) = event::read()?
                        && key.kind != KeyEventKind::Release
                    {
                        match key.code {
                            KeyCode::Esc => break,
                            KeyCode::Up => selection.select_previous(),
                            KeyCode::Down => selection.select_next(),
                            _ => (),
                        }
                    }
                }
            }
        }
        _ => return Ok(false),
    }
    Ok(true)
}

enum NameAction {
    NewNote,
    NewFolder,
    RenameFolder(String),
    MoveNote(String),
}

pub fn run(terminal: &mut DefaultTerminal, mut notebook: Notebook) -> io::Result<()> {
    let _paste = BracketedPaste::enable()?;
    let github = notebook.linked_account();
    let mut entries = notebook.list()?;
    let mut selection = ListState::default().with_selected(Some(0));
    let mut prompt: Option<(NameAction, String)> = None;
    let mut notice = String::new();

    loop {
        notebook.poll_sync();
        if prompt.is_none() && notebook.sync_status() == SyncStatus::Incoming {
            notice = match notebook.apply_received() {
                Ok(()) => {
                    entries = notebook.list()?;
                    "Recepción comprobada.".to_string()
                }
                Err(error) => error.to_string(),
            };
        }
        let status = notebook.sync_status();
        terminal.draw(|frame| {
            let [list, footer] =
                Layout::vertical([Constraint::Min(1), Constraint::Length(6)]).areas(frame.area());
            let mut block = Block::bordered().title(format!(
                " Embrace Notes · /{} ",
                notebook.current().display()
            ));
            if let Some(label) = &github {
                block = block.title_bottom(format!(" GitHub · {label} "));
            }
            if entries.is_empty() {
                frame.render_widget(
                    Paragraph::new("Carpeta vacía · n nueva nota · c nueva carpeta").block(block),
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
            let help = match &prompt {
                Some((action, text)) => {
                    let label = match action {
                        NameAction::NewNote => "Nueva nota",
                        NameAction::NewFolder => "Nueva carpeta",
                        NameAction::RenameFolder(_) => "Renombrar carpeta",
                        NameAction::MoveNote(_) => "Destino desde la raíz (carpeta/nombre.md)",
                    };
                    format!("{label}: {text}▏\nEnter confirmar · Esc cancelar")
                }
                None => "n nueva nota · c nueva carpeta · r renombrar · m mover nota\n↑ ↓ elegir · Enter abrir · ← subir · Esc salir\n/ buscar título · Ctrl+F buscar contenido · F4 recibir\nSupr enviar a papelera · F8 recuperar".to_owned(),
            };
            frame.render_widget(
                Paragraph::new(format!("{help}\n{}\n{notice}", sync_label(&status))).wrap(Wrap { trim: false }),
                footer,
            );
        })?;
        let Some(event) = next_event(&status)? else {
            continue;
        };
        if let Event::Paste(text) = &event
            && let Some((_, input)) = &mut prompt
            && !text.chars().any(char::is_control)
        {
            input.push_str(text);
            notice.clear();
        }
        let Event::Key(key) = event else {
            continue;
        };
        if prompt.is_none() && key.kind == KeyEventKind::Press {
            if key.code == KeyCode::F(6) && matches!(status, SyncStatus::Conflicted(_)) {
                notice = match super::resolution::run(terminal, &notebook) {
                    Ok(true) => {
                        entries = notebook.list()?;
                        "Resolución guardada localmente.".into()
                    }
                    Ok(false) => String::new(),
                    Err(e) => e.to_string(),
                };
                continue;
            }
            if key.code == KeyCode::F(4) && status == SyncStatus::Recovery {
                if super::resolution::confirm_recovery(terminal)? {
                    notice = match notebook.apply_received() {
                        Ok(()) => {
                            entries = notebook.list()?;
                            "Integración recuperada.".into()
                        }
                        Err(e) => e.to_string(),
                    };
                }
                continue;
            }
            if key.modifiers.is_empty() && matches!(key.code, KeyCode::Delete | KeyCode::F(8)) {
                let index = selection.selected().unwrap_or(0);
                notice = match key.code {
                    KeyCode::Delete => {
                        let Some(Entry::Note(name)) = entries.get(index) else {
                            notice = "Seleccioná una nota para enviar a la papelera.".into();
                            continue;
                        };
                        if !super::note_lists::confirm_trash(
                            terminal,
                            &notebook.current().join(name),
                        )? {
                            continue;
                        }
                        match notebook.trash_note(name) {
                            Ok(()) => "Nota en la papelera · F8 recuperar".to_owned(),
                            Err(error) => format!("No se pudo eliminar: {error}"),
                        }
                    }
                    _ => super::note_lists::restore(terminal, &notebook)?,
                };
                match notebook.list() {
                    Ok(updated) => {
                        entries = updated;
                        selection.select(Some(index.min(entries.len().saturating_sub(1))));
                    }
                    Err(error) => notice = error.to_string(),
                }
                continue;
            }
            if sync_shortcut(terminal, &notebook, key)? {
                notice.clear();
                continue;
            }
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
        let name = if let Some((action, input)) = &mut prompt {
            match key.code {
                KeyCode::Esc => {
                    prompt = None;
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
                    if let NameAction::MoveNote(old) = action {
                        let target = if name.ends_with(".md") {
                            name.to_owned()
                        } else {
                            format!("{name}.md")
                        };
                        match notebook.move_note(old, Path::new(&target)) {
                            Ok(()) => {
                                prompt = None;
                                entries = notebook.list()?;
                                let selected = entries.iter().position(|e| matches!(e, Entry::Note(n) if notebook.current().join(n) == Path::new(&target)));
                                selection.select(Some(selected.unwrap_or(0)));
                                notice = format!("Nota trasladada: {target}");
                            }
                            Err(error) => notice = error.to_string(),
                        }
                        continue;
                    }
                    let folder_result = match action {
                        NameAction::NewNote | NameAction::MoveNote(_) => None,
                        NameAction::NewFolder => Some(notebook.create_folder(name)),
                        NameAction::RenameFolder(old) => Some(notebook.rename_folder(old, name)),
                    };
                    if let Some(result) = folder_result {
                        match result {
                            Ok(()) => {
                                let selected = Entry::Folder(name.to_owned());
                                prompt = None;
                                match notebook.list() {
                                    Ok(updated) => {
                                        entries = updated;
                                        selection.select(Some(
                                            entries
                                                .iter()
                                                .position(|entry| entry == &selected)
                                                .unwrap_or(0),
                                        ));
                                    }
                                    Err(error) => notice = error.to_string(),
                                }
                            }
                            Err(error) => notice = error.to_string(),
                        }
                        continue;
                    }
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
                    prompt = Some((NameAction::NewNote, String::new()));
                    continue;
                }
                KeyCode::Char('c') => {
                    prompt = Some((NameAction::NewFolder, String::new()));
                    continue;
                }
                KeyCode::Char('r' | 'm') => {
                    match entries.get(selection.selected().unwrap_or(0)) {
                        Some(Entry::Folder(name)) if key.code == KeyCode::Char('r') => {
                            prompt = Some((NameAction::RenameFolder(name.clone()), String::new()));
                        }
                        Some(Entry::Note(name)) => {
                            let prefix = if key.code == KeyCode::Char('r')
                                && !notebook.current().as_os_str().is_empty()
                            {
                                format!("{}/", notebook.current().display())
                            } else {
                                String::new()
                            };
                            prompt = Some((NameAction::MoveNote(name.clone()), prefix));
                        }
                        _ => notice = "Elegí una nota para mover".into(),
                    }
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
        match notebook.note(&name, prompt.is_some()) {
            Ok(file) => {
                prompt = None;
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
    loop {
        notebook.poll_sync();
        if notebook.sync_status() == SyncStatus::Incoming && !editor.session.confirming_exit() {
            let affected = notebook.incoming_affects(&path).unwrap_or(true);
            if affected && (editor.is_dirty() || notebook.open_relative(&path).is_err()) {
                editor.notice = format!("Borrador conservado: {}", path.display());
            } else {
                match notebook.apply_received() {
                    Err(e) => editor.notice = e.to_string(),
                    Ok(()) if !affected => editor.notice = "Recepción comprobada.".into(),
                    Ok(()) => match notebook.open_relative(&path) {
                        Ok(note) if note.lines() != editor.session.checkpoint() => {
                            editor = NoteEditor::open(note, &path);
                            editor.notice = "Nota actualizada desde el remoto.".into();
                        }
                        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
                        _ => (),
                    },
                }
            }
        }
        let status = notebook.sync_status();
        terminal.draw(|frame| editor.render(frame, &status))?;
        let Some(event) = next_event(&status)? else {
            continue;
        };
        if let Event::Key(key) = event
            && !editor.session.confirming_exit()
            && sync_shortcut(terminal, notebook, key)?
        {
            continue;
        }
        if let Event::Key(key) = &event
            && !editor.session.confirming_exit()
            && key.modifiers.is_empty()
            && key.code == KeyCode::F(9)
        {
            if key.kind == KeyEventKind::Press {
                if editor.is_dirty() {
                    editor.notice =
                        "Guardá o descartá el borrador antes de cargar otra versión.".into();
                } else if let Err(error) = editor.browse_history(terminal, notebook, &path) {
                    editor.notice = format!("Historial no disponible: {error}");
                }
            }
            continue;
        }
        if let Event::Key(key) = &event
            && !editor.session.confirming_exit()
            && key.modifiers.is_empty()
            && key.code == KeyCode::F(7)
        {
            if key.kind != KeyEventKind::Press {
                continue;
            }
            match notebook.backlinks(&path) {
                Ok(paths) if paths.is_empty() => editor.notice = "Sin enlaces entrantes.".into(),
                Ok(paths) => {
                    let labels = paths
                        .iter()
                        .map(|p| p.display().to_string())
                        .collect::<Vec<_>>();
                    if let Some(index) = super::note_lists::choose(
                        terminal,
                        " Enlaces entrantes ",
                        "abrir",
                        &labels,
                    )? {
                        editor.request_link(notebook, &mut path, paths[index].clone());
                    }
                }
                Err(error) => {
                    editor.notice = format!("No se pudieron consultar los enlaces: {error}")
                }
            }
            continue;
        }
        if let Event::Key(key) = &event
            && !editor.session.confirming_exit()
            && key.modifiers == KeyModifiers::CONTROL
            && key.code == KeyCode::Char('l')
        {
            if key.kind == KeyEventKind::Press
                && let Some(target) = super::search::choose_link(terminal, notebook)?
            {
                editor.insert_link(&path, &target);
            }
        } else if editor.handle_note_event(event, notebook, &mut path) {
            return Ok(());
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
    pending_link: Option<PathBuf>,
}

impl NoteEditor<NoteFile> {
    fn browse_history(
        &mut self,
        terminal: &mut DefaultTerminal,
        notebook: &Notebook,
        path: &Path,
    ) -> io::Result<()> {
        let versions = notebook.history(path)?;
        if versions.is_empty() {
            self.notice = "No hay versiones anteriores.".into();
            return Ok(());
        }
        let labels: Vec<_> = versions
            .iter()
            .enumerate()
            .map(|(i, v)| {
                let preview: String = v
                    .text
                    .lines()
                    .next()
                    .unwrap_or("")
                    .chars()
                    .filter(|c| !c.is_control())
                    .take(80)
                    .collect();
                format!("{} · {} · {preview}", i + 1, v.label)
            })
            .collect();
        if let Some(index) = super::note_lists::choose(
            terminal,
            " Historial local ",
            "cargar en el editor",
            &labels,
        )? {
            let lines: Vec<String> = versions[index]
                .text
                .replace("\r\n", "\n")
                .split('\n')
                .map(str::to_owned)
                .collect();
            self.editor = TextArea::new(lines);
            self.editor.set_wrap_mode(WrapMode::Word);
            self.editor
                .set_block(Block::bordered().title(format!(" {} ", path.display())));
            self.notice = "Versión cargada · Ctrl+G para restaurarla en disco.".into();
        }
        Ok(())
    }

    fn open(file: NoteFile, path: &Path) -> Self {
        let mut editor = Self::new(EditorSession::new(file));
        editor
            .editor
            .set_block(Block::bordered().title(format!(" {} ", path.display())));
        editor
    }

    fn handle_note_event(&mut self, event: Event, notebook: &Notebook, path: &mut PathBuf) -> bool {
        if !self.session.confirming_exit()
            && let Event::Key(key) = &event
            && key.modifiers == KeyModifiers::CONTROL
            && key.code == KeyCode::Char('o')
        {
            if key.kind != KeyEventKind::Press {
                return false;
            }
            let Some(target) = self.link_target(path) else {
                return false;
            };
            self.request_link(notebook, path, target);
            return false;
        }
        if !self.handle(event) {
            if !self.session.confirming_exit() {
                self.pending_link = None;
            }
            return false;
        }
        let Some(target) = self.pending_link.take() else {
            return true;
        };
        self.open_target(notebook, path, target);
        false
    }

    fn request_link(&mut self, notebook: &Notebook, path: &mut PathBuf, target: PathBuf) {
        if self.is_dirty() {
            if let Err(error) = notebook.open_relative(&target) {
                self.show_link_error(&target, error);
                return;
            }
            self.pending_link = Some(target);
            self.dispatch(EditorCommand::RequestExit);
        } else {
            self.open_target(notebook, path, target);
        }
    }

    fn open_target(&mut self, notebook: &Notebook, path: &mut PathBuf, target: PathBuf) {
        // The destination may have changed while the confirmation was open.
        match notebook.open_relative(&target) {
            Ok(file) => {
                *self = Self::open(file, &target);
                *path = target;
            }
            Err(error) => {
                self.dispatch(EditorCommand::ResumeEditing);
                self.show_link_error(&target, error);
            }
        }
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
            pending_link: None,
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

    fn link_target(&mut self, source: &Path) -> Option<PathBuf> {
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

    fn render(&self, frame: &mut Frame, sync: &SyncStatus) {
        let [editor, status] =
            Layout::vertical([Constraint::Min(1), Constraint::Length(4)]).areas(frame.area());
        frame.render_widget(&self.editor, editor);

        let message = if self.session.confirming_exit() {
            let discard = if self.pending_link.is_some() {
                "d descartar y abrir la nota enlazada"
            } else {
                "d descartar y volver a la lista"
            };
            format!("Cambios sin guardar\nEsc seguir editando\n{discard}")
        } else {
            let state = if self.is_dirty() {
                "Borrador modificado"
            } else {
                "Sin cambios en el borrador"
            };
            format!(
                "{state} · Ctrl+G guardar · Esc volver\nCtrl+L insertar enlace · Ctrl+O seguir · F7 entrantes · F9 historial\n{}\n{}",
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

    fn linked_notes() -> (tempfile::TempDir, Notebook, PathBuf, NoteEditor<NoteFile>) {
        let folder = tempfile::tempdir().unwrap();
        let source = PathBuf::from("Index.md");
        std::fs::write(folder.path().join(&source), "[Ideas](Ideas.md)").unwrap();
        std::fs::write(folder.path().join("Ideas.md"), "Target").unwrap();
        let notebook = Notebook::open(folder.path()).unwrap();
        let editor = NoteEditor::open(notebook.open_relative(&source).unwrap(), &source);
        (folder, notebook, source, editor)
    }

    #[test]
    fn following_a_link_with_unsaved_text_requires_explicit_discard() {
        let (folder, notebook, mut path, mut editor) = linked_notes();
        editor.handle(Event::Paste("Draft ".into()));
        assert!(!editor.handle_note_event(
            key(KeyCode::Char('o'), KeyModifiers::CONTROL),
            &notebook,
            &mut path,
        ));
        assert!(editor.session.confirming_exit());
        assert_eq!(path, Path::new("Index.md"));

        for letter in ['g', 's'] {
            assert!(!editor.handle_note_event(
                key(KeyCode::Char(letter), KeyModifiers::CONTROL),
                &notebook,
                &mut path,
            ));
        }
        assert!(editor.session.confirming_exit());
        assert!(!editor.handle_note_event(
            key(KeyCode::Char('d'), KeyModifiers::NONE),
            &notebook,
            &mut path,
        ));
        assert!(!editor.session.confirming_exit());
        assert_eq!(path, Path::new("Ideas.md"));
        assert_eq!(editor.editor.lines(), ["Target"]);
        assert_eq!(
            std::fs::read_to_string(folder.path().join("Index.md")).unwrap(),
            "[Ideas](Ideas.md)"
        );
    }

    #[test]
    fn canceling_link_navigation_keeps_the_draft_and_clears_the_destination() {
        let (folder, notebook, mut path, mut editor) = linked_notes();
        editor.handle(Event::Paste("Draft ".into()));
        editor.handle_note_event(
            key(KeyCode::Char('o'), KeyModifiers::CONTROL),
            &notebook,
            &mut path,
        );
        assert!(editor.session.confirming_exit());
        assert!(!editor.handle_note_event(
            key(KeyCode::Esc, KeyModifiers::NONE),
            &notebook,
            &mut path,
        ));
        assert!(!editor.session.confirming_exit());
        assert_eq!(editor.editor.lines(), ["Draft [Ideas](Ideas.md)"]);
        assert_eq!(path, Path::new("Index.md"));

        assert!(!editor.handle_note_event(
            key(KeyCode::Esc, KeyModifiers::NONE),
            &notebook,
            &mut path,
        ));
        assert!(editor.session.confirming_exit());
        assert!(editor.handle_note_event(
            key(KeyCode::Char('d'), KeyModifiers::NONE),
            &notebook,
            &mut path,
        ));
        assert_eq!(
            std::fs::read_to_string(folder.path().join(&path)).unwrap(),
            "[Ideas](Ideas.md)"
        );
    }

    #[test]
    fn a_link_target_removed_during_confirmation_does_not_discard_the_draft() {
        let (folder, notebook, mut path, mut editor) = linked_notes();
        editor.handle(Event::Paste("Draft ".into()));
        editor.handle_note_event(
            key(KeyCode::Char('o'), KeyModifiers::CONTROL),
            &notebook,
            &mut path,
        );
        assert!(editor.session.confirming_exit());
        std::fs::remove_file(folder.path().join("Ideas.md")).unwrap();
        assert!(!editor.handle_note_event(
            key(KeyCode::Char('d'), KeyModifiers::NONE),
            &notebook,
            &mut path,
        ));
        assert!(!editor.session.confirming_exit());
        assert!(editor.notice.contains("No existe"));
        assert_eq!(path, Path::new("Index.md"));
        assert_eq!(editor.editor.lines(), ["Draft [Ideas](Ideas.md)"]);
        assert_eq!(
            std::fs::read_to_string(folder.path().join(&path)).unwrap(),
            "[Ideas](Ideas.md)"
        );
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
