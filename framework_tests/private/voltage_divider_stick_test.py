# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Ledare's stick diagrams, their expansion and the lowering on the
voltage divider (blocks/voltage_divider), which draws from its own
diagram, voltage_divider.stk: the counterparts on Stick of what its
pictures' test held (proposals/done/stick_blocks.md, "A port, steps 4 and 5"),
each drawn in the test's process as a tool draws the block
(ledare/layout/drawers/diagram_drawer.py, `DiagramLayout`), from the diagram or
from a copy changed in memory, at each chain that its targets declare on
each PDK:

- a row of resistors alone, placed natively, every other unit turned over
  so that each meets the next at the end they share, the last upright:
  R1 of 2 + 1, R0 and R2 of 2 + 2, as voltage_divider_procedural turns
  them, the one choice of both layouts that depends on the parameters; the
  native placement draws none of the routing's layers;
- no single cut in any variant: vss's strap to the body, where the
  pictures' parameters kept one cut on gf180mcuD at its landing and on
  sky130A's 2 + 1 at its column's via, holds two at both (the redundant
  cuts' check holds the drawn cells, and stick_expansions_golden the two
  cuts' statements);
- its labels renamed, so that their names sort the other way round, which
  draws the same cell, its widths and cuts included.

What its pictures' edit tools did has none (proposals/done/stick_blocks.md,
Acceptance, "The pictures' removal, step 7"). What it says elsewhere is
held elsewhere: its routing as expanded by stick_expansions_golden, the
cells that the harness lowers, with DRC and LVS, by
stick_voltage_divider_check_test_<pdk>, the expansions and declarations of
the build's actions by stick_chain_test, the points that its symmetry
statements leave without an image by stick_diagrams_test
(stick/voltage_divider_unpaired.commented.txt), and its own layout's rules, its pins
and a parent's connect of each, by the block's voltage_divider_layout_test.

    voltage_divider_stick_test --diagram=<rlocation> --descriptors=<rlocation>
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

from blocks.voltage_divider.voltage_divider_pb2 import VoltageDividerParameters
from ledare import block as block_lib
from ledare.layout.drawers import diagram_drawer
from ledare.layout.stick import diagram
from ledare.pdk import testing as pdk_testing

VOLTAGE_DIVIDER = block_lib.load("//blocks/voltage_divider:voltage_divider")
VOLTAGE_DIVIDER_UNITS2_2 = block_lib.load(
    "//blocks/voltage_divider:voltage_divider_units2_2"
)
voltage_divider = VOLTAGE_DIVIDER.generator

_BLOCK = "//blocks/voltage_divider:voltage_divider"
_PDKS = VOLTAGE_DIVIDER.processes

# The units turned over, by target: every other one, the last upright.
_TURNED = {"voltage_divider": {"R1"}, "voltage_divider_units2_2": {"R0", "R2"}}

# The targets whose parameters the test reads, from their descriptions.
_TARGETS = {
    "voltage_divider": VOLTAGE_DIVIDER,
    "voltage_divider_units2_2": VOLTAGE_DIVIDER_UNITS2_2,
}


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


def params(target: str, pdk: str) -> VoltageDividerParameters:
    return _TARGETS[target].parameters(pdk, VoltageDividerParameters)


def _text() -> str:
    """The block's diagram."""
    return _Files.diagram.read_text()


def _layout(text: str | None = None) -> diagram_drawer.DiagramLayout:
    """What draws the block from its diagram, or from `text` in its place,
    saved under the diagram's name, which its diagnostics name."""
    path = _Files.diagram
    if text is not None:
        directory = Path(tempfile.mkdtemp(dir=_Files.copies))
        path = directory / "voltage_divider.stk"
        path.write_text(text)
    return diagram_drawer.DiagramLayout(
        voltage_divider,
        diagram.Diagram(path, _Files.descriptors, tuple(_PDKS), _BLOCK),
        _Files.programs,
    )


