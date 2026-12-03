# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Ledare's stick diagrams, their expansion and the lowering on the mirror
bank (blocks/mirror_bank), which draws from its own diagram,
mirror_bank.stk: the counterparts on Stick of what its picture's test held
(proposals/done/stick_blocks.md, "A port, steps 4 and 5"), each drawn in the
test's process as a tool draws the block
(ledare/layout/drawers/diagram_drawer.py, `DiagramLayout`), from the diagram
or from a copy changed in memory:

- its rows, a dummy at each end of each, placed natively, which draw none
  of the routing's layers;
- its shield, which the front end checks against the diagram, refusing
  the swap of ibias's column with the shield on its left (`finish`'s
  refusal of another net's metal between ibias's column and a shield in
  the drawn cell is stated_techniques_test's);
- a `mirror_y` over the middle rows alone, which the expansion refuses, as
  the array's members stand in all six rows in unequal shares;
- the gaps that the lowering derives, each other's images top to bottom
  at the qualification's 3.6 um units too;
- outc's and outd's columns swapped in the text, which draws, each net's
  wires on its own column and its pin with it;
- its labels renamed, so that their names sort the other way round, which
  draws the same cell.

What it says elsewhere is held elsewhere: its routing as expanded by
stick_expansions_golden, the cells that the harness lowers, with DRC and
LVS, by stick_mirror_bank_check_test_<pdk>, the expansions and
declarations of the build's actions by stick_chain_test, its cells at its
derived gaps against those gaps, its rooms and its orders pinned by
derived_gaps_test, the points that
its symmetry statements leave without an image by stick_diagrams_test
(stick/mirror_bank_unpaired.commented.txt), and its layout's cells, with the orders
that the lowering completed, by the block's own golden.

    mirror_bank_stick_test --diagram=<rlocation> --descriptors=<rlocation>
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

from blocks.mirror_bank.mirror_bank_pb2 import MirrorBankParameters
from ledare import block as block_lib
from ledare.layout.drawers import diagram_drawer
from ledare.layout.stick import diagram
from ledare.pdk import testing as pdk_testing

MIRROR_BANK = block_lib.load("//blocks/mirror_bank:mirror_bank")
mirror_bank = MIRROR_BANK.generator

_BLOCK = "//blocks/mirror_bank:mirror_bank"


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


def params(name: str) -> MirrorBankParameters:
    return MIRROR_BANK.parameters(name, MirrorBankParameters)


def _text() -> str:
    """The block's diagram."""
    return _Files.diagram.read_text()


def _changed(old: str, new: str) -> str:
    """The diagram with its one `old` written `new`."""
    text = _text()
    assert text.count(old) == 1, old
    return text.replace(old, new)


def _layout(text: str | None = None) -> diagram_drawer.DiagramLayout:
    """What draws the block from its diagram, or from `text` in its place,
    saved under the diagram's name, which its diagnostics name."""
    path = _Files.diagram
    if text is not None:
        directory = Path(tempfile.mkdtemp(dir=_Files.copies))
        path = directory / "mirror_bank.stk"
        path.write_text(text)
    return diagram_drawer.DiagramLayout(
        mirror_bank,
        diagram.Diagram(path, _Files.descriptors, tuple(MIRROR_BANK.processes), _BLOCK),
        _Files.programs,
    )


@functools.cache
def _drawn(name: str) -> diagram_drawer.DrawnLayout:
    """The block drawn from its diagram on `name`, at its parameters."""
    return _layout().draw(params(name), pdk_testing.load(name))


def _gaps(layout: diagram_drawer.DrawnLayout) -> tuple[int, ...]:
    """The gaps between `layout`'s rows, from the top, in nm."""
    native = layout.rows
    assert native is not None
    return tuple(
        upper.envelope.y0 - lower.envelope.y1
        for upper, lower in zip(native.rows, native.rows[1:])
    )


# The columns' lines, which the tests below swap.
_SHIELD_LEFT = '                shield_left := column("vss"),\n'
_IBIAS = '                ibias := column("ibias", pin = [ibias_r1, ibias_r0]),\n'
_OUTC = '                outc := column("outc", pin = True),\n'
_OUTD = '                outd := column("outd", pin = True),\n'


class BankRowsTest(unittest.TestCase):
    def test_drawn_on_native_rows(self) -> None:
        # Native rows with a dummy at each end, tied where the rows end on
        # vss, and the routing lowered from the expansion: the native
        # placement draws none of the routing's layers.
        for name in MIRROR_BANK.processes:
            with self.subTest(pdk=name):
                layout = _drawn(name)
                native = layout.rows
                assert native is not None
                self.assertEqual(sum(d.mosfet.fingers for d in layout.cell.dummies), 12)
                self.assertFalse(
                    any(s.layer in ("m2", "m3", "via1", "via2") for s in native.shapes)
                )


