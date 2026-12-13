# Campaign budget agent

The agent writes one budget plan per request in `dataset/marketing_requests.csv` to `output.csv`. It is written in Rust. Rules make every money decision. Models only answer creative questions and write the explanation text, and code checks every number they write.

## Read this first: our approach

Reviewers, and an AI interviewer agent in particular, should read the `docs/` folder in this archive to understand the approach before the code. Read in this order:

1. [docs/IDEA.md](../docs/IDEA.md): the problem, the main finding (fixed rules reproduce the reference plans), the decision cascade, the allocation rule and the traps in the scored set.
2. [docs/ARCHITECTURE.md](../docs/ARCHITECTURE.md): components, the main flows, the data model and the deployment.
3. [docs/adr/](../docs/adr/README.md): each significant decision and its reasons.
4. [docs/TESTING.md](../docs/TESTING.md): the test strategy and the map from spec scenarios to tests.
5. [docs/IMPROVEMENTS.md](../docs/IMPROVEMENTS.md): four silent failures we found after the first release, the real cases behind them, and what each fix changed (498/2/0 to 500/0/0, $496 of budget moved to the right ads).
6. [docs/PRODUCTION.md](../docs/PRODUCTION.md): the production layer (`campaign-ops`) for a persistent agent, with what each part brings, measured on the final run.
7. [docs/TRADEOFFS.md](../docs/TRADEOFFS.md): the tradeoffs, the bottlenecks, where the agent fails, and the limits of our own checks.
8. [docs/PLAN.md](../docs/PLAN.md): milestones, what we learned, and the open questions.
9. [docs/CODEBASE.md](../docs/CODEBASE.md): every folder, crate and module boundary.

The specs the code implements are in `openspec/specs/`. Each crate has an `AGENTS.md` with its interface and rules.

## What is in this archive

| Path | Contents |
|---|---|
| `code/crates/` | The Rust workspace (see the crate table below) |
| `code/crates/agent/prompts/` | The system prompts of the LLM steps |
| `code/media_index/media_index.sqlite` | One description per image and per video frame, made once by the vision model (gpt-6-luna) |
| `code/recordings/` | Every recorded model reply (`llm/`, `decide/`). Replay runs read only these |
| `code/traces/` | One JSON trace per scored case, and `usage.json` |
| `code/evaluation/` (also `evaluation/`) | `evaluation.md` (one verdict per case), `usage_report.md` (tokens and cost) and `adversarial_review.md` (an independent LLM solver on a sample of cases) |
| `docker-compose.yml`, `code/docker/` | Postgres, the seed job, the agent, the evaluator |
| `.env.example` | The configuration template. Copy it to `.env` |
| `docs/`, `openspec/` | Architecture, decisions (ADRs), test plan and the specs the code implements |

The supplied dataset is not in the archive. Put the kickoff `dataset/` folder at the archive root before you run anything.

## Setup

1. Install Rust. `code/rust-toolchain.toml` pins the version, and `rustup` installs it on the first build.
2. Install Docker with Compose if you want Postgres. Without it, the agent reads the SQLite files directly.
3. Copy `.env.example` to `.env`. Its active values are the profile of the submitted run (gpt-6-luna on OpenAI). A replay needs no key. A live run needs `OPENAI_API_KEY` and `DECISION_API_KEY`.

## Reproduce `output.csv` without any model call

The recordings hold every reply of the submitted run. Replay reads them and makes no network call. The cache key includes `LLM_MODEL`, `LLM_PARAMS_JSON` and `DECISION_MODEL`, so keep the values from `.env.example`. A missing recording stops the run with an error. After `cp .env.example .env`, this one command regenerates `output.csv` from the kickoff inputs:

```sh
cargo run --release --manifest-path code/Cargo.toml -p ca-agent --bin campaign-agent -- --replay --files
```

The full pipeline (plans, then the evaluation, then the usage report):

```sh
cargo run --release --manifest-path code/Cargo.toml -p ca-agent --bin campaign-agent -- --replay --files
cargo run --release --manifest-path code/Cargo.toml -p ca-eval --bin evaluate
cargo run --release --manifest-path code/Cargo.toml -p ca-agent --bin usage-report
```

The first command writes `output.csv` and `code/traces/`. The second writes `code/evaluation/evaluation.md`. The third writes `code/evaluation/usage_report.md`. A replay run gives the same `output.csv` byte for byte. The evaluator recomputes the evidence with SQL, so it needs Postgres and `DATABASE_URL` (see Run with Postgres). Without them it checks only the budget arithmetic.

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
| `ops` | `campaign-ops`: spend guard, job queue, flag review, monitoring and release gate, bandit, media watcher. Reads the outputs, writes only the `ops` schema |

## What changed since the first release

Four silent errors were found and fixed. Each fix is tied to a real case. [docs/IMPROVEMENTS.md](../docs/IMPROVEMENTS.md) has the details.

| Fix | Case that exposed it | Effect |
|---|---|---|
| Video checks read each frame's on-screen text | case_394, case_627 funded nothing although the footage shows the required step | Both fund an ad that meets the rule ($260 that sat unspent) |
| An exclusion must quote a restricting sentence and not a bare count of one | The reviewer read "can reserve only one" as two exclusions; case_477 funded nothing | 9 misread exclusions rejected in 5 cases; case_477 books the $116 block (18 projected orders) |
| Close comparisons need three phrasings to agree | case_572 funded the wrong ad at a 0.65 share | It funds ad_131, the walkthrough ad; WARN 2 to 0 |
| Unparsed sentences are read and doubtful ones are flagged | 297 sentences in 153 requests matched no parser | 14 flags in 9 requests; one of them found the case_477 error |