@functools.cache
def _drawn(target: str, pdk: str) -> diagram_drawer.DrawnLayout:
    """The block drawn from its diagram at `target`'s parameters on `pdk`."""
    return _layout().draw(params(target, pdk), pdk_testing.load(pdk))


def _variants() -> list[tuple[str, str]]:
    return [(target, pdk) for target in _TARGETS for pdk in _PDKS]


class RowTest(unittest.TestCase):
    def test_drawn_on_a_native_row_every_other_unit_turned(self) -> None:
        # One row of resistors, `chain`, the units in the order of the
        # chain, each placed once; a unit is turned over where its terminal
        # a stands below its b, as the diagram's `turned` writes for each
        # chain.
        for target, pdk in _variants():
            with self.subTest(target=target, pdk=pdk):
                p = params(target, pdk)
                layout = _drawn(target, pdk)
                native = layout.rows
                assert native is not None
                names = [f"R{k}" for k in range(p.top_units + p.bottom_units)]
                self.assertEqual(layout.strips, {name: 1 for name in names})
                (row,) = native.rows
                terminals = {c.name: c for c in row.contacts if c.kind == "terminal"}
                over = set()
                for name in names:
                    a = terminals.get(f"{row.name}.{name}.a")
                    b = terminals.get(f"{row.name}.{name}.b")
                    assert a is not None and b is not None
                    if a.shape.rect.cy < b.shape.rect.cy:
                        over.add(name)
                self.assertEqual(over, _TURNED[target])
                self.assertFalse(any(s.layer in ("m2", "via1") for s in native.shapes))


class CutsTest(unittest.TestCase):
    def test_the_diagram_states_no_single_cut(self) -> None:
        # vss's strap to the body lands on it with two cuts side by side on
        # gf180mcuD, `via(body, cuts = "two_x" if gf180 else None)`, and
        # meets vss's column with two one above the other on sky130A,
        # `via(vss_pin, cuts = None if gf180 else "two_y")`, where the
        # pictures' parameters kept one cut at each: no variant states one.
        for target, pdk in _variants():
            with self.subTest(target=target, pdk=pdk):
                self.assertEqual(_drawn(target, pdk).cell.single_cuts, [])


# A label, `name :=`, outside the diagram's strings.
_LABEL = re.compile(r"\b([A-Za-z_]\w*)\s*:=")

# A string of the diagram's: a net, a layer, a pattern or a reason.
_STRING = re.compile(r'"[^"]*"')


def _relabelled(text: str) -> str:
    """`text` with each of its labels renamed, wherever it names one
    outside a string, so that the names sort the other way round."""
    labels = sorted(set(_LABEL.findall(text)))
    renamed = {label: f"z{len(labels) - k:03d}" for k, label in enumerate(labels)}
    word = re.compile(r"\b(" + "|".join(map(re.escape, labels)) + r")\b")
    parts = []
    start = 0
    for string in _STRING.finditer(text):
        parts.append(word.sub(lambda m: renamed[m[1]], text[start : string.start()]))
        parts.append(string[0])
        start = string.end()
    parts.append(word.sub(lambda m: renamed[m[1]], text[start:]))
    return "".join(parts)


class NamesTest(unittest.TestCase):
    def test_relabelled_diagram_draws_the_same(self) -> None:
        # The diagram's labels renamed so that their names sort the other
        # way round, which names every object of the graph otherwise, its
        # row, its body and its columns, and the vias that its cuts name
        # with them, draw the same cell, the widths that its statements give
        # the nets included.
        relabelled = _relabelled(_text())
        self.assertNotEqual(relabelled, _text())
        layout = _layout(relabelled)
        for target, pdk in _variants():
            with self.subTest(target=target, pdk=pdk):
                drawn = layout.draw(params(target, pdk), pdk_testing.load(pdk))
                self.assertEqual(
                    drawn.cell.fingerprint(), _drawn(target, pdk).cell.fingerprint()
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
