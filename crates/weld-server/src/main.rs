//! Weld server binary: P1 foundations (config, DB, auth, projects, UI shell).
//! Default HTTP port 6610 (compat with old server.properties).

use axum::{
    body::{Body, Bytes},
    extract::{Path, Request, State},
    http::{header, HeaderMap, StatusCode, Uri},
    response::{Html, IntoResponse, Redirect, Response},
    routing::{get, post},
    Form, Router,
};
use serde::Deserialize;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use weld_db::Db;

#[derive(Clone)]
struct AppState {
    db: Arc<Mutex<Db>>,
    data_dir: PathBuf,
    requests: Arc<Mutex<u64>>,
}

struct Config {
    data_dir: PathBuf,
    bind: String,
    port: u16,
}

fn config_from_args() -> Config {
    let mut data_dir = std::env::var("WELD_DATA_DIR").unwrap_or_else(|_| "data".into());
    let mut port: u16 = std::env::var("WELD_HTTP_PORT")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(6610);
    let bind = std::env::var("WELD_BIND").unwrap_or_else(|_| "127.0.0.1".into());
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--data-dir" if i + 1 < args.len() => {
                data_dir = args[i + 1].clone();
                i += 2;
            }
            "--port" if i + 1 < args.len() => {
                port = args[i + 1].parse().unwrap_or(port);
                i += 2;
            }
            _ => i += 1,
        }
    }
    Config {
        data_dir: PathBuf::from(data_dir),
        bind,
        port,
    }
}

fn cookie_token(headers: &HeaderMap) -> Option<String> {
    let raw = headers.get(header::COOKIE)?.to_str().ok()?;
    for part in raw.split(';') {
        let part = part.trim();
        if let Some(v) = part.strip_prefix("weld_session=") {
            return Some(v.to_string());
        }
    }
    None
}

fn current_user(state: &AppState, headers: &HeaderMap) -> Option<weld_db::User> {
    let token = cookie_token(headers)?;
    state.db.lock().ok()?.user_by_session(&token).ok()?
}

fn session_redirect(token: &str, loc: &str) -> Response {
    let cookie = format!("weld_session={token}; HttpOnly; Path=/; SameSite=Lax");
    (
        StatusCode::SEE_OTHER,
        [
            (header::LOCATION, loc.to_string()),
            (header::SET_COOKIE, cookie),
        ],
    )
        .into_response()
}

fn err_page(state: &AppState, headers: &HeaderMap, msg: &str) -> Html<String> {
    let user = current_user(state, headers);
    Html(weld_web::page(
        "Error",
        user.as_ref().map(|u| u.name.as_str()),
        &format!(
            "<div class='card'><h1>Error</h1><p>{}</p><p><a href='/'>Home</a></p></div>",
            weld_web::esc(msg)
        ),
    ))
}

async fn home(State(s): State<AppState>, headers: HeaderMap) -> Html<String> {
    let user = current_user(&s, &headers);
    let projects =
        s.db.lock()
            .map(|db| db.list_projects().unwrap_or_default())
            .unwrap_or_default();
    let mut rows = String::new();
    for p in &projects {
        rows.push_str(&format!(
            "<tr><td><a href='/projects/{}'>{}</a></td><td class='muted'>{}</td></tr>",
            weld_web::esc(&p.path),
            weld_web::esc(&p.path),
            weld_web::esc(&p.description)
        ));
    }
    if rows.is_empty() {
        rows = "<tr><td class='muted'>No projects yet.</td></tr>".into();
    }
    let body = format!(
        "<div class='card'><h1>Projects</h1><p><a href='/projects/new'>New project</a></p>\
<table><thead><tr><th>Path</th><th>Description</th></tr></thead><tbody>{rows}</tbody></table></div>"
    );
    Html(weld_web::page(
        "Projects",
        user.as_ref().map(|u| u.name.as_str()),
        &body,
    ))
}

async fn healthz() -> impl IntoResponse {
    axum::Json(serde_json::json!({"status": "ok", "service": "weld"}))
}

async fn metrics(State(s): State<AppState>) -> impl IntoResponse {
    let n = s.requests.lock().map(|v| *v).unwrap_or(0);
    let body = format!(
        "# HELP weld_requests_total Total HTTP requests\n# TYPE weld_requests_total counter\nweld_requests_total {n}\n"
    );
    ([(header::CONTENT_TYPE, "text/plain; version=0.0.4")], body)
}

