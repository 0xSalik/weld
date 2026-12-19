# CI/CD

Weld CI runs jobs from `.onedev-buildspec.yml` at the repository root —
the same filename and core schema as the reference platform, so existing
specs parse and run.

## Buildspec reference

```yaml
version: 59
imports:                              # step templates from another project
- projectPath: platform-templates
  revision: main
properties:                           # @property:name@ substitution
  buildenv: "rust:1-bookworm"
jobs:
- name: ci
  triggers: ["push:main"]             # see Triggers
  matrix:                             # one build per combination
    os: [linux, mac]
  steps:
  - type: CheckoutStep
    name: checkout
  - type: SetupCacheStep              # restore now, upload on success if miss
    name: cache
    key: cargo
    checksumFiles: Cargo.lock
    entries: [{path: ~/.cargo/registry}]
  - type: UseTemplateStep
    name: setup
    templateName: setup-rust          # local or imported template
  - type: CommandStep
    name: test
    interpreter:
      shell: bash
      commands: "cargo test -- --nocapture"
  - type: PublishArtifactStep
    name: artifacts
    artifacts: "*.tar.gz"
  - type: PublishJUnitReportStep
    name: tests-report
    filePatterns: reports/*.xml
stepTemplates:
- name: setup-rust
  steps:
  - type: CommandStep
    name: prep
    command: "rustc --version"
```

### Steps

| Type | Behaviour |
|---|---|
| `CheckoutStep` | No-op marker (executor clones first) |
| `CommandStep` | Runs `interpreter.commands` via `shell` (default bash/sh) or plain `command:`; `optional: true` steps don't fail the job |
| `SetupCacheStep` | Exact-match restore by `key` + FNV checksum of `checksumFiles`; uploads `entries` after a successful job on miss |
| `UseTemplateStep` | Expands `templateName` (local `stepTemplates` or imported specs), recursively |
| `PublishArtifactStep` | Copies `artifacts` globs into the build's artifacts dir |
| `Publish*ReportStep` | Copies `filePatterns`; JUnit/Cobertura/Markdown summaries are parsed and shown on the build page (e.g. `tests=3 failures=1`) |

Unknown step types are logged and skipped.

### Substitution

In commands: `@param:name@` and `@name@` (matrix/built-ins),
`@secret:name@` (project secrets — masked in logs, never on agents),
`@property:name@` (top-level `properties:`), `@build_number@`,
`@commit_hash@`, `@branch@`, `@job_name@`. Matrix values are also
exported as `WELD_PARAM_<NAME>` environment variables (secrets are not).

### Matrix

`matrix: {key: [values]}` fans out one build per combination; the
combination is stored on the build and substituted as above.

## Triggers

Per job `triggers` (strings or old-style objects):

| Trigger | Fires when |
|---|---|
| `"push:<branch-glob>"`, `"branch:<glob>"`, `"push"` | that branch is pushed (post-receive hook, needs `WELD_HOOK_SECRET`) |
| `{type: BranchUpdateTrigger, branches: "<patterns>"}` | pattern-set branch update (space-separated, `-` excludes, empty = default branch) |
| `"pull-request"` / `"pull-request:opened\|updated\|merged\|discarded"` | PR lifecycle events |
| `{type: PullRequestTrigger\|PullRequestUpdateTrigger\|PullRequestMergeTrigger\|PullRequestDiscardTrigger}` | same, object form |
| `"cron:<expr>"`, `{type: ScheduleTrigger, cronExpression: "0 3 * * 1-5", branches: "main"}` | cron schedule (5-field or 6-field Quartz; ticked every 20 s, deduped per minute) |

Manual runs: Builds page form or `tod builds run` / `POST /api/builds/run`
(matrix expands automatically).

## Executors

Selected per run (`server-shell` default):

- **server-shell** — steps run in a temp clone on the server host.
- **server-docker** — each CommandStep runs via
  `docker run -v <work>:/work <image> bash -c …`
  (image from step/job `image:`, default `bash`).
- **agent** — queued for a `weld-agent` to claim (see [Agents](agents.md)).
- **kubernetes** — submits a batch Job that clones in-pod over HTTP
  (`kubectl apply/wait/logs/delete`, fail-fast on Failed condition);
  set `WELD_CLONE_HOST` so pods can reach the server (verified on kind).
- `server-host` aliases server-shell; `remote-host` aliases agent.

`server-shell` on the server host is trusted execution by design — only
enable manual runs for users you trust with the host.

## Builds, logs, badges, reports

- Build page: status, parameters, live-tailing log (polls every 2 s),
  cancel button, reports list with summaries and downloads.
- Badge: `GET /projects/<p>/~builds/<job>/badge.svg`.
- Artifacts: `<data>/site/projects/<id>/builds/<build>-artifacts/`.
- GUI editor: `/projects/<p>/~ci` (also suggests a starter job from
  detected project files).
