"""PropagationDelay (propagation_delay.py), run as its program on gates of
Ledare's own whose delays their circuits give: an input pulse of edges far
shorter than `_TAU` through a resistor into a capacitor, a non-inverting
gate, and through an ideal inverter, a voltage-controlled source, into
another. Each output crosses half the supply `_TAU` ln 2 after the edge
that drives it from a rail, and, from the level that it reached by the
pulse's other edge, `_TAU` ln(2 (1 - exp(-_WIDTH / _TAU))) after that edge.
"""

from __future__ import annotations

import math
import unittest

from ledare.circuit import circuit_pb2
from ledare.pdk import pdk as pdk_lib
from ledare.quantity.quantity import Quantity, value_in
from ledare.schematic import parts
from ledare.schematic.schematic import Block, Netlist, ground
from ledare.spec.measurements.measured import measured
from ledare.spec.measurements.propagation_delay_pb2 import (
    PropagationDelayParameters,
    PropagationDelayResult,
)
from ledare.spec.measurements.protocol import unpack
from ledare.spec.measurements.roles_pb2 import Net

_PDK = pdk_lib.load("gf180mcuD")

_SUPPLY = 1.8
_R = 500.0
_C = 1e-12
_TAU = _R * _C
_WIDTH = 4e-9
_EDGE = 1e-12

# From a rail, and from the level that the pulse's width reaches.
_FROM_RAIL = _TAU * math.log(2)
_FROM_WIDTH = _TAU * math.log(2 * (1 - math.exp(-_WIDTH / _TAU)))


def _gates() -> Block:
    """VIN's pulse, rising at 1 ns and falling `_WIDTH` later, into RB and
    CB, and, inverted by EI from the supply, into RI and CI."""
    netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    netlist.add("VDD", parts.vsource(_SUPPLY), p="vdd", n="gnd")
    netlist.add(
        "VIN",
        parts.vsource(
            0.0,
            transient=parts.pulse(
                0.0,
                _SUPPLY,
                delay_s=1e-9,
                rise_s=_EDGE,
                fall_s=_EDGE,
                width_s=_WIDTH,
                period_s=10e-9,
            ),
        ),
        p="in",
        n="gnd",
    )
    netlist.add("RB", parts.resistor(_R), a="in", b="buffered")
    netlist.add("CB", parts.capacitor(_C), a="buffered", b="gnd")
    netlist.add("EI", parts.vcvs(1.0), p="m", n="vdd", cp="gnd", cn="in")
    netlist.add("RI", parts.resistor(_R), a="m", b="inverted")
    netlist.add("CI", parts.capacitor(_C), a="inverted", b="gnd")
    return netlist.build("gates", [ground("gnd")])


def _delays(output: str, *, inverting: bool) -> PropagationDelayResult:
    parameters = PropagationDelayParameters(
        input=Net(name="in"),
        output=Net(name=output),
        level=Quantity(value=_SUPPLY / 2, unit="V"),
        inverting=inverting,
        step=Quantity(value=1e-12, unit="s"),
        stop=Quantity(value=8e-9, unit="s"),
        max_step=Quantity(value=5e-12, unit="s"),
    )
    return unpack(
        measured("propagation_delay", parameters, _gates(), _PDK),
        PropagationDelayResult,
    )


class PropagationDelayTest(unittest.TestCase):
    def test_a_non_inverting_gate_s_output_follows_each_input_edge(self) -> None:
        found = _delays("buffered", inverting=False)
        self.assertEqual(found.rising.unit, "s")
        self.assertAlmostEqual(value_in(found.rising, "s"), _FROM_RAIL, delta=1e-12)
        self.assertAlmostEqual(value_in(found.falling, "s"), _FROM_WIDTH, delta=1e-12)

    def test_an_inverting_gate_s_output_follows_the_other_edge(self) -> None:
        found = _delays("inverted", inverting=True)
        self.assertAlmostEqual(value_in(found.falling, "s"), _FROM_RAIL, delta=1e-12)
        self.assertAlmostEqual(value_in(found.rising, "s"), _FROM_WIDTH, delta=1e-12)


if __name__ == "__main__":
    unittest.main()
