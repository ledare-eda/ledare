# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests the runner's Rust reader of a stage's results, as the in-process
callers read them (`_decode.simulation_results`), its plots the Arrow files
that the solve program writes of ngspice's raw plots, each column by its
label, each result naming its plot, read through each reader that a type
reads one through (`_read`: of memory, the vectors that the reader held of
the files, `_plots.MemoryPlots`; and of the files, as a type's program finds
them, `_plots.Plots`), and probe walk (`decode.probed`), against the test's
own reading of ngspice's plots (`_Want`: a binary raw file's vectors, by
ngspice's own names of them, of the very plots that the solve program
converted: `session_testing.simulated` replays them through it), and the
answers that ledare/sim/simulator.py's walk gave, recorded before step 8 of
proposals/done/measurement_api.md deleted it:

- ngspice's own plots across `Op`, `Dc`, `Ac`, `Tran` and `Noise` (real and
  complex), compared to the bit against `_Want`;
- a complex plot's signed zeros, infinities and NaNs, which each reader
  gives as the file holds them (the reader of a stage keeps them so:
  ledare/spec/runner/stages_tests.rs), and which `Result` converts as
  rawfile.py did, to the bits recorded on main;
- decoder vector names held to the `save` lines the deck compiler writes;
- custom ground net (`vss`) returning read-only zeros without a stored series,
  missing vectors refused by the decoder, unsaved nets raising `KeyError`, and
  lazy array conversion in `_DecodedResult`;
- probes inside a multi-level extracted SPICE block (`DUT/mid`, `DUT/X1/mid`,
  `DUT/X1/X2/tail`, `DUT/X1/R1.b`) simulated in ngspice and compared to the
  bit;
- multi-stage search `advance` and `extract` receiving bit-identical values to
  `_Want` on the same solver sessions, read of memory;
- the directories that the framework keeps for a type's program (`Kept`):
  each simulation's session in a directory of its own, simulated every
  time, a failed one keeping nothing, named where a program finds it, the
  process's one made once of first uses at once, and removed by the process
  that made them alone.
"""

from __future__ import annotations

import contextlib
import math
import os
import shutil
import signal
import struct
import tempfile
import threading
import time
import unittest
from collections.abc import Callable, Mapping, Sequence
from pathlib import Path
from unittest import mock

import numpy as np

from ledare.circuit import cards_testing, circuit_pb2
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import testing as pdk_testing
from ledare.quantity.quantity import Quantity
from ledare.schematic import parts
from ledare.schematic.schematic import Block, Netlist, ground, inp, out
from ledare.sim import kernel, raw_testing, session_pb2, session_testing
from ledare.sim.waveforms import _writer
from ledare.spec import data_run
from ledare.spec.conditions import Condition, nominal
from ledare.spec.measurements import _plots, program, protocol_pb2
from ledare.spec.measurements.framework import _decode, decode, measured, sessions
from ledare.spec.measurements.framework.compile_rust import compile_responses
from ledare.spec.measurements.framework.decode import (
    Kept,
    Probed,
    _removed_by,
    fixture_view,
)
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
    PlotReader,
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
from ledare.spec.preparation_pb2 import WorkflowState
from ledare.toolbox.ngspice import request_pb2

_PDK = pdk_testing.load("gf180mcuD")


def _compile_one(
    bench: Block,
    condition: Condition,
    simulation: Simulation,
    readings: frozenset[str] = frozenset(),
) -> protocol_pb2.PlannedSimulation:
    """Compiles one `Simulation` of `bench` at `condition` by the PDK's
    compile program, as a call's plan is compiled, each of its probes that
    `readings` holds among its readings (`simulation_proto`)."""
    compiled = compile_responses(
        protocol_pb2.CompileInputs(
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
                    planned=protocol_pb2.Planned(
                        plans=[simulation_proto(simulation, readings)]
                    ),
                )
            ]
        ),
        pdk=_PDK,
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
        cards=cards_testing.cards(spice),
    )
    return Block(circuit_pb2.Package(top=module.name, modules=[module]))


def _diode_dut() -> Block:
    """A block of gf180mcuD's N+ diode `D`, its anode `y` on the substrate's
    side and its cathode `a`, its diffusion's."""
    module = circuit_pb2.Module(
        name="diode_dut",
        kind=circuit_pb2.Module.MANUFACTURABLE,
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
        netlist=circuit_pb2.Netlist(
            nets=["a", "y"],
            devices=[
                circuit_pb2.Device(
                    name="D",
                    pdk_diode=circuit_pb2.PdkDiode(
                        a="y",
                        c="a",
                        cell="diode_nd2ps_03v3",
                        device_class="ndiode",
                        width_nm=1000,
                        length_nm=1000,
                    ),
                )
            ],
        ),
    )
    return Block(circuit_pb2.Package(top=module.name, modules=[module]))


def _wrapper() -> Block:
    """`_extracted_multilevel_dut` placed as `DUT` in a schematic block."""
    netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    netlist.add("DUT", _extracted_multilevel_dut(), a="a", y="y")
    return netlist.build("wrapper", [inp("a"), out("y")])


def _wrapped_bench() -> Block:
    """A testbench of `_wrapper` as `XWRAP`: an extracted block below a
    schematic one."""
    netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    netlist.add("XWRAP", _wrapper(), a="in", y="out")
    netlist.add("VIN", parts.vsource(1.0), p="in", n="gnd")
    netlist.add("RL", parts.resistor(1e3), a="out", b="gnd")
    return netlist.build("wrapped_bench", [ground("gnd")])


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


class _Want:
    """What a type reads of one analysis's plot, read by the tests' own
    reader of ngspice's binary raw files (ledare/sim/raw_testing.py), as an
    independent oracle of the decoder: a net's voltage by ngspice's name of it, `v(<net>)`, and inside instances
    `v(x<instance>. ... .<net>)`; a voltage source's current, `i(v<source>)`;
    a noise analysis's spectra; the sweep, the first variable's real part;
    and the ground's zeros."""

    def __init__(self, raw: bytes, ground: str = "gnd") -> None:
        (plot,) = raw_testing.plots(raw)
        self._vectors = plot.vectors
        self._sweep = plot.variables[0]
        self._ground = ground

    def vector(self, name: str) -> np.ndarray:
        return self._vectors[name]

    @property
    def x(self) -> np.ndarray:
        return np.real(self._vectors[self._sweep]).astype(np.float64)

    def v(self, net: str, inside: tuple[str, ...] = ()) -> np.ndarray:
        if net == self._ground and not inside:
            return np.zeros(len(self._vectors[self._sweep]))
        path = ".".join([*(f"x{instance}" for instance in inside), net])
        return self._vectors[f"v({path})".lower()]

    def i(self, source: str) -> np.ndarray:
        return self._vectors[f"i(v{source})".lower()]

    def scalar_v(self, net: str) -> float:
        return float(np.real(self.v(net))[0])

    def scalar_i(self, source: str) -> float:
        return float(np.real(self.i(source))[0])

    @property
    def onoise(self) -> np.ndarray:
        return np.real(self._vectors["onoise_spectrum"]).astype(np.float64)

    @property
    def inoise(self) -> np.ndarray:
        return np.real(self._vectors["inoise_spectrum"]).astype(np.float64)