#[derive(Deserialize)]
struct Creds {
    name: String,
    email: String,
    password: String,
}

#[derive(Deserialize)]
struct LoginForm {
    name: String,
    password: String,
}

async fn signup_form(State(s): State<AppState>, headers: HeaderMap) -> Html<String> {
    let user = current_user(&s, &headers);
    Html(weld_web::page(
        "Sign up",
        user.as_ref().map(|u| u.name.as_str()),
        "<div class='card'><h1>Sign up</h1><form method='post' action='/signup'>\
<div class='row'><label>Name</label><input name='name' required></div>\
<div class='row'><label>Email</label><input name='email' type='email' required></div>\
<div class='row'><label>Password</label><input name='password' type='password' required minlength='8'></div>\
<button>Sign up</button></form></div>",
    ))
}

async fn signup(State(s): State<AppState>, headers: HeaderMap, Form(f): Form<Creds>) -> Response {
    if f.password.len() < 8 || f.name.trim().is_empty() || !f.email.contains('@') {
        return err_page(
            &s,
            &headers,
            "Invalid name/email, or password shorter than 8 characters.",
        )
        .into_response();
    }
    let hash = match weld_auth::hash_password(&f.password) {
        Ok(h) => h,
        Err(e) => return err_page(&s, &headers, &e).into_response(),
    };
    let token = weld_auth::new_token();
    let created = {
        let db = s.db.lock().unwrap();
        match db.create_user(f.name.trim(), f.email.trim(), &hash) {
            Ok(u) => db.create_session(&token, u.id).map(|_| u),
            Err(e) => Err(e),
        }
    };
    match created {
        Ok(_) => session_redirect(&token, "/"),
        Err(e) => err_page(
            &s,
            &headers,
            &format!("Could not sign up (name/email taken?): {e}"),
        )
        .into_response(),
    }
}

async fn login_form(State(s): State<AppState>, headers: HeaderMap) -> Html<String> {
    let user = current_user(&s, &headers);
    Html(weld_web::page(
        "Sign in",
        user.as_ref().map(|u| u.name.as_str()),
        "<div class='card'><h1>Sign in</h1><form method='post' action='/login'>\
<div class='row'><label>Name</label><input name='name' required></div>\
<div class='row'><label>Password</label><input name='password' type='password' required></div>\
<button>Sign in</button></form><p><a href='/signup'>Sign up</a></p></div>",
    ))
}

async fn login(
    State(s): State<AppState>,
    headers: HeaderMap,
    Form(f): Form<LoginForm>,
) -> Response {
    let found = {
        let db = s.db.lock().unwrap();
        db.user_by_name(&f.name).ok().flatten()
    };
    let user = match found {
        Some(u) if weld_auth::verify_password(&f.password, &u.pass_hash) => u,
        _ => return err_page(&s, &headers, "Invalid name or password.").into_response(),
    };
    let token = weld_auth::new_token();
    {
        let db = s.db.lock().unwrap();
        if let Err(e) = db.create_session(&token, user.id) {
            return err_page(&s, &headers, &e).into_response();
        }
    }
    session_redirect(&token, "/")
}

async fn logout(State(s): State<AppState>, headers: HeaderMap) -> Response {
    if let Some(t) = cookie_token(&headers) {
        if let Ok(db) = s.db.lock() {
            let _ = db.delete_session(&t);
        }
    }
    (
        StatusCode::SEE_OTHER,
        [
            (header::LOCATION, "/".to_string()),
            (
                header::SET_COOKIE,
                "weld_session=; HttpOnly; Path=/; Max-Age=0".to_string(),
            ),
        ],
    )
        .into_response()
}

#[derive(Deserialize)]
struct ProjectForm {
    name: String,
    description: String,
}

async fn new_project_form(State(s): State<AppState>, headers: HeaderMap) -> Response {
    if current_user(&s, &headers).is_none() {
        return Redirect::to("/login").into_response();
    }
    Html(weld_web::page(
        "New project",
        current_user(&s, &headers).as_ref().map(|u| u.name.as_str()),
        "<div class='card'><h1>New project</h1><form method='post' action='/projects/new'>\
<div class='row'><label>Name</label><input name='name' required></div>\
<div class='row'><label>Description</label><input name='description'></div>\
<button>Create project</button></form></div>",
    ))
    .into_response()
}

