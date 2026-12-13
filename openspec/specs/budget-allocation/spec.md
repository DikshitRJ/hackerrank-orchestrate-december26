# budget-allocation Specification

## Purpose
Turn resolved metrics and request constraints into rollout allocations and an unallocated amount that reconcile exactly to the request budget.

## Requirements

### Requirement: Fund only qualifying pairs
An ad and scope pair SHALL receive money only when its primary metric is confirmed, its secondary metric is confirmed and meets the limit, its creative passes every requirement in force, and it meets any minimum outcome count in the request.

#### Scenario: Minimum outcomes for an unproven option
- **WHEN** the request requires 9 confirmed outcomes and the cheaper ad's count is still pending
- **THEN** the proven ad with 11 outcomes is funded instead

### Requirement: Allocate greedily by efficiency
In the default mode the solver SHALL rank qualifying pairs by the objective (lowest cost per outcome, highest net value per dollar, or most outcomes per dollar), break ties by ad ID then scope ID, and give each pair the smallest of its limit in force, its scope room, any shared cap room and the budget left.

#### Scenario: Ad limit leaves scope room
- **WHEN** the best pair in a $75 scope is capped at $30 by an ad limit
- **THEN** the next qualifying pair in that scope can take up to the remaining $45

#### Scenario: Sample allocations
- **WHEN** the agent runs on the 37 sample requests
- **THEN** every allocation set matches `sample_output.csv` exactly

### Requirement: Support indivisible blocks
When the request offers signed blocks or full-budget alternatives, the solver SHALL book at most one complete block at its signed price, project outcomes as the floor of price over historical spend times historical outcomes, and leave the budget unallocated when no block qualifies or no block has positive net value under net-value terms.

#### Scenario: Two signed block quotes
- **WHEN** blocks of $131 and $62 project 15 and 9 households and both pass the secondary limit
- **THEN** the plan books only the $131 block and leaves the rest unallocated

### Requirement: Respect shared caps
When the request states a shared cap across ads, the solver SHALL apply the latest cap effective by the cutoff to the sum of those ads' allocations.

#### Scenario: Shared cap revised downward
- **WHEN** a shared cap was $133 and a later revision effective before the cutoff sets $110
- **THEN** the covered ads receive at most $110 together

### Requirement: Reconcile to the budget
The sum of allocations plus `unallocated_budget_usd` SHALL equal the request budget, every amount SHALL be non-negative, and the unallocated amount SHALL come from rollout allocations alone.

#### Scenario: No qualifying pair
- **WHEN** no pair qualifies
- **THEN** `allocations_json` is `[]` and the whole budget is unallocated
