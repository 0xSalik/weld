# FAQ

**Is Weld a fork of OneDev?**
No. Weld is a clean-room Rust reimplementation informed by OneDev's
behaviour, file formats (`.onedev-buildspec.yml`), and URL/API shapes so
existing pipelines keep working. The old name appears only in those
compatibility shims.

**Do I need a database server?**
No. Weld uses embedded SQLite (WAL) by default — one data directory is
the whole installation.

**Does it replace GitHub/GitLab for a team?**
For personal and small/medium-team use (the sizing Weld targets:
1 vCPU / 512 MB personal, a few GB for a team with separate CI agents),
yes: git hosting, PRs, issues, CI/CD, registries, search, wiki,
workspaces and SSO-style login are all included. Very large monorepos
were not benchmarked.

**Can I run it for an open-source project publicly?**
Yes — anonymous read/clone works out of the box; lock down signup at
your reverse proxy or by keeping the instance private.

**How do I run builds on other machines?**
Run `weld-agent` there and queue jobs with executor `agent`
(see [Agents](agents.md)).

**Can it import my OneDev data?**
Repositories via `weld import`, database contents (users without
passwords, projects, issues, PRs) via `weld import-backup`. See
[Migration](migration.md).

**Why server-rendered HTML instead of a SPA?**
Startup, memory, and operational simplicity: the whole server is one
~11 MB binary idling at ~11 MB RAM, with no Node toolchain or asset
pipeline. Interactivity (palette, terminals, live logs) is layered on
with small vanilla-JS islands.

**Where are the design decisions recorded?**
[Architecture](architecture.md) summarises the key ones (SQLite, system
git, russh SSH, one standard build with no editions).

**How do I report issues?**
Open an issue in the project tracker of your deployment, or against the
source repository. Include `weld check` output, the server log around
the failure, and your `WELD_*` configuration (redact secrets).