class BankShieldTest(unittest.TestCase):
    def test_a_swap_of_its_columns_breaks_its_shield(self) -> None:
        # ibias's column swapped with the shield on its left stands
        # outermost, with no vss column on its left: the front end refuses
        # the diagram before any row is declared.
        swapped = _changed(_SHIELD_LEFT + _IBIAS, _IBIAS + _SHIELD_LEFT)
        with self.assertRaises(diagram.DiagramError) as raised:
            _layout(swapped).draw(params("gf180mcuD"), pdk_testing.load("gf180mcuD"))
        self.assertEqual(raised.exception.stage, "declarations")
        self.assertEqual(
            str(raised.exception),
            f"{_BLOCK}: its stick diagram fails in the variant:\n"
            'mirror_bank.stk:140:9: "vss" doesn\'t shield `ibias`: nothing of "vss" '
            "stands at its left on m3 at `t_ibias_r5` that the written order binds "
            "(in mirror_bank on gf180mcuD)\n"
            '        shield("ibias", by = "vss"),\n'
            "        ^^^^^^^^^^^^^^^^^^^^^^^^^^^",
        )


class BankSymmetryTest(unittest.TestCase):
    def test_a_declaration_over_part_of_the_array(self) -> None:
        # The array's members stand in all six rows, in unequal shares, and
        # its gaps are the lowering's: a mirror_y of the middle rows alone
        # would let the gaps that it derives put the middle pair off the
        # array's middle, so the expansion refuses it.
        middle = _changed(
            "                mirror_y(),\n",
            "                mirror_y(within = [r3, r2]),\n",
        )
        with self.assertRaises(diagram.DiagramError) as raised:
            _layout(middle).draw(params("gf180mcuD"), pdk_testing.load("gf180mcuD"))
        self.assertEqual(raised.exception.stage, "expansion")
        self.assertEqual(
            str(raised.exception),
            f"{_BLOCK}: Stick's expansion refuses its diagram on the rows placed:\n"
            "mirror_bank.stk:26:17: M0/M1/M2/M3/M4 stand in rows `r5` to `r0` in "
            "unequal shares, and the lowering derives the gaps r5 to r4, r4 to "
            "tap2, tap2 to r3, r2 to tap1, tap1 to r1, r1 to r0, which could move "
            "the members' centroids apart, as no symmetry statement pairs each "
            "with an image that moves them back: state those gaps (`exact_gap`), "
            "or place each member alike in each row and its image and state "
            "`mirror_y` (or `half_turn`) within [r5, r0] over points drawn alike, "
            "which keeps the gaps that it derives each other's images (in "
            "mirror_bank on gf180mcuD)\n"
            "                r5 := row(\n"
            "                ^^^^^^^^^^",
        )

    def test_derived_gaps_keep_the_array_symmetric(self) -> None:
        # The diagram states the array's symmetry top to bottom (its
        # mirror_y), so that the gaps that the lowering derives read the
        # same from the top as from the bottom, the rows' centroids at the
        # array's middle, at the qualification's unit widths too: a
        # picture's 3.6 um units on gf180mcuD once derived the middle pair
        # 35 nm nearer one tap row without it, and the matching test's
        # common centroid failed. On sky130A the middle tap rows hold two
        # rows of contacts each, which the channels beside them widen for;
        # and the second gap from each end is 440 nm, where the rows' span's
        # strict order took 350, as the lowering's lengths trade height for
        # the cell's width (proposals/done/lowering_objective.md, step 7).
        derived = {
            "gf180mcuD": (925, 1150, 925, 480, 2600, 480, 925, 1150, 925),
            "sky130A": (200, 440, 170, 170, 675, 170, 170, 440, 200),
        }
        for name, gaps in derived.items():
            with self.subTest(pdk=name):
                p = params(name)
                p.unit.w.nm = 3600
                found = _gaps(_layout().draw(p, pdk_testing.load(name)))
                self.assertEqual(found, found[::-1])
                self.assertEqual(found, gaps)


class BankColumnsTest(unittest.TestCase):
    def test_swapped_output_columns_draw(self) -> None:
        # outc's and outd's columns swapped in the text: each row's wires of
        # outc and outd still reach their own net's column, which `finish`
        # holds, and each net's pin goes along with its column.
        swapped = _changed(_OUTC + _OUTD, _OUTD + _OUTC)
        pdk = pdk_testing.load("gf180mcuD")
        layout = _layout(swapped).draw(params(pdk.name), pdk)
        pins = {pin.net: pin.rect for pin in layout.cell.pins}
        self.assertLess(pins["outd"].x1, pins["outc"].x0)
        drawn = {pin.net: pin.rect for pin in _drawn(pdk.name).cell.pins}
        self.assertLess(drawn["outc"].x1, drawn["outd"].x0)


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


class BankNamesTest(unittest.TestCase):
    def test_relabelled_diagram_draws_the_same(self) -> None:
        # The diagram's labels renamed so that their names sort the other
        # way round, which names every object of the graph otherwise, draw
        # the same cell.
        relabelled = _relabelled(_text())
        self.assertNotEqual(relabelled, _text())
        for name in MIRROR_BANK.processes:
            with self.subTest(pdk=name):
                layout = _layout(relabelled).draw(params(name), pdk_testing.load(name))
                self.assertEqual(
                    layout.cell.fingerprint(), _drawn(name).cell.fingerprint()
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