async fn create_project(
    State(s): State<AppState>,
    headers: HeaderMap,
    Form(f): Form<ProjectForm>,
) -> Response {
    let user = match current_user(&s, &headers) {
        Some(u) => u,
        None => return Redirect::to("/login").into_response(),
    };
    let name = f.name.trim().trim_matches('/');
    let project = {
        let db = s.db.lock().unwrap();
        db.create_project(name, None, f.description.trim())
    };
    let project = match project {
        Ok(p) => p,
        Err(e) => return err_page(&s, &headers, &e).into_response(),
    };
    let bare = weld_git::bare_path(&s.data_dir, project.id);
    if let Err(e) = weld_git::init_bare(&bare) {
        return err_page(&s, &headers, &e).into_response();
    }
    let _ = user;
    Redirect::to(&format!("/projects/{}/~files", project.path)).into_response()
}

async fn project_overview(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path(name): Path<String>,
) -> Response {
    let user = current_user(&s, &headers);
    let project = {
        let db = s.db.lock().unwrap();
        db.project_by_path(&name).ok().flatten()
    };
    let p = match project {
        Some(p) => p,
        None => return err_page(&s, &headers, "Project not found.").into_response(),
    };
    let bare = weld_git::bare_path(&s.data_dir, p.id);
    let entries = weld_git::ls_tree(&bare, "HEAD", "").unwrap_or_default();
    let log = weld_git::log_oneline(&bare, "HEAD", 5).unwrap_or_default();
    let body = format!(
        "<div class='card'><h1>{}</h1><p class='muted'>id: {}</p><p>{}</p>\
<p><a href='/projects/{}/~files'>Files</a> · <a href='/projects/{}/~commits'>Commits</a></p>\
<h2>Files ({})</h2><ul>{}</ul><h2>Recent commits</h2><pre>{}</pre></div>",
        weld_web::esc(&p.path),
        p.id,
        weld_web::esc(&p.description),
        weld_web::esc(&p.path),
        weld_web::esc(&p.path),
        entries.len(),
        entries
            .iter()
            .map(|e| format!(
                "<li>{} {}</li>",
                weld_web::esc(&e.kind),
                weld_web::esc(&e.name)
            ))
            .collect::<String>(),
        weld_web::esc(&log.join("\n"))
    );
    Html(weld_web::page(
        &p.path,
        user.as_ref().map(|u| u.name.as_str()),
        &body,
    ))
    .into_response()
}

async fn project_files(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path(name): Path<String>,
) -> Response {
    let user = current_user(&s, &headers);
    let project = {
        let db = s.db.lock().unwrap();
        db.project_by_path(&name).ok().flatten()
    };
    let p = match project {
        Some(p) => p,
        None => return err_page(&s, &headers, "Project not found.").into_response(),
    };
    let bare = weld_git::bare_path(&s.data_dir, p.id);
    let entries = weld_git::ls_tree(&bare, "HEAD", "").unwrap_or_default();
    let mut rows = String::new();
    for e in &entries {
        rows.push_str(&format!(
            "<tr><td>{} <a href='/projects/{}/~files/{}'>{}</a></td><td class='muted'>{}</td></tr>",
            weld_web::esc(&e.kind),
            weld_web::esc(&p.path),
            weld_web::esc(&e.name),
            weld_web::esc(&e.name),
            weld_web::esc(&e.oid[..e.oid.len().min(8)])
        ));
    }
    if rows.is_empty() {
        rows = "<tr><td class='muted'>Empty repository (no commits yet).</td></tr>".into();
    }
    let body = format!(
        "<div class='card'><h1>Files — {}</h1><p><a href='/projects/{}'>Overview</a></p>\
<p>Clone URL: <code>{}</code> (append to the server origin; push needs login or Basic auth)</p>\
<table><thead><tr><th>Name</th><th>Object</th></tr></thead><tbody>{rows}</tbody></table></div>",
        weld_web::esc(&p.path),
        weld_web::esc(&p.path),
        weld_web::esc(&format!("/projects/{}.git", p.path))
    );
    Html(weld_web::page(
        &format!("{} ~files", p.path),
        user.as_ref().map(|u| u.name.as_str()),
        &body,
    ))
    .into_response()
}

