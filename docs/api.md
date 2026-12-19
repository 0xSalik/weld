# REST API & webhooks

Authentication: browser session cookie, HTTP Basic, or
`Authorization: Bearer <access-token>` (tokens are created in Profile;
also usable as the git/API password).

## Endpoints

| Method & path | Purpose |
|---|---|
| `GET /api/projects` | List projects (`id`, `path`, `description`) |
| `GET /api/issues?name=<project-path>` | List issues (optionally one project) |
| `POST /api/issues` | Create issue: `{project, title, body?, labels?}` |
| `GET /api/pulls` | List pull requests |
| `GET /api/builds` | List builds |
| `POST /api/builds/run` | Run a job: `{project, job_name, branch?, executor?}` (matrix expands) |
| `POST /mcp` | MCP JSON-RPC (see [AI](ai-mcp-tod.md)) |
| `GET /healthz` | Liveness JSON |
| `GET /metrics` | Prometheus counters |

Errors are plain text with proper HTTP status codes (401 unauthenticated,
404 unknown project/build, 400 validation).

## Webhooks

Manage at `/projects/<p>/~settings/webhooks` (name, URL, events CSV,
optional secret). Events: `push`, `issue.created`, `pull.opened`,
`pull.merged` (or `*`). Each delivery is a JSON POST with headers:

```http
X-Weld-Event: push
X-Weld-Signature: sha256=<hmac-sha256-hex-of-body>
Content-Type: application/json
```

Example push payload:
`{"project":"demo","branch":"main","ref":"refs/heads/main","new":"<oid>"}`.

## URL compatibility

Weld intentionally keeps the reference platform's URL shapes
(`/<project>/~files`, `~pulls`, `~issues`, `~builds`, `~packages`,
`~stats`, `/~projects`, `/~issues`, `/~builds`, `/~packages`,
`/~workspaces`, `/~code-search/{text,files,symbols}`, `/~dashboards`)
so links, scripts and the `tod` CLI keep working.
