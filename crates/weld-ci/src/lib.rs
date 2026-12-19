//! Buildspec parsing (`.onedev-buildspec.yml`, old format) and job execution.
//!
//! Format verified against the old repo's own `.onedev-buildspec.yml`:
//! `version`, `imports`, `jobs[]: {name, steps[]}` where steps carry
//! `type` (CheckoutStep/CommandStep/PublishArtifactStep/...), `name`,
//! and for CommandStep an `interpreter: {shell, commands}`.

use serde::Deserialize;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, Clone, Deserialize, Default)]
pub struct BuildSpec {
    #[serde(default)]
    pub version: Option<u64>,
    #[serde(default)]
    pub jobs: Vec<Job>,
    #[serde(default, rename = "stepTemplates")]
    pub step_templates: Vec<StepTemplate>,
    #[serde(default)]
    pub imports: Vec<SpecImport>,
    #[serde(default)]
    pub properties: std::collections::BTreeMap<String, String>,
}

/// Summarize a report file by kind (JUnit XML, Cobertura XML, Markdown, other).
pub fn summarize_report(kind: &str, content: &str) -> String {
    let attr = |tag: &str, name: &str| -> i64 {
        let mut total = 0i64;
        let mut rest = content;
        while let Some(pos) = rest.find(tag) {
            let seg = &rest[pos..];
            let end = seg.find('>').unwrap_or(seg.len());
            let tag_text = &seg[..end];
            if let Some(v) = tag_text
                .split_whitespace()
                .find_map(|w| w.strip_prefix(&format!("{name}=")))
            {
                let v = v.trim_matches('"').trim_matches('\'');
                if let Ok(n) = v.parse::<f64>() {
                    total += n as i64;
                }
            }
            rest = &seg[end..];
            if rest.is_empty() {
                break;
            }
        }
        total
    };
    match kind {
        "junit" => format!(
            "tests={} failures={} errors={} skipped={}",
            attr("<testsuite", "tests"),
            attr("<testsuite", "failures"),
            attr("<testsuite", "errors"),
            attr("<testsuite", "skipped")
        ),
        "cobertura" | "coverage" => {
            let lines = attr("<coverage", "line-rate");
            let _ = lines;
            // line-rate is a float: extract raw
            match content.find("line-rate=") {
                Some(pos) => {
                    let seg = &content[pos..];
                    format!("line-rate={}", seg.split_whitespace().next().unwrap_or(""))
                }
                None => "coverage report".to_string(),
            }
        }
        "markdown" => content
            .lines()
            .find(|l| l.starts_with('#'))
            .unwrap_or("markdown report")
            .trim_start_matches('#')
            .trim()
            .to_string(),
        _ => format!("{} report", kind),
    }
}

