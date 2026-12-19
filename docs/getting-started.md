# Getting started

## Prerequisites

- `git` on `PATH` at runtime (Weld shells out to `git` for pack
  operations and refuses to start without it).
- To build from source: Rust 1.89+ (`rustup` recommended) and [Bun](https://bun.sh) (builds the embedded web UI).

## Build and run

```bash
git clone https://github.com/0xSalik/weld.git && cd weld
bun install --cwd ui && bun run --cwd ui build   # web UI, embedded into the server binary
cargo build --release --workspace
./target/release/weld check     # verifies git + database
./target/release/weld           # http://127.0.0.1:6610, SSH on 6611
```

Or with Docker:

```bash
docker build -t weld .
docker run -p 6610:6610 -p 6611:6611 -v weld-data:/var/lib/weld weld
```

## First run

1. Open <http://127.0.0.1:6610> and **Sign up**. The first account becomes
   the instance admin.
2. Optional hardening (recommended): enable two-factor authentication and
   register an SSH key and/or a GPG key under **Profile** (`/profile`).
3. Create a project: **Projects → New project**. A bare repository is
   created at `<data>/site/projects/<id>.git`.
4. Add a CI pipeline (optional): open the project, use the
   **Enable CI/CD** hint on the Files page (GUI editor at `~ci`) or commit
   a `.onedev-buildspec.yml` (see [CI/CD](ci-cd.md)).

## Clone and push

HTTP (clone is public-read; push needs your password, a session, or an
access token as the password):

```bash
git clone http://alice:YOUR_PASSWORD@localhost:6610/projects/demo.git
cd demo && echo hello > README.md && git add . && git commit -m init
git push origin HEAD:main
```

SSH (register your public key under Profile first):

```bash
ssh-keygen -t ed25519 -C you@host
# paste ~/.ssh/id_ed25519.pub into Profile → SSH keys
git clone ssh://git@localhost:6611/demo.git
```

The Files page (`/projects/<name>/~files`) shows the clone URL, supports
in-browser editing/uploads, and links to blame/history/compare.

## Your first CI run

Commit a `.onedev-buildspec.yml`:

```yaml
jobs:
- name: ci
  triggers: ["push:main"]
  steps:
  - type: CommandStep
    name: test
    command: "cargo test"
```

Push to `main` (with `WELD_HOOK_SECRET` configured — see
[CI/CD](ci-cd.md#triggers)) or run it manually from the Builds page.
See [Agents](agents.md) to run jobs on other machines.

## Next steps

- [Configuration](configuration.md) — ports, data dir, SSO, SMTP, IMAP.
- [Administration](administration.md) — users, groups, backups.
- [Migration](migration.md) — moving from OneDev.
