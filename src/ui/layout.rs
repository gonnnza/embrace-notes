use super::*;
use egui::{Align, Button, Color32, Frame, Layout, Margin, RichText, ScrollArea, Ui, vec2};
use egui_phosphor::regular::*;

const ACCENT: Color32 = Color32::from_rgb(90, 199, 250);
const SKY: Color32 = Color32::from_rgb(137, 218, 255);
const ON_ACCENT: Color32 = Color32::from_rgb(8, 32, 47);
const TINT: Color32 = Color32::from_rgb(23, 52, 73);
const PAPER: Color32 = Color32::from_rgb(25, 25, 29);
const CANVAS: Color32 = Color32::from_rgb(32, 32, 37);
const INK: Color32 = Color32::from_rgb(235, 234, 241);

fn heading(text: &str, size: f32) -> RichText {
    RichText::new(text)
        .family(egui::FontFamily::Name("heading".into()))
        .size(size)
        .color(INK)
}

pub(super) fn style(ctx: &Context) {
    let mut fonts = egui::FontDefinitions::default();
    for (name, data) in [
        (
            "lato",
            include_bytes!("../../assets/lato/Lato-Regular.ttf").as_slice(),
        ),
        (
            "bold",
            include_bytes!("../../assets/lato/Lato-Bold.ttf").as_slice(),
        ),
    ] {
        fonts
            .font_data
            .insert(name.into(), egui::FontData::from_static(data).into());
    }
    fonts
        .families
        .get_mut(&egui::FontFamily::Proportional)
        .unwrap()
        .insert(0, "lato".into());
    egui_phosphor::add_to_fonts(&mut fonts, egui_phosphor::Variant::Regular);
    let mut bold = fonts.families[&egui::FontFamily::Proportional].clone();
    bold.insert(0, "bold".into());
    fonts
        .families
        .insert(egui::FontFamily::Name("heading".into()), bold);
    ctx.set_fonts(fonts);
    ctx.set_theme(egui::Theme::Dark);
    ctx.set_visuals(egui::Visuals::dark());
    ctx.style_mut(|s| {
        s.visuals.panel_fill = CANVAS;
        s.visuals.window_fill = Color32::from_rgb(42, 41, 49);
        s.visuals.extreme_bg_color = PAPER;
        s.visuals.faint_bg_color = Color32::from_rgb(47, 46, 55);
        s.visuals.weak_text_color = Some(Color32::from_rgb(175, 173, 187));
        s.visuals.widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
        s.visuals.widgets.hovered.weak_bg_fill = Color32::from_rgb(59, 57, 69);
        s.visuals.widgets.noninteractive.fg_stroke.color = INK;
        s.visuals.widgets.inactive.fg_stroke.color = INK;
        s.visuals.selection.bg_fill = Color32::from_rgb(24, 73, 101);
        s.visuals.selection.stroke.color = SKY;
        s.visuals.hyperlink_color = SKY;
        s.spacing.item_spacing = vec2(5., 5.);
        s.spacing.button_padding = vec2(8., 6.);
        s.spacing.interact_size.y = 30.;
        s.text_styles
            .insert(egui::TextStyle::Small, egui::FontId::proportional(13.));
        s.text_styles.insert(
            egui::TextStyle::Heading,
            egui::FontId::new(23., egui::FontFamily::Name("heading".into())),
        );
        s.text_styles
            .insert(egui::TextStyle::Body, egui::FontId::proportional(16.));
        s.text_styles
            .insert(egui::TextStyle::Button, egui::FontId::proportional(15.));
    });
}

pub(super) fn primary(ui: &mut Ui, label: &str) -> bool {
    ui.add(
        Button::new(RichText::new(label).color(ON_ACCENT))
            .fill(ACCENT)
            .corner_radius(6),
    )
    .clicked()
}

pub(super) fn row(ui: &mut Ui, label: String, active: bool) -> bool {
    let text = RichText::new(&label).color(if active { SKY } else { INK });
    ui.add_sized(
        [ui.available_width(), 32.],
        Button::selectable(active, text).right_text("").truncate(),
    )
    .on_hover_text(label)
    .clicked()
}

