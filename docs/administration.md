# Administration

## Users and groups

- The **first registered user** is the instance admin.
- Admins manage users at `/~admin/users`: disable/enable accounts
  (disabled users cannot sign in, use tokens, or push) and promote/demote
  admins.
- Groups are created on the same page; add members by username. Groups
  are currently organizational (membership lists); fine-grained
  per-project permission enforcement beyond authentication/protection
  rules is on the roadmap.

Profile-self-service (`/~profile`): SSH keys, GPG keys, access tokens,
TOTP 2FA setup/disable.

## Backup and restore

Back up the **entire data directory** (SQLite DB + `site/projects`):

```bash
# consistent online SQLite snapshot while running:
sqlite3 <data>/weld.db ".backup backup.db"
# plus a filesystem copy of site/projects, lfs/, ssh_host_key
```

Restore: stop Weld, copy the snapshot + `site/projects` back, start.
To move a database between machines, copy the whole data dir.

## Health and observability

- `GET /healthz` — process liveness (`{"status":"ok","service":"weld"}`).
- `GET /metrics` — Prometheus text counters (`weld_requests_total`).
- Structured logs via `tracing` (`RUST_LOG`); audit events (license-free
  actions such as storage cleanups and project imports) are recorded in
  the DB and listed at `/~admin/audit`.

## Cluster registry

Nodes self-register at boot (`WELD_NODE_NAME`, default `local-1`) and may
heartbeat via `POST /cluster/heartbeat {"name": "..."}`. The leader is
the first registered node; members are listed at `/~cluster`.
See [Clustering & storage](clustering-storage.md) for limits (this is a
registry, not a data plane — git traffic is not proxied between nodes).

## Agents

Build agents register themselves and poll for work; manage them via the
agent endpoints (`/agent/register|heartbeat|claim`). See
[Agents](agents.md).
