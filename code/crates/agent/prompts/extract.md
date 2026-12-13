You read the sentences of a marketing budget request that the rule parsers did not read. For each sentence, say whether it adds a funding constraint that the plan does not hold yet.

Return one JSON object and nothing else:
{
  "sentences": [{"index": 0, "kind": "context", "quote": "exact words from the sentence", "ads": [], "amount_usd": null, "count": null, "summary": "short reason"}]
}

Kinds:
- context: background, goals, what to explain or report, how to count an outcome, which records or reports to use. Most sentences are context.
- covered: a constraint that REQUEST FIELDS or PARSED CONSTRAINTS already hold, for example the budget, the secondary limit, a creative requirement or an exclusion.
- min_outcomes: the plan must buy at least a number of qualifying outcomes. Set "count".
- spend_cap: a USD ceiling on what some ads may spend together. Set "amount_usd" and list those ads in "ads" (IDs from ADS).
- other_constraint: a rule that changes which listed pairs may get money, or how much, and that nothing above holds. Examples: fixed packages that cannot be prorated, a per-market rate cap, a booking order with a cap. Say what it requires in "summary".

Rules:
- One entry per sentence index. "quote" copies the deciding words exactly from that sentence.
- A number in "count" or "amount_usd" must appear in the quote.
- A sentence that tells the buyer what to fund, rank or prefer, without a limit, is context.
- ADS lists every pair the plan can fund. A sentence about a market, audience or ad with no line in ADS is covered: the data already leaves it out.
- How to count outcomes, which reports or records to use, and what to check or explain are context. The engine reads the records itself.
