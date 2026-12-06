# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Ledare's library of types, each run as its program on a fixture of
Ledare's own: an ideal amplifier of one pole, a transconductance `_GM`
into `_R` and `_C`, whose figures its circuit gives; an ideal RC low-pass,
`_R_FILTER` into `_C`, unloaded, and a differential one, of such a low-pass
from each input to its output; a divider of two equal resistors of the
PDK's, a block under test whose middle a probe reads; and, for the energy
of a cycle, a pulse that charges a capacitor through a resistor and a
supply that drives a resistor; and, for a switched-capacitor stage's step,
a plate's source into `_R_STEP` and `_C_STEP`, whose node an ideal
inverter of gain 1 makes the output.

The amplifier's gain is A = gm R / (1 + s R C): 1000 at DC, falling to 1 at
sqrt((gm R)^2 - 1) / (2 pi R C), about 159 MHz, where its phase is
-atan(sqrt((gm R)^2 - 1)), so that its phase margin is about 90.06
degrees. As a follower, its input at 0.5 V, its output is A / (1 + A) of
it, and its offset 0.5 V / (1 + A); its response T = A / (1 + A), whose
T / (1 - T), its loop gain, is A again.

The low-pass's response is H = 1 / (1 + j f / fc), fc = 1 / (2 pi R C),
about 159 MHz, whose magnitude in decibels is -10 log10(1 + (f / fc)^2):
3 dB below its value at a frequency f0 where 1 + (f / fc)^2 is
10^0.3 (1 + (f0 / fc)^2). The differential one's, the outputs' difference
per volt of the inputs', is the same.

The pulse rises from 0 to `_PULSED` at 1 ns and falls at 5 ns, each edge
0.1 ns, into `_CP` through `_RP`, 0.1 ns, so that it has charged the
capacitor fully, `_CP * _PULSED`, before it falls, and taken it back to
ground by 9 ns; the supply drives `_SUPPLY` into `_RS`, its current
constant.

The step's plate steps from `_SWING` to 0 V half of `_SETTLING_S` in, in an
edge e of a hundredth of it, into `_R_STEP` and `_C_STEP`, a time constant
tau of 1 ns, and back a phase of two settling times later, so that the
output, the node's negative, rises from -`_SWING` towards 0 V and falls
back. After the edge, the node is (tau / e)(exp(e / tau) - 1) exp(-t / tau)
of the swing, t from the edge's start, so that the output settles within
`_TOLERANCE` of 0 V at tau ln((tau / e)(exp(e / tau) - 1) `_SWING` /
`_TOLERANCE`), and slews fastest between 10 and 20 % of the way, at a tenth
of the swing over tau ln(0.9 / 0.8).
"""

from __future__ import annotations

import math
import unittest
from collections.abc import Mapping
from pathlib import Path

import numpy as np
from google.protobuf.message import Message

from ledare.circuit import cards_testing, circuit_pb2
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import testing as pdk_testing
from ledare.quantity.quantity import Quantity, value_in
from ledare.runfiles import own_path
from ledare.schematic import parts
from ledare.schematic.schematic import Block, Netlist, ground, inp, out
from ledare.sim import kernel
from ledare.sim.compile import compile_pb2
from ledare.spec.conditions import nominal
from ledare.spec.measurements import analysis, harness, protocol_pb2
from ledare.spec.measurements.figure_pb2 import Figure, Side
from ledare.spec.measurements.framework.compile_rust import compile_responses
from ledare.spec.measurements.framework.decode import (
    Kept,
    bound_probes,
    fixture_view,
    named,
)
from ledare.spec.measurements.framework.measured import divider, planned
from ledare.spec.measurements.framework.protocol import (
    condition_proto,
    fixture_proto,
)
from ledare.spec.measurements.harness import program
from ledare.spec.measurements.library.amplifier_offset_pb2 import (
    AmplifierOffsetParameters,
    AmplifierOffsetResult,
)
from ledare.spec.measurements.library.differential_low_pass_response_pb2 import (
    DifferentialLowPassResponseParameters,
)
from ledare.spec.measurements.library.energy_per_cycle_pb2 import (
    EnergyPerCycleParameters,
    EnergyPerCycleResult,
)
from ledare.spec.measurements.library.gain_pb2 import GainFigures
from ledare.spec.measurements.library.loop_gain_pb2 import LoopGainParameters
from ledare.spec.measurements.library.low_pass_response_pb2 import (
    LowPassResponseParameters,
    LowPassResponseResult,
)
from ledare.spec.measurements.library.open_loop_response_pb2 import (
    OpenLoopResponseParameters,
)
from ledare.spec.measurements.library.operating_point_pb2 import (
    OperatingPointParameters,
    OperatingPointResult,
)
from ledare.spec.measurements.library.output_noise import integrate_rms, spot_density
from ledare.spec.measurements.library.output_noise_pb2 import (
    OutputNoiseParameters,
    OutputNoiseResult,
)
from ledare.spec.measurements.library.switched_capacitor_step import (
    SwitchedCapacitorStep,
)
from ledare.spec.measurements.library.switched_capacitor_step_pb2 import (
    SwitchedCapacitorStepParameters,
    SwitchedCapacitorStepResult,
)
from ledare.spec.measurements.measurement_type import Fixture, Simulation
from ledare.spec.measurements.protocol import (
    ProtocolError,
    pack,
    unpack,
)
from ledare.spec.measurements.roles_pb2 import Net, Probe, Source

_PDK = pdk_testing.load("gf180mcuD")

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

_SWING = 1.0
_SETTLING_S = 20e-9
_TOLERANCE = 1e-3
_R_STEP = 1e3
_C_STEP = 1e-12
_TAU = _R_STEP * _C_STEP
_EDGE = _SETTLING_S / 100
_SETTLED_S = _TAU * math.log(
    (_TAU / _EDGE) * (math.exp(_EDGE / _TAU) - 1) * _SWING / _TOLERANCE
)
_SLEW = 0.1 * _SWING / (_TAU * math.log(0.9 / 0.8))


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


def _stepped() -> Block:
    """VSTEP, which the step drives, into RS and CS, whose node c EI makes
    the output's negative, into RL (above)."""
    netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    netlist.add("VSTEP", parts.vsource(0.0), p="p", n="gnd")
    netlist.add("RS", parts.resistor(_R_STEP), a="p", b="c")
    netlist.add("CS", parts.capacitor(_C_STEP), a="c", b="gnd")
    netlist.add("EI", parts.vcvs(1.0), p="out", n="gnd", cp="gnd", cn="c")
    netlist.add("RL", parts.resistor(1e6), a="out", b="gnd")
    return netlist.build("stepped", [ground("gnd")])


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


def _zero_low_pass() -> Block:
    """An AC source beside an output tied to ground through a resistor,
    so the output is 0 V at every frequency."""
    netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    netlist.add("VIN", parts.vsource(0.0, ac=_FILTER_AC), p="in", n="gnd")
    netlist.add("RIN", parts.resistor(_R_FILTER), a="in", b="gnd")
    netlist.add("ROUT", parts.resistor(_R_FILTER), a="out", b="gnd")
    return netlist.build("zero_low_pass", [ground("gnd")])


def _differential_low_pass(negative_phase: float = 180.0) -> Block:
    """The differential RC low-pass, its outputs unloaded: VINP of 0.5 V of
    AC at phase 0, and VINN of 0.5 V at `negative_phase`."""
    netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    netlist.add("VINP", parts.vsource(0.0, ac=0.5), p="inp", n="gnd")
    netlist.add(
        "VINN",
        parts.vsource(0.0, ac=0.5, ac_phase_degrees=negative_phase),
        p="inn",
        n="gnd",
    )
    for side in ("p", "n"):
        netlist.add(
            f"R{side}", parts.resistor(_R_FILTER), a=f"in{side}", b=f"out{side}"
        )
        netlist.add(f"C{side}", parts.capacitor(_C), a=f"out{side}", b="gnd")
    return netlist.build("differential_low_pass", [ground("gnd")])


