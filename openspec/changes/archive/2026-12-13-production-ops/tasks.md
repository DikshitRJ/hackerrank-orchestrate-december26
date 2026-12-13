## 1. Scaffold
<!-- gh-tracking:#71 -->

- [ ] 1.1 [build] ca-ops crate, ops schema runner, campaign-ops dispatch and module stubs (importance: 2) <!-- gh:#63 -->

## 2. Capabilities

- [x] 2.1 [feat] guard: spend policy, approval queue, dry run and kill switch (importance: 5) (depends: 1.1) <!-- gh:#64 -->
- [x] 2.2 [feat] queue: durable jobs with retries, idempotency and report-triggered replans (importance: 4) (depends: 1.1) <!-- gh:#65 -->
- [x] 2.3 [feat] flags: import trace flags into a review queue; resolved flags join the golden set (importance: 4) (depends: 1.1) <!-- gh:#66 -->
- [x] 2.4 [feat] monitor: run metrics, thresholds and a plan-diff release gate (importance: 4) (depends: 1.1) <!-- gh:#67 -->
- [x] 2.5 [feat] bandit: Thompson-sampling budget recommendation under guard limits (importance: 3) (depends: 1.1) <!-- gh:#68 -->
- [x] 2.6 [feat] media: content-hash watcher that queues new assets, optional OCR and speech-to-text (importance: 3) (depends: 1.1) <!-- gh:#69 -->

## 3. Documentation

- [x] 3.1 [docs] docs/PRODUCTION.md, ADR 0005 and links (importance: 2) (depends: 2.1, 2.2, 2.3, 2.4, 2.5, 2.6) <!-- gh:#70 -->
