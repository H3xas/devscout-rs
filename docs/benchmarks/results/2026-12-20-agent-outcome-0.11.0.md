# Agent outcome on devscout 0.11.0

Benchmark contact: [devscout@rafalczabaj.com](mailto:devscout@rafalczabaj.com) · [Corrections and takedown policy](../contact.md).

The [registered instrument](../../../bench/truth/agent-outcome-rounds/2026-12-20-0.11.0/preregistration.md)
uses devscout commit `8f5f938bf1decf39d51d46fa5349048abffeb9d2` on four MassTransit tickets
with Claude Code 2.1.353 and subscription authentication. The registered integrity rules retain
the previous working directory after a matched guard denial, exempt literal null output redirects,
and withhold judging if a classifier error remains unresolved. Usage limits are estimates at list
price, and a final response can exceed its reservation.

## Agent outcome

We did not observe the preregistered improvement for the index arm on these four tickets using
devscout 0.11.0. Median file coverage was equal between the arms on every ticket. The index arm
used fewer median context tokens on G3 and more on G1, G2, and G4. H1–H4, H7, and H8 missed.
The two judge predictions, H5 and H6, held. Judges graded 18 index runs correct, two partial,
and zero wrong, and 19 none runs correct, zero partial, and one wrong. All four blind judge
groups were valid, and no lanes were excluded from any arm.

