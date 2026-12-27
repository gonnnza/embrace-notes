use std::io::Read;
use std::net::{TcpStream, ToSocketAddrs};
use std::path::Path;
use std::time::Duration;

use git2::{
    Cred, CredentialType, Direction, ErrorCode, Remote, RemoteCallbacks, Repository,
    RepositoryInitOptions,
};
use ssh2::{CheckResult, ExtendedData, KnownHostFileKind, Session};

mod browser;
mod web;
pub use browser::{enabled as browser_enabled, install_url};
pub use web::{Progress, connect};

const HOST: &str = "github.com";
const ACCOUNT_KEY: &str = "embrace.account";
const AUTH_KEY: &str = "embrace.auth";
const BROWSER_AUTH: &str = "github-app";

#[derive(Debug, PartialEq, Eq)]
pub enum Setup {
    FirstUse,
    Configured,
    Invalid,
}

fn github_path(url: &str) -> Option<&str> {
    let path = url
        .strip_prefix("git@github.com:")
        .or_else(|| url.strip_prefix("ssh://git@github.com/"))
        .or_else(|| {
            url.strip_prefix("https://github.com/")
                .filter(|path| path.ends_with(".git"))
        })?;
    let path = path.strip_suffix(".git").unwrap_or(path);
    let (owner, _) = path.split_once('/')?;
    Link::new(owner, path).ok()?;
    Some(path)
}

pub(super) fn supported_remote(url: &str) -> bool {
    github_path(url).is_some() || Path::new(url).is_absolute() || url.starts_with("file:///")
}

/// Keep the browser-authorized transport when a global insteadOf rule maps
/// HTTPS to SSH for exactly the same GitHub repository. Only this handle is
/// affected; no on-disk Git configuration is changed.
pub(super) fn open_for_sync(root: &Path) -> Result<Repository, git2::Error> {
    let repo = Repository::open(root)?;
    use_linked_transport(&repo)?;
    Ok(repo)
}

fn use_linked_transport(repo: &Repository) -> Result<(), git2::Error> {
    let local = repo.config()?.open_level(git2::ConfigLevel::Local)?;
    let Ok(saved) = local.get_string("remote.embrace.url") else {
        return Ok(());
    };
    if !saved.starts_with("https://github.com/") {
        return Ok(());
    }
    let invalid = || git2::Error::from_str("The configured GitHub destination changed");
    let path = github_path(&saved).ok_or_else(invalid)?;
    let remote = repo.find_remote("embrace")?;
    let effective = remote.url()?;
    if remote.pushurl()?.is_some() || github_path(effective) != Some(path) {
        return Err(invalid());
    }
    if effective != saved {
        drop(remote);
        repo.set_config(&local)?;
        let direct = repo.find_remote("embrace")?;
        if direct.url()? != saved || direct.pushurl()?.is_some() {
            return Err(invalid());
        }
    }
    Ok(())
}

pub fn configured_path(root: &Path) -> Option<String> {
    let repo = open_for_sync(root).ok()?;
    let remote = repo.find_remote("embrace").ok()?;
    github_path(remote.url().ok()?).map(str::to_owned)
}

pub fn linked_account(root: &Path) -> Option<String> {
    let path = configured_path(root)?;
    let account = saved_account(root)?;
    Some(format!("@{account} · {path}"))
}

fn saved_account(root: &Path) -> Option<String> {
    let repo = Repository::open(root).ok()?;
    let config = repo
        .config()
        .ok()?
        .open_level(git2::ConfigLevel::Local)
        .ok()?;
    let account = config.get_string(ACCOUNT_KEY).ok()?;
    valid_login(&account).then_some(account)
}

pub fn browser_available(root: &Path) -> bool {
    browser_enabled()
        && open_for_sync(root).ok().is_none_or(|repo| {
            repo.find_remote("embrace").ok().is_none_or(|remote| {
                remote
                    .url()
                    .is_ok_and(|url| url.starts_with("https://github.com/"))
            })
        })
}

