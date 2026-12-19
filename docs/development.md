# Development

## Build & test

```bash
cargo build --workspace
cargo test --workspace                          # 21 unit tests
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --check
bash scripts/smoke.sh                           # end-to-end smoke
```

CI (`.github/workflows/ci.yml`) runs fmt, clippy, tests, a release
build, and `cargo audit` on every push/PR.

## Layout

- `crates/weld-server` — binary crate: HTTP/SSH servers, all handlers.
- `crates/weld-db/migrations/NNNN_*.sql` — versioned schema migrations,
  applied in order at startup (`CREATE TABLE IF NOT EXISTS` +
  existence-checked `ALTER`s, so re-running is safe).
- `crates/weld-ci` — buildspec, executors, cron, zip reader.
- `crates/weld-web` — the design system (`--dh-*` tokens) and shell.
- `packaging/` — Dockerfile is at the repo root; systemd unit and Helm
  skeleton under `packaging/`.

## Conventions

- Small, focused commits; keep `main` green (fmt/clippy/tests).
- New features ship with a handler smoke or unit test where practical
  (parsers, DB round-trips, git operations, executors).
- No `unsafe` without justification; no new heavy JS dependencies —
  UI interactivity is hand-rolled in `weld-web` (palette modal,
  dropdowns, toasts, segmented controls).
- Secrets: never commit credentials; test passwords in scripts are
  throwaway dummies.

## Running locally

```bash
WELD_SSH_PORT=0 cargo run -p weld -- --data-dir /tmp/weld-dev --port 6610
```

Debug logs: `RUST_LOG=debug cargo run -p weld`.
