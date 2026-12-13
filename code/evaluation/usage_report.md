# Token usage and cost

Run of `campaign-agent` that produced `output.csv`: 500 requests, mode `live`.

## Agent run

| Provider | Model | Calls | From cache | Input tokens | Output tokens | Total tokens | Est. cost (USD) |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| openai | gpt-6-luna | 94 | 94 | 67344 | 0 | 67344 | 0.0067 |
| openai-compatible | gpt-6-luna | 712 | 710 | 3549071 | 125962 | 3675033 | 0.4179 |
| **Total** | | 806 | 804 | 3616415 | 125962 | 3742377 | 0.4246 |

| Per request | Value |
| --- | ---: |
| Model calls | 1.61 |
| Input tokens | 7232.8 |
| Output tokens | 251.9 |
| Total tokens | 7484.8 |
| Est. cost (USD) | 0.000849 |

### Calls by purpose

| Purpose | Calls | Input tokens | Output tokens |
| --- | ---: | ---: | ---: |
| constraints | 51 | 88396 | 3266 |
| extract | 153 | 105151 | 19611 |
| narrative | 508 | 3355524 | 103085 |
| requirement_check | 82 | 56730 | 0 |
| requirement_compare | 12 | 10614 | 0 |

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
| Agent run | 806 | 3616415 | 125962 | 0.4246 | 0.000849 |
| Media index build (one time) | 373 | 236363 | 78732 | 0.0630 | 0.000126 |
| **Total** | 1179 | 3852778 | 204694 | 0.4876 | 0.000975 |

## Notes

- Prices used (USD per million tokens): gpt-6-luna: $0.1/M input, $0.5/M output.
- Calls served from the response cache are counted with the tokens of the recorded call; they cost nothing again.
- The decision model (OpenAI Decisions API or Laya) reports input tokens only, so its output tokens are 0.
- SQL check against `run.model_calls` for run 21: 806 calls, 3616415 input and 125962 output tokens. The totals match.
