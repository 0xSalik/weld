//! Weld server binary: P1 foundations (config, DB, auth, projects, UI shell).
//! Default HTTP port 6610 (compat with old server.properties).
#![allow(dead_code)]

use axum::{
    body::{Body, Bytes},
    extract::{Path, Query, Request, State},
    http::{header, HeaderMap, StatusCode, Uri},
    response::{Html, IntoResponse, Redirect, Response},
    routing::{any, get, post, put},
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
    port: u16,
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
    let user = state.db.lock().ok()?.user_by_session(&token).ok()??;
    if user.disabled {
        return None;
    }
    Some(user)
}

fn totp_from_secret(secret_b32: &str) -> Option<totp_rs::TOTP> {
    let bytes = totp_rs::Secret::Encoded(secret_b32.to_string())
        .to_bytes()
        .ok()?;
    totp_rs::TOTP::new(
        totp_rs::Algorithm::SHA1,
        6,
        1,
        30,
        bytes,
        None,
        String::new(),
    )
    .ok()
}

fn totp_verify(secret_b32: &str, code: &str) -> bool {
    let Some(totp) = totp_from_secret(secret_b32) else {
        return false;
    };
    totp.check_current(code.trim()).unwrap_or(false)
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
        "<div class='card'><h1>Projects</h1><p><a href='/projects/new'>New project</a> · <a href='/~import'>Import repository</a></p>\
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
    let _ = user;
    if !signups_open(&s) {
        return Html(weld_web::page_auth(
            "Sign up",
            "<div class='card auth-card'><h1>Sign up</h1><p>Signups are disabled on this instance. Contact an administrator for an account.</p><p><a href='/login'>Sign in</a></p></div>",
        ));
    }
    let min_len = {
        let db = s.db.lock().unwrap();
        db.site_settings()
            .map(|st| st.password_min_length.max(1))
            .unwrap_or(8)
    };
    Html(weld_web::page_auth(
        "Sign up",
        &format!(
            "<div class='card auth-card'><h1>Sign up</h1><form method='post' action='/signup'>\
<div class='row'><label>Name</label><input name='name' required></div>\
<div class='row'><label>Email</label><input name='email' type='email' required></div>\
<div class='row'><label>Password</label><input name='password' type='password' required minlength='{min_len}'></div>\
<button>Sign up</button></form></div>"
        ),
    ))
}

async fn signup(State(s): State<AppState>, headers: HeaderMap, Form(f): Form<Creds>) -> Response {
    if f.name.trim().is_empty() || !f.email.contains('@') {
        return err_page(&s, &headers, "Invalid name/email.").into_response();
    }
    let settings = match signup_gate(&s, &f.email) {
        Ok(st) => st,
        Err((_, msg)) => return err_page(&s, &headers, &msg).into_response(),
    };
    if let Some(e) = password_policy_error(&settings, &f.password) {
        return err_page(&s, &headers, &e).into_response();
    }
    let hash = match weld_auth::hash_password(&f.password) {
        Ok(h) => h,
        Err(e) => return err_page(&s, &headers, &e).into_response(),
    };
    let token = weld_auth::new_token();
    let created = {
        let db = s.db.lock().unwrap();
        match db.create_user(f.name.trim(), f.email.trim(), &hash) {
            Ok(u) => {
                let _ = db.add_user_to_group_by_name(&settings.default_group, u.id);
                db.create_session(&token, u.id).map(|_| u)
            }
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
    let sso_link = if oidc_configured() {
        "<p><a href='/auth/oidc/login'>Sign in with SSO</a></p>"
    } else {
        ""
    };
    let _ = user;
    Html(weld_web::page_auth(
        "Sign in",
        &format!(
            "<div class='card auth-card'><h1>Sign in</h1><form method='post' action='/login'>\
<div class='row'><label>Name</label><input name='name' required></div>\
<div class='row'><label>Password</label><input name='password' type='password' required></div>\
<button>Sign in</button></form><p><a href='/signup'>Sign up</a> · <a href='/~password-reset'>Forgot password?</a></p>{sso_link}\
<form method='post' action='/~password-reset/request'><div class='row'><label>Reset by email</label><input name='email' type='email' placeholder='you@example.com'></div><button class='ghost'>Email reset link</button></form></div>"
        ),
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
        Some(u) if !u.disabled && weld_auth::verify_password(&f.password, &u.pass_hash) => u,
        _ => return err_page(&s, &headers, "Invalid name or password.").into_response(),
    };
    if user.totp_enabled && !user.totp_secret.is_empty() {
        // Second factor required: park a short-lived pending token in a cookie.
        let pending = weld_auth::new_token();
        let now = s.db.lock().unwrap().now_unix();
        let _ = s.db.lock().unwrap().create_pending_token(
            user.id,
            "2fa",
            &sha256_hex(pending.as_bytes()),
            now + 600,
        );
        let cookie = format!("weld_2fa_pending={pending}; HttpOnly; Path=/; SameSite=Lax");
        return (
            StatusCode::SEE_OTHER,
            [
                (header::LOCATION, "/login/2fa".to_string()),
                (header::SET_COOKIE, cookie),
            ],
        )
            .into_response();
    }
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
    write_hook_files(&s.data_dir, s.port, project.id);
    let _ = user;
    with_flash(
        Redirect::to(&format!("/projects/{}/~files", project.path)).into_response(),
        "Project created",
    )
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
    let fork_block = match &user {
        Some(u) => {
            let watching =
                s.db.lock()
                    .unwrap()
                    .is_watching("project", p.id, u.id)
                    .unwrap_or(false);
            format!(
                "<form method='post' action='/projects/{}/~fork' style='display:inline'><input name='name' placeholder='fork name' required> <input name='description' placeholder='description'> <button class='ghost'>Fork</button></form> \
<form method='post' action='/projects/{}/~watch' style='display:inline'><button class='ghost'>{}</button></form>",
                weld_web::esc(&p.path),
                weld_web::esc(&p.path),
                if watching { "Unwatch project" } else { "Watch project" }
            )
        }
        None => String::new(),
    };
    let body = format!(
        "<div class='card'><h1>{}</h1><p class='muted'>id: {}</p><p>{}</p>\
<p><a href='/projects/{}/~files'>Files</a> · <a href='/projects/{}/~commits'>Commits</a></p><p>{fork_block}</p>\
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
    // Last-commit-per-entry via DB cache keyed by HEAD oid.
    let head_oid = weld_git::head_oid(&bare);
    let last_commits: Vec<(String, String, String, String)> = if head_oid.is_empty() {
        Vec::new()
    } else {
        let cached = {
            let db = s.db.lock().unwrap();
            db.last_commit_cache_get(p.id, &head_oid)
                .unwrap_or_default()
        };
        if !cached.is_empty() || entries.is_empty() {
            cached
        } else {
            let computed = weld_git::last_commit_per_path(&bare, "HEAD")
                .unwrap_or_default()
                .into_iter()
                .map(|lc| (lc.path, lc.author, lc.subject, lc.date))
                .collect::<Vec<_>>();
            let _ =
                s.db.lock()
                    .unwrap()
                    .last_commit_cache_put(p.id, &head_oid, &computed);
            computed
        }
    };
    let find_last = |e: &weld_git::TreeEntry| -> Option<&(String, String, String, String)> {
        if e.kind == "tree" {
            let prefix = format!("{}/", e.name);
            last_commits
                .iter()
                .find(|(path, _, _, _)| path.starts_with(&prefix))
        } else {
            last_commits.iter().find(|(path, _, _, _)| path == &e.name)
        }
    };
    let mut rows = String::new();
    for e in &entries {
        let (author, message, date) = match find_last(e) {
            Some((_, a, m, d)) => (a.clone(), m.clone(), d.clone()),
            None => (String::new(), String::new(), String::new()),
        };
        rows.push_str(&format!(
            "<tr><td>{} <a href='/projects/{}/~files/{}'>{}</a></td><td>{}</td><td>{}</td><td class='muted'>{}</td></tr>",
            weld_web::esc(&e.kind),
            weld_web::esc(&p.path),
            weld_web::esc(&e.name),
            weld_web::esc(&e.name),
            weld_web::esc(&author),
            weld_web::esc(&message),
            weld_web::esc(&date)
        ));
    }
    if rows.is_empty() {
        rows = "<tr><td class='muted'>Empty repository (no commits yet).</td></tr>".into();
    }
    let body = format!(
        "<div class='card'><h1>Files — {}</h1><p><a href='/projects/{}'>Overview</a> · <a href='/projects/{}/~compare'>Compare revisions</a></p>\
<p>Clone URL: <code>{}</code> (append to the server origin; push needs login or Basic auth)</p>\
<form method='post' action='/projects/{}/~upload' enctype='multipart/form-data'>\
<input name='path' placeholder='destination path (optional)'> <input type='file' name='file' required> <button>Upload file</button></form>\
<table><thead><tr><th>Name</th><th>Last commit author</th><th>Message</th><th>Date</th></tr></thead><tbody>{rows}</tbody></table></div>",
        weld_web::esc(&p.path),
        weld_web::esc(&p.path),
        weld_web::esc(&p.path),
        weld_web::esc(&format!("/projects/{}.git", p.path)),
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

#[derive(Deserialize)]
struct PullForm {
    title: String,
    body: String,
    source_branch: String,
    target_branch: String,
    merge_strategy: String,
}

fn pull_row(project_path: &str, p: &weld_db::PullRequest) -> String {
    format!(
        "<tr><td><a href='/projects/{}/~pulls/{}'>#{}</a></td><td>{}</td><td>{} → {}</td><td>{}</td></tr>",
        weld_web::esc(project_path),
        p.number,
        p.number,
        weld_web::esc(&p.title),
        weld_web::esc(&p.source_branch),
        weld_web::esc(&p.target_branch),
        badge_html(&p.state)
    )
}

async fn pulls_list(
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
    let pulls = {
        let db = s.db.lock().unwrap();
        db.list_pulls(Some(p.id)).unwrap_or_default()
    };
    let rows: String = pulls.iter().map(|pr| pull_row(&p.path, pr)).collect();
    let body = format!(
        "<div class='card'><h1>Pull Requests — {}</h1>\
<form method='post' action='/projects/{}/~pulls'>\
<div class='row'><label>Title</label><input name='title' required></div>\
<div class='row'><label>Description</label><textarea name='body' rows='3'></textarea></div>\
<div class='row'><label>Source branch</label><input name='source_branch' required></div>\
<div class='row'><label>Target branch</label><input name='target_branch' required></div>\
<div class='row'><label>Merge strategy</label><select name='merge_strategy'>\
<option>CREATE_MERGE_COMMIT_IF_NECESSARY</option><option>CREATE_MERGE_COMMIT</option>\
<option>SQUASH_SOURCE_BRANCH_COMMITS</option><option>REBASE_SOURCE_BRANCH_COMMITS</option></select></div>\
<button>Create pull request</button></form>\
<table><thead><tr><th>#</th><th>Title</th><th>Branches</th><th>State</th></tr></thead><tbody>{rows}</tbody></table></div>",
        weld_web::esc(&p.path),
        weld_web::esc(&p.path)
    );
    Html(weld_web::page(
        "Pull requests",
        user.as_ref().map(|u| u.name.as_str()),
        &body,
    ))
    .into_response()
}

async fn pulls_global(State(s): State<AppState>, headers: HeaderMap) -> Html<String> {
    let user = current_user(&s, &headers);
    let pulls = {
        let db = s.db.lock().unwrap();
        db.list_pulls(None).unwrap_or_default()
    };
    let rows: String = pulls
        .iter()
        .map(|pr| {
            format!(
                "<tr><td>{} #{}</td><td>{}</td><td>{}</td></tr>",
                pr.project_id,
                pr.number,
                weld_web::esc(&pr.title),
                weld_web::esc(&pr.state)
            )
        })
        .collect();
    Html(weld_web::page(
        "Pull requests",
        user.as_ref().map(|u| u.name.as_str()),
        &format!(
            "<div class='card'><h1>Pull Requests</h1><table><tbody>{rows}</tbody></table></div>"
        ),
    ))
}

async fn pull_create(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path(name): Path<String>,
    Form(f): Form<PullForm>,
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
    let created = {
        let db = s.db.lock().unwrap();
        db.create_pull(
            p.id,
            f.title.trim(),
            &f.body,
            f.source_branch.trim(),
            f.target_branch.trim(),
            user.id,
            &f.merge_strategy,
        )
    };
    match created {
        Ok(pr) => {
            let src = pr.source_branch.clone();
            let _ = enqueue_triggered(&s, &p, &src, "", TriggerKind::PullOpened);
            let link = format!("/projects/{}/~pulls/{}", p.path, pr.number);
            let watchers =
                s.db.lock()
                    .unwrap()
                    .watchers("project", p.id)
                    .unwrap_or_default();
            notify_many(
                &s,
                &watchers,
                Some(user.id),
                "pull.opened",
                &format!("New pull request #{}: {}", pr.number, pr.title),
                &link,
            );
            fire_webhooks(
                s.clone(),
                p.id,
                "pull.opened",
                serde_json::json!({"project": p.path, "number": pr.number, "title": pr.title}),
            );
            with_flash(
                Redirect::to(&format!("/projects/{}/~pulls/{}", p.path, pr.number)).into_response(),
                "Pull request created",
            )
        }
        Err(e) => err_page(&s, &headers, &e).into_response(),
    }
}

async fn pull_detail(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path((name, number)): Path<(String, i64)>,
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
    let pr = {
        let db = s.db.lock().unwrap();
        db.pull_by_number(p.id, number).ok().flatten()
    };
    let pr = match pr {
        Some(pr) => pr,
        None => return err_page(&s, &headers, "Pull request not found.").into_response(),
    };
    let bare = weld_git::bare_path(&s.data_dir, p.id);
    let ahead =
        weld_git::log_range(&bare, &pr.target_branch, &pr.source_branch).unwrap_or_default();
    let activity = {
        let db = s.db.lock().unwrap();
        db.pr_activity(pr.id).unwrap_or_default()
    };
    let comments: String = activity
        .iter()
        .map(|c| format!("<li>{}</li>", weld_web::esc(c)))
        .collect();
    let watching_pull = user
        .as_ref()
        .map(|u| {
            s.db.lock()
                .unwrap()
                .is_watching("pull", pr.id, u.id)
                .unwrap_or(false)
        })
        .unwrap_or(false);
    let reactions_block = reactions_block(
        &s,
        "pull",
        pr.id,
        &format!(
            "/projects/{}/~pulls/{}/reaction",
            weld_web::esc(&p.path),
            pr.number
        ),
        watching_pull,
    );
    let body = format!(
        "<div class='card'><h1>#{} {}</h1><p>{} → {} · <b>{}</b> · strategy {}</p><p>{}</p>\
<h2>Commits ahead ({})</h2><pre>{}</pre>\
{reactions_block}<h2>Comments</h2><ul>{comments}</ul>\
<form method='post' action='/projects/{}/~pulls/{}/comments'><div class='row'><textarea name='body' rows='3' required></textarea></div><button>Comment</button></form>\
<h2>Review</h2><form method='post' action='/projects/{}/~pulls/{}/reviews'>\
<select name='state'><option>approved</option><option>changes_requested</option><option>commented</option></select> \
<input name='body' placeholder='review comment'> <button>Submit review</button></form>\
<form method='post' action='/projects/{}/~pulls/{}/merge'><button>Merge pull request</button></form> \
<form method='post' action='/projects/{}/~pulls/{}/discard'><button class='ghost'>Discard</button></form> \
<form method='post' action='/projects/{}/~pulls/{}/reopen'><button class='ghost'>Reopen</button></form></div>",
        pr.number,
        weld_web::esc(&pr.title),
        weld_web::esc(&pr.source_branch),
        weld_web::esc(&pr.target_branch),
        weld_web::esc(&pr.state),
        weld_web::esc(&pr.merge_strategy),
        weld_web::esc(&pr.body),
        ahead.len(),
        weld_web::esc(&ahead.join("\n")),
        weld_web::esc(&p.path), pr.number,
        weld_web::esc(&p.path), pr.number,
        weld_web::esc(&p.path), pr.number,
        weld_web::esc(&p.path), pr.number,
        weld_web::esc(&p.path), pr.number,
    );
    Html(weld_web::page(
        "Pull request",
        user.as_ref().map(|u| u.name.as_str()),
        &body,
    ))
    .into_response()
}

#[derive(Deserialize)]
struct BodyForm {
    body: String,
}
#[derive(Deserialize)]
struct ReviewForm {
    state: String,
    body: String,
}

async fn pull_comment(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path((name, number)): Path<(String, i64)>,
    Form(f): Form<BodyForm>,
) -> Response {
    let user = match current_user(&s, &headers) {
        Some(u) => u,
        None => return Redirect::to("/login").into_response(),
    };
    let pr = lookup_pull(&s, &name, number);
    match pr {
        Ok((p, pr)) => {
            let _ = s.db.lock().unwrap().add_pr_comment(pr.id, user.id, &f.body);
            let mut recipients =
                s.db.lock()
                    .unwrap()
                    .watchers("pull", pr.id)
                    .unwrap_or_default();
            recipients.push(pr.author_id);
            notify_many(
                &s,
                &recipients,
                Some(user.id),
                "pull.comment",
                &format!("Comment on pull request #{}: {}", pr.number, pr.title),
                &format!("/projects/{}/~pulls/{}", p.path, pr.number),
            );
            Redirect::to(&format!("/projects/{}/~pulls/{}", p.path, pr.number)).into_response()
        }
        Err(e) => err_page(&s, &headers, &e).into_response(),
    }
}

async fn pull_review(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path((name, number)): Path<(String, i64)>,
    Form(f): Form<ReviewForm>,
) -> Response {
    let user = match current_user(&s, &headers) {
        Some(u) => u,
        None => return Redirect::to("/login").into_response(),
    };
    match lookup_pull(&s, &name, number) {
        Ok((p, pr)) => {
            let _ =
                s.db.lock()
                    .unwrap()
                    .add_pr_review(pr.id, user.id, &f.state, &f.body);
            let mut recipients =
                s.db.lock()
                    .unwrap()
                    .watchers("pull", pr.id)
                    .unwrap_or_default();
            recipients.push(pr.author_id);
            notify_many(
                &s,
                &recipients,
                Some(user.id),
                "pull.review",
                &format!(
                    "Review ({}) on pull request #{}: {}",
                    f.state, pr.number, pr.title
                ),
                &format!("/projects/{}/~pulls/{}", p.path, pr.number),
            );
            Redirect::to(&format!("/projects/{}/~pulls/{}", p.path, pr.number)).into_response()
        }
        Err(e) => err_page(&s, &headers, &e).into_response(),
    }
}

fn lookup_pull(
    s: &AppState,
    name: &str,
    number: i64,
) -> Result<(weld_db::Project, weld_db::PullRequest), String> {
    let db = s.db.lock().map_err(|e| e.to_string())?;
    let p = db
        .project_by_path(name)
        .map_err(|e| e.to_string())?
        .ok_or("project not found")?;
    let pr = db
        .pull_by_number(p.id, number)
        .map_err(|e| e.to_string())?
        .ok_or("pull request not found")?;
    Ok((p, pr))
}

async fn pull_merge(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path((name, number)): Path<(String, i64)>,
) -> Response {
    let user = match current_user(&s, &headers) {
        Some(u) => u,
        None => return Redirect::to("/login").into_response(),
    };
    match lookup_pull(&s, &name, number) {
        Ok((p, pr)) => {
            // Branch-protection approval gate.
            let required = {
                let db = s.db.lock().unwrap();
                let rules = db.list_protection(p.id).unwrap_or_default();
                rules
                    .iter()
                    .filter(|r| pattern_matches(&r.pattern, &pr.target_branch))
                    .map(|r| r.required_approvals)
                    .max()
                    .unwrap_or(0)
            };
            if required > 0 {
                let approvals = s.db.lock().unwrap().pr_approval_count(pr.id).unwrap_or(0);
                if approvals < required {
                    return err_page(
                        &s,
                        &headers,
                        &format!("merge blocked by branch protection: {approvals}/{required} required approvals"),
                    )
                    .into_response();
                }
            }
            let bare = weld_git::bare_path(&s.data_dir, p.id);
            match weld_git::merge_pull(
                &bare,
                &pr.source_branch,
                &pr.target_branch,
                &pr.merge_strategy,
                &user.name,
                &user.email,
            ) {
                Ok(()) => {
                    let _ = s.db.lock().unwrap().set_pull_state(pr.id, "merged");
                    let _ = enqueue_triggered(
                        &s,
                        &p,
                        &pr.source_branch.clone(),
                        "",
                        TriggerKind::PullMerged,
                    );
                    let mut recipients =
                        s.db.lock()
                            .unwrap()
                            .watchers("pull", pr.id)
                            .unwrap_or_default();
                    recipients.push(pr.author_id);
                    notify_many(
                        &s,
                        &recipients,
                        Some(user.id),
                        "pull.merged",
                        &format!("Pull request #{} merged: {}", pr.number, pr.title),
                        &format!("/projects/{}/~pulls/{}", p.path, pr.number),
                    );
                    fire_webhooks(
                        s.clone(),
                        p.id,
                        "pull.merged",
                        serde_json::json!({"project": p.path, "number": pr.number, "title": pr.title}),
                    );
                    Redirect::to(&format!("/projects/{}/~pulls/{}", p.path, pr.number))
                        .into_response()
                }
                Err(e) => err_page(&s, &headers, &format!("merge failed: {e}")).into_response(),
            }
        }
        Err(e) => err_page(&s, &headers, &e).into_response(),
    }
}

async fn pull_discard(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path((name, number)): Path<(String, i64)>,
) -> Response {
    let _ = current_user(&s, &headers);
    match lookup_pull(&s, &name, number) {
        Ok((p, pr)) => {
            let _ = s.db.lock().unwrap().set_pull_state(pr.id, "discarded");
            let _ = enqueue_triggered(
                &s,
                &p,
                &pr.source_branch.clone(),
                "",
                TriggerKind::PullDiscarded,
            );
            Redirect::to(&format!("/projects/{}/~pulls/{}", p.path, pr.number)).into_response()
        }
        Err(e) => err_page(&s, &headers, &e).into_response(),
    }
}

async fn pull_reopen(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path((name, number)): Path<(String, i64)>,
) -> Response {
    let _ = current_user(&s, &headers);
    match lookup_pull(&s, &name, number) {
        Ok((p, pr)) => {
            let _ = s.db.lock().unwrap().set_pull_state(pr.id, "open");
            Redirect::to(&format!("/projects/{}/~pulls/{}", p.path, pr.number)).into_response()
        }
        Err(e) => err_page(&s, &headers, &e).into_response(),
    }
}

#[derive(Deserialize)]
struct CodeCommentForm {
    path: String,
    line_start: i64,
    body: String,
}

async fn code_comments(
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
    let comments = {
        let db = s.db.lock().unwrap();
        db.list_code_comments(p.id).unwrap_or_default()
    };
    // Remap comment positions through later commits using the stored line snapshot.
    let bare = weld_git::bare_path(&s.data_dir, p.id);
    let head_oid = weld_git::head_oid(&bare);
    let mut file_lines: std::collections::HashMap<String, Vec<String>> =
        std::collections::HashMap::new();
    for c in &comments {
        if !file_lines.contains_key(&c.path) {
            let content = weld_git::show_file(&bare, "HEAD", &c.path).unwrap_or_default();
            file_lines.insert(
                c.path.clone(),
                content.lines().map(|l| l.trim().to_string()).collect(),
            );
        }
    }
    let rows: String = comments
        .iter()
        .map(|c| {
            let (disp_line, note) = if c.commit_oid == head_oid || c.line_text.is_empty() {
                (c.line_start, String::new())
            } else if let Some(lines) = file_lines.get(&c.path) {
                let orig = c.line_start.max(1) as usize;
                match lines
                    .iter()
                    .enumerate()
                    .filter(|(_, l)| **l == c.line_text)
                    .min_by_key(|(idx, _)| idx.abs_diff(orig.saturating_sub(1)))
                {
                    Some((idx, _)) => (
                        (idx + 1) as i64,
                        format!(" (remapped {} → {}, was @{})", c.line_start, idx + 1, &c.commit_oid[..c.commit_oid.len().min(8)]),
                    ),
                    None => (
                        c.line_start,
                        format!(" (line moved/removed since @{})", &c.commit_oid[..c.commit_oid.len().min(8)]),
                    ),
                }
            } else {
                (c.line_start, String::new())
            };
            format!(
                "<li>{}:{} — {}{}{} <form method='post' action='/projects/{}/~code-comments/{}/resolve' style='display:inline'><button class='ghost'>Resolve</button></form></li>",
                weld_web::esc(&c.path),
                disp_line,
                weld_web::esc(&c.body),
                if c.resolved { " (resolved)" } else { "" },
                weld_web::esc(&note),
                weld_web::esc(&p.path),
                c.id
            )
        })
        .collect();
    let body = format!(
        "<div class='card'><h1>Code Comments — {}</h1><ul>{rows}</ul>\
<form method='post' action='/projects/{}/~code-comments'>\
<div class='row'><label>Path</label><input name='path' required></div>\
<div class='row'><label>Line</label><input name='line_start' type='number' value='1'></div>\
<div class='row'><label>Comment</label><textarea name='body' rows='3' required></textarea></div>\
<button>Add code comment</button></form></div>",
        weld_web::esc(&p.path),
        weld_web::esc(&p.path)
    );
    Html(weld_web::page(
        "Code comments",
        user.as_ref().map(|u| u.name.as_str()),
        &body,
    ))
    .into_response()
}

async fn code_comment_create(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path(name): Path<String>,
    Form(f): Form<CodeCommentForm>,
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
    let oid = weld_git::head_oid(&bare);
    // Snapshot the commented line so it can be remapped through later commits.
    let line_text = weld_git::show_file(&bare, "HEAD", f.path.trim())
        .map(|content| {
            content
                .lines()
                .nth(f.line_start.saturating_sub(1) as usize)
                .unwrap_or("")
                .trim()
                .to_string()
        })
        .unwrap_or_default();
    let _ = s.db.lock().unwrap().add_code_comment(
        p.id,
        &oid,
        f.path.trim(),
        f.line_start,
        &f.body,
        user.id,
        &line_text,
    );
    Redirect::to(&format!("/projects/{}/~code-comments", p.path)).into_response()
}

async fn code_comment_resolve(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path((name, id)): Path<(String, i64)>,
) -> Response {
    let _ = current_user(&s, &headers);
    let _ = s.db.lock().unwrap().resolve_code_comment(id);
    Redirect::to(&format!("/projects/{}/~code-comments", name)).into_response()
}

#[derive(Deserialize)]
struct QueryParam {
    q: Option<String>,
}

fn issue_map(s: &AppState, i: &weld_db::Issue) -> std::collections::HashMap<String, String> {
    let mut m = std::collections::HashMap::new();
    m.insert("Title".into(), i.title.clone());
    m.insert("State".into(), i.state.clone());
    m.insert("Labels".into(), i.labels.clone());
    m.insert("Body".into(), i.body.clone());
    m.insert("Number".into(), i.number.to_string());
    let author =
        s.db.lock()
            .map(|db| db.user_by_id(i.author_id).ok().flatten().map(|u| u.name))
            .ok()
            .flatten()
            .unwrap_or_default();
    m.insert("Author".into(), author);
    m
}

fn filter_issues(
    s: &AppState,
    issues: Vec<weld_db::Issue>,
    q: Option<&str>,
    user_name: Option<&str>,
) -> Result<Vec<weld_db::Issue>, String> {
    let Some(text) = q.filter(|t| !t.trim().is_empty()) else {
        return Ok(issues);
    };
    let query = weld_query::parse(text)?;
    let mut out: Vec<weld_db::Issue> = issues
        .into_iter()
        .filter(|i| weld_query::query_matches(&query, &issue_map(s, i), user_name))
        .collect();
    if let Some((field, desc)) = &query.order_by {
        out.sort_by(|a, b| {
            let ka = issue_map(s, a).get(field).cloned().unwrap_or_default();
            let kb = issue_map(s, b).get(field).cloned().unwrap_or_default();
            if *desc {
                kb.cmp(&ka)
            } else {
                ka.cmp(&kb)
            }
        });
    }
    Ok(out)
}

fn lookup_project(s: &AppState, name: &str) -> Result<weld_db::Project, String> {
    let db = s.db.lock().map_err(|e| e.to_string())?;
    db.project_by_path(name)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "Project not found.".to_string())
}

fn lookup_issue(
    s: &AppState,
    name: &str,
    number: i64,
) -> Result<(weld_db::Project, weld_db::Issue), String> {
    let p = lookup_project(s, name)?;
    let db = s.db.lock().map_err(|e| e.to_string())?;
    let i = db
        .issue_by_number(p.id, number)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "Issue not found.".to_string())?;
    Ok((p, i))
}

#[derive(Deserialize)]
struct IssueForm {
    title: String,
    body: String,
    labels: String,
}

async fn issues_list(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path(name): Path<String>,
    Query(qp): Query<QueryParam>,
) -> Response {
    let user = current_user(&s, &headers);
    let p = match lookup_project(&s, &name) {
        Ok(p) => p,
        Err(e) => return err_page(&s, &headers, &e).into_response(),
    };
    let all = {
        let db = s.db.lock().unwrap();
        db.list_issues(Some(p.id)).unwrap_or_default()
    };
    let filtered = match filter_issues(
        &s,
        all,
        qp.q.as_deref(),
        user.as_ref().map(|u| u.name.as_str()),
    ) {
        Ok(v) => v,
        Err(e) => return err_page(&s, &headers, &format!("query error: {e}")).into_response(),
    };
    let rows: String = filtered
        .iter()
        .map(|i| format!(
            "<tr><td><a href='/projects/{}/~issues/{}'>#{}</a></td><td>{}</td><td>{}</td><td>{}</td></tr>",
            weld_web::esc(&p.path),
            i.number,
            i.number,
            weld_web::esc(&i.title),
            weld_web::esc(&i.labels),
            badge_html(&i.state)
        ))
        .collect();
    let saved = match &user {
        Some(u) => {
            let db = s.db.lock().unwrap();
            db.saved_queries(u.id, "issues").unwrap_or_default()
        }
        None => Vec::new(),
    };
    let saved_rows: String = saved
        .iter()
        .map(|(n, q)| {
            format!(
                "<li>{} — <code>{}</code></li>",
                weld_web::esc(n),
                weld_web::esc(q)
            )
        })
        .collect();
    let body = format!(
        "<div class='card'><h1>Issues — {}</h1>\
<form method='get' action='/projects/{}/~issues'><input name='q' value='{}' placeholder='Query e.g. \"State\" is \"Open\"'><button>Search</button></form>\
<p><a href='/projects/{}/~boards'>Boards</a> · <a href='/projects/{}/~iterations'>Iterations</a> · <a href='/projects/{}/~service-desk'>Service desk</a></p>\
<form method='post' action='/projects/{}/~issues'>\
<div class='row'><label>Title</label><input name='title' required></div>\
<div class='row'><label>Body</label><textarea name='body' rows='3'></textarea></div>\
<div class='row'><label>Labels (comma separated)</label><input name='labels'></div>\
<button>Create issue</button></form>\
<input id='live-filter' placeholder='Filter loaded issues…' style='margin-bottom:12px'><table><thead><tr><th>#</th><th>Title</th><th>Labels</th><th>State</th></tr></thead><tbody id='issue-rows'>{rows}</tbody></table><script>document.getElementById('live-filter')?.addEventListener('input',function(e){{var q=e.target.value.toLowerCase();document.querySelectorAll('#issue-rows tr').forEach(function(r){{r.style.display=r.textContent.toLowerCase().includes(q)?'':'none';}});}});</script>\
<h2>Saved queries</h2><ul>{saved_rows}</ul>\
<form method='post' action='/~saved-queries'><input type='hidden' name='kind' value='issues'>\
<input name='name' placeholder='name' required> <input name='query_text' placeholder='query' required> <button>Save query</button></form></div>",
        weld_web::esc(&p.path),
        weld_web::esc(&p.path),
        weld_web::esc(qp.q.as_deref().unwrap_or("")),
        weld_web::esc(&p.path),
        weld_web::esc(&p.path),
        weld_web::esc(&p.path),
        weld_web::esc(&p.path)
    );
    Html(weld_web::page(
        "Issues",
        user.as_ref().map(|u| u.name.as_str()),
        &body,
    ))
    .into_response()
}

async fn issues_global(
    State(s): State<AppState>,
    headers: HeaderMap,
    Query(qp): Query<QueryParam>,
) -> Response {
    let user = current_user(&s, &headers);
    let all = {
        let db = s.db.lock().unwrap();
        db.list_issues(None).unwrap_or_default()
    };
    let filtered = match filter_issues(
        &s,
        all,
        qp.q.as_deref(),
        user.as_ref().map(|u| u.name.as_str()),
    ) {
        Ok(v) => v,
        Err(e) => return err_page(&s, &headers, &format!("query error: {e}")).into_response(),
    };
    let rows: String = filtered
        .iter()
        .map(|i| {
            format!(
                "<tr><td>{} #{}</td><td>{}</td><td>{}</td></tr>",
                i.project_id,
                i.number,
                weld_web::esc(&i.title),
                weld_web::esc(&i.state)
            )
        })
        .collect();
    Html(weld_web::page(
        "Issues",
        user.as_ref().map(|u| u.name.as_str()),
        &format!("<div class='card'><h1>Issues</h1><form method='get' action='/~issues'><input name='q' placeholder='Query'></form><table><tbody>{rows}</tbody></table></div>"),
    ))
    .into_response()
}

async fn issue_create(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path(name): Path<String>,
    Form(f): Form<IssueForm>,
) -> Response {
    let user = match current_user(&s, &headers) {
        Some(u) => u,
        None => return Redirect::to("/login").into_response(),
    };
    let p = match lookup_project(&s, &name) {
        Ok(p) => p,
        Err(e) => return err_page(&s, &headers, &e).into_response(),
    };
    let created = {
        let db = s.db.lock().unwrap();
        db.create_issue(p.id, f.title.trim(), &f.body, &f.labels, user.id)
    };
    match created {
        Ok(i) => {
            let link = format!("/projects/{}/~issues/{}", p.path, i.number);
            let watchers =
                s.db.lock()
                    .unwrap()
                    .watchers("project", p.id)
                    .unwrap_or_default();
            notify_many(
                &s,
                &watchers,
                Some(user.id),
                "issue.created",
                &format!("New issue #{}: {}", i.number, i.title),
                &link,
            );
            fire_webhooks(
                s.clone(),
                p.id,
                "issue.created",
                serde_json::json!({"project": p.path, "number": i.number, "title": i.title}),
            );
            with_flash(Redirect::to(&link).into_response(), "Issue created")
        }
        Err(e) => err_page(&s, &headers, &e).into_response(),
    }
}

async fn issue_detail(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path((name, number)): Path<(String, i64)>,
) -> Response {
    let user = current_user(&s, &headers);
    let (p, i) = match lookup_issue(&s, &name, number) {
        Ok(v) => v,
        Err(e) => return err_page(&s, &headers, &e).into_response(),
    };
    let (comments, work_total, iterations) = {
        let db = s.db.lock().unwrap();
        (
            db.issue_comments(i.id).unwrap_or_default(),
            db.issue_work_total(i.id).unwrap_or(0),
            db.list_iterations(p.id).unwrap_or_default(),
        )
    };
    let comment_items: String = comments
        .iter()
        .map(|c| format!("<li>{}</li>", weld_web::esc(c)))
        .collect();
    let state_opts: String = weld_db::ISSUE_STATES
        .iter()
        .map(|st| {
            format!(
                "<option{}>{}</option>",
                if *st == i.state { " selected" } else { "" },
                st
            )
        })
        .collect();
    let iter_opts: String = iterations
        .iter()
        .map(|it| {
            format!(
                "<option value='{}'{}>{}</option>",
                it.id,
                if i.iteration_id == Some(it.id) {
                    " selected"
                } else {
                    ""
                },
                weld_web::esc(&it.name)
            )
        })
        .collect();
    let watching_issue = user
        .as_ref()
        .map(|u| {
            s.db.lock()
                .unwrap()
                .is_watching("issue", i.id, u.id)
                .unwrap_or(false)
        })
        .unwrap_or(false);
    let reactions_block = reactions_block(
        &s,
        "issue",
        i.id,
        &format!(
            "/projects/{}/~issues/{}/reaction",
            weld_web::esc(&p.path),
            i.number
        ),
        watching_issue,
    );
    let body = format!(
        "<div class='card'><h1>#{} {}</h1><p><b>{}</b> · labels: {} · logged: {} min</p><p>{}</p>\
{reactions_block}<h2>Comments</h2><ul>{comment_items}</ul>\
<form method='post' action='/projects/{}/~issues/{}/comments'><div class='row'><textarea name='body' rows='3' required></textarea></div><button>Comment</button></form>\
<h2>Update</h2><form method='post' action='/projects/{}/~issues/{}/update'>\
<label>State</label><select name='state'>{state_opts}</select> \
<label>Labels</label><input name='labels' value='{}'> \
<label>Assignee (username)</label><input name='assignee' value='{}'> \
<label>Iteration</label><select name='iteration_id'><option value=''>None</option>{iter_opts}</select> \
<button>Save</button></form>\
<h2>Log time</h2><form method='post' action='/projects/{}/~issues/{}/work'>\
<input name='minutes' type='number' min='0' placeholder='minutes' required> <input name='note' placeholder='note'> <button>Log work</button></form></div>",
        i.number,
        weld_web::esc(&i.title),
        weld_web::esc(&i.state),
        weld_web::esc(&i.labels),
        work_total,
        weld_web::esc(&i.body),
        weld_web::esc(&p.path),
        i.number,
        weld_web::esc(&p.path),
        i.number,
        weld_web::esc(&i.labels),
        "",
        weld_web::esc(&p.path),
        i.number,
    );
    Html(weld_web::page(
        "Issue",
        user.as_ref().map(|u| u.name.as_str()),
        &body,
    ))
    .into_response()
}

#[derive(Deserialize)]
struct IssueUpdateForm {
    state: String,
    labels: String,
    assignee: String,
    iteration_id: String,
}

async fn issue_update(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path((name, number)): Path<(String, i64)>,
    Form(f): Form<IssueUpdateForm>,
) -> Response {
    if current_user(&s, &headers).is_none() {
        return Redirect::to("/login").into_response();
    }
    let (p, i) = match lookup_issue(&s, &name, number) {
        Ok(v) => v,
        Err(e) => return err_page(&s, &headers, &e).into_response(),
    };
    let (assignee_id, iteration_id) = {
        let db = s.db.lock().unwrap();
        let aid = if f.assignee.trim().is_empty() {
            None
        } else {
            db.user_by_name(f.assignee.trim())
                .ok()
                .flatten()
                .map(|u| u.id)
        };
        let iid = f.iteration_id.trim().parse::<i64>().ok().filter(|v| *v > 0);
        (aid, iid)
    };
    let _ =
        s.db.lock()
            .unwrap()
            .update_issue(i.id, &f.state, &f.labels, assignee_id, iteration_id);
    Redirect::to(&format!("/projects/{}/~issues/{}", p.path, i.number)).into_response()
}

async fn issue_comment(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path((name, number)): Path<(String, i64)>,
    Form(f): Form<BodyForm>,
) -> Response {
    let user = match current_user(&s, &headers) {
        Some(u) => u,
        None => return Redirect::to("/login").into_response(),
    };
    match lookup_issue(&s, &name, number) {
        Ok((p, i)) => {
            let _ =
                s.db.lock()
                    .unwrap()
                    .add_issue_comment(i.id, user.id, &f.body);
            let mut recipients =
                s.db.lock()
                    .unwrap()
                    .watchers("issue", i.id)
                    .unwrap_or_default();
            recipients.push(i.author_id);
            if let Some(a) = i.assignee_id {
                recipients.push(a);
            }
            notify_many(
                &s,
                &recipients,
                Some(user.id),
                "issue.comment",
                &format!("Comment on issue #{}: {}", i.number, i.title),
                &format!("/projects/{}/~issues/{}", p.path, i.number),
            );
            Redirect::to(&format!("/projects/{}/~issues/{}", p.path, i.number)).into_response()
        }
        Err(e) => err_page(&s, &headers, &e).into_response(),
    }
}

#[derive(Deserialize)]
struct WorkForm {
    minutes: i64,
    note: String,
}

async fn issue_work(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path((name, number)): Path<(String, i64)>,
    Form(f): Form<WorkForm>,
) -> Response {
    let user = match current_user(&s, &headers) {
        Some(u) => u,
        None => return Redirect::to("/login").into_response(),
    };
    match lookup_issue(&s, &name, number) {
        Ok((p, i)) => {
            let _ =
                s.db.lock()
                    .unwrap()
                    .add_issue_work(i.id, user.id, f.minutes.max(0), &f.note);
            Redirect::to(&format!("/projects/{}/~issues/{}", p.path, i.number)).into_response()
        }
        Err(e) => err_page(&s, &headers, &e).into_response(),
    }
}

async fn boards_page(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path(name): Path<String>,
) -> Response {
    let user = current_user(&s, &headers);
    let p = match lookup_project(&s, &name) {
        Ok(p) => p,
        Err(e) => return err_page(&s, &headers, &e).into_response(),
    };
    let issues = {
        let db = s.db.lock().unwrap();
        db.list_issues(Some(p.id)).unwrap_or_default()
    };
    let mut cols = String::new();
    for state in weld_db::ISSUE_STATES {
        let cards: String = issues
            .iter()
            .filter(|i| i.state == state)
            .map(|i| {
                let opts: String = weld_db::ISSUE_STATES
                    .iter()
                    .map(|st| format!("<option{}>{}</option>", if *st == state { " selected" } else { "" }, st))
                    .collect();
                format!(
                    "<div class='board-card'>\
<a href='/projects/{}/~issues/{}'>#{} {}</a><div class='muted'>{}</div>\
<form method='post' action='/projects/{}/~issues/{}/update'><input type='hidden' name='labels' value='{}'><input type='hidden' name='assignee' value=''><input type='hidden' name='iteration_id' value=''>\
<select name='state'>{opts}</select><button>Move</button></form></div>",
                    weld_web::esc(&p.path),
                    i.number,
                    i.number,
                    weld_web::esc(&i.title),
                    weld_web::esc(&i.labels),
                    weld_web::esc(&p.path),
                    i.number,
                    weld_web::esc(&i.labels)
                )
            })
            .collect();
        cols.push_str(&format!(
            "<div class='board-col'><h3>{} <span class='dh-badge'>{}</span></h3>{cards}</div>",
            weld_web::esc(state),
            issues.iter().filter(|i| i.state == state).count()
        ));
    }
    let body = format!(
        "<div class='card'><h1>Boards — {}</h1><div class='board-wrap'>{cols}</div></div>",
        weld_web::esc(&p.path)
    );
    Html(weld_web::page(
        "Boards",
        user.as_ref().map(|u| u.name.as_str()),
        &body,
    ))
    .into_response()
}

async fn iterations_page(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path(name): Path<String>,
) -> Response {
    let user = current_user(&s, &headers);
    let p = match lookup_project(&s, &name) {
        Ok(p) => p,
        Err(e) => return err_page(&s, &headers, &e).into_response(),
    };
    let (iters, issues) = {
        let db = s.db.lock().unwrap();
        (
            db.list_iterations(p.id).unwrap_or_default(),
            db.list_issues(Some(p.id)).unwrap_or_default(),
        )
    };
    let mut rows = String::new();
    for it in &iters {
        let count = issues
            .iter()
            .filter(|i| i.iteration_id == Some(it.id))
            .count();
        rows.push_str(&format!(
            "<li>{} ({} issues)</li>",
            weld_web::esc(&it.name),
            count
        ));
    }
    let body = format!(
        "<div class='card'><h1>Iterations — {}</h1><ul>{rows}</ul>\
<form method='post' action='/projects/{}/~iterations'><input name='name' required placeholder='Iteration name'><button>Create iteration</button></form></div>",
        weld_web::esc(&p.path),
        weld_web::esc(&p.path)
    );
    Html(weld_web::page(
        "Iterations",
        user.as_ref().map(|u| u.name.as_str()),
        &body,
    ))
    .into_response()
}

#[derive(Deserialize)]
struct NameForm {
    name: String,
}

async fn iteration_create(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path(name): Path<String>,
    Form(f): Form<NameForm>,
) -> Response {
    if current_user(&s, &headers).is_none() {
        return Redirect::to("/login").into_response();
    }
    match lookup_project(&s, &name) {
        Ok(p) => {
            let _ = s.db.lock().unwrap().create_iteration(p.id, f.name.trim());
            Redirect::to(&format!("/projects/{}/~iterations", p.path)).into_response()
        }
        Err(e) => err_page(&s, &headers, &e).into_response(),
    }
}

#[derive(Deserialize)]
struct SavedQueryForm {
    kind: String,
    name: String,
    query_text: String,
}

async fn saved_query_create(
    State(s): State<AppState>,
    headers: HeaderMap,
    Form(f): Form<SavedQueryForm>,
) -> Response {
    let user = match current_user(&s, &headers) {
        Some(u) => u,
        None => return Redirect::to("/login").into_response(),
    };
    let _ =
        s.db.lock()
            .unwrap()
            .save_query(user.id, &f.kind, &f.name, &f.query_text);
    Redirect::to("/~issues").into_response()
}

async fn service_desk_page(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path(name): Path<String>,
) -> Response {
    let user = current_user(&s, &headers);
    let p = match lookup_project(&s, &name) {
        Ok(p) => p,
        Err(e) => return err_page(&s, &headers, &e).into_response(),
    };
    let body = format!(
        "<div class='card'><h1>Service desk — {}</h1>\
<p class='muted'>Inbound mail creates issues here (simulated: this form is the mail-ingestion endpoint used in tests).</p>\
<form method='post' action='/projects/{}/~service-desk'>\
<div class='row'><label>From email</label><input name='from_email' type='email' required></div>\
<div class='row'><label>Subject</label><input name='title' required></div>\
<div class='row'><label>Body</label><textarea name='body' rows='4' required></textarea></div>\
<button>Create issue from mail</button></form></div>",
        weld_web::esc(&p.path),
        weld_web::esc(&p.path)
    );
    Html(weld_web::page(
        "Service desk",
        user.as_ref().map(|u| u.name.as_str()),
        &body,
    ))
    .into_response()
}

#[derive(Deserialize)]
struct ServiceDeskForm {
    from_email: String,
    title: String,
    body: String,
}

async fn service_desk_create(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path(name): Path<String>,
    Form(f): Form<ServiceDeskForm>,
) -> Response {
    let p = match lookup_project(&s, &name) {
        Ok(p) => p,
        Err(e) => return err_page(&s, &headers, &e).into_response(),
    };
    let author = {
        let db = s.db.lock().unwrap();
        db.system_user("service-desk")
    };
    let author = match author {
        Ok(u) => u,
        Err(e) => return err_page(&s, &headers, &e).into_response(),
    };
    let body = format!("From: {}\n\n{}", f.from_email, f.body);
    let created = {
        let db = s.db.lock().unwrap();
        db.create_issue(p.id, f.title.trim(), &body, "service-desk", author.id)
    };
    match created {
        Ok(i) => {
            Redirect::to(&format!("/projects/{}/~issues/{}", p.path, i.number)).into_response()
        }
        Err(e) => err_page(&s, &headers, &e).into_response(),
    }
}

fn build_log_path(data_dir: &std::path::Path, project_id: i64, build_id: i64) -> PathBuf {
    data_dir
        .join("site")
        .join("projects")
        .join(project_id.to_string())
        .join("builds")
        .join(format!("{build_id}.log"))
}

fn write_build_log(data_dir: &std::path::Path, project_id: i64, build_id: i64, log: &str) {
    let path = build_log_path(data_dir, project_id, build_id);
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(path, log);
}

fn read_build_log(data_dir: &std::path::Path, project_id: i64, build_id: i64) -> String {
    std::fs::read_to_string(build_log_path(data_dir, project_id, build_id)).unwrap_or_default()
}

fn parse_build_params(s: &str) -> std::collections::BTreeMap<String, String> {
    s.split(';')
        .filter_map(|part| part.split_once('='))
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

fn format_build_params(m: &std::collections::BTreeMap<String, String>) -> String {
    m.iter()
        .map(|(k, v)| format!("{k}={v}"))
        .collect::<Vec<_>>()
        .join(";")
}

/// Templates from spec imports (other projects) plus local templates (local wins).
fn resolve_templates(
    state: &AppState,
    spec: &weld_ci::BuildSpec,
) -> std::collections::HashMap<String, Vec<weld_ci::Step>> {
    let mut map: std::collections::HashMap<String, Vec<weld_ci::Step>> =
        std::collections::HashMap::new();
    for import in &spec.imports {
        let pid = {
            let db = state.db.lock().unwrap();
            db.list_projects()
                .unwrap_or_default()
                .iter()
                .find(|pr| pr.path == import.project_path)
                .map(|pr| pr.id)
        };
        let Some(pid) = pid else { continue };
        let bare = weld_git::bare_path(&state.data_dir, pid);
        let rev = import
            .revision
            .clone()
            .unwrap_or_else(|| weld_git::default_branch(&bare));
        let text = weld_git::show_file(&bare, &rev, ".onedev-buildspec.yml").unwrap_or_default();
        if let Ok(imported) = weld_ci::parse_buildspec(&text) {
            for (k, v) in weld_ci::template_map(&imported) {
                map.entry(k).or_insert(v);
            }
        }
    }
    for (k, v) in weld_ci::template_map(spec) {
        map.insert(k, v);
    }
    map
}

/// Enqueue one build per matrix combination for a job. Returns builds created.
fn enqueue_job_matrix(
    state: &AppState,
    project_id: i64,
    job: &weld_ci::Job,
    branch: &str,
    commit_oid: &str,
    executor: &str,
) -> usize {
    let mut created = 0;
    for combo in weld_ci::expand_matrix(job) {
        let params = format_build_params(&combo);
        let built = {
            let db = state.db.lock().unwrap();
            db.create_build(project_id, &job.name, branch, commit_oid, executor, &params)
        };
        if let Ok(b) = built {
            if executor != "agent" {
                spawn_server_build(state.clone(), b);
            }
            created += 1;
        }
    }
    created
}

#[derive(Clone, Copy, PartialEq)]
enum TriggerKind {
    Push,
    PullOpened,
    PullUpdated,
    PullMerged,
    PullDiscarded,
}

/// Enqueue builds for jobs whose triggers match this event. Returns count.
fn enqueue_triggered(
    state: &AppState,
    project: &weld_db::Project,
    branch: &str,
    commit_oid: &str,
    kind: TriggerKind,
) -> usize {
    let bare = weld_git::bare_path(&state.data_dir, project.id);
    let spec_text = weld_git::show_file(&bare, "HEAD", ".onedev-buildspec.yml").unwrap_or_default();
    let spec = match weld_ci::parse_buildspec(&spec_text) {
        Ok(s) => s,
        Err(_) => return 0,
    };
    let mut count = 0;
    for job in &spec.jobs {
        let matched = match kind {
            TriggerKind::Push => weld_ci::triggered_on(job, branch),
            TriggerKind::PullOpened => weld_ci::triggered_on_pull_request(job, "opened"),
            TriggerKind::PullUpdated => weld_ci::triggered_on_pull_request(job, "updated"),
            TriggerKind::PullMerged => weld_ci::triggered_on_pull_request(job, "merged"),
            TriggerKind::PullDiscarded => weld_ci::triggered_on_pull_request(job, "discarded"),
        };
        if matched {
            count += enqueue_job_matrix(state, project.id, job, branch, commit_oid, "server-shell");
        }
    }
    count
}

fn spawn_server_build(state: AppState, build: weld_db::Build) {
    tokio::spawn(async move {
        let bare = weld_git::bare_path(&state.data_dir, build.project_id);
        let spec_text =
            weld_git::show_file(&bare, "HEAD", ".onedev-buildspec.yml").unwrap_or_default();
        let mut secret_values: Vec<String> = Vec::new();
        let mut arts_path: Option<PathBuf> = None;
        let (ok, log) = match weld_ci::parse_buildspec(&spec_text) {
            Ok(spec) => match weld_ci::job_named(&spec, &build.job_name) {
                Some(job) => {
                    let _ = state
                        .db
                        .lock()
                        .unwrap()
                        .set_build_status(build.id, "running");
                    let job = job.clone();
                    let templates = resolve_templates(&state, &spec);
                    let mut params = parse_build_params(&build.parameters);
                    for (k, v) in &spec.properties {
                        params
                            .entry(format!("property:{k}"))
                            .or_insert_with(|| v.clone());
                    }
                    {
                        let db = state.db.lock().unwrap();
                        for (sname, enc) in db.all_secrets(build.project_id).unwrap_or_default() {
                            if let Some(v) = decrypt_secret(&enc) {
                                if !v.is_empty() {
                                    secret_values.push(v.clone());
                                }
                                params.insert(format!("secret:{sname}"), v);
                            }
                        }
                    }
                    params
                        .entry("build_number".to_string())
                        .or_insert_with(|| build.number.to_string());
                    params
                        .entry("build_version".to_string())
                        .or_insert_with(|| build.number.to_string());
                    params
                        .entry("commit_hash".to_string())
                        .or_insert_with(|| build.commit_oid.clone());
                    params
                        .entry("branch".to_string())
                        .or_insert_with(|| build.branch.clone());
                    params
                        .entry("job_name".to_string())
                        .or_insert_with(|| build.job_name.clone());
                    let bare2 = bare.clone();
                    let branch = build.branch.clone();
                    let arts = state
                        .data_dir
                        .join("site")
                        .join("projects")
                        .join(build.project_id.to_string())
                        .join("builds")
                        .join(format!("{}-artifacts", build.id));
                    let exec = weld_ci::Executor::parse(&build.executor);
                    let number = build.number;
                    arts_path = Some(arts.clone());
                    let cache_dir = state
                        .data_dir
                        .join("site")
                        .join("projects")
                        .join(build.project_id.to_string())
                        .join("cache");
                    let proj_path = {
                        let db = state.db.lock().unwrap();
                        db.list_projects()
                            .unwrap_or_default()
                            .iter()
                            .find(|pr| pr.id == build.project_id)
                            .map(|pr| pr.path.clone())
                            .unwrap_or_default()
                    };
                    let clone_host = std::env::var("WELD_CLONE_HOST")
                        .unwrap_or_else(|_| "127.0.0.1".to_string());
                    let clone_url = format!(
                        "http://{clone_host}:{}/projects/{}.git",
                        state.port, proj_path
                    );
                    let result = tokio::task::spawn_blocking(move || {
                        weld_ci::run_job_on_bare(
                            &bare2, &branch, &job, &arts, exec, number, &params, &templates,
                            &cache_dir, &clone_url,
                        )
                    })
                    .await
                    .unwrap_or((false, "executor panicked".to_string()));
                    result
                }
                None => (
                    false,
                    format!(
                        "job '{}' not found in .onedev-buildspec.yml (spec jobs: {})",
                        build.job_name,
                        spec.jobs
                            .iter()
                            .map(|j| j.name.as_str())
                            .collect::<Vec<_>>()
                            .join(", ")
                    ),
                ),
            },
            Err(e) => (false, e),
        };
        // Mask secrets in the persisted log.
        let mut masked_log = log.clone();
        for secret in &secret_values {
            if !secret.is_empty() {
                masked_log = masked_log.replace(secret, "***");
            }
        }
        // Register any published reports found in the artifacts dir.
        if let Some(arts) = &arts_path {
            for (kind, filename, summary) in weld_ci::scan_reports(&arts.join("reports")) {
                let _ = state
                    .db
                    .lock()
                    .unwrap()
                    .add_build_report(build.id, &kind, &filename, &summary, &filename);
            }
        }
        write_build_log(&state.data_dir, build.project_id, build.id, &masked_log);
        if !ok {
            let (watchers, proj_path) = {
                let db = state.db.lock().unwrap();
                let projs = db.list_projects().unwrap_or_default();
                let path = projs
                    .iter()
                    .find(|pr| pr.id == build.project_id)
                    .map(|pr| pr.path.clone())
                    .unwrap_or_default();
                (
                    db.watchers("project", build.project_id).unwrap_or_default(),
                    path,
                )
            };
            notify_many(
                &state,
                &watchers,
                None,
                "build.failed",
                &format!("Build #{} ({}) failed", build.number, build.job_name),
                &format!("/projects/{}/~builds/{}", proj_path, build.id),
            );
        }
        let db = state.db.lock().unwrap();
        let current = db.build_by_id(build.id).ok().flatten();
        if current.map(|b| b.status).as_deref() != Some("cancelled") {
            let _ = db.set_build_status(build.id, if ok { "success" } else { "failed" });
        }
    });
}

#[derive(Deserialize)]
struct BuildRunForm {
    job_name: String,
    branch: String,
    executor: String,
}

async fn builds_list(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path(name): Path<String>,
) -> Response {
    let user = current_user(&s, &headers);
    let p = match lookup_project(&s, &name) {
        Ok(p) => p,
        Err(e) => return err_page(&s, &headers, &e).into_response(),
    };
    let builds = {
        let db = s.db.lock().unwrap();
        db.list_builds(Some(p.id), None).unwrap_or_default()
    };
    let bare = weld_git::bare_path(&s.data_dir, p.id);
    let spec_text = weld_git::show_file(&bare, "HEAD", ".onedev-buildspec.yml").unwrap_or_default();
    let job_names: Vec<String> = weld_ci::parse_buildspec(&spec_text)
        .map(|sp| sp.jobs.iter().map(|j| j.name.clone()).collect())
        .unwrap_or_default();
    let job_opts: String = job_names
        .iter()
        .map(|j| format!("<option value='{}'>", weld_web::esc(j)))
        .collect();
    let rows: String = builds
        .iter()
        .map(|b| format!(
            "<tr><td><a href='/projects/{}/~builds/{}'>#{}</a></td><td>{}</td><td>{}</td><td>{}</td><td><img src='/projects/{}/~builds/{}/badge.svg'></td></tr>",
            weld_web::esc(&p.path),
            b.id,
            b.number,
            weld_web::esc(&b.job_name),
            weld_web::esc(&b.branch),
            status_dot_html(&b.status),
            weld_web::esc(&p.path),
            weld_web::esc(&b.job_name)
        ))
        .collect();
    let ci_hint = if spec_text.is_empty() {
        format!("<p>Enable CI/CD by adding <a href='/projects/{}/~ci'>.onedev-buildspec.yml</a> (GUI editor)</p>", weld_web::esc(&p.path))
    } else {
        String::new()
    };
    let body = format!(
        "<div class='card'><h1>Builds — {}</h1>{ci_hint}\
<form method='post' action='/projects/{}/~builds'>\
<input name='job_name' list='jobs' placeholder='job name' required><datalist id='jobs'>{job_opts}</datalist> \
<input name='branch' value='main' placeholder='branch'> \
<select name='executor'><option>server-shell</option><option>server-docker</option><option>agent</option><option>kubernetes</option></select> \
<button>Run job</button></form>\
<table><thead><tr><th>#</th><th>Job</th><th>Branch</th><th>Status</th><th>Badge</th></tr></thead><tbody>{rows}</tbody></table></div>",
        weld_web::esc(&p.path),
        weld_web::esc(&p.path)
    );
    Html(weld_web::page(
        "Builds",
        user.as_ref().map(|u| u.name.as_str()),
        &body,
    ))
    .into_response()
}

async fn build_run(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path(name): Path<String>,
    Form(f): Form<BuildRunForm>,
) -> Response {
    if current_user(&s, &headers).is_none() {
        return Redirect::to("/login").into_response();
    }
    let p = match lookup_project(&s, &name) {
        Ok(p) => p,
        Err(e) => return err_page(&s, &headers, &e).into_response(),
    };
    let bare = weld_git::bare_path(&s.data_dir, p.id);
    let oid = weld_git::head_oid(&bare);
    let branch = if f.branch.trim().is_empty() {
        "main".to_string()
    } else {
        f.branch.trim().to_string()
    };
    let executor = if f.executor.trim().is_empty() {
        "server-shell".to_string()
    } else {
        f.executor.trim().to_string()
    };
    // Expand matrix (if the job defines one) into one build per combination.
    let spec_text = weld_git::show_file(&bare, "HEAD", ".onedev-buildspec.yml").unwrap_or_default();
    let combos: Vec<std::collections::BTreeMap<String, String>> =
        weld_ci::parse_buildspec(&spec_text)
            .ok()
            .and_then(|spec| {
                weld_ci::job_named(&spec, f.job_name.trim()).map(weld_ci::expand_matrix)
            })
            .unwrap_or_else(|| vec![std::collections::BTreeMap::new()]);
    let mut first_id: Option<i64> = None;
    for combo in &combos {
        let params = format_build_params(combo);
        let created = {
            let db = s.db.lock().unwrap();
            db.create_build(p.id, f.job_name.trim(), &branch, &oid, &executor, &params)
        };
        match created {
            Ok(b) => {
                if first_id.is_none() {
                    first_id = Some(b.id);
                }
                if executor != "agent" {
                    spawn_server_build(s.clone(), b);
                }
            }
            Err(e) => return err_page(&s, &headers, &e).into_response(),
        }
    }
    match first_id {
        Some(id) => Redirect::to(&format!("/projects/{}/~builds/{id}", p.path)).into_response(),
        None => err_page(&s, &headers, "no builds created").into_response(),
    }
}

async fn builds_global(State(s): State<AppState>, headers: HeaderMap) -> Html<String> {
    let user = current_user(&s, &headers);
    let builds = {
        let db = s.db.lock().unwrap();
        db.list_builds(None, None).unwrap_or_default()
    };
    let rows: String = builds
        .iter()
        .map(|b| {
            format!(
                "<tr><td>{} #{}</td><td>{}</td><td>{}</td></tr>",
                b.project_id,
                b.number,
                weld_web::esc(&b.job_name),
                weld_web::esc(&b.status)
            )
        })
        .collect();
    Html(weld_web::page(
        "Builds",
        user.as_ref().map(|u| u.name.as_str()),
        &format!("<div class='card'><h1>Builds</h1><table><tbody>{rows}</tbody></table></div>"),
    ))
}

async fn build_detail(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path((name, id)): Path<(String, i64)>,
) -> Response {
    let user = current_user(&s, &headers);
    let p = match lookup_project(&s, &name) {
        Ok(p) => p,
        Err(e) => return err_page(&s, &headers, &e).into_response(),
    };
    let b = {
        let db = s.db.lock().unwrap();
        db.build_by_id(id).ok().flatten()
    };
    let b = match b {
        Some(b) => b,
        None => return err_page(&s, &headers, "Build not found.").into_response(),
    };
    let log = read_build_log(&s.data_dir, p.id, b.id);
    let reports = {
        let db = s.db.lock().unwrap();
        db.list_build_reports(b.id).unwrap_or_default()
    };
    let reports_html = if reports.is_empty() {
        String::new()
    } else {
        let rows: String = reports
            .iter()
            .map(|r| {
                format!(
                    "<li>{} — {} <a href='/projects/{}/~builds/{}/reports/{}'>download</a></li>\n",
                    weld_web::esc(&r.kind),
                    weld_web::esc(&r.summary),
                    weld_web::esc(&p.path),
                    b.id,
                    weld_web::esc(&r.filename)
                )
            })
            .collect();
        format!("<h2>Reports</h2><ul>{rows}</ul>")
    };
    let body = format!(
        "<div class='card'><h1>Build #{} — {}</h1><p>{} · {} · {} · {}</p>\
<form method='post' action='/projects/{}/~builds/{}/cancel'><button class='ghost'>Cancel</button></form>\
<div class='dh-tabs' role='tablist'><button type='button' data-tab='log' aria-selected='true'>Log</button><button type='button' data-tab='reports' aria-selected='false'>Reports</button></div><div id='tab-log'><pre id='log'>{}</pre></div><div id='tab-reports' hidden>{reports_html}</div>\
<script>setInterval(async()=>{{let r=await fetch('/projects/{}/~builds/{}/log');var el=document.getElementById('log');if(el)el.textContent=await r.text();}},2000);document.querySelectorAll('.dh-tabs button').forEach(function(b){{b.addEventListener('click',function(){{document.querySelectorAll('.dh-tabs button').forEach(function(x){{x.setAttribute('aria-selected',x===b?'true':'false');}});document.getElementById('tab-log').hidden=b.dataset.tab!=='log';document.getElementById('tab-reports').hidden=b.dataset.tab!=='reports';}});}});</script></div>",
        b.number,
        weld_web::esc(&b.job_name),
        weld_web::esc(&b.status),
        weld_web::esc(&b.branch),
        weld_web::esc(&b.executor),
        weld_web::esc(&b.commit_oid),
        weld_web::esc(&p.path),
        b.id,
        weld_web::esc(&log),
        weld_web::esc(&p.path),
        b.id
    );
    Html(weld_web::page(
        "Build",
        user.as_ref().map(|u| u.name.as_str()),
        &body,
    ))
    .into_response()
}

async fn build_log(State(s): State<AppState>, Path((name, id)): Path<(String, i64)>) -> Response {
    let p = match lookup_project(&s, &name) {
        Ok(p) => p,
        Err(_) => return (StatusCode::NOT_FOUND, "project not found").into_response(),
    };
    (
        [(header::CONTENT_TYPE, "text/plain; charset=utf-8")],
        read_build_log(&s.data_dir, p.id, id),
    )
        .into_response()
}

async fn build_cancel(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path((name, id)): Path<(String, i64)>,
) -> Response {
    let _ = current_user(&s, &headers);
    let _ = s.db.lock().unwrap().set_build_status(id, "cancelled");
    Redirect::to(&format!("/projects/{}/~builds/{id}", name)).into_response()
}

async fn build_badge(
    State(s): State<AppState>,
    Path((name, job)): Path<(String, String)>,
) -> Response {
    let (status, color) = match lookup_project(&s, &name) {
        Ok(p) => {
            let builds = {
                let db = s.db.lock().unwrap();
                db.list_builds(Some(p.id), Some(&job)).unwrap_or_default()
            };
            let st = builds
                .first()
                .map(|b| b.status.clone())
                .unwrap_or_else(|| "none".into());
            let c = match st.as_str() {
                "success" => "#1BC5BD",
                "failed" | "cancelled" => "#F64E60",
                "running" | "queued" => "#FFA800",
                _ => "#7E8299",
            };
            (st, c)
        }
        Err(_) => ("none".to_string(), "#7E8299"),
    };
    let label = format!("{}: {}", weld_web::esc(&job), weld_web::esc(&status));
    let width = 40 + label.len() * 7;
    let svg = format!(
        "<svg xmlns='http://www.w3.org/2000/svg' width='{width}' height='20'><rect width='{width}' height='20' rx='3' fill='{color}'/><text x='6' y='14' font-family='sans-serif' font-size='11' fill='#fff'>{label}</text></svg>"
    );
    ([(header::CONTENT_TYPE, "image/svg+xml")], svg).into_response()
}

#[derive(Deserialize)]
struct CiForm {
    job_name: String,
    commands: String,
}

async fn ci_editor(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path(name): Path<String>,
) -> Response {
    let user = current_user(&s, &headers);
    let p = match lookup_project(&s, &name) {
        Ok(p) => p,
        Err(e) => return err_page(&s, &headers, &e).into_response(),
    };
    let bare = weld_git::bare_path(&s.data_dir, p.id);
    let current = weld_git::show_file(&bare, "HEAD", ".onedev-buildspec.yml").unwrap_or_default();
    let entries = weld_git::ls_tree(&bare, "HEAD", "").unwrap_or_default();
    let file_names: Vec<String> = entries.iter().map(|e| e.name.clone()).collect();
    let suggestion = weld_ci::suggest_job(&file_names);
    let (sug_name, sug_cmds) = suggestion.unwrap_or(("build", "echo hello\n"));
    let body = format!(
        "<div class='card'><h1>CI/CD editor — {}</h1>\
<p>Suggested job: <b>{}</b></p>\
<form method='post' action='/projects/{}/~ci/save'>\
<div class='row'><label>Job name</label><input name='job_name' value='{}' required></div>\
<div class='row'><label>Commands (shell)</label><textarea name='commands' rows='8'>{}</textarea></div>\
<button>Save .onedev-buildspec.yml</button></form>\
<h2>Current .onedev-buildspec.yml</h2><pre>{}</pre></div>",
        weld_web::esc(&p.path),
        weld_web::esc(sug_name),
        weld_web::esc(&p.path),
        weld_web::esc(sug_name),
        weld_web::esc(sug_cmds),
        weld_web::esc(&current)
    );
    Html(weld_web::page(
        "CI editor",
        user.as_ref().map(|u| u.name.as_str()),
        &body,
    ))
    .into_response()
}

async fn ci_save(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path(name): Path<String>,
    Form(f): Form<CiForm>,
) -> Response {
    let user = match current_user(&s, &headers) {
        Some(u) => u,
        None => return Redirect::to("/login").into_response(),
    };
    let p = match lookup_project(&s, &name) {
        Ok(p) => p,
        Err(e) => return err_page(&s, &headers, &e).into_response(),
    };
    let yaml = weld_ci::render_simple_spec(f.job_name.trim(), &f.commands);
    let bare = weld_git::bare_path(&s.data_dir, p.id);
    match weld_git::commit_file(
        &bare,
        ".onedev-buildspec.yml",
        &yaml,
        "add buildspec via CI editor",
        &user.name,
        &user.email,
    ) {
        Ok(()) => Redirect::to(&format!("/projects/{}/~builds", p.path)).into_response(),
        Err(e) => err_page(&s, &headers, &e).into_response(),
    }
}

// ---- Agent protocol ----

#[derive(Deserialize)]
struct AgentRegisterForm {
    name: String,
    attributes: String,
}

async fn agent_register(
    State(s): State<AppState>,
    axum::Json(f): axum::Json<AgentRegisterForm>,
) -> Response {
    let token = weld_auth::new_token();
    let created = {
        let db = s.db.lock().unwrap();
        db.create_agent(&f.name, &token, &f.attributes)
    };
    match created {
        Ok(a) => axum::Json(serde_json::json!({"agent_id": a.id, "token": token})).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e).into_response(),
    }
}

fn agent_by_token_value(s: &AppState, token: &str) -> Option<weld_db::Agent> {
    let db = s.db.lock().ok()?;
    let agent = db.agent_by_token(token).ok()??;
    let _ = db.touch_agent(agent.id);
    Some(agent)
}

#[derive(Deserialize)]
struct TokenForm {
    token: String,
}

async fn agent_heartbeat(
    State(s): State<AppState>,
    axum::Json(f): axum::Json<TokenForm>,
) -> Response {
    match agent_by_token_value(&s, &f.token) {
        Some(_) => axum::Json(serde_json::json!({"ok": true})).into_response(),
        None => (StatusCode::UNAUTHORIZED, "bad agent token").into_response(),
    }
}

async fn agent_claim(State(s): State<AppState>, axum::Json(f): axum::Json<TokenForm>) -> Response {
    let Some(_agent) = agent_by_token_value(&s, &f.token) else {
        return (StatusCode::UNAUTHORIZED, "bad agent token").into_response();
    };
    let next = {
        let db = s.db.lock().unwrap();
        db.next_queued_agent_build().ok().flatten()
    };
    let Some(b) = next else {
        return axum::Json(serde_json::json!({"job": null})).into_response();
    };
    let _ = s.db.lock().unwrap().set_build_status(b.id, "running");
    let bare = weld_git::bare_path(&s.data_dir, b.project_id);
    let spec = weld_git::show_file(&bare, "HEAD", ".onedev-buildspec.yml").unwrap_or_default();
    axum::Json(serde_json::json!({
        "job": {
            "build_id": b.id,
            "number": b.number,
            "project_id": b.project_id,
            "job_name": b.job_name,
            "branch": b.branch,
            "spec": spec,
            "archive_url": format!("/agent/builds/{}/archive", b.id)
        }
    }))
    .into_response()
}

#[derive(Deserialize)]
struct AgentTokenQuery {
    token: String,
}

async fn agent_archive(
    State(s): State<AppState>,
    Path(id): Path<i64>,
    Query(q): Query<AgentTokenQuery>,
) -> Response {
    let Some(_agent) = agent_by_token_value(&s, &q.token) else {
        return (StatusCode::UNAUTHORIZED, "bad agent token").into_response();
    };
    let b = {
        let db = s.db.lock().unwrap();
        db.build_by_id(id).ok().flatten()
    };
    let Some(b) = b else {
        return (StatusCode::NOT_FOUND, "build not found").into_response();
    };
    let bare = weld_git::bare_path(&s.data_dir, b.project_id);
    let out = std::process::Command::new("git")
        .arg("-C")
        .arg(&bare)
        .args(["archive", "--format=tar.gz", &b.branch])
        .output();
    match out {
        Ok(o) if o.status.success() => (
            [(header::CONTENT_TYPE, "application/gzip")],
            axum::body::Bytes::from(o.stdout),
        )
            .into_response(),
        Ok(o) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            String::from_utf8_lossy(&o.stderr).into_owned(),
        )
            .into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

#[derive(Deserialize)]
struct AgentLogForm {
    token: String,
    log: String,
    status: String,
}

async fn agent_submit_log(
    State(s): State<AppState>,
    Path(id): Path<i64>,
    axum::Json(f): axum::Json<AgentLogForm>,
) -> Response {
    let Some(_agent) = agent_by_token_value(&s, &f.token) else {
        return (StatusCode::UNAUTHORIZED, "bad agent token").into_response();
    };
    let b = {
        let db = s.db.lock().unwrap();
        db.build_by_id(id).ok().flatten()
    };
    let Some(b) = b else {
        return (StatusCode::NOT_FOUND, "build not found").into_response();
    };
    write_build_log(&s.data_dir, b.project_id, b.id, &f.log);
    let status = if f.status == "success" {
        "success"
    } else {
        "failed"
    };
    let _ = s.db.lock().unwrap().set_build_status(b.id, status);
    axum::Json(serde_json::json!({"ok": true})).into_response()
}

#[derive(Deserialize)]
struct SearchParam {
    project: Option<String>,
    q: Option<String>,
}

fn project_options(s: &AppState, selected: Option<&str>) -> String {
    let projects = {
        let db = s.db.lock().unwrap();
        db.list_projects().unwrap_or_default()
    };
    projects
        .iter()
        .map(|p| {
            format!(
                "<option value='{}'{}>{}</option>",
                weld_web::esc(&p.path),
                if selected == Some(p.path.as_str()) {
                    " selected"
                } else {
                    ""
                },
                weld_web::esc(&p.path)
            )
        })
        .collect()
}

async fn code_search_text(
    State(s): State<AppState>,
    headers: HeaderMap,
    Query(qp): Query<SearchParam>,
) -> Response {
    let user = current_user(&s, &headers);
    let mut results = String::new();
    if let (Some(proj), Some(q)) = (&qp.project, &qp.q) {
        if let Ok(p) = lookup_project(&s, proj) {
            let bare = weld_git::bare_path(&s.data_dir, p.id);
            match weld_search::search_text(&bare, "HEAD", q, false, false, false) {
                Ok(hits) => {
                    for h in &hits {
                        results.push_str(&format!(
                            "<li><a href='/projects/{}/~files/{}'>{}:{}</a> <code>{}</code></li>",
                            weld_web::esc(&p.path),
                            weld_web::esc(&h.path),
                            weld_web::esc(&h.path),
                            h.line,
                            weld_web::esc(&h.text)
                        ));
                    }
                    if hits.is_empty() {
                        results = "<li class='muted'>No matches.</li>".into();
                    }
                }
                Err(e) => results = format!("<li>{}</li>", weld_web::esc(&e)),
            }
        }
    }
    let body = format!(
        "<div class='card'><h1>Code Search — Text</h1>\
<form method='get' action='/~code-search/text'><select name='project'>{}</select> \
<input name='q' value='{}' placeholder='regex or text'> <button>Search</button></form><ul>{results}</ul>\
<p><a href='/~code-search/files'>Files</a> · <a href='/~code-search/symbols'>Symbols</a></p></div>",
        project_options(&s, qp.project.as_deref()),
        weld_web::esc(qp.q.as_deref().unwrap_or(""))
    );
    Html(weld_web::page(
        "Code search",
        user.as_ref().map(|u| u.name.as_str()),
        &body,
    ))
    .into_response()
}

async fn code_search_files(
    State(s): State<AppState>,
    headers: HeaderMap,
    Query(qp): Query<SearchParam>,
) -> Response {
    let user = current_user(&s, &headers);
    let mut results = String::new();
    if let (Some(proj), Some(q)) = (&qp.project, &qp.q) {
        if let Ok(p) = lookup_project(&s, proj) {
            let bare = weld_git::bare_path(&s.data_dir, p.id);
            if let Ok(files) = weld_search::search_files(&bare, "HEAD", q) {
                for f in &files {
                    results.push_str(&format!(
                        "<li><a href='/projects/{}/~files/{}'>{}</a></li>",
                        weld_web::esc(&p.path),
                        weld_web::esc(f),
                        weld_web::esc(f)
                    ));
                }
                if files.is_empty() {
                    results = "<li class='muted'>No matches.</li>".into();
                }
            }
        }
    }
    let body = format!(
        "<div class='card'><h1>Code Search — Files</h1>\
<form method='get' action='/~code-search/files'><select name='project'>{}</select> \
<input name='q' value='{}' placeholder='file name'> <button>Search</button></form><ul>{results}</ul></div>",
        project_options(&s, qp.project.as_deref()),
        weld_web::esc(qp.q.as_deref().unwrap_or(""))
    );
    Html(weld_web::page(
        "Code search",
        user.as_ref().map(|u| u.name.as_str()),
        &body,
    ))
    .into_response()
}

async fn code_search_symbols(
    State(s): State<AppState>,
    headers: HeaderMap,
    Query(qp): Query<SearchParam>,
) -> Response {
    let user = current_user(&s, &headers);
    let mut results = String::new();
    if let (Some(proj), Some(q)) = (&qp.project, &qp.q) {
        if let Ok(p) = lookup_project(&s, proj) {
            let bare = weld_git::bare_path(&s.data_dir, p.id);
            match weld_search::search_symbols(&bare, "HEAD", q) {
                Ok(hits) => {
                    for h in &hits {
                        results.push_str(&format!(
                            "<li><a href='/projects/{}/~files/{}'>{}:{}</a> <code>{}</code></li>",
                            weld_web::esc(&p.path),
                            weld_web::esc(&h.path),
                            weld_web::esc(&h.path),
                            h.line,
                            weld_web::esc(&h.text)
                        ));
                    }
                    if hits.is_empty() {
                        results = "<li class='muted'>No matches.</li>".into();
                    }
                }
                Err(e) => results = format!("<li>{}</li>", weld_web::esc(&e)),
            }
        }
    }
    let body = format!(
        "<div class='card'><h1>Code Search — Symbols</h1>\
<form method='get' action='/~code-search/symbols'><select name='project'>{}</select> \
<input name='q' value='{}' placeholder='symbol name'> <button>Search</button></form><ul>{results}</ul></div>",
        project_options(&s, qp.project.as_deref()),
        weld_web::esc(qp.q.as_deref().unwrap_or(""))
    );
    Html(weld_web::page(
        "Code search",
        user.as_ref().map(|u| u.name.as_str()),
        &body,
    ))
    .into_response()
}

async fn project_stats(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path(name): Path<String>,
) -> Response {
    let user = current_user(&s, &headers);
    let p = match lookup_project(&s, &name) {
        Ok(p) => p,
        Err(e) => return err_page(&s, &headers, &e).into_response(),
    };
    let bare = weld_git::bare_path(&s.data_dir, p.id);
    let commits = weld_git::rev_count(&bare, "HEAD").unwrap_or(0);
    let files = weld_git::list_files(&bare, "HEAD").unwrap_or_default();
    let branches = weld_git::branches(&bare).unwrap_or_default();
    let tags = weld_git::tags(&bare).unwrap_or_default();
    let sloc = weld_search::sloc_by_extension(&bare, "HEAD").unwrap_or_default();
    let total: usize = sloc.values().sum();
    let palette = [
        "#4aa8d8", "#222222", "#c0302c", "#243b9b", "#8fd15c", "#e08b2c", "#3e72a8", "#555555",
    ];
    let mut bar = String::new();
    let mut legend = String::new();
    for (i, (ext, lines)) in sloc.iter().enumerate() {
        let pct = if total > 0 {
            (*lines as f64) * 100.0 / total as f64
        } else {
            0.0
        };
        let color = palette[i % palette.len()];
        bar.push_str(&format!("<span style='display:inline-block;height:10px;width:{pct:.1}%;background:{color}'></span>"));
        legend.push_str(&format!(
            "<li><span style='color:{color}'>●</span> {} {:.1}% ({} lines)</li>",
            weld_web::esc(ext),
            pct,
            lines
        ));
    }
    let (issues, pulls, builds) = {
        let db = s.db.lock().unwrap();
        (
            db.list_issues(Some(p.id)).map(|v| v.len()).unwrap_or(0),
            db.list_pulls(Some(p.id)).map(|v| v.len()).unwrap_or(0),
            db.list_builds(Some(p.id), None)
                .map(|v| v.len())
                .unwrap_or(0),
        )
    };
    let body = format!(
        "<div class='card'><h1>Statistics — {}</h1>\
<p>{} files · {} commits · {} branches · {} tags · {} issues · {} pulls · {} builds</p>\
<h2>{} lines by language</h2><div>{bar}</div><ul>{legend}</ul></div>",
        weld_web::esc(&p.path),
        files.len(),
        commits,
        branches.len(),
        tags.len(),
        issues,
        pulls,
        builds,
        total
    );
    Html(weld_web::page(
        "Statistics",
        user.as_ref().map(|u| u.name.as_str()),
        &body,
    ))
    .into_response()
}

async fn command_palette(
    State(s): State<AppState>,
    headers: HeaderMap,
    Query(qp): Query<SearchParam>,
) -> Response {
    let user = current_user(&s, &headers);
    let q = qp.q.clone().unwrap_or_default();
    let low = q.to_ascii_lowercase();
    let mut out = String::new();
    if !low.is_empty() {
        let (projects, issues, pulls) = {
            let db = s.db.lock().unwrap();
            (
                db.list_projects().unwrap_or_default(),
                db.list_issues(None).unwrap_or_default(),
                db.list_pulls(None).unwrap_or_default(),
            )
        };
        out.push_str("<h2>Projects</h2><ul>");
        for p in projects
            .iter()
            .filter(|p| p.path.to_ascii_lowercase().contains(&low))
        {
            out.push_str(&format!(
                "<li><a href='/projects/{}'>{}</a></li>",
                weld_web::esc(&p.path),
                weld_web::esc(&p.path)
            ));
        }
        out.push_str("</ul><h2>Issues</h2><ul>");
        for i in issues
            .iter()
            .filter(|i| i.title.to_ascii_lowercase().contains(&low))
        {
            out.push_str(&format!(
                "<li>#{} {}</li>",
                i.number,
                weld_web::esc(&i.title)
            ));
        }
        out.push_str("</ul><h2>Pull requests</h2><ul>");
        for pr in pulls
            .iter()
            .filter(|pr| pr.title.to_ascii_lowercase().contains(&low))
        {
            out.push_str(&format!(
                "<li>#{} {}</li>",
                pr.number,
                weld_web::esc(&pr.title)
            ));
        }
        out.push_str("</ul><h2>Files</h2><ul>");
        for p in &projects {
            let bare = weld_git::bare_path(&s.data_dir, p.id);
            if let Ok(files) = weld_search::search_files(&bare, "HEAD", &q) {
                for f in files.iter().take(10) {
                    out.push_str(&format!(
                        "<li><a href='/projects/{}/~files/{}'>{}/{}</a></li>",
                        weld_web::esc(&p.path),
                        weld_web::esc(f),
                        weld_web::esc(&p.path),
                        weld_web::esc(f)
                    ));
                }
            }
        }
        out.push_str("</ul>");
    }
    let body = format!(
        "<div class='card'><h1>Command Palette</h1>\
<form method='get' action='/~command-palette'><input name='q' value='{}' placeholder='Search projects, issues, pulls, files…' autofocus></form>\
<p>Commands: <a href='/projects/new'>New project</a> · <a href='/~issues'>Issues</a> · <a href='/~pulls'>Pull requests</a> · <a href='/~builds'>Builds</a> · <a href='/~code-search/text'>Code search</a></p>{out}</div>",
        weld_web::esc(&q)
    );
    Html(weld_web::page(
        "Command palette",
        user.as_ref().map(|u| u.name.as_str()),
        &body,
    ))
    .into_response()
}

fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    h.update(bytes);
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

fn blob_path(data_dir: &std::path::Path, project_id: i64, sha: &str) -> PathBuf {
    data_dir
        .join("site")
        .join("projects")
        .join(project_id.to_string())
        .join("packages")
        .join(sha)
}

fn store_pack(
    s: &AppState,
    project_id: i64,
    format: &str,
    name: &str,
    version: &str,
    filename: &str,
    bytes: &[u8],
) -> Result<weld_db::Pack, String> {
    let sha = sha256_hex(bytes);
    let path = blob_path(&s.data_dir, project_id, &sha);
    if !path.exists() {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
    }
    let db = s.db.lock().map_err(|e| e.to_string())?;
    db.upsert_pack(
        project_id,
        format,
        name,
        version,
        filename,
        &sha,
        bytes.len() as i64,
    )
}

#[derive(Deserialize)]
struct PackParam {
    format: Option<String>,
    name: Option<String>,
    version: Option<String>,
}

async fn pack_put(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path((name, filename)): Path<(String, String)>,
    Query(qp): Query<PackParam>,
    body: Bytes,
) -> Response {
    if current_user(&s, &headers).is_none() && basic_auth_user(&s, &headers).is_none() {
        return (StatusCode::UNAUTHORIZED, "authentication required").into_response();
    }
    let p = match lookup_project(&s, &name) {
        Ok(p) => p,
        Err(e) => return err_page(&s, &headers, &e).into_response(),
    };
    let format = qp.format.clone().unwrap_or_else(|| "generic".into());
    let pname = qp.name.clone().unwrap_or_else(|| filename.clone());
    let version = qp.version.clone().unwrap_or_default();
    match store_pack(&s, p.id, &format, &pname, &version, &filename, &body) {
        Ok(pack) => axum::Json(serde_json::json!({
            "filename": pack.filename,
            "sha256": pack.blob_sha256,
            "size": pack.size,
            "download": format!("/projects/{}/~packages/{}", p.path, pack.filename)
        }))
        .into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e).into_response(),
    }
}

#[derive(Deserialize)]
struct PackForm {
    format: String,
    name: String,
    version: String,
    filename: String,
    content: String,
}

async fn pack_form(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path(name): Path<String>,
    Form(f): Form<PackForm>,
) -> Response {
    if current_user(&s, &headers).is_none() {
        return Redirect::to("/login").into_response();
    }
    let p = match lookup_project(&s, &name) {
        Ok(p) => p,
        Err(e) => return err_page(&s, &headers, &e).into_response(),
    };
    let format = if f.format.trim().is_empty() {
        "generic".into()
    } else {
        f.format.trim().to_string()
    };
    match store_pack(
        &s,
        p.id,
        &format,
        f.name.trim(),
        f.version.trim(),
        f.filename.trim(),
        f.content.as_bytes(),
    ) {
        Ok(_) => Redirect::to(&format!("/projects/{}/~packages", p.path)).into_response(),
        Err(e) => err_page(&s, &headers, &e).into_response(),
    }
}

async fn pack_download(
    State(s): State<AppState>,
    Path((name, filename)): Path<(String, String)>,
) -> Response {
    let p = match lookup_project(&s, &name) {
        Ok(p) => p,
        Err(_) => return (StatusCode::NOT_FOUND, "project not found").into_response(),
    };
    let pack = {
        let db = s.db.lock().unwrap();
        db.pack_by_filename(p.id, &filename).ok().flatten()
    };
    let Some(pack) = pack else {
        return (StatusCode::NOT_FOUND, "package not found").into_response();
    };
    let path = blob_path(&s.data_dir, p.id, &pack.blob_sha256);
    match std::fs::read(&path) {
        Ok(bytes) => (
            [
                (header::CONTENT_TYPE, "application/octet-stream".to_string()),
                (
                    header::CONTENT_DISPOSITION,
                    format!("attachment; filename=\"{}\"", pack.filename),
                ),
            ],
            Bytes::from(bytes),
        )
            .into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

fn pack_rows(s: &AppState, packs: &[weld_db::Pack]) -> String {
    let projects: std::collections::HashMap<i64, String> = {
        let db = s.db.lock().unwrap();
        db.list_projects()
            .unwrap_or_default()
            .into_iter()
            .map(|p| (p.id, p.path))
            .collect()
    };
    packs
        .iter()
        .map(|pk| {
            let proj = projects.get(&pk.project_id).cloned().unwrap_or_default();
            format!(
                "<tr><td>{}/{}</td><td>{}</td><td>{}</td><td><a href='/projects/{}/~packages/{}'>{}</a></td><td>{}</td></tr>",
                weld_web::esc(&proj),
                weld_web::esc(&pk.name),
                weld_web::esc(&pk.format),
                weld_web::esc(&pk.version),
                weld_web::esc(&proj),
                weld_web::esc(&pk.filename),
                weld_web::esc(&pk.filename),
                pk.size
            )
        })
        .collect()
}

async fn packs_list(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path(name): Path<String>,
) -> Response {
    let user = current_user(&s, &headers);
    let p = match lookup_project(&s, &name) {
        Ok(p) => p,
        Err(e) => return err_page(&s, &headers, &e).into_response(),
    };
    let packs = {
        let db = s.db.lock().unwrap();
        db.list_packs(Some(p.id), None, None).unwrap_or_default()
    };
    let rows = pack_rows(&s, &packs);
    let body = format!(
        "<div class='card'><h1>Packages — {}</h1>\
<p>Upload with <code>curl -u user:pass -T file -X PUT '/projects/{}/~packages/file.tar.gz?format=generic&amp;name=pkg&amp;version=1.0'</code> or the form below.</p>\
<form method='post' action='/projects/{}/~packages/form'>\
<input name='format' placeholder='format (generic/docker/maven/npm/…)'> <input name='name' placeholder='name' required> \
<input name='version' placeholder='version'> <input name='filename' placeholder='filename' required> \
<textarea name='content' placeholder='content (text)' rows='3'></textarea> <button>Upload</button></form>\
<table><thead><tr><th>Package</th><th>Format</th><th>Version</th><th>File</th><th>Bytes</th></tr></thead><tbody>{rows}</tbody></table></div>",
        weld_web::esc(&p.path),
        weld_web::esc(&p.path),
        weld_web::esc(&p.path)
    );
    Html(weld_web::page(
        "Packages",
        user.as_ref().map(|u| u.name.as_str()),
        &body,
    ))
    .into_response()
}

async fn packs_global(State(s): State<AppState>, headers: HeaderMap) -> Html<String> {
    let user = current_user(&s, &headers);
    let packs = {
        let db = s.db.lock().unwrap();
        db.list_packs(None, None, None).unwrap_or_default()
    };
    let rows = pack_rows(&s, &packs);
    Html(weld_web::page(
        "Packages",
        user.as_ref().map(|u| u.name.as_str()),
        &format!("<div class='card'><h1>Packages</h1><table><tbody>{rows}</tbody></table></div>"),
    ))
}

async fn npm_index(State(s): State<AppState>, Path(name): Path<String>) -> Response {
    let packs = {
        let db = s.db.lock().unwrap();
        db.list_packs(None, Some("npm"), Some(&name))
            .unwrap_or_default()
    };
    let projects: std::collections::HashMap<i64, String> = {
        let db = s.db.lock().unwrap();
        db.list_projects()
            .unwrap_or_default()
            .into_iter()
            .map(|p| (p.id, p.path))
            .collect()
    };
    let mut versions = serde_json::Map::new();
    for pk in &packs {
        let proj = projects.get(&pk.project_id).cloned().unwrap_or_default();
        versions.insert(
            pk.version.clone(),
            serde_json::json!({
                "name": pk.name,
                "version": pk.version,
                "tarball": format!("/projects/{}/~packages/{}", proj, pk.filename)
            }),
        );
    }
    axum::Json(serde_json::json!({"name": name, "versions": versions})).into_response()
}

async fn pypi_index(State(s): State<AppState>, Path(name): Path<String>) -> Html<String> {
    let packs = {
        let db = s.db.lock().unwrap();
        db.list_packs(None, Some("pypi"), Some(&name))
            .unwrap_or_default()
    };
    let projects: std::collections::HashMap<i64, String> = {
        let db = s.db.lock().unwrap();
        db.list_projects()
            .unwrap_or_default()
            .into_iter()
            .map(|p| (p.id, p.path))
            .collect()
    };
    let mut links = String::new();
    for pk in &packs {
        let proj = projects.get(&pk.project_id).cloned().unwrap_or_default();
        links.push_str(&format!(
            "<a href='/projects/{}/~packages/{}'>{}-{} ({})</a><br>\n",
            weld_web::esc(&proj),
            weld_web::esc(&pk.filename),
            weld_web::esc(&pk.name),
            weld_web::esc(&pk.version),
            pk.size
        ));
    }
    Html(format!("<!doctype html><html><head><title>Links for {}</title></head><body><h1>Links for {}</h1>{}</body></html>", weld_web::esc(&name), weld_web::esc(&name), links))
}

async fn v2_root() -> impl IntoResponse {
    axum::Json(serde_json::json!({}))
}

async fn v2_handler(
    State(s): State<AppState>,
    headers: HeaderMap,
    uri: Uri,
    Path(rest): Path<String>,
    mut req: Request<Body>,
) -> Response {
    let path = rest.trim_matches('/').to_string();
    if path.is_empty() {
        return axum::Json(serde_json::json!({})).into_response();
    }
    // tags/list
    if let Some(repo) = path.strip_suffix("/tags/list") {
        let first = repo.split('/').next().unwrap_or("");
        let p = match lookup_project(&s, first) {
            Ok(p) => p,
            Err(_) => return (StatusCode::NOT_FOUND, "project not found").into_response(),
        };
        let packs = {
            let db = s.db.lock().unwrap();
            db.list_packs(Some(p.id), Some("docker"), Some(repo))
                .unwrap_or_default()
        };
        let tags: Vec<String> = packs
            .iter()
            .map(|pk| pk.version.clone())
            .filter(|v| !v.is_empty())
            .collect();
        return axum::Json(serde_json::json!({"name": repo, "tags": tags})).into_response();
    }
    // blobs/uploads[/<uuid>] — monolithic PUT and chunked POST/PATCH/PUT.
    if path.contains("/blobs/uploads") {
        if current_user(&s, &headers).is_none() && basic_auth_user(&s, &headers).is_none() {
            return (StatusCode::UNAUTHORIZED, "authentication required").into_response();
        }
        let (repo, uuid) = match path.split_once("/blobs/uploads") {
            Some((r, rest)) => (r.to_string(), rest.trim_start_matches('/').to_string()),
            None => unreachable!(),
        };
        let first = repo.split('/').next().unwrap_or("");
        let p = match lookup_project(&s, first) {
            Ok(p) => p,
            Err(_) => return (StatusCode::NOT_FOUND, "project not found").into_response(),
        };
        let uploads_dir = s.data_dir.join("oci-uploads");
        let _ = std::fs::create_dir_all(&uploads_dir);
        let method = req.method().clone();
        if method == axum::http::Method::POST {
            let id = weld_auth::new_token();
            let _ = std::fs::write(uploads_dir.join(format!("{id}.part")), b"");
            return (
                StatusCode::ACCEPTED,
                [
                    (header::LOCATION, format!("/v2/{repo}/blobs/uploads/{id}")),
                    (
                        axum::http::HeaderName::from_static("docker-upload-uuid"),
                        id,
                    ),
                    (header::RANGE, "0-0".to_string()),
                ],
            )
                .into_response();
        }
        let body: Bytes = axum::body::to_bytes(std::mem::take(req.body_mut()), 512 * 1024 * 1024)
            .await
            .unwrap_or_default();
        if method == axum::http::Method::PATCH {
            if uuid.is_empty() {
                return (StatusCode::BAD_REQUEST, "missing upload uuid").into_response();
            }
            let part = uploads_dir.join(format!("{uuid}.part"));
            let current_len = std::fs::metadata(&part).map(|m| m.len()).unwrap_or(0);
            // Validate Content-Range start when provided.
            if let Some(range) = headers
                .get(header::CONTENT_RANGE)
                .and_then(|v| v.to_str().ok())
            {
                if let Some(start) = range
                    .split('-')
                    .next()
                    .and_then(|v| v.trim().parse::<u64>().ok())
                {
                    if start != current_len {
                        return (
                            StatusCode::RANGE_NOT_SATISFIABLE,
                            format!("range start {start} != current size {current_len}"),
                        )
                            .into_response();
                    }
                }
            }
            use std::io::Write as _;
            let append_result = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&part)
                .and_then(|mut f| f.write_all(&body));
            if let Err(e) = append_result {
                return (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response();
            }
            let new_len = current_len + body.len() as u64;
            return (
                StatusCode::ACCEPTED,
                [
                    (header::LOCATION, format!("/v2/{repo}/blobs/uploads/{uuid}")),
                    (
                        axum::http::HeaderName::from_static("docker-upload-uuid"),
                        uuid.clone(),
                    ),
                    (header::RANGE, format!("0-{}", new_len.saturating_sub(1))),
                ],
            )
                .into_response();
        }
        if method == axum::http::Method::PUT {
            // Assemble: prior chunks (if any) + this final chunk.
            let mut full: Vec<u8> = Vec::new();
            let part = uploads_dir.join(format!("{uuid}.part"));
            if !uuid.is_empty() {
                if let Ok(existing) = std::fs::read(&part) {
                    full.extend(existing);
                }
            }
            full.extend_from_slice(&body);
            let sha = sha256_hex(&full);
            let query = uri.query().unwrap_or("");
            let digest = query
                .split("digest=")
                .nth(1)
                .map(|v| v.trim_start_matches("sha256:").to_string());
            if let Some(d) = &digest {
                if *d != sha {
                    let _ = std::fs::remove_file(&part);
                    return (StatusCode::BAD_REQUEST, "digest mismatch").into_response();
                }
            }
            let _ = std::fs::remove_file(&part);
            return match store_pack(
                &s,
                p.id,
                "docker",
                &repo,
                "",
                &format!("sha256:{sha}"),
                &full,
            ) {
                Ok(_) => (
                    StatusCode::CREATED,
                    [(header::LOCATION, format!("/v2/{repo}/blobs/sha256:{sha}"))],
                )
                    .into_response(),
                Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e).into_response(),
            };
        }
        return (StatusCode::METHOD_NOT_ALLOWED, "unsupported upload method").into_response();
    }
    // blobs/<digest>
    if let Some((repo, digest)) = path.split_once("/blobs/") {
        let first = repo.split('/').next().unwrap_or("");
        let p = match lookup_project(&s, first) {
            Ok(p) => p,
            Err(_) => return (StatusCode::NOT_FOUND, "project not found").into_response(),
        };
        let sha = digest.trim_start_matches("sha256:");
        let pack = {
            let db = s.db.lock().unwrap();
            db.pack_by_blob(p.id, sha).ok().flatten()
        };
        let Some(pack) = pack else {
            return (StatusCode::NOT_FOUND, "blob unknown").into_response();
        };
        return match std::fs::read(blob_path(&s.data_dir, p.id, &pack.blob_sha256)) {
            Ok(bytes) => (
                [(header::CONTENT_TYPE, "application/octet-stream")],
                Bytes::from(bytes),
            )
                .into_response(),
            Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
        };
    }
    // manifests/<ref>
    if let Some((repo, refr)) = path.split_once("/manifests/") {
        let first = repo.split('/').next().unwrap_or("");
        let p = match lookup_project(&s, first) {
            Ok(p) => p,
            Err(_) => return (StatusCode::NOT_FOUND, "project not found").into_response(),
        };
        if req.method() == axum::http::Method::PUT {
            if current_user(&s, &headers).is_none() && basic_auth_user(&s, &headers).is_none() {
                return (StatusCode::UNAUTHORIZED, "authentication required").into_response();
            }
            let body: Bytes =
                axum::body::to_bytes(std::mem::take(req.body_mut()), 16 * 1024 * 1024)
                    .await
                    .unwrap_or_default();
            return match store_pack(
                &s,
                p.id,
                "docker",
                repo,
                refr,
                &format!("manifest-{refr}.json"),
                &body,
            ) {
                Ok(_) => (
                    StatusCode::CREATED,
                    [(header::LOCATION, format!("/v2/{repo}/manifests/{refr}"))],
                )
                    .into_response(),
                Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e).into_response(),
            };
        }
        let pack = {
            let db = s.db.lock().unwrap();
            db.pack_by_key(p.id, "docker", repo, refr, &format!("manifest-{refr}.json"))
                .ok()
                .flatten()
        };
        let Some(pack) = pack else {
            return (StatusCode::NOT_FOUND, "manifest unknown").into_response();
        };
        return match std::fs::read(blob_path(&s.data_dir, p.id, &pack.blob_sha256)) {
            Ok(bytes) => (
                [(
                    header::CONTENT_TYPE,
                    "application/vnd.docker.distribution.manifest.v2+json",
                )],
                Bytes::from(bytes),
            )
                .into_response(),
            Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
        };
    }
    (StatusCode::NOT_FOUND, "unknown registry path").into_response()
}

fn workspace_dir(data_dir: &std::path::Path, workspace_id: i64) -> PathBuf {
    data_dir
        .join("workspaces")
        .join(workspace_id.to_string())
        .join("work")
}

#[derive(Deserialize)]
struct WorkspaceForm {
    name: String,
    branch: String,
    image: String,
    command: String,
}

async fn workspaces_list(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path(name): Path<String>,
) -> Response {
    let user = current_user(&s, &headers);
    let p = match lookup_project(&s, &name) {
        Ok(p) => p,
        Err(e) => return err_page(&s, &headers, &e).into_response(),
    };
    let list = {
        let db = s.db.lock().unwrap();
        db.list_workspaces(Some(p.id)).unwrap_or_default()
    };
    let mut rows = String::new();
    for w in &list {
        rows.push_str(&format!(
            "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>\
<a href='/projects/{}/~workspaces/{}/terminal'>Terminal</a> \
<form method='post' action='/projects/{}/~workspaces/{}/start' style='display:inline'><button class='ghost'>Start</button></form> \
<form method='post' action='/projects/{}/~workspaces/{}/stop' style='display:inline'><button class='ghost'>Stop</button></form> \
<form method='post' action='/projects/{}/~workspaces/{}/delete' style='display:inline'><button class='ghost'>Delete</button></form></td></tr>",
            weld_web::esc(&w.name),
            weld_web::esc(&w.branch),
            weld_web::esc(&w.image),
            weld_web::esc(&w.status),
            weld_web::esc(&p.path), w.id,
            weld_web::esc(&p.path), w.id,
            weld_web::esc(&p.path), w.id,
            weld_web::esc(&p.path), w.id
        ));
    }
    let body = format!(
        "<div class='card'><h1>Workspaces — {}</h1>\
<form method='post' action='/projects/{}/~workspaces'>\
<div class='row'><label>Name</label><input name='name' required></div>\
<div class='row'><label>Branch</label><input name='branch' value='main'></div>\
<div class='row'><label>Image (informational)</label><input name='image' value='ubuntu'></div>\
<div class='row'><label>Setup commands</label><textarea name='command' rows='3'></textarea></div>\
<button>Create workspace</button></form>\
<table><thead><tr><th>Name</th><th>Branch</th><th>Image</th><th>Status</th><th></th></tr></thead><tbody>{rows}</tbody></table></div>",
        weld_web::esc(&p.path),
        weld_web::esc(&p.path)
    );
    Html(weld_web::page(
        "Workspaces",
        user.as_ref().map(|u| u.name.as_str()),
        &body,
    ))
    .into_response()
}

async fn workspaces_global(State(s): State<AppState>, headers: HeaderMap) -> Html<String> {
    let user = current_user(&s, &headers);
    let list = {
        let db = s.db.lock().unwrap();
        db.list_workspaces(None).unwrap_or_default()
    };
    let rows: String = list
        .iter()
        .map(|w| {
            format!(
                "<tr><td>{} #{}</td><td>{}</td><td>{}</td></tr>",
                w.project_id,
                w.id,
                weld_web::esc(&w.name),
                weld_web::esc(&w.status)
            )
        })
        .collect();
    Html(weld_web::page(
        "Workspaces",
        user.as_ref().map(|u| u.name.as_str()),
        &format!("<div class='card'><h1>Workspaces</h1><table><tbody>{rows}</tbody></table></div>"),
    ))
}

async fn workspace_create(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path(name): Path<String>,
    Form(f): Form<WorkspaceForm>,
) -> Response {
    let user = match current_user(&s, &headers) {
        Some(u) => u,
        None => return Redirect::to("/login").into_response(),
    };
    let p = match lookup_project(&s, &name) {
        Ok(p) => p,
        Err(e) => return err_page(&s, &headers, &e).into_response(),
    };
    let branch = if f.branch.trim().is_empty() {
        "main".to_string()
    } else {
        f.branch.trim().to_string()
    };
    let ws = {
        let db = s.db.lock().unwrap();
        db.create_workspace(
            p.id,
            user.id,
            f.name.trim(),
            &branch,
            f.image.trim(),
            &f.command,
        )
    };
    let ws = match ws {
        Ok(w) => w,
        Err(e) => return err_page(&s, &headers, &e).into_response(),
    };
    // Provision: clone the branch into the workspace dir (server-shell provisioner).
    let dir = workspace_dir(&s.data_dir, ws.id);
    if let Some(parent) = dir.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let bare = weld_git::bare_path(&s.data_dir, p.id);
    let clone = std::process::Command::new("git")
        .args(["clone", "-q", "-b", &branch])
        .arg(&bare)
        .arg(&dir)
        .output();
    let cloned = matches!(&clone, Ok(o) if o.status.success());
    if !cloned {
        // Empty repo / missing branch: start with an empty dir.
        let _ = std::fs::create_dir_all(&dir);
    }
    if !f.command.trim().is_empty() {
        let _ = std::process::Command::new("sh")
            .arg("-c")
            .arg(&f.command)
            .current_dir(&dir)
            .output();
    }
    Redirect::to(&format!("/projects/{}/~workspaces", p.path)).into_response()
}

async fn workspace_action(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path((name, id, action)): Path<(String, i64, String)>,
) -> Response {
    if current_user(&s, &headers).is_none() {
        return Redirect::to("/login").into_response();
    }
    let p = match lookup_project(&s, &name) {
        Ok(p) => p,
        Err(e) => return err_page(&s, &headers, &e).into_response(),
    };
    match action.as_str() {
        "start" => {
            let _ = s.db.lock().unwrap().set_workspace_status(id, "running");
        }
        "stop" => {
            let _ = s.db.lock().unwrap().set_workspace_status(id, "stopped");
        }
        "delete" => {
            let _ = s.db.lock().unwrap().delete_workspace(id);
            let root = s.data_dir.join("workspaces").join(id.to_string());
            let _ = std::fs::remove_dir_all(root);
        }
        _ => {}
    }
    Redirect::to(&format!("/projects/{}/~workspaces", p.path)).into_response()
}

async fn workspace_terminal_page(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path((name, id)): Path<(String, i64)>,
) -> Response {
    let user = current_user(&s, &headers);
    let body = format!(
        "<div class='card'><h1>Terminal — workspace {}</h1>\
<pre id='out' style='height:420px;overflow:auto;background:#151521;color:#d5d8e4;padding:12px'></pre>\
<input id='in' placeholder='type a command and press Enter' autofocus>\
<script>let ws=new WebSocket('ws://'+location.host+'/projects/{}/~workspaces/{}/terminal/ws');\
let out=document.getElementById('out');\
ws.onmessage=e=>{{out.textContent+=e.data;out.scrollTop=out.scrollHeight;}};\
document.getElementById('in').addEventListener('keydown',e=>{{if(e.key==='Enter'){{ws.send(e.target.value+'\\n');e.target.value='';}}}});</script></div>",
        id,
        weld_web::esc(&name),
        id
    );
    Html(weld_web::page(
        "Terminal",
        user.as_ref().map(|u| u.name.as_str()),
        &body,
    ))
    .into_response()
}

async fn workspace_terminal_ws(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path((name, id)): Path<(String, i64)>,
    ws: axum::extract::ws::WebSocketUpgrade,
) -> Response {
    if current_user(&s, &headers).is_none() {
        return (StatusCode::UNAUTHORIZED, "login required").into_response();
    }
    let _ = lookup_project(&s, &name);
    let dir = workspace_dir(&s.data_dir, id);
    let _ = std::fs::create_dir_all(&dir);
    ws.on_upgrade(move |socket| async move {
        use futures_util::StreamExt;
        use portable_pty::{CommandBuilder, PtySize};
        let pty_system = portable_pty::native_pty_system();
        let pair = match pty_system.openpty(PtySize {
            rows: 24,
            cols: 80,
            pixel_width: 0,
            pixel_height: 0,
        }) {
            Ok(p) => p,
            Err(_) => return,
        };
        let mut cmd = CommandBuilder::new("sh");
        cmd.cwd(&dir);
        let mut child = match pair.slave.spawn_command(cmd) {
            Ok(c) => c,
            Err(_) => return,
        };
        drop(pair.slave);
        let master = std::sync::Arc::new(std::sync::Mutex::new(pair.master));
        let mut reader = match master.lock().unwrap().try_clone_reader() {
            Ok(r) => r,
            Err(_) => return,
        };
        let mut writer = match master.lock().unwrap().take_writer() {
            Ok(w) => w,
            Err(_) => return,
        };
        // Reader thread (blocking) -> async channel -> websocket.
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<Vec<u8>>();
        std::thread::spawn(move || {
            use std::io::Read as _;
            let mut buf = [0u8; 4096];
            loop {
                match reader.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        if tx.send(buf[..n].to_vec()).is_err() {
                            break;
                        }
                    }
                }
            }
        });
        let mut socket = socket;
        loop {
            tokio::select! {
                msg = socket.next() => {
                    match msg {
                        Some(Ok(axum::extract::ws::Message::Text(t))) => {
                            use std::io::Write as _;
                            // Resize control messages: {"resize":[cols,rows]}
                            if let Ok(v) = serde_json::from_str::<serde_json::Value>(&t) {
                                if let Some(arr) = v.get("resize").and_then(|r| r.as_array()) {
                                    let cols = arr.first().and_then(|c| c.as_u64()).unwrap_or(80) as u16;
                                    let rows = arr.get(1).and_then(|c| c.as_u64()).unwrap_or(24) as u16;
                                    let _ = master.lock().unwrap().resize(PtySize { rows, cols, pixel_width: 0, pixel_height: 0 });
                                    continue;
                                }
                            }
                            if writer.write_all(t.as_bytes()).is_err() { break; }
                            let _ = writer.flush();
                        }
                        Some(Ok(axum::extract::ws::Message::Close(_))) | None => break,
                        Some(Ok(_)) => {}
                        Some(Err(_)) => break,
                    }
                }
                chunk = rx.recv() => {
                    match chunk {
                        Some(bytes) => {
                            let text = String::from_utf8_lossy(&bytes).into_owned();
                            if socket.send(axum::extract::ws::Message::Text(text.into())).await.is_err() { break; }
                        }
                        None => break,
                    }
                }
            }
        }
        let _ = child.kill();
        let _ = child.wait();
    })
    .into_response()
}

// ---- AI, MCP, REST API (P9) ----

fn ai_tool_definitions() -> serde_json::Value {
    serde_json::json!([
        {"type":"function","function":{"name":"list_issues","description":"List issues, optionally filtered by project path","parameters":{"type":"object","properties":{"project":{"type":"string"}}}}},
        {"type":"function","function":{"name":"create_issue","description":"Create an issue in a project","parameters":{"type":"object","properties":{"project":{"type":"string"},"title":{"type":"string"},"body":{"type":"string"}},"required":["project","title"]}}},
        {"type":"function","function":{"name":"list_pull_requests","description":"List pull requests","parameters":{"type":"object","properties":{"project":{"type":"string"}}}}},
        {"type":"function","function":{"name":"list_projects","description":"List projects","parameters":{"type":"object","properties":{}}}},
        {"type":"function","function":{"name":"list_builds","description":"List recent builds","parameters":{"type":"object","properties":{"project":{"type":"string"}}}}}
    ])
}

fn execute_ai_tool(s: &AppState, user_id: i64, name: &str, args: &serde_json::Value) -> String {
    let db = s.db.lock().unwrap();
    let project_id = args
        .get("project")
        .and_then(|v| v.as_str())
        .and_then(|p| db.project_by_path(p).ok().flatten())
        .map(|p| p.id);
    let result: serde_json::Value = match name {
        "list_issues" => {
            let issues = db.list_issues(project_id).unwrap_or_default();
            serde_json::json!(issues
                .iter()
                .map(
                    |i| serde_json::json!({"number": i.number, "title": i.title, "state": i.state})
                )
                .collect::<Vec<_>>())
        }
        "create_issue" => {
            let (Some(pid), Some(title)) = (project_id, args.get("title").and_then(|v| v.as_str()))
            else {
                return "{\"error\":\"project and title required\"}".to_string();
            };
            let body = args.get("body").and_then(|v| v.as_str()).unwrap_or("");
            match db.create_issue(pid, title, body, "", user_id) {
                Ok(i) => {
                    serde_json::json!({"number": i.number, "title": i.title, "state": i.state})
                }
                Err(e) => serde_json::json!({"error": e}),
            }
        }
        "list_pull_requests" => {
            let pulls = db.list_pulls(project_id).unwrap_or_default();
            serde_json::json!(pulls
                .iter()
                .map(
                    |p| serde_json::json!({"number": p.number, "title": p.title, "state": p.state})
                )
                .collect::<Vec<_>>())
        }
        "list_projects" => {
            let projects = db.list_projects().unwrap_or_default();
            serde_json::json!(projects
                .iter()
                .map(|p| serde_json::json!({"path": p.path, "description": p.description}))
                .collect::<Vec<_>>())
        }
        "list_builds" => {
            let builds = db.list_builds(project_id, None).unwrap_or_default();
            serde_json::json!(builds.iter().map(|b| serde_json::json!({"number": b.number, "job": b.job_name, "status": b.status})).collect::<Vec<_>>())
        }
        _ => serde_json::json!({"error": format!("unknown tool {name}")}),
    };
    result.to_string()
}

fn ai_chat_blocking(
    settings: weld_db::AiSettings,
    user_id: i64,
    state: AppState,
    message: String,
) -> Result<String, String> {
    if settings.base_url.trim().is_empty()
        || settings.api_key.trim().is_empty()
        || settings.model.trim().is_empty()
    {
        return Err(
            "AI is not configured yet: set base URL, API key and model on the AI page.".to_string(),
        );
    }
    let base = settings.base_url.trim_end_matches('/');
    let url = if base.ends_with("/chat/completions") {
        base.to_string()
    } else {
        format!("{base}/chat/completions")
    };
    let mut messages = vec![
        serde_json::json!({"role":"system","content":"You are the Weld assistant. Use tools to inspect/modify the platform when asked."}),
        serde_json::json!({"role":"user","content":message}),
    ];
    for _ in 0..3 {
        let payload = serde_json::json!({
            "model": settings.model,
            "messages": messages,
            "tools": ai_tool_definitions(),
        });
        let resp: serde_json::Value = ureq::post(&url)
            .set("Authorization", &format!("Bearer {}", settings.api_key))
            .send_json(payload)
            .map_err(|e| format!("AI request failed: {e}"))?
            .into_json()
            .map_err(|e| format!("AI response parse failed: {e}"))?;
        let msg = resp["choices"][0]["message"].clone();
        let tool_calls = msg
            .get("tool_calls")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();
        if tool_calls.is_empty() {
            return Ok(msg["content"].as_str().unwrap_or_default().to_string());
        }
        messages.push(msg.clone());
        for tc in &tool_calls {
            let id = tc["id"].as_str().unwrap_or_default().to_string();
            let fname = tc["function"]["name"]
                .as_str()
                .unwrap_or_default()
                .to_string();
            let args_text = tc["function"]["arguments"].as_str().unwrap_or("{}");
            let args: serde_json::Value =
                serde_json::from_str(args_text).unwrap_or(serde_json::json!({}));
            let output = execute_ai_tool(&state, user_id, &fname, &args);
            messages.push(serde_json::json!({"role":"tool","tool_call_id":id,"content":output}));
        }
    }
    Err("AI tool loop exceeded 3 iterations (empty-response retry budget)".to_string())
}

async fn ai_page(State(s): State<AppState>, headers: HeaderMap) -> Response {
    let user = current_user(&s, &headers);
    let settings = {
        let db = s.db.lock().unwrap();
        db.ai_settings().unwrap_or_default()
    };
    let body = format!(
        "<div class='card'><h1>AI assistant</h1>\
<form method='post' action='/~ai/chat'><div class='row'><textarea name='message' rows='3' placeholder='Ask about projects, issues, builds…' required></textarea></div><button>Ask</button></form>\
<h2>Model settings</h2><form method='post' action='/~ai/settings'>\
<div class='row'><label>Base URL (OpenAI-compatible)</label><input name='base_url' value='{}'></div>\
<div class='row'><label>API key</label><input name='api_key' value='{}'></div>\
<div class='row'><label>Model</label><input name='model' value='{}'></div>\
<button>Save settings</button></form>\
<p class='muted'>MCP endpoint: <code>POST /mcp</code> (tools/list, tools/call). The tod CLI and MCP share the tool implementations.</p></div>",
        weld_web::esc(&settings.base_url),
        weld_web::esc(&settings.api_key),
        weld_web::esc(&settings.model)
    );
    Html(weld_web::page(
        "AI",
        user.as_ref().map(|u| u.name.as_str()),
        &body,
    ))
    .into_response()
}

#[derive(Deserialize)]
struct AiSettingsForm {
    base_url: String,
    api_key: String,
    model: String,
}

async fn ai_settings_save(
    State(s): State<AppState>,
    headers: HeaderMap,
    Form(f): Form<AiSettingsForm>,
) -> Response {
    if current_user(&s, &headers).is_none() {
        return Redirect::to("/login").into_response();
    }
    let settings = weld_db::AiSettings {
        base_url: f.base_url.trim().to_string(),
        api_key: f.api_key.trim().to_string(),
        model: f.model.trim().to_string(),
    };
    let _ = s.db.lock().unwrap().set_ai_settings(&settings);
    Redirect::to("/~ai").into_response()
}

#[derive(Deserialize)]
struct AiChatForm {
    message: String,
}

async fn ai_chat(
    State(s): State<AppState>,
    headers: HeaderMap,
    Form(f): Form<AiChatForm>,
) -> Response {
    let user = match current_user(&s, &headers) {
        Some(u) => u,
        None => return Redirect::to("/login").into_response(),
    };
    let settings = {
        let db = s.db.lock().unwrap();
        db.ai_settings().unwrap_or_default()
    };
    let state2 = s.clone();
    let message = f.message.clone();
    let user_id = user.id;
    let result =
        tokio::task::spawn_blocking(move || ai_chat_blocking(settings, user_id, state2, message))
            .await;
    let (answer, is_err) = match result {
        Ok(Ok(text)) => (text, false),
        Ok(Err(e)) => (e, true),
        Err(e) => (format!("AI worker failed: {e}"), true),
    };
    let body = format!(
        "<div class='card'><h1>AI assistant</h1><p>{}</p><pre>{}</pre><p><a href='/~ai'>Back</a></p></div>",
        if is_err { "AI unavailable" } else { "Answer" },
        weld_web::esc(&answer)
    );
    Html(weld_web::page("AI", Some(&user.name), &body)).into_response()
}

async fn mcp_handler(
    State(s): State<AppState>,
    headers: HeaderMap,
    axum::Json(req): axum::Json<serde_json::Value>,
) -> Response {
    let user = current_user(&s, &headers).or_else(|| basic_auth_user(&s, &headers));
    let Some(user) = user else {
        return (StatusCode::UNAUTHORIZED, "authentication required").into_response();
    };
    let id = req.get("id").cloned().unwrap_or(serde_json::Value::Null);
    let method = req.get("method").and_then(|v| v.as_str()).unwrap_or("");
    let result: serde_json::Value = match method {
        "initialize" => {
            serde_json::json!({"protocolVersion":"2024-11-05","capabilities":{"tools":{}},"serverInfo":{"name":"weld","version":"0.1.0"}})
        }
        "ping" => serde_json::json!({}),
        "tools/list" => serde_json::json!({"tools": mcp_tool_list()}),
        "tools/call" => {
            let params = req.get("params").cloned().unwrap_or(serde_json::json!({}));
            let name = params["name"].as_str().unwrap_or_default();
            let args = params
                .get("arguments")
                .cloned()
                .unwrap_or(serde_json::json!({}));
            let output = execute_ai_tool(&s, user.id, name, &args);
            serde_json::json!({"content":[{"type":"text","text":output}]})
        }
        _ => serde_json::json!({"error": format!("unknown method {method}")}),
    };
    axum::Json(serde_json::json!({"jsonrpc":"2.0","id":id,"result":result})).into_response()
}

fn mcp_tool_list() -> serde_json::Value {
    let defs = ai_tool_definitions();
    let arr = defs.as_array().cloned().unwrap_or_default();
    serde_json::Value::Array(
        arr.iter()
            .map(|d| {
                let f = &d["function"];
                serde_json::json!({"name": f["name"], "description": f["description"], "inputSchema": f["parameters"]})
            })
            .collect(),
    )
}

// REST JSON API (used by tod and third-party clients)

fn api_auth(s: &AppState, headers: &HeaderMap) -> Option<weld_db::User> {
    current_user(s, headers).or_else(|| basic_auth_user(s, headers))
}

async fn api_projects(State(s): State<AppState>, headers: HeaderMap) -> Response {
    if api_auth(&s, &headers).is_none() {
        return (StatusCode::UNAUTHORIZED, "authentication required").into_response();
    }
    let projects = {
        let db = s.db.lock().unwrap();
        db.list_projects().unwrap_or_default()
    };
    axum::Json(serde_json::json!(projects
        .iter()
        .map(|p| serde_json::json!({"id": p.id, "path": p.path, "description": p.description}))
        .collect::<Vec<_>>()))
    .into_response()
}

#[derive(Deserialize)]
struct ApiIssueCreate {
    project: String,
    title: String,
    body: Option<String>,
    labels: Option<String>,
}

async fn api_issue_create(
    State(s): State<AppState>,
    headers: HeaderMap,
    axum::Json(f): axum::Json<ApiIssueCreate>,
) -> Response {
    let Some(user) = api_auth(&s, &headers) else {
        return (StatusCode::UNAUTHORIZED, "authentication required").into_response();
    };
    let p = match lookup_project(&s, &f.project) {
        Ok(p) => p,
        Err(e) => return (StatusCode::NOT_FOUND, e).into_response(),
    };
    let created = {
        let db = s.db.lock().unwrap();
        db.create_issue(
            p.id,
            &f.title,
            f.body.as_deref().unwrap_or(""),
            f.labels.as_deref().unwrap_or(""),
            user.id,
        )
    };
    match created {
        Ok(i) => {
            axum::Json(serde_json::json!({"number": i.number, "title": i.title, "state": i.state}))
                .into_response()
        }
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e).into_response(),
    }
}

async fn api_builds(
    State(s): State<AppState>,
    headers: HeaderMap,
    Query(qp): Query<PackParam>,
) -> Response {
    if api_auth(&s, &headers).is_none() {
        return (StatusCode::UNAUTHORIZED, "authentication required").into_response();
    }
    let project_id = match &qp.name {
        Some(n) => {
            let db = s.db.lock().unwrap();
            match db.project_by_path(n).ok().flatten() {
                Some(p) => Some(p.id),
                None => return json_err(StatusCode::NOT_FOUND, "project not found"),
            }
        }
        None => None,
    };
    let builds = {
        let db = s.db.lock().unwrap();
        db.list_builds(project_id, None).unwrap_or_default()
    };
    axum::Json(serde_json::json!(builds
        .iter()
        .map(build_json)
        .collect::<Vec<_>>()))
    .into_response()
}

#[derive(Deserialize)]
struct ApiBuildRun {
    project: String,
    job_name: String,
    branch: Option<String>,
    executor: Option<String>,
}

async fn api_build_run(
    State(s): State<AppState>,
    headers: HeaderMap,
    axum::Json(f): axum::Json<ApiBuildRun>,
) -> Response {
    if api_auth(&s, &headers).is_none() {
        return (StatusCode::UNAUTHORIZED, "authentication required").into_response();
    }
    let p = match lookup_project(&s, &f.project) {
        Ok(p) => p,
        Err(e) => return (StatusCode::NOT_FOUND, e).into_response(),
    };
    let branch = f.branch.clone().unwrap_or_else(|| "main".into());
    let executor = f.executor.clone().unwrap_or_else(|| "server-shell".into());
    let bare = weld_git::bare_path(&s.data_dir, p.id);
    let oid = weld_git::head_oid(&bare);
    let spec_text = weld_git::show_file(&bare, "HEAD", ".onedev-buildspec.yml").unwrap_or_default();
    let combos: Vec<std::collections::BTreeMap<String, String>> =
        weld_ci::parse_buildspec(&spec_text)
            .ok()
            .and_then(|spec| weld_ci::job_named(&spec, &f.job_name).map(weld_ci::expand_matrix))
            .unwrap_or_else(|| vec![std::collections::BTreeMap::new()]);
    let mut first: Option<weld_db::Build> = None;
    for combo in &combos {
        let params = format_build_params(combo);
        let created = {
            let db = s.db.lock().unwrap();
            db.create_build(p.id, &f.job_name, &branch, &oid, &executor, &params)
        };
        match created {
            Ok(b) => {
                if first.is_none() {
                    first = Some(b.clone());
                }
                if executor != "agent" {
                    spawn_server_build(s.clone(), b);
                }
            }
            Err(e) => return (StatusCode::INTERNAL_SERVER_ERROR, e).into_response(),
        }
    }
    match first {
        Some(b) => axum::Json(
            serde_json::json!({"build_id": b.id, "number": b.number, "status": b.status, "builds_created": combos.len()}),
        )
        .into_response(),
        None => (StatusCode::INTERNAL_SERVER_ERROR, "no builds created").into_response(),
    }
}

// ---- Cluster, storage, dashboards, audit (integrated features) ----

#[derive(Deserialize)]
struct HeartbeatForm {
    name: String,
}

async fn cluster_heartbeat(
    State(s): State<AppState>,
    axum::Json(f): axum::Json<HeartbeatForm>,
) -> Response {
    let name = if f.name.trim().is_empty() {
        "unnamed".to_string()
    } else {
        f.name.trim().to_string()
    };
    match s.db.lock().unwrap().cluster_heartbeat(&name) {
        Ok(()) => axum::Json(serde_json::json!({"ok": true})).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e).into_response(),
    }
}

async fn cluster_page(State(s): State<AppState>, headers: HeaderMap) -> Html<String> {
    let user = current_user(&s, &headers);
    let nodes = {
        let db = s.db.lock().unwrap();
        db.cluster_nodes().unwrap_or_default()
    };
    let leader = nodes
        .first()
        .map(|n| n.0.clone())
        .unwrap_or_else(|| "(none)".into());
    let rows: String = nodes
        .iter()
        .map(|(n, seen)| {
            format!(
                "<tr><td>{}</td><td>{}</td></tr>",
                weld_web::esc(n),
                weld_web::esc(seen)
            )
        })
        .collect();
    Html(weld_web::page("Cluster", user.as_ref().map(|u| u.name.as_str()),
        &format!("<div class='card'><h1>Cluster</h1><p>Leader (first registered): <b>{}</b></p><p class='muted'>Nodes heartbeat via <code>POST /cluster/heartbeat</code>. Full proxy routing/replication is a follow-up (see docs/spec/features.md).</p><table><tbody>{rows}</tbody></table></div>", weld_web::esc(&leader))))
}

fn dir_size(path: &std::path::Path) -> u64 {
    let mut total = 0u64;
    if let Ok(entries) = std::fs::read_dir(path) {
        for e in entries.flatten() {
            let p = e.path();
            if p.is_dir() {
                total += dir_size(&p);
            } else if let Ok(m) = e.metadata() {
                total += m.len();
            }
        }
    }
    total
}

async fn storage_page(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path(name): Path<String>,
) -> Response {
    let user = current_user(&s, &headers);
    let p = match lookup_project(&s, &name) {
        Ok(p) => p,
        Err(e) => return err_page(&s, &headers, &e).into_response(),
    };
    let root = s
        .data_dir
        .join("site")
        .join("projects")
        .join(p.id.to_string());
    let size = dir_size(&root);
    let quota = {
        let db = s.db.lock().unwrap();
        db.project_quota(p.id).unwrap_or(0)
    };
    let body = format!(
        "<div class='card'><h1>Storage — {}</h1><p>Used: {} bytes · quota: {}</p>\
<form method='post' action='/projects/{}/~storage/quota'><input name='quota_bytes' type='number' value='{}'><button>Set quota (0 = unlimited)</button></form>\
<form method='post' action='/projects/{}/~storage/cleanup'><button>Clean failed-build artifacts</button></form>\
<p><a href='/projects/{}/~packages'>Packages</a> · <a href='/projects/{}/~builds'>Builds</a></p></div>",
        weld_web::esc(&p.path),
        size,
        if quota == 0 { "unlimited".to_string() } else { quota.to_string() },
        weld_web::esc(&p.path),
        quota,
        weld_web::esc(&p.path),
        weld_web::esc(&p.path),
        weld_web::esc(&p.path)
    );
    Html(weld_web::page(
        "Storage",
        user.as_ref().map(|u| u.name.as_str()),
        &body,
    ))
    .into_response()
}

#[derive(Deserialize)]
struct QuotaForm {
    quota_bytes: i64,
}

async fn storage_quota(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path(name): Path<String>,
    Form(f): Form<QuotaForm>,
) -> Response {
    if current_user(&s, &headers).is_none() {
        return Redirect::to("/login").into_response();
    }
    match lookup_project(&s, &name) {
        Ok(p) => {
            let _ =
                s.db.lock()
                    .unwrap()
                    .set_project_quota(p.id, f.quota_bytes.max(0));
            Redirect::to(&format!("/projects/{}/~storage", p.path)).into_response()
        }
        Err(e) => err_page(&s, &headers, &e).into_response(),
    }
}

async fn storage_cleanup(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path(name): Path<String>,
) -> Response {
    let user = match current_user(&s, &headers) {
        Some(u) => u,
        None => return Redirect::to("/login").into_response(),
    };
    let p = match lookup_project(&s, &name) {
        Ok(p) => p,
        Err(e) => return err_page(&s, &headers, &e).into_response(),
    };
    let failed: Vec<i64> = {
        let db = s.db.lock().unwrap();
        db.list_builds(Some(p.id), None)
            .unwrap_or_default()
            .into_iter()
            .filter(|b| b.status == "failed" || b.status == "cancelled")
            .map(|b| b.id)
            .collect()
    };
    let mut freed = 0u64;
    for id in &failed {
        let dir = s
            .data_dir
            .join("site")
            .join("projects")
            .join(p.id.to_string())
            .join("builds")
            .join(format!("{id}-artifacts"));
        freed += dir_size(&dir);
        let _ = std::fs::remove_dir_all(&dir);
    }
    let _ = s.db.lock().unwrap().audit(
        Some(user.id),
        "storage.cleanup",
        &format!("{} ({} bytes)", p.path, freed),
    );
    Redirect::to(&format!("/projects/{}/~storage", p.path)).into_response()
}

fn gadget_html(s: &AppState, gadget: &str) -> String {
    let db = s.db.lock().unwrap();
    match gadget.trim() {
        "open-issues" => format!(
            "<div class='card'><h3>Open issues</h3><p>{}</p></div>",
            db.list_issues(None)
                .map(|v| v.iter().filter(|i| i.state != "Closed").count())
                .unwrap_or(0)
        ),
        "open-pulls" => format!(
            "<div class='card'><h3>Open pull requests</h3><p>{}</p></div>",
            db.list_pulls(None)
                .map(|v| v.iter().filter(|p| p.state == "open").count())
                .unwrap_or(0)
        ),
        "builds" => {
            let builds = db.list_builds(None, None).unwrap_or_default();
            let total = builds.len();
            let ok = builds.iter().filter(|b| b.status == "success").count();
            format!("<div class='card'><h3>Builds</h3><p>{ok}/{total} successful</p></div>")
        }
        "projects" => format!(
            "<div class='card'><h3>Projects</h3><p>{}</p></div>",
            db.list_projects().map(|v| v.len()).unwrap_or(0)
        ),
        other if !other.is_empty() => format!(
            "<div class='card'><h3>{}</h3><p class='muted'>unknown gadget</p></div>",
            weld_web::esc(other)
        ),
        _ => String::new(),
    }
}

async fn dashboards_page(State(s): State<AppState>, headers: HeaderMap) -> Response {
    let user = current_user(&s, &headers);
    let mut body = String::from("<div class='card'><h1>Dashboard</h1>");
    for g in ["projects", "open-issues", "open-pulls", "builds"] {
        body.push_str(&gadget_html(&s, g));
    }
    body.push_str("</div>");
    if let Some(u) = &user {
        let custom = {
            let db = s.db.lock().unwrap();
            db.list_dashboards(u.id).unwrap_or_default()
        };
        for d in &custom {
            body.push_str(&format!(
                "<div class='card'><h2>{}</h2><p class='muted'>gadgets: {}</p>",
                weld_web::esc(&d.name),
                weld_web::esc(&d.gadgets)
            ));
            for g in d.gadgets.split(',') {
                body.push_str(&gadget_html(&s, g));
            }
            body.push_str("</div>");
        }
        body.push_str(
            "<div class='card'><h2>New custom dashboard</h2><form method='post' action='/~dashboards'>\
<div class='row'><label>Name</label><input name='name' required></div>\
<div class='row'><label>Gadgets (comma list: projects,open-issues,open-pulls,builds)</label><input name='gadgets'></div>\
<button>Create dashboard</button></form></div>",
        );
    }
    Html(weld_web::page(
        "Dashboards",
        user.as_ref().map(|u| u.name.as_str()),
        &body,
    ))
    .into_response()
}

#[derive(Deserialize)]
struct DashboardForm {
    name: String,
    gadgets: String,
}

async fn dashboard_create(
    State(s): State<AppState>,
    headers: HeaderMap,
    Form(f): Form<DashboardForm>,
) -> Response {
    let user = match current_user(&s, &headers) {
        Some(u) => u,
        None => return Redirect::to("/login").into_response(),
    };
    let _ =
        s.db.lock()
            .unwrap()
            .create_dashboard(user.id, f.name.trim(), &f.gadgets);
    Redirect::to("/~dashboards").into_response()
}

async fn audit_page(State(s): State<AppState>, headers: HeaderMap) -> Html<String> {
    let user = current_user(&s, &headers);
    let rows_data = {
        let db = s.db.lock().unwrap();
        db.audit_log().unwrap_or_default()
    };
    let rows: String = rows_data
        .iter()
        .map(|e| {
            format!(
                "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
                e.created_at,
                e.user_id
                    .map(|v| v.to_string())
                    .unwrap_or_else(|| "-".into()),
                weld_web::esc(&e.action),
                weld_web::esc(&e.target)
            )
        })
        .collect();
    Html(weld_web::page(
        "Audit",
        user.as_ref().map(|u| u.name.as_str()),
        &format!("<div class='card'><h1>Audit log</h1><table><tbody>{rows}</tbody></table></div>"),
    ))
}

fn hook_secret() -> String {
    std::env::var("WELD_HOOK_SECRET").unwrap_or_default()
}

/// Install post-receive + pre-receive hooks into a bare repo.
/// post-receive notifies `/internal/push` (CI triggers);
/// pre-receive enforces branch protection rules from `weld-protection.conf`.
fn write_hook_files(data_dir: &std::path::Path, port: u16, project_id: i64) {
    let bare = weld_git::bare_path(data_dir, project_id);
    let hooks = bare.join("hooks");
    if std::fs::create_dir_all(&hooks).is_err() {
        return;
    }
    let conf = format!(
        "WELD_PORT={port}\nWELD_PROJECT_ID={project_id}\nWELD_HOOK_SECRET={}\n",
        hook_secret()
    );
    let _ = std::fs::write(bare.join("weld-hook.conf"), conf);
    let post_receive = r#"#!/bin/sh
CONF="$(dirname "$0")/../weld-hook.conf"
. "$CONF" 2>/dev/null || exit 0
[ -n "$WELD_HOOK_SECRET" ] || exit 0
while read -r old new ref; do
  curl -s -m 5 -H "X-Weld-Hook-Secret: $WELD_HOOK_SECRET" -H "Content-Type: application/json" \
    -d "{\"project_id\":$WELD_PROJECT_ID,\"ref\":\"$ref\",\"new\":\"$new\"}" \
    "http://127.0.0.1:$WELD_PORT/internal/push" >/dev/null 2>&1 || true
done
exit 0
"#;
    let pre_receive = r#"#!/bin/sh
CONF="$(dirname "$0")/../weld-protection.conf"
[ -f "$CONF" ] || exit 0
# weld-protection.conf lines: <branch-pattern-glob> <forbid-force-push:0|1>
while read -r old new ref; do
  branch=$(printf '%s' "$ref" | sed 's|^refs/heads/||')
  [ "$branch" = "$ref" ] && continue
  while read -r pat forbid; do
    case "$pat" in (''|'#'*) continue;; esac
    case "$branch" in $pat)
      if [ "$forbid" = "1" ] && [ "$old" != "0000000000000000000000000000000000000000" ]; then
        if ! git merge-base --is-ancestor "$old" "$new" 2>/dev/null; then
          echo "weld: force-push to protected branch '$branch' rejected" >&2
          exit 1
        fi
      fi
      ;;
    esac
  done < "$CONF"
done
exit 0
"#;
    for (name, script) in [("post-receive", post_receive), ("pre-receive", pre_receive)] {
        let path = hooks.join(name);
        if std::fs::write(&path, script).is_ok() {
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755));
            }
        }
    }
}

#[derive(Deserialize)]
struct PushHook {
    project_id: i64,
    #[serde(rename = "ref")]
    ref_name: String,
    new: String,
}

async fn internal_push(
    State(s): State<AppState>,
    headers: HeaderMap,
    axum::Json(f): axum::Json<PushHook>,
) -> Response {
    let secret = hook_secret();
    if secret.is_empty() {
        return (
            StatusCode::FORBIDDEN,
            "push triggers disabled (no WELD_HOOK_SECRET)",
        )
            .into_response();
    }
    let given = headers
        .get("x-weld-hook-secret")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    if given != secret {
        return (StatusCode::UNAUTHORIZED, "bad hook secret").into_response();
    }
    let Some(branch) = f.ref_name.strip_prefix("refs/heads/") else {
        return axum::Json(serde_json::json!({"triggered": 0})).into_response();
    };
    let project = {
        let db = s.db.lock().unwrap();
        db.list_projects()
            .unwrap_or_default()
            .into_iter()
            .find(|p| p.id == f.project_id)
    };
    let Some(p) = project else {
        return (StatusCode::NOT_FOUND, "project not found").into_response();
    };
    let mut triggered = enqueue_triggered(&s, &p, branch, &f.new, TriggerKind::Push);
    // PR update triggers: open PRs whose source branch was pushed.
    let has_open_pr = {
        let db = s.db.lock().unwrap();
        db.list_pulls(Some(p.id))
            .unwrap_or_default()
            .iter()
            .any(|pr| pr.state == "open" && pr.source_branch == branch)
    };
    if has_open_pr {
        triggered += enqueue_triggered(&s, &p, branch, &f.new, TriggerKind::PullUpdated);
    }
    fire_webhooks(
        s.clone(),
        p.id,
        "push",
        serde_json::json!({"project": p.path, "branch": branch, "ref": f.ref_name, "new": f.new}),
    );
    axum::Json(serde_json::json!({"triggered": triggered})).into_response()
}

fn pattern_matches(pattern: &str, branch: &str) -> bool {
    if pattern == "*" {
        return true;
    }
    if let Some(prefix) = pattern.strip_suffix('*') {
        return branch.starts_with(prefix);
    }
    pattern == branch
}

fn write_protection_conf(db: &Db, data_dir: &std::path::Path, project_id: i64) {
    let rules = db.list_protection(project_id).unwrap_or_default();
    let content: String = rules
        .iter()
        .map(|r| {
            format!(
                "{} {}\n",
                r.pattern,
                if r.forbid_force_push { 1 } else { 0 }
            )
        })
        .collect();
    let bare = weld_git::bare_path(data_dir, project_id);
    let _ = std::fs::write(bare.join("weld-protection.conf"), content);
}

#[derive(Deserialize)]
struct ProtectionForm {
    pattern: String,
    forbid_force_push: String,
    required_approvals: i64,
}

async fn protection_page(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path(name): Path<String>,
) -> Response {
    let user = current_user(&s, &headers);
    let p = match lookup_project(&s, &name) {
        Ok(p) => p,
        Err(e) => return err_page(&s, &headers, &e).into_response(),
    };
    let rules = {
        let db = s.db.lock().unwrap();
        db.list_protection(p.id).unwrap_or_default()
    };
    let rows: String = rules
        .iter()
        .map(|r| format!(
            "<tr><td>{}</td><td>{}</td><td>{}</td><td><form method='post' action='/projects/{}/~settings/protection/{}/delete'><button class='ghost'>Delete</button></form></td></tr>",
            weld_web::esc(&r.pattern),
            if r.forbid_force_push { "yes" } else { "no" },
            r.required_approvals,
            weld_web::esc(&p.path),
            r.id
        ))
        .collect();
    let body = format!(
        "<div class='card'><h1>Branch protection — {}</h1>\
<p class='muted'>Force-push rejection is enforced by the pre-receive hook; required approvals gate PR merges.</p>\
<form method='post' action='/projects/{}/~settings/protection'>\
<div class='row'><label>Pattern (e.g. main, release/*, *)</label><input name='pattern' required></div>\
<div class='row'><label>Forbid force-push</label><select name='forbid_force_push'><option value='1'>yes</option><option value='0'>no</option></select></div>\
<div class='row'><label>Required approvals</label><input name='required_approvals' type='number' value='0' min='0'></div>\
<button>Save rule</button></form>\
<table><thead><tr><th>Pattern</th><th>Forbid force-push</th><th>Required approvals</th><th></th></tr></thead><tbody>{rows}</tbody></table></div>",
        weld_web::esc(&p.path),
        weld_web::esc(&p.path)
    );
    Html(weld_web::page(
        "Branch protection",
        user.as_ref().map(|u| u.name.as_str()),
        &body,
    ))
    .into_response()
}

async fn protection_create(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path(name): Path<String>,
    Form(f): Form<ProtectionForm>,
) -> Response {
    if current_user(&s, &headers).is_none() {
        return Redirect::to("/login").into_response();
    }
    let p = match lookup_project(&s, &name) {
        Ok(p) => p,
        Err(e) => return err_page(&s, &headers, &e).into_response(),
    };
    {
        let db = s.db.lock().unwrap();
        let _ = db.set_protection(
            p.id,
            f.pattern.trim(),
            f.forbid_force_push == "1",
            f.required_approvals,
        );
        write_protection_conf(&db, &s.data_dir, p.id);
    }
    Redirect::to(&format!("/projects/{}/~settings/protection", p.path)).into_response()
}

async fn protection_delete(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path((name, id)): Path<(String, i64)>,
) -> Response {
    if current_user(&s, &headers).is_none() {
        return Redirect::to("/login").into_response();
    }
    let p = match lookup_project(&s, &name) {
        Ok(p) => p,
        Err(e) => return err_page(&s, &headers, &e).into_response(),
    };
    {
        let db = s.db.lock().unwrap();
        let _ = db.delete_protection(id);
        write_protection_conf(&db, &s.data_dir, p.id);
    }
    Redirect::to(&format!("/projects/{}/~settings/protection", p.path)).into_response()
}

fn wiki_slug(name: &str) -> Result<String, String> {
    let slug: String = name
        .trim()
        .chars()
        .map(|c| if c == ' ' { '-' } else { c })
        .collect();
    if slug.is_empty()
        || slug.contains("..")
        || slug.contains('/')
        || !slug
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
    {
        return Err("invalid wiki page name (letters, digits, -, _, .; no slashes)".into());
    }
    Ok(slug)
}

fn render_markdown(md: &str) -> String {
    let mut html = String::new();
    let parser = pulldown_cmark::Parser::new_ext(md, pulldown_cmark::Options::all());
    pulldown_cmark::html::push_html(&mut html, parser);
    ammonia::clean(&html)
}

async fn wiki_list(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path(name): Path<String>,
) -> Response {
    let user = current_user(&s, &headers);
    let p = match lookup_project(&s, &name) {
        Ok(p) => p,
        Err(e) => return err_page(&s, &headers, &e).into_response(),
    };
    let bare = weld_git::bare_path(&s.data_dir, p.id);
    let entries = weld_git::ls_tree(&bare, "HEAD", "wiki").unwrap_or_default();
    let mut items = String::new();
    for e in &entries {
        if let Some(page) = e.name.strip_suffix(".md") {
            items.push_str(&format!(
                "<li><a href='/projects/{}/~wiki/{}'>{}</a></li>",
                weld_web::esc(&p.path),
                weld_web::esc(page),
                weld_web::esc(page)
            ));
        }
    }
    if items.is_empty() {
        items = "<li class='muted'>No wiki pages yet.</li>".into();
    }
    let body = format!(
        "<div class='card'><h1>Wiki — {}</h1><ul>{items}</ul>\
<form method='post' action='/projects/{}/~wiki'>\
<div class='row'><label>New page name</label><input name='page' required></div>\
<div class='row'><label>Content (Markdown)</label><textarea name='content' rows='8'></textarea></div>\
<button>Create page</button></form></div>",
        weld_web::esc(&p.path),
        weld_web::esc(&p.path)
    );
    Html(weld_web::page(
        "Wiki",
        user.as_ref().map(|u| u.name.as_str()),
        &body,
    ))
    .into_response()
}

async fn wiki_page(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path((name, page)): Path<(String, String)>,
) -> Response {
    let user = current_user(&s, &headers);
    let p = match lookup_project(&s, &name) {
        Ok(p) => p,
        Err(e) => return err_page(&s, &headers, &e).into_response(),
    };
    let slug = match wiki_slug(&page) {
        Ok(v) => v,
        Err(e) => return err_page(&s, &headers, &e).into_response(),
    };
    let bare = weld_git::bare_path(&s.data_dir, p.id);
    let content =
        weld_git::show_file(&bare, "HEAD", &format!("wiki/{slug}.md")).unwrap_or_default();
    let html = render_markdown(&content);
    let body = format!(
        "<div class='card'><h1>{}</h1><p><a href='/projects/{}/~wiki'>Wiki index</a></p><div>{html}</div>\
<h2>Edit</h2><form method='post' action='/projects/{}/~wiki/{}'>\
<div class='row'><textarea name='content' rows='10'>{}</textarea></div>\
<button>Save page</button></form></div>",
        weld_web::esc(&slug),
        weld_web::esc(&p.path),
        weld_web::esc(&p.path),
        weld_web::esc(&slug),
        weld_web::esc(&content)
    );
    Html(weld_web::page(
        "Wiki",
        user.as_ref().map(|u| u.name.as_str()),
        &body,
    ))
    .into_response()
}

#[derive(Deserialize)]
struct WikiForm {
    page: Option<String>,
    content: String,
}

async fn wiki_save(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path((name, page)): Path<(String, String)>,
    Form(f): Form<WikiForm>,
) -> Response {
    wiki_save_common(s, headers, name, Some(page), f).await
}

async fn wiki_create(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path(name): Path<String>,
    Form(f): Form<WikiForm>,
) -> Response {
    wiki_save_common(s, headers, name, None, f).await
}

async fn wiki_save_common(
    s: AppState,
    headers: HeaderMap,
    name: String,
    page_from_path: Option<String>,
    f: WikiForm,
) -> Response {
    let user = match current_user(&s, &headers) {
        Some(u) => u,
        None => return Redirect::to("/login").into_response(),
    };
    let p = match lookup_project(&s, &name) {
        Ok(p) => p,
        Err(e) => return err_page(&s, &headers, &e).into_response(),
    };
    let raw_name = page_from_path
        .clone()
        .or_else(|| f.page.clone())
        .unwrap_or_default();
    let slug = match wiki_slug(&raw_name) {
        Ok(v) => v,
        Err(e) => return err_page(&s, &headers, &e).into_response(),
    };
    let bare = weld_git::bare_path(&s.data_dir, p.id);
    match weld_git::commit_file(
        &bare,
        &format!("wiki/{slug}.md"),
        &f.content,
        &format!("wiki: update {slug}"),
        &user.name,
        &user.email,
    ) {
        Ok(()) => Redirect::to(&format!("/projects/{}/~wiki/{}", p.path, slug)).into_response(),
        Err(e) => err_page(&s, &headers, &e).into_response(),
    }
}

async fn maven_handler(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path((name, path)): Path<(String, String)>,
    mut req: Request<Body>,
) -> Response {
    let p = match lookup_project(&s, &name) {
        Ok(p) => p,
        Err(_) => return (StatusCode::NOT_FOUND, "project not found").into_response(),
    };
    let method = req.method().clone();
    if method == axum::http::Method::PUT {
        if current_user(&s, &headers).is_none() && basic_auth_user(&s, &headers).is_none() {
            return (StatusCode::UNAUTHORIZED, "authentication required").into_response();
        }
        let body: Bytes = axum::body::to_bytes(std::mem::take(req.body_mut()), 512 * 1024 * 1024)
            .await
            .unwrap_or_default();
        let segments: Vec<&str> = path.split('/').collect();
        let (pack_name, version) = if segments.len() >= 3 {
            (
                segments[..segments.len() - 2].join("/"),
                segments[segments.len() - 2].to_string(),
            )
        } else {
            (path.clone(), String::new())
        };
        return match store_pack(&s, p.id, "maven", &pack_name, &version, &path, &body) {
            Ok(_) => StatusCode::OK.into_response(),
            Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e).into_response(),
        };
    }
    // GET
    if path.ends_with("maven-metadata.xml") {
        let artifact_dir = path
            .strip_suffix("/maven-metadata.xml")
            .unwrap_or("")
            .to_string();
        let packs = {
            let db = s.db.lock().unwrap();
            db.list_packs(Some(p.id), Some("maven"), None)
                .unwrap_or_default()
        };
        let mut versions: Vec<String> = Vec::new();
        for pk in packs
            .iter()
            .filter(|pk| pk.filename.starts_with(&format!("{artifact_dir}/")))
        {
            if !versions.contains(&pk.version) && !pk.version.is_empty() {
                versions.push(pk.version.clone());
            }
        }
        versions.sort();
        if versions.is_empty() {
            return (StatusCode::NOT_FOUND, "no maven metadata").into_response();
        }
        let segs: Vec<&str> = artifact_dir.split('/').collect();
        let artifact_id = segs.last().cloned().unwrap_or("");
        let group_id = segs[..segs.len().saturating_sub(1)].join(".");
        let versions_xml: String = versions
            .iter()
            .map(|v| format!("<version>{}</version>", weld_web::esc(v)))
            .collect();
        let xml = format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<metadata><groupId>{}</groupId><artifactId>{}</artifactId><versioning><versions>{}</versions><lastUpdated>20261219000000</lastUpdated></versioning></metadata>",
            weld_web::esc(&group_id),
            weld_web::esc(artifact_id),
            versions_xml
        );
        return ([(header::CONTENT_TYPE, "application/xml")], xml).into_response();
    }
    // Checksum sidecars generated from the stored file.
    for (suffix, is_sha1) in [(".sha1", true), (".md5", false)] {
        if let Some(base) = path.strip_suffix(suffix) {
            let pack = {
                let db = s.db.lock().unwrap();
                db.pack_by_filename(p.id, base).ok().flatten()
            };
            let Some(pack) = pack else {
                return (StatusCode::NOT_FOUND, "file not found").into_response();
            };
            let Ok(bytes) = std::fs::read(blob_path(&s.data_dir, p.id, &pack.blob_sha256)) else {
                return (StatusCode::INTERNAL_SERVER_ERROR, "blob missing").into_response();
            };
            let digest = if is_sha1 {
                use sha1::Digest as _;
                let mut h = sha1::Sha1::new();
                h.update(&bytes);
                h.finalize()
                    .iter()
                    .map(|b| format!("{b:02x}"))
                    .collect::<String>()
            } else {
                use md5::Digest as _;
                let mut h = md5::Md5::new();
                h.update(&bytes);
                h.finalize()
                    .iter()
                    .map(|b| format!("{b:02x}"))
                    .collect::<String>()
            };
            return ([(header::CONTENT_TYPE, "text/plain")], digest).into_response();
        }
    }
    let pack = {
        let db = s.db.lock().unwrap();
        db.pack_by_filename(p.id, &path).ok().flatten()
    };
    let Some(pack) = pack else {
        return (StatusCode::NOT_FOUND, "artifact not found").into_response();
    };
    match std::fs::read(blob_path(&s.data_dir, p.id, &pack.blob_sha256)) {
        Ok(bytes) => (
            [(header::CONTENT_TYPE, "application/octet-stream")],
            Bytes::from(bytes),
        )
            .into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

fn b64_encode_std(data: &[u8]) -> String {
    const B64: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in data.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        out.push(B64[(b[0] >> 2) as usize] as char);
        out.push(B64[(((b[0] & 3) << 4) | (b[1] >> 4)) as usize] as char);
        out.push(if chunk.len() > 1 {
            B64[(((b[1] & 15) << 2) | (b[2] >> 6)) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            B64[(b[2] & 63) as usize] as char
        } else {
            '='
        });
    }
    out
}

fn ssh_fingerprint(openssh_line: &str) -> String {
    let mut parts = openssh_line.split_whitespace();
    let _algo = parts.next();
    let Some(blob) = parts.next() else {
        return String::new();
    };
    let Some(bytes) = b64_decode(blob) else {
        return String::new();
    };
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    h.update(&bytes);
    let digest: Vec<u8> = h.finalize().to_vec();
    format!("SHA256:{}", b64_encode_std(&digest).trim_end_matches('='))
}

async fn profile_page(State(s): State<AppState>, headers: HeaderMap) -> Response {
    let user = match current_user(&s, &headers) {
        Some(u) => u,
        None => return Redirect::to("/login").into_response(),
    };
    let keys = {
        let db = s.db.lock().unwrap();
        db.list_ssh_keys(user.id).unwrap_or_default()
    };
    let rows: String = keys
        .iter()
        .map(|k| format!(
            "<tr><td>{}</td><td><code>{}</code></td><td><code>{}</code></td><td><form method='post' action='/~profile/ssh-keys/{}/delete'><button class='ghost'>Delete</button></form></td></tr>",
            weld_web::esc(&k.label),
            weld_web::esc(&k.fingerprint),
            weld_web::esc(&k.public_key.chars().take(60).collect::<String>()),
            k.id
        ))
        .collect();
    let mut body = format!(
        "<div class='card'><h1>Profile — {}</h1><p class='muted'>{}</p>\
<h2>SSH keys</h2><p>Git over SSH: <code>ssh://git@&lt;host&gt;:6611/&lt;project&gt;.git</code> (clone/push with a key registered here).</p>\
<form method='post' action='/~profile/ssh-keys'>\
<div class='row'><label>Label</label><input name='label'></div>\
<div class='row'><label>Public key (OpenSSH format)</label><textarea name='public_key' rows='3' required placeholder='ssh-ed25519 AAAA... you@host'></textarea></div>\
<button>Add SSH key</button></form>\
<table><thead><tr><th>Label</th><th>Fingerprint</th><th>Key</th><th></th></tr></thead><tbody>{rows}</tbody></table></div>",
        weld_web::esc(&user.name),
        weld_web::esc(&user.email)
    );
    // Access tokens
    let tokens = {
        let db = s.db.lock().unwrap();
        db.list_access_tokens(user.id).unwrap_or_default()
    };
    let token_rows: String = tokens
        .iter()
        .map(|t| format!(
            "<tr><td>{}</td><td>{}</td><td><form method='post' action='/~profile/tokens/{}/delete'><button class='ghost'>Revoke</button></form></td></tr>",
            weld_web::esc(&t.name),
            weld_web::esc(&t.created_at),
            t.id
        ))
        .collect();
    body.push_str(&format!(
        "<div class='card'><h2>Access tokens</h2>\
<form method='post' action='/~profile/tokens'><input name='name' placeholder='token name' required> <button>Create token</button></form>\
<table><thead><tr><th>Name</th><th>Created</th><th></th></tr></thead><tbody>{token_rows}</tbody></table></div>"
    ));
    // Two-factor authentication
    if user.totp_enabled {
        body.push_str(
            "<div class='card'><h2>Two-factor authentication</h2><p>Enabled.</p>\
<form method='post' action='/~profile/totp/disable'><div class='row'><label>Authenticator code to disable</label><input name='code' required></div><button>Disable 2FA</button></form></div>",
        );
    } else {
        body.push_str(
            "<div class='card'><h2>Two-factor authentication</h2><p>Not enabled.</p>\
<form method='post' action='/~profile/totp/setup'><button>Set up 2FA</button></form></div>",
        );
    }
    // GPG keys
    let gpg_keys = {
        let db = s.db.lock().unwrap();
        db.list_gpg_keys(user.id).unwrap_or_default()
    };
    let gpg_rows: String = gpg_keys
        .iter()
        .map(|k| format!(
            "<tr><td>{}</td><td><code>{}</code></td><td><form method='post' action='/~profile/gpg/{}/delete'><button class='ghost'>Delete</button></form></td></tr>",
            weld_web::esc(&k.label),
            weld_web::esc(&k.fingerprint),
            k.id
        ))
        .collect();
    body.push_str(&format!(
        "<div class='card'><h2>GPG keys</h2><p class='muted'>Used to verify your signed commits.</p>\
<form method='post' action='/~profile/gpg'>\
<div class='row'><label>Label</label><input name='label'></div>\
<div class='row'><label>Public key (armored)</label><textarea name='public_key' rows='6' required></textarea></div>\
<button>Add GPG key</button></form>\
<table><thead><tr><th>Label</th><th>Fingerprint</th><th></th></tr></thead><tbody>{gpg_rows}</tbody></table></div>"
    ));
    Html(weld_web::page("Profile", Some(&user.name), &body)).into_response()
}

#[derive(Deserialize)]
struct SshKeyForm {
    label: String,
    public_key: String,
}

async fn ssh_key_add(
    State(s): State<AppState>,
    headers: HeaderMap,
    Form(f): Form<SshKeyForm>,
) -> Response {
    let user = match current_user(&s, &headers) {
        Some(u) => u,
        None => return Redirect::to("/login").into_response(),
    };
    let line = f.public_key.trim().to_string();
    let mut parts = line.split_whitespace();
    if parts.next().is_none() || parts.next().is_none() {
        return err_page(
            &s,
            &headers,
            "public key must look like: ssh-ed25519 AAAA... comment",
        )
        .into_response();
    }
    let fp = ssh_fingerprint(&line);
    let res = {
        let db = s.db.lock().unwrap();
        db.add_ssh_key(user.id, f.label.trim(), &line, &fp)
    };
    match res {
        Ok(_) => Redirect::to("/~profile").into_response(),
        Err(e) => err_page(&s, &headers, &e).into_response(),
    }
}

async fn ssh_key_delete(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
) -> Response {
    if current_user(&s, &headers).is_none() {
        return Redirect::to("/login").into_response();
    }
    let _ = s.db.lock().unwrap().delete_ssh_key(id);
    Redirect::to("/~profile").into_response()
}

// ---- Git over SSH (russh) ----

struct SshHandler {
    state: AppState,
    authed_user: Option<String>,
    channels: std::collections::HashMap<russh::ChannelId, russh::Channel<russh::server::Msg>>,
    stdin_slot: Option<tokio::process::ChildStdin>,
}

#[allow(clippy::manual_async_fn)]
impl russh::server::Handler for SshHandler {
    type Error = russh::Error;

    async fn auth_password(
        &mut self,
        user: &str,
        password: &str,
    ) -> Result<russh::server::Auth, Self::Error> {
        let ok = {
            let db = self.state.db.lock().unwrap();
            db.user_by_name(user)
                .ok()
                .flatten()
                .map(|u| weld_auth::verify_password(password, &u.pass_hash))
                .unwrap_or(false)
        };
        if ok {
            self.authed_user = Some(user.to_string());
            Ok(russh::server::Auth::Accept)
        } else {
            Ok(russh::server::Auth::Reject {
                proceed_with_methods: None,
                partial_success: false,
            })
        }
    }

    async fn auth_publickey(
        &mut self,
        _user: &str,
        key: russh::server::VerifiedPublicKey<'_>,
    ) -> Result<russh::server::Auth, Self::Error> {
        let openssh = key.public_key.to_openssh().unwrap_or_default();
        let found = {
            let db = self.state.db.lock().unwrap();
            db.user_by_ssh_key(&openssh).ok().flatten()
        };
        match found {
            Some(u) => {
                self.authed_user = Some(u.name);
                Ok(russh::server::Auth::Accept)
            }
            None => Ok(russh::server::Auth::Reject {
                proceed_with_methods: None,
                partial_success: false,
            }),
        }
    }

    async fn channel_open_session(
        &mut self,
        channel: russh::Channel<russh::server::Msg>,
        reply: russh::server::ChannelOpenHandle,
        _session: &mut russh::server::Session,
    ) -> Result<(), Self::Error> {
        self.channels.insert(channel.id(), channel);
        let _ = reply.accept().await;
        Ok(())
    }

    async fn exec_request(
        &mut self,
        channel: russh::ChannelId,
        data: &[u8],
        session: &mut russh::server::Session,
    ) -> Result<(), Self::Error> {
        let _ = session.channel_success(channel);
        let Some(user) = self.authed_user.clone() else {
            let _ = session.data(
                channel,
                axum::body::Bytes::from_static(b"weld: authentication required\n"),
            );
            let _ = session.exit_status_request(channel, 1);
            let _ = session.close(channel);
            return Ok(());
        };
        let cmd = String::from_utf8_lossy(data).trim().to_string();
        let Some((prog, raw_path)) = parse_git_command(&cmd) else {
            let _ = session.data(
                channel,
                axum::body::Bytes::from(
                    format!(
                        "weld: only git-upload-pack/git-receive-pack are supported (got: {cmd})\n"
                    )
                    .into_bytes(),
                ),
            );
            let _ = session.exit_status_request(channel, 1);
            let _ = session.close(channel);
            return Ok(());
        };
        let Some(project) = project_from_ssh_path(&self.state, &raw_path) else {
            let _ = session.data(
                channel,
                axum::body::Bytes::from(
                    format!("weld: project not found for path {raw_path}\n").into_bytes(),
                ),
            );
            let _ = session.exit_status_request(channel, 1);
            let _ = session.close(channel);
            return Ok(());
        };
        if prog == "git-receive-pack" {
            let _ = user; // any authenticated user may push in P2 scope (no per-project RBAC yet)
        }
        let bare = weld_git::bare_path(&self.state.data_dir, project.id);
        let mut child = match tokio::process::Command::new(prog)
            .arg(&bare)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
        {
            Ok(c) => c,
            Err(e) => {
                let _ = session.data(
                    channel,
                    axum::body::Bytes::from(format!("weld: spawn {prog}: {e}\n").into_bytes()),
                );
                let _ = session.exit_status_request(channel, 1);
                let _ = session.close(channel);
                return Ok(());
            }
        };
        let stdin = child.stdin.take().expect("stdin");
        let mut stdout = child.stdout.take().expect("stdout");
        let mut stderr = child.stderr.take().expect("stderr");
        self.stdin_slot = Some(stdin);
        let Some(chan) = self.channels.remove(&channel) else {
            return Ok(());
        };
        let (_read_half, write_half) = chan.split();
        let chan = std::sync::Arc::new(write_half);
        let chan_err = chan.clone();
        let chan_wait = chan.clone();
        let out_task = tokio::spawn(async move {
            use tokio::io::AsyncReadExt;
            let mut buf = [0u8; 8192];
            loop {
                match stdout.read(&mut buf).await {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        tracing::debug!(target: "weld::ssh", "child stdout {n} bytes");
                        let _ = chan.data_bytes(buf[..n].to_vec()).await;
                    }
                }
            }
        });
        let err_task = tokio::spawn(async move {
            use tokio::io::AsyncReadExt;
            let mut buf = [0u8; 8192];
            loop {
                match stderr.read(&mut buf).await {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        let _ = chan_err.extended_data_bytes(1, buf[..n].to_vec()).await;
                    }
                }
            }
        });
        // Waiter: once the child exits and readers drain, send exit status,
        // EOF and close through the Channel object (proper flush order).
        tokio::spawn(async move {
            let status = child.wait().await;
            tracing::debug!(target: "weld::ssh", "child finished: {status:?}");
            let _ = tokio::time::timeout(std::time::Duration::from_secs(2), out_task).await;
            let _ = tokio::time::timeout(std::time::Duration::from_secs(2), err_task).await;
            let code = status.map(|s| s.code().unwrap_or(1) as u32).unwrap_or(1);
            let _ = chan_wait.exit_status(code).await;
            let _ = chan_wait.eof().await;
            let _ = chan_wait.close().await;
        });
        Ok(())
    }

    async fn data(
        &mut self,
        channel: russh::ChannelId,
        data: &[u8],
        _session: &mut russh::server::Session,
    ) -> Result<(), Self::Error> {
        use tokio::io::AsyncWriteExt;
        if let Some(stdin) = self.stdin_for_mut(channel) {
            let _ = stdin.write_all(data).await;
        }
        Ok(())
    }

    async fn channel_eof(
        &mut self,
        _channel: russh::ChannelId,
        _session: &mut russh::server::Session,
    ) -> Result<(), Self::Error> {
        use tokio::io::AsyncWriteExt;
        if let Some(mut stdin) = self.stdin_slot.take() {
            let _ = stdin.shutdown().await;
        }
        Ok(())
    }
}

impl SshHandler {
    fn stdin_for_mut(
        &mut self,
        _channel: russh::ChannelId,
    ) -> Option<&mut tokio::process::ChildStdin> {
        self.stdin_slot.as_mut()
    }
}

fn ssh_host_key(data_dir: &std::path::Path) -> russh::keys::PrivateKey {
    let path = data_dir.join("ssh_host_key");
    if let Ok(text) = std::fs::read_to_string(&path) {
        if let Ok(key) = text.trim().parse::<russh::keys::PrivateKey>() {
            return key;
        }
        if let Ok(key) = russh::keys::PrivateKey::from_openssh(text.trim()) {
            return key;
        }
    }
    // Generate from OS randomness without depending on a specific rand_core version.
    let mut seed = [0u8; 32];
    if let Ok(mut f) = std::fs::File::open("/dev/urandom") {
        use std::io::Read as _;
        let _ = f.read_exact(&mut seed);
    }
    let keypair = russh::keys::ssh_key::private::Ed25519Keypair::from_seed(&seed);
    let key = russh::keys::PrivateKey::from(keypair);
    let _ = std::fs::create_dir_all(data_dir);
    let _ = std::fs::write(
        &path,
        key.to_openssh(russh::keys::ssh_key::LineEnding::LF)
            .unwrap_or_default(),
    );
    key
}

struct SshServerFactory {
    state: AppState,
}

impl russh::server::Server for SshServerFactory {
    type Handler = SshHandler;

    fn new_client(&mut self, _peer_addr: Option<std::net::SocketAddr>) -> Self::Handler {
        SshHandler {
            state: self.state.clone(),
            authed_user: None,
            channels: std::collections::HashMap::new(),
            stdin_slot: None,
        }
    }
}

async fn run_ssh_server(state: AppState, bind: String, port: u16) {
    let host_key = ssh_host_key(&state.data_dir);
    let config = std::sync::Arc::new(russh::server::Config {
        keys: vec![host_key],
        ..Default::default()
    });
    let addr = format!("{bind}:{port}");
    tracing::info!("Weld SSH listening on {addr}");
    let mut server = SshServerFactory {
        state: state.clone(),
    };
    if let Err(e) = russh::server::Server::run_on_address(&mut server, config, addr.as_str()).await
    {
        tracing::error!("ssh server on {addr} stopped: {e}");
    }
}

fn parse_git_command(cmd: &str) -> Option<(&'static str, String)> {
    for prog in ["git-upload-pack", "git-receive-pack"] {
        if let Some(rest) = cmd.strip_prefix(prog) {
            let path = rest
                .trim()
                .trim_matches('\'')
                .trim_matches('"')
                .trim()
                .to_string();
            if !path.is_empty() {
                return Some((
                    if prog == "git-upload-pack" {
                        "git-upload-pack"
                    } else {
                        "git-receive-pack"
                    },
                    path,
                ));
            }
        }
    }
    None
}

fn project_from_ssh_path(state: &AppState, raw: &str) -> Option<weld_db::Project> {
    // Forms: "demo.git", "/demo.git", "projects/demo.git", "git@host:demo.git" handled by client path anyway.
    let base = raw.rsplit('/').next().unwrap_or(raw);
    let name = base.strip_suffix(".git").unwrap_or(base);
    let db = state.db.lock().ok()?;
    db.project_by_path(name).ok()?
}

#[derive(Deserialize)]
struct CompareParam {
    a: Option<String>,
    b: Option<String>,
}

async fn compare_page(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path(name): Path<String>,
    Query(qp): Query<CompareParam>,
) -> Response {
    let user = current_user(&s, &headers);
    let p = match lookup_project(&s, &name) {
        Ok(p) => p,
        Err(e) => return err_page(&s, &headers, &e).into_response(),
    };
    let a = qp.a.clone().unwrap_or_else(|| "HEAD~1".to_string());
    let b = qp.b.clone().unwrap_or_else(|| "HEAD".to_string());
    let bare = weld_git::bare_path(&s.data_dir, p.id);
    let diff = weld_git::diff_range(&bare, &a, &b).unwrap_or_else(|e| format!("(no diff: {e})"));
    let truncated: String = diff.chars().take(200_000).collect();
    let body = format!(
        "<div class='card'><h1>Compare — {}</h1>\
<form method='get' action='/projects/{}/~compare'>\
<input name='a' value='{}' placeholder='from revision'> → <input name='b' value='{}' placeholder='to revision'> <button>Compare</button></form>\
<pre>{}</pre></div>",
        weld_web::esc(&p.path),
        weld_web::esc(&p.path),
        weld_web::esc(&a),
        weld_web::esc(&b),
        weld_web::esc(&truncated)
    );
    Html(weld_web::page(
        "Compare",
        user.as_ref().map(|u| u.name.as_str()),
        &body,
    ))
    .into_response()
}

async fn upload_file(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path(name): Path<String>,
    mut multipart: axum::extract::Multipart,
) -> Response {
    let user = match current_user(&s, &headers) {
        Some(u) => u,
        None => return Redirect::to("/login").into_response(),
    };
    let p = match lookup_project(&s, &name) {
        Ok(p) => p,
        Err(e) => return err_page(&s, &headers, &e).into_response(),
    };
    let mut path_field: Option<String> = None;
    let mut file_name: Option<String> = None;
    let mut bytes: Vec<u8> = Vec::new();
    while let Some(field) = multipart.next_field().await.unwrap_or(None) {
        match field.name() {
            Some("path") => {
                path_field = field.text().await.ok();
            }
            Some("file") => {
                file_name = field.file_name().map(|f| f.to_string());
                bytes = field.bytes().await.map(|b| b.to_vec()).unwrap_or_default();
            }
            _ => {}
        }
    }
    let target_path = path_field
        .filter(|v| !v.trim().is_empty())
        .or(file_name)
        .unwrap_or_default();
    let target_path = target_path.trim().trim_start_matches('/');
    if target_path.is_empty() {
        return err_page(&s, &headers, "no file uploaded").into_response();
    }
    let bare = weld_git::bare_path(&s.data_dir, p.id);
    let msg = format!("upload {target_path} via web");
    match weld_git::commit_file_bytes(&bare, target_path, &bytes, &msg, &user.name, &user.email) {
        Ok(()) => Redirect::to(&format!("/projects/{}/~files", p.path)).into_response(),
        Err(e) => err_page(&s, &headers, &e).into_response(),
    }
}

fn u16le(b: &[u8], off: usize) -> Option<u16> {
    Some(u16::from_le_bytes([*b.get(off)?, *b.get(off + 1)?]))
}
fn u32le(b: &[u8], off: usize) -> Option<u32> {
    Some(u32::from_le_bytes([
        *b.get(off)?,
        *b.get(off + 1)?,
        *b.get(off + 2)?,
        *b.get(off + 3)?,
    ]))
}

/// Extract (id, version) from a .nupkg (zip) by reading its .nuspec entry.
fn parse_nupkg(bytes: &[u8]) -> Option<(String, String)> {
    use std::io::Read as _;
    // Find End of Central Directory.
    let mut eocd = None;
    let start = bytes.len().saturating_sub(65557);
    for i in (start..bytes.len().saturating_sub(21)).rev() {
        if bytes.get(i..i + 4) == Some(b"PK\x05\x06") {
            eocd = Some(i);
            break;
        }
    }
    let eocd = eocd?;
    let count = u16le(bytes, eocd + 10)? as usize;
    let cd_off = u32le(bytes, eocd + 16)? as usize;
    let mut pos = cd_off;
    for _ in 0..count {
        if bytes.get(pos..pos + 4)? != b"PK\x01\x02" {
            break;
        }
        let method = u16le(bytes, pos + 10)?;
        let comp_size = u32le(bytes, pos + 20)? as usize;
        let name_len = u16le(bytes, pos + 28)? as usize;
        let extra_len = u16le(bytes, pos + 30)? as usize;
        let comment_len = u16le(bytes, pos + 32)? as usize;
        let local_off = u32le(bytes, pos + 42)? as usize;
        let name = String::from_utf8_lossy(bytes.get(pos + 46..pos + 46 + name_len)?).into_owned();
        if name.to_ascii_lowercase().ends_with(".nuspec") {
            // Local header -> data offset.
            let lname = u16le(bytes, local_off + 26)? as usize;
            let lextra = u16le(bytes, local_off + 28)? as usize;
            let data_off = local_off + 30 + lname + lextra;
            let data = bytes.get(data_off..data_off + comp_size)?;
            let content: Vec<u8> = if method == 0 {
                data.to_vec()
            } else if method == 8 {
                let mut out = Vec::new();
                flate2::read::DeflateDecoder::new(data)
                    .read_to_end(&mut out)
                    .ok()?;
                out
            } else {
                return None;
            };
            let xml = String::from_utf8_lossy(&content).into_owned();
            let extract = |tag: &str| -> Option<String> {
                let open = format!("<{tag}>");
                let close = format!("</{tag}>");
                let s = xml.find(&open)? + open.len();
                let e = xml[s..].find(&close)? + s;
                Some(xml[s..e].trim().to_string())
            };
            return Some((extract("id")?, extract("version")?));
        }
        pos += 46 + name_len + extra_len + comment_len;
    }
    None
}

fn request_base(headers: &HeaderMap) -> String {
    let host = headers
        .get(header::HOST)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("localhost:6610");
    format!("http://{host}")
}

async fn nuget_index(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path(name): Path<String>,
) -> Response {
    let p = match lookup_project(&s, &name) {
        Ok(p) => p,
        Err(_) => return (StatusCode::NOT_FOUND, "project not found").into_response(),
    };
    let base = request_base(&headers);
    axum::Json(serde_json::json!({
        "version": "3.0.0",
        "resources": [
            {"@id": format!("{base}/nuget/{}/push", p.path), "@type": "PackagePublish/2.0.0"},
            {"@id": format!("{base}/nuget/{}/v3-flatcontainer/", p.path), "@type": "PackageBaseAddress/3.0.0"},
            {"@id": format!("{base}/nuget/{}/v3/registration/", p.path), "@type": "RegistrationsBaseUrl/3.0.0"}
        ]
    }))
    .into_response()
}

async fn nuget_push(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path(name): Path<String>,
    mut req: Request<Body>,
) -> Response {
    if current_user(&s, &headers).is_none() && basic_auth_user(&s, &headers).is_none() {
        return (StatusCode::UNAUTHORIZED, "authentication required").into_response();
    }
    let p = match lookup_project(&s, &name) {
        Ok(p) => p,
        Err(_) => return (StatusCode::NOT_FOUND, "project not found").into_response(),
    };
    let body: Bytes = axum::body::to_bytes(std::mem::take(req.body_mut()), 256 * 1024 * 1024)
        .await
        .unwrap_or_default();
    let Some((id, version)) = parse_nupkg(&body) else {
        return (
            StatusCode::BAD_REQUEST,
            "could not parse .nuspec id/version from package",
        )
            .into_response();
    };
    let filename = format!(
        "{}.{}.nupkg",
        id.to_ascii_lowercase(),
        version.to_ascii_lowercase()
    );
    match store_pack(
        &s,
        p.id,
        "nuget",
        &id.to_ascii_lowercase(),
        &version,
        &filename,
        &body,
    ) {
        Ok(_) => StatusCode::CREATED.into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e).into_response(),
    }
}

async fn nuget_flat_index(
    State(s): State<AppState>,
    Path((name, id)): Path<(String, String)>,
) -> Response {
    let p = match lookup_project(&s, &name) {
        Ok(p) => p,
        Err(_) => return (StatusCode::NOT_FOUND, "project not found").into_response(),
    };
    let packs = {
        let db = s.db.lock().unwrap();
        db.list_packs(Some(p.id), Some("nuget"), Some(&id.to_ascii_lowercase()))
            .unwrap_or_default()
    };
    let versions: Vec<String> = packs.iter().map(|pk| pk.version.clone()).collect();
    axum::Json(serde_json::json!({"versions": versions})).into_response()
}

async fn nuget_download(
    State(s): State<AppState>,
    Path((name, id, version, file)): Path<(String, String, String, String)>,
) -> Response {
    let p = match lookup_project(&s, &name) {
        Ok(p) => p,
        Err(_) => return (StatusCode::NOT_FOUND, "project not found").into_response(),
    };
    let pack = {
        let db = s.db.lock().unwrap();
        db.pack_by_filename(p.id, &file.to_ascii_lowercase())
            .ok()
            .flatten()
    };
    let Some(pack) = pack else {
        let _ = (id, version);
        return (StatusCode::NOT_FOUND, "package not found").into_response();
    };
    match std::fs::read(blob_path(&s.data_dir, p.id, &pack.blob_sha256)) {
        Ok(bytes) => (
            [(header::CONTENT_TYPE, "application/octet-stream")],
            Bytes::from(bytes),
        )
            .into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

async fn helm_push(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path(name): Path<String>,
    Query(qp): Query<PackParam>,
    mut req: Request<Body>,
) -> Response {
    if current_user(&s, &headers).is_none() && basic_auth_user(&s, &headers).is_none() {
        return (StatusCode::UNAUTHORIZED, "authentication required").into_response();
    }
    let p = match lookup_project(&s, &name) {
        Ok(p) => p,
        Err(_) => return (StatusCode::NOT_FOUND, "project not found").into_response(),
    };
    let (Some(chart), Some(version)) = (&qp.name, &qp.version) else {
        return (
            StatusCode::BAD_REQUEST,
            "name and version query parameters required",
        )
            .into_response();
    };
    let body: Bytes = axum::body::to_bytes(std::mem::take(req.body_mut()), 256 * 1024 * 1024)
        .await
        .unwrap_or_default();
    let filename = format!("{chart}-{version}.tgz");
    match store_pack(&s, p.id, "helm", chart, version, &filename, &body) {
        Ok(_) => StatusCode::CREATED.into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e).into_response(),
    }
}

async fn helm_index(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path(name): Path<String>,
) -> Response {
    let p = match lookup_project(&s, &name) {
        Ok(p) => p,
        Err(_) => return (StatusCode::NOT_FOUND, "project not found").into_response(),
    };
    let base = request_base(&headers);
    let packs = {
        let db = s.db.lock().unwrap();
        db.list_packs(Some(p.id), Some("helm"), None)
            .unwrap_or_default()
    };
    let mut entries = String::new();
    for pk in &packs {
        entries.push_str(&format!(
            "- name: {}\n  version: {}\n  urls:\n  - {base}/projects/{}/~packages/{}\n  digest: {}\n",
            pk.name, pk.version, p.path, weld_web::esc(&pk.filename), pk.blob_sha256
        ));
    }
    let yaml = format!("apiVersion: v1\nentries:\n{entries}");
    ([(header::CONTENT_TYPE, "application/yaml")], yaml).into_response()
}

async fn cargo_config(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path(name): Path<String>,
) -> Response {
    let p = match lookup_project(&s, &name) {
        Ok(p) => p,
        Err(_) => return (StatusCode::NOT_FOUND, "project not found").into_response(),
    };
    let base = request_base(&headers);
    axum::Json(serde_json::json!({
        "dl": format!("{base}/cargo/{}/api/v1/crates/{{crate}}/{{version}}/download", p.path),
        // No trailing slash: cargo joins "{api}/api/v1/..." itself.
        "api": format!("{base}/cargo/{}", p.path)
    }))
    .into_response()
}

async fn cargo_index(
    State(s): State<AppState>,
    Path((name, path)): Path<(String, String)>,
) -> Response {
    let p = match lookup_project(&s, &name) {
        Ok(p) => p,
        Err(_) => return (StatusCode::NOT_FOUND, "project not found").into_response(),
    };
    let krate = path.rsplit('/').next().unwrap_or("").to_ascii_lowercase();
    let packs = {
        let db = s.db.lock().unwrap();
        db.list_packs(Some(p.id), Some("cargo"), Some(&krate))
            .unwrap_or_default()
    };
    let crates_only: Vec<&weld_db::Pack> = packs
        .iter()
        .filter(|pk| !pk.filename.ends_with(".meta.json"))
        .collect();
    if crates_only.is_empty() {
        return (StatusCode::NOT_FOUND, "crate not found").into_response();
    }
    // Deps sidecars published alongside each .crate.
    let mut deps_by_version: std::collections::HashMap<String, serde_json::Value> =
        std::collections::HashMap::new();
    for pk in packs
        .iter()
        .filter(|pk| pk.filename.ends_with(".meta.json"))
    {
        if let Ok(bytes) = std::fs::read(blob_path(&s.data_dir, p.id, &pk.blob_sha256)) {
            if let Ok(v) = serde_json::from_slice::<serde_json::Value>(&bytes) {
                deps_by_version.insert(
                    pk.version.clone(),
                    v.get("deps").cloned().unwrap_or(serde_json::json!([])),
                );
            }
        }
    }
    let mut body = String::new();
    for pk in &crates_only {
        let deps = deps_by_version
            .get(&pk.version)
            .cloned()
            .filter(|d| !d.is_null())
            .unwrap_or_else(|| serde_json::json!([]));
        body.push_str(
            &serde_json::json!({
                "name": pk.name,
                "vers": pk.version,
                "deps": deps,
                "cksum": pk.blob_sha256,
                "features": {},
                "yanked": false,
                "links": null
            })
            .to_string(),
        );
        body.push('\n');
    }
    ([(header::CONTENT_TYPE, "text/plain")], body).into_response()
}

async fn cargo_download(
    State(s): State<AppState>,
    Path((name, krate, version)): Path<(String, String, String)>,
) -> Response {
    let p = match lookup_project(&s, &name) {
        Ok(p) => p,
        Err(_) => return (StatusCode::NOT_FOUND, "project not found").into_response(),
    };
    let filename = format!("{}-{}.crate", krate.to_ascii_lowercase(), version);
    let pack = {
        let db = s.db.lock().unwrap();
        db.pack_by_filename(p.id, &filename).ok().flatten()
    };
    let Some(pack) = pack else {
        return (StatusCode::NOT_FOUND, "crate file not found").into_response();
    };
    match std::fs::read(blob_path(&s.data_dir, p.id, &pack.blob_sha256)) {
        Ok(bytes) => (
            [(header::CONTENT_TYPE, "application/octet-stream")],
            Bytes::from(bytes),
        )
            .into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

fn cargo_auth(s: &AppState, headers: &HeaderMap) -> Option<weld_db::User> {
    let raw = headers.get(header::AUTHORIZATION)?.to_str().ok()?;
    let creds = raw.strip_prefix("Basic ").unwrap_or(raw).trim();
    let decoded = if raw.starts_with("Basic ") {
        String::from_utf8(b64_decode(creds)?).ok()?
    } else {
        creds.to_string()
    };
    let (name, pass) = decoded.split_once(':')?;
    let db = s.db.lock().ok()?;
    let user = db.user_by_name(name).ok()??;
    weld_auth::verify_password(pass, &user.pass_hash).then_some(user)
}

fn read_u32le(b: &[u8], pos: &mut usize) -> Option<u32> {
    let slice = b.get(*pos..*pos + 4)?;
    *pos += 4;
    Some(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

/// `cargo publish` endpoint: PUT /cargo/{project}/api/v1/crates/new
/// Body: u32-LE metadata length + metadata JSON, then per file
/// u32-LE name length + name + u32-LE data length + data.
/// Reconstructs the .crate tar.gz and stores it as a cargo pack;
/// dependencies are persisted in a `{name}-{version}.crate.meta.json`
/// sidecar pack for sparse-index generation.
async fn cargo_publish(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path(name): Path<String>,
    mut req: Request<Body>,
) -> Response {
    let Some(_user) = cargo_auth(&s, &headers) else {
        return (StatusCode::UNAUTHORIZED, axum::Json(serde_json::json!({"errors":[{"detail":"authentication required (token = username:password)"}]}))).into_response();
    };
    let p = match lookup_project(&s, &name) {
        Ok(p) => p,
        Err(_) => return (StatusCode::NOT_FOUND, "project not found").into_response(),
    };
    let body: Bytes = axum::body::to_bytes(std::mem::take(req.body_mut()), 256 * 1024 * 1024)
        .await
        .unwrap_or_default();
    let err = |msg: &str| {
        (
            StatusCode::BAD_REQUEST,
            axum::Json(serde_json::json!({"errors":[{"detail":msg}]})),
        )
            .into_response()
    };
    let mut pos = 0usize;
    let Some(meta_len) = read_u32le(&body, &mut pos) else {
        return err("missing metadata length");
    };
    let meta_len = meta_len as usize;
    let Some(meta_bytes) = body.get(pos..pos + meta_len) else {
        return err("truncated metadata");
    };
    pos += meta_len;
    let meta: serde_json::Value = match serde_json::from_slice(meta_bytes) {
        Ok(v) => v,
        Err(e) => return err(&format!("metadata json: {e}")),
    };
    tracing::debug!(target: "weld::cargo", "meta keys={:?} files={} next_bytes={:02x?}", meta.as_object().map(|o| o.keys().collect::<Vec<_>>()), meta["files"], &body[pos..(pos+64).min(body.len())]);
    let crate_name = meta["name"].as_str().unwrap_or_default().to_string();
    let crate_version = meta["vers"]
        .as_str()
        .or_else(|| meta["version"].as_str())
        .unwrap_or_default()
        .to_string();
    if crate_name.is_empty() || crate_version.is_empty() {
        return err("metadata missing name/version");
    }
    // Modern cargo: a single u32-length-prefixed .crate tarball follows metadata.
    let mut direct_tarball: Option<Vec<u8>> = None;
    {
        let mut p2 = pos;
        if let Some(tlen) = read_u32le(&body, &mut p2) {
            let tlen = tlen as usize;
            if body.get(p2..p2 + 2) == Some(&[0x1f, 0x8b]) && p2 + tlen <= body.len() {
                direct_tarball = body.get(p2..p2 + tlen).map(|b| b.to_vec());
            }
        }
    }
    // Collect files: prefer metadata.files names; fall back to reading to EOF.
    let mut files: Vec<(String, Vec<u8>)> = Vec::new();
    if direct_tarball.is_none() {
        let meta_files: Vec<String> = meta["files"]
            .as_array()
            .map(|arr| {
                arr.iter()
                    .filter_map(|f| f["name"].as_str().map(|s| s.to_string()))
                    .collect()
            })
            .unwrap_or_default();
        // Inline base64 data (some protocol variants) takes precedence.
        let mut used_inline = false;
        if let Some(arr) = meta["files"].as_array() {
            for f in arr {
                if let Some(data_b64) = f["data"].as_str().filter(|d| !d.is_empty()) {
                    if let Some(bytes) = b64_decode(data_b64) {
                        files.push((f["name"].as_str().unwrap_or_default().to_string(), bytes));
                        used_inline = true;
                    }
                }
            }
        }
        if !used_inline {
            let expected = meta_files.len();
            loop {
                if pos >= body.len() || (expected > 0 && files.len() >= expected) {
                    break;
                }
                let Some(name_len) = read_u32le(&body, &mut pos) else {
                    break;
                };
                let Some(name_bytes) = body.get(pos..pos + name_len as usize) else {
                    return err("truncated file name");
                };
                let fname = String::from_utf8_lossy(name_bytes).into_owned();
                pos += name_len as usize;
                let Some(data_len) = read_u32le(&body, &mut pos) else {
                    return err("truncated file data length");
                };
                let Some(data) = body.get(pos..pos + data_len as usize) else {
                    return err("truncated file data");
                };
                pos += data_len as usize;
                files.push((fname, data.to_vec()));
            }
        }
    }
    if files.is_empty() && direct_tarball.is_none() {
        return err("no files in publish payload");
    }
    // Reconstruct the .crate tarball: {name}-{version}/<files...>
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let tmp = std::env::temp_dir().join(format!("weld-cargo-pub-{}-{nonce}", std::process::id()));
    let root_name = format!("{crate_name}-{crate_version}");
    let pkg_dir = tmp.join(&root_name);
    let result = (|| -> Result<Vec<u8>, String> {
        if let Some(t) = direct_tarball {
            return Ok(t);
        }
        std::fs::create_dir_all(&pkg_dir).map_err(|e| e.to_string())?;
        for (fname, data) in &files {
            if fname.contains("..") || fname.starts_with('/') {
                return Err(format!("invalid file path in crate: {fname}"));
            }
            let dest = pkg_dir.join(fname);
            if let Some(parent) = dest.parent() {
                std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            std::fs::write(&dest, data).map_err(|e| e.to_string())?;
        }
        let tar_path = tmp.join("crate.tar.gz");
        let out = std::process::Command::new("tar")
            .args(["-czf"])
            .arg(&tar_path)
            .arg("-C")
            .arg(&tmp)
            .arg(&root_name)
            .output()
            .map_err(|e| format!("tar: {e}"))?;
        if !out.status.success() {
            return Err(format!(
                "tar failed: {}",
                String::from_utf8_lossy(&out.stderr).trim()
            ));
        }
        std::fs::read(&tar_path).map_err(|e| e.to_string())
    })();
    let tarball = match result {
        Ok(b) => b,
        Err(e) => {
            let _ = std::fs::remove_dir_all(&tmp);
            return err(&e);
        }
    };
    let _ = std::fs::remove_dir_all(&tmp);
    let filename = format!("{crate_name}-{crate_version}.crate");
    match store_pack(
        &s,
        p.id,
        "cargo",
        &crate_name.to_ascii_lowercase(),
        &crate_version,
        &filename,
        &tarball,
    ) {
        Ok(_) => {
            // Persist deps for sparse-index generation.
            let deps = if meta["deps"].is_null() {
                meta["dependencies"].clone()
            } else {
                meta["deps"].clone()
            };
            let sidecar = serde_json::json!({"deps": deps}).to_string();
            let _ = store_pack(
                &s,
                p.id,
                "cargo",
                &crate_name.to_ascii_lowercase(),
                &crate_version,
                &format!("{crate_name}-{crate_version}.crate.meta.json"),
                sidecar.as_bytes(),
            );
            axum::Json(serde_json::json!({"crate": {"name": crate_name, "id": crate_name, "versions": [crate_version]}})).into_response()
        }
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e).into_response(),
    }
}

/// Periodically fire cron-scheduled jobs (minimum interval one minute).
async fn cron_loop(state: AppState) {
    let mut fired: std::collections::HashMap<(i64, String, String), i64> =
        std::collections::HashMap::new();
    loop {
        tokio::time::sleep(std::time::Duration::from_secs(20)).await;
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        let minute_key = now / 60;
        let projects = {
            let db = state.db.lock().unwrap();
            db.list_projects().unwrap_or_default()
        };
        for p in &projects {
            let bare = weld_git::bare_path(&state.data_dir, p.id);
            let spec_text =
                weld_git::show_file(&bare, "HEAD", ".onedev-buildspec.yml").unwrap_or_default();
            let Ok(spec) = weld_ci::parse_buildspec(&spec_text) else {
                continue;
            };
            let default_branch = weld_git::default_branch(&bare);
            let branches = weld_git::branches(&bare).unwrap_or_default();
            let oid = weld_git::head_oid(&bare);
            for job in &spec.jobs {
                for trig in &job.triggers {
                    let Some(expr) = trig.cron_expression() else {
                        continue;
                    };
                    if !weld_ci::cron_matches(&expr, now).unwrap_or(false) {
                        continue;
                    }
                    let key = (p.id, job.name.clone(), expr.clone());
                    if fired.get(&key) == Some(&minute_key) {
                        continue;
                    }
                    fired.insert(key, minute_key);
                    let pattern = trig.branches_pattern();
                    let branch = match pattern.as_deref() {
                        None => default_branch.clone(),
                        Some(pat) => branches
                            .iter()
                            .find(|b| weld_ci::patternset_matches(Some(pat), b, &default_branch))
                            .cloned()
                            .unwrap_or_else(|| default_branch.clone()),
                    };
                    enqueue_job_matrix(&state, p.id, job, &branch, &oid, "server-shell");
                }
            }
        }
    }
}

fn pending_cookie(headers: &HeaderMap) -> Option<String> {
    let raw = headers.get(header::COOKIE)?.to_str().ok()?;
    for part in raw.split(';') {
        if let Some(v) = part.trim().strip_prefix("weld_2fa_pending=") {
            return Some(v.to_string());
        }
    }
    None
}

#[derive(Deserialize)]
struct TotpCodeForm {
    code: String,
}

async fn login_2fa_form() -> Html<String> {
    Html(weld_web::page_auth(
        "Two-factor sign in",
        "<div class='card auth-card'><h1>Two-factor authentication</h1>\
<form method='post' action='/login/2fa'><div class='row'><label>Authenticator code</label><input name='code' required autocomplete='one-time-code'></div>\
<button>Verify</button></form></div>",
    ))
}

async fn login_2fa(
    State(s): State<AppState>,
    headers: HeaderMap,
    Form(f): Form<TotpCodeForm>,
) -> Response {
    let Some(pending) = pending_cookie(&headers) else {
        return Redirect::to("/login").into_response();
    };
    let hash = sha256_hex(pending.as_bytes());
    let (uid, now) = {
        let db = s.db.lock().unwrap();
        (
            db.pending_user("2fa", &hash, db.now_unix()).ok().flatten(),
            db.now_unix(),
        )
    };
    let Some(uid) = uid else {
        return err_page(&s, &headers, "Two-factor session expired; sign in again.")
            .into_response();
    };
    let user = {
        let db = s.db.lock().unwrap();
        db.user_by_id(uid).ok().flatten()
    };
    let Some(user) = user else {
        return Redirect::to("/login").into_response();
    };
    if !totp_verify(&user.totp_secret, &f.code) {
        return err_page(&s, &headers, "Invalid authenticator code.").into_response();
    }
    let _ =
        s.db.lock()
            .unwrap()
            .consume_pending_token("2fa", &hash, now);
    let token = weld_auth::new_token();
    let _ = s.db.lock().unwrap().create_session(&token, user.id);
    let mut resp = StatusCode::SEE_OTHER.into_response();
    resp.headers_mut()
        .insert(header::LOCATION, axum::http::HeaderValue::from_static("/"));
    resp.headers_mut().append(
        header::SET_COOKIE,
        axum::http::HeaderValue::from_str(&format!(
            "weld_session={token}; HttpOnly; Path=/; SameSite=Lax"
        ))
        .unwrap_or_else(|_| axum::http::HeaderValue::from_static("weld_session=; Path=/")),
    );
    resp.headers_mut().append(
        header::SET_COOKIE,
        axum::http::HeaderValue::from_static("weld_2fa_pending=; HttpOnly; Path=/; Max-Age=0"),
    );
    resp
}

async fn token_create(
    State(s): State<AppState>,
    headers: HeaderMap,
    Form(f): Form<NameForm>,
) -> Response {
    let user = match current_user(&s, &headers) {
        Some(u) => u,
        None => return Redirect::to("/login").into_response(),
    };
    let plain = format!("weld_{}", weld_auth::new_token());
    let _ = s.db.lock().unwrap().create_access_token(
        user.id,
        f.name.trim(),
        &sha256_hex(plain.as_bytes()),
    );
    let body = format!(
        "<div class='card'><h1>Access token created</h1><p>Copy it now — it will not be shown again:</p><pre>{}</pre><p>Use as <code>Authorization: Bearer &lt;token&gt;</code> or as the git/API password.</p><p><a href='/~profile'>Profile</a></p></div>",
        weld_web::esc(&plain)
    );
    Html(weld_web::page("Access token", Some(&user.name), &body)).into_response()
}

async fn token_delete(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
) -> Response {
    if current_user(&s, &headers).is_none() {
        return Redirect::to("/login").into_response();
    }
    let _ = s.db.lock().unwrap().delete_access_token(id);
    Redirect::to("/~profile").into_response()
}

async fn totp_setup(State(s): State<AppState>, headers: HeaderMap) -> Response {
    let user = match current_user(&s, &headers) {
        Some(u) => u,
        None => return Redirect::to("/login").into_response(),
    };
    let secret = match totp_rs::Secret::generate_secret().to_encoded() {
        totp_rs::Secret::Encoded(s) => s,
        totp_rs::Secret::Raw(b) => b.iter().map(|x| format!("{x:02x}")).collect(),
    };
    let _ = s.db.lock().unwrap().set_totp(user.id, &secret, false);
    let url = format!(
        "otpauth://totp/Weld:{}?secret={}&issuer=Weld&algorithm=SHA1&digits=6&period=30",
        user.name.replace(' ', "%20"),
        secret
    );
    let body = format!(
        "<div class='card'><h1>Set up two-factor authentication</h1>\
<p>Secret: <code>{}</code></p><p>Or scan: <code>{}</code></p>\
<form method='post' action='/~profile/totp/enable'><div class='row'><label>Code from your authenticator</label><input name='code' required></div><button>Enable 2FA</button></form></div>",
        weld_web::esc(&secret),
        weld_web::esc(&url)
    );
    Html(weld_web::page("2FA setup", Some(&user.name), &body)).into_response()
}

async fn totp_enable(
    State(s): State<AppState>,
    headers: HeaderMap,
    Form(f): Form<TotpCodeForm>,
) -> Response {
    let user = match current_user(&s, &headers) {
        Some(u) => u,
        None => return Redirect::to("/login").into_response(),
    };
    let stored = {
        let db = s.db.lock().unwrap();
        db.user_by_id(user.id).ok().flatten()
    };
    let Some(stored) = stored else {
        return Redirect::to("/login").into_response();
    };
    if totp_verify(&stored.totp_secret, &f.code) {
        let _ =
            s.db.lock()
                .unwrap()
                .set_totp(user.id, &stored.totp_secret, true);
        Redirect::to("/~profile").into_response()
    } else {
        err_page(&s, &headers, "Invalid code; 2FA not enabled.").into_response()
    }
}

async fn totp_disable(
    State(s): State<AppState>,
    headers: HeaderMap,
    Form(f): Form<TotpCodeForm>,
) -> Response {
    let user = match current_user(&s, &headers) {
        Some(u) => u,
        None => return Redirect::to("/login").into_response(),
    };
    if totp_verify(&user.totp_secret, &f.code) {
        let _ = s.db.lock().unwrap().set_totp(user.id, "", false);
        Redirect::to("/~profile").into_response()
    } else {
        err_page(&s, &headers, "Invalid code; 2FA still enabled.").into_response()
    }
}

#[derive(Deserialize)]
struct GpgForm {
    label: String,
    public_key: String,
}

fn gpg_fingerprint(armored: &str) -> String {
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let home = std::env::temp_dir().join(format!("weld-gpg-{}-{nonce}", std::process::id()));
    let _ = std::fs::create_dir_all(&home);
    let _ = std::process::Command::new("chmod")
        .arg("700")
        .arg(&home)
        .status();
    let mut fp = String::new();
    if let Ok(mut child) = std::process::Command::new("gpg")
        .env("GNUPGHOME", &home)
        .args([
            "--batch",
            "--import-options",
            "show-only",
            "--import",
            "--with-colons",
        ])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
    {
        use std::io::Write as _;
        if let Some(mut si) = child.stdin.take() {
            let _ = si.write_all(armored.as_bytes());
        }
        if let Ok(out) = child.wait_with_output() {
            for line in String::from_utf8_lossy(&out.stdout).lines() {
                let parts: Vec<&str> = line.split(':').collect();
                if parts.first() == Some(&"fpr") && parts.len() > 9 {
                    fp = parts[9].to_string();
                    break;
                }
            }
        }
    }
    let _ = std::fs::remove_dir_all(&home);
    fp
}

async fn gpg_add(
    State(s): State<AppState>,
    headers: HeaderMap,
    Form(f): Form<GpgForm>,
) -> Response {
    let user = match current_user(&s, &headers) {
        Some(u) => u,
        None => return Redirect::to("/login").into_response(),
    };
    let fp = gpg_fingerprint(&f.public_key);
    let _ =
        s.db.lock()
            .unwrap()
            .add_gpg_key(user.id, f.label.trim(), f.public_key.trim(), &fp);
    Redirect::to("/~profile").into_response()
}

async fn gpg_delete(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
) -> Response {
    if current_user(&s, &headers).is_none() {
        return Redirect::to("/login").into_response();
    }
    let _ = s.db.lock().unwrap().delete_gpg_key(id);
    Redirect::to("/~profile").into_response()
}

/// Minimal blocking SMTP sender (plain, optional AUTH LOGIN). Used for
/// password-reset mail when WELD_SMTP_HOST is configured.
fn smtp_read_line(reader: &mut std::io::BufReader<std::net::TcpStream>) -> Result<String, String> {
    use std::io::BufRead as _;
    let mut line = String::new();
    reader.read_line(&mut line).map_err(|e| e.to_string())?;
    Ok(line)
}

fn smtp_cmd(
    stream: &mut std::net::TcpStream,
    reader: &mut std::io::BufReader<std::net::TcpStream>,
    s: &str,
) -> Result<String, String> {
    use std::io::Write as _;
    stream
        .write_all(format!("{s}\r\n").as_bytes())
        .map_err(|e| e.to_string())?;
    smtp_read_line(reader)
}

#[derive(Clone)]
struct SmtpConfig {
    host: String,
    port: u16,
    user: String,
    pass: String,
    from: String,
}

/// SMTP config resolution: DB admin settings win when a host is set there,
/// otherwise fall back to the WELD_SMTP_* environment variables.
fn smtp_config_from(st: &weld_db::SiteSettings) -> SmtpConfig {
    if !st.smtp_host.trim().is_empty() {
        return SmtpConfig {
            host: st.smtp_host.trim().to_string(),
            port: u16::try_from(st.smtp_port.clamp(1, 65535)).unwrap_or(587),
            user: st.smtp_user.clone(),
            pass: decrypt_secret(&st.smtp_pass_enc).unwrap_or_default(),
            from: if st.smtp_from.trim().is_empty() {
                "weld@localhost".to_string()
            } else {
                st.smtp_from.trim().to_string()
            },
        };
    }
    SmtpConfig {
        host: std::env::var("WELD_SMTP_HOST").unwrap_or_default(),
        port: std::env::var("WELD_SMTP_PORT")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(587),
        user: std::env::var("WELD_SMTP_USER").unwrap_or_default(),
        pass: std::env::var("WELD_SMTP_PASS").unwrap_or_default(),
        from: std::env::var("WELD_SMTP_FROM").unwrap_or_else(|_| "weld@localhost".to_string()),
    }
}

/// Minimal blocking SMTP sender (plain, optional AUTH LOGIN). Used for
/// password-reset mail when SMTP is configured (admin settings or env).
fn smtp_send(cfg: &SmtpConfig, to: &str, subject: &str, body_text: &str) -> Result<(), String> {
    let host = cfg.host.as_str();
    if host.is_empty() {
        return Err("smtp not configured".into());
    }
    let port = cfg.port;
    let from = cfg.from.as_str();
    let mut stream = std::net::TcpStream::connect((host, port)).map_err(|e| e.to_string())?;
    let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(10)));
    let mut reader = std::io::BufReader::new(stream.try_clone().map_err(|e| e.to_string())?);
    let _ = smtp_read_line(&mut reader)?;
    smtp_cmd(&mut stream, &mut reader, "EHLO weld")?;
    if !cfg.user.is_empty() {
        smtp_cmd(&mut stream, &mut reader, "AUTH LOGIN")?;
        smtp_cmd(
            &mut stream,
            &mut reader,
            &b64_encode_std(cfg.user.as_bytes()),
        )?;
        smtp_cmd(
            &mut stream,
            &mut reader,
            &b64_encode_std(cfg.pass.as_bytes()),
        )?;
    }
    smtp_cmd(&mut stream, &mut reader, &format!("MAIL FROM:<{from}>"))?;
    smtp_cmd(&mut stream, &mut reader, &format!("RCPT TO:<{to}>"))?;
    smtp_cmd(&mut stream, &mut reader, "DATA")?;
    let msg = format!("From: {from}\r\nTo: {to}\r\nSubject: {subject}\r\n\r\n{body_text}\r\n.\r\n");
    use std::io::Write as _;
    stream
        .write_all(msg.as_bytes())
        .map_err(|e| e.to_string())?;
    let _ = smtp_read_line(&mut reader)?;
    let _ = smtp_cmd(&mut stream, &mut reader, "QUIT");
    Ok(())
}

#[derive(Deserialize)]
struct ResetRequestForm {
    email: String,
}

async fn reset_request(
    State(s): State<AppState>,
    headers: HeaderMap,
    Form(f): Form<ResetRequestForm>,
) -> Response {
    let user = {
        let db = s.db.lock().unwrap();
        db.user_by_email(f.email.trim()).ok().flatten()
    };
    let mut dev_link: Option<String> = None;
    if let Some(user) = user {
        let plain = weld_auth::new_token();
        let now = s.db.lock().unwrap().now_unix();
        let _ = s.db.lock().unwrap().create_pending_token(
            user.id,
            "reset",
            &sha256_hex(plain.as_bytes()),
            now + 3600,
        );
        let link = format!("/~password-reset?token={plain}");
        let settings = {
            let db = s.db.lock().unwrap();
            db.site_settings().unwrap_or_default()
        };
        let cfg = smtp_config_from(&settings);
        if !cfg.host.is_empty() {
            let to = f.email.trim().to_string();
            let site = if settings.site_name.trim().is_empty() {
                "Weld".to_string()
            } else {
                settings.site_name.trim().to_string()
            };
            let body = format!("Reset your {site} password (link valid 1 hour):\n\n{link}\n");
            let subject = format!("{site} password reset");
            let _ =
                tokio::task::spawn_blocking(move || smtp_send(&cfg, &to, &subject, &body)).await;
        } else if std::env::var("WELD_SHOW_RESET_LINKS")
            .map(|v| v == "1")
            .unwrap_or(false)
        {
            dev_link = Some(link);
        }
    }
    let extra = dev_link
        .map(|l| format!("<p>Dev mode — reset link: <a href='{l}'>{l}</a></p>"))
        .unwrap_or_default();
    let _ = current_user(&s, &headers);
    Html(weld_web::page(
        "Password reset",
        None,
        &format!("<div class='card'><h1>Password reset</h1><p>If an account with that email exists, a reset link has been sent.</p>{extra}<p><a href='/login'>Sign in</a></p></div>"),
    ))
    .into_response()
}

#[derive(Deserialize)]
struct TokenParam {
    token: Option<String>,
}

async fn reset_form(State(s): State<AppState>, Query(qp): Query<TokenParam>) -> Html<String> {
    let token = qp.token.clone().unwrap_or_default();
    let min_len = {
        let db = s.db.lock().unwrap();
        db.site_settings()
            .map(|st| st.password_min_length.max(1))
            .unwrap_or(8)
    };
    Html(weld_web::page_auth(
        "Reset password",
        &format!(
            "<div class='card auth-card'><h1>Reset password</h1><form method='post' action='/~password-reset/consume'>\
<input type='hidden' name='token' value='{}'>\
<div class='row'><label>New password (min {min_len} chars)</label><input name='new_password' type='password' required minlength='{min_len}'></div>\
<button>Set new password</button></form></div>",
            weld_web::esc(&token)
        ),
    ))
}

#[derive(Deserialize)]
struct ResetConsumeForm {
    token: String,
    new_password: String,
}

async fn reset_consume(
    State(s): State<AppState>,
    headers: HeaderMap,
    Form(f): Form<ResetConsumeForm>,
) -> Response {
    let settings = {
        let db = s.db.lock().unwrap();
        db.site_settings().unwrap_or_default()
    };
    if let Some(e) = password_policy_error(&settings, &f.new_password) {
        return err_page(&s, &headers, &e).into_response();
    }
    let hash = sha256_hex(f.token.trim().as_bytes());
    let uid = {
        let db = s.db.lock().unwrap();
        db.consume_pending_token("reset", &hash, db.now_unix())
            .ok()
            .flatten()
    };
    let Some(uid) = uid else {
        return err_page(&s, &headers, "Reset link invalid or expired.").into_response();
    };
    let new_hash = match weld_auth::hash_password(&f.new_password) {
        Ok(h) => h,
        Err(e) => return err_page(&s, &headers, &e).into_response(),
    };
    let _ = s.db.lock().unwrap().set_user_password_hash(uid, &new_hash);
    Redirect::to("/login").into_response()
}

fn notify_many(
    state: &AppState,
    recipients: &[i64],
    exclude: Option<i64>,
    kind: &str,
    title: &str,
    link: &str,
) {
    let db = state.db.lock().unwrap();
    let mut seen = std::collections::HashSet::new();
    for uid in recipients {
        if Some(*uid) == exclude || !seen.insert(*uid) {
            continue;
        }
        let _ = db.notify(*uid, kind, title, link);
    }
}

fn hmac_sha256_hex(key: &[u8], msg: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    let mut key_block = [0u8; 64];
    if key.len() > 64 {
        let hashed = Sha256::digest(key);
        key_block[..32].copy_from_slice(&hashed);
    } else {
        key_block[..key.len()].copy_from_slice(key);
    }
    let mut inner = Sha256::new();
    inner.update(key_block.iter().map(|b| b ^ 0x36).collect::<Vec<u8>>());
    inner.update(msg);
    let inner_hash = inner.finalize();
    let mut outer = Sha256::new();
    outer.update(key_block.iter().map(|b| b ^ 0x5c).collect::<Vec<u8>>());
    outer.update(inner_hash);
    outer
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Fire matching webhooks for a project event (async, failures logged only).
fn fire_webhooks(state: AppState, project_id: i64, event: &str, payload: serde_json::Value) {
    let event = event.to_string();
    tokio::spawn(async move {
        let hooks = {
            let db = state.db.lock().unwrap();
            db.list_webhooks(project_id).unwrap_or_default()
        };
        for hook in hooks {
            let events: Vec<&str> = hook.events.split(',').map(|e| e.trim()).collect();
            if !events.contains(&"*") && !events.contains(&event.as_str()) {
                continue;
            }
            let url = hook.url.clone();
            let secret = hook.secret.clone();
            let ev = event.clone();
            let body = payload.to_string();
            let _ = tokio::task::spawn_blocking(move || {
                let sig = hmac_sha256_hex(secret.as_bytes(), body.as_bytes());
                let _ = ureq::post(&url)
                    .set("Content-Type", "application/json")
                    .set("X-Weld-Event", &ev)
                    .set("X-Weld-Signature", &format!("sha256={sig}"))
                    .send_string(&body);
            })
            .await;
        }
    });
}

async fn notifications_page(State(s): State<AppState>, headers: HeaderMap) -> Response {
    let user = match current_user(&s, &headers) {
        Some(u) => u,
        None => return Redirect::to("/login").into_response(),
    };
    let list = {
        let db = s.db.lock().unwrap();
        db.list_notifications(user.id, false).unwrap_or_default()
    };
    let rows: String = list
        .iter()
        .map(|n| {
            let title = if n.is_read {
                weld_web::esc(&n.title)
            } else {
                format!("<b>{}</b>", weld_web::esc(&n.title))
            };
            format!(
                "<tr><td>{}</td><td>{}</td><td>{}</td><td><a href='{}'>Open</a> <form method='post' action='/~notifications/{}/read' style='display:inline'><button class='ghost'>Mark read</button></form></td></tr>",
                weld_web::esc(&n.created_at),
                weld_web::esc(&n.kind),
                title,
                weld_web::esc(&n.link),
                n.id
            )
        })
        .collect();
    let body = format!(
        "<div class='card'><h1>Notifications</h1>\
<form method='post' action='/~notifications/read-all'><button>Mark all read</button></form>\
<table><thead><tr><th>When</th><th>Kind</th><th>Title</th><th></th></tr></thead><tbody>{rows}</tbody></table></div>"
    );
    Html(weld_web::page("Notifications", Some(&user.name), &body)).into_response()
}

async fn notification_read(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
) -> Response {
    if let Some(u) = current_user(&s, &headers) {
        let _ = s.db.lock().unwrap().mark_notification_read(u.id, id);
    }
    Redirect::to("/~notifications").into_response()
}

async fn notifications_read_all(State(s): State<AppState>, headers: HeaderMap) -> Response {
    if let Some(u) = current_user(&s, &headers) {
        let _ = s.db.lock().unwrap().mark_notifications_read(u.id);
    }
    Redirect::to("/~notifications").into_response()
}

fn watch_toggle_common(
    s: &AppState,
    headers: &HeaderMap,
    kind: &str,
    entity_id: i64,
    redirect: &str,
) -> Response {
    let user = match current_user(s, headers) {
        Some(u) => u,
        None => return Redirect::to("/login").into_response(),
    };
    let _ = s.db.lock().unwrap().toggle_watch(kind, entity_id, user.id);
    Redirect::to(redirect).into_response()
}

async fn issue_watch(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path((name, number)): Path<(String, i64)>,
) -> Response {
    match lookup_issue(&s, &name, number) {
        Ok((p, i)) => watch_toggle_common(
            &s,
            &headers,
            "issue",
            i.id,
            &format!("/projects/{}/~issues/{}", p.path, i.number),
        ),
        Err(e) => err_page(&s, &headers, &e).into_response(),
    }
}

async fn pull_watch(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path((name, number)): Path<(String, i64)>,
) -> Response {
    match lookup_pull(&s, &name, number) {
        Ok((p, pr)) => watch_toggle_common(
            &s,
            &headers,
            "pull",
            pr.id,
            &format!("/projects/{}/~pulls/{}", p.path, pr.number),
        ),
        Err(e) => err_page(&s, &headers, &e).into_response(),
    }
}

async fn project_watch(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path(name): Path<String>,
) -> Response {
    match lookup_project(&s, &name) {
        Ok(p) => watch_toggle_common(
            &s,
            &headers,
            "project",
            p.id,
            &format!("/projects/{}", p.path),
        ),
        Err(e) => err_page(&s, &headers, &e).into_response(),
    }
}

#[derive(Deserialize)]
struct ReactionForm {
    emoji: String,
}

async fn issue_reaction(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path((name, number)): Path<(String, i64)>,
    Form(f): Form<ReactionForm>,
) -> Response {
    let user = match current_user(&s, &headers) {
        Some(u) => u,
        None => return Redirect::to("/login").into_response(),
    };
    match lookup_issue(&s, &name, number) {
        Ok((p, i)) => {
            let _ =
                s.db.lock()
                    .unwrap()
                    .toggle_reaction("issue", i.id, user.id, f.emoji.trim());
            Redirect::to(&format!("/projects/{}/~issues/{}", p.path, i.number)).into_response()
        }
        Err(e) => err_page(&s, &headers, &e).into_response(),
    }
}

async fn pull_reaction(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path((name, number)): Path<(String, i64)>,
    Form(f): Form<ReactionForm>,
) -> Response {
    let user = match current_user(&s, &headers) {
        Some(u) => u,
        None => return Redirect::to("/login").into_response(),
    };
    match lookup_pull(&s, &name, number) {
        Ok((p, pr)) => {
            let _ =
                s.db.lock()
                    .unwrap()
                    .toggle_reaction("pull", pr.id, user.id, f.emoji.trim());
            Redirect::to(&format!("/projects/{}/~pulls/{}", p.path, pr.number)).into_response()
        }
        Err(e) => err_page(&s, &headers, &e).into_response(),
    }
}

fn reactions_block(
    s: &AppState,
    kind: &str,
    entity_id: i64,
    action: &str,
    watching: bool,
) -> String {
    let counts = {
        let db = s.db.lock().unwrap();
        db.reaction_counts(kind, entity_id).unwrap_or_default()
    };
    let spans: String = counts
        .iter()
        .map(|(emoji, n)| format!("<span>{} {}</span> ", weld_web::esc(emoji), n))
        .collect();
    let watch_action = format!("{}/watch", action.trim_end_matches("/reaction"));
    format!(
        "<p>{spans}</p>\
<form method='post' action='{action}' style='display:inline'><select name='emoji'><option>👍</option><option>❤️</option><option>🎉</option><option>👀</option></select> <button class='ghost'>React</button></form> \
<form method='post' action='{watch_action}' style='display:inline'><button class='ghost'>{}</button></form>",
        if watching { "Unwatch" } else { "Watch" }
    )
}

#[derive(Deserialize)]
struct ForkForm {
    name: String,
    description: String,
}

async fn project_fork(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path(name): Path<String>,
    Form(f): Form<ForkForm>,
) -> Response {
    let user = match current_user(&s, &headers) {
        Some(u) => u,
        None => return Redirect::to("/login").into_response(),
    };
    let src = match lookup_project(&s, &name) {
        Ok(p) => p,
        Err(e) => return err_page(&s, &headers, &e).into_response(),
    };
    let fork_name = f.name.trim().trim_matches('/');
    let fork_desc = format!("Fork of {} — {}", src.path, f.description.trim());
    let created = {
        let db = s.db.lock().unwrap();
        db.create_project(fork_name, None, &fork_desc)
    };
    let fork = match created {
        Ok(p) => p,
        Err(e) => return err_page(&s, &headers, &e).into_response(),
    };
    let src_bare = weld_git::bare_path(&s.data_dir, src.id);
    let dst_bare = weld_git::bare_path(&s.data_dir, fork.id);
    if let Err(e) = weld_git::fork_bare(&src_bare, &dst_bare) {
        return err_page(&s, &headers, &e).into_response();
    }
    write_hook_files(&s.data_dir, s.port, fork.id);
    {
        let db = s.db.lock().unwrap();
        let _ = db.audit(Some(user.id), "project.fork", &fork.path);
        write_protection_conf(&db, &s.data_dir, fork.id);
    }
    Redirect::to(&format!("/projects/{}/~files", fork.path)).into_response()
}

async fn webhooks_page(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path(name): Path<String>,
) -> Response {
    let user = current_user(&s, &headers);
    let p = match lookup_project(&s, &name) {
        Ok(p) => p,
        Err(e) => return err_page(&s, &headers, &e).into_response(),
    };
    let hooks = {
        let db = s.db.lock().unwrap();
        db.list_webhooks(p.id).unwrap_or_default()
    };
    let rows: String = hooks
        .iter()
        .map(|h| format!(
            "<tr><td>{}</td><td><code>{}</code></td><td>{}</td><td><form method='post' action='/projects/{}/~settings/webhooks/{}/delete'><button class='ghost'>Delete</button></form></td></tr>",
            weld_web::esc(&h.name),
            weld_web::esc(&h.url),
            weld_web::esc(&h.events),
            weld_web::esc(&p.path),
            h.id
        ))
        .collect();
    let body = format!(
        "<div class='card'><h1>Webhooks — {}</h1>\
<p class='muted'>Events: push, issue.created, pull.opened, pull.merged (comma-separated, or *). Deliveries carry X-Weld-Event and X-Weld-Signature (HMAC-SHA256 hex) headers.</p>\
<form method='post' action='/projects/{}/~settings/webhooks'>\
<div class='row'><label>Name</label><input name='name'></div>\
<div class='row'><label>URL</label><input name='url' type='url' required></div>\
<div class='row'><label>Events</label><input name='events' value='push'></div>\
<div class='row'><label>Secret (optional)</label><input name='secret'></div>\
<button>Create webhook</button></form>\
<table><thead><tr><th>Name</th><th>URL</th><th>Events</th><th></th></tr></thead><tbody>{rows}</tbody></table></div>",
        weld_web::esc(&p.path),
        weld_web::esc(&p.path)
    );
    Html(weld_web::page(
        "Webhooks",
        user.as_ref().map(|u| u.name.as_str()),
        &body,
    ))
    .into_response()
}

#[derive(Deserialize)]
struct WebhookForm {
    name: String,
    url: String,
    events: String,
    secret: String,
}

async fn webhook_create(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path(name): Path<String>,
    Form(f): Form<WebhookForm>,
) -> Response {
    if current_user(&s, &headers).is_none() {
        return Redirect::to("/login").into_response();
    }
    let p = match lookup_project(&s, &name) {
        Ok(p) => p,
        Err(e) => return err_page(&s, &headers, &e).into_response(),
    };
    let _ = s.db.lock().unwrap().create_webhook(
        p.id,
        f.name.trim(),
        f.url.trim(),
        f.events.trim(),
        f.secret.trim(),
    );
    Redirect::to(&format!("/projects/{}/~settings/webhooks", p.path)).into_response()
}

async fn webhook_delete(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path((name, id)): Path<(String, i64)>,
) -> Response {
    if current_user(&s, &headers).is_none() {
        return Redirect::to("/login").into_response();
    }
    let _ = s.db.lock().unwrap().delete_webhook(id);
    Redirect::to(&format!("/projects/{}/~settings/webhooks", name)).into_response()
}

fn require_admin(s: &AppState, headers: &HeaderMap) -> Option<weld_db::User> {
    let u = current_user(s, headers)?;
    if u.is_admin {
        Some(u)
    } else {
        None
    }
}

async fn admin_users_page(State(s): State<AppState>, headers: HeaderMap) -> Response {
    let Some(admin) = require_admin(&s, &headers) else {
        return (StatusCode::FORBIDDEN, "admin access required").into_response();
    };
    let (users, groups) = {
        let db = s.db.lock().unwrap();
        (
            db.list_users().unwrap_or_default(),
            db.list_groups().unwrap_or_default(),
        )
    };
    let user_rows: String = users
        .iter()
        .map(|u| format!(
            "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>\
<form method='post' action='/~admin/users/{}/toggle-disabled' style='display:inline'><button class='ghost'>{}</button></form> \
<form method='post' action='/~admin/users/{}/toggle-admin' style='display:inline'><button class='ghost'>{}</button></form></td></tr>",
            weld_web::esc(&u.name),
            weld_web::esc(&u.email),
            if u.is_admin { "admin" } else { "-" },
            if u.disabled { "disabled" } else { "active" },
            u.id,
            if u.disabled { "Enable" } else { "Disable" },
            u.id,
            if u.is_admin { "Demote" } else { "Promote" }
        ))
        .collect();
    let group_rows: String = groups
        .iter()
        .map(|(gid, gname)| {
            let members = {
                let db = s.db.lock().unwrap();
                db.group_members(*gid).unwrap_or_default().join(", ")
            };
            format!(
                "<li><b>{}</b>: {} <form method='post' action='/~admin/groups/{}/members' style='display:inline'><input name='username' placeholder='username'> <button class='ghost'>Add member</button></form></li>",
                weld_web::esc(gname),
                weld_web::esc(&members),
                gid
            )
        })
        .collect();
    let body = format!(
        "<div class='card'><h1>Administration — users</h1>\
<table><thead><tr><th>Name</th><th>Email</th><th>Role</th><th>Status</th><th></th></tr></thead><tbody>{user_rows}</tbody></table></div>\
<div class='card'><h2>Groups</h2><ul>{group_rows}</ul>\
<form method='post' action='/~admin/groups'><input name='name' placeholder='group name' required> <button>Create group</button></form></div>"
    );
    Html(weld_web::page("Administration", Some(&admin.name), &body)).into_response()
}

async fn admin_user_toggle_disabled(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
) -> Response {
    if require_admin(&s, &headers).is_none() {
        return (StatusCode::FORBIDDEN, "admin access required").into_response();
    }
    let current = {
        let db = s.db.lock().unwrap();
        db.user_by_id(id).ok().flatten()
    };
    if let Some(u) = current {
        let _ = s.db.lock().unwrap().set_user_disabled(id, !u.disabled);
    }
    Redirect::to("/~admin/users").into_response()
}

async fn admin_user_toggle_admin(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
) -> Response {
    if require_admin(&s, &headers).is_none() {
        return (StatusCode::FORBIDDEN, "admin access required").into_response();
    }
    let current = {
        let db = s.db.lock().unwrap();
        db.user_by_id(id).ok().flatten()
    };
    if let Some(u) = current {
        let _ = s.db.lock().unwrap().set_user_admin(id, !u.is_admin);
    }
    Redirect::to("/~admin/users").into_response()
}

async fn admin_group_create(
    State(s): State<AppState>,
    headers: HeaderMap,
    Form(f): Form<NameForm>,
) -> Response {
    if require_admin(&s, &headers).is_none() {
        return (StatusCode::FORBIDDEN, "admin access required").into_response();
    }
    let _ = s.db.lock().unwrap().create_group(f.name.trim());
    Redirect::to("/~admin/users").into_response()
}

#[derive(Deserialize)]
struct GroupMemberForm {
    username: String,
}

async fn admin_group_add_member(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path(gid): Path<i64>,
    Form(f): Form<GroupMemberForm>,
) -> Response {
    if require_admin(&s, &headers).is_none() {
        return (StatusCode::FORBIDDEN, "admin access required").into_response();
    }
    let uid = {
        let db = s.db.lock().unwrap();
        db.user_by_name(f.username.trim())
            .ok()
            .flatten()
            .map(|u| u.id)
    };
    if let Some(uid) = uid {
        let _ = s.db.lock().unwrap().add_group_member(gid, uid);
    }
    Redirect::to("/~admin/users").into_response()
}

fn random_bytes(n: usize) -> Vec<u8> {
    use std::io::Read as _;
    let mut buf = vec![0u8; n];
    if let Ok(mut f) = std::fs::File::open("/dev/urandom") {
        let _ = f.read_exact(&mut buf);
    }
    buf
}

fn secret_key_bytes() -> [u8; 32] {
    if let Ok(hex) = std::env::var("WELD_SECRET_KEY") {
        if hex.len() == 64 {
            let mut key = [0u8; 32];
            let mut ok = true;
            for i in 0..32 {
                match u8::from_str_radix(&hex[2 * i..2 * i + 2], 16) {
                    Ok(b) => key[i] = b,
                    Err(_) => ok = false,
                }
            }
            if ok {
                return key;
            }
        }
    }
    static WARNED: std::sync::Once = std::sync::Once::new();
    WARNED.call_once(|| {
        tracing::warn!(
            "WELD_SECRET_KEY not set to 64 hex chars; using dev fallback key for secret encryption"
        );
    });
    use sha2::{Digest, Sha256};
    let digest = Sha256::digest(b"weld-dev-secret-key-change-me");
    let mut key = [0u8; 32];
    key.copy_from_slice(&digest);
    key
}

fn encrypt_secret(plain: &str) -> String {
    use aes_gcm::{aead::Aead as _, Aes256Gcm, KeyInit as _, Nonce};
    let cipher = Aes256Gcm::new_from_slice(&secret_key_bytes()).expect("32-byte key");
    let nonce_bytes = random_bytes(12);
    let nonce = Nonce::from_slice(&nonce_bytes);
    let ct = cipher
        .encrypt(nonce, plain.as_bytes())
        .expect("aes-gcm encrypt");
    let mut out = nonce_bytes;
    out.extend(ct);
    b64_encode_std(&out)
}

fn decrypt_secret(enc: &str) -> Option<String> {
    use aes_gcm::{aead::Aead as _, Aes256Gcm, KeyInit as _, Nonce};
    let raw = b64_decode(enc)?;
    if raw.len() < 13 {
        return None;
    }
    let cipher = Aes256Gcm::new_from_slice(&secret_key_bytes()).ok()?;
    let nonce = Nonce::from_slice(&raw[..12]);
    let pt = cipher.decrypt(nonce, &raw[12..]).ok()?;
    String::from_utf8(pt).ok()
}

async fn secrets_page(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path(name): Path<String>,
) -> Response {
    let user = current_user(&s, &headers);
    let p = match lookup_project(&s, &name) {
        Ok(p) => p,
        Err(e) => return err_page(&s, &headers, &e).into_response(),
    };
    let names = {
        let db = s.db.lock().unwrap();
        db.secret_names(p.id).unwrap_or_default()
    };
    let rows: String = names
        .iter()
        .map(|n| format!(
            "<tr><td>{}</td><td><form method='post' action='/projects/{}/~settings/secrets/delete'><input type='hidden' name='name' value='{}'><button class='ghost'>Delete</button></form></td></tr>",
            weld_web::esc(n),
            weld_web::esc(&p.path),
            weld_web::esc(n)
        ))
        .collect();
    let body = format!(
        "<div class='card'><h1>Secrets — {}</h1>\
<p class='muted'>Values are AES-GCM encrypted at rest (key from <code>WELD_SECRET_KEY</code>) and substituted as <code>@secret:name@</code> in build commands. They are masked in build logs and never sent to agents.</p>\
<form method='post' action='/projects/{}/~settings/secrets'>\
<div class='row'><label>Name</label><input name='name' required></div>\
<div class='row'><label>Value</label><input name='value' type='password' required></div>\
<button>Save secret</button></form>\
<table><thead><tr><th>Name</th><th></th></tr></thead><tbody>{rows}</tbody></table></div>",
        weld_web::esc(&p.path),
        weld_web::esc(&p.path)
    );
    Html(weld_web::page(
        "Secrets",
        user.as_ref().map(|u| u.name.as_str()),
        &body,
    ))
    .into_response()
}

#[derive(Deserialize)]
struct SecretForm {
    name: String,
    value: String,
}

async fn secret_save(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path(name): Path<String>,
    Form(f): Form<SecretForm>,
) -> Response {
    if current_user(&s, &headers).is_none() {
        return Redirect::to("/login").into_response();
    }
    let p = match lookup_project(&s, &name) {
        Ok(p) => p,
        Err(e) => return err_page(&s, &headers, &e).into_response(),
    };
    let enc = encrypt_secret(&f.value);
    let _ = s.db.lock().unwrap().set_secret(p.id, f.name.trim(), &enc);
    with_flash(
        Redirect::to(&format!("/projects/{}/~settings/secrets", p.path)).into_response(),
        "Secret saved",
    )
}

#[derive(Deserialize)]
struct SecretDeleteForm {
    name: String,
}

async fn secret_delete(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path(name): Path<String>,
    Form(f): Form<SecretDeleteForm>,
) -> Response {
    if current_user(&s, &headers).is_none() {
        return Redirect::to("/login").into_response();
    }
    let p = match lookup_project(&s, &name) {
        Ok(p) => p,
        Err(e) => return err_page(&s, &headers, &e).into_response(),
    };
    let _ = s.db.lock().unwrap().delete_secret(p.id, f.name.trim());
    Redirect::to(&format!("/projects/{}/~settings/secrets", p.path)).into_response()
}

async fn report_download(
    State(s): State<AppState>,
    Path((name, id, filename)): Path<(String, i64, String)>,
) -> Response {
    let p = match lookup_project(&s, &name) {
        Ok(p) => p,
        Err(_) => return (StatusCode::NOT_FOUND, "project not found").into_response(),
    };
    if filename.contains('/') || filename.contains("..") {
        return (StatusCode::BAD_REQUEST, "invalid filename").into_response();
    }
    let root = s
        .data_dir
        .join("site")
        .join("projects")
        .join(p.id.to_string())
        .join("builds")
        .join(format!("{id}-artifacts"))
        .join("reports");
    let mut found: Option<PathBuf> = None;
    if let Ok(kinds) = std::fs::read_dir(&root) {
        for kind in kinds.flatten() {
            let candidate = kind.path().join(&filename);
            if candidate.is_file() {
                found = Some(candidate);
                break;
            }
        }
    }
    let Some(path) = found else {
        return (StatusCode::NOT_FOUND, "report not found").into_response();
    };
    let content_type = if filename.ends_with(".xml") {
        "application/xml"
    } else if filename.ends_with(".md") {
        "text/markdown"
    } else if filename.ends_with(".html") {
        "text/html"
    } else {
        "application/octet-stream"
    };
    match std::fs::read(&path) {
        Ok(bytes) => ([(header::CONTENT_TYPE, content_type)], Bytes::from(bytes)).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

async fn import_page(State(s): State<AppState>, headers: HeaderMap) -> Response {
    let user = match current_user(&s, &headers) {
        Some(u) => u,
        None => return Redirect::to("/login").into_response(),
    };
    let body = "<div class='card'><h1>Import repository</h1>\
<p class='muted'>Clone any git URL (http/https/ssh/file path) into a new Weld project.</p>\
<form method='post' action='/~import'>\
<div class='row'><label>Project name</label><input name='name' required></div>\
<div class='row'><label>Repository URL</label><input name='url' required placeholder='https://github.com/org/repo.git'></div>\
<div class='row'><label>Description</label><input name='description'></div>\
<button>Import</button></form></div>";
    Html(weld_web::page("Import", Some(&user.name), body)).into_response()
}

#[derive(Deserialize)]
struct ImportForm {
    name: String,
    url: String,
    description: String,
}

async fn import_submit(
    State(s): State<AppState>,
    headers: HeaderMap,
    Form(f): Form<ImportForm>,
) -> Response {
    let user = match current_user(&s, &headers) {
        Some(u) => u,
        None => return Redirect::to("/login").into_response(),
    };
    let url = f.url.trim().to_string();
    if url.is_empty() || url.starts_with('-') {
        return err_page(&s, &headers, "invalid repository URL").into_response();
    }
    let project = {
        let db = s.db.lock().unwrap();
        db.create_project(f.name.trim(), None, f.description.trim())
    };
    let project = match project {
        Ok(p) => p,
        Err(e) => return err_page(&s, &headers, &e).into_response(),
    };
    let dest = weld_git::bare_path(&s.data_dir, project.id);
    let result = tokio::task::spawn_blocking({
        let url = url.clone();
        let dest = dest.clone();
        move || weld_git::fork_bare(std::path::Path::new(&url), &dest)
    })
    .await;
    // fork_bare clones from a local path; for URLs git clone handles both.
    match result {
        Ok(Ok(())) => {
            write_hook_files(&s.data_dir, s.port, project.id);
            let _ =
                s.db.lock()
                    .unwrap()
                    .audit(Some(user.id), "project.import", &project.path);
            Redirect::to(&format!("/projects/{}/~files", project.path)).into_response()
        }
        Ok(Err(e)) => err_page(&s, &headers, &format!("import clone failed: {e}")).into_response(),
        Err(e) => err_page(&s, &headers, &format!("import worker failed: {e}")).into_response(),
    }
}

fn urlencode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

fn oidc_configured() -> bool {
    !std::env::var("WELD_OIDC_ISSUER")
        .unwrap_or_default()
        .is_empty()
        && !std::env::var("WELD_OIDC_CLIENT_ID")
            .unwrap_or_default()
            .is_empty()
}

fn oidc_redirect_uri(headers: &HeaderMap) -> String {
    if let Ok(u) = std::env::var("WELD_OIDC_REDIRECT_URI") {
        if !u.is_empty() {
            return u;
        }
    }
    let host = headers
        .get(header::HOST)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("localhost:6610");
    format!("http://{host}/auth/oidc/callback")
}

fn oidc_discovery(issuer: &str) -> Result<serde_json::Value, String> {
    let url = format!(
        "{}/.well-known/openid-configuration",
        issuer.trim_end_matches('/')
    );
    ureq::get(&url)
        .call()
        .map_err(|e| e.to_string())?
        .into_json()
        .map_err(|e| e.to_string())
}

async fn oidc_login(headers: HeaderMap) -> Response {
    let issuer = std::env::var("WELD_OIDC_ISSUER").unwrap_or_default();
    let client_id = std::env::var("WELD_OIDC_CLIENT_ID").unwrap_or_default();
    if issuer.is_empty() || client_id.is_empty() {
        return (StatusCode::NOT_FOUND, "SSO is not configured").into_response();
    }
    let issuer2 = issuer.clone();
    let discovery = tokio::task::spawn_blocking(move || oidc_discovery(&issuer2)).await;
    let auth_endpoint = match discovery {
        Ok(Ok(v)) => v["authorization_endpoint"]
            .as_str()
            .unwrap_or_default()
            .to_string(),
        _ => return (StatusCode::BAD_GATEWAY, "OIDC discovery failed").into_response(),
    };
    let state_token = weld_auth::new_token();
    let redirect_uri = oidc_redirect_uri(&headers);
    let location = format!(
        "{auth_endpoint}?client_id={}&response_type=code&scope={}&redirect_uri={}&state={}",
        urlencode(&client_id),
        urlencode("openid profile email"),
        urlencode(&redirect_uri),
        urlencode(&state_token)
    );
    (
        StatusCode::SEE_OTHER,
        [
            (header::LOCATION, location),
            (
                header::SET_COOKIE,
                format!("weld_oidc_state={state_token}; HttpOnly; Path=/; SameSite=Lax"),
            ),
        ],
    )
        .into_response()
}

#[derive(Deserialize)]
struct OidcCallbackParam {
    code: Option<String>,
    state: Option<String>,
    error: Option<String>,
}

fn oidc_cookie(headers: &HeaderMap, name: &str) -> Option<String> {
    let raw = headers.get(header::COOKIE)?.to_str().ok()?;
    for part in raw.split(';') {
        let part = part.trim();
        if let Some(v) = part.strip_prefix(&format!("{name}=")) {
            return Some(v.to_string());
        }
    }
    None
}

fn b64url_decode(s: &str) -> Option<Vec<u8>> {
    b64_decode(&s.replace('-', "+").replace('_', "/"))
}

async fn oidc_callback(
    State(s): State<AppState>,
    headers: HeaderMap,
    Query(qp): Query<OidcCallbackParam>,
) -> Response {
    let issuer = std::env::var("WELD_OIDC_ISSUER").unwrap_or_default();
    let client_id = std::env::var("WELD_OIDC_CLIENT_ID").unwrap_or_default();
    let client_secret = std::env::var("WELD_OIDC_CLIENT_SECRET").unwrap_or_default();
    if issuer.is_empty() || client_id.is_empty() {
        return (StatusCode::NOT_FOUND, "SSO is not configured").into_response();
    }
    if qp.error.is_some() || qp.code.is_none() {
        return err_page(&s, &headers, "SSO login failed or was cancelled.").into_response();
    }
    let expected_state = oidc_cookie(&headers, "weld_oidc_state");
    if expected_state.is_none() || expected_state != qp.state {
        return err_page(&s, &headers, "SSO state mismatch.").into_response();
    }
    let code = qp.code.clone().unwrap();
    let redirect_uri = oidc_redirect_uri(&headers);
    let (id_token, jwks) = {
        let issuer2 = issuer.clone();
        let client_id2 = client_id.clone();
        let client_secret2 = client_secret.clone();
        let redirect2 = redirect_uri.clone();
        let exchanged =
            tokio::task::spawn_blocking(move || -> Result<(String, serde_json::Value), String> {
                let discovery = oidc_discovery(&issuer2)?;
                let token_endpoint = discovery["token_endpoint"]
                    .as_str()
                    .unwrap_or_default()
                    .to_string();
                let jwks_uri = discovery["jwks_uri"]
                    .as_str()
                    .unwrap_or_default()
                    .to_string();
                let resp: serde_json::Value = ureq::post(&token_endpoint)
                    .send_form(&[
                        ("grant_type", "authorization_code"),
                        ("code", code.as_str()),
                        ("redirect_uri", redirect2.as_str()),
                        ("client_id", client_id2.as_str()),
                        ("client_secret", client_secret2.as_str()),
                    ])
                    .map_err(|e| format!("token endpoint: {e}"))?
                    .into_json()
                    .map_err(|e| e.to_string())?;
                let id_token = resp["id_token"]
                    .as_str()
                    .ok_or("no id_token in response")?
                    .to_string();
                let jwks: serde_json::Value = ureq::get(&jwks_uri)
                    .call()
                    .map_err(|e| e.to_string())?
                    .into_json()
                    .map_err(|e| e.to_string())?;
                Ok((id_token, jwks))
            })
            .await;
        match exchanged {
            Ok(Ok(v)) => v,
            Ok(Err(e)) => {
                return err_page(&s, &headers, &format!("SSO token exchange failed: {e}"))
                    .into_response()
            }
            Err(e) => {
                return err_page(&s, &headers, &format!("SSO worker failed: {e}")).into_response()
            }
        }
    };
    // Verify RS256 id_token against JWKS.
    let claims = match verify_oidc_token(
        &id_token,
        &jwks,
        &issuer,
        &client_id,
        s.db.lock().unwrap().now_unix(),
    ) {
        Ok(c) => c,
        Err(e) => {
            return err_page(&s, &headers, &format!("SSO id_token invalid: {e}")).into_response()
        }
    };
    let email = claims["email"].as_str().unwrap_or("").to_string();
    if email.is_empty() {
        return err_page(&s, &headers, "SSO claims missing email.").into_response();
    }
    let user = {
        let db = s.db.lock().unwrap();
        match db.user_by_email(&email) {
            Ok(Some(u)) => u,
            Ok(None) => {
                let base_name = claims["preferred_username"]
                    .as_str()
                    .map(|n| n.to_string())
                    .unwrap_or_else(|| email.split('@').next().unwrap_or("user").to_string());
                let base_name: String = base_name
                    .chars()
                    .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
                    .collect();
                let base_name = if base_name.is_empty() {
                    "user".to_string()
                } else {
                    base_name
                };
                let name = {
                    let mut candidate = base_name.clone();
                    let mut n = 1;
                    while db.user_by_name(&candidate).ok().flatten().is_some() {
                        n += 1;
                        candidate = format!("{base_name}{n}");
                    }
                    candidate
                };
                let hash = weld_auth::hash_password(&weld_auth::new_token()).unwrap_or_default();
                match db.create_user(&name, &email, &hash) {
                    Ok(u) => u,
                    Err(e) => {
                        return err_page(
                            &s,
                            &headers,
                            &format!("could not provision SSO user: {e}"),
                        )
                        .into_response()
                    }
                }
            }
            Err(e) => return err_page(&s, &headers, &e).into_response(),
        }
    };
    let token = weld_auth::new_token();
    let _ = s.db.lock().unwrap().create_session(&token, user.id);
    session_redirect(&token, "/")
}

fn verify_oidc_token(
    token: &str,
    jwks: &serde_json::Value,
    issuer: &str,
    client_id: &str,
    now_unix: i64,
) -> Result<serde_json::Value, String> {
    use rsa::pkcs1v15::VerifyingKey;
    use rsa::signature::Verifier as _;
    let mut parts = token.split('.');
    let (header_b64, payload_b64, sig_b64) = (
        parts.next().ok_or("bad jwt")?,
        parts.next().ok_or("bad jwt")?,
        parts.next().ok_or("bad jwt")?,
    );
    let header_bytes = b64url_decode(header_b64).ok_or("bad jwt header encoding")?;
    let header: serde_json::Value =
        serde_json::from_slice(&header_bytes).map_err(|e| e.to_string())?;
    if header["alg"].as_str() != Some("RS256") {
        return Err("unsupported alg (expected RS256)".into());
    }
    let kid = header["kid"].as_str().unwrap_or_default();
    let keys = jwks["keys"].as_array().ok_or("jwks missing keys")?;
    let jwk = keys
        .iter()
        .find(|k| k["kid"].as_str().unwrap_or_default() == kid && k["kty"].as_str() == Some("RSA"))
        .ok_or("signing key not found in JWKS")?;
    let n_bytes =
        b64url_decode(jwk["n"].as_str().ok_or("jwk missing n")?).ok_or("bad n encoding")?;
    let e_bytes =
        b64url_decode(jwk["e"].as_str().ok_or("jwk missing e")?).ok_or("bad e encoding")?;
    // Build SPKI DER for the RSA public key (rsa 0.10 dropped BigUint).
    fn der_len(len: usize) -> Vec<u8> {
        if len < 128 {
            vec![len as u8]
        } else if len < 256 {
            vec![0x81, len as u8]
        } else {
            vec![0x82, (len >> 8) as u8, len as u8]
        }
    }
    fn der_tlv(tag: u8, content: &[u8]) -> Vec<u8> {
        let mut v = vec![tag];
        v.extend(der_len(content.len()));
        v.extend_from_slice(content);
        v
    }
    fn der_int(bytes: &[u8]) -> Vec<u8> {
        let mut content = Vec::new();
        if bytes.first().map(|b| b & 0x80 != 0).unwrap_or(false) {
            content.push(0);
        }
        content.extend_from_slice(bytes);
        der_tlv(0x02, &content)
    }
    let mut pkcs1 = der_int(&n_bytes);
    pkcs1.extend(der_int(&e_bytes));
    let pkcs1 = der_tlv(0x30, &pkcs1);
    let alg_id = vec![
        0x06, 0x09, 0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x01, 0x01, 0x05, 0x00,
    ];
    let mut bit_string = vec![0x00];
    bit_string.extend(pkcs1);
    let mut spki_body = der_tlv(0x30, &alg_id);
    spki_body.extend(der_tlv(0x03, &bit_string));
    let spki = der_tlv(0x30, &spki_body);
    let pubkey = {
        use rsa::pkcs8::DecodePublicKey as _;
        rsa::PublicKey::from_public_key_der(&spki).map_err(|e| e.to_string())?
    };
    let signing_input = format!("{header_b64}.{payload_b64}");
    let sig_bytes = b64url_decode(sig_b64).ok_or("bad signature encoding")?;
    let signature =
        rsa::pkcs1v15::Signature::try_from(sig_bytes.as_slice()).map_err(|e| e.to_string())?;
    let verifying_key = VerifyingKey::<sha2::Sha256>::new(pubkey);
    verifying_key
        .verify(signing_input.as_bytes(), &signature)
        .map_err(|e| format!("signature verification failed: {e}"))?;
    let payload_bytes = b64url_decode(payload_b64).ok_or("bad payload encoding")?;
    let claims: serde_json::Value =
        serde_json::from_slice(&payload_bytes).map_err(|e| e.to_string())?;
    if claims["iss"].as_str() != Some(issuer) {
        return Err("issuer mismatch".into());
    }
    let aud_ok = match &claims["aud"] {
        serde_json::Value::String(a) => a == client_id,
        serde_json::Value::Array(a) => a.iter().any(|v| v.as_str() == Some(client_id)),
        _ => false,
    };
    if !aud_ok {
        return Err("audience mismatch".into());
    }
    let exp = claims["exp"].as_i64().unwrap_or(0);
    if exp > 0 && now_unix > exp {
        return Err("token expired".into());
    }
    Ok(claims)
}

#[derive(Debug, Default)]
struct ParsedMail {
    from: String,
    subject: String,
    to: String,
    body: String,
}

/// Route a service-desk recipient: `servicedesk+<project-path>@domain`.
fn imap_route_project(to_header: &str) -> Option<String> {
    for addr in to_header.split(',') {
        let addr = addr.trim();
        let addr = match (addr.find('<'), addr.find('>')) {
            (Some(a), Some(b)) if b > a => &addr[a + 1..b],
            _ => addr.trim_matches('<').trim_matches('>'),
        };
        let local = addr.split('@').next().unwrap_or("");
        if let Some(rest) = local.strip_prefix("servicedesk+") {
            return Some(rest.to_string());
        }
    }
    None
}

fn decode_qp(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out: Vec<u8> = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'=' && i + 1 < bytes.len() {
            if bytes[i + 1] == b'\n' {
                i += 2;
                continue;
            }
            if i + 2 < bytes.len() {
                if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                    out.push(v);
                    i += 3;
                    continue;
                }
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn parse_mail(raw: &str) -> ParsedMail {
    let mut mail = ParsedMail::default();
    let (head, rest) = match raw.split_once("\r\n\r\n") {
        Some((h, b)) => (h.to_string(), b.to_string()),
        None => match raw.split_once("\n\n") {
            Some((h, b)) => (h.to_string(), b.to_string()),
            None => (raw.to_string(), String::new()),
        },
    };
    let mut headers: Vec<(String, String)> = Vec::new();
    for line in head.lines() {
        if (line.starts_with(' ') || line.starts_with('\t')) && !headers.is_empty() {
            let last = headers.last_mut().unwrap();
            last.1.push(' ');
            last.1.push_str(line.trim());
        } else if let Some((k, v)) = line.split_once(':') {
            headers.push((k.trim().to_ascii_lowercase(), v.trim().to_string()));
        }
    }
    let get = |name: &str| {
        headers
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.clone())
            .unwrap_or_default()
    };
    mail.from = get("from");
    mail.subject = get("subject");
    mail.to = get("to");
    let ctype_raw = get("content-type");
    let ctype = ctype_raw.to_ascii_lowercase();
    let mut body = rest.clone();
    if ctype.contains("multipart/") {
        if let Some(boundary) = ctype_raw
            .split("boundary=")
            .nth(1)
            .map(|b| b.trim().trim_matches('"').trim_end_matches(';').to_string())
        {
            for part in rest.split(&format!("--{boundary}")) {
                let (phead, pbody) = match part.split_once("\r\n\r\n") {
                    Some((h, b)) => (h.to_string(), b.to_string()),
                    None => match part.split_once("\n\n") {
                        Some((h, b)) => (h.to_string(), b.to_string()),
                        None => continue,
                    },
                };
                if phead.to_ascii_lowercase().contains("text/plain") {
                    body = if phead.to_ascii_lowercase().contains("base64") {
                        let cleaned: String =
                            pbody.chars().filter(|c| !c.is_whitespace()).collect();
                        b64_decode(&cleaned)
                            .map(|b| String::from_utf8_lossy(&b).into_owned())
                            .unwrap_or_default()
                    } else if phead.to_ascii_lowercase().contains("quoted-printable") {
                        decode_qp(&pbody)
                    } else {
                        pbody
                    };
                    break;
                }
            }
        }
    } else if get("content-transfer-encoding")
        .to_ascii_lowercase()
        .contains("quoted-printable")
    {
        body = decode_qp(&body);
    }
    mail.body = body.trim().to_string();
    mail
}

fn imap_read_until_tag(
    reader: &mut std::io::BufReader<std::net::TcpStream>,
    tag: &str,
    literal_sink: &mut Vec<u8>,
) -> Result<String, String> {
    use std::io::BufRead as _;
    let mut all = String::new();
    loop {
        let mut line = String::new();
        let n = reader.read_line(&mut line).map_err(|e| e.to_string())?;
        if n == 0 {
            return Err("imap connection closed".into());
        }
        // Literal `{n}` at end of line: read exactly n bytes.
        if let Some(open) = line.rfind('{') {
            if line.trim_end().ends_with('}') {
                let len_str = line[open + 1..].trim().trim_end_matches('}');
                if let Ok(len) = len_str.parse::<usize>() {
                    let mut buf = vec![0u8; len];
                    use std::io::Read as _;
                    reader.read_exact(&mut buf).map_err(|e| e.to_string())?;
                    literal_sink.extend_from_slice(&buf);
                    all.push_str(&line);
                    // The remainder of the FETCH response line (e.g. ")")
                    // arrives as its own line; read and buffer it.
                    let mut rest = String::new();
                    let _ = reader.read_line(&mut rest);
                    all.push_str(&rest);
                    continue;
                }
            }
        }
        let done = line.starts_with(&format!("{tag} "));
        all.push_str(&line);
        if done {
            return Ok(all);
        }
    }
}

fn imap_poll_once(state: &AppState) -> Result<usize, String> {
    use std::io::Write as _;
    let host = std::env::var("WELD_IMAP_HOST").unwrap_or_default();
    if host.is_empty() {
        return Ok(0);
    }
    let port: u16 = std::env::var("WELD_IMAP_PORT")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(143);
    let user = std::env::var("WELD_IMAP_USER").unwrap_or_default();
    let pass = std::env::var("WELD_IMAP_PASS").unwrap_or_default();
    let fallback_project = std::env::var("WELD_SERVICEDESK_PROJECT").unwrap_or_default();
    let mut stream =
        std::net::TcpStream::connect((host.as_str(), port)).map_err(|e| e.to_string())?;
    let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(15)));
    let mut reader = std::io::BufReader::new(stream.try_clone().map_err(|e| e.to_string())?);
    let mut sink: Vec<u8> = Vec::new();
    // Greeting line.
    {
        use std::io::BufRead as _;
        let mut g = String::new();
        let _ = reader.read_line(&mut g);
    }
    let mut tag_counter = 0u32;
    let mut cmd = |stream: &mut std::net::TcpStream,
                   reader: &mut std::io::BufReader<std::net::TcpStream>,
                   cmd_str: &str,
                   sink: &mut Vec<u8>|
     -> Result<String, String> {
        tag_counter += 1;
        let tag = format!("a{tag_counter}");
        stream
            .write_all(format!("{tag} {cmd_str}\r\n").as_bytes())
            .map_err(|e| e.to_string())?;
        imap_read_until_tag(reader, &tag, sink)
    };
    cmd(
        &mut stream,
        &mut reader,
        &format!("LOGIN \"{user}\" \"{pass}\""),
        &mut sink,
    )?;
    cmd(&mut stream, &mut reader, "SELECT INBOX", &mut sink)?;
    sink.clear();
    let search_resp = cmd(&mut stream, &mut reader, "SEARCH UNSEEN", &mut sink)?;
    let mut ids: Vec<String> = Vec::new();
    for line in search_resp.lines() {
        if let Some(rest) = line.strip_prefix("* SEARCH") {
            ids.extend(rest.split_whitespace().map(|s| s.to_string()));
        }
    }
    let author_id = {
        let db = state.db.lock().unwrap();
        db.system_user("service-desk")?.id
    };
    let mut created = 0;
    for id in &ids {
        sink.clear();
        let _ = cmd(
            &mut stream,
            &mut reader,
            &format!("FETCH {id} (RFC822)"),
            &mut sink,
        );
        let raw = String::from_utf8_lossy(&sink).into_owned();
        if raw.is_empty() {
            continue;
        }
        let mail = parse_mail(&raw);
        let project_path = imap_route_project(&mail.to).unwrap_or_else(|| fallback_project.clone());
        if project_path.is_empty() {
            continue;
        }
        let project = {
            let db = state.db.lock().unwrap();
            db.project_by_path(&project_path).ok().flatten()
        };
        let Some(project) = project else { continue };
        let title = if mail.subject.is_empty() {
            "(no subject)".to_string()
        } else {
            mail.subject.clone()
        };
        let body = format!("From: {}\n\n{}", mail.from, mail.body);
        let _ = state.db.lock().unwrap().create_issue(
            project.id,
            &title,
            &body,
            "service-desk",
            author_id,
        );
        created += 1;
        let _ = cmd(
            &mut stream,
            &mut reader,
            &format!("STORE {id} +FLAGS (\\Seen)"),
            &mut sink,
        );
    }
    let _ = cmd(&mut stream, &mut reader, "LOGOUT", &mut sink);
    Ok(created)
}

async fn imap_loop(state: AppState) {
    let interval: u64 = std::env::var("WELD_IMAP_INTERVAL_SECS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(60);
    loop {
        tokio::time::sleep(std::time::Duration::from_secs(interval.max(5))).await;
        let st = state.clone();
        match tokio::task::spawn_blocking(move || imap_poll_once(&st)).await {
            Ok(Ok(0)) => {}
            Ok(Ok(n)) => tracing::info!(target: "weld::imap", "created {n} service-desk issues"),
            Ok(Err(e)) => tracing::warn!(target: "weld::imap", "poll failed: {e}"),
            Err(e) => tracing::warn!(target: "weld::imap", "poll worker failed: {e}"),
        }
    }
}

#[cfg(test)]
mod imap_tests {
    use super::*;

    #[test]
    fn plus_addressing_routing() {
        assert_eq!(
            imap_route_project("Help Desk <servicedesk+team/support@x.io>"),
            Some("team/support".to_string())
        );
        assert_eq!(imap_route_project("someone@x.io"), None);
    }

    #[test]
    fn mail_parsing_qp_and_multipart() {
        let raw = "From: Customer <c@x.io>\r\nTo: servicedesk+demo@localhost\r\nSubject: Cant log in\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Transfer-Encoding: quoted-printable\r\n\r\nHello=20Weld=21\r\nSecond line\r\n";
        let m = parse_mail(raw);
        assert_eq!(m.subject, "Cant log in");
        assert!(m.body.contains("Hello Weld!"), "body={}", m.body);
        let mp = "From: a@b.c\r\nTo: servicedesk+demo@localhost\r\nSubject: MP\r\nContent-Type: multipart/alternative; boundary=BB\r\n\r\n--BB\r\nContent-Type: text/plain\r\n\r\nplain body\r\n--BB--\r\n";
        let m2 = parse_mail(mp);
        assert_eq!(m2.body.trim(), "plain body");
    }
}

// ---- RubyGems (Marshal encoder + registry endpoints) ----

#[derive(Clone)]
enum MVal {
    Nil,
    Bool(bool),
    Int(i64),
    Str(String),
    Sym(String),
    Arr(Vec<MVal>),
    Hash(Vec<(MVal, MVal)>),
    UserDef(String, Vec<u8>),
    UserTag(String, Box<MVal>),
    Obj(String, Vec<(String, MVal)>),
}

struct MarshalWriter {
    out: Vec<u8>,
    symbols: Vec<String>,
}

impl MarshalWriter {
    fn new() -> Self {
        MarshalWriter {
            out: vec![4, 8],
            symbols: Vec::new(),
        }
    }
    fn enc_long(&mut self, v: i64) {
        if v == 0 {
            self.out.push(0);
        } else if (1..=122).contains(&v) {
            self.out.push((v + 5) as u8);
        } else if (-123..0).contains(&v) {
            self.out.push((v - 5) as u8);
        } else if v > 0 {
            let bytes = v.to_le_bytes();
            let n = if v < 256 {
                1
            } else if v < 65536 {
                2
            } else if v < 16_777_216 {
                3
            } else {
                4
            };
            self.out.push(n as u8);
            self.out.extend_from_slice(&bytes[..n]);
        } else {
            // negative beyond -123: count byte = -(bytes needed)
            let mut n = 1usize;
            while n < 8 && v < -(1i64 << (8 * n - 1)) {
                n += 1;
            }
            self.out.push((256 - n) as u8);
            self.out.extend_from_slice(&v.to_le_bytes()[..n]);
        }
    }
    fn write_symbol(&mut self, name: &str) {
        if let Some(idx) = self.symbols.iter().position(|s| s == name) {
            self.out.push(b';');
            self.enc_long(idx as i64);
        } else {
            self.out.push(b':');
            self.enc_long(name.len() as i64);
            self.out.extend_from_slice(name.as_bytes());
            self.symbols.push(name.to_string());
        }
    }
    fn write_val(&mut self, v: &MVal) {
        match v {
            MVal::Nil => self.out.push(b'0'),
            MVal::Bool(true) => self.out.push(b'T'),
            MVal::Bool(false) => self.out.push(b'F'),
            MVal::Int(i) => {
                self.out.push(b'i');
                self.enc_long(*i);
            }
            MVal::Str(s) => {
                self.out.push(b'I');
                self.out.push(b'"');
                self.enc_long(s.len() as i64);
                self.out.extend_from_slice(s.as_bytes());
                self.enc_long(1);
                self.write_symbol("E");
                self.out.push(b'T');
            }
            MVal::Sym(s) => self.write_symbol(s),
            MVal::Arr(items) => {
                self.out.push(b'[');
                self.enc_long(items.len() as i64);
                for it in items {
                    self.write_val(it);
                }
            }
            MVal::Hash(pairs) => {
                self.out.push(b'{');
                self.enc_long(pairs.len() as i64);
                for (k, val) in pairs {
                    self.write_val(k);
                    self.write_val(val);
                }
            }
            MVal::UserDef(class, payload) => {
                self.out.push(b'u');
                self.write_symbol(class);
                self.enc_long(payload.len() as i64);
                self.out.extend_from_slice(payload);
            }
            MVal::UserTag(class, inner) => {
                self.out.push(b'U');
                self.write_symbol(class);
                self.write_val(inner);
            }
            MVal::Obj(class, ivars) => {
                self.out.push(b'o');
                self.write_symbol(class);
                self.enc_long(ivars.len() as i64);
                for (name, val) in ivars {
                    self.write_symbol(name);
                    self.write_val(val);
                }
            }
        }
    }
}

fn marshal_dump(v: &MVal) -> Vec<u8> {
    let mut w = MarshalWriter::new();
    w.write_val(v);
    w.out
}

fn gem_version_val(version: &str) -> MVal {
    MVal::UserTag(
        "Gem::Version".to_string(),
        Box::new(MVal::Arr(vec![MVal::Str(version.to_string())])),
    )
}

fn gem_requirement_val(reqs: &[(String, String)]) -> MVal {
    let pairs: Vec<MVal> = reqs
        .iter()
        .map(|(op, ver)| MVal::Arr(vec![MVal::Str(op.clone()), gem_version_val(ver)]))
        .collect();
    MVal::UserTag(
        "Gem::Requirement".to_string(),
        Box::new(MVal::Arr(vec![MVal::Arr(pairs)])),
    )
}

fn parse_requirement(s: &str) -> Vec<(String, String)> {
    let s = s.trim();
    if s.is_empty() {
        return vec![(">=".to_string(), "0".to_string())];
    }
    s.split(',')
        .map(|part| {
            let part = part.trim();
            for op in ["~>", ">=", "<=", "!=", "==", ">", "<", "="] {
                if let Some(rest) = part.strip_prefix(op) {
                    let v = rest.trim();
                    return (
                        if op == "=" {
                            "=".to_string()
                        } else {
                            op.to_string()
                        },
                        v.to_string(),
                    );
                }
            }
            ("=".to_string(), part.to_string())
        })
        .collect()
}

#[derive(Debug, Clone, Default)]
struct GemMeta {
    name: String,
    version: String,
    platform: String,
    summary: String,
    description: String,
    authors: Vec<String>,
    email: String,
    homepage: String,
    licenses: Vec<String>,
    dependencies: Vec<(String, Vec<(String, String)>)>,
    files: Vec<String>,
    required_ruby_version: String,
}

fn yaml_str(v: &serde_yaml::Value) -> String {
    match v {
        serde_yaml::Value::String(s) => s.clone(),
        serde_yaml::Value::Number(n) => n.to_string(),
        _ => String::new(),
    }
}

fn yaml_get<'a>(v: &'a serde_yaml::Value, key: &str) -> Option<&'a serde_yaml::Value> {
    match v {
        serde_yaml::Value::Mapping(m) => m.get(serde_yaml::Value::String(key.to_string())),
        serde_yaml::Value::Tagged(t) => yaml_get(&t.value, key),
        _ => None,
    }
}

fn untag(v: &serde_yaml::Value) -> &serde_yaml::Value {
    match v {
        serde_yaml::Value::Tagged(t) => untag(&t.value),
        other => other,
    }
}

fn parse_gem_metadata(yaml_text: &str) -> GemMeta {
    let mut meta = GemMeta {
        platform: "ruby".to_string(),
        ..Default::default()
    };
    let Ok(root) = serde_yaml::from_str::<serde_yaml::Value>(yaml_text) else {
        return meta;
    };
    let get = |k: &str| yaml_get(&root, k).map(yaml_str).unwrap_or_default();
    meta.name = get("name");
    // `version:` is a tagged Gem::Version object in real gemspec YAML.
    meta.version = yaml_get(&root, "version")
        .and_then(|v| yaml_get(v, "version"))
        .map(yaml_str)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| get("version"));
    meta.summary = get("summary");
    meta.description = get("description");
    meta.email = get("email");
    meta.homepage = get("homepage");
    if let Some(arr) = yaml_get(&root, "authors").and_then(|v| untag(v).as_sequence()) {
        meta.authors = arr.iter().map(yaml_str).filter(|s| !s.is_empty()).collect();
    }
    if let Some(arr) = yaml_get(&root, "licenses").and_then(|v| untag(v).as_sequence()) {
        meta.licenses = arr.iter().map(yaml_str).filter(|s| !s.is_empty()).collect();
    }
    if let Some(arr) = yaml_get(&root, "files").and_then(|v| untag(v).as_sequence()) {
        meta.files = arr.iter().map(yaml_str).filter(|s| !s.is_empty()).collect();
    }
    let platform = get("platform");
    if !platform.is_empty() {
        meta.platform = platform;
    }
    meta.required_ruby_version = get("required_ruby_version");
    if let Some(deps) = yaml_get(&root, "dependencies").and_then(|v| untag(v).as_sequence()) {
        for dep in deps {
            let dep = untag(dep);
            let dname = yaml_get(dep, "name").map(yaml_str).unwrap_or_default();
            if dname.is_empty() {
                continue;
            }
            let mut reqs: Vec<(String, String)> = Vec::new();
            if let Some(req_root) = yaml_get(dep, "requirement") {
                if let Some(reqs_val) =
                    yaml_get(untag(req_root), "requirements").and_then(|v| untag(v).as_sequence())
                {
                    for pair in reqs_val {
                        if let Some(pair) = untag(pair).as_sequence() {
                            if pair.len() >= 2 {
                                let op = yaml_str(untag(&pair[0]));
                                let ver_obj = untag(&pair[1]);
                                let ver = yaml_get(ver_obj, "version")
                                    .map(yaml_str)
                                    .unwrap_or_default();
                                if !ver.is_empty() {
                                    reqs.push((op, ver));
                                }
                            }
                        }
                    }
                }
            }
            if reqs.is_empty() {
                reqs.push((">=".to_string(), "0".to_string()));
            }
            meta.dependencies.push((dname, reqs));
        }
    }
    meta
}

/// Read one entry from a tar archive bytes (ustar): returns (name, bytes) list.
fn tar_entries(data: &[u8]) -> Vec<(String, Vec<u8>)> {
    let mut out = Vec::new();
    let mut pos = 0usize;
    while pos + 512 <= data.len() {
        let header = &data[pos..pos + 512];
        if header.iter().all(|b| *b == 0) {
            break;
        }
        let name = String::from_utf8_lossy(&header[0..100])
            .trim_end_matches('\0')
            .to_string();
        let size_str = String::from_utf8_lossy(&header[124..136]);
        let size = usize::from_str_radix(size_str.trim().trim_matches('\0'), 8).unwrap_or(0);
        let data_start = pos + 512;
        if data_start + size > data.len() {
            break;
        }
        out.push((name, data[data_start..data_start + size].to_vec()));
        pos = data_start + size.div_ceil(512) * 512;
    }
    out
}

fn gem_metadata_of(gem_bytes: &[u8]) -> Option<GemMeta> {
    use std::io::Read as _;
    for (name, bytes) in tar_entries(gem_bytes) {
        if name.trim_start_matches("./") == "metadata.gz" {
            let mut decoder = flate2::read::GzDecoder::new(&bytes[..]);
            let mut text = String::new();
            if decoder.read_to_string(&mut text).is_ok() {
                return Some(parse_gem_metadata(&text));
            }
        }
    }
    None
}

fn gem_full_name(meta: &GemMeta) -> String {
    if meta.platform.is_empty() || meta.platform == "ruby" {
        format!("{}-{}", meta.name, meta.version)
    } else {
        format!("{}-{}-{}", meta.name, meta.version, meta.platform)
    }
}

fn gem_spec_mval(meta: &GemMeta) -> MVal {
    let deps: Vec<MVal> = meta
        .dependencies
        .iter()
        .map(|(dname, reqs)| {
            let req = gem_requirement_val(reqs);
            MVal::Obj(
                "Gem::Dependency".to_string(),
                vec![
                    ("@name".to_string(), MVal::Str(dname.clone())),
                    ("@requirement".to_string(), req.clone()),
                    ("@type".to_string(), MVal::Sym("runtime".to_string())),
                    ("@prerelease".to_string(), MVal::Bool(false)),
                    ("@version_requirements".to_string(), req),
                ],
            )
        })
        .collect();
    let ruby_req = if meta.required_ruby_version.is_empty() {
        gem_requirement_val(&[(">=".to_string(), "0".to_string())])
    } else {
        gem_requirement_val(&parse_requirement(&meta.required_ruby_version))
    };
    let fields = vec![
        MVal::Str("3.3.0".to_string()),
        MVal::Int(4),
        MVal::Str(meta.name.clone()),
        gem_version_val(&meta.version),
        MVal::Str("2026-01-01".to_string()),
        MVal::Str(meta.summary.clone()),
        ruby_req.clone(),
        gem_requirement_val(&[(">=".to_string(), "0".to_string())]),
        MVal::Nil,
        MVal::Arr(deps),
        MVal::Str(String::new()),
        MVal::Str(meta.email.clone()),
        MVal::Arr(meta.authors.iter().map(|a| MVal::Str(a.clone())).collect()),
        MVal::Str(meta.description.clone()),
        MVal::Str(meta.homepage.clone()),
        MVal::Bool(true),
        MVal::Str("ruby".to_string()),
        MVal::Arr(meta.licenses.iter().map(|l| MVal::Str(l.clone())).collect()),
        MVal::Hash(vec![]),
    ];
    MVal::UserDef(
        "Gem::Specification".to_string(),
        marshal_dump(&MVal::Arr(fields)),
    )
}

fn zlib_bytes(data: &[u8]) -> Vec<u8> {
    use std::io::Write as _;
    let mut enc = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    let _ = enc.write_all(data);
    enc.finish().unwrap_or_default()
}

fn gzip_bytes(data: &[u8]) -> Vec<u8> {
    use std::io::Write as _;
    let mut enc = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    let _ = enc.write_all(data);
    enc.finish().unwrap_or_default()
}

fn gem_auth(s: &AppState, headers: &HeaderMap) -> Option<weld_db::User> {
    if let Some(u) = basic_auth_user(s, headers) {
        return Some(u);
    }
    // Raw api-key style Authorization: <access-token> or user:password.
    let raw = headers.get(header::AUTHORIZATION)?.to_str().ok()?;
    let db = s.db.lock().ok()?;
    let by_token = db
        .user_by_access_token(&sha256_hex(raw.trim().as_bytes()))
        .ok()?;
    by_token.filter(|u| !u.disabled)
}

async fn gem_push(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path(name): Path<String>,
    mut multipart: axum::extract::Multipart,
) -> Response {
    if gem_auth(&s, &headers).is_none() {
        return (StatusCode::UNAUTHORIZED, "authentication required").into_response();
    }
    let p = match lookup_project(&s, &name) {
        Ok(p) => p,
        Err(_) => return (StatusCode::NOT_FOUND, "project not found").into_response(),
    };
    let mut gem_bytes: Vec<u8> = Vec::new();
    while let Some(field) = multipart.next_field().await.unwrap_or(None) {
        if field.name() == Some("gem") {
            gem_bytes = field.bytes().await.map(|b| b.to_vec()).unwrap_or_default();
        }
    }
    if gem_bytes.is_empty() {
        return (StatusCode::BAD_REQUEST, "no gem file uploaded").into_response();
    }
    let Some(meta) = gem_metadata_of(&gem_bytes) else {
        return (StatusCode::BAD_REQUEST, "could not parse gem metadata").into_response();
    };
    if meta.name.is_empty() || meta.version.is_empty() {
        return (StatusCode::BAD_REQUEST, "gem metadata missing name/version").into_response();
    }
    let filename = format!("{}.gem", gem_full_name(&meta));
    match store_pack(
        &s,
        p.id,
        "gem",
        &meta.name.to_ascii_lowercase(),
        &meta.version,
        &filename,
        &gem_bytes,
    ) {
        Ok(_) => axum::Json(
            serde_json::json!({"message": format!("Successfully registered gem: {}", filename)}),
        )
        .into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e).into_response(),
    }
}

fn gem_metas_for(s: &AppState, project_id: i64) -> Vec<(GemMeta, weld_db::Pack)> {
    let packs = {
        let db = s.db.lock().unwrap();
        db.list_packs(Some(project_id), Some("gem"), None)
            .unwrap_or_default()
    };
    let mut out = Vec::new();
    for pk in packs {
        if pk.filename.ends_with(".gem") {
            if let Ok(bytes) = std::fs::read(blob_path(&s.data_dir, project_id, &pk.blob_sha256)) {
                if let Some(meta) = gem_metadata_of(&bytes) {
                    out.push((meta, pk));
                }
            }
        }
    }
    out
}

async fn gem_specs(State(s): State<AppState>, Path(name): Path<String>) -> Response {
    gem_specs_impl(s, name, false).await
}

async fn gem_specs_latest(State(s): State<AppState>, Path(name): Path<String>) -> Response {
    gem_specs_impl(s, name, true).await
}

async fn gem_specs_impl(s: AppState, name: String, latest_only: bool) -> Response {
    let p = match lookup_project(&s, &name) {
        Ok(p) => p,
        Err(_) => return (StatusCode::NOT_FOUND, "project not found").into_response(),
    };
    let mut metas: Vec<GemMeta> = gem_metas_for(&s, p.id)
        .into_iter()
        .map(|(m, _)| m)
        .collect();
    if latest_only {
        let mut by_name: std::collections::HashMap<String, GemMeta> =
            std::collections::HashMap::new();
        for m in metas.drain(..) {
            let key = m.name.to_ascii_lowercase();
            let replace = match by_name.get(&key) {
                None => true,
                Some(existing) => {
                    m.version > existing.version
                        && !m.version.contains(|c: char| c.is_ascii_alphabetic())
                }
            };
            if replace {
                by_name.insert(key, m);
            }
        }
        metas = by_name.into_values().collect();
    }
    let entries: Vec<MVal> = metas
        .iter()
        .map(|m| {
            MVal::Arr(vec![
                MVal::Str(m.name.clone()),
                gem_version_val(&m.version),
                MVal::Str(m.platform.clone()),
            ])
        })
        .collect();
    let body = gzip_bytes(&marshal_dump(&MVal::Arr(entries)));
    (
        [(header::CONTENT_TYPE, "application/octet-stream")],
        Bytes::from(body),
    )
        .into_response()
}

async fn gem_quick_index(State(s): State<AppState>, Path(name): Path<String>) -> Response {
    let p = match lookup_project(&s, &name) {
        Ok(p) => p,
        Err(_) => return (StatusCode::NOT_FOUND, "project not found").into_response(),
    };
    let names: Vec<MVal> = gem_metas_for(&s, p.id)
        .iter()
        .map(|(m, _)| MVal::Str(gem_full_name(m)))
        .collect();
    let body = zlib_bytes(&marshal_dump(&MVal::Arr(names)));
    (
        [(header::CONTENT_TYPE, "application/octet-stream")],
        Bytes::from(body),
    )
        .into_response()
}

async fn gem_quick_spec(
    State(s): State<AppState>,
    Path((name, full)): Path<(String, String)>,
) -> Response {
    let p = match lookup_project(&s, &name) {
        Ok(p) => p,
        Err(_) => return (StatusCode::NOT_FOUND, "project not found").into_response(),
    };
    for (meta, _pk) in gem_metas_for(&s, p.id) {
        if gem_full_name(&meta) == full.trim_end_matches(".gemspec.rz") {
            let body = zlib_bytes(&marshal_dump(&gem_spec_mval(&meta)));
            return (
                [(header::CONTENT_TYPE, "application/octet-stream")],
                Bytes::from(body),
            )
                .into_response();
        }
    }
    (StatusCode::NOT_FOUND, "gemspec not found").into_response()
}

async fn gem_download(
    State(s): State<AppState>,
    Path((name, file)): Path<(String, String)>,
) -> Response {
    let p = match lookup_project(&s, &name) {
        Ok(p) => p,
        Err(_) => return (StatusCode::NOT_FOUND, "project not found").into_response(),
    };
    let pack = {
        let db = s.db.lock().unwrap();
        db.pack_by_filename(p.id, &file).ok().flatten()
    };
    let Some(pack) = pack else {
        return (StatusCode::NOT_FOUND, "gem not found").into_response();
    };
    match std::fs::read(blob_path(&s.data_dir, p.id, &pack.blob_sha256)) {
        Ok(bytes) => (
            [(header::CONTENT_TYPE, "application/octet-stream")],
            Bytes::from(bytes),
        )
            .into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

/// Status pill (designs.here badge): colour by state name.
fn badge_html(state: &str) -> String {
    let cls = match state {
        "success" | "merged" | "Released" => "dh-badge--green",
        "failed" | "cancelled" => "dh-badge--red",
        "running" | "queued" => "dh-badge--amber",
        "open" | "Open" | "Committed" => "dh-badge--blue",
        _ => "",
    };
    format!(
        "<span class='dh-badge {}'>{}</span>",
        cls,
        weld_web::esc(state)
    )
}

/// Status dot + label (designs.here status-dot) for build states.
fn status_dot_html(state: &str) -> String {
    let ds = match state {
        "success" => "live",
        "running" | "queued" => "wait",
        "failed" | "cancelled" => "down",
        _ => "off",
    };
    format!(
        "<span class='dh-status' data-state='{ds}'>{}</span>",
        weld_web::esc(state)
    )
}

fn with_flash(mut resp: Response, msg: &str) -> Response {
    resp.headers_mut().append(
        header::SET_COOKIE,
        axum::http::HeaderValue::from_str(&format!(
            "weld_flash={}; Path=/; SameSite=Lax",
            urlencode(msg)
        ))
        .unwrap_or_else(|_| axum::http::HeaderValue::from_static("weld_flash=ok; Path=/")),
    );
    resp
}

async fn api_palette(
    State(s): State<AppState>,
    headers: HeaderMap,
    Query(qp): Query<SearchParam>,
) -> Response {
    if api_auth(&s, &headers).is_none() {
        return (
            StatusCode::UNAUTHORIZED,
            axum::Json(serde_json::json!({"groups":[]})),
        )
            .into_response();
    }
    let q = qp.q.clone().unwrap_or_default().to_ascii_lowercase();
    let (projects, issues, pulls) = {
        let db = s.db.lock().unwrap();
        (
            db.list_projects().unwrap_or_default(),
            db.list_issues(None).unwrap_or_default(),
            db.list_pulls(None).unwrap_or_default(),
        )
    };
    let path_of = |pid: i64| {
        projects
            .iter()
            .find(|p| p.id == pid)
            .map(|p| p.path.clone())
            .unwrap_or_default()
    };
    let item = |title: String, url: String, hint: &str, icon: &str| serde_json::json!({"title": title, "url": url, "hint": hint, "icon": icon});
    let mut groups: Vec<serde_json::Value> = Vec::new();
    let proj_items: Vec<_> = projects
        .iter()
        .filter(|p| q.is_empty() || p.path.to_ascii_lowercase().contains(&q))
        .take(8)
        .map(|p| {
            item(
                p.path.clone(),
                format!("/projects/{}", p.path),
                "project",
                "▦",
            )
        })
        .collect();
    if !proj_items.is_empty() {
        groups.push(serde_json::json!({"label": "Projects", "items": proj_items}));
    }
    if !q.is_empty() {
        let issue_items: Vec<_> = issues
            .iter()
            .filter(|i| i.title.to_ascii_lowercase().contains(&q))
            .take(8)
            .map(|i| {
                item(
                    format!("#{} {}", i.number, i.title),
                    format!("/projects/{}/~issues/{}", path_of(i.project_id), i.number),
                    "issue",
                    "◎",
                )
            })
            .collect();
        if !issue_items.is_empty() {
            groups.push(serde_json::json!({"label": "Issues", "items": issue_items}));
        }
        let pull_items: Vec<_> = pulls
            .iter()
            .filter(|pr| pr.title.to_ascii_lowercase().contains(&q))
            .take(8)
            .map(|pr| {
                item(
                    format!("#{} {}", pr.number, pr.title),
                    format!("/projects/{}/~pulls/{}", path_of(pr.project_id), pr.number),
                    "pull request",
                    "⑂",
                )
            })
            .collect();
        if !pull_items.is_empty() {
            groups.push(serde_json::json!({"label": "Pull Requests", "items": pull_items}));
        }
        let mut file_items = Vec::new();
        for p in &projects {
            if file_items.len() >= 10 {
                break;
            }
            let bare = weld_git::bare_path(&s.data_dir, p.id);
            if let Ok(files) = weld_search::search_files(&bare, "HEAD", &q) {
                for f in files.iter().take(10 - file_items.len()) {
                    file_items.push(item(
                        format!("{}/{}", p.path, f),
                        format!("/projects/{}/~files/{}", p.path, f),
                        "file",
                        "▤",
                    ));
                }
            }
        }
        if !file_items.is_empty() {
            groups.push(serde_json::json!({"label": "Files", "items": file_items}));
        }
    }
    let commands: Vec<serde_json::Value> = [
        ("New project", "/projects/new"),
        ("Import repository", "/~import"),
        ("Notifications", "/~notifications"),
        ("Dashboards", "/~dashboards"),
        ("Builds", "/~builds"),
        ("Packages", "/~packages"),
        ("Workspaces", "/~workspaces"),
        ("Code search", "/~code-search/text"),
        ("AI assistant", "/~ai"),
        ("Administration", "/~admin/users"),
        ("Your profile", "/~profile"),
    ]
    .iter()
    .filter(|(title, _)| q.is_empty() || title.to_ascii_lowercase().contains(&q))
    .map(|(title, url)| item(title.to_string(), url.to_string(), "command", "⌘"))
    .collect();
    if !commands.is_empty() {
        groups.push(serde_json::json!({"label": "Commands", "items": commands}));
    }
    axum::Json(serde_json::json!({"groups": groups})).into_response()
}

// ---- JSON API for the Svelte SPA ----

fn user_json(u: &weld_db::User) -> serde_json::Value {
    serde_json::json!({"id": u.id, "name": u.name, "email": u.email, "is_admin": u.is_admin, "totp_enabled": u.totp_enabled})
}

fn json_err(status: StatusCode, msg: &str) -> Response {
    (status, axum::Json(serde_json::json!({"error": msg}))).into_response()
}

fn api_current_user(s: &AppState, headers: &HeaderMap) -> Result<weld_db::User, Response> {
    api_auth(s, headers)
        .ok_or_else(|| json_err(StatusCode::UNAUTHORIZED, "authentication required"))
}

#[derive(Deserialize)]
struct AuthForm {
    name: Option<String>,
    email: Option<String>,
    password: String,
}

fn wildcard_match(pattern: &str, text: &str) -> bool {
    let p: Vec<char> = pattern.chars().collect();
    let t: Vec<char> = text.chars().collect();
    let (mut pi, mut ti) = (0usize, 0usize);
    let (mut star, mut mark): (Option<usize>, usize) = (None, 0);
    while ti < t.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == t[ti]) {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star = Some(pi);
            mark = ti;
            pi += 1;
        } else if let Some(st) = star {
            pi = st + 1;
            mark += 1;
            ti = mark;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

fn email_domain_allowed(pattern: &str, email: &str) -> bool {
    let pat = pattern.trim().to_lowercase();
    if pat.is_empty() || pat == "*" {
        return true;
    }
    let dom = email.rsplit('@').next().unwrap_or("").trim().to_lowercase();
    if let Some(base) = pat.strip_prefix("*.") {
        return dom == base || dom.ends_with(&format!(".{base}"));
    }
    wildcard_match(&pat, &dom)
}

fn password_policy_error(st: &weld_db::SiteSettings, pw: &str) -> Option<String> {
    let min = st.password_min_length.max(1);
    if (pw.chars().count() as i64) < min {
        return Some(format!("Password must be at least {min} characters"));
    }
    if st.password_require_upper && !pw.chars().any(|c| c.is_ascii_uppercase()) {
        return Some("Password must contain an uppercase letter".to_string());
    }
    if st.password_require_lower && !pw.chars().any(|c| c.is_ascii_lowercase()) {
        return Some("Password must contain a lowercase letter".to_string());
    }
    if st.password_require_digit && !pw.chars().any(|c| c.is_ascii_digit()) {
        return Some("Password must contain a digit".to_string());
    }
    if st.password_require_special && !pw.chars().any(|c| !c.is_alphanumeric()) {
        return Some("Password must contain a special character".to_string());
    }
    None
}

fn signups_open(s: &AppState) -> bool {
    let db = s.db.lock().unwrap();
    db.user_count() == 0
        || db
            .site_settings()
            .map(|st| st.allow_signups)
            .unwrap_or(true)
}

fn signup_gate(s: &AppState, email: &str) -> Result<weld_db::SiteSettings, (StatusCode, String)> {
    let (st, count) = {
        let db = s.db.lock().unwrap();
        (db.site_settings().unwrap_or_default(), db.user_count())
    };
    if count > 0 && !st.allow_signups {
        return Err((
            StatusCode::FORBIDDEN,
            "Signups are disabled on this instance".to_string(),
        ));
    }
    if !email_domain_allowed(&st.allowed_email_domain, email) {
        return Err((
            StatusCode::BAD_REQUEST,
            "This email domain is not allowed to sign up".to_string(),
        ));
    }
    Ok(st)
}

async fn api_auth_signup(
    State(s): State<AppState>,
    axum::Json(f): axum::Json<AuthForm>,
) -> Response {
    let (name, email) = (f.name.unwrap_or_default(), f.email.unwrap_or_default());
    if name.trim().is_empty() || !email.contains('@') {
        return json_err(StatusCode::BAD_REQUEST, "name/email invalid");
    }
    let settings = match signup_gate(&s, &email) {
        Ok(st) => st,
        Err((code, msg)) => return json_err(code, &msg),
    };
    if let Some(e) = password_policy_error(&settings, &f.password) {
        return json_err(StatusCode::BAD_REQUEST, &e);
    }
    let hash = match weld_auth::hash_password(&f.password) {
        Ok(h) => h,
        Err(e) => return json_err(StatusCode::INTERNAL_SERVER_ERROR, &e),
    };
    let token = weld_auth::new_token();
    let created = {
        let db = s.db.lock().unwrap();
        match db.create_user(name.trim(), email.trim(), &hash) {
            Ok(u) => {
                let _ = db.add_user_to_group_by_name(&settings.default_group, u.id);
                db.create_session(&token, u.id).map(|_| u)
            }
            Err(e) => Err(e),
        }
    };
    match created {
        Ok(_u) => with_flash(session_redirect(&token, "/"), "Welcome to Weld"),
        Err(e) => json_err(StatusCode::BAD_REQUEST, &format!("signup failed: {e}")),
    }
}

async fn api_auth_login(
    State(s): State<AppState>,
    axum::Json(f): axum::Json<AuthForm>,
) -> Response {
    let name = f.name.unwrap_or_default();
    let user = {
        let db = s.db.lock().unwrap();
        db.user_by_name(&name).ok().flatten()
    };
    let user = match user {
        Some(u) if !u.disabled && weld_auth::verify_password(&f.password, &u.pass_hash) => u,
        _ => return json_err(StatusCode::UNAUTHORIZED, "invalid name or password"),
    };
    if user.totp_enabled && !user.totp_secret.is_empty() {
        let pending = weld_auth::new_token();
        let now = s.db.lock().unwrap().now_unix();
        let _ = s.db.lock().unwrap().create_pending_token(
            user.id,
            "2fa",
            &sha256_hex(pending.as_bytes()),
            now + 600,
        );
        let mut resp = axum::Json(serde_json::json!({"two_factor": true})).into_response();
        resp.headers_mut().append(
            header::SET_COOKIE,
            axum::http::HeaderValue::from_str(&format!(
                "weld_2fa_pending={pending}; HttpOnly; Path=/; SameSite=Lax"
            ))
            .unwrap(),
        );
        return resp;
    }
    let token = weld_auth::new_token();
    let _ = s.db.lock().unwrap().create_session(&token, user.id);
    let mut resp = axum::Json(serde_json::json!({"user": user_json(&user)})).into_response();
    resp.headers_mut().append(
        header::SET_COOKIE,
        axum::http::HeaderValue::from_str(&format!(
            "weld_session={token}; HttpOnly; Path=/; SameSite=Lax"
        ))
        .unwrap(),
    );
    resp
}

async fn api_auth_2fa(
    State(s): State<AppState>,
    headers: HeaderMap,
    axum::Json(f): axum::Json<TotpCodeForm>,
) -> Response {
    let Some(pending) = pending_cookie(&headers) else {
        return json_err(StatusCode::UNAUTHORIZED, "no pending two-factor session");
    };
    let hash = sha256_hex(pending.as_bytes());
    let (uid, now) = {
        let db = s.db.lock().unwrap();
        (
            db.pending_user("2fa", &hash, db.now_unix()).ok().flatten(),
            db.now_unix(),
        )
    };
    let Some(uid) = uid else {
        return json_err(StatusCode::UNAUTHORIZED, "two-factor session expired");
    };
    let user = {
        let db = s.db.lock().unwrap();
        db.user_by_id(uid).ok().flatten()
    };
    let Some(user) = user else {
        return json_err(StatusCode::UNAUTHORIZED, "user not found");
    };
    if !totp_verify(&user.totp_secret, &f.code) {
        return json_err(StatusCode::UNAUTHORIZED, "invalid authenticator code");
    }
    let _ =
        s.db.lock()
            .unwrap()
            .consume_pending_token("2fa", &hash, now);
    let token = weld_auth::new_token();
    let _ = s.db.lock().unwrap().create_session(&token, user.id);
    let mut resp = axum::Json(serde_json::json!({"user": user_json(&user)})).into_response();
    resp.headers_mut().append(
        header::SET_COOKIE,
        axum::http::HeaderValue::from_str(&format!(
            "weld_session={token}; HttpOnly; Path=/; SameSite=Lax"
        ))
        .unwrap(),
    );
    resp
}

async fn api_auth_me(State(s): State<AppState>, headers: HeaderMap) -> Response {
    match api_current_user(&s, &headers) {
        Ok(u) => axum::Json(serde_json::json!({"user": user_json(&u)})).into_response(),
        Err(r) => r,
    }
}

async fn api_auth_logout(State(s): State<AppState>, headers: HeaderMap) -> Response {
    if let Some(t) = cookie_token(&headers) {
        if let Ok(db) = s.db.lock() {
            let _ = db.delete_session(&t);
        }
    }
    axum::Json(serde_json::json!({"ok": true})).into_response()
}

#[derive(Deserialize)]
struct ProjectCreateJson {
    name: String,
    description: Option<String>,
}

async fn api_project_create(
    State(s): State<AppState>,
    headers: HeaderMap,
    axum::Json(f): axum::Json<ProjectCreateJson>,
) -> Response {
    let user = match api_current_user(&s, &headers) {
        Ok(u) => u,
        Err(r) => return r,
    };
    let project = {
        let db = s.db.lock().unwrap();
        db.create_project(
            f.name.trim(),
            None,
            f.description.as_deref().unwrap_or("").trim(),
        )
    };
    let project = match project {
        Ok(p) => p,
        Err(e) => return json_err(StatusCode::BAD_REQUEST, &e),
    };
    let bare = weld_git::bare_path(&s.data_dir, project.id);
    if let Err(e) = weld_git::init_bare(&bare) {
        return json_err(StatusCode::INTERNAL_SERVER_ERROR, &e);
    }
    write_hook_files(&s.data_dir, s.port, project.id);
    let _ =
        s.db.lock()
            .unwrap()
            .audit(Some(user.id), "project.create", &project.path);
    axum::Json(serde_json::json!({"project": {"id": project.id, "path": project.path, "description": project.description}})).into_response()
}

async fn api_project_detail(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path(name): Path<String>,
) -> Response {
    if api_current_user(&s, &headers).is_err() && current_user(&s, &headers).is_none() {
        return json_err(StatusCode::UNAUTHORIZED, "authentication required");
    }
    let p = match lookup_project(&s, &name) {
        Ok(p) => p,
        Err(e) => return json_err(StatusCode::NOT_FOUND, &e),
    };
    let bare = weld_git::bare_path(&s.data_dir, p.id);
    let entries = weld_git::ls_tree(&bare, "HEAD", "").unwrap_or_default();
    let head = weld_git::head_oid(&bare);
    let last = if head.is_empty() {
        Vec::new()
    } else {
        let cached = {
            let db = s.db.lock().unwrap();
            db.last_commit_cache_get(p.id, &head).unwrap_or_default()
        };
        if cached.is_empty() && !entries.is_empty() {
            let computed: Vec<(String, String, String, String)> =
                weld_git::last_commit_per_path(&bare, "HEAD")
                    .unwrap_or_default()
                    .into_iter()
                    .map(|lc| (lc.path, lc.author, lc.subject, lc.date))
                    .collect();
            let _ =
                s.db.lock()
                    .unwrap()
                    .last_commit_cache_put(p.id, &head, &computed);
            computed
        } else {
            cached
        }
    };
    let files: Vec<serde_json::Value> = entries
        .iter()
        .map(|e| {
            let hit = if e.kind == "tree" {
                last.iter()
                    .find(|(path, _, _, _)| path.starts_with(&format!("{}/", e.name)))
            } else {
                last.iter().find(|(path, _, _, _)| path == &e.name)
            };
            serde_json::json!({
                "name": e.name, "kind": e.kind, "oid": e.oid,
                "author": hit.map(|h| h.1.clone()).unwrap_or_default(),
                "message": hit.map(|h| h.2.clone()).unwrap_or_default(),
                "date": hit.map(|h| h.3.clone()).unwrap_or_default(),
            })
        })
        .collect();
    let branches = weld_git::branches(&bare).unwrap_or_default();
    let tags = weld_git::tags(&bare).unwrap_or_default();
    let log = weld_git::log_oneline(&bare, "HEAD", 10).unwrap_or_default();
    axum::Json(serde_json::json!({
        "project": {"id": p.id, "path": p.path, "name": p.name, "description": p.description},
        "files": files, "branches": branches, "tags": tags, "log": log,
        "head": head, "default_branch": weld_git::default_branch(&bare),
    }))
    .into_response()
}

#[derive(Deserialize)]
struct RevParam {
    rev: Option<String>,
    path: Option<String>,
}

async fn api_project_tree(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path(name): Path<String>,
    Query(qp): Query<RevParam>,
) -> Response {
    if api_current_user(&s, &headers).is_err() {
        return json_err(StatusCode::UNAUTHORIZED, "authentication required");
    }
    let p = match lookup_project(&s, &name) {
        Ok(p) => p,
        Err(e) => return json_err(StatusCode::NOT_FOUND, &e),
    };
    let bare = weld_git::bare_path(&s.data_dir, p.id);
    let rev = qp.rev.as_deref().unwrap_or("HEAD");
    let sub = qp.path.as_deref().unwrap_or("");
    let entries = weld_git::ls_tree(&bare, rev, sub).unwrap_or_default();
    axum::Json(serde_json::json!({"entries": entries.iter().map(|e| serde_json::json!({"name": e.name, "kind": e.kind, "oid": e.oid})).collect::<Vec<_>>()}))
        .into_response()
}

async fn api_project_file(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path(name): Path<String>,
    Query(qp): Query<RevParam>,
) -> Response {
    if api_current_user(&s, &headers).is_err() {
        return json_err(StatusCode::UNAUTHORIZED, "authentication required");
    }
    let p = match lookup_project(&s, &name) {
        Ok(p) => p,
        Err(e) => return json_err(StatusCode::NOT_FOUND, &e),
    };
    let bare = weld_git::bare_path(&s.data_dir, p.id);
    let rev = qp.rev.as_deref().unwrap_or("HEAD");
    let path = qp.path.as_deref().unwrap_or("");
    match weld_git::show_file(&bare, rev, path) {
        Ok(content) => {
            axum::Json(serde_json::json!({"path": path, "rev": rev, "content": content}))
                .into_response()
        }
        Err(e) => json_err(StatusCode::NOT_FOUND, &e),
    }
}

async fn api_project_blame(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path(name): Path<String>,
    Query(qp): Query<RevParam>,
) -> Response {
    if api_current_user(&s, &headers).is_err() {
        return json_err(StatusCode::UNAUTHORIZED, "authentication required");
    }
    let p = match lookup_project(&s, &name) {
        Ok(p) => p,
        Err(e) => return json_err(StatusCode::NOT_FOUND, &e),
    };
    let bare = weld_git::bare_path(&s.data_dir, p.id);
    let path = qp.path.as_deref().unwrap_or("");
    match weld_git::blame(&bare, path) {
        Ok(text) => axum::Json(serde_json::json!({"text": text})).into_response(),
        Err(e) => json_err(StatusCode::NOT_FOUND, &e),
    }
}

async fn api_project_commits(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path(name): Path<String>,
) -> Response {
    if api_current_user(&s, &headers).is_err() {
        return json_err(StatusCode::UNAUTHORIZED, "authentication required");
    }
    let p = match lookup_project(&s, &name) {
        Ok(p) => p,
        Err(e) => return json_err(StatusCode::NOT_FOUND, &e),
    };
    let bare = weld_git::bare_path(&s.data_dir, p.id);
    let log = weld_git::log_oneline(&bare, "HEAD", 50).unwrap_or_default();
    let commits: Vec<serde_json::Value> = log
        .iter()
        .map(|line| {
            let oid = line.split_whitespace().next().unwrap_or("");
            serde_json::json!({"oid": oid, "line": line})
        })
        .collect();
    axum::Json(serde_json::json!({"commits": commits})).into_response()
}

async fn api_project_commit(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path((name, oid)): Path<(String, String)>,
) -> Response {
    if api_current_user(&s, &headers).is_err() {
        return json_err(StatusCode::UNAUTHORIZED, "authentication required");
    }
    let p = match lookup_project(&s, &name) {
        Ok(p) => p,
        Err(e) => return json_err(StatusCode::NOT_FOUND, &e),
    };
    let bare = weld_git::bare_path(&s.data_dir, p.id);
    let text = weld_git::show_revision(&bare, &oid).unwrap_or_default();
    let author_email = weld_git::commit_author_email(&bare, &oid).unwrap_or_default();
    let sig = {
        let author = {
            let db = s.db.lock().unwrap();
            db.user_by_email(&author_email).ok().flatten()
        };
        match author {
            Some(author) => {
                let keys = {
                    let db = s.db.lock().unwrap();
                    db.list_gpg_keys(author.id).unwrap_or_default()
                };
                keys.first()
                    .and_then(|k| {
                        weld_git::verify_commit_signature(&bare, &oid, &k.public_key).ok()
                    })
                    .unwrap_or_default()
            }
            None => String::new(),
        }
    };
    axum::Json(serde_json::json!({"oid": oid, "text": text, "signature": sig, "author_email": author_email})).into_response()
}

#[derive(Deserialize)]
struct CompareQuery {
    a: Option<String>,
    b: Option<String>,
}

async fn api_project_compare(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path(name): Path<String>,
    Query(qp): Query<CompareQuery>,
) -> Response {
    if api_current_user(&s, &headers).is_err() {
        return json_err(StatusCode::UNAUTHORIZED, "authentication required");
    }
    let p = match lookup_project(&s, &name) {
        Ok(p) => p,
        Err(e) => return json_err(StatusCode::NOT_FOUND, &e),
    };
    let bare = weld_git::bare_path(&s.data_dir, p.id);
    let a = qp.a.as_deref().unwrap_or("HEAD~1");
    let b = qp.b.as_deref().unwrap_or("HEAD");
    match weld_git::diff_range(&bare, a, b) {
        Ok(text) => axum::Json(serde_json::json!({"a": a, "b": b, "text": text.chars().take(200_000).collect::<String>()})).into_response(),
        Err(e) => json_err(StatusCode::BAD_REQUEST, &e),
    }
}

fn issue_json(s: &AppState, i: &weld_db::Issue) -> serde_json::Value {
    let author = {
        let db = s.db.lock().unwrap();
        db.user_by_id(i.author_id)
            .ok()
            .flatten()
            .map(|u| u.name)
            .unwrap_or_default()
    };
    let assignee = i.assignee_id.and_then(|aid| {
        let db = s.db.lock().unwrap();
        db.user_by_id(aid).ok().flatten().map(|u| u.name)
    });
    serde_json::json!({
        "id": i.id, "number": i.number, "title": i.title, "body": i.body,
        "state": i.state, "labels": i.labels, "author": author, "assignee": assignee,
        "project_id": i.project_id, "iteration_id": i.iteration_id,
    })
}

#[derive(Deserialize)]
struct IssuesQuery {
    name: Option<String>,
    q: Option<String>,
}

async fn api_issues_list(
    State(s): State<AppState>,
    headers: HeaderMap,
    Query(qp): Query<IssuesQuery>,
) -> Response {
    let user = match api_current_user(&s, &headers) {
        Ok(u) => u,
        Err(r) => return r,
    };
    let project_id = match &qp.name {
        Some(n) => {
            let db = s.db.lock().unwrap();
            match db.project_by_path(n).ok().flatten() {
                Some(p) => Some(p.id),
                None => return json_err(StatusCode::NOT_FOUND, "project not found"),
            }
        }
        None => None,
    };
    let all = {
        let db = s.db.lock().unwrap();
        db.list_issues(project_id).unwrap_or_default()
    };
    let filtered = match filter_issues(&s, all, qp.q.as_deref(), Some(&user.name)) {
        Ok(v) => v,
        Err(e) => return json_err(StatusCode::BAD_REQUEST, &e),
    };
    axum::Json(serde_json::json!({"issues": filtered.iter().map(|i| issue_json(&s, i)).collect::<Vec<_>>()})).into_response()
}

async fn api_issue_detail(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path((name, number)): Path<(String, i64)>,
) -> Response {
    let user = match api_current_user(&s, &headers) {
        Ok(u) => u,
        Err(r) => return r,
    };
    let (p, i) = match lookup_issue(&s, &name, number) {
        Ok(v) => v,
        Err(e) => return json_err(StatusCode::NOT_FOUND, &e),
    };
    let (comments, work_total, iterations, reactions, watching) = {
        let db = s.db.lock().unwrap();
        (
            db.issue_comments(i.id).unwrap_or_default(),
            db.issue_work_total(i.id).unwrap_or(0),
            db.list_iterations(p.id).unwrap_or_default(),
            db.reaction_counts("issue", i.id).unwrap_or_default(),
            db.is_watching("issue", i.id, user.id).unwrap_or(false),
        )
    };
    axum::Json(serde_json::json!({
        "issue": issue_json(&s, &i),
        "comments": comments,
        "work_total_minutes": work_total,
        "iterations": iterations.iter().map(|it| serde_json::json!({"id": it.id, "name": it.name})).collect::<Vec<_>>(),
        "reactions": reactions.iter().map(|(e,n)| serde_json::json!({"emoji": e, "count": n})).collect::<Vec<_>>(),
        "watching": watching,
        "project_path": p.path,
    }))
    .into_response()
}

#[derive(Deserialize)]
struct IssueUpdateJson {
    state: Option<String>,
    labels: Option<String>,
    assignee: Option<String>,
    iteration_id: Option<i64>,
}

async fn api_issue_update(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path((name, number)): Path<(String, i64)>,
    axum::Json(f): axum::Json<IssueUpdateJson>,
) -> Response {
    if api_current_user(&s, &headers).is_err() {
        return json_err(StatusCode::UNAUTHORIZED, "authentication required");
    }
    let (p, i) = match lookup_issue(&s, &name, number) {
        Ok(v) => v,
        Err(e) => return json_err(StatusCode::NOT_FOUND, &e),
    };
    let (assignee_id, iteration_id) = {
        let db = s.db.lock().unwrap();
        let aid = match &f.assignee {
            Some(a) if !a.trim().is_empty() => {
                db.user_by_name(a.trim()).ok().flatten().map(|u| u.id)
            }
            _ => i.assignee_id,
        };
        let iid = f.iteration_id.or(i.iteration_id).filter(|v| *v > 0);
        (aid, iid)
    };
    let state = f.state.clone().unwrap_or_else(|| i.state.clone());
    let labels = f.labels.clone().unwrap_or_else(|| i.labels.clone());
    let _ =
        s.db.lock()
            .unwrap()
            .update_issue(i.id, &state, &labels, assignee_id, iteration_id);
    let _ = p;
    axum::Json(serde_json::json!({"ok": true})).into_response()
}

#[derive(Deserialize)]
struct WorkJson {
    minutes: i64,
    note: Option<String>,
}

async fn api_issue_work(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path((name, number)): Path<(String, i64)>,
    axum::Json(f): axum::Json<WorkJson>,
) -> Response {
    let user = match api_current_user(&s, &headers) {
        Ok(u) => u,
        Err(r) => return r,
    };
    let (_p, i) = match lookup_issue(&s, &name, number) {
        Ok(v) => v,
        Err(e) => return json_err(StatusCode::NOT_FOUND, &e),
    };
    let _ = s.db.lock().unwrap().add_issue_work(
        i.id,
        user.id,
        f.minutes.max(0),
        f.note.as_deref().unwrap_or(""),
    );
    axum::Json(serde_json::json!({"ok": true})).into_response()
}

async fn api_issue_comment(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path((name, number)): Path<(String, i64)>,
    axum::Json(f): axum::Json<BodyForm>,
) -> Response {
    let user = match api_current_user(&s, &headers) {
        Ok(u) => u,
        Err(r) => return r,
    };
    let (p, i) = match lookup_issue(&s, &name, number) {
        Ok(v) => v,
        Err(e) => return json_err(StatusCode::NOT_FOUND, &e),
    };
    let _ =
        s.db.lock()
            .unwrap()
            .add_issue_comment(i.id, user.id, &f.body);
    let mut recipients =
        s.db.lock()
            .unwrap()
            .watchers("issue", i.id)
            .unwrap_or_default();
    recipients.push(i.author_id);
    if let Some(a) = i.assignee_id {
        recipients.push(a);
    }
    notify_many(
        &s,
        &recipients,
        Some(user.id),
        "issue.comment",
        &format!("Comment on issue #{}: {}", i.number, i.title),
        &format!("/projects/{}/~issues/{}", p.path, i.number),
    );
    axum::Json(serde_json::json!({"ok": true})).into_response()
}

async fn api_issue_reaction(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path((name, number)): Path<(String, i64)>,
    axum::Json(f): axum::Json<ReactionForm>,
) -> Response {
    let user = match api_current_user(&s, &headers) {
        Ok(u) => u,
        Err(r) => return r,
    };
    let (_p, i) = match lookup_issue(&s, &name, number) {
        Ok(v) => v,
        Err(e) => return json_err(StatusCode::NOT_FOUND, &e),
    };
    let _ =
        s.db.lock()
            .unwrap()
            .toggle_reaction("issue", i.id, user.id, f.emoji.trim());
    axum::Json(serde_json::json!({"ok": true})).into_response()
}

async fn api_issue_watch(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path((name, number)): Path<(String, i64)>,
) -> Response {
    let user = match api_current_user(&s, &headers) {
        Ok(u) => u,
        Err(r) => return r,
    };
    let (_p, i) = match lookup_issue(&s, &name, number) {
        Ok(v) => v,
        Err(e) => return json_err(StatusCode::NOT_FOUND, &e),
    };
    let watching =
        s.db.lock()
            .unwrap()
            .toggle_watch("issue", i.id, user.id)
            .unwrap_or(false);
    axum::Json(serde_json::json!({"watching": watching})).into_response()
}

async fn api_iterations(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path(name): Path<String>,
) -> Response {
    if api_current_user(&s, &headers).is_err() {
        return json_err(StatusCode::UNAUTHORIZED, "authentication required");
    }
    let p = match lookup_project(&s, &name) {
        Ok(p) => p,
        Err(e) => return json_err(StatusCode::NOT_FOUND, &e),
    };
    let iters = {
        let db = s.db.lock().unwrap();
        db.list_iterations(p.id).unwrap_or_default()
    };
    axum::Json(serde_json::json!({"iterations": iters.iter().map(|it| serde_json::json!({"id": it.id, "name": it.name})).collect::<Vec<_>>()})).into_response()
}

#[derive(Deserialize)]
struct IterationJson {
    name: String,
}

async fn api_iteration_create(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path(name): Path<String>,
    axum::Json(f): axum::Json<IterationJson>,
) -> Response {
    if api_current_user(&s, &headers).is_err() {
        return json_err(StatusCode::UNAUTHORIZED, "authentication required");
    }
    let p = match lookup_project(&s, &name) {
        Ok(p) => p,
        Err(e) => return json_err(StatusCode::NOT_FOUND, &e),
    };
    match s.db.lock().unwrap().create_iteration(p.id, f.name.trim()) {
        Ok(it) => axum::Json(serde_json::json!({"id": it.id, "name": it.name})).into_response(),
        Err(e) => json_err(StatusCode::BAD_REQUEST, &e),
    }
}

fn pull_json(s: &AppState, pr: &weld_db::PullRequest) -> serde_json::Value {
    let author = {
        let db = s.db.lock().unwrap();
        db.user_by_id(pr.author_id)
            .ok()
            .flatten()
            .map(|u| u.name)
            .unwrap_or_default()
    };
    serde_json::json!({
        "id": pr.id, "number": pr.number, "title": pr.title, "body": pr.body,
        "state": pr.state, "source_branch": pr.source_branch, "target_branch": pr.target_branch,
        "author": author, "merge_strategy": pr.merge_strategy, "project_id": pr.project_id,
    })
}

async fn api_pulls_list(
    State(s): State<AppState>,
    headers: HeaderMap,
    Query(qp): Query<PackParam>,
) -> Response {
    if api_current_user(&s, &headers).is_err() {
        return json_err(StatusCode::UNAUTHORIZED, "authentication required");
    }
    let project_id = match &qp.name {
        Some(n) => {
            let db = s.db.lock().unwrap();
            db.project_by_path(n).ok().flatten().map(|p| p.id)
        }
        None => None,
    };
    let pulls = {
        let db = s.db.lock().unwrap();
        db.list_pulls(project_id).unwrap_or_default()
    };
    axum::Json(
        serde_json::json!({"pulls": pulls.iter().map(|pr| pull_json(&s, pr)).collect::<Vec<_>>()}),
    )
    .into_response()
}

async fn api_pull_detail(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path((name, number)): Path<(String, i64)>,
) -> Response {
    let user = match api_current_user(&s, &headers) {
        Ok(u) => u,
        Err(r) => return r,
    };
    let (p, pr) = match lookup_pull(&s, &name, number) {
        Ok(v) => v,
        Err(e) => return json_err(StatusCode::NOT_FOUND, &e),
    };
    let bare = weld_git::bare_path(&s.data_dir, p.id);
    let ahead =
        weld_git::log_range(&bare, &pr.target_branch, &pr.source_branch).unwrap_or_default();
    let (activity, approvals, reactions, watching) = {
        let db = s.db.lock().unwrap();
        (
            db.pr_activity(pr.id).unwrap_or_default(),
            db.pr_approval_count(pr.id).unwrap_or(0),
            db.reaction_counts("pull", pr.id).unwrap_or_default(),
            db.is_watching("pull", pr.id, user.id).unwrap_or(false),
        )
    };
    let required = {
        let db = s.db.lock().unwrap();
        db.list_protection(p.id)
            .unwrap_or_default()
            .iter()
            .filter(|r| pattern_matches(&r.pattern, &pr.target_branch))
            .map(|r| r.required_approvals)
            .max()
            .unwrap_or(0)
    };
    axum::Json(serde_json::json!({
        "pull": pull_json(&s, &pr),
        "commits_ahead": ahead,
        "comments": activity,
        "approvals": approvals,
        "required_approvals": required,
        "reactions": reactions.iter().map(|(e,n)| serde_json::json!({"emoji": e, "count": n})).collect::<Vec<_>>(),
        "watching": watching,
        "project_path": p.path,
    }))
    .into_response()
}

async fn api_pull_comment(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path((name, number)): Path<(String, i64)>,
    axum::Json(f): axum::Json<BodyForm>,
) -> Response {
    let user = match api_current_user(&s, &headers) {
        Ok(u) => u,
        Err(r) => return r,
    };
    let (p, pr) = match lookup_pull(&s, &name, number) {
        Ok(v) => v,
        Err(e) => return json_err(StatusCode::NOT_FOUND, &e),
    };
    let _ = s.db.lock().unwrap().add_pr_comment(pr.id, user.id, &f.body);
    let mut recipients =
        s.db.lock()
            .unwrap()
            .watchers("pull", pr.id)
            .unwrap_or_default();
    recipients.push(pr.author_id);
    notify_many(
        &s,
        &recipients,
        Some(user.id),
        "pull.comment",
        &format!("Comment on pull request #{}: {}", pr.number, pr.title),
        &format!("/projects/{}/~pulls/{}", p.path, pr.number),
    );
    axum::Json(serde_json::json!({"ok": true})).into_response()
}

async fn api_pull_review(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path((name, number)): Path<(String, i64)>,
    axum::Json(f): axum::Json<ReviewForm>,
) -> Response {
    let user = match api_current_user(&s, &headers) {
        Ok(u) => u,
        Err(r) => return r,
    };
    let (p, pr) = match lookup_pull(&s, &name, number) {
        Ok(v) => v,
        Err(e) => return json_err(StatusCode::NOT_FOUND, &e),
    };
    let _ =
        s.db.lock()
            .unwrap()
            .add_pr_review(pr.id, user.id, &f.state, &f.body);
    let mut recipients =
        s.db.lock()
            .unwrap()
            .watchers("pull", pr.id)
            .unwrap_or_default();
    recipients.push(pr.author_id);
    notify_many(
        &s,
        &recipients,
        Some(user.id),
        "pull.review",
        &format!(
            "Review ({}) on pull request #{}: {}",
            f.state, pr.number, pr.title
        ),
        &format!("/projects/{}/~pulls/{}", p.path, pr.number),
    );
    axum::Json(serde_json::json!({"ok": true})).into_response()
}

async fn api_pull_merge(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path((name, number)): Path<(String, i64)>,
) -> Response {
    let user = match api_current_user(&s, &headers) {
        Ok(u) => u,
        Err(r) => return r,
    };
    let (p, pr) = match lookup_pull(&s, &name, number) {
        Ok(v) => v,
        Err(e) => return json_err(StatusCode::NOT_FOUND, &e),
    };
    let required = {
        let db = s.db.lock().unwrap();
        db.list_protection(p.id)
            .unwrap_or_default()
            .iter()
            .filter(|r| pattern_matches(&r.pattern, &pr.target_branch))
            .map(|r| r.required_approvals)
            .max()
            .unwrap_or(0)
    };
    if required > 0 {
        let approvals = s.db.lock().unwrap().pr_approval_count(pr.id).unwrap_or(0);
        if approvals < required {
            return json_err(
                StatusCode::FORBIDDEN,
                &format!(
                    "merge blocked by branch protection: {approvals}/{required} required approvals"
                ),
            );
        }
    }
    let bare = weld_git::bare_path(&s.data_dir, p.id);
    match weld_git::merge_pull(
        &bare,
        &pr.source_branch,
        &pr.target_branch,
        &pr.merge_strategy,
        &user.name,
        &user.email,
    ) {
        Ok(()) => {
            let _ = s.db.lock().unwrap().set_pull_state(pr.id, "merged");
            let _ = enqueue_triggered(
                &s,
                &p,
                &pr.source_branch.clone(),
                "",
                TriggerKind::PullMerged,
            );
            let mut recipients =
                s.db.lock()
                    .unwrap()
                    .watchers("pull", pr.id)
                    .unwrap_or_default();
            recipients.push(pr.author_id);
            notify_many(
                &s,
                &recipients,
                Some(user.id),
                "pull.merged",
                &format!("Pull request #{} merged: {}", pr.number, pr.title),
                &format!("/projects/{}/~pulls/{}", p.path, pr.number),
            );
            fire_webhooks(
                s.clone(),
                p.id,
                "pull.merged",
                serde_json::json!({"project": p.path, "number": pr.number, "title": pr.title}),
            );
            axum::Json(serde_json::json!({"ok": true, "state": "merged"})).into_response()
        }
        Err(e) => json_err(StatusCode::BAD_REQUEST, &format!("merge failed: {e}")),
    }
}

async fn api_pull_state(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path((name, number)): Path<(String, i64)>,
) -> Response {
    if api_current_user(&s, &headers).is_err() {
        return json_err(StatusCode::UNAUTHORIZED, "authentication required");
    }
    let (target_state, kind) =
        if headers.get("x-target-state").and_then(|v| v.to_str().ok()) == Some("open") {
            ("open", TriggerKind::PullOpened)
        } else {
            ("discarded", TriggerKind::PullDiscarded)
        };
    let (p, pr) = match lookup_pull(&s, &name, number) {
        Ok(v) => v,
        Err(e) => return json_err(StatusCode::NOT_FOUND, &e),
    };
    let _ = s.db.lock().unwrap().set_pull_state(pr.id, target_state);
    if target_state == "discarded" {
        let _ = enqueue_triggered(&s, &p, &pr.source_branch.clone(), "", kind);
    }
    axum::Json(serde_json::json!({"ok": true, "state": target_state})).into_response()
}

async fn api_pull_reaction(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path((name, number)): Path<(String, i64)>,
    axum::Json(f): axum::Json<ReactionForm>,
) -> Response {
    let user = match api_current_user(&s, &headers) {
        Ok(u) => u,
        Err(r) => return r,
    };
    let (_p, pr) = match lookup_pull(&s, &name, number) {
        Ok(v) => v,
        Err(e) => return json_err(StatusCode::NOT_FOUND, &e),
    };
    let _ =
        s.db.lock()
            .unwrap()
            .toggle_reaction("pull", pr.id, user.id, f.emoji.trim());
    axum::Json(serde_json::json!({"ok": true})).into_response()
}

async fn api_pull_watch(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path((name, number)): Path<(String, i64)>,
) -> Response {
    let user = match api_current_user(&s, &headers) {
        Ok(u) => u,
        Err(r) => return r,
    };
    let (_p, pr) = match lookup_pull(&s, &name, number) {
        Ok(v) => v,
        Err(e) => return json_err(StatusCode::NOT_FOUND, &e),
    };
    let watching =
        s.db.lock()
            .unwrap()
            .toggle_watch("pull", pr.id, user.id)
            .unwrap_or(false);
    axum::Json(serde_json::json!({"watching": watching})).into_response()
}

fn build_json(b: &weld_db::Build) -> serde_json::Value {
    serde_json::json!({
        "id": b.id, "number": b.number, "job_name": b.job_name, "branch": b.branch,
        "status": b.status, "executor": b.executor, "commit_oid": b.commit_oid,
        "parameters": b.parameters, "project_id": b.project_id,
    })
}

async fn api_build_detail(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
) -> Response {
    if api_current_user(&s, &headers).is_err() {
        return json_err(StatusCode::UNAUTHORIZED, "authentication required");
    }
    let b = {
        let db = s.db.lock().unwrap();
        db.build_by_id(id).ok().flatten()
    };
    let Some(b) = b else {
        return json_err(StatusCode::NOT_FOUND, "build not found");
    };
    let log = read_build_log(&s.data_dir, b.project_id, b.id);
    let reports = {
        let db = s.db.lock().unwrap();
        db.list_build_reports(b.id).unwrap_or_default()
    };
    axum::Json(serde_json::json!({
        "build": build_json(&b),
        "log": log,
        "reports": reports.iter().map(|r| serde_json::json!({"kind": r.kind, "name": r.name, "summary": r.summary, "filename": r.filename})).collect::<Vec<_>>(),
    }))
    .into_response()
}

async fn api_build_cancel(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
) -> Response {
    if api_current_user(&s, &headers).is_err() {
        return json_err(StatusCode::UNAUTHORIZED, "authentication required");
    }
    let _ = s.db.lock().unwrap().set_build_status(id, "cancelled");
    axum::Json(serde_json::json!({"ok": true})).into_response()
}

#[derive(Deserialize)]
struct SearchQuery {
    project: Option<String>,
    q: Option<String>,
}

async fn api_search(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path(mode): Path<String>,
    Query(qp): Query<SearchQuery>,
) -> Response {
    if api_current_user(&s, &headers).is_err() {
        return json_err(StatusCode::UNAUTHORIZED, "authentication required");
    }
    let Some(proj_name) = &qp.project else {
        return axum::Json(serde_json::json!({"hits": []})).into_response();
    };
    let p = match lookup_project(&s, proj_name) {
        Ok(p) => p,
        Err(e) => return json_err(StatusCode::NOT_FOUND, &e),
    };
    let bare = weld_git::bare_path(&s.data_dir, p.id);
    let q = qp.q.as_deref().unwrap_or("");
    let hits: Vec<serde_json::Value> = match mode.as_str() {
        "files" => weld_search::search_files(&bare, "HEAD", q)
            .unwrap_or_default()
            .iter()
            .map(|f| serde_json::json!({"path": f, "url": format!("/projects/{}/~files/{}", p.path, f)}))
            .collect(),
        "symbols" => weld_search::search_symbols(&bare, "HEAD", q)
            .unwrap_or_default()
            .iter()
            .map(|h| serde_json::json!({"path": h.path, "line": h.line, "text": h.text, "url": format!("/projects/{}/~files/{}", p.path, h.path)}))
            .collect(),
        _ => weld_search::search_text(&bare, "HEAD", q, false, false, false)
            .unwrap_or_default()
            .iter()
            .map(|h| serde_json::json!({"path": h.path, "line": h.line, "text": h.text, "url": format!("/projects/{}/~files/{}", p.path, h.path)}))
            .collect(),
    };
    axum::Json(serde_json::json!({"hits": hits})).into_response()
}

async fn api_stats(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path(name): Path<String>,
) -> Response {
    if api_current_user(&s, &headers).is_err() {
        return json_err(StatusCode::UNAUTHORIZED, "authentication required");
    }
    let p = match lookup_project(&s, &name) {
        Ok(p) => p,
        Err(e) => return json_err(StatusCode::NOT_FOUND, &e),
    };
    let bare = weld_git::bare_path(&s.data_dir, p.id);
    let sloc = weld_search::sloc_by_extension(&bare, "HEAD").unwrap_or_default();
    axum::Json(serde_json::json!({
        "commits": weld_git::rev_count(&bare, "HEAD").unwrap_or(0),
        "files": weld_git::list_files(&bare, "HEAD").map(|f| f.len()).unwrap_or(0),
        "branches": weld_git::branches(&bare).unwrap_or_default(),
        "tags": weld_git::tags(&bare).unwrap_or_default(),
        "sloc": sloc,
    }))
    .into_response()
}

async fn api_workspaces(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path(name): Path<String>,
) -> Response {
    if api_current_user(&s, &headers).is_err() {
        return json_err(StatusCode::UNAUTHORIZED, "authentication required");
    }
    let p = match lookup_project(&s, &name) {
        Ok(p) => p,
        Err(e) => return json_err(StatusCode::NOT_FOUND, &e),
    };
    let list = {
        let db = s.db.lock().unwrap();
        db.list_workspaces(Some(p.id)).unwrap_or_default()
    };
    axum::Json(serde_json::json!({"workspaces": list.iter().map(|w| serde_json::json!({"id": w.id, "name": w.name, "branch": w.branch, "image": w.image, "status": w.status})).collect::<Vec<_>>()})).into_response()
}

#[derive(Deserialize)]
struct WorkspaceCreateJson {
    name: String,
    branch: Option<String>,
    image: Option<String>,
    command: Option<String>,
}

async fn api_workspace_create(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path(name): Path<String>,
    axum::Json(f): axum::Json<WorkspaceCreateJson>,
) -> Response {
    let user = match api_current_user(&s, &headers) {
        Ok(u) => u,
        Err(r) => return r,
    };
    let p = match lookup_project(&s, &name) {
        Ok(p) => p,
        Err(e) => return json_err(StatusCode::NOT_FOUND, &e),
    };
    let branch = if f.branch.as_deref().unwrap_or("").trim().is_empty() {
        "main".to_string()
    } else {
        f.branch.clone().unwrap()
    };
    let ws = {
        let db = s.db.lock().unwrap();
        db.create_workspace(
            p.id,
            user.id,
            f.name.trim(),
            &branch,
            f.image.as_deref().unwrap_or("").trim(),
            f.command.as_deref().unwrap_or(""),
        )
    };
    let ws = match ws {
        Ok(w) => w,
        Err(e) => return json_err(StatusCode::BAD_REQUEST, &e),
    };
    let dir = workspace_dir(&s.data_dir, ws.id);
    if let Some(parent) = dir.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let bare = weld_git::bare_path(&s.data_dir, p.id);
    let clone = std::process::Command::new("git")
        .args(["clone", "-q", "-b", &branch])
        .arg(&bare)
        .arg(&dir)
        .output();
    if !matches!(&clone, Ok(o) if o.status.success()) {
        let _ = std::fs::create_dir_all(&dir);
    }
    if let Some(cmd) = &f.command {
        if !cmd.trim().is_empty() {
            let _ = std::process::Command::new("sh")
                .arg("-c")
                .arg(cmd)
                .current_dir(&dir)
                .output();
        }
    }
    axum::Json(serde_json::json!({"id": ws.id, "name": ws.name, "status": ws.status}))
        .into_response()
}

async fn api_workspace_action(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path((name, id, action)): Path<(String, i64, String)>,
) -> Response {
    if api_current_user(&s, &headers).is_err() {
        return json_err(StatusCode::UNAUTHORIZED, "authentication required");
    }
    match action.as_str() {
        "start" => {
            let _ = s.db.lock().unwrap().set_workspace_status(id, "running");
        }
        "stop" => {
            let _ = s.db.lock().unwrap().set_workspace_status(id, "stopped");
        }
        "delete" => {
            let _ = s.db.lock().unwrap().delete_workspace(id);
            let _ = std::fs::remove_dir_all(s.data_dir.join("workspaces").join(id.to_string()));
        }
        _ => return json_err(StatusCode::BAD_REQUEST, "unknown action"),
    }
    let _ = name;
    axum::Json(serde_json::json!({"ok": true})).into_response()
}

async fn api_wiki_list(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path(name): Path<String>,
) -> Response {
    if api_current_user(&s, &headers).is_err() {
        return json_err(StatusCode::UNAUTHORIZED, "authentication required");
    }
    let p = match lookup_project(&s, &name) {
        Ok(p) => p,
        Err(e) => return json_err(StatusCode::NOT_FOUND, &e),
    };
    let bare = weld_git::bare_path(&s.data_dir, p.id);
    let entries = weld_git::ls_tree(&bare, "HEAD", "wiki").unwrap_or_default();
    let pages: Vec<String> = entries
        .iter()
        .filter_map(|e| e.name.strip_suffix(".md").map(|s| s.to_string()))
        .collect();
    axum::Json(serde_json::json!({"pages": pages})).into_response()
}

async fn api_wiki_page(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path((name, page)): Path<(String, String)>,
) -> Response {
    if api_current_user(&s, &headers).is_err() {
        return json_err(StatusCode::UNAUTHORIZED, "authentication required");
    }
    let p = match lookup_project(&s, &name) {
        Ok(p) => p,
        Err(e) => return json_err(StatusCode::NOT_FOUND, &e),
    };
    let slug = match wiki_slug(&page) {
        Ok(v) => v,
        Err(e) => return json_err(StatusCode::BAD_REQUEST, &e),
    };
    let bare = weld_git::bare_path(&s.data_dir, p.id);
    let content =
        weld_git::show_file(&bare, "HEAD", &format!("wiki/{slug}.md")).unwrap_or_default();
    axum::Json(
        serde_json::json!({"page": slug, "content": content, "html": render_markdown(&content)}),
    )
    .into_response()
}

#[derive(Deserialize)]
struct WikiPutJson {
    content: String,
}

async fn api_wiki_put(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path((name, page)): Path<(String, String)>,
    axum::Json(f): axum::Json<WikiPutJson>,
) -> Response {
    let user = match api_current_user(&s, &headers) {
        Ok(u) => u,
        Err(r) => return r,
    };
    let p = match lookup_project(&s, &name) {
        Ok(p) => p,
        Err(e) => return json_err(StatusCode::NOT_FOUND, &e),
    };
    let slug = match wiki_slug(&page) {
        Ok(v) => v,
        Err(e) => return json_err(StatusCode::BAD_REQUEST, &e),
    };
    let bare = weld_git::bare_path(&s.data_dir, p.id);
    match weld_git::commit_file(
        &bare,
        &format!("wiki/{slug}.md"),
        &f.content,
        &format!("wiki: update {slug}"),
        &user.name,
        &user.email,
    ) {
        Ok(()) => axum::Json(serde_json::json!({"ok": true, "page": slug})).into_response(),
        Err(e) => json_err(StatusCode::INTERNAL_SERVER_ERROR, &e),
    }
}

async fn api_notifications(State(s): State<AppState>, headers: HeaderMap) -> Response {
    let user = match api_current_user(&s, &headers) {
        Ok(u) => u,
        Err(r) => return r,
    };
    let list = {
        let db = s.db.lock().unwrap();
        db.list_notifications(user.id, false).unwrap_or_default()
    };
    axum::Json(serde_json::json!({
        "unread": list.iter().filter(|n| !n.is_read).count(),
        "notifications": list.iter().map(|n| serde_json::json!({"id": n.id, "kind": n.kind, "title": n.title, "link": n.link, "read": n.is_read, "created_at": n.created_at})).collect::<Vec<_>>(),
    }))
    .into_response()
}

async fn api_notification_read(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
) -> Response {
    let user = match api_current_user(&s, &headers) {
        Ok(u) => u,
        Err(r) => return r,
    };
    let _ = s.db.lock().unwrap().mark_notification_read(user.id, id);
    axum::Json(serde_json::json!({"ok": true})).into_response()
}

async fn api_notifications_read_all(State(s): State<AppState>, headers: HeaderMap) -> Response {
    let user = match api_current_user(&s, &headers) {
        Ok(u) => u,
        Err(r) => return r,
    };
    let _ = s.db.lock().unwrap().mark_notifications_read(user.id);
    axum::Json(serde_json::json!({"ok": true})).into_response()
}

async fn api_profile(State(s): State<AppState>, headers: HeaderMap) -> Response {
    let user = match api_current_user(&s, &headers) {
        Ok(u) => u,
        Err(r) => return r,
    };
    let (ssh_keys, tokens, gpg_keys) = {
        let db = s.db.lock().unwrap();
        (
            db.list_ssh_keys(user.id).unwrap_or_default(),
            db.list_access_tokens(user.id).unwrap_or_default(),
            db.list_gpg_keys(user.id).unwrap_or_default(),
        )
    };
    axum::Json(serde_json::json!({
        "user": user_json(&user),
        "ssh_keys": ssh_keys.iter().map(|k| serde_json::json!({"id": k.id, "label": k.label, "fingerprint": k.fingerprint, "public_key": k.public_key})).collect::<Vec<_>>(),
        "tokens": tokens.iter().map(|t| serde_json::json!({"id": t.id, "name": t.name, "created_at": t.created_at})).collect::<Vec<_>>(),
        "gpg_keys": gpg_keys.iter().map(|k| serde_json::json!({"id": k.id, "label": k.label, "fingerprint": k.fingerprint})).collect::<Vec<_>>(),
    }))
    .into_response()
}

#[derive(Deserialize)]
struct TokenNameJson {
    name: String,
}

async fn api_token_create(
    State(s): State<AppState>,
    headers: HeaderMap,
    axum::Json(f): axum::Json<TokenNameJson>,
) -> Response {
    let user = match api_current_user(&s, &headers) {
        Ok(u) => u,
        Err(r) => return r,
    };
    let plain = format!("weld_{}", weld_auth::new_token());
    let _ = s.db.lock().unwrap().create_access_token(
        user.id,
        f.name.trim(),
        &sha256_hex(plain.as_bytes()),
    );
    axum::Json(serde_json::json!({"token": plain})).into_response()
}

async fn api_token_delete(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
) -> Response {
    if api_current_user(&s, &headers).is_err() {
        return json_err(StatusCode::UNAUTHORIZED, "authentication required");
    }
    let _ = s.db.lock().unwrap().delete_access_token(id);
    axum::Json(serde_json::json!({"ok": true})).into_response()
}

#[derive(Deserialize)]
struct SshKeyJson {
    label: Option<String>,
    public_key: String,
}

async fn api_ssh_add(
    State(s): State<AppState>,
    headers: HeaderMap,
    axum::Json(f): axum::Json<SshKeyJson>,
) -> Response {
    let user = match api_current_user(&s, &headers) {
        Ok(u) => u,
        Err(r) => return r,
    };
    let line = f.public_key.trim().to_string();
    let fp = ssh_fingerprint(&line);
    let res = {
        let db = s.db.lock().unwrap();
        db.add_ssh_key(user.id, f.label.as_deref().unwrap_or("").trim(), &line, &fp)
    };
    match res {
        Ok(k) => axum::Json(serde_json::json!({"id": k.id, "fingerprint": k.fingerprint}))
            .into_response(),
        Err(e) => json_err(StatusCode::BAD_REQUEST, &e),
    }
}

async fn api_ssh_delete(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
) -> Response {
    if api_current_user(&s, &headers).is_err() {
        return json_err(StatusCode::UNAUTHORIZED, "authentication required");
    }
    let _ = s.db.lock().unwrap().delete_ssh_key(id);
    axum::Json(serde_json::json!({"ok": true})).into_response()
}

#[derive(Deserialize)]
struct GpgJson {
    label: Option<String>,
    public_key: String,
}

async fn api_gpg_add(
    State(s): State<AppState>,
    headers: HeaderMap,
    axum::Json(f): axum::Json<GpgJson>,
) -> Response {
    let user = match api_current_user(&s, &headers) {
        Ok(u) => u,
        Err(r) => return r,
    };
    let fp = gpg_fingerprint(&f.public_key);
    let res = {
        let db = s.db.lock().unwrap();
        db.add_gpg_key(
            user.id,
            f.label.as_deref().unwrap_or("").trim(),
            f.public_key.trim(),
            &fp,
        )
    };
    match res {
        Ok(k) => axum::Json(serde_json::json!({"id": k.id, "fingerprint": k.fingerprint}))
            .into_response(),
        Err(e) => json_err(StatusCode::BAD_REQUEST, &e),
    }
}

async fn api_gpg_delete(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
) -> Response {
    if api_current_user(&s, &headers).is_err() {
        return json_err(StatusCode::UNAUTHORIZED, "authentication required");
    }
    let _ = s.db.lock().unwrap().delete_gpg_key(id);
    axum::Json(serde_json::json!({"ok": true})).into_response()
}

async fn api_totp_setup(State(s): State<AppState>, headers: HeaderMap) -> Response {
    let user = match api_current_user(&s, &headers) {
        Ok(u) => u,
        Err(r) => return r,
    };
    let secret = match totp_rs::Secret::generate_secret().to_encoded() {
        totp_rs::Secret::Encoded(v) => v,
        totp_rs::Secret::Raw(b) => b.iter().map(|x| format!("{x:02x}")).collect(),
    };
    let _ = s.db.lock().unwrap().set_totp(user.id, &secret, false);
    let url = format!(
        "otpauth://totp/Weld:{}?secret={}&issuer=Weld&algorithm=SHA1&digits=6&period=30",
        urlencode(&user.name),
        secret
    );
    axum::Json(serde_json::json!({"secret": secret, "url": url})).into_response()
}

async fn api_totp_enable(
    State(s): State<AppState>,
    headers: HeaderMap,
    axum::Json(f): axum::Json<TotpCodeForm>,
) -> Response {
    let user = match api_current_user(&s, &headers) {
        Ok(u) => u,
        Err(r) => return r,
    };
    let stored = {
        let db = s.db.lock().unwrap();
        db.user_by_id(user.id).ok().flatten()
    };
    let Some(stored) = stored else {
        return json_err(StatusCode::NOT_FOUND, "user not found");
    };
    if totp_verify(&stored.totp_secret, &f.code) {
        let _ =
            s.db.lock()
                .unwrap()
                .set_totp(user.id, &stored.totp_secret, true);
        axum::Json(serde_json::json!({"ok": true})).into_response()
    } else {
        json_err(StatusCode::UNAUTHORIZED, "invalid code")
    }
}

async fn api_totp_disable(
    State(s): State<AppState>,
    headers: HeaderMap,
    axum::Json(f): axum::Json<TotpCodeForm>,
) -> Response {
    let user = match api_current_user(&s, &headers) {
        Ok(u) => u,
        Err(r) => return r,
    };
    if totp_verify(&user.totp_secret, &f.code) {
        let _ = s.db.lock().unwrap().set_totp(user.id, "", false);
        axum::Json(serde_json::json!({"ok": true})).into_response()
    } else {
        json_err(StatusCode::UNAUTHORIZED, "invalid code")
    }
}

async fn api_admin_users(State(s): State<AppState>, headers: HeaderMap) -> Response {
    let Some(_admin) = require_admin(&s, &headers) else {
        return json_err(StatusCode::FORBIDDEN, "admin access required");
    };
    let users = {
        let db = s.db.lock().unwrap();
        db.list_users().unwrap_or_default()
    };
    axum::Json(serde_json::json!({"users": users.iter().map(user_json).collect::<Vec<_>>()}))
        .into_response()
}

async fn api_admin_toggle_disabled(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
) -> Response {
    if require_admin(&s, &headers).is_none() {
        return json_err(StatusCode::FORBIDDEN, "admin access required");
    }
    let current = {
        let db = s.db.lock().unwrap();
        db.user_by_id(id).ok().flatten()
    };
    if let Some(u) = current {
        let _ = s.db.lock().unwrap().set_user_disabled(id, !u.disabled);
    }
    axum::Json(serde_json::json!({"ok": true})).into_response()
}

async fn api_admin_toggle_admin(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
) -> Response {
    if require_admin(&s, &headers).is_none() {
        return json_err(StatusCode::FORBIDDEN, "admin access required");
    }
    let current = {
        let db = s.db.lock().unwrap();
        db.user_by_id(id).ok().flatten()
    };
    if let Some(u) = current {
        let _ = s.db.lock().unwrap().set_user_admin(id, !u.is_admin);
    }
    axum::Json(serde_json::json!({"ok": true})).into_response()
}

fn require_admin_api(s: &AppState, headers: &HeaderMap) -> Option<weld_db::User> {
    api_auth(s, headers).filter(|u| u.is_admin && !u.disabled)
}

fn site_name_effective(st: &weld_db::SiteSettings) -> String {
    if st.site_name.trim().is_empty() {
        "Weld".to_string()
    } else {
        st.site_name.trim().to_string()
    }
}

fn public_settings_json(s: &AppState) -> serde_json::Value {
    let st = {
        let db = s.db.lock().unwrap();
        db.site_settings().unwrap_or_default()
    };
    serde_json::json!({
        "site_name": site_name_effective(&st),
        "allow_signups": signups_open(s),
        "password_min_length": st.password_min_length.max(1),
        "password_require_upper": st.password_require_upper,
        "password_require_lower": st.password_require_lower,
        "password_require_digit": st.password_require_digit,
        "password_require_special": st.password_require_special,
        "has_custom_logo": st.has_custom_logo,
        "logo_updated_at": st.logo_updated_at,
    })
}

async fn api_public_settings(State(s): State<AppState>) -> Response {
    axum::Json(public_settings_json(&s)).into_response()
}

async fn api_settings_logo(State(s): State<AppState>) -> Response {
    let logo = {
        let db = s.db.lock().unwrap();
        db.custom_logo().unwrap_or(None)
    };
    match logo {
        Some((bytes, mime)) => {
            let mut resp = Response::new(Body::from(bytes));
            let ct = axum::http::HeaderValue::from_str(&mime).unwrap_or_else(|_| {
                axum::http::HeaderValue::from_static("application/octet-stream")
            });
            resp.headers_mut().insert(header::CONTENT_TYPE, ct);
            resp.headers_mut().insert(
                header::CACHE_CONTROL,
                axum::http::HeaderValue::from_static("public, max-age=86400"),
            );
            resp.headers_mut().insert(
                "content-security-policy",
                axum::http::HeaderValue::from_static("sandbox"),
            );
            resp.headers_mut().insert(
                "x-content-type-options",
                axum::http::HeaderValue::from_static("nosniff"),
            );
            resp
        }
        None => json_err(StatusCode::NOT_FOUND, "no custom logo configured"),
    }
}

fn data_dir_size(path: &std::path::Path) -> u64 {
    fn walk(p: &std::path::Path) -> u64 {
        let mut total = 0u64;
        if let Ok(md) = std::fs::symlink_metadata(p) {
            if md.is_dir() && !md.file_type().is_symlink() {
                if let Ok(rd) = std::fs::read_dir(p) {
                    for e in rd.flatten() {
                        total += walk(&e.path());
                    }
                }
            } else if md.file_type().is_file() {
                total += md.len();
            }
        }
        total
    }
    walk(path)
}

fn admin_settings_json(s: &AppState, st: &weld_db::SiteSettings) -> serde_json::Value {
    let (users, projects) = {
        let db = s.db.lock().unwrap();
        (
            db.user_count(),
            db.list_projects().map(|v| v.len() as i64).unwrap_or(0),
        )
    };
    let git_version = std::process::Command::new("git")
        .arg("--version")
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default();
    let ssh_fp = std::fs::read(s.data_dir.join("ssh_host_key"))
        .map(|b| sha256_hex(&b))
        .unwrap_or_default();
    serde_json::json!({
        "site_name": st.site_name,
        "allow_signups": st.allow_signups,
        "signups_open": signups_open(s),
        "allowed_email_domain": st.allowed_email_domain,
        "default_group": st.default_group,
        "password_min_length": st.password_min_length,
        "password_require_upper": st.password_require_upper,
        "password_require_lower": st.password_require_lower,
        "password_require_digit": st.password_require_digit,
        "password_require_special": st.password_require_special,
        "session_timeout_minutes": st.session_timeout_minutes,
        "has_custom_logo": st.has_custom_logo,
        "logo_updated_at": st.logo_updated_at,
        "smtp_host": st.smtp_host,
        "smtp_port": st.smtp_port,
        "smtp_user": st.smtp_user,
        "smtp_pass_set": !st.smtp_pass_enc.is_empty(),
        "smtp_from": st.smtp_from,
        "server": {
            "version": env!("CARGO_PKG_VERSION"),
            "users": users,
            "projects": projects,
            "data_dir": s.data_dir.to_string_lossy(),
            "storage_bytes": data_dir_size(&s.data_dir),
            "git_version": git_version,
            "ssh_host_key_sha256": ssh_fp,
        },
    })
}

async fn api_admin_settings(State(s): State<AppState>, headers: HeaderMap) -> Response {
    if require_admin_api(&s, &headers).is_none() {
        return json_err(StatusCode::FORBIDDEN, "admin access required");
    }
    let st = {
        let db = s.db.lock().unwrap();
        db.site_settings().unwrap_or_default()
    };
    axum::Json(admin_settings_json(&s, &st)).into_response()
}

#[derive(Deserialize)]
struct SiteSettingsJson {
    site_name: Option<String>,
    allow_signups: Option<bool>,
    allowed_email_domain: Option<String>,
    default_group: Option<String>,
    password_min_length: Option<i64>,
    password_require_upper: Option<bool>,
    password_require_lower: Option<bool>,
    password_require_digit: Option<bool>,
    password_require_special: Option<bool>,
    session_timeout_minutes: Option<i64>,
    smtp_host: Option<String>,
    smtp_port: Option<i64>,
    smtp_user: Option<String>,
    smtp_pass: Option<String>,
    smtp_from: Option<String>,
}

async fn api_admin_settings_save(
    State(s): State<AppState>,
    headers: HeaderMap,
    axum::Json(f): axum::Json<SiteSettingsJson>,
) -> Response {
    let admin = match require_admin_api(&s, &headers) {
        Some(u) => u,
        None => return json_err(StatusCode::FORBIDDEN, "admin access required"),
    };
    if let Some(v) = f.password_min_length {
        if !(4..=256).contains(&v) {
            return json_err(
                StatusCode::BAD_REQUEST,
                "password_min_length must be between 4 and 256",
            );
        }
    }
    if let Some(v) = f.session_timeout_minutes {
        if !(0..=525_600).contains(&v) {
            return json_err(
                StatusCode::BAD_REQUEST,
                "session_timeout_minutes must be between 0 and 525600",
            );
        }
    }
    if let Some(v) = f.smtp_port {
        if !(1..=65535).contains(&v) {
            return json_err(
                StatusCode::BAD_REQUEST,
                "smtp_port must be between 1 and 65535",
            );
        }
    }
    let mut st = {
        let db = s.db.lock().unwrap();
        db.site_settings().unwrap_or_default()
    };
    if let Some(v) = f.site_name {
        st.site_name = v.trim().to_string();
    }
    if let Some(v) = f.allow_signups {
        st.allow_signups = v;
    }
    if let Some(v) = f.allowed_email_domain {
        st.allowed_email_domain = v.trim().to_string();
    }
    if let Some(v) = f.default_group {
        st.default_group = v.trim().to_string();
    }
    if let Some(v) = f.password_min_length {
        st.password_min_length = v;
    }
    if let Some(v) = f.password_require_upper {
        st.password_require_upper = v;
    }
    if let Some(v) = f.password_require_lower {
        st.password_require_lower = v;
    }
    if let Some(v) = f.password_require_digit {
        st.password_require_digit = v;
    }
    if let Some(v) = f.password_require_special {
        st.password_require_special = v;
    }
    if let Some(v) = f.session_timeout_minutes {
        st.session_timeout_minutes = v;
    }
    if let Some(v) = f.smtp_host {
        st.smtp_host = v.trim().to_string();
    }
    if let Some(v) = f.smtp_port {
        st.smtp_port = v;
    }
    if let Some(v) = f.smtp_user {
        st.smtp_user = v.trim().to_string();
    }
    if let Some(v) = f.smtp_pass {
        if !v.is_empty() {
            st.smtp_pass_enc = encrypt_secret(&v);
        }
    }
    if let Some(v) = f.smtp_from {
        st.smtp_from = v.trim().to_string();
    }
    {
        let db = s.db.lock().unwrap();
        if let Err(e) = db.set_site_settings(&st) {
            return json_err(StatusCode::INTERNAL_SERVER_ERROR, &e);
        }
        let _ = db.audit(Some(admin.id), "settings.update", "site_settings");
    }
    axum::Json(admin_settings_json(&s, &st)).into_response()
}

fn detect_image_mime(data: &[u8]) -> Option<&'static str> {
    if data.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if data.starts_with(b"\xff\xd8\xff") {
        Some("image/jpeg")
    } else if data.starts_with(b"GIF87a") || data.starts_with(b"GIF89a") {
        Some("image/gif")
    } else if data.len() >= 12 && &data[0..4] == b"RIFF" && &data[8..12] == b"WEBP" {
        Some("image/webp")
    } else if data.starts_with(b"\x00\x00\x01\x00") {
        Some("image/x-icon")
    } else {
        let head = String::from_utf8_lossy(&data[..data.len().min(4096)]).to_lowercase();
        if head.contains("<svg") {
            Some("image/svg+xml")
        } else {
            None
        }
    }
}

async fn api_logo_upload(State(s): State<AppState>, headers: HeaderMap, body: Bytes) -> Response {
    let admin = match require_admin_api(&s, &headers) {
        Some(u) => u,
        None => return json_err(StatusCode::FORBIDDEN, "admin access required"),
    };
    if body.is_empty() || body.len() > 2_000_000 {
        return json_err(
            StatusCode::BAD_REQUEST,
            "logo must be an image between 1 byte and 2 MB",
        );
    }
    let mime = match detect_image_mime(&body) {
        Some(m) => m,
        None => {
            return json_err(
                StatusCode::BAD_REQUEST,
                "unsupported image type (svg, png, jpeg, gif, webp, ico)",
            )
        }
    };
    {
        let db = s.db.lock().unwrap();
        if let Err(e) = db.set_logo(&body, mime) {
            return json_err(StatusCode::INTERNAL_SERVER_ERROR, &e);
        }
        let _ = db.audit(
            Some(admin.id),
            "settings.logo_update",
            &format!("{mime} {} bytes", body.len()),
        );
    }
    let st = {
        let db = s.db.lock().unwrap();
        db.site_settings().unwrap_or_default()
    };
    axum::Json(serde_json::json!({
        "ok": true,
        "has_custom_logo": true,
        "logo_updated_at": st.logo_updated_at,
        "logo_mime": mime,
    }))
    .into_response()
}

async fn api_logo_delete(State(s): State<AppState>, headers: HeaderMap) -> Response {
    let admin = match require_admin_api(&s, &headers) {
        Some(u) => u,
        None => return json_err(StatusCode::FORBIDDEN, "admin access required"),
    };
    {
        let db = s.db.lock().unwrap();
        if let Err(e) = db.clear_logo() {
            return json_err(StatusCode::INTERNAL_SERVER_ERROR, &e);
        }
        let _ = db.audit(Some(admin.id), "settings.logo_reset", "site_settings");
    }
    axum::Json(serde_json::json!({"ok": true, "has_custom_logo": false})).into_response()
}

async fn api_admin_backup(State(s): State<AppState>, headers: HeaderMap) -> Response {
    let admin = match require_admin_api(&s, &headers) {
        Some(u) => u,
        None => return json_err(StatusCode::FORBIDDEN, "admin access required"),
    };
    let path = {
        let db = s.db.lock().unwrap();
        s.data_dir.join(format!("weld-backup-{}.db", db.now_unix()))
    };
    {
        let db = s.db.lock().unwrap();
        if let Err(e) = db.backup_to(&path) {
            return json_err(StatusCode::INTERNAL_SERVER_ERROR, &e);
        }
        let _ = db.audit(Some(admin.id), "admin.backup", "database");
    }
    match std::fs::read(&path) {
        Ok(bytes) => {
            let _ = std::fs::remove_file(&path);
            let mut resp = Response::new(Body::from(bytes));
            resp.headers_mut().insert(
                header::CONTENT_TYPE,
                axum::http::HeaderValue::from_static("application/x-sqlite3"),
            );
            resp.headers_mut().insert(
                header::CONTENT_DISPOSITION,
                axum::http::HeaderValue::from_static("attachment; filename=\"weld-backup.db\""),
            );
            resp
        }
        Err(e) => json_err(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()),
    }
}

async fn api_groups(State(s): State<AppState>, headers: HeaderMap) -> Response {
    if require_admin(&s, &headers).is_none() {
        return json_err(StatusCode::FORBIDDEN, "admin access required");
    }
    let groups = {
        let db = s.db.lock().unwrap();
        db.list_groups().unwrap_or_default()
    };
    let mut out = Vec::new();
    for (gid, gname) in &groups {
        let members = {
            let db = s.db.lock().unwrap();
            db.group_members(*gid).unwrap_or_default()
        };
        out.push(serde_json::json!({"id": gid, "name": gname, "members": members}));
    }
    axum::Json(serde_json::json!({"groups": out})).into_response()
}

#[derive(Deserialize)]
struct GroupCreateJson {
    name: String,
}

async fn api_group_create(
    State(s): State<AppState>,
    headers: HeaderMap,
    axum::Json(f): axum::Json<GroupCreateJson>,
) -> Response {
    if require_admin(&s, &headers).is_none() {
        return json_err(StatusCode::FORBIDDEN, "admin access required");
    }
    match s.db.lock().unwrap().create_group(f.name.trim()) {
        Ok(id) => axum::Json(serde_json::json!({"id": id})).into_response(),
        Err(e) => json_err(StatusCode::BAD_REQUEST, &e),
    }
}

async fn api_group_add_member(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path(gid): Path<i64>,
    axum::Json(f): axum::Json<GroupMemberForm>,
) -> Response {
    if require_admin(&s, &headers).is_none() {
        return json_err(StatusCode::FORBIDDEN, "admin access required");
    }
    let uid = {
        let db = s.db.lock().unwrap();
        db.user_by_name(f.username.trim())
            .ok()
            .flatten()
            .map(|u| u.id)
    };
    if let Some(uid) = uid {
        let _ = s.db.lock().unwrap().add_group_member(gid, uid);
    }
    axum::Json(serde_json::json!({"ok": true})).into_response()
}

async fn api_protection(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path(name): Path<String>,
) -> Response {
    if api_current_user(&s, &headers).is_err() {
        return json_err(StatusCode::UNAUTHORIZED, "authentication required");
    }
    let p = match lookup_project(&s, &name) {
        Ok(p) => p,
        Err(e) => return json_err(StatusCode::NOT_FOUND, &e),
    };
    let rules = {
        let db = s.db.lock().unwrap();
        db.list_protection(p.id).unwrap_or_default()
    };
    axum::Json(serde_json::json!({"rules": rules.iter().map(|r| serde_json::json!({"id": r.id, "pattern": r.pattern, "forbid_force_push": r.forbid_force_push, "required_approvals": r.required_approvals})).collect::<Vec<_>>()})).into_response()
}

#[derive(Deserialize)]
struct ProtectionJson {
    pattern: String,
    forbid_force_push: bool,
    required_approvals: i64,
}

async fn api_protection_create(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path(name): Path<String>,
    axum::Json(f): axum::Json<ProtectionJson>,
) -> Response {
    if api_current_user(&s, &headers).is_err() {
        return json_err(StatusCode::UNAUTHORIZED, "authentication required");
    }
    let p = match lookup_project(&s, &name) {
        Ok(p) => p,
        Err(e) => return json_err(StatusCode::NOT_FOUND, &e),
    };
    {
        let db = s.db.lock().unwrap();
        let _ = db.set_protection(
            p.id,
            f.pattern.trim(),
            f.forbid_force_push,
            f.required_approvals,
        );
        write_protection_conf(&db, &s.data_dir, p.id);
    }
    axum::Json(serde_json::json!({"ok": true})).into_response()
}

async fn api_protection_delete(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path((name, id)): Path<(String, i64)>,
) -> Response {
    if api_current_user(&s, &headers).is_err() {
        return json_err(StatusCode::UNAUTHORIZED, "authentication required");
    }
    let p = match lookup_project(&s, &name) {
        Ok(p) => p,
        Err(e) => return json_err(StatusCode::NOT_FOUND, &e),
    };
    {
        let db = s.db.lock().unwrap();
        let _ = db.delete_protection(id);
        write_protection_conf(&db, &s.data_dir, p.id);
    }
    axum::Json(serde_json::json!({"ok": true})).into_response()
}

async fn api_webhooks_list(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path(name): Path<String>,
) -> Response {
    if api_current_user(&s, &headers).is_err() {
        return json_err(StatusCode::UNAUTHORIZED, "authentication required");
    }
    let p = match lookup_project(&s, &name) {
        Ok(p) => p,
        Err(e) => return json_err(StatusCode::NOT_FOUND, &e),
    };
    let hooks = {
        let db = s.db.lock().unwrap();
        db.list_webhooks(p.id).unwrap_or_default()
    };
    axum::Json(serde_json::json!({"webhooks": hooks.iter().map(|h| serde_json::json!({"id": h.id, "name": h.name, "url": h.url, "events": h.events})).collect::<Vec<_>>()})).into_response()
}

#[derive(Deserialize)]
struct WebhookJson {
    name: Option<String>,
    url: String,
    events: Option<String>,
    secret: Option<String>,
}

async fn api_webhook_create(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path(name): Path<String>,
    axum::Json(f): axum::Json<WebhookJson>,
) -> Response {
    if api_current_user(&s, &headers).is_err() {
        return json_err(StatusCode::UNAUTHORIZED, "authentication required");
    }
    let p = match lookup_project(&s, &name) {
        Ok(p) => p,
        Err(e) => return json_err(StatusCode::NOT_FOUND, &e),
    };
    let res = {
        let db = s.db.lock().unwrap();
        db.create_webhook(
            p.id,
            f.name.as_deref().unwrap_or("").trim(),
            f.url.trim(),
            f.events.as_deref().unwrap_or("push").trim(),
            f.secret.as_deref().unwrap_or("").trim(),
        )
    };
    match res {
        Ok(h) => axum::Json(serde_json::json!({"id": h.id})).into_response(),
        Err(e) => json_err(StatusCode::BAD_REQUEST, &e),
    }
}

async fn api_webhook_delete(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path((_name, id)): Path<(String, i64)>,
) -> Response {
    if api_current_user(&s, &headers).is_err() {
        return json_err(StatusCode::UNAUTHORIZED, "authentication required");
    }
    let _ = s.db.lock().unwrap().delete_webhook(id);
    axum::Json(serde_json::json!({"ok": true})).into_response()
}

async fn api_secrets_list(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path(name): Path<String>,
) -> Response {
    if api_current_user(&s, &headers).is_err() {
        return json_err(StatusCode::UNAUTHORIZED, "authentication required");
    }
    let p = match lookup_project(&s, &name) {
        Ok(p) => p,
        Err(e) => return json_err(StatusCode::NOT_FOUND, &e),
    };
    let names = {
        let db = s.db.lock().unwrap();
        db.secret_names(p.id).unwrap_or_default()
    };
    axum::Json(serde_json::json!({"secrets": names})).into_response()
}

#[derive(Deserialize)]
struct SecretJson {
    name: String,
    value: String,
}

async fn api_secret_save(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path(name): Path<String>,
    axum::Json(f): axum::Json<SecretJson>,
) -> Response {
    if api_current_user(&s, &headers).is_err() {
        return json_err(StatusCode::UNAUTHORIZED, "authentication required");
    }
    let p = match lookup_project(&s, &name) {
        Ok(p) => p,
        Err(e) => return json_err(StatusCode::NOT_FOUND, &e),
    };
    let enc = encrypt_secret(&f.value);
    let _ = s.db.lock().unwrap().set_secret(p.id, f.name.trim(), &enc);
    axum::Json(serde_json::json!({"ok": true})).into_response()
}

async fn api_secret_delete(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path(name): Path<String>,
    axum::Json(f): axum::Json<SecretDeleteForm>,
) -> Response {
    if api_current_user(&s, &headers).is_err() {
        return json_err(StatusCode::UNAUTHORIZED, "authentication required");
    }
    let p = match lookup_project(&s, &name) {
        Ok(p) => p,
        Err(e) => return json_err(StatusCode::NOT_FOUND, &e),
    };
    let _ = s.db.lock().unwrap().delete_secret(p.id, f.name.trim());
    axum::Json(serde_json::json!({"ok": true})).into_response()
}

async fn api_storage(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path(name): Path<String>,
) -> Response {
    if api_current_user(&s, &headers).is_err() {
        return json_err(StatusCode::UNAUTHORIZED, "authentication required");
    }
    let p = match lookup_project(&s, &name) {
        Ok(p) => p,
        Err(e) => return json_err(StatusCode::NOT_FOUND, &e),
    };
    let root = s
        .data_dir
        .join("site")
        .join("projects")
        .join(p.id.to_string());
    let quota = {
        let db = s.db.lock().unwrap();
        db.project_quota(p.id).unwrap_or(0)
    };
    axum::Json(serde_json::json!({"bytes": dir_size(&root), "quota_bytes": quota})).into_response()
}

#[derive(Deserialize)]
struct QuotaJson {
    quota_bytes: i64,
}

async fn api_storage_quota(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path(name): Path<String>,
    axum::Json(f): axum::Json<QuotaJson>,
) -> Response {
    if api_current_user(&s, &headers).is_err() {
        return json_err(StatusCode::UNAUTHORIZED, "authentication required");
    }
    let p = match lookup_project(&s, &name) {
        Ok(p) => p,
        Err(e) => return json_err(StatusCode::NOT_FOUND, &e),
    };
    let _ =
        s.db.lock()
            .unwrap()
            .set_project_quota(p.id, f.quota_bytes.max(0));
    axum::Json(serde_json::json!({"ok": true})).into_response()
}

async fn api_storage_cleanup(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path(name): Path<String>,
) -> Response {
    let user = match api_current_user(&s, &headers) {
        Ok(u) => u,
        Err(r) => return r,
    };
    let p = match lookup_project(&s, &name) {
        Ok(p) => p,
        Err(e) => return json_err(StatusCode::NOT_FOUND, &e),
    };
    let failed: Vec<i64> = {
        let db = s.db.lock().unwrap();
        db.list_builds(Some(p.id), None)
            .unwrap_or_default()
            .into_iter()
            .filter(|b| b.status == "failed" || b.status == "cancelled")
            .map(|b| b.id)
            .collect()
    };
    let mut freed = 0u64;
    for id in &failed {
        let dir = s
            .data_dir
            .join("site")
            .join("projects")
            .join(p.id.to_string())
            .join("builds")
            .join(format!("{id}-artifacts"));
        freed += dir_size(&dir);
        let _ = std::fs::remove_dir_all(&dir);
    }
    let _ = s.db.lock().unwrap().audit(
        Some(user.id),
        "storage.cleanup",
        &format!("{} ({} bytes)", p.path, freed),
    );
    axum::Json(serde_json::json!({"ok": true, "freed_bytes": freed})).into_response()
}

async fn api_dashboards(State(s): State<AppState>, headers: HeaderMap) -> Response {
    let user = match api_current_user(&s, &headers) {
        Ok(u) => u,
        Err(r) => return r,
    };
    let (custom, counts) = {
        let db = s.db.lock().unwrap();
        let custom = db.list_dashboards(user.id).unwrap_or_default();
        let issues = db.list_issues(None).unwrap_or_default();
        let pulls = db.list_pulls(None).unwrap_or_default();
        let builds = db.list_builds(None, None).unwrap_or_default();
        let projects = db.list_projects().unwrap_or_default();
        (
            custom,
            serde_json::json!({
                "projects": projects.len(),
                "open_issues": issues.iter().filter(|i| i.state != "Closed").count(),
                "open_pulls": pulls.iter().filter(|pr| pr.state == "open").count(),
                "builds_success": builds.iter().filter(|b| b.status == "success").count(),
                "builds_total": builds.len(),
            }),
        )
    };
    axum::Json(serde_json::json!({
        "counts": counts,
        "custom": custom.iter().map(|d| serde_json::json!({"id": d.id, "name": d.name, "gadgets": d.gadgets})).collect::<Vec<_>>(),
    }))
    .into_response()
}

#[derive(Deserialize)]
struct DashboardJson {
    name: String,
    gadgets: String,
}

async fn api_dashboard_create(
    State(s): State<AppState>,
    headers: HeaderMap,
    axum::Json(f): axum::Json<DashboardJson>,
) -> Response {
    let user = match api_current_user(&s, &headers) {
        Ok(u) => u,
        Err(r) => return r,
    };
    match s
        .db
        .lock()
        .unwrap()
        .create_dashboard(user.id, f.name.trim(), &f.gadgets)
    {
        Ok(d) => axum::Json(serde_json::json!({"id": d.id})).into_response(),
        Err(e) => json_err(StatusCode::BAD_REQUEST, &e),
    }
}

async fn api_cluster(State(s): State<AppState>, headers: HeaderMap) -> Response {
    if api_current_user(&s, &headers).is_err() {
        return json_err(StatusCode::UNAUTHORIZED, "authentication required");
    }
    let nodes = {
        let db = s.db.lock().unwrap();
        db.cluster_nodes().unwrap_or_default()
    };
    axum::Json(serde_json::json!({"nodes": nodes.iter().map(|(n, seen)| serde_json::json!({"name": n, "last_seen_at": seen})).collect::<Vec<_>>()})).into_response()
}

async fn api_audit(State(s): State<AppState>, headers: HeaderMap) -> Response {
    if require_admin(&s, &headers).is_none() {
        // Audit page was not admin-gated historically; require login at minimum.
        if api_current_user(&s, &headers).is_err() {
            return json_err(StatusCode::UNAUTHORIZED, "authentication required");
        }
    }
    let rows = {
        let db = s.db.lock().unwrap();
        db.audit_log().unwrap_or_default()
    };
    axum::Json(serde_json::json!({"entries": rows.iter().map(|e| serde_json::json!({"id": e.id, "user_id": e.user_id, "action": e.action, "target": e.target, "created_at": e.created_at})).collect::<Vec<_>>()})).into_response()
}

async fn api_ai_settings(State(s): State<AppState>, headers: HeaderMap) -> Response {
    if api_current_user(&s, &headers).is_err() {
        return json_err(StatusCode::UNAUTHORIZED, "authentication required");
    }
    let settings = {
        let db = s.db.lock().unwrap();
        db.ai_settings().unwrap_or_default()
    };
    axum::Json(serde_json::json!({
        "base_url": settings.base_url,
        "model": settings.model,
        "has_api_key": !settings.api_key.is_empty(),
        "api_key_tail": settings.api_key.chars().rev().take(4).collect::<String>().chars().rev().collect::<String>(),
    }))
    .into_response()
}

#[derive(Deserialize)]
struct AiSettingsJson {
    base_url: Option<String>,
    api_key: Option<String>,
    model: Option<String>,
}

async fn api_ai_settings_save(
    State(s): State<AppState>,
    headers: HeaderMap,
    axum::Json(f): axum::Json<AiSettingsJson>,
) -> Response {
    if api_current_user(&s, &headers).is_err() {
        return json_err(StatusCode::UNAUTHORIZED, "authentication required");
    }
    let settings = weld_db::AiSettings {
        base_url: f.base_url.unwrap_or_default().trim().to_string(),
        api_key: f.api_key.unwrap_or_default().trim().to_string(),
        model: f.model.unwrap_or_default().trim().to_string(),
    };
    let _ = s.db.lock().unwrap().set_ai_settings(&settings);
    axum::Json(serde_json::json!({"ok": true})).into_response()
}

#[derive(Deserialize)]
struct AiChatJson {
    message: String,
}

async fn api_ai_chat(
    State(s): State<AppState>,
    headers: HeaderMap,
    axum::Json(f): axum::Json<AiChatJson>,
) -> Response {
    let user = match api_current_user(&s, &headers) {
        Ok(u) => u,
        Err(r) => return r,
    };
    let settings = {
        let db = s.db.lock().unwrap();
        db.ai_settings().unwrap_or_default()
    };
    let state2 = s.clone();
    match tokio::task::spawn_blocking(move || {
        ai_chat_blocking(settings, user.id, state2, f.message)
    })
    .await
    {
        Ok(Ok(text)) => axum::Json(serde_json::json!({"answer": text})).into_response(),
        Ok(Err(e)) => axum::Json(serde_json::json!({"error": e})).into_response(),
        Err(e) => json_err(
            StatusCode::INTERNAL_SERVER_ERROR,
            &format!("ai worker failed: {e}"),
        ),
    }
}

#[derive(Deserialize)]
struct ImportJson {
    name: String,
    url: String,
    description: Option<String>,
}

async fn api_import(
    State(s): State<AppState>,
    headers: HeaderMap,
    axum::Json(f): axum::Json<ImportJson>,
) -> Response {
    let user = match api_current_user(&s, &headers) {
        Ok(u) => u,
        Err(r) => return r,
    };
    let url = f.url.trim().to_string();
    if url.is_empty() || url.starts_with('-') {
        return json_err(StatusCode::BAD_REQUEST, "invalid repository URL");
    }
    let project = {
        let db = s.db.lock().unwrap();
        db.create_project(
            f.name.trim(),
            None,
            f.description.as_deref().unwrap_or("").trim(),
        )
    };
    let project = match project {
        Ok(p) => p,
        Err(e) => return json_err(StatusCode::BAD_REQUEST, &e),
    };
    let dest = weld_git::bare_path(&s.data_dir, project.id);
    let result = tokio::task::spawn_blocking({
        let url = url.clone();
        let dest = dest.clone();
        move || weld_git::fork_bare(std::path::Path::new(&url), &dest)
    })
    .await;
    match result {
        Ok(Ok(())) => {
            write_hook_files(&s.data_dir, s.port, project.id);
            let _ =
                s.db.lock()
                    .unwrap()
                    .audit(Some(user.id), "project.import", &project.path);
            axum::Json(serde_json::json!({"project": {"id": project.id, "path": project.path}}))
                .into_response()
        }
        Ok(Err(e)) => json_err(
            StatusCode::BAD_REQUEST,
            &format!("import clone failed: {e}"),
        ),
        Err(e) => json_err(
            StatusCode::INTERNAL_SERVER_ERROR,
            &format!("import worker failed: {e}"),
        ),
    }
}

fn comment_views(s: &AppState, p: &weld_db::Project) -> Vec<serde_json::Value> {
    let bare = weld_git::bare_path(&s.data_dir, p.id);
    let head_oid = weld_git::head_oid(&bare);
    let comments = {
        let db = s.db.lock().unwrap();
        db.list_code_comments(p.id).unwrap_or_default()
    };
    let mut file_lines: std::collections::HashMap<String, Vec<String>> =
        std::collections::HashMap::new();
    for c in &comments {
        if !file_lines.contains_key(&c.path) {
            let content = weld_git::show_file(&bare, "HEAD", &c.path).unwrap_or_default();
            file_lines.insert(
                c.path.clone(),
                content.lines().map(|l| l.trim().to_string()).collect(),
            );
        }
    }
    comments
        .iter()
        .map(|c| {
            let (disp_line, note) = if c.commit_oid == head_oid || c.line_text.is_empty() {
                (c.line_start, String::new())
            } else if let Some(lines) = file_lines.get(&c.path) {
                let orig = c.line_start.max(1) as usize;
                match lines.iter().enumerate().filter(|(_, l)| **l == c.line_text).min_by_key(|(idx, _)| idx.abs_diff(orig.saturating_sub(1))) {
                    Some((idx, _)) => ((idx + 1) as i64, format!("remapped {} → {}", c.line_start, idx + 1)),
                    None => (c.line_start, format!("line moved/removed since @{}", &c.commit_oid[..c.commit_oid.len().min(8)])),
                }
            } else {
                (c.line_start, String::new())
            };
            serde_json::json!({"id": c.id, "path": c.path, "line": disp_line, "original_line": c.line_start, "body": c.body, "resolved": c.resolved, "note": note, "commit_oid": c.commit_oid})
        })
        .collect()
}

async fn api_code_comments(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path(name): Path<String>,
) -> Response {
    if api_current_user(&s, &headers).is_err() {
        return json_err(StatusCode::UNAUTHORIZED, "authentication required");
    }
    let p = match lookup_project(&s, &name) {
        Ok(p) => p,
        Err(e) => return json_err(StatusCode::NOT_FOUND, &e),
    };
    axum::Json(serde_json::json!({"comments": comment_views(&s, &p)})).into_response()
}

#[derive(Deserialize)]
struct CodeCommentJson {
    path: String,
    line_start: i64,
    body: String,
}

async fn api_code_comment_create(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path(name): Path<String>,
    axum::Json(f): axum::Json<CodeCommentJson>,
) -> Response {
    let user = match api_current_user(&s, &headers) {
        Ok(u) => u,
        Err(r) => return r,
    };
    let p = match lookup_project(&s, &name) {
        Ok(p) => p,
        Err(e) => return json_err(StatusCode::NOT_FOUND, &e),
    };
    let bare = weld_git::bare_path(&s.data_dir, p.id);
    let oid = weld_git::head_oid(&bare);
    let line_text = weld_git::show_file(&bare, "HEAD", f.path.trim())
        .map(|content| {
            content
                .lines()
                .nth(f.line_start.saturating_sub(1) as usize)
                .unwrap_or("")
                .trim()
                .to_string()
        })
        .unwrap_or_default();
    let _ = s.db.lock().unwrap().add_code_comment(
        p.id,
        &oid,
        f.path.trim(),
        f.line_start,
        &f.body,
        user.id,
        &line_text,
    );
    axum::Json(serde_json::json!({"ok": true})).into_response()
}

async fn api_code_comment_resolve(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path((_name, id)): Path<(String, i64)>,
) -> Response {
    if api_current_user(&s, &headers).is_err() {
        return json_err(StatusCode::UNAUTHORIZED, "authentication required");
    }
    let _ = s.db.lock().unwrap().resolve_code_comment(id);
    axum::Json(serde_json::json!({"ok": true})).into_response()
}

async fn api_spec(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path(name): Path<String>,
) -> Response {
    if api_current_user(&s, &headers).is_err() {
        return json_err(StatusCode::UNAUTHORIZED, "authentication required");
    }
    let p = match lookup_project(&s, &name) {
        Ok(p) => p,
        Err(e) => return json_err(StatusCode::NOT_FOUND, &e),
    };
    let bare = weld_git::bare_path(&s.data_dir, p.id);
    let text = weld_git::show_file(&bare, "HEAD", ".onedev-buildspec.yml").unwrap_or_default();
    let jobs: Vec<String> = weld_ci::parse_buildspec(&text)
        .map(|sp| sp.jobs.iter().map(|j| j.name.clone()).collect())
        .unwrap_or_default();
    axum::Json(serde_json::json!({"text": text, "jobs": jobs})).into_response()
}

async fn api_packages(
    State(s): State<AppState>,
    headers: HeaderMap,
    Path(name): Path<String>,
) -> Response {
    if api_current_user(&s, &headers).is_err() {
        return json_err(StatusCode::UNAUTHORIZED, "authentication required");
    }
    let p = match lookup_project(&s, &name) {
        Ok(p) => p,
        Err(e) => return json_err(StatusCode::NOT_FOUND, &e),
    };
    let packs = {
        let db = s.db.lock().unwrap();
        db.list_packs(Some(p.id), None, None).unwrap_or_default()
    };
    axum::Json(serde_json::json!({"packages": packs.iter().map(|pk| serde_json::json!({"format": pk.format, "name": pk.name, "version": pk.version, "filename": pk.filename, "size": pk.size, "sha256": pk.blob_sha256})).collect::<Vec<_>>()})).into_response()
}

async fn api_packages_global(State(s): State<AppState>, headers: HeaderMap) -> Response {
    if api_current_user(&s, &headers).is_err() {
        return json_err(StatusCode::UNAUTHORIZED, "authentication required");
    }
    let packs = {
        let db = s.db.lock().unwrap();
        db.list_packs(None, None, None).unwrap_or_default()
    };
    let projects: std::collections::HashMap<i64, String> = {
        let db = s.db.lock().unwrap();
        db.list_projects()
            .unwrap_or_default()
            .into_iter()
            .map(|p| (p.id, p.path))
            .collect()
    };
    axum::Json(serde_json::json!({"packages": packs.iter().map(|pk| serde_json::json!({"project": projects.get(&pk.project_id).cloned().unwrap_or_default(), "format": pk.format, "name": pk.name, "version": pk.version, "filename": pk.filename, "size": pk.size})).collect::<Vec<_>>()})).into_response()
}

async fn api_workspaces_global(State(s): State<AppState>, headers: HeaderMap) -> Response {
    if api_current_user(&s, &headers).is_err() {
        return json_err(StatusCode::UNAUTHORIZED, "authentication required");
    }
    let list = {
        let db = s.db.lock().unwrap();
        db.list_workspaces(None).unwrap_or_default()
    };
    axum::Json(serde_json::json!({"workspaces": list.iter().map(|w| serde_json::json!({"id": w.id, "project_id": w.project_id, "name": w.name, "branch": w.branch, "status": w.status})).collect::<Vec<_>>()})).into_response()
}

#[derive(Deserialize)]
struct PullCreateJson {
    project: String,
    title: String,
    body: Option<String>,
    source_branch: String,
    target_branch: String,
    merge_strategy: Option<String>,
}

async fn api_pull_create_json(
    State(s): State<AppState>,
    headers: HeaderMap,
    axum::Json(f): axum::Json<PullCreateJson>,
) -> Response {
    let user = match api_current_user(&s, &headers) {
        Ok(u) => u,
        Err(r) => return r,
    };
    let p = match lookup_project(&s, &f.project) {
        Ok(p) => p,
        Err(e) => return json_err(StatusCode::NOT_FOUND, &e),
    };
    let strategy = f
        .merge_strategy
        .clone()
        .unwrap_or_else(|| "CREATE_MERGE_COMMIT_IF_NECESSARY".to_string());
    let created = {
        let db = s.db.lock().unwrap();
        db.create_pull(
            p.id,
            f.title.trim(),
            f.body.as_deref().unwrap_or(""),
            f.source_branch.trim(),
            f.target_branch.trim(),
            user.id,
            &strategy,
        )
    };
    match created {
        Ok(pr) => {
            let _ = enqueue_triggered(
                &s,
                &p,
                &pr.source_branch.clone(),
                "",
                TriggerKind::PullOpened,
            );
            let link = format!("/projects/{}/~pulls/{}", p.path, pr.number);
            let watchers =
                s.db.lock()
                    .unwrap()
                    .watchers("project", p.id)
                    .unwrap_or_default();
            notify_many(
                &s,
                &watchers,
                Some(user.id),
                "pull.opened",
                &format!("New pull request #{}: {}", pr.number, pr.title),
                &link,
            );
            fire_webhooks(
                s.clone(),
                p.id,
                "pull.opened",
                serde_json::json!({"project": p.path, "number": pr.number, "title": pr.title}),
            );
            axum::Json(serde_json::json!({"number": pr.number, "title": pr.title})).into_response()
        }
        Err(e) => json_err(StatusCode::BAD_REQUEST, &e),
    }
}

fn b64_decode(input: &str) -> Option<Vec<u8>> {
    fn val(c: u8) -> Option<u32> {
        match c {
            b'A'..=b'Z' => Some((c - b'A') as u32),
            b'a'..=b'z' => Some((c - b'a' + 26) as u32),
            b'0'..=b'9' => Some((c - b'0' + 52) as u32),
            b'+' | b'-' => Some(62),
            b'/' | b'_' => Some(63),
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
    let db = state.db.lock().ok()?;
    // Bearer access token.
    if let Some(token) = raw.strip_prefix("Bearer ") {
        let user = db
            .user_by_access_token(&sha256_hex(token.trim().as_bytes()))
            .ok()??;
        return if user.disabled { None } else { Some(user) };
    }
    let encoded = raw.strip_prefix("Basic ")?;
    let decoded = b64_decode(encoded.trim())?;
    let text = String::from_utf8(decoded).ok()?;
    let (name, pass) = text.split_once(':')?;
    if let Some(user) = db.user_by_name(name).ok()? {
        if !user.disabled && weld_auth::verify_password(pass, &user.pass_hash) {
            return Some(user);
        }
    }
    // Access token presented as the Basic password.
    let user = db
        .user_by_access_token(&sha256_hex(pass.as_bytes()))
        .ok()??;
    if user.disabled {
        None
    } else {
        Some(user)
    }
}

/// Git smart-HTTP transport via `git http-backend` (CGI).
/// Clone URL: http://<host>/projects/<name>.git
/// Upload-pack is public-read; receive-pack requires session or Basic auth.
fn lfs_path(data_dir: &std::path::Path, oid: &str) -> Option<PathBuf> {
    if oid.len() != 64 || !oid.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    Some(data_dir.join("lfs").join(oid))
}

/// Minimal Git LFS basic-transfer API: batch negotiation, object PUT/GET.
/// Uploads require session/Basic auth; downloads are public-read.
async fn lfs_dispatch(
    s: AppState,
    headers: HeaderMap,
    mut req: Request<Body>,
    p: &weld_db::Project,
    sub: &str,
) -> Response {
    let method = req.method().clone();
    let authed = current_user(&s, &headers).is_some() || basic_auth_user(&s, &headers).is_some();
    // Batch endpoint: POST info/lfs/objects/batch
    if sub == "info/lfs/objects/batch" {
        let body: Bytes = axum::body::to_bytes(std::mem::take(req.body_mut()), 16 * 1024 * 1024)
            .await
            .unwrap_or_default();
        let req_json: serde_json::Value =
            serde_json::from_slice(&body).unwrap_or(serde_json::json!({}));
        let operation = req_json["operation"]
            .as_str()
            .unwrap_or("download")
            .to_string();
        let objects = req_json["objects"].as_array().cloned().unwrap_or_default();
        let mut out_objects = Vec::new();
        for obj in &objects {
            let oid = obj["oid"].as_str().unwrap_or_default().to_string();
            let size = obj["size"].as_i64().unwrap_or(0);
            let exists = lfs_path(&s.data_dir, &oid)
                .map(|path| path.exists())
                .unwrap_or(false);
            let href = format!("/projects/{}.git/info/lfs/objects/{oid}", p.path);
            if operation == "upload" {
                if exists {
                    out_objects.push(serde_json::json!({"oid": oid, "size": size}));
                } else {
                    out_objects.push(serde_json::json!({"oid": oid, "size": size, "actions": {"upload": {"href": href, "header": {}}}}));
                }
            } else if exists {
                out_objects.push(serde_json::json!({"oid": oid, "size": size, "actions": {"download": {"href": href, "header": {}}}}));
            } else {
                out_objects.push(serde_json::json!({"oid": oid, "size": size, "error": {"code": 404, "message": "object not found"}}));
            }
        }
        return axum::Json(serde_json::json!({"transfer": "basic", "objects": out_objects}))
            .into_response();
    }
    // Object upload/download: info/lfs/objects/<oid>
    if let Some(oid) = sub.strip_prefix("info/lfs/objects/") {
        let Some(path) = lfs_path(&s.data_dir, oid) else {
            return (StatusCode::BAD_REQUEST, "invalid oid").into_response();
        };
        if method == axum::http::Method::PUT {
            if !authed {
                return (StatusCode::UNAUTHORIZED, "authentication required").into_response();
            }
            let body: Bytes =
                axum::body::to_bytes(std::mem::take(req.body_mut()), 512 * 1024 * 1024)
                    .await
                    .unwrap_or_default();
            if sha256_hex(&body) != oid {
                return (StatusCode::UNPROCESSABLE_ENTITY, "digest mismatch").into_response();
            }
            if let Some(parent) = path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            return match std::fs::write(&path, &body) {
                Ok(()) => StatusCode::OK.into_response(),
                Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
            };
        }
        if method == axum::http::Method::GET {
            return match std::fs::read(&path) {
                Ok(bytes) => (
                    [(header::CONTENT_TYPE, "application/octet-stream")],
                    Bytes::from(bytes),
                )
                    .into_response(),
                Err(_) => (StatusCode::NOT_FOUND, "object not found").into_response(),
            };
        }
    }
    (StatusCode::NOT_FOUND, "lfs endpoint not found").into_response()
}

#[derive(rust_embed::Embed)]
#[folder = "../../ui/build"]
struct Assets;

/// Serve embedded SvelteKit assets, falling back to index.html for
/// client-side routes (HTML navigations that are not git endpoints).
fn serve_spa(path: &str, headers: &HeaderMap) -> Option<Response> {
    let rel = path.trim_start_matches('/');
    if !rel.is_empty() {
        if let Some(file) = Assets::get(rel) {
            let mime = mime_guess::from_path(rel).first_or_octet_stream();
            return Some(
                (
                    [(header::CONTENT_TYPE, mime.essence_str().to_string())],
                    Bytes::from(file.data.into_owned()),
                )
                    .into_response(),
            );
        }
    }
    let accept = headers
        .get(header::ACCEPT)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    let file_ext = rel.rsplit('.').next().unwrap_or("");
    let looks_like_asset =
        !file_ext.is_empty() && file_ext.len() <= 5 && rel.contains('.') && !rel.contains('/');
    let wants_html = accept.contains("text/html") || accept.is_empty() || accept.contains("*/*");
    if wants_html && !path.contains(".git") && !looks_like_asset {
        if let Some(index) = Assets::get("index.html") {
            return Some(
                (
                    [(header::CONTENT_TYPE, "text/html; charset=utf-8")],
                    Bytes::from(index.data.into_owned()),
                )
                    .into_response(),
            );
        }
    }
    None
}

/// GET handler for SPA page paths that also carry a legacy POST form
/// endpoint (e.g. /login): serves the embedded app shell.
async fn spa_page(headers: HeaderMap) -> Response {
    match serve_spa("/", &headers) {
        Some(resp) => resp,
        None => (StatusCode::NOT_FOUND, "not found").into_response(),
    }
}

async fn git_fallback(
    State(s): State<AppState>,
    uri: Uri,
    headers: HeaderMap,
    mut req: Request<Body>,
) -> Response {
    let path = uri.path().to_string();
    if req.method() == axum::http::Method::GET {
        if let Some(resp) = serve_spa(&path, &headers) {
            return resp;
        }
    }
    let Some(rest) = path.strip_prefix("/projects/") else {
        tracing::debug!(target: "weld::http", method = %req.method(), path = %path, "unmatched route");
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
    if sub.starts_with("info/lfs") {
        return lfs_dispatch(s, headers, req, &p, sub).await;
    }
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
    // GPG signature verification against the author's registered keys.
    let sig_badge = {
        let author_email = weld_git::commit_author_email(&bare, &oid).unwrap_or_default();
        let author = {
            let db = s.db.lock().unwrap();
            db.user_by_email(&author_email).ok().flatten()
        };
        match author {
            Some(author) => {
                let keys = {
                    let db = s.db.lock().unwrap();
                    db.list_gpg_keys(author.id).unwrap_or_default()
                };
                match keys.first() {
                    Some(key) => {
                        match weld_git::verify_commit_signature(&bare, &oid, &key.public_key) {
                            Ok(msg) => format!(
                                "<p>{} Signature: <code>{}</code></p>",
                                if msg.starts_with("verified") {
                                    "✓"
                                } else {
                                    "✗"
                                },
                                weld_web::esc(&msg)
                            ),
                            Err(e) => {
                                format!("<p class='muted'>Signature: {}</p>", weld_web::esc(&e))
                            }
                        }
                    }
                    None => String::new(),
                }
            }
            None => String::new(),
        }
    };
    let body = format!(
        "<div class='card'><h1>Commit {}</h1>{sig_badge}<pre>{}</pre></div>",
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
        .route("/healthz", get(healthz))
        .route("/metrics", get(metrics))
        .route("/login", get(spa_page).post(login))
        .route("/signup", get(spa_page).post(signup))
        .route("/logout", get(spa_page).post(logout))
        .route("/projects/new", get(spa_page).post(create_project))
        .route("/projects/{name}/~edit", post(edit_file))
        .route("/projects/{name}/~branches/create", post(branch_create))
        .route("/projects/{name}/~branches/delete", post(branch_delete))
        .route("/projects/{name}/~pulls", post(pull_create))
        .route(
            "/projects/{name}/~pulls/{number}/comments",
            post(pull_comment),
        )
        .route(
            "/projects/{name}/~pulls/{number}/reviews",
            post(pull_review),
        )
        .route("/projects/{name}/~pulls/{number}/merge", post(pull_merge))
        .route(
            "/projects/{name}/~pulls/{number}/discard",
            post(pull_discard),
        )
        .route("/projects/{name}/~pulls/{number}/reopen", post(pull_reopen))
        .route("/projects/{name}/~code-comments", post(code_comment_create))
        .route(
            "/projects/{name}/~code-comments/{id}/resolve",
            post(code_comment_resolve),
        )
        .route("/~saved-queries", post(saved_query_create))
        .route("/projects/{name}/~issues", post(issue_create))
        .route(
            "/projects/{name}/~issues/{number}/comments",
            post(issue_comment),
        )
        .route(
            "/projects/{name}/~issues/{number}/update",
            post(issue_update),
        )
        .route("/projects/{name}/~issues/{number}/work", post(issue_work))
        .route("/projects/{name}/~iterations", post(iteration_create))
        .route("/projects/{name}/~service-desk", post(service_desk_create))
        .route("/projects/{name}/~builds", post(build_run))
        .route("/projects/{name}/~builds/{id}/log", get(build_log))
        .route("/projects/{name}/~builds/{id}/cancel", post(build_cancel))
        .route("/projects/{name}/~builds/{job}/badge.svg", get(build_badge))
        .route("/projects/{name}/~ci/save", post(ci_save))
        .route("/agent/register", post(agent_register))
        .route("/agent/heartbeat", post(agent_heartbeat))
        .route("/agent/claim", post(agent_claim))
        .route("/agent/builds/{id}/archive", get(agent_archive))
        .route("/agent/builds/{id}/log", post(agent_submit_log))
        .route("/~ai/settings", post(ai_settings_save))
        .route("/~ai/chat", post(ai_chat))
        .route("/mcp", post(mcp_handler))
        .route("/api/projects", get(api_projects))
        .route("/api/issues", get(api_issues_list).post(api_issue_create))
        .route("/api/pulls", get(api_pulls_list).post(api_pull_create_json))
        .route("/api/builds", get(api_builds))
        .route("/api/builds/run", post(api_build_run))
        .route("/cluster/heartbeat", post(cluster_heartbeat))
        .route("/projects/{name}/~storage/quota", post(storage_quota))
        .route("/projects/{name}/~storage/cleanup", post(storage_cleanup))
        .route("/~dashboards", post(dashboard_create))
        .route(
            "/~admin/users/{id}/toggle-disabled",
            post(admin_user_toggle_disabled),
        )
        .route(
            "/~admin/users/{id}/toggle-admin",
            post(admin_user_toggle_admin),
        )
        .route("/~admin/groups", post(admin_group_create))
        .route("/~admin/groups/{id}/members", post(admin_group_add_member))
        .route("/projects/{name}/~settings/secrets", post(secret_save))
        .route(
            "/projects/{name}/~settings/secrets/delete",
            post(secret_delete),
        )
        .route(
            "/projects/{name}/~builds/{id}/reports/{filename}",
            get(report_download),
        )
        .route("/~import", post(import_submit))
        .route("/auth/oidc/login", get(oidc_login))
        .route("/auth/oidc/callback", get(oidc_callback))
        .route("/internal/push", post(internal_push))
        .route("/~profile/ssh-keys", post(ssh_key_add))
        .route("/~profile/ssh-keys/{id}/delete", post(ssh_key_delete))
        .route("/login/2fa", get(spa_page).post(login_2fa))
        .route("/~profile/tokens", post(token_create))
        .route("/~profile/tokens/{id}/delete", post(token_delete))
        .route("/~profile/totp/setup", post(totp_setup))
        .route("/~profile/totp/enable", post(totp_enable))
        .route("/~profile/totp/disable", post(totp_disable))
        .route("/~profile/gpg", post(gpg_add))
        .route("/~profile/gpg/{id}/delete", post(gpg_delete))
        .route("/~password-reset/request", post(reset_request))
        .route("/~password-reset/consume", post(reset_consume))
        .route("/~notifications/read-all", post(notifications_read_all))
        .route("/~notifications/{id}/read", post(notification_read))
        .route("/projects/{name}/~watch", post(project_watch))
        .route("/projects/{name}/~fork", post(project_fork))
        .route("/projects/{name}/~issues/{number}/watch", post(issue_watch))
        .route(
            "/projects/{name}/~issues/{number}/reaction",
            post(issue_reaction),
        )
        .route("/projects/{name}/~pulls/{number}/watch", post(pull_watch))
        .route(
            "/projects/{name}/~pulls/{number}/reaction",
            post(pull_reaction),
        )
        .route("/projects/{name}/~settings/webhooks", post(webhook_create))
        .route(
            "/projects/{name}/~settings/webhooks/{id}/delete",
            post(webhook_delete),
        )
        .route(
            "/projects/{name}/~settings/protection",
            post(protection_create),
        )
        .route(
            "/projects/{name}/~settings/protection/{id}/delete",
            post(protection_delete),
        )
        .route("/projects/{name}/~wiki", post(wiki_create))
        .route("/projects/{name}/~wiki/{page}", post(wiki_save))
        .route("/projects/{name}/~compare", get(compare_page))
        .route("/projects/{name}/~upload", post(upload_file))
        .route("/nuget/{name}/v3/index.json", get(nuget_index))
        .route("/nuget/{name}/push", put(nuget_push))
        .route(
            "/nuget/{name}/v3-flatcontainer/{id}/index.json",
            get(nuget_flat_index),
        )
        .route(
            "/nuget/{name}/v3-flatcontainer/{id}/{version}/{file}",
            get(nuget_download),
        )
        .route("/helm/{name}/api/charts", put(helm_push))
        .route("/helm/{name}/index.yaml", get(helm_index))
        .route("/cargo/{name}/index/config.json", get(cargo_config))
        .route("/cargo/{name}/index/{*path}", get(cargo_index))
        .route(
            "/cargo/{name}/api/v1/crates/{crate}/{version}/download",
            get(cargo_download),
        )
        .route("/cargo/{name}/api/v1/crates/new", put(cargo_publish))
        .route("/gems/{name}/api/v1/gems", post(gem_push))
        .route("/gems/{name}/specs.4.8.gz", get(gem_specs))
        .route("/gems/{name}/latest_specs.4.8.gz", get(gem_specs_latest))
        .route("/gems/{name}/prerelease_specs.4.8.gz", get(gem_specs))
        .route(
            "/gems/{name}/quick/Marshal.4.8/index.rz",
            get(gem_quick_index),
        )
        .route(
            "/gems/{name}/quick/Marshal.4.8/{*full}",
            get(gem_quick_spec),
        )
        .route("/gems/{name}/gems/{file}", get(gem_download))
        .route("/api/palette", get(api_palette))
        .route("/api/auth/signup", post(api_auth_signup))
        .route("/api/auth/login", post(api_auth_login))
        .route("/api/auth/2fa", post(api_auth_2fa))
        .route("/api/auth/logout", post(api_auth_logout))
        .route("/api/auth/me", get(api_auth_me))
        .route("/api/projects", post(api_project_create))
        .route("/api/projects/{name}", get(api_project_detail))
        .route("/api/projects/{name}/tree", get(api_project_tree))
        .route("/api/projects/{name}/file", get(api_project_file))
        .route("/api/projects/{name}/blame", get(api_project_blame))
        .route("/api/projects/{name}/commits", get(api_project_commits))
        .route(
            "/api/projects/{name}/commits/{oid}",
            get(api_project_commit),
        )
        .route("/api/projects/{name}/compare", get(api_project_compare))
        .route("/api/projects/{name}/stats", get(api_stats))
        .route("/api/projects/{name}/spec", get(api_spec))
        .route("/api/projects/{name}/packages", get(api_packages))
        .route(
            "/api/projects/{name}/iterations",
            get(api_iterations).post(api_iteration_create),
        )
        .route("/api/projects/{name}/storage", get(api_storage))
        .route(
            "/api/projects/{name}/storage/quota",
            post(api_storage_quota),
        )
        .route(
            "/api/projects/{name}/storage/cleanup",
            post(api_storage_cleanup),
        )
        .route(
            "/api/projects/{name}/settings/protection",
            get(api_protection).post(api_protection_create),
        )
        .route(
            "/api/projects/{name}/settings/protection/{id}/delete",
            post(api_protection_delete),
        )
        .route(
            "/api/projects/{name}/settings/webhooks",
            get(api_webhooks_list).post(api_webhook_create),
        )
        .route(
            "/api/projects/{name}/settings/webhooks/{id}/delete",
            post(api_webhook_delete),
        )
        .route(
            "/api/projects/{name}/settings/secrets",
            get(api_secrets_list).post(api_secret_save),
        )
        .route(
            "/api/projects/{name}/settings/secrets/delete",
            post(api_secret_delete),
        )
        .route(
            "/api/projects/{name}/code-comments",
            get(api_code_comments).post(api_code_comment_create),
        )
        .route(
            "/api/projects/{name}/code-comments/{id}/resolve",
            post(api_code_comment_resolve),
        )
        .route("/api/projects/{name}/wiki", get(api_wiki_list))
        .route(
            "/api/projects/{name}/wiki/{page}",
            get(api_wiki_page).put(api_wiki_put),
        )
        .route(
            "/api/projects/{name}/workspaces",
            get(api_workspaces).post(api_workspace_create),
        )
        .route(
            "/api/workspaces/{name}/{id}/{action}",
            post(api_workspace_action),
        )
        .route("/api/issues/{name}/{number}", get(api_issue_detail))
        .route(
            "/api/issues/{name}/{number}/comments",
            post(api_issue_comment),
        )
        .route("/api/issues/{name}/{number}/update", post(api_issue_update))
        .route("/api/issues/{name}/{number}/work", post(api_issue_work))
        .route(
            "/api/issues/{name}/{number}/reaction",
            post(api_issue_reaction),
        )
        .route("/api/issues/{name}/{number}/watch", post(api_issue_watch))
        .route("/api/pulls/{name}/{number}", get(api_pull_detail))
        .route(
            "/api/pulls/{name}/{number}/comments",
            post(api_pull_comment),
        )
        .route("/api/pulls/{name}/{number}/reviews", post(api_pull_review))
        .route("/api/pulls/{name}/{number}/merge", post(api_pull_merge))
        .route("/api/pulls/{name}/{number}/state", post(api_pull_state))
        .route(
            "/api/pulls/{name}/{number}/reaction",
            post(api_pull_reaction),
        )
        .route("/api/pulls/{name}/{number}/watch", post(api_pull_watch))
        .route("/api/builds/{id}", get(api_build_detail))
        .route("/api/builds/{id}/cancel", post(api_build_cancel))
        .route("/api/search/{mode}", get(api_search))
        .route("/api/notifications", get(api_notifications))
        .route(
            "/api/notifications/read-all",
            post(api_notifications_read_all),
        )
        .route("/api/notifications/{id}/read", post(api_notification_read))
        .route("/api/profile", get(api_profile))
        .route("/api/profile/tokens", post(api_token_create))
        .route("/api/profile/tokens/{id}/delete", post(api_token_delete))
        .route("/api/profile/ssh-keys", post(api_ssh_add))
        .route("/api/profile/ssh-keys/{id}/delete", post(api_ssh_delete))
        .route("/api/profile/gpg", post(api_gpg_add))
        .route("/api/profile/gpg/{id}/delete", post(api_gpg_delete))
        .route("/api/profile/totp/setup", post(api_totp_setup))
        .route("/api/profile/totp/enable", post(api_totp_enable))
        .route("/api/profile/totp/disable", post(api_totp_disable))
        .route("/api/admin/users", get(api_admin_users))
        .route(
            "/api/admin/users/{id}/toggle-disabled",
            post(api_admin_toggle_disabled),
        )
        .route(
            "/api/admin/users/{id}/toggle-admin",
            post(api_admin_toggle_admin),
        )
        .route("/api/admin/groups", get(api_groups).post(api_group_create))
        .route("/api/admin/groups/{id}/members", post(api_group_add_member))
        .route("/api/settings", get(api_public_settings))
        .route("/api/settings/logo", get(api_settings_logo))
        .route(
            "/api/admin/settings",
            get(api_admin_settings).post(api_admin_settings_save),
        )
        .route(
            "/api/admin/settings/logo",
            post(api_logo_upload).delete(api_logo_delete),
        )
        .route("/api/admin/backup", get(api_admin_backup))
        .route("/api/audit", get(api_audit))
        .route("/api/cluster", get(api_cluster))
        .route(
            "/api/dashboards",
            get(api_dashboards).post(api_dashboard_create),
        )
        .route(
            "/api/ai/settings",
            get(api_ai_settings).post(api_ai_settings_save),
        )
        .route("/api/ai/chat", post(api_ai_chat))
        .route("/api/import", post(api_import))
        .route("/api/packages", get(api_packages_global))
        .route("/api/workspaces", get(api_workspaces_global))
        .route("/projects/{name}/~workspaces", post(workspace_create))
        .route(
            "/projects/{name}/~workspaces/{id}/{action}",
            post(workspace_action),
        )
        .route(
            "/projects/{name}/~workspaces/{id}/terminal/ws",
            get(workspace_terminal_ws),
        )
        .route("/~packages/npm/{name}", get(npm_index))
        .route("/~packages/maven/{name}/{*path}", any(maven_handler))
        .route("/~packages/pypi/{name}", get(pypi_index))
        .route("/projects/{name}/~packages/form", post(pack_form))
        .route(
            "/projects/{name}/~packages/{filename}",
            get(pack_download).put(pack_put),
        )
        .route("/v2", get(v2_root))
        .route("/v2/", get(v2_root))
        .route("/v2/{*rest}", any(v2_handler))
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

fn copy_dir_recursive(src: &std::path::Path, dst: &std::path::Path) -> Result<(), String> {
    std::fs::create_dir_all(dst).map_err(|e| e.to_string())?;
    for entry in std::fs::read_dir(src).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let from = entry.path();
        let to = dst.join(entry.file_name());
        if from.is_dir() {
            copy_dir_recursive(&from, &to)?;
        } else {
            std::fs::copy(&from, &to).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

/// Import projects from an old server's `site/projects` directory tree:
/// each numeric subdir holding a bare repo becomes a Weld project whose
/// bare repo is copied to `<data>/site/projects/<new-id>.git`.
fn import_old_projects(
    db: &Db,
    data_dir: &std::path::Path,
    root: &std::path::Path,
) -> Result<usize, String> {
    let mut imported = 0;
    let mut names: Vec<_> = std::fs::read_dir(root)
        .map_err(|e| format!("cannot read {}: {e}", root.display()))?
        .filter_map(|e| e.ok())
        .collect();
    names.sort_by_key(|e| e.path());
    for entry in names {
        let dir = entry.path();
        if !dir.is_dir() {
            continue;
        }
        // Find a bare repo: the dir itself, or a child containing HEAD+objects.
        let candidates = [dir.clone(), dir.join("git"), dir.join("repository")];
        let Some(repo) = candidates
            .iter()
            .find(|c| c.join("HEAD").exists() && c.join("objects").exists())
        else {
            continue;
        };
        let id_label = dir
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        let project_name = format!("imported-{id_label}");
        let project =
            db.create_project(&project_name, None, &format!("imported from {id_label}"))?;
        let dest = weld_git::bare_path(data_dir, project.id);
        if let Some(parent) = dest.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        copy_dir_recursive(repo, &dest)?;
        imported += 1;
        println!("imported {id_label} -> {} (repo {:?})", project.path, dest);
    }
    Ok(imported)
}

fn xml_unescape(s: &str) -> String {
    s.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

fn xml_field(block: &str, name: &str) -> Option<String> {
    let open = format!("<{name}>");
    let close = format!("</{name}>");
    let start = block.find(&open)? + open.len();
    let end = block[start..].find(&close)? + start;
    Some(xml_unescape(block[start..end].trim()))
}

fn xml_entities(xml: &str, type_name: &str) -> Vec<String> {
    let marker = format!("<io.onedev.server.model.{type_name}");
    let close = format!("</io.onedev.server.model.{type_name}>");
    let mut out = Vec::new();
    let mut rest = xml;
    while let Some(pos) = rest.find(&marker) {
        let tail = &rest[pos..];
        match tail.find(&close) {
            Some(end) => {
                out.push(tail[..end + close.len()].to_string());
                rest = &tail[end + close.len()..];
            }
            None => break,
        }
    }
    out
}

/// Import a database backup zip produced by the reference server's
/// `backup-db` command (per-table XML files), optionally copying bare
/// repositories from its `site/projects` tree. Passwords are NOT migrated
/// (users get locked random passwords and use the reset flow).
fn import_backup(
    db: &Db,
    data_dir: &std::path::Path,
    zip_path: &std::path::Path,
    site_dir: Option<&std::path::Path>,
) -> Result<String, String> {
    let data = std::fs::read(zip_path).map_err(|e| e.to_string())?;
    let mut tables: std::collections::HashMap<String, String> = std::collections::HashMap::new();
    for (name, bytes) in weld_ci::zip_entries(&data) {
        tables.insert(name, String::from_utf8_lossy(&bytes).into_owned());
    }
    let table = |n: &str| tables.get(n).cloned().unwrap_or_default();

    // Users (skip negative system ids; map them to the service-desk user).
    let mut emails: std::collections::HashMap<i64, String> = std::collections::HashMap::new();
    for block in xml_entities(&table("EmailAddresss.xml"), "EmailAddress") {
        if xml_field(&block, "primary").as_deref() == Some("true") {
            if let (Some(owner), Some(value)) = (
                xml_field(&block, "owner").and_then(|v| v.parse().ok()),
                xml_field(&block, "value"),
            ) {
                emails.insert(owner, value);
            }
        }
    }
    let fallback_author = db.system_user("service-desk")?.id;
    let mut user_map: std::collections::HashMap<i64, i64> = std::collections::HashMap::new();
    let mut users_created = 0;
    for block in xml_entities(&table("Users.xml"), "User") {
        let Some(old_id) = xml_field(&block, "id").and_then(|v| v.parse::<i64>().ok()) else {
            continue;
        };
        if old_id < 0 {
            user_map.insert(old_id, fallback_author);
            continue;
        }
        let name = xml_field(&block, "name").unwrap_or_else(|| format!("user{old_id}"));
        let email = emails
            .get(&old_id)
            .cloned()
            .unwrap_or_else(|| format!("{name}@imported.invalid"));
        let disabled = xml_field(&block, "disabled").as_deref() == Some("true");
        let mapped = match db.user_by_name(&name) {
            Ok(Some(u)) => u.id,
            _ => {
                let hash = weld_auth::hash_password(&weld_auth::new_token()).unwrap_or_default();
                match db.create_user(&name, &email, &hash) {
                    Ok(u) => {
                        users_created += 1;
                        if disabled {
                            let _ = db.set_user_disabled(u.id, true);
                        }
                        u.id
                    }
                    Err(_) => fallback_author,
                }
            }
        };
        user_map.insert(old_id, mapped);
    }

    // Projects (+ optional repo copy)
    let mut project_map: std::collections::HashMap<i64, i64> = std::collections::HashMap::new();
    let mut project_paths: std::collections::HashMap<i64, String> =
        std::collections::HashMap::new();
    for block in xml_entities(&table("Projects.xml"), "Project") {
        let Some(old_id) = xml_field(&block, "id").and_then(|v| v.parse::<i64>().ok()) else {
            continue;
        };
        let path = xml_field(&block, "path").unwrap_or_else(|| format!("imported-{old_id}"));
        let name = xml_field(&block, "name").unwrap_or_else(|| path.clone());
        let new_id = match db.project_by_path(&path) {
            Ok(Some(p)) => p.id,
            _ => match db.create_project(&path, None, &format!("Imported project {name}")) {
                Ok(p) => p.id,
                Err(_) => continue,
            },
        };
        project_map.insert(old_id, new_id);
        project_paths.insert(old_id, path.clone());
        if let Some(site) = site_dir {
            let src_dir = site.join(old_id.to_string());
            let candidates = [
                src_dir.clone(),
                src_dir.join("git"),
                src_dir.join("repository"),
            ];
            if let Some(repo) = candidates
                .iter()
                .find(|c| c.join("HEAD").exists() && c.join("objects").exists())
            {
                let dest = weld_git::bare_path(data_dir, new_id);
                if !dest.join("HEAD").exists() {
                    let _ = copy_dir_recursive(repo, &dest.clone());
                }
            }
        }
    }

    // Issue field labels: issue old-id -> "Name=Value" list
    let mut issue_labels: std::collections::HashMap<i64, Vec<String>> =
        std::collections::HashMap::new();
    for block in xml_entities(&table("IssueFields.xml"), "IssueField") {
        if let (Some(issue), Some(name), Some(value)) = (
            xml_field(&block, "issue").and_then(|v| v.parse::<i64>().ok()),
            xml_field(&block, "name"),
            xml_field(&block, "value"),
        ) {
            if !value.is_empty() {
                issue_labels
                    .entry(issue)
                    .or_default()
                    .push(format!("{name}={value}"));
            }
        }
    }

    let mut issues_created = 0;
    for block in xml_entities(&table("Issues.xml"), "Issue") {
        let (Some(old_id), Some(old_proj), Some(number)) = (
            xml_field(&block, "id").and_then(|v| v.parse::<i64>().ok()),
            xml_field(&block, "project").and_then(|v| v.parse::<i64>().ok()),
            xml_field(&block, "number").and_then(|v| v.parse::<i64>().ok()),
        ) else {
            continue;
        };
        let Some(&new_proj) = project_map.get(&old_proj) else {
            continue;
        };
        let title = xml_field(&block, "title").unwrap_or_default();
        let body = xml_field(&block, "description").unwrap_or_default();
        let state = xml_field(&block, "state").unwrap_or_else(|| "Open".to_string());
        let labels = issue_labels
            .get(&old_id)
            .cloned()
            .unwrap_or_default()
            .join(", ");
        let author = xml_field(&block, "submitter")
            .and_then(|v| v.parse::<i64>().ok())
            .and_then(|o| user_map.get(&o).copied())
            .unwrap_or(fallback_author);
        if db
            .import_issue(new_proj, number, &title, &body, &state, &labels, author)
            .is_ok()
        {
            issues_created += 1;
        }
    }

    let mut pulls_created = 0;
    for block in xml_entities(&table("PullRequests.xml"), "PullRequest") {
        let (Some(number), Some(old_target_proj)) = (
            xml_field(&block, "number").and_then(|v| v.parse::<i64>().ok()),
            xml_field(&block, "targetProject").and_then(|v| v.parse::<i64>().ok()),
        ) else {
            continue;
        };
        let Some(&new_proj) = project_map.get(&old_target_proj) else {
            continue;
        };
        let status = xml_field(&block, "status")
            .unwrap_or_else(|| "OPEN".to_string())
            .to_ascii_lowercase();
        let state = match status.as_str() {
            "merged" => "merged",
            "closed" | "discarded" => "discarded",
            _ => "open",
        };
        let author = xml_field(&block, "submitter")
            .and_then(|v| v.parse::<i64>().ok())
            .and_then(|o| user_map.get(&o).copied())
            .unwrap_or(fallback_author);
        let imported = db.import_pull(
            new_proj,
            number,
            &xml_field(&block, "title").unwrap_or_default(),
            &xml_field(&block, "description").unwrap_or_default(),
            state,
            &xml_field(&block, "sourceBranch").unwrap_or_default(),
            &xml_field(&block, "targetBranch").unwrap_or_default(),
            author,
            "CREATE_MERGE_COMMIT_IF_NECESSARY",
        );
        if imported.is_ok() {
            pulls_created += 1;
        }
    }

    Ok(format!(
        "import complete: {} users, {} projects, {} issues, {} pull requests (passwords not migrated; users should use password reset)",
        users_created,
        project_map.len(),
        issues_created,
        pulls_created
    ))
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
    // Subcommand may appear before or after flags (e.g. `--data-dir X import <path>`).
    let cmd = if args.iter().any(|a| a == "import-backup") {
        "import-backup"
    } else if args.iter().any(|a| a == "import") {
        "import"
    } else if args.iter().any(|a| a == "check") {
        "check"
    } else {
        "run"
    };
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

    if cmd == "import-backup" {
        let pos = args.iter().position(|a| a == "import-backup").unwrap_or(0);
        let Some(zip_src) = args.get(pos + 1) else {
            eprintln!("usage: weld import-backup <backup.zip> [site-projects-dir]");
            std::process::exit(2);
        };
        let site_dir = args.get(pos + 2).map(|s| std::path::Path::new(s.as_str()));
        match import_backup(&db, &cfg.data_dir, std::path::Path::new(zip_src), site_dir) {
            Ok(msg) => {
                println!("{msg}");
                return;
            }
            Err(e) => {
                eprintln!("import-backup failed: {e}");
                std::process::exit(1);
            }
        }
    }

    if cmd == "import" {
        let src_pos = args
            .iter()
            .position(|a| a == "import")
            .and_then(|i| args.get(i + 1));
        let Some(src) = src_pos else {
            eprintln!("usage: weld import <old-site-projects-dir>");
            std::process::exit(2);
        };
        match import_old_projects(&db, &cfg.data_dir, std::path::Path::new(src)) {
            Ok(n) => {
                println!("import complete: {n} project(s)");
                return;
            }
            Err(e) => {
                eprintln!("import failed: {e}");
                std::process::exit(1);
            }
        }
    }

    // Refresh git hooks (port/secret may have changed) for every project.
    if let Ok(projects) = db.list_projects() {
        for p in &projects {
            write_hook_files(&cfg.data_dir, cfg.port, p.id);
            write_protection_conf(&db, &cfg.data_dir, p.id);
        }
    }

    // Register this node in the cluster table (first registered = leader).
    {
        let node_name = std::env::var("WELD_NODE_NAME").unwrap_or_else(|_| "local-1".to_string());
        let _ = db.cluster_heartbeat(&node_name);
    }

    let state = AppState {
        db: Arc::new(Mutex::new(db)),
        data_dir: cfg.data_dir.clone(),
        requests: Arc::new(Mutex::new(0)),
        port: cfg.port,
    };
    tokio::spawn(cron_loop(state.clone()));
    if !std::env::var("WELD_IMAP_HOST")
        .unwrap_or_default()
        .is_empty()
    {
        tokio::spawn(imap_loop(state.clone()));
    }
    let ssh_port: u16 = std::env::var("WELD_SSH_PORT")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(6611);
    if ssh_port > 0 {
        let ssh_state = state.clone();
        let ssh_bind = cfg.bind.clone();
        tokio::spawn(async move {
            run_ssh_server(ssh_state, ssh_bind, ssh_port).await;
        });
    }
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
