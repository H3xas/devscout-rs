"""Frozen invocations and artifact identities for the two added grid peers."""

CRG_VERSION = "2.3.7"
CRG_TARGET = "6a1ee1c7063cc35cfa5ff12b8198c29360f3e4ad"
CRG_WHEEL = "12196dce3e673bdec7fba97ae5c4dff7589adee73a721374f62efae76e0fdd88"
RIPWIRE_VERSION = "0.6.8"
RIPWIRE_BUILD = "cd11226a6"
RIPWIRE_ARCHIVE = "f5e0ba5522acc9571ff876ef5502a6c635bdf5ae5f031bf7e12f5060ee19572e"
RIPWIRE_BINARY = "a58f66d60b031d6f24969adb9c32d5726be895b108090af241eb8fb69d6c968b"

I1 = "src/MassTransit/JobService/JobService/IJobService.cs"
I2 = "src/MassTransit/RetryPolicies/IntervalRetryPolicy.cs"


def mcp(tool, **arguments):
    return {"kind": "mcp", "tool": tool, "arguments": dict(arguments, repo_root="{root}")}


def search(query):
    return [mcp("semantic_search_nodes_tool", query=query)]


def references(target):
    return [mcp("query_graph_tool", pattern=pattern, target=target)
            for pattern in ("callers_of", "inheritors_of")]


def impact(path):
    return [mcp("get_impact_radius_tool", changed_files=[path], max_depth=2)]


def ripwire(*args):
    return [{"kind": "argv", "argv": ["{ripwire}", "{root}", *args]}]


def callers(path):
    anchored = path.removesuffix(".cs") + "[.]cs"
    return ripwire(f'--graph-query=callers(file(all,"^{anchored}$"),2)')


CALLS = {
    "crg": {
        "L1": search("urn:message:"),
        "L2": search("override TimeSpan? Delay"),
        "R1": references("MessageUrn"),
        "R2": references("IJobService"),
        "I1": impact(I1),
        "I2": impact(I2),
        "E1": search("inmemoryoutbox"),
        "E2": search("healthcheck"),
    },
    "ripwire": {
        "L1": ripwire("--grep=urn:message:", "--grep-in=any"),
        "L2": ripwire(r"--regex=override TimeSpan\? Delay", "--grep-in=any"),
        "R1": ripwire("--uses=MessageUrn"),
        "R2": ripwire("--uses=IJobService"),
        "I1": callers(I1),
        "I2": callers(I2),
        "E1": ripwire("--for=inmemoryoutbox"),
        "E2": ripwire("--for=healthcheck"),
    },
}

ARM_METADATA = {
    "crg": {
        "shape": "mcp", "url": "https://github.com/tirth8205/code-review-graph",
        "version": CRG_VERSION, "release_commit": CRG_TARGET, "wheel_sha256": CRG_WHEEL,
        "server": ["{crg}", "serve", "--repo", "{root}"],
        "ready": [mcp("build_or_update_graph_tool", full_rebuild=True, postprocess="minimal")],
    },
    "ripwire": {
        "shape": "cli", "url": "https://github.com/redhat-et/ripwire",
        "version": RIPWIRE_VERSION, "build": RIPWIRE_BUILD,
        "archive_sha256": RIPWIRE_ARCHIVE, "binary_sha256": RIPWIRE_BINARY,
        "ready": ripwire(),
    },
}
