"""Checks that a PDK, as described and simulated by Ledare, behaves physically.

Each check is an invariant that held on every PDK so far, but that a mistake in
a descriptor, the netlister or the PDK's models broke once:

* Fingers: SKY130's models give wrong currents with nf > 1 in ngspice.
* Mismatch scaling: the instance multiplier m gave parallel devices the
  mismatch of a single one.
* Mismatch present: GF180MCU MOSFETs as M instances bypass the mismatch model.
* Corners: library sections mapped to the wrong corner.
* Passives: resistor and capacitor corners tied to MOSFET corners, and
  descriptor estimates far from the models.
* Passive multipliers: the PDKs' own multiplier parameters ("par", "mult",
  "mf") put nothing in parallel.

Run for each PDK: conformance_test.py <pdk name>.
"""

from __future__ import annotations

import math
import statistics
import sys
import unittest
from collections.abc import Sequence

from ic.ledare import units
from ic.ledare.circuit import circuit_pb2
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.schematic import parts
from ic.ledare.schematic.parts import Part
from ic.ledare.schematic.schematic import Block, Netlist, ground
from ic.ledare.sim.simulator import Ac, Op
from ic.ledare.spec.conditions import Condition, corners, nominal
from ic.ledare.spec.spec import evaluate

PDK = ""


def _nominal(pdk: pdk_lib.Pdk) -> Condition:
    (condition,) = nominal.resolve(pdk)
    return condition


def _mosfet_bench(
    devices: Sequence[tuple[str, Part]], polarity: int, vdd: float
) -> Block:
    """Each device biased on its own, gate and drain at mid-supply relative to
    its source, with the drain current through a source named after it."""
    bench = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    bench.add("VDD", parts.vsource(vdd), p="vdd", n="gnd")
    bench.add("VG", parts.vsource(vdd / 2), p="g", n="gnd")
    rail = "gnd" if polarity == circuit_pb2.NMOS else "vdd"
    for name, device in devices:
        drain = f"d_{name}"
        bench.add(f"V{name}", parts.vsource(vdd / 2), p=drain, n="gnd")
        bench.add(name, device, d=drain, g="g", s=rail, b=rail)
    return bench.build("conformance", [ground("gnd")])


def _currents(
    condition: Condition, devices: Sequence[tuple[str, Part]], polarity: int
) -> dict[str, float]:
    bench = _mosfet_bench(devices, polarity, condition.vdd)
    result = condition.simulator.op(bench)
    return {name: abs(result.scalar_i(f"V{name}")) for name, _ in devices}


def _passives(
    condition: Condition, resistor: Part, capacitor: Part
) -> tuple[float, float]:
    """The resistance of `resistor` (at DC) and capacitance of `capacitor`
    (at 1 MHz), each on its own source."""
    frequency = 1e6
    bench = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    bench.add("VR", parts.vsource(1.0), p="r", n="gnd")
    bench.add("R", resistor, a="r", b="gnd", body="gnd")
    bench.add("VC", parts.vsource(0, ac=1.0), p="c", n="gnd")
    bench.add("C", capacitor, a="c", b="gnd")
    block = bench.build("conformance", [ground("gnd")])
    op, ac = condition.simulator.run(block, [Op(), Ac(frequency, frequency, 1)])
    resistance = 1 / abs(op.scalar_i("VR"))
    capacitance = abs(complex(ac.i("VC")[0])) / (2 * math.pi * frequency)
    return resistance, capacitance


