# Clustering, storage, dashboards & audit

## Cluster registry

Every node registers itself at boot (`WELD_NODE_NAME`) and can heartbeat
with `POST /cluster/heartbeat {"name":"node-2"}`. `/~cluster` lists
nodes with last-seen times; the leader is the first registered node.

**Scope limit (honest):** this is a membership registry only. Git/SSH
traffic is *not* proxied to project-owner nodes and repositories are
not replicated — that requires a networked database backend (Weld
ships SQLite-only). Run one Weld node per deployment today; use the
registry for visibility and future HA work.

## Storage management

Per-project page `~storage` shows bytes used (bare repo + builds +
packages + caches) and supports:

- **Quota** — set a byte limit (0 = unlimited; displayed, enforcement
  on upload/CI-output is advisory today).
- **Cleanup** — deletes artifacts of failed/cancelled builds and
  records an audit entry with bytes freed.

## Dashboards

`/~dashboards` shows the default dashboard (projects, open issues,
open PRs, build success) for everyone. Signed-in users can create
**custom dashboards** (name + comma-separated gadgets:
`projects`, `open-issues`, `open-pulls`, `builds`), rendered below the
default gadgets. All features ship in the standard build — there are
no editions.

## Audit log

Security-relevant actions (storage cleanups, project imports/forks,
license-free admin actions) are recorded in `audit_log` and listed at
`/~admin/audit` (user, action, target, timestamp).
