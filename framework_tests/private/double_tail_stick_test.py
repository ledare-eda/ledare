# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Ledare's stick diagrams, their expansion and the lowering on the double
tail (blocks/double_tail), which draws from its own diagram,
double_tail.stk: the counterparts on Stick of what its pictures' test held
(proposals/done/stick_blocks.md, "A port, steps 4 and 5"), each drawn in the
test's process as a tool draws the block
(ledare/layout/drawers/diagram_drawer.py, `DiagramLayout`), from the diagram
or from a copy changed in memory, on both PDKs, and in both its
constructions, with the dummy switches, as the parameters choose them, and
without, as a variant that clears `dummy_switches` draws it:

- the feedback's crossing, which its half turn holds: its turns T and U,
  and the free ends of outp's m4 on `high` and of outn's on `low`, stand
  at each other's images, and each output's m4 passes over its own side's
  clkb riser on both lines, as the pictures drew it (the block's README,
  "The picture's crossing");
- its labels renamed, so that their names sort the other way round, which
  draws the same cell, as the pictures' relabelled columns and lines did.

What it says elsewhere is held elsewhere: the points that its symmetry
statements leave without an image, the crossing's vias on N and P, as the
pictures' `Expansion.asymmetric` listed them, and the ends of W's pin, by
stick_diagrams_test (stick/double_tail_unpaired.commented.txt); its routing as
expanded, its orders among it, by stick_expansions_golden; the cell that
the harness lowers, with DRC and LVS, by stick_double_tail_check_test_*;
the expansions and declarations of the build's actions by
stick_chain_test; its cell at its derived gaps against those gaps stated
by derived_gaps_test; its layouts drawn with the order completion
perturbed by its proof's soundness test; its pins and the construction
without the dummy switches by the block's own layout test; and its
layout's cell by the block's own golden. What only the pictures had, the
explanation of their crossing and the edits that their tools accept, went
with them.

    double_tail_stick_test --diagram=<rlocation> --descriptors=<rlocation>
        --stick-declarations=<rlocation> --stick-expand=<rlocation>
        --pdk-descriptors=<rlocation>
"""

from __future__ import annotations

import argparse
import functools
import re
import sys
import tempfile
import unittest
from pathlib import Path

from python.runfiles import runfiles

from blocks.double_tail.double_tail_pb2 import DoubleTailParameters
from ledare import block as block_lib
from ledare.layout.drawers import diagram_drawer
from ledare.layout.stick import diagram
from ledare.pdk import testing as pdk_testing

DOUBLE_TAIL = block_lib.load("//blocks/double_tail:double_tail")
double_tail = DOUBLE_TAIL.generator

_PDKS = DOUBLE_TAIL.processes
# The diagram's two constructions: with the dummy switches, as the
# parameters choose them, and without.
_DUMMIES = (True, False)
_BLOCK = "//blocks/double_tail:double_tail"


def _runfile(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


class _Files:
    """The test's files, from its arguments, and a directory for the
    diagram's changed copies."""

    diagram: Path
    descriptors: Path
    programs: diagram.Programs
    copies: Path


def _text() -> str:
    """The block's diagram."""
    return _Files.diagram.read_text()


def _layout(text: str | None = None) -> diagram_drawer.DiagramLayout:
    """What draws the block from its diagram, or from `text` in its place,
    saved under the diagram's name, which its diagnostics name."""
    path = _Files.diagram
    if text is not None:
        directory = Path(tempfile.mkdtemp(dir=_Files.copies))
        path = directory / "double_tail.stk"
        path.write_text(text)
    return diagram_drawer.DiagramLayout(
        double_tail,
        diagram.Diagram(path, _Files.descriptors, tuple(_PDKS), _BLOCK),
        _Files.programs,
    )


def _parameters(pdk: str, dummies: bool) -> DoubleTailParameters:
    """The block's parameters on `pdk`, with its dummy switches where
    `dummies`, else with them cleared, as a variant that clears them."""
    p = DOUBLE_TAIL.parameters(pdk, DoubleTailParameters)
    if not dummies:
        p.ClearField("dummy_switches")
    return p


@functools.cache
def _drawn(pdk: str, dummies: bool) -> diagram_drawer.DrawnLayout:
    """The block drawn from its diagram on `pdk`, with its dummy switches
    or without, with what the lowering drew."""
    return _layout().drawn(_parameters(pdk, dummies), pdk_testing.load(pdk))


def _x(pdk: str, dummies: bool) -> dict[str, int]:
    """Where the lowering stood each point of the graph across, in nm, by
    its name."""
    return {name: x for name, x, _ in _drawn(pdk, dummies).lowered.points}