def _divided(*, mid: bool = False) -> Block:
    """The divider between inp, which VIN holds at `_LEVEL`, and ground;
    and, where `mid` is, a net of the testbench's own of the name of the
    divider's middle."""
    netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    netlist.add("VIN", parts.vsource(_LEVEL), p="inp", n="gnd")
    netlist.add("DUT", divider(_PDK), top="inp", bottom="gnd")
    if mid:
        netlist.add("RM", parts.resistor(1e3), a="inp", b="mid")
        netlist.add("RG", parts.resistor(1e3), a="mid", b="gnd")
    return netlist.build("divided", [ground("gnd")])


def _dotted() -> Block:
    """A testbench whose block under test, from inp, which VIN holds at
    `_LEVEL`, to ground, has a net of its own named `R1.b`, at half of it,
    as has its instance X1, two equal resistors from inp to that net, at
    three quarters; each of ideal resistors, as a testbench's elements."""
    halves = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    halves.add("R1", parts.resistor(1e3), a="top", b="R1.b")
    halves.add("R2", parts.resistor(1e3), a="R1.b", b="bottom")
    dut = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    dut.add(
        "X1",
        halves.build("halves", [inp("top"), out("bottom")]),
        top="top",
        bottom="R1.b",
    )
    dut.add("R1", parts.resistor(2e3), a="R1.b", b="bottom")
    netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    netlist.add("VIN", parts.vsource(_LEVEL), p="inp", n="gnd")
    netlist.add(
        "DUT",
        dut.build("dotted", [inp("top"), ground("bottom")]),
        top="inp",
        bottom="gnd",
    )
    return netlist.build("probed", [ground("gnd")])


def _extracted() -> Block:
    """The divider between inp, which VIN holds at `_LEVEL`, and ground, as
    SPICE text of gf180mcuD's cells, as an extraction writes a block that
    places it as X1: its middle `XX1.mid`."""
    module = circuit_pb2.Module(
        name="divider_extracted",
        kind=circuit_pb2.Module.MANUFACTURABLE,
        ports=[
            circuit_pb2.Port(name=pin, direction=circuit_pb2.Port.INOUT)
            for pin in ("top", "bottom")
        ],
        cards=cards_testing.cards(
            (
                ".subckt divider_extracted top bottom\n"
                "X0 top XX1.mid bottom ppolyf_u_1k r_width=1u r_length=10u\n"
                "X1 XX1.mid bottom bottom ppolyf_u_1k r_width=1u r_length=10u\n"
                ".ends\n"
            )
        ),
    )
    netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    netlist.add("VIN", parts.vsource(_LEVEL), p="inp", n="gnd")
    netlist.add(
        "DUT",
        Block(circuit_pb2.Package(top=module.name, modules=[module])),
        top="inp",
        bottom="gnd",
    )
    return netlist.build("extracted", [ground("gnd")])


def _refused(kind: str, parameters: Message, testbench: Block) -> str:
    """Why type `kind`'s program refuses to plan an instance."""
    response = planned(kind, parameters, testbench, _PDK)
    assert response.WhichOneof("outcome") == "error", response
    return response.error


def _simulated(
    kind: str, instances: Mapping[str, Message], testbench: Block
) -> tuple[
    Path,
    compile_pb2.Fixture,
    protocol_pb2.FixtureView,
    dict[str, protocol_pb2.Response],
    dict[str, list[protocol_pb2.SimulationResult]],
]:
    """Each instance of type `kind`, by its id, on `testbench`, planned by
    its program in one run and simulated by the solver: the program, the
    fixture, its view, each plan's response, and each planned one's results."""
    (condition,) = nominal.resolve(_PDK)
    fixture = fixture_proto(testbench)
    probes = sorted(
        {
            probe
            for parameters in instances.values()
            for probe in bound_probes(parameters)
        }
    )
    view = fixture_view(fixture, _PDK, probes)
    path = program(own_path(f"ledare/spec/measurements/library/{kind}_program"))
    plan_requests = protocol_pb2.Requests(
        views={"fixture": view},
        requests=[
            protocol_pb2.Request(
                id=id,
                parameters=pack(parameters),
                fixture="fixture",
                plan=protocol_pb2.Plan(),
            )
            for id, parameters in instances.items()
        ],
    )
    compile_inputs = protocol_pb2.CompileInputs(
        pdk=_PDK.descriptor,
        fixtures={"fixture": fixture},
        calls=[
            protocol_pb2.CompileCall(
                id=id,
                fixture="fixture",
                condition=condition_proto(condition),
            )
            for id in instances
        ],
    )
    planned = compile_responses(
        compile_inputs, run(path, plan_requests), pdk=_PDK
    ).responses
    results = {
        response.id: [
            _decoded(simulation, fixture) for simulation in response.planned.simulations
        ]
        for response in planned
        if response.WhichOneof("outcome") == "planned"
    }
    return path, fixture, view, {response.id: response for response in planned}, results


def _answered(
    kind: str, instances: Mapping[str, Message], testbench: Block
) -> dict[str, protocol_pb2.Response]:
    """Each instance of type `kind`, by its id, on `testbench`: its
    program planning their simulations in one run, the solver simulating
    them and its program extracting their results in another, each run's
    requests on the PDK, as the runner gives them; a plan that fails is its
    response, which no extraction follows."""
    path, fixture, view, answered, results = _simulated(kind, instances, testbench)
    extractions = [
        protocol_pb2.Request(
            id=id,
            parameters=pack(instances[id]),
            fixture="fixture",
            extract=protocol_pb2.Extract(results=found),
        )
        for id, found in results.items()
    ]
    if extractions:
        extracted = run(
            path,
            protocol_pb2.Requests(
                views={"fixture": view},
                requests=extractions,
            ),
        ).responses
        answered.update({response.id: response for response in extracted})
    return answered


def _shown(
    kind: str, parameters: Message, testbench: Block
) -> tuple[protocol_pb2.Packed, Figure]:
    """An instance's result and the figure that its type shows of it: its
    program planning, the solver simulating, its program extracting, and
    showing what it extracted, as a spec view's actions call it."""
    path, fixture, view, _, results = _simulated(
        kind, {"instance": parameters}, testbench
    )
    found = results["instance"]

    def answer(call: str, **given: Message) -> protocol_pb2.Response:
        request = protocol_pb2.Request(
            id="instance", parameters=pack(parameters), fixture="fixture"
        )
        if call == "extract":
            request.extract.results.extend(found)
        else:
            request.show.results.extend(found)
            request.show.result.CopyFrom(given["result"])
        (response,) = run(
            path,
            protocol_pb2.Requests(
                views={"fixture": view},
                requests=[request],
            ),
        ).responses
        return response

    extracted = answer("extract")
    assert extracted.WhichOneof("outcome") == "result", extracted
    shown = answer("show", result=extracted.result)
    assert shown.WhichOneof("outcome") == "figure", shown
    return extracted.result, shown.figure


def _measured(kind: str, parameters: Message, testbench: Block) -> protocol_pb2.Packed:
    """The result of an instance of type `kind`, its program planning its
    simulations, the solver simulating them and its program extracting
    the result from theirs."""
    extracted = _answered(kind, {"instance": parameters}, testbench)["instance"]
    assert extracted.WhichOneof("outcome") == "result", extracted
    return extracted.result


