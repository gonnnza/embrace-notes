use std::io::{self, stdout};

use crossterm::event::{self, DisableBracketedPaste, EnableBracketedPaste, Event, KeyCode};
use crossterm::event::{KeyEvent, KeyEventKind, KeyModifiers};
use crossterm::execute;
use ratatui::layout::{Constraint, Layout};
use ratatui::widgets::{Block, Paragraph, Wrap};
use ratatui::{DefaultTerminal, Frame};
use ratatui_textarea::{TextArea, WrapMode};

pub fn run(terminal: &mut DefaultTerminal) -> io::Result<()> {
    let _paste = BracketedPaste::enable()?;
    let mut preview = EditorPreview::new();

    loop {
        terminal.draw(|frame| preview.render(frame))?;
        if preview.handle(event::read()?) {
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

struct EditorPreview {
    editor: TextArea<'static>,
    checkpoint: Vec<String>,
    confirming_exit: bool,
    notice: &'static str,
}

impl EditorPreview {
    fn new() -> Self {
        let mut editor = TextArea::default();
        editor.set_block(Block::bordered().title(" Embrace Notes · prueba de editor "));
        editor.set_wrap_mode(WrapMode::Word);
        Self {
            checkpoint: editor.lines().to_vec(),
            editor,
            confirming_exit: false,
            notice: "Prueba en memoria: no escribe archivos.",
        }
    }

    fn is_dirty(&self) -> bool {
        self.editor.lines() != self.checkpoint
    }

    fn handle(&mut self, event: Event) -> bool {
        match event {
            Event::Key(key) if key.kind != KeyEventKind::Release => self.handle_key(key),
            Event::Paste(text) if !self.confirming_exit => {
                self.editor.insert_str(text);
                false
            }
            _ => false,
        }
    }

    fn handle_key(&mut self, key: KeyEvent) -> bool {
        if self.confirming_exit {
            if key.kind == KeyEventKind::Press && key.modifiers.is_empty() {
                match key.code {
                    KeyCode::Char('d') => return true,
                    KeyCode::Esc => self.confirming_exit = false,
                    _ => {}
                }
            }
            return false;
        }

        match (key.code, key.modifiers) {
            (KeyCode::Char('g'), KeyModifiers::CONTROL) => {
                if key.kind == KeyEventKind::Press {
                    self.checkpoint = self.editor.lines().to_vec();
                    self.notice = "Ctrl+G detectado: copia en memoria, nada escrito en disco.";
                }
            }
            (KeyCode::Char('s'), KeyModifiers::CONTROL) => {
                self.notice = "Ctrl+S detectado: no guarda.";
            }
            (KeyCode::Esc, KeyModifiers::NONE) => {
                if key.kind == KeyEventKind::Press {
                    if !self.is_dirty() {
                        return true;
                    }
                    self.confirming_exit = true;
                }
            }
            _ => {
                self.editor.input(key);
            }
        }
        false
    }

    fn render(&self, frame: &mut Frame) {
        let [editor, status] =
            Layout::vertical([Constraint::Min(1), Constraint::Length(4)]).areas(frame.area());
        frame.render_widget(&self.editor, editor);

        let message = if self.confirming_exit {
            "Cambios sin guardar: Esc vuelve al editor · d descarta y sale".to_owned()
        } else {
            let state = if self.is_dirty() {
                "Borrador modificado"
            } else {
                "Sin cambios en el borrador"
            };
            format!(
                "{state} · Ctrl+G prueba guardado · Ctrl+S no guarda · Esc sale\n{}",
                self.notice
            )
        };
        frame.render_widget(Paragraph::new(message).wrap(Wrap { trim: false }), status);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(code: KeyCode, modifiers: KeyModifiers) -> Event {
        Event::Key(KeyEvent::new(code, modifiers))
    }

    #[test]
    fn only_ctrl_g_updates_the_in_memory_checkpoint() {
        let mut preview = EditorPreview::new();
        preview.handle(Event::Paste("¡Hola!\nOtra línea".into()));
        assert!(preview.is_dirty());

        preview.handle(key(KeyCode::Char('s'), KeyModifiers::CONTROL));
        assert!(preview.is_dirty());
        assert_eq!(preview.checkpoint, [""]);

        preview.handle(key(KeyCode::Char('g'), KeyModifiers::CONTROL));
        assert!(!preview.is_dirty());
        assert_eq!(preview.checkpoint, ["¡Hola!", "Otra línea"]);
    }

    #[test]
    fn returning_from_exit_keeps_the_draft_without_saving() {
        let mut preview = EditorPreview::new();
        preview.handle(Event::Paste("Borrador".into()));
        assert!(!preview.handle(key(KeyCode::Esc, KeyModifiers::NONE)));
        assert!(preview.confirming_exit);
        assert!(!preview.handle(key(KeyCode::Char('g'), KeyModifiers::CONTROL)));
        assert!(!preview.handle(key(KeyCode::Esc, KeyModifiers::NONE)));
        assert!(!preview.confirming_exit);
        assert_eq!(preview.editor.lines(), ["Borrador"]);
        assert_eq!(preview.checkpoint, [""]);
    }

    #[test]
    fn discarding_exits_without_updating_the_checkpoint() {
        let mut preview = EditorPreview::new();
        preview.handle(Event::Paste("Borrador".into()));
        preview.handle(key(KeyCode::Esc, KeyModifiers::NONE));
        assert!(preview.handle(key(KeyCode::Char('d'), KeyModifiers::NONE)));
        assert_eq!(preview.checkpoint, [""]);
    }
}
