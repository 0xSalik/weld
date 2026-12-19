//! Git operations by spawning the system `git` binary (ADR-0003).

use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, Clone, PartialEq)]
pub struct TreeEntry {
    pub mode: String,
    pub kind: String, // "tree" | "blob" | "commit"
    pub oid: String,
    pub name: String,
}

fn run(repo: &Path, args: &[&str]) -> Result<String, String> {
    let out = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(args)
        .output()
        .map_err(|e| format!("failed to run git (is git on PATH?): {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "git {} failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Fail early with a clear message if git is unavailable.
pub fn ensure_git() -> Result<(), String> {
    let out = Command::new("git")
        .arg("--version")
        .output()
        .map_err(|e| format!("git not found on PATH: {e}"))?;
    if out.status.success() {
        Ok(())
    } else {
        Err("`git --version` failed".into())
    }
}

/// Create a bare repository at `path` (no-op if it already looks like one).
pub fn init_bare(path: &Path) -> Result<(), String> {
    if path.join("HEAD").exists() {
        return Ok(());
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let out = Command::new("git")
        .args(["init", "--bare", "-q", "-b", "main"])
        .arg(path)
        .output()
        .map_err(|e| format!("failed to run git: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "git init --bare failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    // Allow smart-HTTP push (receive-pack) by default; auth enforced by server.
    let _ = Command::new("git")
        .arg("-C")
        .arg(path)
        .args(["config", "http.receivepack", "true"])
        .output();
    Ok(())
}

pub fn bare_path(data_dir: &Path, project_id: i64) -> PathBuf {
    data_dir
        .join("site")
        .join("projects")
        .join(project_id.to_string())
        .with_extension("git")
}

/// List entries of `rev` (default HEAD) at `subpath`. Empty repo -> empty vec.
pub fn ls_tree(repo: &Path, rev: &str, subpath: &str) -> Result<Vec<TreeEntry>, String> {
    let spec = if subpath.is_empty() {
        rev.to_string()
    } else {
        format!("{rev}:{subpath}")
    };
    match run(repo, &["ls-tree", "-z", &spec]) {
        Ok(raw) => Ok(raw
            .split('\0')
            .filter(|s| !s.is_empty())
            .filter_map(|line| {
                let (meta, name) = line.split_once('\t')?;
                let mut parts = meta.split_whitespace();
                Some(TreeEntry {
                    mode: parts.next()?.to_string(),
                    kind: parts.next()?.to_string(),
                    oid: parts.next()?.to_string(),
                    name: name.to_string(),
                })
            })
            .collect()),
        Err(e) => {
            // An empty bare repo has no HEAD yet; that is "no files", not an error.
            if repo.join("HEAD").exists() && !repo.join("refs").join("heads").exists() {
                let _ = e;
                // refs/heads always exists after init; distinguish via rev-parse below.
            }
            // If HEAD is unborn, ls-tree errors; report empty instead.
            match run(repo, &["rev-parse", "--verify", "HEAD"]) {
                Err(_) => Ok(Vec::new()),
                Ok(_) => Err(e),
            }
        }
    }
}

/// `git log --oneline -n` lines for a revision (empty for empty repo).
pub fn log_oneline(repo: &Path, rev: &str, n: usize) -> Result<Vec<String>, String> {
    match run(repo, &["log", "--oneline", &format!("-n{n}"), rev]) {
        Ok(raw) => Ok(raw.lines().map(|s| s.to_string()).collect()),
        Err(_) => Ok(Vec::new()),
    }
}

/// Default (HEAD) branch short name of a bare repo, fallback "main".
pub fn default_branch(repo: &Path) -> String {
    run(repo, &["symbolic-ref", "--short", "HEAD"])
        .map(|s| s.trim().to_string())
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "main".to_string())
}

/// Create/update a branch ref pointing at `rev` (default HEAD).
pub fn create_branch(repo: &Path, name: &str, rev: &str) -> Result<(), String> {
    if name.is_empty() || name.contains("..") || name.starts_with('-') {
        return Err("invalid branch name".into());
    }
    run(repo, &["update-ref", &format!("refs/heads/{name}"), rev])?;
    Ok(())
}

/// Delete a branch ref (refuses the default branch).
pub fn delete_branch(repo: &Path, name: &str) -> Result<(), String> {
    if name == default_branch(repo) {
        return Err("cannot delete the default branch".into());
    }
    run(repo, &["update-ref", "-d", &format!("refs/heads/{name}")])?;
    Ok(())
}

/// Blame output lines for a path at HEAD.
pub fn blame(repo: &Path, path: &str) -> Result<String, String> {
    run(repo, &["blame", "--date=short", "HEAD", "--", path])
}

/// `git show` (stat + diff) for a revision, truncated by the caller if needed.
pub fn show_revision(repo: &Path, rev: &str) -> Result<String, String> {
    run(repo, &["show", "--stat", "-p", rev])
}

/// Commit a single file through the web UI: clone bare repo to a temp dir,
/// write the file, commit, push back to the default branch.
static TEMP_COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

pub fn commit_file(
    bare: &Path,
    path: &str,
    content: &str,
    message: &str,
    author_name: &str,
    author_email: &str,
) -> Result<(), String> {
    commit_file_bytes(
        bare,
        path,
        content.as_bytes(),
        message,
        author_name,
        author_email,
    )
}

/// Binary-safe variant of `commit_file` (web uploads).
pub fn commit_file_bytes(
    bare: &Path,
    path: &str,
    content: &[u8],
    message: &str,
    author_name: &str,
    author_email: &str,
) -> Result<(), String> {
    if path.is_empty() || path.contains("..") || path.starts_with('/') {
        return Err("invalid file path".into());
    }
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let tmp = std::env::temp_dir().join(format!(
        "weld-commit-{}-{}-{}",
        std::process::id(),
        nonce,
        TEMP_COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    let work = tmp.join("work");
    let cleanup = |tmp: &Path| {
        let _ = std::fs::remove_dir_all(tmp);
    };
    let result = (|| -> Result<(), String> {
        let out = Command::new("git")
            .args(["clone", "-q"])
            .arg(bare)
            .arg(&work)
            .output()
            .map_err(|e| format!("git clone: {e}"))?;
        if !out.status.success() {
            return Err(format!(
                "clone failed: {}",
                String::from_utf8_lossy(&out.stderr).trim()
            ));
        }
        let branch = default_branch(bare);
        // Empty repo: clone has no branch checked out; init it.
        let target = work.join(path);
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        std::fs::write(&target, content).map_err(|e| e.to_string())?;
        let git = |args: &[&str]| -> Result<String, String> {
            let o = Command::new("git")
                .arg("-C")
                .arg(&work)
                .args(args)
                .output()
                .map_err(|e| format!("git: {e}"))?;
            if !o.status.success() {
                return Err(format!(
                    "git {}: {}",
                    args.join(" "),
                    String::from_utf8_lossy(&o.stderr).trim()
                ));
            }
            Ok(String::from_utf8_lossy(&o.stdout).into_owned())
        };
        git(&["config", "user.name", author_name])?;
        git(&["config", "user.email", author_email])?;
        git(&["add", "--", path])?;
        git(&["commit", "-qm", message])?;
        git(&["push", "-q", "origin", &format!("HEAD:refs/heads/{branch}")])?;
        Ok(())
    })();
    cleanup(&tmp);
    result
}

/// HEAD oid (empty string for empty repo).
pub fn head_oid(repo: &Path) -> String {
    run(repo, &["rev-parse", "HEAD"])
        .map(|s| s.trim().to_string())
        .unwrap_or_default()
}

/// Oneline log for `target..source`.
pub fn log_range(repo: &Path, target: &str, source: &str) -> Result<Vec<String>, String> {
    let raw = run(repo, &["log", "--oneline", &format!("{target}..{source}")])?;
    Ok(raw.lines().map(|s| s.to_string()).collect())
}

/// Merge `source` into `target` in a bare repo via a temp clone.
/// Strategies (old enum names): CREATE_MERGE_COMMIT,
/// CREATE_MERGE_COMMIT_IF_NECESSARY, SQUASH_SOURCE_BRANCH_COMMITS,
/// REBASE_SOURCE_BRANCH_COMMITS.
pub fn merge_pull(
    bare: &Path,
    source: &str,
    target: &str,
    strategy: &str,
    author_name: &str,
    author_email: &str,
) -> Result<(), String> {
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let tmp = std::env::temp_dir().join(format!(
        "weld-merge-{}-{}-{}",
        std::process::id(),
        nonce,
        TEMP_COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    let work = tmp.join("work");
    let result = (|| -> Result<(), String> {
        let out = Command::new("git")
            .args(["clone", "-q", "--no-checkout"])
            .arg(bare)
            .arg(&work)
            .output()
            .map_err(|e| e.to_string())?;
        if !out.status.success() {
            return Err(format!(
                "clone: {}",
                String::from_utf8_lossy(&out.stderr).trim()
            ));
        }
        let git = |args: &[&str]| -> Result<String, String> {
            let o = Command::new("git")
                .arg("-C")
                .arg(&work)
                .args(args)
                .output()
                .map_err(|e| e.to_string())?;
            if !o.status.success() {
                return Err(format!(
                    "git {}: {}",
                    args.join(" "),
                    String::from_utf8_lossy(&o.stderr).trim()
                ));
            }
            Ok(String::from_utf8_lossy(&o.stdout).into_owned())
        };
        git(&["config", "user.name", author_name])?;
        git(&["config", "user.email", author_email])?;
        git(&["symbolic-ref", "HEAD", "refs/heads/weld-empty"])?;
        git(&["fetch", "-q", "origin", "+refs/heads/*:refs/heads/*"])?;
        // Fast-forward possible?
        let ff = git(&["merge-base", "--is-ancestor", target, source]).is_ok();
        match strategy {
            "CREATE_MERGE_COMMIT_IF_NECESSARY" if ff => {
                git(&[
                    "push",
                    "-q",
                    "origin",
                    &format!("{source}:refs/heads/{target}"),
                ])?;
            }
            "SQUASH_SOURCE_BRANCH_COMMITS" => {
                git(&["checkout", "-q", target])?;
                git(&["merge", "--squash", source])?;
                git(&[
                    "commit",
                    "-qm",
                    &format!("Squash merge {source} into {target}"),
                ])?;
                git(&["push", "-q", "origin", target])?;
            }
            "REBASE_SOURCE_BRANCH_COMMITS" => {
                git(&["checkout", "-q", source])?;
                git(&["rebase", target])?;
                git(&["push", "-q", "origin", &format!("HEAD:refs/heads/{target}")])?;
            }
            _ => {
                // CREATE_MERGE_COMMIT (and ff case of _IF_NECESSARY when not ff)
                git(&["checkout", "-q", target])?;
                git(&[
                    "merge",
                    "-q",
                    "--no-ff",
                    "-m",
                    &format!("Merge {source} into {target}"),
                    source,
                ])?;
                git(&["push", "-q", "origin", target])?;
            }
        }
        Ok(())
    })();
    let _ = std::fs::remove_dir_all(&tmp);
    result
}

/// All file paths at `rev` (recursive).
pub fn list_files(repo: &Path, rev: &str) -> Result<Vec<String>, String> {
    let raw = run(repo, &["ls-tree", "-r", "--name-only", rev])?;
    Ok(raw
        .lines()
        .map(|s| s.to_string())
        .filter(|s| !s.is_empty())
        .collect())
}

/// `git grep` lines at `rev`. `pattern` is an extended regex unless `fixed`.
/// Returns raw lines formatted `<rev>:<path>:<line>:<content>` (git default with rev).
pub fn grep_lines(
    repo: &Path,
    rev: &str,
    pattern: &str,
    fixed: bool,
    case_insensitive: bool,
    whole_word: bool,
) -> Result<Vec<String>, String> {
    let mut cmd = Command::new("git");
    cmd.arg("-C").arg(repo).arg("grep").arg("-n");
    if case_insensitive {
        cmd.arg("-i");
    }
    if whole_word {
        cmd.arg("-w");
    }
    if fixed {
        cmd.arg("-F");
    } else {
        cmd.arg("-E");
    }
    cmd.arg("-e").arg(pattern).arg(rev);
    let out = cmd.output().map_err(|e| format!("git grep: {e}"))?;
    // git grep exits 1 when no matches: that is an empty result, not an error.
    if out.status.success() || out.status.code() == Some(1) {
        Ok(String::from_utf8_lossy(&out.stdout)
            .lines()
            .map(|s| s.to_string())
            .collect())
    } else {
        Err(format!(
            "git grep: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ))
    }
}

/// Commit count at `rev`.
pub fn rev_count(repo: &Path, rev: &str) -> Result<i64, String> {
    let raw = run(repo, &["rev-list", "--count", rev])?;
    raw.trim().parse::<i64>().map_err(|e| e.to_string())
}

/// Unified diff between two revisions (`git diff a b`).
pub fn diff_range(repo: &Path, a: &str, b: &str) -> Result<String, String> {
    for rev in [a, b] {
        if rev.is_empty()
            || rev.starts_with('-')
            || !rev.chars().all(|c| {
                c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '/' | '~' | '^')
            })
        {
            return Err(format!("invalid revision: {rev}"));
        }
    }
    run(repo, &["diff", "--stat", "-p", a, b])
}

#[derive(Debug, Clone)]
pub struct LastCommit {
    pub path: String,
    pub author: String,
    pub subject: String,
    pub date: String,
    pub oid: String,
}

/// Last commit touching each path at `rev`, newest first:
/// (path, author, subject, short date, oid). Computed with a single
/// `git log --name-only` walk; callers cache by HEAD oid.
pub fn last_commit_per_path(repo: &Path, rev: &str) -> Result<Vec<LastCommit>, String> {
    let raw = run(
        repo,
        &[
            "log",
            "--date=short",
            "--format=%x1e%an%x1f%ad%x1f%s%x1f%H",
            "--name-only",
            rev,
        ],
    )?;
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for record in raw.split('\u{1e}') {
        let record = record.trim_start_matches('\n');
        if record.is_empty() {
            continue;
        }
        let mut lines = record.lines();
        let Some(meta) = lines.next() else { continue };
        let fields: Vec<&str> = meta.split('\u{1f}').collect();
        if fields.len() < 4 {
            continue;
        }
        let (author, date, subject, oid) = (fields[0], fields[1], fields[2], fields[3]);
        for path in lines {
            let path = path.trim();
            if !path.is_empty() && seen.insert(path.to_string()) {
                out.push(LastCommit {
                    path: path.to_string(),
                    author: author.to_string(),
                    subject: subject.to_string(),
                    date: date.to_string(),
                    oid: oid.chars().take(12).collect(),
                });
            }
        }
    }
    Ok(out)
}

/// Fork a bare repository via local `git clone --bare`.
pub fn fork_bare(src: &Path, dst: &Path) -> Result<(), String> {
    if dst.join("HEAD").exists() {
        return Ok(());
    }
    if let Some(parent) = dst.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let out = Command::new("git")
        .args(["clone", "--bare", "-q"])
        .arg(src)
        .arg(dst)
        .output()
        .map_err(|e| format!("git clone --bare: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "fork clone failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(())
}

/// Author email of a commit.
pub fn commit_author_email(repo: &Path, oid: &str) -> Result<String, String> {
    Ok(run(repo, &["log", "-1", "--format=%ae", oid])?
        .trim()
        .to_string())
}

/// Verify a commit's gpgsig against an armored public key using the
/// system `gpg` binary in a throwaway keyring. Returns a status line.
pub fn verify_commit_signature(
    repo: &Path,
    oid: &str,
    armored_pubkey: &str,
) -> Result<String, String> {
    let raw = run(repo, &["cat-file", "commit", oid])?;
    // Reconstruct the signed content byte-exactly: the commit object minus
    // the gpgsig header block. Git stores the armor inside gpgsig, so strip
    // its BEGIN/END lines before re-wrapping.
    let mut content = String::new();
    let mut sig_lines: Vec<String> = Vec::new();
    let mut in_sig = false;
    let mut in_body = false;
    for chunk in raw.split_inclusive('\n') {
        let line = chunk.trim_end_matches('\n');
        if in_body {
            content.push_str(chunk);
            continue;
        }
        if line.is_empty() {
            in_body = true;
            content.push_str(chunk);
            continue;
        }
        if in_sig && line.starts_with(' ') {
            sig_lines.push(line[1..].to_string());
            continue;
        }
        in_sig = false;
        if let Some(rest) = line.strip_prefix("gpgsig ") {
            in_sig = true;
            sig_lines.push(rest.to_string());
            continue;
        }
        content.push_str(chunk);
    }
    let sig_body: Vec<&str> = sig_lines
        .iter()
        .map(|l| l.as_str())
        .filter(|l| *l != "-----BEGIN PGP SIGNATURE-----" && *l != "-----END PGP SIGNATURE-----")
        .collect();
    if sig_body.is_empty() {
        return Err("commit has no gpgsig header".into());
    }
    let signature = format!(
        "-----BEGIN PGP SIGNATURE-----\n{}\n-----END PGP SIGNATURE-----\n",
        sig_body.join("\n")
    );
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let home = std::env::temp_dir().join(format!(
        "weld-gpg-verify-{}-{}-{}",
        std::process::id(),
        nonce,
        TEMP_COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    let result = (|| -> Result<String, String> {
        std::fs::create_dir_all(&home).map_err(|e| e.to_string())?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&home, std::fs::Permissions::from_mode(0o700));
        }
        let gpg = |args: &[&str], stdin_data: Option<&str>| -> Result<(bool, String), String> {
            use std::io::Write as _;
            let mut child = Command::new("gpg")
                .env("GNUPGHOME", &home)
                .args(args)
                .stdin(std::process::Stdio::piped())
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::piped())
                .spawn()
                .map_err(|e| format!("gpg spawn (is gpg installed?): {e}"))?;
            if let Some(data) = stdin_data {
                if let Some(mut si) = child.stdin.take() {
                    let _ = si.write_all(data.as_bytes());
                }
            }
            let out = child.wait_with_output().map_err(|e| e.to_string())?;
            let mut text = String::from_utf8_lossy(&out.stdout).into_owned();
            text.push_str(&String::from_utf8_lossy(&out.stderr));
            Ok((out.status.success(), text))
        };
        let _ = gpg(&["--batch", "--import"], Some(armored_pubkey))?;
        let sig_file = home.join("sig.asc");
        let content_file = home.join("content");
        std::fs::write(&sig_file, &signature).map_err(|e| e.to_string())?;
        std::fs::write(&content_file, &content).map_err(|e| e.to_string())?;
        let (ok, out) = gpg(
            &[
                "--batch",
                "--status-fd=1",
                "--verify",
                sig_file.to_string_lossy().as_ref(),
                content_file.to_string_lossy().as_ref(),
            ],
            None,
        )?;
        let summary = out
            .lines()
            .find(|l| {
                l.contains("Good signature")
                    || l.contains("BAD signature")
                    || l.contains("ERRSIG")
                    || l.contains("VALIDSIG")
            })
            .unwrap_or("no signature verdict from gpg")
            .to_string();
        Ok(format!(
            "{}: {}",
            if ok {
                "verified"
            } else {
                "verification failed"
            },
            summary
        ))
    })();
    let _ = std::fs::remove_dir_all(&home);
    result
}

/// File contents at `rev:path`.
pub fn show_file(repo: &Path, rev: &str, path: &str) -> Result<String, String> {
    run(repo, &["show", &format!("{rev}:{path}")])
}

/// Branch short names (`refs/heads/*`).
pub fn branches(repo: &Path) -> Result<Vec<String>, String> {
    refs(repo, "refs/heads")
}

/// Tag short names (`refs/tags/*`).
pub fn tags(repo: &Path) -> Result<Vec<String>, String> {
    refs(repo, "refs/tags")
}

fn refs(repo: &Path, pattern: &str) -> Result<Vec<String>, String> {
    let raw = run(
        repo,
        &["for-each-ref", "--format=%(refname:short)", pattern],
    )?;
    Ok(raw
        .lines()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn init_bare_and_empty_tree() {
        if ensure_git().is_err() {
            return; // git is a documented requirement; skip if absent
        }
        let dir = std::env::temp_dir().join(format!("weld-git-test-{}", std::process::id()));
        let bare = dir.join("r.git");
        let _ = std::fs::remove_dir_all(&dir);
        init_bare(&bare).unwrap();
        assert!(bare.join("HEAD").exists());
        assert!(ls_tree(&bare, "HEAD", "").unwrap().is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn push_then_list_read() {
        if ensure_git().is_err() {
            return;
        }
        let dir = std::env::temp_dir().join(format!("weld-git-push-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let work = dir.join("work");
        let bare = dir.join("r.git");
        std::fs::create_dir_all(&work).unwrap();
        let git = |cwd: &Path, args: &[&str]| {
            let out = Command::new("git")
                .arg("-C")
                .arg(cwd)
                .args(args)
                .output()
                .unwrap();
            assert!(
                out.status.success(),
                "git {:?}: {}",
                args,
                String::from_utf8_lossy(&out.stderr)
            );
        };
        git(&work, &["init", "-q", "-b", "main"]);
        git(&work, &["config", "user.email", "t@example.com"]);
        git(&work, &["config", "user.name", "Tester"]);
        std::fs::write(work.join("README.md"), "# Demo\n").unwrap();
        git(&work, &["add", "."]);
        git(&work, &["commit", "-qm", "initial commit"]);
        init_bare(&bare).unwrap();
        git(&work, &["push", "-q", bare.to_str().unwrap(), "main"]);
        git(&bare, &["symbolic-ref", "HEAD", "refs/heads/main"]);

        let entries = ls_tree(&bare, "HEAD", "").unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].name, "README.md");
        assert!(show_file(&bare, "HEAD", "README.md")
            .unwrap()
            .contains("# Demo"));
        assert!(log_oneline(&bare, "HEAD", 5).unwrap()[0].contains("initial commit"));
        assert_eq!(branches(&bare).unwrap(), vec!["main".to_string()]);
        assert!(tags(&bare).unwrap().is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn web_commit_file_into_empty_bare() {
        if ensure_git().is_err() {
            return;
        }
        let dir = std::env::temp_dir().join(format!("weld-git-web-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let bare = dir.join("w.git");
        init_bare(&bare).unwrap();
        // Existing bare repos may lack receivepack config; commit_file pushes
        // over the file transport, which does not need it.
        commit_file(
            &bare,
            "docs/hello.txt",
            "hello weld\n",
            "add hello",
            "Tester",
            "t@example.com",
        )
        .unwrap();
        assert!(show_file(&bare, "HEAD", "docs/hello.txt")
            .unwrap()
            .contains("hello weld"));
        create_branch(&bare, "feature", "HEAD").unwrap();
        assert!(branches(&bare).unwrap().contains(&"feature".to_string()));
        delete_branch(&bare, "feature").unwrap();
        assert!(!branches(&bare).unwrap().contains(&"feature".to_string()));
        assert!(blame(&bare, "docs/hello.txt")
            .unwrap()
            .contains("hello weld"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn merge_strategies_work() {
        if ensure_git().is_err() {
            return;
        }
        let dir = std::env::temp_dir().join(format!("weld-git-merge-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let work = dir.join("work");
        let bare = dir.join("r.git");
        std::fs::create_dir_all(&work).unwrap();
        let git = |cwd: &Path, args: &[&str]| {
            let out = Command::new("git")
                .arg("-C")
                .arg(cwd)
                .args(args)
                .output()
                .unwrap();
            assert!(
                out.status.success(),
                "git {:?}: {}",
                args,
                String::from_utf8_lossy(&out.stderr)
            );
        };
        git(&work, &["init", "-q", "-b", "main"]);
        git(&work, &["config", "user.email", "t@example.com"]);
        git(&work, &["config", "user.name", "Tester"]);
        std::fs::write(work.join("a.txt"), "a\n").unwrap();
        git(&work, &["add", "."]);
        git(&work, &["commit", "-qm", "base"]);
        git(&work, &["checkout", "-qb", "feature"]);
        std::fs::write(work.join("b.txt"), "b\n").unwrap();
        git(&work, &["add", "."]);
        git(&work, &["commit", "-qm", "feature work"]);
        init_bare(&bare).unwrap();
        git(
            &work,
            &["push", "-q", bare.to_str().unwrap(), "main", "feature"],
        );
        git(&bare, &["symbolic-ref", "HEAD", "refs/heads/main"]);
        assert_eq!(log_range(&bare, "main", "feature").unwrap().len(), 1);
        merge_pull(
            &bare,
            "feature",
            "main",
            "SQUASH_SOURCE_BRANCH_COMMITS",
            "Tester",
            "t@example.com",
        )
        .unwrap();
        assert!(show_file(&bare, "main", "b.txt").unwrap().contains("b"));
        assert!(show_file(&bare, "main", "a.txt").unwrap().contains("a"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
