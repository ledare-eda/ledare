# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests what a type reads of an analysis result, which names its plot
(protocol.proto's `Plot`, `Series.vector`), as the runner's reader names it
(ledare/spec/runner/stages.rs), through each reader (`PlotReader`), against
the raw plots' values as the tests' own reader of them gives them
(ledare/sim/raw_testing.py), of the Arrow files that the writer made of raw
plots that the test writes (session_testing.py's `write_session`):

- every series of a real plot, a complex one and a noise analysis's, a name
  that a plot repeats, signed zeros, infinities and NaNs with payloads among
  their values, to the bit, through `Result`: read in place, of a private
  copy of its file, as `Plots` reads one but where its caller says that it
  keeps the directories' files, and of memory (`MemoryPlots`), the vectors
  that an in-process caller held of the files, which holds the vectors that the
  results name and no others, reads no file, and refuses what it doesn't
  hold in the files' words;
- the same through a type's program, on an extraction, an advance and a
  show, of a session with the PDK's models and one with the models that
  deal mismatch, each of its own directories, and through a call answered
  in process of memory, to the byte;
- a plot found in the first directory that holds its session, as the runner
  finds a session, never an orphan of the same points in an earlier one;
- what is refused, and as whose: a result that names no plot, a series
  that names no vector, a result that an older Ledare wrote holding its
  values, a name that isn't one entry's, a vector past the plot's, a file
  of other points, a missing session or file, as the call's error; what the
  filesystem fails to give, a FIFO in a plot's place among it, as the
  program's failure, which the program keeps whatever the type did with the
  error that it was given;
- that two results are equal where their shapes and their values are, the
  values bit for bit, whichever reader gives them, a series' field that
  this program doesn't know among what their shapes compare, and that two
  that name one plot of equal directories alike are so without reading it;
- that a plot is opened at the first read of a value alone, once for each
  result that names it, and a bound on what reading one vector allocates,
  of a file and of memory.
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
from typing import Any

import numpy as np
import numpy.typing as npt
from google.protobuf import descriptor_pb2
from google.protobuf.message import Message

from ledare.circuit import circuit_pb2
from ledare.quantity.quantity import Quantity
from ledare.schematic import parts
from ledare.schematic.schematic import Block, Netlist, ground, inp, out
from ledare.sim import raw_testing, session_testing
from ledare.spec.measurements import _plots, harness, program, protocol_pb2
from ledare.spec.measurements.framework.decode import fixture_view
from ledare.spec.measurements.framework.protocol import fixture_proto
from ledare.spec.measurements.library.low_pass_response import LowPassResponse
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
    state_proto,
)
from ledare.spec.measurements.roles_pb2 import Net, Source
from ledare.spec.measurements.testdata.reading import Reading
from ledare.spec.measurements.testdata.reading_pb2 import (
    ReadingParameters,
    ReadingResult,
    ReadingState,
)
from ledare.spec.measurements.testing import testing
from ledare.spec.preparation_pb2 import WorkflowState

# descriptor_pb2 has no stubs.
_DESCRIPTORS: Any = descriptor_pb2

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
_PROBE = "DUT/R1.b"


# A vector that no fixture's net names, which a plot `moved` holds second.
_UNNAMED = ("v(unnamed)", "voltage")


def _moved(variables: Sequence[tuple[str, str]]) -> tuple[tuple[str, str], ...]:
    """`variables` with `_UNNAMED` second, so that every vector after the
    first is one place further on."""
    return (variables[0], _UNNAMED, *variables[1:])


def _raw(
    name: str,
    complex_: bool,
    variables: Sequence[tuple[str, str]],
    values: np.ndarray,
    *,
    moved: bool = False,
) -> bytes:
    """A binary raw plot of `variables`, each its name and kind, whose
    values are `values`' rows, a point each: of a complex plot, its
    variables' real and imaginary parts in turn. Where `moved`, it holds
    `_UNNAMED` second, of values of its own, so that it holds the same
    values of every other vector, each one place further on."""
    points = values.shape[0]
    if moved:
        width = 2 if complex_ else 1
        variables = _moved(variables)
        values = np.concatenate(
            [values[:, :width], np.full((points, width), 3.25), values[:, width:]], 1
        )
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


def _real_raw(*, moved: bool = False) -> bytes:
    points = 30
    columns = [np.linspace(0.0, 1e-6, points)] + [
        _special_column(points, shift) for shift in range(1, len(_REAL_VARIABLES))
    ]
    return _raw(
        "Transient Analysis", False, _REAL_VARIABLES, np.stack(columns, 1), moved=moved
    )


# An AC analysis's complex plot, each of its vectors' every pair of
# `_SPECIAL` as its real and imaginary parts.
_COMPLEX_VARIABLES = (
    ("frequency", "frequency"),
    ("v(in)", "voltage"),
    ("v(out)", "voltage"),
    ("i(vvin)", "current"),
    ("v(xdut.r1.b)", "voltage"),
)


def _complex_raw(*, moved: bool = False) -> bytes:
    pairs = [(re, im) for re in _SPECIAL for im in _SPECIAL]
    bits = np.array(pairs, dtype="<f8")
    # The frequency's imaginary parts zeros of either sign.
    signed_zeros = np.where(np.arange(len(pairs)) % 2 == 0, 0.0, -0.0)
    frequency = np.stack([np.geomspace(1e3, 1e8, len(pairs)), signed_zeros], 1)
    columns = [frequency] + [np.roll(bits, shift, 0) for shift in range(4)]
    return _raw(
        "AC Analysis",
        True,
        _COMPLEX_VARIABLES,
        np.concatenate(columns, 1),
        moved=moved,
    )


_NOISE_VARIABLES = (
    ("frequency", "frequency"),
    ("onoise_spectrum", "voltage"),
    ("inoise_spectrum", "voltage"),
)


def _noise_raw(*, moved: bool = False) -> bytes:
    points = 20
    columns = [
        np.geomspace(1e3, 1e8, points),
        _special_column(points, 2),
        _special_column(points, 5),
    ]
    return _raw(
        "Noise Spectral Density Curves",
        False,
        _NOISE_VARIABLES,
        np.stack(columns, 1),
        moved=moved,
    )


def _low_pass_raw(cutoff_hz: float, *, moved: bool = False) -> bytes:
    """A low-pass response of one pole at `cutoff_hz` from 1 kHz to 100 MHz,
    5 points a decade, and VIN's current; `moved` as `_raw` takes it."""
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
    return _raw(
        "AC Analysis", True, _COMPLEX_VARIABLES, np.stack(columns, 1), moved=moved
    )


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

# The same of plots `moved`, whose vectors after the first are one place on.
_MOVED_ANALYSES = tuple(
    (command, prefix, _moved(variables)) for command, prefix, variables in _ANALYSES
)


def _referenced(
    analysis: protocol_pb2.AnalysisResult,
    variables: Sequence[tuple[str, str]],
    plot: protocol_pb2.Plot,
) -> protocol_pb2.AnalysisResult:
    """`analysis` naming `plot`, and each series the vector of its name in
    `variables`, of a name that they repeat the last: what the decoder
    names, found apart from it."""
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
    """A test's results' directories: `earlier`, of the set `ordinary`,
    which holds what a test puts there alone, and `ordinary` after it; and
    `mismatch`, of the set `mismatch`;
    which the test alone writes, and removes after it. `plots` reads them in
    place, as the test keeps them, and `copying` of private copies; and
    `memory()` gives the vectors that were held of the sessions that
    `_decoded_session` named, which name them."""

    def __init__(self, test: unittest.TestCase) -> None:
        root = Path(tempfile.mkdtemp(prefix="plots-test-"))
        test.addCleanup(shutil.rmtree, root)
        self.earlier = root / "earlier_results"
        self.ordinary = root / "results"
        self.mismatch = root / "mismatch_results"
        given = [
            ("ordinary", self.earlier),
            ("ordinary", self.ordinary),
            ("mismatch", self.mismatch),
        ]
        self.plots = _plots.Plots(given, in_place=True)
        self.copying = _plots.Plots(given)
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


def _memory_of(
    plots: PlotReader, analyses: Sequence[protocol_pb2.AnalysisResult]
) -> _plots.MemoryPlots:
    """The vectors that `analyses` name, read through `plots` and held in
    memory, as the framework's decoder holds what a type's program reads of
    the files."""
    held = []
    for analysis in analyses:
        place = analysis.plot
        plot = plots.plot(place.set, place.session, place.file, place.points)
        vectors = sorted({series.vector for series in _every_series(analysis)})
        held.append(
            (
                place.set,
                place.session,
                place.file,
                place.points,
                [(index, *plot.vector(index)) for index in vectors],
            )
        )
    return _plots.MemoryPlots(held)


def _named(noise: bool) -> protocol_pb2.AnalysisResult:
    """What the runner's reader names of an analysis of `_FIXTURE` that
    probes `_PROBE`, but its series and its plot: of a noise analysis its
    spectra and its ground; of any other, each of the fixture's nets but its
    ground, each of its voltage sources and the probe, and its ground, as
    the fixture's view gives them."""
    view = fixture_view(_FIXTURE, probes=(_PROBE,))
    found = protocol_pb2.AnalysisResult(ground=view.ground)
    if noise:
        found.output_noise.SetInParent()
        found.input_noise.SetInParent()
        return found
    for net in view.nets:
        if net != view.ground:
            found.voltages.add(name=net)
    for source in view.sources:
        found.currents.add(name=source.name)
    for probe in view.probes:
        found.probes.add(inside=list(probe.inside), net=probe.net)
    return found


def _decoded_session(
    results: _Results,
    digest: str,
    raws: Sequence[bytes],
    analyses: Sequence[tuple[str, str, Sequence[tuple[str, str]]]],
    *,
    mismatch: bool = False,
) -> protocol_pb2.SimulationResult:
    """A session `digest` of `raws`, an analysis each, its plots written as a
    solve program writes them, named as the runner's reader names them, each
    analysis its plot and each series its vector, the vector of its name,
    the later of two (`_referenced`), of the points that the tests' own
    reader of raw plots reads (the reader's own naming is
    ledare/spec/runner/stages_tests.rs's). The vectors that its results name,
    read of the files and held in memory, as an in-process caller holds
    them, are kept in `results` (`_Results.memory`)."""
    results.session(
        digest,
        {f"0_{index}.raw": raw for index, raw in enumerate(raws)},
        mismatch=mismatch,
    )
    found = protocol_pb2.SimulationResult()
    for index, (raw, (_, prefix, variables)) in enumerate(
        zip(raws, analyses, strict=True)
    ):
        (plot,) = raw_testing.plots(raw)
        found.analyses.append(
            _referenced(
                _named(prefix.startswith("noise")),
                variables,
                protocol_pb2.Plot(
                    set="mismatch" if mismatch else "ordinary",
                    session=digest,
                    file=f"0_{index}.arrow",
                    points=len(plot.in_order[0]),
                ),
            )
        )
    results.held.append(_memory_of(results.copying, found.analyses))
    return found


def _raw_vector(
    raw: bytes, name: str | None = None
) -> npt.NDArray[np.float64] | npt.NDArray[np.complex128]:
    """The vector `name` (or the sweep when `name is None`) of `raw` read
    directly through `raw_testing`, independent of `_plots`, of a name that
    the plot repeats the later, as the decoder reads it, applying `Result`'s
    complex reconstruction (`real + 1j * imag`)."""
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
    def test_every_series_reads_as_the_raw_plot_holds_it(self) -> None:
        """Of a real plot that repeats names, a complex plot and a noise
        analysis's, each of signed zeros, infinities and NaNs with
        payloads, every series that `Result` gives, read in place, of a copy
        or of memory, is the raw plot's vector as the tests' own reader of
        raw plots gives it, apart from `_plots`, to the bit, of its type and
        length, and read-only, as are its ground's zeros of the plot's
        points."""
        results = _Results(self)
        raws = (_real_raw(), _complex_raw(), _noise_raw())
        referenced = _decoded_session(results, "s1", raws, _ANALYSES)
        for kind, plots in results.readers().items():
            with self.subTest(reader=kind):
                (got,) = results_of([referenced], WorkflowState(), plots).sessions
                self._reads_as_raw(got, raws)

    def _reads_as_raw(self, got: tuple[Result, ...], raws: Sequence[bytes]) -> None:
        """Each of `got`, of `_ANALYSES`, reads as its raw plot, of `raws`,
        holds it."""
        for index, (have, raw) in enumerate(zip(got, raws, strict=True)):
            tag = _ANALYSES[index][1]
            points = len(_raw_vector(raw))
            self.assertEqual(repr(have), f"Result(points={points})", tag)
            _same(self, have.x, _raw_vector(raw), f"{tag} x")
            for net in ("gnd", "GND"):
                _same(self, have.v(net), np.zeros(points), f"{tag} v({net})")
            if tag.startswith("noise"):
                for spectrum, read in (
                    ("onoise_spectrum", have.onoise),
                    ("inoise_spectrum", have.inoise),
                ):
                    _same(self, read, _raw_vector(raw, spectrum), f"{tag} {spectrum}")
                with self.assertRaises(KeyError):
                    have.v("out")
                continue
            for net in ("in", "out", "OUT"):
                _same(self, have.v(net), _raw_vector(raw, f"v({net})"), f"{tag} {net}")
            _same(self, have.i("VIN"), _raw_vector(raw, "i(vvin)"), f"{tag} i(VIN)")
            _same(
                self,
                have.v("R1.b", inside=("DUT",)),
                _raw_vector(raw, "v(xdut.r1.b)"),
                f"{tag} probe",
            )
            self.assertEqual(
                struct.pack("<d", have.scalar_v("in")),
                struct.pack("<d", float(np.real(_raw_vector(raw, "v(in)"))[0])),
                tag,
            )
            with self.assertRaises(KeyError):
                _ = have.onoise
            with self.assertRaises(KeyError):
                _ = have.inoise
            with self.assertRaises(KeyError) as raised:
                have.v("nowhere")
            self.assertEqual(
                raised.exception.args,
                (
                    "no vector 'v(nowhere)' in the results (they have: v(in), "
                    "v(out), v(xdut.r1.b)); nets inside instances must be named "
                    "in the simulation's probes",
                ),
            )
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
        plot = memory.plot("ordinary", "h1", "0_0.arrow", 30)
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
        complex_plot = memory.plot("ordinary", "h1", "0_1.arrow", points)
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
            plot=protocol_pb2.Plot(
                set="ordinary", session=digest, file=f"0_{index}.arrow", points=2
            ),
        )
        for index in range(len(_BITS))
    ]


