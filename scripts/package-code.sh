#!/usr/bin/env bash
# Builds code.zip at the repository root from a clean submission-stage/ directory.
#
# Includes the solution (code/ without build output), prompts, migrations, the media index, the
# recorded model responses, the scored agent traces, both evaluation reports, compose files,
# the configuration template, README and docs. Excludes .git, dataset/, target/, output.csv,
# log.txt, traces of the coding agents and any .env file.
#
# Usage: scripts/package-code.sh   (from the repository root)
set -euo pipefail
root="$(git rev-parse --show-toplevel)"
cd "$root"
for f in code/README.md code/evaluation/evaluation.md code/evaluation/usage_report.md code/traces/usage.json; do
  [ -f "$f" ] || { echo "missing $f: run the full pipeline first" >&2; exit 1; }
done
stage="$root/submission-stage"
rm -rf "$stage"
mkdir -p "$stage"
rsync -a \
  --exclude '.git' --exclude 'target/' --exclude '*.sqlite-journal' --exclude '*.sqlite-wal' --exclude '*.sqlite-shm' \
  --exclude '.env' --exclude '.env.*' --include '.env.example' \
  code docs openspec AGENTS.md docker-compose.yml "$stage/"
# The solution README sits at the archive root.
# Its links point at ../docs/ from code/; at the archive root they point at docs/.
sed 's#](\.\./docs/#](docs/#g' code/README.md > "$stage/README.md"
# SUBMISSION.md expects the reports under evaluation/ at the archive root.
mkdir -p "$stage/evaluation"
cp code/evaluation/evaluation.md code/evaluation/usage_report.md "$stage/evaluation/"
for f in Dockerfile .dockerignore .env.example .gitignore problem_statement.md; do
  [ -e "$f" ] && cp -a "$f" "$stage/"
done
# The agent and the evaluator read the kickoff inputs from dataset/; the README says where to put them.
if grep -rIl --exclude-dir=traces --exclude-dir=recordings -E '(sk-[A-Za-z0-9_-]{20,}|ghp_[A-Za-z0-9]{30,}|github_pat_[A-Za-z0-9_]{20,}|AKIA[0-9A-Z]{16}|BEGIN [A-Z ]*PRIVATE KEY)' "$stage" >/dev/null; then
  echo "possible secret in the staged files; aborting" >&2
  exit 1
fi
[ -f "$root/code.zip" ] && mv "$root/code.zip" "$root/code.zip.prev"
(cd "$stage" && zip -qr ../code.zip .)
echo "code.zip: $(unzip -l "$root/code.zip" | tail -1)"
unzip -l "$root/code.zip" | grep -E '  (README.md|code/Cargo.toml|code/Cargo.lock|evaluation/evaluation.md|evaluation/usage_report.md|docker-compose.yml)$'