pub fn setup_state(root: &Path) -> Setup {
    if !root.join(".git").exists() {
        return Setup::FirstUse;
    }
    let Ok(repo) = open_for_sync(root) else {
        return Setup::Invalid;
    };
    let remote = match repo.find_remote("embrace") {
        Ok(remote) => remote,
        Err(e) if e.code() == ErrorCode::NotFound => {
            return if repo.path().join("embrace-outgoing").exists() {
                Setup::Invalid
            } else {
                Setup::FirstUse
            };
        }
        Err(_) => return Setup::Invalid,
    };
    let Ok(url) = remote.url() else {
        return Setup::Invalid;
    };
    // Keep explicitly configured local test repositories and existing SSH remotes usable.
    if remote.pushurl().ok() != Some(None) || !supported_remote(url) {
        return Setup::Invalid;
    }
    let Ok(config) = repo
        .config()
        .and_then(|config| config.open_level(git2::ConfigLevel::Local))
    else {
        return Setup::Invalid;
    };
    // Do not let global Git URL rewrites silently change the linked destination.
    if config.get_string("remote.embrace.url").ok().as_deref() != Some(url)
        || config
            .get_string(ACCOUNT_KEY)
            .is_ok_and(|account| !valid_login(&account))
    {
        return Setup::Invalid;
    }
    Setup::Configured
}

pub(super) fn sync_callbacks(repo: &Repository, url: &str) -> RemoteCallbacks<'static> {
    let config = repo
        .config()
        .and_then(|config| config.open_level(git2::ConfigLevel::Local));
    let identity = if let Ok(config) = config
        && config
            .get_string(AUTH_KEY)
            .is_ok_and(|value| value == BROWSER_AUTH)
    {
        Some(config.get_string(ACCOUNT_KEY).unwrap_or_default())
    } else {
        None
    };
    callbacks(Some(url.to_owned()), identity)
}

fn callbacks(
    expected: Option<String>,
    browser_account: Option<String>,
) -> RemoteCallbacks<'static> {
    let mut callbacks = RemoteCallbacks::new();
    let mut attempted = false;
    callbacks.credentials(move |url, username, allowed| {
        let denied = || {
            git2::Error::new(
                ErrorCode::Auth,
                git2::ErrorClass::Net,
                "GitHub authentication failed",
            )
        };
        if attempted {
            return Err(denied());
        }
        attempted = true;
        if allowed.contains(CredentialType::USER_PASS_PLAINTEXT)
            && expected.as_deref() == Some(url.trim_end_matches('/'))
            && url.starts_with("https://github.com/")
            && let Some(path) = github_path(url.trim_end_matches('/'))
        {
            let token = match &browser_account {
                Some(account) => browser::access_token(account, path),
                None => web::token(),
            }
            .ok_or_else(denied)?;
            return Cred::userpass_plaintext("x-access-token", token.trim());
        }
        if !allowed.contains(CredentialType::SSH_KEY) {
            return Err(denied());
        }
        Cred::ssh_key_from_agent(username.unwrap_or("git"))
    });
    callbacks
}

