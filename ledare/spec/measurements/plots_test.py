# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests what a type reads of an analysis result that names its plot
(protocol.proto's `Plot`, `Series.vector`), as the runner's decoder names it
(framework/decode.py), through each reader (`PlotReader`), against what it
reads of the same result holding its values, the raw plots' as the tests'
own reader of them gives them (ledare/sim/raw_testing.py), of the same Arrow
files, which the kernel's writer made of raw plots that the test writes:

- every series of a real plot, a complex one and a noise analysis's, a name
  that a plot repeats, signed zeros, infinities and NaNs with payloads among
  their values, to the bit, through `Result` and through a type's program,
  on an extraction, an advance and a show;
- a plot read of a private copy of its file alike, as `Plots` reads one
  but where its caller says that it keeps the directories' files; and of
  memory alike (`MemoryPlots`), the vectors that the decoder held of the
  files, which holds the vectors that the results name and no others, reads
  no file, and refuses what it doesn't hold in the files' words;
- a plot found in the first directory that holds its session, as the runner
  finds a session, never an orphan of the same points in an earlier one;
- what is refused, and as whose: a name that isn't one entry's, a vector
  past the plot's, a file of other points, a missing session or file, a
  series of both forms, as the call's error; what the filesystem fails to
  give, a FIFO in a plot's place among it, as the program's failure, which
  the program keeps whatever the type did with the error that it was given;
- that two results are equal where the messages that hold their values
  would be, whichever form each is in, bit for bit as protobuf compares
  them, and that two that name one plot of equal directories alike are so
  without reading it;
- that a plot is opened at the first read of a value alone, once for each
  result that names it, and a bound on what reading one vector allocates,
  of a file and of memory;
- that a result that holds its values reads its sweep's length as it is.
"""

from __future__ import annotations

import gc
import os
import shutil
import struct
import tempfile
import tracemalloc
import unittest
from collections.abc import Sequence
from pathlib import Path

import numpy as np
import numpy.typing as npt

from ledare.circuit import circuit_pb2
from ledare.quantity.quantity import Quantity
from ledare.schematic import parts
from ledare.schematic.schematic import Block, Netlist, ground, inp, out
from ledare.sim import raw_testing, session_testing
from ledare.spec.measurements import _plots, harness, program, protocol_pb2
from ledare.spec.measurements.framework.decode import fixture_view, held
from ledare.spec.measurements.framework.protocol import fixture_proto
from ledare.spec.measurements.library.low_pass_response_pb2 import (
    LowPassResponseParameters,
    LowPassResponseResult,
)
from ledare.spec.measurements.measurement_type import (
    Fixture,
    Op,
    PlotReader,
    Result,
    Results,
    Simulation,
)
from ledare.spec.measurements.protocol import (
    ProtocolError,
    is_transient,
    pack,
    results_of,
)
from ledare.spec.measurements.roles_pb2 import Net, Source
from ledare.spec.measurements.testdata.reading_pb2 import (
    ReadingParameters,
    ReadingResult,
)
from ledare.spec.measurements.testing import testing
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
    """A test's results' directories: `earlier`, of the sessions with the
    PDK's models, which holds what a test puts there alone, and `ordinary`
    after it; and `mismatch`, of those with the models that deal mismatch;
    which the test alone writes, and removes after it. `plots` reads them in
    place, as the test keeps them, and `copying` of private copies; and
    `memory()` gives the vectors that the decoder held of the sessions that
    `_inline_and_referenced` decoded, which name them."""

    def __init__(self, test: unittest.TestCase) -> None:
        root = Path(tempfile.mkdtemp(prefix="plots-test-"))
        test.addCleanup(shutil.rmtree, root)
        self.earlier = root / "earlier_results"
        self.ordinary = root / "results"
        self.mismatch = root / "mismatch_results"
        ordinary = [self.earlier, self.ordinary]
        self.plots = _plots.Plots(ordinary, [self.mismatch], in_place=True)
        self.copying = _plots.Plots(ordinary, [self.mismatch])
        self.held: list[_plots.MemoryPlots] = []

    def session(
        self, digest: str, outputs: dict[str, bytes], *, mismatch: bool = False
    ) -> Path:
        directory = (self.mismatch if mismatch else self.ordinary) / digest
        session_testing.write_session(directory, digest, outputs)
        return directory

    def memory(self) -> _plots.MemoryPlots:
        """What the decoder held of every session decoded so far, by one
        reader."""
        return _plots.MemoryPlots.joined(self.held)

    def readers(self) -> dict[str, PlotReader]:
        """Each reader of the decoded sessions, by its kind."""
        return {"in place": self.plots, "copy": self.copying, "memory": self.memory()}


def _every_series(analysis: protocol_pb2.AnalysisResult) -> list[protocol_pb2.Series]:
    """Every series that `analysis` has: its sweep, its nets', its
    sources', its probes' and its noise spectra's."""
    found = [analysis.sweep] if analysis.HasField("sweep") else []
    found += [named.values for named in analysis.voltages]
    found += [named.values for named in analysis.currents]
    found += [probe.values for probe in analysis.probes]
    for spectrum in ("output_noise", "input_noise"):
        if analysis.HasField(spectrum):
            found.append(getattr(analysis, spectrum))
    return found


# Step 3: inline-form test helper; remove with Series.real/imaginary.
def _held_values(
    analysis: protocol_pb2.AnalysisResult, raw: bytes
) -> protocol_pb2.AnalysisResult:
    """`analysis`, which names its plot, `raw`'s, holding instead each
    vector's values that it names, as the tests' own reader of raw plots
    reads them (raw_testing.py), a complex vector's parts as the file holds
    them: as the runner's decoder gave them before it named plots."""
    (plot,) = raw_testing.plots(raw)
    found = protocol_pb2.AnalysisResult()
    found.CopyFrom(analysis)
    found.ClearField("plot")
    for series in _every_series(found):
        values = plot.in_order[series.vector]
        series.ClearField("vector")
        series.real.extend(np.real(values).tolist())
        if plot.complex:
            series.imaginary.extend(np.imag(values).tolist())
    return found


def _memory_of(
    plots: PlotReader, analyses: Sequence[protocol_pb2.AnalysisResult]
) -> _plots.MemoryPlots:
    """The vectors that `analyses` name, read through `plots` and held in
    memory, as the framework's decoder holds what a type's program reads of
    the files."""
    held = []
    for analysis in analyses:
        place = analysis.plot
        plot = plots.plot(
            place.mismatch_models, place.session, place.file, place.points
        )
        vectors = sorted({series.vector for series in _every_series(analysis)})
        held.append(
            (
                place.mismatch_models,
                place.session,
                place.file,
                place.points,
                [(index, *plot.vector(index)) for index in vectors],
            )
        )
    return _plots.MemoryPlots(held)


def _decoded_session(
    results: _Results,
    digest: str,
    raws: Sequence[bytes],
    analyses: Sequence[tuple[str, str, Sequence[tuple[str, str]]]],
    *,
    mismatch: bool = False,
) -> protocol_pb2.SimulationResult:
    """A session `digest` of `raws`, an analysis each, decoded as the
    runner's decoder decodes it, naming each analysis's plot and each series
    its vector. What the decoder held of the files in memory is kept in
    `results` (`_Results.memory`)."""
    directory = results.session(
        digest,
        {f"0_{index}.raw": raw for index, raw in enumerate(raws)},
        mismatch=mismatch,
    )
    session = PreparedSession(
        digest=digest,
        seed=0,
        mismatch_models=mismatch,
        commands=[command for command, _, _ in analyses],
        plot_prefixes=[prefix for _, prefix, _ in analyses],
    )
    decoded = held(session, directory, _FIXTURE, probes=(_PROBE,))
    results.held.append(decoded.plots)
    return decoded.result


# Step 3: inline-form test helper; remove with Series.real/imaginary.
def _inline_and_referenced(
    results: _Results,
    digest: str,
    raws: Sequence[bytes],
    analyses: Sequence[tuple[str, str, Sequence[tuple[str, str]]]],
    *,
    mismatch: bool = False,
) -> tuple[protocol_pb2.SimulationResult, protocol_pb2.SimulationResult]:
    """A session `digest` of `raws`, an analysis each, decoded as the
    runner's decoder decodes it, naming each analysis's plot, each series
    the vector of its name, the later of two (`_referenced`); and the same
    holding its values, as the tests' own reader of the raw plots gives them
    (`_held_values`). What the decoder held of the files in memory is kept
    in `results` (`_Results.memory`)."""
    referenced = _decoded_session(results, digest, raws, analyses, mismatch=mismatch)
    inline = protocol_pb2.SimulationResult(
        analyses=[
            _held_values(analysis, raw)
            for analysis, raw in zip(referenced.analyses, raws, strict=True)
        ]
    )
    for index, (analysis, (_, _, variables)) in enumerate(
        zip(inline.analyses, analyses, strict=True)
    ):
        # Each series names the vector of its name in its plot, the later
        # of two, of the points that it holds.
        assert referenced.analyses[index] == _referenced(
            analysis,
            variables,
            protocol_pb2.Plot(
                mismatch_models=mismatch,
                session=digest,
                file=f"0_{index}.arrow",
                points=len(analysis.sweep.real),
            ),
        ), index
    return inline, referenced


def _raw_vector(
    raw: bytes, name: str | None = None
) -> npt.NDArray[np.float64] | npt.NDArray[np.complex128]:
    """The vector `name` (or the sweep when `name is None`) of `raw` read
    directly through `raw_testing`, independent of `_plots` and without
    building inline `Series` protos, applying `Result`'s complex
    reconstruction (`real + 1j * imag`)."""
    (plot,) = raw_testing.plots(raw)
    values = plot.vectors[plot.variables[0] if name is None else name.lower()]
    if plot.complex:
        rebuilt: npt.NDArray[np.float64] | npt.NDArray[np.complex128] = np.real(
            values
        ) + 1j * np.imag(values)
        if name is None:
            return np.real(rebuilt).astype(np.float64)
        return rebuilt
    return values


class ReferencedParityTest(unittest.TestCase):
    # Step 3: inline-form parity test; remove or compare against raw_testing in step 3.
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
        for kind, plots in results.readers().items():
            with self.subTest(reader=kind):
                (got,) = results_of([referenced], WorkflowState(), plots).sessions
                self._reads_as_held(got, wanted)

    def _reads_as_held(
        self, got: tuple[Result, ...], wanted: tuple[Result, ...]
    ) -> None:
        """Each of `got`, of `_ANALYSES`, reads as `wanted`'s does."""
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

    def test_memory_holds_the_vectors_that_the_results_name_alone(self) -> None:
        """The decoder holds, of each plot that a session's results name, the
        vectors that they name and no other, the later of a repeated name's
        among them but not the earlier, as many bytes as their values; and
        reads them of the files before it returns, so that the session's
        files may go: its results read alike of the files that remain no
        more."""
        results = _Results(self)
        raws = (_real_raw(), _complex_raw())
        referenced = _decoded_session(results, "h1", raws, _ANALYSES[:2])
        memory = results.memory()
        real, complex_ = referenced.analyses
        named = sorted({series.vector for series in _every_series(real)})
        # time, v(in), v(out), i(vvin), v(xDUT.R1.b), V(OUT), TIME: of the
        # repeated names, the later.
        self.assertEqual(named, [1, 3, 4, 5, 6])
        plot = memory.plot(False, "h1", "0_0.arrow", 30)
        for index in named:
            real_part, imaginary = plot.vector(index)
            self.assertEqual(len(real_part), 30 * 8, index)
            self.assertEqual(imaginary, b"", index)
        for index in (0, 2):
            with self.assertRaisesRegex(
                ValueError,
                f"^'0_0.arrow' of 'h1' doesn't read as a plot: its vector {index} "
                "isn't held$",
            ):
                plot.vector(index)
        points = complex_.plot.points
        complex_plot = memory.plot(False, "h1", "0_1.arrow", points)
        for index in sorted({series.vector for series in _every_series(complex_)}):
            real_part, imaginary = complex_plot.vector(index)
            self.assertEqual((len(real_part), len(imaginary)), (points * 8,) * 2)
        shutil.rmtree(results.ordinary / "h1")
        (got,) = results_of([referenced], WorkflowState(), memory).sessions
        for have, raw in zip(got, raws, strict=True):
            _same(self, have.v("out"), _raw_vector(raw, "v(out)"), "v(out) of memory")
            _same(self, have.x, _raw_vector(raw), "x of memory")
        self.assertIsNone(memory.failure())
        self.assertTrue(memory.in_place)

    def test_a_plot_is_read_of_the_first_directory_that_holds_its_session(
        self,
    ) -> None:
        """An orphan of the plot's file and points in an earlier directory,
        without its session's protobuf, as a stale result leaves one, is
        passed over: the plot is the session's, as the runner finds it."""
        results = _Results(self)
        ordinary_raw = _low_pass_raw(1e5)
        earlier_raw = _low_pass_raw(1e6)
        referenced = _decoded_session(results, "o1", (ordinary_raw,), _ANALYSES[1:2])
        stale = Path(tempfile.mkdtemp(prefix="plots-test-stale-"))
        self.addCleanup(shutil.rmtree, stale)
        session_testing.write_session(stale, "o1", {"0_0.raw": earlier_raw})
        (results.earlier / "o1").mkdir(parents=True)
        shutil.copy(stale / "0_0.arrow", results.earlier / "o1" / "0_0.arrow")
        (got,) = results_of([referenced], WorkflowState(), results.plots).sessions[0]
        want = _raw_vector(ordinary_raw, "v(out)")
        _same(self, got.v("out"), want, "v(out)")
        # Its session's protobuf there, the earlier's is read instead.
        shutil.copy(stale / "session.binpb", results.earlier / "o1" / "session.binpb")
        (shadowed,) = results_of([referenced], WorkflowState(), results.plots).sessions[
            0
        ]
        _same(
            self,
            shadowed.v("out"),
            _raw_vector(earlier_raw, "v(out)"),
            "shadowed v(out)",
        )
        self.assertNotEqual(shadowed.v("out").tobytes(), want.tobytes())


# Values of one bit pattern each, whose pairs protobuf compares bit for bit:
# zeros of either sign, a quiet NaN and one with a payload, and two
# neighbouring doubles.
_BITS = (
    0.0,
    -0.0,
    *struct.unpack(
        "<2d", struct.pack("<2Q", 0x7FF8_0000_0000_0000, 0x7FF8_0000_0000_0123)
    ),
    1.0,
    float(np.nextafter(1.0, 2.0)),
)


# Step 3: inline-form test helper; remove with Series.real/imaginary.
def _held(values: Sequence[float]) -> protocol_pb2.AnalysisResult:
    """An operating point's result of `v(in)`'s `values`, holding them."""
    return protocol_pb2.AnalysisResult(
        sweep=protocol_pb2.Series(real=[0.0, 1e-9][: len(values)]),
        voltages=[
            protocol_pb2.Named(name="in", values=protocol_pb2.Series(real=values))
        ],
        ground="gnd",
    )


def _bits_session(results: _Results, digest: str) -> list[protocol_pb2.AnalysisResult]:
    """A session `digest` of a plot of each of `_BITS`, `v(in)` that value
    at two points, each named as its result names it."""
    variables = (("time", "time"), ("v(in)", "voltage"))
    results.session(
        digest,
        {
            f"0_{index}.raw": _raw(
                "Transient Analysis",
                False,
                variables,
                np.array([[0.0, value], [1e-9, value]]),
            )
            for index, value in enumerate(_BITS)
        },
    )
    return [
        protocol_pb2.AnalysisResult(
            sweep=protocol_pb2.Series(vector=0),
            voltages=[
                protocol_pb2.Named(name="in", values=protocol_pb2.Series(vector=1))
            ],
            ground="gnd",
            plot=protocol_pb2.Plot(session=digest, file=f"0_{index}.arrow", points=2),
        )
        for index in range(len(_BITS))
    ]


class EqualityTest(unittest.TestCase):
    """Two results are equal where the messages that hold their values
    would be, whichever form each is in."""

    # Step 3: inline-form equality checks; remove inline comparisons in step 3.
    def test_a_named_result_equals_the_values_that_it_names(self) -> None:
        """Of a real plot that repeats names, a complex plot and a noise
        analysis's, signed zeros and NaNs among their values, each result
        that names its plot equals the one that holds its values, both ways,
        read in place, of a copy or of memory, and one read through another
        reader; and two that name two files of the same bytes are equal, as
        are `Results` of them."""
        results = _Results(self)
        inline, referenced = _inline_and_referenced(
            results,
            "eq",
            (_real_raw(), _complex_raw(), _noise_raw(), _real_raw()),
            (*_ANALYSES, _ANALYSES[0]),
        )
        held = [Result(analysis) for analysis in inline.analyses]
        readers = results.readers()
        for one_kind, one_plots in readers.items():
            for other_kind, other_plots in readers.items():
                for analysis in referenced.analyses:
                    self.assertEqual(
                        Result(analysis, plots=one_plots),
                        Result(analysis, plots=other_plots),
                        f"{one_kind} and {other_kind}",
                    )
        for plots in readers.values():
            named = [Result(analysis, plots=plots) for analysis in referenced.analyses]
            for index, (one, other) in enumerate(zip(named, held, strict=True)):
                self.assertEqual(one, other, str(index))
                self.assertEqual(other, one, str(index))
            # Two files of the same bytes.
            self.assertEqual(referenced.analyses[0].plot.file, "0_0.arrow")
            self.assertEqual(referenced.analyses[3].plot.file, "0_3.arrow")
            self.assertEqual(named[0], named[3])
            self.assertEqual(named[0], held[3])
            self.assertNotEqual(named[0], named[1])
            self.assertEqual(
                Results(sessions=(tuple(named),)), Results(sessions=(tuple(held),))
            )
            self.assertEqual(
                Results(sessions=((named[3],),)), Results(sessions=((named[0],),))
            )

    # Step 3: inline-form inequality checks; remove inline comparisons in step 3.
    def test_results_of_other_values_or_of_another_shape_are_unequal(self) -> None:
        """Two low-pass responses of other cut-offs differ in their values
        alone, named or held; and a result that holds the very values that
        another names differs from it where the messages would: a net
        renamed, a current dropped, the nets reordered, a probe moved,
        another ground, a noise spectrum given."""
        results = _Results(self)
        inline, referenced = _inline_and_referenced(
            results,
            "lp",
            (_low_pass_raw(1e5), _low_pass_raw(1e6)),
            (_ANALYSES[1], _ANALYSES[1]),
        )
        named = [Result(a, plots=results.plots) for a in referenced.analyses]
        held = [Result(a) for a in inline.analyses]
        memory = [Result(a, plots=results.memory()) for a in referenced.analyses]
        self.assertNotEqual(named[0], named[1])
        self.assertNotEqual(named[0], held[1])
        self.assertNotEqual(held[1], named[0])
        self.assertNotEqual(memory[0], memory[1])
        self.assertNotEqual(memory[0], named[1])
        self.assertNotEqual(memory[0], held[1])
        self.assertNotEqual(
            Results(sessions=((named[0],),)), Results(sessions=((named[1],),))
        )

        def renamed(message: protocol_pb2.AnalysisResult) -> None:
            message.voltages[0].name = "elsewhere"

        def dropped(message: protocol_pb2.AnalysisResult) -> None:
            del message.currents[0]

        def reordered(message: protocol_pb2.AnalysisResult) -> None:
            nets = list(message.voltages)
            del message.voltages[:]
            message.voltages.extend(reversed(nets))

        def moved(message: protocol_pb2.AnalysisResult) -> None:
            message.probes[0].inside[0] = "XOTHER"

        def grounded(message: protocol_pb2.AnalysisResult) -> None:
            message.ground = "vss"

        def noisy(message: protocol_pb2.AnalysisResult) -> None:
            message.output_noise.CopyFrom(message.sweep)

        for change in (renamed, dropped, reordered, moved, grounded, noisy):
            other = protocol_pb2.AnalysisResult()
            other.CopyFrom(inline.analyses[0])
            change(other)
            self.assertNotEqual(held[0], Result(other), change.__name__)
            self.assertNotEqual(named[0], Result(other), change.__name__)
            self.assertNotEqual(Result(other), named[0], change.__name__)

    # Step 3: inline-form protobuf bit equality; remove inline comparisons in step 3.
    def test_values_compare_bit_for_bit_as_protobuf_compares_them(self) -> None:
        """Each pair of `_BITS`' values compares, of results that name their
        plots, of files or of memory, and of results that hold them, in
        either order and mixed, as protobuf compares the messages that hold
        them: here, bit for bit, so that NaNs of the same bits are equal, of
        another payload not, and zeros of other signs not."""
        results = _Results(self)
        analyses = _bits_session(results, "bits")
        named = [Result(analysis, plots=results.plots) for analysis in analyses]
        memory = _memory_of(results.plots, analyses)
        of_memory = [Result(analysis, plots=memory) for analysis in analyses]
        messages = [_held([value, value]) for value in _BITS]
        held = [Result(message) for message in messages]
        protobufs = {
            (i, j): messages[i] == messages[j]
            for i in range(len(_BITS))
            for j in range(len(_BITS))
        }
        # What protobuf does, found rather than assumed: of the values'
        # bits, so that a protobuf that compared otherwise fails this.
        bits = [struct.pack("<d", value) for value in _BITS]
        self.assertEqual(
            protobufs,
            {(i, j): bits[i] == bits[j] for (i, j) in protobufs},
        )
        self.assertTrue(protobufs[2, 2], "a NaN equals one of its bits")
        self.assertFalse(protobufs[0, 1], "zeros of other signs differ")
        for (i, j), wanted in protobufs.items():
            pair = f"{_BITS[i]!r} and {_BITS[j]!r}"
            self.assertEqual(named[i] == named[j], wanted, pair)
            self.assertEqual(named[i] == held[j], wanted, pair)
            self.assertEqual(held[i] == named[j], wanted, pair)
            self.assertEqual(held[i] == held[j], wanted, pair)
            self.assertEqual(of_memory[i] == of_memory[j], wanted, pair)
            self.assertEqual(of_memory[i] == named[j], wanted, pair)
            self.assertEqual(held[i] == of_memory[j], wanted, pair)

    def test_one_plot_of_equal_directories_compares_unread(self) -> None:
        """Two results that name one plot of equal directories read in place,
        or of one memory reader, with alike messages, are equal though the
        plot isn't there, and so is a result and itself; one of directories
        read by copies, of another memory reader, one that names another
        vector of it, or one that holds values, is compared by reading it,
        which raises what a read raises."""
        results = _Results(self)
        absent = protocol_pb2.AnalysisResult(
            sweep=protocol_pb2.Series(vector=0),
            voltages=[
                protocol_pb2.Named(name="in", values=protocol_pb2.Series(vector=1))
            ],
            ground="gnd",
            plot=protocol_pb2.Plot(session="absent", file="0_0.arrow", points=2),
        )
        result = Result(absent, plots=results.plots)
        self.assertEqual(result, Result(absent, plots=results.plots))
        copied = Result(absent, plots=results.copying)
        self.assertEqual(copied, copied)
        for other_plots in (results.plots, results.copying):
            with self.assertRaisesRegex(ValueError, "absent"):
                _ = copied == Result(absent, plots=other_plots)
        other = protocol_pb2.AnalysisResult()
        other.CopyFrom(absent)
        other.voltages[0].values.vector = 0
        with self.assertRaisesRegex(ValueError, "absent"):
            _ = result == Result(other, plots=results.plots)
        # Step 3: inline-form comparison forces a read; remove in step 3.
        with self.assertRaisesRegex(ValueError, "absent"):
            _ = result == Result(_held([1.0, 1.0]))
        memory = _plots.MemoryPlots()
        of_memory = Result(absent, plots=memory)
        self.assertEqual(of_memory, Result(absent, plots=memory))
        for others in (_plots.MemoryPlots(), results.plots):
            with self.assertRaisesRegex(
                ValueError, "missing simulation result 'absent'"
            ):
                _ = of_memory == Result(absent, plots=others)
        with self.assertRaisesRegex(ValueError, "absent"):
            _ = of_memory == Result(other, plots=memory)

    def test_copies_of_a_plot_rewritten_between_them_are_unequal(self) -> None:
        """Of directories read by copies, each result reads the copy made as
        it opened its plot: two of one reference whose file was rewritten
        between them hold other values, and are unequal, as each is to the
        values that the other holds."""
        results = _Results(self)
        variables = (("time", "time"), ("v(in)", "voltage"))

        def write(value: float) -> None:
            results.session(
                "rewritten",
                {
                    "0_0.raw": _raw(
                        "Transient Analysis",
                        False,
                        variables,
                        np.array([[0.0, value], [1e-9, value]]),
                    )
                },
            )

        named = protocol_pb2.AnalysisResult(
            sweep=protocol_pb2.Series(vector=0),
            voltages=[
                protocol_pb2.Named(name="in", values=protocol_pb2.Series(vector=1))
            ],
            ground="gnd",
            plot=protocol_pb2.Plot(session="rewritten", file="0_0.arrow", points=2),
        )
        one = Result(
            testing.analysis_result(
                ground="gnd", sweep=[0.0, 1e-9], voltages={"in": [1.0, 1.0]}
            ),
            plots=testing.plot_reader(),
        )
        two = Result(
            testing.analysis_result(
                ground="gnd", sweep=[0.0, 1e-9], voltages={"in": [2.0, 2.0]}
            ),
            plots=testing.plot_reader(),
        )
        write(1.0)
        first = Result(named, plots=results.copying)
        self.assertEqual(first, one)
        write(2.0)
        second = Result(named, plots=results.copying)
        self.assertEqual(second, two)
        self.assertNotEqual(first, second)
        self.assertNotEqual(second, first)
        self.assertNotEqual(first, two)
        # Of memory, what was held of the file before it was rewritten.
        memory = _memory_of(results.copying, [named])
        write(3.0)
        self.assertEqual(Result(named, plots=memory), two)

    # Step 3: inline-form unknown field comparison; adapt or remove in step 3.
    def test_what_a_series_holds_besides_its_values_is_compared(self) -> None:
        """A field of a series that this program doesn't know, which protobuf
        compares, makes a result that holds it unequal to one without it, of
        either form, as it makes the messages."""
        results = _Results(self)
        analysis = _bits_session(results, "unknown")[4]
        held = _held([1.0, 1.0])
        other = protocol_pb2.AnalysisResult()
        other.CopyFrom(held)
        # Field 100, a varint of 1, which no version of `Series` has.
        other.sweep.MergeFromString(b"\xa0\x06\x01")
        self.assertNotEqual(held, other)
        self.assertNotEqual(Result(held), Result(other))
        for plots in (results.plots, _memory_of(results.plots, [analysis])):
            named = Result(analysis, plots=plots)
            self.assertEqual(named, Result(held))
            self.assertNotEqual(named, Result(other))
            self.assertNotEqual(Result(other), named)


class SnapshotTest(unittest.TestCase):
    def test_a_named_result_reads_and_compares_its_message_as_it_was_made(
        self,
    ) -> None:
        """A result that names its plot takes a copy of its message as it is
        made: a change to the caller's message after, naming another plot,
        changes neither what it reads nor what it compares."""
        results = _Results(self)
        analyses = _bits_session(results, "snap")
        message = protocol_pb2.AnalysisResult()
        message.CopyFrom(analyses[4])
        first = Result(message, plots=results.plots)
        message.plot.file = analyses[5].plot.file
        second = Result(message, plots=results.plots)
        one = Result(
            testing.analysis_result(
                ground="gnd", sweep=[0.0, 1e-9], voltages={"in": [1.0, 1.0]}
            ),
            plots=testing.plot_reader(),
        )
        self.assertNotEqual(first, second)
        self.assertEqual(first, one)
        self.assertNotEqual(second, one)
        self.assertEqual(first.v("in").tolist(), [1.0, 1.0])


class RefusalTest(unittest.TestCase):
    def _referenced(self, results: _Results) -> protocol_pb2.AnalysisResult:
        referenced = _decoded_session(results, "r1", (_real_raw(),), _ANALYSES[:1])
        return referenced.analyses[0]

    def _refused(
        self, analysis: protocol_pb2.AnalysisResult, plots: PlotReader | None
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
        directory is the call's error, before anything is read, of files and
        of memory alike."""
        results = _Results(self)
        analysis = self._referenced(results)
        memory = results.memory()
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
            self.assertEqual(self._refused(named, memory), words)

    def test_series_of_both_forms_and_no_directories(self) -> None:
        """A result that names its plot names a vector of every series and
        holds no values, one that names none names no vector, and one that
        names its plot needs the results' directories."""
        results = _Results(self)
        analysis = self._referenced(results)
        # Step 3: inline-form mixed series refusal; remove with Series.real/imaginary.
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
        # Step 3: inline-form refusal of vector without plot; adapt when plot becomes required in step 3.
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
        for session, file, words in (
            ("r2", "0_0.arrow", "missing simulation result 'r2'"),
            ("r1", "0_1.arrow", "the session 'r1' has no plot '0_1.arrow'"),
        ):
            missing = protocol_pb2.AnalysisResult()
            missing.CopyFrom(analysis)
            missing.plot.session = session
            missing.plot.file = file
            cases.append((missing, words))
        dealt = protocol_pb2.AnalysisResult()
        dealt.CopyFrom(analysis)
        dealt.plot.mismatch_models = True
        cases.append(
            (
                dealt,
                "missing simulation result 'r1' with the models that deal mismatch",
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
        self.assertIsNone(results.plots.failure())
        # Of memory, in the same words, but a vector that it doesn't hold,
        # and a file whose plot it holds not, of no bytes or none.
        memory = results.memory()
        memory_words = [words for _, words in cases]
        memory_words[0] = (
            "'0_0.arrow' of 'r1' doesn't read as a plot: its vector 7 isn't held"
        )
        memory_words[-1] = "the session 'r1' has no plot 'empty.arrow'"
        for (given, _), words in zip(cases, memory_words, strict=True):
            (result,) = results_of(
                [protocol_pb2.SimulationResult(analyses=[given])],
                WorkflowState(),
                memory,
            ).sessions[0]
            with self.assertRaises(ValueError) as raised:
                result.v("out")
            self.assertEqual(str(raised.exception), words)
        self.assertIsNone(memory.failure())

    def test_what_the_filesystem_fails_to_give_is_the_machines(self) -> None:
        """A file where a session's directory is, a directory where a plot's
        file is, or a FIFO there, which would block a reader that opened it,
        is an OSError, which the directories keep, as the program fails of
        it."""
        results = _Results(self)
        analysis = self._referenced(results)
        (results.ordinary / "file").write_bytes(b"a file")
        (results.ordinary / "dir" / "0_0.arrow").mkdir(parents=True)
        (results.ordinary / "dir" / "session.binpb").write_bytes(b"")
        (results.ordinary / "fifo").mkdir()
        (results.ordinary / "fifo" / "session.binpb").write_bytes(b"")
        os.mkfifo(results.ordinary / "fifo" / "0_0.arrow")
        for session, words in (
            ("file", "Not a directory"),
            ("dir", "not a regular file"),
            ("fifo", "not a regular file"),
        ):
            for plots in (results.plots, results.copying):
                given = protocol_pb2.AnalysisResult()
                given.CopyFrom(analysis)
                given.plot.session = session
                (result,) = results_of(
                    [protocol_pb2.SimulationResult(analyses=[given])],
                    WorkflowState(),
                    plots,
                ).sessions[0]
                with self.assertRaisesRegex(OSError, words):
                    _ = result.x
        failure = results.plots.failure()
        self.assertIsNotNone(failure)
        self.assertIn("Not a directory", str(failure))

    def test_memory_refuses_parts_that_are_not_its_points_bytes(self) -> None:
        """A reader of memory is refused as it is made where a vector's parts
        aren't the bytes of its plot's points: a real part of other
        length, or an imaginary part neither of its length nor of none."""
        two = struct.pack("<2d", 1.0, 2.0)
        one = struct.pack("<d", 1.0)
        for real, imaginary in ((one, b""), (two + one, b""), (two, one)):
            with self.assertRaisesRegex(
                ValueError,
                "^vector 1 of '0_0.arrow' of 's' holds .* bytes of real parts",
            ):
                _plots.MemoryPlots(
                    [(False, "s", "0_0.arrow", 2, [(1, real, imaginary)])]
                )
        for imaginary in (b"", two):
            memory = _plots.MemoryPlots(
                [(False, "s", "0_0.arrow", 2, [(1, two, imaginary)])]
            )
            self.assertEqual(
                memory.plot(False, "s", "0_0.arrow", 2).vector(1), (two, imaginary)
            )

    def test_memory_reads_no_file(self) -> None:
        """Of memory, a session whose directory is a file now, or is gone,
        reads what was held of it, and no read fails of the machine."""
        results = _Results(self)
        analysis = self._referenced(results)
        memory = results.memory()
        (want,) = results_of(
            [protocol_pb2.SimulationResult(analyses=[analysis])],
            WorkflowState(),
            results.plots,
        ).sessions[0]
        wanted = want.v("out").tobytes()
        shutil.rmtree(results.ordinary / "r1")
        (results.ordinary / "r1").write_bytes(b"a file")
        (result,) = results_of(
            [protocol_pb2.SimulationResult(analyses=[analysis])],
            WorkflowState(),
            memory,
        ).sessions[0]
        self.assertEqual(result.v("out").tobytes(), wanted)
        self.assertIsNone(memory.failure())


class LazinessTest(unittest.TestCase):
    def test_a_plot_opens_at_its_first_read_once_for_its_result(self) -> None:
        """A result that names a plot that isn't there yet gives its repr,
        its ground's zeros of the stated points, which it trusts, and its
        equality without looking for it; it is found at the first read of a
        value, and once open reads on though its file's name is gone, which
        another result that names it, opening it on its own, finds not."""
        results = _Results(self)
        referenced = _decoded_session(results, "lazy", (_real_raw(),), _ANALYSES[:1])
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
        with self.assertRaisesRegex(ValueError, "has no plot '0_0.arrow'"):
            Result(later, plots=results.plots).v("in")

    def test_memory_is_looked_up_at_the_first_read_of_a_value(self) -> None:
        """Of memory, a result that names a plot that it doesn't hold gives
        its repr, its ground's zeros and its equality with one of the same
        reader without looking it up, and is refused at the first read of a
        value; one that it holds reads each vector once."""
        results = _Results(self)
        referenced = _decoded_session(results, "lazy", (_real_raw(),), _ANALYSES[:1])
        memory = results.memory()
        (analysis,) = referenced.analyses
        later = protocol_pb2.AnalysisResult()
        later.CopyFrom(analysis)
        later.plot.session = "later"
        result = Result(later, plots=memory)
        self.assertEqual(repr(result), "Result(points=30)")
        self.assertEqual(result.v("gnd").tobytes(), np.zeros(30).tobytes())
        self.assertEqual(result, Result(later, plots=memory))
        with self.assertRaisesRegex(ValueError, "^missing simulation result 'later'$"):
            result.v("out")
        held = Result(analysis, plots=memory)
        self.assertIs(held.v("out"), held.v("out"))

    def test_reading_a_vector_allocates_about_one_vector(self) -> None:
        """Of a plot of 65 vectors of 20,000 points, reading one allocates,
        in Python and NumPy at once, about that vector's 160,000 bytes, of
        the plot's 10.4 MB: a bound on what is copied, which shows nothing of
        the map's pages that native code touches (plots_memory_test bounds
        what it allocates)."""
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
        # Of memory, which holds that vector's bytes already, a read copies
        # none of them: its array is a view of what the reader holds.
        memory = _memory_of(results.plots, [analysis])
        of_memory = Result(analysis, plots=memory)
        gc.collect()
        tracemalloc.start()
        try:
            again = of_memory.v("n7")
            _, peak = tracemalloc.get_traced_memory()
        finally:
            tracemalloc.stop()
        self.assertEqual(again.tobytes(), read.tobytes())
        self.assertLess(peak, vector_bytes // 10, "a vector copied of memory")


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
    # Step 3: inline-form program parity test; remove in step 3.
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

    # Step 3: inline-form program parity test; remove in step 3.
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

    # Step 3: compares files, memory, and inline; drop the `(inline, None)` arm in step 3.
    def test_a_call_in_process_reads_memory_as_its_program_reads_files(
        self,
    ) -> None:
        """A call answered in process (`program.respond`) of results that
        name their plots, read of memory, as the framework's in-process
        callers give them, is answered to the byte as of the same results
        read of the files, or holding their values."""
        results = _Results(self)
        inline, referenced = _inline_and_referenced(
            results, "m1", (_low_pass_raw(1e5),), _ANALYSES[1:2]
        )
        parameters = pack(ReadingParameters(inp=Net(name="out"), held=Net(name="in")))
        answered = []
        for given, plots in (
            (inline, None),
            (referenced, results.plots),
            (referenced, results.memory()),
        ):
            calls = [
                protocol_pb2.Request(
                    id="x", extract=protocol_pb2.Extract(results=[given])
                )
            ]
            responses = program.respond(_LastOut(), _requests(parameters, calls), plots)
            (response,) = responses.responses
            self.assertEqual(response.WhichOneof("outcome"), "result", response)
            answered.append(responses.SerializeToString(deterministic=True))
        self.assertEqual(answered[1], answered[0])
        self.assertEqual(answered[2], answered[0])

    def test_refusals_are_the_calls_and_the_machines_fail_it(self) -> None:
        """A plot that no directory has is the call's error, in words that
        name no path; a file where a session's directory is fails the
        program."""
        results = _Results(self)
        referenced = _decoded_session(results, "f1", (_real_raw(),), _ANALYSES[:1])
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
        self.assertIn("ValueError: missing simulation result 'absent'", response.error)
        self.assertNotIn(str(results.ordinary), response.error)
        # Without directories, the same: no directory has it.
        (response,) = harness.run(program, _requests(parameters, calls)).responses
        self.assertIn("ValueError: missing simulation result 'absent'", response.error)
        # A FIFO in the plot's place fails the program, rather than blocking
        # it until the timeout.
        (results.ordinary / "fifo").mkdir()
        (results.ordinary / "fifo" / "session.binpb").write_bytes(b"")
        os.mkfifo(results.ordinary / "fifo" / "0_0.arrow")
        fifo = protocol_pb2.SimulationResult()
        fifo.CopyFrom(referenced)
        fifo.analyses[0].plot.session = "fifo"
        fifo_calls = [
            protocol_pb2.Request(id="x", extract=protocol_pb2.Extract(results=[fifo]))
        ]
        with self.assertRaisesRegex(RuntimeError, "not a regular file"):
            harness.run(
                program,
                _requests(parameters, fifo_calls),
                results=[results.ordinary],
                timeout=60,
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


class _Reads:
    """A type that reads `out` of its first result, whose `extract` gives
    how `handled` takes the error that the read raised."""

    parameters = ReadingParameters
    result = ReadingResult

    def plan(self, parameters: ReadingParameters, fixture: Fixture) -> Simulation:
        return Simulation(analyses=(Op(),))

    def handled(self, error: OSError) -> None:
        raise error

    def extract(
        self, parameters: ReadingParameters, fixture: Fixture, results: Results
    ) -> ReadingResult:
        try:
            results.sessions[0][0].v("out")
        except OSError as error:
            self.handled(error)
        return ReadingResult(offset=Quantity(value=0.0, unit="V"))


class _LastOut(_Reads):
    """Extracts the real part of `out`'s last value of its first result as
    its offset."""

    def extract(
        self, parameters: ReadingParameters, fixture: Fixture, results: Results
    ) -> ReadingResult:
        (result,) = results.sessions[0]
        last = float(np.real(result.v("out"))[-1])
        return ReadingResult(offset=Quantity(value=last, unit="V"))


class _Wraps(_Reads):
    """Raises an error of its own, of no cause, on the read's."""

    def handled(self, error: OSError) -> None:
        raise ValueError("the type's own words") from None


class _Swallows(_Reads):
    """Goes on as if the read had given values."""

    def handled(self, error: OSError) -> None:
        return None


class FailureTest(unittest.TestCase):
    def test_a_machines_failure_fails_the_program_whatever_the_type_did(
        self,
    ) -> None:
        """A read of a plot that the filesystem fails to give fails the
        whole answer, with the machine's words, whether the type let the
        error go, raised its own on it, or swallowed it; a type that only
        meets the data's errors is answered call by call."""
        results = _Results(self)
        referenced = _decoded_session(results, "b1", (_real_raw(),), _ANALYSES[:1])
        (results.ordinary / "blocked").write_bytes(b"a file")
        blocked = protocol_pb2.SimulationResult()
        blocked.CopyFrom(referenced)
        blocked.analyses[0].plot.session = "blocked"
        parameters = pack(ReadingParameters(inp=Net(name="out"), held=Net(name="in")))
        calls = [
            protocol_pb2.Request(
                id="x", extract=protocol_pb2.Extract(results=[blocked])
            ),
            protocol_pb2.Request(
                id="y", extract=protocol_pb2.Extract(results=[referenced])
            ),
        ]
        for kind in (_Reads, _Wraps, _Swallows):
            with self.subTest(kind=kind.__name__):
                plots = _plots.Plots(
                    [results.ordinary], [results.mismatch], in_place=True
                )
                with self.assertRaisesRegex(OSError, "Not a directory"):
                    program.respond(kind(), _requests(parameters, calls), plots)
        absent = protocol_pb2.SimulationResult()
        absent.CopyFrom(referenced)
        absent.analyses[0].plot.session = "absent"
        calls[0].extract.results[0].CopyFrom(absent)
        answered = program.respond(
            _Wraps(), _requests(parameters, calls), results.plots
        )
        self.assertEqual(
            [found.WhichOneof("outcome") for found in answered.responses],
            ["error", "result"],
        )
        self.assertIsNone(results.plots.failure())

    def test_an_error_raised_while_handling_the_machines_is_transient(
        self,
    ) -> None:
        """An error raised from an OSError, while handling one, or with that
        context suppressed, is the machine's as the OSError is."""
        for how in ("cause", "suppressed", "implicit"):
            with self.subTest(how=how):
                self.assertTrue(is_transient(_raised_on_a_machines(how)))
        self.assertFalse(is_transient(ValueError("the data's")))


def _raised_on_a_machines(how: str) -> ValueError:
    """A ValueError raised while handling an OSError: `from` it, `from None`,
    or of no `from`."""
    try:
        try:
            raise OSError("the machine's")
        except OSError as error:
            if how == "cause":
                raise ValueError("the type's") from error
            if how == "suppressed":
                raise ValueError("the type's") from None
            raise ValueError("the type's")  # noqa: B904
    except ValueError as found:
        return found
    raise AssertionError("nothing raised")


# Step 3: inline-form test class; remove with Result's inline branch in step 3.
class InlineTest(unittest.TestCase):
    def test_a_result_that_holds_its_values_reads_its_sweep_as_it_is(
        self,
    ) -> None:
        """A result that holds its values takes its length from its sweep as
        it is when read, as it did before results could name their plots:
        a point added after it was made is in its repr, its ground's zeros
        and its sweep."""
        message = protocol_pb2.AnalysisResult(
            sweep=protocol_pb2.Series(real=[0.0]), ground="gnd"
        )
        result = Result(message)
        message.sweep.real.append(1.0)
        self.assertEqual(repr(result), "Result(points=2)")
        self.assertEqual(result.v("gnd").tobytes(), np.zeros(2).tobytes())
        self.assertEqual(result.x.tolist(), [0.0, 1.0])


if __name__ == "__main__":
    unittest.main()
