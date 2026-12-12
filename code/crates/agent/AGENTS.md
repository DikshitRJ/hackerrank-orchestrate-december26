# ca-agent

- Purpose: rig clients and tools, narrative writer, validators, the `campaign-agent` binary.
- Public interface: `llm::client`; run loop from task #19.
- Rules: The LLM never writes numbers. Proposals go through `propose_constraint` and `exclude_pair` only.
- Test: `cargo test -p ca-agent`
- Docs: [CODEBASE](../../../docs/CODEBASE.md), [ARCHITECTURE](../../../docs/ARCHITECTURE.md)
