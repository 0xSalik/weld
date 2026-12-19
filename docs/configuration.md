# Configuration

Weld is configured by environment variables (plus a few CLI flags).
Dynamic settings (AI model, quotas, protection rules, webhooks) live in
the database and are edited in the UI.

## Core

| Variable | Default | Meaning |
|---|---|---|
| `WELD_DATA_DIR` | `./data` | Data directory (DB, repos, workspaces) |
| `WELD_BIND` | `127.0.0.1` | HTTP bind address (`0.0.0.0` for containers) |
| `WELD_HTTP_PORT` | `6610` | HTTP port |
| `WELD_SSH_PORT` | `6611` | Git-over-SSH port (`0` disables) |
| `WELD_NODE_NAME` | `local-1` | Cluster registry node name |
| `WELD_CLONE_HOST` | `127.0.0.1` | Hostname used in clone URLs given to build pods (e.g. `host.docker.internal` for kind) |

CLI flags: `--data-dir <path>`, `--port <n>`. Subcommands: `check`,
`import <site-projects-dir>`, `import-backup <zip> [site-projects-dir]`.

## CI triggers & hooks

| Variable | Default | Meaning |
|---|---|---|
| `WELD_HOOK_SECRET` | _(unset)_ | Enables push-trigger hooks; the generated `post-receive` hook posts to `/internal/push` with this secret |

Without it, CI runs are manual/agent-claimed only.

## Secrets encryption

| Variable | Default | Meaning |
|---|---|---|
| `WELD_SECRET_KEY` | _(dev fallback)_ | 64 hex chars; AES-256-GCM key for project secrets. **Set this in production** and keep it stable — changing it makes stored secrets undecryptable. |

## Authentication & SSO

| Variable | Default | Meaning |
|---|---|---|
| `WELD_OIDC_ISSUER` | _(unset)_ | OpenID Connect issuer URL; unset disables SSO |
| `WELD_OIDC_CLIENT_ID` | _(unset)_ | OIDC client id |
| `WELD_OIDC_CLIENT_SECRET` | _(unset)_ | OIDC client secret |
| `WELD_OIDC_REDIRECT_URI` | derived from `Host` | SSO callback override |

## Mail

| Variable | Default | Meaning |
|---|---|---|
| `WELD_SMTP_HOST` / `WELD_SMTP_PORT` | _(unset)_ / `587` | Outbound SMTP for password-reset mail (`AUTH LOGIN` when user set) |
| `WELD_SMTP_USER` / `WELD_SMTP_PASS` | _(unset)_ | SMTP credentials |
| `WELD_SMTP_FROM` | `weld@localhost` | Envelope/header From |
| `WELD_SHOW_RESET_LINKS` | `0` | Dev-only: show reset links in the UI instead of emailing |
| `WELD_IMAP_HOST` / `WELD_IMAP_PORT` | _(unset)_ / `143` | Service-desk IMAP polling (plain IMAP4) |
| `WELD_IMAP_USER` / `WELD_IMAP_PASS` | _(unset)_ | IMAP credentials |
| `WELD_IMAP_INTERVAL_SECS` | `60` | Poll interval (minimum 5) |
| `WELD_SERVICEDESK_PROJECT` | _(unset)_ | Fallback project path when mail has no plus-addressed recipient |

## Logging

`RUST_LOG` controls log filtering (e.g. `RUST_LOG=debug`,
`RUST_LOG=info,weld::ssh=debug`). Default is `info`.
