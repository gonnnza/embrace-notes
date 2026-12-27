use super::{Link, configured_path, valid_login, web::Progress};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use reqwest::{StatusCode, blocking::Client};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use sha2::{Digest, Sha256};
use std::{
    io::{BufRead, BufReader, Read, Write},
    net::{TcpListener, TcpStream},
    path::Path,
    process::{Command, Stdio},
    sync::Mutex,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use url::Url;

const CALLBACK: &str = "http://127.0.0.1:43861/github/callback";
const LOGIN: &str = "No se pudo iniciar sesión en GitHub. Volvé a intentar.";
const API: &str = "No se pudo verificar el repositorio privado en GitHub.";
const INSTALL: &str = "GitHub no dio acceso a EmbraceNotes. Autorizá la instalación de Embrace en tu cuenta y volvé a intentar.";
const STORE: &str = "No se pudo guardar la sesión. Comprobá que el llavero del sistema esté disponible y desbloqueado.";
static SESSION_LOCK: Mutex<()> = Mutex::new(());

struct Settings {
    client_id: String,
    broker: Url,
    slug: String,
}

impl Settings {
    fn load() -> Option<Self> {
        let client_id = setting(
            "EMBRACE_GITHUB_CLIENT_ID",
            option_env!("EMBRACE_GITHUB_CLIENT_ID"),
        )?;
        let broker = Url::parse(&setting(
            "EMBRACE_GITHUB_AUTH_URL",
            option_env!("EMBRACE_GITHUB_AUTH_URL"),
        )?)
        .ok()?;
        let slug = setting(
            "EMBRACE_GITHUB_APP_SLUG",
            option_env!("EMBRACE_GITHUB_APP_SLUG"),
        )?;
        (client_id.starts_with("Iv")
            && client_id.bytes().all(|b| b.is_ascii_alphanumeric())
            && valid_login(&slug)
            && broker.scheme() == "https"
            && broker.username().is_empty()
            && broker.password().is_none()
            && broker.host_str().is_some()
            && broker.path() == "/"
            && broker.query().is_none()
            && broker.fragment().is_none())
        .then_some(Self {
            client_id,
            broker,
            slug,
        })
    }
}

fn setting(name: &str, built_in: Option<&str>) -> Option<String> {
    built_in
        .map(str::to_owned)
        .or_else(|| std::env::var(name).ok())
}

pub fn enabled() -> bool {
    Settings::load().is_some()
}

pub fn install_url() -> Option<String> {
    Some(format!(
        "https://github.com/apps/{}/installations/new",
        Settings::load()?.slug
    ))
}

fn random() -> Result<String, &'static str> {
    let mut bytes = [0; 32];
    getrandom::fill(&mut bytes).map_err(|_| LOGIN)?;
    Ok(URL_SAFE_NO_PAD.encode(bytes))
}

fn callback_result(target: &str, state: &str) -> Option<Result<String, &'static str>> {
    let query = target.strip_prefix("/github/callback?")?;
    let mut received_state = None;
    let mut code = None;
    let mut error = None;
    for (key, value) in url::form_urlencoded::parse(query.as_bytes()) {
        let item = match key.as_ref() {
            "state" => &mut received_state,
            "code" => &mut code,
            "error" => &mut error,
            _ => continue,
        };
        if item.replace(value).is_some() {
            return None;
        }
    }
    if received_state.as_deref() != Some(state) {
        return None;
    }
    match (code, error) {
        (Some(code), None)
            if (1..=256).contains(&code.len())
                && code.bytes().all(|b| b.is_ascii_alphanumeric()) =>
        {
            Some(Ok(code.into_owned()))
        }
        (None, Some(_)) => Some(Err(
            "No autorizaste la conexión con GitHub. Podés volver a intentar.",
        )),
        _ => None,
    }
}

fn read_callback(stream: &mut TcpStream, state: &str) -> Option<Result<String, &'static str>> {
    stream.set_read_timeout(Some(Duration::from_secs(1))).ok()?;
    stream
        .set_write_timeout(Some(Duration::from_secs(1)))
        .ok()?;
    let mut reader = BufReader::new((&mut *stream).take(8192));
    let mut line = String::new();
    reader.read_line(&mut line).ok()?;
    let mut parts = line.split_ascii_whitespace();
    if parts.next()? != "GET" {
        return None;
    }
    let result = callback_result(parts.next()?, state);
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        line.clear();
        if Instant::now() >= deadline || reader.read_line(&mut line).ok()? == 0 {
            return None;
        }
        if line == "\r\n" {
            break;
        }
    }
    let (status, body) = if result.is_some() {
        ("200 OK", "Volvé a Embrace Notes para continuar.")
    } else {
        (
            "400 Bad Request",
            "La solicitud no corresponde a una sesión de Embrace Notes.",
        )
    };
    let _ = write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: text/plain; charset=utf-8\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    result
}

