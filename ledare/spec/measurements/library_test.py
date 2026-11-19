"""Ledare's library of types, each run as its program on a fixture of
Ledare's own: an ideal amplifier of one pole, a transconductance `_GM`
into `_R` and `_C`, whose figures its circuit gives.

The amplifier's gain is A = gm R / (1 + s R C): 1000 at DC, falling to 1 at
sqrt((gm R)^2 - 1) / (2 pi R C), about 159 MHz, where its phase is
-atan(sqrt((gm R)^2 - 1)), so that its phase margin is about 90.06
degrees. As a follower, its input at 0.5 V, its output is A / (1 + A) of
it, and its offset 0.5 V / (1 + A).
"""

from __future__ import annotations

import math
import unittest
from collections.abc import Sequence

from google.protobuf.message import Message

from ledare.circuit import circuit_pb2
from ledare.pdk import pdk as pdk_lib
from ledare.quantity.quantity import Quantity, value_in
from ledare.schematic import parts
from ledare.schematic.schematic import Block, Netlist, ground
from ledare.sim import kernel
from ledare.sim.simulator import _ngspice
from ledare.spec.conditions import nominal
from ledare.spec.measurements import protocol_pb2
from ledare.spec.measurements.amplifier_offset_pb2 import (
    AmplifierOffsetParameters,
    AmplifierOffsetResult,
)
from ledare.spec.measurements.harness import program, run
from ledare.spec.measurements.open_loop_response_pb2 import (
    OpenLoopResponseParameters,
    OpenLoopResponseResult,
)
from ledare.spec.measurements.operating_point_pb2 import (
    OperatingPointParameters,
    OperatingPointResult,
)
from ledare.spec.measurements.protocol import (
    condition_proto,
    fixture_proto,
    pack,
    simulation_result,
    unpack,
)
from ledare.spec.measurements.roles_pb2 import Net, Source

_PDK = pdk_lib.load("gf180mcuD")

_GM = 1e-3
_R = 1e6
_C = 1e-12
_LEVEL = 0.5
_A = _GM * _R
_UNITY_GAIN_HZ = math.sqrt(_A**2 - 1) / (2 * math.pi * _R * _C)
_PHASE_MARGIN_DEG = 180 - math.degrees(math.atan(math.sqrt(_A**2 - 1)))


def _amplifier(closed: bool) -> Block:
    """The amplifier, its input at `_LEVEL` and AC 1 V: as a follower, inn
    joined to out by a source of 0 V, or open, inn at `_LEVEL`. Beside it,
    VB drives 1 mA into RB."""
    netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    netlist.add("VIN", parts.vsource(_LEVEL, ac=1.0), p="inp", n="gnd")
    netlist.add("G1", parts.vccs(_GM), p="gnd", n="out", cp="inp", cn="inn")
    netlist.add("R1", parts.resistor(_R), a="out", b="gnd")
    netlist.add("C1", parts.capacitor(_C), a="out", b="gnd")
    if closed:
        netlist.add("VFB", parts.vsource(0.0), p="out", n="inn")
    else:
        netlist.add("VCM", parts.vsource(_LEVEL), p="inn", n="gnd")
    netlist.add("VB", parts.vsource(1.0), p="b", n="gnd")
    netlist.add("RB", parts.resistor(1e3), a="b", b="gnd")
    return netlist.build("amplifier", [ground("gnd")])


def _measured(kind: str, parameters: Message, testbench: Block) -> protocol_pb2.Packed:
    """The result of an instance of type `kind`, its program planning its
    simulations, the solver simulating them and its program extracting
    the result from theirs."""
    (condition,) = nominal.resolve(_PDK)
    fixture = fixture_proto(testbench)
    path = program(f"_main/ledare/spec/measurements/{kind}_program")
    (planned,) = run(
        path,
        protocol_pb2.Requests(
            pdk=_PDK.descriptor,
            fixtures={"amplifier": fixture},
            requests=[
                protocol_pb2.Request(
                    id="plan",
                    parameters=pack(parameters),
                    fixture="amplifier",
                    plan=protocol_pb2.Plan(condition=condition_proto(condition)),
                )
            ],
        ),
    ).responses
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
    (extracted,) = run(
        path,
        protocol_pb2.Requests(
            fixtures={"amplifier": fixture},
            requests=[
                protocol_pb2.Request(
                    id="extract",
                    parameters=pack(parameters),
                    fixture="amplifier",
                    extract=protocol_pb2.Extract(results=results),
                )
            ],
        ),
    ).responses
    assert extracted.WhichOneof("outcome") == "result", extracted
    return extracted.result


