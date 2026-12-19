"""Session usage from a stream-json transcript.

A turn is one model response, identified by its message id: the CLI emits one event per
content block of a response, each repeating the same usage, so counting events would count
a multi-block response several times. Context per turn is everything the model read on that
turn (fresh input, cache reads and cache writes); output tokens are kept apart because the
cost rule is turns x context.
"""

import json
import re


ACCOUNT_LIMIT = re.compile(
    r"\b(?:reached your specified api (?:spend(?:ing)?|usage) limits?|"
    r"(?:account(?:[- ]level)?|monthly)\s+(?:api\s+)?(?:spend(?:ing)?|usage)\s+(?:hard\s+)?limits?|"
    r"spend(?:ing)?\s+limits?\s+(?:has been\s+)?(?:reached|exceeded)|"
    r"you['\u2019]ve (?:hit|reached) your\b[^.\u00b7\n]{0,40}\blimit|out of (?:extra usage|usage credits))\b",
    re.IGNORECASE,
)
TOKEN_COUNTERS = ("input_tokens", "output_tokens", "cache_read_input_tokens", "cache_creation_input_tokens")


def has_token_usage(value):
    if isinstance(value, dict):
        return any((key.endswith(("_tokens", "Tokens")) and type(item) is int and item != 0) or has_token_usage(item)
                   for key, item in value.items())
    return isinstance(value, list) and any(has_token_usage(item) for item in value)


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
        self.model_turn_seen = False
        self.token_usage_seen = False
        self.noise_lines = 0
        self._pending_broken = False
        self._last_text = ""
        self.context_total = 0
        self._limit_status = None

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
        elif kind == "rate_limit_event":
            self._limit_status = (event.get("rate_limit_info") or {}).get("status")
        elif kind == "result":
            self.result = event

    def _assistant(self, msg):
        synthetic = msg.get("model") == "<synthetic>"
        self.model_turn_seen |= not synthetic
        self.token_usage_seen |= has_token_usage(msg.get("usage"))
        mid = msg.get("id")
        if not synthetic and mid not in self._turn_ids:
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

    def account_limit(self):
        """An error result that an account limit explains: by its text, or by the last limit event before it."""
        result = self.result or {}
        text = result.get("result")
        if result.get("is_error") is not True:
            return False
        return self._limit_status == "rejected" or (
            result.get("terminal_reason") == "api_error" and isinstance(text, str)
            and ACCOUNT_LIMIT.search(text) is not None)

    def rejected_before_model(self):
        aggregate = self.result.get("usage")
        if not isinstance(aggregate, dict):
            return False
        return (not self._pending_broken and not self.model_turn_seen and not self.token_usage_seen and not self.tool_uses
                and all(type(aggregate.get(key)) is int and aggregate[key] == 0 for key in TOKEN_COUNTERS)
                and not has_token_usage(self.result)
                and type(self.result.get("total_cost_usd")) in (int, float) and self.result["total_cost_usd"] == 0)

    def summary(self):
        final = self._last_text
        if self.result is not None and isinstance(self.result.get("result"), str):
            final = self.result["result"]
        spend_limit = self.account_limit()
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
            "spend_limit": spend_limit,
            "infrastructure": spend_limit and self.rejected_before_model(),
        }


def parse(lines):
    p = Parser()
    for line in lines:
        p.feed(line)
    return p.summary()


def parse_file(path):
    with open(path, "rb") as f:
        return parse(f)
