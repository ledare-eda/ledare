"""Tests the tap contacts' check of finished cells (tap_contacts.py), the
sign-off report that the action writes with it (signoff/program), and the
sign-off
test's verdict on its findings, on the inverter of Ledare's layout tests
drawn on both PDKs, held to gf180mcuD's LU.7 and to figures made up for
it."""

from __future__ import annotations

import contextlib
import io
import math
import os
import tempfile
import unittest
from pathlib import Path
from unittest import mock

from ledare import exceptions_pb2
from ledare.circuit import circuit_pb2
from ledare.layout.cell import Cell
from ledare.layout.geometry import Rect
from ledare.layout.rows.taps import taps
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import pdk_pb2, signoff_pb2
from ledare.pdk import signoff as signoff_lib
from ledare.schematic.schematic import Block, Netlist, ground, inp, out, supply
from ledare.signoff import answers_reading, diagrams, measuring
from ledare.signoff.tap_contacts import tap_contacts

PDKS = ("gf180mcuD", "sky130A")
GF180 = pdk_lib.load("gf180mcuD")
LU7 = signoff_lib.load(GF180).tap_contacts


def _inverter(pdk: pdk_lib.Pdk) -> tuple[Block, Cell]:
    """An inverter of one finger a device, drawn as Ledare's layout tests
    draw it, from the sign-off tests' diagram of one
    (ledare/signoff/testdata/inverter.stk): each row beside the tap of its
    bulk."""
    core = pdk.device_class("core")
    netlist = Netlist()
    w, l = 1000, core.min_length_nm
    netlist.add("MP", core.pmos(w=2 * w, l=l), d="y", g="a", s="vdd", b="vdd")
    netlist.add("MN", core.nmos(w=w, l=l), d="y", g="a", s="vss", b="vss")
    block = netlist.build(
        "inverter", [inp("a"), out("y"), supply("vdd"), ground("vss")]
    )
    return block, diagrams.of_block(block, "inverter.stk", pdk).cell


def _answer(fraction: float) -> signoff_pb2.TapContacts:
    """gf180mcuD's answer, at `fraction` of the channels' area."""
    answer = signoff_pb2.TapContacts()
    answer.CopyFrom(LU7)
    answer.limits.at_least_fraction = fraction
    return answer


def _regions(cell: Cell) -> dict[str, float]:
    """Each region's taps' contacts' area over its channels', in %, as the
    module measures them: the substrate's, and the well's, which holds MP."""
    drawing = taps.Drawing.of(s for _, s in cell.flat())
    distances = taps.Distances(drawing)
    channels = [s.rect for s in cell.shapes if s.layer == "diff" and not s.net]
    found = {}
    for name, in_well in (("substrate", False), ("n-well of MP", True)):
        contacts = sum(
            c.area for c in drawing.contacts if distances.in_well(c) == in_well
        )
        area = sum(c.area for c in channels if distances.in_well(c) == in_well)
        found[name] = 100 * contacts / area
    return found


