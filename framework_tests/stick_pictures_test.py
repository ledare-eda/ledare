"""That each of the seven example stick diagrams (stick/*.stk) says what
its block's picture says today, in each declared variant of its block that
it passes in, but for the differences that stick_pictures.py's `EXPECTED`
pins with their reasons, and in the variants that `UNPICTURED` names,
which no picture draws: so that a port that replaces a block's picture
with its diagram (proposals/stick_blocks.md, steps 4 and 5) changes
nothing that the picture states, and a picture that moves before its
block is ported fails here until its diagram moves with it. What each
says, and how the two are compared, stick_pictures.py's docstring says.

Each variant's differences are sorted by the kinds that `EXPECTED` pins
for it (`stick_pictures.sort_out`), and the test fails:

- where a line is explained by no kind pinned for that variant, printing
  both sides whole, then the lines left unexplained;
- where a kind pinned for a variant explains none of its lines;
- where the lines that the kinds explain aren't the golden file's,
  golden/stick_pictures.txt, line for line, so that a kind pinned for a
  variant doesn't come to explain more than it did, or less.

With `--update`, run by `bazel run`, it writes the golden file into the
source tree from the lines that the kinds explain, and writes nothing
where a line is unexplained: its kind, with its reason, is pinned in
`EXPECTED` first. It isn't tagged `layout_golden`, so that
golden_update, which updates every layout's golden at once, leaves the
pinned differences to be updated on their own.

Its arguments are stick_expansions_golden_test's: `--stick_expand` and
`--pdk-descriptors`, a `--diagram=` for each block and a `--variant=` for
each variant (`stick_layouts.Diagram`, `stick_layouts.Variant`), by their
rlocation paths, and `--golden`, the golden file's."""

from __future__ import annotations

import argparse
import difflib
import os
import sys
import unittest
from dataclasses import dataclass
from pathlib import Path

from python.runfiles import runfiles

from framework_tests import stick_layouts
from framework_tests.stick_pictures import (
    EXPECTED,
    UNPICTURED,
    Sorted,
    diagram,
    golden_text,
    natural,
    picture,
    said,
    sort_out,
)
from ledare.layout.tech import Tech
from ledare.pdk import pdk as pdk_lib

# The golden file in the source tree.
SOURCE = "framework_tests/golden/stick_pictures.txt"
TARGET = "//framework_tests:stick_pictures_test"


@dataclass(frozen=True)
class Compared:
    """A variant's two sides compared: what the picture says, what the
    diagram says, and their differences sorted by the kinds that
    `EXPECTED` pins for the variant."""

    label: str
    picture: frozenset[str]
    diagram: frozenset[str]
    sorted: Sorted

    def report(self) -> str:
        """Both sides whole, then the lines that no kind explains."""
        return "".join(
            [
                "The picture says:\n",
                *(f"  {line}\n" for line in sorted(self.picture, key=natural)),
                "The diagram says:\n",
                *(f"  {line}\n" for line in sorted(self.diagram, key=natural)),
                "Only one side says, and no kind that EXPECTED pins for "
                f"{self.label} explains:\n",
                *(f"  {line}\n" for line in self.sorted.unexplained),
            ]
        )


def compared(variant: stick_layouts.Variant) -> Compared | None:
    """`variant`'s picture and diagram compared; None where `UNPICTURED`
    names it, once its layout is found to draw no picture."""
    drawn = picture(variant)
    if (variant.block, variant.name) in UNPICTURED:
        assert drawn.expansion is None, (
            f"{variant.label}: a layout that UNPICTURED says draws none"
        )
        return None
    assert drawn.expansion is not None, f"{variant.label}: its layout draws no picture"
    (programs,) = _PROGRAMS
    conductors = Tech(pdk_lib.load(variant.pdk)).conductors
    ours = said(diagram(variant, _DIAGRAMS[variant.block], programs), conductors)
    theirs = said(drawn, conductors)
    return Compared(
        variant.label,
        theirs,
        ours,
        sort_out(variant.label, theirs - ours, ours - theirs, EXPECTED),
    )