async fn project_commits(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path(name): Path<String>,
) -> Response {
    let user = current_user(&s, &headers);
    let project = {
        let db = s.db.lock().unwrap();
        db.project_by_path(&name).ok().flatten()
    };
    let p = match project {
        Some(p) => p,
        None => return err_page(&s, &headers, "Project not found.").into_response(),
    };
    let bare = weld_git::bare_path(&s.data_dir, p.id);
    let log = weld_git::log_oneline(&bare, "HEAD", 20).unwrap_or_default();
    let branches = weld_git::branches(&bare).unwrap_or_default();
    let tags = weld_git::tags(&bare).unwrap_or_default();
    let list = |items: &[String]| {
        if items.is_empty() {
            "<li class='muted'>None</li>".to_string()
        } else {
            items
                .iter()
                .map(|i| format!("<li>{}</li>", weld_web::esc(i)))
                .collect()
        }
    };
    let body = format!(
        "<div class='card'><h1>Commits — {}</h1><p><a href='/projects/{}'>Overview</a> · <a href='/projects/{}/~files'>Files</a></p>\
<h2>Branches</h2><ul>{}</ul><h2>Tags</h2><ul>{}</ul><h2>Log</h2><pre>{}</pre></div>",
        weld_web::esc(&p.path),
        weld_web::esc(&p.path),
        weld_web::esc(&p.path),
        list(&branches),
        list(&tags),
        weld_web::esc(&log.join("\n"))
    );
    Html(weld_web::page(
        &format!("{} ~commits", p.path),
        user.as_ref().map(|u| u.name.as_str()),
        &body,
    ))
    .into_response()
}

