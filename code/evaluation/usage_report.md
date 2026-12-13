# Token usage and cost

Run of `campaign-agent` that produced `output.csv`: 500 requests, mode `live`.

## Agent run

| Provider | Model | Calls | From cache | Input tokens | Output tokens | Total tokens | Est. cost (USD) |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| openai | gpt-6-luna | 92 | 92 | 65671 | 0 | 65671 | 0.0066 |
| openai-compatible | gpt-6-luna | 560 | 558 | 3453805 | 106556 | 3560361 | 0.3987 |
| **Total** | | 652 | 650 | 3519476 | 106556 | 3626032 | 0.4052 |

| Per request | Value |
| --- | ---: |
| Model calls | 1.30 |
| Input tokens | 7039.0 |
| Output tokens | 213.1 |
| Total tokens | 7252.1 |
| Est. cost (USD) | 0.000810 |

### Calls by purpose

| Purpose | Calls | Input tokens | Output tokens |
| --- | ---: | ---: | ---: |
| constraints | 51 | 88396 | 3266 |
| narrative | 509 | 3365409 | 103290 |
| requirement_check | 82 | 56730 | 0 |
| requirement_compare | 10 | 8941 | 0 |

## Media index build (one time, cached by file hash)

The agent reads the stored descriptions; a run makes no vision calls.

| Provider | Model | Calls | From cache | Input tokens | Output tokens | Total tokens | Est. cost (USD) |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| openai-compatible | gpt-6-luna | 373 | 0 | 236363 | 78732 | 315095 | 0.0630 |
| **Total** | | 373 | 0 | 236363 | 78732 | 315095 | 0.0630 |

## Total cost of the submission

The submitted `output.csv` needs the agent run and the media index it reads, so both count.

| Part | Calls | Input tokens | Output tokens | Est. cost (USD) | Per request (USD) |
| --- | ---: | ---: | ---: | ---: | ---: |
| Agent run | 652 | 3519476 | 106556 | 0.4052 | 0.000810 |
| Media index build (one time) | 373 | 236363 | 78732 | 0.0630 | 0.000126 |
| **Total** | 1025 | 3755839 | 185288 | 0.4682 | 0.000936 |

## Notes

- Prices used (USD per million tokens): gpt-6-luna: $0.1/M input, $0.5/M output.
- Calls served from the response cache are counted with the tokens of the recorded call; they cost nothing again.
- The decision model (OpenAI Decisions API or Laya) reports input tokens only, so its output tokens are 0.
- SQL check against `run.model_calls` for run 17: 652 calls, 3519476 input and 106556 output tokens. The totals match.
