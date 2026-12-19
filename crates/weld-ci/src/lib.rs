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
    pub triggers: Vec<String>,
}

/// Does this job trigger on a push to `branch`?
pub fn triggered_on(job: &Job, branch: &str) -> bool {
    job.triggers.iter().any(|t| {
        let t = t.trim();
        if t == "push" || t == "branch" {
            return true;
        }
        if let Some(pat) = t
            .strip_prefix("push:")
            .or_else(|| t.strip_prefix("branch:"))
        {
            return pat == "*" || pat == branch;
        }
        false
    })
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
            "agent" => Executor::Agent,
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

/// Run one job in `workdir` (already checked out). Returns (success, log).
/// `artifacts_dir` receives PublishArtifactStep outputs.
pub fn run_job_in_dir(
    job: &Job,
    workdir: &Path,
    artifacts_dir: &Path,
    executor: Executor,
    build_number: i64,
) -> (bool, String) {
    let mut log = String::new();
    let mut ok = true;
    let envs: Vec<(&str, String)> = vec![
        ("WELD_BUILD_NUMBER", build_number.to_string()),
        ("WELD_JOB_NAME", job.name.clone()),
    ];
    for step in &job.steps {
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
                        i.commands.clone(),
                    ),
                    (None, Some(c)) => ("bash".to_string(), c.clone()),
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
pub fn run_job_on_bare(
    bare: &Path,
    branch: &str,
    job: &Job,
    artifacts_dir: &Path,
    executor: Executor,
    build_number: i64,
) -> (bool, String) {
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let tmp: PathBuf = std::env::temp_dir().join(format!("weld-ci-{}-{nonce}", std::process::id()));
    let work = tmp.join("work");
    let result = {
        let out = Command::new("git")
            .args(["clone", "-q", "-b", branch])
            .arg(bare)
            .arg(&work)
            .output();
        match out {
            Ok(o) if o.status.success() => {
                run_job_in_dir(job, &work, artifacts_dir, executor, build_number)
            }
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
        let (ok, log) = run_job_in_dir(job, &work, &arts, Executor::ServerShell, 7);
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
