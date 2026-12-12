# 0002. Rust workspace with rig for model access

Date: 2026-12-13

## Status

Accepted

## Context

The user chose Rust and rig-core. The LLM must be any OpenAI-compatible API, local (Ollama) or cloud. The run must be repeatable.

## Decision

- One Cargo workspace in `code/` with ten crates, one concern each.
- `rig` 0.47.2 (latest stable). Clients use the Chat Completions route with a custom base URL.
- Pinned toolchain 1.99.0. `sqlx` 0.9 for Postgres, `rusqlite` 0.43 for SQLite (both need `libsqlite3-sys` below 0.41).

## Consequences

- Strong types for the output contract and the engine.
- Longer first builds. CI caches the target folder.
- rig 0.48 is a release candidate. An upgrade needs a new ADR.
