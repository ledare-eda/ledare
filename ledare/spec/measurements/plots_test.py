# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests what a type reads of an analysis result that names its plot
(protocol.proto's `Plot`, `Series.vector`) against what it reads of the same
result holding its values, as the runner's decoder gives them
(framework/decode.py), of the same Arrow files, which the kernel's writer
made of raw plots that the test writes:

- every series of a real plot, a complex one and a noise analysis's, a name
  that a plot repeats, signed zeros, infinities and NaNs with payloads among
  their values, to the bit, through `Result` and through a type's program,
  on an extraction, an advance and a show;
- what is refused, and as whose: a name that isn't one entry's, a vector
  past the plot's, a file of other points, a missing directory or file, a
  series of both forms, as the call's error; what the filesystem fails to
  give, as the program's failure;
- that a plot is opened at the first read of a value alone, once, and that
  reading a vector reads none of the others into memory.
"""

from __future__ import annotations

import gc
import shutil
import struct
import tempfile
import tracemalloc
import unittest
from collections.abc import Sequence
from pathlib import Path

import numpy as np

from ledare.circuit import circuit_pb2
from ledare.quantity.quantity import Quantity
from ledare.schematic import parts
from ledare.schematic.schematic import Block, Netlist, ground, inp, out
from ledare.sim import session_testing
from ledare.spec.measurements import _plots, harness, protocol_pb2
from ledare.spec.measurements.framework.decode import fixture_view, simulation_result
from ledare.spec.measurements.framework.protocol import fixture_proto
from ledare.spec.measurements.library.low_pass_response_pb2 import (
    LowPassResponseParameters,
    LowPassResponseResult,
)
from ledare.spec.measurements.measurement_type import Result
from ledare.spec.measurements.protocol import ProtocolError, pack, results_of
from ledare.spec.measurements.roles_pb2 import Net, Source
from ledare.spec.measurements.testdata.reading_pb2 import (
    ReadingParameters,
    ReadingResult,
)
from ledare.spec.preparation_pb2 import PreparedSession, WorkflowState

_READING = "_main/ledare/spec/measurements/testdata/reading_program"
_LOW_PASS = "_main/ledare/spec/measurements/library/low_pass_response_program"

# Values that a plot keeps as its file holds them: signed zeros,
# infinities, and NaNs, quiet and signalling, of either sign, with payloads.
_SPECIAL = (
    0.0,
    -0.0,
    1.0,
    -42.5,
    float("inf"),
    float("-inf"),
    *struct.unpack(
        "<4d",
        struct.pack(
            "<4Q",
            0x7FF8_0000_0000_0000,
            0xFFF8_0000_0000_0123,
            0x7FF0_0000_0000_0001,
            0x7FF4_0000_DEAD_BEEF,
        ),
    ),
)


def _halves() -> Block:
    """A resistor divider with a dotted internal net `R1.b`."""
    netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    netlist.add("R1", parts.resistor(1e3), a="a", b="R1.b")
    netlist.add("R2", parts.resistor(2e3), a="R1.b", b="y")
    return netlist.build("halves", [inp("a"), out("y")])


def _bench() -> Block:
    """A testbench driving `_halves` from VIN, of AC magnitude 1, into an
    RC load: its nets `in` and `out`, its ground `gnd`."""
    netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    netlist.add("VIN", parts.vsource(1.0, ac=1.0), p="in", n="gnd")
    netlist.add("DUT", _halves(), a="in", y="out")
    netlist.add("RLOAD", parts.resistor(10e3), a="out", b="gnd")
    netlist.add("CLOAD", parts.capacitor(10e-12), a="out", b="gnd")
    return netlist.build("plots_bench", [ground("gnd")])


_FIXTURE = fixture_proto(_bench())
_PROBE = "DUT.R1.b"


def _raw(
    name: str, complex_: bool, variables: Sequence[tuple[str, str]], values: np.ndarray
) -> bytes:
    """A binary raw plot of `variables`, each its name and kind, whose
    values are `values`' rows, a point each: of a complex plot, its
    variables' real and imaginary parts in turn."""
    points = values.shape[0]
    header = (
        "Title: plots_test\n"
        f"Plotname: {name}\n"
        f"Flags: {'complex' if complex_ else 'real'}\n"
        f"No. Variables: {len(variables)}\n"
        f"No. Points: {points}\n"
        "Variables:\n"
        + "".join(
            f"\t{index}\t{variable}\t{kind}\n"
            for index, (variable, kind) in enumerate(variables)
        )
        + "Binary:\n"
    ).encode("ascii")
    return header + values.astype("<f8").tobytes()


def _special_column(points: int, shift: int) -> np.ndarray:
    """`points` values cycling through `_SPECIAL` from `shift`, as bits."""
    bits = np.array(_SPECIAL, dtype="<f8").view("<u8")
    return np.roll(np.resize(bits, points), shift).view("<f8")


# A transient's real plot: the testbench's nets, its source's current and
# the probe, `v(out)` and the sweep's name each twice, the later of which
# the decoder reads; its values each column of `_SPECIAL` but the time.
_REAL_VARIABLES = (
    ("time", "time"),
    ("v(in)", "voltage"),
    ("v(out)", "voltage"),
    ("i(vvin)", "current"),
    ("v(xDUT.R1.b)", "voltage"),
    ("V(OUT)", "voltage"),
    ("TIME", "time"),
)


def _real_raw() -> bytes:
    points = 30
    columns = [np.linspace(0.0, 1e-6, points)] + [
        _special_column(points, shift) for shift in range(1, len(_REAL_VARIABLES))
    ]
    return _raw("Transient Analysis", False, _REAL_VARIABLES, np.stack(columns, 1))


# An AC analysis's complex plot, each of its vectors' every pair of
# `_SPECIAL` as its real and imaginary parts.
_COMPLEX_VARIABLES = (
    ("frequency", "frequency"),
    ("v(in)", "voltage"),
    ("v(out)", "voltage"),
    ("i(vvin)", "current"),
    ("v(xdut.r1.b)", "voltage"),
)


def _complex_raw() -> bytes:
    pairs = [(re, im) for re in _SPECIAL for im in _SPECIAL]
    bits = np.array(pairs, dtype="<f8")
    # The frequency's imaginary parts zeros of either sign.
    signed_zeros = np.where(np.arange(len(pairs)) % 2 == 0, 0.0, -0.0)
    frequency = np.stack([np.geomspace(1e3, 1e8, len(pairs)), signed_zeros], 1)
    columns = [frequency] + [np.roll(bits, shift, 0) for shift in range(4)]
    return _raw("AC Analysis", True, _COMPLEX_VARIABLES, np.concatenate(columns, 1))


_NOISE_VARIABLES = (
    ("frequency", "frequency"),
    ("onoise_spectrum", "voltage"),
    ("inoise_spectrum", "voltage"),
)


def _noise_raw() -> bytes:
    points = 20
    columns = [
        np.geomspace(1e3, 1e8, points),
        _special_column(points, 2),
        _special_column(points, 5),
    ]
    return _raw(
        "Noise Spectral Density Curves", False, _NOISE_VARIABLES, np.stack(columns, 1)
    )


def _low_pass_raw(cutoff_hz: float) -> bytes:
    """A low-pass response of one pole at `cutoff_hz` from 1 kHz to 100 MHz,
    5 points a decade, and VIN's current."""
    frequency = np.geomspace(1e3, 1e8, 26)
    response = 1.0 / (1.0 + 1j * frequency / cutoff_hz)
    columns = [
        frequency,
        np.zeros_like(frequency),
        np.ones_like(frequency),
        np.zeros_like(frequency),
        response.real,
        response.imag,
        -response.real / 3e3,
        -response.imag / 3e3,
        (response.real + 2.0) / 3.0,
        response.imag / 3.0,
    ]
    return _raw("AC Analysis", True, _COMPLEX_VARIABLES, np.stack(columns, 1))


# The session of each kind of plot, its analyses' commands and prefixes.
_ANALYSES = (
    ("tran 1e-8 1e-6", "transient analysis", _REAL_VARIABLES),
    ("ac dec 5 1e3 1e8", "ac analysis", _COMPLEX_VARIABLES),
    (
        "noise v(out) vin dec 5 1e3 1e8",
        "noise spectral density curves",
        _NOISE_VARIABLES,
    ),
)


def _referenced(
    analysis: protocol_pb2.AnalysisResult,
    variables: Sequence[tuple[str, str]],
    plot: protocol_pb2.Plot,
) -> protocol_pb2.AnalysisResult:
    """`analysis`, which holds its values, as a result that names `plot`,
    each series the vector that the decoder read: of a name's, the last."""
    names = [name.lower() for name, _ in variables]

    def at(name: str) -> protocol_pb2.Series:
        return protocol_pb2.Series(
            vector=max(k for k, found in enumerate(names) if found == name.lower())
        )

    found = protocol_pb2.AnalysisResult()
    found.CopyFrom(analysis)
    found.sweep.CopyFrom(at(names[0]))
    for named in found.voltages:
        named.values.CopyFrom(at(f"v({named.name})"))
    for named in found.currents:
        named.values.CopyFrom(at(f"i(v{named.name})"))
    for probe in found.probes:
        path = ".".join([*(f"x{inside}" for inside in probe.inside), probe.net])
        probe.values.CopyFrom(at(f"v({path})"))
    if found.HasField("output_noise"):
        found.output_noise.CopyFrom(at("onoise_spectrum"))
    if found.HasField("input_noise"):
        found.input_noise.CopyFrom(at("inoise_spectrum"))
    found.plot.CopyFrom(plot)
    return found


def _same(
    test: unittest.TestCase, got: np.ndarray, want: np.ndarray, label: str
) -> None:
    test.assertEqual(got.dtype, want.dtype, label)
    test.assertEqual(got.shape, want.shape, label)
    test.assertFalse(got.flags.writeable, f"{label} must be read-only")
    test.assertEqual(got.tobytes(), want.tobytes(), f"{label} differs in bits")


class _Results:
    """A test's results' directories: `ordinary`, of the sessions with the
    PDK's models, and `mismatch`, of those with the models that deal
    mismatch, which the test alone writes, and removes after it."""

    def __init__(self, test: unittest.TestCase) -> None:
        root = Path(tempfile.mkdtemp(prefix="plots-test-"))
        test.addCleanup(shutil.rmtree, root)
        self.ordinary = root / "results"
        self.mismatch = root / "mismatch_results"
        self.plots = _plots.Plots([self.ordinary], [self.mismatch])

    def session(
        self, digest: str, outputs: dict[str, bytes], *, mismatch: bool = False
    ) -> Path:
        directory = (self.mismatch if mismatch else self.ordinary) / digest
        session_testing.write_session(directory, digest, outputs)
        return directory


def _inline_and_referenced(
    results: _Results,
    digest: str,
    raws: Sequence[bytes],
    analyses: Sequence[tuple[str, str, Sequence[tuple[str, str]]]],
    *,
    mismatch: bool = False,
) -> tuple[protocol_pb2.SimulationResult, protocol_pb2.SimulationResult]:
    """A session `digest` of `raws`, an analysis each, decoded as the
    runner's decoder decodes it, holding its values, and the same naming
    each analysis's plot."""
    directory = results.session(
        digest,
        {f"0_{index}.raw": raw for index, raw in enumerate(raws)},
        mismatch=mismatch,
    )
    session = PreparedSession(
        digest=digest,
        seed=0,
        commands=[command for command, _, _ in analyses],
        plot_prefixes=[prefix for _, prefix, _ in analyses],
    )
    inline = simulation_result(session, directory, _FIXTURE, probes=(_PROBE,))
    referenced = protocol_pb2.SimulationResult()
    for index, (analysis, (_, _, variables)) in enumerate(
        zip(inline.analyses, analyses, strict=True)
    ):
        points = len(analysis.sweep.real)
        referenced.analyses.append(
            _referenced(
                analysis,
                variables,
                protocol_pb2.Plot(
                    mismatch_models=mismatch,
                    session=digest,
                    file=f"0_{index}.arrow",
                    points=points,
                ),
            )
        )
    return inline, referenced


class ReferencedParityTest(unittest.TestCase):
    def test_every_series_reads_as_the_values_held(self) -> None:
        """Of a real plot that repeats names, a complex plot and a noise
        analysis's, each of signed zeros, infinities and NaNs with
        payloads, every series that `Result` gives of a result that names
        its plot is that of the result holding its values, to the bit, the
        same type, length and repr, and read-only."""
        results = _Results(self)
        inline, referenced = _inline_and_referenced(
            results, "s1", (_real_raw(), _complex_raw(), _noise_raw()), _ANALYSES
        )
        (wanted,) = results_of([inline], WorkflowState()).sessions
        (got,) = results_of([referenced], WorkflowState(), results.plots).sessions
        for index, (have, want) in enumerate(zip(got, wanted, strict=True)):
            tag = _ANALYSES[index][1]
            self.assertEqual(repr(have), repr(want), tag)
            _same(self, have.x, want.x, f"{tag} x")
            for net in ("gnd", "GND"):
                _same(self, have.v(net), want.v(net), f"{tag} v({net})")
            if tag.startswith("noise"):
                _same(self, have.onoise, want.onoise, f"{tag} onoise")
                _same(self, have.inoise, want.inoise, f"{tag} inoise")
                with self.assertRaises(KeyError):
                    have.v("out")
                continue
            for net in ("in", "out", "OUT"):
                _same(self, have.v(net), want.v(net), f"{tag} v({net})")
            _same(self, have.i("VIN"), want.i("VIN"), f"{tag} i(VIN)")
            _same(
                self,
                have.v("R1.b", inside=("DUT",)),
                want.v("R1.b", inside=("DUT",)),
                f"{tag} probe",
            )
            self.assertEqual(
                struct.pack("<d", have.scalar_v("in")),
                struct.pack("<d", want.scalar_v("in")),
                tag,
            )
            with self.assertRaises(KeyError):
                _ = have.onoise
            with self.assertRaises(KeyError):
                _ = have.inoise
            with self.assertRaises(KeyError) as raised:
                have.v("nowhere")
            with self.assertRaises(KeyError) as wanted_raised:
                want.v("nowhere")
            self.assertEqual(str(raised.exception), str(wanted_raised.exception))
        # The repeated name's later vector, as the decoder reads it.
        real = got[0]
        self.assertEqual(real.v("out").tobytes(), _special_column(30, 5).tobytes())
        self.assertEqual(real.x.tobytes(), _special_column(30, 6).tobytes())

    def test_equality_is_of_the_message_and_the_directories(self) -> None:
        """Two results that name one plot are equal where they find it in
        the same directories, and a result that names it is never equal to
        one that holds its values."""
        results = _Results(self)
        inline, referenced = _inline_and_referenced(
            results, "eq", (_real_raw(),), _ANALYSES[:1]
        )
        (analysis,) = referenced.analyses
        same = _plots.Plots([results.ordinary], [results.mismatch])
        other = _plots.Plots([results.mismatch], [results.ordinary])
        self.assertEqual(
            Result(analysis, plots=results.plots), Result(analysis, plots=same)
        )
        self.assertNotEqual(
            Result(analysis, plots=results.plots), Result(analysis, plots=other)
        )
        self.assertNotEqual(
            Result(analysis, plots=results.plots), Result(inline.analyses[0])
        )


class RefusalTest(unittest.TestCase):
    def _referenced(self, results: _Results) -> protocol_pb2.AnalysisResult:
        _, referenced = _inline_and_referenced(
            results, "r1", (_real_raw(),), _ANALYSES[:1]
        )
        return referenced.analyses[0]

    def _refused(
        self, analysis: protocol_pb2.AnalysisResult, plots: _plots.Plots | None
    ) -> str:
        with self.assertRaises(ProtocolError) as raised:
            results_of(
                [protocol_pb2.SimulationResult(analyses=[analysis])],
                WorkflowState(),
                plots,
            )
        return str(raised.exception)

    def test_names_that_are_not_one_entrys(self) -> None:
        """A session's or a file's name that would lead out of its
        directory is the call's error, before anything is read."""
        results = _Results(self)
        analysis = self._referenced(results)
        for session, file, words in (
            ("..", "0_0.arrow", "'..' isn't the name of a session's directory"),
            ("r1/..", "0_0.arrow", "'r1/..' isn't the name of a session's directory"),
            ("", "0_0.arrow", "'' isn't the name of a session's directory"),
            (
                "r1",
                "../r1/0_0.arrow",
                "'../r1/0_0.arrow' isn't the name of a plot's file",
            ),
            ("r1", ".", "'.' isn't the name of a plot's file"),
        ):
            named = protocol_pb2.AnalysisResult()
            named.CopyFrom(analysis)
            named.plot.session = session
            named.plot.file = file
            self.assertEqual(self._refused(named, results.plots), words)

    def test_series_of_both_forms_and_no_directories(self) -> None:
        """A result that names its plot names a vector of every series and
        holds no values, one that names none names no vector, and one that
        names its plot needs the results' directories."""
        results = _Results(self)
        analysis = self._referenced(results)
        held = protocol_pb2.AnalysisResult()
        held.CopyFrom(analysis)
        held.voltages[0].values.real.append(1.0)
        self.assertEqual(
            self._refused(held, results.plots),
            "voltage 'in' holds values and names a vector of its plot",
        )
        unnamed = protocol_pb2.AnalysisResult()
        unnamed.CopyFrom(analysis)
        unnamed.currents[0].values.ClearField("vector")
        self.assertEqual(
            self._refused(unnamed, results.plots),
            "current 'VIN' names no vector of its analysis result's plot",
        )
        no_sweep = protocol_pb2.AnalysisResult()
        no_sweep.CopyFrom(analysis)
        no_sweep.ClearField("sweep")
        self.assertEqual(
            self._refused(no_sweep, results.plots),
            "sweep names no vector of its analysis result's plot",
        )
        plotless = protocol_pb2.AnalysisResult()
        plotless.CopyFrom(analysis)
        plotless.ClearField("plot")
        self.assertEqual(
            self._refused(plotless, results.plots),
            "sweep names a vector, of an analysis result that names no plot",
        )
        self.assertEqual(
            self._refused(analysis, None),
            "an analysis result names its plot, and no results' directories "
            "were given to find it in",
        )

    def test_what_the_data_holds_wrongly_is_the_calls_error(self) -> None:
        """A vector past the plot's, a file of other points, and a session
        or a file that no directory of its models has, are each a
        ValueError when read, in words that name no path."""
        results = _Results(self)
        analysis = self._referenced(results)
        cases: list[tuple[protocol_pb2.AnalysisResult, str]] = []
        past = protocol_pb2.AnalysisResult()
        past.CopyFrom(analysis)
        past.voltages[1].values.vector = 7
        cases.append(
            (
                past,
                "'0_0.arrow' of 'r1' doesn't read as a plot: the plot has 7 "
                "vectors, and vector 7 was asked for",
            )
        )
        longer = protocol_pb2.AnalysisResult()
        longer.CopyFrom(analysis)
        longer.plot.points = 31
        cases.append(
            (
                longer,
                "'0_0.arrow' of 'r1' doesn't read as a plot: it has 30 points, "
                "where its result says 31",
            )
        )
        for session, file in (("r2", "0_0.arrow"), ("r1", "0_1.arrow")):
            missing = protocol_pb2.AnalysisResult()
            missing.CopyFrom(analysis)
            missing.plot.session = session
            missing.plot.file = file
            cases.append((missing, f"missing plot '{file}' of '{session}'"))
        dealt = protocol_pb2.AnalysisResult()
        dealt.CopyFrom(analysis)
        dealt.plot.mismatch_models = True
        cases.append(
            (
                dealt,
                "missing plot '0_0.arrow' of 'r1' with the models that deal mismatch",
            )
        )
        empty = protocol_pb2.AnalysisResult()
        empty.CopyFrom(analysis)
        empty.plot.file = "empty.arrow"
        (results.ordinary / "r1" / "empty.arrow").write_bytes(b"")
        cases.append(
            (empty, "'empty.arrow' of 'r1' doesn't read as a plot: the file is empty")
        )
        for given, words in cases:
            (result,) = results_of(
                [protocol_pb2.SimulationResult(analyses=[given])],
                WorkflowState(),
                results.plots,
            ).sessions[0]
            with self.assertRaises(ValueError) as raised:
                result.v("out")
            self.assertNotIsInstance(raised.exception, OSError)
            self.assertEqual(str(raised.exception), words)
            self.assertNotIn(str(results.ordinary), str(raised.exception))

    def test_what_the_filesystem_fails_to_give_is_the_machines(self) -> None:
        """A file where a session's directory is, or a directory where a
        plot's file is, is an OSError, which fails the program."""
        results = _Results(self)
        analysis = self._referenced(results)
        (results.ordinary / "file").write_bytes(b"a file")
        (results.ordinary / "dir" / "0_0.arrow").mkdir(parents=True)
        for session in ("file", "dir"):
            given = protocol_pb2.AnalysisResult()
            given.CopyFrom(analysis)
            given.plot.session = session
            (result,) = results_of(
                [protocol_pb2.SimulationResult(analyses=[given])],
                WorkflowState(),
                results.plots,
            ).sessions[0]
            with self.assertRaises(OSError):
                _ = result.x


class LazinessTest(unittest.TestCase):
    def test_a_plot_opens_at_its_first_read_once(self) -> None:
        """A result that names a plot that isn't there yet gives its repr,
        its ground's zeros of the stated points and its equality without
        looking for it; it is found at the first read of a value, and once
        open reads on though its file's name is gone."""
        results = _Results(self)
        _, referenced = _inline_and_referenced(
            results, "lazy", (_real_raw(),), _ANALYSES[:1]
        )
        (analysis,) = referenced.analyses
        later = protocol_pb2.AnalysisResult()
        later.CopyFrom(analysis)
        later.plot.session = "later"
        result = Result(later, plots=results.plots)
        self.assertEqual(repr(result), "Result(points=30)")
        self.assertEqual(result.v("gnd").tobytes(), np.zeros(30).tobytes())
        self.assertEqual(result, Result(later, plots=results.plots))
        shutil.copytree(results.ordinary / "lazy", results.ordinary / "later")
        out = result.v("out")
        (results.ordinary / "later" / "0_0.arrow").unlink()
        self.assertEqual(
            result.v("in").tobytes(),
            Result(analysis, plots=results.plots).v("in").tobytes(),
        )
        self.assertIs(result.v("out"), out)

    def test_reading_a_vector_reads_none_of_the_others(self) -> None:
        """Of a plot of 65 vectors of 20,000 points, reading one brings that
        vector's bytes into memory and no other's: what Python and NumPy
        allocate at once is about one vector's 160,000 bytes, of the plot's
        10.4 MB."""
        results = _Results(self)
        vectors, points = 65, 20_000
        values = np.arange(vectors * points, dtype=np.float64).reshape(vectors, points)
        variables = [("time", "time")] + [
            (f"v(n{k})", "voltage") for k in range(1, vectors)
        ]
        results.session(
            "wide", {"0_0.raw": _raw("Transient Analysis", False, variables, values.T)}
        )
        analysis = protocol_pb2.AnalysisResult(
            sweep=protocol_pb2.Series(vector=0),
            voltages=[
                protocol_pb2.Named(name=f"n{k}", values=protocol_pb2.Series(vector=k))
                for k in range(1, vectors)
            ],
            ground="gnd",
            plot=protocol_pb2.Plot(session="wide", file="0_0.arrow", points=points),
        )
        result = Result(analysis, plots=results.plots)
        del values
        gc.collect()
        tracemalloc.start()
        try:
            read = result.v("n7")
            _, peak = tracemalloc.get_traced_memory()
        finally:
            tracemalloc.stop()
        self.assertEqual(read[0], 7 * points)
        self.assertEqual(list(result._voltage_arrays), ["n7"])
        vector_bytes = points * 8
        self.assertGreaterEqual(peak, vector_bytes)
        self.assertLess(peak, vector_bytes * 3 // 2, "more than one vector read")


def _requests(
    parameters: protocol_pb2.Packed, calls: Sequence[protocol_pb2.Request]
) -> protocol_pb2.Requests:
    requests = protocol_pb2.Requests(
        views={"bench": fixture_view(_FIXTURE, probes=(_PROBE,))}
    )
    for call in calls:
        request = requests.requests.add()
        request.CopyFrom(call)
        request.parameters.CopyFrom(parameters)
        request.fixture = "bench"
    return requests


class ProgramTest(unittest.TestCase):
    def test_reading_answers_alike_of_either_form(self) -> None:
        """A search's advance and extraction, of a real plot, a complex one
        and one of the models that deal mismatch, give the same responses to
        the byte of results that name their plots, which the program finds
        in its `--results` and `--mismatch-results`, as of the results
        holding their values, which need no directories."""
        results = _Results(self)
        cases = [
            _inline_and_referenced(results, "p1", (_real_raw(),), _ANALYSES[:1]),
            _inline_and_referenced(results, "p2", (_complex_raw(),), _ANALYSES[1:2]),
            _inline_and_referenced(
                results, "p1", (_complex_raw(),), _ANALYSES[1:2], mismatch=True
            ),
        ]
        parameters = pack(ReadingParameters(inp=Net(name="out"), held=Net(name="in")))
        program = harness.program(_READING)
        for inline, referenced in cases:
            answered = []
            for given, ordinary, mismatch in (
                (inline, (), ()),
                (referenced, (results.ordinary,), (results.mismatch,)),
            ):
                calls = [
                    protocol_pb2.Request(
                        id="advance",
                        advance=protocol_pb2.Advance(results=[given], stage=1),
                    ),
                    protocol_pb2.Request(
                        id="extract", extract=protocol_pb2.Extract(results=[given])
                    ),
                ]
                answered.append(
                    harness.run(
                        program,
                        _requests(parameters, calls),
                        results=ordinary,
                        mismatch_results=mismatch,
                    )
                )
            inline_responses, referenced_responses = answered
            advanced, extracted = inline_responses.responses
            self.assertEqual(advanced.WhichOneof("outcome"), "done", advanced)
            self.assertEqual(extracted.WhichOneof("outcome"), "result", extracted)
            self.assertTrue(
                ReadingResult.FromString(extracted.result.payload).HasField("offset")
            )
            self.assertEqual(
                referenced_responses.SerializeToString(deterministic=True),
                inline_responses.SerializeToString(deterministic=True),
            )

    def test_low_pass_response_extracts_and_shows_alike(self) -> None:
        """A library type's extraction and figure of an AC analysis that
        names its plot are those of the analysis holding its values, to the
        byte."""
        results = _Results(self)
        inline, referenced = _inline_and_referenced(
            results, "lp", (_low_pass_raw(1e5),), _ANALYSES[1:2]
        )
        parameters = pack(
            LowPassResponseParameters(
                output=Net(name="out"),
                source=Source(name="VIN"),
                start=Quantity(value=1e3, unit="Hz"),
                stop=Quantity(value=1e8, unit="Hz"),
                per_decade=5,
            )
        )
        program = harness.program(_LOW_PASS)
        extracted = harness.run(
            program,
            _requests(
                parameters,
                [
                    protocol_pb2.Request(
                        id="x", extract=protocol_pb2.Extract(results=[inline])
                    )
                ],
            ),
        )
        (response,) = extracted.responses
        self.assertEqual(response.WhichOneof("outcome"), "result", response)
        result = LowPassResponseResult.FromString(response.result.payload)
        self.assertAlmostEqual(result.bandwidth.value, 1e5, delta=1e4)
        answered = []
        for given, directories in ((inline, ()), (referenced, (results.ordinary,))):
            calls = [
                protocol_pb2.Request(
                    id="x", extract=protocol_pb2.Extract(results=[given])
                ),
                protocol_pb2.Request(
                    id="s",
                    show=protocol_pb2.Show(results=[given], result=response.result),
                ),
            ]
            answered.append(
                harness.run(program, _requests(parameters, calls), results=directories)
            )
        inline_responses, referenced_responses = answered
        self.assertEqual(
            [found.WhichOneof("outcome") for found in inline_responses.responses],
            ["result", "figure"],
        )
        self.assertEqual(
            referenced_responses.SerializeToString(deterministic=True),
            inline_responses.SerializeToString(deterministic=True),
        )

    def test_refusals_are_the_calls_and_the_machines_fail_it(self) -> None:
        """A plot that no directory has is the call's error, in words that
        name no path; a file where a session's directory is fails the
        program."""
        results = _Results(self)
        _, referenced = _inline_and_referenced(
            results, "f1", (_real_raw(),), _ANALYSES[:1]
        )
        parameters = pack(ReadingParameters(inp=Net(name="out"), held=Net(name="in")))
        program = harness.program(_READING)
        missing = protocol_pb2.SimulationResult()
        missing.CopyFrom(referenced)
        missing.analyses[0].plot.session = "absent"
        calls = [
            protocol_pb2.Request(
                id="x", extract=protocol_pb2.Extract(results=[missing])
            )
        ]
        (response,) = harness.run(
            program, _requests(parameters, calls), results=[results.ordinary]
        ).responses
        self.assertEqual(response.WhichOneof("outcome"), "error", response)
        self.assertIn(
            "ValueError: missing plot '0_0.arrow' of 'absent'", response.error
        )
        self.assertNotIn(str(results.ordinary), response.error)
        # Without directories, the same: no directory has it.
        (response,) = harness.run(program, _requests(parameters, calls)).responses
        self.assertIn(
            "ValueError: missing plot '0_0.arrow' of 'absent'", response.error
        )
        (results.ordinary / "blocked").write_bytes(b"a file")
        blocked = protocol_pb2.SimulationResult()
        blocked.CopyFrom(referenced)
        blocked.analyses[0].plot.session = "blocked"
        calls = [
            protocol_pb2.Request(
                id="x", extract=protocol_pb2.Extract(results=[blocked])
            )
        ]
        with self.assertRaisesRegex(RuntimeError, "Not a directory"):
            harness.run(
                program, _requests(parameters, calls), results=[results.ordinary]
            )


if __name__ == "__main__":
    unittest.main()
