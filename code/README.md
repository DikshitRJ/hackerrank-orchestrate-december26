# Campaign budget agent

Writes one budget plan per request in `dataset/marketing_requests.csv` to `output.csv`. The approach is in [docs/IDEA.md](../docs/IDEA.md).

## Setup

1. Install Rust (the toolchain file pins 1.99.0) and Docker with Compose.
2. Copy `.env.example` to `.env` in the repository root. Set the model endpoints.
3. Pull the local models if you use Ollama: `laya`, `gemma4`.

## One command

```sh
docker compose up --build
```

This starts Postgres, seeds it, runs the agent and the evaluator. It writes `output.csv`, `code/evaluation/evaluation.md` and `code/evaluation/usage_report.md`.

## Without Docker

From the repository root, with `DATABASE_URL` unset (the loaders then read the SQLite files):

```sh
cargo run --release --manifest-path code/Cargo.toml -p ca-agent --bin campaign-agent -- --replay
cargo run --release --manifest-path code/Cargo.toml -p ca-eval --bin evaluate
```

## Modes

| Mode | Behaviour |
|---|---|
| `CAMPAIGN_MODE=live` | Calls the LLM and Laya, records every response in the cache |
| `CAMPAIGN_MODE=replay` or `--replay` | Reads the cache only; a miss stops the run; no network |

## Comparisons

The agent analyses completed A/B tests from `ab_tests` and proposes new tests with arms, held-fixed elements, a decision rule, cost and timing. See `comparisons_json` in `dataset/output_json.md`.

## Evaluation

`evaluate` recomputes evidence with direct SQL, gives PASS, WARN or FAIL per case for Evidence, Reasoning and Decision, and scores the sample plans against `dataset/sample_output.csv`.

## Cost and nondeterminism

- Rules decide most items. Laya calls are batched per case. The LLM runs only for low-confidence items and narrative text.
- Token use per model is in `code/evaluation/usage_report.md`.
- Sources of variance: live model answers. Temperature 0 and the response cache remove it; replay runs are byte-identical.

## Layout

See [docs/CODEBASE.md](../docs/CODEBASE.md) and [AGENTS.md](AGENTS.md).

## Status

Scaffold. Binaries exit with the issue that implements them. See [docs/PLAN.md](../docs/PLAN.md).
