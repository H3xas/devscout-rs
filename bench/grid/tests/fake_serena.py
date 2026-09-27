"""A stand-in for the symbol server's answers, shaped like the recorded fixture responses.

A bare type name is refused as ambiguous (a type shares its name with its constructors), as the
real server refuses it; a namespace-qualified name path is answered.

Graph: Seed.cs declares Seed; A.cs and B.cs reference it; A.cs declares A, which C.cs
references; B.cs declares B, which nothing references.
"""

import json
import sys

OVERVIEW = {
    "src/Seed.cs": {"Namespace": [{"N": {"Class": ["Seed"]}}]},
    "src/A.cs": {"Namespace": [{"N": {"Class": ["A"], "Interface": ["IA"]}}]},
    "src/B.cs": {"Namespace": [{"N": {"Class": ["B"]}}]},
}
AMBIGUOUS = {"Seed", "A", "IA", "B"}
REFS = {
    ("N/Seed", "src/Seed.cs"): {"src/A.cs": {"Class": [{"name_path": "N/A"}]},
                              "src/B.cs": {"Method": [{"name_path": "N/B/M"}]},
                              "src/Seed.cs": {"Class": [{"name_path": "N/Seed"}]}},
    ("N/A", "src/A.cs"): {"src/C.cs": {"Class": [{"name_path": "N/C"}]}},
    ("N/IA", "src/A.cs"): {},
    ("N/B", "src/B.cs"): {},
}
SYMBOLS = {"Seed": [{"name_path": "src/Seed", "kind": "File", "relative_path": "src/Seed.cs"},
                    {"name_path": "N/Seed", "kind": "Class", "relative_path": "src/Seed.cs"},
                    {"name_path": "N/Other/Seed", "kind": "Method", "relative_path": "src/X.cs"}]}


def reply(mid, text):
    sys.stdout.write(json.dumps({"jsonrpc": "2.0", "id": mid,
                                 "result": {"content": [{"type": "text", "text": text}]}}) + "\n")
    sys.stdout.flush()


for line in sys.stdin:
    msg = json.loads(line)
    mid, method = msg.get("id"), msg.get("method")
    if mid is None:
        continue
    if method == "initialize":
        sys.stdout.write(json.dumps({"jsonrpc": "2.0", "id": mid, "result": {
            "protocolVersion": msg["params"]["protocolVersion"], "capabilities": {},
            "serverInfo": {"name": "fake-serena", "version": "0"}}}) + "\n")
        sys.stdout.flush()
    elif method == "tools/list":
        sys.stdout.write(json.dumps({"jsonrpc": "2.0", "id": mid, "result": {"tools": []}}) + "\n")
        sys.stdout.flush()
    elif method == "tools/call":
        name, args = msg["params"]["name"], msg["params"]["arguments"]
        if name == "get_symbols_overview":
            reply(mid, json.dumps(OVERVIEW.get(args["relative_path"], {})))
        elif name == "find_referencing_symbols":
            if args["name_path"] in AMBIGUOUS:
                reply(mid, "Error executing tool find_referencing_symbols: ValueError: Found multiple 2 symbols "
                           "matching " + args["name_path"])
            else:
                reply(mid, json.dumps(REFS.get((args["name_path"], args["relative_path"]), {})))
        elif name == "find_symbol":
            reply(mid, json.dumps(SYMBOLS.get(args["name_path_pattern"], [])))
        else:
            reply(mid, "{}")