fn authorize(
    settings: &Settings,
    progress: &impl Fn(Progress),
) -> Result<serde_json::Value, &'static str> {
    let listener = TcpListener::bind(("127.0.0.1", 43861))
        .map_err(|_| "No se pudo abrir la conexión local para el navegador. Cerrá otro inicio de sesión de Embrace y volvé a intentar.")?;
    listener.set_nonblocking(true).map_err(|_| LOGIN)?;
    let state = random()?;
    let verifier = random()?;
    let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
    let mut url = Url::parse("https://github.com/login/oauth/authorize").map_err(|_| LOGIN)?;
    url.query_pairs_mut().extend_pairs([
        ("client_id", settings.client_id.as_str()),
        ("redirect_uri", CALLBACK),
        ("state", &state),
        ("code_challenge", &challenge),
        ("code_challenge_method", "S256"),
        ("scope", "offline_access"),
    ]);
    progress(Progress::Browser(url.to_string()));
    let expires = Instant::now() + Duration::from_secs(180);
    while Instant::now() < expires {
        match listener.accept() {
            Ok((mut stream, _)) => {
                if let Some(code) = read_callback(&mut stream, &state) {
                    return Ok(serde_json::json!({"code": code?, "code_verifier": verifier}));
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(100));
            }
            Err(_) => return Err(LOGIN),
        }
    }
    Err("La autorización en el navegador venció. Volvé a intentar.")
}

fn http() -> Result<Client, &'static str> {
    Client::builder()
        .timeout(Duration::from_secs(12))
        .redirect(reqwest::redirect::Policy::none())
        .user_agent("EmbraceNotes")
        .build()
        .map_err(|_| LOGIN)
}

#[derive(Deserialize)]
struct Grant {
    access_token: String,
    refresh_token: String,
    expires_in: u64,
}

#[derive(Deserialize, Serialize)]
struct Session {
    access_token: String,
    refresh_token: String,
    expires: u64,
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

fn exchange(
    client: &Client,
    settings: &Settings,
    endpoint: &str,
    payload: serde_json::Value,
) -> Result<Session, &'static str> {
    let mut url = settings.broker.clone();
    url.set_path(endpoint);
    let response = client.post(url).json(&payload).send().map_err(|_| LOGIN)?;
    if response.status() != StatusCode::OK {
        return Err(LOGIN);
    }
    let grant: Grant = response.json().map_err(|_| LOGIN)?;
    if grant.expires_in == 0
        || !token_format(&grant.access_token, "ghu_")
        || !token_format(&grant.refresh_token, "ghr_")
    {
        return Err(LOGIN);
    }
    Ok(Session {
        access_token: grant.access_token,
        refresh_token: grant.refresh_token,
        expires: now().saturating_add(grant.expires_in),
    })
}

fn token_format(token: &str, prefix: &str) -> bool {
    token.strip_prefix(prefix).is_some_and(|body| {
        (1..=512).contains(&body.len())
            && body.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
    })
}

fn keyring(settings: &Settings, verb: &str, account: &str, path: &str) -> Command {
    let mut cmd = Command::new("secret-tool");
    cmd.arg(verb);
    if verb == "store" {
        cmd.arg("--label=Embrace Notes · GitHub");
    }
    cmd.args([
        "application",
        "embrace-notes",
        "client",
        &settings.client_id,
        "broker",
        settings.broker.as_str(),
        "account",
        account,
        "repository",
        path,
    ])
    .stderr(Stdio::null());
    cmd
}

fn store(
    settings: &Settings,
    account: &str,
    path: &str,
    session: &Session,
) -> Result<(), &'static str> {
    let data = serde_json::to_vec(session).map_err(|_| STORE)?;
    let mut child = keyring(settings, "store", account, path)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()
        .map_err(|_| STORE)?;
    let written = child.stdin.take().ok_or(STORE)?.write_all(&data);
    let status = child.wait().map_err(|_| STORE)?;
    if !status.success() || written.is_err() {
        return Err(STORE);
    }
    Ok(())
}

fn lookup(settings: &Settings, account: &str, path: &str) -> Option<Session> {
    let result = keyring(settings, "lookup", account, path)
        .stdin(Stdio::null())
        .output()
        .ok()?;
    if !result.status.success() {
        return None;
    }
    serde_json::from_slice(&result.stdout).ok()
}

pub(super) fn access_token(account: &str, path: &str) -> Option<String> {
    let settings = Settings::load()?;
    let _guard = SESSION_LOCK.lock().ok()?;
    let session = lookup(&settings, account, path)?;
    let session = if now().saturating_add(60) >= session.expires {
        let refreshed = exchange(
            &http().ok()?,
            &settings,
            "/refresh",
            serde_json::json!({
                "refresh_token": session.refresh_token,
            }),
        )
        .ok()?;
        store(&settings, account, path, &refreshed).ok()?;
        refreshed
    } else {
        session
    };
    Some(session.access_token)
}