impl Workspace {
    pub fn layout(&mut self, ctx: &Context) {
        if self.sidebar {
            egui::SidePanel::left("navigation")
                .width_range(215.0..=360.)
                .default_width(250.)
                .frame(Frame::new().fill(PAPER).inner_margin(12))
                .show(ctx, |ui| {
                    let result = self.sidebar(ui);
                    self.report(result);
                });
        }
        egui::TopBottomPanel::top("top")
            .frame(
                Frame::new()
                    .fill(CANVAS)
                    .inner_margin(Margin::symmetric(14, 10)),
            )
            .show(ctx, |ui| self.header(ui));
        egui::TopBottomPanel::bottom("status")
            .frame(
                Frame::new()
                    .fill(PAPER)
                    .inner_margin(Margin::symmetric(16, 7)),
            )
            .show(ctx, |ui| {
                if !self.notice.is_empty() {
                    ui.horizontal_wrapped(|ui| {
                        if ui.button(X).clicked() {
                            self.notice.clear();
                        }
                        ui.colored_label(Color32::from_rgb(255, 185, 130), &self.notice);
                    });
                }
                ui.horizontal_wrapped(|ui| {
                    ui.small(super::sync::label(&self.book.sync_status()));
                    if let Some(page) = &self.page {
                        ui.separator();
                        ui.small(if page.dirty() || page.fresh {
                            "Sin guardar  ·  Ctrl+G para guardar"
                        } else {
                            "Guardado en este equipo"
                        });
                    }
                });
            });
        egui::CentralPanel::default().show(ctx, |ui| {
            let width = (ui.available_width() - 64.).min(780.);
            let gap = (ui.available_width() - width) / 2.;
            let id = self.page.as_ref().map(|p| (&p.path, p.preview));
            let scroll = ScrollArea::vertical()
                .id_salt(("document", id))
                .auto_shrink([false, false]);
            scroll.show(ui, |ui| {
                ui.horizontal_top(|ui| {
                    ui.add_space(gap);
                    ui.vertical(|ui| {
                        ui.set_width(width);
                        ui.add_space(32.);
                        if self.page.is_some() {
                            let result = self.document(ui);
                            self.report(result);
                        } else {
                            self.home(ui);
                        }
                        ui.add_space(70.);
                    });
                });
            });
        });
    }

