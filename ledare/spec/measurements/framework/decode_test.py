# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests the runner's Rust raw-plot decoder (`decode.simulation_result`) and
probe walk (`decode.probed`) against `rawfile.py` and `simulator.probed`:

- ngspice's own plots across `Op`, `Dc`, `Ac`, `Tran` and `Noise` (real and
  complex), compared to the bit against `rawfile.read` + `simulator.Result`,
  as `raw_plot_test.py` holds `raw_plot`;
- decoder vector names held to the `save` lines the deck compiler writes;
- custom ground net (`vss`) returning read-only zeros without a stored series,
  missing vectors refused by the decoder, unsaved nets raising `KeyError`, and
  lazy array conversion in `_DecodedResult`;
- probes inside a multi-level extracted SPICE block (`DUT.mid`, `DUT.X1.mid`,
  `DUT.X1.X2.tail`, `DUT.X1.R1.b`) simulated in ngspice and compared to the
  bit;
- multi-stage search `advance` and `extract` receiving bit-identical values to
  `rawfile.read` on the same solver sessions.
"""

from __future__ import annotations

import math
import struct
import unittest

import numpy as np

from ledare.circuit import circuit_pb2
from ledare.pdk import pdk as pdk_lib
from ledare.quantity.quantity import Quantity
from ledare.schematic import parts
from ledare.schematic.schematic import Block, Netlist, ground, inp, out
from ledare.sim import kernel, rawfile, session_pb2
from ledare.sim.simulator import (
    Ac as SimAc,
)
from ledare.sim.simulator import (
    Dc as SimDc,
)
from ledare.sim.simulator import (
    Noise as SimNoise,
)
from ledare.sim.simulator import (
    Op as SimOp,
)
from ledare.sim.simulator import (
    Result as SimResult,
)
from ledare.sim.simulator import (
    SimulationError,
    _saved,
)
from ledare.sim.simulator import (
    Tran as SimTran,
)
from ledare.sim.simulator import (
    probed as py_probed,
)
from ledare.spec import data_run
from ledare.spec.conditions import Condition, nominal
from ledare.spec.measurements import protocol_pb2
from ledare.spec.measurements.framework.compile_rust import compile_responses
from ledare.spec.measurements.framework.decode import fixture_view, simulation_result
from ledare.spec.measurements.framework.decode import probed as rust_probed
from ledare.spec.measurements.framework.protocol import (
    condition_proto,
    fixture_proto,
)
from ledare.spec.measurements.library.amplifier_offset_pb2 import (
    AmplifierOffsetParameters,
    AmplifierOffsetResult,
)
from ledare.spec.measurements.measurement_type import (
    Ac,
    Dc,
    Done,
    Fixture,
    Noise,
    Op,
    Result,
    Results,
    Simulation,
    Step,
    Tran,
    drive,
)
from ledare.spec.measurements.protocol import (
    ProtocolError,
    pack,
    results_of,
    simulation_proto,
    unpack,
)
from ledare.spec.measurements.roles_pb2 import Net
from ledare.spec.preparation_pb2 import PreparedSession, WorkflowState

_PDK = pdk_lib.load("gf180mcuD")


def _compile_one(
    bench: Block,
    condition: Condition,
    simulation: Simulation,
) -> protocol_pb2.PlannedSimulation:
    """Compiles one `Simulation` of `bench` at `condition` through the Rust
    deck compiler."""
    compiled = compile_responses(
        protocol_pb2.CompileInputs(
            pdk=_PDK.descriptor,
            fixtures={"bench": fixture_proto(bench)},
            calls=[
                protocol_pb2.CompileCall(
                    id="c",
                    fixture="bench",
                    condition=condition_proto(condition),
                )
            ],
        ),
        protocol_pb2.Responses(
            responses=[
                protocol_pb2.Response(
                    id="c",
                    planned=protocol_pb2.Planned(plans=[simulation_proto(simulation)]),
                )
            ]
        ),
    )
    (resp,) = compiled.responses
    assert resp.WhichOneof("outcome") == "planned", resp
    (sim,) = resp.planned.simulations
    return sim


def _halves() -> Block:
    """A resistor divider with a dotted internal net `R1.b`."""
    netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    netlist.add("R1", parts.resistor(1e3), a="a", b="R1.b")
    netlist.add("R2", parts.resistor(2e3), a="R1.b", b="y")
    return netlist.build("halves", [inp("a"), out("y")])


def _nested_dut() -> Block:
    """A two-level hierarchy `DUT` -> `X1` -> `R1.b`."""
    netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    netlist.add("X1", _halves(), a="a", y="y")
    return netlist.build("nested", [inp("a"), out("y")])


def _extracted_multilevel_dut() -> Block:
    """An extracted SPICE subcircuit keeping schematic net names at 1, 2 and 3
    levels (`mid`, `XX1.mid`, `XX1.XX2.tail`) plus a dotted net `XX1.R1.b`."""
    spice = (
        ".subckt top_extracted a y\n"
        "R0 a mid 1000\n"
        "R1 mid XX1.mid 1000\n"
        "R2 XX1.mid XX1.XX2.tail 1000\n"
        "R3 XX1.XX2.tail XX1.R1.b 1000\n"
        "R4 XX1.R1.b y 1000\n"
        "C0 XX1.XX2.tail y 1p\n"
        ".ends\n"
    )
    module = circuit_pb2.Module(
        name="top_extracted",
        kind=circuit_pb2.Module.TESTBENCH,
        ports=[
            circuit_pb2.Port(
                name="a",
                direction=circuit_pb2.Port.INPUT,
                role=circuit_pb2.Port.SIGNAL,
            ),
            circuit_pb2.Port(
                name="y",
                direction=circuit_pb2.Port.OUTPUT,
                role=circuit_pb2.Port.SIGNAL,
            ),
        ],
        external_spice=circuit_pb2.ExternalSpice(subckt="top_extracted", spice=spice),
    )
    return Block(circuit_pb2.Package(top=module.name, modules=[module]))


def _rc_bench(dut: Block, *, ground_name: str = "gnd") -> Block:
    """A testbench driving `dut` with a voltage source (DC, AC and sine) and
    an independent current source, loaded by an RC to `ground_name`."""
    netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    netlist.add(
        "VIN",
        parts.vsource(1.0, ac=1.0, transient=parts.sine(1.0, 0.5, 1e6)),
        p="in",
        n=ground_name,
    )
    netlist.add("IB", parts.isource(1e-6), p="in", n=ground_name)
    netlist.add("DUT", dut, a="in", y="out")
    netlist.add("RLOAD", parts.resistor(10e3), a="out", b=ground_name)
    netlist.add("CLOAD", parts.capacitor(10e-12), a="out", b=ground_name)
    return netlist.build("rc_bench", [ground(ground_name)])


def _save_vectors(deck: str) -> set[str]:
    """Every vector listed on `save ...` lines in `deck` before the operating
    point capture (`destroy all`), lowercased."""
    saved: set[str] = set()
    for line in deck.splitlines():
        if line.strip() == "destroy all":
            break
        if line.startswith("save "):
            saved.update(token.lower() for token in line.split()[1:])
    return saved


def _assert_same_array(
    test: unittest.TestCase,
    got: np.ndarray,
    want: np.ndarray,
    label: str,
) -> None:
    test.assertEqual(got.dtype, want.dtype, label)
    test.assertEqual(got.shape, want.shape, label)
    test.assertFalse(got.flags.writeable, f"{label} must be read-only")
    test.assertEqual(got.tobytes(), want.tobytes(), f"{label} differs in bits")


class DecoderParityTest(unittest.TestCase):
    def test_decoder_matches_rawfile_across_all_analyses_on_ngspice_plots(
        self,
    ) -> None:
        """Op, Dc, Ac (complex), Tran and Noise plots from ngspice decode
        bit-for-bit identically to `rawfile.read` + `simulator.Result`, and
        the decoder's expected vectors match the deck compiler's `save` lines."""
        bench = _rc_bench(_nested_dut())
        fixture = fixture_proto(bench)
        (condition,) = nominal.resolve(_PDK)
        analyses = (
            Op(),
            Dc("VIN", 0.0, 1.0, 0.2),
            Ac(1e3, 1e8, 5),
            Tran(20e-9, 1e-6),
            Noise("out", "VIN", 1e3, 1e8, 5),
        )
        sim_analyses = (
            SimOp(),
            SimDc("VIN", 0.0, 1.0, 0.2),
            SimAc(1e3, 1e8, 5),
            SimTran(20e-9, 1e-6),
            SimNoise("out", "VIN", 1e3, 1e8, 5),
        )
        probes = ("DUT.X1.R1.b",)
        compiled = _compile_one(
            bench,
            condition,
            Simulation(analyses=analyses, probes=probes),
        )
        # Hold the decoder's expected vector names to the deck compiler's save lines:
        # every non-noise vector saved by a non-noise simulation matches the
        # lookup's nets, sources and probes, and the combined simulation also
        # saves the two noise spectra.
        non_noise_compiled = _compile_one(
            bench,
            condition,
            Simulation(analyses=(Op(),), probes=probes),
        )
        expected_saved = {v.lower() for v in _saved(bench, probes, _PDK.descriptor)}
        self.assertEqual(_save_vectors(non_noise_compiled.request.deck), expected_saved)
        self.assertTrue(
            (expected_saved | {"onoise_spectrum", "inoise_spectrum"}).issubset(
                _save_vectors(compiled.request.deck)
            )
        )
        self.assertEqual(list(compiled.probes), list(probes))

        ngspice, environment = kernel.ngspice()
        raw_session = kernel.execute(
            compiled.request,
            pdk_lib.models_root(_PDK),
            ngspice,
            environment,
            timeout=120,
        )
        decoded_sim = simulation_result(
            compiled.session,
            raw_session,
            fixture,
            _PDK.descriptor,
            compiled.probes,
        )
        decoded_results = results_of([decoded_sim], WorkflowState()).sessions[0]
        waveforms = {w.name: w.raw for w in raw_session.waveforms}

        self.assertEqual(len(decoded_results), len(analyses))
        for index, (sim_analysis, got) in enumerate(
            zip(sim_analyses, decoded_results, strict=True)
        ):
            raw_bytes = waveforms[f"{compiled.session.seed}_{index}.raw"]
            (plot,) = rawfile.read(raw_bytes)
            want = SimResult(sim_analysis, plot)
            tag = type(sim_analysis).__name__
            _assert_same_array(self, got.x, want.x, f"{tag}.x")
            if isinstance(sim_analysis, SimNoise):
                _assert_same_array(self, got.onoise, want.onoise, "Noise.onoise")
                _assert_same_array(self, got.inoise, want.inoise, "Noise.inoise")
                _assert_same_array(self, got.v("gnd"), want.v("gnd"), "Noise.v(gnd)")
                _assert_same_array(self, got.v("GND"), want.v("gnd"), "Noise.v(GND)")
                with self.assertRaises(KeyError):
                    got.v("gnd", inside=("DUT",))
                with self.assertRaises(KeyError):
                    got.v("out")
                with self.assertRaises(KeyError):
                    got.i("VIN")
                with self.assertRaises(KeyError):
                    got.v("R1.b", inside=("DUT", "X1"))
            else:
                for net in ("in", "out", "gnd"):
                    _assert_same_array(self, got.v(net), want.v(net), f"{tag}.v({net})")
                _assert_same_array(self, got.i("VIN"), want.i("VIN"), f"{tag}.i(VIN)")
                _assert_same_array(
                    self,
                    got.v("R1.b", inside=("DUT", "X1")),
                    want.v("R1.b", inside=("DUT", "X1")),
                    f"{tag}.probe",
                )
                self.assertEqual(got.scalar_v("out"), want.scalar_v("out"))
                self.assertEqual(got.scalar_i("VIN"), want.scalar_i("VIN"))
                with self.assertRaises(KeyError):
                    _ = got.onoise
                with self.assertRaises(KeyError):
                    _ = got.inoise

    def test_custom_ground_and_lazy_conversion(self) -> None:
        """A fixture whose ground is `vss` has no voltage series for `vss`,
        gives read-only zeros for `v("vss")`, raises `KeyError` for unsaved
        nets, and converts each `Series` lazily on first read."""
        bench = _rc_bench(_halves(), ground_name="vss")
        fixture = fixture_proto(bench)
        (condition,) = nominal.resolve(_PDK)
        compiled = _compile_one(
            bench,
            condition,
            Simulation(analyses=(Tran(50e-9, 1e-6),)),
        )
        ngspice, environment = kernel.ngspice()
        raw_session = kernel.execute(
            compiled.request,
            pdk_lib.models_root(_PDK),
            ngspice,
            environment,
            timeout=120,
        )
        decoded_sim = simulation_result(
            compiled.session, raw_session, fixture, _PDK.descriptor
        )
        (analysis_msg,) = decoded_sim.analyses
        self.assertEqual(analysis_msg.ground, "vss")
        self.assertNotIn("vss", [n.name for n in analysis_msg.voltages])

        (tran,) = results_of([decoded_sim], WorkflowState()).sessions[0]
        assert isinstance(tran, Result)
        # Nothing converted until read.
        self.assertIsNone(tran._x)
        self.assertEqual(tran._voltage_arrays, {})
        self.assertEqual(tran._current_arrays, {})

        # Reading only `v("out")` converts only `"out"`.
        vout = tran.v("out")
        self.assertEqual(set(tran._voltage_arrays), {"out"})
        self.assertEqual(tran._current_arrays, {})
        self.assertIsNone(tran._x)
        self.assertIs(tran.v("out"), vout)

        # Ground `vss` gives read-only zeros of sweep length; `gnd` and unsaved
        # nets raise `KeyError`.
        vss = tran.v("vss")
        self.assertEqual(len(vss), len(tran.x))
        self.assertTrue(np.all(vss == 0.0))
        self.assertFalse(vss.flags.writeable)
        with self.assertRaises(KeyError):
            tran.v("gnd")
        with self.assertRaises(KeyError):
            tran.v("unsaved_net")

    def test_extracted_multilevel_probes_match_rawfile_on_ngspice(self) -> None:
        """Probes inside an extracted block at 1, 2 and 3 levels (and a dotted
        net at level 2) decode from real ngspice Op and Ac plots identically to
        `rawfile.read`."""
        bench = _rc_bench(_extracted_multilevel_dut())
        fixture = fixture_proto(bench)
        (condition,) = nominal.resolve(_PDK)
        probes = ("DUT.mid", "DUT.X1.mid", "DUT.X1.X2.tail", "DUT.X1.R1.b")
        analyses = (Op(), Ac(1e3, 1e7, 5))
        sim_analyses = (SimOp(), SimAc(1e3, 1e7, 5))
        compiled = _compile_one(
            bench,
            condition,
            Simulation(analyses=analyses, probes=probes),
        )
        ngspice, environment = kernel.ngspice()
        raw_session = kernel.execute(
            compiled.request,
            pdk_lib.models_root(_PDK),
            ngspice,
            environment,
            timeout=120,
        )
        decoded_sim = simulation_result(
            compiled.session,
            raw_session,
            fixture,
            _PDK.descriptor,
            compiled.probes,
        )
        decoded_results = results_of([decoded_sim], WorkflowState()).sessions[0]
        waveforms = {w.name: w.raw for w in raw_session.waveforms}

        for index, (sim_analysis, got) in enumerate(
            zip(sim_analyses, decoded_results, strict=True)
        ):
            (plot,) = rawfile.read(waveforms[f"{compiled.session.seed}_{index}.raw"])
            want = SimResult(sim_analysis, plot)
            for path in probes:
                resolved = rust_probed(bench.package, path, _PDK.descriptor)
                self.assertEqual(resolved, py_probed(bench, path, _PDK.descriptor))
                _assert_same_array(
                    self,
                    got.v(resolved.net, inside=resolved.inside),
                    want.v(resolved.net, inside=resolved.inside),
                    f"{type(sim_analysis).__name__}.{path}",
                )

    def test_probed_rust_matches_python_on_unit_cases(self) -> None:
        """Rust `probed` agrees with Python `simulator.probed` on schematic,
        nested, dotted, extracted, and refused probe paths."""
        cases: list[tuple[Block, tuple[str, ...]]] = [
            (
                _rc_bench(_halves()),
                ("DUT.R1.b", "DUT.X9.mid", "out", "DUT", "DUT.y"),
            ),
            (
                _rc_bench(_nested_dut()),
                ("DUT.X1.R1.b", "DUT.X1", "DUT.X1.y", "DUT.X9.R1.b"),
            ),
            (
                _rc_bench(_extracted_multilevel_dut()),
                (
                    "DUT.mid",
                    "DUT.X1.mid",
                    "DUT.X1.X2.tail",
                    "DUT.X1.R1.b",
                    "DUT.y",
                    "DUT.R0",
                    "DUT.X1.nope",
                    "DUT",
                    "out",
                ),
            ),
        ]
        for bench, paths in cases:
            for path in paths:
                with self.subTest(bench=bench.name, path=path):
                    py_err: Exception | None = None
                    try:
                        py_res = py_probed(bench, path, _PDK.descriptor)
                    except SimulationError as error:
                        py_err = error
                        py_res = None
                    rust_err: Exception | None = None
                    try:
                        rust_res = rust_probed(bench.package, path, _PDK.descriptor)
                    except ProtocolError as error:
                        rust_err = error
                        rust_res = None
                    self.assertEqual(
                        py_err is None, rust_err is None, (py_err, rust_err)
                    )
                    if py_res is not None:
                        self.assertEqual(rust_res, py_res)

    def test_search_advances_and_extractions_match_rawfile_bits(self) -> None:
        """A two-stage search run through `data_run.answered_alone` sees the
        exact same IEEE-754 float64 bits in both `advance` and `extract` as
        `rawfile.read` + `simulator.Result` on the same ngspice sessions."""
        seen: dict[str, tuple[bytes, bytes, bytes, bytes]] = {}

        class _RecordingSearch:
            parameters = AmplifierOffsetParameters
            result = AmplifierOffsetResult
            max_stages = 2

            def plan(
                self,
                parameters: AmplifierOffsetParameters,
                fixture: Fixture,
            ) -> Step:
                return Step(
                    (
                        Simulation(
                            analyses=(Op(),),
                            probes=("DUT.X1.R1.b",),
                            drives=(drive("VIN", 1.0),),
                        ),
                    ),
                    Quantity(value=1.0, unit="V"),
                )

            def advance(
                self,
                parameters: AmplifierOffsetParameters,
                fixture: Fixture,
                results: Results,
            ) -> Step | Done:
                (op,) = results.sessions[0]
                state = results.state
                assert isinstance(state, Quantity)
                if state.value == 1.0:
                    seen["stage1"] = (
                        op.x.tobytes(),
                        op.v("out").tobytes(),
                        op.i("VIN").tobytes(),
                        op.v("R1.b", inside=("DUT", "X1")).tobytes(),
                    )
                    return Step(
                        (
                            Simulation(
                                analyses=(Dc("VIN", 0.0, 1.0, 0.5),),
                                probes=("DUT.X1.R1.b",),
                            ),
                        ),
                        Quantity(value=2.0, unit="V"),
                    )
                seen["stage2_advance"] = (
                    op.x.tobytes(),
                    op.v("out").tobytes(),
                    op.i("VIN").tobytes(),
                    op.v("R1.b", inside=("DUT", "X1")).tobytes(),
                )
                return Done(Quantity(value=2.0, unit="V"))

            def extract(
                self,
                parameters: AmplifierOffsetParameters,
                fixture: Fixture,
                results: Results,
            ) -> AmplifierOffsetResult:
                (dc,) = results.sessions[0]
                seen["stage2_extract"] = (
                    dc.x.tobytes(),
                    dc.v("out").tobytes(),
                    dc.i("VIN").tobytes(),
                    dc.v("R1.b", inside=("DUT", "X1")).tobytes(),
                )
                return AmplifierOffsetResult(
                    offset=Quantity(value=float(dc.v("out")[-1]), unit="V")
                )

        bench = _rc_bench(_nested_dut())
        fixture = fixture_proto(bench)
        (condition,) = nominal.resolve(_PDK)
        planned_calls = data_run.PlannedCalls(
            requests=protocol_pb2.Requests(
                views={"bench": fixture_view(fixture, _PDK.descriptor)},
                requests=[
                    protocol_pb2.Request(
                        id="search",
                        parameters=pack(
                            AmplifierOffsetParameters(
                                inp=Net(name="in"), held=Net(name="out")
                            )
                        ),
                        fixture="bench",
                        plan=protocol_pb2.Plan(),
                    )
                ],
            ),
            compile_inputs=protocol_pb2.CompileInputs(
                pdk=_PDK.descriptor,
                fixtures={"bench": fixture},
                calls=[
                    protocol_pb2.CompileCall(
                        id="search",
                        fixture="bench",
                        condition=condition_proto(condition),
                    )
                ],
            ),
        )
        answered = data_run.answered_alone(_RecordingSearch, planned_calls, _PDK)
        self.assertEqual(answered["search"].WhichOneof("outcome"), "result", answered)
        self.assertEqual(seen["stage2_advance"], seen["stage2_extract"])

        # Compare both stages against rawfile.read directly.
        ngspice, environment = kernel.ngspice()
        for label, sim, sim_analysis in (
            (
                "stage1",
                Simulation(
                    analyses=(Op(),),
                    probes=("DUT.X1.R1.b",),
                    drives=(drive("VIN", 1.0),),
                ),
                SimOp(),
            ),
            (
                "stage2_extract",
                Simulation(
                    analyses=(Dc("VIN", 0.0, 1.0, 0.5),),
                    probes=("DUT.X1.R1.b",),
                ),
                SimDc("VIN", 0.0, 1.0, 0.5),
            ),
        ):
            compiled = _compile_one(bench, condition, sim)
            raw_session = kernel.execute(
                compiled.request,
                pdk_lib.models_root(_PDK),
                ngspice,
                environment,
                timeout=120,
            )
            raw_bytes = next(
                w.raw for w in raw_session.waveforms if w.name == "0_0.raw"
            )
            (plot,) = rawfile.read(raw_bytes)
            want = SimResult(sim_analysis, plot)
            expected = (
                want.x.tobytes(),
                want.v("out").tobytes(),
                want.i("VIN").tobytes(),
                want.v("R1.b", inside=("DUT", "X1")).tobytes(),
            )
            self.assertEqual(seen[label], expected, label)
        extracted = unpack(answered["search"].result, AmplifierOffsetResult)
        self.assertAlmostEqual(extracted.offset.value, 10.0 / 13.0, places=6)

    def test_long_main_line_net_saved_and_missing_refused(self) -> None:
        """The deck compiler writes `_saved(...)` straight onto its main `save`
        line with no 500-character filter (`_saves` only filters extra noise
        and operating-point capture vectors). A >500-char main-line vector is
        therefore decoded when present and refused when missing, while an
        unprobed >500-char internal net (not on the main `save` line) is
        omitted and raises `KeyError` on read."""
        long_net = "n" * 500
        long_inner = "i" * 500
        inner_dut = Netlist(kind=circuit_pb2.Module.TESTBENCH)
        inner_dut.add("R1", parts.resistor(1e3), a="a", b=long_inner)
        inner_dut.add("R2", parts.resistor(1e3), a=long_inner, b="y")
        dut = inner_dut.build("long_inner_dut", [inp("a"), out("y")])

        tb = Netlist(kind=circuit_pb2.Module.TESTBENCH)
        tb.add("VOUT", parts.vsource(1.0), p="out", n="gnd")
        tb.add("RLONG", parts.resistor(1e3), a="out", b=long_net)
        tb.add("RSHUNT", parts.resistor(1e3), a=long_net, b="gnd")
        tb.add("DUT", dut, a="out", y="gnd")
        bench = tb.build("long_net_tb", [ground("gnd")])
        fixture = fixture_proto(bench)
        (condition,) = nominal.resolve(_PDK)
        compiled = _compile_one(
            bench,
            condition,
            Simulation(analyses=(Op(),)),
        )
        # Main `save` line contains `v(<long_net>)` (>500 chars) without filtering.
        self.assertIn(f"v({long_net})", compiled.request.deck)
        # `_saves` drops the >500-char capture extra `v(xDUT.<long_inner>)`.
        self.assertNotIn(f"v(xDUT.{long_inner})", compiled.request.deck)
        ngspice, environment = kernel.ngspice()

        # 1. With the real compiled deck, ngspice saves the 503-char main-line
        # vector; the decoder decodes it bit-for-bit identically to `rawfile`,
        # does not require the unprobed >500-char inner net, and raises
        # `KeyError` when reading that unprobed net.
        saved_session = kernel.execute(
            compiled.request,
            pdk_lib.models_root(_PDK),
            ngspice,
            environment,
            timeout=120,
        )
        decoded_saved = simulation_result(
            compiled.session, saved_session, fixture, _PDK.descriptor
        )
        (got_saved,) = results_of([decoded_saved], WorkflowState()).sessions[0]
        raw_saved = next(w.raw for w in saved_session.waveforms if w.name == "0_0.raw")
        (plot_saved,) = rawfile.read(raw_saved)
        want_saved = SimResult(SimOp(), plot_saved)

        _assert_same_array(self, got_saved.v("out"), want_saved.v("out"), "saved.out")
        _assert_same_array(
            self, got_saved.v(long_net), want_saved.v(long_net), "saved.long_net"
        )
        self.assertAlmostEqual(got_saved.scalar_v(long_net), 0.5, places=12)
        with self.assertRaises(KeyError):
            want_saved.v(long_inner, inside=("DUT",))
        with self.assertRaises(KeyError):
            got_saved.v(long_inner, inside=("DUT",))

        # 2. If the >500-char main-line vector is missing from the raw plot,
        # the decoder refuses the plot rather than silently omitting it.
        stripped_request = session_pb2.SessionRequest()
        stripped_request.CopyFrom(compiled.request)
        stripped_request.deck = stripped_request.deck.replace(
            f" v({long_net})", ""
        ).replace(f"v({long_net}) ", "")
        missing_session = kernel.execute(
            stripped_request,
            pdk_lib.models_root(_PDK),
            ngspice,
            environment,
            timeout=120,
        )
        missing_session.request_digest = compiled.session.digest
        with self.assertRaisesRegex(
            ProtocolError, f"has no vector 'v\\({long_net}\\)'"
        ):
            simulation_result(
                compiled.session, missing_session, fixture, _PDK.descriptor
            )

    def test_case_insensitive_reads_and_probe_boundary(self) -> None:
        """`_DecodedResult` matches `simulator.Result`'s case-insensitive reads
        on nets, sources and probes, and preserves the boundary between
        `inside` instances and dotted net names."""
        bench = _rc_bench(_extracted_multilevel_dut())
        fixture = fixture_proto(bench)
        (condition,) = nominal.resolve(_PDK)
        probes = ("DUT.X1.mid", "DUT.X1.R1.b")
        compiled = _compile_one(
            bench,
            condition,
            Simulation(analyses=(Op(),), probes=probes),
        )
        ngspice, environment = kernel.ngspice()
        raw_session = kernel.execute(
            compiled.request,
            pdk_lib.models_root(_PDK),
            ngspice,
            environment,
            timeout=120,
        )
        decoded_sim = simulation_result(
            compiled.session,
            raw_session,
            fixture,
            _PDK.descriptor,
            compiled.probes,
        )
        (got,) = results_of([decoded_sim], WorkflowState()).sessions[0]
        raw_bytes = next(w.raw for w in raw_session.waveforms if w.name == "0_0.raw")
        (plot,) = rawfile.read(raw_bytes)
        want = SimResult(SimOp(), plot)

        # Case-insensitive reads match the old reader.
        _assert_same_array(self, got.v("OUT"), want.v("OUT"), "v(OUT)")
        _assert_same_array(self, got.i("vin"), want.i("vin"), "i(vin)")
        _assert_same_array(
            self,
            got.v("MID", inside=("dut", "x1")),
            want.v("MID", inside=("dut", "x1")),
            "v(MID, inside=(dut, x1))",
        )
        _assert_same_array(
            self,
            got.v("r1.B", inside=("dut", "x1")),
            want.v("r1.B", inside=("dut", "x1")),
            "v(r1.B, inside=(dut, x1))",
        )
        # Boundary between `inside` and `net` is preserved:
        # `DUT.X1.mid` is `inside=("DUT", "X1"), net="mid"`, NOT `inside=("DUT",), net="X1.mid"`.
        with self.assertRaises(KeyError):
            want.v("X1.mid", inside=("DUT",))
        with self.assertRaises(KeyError):
            got.v("X1.mid", inside=("DUT",))
        # `DUT.X1.R1.b` is `inside=("DUT", "X1"), net="R1.b"`, NOT `inside=("DUT", "X1", "R1"), net="b"`.
        with self.assertRaises(KeyError):
            want.v("b", inside=("DUT", "X1", "R1"))
        with self.assertRaises(KeyError):
            got.v("b", inside=("DUT", "X1", "R1"))

    def test_duplicate_raw_vector_names_and_sweep_pick_last_column(self) -> None:
        """Duplicate lowercased variable names in a raw plot (including the
        first variable used for `x`) select the last column, matching
        `rawfile.read` + `simulator.Result`."""
        bench = _rc_bench(_halves())
        fixture = fixture_proto(bench)
        variables = [
            ("frequency", "frequency"),
            ("v(in)", "voltage"),
            ("v(out)", "voltage"),
            ("i(vvin)", "current"),
            ("V(OUT)", "voltage"),
            ("FREQUENCY", "frequency"),
        ]
        values = [
            1.0,
            1.0,
            10.0,
            -1e-3,
            20.0,
            100.0,
            2.0,
            1.0,
            11.0,
            -2e-3,
            21.0,
            200.0,
        ]
        header = (
            "Title: test\n"
            "Date: Thu Jan 1 00:00:00 1970\n"
            "Plotname: AC Analysis\n"
            "Flags: real\n"
            f"No. Variables: {len(variables)}\n"
            "No. Points: 2\n"
            "Variables:\n"
            + "".join(
                f"\t{idx}\t{name}\t{kind}\n"
                for idx, (name, kind) in enumerate(variables)
            )
            + "Binary:\n"
        ).encode("ascii")
        raw_bytes = header + struct.pack(f"<{len(values)}d", *values)
        session = PreparedSession(
            digest="dup",
            seed=0,
            commands=["ac dec 1 1 2"],
            plot_prefixes=[SimAc.plot_prefix],
        )
        raw_session = session_pb2.SessionResult(
            request_digest="dup",
            waveforms=[session_pb2.Waveform(name="0_0.raw", raw=raw_bytes)],
        )
        decoded_sim = simulation_result(session, raw_session, fixture)
        (got,) = results_of([decoded_sim], WorkflowState()).sessions[0]
        (plot,) = rawfile.read(raw_bytes)
        want = SimResult(SimAc(1.0, 2.0, 1), plot)

        _assert_same_array(self, got.x, want.x, "dup.x")
        _assert_same_array(self, got.v("out"), want.v("out"), "dup.v(out)")
        self.assertEqual(got.x.tolist(), [100.0, 200.0])
        self.assertEqual(got.v("out").tolist(), [20.0, 21.0])

    def test_complex_sweep_matches_rawfile_bits_on_edge_cases(self) -> None:
        """Complex sweeps match `rawfile.read` + `simulator.Result.x` bit-for-bit
        across signed zeros, infinities and NaNs, including `(-0.0, +0.0)` and
        `(42.0, NaN)`."""
        bench = _rc_bench(_halves())
        fixture = fixture_proto(bench)
        atoms = (0.0, -0.0, 1.0, -1.0, 42.0, float("inf"), float("-inf"), float("nan"))
        pairs = [(re, im) for re in atoms for im in atoms]
        variables = [
            ("frequency", "frequency"),
            ("v(in)", "voltage"),
            ("v(out)", "voltage"),
            ("i(vvin)", "current"),
        ]
        packed: list[float] = []
        for re, im in pairs:
            packed.extend([re, im, 1.0, 0.0, re, im, -1e-3, 0.0])
        header = (
            "Title: test\n"
            "Date: Thu Jan 1 00:00:00 1970\n"
            "Plotname: AC Analysis\n"
            "Flags: complex\n"
            f"No. Variables: {len(variables)}\n"
            f"No. Points: {len(pairs)}\n"
            "Variables:\n"
            + "".join(
                f"\t{idx}\t{name}\t{kind}\n"
                for idx, (name, kind) in enumerate(variables)
            )
            + "Binary:\n"
        ).encode("ascii")
        raw_bytes = header + struct.pack(f"<{len(packed)}d", *packed)
        session = PreparedSession(
            digest="cx",
            seed=0,
            commands=["ac dec 1 1 2"],
            plot_prefixes=[SimAc.plot_prefix],
        )
        raw_session = session_pb2.SessionResult(
            request_digest="cx",
            waveforms=[session_pb2.Waveform(name="0_0.raw", raw=raw_bytes)],
        )
        decoded_sim = simulation_result(session, raw_session, fixture)
        (got,) = results_of([decoded_sim], WorkflowState()).sessions[0]
        (plot,) = rawfile.read(raw_bytes)
        want = SimResult(SimAc(1.0, 2.0, 1), plot)

        self.assertEqual(got.x.dtype, want.x.dtype)
        self.assertEqual(got.x.tobytes(), want.x.tobytes())
        self.assertEqual(got.v("out").tobytes(), want.v("out").tobytes())
        # Verify the two specifically flagged edge pairs explicitly (selecting
        # `(-0.0, +0.0)` via `math.copysign`, since `-0.0 == 0.0` in Python):
        neg_zero_idx = next(
            i
            for i, (r, im) in enumerate(pairs)
            if r == 0.0
            and math.copysign(1.0, r) < 0.0
            and im == 0.0
            and math.copysign(1.0, im) > 0.0
        )
        self.assertEqual(neg_zero_idx, len(atoms))
        self.assertEqual(
            got.x[neg_zero_idx : neg_zero_idx + 1].tobytes(),
            want.x[neg_zero_idx : neg_zero_idx + 1].tobytes(),
        )
        self.assertEqual(
            got.x[neg_zero_idx : neg_zero_idx + 1].tobytes(),
            np.array([0.0], dtype=np.float64).tobytes(),
        )
        nan_imag_idx = next(
            i for i, (r, im) in enumerate(pairs) if r == 42.0 and np.isnan(im)
        )
        self.assertTrue(np.isnan(got.x[nan_imag_idx]))

    def test_fixture_view_matches_testbench_and_resolves_probes(self) -> None:
        """`decode.fixture_view` exposes top-module nets, ground, voltage
        sources (excluding current sources), and deduplicated sorted probes
        across schematic and multi-level extracted SPICE blocks."""
        bench = _rc_bench(_extracted_multilevel_dut(), ground_name="vss")
        fixture = fixture_proto(bench)
        view = fixture_view(
            fixture,
            _PDK.descriptor,
            ("DUT.X1.X2.tail", "DUT.mid", "DUT.X1.R1.b", "DUT.mid"),
        )
        self.assertEqual(list(view.nets), list(bench.module.netlist.nets))
        self.assertEqual(view.ground, "vss")
        self.assertEqual([source.name for source in view.sources], ["VIN"])
        (vin,) = view.sources
        self.assertEqual((vin.p, vin.n), ("in", "vss"))
        self.assertEqual(vin.value.dc, 1.0)
        self.assertEqual(vin.value.ac_magnitude, 1.0)
        self.assertEqual(vin.value.sine.frequency_hz, 1e6)
        self.assertEqual(
            [(p.path, list(p.inside), p.net) for p in view.probes],
            [
                ("DUT.X1.R1.b", ["DUT", "X1"], "R1.b"),
                ("DUT.X1.X2.tail", ["DUT", "X1", "X2"], "tail"),
                ("DUT.mid", ["DUT"], "mid"),
            ],
        )
        with self.assertRaisesRegex(ProtocolError, "has no net"):
            fixture_view(fixture, _PDK.descriptor, ("DUT.no_such_net",))
        with self.assertRaisesRegex(ProtocolError, "is a port"):
            fixture_view(fixture, _PDK.descriptor, ("DUT.a",))


if __name__ == "__main__":
    unittest.main()
