use super::*;
use egui::{
    Color32, FontFamily, FontId, Id, TextEdit, Ui,
    text::{CCursor, CCursorRange, LayoutJob, TextFormat},
};
use egui_commonmark::{CommonMarkCache, CommonMarkViewer};
use embrace_notes::{
    application::editing::{EditorCommand, EditorOutcome, EditorSession},
    domain::links::{link_at, markdown_link, resolve_link},
    infrastructure::filesystem::NoteFile,
};
use pulldown_cmark::{Event, Parser, Tag};

fn live_heading_layout(
    text: &str,
    editing: Option<&std::ops::Range<usize>>,
    color: Color32,
    width: f32,
) -> LayoutJob {
    let mut job = LayoutJob::default();
    job.wrap.max_width = width;
    let body = TextFormat::simple(FontId::proportional(18.), color);
    // Keep even the hidden characters in the galley so cursor and selection indices
    // still address the original Markdown buffer.
    let marker = TextFormat::simple(FontId::proportional(1.), Color32::TRANSPARENT);
    let mut rendered = 0;
    for (event, range) in Parser::new(text).into_offset_iter() {
        let Event::Start(Tag::Heading { level, .. }) = event else {
            continue;
        };
        let source = text[range.clone()].trim_end_matches('\n');
        let hashes = level as usize;
        if source.contains('\n')
            || !source
                .as_bytes()
                .get(..hashes)
                .is_some_and(|prefix| prefix.iter().all(|&byte| byte == b'#'))
            || !matches!(source.as_bytes().get(hashes), None | Some(b' ' | b'\t'))
        {
            continue;
        }
        let line_start = text[..range.start].rfind('\n').map_or(0, |i| i + 1);
        let line_end = range.start + source.len();
        if editing.is_some_and(|r| r.start <= line_end && r.end >= line_start) {
            continue;
        }
        let content = source[hashes..].trim_start_matches([' ', '\t']);
        let trimmed = content.trim_end_matches([' ', '\t']);
        let without_hashes = trimmed.trim_end_matches('#');
        let title = if without_hashes.len() < trimmed.len()
            && (without_hashes.is_empty() || without_hashes.ends_with([' ', '\t']))
        {
            without_hashes.trim_end_matches([' ', '\t'])
        } else {
            trimmed
        };
        let content_start = line_end - content.len();
        job.append(&text[rendered..range.start], 0., body.clone());
        job.append(&text[range.start..content_start], 0., marker.clone());
        job.append(
            title,
            0.,
            TextFormat::simple(
                FontId::new(
                    [32., 28., 24., 22., 20., 18.][hashes - 1],
                    FontFamily::Name("heading".into()),
                ),
                color,
            ),
        );
        job.append(
            &text[content_start + title.len()..line_end],
            0.,
            marker.clone(),
        );
        rendered = line_end;
    }
    job.append(&text[rendered..], 0., body);
    job
}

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
        let selection = self.selection.clone();
        let id = self.id;
        let mut layouter = |ui: &Ui, buffer: &dyn egui::TextBuffer, width| {
            let editing = ui.memory(|m| m.has_focus(id)).then_some(&selection);
            let job =
                live_heading_layout(buffer.as_str(), editing, ui.visuals().text_color(), width);
            ui.fonts_mut(|fonts| fonts.layout_job(job))
        };
        let output = TextEdit::multiline(&mut self.text)
            .id(self.id)
            .frame(false)
            .desired_width(f32::INFINITY)
            .desired_rows(18)
            .font(egui::FontId::proportional(18.))
            .layouter(&mut layouter)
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
        if self.focus
            || self.selection != selection
            || output.response.changed()
            || output.response.gained_focus()
            || output.response.lost_focus()
        {
            ui.ctx().request_repaint();
        }
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn live_layout_preserves_source_and_only_styles_inactive_markdown_headings() {
        let source = "# Edición\n## Título ##\n#etiqueta\n\n```\n# Código\n```\n";
        let job = live_heading_layout(source, Some(&(4..4)), Color32::WHITE, 400.);
        assert_eq!(job.text, source);

        let formatted = |family: &FontFamily| {
            job.sections
                .iter()
                .filter(|section| &section.format.font_id.family == family)
                .map(|section| &source[section.byte_range.clone()])
                .collect::<Vec<_>>()
        };
        assert_eq!(formatted(&FontFamily::Name("heading".into())), ["Título"]);
        let hidden: Vec<_> = job
            .sections
            .iter()
            .filter(|section| section.format.color == Color32::TRANSPARENT)
            .map(|section| &source[section.byte_range.clone()])
            .collect();
        assert_eq!(hidden, ["## ", " ##"]);
    }
}
