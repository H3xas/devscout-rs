"""Session usage from a stream-json transcript.

A turn is one model response, identified by its message id: the CLI emits one event per
content block of a response, each repeating the same usage, so counting events would count
a multi-block response several times. Context per turn is everything the model read on that
turn (fresh input, cache reads and cache writes); output tokens are kept apart because the
cost rule is turns x context.
"""

import json


def _int(v):
    return v if isinstance(v, int) and not isinstance(v, bool) else 0


class Parser:
    def __init__(self):
        self.init = None
        self.turns = []
        self._turn_ids = set()
        self._tool_ids = set()
        self.tool_uses = {}
        self.result = None
        self.noise_lines = 0
        self._pending_broken = False
        self._last_text = ""
        self.context_total = 0

    @property
    def turn_count(self):
        return len(self.turns)

    def feed(self, line):
        if isinstance(line, bytes):
            line = line.decode("utf-8", "replace")
        line = line.strip()
        if not line:
            return
        try:
            event = json.loads(line)
        except ValueError:
            if self._pending_broken:
                self.noise_lines += 1
            if line.startswith("{"):
                self._pending_broken = True
            else:
                self._pending_broken = False
                self.noise_lines += 1
            return
        if self._pending_broken:
            self.noise_lines += 1
            self._pending_broken = False
        if not isinstance(event, dict):
            self.noise_lines += 1
            return
        kind = event.get("type")
        if kind == "system" and event.get("subtype") == "init" and self.init is None:
            self.init = {
                "model": event.get("model"),
                "tools": list(event.get("tools") or []),
                "mcp_servers": list(event.get("mcp_servers") or []),
                "cli_version": event.get("claude_code_version"),
                "permission_mode": event.get("permissionMode"),
            }
        elif kind == "assistant":
            self._assistant(event.get("message") or {})
        elif kind == "result":
            self.result = event

    def _assistant(self, msg):
        mid = msg.get("id")
        if mid not in self._turn_ids:
            self._turn_ids.add(mid)
            u = msg.get("usage") or {}
            inp = _int(u.get("input_tokens"))
            cr = _int(u.get("cache_read_input_tokens"))
            cc = _int(u.get("cache_creation_input_tokens"))
            turn = {"id": mid, "input": inp, "cache_read": cr, "cache_creation": cc,
                    "context": inp + cr + cc, "output": _int(u.get("output_tokens"))}
            self.turns.append(turn)
            self.context_total += turn["context"]
        for block in msg.get("content") or []:
            if not isinstance(block, dict):
                continue
            if block.get("type") == "tool_use":
                bid = block.get("id")
                if bid in self._tool_ids:
                    continue
                self._tool_ids.add(bid)
                name = block.get("name") or "?"
                self.tool_uses[name] = self.tool_uses.get(name, 0) + 1
            elif block.get("type") == "text" and block.get("text"):
                self._last_text = block["text"]

    def summary(self):
        final = self._last_text
        if self.result is not None and isinstance(self.result.get("result"), str):
            final = self.result["result"]
        return {
            "init": self.init,
            "turns": [dict(t) for t in self.turns],
            "context_total": self.context_total,
            "output_total": sum(t["output"] for t in self.turns),
            "tool_uses": dict(self.tool_uses),
            "result": self.result,
            "truncated": self._pending_broken,
            "noise_lines": self.noise_lines,
            "final_text": final,
        }


def parse(lines):
    p = Parser()
    for line in lines:
        p.feed(line)
    return p.summary()


def parse_file(path):
    with open(path, "rb") as f:
        return parse(f)
