# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Holds the specimen that mixes classes, pass_gate, in each of its forms, to
what step 5 of docs/proposals/done/mosfet_classes.md asks of its machine-readable reports: for
each hazard whose figure varies by class, its 6 V devices (`thick_oxide`,
MN1 and MP1) are held to their class's figure and its 3.3 V devices
(`core`, MN2 and MP2) to theirs, each figure read here from the PDK
package's own compiled descriptor and estimates
(pdks/gf180mcuD/gf180mcuD.txtpb, gf180mcuD_estimates.txtpb), with a check,
where the two classes' figures differ, that they do, so that a report that
held both classes to one figure fails:

- the voltages, each device's quantities and each class's supply, from the
  voltage check's report;
- the tap distance, from the sign-off report, whose one finding of a block
  that falls short nowhere is its worst device, and from a witness run of
  the sign-off program;
- the device sizes' bins, from the sign-off report and the witness run;
- hot carriers, from the hot carrier check's report, where the 6 V devices
  conduct at a V_DS past the core figure and within their own;
- the stress estimate, from the block under test after layout and the
  check's report of what ngspice simulated of it;
- and the narrow poly, whose figure stays the one of the PDK package's
  estimate for both classes, twice the base poly's least width, by its
  recorded decision (decisions/pdks_and_tools.md, "... one figure serves the
  5 and 6 V devices too ...").

The sign-off report records a check that holds a figure by its worst item
where none falls short, and a rule's check, the device sizes', by what falls
short alone (decisions/signoff.md, "A sign-off report's findings are flat,
..."), so the report of this specimen, which falls short of neither, names
one device of the tap distance and none of the device sizes. Likewise, pure
MOSFET gates carry no DC current in the specimen's own operating points, so
its narrow-poly report records no measured net. Witness runs of the build's
own programs on the specimen's own cells and circuit exercise every device
directly:
- scaled tap distances (a thousandth of the PDK's) so every device reports
  its class's tap-distance rule;
- two selective model-bin runs (one rejecting only `thick_oxide` cells and
  one rejecting only `core` cells) so any `thick_oxide` -> `core` bin
  fallback fails;
- a narrow-poly run with DC gate current through a core poly run (`en`,
  outside Dualgate) and a thick-oxide poly run (`enb`, inside Dualgate),
  verifying both classes' poly is measured against the same 0.36 um limit.

Each form of the specimen draws the same circuit: pass_gate, each class in a
frame of its own (step 5), and pass_gate_one_frame, both in one frame (step 6),
which the environment names by SPECIMEN.

Usage: class_figures_test.py, with the files that its target gives in the
environment.
"""

from __future__ import annotations

import math
import os
import subprocess
import tempfile
import unittest
from collections.abc import Collection
from dataclasses import dataclass
from pathlib import Path

from google.protobuf import text_format
from python.runfiles import runfiles

from ledare.circuit import circuit_pb2
from ledare.layout import cell_pb2
from ledare.pdk import estimates_pb2, model_bins_pb2, pdk_pb2
from ledare.signoff import readings_pb2, report_pb2
from ledare.signoff.hot_carriers import hot_carriers_report_pb2
from ledare.signoff.poly_currents import poly_currents_report_pb2
from ledare.signoff.voltages import voltages_report_pb2
from ledare.spec import spec_report_pb2
from ledare.spec.dut import dut_pb2

THICK = "thick_oxide"
CORE = "core"

# The form of the specimen under test, the name of its block.
SPECIMEN = os.environ["SPECIMEN"]

# The witness run's tap distances, a thousandth of the PDK's, so that every
# device falls short of them and its finding records its class's figure.
SCALE = 1000

# The voltage check's quantities by the descriptor's fields that hold them.
GATE_AND_CHANNEL = {
    "V_GS": "gate_source",
    "V_GD": "gate_drain",
    "V_GB": "gate_body",
    "V_DS": "drain_source",
}
JUNCTION_FORWARD = {"forward V_SB", "forward V_DB"}
JUNCTION_REVERSE = {"reverse V_SB", "reverse V_DB"}
VOLTAGE_QUANTITIES = set(GATE_AND_CHANNEL) | JUNCTION_FORWARD | JUNCTION_REVERSE


def _runfile(path: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(path) if files is not None else None
    assert located is not None, path
    return Path(located)


def _file(name: str) -> Path:
    """The file that the environment names by `name`."""
    return _runfile(os.environ[name])


def _among(name: str, basename: str) -> Path:
    """Of the files that the environment names by `name`, the one called
    `basename`."""
    (found,) = [p for p in os.environ[name].split() if p.endswith("/" + basename)]
    return _runfile(found)


@dataclass(frozen=True)
class _Mosfet:
    name: str
    device_class: str
    polarity: str
    cell: str
    finger_width_nm: int
    length_nm: int


def _mosfets(package: circuit_pb2.Package) -> dict[str, _Mosfet]:
    """The MOSFETs of the circuit's top module, by name."""
    (top,) = [m for m in package.modules if m.name == package.top]
    found = {}
    for device in top.netlist.devices:
        assert device.WhichOneof("kind") == "mosfet", device.name
        m = device.mosfet
        found[device.name] = _Mosfet(
            name=device.name,
            device_class=m.device_class,
            polarity="nmos" if m.polarity == circuit_pb2.NMOS else "pmos",
            cell=m.cell,
            finger_width_nm=m.finger_width_nm,
            length_nm=m.length_nm,
        )
    return found


def _volts(quantity: object) -> float:
    """A figure's quantity in V, as the descriptor states it."""
    assert getattr(quantity, "unit") == "V", quantity
    return float(getattr(quantity, "value"))


def _spice(value: str) -> float:
    """A SPICE number, with its scale's suffix, as an extracted card's
    parameters write it."""
    scales = {"f": 1e-15, "p": 1e-12, "n": 1e-9, "u": 1e-6, "m": 1e-3}
    if value[-1] in scales:
        return float(value[:-1]) * scales[value[-1]]
    return float(value)


@dataclass(frozen=True)
class _Coefficients:
    kvth0: float
    ku0: float
    wkvth0: float
    wku0: float
    reference: float

    def shift(self, w: float, l: float, sa: float, sb: float) -> float:
        """The rise of a finger's Vth0, as ledare/sim/stress.py's `shift`
        gives it at a scale of 1."""
        od = 1.0 / (sa + l / 2.0) + 1.0 / (sb + l / 2.0)
        reference = 2.0 / (self.reference + l / 2.0)
        return self.kvth0 / (1.0 + self.wkvth0 / w) * (od - reference)


class ClassFiguresTest(unittest.TestCase):
    pdk: pdk_pb2.Pdk
    estimates: dict[str, estimates_pb2.PdkEstimate]
    mosfets: dict[str, _Mosfet]
    signoff: report_pb2.SignoffReport
    witness_thick: report_pb2.SignoffReport
    witness_core: report_pb2.SignoffReport
    narrow_poly_witness: poly_currents_report_pb2.PolyCurrentsReport

    @classmethod
    def setUpClass(cls) -> None:
        cls.pdk = pdk_pb2.Pdk.FromString(_file("DESCRIPTOR").read_bytes())
        estimates = estimates_pb2.Estimates.FromString(_file("ESTIMATES").read_bytes())
        cls.estimates = {e.name: e for e in estimates.estimates}
        cls.mosfets = _mosfets(
            circuit_pb2.Package.FromString(_file("CIRCUIT").read_bytes())
        )
        cls.signoff = report_pb2.SignoffReport.FromString(
            _among("REPORTS", f"{SPECIMEN}_gf180mcuD_signoff_report.binpb").read_bytes()
        )
        thick_cells = {m.cell for m in cls.mosfets.values() if m.device_class == THICK}
        core_cells = {m.cell for m in cls.mosfets.values() if m.device_class == CORE}
        cls.witness_thick = _witness(reject_cells=thick_cells, scale_taps=True)
        cls.witness_core = _witness(reject_cells=core_cells, scale_taps=False)
        cls.narrow_poly_witness = _narrow_poly_witness()

    # The specimen and the PDK's classes.

    def _class(self, name: str) -> pdk_pb2.DeviceClass:
        (found,) = [c for c in self.pdk.device_classes if c.name == name]
        return found

    def _of(self, device_class: str) -> list[_Mosfet]:
        return [m for m in self.mosfets.values() if m.device_class == device_class]

    def test_the_specimen_mixes_the_classes_at_their_least_lengths(self) -> None:
        self.assertEqual(
            {
                "MN1": (THICK, "nmos"),
                "MP1": (THICK, "pmos"),
                "MN2": (CORE, "nmos"),
                "MP2": (CORE, "pmos"),
            },
            {n: (m.device_class, m.polarity) for n, m in self.mosfets.items()},
        )
        for m in self.mosfets.values():
            polar = getattr(self._class(m.device_class), m.polarity)
            self.assertEqual(polar.cell, m.cell, m.name)
            self.assertEqual(polar.min_length_nm, m.length_nm, m.name)
        # The descriptor's 6 V cells, the ones that Dualgate makes.
        self.assertEqual({"nfet_06v0", "pfet_06v0"}, {m.cell for m in self._of(THICK)})

    # The voltages.

    def _figures(self, device_class: str, polarity: str) -> pdk_pb2.TerminalVoltages:
        (found,) = [
            m
            for m in self.pdk.signoff.voltages.limits.mosfets
            if m.device_class == device_class
        ]
        return getattr(found, polarity)

    def _forward_bias(self, device_class: str, polarity: str) -> float:
        estimate = self.estimates["estimated_forward_bias"]
        (found,) = [
            m
            for m in estimate.signoff.voltages.limits.mosfets
            if m.device_class == device_class
        ]
        return _volts(getattr(found, polarity).forward_bias.at_most)

    def _gate_and_channel(
        self, device_class: str, polarity: str, quantity: str
    ) -> float:
        field = GATE_AND_CHANNEL[quantity]
        return _volts(getattr(self._figures(device_class, polarity), field).at_most)

    def test_voltages(self) -> None:
        report = voltages_report_pb2.VoltagesReport.FromString(
            _among(
                "REPORTS", f"{SPECIMEN}_gf180mcuD_voltages_report.binpb"
            ).read_bytes()
        )
        self.assertEqual("", report.error)
        self.assertEqual("", report.unchecked)
        # Every device's eight quantities, independently in both phases (DC
        # operating points and transient activity).
        for phase, findings in (
            ("terminals", list(report.terminals)),
            ("transients", list(report.transients)),
        ):
            held: dict[str, set[str]] = {}
            for finding in findings:
                m = self.mosfets[finding.device]
                self.assertEqual(
                    m.device_class, finding.device_class, (phase, finding.item)
                )
                seen = held.setdefault(m.name, set())
                self.assertNotIn(finding.quantity, seen, (phase, finding.item))
                seen.add(finding.quantity)
                if finding.quantity in GATE_AND_CHANNEL:
                    figure = self._gate_and_channel(
                        m.device_class, m.polarity, finding.quantity
                    )
                    self.assertEqual(figure, finding.limit_v, (phase, finding.item))
                    self.assertEqual("", finding.unchecked, (phase, finding.item))
                elif finding.quantity in JUNCTION_FORWARD:
                    figure = self._forward_bias(m.device_class, m.polarity)
                    self.assertEqual(figure, finding.limit_v, (phase, finding.item))
                    self.assertEqual(
                        "estimated_forward_bias",
                        finding.estimate,
                        (phase, finding.item),
                    )
                    self.assertEqual("", finding.unchecked, (phase, finding.item))
                elif finding.quantity in JUNCTION_REVERSE:
                    # A junction's reverse bias, of which the manual gives no
                    # figure for either class.
                    self.assertNotEqual("", finding.unchecked, (phase, finding.item))
                else:
                    self.fail(f"{phase}: unexpected quantity {finding.quantity!r}")
            self.assertEqual(set(self.mosfets), set(held), phase)
            for name, quantities in held.items():
                self.assertEqual(VOLTAGE_QUANTITIES, quantities, (phase, name))
        # The 6 V figures are not the 3.3 V ones, polarity by polarity.
        for polarity in ("nmos", "pmos"):
            for quantity in GATE_AND_CHANNEL:
                thick = self._gate_and_channel(THICK, polarity, quantity)
                core = self._gate_and_channel(CORE, polarity, quantity)
                self.assertGreater(thick, core, (polarity, quantity))
        # The use's highest supply against each class, by the least of the
        # figures that it bounds.
        supplies = {s.device_class: s for s in report.supplies}
        self.assertEqual({THICK, CORE}, set(supplies))
        for device_class, supply in supplies.items():
            least = min(
                self._gate_and_channel(device_class, polarity, quantity)
                for polarity in ("nmos", "pmos")
                for quantity in supply.bound
            )
            self.assertEqual(least, supply.limit_v, device_class)
        self.assertGreater(supplies[THICK].limit_v, supplies[CORE].limit_v)

    # The tap distance.

    def _rules(self, device_class: str) -> list[pdk_pb2.TapRule]:
        return [
            r
            for r in self.pdk.signoff.tap_distance.limits.rules
            if r.device_class == device_class
        ]

    def _tap_distance_nm(self, device_class: str, well_space_nm: float) -> int:
        """The least distance that the class's rules allow at a space to an
        n-well: of each rule, the step of the greatest space at or below
        it."""
        allowed = []
        for rule in self._rules(device_class):
            steps = sorted(rule.steps, key=lambda s: s.well_space_nm)
            allowed.append(
                [s for s in steps if s.well_space_nm <= well_space_nm][-1].distance_nm
            )
        return min(allowed)

    def _stepped(self, device_class: str) -> bool:
        return any(len(r.steps) > 1 for r in self._rules(device_class))

    def test_tap_distance(self) -> None:
        # The 6 V devices' rules (DF.13_MV and DF.14_MV, LU.3 and LU.4 at
        # every y) don't step by the space to an n-well; the core's do.
        self.assertFalse(self._stepped(THICK))
        self.assertTrue(self._stepped(CORE))
        thick_nm = self._tap_distance_nm(THICK, math.inf)
        # The sign-off report's one finding, its worst device, which falls
        # short of nothing: a 6 V device, held to its class's figure.
        (worst,) = [f for f in self.signoff.findings if f.hazard == "tap_distance"]
        self.assertEqual(THICK, self.mosfets[worst.item].device_class)
        self.assertEqual(thick_nm / 1000, worst.limit)
        self.assertFalse(worst.HasField("well_space_um"))
        self.assertLessEqual(worst.ratio, 1.0)
        # The witness run: every device, each by its class's rules.
        found = {
            f.item: f for f in self.witness_thick.findings if f.hazard == "tap_distance"
        }
        self.assertEqual(set(self.mosfets), set(found))
        core_nm: set[int] = set()
        for name, finding in found.items():
            m = self.mosfets[name]
            self.assertGreater(finding.ratio, 1.0, name)
            if m.device_class == THICK:
                self.assertFalse(finding.HasField("well_space_um"), name)
                self.assertAlmostEqual(thick_nm, finding.limit * 1000 * SCALE, 6, name)
            else:
                self.assertTrue(finding.HasField("well_space_um"), name)
                expected = self._tap_distance_nm(CORE, finding.well_space_um * 1000)
                self.assertAlmostEqual(expected, finding.limit * 1000 * SCALE, 6, name)
                core_nm.add(expected)
        # Where the core devices stand from an n-well, their class allows
        # them more than the 6 V class does.
        self.assertTrue(core_nm)
        for figure in core_nm:
            self.assertNotEqual(thick_nm, figure)

    # The device sizes' bins.

    def test_device_sizes(self) -> None:
        bins = model_bins_pb2.ModelBins.FromString(_file("BINS").read_bytes())
        cells = {c.cell: c for c in bins.cells}

        def holds(cell: str, m: _Mosfet) -> bool:
            return any(
                b.min_width_nm <= m.finger_width_nm <= b.max_width_nm
                and b.min_length_nm <= m.length_nm <= b.max_length_nm
                for b in cells[cell].bins
            )

        # The check ran, and none of the devices falls outside its cell's
        # bins.
        self.assertIn("device_sizes", self.signoff.checked)
        self.assertEqual(
            [], [f.item for f in self.signoff.findings if f.hazard == "device_sizes"]
        )
        for m in self.mosfets.values():
            self.assertTrue(holds(m.cell, m), m.name)
        # A core device's least length is in no bin of a 6 V cell's, while
        # the 6 V fingers also fit inside the core cells' bins — so a witness
        # that rejects every cell at once could miss a thick_oxide -> core
        # fallback in bin containment.
        for m in self._of(CORE):
            counterpart = getattr(self._class(THICK), m.polarity).cell
            self.assertFalse(holds(counterpart, m), m.name)
        for m in self._of(THICK):
            counterpart = getattr(self._class(CORE), m.polarity).cell
            self.assertTrue(holds(counterpart, m), m.name)
        # Two selective witness runs: rejecting only thick_oxide cells fails
        # only thick_oxide devices, and rejecting only core cells fails only
        # core devices, each naming its own class's cell.
        for label, report, expected_class in (
            ("reject_thick", self.witness_thick, THICK),
            ("reject_core", self.witness_core, CORE),
        ):
            found = {f.item: f for f in report.findings if f.hazard == "device_sizes"}
            expected = {m.name for m in self._of(expected_class)}
            self.assertEqual(expected, set(found), label)
            for name, finding in found.items():
                cell = self.mosfets[name].cell
                self.assertIn(
                    f"in no bin of {cell}'s models", finding.context, (label, name)
                )

    # Hot carriers.

    def test_hot_carriers(self) -> None:
        report = hot_carriers_report_pb2.HotCarriersReport.FromString(
            _among(
                "REPORTS", f"{SPECIMEN}_gf180mcuD_hot_carriers_report.binpb"
            ).read_bytes()
        )
        self.assertEqual("", report.error)
        self.assertEqual("", report.unchecked)
        estimate = self.estimates["estimated_hot_carriers"]
        fraction = estimate.signoff.hot_carriers.limits.drain.fraction
        self.assertEqual(fraction, report.fraction)
        # Every device, each at its class's least length.
        self.assertEqual(0, report.longer)
        devices = {d.device: d for d in report.devices}
        self.assertEqual(set(self.mosfets), set(devices))
        limits = {}
        for name, device in devices.items():
            m = self.mosfets[name]
            self.assertEqual(m.device_class, device.device_class, name)
            self.assertAlmostEqual(m.length_nm / 1000, device.length_um, 9, name)
            most = self._gate_and_channel(m.device_class, m.polarity, "V_DS")
            self.assertAlmostEqual(fraction * most, device.drain.limit, 9, name)
            limits[m.device_class, m.polarity] = device.drain.limit
        for polarity in ("nmos", "pmos"):
            self.assertGreater(limits[THICK, polarity], limits[CORE, polarity])
        # The switch's 6 V devices conduct at a V_DS past the core figure
        # and within their own, by the bench's input at three quarters of
        # the supply: held to the core's, each would fall short.
        for m in self._of(THICK):
            drain = devices[m.name].drain
            self.assertFalse(drain.over, m.name)
            self.assertGreater(drain.value, limits[CORE, m.polarity], m.name)
            self.assertLessEqual(drain.value, drain.limit, m.name)

    # The stress estimate.

    def _stress(self, device_class: str, polarity: str) -> _Coefficients:
        estimate = self.estimates["estimated_diffusion_stress"]
        (found,) = [
            c
            for c in estimate.stress.classes
            if c.device_class == device_class and c.polarity == polarity
        ]
        self.assertEqual("V*m", found.kvth0.unit)
        for field in ("ku0", "wkvth0", "wku0", "reference"):
            self.assertEqual("m", getattr(found, field).unit, field)
        return _Coefficients(
            kvth0=found.kvth0.value,
            ku0=found.ku0.value,
            wkvth0=found.wkvth0.value,
            wku0=found.wku0.value,
            reference=found.reference.value,
        )

    def test_stress_estimate(self) -> None:
        (path,) = [
            p
            for p in os.environ["BLOCKS_UNDER_TEST"].split()
            if "_postlayout_simulations/" in p
        ]
        block = dut_pb2.BlockUnderTest.FromString(_runfile(path).read_bytes())
        # The coefficients that what ngspice read back is held to, by cell:
        # each class's and polarity's of the estimate.
        held = {c.cell: c for c in block.cells}
        for device_class in (THICK, CORE):
            for polarity in ("nmos", "pmos"):
                cell = getattr(self._class(device_class), polarity).cell
                want = self._stress(device_class, polarity)
                got = held[cell]
                self.assertEqual(
                    (want.kvth0, want.ku0, want.wkvth0, want.wku0, want.reference),
                    (got.kvth0, got.ku0, got.wkvth0, got.wku0, got.reference),
                    cell,
                )
        # The extracted netlist's 6 V fingers, whose SA and SB shift them by
        # their class's coefficients, and by the core's otherwise.
        (extracted,) = [
            m for m in block.dut.testbench.modules if m.name.endswith("_extracted")
        ]
        mosfet_cells = {
            getattr(c, polarity).cell
            for c in self.pdk.device_classes
            for polarity in ("nmos", "pmos")
        }
        fingers: dict[str, list[dict[str, str]]] = {}
        for card in extracted.cards.cards:
            if card.device.cell in mosfet_cells:
                parameters = {p.name: p.value for p in card.device.parameters}
                fingers.setdefault(card.device.cell, []).append(parameters)
        for m in self._of(THICK):
            (parameters,) = fingers[m.cell]
            w, l, sa, sb = (_spice(parameters[k]) for k in ("w", "l", "sa", "sb"))
            own = self._stress(THICK, m.polarity).shift(w, l, sa, sb)
            core = self._stress(CORE, m.polarity).shift(w, l, sa, sb)
            self.assertNotEqual(0.0, own, m.name)
            self.assertGreater(abs(own - core), 1e-6 * abs(own), m.name)
        # What the check after layout simulated of it, read back from
        # ngspice: every finger of both classes shifted, each held to its own
        # cell's coefficients with no problem, at the estimate's own scale.
        report = text_format.Parse(
            _file("POSTLAYOUT").read_text(), spec_report_pb2.SpecReport()
        )
        (stressed,) = report.stressed
        self.assertEqual("estimated_diffusion_stress", stressed.estimate)
        self.assertFalse(stressed.declined)
        self.assertEqual(len(self.mosfets), stressed.fingers)
        self.assertEqual(
            {m.cell for m in self.mosfets.values()},
            set(fingers),
        )
        self.assertGreater(stressed.read_back_sessions, 0)
        self.assertEqual(stressed.instances, stressed.read_back_instances)
        self.assertEqual(stressed.instances, stressed.read_back_fingers)
        self.assertEqual([1.0], list(stressed.read_back_scales))
        self.assertEqual([], list(stressed.read_back_problems))
        self.assertTrue(all(e.passed for e in report.expectations))

    # The narrow poly.

    def test_narrow_poly(self) -> None:
        report = poly_currents_report_pb2.PolyCurrentsReport.FromString(
            _among(
                "REPORTS", f"{SPECIMEN}_gf180mcuD_narrow_poly_report.binpb"
            ).read_bytes()
        )
        self.assertEqual("", report.error)
        self.assertEqual("", report.unchecked)
        (poly,) = [layer for layer in self.pdk.layout.layers if layer.name == "poly"]
        (marker,) = self.pdk.layout.mos_markers
        (marked,) = [layer for layer in marker.layers if layer.name == "poly"]
        # The one figure, of the base poly's least width, PL.1's 3.3 V
        # figure, not Dualgate's.
        self.assertEqual(poly.min_width_nm / 1000, report.least_um)
        self.assertNotEqual(marked.min_width_nm, poly.min_width_nm)
        estimate = self.estimates["estimated_narrow_poly"]
        multiple = estimate.signoff.narrow_poly.limits.figure.least_width_multiple
        self.assertEqual(2, multiple)
        self.assertIn("estimated_narrow_poly", [e.estimate for e in report.estimated])
        shared_limit_um = multiple * report.least_um
        marked_limit_um = multiple * marked.min_width_nm / 1000
        self.assertGreater(marked_limit_um, shared_limit_um)
        # The cell's poly, which the check counts whole, both classes' gates:
        # under the Dualgate band and outside it.
        library = cell_pb2.Library.FromString(_file("CELLS").read_bytes())
        (top,) = [c for c in library.cells if c.name == library.top]
        self.assertEqual([], list(top.geometry.placements))
        shapes = list(top.geometry.shapes)
        (band,) = [s.rect for s in shapes if s.layer == marker.layer]
        polys = [s.rect for s in shapes if s.layer == "poly"]
        self.assertEqual(len(polys), report.poly_shapes)
        inside = [r for r in polys if _within(r, band)]
        self.assertTrue(inside)
        self.assertTrue(len(inside) < len(polys))
        # The specimen's own operating points carry no DC gate current, so
        # its report measures no net; the witness run puts DC gate current
        # through a core poly run (`en`, outside Dualgate) and a thick-oxide
        # poly run (`enb`, inside Dualgate) on the specimen's real cells.
        witness = self.narrow_poly_witness
        self.assertEqual("", witness.error)
        self.assertEqual("", witness.unchecked)
        self.assertEqual(report.least_um, witness.least_um)
        self.assertEqual(len(polys), witness.poly_shapes)
        nets = {n.item: n for n in witness.nets}
        self.assertEqual({"en", "enb"}, set(nets))
        for name, net in nets.items():
            self.assertAlmostEqual(shared_limit_um, net.limit, 9, name)
            self.assertTrue(net.runs, name)
            critical = [r for r in net.runs if r.critical]
            self.assertTrue(critical, name)
            rects = [rect for r in net.runs for rect in r.local_shapes]
            self.assertTrue(rects, name)
            if name == "en":
                self.assertTrue(
                    all(not _overlaps(rect, band) for rect in rects),
                    (name, rects, band),
                )
                # Core gate (0.28 um) is narrower than the 0.36 um limit.
                narrowest = min(r.narrowest_um for r in critical)
                self.assertLess(narrowest, shared_limit_um, name)
                self.assertAlmostEqual(shared_limit_um / narrowest, net.ratio, 6, name)
                self.assertTrue(net.over, name)
            else:
                self.assertTrue(
                    all(_within(rect, band) for rect in rects),
                    (name, rects, band),
                )
                # Thick-oxide gate (0.55 um) stands above the shared 0.36 um
                # limit (not Dualgate's 2 * 0.20 = 0.40 um), and its ratio
                # uses 0.36 / 0.55 rather than 0.40 / 0.55.
                narrowest = min(r.narrowest_um for r in critical)
                self.assertGreater(narrowest, shared_limit_um, name)
                self.assertAlmostEqual(shared_limit_um / narrowest, net.ratio, 6, name)
                self.assertFalse(net.over, name)


def _within(inner: cell_pb2.Rect, outer: cell_pb2.Rect) -> bool:
    return (
        outer.x0 <= inner.x0
        and outer.y0 <= inner.y0
        and inner.x1 <= outer.x1
        and inner.y1 <= outer.y1
    )


def _overlaps(a: cell_pb2.Rect, b: cell_pb2.Rect) -> bool:
    return a.x0 < b.x1 and b.x0 < a.x1 and a.y0 < b.y1 and b.y0 < a.y1


def _scaled(descriptor: pdk_pb2.Pdk) -> pdk_pb2.Pdk:
    """The descriptor with each tap distance a `SCALE`th of the PDK's."""
    witness = pdk_pb2.Pdk()
    witness.CopyFrom(descriptor)
    for rule in witness.signoff.tap_distance.limits.rules:
        for step in rule.steps:
            assert step.distance_nm % SCALE == 0, step
            step.distance_nm //= SCALE
    return witness


def _bins_rejecting(
    bins: model_bins_pb2.ModelBins, reject_cells: Collection[str]
) -> model_bins_pb2.ModelBins:
    """Copy of `bins` keeping every cell's real bins except `reject_cells`,
    which are replaced with one 100 um x 50 um bin holding no specimen
    finger."""
    witness = model_bins_pb2.ModelBins()
    for cell in bins.cells:
        if cell.cell in reject_cells:
            found = witness.cells.add(cell=cell.cell)
            found.bins.add(
                min_width_nm=100000,
                max_width_nm=100001,
                min_length_nm=50000,
                max_length_nm=50001,
            )
        else:
            witness.cells.add().CopyFrom(cell)
    return witness


def _witness(
    *, reject_cells: Collection[str], scale_taps: bool
) -> report_pb2.SignoffReport:
    """The sign-off program's report of the specimen's cells and circuit by
    selective witness bins and optionally scaled tap distances."""
    descriptor = pdk_pb2.Pdk.FromString(_file("DESCRIPTOR").read_bytes())
    bins = model_bins_pb2.ModelBins.FromString(_file("BINS").read_bytes())
    with tempfile.TemporaryDirectory() as directory:
        here = Path(directory)
        (here / "descriptor.binpb").write_bytes(
            (_scaled(descriptor) if scale_taps else descriptor).SerializeToString()
        )
        (here / "bins.binpb").write_bytes(
            _bins_rejecting(bins, reject_cells).SerializeToString()
        )
        subprocess.run(
            [
                str(_file("SIGNOFF")),
                "report",
                f"--cells={_file('CELLS')}",
                f"--circuit={_file('CIRCUIT')}",
                f"--descriptor={here / 'descriptor.binpb'}",
                f"--bins={here / 'bins.binpb'}",
                f"--config={_file('CONFIG')}",
                f"--report={here / 'report.binpb'}",
            ],
            check=True,
        )
        return report_pb2.SignoffReport.FromString((here / "report.binpb").read_bytes())


def _narrow_poly_witness() -> poly_currents_report_pb2.PolyCurrentsReport:
    """Run `narrow_poly_report_program` on the specimen's real cells and
    circuit with synthetic DC gate currents through both classes' gates:
    `MN2.g` on `en` (a core device, outside Dualgate) and `MP1.g` on `enb` (a
    thick-oxide device, inside Dualgate, balanced by `MP2.d`/`MP2.s`)."""
    circuit = circuit_pb2.Package.FromString(_file("CIRCUIT").read_bytes())
    condition = "tt, passives typical, 125 \u00b0C, vdd 3.3 V"
    readings = readings_pb2.PoolReadings(
        spec=True,
        kind="narrow_poly",
        read=True,
        declared=readings_pb2.PoolReadings.Declared(
            states=[readings_pb2.PoolReadings.State(name="witness")],
            no_activity="synthetic DC witness for narrow_poly",
        ),
        use=readings_pb2.PoolReadings.Use(
            temperature_c=125.0,
            conditions=[
                readings_pb2.PoolReadings.Condition(
                    corner="tt",
                    passive_corner="typical",
                    temperature_c=125.0,
                    supply_scale=1.0,
                    supply_class="core",
                    vdd=3.3,
                    described=condition,
                )
            ],
        ),
        dut=circuit,
        currents=[
            readings_pb2.PoolReadings.Reading(
                state="witness",
                condition=condition,
                held=readings_pb2.PoolReadings.Held(
                    devices=[
                        readings_pb2.PoolReadings.HeldDevice(
                            name="MN1",
                            terminals=["d", "g", "s", "b"],
                            values=[0.0, 0.0, 0.0, 0.0],
                        ),
                        readings_pb2.PoolReadings.HeldDevice(
                            name="MP1",
                            terminals=["d", "g", "s", "b"],
                            values=[0.0, 1e-3, 0.0, 0.0],
                        ),
                        readings_pb2.PoolReadings.HeldDevice(
                            name="MN2",
                            terminals=["d", "g", "s", "b"],
                            values=[0.0, 1e-3, 0.0, 0.0],
                        ),
                        readings_pb2.PoolReadings.HeldDevice(
                            name="MP2",
                            terminals=["d", "g", "s", "b"],
                            values=[-1e-3, 0.0, 1e-3, 0.0],
                        ),
                    ]
                ),
            )
        ],
    )
    with tempfile.TemporaryDirectory() as directory:
        here = Path(directory)
        readings_path = here / "readings.binpb"
        report_path = here / "report.binpb"
        readings_path.write_bytes(readings.SerializeToString(deterministic=True))
        subprocess.run(
            [
                str(_file("NARROW_POLY")),
                "report",
                f"--cells={_file('CELLS')}",
                f"--circuit={_file('CIRCUIT')}",
                "--pdk=gf180mcuD",
                f"--descriptor={_file('DESCRIPTOR')}",
                f"--config={_file('NARROW_POLY_CONFIG')}",
                f"--block=//ledare/tests/thick_oxide_specimen_test:{SPECIMEN}",
                f"--readings={readings_path}",
                f"--pool-answers={_file('POOL_ANSWERS')}",
                f"--report={report_path}",
            ],
            check=True,
        )
        return poly_currents_report_pb2.PolyCurrentsReport.FromString(
            report_path.read_bytes()
        )


if __name__ == "__main__":
    unittest.main()
