use super::layout::primary;
use super::*;
use egui::{ScrollArea, TextEdit, Ui};
use embrace_notes::application::sync::Conflict;
use std::sync::mpsc::{self, Receiver, TryRecvError};

pub(super) fn label(status: &SyncStatus) -> String {
    match status {
        SyncStatus::LocalOnly => "Solo local",
        SyncStatus::Ready => "Remoto configurado",
        SyncStatus::Sending => "Guardado local · enviando…",
        SyncStatus::Receiving => "Consultando cambios remotos…",
        SyncStatus::Incoming => "Cambios remotos pendientes · terminá la edición para aplicarlos",
        SyncStatus::Recovery => "Integración interrumpida · F4 para revisar",
        SyncStatus::Review => "Recepción detenida · revisá la copia local y pulsá F4",
        SyncStatus::Offline => "Fallo de conexión · revisá la red · F5 o reintento automático",
        SyncStatus::Synced => "Cambios guardados sincronizados",
        SyncStatus::Pending => "Sincronización pendiente · revisá el remoto · F5 para reintentar",
        SyncStatus::Rejected => "Envío rechazado · revisá el remoto · F5 para reintentar",
        SyncStatus::AccessDenied => {
            "Envío pendiente · revisá el acceso a GitHub · F5 para reintentar"
        }
        SyncStatus::Conflicted(paths) => {
            return format!("Conflictos: {} · F6 para resolver", paths.join(", "));
        }
        SyncStatus::QueueError => {
            "Solo local · no se pudo registrar el envío, revisá el repositorio"
        }
    }
    .into()
}

type Job<T> = Receiver<Result<T, &'static str>>;

#[derive(Default)]
pub enum Setup {
    #[default]
    Start,
    Connecting {
        result: Job<(github::Link, Option<git2::Oid>)>,
        updates: Receiver<github::Progress>,
        progress: Option<github::Progress>,
    },
    Invalid,
}

fn background<T: Send + 'static>(
    job: impl FnOnce() -> Result<T, &'static str> + Send + 'static,
) -> Job<T> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(job());
    });
    rx
}

fn poll<T>(ui: &mut Ui, rx: &Job<T>) -> io::Result<Option<T>> {
    ui.spinner();
    ui.ctx().request_repaint_after(Duration::from_millis(100));
    match rx.try_recv() {
        Ok(value) => value.map(Some).map_err(io::Error::other),
        Err(TryRecvError::Empty) => Ok(None),
        Err(_) => Err(io::Error::other("Se interrumpió la verificación.")),
    }
}

pub(super) struct Resolution {
    conflicts: Vec<Conflict>,
    choices: Vec<(PathBuf, Option<String>)>,
    index: usize,
}

impl Workspace {
    pub fn apply(&mut self) -> io::Result<()> {
        let affected = self
            .page
            .as_ref()
            .is_some_and(|p| self.book.incoming_affects(&p.path).unwrap_or(true));
        if affected && (self.dirty() || self.page.as_ref().is_some_and(|p| p.fresh)) {
            return Ok(());
        }
        self.book.apply_received()?;
        self.refresh()?;
        if affected && let Some(page) = self.page.take() {
            match self.book.open_relative(&page.path) {
                Ok(file) => self.page = Some(Page::new(page.path, file, 0, false)),
                Err(e) if e.kind() == io::ErrorKind::NotFound => (),
                Err(e) => return Err(e),
            }
        }
        Ok(())
    }

    pub fn receive(&mut self) -> io::Result<()> {
        if self.book.sync_status() == SyncStatus::Recovery {
            self.require_clean()?;
            self.dialog = Some(Dialog::Recover);
        } else {
            self.book.receive();
        }
        Ok(())
    }

    pub fn conflicts(&mut self) -> io::Result<()> {
        self.require_clean()?;
        let conflicts = self.book.conflicts()?;
        if conflicts.is_empty() {
            return Err(io::Error::other("No hay conflictos pendientes."));
        }
        self.dialog = Some(Dialog::Resolve(Resolution {
            conflicts,
            choices: vec![],
            index: 0,
        }));
        Ok(())
    }

    pub(super) fn sync_panel(&mut self, ui: &mut Ui, recover: bool) -> io::Result<bool> {
        ui.heading("GitHub");
        let status = self.book.sync_status();
        ui.label(label(&status));
        if recover {
            ui.label("Se comprobarán todas las rutas. La recuperación se detendrá ante cambios inesperados.");
            if primary(ui, "Verificar y continuar") {
                self.book.apply_received()?;
                self.page = None;
                self.refresh()?;
                return Ok(true);
            }
            return Ok(false);
        }
        if let Some(login) = &self.account {
            ui.strong(login);
        }
        if github::browser_available(&self.root)
            && ui.button("Volver a iniciar sesión con GitHub").clicked()
        {
            self.dialog = Some(Dialog::Reauth(Setup::Start));
            return Ok(true);
        }
        if ui.button("Recibir cambios   F4").clicked() {
            self.receive()?;
            return Ok(true);
        }
        if ui.button("Reintentar envío   F5").clicked() {
            self.book.retry_sync();
            return Ok(true);
        }
        if matches!(status, SyncStatus::Conflicted(_)) && primary(ui, "Resolver conflictos   F6") {
            self.conflicts()?;
            return Ok(true);
        }
        Ok(false)
    }
}

