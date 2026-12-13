# request-constraints Specification

## Purpose
Turn the free text in each request and in ad limit notes into typed constraints and questions that the deterministic engine can apply.

## Requirements

### Requirement: Extract typed constraints
The agent SHALL extract typed constraints from the question and limit notes: shared caps with dates, block quotes, contribution and incentive terms, minimum counts, extra secondary checks, cohort bounds, test prices, setup fees, slot options, result dates, held-fixed lists, creative and crop rules, language rules, reference deliveries and asked figures.

#### Scenario: Test pricing in the question
- **WHEN** the question says a useful comparison needs $25 of media per arm plus a one-time $10 setup fee
- **THEN** the constraints hold a per-arm price of 25 and a setup fee of 10

### Requirement: Decide with a three-tier cascade
Each classification SHALL be decided by exact rules first, then by the Laya decision model when rules do not match, and by the LLM only when Laya's confidence is below its calibrated threshold. The trace SHALL record the tier, the answer and the confidence.

#### Scenario: Unfamiliar limit wording
- **WHEN** no rule matches a limit note and Laya classifies it with confidence above the threshold
- **THEN** the engine uses Laya's class and makes no LLM call

#### Scenario: Low Laya confidence
- **WHEN** Laya's confidence is below the threshold
- **THEN** the LLM resolves the item through the `propose_constraint` tool and the engine validates the result

### Requirement: Flag unconsumed facts
After extraction, every dollar amount, percentage, date, ad ID and delivery ID in the question SHALL be bound to a constraint or marked as context. Any unbound fact SHALL send the request to the LLM extractor.

#### Scenario: New sentence pattern
- **WHEN** a question contains a dollar amount that no rule binds
- **THEN** the request goes to the LLM extractor and the trace records the unbound fact

### Requirement: Keep model choices bounded
The LLM SHALL change a plan only through tools that edit constraints or exclude pairs. The engine SHALL reject a proposed constraint that cites a missing record or contradicts visible evidence.

#### Scenario: LLM proposes an amount
- **WHEN** the LLM output contains an allocation amount outside the tool interface
- **THEN** the engine ignores it and allocations still come from the solver

### Requirement: Check reference deliveries for comparability
For each delivery named in a question, the agent SHALL compare its goal, audience, market, outcome definition and measurement window with the case and use it as a benchmark only when all match. Otherwise the plan SHALL cite it and say why it is not comparable.

#### Scenario: Peer delivery with another outcome definition
- **WHEN** a question cites a stronger past delivery that counted installs instead of paid orders
- **THEN** it does not change the allocation and the rationale names the definition mismatch

### Requirement: Check copy language against the audience
When a scope or request names an audience language, the agent SHALL check the ad copy and on-screen text language and exclude ads that do not match.

#### Scenario: Spanish audience
- **WHEN** a scope targets Spanish speakers and an ad's copy is English only
- **THEN** that ad is not funded in that scope
