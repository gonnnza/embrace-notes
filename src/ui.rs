mod dialogs;
mod editor;
mod layout;
mod sync;

use dialogs::{Dialog, Name};
use editor::Page;
use eframe::egui::{self, Context, Key, Modifiers, ViewportCommand};
use embrace_notes::{
    application::{search::SearchField, sync::SyncStatus},
    infrastructure::{
        filesystem::{Entry, Notebook},
        github,
    },
};
use std::{
    io,
    path::{Path, PathBuf},
    time::Duration,
};

pub enum App {
    Link {
        root: PathBuf,
        setup: sync::Setup,
        error: String,
    },
    Ready(Box<Workspace>),
}

impl App {
    pub fn new(ctx: &Context, root: PathBuf) -> io::Result<Self> {
        layout::style(ctx);
        let setup = match github::setup_state(&root) {
            github::Setup::Configured if github::linked_account(&root).is_some() => {
                return Ok(Self::Ready(Box::new(Workspace::new(root)?)));
            }
            github::Setup::FirstUse => sync::Setup::Start,
            github::Setup::Configured if github::configured_path(&root).is_some() => {
                sync::Setup::Start
            }
            _ => sync::Setup::Invalid,
        };
        Ok(Self::Link {
            root,
            setup,
            error: String::new(),
        })
    }

    fn frame(&mut self, ctx: &Context) {
        match self {
            Self::Ready(workspace) => workspace.frame(ctx),
            Self::Link { root, setup, error } => {
                let done = layout::link_screen(ctx, root, setup, error);
                if done {
                    match Self::new(ctx, root.clone()) {
                        Ok(next) => *self = next,
                        Err(e) => *error = e.to_string(),
                    }
                    ctx.request_repaint();
                }
            }
        }
    }
}

pub struct Workspace {
    root: PathBuf,
    book: Notebook,
    entries: Vec<Entry>,
    page: Option<Page>,
    dialog: Option<Dialog>,
    notice: String,
    sidebar: bool,
    closing: bool,
    account: Option<String>,
}

#[derive(Clone)]
enum Destination {
    Open(PathBuf, usize),
    Create(String),
    Home,
    Quit,
}

impl Workspace {
    fn new(root: PathBuf) -> io::Result<Self> {
        let book = Notebook::open(&root)?;
        Ok(Self {
            entries: book.list()?,
            account: book.linked_account(),
            root,
            book,
            page: None,
            sidebar: true,
            closing: false,
            notice: String::new(),
            dialog: None,
        })
    }

    fn refresh(&mut self) -> io::Result<()> {
        self.entries = match self.book.list() {
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                self.book.to_root();
                self.book.list()?
            }
            result => result?,
        };
        Ok(())
    }

    fn dirty(&self) -> bool {
        self.page.as_ref().is_some_and(Page::dirty)
    }

    fn require_clean(&self) -> io::Result<()> {
        if self.dirty() {
            return Err(io::Error::other(
                "Guardá con Ctrl+G o descartá el borrador antes de continuar.",
            ));
        }
        Ok(())
    }

    fn navigate(&mut self, dest: Destination) -> io::Result<()> {
        if let Destination::Open(path, line) = &dest
            && let Some(page) = &mut self.page
            && page.path == *path
        {
            page.jump(*line);
            return Ok(());
        }
        if self.dirty() {
            match &dest {
                Destination::Open(path, _) => {
                    self.book.open_relative(path)?;
                }
                Destination::Create(name) => {
                    self.book.note(name, true)?;
                }
                _ => (),
            }
            self.dialog = Some(Dialog::Discard(dest));
            Ok(())
        } else {
            self.go(dest)
        }
    }

    fn go(&mut self, dest: Destination) -> io::Result<()> {
        self.page = match dest {
            Destination::Open(path, line) => {
                let file = self.book.open_relative(&path).map_err(|e| {
                    io::Error::new(
                        e.kind(),
                        format!("No se pudo abrir {}: {e}", path.display()),
                    )
                })?;
                Some(Page::new(path, file, line, false))
            }
            Destination::Create(name) => Some(Page::new(
                self.book.current().join(&name),
                self.book.note(&name, true)?,
                0,
                true,
            )),
            Destination::Home => None,
            Destination::Quit => {
                self.closing = true;
                None
            }
        };
        self.notice.clear();
        Ok(())
    }

    fn shortcuts(&mut self, ctx: &Context) -> io::Result<()> {
        let ctrl = |key| ctx.input_mut(|i| i.consume_key(Modifiers::CTRL, key));
        let key = |key| ctx.input_mut(|i| i.consume_key(Modifiers::NONE, key));
        if ctrl(Key::N) {
            self.name(Name::Note);
        } else if ctrl(Key::F) {
            self.search(SearchField::Content, false);
        } else if ctrl(Key::K) {
            self.search(SearchField::Title, false);
        } else if key(Key::F4) {
            self.receive()?;
        } else if key(Key::F5) {
            self.book.retry_sync();
        } else if key(Key::F6) {
            self.conflicts()?;
        } else if key(Key::Escape) {
            self.navigate(Destination::Home)?;
        } else if let Some(page) = &mut self.page {
            if ctrl(Key::G) {
                page.save()?;
                self.notice.clear();
                self.refresh()?;
            } else if ctrl(Key::S) {
                self.notice = "Para guardar usá Ctrl+G.".into();
            } else if ctrl(Key::L) {
                self.search(SearchField::Title, true);
            } else if ctrl(Key::O) {
                let target = page.target()?;
                self.navigate(Destination::Open(target, 0))?;
            } else if key(Key::F7) {
                self.backlinks()?;
            } else if key(Key::F9) {
                self.history()?;
            }
        }
        Ok(())
    }

    fn report(&mut self, result: io::Result<()>) {
        if let Err(error) = result {
            self.notice = error.to_string();
        }
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        self.frame(ctx);
    }
}

