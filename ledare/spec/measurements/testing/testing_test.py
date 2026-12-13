# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests for the public measurement-testing facade (`testing.py`):

- `SimulateTest`: each simulation runs afresh into a session of its own among
  the kept directories, readable in process (`results_of`), and a deck changed
  under its digest is simulated and refused rather than reused.
- `AnalysisResultTest`: `analysis_result`, `plot_reader`, and
  `results_directories` for real, complex (AC), and noise analyses; dotted
  probe nets; duplicate and invalid input refusals; bit-for-bit survival of
  signed zeros, infinities, and NaN payloads; identical in-process and
  subprocess program responses; independent multiple results in one test; and
  clean failure with atomic staging-directory publish.
"""

from __future__ import annotations

import math
import struct
import unittest
from pathlib import Path
from typing import Any
from unittest import mock

import numpy as np

from ledare.circuit import circuit_pb2
from ledare.pdk import testing as pdk_testing
from ledare.quantity.quantity import Quantity, value_in
from ledare.runfiles import own_path
from ledare.schematic.schematic import inp, out
from ledare.sim import kernel, session_pb2, session_testing
from ledare.spec import preparation_pb2
from ledare.spec.conditions import nominal
from ledare.spec.measurements import (
    harness,
    program,
    protocol,
    protocol_pb2,
    roles_pb2,
)
from ledare.spec.measurements.framework.measured import compiled
from ledare.spec.measurements.framework.protocol import condition_proto, fixture_proto
from ledare.spec.measurements.library.low_pass_response import LowPassResponse
from ledare.spec.measurements.library.low_pass_response_pb2 import (
    LowPassResponseParameters,
    LowPassResponseResult,
)
from ledare.spec.measurements.library.output_noise import OutputNoise
from ledare.spec.measurements.library.output_noise_pb2 import (
    OutputNoiseParameters,
    OutputNoiseResult,
)
from ledare.spec.measurements.measurement_type import (
    Ac,
    Dc,
    Noise,
    Op,
    Result,
    Simulation,
    Tran,
)
from ledare.spec.measurements.protocol import simulation_proto
from ledare.spec.measurements.testdata.reading import Reading
from ledare.spec.measurements.testdata.reading_pb2 import (
    ReadingParameters,
    ReadingResult,
    ReadingState,
)
from ledare.spec.measurements.testing import testing

_READING_PROGRAM = own_path("ledare/spec/measurements/testdata/reading_program")
_LOW_PASS_PROGRAM = own_path(
    "ledare/spec/measurements/library/low_pass_response_program"
)
_OUTPUT_NOISE_PROGRAM = own_path(
    "ledare/spec/measurements/library/output_noise_program"
)


def _divider() -> testing.Block:
    """VIN of 1.5 V into two equal resistors, `out` between them."""
    netlist = testing.Netlist(kind=circuit_pb2.Module.TESTBENCH)
    netlist.add("VIN", testing.parts.vsource(1.5), p="in", n="gnd")
    netlist.add("R1", testing.parts.resistor(1e3), a="in", b="out")
    netlist.add("R2", testing.parts.resistor(1e3), a="out", b="gnd")
    return netlist.build("divider", [testing.ground("gnd")])


def _planned(bench: testing.Block) -> protocol_pb2.PlannedSimulation:
    """An operating point of `bench`, compiled at the facade's PDK's nominal
    condition."""
    (condition,) = nominal.resolve(pdk_testing.load("gf180mcuD"))
    (planned,) = compiled(
        fixture_proto(bench),
        [simulation_proto(Simulation(analyses=(Op(),)))],
        condition,
    )
    return planned


def _synthetic() -> Path:
    """The kept directory of the facade's synthetic sessions, made at its
    first use."""
    return testing._kept_results().directory(testing._SYNTHETIC_SET)


def _plot_file(analysis: protocol_pb2.AnalysisResult) -> Path:
    """The file of the plot that `analysis` names, in the kept directory of
    its set."""
    place = analysis.plot
    directories = dict(testing.results_directories().results)
    return directories[place.set] / place.session / place.file


def _float_bits(value: float) -> int:
    return int(struct.unpack("=Q", struct.pack("=d", value))[0])


def _float_from_bits(word: int) -> float:
    return float(struct.unpack("=d", struct.pack("=Q", word))[0])


class SimulateTest(unittest.TestCase):
    def test_each_simulation_of_one_plan_is_its_own_session(self) -> None:
        """One plan simulated twice gives two sessions, each read in the
        test's process."""
        bench = _divider()
        planned = _planned(bench)
        (first,) = testing.simulate([planned], bench)
        (second,) = testing.simulate([planned], bench)
        self.assertNotEqual(
            first.analyses[0].plot.session, second.analyses[0].plot.session
        )
        for result in (first, second):
            (op,) = testing.results_of([result]).sessions[0]
            self.assertAlmostEqual(op.scalar_v("out"), 0.75, places=9)


class ReadingTest(unittest.TestCase):
    def test_a_terminals_voltage_reads_its_net_before_layout(self) -> None:
        """A simulation's readings of a voltage at a device's terminal
        (`Simulation.readings`; proposals/done/names_and_terminals.md, step 5),
        compiled and solved in the test's process, reach `Result.v` by the
        instances and the part's pin of their paths: before layout the net
        that the terminal is on, the instance's own `mid` read as a probe of
        it reads, bit for bit, and its port's net, the testbench's `out`."""
        # A module of the testbench's, whose elements no layout draws.
        halves = testing.Netlist(kind=circuit_pb2.Module.TESTBENCH)
        halves.add("R1", testing.parts.resistor(1e3), a="a", b="mid")
        halves.add("R2", testing.parts.resistor(1e3), a="mid", b="y")
        dut = halves.build("halves", [inp("a"), out("y")])
        bench = testing.Netlist(kind=circuit_pb2.Module.TESTBENCH)
        bench.add("VIN", testing.parts.vsource(1.5), p="in", n="gnd")
        bench.add("DUT", dut, a="in", y="out")
        bench.add("RL", testing.parts.resistor(2e3), a="out", b="gnd")
        block = bench.build("bench", [testing.ground("gnd")])
        (condition,) = nominal.resolve(pdk_testing.load("gf180mcuD"))
        plan = simulation_proto(
            Simulation(analyses=(Op(),), probes=("DUT/mid", "DUT/R1.b", "DUT/R2.b")),
            frozenset({"DUT/R1.b", "DUT/R2.b"}),
        )
        self.assertEqual(list(plan.readings), ["DUT/R1.b", "DUT/R2.b"])
        (planned,) = compiled(fixture_proto(block), [plan], condition)
        (result,) = testing.simulate([planned], block)
        (op,) = testing.results_of([result]).sessions[0]
        mid = op.v("mid", inside=("DUT",))
        self.assertAlmostEqual(float(mid[0]), 1.125, places=9)
        self.assertEqual(op.v("R1.b", inside=("DUT",)).tobytes(), mid.tobytes())
        self.assertEqual(op.v("R2.b", inside=("DUT",)).tobytes(), op.v("out").tobytes())