def _directory(test: unittest.TestCase) -> Path:
    """A directory of `test`'s own, removed after it."""
    directory = Path(tempfile.mkdtemp(prefix="decode-test-"))
    test.addCleanup(shutil.rmtree, directory)
    return directory


def _decoded(
    test: unittest.TestCase,
    planned: protocol_pb2.PlannedSimulation,
    edit: Callable[[request_pb2.SessionRequest], request_pb2.SessionRequest]
    | None = None,
) -> tuple[protocol_pb2.SimulationResult, dict[str, PlotReader], dict[str, bytes]]:
    """`planned` compiled alone by `_PDK`'s compile program, its session
    simulated by ngspice and its files written by the solve program of
    ngspice's own outputs (`session_testing.simulated`), so that the reader
    reads the very plots that `_Want` reads; decoded by the runner's reader
    through the stage's index, each analysis naming its plot; each reader
    that a type reads them through, by its kind: of memory, the vectors that
    the reader held of the files, and of the files, as a type's program
    finds them, read of private copies of them; and those outputs, by their
    names. Given `edit`, a function of a request, the session simulates its
    request edited so, its result named by the request that it was compiled
    as."""
    directory = _directory(test)
    compiled, sets = kernel.compile_batch(
        planned.simulation.SerializeToString(deterministic=True),
        kernel.simulator(_PDK),
        directory,
    )
    outputs: dict[str, bytes] = {}
    for name, listed in sets.items():
        (directory / name).mkdir()
        for session, _ in listed:
            request = request_pb2.SessionRequest.FromString(
                (directory / "_requests" / name / f"{session}.binpb").read_bytes()
            )
            if edit is not None:
                request = edit(request)
            found = directory / name / session
            outputs.update(
                session_testing.simulated(
                    request, pdk_lib.model_set(_PDK, name), found, timeout=120
                )
            )
            result = session_pb2.SessionResult.FromString(
                (found / kernel.SESSION).read_bytes()
            )
            result.request_digest = session
            (found / kernel.SESSION).write_bytes(
                result.SerializeToString(deterministic=True)
            )
    try:
        results, held, refusal = _decode.simulation_results(
            compiled.index,
            compiled.simulations,
            list(compiled.results),
            "decode_test",
            in_place=True,
            hold=True,
        )
        named, _, _ = _decode.simulation_results(
            compiled.index,
            compiled.simulations,
            list(compiled.results),
            "decode_test",
        )
    except ValueError as error:
        raise ProtocolError(str(error)) from None
    assert refusal is None, refusal
    assert named == results, "held and named decode alike"
    (found_result,) = results
    readers: dict[str, PlotReader] = {
        "memory": _plots.MemoryPlots(held),
        "files": _plots.Plots(list(compiled.results)),
    }
    return protocol_pb2.SimulationResult.FromString(found_result), readers, outputs


def _read(
    test: unittest.TestCase, planned: protocol_pb2.PlannedSimulation
) -> tuple[dict[str, tuple[Result, ...]], dict[str, bytes]]:
    """The analyses of `planned`'s session as a type reads them, through
    each reader, by its kind, and ngspice's outputs, by their names
    (`_decoded`)."""
    result, readers, outputs = _decoded(test, planned)
    read = {
        kind: results_of([result], WorkflowState(), plots).sessions[0]
        for kind, plots in readers.items()
    }
    return read, outputs


