# ca-decide

- Purpose: systemone wire types and the Laya client.
- Public interface: `Request`, `Question`, `Response`, `Answer`, `MAX_QUESTIONS`; client from task #11.
- Rules: At most 64 questions per call. Prefer `choice` over `noul` (yes/no answers lean low).
- Test: `cargo test -p ca-decide`
- Docs: [CODEBASE](../../../docs/CODEBASE.md), [ARCHITECTURE](../../../docs/ARCHITECTURE.md)
