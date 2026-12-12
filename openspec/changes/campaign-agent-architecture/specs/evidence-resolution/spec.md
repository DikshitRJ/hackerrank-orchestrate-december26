## Purpose

Decide which reports and limits count for each ad and scope at the cutoff, and compute the primary and secondary metrics with their status.

## ADDED Requirements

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
The engine SHALL compute cost per outcome as spend over outcomes, net value as outcomes times the unit value minus spend, and confirmed outcomes as the count, rounded to two decimals in the output. A zero outcome count SHALL make cost per outcome `unavailable`.

#### Scenario: Half-even rounding
- **WHEN** a cost per outcome is exactly 82 / 16 = 5.125
- **THEN** the output value is 5.12, rounding exact halves to the even digit as the samples do

#### Scenario: Net value from request terms
- **WHEN** a delivery has 16 retained orders, $73 spend and a $26 order value
- **THEN** its net value is 343
