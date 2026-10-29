"""The test that picture_explain_test (ic/ledare/ledare.bzl) declares in
ic/framework_tests for a block's explain binary: the binary's main, run with
the binary's arguments for each PDK that it has parameters for, and for its
layout and each other one named, prints every part of its explanation,
and finds no claim that the contacts contradict and no statement of a
technique that doesn't hold, which would refuse to draw.

Usage: explain_check --layout=module:generator
    --parameters-file=<pdk>=<path> ... [--also=module:generator ...]

or a file of them, `@<rlocation>`, which picture_explain_test writes.
"""

from __future__ import annotations

import contextlib
import io
import re
import sys
from collections.abc import Sequence

from ic.ledare import arguments
from ic.ledare.layout.routing.pictures import explain

# The picture's first line under the ruler: its number, 1, within the
# first four columns (the ruler's own 1s stand further in), then the line,
# blank up to its first element where it names no row; then each
# section's heading.
PARTS = (
    re.compile(r"^ {0,3}1  .*\S", re.MULTILINE),
    re.compile(r"^Elements, by line and column:\n  L\d+C\d+  ", re.MULTILINE),
    re.compile(
        r"^Contacts on \S+, left to right: .*\n  \S+ (sd|gate|terminal)\n ",
        re.MULTILINE,
    ),
    re.compile(r"^Claims that the contacts contradict: none$", re.MULTILINE),
    re.compile(r"^Free left to right", re.MULTILINE),
    re.compile(r"^Beside rows that have none of their layers", re.MULTILINE),
    re.compile(r"^Symmetry:", re.MULTILINE),
    re.compile(r"^Asymmetric:", re.MULTILINE),
    re.compile(r"^Techniques:", re.MULTILINE),
    re.compile(r"^Orders generated: \d+$", re.MULTILINE),
)
# With more than one PDK, what the picture means on each.
BETWEEN = re.compile(r"^Between PDKs \(", re.MULTILINE)
# A statement of a technique that the picture breaks.
BROKEN = re.compile(r"^  .*: doesn't hold: ", re.MULTILINE)


def main(argv: Sequence[str]) -> int:
    argv = arguments.expanded(argv)
    layouts = [
        argument.split("=", 1)[1]
        for argument in argv
        if argument.startswith(("--layout=", "--also="))
    ]
    common = [a for a in argv if not a.startswith(("--layout=", "--also="))]
    pdks = [
        argument.removeprefix("--parameters-file=").split("=", 1)[0]
        for argument in common
        if argument.startswith("--parameters-file=")
    ]
    parts = (*PARTS, BETWEEN) if len(pdks) > 1 else PARTS
    failed = False
    for layout in layouts:
        for pdk in pdks:
            printed = io.StringIO()
            with contextlib.redirect_stdout(printed):
                status = explain.main([*common, f"--layout={layout}", f"--pdk={pdk}"])
            text = printed.getvalue()
            missing = [part.pattern for part in parts if not part.search(text)]
            broken = BROKEN.findall(text)
            if status or missing or broken:
                print(
                    f"{layout} on {pdk}: exit status {status}, missing {missing}, "
                    f"{len(broken)} statements that don't hold:"
                )
                print(text)
                failed = True
    return 1 if failed or not pdks or not layouts else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
