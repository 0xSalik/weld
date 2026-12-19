# Weld

A Rust rewrite of a Git hosting + CI/CD + issues platform (CE + EE scope),
targeting a single small binary: embedded SQLite by default, server-rendered
UI, Git over HTTP/SSH, CI/CD with a compatible `.onedev-buildspec.yml`.

> Name: **Weld** (ADR-0000). The old `.onedev-buildspec.yml` filename
> and old REST/`~` URL shapes are kept only as compatibility shims.

Status: P0 done; P1 foundations landed (workspace, SQLite, auth, projects,
UI shell, bare-repo creation). See `docs/PROGRESS.md`
and the phased roadmap in `PROMPT.md` §12. Reference repo (read-only):
`~/reference-server`. Specs live in `docs/spec/`, decisions in `docs/adr/`.

## Build (once P1 lands)

```sh
cargo build --workspace
cargo test --workspace
cargo run -p weld   # serves http://127.0.0.1:6610
```