/// Walk an artifacts reports dir: reports/{kind}/{files} -> (kind, filename, summary).
pub fn scan_reports(reports_dir: &Path) -> Vec<(String, String, String)> {
    let mut out = Vec::new();
    let Ok(kinds) = std::fs::read_dir(reports_dir) else {
        return out;
    };
    for kind_entry in kinds.flatten() {
        let kind_path = kind_entry.path();
        if !kind_path.is_dir() {
            continue;
        }
        let kind = kind_entry.file_name().to_string_lossy().into_owned();
        let Ok(files) = std::fs::read_dir(&kind_path) else {
            continue;
        };
        for f in files.flatten() {
            let path = f.path();
            if !path.is_file() {
                continue;
            }
            let content = std::fs::read_to_string(&path).unwrap_or_default();
            let summary = summarize_report(&kind, &content);
            out.push((
                kind.clone(),
                f.file_name().to_string_lossy().into_owned(),
                summary,
            ));
        }
    }
    out
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct StepTemplate {
    pub name: String,
    #[serde(default)]
    pub steps: Vec<Step>,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct SpecImport {
    #[serde(default, rename = "projectPath")]
    pub project_path: String,
    #[serde(default)]
    pub revision: Option<String>,
}

/// A job trigger: either a simple string ("push:main", "pull-request",
/// "pull-request:merged", "cron:<expr>") or an old-style object
/// ({type: BranchUpdateTrigger|ScheduleTrigger|PullRequestTrigger|..., branches, cronExpression}).
#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum TriggerSpec {
    Simple(String),
    Map {
        #[serde(rename = "type", default)]
        typ: String,
        #[serde(default, rename = "cronExpression")]
        cron_expression: Option<String>,
        #[serde(default)]
        branches: Option<String>,
    },
}

impl TriggerSpec {
    pub fn type_name(&self) -> String {
        match self {
            TriggerSpec::Simple(s) => s.clone(),
            TriggerSpec::Map { typ, .. } => typ.clone(),
        }
    }
    pub fn cron_expression(&self) -> Option<String> {
        match self {
            TriggerSpec::Simple(s) => s.strip_prefix("cron:").map(|v| v.to_string()),
            TriggerSpec::Map {
                cron_expression, ..
            } => cron_expression.clone(),
        }
    }
    pub fn branches_pattern(&self) -> Option<String> {
        match self {
            TriggerSpec::Simple(_) => None,
            TriggerSpec::Map { branches, .. } => branches.clone(),
        }
    }
}

/// Wildcard match where `*` matches any run (incl. `/`), `?` one char.
/// `**` is normalized to `*` (path patterns in the old spec).
pub fn glob_match(pattern: &str, value: &str) -> bool {
    fn inner(p: &[u8], v: &[u8]) -> bool {
        if p.is_empty() {
            return v.is_empty();
        }
        match p[0] {
            b'*' => {
                for skip in 0..=v.len() {
                    if inner(&p[1..], &v[skip..]) {
                        return true;
                    }
                }
                false
            }
            b'?' => !v.is_empty() && inner(&p[1..], &v[1..]),
            c => !v.is_empty() && v[0] == c && inner(&p[1..], &v[1..]),
        }
    }
    let pat = pattern.replace("**", "*");
    inner(pat.as_bytes(), value.as_bytes())
}

/// Old-style pattern set: space-separated patterns, `-` prefix excludes.
/// Empty pattern set matches only `default_branch`.
pub fn patternset_matches(patterns: Option<&str>, branch: &str, default_branch: &str) -> bool {
    let Some(pats) = patterns.filter(|s| !s.trim().is_empty()) else {
        return branch == default_branch;
    };
    let mut matched = false;
    for pat in pats.split_whitespace() {
        if let Some(excl) = pat.strip_prefix('-') {
            if glob_match(excl, branch) {
                return false;
            }
        } else if glob_match(pat, branch) {
            matched = true;
        }
    }
    matched
}

fn cron_field_matches(field: &str, value: i64, min: i64, max: i64) -> Result<bool, String> {
    for part in field.split(',') {
        let (range, step) = match part.split_once('/') {
            Some((r, s)) => (
                r,
                s.parse::<i64>()
                    .map_err(|_| format!("bad cron step: {s}"))?,
            ),
            None => (part, 1),
        };
        if step <= 0 {
            return Err("cron step must be positive".into());
        }
        let (lo, hi) = if range == "*" {
            (min, max)
        } else if let Some((a, b)) = range.split_once('-') {
            (
                a.parse::<i64>()
                    .map_err(|_| format!("bad cron range: {range}"))?,
                b.parse::<i64>()
                    .map_err(|_| format!("bad cron range: {range}"))?,
            )
        } else {
            let v: i64 = range
                .parse()
                .map_err(|_| format!("bad cron value: {range}"))?;
            (v, v)
        };
        let mut cur = lo;
        while cur <= hi {
            if cur == value {
                return Ok(true);
            }
            cur += step;
        }
    }
    Ok(false)
}

/// Cron match for 5-field expressions (or 6-field Quartz with leading seconds, ignored).
/// Days-from-civil inverse (Howard Hinnant's algorithm): unix days -> (y, m, d).
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u32;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m, d)
}