def _bits(values: Sequence[float]) -> bytes:
    """`values`' little-endian float64 bits, in their order."""
    return struct.pack(f"<{len(values)}d", *values)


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
    def test_decoder_reads_ngspice_plots_across_all_analyses(
        self,
    ) -> None:
        """Op, Dc, Ac (complex), Tran and Noise plots from ngspice decode
        bit-for-bit identically to `_Want`, and the decoder's expected
        vectors match the deck compiler's `save` lines: the nets and the
        source of the testbench's own and the probe, as simulator.py's
        `_saved` listed them."""
        bench = _rc_bench(_nested_dut())
        (condition,) = nominal.resolve(_PDK)
        analyses = (
            Op(),
            Dc("VIN", 0.0, 1.0, 0.2),
            Ac(1e3, 1e8, 5),
            Tran(20e-9, 1e-6),
            Noise("out", "VIN", 1e3, 1e8, 5),
        )
        probes = ("DUT/X1/R1.b",)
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
        expected_saved = {"i(vvin)", "v(in)", "v(out)", "v(xdut.xx1.r1.b)"}
        self.assertEqual(
            _save_vectors(measured.alone(non_noise_compiled, _PDK).request.deck),
            expected_saved,
        )
        self.assertTrue(
            (expected_saved | {"onoise_spectrum", "inoise_spectrum"}).issubset(
                _save_vectors(measured.alone(compiled, _PDK).request.deck)
            )
        )
        self.assertEqual(list(compiled.probes), list(probes))
        read, waveforms = _read(self, compiled)
        for reader, decoded_results in read.items():
            with self.subTest(reader=reader):
                self._holds_each_analysis(analyses, decoded_results, waveforms)

    def test_a_reading_is_read_by_each_reader(self) -> None:
        """A probe of a connection's form, X1's R1's `b`, read as a reading
        (`Simulation.readings`; proposals/done/names_and_terminals.md, step 5):
        before layout the net that it is on, whose vector each reader, of
        memory and of the files, holds and gives to the bit, as one node of
        weight 1."""
        bench = _rc_bench(_nested_dut())
        (condition,) = nominal.resolve(_PDK)
        analyses = (Op(), Tran(20e-9, 1e-6))
        compiled = _compile_one(
            bench,
            condition,
            Simulation(analyses=analyses, probes=("DUT/X1/R1.b",)),
            frozenset({"DUT/X1/R1.b"}),
        )
        (planned,) = compiled.simulation.simulations
        self.assertEqual(list(planned.simulation.readings), ["DUT/X1/R1.b"])
        self.assertEqual(list(planned.simulation.probes), [])
        read, waveforms = _read(self, compiled)
        for reader, decoded_results in read.items():
            for index, got in enumerate(decoded_results):
                with self.subTest(reader=reader, analysis=index):
                    want = _Want(waveforms[f"0_{index}.raw"])
                    _assert_same_array(
                        self,
                        got.v("R1.b", inside=("DUT", "X1")),
                        want.v("R1.b", inside=("dut", "x1")),
                        "v(DUT/X1/R1.b)",
                    )

    def _holds_each_analysis(
        self,
        analyses: Sequence[Op | Dc | Ac | Tran | Noise],
        decoded_results: tuple[Result, ...],
        waveforms: dict[str, bytes],
    ) -> None:
        """Each of `analyses`' results, as a reader gives it, is `_Want`'s of
        its raw plot, to the bit."""
        self.assertEqual(len(decoded_results), len(analyses))
        for index, (analysis, got) in enumerate(
            zip(analyses, decoded_results, strict=True)
        ):
            raw_bytes = waveforms[f"0_{index}.raw"]
            want = _Want(raw_bytes)
            tag = type(analysis).__name__
            _assert_same_array(self, got.x, want.x, f"{tag}.x")
            if isinstance(analysis, Noise):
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
        (condition,) = nominal.resolve(_PDK)
        compiled = _compile_one(
            bench,
            condition,
            Simulation(analyses=(Tran(50e-9, 1e-6),)),
        )
        decoded_sim, readers, _ = _decoded(self, compiled)
        (analysis_msg,) = decoded_sim.analyses
        self.assertEqual(analysis_msg.ground, "vss")
        self.assertNotIn("vss", [n.name for n in analysis_msg.voltages])
        for reader, plots in readers.items():
            with self.subTest(reader=reader):
                (tran,) = results_of([decoded_sim], WorkflowState(), plots).sessions[0]
                self._converts_lazily(tran)

    def _converts_lazily(self, tran: Result) -> None:
        """`tran`, of a fixture whose ground is `vss`, converts each series
        at its first read alone, and gives `vss`' zeros."""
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

    def test_extracted_multilevel_probes_on_ngspice(self) -> None:
        """Probes inside an extracted block at 1, 2 and 3 levels (and a dotted
        net at level 2) resolve as simulator.py's walk resolved them and
        decode from real ngspice Op and Ac plots identically to `_Want`."""
        bench = _rc_bench(_extracted_multilevel_dut())
        (condition,) = nominal.resolve(_PDK)
        resolved = {
            "DUT/mid": Probed(("DUT",), "mid", "v(xDUT.mid)"),
            "DUT/X1/mid": Probed(("DUT", "X1"), "mid", "v(xDUT.XX1.mid)"),
            "DUT/X1/X2/tail": Probed(
                ("DUT", "X1", "X2"), "tail", "v(xDUT.XX1.XX2.tail)"
            ),
            "DUT/X1/R1.b": Probed(("DUT", "X1"), "R1.b", "v(xDUT.XX1.R1.b)"),
        }
        probes = tuple(resolved)
        analyses = (Op(), Ac(1e3, 1e7, 5))
        compiled = _compile_one(
            bench,
            condition,
            Simulation(analyses=analyses, probes=probes),
        )
        read, waveforms = _read(self, compiled)
        for reader, decoded_results in read.items():
            for index, (analysis, got) in enumerate(
                zip(analyses, decoded_results, strict=True)
            ):
                want = _Want(waveforms[f"0_{index}.raw"])
                for path, expected in resolved.items():
                    found = rust_probed(bench.package, path, _PDK)
                    self.assertEqual(found, expected)
                    _assert_same_array(
                        self,
                        got.v(found.net, inside=found.inside),
                        want.v(found.net, inside=found.inside),
                        f"{reader}: {type(analysis).__name__}.{path}",
                    )

    def test_probed_on_unit_cases(self) -> None:
        """The probe walk resolves schematic, nested, dotted and extracted
        probe paths, an extracted block's below a schematic block's too, and
        refuses the rest with its words, a top net, an instance, a port, a
        missing net and a missing nested instance, as
        ledare/sim/simulator.py's walk did (recorded before step 8 deleted
        it; framework_tests/private/pool_views_test.py holds it to them on
        real blocks' fixtures), of paths that a slash joins since
        proposals/done/looks.md, step 1, the last part the net."""
        halves, nested, wrapper = _halves().name, _nested_dut().name, _wrapper().name
        top = "top_extracted"
        port = "'y' is a port of {}; probe the net that it is connected to"
        outside = (
            "probe 'out' is not inside an instance; the testbench's own nets are "
            "always saved"
        )
        cases: list[tuple[Block, dict[str, Probed | str]]] = [
            (
                _rc_bench(_halves()),
                {
                    "DUT/R1.b": Probed(("DUT",), "R1.b", "v(xDUT.R1.b)"),
                    "DUT/X9/mid": f"probe 'DUT/X9/mid': {halves} has no instance 'X9'",
                    "out": outside,
                    "DUT": "probe 'DUT' is an instance, not a net",
                    "DUT/y": "probe 'DUT/y': " + port.format(halves),
                },
            ),
            (
                _rc_bench(_nested_dut()),
                {
                    "DUT/X1/R1.b": Probed(("DUT", "X1"), "R1.b", "v(xDUT.xX1.R1.b)"),
                    "DUT/X1": "probe 'DUT/X1' is an instance, not a net",
                    "DUT/X1/y": "probe 'DUT/X1/y': " + port.format(halves),
                    "DUT/X9/R1.b": f"probe 'DUT/X9/R1.b': {nested} has no instance "
                    "'X9'",
                    "DUT/X99/no_such_net": f"probe 'DUT/X99/no_such_net': {nested} "
                    "has no instance 'X99'",
                    "DUT/X1/X99/no_such_net": "probe 'DUT/X1/X99/no_such_net': "
                    f"{halves} has no instance 'X99'",
                },
            ),
            (
                _rc_bench(_extracted_multilevel_dut()),
                {
                    "DUT/mid": Probed(("DUT",), "mid", "v(xDUT.mid)"),
                    "DUT/X1/mid": Probed(("DUT", "X1"), "mid", "v(xDUT.XX1.mid)"),
                    "DUT/X1/X2/tail": Probed(
                        ("DUT", "X1", "X2"), "tail", "v(xDUT.XX1.XX2.tail)"
                    ),
                    "DUT/X1/R1.b": Probed(("DUT", "X1"), "R1.b", "v(xDUT.XX1.R1.b)"),
                    "DUT/y": "probe 'DUT/y': " + port.format(top),
                    "DUT/R0": f"probe 'DUT/R0': {top} has no net 'R0'",
                    "DUT/X1/nope": f"probe 'DUT/X1/nope': {top} has no net 'X1/nope'",
                    "DUT/X99/no_such_net": f"probe 'DUT/X99/no_such_net': {top} has "
                    "no net 'X99/no_such_net'",
                    "DUT": "probe 'DUT' is an instance, not a net",
                    "out": outside,
                },
            ),
            (
                _wrapped_bench(),
                {
                    "XWRAP/DUT/mid": Probed(
                        ("XWRAP", "DUT"), "mid", "v(xXWRAP.xDUT.mid)"
                    ),
                    "XWRAP/DUT/X1/mid": Probed(
                        ("XWRAP", "DUT", "X1"), "mid", "v(xXWRAP.xDUT.XX1.mid)"
                    ),
                    "XWRAP/DUT/X1/R1.b": Probed(
                        ("XWRAP", "DUT", "X1"), "R1.b", "v(xXWRAP.xDUT.XX1.R1.b)"
                    ),
                    "XWRAP/DUT": "probe 'XWRAP/DUT' is an instance, not a net",
                    "XWRAP/DUT/X99/no_such_net": "probe 'XWRAP/DUT/X99/no_such_net': "
                    f"{top} has no net 'X99/no_such_net'",
                    "XWRAP/X99/no_such_net": "probe 'XWRAP/X99/no_such_net': "
                    f"{wrapper} has no instance 'X99'",
                    "XWRAP/DUT/y": "probe 'XWRAP/DUT/y': " + port.format(top),
                },
            ),
        ]
        for bench, expected in cases:
            for path, want in expected.items():
                with self.subTest(bench=bench.name, path=path):
                    if isinstance(want, Probed):
                        self.assertEqual(rust_probed(bench.package, path, _PDK), want)
                        continue
                    with self.assertRaises(ProtocolError) as raised:
                        rust_probed(bench.package, path, _PDK)
                    self.assertEqual(str(raised.exception), want)

    def test_search_advances_and_extractions_read_the_plots_bits(self) -> None:
        """A two-stage search run through `data_run.answered_alone` sees the
        exact same IEEE-754 float64 bits in both `advance` and `extract` as
        `_Want` on the same ngspice sessions."""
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
                            probes=("DUT/X1/R1.b",),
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
                                probes=("DUT/X1/R1.b",),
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
                views={"bench": fixture_view(fixture, _PDK)},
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

        # Compare both stages against the test's own reading directly.
        for label, sim in (
            (
                "stage1",
                Simulation(
                    analyses=(Op(),),
                    probes=("DUT/X1/R1.b",),
                    drives=(drive("VIN", 1.0),),
                ),
            ),
            (
                "stage2_extract",
                Simulation(
                    analyses=(Dc("VIN", 0.0, 1.0, 0.5),),
                    probes=("DUT/X1/R1.b",),
                ),
            ),
        ):
            compiled = _compile_one(bench, condition, sim)
            _, _, waveforms = _decoded(self, compiled)
            raw_bytes = waveforms["0_0.raw"]
            want = _Want(raw_bytes)
            expected = (
                want.x.tobytes(),
                want.v("out").tobytes(),
                want.i("VIN").tobytes(),
                want.v("R1.b", inside=("DUT", "X1")).tobytes(),
            )
            self.assertEqual(seen[label], expected, label)
        extracted = unpack(answered["search"].result, AmplifierOffsetResult)
        self.assertAlmostEqual(extracted.offset.value, 10.0 / 13.0, places=6)

    def test_several_calls_of_several_sessions_and_models_read_their_own(
        self,
    ) -> None:
        """Three calls answered in process at once (`data_run.
        answered_alone`), each of a divider of its own, one at the nominal
        condition and two of Monte Carlo samples, whose sessions simulate
        with the models that deal mismatch, each planning two simulations
        that drive the source at 1 V and 2 V: each call's extraction, of the
        readers of memory joined for the batch, reads its own sessions'
        values, each its own divider's of each drive."""
        seen: list[tuple[float, ...]] = []

        class _Twice:
            parameters = AmplifierOffsetParameters
            result = AmplifierOffsetResult

            def plan(
                self, parameters: AmplifierOffsetParameters, fixture: Fixture
            ) -> tuple[Simulation, ...]:
                return tuple(
                    Simulation(analyses=(Op(),), drives=(drive("VIN", volts),))
                    for volts in (1.0, 2.0)
                )

            def extract(
                self,
                parameters: AmplifierOffsetParameters,
                fixture: Fixture,
                results: Results,
            ) -> AmplifierOffsetResult:
                read = tuple(
                    op.scalar_v(parameters.held.name) for (op,) in results.sessions
                )
                seen.append(read)
                return AmplifierOffsetResult(offset=Quantity(value=read[0], unit="V"))

        def divider(name: str, lower_ohms: float) -> Block:
            """VIN into 1 kOhm over `lower_ohms` to ground, `out` between."""
            netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
            netlist.add("VIN", parts.vsource(0.0), p="in", n="gnd")
            netlist.add("RU", parts.resistor(1e3), a="in", b="out")
            netlist.add("RL", parts.resistor(lower_ohms), a="out", b="gnd")
            return netlist.build(name, [ground("gnd")])

        (nominal_condition,) = nominal.resolve(_PDK)
        calls = {
            "nominal": (divider("half", 1e3), nominal_condition, 0.5),
            "sample_1": (
                divider("quarter", 1e3 / 3.0),
                Condition(_PDK, sample=1, mismatch=True),
                0.25,
            ),
            "sample_2": (
                divider("three_quarters", 3e3),
                Condition(_PDK, sample=2, mismatch=True),
                0.75,
            ),
        }
        parameters = pack(
            AmplifierOffsetParameters(inp=Net(name="in"), held=Net(name="out"))
        )
        fixtures = {name: fixture_proto(bench) for name, (bench, _, _) in calls.items()}
        planned_calls = data_run.PlannedCalls(
            requests=protocol_pb2.Requests(
                views={
                    name: fixture_view(fixture, _PDK)
                    for name, fixture in fixtures.items()
                },
                requests=[
                    protocol_pb2.Request(
                        id=name,
                        parameters=parameters,
                        fixture=name,
                        plan=protocol_pb2.Plan(),
                    )
                    for name in calls
                ],
            ),
            compile_inputs=protocol_pb2.CompileInputs(
                fixtures=fixtures,
                calls=[
                    protocol_pb2.CompileCall(
                        id=name, fixture=name, condition=condition_proto(condition)
                    )
                    for name, (_, condition, _) in calls.items()
                ],
            ),
        )
        # The sessions that the calls plan: two each, of the sets of models
        # that their conditions say.
        compiled = compile_responses(
            planned_calls.compile_inputs,
            program.respond(_Twice(), planned_calls.requests),
            pdk=_PDK,
        )
        self.assertEqual(
            {
                response.id: [
                    measured.alone(simulation, _PDK).member.set
                    for simulation in response.planned.simulations
                ]
                for response in compiled.responses
            },
            {
                "nominal": ["ordinary", "ordinary"],
                "sample_1": ["mismatch", "mismatch"],
                "sample_2": ["mismatch", "mismatch"],
            },
        )
        answered = data_run.answered_alone(_Twice, planned_calls, _PDK)
        self.assertEqual(
            [answered[name].WhichOneof("outcome") for name in calls],
            ["result"] * 3,
            answered,
        )
        self.assertEqual(len(seen), 3)
        for (name, (_, _, share)), read in zip(calls.items(), seen, strict=True):
            for got, volts in zip(read, (1.0, 2.0), strict=True):
                self.assertAlmostEqual(got, share * volts, places=9, msg=name)

    def test_long_main_line_net_saved_and_missing_refused(self) -> None:
        """The deck compiler writes the saved vectors straight onto its main `save`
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
        (condition,) = nominal.resolve(_PDK)
        compiled = _compile_one(
            bench,
            condition,
            Simulation(analyses=(Op(),)),
        )
        deck = measured.alone(compiled, _PDK).request.deck
        # Main `save` line contains `v(<long_net>)` (>500 chars) without filtering.
        self.assertIn(f"v({long_net})", deck)
        # `_saves` drops the >500-char capture extra `v(xDUT.<long_inner>)`.
        self.assertNotIn(f"v(xDUT.{long_inner})", deck)

        # 1. With the real compiled deck, ngspice saves the 503-char main-line
        # vector; the decoder decodes it bit-for-bit identically to `_Want`,
        # does not require the unprobed >500-char inner net, and raises
        # `KeyError` when reading that unprobed net.
        read, saved_raw = _read(self, compiled)
        raw_saved = saved_raw["0_0.raw"]
        want_saved = _Want(raw_saved)
        with self.assertRaises(KeyError):
            want_saved.v(long_inner, inside=("DUT",))
        for reader, (got_saved,) in read.items():
            _assert_same_array(
                self, got_saved.v("out"), want_saved.v("out"), f"{reader}: saved.out"
            )
            _assert_same_array(
                self,
                got_saved.v(long_net),
                want_saved.v(long_net),
                f"{reader}: saved.long_net",
            )
            self.assertAlmostEqual(got_saved.scalar_v(long_net), 0.5, places=12)
            with self.assertRaises(KeyError):
                got_saved.v(long_inner, inside=("DUT",))

        # 2. If the >500-char main-line vector is missing from the raw plot,
        # the decoder refuses the plot rather than silently omitting it.
        def stripped(request: request_pb2.SessionRequest) -> request_pb2.SessionRequest:
            found = request_pb2.SessionRequest()
            found.CopyFrom(request)
            found.deck = found.deck.replace(f" v({long_net})", "").replace(
                f"v({long_net}) ", ""
            )
            # Its table names no vector that its deck doesn't save, which the
            # solve program would refuse; the reader's table is the index's.
            for table in found.tables:
                kept = [
                    named
                    for named in table.vectors
                    if named.ngspice.lower() != f"v({long_net})"
                ]
                del table.vectors[:]
                table.vectors.extend(kept)
            return found

        with self.assertRaisesRegex(
            ProtocolError, f"has no vector 'v\\({long_net}\\)'"
        ):
            _decoded(self, compiled, stripped)

    def test_case_insensitive_reads_and_probe_boundary(self) -> None:
        """`_DecodedResult` reads nets, sources and probes case-insensitively,
        as ngspice's own names of them are, and preserves the boundary
        between `inside` instances and dotted net names."""
        bench = _rc_bench(_extracted_multilevel_dut())
        (condition,) = nominal.resolve(_PDK)
        probes = ("DUT/X1/mid", "DUT/X1/R1.b")
        compiled = _compile_one(
            bench,
            condition,
            Simulation(analyses=(Op(),), probes=probes),
        )
        read, waveforms = _read(self, compiled)
        raw_bytes = waveforms["0_0.raw"]
        want = _Want(raw_bytes)
        for reader, (got,) in read.items():
            with self.subTest(reader=reader):
                # Case-insensitive reads match ngspice's own names.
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
                # `DUT/X1/mid` is `inside=("DUT", "X1"), net="mid"`, NOT `inside=("DUT",), net="X1.mid"`.
                with self.assertRaises(KeyError):
                    want.v("X1.mid", inside=("DUT",))
                with self.assertRaises(KeyError):
                    got.v("X1.mid", inside=("DUT",))
                # `DUT/X1/R1.b` is `inside=("DUT", "X1"), net="R1.b"`, NOT `inside=("DUT", "X1", "R1"), net="b"`.
                with self.assertRaises(KeyError):
                    want.v("b", inside=("DUT", "X1", "R1"))
                with self.assertRaises(KeyError):
                    got.v("b", inside=("DUT", "X1", "R1"))

    def test_complex_sweep_bits_on_edge_cases(self) -> None:
        """A complex plot's parts, signed zeros, infinities and NaNs among
        them, reach each reader's vectors as the file holds them, to the bit
        of `_Want`'s (the reader of a stage keeps them as the file holds
        them: ledare/spec/runner/stages_tests.rs). And `Result` makes of them
        what rawfile.py's reader and
        simulator.py's `Result` made of the same plot on main (`716cb8b5c`),
        using its conversion, `real + 1j * imag`, whose
        real part is NaN where the imaginary part is infinite or NaN, and
        +0.0 of `(-0.0, +0.0)`; and whose imaginary part is +0.0 of -0.0."""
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
        want = _Want(raw_bytes)
        # The plot as a solve program writes it of that raw plot, each vector
        # by its label and each part as the raw file holds it, and its
        # analysis's result, which names it and each series its vector there.
        results = _directory(self)
        (results / "cx").mkdir()
        columns: list[bytes] = []
        for vector in (
            want.vector("frequency"),
            want.v("in"),
            want.v("out"),
            want.i("VIN"),
        ):
            columns += [
                vector.real.astype("=f8").tobytes(),
                vector.imag.astype("=f8").tobytes(),
            ]
        _writer.write_plot(
            results / "cx" / "0_0.arrow",
            "ac",
            True,
            [
                ("frequency", "frequency"),
                ("v(in)", "voltage"),
                ("v(out)", "voltage"),
                ("i(VIN)", "current"),
            ],
            columns,
        )
        (results / "cx" / kernel.SESSION).write_bytes(
            session_pb2.SessionResult(request_digest="cx").SerializeToString(
                deterministic=True
            )
        )
        decoded_sim = protocol_pb2.SimulationResult(
            analyses=[
                protocol_pb2.AnalysisResult(
                    sweep=protocol_pb2.Series(vector=0),
                    voltages=[
                        protocol_pb2.Named(
                            name="in", values=protocol_pb2.Series(vector=1)
                        ),
                        protocol_pb2.Named(
                            name="out", values=protocol_pb2.Series(vector=2)
                        ),
                    ],
                    currents=[
                        protocol_pb2.Named(
                            name="VIN", values=protocol_pb2.Series(vector=3)
                        )
                    ],
                    ground="gnd",
                    plot=protocol_pb2.Plot(
                        set="ordinary",
                        session="cx",
                        file="0_0.arrow",
                        points=len(pairs),
                    ),
                )
            ]
        )
        files = _plots.Plots([("ordinary", results)])
        of_files = files.plot("ordinary", "cx", "0_0.arrow", len(pairs))
        readers: dict[str, PlotReader] = {
            "memory": _plots.MemoryPlots(
                [
                    (
                        "ordinary",
                        "cx",
                        "0_0.arrow",
                        len(pairs),
                        [(index, *of_files.vector(index)) for index in range(4)],
                    )
                ]
            ),
            "files": files,
        }
        # `(-0.0, +0.0)` and `(42.0, NaN)` themselves, to the bit; selected
        # with `math.copysign`, as `-0.0 == 0.0`.
        neg_zero_idx = next(
            i
            for i, (r, im) in enumerate(pairs)
            if r == 0.0
            and math.copysign(1.0, r) < 0.0
            and im == 0.0
            and math.copysign(1.0, im) > 0.0
        )
        self.assertEqual(neg_zero_idx, len(atoms))
        nan_imag_idx = next(
            i for i, (r, im) in enumerate(pairs) if r == 42.0 and np.isnan(im)
        )
        # Apply the legacy conversion to the independent raw-file reader's
        # vectors on this host: arithmetic NaNs can have different sign bits
        # on ARM64 and x86-64, so their recorded hashes aren't portable.
        vector = want.vector("frequency")
        with np.errstate(invalid="ignore"):
            legacy = vector.real + 1j * vector.imag
        # Of finite non-zero parts, `Result` holds what the file does.
        plain = [
            i
            for i, (r, im) in enumerate(pairs)
            if r in (1.0, -1.0, 42.0) and im in (1.0, -1.0, 42.0)
        ]
        self.assertEqual(len(plain), 9)

        (analysis,) = decoded_sim.analyses
        (out,) = [found for found in analysis.voltages if found.name == "out"]
        place = analysis.plot
        for reader, plots in readers.items():
            # The reader: each part as the file holds it.
            plot = plots.plot(place.set, place.session, place.file, place.points)
            for label, series, wanted in (
                ("sweep", analysis.sweep, want.vector("frequency")),
                ("v(out)", out.values, want.v("out")),
            ):
                real, imaginary = plot.vector(series.vector)
                self.assertEqual(
                    np.frombuffer(real, dtype=np.float64).astype("<f8").tobytes(),
                    wanted.real.astype("<f8").tobytes(),
                    f"{reader}: {label}",
                )
                self.assertEqual(
                    np.frombuffer(imaginary, dtype=np.float64).astype("<f8").tobytes(),
                    wanted.imag.astype("<f8").tobytes(),
                    f"{reader}: {label}",
                )
            sweep, _ = plot.vector(analysis.sweep.vector)
            self.assertEqual(
                _bits(
                    np.frombuffer(sweep, dtype=np.float64)[
                        [neg_zero_idx, nan_imag_idx]
                    ].tolist()
                ),
                struct.pack("<2d", -0.0, 42.0),
                reader,
            )
            # And `Result` makes of them what rawfile.py's reader did.
            (got,) = results_of([decoded_sim], WorkflowState(), plots).sessions[0]
            _assert_same_array(self, got.x, legacy.real, f"{reader}: legacy sweep")
            _assert_same_array(self, got.v("out"), legacy, f"{reader}: legacy v(out)")
            self.assertEqual(
                got.x[neg_zero_idx : neg_zero_idx + 1].tobytes(),
                struct.pack("<d", 0.0),
                reader,
            )
            self.assertTrue(np.isnan(got.x[nan_imag_idx]), reader)
            self.assertEqual(got.x[plain].tobytes(), want.x[plain].tobytes(), reader)
            self.assertEqual(
                got.v("out")[plain].tobytes(), want.v("out")[plain].tobytes(), reader
            )

    def test_fixture_view_matches_testbench_and_resolves_probes(self) -> None:
        """`decode.fixture_view` exposes top-module nets, ground, voltage
        sources (excluding current sources), and deduplicated sorted probes
        across schematic and multi-level extracted SPICE blocks; `DUT/X1/R1.b`
        in a module of cards without its schematic is the cards' own net of
        that name, as no schematic gives R1 a terminal there."""
        bench = _rc_bench(_extracted_multilevel_dut(), ground_name="vss")
        fixture = fixture_proto(bench)
        view = fixture_view(
            fixture,
            _PDK,
            ("DUT/X1/X2/tail", "DUT/mid", "DUT/X1/mid", "DUT/mid"),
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
                ("DUT/X1/X2/tail", ["DUT", "X1", "X2"], "tail"),
                ("DUT/X1/mid", ["DUT", "X1"], "mid"),
                ("DUT/mid", ["DUT"], "mid"),
            ],
        )
        (dotted,) = fixture_view(fixture, _PDK, ("DUT/X1/R1.b",)).probes
        self.assertEqual(
            (list(dotted.inside), dotted.net, dotted.reading),
            (["DUT", "X1"], "R1.b", False),
        )
        with self.assertRaisesRegex(ProtocolError, "has no net"):
            fixture_view(fixture, _PDK, ("DUT/no_such_net",))
        with self.assertRaisesRegex(ProtocolError, "is a port"):
            fixture_view(fixture, _PDK, ("DUT/a",))

    def test_fixture_view_reads_a_diodes_diffusions_side_of_its_pdk(self) -> None:
        """Of a PDK, `decode.fixture_view` reads an N+ diode's cathode, its
        diffusion's side, and refuses its anode, on the substrate, as the
        runner's planning and the compile program do; without one it reads
        either side (ledare/spec/runner/lookup.rs, `fixture_view_of`)."""
        fixture = fixture_proto(_rc_bench(_diode_dut()))
        (cathode,) = fixture_view(fixture, _PDK, ("DUT/D.c",)).probes
        self.assertTrue(cathode.reading)
        with self.assertRaisesRegex(
            ProtocolError, "an N\\+ diode's anode, the substrate"
        ):
            fixture_view(fixture, _PDK, ("DUT/D.a",))
        (anode,) = fixture_view(fixture, None, ("DUT/D.a",)).probes
        self.assertTrue(anode.reading)


def _op_session(directory: Path, value: float) -> None:
    """A session's directory as a solve program writes it, of an operating
    point's plot, `0_0.arrow`, of `v(in)` at `value`, and its protobuf."""
    directory.mkdir()
    _writer.write_plot(
        directory / "0_0.arrow",
        "op",
        False,
        [("v(in)", "voltage")],
        [struct.pack("=d", value)],
    )
    (directory / kernel.SESSION).write_bytes(
        session_pb2.SessionResult(request_digest=directory.name).SerializeToString(
            deterministic=True
        )
    )


