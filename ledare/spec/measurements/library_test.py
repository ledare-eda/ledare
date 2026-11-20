"""Ledare's library of types, each run as its program on a fixture of
Ledare's own: an ideal amplifier of one pole, a transconductance `_GM`
into `_R` and `_C`, whose figures its circuit gives; an ideal RC low-pass,
`_R_FILTER` into `_C`, unloaded; and, for the energy of a cycle, a pulse
that charges a capacitor through a resistor and a supply that drives a
resistor.

The amplifier's gain is A = gm R / (1 + s R C): 1000 at DC, falling to 1 at
sqrt((gm R)^2 - 1) / (2 pi R C), about 159 MHz, where its phase is
-atan(sqrt((gm R)^2 - 1)), so that its phase margin is about 90.06
degrees. As a follower, its input at 0.5 V, its output is A / (1 + A) of
it, and its offset 0.5 V / (1 + A); its response T = A / (1 + A), whose
T / (1 - T), its loop gain, is A again.

The low-pass's response is H = 1 / (1 + j f / fc), fc = 1 / (2 pi R C),
about 159 MHz, whose magnitude in decibels is -10 log10(1 + (f / fc)^2):
3 dB below its value at a frequency f0 where 1 + (f / fc)^2 is
10^0.3 (1 + (f0 / fc)^2).

The pulse rises from 0 to `_PULSED` at 1 ns and falls at 5 ns, each edge
0.1 ns, into `_CP` through `_RP`, 0.1 ns, so that it has charged the
capacitor fully, `_CP * _PULSED`, before it falls, and taken it back to
ground by 9 ns; the supply drives `_SUPPLY` into `_RS`, its current
constant.
"""

from __future__ import annotations

import math
import unittest
from collections.abc import Mapping, Sequence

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
from ledare.spec.measurements.energy_per_cycle_pb2 import (
    EnergyPerCycleParameters,
    EnergyPerCycleResult,
)
from ledare.spec.measurements.gain_pb2 import GainFigures
from ledare.spec.measurements.harness import program, run
from ledare.spec.measurements.loop_gain_pb2 import LoopGainParameters
from ledare.spec.measurements.low_pass_response_pb2 import (
    LowPassResponseParameters,
    LowPassResponseResult,
)
from ledare.spec.measurements.open_loop_response_pb2 import (
    OpenLoopResponseParameters,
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

# The low-pass's resistor, its cutoff with `_C`, and the AC magnitude of
# its source, per volt of which its response is read.
_R_FILTER = 1e3
_CUTOFF_HZ = 1 / (2 * math.pi * _R_FILTER * _C)
_FILTER_AC = 2.0

_PULSED = 1.5
_RP = 1e3
_CP = 100e-15
_SUPPLY = 1.2
_RS = 2e3


def _cycled() -> Block:
    """VP's pulse into CP through RP, and VS's supply into RS (above)."""
    netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    pulse = parts.pulse(
        0,
        _PULSED,
        delay_s=1e-9,
        rise_s=100e-12,
        fall_s=100e-12,
        width_s=3.9e-9,
        period_s=20e-9,
    )
    netlist.add("VP", parts.vsource(0, transient=pulse), p="p", n="gnd")
    netlist.add("RP", parts.resistor(_RP), a="p", b="c")
    netlist.add("CP", parts.capacitor(_CP), a="c", b="gnd")
    netlist.add("VS", parts.vsource(_SUPPLY), p="s", n="gnd")
    netlist.add("RS", parts.resistor(_RS), a="s", b="gnd")
    return netlist.build("cycled", [ground("gnd")])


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


def _low_pass() -> Block:
    """The RC low-pass, its input driven by VIN at 0 V and `_FILTER_AC` of
    AC, its output unloaded."""
    netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    netlist.add("VIN", parts.vsource(0.0, ac=_FILTER_AC), p="in", n="gnd")
    netlist.add("R1", parts.resistor(_R_FILTER), a="in", b="out")
    netlist.add("C1", parts.capacitor(_C), a="out", b="gnd")
    return netlist.build("low_pass", [ground("gnd")])


def _answered(
    kind: str, instances: Mapping[str, Message], testbench: Block
) -> dict[str, protocol_pb2.Response]:
    """Each instance of type `kind`, by its id, on `testbench`: its
    program planning their simulations in one run, the solver simulating
    them and its program extracting their results in another; a plan that
    fails is its response, which no extraction follows."""
    (condition,) = nominal.resolve(_PDK)
    fixture = fixture_proto(testbench)
    path = program(f"_main/ledare/spec/measurements/{kind}_program")
    planned = run(
        path,
        protocol_pb2.Requests(
            pdk=_PDK.descriptor,
            fixtures={"fixture": fixture},
            requests=[
                protocol_pb2.Request(
                    id=id,
                    parameters=pack(parameters),
                    fixture="fixture",
                    plan=protocol_pb2.Plan(condition=condition_proto(condition)),
                )
                for id, parameters in instances.items()
            ],
        ),
    ).responses
    answered = {response.id: response for response in planned}
    ngspice, environment = _ngspice()
    extractions = []
    for response in planned:
        if response.WhichOneof("outcome") != "planned":
            continue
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
            for simulation in response.planned.simulations
        ]
        extractions.append(
            protocol_pb2.Request(
                id=response.id,
                parameters=pack(instances[response.id]),
                fixture="fixture",
                extract=protocol_pb2.Extract(results=results),
            )
        )
    if extractions:
        extracted = run(
            path,
            protocol_pb2.Requests(fixtures={"fixture": fixture}, requests=extractions),
        ).responses
        answered.update({response.id: response for response in extracted})
    return answered


