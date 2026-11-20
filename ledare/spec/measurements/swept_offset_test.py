"""SweptOffset (swept_offset.py), run as its program on an amplifier of
Ledare's own whose offset its circuit gives: two transconductances `_GM`
into `_R`, whose inputs a source sets `_OFFSET` apart. Its outputs differ
by 2 gm R (inp - inn - `_OFFSET`), equal where the inputs differ by
`_OFFSET`, which the sweep's points either side find to the double, as they
are on a line.
"""

from __future__ import annotations

import unittest

from ledare.circuit import circuit_pb2
from ledare.pdk import pdk as pdk_lib
from ledare.quantity.quantity import Quantity, value_in
from ledare.schematic import parts
from ledare.schematic.schematic import Block, Netlist, ground
from ledare.spec.measurements.measured import measured
from ledare.spec.measurements.protocol import unpack
from ledare.spec.measurements.roles_pb2 import Net, Source
from ledare.spec.measurements.swept_offset_pb2 import (
    SweptOffsetParameters,
    SweptOffsetResult,
)

_PDK = pdk_lib.load("gf180mcuD")

_GM = 1e-3
_R = 1e3
_LEVEL = 0.9
_OFFSET = 3e-3


def _amplifier() -> Block:
    """The amplifier, its inputs at `_LEVEL`, which VOS sets `_OFFSET`
    apart: `shifted` that above inn."""
    netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    netlist.add("VINP", parts.vsource(_LEVEL), p="inp", n="gnd")
    netlist.add("VINN", parts.vsource(_LEVEL), p="inn", n="gnd")
    netlist.add("VOS", parts.vsource(_OFFSET), p="shifted", n="inn")
    netlist.add("GP", parts.vccs(_GM), p="gnd", n="outp", cp="inp", cn="shifted")
    netlist.add("GN", parts.vccs(_GM), p="gnd", n="outn", cp="shifted", cn="inp")
    netlist.add("RP", parts.resistor(_R), a="outp", b="gnd")
    netlist.add("RN", parts.resistor(_R), a="outn", b="gnd")
    return netlist.build("amplifier", [ground("gnd")])


def _offset(span: float, step: float) -> SweptOffsetResult:
    """The offset that a sweep `span` either way in steps of `step` finds."""
    parameters = SweptOffsetParameters(
        source=Source(name="VINP"),
        positive_output=Net(name="outp"),
        negative_output=Net(name="outn"),
        span=Quantity(value=span, unit="V"),
        step=Quantity(value=step, unit="V"),
    )
    return unpack(
        measured("swept_offset", parameters, _amplifier(), _PDK), SweptOffsetResult
    )


class SweptOffsetTest(unittest.TestCase):
    def test_the_offset_is_where_the_outputs_are_equal(self) -> None:
        found = _offset(50e-3, 5e-3)
        self.assertEqual(found.offset.unit, "V")
        self.assertAlmostEqual(value_in(found.offset, "V"), _OFFSET, places=12)

    def test_an_offset_beyond_the_sweep_is_unset(self) -> None:
        self.assertFalse(_offset(2e-3, 1e-3).HasField("offset"))


if __name__ == "__main__":
    unittest.main()