class ConformanceTest(unittest.TestCase):
    def setUp(self) -> None:
        self.pdk = pdk_lib.load(PDK)
        self.core = self.pdk.device_class("core")
        self.length = 2 * self.core.min_length_nm
        self.finger = 4 * self.core.min_width_nm

    def test_fingers_match_parallel_devices(self) -> None:
        devices: list[tuple[str, Part]] = []
        for fingers in (2, 4):
            total = fingers * self.finger
            devices.append(
                (f"F{fingers}", self.core.nmos(w=total, l=self.length, fingers=fingers))
            )
            devices.append(
                (
                    f"M{fingers}",
                    self.core.nmos(w=self.finger, l=self.length, multiplier=fingers),
                )
            )
        currents = _currents(_nominal(self.pdk), devices, circuit_pb2.NMOS)
        for fingers in (2, 4):
            ratio = currents[f"F{fingers}"] / currents[f"M{fingers}"]
            with self.subTest(fingers=fingers):
                self.assertAlmostEqual(ratio, 1, delta=0.1)

    def test_mismatch_present_and_reproducible(self) -> None:
        pair = [
            (name, self.core.nmos(w=self.finger, l=self.length)) for name in ("A", "B")
        ]
        without = _currents(_nominal(self.pdk), pair, circuit_pb2.NMOS)
        self.assertEqual(without["A"], without["B"])
        samples = _nominal(self.pdk).monte_carlo(3)
        first = evaluate(lambda c: _currents(c, pair, circuit_pb2.NMOS), samples)
        self.assertTrue(all(s["A"] != s["B"] for s in first))
        self.assertEqual(len({s["A"] for s in first}), 3)

    def test_mismatch_scales_with_parallel_devices(self) -> None:
        """Four parallel devices vary like one device of four times the area."""
        devices = [
            ("WIDE", self.core.nmos(w=4 * self.finger, l=self.length)),
            ("PARALLEL", self.core.nmos(w=self.finger, l=self.length, multiplier=4)),
            (
                "FINGERS",
                self.core.nmos(w=4 * self.finger, l=self.length, fingers=4),
            ),
        ]
        samples = _nominal(self.pdk).monte_carlo(24)
        measured = evaluate(lambda c: _currents(c, devices, circuit_pb2.NMOS), samples)

        def spread(name: str) -> float:
            values = [m[name] for m in measured]
            return statistics.stdev(values) / statistics.mean(values)

        for name in ("PARALLEL", "FINGERS"):
            with self.subTest(name=name):
                self.assertTrue(
                    0.6 < spread(name) / spread("WIDE") < 1.6,
                    f"{name}: {spread(name):.4f} vs {spread('WIDE'):.4f}",
                )

    def test_corners_order_currents(self) -> None:
        devices = {
            "n": [("N", self.core.nmos(w=self.finger, l=self.length))],
            "p": [("P", self.core.pmos(w=self.finger, l=self.length))],
        }
        current: dict[tuple[str, str], float] = {}
        for condition in corners().resolve(self.pdk):
            for kind, polarity in (("n", circuit_pb2.NMOS), ("p", circuit_pb2.PMOS)):
                name = devices[kind][0][0]
                current[(condition.corner, kind)] = _currents(
                    condition, devices[kind], polarity
                )[name]
        for kind in ("n", "p"):
            with self.subTest(kind=kind):
                self.assertGreater(current[("ff", kind)], current[("tt", kind)])
                self.assertGreater(current[("tt", kind)], current[("ss", kind)])
        # The first letter of a mixed corner is the NMOS.
        self.assertGreater(current[("fs", "n")], current[("tt", "n")])
        self.assertLess(current[("fs", "p")], current[("tt", "p")])
        self.assertLess(current[("sf", "n")], current[("tt", "n")])
        self.assertGreater(current[("sf", "p")], current[("tt", "p")])

    def test_passives_are_typical_at_every_corner_and_match_estimates(self) -> None:
        resistor_class = self.pdk.resistor_class("poly_high")
        resistor = resistor_class.resistor(l=units.um(10))
        capacitor_class = self.pdk.capacitor_class("mim")
        side = 4 * capacitor_class.descriptor.min_width_nm
        capacitor = capacitor_class.capacitor(w=side, l=side)
        values = {
            c.corner: _passives(c, resistor, capacitor)
            for c in corners().resolve(self.pdk)
        }
        typical_r, typical_c = values["tt"]
        for corner, (resistance, capacitance) in values.items():
            with self.subTest(corner=corner):
                self.assertAlmostEqual(resistance / typical_r, 1, delta=1e-3)
                self.assertAlmostEqual(capacitance / typical_c, 1, delta=1e-3)
        d = resistor_class.descriptor
        width = d.fixed_width_nm or d.min_width_nm
        estimate_r = d.sheet_resistance.ohms * 10_000 / width + d.end_resistance.ohms
        estimate_c = (
            capacitor_class.descriptor.density_ff_per_um2 * (side / 1000) ** 2 * 1e-15
        )
        self.assertAlmostEqual(typical_r / estimate_r, 1, delta=0.1)
        self.assertAlmostEqual(typical_c / estimate_c, 1, delta=0.1)

    def test_passive_multipliers_are_parallel_devices(self) -> None:
        resistor_class = self.pdk.resistor_class("poly_high")
        capacitor_class = self.pdk.capacitor_class("mim")
        side = capacitor_class.descriptor.min_width_nm

        def values(multiplier: int) -> tuple[float, float]:
            return _passives(
                _nominal(self.pdk),
                resistor_class.resistor(l=units.um(10), multiplier=multiplier),
                capacitor_class.capacitor(w=side, l=side, multiplier=multiplier),
            )

        (r1, c1), (r2, c2) = values(1), values(2)
        self.assertAlmostEqual(r1 / r2, 2, delta=1e-3)
        self.assertAlmostEqual(c2 / c1, 2, delta=1e-3)


if __name__ == "__main__":
    PDK = sys.argv.pop(1)
    unittest.main()
