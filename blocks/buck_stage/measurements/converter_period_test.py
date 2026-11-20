"""ConverterPeriod (converter_period.py), run as its program, on a converter
of its own whose figures its circuit gives: an ideal stage, a source that
drives lx from ground to `_V` and back as the high side's gate is low, its
edges a hundredth of `_T`, into `_L`, `_C` and the load `_R`, which draws
`_I` at the output, half the supply; the gates, capacitors of `_CG` that
their sources charge; and the supply, which draws `_V` / `_RV` of its own.

Periodic, the inductor carries `_I` on average and swings `(_V / 2) (_T / 2)
/ _L` about it, so that its least current is `_I` less half that; lx
neither falls below ground nor rises above the supply; and the period
loses the supply's `_V^2 / _RV` over `_T`, and each driver's `_CG _V^2`,
less what lx passes on, `_V _I _T / 2`, as its current's ripple is
symmetric about its average while lx is high.
"""

from __future__ import annotations

import unittest
from collections.abc import Sequence

from blocks.buck_stage.measurements.converter_period_pb2 import (
    ConverterPeriodParameters,
    ConverterPeriodResult,
)
from ledare.circuit import circuit_pb2
from ledare.pdk import pdk as pdk_lib
from ledare.quantity.quantity import Quantity, value_in
from ledare.schematic import parts
from ledare.schematic.schematic import Block, Netlist, ground
from ledare.sim import kernel
from ledare.sim.simulator import _ngspice
from ledare.spec.conditions import nominal
from ledare.spec.measurements import protocol_pb2
from ledare.spec.measurements.harness import program, run
from ledare.spec.measurements.protocol import (
    condition_proto,
    fixture_proto,
    pack,
    simulation_result,
    unpack,
)
from ledare.spec.measurements.roles_pb2 import Net, Source

_PDK = pdk_lib.load("gf180mcuD")
_PROGRAM = "_main/blocks/buck_stage/converter_period_program"

_V = 2.0
_T = 1e-6
_EDGE = 0.01 * _T
_DEAD = 20e-9
_L = 100e-6
_C = 2e-9
_I = 10e-3
_R = (_V / 2) / _I
_RV = 100.0
_CG = 1e-9

# The gates' edges, as the buck stage's bench times them: the high side's
# gate falls a dead time into the period, its stage on for half of it, and
# the low side's rises a dead time after the high side's rises.
_HIGH = 0.5 * _T
_LOW = _T - _HIGH - 2 * _EDGE - 2 * _DEAD
_HIGH_FALLS = _DEAD
_HIGH_RISES = _HIGH_FALLS + _HIGH
_LOW_RISES = _HIGH_RISES + _EDGE + _DEAD
_LOW_FALLS = _LOW_RISES + _LOW


def _pulse(
    initial: float, pulsed: float, delay: float, width: float
) -> parts.IdealPart:
    return parts.vsource(
        initial,
        transient=parts.pulse(
            initial,
            pulsed,
            delay_s=delay,
            rise_s=_EDGE,
            fall_s=_EDGE,
            width_s=width - _EDGE,
            period_s=_T,
        ),
    )


def _converter() -> Block:
    """The ideal converter."""
    netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    netlist.add("VDD", parts.vsource(_V), p="vdd", n="gnd")
    netlist.add("RV", parts.resistor(_RV), a="vdd", b="gnd")
    netlist.add("VPG", _pulse(_V, 0.0, _HIGH_FALLS, _HIGH), p="pg", n="gnd")
    netlist.add("CPG", parts.capacitor(_CG), a="pg", b="gnd")
    netlist.add("VNG", _pulse(0.0, _V, _LOW_RISES, _LOW), p="ng", n="gnd")
    netlist.add("CNG", parts.capacitor(_CG), a="ng", b="gnd")
    netlist.add("VLX", _pulse(0.0, _V, _HIGH_FALLS, _HIGH), p="lx", n="gnd")
    netlist.add("VL", parts.vsource(0.0), p="lx", n="lxl")
    netlist.add("L", parts.inductor(_L), a="lxl", b="out")
    netlist.add("C", parts.capacitor(_C), a="out", b="gnd")
    netlist.add("R", parts.resistor(_R), a="out", b="gnd")
    return netlist.build("converter", [ground("gnd")])


