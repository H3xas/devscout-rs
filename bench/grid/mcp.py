"""Minimal MCP client over the stdio transport (newline-delimited JSON-RPC 2.0).

Only what a scripted arm needs: `initialize` + `notifications/initialized`, `tools/list` and
`tools/call`. Every line sent and received is kept in `transcript` before anything reads it,
so a cell is scored only from bytes that were stored first. A timeout or a JSON-RPC error is
raised to the caller as a recorded outcome; nothing here retries.
"""

import json
import queue
import subprocess
import threading
import time
from dataclasses import dataclass, field

PROTOCOL_VERSION = "2025-06-18"
CLIENT_INFO = {"name": "devscout-bench-grid", "version": "1"}


class McpError(RuntimeError):
    def __init__(self, code, message, data=None):
        super().__init__(f"{code}: {message}")
        self.code, self.message, self.data = code, message, data


class McpTimeout(RuntimeError):
    pass


class McpClosed(RuntimeError):
    pass


@dataclass
class CallResult:
    name: str
    arguments: dict
    texts: list
    is_error: bool
    ms: float
    raw: dict = field(repr=False, default_factory=dict)

    @property
    def payload_bytes(self):
        return sum(len(t.encode("utf-8")) for t in self.texts)


def _utc():
    return time.strftime("%Y-%m-%dT%H:%M:%S", time.gmtime()) + f".{int(time.time() * 1000) % 1000:03d}Z"


class Client:
    def __init__(self, argv, env, cwd, stderr_path, timeout=120.0, pass_fds=(), check=None):
        self.argv, self.timeout = list(argv), timeout
        self.check = check
        self.transcript = []
        self._next_id = 1
        self._lines = queue.Queue()
        self._stderr = open(stderr_path, "ab")
        self._lock = threading.Lock()
        try:
            if self.check:
                self.check()
            self.proc = subprocess.Popen(self.argv, cwd=cwd, env=env, stdin=subprocess.PIPE,
                                         stdout=subprocess.PIPE, stderr=self._stderr, bufsize=0, pass_fds=pass_fds)
        except BaseException:
            self._stderr.close()
            raise
        self._reader = threading.Thread(target=self._read, daemon=True)
        self._reader.start()

    def _read(self):
        for raw in iter(self.proc.stdout.readline, b""):
            line = raw.decode("utf-8", errors="replace").rstrip("\r\n")
            with self._lock:
                self.transcript.append({"dir": "recv", "t": _utc(), "line": line})
            self._lines.put(line)
        self._lines.put(None)

    def _send(self, obj):
        line = json.dumps(obj, ensure_ascii=False)
        with self._lock:
            self.transcript.append({"dir": "send", "t": _utc(), "line": line})
        try:
            self.proc.stdin.write((line + "\n").encode("utf-8"))
            self.proc.stdin.flush()
        except (BrokenPipeError, OSError) as e:
            raise McpClosed(f"server input closed: {e}") from e

    def _request(self, method, params, timeout=None):
        mid = self._next_id
        self._next_id += 1
        self._send({"jsonrpc": "2.0", "id": mid, "method": method, "params": params})
        deadline = time.monotonic() + (self.timeout if timeout is None else timeout)
        while True:
            left = deadline - time.monotonic()
            if left <= 0:
                raise McpTimeout(f"{method} id {mid}: no response within the timeout")
            try:
                line = self._lines.get(timeout=left)
            except queue.Empty:
                raise McpTimeout(f"{method} id {mid}: no response within the timeout") from None
            if line is None:
                self._lines.put(None)
                raise McpClosed(f"{method} id {mid}: server closed its output")
            try:
                msg = json.loads(line)
            except ValueError:
                continue
            if not isinstance(msg, dict):
                continue
            if "method" in msg and "id" in msg:
                self._send({"jsonrpc": "2.0", "id": msg["id"],
                            "error": {"code": -32601, "message": "client supports no requests"}})
                continue
            if msg.get("id") != mid:
                continue
            if "error" in msg:
                err = msg["error"] or {}
                raise McpError(err.get("code"), err.get("message"), err.get("data"))
            return msg.get("result") or {}

    def initialize(self):
        result = self._request("initialize", {"protocolVersion": PROTOCOL_VERSION, "capabilities": {},
                                              "clientInfo": CLIENT_INFO})
        self._send({"jsonrpc": "2.0", "method": "notifications/initialized"})
        return result

    def list_tools(self):
        tools, cursor = [], None
        while True:
            params = {"cursor": cursor} if cursor else {}
            res = self._request("tools/list", params)
            tools.extend(res.get("tools", []))
            cursor = res.get("nextCursor")
            if not cursor:
                return tools

    def call(self, name, arguments, timeout=None):
        if self.check:
            self.check()
        t0 = time.perf_counter()
        res = self._request("tools/call", {"name": name, "arguments": arguments}, timeout=timeout)
        ms = (time.perf_counter() - t0) * 1000
        texts = [c.get("text", "") for c in res.get("content", []) if c.get("type") == "text"]
        return CallResult(name, arguments, texts, bool(res.get("isError")), ms, res)

    def close(self):
        try:
            if self.proc.stdin and not self.proc.stdin.closed:
                self.proc.stdin.close()
        except OSError:
            pass
        try:
            self.proc.wait(timeout=5)
        except subprocess.TimeoutExpired:
            self.proc.terminate()
            try:
                self.proc.wait(timeout=5)
            except subprocess.TimeoutExpired:
                self.proc.kill()
                self.proc.wait()
        self._reader.join(timeout=5)
        self.proc.stdout.close()
        self._stderr.close()

    def write_transcript(self, path):
        with open(path, "w", encoding="utf-8") as f:
            for row in self.transcript:
                f.write(json.dumps(row, ensure_ascii=False) + "\n")
