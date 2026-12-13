#!/usr/bin/env bash
# Checks the Compose pipeline configuration and an optional fresh-copy run.
# Imports: docker, jq, tar, awk, sort, diff and standard shell utilities.
# Functions: cleanup removes the isolated Compose project and temporary files.
set -euo pipefail

root=$(cd "$(dirname "$0")/../.." && pwd)
temp=$(mktemp -d)
project="ca-test-$(od -An -N6 -tx1 /dev/urandom | tr -d ' \n')"
compose=()
# Cleans up docker resources and temporary files.
# $1: No arguments.
# Output: Exits with the status of the last command.
cleanup() {
  local status=$?
  if ((${#compose[@]})); then
    if ((status != 0)); then "${compose[@]}" logs --no-color || true; fi
    "${compose[@]}" down --volumes --remove-orphans || true
  fi
  rm -rf -- "$temp"
  exit "$status"
}
trap cleanup EXIT

cd "$root"
# An empty env file keeps a local .env out of the interpolation.
: > "$temp/empty.env"
CAMPAIGN_MODE=replay OPENAI_API_KEY=test-key LLM_PARAMS_JSON='{"seed":4}' MODEL_PRICES_JSON='{"test":{}}' \
  docker compose --env-file "$temp/empty.env" --profile media --profile ollama config --format json > "$temp/config.json"
# A cloud *_BASE_URL reaches the containers when COMPOSE_*_BASE_URL is unset; COMPOSE_* wins when set.
OPENAI_BASE_URL=https://cloud.test/v1 DECISION_BASE_URL=https://cloud.test/v1 MEDIA_BASE_URL=https://cloud.test/v1 \
  COMPOSE_DECISION_BASE_URL=http://ollama:11434/v1 \
  docker compose --env-file "$temp/empty.env" --profile media config --format json > "$temp/cloud.json"
jq -e '
  .services.agent.environment.OPENAI_BASE_URL == "https://cloud.test/v1" and
  .services.agent.environment.DECISION_BASE_URL == "http://ollama:11434/v1" and
  .services["media-index"].environment.MEDIA_BASE_URL == "https://cloud.test/v1"
' "$temp/cloud.json" >/dev/null
jq -e '
  .services as $s |
  $s.seed.depends_on.postgres.condition == "service_healthy" and
  $s.agent.depends_on.seed.condition == "service_completed_successfully" and
  $s.evaluate.depends_on.agent.condition == "service_completed_successfully" and
  $s["usage-report"].depends_on.agent.condition == "service_completed_successfully" and
  $s.agent.command == ["campaign-agent"] and
  $s.evaluate.command == ["evaluate"] and
  $s["usage-report"].command == ["usage-report", "--usage", "code/traces/usage.json", "--out", "code/evaluation/usage_report.md"] and
  $s.agent.environment.CAMPAIGN_MODE == "replay" and
  $s.agent.environment.OPENAI_API_KEY == "test-key" and
  $s.agent.environment.LLM_PARAMS_JSON == "{\"seed\":4}" and
  $s["usage-report"].environment.MODEL_PRICES_JSON == "{\"test\":{}}" and
  $s["media-index"].profiles == ["media"] and
  $s.ollama.profiles == ["ollama"] and
  $s.ollama.deploy.resources.reservations.devices[0].driver == "nvidia" and
  $s.agent.environment.OPENAI_BASE_URL == "http://host.docker.internal:11434/v1" and
  $s.agent.environment.DECISION_BASE_URL == "http://host.docker.internal:11434/v1" and
  $s["media-index"].environment.MEDIA_BASE_URL == "http://host.docker.internal:11434/v1"
' "$temp/config.json" >/dev/null

if [[ ${COMPOSE_E2E:-0} != 1 ]]; then
  echo 'Compose configuration checks passed; set COMPOSE_E2E=1 for the full run.'
  exit 0
fi

mkdir "$temp/checkout"
cp docker-compose.yml "$temp/checkout/"
tar -cf - --exclude=code/target --exclude=code/traces --exclude=code/cache --exclude=code/recordings --exclude=code/.cache -C "$root" code dataset | tar -xf - -C "$temp/checkout"
rm -f "$temp/checkout/code/evaluation/evaluation.md" "$temp/checkout/code/evaluation/usage_report.md"
cat > "$temp/checkout/offline.yml" <<'YAML'
services:
  agent:
    command: ["campaign-agent", "--no-llm"]
YAML
export POSTGRES_PORT=$((20000 + RANDOM % 40000))
compose=(docker compose -p "$project" -f "$temp/checkout/docker-compose.yml" -f "$temp/checkout/offline.yml")
"${compose[@]}" up -d --build
for service in evaluate usage-report; do
  container=$("${compose[@]}" ps -aq "$service")
  [[ -n $container && $(docker wait "$container") == 0 ]]
done
[[ -s "$temp/checkout/output.csv" && -s "$temp/checkout/code/evaluation/evaluation.md" && -s "$temp/checkout/code/evaluation/usage_report.md" ]]
awk -F, 'NR > 1 { print $1 }' "$temp/checkout/dataset/marketing_requests.csv" | sort > "$temp/expected"
awk -F, 'NR > 1 { print $1 }' "$temp/checkout/output.csv" | sort > "$temp/actual"
diff -u "$temp/expected" "$temp/actual"
awk '/^- case_/ { print $2 }' "$temp/checkout/code/evaluation/evaluation.md" | sort > "$temp/verdicts"
diff -u "$temp/expected" "$temp/verdicts"
echo 'Fresh-copy Compose run passed.'
