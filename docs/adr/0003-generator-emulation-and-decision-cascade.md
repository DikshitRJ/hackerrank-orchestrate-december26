# 0003. Rule emulation with a rules, Laya, LLM cascade

Date: 2026-12-13

## Status

Accepted

## Context

A greedy rule reproduces all 37 sample plans and all 270 sample metric rows. The scored set adds text constraints that rules may not cover. LLM tokens cost money and add variance.

## Decision

- Code computes every number and every allocation.
- Text items go to rules first, then to the Laya decision model, then to the LLM when Laya confidence is low.
- The LLM changes plans only through `propose_constraint` and `exclude_pair`. The engine validates each proposal.
- Narrative text comes from a fact pack and passes number, ID and sub-question validators, with template fallback.
- Values round half-even to 2 decimals, like the samples.

## Consequences

- High fidelity where the rules are known. Most cases need no LLM call.
- Unknown phrasings depend on the unconsumed-fact check to reach the LLM.
- Self-checks replace gold labels: sample gate, pair check, independent evaluator, adversarial review.
