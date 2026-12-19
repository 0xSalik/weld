//! Code search over a repository revision (P6).
//!
//! Text search delegates to `git grep` (exact regex/fixed matching, fast on
//! packed repos). Literal-trigram extraction is provided as the coarse
//! prefilter a future inverted index will use: extract every literal
//! trigram from a regex's longest literal run, requiring candidate files to
//! contain all of them before exact matching.

use std::collections::BTreeMap;
use std::path::Path;

#[derive(Debug, Clone, PartialEq)]
pub struct Hit {
    pub path: String,
    pub line: usize,
    pub text: String,
}

fn parse_grep_line(line: &str, rev: &str) -> Option<Hit> {
    // Format: <rev>:<path>:<line>:<content>
    let rest = line.strip_prefix(rev)?.strip_prefix(':')?;
    let (path, rest) = rest.split_once(':')?;
    let (lineno, text) = rest.split_once(':')?;
    Some(Hit {
        path: path.to_string(),
        line: lineno.parse().ok()?,
        text: text.to_string(),
    })
}

/// Text search (regex by default; `fixed` = literal string).
pub fn search_text(
    repo: &Path,
    rev: &str,
    pattern: &str,
    fixed: bool,
    case_insensitive: bool,
    whole_word: bool,
) -> Result<Vec<Hit>, String> {
    if pattern.trim().len() < 2 {
        return Err("query too general (minimum 2 characters)".into());
    }
    let lines = weld_git::grep_lines(repo, rev, pattern, fixed, case_insensitive, whole_word)?;
    Ok(lines
        .iter()
        .filter_map(|l| parse_grep_line(l, rev))
        .collect())
}

/// File-name search.
pub fn search_files(repo: &Path, rev: &str, needle: &str) -> Result<Vec<String>, String> {
    let files = weld_git::list_files(repo, rev)?;
    let low = needle.to_ascii_lowercase();
    Ok(files
        .into_iter()
        .filter(|f| f.to_ascii_lowercase().contains(&low))
        .collect())
}

/// Symbol search: definition-shaped lines mentioning `name`.
pub fn search_symbols(repo: &Path, rev: &str, name: &str) -> Result<Vec<Hit>, String> {
    if name.trim().is_empty() {
        return Err("empty symbol name".into());
    }
    let pattern =
        format!(r"(fn|class|def|func|type|interface|struct|enum|impl|trait)[[:space:]]+{name}");
    let lines = weld_git::grep_lines(repo, rev, &pattern, false, false, false)?;
    let mut hits: Vec<Hit> = lines
        .iter()
        .filter_map(|l| parse_grep_line(l, rev))
        .collect();
    if hits.is_empty() {
        // Fallback: any mention (occurrences).
        let lines = weld_git::grep_lines(repo, rev, name, true, false, true)?;
        hits = lines
            .iter()
            .filter_map(|l| parse_grep_line(l, rev))
            .collect();
    }
    Ok(hits)
}

/// Extract literal trigrams from the longest literal run of a regex.
pub fn literal_trigrams(pattern: &str) -> Vec<String> {
    let mut best = String::new();
    let mut cur = String::new();
    let mut chars = pattern.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => {
                if let Some(n) = chars.next() {
                    cur.push(n);
                }
            }
            '.' | '*' | '+' | '?' | '(' | ')' | '[' | ']' | '{' | '}' | '|' | '^' | '$' => {
                if cur.len() > best.len() {
                    best = cur.clone();
                }
                cur.clear();
            }
            _ => cur.push(c),
        }
    }
    if cur.len() > best.len() {
        best = cur;
    }
    if best.len() < 3 {
        return Vec::new();
    }
    best.as_bytes()
        .windows(3)
        .map(|w| String::from_utf8_lossy(w).into_owned())
        .collect()
}

/// Lines of code per file extension at `rev` (capped traversal).
pub fn sloc_by_extension(repo: &Path, rev: &str) -> Result<BTreeMap<String, usize>, String> {
    let files = weld_git::list_files(repo, rev)?;
    let mut out: BTreeMap<String, usize> = BTreeMap::new();
    for f in files.iter().take(5000) {
        if let Ok(content) = weld_git::show_file(repo, rev, f) {
            let ext = f
                .rsplit('.')
                .next()
                .filter(|e| *e != f)
                .unwrap_or("(none)")
                .to_string();
            *out.entry(ext).or_default() += content.lines().count();
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    fn seeded_bare(dir_name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("{dir_name}-{}", std::process::id()));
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
        std::fs::write(
            work.join("main.rs"),
            "fn add(a: i32, b: i32) -> i32 { a + b }\nfn main() { add(1, 2); }\n",
        )
        .unwrap();
        std::fs::write(work.join("notes.txt"), "hello weld world\n").unwrap();
        git(&work, &["add", "."]);
        git(&work, &["commit", "-qm", "seed"]);
        weld_git::init_bare(&bare).unwrap();
        git(&work, &["push", "-q", bare.to_str().unwrap(), "main"]);
        git(&bare, &["symbolic-ref", "HEAD", "refs/heads/main"]);
        bare
    }

    #[test]
    fn text_files_symbols_search() {
        let bare = seeded_bare("weld-search-test");
        let hits = search_text(&bare, "HEAD", "add", true, false, true).unwrap();
        assert!(!hits.is_empty());
        assert!(hits.iter().any(|h| h.path == "main.rs"));
        let files = search_files(&bare, "HEAD", "notes").unwrap();
        assert_eq!(files, vec!["notes.txt".to_string()]);
        let syms = search_symbols(&bare, "HEAD", "add").unwrap();
        assert!(syms.iter().any(|h| h.text.contains("fn add")));
        assert!(search_text(&bare, "HEAD", "x", true, false, false).is_err());
        let _ = std::fs::remove_dir_all(bare.parent().unwrap());
    }

    #[test]
    fn trigrams_and_sloc() {
        assert!(literal_trigrams("hello.*world").contains(&"hel".to_string()));
        assert!(literal_trigrams("a+b").is_empty());
        let bare = seeded_bare("weld-search-sloc");
        let sloc = sloc_by_extension(&bare, "HEAD").unwrap();
        assert_eq!(sloc.get("rs"), Some(&2));
        assert_eq!(sloc.get("txt"), Some(&1));
        let _ = std::fs::remove_dir_all(bare.parent().unwrap());
    }
}
