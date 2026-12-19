//! Weld server binary: P1 foundations (config, DB, auth, projects, UI shell).
//! Default HTTP port 6610 (compat with old server.properties).

use axum::{
    extract::{Path, State},
    http::{header, HeaderMap, StatusCode},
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
            "<tr><td>{} {}</td><td class='muted'>{}</td></tr>",
            weld_web::esc(&e.kind),
            weld_web::esc(&e.name),
            weld_web::esc(&e.oid[..e.oid.len().min(8)])
        ));
    }
    if rows.is_empty() {
        rows = "<tr><td class='muted'>Empty repository (no commits yet).</td></tr>".into();
    }
    let body = format!(
        "<div class='card'><h1>Files — {}</h1><p><a href='/projects/{}'>Overview</a></p>\
<table><thead><tr><th>Name</th><th>Object</th></tr></thead><tbody>{rows}</tbody></table></div>",
        weld_web::esc(&p.path),
        weld_web::esc(&p.path)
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
        .route("/projects/{name}/~commits", get(project_commits))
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