_VARIANTS: list[stick_layouts.Variant] = []
_DIAGRAMS: dict[str, stick_layouts.Diagram] = {}
_PROGRAMS: list[stick_layouts.Programs] = []
_GOLDEN: list[str] = []


class StickPicturesTest(unittest.TestCase):
    def test_a_diagram_says_what_its_blocks_picture_says(self) -> None:
        pinned: dict[str, dict[str, tuple[str, ...]]] = {}
        for variant in _VARIANTS:
            with self.subTest(variant.label):
                found = compared(variant)
                if found is None:
                    continue
                if found.sorted.pinned:
                    pinned[found.label] = dict(found.sorted.pinned)
                if found.sorted.unexplained:
                    self.fail(found.report())
                self.assertEqual(
                    [
                        d.what
                        for d in EXPECTED
                        if found.label in d.variants
                        and d.what not in found.sorted.pinned
                    ],
                    [],
                    "kinds of difference that EXPECTED pins for the variant "
                    "and that it doesn't show",
                )
        with self.subTest("EXPECTED's variants"):
            self.assertEqual(
                sorted(
                    {label for d in EXPECTED for label in d.variants}
                    - {v.label for v in _VARIANTS}
                ),
                [],
                "variants that EXPECTED names and that the test doesn't compare",
            )
        with self.subTest(SOURCE):
            (golden,) = _GOLDEN
            old = Path(golden).read_text()
            new = golden_text(pinned)
            if old != new:
                self.fail(
                    "".join(
                        [
                            f"The pinned differences aren't {SOURCE}'s:\n",
                            *difflib.unified_diff(
                                old.splitlines(keepends=True),
                                new.splitlines(keepends=True),
                                "golden",
                                "compared",
                            ),
                            "If the change is intended, write them with\n",
                            f"  bazel run {TARGET} -- --update\n",
                        ]
                    )
                )


def _runfile(rlocation: str) -> str:
    files = runfiles.Create()
    assert files is not None
    found = files.Rlocation(rlocation)
    assert found is not None, rlocation
    return found


def _update() -> int:
    """Writes the golden file into the source tree, from the lines that
    the kinds pinned for each variant explain; nothing where a line is
    unexplained."""
    workspace = os.environ.get("BUILD_WORKSPACE_DIRECTORY")
    if not workspace:
        print("--update writes into the source tree: run it with bazel run")
        return 2
    pinned: dict[str, dict[str, tuple[str, ...]]] = {}
    unexplained = 0
    for variant in _VARIANTS:
        found = compared(variant)
        if found is None:
            continue
        if found.sorted.unexplained:
            print(found.report())
            unexplained += len(found.sorted.unexplained)
        if found.sorted.pinned:
            pinned[found.label] = dict(found.sorted.pinned)
    if unexplained:
        print(
            f"{unexplained} lines are explained by no kind that EXPECTED pins "
            f"for their variant: {SOURCE} is left as it is"
        )
        return 1
    Path(workspace, SOURCE).write_text(golden_text(pinned))
    print(f"Wrote {SOURCE}")
    return 0


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--stick_expand", required=True)
    parser.add_argument("--pdk-descriptors", required=True)
    parser.add_argument("--diagram", action="append", default=[])
    parser.add_argument("--variant", action="append", default=[])
    parser.add_argument("--golden", required=True)
    parser.add_argument("--update", action="store_true")
    args, rest = parser.parse_known_args()
    _PROGRAMS.append(
        stick_layouts.Programs(
            _runfile(args.stick_expand), _runfile(args.pdk_descriptors)
        )
    )
    for given in args.diagram:
        found = stick_layouts.Diagram.parse(given).located(_runfile)
        _DIAGRAMS[found.block] = found
    for given in args.variant:
        _VARIANTS.append(stick_layouts.Variant.parse(given).located(_runfile))
    _GOLDEN.append(_runfile(args.golden))
    if args.update:
        sys.exit(_update())
    unittest.main(argv=[sys.argv[0], *rest])


if __name__ == "__main__":
    main()