def _parameters(*, periods: int = 12) -> ConverterPeriodParameters:
    def seconds(value: float) -> Quantity:
        return Quantity(value=value, unit="s")

    return ConverterPeriodParameters(
        supply=Source(name="VDD"),
        high_gate=Source(name="VPG"),
        low_gate=Source(name="VNG"),
        meter=Source(name="VL"),
        lx=Net(name="lx"),
        supply_voltage=Quantity(value=_V, unit="V"),
        period=seconds(_T),
        periods=periods,
        step=seconds(_EDGE),
        max_step=seconds(_EDGE),
        high_gate_falls=seconds(_HIGH_FALLS),
        high_gate_rises=seconds(_HIGH_RISES),
        low_gate_rises=seconds(_LOW_RISES),
        low_gate_falls=seconds(_LOW_FALLS),
    )


def _call(request: protocol_pb2.Request) -> protocol_pb2.Response:
    """The program's response to `request`, of the ideal converter."""
    (response,) = run(
        program(_PROGRAM),
        protocol_pb2.Requests(
            pdk=_PDK.descriptor,
            fixtures={"converter": fixture_proto(_converter())},
            requests=[request],
        ),
    ).responses
    return response


def _planned(parameters: ConverterPeriodParameters) -> protocol_pb2.Response:
    (condition,) = nominal.resolve(_PDK)
    return _call(
        protocol_pb2.Request(
            id="plan",
            parameters=pack(parameters),
            fixture="converter",
            plan=protocol_pb2.Plan(condition=condition_proto(condition)),
        )
    )


def _measured() -> ConverterPeriodResult:
    """The program planning its transient, the solver simulating it and the
    program extracting the result from its."""
    planned = _planned(_parameters())
    assert planned.WhichOneof("outcome") == "planned", planned
    ngspice, environment = _ngspice()
    results: Sequence[protocol_pb2.SimulationResult] = [
        simulation_result(
            simulation.session,
            kernel.execute(
                simulation.request,
                pdk_lib.models_root(_PDK),
                ngspice,
                environment,
                timeout=60,
            ),
        )
        for simulation in planned.planned.simulations
    ]
    extracted = _call(
        protocol_pb2.Request(
            id="extract",
            parameters=pack(_parameters()),
            fixture="converter",
            extract=protocol_pb2.Extract(results=results),
        )
    )
    assert extracted.WhichOneof("outcome") == "result", extracted
    return unpack(extracted.result, ConverterPeriodResult)


class ConverterPeriodTest(unittest.TestCase):
    def test_the_last_period_of_an_ideal_converter(self) -> None:
        found = _measured()
        self.assertAlmostEqual(value_in(found.undershoot, "V"), 0.0, places=9)
        self.assertAlmostEqual(value_in(found.rise_above_supply, "V"), 0.0, places=9)
        self.assertAlmostEqual(
            value_in(found.inductor_current, "A") / _I, 1.0, delta=1e-3
        )
        ripple = (_V / 2) * (_T / 2) / _L
        self.assertAlmostEqual(
            value_in(found.inductor_minimum, "A") / (_I - ripple / 2), 1.0, delta=0.03
        )
        self.assertLess(value_in(found.inductor_drift, "1"), 1e-4)
        self.assertEqual(found.energy.unit, "J")
        energy = _V**2 / _RV * _T + 2 * _CG * _V**2 - _V * _I * _T / 2
        self.assertAlmostEqual(value_in(found.energy, "J") / energy, 1.0, delta=0.01)

    def test_a_period_without_one_before_it_or_of_edges_out_of_order_is_refused(
        self,
    ) -> None:
        refused = _planned(_parameters(periods=1))
        self.assertIn("read beside the one before it", refused.error)
        reversed_gates = _parameters()
        reversed_gates.low_gate_falls.CopyFrom(Quantity(value=_LOW_RISES / 2, unit="s"))
        self.assertIn("gates' edges at", _planned(reversed_gates).error)


if __name__ == "__main__":
    unittest.main()
