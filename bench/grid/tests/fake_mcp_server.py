"""A stdio MCP server stand-in for the client tests: newline-delimited JSON-RPC 2.0.

Behaviour switches come from argv so one script serves every test:
  noise     print a non-JSON line and a log notification before each response
  slow      sleep 2 s before answering tools/call
  askroots  send a server-to-client request before answering tools/call
  die       exit after the initialized notification
"""

import json
import sys
import time

MODES = set(sys.argv[1:])


def send(obj):
    sys.stdout.write(json.dumps(obj) + "\n")
    sys.stdout.flush()


def main():
    sys.stderr.write("fake server starting\n")
    sys.stderr.flush()
    for line in sys.stdin:
        line = line.strip()
        if not line:
            continue
        msg = json.loads(line)
        method, mid = msg.get("method"), msg.get("id")
        if mid is None:
            if method == "notifications/initialized" and "die" in MODES:
                return
            continue
        if "noise" in MODES:
            sys.stdout.write("not json at all\n")
            send({"jsonrpc": "2.0", "method": "notifications/message", "params": {"level": "info", "data": "hi"}})
        if method == "initialize":
            send({"jsonrpc": "2.0", "id": mid, "result": {
                "protocolVersion": msg["params"]["protocolVersion"],
                "capabilities": {"tools": {}}, "serverInfo": {"name": "fake", "version": "0.0.1"}}})
        elif method == "tools/list":
            send({"jsonrpc": "2.0", "id": mid, "result": {"tools": [
                {"name": "echo", "description": "Echo the text back.", "inputSchema": {"type": "object"}}]}})
        elif method == "tools/call":
            if "slow" in MODES:
                time.sleep(2)
            if "askroots" in MODES:
                send({"jsonrpc": "2.0", "id": "srv-1", "method": "roots/list"})
                reply = json.loads(sys.stdin.readline())
                sys.stderr.write("client answered roots/list with " + json.dumps(reply) + "\n")
            name = msg["params"]["name"]
            if name == "echo":
                text = msg["params"]["arguments"].get("text", "")
                send({"jsonrpc": "2.0", "id": mid, "result": {"content": [
                    {"type": "text", "text": text}, {"type": "text", "text": "é"}]}})
            elif name == "fail":
                send({"jsonrpc": "2.0", "id": mid, "result": {"isError": True, "content": [
                    {"type": "text", "text": "tool failed"}]}})
            else:
                send({"jsonrpc": "2.0", "id": mid, "error": {"code": -32602, "message": "unknown tool " + name}})
        else:
            send({"jsonrpc": "2.0", "id": mid, "error": {"code": -32601, "message": "no such method"}})


if __name__ == "__main__":
    main()