class CompiledCallsTest(unittest.TestCase):
    def test_a_call_whose_simulation_doesnt_compile_fails_no_other(self) -> None:
        """Two calls' plans compiled as the facade compiles a call's
        (`compile_responses`, which `call` and `planned` run), given in one
        batch of responses: the one whose simulation the compile program
        refuses, a probe of the testbench's own net, is that call's error, in
        the compile program's words, and the other's simulation compiles, as
        alone (acceptance case 10 of proposals/done/pdk_packages.md, "Step 6's
        gate")."""
        bench = _divider()
        loaded = pdk_testing.load("gf180mcuD")
        (condition,) = nominal.resolve(loaded)
        fixture = fixture_proto(bench)
        compile_inputs = protocol_pb2.CompileInputs(
            fixtures={"divider": fixture},
            calls=[
                protocol_pb2.CompileCall(
                    id=name,
                    fixture="divider",
                    condition=condition_proto(condition),
                )
                for name in ("good", "bad")
            ],
        )
        op = simulation_proto(Simulation(analyses=(Op(),)))
        probed = simulation_proto(Simulation(analyses=(Op(),), probes=("out",)))
        plans = protocol_pb2.Responses(
            responses=[
                protocol_pb2.Response(
                    id="good", planned=protocol_pb2.Planned(plans=[op])
                ),
                protocol_pb2.Response(
                    id="bad", planned=protocol_pb2.Planned(plans=[probed])
                ),
            ]
        )
        good, bad = testing._compile_responses(
            compile_inputs, plans, pdk=loaded
        ).responses
        self.assertEqual(
            (good.id, good.WhichOneof("outcome")), ("good", "planned"), good
        )
        (alone,) = testing._compile_responses(
            protocol_pb2.CompileInputs(
                fixtures=compile_inputs.fixtures, calls=[compile_inputs.calls[0]]
            ),
            protocol_pb2.Responses(responses=[plans.responses[0]]),
            pdk=loaded,
        ).responses
        self.assertEqual(good, alone)
        self.assertEqual((bad.id, bad.WhichOneof("outcome")), ("bad", "error"))
        self.assertIn(
            "probe 'out' is not inside an instance; the testbench's own nets "
            "are always saved",
            bad.error,
        )
        self.assertIn("bad simulation 0", bad.error)


class SharedSessionTest(unittest.TestCase):
    def test_two_identical_plans_of_one_call_share_their_session(self) -> None:
        """Two identical plans simulated in one call compile to one session,
        which both read, in one directory; another call simulates them again,
        in a directory of its own (docs/measurement_types.md, "Testing a
        type")."""
        bench = _divider()
        planned = _planned(bench)
        first, second = testing.simulate([planned, planned], bench)
        (one,) = first.analyses
        (other,) = second.analyses
        self.assertEqual(
            (one.plot.set, one.plot.session), (other.plot.set, other.plot.session)
        )
        self.assertTrue(_plot_file(one).is_file())
        self.assertTrue(_plot_file(other).is_file())
        (again,) = testing.simulate([planned], bench)
        self.assertNotEqual(again.analyses[0].plot.session, one.plot.session)
        for result in (first, second, again):
            (op,) = testing.results_of([result]).sessions[0]
            self.assertAlmostEqual(op.scalar_v("out"), 0.75, places=9)


