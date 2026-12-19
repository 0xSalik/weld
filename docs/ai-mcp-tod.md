# AI, MCP & the tod CLI

## Model settings & chat

Configure any OpenAI-compatible endpoint at `/~ai` (base URL, API key,
model — stored in the DB). Chat runs a tool-calling loop (max 3 rounds):
the model can call platform tools, Weld executes them with your
identity, and feeds results back. Without configuration the page tells
you it is not set up yet; no data leaves the instance until you
configure an endpoint.

## MCP server

`POST /mcp` (JSON-RPC 2.0; session or Basic/Bearer auth):

| Method | Tools |
|---|---|
| `initialize`, `ping` | handshake |
| `tools/list` | describes the tools below |
| `tools/call` | `list_issues`, `create_issue`, `list_pull_requests`, `list_projects`, `list_builds` (arguments: optional `project` path; create also `title`, `body`) |

## REST API (used by tod and clients)

- `GET /api/projects`, `GET /api/issues?name=<project>`,
  `POST /api/issues`, `GET /api/pulls`, `GET /api/builds`,
  `POST /api/builds/run` — see [API](api.md).

## tod CLI

The `tod` binary (crates/weld-tod) talks to the REST API:

```bash
tod [--server URL] [--user U] [--password P] <command> [flags]
# env equivalents: WELD_SERVER_URL, WELD_USER, WELD_PASSWORD

tod projects list
tod issues list [--project demo]
tod issues create --project demo --title "Fix login" [--body …] [--labels bug]
tod pulls list
tod builds list
tod builds run --project demo --job ci [--branch main] [--executor agent]
```

## Agent skills

Short, task-oriented guides for AI coding agents live in the repo
history/docs tradition of this project: using tod, editing buildspecs,
commit messages, and working on issues end-to-end (open branch → push →
PR → review → merge → board move → time log).
