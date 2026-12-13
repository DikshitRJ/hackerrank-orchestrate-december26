#!/usr/bin/env bash
# Runs the scored pipeline end to end and writes every submission artifact except the transcript.
#
# Steps: build the release binaries, plan the 500 scored requests (live, with the endpoints in
# .env), evaluate them, write the usage report and the adversarial review, then replay the run
# offline and check that output.csv is byte-identical. Finishes with scripts/package-code.sh.
#
# Usage: scripts/full-run.sh   (from the repository root; .env must name the model endpoints)
set -euo pipefail
root="$(git rev-parse --show-toplevel)"
cd "$root"
[ -f .env ] || { echo "missing .env: copy .env.example and set the endpoints" >&2; exit 1; }
set -a
# shellcheck disable=SC1091
. ./.env
set +a
bin="$root/code/target/release"
cargo build --release --locked --manifest-path code/Cargo.toml -p ca-agent -p ca-eval
"$bin/campaign-agent"
"$bin/evaluate"
"$bin/usage-report"
"$bin/adversarial-review"
cp output.csv code/target/output.live.csv
"$bin/campaign-agent" --replay --output code/target/output.replay.csv --traces code/target/traces-replay
if cmp -s code/target/output.live.csv code/target/output.replay.csv; then
  echo "replay matches the live run"
else
  echo "replay differs from the live run" >&2
  exit 1
fi
scripts/package-code.sh