#[derive(Deserialize)]
struct User {
    login: String,
}

#[derive(Deserialize)]
struct Repository {
    full_name: String,
    private: bool,
    archived: bool,
    permissions: Option<Permissions>,
}

#[derive(Deserialize)]
struct Permissions {
    push: bool,
}

#[derive(Deserialize)]
struct Branch {
    commit: Commit,
}

#[derive(Deserialize)]
struct Commit {
    sha: String,
}

fn json<T: DeserializeOwned>(response: reqwest::blocking::Response) -> Result<T, &'static str> {
    if response.status().is_success() {
        response.json().map_err(|_| API)
    } else {
        Err(API)
    }
}

fn prepare_repository(
    request: &impl Fn(reqwest::Method, &str) -> reqwest::blocking::RequestBuilder,
    path: &str,
    create: bool,
) -> Result<Option<git2::Oid>, &'static str> {
    use reqwest::Method;
    let send = |path: &str| request(Method::GET, path).send().map_err(|_| API);
    let endpoint = format!("/repos/{path}");
    let mut response = send(&endpoint)?;
    if response.status() == StatusCode::NOT_FOUND && create {
        let created = request(Method::POST, "/user/repos")
            .json(&serde_json::json!({"name": "EmbraceNotes", "private": true, "auto_init": false}))
            .send()
            .map_err(|_| API)?;
        match created.status() {
            StatusCode::CREATED | StatusCode::UNPROCESSABLE_ENTITY => response = send(&endpoint)?,
            StatusCode::FORBIDDEN | StatusCode::NOT_FOUND => return Err(INSTALL),
            _ => return Err(API),
        }
    }
    if matches!(
        response.status(),
        StatusCode::NOT_FOUND | StatusCode::FORBIDDEN
    ) {
        return Err(INSTALL);
    }
    let repo: Repository = json(response)?;
    if !repo.full_name.eq_ignore_ascii_case(path) {
        return Err(API);
    }
    if !repo.private {
        return Err(
            "El repositorio existente no es privado. Cambiá su visibilidad en GitHub y volvé a intentar.",
        );
    }
    if repo.archived || !repo.permissions.is_some_and(|p| p.push) {
        return Err("Tu cuenta no puede escribir en ese repositorio privado.");
    }
    let branches: Vec<serde_json::Value> = json(send(&format!("{endpoint}/branches?per_page=1"))?)?;
    if branches.is_empty() {
        return Ok(None);
    }
    let main = send(&format!("{endpoint}/branches/main"))?;
    if main.status() == StatusCode::NOT_FOUND {
        return Err(
            "El repositorio tiene otras ramas pero falta main. Creá la rama main en GitHub y volvé a intentar.",
        );
    }
    let branch: Branch = json(main)?;
    if branch.commit.sha.len() != 40 {
        return Err(API);
    }
    git2::Oid::from_str(&branch.commit.sha)
        .map(Some)
        .map_err(|_| API)
}

