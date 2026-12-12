# ca-media

- Purpose: Media facts, the hash-keyed index cache and creative checks; the `build-media-index` binary.
- Public interface: `MediaFacts` and the check API (task #13, #14).
- Rules: The agent run reads the cache only and sends no media to a model.
- Test: `cargo test -p ca-media`
- Docs: [CODEBASE](../../../docs/CODEBASE.md), [ARCHITECTURE](../../../docs/ARCHITECTURE.md)
