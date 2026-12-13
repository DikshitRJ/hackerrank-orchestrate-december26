# Adversarial review

Model `gpt-6-luna` solved 43 sampled cases from raw records. The engine plan uses the rule parsers only.

27 agree, 16 disagree, 0 no answer. Tokens: 302071 input, 1942 output.

| Case | Group | Result |
|---|---|---|
| case_145 | full_budget_alternative/full_budget | agree |
| case_245 | full_budget_alternative/full_budget | agree |
| case_128 | greedy/ab_review | disagree |
| case_196 | greedy/ab_review | agree |
| case_189 | greedy/audited_rate | disagree |
| case_209 | greedy/audited_rate | disagree |
| case_293 | greedy/booking_options | disagree |
| case_442 | greedy/booking_options | disagree |
| case_117 | greedy/breakdown | agree |
| case_169 | greedy/breakdown | agree |
| case_109 | greedy/conditional_test | agree |
| case_119 | greedy/conditional_test | agree |
| case_158 | greedy/contribution_block | agree |
| case_296 | greedy/contribution_block | agree |
| case_111 | greedy/earns_next | disagree |
| case_116 | greedy/earns_next | agree |
| case_106 | greedy/engagement_target | agree |
| case_131 | greedy/engagement_target | agree |
| case_126 | greedy/go_live | agree |
| case_127 | greedy/go_live | agree |
| case_100 | greedy/market_split | agree |
| case_195 | greedy/market_split | disagree |
| case_115 | greedy/next_spend | agree |
| case_148 | greedy/next_spend | agree |
| case_101 | greedy/other | agree |
| case_103 | greedy/other | disagree |
| case_133 | greedy/past_report | disagree |
| case_140 | greedy/past_report | agree |
| case_150 | greedy/performance_deck | disagree |
| case_156 | greedy/performance_deck | disagree |
| case_236 | greedy/placement_approval | agree |
| case_132 | greedy/placement_review | agree |
| case_157 | greedy/placement_review | disagree |
| case_135 | greedy/result_disagrees | disagree |
| case_155 | greedy/result_disagrees | disagree |
| case_143 | greedy/shared_cap | agree |
| case_165 | greedy/shared_cap | agree |
| case_112 | greedy/single_edit | agree |
| case_123 | greedy/single_edit | agree |
| case_102 | greedy/unproven_option | disagree |
| case_114 | greedy/unproven_option | agree |
| case_197 | one_block/one_block | agree |
| case_247 | one_block/one_block | disagree |

## Differences

### case_128

- ad_09 in scope_133: engine $125.00, LLM $0.00
- ad_145 in scope_133: engine $0.00, LLM $125.00

### case_189

- ad_139 in scope_415: engine $130.00, LLM $0.00
- ad_140 in scope_415: engine $0.00, LLM $130.00

### case_209

- ad_54 in scope_425: engine $0.00, LLM $130.00
- ad_55 in scope_425: engine $130.00, LLM $0.00

### case_293

- ad_12 in scope_292: engine $58.00, LLM $60.00
- ad_13 in scope_291: engine $62.00, LLM $60.00

### case_442

- ad_12 in scope_294: engine $58.00, LLM $0.00
- ad_13 in scope_293: engine $62.00, LLM $60.00
- unallocated: engine $0.00, LLM $60.00

### case_111

- ad_139 in scope_370: engine $0.00, LLM $130.00
- ad_140 in scope_370: engine $130.00, LLM $0.00

### case_195

- ad_128 in scope_1391: engine $90.00, LLM $60.00
- ad_129 in scope_1390: engine $0.00, LLM $40.00
- unallocated: engine $10.00, LLM $0.00

### case_103

- ad_54 in scope_1115: engine $130.00, LLM $0.00
- ad_55 in scope_1115: engine $0.00, LLM $108.00
- unallocated: engine $0.00, LLM $22.00

### case_133

- ad_54 in scope_1130: engine $130.00, LLM $0.00
- ad_55 in scope_1130: engine $0.00, LLM $130.00

### case_150

- ad_51 in scope_723: engine $0.00, LLM $62.00
- ad_51 in scope_724: engine $35.00, LLM $1.00
- unallocated: engine $28.00, LLM $0.00

### case_156

- ad_09 in scope_725: engine $62.00, LLM $0.00
- ad_11 in scope_725: engine $0.00, LLM $62.00

### case_157

- ad_97 in scope_1141: engine $130.00, LLM $0.00
- ad_98 in scope_1141: engine $0.00, LLM $130.00

### case_135

- ad_58 in scope_384: engine $0.00, LLM $135.00
- ad_61 in scope_384: engine $135.00, LLM $0.00

### case_155

- ad_123 in scope_398: engine $155.00, LLM $0.00
- ad_124 in scope_398: engine $0.00, LLM $155.00

### case_102

- ad_12 in scope_361: engine $0.00, LLM $65.00
- ad_13 in scope_361: engine $130.00, LLM $65.00

### case_247

- ad_131 in scope_451: engine $0.00, LLM $53.00
- ad_132 in scope_451: engine $107.00, LLM $0.00
- unallocated: engine $13.00, LLM $67.00
