# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The comparators' library types, ComparatorCycles, ComparatorOffset and
RegenerationOffset, run as their programs on a latch of Ledare's own: a
StrongARM of eleven of gf180mcuD's core transistors, clocked at `_T`, its
outputs loaded, whose figures its circuit gives where it is symmetric, an
offset of 0, and where a source of a known voltage stands in series with
its positive input's gate, an offset of that voltage, negative, as the
gate sees the input that much higher. Its inputs are driven directly by
the sources, or, as a SAR's capacitor DAC drives them, through capacitors
whose bottom plates the sources drive: the offsets are in the inputs'
difference at the clock's edge either way.

Its three tests, six searches of two to four stages of four cycles, two
scans of twelve and a run of four, took 3.6 s alone and 7.0 s in a full
`bazel test //...`, which its size holds four times (its BUILD).
"""

from __future__ import annotations

import unittest
from pathlib import Path

import numpy as np
from google.protobuf.message import Message

from ledare import units
from ledare.circuit import circuit_pb2
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import testing as pdk_testing
from ledare.quantity.quantity import Quantity, value_in
from ledare.schematic import parts
from ledare.schematic.schematic import (
    Block,
    Netlist,
    clock,
    ground,
    inp,
    out,
    supply,
)
from ledare.sim import kernel
from ledare.sim.compile import compile_pb2
from ledare.spec import preparation_pb2
from ledare.spec.conditions import nominal
from ledare.spec.measurements import analysis, harness, protocol_pb2
from ledare.spec.measurements import figure as figure_lib
from ledare.spec.measurements.figure_pb2 import CurveKind, Side
from ledare.spec.measurements.framework.compile_rust import compile_responses
from ledare.spec.measurements.framework.decode import Kept, fixture_view, named
from ledare.spec.measurements.framework.measured import library_program, measured, shown
from ledare.spec.measurements.framework.protocol import (
    condition_proto,
    fixture_proto,
)
from ledare.spec.measurements.harness import program
from ledare.spec.measurements.library.comparator_cycles_pb2 import (
    ComparatorCyclesParameters,
    ComparatorCyclesResult,
)
from ledare.spec.measurements.library.comparator_offset import ComparatorOffset
from ledare.spec.measurements.library.comparator_offset_pb2 import (
    ComparatorOffsetParameters,
    ComparatorOffsetResult,
)
from ledare.spec.measurements.library.regeneration_offset_pb2 import (
    RegenerationOffsetParameters,
    RegenerationOffsetResult,
)
from ledare.spec.measurements.measurement_type import Fixture, Result, Results
from ledare.spec.measurements.protocol import (
    pack,
    results_of,
    unpack,
)
from ledare.spec.measurements.roles_pb2 import Net, Probe, Source

_PDK = pdk_testing.load("gf180mcuD")

_V = 3.3
_T = 5e-9
_EDGE = 0.02 * _T
_COMMON = 0.5 * _V
_LOAD = 10e-15
# The DAC's capacitors, and the resistors beside them, which set the inputs
# at DC: their time constant is thousands of periods.
_DAC = 1e-12
_LEAK = 100e6
# The source at the positive input's gate, which puts the offset 5 mV from
# zero, past the millivolt that the regeneration's stages are apart.
_GATE_SOURCE = 5e-3


def _latch() -> Block:
    """A StrongARM: an input pair to a tail that the clock turns on, each
    side's drain the source of a cross-coupled inverter's NMOS, the
    inverters' outputs the latch's, and four PMOS that pull the outputs
    and the pair's drains to the supply while the clock is low."""
    core = _PDK.device_class("core")
    length = units.nm(core.min_length_nm)

    def nmos(width: float) -> parts.Mosfet:
        return core.nmos(w=units.um(width), l=length)

    def pmos(width: float) -> parts.Mosfet:
        return core.pmos(w=units.um(width), l=length)

    netlist = Netlist()
    netlist.add("M0", nmos(4), d="tail", g="clk", s="vss", b="vss")
    netlist.add("M1", nmos(2), d="dip", g="inp", s="tail", b="vss")
    netlist.add("M2", nmos(2), d="din", g="inn", s="tail", b="vss")
    netlist.add("M3", nmos(2), d="outn", g="outp", s="dip", b="vss")
    netlist.add("M4", nmos(2), d="outp", g="outn", s="din", b="vss")
    netlist.add("M5", pmos(2), d="outn", g="outp", s="vdd", b="vdd")
    netlist.add("M6", pmos(2), d="outp", g="outn", s="vdd", b="vdd")
    netlist.add("M7", pmos(1), d="outn", g="clk", s="vdd", b="vdd")
    netlist.add("M8", pmos(1), d="outp", g="clk", s="vdd", b="vdd")
    netlist.add("M9", pmos(1), d="dip", g="clk", s="vdd", b="vdd")
    netlist.add("M10", pmos(1), d="din", g="clk", s="vdd", b="vdd")
    return netlist.build(
        "latch",
        [
            inp("inp"),
            inp("inn"),
            clock("clk"),
            out("outp"),
            out("outn"),
            supply("vdd"),
            ground("vss"),
        ],
    )


