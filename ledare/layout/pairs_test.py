# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests schematic pair checks against native rows placed through the Rust
stick pipeline (`stick_declarations`, `place_rows`, `draw --placed`) and
`rows.inputs.check_pairs`: rows with an axis mirror the schematic's symmetric
and mirrored pairs, the schematic declares the pairs that they mirror, and a
problem of a row names its diagram's line and declaration (moved from
`ledare/layout/layout_test.py`'s `PairsTest` and
`NativeRowsTest.test_native_rows_keep_schematic_pair_checks`)."""

from __future__ import annotations

import re
import tempfile
import unittest
from pathlib import Path

from ledare import units
from ledare.layout import placed_rows_testing
from ledare.layout.errors import LayoutError
from ledare.layout.model import part_pb2
from ledare.layout.rows import inputs, native, placement_pb2, testing
from ledare.layout.rows.declarations import RowsError
from ledare.pdk import pdk as pdk_lib
from ledare.schematic.intents import (
    Mirrored,
    ParasiticSymmetry,
    Symmetric,
    moderate_match,
    precise_match,
)
from ledare.schematic.schematic import Block, Netlist, ground, inp, out, supply

_DESCRIPTORS = "_main/ledare/layout/stick/cases/cases_descriptors.binpb"


def _resistor_loaded(pdk: pdk_lib.Pdk, mirrored_bias: bool) -> Block:
    """A differential pair M1, M2 with resistor loads R1, R2, which the
    rows don't draw, and no symmetric pairs declared; its tail is M0,
    or, if `mirrored_bias`, M6 of a current mirror with its diode M5, a
    mirrored pair."""
    core = pdk.device_class("core")
    nmos = core.nmos(w=1000, l=core.min_length_nm, fingers=2)
    resistor = pdk.resistor_class("poly_high").resistor(l=units.um(5))
    netlist = Netlist()
    if mirrored_bias:
        netlist.add("M5", nmos, d="bias", g="bias", s="vss", b="vss")
        netlist.add("M6", nmos, d="t", g="bias", s="vss", b="vss")
    else:
        netlist.add("M0", nmos, d="t", g="bias", s="vss", b="vss")
    netlist.add("M1", nmos, d="x", g="inp", s="t", b="vss")
    netlist.add("M2", nmos, d="y", g="inn", s="t", b="vss")
    netlist.add("R1", resistor, a="vdd", b="x", body="vss")
    netlist.add("R2", resistor, a="vdd", b="y", body="vss")
    if mirrored_bias:
        netlist.add_intents(Mirrored(("M5", "M6")), ParasiticSymmetry())
    ports = [inp("inp"), inp("inn"), inp("bias"), out("x"), out("y")]
    return netlist.build("loaded", [*ports, supply("vdd"), ground("vss")])


def _cascoded(pdk: pdk_lib.Pdk, mirrored: bool) -> Block:
    """A differential pair M1, M2 on tail M0, with cascodes M3, M4 and
    resistor loads R1, R2, and no symmetric pairs declared; M1 and M2 a
    mirrored pair if `mirrored`."""
    core = pdk.device_class("core")
    nmos = core.nmos(w=1000, l=core.min_length_nm, fingers=2)
    resistor = pdk.resistor_class("poly_high").resistor(l=units.um(5))
    netlist = Netlist()
    netlist.add("M0", nmos, d="t", g="bias", s="vss", b="vss")
    netlist.add("M1", nmos, d="a", g="inp", s="t", b="vss")
    netlist.add("M2", nmos, d="b", g="inn", s="t", b="vss")
    netlist.add("M3", nmos, d="x", g="bias", s="a", b="vss")
    netlist.add("M4", nmos, d="y", g="bias", s="b", b="vss")
    netlist.add("R1", resistor, a="vdd", b="x", body="vss")
    netlist.add("R2", resistor, a="vdd", b="y", body="vss")
    if mirrored:
        netlist.add_intents(Mirrored(("M1", "M2")), ParasiticSymmetry())
    ports = [inp("inp"), inp("inn"), inp("bias"), out("x"), out("y")]
    return netlist.build("cascoded", [*ports, supply("vdd"), ground("vss")])


def _differential(
    pdk: pdk_lib.Pdk,
    load: bool,
    pairs: bool,
    mirrored: bool = False,
    grouped: bool = False,
) -> Block:
    """A differential pair M1, M2 on tail M0, declared a symmetric pair if
    `pairs`; with a current mirror load M3, M4 if `load`, which makes the
    circuit asymmetric (M3 is its diode), and with the pair and the load
    declared mirrored pairs if `mirrored`, or match groups of two if
    `grouped`."""
    core = pdk.device_class("core")
    nmos = core.nmos(w=1000, l=core.min_length_nm, fingers=2)
    netlist = Netlist()
    netlist.add("M0", nmos, d="t", g="bias", s="vss", b="vss")
    netlist.add("M1", nmos, d="x", g="inp", s="t", b="vss")
    netlist.add("M2", nmos, d="y", g="inn", s="t", b="vss")
    if load:
        netlist.add("M3", nmos, d="x", g="x", s="vss", b="vss")
        netlist.add("M4", nmos, d="y", g="x", s="vss", b="vss")
    if pairs:
        netlist.add_intents(Symmetric(("M1", "M2")), ParasiticSymmetry())
    if mirrored:
        netlist.add_intents(Mirrored(("M1", "M2")), ParasiticSymmetry())
        netlist.add_intents(Mirrored(("M3", "M4")), ParasiticSymmetry())
    if grouped:
        netlist.add_intents(*precise_match(("M1", "M2")))
        netlist.add_intents(*moderate_match(("M3", "M4")))
    ports = [inp("inp"), inp("inn"), inp("bias"), out("y"), ground("vss")]
    return netlist.build("differential", ports + ([] if load else [out("x")]))


def _placed(block: Block, pdk: pdk_lib.Pdk, picture: str) -> None:
    """`block`'s rows of `picture`, each turned up, named after its line
    ("line1"), placed through `stick_declarations` and `place_rows`, whose
    refusals name `pairs.stk`'s lines."""
    descriptors = placed_rows_testing.runfile(_DESCRIPTORS)
    with tempfile.TemporaryDirectory() as directory:
        placed_rows_testing.prepare_stick(
            Path(directory),
            block,
            pdk,
            label="//ledare/layout:pairs",
            descriptors=descriptors,
            text=placed_rows_testing.picture(picture, sd="up"),
            name="pairs.stk",
        )


