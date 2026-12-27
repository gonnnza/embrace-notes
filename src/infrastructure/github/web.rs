use super::{HOST, Link, configured_path, valid_login};
use std::{
    io::{BufRead, BufReader},
    path::Path,
    process::{Command, Stdio},
};

const NAME: &str = "EmbraceNotes";
const LOGIN_ERROR: &str =
    "No se pudo iniciar sesión en GitHub. Revisá la conexión y volvé a intentar.";
const GH_ERROR: &str = "No se pudo ejecutar GitHub CLI. Instalá gh y comprobá que esté en el PATH.";
const REPO_ERROR: &str =
    "No se pudo verificar el repositorio privado. Revisá la conexión y los permisos de tu cuenta.";

pub enum Progress {
    Browser(String),
    DeviceCode(String),
    Repository(String),
}

fn gh() -> Command {
    let mut cmd = Command::new("gh");
    cmd.env("GH_HOST", HOST)
        .env("GH_PROMPT_DISABLED", "1")
        .env("GH_NO_UPDATE_NOTIFIER", "1")
        .env("NO_COLOR", "1")
        .env_remove("GH_DEBUG")
        .stdin(Stdio::null());
    cmd
}

pub(super) fn token() -> Option<String> {
    let output = gh()
        .args(["auth", "token", "--hostname", HOST])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    String::from_utf8(output.stdout)
        .ok()
        .filter(|s| !s.trim().is_empty())
}

fn device_code(line: &str) -> Option<&str> {
    let code = line
        .trim()
        .strip_prefix("! First copy your one-time code: ")?
        .trim();
    (code.len() == 9
        && code.as_bytes()[4] == b'-'
        && code
            .bytes()
            .enumerate()
            .all(|(i, b)| i == 4 || b.is_ascii_uppercase() || b.is_ascii_digit()))
    .then_some(code)
}

fn login(gh: &impl Fn() -> Command, progress: &impl Fn(Progress)) -> Result<String, &'static str> {
    let status = gh()
        .args(["auth", "status", "--hostname", HOST, "--active"])
        .output()
        .map_err(|_| GH_ERROR)?;
    if !status.status.success() {
        // With piped streams gh prints the device code and waits for browser approval.
        let mut child = gh()
            .args([
                "auth",
                "login",
                "--web",
                "--hostname",
                HOST,
                "--skip-ssh-key",
            ])
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|_| GH_ERROR)?;
        let stderr = child.stderr.take().ok_or(LOGIN_ERROR)?;
        for line in BufReader::new(stderr).lines().map_while(Result::ok) {
            if let Some(code) = device_code(&line) {
                progress(Progress::DeviceCode(code.to_owned()));
            }
        }
        if !child.wait().map_err(|_| LOGIN_ERROR)?.success() {
            return Err(LOGIN_ERROR);
        }
    }
    let output = gh()
        .args(["api", "user", "--jq", ".login"])
        .output()
        .map_err(|_| GH_ERROR)?;
    let user = String::from_utf8(output.stdout).map_err(|_| LOGIN_ERROR)?;
    if !output.status.success() || !valid_login(user.trim()) {
        return Err(LOGIN_ERROR);
    }
    Ok(user.trim().to_owned())
}

fn repository(
    gh: &impl Fn() -> Command,
    path: &str,
    allow_create: bool,
) -> Result<(), &'static str> {
    let endpoint = format!("repos/{path}");
    let output = gh()
        .args([
            "api",
            &endpoint,
            "--jq",
            r#"[.full_name, .private, .permissions.push] | @tsv"#,
        ])
        .output()
        .map_err(|_| GH_ERROR)?;
    if !output.status.success() {
        if allow_create && String::from_utf8_lossy(&output.stderr).contains("(HTTP 404)") {
            let created = gh()
                .args([
                    "api",
                    "user/repos",
                    "--method",
                    "POST",
                    "-f",
                    &format!("name={NAME}"),
                    "-F",
                    "private=true",
                    "--silent",
                ])
                .output()
                .map_err(|_| GH_ERROR)?;
            if !created.status.success() {
                return Err(
                    "No se pudo crear EmbraceNotes. Revisá los permisos de GitHub y volvé a intentar.",
                );
            }
            return repository(gh, path, false);
        }
        return Err(REPO_ERROR);
    }
    let data = String::from_utf8(output.stdout).map_err(|_| REPO_ERROR)?;
    validate_repository(path, &data)
}

fn validate_repository(path: &str, data: &str) -> Result<(), &'static str> {
    let mut fields = data.trim_end().split('\t');
    if !fields
        .next()
        .is_some_and(|name| name.eq_ignore_ascii_case(path))
    {
        return Err(REPO_ERROR);
    }
    if fields.next() != Some("true") {
        return Err(
            "El repositorio existente no es privado. Cambiá su visibilidad en GitHub y volvé a intentar.",
        );
    }
    if fields.next() != Some("true") {
        return Err("Tu cuenta no tiene permiso para escribir en este repositorio.");
    }
    Ok(())
}

// The repository API has already confirmed push permission. Read branch tips
// with the same session, without opening a second Git push connection.
fn main_tip(gh: &impl Fn() -> Command, path: &str) -> Result<Option<git2::Oid>, &'static str> {
    const ERROR: &str = "No se pudieron consultar las ramas en GitHub. Revisá la conexión y el permiso de lectura del repositorio.";
    let output = gh()
        .args([
            "api",
            &format!("repos/{path}/branches?per_page=100"),
            "--paginate",
            "--jq",
            r#"if length == 0 then "empty" else .[] | [.name, .commit.sha] | @tsv end"#,
        ])
        .output()
        .map_err(|_| GH_ERROR)?;
    if !output.status.success() {
        return Err(ERROR);
    }
    let data = std::str::from_utf8(&output.stdout)
        .map_err(|_| ERROR)?
        .trim();
    if data == "empty" {
        return Ok(None);
    }
    if data.is_empty() {
        return Err(ERROR);
    }
    for line in data.lines() {
        let (name, sha) = line.split_once('\t').ok_or(ERROR)?;
        if name == "main" {
            if sha.len() != 40 {
                return Err(ERROR);
            }
            return git2::Oid::from_str(sha).map(Some).map_err(|_| ERROR);
        }
    }
    Err(
        "El repositorio tiene otras ramas pero falta main. Creá la rama main en GitHub y volvé a intentar.",
    )
}

