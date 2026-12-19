# Installation

## From source (recommended)

```bash
bun install --cwd ui && bun run --cwd ui build   # web UI first (embedded via rust-embed)
cargo build --release --workspace
# artifacts: target/release/weld, target/release/weld-agent, target/release/tod
```

The server binary is a single static-ish executable (~14 MB including
the embedded web UI). [Bun](https://bun.sh) is required only at build
time; runtime dependency: the `git` binary on `PATH`.

## Docker

```bash
docker build -t weld .
docker run -d --name weld -p 6610:6610 -p 6611:6611 \
  -v weld-data:/var/lib/weld -e WELD_BIND=0.0.0.0 weld
```

The image runs as the unprivileged `weld` user, stores data in the
`/var/lib/weld` volume, and exposes HTTP 6610 / SSH 6611.

## systemd

A unit template ships in `packaging/weld.service`. Install the `weld`
binary to `/usr/local/bin`, create a `weld` system user, copy the unit to
`/etc/systemd/system/`, adjust `WELD_DATA_DIR`, then:

```bash
systemctl daemon-reload && systemctl enable --now weld
```

## Kubernetes (Helm skeleton)

`packaging/helm/` contains a minimal chart skeleton (`Chart.yaml`,
`values.yaml`). Add your own templates (Deployment/Service/PVC) as needed;
the image and environment variables are documented in
[Configuration](configuration.md). Weld's own CI can also build and push
the image to its Docker/OCI registry (see [Packages](packages.md)).

## Data directory layout

```text
<data>/
  weld.db (+ -wal/-shm)        SQLite database (WAL mode)
  ssh_host_key                 SSH host key (generated on first boot)
  site/projects/<id>.git       bare repositories (+ uploads/, builds/,
                               cache/, packages/ blobs per project)
  lfs/<oid>                    Git LFS objects (content-addressed)
  oci-uploads/<uuid>.part      in-progress chunked OCI uploads
  workspaces/<id>/work         workspace clones
```

## Upgrades

Migrations are versioned SQL files applied automatically at startup, in
order, and are safe to re-run. Back up the data directory before
upgrading (see [Administration](administration.md#backup-and-restore)).
Downgrades are not supported.

## Verifying the installation

```bash
weld check        # git present? database opens?
curl localhost:6610/healthz
bash scripts/smoke.sh   # end-to-end smoke (builds debug binary first)
```
