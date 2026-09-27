"""The eight scorecard tasks of the 2026-08 round, as the later release runs graded them.

Commands, primary files, declaring files and truth recipes are unchanged from those rounds.
The only additions are the oracle task ids (type ids as `tools/scout-semantic` spells them)
and the full path of E1's credited second file, which the earlier rounds carried by byte
identity.
"""

SEEDS = {"I1": "src/MassTransit/JobService/JobService/IJobService.cs",
         "I2": "src/MassTransit/RetryPolicies/IntervalRetryPolicy.cs"}

TASKS = {
    "L1": {"kind": "locate", "primary": "src/MassTransit.Abstractions/MessageUrn.cs", "credited": []},
    "L2": {"kind": "locate", "primary": "src/MassTransit/RetryPolicies/IntervalRetryContext.cs", "credited": []},
    "R1": {"kind": "references", "symbol": "MessageUrn", "declaring": ["src/MassTransit.Abstractions/MessageUrn.cs"],
           "truth": "R1", "oracle_type": "MassTransit.MessageUrn"},
    "R2": {"kind": "references", "symbol": "IJobService",
           "declaring": ["src/MassTransit/JobService/JobService/IJobService.cs"],
           "truth": "R2", "oracle_type": "MassTransit.JobService.IJobService"},
    "I1": {"kind": "impact", "seed": SEEDS["I1"], "truth": "I1"},
    "I2": {"kind": "impact", "seed": SEEDS["I2"], "truth": "I2"},
    "E1": {"kind": "e2e-retrieval", "primary": "src/MassTransit/Middleware/InMemoryOutboxFilter.cs",
           "credited": ["src/MassTransit/Middleware/InMemoryOutbox/InMemoryOutboxConsumeContext.cs"]},
    "E2": {"kind": "e2e-retrieval", "primary": "src/MassTransit/Monitoring/BusHealthCheck.cs", "credited": []},
}
ORDER = ["L1", "L2", "R1", "R2", "I1", "I2", "E1", "E2"]

# Text truth: files naming the word as a whole word (`rg -l -w -g *.cs`), minus the listed files.
TEXT_TRUTH = {
    "R1": {"word": "MessageUrn", "minus": ["src/MassTransit.Abstractions/MessageUrn.cs"]},
    "R2": {"word": "IJobService", "minus": [SEEDS["I1"]]},
    "I1": {"word": "IJobService", "minus": [SEEDS["I1"]]},
    "I2": {"word": "IntervalRetryPolicy", "minus": [SEEDS["I2"]]},
}


def oracle_tasks():
    out = {}
    for tid, t in TASKS.items():
        if t["kind"] == "references":
            out[tid] = {"kind": "references", "type_id": t["oracle_type"], "declaring": t["declaring"]}
        elif t["kind"] == "impact":
            out[tid] = {"kind": "impact", "seed": t["seed"]}
    return out