pub fn cron_matches(expr: &str, unix_seconds: i64) -> Result<bool, String> {
    let fields: Vec<&str> = expr.split_whitespace().collect();
    let f = if fields.len() == 6 {
        &fields[1..]
    } else {
        &fields[..]
    };
    if f.len() != 5 {
        return Err(format!("cron expression must have 5 fields: {expr}"));
    }
    let days = unix_seconds.div_euclid(86_400);
    let secs = unix_seconds.rem_euclid(86_400);
    let (_year, month, day) = civil_from_days(days);
    let dow = (days + 4).rem_euclid(7); // 1970-01-01 was Thursday (4, Sunday=0)
    Ok(cron_field_matches(f[0], secs / 60 % 60, 0, 59)?
        && cron_field_matches(f[1], secs / 3600, 0, 23)?
        && cron_field_matches(f[2], day as i64, 1, 31)?
        && cron_field_matches(f[3], month as i64, 1, 12)?
        && cron_field_matches(f[4], dow, 0, 6)?)
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct Job {
    pub name: String,
    #[serde(default)]
    pub steps: Vec<Step>,
    #[serde(default, alias = "dependencies")]
    pub depends_on: Vec<String>,
    #[serde(default)]
    pub image: Option<String>,
    /// Trigger specs, e.g. ["push:main"], ["push:*"], ["branch:main"].
    /// Empty = manual runs only.
    #[serde(default)]
    pub triggers: Vec<TriggerSpec>,
    /// Matrix axes: param name -> candidate values. One build runs per
    /// combination; values substitute `@param:name@` and env `WELD_PARAM_<NAME>`.
    #[serde(default)]
    pub matrix: std::collections::BTreeMap<String, Vec<String>>,
}

/// Expand the job matrix into parameter combinations (cartesian product).
/// A job without a matrix expands to a single empty combination.
pub fn expand_matrix(job: &Job) -> Vec<std::collections::BTreeMap<String, String>> {
    let mut combos = vec![std::collections::BTreeMap::new()];
    for (key, values) in &job.matrix {
        let mut next = Vec::new();
        for combo in &combos {
            for v in values {
                let mut c = combo.clone();
                c.insert(key.clone(), v.clone());
                next.push(c);
            }
        }
        combos = next;
        if combos.is_empty() {
            break;
        }
    }
    combos
}

pub fn substitute_params(
    text: &str,
    params: &std::collections::BTreeMap<String, String>,
) -> String {
    let mut out = text.to_string();
    for (k, v) in params {
        out = out.replace(&format!("@param:{k}@"), v);
        out = out.replace(&format!("@{k}@"), v);
        if let Some(secret_name) = k.strip_prefix("secret:") {
            out = out.replace(&format!("@secret:{secret_name}@"), v);
        }
        if let Some(prop_name) = k.strip_prefix("property:") {
            out = out.replace(&format!("@property:{prop_name}@"), v);
        }
    }
    out
}

/// Does this job trigger on a push to `branch`?
pub fn triggered_on(job: &Job, branch: &str) -> bool {
    job.triggers.iter().any(|t| match t {
        TriggerSpec::Simple(s) => {
            let s = s.trim();
            if s == "push" || s == "branch" {
                return true;
            }
            if let Some(pat) = s
                .strip_prefix("push:")
                .or_else(|| s.strip_prefix("branch:"))
            {
                return glob_match(pat, branch);
            }
            false
        }
        TriggerSpec::Map { typ, branches, .. } => {
            typ == "BranchUpdateTrigger" && patternset_matches(branches.as_deref(), branch, branch)
        }
    })
}

/// Does this job trigger on a pull-request lifecycle event
/// ("opened", "updated", "merged", "discarded")?
pub fn triggered_on_pull_request(job: &Job, event: &str) -> bool {
    job.triggers.iter().any(|t| match t {
        TriggerSpec::Simple(s) => {
            let s = s.trim();
            s == "pull-request"
                || s == format!("pull-request:{event}")
                || (event == "opened" && s == "pull-request:created")
        }
        TriggerSpec::Map { typ, .. } => matches!(
            (typ.as_str(), event),
            ("PullRequestTrigger", "opened")
                | ("PullRequestUpdateTrigger", "updated")
                | ("PullRequestMergeTrigger", "merged")
                | ("PullRequestDiscardTrigger", "discarded")
        ),
    })
}

/// Cron expressions declared on this job (simple and map forms).
pub fn cron_triggers(job: &Job) -> Vec<String> {
    job.triggers
        .iter()
        .filter_map(|t| t.cron_expression())
        .collect()
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct Step {
    #[serde(rename = "type", default)]
    pub step_type: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub interpreter: Option<Interpreter>,
    /// Simplified specs may use a plain `command:` string instead of interpreter.
    #[serde(default)]
    pub command: Option<String>,
    #[serde(default)]
    pub artifacts: Option<String>,
    #[serde(default)]
    pub optional: bool,
    #[serde(default)]
    pub image: Option<String>,
    #[serde(default, rename = "templateName")]
    pub template_name: Option<String>,
    #[serde(default)]
    pub key: Option<String>,
    #[serde(default, rename = "checksumFiles")]
    pub checksum_files: Option<String>,
    #[serde(default)]
    pub entries: Vec<CacheEntry>,
    #[serde(default, rename = "filePatterns")]
    pub file_patterns: Option<String>,
    #[serde(default)]
    pub start_page: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct CacheEntry {
    pub path: String,
}

/// Resolve UseTemplateStep steps against named templates (recursive, depth-capped).
pub fn expand_steps(
    steps: &[Step],
    templates: &std::collections::HashMap<String, Vec<Step>>,
) -> Vec<Step> {
    fn expand(
        steps: &[Step],
        templates: &std::collections::HashMap<String, Vec<Step>>,
        depth: usize,
    ) -> Vec<Step> {
        let mut out = Vec::new();
        for step in steps {
            if step.step_type == "UseTemplateStep" {
                if depth >= 5 {
                    continue;
                }
                if let Some(name) = &step.template_name {
                    if let Some(tsteps) = templates.get(name) {
                        out.extend(expand(tsteps, templates, depth + 1));
                        continue;
                    }
                }
                // Unknown template: keep a placeholder step that logs a skip.
                out.push(step.clone());
            } else {
                out.push(step.clone());
            }
        }
        out
    }
    expand(steps, templates, 0)
}

/// Template name -> steps map for a spec (local templates only).
pub fn template_map(spec: &BuildSpec) -> std::collections::HashMap<String, Vec<Step>> {
    spec.step_templates
        .iter()
        .map(|t| (t.name.clone(), t.steps.clone()))
        .collect()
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

/// Read all entries of a zip archive via its central directory
/// (stored + deflate entries; no extraction to disk, no symlink handling).
pub fn zip_entries(data: &[u8]) -> Vec<(String, Vec<u8>)> {
    use std::io::Read as _;
    let mut out = Vec::new();
    let Some(eocd) = (data.len().saturating_sub(65557)..data.len().saturating_sub(21))
        .rev()
        .find(|&i| data.get(i..i + 4) == Some(b"PK\x05\x06"))
    else {
        return out;
    };
    let Some(count) = u16le(data, eocd + 10) else {
        return out;
    };
    let Some(mut pos) = u32le(data, eocd + 16).map(|v| v as usize) else {
        return out;
    };
    for _ in 0..count {
        if data.get(pos..pos + 4) != Some(b"PK\x01\x02") {
            break;
        }
        let (
            Some(method),
            Some(comp_size),
            Some(name_len),
            Some(extra_len),
            Some(comment_len),
            Some(local_off),
        ) = (
            u16le(data, pos + 10),
            u32le(data, pos + 20),
            u16le(data, pos + 28),
            u16le(data, pos + 30),
            u16le(data, pos + 32),
            u32le(data, pos + 42),
        )
        else {
            break;
        };
        let name =
            String::from_utf8_lossy(&data[pos + 46..pos + 46 + name_len as usize]).into_owned();
        let lname = u16le(data, local_off as usize + 26).unwrap_or(0) as usize;
        let lextra = u16le(data, local_off as usize + 28).unwrap_or(0) as usize;
        let data_off = local_off as usize + 30 + lname + lextra;
        if let Some(raw) = data.get(data_off..data_off + comp_size as usize) {
            let content = match method {
                0 => raw.to_vec(),
                8 => {
                    let mut decoded = Vec::new();
                    if flate2::read::DeflateDecoder::new(raw)
                        .read_to_end(&mut decoded)
                        .is_ok()
                    {
                        decoded
                    } else {
                        Vec::new()
                    }
                }
                _ => Vec::new(),
            };
            out.push((name, content));
        }
        pos += 46 + name_len as usize + extra_len as usize + comment_len as usize;
    }
    out
}

fn fnv1a_hex(data: &[u8]) -> String {
    let mut hash: u64 = 0xcbf29ce484222325;
    for b in data {
        hash ^= *b as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("{hash:016x}")
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct Interpreter {
    #[serde(default)]
    pub shell: Option<String>,
    #[serde(default)]
    pub commands: String,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Executor {
    ServerShell,
    ServerDocker,
    Agent,
    Kubernetes,
}

impl Executor {
    pub fn as_str(&self) -> &'static str {
        match self {
            Executor::ServerShell => "server-shell",
            Executor::ServerDocker => "server-docker",
            Executor::Agent => "agent",
            Executor::Kubernetes => "kubernetes",
        }
    }
    pub fn parse(s: &str) -> Executor {
        match s {
            "server-docker" => Executor::ServerDocker,
            "agent" | "remote-host" => Executor::Agent,
            "server-host" => Executor::ServerShell,
            "kubernetes" => Executor::Kubernetes,
            _ => Executor::ServerShell,
        }
    }
}

pub fn parse_buildspec(text: &str) -> Result<BuildSpec, String> {
    serde_yaml::from_str(text).map_err(|e| {
        format!(
            "buildspec parse error: {e} (line {})",
            e.location().map(|l| l.line()).unwrap_or(0)
        )
    })
}

pub fn job_named<'a>(spec: &'a BuildSpec, name: &str) -> Option<&'a Job> {
    spec.jobs.iter().find(|j| j.name == name)
}

/// Serialize a minimal one-job spec (used by the GUI editor / suggestions).
pub fn render_simple_spec(job_name: &str, commands: &str) -> String {
    format!(
        "version: 1\njobs:\n- name: {job_name}\n  steps:\n  - type: CheckoutStep\n    name: checkout\n  - type: CommandStep\n    name: build\n    interpreter:\n      shell: bash\n      commands: |\n{}\n",
        commands
            .lines()
            .map(|l| format!("        {l}"))
            .collect::<Vec<_>>()
            .join("\n")
    )
}

/// Detect a default job from repo file names (language suggestions, PROMPT §6).
pub fn suggest_job(files: &[String]) -> Option<(&'static str, &'static str)> {
    let has = |n: &str| files.iter().any(|f| f == n);
    if has("Cargo.toml") {
        Some(("cargo-test", "cargo test\n"))
    } else if has("pom.xml") {
        Some(("maven-build", "mvn -DskipTests package\n"))
    } else if has("package.json") {
        Some(("node-build", "npm ci && npm test\n"))
    } else if has("go.mod") {
        Some(("go-test", "go test ./...\n"))
    } else if has("pyproject.toml") || has("requirements.txt") {
        Some(("python-test", "python -m pytest\n"))
    } else if has("Makefile") {
        Some(("make", "make test\n"))
    } else {
        None
    }
}

fn sh(
    program: &str,
    args: &[&str],
    cwd: &Path,
    envs: &[(&str, String)],
) -> Result<(bool, String), String> {
    let mut cmd = Command::new(program);
    cmd.args(args).current_dir(cwd);
    for (k, v) in envs {
        cmd.env(k, v);
    }
    let out = cmd
        .output()
        .map_err(|e| format!("failed to run {program}: {e}"))?;
    let mut text = String::from_utf8_lossy(&out.stdout).into_owned();
    text.push_str(&String::from_utf8_lossy(&out.stderr));
    Ok((out.status.success(), text))
}

fn cache_checksum(workdir: &Path, patterns: &str) -> String {
    let mut data: Vec<u8> = Vec::new();
    for pat in patterns.split_whitespace() {
        data.extend_from_slice(pat.as_bytes());
        if pat.contains('*') || pat.contains('?') {
            if let Ok(out) = Command::new("sh")
                .arg("-c")
                .arg(format!("cat -- {pat} 2>/dev/null"))
                .current_dir(workdir)
                .output()
            {
                data.extend_from_slice(&out.stdout);
            }
        } else if let Ok(bytes) = std::fs::read(workdir.join(pat)) {
            data.extend_from_slice(&bytes);
        }
    }
    fnv1a_hex(&data)
}

fn sanitize_dns(s: &str) -> String {
    let mut out: String = s
        .to_ascii_lowercase()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' {
                c
            } else {
                '-'
            }
        })
        .collect();
    while out.starts_with('-') {
        out.remove(0);
    }
    while out.ends_with('-') {
        out.pop();
    }
    if out.is_empty() {
        out.push_str("job");
    }
    out.truncate(52);
    out
}

/// Render a Kubernetes Job manifest that clones `clone_url` in-pod and runs the job commands.
pub fn kubernetes_job_yaml(
    job_name: &str,
    build_number: i64,
    image: &str,
    clone_url: &str,
    commands: &str,
) -> (String, String) {
    let name = format!("weld-{}-{}", build_number, sanitize_dns(job_name));
    let script =
        format!("set -e\nrm -rf /work\ngit clone -q {clone_url} /work\ncd /work\n{commands}");
    let yaml = format!(
        "apiVersion: batch/v1\nkind: Job\nmetadata:\n  name: {name}\nspec:\n  backoffLimit: 0\n  activeDeadlineSeconds: 3600\n  template:\n    spec:\n      restartPolicy: Never\n      containers:\n      - name: ci\n        image: {image}\n        command: [\"sh\", \"-c\"]\n        args: [{:?}]\n",
        script
    );
    (name, yaml)
}

fn run_kubernetes_job(
    job: &Job,
    steps: &[Step],
    clone_url: &str,
    build_number: i64,
    params: &std::collections::BTreeMap<String, String>,
) -> (bool, String) {
    let mut script = String::new();
    let mut image: Option<String> = job.image.clone();
    for step in steps {
        if step.step_type == "CommandStep" || step.step_type.is_empty() {
            if image.is_none() {
                image = step.image.clone();
            }
            let cmds = match (&step.interpreter, &step.command) {
                (Some(i), _) => i.commands.clone(),
                (None, Some(c)) => c.clone(),
                _ => String::new(),
            };
            script.push_str(&substitute_params(&cmds, params));
            script.push('\n');
        }
    }
    let image = image.unwrap_or_else(|| "alpine/git:latest".to_string());
    let (name, yaml) = kubernetes_job_yaml(&job.name, build_number, &image, clone_url, &script);
    let kubectl = |args: &[&str], stdin_data: Option<&str>| -> Result<(bool, String), String> {
        use std::io::Write as _;
        let mut child = Command::new("kubectl")
            .args(args)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .map_err(|e| format!("kubectl: {e}"))?;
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
    let mut log = format!("kubernetes job {name} (image {image})\n");
    match kubectl(&["apply", "-f", "-"], Some(&yaml)) {
        Ok((true, out)) => log.push_str(&out),
        Ok((_, out)) => return (false, format!("{log}kubectl apply failed: {out}")),
        Err(e) => return (false, format!("{log}{e}")),
    }
    // Poll job conditions: succeed on Complete, fail fast on Failed
    // (kubectl wait --for=condition=complete alone would stall to timeout).
    let wait = {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3600);
        loop {
            match kubectl(
                &[
                    "get",
                    &format!("job/{name}"),
                    "-o=jsonpath={.status.conditions[*].type}",
                ],
                None,
            ) {
                Ok((_, out)) if out.contains("Complete") => break Ok((true, out)),
                Ok((_, out)) if out.contains("Failed") => break Ok((false, out)),
                Ok(_) => {}
                Err(e) => break Err(e),
            }
            if std::time::Instant::now() > deadline {
                break Ok((false, "timed out waiting for job".to_string()));
            }
            std::thread::sleep(std::time::Duration::from_secs(5));
        }
    };
    let logs = kubectl(&["logs", &format!("job/{name}")], None);
    if let Ok((_, out)) = logs {
        log.push_str(&out);
    }
    let _ = kubectl(&["delete", "job", &name, "--ignore-not-found"], None);
    match wait {
        Ok((true, _)) => (true, log),
        Ok((_, out)) => (false, format!("{log}job did not complete: {out}")),
        Err(e) => (false, format!("{log}{e}")),
    }
}

/// Run one job in `workdir` (already checked out). Returns (success, log).
/// `artifacts_dir` receives PublishArtifactStep outputs.
#[allow(clippy::too_many_arguments)]
pub fn run_job_in_dir(
    job: &Job,
    workdir: &Path,
    artifacts_dir: &Path,
    executor: Executor,
    build_number: i64,
    params: &std::collections::BTreeMap<String, String>,
    templates: &std::collections::HashMap<String, Vec<Step>>,
    cache_dir: &Path,
    clone_url: &str,
) -> (bool, String) {
    let steps = expand_steps(&job.steps, templates);
    if executor == Executor::Kubernetes {
        return run_kubernetes_job(job, &steps, clone_url, build_number, params);
    }
    let mut log = String::new();
    let mut ok = true;
    let mut owned_envs: Vec<(String, String)> = vec![
        ("WELD_BUILD_NUMBER".to_string(), build_number.to_string()),
        ("WELD_JOB_NAME".to_string(), job.name.clone()),
    ];
    for (k, v) in params {
        // Secret/property keys substitute textually only; never exported as env vars.
        if k.contains(':') {
            continue;
        }
        owned_envs.push((
            format!("WELD_PARAM_{}", k.to_ascii_uppercase().replace('-', "_")),
            v.clone(),
        ));
    }
    let envs: Vec<(&str, String)> = owned_envs
        .iter()
        .map(|(k, v)| (k.as_str(), v.clone()))
        .collect();
    let mut pending_cache: Vec<(PathBuf, Vec<String>)> = Vec::new();
    for step in &steps {
        let name = step.name.clone().unwrap_or_else(|| step.step_type.clone());
        let stype = if step.step_type.is_empty() {
            "CommandStep"
        } else {
            &step.step_type
        };
        log.push_str(&format!("$ step {name} ({stype})\n"));
        match stype {
            "CheckoutStep" => log.push_str("  checkout already done by executor\n"),
            "CommandStep" => {
                let (shell, commands) = match (&step.interpreter, &step.command) {
                    (Some(i), _) => (
                        i.shell.clone().unwrap_or_else(|| "bash".into()),
                        substitute_params(&i.commands, params),
                    ),
                    (None, Some(c)) => ("bash".to_string(), substitute_params(c, params)),
                    _ => (String::new(), String::new()),
                };
                if commands.trim().is_empty() {
                    log.push_str("  (no commands)\n");
                    continue;
                }
                let result = match executor {
                    Executor::Kubernetes => {
                        // Real k8s scheduling needs a cluster; fail loudly
                        // with guidance instead of silently running locally.
                        Err("kubernetes executor: kubectl/cluster access is not configured on this server (see docs/spec/workspaces.md)".to_string())
                    }
                    Executor::ServerDocker => {
                        let image = step
                            .image
                            .clone()
                            .or_else(|| job.image.clone())
                            .unwrap_or_else(|| "bash".into());
                        let work = workdir.to_string_lossy().into_owned();
                        sh(
                            "docker",
                            &[
                                "run",
                                "--rm",
                                "-v",
                                &format!("{work}:/work"),
                                "-w",
                                "/work",
                                &image,
                                "bash",
                                "-c",
                                &commands,
                            ],
                            workdir,
                            &envs,
                        )
                    }
                    _ => {
                        let prog = if shell == "bash" && which("bash") {
                            "bash"
                        } else {
                            "sh"
                        };
                        sh(prog, &["-c", &commands], workdir, &envs)
                    }
                };
                match result {
                    Ok((success, out)) => {
                        log.push_str(&out);
                        if !success {
                            log.push_str("  step failed\n");
                            if !step.optional {
                                ok = false;
                                break;
                            }
                        }
                    }
                    Err(e) => {
                        log.push_str(&format!("  error: {e}\n"));
                        if !step.optional {
                            ok = false;
                            break;
                        }
                    }
                }
            }
            "SetupCacheStep" => {
                let key = step.key.clone().unwrap_or_else(|| job.name.clone());
                let checksum =
                    cache_checksum(workdir, step.checksum_files.as_deref().unwrap_or(""));
                let safe_key: String = key
                    .chars()
                    .map(|c| {
                        if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                            c
                        } else {
                            '_'
                        }
                    })
                    .collect();
                let cache_file = cache_dir.join(format!("{safe_key}-{checksum}.tar.gz"));
                if cache_file.exists() {
                    let (success, out) = sh(
                        "tar",
                        &[
                            "-xzf",
                            &cache_file.to_string_lossy(),
                            "-C",
                            &workdir.to_string_lossy(),
                        ],
                        workdir,
                        &envs,
                    )
                    .unwrap_or((false, String::new()));
                    log.push_str(&format!(
                        "  cache hit ({key}@{checksum}) success={success}\n{out}"
                    ));
                } else {
                    log.push_str(&format!(
                        "  cache miss ({key}@{checksum}); will upload after job\n"
                    ));
                    let paths: Vec<String> = step.entries.iter().map(|e| e.path.clone()).collect();
                    pending_cache.push((cache_file, paths));
                }
            }
            other if other.starts_with("Publish") && other.contains("Report") => {
                let kind = other
                    .strip_prefix("Publish")
                    .and_then(|s| s.strip_suffix("Step"))
                    .and_then(|s| s.strip_suffix("Report"))
                    .unwrap_or("report")
                    .to_ascii_lowercase();
                let patterns = step
                    .file_patterns
                    .clone()
                    .or_else(|| step.artifacts.clone())
                    .unwrap_or_default();
                let dest_dir = artifacts_dir.join("reports").join(&kind);
                if let Err(e) = std::fs::create_dir_all(&dest_dir) {
                    log.push_str(&format!("  reports dir error: {e}\n"));
                }
                let dest = dest_dir.to_string_lossy().into_owned();
                let (success, out) = sh(
                    "sh",
                    &[
                        "-c",
                        &format!("cp -r {patterns} \"$1\"/ 2>/dev/null || true; ls \"$1\""),
                        "sh",
                        &dest,
                    ],
                    workdir,
                    &envs,
                )
                .unwrap_or((false, String::new()));
                let _ = success;
                log.push_str(&format!("  published {kind} report: {out}"));
            }
            "PublishArtifactStep" => {
                let patterns = step.artifacts.clone().unwrap_or_default();
                if let Err(e) = std::fs::create_dir_all(artifacts_dir) {
                    log.push_str(&format!("  artifacts dir error: {e}\n"));
                }
                // Simple glob copy via shell expansion in workdir.
                let dest = artifacts_dir.to_string_lossy().into_owned();
                let (success, out) = sh(
                    "sh",
                    &[
                        "-c",
                        &format!("cp -r {patterns} \"$1\"/ 2>/dev/null || true; ls \"$1\""),
                        "sh",
                        &dest,
                    ],
                    workdir,
                    &envs,
                )
                .unwrap_or((false, String::new()));
                let _ = success;
                log.push_str(&format!("  published artifacts: {out}"));
            }
            other => {
                log.push_str(&format!(
                    "  step type {other} not executed by this executor (skipped)\n"
                ));
            }
        }
    }
    if ok {
        for (cache_file, paths) in &pending_cache {
            if paths.is_empty() {
                continue;
            }
            let _ = std::fs::create_dir_all(cache_dir);
            let joined = paths.join(" ");
            let (success, out) = sh(
                "sh",
                &[
                    "-c",
                    &format!("tar -czf {} {}", cache_file.to_string_lossy(), joined),
                ],
                workdir,
                &envs,
            )
            .unwrap_or((false, String::new()));
            log.push_str(&format!(
                "  cache upload {} success={success} {out}\n",
                cache_file.display()
            ));
        }
    }
    (ok, log)
}