    fn sidebar(&mut self, ui: &mut Ui) -> io::Result<()> {
        ui.horizontal(|ui| {
            Frame::new()
                .fill(ACCENT)
                .corner_radius(8)
                .inner_margin(6)
                .show(ui, |ui| {
                    ui.label(RichText::new(STACK).size(22.).color(ON_ACCENT));
                });
            ui.add_space(4.);
            ui.label(heading("Embrace", 19.));
        });
        ui.add_space(14.);
        if row(ui, format!("{HOUSE}   Inicio"), self.page.is_none()) {
            self.navigate(Destination::Home)?;
        }
        if row(ui, format!("{MAGNIFYING_GLASS}   Buscar     Ctrl+K"), false) {
            self.search(SearchField::Title, false);
        }
        if row(ui, format!("{NOTE_PENCIL}   Nueva nota"), false) {
            self.name(Name::Note);
        }
        ui.add_space(16.);
        ui.horizontal(|ui| {
            ui.weak("Páginas");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui
                    .button(FOLDER_PLUS)
                    .on_hover_text("Crear carpeta")
                    .clicked()
                {
                    self.name(Name::Folder);
                }
            });
        });
        if self.book.current() != Path::new("")
            && row(
                ui,
                format!("{ARROW_LEFT}   {}", self.book.current().display()),
                false,
            )
        {
            self.entries = self.book.up()?;
        }
        let height = (ui.available_height() - 132.).max(60.);
        ScrollArea::vertical()
            .id_salt(self.book.current())
            .max_height(height)
            .auto_shrink([false, false])
            .show(ui, |ui| self.entries(ui))
            .inner?;
        ui.separator();
        if row(ui, format!("{TRASH}   Papelera"), false) {
            self.trash()?;
        }
        if row(
            ui,
            format!(
                "{GITHUB_LOGO}   {}",
                self.account.as_deref().unwrap_or("GitHub")
            ),
            false,
        ) {
            self.dialog = Some(Dialog::Sync);
        }
        Ok(())
    }

    fn entries(&mut self, ui: &mut Ui) -> io::Result<()> {
        if self.entries.is_empty() {
            ui.weak("Carpeta vacía");
        }
        for entry in &self.entries {
            let (name, folder) = match entry {
                Entry::Folder(name) => (name, true),
                Entry::Note(name) => (name, false),
            };
            let path = self.book.current().join(name);
            let selected = self.page.as_ref().is_some_and(|p| p.path == path);
            let label = if folder {
                format!("{FOLDER}   {name}")
            } else {
                format!("{FILE_TEXT}   {}", title(&path))
            };
            let (open, action) = ui
                .horizontal(|ui| {
                    let mut action = None;
                    let open = ui
                        .allocate_ui(vec2(ui.available_width() - 40., 32.), |ui| {
                            row(ui, label, selected)
                        })
                        .inner;
                    ui.menu_button(DOTS_THREE, |ui| {
                        if ui
                            .button(if folder {
                                "Renombrar carpeta"
                            } else {
                                "Mover o renombrar"
                            })
                            .clicked()
                        {
                            action = Some(if folder {
                                Name::Rename(name.clone())
                            } else {
                                Name::Move(name.clone())
                            });
                            ui.close();
                        }
                        if !folder && ui.button("Enviar a la papelera").clicked() {
                            self.dialog = Some(Dialog::Delete(name.clone()));
                            ui.close();
                        }
                    });
                    (open, action)
                })
                .inner;
            if let Some(action) = action {
                self.name(action);
                break;
            }
            if open {
                if folder {
                    self.entries = self.book.enter(name)?;
                } else {
                    self.navigate(Destination::Open(path, 0))?;
                }
                break;
            }
        }
        Ok(())
    }

    fn header(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            if ui
                .button(SIDEBAR)
                .on_hover_text("Mostrar u ocultar barra lateral")
                .clicked()
            {
                self.sidebar = !self.sidebar;
            }
            let crumb = self
                .page
                .as_ref()
                .map_or_else(|| "Inicio".into(), |p| p.path.display().to_string());
            ui.allocate_ui(vec2((ui.available_width() - 250.).max(70.), 30.), |ui| {
                ui.add(egui::Label::new(crumb).truncate());
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if let Some(page) = &mut self.page {
                    let mut action = None;
                    ui.menu_button(DOTS_THREE, |ui| {
                        for (key, label) in [
                            (7, "Enlaces entrantes   F7"),
                            (9, "Historial   F9"),
                            (0, "Cerrar nota   Esc"),
                        ] {
                            if ui.button(label).clicked() {
                                action = Some(key);
                                ui.close();
                            }
                        }
                    });
                    if ui
                        .button(if page.preview {
                            format!("{PENCIL}  Editar")
                        } else {
                            format!("{BOOK_OPEN}  Vista previa")
                        })
                        .clicked()
                    {
                        page.preview = !page.preview;
                        page.focus = !page.preview;
                    }
                    let result = match action {
                        Some(7) => self.backlinks(),
                        Some(9) => self.history(),
                        Some(_) => self.navigate(Destination::Home),
                        None => Ok(()),
                    };
                    self.report(result);
                } else if primary(ui, &format!("{PLUS}  Nueva nota")) {
                    self.name(Name::Note);
                }
            });
        });
    }

    fn document(&mut self, ui: &mut Ui) -> io::Result<()> {
        let page = self.page.as_mut().unwrap();
        ui.label(RichText::new(FILE_TEXT).size(46.).color(SKY));
        ui.label(heading(title(&page.path), 38.));
        ui.add_space(10.);
        if !page.preview {
            let link = ui.horizontal_wrapped(|ui| page.toolbar(ui)).inner;
            if link {
                self.search(SearchField::Title, true);
                return Ok(());
            }
            ui.separator();
        }
        ui.add_space(12.);
        if let Some(path) = page.body(ui)? {
            self.navigate(Destination::Open(path, 0))?;
        }
        Ok(())
    }

    fn home(&mut self, ui: &mut Ui) {
        cover(ui);
        ui.add_space(18.);
        ui.label(heading("Mi espacio", 38.));
        ui.weak(self.root.display().to_string());
        ui.add_space(16.);
        ui.horizontal_wrapped(|ui| {
            if primary(ui, &format!("{NOTE_PENCIL}  Nueva nota")) {
                self.name(Name::Note);
            }
            if ui.button(format!("{FOLDER_PLUS}  Nueva carpeta")).clicked() {
                self.name(Name::Folder);
            }
            if ui.button(format!("{MAGNIFYING_GLASS}  Buscar")).clicked() {
                self.search(SearchField::Title, false);
            }
        });
        ui.add_space(20.);
        ui.strong(if self.book.current() == Path::new("") {
            "Mis páginas".into()
        } else {
            self.book.current().display().to_string()
        });
        ui.separator();
        if self.entries.is_empty() {
            ui.weak("Creá tu primera nota y usá Ctrl+G para guardarla.");
        } else {
            let result = self.entries(ui);
            self.report(result);
        }
    }
}

