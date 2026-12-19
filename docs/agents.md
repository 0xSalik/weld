# Agents

A Weld agent is a small standalone binary that executes `agent`-executor
builds on other machines (CI workers, dev laptops, edge boxes).

## Run an agent

```bash
cargo build --release -p weld-agent
./target/release/weld-agent http://your-weld-host:6610 my-ci-1
# or reuse a token:
WELD_AGENT_TOKEN=<token> ./target/release/weld-agent http://host:6610 name
```

On first start the agent registers (`POST /agent/register`), stores its
token in memory for the session, then loops: heartbeat → claim → run →
report. `Ctrl-C` stops it.

## How a build runs on an agent

1. You (or a trigger) queue a build with executor `agent`.
2. The agent claims it (`POST /agent/claim`); the server marks it
   running and returns the buildspec + a download URL.
3. The agent downloads a `git archive` tarball of the job's branch,
   extracts it, and runs the job's steps locally (same step semantics
   as server-shell; step templates from the spec itself are expanded —
   cross-project imports and project secrets are **not** forwarded).
4. Logs + final status are POSTed back (`/agent/builds/<id>/log`) and
   shown on the build page.

## Operations

- Agents heartbeat while polling; `last_seen_at` is tracked server-side.
- Tokens authenticate heartbeat/claim/archive/log endpoints
  (`X-Agent-Token` or JSON `token` field). Treat them like passwords.
- Resource accounting is intentionally minimal (one job at a time per
  agent process); run multiple agent processes for parallelism.
