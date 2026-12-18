use super::layout::{primary, row};
use super::*;
use egui::{Modal, ScrollArea, TextEdit, Ui};
use embrace_notes::{
    application::search::{Query, SearchResults},
    infrastructure::filesystem::{TrashedNote, Version},
};

pub(super) enum Name {
    Note,
    Folder,
    Rename(String),
    Move(String),
}

pub(super) enum Dialog {
    Name(Name, String, bool),
    Discard(Destination),
    Delete(String),
    Trash(Vec<TrashedNote>),
    Backlinks(Vec<PathBuf>),
    History(Vec<Version>, usize),
    Search {
        field: SearchField,
        link: bool,
        query: String,
        results: SearchResults,
        focus: bool,
    },
    Sync,
    Recover,
    Resolve(sync::Resolution),
}

impl Workspace {
    pub(super) fn name(&mut self, action: Name) {
        let value = match &action {
            Name::Rename(old) => old.clone(),
            Name::Move(old) => self.book.current().join(old).display().to_string(),
            _ => String::new(),
        };
        self.dialog = Some(Dialog::Name(action, value, true));
    }

    pub fn search(&mut self, field: SearchField, link: bool) {
        self.dialog = Some(Dialog::Search {
            field,
            link,
            query: String::new(),
            results: Default::default(),
            focus: true,
        });
    }

    pub fn history(&mut self) -> io::Result<()> {
        self.require_clean()?;
        if let Some(page) = &self.page {
            self.dialog = Some(Dialog::History(self.book.history(&page.path)?, 0));
        }
        Ok(())
    }

    pub fn backlinks(&mut self) -> io::Result<()> {
        if let Some(page) = &self.page {
            self.dialog = Some(Dialog::Backlinks(self.book.backlinks(&page.path)?));
        }
        Ok(())
    }

    pub fn trash(&mut self) -> io::Result<()> {
        self.dialog = Some(Dialog::Trash(self.book.trash_entries()?));
        Ok(())
    }

    fn submit(&mut self, action: &Name, value: &str) -> io::Result<()> {
        let note = || {
            if value.ends_with(".md") {
                value.to_owned()
            } else {
                format!("{value}.md")
            }
        };
        match action {
            Name::Note => return self.navigate(Destination::Create(note())),
            Name::Folder => self.book.create_folder(value)?,
            Name::Rename(old) => {
                self.require_clean()?;
                self.book.rename_folder(old, value)?;
                self.page = None;
            }
            Name::Move(old) => {
                self.require_clean()?;
                let target = PathBuf::from(note());
                self.book.move_note(old, &target)?;
                self.page = None;
                self.refresh()?;
                return self.go(Destination::Open(target, 0));
            }
        }
        self.refresh()
    }

