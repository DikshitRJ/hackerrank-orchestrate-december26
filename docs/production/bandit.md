# Bandit: budget split from test results

## Problem it solves

The agent gives money to the pair with the best observed result. A pair is one ad in one scope. An observed result can be best by luck. The agent then never tests the other pairs, so it cannot correct the error.

## What it does

- It reads one trace file and the request budget.
- A pair is eligible when `meets_limit` is true and the outcomes are confirmed.
- It models outcomes per dollar as `Gamma(1 + outcomes, 1 + spend_usd)`.
- It draws 4000 samples. P(best) is the share of samples in which a pair has the highest rate.
- It keeps 80% of each planned amount. It splits the other 20% over the pairs outside the plan, by P(best).
- The total is never more than the planned spend or the budget. Amounts are whole dollars.
- The same seed gives the same result.
- It prints the result. It never writes `output.csv`.

It leaves the plan unchanged when the plan is a test, or the request has booking options, shared caps or a market cap.

## Commands

```text
campaign-ops bandit recommend --traces <dir> --requests <csv> --case <id> [--seed 7] [--samples 4000] [--explore 0.2]
campaign-ops bandit report    --traces <dir> --requests <csv> [--seed 7] [--rounds 20] [--reps 50]
```

In the next example the two ads have the same results. The plan gives all the money to one of them.

```text
$ campaign-ops bandit recommend --traces code/traces --requests dataset/marketing_requests.csv --case case_101
case_101: budget 135 USD
ad	scope	outcomes	spend_usd	per_100_usd	p_best	plan_usd	recommended_usd
ad_102	scope_1113	161	709.17	22.70	0.483	0	27
ad_101	scope_1113	161	709.17	22.70	0.517	135	108
total plan 135 USD, recommended 135 USD
```

## Numbers

Measured on the 500 traces of the scored run, with seed 7.

```text
$ campaign-ops bandit report --traces code/traces --requests dataset/marketing_requests.csv
seed 7, samples 4000, explore 0.2
cases: 500
cases with at least 2 eligible pairs: 427
of these, the plan funds an eligible pair: 412
greedy pick has P(best) below 0.8: 105
funded cases left unchanged by a request rule: 36
cases where the recommendation moves money: 248
money moved: 6699 of 53631 planned USD
simulation: 20 rounds, 50 repetitions per case, 427 cases
policy	outcomes per repetition	share of best possible	runs ending on a wrong pair
greedy	248504	97.85%	7.30%
thompson	247492	97.45%	0.89%
```

- 427 of 500 cases have at least two eligible pairs.
- In 105 of the 412 cases where the plan funds an eligible pair, the pick has P(best) below 0.8. That is one case in four with an uncertain winner.

### Simulation

The true rate of each pair is its observed rate. Each pair first gets one probe of `budget / pairs` dollars, with Poisson outcomes. Then each round puts the whole budget on one pair. Greedy takes the best observed rate. Thompson sampling takes the best posterior draw. A run is wrong when the best observed pair at the end is not the true best.

| Rounds | Greedy outcomes | Thompson outcomes | Greedy wrong | Thompson wrong |
|---|---|---|---|---|
| 5 | 61474 | 60154 | 8.97% | 5.46% |
| 20 | 248504 | 247492 | 7.30% | 0.89% |
| 60 | 747797 | 752963 | 7.00% | 0.13% |
| 100 | 1247450 | 1259969 | 6.95% | 0.05% |

The command for the other rows is `campaign-ops bandit report --traces code/traces --requests dataset/marketing_requests.csv --rounds <n>`.

- Thompson sampling finds the true best pair far more often. After 20 rounds, greedy is wrong in 7.30% of runs and Thompson sampling in 0.89%.
- Greedy stays wrong. It is still wrong in 6.95% of runs after 100 rounds.
- Exploration has a cost. At 20 rounds Thompson sampling gets 0.4% fewer outcomes than greedy. At 100 rounds it gets 1.0% more.

## Limits

- The simulation tests plain Thompson sampling. It does not test the 80/20 split of `recommend`.
- The true rates of the simulation are the observed rates. Real rates can change over time.
- The model counts outcomes only. It ignores the value of each outcome and the secondary metric value.
- It applies ad limits from the trace. It does not apply cohort bounds or minimum outcome counts.
- It moves money to a weak pair when that pair is the only one outside the plan. In case_106 the other pair gets $30 with P(best) 0.003.
- It does not call `guard`. A person or a job must send a proposed shift through `guard` before booking.
