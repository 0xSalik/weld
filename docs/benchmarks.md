# Benchmarks

Measured December 2026 on one Apple Silicon machine, loopback only,
release builds, shortly after idle boot with one small project.

## Weld vs the reference Java server (OneDev 17.2.12)

The Java numbers come from building OneDev from source
(`mvn -Pce -DskipTests package`, ~5 min) and running its embedded-HSQLDB
demo configuration with default JVM settings. The Git workload is
identical for both: a generated seed repo of 300 files (~8 MB worktree),
pushed to an empty project, then three timed clones and one
incremental (single-file) push.

| Metric | Weld (Rust) | OneDev (Java) |
|---|---|---|
| Cold start to first HTTP 200 | **0.1–0.5 s** | 16.6 s |
| Idle RSS | **~11 MB** (7.6 MB in an earlier run) | **708 MB** |
| Clone seeded repo (median of 3) | **0.14 s** | 0.33 s |
| Seed push (~8 MB) | 0.80 s | **0.40 s** |
| Incremental push (1 file) | **0.16 s** | 0.29 s |
| `GET /~projects` authenticated (median) | **0.3 ms**¹ | 76 ms |
| `GET /` (median) | **0.3 ms**¹ | 2 ms unauth / 83 ms auth |

¹ Weld pages are intentionally leaner than the Java server's Wicket
pages, so page-latency ratios overstate the framework difference;
memory/startup/git numbers are like-for-like workloads.

## Advertised reference numbers

The OneDev README advertises running medium-sized projects on a
**1-core / 2 GB** host and links a third-party comparison claiming
faster git push and ~50% less memory than GitLab. Weld's measured idle
footprint (~11 MB) and sub-second startup are deliberately an order of
magnitude below that sizing; personal use fits in 1 vCPU / 512 MB.

## Reproducing

```bash
cargo build --release --workspace
time ./target/release/weld check
bash scripts/smoke.sh        # functional smoke (not a load test)
```

Startup/RSS: launch the binary, poll `/healthz`, sample `ps` RSS.
These are smoke-grade measurements, not a load-test suite; page p95
under concurrency and large-repo clone throughput are not claimed.