    pub(super) fn show_dialog(&mut self, ctx: &Context, mut dialog: Dialog) {
        let mut cancel = ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape));
        let modal = Modal::new(egui::Id::new("dialog")).show(ctx, |ui| {
            ui.set_width((ctx.content_rect().width() - 100.).min(
                if matches!(dialog, Dialog::Resolve(_)) {
                    880.
                } else {
                    480.
                },
            ));
            ui.spacing_mut().item_spacing.y = 10.;
            let result = self.dialog_content(ui, &mut dialog);
            if let Err(error) = &result {
                self.notice = error.to_string();
            }
            if !self.notice.is_empty() {
                ui.colored_label(ui.visuals().error_fg_color, &self.notice);
            }
            cancel |= ui
                .button(if matches!(dialog, Dialog::Discard(_)) {
                    "Seguir editando"
                } else {
                    "Cerrar  ·  Esc"
                })
                .clicked();
            matches!(result, Ok(true))
        });
        if !cancel && !modal.inner && self.dialog.is_none() {
            self.dialog = Some(dialog);
        } else if self.dialog.is_none() {
            self.notice.clear();
            if let Some(page) = &mut self.page {
                page.focus = true;
            }
            ctx.request_repaint();
        }
    }

    fn dialog_content(&mut self, ui: &mut Ui, dialog: &mut Dialog) -> io::Result<bool> {
        let enter = ui.input(|i| i.key_pressed(Key::Enter));
        let height = ui.ctx().content_rect().height() * 0.45;
        match dialog {
            Dialog::Discard(dest) => {
                ui.heading("Cambios sin guardar");
                ui.label("Si continuás, perderás los cambios de esta nota. Para guardarlos, volvé al editor y pulsá Ctrl+G.");
                if primary(ui, "Descartar y continuar") {
                    self.go(dest.clone())?;
                    return Ok(true);
                }
            }
            Dialog::Name(action, value, focus) => {
                ui.heading(match action {
                    Name::Note => "Nueva nota",
                    Name::Folder => "Nueva carpeta",
                    Name::Rename(_) => "Renombrar carpeta",
                    Name::Move(_) => "Mover o renombrar nota",
                });
                if matches!(action, Name::Move(_)) {
                    ui.label("Ruta desde la raíz, por ejemplo trabajo/Ideas.md");
                } else {
                    ui.weak(format!("En /{}", self.book.current().display()));
                }
                let input = ui.add(
                    TextEdit::singleline(value)
                        .desired_width(f32::INFINITY)
                        .hint_text("Nombre"),
                );
                if std::mem::take(focus) {
                    input.request_focus();
                }
                if primary(ui, "Aceptar") || enter {
                    self.submit(action, value.trim())?;
                    return Ok(true);
                }
            }
            Dialog::Delete(name) => {
                ui.heading("¿Enviar a la papelera?");
                let path = self.book.current().join(&*name);
                ui.label(path.display().to_string());
                if primary(ui, "Enviar a la papelera") {
                    if self.page.as_ref().is_some_and(|p| p.path == path) {
                        self.require_clean()?;
                        self.book.trash_note(name)?;
                        self.page = None;
                    } else {
                        self.book.trash_note(name)?;
                    }
                    self.refresh()?;
                    return Ok(true);
                }
            }
            Dialog::Trash(notes) => {
                ui.heading("Papelera");
                if notes.is_empty() {
                    ui.weak("No hay notas eliminadas.");
                }
                let selected = ScrollArea::vertical()
                    .max_height(height)
                    .show(ui, |ui| {
                        notes.iter().find(|note| {
                            row(
                                ui,
                                format!("Restaurar   ·   {}", note.original().display()),
                                false,
                            )
                        })
                    })
                    .inner;
                if let Some(note) = selected {
                    self.book.restore_note(note)?;
                    self.refresh()?;
                    return Ok(true);
                }
            }
            Dialog::Backlinks(paths) => {
                ui.heading("Enlaces entrantes");
                if paths.is_empty() {
                    ui.weak("Ninguna nota enlaza a esta página.");
                }
                let selected = ScrollArea::vertical()
                    .max_height(height)
                    .show(ui, |ui| {
                        paths
                            .iter()
                            .find(|p| row(ui, p.display().to_string(), false))
                    })
                    .inner;
                if let Some(path) = selected {
                    self.navigate(Destination::Open(path.clone(), 0))?;
                    return Ok(true);
                }
            }
            Dialog::History(versions, index) => {
                ui.heading("Historial local");
                if versions.is_empty() {
                    ui.weak("Sin versiones anteriores.");
                    return Ok(false);
                }
                ScrollArea::vertical()
                    .max_height(height * 0.35)
                    .id_salt("versions")
                    .show(ui, |ui| {
                        for (i, version) in versions.iter().enumerate() {
                            ui.selectable_value(index, i, &version.label);
                        }
                    });
                ui.separator();
                ScrollArea::vertical()
                    .max_height(height * 0.65)
                    .show(ui, |ui| ui.label(&versions[*index].text));
                if primary(ui, "Cargar en el editor sin guardar") {
                    self.page.as_mut().unwrap().restore(&versions[*index].text);
                    return Ok(true);
                }
            }
            Dialog::Search {
                field,
                query,
                link,
                results,
                focus,
            } => {
                ui.heading(if *link {
                    "Insertar enlace"
                } else {
                    "Buscar notas"
                });
                let changed = ui
                    .horizontal(|ui| {
                        let a = ui.selectable_value(field, SearchField::Title, "Título");
                        let b = ui.selectable_value(field, SearchField::Content, "Contenido");
                        a.changed() || b.changed()
                    })
                    .inner;
                let input = ui.add(
                    TextEdit::singleline(query)
                        .desired_width(f32::INFINITY)
                        .hint_text("Buscar en todas las carpetas…"),
                );
                if std::mem::take(focus) || changed {
                    input.request_focus();
                }
                if changed || input.changed() || enter {
                    *results = match Query::new(*field, query) {
                        Some(q) => self.book.search(&q)?,
                        None => Default::default(),
                    };
                }
                if results.skipped > 0 {
                    ui.weak(format!("Omitidos: {}", results.skipped));
                }
                if results.hits.is_empty() && !query.is_empty() {
                    ui.weak("Sin resultados");
                }
                let hit = ScrollArea::vertical()
                    .max_height(height)
                    .show(ui, |ui| {
                        results.hits.iter().find(|hit| {
                            let mut label = hit.path.display().to_string();
                            if let Some((line, text)) = &hit.line {
                                label.push_str(&format!(":{}   {text}", line + 1));
                            }
                            row(ui, label, false)
                        })
                    })
                    .inner;
                if let Some(hit) = hit {
                    if *link {
                        self.page.as_mut().unwrap().insert_link(&hit.path)?;
                    } else {
                        self.navigate(Destination::Open(
                            hit.path.clone(),
                            hit.line.as_ref().map_or(0, |l| l.0),
                        ))?;
                    }
                    return Ok(true);
                }
            }
            Dialog::Sync => return self.sync_panel(ui, false),
            Dialog::Recover => return self.sync_panel(ui, true),
            Dialog::Resolve(resolution) => return self.compare(ui, resolution),
        }
        Ok(false)
    }
}