The [0.8.0 round](2026-09-28-agent-outcome-0.8.0.md#agent-outcome) offers a descriptive comparison.
It used a different CLI, authentication route, and integrity rules. Each round had its own control.

### Proof-bar amendment

On December 21, 2026, the original judge proof exited 1 with eight counted sessions and no failure
on packet G4. The defect did not reproduce in eight G4 controls on Claude Code 2.1.353. The
post-observation amendment kept those eight controls and required twelve valid repaired replies.
The amended proof checks the validity of the repaired request on the registered CLI and packets.
Comparative effect and defect prevalence remain unresolved.

### Post-run classifier correction

After the 44 lanes ran, a classifier correction on 2026-12-21 covered two literal-list shell loops
and a chained Git diff with `--stat` and a literal file operand. Three genuine guard denials were
retained, two fallback flags cleared, and no lanes were rerun. The
[sanitized correction receipt](../../../bench/results/2026-12-20-0.11.0/classifier-amendment.json)
records both original flags and the corrected counts.

<!-- generated:agent-outcome-headline -->
Measured tree `refs/heads/release/0.11.0`; included tickets: G1, G2, G3, G4.

| Arm | Runs | File coverage, median (range) | Hunk coverage | Graph-only coverage | Context tokens per run, median | Turns, median | Context tokens per turn, median | Judge correct / partial / wrong | Stopped |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `index` | 20 | 0.200 (0.000–0.750) | 0.074 | 0.000 | 488725 | 19 | 30042.250 | 18 / 2 / 0 | 0 |
| `none` | 20 | 0.225 (0.200–0.400) | 0.074 | 0.000 | 558545.500 | 20.500 | 28143.250 | 19 / 0 / 1 | 0 |
<!-- /generated -->

<!-- generated:agent-outcome-per-ticket -->
| Ticket | Arm | File coverage, median (range) | Hunk coverage | Graph-only coverage | Context tokens per run, median (range) | Turns, median | Judge correct / partial / wrong | Stopped |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| G1 | `index` | 0.200 (0.200–0.200) | 0.000 | 0.000 | 799949 (487455–990465) | 23 | 5 / 0 / 0 | 0 |
| G1 | `none` | 0.200 (0.200–0.200) | 0.000 | 0.000 | 653474 (589753–1184904) | 22 | 5 / 0 / 0 | 0 |
| G2 | `index` | 0.200 (0.200–0.200) | 0.074 | 0.200 | 346562 (325468–375316) | 18 | 5 / 0 / 0 | 0 |
| G2 | `none` | 0.200 (0.200–0.200) | 0.074 | 0.200 | 327991 (303333–527338) | 18 | 5 / 0 / 0 | 0 |
| G3 | `index` | 0.250 (0.000–0.750) | 0.034 | 0.000 | 1239827 (542015–1497632) | 28 | 3 / 2 / 0 | 0 |
| G3 | `none` | 0.250 (0.250–0.250) | 0.103 | 0.000 | 1266783 (725313–1656534) | 26 | 5 / 0 / 0 | 0 |
| G4 | `index` | 0.400 (0.400–0.400) | 0.286 | 0.000 | 454935 (313074–489995) | 14 | 5 / 0 / 0 | 0 |
| G4 | `none` | 0.400 (0.400–0.400) | 0.286 | 0.000 | 293920 (168411–321102) | 12 | 4 / 0 / 1 | 0 |

Paired per-ticket differences of medians, `index` minus `none`:

| Ticket | File coverage | Hunk coverage | Graph-only coverage | Context tokens per run |
| --- | --- | --- | --- | --- |
| G1 | 0.000 | 0.000 | 0.000 | 146475 |
| G2 | 0.000 | 0.000 | 0.000 | 18571 |
| G3 | 0.000 | -0.069 | 0.000 | -26956 |
| G4 | 0.000 | 0.000 | 0.000 | 161015 |
<!-- /generated -->

<!-- generated:agent-outcome-predictions -->
| Id | Prediction | Verdict | Detail |
| --- | --- | --- | --- |
| H1 | Coverage: on at least 3 of the 4 tickets, the index arm's median file coverage is at least the none arm's plus 0.10. | **MISS** | 0 of 4 tickets hold |
| H2 | Cost: on at least 3 of the 4 tickets, the index arm's median context tokens are at most 0.80 of the none arm's. | **MISS** | 0 of 4 tickets hold |
| H3 | Graph-only sites: on at least 2 tickets, the index arm's median coverage of the change-site files the best single ticket term misses is at least the none arm's plus 0.20. | **MISS** | 0 of 4 tickets hold |
| H4 | Turns: on at least 3 tickets, the index arm's median turn count is below the none arm's. | **MISS** | 0 of 4 tickets hold |
| H5 | Judge: over the included tickets, the index arm has at least as many correct-or-partial runs as the none arm (pooled; stated as index >= 10 of 20 and none >= 8 of 20). | **HOLD** | actual 20 |
| H6 | Judge, none arm: at least 8 of 20 runs correct or partial. | **HOLD** | actual 19 |
| H7 | Magnitude: the index arm's median file coverage over all its runs is at least 0.50. | **MISS** | actual 0.200 |
| H8 | Magnitude: the none arm's median context tokens per run is at least 2,000,000. | **MISS** | actual 558545.500 |
<!-- /generated -->

<!-- generated:agent-outcome-void -->
| Ticket | Void file coverage | Threshold | Outcome |
| --- | --- | --- | --- |
| G1 | 0.400 | 0.500 | in the headline |
| G2 | 0.000 | 0.500 | in the headline |
| G3 | 0.000 | 0.500 | in the headline |
| G4 | 0.200 | 0.500 | in the headline |

Integrity breaches (left out of every aggregate): none.

Lanes left out after a classifier error, by arm: `index` 0, `none` 0, `void` 0.
<!-- /generated -->

<!-- generated:agent-outcome-judge -->
| Arm | Correct | Partial | Wrong | Stopped lanes (graded) |
| --- | --- | --- | --- | --- |
| `index` | 18 | 2 | 0 | 0 |
| `none` | 19 | 0 | 1 | 0 |
<!-- /generated -->

## Corrections

- 2026-12-20 — metadata: Published with benchmark contact.
- 2026-12-21 — corrected: Disclosed the judge proof-bar amendment and the post-run path classifier correction with the completed round.
