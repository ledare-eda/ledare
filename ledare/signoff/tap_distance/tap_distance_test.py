"""Tests the tap distance's check of finished cells (tap_distance.py) and the
sign-off report that the action writes of them (signoff/program), on an
inverter drawn with the rows and routed from a picture, on both PDKs, and
beside it an NMOS and a PMOS dummy of one size on one set of nets."""

from __future__ import annotations

import contextlib
import io
import json
import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from types import SimpleNamespace
from typing import Any, cast
from unittest import mock

from ledare import exceptions_pb2, units, units_pb2
from ledare.circuit import circuit_pb2
from ledare.layout import cell_pb2
from ledare.layout.cell import Cell
from ledare.layout.geometry import Rect
from ledare.layout.rows.taps import taps
from ledare.layout.rows.taps.tap_distance_testing import at_tap_distance
from ledare.layout.tech import Tech
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import pdk_pb2
from ledare.schematic.schematic import (
    Block,
    Netlist,
    generator,
    ground,
    inp,
    out,
    supply,
)
from ledare.signoff import answers_reading, diagrams, measuring, report_pb2
from ledare.signoff.tap_distance import tap_distance

PDKS = ("gf180mcuD", "sky130A")


@generator(
    parameters=units_pb2.Length,
    ports=[inp("a"), out("y"), supply("vdd"), ground("vss")],
)
def inverter(p: units_pb2.Length, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    """An inverter with an NMOS `p` wide and a PMOS twice as wide."""
    core = pdk.device_class("core")
    w, l = units.length_nm(p), core.min_length_nm
    netlist.add("MP", core.pmos(w=2 * w, l=l), d="y", g="a", s="vdd", b="vdd")
    netlist.add("MN", core.nmos(w=w, l=l), d="y", g="a", s="vss", b="vss")


def _inverter(pdk: pdk_lib.Pdk) -> tuple[Block, Cell]:
    block = inverter(units_pb2.Length(nm=1000), pdk)
    return block, diagrams.of_block(block, "inverter.stk", pdk).cell


class FindingsTest(unittest.TestCase):
    def test_the_device_that_comes_nearest_where_none_falls_short(self) -> None:
        """One finding, the device with the worst ratio, its diffusion's
        furthest point from its taps, by its name, with the PDK's figure at
        its space to an n-well and the descriptor's source."""
        for name in PDKS:
            with self.subTest(name):
                pdk = pdk_lib.load(name)
                block, cell = _inverter(pdk)
                found = tap_distance.findings(cell, block.package, Tech(pdk))
                self.assertEqual(len(found), 1)
                (finding,) = found
                self.assertIn(finding.item, ("MN", "MP"))
                self.assertEqual(finding.hazard, "tap_distance")
                self.assertLess(finding.ratio, 1)
                self.assertGreater(finding.ratio, 0)
                self.assertAlmostEqual(finding.ratio, finding.value / finding.limit)
                self.assertEqual(finding.unit, "um")
                self.assertEqual(
                    finding.source, pdk.descriptor.signoff.tap_distance.source
                )
                # The inverter's NMOS is beside the PMOS's well, at the
                # rows' least space, their gates' heads between them: on
                # gf180mcuD from 1 um to 2 um, where LU.3 and LU.4 step to
                # 30 um, so that DF.13 and DF.14's 20 um holds it; sky130A's
                # flat 6 um asks no space.
                if name == "gf180mcuD":
                    self.assertEqual(finding.limit, 20)
                    self.assertGreaterEqual(finding.well_space_um, 1)
                    self.assertLess(finding.well_space_um, 2)
                    self.assertEqual(
                        finding.context,
                        f"n-well {finding.well_space_um:.2f} um from n-diffusion",
                    )
                else:
                    self.assertFalse(finding.HasField("well_space_um"))
                    self.assertEqual(finding.context, "")

    def test_every_device_that_falls_short_worst_first(self) -> None:
        """With a figure that both fall short of, each is a finding, the
        worst first."""
        for name in PDKS:
            with self.subTest(name):
                pdk = pdk_lib.load(name)
                block, cell = _inverter(pdk)
                tech = Tech(at_tap_distance(pdk, 500))
                found = tap_distance.findings(cell, block.package, tech)
                self.assertEqual(sorted(f.item for f in found), ["MN", "MP"])
                self.assertTrue(all(f.ratio > 1 and f.limit == 0.5 for f in found))
                self.assertEqual(
                    [f.ratio for f in found],
                    sorted((f.ratio for f in found), reverse=True),
                )

    def test_a_figure_is_the_module_s(self) -> None:
        """Each finding is what layout/rows/taps/taps.py measures of the
        device's diffusion
        in the flat cell."""
        pdk = pdk_lib.load("sky130A")
        block, cell = _inverter(pdk)
        tech = Tech(at_tap_distance(pdk, 500))
        distances = taps.Distances(taps.Drawing.of(s for _, s in cell.flat()))
        diffusion = [s.rect for s in cell.shapes if s.layer == "diff" and not s.net]
        for finding in tap_distance.findings(cell, block.package, tech):
            with self.subTest(finding.item):
                measured = [
                    distances.furthest(d).distance / 1000
                    for d in diffusion
                    if distances.in_well(d) == (finding.item == "MP")
                ]
                self.assertTrue(measured)
                # Each channel is within its run; the run's furthest point is
                # at least as far as the channel's.
                self.assertGreaterEqual(finding.value, max(measured) - 1e-6)


def _tied() -> dict[str, object]:
    """The tap distance's finding of a run of two devices, a core one and a
    thick-oxide one, whose classes' rules both allow 15 um, GF180MCU's at a
    core space to an n-well under 1 um: the core's rule steps by the space,
    the thick oxide's doesn't, so the finding's words and its well space
    say whose held the run. With the order in which a set of the two
    classes' names iterates in this process, its strs' hashes'."""
    tech = Tech(pdk_lib.load("gf180mcuD"))
    run = Rect(0, 0, 1000, 1000)
    furthest = taps.Furthest(5000.0, 0.0, 0.0, 0.0)
    by_class = {
        "core": taps.Measured(furthest, 15000, 500.0, 50000),
        "thick_oxide": taps.Measured(furthest, 15000),
    }

    def measure(
        _tech: Tech, _distances: object, _run: Rect, device_class: str
    ) -> taps.Measured:
        return by_class[device_class]

    package = circuit_pb2.Package(top="tied")
    netlist = package.modules.add(name="tied").netlist
    for name, device_class in (("MA", "core"), ("MB", "thick_oxide")):
        netlist.devices.add(name=name).mosfet.device_class = device_class
    cell = Cell("tied")
    cell.freeze()
    fingers = [
        cast(Any, SimpleNamespace(path="", device=name, diffusion=run))
        for name in ("MA", "MB")
    ]
    with mock.patch.object(tap_distance.taps, "measure", measure):
        (finding,) = tap_distance.findings(
            cell, package, tech, fingers=fingers, distances=cast(Any, None)
        )
    return {
        "order": list({"core", "thick_oxide"}),
        "context": finding.context,
        "well_space_um": finding.well_space_um,
    }


class TieTest(unittest.TestCase):
    def test_of_classes_that_allow_as_little_the_first_by_name(self) -> None:
        """A run of a core and a thick-oxide device, whose rules tie, is held
        to the core's, whose words name the space to the n-well, in every
        process: run under hash seeds that iterate a set of the two classes'
        names in each order, it gives one finding."""
        found = []
        for seed in range(12):
            ran = subprocess.run(
                [sys.executable, __file__, "--tied"],
                env={
                    **os.environ,
                    "PYTHONHASHSEED": str(seed),
                    "PYTHONPATH": os.pathsep.join(sys.path),
                },
                capture_output=True,
                text=True,
                check=True,
            )
            found.append(json.loads(ran.stdout))
        self.assertEqual(
            {tuple(f["order"]) for f in found},
            {("core", "thick_oxide"), ("thick_oxide", "core")},
        )
        core = taps.Measured(taps.Furthest(5000.0, 0.0, 0.0, 0.0), 15000, 500.0, 50000)
        for f in found:
            self.assertEqual(f["context"], core.describe_space())
            self.assertEqual(f["well_space_um"], 0.5)
        self.assertNotEqual(core.describe_space(), "")


class ReportTest(unittest.TestCase):
    def test_the_report_holds_the_findings_and_the_unchecked_hazards(self) -> None:
        for name in PDKS:
            with self.subTest(name):
                pdk = pdk_lib.load(name)
                block, cell = _inverter(pdk)
                found = measuring.measure(cell.library(pdk.name), block.package, pdk)
                self.assertEqual(
                    (found.cell, found.pdk, list(found.errors)), (cell.name, name, [])
                )
                hazards = [f.hazard for f in found.findings]
                self.assertEqual(hazards[:1], ["tap_distance"])
                self.assertEqual(hazards.count("tap_distance"), 1)
                self.assertIn("aging", [u.hazard for u in found.unchecked])

    def test_an_unchecked_tap_distance_has_no_findings(self) -> None:
        pdk = pdk_lib.load("sky130A")
        block, cell = _inverter(pdk)
        descriptor = pdk_pb2.Pdk()
        descriptor.CopyFrom(pdk.descriptor)
        descriptor.signoff.tap_distance.unchecked.reason = "a test's"
        found = measuring.measure(
            cell.library(pdk.name), block.package, pdk_lib.Pdk(descriptor)
        )
        self.assertNotIn("tap_distance", [f.hazard for f in found.findings])
        self.assertIn(
            report_pb2.UncheckedHazard(hazard="tap_distance", reason="a test's"),
            found.unchecked,
        )

    def test_fingers_that_cant_be_recognised_are_its_error(self) -> None:
        """The check names its items by the devices, so a cell whose fingers
        aren't the circuit's says so, which fails the test: a device that
        the cell doesn't draw."""
        pdk = pdk_lib.load("sky130A")
        block, cell = _inverter(pdk)
        package = circuit_pb2.Package()
        package.CopyFrom(block.package)
        (top,) = [m for m in package.modules if m.name == package.top]
        extra = top.netlist.devices.add()
        extra.CopyFrom(top.netlist.devices[0])
        extra.name = "MX"
        found = measuring.measure(cell.library(pdk.name), package, pdk)
        # The tap distance, the tap contacts, which Ledare's estimate answers
        # there, and the matched cuts, TCONOVLP's, read the fingers
        # (tap_contacts_test has gf180mcuD's).
        self.assertEqual(
            [e.hazard for e in found.errors],
            ["tap_distance", "tap_contacts", "matched_cuts"],
        )
        self.assertIn("MX has 1 finger in the schematic but 0", found.errors[0].reason)
        self.assertNotIn("tap_distance", [f.hazard for f in found.findings])
        # The tap contacts' estimate, which held nothing, as the check
        # couldn't measure the cell, so that what checked it names it; the
        # well bias's held the three bodies, MX's too; the MOS capacitors',
        # which held none, as the inverter has none; and the speed-critical
        # fanout's, which held none, as the inverter states no net.
        self.assertEqual(
            [(e.hazard, e.held) for e in found.estimated],
            [
                ("well_bias", 3),
                ("tap_contacts", 0),
                ("mos_capacitor_area", 0),
                ("speed_critical_fanout", 0),
            ],
        )

    def test_an_nmos_and_a_pmos_dummy_of_one_size_on_vss(self) -> None:
        """The inverter with an NMOS and a PMOS dummy of one size on vss, all
        four nets, beside it, as a cell that flattened two subcells' rows
        reports them: their fingers are told apart by the implant over
        each, so that the tap distance and the tap contacts measure the
        cell; with neither implant drawn over them, they can't be, and the
        checks say so."""
        pdk = pdk_lib.load("sky130A")
        block, cell = _inverter(pdk)
        drawn = cell.library(pdk.name)
        (top,) = [c for c in drawn.cells if c.name == drawn.top]
        devices = {
            d.name: d.mosfet
            for m in block.package.modules
            if m.name == block.package.top
            for d in m.netlist.devices
        }
        right = max(s.rect.x1 for s in top.geometry.shapes) + 5000
        for implanted in (True, False):
            with self.subTest(implanted=implanted):
                library = cell_pb2.Library()
                library.CopyFrom(drawn)
                (geometry,) = [
                    c.geometry for c in library.cells if c.name == library.top
                ]
                for k, (name, of) in enumerate((("dummy1", "MN"), ("dummy2", "MP"))):
                    x = right + 5000 * k
                    _vss_finger(geometry, x, devices[of].polarity, implanted)
                    dummy = geometry.dummies.add(name=name)
                    dummy.mosfet.CopyFrom(devices[of])
                    dummy.mosfet.d = dummy.mosfet.g = "vss"
                    dummy.mosfet.s = dummy.mosfet.b = "vss"
                    dummy.mosfet.finger_width_nm = 1000
                    dummy.mosfet.length_nm = 500
                    dummy.mosfet.fingers = dummy.mosfet.multiplier = 1
                found = measuring.measure(library, block.package, pdk)
                failed = {e.hazard for e in found.errors}
                if implanted:
                    self.assertFalse({"tap_distance", "tap_contacts"} & failed)
                    self.assertIn("tap_distance", [f.hazard for f in found.findings])
                else:
                    self.assertLessEqual({"tap_distance", "tap_contacts"}, failed)
                    (reason,) = [
                        e.reason for e in found.errors if e.hazard == "tap_distance"
                    ]
                    self.assertIn("is dummy1 or dummy2", reason)


def _vss_finger(
    geometry: cell_pb2.Geometry, x: int, polarity: int, implanted: bool
) -> None:
    """A finger 1 um wide, its gate 0.5 um long along y, at x, its source,
    drain and gate on vss; under the implant of `polarity`, and for a PMOS
    in an n-well, where `implanted`."""

    def add(layer: str, x0: int, y0: int, x1: int, y1: int, net: str = "") -> None:
        geometry.shapes.add(
            layer=layer, net=net, rect=cell_pb2.Rect(x0=x0, y0=y0, x1=x1, y1=y1)
        )

    add("diff", x, 0, x + 600, 1000, "vss")
    add("diff", x + 600, 0, x + 1100, 1000)
    add("diff", x + 1100, 0, x + 1700, 1000, "vss")
    add("poly", x + 600, -300, x + 1100, 1300, "vss")
    if not implanted:
        return
    pmos = polarity == circuit_pb2.PMOS
    add("pplus" if pmos else "nplus", x - 200, -500, x + 1900, 1500)
    if pmos:
        add("nwell", x - 500, -800, x + 2200, 1800)


class SignoffTestTest(unittest.TestCase):
    """The sign-off test (signoff/answers_reading.py's `signoff`) of the
    report of the
    inverter on sky130A held to 0.5 um, where both devices fall short: it
    passes exactly where the target lists both within their `at_most`."""

    def setUp(self) -> None:
        pdk = pdk_lib.load("sky130A")
        block, cell = _inverter(pdk)
        found = measuring.measure(
            cell.library(pdk.name), block.package, at_tap_distance(pdk, 500)
        )
        self.ratios = {f.item: f.ratio for f in found.findings}
        self.directory = Path(tempfile.mkdtemp())
        self.report = self.directory / "signoff_report.binpb"
        self.report.write_bytes(found.SerializeToString())
        self.outputs = self.directory / "outputs"
        self.outputs.mkdir()

    def _test(self, *known: str) -> tuple[int, str]:
        by_check: dict[str, exceptions_pb2.CheckExceptions] = {}
        for entry in known:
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
        return f"tap_distance|{item}|{self.ratios[item] + more:.3f}|a test's"

    def test_it_passes_when_each_is_listed_within_its_at_most(self) -> None:
        code, printed = self._test(self._entry("MN"), self._entry("MP"))
        self.assertEqual(code, 0, printed)
        self.assertIn("known, at most", printed)
        self.assertIn("well_bias: none falls short", printed)
        self.assertIn("well_bias: against Ledare's rough estimate", printed)
        self.assertTrue((self.outputs / "signoff_report.txtpb").exists())

    def test_an_unlisted_shortfall_fails(self) -> None:
        code, printed = self._test(self._entry("MN"))
        self.assertEqual(code, 1, printed)
        self.assertIn("tap_distance: MP: ", printed)
        self.assertIn("which known_violations doesn't list on sky130A", printed)

    def test_one_beyond_its_at_most_fails(self) -> None:
        code, printed = self._test(self._entry("MN", -0.01), self._entry("MP"))
        self.assertEqual(code, 1, printed)
        self.assertIn("that known_violations accepts on sky130A", printed)

    def test_an_entry_that_falls_short_of_nothing_fails(self) -> None:
        code, printed = self._test(
            self._entry("MN"), self._entry("MP"), "tap_distance|M9|1.5|misspelt"
        )
        self.assertEqual(code, 1, printed)
        self.assertIn(
            "known_violations lists tap_distance's M9 on sky130A, which doesn't "
            "fall short",
            printed,
        )


if __name__ == "__main__":
    if sys.argv[1:] == ["--tied"]:
        print(json.dumps(_tied()))
    else:
        unittest.main()