def _clocked(*, dac: bool, gate_source: float = 0.0) -> Block:
    """The latch clocked without pause at `_T`, its inputs at `_COMMON`,
    driven directly or through the DAC's capacitors, its positive input's
    gate `gate_source` above its input."""
    netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    netlist.add("VDD", parts.vsource(_V), p="vdd", n="gnd")
    netlist.add(
        "VCLK",
        parts.vsource(
            0.0,
            transient=parts.pulse(
                0.0,
                _V,
                delay_s=_T / 2,
                rise_s=_EDGE,
                fall_s=_EDGE,
                width_s=_T / 2 - _EDGE,
                period_s=_T,
            ),
        ),
        p="clk",
        n="gnd",
    )
    for side in ("p", "n"):
        driven = f"dac{side}" if dac else f"in{side}"
        netlist.add(f"VIN{side.upper()}", parts.vsource(_COMMON), p=driven, n="gnd")
        if dac:
            netlist.add(f"CD{side}", parts.capacitor(_DAC), a=driven, b=f"in{side}")
            netlist.add(f"RD{side}", parts.resistor(_LEAK), a=driven, b=f"in{side}")
        netlist.add(f"CL{side}", parts.capacitor(_LOAD), a=f"out{side}", b="gnd")
    netlist.add("VGATE", parts.vsource(gate_source), p="gate", n="inp")
    netlist.add(
        "DUT",
        _latch(),
        inp="gate",
        inn="inn",
        clk="clk",
        outp="outp",
        outn="outn",
        vdd="vdd",
        vss="gnd",
    )
    return netlist.build("clocked_latch", [ground("gnd")])


def _bound(parameters: Message) -> Message:
    """`parameters` with the roles that every type binds of the latch's
    fixture."""
    roles: dict[str, Message] = {
        "positive_source": Source(name="VINP"),
        "negative_source": Source(name="VINN"),
        "positive_input": Net(name="inp"),
        "negative_input": Net(name="inn"),
        "positive_output": Net(name="outp"),
        "negative_output": Net(name="outn"),
        "supply": Source(name="VDD"),
        "clock": Source(name="VCLK"),
    }
    for name, role in roles.items():
        getattr(parameters, name).CopyFrom(role)
    return parameters


def _regeneration(warm_up: int) -> RegenerationOffsetParameters:
    parameters = RegenerationOffsetParameters(
        span=Quantity(value=10e-3, unit="V"),
        step=Quantity(value=1e-3, unit="V"),
        centred=Quantity(value=50e-6, unit="V"),
        centrings=3,
        fraction=Quantity(value=0.05, unit="1"),
        warm_up=warm_up,
    )
    _bound(parameters)
    return parameters


