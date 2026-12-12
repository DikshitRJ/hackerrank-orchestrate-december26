#!/usr/bin/env bash
# Builds agent-trace.zip and chat_transcript.zip at the repository root.
#
# Stages the coding-agent sessions of this checkout and its worktrees: Claude Code session
# JSONL files and subagent folders, Codex rollouts whose working directory is this checkout,
# and Antigravity CLI transcripts that mention it. Staged copies are redacted: the git user
# email, API keys, tokens and private keys. Run it after the sessions are closed.
#
# Usage: scripts/package-transcript.sh   (from the repository root)
set -euo pipefail
root="$(git rev-parse --show-toplevel)"
cd "$root"
name="$(basename "$root")"
stage="$root/agent-trace"
rm -rf "$stage"
mkdir -p "$stage/claude-code" "$stage/codex" "$stage/antigravity"

# Claude Code: project folders encode the checkout path, worktrees included.
for d in "$HOME"/.claude/projects/*"$name"*; do
  [ -d "$d" ] || continue
  dest="$stage/claude-code/$(basename "$d")"
  mkdir -p "$dest"
  rsync -a --exclude 'memory/' "$d/" "$dest/"
done

# Codex: rollouts whose session metadata names this checkout.
if [ -d "$HOME/.codex/sessions" ]; then
  while IFS= read -r f; do
    head -c 4000 "$f" | grep -q "$name" && cp -a "$f" "$stage/codex/"
  done < <(find "$HOME/.codex/sessions" -name 'rollout-*.jsonl')
fi

# Antigravity CLI: transcripts that mention this checkout.
for t in "$HOME"/.gemini/antigravity-cli/brain/*/.system_generated/logs/transcript.jsonl; do
  [ -f "$t" ] || continue
  if grep -q "$name" "$t"; then
    id="$(basename "$(dirname "$(dirname "$(dirname "$t")")")")"
    mkdir -p "$stage/antigravity/$id/.system_generated/logs"
    cp -a "$t" "$stage/antigravity/$id/.system_generated/logs/"
  fi
done

# Redact the staged copies.
email="$(git config user.email || true)"
count=0
while IFS= read -r f; do
  before="$(md5sum "$f")"
  sed -i -E \
    -e 's/sk-[A-Za-z0-9_-]{20,}/[REDACTED-KEY]/g' \
    -e 's/ghp_[A-Za-z0-9]{30,}/[REDACTED-TOKEN]/g' \
    -e 's/github_pat_[A-Za-z0-9_]{20,}/[REDACTED-TOKEN]/g' \
    -e 's/AKIA[0-9A-Z]{16}/[REDACTED-KEY]/g' \
    -e 's/(Bearer )[A-Za-z0-9._-]{20,}/\1[REDACTED]/g' \
    -e 's/-----BEGIN [A-Z ]*PRIVATE KEY-----[^"]*-----END [A-Z ]*PRIVATE KEY-----/[REDACTED-PRIVATE-KEY]/g' \
    "$f"
  if [ -n "$email" ]; then
    sed -i "s/${email//./\\.}/[REDACTED-EMAIL]/g" "$f"
  fi
  [ "$before" != "$(md5sum "$f")" ] && count=$((count + 1))
done < <(find "$stage" -type f)
echo "staged: $(find "$stage" -type f | wc -l) files; redacted in $count files"
find "$stage" -maxdepth 2 -mindepth 1 -type d | sed "s|$root/||"

rm -f agent-trace.zip chat_transcript.zip
(cd "$root" && zip -qr agent-trace.zip agent-trace)
unzip -tq agent-trace.zip
zip -qj chat_transcript.zip log.txt agent-trace.zip
unzip -l chat_transcript.zip
