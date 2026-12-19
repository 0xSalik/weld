# Benchmarks

Measured December 2026 on one Apple Silicon machine, loopback only,
release builds, shortly after idle boot with one small project. Weld
numbers were re-measured on 19 Dec 2026 against the current release
binary (SvelteKit UI embedded) with the identical workload; Java numbers
are the original baseline run on the same machine.

## Weld vs OneDev 17.2.12 (Java)

The numbers for the Java server (OneDev) come from building it from source
(`mvn -Pce -DskipTests package`, ~5 min) and running its embedded-HSQLDB
demo configuration with default JVM settings. The Git workload is
identical for both: a generated seed repo of 300 files (~8 MB worktree),
pushed to an empty project, then three timed clones and one
incremental (single-file) push.

| Metric | Weld (Rust) | OneDev (Java) |
|---|---|---|
| Cold start to first HTTP 200 | **~0.03 s** (0.1–0.5 s across earlier runs/machines) | 16.6 s |
| Idle RSS | **~8 MB** (8.2 MB measured shortly after boot + signup + one project) | **708 MB** |
| Release binary | **14.3 MB** (14,279,248 bytes, incl. embedded UI) | — |
| Clone seeded repo (median of 3) | **0.15 s** | 0.33 s |
| Seed push (~8 MB) | 0.75 s | **0.40 s** |
| Incremental push (1 file) | **0.14 s** | 0.29 s |
| `GET /api/projects` authenticated (median of 20) | **0.46 ms**¹ | 76 ms¹ (Java HTML page) |
| `GET /` SPA shell (median of 20) | **0.45 ms**¹ | 2 ms unauth / 83 ms auth¹ |

¹ Weld's `GET /` serves a static embedded SPA shell and data comes from
the JSON API, while the Java column is full server-rendered pages — the
page rows compare rendering models, not frameworks. Memory, startup,
and git numbers are like-for-like workloads.

## Advertised reference numbers

The OneDev README advertises running medium-sized projects on a
**1-core / 2 GB** host and links a third-party comparison claiming
faster git push and ~50% less memory than GitLab. Weld's measured idle
footprint (~8 MB idle RSS) and sub-second startup are deliberately an order of
magnitude below that sizing; personal use fits in 1 vCPU / 512 MB.

## Reproducing

```bash
bun install --cwd ui && bun run --cwd ui build   # embedded UI (required before cargo)
cargo build --release --workspace
time ./target/release/weld check
bash scripts/smoke.sh        # functional smoke (not a load test)
```

Startup/RSS: launch the binary, poll `/healthz`, sample `ps` RSS.
These are smoke-grade measurements, not a load-test suite; page p95
under concurrency and large-repo clone throughput are not claimed.
