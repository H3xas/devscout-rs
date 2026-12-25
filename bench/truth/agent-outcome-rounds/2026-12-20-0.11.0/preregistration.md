# Agent-outcome preregistration for devscout 0.11.0

The [JSON registration](preregistration.json) fixes the measured release at
`8f5f938bf1decf39d51d46fa5349048abffeb9d2`. The [shared seal](../../agent-outcome/) supplies the same four MassTransit
tasks, truth, prompts and admission decisions as the recorded 0.8.0 round. The
release comparison is descriptive because the CLI, authentication route and
integrity rules differ across rounds.

- Model `claude-opus-5-5`, effort `xhigh`, Claude Code `2.1.353`, and the
  subscription-token route apply to the proof, both smoke arms, all lanes and
  judges. Each session begins with the same empty disposable profile.
- The recorded order contains five runs per ticket per arm and one void per
  ticket. Smoke, lanes and judges use two counted attempts each and only one
  session may run at a time. The lane caps are 200 turns, 30,000,000 context
  tokens and four hours. The private estimates use recorded terminal list
  prices and include outstanding reservations. A final response can exceed
  its estimate. A verified subscription limit pauses without a counted attempt.
- The two arms retain the published tool lists and distinct tool paths. Void
  and judge sessions have no tools. The guard still refuses disallowed
  commands. Literal `/dev/null` output redirects do not contribute outside-path
  counts, while other outside operands remain visible. Matched guard refusals
  of `cd` hold the previous modeled directory. An unresolved classifier error
  withholds judging.
- The sole proof uses the [registered packets](judge-proof-packets.json). Its
  original rule required a control failure within eight G4 sessions followed by
  all 12 valid repaired replies. The proof exited 1 with `8 sessions counted; no
  control session failed on packet G4`. The defect did not reproduce in eight G4
  controls on Claude Code 2.1.353.
- The December 21, 2026 post-observation amendment retains those eight controls
  and requires all 12 repaired replies to be valid, six on G4 and two on each of
  G1, G2 and G3. The first counted miss stops the proof. The amendment checks
  the validity of the repaired request on the registered CLI and packets.
  Comparative effect and defect prevalence remain unresolved. The committed
  passing receipt precedes the seal, smoke, 44 lanes and four blind judges.
- Judge labels use seed `agent-outcome-0.11.0-69c4fa64675bc58822a88c82df78550f`. File, hunk and graph-only
  coverage retain their original definitions. The void threshold is 0.5.
  Judge predictions H5 and H6 are separate absolute counts.

## Predictions

Evaluated mechanically by [`bench/lanes/headline.py`](../../../lanes/headline.py) over the tickets the
void control leaves in, and published as HOLD or MISS whether or not they hold.

| # | Prediction |
| --- | --- |
| H1 | Coverage: on at least 3 of the 4 tickets, the `index` median file coverage is at least the `none` median plus 0.10. |
| H2 | Cost: on at least 3 of the 4 tickets, the `index` median context tokens are at most 0.80 of the `none` median. |
| H3 | Graph-only sites: on at least 2 tickets, the `index` median graph-only coverage is at least the `none` median plus 0.20. |
| H4 | Turns: on at least 3 tickets, the `index` median turn count is below the `none` median. |
| H5 | Judge: the `index` arm has at least 10 of its 20 runs correct or partial. |
| H6 | Judge: the `none` arm has at least 8 of its 20 runs correct or partial. |
| H7 | Magnitude: the `index` arm's median file coverage over all its runs is at least 0.50. |
| H8 | Magnitude: the `none` arm's median context per run is at least 2,000,000 tokens. |

Rationale. The tickets were admitted because no single term of their text finds most of their
change sites, which is where a reference graph should help most (H1, H3). Most of an agent's cost
is re-reading context every turn, so fewer and more targeted turns should cost less (H2, H4); a
strong model is expected to reach a partial fix or better about half the time on multi-file
upstream bugs without building or running tests (H5, H6).

**Falsification.** The claim that the index improves the agent outcome on graph-shaped tickets is
refuted for this tree when both H1 and H2 are MISS.

## Post-run classifier correction

After the 44 lanes ran, a classifier correction on 2026-12-21 covered two literal-list shell loops and a chained Git diff with --stat and a literal file operand. Three genuine guard denials were retained, two fallback flags cleared, and no lanes were rerun.