impl Setup {
    pub(super) fn show(&mut self, ui: &mut Ui, root: &Path) -> io::Result<bool> {
        let enter = ui.input(|i| i.key_pressed(Key::Enter));
        match self {
            Setup::Start => {
                if github::browser_available(root) {
                    ui.label("Autorizá Embrace en el navegador. Crearemos o reutilizaremos tu repositorio privado EmbraceNotes automáticamente.");
                    if let Some(url) = github::install_url() {
                        ui.hyperlink_to("Instalar o revisar el acceso de Embrace en GitHub", url);
                    }
                } else {
                    ui.label("Usaremos tu sesión de GitHub o abriremos el navegador para iniciar sesión. Embrace creará o usará tu repositorio privado EmbraceNotes.");
                }
                if primary(ui, "Iniciar sesión con GitHub") || enter {
                    let root = root.to_owned();
                    let (tx, updates) = mpsc::channel();
                    let result = background(move || {
                        github::connect(&root, |step| {
                            let _ = tx.send(step);
                        })
                    });
                    *self = Setup::Connecting {
                        result,
                        updates,
                        progress: None,
                    };
                    ui.ctx().request_repaint();
                }
            }
            Setup::Connecting {
                result,
                updates,
                progress,
            } => {
                const DEVICE_URL: &str = "https://github.com/login/device";
                for update in updates.try_iter() {
                    match &update {
                        github::Progress::Browser(url) => {
                            ui.ctx().open_url(egui::OpenUrl::new_tab(url));
                        }
                        github::Progress::DeviceCode(_) => {
                            ui.ctx().open_url(egui::OpenUrl::new_tab(DEVICE_URL));
                        }
                        github::Progress::Repository(_) => {}
                    }
                    *progress = Some(update);
                }
                match progress {
                    Some(github::Progress::Browser(url)) => {
                        ui.label("Autorizá Embrace en el navegador y volvé a esta ventana.");
                        ui.hyperlink_to("Abrir GitHub de nuevo", url.as_str());
                    }
                    Some(github::Progress::DeviceCode(code)) => {
                        ui.label("Ingresá este código en GitHub y autorizá la conexión:");
                        ui.horizontal(|ui| {
                            ui.heading(code.as_str());
                            if ui.button("Copiar código").clicked() {
                                ui.ctx().copy_text(code.clone());
                            }
                            ui.hyperlink_to("Abrir GitHub", DEVICE_URL);
                        });
                    }
                    Some(github::Progress::Repository(path)) => {
                        ui.label(format!("Conectando con {path}…"));
                    }
                    None => {
                        ui.label("Identificando tu cuenta de GitHub…");
                    }
                }
                let completed = poll(ui, result);
                if matches!(completed, Ok(None)) {
                    return Ok(false);
                }
                *self = Setup::Start;
                if let Some((link, tip)) = completed? {
                    link.save(root, tip).map_err(io::Error::other)?;
                    if github::setup_state(root) != github::Setup::Configured
                        || github::linked_account(root).is_none()
                    {
                        *self = Setup::Invalid;
                        return Err(io::Error::other(
                            "GitHub autorizó la cuenta, pero la configuración Git local no coincide con la vinculación. Revisá el remoto embrace y las reglas insteadOf.",
                        ));
                    }
                    return Ok(true);
                }
            }
            Setup::Invalid => {
                ui.label("Revisá la configuración Git local. El remoto embrace debe apuntar a un repositorio de GitHub por HTTPS o SSH.");
                return Ok(primary(ui, "Volver a comprobar"));
            }
        }
        Ok(false)
    }
}

impl Workspace {
    pub(super) fn compare(&mut self, ui: &mut Ui, state: &mut Resolution) -> io::Result<bool> {
        let total = state.conflicts.len();
        let index = state.index;
        let conflict = &state.conflicts[index];
        let height = ui.ctx().content_rect().height() * 0.42;
        ui.heading(format!(
            "Conflicto {} de {total}  ·  {}",
            index + 1,
            conflict.path.display()
        ));
        if let Some((_, choice)) = state.choices.get_mut(index) {
            if let Some(text) = choice {
                ScrollArea::vertical().max_height(height).show(ui, |ui| {
                    ui.add(
                        TextEdit::multiline(text)
                            .id_salt(index)
                            .desired_width(f32::INFINITY),
                    );
                });
            } else {
                ui.label("Esta resolución eliminará la nota.");
            }
            if ui.button("Volver a comparar").clicked() {
                state.choices.pop();
                return Ok(false);
            }
            if index + 1 < total {
                if primary(ui, "Siguiente sin guardar") {
                    state.index += 1;
                }
            } else {
                ui.label("Ctrl+G para guardar todas las resoluciones.");
                if ui.input_mut(|i| i.consume_key(Modifiers::CTRL, Key::G)) {
                    self.book.resolve(&state.choices)?;
                    self.page = None;
                    self.refresh()?;
                    return Ok(true);
                }
            }
        } else {
            ui.columns(2, |cols| {
                for (i, (label, text)) in [("Local", &conflict.local), ("Remota", &conflict.remote)]
                    .into_iter()
                    .enumerate()
                {
                    let col = &mut cols[i];
                    if primary(col, label) {
                        state.choices.push((conflict.path.clone(), text.clone()));
                    }
                    ScrollArea::vertical()
                        .id_salt(i)
                        .max_height(height)
                        .show(col, |ui| {
                            ui.label(text.as_deref().unwrap_or("(nota eliminada)"))
                        });
                }
            });
            if ui.button("Combinar y editar").clicked() {
                let text = [conflict.local.as_deref(), conflict.remote.as_deref()]
                    .into_iter()
                    .flatten()
                    .collect::<Vec<_>>()
                    .join("\n");
                state.choices.push((conflict.path.clone(), Some(text)));
            }
        }
        Ok(false)
    }
}
