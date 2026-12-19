# Weld documentation

Weld is a self-hosted Git platform in a single Rust binary: Git hosting
(HTTP + SSH), pull requests, issues/boards, CI/CD with agents, package
registries, code search, workspaces, wiki, and AI/MCP tooling. It is a
from-scratch replacement for **OneDev**-style personal/small-team Git
servers, compatible with `.onedev-buildspec.yml` pipelines.

## Start here

- [Getting started](getting-started.md) — build, first run, first project, clone/push.
- [Installation](installation.md) — binary, Docker, systemd, Helm, upgrades.
- [Configuration](configuration.md) — every environment variable and CLI flag.

## Guides

- [Git hosting](git-hosting.md) — HTTP/SSH transports, LFS, protection, forks, wiki, GPG, uploads.
- [Pull requests](pull-requests.md) — lifecycle, reviews, merge strategies, code comments.
- [Issues, boards & time tracking](issues.md) — states, fields, iterations, service desk.
- [Query language](query-language.md) — grammar, operators, saved queries, examples.
- [CI/CD](ci-cd.md) — buildspec reference, executors, triggers, matrix, caches, reports, badges.
- [Agents](agents.md) — running and managing `weld-agent`.
- [Package registries](packages.md) — Docker/OCI, Maven, NuGet, Cargo, Helm, RubyGems, npm, PyPI clients.
- [Search](search.md) — code search modes, stats, command palette.
- [Workspaces](workspaces.md) — dev environments and the browser terminal.
- [AI, MCP & tod](ai-mcp-tod.md) — model settings, chat tools, MCP tools, CLI reference.
- [REST API](api.md) — endpoints, authentication, webhooks.

## Operations

- [Administration](administration.md) — users, groups, backup/restore, clustering registry, storage.
- [Security](security.md) — passwords, tokens, 2FA, SSO, secrets, branch protection.
- [Clustering & storage](clustering-storage.md) — node registry, quotas, cleanup, dashboards, audit.
- [Migration](migration.md) — importing repositories and database backups from OneDev.
- [Benchmarks](benchmarks.md) — measured numbers vs the Java server, methodology and caveats.
- [Troubleshooting](troubleshooting.md) — common failures and fixes.
- [FAQ](faq.md)

## Project

- [Architecture](architecture.md) — components diagram, crate map, disk layout, design decisions.
- [Development](development.md) — building, testing, migrations, contributing.
