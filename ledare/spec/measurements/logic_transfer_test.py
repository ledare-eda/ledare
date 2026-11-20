"""LogicTransfer (logic_transfer.py), run as its program on gates of
Ledare's own whose transfer curves are lines: an inverting one, its output
`_SUPPLY - _GAIN * vin`, and a non-inverting one, `_GAIN * vin`, each an
ideal voltage-controlled source. Their levels are the lines' ends, their
thresholds where the lines cross the input or half the supply, which the
sweep's points either side find to within the double's rounding, and their
gain the lines' slope.
"""

from __future__ import annotations

import unittest

from ledare.circuit import circuit_pb2
from ledare.pdk import pdk as pdk_lib
from ledare.quantity.quantity import Quantity, value_in
from ledare.schematic import parts
from ledare.schematic.schematic import Block, Netlist, ground
from ledare.spec.measurements.logic_transfer_pb2 import (
    LogicTransferParameters,
    LogicTransferResult,
)
from ledare.spec.measurements.measured import measured, planned
from ledare.spec.measurements.protocol import unpack
from ledare.spec.measurements.roles_pb2 import Net, Source

_PDK = pdk_lib.load("gf180mcuD")

_SUPPLY = 1.8
_GAIN = 4.0
# The outputs that cross nothing: one stuck low, below half the supply, and
# one stuck above the sweep's top, so that it never equals the input.
_STUCK_LOW = 0.2
_STUCK_HIGH = 2.0


def _gates() -> Block:
    """The two gates, their inputs at VIN, which the sweep moves, and the
    inverting one's output measured from the supply, VDD."""
    netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    netlist.add("VDD", parts.vsource(_SUPPLY), p="vdd", n="gnd")
    netlist.add("VIN", parts.vsource(0.0), p="in", n="gnd")
    netlist.add("EI", parts.vcvs(_GAIN), p="inverted", n="vdd", cp="gnd", cn="in")
    netlist.add("EB", parts.vcvs(_GAIN), p="buffered", n="gnd", cp="in", cn="gnd")
    netlist.add("VLOW", parts.vsource(_STUCK_LOW), p="low", n="gnd")
    netlist.add("VHIGH", parts.vsource(_STUCK_HIGH), p="high", n="gnd")
    return netlist.build("gates", [ground("gnd")])


def _parameters(
    output: str, *, inverting: bool, level: float | None = None, points: int = 200
) -> LogicTransferParameters:
    parameters = LogicTransferParameters(
        source=Source(name="VIN"),
        output=Net(name=output),
        supply=Quantity(value=_SUPPLY, unit="V"),
        points=points,
        inverting=inverting,
    )
    if level is not None:
        parameters.level.CopyFrom(Quantity(value=level, unit="V"))
    return parameters


def _transfer(parameters: LogicTransferParameters) -> LogicTransferResult:
    return unpack(
        measured("logic_transfer", parameters, _gates(), _PDK), LogicTransferResult
    )


class LogicTransferTest(unittest.TestCase):
    def test_an_inverting_gate_s_threshold_is_where_its_output_is_its_input(
        self,
    ) -> None:
        found = _transfer(_parameters("inverted", inverting=True))
        self.assertAlmostEqual(value_in(found.high, "V"), _SUPPLY, places=9)
        self.assertAlmostEqual(
            value_in(found.low, "V"), _SUPPLY - _GAIN * _SUPPLY, places=9
        )
        self.assertAlmostEqual(
            value_in(found.threshold, "V"), _SUPPLY / (1 + _GAIN), places=9
        )
        self.assertEqual(found.gain.unit, "V/V")
        self.assertAlmostEqual(value_in(found.gain, "V/V"), _GAIN, places=6)

    def test_a_threshold_at_a_level_is_where_the_output_crosses_it(self) -> None:
        half = _SUPPLY / 2
        inverted = _transfer(_parameters("inverted", inverting=True, level=half))
        self.assertAlmostEqual(
            value_in(inverted.threshold, "V"), (_SUPPLY - half) / _GAIN, places=9
        )
        buffered = _transfer(
            _parameters("buffered", inverting=False, level=half, points=400)
        )
        self.assertAlmostEqual(value_in(buffered.high, "V"), _GAIN * _SUPPLY, places=9)
        self.assertAlmostEqual(value_in(buffered.low, "V"), 0.0, places=9)
        self.assertAlmostEqual(
            value_in(buffered.threshold, "V"), half / _GAIN, places=9
        )
        self.assertAlmostEqual(value_in(buffered.gain, "V/V"), _GAIN, places=6)

    def test_a_threshold_not_crossed_is_unset_and_the_rest_stands(
        self,
    ) -> None:
        # Of a level that the output never crosses, as a spec that reads
        # only the levels reads them.
        stuck = _transfer(_parameters("low", inverting=False, level=_SUPPLY / 2))
        self.assertFalse(stuck.HasField("threshold"))
        self.assertAlmostEqual(value_in(stuck.high, "V"), _STUCK_LOW, places=9)
        self.assertAlmostEqual(value_in(stuck.low, "V"), _STUCK_LOW, places=9)
        self.assertAlmostEqual(value_in(stuck.gain, "V/V"), 0.0, places=9)
        # Of an output that never equals the input.
        above = _transfer(_parameters("high", inverting=True))
        self.assertFalse(above.HasField("threshold"))
        self.assertAlmostEqual(value_in(above.high, "V"), _STUCK_HIGH, places=9)
        self.assertAlmostEqual(value_in(above.low, "V"), _STUCK_HIGH, places=9)
        self.assertAlmostEqual(value_in(above.gain, "V/V"), 0.0, places=9)

    def test_a_sweep_of_no_steps_is_refused(self) -> None:
        response = planned(
            "logic_transfer",
            _parameters("inverted", inverting=True, points=0),
            _gates(),
            _PDK,
        )
        self.assertEqual(response.WhichOneof("outcome"), "error")
        self.assertIn("a sweep to 1.8 V in 0 steps", response.error)


if __name__ == "__main__":
    unittest.main()
