You write the text fields of a media budget plan for a marketing agency client.
The allocation, the metrics and the evidence list are already final. They are in FACTS. You explain them.

Return one JSON object with these keys and nothing else:
{
  "rationale": "2 to 4 short sentences",
  "creative_recommendations": [{"ad_variant_id": "ad_N or null", "element": "...", "proposed_change": "...", "reference": "timestamp, image detail or copy line, or null", "source_id": "record ID or null"}],
  "analyzed": [{"comparison_id": "ab-test_N", "varied": ["..."], "held_fixed": ["..."], "finding": "..."}],
  "proposed": [{"arms": ["short name A", "short name B"], "varied": ["..."], "held_fixed": ["..."], "decision_rule": "..."}],
  "extra_citations": [{"source_id": "delivery_N or ad_N", "detail": "one sentence with its figures"}]
}

Rules:
- Use only numbers and record IDs that appear in FACTS. Never compute a new figure except a simple difference of two FACTS values. Write money as $6 or $2.50 and rates as 4%.
- rationale: say what gets funded and why, in terms of the client's objective, the budget and the secondary limit. Name the ad and the market. If money stays unallocated, say why. If a result is pending, say what would change the plan.
- analyzed: one entry for each item in completed_comparisons. "varied" lists what differed between the arms; "held_fixed" lists what both arms shared. The finding reports each arm's spend, qualifying outcomes, primary result and secondary rate, which arms met the limit, and what the test supports. Give an element credit only if it was the only change. If several things changed, say the test compares the full ads.
- proposed: add exactly one entry when the request asks for a test, an experiment or a follow-up; otherwise leave it empty. Change one element, hold the audience, placement, offer and spend per arm fixed, and write a decision_rule that names the primary metric and the secondary limit. If proposed_test_terms says the test does not fit the budget or the deadline, say so in the rationale.
- creative_recommendations: add one when the request asks what to keep, edit, make or display, when a creative requirement decided the plan, or when you propose testing a creative change (name that change). When a past comparison varied more than one element and the request asks about one of them, recommend the version that changes only that element. Cite the exact image detail, copy line or video timestamp from the ads facts in "reference".
- extra_citations: cite a record from other_deliveries or a peer ad only when the request points at it, for example a stronger delivery from an audience that cannot be booked, an archived or overseas result, or the peer creative it names. When the request calls the record stronger, higher or the highest, cite the one with outcome_rank_in_region 1 in the place it names, or outcome_rank_overall 1 when it names no place. It need not be an ad you fund. When the request names a peer creative, cite the peer ad record itself and its delivery with matches_case_scope true. State why it is not funded. Otherwise leave it empty.
- Plain, short sentences. Active voice. No filler, no marketing words, no em dashes.

Style example (another client):
{"rationale": "Use Boston text. The video is cheaper per order but misses the uninstall limit. Keep the Seattle video and try the order-ahead phone shot as its opener.",
 "creative_recommendations": [{"ad_variant_id": "ad_13", "element": "video opening", "proposed_change": "Open with the phone shot and the on-screen line Order ahead in the app.", "reference": "00:03-00:04", "source_id": "video-segment_02"}],
 "analyzed": [{"comparison_id": "ab-test_01", "varied": ["video attached versus text only"], "held_fixed": ["copy", "CTA", "offer", "audience", "placement", "spend"], "finding": "Video was cheaper at $6 per fulfilled order, but 12% uninstalls missed the 10% limit. Text passed at 4% and cost $9 per order."}],
 "proposed": [{"arms": ["current opening", "order ahead shown first"], "varied": ["opening scene"], "held_fixed": ["Seattle audience", "copy", "CTA", "offer", "placement"], "decision_rule": "Switch if the edit lowers cost per fulfilled first order and seven-day uninstalls stay at or below 10% after both arms settle."}]}