pub(super) fn connect(
    root: &Path,
    progress: &impl Fn(Progress),
) -> Result<(Link, Option<git2::Oid>), &'static str> {
    let settings = Settings::load().ok_or(LOGIN)?;
    let client = http()?;
    let payload = authorize(&settings, progress)?;
    let session = exchange(&client, &settings, "/exchange", payload)?;
    let request = |method, endpoint: &str| {
        client
            .request(method, format!("https://api.github.com{endpoint}"))
            .header("Accept", "application/vnd.github+json")
            .header("X-GitHub-Api-Version", "2026-03-10")
            .bearer_auth(&session.access_token)
    };
    let account = json::<User>(
        request(reqwest::Method::GET, "/user")
            .send()
            .map_err(|_| LOGIN)?,
    )?
    .login;
    if !valid_login(&account) {
        return Err(LOGIN);
    }
    let existing = configured_path(root);
    if super::saved_account(root).is_some_and(|user| !user.eq_ignore_ascii_case(&account)) {
        return Err("Ingresá con la misma cuenta de GitHub que vinculó esta carpeta.");
    }
    let create = existing.is_none();
    let path = existing.unwrap_or_else(|| format!("{account}/EmbraceNotes"));
    progress(Progress::Repository(path.clone()));
    let tip = prepare_repository(&request, &path, create)?;
    {
        let _guard = SESSION_LOCK.lock().map_err(|_| STORE)?;
        store(&settings, &account, &path, &session)?;
    }
    let link = Link {
        account,
        url: format!("https://github.com/{path}.git"),
        browser: true,
    };
    Ok((link, tip))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn remote(responses: &[(&str, &str, &str, &str)], run: impl FnOnce(&Client, &str)) {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        listener.set_nonblocking(true).unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        std::thread::scope(|scope| {
            let fixture = scope.spawn(move || {
                let deadline = Instant::now() + Duration::from_secs(5);
                for (expected, status, json, expected_body) in responses {
                    let mut stream = loop {
                        match listener.accept() {
                            Ok((stream, _)) => break stream,
                            Err(e)
                                if e.kind() == std::io::ErrorKind::WouldBlock
                                    && Instant::now() < deadline =>
                            {
                                std::thread::sleep(Duration::from_millis(5));
                            }
                            Err(e) => panic!("Missing {expected}: {e}"),
                        }
                    };
                    stream.set_nonblocking(false).unwrap();
                    stream.set_read_timeout(Some(Duration::from_secs(1))).unwrap();
                    let mut reader = BufReader::new(&mut stream);
                    let mut line = String::new();
                    reader.read_line(&mut line).unwrap();
                    assert_eq!(line.trim(), *expected);
                    let mut length = 0;
                    loop {
                        line.clear();
                        assert_ne!(reader.read_line(&mut line).unwrap(), 0);
                        if line == "\r\n" {
                            break;
                        }
                        if let Some(value) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                            length = value.trim().parse::<usize>().unwrap();
                        }
                    }
                    let mut body = vec![0; length];
                    reader.read_exact(&mut body).unwrap();
                    assert_eq!(body, expected_body.as_bytes());
                    write!(stream, "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{json}", json.len()).unwrap();
                }
            });
            run(
                &Client::builder()
                    .no_proxy()
                    .timeout(Duration::from_secs(3))
                    .build()
                    .unwrap(),
                &base,
            );
            fixture.join().unwrap();
        });
    }

    #[test]
    fn callback_accepts_only_an_unambiguous_response_to_this_session() {
        assert_eq!(
            callback_result("/github/callback?code=abc&state=valid", "valid"),
            Some(Ok("abc".into()))
        );
        for target in [
            "/github/callback?code=abc&state=other",
            "/github/callback?code=abc",
            "/github/callback?code=abc&state=other&state=valid",
            "/github/callback?code=abc&code=def&state=valid",
            "/github/callback?code=abc&error=access_denied&state=valid",
            "/other?code=abc&state=valid",
        ] {
            assert_eq!(callback_result(target, "valid"), None);
        }
        assert!(matches!(
            callback_result("/github/callback?error=access_denied&state=valid", "valid"),
            Some(Err(_))
        ));
    }

    #[test]
    fn creates_a_private_notebook_only_when_missing_and_reuses_it_afterward() {
        const REPO: &str = r#"{"full_name":"test/EmbraceNotes","private":true,"archived":false,"permissions":{"push":true}}"#;
        let get = "GET /repos/test/EmbraceNotes HTTP/1.1";
        let branches = "GET /repos/test/EmbraceNotes/branches?per_page=1 HTTP/1.1";
        remote(
            &[
                (get, "404 Not Found", "{}", ""),
                (
                    "POST /user/repos HTTP/1.1",
                    "201 Created",
                    REPO,
                    r#"{"auto_init":false,"name":"EmbraceNotes","private":true}"#,
                ),
                (get, "200 OK", REPO, ""),
                (branches, "200 OK", "[]", ""),
                (get, "200 OK", REPO, ""),
                (branches, "200 OK", r#"[{"name":"main"}]"#, ""),
                (
                    "GET /repos/test/EmbraceNotes/branches/main HTTP/1.1",
                    "200 OK",
                    r#"{"commit":{"sha":"1234567890123456789012345678901234567890"}}"#,
                    "",
                ),
            ],
            |client, base| {
                let request = |method, path: &str| client.request(method, format!("{base}{path}"));
                assert_eq!(
                    prepare_repository(&request, "test/EmbraceNotes", true),
                    Ok(None)
                );
                assert_eq!(
                    prepare_repository(&request, "test/EmbraceNotes", true)
                        .unwrap()
                        .unwrap()
                        .to_string(),
                    "1234567890123456789012345678901234567890"
                );
            },
        );
    }

    #[test]
    fn a_public_repository_is_never_changed_or_linked() {
        remote(
            &[(
                "GET /repos/test/EmbraceNotes HTTP/1.1",
                "200 OK",
                r#"{"full_name":"test/EmbraceNotes","private":false,"archived":false,"permissions":{"push":true}}"#,
                "",
            )],
            |client, base| {
                let request = |method, path: &str| client.request(method, format!("{base}{path}"));
                assert!(
                    prepare_repository(&request, "test/EmbraceNotes", true)
                        .unwrap_err()
                        .contains("no es privado")
                );
            },
        );
    }
}
