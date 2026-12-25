"""python3 -m card {render,check,validate} [--dir DIR]"""

import argparse
import sys
from pathlib import Path

import benchmark_publication as publication
from card import card


def main(argv=None):
    ap = argparse.ArgumentParser(prog="python3 -m card")
    ap.add_argument("command", choices=["render", "check", "validate"])
    ap.add_argument("--dir", default=str(card.DEFAULT_DIR), help="directory holding <version>.json cards")
    args = ap.parse_args(argv)
    d = Path(args.dir)
    if args.command == "validate":
        try:
            cards = card.load_dir(d)
        except card.CardError as e:
            print(f"card validate: {e}", file=sys.stderr)
            return 1
        print(f"card validate: {len(cards)} card(s) valid")
        return 0
    if args.command == "render":
        try:
            out = card.render_all(d)
        except (card.CardError, publication.PublicationError) as e:
            print(f"card render: {e}", file=sys.stderr)
            return 1
        for name, text in out.items():
            publication.write_text(d / name, text)
            print(f"wrote {name}")
        return 0
    problems = card.check_dir(d)
    for p in problems:
        print(f"card check: {p}", file=sys.stderr)
    if not problems:
        print("card check: every card matches its JSON")
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())
