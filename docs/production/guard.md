# Spend guard

## Problem it solves

The agent writes a plan that spends real money. Without a guard, a booker takes every plan as it is.
No person sees a large plan first, and no single switch stops the spend.

## What it does

The guard reads each plan and the budget of its case. It gives one verdict for each plan.

- Blocked: the kill switch is on.
- Blocked: an amount is negative or is not a number.
- Blocked: the total is above the budget.
- Blocked: one ad gets more than `max_share_per_ad` of the budget. The guard adds all scopes of the ad.
- Pending: the total is above `approval_threshold_usd`.
- Bookable: all other plans.

The table `ops.approvals` holds the verdicts. A case has at most one open row.
A person approves or rejects a pending row. A new check of the same plan keeps that decision.

The default policy is:

```json
{"max_share_per_ad": 1.0, "approval_threshold_usd": 150}
```

The kill switch is on when `OPS_KILL_SWITCH=1`, or when the file in `OPS_KILL_SWITCH_FILE` exists.
While it is on, `check` blocks every plan and `approve` fails.

## Commands

`check`, `list`, `approve` and `reject` use `DATABASE_URL`. A dry run needs no database and writes nothing.

```sh
campaign-ops guard check --output output.csv --requests dataset/marketing_requests.csv --dry-run
campaign-ops guard check --output output.csv --requests dataset/marketing_requests.csv --policy policy.json
campaign-ops guard list --status pending
campaign-ops guard approve 12 --by ana
campaign-ops guard reject 13 --by ana --reason "wait for the next report"
```

## Numbers

The input is the final `output.csv` with 500 plans. The policy files set only the threshold.

```sh
for t in 100 125 150; do
  echo "{\"approval_threshold_usd\": $t}" > p$t.json
  campaign-ops guard check --output output.csv --requests dataset/marketing_requests.csv \
    --policy p$t.json --dry-run
done
OPS_KILL_SWITCH=1 campaign-ops guard check --output output.csv \
  --requests dataset/marketing_requests.csv --dry-run
```

```text
== threshold 100
plans 500: bookable 91, needs approval 409, blocked 0
spend $61322.00 of budgets $70136.00; held for approval $55732.00
budget use: full 342, part 141, none 17
dry run: nothing written
== threshold 125
plans 500: bookable 227, needs approval 273, blocked 0
spend $61322.00 of budgets $70136.00; held for approval $39482.00
budget use: full 342, part 141, none 17
dry run: nothing written
== threshold 150
plans 500: bookable 426, needs approval 74, blocked 0
spend $61322.00 of budgets $70136.00; held for approval $11668.00
budget use: full 342, part 141, none 17
dry run: nothing written
== kill switch
plans 500: bookable 0, needs approval 0, blocked 500
spend $61322.00 of budgets $70136.00; held for approval $0.00
budget use: full 342, part 141, none 17
blocked: 500 x kill switch
dry run: nothing written
```

| Threshold | Plans a person reads | Spend held | Share of all spend |
|---|---|---|---|
| $100 | 409 | $55,732 | 91% |
| $125 | 273 | $39,482 | 64% |
| $150 | 74 | $11,668 | 19% |

At the default of $150, a person reads 74 of 500 plans (15%). Those plans hold 19% of the spend.
The guard blocks none of the final plans. The kill switch blocks all 500.

Totals of the 500 plans:

| Total | Plans |
|---|---|
| $0 | 17 |
| above $0, up to $100 | 74 |
| above $100, up to $125 | 136 |
| above $125, up to $150 | 199 |
| above $150 (largest $171) | 74 |

The plans spend $61,322 of $70,136 (87%). 342 plans use the full budget, 141 use a part, and 17 use none.

## Limits

- The guard does not book. The booker must take only `bookable` and `approved` rows.
- The kill switch acts when a command runs. It does not change an `approved` row. A new check adds a `blocked` row for that case.
- The default per-ad limit is 1.0, because 330 of the 500 final plans give one ad more than 90% of the budget. Set a lower value in a policy file.
- The guard checks each plan alone. It has no limit for a client, a campaign or a day.
- The names in `--by` are not authenticated.
