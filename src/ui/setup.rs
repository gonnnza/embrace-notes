use std::io;
use std::path::Path;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::Duration;

use crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
use embrace_notes::infrastructure::github::{self, Link, Setup};
use ratatui::DefaultTerminal;
use ratatui::widgets::{Block, Paragraph, Wrap};

enum Step {
    Welcome,
    Authenticating(Receiver<Result<String, &'static str>>),
    Repository,
    Checking(Link, Receiver<Result<Option<git2::Oid>, &'static str>>),
    Invalid,
}

fn background<T: Send + 'static>(job: impl FnOnce() -> T + Send + 'static) -> Receiver<T> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(job());
    });
    rx
}

pub fn run(terminal: &mut DefaultTerminal, root: &Path) -> io::Result<()> {
    let mut step = match github::setup_state(root) {
        Setup::Configured => return Ok(()),
        Setup::FirstUse => Step::Welcome,
        Setup::Invalid => Step::Invalid,
    };
    let mut account = String::new();
    let mut input = String::new();
    let mut error = "";
    loop {
        let body = match &step {
            Step::Welcome => "1/2 · Vinculá tu cuenta de GitHub\n\nEnter para identificar tu cuenta con el agente SSH.\nNo ingreses contraseñas ni tokens.".to_owned(),
            Step::Authenticating(_) => "Verificando tu cuenta con GitHub…".to_owned(),
            Step::Repository => format!("2/2 · Cuenta: @{account}\n\nRepositorio de notas (nombre o propietario/repositorio):\n{input}▏\n\nEnter para verificar y vincular · Rama main"),
            Step::Checking(_, _) => "Verificando acceso al repositorio…".to_owned(),
            Step::Invalid => "La configuración de GitHub de esta carpeta no es válida.\nRevisá el remoto embrace y la configuración de Git antes de reabrir.".to_owned(),
        };
        terminal.draw(|frame| {
            let text = format!("{body}\n\nEsc para trabajar solo en local\n\n{error}");
            frame.render_widget(
                Paragraph::new(text)
                    .block(Block::bordered().title(" Embrace Notes · GitHub "))
                    .wrap(Wrap { trim: false }),
                frame.area(),
            );
        })?;
        match &step {
            Step::Authenticating(rx) => match rx.try_recv() {
                Ok(Ok(login)) => {
                    account = login;
                    step = Step::Repository;
                    continue;
                }
                Ok(Err(message)) => {
                    error = message;
                    step = Step::Welcome;
                    continue;
                }
                Err(TryRecvError::Disconnected) => {
                    error = "Se interrumpió la verificación. Volvé a intentar.";
                    step = Step::Welcome;
                    continue;
                }
                Err(TryRecvError::Empty) => (),
            },
            Step::Checking(link, rx) => match rx.try_recv() {
                Ok(result) => match result.and_then(|tip| link.save(root, tip)) {
                    Ok(()) => return Ok(()),
                    Err(message) => {
                        error = message;
                        step = Step::Repository;
                        continue;
                    }
                },
                Err(TryRecvError::Disconnected) => {
                    error = "Se interrumpió la verificación del repositorio.";
                    step = Step::Repository;
                    continue;
                }
                Err(TryRecvError::Empty) => (),
            },
            _ => (),
        }
        if matches!(step, Step::Authenticating(_) | Step::Checking(..))
            && !event::poll(Duration::from_millis(100))?
        {
            continue;
        }
        let Event::Key(key) = event::read()? else {
            continue;
        };
        if key.kind == KeyEventKind::Release
            || key
                .modifiers
                .intersects(KeyModifiers::ALT | KeyModifiers::CONTROL)
        {
            continue;
        }
        match (&step, key.code) {
            (_, KeyCode::Esc) => return Ok(()),
            (Step::Welcome, KeyCode::Enter) => {
                error = "";
                step = Step::Authenticating(background(github::authenticate));
            }
            (Step::Repository, KeyCode::Char(c))
                if input.len() < 140 && (c.is_ascii_alphanumeric() || "-_./".contains(c)) =>
            {
                input.push(c);
                error = "";
            }
            (Step::Repository, KeyCode::Backspace) => {
                input.pop();
                error = "";
            }
            (Step::Repository, KeyCode::Enter) => match Link::new(&account, &input) {
                Ok(link) => {
                    error = "";
                    let check = link.clone();
                    step = Step::Checking(link, background(move || check.verify()));
                }
                Err(message) => error = message,
            },
            _ => (),
        }
    }
}