def _response(*, closed: bool, stop_hz: float = 10e9) -> OpenLoopResponseParameters:
    return OpenLoopResponseParameters(
        output=Net(name="out"),
        source=Source(name="VIN"),
        start=Quantity(value=1.0, unit="Hz"),
        stop=Quantity(value=stop_hz, unit="Hz"),
        per_decade=20,
        closed=closed,
    )


class LibraryTest(unittest.TestCase):
    def test_amplifier_offset(self) -> None:
        found = unpack(
            _measured(
                "amplifier_offset",
                AmplifierOffsetParameters(inp=Net(name="inp"), held=Net(name="out")),
                _amplifier(closed=True),
            ),
            AmplifierOffsetResult,
        )
        self.assertEqual(found.offset.unit, "V")
        self.assertAlmostEqual(
            value_in(found.offset, "V") / (_LEVEL / (1 + _A)), 1.0, places=6
        )

    def test_operating_point(self) -> None:
        found = unpack(
            _measured(
                "operating_point",
                OperatingPointParameters(
                    voltages=[Net(name="inp"), Net(name="out")],
                    currents=[Source(name="VB"), Source(name="VIN")],
                ),
                _amplifier(closed=True),
            ),
            OperatingPointResult,
        )
        self.assertEqual(sorted(found.voltages), ["inp", "out"])
        self.assertAlmostEqual(value_in(found.voltages["inp"], "V"), _LEVEL, places=12)
        self.assertAlmostEqual(
            value_in(found.voltages["out"], "V") / (_LEVEL * _A / (1 + _A)),
            1.0,
            places=6,
        )
        # Into the circuit: VB drives 1 mA into RB.
        self.assertAlmostEqual(value_in(found.currents["VB"], "A"), 1e-3, places=12)
        self.assertAlmostEqual(value_in(found.currents["VIN"], "A"), 0.0, places=12)

    def test_open_loop_response(self) -> None:
        """Of the open amplifier, and of the follower, whose T / (1 - T) is
        the same gain."""
        for closed in (False, True):
            with self.subTest(closed=closed):
                found = unpack(
                    _measured(
                        "open_loop_response",
                        _response(closed=closed),
                        _amplifier(closed=closed),
                    ),
                    OpenLoopResponseResult,
                )
                self.assertAlmostEqual(
                    value_in(found.dc_gain, "V/V") / _A, 1.0, places=4
                )
                self.assertAlmostEqual(
                    value_in(found.unity_gain_frequency, "Hz") / _UNITY_GAIN_HZ,
                    1.0,
                    places=3,
                )
                self.assertEqual(found.phase_margin.unit, "deg")
                self.assertAlmostEqual(
                    value_in(found.phase_margin, "deg"), _PHASE_MARGIN_DEG, places=2
                )

    def test_a_gain_that_never_falls_to_1(self) -> None:
        """Up to 1 MHz the gain stays above 1: its unity-gain frequency and
        phase margin are unset, and its DC gain found."""
        found = unpack(
            _measured(
                "open_loop_response",
                _response(closed=False, stop_hz=1e6),
                _amplifier(closed=False),
            ),
            OpenLoopResponseResult,
        )
        self.assertTrue(found.HasField("dc_gain"))
        self.assertFalse(found.HasField("unity_gain_frequency"))
        self.assertFalse(found.HasField("phase_margin"))


if __name__ == "__main__":
    unittest.main()
