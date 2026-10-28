from __future__ import annotations

import unittest

from ic.ledare import units
from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout import operating_point
from ic.ledare.parameters_pb2 import NoParameters, NoRequirements
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.schematic import parts
from ic.ledare.schematic.intents import moderate_match
from ic.ledare.schematic.schematic import GROUND, Block, Netlist, ground, inout
from ic.ledare.spec import spec as spec_lib
from ic.ledare.spec.conditions import Condition
from ic.ledare.spec.sampling_error import assert_sigma
from ic.ledare.spec.spec import Spec


def _mirror(pdk: pdk_lib.Pdk) -> Block:
    """A 1 : 2 current mirror, the diode M1 on iin."""
    netlist = Netlist()
    core = pdk.device_class("core")
    unit = core.nmos(w=units.um(2), l=units.um(1))
    double = core.nmos(w=units.um(2), l=units.um(1), multiplier=2)
    netlist.add("M1", unit, d="iin", g="iin", s="vss", b="vss")
    netlist.add("M2", double, d="iout", g="iin", s="vss", b="vss")
    netlist.add_intents(
        *moderate_match(
            (
                "M1",
                "M2",
            )
        )
    )
    return netlist.build("mirror", [inout("iin"), inout("iout"), ground("vss")])


def _wrapped(pdk: pdk_lib.Pdk) -> Block:
    """The mirror inside a block of its own, as instance X1."""
    netlist = Netlist()
    netlist.add("X1", _mirror(pdk), iin="iin", iout="iout", vss="vss")
    return netlist.build("wrapped", [inout("iin"), inout("iout"), ground("vss")])


def _bench(dut: Block, condition: Condition) -> Block:
    """10 uA into the mirror's input, its output at half the supply."""
    netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    netlist.add("DUT", dut, iin="iin", iout="iout", vss=GROUND)
    netlist.add("VDD", parts.vsource(condition.vdd), p="vdd", n=GROUND)
    netlist.add("IIN", parts.isource(10e-6), p="vdd", n="iin")
    netlist.add("VOUT", parts.vsource(condition.vdd / 2), p="iout", n=GROUND)
    return netlist.build("testbench", [ground(GROUND)])


class _MirrorSpec(Spec[NoParameters, NoRequirements]):
    @spec_lib.operating_point(typical=True)
    def fed(self, condition: Condition) -> Block:
        return _bench(self.dut, condition)


class _UnbiasedSpec(
    Spec[NoParameters, NoRequirements],
    no_operating_point="a fixture of the mirror whose spec declares no DC state",
):
    pass


class DeviceCurrentsTest(unittest.TestCase):
    def test_a_mirrors_currents(self) -> None:
        """The diode carries the input current, all of it, and the output
        about twice that; no current flows into the gates. Inside an
        instance, the devices are named as in the flat netlist."""
        pdk = pdk_lib.load("gf180mcuD")
        condition = Condition(pdk)
        for dut, prefix in ((_mirror(pdk), ""), (_wrapped(pdk), "XX1.")):
            currents = operating_point.device_currents(
                _bench(dut, condition), dut, condition
            )
            self.assertEqual(set(currents), {prefix + "M1", prefix + "M2"})
            diode, output = currents[prefix + "M1"], currents[prefix + "M2"]
            self.assertEqual(set(diode), {"d", "g", "s", "b"})
            self.assertAlmostEqual(diode["d"], 10e-6, delta=1e-9)
            self.assertAlmostEqual(output["d"] / diode["d"], 2, delta=0.2)
            for terminals in (diode, output):
                self.assertAlmostEqual(terminals["g"], 0, delta=1e-12)
                self.assertAlmostEqual(terminals["s"] + terminals["d"], 0, delta=1e-9)

    def test_the_bench_places_the_block_once(self) -> None:
        pdk = pdk_lib.load("gf180mcuD")
        mirror = _mirror(pdk)
        netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
        netlist.add("VDD", parts.vsource(1.0), p="vdd", n=GROUND)
        bench = netlist.build("testbench", [ground(GROUND)])
        with self.assertRaisesRegex(ValueError, "places .* 0 times"):
            operating_point.device_currents(bench, mirror, Condition(pdk))


