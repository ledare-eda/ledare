# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The regions drawn without a contact on a PDK (fixture_goldens.py's
`UNCONTACTED`, uncontacted.py; step 2 of proposals/uncontacted_stacks.md): a
series pair, a chain of three on three gate nets, a mirrored pair of stacks
and a matched pair, at the least length and at twice it, of the narrowest
fingers that hold a contact, each with its regions named in its rows'
declarations, as no front end writes them yet. Each region is drawn without
a contact, straps or metal, its heads placed beside it, and the cell records
it with the row's plan; each case passes its PDK's DRC and LVS, and the
sign-off checks read it without an error, the source's distance to its taps
drawing its row again from the record, by gf180mcuD's 14.3.4 item 3 on both
PDKs as the checks' fixtures hold it, and the contact coverage leaving the
recorded regions out where its figure is Ledare's estimate, gf180mcuD's. A
cell whose record of them is taken out fails both: its row drawn again isn't
the cell's, and on gf180mcuD the region is a finding past the estimate.

No extraction: a node without metal has no name until step 3, and wider
fingers' extraction waits on its own fix of a net's last resistor.

Usage: uncontacted_check_test.py <pdk> <magic rlocation> <netgen rlocation>
    --diagram=<rlocation> ... --descriptors=<rlocation>
    --stick-declarations=<rlocation> --stick-expand=<rlocation>
    --stick-check=<rlocation> --pdk-descriptors=<rlocation>
"""

from __future__ import annotations

import os
import sys
import tempfile
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ledare.layout import cell_pb2, dummies, gds, reference_netlist
from ledare.layout.drawers import diagram_drawer
from ledare.layout.geometry import Rect
from ledare.layout.stick.cases import fixture_goldens
from ledare.layout.tech import Tech
from ledare.pdk import check_estimates, estimates_pb2, signoff_pb2
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import signoff as signoff_lib
from ledare.pdk import testing as pdk_testing
from ledare.signoff import report_pb2
from ledare.toolbox.drc import drc_check
from ledare.toolbox.lvs import lvs_check
from ledare.toolbox.signoff.program import measuring

PDK = MAGIC = NETGEN = ""

# Each case's regions without a contact, by its family: its nets.
_NETS = {
    "series": ("x",),
    "matched": ("x",),
    "chain": ("x", "z"),
    "mirrored": ("xl", "xr"),
}


def runfile(name: str) -> Path:
    files = runfiles.Create()
    assert files is not None
    value = files.Rlocation(name)
    assert value is not None
    return Path(value)


def _family(case: fixture_goldens.WithoutContacts) -> str:
    return case.case.name.removesuffix("_longer")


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
    directory = root / f"uncontacted_{case.name}"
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


def _filled(pdk: pdk_lib.Pdk) -> check_estimates.Filled[signoff_pb2.HazardAnswers]:
    """`pdk`'s answers filled with its package's estimates, as the sign-off
    tool's fill fills them, its source's distance to its taps by gf180mcuD's
    14.3.4 item 3, as the checks' fixtures hold it on both PDKs."""
    answers = signoff_pb2.HazardAnswers()
    answers.CopyFrom(signoff_lib.answers(pdk))
    answers.source_tap_distance.CopyFrom(
        signoff_lib.answers(pdk_testing.load("gf180mcuD")).source_tap_distance
    )
    estimated = check_estimates.load(
        pdk, check_estimates.SIGNOFF_ANSWERS, estimates_pb2.PdkEstimate
    )
    return check_estimates.filled(answers, estimated)


def _report(
    case: fixture_goldens.Fixture, library: cell_pb2.Library
) -> report_pb2.SignoffReport:
    """The sign-off report of `library`, `case`'s cells, as the action's
    program writes it (`measuring.measure`)."""
    pdk = case.pdk(PDK)
    return measuring.measure(library, case.block(PDK).package, pdk, filled=_filled(pdk))


def _regions(drawn: diagram_drawer.DrawnLayout, net: str) -> list[Rect]:
    """`net`'s diffusion in `drawn`'s cell."""
    return [s.rect for s in drawn.cell.shapes if s.layer == "diff" and s.net == net]


