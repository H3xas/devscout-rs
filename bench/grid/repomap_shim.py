"""Run aider's RepoMap once and print JSON: {"map": text, "ms": in-process milliseconds, ...}.

Executed by aider's own interpreter, never imported by the harness. Everything the map is
asked for comes from argv, so the registered invocation is the whole record of the call.
The timer covers `get_repo_map` only; interpreter start and imports are excluded.
"""

import argparse
import json
import subprocess
import sys
import time


def main(argv=None):
    ap = argparse.ArgumentParser()
    ap.add_argument("--root", required=True)
    ap.add_argument("--model", required=True)
    ap.add_argument("--map-tokens", type=int, default=None)
    ap.add_argument("--chat-file", action="append", default=[])
    ap.add_argument("--mentioned-file", action="append", default=[])
    ap.add_argument("--mentioned-ident", action="append", default=[])
    args = ap.parse_args(argv)

    out = sys.stdout
    sys.stdout = sys.stderr
    from aider.io import InputOutput
    from aider.models import Model
    from aider.repomap import RepoMap

    tracked = subprocess.run(["git", "-C", args.root, "ls-files", "-z"], check=True,
                             capture_output=True).stdout.decode("utf-8").split("\0")
    tracked = [f for f in tracked if f]
    chat = [f"{args.root}/{f}" for f in args.chat_file]
    other = [f"{args.root}/{f}" for f in tracked if f not in set(args.chat_file)]

    io = InputOutput(pretty=False, yes=True, fancy_input=False)
    model = Model(args.model)
    map_tokens = args.map_tokens if args.map_tokens is not None else model.get_repo_map_tokens()
    rm = RepoMap(map_tokens=map_tokens, root=args.root, main_model=model, io=io,
                 max_context_window=model.info.get("max_input_tokens"))
    t0 = time.perf_counter()
    text = rm.get_repo_map(chat, other, mentioned_fnames=set(args.mentioned_file),
                           mentioned_idents=set(args.mentioned_ident))
    ms = (time.perf_counter() - t0) * 1000
    sys.stdout = out
    json.dump({"map": text or "", "ms": ms, "tracked_files": len(tracked),
               "map_tokens": map_tokens, "model": args.model}, sys.stdout)
    sys.stdout.write("\n")


if __name__ == "__main__":
    main()