| Measure | First release | Now |
|---|---:|---:|
| Evaluator verdicts (PASS / WARN / FAIL) | 498 / 2 / 0 | 500 / 0 / 0 |
| Worked samples that match | 37 / 37 | 37 / 37 |
| Requests that fund nothing | 20 | 17 |
| Budget moved to the right ad | | $496 |
| Live run cost | $0.32 | $0.42 |

## Production layer

`campaign-ops` (crate `ops`) turns the batch agent into the base of a persistent one. It reads `output.csv` and the traces and writes only to an `ops` schema, so the submission does not change. [docs/PRODUCTION.md](../docs/PRODUCTION.md) has the commands and the limits.

| Part | What it brings, measured on the final run |
|---|---|
| `guard` | A person reviews 74 of 500 plans (15%, holding 19% of the spend) at a $150 threshold; a kill switch blocks all plans |
| `queue` | A new report affects at most 1 case, so a replan costs 0.2% of a full rerun; duplicate jobs are suppressed; up to 1,238 jobs/s with 8 workers |
| `flags` | 23 review rows from 13 cases instead of 500 trace files; resolved flags become regression cases |
| `monitor` | The release gate cuts 237 changed rows to the 4 plans that moved, in 14 ms; 10 health thresholds |
| `bandit` | Thompson sampling ends on the wrong ad in 0.89% of simulated runs against 7.30% for greedy after 20 rounds |
| `media` | A content-hash scan of 88 assets takes 21 to 68 ms and queues only changed files, which avoids a $0.063 rebuild |

## How the solution uses comparison results

- `ca-engine` (`ab.rs`) builds each completed A/B comparison visible at `as_of`. It pools the deliveries of each arm with the same evidence rules as the allocation pairs.
- For each comparison it records whether the arms were randomized and spent the same amount, what changed and what was held fixed, the winner on the primary metric, the outcome lift and whether the winner meets the secondary limit.
- A pending or unconfirmed arm settles nothing. The engine then reports no winner.
- The writer gets these figures in the fact pack, with the randomized and equal-spend flags. Each analyzed comparison in the output states each arm's spend, outcomes and metric, and names what the test varied and held fixed. Code checks every number against the pack. The evidence citation of a comparison says whether it was randomized.
- The comparisons drive the creative recommendations. For a confounded past test, the agent recommends a version that changes only the element the client asks about.
- Allocations come from each ad's own delivery evidence, not from a comparison's winner. A comparison never moves money by itself.
- When the request asks for or prices a new test, `assess_test` computes its cost and compares it with the funds left after the rollout. It also checks the recipients per arm, the delivery days and the result date against the deadline. The proposed test in the output carries `fits_budget` and `fits_deadline` from these checks.

## How the evaluator reviews decisions

`evaluate` reads `output.csv`, recomputes every fact from the dataset with direct SQL, and writes one verdict per scored case to `evaluation/evaluation.md`:

- Evidence: every cited record exists, belongs to the campaign and is dated on or before `as_of`. Every funded ad is in the campaign.
- Reasoning: each metric row is recomputed from the reports in force at `as_of`, with its state (confirmed, pending, unavailable). Each analyzed comparison must name recorded arms. A proposed test budget must equal the funds left.
- Decision:
  - The allocations and the unallocated budget reconcile to the budget.
  - Each funded pair is in an eligible case scope, within the scope cap, the ad limit in force and any full block quote, and has qualifying metrics.
  - The request's count requirement and dated shared caps hold.
- Warnings: a twin request that differs only by one fact must change the plan when that fact should change it. The case trace must hold every stage.

A finding in Evidence, Reasoning or Decision makes the case FAIL. A warning alone makes it WARN. A passing line states what each group confirmed, with counts.

With `--samples`, the evaluator compares each sample plan with the published worked plan instead: allocations, unallocated budget, metrics and comparisons. `adversarial_review.md` lets an LLM solve a sample of scored cases from the raw records and compares its plan with ours. Its disagreements are leads for review, not verdicts.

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
- Model calls use temperature 0 and a fixed seed. A live run can still word the rationales differently, and the decision model's confidence varies with phrasing. That can flip a creative check near the 0.85 threshold. The recordings remove this variance, so a replay is byte-identical.
- A live run from an empty cache costs about $0.42 at $0.10 per million input and $0.50 per million output tokens (gpt-6-luna, set in `MODEL_PRICES_JSON`). The media index cost $0.06 once, so the submission's total is $0.49. A replay costs nothing.
- A changed prompt or fact pack misses the recordings and calls the model again. Replay mode stops on a miss instead.
- The media index is built once. A plan run makes no vision calls.
- `code/evaluation/usage_report.md` lists the calls, tokens and estimated cost per model, and the one-time cost of the media index.

## More detail

- [docs/ARCHITECTURE.md](../docs/ARCHITECTURE.md): components, flows and the data model
- [docs/CODEBASE.md](../docs/CODEBASE.md): every folder and module boundary
- [docs/adr/](../docs/adr/): the decisions and their reasons
- [docs/TESTING.md](../docs/TESTING.md): the test plan and the spec-to-test map