def _op_result(name: str, session: str) -> protocol_pb2.SimulationResult:
    """The result of an operating point of `_op_session`'s, of the set
    `name`, which names its plot of the session `session`."""
    return protocol_pb2.SimulationResult(
        analyses=[
            protocol_pb2.AnalysisResult(
                sweep=protocol_pb2.Series(vector=0),
                voltages=[
                    protocol_pb2.Named(name="in", values=protocol_pb2.Series(vector=0))
                ],
                ground="gnd",
                plot=protocol_pb2.Plot(
                    set=name, session=session, file="0_0.arrow", points=1
                ),
            )
        ]
    )


def _divider_op() -> protocol_pb2.PlannedSimulation:
    """An operating point of a divider of `_PDK`'s, compiled at its nominal
    condition."""
    netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    netlist.add("VIN", parts.vsource(1.0), p="in", n="gnd")
    netlist.add("RU", parts.resistor(1e3), a="in", b="out")
    netlist.add("RL", parts.resistor(1e3), a="out", b="gnd")
    (condition,) = nominal.resolve(_PDK)
    return _compile_one(
        netlist.build("divider", [ground("gnd")]),
        condition,
        Simulation(analyses=(Op(),)),
    )


class KeptTest(unittest.TestCase):
    """The directories that the framework keeps for a type's program, which
    maps their plots in place, so that nothing modifies a session of them
    once it is there."""

    def _kept(self) -> Kept:
        kept = Kept(prefix="decode-test-kept-")
        self.addCleanup(shutil.rmtree, kept.root, ignore_errors=True)
        return kept

    def test_each_simulation_has_a_directory_of_its_own(self) -> None:
        """Two sessions of one request, as two batches leave them, get two
        directories in their set's, each named by the request's digest and
        apart, and each its own result; a session of another set in its
        set's; and a synthetic session that fails to be written leaves no
        directory."""
        kept = self._kept()
        found = []
        for value in (1.0, 2.0):
            batch = _directory(self)
            (batch / "ordinary").mkdir()
            _op_session(batch / "ordinary" / "k1", value)
            renamed = kept.keep([("ordinary", batch / "ordinary")])
            own = renamed["ordinary", "k1"]
            self.assertTrue(own.startswith("k1-"), own)
            self.assertTrue((kept.directories["ordinary"] / own).is_dir())
            found.append(_op_result("ordinary", own))
        first, second = (result.analyses[0].plot.session for result in found)
        self.assertNotEqual(first, second)
        read = [
            results_of([result], WorkflowState(), kept.reader()).sessions[0][0]
            for result in found
        ]
        self.assertEqual([op.scalar_v("in") for op in read], [1.0, 2.0])
        batch = _directory(self)
        (batch / "mismatch").mkdir()
        _op_session(batch / "mismatch" / "k1", 3.0)
        renamed = kept.keep([("mismatch", batch / "mismatch")])
        self.assertTrue(
            (kept.directories["mismatch"] / renamed["mismatch", "k1"]).is_dir()
        )
        (dealt,) = results_of(
            [_op_result("mismatch", renamed["mismatch", "k1"])],
            WorkflowState(),
            kept.reader(),
        ).sessions[0]
        self.assertEqual(dealt.scalar_v("in"), 3.0)

        def fails(directory: Path) -> None:
            (directory / "0_0.arrow").write_bytes(b"")
            raise RuntimeError("the simulation failed")

        with self.assertRaisesRegex(RuntimeError, "the simulation failed"):
            kept.session("ordinary", "k2", fails)
        self.assertEqual(
            sorted(entry.name[:3] for entry in kept.directories["ordinary"].iterdir()),
            ["k1-", "k1-"],
        )

    def test_a_simulation_that_fails_keeps_nothing(self) -> None:
        """A simulation whose session fails keeps nothing of its batch."""
        kept = self._kept()

        def failing(
            request: bytes,
            plots: Sequence[str],
            model_root: Path,
            ngspice: str,
            environment: Mapping[str, str],
            *,
            timeout: int | None,
            directory: Path,
            program: str | None = None,
        ) -> session_pb2.SessionResult:
            raise kernel.SimulationError("the session failed")

        with self.assertRaisesRegex(kernel.SimulationError, "the session failed"):
            sessions.kept(
                [_divider_op()],
                _PDK,
                "the call",
                solve=failing,
                timeout=60,
                into=kept,
            )
        self.assertEqual(kept.results(), [])

    def test_a_session_is_named_where_a_program_finds_it(self) -> None:
        """Each simulation of a request runs, its session kept in a
        directory of its own, which its result names it by and its reader
        finds among the directories."""
        kept = self._kept()
        planned = _divider_op()
        places = []
        for _ in range(2):
            (result,) = sessions.kept(
                [planned], _PDK, "the call", timeout=60, into=kept
            )
            (analysis,) = result.analyses
            place = analysis.plot
            self.assertTrue(
                (kept.directories[place.set] / place.session / place.file).is_file()
            )
            (op,) = results_of([result], WorkflowState(), kept.reader()).sessions[0]
            self.assertAlmostEqual(op.scalar_v("out"), 0.5, places=9)
            places.append(place.session)
        self.assertNotEqual(places[0], places[1])

    def test_one_kept_is_made_of_first_uses_at_once(self) -> None:
        """Of first uses at once, of threads that a barrier lets go
        together, one `Kept` is made, which every use is given; without the
        lock, as the race that it closes shows, each would make its own."""
        made: list[Kept] = []

        class Slow(Kept):
            def __init__(self) -> None:
                # Long enough that every thread reaches the first use's check
                # while the first is still making its own.
                time.sleep(0.5)
                super().__init__(prefix="decode-test-kept-")
                made.append(self)

        def first_uses(threads: int) -> list[Kept]:
            barrier = threading.Barrier(threads)
            found: list[Kept] = []

            def use() -> None:
                barrier.wait()
                found.append(decode.kept_results())

            running = [threading.Thread(target=use) for _ in range(threads)]
            for thread in running:
                thread.start()
            for thread in running:
                thread.join()
            return found

        with (
            mock.patch.object(decode, "Kept", Slow),
            mock.patch.object(decode, "_kept", []),
        ):
            found = first_uses(4)
        for kept in made:
            self.addCleanup(shutil.rmtree, kept.root, ignore_errors=True)
        self.assertEqual(len(made), 1)
        self.assertEqual({id(kept) for kept in found}, {id(made[0])})
        # The race that the lock closes.
        made.clear()
        with (
            mock.patch.object(decode, "Kept", Slow),
            mock.patch.object(decode, "_kept", []),
            mock.patch.object(decode, "_kept_made", contextlib.nullcontext()),
        ):
            first_uses(4)
        for kept in made:
            self.addCleanup(shutil.rmtree, kept.root, ignore_errors=True)
        self.assertGreater(len(made), 1)

    def test_a_child_forked_as_the_kept_is_made_makes_its_own(self) -> None:
        """A child forked while another thread holds the first use's lock,
        making the `Kept`, doesn't wait on the lock that it inherited held,
        which no thread of its own would release: it makes a `Kept` of its
        own. Without the lock made anew in the child, it would wait until
        its alarm ends it."""
        holding = threading.Event()
        release = threading.Event()

        def hold() -> None:
            with decode._kept_made:
                holding.set()
                release.wait(30)

        holder = threading.Thread(target=hold)
        with mock.patch.object(decode, "_kept", []):
            holder.start()
            try:
                self.assertTrue(holding.wait(30))
                child = os.fork()
                if child == 0:
                    # The child: it exits here, whatever happens, and the
                    # alarm ends it where it waits on the lock.
                    code = 1
                    try:
                        signal.alarm(10)
                        kept = decode.kept_results()
                        shutil.rmtree(kept.root, ignore_errors=True)
                        code = 0
                    finally:
                        os._exit(code)
                _, status = os.waitpid(child, 0)
            finally:
                release.set()
                holder.join()
        self.assertEqual(os.waitstatus_to_exitcode(status), 0)

    def test_a_sets_directory_that_a_child_made_is_the_parents_too(self) -> None:
        """A child forked of a process whose `Kept` was made before it, that
        makes a set's directory first, as the testing facade's `synthetic`,
        leaves the parent's next use of it to take it as it is: without, the
        parent's would raise FileExistsError. Each keeps its sessions apart
        in it."""
        kept = decode.Kept(prefix="decode-test-forked-set-")
        self.addCleanup(shutil.rmtree, kept.root, ignore_errors=True)
        child = os.fork()
        if child == 0:
            code = 1
            try:
                signal.alarm(10)
                kept.session("synthetic", "child", lambda directory: None)
                code = 0
            finally:
                os._exit(code)
        _, status = os.waitpid(child, 0)
        self.assertEqual(os.waitstatus_to_exitcode(status), 0)
        found = kept.directory("synthetic")
        self.assertEqual(found, kept.root / "synthetic")
        own = kept.session("synthetic", "parent", lambda directory: None)
        self.assertEqual(own.path.parent, found)
        self.assertEqual(
            sorted(entry.name.split("-")[0] for entry in found.iterdir()),
            ["child", "parent"],
        )

    def test_a_child_forked_as_a_kept_is_held_takes_a_lock_of_its_own(self) -> None:
        """A child forked while another thread holds a `Kept`'s lock, making
        one of its directories, doesn't wait on the lock that it inherited
        held, which no thread of its own would release: it reads and makes
        the `Kept`'s directories. Without its lock made anew in the child, it
        would wait until its alarm ends it."""
        kept = decode.Kept(prefix="decode-test-forked-lock-")
        self.addCleanup(shutil.rmtree, kept.root, ignore_errors=True)
        holding = threading.Event()
        release = threading.Event()

        def hold() -> None:
            with kept._made:
                holding.set()
                release.wait(30)

        holder = threading.Thread(target=hold)
        holder.start()
        try:
            self.assertTrue(holding.wait(30))
            child = os.fork()
            if child == 0:
                code = 1
                try:
                    signal.alarm(10)
                    kept.results()
                    kept.directory("ordinary")
                    code = 0
                finally:
                    os._exit(code)
            _, status = os.waitpid(child, 0)
        finally:
            release.set()
            holder.join()
        self.assertEqual(os.waitstatus_to_exitcode(status), 0)

    def test_only_the_process_that_made_them_removes_them(self) -> None:
        """At exit, the directories are removed by the process that made
        them, and not by one forked of it."""
        root = Path(tempfile.mkdtemp(prefix="decode-test-removed-"))
        self.addCleanup(shutil.rmtree, root, ignore_errors=True)
        _removed_by(os.getpid() + 1, root)
        self.assertTrue(root.is_dir())
        _removed_by(os.getpid(), root)
        self.assertFalse(root.exists())


if __name__ == "__main__":
    unittest.main()
