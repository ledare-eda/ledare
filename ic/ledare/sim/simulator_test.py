"""Simulates testbenches and compares with analytic results."""

from __future__ import annotations

import math
import unittest
from typing import cast

import numpy as np

from ic.ledare.parameters_pb2 import NoParameters
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.pdk.pdk import Pdk
from ic.ledare.schematic import parts
from ic.ledare.schematic.parts import Part
from ic.ledare.schematic.schematic import (
    Block,
    Netlist,
    generator,
    ground,
    inp,
    out,
    schematic,
    supply,
    testbench,
)
from ic.ledare.sim.simulator import Dc, Op, SimulationError, Simulator

_RC = """
     *-pVINn-*
     |       |
   [in]    [gnd]

   [in]-R1-[out]-C1-[gnd]
"""

_R = 1e3
_C = 1e-6


def _rc_bench() -> Block:
    return testbench(
        _RC,
        {
            "VIN": parts.vsource(
                1.0,
                ac=1.0,
                transient=parts.pulse(0, 1, rise_s=1e-9, width_s=1, period_s=2),
            ),
            "R1": parts.resistor(_R),
            "C1": parts.capacitor(_C),
        },
    )


class IdealCircuitTest(unittest.TestCase):
    def test_operating_point(self) -> None:
        result = Simulator(None).op(_rc_bench())
        self.assertAlmostEqual(result.scalar_v("out"), 1.0, places=6)
        self.assertAlmostEqual(result.scalar_i("VIN"), 0.0, places=9)

    def test_ac_cutoff(self) -> None:
        result = Simulator(None).ac(_rc_bench(), 1.0, 1e5, points_per_decade=200)
        magnitude = np.abs(result.v("out"))
        cutoff = 1 / (2 * math.pi * _R * _C)
        measured = float(np.interp(1 / math.sqrt(2), magnitude[::-1], result.x[::-1]))
        self.assertAlmostEqual(measured / cutoff, 1.0, delta=0.01)

    def test_transient_time_constant(self) -> None:
        tau = _R * _C
        result = Simulator(None).tran(
            _rc_bench(), tau / 100, 5 * tau, max_step_s=tau / 100
        )
        value = float(np.interp(tau, result.x, np.real(result.v("out"))))
        self.assertAlmostEqual(value, 1 - math.exp(-1), delta=0.01)

    def test_several_analyses_in_one_session(self) -> None:
        op, dc = Simulator(None).run(_rc_bench(), [Op(), Dc("VIN", 0, 2, 0.5)])
        self.assertAlmostEqual(op.scalar_v("out"), 1.0)
        np.testing.assert_allclose(np.real(dc.v("out")), [0, 0.5, 1, 1.5, 2], atol=1e-9)

    def test_numpy_numbers(self) -> None:
        # np.float64 is a float, but numpy 1's type stubs don't say so.
        start, stop = cast(float, np.float64(0)), cast(float, np.float64(1))
        result = Simulator(None).dc(_rc_bench(), "VIN", start, stop, 0.5)
        np.testing.assert_allclose(np.real(result.v("out")), [0, 0.5, 1], atol=1e-9)

    def test_failed_analysis_is_an_error(self) -> None:
        with self.assertRaises(SimulationError):
            Simulator(None).dc(_rc_bench(), "NOPE", 0, 1, 0.1)

    def test_unknown_vector_lists_known_ones(self) -> None:
        result = Simulator(None).op(_rc_bench())
        with self.assertRaisesRegex(KeyError, "v\\(out\\)"):
            result.v("missing")


_INVERTER = """
               [vdd]
                |
                s
          *---gMPb---[vdd]
          |     d
   [a]----*     *----[y]
          |     d
          *---gMNb---[vss]
                s
                |
               [vss]
"""

_PORTS = [inp("a"), out("y"), supply("vdd"), ground("vss")]


@schematic(params=NoParameters, ports=_PORTS, drawing=_INVERTER)
def inverter(p: NoParameters, pdk: Pdk) -> dict[str, Part]:
    core = pdk.device_class("core")
    return {
        "MP": core.pmos(w=4 * core.min_width_nm, l=core.min_length_nm),
        "MN": core.nmos(w=2 * core.min_width_nm, l=core.min_length_nm),
    }


@generator(params=NoParameters, ports=_PORTS)
def buffer(p: NoParameters, pdk: Pdk, netlist: Netlist) -> None:
    stage = inverter(p, pdk)
    netlist.add("X1", stage, a="a", y="mid", vdd="vdd", vss="vss")
    netlist.add("X2", stage, a="mid", y="y", vdd="vdd", vss="vss")


def _bench(dut: Block, vdd: float, vin: float) -> Block:
    return testbench(
        """
     *-pVDDn-*       *-pVINn-*
     |       |       |       |
   [vdd]   [gnd]   [in]    [gnd]

   DUT(a   y   vdd   vss)
       |   |    |     |
     [in] [out] [vdd] [gnd]
""",
        {"DUT": dut, "VDD": parts.vsource(vdd), "VIN": parts.vsource(vin)},
    )


class PdkCircuitTest(unittest.TestCase):
    def test_inverter_transfer_on_both_pdks(self) -> None:
        for name in ("sky130A", "gf180mcuD"):
            with self.subTest(pdk=name):
                pdk = pdk_lib.load(name)
                vdd = pdk.device_class("core").nominal_supply
                dut = inverter(NoParameters(), pdk)
                result = Simulator(pdk).dc(
                    _bench(dut, vdd, 0), "VIN", 0, vdd, vdd / 100
                )
                vout = np.real(result.v("out"))
                self.assertGreater(vout[0], 0.95 * vdd)
                self.assertLess(vout[-1], 0.05 * vdd)
                threshold = float(np.interp(vdd / 2, vout[::-1], result.x[::-1]))
                self.assertTrue(0.3 * vdd < threshold < 0.7 * vdd, threshold)

    def test_nets_inside_instances(self) -> None:
        pdk = pdk_lib.load("gf180mcuD")
        dut = buffer(NoParameters(), pdk)
        result = Simulator(pdk).op(_bench(dut, 3.3, 0), probes=["DUT.mid"])
        self.assertGreater(result.scalar_v("mid", inside=["DUT"]), 3.2)
        self.assertLess(result.scalar_v("out"), 0.1)

    def test_results_have_the_testbench_nets_and_sources(self) -> None:
        pdk = pdk_lib.load("gf180mcuD")
        result = Simulator(pdk).op(_bench(buffer(NoParameters(), pdk), 3.3, 0))
        # Not the nets inside instances, unless probed.
        self.assertEqual(
            sorted(result.plot.vectors),
            ["i(vvdd)", "i(vvin)", "v(in)", "v(out)", "v(vdd)"],
        )
        with self.assertRaisesRegex(KeyError, "probes"):
            result.v("mid", inside=["DUT"])

    def test_monte_carlo_results_have_the_testbench_nets_and_sources(self) -> None:
        # mc_source re-reads the circuit, so each sample's results must still
        # be only the saved vectors.
        pdk = pdk_lib.load("gf180mcuD")
        bench = _bench(buffer(NoParameters(), pdk), 3.3, 0)
        mismatch = tuple(
            (p.name, p.value) for p in pdk.descriptor.simulation.mismatch_params
        )
        for seed in (1, 2):
            result = Simulator(
                pdk, params=mismatch, seed=seed, session_seeds=(1, 2)
            ).op(bench)
            self.assertEqual(len(result.plot.vectors), 5, sorted(result.plot.vectors))


if __name__ == "__main__":
    unittest.main()