fn web_link(
    gh: &impl Fn() -> Command,
    existing: Option<String>,
    progress: impl Fn(Progress),
) -> Result<(Link, Option<git2::Oid>), &'static str> {
    let account = login(gh, &progress)?;
    let allow_create = existing.is_none();
    let path = existing.unwrap_or_else(|| format!("{account}/{NAME}"));
    progress(Progress::Repository(path.clone()));
    repository(gh, &path, allow_create)?;
    let tip = main_tip(gh, &path)?;
    let link = Link {
        account,
        url: format!("https://github.com/{path}.git"),
        browser: false,
    };
    Ok((link, tip))
}

/// Resolve the account and repository without touching any local note or credential file.
pub fn connect(
    root: &Path,
    progress: impl Fn(Progress),
) -> Result<(Link, Option<git2::Oid>), &'static str> {
    let existing = configured_path(root);
    if let Some(path) = &existing
        && super::open_for_sync(root).ok().is_some_and(|repo| {
            repo.find_remote("embrace")
                .is_ok_and(|r| r.url().is_ok_and(|url| !url.starts_with("https://")))
        })
    {
        let link = Link::new(&super::authenticate()?, path)?;
        let tip = link.verify()?;
        return Ok((link, tip));
    }
    if super::browser_enabled() {
        return super::browser::connect(root, &progress);
    }
    web_link(&gh, existing, progress)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn browser_approval_creates_private_repository_once_and_reuses_session() {
        let dir = tempfile::tempdir().unwrap();
        let script = dir.path().join("gh");
        std::fs::write(&script,r#"case "$*" in
        "auth status "*) test -f session ;;
        "auth login --web "*) echo '! First copy your one-time code: ABCD-1234' >&2; touch session ;;
        "api user --jq .login") test -f session && echo user ;;
        "api repos/user/EmbraceNotes/branches?per_page=100 --paginate --jq "*) test -f repo && echo empty ;;
        "api repos/user/EmbraceNotes "*) if test -f repo; then printf 'user/EmbraceNotes\ttrue\ttrue\n'; else echo 'gh: Not Found (HTTP 404)' >&2; exit 1; fi ;;
        "api user/repos --method POST -f name=EmbraceNotes -F private=true --silent") test ! -f repo && touch repo ;;
        *) exit 2 ;;
        esac"#).unwrap();
        let fake = || {
            let mut cmd = Command::new("sh");
            cmd.arg(&script).current_dir(dir.path());
            cmd
        };
        let code = std::cell::RefCell::new(None);
        let (link, tip) = web_link(&fake, None, |p| {
            if let Progress::DeviceCode(c) = p {
                code.replace(Some(c));
            }
        })
        .unwrap();
        assert_eq!(code.borrow().as_deref(), Some("ABCD-1234"));
        assert_eq!(tip, None);
        let notebook = tempfile::tempdir().unwrap();
        link.save(notebook.path(), tip).unwrap();
        assert_eq!(
            super::super::setup_state(notebook.path()),
            super::super::Setup::Configured
        );
        assert_eq!(
            super::super::linked_account(notebook.path()).as_deref(),
            Some("@user · user/EmbraceNotes")
        );
        assert_eq!(
            configured_path(notebook.path()).as_deref(),
            Some("user/EmbraceNotes")
        );
        assert!(dir.path().join("repo").exists());
        web_link(&fake, None, |p| {
            assert!(matches!(p, Progress::Repository(_)))
        })
        .unwrap();
    }

    #[test]
    fn existing_main_must_be_distinguished_from_missing_or_unreadable_branches() {
        let fake = |response: &str| {
            let mut command = Command::new("sh");
            command.args(["-c", response]);
            command
        };
        let tip = main_tip(
            &|| fake("printf 'dev\\tother\\nmain\\t1234567890123456789012345678901234567890\\n'"),
            "user/EmbraceNotes",
        )
        .unwrap()
        .unwrap();
        assert_eq!(tip.to_string(), "1234567890123456789012345678901234567890");
        for response in [
            "exit 1",
            "exit 0",
            "printf 'dev\\tother\\n'",
            "printf 'main\\tbad\\n'",
        ] {
            assert!(main_tip(&|| fake(response), "user/EmbraceNotes").is_err());
        }
    }

    #[test]
    fn only_display_the_github_device_code() {
        assert_eq!(
            device_code("! First copy your one-time code: ABCD-1234"),
            Some("ABCD-1234")
        );
        assert_eq!(
            device_code("! First copy your one-time code: unexpected"),
            None
        );
        assert_eq!(device_code("Unrelated message: ABCD-1234"), None);
    }

    #[test]
    fn require_exact_private_writable_destination() {
        let path = "user/EmbraceNotes";
        assert!(validate_repository(path, "user/embracenotes\ttrue\ttrue\n").is_ok());
        for data in [
            "user/EmbraceNotes\tfalse\ttrue",
            "user/EmbraceNotes\ttrue\tfalse",
            "other/EmbraceNotes\ttrue\ttrue",
            "",
        ] {
            assert!(validate_repository(path, data).is_err());
        }
    }
}