pub(super) fn link_screen(
    ctx: &Context,
    root: &Path,
    setup: &mut sync::Setup,
    error: &mut String,
) -> bool {
    let mut done = false;
    egui::CentralPanel::default().show(ctx, |ui| {
        ScrollArea::vertical().show(ui, |ui| {
            ui.add_space(((ctx.content_rect().height() - 480.) / 2.).max(14.));
            ui.horizontal_top(|ui| {
                ui.add_space(((ui.available_width() - 500.) / 2.).max(0.));
                ui.vertical(|ui| {
                    ui.set_width(500.);
                    cover(ui);
                    ui.add_space(16.);
                    ui.label(heading(&format!("{GITHUB_LOGO}  Vinculá GitHub"), 30.));
                    ui.weak(root.display().to_string());
                    ui.add_space(10.);
                    ui.label("Una vez vinculada la carpeta, podrás trabajar sin conexión.");
                    ui.add_space(12.);
                    match setup.show(ui, root) {
                        Ok(linked) => done = linked,
                        Err(e) => *error = e.to_string(),
                    }
                    if matches!(setup, sync::Setup::Connecting { .. }) {
                        error.clear();
                    }
                    if !error.is_empty() {
                        ui.colored_label(ui.visuals().error_fg_color, error.as_str());
                    }
                    if ui.button("Salir").clicked() {
                        ctx.send_viewport_cmd(ViewportCommand::Close);
                    }
                });
            });
        });
    });
    done
}

fn cover(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 138.), egui::Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, 12, TINT);
    let point = |x: f32, y: f32| rect.min + vec2(rect.width() * x, rect.height() * y);
    painter.circle_filled(point(0.72, 0.39), 33., Color32::from_rgb(216, 244, 255));
    for (height, phase, color) in [
        (0.50, 1., Color32::from_rgb(77, 164, 207)),
        (0.65, 4., Color32::from_rgb(38, 108, 149)),
        (0.82, 2., Color32::from_rgb(15, 60, 87)),
    ] {
        let mut mesh = egui::Mesh::default();
        for i in 0..=120 {
            let x = i as f32 / 120.;
            mesh.colored_vertex(
                point(
                    x,
                    height + 0.115 * (x * 8. + phase).sin() + 0.045 * (x * 17. + phase).cos(),
                ),
                color,
            );
            mesh.colored_vertex(point(x, 1.), color);
            let j = i * 2;
            if j > 0 {
                mesh.add_triangle(j - 2, j - 1, j);
                mesh.add_triangle(j, j - 1, j + 1);
            }
        }
        painter.add(mesh);
    }
}
