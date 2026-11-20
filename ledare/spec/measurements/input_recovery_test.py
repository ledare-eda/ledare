"""InputRecovery (input_recovery.py), run as its program on a fixture of
Ledare's own whose figures its circuit gives: each output half its input,
through two resistors, beside a divider of two equal resistors of the
PDK's, a block under test whose middle a probe reads. The outputs differ
by half the inputs' difference, so that the recovery is half the small
input.
"""

from __future__ import annotations

import unittest

from ledare.circuit import circuit_pb2
from ledare.pdk import pdk as pdk_lib
from ledare.quantity.quantity import Quantity, value_in
from ledare.schematic import parts
from ledare.schematic.schematic import Block, Netlist, ground
from ledare.spec.measurements.input_recovery_pb2 import (
    InputRecoveryParameters,
    InputRecoveryResult,
)
from ledare.spec.measurements.measured import divider, measured
from ledare.spec.measurements.protocol import unpack
from ledare.spec.measurements.roles_pb2 import Net, Probe, Source

_PDK = pdk_lib.load("gf180mcuD")

_R = 1e3
_LEVEL = 0.9
_PERIOD = 1e-6
_LARGE = 0.4
_SMALL = 0.01


def _resistive() -> Block:
    """Each output half its input, VINP and VINN at `_LEVEL`, of 0.5 V of
    AC each, 180 degrees apart, which the transient keeps; and the divider
    between inp and ground."""
    netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    netlist.add("VINP", parts.vsource(_LEVEL, ac=0.5), p="inp", n="gnd")
    netlist.add(
        "VINN",
        parts.vsource(_LEVEL, ac=0.5, ac_phase_degrees=180),
        p="inn",
        n="gnd",
    )
    for side in ("p", "n"):
        netlist.add(f"RA{side}", parts.resistor(_R), a=f"in{side}", b=f"out{side}")
        netlist.add(f"RB{side}", parts.resistor(_R), a=f"out{side}", b="gnd")
    netlist.add("DUT", divider(_PDK), top="inp", bottom="gnd")
    return netlist.build("resistive", [ground("gnd")])


class InputRecoveryTest(unittest.TestCase):
    def test_the_recovery_and_the_nodes_ranges(self) -> None:
        """Half the small input; inp from half the large input below the
        common mode to as much above, and the divider's middle half of
        that, within a percent."""
        parameters = InputRecoveryParameters(
            positive_source=Source(name="VINP"),
            negative_source=Source(name="VINN"),
            positive_output=Net(name="outp"),
            negative_output=Net(name="outn"),
            period=Quantity(value=_PERIOD, unit="s"),
            large=Quantity(value=_LARGE, unit="V"),
            small=Quantity(value=_SMALL, unit="V"),
            edge=Quantity(value=_PERIOD * 0.02, unit="s"),
            nodes=[Net(name="inp")],
            probes=[Probe(name="DUT.mid")],
        )
        found = unpack(
            measured("input_recovery", parameters, _resistive(), _PDK),
            InputRecoveryResult,
        )
        self.assertEqual(found.recovery.unit, "V")
        self.assertAlmostEqual(value_in(found.recovery, "V"), _SMALL / 2, places=9)
        self.assertEqual(sorted(found.least), ["inp", "mid"])
        low, high = _LEVEL - _LARGE / 2, _LEVEL + _LARGE / 2
        self.assertAlmostEqual(value_in(found.least["inp"], "V"), low, places=9)
        self.assertAlmostEqual(value_in(found.greatest["inp"], "V"), high, places=9)
        self.assertAlmostEqual(
            value_in(found.least["mid"], "V") / (low / 2), 1, delta=0.01
        )
        self.assertAlmostEqual(
            value_in(found.greatest["mid"], "V") / (high / 2), 1, delta=0.01
        )


if __name__ == "__main__":
    unittest.main()
