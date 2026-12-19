//! tod — command-line client for Weld (issues, pulls, builds, projects).
//!
//! Usage:
//!   tod [--server URL] [--user U --password P] <command> [args]
//!   tod issues list [--project demo]
//!   tod issues create --project demo --title "Fix bug" [--body B] [--labels bug]
//!   tod pulls list
//!   tod builds list
//!   tod builds run --project demo --job build [--branch main] [--executor agent]
//!   tod projects list
//! Env: WELD_SERVER_URL, WELD_USER, WELD_PASSWORD.

fn arg(args: &[String], flag: &str) -> Option<String> {
    args.windows(2).find(|w| w[0] == flag).map(|w| w[1].clone())
}

fn get(server: &str, user: &str, pass: &str, path: &str) -> Result<serde_json::Value, String> {
    ureq::get(&format!("{server}{path}"))
        .set("Authorization", &basic(user, pass))
        .call()
        .map_err(|e| e.to_string())?
        .into_json()
        .map_err(|e| e.to_string())
}

fn post(
    server: &str,
    user: &str,
    pass: &str,
    path: &str,
    body: serde_json::Value,
) -> Result<serde_json::Value, String> {
    ureq::post(&format!("{server}{path}"))
        .set("Authorization", &basic(user, pass))
        .send_json(body)
        .map_err(|e| e.to_string())?
        .into_json()
        .map_err(|e| e.to_string())
}

fn basic(user: &str, pass: &str) -> String {
    const B64: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let raw = format!("{user}:{pass}");
    let mut out = String::new();
    let bytes = raw.as_bytes();
    for chunk in bytes.chunks(3) {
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
    format!("Basic {out}")
}

fn print_list(v: &serde_json::Value) {
    match v.as_array() {
        Some(items) => {
            for it in items {
                println!("{}", it);
            }
        }
        None => println!("{v}"),
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let server = arg(&args, "--server")
        .unwrap_or_else(|| {
            std::env::var("WELD_SERVER_URL").unwrap_or_else(|_| "http://127.0.0.1:6610".to_string())
        })
        .trim_end_matches('/')
        .to_string();
    let user = arg(&args, "--user")
        .unwrap_or_else(|| std::env::var("WELD_USER").unwrap_or_else(|_| "alice".into()));
    let pass = arg(&args, "--password")
        .unwrap_or_else(|| std::env::var("WELD_PASSWORD").unwrap_or_else(|_| String::new()));
    // positional command words (skip flag pairs)
    let mut words: Vec<String> = Vec::new();
    let mut i = 0;
    while i < args.len() {
        if args[i].starts_with("--") {
            i += 2;
        } else {
            words.push(args[i].clone());
            i += 1;
        }
    }
    let cmd: Vec<&str> = words.iter().map(|s| s.as_str()).collect();
    let result: Result<serde_json::Value, String> = match cmd.as_slice() {
        ["projects", "list"] => get(&server, &user, &pass, "/api/projects"),
        ["issues", "list"] => {
            let path = match arg(&args, "--project") {
                Some(p) => format!("/api/issues?name={p}"),
                None => "/api/issues".to_string(),
            };
            get(&server, &user, &pass, &path)
        }
        ["issues", "create"] => {
            let project = arg(&args, "--project").unwrap_or_default();
            let title = arg(&args, "--title").unwrap_or_default();
            post(
                &server,
                &user,
                &pass,
                "/api/issues",
                serde_json::json!({
                    "project": project,
                    "title": title,
                    "body": arg(&args, "--body").unwrap_or_default(),
                    "labels": arg(&args, "--labels").unwrap_or_default(),
                }),
            )
        }
        ["pulls", "list"] => get(&server, &user, &pass, "/api/pulls"),
        ["builds", "list"] => get(&server, &user, &pass, "/api/builds"),
        ["builds", "run"] => post(
            &server,
            &user,
            &pass,
            "/api/builds/run",
            serde_json::json!({
                "project": arg(&args, "--project").unwrap_or_default(),
                "job_name": arg(&args, "--job").unwrap_or_default(),
                "branch": arg(&args, "--branch"),
                "executor": arg(&args, "--executor"),
            }),
        ),
        _ => {
            eprintln!("usage: tod [--server URL] [--user U] [--password P] <projects list|issues list|issues create|pulls list|builds list|builds run> [flags]");
            std::process::exit(2);
        }
    };
    match result {
        Ok(v) => print_list(&v),
        Err(e) => {
            eprintln!("tod: {e}");
            std::process::exit(1);
        }
    }
}