def _energy(source: str, start: float, end: float) -> EnergyPerCycleParameters:
    return EnergyPerCycleParameters(
        source=Source(name=source),
        supply=Quantity(value=_SUPPLY, unit="V"),
        start=Quantity(value=start, unit="s"),
        end=Quantity(value=end, unit="s"),
        step=Quantity(value=10e-12, unit="s"),
        stop=Quantity(value=10e-9, unit="s"),
        max_step=Quantity(value=20e-12, unit="s"),
    )


def _step(settling_s: float) -> SwitchedCapacitorStepParameters:
    return SwitchedCapacitorStepParameters(
        source=Source(name="VSTEP"),
        output=Net(name="out"),
        swing=Quantity(value=_SWING, unit="V"),
        settling_time=Quantity(value=settling_s, unit="s"),
        tolerance=Quantity(value=_TOLERANCE, unit="V"),
    )


def _noise() -> OutputNoiseParameters:
    return OutputNoiseParameters(
        output=Net(name="out"),
        source=Source(name="VIN"),
        start=Quantity(value=1.0, unit="Hz"),
        stop=Quantity(value=500.0, unit="Hz"),
        per_decade=10,
        spot=[Quantity(value=450.0, unit="Hz")],
    )


def _unplaced(
    packed: protocol_pb2.Packed, result: type[Message], figure: Figure
) -> list[str]:
    """The singular quantities of a result, `packed` of the message
    `result`, that `figure` places on no axis, by name."""
    found = unpack(packed, result)
    placed = {f.field for f in figure.fields}
    descriptor = found.DESCRIPTOR
    assert descriptor is not None
    return sorted(
        field.name
        for field in descriptor.fields
        if field.message_type is not None
        and field.message_type.full_name == "ledare.Quantity"
        and not field.is_repeated
        and field.name not in placed
    )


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


