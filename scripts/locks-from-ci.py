#!/usr/bin/env python3
"""Write the locks that CI printed into registry/.

When a recipe's locks are missing or out of date, the `locks` job of
.github/workflows/recipes.yml prints each expected file between
`----- BEGIN <name> -----` and `----- END <name> -----` (for recipes that
run from a source tree, also registry/<id>.json with the pinned archives). Save the job's log
(the "View raw logs" link, or `gh run view --log --job <id>`) and run:

    python3 scripts/locks-from-ci.py <log file>
"""
import pathlib
import re
import sys

REGISTRY = pathlib.Path(__file__).resolve().parent.parent / "registry"
# GitHub prefixes every log line with a timestamp.
STAMP = re.compile(r"^\d{4}-\d\d-\d\dT[\d:.]+Z ")

name, body, written = None, [], 0
for raw in pathlib.Path(sys.argv[1]).read_text(encoding="utf-8").splitlines():
    line = STAMP.sub("", raw, count=1)
    if m := re.fullmatch(r"----- BEGIN (\S+\.(?:lock|json)) -----", line):
        name, body = m.group(1), []
    elif name and line == f"----- END {name} -----":
        if "/" in name or "\\" in name:
            sys.exit(f"refusing odd file name {name!r}")
        (REGISTRY / name).write_text("\n".join(body) + "\n", encoding="utf-8")
        print(f"wrote registry/{name}")
        name, written = None, written + 1
    elif name:
        body.append(line)
if not written:
    sys.exit("no BEGIN/END blocks in that log")
