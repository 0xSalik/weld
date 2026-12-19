# Workspaces

Workspaces are per-branch clones with optional setup commands and a
browser terminal — preconfigured dev environments tied to a project.

## Lifecycle

Routes: `/~workspaces` (global), `/projects/<p>/~workspaces`,
`…/~workspaces/<id>/terminal`.

1. **Create** — name, branch, image label (informational), and setup
   commands. Weld clones the branch into
   `<data>/workspaces/<id>/work` and runs the setup commands there
   (server-shell provisioner).
2. **Start / Stop** — flips status (the directory persists).
3. **Delete** — removes the row and the work directory.
4. **Terminal** — a real PTY (`portable-pty`) running `sh` in the
   workspace dir, streamed over WebSocket at
   `…/~workspaces/<id>/terminal/ws` (login required). The page also
   accepts resize messages (`{"resize":[cols,rows]}`).

## Provisioners

Server-shell (clone + setup on the host) is implemented. Docker/Kubernetes
provisioners are not — the `image` field is recorded for future use and
displayed in the list.