fn valid_login(value: &str) -> bool {
    (1..=39).contains(&value.len())
        && !value.starts_with('-')
        && !value.ends_with('-')
        && !value.contains("--")
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

fn parse_greeting(text: &str) -> Option<String> {
    let (login, _) = text
        .trim()
        .strip_prefix("Hi ")?
        .split_once("! You've successfully authenticated")?;
    valid_login(login).then(|| login.to_owned())
}

/// Ask GitHub which account owns the key accepted from the local SSH agent.
pub fn authenticate() -> Result<String, &'static str> {
    let agent_error = "Cargá una clave de GitHub en el agente SSH y volvé a intentar.";
    if std::env::var_os("SSH_AUTH_SOCK").is_none() {
        return Err(agent_error);
    }
    let network = "No se pudo conectar a github.com por SSH. Revisá la red.";
    let host_error = "No se pudo verificar github.com. Revisá ~/.ssh/known_hosts.";
    let stream = (HOST, 22)
        .to_socket_addrs()
        .map_err(|_| network)?
        .find_map(|addr| TcpStream::connect_timeout(&addr, Duration::from_secs(6)).ok())
        .ok_or(network)?;
    let mut ssh = Session::new().map_err(|_| network)?;
    ssh.set_tcp_stream(stream);
    ssh.set_timeout(10000);
    ssh.handshake().map_err(|_| network)?;
    let mut hosts = ssh.known_hosts().map_err(|_| host_error)?;
    let file = std::env::home_dir()
        .ok_or(host_error)?
        .join(".ssh/known_hosts");
    hosts
        .read_file(&file, KnownHostFileKind::OpenSSH)
        .map_err(|_| host_error)?;
    let (key, _) = ssh.host_key().ok_or(host_error)?;
    if !matches!(hosts.check(HOST, key), CheckResult::Match) {
        return Err(host_error);
    }
    let mut agent = ssh.agent().map_err(|_| agent_error)?;
    agent.connect().map_err(|_| agent_error)?;
    agent.list_identities().map_err(|_| agent_error)?;
    for identity in agent.identities().map_err(|_| agent_error)? {
        if agent.userauth("git", &identity).is_ok() {
            break;
        }
    }
    if !ssh.authenticated() {
        return Err(agent_error);
    }
    let mut channel = ssh.channel_session().map_err(|_| network)?;
    channel
        .handle_extended_data(ExtendedData::Merge)
        .map_err(|_| network)?;
    channel.shell().map_err(|_| network)?;
    let mut greeting = String::new();
    channel
        .take(4096)
        .read_to_string(&mut greeting)
        .map_err(|_| network)?;
    parse_greeting(&greeting).ok_or("GitHub no confirmó una cuenta personal para esta clave.")
}

#[derive(Clone)]
pub struct Link {
    account: String,
    url: String,
    browser: bool,
}