impl Workspace {
    fn frame(&mut self, ctx: &Context) {
        if self.closing {
            ctx.send_viewport_cmd(ViewportCommand::Close);
            return;
        }
        if ctx.input(|i| i.viewport().close_requested())
            && (self.dirty() || matches!(self.dialog, Some(Dialog::Resolve(_))))
        {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            if self.dirty() {
                self.dialog = Some(Dialog::Discard(Destination::Quit));
            }
        }
        self.book.poll_sync();
        let status = self.book.sync_status();
        if status != SyncStatus::LocalOnly {
            ctx.request_repaint_after(Duration::from_millis(500));
        }
        if self.dialog.is_none() {
            if status == SyncStatus::Incoming {
                let result = self.apply();
                self.report(result);
            }
            let result = self.shortcuts(ctx);
            self.report(result);
        }
        self.layout(ctx);
        if let Some(dialog) = self.dialog.take() {
            self.show_dialog(ctx, dialog);
        }
        if self.closing {
            ctx.request_repaint();
        }
    }
}

fn title(path: &Path) -> &str {
    path.file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, RawInput, ViewportEvent};

    fn key(key: Key, modifiers: Modifiers) -> Event {
        Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        }
    }

    fn render(
        app: &mut Workspace,
        ctx: &Context,
        events: Vec<Event>,
        close: bool,
    ) -> egui::FullOutput {
        let mut input = RawInput {
            events,
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(900., 640.),
            )),
            ..Default::default()
        };
        if close {
            input
                .viewports
                .get_mut(&egui::ViewportId::ROOT)
                .unwrap()
                .events
                .push(ViewportEvent::Close);
        }
        ctx.run(input, |ctx| app.frame(ctx))
    }

    #[test]
    fn setup_requires_link_and_opens_each_github_authorization_once() {
        let root = tempfile::tempdir().unwrap();
        let ctx = Context::default();
        let mut app = App::new(&ctx, root.path().to_owned()).unwrap();
        let _ = ctx.run(
            RawInput {
                events: vec![key(Key::Escape, Modifiers::NONE)],
                ..Default::default()
            },
            |ctx| app.frame(ctx),
        );
        let App::Link { setup, .. } = &mut app else {
            panic!("Esc bypassed the required login")
        };
        let (tx, updates) = std::sync::mpsc::channel();
        let (_pending, result) = std::sync::mpsc::channel();
        *setup = sync::Setup::Connecting {
            result,
            updates,
            progress: None,
        };
        let browser = "https://github.com/login/oauth/authorize?client_id=example";
        for (progress, expected_url) in [
            (github::Progress::Browser(browser.into()), browser),
            (
                github::Progress::DeviceCode("ABCD-1234".into()),
                "https://github.com/login/device",
            ),
        ] {
            tx.send(progress).unwrap();
            for expected in [1, 0] {
                let output = ctx.run(RawInput::default(), |ctx| app.frame(ctx));
                assert_eq!(output.platform_output.commands.iter().filter(|cmd| matches!(cmd, egui::OutputCommand::OpenUrl(url) if url.url == expected_url)).count(), expected);
            }
        }
        assert!(!root.path().join(".git").exists());
    }

    #[test]
    fn native_shortcuts_and_close_protect_the_draft() {
        let root = tempfile::tempdir().unwrap();
        let file = root.path().join("Ideas.md");
        let ctx = Context::default();
        layout::style(&ctx);
        let mut app = Workspace::new(root.path().to_owned()).unwrap();
        let frame = |app: &mut Workspace, events| render(app, &ctx, events, false);
        frame(&mut app, vec![]);
        frame(&mut app, vec![key(Key::N, Modifiers::CTRL)]);
        frame(&mut app, vec![]);
        frame(&mut app, vec![Event::Text("Ideas".into())]);
        frame(&mut app, vec![key(Key::Enter, Modifiers::NONE)]);
        assert!(app.page.is_some(), "{}", app.notice);
        frame(&mut app, vec![]);
        frame(&mut app, vec![]);
        assert!(ctx.wants_keyboard_input());
        frame(&mut app, vec![Event::Paste("Línea uno\nDos".into())]);
        assert!(app.dirty());
        frame(&mut app, vec![key(Key::S, Modifiers::CTRL)]);
        assert!(!file.exists());
        frame(&mut app, vec![key(Key::G, Modifiers::CTRL)]);
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "Línea uno\nDos");
        frame(&mut app, vec![Event::Text("!".into())]);
        render(&mut app, &ctx, vec![], true);
        assert!(matches!(
            app.dialog,
            Some(Dialog::Discard(Destination::Quit))
        ));
        frame(&mut app, vec![key(Key::Escape, Modifiers::NONE)]);
        assert!(app.dirty() && !app.closing);
        assert_eq!(std::fs::read_to_string(file).unwrap(), "Línea uno\nDos");
    }

    #[test]
    fn markdown_heading_previews_when_leaving_the_line_without_saving() {
        let root = tempfile::tempdir().unwrap();
        let file = root.path().join("Local.md");
        std::fs::write(&file, "").unwrap();
        let ctx = Context::default();
        layout::style(&ctx);
        let mut app = Workspace::new(root.path().to_owned()).unwrap();
        app.go(Destination::Open("Local.md".into(), 0)).unwrap();
        render(&mut app, &ctx, vec![], false);
        let is_heading = |output: egui::FullOutput| {
            output.shapes.iter().any(|shape| match &shape.shape {
                egui::Shape::Text(text) => text.galley.job.sections.iter().any(|section| {
                    section.format.font_id.size == 32.
                        && &text.galley.text()[section.byte_range.clone()] == "Título"
                }),
                _ => false,
            })
        };
        render(&mut app, &ctx, vec![Event::Text("# Título".into())], false);
        assert!(!is_heading(render(&mut app, &ctx, vec![], false)));
        render(
            &mut app,
            &ctx,
            vec![key(Key::Enter, Modifiers::NONE)],
            false,
        );
        assert!(is_heading(render(&mut app, &ctx, vec![], false)));
        render(
            &mut app,
            &ctx,
            vec![key(Key::ArrowUp, Modifiers::NONE)],
            false,
        );
        assert!(!is_heading(render(&mut app, &ctx, vec![], false)));
        assert!(app.dirty());
        assert_eq!(std::fs::read_to_string(file).unwrap(), "");
    }

    #[test]
    fn deletion_waits_for_explicit_confirmation_and_cancel_keeps_the_note() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("Local.md");
        std::fs::write(&path, "Local").unwrap();
        let ctx = Context::default();
        layout::style(&ctx);
        let mut app = Workspace::new(root.path().to_owned()).unwrap();
        app.go(Destination::Open("Local.md".into(), 0)).unwrap();

        app.dialog = Some(Dialog::Delete("Local.md".into()));
        render(&mut app, &ctx, vec![], false);
        render(
            &mut app,
            &ctx,
            vec![key(Key::Enter, Modifiers::NONE)],
            false,
        );
        assert!(path.exists());
        render(
            &mut app,
            &ctx,
            vec![key(Key::Escape, Modifiers::NONE)],
            false,
        );
        assert!(app.dialog.is_none() && app.page.is_some());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "Local");

        app.dialog = Some(Dialog::Delete("Local.md".into()));
        render(&mut app, &ctx, vec![], false);
        let output = render(&mut app, &ctx, vec![], false);
        let pos = output
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Text(text) if text.galley.text() == "Eliminar definitivamente" => {
                    Some(text.pos + text.galley.rect.center().to_vec2())
                }
                _ => None,
            })
            .expect("confirmation button label");
        for pressed in [true, false] {
            render(
                &mut app,
                &ctx,
                vec![
                    Event::PointerMoved(pos),
                    Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::NONE,
                    },
                ],
                false,
            );
        }
        assert!(app.dialog.is_none() && app.page.is_none());
        assert!(!path.exists() && app.entries.is_empty());
    }

    #[test]
    fn missing_destination_and_failed_write_preserve_the_page() {
        let root = tempfile::tempdir().unwrap();
        let file = root.path().join("Local.md");
        std::fs::write(&file, "Local").unwrap();
        let ctx = Context::default();
        layout::style(&ctx);
        let mut app = Workspace::new(root.path().to_owned()).unwrap();
        app.go(Destination::Open("Local.md".into(), 0)).unwrap();
        app.page.as_mut().unwrap().restore("Draft");
        assert!(
            app.navigate(Destination::Open("Missing.md".into(), 0))
                .is_err()
        );
        std::fs::write(&file, "External").unwrap();
        render(&mut app, &ctx, vec![key(Key::G, Modifiers::CTRL)], false);
        assert!(app.dirty());
        assert!(!app.notice.is_empty());
        assert_eq!(std::fs::read_to_string(file).unwrap(), "External");
        app.navigate(Destination::Home).unwrap();
        assert!(matches!(
            app.dialog,
            Some(Dialog::Discard(Destination::Home))
        ));
    }
}
