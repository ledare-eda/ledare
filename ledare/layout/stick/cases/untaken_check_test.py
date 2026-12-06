# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The untaken contacts' cases on Stick (fixture_goldens.py's `UNTAKEN`,
untaken.py) on a PDK: two NMOS in series of the narrowest fingers that hold
a contact, whose shared region's contact no wire, rail or strap takes, its
sources and drains down and up, with the gap to its taps pinned where the
lowering moves no row, and a mirrored pair whose drains nothing takes, or
one of them (`UNTAKEN_PAIRS`). The row draws that contact's pad at its least
area within its region, so that each case passes DRC and LVS with no track
for it; and where its region can't hold the area, on a PDK whose m1 asks
more, the rows refuse it at the row's line, naming its net and the ways
out. The series pair's inner node, at fingers wide enough that Magic leaves
it a resistor under the least of Ledare's netlists, extracts as one node.

Usage: untaken_check_test.py <pdk> <magic rlocation> <netgen rlocation>
    --diagram=<rlocation> ... --descriptors=<rlocation>
    --stick-declarations=<rlocation> --stick-expand=<rlocation>
    --stick-check=<rlocation> --pdk-descriptors=<rlocation>
"""

from __future__ import annotations

import dataclasses
import os
import sys
import tempfile
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ledare.circuit import extraction_testing
from ledare.layout import dummies, extraction_check, gds, reference_netlist
from ledare.layout.drawers import diagram_drawer
from ledare.layout.geometry import Rect
from ledare.layout.stick.cases import fixture_goldens
from ledare.layout.stick.cases.cases_pb2 import CaseParameters
from ledare.layout.tech import Tech
from ledare.pdk import pdk as pdks
from ledare.pdk import pdk_pb2
from ledare.toolbox.drc import drc_check
from ledare.toolbox.lvs import lvs_check

PDK = MAGIC = NETGEN = ""


def runfile(name: str) -> Path:
    files = runfiles.Create()
    assert files is not None
    value = files.Rlocation(name)
    assert value is not None
    return Path(value)


def _passes_drc_and_lvs(
    test: unittest.TestCase,
    case: fixture_goldens.Fixture,
    drawn: diagram_drawer.DrawnLayout,
) -> None:
    """`drawn`, of `case` on the test's PDK, passes its PDK's DRC and LVS."""
    root = Path(os.environ.get("TEST_UNDECLARED_OUTPUTS_DIR") or tempfile.mkdtemp())
    pdk = case.pdk(PDK)
    block = case.block(PDK)
    cell = drawn.cell
    directory = root / case.name
    directory.mkdir(parents=True, exist_ok=True)
    drawing = directory / "layout.gds"
    gds.write(cell, Tech(pdk), drawing)
    drc = drc_check.drc_report(pdk, drawing, directory / "drc")
    test.assertEqual(drc.violations, 0, drc)
    spice = directory / "schematic.spice"
    spice.write_text(
        reference_netlist.netlist(block.package, dummies.by_module(cell), pdk)
    )
    lvs = lvs_check.lvs_report(
        runfile(MAGIC), runfile(NETGEN), pdk, drawing, spice, directory / "lvs"
    )
    test.assertTrue(lvs.netlists_match and lvs.properties_match, lvs)


def _extracted(case: fixture_goldens.Fixture) -> str:
    """`case`'s layout on the test's PDK, extracted with its parasitics, as
    the text of the extraction's typed result."""
    root = Path(os.environ.get("TEST_UNDECLARED_OUTPUTS_DIR") or tempfile.mkdtemp())
    pdk = case.pdk(PDK)
    directory = root / f"{case.name}_extracted"
    directory.mkdir(parents=True, exist_ok=True)
    drawing = directory / "layout.gds"
    gds.write(case.drawn(PDK).cell, Tech(pdk), drawing)
    return extraction_testing.text_of(
        extraction_check.extract_parasitics(
            runfile(MAGIC), pdk, drawing, directory, case.block(PDK).package
        )
    )


def _on_x(node: str) -> bool:
    """Whether `node` is x or a node of x's resistor network (`x.t0`)."""
    return node == "x" or node.startswith("x.")