impl Link {
    pub fn new(account: &str, input: &str) -> Result<Self, &'static str> {
        let invalid = "Usá un nombre de repositorio o propietario/repositorio.";
        let input = input.trim();
        let (owner, name) = input.split_once('/').unwrap_or((account, input));
        if !valid_login(account)
            || !valid_login(owner)
            || !(1..=100).contains(&name.len())
            || matches!(name, "." | "..")
            || !name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
        {
            return Err(invalid);
        }
        Ok(Self {
            account: account.to_owned(),
            url: format!("git@github.com:{owner}/{name}.git"),
            browser: false,
        })
    }

    /// Check write access without sending any objects or changing local configuration.
    pub fn verify(&self) -> Result<Option<git2::Oid>, &'static str> {
        let error = "No se pudo comprobar el acceso de escritura. Revisá la conexión y los permisos de GitHub.";
        let mut remote = Remote::create_detached(self.url.as_str()).map_err(|_| error)?;
        let connection = remote
            .connect_auth(Direction::Push, Some(callbacks(None, None)), None)
            .map_err(|_| error)?;
        let heads = connection.list().map_err(|_| error)?;
        let main = heads
            .iter()
            .find(|head| head.name() == "refs/heads/main")
            .map(|head| head.oid());
        if main.is_none()
            && heads
                .iter()
                .any(|head| head.name().starts_with("refs/heads/"))
        {
            return Err("El repositorio no tiene una rama main. Elegí otro repositorio.");
        }
        Ok(main)
    }

    pub fn save(&self, root: &Path, main: Option<git2::Oid>) -> Result<(), &'static str> {
        let error = "No se pudo guardar la vinculación. Revisá los permisos de la carpeta.";
        let state = setup_state(root);
        if state == Setup::Configured
            && (saved_account(root).is_none()
                || (self.browser
                    && saved_account(root).is_some_and(|a| a.eq_ignore_ascii_case(&self.account))))
            && configured_path(root)
                .as_deref()
                .is_some_and(|path| Some(path) == github_path(&self.url))
        {
            let mut config = Repository::open(root)
                .and_then(|repo| repo.config())
                .and_then(|config| config.open_level(git2::ConfigLevel::Local))
                .map_err(|_| error)?;
            return self.save_account(&mut config, error);
        }
        if state != Setup::FirstUse {
            return Err("Ya hay una configuración de Embrace. Revisala antes de cambiarla.");
        }
        // An empty notebook can receive the existing notes through the normal
        // incoming workflow. Never mark files as received before applying them.
        let main = if self.url.starts_with("https://")
            && main.is_some()
            && root.read_dir().map_err(|_| error)?.next().is_none()
        {
            None
        } else {
            main
        };
        if let Some(tip) = main {
            let local = Repository::open(root)
                .ok()
                .and_then(|repo| repo.head().ok()?.target());
            if local != Some(tip) {
                return Err(
                    "El remoto ya tiene contenido. Abrí una copia local actualizada de main o elegí un repositorio vacío.",
                );
            }
        }
        let repo = if root.join(".git").exists() {
            Repository::open(root)
        } else {
            Repository::init_opts(
                root,
                RepositoryInitOptions::new()
                    .initial_head("main")
                    .no_reinit(true),
            )
        }
        .map_err(|_| error)?;
        let mut config = repo
            .config()
            .and_then(|config| config.open_level(git2::ConfigLevel::Local))
            .map_err(|_| error)?;
        self.save_account(&mut config, error)?;
        if let Some(tip) = main {
            repo.reference(
                "refs/remotes/embrace/main",
                tip,
                false,
                "Link notes repository",
            )
            .map_err(|_| error)?;
        }
        repo.remote("embrace", &self.url).map_err(|_| error)?;
        Ok(())
    }

    fn save_account(
        &self,
        config: &mut git2::Config,
        error: &'static str,
    ) -> Result<(), &'static str> {
        if self.browser {
            config.set_str(AUTH_KEY, BROWSER_AUTH).map_err(|_| error)?;
        }
        config
            .set_str(ACCOUNT_KEY, &self.account)
            .map_err(|_| error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reauthorization_keeps_the_destination_and_account() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path();
        let url = "https://github.com/test/EmbraceNotes.git";
        let legacy = Link {
            account: "test".into(),
            url: url.into(),
            browser: false,
        };
        legacy.save(path, None).unwrap();
        let wrong_account = Link {
            account: "other".into(),
            browser: true,
            ..legacy.clone()
        };
        assert!(wrong_account.save(path, None).is_err());
        let wrong_remote = Link {
            url: "https://github.com/test/Other.git".into(),
            browser: true,
            ..legacy.clone()
        };
        assert!(wrong_remote.save(path, None).is_err());
        let browser = Link {
            browser: true,
            ..legacy
        };
        browser.save(path, None).unwrap();
        assert_eq!(
            linked_account(path).as_deref(),
            Some("@test · test/EmbraceNotes")
        );
        assert_eq!(setup_state(path), Setup::Configured);
        let config = Repository::open(path).unwrap().config().unwrap();
        assert_eq!(config.get_string("remote.embrace.url").unwrap(), url);
        assert_eq!(config.get_string(AUTH_KEY).unwrap(), BROWSER_AUTH);
    }

    #[test]
    fn browser_link_survives_a_global_https_to_ssh_rewrite() {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path();
        let repo = Repository::init(root).unwrap();
        let url = "https://github.com/example/EmbraceNotes.git";
        repo.remote("embrace", url).unwrap();
        let global = root.join("global.gitconfig");
        std::fs::write(
            &global,
            "[url \"git@github.com:\"]\n\tinsteadOf = https://github.com/\n",
        )
        .unwrap();
        let mut config = repo.config().unwrap();
        config
            .add_file(&global, git2::ConfigLevel::Global, true)
            .unwrap();
        repo.set_config(&config).unwrap();
        assert_eq!(
            repo.find_remote("embrace").unwrap().url().unwrap(),
            "git@github.com:example/EmbraceNotes.git"
        );
        use_linked_transport(&repo).unwrap();
        let direct = repo.find_remote("embrace").unwrap();
        assert_eq!(direct.url().unwrap(), url);
        assert_eq!(direct.pushurl().unwrap(), None);
        assert_eq!(repo.remote_anonymous(url).unwrap().url().unwrap(), url);
        assert_eq!(
            repo.config()
                .unwrap()
                .open_level(git2::ConfigLevel::Local)
                .unwrap()
                .get_string("remote.embrace.url")
                .unwrap(),
            url
        );
        assert_eq!(
            config.get_string("url.git@github.com:.insteadof").unwrap(),
            "https://github.com/"
        );
    }

    #[test]
    fn browser_link_rejects_a_rewrite_to_another_owner() {
        let folder = tempfile::tempdir().unwrap();
        let repo = Repository::init(folder.path()).unwrap();
        repo.remote("embrace", "https://github.com/example/EmbraceNotes.git")
            .unwrap();
        let mut config = repo.config().unwrap();
        config
            .set_str(
                "url.git@github.com:other/.insteadOf",
                "https://github.com/example/",
            )
            .unwrap();
        assert!(use_linked_transport(&repo).is_err());
        assert_eq!(setup_state(folder.path()), Setup::Invalid);
    }

    #[test]
    fn only_accepts_personal_account_greetings() {
        assert_eq!(
            parse_greeting("Hi test-user! You've successfully authenticated, but GitHub does not provide shell access.\n").as_deref(),
            Some("test-user")
        );
        assert_eq!(parse_greeting("Permission denied"), None);
        assert_eq!(
            parse_greeting("Hi owner/repo! You've successfully authenticated"),
            None
        );
    }

    #[test]
    fn first_link_is_local_to_the_notebook_and_survives_restart() {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path();
        std::fs::write(root.join("Ideas.md"), "Original").unwrap();
        assert_eq!(setup_state(root), Setup::FirstUse);
        Link::new("test-user", "team/notes")
            .unwrap()
            .save(root, None)
            .unwrap();
        assert_eq!(setup_state(root), Setup::Configured);
        assert_eq!(
            linked_account(root).as_deref(),
            Some("@test-user · team/notes")
        );
        let repo = Repository::open(root).unwrap();
        assert_eq!(
            repo.find_remote("embrace").unwrap().url().unwrap(),
            "git@github.com:team/notes.git"
        );
        assert!(repo.head().is_err());
        assert_eq!(
            std::fs::read_to_string(root.join("Ideas.md")).unwrap(),
            "Original"
        );
        assert!(
            Link::new("other", "other")
                .unwrap()
                .save(root, None)
                .is_err()
        );
        assert_eq!(
            linked_account(root).as_deref(),
            Some("@test-user · team/notes")
        );
    }

    #[test]
    fn invalid_inputs_and_unrelated_remote_history_do_not_activate_sync() {
        for input in [
            "",
            "../notes",
            "team/",
            "a/b/c",
            "https://github.com/a/b",
            "git@github.com:a/b.git",
        ] {
            assert!(Link::new("test-user", input).is_err());
        }
        let folder = tempfile::tempdir().unwrap();
        let link = Link::new("test-user", "notes").unwrap();
        assert_eq!(link.url, "git@github.com:test-user/notes.git");
        assert!(
            link.save(folder.path(), Some(git2::Oid::ZERO_SHA1))
                .is_err()
        );
        assert!(!folder.path().join(".git").exists());
        let repo = Repository::init(folder.path()).unwrap();
        repo.remote("embrace", "https://github.com/team/notes")
            .unwrap();
        assert_eq!(setup_state(folder.path()), Setup::Invalid);
        assert!(linked_account(folder.path()).is_none());
    }
}