def _unit(pdk: pdk_lib.Pdk, polarity: circuit_pb2.Polarity) -> circuit_pb2.Mosfet:
    """A core MOSFET finger of 2 x 1 um, as the current mirror's unit."""
    core = pdk.device_class("core")
    make = core.nmos if polarity == circuit_pb2.NMOS else core.pmos
    part = make(w=units.um(2), l=units.um(1))
    return circuit_pb2.Mosfet(
        cell=part.cell,
        device_class=part.device_class,
        polarity=part.polarity,
        finger_width_nm=part.finger_width_nm,
        length_nm=part.length_nm,
        fingers=1,
        multiplier=1,
    )


class UnitSigmaTest(unittest.TestCase):
    def test_the_current_mirrors_unit(self) -> None:
        """Two of the current mirror's units at 5 uA, over 100 samples on
        GF180MCU, are as far apart at one sigma as proposals/done/matching.md's
        probe measured them over 100 of ngspice's draws, before Monte Carlo
        samples dealt each device's values (ic/ledare/sim/mismatch.py): 5.2
        mV, about 7 mV um over the root of their area, as Pelgrom's law has
        it. Against the probe's 100 samples, the interval holds them to 3.72
        to 7.27 mV: a spread of nothing or of another unit (the mirror
        bank's 2 x 8 um, 1.7 mV) fails, a factor of the square root of 2
        may not, and more samples here would barely narrow it. The lower 95 %
        bound, which the drops' limit takes, is 0.90 times the estimate."""
        pdk = pdk_lib.load("gf180mcuD")
        spread = operating_point.unit_sigma(
            Condition(pdk), _unit(pdk, circuit_pb2.NMOS), 5e-6
        )
        self.assertEqual(spread.samples, 100)
        assert_sigma(spread, 5.2e-3, of=100)
        self.assertAlmostEqual(spread.lower / spread.estimate, 0.8963, delta=1e-4)

    def test_a_pmos_and_sky130(self) -> None:
        """A PMOS unit, fed from its drain, and SKY130's subcircuits, over
        fewer samples: millivolts, as for the NMOS, an order of magnitude."""
        for name, polarity in (
            ("gf180mcuD", circuit_pb2.PMOS),
            ("sky130A", circuit_pb2.NMOS),
        ):
            pdk = pdk_lib.load(name)
            spread = operating_point.unit_sigma(
                Condition(pdk), _unit(pdk, polarity), 5e-6, samples=16
            ).estimate
            self.assertGreater(spread, 1e-3, name)
            self.assertLess(spread, 20e-3, name)


class MeasureTest(unittest.TestCase):
    def test_the_specs_operating_point(self) -> None:
        pdk = pdk_lib.load("gf180mcuD")
        mirror = _mirror(pdk)
        measured = operating_point.measure(
            _MirrorSpec(mirror, pdk, NoParameters()), samples=10
        )
        assert measured is not None
        self.assertAlmostEqual(measured.currents["M1"]["d"], 10e-6, delta=1e-9)
        unit = _unit(pdk, circuit_pb2.NMOS)
        sigma = measured.unit_sigma(unit, 5e-6)
        self.assertGreater(sigma, 0)
        self.assertEqual(measured.unit_sigma(unit, 5e-6), sigma)

    def test_a_spec_that_declares_none(self) -> None:
        pdk = pdk_lib.load("gf180mcuD")
        spec = _UnbiasedSpec(_mirror(pdk), pdk, NoParameters())
        self.assertIsNone(operating_point.measure(spec))


if __name__ == "__main__":
    unittest.main()
