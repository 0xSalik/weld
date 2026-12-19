# Weld

A Rust rewrite of a Git hosting + CI/CD + issues platform,
targeting a single small binary: embedded SQLite by default, server-rendered
UI, Git over HTTP/SSH, CI/CD with a compatible `.onedev-buildspec.yml`.

> Name: **Weld** (ADR-0000). The old `.onedev-buildspec.yml` filename
> and old REST/`~` URL shapes are kept only as compatibility shims.

Status: phases P0–P11 implemented in one standard build (no editions).
Git smart-HTTP, PRs, issues/boards/query, CI/CD + agent binary, code
search, packages (OCI v2/generic/npm/PyPI), workspaces + web terminal,
AI chat/MCP/`tod` CLI, cluster registry, storage, dashboards, audit.
Known gaps are listed honestly in `docs/PROGRESS.md` (SSH transport,
LFS, k8s execution, native non-OCI package protocols, DB migration).
See `docs/ADMIN.md` for operations. Reference repo (read-only):
`~/reference-server`. Specs live in `docs/spec/`, decisions in `docs/adr/`.

## Build & run

```sh
cargo build --release --workspace   # weld (7 MB), weld-agent, tod
cargo test --workspace
./target/release/weld               # http://127.0.0.1:6610
bash scripts/smoke.sh               # end-to-end smoke
bash scripts/bench.sh               # startup/RSS measurement
```