class FindingsTest(unittest.TestCase):
    def test_the_region_that_comes_nearest_where_none_falls_short(self) -> None:
        """One finding, the region whose contacts are the least share of its
        channels, by its name, the figure a least, its ratio the figure's to
        the value, on both PDKs held to gf180mcuD's 3 %."""
        for name in PDKS:
            with self.subTest(name):
                block, cell = _inverter(pdk_lib.load(name))
                (finding,) = tap_contacts.findings(cell, block.package, LU7)
                regions = _regions(cell)
                least = min(regions, key=lambda r: regions[r])
                self.assertEqual(finding.hazard, "tap_contacts")
                self.assertEqual(finding.item, least)
                self.assertTrue(finding.at_least)
                self.assertEqual((finding.limit, finding.unit), (3, "%"))
                self.assertAlmostEqual(finding.value, regions[least])
                self.assertAlmostEqual(finding.ratio, 3 / regions[least])
                self.assertLess(finding.ratio, 1)
                self.assertEqual(finding.source, LU7.source)
                self.assertTrue(finding.guideline)
                self.assertIn("um^2 of channels", finding.context)

    def test_every_region_that_falls_short_worst_first(self) -> None:
        """With a figure that both regions fall short of, each is a finding,
        the worst first; an n-well is placed by its channels, the substrate,
        everywhere, isn't."""
        block, cell = _inverter(GF180)
        found = tap_contacts.findings(cell, block.package, _answer(0.99))
        regions = _regions(cell)
        self.assertEqual(sorted(f.item for f in found), sorted(regions))
        self.assertEqual(
            [f.item for f in found], sorted(regions, key=lambda r: regions[r])
        )
        self.assertTrue(all(f.ratio > 1 for f in found))
        placed = {f.item: f.HasField("x_um") for f in found}
        self.assertEqual(placed, {"substrate": False, "n-well of MP": True})

    def test_a_region_without_taps_is_infinitely_short(self) -> None:
        """A region's channels that no tap's contact serves: the inverter
        with its well's taps left out of the cell."""
        block, cell = _inverter(GF180)
        stripped = Cell(cell.name)
        wells = [s.rect for s in cell.shapes if s.layer == "nwell"]
        for shape in cell.shapes:
            in_well = any(shape.rect.overlaps(w) for w in wells)
            if not (shape.layer == "contact" and in_well and shape.net == "vdd"):
                stripped.add(shape.layer, shape.rect, shape.net)
        stripped.freeze()
        found = {f.item: f for f in tap_contacts.findings(stripped, block.package, LU7)}
        self.assertEqual(found["n-well of MP"].value, 0)
        self.assertTrue(math.isinf(found["n-well of MP"].ratio))

    def test_a_pdk_that_doesn_t_answer_by_its_figure_finds_nothing(self) -> None:
        block, cell = _inverter(GF180)
        unchecked = signoff_pb2.TapContacts(
            unchecked=pdk_pb2.Unchecked(reason="a test's")
        )
        self.assertEqual(tap_contacts.findings(cell, block.package, unchecked), [])
        sky130 = signoff_lib.load(pdk_lib.load("sky130A")).tap_contacts
        self.assertEqual(tap_contacts.findings(cell, block.package, sky130), [])

    def test_a_placed_block_s_well_is_named_by_its_path(self) -> None:
        """The inverter placed as X1 in a parent: its well's first device by
        its instance's path, "n-well of X1:MP"."""
        child, cell = _inverter(GF180)
        netlist = Netlist()
        netlist.add("X1", child, a="a", y="y", vdd="vdd", vss="vss")
        parent = netlist.build(
            "parent", [inp("a"), out("y"), supply("vdd"), ground("vss")]
        )
        top = Cell(parent.name)
        top.place("X1", cell)
        top.freeze()
        found = tap_contacts.findings(top, parent.package, _answer(0.99))
        self.assertEqual(
            sorted(f.item for f in found), ["n-well of X1:MP", "substrate"]
        )

    def test_it_counts_the_contacts_of_every_row_of_a_tap(self) -> None:
        """The inverter's rows placed from a diagram of rows alone, with taps
        of one, two and three rows of contacts (`rail(..., contact_rows =
        n)`), unrouted: each region's
        contacts are n times one row's, their area too, on both PDKs."""
        for name in PDKS:
            pdk = pdk_lib.load(name)
            block, _ = _inverter(pdk)
            found: dict[int, dict[str, tuple[int, float]]] = {}
            for n in (1, 2, 3):
                layout, _ = diagrams.rows(
                    block,
                    f"contact_rows_{n}.stk",
                    pdk,
                    diagrams.frame_of(
                        f'vdd := rail("vdd", contact_rows = {n})',
                        'pmos := row("MP", sd = "up")',
                        'nmos := row("MN", sd = "down")',
                        f'vss := rail("vss", contact_rows = {n})',
                    ),
                )
                layout.cell.freeze()
                # A figure that every region falls short of, so that each
                # is a finding.
                found[n] = {
                    f.item: (int(f.context.split()[0]), f.value)
                    for f in tap_contacts.findings(
                        layout.cell, block.package, _answer(1000)
                    )
                }
            for n in (2, 3):
                with self.subTest(name, rows=n):
                    self.assertEqual(found[n].keys(), {"substrate", "n-well of MP"})
                    for item, (contacts, value) in found[n].items():
                        one, value_of_one = found[1][item]
                        self.assertEqual(contacts, n * one)
                        self.assertAlmostEqual(value, n * value_of_one)

    def test_two_wells_of_one_device_are_two_items(self) -> None:
        """A PMOS whose two fingers stand in two n-wells, each with a tap of
        its own: each well's first device is MP, so each is named by its
        place among them too, from the bottom left, and neither finding
        hides the other in the test, which keys them by their items."""
        core = GF180.device_class("core")
        netlist = Netlist()
        netlist.add(
            "MP", core.pmos(w=2000, l=500, fingers=2), d="d", g="g", s="s", b="vdd"
        )
        block = netlist.build("split", [inp("g"), out("d"), inp("s"), supply("vdd")])
        cell = Cell(block.name)
        for x, y in ((0, 0), (20_000, 5_000)):
            cell.add("nwell", Rect(x - 2000, y - 2000, x + 4000, y + 4000))
            cell.add("pplus", Rect(x - 500, y - 500, x + 2200, y + 1500))
            cell.add("diff", Rect(x, y, x + 600, y + 1000), "s")
            cell.add("diff", Rect(x + 600, y, x + 1100, y + 1000))
            cell.add("diff", Rect(x + 1100, y, x + 1700, y + 1000), "d")
            cell.add("poly", Rect(x + 600, y - 300, x + 1100, y + 1300), "g")
            tap = Rect(x, y + 2000, x + 1700, y + 2360)
            cell.add("tap", tap, "vdd")
            cell.add("nplus", tap.grown(160))
            cell.add("contact", Rect(x + 70, y + 2070, x + 290, y + 2290), "vdd")
        cell.freeze()
        found = tap_contacts.findings(cell, block.package, _answer(0.99))
        self.assertEqual(
            [f.item for f in sorted(found, key=lambda f: f.y_um)],
            ["n-well of MP (1 of 2)", "n-well of MP (2 of 2)"],
        )