def _measured(kind: str, parameters: Message, testbench: Block) -> protocol_pb2.Packed:
    """The result of an instance of type `kind`, its program planning its
    simulations, the solver simulating them and its program extracting
    the result from theirs."""
    extracted = _answered(kind, {"instance": parameters}, testbench)["instance"]
    assert extracted.WhichOneof("outcome") == "result", extracted
    return extracted.result


def _response(*, stop_hz: float = 10e9) -> OpenLoopResponseParameters:
    return OpenLoopResponseParameters(
        output=Net(name="out"),
        source=Source(name="VIN"),
        start=Quantity(value=1.0, unit="Hz"),
        stop=Quantity(value=stop_hz, unit="Hz"),
        per_decade=20,
    )


def _loop_gain() -> LoopGainParameters:
    return LoopGainParameters(
        output=Net(name="out"),
        source=Source(name="VIN"),
        start=Quantity(value=1.0, unit="Hz"),
        stop=Quantity(value=10e9, unit="Hz"),
        per_decade=20,
    )


def _low_pass_response(*, start_hz: float, stop_hz: float) -> LowPassResponseParameters:
    return LowPassResponseParameters(
        output=Net(name="out"),
        source=Source(name="VIN"),
        start=Quantity(value=start_hz, unit="Hz"),
        stop=Quantity(value=stop_hz, unit="Hz"),
        per_decade=50,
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

    def _assert_the_amplifier_s_gain(self, found: GainFigures) -> None:
        self.assertAlmostEqual(value_in(found.dc_gain, "V/V") / _A, 1.0, places=4)
        self.assertAlmostEqual(
            value_in(found.unity_gain_frequency, "Hz") / _UNITY_GAIN_HZ,
            1.0,
            places=3,
        )
        self.assertEqual(found.phase_margin.unit, "deg")
        self.assertAlmostEqual(
            value_in(found.phase_margin, "deg"), _PHASE_MARGIN_DEG, places=2
        )

    def test_open_loop_response(self) -> None:
        """Of the open amplifier, its response the gain A."""
        self._assert_the_amplifier_s_gain(
            unpack(
                _measured("open_loop_response", _response(), _amplifier(closed=False)),
                GainFigures,
            )
        )

    def test_loop_gain(self) -> None:
        """Of the follower, whose response T is A / (1 + A), 0.999 at DC,
        and whose T / (1 - T) is A: the same figures as the open
        amplifier's."""
        self._assert_the_amplifier_s_gain(
            unpack(
                _measured("loop_gain", _loop_gain(), _amplifier(closed=True)),
                GainFigures,
            )
        )

    def test_energy_per_cycle(self) -> None:
        """The pulse's charge while it is high, CP's, and over its whole
        cycle, none, as it takes CP's charge back to ground; the supply's
        over 2 ns, its current's; each times the supply's voltage. A window
        past the transient is the call's error."""

        def seconds(value: float) -> Quantity:
            return Quantity(value=value, unit="s")

        def energy(source: str, start: float, end: float) -> EnergyPerCycleParameters:
            return EnergyPerCycleParameters(
                source=Source(name=source),
                supply=Quantity(value=_SUPPLY, unit="V"),
                start=seconds(start),
                end=seconds(end),
                step=seconds(10e-12),
                stop=seconds(10e-9),
                max_step=seconds(20e-12),
            )

        answered = _answered(
            "energy_per_cycle",
            {
                "high": energy("VP", 1e-9, 5e-9),
                "cycle": energy("VP", 0.0, 10e-9),
                "supply": energy("VS", 1e-9, 3e-9),
                "past": energy("VP", 1e-9, 11e-9),
            },
            _cycled(),
        )
        found = {
            id: unpack(response.result, EnergyPerCycleResult)
            for id, response in answered.items()
            if response.WhichOneof("outcome") == "result"
        }
        self.assertEqual(sorted(found), ["cycle", "high", "supply"])
        self.assertEqual(found["high"].energy.unit, "J")
        self.assertAlmostEqual(
            value_in(found["high"].energy, "J") / (_SUPPLY * _CP * _PULSED),
            1.0,
            places=3,
        )
        self.assertLess(
            abs(value_in(found["cycle"].energy, "J")),
            1e-3 * _SUPPLY * _CP * _PULSED,
        )
        self.assertAlmostEqual(
            value_in(found["supply"].energy, "J") / (_SUPPLY * _SUPPLY / _RS * 2e-9),
            1.0,
            places=6,
        )
        self.assertIn(
            "a window from 1e-09 s to 1.1e-08 s, of a transient from 0 to 1e-08 s",
            answered["past"].error,
        )

    def test_a_gain_that_never_falls_to_1(self) -> None:
        """Up to 1 MHz the gain stays above 1: its unity-gain frequency and
        phase margin are unset, and its DC gain found."""
        found = unpack(
            _measured(
                "open_loop_response",
                _response(stop_hz=1e6),
                _amplifier(closed=False),
            ),
            GainFigures,
        )
        self.assertTrue(found.HasField("dc_gain"))
        self.assertFalse(found.HasField("unity_gain_frequency"))
        self.assertFalse(found.HasField("phase_margin"))

    def test_low_pass_response(self) -> None:
        """Of the RC low-pass from 1 MHz, where its gain is within 0.0002 dB
        of 1, to 10 GHz: its gain at 1 MHz per volt of its source, and
        where it has fallen 3 dB from there, which the analysis's 50 points
        a decade find within 0.03 %."""
        start_hz = 1e6
        found = unpack(
            _measured(
                "low_pass_response",
                _low_pass_response(start_hz=start_hz, stop_hz=10e9),
                _low_pass(),
            ),
            LowPassResponseResult,
        )
        self.assertEqual((found.gain.unit, found.bandwidth.unit), ("V/V", "Hz"))
        start = (start_hz / _CUTOFF_HZ) ** 2
        self.assertAlmostEqual(
            value_in(found.gain, "V/V"), 1 / math.sqrt(1 + start), places=9
        )
        bandwidth_hz = _CUTOFF_HZ * math.sqrt(10**0.3 * (1 + start) - 1)
        self.assertAlmostEqual(
            value_in(found.bandwidth, "Hz") / bandwidth_hz, 1.0, delta=3e-4
        )

    def test_a_response_that_never_falls_3_db(self) -> None:
        """Up to 10 MHz the low-pass stays within 0.02 dB of its gain: its
        bandwidth is unset, and its gain found."""
        found = unpack(
            _measured(
                "low_pass_response",
                _low_pass_response(start_hz=1e6, stop_hz=10e6),
                _low_pass(),
            ),
            LowPassResponseResult,
        )
        self.assertTrue(found.HasField("gain"))
        self.assertFalse(found.HasField("bandwidth"))


if __name__ == "__main__":
    unittest.main()
