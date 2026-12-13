# creative-analysis Specification

## Purpose
Ground creative decisions, completed A/B findings and proposed tests in the actual copy, images, video frames and segment metrics.

## Requirements

### Requirement: Index every media asset once
The media indexer SHALL describe every image and video in `dataset/media` with local gemma4: objects, colours, on-screen text with its position, people and setting, plus video frames at every second and segment boundary. It SHALL store them in the SQLite file `code/media_index/media_index.sqlite`, keyed by media path and file hash, and shipped with the code.

#### Scenario: Unchanged asset is skipped
- **WHEN** the indexer runs again and an asset's hash, model and prompt version are unchanged
- **THEN** it makes no model call for that asset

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
A proposed test SHALL name its arms, what varies, what stays fixed and a decision rule on both metrics. With prices it SHALL add `estimated_cost_usd`, `available_for_test_usd` and `fits_budget`. With a result date it SHALL add `fits_deadline`. When sample size, delivery rate or roster size limits the test, it SHALL state the per-arm sample size and the days needed.

#### Scenario: Test does not fit
- **WHEN** two $25 arms need $50 and $30 remains after rollout
- **THEN** `fits_budget` is false and the rationale states the $20 shortfall

### Requirement: Use video segment metrics
When a case has segment metrics, the agent SHALL compute CTA clicks per 100 playbacks and retention per segment and cite the segment bounds as timestamps from the start of the original video.

#### Scenario: Strong later segment
- **WHEN** the 4.0 to 7.8 second segment has the highest CTA rate
- **THEN** the creative recommendation cites `00:04–00:07.8` and its segment report ID

#### Scenario: Timing from delivery rate
- **WHEN** each arm needs 40 outcomes at 8 per day plus 2 review days and results are due in 5 days
- **THEN** the test needs 7 days and `fits_deadline` is false

### Requirement: Check the media as served
Creative checks SHALL use the asset as served, including any signed crop. For a crop, the agent SHALL check only the visible region and SHALL not credit details outside it.

#### Scenario: Signed crop hides an address
- **WHEN** a signed crop shows the top 76% of an image and the wrong store address sits in the bottom 24%
- **THEN** the cropped asset passes the address rule and the uncropped asset fails it

### Requirement: Recommend new creative explicitly
A creative recommendation for creative that does not exist yet SHALL use `ad_variant_id: null` and name the existing ad or asset it starts from.

#### Scenario: New opening scene
- **WHEN** the plan proposes a new cut that no ad uses yet
- **THEN** the recommendation has `ad_variant_id` null and its reason names the source asset