fn b64_decode(input: &str) -> Option<Vec<u8>> {
    fn val(c: u8) -> Option<u32> {
        match c {
            b'A'..=b'Z' => Some((c - b'A') as u32),
            b'a'..=b'z' => Some((c - b'a' + 26) as u32),
            b'0'..=b'9' => Some((c - b'0' + 52) as u32),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    }
    let clean: Vec<u8> = input.bytes().filter(|b| *b != b'=').collect();
    let mut out = Vec::new();
    for chunk in clean.chunks(4) {
        let mut n: u32 = 0;
        for (i, b) in chunk.iter().enumerate() {
            n += val(*b)? << (18 - 6 * i);
        }
        out.push((n >> 16) as u8);
        if chunk.len() > 2 {
            out.push((n >> 8) as u8);
        }
        if chunk.len() > 3 {
            out.push(n as u8);
        }
    }
    Some(out)
}

fn basic_auth_user(state: &AppState, headers: &HeaderMap) -> Option<weld_db::User> {
    let raw = headers.get(header::AUTHORIZATION)?.to_str().ok()?;
    let encoded = raw.strip_prefix("Basic ")?;
    let decoded = b64_decode(encoded.trim())?;
    let text = String::from_utf8(decoded).ok()?;
    let (name, pass) = text.split_once(':')?;
    let db = state.db.lock().ok()?;
    let user = db.user_by_name(name).ok()??;
    weld_auth::verify_password(pass, &user.pass_hash).then_some(user)
}

/// Git smart-HTTP transport via `git http-backend` (CGI).
/// Clone URL: http://<host>/projects/<name>.git
/// Upload-pack is public-read; receive-pack requires session or Basic auth.
async fn git_fallback(
    State(s): State<AppState>,
    uri: Uri,
    headers: HeaderMap,
    mut req: Request<Body>,
) -> Response {
    let path = uri.path().to_string();
    let Some(rest) = path.strip_prefix("/projects/") else {
        return (StatusCode::NOT_FOUND, "not found").into_response();
    };
    let Some((name, sub)) = rest.split_once(".git") else {
        return (StatusCode::NOT_FOUND, "not found").into_response();
    };
    let sub = sub.trim_start_matches('/');
    let project = {
        let db = s.db.lock().unwrap();
        db.project_by_path(name).ok().flatten()
    };
    let p = match project {
        Some(p) => p,
        None => return (StatusCode::NOT_FOUND, "project not found").into_response(),
    };
    let query = uri.query().unwrap_or("");
    let needs_auth = sub.contains("receive-pack") || query.contains("git-receive-pack");
    let user = current_user(&s, &headers).or_else(|| basic_auth_user(&s, &headers));
    if needs_auth && user.is_none() {
        return (
            StatusCode::UNAUTHORIZED,
            [(header::WWW_AUTHENTICATE, "Basic realm=\"weld\"")],
            "authentication required for push",
        )
            .into_response();
    }
    let body: Bytes = axum::body::to_bytes(std::mem::take(req.body_mut()), 512 * 1024 * 1024)
        .await
        .unwrap_or_default();
    let projects_root = s.data_dir.join("site").join("projects");
    let mut cmd = tokio::process::Command::new("git");
    cmd.arg("http-backend")
        .env("GIT_PROJECT_ROOT", &projects_root)
        .env("GIT_HTTP_EXPORT_ALL", "1")
        .env("PATH_INFO", format!("/{}.git/{sub}", p.id))
        .env("QUERY_STRING", query)
        .env("REQUEST_METHOD", req.method().as_str())
        .env(
            "CONTENT_TYPE",
            headers
                .get(header::CONTENT_TYPE)
                .and_then(|v| v.to_str().ok())
                .unwrap_or(""),
        )
        .env(
            "REMOTE_USER",
            user.as_ref().map(|u| u.name.as_str()).unwrap_or(""),
        )
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => return (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    };
    if let Some(mut stdin) = child.stdin.take() {
        use tokio::io::AsyncWriteExt;
        let _ = stdin.write_all(&body).await;
    }
    let output = match child.wait_with_output().await {
        Ok(o) => o,
        Err(e) => return (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    };
    let raw = output.stdout;
    // Parse CGI headers.
    let split = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .map(|i| (i, i + 4))
        .or_else(|| {
            raw.windows(2)
                .position(|w| w == b"\n\n")
                .map(|i| (i, i + 2))
        });
    let (head, payload) = match split {
        Some((h, b)) => (&raw[..h], &raw[b..]),
        None => (&raw[..], &[][..]),
    };
    let head_text = String::from_utf8_lossy(head);
    let mut status = StatusCode::OK;
    let mut resp_headers: Vec<(String, String)> = Vec::new();
    for line in head_text.lines() {
        if let Some((k, v)) = line.split_once(':') {
            let (k, v) = (k.trim().to_ascii_lowercase(), v.trim().to_string());
            if k == "status" {
                if let Some(code) = v
                    .split_whitespace()
                    .next()
                    .and_then(|c| c.parse::<u16>().ok())
                {
                    status = StatusCode::from_u16(code).unwrap_or(StatusCode::OK);
                }
            } else {
                resp_headers.push((k, v));
            }
        }
    }
    let mut resp = Response::new(Body::from(payload.to_vec()));
    *resp.status_mut() = status;
    for (k, v) in resp_headers {
        if let (Ok(kn), Ok(vn)) = (
            axum::http::HeaderName::from_bytes(k.as_bytes()),
            axum::http::HeaderValue::from_str(&v),
        ) {
            resp.headers_mut().insert(kn, vn);
        }
    }
    resp
}

#[derive(Deserialize)]
struct EditForm {
    path: String,
    content: String,
    message: String,
}

async fn edit_file(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path(name): Path<String>,
    Form(f): Form<EditForm>,
) -> Response {
    let user = match current_user(&s, &headers) {
        Some(u) => u,
        None => return Redirect::to("/login").into_response(),
    };
    let project = {
        let db = s.db.lock().unwrap();
        db.project_by_path(&name).ok().flatten()
    };
    let p = match project {
        Some(p) => p,
        None => return err_page(&s, &headers, "Project not found.").into_response(),
    };
    let bare = weld_git::bare_path(&s.data_dir, p.id);
    let msg = if f.message.trim().is_empty() {
        "edit via web".to_string()
    } else {
        f.message.trim().to_string()
    };
    match weld_git::commit_file(
        &bare,
        f.path.trim(),
        &f.content,
        &msg,
        &user.name,
        &user.email,
    ) {
        Ok(()) => Redirect::to(&format!("/projects/{}/~files", p.path)).into_response(),
        Err(e) => err_page(&s, &headers, &e).into_response(),
    }
}

async fn file_view(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path((name, path)): Path<(String, String)>,
) -> Response {
    let user = current_user(&s, &headers);
    let project = {
        let db = s.db.lock().unwrap();
        db.project_by_path(&name).ok().flatten()
    };
    let p = match project {
        Some(p) => p,
        None => return err_page(&s, &headers, "Project not found.").into_response(),
    };
    let bare = weld_git::bare_path(&s.data_dir, p.id);
    // Directory?
    let entries = weld_git::ls_tree(&bare, "HEAD", &path).unwrap_or_default();
    let is_dir = entries.iter().any(|e| e.kind == "tree") || path.is_empty();
    let body = if is_dir && !entries.is_empty() {
        let rows: String = entries
            .iter()
            .map(|e| {
                format!(
                    "<tr><td>{} <a href='/projects/{}/~files/{}'>{}</a></td></tr>",
                    weld_web::esc(&e.kind),
                    weld_web::esc(&p.path),
                    weld_web::esc(&format!("{path}{}", e.name)),
                    weld_web::esc(&e.name)
                )
            })
            .collect();
        format!(
            "<div class='card'><h1>{} — {}</h1><table>{rows}</table></div>",
            weld_web::esc(&p.path),
            weld_web::esc(&path)
        )
    } else {
        match weld_git::show_file(&bare, "HEAD", &path) {
            Ok(content) => format!(
                "<div class='card'><h1>{}</h1><p><a href='/projects/{}/~blame/{}'>Blame</a> · <a href='/projects/{}/~files'>Files</a></p>\
<pre>{}</pre><h2>Edit</h2><form method='post' action='/projects/{}/~edit'>\
<input type='hidden' name='path' value='{}'><div class='row'><textarea name='content' rows='14'>{}</textarea></div>\
<div class='row'><label>Commit message</label><input name='message'></div><button>Commit changes</button></form></div>",
                weld_web::esc(&path),
                weld_web::esc(&p.path),
                weld_web::esc(&path),
                weld_web::esc(&p.path),
                weld_web::esc(&content),
                weld_web::esc(&p.path),
                weld_web::esc(&path),
                weld_web::esc(&content)
            ),
            Err(e) => format!("<div class='card'><p>{}</p></div>", weld_web::esc(&e)),
        }
    };
    Html(weld_web::page(
        &path,
        user.as_ref().map(|u| u.name.as_str()),
        &body,
    ))
    .into_response()
}

async fn blame_view(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path((name, path)): Path<(String, String)>,
) -> Response {
    let user = current_user(&s, &headers);
    let project = {
        let db = s.db.lock().unwrap();
        db.project_by_path(&name).ok().flatten()
    };
    let p = match project {
        Some(p) => p,
        None => return err_page(&s, &headers, "Project not found.").into_response(),
    };
    let bare = weld_git::bare_path(&s.data_dir, p.id);
    let text = weld_git::blame(&bare, &path).unwrap_or_default();
    let body = format!(
        "<div class='card'><h1>Blame — {}</h1><pre>{}</pre></div>",
        weld_web::esc(&path),
        weld_web::esc(&text)
    );
    Html(weld_web::page(
        "Blame",
        user.as_ref().map(|u| u.name.as_str()),
        &body,
    ))
    .into_response()
}

async fn commit_view(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path((name, oid)): Path<(String, String)>,
) -> Response {
    let user = current_user(&s, &headers);
    let project = {
        let db = s.db.lock().unwrap();
        db.project_by_path(&name).ok().flatten()
    };
    let p = match project {
        Some(p) => p,
        None => return err_page(&s, &headers, "Project not found.").into_response(),
    };
    let bare = weld_git::bare_path(&s.data_dir, p.id);
    let text = weld_git::show_revision(&bare, &oid).unwrap_or_default();
    let body = format!(
        "<div class='card'><h1>Commit {}</h1><pre>{}</pre></div>",
        weld_web::esc(&oid),
        weld_web::esc(&text)
    );
    Html(weld_web::page(
        "Commit",
        user.as_ref().map(|u| u.name.as_str()),
        &body,
    ))
    .into_response()
}

#[derive(Deserialize)]
struct BranchForm {
    branch: String,
}

async fn branch_create(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path(name): Path<String>,
    Form(f): Form<BranchForm>,
) -> Response {
    if current_user(&s, &headers).is_none() {
        return Redirect::to("/login").into_response();
    }
    let project = {
        let db = s.db.lock().unwrap();
        db.project_by_path(&name).ok().flatten()
    };
    let p = match project {
        Some(p) => p,
        None => return err_page(&s, &headers, "Project not found.").into_response(),
    };
    let bare = weld_git::bare_path(&s.data_dir, p.id);
    match weld_git::create_branch(&bare, f.branch.trim(), "HEAD") {
        Ok(()) => Redirect::to(&format!("/projects/{}/~commits", p.path)).into_response(),
        Err(e) => err_page(&s, &headers, &e).into_response(),
    }
}

async fn branch_delete(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path(name): Path<String>,
    Form(f): Form<BranchForm>,
) -> Response {
    if current_user(&s, &headers).is_none() {
        return Redirect::to("/login").into_response();
    }
    let project = {
        let db = s.db.lock().unwrap();
        db.project_by_path(&name).ok().flatten()
    };
    let p = match project {
        Some(p) => p,
        None => return err_page(&s, &headers, "Project not found.").into_response(),
    };
    let bare = weld_git::bare_path(&s.data_dir, p.id);
    match weld_git::delete_branch(&bare, f.branch.trim()) {
        Ok(()) => Redirect::to(&format!("/projects/{}/~commits", p.path)).into_response(),
        Err(e) => err_page(&s, &headers, &e).into_response(),
    }
}

fn router(state: AppState) -> Router {
    Router::new()
        .route("/", get(home))
        .route("/~projects", get(home))
        .route("/healthz", get(healthz))
        .route("/metrics", get(metrics))
        .route("/login", get(login_form).post(login))
        .route("/signup", get(signup_form).post(signup))
        .route("/logout", post(logout))
        .route("/projects/new", get(new_project_form).post(create_project))
        .route("/projects/{name}", get(project_overview))
        .route("/projects/{name}/~files", get(project_files))
        .route("/projects/{name}/~files/{*path}", get(file_view))
        .route("/projects/{name}/~blame/{*path}", get(blame_view))
        .route("/projects/{name}/~commits", get(project_commits))
        .route("/projects/{name}/~commits/{oid}", get(commit_view))
        .route("/projects/{name}/~edit", post(edit_file))
        .route("/projects/{name}/~branches/create", post(branch_create))
        .route("/projects/{name}/~branches/delete", post(branch_delete))
        .fallback(git_fallback)
        .layer(axum::middleware::from_fn_with_state(
            state.clone(),
            |State(s): State<AppState>,
             req: axum::http::Request<axum::body::Body>,
             next: axum::middleware::Next| async move {
                if let Ok(mut n) = s.requests.lock() {
                    *n += 1;
                }
                next.run(req).await
            },
        ))
        .with_state(state)
}

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    let args: Vec<String> = std::env::args().collect();
    let cmd = args.get(1).map(|s| s.as_str()).unwrap_or("run");
    let cfg = config_from_args();

    if let Err(e) = weld_git::ensure_git() {
        eprintln!("weld: {e} (git is required on PATH)");
        std::process::exit(2);
    }

    let db_path = cfg.data_dir.join("weld.db");
    let db = match Db::open(&db_path) {
        Ok(db) => db,
        Err(e) => {
            eprintln!("weld: cannot open database {}: {e}", db_path.display());
            std::process::exit(2);
        }
    };

    if cmd == "check" {
        println!(
            "weld check ok: git present, database {} open",
            db_path.display()
        );
        return;
    }

    let state = AppState {
        db: Arc::new(Mutex::new(db)),
        data_dir: cfg.data_dir.clone(),
        requests: Arc::new(Mutex::new(0)),
    };
    let app = router(state);
    let addr = format!("{}:{}", cfg.bind, cfg.port);
    let listener = tokio::net::TcpListener::bind(&addr)
        .await
        .unwrap_or_else(|e| panic!("bind {addr}: {e}"));
    tracing::info!(
        "Weld listening on http://{addr} (data: {})",
        cfg.data_dir.display()
    );
    axum::serve(listener, app)
        .await
        .unwrap_or_else(|e| panic!("server: {e}"));
}