fn which(prog: &str) -> bool {
    std::process::Command::new("which")
        .arg(prog)
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

/// Clone `bare` at `branch` into a temp dir, run the job there, clean up.
/// Returns (success, log). Artifacts land in `artifacts_dir`.
static TEMP_COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

#[allow(clippy::too_many_arguments)]
pub fn run_job_on_bare(
    bare: &Path,
    branch: &str,
    job: &Job,
    artifacts_dir: &Path,
    executor: Executor,
    build_number: i64,
    params: &std::collections::BTreeMap<String, String>,
    templates: &std::collections::HashMap<String, Vec<Step>>,
    cache_dir: &Path,
    clone_url: &str,
) -> (bool, String) {
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let tmp: PathBuf = std::env::temp_dir().join(format!(
        "weld-ci-{}-{}-{}",
        std::process::id(),
        nonce,
        TEMP_COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    let work = tmp.join("work");
    let result = {
        let out = Command::new("git")
            .args(["clone", "-q", "-b", branch])
            .arg(bare)
            .arg(&work)
            .output();
        match out {
            Ok(o) if o.status.success() => run_job_in_dir(
                job,
                &work,
                artifacts_dir,
                executor,
                build_number,
                params,
                templates,
                cache_dir,
                clone_url,
            ),
            Ok(o) => (
                false,
                format!("checkout failed: {}", String::from_utf8_lossy(&o.stderr)),
            ),
            Err(e) => (false, format!("git clone: {e}")),
        }
    };
    let _ = std::fs::remove_dir_all(&tmp);
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"
version: 59
jobs:
- name: Release
  steps:
  - type: CheckoutStep
    name: checkout
  - type: CommandStep
    name: build
    interpreter:
      type: PosixInterpreter
      shell: bash
      commands: "echo building-$WELD_BUILD_NUMBER\n"
  - type: PublishArtifactStep
    name: publish artifacts
    artifacts: '*.txt'
"#;

    #[test]
    fn parses_old_style_spec() {
        let spec = parse_buildspec(SAMPLE).unwrap();
        assert_eq!(spec.version, Some(59));
        let job = job_named(&spec, "Release").unwrap();
        assert_eq!(job.steps.len(), 3);
        assert_eq!(job.steps[1].step_type, "CommandStep");
        assert!(job.steps[1]
            .interpreter
            .as_ref()
            .unwrap()
            .commands
            .contains("building"));
    }

    #[test]
    fn runs_job_and_publishes_artifact() {
        let spec = parse_buildspec(SAMPLE).unwrap();
        let job = job_named(&spec, "Release").unwrap();
        let dir = std::env::temp_dir().join(format!("weld-ci-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let work = dir.join("work");
        let arts = dir.join("arts");
        std::fs::create_dir_all(&work).unwrap();
        std::fs::create_dir_all(&arts).unwrap();
        std::fs::write(work.join("out.txt"), "hello\n").unwrap();
        let (ok, log) = run_job_in_dir(
            job,
            &work,
            &arts,
            Executor::ServerShell,
            7,
            &std::collections::BTreeMap::new(),
            &std::collections::HashMap::new(),
            &dir.join("cache"),
            "",
        );
        assert!(ok, "log: {log}");
        assert!(log.contains("building-7"), "log: {log}");
        assert!(arts.join("out.txt").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn trigger_matching() {
        let spec = parse_buildspec("jobs:\n- name: ci\n  triggers: [\"push:main\"]\n  steps: []\n")
            .unwrap();
        let job = &spec.jobs[0];
        assert!(triggered_on(job, "main"));
        assert!(!triggered_on(job, "dev"));
        let spec2 = parse_buildspec("jobs:\n- name: ci\n  steps: []\n").unwrap();
        assert!(!triggered_on(&spec2.jobs[0], "main"));
    }

    #[test]
    fn matrix_templates_cron_glob() {
        let spec = parse_buildspec(
            "jobs:\n- name: ci\n  matrix:\n    os: [linux, mac]\n    ver: [\"1\", \"2\"]\n  triggers:\n  - type: ScheduleTrigger\n    cronExpression: \"0 3 * * 1-5\"\n  steps:\n  - type: UseTemplateStep\n    templateName: setup\nstepTemplates:\n- name: setup\n  steps:\n  - type: CommandStep\n    name: prep\n    command: \"echo @param:os@\"\n",
        )
        .unwrap();
        let job = &spec.jobs[0];
        assert_eq!(expand_matrix(job).len(), 4);
        let templates = template_map(&spec);
        let expanded = expand_steps(&job.steps, &templates);
        assert_eq!(expanded.len(), 1);
        assert_eq!(expanded[0].name.as_deref(), Some("prep"));
        let params: std::collections::BTreeMap<String, String> =
            [("os".to_string(), "linux".to_string())]
                .into_iter()
                .collect();
        assert_eq!(substitute_params("echo @param:os@", &params), "echo linux");
        assert!(glob_match("release/*", "release/1.0"));
        assert!(glob_match("**", "any/thing"));
        assert!(!glob_match("main", "dev"));
        assert!(patternset_matches(Some("main -dev"), "main", "main"));
        assert!(!patternset_matches(Some("main -main"), "main", "main"));
        assert!(patternset_matches(None, "main", "main"));
        // 2026-12-21 03:00 UTC (Monday) and 04:00 UTC as unix seconds.
        assert!(cron_matches("0 3 * * 1-5", 1_797_822_000).unwrap());
        assert!(!cron_matches("0 3 * * 1-5", 1_797_822_000 + 3600).unwrap());
        assert_eq!(cron_triggers(job), vec!["0 3 * * 1-5".to_string()]);
        let (name, yaml) = kubernetes_job_yaml(
            "My Job!",
            7,
            "alpine/git:latest",
            "http://h/x.git",
            "make test",
        );
        assert_eq!(name, "weld-7-my-job");
        assert!(yaml.contains("kind: Job"));
        assert!(yaml.contains("alpine/git:latest"));
        assert!(yaml.contains("git clone -q http://h/x.git"));
    }

    #[test]
    fn suggest_detects_rust_and_render_roundtrip() {
        let (name, cmds) = suggest_job(&["Cargo.toml".into(), "src/main.rs".into()]).unwrap();
        assert_eq!(name, "cargo-test");
        let parsed = parse_buildspec(&render_simple_spec(name, cmds)).unwrap();
        assert_eq!(parsed.jobs.len(), 1);
        assert!(parsed.jobs[0].steps[1]
            .interpreter
            .as_ref()
            .unwrap()
            .commands
            .contains("cargo test"));
    }
}
