use super::*;
use egui::{
    Id, TextEdit, Ui,
    text::{CCursor, CCursorRange},
};
use egui_commonmark::{CommonMarkCache, CommonMarkViewer};
use embrace_notes::{
    application::editing::{EditorCommand, EditorOutcome, EditorSession},
    domain::links::{link_at, markdown_link, resolve_link},
    infrastructure::filesystem::NoteFile,
};

pub(super) struct Page {
    pub path: PathBuf,
    pub preview: bool,
    pub fresh: bool,
    session: EditorSession<NoteFile>,
    text: String,
    saved: String,
    selection: std::ops::Range<usize>,
    pub focus: bool,
    cache: CommonMarkCache,
    id: Id,
}

impl Page {
    pub fn new(path: PathBuf, file: NoteFile, line: usize, fresh: bool) -> Self {
        let session = EditorSession::new(file);
        let text = session.checkpoint().join("\n");
        let mut page = Self {
            path,
            session,
            saved: text.clone(),
            text,
            fresh,
            preview: false,
            focus: true,
            selection: 0..0,
            cache: Default::default(),
            id: Id::new(std::time::Instant::now()),
        };
        page.jump(line);
        page
    }

    pub fn dirty(&self) -> bool {
        self.text != self.saved
    }

    pub fn jump(&mut self, line: usize) {
        let offset = self
            .text
            .split_inclusive('\n')
            .take(line)
            .map(str::len)
            .sum();
        self.selection = offset..offset;
        self.preview = false;
        self.focus = true;
    }

    pub fn restore(&mut self, text: &str) {
        self.text = text.replace("\r\n", "\n");
        self.jump(0);
    }

    fn lines(&self) -> Vec<String> {
        self.text.split('\n').map(str::to_owned).collect()
    }

    pub fn save(&mut self) -> io::Result<()> {
        match self
            .session
            .handle(EditorCommand::CaptureCheckpoint, &self.lines())
        {
            EditorOutcome::CheckpointCaptured => {
                self.saved.clone_from(&self.text);
                self.fresh = false;
                Ok(())
            }
            EditorOutcome::SaveFailed(e) => {
                Err(io::Error::other(format!("No se pudo guardar: {e}")))
            }
            _ => Err(io::Error::other("Guardado cancelado")),
        }
    }

    pub fn insert_link(&mut self, path: &Path) -> io::Result<()> {
        let link =
            markdown_link(&self.path, path).ok_or_else(|| io::Error::other("Destino no válido"))?;
        self.format(&link, "", "", true);
        Ok(())
    }

    fn format(&mut self, prefix: &str, suffix: &str, placeholder: &str, replace: bool) {
        let selected = &self.text[self.selection.clone()];
        let body = if selected.is_empty() || replace {
            placeholder
        } else {
            selected
        };
        let start = self.selection.start + prefix.len();
        let end = start + body.len();
        self.text
            .replace_range(self.selection.clone(), &format!("{prefix}{body}{suffix}"));
        self.selection = start..end;
        self.preview = false;
        self.focus = true;
    }

    pub fn target(&self) -> io::Result<PathBuf> {
        let before = &self.text[..self.selection.start];
        let row = before.matches('\n').count();
        let col = before
            .rsplit('\n')
            .next()
            .unwrap_or_default()
            .chars()
            .count();
        link_at(&self.lines(), (row, col))
            .and_then(|url| resolve_link(&self.path, &url))
            .ok_or_else(|| {
                io::Error::other("Colocá el cursor sobre un enlace a una nota Markdown.")
            })
    }

    pub fn toolbar(&mut self, ui: &mut Ui) -> bool {
        use egui_phosphor::regular::*;
        for (icon, tip, prefix, suffix, placeholder) in [
            (TEXT_H_ONE, "Título", "# ", "", "Título"),
            (TEXT_H_TWO, "Subtítulo", "## ", "", "Subtítulo"),
            (TEXT_B, "Negrita", "**", "**", "texto"),
            (TEXT_ITALIC, "Cursiva", "*", "*", "texto"),
            (LIST_BULLETS, "Lista", "- ", "", "Elemento"),
            (CHECK_SQUARE, "Tarea", "- [ ] ", "", "Tarea"),
            (QUOTES, "Cita", "> ", "", "Cita"),
            (CODE, "Código", "`", "`", "código"),
        ] {
            if ui
                .button(egui::RichText::new(icon).size(18.))
                .on_hover_text(tip)
                .clicked()
            {
                self.format(prefix, suffix, placeholder, false);
            }
        }
        ui.button(egui::RichText::new(LINK).size(18.))
            .on_hover_text("Insertar enlace · Ctrl+L")
            .clicked()
    }

    pub fn body(&mut self, ui: &mut Ui) -> io::Result<Option<PathBuf>> {
        if self.preview {
            CommonMarkViewer::new().show(ui, &mut self.cache, &self.text);
            let mut link = None;
            ui.output_mut(|out| {
                out.commands.retain(|cmd| {
                    if let egui::OutputCommand::OpenUrl(url) = cmd {
                        link = Some(url.url.clone());
                        return false;
                    }
                    true
                })
            });
            return link
                .map(|url| {
                    resolve_link(&self.path, &url).ok_or_else(|| {
                        io::Error::other("El enlace no apunta a una nota de este espacio.")
                    })
                })
                .transpose();
        }
        if self.focus {
            let mut state = TextEdit::load_state(ui.ctx(), self.id).unwrap_or_default();
            let cursor = |offset| CCursor::new(self.text[..offset].chars().count());
            state.cursor.set_char_range(Some(CCursorRange::two(
                cursor(self.selection.start),
                cursor(self.selection.end),
            )));
            state.store(ui.ctx(), self.id);
            ui.memory_mut(|m| m.request_focus(self.id));
        }
        let output = TextEdit::multiline(&mut self.text)
            .id(self.id)
            .frame(false)
            .desired_width(f32::INFINITY)
            .desired_rows(18)
            .font(egui::FontId::proportional(18.))
            .hint_text("Empezá a escribir…")
            .show(ui);
        if let Some(range) = output.cursor_range {
            let [a, b] = range.sorted_cursors();
            let byte = |pos: CCursor| {
                self.text
                    .char_indices()
                    .nth(pos.index)
                    .map_or(self.text.len(), |(i, _)| i)
            };
            self.selection = byte(a)..byte(b);
            if self.focus && a.index > 0 {
                ui.scroll_to_rect(
                    output
                        .galley
                        .pos_from_cursor(a)
                        .translate(output.galley_pos.to_vec2()),
                    Some(egui::Align::Center),
                );
            }
        }
        self.focus = self.focus && !output.response.has_focus();
        if self.focus {
            ui.ctx().request_repaint();
        }
        Ok(None)
    }
}
