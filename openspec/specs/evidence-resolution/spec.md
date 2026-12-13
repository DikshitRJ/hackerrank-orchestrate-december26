# evidence-resolution Specification

## Purpose
Decide which reports and limits count for each ad and scope at the cutoff, and compute the primary and secondary metrics with their status.

## Requirements

### Requirement: Use only eligible client scopes
Metrics and allocations SHALL use only the case's scopes with `eligible = 1`. Ineligible scopes, peer scopes and other cases' scopes SHALL appear only as cited context.

#### Scenario: Ineligible audience with more outcomes
- **WHEN** an ineligible scope reports more qualifying outcomes than any eligible scope
- **THEN** that scope gets no allocation and no decision metric row

### Requirement: Choose the authoritative outcome count
For each delivery the engine SHALL use the visible outcome report for the request's success event with the highest precedence: a signed review or final pilot result over a cumulative snapshot, then the latest `reported_on`. Funnel rows, planning-deck rows and dashboard placeholders SHALL never count as outcomes.

#### Scenario: Signed review replaces a snapshot
- **WHEN** a delivery has a snapshot of 88 and a later visible signed review of 48
- **THEN** the engine uses 48

#### Scenario: Planning deck credit
- **WHEN** a funnel row labelled as planning-deck credit assigns outcomes to a different ad
- **THEN** the engine ignores it and credits outcomes to the ad that served the delivery

### Requirement: Report metric status
Each metric SHALL carry a status: `confirmed` when settled by the cutoff, `pending` when the latest visible report has no count and a later settle date, `unavailable` when no visible report exists or the denominator is zero, `partial_window` when the definition covers part of the window, and `projected` for forecasts.

#### Scenario: Pending secondary review
- **WHEN** the latest visible secondary report has a NULL numerator and a settle date after the cutoff
- **THEN** the secondary status is `pending`, `meets_limit` is null, and the pair cannot be funded

### Requirement: Check the secondary limit
The engine SHALL compute the secondary rate as numerator over denominator in percent and compare it with the request's operator and limit, counting a value equal to the limit as a pass.

#### Scenario: Rate exactly at a floor
- **WHEN** the operator is `>=`, the limit is 94 and the rate is 47 of 50
- **THEN** `meets_limit` is true

### Requirement: Apply the limit in force
For each ad and scope, the engine SHALL apply the ad limit with the latest effective date among limits both reported and effective by the cutoff. Limits that take effect after the cutoff SHALL not cap today's plan and SHALL be cited when the question asks what would change.

#### Scenario: Next-cycle release after the cutoff
- **WHEN** a $0 limit is in force on the cutoff and a $125 release takes effect two days later
- **THEN** the pair's cap today is $0

### Requirement: Compute primary metrics
The engine SHALL compute cost per outcome as spend over outcomes, net value as outcomes times the unit value minus spend, and confirmed outcomes as the count, rounded to two decimals in the output. A zero outcome count SHALL make cost per outcome `unavailable`. A primary value whose status is `pending` or `unavailable` SHALL be null.

#### Scenario: Half-even rounding
- **WHEN** a cost per outcome is exactly 82 / 16 = 5.125
- **THEN** the output value is 5.12, rounding exact halves to the even digit as the samples do

#### Scenario: Net value from request terms
- **WHEN** a delivery has 16 retained orders, $73 spend and a $26 order value
- **THEN** its net value is 343

#### Scenario: Pending primary count
- **WHEN** the latest visible outcome report has a NULL count
- **THEN** the primary value is null with status `pending`

### Requirement: Resolve the unit value for net value
For net value, the unit value SHALL be `outcome_value_usd` when set. Otherwise it SHALL be the signed contribution per outcome in force at the cutoff, from the ad limit notes or the question, minus `incentive_cost_usd` when set.

#### Scenario: Signed contribution with an incentive
- **WHEN** `outcome_value_usd` is empty, the signed contribution in force for an ad is $9.00 and the incentive is $1.50
- **THEN** each outcome is worth $7.50 for that ad

#### Scenario: Contribution revised after the cutoff
- **WHEN** a revised contribution term is published after the cutoff
- **THEN** the engine uses the earlier term and cites the revision as context

### Requirement: Apply every secondary check
When a request states more than one secondary check, the engine SHALL evaluate each check on its own metric and fund a pair only when all checks pass. The output SHALL report the request's named secondary metric and cite the other checks in the evidence and rationale.

#### Scenario: Two safety checks
- **WHEN** a request requires a first-attempt share of at least 94% and zero live-mode misroutes
- **THEN** an ad at 95% with one misroute is not funded

### Requirement: Bound an unresolved cohort
When the request defines a fixed cohort with unresolved items and a maximum effect per item, the engine SHALL compute the best-case and worst-case rates and decide on the worst case when the request asks for it, even if the report is pending.

#### Scenario: Worst case still passes
- **WHEN** 98 of 100 checkouts are adjudicated with 0 misroutes, 2 are unresolved and the limit is at most 2%
- **THEN** the worst-case rate is 2% and the pair can be funded today

### Requirement: Combine deliveries of one ad and scope
When several deliveries share an ad and a scope, the engine SHALL sum spend and settled outcomes across them only when their reports use the same event and measurement definition and no note warns of duplicate entries. Otherwise it SHALL use the delivery the request names, or the latest settled one.

#### Scenario: Deduplicated roster
- **WHEN** two deliveries of one ad in one scope report on a deduplicated post-flight roster
- **THEN** the metric row uses the summed spend and outcomes and cites both deliveries

### Requirement: Apply remaining capacity
An ad limit with `remaining_capacity` SHALL cap the outcomes still bookable: a capacity of 0 SHALL block the pair, and a positive capacity SHALL cap spend at capacity times the pair's cost per outcome when that is below `max_spend_usd`.

#### Scenario: Capacity above the spend cap
- **WHEN** a limit sets $55 and capacity 12 for an ad at $9 per outcome
- **THEN** the cap stays $55
