# ca-media

- Purpose: the SQLite media index (`code/media_index/media_index.sqlite`) and creative checks; the `build-media-index` binary.
- Public interface: `scan`, `plan::plan_frames`, `ffmpeg`, `vision::Describer`, `store::Store`, `build::build`; checks from task #14.
- Rules: The agent run reads the index only and sends no media to a model. Bump `PROMPT_VERSION` when a prompt changes. Keep table columns plain SQLite types so the seeder can copy them to Postgres.
- Test: `cargo test -p ca-media`
- Docs: [CODEBASE](../../../docs/CODEBASE.md), [ARCHITECTURE](../../../docs/ARCHITECTURE.md)
