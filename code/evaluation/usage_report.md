# Token usage and cost

Run of `campaign-agent` that produced `output.csv`: 500 requests, mode `live`.

## Agent run

| Provider | Model | Calls | From cache | Input tokens | Output tokens | Total tokens | Est. cost (USD) |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| openai | gpt-6-luna | 91 | 91 | 49190 | 0 | 49190 | 0.0049 |
| openai-compatible | gpt-6-luna | 558 | 558 | 2638306 | 105995 | 2744301 | 0.3168 |
| **Total** | | 649 | 649 | 2687496 | 105995 | 2793491 | 0.3217 |

| Per request | Value |
| --- | ---: |
| Model calls | 1.30 |
| Input tokens | 5375.0 |
| Output tokens | 212.0 |
| Total tokens | 5587.0 |
| Est. cost (USD) | 0.000643 |

### Calls by purpose

| Purpose | Calls | Input tokens | Output tokens |
| --- | ---: | ---: | ---: |
| constraints | 51 | 59151 | 3006 |
| narrative | 507 | 2579155 | 102989 |
| requirement_check | 82 | 41155 | 0 |
| requirement_compare | 9 | 8035 | 0 |

## Media index build (one time, cached by file hash)

The agent reads the stored descriptions; a run makes no vision calls.

| Provider | Model | Calls | From cache | Input tokens | Output tokens | Total tokens | Est. cost (USD) |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| openai-compatible | gpt-6-luna | 373 | 0 | 236363 | 78732 | 315095 | 0.0630 |
| **Total** | | 373 | 0 | 236363 | 78732 | 315095 | 0.0630 |

## Notes

- Prices used (USD per million tokens): gpt-6-luna: $0.1/M input, $0.5/M output.
- Calls served from the response cache are counted with the tokens of the recorded call; they cost nothing again.
- Every call of this run came from the recordings of earlier live runs, so it made no new paid call. The tokens and costs above are those of the recorded calls: what the same run costs from an empty cache.
- The decision model (OpenAI Decisions API or Laya) reports input tokens only, so its output tokens are 0.
- SQL check against `run.model_calls` for run 13: 649 calls, 2687496 input and 105995 output tokens. The totals match.