class DoubleTailCrossingTest(unittest.TestCase):
    def test_the_crossing_turns_about_the_axis(self) -> None:
        # The half turn holds the turns T and U, and the free end of outp's
        # m4 on high and of outn's on low, at each other's images across the
        # axis, x 0.
        for pdk in _PDKS:
            for dummies in _DUMMIES:
                with self.subTest(pdk=pdk, dummies=dummies):
                    x = _x(pdk, dummies)
                    self.assertEqual(x["t@high"], -x["u@low"])
                    self.assertEqual(x["t@low"], -x["u@high"])
                    self.assertEqual(x["high.outp.o.right"], -x["low.outn.end.left"])

    def test_each_output_passes_its_own_sides_clkb_riser_on_both_lines(
        self,
    ) -> None:
        # outp's m4 runs from its trunk O on both lines, to its free end on
        # high and to P on low, past K, its side's clkb riser; outn's from
        # its trunk Q, to N on high and to its free end on low, past L.
        for pdk in _PDKS:
            for dummies in _DUMMIES:
                with self.subTest(pdk=pdk, dummies=dummies):
                    x = _x(pdk, dummies)
                    k, l = x["k@t_gates"], x["l@t_gates"]
                    self.assertLess(x["o@high"], k)
                    self.assertLess(k, x["high.outp.o.right"])
                    self.assertLess(x["o@low"], k)
                    self.assertLess(k, x["n@low"])
                    self.assertLess(x["p@high"], l)
                    self.assertLess(l, x["q@high"])
                    self.assertLess(x["low.outn.end.left"], l)
                    self.assertLess(l, x["q@low"])


# A label's definition, `name := ...`, and a string, which renaming leaves
# alone.
_LABEL = re.compile(r"\b([A-Za-z_]\w*)\s*:=")
_STRING = re.compile(r'"""[\s\S]*?"""|"[^"]*"')


def _relabelled(text: str) -> str:
    """`text` with each of its labels renamed, wherever it names one
    outside a string, so that their names sort the other way round: the
    column P's label, `p`, but not the word `p()`."""
    labels = sorted(set(_LABEL.findall(text)))
    renamed = {label: f"z{len(labels) - k:03d}" for k, label in enumerate(labels)}
    # A name before `(` is a word of the format, as `p()`, never a label.
    word = re.compile(r"\b(" + "|".join(map(re.escape, labels)) + r")\b(?!\()")
    parts = []
    start = 0
    for string in _STRING.finditer(text):
        parts.append(word.sub(lambda m: renamed[m[1]], text[start : string.start()]))
        parts.append(string[0])
        start = string.end()
    parts.append(word.sub(lambda m: renamed[m[1]], text[start:]))
    return "".join(parts)


class DoubleTailNamesTest(unittest.TestCase):
    def test_relabelled_diagram_draws_the_same(self) -> None:
        # The diagram's labels renamed so that their names sort the other
        # way round, which names every object of the graph otherwise, the
        # crossing's columns and its labelled vias among them, draw the
        # same cell, as the pictures' columns and lines relabelled did.
        relabelled = _layout(_relabelled(_text()))
        self.assertNotEqual(_relabelled(_text()), _text())
        for pdk in _PDKS:
            for dummies in _DUMMIES:
                with self.subTest(pdk=pdk, dummies=dummies):
                    drawn = relabelled.draw(
                        _parameters(pdk, dummies), pdk_testing.load(pdk)
                    )
                    self.assertEqual(
                        drawn.cell.fingerprint(),
                        _drawn(pdk, dummies).cell.fingerprint(),
                    )


def main(argv: list[str]) -> None:
    p = argparse.ArgumentParser()
    p.add_argument("--diagram", required=True)
    p.add_argument("--descriptors", required=True)
    p.add_argument("--stick-declarations", required=True)
    p.add_argument("--stick-expand", required=True)
    p.add_argument("--pdk-descriptors", required=True)
    p.add_argument("--draw", required=True)
    args, rest = p.parse_known_args(argv[1:])
    _Files.diagram = _runfile(args.diagram)
    _Files.descriptors = _runfile(args.descriptors)
    _Files.programs = diagram.Programs(
        _runfile(args.stick_declarations),
        _runfile(args.stick_expand),
        _runfile(args.pdk_descriptors),
        _runfile(args.draw),
    )
    with tempfile.TemporaryDirectory() as copies:
        _Files.copies = Path(copies)
        ran = unittest.main(argv=[argv[0], *rest], exit=False)
    sys.exit(not ran.result.wasSuccessful())


if __name__ == "__main__":
    main(sys.argv)
