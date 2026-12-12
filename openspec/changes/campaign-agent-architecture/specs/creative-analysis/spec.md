## Purpose

Ground creative decisions, completed A/B findings and proposed tests in the actual copy, images, video frames and segment metrics.

## ADDED Requirements

### Requirement: Index every media asset once
The media indexer SHALL describe every image and video in `dataset/media` with local gemma4: visible objects, colours, on-screen text, people and setting, plus timed descriptions for videos at each segment boundary and every second. Results SHALL be cached by file hash and shipped with the code.

#### Scenario: Cached media
- **WHEN** the agent runs after indexing
- **THEN** it reads media facts from the cache and sends no media to any model

### Requirement: Check creative requirements
For each creative requirement in a limit note or question, the agent SHALL ask a targeted visual question for each candidate asset at the relevant frames, record the answer and its evidence, and exclude assets that fail.

#### Scenario: SKU colour rule
- **WHEN** a placement requires the white shoe with a contrasting Swoosh
- **THEN** the all-black shoe ad is excluded and the white shoe ad is cited with its image detail

### Requirement: Analyze completed comparisons
For each visible completed A/B test the agent SHALL report both arms with spend, qualifying outcomes, primary and secondary results and pending items, pool multi-delivery arms when evidence supports it, and derive what varied from the arm ads' copy, CTA and media. It SHALL credit a single element only when that element is the only difference.

#### Scenario: Two elements changed
- **WHEN** the arms differ in both flavor and cup count
- **THEN** the finding credits the full ad, not the cup count, and proposes a test that isolates cup count

### Requirement: Propose testable follow-ups
A proposed test SHALL name its arms, what varies, what stays fixed and a decision rule on both metrics. When the request gives prices it SHALL include `estimated_cost_usd`, `available_for_test_usd` and `fits_budget`, and when it gives a result date it SHALL include `fits_deadline` from delivery and reporting time.

#### Scenario: Test does not fit
- **WHEN** two $25 arms need $50 and $30 remains after rollout
- **THEN** `fits_budget` is false and the rationale states the $20 shortfall

### Requirement: Use video segment metrics
When a case has segment metrics, the agent SHALL compute CTA clicks per 100 playbacks and retention per segment and cite the segment bounds as timestamps from the start of the original video.

#### Scenario: Strong later segment
- **WHEN** the 4.0 to 7.8 second segment has the highest CTA rate
- **THEN** the creative recommendation cites `00:04–00:07.8` and its segment report ID
