#!/bin/bash
# Creates the schemas and the two least-privilege roles on first database start.
# The owner role ($POSTGRES_USER) seeds `dataset` and runs every migration (the seed binary).
#   dataset: read-only for campaign_agent and campaign_eval.
#   run, cache: campaign_agent reads and writes rows; campaign_eval reads.
#   eval: campaign_eval reads and writes rows.
set -euo pipefail
psql -v ON_ERROR_STOP=1 --username "$POSTGRES_USER" --dbname "$POSTGRES_DB" \
    -v owner="$POSTGRES_USER" -v agent_pw="${AGENT_DB_PASSWORD:-agent}" -v eval_pw="${EVAL_DB_PASSWORD:-eval}" <<'SQL'
CREATE SCHEMA IF NOT EXISTS dataset;
CREATE SCHEMA IF NOT EXISTS run;
CREATE SCHEMA IF NOT EXISTS cache;
CREATE SCHEMA IF NOT EXISTS eval;
REVOKE CREATE ON SCHEMA public FROM PUBLIC;

CREATE ROLE campaign_agent LOGIN PASSWORD :'agent_pw';
CREATE ROLE campaign_eval LOGIN PASSWORD :'eval_pw';

GRANT USAGE ON SCHEMA dataset TO campaign_agent, campaign_eval;
ALTER DEFAULT PRIVILEGES FOR ROLE :"owner" IN SCHEMA dataset GRANT SELECT ON TABLES TO campaign_agent, campaign_eval;

GRANT USAGE ON SCHEMA run, cache TO campaign_agent, campaign_eval;
ALTER DEFAULT PRIVILEGES FOR ROLE :"owner" IN SCHEMA run, cache
    GRANT SELECT, INSERT, UPDATE, DELETE ON TABLES TO campaign_agent;
ALTER DEFAULT PRIVILEGES FOR ROLE :"owner" IN SCHEMA run, cache GRANT USAGE ON SEQUENCES TO campaign_agent;
ALTER DEFAULT PRIVILEGES FOR ROLE :"owner" IN SCHEMA run, cache GRANT SELECT ON TABLES TO campaign_eval;

GRANT USAGE ON SCHEMA eval TO campaign_eval;
ALTER DEFAULT PRIVILEGES FOR ROLE :"owner" IN SCHEMA eval
    GRANT SELECT, INSERT, UPDATE, DELETE ON TABLES TO campaign_eval;
ALTER DEFAULT PRIVILEGES FOR ROLE :"owner" IN SCHEMA eval GRANT USAGE ON SEQUENCES TO campaign_eval;
SQL
