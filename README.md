# Weld

![Rust](https://img.shields.io/badge/rust-1.85%2B-orange)
![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg)
![Tests](https://img.shields.io/badge/tests-21%20passing-brightgreen)
![Single binary](https://img.shields.io/badge/server%20binary-14MB-blue)

**Weld** is a self-hosted Git platform written in Rust: Git hosting (HTTP + SSH),
pull requests and code review, issues/Kanban/time tracking, CI/CD with agents,
package registries, code search, workspaces with a browser terminal (real PTY), wiki,
and AI/MCP tooling — in **one standard build with no editions**, embedded
SQLite by default, ~8 MB idle RSS, and a ~0.03 s cold start (measured; see [Benchmarks](#benchmarks)).

Weld is a from-scratch Rust replacement for **OneDev** — the Java-based
personal/small-team Git server. It is buildspec-compatible with
`.onedev-buildspec.yml` files and keeps OneDev's `~` URL convention and
REST shapes, so existing pipelines and clients keep working.

---

## Table of contents

- [Screenshots](#screenshots)
- [Features](#features)
- [Quickstart](#quickstart)
- [Architecture](#architecture)
- [CI/CD: `.onedev-buildspec.yml`](#cicd-onedev-buildspecyml)
- [Package registries](#package-registries)
- [API, MCP and the `tod` CLI](#api-mcp-and-the-tod-cli)
- [Configuration](#configuration)
- [Security](#security)
- [Benchmarks](#benchmarks)
- [Importing / migrating](#importing--migrating)
- [Development](#development)
- [Design decisions](#design-decisions)
- [Known limitations](#known-limitations)
- [License](#license)

## Screenshots

Captured from a seeded demo instance (dark theme):

![Weld dashboard](screenshots/dashboard.png)

| | |
|---|---|
| ![Project file browser](screenshots/project.png) | ![Pull request detail](screenshots/pull-request.png) |
| ![Issues list](screenshots/issues.png) | ![Build log with reports tabs](screenshots/build.png) |

## Features

| Area | Highlights |
|---|---|
| **Git hosting** | Smart HTTP (clone public, push authenticated) and SSH (`russh`, key auth from your profile, exec-only `git-upload-pack`/`git-receive-pack`), Git LFS basic API, branch/tag protection (pre-receive force-push rejection + required-approval merge gate), GPG signature verification on commit pages, web file editing/uploads, forks, wiki (Markdown in-repo), compare view, blame |
| **Pull requests** | Create/comment/review/discard/reopen, all four merge strategies executed for real (merge-commit, ff-if-necessary, squash, rebase), commits-ahead preview, status badges, PR lifecycle build triggers |
| **Code review** | Code comments on any file/line with snapshots that remap through later commits, resolve flow, reactions, watches |
| **Issues** | Custom states, labels, assignees, iterations (sprints), Kanban boards by state, comments, time-work logging, shared issue/PR numbering, service-desk ingestion endpoint |
| **Query language** | One parser/evaluator for issues, PRs and projects: `"State" is "Open"`, `contains`, `is not`, `and/or/not`, parentheses, `order by`, `mine`, `children/forks of`, position-aware errors, saved queries |
| **CI/CD** | `.onedev-buildspec.yml` (jobs, steps, templates + cross-project imports, matrix fan-out, cache steps, secrets/properties substitution), push/PR/cron triggers, server-shell / server-docker / agent / Kubernetes executors, badges, JUnit/Cobertura/Markdown reports, log streaming |
| **Agents** | Separate `weld-agent` binary: register → claim build → download archive → run locally → report log/status |
| **Search** | Text (regex via `git grep`), files, symbols; trigram extraction helper; project stats with language bar; command palette (⌘K) |
| **Packages** | Generic content-addressed blob store (sha256 dedup), Docker/OCI v2 (blob/manifest/tags with digest checks), Maven (metadata + sha1/md5 sidecars), NuGet v3 (push parses `.nuspec`), Helm repo, Cargo sparse index + real `cargo publish`, npm/PyPI indexes, RubyGems (specs index + gem download, multipart push) |
| **Workspaces** | Per-branch clone workspaces with setup commands, start/stop/delete lifecycle, browser terminal (real PTY) over WebSocket |
| **AI** | OpenAI-compatible chat (`/~ai`) with a 3-round tool-calling loop over platform tools, MCP server (`POST /mcp`), `tod` CLI, agent-operation docs in `docs/agents.md` |
| **Platform** | Users/groups/admin, access tokens, TOTP 2FA, password reset (+SMTP), OIDC SSO (RS256-verified), SSH keys, GPG keys, notifications inbox, webhooks (HMAC-signed), audit log, cluster node registry + heartbeat, storage usage/quotas/cleanup, dashboards + gadgets |

## Quickstart

Prerequisites: Rust 1.85+ and Bun (both only to build; Bun builds the
embedded web UI first), plus `git` on `PATH` at runtime (the server
shells out to `git` for pack operations and checks at startup).

```bash
git clone <this-repo> weld && cd weld
bun install --cwd ui && bun run --cwd ui build   # SvelteKit UI -> ui/build (embedded)
cargo build --release --workspace        # weld (server), weld-agent, tod
./target/release/weld check              # verifies git + database
./target/release/weld                    # http://127.0.0.1:6610  (SSH on 6611)
```

Open <http://127.0.0.1:6610>, sign up (the first account is the admin),
create a project, then clone/push:

```bash
git clone http://alice:YOUR_PASSWORD@localhost:6610/projects/demo.git
# or over SSH (register your key at /profile first):
git clone ssh://git@localhost:6611/demo.git
```

Prebuilt binaries (Linux x86_64/ARM64, macOS ARM64, Windows x86_64) are on
the [Releases page](https://github.com/0xSalik/weld/releases) — download,
extract, and run `./weld` (`weld.exe` on Windows). Each archive also
contains `weld-agent` and the `tod` CLI. Runtime requirement: `git` on
`PATH`.

Docker:

```bash
docker build -t weld .
docker run -p 6610:6610 -p 6611:6611 -v weld-data:/var/lib/weld weld
```

End-to-end smoke test (signup → project → issue → query → CI build →
search → package → MCP):

```bash
bash scripts/smoke.sh
```

## Architecture

```mermaid
graph TD
    Browser["Browser (SvelteKit SPA, embedded in binary)"]
    GitHTTP["Git smart-HTTPclient"]
    GitSSH["OpenSSH client"]
    Agent["weld-agent"]
    Tod["tod CLI / MCP clients"]
    Server["weld server (Axum)"]
    subgraph Server["weld server"]
        Web["UI + REST API + MCP"]
        Git["git http-backend CGI<br/>+ russh SSH exec"]
        CI["CI scheduler<br/>triggers · cron · matrix"]
        Search["git grep / ls-tree"]
    end
    DB[("SQLite (WAL)<br/>users · projects · issues<br/>PRs · builds · packs")]
    FS[("Data dir<br/>site/projects/&lt;id&gt;.git<br/>blobs · caches · workspaces")]
    Browser --> Web
    GitHTTP --> Git
    GitSSH --> Git
    Agent -->|"claim via HTTP polling"| CI
    Tod --> Web
    Web --> DB
    Git --> FS
    CI --> FS
    Search --> FS
```

| Crate | Responsibility |
|---|---|
| `weld` (server) | HTTP/SSH wiring, UI, REST/MCP APIs, triggers, webhooks, notifications |
| `weld-db` | SQLite (WAL, bundled) storage + versioned SQL migrations |
| `weld-auth` | argon2id password hashing, token generation |
| `weld-git` | Repository operations via the system `git` binary (ADR: correctness for pack protocol/hooks) |
| `weld-ci` | Buildspec parsing, template/matrix expansion, executors (shell/Docker/agent/Kubernetes), reports, cron matching |
| `weld-agent` | Standalone build agent binary (register/claim/run/report) |
| `weld-query` | Shared query-language parser + evaluator |
| `weld-search` | Code search over revisions (text/files/symbols, SLOC, trigrams) |
| `ui/` (SvelteKit) | Single-page app (Svelte 5 + Tailwind v4 + bits-ui + lucide): collapsible sidebar, topbar with ⌘K command palette, toasts, light/dark/auto theming. Built with Bun and embedded into the server binary via `rust-embed` (`ui/build`); legacy `~` URLs redirect to clean routes client-side |
| `weld-web` | Legacy server-rendered shell/styles retained for non-SPA paths (retired page handlers) |
| `weld-tod` | `tod` CLI binary (issues/pulls/builds/projects) |

Key flows:

- **Git over HTTP** is delegated to `git http-backend` as CGI per request
  (clone/fetch public, push requires session cookie or HTTP Basic/access-token).
- **Git over SSH** is a `russh` server restricted to
  `git-upload-pack`/`git-receive-pack` exec with the registered key's owner;
  stdout is pumped through the russh Channel write-half.
- **Push triggers**: a generated `post-receive` hook calls
  `POST /internal/push` (shared secret in `weld-hook.conf`), which enqueues
  matching jobs; a `pre-receive` hook enforces branch protection.
- **Agents** poll `POST /agent/claim`, download a `git archive` tarball of
  the branch, run steps locally, and POST back log + status.
- **Kubernetes executor** submits a Job that clones in-pod
  (`kubectl apply/wait/logs/delete`); it needs a reachable cluster.

## CI/CD: `.onedev-buildspec.yml`

Existing buildspec files parse and run unchanged. Supported subset:

```yaml
version: 59
imports:                              # step templates from another project
- projectPath: platform-templates
  revision: main
properties:
  buildenv: "rust:1-bookworm"
jobs:
- name: ci
  triggers: ["push:main"]             # or {type: ScheduleTrigger, cronExpression: "0 3 * * 1-5"}
  matrix:
    os: [linux, mac]                  # one build per combination
  steps:
  - type: CheckoutStep
    name: checkout
  - type: SetupCacheStep              # restore/upload cache by checksum
    name: cache
    key: cargo
    checksumFiles: Cargo.lock
    entries: [{path: ~/.cargo/registry}]
  - type: UseTemplateStep             # from this spec or an imported one
    name: setup
    templateName: setup-rust
  - type: CommandStep
    name: test
    interpreter:
      shell: bash
      commands: "cargo test # @param:os@ @secret:crates-io-token@ @build_number@"
  - type: PublishJUnitReportStep
    name: tests
    filePatterns: reports/*.xml
stepTemplates:
- name: setup-rust
  steps:
  - type: CommandStep
    name: prep
    command: "rustc --version"
```

A GUI editor at `/projects/<name>/ci` writes the same file (and suggests a
default job from detected project files: Cargo/Maven/Node/Go/Python/Make).

## Package registries

| Format | Push | Pull | Notes |
|---|---|---|---|
| Generic | `PUT /projects/<p>/~packages/<file>?format=&name=&version=` | `GET …/~packages/<file>` | sha256 content-addressed, dedup |
| Docker/OCI v2 | monolithic blob upload + manifests under `/v2/<project>/<image>/…` | blobs/manifests/tags | digest-verified |
| Maven | `PUT /~packages/maven/<p>/<group/path>` | same path | generated `maven-metadata.xml`, `.sha1`/`.md5` sidecars |
| NuGet v3 | `PUT /nuget/<p>/push` (parses `.nuspec` id/version from the .nupkg zip) | flat-container index + download | service index at `/nuget/<p>/v3/index.json` |
| Helm | `PUT /helm/<p>/api/charts?name=&version=` or OCI push | `GET /helm/<p>/index.yaml` | chartmuseum-style |
| Cargo | **real `cargo publish`** against `/cargo/<p>/` sparse index | sparse index + `/api/v1/crates/<n>/<v>/download` | publish token = `username:password` |
| npm / PyPI | generic PUT with `format=npm|pypi` | index endpoints under `/~packages/` | |
| RubyGems | `POST /gems/<p>/api/v1/gems` (multipart `.gem` upload) | specs indexes (`specs.4.8.gz` etc.) + `GET /gems/<p>/gems/<file>` | verified with the real `gem` client (list/install); some old rubygems clients have a multipart boundary bug |

## API, MCP and the `tod` CLI

```bash
# REST (Basic auth, Bearer access token, or browser session)
curl -u alice:secret http://localhost:6610/api/issues
curl -H "Authorization: Bearer weld_<token>" http://localhost:6610/api/projects

# tod
export WELD_SERVER_URL=http://localhost:6610 WELD_USER=alice WELD_PASSWORD=secret
tod issues create --project demo --title "Fix the thing" --labels bug
tod builds run --project demo --job ci --branch main

# MCP (JSON-RPC tools: list_issues, create_issue, list_pull_requests,
# list_projects, list_builds)
curl -u alice:secret -H 'Content-Type: application/json' \
  -d '{"jsonrpc":"2.0","id":1,"method":"tools/list"}' \
  http://localhost:6610/mcp
```

Webhooks are HMAC-SHA256 signed (`X-Weld-Signature: sha256=…`) and fire on
`push`, `issue.created`, `pull.opened`, `pull.merged`.

## Configuration

All configuration is environment-driven; dynamic settings live in the DB.

| Variable | Default | Meaning |
|---|---|---|
| `WELD_DATA_DIR` | `./data` | SQLite DB + `site/projects` + workspaces |
| `WELD_BIND` | `127.0.0.1` | HTTP bind address |
| `WELD_HTTP_PORT` | `6610` | HTTP port |
| `WELD_SSH_PORT` | `6611` | Git-over-SSH port (`0` disables) |
| `WELD_NODE_NAME` | `local-1` | Cluster node name |
| `WELD_HOOK_SECRET` | _(unset)_ | Enables push-trigger hooks + `/internal/push` |
| `WELD_SECRET_KEY` | _(dev fallback)_ | 64 hex chars; AES-GCM key for project secrets |
| `WELD_OIDC_ISSUER` / `WELD_OIDC_CLIENT_ID` / `WELD_OIDC_CLIENT_SECRET` | _(unset)_ | SSO (unset disables the SSO button) |
| `WELD_OIDC_REDIRECT_URI` | derived from `Host` | SSO callback override |
| `WELD_SMTP_HOST` / `PORT` / `USER` / `PASS` / `FROM` | _(unset)_ | Password-reset email |
| `WELD_IMAP_HOST` / `PORT` / `USER` / `PASS` / `INTERVAL_SECS` | _(unset)_ / `143` / `60` | Service-desk inbound-mail polling (plain IMAP4) |
| `WELD_SHOW_RESET_LINKS` | `0` | Dev-only: show reset links in the UI |
| `WELD_CLONE_HOST` | `127.0.0.1` | Hostname pods use to clone repos (e.g. `host.docker.internal` for kind) |

Instance settings managed by admins in the UI at `/admin/settings`
(OneDev-style Administration → Settings): branding (site name and a custom
logo upload — SVG/PNG/JPEG/GIF/WebP up to 2 MB, resettable to the built-in
default), registration (allow/forbid self sign-up, allowed email-domain
pattern, default group for new users), password policy (minimum length and
upper/lower/digit/special requirements, enforced on sign-up and password
reset), session timeout in minutes (`0` = never expires), and SMTP
settings for password-reset mail (when a host is set there it overrides the
`WELD_SMTP_*` env vars; the password is stored encrypted and never returned
by the API). The same page shows server information (version, users,
projects, storage, git version, SSH host-key fingerprint) and offers a
database backup download (`GET /api/admin/backup`, SQLite snapshot).

CLI: `weld [--data-dir DIR] [--port N]`, subcommands `check` and
`import <old-site-projects-dir>` (imports bare repositories from a previous
installation's data tree; database contents are not migrated).

## Security

- Passwords: argon2id. Sessions: HttpOnly `SameSite=Lax` cookies.
- Access tokens and pending/2FA/reset tokens are stored **sha256-hashed only**.
- Project secrets: AES-256-GCM at rest (`WELD_SECRET_KEY`), substituted into
  build commands at run time and **masked in build logs**; never sent to agents.
- TOTP 2FA (RFC 6238, SHA1/6-digit), disabled-account enforcement, login
  throttling is by constant-time-ish rejection paths (no lockout counter yet).
- Git push over HTTP requires auth; SSH is key-only by default for push
  (password auth also accepted for the git commands — restrict via reverse
  proxy if you need key-only).
- Dependency hygiene: `cargo clippy -D warnings` enforced in CI;
  `cargo audit` runs in the GitHub workflow.

## Benchmarks

Measured on the same machine (Apple Silicon, December 2026), release builds,
shortly after an idle boot with one small project. The Java numbers are from
the original baseline run against the reference Java server (v17.2.12, built
from source, embedded HSQLDB demo DB, default JVM settings). The Weld numbers
were re-measured on 19 Dec 2026 against the current release binary (with the
SvelteKit UI embedded) using the identical git workload; the git code paths
are unchanged since the baseline, and the re-run confirms it (clone/push
within run variance).

| Metric | Weld (Rust) | OneDev 17.2.12 (Java) |
|---|---|---|
| Cold start to first HTTP 200 | **~0.03 s** (0.1–0.5 s across earlier runs/machines) | 16.6 s |
| Idle RSS | **~8 MB** (8.2 MB measured shortly after boot + signup + one project) | **708 MB** |
| Release binary | **14.3 MB** (14,279,248 bytes; server incl. embedded UI) | — (multi-jar distribution) |
| `GET /api/projects` (authenticated, median of 20) | **0.46 ms**¹ | 76 ms¹ (Java HTML page) |
| `GET /` (SPA shell, median of 20) | **0.45 ms**¹ | 2 ms unauthenticated / 83 ms authenticated¹ |
| Clone 300-file repo (~8 MB worktree, median of 3) | **0.15 s** | 0.33 s |
| Seed push (~8 MB) | 0.75 s | **0.40 s** |
| Incremental push (1 file) | **0.14 s** | 0.29 s |

¹ Page-weight caveat: Weld's `GET /` serves a static embedded SPA shell and
the data comes from the JSON API, while the Java column is full server-
rendered pages — so the page-latency rows mostly compare rendering models,
not the frameworks. Memory, startup, and git numbers are like-for-like
workloads. Honestly: the seed-push number favours Java; clones and
incremental pushes favour Weld; all workloads are local-loopback and small.

The Java product advertises running medium projects on a **1-core / 2 GB**
box and publishes comparisons against GitLab (faster git push, ~50% less
memory) — Weld's targets are an order of magnitude below that sizing:
single-digit-MB idle RSS and useful operation on 1 vCPU / 512 MB for
personal use.

Reproduce: `bun install --cwd ui && bun run --cwd ui build && cargo build
--release --workspace`, then `bash scripts/smoke.sh` (functional smoke);
startup and RSS can be re-measured by polling `/healthz` and sampling `ps`
around `./target/release/weld`.

## Importing / migrating

- From a previous Weld data dir: stop the server, copy the whole data
  directory (DB + `site/projects`), start Weld against it. Back up SQLite
  with `sqlite3 weld.db ".backup backup.db"` while running.
- From the reference Java server: `weld import <old-site-projects-dir>`
  copies each bare repository into a new `imported-<id>` project.
  Users/issues/PRs/builds in the old database are **not** migrated.
- `.onedev-buildspec.yml` files, REST paths and `~` URLs are preserved
  where practical.

## Development

```bash
bun install --cwd ui && bun run --cwd ui build   # UI first: the server embeds ui/build
cargo build --workspace
cargo test --workspace                 # 21 unit tests (parsers, db, git, ci, query, search)
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --check
```

Layout is one crate per concern (see the table under Architecture).
Migrations in `crates/weld-db/migrations/` are versioned SQL applied at
startup in order; column additions are guarded by an existence check so
re-running them is safe on existing databases.

## Design decisions

- **SvelteKit SPA embedded in the binary.** The web UI (`ui/`, Svelte 5 +
  Tailwind v4 + bits-ui, shadcn-style zinc theme, light/dark/auto) is built
  with Bun (`bun run build`) and embedded via `rust-embed`; the server
  serves `index.html` for client-side navigations and static assets for
  `/_app/*`. All data comes from the JSON API under `/api/*`. Legacy `~`
  URLs redirect to the clean SPA routes. Build the UI before compiling
  Rust (CI and the Dockerfile do this); `ui/build` is git-ignored.
- **SQLite (WAL) by default.** One file, no operational database; the same
  schema serves personal and small-team deployments. Postgres/MySQL are
  not currently supported backends.
- **System `git` for pack operations.** Correctness for upload/receive-pack
  and hooks beats reimplementing the pack protocol; read paths also use
  the `git` CLI. The server refuses to start without `git` on `PATH`.
- **One build, no editions.** All features above ship in the standard
  binary. (An edition/licensing layer was briefly prototyped and removed.)
- **Compatibility shims are deliberate**: the `.onedev-buildspec.yml`
  filename, old REST paths and `~` URLs exist so existing pipelines and
  clients keep working; Weld's own branding is used everywhere else.

## Known limitations

- RubyGems and chunked OCI uploads are implemented; RubyGems *push* is
  verified via standard multipart requests (old rubygems 3.0.3 clients
  have a client-side multipart boundary bug); install/list verified with
  the real `gem` client.
- Kubernetes executor verified against a kind cluster (Job clones in-pod
  over HTTP via `WELD_CLONE_HOST`); sandbox VMs are not implemented
  (agent and server-host semantics cover the common cases).
- Cluster support is a node registry + heartbeats (leader = first
  registered); git traffic proxying/replication between nodes is not built.
- Workspaces run on the server host (server-shell provisioner) with a
  real PTY browser terminal (resize supported).
- Service-desk ingestion works via IMAP polling (plain IMAP4, plus-addressing
  routing) and the HTTP endpoint; outbound mail (reset) works over plain
  SMTP when configured. IMAP client verified against a stub server;
  Dovecot on macOS needs system users/groups this environment lacks.
- Code search runs `git grep` per query (no persistent index) and symbol
  search is regex-based (no tree-sitter grammars).
- CI: no matrix *services* sidecars; `property:` interpolation in run
  commands is simple `@name@` substitution; secrets are not forwarded
  to agents.
- Database contents of a previous installation are not migrated by the
  importer (repositories only).

## License

MIT — see [LICENSE](LICENSE).