class AnalysisResultTest(unittest.TestCase):
    def test_voltages_collide_by_their_labels(self) -> None:
        """A top-level net `xDUT.mid` and a probe `("DUT", "mid")`, which
        ngspice would flatten alike, are labelled apart and kept apart; two
        nets that differ in the case of their letters alone collide, as no
        circuit holds both."""
        apart = testing.analysis_result(
            ground="gnd",
            sweep=[0.0],
            voltages={"xDUT.mid": [1.0]},
            probes={("DUT", "mid"): [2.0]},
            kind="op",
        )
        plot = session_testing.plot(_plot_file(apart))
        self.assertEqual(plot.variables, ["sweep", "v(xDUT.mid)", "v(DUT/mid)"])
        for voltages, probes in (
            ({"out": [1.0], "OUT": [2.0]}, None),
            (None, {("DUT", "mid"): [1.0], ("dut", "MID"): [2.0]}),
        ):
            with self.subTest(voltages=voltages, probes=probes):
                with self.assertRaisesRegex(ValueError, "collides with"):
                    testing.analysis_result(
                        ground="gnd",
                        sweep=[0.0],
                        voltages=voltages,
                        probes=probes,
                        kind="op",
                    )

    def test_real_analyses_and_plot_layout(self) -> None:
        """Real operating point, DC, transient, and empty analyses write valid
        plot-backed sessions, each series naming its vector."""
        op = testing.analysis_result(
            ground="gnd",
            sweep=[0.0],
            voltages={"Out": [1.25]},
            currents={"VIN": [-2.5e-3]},
        )
        self.assertTrue(op.HasField("plot"))
        self.assertEqual(op.plot.set, "synthetic")
        self.assertEqual(op.plot.points, 1)
        self.assertTrue(op.sweep.HasField("vector"))
        self.assertEqual(op.sweep.vector, 0)
        self.assertEqual(op.voltages[0].name, "Out")
        self.assertEqual(op.voltages[0].values.vector, 1)
        self.assertEqual(op.currents[0].name, "VIN")
        self.assertEqual(op.currents[0].values.vector, 2)

        session_dir = _plot_file(op).parent
        session_proto = session_pb2.SessionResult.FromString(
            (session_dir / kernel.SESSION).read_bytes()
        )
        self.assertEqual(session_proto.request_digest, op.plot.session)

        raw_op = session_testing.plot(session_dir / op.plot.file)
        self.assertEqual(raw_op.name, "op")
        self.assertFalse(raw_op.complex)
        self.assertEqual(raw_op.variables, ["sweep", "v(Out)", "i(VIN)"])
        self.assertEqual(raw_op.kinds, ["voltage", "voltage", "current"])

        read_op = Result(op, plots=testing.plot_reader())
        self.assertEqual(read_op.scalar_v("out"), 1.25)
        self.assertEqual(read_op.scalar_v("OUT"), 1.25)
        self.assertEqual(read_op.scalar_i("vin"), -2.5e-3)
        np.testing.assert_array_equal(read_op.v("gnd"), np.array([0.0]))
        self.assertFalse(read_op.v("gnd").flags.writeable)

        dc = testing.analysis_result(
            ground="gnd",
            sweep=np.array([0.0, 0.5, 1.0]),
            voltages={"out": np.array([0.0, 0.25, 0.5])},
            kind="dc",
        )
        raw_dc = session_testing.plot(_plot_file(dc))
        self.assertEqual(raw_dc.name, "dc")
        self.assertEqual(raw_dc.variables, ["sweep", "v(out)"])
        self.assertEqual(raw_dc.kinds, ["voltage", "voltage"])

        tran = testing.analysis_result(
            ground="gnd",
            sweep=[0.0, 1e-9, 2e-9],
            voltages={"out": [0.0, 0.9, 1.8]},
        )
        raw_tran = session_testing.plot(_plot_file(tran))
        self.assertEqual(raw_tran.name, "tran")
        self.assertEqual(raw_tran.variables, ["time", "v(out)"])
        self.assertEqual(raw_tran.kinds, ["time", "voltage"])

        empty = testing.analysis_result(
            ground="gnd",
            sweep=[],
            voltages={"out": []},
        )
        self.assertEqual(empty.plot.points, 0)
        read_empty = Result(empty, plots=testing.plot_reader())
        self.assertEqual(len(read_empty.x), 0)
        self.assertEqual(len(read_empty.v("out")), 0)

    def test_complex_ac_analysis_makes_whole_plot_complex(self) -> None:
        """An AC analysis stores every vector as complex (real inputs receive
        +0.0 imaginary parts), matching ngspice."""
        freqs = np.array([1e3, 1e4, 1e5], dtype=np.float64)
        out = np.array([1.0 + 0.0j, 0.5 - 0.5j, 0.1 - 0.3j], dtype=np.complex128)
        ac = testing.analysis_result(
            ground="gnd",
            sweep=freqs,
            voltages={"in": [1.0, 1.0, 1.0], "out": out},
            currents={"VIN": [1e-3, 1e-3 - 2e-4j, 5e-4 - 5e-4j]},
        )
        raw_ac = session_testing.plot(_plot_file(ac))
        self.assertEqual(raw_ac.name, "ac")
        self.assertTrue(raw_ac.complex)
        self.assertEqual(raw_ac.variables, ["frequency", "v(in)", "v(out)", "i(VIN)"])
        self.assertEqual(raw_ac.kinds, ["frequency", "voltage", "voltage", "current"])
        np.testing.assert_array_equal(raw_ac.vectors["frequency"], freqs + 0.0j)
        np.testing.assert_array_equal(
            raw_ac.vectors["v(in)"], np.array([1.0 + 0.0j, 1.0 + 0.0j, 1.0 + 0.0j])
        )

        read_ac = Result(ac, plots=testing.plot_reader())
        self.assertEqual(read_ac.x.dtype, np.float64)
        np.testing.assert_array_equal(read_ac.x, freqs)
        self.assertEqual(read_ac.v("in").dtype, np.complex128)
        np.testing.assert_array_equal(
            read_ac.v("in"), np.array([1.0 + 0.0j, 1.0 + 0.0j, 1.0 + 0.0j])
        )
        self.assertEqual(read_ac.v("out").dtype, np.complex128)
        np.testing.assert_array_equal(read_ac.v("out"), out)

        # Explicit kind="ac" with all-real inputs still produces a complex plot.
        ac_real_inputs = testing.analysis_result(
            ground="gnd",
            sweep=[10.0, 100.0],
            voltages={"out": [1.0, 0.5]},
            kind="ac",
        )
        raw_explicit = session_testing.plot(_plot_file(ac_real_inputs))
        self.assertEqual(raw_explicit.name, "ac")
        self.assertTrue(raw_explicit.complex)
        read_explicit = Result(ac_real_inputs, plots=testing.plot_reader())
        self.assertEqual(read_explicit.v("out").dtype, np.complex128)
        np.testing.assert_array_equal(
            read_explicit.v("out"), np.array([1.0 + 0.0j, 0.5 + 0.0j])
        )

    def test_noise_analysis(self) -> None:
        """A noise analysis writes a noise plot with both spectra and reads
        them back identically in process and subprocess."""
        freqs = np.array([1e3, 1e4, 1e5], dtype=np.float64)
        onoise = np.array([1e-8, 2e-8, 1e-8], dtype=np.float64)
        inoise = np.array([2e-8, 4e-8, 2e-8], dtype=np.float64)
        noise = testing.analysis_result(
            ground="gnd",
            sweep=freqs,
            output_noise=onoise,
            input_noise=inoise,
        )
        raw_noise = session_testing.plot(_plot_file(noise))
        self.assertEqual(raw_noise.name, "noise")
        self.assertFalse(raw_noise.complex)
        self.assertEqual(
            raw_noise.variables,
            ["frequency", "input_noise_spectrum", "output_noise_spectrum"],
        )
        self.assertEqual(
            raw_noise.kinds, ["frequency", "voltage_density", "voltage_density"]
        )

        read_noise = Result(noise, plots=testing.plot_reader())
        np.testing.assert_array_equal(read_noise.x, freqs)
        np.testing.assert_array_equal(read_noise.onoise, onoise)
        np.testing.assert_array_equal(read_noise.inoise, inoise)

        bench = _divider()
        params = OutputNoiseParameters(
            output=roles_pb2.Net(name="out"),
            source=roles_pb2.Source(name="VIN"),
            start=Quantity(value=1e3, unit="Hz"),
            stop=Quantity(value=1e5, unit="Hz"),
            per_decade=10,
        )
        sim = protocol_pb2.SimulationResult(analyses=[noise])
        in_process = OutputNoise().extract(
            params, testing.fixture(bench), testing.results_of([sim])
        )
        sub_resp = testing.call(
            _OUTPUT_NOISE_PROGRAM,
            bench,
            protocol_pb2.Request(
                id="extract",
                parameters=protocol.pack(params),
                extract=protocol_pb2.Extract(results=[sim]),
            ),
        )
        self.assertEqual(sub_resp.WhichOneof("outcome"), "result", sub_resp)
        from_subprocess = protocol.unpack(sub_resp.result, OutputNoiseResult)
        self.assertEqual(
            value_in(in_process.output_noise, "V"),
            value_in(from_subprocess.output_noise, "V"),
        )
        self.assertEqual(
            value_in(in_process.input_noise, "V"),
            value_in(from_subprocess.input_noise, "V"),
        )

    def test_plot_metadata_matches_real_ngspice_for_every_kind(self) -> None:
        """Holds `analysis_result`'s plot name, complex flag, vector names,
        kinds, and order to the solve program's plots simulated on a divider
        for all five analysis kinds (noting that synthetic `op` adds a 1-point
        `sweep` vector at index 0 whereas the solve program's has no separate
        op sweep)."""
        netlist = testing.Netlist(kind=circuit_pb2.Module.TESTBENCH)
        netlist.add("VIN", testing.parts.vsource(1.5, ac=1.0), p="in", n="gnd")
        netlist.add("R1", testing.parts.resistor(1e3), a="in", b="out")
        netlist.add("R2", testing.parts.resistor(1e3), a="out", b="gnd")
        bench = netlist.build("divider", [testing.ground("gnd")])

        real_sims = testing.simulate_plans(
            [
                Simulation(analyses=(Op(),)),
                Simulation(analyses=(Dc("VIN", 0.0, 1.0, 0.5),)),
                Simulation(analyses=(Ac(1e3, 1e5, 2),)),
                Simulation(analyses=(Tran(1e-9, 2e-9),)),
                Simulation(analyses=(Noise("out", "VIN", 1e3, 1e5, 2),)),
            ],
            bench,
        )
        synthetic_analyses = [
            testing.analysis_result(
                ground="gnd",
                sweep=[0.0],
                voltages={"in": [1.5], "out": [0.75]},
                currents={"VIN": [-0.75e-3]},
                kind="op",
            ),
            testing.analysis_result(
                ground="gnd",
                sweep=[0.0, 0.5, 1.0],
                voltages={"in": [0.0, 0.5, 1.0], "out": [0.0, 0.25, 0.5]},
                currents={"VIN": [0.0, -0.25e-3, -0.5e-3]},
                kind="dc",
            ),
            testing.analysis_result(
                ground="gnd",
                sweep=[1e3, 1e4, 1e5],
                voltages={
                    "in": [1.0 + 0j, 1.0 + 0j, 1.0 + 0j],
                    "out": [0.5 + 0j, 0.5 + 0j, 0.5 + 0j],
                },
                currents={"VIN": [-0.5e-3 + 0j, -0.5e-3 + 0j, -0.5e-3 + 0j]},
                kind="ac",
            ),
            testing.analysis_result(
                ground="gnd",
                sweep=[0.0, 1e-9, 2e-9],
                voltages={"in": [1.5, 1.5, 1.5], "out": [0.75, 0.75, 0.75]},
                currents={"VIN": [-0.75e-3, -0.75e-3, -0.75e-3]},
                kind="tran",
            ),
            testing.analysis_result(
                ground="gnd",
                sweep=[1e3, 1e4, 1e5],
                output_noise=[1e-9, 1e-9, 1e-9],
                input_noise=[2e-9, 2e-9, 2e-9],
                kind="noise",
            ),
        ]
        for label, real_sim, synth in zip(
            ("op", "dc", "ac", "tran", "noise"),
            real_sims,
            synthetic_analyses,
            strict=True,
        ):
            with self.subTest(kind=label):
                (real_analysis,) = real_sim.analyses
                ng_plot = session_testing.plot(_plot_file(real_analysis))
                sy_plot = session_testing.plot(_plot_file(synth))
                self.assertEqual(sy_plot.name, ng_plot.name)
                self.assertEqual(sy_plot.complex, ng_plot.complex)
                synthetic = list(zip(sy_plot.variables, sy_plot.kinds, strict=True))
                solved = list(zip(ng_plot.variables, ng_plot.kinds, strict=True))
                if label == "op":
                    # A solve program's op plot has no separate sweep vector;
                    # synthetic op keeps a 1-point `sweep` at index 0.
                    self.assertEqual(synthetic[0], ("sweep", "voltage"))
                    synthetic = synthetic[1:]
                elif label == "noise":
                    # The two spectra, in ngspice's order.
                    self.assertEqual(synthetic, solved)
                else:
                    # The sweep, where ngspice puts it.
                    self.assertEqual(synthetic[0], solved[0])
                # The other vectors by their names and kinds: the helper
                # writes them in the order that the test gives them, which
                # needn't be the order in which ngspice saves them.
                self.assertEqual(sorted(synthetic), sorted(solved))

    def test_probe_with_dotted_net_name_is_unambiguous(self) -> None:
        """A probe key `(*inside, net)` keeps a dotted net name apart from a
        nested instance path of the same dotted spelling."""
        analysis = testing.analysis_result(
            ground="gnd",
            sweep=[0.0, 1.0],
            probes={
                ("DUT", "R1.b"): [0.4, 0.5],
                ("DUT", "X1", "mid"): [0.8, 0.9],
                ("DUT", "X1.mid"): [1.2, 1.3],
            },
        )
        read = Result(analysis, plots=testing.plot_reader())
        np.testing.assert_array_equal(read.v("R1.b", inside=("DUT",)), [0.4, 0.5])
        np.testing.assert_array_equal(read.v("mid", inside=("DUT", "X1")), [0.8, 0.9])
        np.testing.assert_array_equal(read.v("X1.mid", inside=("DUT",)), [1.2, 1.3])

        raw = session_testing.plot(_plot_file(analysis))
        self.assertEqual(
            raw.variables,
            ["time", "v(DUT/R1.b)", "v(DUT/X1/mid)", "v(DUT/X1.mid)"],
        )

    def test_invalid_inputs_and_duplicate_names_refused_without_residue(self) -> None:
        """Repeated names, ambiguous probe keys, mismatched lengths, invalid
        types, and invalid analysis combinations raise ValueError and leave no
        session directory behind."""
        before = set(_synthetic().iterdir())

        cases: list[tuple[str, dict[str, Any]]] = [
            ("empty_ground", {"ground": "", "sweep": [0.0]}),
            (
                "net_duplicates_ground",
                {"ground": "gnd", "sweep": [0.0], "voltages": {"GND": [0.0]}},
            ),
            (
                "duplicate_voltage_case_insensitive",
                {
                    "ground": "gnd",
                    "sweep": [0.0],
                    "voltages": {"out": [1.0], "OUT": [2.0]},
                },
            ),
            (
                "duplicate_current_case_insensitive",
                {
                    "ground": "gnd",
                    "sweep": [0.0],
                    "currents": {"VIN": [1.0], "vin": [2.0]},
                },
            ),
            (
                "duplicate_probe_case_insensitive",
                {
                    "ground": "gnd",
                    "sweep": [0.0],
                    "probes": {("DUT", "mid"): [1.0], ("dut", "MID"): [2.0]},
                },
            ),
            (
                # Two probes whose labels differ in their letters' case
                # alone, which no reader tells apart (a top-level net's
                # voltage and a probe's are other labels:
                # `test_voltages_collide_by_their_labels`).
                "probe_key_collision",
                {
                    "ground": "gnd",
                    "sweep": [0.0],
                    "probes": {("DUT", "mid"): [1.0], ("DUT", "MID"): [2.0]},
                },
            ),
            (
                "dotted_string_probe_key",
                {"ground": "gnd", "sweep": [0.0], "probes": {"DUT.R1.b": [1.0]}},
            ),
            (
                "short_probe_tuple",
                {"ground": "gnd", "sweep": [0.0], "probes": {("mid",): [1.0]}},
            ),
            (
                "empty_probe_part",
                {"ground": "gnd", "sweep": [0.0], "probes": {("DUT", ""): [1.0]}},
            ),
            (
                "mismatched_voltage_length",
                {"ground": "gnd", "sweep": [0.0, 1.0], "voltages": {"out": [1.0]}},
            ),
            (
                "mismatched_noise_length",
                {
                    "ground": "gnd",
                    "sweep": [1.0, 2.0],
                    "output_noise": [1e-9, 2e-9],
                    "input_noise": [1e-9],
                },
            ),
            (
                "partial_noise_output_only",
                {"ground": "gnd", "sweep": [1.0], "output_noise": [1e-9]},
            ),
            (
                "partial_noise_input_only",
                {"ground": "gnd", "sweep": [1.0], "input_noise": [1e-9]},
            ),
            (
                "noise_with_voltages",
                {
                    "ground": "gnd",
                    "sweep": [1.0],
                    "voltages": {"out": [1.0]},
                    "output_noise": [1e-9],
                    "input_noise": [1e-9],
                },
            ),
            (
                "noise_with_complex",
                {
                    "ground": "gnd",
                    "sweep": [1.0],
                    "output_noise": [1e-9 + 0j],
                    "input_noise": [1e-9],
                },
            ),
            (
                "complex_with_tran_kind",
                {
                    "ground": "gnd",
                    "sweep": [0.0, 1.0],
                    "voltages": {"out": [1.0 + 1j, 2.0 + 0j]},
                    "kind": "tran",
                },
            ),
            (
                "op_with_two_points",
                {"ground": "gnd", "sweep": [0.0, 1.0], "kind": "op"},
            ),
            (
                "unknown_kind",
                {"ground": "gnd", "sweep": [0.0], "kind": "pss"},
            ),
            (
                "two_dimensional_array",
                {"ground": "gnd", "sweep": np.zeros((2, 2))},
            ),
            (
                "boolean_array",
                {"ground": "gnd", "sweep": np.array([True, False])},
            ),
            (
                "boolean_list",
                {"ground": "gnd", "sweep": [True, False]},
            ),
            (
                "string_as_series",
                {"ground": "gnd", "sweep": "123"},
            ),
        ]
        for label, kwargs in cases:
            with self.subTest(label):
                with self.assertRaises(ValueError):
                    testing.analysis_result(**kwargs)

        # Arrays whose meaning would change silently (timedelta64, datetime64,
        # masked arrays, object/string/structured arrays) are refused with an
        # error naming the offending series.
        unsupported_series_cases: list[tuple[str, str, dict[str, Any]]] = [
            (
                "timedelta64_sweep",
                "sweep",
                {"ground": "gnd", "sweep": np.array([1, 2], dtype="timedelta64[ns]")},
            ),
            (
                "timedelta64_voltage",
                "voltage 'out'",
                {
                    "ground": "gnd",
                    "sweep": [0.0, 1.0],
                    "voltages": {"out": np.array([1, 2], dtype="timedelta64[ns]")},
                },
            ),
            (
                "timedelta64_in_list",
                "sweep",
                {"ground": "gnd", "sweep": [np.timedelta64(1, "ns")]},
            ),
            (
                "datetime64_sweep",
                "sweep",
                {
                    "ground": "gnd",
                    "sweep": np.array(["2026-01-01"], dtype="datetime64[D]"),
                },
            ),
            (
                "masked_array_sweep",
                "sweep",
                {
                    "ground": "gnd",
                    "sweep": np.ma.masked_array([0.0, 1.0], mask=[False, True]),
                },
            ),
            (
                "masked_array_voltage_unmasked",
                "voltage 'out'",
                {
                    "ground": "gnd",
                    "sweep": [0.0, 1.0],
                    "voltages": {"out": np.ma.masked_array([1.0, 2.0], mask=False)},
                },
            ),
            (
                "object_array_current",
                "current 'VIN'",
                {
                    "ground": "gnd",
                    "sweep": [0.0],
                    "currents": {"VIN": np.array([1.0], dtype=object)},
                },
            ),
            (
                "structured_array_probe",
                "probe ('DUT', 'mid')",
                {
                    "ground": "gnd",
                    "sweep": [0.0],
                    "probes": {("DUT", "mid"): np.array([(1.0,)], dtype=[("v", "f8")])},
                },
            ),
            (
                "complex_voltage_on_tran",
                "voltage 'out'",
                {
                    "ground": "gnd",
                    "sweep": [0.0, 1.0],
                    "voltages": {"out": np.array([1.0 + 1j, 2.0 + 0j])},
                    "kind": "tran",
                },
            ),
        ]
        for label, expected_name, kwargs in unsupported_series_cases:
            with self.subTest(label):
                with self.assertRaises(ValueError) as raised:
                    testing.analysis_result(**kwargs)
                self.assertIn(expected_name, str(raised.exception))

        # Invalid UTF-8 (lone surrogates) in any string field fails before
        # publishing and leaves nothing behind in the kept directories.
        kept_root = _synthetic().parent
        before_root = set(kept_root.iterdir())
        surrogate_cases: list[tuple[str, dict[str, Any]]] = [
            ("surrogate_ground", {"ground": "\ud800", "sweep": [0.0]}),
            (
                "surrogate_voltage",
                {"ground": "gnd", "sweep": [0.0], "voltages": {"\ud800": [1.0]}},
            ),
            (
                "surrogate_current",
                {"ground": "gnd", "sweep": [0.0], "currents": {"\ud800": [1.0]}},
            ),
            (
                "surrogate_probe",
                {
                    "ground": "gnd",
                    "sweep": [0.0],
                    "probes": {("DUT", "\ud800"): [1.0]},
                },
            ),
        ]
        for label, kwargs in surrogate_cases:
            with self.subTest(label):
                with self.assertRaises((UnicodeEncodeError, ValueError)):
                    testing.analysis_result(**kwargs)

        self.assertEqual(set(_synthetic().iterdir()), before)
        self.assertEqual(set(kept_root.iterdir()), before_root)

    def test_stored_parts_survive_bit_for_bit_and_result_applies_complex_arithmetic(
        self,
    ) -> None:
        """Signed zeros, infinities, quiet and signaling NaN payloads, and
        subnormals are stored bit for bit in the Arrow plot (verified via
        `PlotVectors.vector()`). Real plots read back those exact bits through
        `Result`; complex plots apply `Result`'s `real + 1j * imag` arithmetic
        identically in process and in a program subprocess (matching ngspice
        plots)."""
        words = np.array(
            [
                _float_bits(0.0),
                _float_bits(-0.0),
                _float_bits(math.inf),
                _float_bits(-math.inf),
                0x7FF8_0000_0000_1234,  # quiet NaN with payload
                0xFFF8_0000_0000_5678,  # negative quiet NaN with payload
                0x7FF0_0000_0000_0042,  # signaling NaN with payload
                0x0000_0000_0000_0001,  # smallest positive subnormal
            ],
            dtype=np.uint64,
        )
        real_values = words.view(np.float64)
        sweep = np.arange(len(words), dtype=np.float64)

        real_analysis = testing.analysis_result(
            ground="gnd",
            sweep=sweep,
            voltages={"out": real_values},
        )
        read_real = Result(real_analysis, plots=testing.plot_reader())
        got_real_words = np.ascontiguousarray(read_real.v("out")).view(np.uint64)
        np.testing.assert_array_equal(got_real_words, words)

        # Complex numpy array with distinct special bit patterns in real & imag.
        imag_words = words[::-1].copy()
        packed_complex = np.empty(len(words) * 2, dtype=np.uint64)
        packed_complex[0::2] = words
        packed_complex[1::2] = imag_words
        complex_values = packed_complex.view(np.complex128)

        complex_analysis = testing.analysis_result(
            ground="gnd",
            sweep=sweep,
            voltages={"out": complex_values},
        )
        # Raw vector bytes through PlotReader preserve every bit of both real
        # and imaginary parts (including infinities and signaling NaNs).
        plot_vectors = testing.plot_reader().plot(
            complex_analysis.plot.set,
            complex_analysis.plot.session,
            complex_analysis.plot.file,
            complex_analysis.plot.points,
        )
        raw_re, raw_im = plot_vectors.vector(complex_analysis.voltages[0].values.vector)
        np.testing.assert_array_equal(np.frombuffer(raw_re, dtype=np.uint64), words)
        np.testing.assert_array_equal(
            np.frombuffer(raw_im, dtype=np.uint64), imag_words
        )

        # Documented `Result` complex behavior (`real + 1j * imag`), matching
        # solver plots: `complex(2.0, inf)` -> `nan+infj`, `complex(-0.0, -0.0)`
        # loses its imaginary sign, and a real sweep `[-0.0]` becomes `[+0.0]`
        # when another series makes the plot complex; in-process and subprocess
        # reads match bit for bit.
        complex_edge = testing.analysis_result(
            ground="gnd",
            sweep=[-0.0, 1.0, 2.0],
            voltages={
                "in": [complex(2.0, math.inf), complex(-0.0, -0.0), complex(1.0, -2.5)],
                "out": [0.0, 0.0, 0.0],
            },
        )
        # Stored parts of the sweep still hold `-0.0` and `+0.0` before Result's
        # `real + 1j * imag` reconstruction.
        edge_plot = testing.plot_reader().plot(
            complex_edge.plot.set,
            complex_edge.plot.session,
            complex_edge.plot.file,
            complex_edge.plot.points,
        )
        sweep_re, sweep_im = edge_plot.vector(complex_edge.sweep.vector)
        self.assertEqual(np.frombuffer(sweep_re, dtype=np.uint64)[0], _float_bits(-0.0))
        self.assertEqual(np.frombuffer(sweep_im, dtype=np.uint64)[0], _float_bits(0.0))

        read_edge = Result(complex_edge, plots=testing.plot_reader())
        # `real + 1j * imag` turns real sweep `-0.0` into `+0.0`,
        # `complex(2.0, inf)` into `nan+infj`, and `complex(-0.0, -0.0)` into
        # `-0.0+0.0j`.
        self.assertEqual(_float_bits(float(read_edge.x[0])), _float_bits(0.0))
        got_in = read_edge.v("in")
        self.assertTrue(math.isnan(float(np.real(got_in[0]))))
        self.assertTrue(math.isinf(float(np.imag(got_in[0]))))
        self.assertEqual(_float_bits(float(np.real(got_in[1]))), _float_bits(-0.0))
        self.assertEqual(_float_bits(float(np.imag(got_in[1]))), _float_bits(0.0))

        bench = _divider()
        params = ReadingParameters(
            inp=roles_pb2.Net(name="in"),
            held=roles_pb2.Net(name="out"),
        )
        packed_state = protocol.pack(ReadingState())
        sim = protocol_pb2.SimulationResult(analyses=[complex_edge])
        in_proc = Reading().advance(
            params, testing.fixture(bench), testing.results_of([sim])
        )
        sub_resp = testing.call(
            _READING_PROGRAM,
            bench,
            protocol_pb2.Request(
                id="advance-complex-edge",
                parameters=protocol.pack(params),
                fixture="fixture",
                advance=protocol_pb2.Advance(
                    state=preparation_pb2.WorkflowState(
                        type_name=packed_state.type_name,
                        payload=packed_state.payload,
                    ),
                    results=[sim],
                    stage=1,
                ),
            ),
        )
        self.assertEqual(sub_resp.WhichOneof("outcome"), "done", sub_resp)
        assert isinstance(in_proc.state, ReadingState)
        sub_state = ReadingState.FromString(sub_resp.done.payload)
        self.assertEqual(
            [_float_bits(v) for v in sub_state.values],
            [_float_bits(v) for v in in_proc.state.values],
        )

        # Python list inputs preserve -0.0, +/-inf, and quiet NaN payloads on
        # real plots.
        qnan = _float_from_bits(0x7FF8_0000_0000_CAFE)
        py_reals = [0.0, -0.0, math.inf, -math.inf, qnan]
        py_analysis = testing.analysis_result(
            ground="gnd",
            sweep=[0.0, 1.0, 2.0, 3.0, 4.0],
            voltages={"out": py_reals},
        )
        read_py = Result(py_analysis, plots=testing.plot_reader())
        np.testing.assert_array_equal(
            np.ascontiguousarray(read_py.v("out")).view(np.uint64),
            np.array([_float_bits(v) for v in py_reals], dtype=np.uint64),
        )

    def test_same_result_gives_identical_responses_in_process_and_subprocess(
        self,
    ) -> None:
        """The exact same synthetic AnalysisResult (both real with special
        floats and complex AC) produces identical responses in process
        (`testing.results_of`, `program.respond` with `testing.plot_reader()`)
        and in a program subprocess (`testing.call`, `harness.run` with
        `testing.results_directories()`)."""
        bench = _divider()
        params = ReadingParameters(
            inp=roles_pb2.Net(name="in"),
            held=roles_pb2.Net(name="out"),
        )
        qnan = _float_from_bits(0x7FF8_0000_0000_BEEF)
        real_analysis = testing.analysis_result(
            ground="gnd",
            sweep=[-0.0, 1.0, 2.0, 3.0],
            voltages={
                "in": [0.0, -0.0, math.inf, qnan],
                "out": [0.1, 0.2, 0.3, 0.4],
            },
        )
        complex_analysis = testing.analysis_result(
            ground="gnd",
            sweep=[1e3, 1e4, 1e5],
            voltages={
                "in": [1.0 + 0.0j, 0.5 - 0.5j, complex(-0.0, -2.0)],
                "out": [0.25, 0.25, 0.25],
            },
        )

        dirs = testing.results_directories()
        view = testing.fixture_view(bench)
        packed_state = protocol.pack(ReadingState())
        empty_state = preparation_pb2.WorkflowState(
            type_name=packed_state.type_name,
            payload=packed_state.payload,
        )
        for label, analysis in (("real", real_analysis), ("complex", complex_analysis)):
            with self.subTest(label):
                sim = protocol_pb2.SimulationResult(analyses=[analysis])
                req = protocol_pb2.Request(
                    id=f"advance-{label}",
                    parameters=protocol.pack(params),
                    fixture="fixture",
                    advance=protocol_pb2.Advance(
                        state=empty_state,
                        results=[sim],
                        stage=1,
                    ),
                )
                in_process_done = Reading().advance(
                    params, testing.fixture(bench), testing.results_of([sim])
                )
                in_process_resp = program.respond(
                    Reading(),
                    protocol_pb2.Requests(views={"fixture": view}, requests=[req]),
                    plots=testing.plot_reader(),
                ).responses[0]
                call_resp = testing.call(_READING_PROGRAM, bench, req)
                harness_resp = harness.run(
                    harness.program(_READING_PROGRAM),
                    protocol_pb2.Requests(views={"fixture": view}, requests=[req]),
                    results=dirs.results,
                ).responses[0]

                self.assertEqual(in_process_resp.WhichOneof("outcome"), "done")
                self.assertEqual(call_resp, in_process_resp)
                self.assertEqual(harness_resp, in_process_resp)

                got_state = ReadingState.FromString(call_resp.done.payload)
                expected_state = in_process_done.state
                assert isinstance(expected_state, ReadingState)
                self.assertEqual(
                    [_float_bits(v) for v in got_state.values],
                    [_float_bits(v) for v in expected_state.values],
                )

        # Also check extract & show of a real library AC type (`LowPassResponse`).
        ac_netlist = testing.Netlist(kind=circuit_pb2.Module.TESTBENCH)
        ac_netlist.add("VIN", testing.parts.vsource(1.5, ac=1.0), p="in", n="gnd")
        ac_netlist.add("R1", testing.parts.resistor(1e3), a="in", b="out")
        ac_netlist.add("R2", testing.parts.resistor(1e3), a="out", b="gnd")
        ac_bench = ac_netlist.build("ac_divider", [testing.ground("gnd")])

        freqs = np.geomspace(1e3, 1e9, 61)
        f_3db = 1e6
        h = 1.0 / (1.0 + 1j * freqs / f_3db)
        ac_analysis = testing.analysis_result(
            ground="gnd",
            sweep=freqs,
            voltages={"in": np.ones_like(freqs), "out": h},
        )
        ac_sim = protocol_pb2.SimulationResult(analyses=[ac_analysis])
        lp_params = LowPassResponseParameters(
            output=roles_pb2.Net(name="out"),
            source=roles_pb2.Source(name="VIN"),
            start=Quantity(value=1e3, unit="Hz"),
            stop=Quantity(value=1e9, unit="Hz"),
            per_decade=10,
        )
        lp_type = LowPassResponse()
        lp_fixture = testing.fixture(ac_bench)
        lp_results = testing.results_of([ac_sim])
        in_proc_result = lp_type.extract(lp_params, lp_fixture, lp_results)
        in_proc_figure = lp_type.show(lp_params, lp_fixture, lp_results, in_proc_result)

        ext_resp = testing.call(
            _LOW_PASS_PROGRAM,
            ac_bench,
            protocol_pb2.Request(
                id="extract",
                parameters=protocol.pack(lp_params),
                extract=protocol_pb2.Extract(results=[ac_sim]),
            ),
        )
        self.assertEqual(ext_resp.WhichOneof("outcome"), "result", ext_resp)
        sub_result = protocol.unpack(ext_resp.result, LowPassResponseResult)
        self.assertEqual(sub_result, in_proc_result)

        show_resp = testing.call(
            _LOW_PASS_PROGRAM,
            ac_bench,
            protocol_pb2.Request(
                id="show",
                parameters=protocol.pack(lp_params),
                show=protocol_pb2.Show(results=[ac_sim], result=ext_resp.result),
            ),
        )
        self.assertEqual(show_resp.WhichOneof("outcome"), "figure", show_resp)
        self.assertEqual(show_resp.figure, in_proc_figure)

    def test_two_results_in_one_test_do_not_disturb_each_other(self) -> None:
        """Building two synthetic results with the same net names gives two
        independent sessions whose values never overwrite or disturb each
        other."""
        first = testing.analysis_result(
            ground="gnd",
            sweep=[0.0, 1.0],
            voltages={"in": [1.0, 2.0], "out": [0.25, 0.5]},
        )
        second = testing.analysis_result(
            ground="gnd",
            sweep=[0.0, 1.0],
            voltages={"in": [3.0, 4.0], "out": [0.75, 1.5]},
        )
        self.assertNotEqual(first.plot.session, second.plot.session)

        r1, r2 = testing.results_of(
            [protocol_pb2.SimulationResult(analyses=[first, second])]
        ).sessions[0]
        np.testing.assert_array_equal(r1.v("in"), [1.0, 2.0])
        np.testing.assert_array_equal(r2.v("in"), [3.0, 4.0])
        np.testing.assert_array_equal(r1.v("out"), [0.25, 0.5])
        np.testing.assert_array_equal(r2.v("out"), [0.75, 1.5])

        bench = _divider()
        params = ReadingParameters(
            inp=roles_pb2.Net(name="in"),
            held=roles_pb2.Net(name="out"),
        )
        resp1 = testing.call(
            _READING_PROGRAM,
            bench,
            protocol_pb2.Request(
                id="first",
                parameters=protocol.pack(params),
                extract=protocol_pb2.Extract(
                    results=[protocol_pb2.SimulationResult(analyses=[first])]
                ),
            ),
        )
        resp2 = testing.call(
            _READING_PROGRAM,
            bench,
            protocol_pb2.Request(
                id="second",
                parameters=protocol.pack(params),
                extract=protocol_pb2.Extract(
                    results=[protocol_pb2.SimulationResult(analyses=[second])]
                ),
            ),
        )
        self.assertAlmostEqual(
            value_in(protocol.unpack(resp1.result, ReadingResult).offset, "V"), 1.5
        )
        self.assertAlmostEqual(
            value_in(protocol.unpack(resp2.result, ReadingResult).offset, "V"), 2.5
        )

    def test_write_failure_leaves_nothing_in_kept_directories(self) -> None:
        """If writing the plot or publishing the staged directory fails,
        nothing is left behind in the kept results directory or its root."""
        results_dir = _synthetic()
        kept_root = results_dir.parent
        before_results = set(results_dir.iterdir())
        before_root = set(kept_root.iterdir())

        with (
            mock.patch.object(
                testing._writer, "write_plot", side_effect=OSError("simulated failure")
            ),
            self.assertRaisesRegex(OSError, "simulated failure"),
        ):
            testing.analysis_result(
                ground="gnd",
                sweep=[0.0],
                voltages={"out": [1.0]},
            )
        self.assertEqual(set(results_dir.iterdir()), before_results)
        self.assertEqual(set(kept_root.iterdir()), before_root)

        with (
            mock.patch.object(
                testing.os, "replace", side_effect=OSError("publish failed")
            ),
            self.assertRaisesRegex(OSError, "publish failed"),
        ):
            testing.analysis_result(
                ground="gnd",
                sweep=[0.0],
                voltages={"out": [1.0]},
            )
        self.assertEqual(set(results_dir.iterdir()), before_results)
        self.assertEqual(set(kept_root.iterdir()), before_root)


if __name__ == "__main__":
    unittest.main()