class LatchTest(unittest.TestCase):
    def test_the_cycles_decide_their_inputs(self) -> None:
        """A millivolt of either sign, each decided, the outputs and the
        pair's drains reset to the supply between them, and each cycle's
        energy more than its load's C V^2."""
        sequence = [1e-3, -1e-3, -1e-3, 1e-3]
        parameters = ComparatorCyclesParameters(
            precharged=[Probe(name="DUT.dip"), Probe(name="DUT.din")],
            differences=[Quantity(value=d, unit="V") for d in sequence],
            commit_fraction=Quantity(value=0.1, unit="1"),
        )
        _bound(parameters)
        packed, figure = shown(
            "comparator_cycles", parameters, _clocked(dac=False), _PDK
        )
        found = unpack(packed, ComparatorCyclesResult).cycles
        for k, (cycle, difference) in enumerate(zip(found, sequence, strict=True)):
            with self.subTest(cycle=k):
                self.assertEqual(cycle.decision, 1 if difference > 0 else -1)
                self.assertTrue(cycle.decided)
                self.assertLess(value_in(cycle.decision_time, "s"), _T / 2)
                self.assertGreater(value_in(cycle.reset_low, "V"), 0.95 * _V)
                self.assertGreater(value_in(cycle.precharge_level, "V"), 0.95 * _V)
                # The inputs, driven directly, are the sources' difference.
                self.assertAlmostEqual(
                    value_in(cycle.input_at_edge, "V"), difference, delta=1e-12
                )
                if k > 0:
                    self.assertGreater(value_in(cycle.energy, "J"), _LOAD * _V**2)
        # Figure: four shared-x panels (kickback omitted because ideal voltage
        # sources drive the inputs directly so kickback is zero in every cycle),
        # with the lowest precharged net per cycle and every marker sitting on
        # its cycle's curve.
        self.assertTrue(all(value_in(c.kickback, "V") == 0.0 for c in found))
        self.assertTrue(figure.shared_x)
        self.assertEqual(len(figure.panels), 4)
        self.assertNotIn("cycles.kickback", {f.field for f in figure.fields})
        self.assertNotIn("kickback", figure.caption)
        p_sep, p_out, p_pre, p_en = figure.panels
        self.assertEqual(len(p_pre.curves), len(sequence))
        pre_by_key = {c.key: c for c in p_pre.curves}
        sep_by_key = {c.key: c for c in p_sep.curves}
        en_by_key = {c.key: c for c in p_en.curves}
        sep_markers = {m.key: m for m in p_sep.markers}
        pre_markers = {m.key: m for m in p_pre.markers}
        en_markers = {m.key: m for m in p_en.markers}
        for k, cycle in enumerate(found):
            key = str(k)
            with self.subTest(figure_cycle=k):
                dt_mk = sep_markers[key]
                self.assertAlmostEqual(
                    dt_mk.x, value_in(cycle.decision_time, "s"), delta=1e-18
                )
                self.assertAlmostEqual(
                    float(np.interp(dt_mk.x, sep_by_key[key].x, sep_by_key[key].y)),
                    dt_mk.y,
                    delta=1e-9,
                )
                pre_mk = pre_markers[key]
                self.assertAlmostEqual(
                    pre_mk.y,
                    float(np.interp(pre_mk.x, pre_by_key[key].x, pre_by_key[key].y)),
                    delta=1e-12,
                )
                en_mk = en_markers[key]
                self.assertEqual(en_by_key[key].y[-1], en_mk.y)
        self.assertEqual(len(p_out.curves), 2 * len(sequence))

    def test_the_offset_from_its_decisions(self) -> None:
        """Of 12 cycles 3 mV either way of 0, which the symmetric latch's
        decisions change between at its two middle inputs, 0 between them,
        and the latch with its gate's source between the two either side
        of the source's voltage, below 0; and its figure showing the scan's
        transient coordinates, half-supply references, vertical offset anchor
        and marker."""
        parameters = ComparatorOffsetParameters(
            span=Quantity(value=3e-3, unit="V"), steps=12
        )
        _bound(parameters)
        step = 6e-3 / 11
        (condition,) = nominal.resolve(_PDK)
        path = program(library_program("comparator_offset"))
        rising = [_T / 2 + k * _T for k in range(12)]
        width = _T / 2 - _EDGE
        for source in (0.0, 2e-3):
            with self.subTest(gate_source=source):
                testbench = _clocked(dac=False, gate_source=source)
                fixture = fixture_proto(testbench)
                view = fixture_view(fixture, _PDK)
                plan_requests = protocol_pb2.Requests(
                    views={"fixture": view},
                    requests=[
                        protocol_pb2.Request(
                            id="plan",
                            parameters=pack(parameters),
                            fixture="fixture",
                            plan=protocol_pb2.Plan(),
                        )
                    ],
                )
                compile_inputs = protocol_pb2.CompileInputs(
                    pdk=_PDK.descriptor,
                    fixtures={"fixture": fixture},
                    calls=[
                        protocol_pb2.CompileCall(
                            id="plan",
                            fixture="fixture",
                            condition=condition_proto(condition),
                        )
                    ],
                )
                (plan,) = compile_responses(
                    compile_inputs, run(path, plan_requests), pdk=_PDK
                ).responses
                self.assertEqual(plan.WhichOneof("outcome"), "planned")
                sim_results = [
                    _decoded(sim, fixture) for sim in plan.planned.simulations
                ]
                (extracted,) = run(
                    path,
                    protocol_pb2.Requests(
                        views={"fixture": view},
                        requests=[
                            protocol_pb2.Request(
                                id="extract",
                                parameters=pack(parameters),
                                fixture="fixture",
                                extract=protocol_pb2.Extract(results=sim_results),
                            )
                        ],
                    ),
                ).responses
                self.assertEqual(extracted.WhichOneof("outcome"), "result")
                (shown_resp,) = run(
                    path,
                    protocol_pb2.Requests(
                        views={"fixture": view},
                        requests=[
                            protocol_pb2.Request(
                                id="show",
                                parameters=pack(parameters),
                                fixture="fixture",
                                show=protocol_pb2.Show(
                                    results=sim_results, result=extracted.result
                                ),
                            )
                        ],
                    ),
                ).responses
                self.assertEqual(shown_resp.WhichOneof("outcome"), "figure")
                found = unpack(extracted.result, ComparatorOffsetResult)
                figure = shown_resp.figure
                offset_v = value_in(found.offset, "V")
                self.assertLessEqual(abs(offset_v + source), step / 2 + 1e-12)
                self.assertFalse(figure.shared_x)
                self.assertEqual(len(figure.panels), 1)
                (panel,) = figure.panels
                self.assertEqual(
                    (panel.x.label, panel.x.unit, panel.y.label, panel.y.unit),
                    ("input difference at clock edge", "V", "output difference", "V"),
                )
                (scan_curve,) = panel.curves
                self.assertEqual(scan_curve.kind, CurveKind.POINTS)
                self.assertEqual(len(scan_curve.x), 12)
                # Compare every plotted (x, y) against readings taken directly
                # from the simulated transient.
                (tran,) = results_of(
                    sim_results, preparation_pb2.WorkflowState(), _KEPT.reader()
                ).sessions[0]
                inputs = np.real(tran.v("inp")) - np.real(tran.v("inn"))
                outputs = np.real(tran.v("outp")) - np.real(tran.v("outn"))
                expected_x = [
                    analysis.value_at(tran.x, inputs, start) for start in rising
                ]
                expected_y = [
                    analysis.value_at(tran.x, outputs, start + width)
                    for start in rising
                ]
                for k in range(12):
                    self.assertAlmostEqual(scan_curve.x[k], expected_x[k], delta=1e-12)
                    self.assertAlmostEqual(scan_curve.y[k], expected_y[k], delta=1e-12)
                # Verify real latch outputs differ from synthetic ±supply so
                # replacing y by decision * supply would fail the check above.
                self.assertTrue(
                    any(abs(abs(y) - _V) > 1e-9 for y in expected_y),
                    expected_y,
                )
                self.assertEqual(len(panel.references), 3)
                self.assertEqual(
                    [(r.axis, r.value, r.label) for r in panel.references[:2]],
                    [
                        (Side.Y, _V / 2, "+half supply"),
                        (Side.Y, -_V / 2, "−half supply"),
                    ],
                )
                anchor = panel.references[2]
                self.assertEqual((anchor.axis, anchor.label), (Side.X, ""))
                self.assertAlmostEqual(anchor.value, offset_v, delta=1e-15)
                (mk,) = panel.markers
                self.assertEqual((mk.field, mk.label, mk.y), ("offset", "offset", 0.0))
                self.assertAlmostEqual(mk.x, offset_v, delta=1e-15)
                self.assertEqual(
                    [(f.field, f.panel, f.axis) for f in figure.fields],
                    [("offset", 0, Side.X)],
                )
                self.assertIn("first change", figure.caption)
                self.assertNotIn("This call's bracket", figure.caption)
        # Every Quantity field of ComparatorOffsetResult is placed.
        descriptor = ComparatorOffsetResult.DESCRIPTOR
        assert descriptor is not None
        quantities = {
            f.name
            for f in descriptor.fields
            if f.message_type is not None
            and f.message_type.full_name == "ledare.Quantity"
        }
        self.assertEqual(quantities - {f.field for f in figure.fields}, set())

    def test_offset_figure_first_transition_and_bracket_caption(self) -> None:
        """`ComparatorOffset` takes the first negative-to-positive transition,
        anchors `offset` with an unlabelled vertical reference line, notes
        missing or undecided outputs that take part in the bracket, and fails
        extraction when decisions never change sign."""
        parameters = ComparatorOffsetParameters(
            span=Quantity(value=3.0, unit="V"), steps=4
        )
        _bound(parameters)
        fixture = Fixture(fixture_view(fixture_proto(_clocked(dac=False)), _PDK))
        measurement = ComparatorOffset()
        width = _T / 2 - _EDGE
        # Sample each of 4 cycles at its rising edge and evaluation end.
        t = np.array(
            [
                0.0,
                0.5 * _T,
                0.5 * _T + width,
                1.5 * _T,
                1.5 * _T + width,
                2.5 * _T,
                2.5 * _T + width,
                3.5 * _T,
                3.5 * _T + width,
                4.0 * _T,
            ]
        )
        inp_v = np.array([0.0, 0.0, 0.0, 1.0, 1.0, 2.0, 2.0, 3.0, 3.0, 3.0])

        def run_case(finals: tuple[float, float, float, float]) -> tuple[float, str]:
            outp = np.array(
                [
                    0.0,
                    0.0,
                    finals[0],
                    0.0,
                    finals[1],
                    0.0,
                    finals[2],
                    0.0,
                    finals[3],
                    finals[3],
                ]
            )
            zeros = np.zeros_like(t)
            res = Results(
                sessions=(
                    (
                        Result(
                            protocol_pb2.AnalysisResult(
                                sweep=protocol_pb2.Series(real=t.tolist()),
                                voltages=[
                                    protocol_pb2.Named(
                                        name="outp",
                                        values=protocol_pb2.Series(real=outp.tolist()),
                                    ),
                                    protocol_pb2.Named(
                                        name="outn",
                                        values=protocol_pb2.Series(real=zeros.tolist()),
                                    ),
                                    protocol_pb2.Named(
                                        name="inp",
                                        values=protocol_pb2.Series(real=inp_v.tolist()),
                                    ),
                                    protocol_pb2.Named(
                                        name="inn",
                                        values=protocol_pb2.Series(real=zeros.tolist()),
                                    ),
                                ],
                                ground="gnd",
                            )
                        ),
                    ),
                )
            )
            extracted = measurement.extract(parameters, fixture, res)
            figure = measurement.show(parameters, fixture, res, extracted)
            figure_lib.check(figure, extracted, "comparator_offset")
            offset_v = value_in(extracted.offset, "V")
            (panel,) = figure.panels
            x_refs = [r for r in panel.references if r.axis == Side.X]
            self.assertEqual(len(x_refs), 1)
            self.assertEqual(x_refs[0].label, "")
            self.assertAlmostEqual(x_refs[0].value, offset_v, delta=1e-15)
            return offset_v, figure.caption

        # Non-monotonic [-, +, -, +]: first transition at [0, 1] -> 0.5 V.
        offset_v, caption = run_case((-_V, _V, -_V, _V))
        self.assertAlmostEqual(offset_v, 0.5, delta=1e-15)
        self.assertIn("first change", caption)
        self.assertNotIn("last cycle that decides negative", caption)
        self.assertNotIn("This call's bracket", caption)

        # Undecided cycle inside bracket [-, 0, +, +] -> 1.0 V.
        offset_v, caption = run_case((-_V, 0.1, _V, _V))
        self.assertAlmostEqual(offset_v, 1.0, delta=1e-15)
        self.assertIn("This call's bracket passes over an undecided cycle.", caption)

        # Two undecided cycles inside bracket [-, 0, 0, +] -> 1.5 V (plural).
        offset_v, caption = run_case((-_V, 0.1, -0.1, _V))
        self.assertAlmostEqual(offset_v, 1.5, delta=1e-15)
        self.assertIn("This call's bracket passes over undecided cycles.", caption)

        # Missing (NaN) output as negative end [nan, +, +, +] -> 0.5 V.
        offset_v, caption = run_case((float("nan"), _V, _V, _V))
        self.assertAlmostEqual(offset_v, 0.5, delta=1e-15)
        self.assertIn("This call's bracket starts at a missing (NaN) output.", caption)

        # Both NaN negative end and undecided cycle inside bracket [nan, 0, +, +].
        offset_v, caption = run_case((float("nan"), 0.1, _V, _V))
        self.assertAlmostEqual(offset_v, 1.0, delta=1e-15)
        self.assertIn(
            "This call's bracket starts at a missing (NaN) output and passes "
            "over an undecided cycle.",
            caption,
        )

        # Missing / undecided outputs outside the bracket [nan, -, +, 0] -> 1.5 V.
        offset_v, caption = run_case((float("nan"), -_V, _V, 0.1))
        self.assertAlmostEqual(offset_v, 1.5, delta=1e-15)
        self.assertNotIn("This call's bracket", caption)

        # Never changes sign -> extraction raises (show is never called by the view).
        with self.assertRaisesRegex(ValueError, "never change from -1 to \\+1"):
            run_case((_V, _V, _V, _V))

    def test_the_offset_from_the_regeneration_s_start(self) -> None:
        """0 within a tenth of a microvolt for the symmetric latch, and the
        gate's source's voltage, negative, within 0.2 uV either way, of the
        inputs driven directly, each stage after a cycle at its highest
        input, and through the DAC, after one at its middle, where the
        DAC's top plates start."""
        for dac, warm_up in ((False, 1), (True, 0)):
            for source in (0.0, _GATE_SOURCE, -_GATE_SOURCE):
                with self.subTest(dac=dac, gate_source=source):
                    found = unpack(
                        measured(
                            "regeneration_offset",
                            _regeneration(warm_up),
                            _clocked(dac=dac, gate_source=source),
                            _PDK,
                        ),
                        RegenerationOffsetResult,
                    )
                    self.assertAlmostEqual(
                        value_in(found.offset, "V"),
                        -source,
                        delta=0.1e-6 if source == 0 else 0.2e-6,
                    )


# The directories of the sessions that the tests simulate, which the
# process keeps until it exits, and which `run` gives each program
# (decode.Kept).
_KEPT = Kept(prefix="comparator-latch-test-")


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
