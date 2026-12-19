//! Weld agent: polls the server for queued agent builds, runs them locally
//! (server-shell semantics), streams log+status back on completion.
//!
//! Usage: weld-agent <server-url> [agent-name]
//! Env: WELD_AGENT_TOKEN to reuse a previously registered token.

use std::path::PathBuf;
use std::process::Command;

fn post_json(url: &str, body: serde_json::Value) -> Result<serde_json::Value, String> {
    let resp = ureq::post(url).send_json(body).map_err(|e| e.to_string())?;
    resp.into_json::<serde_json::Value>()
        .map_err(|e| e.to_string())
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let server = args
        .get(1)
        .cloned()
        .unwrap_or_else(|| "http://127.0.0.1:6610".to_string())
        .trim_end_matches('/')
        .to_string();
    let name = args
        .get(2)
        .cloned()
        .unwrap_or_else(|| std::env::var("HOSTNAME").unwrap_or_else(|_| "weld-agent".to_string()));

    let token = match std::env::var("WELD_AGENT_TOKEN") {
        Ok(t) if !t.is_empty() => t,
        _ => {
            let resp = post_json(
                &format!("{server}/agent/register"),
                serde_json::json!({"name": name, "attributes": "os=local"}),
            );
            match resp {
                Ok(v) => {
                    let t = v["token"].as_str().unwrap_or_default().to_string();
                    eprintln!("weld-agent: registered, token {t}");
                    t
                }
                Err(e) => {
                    eprintln!("weld-agent: registration failed: {e}");
                    std::process::exit(2);
                }
            }
        }
    };

    eprintln!("weld-agent: polling {server} (Ctrl-C to stop)");
    loop {
        let _ = ureq::post(&format!("{server}/agent/heartbeat"))
            .send_json(serde_json::json!({"token": token}));
        let claim = post_json(
            &format!("{server}/agent/claim"),
            serde_json::json!({"token": token}),
        );
        match claim {
            Ok(v) if !v["job"].is_null() => {
                run_job(&server, &token, &v["job"]);
            }
            Ok(_) => std::thread::sleep(std::time::Duration::from_secs(2)),
            Err(e) => {
                eprintln!("weld-agent: claim failed: {e}");
                std::thread::sleep(std::time::Duration::from_secs(5));
            }
        }
    }
}

fn run_job(server: &str, token: &str, job: &serde_json::Value) {
    let build_id = job["build_id"].as_i64().unwrap_or(0);
    let job_name = job["job_name"].as_str().unwrap_or_default().to_string();
    let branch = job["branch"].as_str().unwrap_or("main");
    let spec_text = job["spec"].as_str().unwrap_or_default();
    eprintln!("weld-agent: build #{build_id} job {job_name} branch {branch}");

    let (ok, log) = execute(server, token, job, spec_text);
    let status = if ok { "success" } else { "failed" };
    let _ = ureq::post(&format!("{server}/agent/builds/{build_id}/log"))
        .send_json(serde_json::json!({"token": token, "log": log, "status": status}));
    eprintln!("weld-agent: build #{build_id} -> {status}");
}

fn execute(server: &str, token: &str, job: &serde_json::Value, spec_text: &str) -> (bool, String) {
    let spec = match weld_ci::parse_buildspec(spec_text) {
        Ok(s) => s,
        Err(e) => return (false, e),
    };
    let job_name = job["job_name"].as_str().unwrap_or_default();
    let Some(job_def) = weld_ci::job_named(&spec, job_name) else {
        return (false, format!("job {job_name} not in spec"));
    };
    let build_id = job["build_id"].as_i64().unwrap_or(0);
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let tmp: PathBuf =
        std::env::temp_dir().join(format!("weld-agent-{}-{nonce}", std::process::id()));
    let work = tmp.join("work");
    let arts = tmp.join("artifacts");
    let result = (|| -> (bool, String) {
        if let Err(e) = std::fs::create_dir_all(&work) {
            return (false, format!("mkdir work: {e}"));
        }
        // Download tar.gz archive of the branch from the server.
        let url = format!(
            "{}{}?token={}",
            server,
            job["archive_url"].as_str().unwrap_or_default(),
            token
        );
        let bytes: Vec<u8> = match ureq::get(&url).call() {
            Ok(r) => {
                let mut buf = Vec::new();
                use std::io::Read;
                let mut reader = r.into_reader();
                match reader.read_to_end(&mut buf) {
                    Ok(_) => buf,
                    Err(e) => return (false, format!("download archive: {e}")),
                }
            }
            Err(e) => return (false, format!("download archive: {e}")),
        };
        let archive = tmp.join("src.tar.gz");
        if let Err(e) = std::fs::write(&archive, &bytes) {
            return (false, format!("write archive: {e}"));
        }
        let tar = Command::new("tar")
            .args(["-xzf"])
            .arg(&archive)
            .arg("-C")
            .arg(&work)
            .output();
        match tar {
            Ok(o) if o.status.success() => {}
            Ok(o) => {
                return (
                    false,
                    format!("tar: {}", String::from_utf8_lossy(&o.stderr)),
                );
            }
            Err(e) => return (false, format!("tar: {e}")),
        }
        let templates = weld_ci::template_map(&spec);
        weld_ci::run_job_in_dir(
            job_def,
            &work,
            &arts,
            weld_ci::Executor::Agent,
            build_id,
            &std::collections::BTreeMap::new(),
            &templates,
            &tmp.join("cache"),
            "",
        )
    })();
    let _ = std::fs::remove_dir_all(&tmp);
    result
}
