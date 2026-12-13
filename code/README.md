# Campaign budget agent

The agent writes one budget plan per request in `dataset/marketing_requests.csv` to `output.csv`. It is written in Rust. Rules make every money decision. Models only answer creative questions and write the explanation text, and code checks every number they write.

## What is in this archive

| Path | Contents |
|---|---|
| `code/crates/` | The Rust workspace (see the crate table below) |
| `code/crates/agent/prompts/` | The system prompts of the LLM steps |
| `code/media_index/media_index.sqlite` | One description per image and per video frame, made once by the local vision models |
| `code/recordings/` | Every recorded model reply (`llm/`, `decide/`). Replay runs read only these |
| `code/traces/` | One JSON trace per scored case, and `usage.json` |
| `code/evaluation/` (also `evaluation/`) | `evaluation.md` (one verdict per case) and `usage_report.md` (tokens and cost) |
| `docker-compose.yml`, `code/docker/` | Postgres, the seed job, the agent, the evaluator |
| `.env.example` | The configuration template. Copy it to `.env` |
| `docs/`, `openspec/` | Architecture, decisions (ADRs), test plan and the specs the code implements |

The supplied dataset is not in the archive. Put the kickoff `dataset/` folder at the archive root before you run anything.

## Setup

1. Install Rust. `code/rust-toolchain.toml` pins the version, and `rustup` installs it on the first build.
2. Install Docker with Compose if you want Postgres. Without it, the agent reads the SQLite files directly.
3. Copy `.env.example` to `.env` and set the model endpoints (see Configuration).

## Reproduce `output.csv` without any model call

The recordings hold every reply of the submitted run. Replay reads them and makes no network call. A missing recording stops the run.

```sh
cargo run --release --manifest-path code/Cargo.toml -p ca-agent --bin campaign-agent -- --replay --files
cargo run --release --manifest-path code/Cargo.toml -p ca-eval --bin evaluate
cargo run --release --manifest-path code/Cargo.toml -p ca-agent --bin usage-report
```

The first command writes `output.csv` and `code/traces/`. The second writes `code/evaluation/evaluation.md`. The third writes `code/evaluation/usage_report.md`. A replay run gives the same `output.csv` byte for byte.

## Run with Postgres

```sh
docker compose up --build
```

Compose starts Postgres, seeds it from every SQLite file in `dataset/` and from the media index, and then runs the agent and the evaluator. When `DATABASE_URL` is set, the agent reads the dataset from Postgres and logs each run, case trace and model call to the `run` schema. The usage report then checks its totals against those rows.

Compose runs live by default. Set `CAMPAIGN_MODE=replay` to reproduce the submission from the recordings with no model calls. Containers reach the models through `COMPOSE_*_BASE_URL`, then the host `*_BASE_URL`, then the host Ollama. A `localhost` URL needs a `COMPOSE_*` value, because `localhost` inside a container is the container.

## Run live

Remove `--replay` to call the models. Live runs record every reply in `code/recordings/`, so the next replay is offline. Useful flags:

| Flag | Effect |
|---|---|
| `--samples` | Runs the 37 sample requests and compares them with `dataset/sample_output.csv` |
| `--case case_132` | Runs one case |
| `--limit 20` | Runs the first 20 cases |
| `--no-llm` | Skips the LLM. Laya still checks creative requirements, and the narrative uses the template text |
| `--no-laya` | Skips Laya. With `--no-llm` too, the run makes no model call |
| `--files` | Reads the SQLite files even when `DATABASE_URL` is set |

## Configuration

All settings come from the environment or `.env`. A change of endpoint needs no code change.

