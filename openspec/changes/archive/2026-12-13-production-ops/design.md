# Design

- `ca-ops` reads the agent's outputs (`output.csv`, `code/traces/*.json`) and the dataset. It does not import the engine, so it cannot change a plan.
- Each capability is one module with one SQL file in `migrations/`. `db::migrate` runs every file with `CREATE ... IF NOT EXISTS`, so the order of modules does not matter.
- `campaign-ops <group> <command>` dispatches to `<module>::cli(args)`.
- The queue uses `FOR UPDATE SKIP LOCKED`, so several workers can run. Jobs have an idempotency key.
- The bandit only recommends. Any shift it proposes goes through `guard` like any other plan.
