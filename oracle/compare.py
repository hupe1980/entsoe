"""Compare entsoe's and entsoe-py's rows per fixture; every difference must be in EXPECTED.md.

Usage: compare.py <dir with NAME.entsoe.csv and NAME.py.csv> <EXPECTED.md>
EXPECTED.md lists explained differences as lines "- `NAME`: reason".
"""
import pathlib
import re
import sys
from decimal import Decimal


def rows(path: pathlib.Path):
    if not path.exists() or path.stat().st_size == 0:
        return None
    lines = path.read_text().splitlines()[1:]
    out = set()
    for line in lines:
        i, start, value = line.split(",")
        out.add((int(i), start, Decimal(value).normalize()))
    return out


def main(directory: str, expected_md: str) -> int:
    d = pathlib.Path(directory)
    expected = set(re.findall(r"^- `([^`]+)`", pathlib.Path(expected_md).read_text(), re.M))
    names = sorted(p.name[: -len(".entsoe.csv")] for p in d.glob("*.entsoe.csv"))
    same, explained, unexplained = [], [], []
    for name in names:
        ours, theirs = rows(d / f"{name}.entsoe.csv"), rows(d / f"{name}.py.csv")
        if ours is not None and ours == theirs:
            same.append(name)
            if name in expected:
                unexplained.append(f"{name}: listed in EXPECTED.md but now identical; remove it")
            continue
        if name in expected:
            explained.append(name)
            continue
        if ours is None or theirs is None:
            who = "entsoe" if ours is None else "entsoe-py"
            unexplained.append(f"{name}: {who} produced no rows")
        else:
            only_ours, only_theirs = sorted(ours - theirs)[:3], sorted(theirs - ours)[:3]
            unexplained.append(f"{name}: {len(ours ^ theirs)} rows differ; ours {only_ours}, theirs {only_theirs}")
    print(f"{len(same)} identical, {len(explained)} explained differences, {len(unexplained)} unexplained")
    for u in unexplained:
        print("  " + u)
    return 1 if unexplained else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1], sys.argv[2]))