def _differential_response(*, stop_hz: float) -> DifferentialLowPassResponseParameters:
    return DifferentialLowPassResponseParameters(
        positive_output=Net(name="outp"),
        negative_output=Net(name="outn"),
        positive_source=Source(name="VINP"),
        negative_source=Source(name="VINN"),
        start=Quantity(value=1e6, unit="Hz"),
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

    def test_open_loop_response_shows_where_it_reads_each_figure(self) -> None:
        """The open-loop gain's markers are its result's three figures, each
        placed on its axis: its DC gain at the lowest frequency, where it
        crosses 0 dB, and its phase there above -180 degrees, as the loop
        gain's figure places them (gain.py, `_bode`)."""
        packed, shown = _shown(
            "open_loop_response", _response(), _amplifier(closed=False)
        )
        found = unpack(packed, GainFigures)
        self.assertTrue(shown.shared_x)
        self.assertEqual(
            [(p.y.label, p.y.unit, p.x.log) for p in shown.panels],
            [("open-loop gain", "dB", True), ("phase above −180°", "deg", True)],
        )
        dc, unity = shown.panels[0].markers
        (margin,) = shown.panels[1].markers
        self.assertEqual(dc.field, "dc_gain")
        self.assertEqual(dc.x, shown.panels[0].curves[0].x[0])
        self.assertAlmostEqual(
            dc.y, 20 * math.log10(value_in(found.dc_gain, "V/V")), places=9
        )
        crossing = value_in(found.unity_gain_frequency, "Hz")
        self.assertEqual(
            (unity.x, unity.y, unity.field), (crossing, 0.0, "unity_gain_frequency")
        )
        self.assertEqual(
            (margin.x, margin.y, margin.field),
            (crossing, value_in(found.phase_margin, "deg"), "phase_margin"),
        )
        self.assertEqual(
            [(f.field, f.panel, f.axis) for f in shown.fields],
            [
                ("dc_gain", 0, Side.Y),
                ("unity_gain_frequency", 0, Side.X),
                ("phase_margin", 1, Side.Y),
            ],
        )
        self.assertEqual(
            [(r.axis, r.value, r.label) for r in shown.panels[0].references],
            [(Side.Y, 0.0, "0 dB")],
        )
        self.assertIn("lowest frequency", shown.caption)
        self.assertIn("crosses 0 dB", shown.caption)

    def test_loop_gain_shows_its_crossing_and_its_phase_margin(self) -> None:
        """The loop gain's markers are its result's figures: where it
        crosses 0 dB, and its phase there above -180 degrees, on curves
        that pass through them."""
        packed, shown = _shown("loop_gain", _loop_gain(), _amplifier(closed=True))
        found = unpack(packed, GainFigures)
        crossing = value_in(found.unity_gain_frequency, "Hz")
        margin = value_in(found.phase_margin, "deg")
        dc, top = shown.panels[0].markers
        (bottom,) = shown.panels[1].markers
        self.assertEqual(dc.field, "dc_gain")
        self.assertEqual(
            (top.x, top.y, top.field), (crossing, 0.0, "unity_gain_frequency")
        )
        self.assertEqual(
            (bottom.x, bottom.y, bottom.field), (crossing, margin, "phase_margin")
        )
        self.assertEqual(
            [(r.axis, r.value, r.label) for r in shown.panels[0].references],
            [(Side.Y, 0.0, "0 dB")],
        )
        self.assertEqual(
            [(f.field, f.panel, f.axis) for f in shown.fields],
            [
                ("dc_gain", 0, Side.Y),
                ("unity_gain_frequency", 0, Side.X),
                ("phase_margin", 1, Side.Y),
            ],
        )
        for panel, value in ((shown.panels[0], 0.0), (shown.panels[1], margin)):
            curve = panel.curves[0]
            at = float(np.interp(math.log10(crossing), np.log10(curve.x), curve.y))
            self.assertAlmostEqual(at, value, places=6)

    def test_energy_per_cycle(self) -> None:
        """The pulse's charge while it is high, CP's, and over its whole
        cycle, none, as it takes CP's charge back to ground; the supply's
        over 2 ns, its current's; each times the supply's voltage. A window
        past the transient is the call's error."""

        answered = _answered(
            "energy_per_cycle",
            {
                "high": _energy("VP", 1e-9, 5e-9),
                "cycle": _energy("VP", 0.0, 10e-9),
                "supply": _energy("VS", 1e-9, 3e-9),
                "past": _energy("VP", 1e-9, 11e-9),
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

    def test_energy_per_cycle_shows_current_and_running_energy(self) -> None:
        """The source's current over the transient above the running energy
        from `start` to `end`, whose last value matches `extract`'s result
        within rounding; reference lines at `start` and `end` only where they
        stand strictly inside the transient."""
        cases = (
            ("VP", 1e-9, 5e-9, [(Side.X, 1e-9, "start"), (Side.X, 5e-9, "end")]),
            ("VP", 0.0, 10e-9, []),
            ("VS", 1e-9, 3e-9, [(Side.X, 1e-9, "start"), (Side.X, 3e-9, "end")]),
        )
        for source, start, end, expected_refs in cases:
            with self.subTest(source=source, start=start, end=end):
                packed, shown = _shown(
                    "energy_per_cycle", _energy(source, start, end), _cycled()
                )
                found = unpack(packed, EnergyPerCycleResult)
                energy_j = value_in(found.energy, "J")
                self.assertTrue(shown.shared_x)
                top, bottom = shown.panels
                self.assertEqual(
                    (top.x.label, top.x.unit, top.x.log), ("time", "s", False)
                )
                self.assertEqual(
                    (top.y.label, top.y.unit, top.y.log),
                    ("current into circuit", "A", False),
                )
                self.assertEqual(
                    (bottom.y.label, bottom.y.unit, bottom.y.log),
                    ("energy taken from supply", "J", False),
                )
                (current_curve,) = top.curves
                (energy_curve,) = bottom.curves
                self.assertEqual(
                    (current_curve.x[0], current_curve.x[-1]), (0.0, 10e-9)
                )
                self.assertEqual(
                    [(r.axis, r.value, r.label) for r in top.references],
                    expected_refs,
                )
                self.assertEqual(list(bottom.references), [])
                self.assertEqual((energy_curve.x[0], energy_curve.x[-1]), (start, end))
                self.assertEqual(energy_curve.y[0], 0.0)
                # The running integral's last value equals extract's result exactly.
                self.assertEqual(energy_curve.y[-1], energy_j)
                # The top curve integrates to the same energy that extract read.
                integrated = _SUPPLY * analysis.integral(
                    np.asarray(current_curve.x),
                    np.asarray(current_curve.y),
                    start,
                    end,
                )
                self.assertTrue(
                    math.isclose(integrated, energy_j, rel_tol=1e-12, abs_tol=1e-24)
                )
                if source == "VS":
                    expected_i = _SUPPLY / _RS
                    self.assertTrue(
                        np.allclose(current_curve.y, expected_i, rtol=1e-6, atol=1e-12)
                    )
                    expected_e = (
                        _SUPPLY * expected_i * (np.asarray(energy_curve.x) - start)
                    )
                    self.assertTrue(
                        np.allclose(energy_curve.y, expected_e, rtol=1e-6, atol=1e-24)
                    )
                (mk,) = bottom.markers
                self.assertEqual(
                    (mk.x, mk.y, mk.label, mk.field),
                    (end, energy_j, "energy", "energy"),
                )
                self.assertFalse(mk.HasField("value"))
                self.assertEqual(
                    [(f.field, f.panel, f.axis) for f in shown.fields],
                    [("energy", 1, Side.Y)],
                )
                self.assertIn("trapezoidal", shown.caption)
                self.assertIn("within the window", shown.caption)
                self.assertIn("interpolated", shown.caption)

    def _synthetic_energy_shown(
        self,
        time: np.ndarray,
        current_into_circuit: np.ndarray,
        *,
        supply_v: float,
        start_s: float,
        end_s: float,
    ) -> tuple[EnergyPerCycleResult, Figure]:
        """Extracts and shows `EnergyPerCycle` through its program on a
        synthetic transient `(time, current_into_circuit)` for source `VP`."""
        # ngspice's source current is the negative of current into the circuit.
        sim_result = protocol_pb2.SimulationResult(
            analyses=[
                protocol_pb2.AnalysisResult(
                    sweep=protocol_pb2.Series(real=time.tolist()),
                    currents=[
                        protocol_pb2.Named(
                            name="VP",
                            values=protocol_pb2.Series(
                                real=(-current_into_circuit).tolist()
                            ),
                        )
                    ],
                    ground="gnd",
                )
            ]
        )
        params = EnergyPerCycleParameters(
            source=Source(name="VP"),
            supply=Quantity(value=supply_v, unit="V"),
            start=Quantity(value=start_s, unit="s"),
            end=Quantity(value=end_s, unit="s"),
            step=Quantity(value=1e-12, unit="s"),
            stop=Quantity(value=float(time[-1]), unit="s"),
            max_step=Quantity(value=1e-12, unit="s"),
        )
        fixture = fixture_proto(_cycled())
        view = fixture_view(fixture, _PDK)
        path = program(
            own_path("ledare/spec/measurements/library/energy_per_cycle_program")
        )
        (extracted,) = run(
            path,
            protocol_pb2.Requests(
                views={"fixture": view},
                requests=[
                    protocol_pb2.Request(
                        id="extract",
                        parameters=pack(params),
                        fixture="fixture",
                        extract=protocol_pb2.Extract(results=[sim_result]),
                    )
                ],
            ),
        ).responses
        assert extracted.WhichOneof("outcome") == "result", extracted
        (shown_resp,) = run(
            path,
            protocol_pb2.Requests(
                views={"fixture": view},
                requests=[
                    protocol_pb2.Request(
                        id="show",
                        parameters=pack(params),
                        fixture="fixture",
                        show=protocol_pb2.Show(
                            results=[sim_result], result=extracted.result
                        ),
                    )
                ],
            ),
        ).responses
        assert shown_resp.WhichOneof("outcome") == "figure", shown_resp
        return unpack(extracted.result, EnergyPerCycleResult), shown_resp.figure

    def test_energy_per_cycle_shows_non_finite_energy_without_marker_or_place(
        self,
    ) -> None:
        """A non-finite current sample produces a non-finite energy: `show`
        passes `figure.check` with no `energy` marker or place, keeps the
        current curve and non-finite gaps on the running-energy curve, and
        states in the caption that the energy is not a finite number."""
        time = np.arange(5, dtype=float) * 1e-9
        for bad in (math.nan, math.inf):
            with self.subTest(bad=bad):
                current = np.array([0.0, 0.0, bad, 0.0, 0.0])
                found, figure = self._synthetic_energy_shown(
                    time, current, supply_v=1.0, start_s=0.0, end_s=float(time[-1])
                )
                self.assertFalse(math.isfinite(value_in(found.energy, "J")))
                top, bottom = figure.panels
                (current_curve,) = top.curves
                (energy_curve,) = bottom.curves
                self.assertEqual(len(current_curve.y), 5)
                self.assertTrue(
                    all(math.isfinite(current_curve.y[i]) for i in (0, 1, 3, 4))
                )
                self.assertFalse(math.isfinite(current_curve.y[2]))
                self.assertEqual(list(energy_curve.y[:2]), [0.0, 0.0])
                self.assertTrue(all(not math.isfinite(v) for v in energy_curve.y[2:]))
                self.assertEqual(list(bottom.markers), [])
                self.assertEqual(list(figure.fields), [])
                self.assertIn("not a finite number", figure.caption)

    def test_energy_per_cycle_running_curve_ends_at_extracted_energy_exactly(
        self,
    ) -> None:
        """Where `np.cumsum` and `analysis.integral` disagree in summation
        order, the running-energy curve's last point equals the extracted
        energy exactly while keeping earlier running values intact."""
        dt = 2.0**-30
        current = np.array(
            [
                0.0,
                0.03125,
                0.0,
                2.0**-58,
                0.0,
                2.0**-58,
                0.0,
                2.0**-58,
                0.0,
                2.0**-58,
                0.0,
                -0.03125,
                0.0,
            ],
            dtype=float,
        )
        time = np.arange(len(current), dtype=float) * dt
        # Verify the inputs actually separate pairwise `np.sum` from `np.cumsum`.
        traps = np.diff(time) * (current[1:] + current[:-1]) / 2.0
        self.assertEqual(float(np.cumsum(traps)[-1]), 0.0)
        self.assertGreater(float(np.sum(traps)), 0.0)

        found, figure = self._synthetic_energy_shown(
            time, current, supply_v=1.0, start_s=0.0, end_s=float(time[-1])
        )
        energy_j = value_in(found.energy, "J")
        self.assertGreater(energy_j, 0.0)
        bottom = figure.panels[1]
        (energy_curve,) = bottom.curves
        (mk,) = bottom.markers
        self.assertEqual(energy_curve.y[-1], energy_j)
        self.assertEqual(mk.y, energy_j)
        # Running values before the last point stay as `np.cumsum` computed them.
        self.assertEqual(
            list(energy_curve.y[:-1]),
            [0.0, *(float(v) for v in np.cumsum(traps)[:-1])],
        )

    def test_switched_capacitor_step(self) -> None:
        """The output's settling each way and its slew rates, the circuit's
        (above), and its levels; the plate driven as parts.py's `vsource`
        makes a piecewise linear source; and a settling time that isn't
        positive the call's error."""
        step = _step
        answered = _answered(
            "switched_capacitor_step",
            {"step": step(_SETTLING_S), "none": step(0.0)},
            _stepped(),
        )
        self.assertIn("a settling time of 0 s", answered["none"].error)
        found = unpack(answered["step"].result, SwitchedCapacitorStepResult)
        for settled in (found.settling_rising, found.settling_falling):
            self.assertEqual(settled.unit, "s")
            self.assertAlmostEqual(value_in(settled, "s") / _SETTLED_S, 1.0, places=2)
        for slew in (found.slew_rising, found.slew_falling):
            self.assertEqual(slew.unit, "V/s")
            self.assertAlmostEqual(value_in(slew, "V/s") / _SLEW, 1.0, places=2)
        self.assertAlmostEqual(value_in(found.low, "V"), -_SWING, places=6)
        self.assertAlmostEqual(value_in(found.high, "V"), 0.0, places=6)
        self.assertEqual(len(found.time), len(found.output))
        self.assertAlmostEqual(found.time[-1], 4.5 * _SETTLING_S, places=15)
        # The plate's drive, as parts.py's vsource makes the source.
        rise, fall = _SETTLING_S / 2, _SETTLING_S / 2 + 2 * _SETTLING_S
        planned = SwitchedCapacitorStep().plan(
            step(_SETTLING_S),
            Fixture(fixture_view(fixture_proto(_stepped()), _PDK)),
        )
        assert isinstance(planned, Simulation)
        (driven,) = planned.drives
        self.assertEqual(driven.source, "VSTEP")
        self.assertEqual(
            driven.value,
            parts.vsource(
                _SWING,
                transient=[
                    (0.0, _SWING),
                    (rise, _SWING),
                    (rise + _EDGE, 0.0),
                    (fall, 0.0),
                    (fall + _EDGE, _SWING),
                ],
            ).template.voltage_source.value,
        )

    def test_switched_capacitor_step_shows_each_step_where_it_settles_and_slews(
        self,
    ) -> None:
        """Each step's output against the time since it, the level where it
        ends and the tolerance's band about it, a marker at its settling
        time, placed on the time axis, and the slope through the tenth that
        its slew rate is read over, the rate the marker's value, placed on
        no axis."""
        packed, shown = _shown(
            "switched_capacitor_step", _step(_SETTLING_S), _stepped()
        )
        found = unpack(packed, SwitchedCapacitorStepResult)
        self.assertTrue(shown.shared_x)
        up, down = shown.panels
        for panel, word, level in (
            (up, "rising", value_in(found.high, "V")),
            (down, "falling", -_SWING),
        ):
            self.assertEqual((panel.x.unit, panel.y.unit), ("s", "V"))
            output, slope = panel.curves
            self.assertEqual((output.name, slope.name), ("output", "slope"))
            self.assertEqual(output.x[0], 0.0)
            ends, upper, lower = (r.value for r in panel.references)
            self.assertAlmostEqual(ends, level, places=3)
            self.assertAlmostEqual(upper - ends, _TOLERANCE, places=12)
            self.assertAlmostEqual(ends - lower, _TOLERANCE, places=12)
            settled, slew = panel.markers
            self.assertEqual(settled.field, f"settling_{word}")
            self.assertEqual(settled.x, value_in(getattr(found, settled.field), "s"))
            self.assertAlmostEqual(
                settled.y, float(np.interp(settled.x, output.x, output.y)), places=9
            )
            self.assertEqual(slew.field, f"slew_{word}")
            self.assertFalse(settled.HasField("value"))
            self.assertEqual(
                (slew.value, slew.unit),
                (value_in(getattr(found, slew.field), "V/s"), "V/s"),
            )
            # The slope runs from 10 to 90 % of the step at the slew rate,
            # through the marker.
            rate = abs((slope.y[1] - slope.y[0]) / (slope.x[1] - slope.x[0]))
            self.assertAlmostEqual(rate / slew.value, 1.0, places=9)
            self.assertAlmostEqual(abs(slope.y[1] - slope.y[0]) / _SWING, 0.8, places=2)
            between = (slew.x - slope.x[0]) / (slope.x[1] - slope.x[0])
            self.assertAlmostEqual(
                slope.y[0] + between * (slope.y[1] - slope.y[0]), slew.y, places=9
            )
        self.assertEqual(
            [(f.field, f.panel, f.axis) for f in shown.fields],
            [
                ("low", 0, Side.Y),
                ("high", 0, Side.Y),
                ("settling_rising", 0, Side.X),
                ("settling_falling", 1, Side.X),
            ],
        )
        self.assertIn("slew rate", shown.caption)

    def test_each_figure_places_its_result_s_quantities_or_lists_why_not(
        self,
    ) -> None:
        """The singular quantities of each type's result that its figure
        places on no axis, so that a gap is a list here, not an accident: a
        rate that is no position on a figure against time, which a marker
        gives instead, and an input-referred noise, of which the figure
        shows the output's. LogicTransfer, PropagationDelay and SweptOffset
        hold the same property in their own test files, and the OTA's own
        type in its package's (blocks/ota/measurements/amplifier_swing_test.py)."""
        cases: list[tuple[str, Message, Block, type[Message], list[str]]] = [
            (
                "open_loop_response",
                _response(),
                _amplifier(closed=False),
                GainFigures,
                [],
            ),
            ("loop_gain", _loop_gain(), _amplifier(closed=True), GainFigures, []),
            (
                "low_pass_response",
                _low_pass_response(start_hz=1e6, stop_hz=10e9),
                _low_pass(),
                LowPassResponseResult,
                [],
            ),
            (
                "differential_low_pass_response",
                _differential_response(stop_hz=10e9),
                _differential_low_pass(),
                LowPassResponseResult,
                [],
            ),
            (
                "energy_per_cycle",
                _energy("VP", 1e-9, 5e-9),
                _cycled(),
                EnergyPerCycleResult,
                [],
            ),
            (
                "output_noise",
                _noise(),
                _low_pass(),
                OutputNoiseResult,
                ["input_noise"],
            ),
            (
                "switched_capacitor_step",
                _step(_SETTLING_S),
                _stepped(),
                SwitchedCapacitorStepResult,
                ["slew_falling", "slew_rising"],
            ),
        ]
        for kind, parameters, testbench, result, gaps in cases:
            packed, shown = _shown(kind, parameters, testbench)
            self.assertEqual(_unplaced(packed, result, shown), gaps, kind)
            # A field that no axis has is a marker's value, where it has one.
            valued = {
                m.field for p in shown.panels for m in p.markers if m.HasField("value")
            }
            self.assertTrue(valued <= set(gaps), kind)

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

    def test_differential_low_pass_response(self) -> None:
        """Of the differential RC from 1 MHz to 10 GHz: two sources of 0.5 V
        180 degrees apart are 1 V between the inputs, so the gain is the
        single-ended low-pass's, and so is its bandwidth."""
        found = unpack(
            _measured(
                "differential_low_pass_response",
                _differential_response(stop_hz=10e9),
                _differential_low_pass(),
            ),
            LowPassResponseResult,
        )
        start = (1e6 / _CUTOFF_HZ) ** 2
        self.assertAlmostEqual(
            value_in(found.gain, "V/V"), 1 / math.sqrt(1 + start), places=9
        )
        bandwidth_hz = _CUTOFF_HZ * math.sqrt(10**0.3 * (1 + start) - 1)
        self.assertAlmostEqual(
            value_in(found.bandwidth, "Hz") / bandwidth_hz, 1.0, delta=3e-4
        )
        found = unpack(
            _measured(
                "differential_low_pass_response",
                _differential_response(stop_hz=10e6),
                _differential_low_pass(),
            ),
            LowPassResponseResult,
        )
        self.assertTrue(found.HasField("gain"))
        self.assertFalse(found.HasField("bandwidth"))

    def test_a_differential_response_s_sources_are_180_degrees_apart(self) -> None:
        self.assertIn(
            "VINN drives no AC analysis of phase 180 degrees",
            _refused(
                "differential_low_pass_response",
                _differential_response(stop_hz=10e9),
                _differential_low_pass(negative_phase=0.0),
            ),
        )

    def _assert_low_pass_figure(
        self,
        kind: str,
        parameters: Message,
        testbench: Block,
        expected_y_label: str,
        *,
        expect_bandwidth: bool,
    ) -> None:
        packed, shown = _shown(kind, parameters, testbench)
        found = unpack(packed, LowPassResponseResult)
        self.assertEqual(found.HasField("bandwidth"), expect_bandwidth)
        self.assertFalse(shown.shared_x)
        (panel,) = shown.panels
        self.assertEqual(
            (panel.x.label, panel.x.unit, panel.x.log), ("frequency", "Hz", True)
        )
        self.assertEqual(
            (panel.y.label, panel.y.unit, panel.y.log), (expected_y_label, "dB", False)
        )
        (curve,) = panel.curves
        gain_db = value_in(found.gain, "dB")
        self.assertAlmostEqual(curve.y[0], gain_db, places=9)
        target = gain_db - 3.0
        (ref,) = panel.references
        self.assertEqual((ref.axis, ref.label), (Side.Y, "gain − 3 dB"))
        self.assertAlmostEqual(ref.value, target, places=9)
        self.assertIn("lowest frequency", shown.caption)
        self.assertIn("bandwidth", shown.caption)
        if expect_bandwidth:
            gain_mk, bw_mk = panel.markers
            bw_hz = value_in(found.bandwidth, "Hz")
            self.assertEqual((gain_mk.x, gain_mk.field), (curve.x[0], "gain"))
            self.assertAlmostEqual(gain_mk.y, gain_db, places=9)
            self.assertEqual((bw_mk.x, bw_mk.field), (bw_hz, "bandwidth"))
            self.assertAlmostEqual(bw_mk.y, target, places=9)
            at_bw = float(np.interp(math.log10(bw_hz), np.log10(curve.x), curve.y))
            self.assertAlmostEqual(at_bw, target, places=6)
            self.assertEqual(
                [(f.field, f.panel, f.axis) for f in shown.fields],
                [("gain", 0, Side.Y), ("bandwidth", 0, Side.X)],
            )
        else:
            (gain_mk,) = panel.markers
            self.assertEqual((gain_mk.x, gain_mk.field), (curve.x[0], "gain"))
            self.assertAlmostEqual(gain_mk.y, gain_db, places=9)
            self.assertEqual(
                [(f.field, f.panel, f.axis) for f in shown.fields],
                [("gain", 0, Side.Y)],
            )

    def test_low_pass_response_shows_its_gain_and_bandwidth(self) -> None:
        """The low-pass magnitude in dB against frequency, with gain at the
        lowest frequency, the 3 dB reference line, and bandwidth where it
        crosses (or neither marker nor place when bandwidth is unset)."""
        self._assert_low_pass_figure(
            "low_pass_response",
            _low_pass_response(start_hz=1e6, stop_hz=10e9),
            _low_pass(),
            "gain",
            expect_bandwidth=True,
        )
        self._assert_low_pass_figure(
            "low_pass_response",
            _low_pass_response(start_hz=1e6, stop_hz=10e6),
            _low_pass(),
            "gain",
            expect_bandwidth=False,
        )

    def test_low_pass_response_of_zero_output_omits_non_finite_markers(self) -> None:
        """A zero-magnitude response gives gain = 0 V/V whose dB is -inf:
        the figure passes `figure.check` with no marker, place or reference
        at a non-finite position, while the curve keeps its non-finite samples."""
        packed, shown = _shown(
            "low_pass_response",
            _low_pass_response(start_hz=1e6, stop_hz=10e6),
            _zero_low_pass(),
        )
        found = unpack(packed, LowPassResponseResult)
        self.assertTrue(found.HasField("gain"))
        self.assertEqual(value_in(found.gain, "V/V"), 0.0)
        self.assertFalse(found.HasField("bandwidth"))
        (panel,) = shown.panels
        (curve,) = panel.curves
        self.assertGreater(len(curve.x), 0)
        self.assertTrue(all(not math.isfinite(y) for y in curve.y))
        self.assertEqual(list(panel.markers), [])
        self.assertEqual(list(panel.references), [])
        self.assertEqual(list(shown.fields), [])

    def test_differential_low_pass_response_shows_its_gain_and_bandwidth(self) -> None:
        """The differential low-pass magnitude in dB against frequency, with
        gain, the 3 dB reference line, and bandwidth when it crosses."""
        self._assert_low_pass_figure(
            "differential_low_pass_response",
            _differential_response(stop_hz=10e9),
            _differential_low_pass(),
            "differential gain",
            expect_bandwidth=True,
        )
        self._assert_low_pass_figure(
            "differential_low_pass_response",
            _differential_response(stop_hz=10e6),
            _differential_low_pass(),
            "differential gain",
            expect_bandwidth=False,
        )

    def test_an_operating_point_reads_a_probe_by_its_net_s_name(self) -> None:
        found = unpack(
            _measured(
                "operating_point",
                OperatingPointParameters(
                    voltages=[Net(name="inp")], probes=[Probe(name="DUT.mid")]
                ),
                _divided(),
            ),
            OperatingPointResult,
        )
        self.assertEqual(sorted(found.voltages), ["inp", "mid"])
        self.assertAlmostEqual(
            value_in(found.voltages["mid"], "V") / (_LEVEL / 2), 1, delta=0.01
        )

    def test_an_operating_point_s_two_nets_of_one_name_are_refused(self) -> None:
        self.assertIn(
            "two nets of the name 'mid'",
            _refused(
                "operating_point",
                OperatingPointParameters(
                    voltages=[Net(name="mid")], probes=[Probe(name="DUT.mid")]
                ),
                _divided(mid=True),
            ),
        )

    def test_a_probe_s_net_is_found_as_the_simulator_walks_to_it(self) -> None:
        # A module's net of the name before its instance's: DUT's net R1.b,
        # and X1's inside DUT, each given by its path inside DUT.
        found = unpack(
            _measured(
                "operating_point",
                OperatingPointParameters(
                    probes=[Probe(name="DUT.R1.b"), Probe(name="DUT.X1.R1.b")]
                ),
                _dotted(),
            ),
            OperatingPointResult,
        )
        self.assertEqual(sorted(found.voltages), ["R1.b", "X1.R1.b"])
        self.assertAlmostEqual(
            value_in(found.voltages["R1.b"], "V") / (_LEVEL / 2), 1, delta=1e-9
        )
        self.assertAlmostEqual(
            value_in(found.voltages["X1.R1.b"], "V") / (_LEVEL * 3 / 4), 1, delta=1e-9
        )

    def test_a_probe_finds_its_net_in_an_extracted_block_s_text(self) -> None:
        # Of the PDK's cells, which the program reads on the requests' PDK,
        # in its plan and in its extraction alike: X1's net mid, `XX1.mid`
        # in the text, given by its path inside DUT as before layout.
        found = unpack(
            _measured(
                "operating_point",
                OperatingPointParameters(probes=[Probe(name="DUT.X1.mid")]),
                _extracted(),
            ),
            OperatingPointResult,
        )
        self.assertEqual(sorted(found.voltages), ["X1.mid"])
        self.assertAlmostEqual(
            value_in(found.voltages["X1.mid"], "V") / (_LEVEL / 2), 1, delta=0.01
        )

    def test_a_probe_names_an_instance_and_a_net_inside_it(self) -> None:
        for name, why in (
            ("inp", "is not inside an instance"),
            ("mid", "has no instance 'mid' or net 'mid'"),
            ("X1.mid", "has no instance 'X1' or net 'X1.mid'"),
            ("DUT.nope", "has no instance 'nope' or net 'nope'"),
            ("DUT.top", "'top' is a port of divider"),
        ):
            with self.subTest(name=name):
                with self.assertRaisesRegex(ProtocolError, why):
                    planned(
                        "operating_point",
                        OperatingPointParameters(probes=[Probe(name=name)]),
                        _divided(),
                        _PDK,
                    )

    def test_output_noise_rc_thermal_and_kt_over_c(self) -> None:
        """On the ideal RC low-pass (_R_FILTER = 1 kohm, _C = 1 pF, fc = 159 MHz),
        at 27 C: spot density below fc equals sqrt(4kTR), input-referred density
        equals sqrt(4kTR) everywhere, integrated output rms over 1 Hz..100 GHz
        equals sqrt(kT/C), and integrated input rms equals sqrt(4kTR*(f2-f1))."""
        k_boltzmann = 1.380649e-23
        temp_k = 300.15
        thermal = math.sqrt(4.0 * k_boltzmann * temp_k * _R_FILTER)
        kt_over_c = math.sqrt(k_boltzmann * temp_k / _C)
        params = OutputNoiseParameters(
            output=Net(name="out"),
            source=Source(name="VIN"),
            start=Quantity(value=1.0, unit="Hz"),
            stop=Quantity(value=100e9, unit="Hz"),
            per_decade=20,
            spot=[
                Quantity(value=1e3, unit="Hz"),
                Quantity(value=1e6, unit="Hz"),
                Quantity(value=1e9, unit="Hz"),
            ],
        )
        found = unpack(
            _measured("output_noise", params, _low_pass()), OutputNoiseResult
        )
        self.assertEqual(found.output_noise.unit, "V")
        self.assertEqual(found.input_noise.unit, "V")
        self.assertEqual([q.unit for q in found.output_density], ["V/Hz^(1/2)"] * 3)
        self.assertEqual([q.unit for q in found.input_density], ["V/Hz^(1/2)"] * 3)
        # Integrated output noise over [1 Hz, 100 GHz] matches sqrt(kT/C)
        # (truncated at 100 GHz / 159 MHz ~ 628 fc, which misses < 0.1%).
        self.assertAlmostEqual(
            value_in(found.output_noise, "V") / kt_over_c, 1.0, delta=2e-3
        )
        expected_input_rms = thermal * math.sqrt(100e9 - 1.0)
        self.assertAlmostEqual(
            value_in(found.input_noise, "V") / expected_input_rms, 1.0, delta=1e-3
        )
        # Spot densities: input is flat sqrt(4kTR), output rolls off as 1/sqrt(1+(f/fc)^2).
        for freq_hz, out_q, in_q in zip(
            (1e3, 1e6, 1e9), found.output_density, found.input_density, strict=True
        ):
            expected_out = thermal / math.sqrt(1.0 + (freq_hz / _CUTOFF_HZ) ** 2)
            self.assertAlmostEqual(
                value_in(out_q, "V/Hz^(1/2)") / expected_out, 1.0, delta=1e-3
            )
            self.assertAlmostEqual(
                value_in(in_q, "V/Hz^(1/2)") / thermal, 1.0, delta=1e-3
            )

    def test_output_noise_non_decade_band_and_spot(self) -> None:
        """A band whose stop isn't a decade step (1 Hz to 500 Hz at 10 pts/dec)
        brackets stop so both the integrated rms and a spot near stop (450 Hz)
        are exact without extrapolation."""
        k_boltzmann = 1.380649e-23
        thermal = math.sqrt(4.0 * k_boltzmann * 300.15 * _R_FILTER)
        params = OutputNoiseParameters(
            output=Net(name="out"),
            source=Source(name="VIN"),
            start=Quantity(value=1.0, unit="Hz"),
            stop=Quantity(value=500.0, unit="Hz"),
            per_decade=10,
            spot=[Quantity(value=450.0, unit="Hz"), Quantity(value=500.0, unit="Hz")],
        )
        found = unpack(
            _measured("output_noise", params, _low_pass()), OutputNoiseResult
        )
        expected_rms = thermal * math.sqrt(500.0 - 1.0)
        self.assertAlmostEqual(
            value_in(found.output_noise, "V") / expected_rms, 1.0, delta=1e-3
        )
        for out_q in found.output_density:
            self.assertAlmostEqual(
                value_in(out_q, "V/Hz^(1/2)") / thermal, 1.0, delta=1e-3
            )

    def test_output_noise_shows_its_density_and_its_sum(self) -> None:
        """The summed panel ends at the result's output_noise, which its
        marker shows, and the spot densities are the result's."""
        packed, shown = _shown("output_noise", _noise(), _low_pass())
        found = unpack(packed, OutputNoiseResult)
        density, summed = shown.panels
        self.assertTrue(density.y.log and density.x.log)
        self.assertEqual(density.y.unit, "V/Hz^(1/2)")
        (spot,) = density.markers
        self.assertEqual(
            (spot.x, spot.y), (450.0, value_in(found.output_density[0], "V/Hz^(1/2)"))
        )
        (total,) = summed.markers
        self.assertEqual(
            (total.y, total.field), (value_in(found.output_noise, "V"), "output_noise")
        )
        curve = summed.curves[0]
        self.assertEqual((curve.x[0], curve.y[0], curve.x[-1]), (1.0, 0.0, 500.0))
        self.assertAlmostEqual(curve.y[-1] / total.y, 1.0, places=12)
        self.assertEqual(
            [(f.field, f.panel, f.axis) for f in shown.fields],
            [("output_noise", 1, Side.Y)],
        )

    def test_output_noise_power_law_integration_is_exact(self) -> None:
        """Piecewise power-law integration and spot lookup are exact for pure
        white noise (beta=0), pure 1/f noise (beta=-1), and zero spectra."""
        freqs = np.array([1.0, 10.0, 100.0, 1000.0], dtype=np.float64)
        # White noise: s(f) = 5e-9 V/sqrt(Hz).
        white = np.full_like(freqs, 5e-9)
        self.assertAlmostEqual(
            integrate_rms(freqs, white, 1.0, 1000.0),
            5e-9 * math.sqrt(999.0),
            places=15,
        )
        self.assertAlmostEqual(
            integrate_rms(freqs, white, 2.0, 50.0),
            5e-9 * math.sqrt(48.0),
            places=15,
        )
        self.assertAlmostEqual(spot_density(freqs, white, 37.0), 5e-9, places=15)
        # 1/f flicker noise: P(f) = c / f => s(f) = sqrt(c / f).
        c = 1e-12
        flicker = np.sqrt(c / freqs)
        self.assertAlmostEqual(
            integrate_rms(freqs, flicker, 1.0, 1000.0),
            math.sqrt(c * math.log(1000.0)),
            places=15,
        )
        self.assertAlmostEqual(
            integrate_rms(freqs, flicker, 3.0, 300.0),
            math.sqrt(c * math.log(100.0)),
            places=15,
        )
        self.assertAlmostEqual(
            spot_density(freqs, flicker, 25.0), math.sqrt(c / 25.0), places=15
        )
        # Zero spectrum.
        zeros = np.zeros_like(freqs)
        self.assertEqual(integrate_rms(freqs, zeros, 1.0, 1000.0), 0.0)
        self.assertEqual(spot_density(freqs, zeros, 25.0), 0.0)
        # Zero-endpoint segment: spot lookup and integration use the same
        # linear-in-density curve on both the full segment and clipped bands.
        edge_f = np.array([1.0, 2.0], dtype=np.float64)
        for edge_s in (
            np.array([0.0, 1.0], dtype=np.float64),
            np.array([1.0, 0.0], dtype=np.float64),
        ):
            self.assertAlmostEqual(spot_density(edge_f, edge_s, 1.5), 0.5, places=15)
            full = integrate_rms(edge_f, edge_s, 1.0, 2.0)
            self.assertAlmostEqual(full, math.sqrt(1.0 / 3.0), places=15)
            mid = integrate_rms(edge_f, edge_s, 1.25, 1.75)
            self.assertAlmostEqual(mid, math.sqrt((0.75**3 - 0.25**3) / 3.0), places=15)
            left = integrate_rms(edge_f, edge_s, 1.0, 1.25)
            right = integrate_rms(edge_f, edge_s, 1.75, 2.0)
            self.assertAlmostEqual(math.hypot(left, mid, right), full, places=15)
        # Narrow band without log(stop / start) precision loss.
        narrow_f = np.array([3.0, 4.0], dtype=np.float64)
        narrow_s = np.array([5e-9, 5e-9], dtype=np.float64)
        narrow_stop = 3.0000000000000018
        self.assertAlmostEqual(
            integrate_rms(narrow_f, narrow_s, 3.0, narrow_stop)
            / (5e-9 * math.sqrt(narrow_stop - 3.0)),
            1.0,
            places=12,
        )
        # Extreme representable densities avoid squaring underflow and overflow.
        for level in (1e-200, 1e200):
            flat = np.full_like(freqs, level)
            self.assertAlmostEqual(
                integrate_rms(freqs, flat, 1.0, 2.0) / level, 1.0, places=12
            )
            self.assertAlmostEqual(
                integrate_rms(freqs, flat, 1.0, 1000.0) / (level * math.sqrt(999.0)),
                1.0,
                places=12,
            )
        # Grouping prevents intermediate overflow when combining huge density and frequency.
        huge_f = np.array([1e99, 2e99], dtype=np.float64)
        huge_edge = np.array([0.0, 1e220], dtype=np.float64)
        self.assertAlmostEqual(
            spot_density(huge_f, huge_edge, 1.5e99) / 5e219, 1.0, places=12
        )
        self.assertTrue(
            math.isfinite(integrate_rms(huge_f, huge_edge, 1.25e99, 1.75e99))
        )
        huge_flat = np.array([1e260, 1e260], dtype=np.float64)
        huge_stop = 1e99 + 2e87
        self.assertAlmostEqual(
            integrate_rms(huge_f, huge_flat, 1e99, huge_stop)
            / (1e260 * math.sqrt(huge_stop - 1e99)),
            1.0,
            places=12,
        )

    def test_output_noise_refuses_bad_parameters_and_pdk_resistors(self) -> None:
        base = OutputNoiseParameters(
            output=Net(name="out"),
            source=Source(name="VIN"),
            start=Quantity(value=10.0, unit="Hz"),
            stop=Quantity(value=1e6, unit="Hz"),
            per_decade=10,
        )
        for spot_hz in (5.0, 2e6):
            bad = OutputNoiseParameters()
            bad.CopyFrom(base)
            bad.spot.add(value=spot_hz, unit="Hz")
            with self.subTest(spot_hz=spot_hz):
                self.assertIn(
                    "outside the band",
                    _refused("output_noise", bad, _low_pass()),
                )
        bad_band = OutputNoiseParameters()
        bad_band.CopyFrom(base)
        bad_band.stop.value = 5.0
        self.assertIn(
            "must exceed start_hz",
            _refused("output_noise", bad_band, _low_pass()),
        )
        narrow_band = OutputNoiseParameters()
        narrow_band.CopyFrom(base)
        narrow_band.start.value = 3.0
        narrow_band.stop.value = 3.0000000000000018
        self.assertIn(
            "relative span",
            _refused("output_noise", narrow_band, _low_pass()),
        )
        subnormal_start = OutputNoiseParameters()
        subnormal_start.CopyFrom(base)
        subnormal_start.start.value = 1e-310
        self.assertIn(
            "between 1e-100 and 1e+100 Hz",
            _refused("output_noise", subnormal_start, _low_pass()),
        )
        bad_pts = OutputNoiseParameters()
        bad_pts.CopyFrom(base)
        bad_pts.per_decade = 0
        self.assertIn(
            "points_per_decade",
            _refused("output_noise", bad_pts, _low_pass()),
        )
        # A band near the upper frequency ceiling whose first bracketing grid
        # sample lies at 1e100 Hz succeeds, while one needing a sample past
        # 1e100 Hz is refused.
        ceiling_ok = OutputNoiseParameters(
            output=Net(name="out"),
            source=Source(name="VIN"),
            start=Quantity(value=1e99, unit="Hz"),
            stop=Quantity(value=9e99, unit="Hz"),
            per_decade=20,
        )
        ceiling_found = unpack(
            _measured("output_noise", ceiling_ok, _low_pass()), OutputNoiseResult
        )
        self.assertGreater(value_in(ceiling_found.input_noise, "V"), 0.0)
        ceiling_bad = OutputNoiseParameters(
            output=Net(name="out"),
            source=Source(name="VIN"),
            start=Quantity(value=2e99, unit="Hz"),
            stop=Quantity(value=9.5e99, unit="Hz"),
            per_decade=20,
        )
        self.assertIn(
            "between 1e-100 and 1e+100 Hz",
            _refused("output_noise", ceiling_bad, _low_pass()),
        )
        # A circuit holding a PDK resistor whose models don't give thermal noise
        # is refused during planning.
        pdk_res_bench = Netlist(kind=circuit_pb2.Module.TESTBENCH)
        pdk_res_bench.add("VIN", parts.vsource(_LEVEL, ac=1.0), p="inp", n="gnd")
        pdk_res_bench.add("DUT", divider(_PDK), top="inp", bottom="gnd")
        pdk_res_bench.add("C1", parts.capacitor(1e-12), a="inp", b="gnd")
        built = pdk_res_bench.build("pdk_res_noise", [ground("gnd")])
        pdk_params = OutputNoiseParameters()
        pdk_params.CopyFrom(base)
        pdk_params.output.name = "inp"
        self.assertIn(
            "thermal noise",
            _refused("output_noise", pdk_params, built),
        )


# The directories of the sessions that the tests simulate, which the
# process keeps until it exits, and which `run` gives each program
# (decode.Kept).
_KEPT = Kept(prefix="library-test-")


def run(path: Path, requests: protocol_pb2.Requests) -> protocol_pb2.Responses:
    """The responses of the type's program `path` to `requests`, whose
    results name their plots among `_KEPT`'s directories."""
    return harness.run(
        path, requests, results=[_KEPT.results], mismatch_results=[_KEPT.mismatch]
    )


def _decoded(
    simulation: protocol_pb2.PlannedSimulation, fixture: compile_pb2.Fixture
) -> protocol_pb2.SimulationResult:
    """`simulation` simulated by the kernel on `_PDK`'s models, its
    session's files kept among `_KEPT`'s directories, which its results
    name their plots in."""
    ngspice, environment = kernel.ngspice()

    def write(directory: Path) -> None:
        kernel.execute(
            simulation.request,
            pdk_lib.models_root(_PDK),
            ngspice,
            environment,
            timeout=60,
            directory=directory,
        )

    place = _KEPT.session(simulation.session, write)
    return named(simulation.session, place, fixture, simulation.probes)


if __name__ == "__main__":
    unittest.main()