| Variable | Use |
|---|---|
| `OPENAI_BASE_URL`, `OPENAI_API_KEY`, `LLM_MODEL` | Any OpenAI-compatible Chat Completions endpoint, for the narrative and the hard constraint questions |
| `LLM_PARAMS_JSON` | Extra request fields, for example `{"seed":7}` |
| `DECISION_BASE_URL`, `DECISION_API_KEY`, `DECISION_MODEL` | The decision model, for yes or no questions with a confidence: Laya (`/v1/systemone`) or OpenAI `gpt-6-luna` (`/v1/decisions`). `DECISION_MODEL=none` turns this tier off, and the LLM decides |
| `MEDIA_PARAMS_JSON` | Extra or replaced vision request fields. A `null` value removes a field |
| `MEDIA_BASE_URL`, `MEDIA_MODEL` | The vision model. Only `build-media-index` uses it |
| `DATABASE_URL` | Postgres. Unset means "read the SQLite files" |
| `CAMPAIGN_CONCURRENCY` | Cases that run at the same time |
| `MODEL_PRICES_JSON` | Prices per million tokens for the usage report, for example `{"gpt-x":{"input_per_mtok":0.5,"output_per_mtok":1.5}}` |

## How a case is decided

1. **Bundle.** Load the request, its brief, eligible scopes, deliveries, reports, limits, A/B tests and media descriptions, all visible at `as_of`.
2. **Parse.** Rule parsers turn the request text into a `CaseSpec`: the solver mode, minimum outcomes, shared caps, signed values, cohort bounds, test pricing and creative requirements.
3. **Evidence.** For each ad and scope, take the latest outcome and secondary reports dated on or before `as_of`. A pending or missing report makes the pair unfundable.
4. **Constraints.** A creative requirement that the rules cannot settle goes to the decision model as a question about the ad's copy and media descriptions. An answer below 0.85 confidence goes to the LLM. When no ad is shown to meet it, one comparison question asks which ad matches best. An LLM exclusion must quote the request and name a known ad.
5. **Solve.** Sort the fundable pairs by the primary metric, then fund them in order up to the ad limit, the scope room, the shared cap and the remaining budget. Rounding is half to even at cents. Other modes cover "one block at the limit", "the best full-budget alternative" and fixed booking options, which are bought whole in the best legal combination.
6. **Comparisons.** Pool the arms of each completed A/B test and state the lift. When the client needs more evidence, propose a test and check its cost, its delivery days and its result date against the request.
7. **Narrative.** The LLM writes the rationale and creative notes from a fact pack. Code rejects a draft that has a number or record ID that is not in the pack. After one retry, the agent uses the template text.
8. **Output.** Build the row, check it against the output contract, and write the trace.

## Crates

| Crate | Role |
|---|---|
| `core` | Configuration, error type, money helpers |
| `data` | Loads the dataset from SQLite or Postgres. `seed` copies SQLite into Postgres |
| `spec` | Rule parsers from request text to `CaseSpec` |
| `engine` | Evidence resolution, the solvers, A/B analysis |
| `decide` | Decision model client (OpenAI Decisions API or Laya) with calibration and a response cache |
| `media` | `build-media-index`: describes each image and video frame once |
| `output` | The output contract types, the CSV writer and the contract check |
| `store` | Postgres run log: runs, cases, decisions, model calls, eval results |
| `agent` | `campaign-agent` and `usage-report` |
| `eval` | `evaluate`: recomputes the evidence with direct SQL and gives PASS, WARN or FAIL per case |

## Tests

```sh
cd code
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

The engine tests reproduce all 37 sample allocations. The agent tests run the sample set twice and compare the bytes. GitHub Actions runs the same commands on every push and pull request.

## Determinism and cost

- Rules make every allocation. A model can only remove a pair that breaks a stated creative requirement.
- Model calls use temperature 0 and a fixed seed. The recordings remove what variance is left.
- The media index is built once. A plan run makes no vision calls.
- `code/evaluation/usage_report.md` lists the calls, tokens and estimated cost per model, and the one-time cost of the media index.

## More detail

- [docs/ARCHITECTURE.md](../docs/ARCHITECTURE.md): components, flows and the data model
- [docs/CODEBASE.md](../docs/CODEBASE.md): every folder and module boundary
- [docs/adr/](../docs/adr/): the decisions and their reasons
- [docs/TESTING.md](../docs/TESTING.md): the test plan and the spec-to-test map