class EqualityTest(unittest.TestCase):
    """Two results are equal where their shapes and their values are, the
    values bit for bit, whichever reader gives them."""

    def test_results_of_the_same_values_are_equal(self) -> None:
        """Of a real plot that repeats names, a complex plot and a noise
        analysis's, signed zeros and NaNs among their values, each result
        equals itself and the result of another session of plots that hold
        the same values, each vector but the first one place on, so that
        every series names another vector than the first's, the sweep of a
        repeated name among them: both ways, read in place, of a copy or of
        memory, and through another reader; and two that name two files of
        the same bytes are equal, as are `Results` of them."""
        results = _Results(self)
        referenced = _decoded_session(
            results,
            "eq",
            (_real_raw(), _complex_raw(), _noise_raw(), _real_raw()),
            (*_ANALYSES, _ANALYSES[0]),
        )
        again = _decoded_session(
            results,
            "eq_again",
            (
                _real_raw(moved=True),
                _complex_raw(moved=True),
                _noise_raw(moved=True),
                _real_raw(moved=True),
            ),
            (*_MOVED_ANALYSES, _MOVED_ANALYSES[0]),
        )
        for analysis, other in zip(referenced.analyses, again.analyses, strict=True):
            # Every series but a sweep of the plot's first vector names
            # another position than the first session's.
            for one, moved in zip(
                _every_series(analysis), _every_series(other), strict=True
            ):
                self.assertEqual(
                    moved.vector, one.vector + (1 if one.vector else 0), analysis
                )
        self.assertEqual(
            (referenced.analyses[0].sweep.vector, again.analyses[0].sweep.vector),
            (6, 7),
        )
        readers = results.readers()
        for one_kind, one_plots in readers.items():
            for other_kind, other_plots in readers.items():
                pair = f"{one_kind} and {other_kind}"
                for analysis, other in zip(
                    referenced.analyses, again.analyses, strict=True
                ):
                    one = Result(analysis, plots=one_plots)
                    self.assertEqual(one, Result(analysis, plots=other_plots), pair)
                    self.assertEqual(one, Result(other, plots=other_plots), pair)
                    self.assertEqual(Result(other, plots=other_plots), one, pair)
        for plots in readers.values():
            named = [Result(analysis, plots=plots) for analysis in referenced.analyses]
            others = [Result(analysis, plots=plots) for analysis in again.analyses]
            # Two files of the same bytes.
            self.assertEqual(referenced.analyses[0].plot.file, "0_0.arrow")
            self.assertEqual(referenced.analyses[3].plot.file, "0_3.arrow")
            self.assertEqual(named[0], named[3])
            self.assertEqual(named[0], others[3])
            self.assertNotEqual(named[0], named[1])
            self.assertEqual(
                Results(sessions=(tuple(named),)), Results(sessions=(tuple(others),))
            )
            self.assertEqual(
                Results(sessions=((named[3],),)), Results(sessions=((named[0],),))
            )

    def test_the_same_values_at_other_positions_are_equal(self) -> None:
        """Two results whose series name other vectors of their plots, the
        sweep the first of one and the second of the other, each holding the
        same values, are equal, of files or of memory, in either order; and
        unequal where a value differs."""
        results = _Results(self)
        variables = (("time", "time"), ("v(in)", "voltage"))
        swapped = (("v(in)", "voltage"), ("time", "time"))
        results.session(
            "positions",
            {
                "0_0.raw": _raw(
                    "Transient Analysis", False, variables, np.array([[7.0, 1.5]])
                ),
                "0_1.raw": _raw(
                    "Transient Analysis", False, swapped, np.array([[1.5, 7.0]])
                ),
                "0_2.raw": _raw(
                    "Transient Analysis", False, swapped, np.array([[1.5, 8.0]])
                ),
            },
        )

        def named(file: str, sweep: int, voltage: int) -> protocol_pb2.AnalysisResult:
            return protocol_pb2.AnalysisResult(
                sweep=protocol_pb2.Series(vector=sweep),
                voltages=[
                    protocol_pb2.Named(
                        name="in", values=protocol_pb2.Series(vector=voltage)
                    )
                ],
                ground="gnd",
                plot=protocol_pb2.Plot(
                    set="ordinary", session="positions", file=file, points=1
                ),
            )

        first, second, other = (
            named("0_0.arrow", 0, 1),
            named("0_1.arrow", 1, 0),
            named("0_2.arrow", 1, 0),
        )
        for plots in (
            results.plots,
            results.copying,
            _memory_of(results.plots, [first, second, other]),
        ):
            one, two = Result(first, plots=plots), Result(second, plots=plots)
            self.assertEqual(one.x.tolist(), [7.0])
            self.assertEqual(two.x.tolist(), [7.0])
            self.assertEqual(one, two)
            self.assertEqual(two, one)
            self.assertNotEqual(one, Result(other, plots=plots))

    def test_results_of_other_values_or_of_another_shape_are_unequal(self) -> None:
        """Two low-pass responses of other cut-offs differ in their values
        alone, of files or of memory; and a result of the very values that
        another's plot holds, of another file and at other positions, differs
        from it where their shapes do: a net renamed, a current dropped, the
        nets reordered, a probe moved, another ground, a noise spectrum
        given."""
        results = _Results(self)
        referenced = _decoded_session(
            results,
            "lp",
            (_low_pass_raw(1e5), _low_pass_raw(1e6), _low_pass_raw(1e5, moved=True)),
            (_ANALYSES[1], _ANALYSES[1], _MOVED_ANALYSES[1]),
        )
        named = [Result(a, plots=results.plots) for a in referenced.analyses]
        memory = [Result(a, plots=results.memory()) for a in referenced.analyses]
        self.assertNotEqual(named[0], named[1])
        self.assertNotEqual(named[1], named[0])
        self.assertNotEqual(memory[0], memory[1])
        self.assertNotEqual(memory[0], named[1])
        self.assertNotEqual(named[1], memory[0])
        # The third, of the first's values in another file and at other
        # positions, is equal to it.
        self.assertEqual(named[0], named[2])
        self.assertEqual(memory[0], named[2])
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
            for plots in (results.plots, results.memory()):
                other = protocol_pb2.AnalysisResult()
                other.CopyFrom(referenced.analyses[2])
                change(other)
                changed = Result(other, plots=plots)
                self.assertNotEqual(named[0], changed, change.__name__)
                self.assertNotEqual(changed, named[0], change.__name__)
                self.assertNotEqual(memory[0], changed, change.__name__)

    def test_values_compare_bit_for_bit(self) -> None:
        """Each pair of `_BITS`' values compares, of results that name plots
        of two sessions, read in place, of copies or of memory, in either
        order and mixed, as the values' bits do, as protobuf compared the
        doubles of a result that held its values: NaNs of the same bits are
        equal, of another payload not, and zeros of other signs not, where
        floats compare otherwise."""
        results = _Results(self)
        analyses = _bits_session(results, "bits")
        others = _bits_session(results, "bits_again")
        readers = {
            "in place": results.plots,
            "copy": results.copying,
            "memory": _memory_of(results.plots, [*analyses, *others]),
        }
        bits = [struct.pack("<d", value) for value in _BITS]
        # What the bits say that floats don't: a NaN is equal to one of its
        # bits, and zeros of other signs differ.
        self.assertNotEqual(_BITS[2], _BITS[2])
        self.assertEqual(bits[2], bits[2])
        self.assertEqual(_BITS[0], _BITS[1])
        self.assertNotEqual(bits[0], bits[1])
        self.assertNotEqual(bits[2], bits[3])
        for one_kind, one_plots in readers.items():
            for other_kind, other_plots in readers.items():
                for i, one in enumerate(analyses):
                    for j, other in enumerate(others):
                        pair = f"{one_kind} {_BITS[i]!r}, {other_kind} {_BITS[j]!r}"
                        self.assertEqual(
                            Result(one, plots=one_plots)
                            == Result(other, plots=other_plots),
                            bits[i] == bits[j],
                            pair,
                        )

    def test_one_plot_of_equal_directories_compares_unread(self) -> None:
        """Two results that name one plot of equal directories read in place,
        or of one memory reader, with alike messages, are equal though the
        plot isn't there, and so is a result and itself; one of directories
        read by copies, of another memory reader, one that names another
        vector of it, or one that names another plot, is compared by reading
        it, which raises what a read raises."""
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
        elsewhere = protocol_pb2.AnalysisResult()
        elsewhere.CopyFrom(absent)
        elsewhere.plot.file = "0_1.arrow"
        with self.assertRaisesRegex(ValueError, "absent"):
            _ = result == Result(elsewhere, plots=results.plots)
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
            plot=protocol_pb2.Plot(
                set="ordinary", session="rewritten", file="0_0.arrow", points=2
            ),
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

    def test_what_a_series_holds_besides_its_vector_is_compared(self) -> None:
        """A field of a series that this program doesn't know, which protobuf
        compares, makes a result that holds it unequal to one without it,
        though both name one plot, or plots of the same values, of files or
        of memory, as it makes the messages."""
        results = _Results(self)
        analysis = _bits_session(results, "unknown")[4]
        same = _bits_session(results, "unknown_again")[4]
        other = protocol_pb2.AnalysisResult()
        other.CopyFrom(analysis)
        # Field 100, a varint of 1, which no version of `Series` has.
        other.sweep.MergeFromString(b"\xa0\x06\x01")
        self.assertNotEqual(analysis, other)
        for plots in (
            results.plots,
            results.copying,
            _memory_of(results.plots, [analysis, same]),
        ):
            named = Result(analysis, plots=plots)
            self.assertEqual(named, Result(same, plots=plots))
            self.assertNotEqual(named, Result(other, plots=plots))
            self.assertNotEqual(Result(other, plots=plots), named)
            self.assertNotEqual(Result(same, plots=plots), Result(other, plots=plots))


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