def _metal(drawn: diagram_drawer.DrawnLayout, net: str) -> list[Rect]:
    """`net`'s m1 in `drawn`'s cell."""
    return [s.rect for s in drawn.cell.shapes if s.layer == "m1" and s.net == net]


class UntakenCheckTest(unittest.TestCase):
    def test_an_untaken_contacts_pad_holds_its_area_and_passes_drc_and_lvs(
        self,
    ) -> None:
        for case in fixture_goldens.UNTAKEN:
            with self.subTest(case=case.name):
                drawn = case.drawn(PDK)
                # x's pad, its one piece of m1, holds m1's least area.
                pads = _metal(drawn, "x")
                self.assertEqual(len(pads), 1, pads)
                self.assertGreaterEqual(
                    pads[0].area, Tech(case.pdk(PDK)).area("m1"), pads
                )
                _passes_drc_and_lvs(self, case, drawn)

    def test_an_inner_node_of_one_contact_extracts_as_one_node(self) -> None:
        # x, one region of diffusion with one contact between MNA's and
        # MNB's gates, is one resistor in Magic's network, between the two
        # transistors' terminals, of about 0.5 mOhm um over the fingers'
        # width on either PDK: under the 1 mOhm that Ledare's netlists hold
        # at fingers 2 um wide, so that the extraction joins its two nodes
        # (ledare/toolbox/extraction/small_resistors.rs) and x is one node,
        # with no resistor, on both transistors.
        for case in fixture_goldens.UNTAKEN:
            with self.subTest(case=case.name):
                wide = dataclasses.replace(case, parameters=CaseParameters(width=2000))
                lines = _extracted(wide).splitlines()
                resistors = [
                    w for w in map(str.split, lines) if w[:1] and w[0][0] == "R"
                ]
                self.assertEqual(
                    [w for w in resistors if any(_on_x(n) for n in w[1:3])], []
                )
                # Each transistor by its gate's net: MNA's, a's, from vss to
                # x, and MNB's, b's, from x to y, each with one of its drain
                # and source on x itself.
                devices = {
                    w[2].partition(".")[0]: w
                    for w in map(str.split, lines)
                    if w[:1] and w[0][0] == "X"
                }
                self.assertEqual(sorted(devices), ["a", "b"], devices)
                for gate, words in devices.items():
                    terminals = (words[1], words[3])
                    self.assertEqual(
                        [n for n in terminals if _on_x(n)], ["x"], (gate, words)
                    )

    def test_the_pads_placement_is_placed_again_where_no_lowering_moves_the_rows(
        self,
    ) -> None:
        # The gap between the row and its taps pinned where the free drawing
        # put it: the lowering moves no row, so the rows placed with the pad
        # grown are the drawing's last placement, which the drawer places
        # again by its request (`--placed-again`) to hold what it drew on.
        (case, _) = fixture_goldens.UNTAKEN
        free = case.drawn(PDK)
        assert free.lowered_rows is not None
        upper, lower = free.lowered_rows.rows
        gap = upper.envelope.y0 - lower.envelope.y1
        text = Path(fixture_goldens._FILES.diagrams[case.diagram]).read_text()
        pinned = text.replace(
            "    frames = [",
            f"    statements = [exact_gap(nmos, taps, {gap})],\n    frames = [",
        )
        directory = Path(tempfile.mkdtemp())
        name = fixture_goldens.written("untaken_series_pinned.stk", pinned, directory)
        fixed = case.with_diagram(name).drawn(PDK)
        self.assertEqual(_metal(fixed, "x"), _metal(free, "x"))
        assert fixed.lowered_rows is not None
        upper, lower = fixed.lowered_rows.rows
        self.assertEqual(upper.envelope.y0 - lower.envelope.y1, gap)

    def test_a_mirrored_pairs_pads_are_mirror_images_and_pass_drc_and_lvs(self) -> None:
        # Both drains open: both pads grown, each the other's mirror image
        # about the row's axis, x = 0; one drain taken by a wire: its pad as
        # the wire's, the other grown alone.
        for case in fixture_goldens.UNTAKEN_PAIRS:
            with self.subTest(case=case.name):
                drawn = case.drawn(PDK)
                least = Tech(case.pdk(PDK)).area("m1")
                (b,) = _metal(drawn, "MNB.d")
                self.assertGreaterEqual(b.area, least, b)
                if case.name == "mirrored":
                    (a,) = _metal(drawn, "MNA.d")
                    self.assertEqual(
                        (a.x0, a.y0, a.x1, a.y1), (-b.x1, b.y0, -b.x0, b.y1)
                    )
                _passes_drc_and_lvs(self, case, drawn)

    def test_rows_of_steps_breaks_and_butted_taps_pass_drc_and_lvs(self) -> None:
        # x across a `~` step of two narrow widths, two open drains facing
        # each other across a `/` break, and the series pair butted: every
        # untaken net's m1 holds the least area, and each passes DRC and LVS.
        for case in fixture_goldens.UNTAKEN_KINDS:
            with self.subTest(case=case.name):
                drawn = case.drawn(PDK)
                least = Tech(case.pdk(PDK)).area("m1")
                nets = {
                    "step": ["x"],
                    "break": ["x", "MNB.d", "MNC.d"],
                    "butted": ["x"],
                }
                for net in nets[case.name]:
                    metal = _metal(drawn, net)
                    self.assertTrue(metal, net)
                    self.assertGreaterEqual(
                        sum(r.area for r in metal), least, (net, metal)
                    )
                _passes_drc_and_lvs(self, case, drawn)

    def test_a_pad_whose_region_holds_no_area_is_refused_at_its_row(self) -> None:
        # m1's least area raised to 0.2 um^2, more than x's region of
        # diffusion holds at these fingers on either PDK (0.52 by 0.36 um on
        # gf180mcuD, 0.39 by 0.42 um on sky130A).
        (case, _) = fixture_goldens.UNTAKEN
        descriptor = pdk_pb2.Pdk()
        descriptor.CopyFrom(case.pdk(PDK).descriptor)
        for layer in descriptor.layout.layers:
            if layer.name == "m1":
                layer.min_area_nm2 = 200_000
        with self.assertRaises(diagram_drawer.DrawingRefused) as refused:
            case.layout().drawn(case.on(PDK), pdks.Pdk(descriptor))
        area = {"gf180mcuD": "0.0884", "sky130A": "0.0754"}[PDK]
        self.assertIn(
            'untaken_series.stk:16: row("MNA MNB", sd="down", name="nmos"): its contact '
            f"on x, which no wire, rail or strap takes, has m1 of {area} um^2 over it, "
            "under m1's least area, 0.2 um^2, and its region of diffusion holds none that "
            "keeps its space from the row's other m1: give it room, with wider fingers, "
            'or take it by a wire of its own, `track(wire("x", contacts(nmos, "x")))`',
            str(refused.exception),
        )

    def test_a_pad_whose_space_rules_out_every_rectangle_is_refused_at_its_row(
        self,
    ) -> None:
        # m1 drawn 150 % past its least space on gf180mcuD, 0.575 um, and
        # 100 % on sky130A, 0.28 um: x's region holds the area, but every
        # rectangle there that holds its pad stands nearer its neighbours'
        # pads, across the gates, than that.
        (case, _) = fixture_goldens.UNTAKEN
        descriptor = pdk_pb2.Pdk()
        descriptor.CopyFrom(case.pdk(PDK).descriptor)
        descriptor.layout.relaxed_space_percent = {"gf180mcuD": 150, "sky130A": 100}[
            PDK
        ]
        with self.assertRaises(diagram_drawer.DrawingRefused) as refused:
            case.layout().drawn(case.on(PDK), pdks.Pdk(descriptor))
        self.assertIn(
            'untaken_series.stk:16: row("MNA MNB", sd="down", name="nmos"): its contact '
            "on x, which no wire, rail or strap takes, has m1 ",
            str(refused.exception),
        )
        # Either no rectangle kept the drawn space within the half row, or
        # the pad as drawn stands nearer its neighbours than it, which the
        # whole row's check finds: refused either way, with the way out.
        self.assertIn("give it room, with wider fingers", str(refused.exception))
        self.assertIn(
            'or take it by a wire of its own, `track(wire("x", contacts(nmos, "x")))`',
            str(refused.exception),
        )


if __name__ == "__main__":
    rest = fixture_goldens.configured(sys.argv[1:])
    PDK, MAGIC, NETGEN = rest[:3]
    unittest.main(argv=[sys.argv[0], *rest[3:]])