class ReportTest(unittest.TestCase):
    def test_it_runs_by_the_pdks_figure_or_ledares_estimate(self) -> None:
        """The report of the sign-off checks' action has the check's finding
        and says that it ran: on gf180mcuD, which answers LU.7, its worst
        region; on sky130A, which answers the hazard unchecked, against
        Ledare's estimate, GF180MCU's LU.7, which the report names, every
        region, each named by the estimate, so that the test can hold each
        to a block's own figure."""
        for name in PDKS:
            with self.subTest(name):
                pdk = pdk_lib.load(name)
                block, cell = _inverter(pdk)
                found = measuring.measure(cell.library(pdk.name), block.package, pdk)
                held = [f for f in found.findings if f.hazard == "tap_contacts"]
                estimated = name == "sky130A"
                self.assertEqual(len(held), 2 if estimated else 1)
                self.assertIn("tap_contacts", found.checked)
                self.assertNotIn("tap_contacts", [u.hazard for u in found.unchecked])
                self.assertEqual(
                    [f.estimate for f in held],
                    ["estimated_tap_contacts" if estimated else ""] * len(held),
                )
                named = [e for e in found.estimated if e.hazard == "tap_contacts"]
                if estimated:
                    (entry,) = named
                    self.assertEqual(entry.estimate, "estimated_tap_contacts")
                    self.assertEqual(entry.firmness, "Ledare's rough estimate")
                    self.assertEqual(entry.basis, "another PDK's rule")
                    self.assertEqual(entry.held, 2)
                    self.assertEqual({f.limit for f in held}, {3.0})
                else:
                    self.assertEqual(named, [])

    def test_fingers_that_cant_be_recognised_are_its_error(self) -> None:
        block, cell = _inverter(GF180)
        package = circuit_pb2.Package()
        package.CopyFrom(block.package)
        (top,) = [m for m in package.modules if m.name == package.top]
        extra = top.netlist.devices.add()
        extra.CopyFrom(top.netlist.devices[0])
        extra.name = "MX"
        found = measuring.measure(cell.library(GF180.name), package, GF180)
        self.assertEqual(
            [e.hazard for e in found.errors],
            [
                "tap_distance",
                "tap_contacts",
                "butted_taps",
                "source_tap_distance",
                "u_shaped_diffusion",
                "matched_cuts",
            ],
        )
        # The contact coverage, which reads no fingers, ran, against Ledare's
        # estimate, and the MOS capacitors', whose check reads the circuit,
        # which has none.
        self.assertEqual(
            [e.hazard for e in found.estimated],
            ["contact_coverage", "mos_capacitor_area"],
        )
        self.assertEqual(len({e.reason for e in found.errors}), 1)
        for hazard in (
            "tap_distance",
            "tap_contacts",
            "source_tap_distance",
            "u_shaped_diffusion",
            "matched_cuts",
        ):
            self.assertNotIn(hazard, found.checked)


