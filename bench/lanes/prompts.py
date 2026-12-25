"""Verbatim lane prompts, rendered once and sealed.

One template serves both arms; only the tool section differs, so any difference between an
`index` and a `none` prompt is the tool section and nothing else. The void prompt asks for
the files to change with no repository and no tools.
"""

import re
from pathlib import Path

from lanes import tickets

PLACEHOLDER_RE = re.compile(r"\{\{([A-Z_]+)\}\}")
ARMS = ("index", "none")


class PromptError(ValueError):
    pass


def _read(path):
    return Path(path).read_text(encoding="utf-8")


def _fill(template, values, name):
    found = set(PLACEHOLDER_RE.findall(template))
    unknown, missing = found - set(values), set(values) - found
    if unknown or missing:
        raise PromptError(f"{name}: unknown placeholders {sorted(unknown)}, missing {sorted(missing)}")
    for v in values.values():
        if PLACEHOLDER_RE.search(v):
            raise PromptError(f"{name}: a substituted value carries a placeholder")
    out = PLACEHOLDER_RE.sub(lambda m: values[m.group(1)], template)
    return out if out.endswith("\n") else out + "\n"


def render(seal_dir, ticket_ids):
    seal_dir = Path(seal_dir)
    pdir = seal_dir / "prompts"
    template, void = _read(pdir / "template.md"), _read(pdir / "void.md")
    tools = {arm: _read(pdir / f"tools-{arm}.md") for arm in ARMS}
    rendered = {}
    for g in ticket_ids:
        text = tickets.ticket_text(seal_dir / f"{g}-ticket.md")
        for arm in ARMS:
            rendered[pdir / f"{g}-{arm}.md"] = _fill(template, {"TOOLS": tools[arm], "TICKET": text},
                                                    f"{g}-{arm}")
        rendered[pdir / f"{g}-void.md"] = _fill(void, {"TICKET": text}, f"{g}-void")
    for path, body in rendered.items():
        path.write_text(body, encoding="utf-8")
    return sorted(str(p) for p in rendered)