def _contacted(drawn: diagram_drawer.DrawnLayout, region: Rect) -> bool:
    return any(
        s.layer == "contact" and region.overlaps(s.rect) for s in drawn.cell.shapes
    )


class UncontactedCheckTest(unittest.TestCase):
    def test_regions_without_a_contact_pass_drc_lvs_and_signoff(self) -> None:
        for case in fixture_goldens.UNCONTACTED:
            fixture = case.case
            with self.subTest(case=fixture.name):
                drawn = case.drawn(PDK)
                figure = fixture.pdk(PDK).descriptor.source_drain.uncontacted_nm
                lengths = []
                for net in _NETS[_family(case)]:
                    (region,) = _regions(drawn, net)
                    self.assertFalse(_contacted(drawn, region), net)
                    # Nothing but its diffusion: no contact, strap or pin.
                    self.assertEqual(
                        [
                            s
                            for s in drawn.cell.shapes
                            if s.net == net and s.layer != "diff"
                        ],
                        [],
                        net,
                    )
                    self.assertGreaterEqual(region.width, figure, net)
                    lengths.append(region.width)
                if _family(case) == "series":
                    self.assertEqual(lengths, [figure])
                if fixture.name == "chain":
                    middle = {"gf180mcuD": 280, "sky130A": 300}[PDK]
                    self.assertEqual(lengths, [middle, middle])
                if _family(case) == "mirrored":
                    # A region and its image of one length: the figure on
                    # gf180mcuD; on sky130A at the least length, 300 nm, as
                    # the contacted region at the axis, 390 nm long with the
                    # heads centred, leaves the inner heads no room to move
                    # into it, and each stands its whole overhang, 90 nm,
                    # past its gate into the region.
                    (xl,) = _regions(drawn, "xl")
                    (xr,) = _regions(drawn, "xr")
                    self.assertEqual((xl.x0, xl.x1), (-xr.x1, -xr.x0))
                    if fixture.name == "mirrored":
                        self.assertEqual(
                            lengths, 2 * [{"gf180mcuD": figure, "sky130A": 300}[PDK]]
                        )
                # The cell records them with the row's plan.
                recorded = [
                    tuple(r.uncontacted)
                    for r in drawn.cell.transistor_rows
                    if r.uncontacted
                ]
                self.assertEqual(recorded, [case.joins])
                _passes_drc_and_lvs(self, fixture, drawn)
                report = _report(fixture, drawn.cell.library(PDK))
                self.assertEqual(list(report.errors), [])
                self.assertIn("source_tap_distance", report.checked)
                self.assertIn("contact_coverage", report.checked)
                coverage = [
                    f for f in report.findings if f.hazard == "contact_coverage"
                ]
                self.assertEqual([f for f in coverage if f.ratio > 1], [])
                if PDK == "gf180mcuD":
                    # Ledare's estimate: the recorded regions left out.
                    items = {f.item for f in coverage}
                    for net in _NETS[_family(case)]:
                        self.assertNotIn(f"{net}: diff", items)

    def test_without_the_record_the_checks_read_the_regions_as_drawn(self) -> None:
        (case, *_) = fixture_goldens.UNCONTACTED
        drawn = case.drawn(PDK)
        library = drawn.cell.library(PDK)
        for cell in library.cells:
            for row in cell.geometry.transistor_rows:
                del row.uncontacted[:]
        report = _report(case.case, library)
        # The row drawn again from a plan of every region contacted isn't
        # the cell's, which the source's distance to its taps can't measure.
        errors = [e for e in report.errors if e.hazard == "source_tap_distance"]
        self.assertEqual(len(errors), 1, report.errors)
        self.assertIn("drawn again from its plan", errors[0].reason)
        if PDK == "gf180mcuD":
            (x,) = [
                f
                for f in report.findings
                if f.hazard == "contact_coverage" and f.item == "x: diff"
            ]
            self.assertGreater(x.ratio, 1)


if __name__ == "__main__":
    rest = fixture_goldens.configured(sys.argv[1:])
    PDK, MAGIC, NETGEN = rest[:3]
    unittest.main(argv=[sys.argv[0], *rest[3:]])
