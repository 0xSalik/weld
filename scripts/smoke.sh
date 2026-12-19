#!/usr/bin/env bash
# End-to-end smoke: signup -> project -> issue -> query -> build -> search -> package -> MCP.
# Requires curl + a built debug binary (cargo build -p weld). Exits non-zero on failure.
set -euo pipefail
cd "$(dirname "$0")/.."
cargo build -q -p weld -p weld-tod
DATA="$(mktemp -d)"
PORT="${WELD_SMOKE_PORT:-16631}"
BASE="http://127.0.0.1:$PORT"
./target/debug/weld --data-dir "$DATA" --port "$PORT" >"$DATA/server.log" 2>&1 &
PID=$!
trap 'kill $PID 2>/dev/null || true; rm -rf "$DATA"' EXIT
sleep 1
curl -sf -c "$DATA/cookies" -H "Content-Type: application/json" -d '{"name":"alice","email":"a@example.com","password":"smoke-password-123"}' -o /dev/null "$BASE/api/auth/signup"
curl -sf -b "$DATA/cookies" -H "Content-Type: application/json" -d '{"name":"demo","description":"Demo"}' -o /dev/null "$BASE/api/projects"
curl -sf -b "$DATA/cookies" -H "Content-Type: application/json" -d '{"project":"demo","title":"Smoke bug","body":"broken","labels":"bug"}' -o /dev/null "$BASE/api/issues"
curl -s -b "$DATA/cookies" "$BASE/api/issues?name=demo&q=%22Labels%22+contains+%22bug%22" | grep -q "Smoke bug"
curl -sf -b "$DATA/cookies" --data-urlencode "job_name=build" --data-urlencode $'commands=echo building-now' -o /dev/null "$BASE/projects/demo/~ci/save"
curl -sf -b "$DATA/cookies" -H "Content-Type: application/json" -d '{"project":"demo","job_name":"build","branch":"main","executor":"server-shell"}' -o /dev/null "$BASE/api/builds/run"
sleep 3
curl -s "$BASE/projects/demo/~builds/build/badge.svg" | grep -q "success"
printf "pkg-bytes" > "$DATA/blob.bin"
curl -sf -u alice:smoke-password-123 -T "$DATA/blob.bin" -X PUT "$BASE/projects/demo/~packages/blob.bin?format=generic&name=p&version=1" >/dev/null
curl -s "$BASE/projects/demo/~packages/blob.bin" | grep -q "pkg-bytes"
./target/debug/tod --server "$BASE" --user alice --password smoke-password-123 issues list --project demo | grep -q "Smoke bug"
curl -s -u alice:smoke-password-123 -H "Content-Type: application/json" -d '{"jsonrpc":"2.0","id":1,"method":"tools/list"}' "$BASE/mcp" | grep -q "list_issues"
echo "SMOKE OK"
