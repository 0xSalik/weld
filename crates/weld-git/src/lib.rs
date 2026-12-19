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
        .args(["init", "--bare", "-q"])
        .arg(path)
        .output()
        .map_err(|e| format!("failed to run git: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "git init --bare failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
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
}