class SignoffTestTest(unittest.TestCase):
    """The sign-off test (signoff/answers_reading.py's `signoff`) of the
    inverter's report
    held to 99 % of its channels' area, where both regions fall short: it
    passes exactly where the target lists both within their `at_most`, the
    worst ratio of the figure to the value that it accepts."""

    def setUp(self) -> None:
        block, cell = _inverter(GF180)
        answers = signoff_pb2.Signoff()
        answers.CopyFrom(signoff_lib.load(GF180))
        answers.tap_contacts.CopyFrom(_answer(0.99))
        # The inverter's sources, at its rows' ends, are no butted taps': a
        # hazard of their own, not this test's.
        answers.butted_taps.unchecked.reason = "a test's"
        found = measuring.measure(
            cell.library(GF180.name), block.package, GF180, answers
        )
        self.ratios = {
            f.item: f.ratio for f in found.findings if f.hazard == "tap_contacts"
        }
        self.stated_cuts = [
            f"redundant_cuts|{s.item}|{s.cuts}|{s.why}" for s in found.stated
        ]
        self.directory = Path(self.enterContext(tempfile.TemporaryDirectory()))
        self.report = self.directory / "signoff_report.binpb"
        self.report.write_bytes(found.SerializeToString())
        self.outputs = self.directory / "outputs"
        self.outputs.mkdir()

    def _test(self, *known: str) -> tuple[int, str]:
        by_check: dict[str, exceptions_pb2.CheckExceptions] = {}
        for entry in (*self.stated_cuts, *known):
            check, item, at_most, why = entry.split("|", 3)
            message = by_check.setdefault(
                check, exceptions_pb2.CheckExceptions(check=check)
            )
            added = message.items.add(name=item, why=why)
            if at_most:
                added.at_most = float(at_most)
        listed: list[str] = []
        with tempfile.TemporaryDirectory(dir=self.directory) as listed_dir:
            for check, message in by_check.items():
                path = Path(listed_dir) / f"{check}.binpb"
                path.write_bytes(message.SerializeToString())
                listed.append(f"--listed={check}|{path}")
            printed = io.StringIO()
            with (
                mock.patch.dict(
                    os.environ, {"TEST_UNDECLARED_OUTPUTS_DIR": str(self.outputs)}
                ),
                contextlib.redirect_stdout(printed),
            ):
                code = answers_reading.main(
                    ["signoff", f"--report={self.report}", *listed]
                )
        return code, " ".join(printed.getvalue().split())

    def _entry(self, item: str, more: float = 0.01) -> str:
        return f"tap_contacts|{item}|{self.ratios[item] + more:.3f}|a test's"

    def test_it_passes_when_each_is_listed_within_its_at_most(self) -> None:
        code, printed = self._test(*(self._entry(item) for item in self.ratios))
        self.assertEqual(code, 0, printed)
        self.assertIn("of at least 99 %, the figure", printed)
        self.assertIn("(GF180MCU design manual, 14.3.1 (LU.7), a guideline)", printed)

    def test_an_unlisted_shortfall_fails(self) -> None:
        code, printed = self._test(self._entry("substrate"))
        self.assertEqual(code, 1, printed)
        self.assertIn("tap_contacts: n-well of MP: ", printed)
        self.assertIn("which known_violations doesn't list on gf180mcuD", printed)

    def test_one_beyond_its_at_most_fails(self) -> None:
        code, printed = self._test(
            self._entry("substrate", -0.01), self._entry("n-well of MP")
        )
        self.assertEqual(code, 1, printed)
        self.assertIn("that known_violations accepts on gf180mcuD", printed)


if __name__ == "__main__":
    unittest.main()
