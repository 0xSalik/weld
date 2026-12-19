# Architecture

## Overview

```mermaid
graph TD
    Browser["Browser (server-rendered UI, WebSocket)"]
    GitHTTP["Git smart-HTTPclient"]
    GitSSH["OpenSSH client"]
    Agent["weld-agent"]
    Tod["tod CLI / MCP clients"]
    subgraph Server["weld server"]
        Web["UI + REST API + MCP"]
        Git["git http-backend CGI<br/>+ russh SSH exec"]
        CI["CI scheduler<br/>triggers · cron · matrix"]
        Search["git grep / ls-tree"]
    end
    DB[("SQLite (WAL)<br/>users · projects · issues<br/>PRs · builds · packs")]
    FS[("Data dir<br/>site/projects/&lt;id&gt;.git · blobs<br/>caches · workspaces · lfs")]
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

## Crates

| Crate | Role |
|---|---|
| `weld` (server) | Axum HTTP server, russh SSH server, UI handlers, REST/MCP APIs, webhook delivery, cron + IMAP loops |
| `weld-db` | SQLite (WAL) storage, versioned migrations, repositories for users/projects/issues/PRs/builds/packs/workspaces/identity |
| `weld-auth` | argon2id hashing, token generation |
| `weld-git` | Git operations via the system `git` binary (bare repos, ls-tree/log/show/blame/diff, merge strategies, fork/clone, last-commit walk, GPG verification) |
| `weld-ci` | Buildspec parsing (old format), template/matrix expansion, executors (shell/Docker/agent/Kubernetes), cache + report handling, cron matching, zip reader |
| `weld-agent` | Standalone agent binary (`weld-agent`) |
| `weld-query` | Shared query-language parser/evaluator |
| `weld-search` | Code search (git-grep backed), SLOC, trigrams |
| `weld-web` | HTML shell, design tokens (designs.here-derived `--dh-*`), page/auth layouts |
| `weld-tod` | `tod` CLI binary |

## Request flows

- **Git HTTP**: `git_fallback` in the server spawns `git http-backend`
  as CGI per request (`GIT_PROJECT_ROOT`, `PATH_INFO`, `REMOTE_USER`);
  LFS endpoints are intercepted before CGI. Push requires session or
  Basic/token auth; the bare repo's generated `post-receive` hook then
  notifies `/internal/push` for CI triggers, and `pre-receive` enforces
  branch protection.
- **Git SSH**: `russh` server restricted to `git-upload-pack` /
  `git-receive-pack` exec; client stdin/stdout are piped to the git
  subprocess and pumped through the russh Channel write-half.
- **CI**: builds are DB rows + a log file per build under
  `site/projects/<id>/builds/`. Server executors run in a temp clone
  (`spawn_blocking`); agents claim via HTTP polling and download a
  `git archive` tarball; Kubernetes submits a Job that clones in-pod.
- **Search**: `git grep`/`ls-tree` per query (exact matching), with a
  DB cache for last-commit-per-path keyed by HEAD oid.

## Design decisions

1. **Server-rendered UI, no SPA** — string-built HTML + small JS islands
   (command-palette modal, theme segmented control, dropdowns, toasts,
   log polling, PTY terminal). Tiny initial JS; themes via CSS custom
   properties applied before first paint.
2. **SQLite (WAL) by default** — one file, no operational DB, forward-only
   versioned migrations. (Cluster replication would require a networked
   backend — deliberately out of scope.)
3. **System `git` for pack operations** — correctness for the smart
   protocol and hooks over reimplementing them; startup fails fast
   without `git`.
4. **One standard build** — no editions or licensing gates; every
   feature ships to everyone.
5. **Compatibility is a feature**: `.onedev-buildspec.yml`, `~` URLs and
   REST shapes are preserved so pipelines/clients keep working.