def _varint(value: int) -> bytes:
    """`value` as protobuf writes an unsigned varint."""
    found = bytearray()
    while value >= 0x80:
        found.append(value & 0x7F | 0x80)
        value >>= 7
    found.append(value)
    return bytes(found)


def _held_by_an_older_ledare(
    real_parts: Sequence[float],
    imaginary_parts: Sequence[float] = (),
    *,
    packed: bool = True,
) -> bytes:
    """A `Series` as an older Ledare held its values, of protobuf's wire
    format: its real parts as field 1 and its imaginary parts as field 2,
    each packed doubles, as protobuf wrote proto3's repeated doubles, or,
    not `packed`, each value a field of its own, which its parser read
    alike."""
    found = b""
    for number, values in ((1, real_parts), (2, imaginary_parts)):
        if not values:
            continue
        if packed:
            payload = struct.pack(f"<{len(values)}d", *values)
            found += _varint(number << 3 | 2) + _varint(len(payload)) + payload
        else:
            for value in values:
                found += _varint(number << 3 | 1) + struct.pack("<d", value)
    return found


def _reserved_words(what: str, numbers: str) -> str:
    """What `Result` says of the series `what` that carries `Series`'
    reserved fields `numbers`, "1", "2" or "1 and 2"."""
    fields = "fields" if " and " in numbers else "field"
    return (
        f"{what} carries {fields} {numbers} of Series, which it reserves: an older "
        "Ledare held a series' values there, which Ledare no longer reads; a "
        "result names its plot, and each series its vector there"
    )