class PairsTest(unittest.TestCase):
    """Rows with an axis mirror the schematic's symmetric and mirrored
    pairs, and the schematic declares the pairs that they mirror; a
    problem of a row names its source and its declaration."""

    def setUp(self) -> None:
        self.pdk = pdk_lib.load("sky130A")

    def _place(
        self,
        picture: str,
        load: bool = False,
        pairs: bool = True,
        mirrored: bool = False,
    ) -> None:
        """Places the rows of `picture`, each turned up, named after its
        line ("line1"), as a stick diagram of rows alone placed as the
        drawing step places it (`_placed`)."""
        _placed(_differential(self.pdk, load, pairs, mirrored), self.pdk, picture)

    def _fails(self, message: str, picture: str, **kwargs: bool) -> None:
        """A refusal of `message`, "line N: <row>: <problem>", the row as
        declared and the problem, at the diagram's line of the row, the
        picture's line N: `placed_rows_testing.picture` writes the rows one a
        line from the diagram's line 9, so a picture of no blank or comment
        line holds its line N's row at the diagram's line 8 + N."""
        number, _, declared = message.partition(": ")
        line = 8 + int(number.removeprefix("line "))
        with self.assertRaisesRegex(
            LayoutError, rf"pairs\.stk:{line}: " + re.escape(declared)
        ):
            self._place(picture, **kwargs)

    def test_pairs_mirrored(self) -> None:
        self._place("M1 | M2\nM0 | M0\ntap vss")

    def test_rows_without_an_axis_are_not_checked(self) -> None:
        """Such as a common centroid row."""
        self._place("M1 M2 M2 M1\nM0\ntap vss")

    def test_a_pair_must_be_mirrored(self) -> None:
        self._fails(
            'line 1: row("M1 M2", sd="up", name="line1"): the schematic pairs M1 '
            "with M2, but M1 is in no row with an axis",
            "M1 M2\nM0 | M0\ntap vss",
        )

    def test_a_paired_device_is_not_on_the_axis(self) -> None:
        self._fails(
            'line 1: row("M1 M2 | M2 M1", sd="up", name="line1"): M1 is on the '
            "axis, but the schematic pairs it with M2",
            "M1 M2 | M2 M1\nM0 | M0\ntap vss",
        )

    def test_a_paired_device_is_mirrored_to_its_pair(self) -> None:
        self._fails(
            'line 1: row("M1 | M0", sd="up", name="line1"): M1 is mirrored to M0, '
            "but the schematic pairs it with M2",
            "M1 | M0\nM2\ntap vss",
        )

    def test_a_problem_names_the_line_of_its_row(self) -> None:
        """Of the row that the device is first in, at the diagram's line of
        that row, which isn't the first row's; each row named after its
        picture's line, which a blank line or a comment above puts on a line
        other than its index among the rows plus one. The diagram that
        `placed_rows_testing.picture` writes holds its rows from its line 9,
        one a line."""
        cases = {
            "tap vss\n\nM1 M2\nM0 | M0": (
                'pairs.stk:10: row("M1 M2", sd="up", name="line3"): the schematic '
                "pairs M1 with M2, but M1 is in no row with an axis; pairs.stk:10: "
                'row("M1 M2", sd="up", name="line3"): the schematic pairs M2 with '
                "M1, but M2 is in no row with an axis"
            ),
            "# the tail\nM0 | M0\n\nM1 M2 | M2 M1\ntap vss": (
                'pairs.stk:10: row("M1 M2 | M2 M1", sd="up", name="line4"): M1 is '
                "on the axis, but the schematic pairs it with M2; pairs.stk:10: "
                'row("M1 M2 | M2 M1", sd="up", name="line4"): M2 is on the axis, '
                "but the schematic pairs it with M1"
            ),
            "tap vss\n# M1 mirrored to the tail\nM1 | M0\nM2": (
                'pairs.stk:10: row("M1 | M0", sd="up", name="line3"): M1 is mirrored '
                "to M0, but the schematic pairs it with M2; pairs.stk:11: "
                'row("M2", sd="up", name="line4"): the schematic pairs M2 with M1, '
                "but M2 is in no row with an axis"
            ),
        }
        for picture, message in cases.items():
            with self.subTest(picture=picture):
                with self.assertRaisesRegex(LayoutError, f": {re.escape(message)}$"):
                    self._place(picture)

    def test_a_symmetry_must_be_declared(self) -> None:
        with self.assertRaisesRegex(
            LayoutError,
            r": the rows mirror \(M1, M2\), which is a symmetry of the circuit: "
            "declare them as symmetric pairs in the schematic; add "
            r"ParasiticSymmetry\(\) to require equal parasitics$",
        ):
            self._place("M1 | M2\nM0 | M0\ntap vss", pairs=False)

    def test_a_symmetry_with_parts_drawn_elsewhere(self) -> None:
        """The loads aren't in the rows, but the pair's mirror image needs
        them paired too."""
        block = _resistor_loaded(self.pdk, mirrored_bias=False)
        with self.assertRaisesRegex(
            LayoutError,
            r"the rows mirror \(M1, M2\), which with \(R1, R2\) is a "
            "symmetry of the circuit: declare them",
        ):
            _placed(block, self.pdk, "M1 | M2\nM0 | M0\ntap vss")

    def test_a_symmetry_beside_a_pair_mirrored_for_matching(self) -> None:
        """The bias's current mirror is mirrored only to match it, which
        doesn't make the differential pair any less a symmetry."""
        block = _resistor_loaded(self.pdk, mirrored_bias=True)
        with self.assertRaisesRegex(
            LayoutError,
            r"the rows mirror \(M1, M2\), which with \(R1, R2\) is a "
            r"symmetry of the circuit: declare them as symmetric pairs in the "
            r"schematic; add ParasiticSymmetry\(\) to require equal parasitics$",
        ):
            _placed(block, self.pdk, "M1 | M2\nM5 | M6\ntap vss")

    def test_a_mirrored_pair_that_is_a_symmetry(self) -> None:
        """A pair declared mirrored, but which is a symmetry with the
        cascodes that the rows mirror and the loads drawn elsewhere,
        must be declared symmetric, so that validation checks it. (With the
        cascodes their own mirror images, validation finds no symmetry.)"""
        block = _cascoded(self.pdk, mirrored=True)
        with self.assertRaisesRegex(
            RowsError,
            r"^the rows mirror \(M1, M2\), \(M3, M4\), which with \(R1, R2\) "
            "is a symmetry of the circuit: declare them as symmetric pairs in "
            "the schematic, not as mirrored ones",
        ):
            inputs.check_pairs(
                block.package,
                block.module,
                testing.rows_of("M3 | M4\nM1 | M2\nM0 | M0\ntap vss"),
            )

    def test_rows_without_an_axis_are_their_own_mirror_images(self) -> None:
        """The cascodes' common centroid row isn't mirrored, so they are no
        pairs, and neither, then, are M1 and M2 a symmetric pair: the
        rows mirror them only to match them."""
        rows = testing.rows_of("M3 M4 M4 M3\nM1 | M2\nM0 | M0\ntap vss")
        mirrored = _cascoded(self.pdk, mirrored=True)
        inputs.check_pairs(mirrored.package, mirrored.module, rows)
        block = _cascoded(self.pdk, mirrored=False)
        with self.assertRaisesRegex(
            RowsError,
            r"^the rows mirror \(M1, M2\), which the schematic neither "
            "pairs nor mirrors",
        ):
            inputs.check_pairs(block.package, block.module, rows)

    def test_mirrored_for_matching_only(self) -> None:
        """A current mirror load makes the circuit asymmetric, so it can't
        declare symmetric pairs, but its layout still mirrors the load and
        the pair, to match them: they are mirrored pairs."""
        picture = "M3 | M4\nM1 | M2\nM0 | M0\ntap vss"
        self._place(picture, load=True, pairs=False, mirrored=True)

    def test_mirrored_pairs_are_declared(self) -> None:
        """Pairs that rows mirror but that are no symmetry must be declared
        mirrored, so that what can be checked of them is."""
        with self.assertRaisesRegex(
            LayoutError,
            r"the rows mirror \(M1, M2\), \(M3, M4\), which the schematic "
            "neither pairs nor mirrors, and which are no symmetry of the "
            "circuit: declare them as mirrored pairs",
        ):
            self._place("M3 | M4\nM1 | M2\nM0 | M0\ntap vss", load=True, pairs=False)

    def test_match_groups_are_no_mirrored_pairs(self) -> None:
        """A match group of two says only that its parts must be matched,
        however the layout arranges them, so rows that mirror them must
        still have them declared as mirrored pairs."""
        block = _differential(self.pdk, load=True, pairs=False, grouped=True)
        with self.assertRaisesRegex(
            LayoutError,
            r"the rows mirror \(M1, M2\), \(M3, M4\), which the schematic "
            "neither pairs nor mirrors, and which are no symmetry of the "
            "circuit: declare them as mirrored pairs",
        ):
            _placed(block, self.pdk, "M3 | M4\nM1 | M2\nM0 | M0\ntap vss")

    def test_a_mirrored_pair_must_be_mirrored(self) -> None:
        cases = {
            "M3 M4\nM1 | M2\nM0 | M0\ntap vss": (
                'line 1: row("M3 M4", sd="up", name="line1"): the schematic '
                "mirrors M3 with M4, but M3 is in no row with an axis"
            ),
            "M3 M4 | M4 M3\nM1 | M2\nM0 | M0\ntap vss": (
                'line 1: row("M3 M4 | M4 M3", sd="up", name="line1"): M3 is on the '
                "axis, but the schematic mirrors it with M4"
            ),
            "M3 | M1\nM4 | M2\nM0 | M0\ntap vss": (
                'line 1: row("M3 | M1", sd="up", name="line1"): M1 is mirrored to '
                "M3, but the schematic mirrors it with M2"
            ),
        }
        for picture, message in cases.items():
            with self.subTest(picture=picture):
                self._fails(message, picture, load=True, pairs=False, mirrored=True)

    def test_native_rows_keep_schematic_pair_checks(self) -> None:
        """On gf180mcuD as well: undeclared mirrored rows are refused at
        `place_rows` without writing placed rows or drawn output, while
        declared ones place all three devices' fingers with no duplicates."""
        pdk = pdk_lib.load("gf180mcuD")
        diagram = placed_rows_testing.frame_of(
            'pair := row("M1 | M2", sd = "up")',
            'tail := row("M0 | M0", sd = "down")',
            'ground := rail("vss")',
        )
        descriptors = placed_rows_testing.runfile(_DESCRIPTORS)
        undeclared = _differential(pdk, load=False, pairs=False)
        with tempfile.TemporaryDirectory() as directory:
            work = Path(directory)
            expected = (
                "place_rows on pairs.stk exited 1: The layout of "
                "//ledare/layout:pairs on gf180mcuD can't be drawn from its "
                "stick diagram, pairs.stk (step rows): nothing that reads the "
                "layout can be built until it can.\n"
                "//ledare/layout:pairs: the rows that its stick diagram "
                "declares can't be placed:\n"
                f"{undeclared.name}: the rows mirror (M1, M2), which is a "
                "symmetry of the circuit: declare them as symmetric pairs in "
                "the schematic; add ParasiticSymmetry() to require equal "
                "parasitics"
            )
            with self.assertRaises(LayoutError) as raised:
                placed_rows_testing.run_stick_placed(
                    work,
                    undeclared,
                    pdk,
                    label="//ledare/layout:pairs",
                    descriptors=descriptors,
                    text=diagram,
                    name="pairs.stk",
                )
            self.assertEqual(str(raised.exception).strip(), expected)
            self.assertFalse((work / "rows.binpb").exists())
            self.assertFalse((work / "placed.binpb").exists())
        placed = placed_rows_testing.stick_placed(
            _differential(pdk, load=False, pairs=True),
            pdk,
            label="//ledare/layout:pairs",
            descriptors=descriptors,
            text=diagram,
            name="pairs.stk",
        )
        self.assertEqual(
            [(c.name, c.count) for c in placed.drawn],
            [("M0", 2), ("M1", 2), ("M2", 2)],
        )

    def test_a_subcells_pairs_are_checked_through_its_part(self) -> None:
        """A populated `Subcell` passed through Python `inputs.check_pairs`:
        with an axis its owned symmetric pair passes; without one it is
        refused."""
        block = _differential(self.pdk, load=False, pairs=True)
        rows = [
            native.instances("core", name="pair"),
            *testing.rows_of("M0 | M0\ntap vss"),
        ]

        def core(axis: bool) -> placement_pb2.Subcell:
            return placement_pb2.Subcell(
                part=part_pb2.Part(
                    name="core",
                    devices=["M1", "M2"],
                    ports=["inn", "inp", "t", "vss", "x", "y"],
                    axis=axis,
                )
            )

        inputs.check_pairs(block.package, block.module, rows, [core(True)])
        with self.assertRaisesRegex(
            RowsError, "M1 is in the subcell core, which has no axis"
        ):
            inputs.check_pairs(block.package, block.module, rows, [core(False)])


if __name__ == "__main__":
    unittest.main()