def _reserved(message: type[Message]) -> set[int]:
    """The field numbers that `message`'s type reserves."""
    descriptor = message.DESCRIPTOR
    assert descriptor is not None
    found = _DESCRIPTORS.DescriptorProto()
    descriptor.CopyToProto(found)
    return {
        number
        for span in found.reserved_range
        for number in range(span.start, span.end)
    }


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

    def test_a_result_names_its_plot_and_each_series_its_vector(self) -> None:
        """A result names its plot, and a vector of every series, and needs
        a reader of plots, whose lack is refused after what the message
        holds wrongly."""
        results = _Results(self)
        analysis = self._referenced(results)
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
            self._refused(plotless, results.plots), "an analysis result names no plot"
        )
        unread = (
            "an analysis result names its plot, and no reader of plots was given "
            "to read it"
        )
        self.assertEqual(self._refused(analysis, None), unread)
        for made in (
            lambda: Result(analysis),
            lambda: Result(analysis, plots=None),
        ):
            with self.assertRaises(ValueError) as raised:
                made()
            self.assertEqual(str(raised.exception), unread)
        ungrounded = protocol_pb2.AnalysisResult()
        ungrounded.CopyFrom(analysis)
        ungrounded.ground = ""
        self.assertEqual(
            self._refused(ungrounded, None), "an analysis result names no ground"
        )

    def test_a_result_that_an_older_ledare_wrote_holding_values_is_refused(
        self,
    ) -> None:
        """A result as an older Ledare wrote it, naming no plot and each
        series holding its values in `Series`' fields 1 and 2, which
        protocol.proto reserves now, reaches this one with those values as
        fields that it doesn't know: it is refused, in words that say so,
        rather than read as a result of no values, in process and by a
        type's program."""
        self.assertEqual(_reserved(protocol_pb2.Series), {1, 2})
        results = _Results(self)
        older = protocol_pb2.AnalysisResult(
            ground="gnd", voltages=[protocol_pb2.Named(name="in")]
        )
        older.sweep.MergeFromString(_held_by_an_older_ledare([0.0, 1e-9]))
        older.voltages[0].values.MergeFromString(
            _held_by_an_older_ledare([1.0, 2.0], [0.5, -0.5])
        )
        given = protocol_pb2.AnalysisResult.FromString(older.SerializeToString())
        self.assertFalse(given.HasField("plot"))
        self.assertTrue(given.sweep.ByteSize())
        self.assertFalse(given.sweep.HasField("vector"))
        words = _reserved_words("sweep", "1")
        self.assertEqual(self._refused(given, results.plots), words)
        self.assertEqual(self._refused(given, None), words)
        with self.assertRaises(ValueError) as raised:
            Result(given, plots=results.plots)
        self.assertEqual(str(raised.exception), words)
        parameters = pack(ReadingParameters(inp=Net(name="in"), held=Net(name="in")))
        calls = [
            protocol_pb2.Request(
                id="x",
                extract=protocol_pb2.Extract(
                    results=[protocol_pb2.SimulationResult(analyses=[given])]
                ),
            )
        ]
        (response,) = harness.run(
            harness.program(_READING), _requests(parameters, calls)
        ).responses
        self.assertEqual(response.WhichOneof("outcome"), "error", response)
        self.assertIn(f"ProtocolError: {words}", response.error)

    def test_a_series_that_carries_a_reserved_field_is_refused(self) -> None:
        """A series that carries a field that `Series` reserves is refused,
        whatever else it holds: though it names its vector of a plot that
        the result names, or of a plot of no points; of packed values or
        unpacked, or of a varint; in field 1, field 2 or both; of the sweep
        or of a later series; through files, memory or no reader, in
        process and through `program.respond`, as an older Ledare refused a
        series that held values and named a vector. The first series that
        carries one is named, before any other fault of the message: a
        series before it that names no vector, no ground, no plot, no
        reader."""
        results = _Results(self)
        analysis = self._referenced(results)
        memory = results.memory()
        parameters = pack(ReadingParameters(inp=Net(name="out"), held=Net(name="in")))
        cases = [
            (packed, what, real_parts, imaginary_parts, numbers)
            for packed in (True, False)
            for what in ("sweep", "voltage 'in'")
            for real_parts, imaginary_parts, numbers in (
                ([99.0], [], "1"),
                ([], [-2.0], "2"),
                ([99.0, 98.0], [-2.0, -3.0], "1 and 2"),
            )
        ]
        for packed, what, real_parts, imaginary_parts, numbers in cases:
            with self.subTest(packed=packed, what=what, numbers=numbers):
                given = protocol_pb2.AnalysisResult()
                given.CopyFrom(analysis)
                series = given.sweep if what == "sweep" else given.voltages[0].values
                self.assertTrue(series.HasField("vector"))
                series.MergeFromString(
                    _held_by_an_older_ledare(real_parts, imaginary_parts, packed=packed)
                )
                given = protocol_pb2.AnalysisResult.FromString(
                    given.SerializeToString()
                )
                words = _reserved_words(what, numbers)
                for plots in (results.plots, memory, None):
                    self.assertEqual(self._refused(given, plots), words)
                with self.assertRaises(ValueError) as raised:
                    Result(given, plots=results.plots)
                self.assertEqual(str(raised.exception), words)
                (response,) = program.respond(
                    _Reads(),
                    _requests(
                        parameters,
                        [
                            protocol_pb2.Request(
                                id="x",
                                extract=protocol_pb2.Extract(
                                    results=[
                                        protocol_pb2.SimulationResult(analyses=[given])
                                    ]
                                ),
                            )
                        ],
                    ),
                    results.plots,
                ).responses
                self.assertEqual(response.WhichOneof("outcome"), "error", response)
                self.assertIn(f"ProtocolError: {words}", response.error)
        # Of a varint, which no older Ledare wrote there, and of a plot of no
        # points, whose reads would give no value.
        varint = protocol_pb2.AnalysisResult()
        varint.CopyFrom(analysis)
        varint.currents[0].values.MergeFromString(_varint(2 << 3 | 0) + _varint(5))
        self.assertEqual(
            self._refused(varint, results.plots),
            _reserved_words("current 'VIN'", "2"),
        )
        empty = protocol_pb2.AnalysisResult()
        empty.CopyFrom(analysis)
        empty.plot.points = 0
        empty.sweep.MergeFromString(_held_by_an_older_ledare([99.0]))
        self.assertEqual(
            self._refused(empty, results.plots), _reserved_words("sweep", "1")
        )
        # The first series that carries one is named before any other fault.
        later = _reserved_words("current 'VIN'", "1")
        for fault in ("vector", "ground", "plot", "reader"):
            with self.subTest(fault=fault):
                faulty = protocol_pb2.AnalysisResult()
                faulty.CopyFrom(analysis)
                faulty.currents[0].values.MergeFromString(
                    _held_by_an_older_ledare([99.0])
                )
                if fault == "vector":
                    faulty.sweep.ClearField("vector")
                elif fault == "ground":
                    faulty.ground = ""
                elif fault == "plot":
                    faulty.ClearField("plot")
                plots = None if fault == "reader" else results.plots
                self.assertEqual(self._refused(faulty, plots), later)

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
        dealt.plot.set = "mismatch"
        cases.append((dealt, "missing simulation result 'r1' of the set 'mismatch'"))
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
                    [("ordinary", "s", "0_0.arrow", 2, [(1, real, imaginary)])]
                )
        for imaginary in (b"", two):
            memory = _plots.MemoryPlots(
                [("ordinary", "s", "0_0.arrow", 2, [(1, two, imaginary)])]
            )
            self.assertEqual(
                memory.plot("ordinary", "s", "0_0.arrow", 2).vector(1), (two, imaginary)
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
            plot=protocol_pb2.Plot(
                set="ordinary", session="wide", file="0_0.arrow", points=points
            ),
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


def _read(raw: bytes, *, done: bool) -> protocol_pb2.Response:
    """What `Reading` answers of `raw`'s plot, its nets `out` as `inp` and
    `in` as `held`, of the values that the tests' own reader of raw plots
    gives, apart from `_plots`: an advance's end, or an extraction's
    result."""
    out = _raw_vector(raw, "v(out)")
    if done:
        values = np.concatenate([_raw_vector(raw), np.real(out), np.imag(out)])
        state = ReadingState(values=values.tolist())
        return protocol_pb2.Response(id="advance", done=state_proto(state))
    offset = float(np.real(out)[-1] - np.real(_raw_vector(raw, "v(in)"))[-1])
    return protocol_pb2.Response(
        id="extract",
        result=pack(ReadingResult(offset=Quantity(value=offset, unit="V"))),
    )


class ProgramTest(unittest.TestCase):
    def test_reading_answers_with_the_values_of_the_plots_named(self) -> None:
        """A search's advance and extraction, of a real plot, a complex one
        and one of the models that deal mismatch, of the session of the same
        name as the second's with the PDK's models, which the program finds
        in its `--results` of either set, answer with the raw
        plots' values as the tests' own reader gives them, to the byte; and
        so do the same calls answered in process of memory."""
        results = _Results(self)
        cases = [
            ("p1", _real_raw(), _ANALYSES[:1], False),
            ("p2", _complex_raw(), _ANALYSES[1:2], False),
            ("p1", _complex_raw(), _ANALYSES[1:2], True),
        ]
        parameters = pack(ReadingParameters(inp=Net(name="out"), held=Net(name="in")))
        reading = harness.program(_READING)
        for digest, raw, analyses, mismatch in cases:
            referenced = _decoded_session(
                results, digest, (raw,), analyses, mismatch=mismatch
            )
            calls = [
                protocol_pb2.Request(
                    id="advance",
                    advance=protocol_pb2.Advance(results=[referenced], stage=1),
                ),
                protocol_pb2.Request(
                    id="extract", extract=protocol_pb2.Extract(results=[referenced])
                ),
            ]
            requests = _requests(parameters, calls)
            wanted = protocol_pb2.Responses(
                responses=[_read(raw, done=True), _read(raw, done=False)]
            ).SerializeToString(deterministic=True)
            answered = harness.run(
                reading,
                requests,
                results=(
                    ("ordinary", results.ordinary),
                    ("mismatch", results.mismatch),
                ),
            )
            self.assertEqual(
                answered.SerializeToString(deterministic=True), wanted, digest
            )
            self.assertEqual(
                program.respond(
                    Reading(), requests, results.memory()
                ).SerializeToString(deterministic=True),
                wanted,
                digest,
            )

    def test_low_pass_response_extracts_and_shows_as_in_process(self) -> None:
        """A library type's extraction and figure of an AC analysis, of the
        files that its program reads, are those of the same calls answered
        in process, of memory, of the files in place and of copies, to the
        byte; and its bandwidth is the plot's pole's."""
        results = _Results(self)
        referenced = _decoded_session(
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
        low_pass = harness.program(_LOW_PASS)
        extract = protocol_pb2.Request(
            id="x", extract=protocol_pb2.Extract(results=[referenced])
        )
        (response,) = harness.run(
            low_pass,
            _requests(parameters, [extract]),
            results=(("ordinary", results.ordinary),),
        ).responses
        self.assertEqual(response.WhichOneof("outcome"), "result", response)
        result = LowPassResponseResult.FromString(response.result.payload)
        self.assertAlmostEqual(result.bandwidth.value, 1e5, delta=1e4)
        requests = _requests(
            parameters,
            [
                extract,
                protocol_pb2.Request(
                    id="s",
                    show=protocol_pb2.Show(
                        results=[referenced], result=response.result
                    ),
                ),
            ],
        )
        answered = harness.run(
            low_pass, requests, results=(("ordinary", results.ordinary),)
        )
        self.assertEqual(
            [found.WhichOneof("outcome") for found in answered.responses],
            ["result", "figure"],
        )
        for kind, plots in results.readers().items():
            self.assertEqual(
                program.respond(LowPassResponse(), requests, plots).SerializeToString(
                    deterministic=True
                ),
                answered.SerializeToString(deterministic=True),
                kind,
            )

    def test_a_call_in_process_reads_memory_as_its_program_reads_files(
        self,
    ) -> None:
        """A call answered in process (`program.respond`) of results read of
        memory, as the framework's in-process callers give them, or of the
        files, in place or of copies, is answered to the byte as its program
        answers it of the files, with the raw plot's values as the tests'
        own reader gives them."""
        results = _Results(self)
        raw = _low_pass_raw(1e5)
        referenced = _decoded_session(results, "m1", (raw,), _ANALYSES[1:2])
        parameters = pack(ReadingParameters(inp=Net(name="out"), held=Net(name="in")))
        requests = _requests(
            parameters,
            [
                protocol_pb2.Request(
                    id="extract", extract=protocol_pb2.Extract(results=[referenced])
                )
            ],
        )
        wanted = protocol_pb2.Responses(
            responses=[_read(raw, done=False)]
        ).SerializeToString(deterministic=True)
        of_files = harness.run(
            harness.program(_READING),
            requests,
            results=(("ordinary", results.ordinary),),
        )
        self.assertEqual(of_files.SerializeToString(deterministic=True), wanted)
        for kind, plots in results.readers().items():
            responses = program.respond(Reading(), requests, plots)
            self.assertEqual(
                responses.SerializeToString(deterministic=True), wanted, kind
            )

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
            program,
            _requests(parameters, calls),
            results=[("ordinary", results.ordinary)],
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
                results=[("ordinary", results.ordinary)],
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
                program,
                _requests(parameters, calls),
                results=[("ordinary", results.ordinary)],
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
                    [("ordinary", results.ordinary), ("mismatch", results.mismatch)],
                    in_place=True,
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


if __name__ == "__main__":
    unittest.main()
