# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Minimal test-only helpers for unit-testing custom measurement types.

Provides ideal synthetic testbench construction (`Block`, `Netlist`, `ground`,
`parts`), fixture views (`fixture`, `fixture_view`), synthetic plot-backed
analysis results (`analysis_result`, `plot_reader`, `ResultDirectories`,
`results_directories`), compiled program calls (`call`, `planned`), ngspice
simulation (`simulate`, `simulate_plans`), the results that they give read in
the test's process (`results_of`), and end-to-end execution (`Executed`,
`executed`, `measured`, `shown`) without exposing Ledare's internal simulator,
PDK, or compile program directly.

Both simulated results (`simulate`, `simulate_plans`) and synthetic results
(`analysis_result`) name their plots, as a spec check's do, among directories
that the framework keeps for as long as the test's process lives
(`decode.kept_results`, the process's one, made once), and `call` (and so
`executed`, `measured` and `shown`) gives a type's program those directories,
in which it maps the plots in place. That is sound because nothing modifies or
truncates a file of them while the process lives: they are the process's own,
each session is moved in whole, once its programs wrote it, into a directory
of its own that no other session shares (for `analysis_result`, staged
outside the kept directories and moved into place once both the plot and
`session.binpb` are complete), and never written again; nothing is reused, so
every simulation runs, as it did before results named their plots.

Their limits (`decode.Kept`): they live until the process exits, and every
session simulated or built stays on disk until then; they are removed as the
process exits, so that a hard exit leaves them behind and a child forked of the
process that outlives it loses them; and the results that `simulate`,
`simulate_plans`, `executed` and `analysis_result` give are readable in that
process alone, through `results_of`, `plot_reader`, `call`, or `harness.run`
with `results_directories()`, so that they can't be saved to a file and read in
another process.
"""

from __future__ import annotations

import os
import shutil
import struct
import tempfile
from collections.abc import Mapping, Sequence
from dataclasses import dataclass
from numbers import Complex, Real
from pathlib import Path
from typing import Any, Literal, TypeVar

import numpy as np
from google.protobuf.message import Message

from ledare.pdk import testing as _pdk_testing
from ledare.schematic import parts
from ledare.schematic.schematic import Block, Netlist, ground
from ledare.sim import kernel as _kernel
from ledare.sim import session_pb2 as _session_pb2
from ledare.sim.waveforms import _writer
from ledare.spec.conditions import nominal as _nominal
from ledare.spec.measurements import protocol_pb2 as _protocol_pb2
from ledare.spec.measurements.figure_pb2 import Figure as _Figure
from ledare.spec.measurements.framework.compile_rust import (
    compile_responses as _compile_responses,
)
from ledare.spec.measurements.framework.decode import (
    bound_probes as _bound_probes,
)
from ledare.spec.measurements.framework.decode import (
    fixture_view as _decode_fixture_view,
)
from ledare.spec.measurements.framework.decode import (
    kept_results as _kept_results,
)
from ledare.spec.measurements.framework.protocol import (
    condition_proto as _condition_proto,
)
from ledare.spec.measurements.framework.protocol import (
    fixture_proto as _fixture_proto,
)
from ledare.spec.measurements.framework.sessions import (
    kept as _kept,
)
from ledare.spec.measurements.harness import (
    program as _program,
)
from ledare.spec.measurements.harness import (
    run as _run,
)
from ledare.spec.measurements.measurement_type import (
    Fixture as _Fixture,
)
from ledare.spec.measurements.measurement_type import (
    PlotReader as _PlotReader,
)
from ledare.spec.measurements.measurement_type import (
    Results as _Results,
)
from ledare.spec.measurements.measurement_type import (
    Simulation as _Simulation,
)
from ledare.spec.measurements.protocol import (
    pack as _pack,
)
from ledare.spec.measurements.protocol import (
    planned_proto as _planned_proto,
)
from ledare.spec.measurements.protocol import (
    results_of as _results_of,
)
from ledare.spec.preparation_pb2 import WorkflowState as _WorkflowState

__all__ = [
    "Block",
    "Executed",
    "Netlist",
    "ResultDirectories",
    "analysis_result",
    "call",
    "executed",
    "fixture",
    "fixture_view",
    "ground",
    "measured",
    "parts",
    "planned",
    "plot_reader",
    "results_directories",
    "results_of",
    "shown",
    "simulate",
    "simulate_plans",
]

_DEFAULT_PDK = "gf180mcuD"
_FIXTURE_NAME = "fixture"
_SYNTHETIC_PLOT_FILE = "0_0.arrow"

# The set of the kept directories that `analysis_result` writes its sessions
# in, the facade's own, apart from any simulator's.
_SYNTHETIC_SET = "synthetic"

_AnalysisKind = Literal["op", "dc", "ac", "tran", "noise"]
_Series = Sequence[int | float | complex] | np.ndarray[Any, Any]
_ProbeKey = TypeVar("_ProbeKey", bound=tuple[str, ...])

_PLOT_METADATA: dict[_AnalysisKind, tuple[str, str, str]] = {
    "op": ("op", "sweep", "voltage"),
    "dc": ("dc", "sweep", "voltage"),
    "ac": ("ac", "frequency", "frequency"),
    "tran": ("tran", "time", "time"),
    "noise": ("noise", "frequency", "frequency"),
}


@dataclass(frozen=True)
class Executed:
    """Result of executing a measurement program end-to-end on a testbench."""

    result: _protocol_pb2.Packed
    simulations: tuple[_protocol_pb2.SimulationResult, ...]
    figure: _Figure | None = None


@dataclass(frozen=True)
class ResultDirectories:
    """Directories holding the facade's simulated and synthetic plot sessions
    for the life of this process, each a set of models' and its directory,
    as `harness.run` takes them."""

    results: tuple[tuple[str, Path], ...]


def results_directories() -> ResultDirectories:
    """Returns the facade's kept result directories, for tests that call
    `harness.run` directly on results from `simulate` or `analysis_result`.

    The returned paths, and every file reached through them, are read-only for
    the caller: measurement programs map plots in place under the contract that
    nothing modifies or truncates them while the process lives.
    """
    return ResultDirectories(results=tuple(_kept_results().results()))


def plot_reader() -> _PlotReader:
    """Returns a `PlotReader` over the facade's kept result directories, for
    tests that pass results from `simulate` or `analysis_result` directly to
    `Result(..., plots=...)`, `protocol.results_of`, or `program.respond`."""
    return _kept_results().reader()


def _coerce_series(values: object, *, label: str) -> tuple[int, bytes, bytes | None]:
    """Converts a 1-D numpy array (real integer, real floating, or complex
    floating dtype; never masked) or numeric sequence to `(points, real_bytes,
    imag_bytes)` in native-endian float64 bit representation (`imag_bytes` is
    `None` for real inputs), preserving signed zeros, infinities, and NaN
    payloads bit for bit in the stored float64 parts."""
    if isinstance(values, np.ma.MaskedArray):
        raise ValueError(f"{label} must not be a masked array")
    if isinstance(values, np.ndarray):
        if values.ndim != 1:
            raise ValueError(f"{label} must be 1-dimensional, got {values.ndim}D")
        kind = values.dtype.kind
        if kind == "b":
            raise ValueError(f"{label} must hold numeric values, not booleans")
        if kind == "c":
            arr = (
                np.ascontiguousarray(values)
                if values.dtype == np.dtype("=c16")
                else np.ascontiguousarray(values, dtype=np.dtype("=c16"))
            )
            words = arr.view(np.uint64).reshape(-1, 2)
            return (
                len(arr),
                np.ascontiguousarray(words[:, 0]).tobytes(),
                np.ascontiguousarray(words[:, 1]).tobytes(),
            )
        if kind == "f":
            arr = (
                np.ascontiguousarray(values)
                if values.dtype == np.dtype("=f8")
                else np.ascontiguousarray(values, dtype=np.dtype("=f8"))
            )
            return len(arr), arr.view(np.uint64).tobytes(), None
        if kind in ("i", "u"):
            arr = np.ascontiguousarray(values, dtype=np.dtype("=f8"))
            return len(arr), arr.view(np.uint64).tobytes(), None
        raise ValueError(f"{label} has unsupported dtype {values.dtype}")

    if isinstance(values, (str, bytes, bytearray)):
        raise ValueError(
            f"{label} must be a sequence of numbers, not {type(values).__name__}"
        )
    if not isinstance(values, Sequence):
        raise ValueError(
            f"{label} must be a 1-D numpy array or sequence of numbers, "
            f"got {type(values).__name__}"
        )

    items = list(values)
    is_complex = False
    for item in items:
        if isinstance(item, (bool, np.bool_)):
            raise ValueError(f"{label} must hold numeric values, not booleans")
        if isinstance(item, (np.timedelta64, np.datetime64)):
            raise ValueError(
                f"{label} contains unsupported value of type {type(item).__name__}"
            )
        if isinstance(item, (complex, np.complexfloating)):
            is_complex = True
        elif isinstance(item, (int, float, np.floating, np.integer)):
            pass
        elif isinstance(item, Complex):
            if not isinstance(item, Real):
                is_complex = True
        else:
            raise ValueError(
                f"{label} contains non-numeric value of type {type(item).__name__}"
            )

    count = len(items)
    if count == 0:
        return 0, b"", (b"" if is_complex else None)
    if is_complex:
        try:
            reals = [float(item.real) for item in items]
            imags = [float(item.imag) for item in items]
        except OverflowError as error:
            raise ValueError(f"{label} overflows float64: {error}") from error
        return (
            count,
            struct.pack(f"={count}d", *reals),
            struct.pack(f"={count}d", *imags),
        )
    try:
        reals = [float(item) for item in items]
    except OverflowError as error:
        raise ValueError(f"{label} overflows float64: {error}") from error
    return count, struct.pack(f"={count}d", *reals), None


def _voltage_key(net: str, inside: Sequence[str] = ()) -> str:
    """The key by which two voltages of a synthetic plot collide: Ledare's
    label of the voltage (`_writer.label`), which a reader finds it by, with
    ASCII letters folded, as no two nets differ in their case alone. A
    top-level net `xDUT.mid` and a probe `("DUT", "mid")`, which ngspice
    would flatten alike, are labelled apart (`v(xDUT.mid)` and
    `v(DUT/mid)`)."""
    return _writer.label("voltage", [*inside, net]).lower()


def analysis_result(
    *,
    ground: str,
    sweep: _Series,
    voltages: Mapping[str, _Series] | None = None,
    currents: Mapping[str, _Series] | None = None,
    probes: Mapping[_ProbeKey, _Series] | None = None,
    readings: Mapping[_ProbeKey, Sequence[tuple[_Series | None, float]]] | None = None,
    output_noise: _Series | None = None,
    input_noise: _Series | None = None,
    kind: _AnalysisKind | None = None,
) -> _protocol_pb2.AnalysisResult:
    """Builds a plot-backed `AnalysisResult` from arrays or numeric sequences.

    Writes one Arrow IPC plot and its `session.binpb` into a fresh session
    directory under the facade's kept results (staged outside the kept
    directories and published atomically when complete, after the returned
    protobuf has been constructed and validated), and returns an
    `AnalysisResult` naming that plot and its vectors. The returned message
    works identically in process (`results_of`, `Result(..., plots=plot_reader())`)
    and across a program subprocess (`call`, or `harness.run` with
    `results_directories()`).

    Bit representation: each vector's float64 parts (real, and imaginary for
    complex plots) are stored bit for bit in the Arrow file. Reading a real
    plot through `Result` returns those exact float64 bits; reading a complex
    plot applies `Result`'s existing `real + 1j * imag` reconstruction (the
    same as for solver plots, identically in the test's process and in a
    program subprocess — so e.g. `complex(2.0, inf)` reads as `nan+infj`,
    `complex(-0.0, -0.0)` loses its imaginary sign, and a real sweep `[-0.0]`
    reads as `[+0.0]` when the plot is complex).

    Plot metadata follows these of the conventions by which a solve program
    names a plot (Ledare's names, version 3 of the Arrow format), and no
    others: the plot's name is the analysis kind, its role; the sweep's
    vector, its label and kind, at index 0 (`time`, `frequency`, or a DC
    sweep's `sweep` of kind `voltage`); a net's voltage labelled `v(<net>)`
    of kind `voltage`, a probe's by its path, `v(<inside>/<net>)`, and a
    source's current `i(<source>)` of kind `current`, each name as the test
    gives it, escaped as a label escapes it; and a noise analysis's two
    spectra, `input_noise_spectrum` then `output_noise_spectrum`, both of
    kind `voltage_density`; each vector's unit its kind's. The vectors after
    the sweep are in the order that the test gives them, voltages, then
    currents, then probes, which needn't be the order in which ngspice would
    save the same circuit's. Nothing reads a hand-built plot by its vectors'
    order: the returned result names each by its position. Unlike a solve
    program's — where an operating point has no separate sweep vector and
    puts its first saved voltage at index 0 — a synthetic `"op"` plot keeps
    a 1-point `sweep` vector at index 0 so `Result.x` and zero-net operating
    point fixtures work uniformly.

    Args:
        ground: Name of the testbench's ground net (required, non-empty).
        sweep: Swept variable values (time, frequency, DC sweep, or `[0.0]`
            for an operating point). Every other series must have the same
            length. NumPy arrays must be 1-D, unmasked, and of a real integer,
            real floating, or (for complex analyses) complex floating dtype.
        voltages: Top-level net voltages keyed by net name. Net names must be
            non-empty, case-insensitively distinct, and distinct from
            `ground`.
        currents: Voltage-source currents keyed by source name (case-insensitively
            distinct).
        probes: Internal net voltages keyed by a tuple `(*inside, net)` of at
            least two non-empty strings (outermost instance first, then the net
            name, which may itself contain dots). Dotted strings are refused.
        readings: Voltages read at a device's terminal or an instance's port
            (`Simulation.readings`), keyed as `probes` are by `(*inside,
            part.pin)`, each the nodes that it reads, in order, each a series,
            or None of the testbench's ground, with its weight: the result's
            probe names each node's vector with its weight
            (`ProbedResult.terms`), which `Result.v` sums. Each node's vector
            is labelled by the reading's path and its position among its
            nodes, `v(<inside>/<part.pin>/<n>)`.
        output_noise: Output noise spectral density (V/sqrt(Hz)). Must be paired
            with `input_noise` and cannot be combined with `voltages`,
            `currents`, or `probes`.
        input_noise: Input-referred noise spectral density (V/sqrt(Hz)).
        kind: Optional analysis kind (`"op"`, `"dc"`, `"ac"`, `"tran"`,
            `"noise"`). Inferred when omitted: `"noise"` when noise spectra are
            given, `"ac"` when any series holds complex values, `"op"` for a
            1-point real analysis, and `"tran"` otherwise. Complex (`"ac"`)
            plots store every vector as complex (real inputs receive `+0.0`
            imaginary parts), matching ngspice.
    """
    if not isinstance(ground, str) or not ground:
        raise ValueError("ground must be a non-empty net name")
    if kind is not None and kind not in _PLOT_METADATA:
        raise ValueError(
            f"unknown analysis kind {kind!r}; expected one of "
            f"{', '.join(repr(k) for k in _PLOT_METADATA)}"
        )

    has_noise = output_noise is not None or input_noise is not None or kind == "noise"
    if has_noise:
        if kind is not None and kind != "noise":
            raise ValueError(
                f"noise spectra require kind='noise' (or None), got {kind!r}"
            )
        if output_noise is None or input_noise is None:
            raise ValueError(
                "a noise analysis requires both output_noise and input_noise"
            )
        if voltages or currents or probes or readings:
            raise ValueError(
                "a noise analysis cannot include voltages, currents, probes, or readings"
            )

    points, sweep_real, sweep_imag = _coerce_series(sweep, label="sweep")
    first_complex_label: str | None = "sweep" if sweep_imag is not None else None

    seen_voltages: dict[str, str | tuple[str, ...]] = {}
    voltage_entries: list[tuple[str, str, bytes, bytes | None]] = []
    for net, series in (voltages or {}).items():
        if not isinstance(net, str) or not net:
            raise ValueError(
                f"voltage net name must be a non-empty string, got {net!r}"
            )
        if net.lower() == ground.lower():
            raise ValueError(f"voltage net {net!r} duplicates ground {ground!r}")
        key = _voltage_key(net)
        if key in seen_voltages:
            raise ValueError(
                f"duplicate voltage net {net!r} (collides with {seen_voltages[key]!r})"
            )
        seen_voltages[key] = net
        label = f"voltage {net!r}"
        count, real, imag = _coerce_series(series, label=label)
        if count != points:
            raise ValueError(
                f"{label} has {count} points, expected {points} to match sweep"
            )
        if imag is not None and first_complex_label is None:
            first_complex_label = label
        voltage_entries.append((net, _writer.label("voltage", [net]), real, imag))

    seen_currents: dict[str, str] = {}
    current_entries: list[tuple[str, str, bytes, bytes | None]] = []
    for source, series in (currents or {}).items():
        if not isinstance(source, str) or not source:
            raise ValueError(
                f"current source name must be a non-empty string, got {source!r}"
            )
        key = source.lower()
        if key in seen_currents:
            raise ValueError(
                f"duplicate current source {source!r} "
                f"(collides with {seen_currents[key]!r})"
            )
        seen_currents[key] = source
        label = f"current {source!r}"
        count, real, imag = _coerce_series(series, label=label)
        if count != points:
            raise ValueError(
                f"{label} has {count} points, expected {points} to match sweep"
            )
        if imag is not None and first_complex_label is None:
            first_complex_label = label
        current_entries.append((source, _writer.label("current", [source]), real, imag))

    probe_entries: list[tuple[tuple[str, ...], str, str, bytes, bytes | None]] = []
    for probe_key, series in (probes or {}).items():
        if (
            not isinstance(probe_key, tuple)
            or len(probe_key) < 2
            or not all(isinstance(part, str) and bool(part) for part in probe_key)
        ):
            raise ValueError(
                "each probe key must be a tuple (*inside, net) of at least two "
                f"non-empty strings, got {probe_key!r}"
            )
        inside = probe_key[:-1]
        net = probe_key[-1]
        key = _voltage_key(net, inside)
        if key in seen_voltages:
            raise ValueError(
                f"duplicate probe {probe_key!r} (collides with {seen_voltages[key]!r})"
            )
        seen_voltages[key] = probe_key
        label = f"probe {probe_key!r}"
        count, real, imag = _coerce_series(series, label=label)
        if count != points:
            raise ValueError(
                f"{label} has {count} points, expected {points} to match sweep"
            )
        if imag is not None and first_complex_label is None:
            first_complex_label = label
        probe_entries.append(
            (inside, net, _writer.label("voltage", [*inside, net]), real, imag)
        )

    reading_entries: list[
        tuple[
            tuple[str, ...],
            str,
            list[tuple[str, bytes, bytes | None] | None],
            list[float],
        ]
    ] = []
    for reading_key, terms in (readings or {}).items():
        if (
            not isinstance(reading_key, tuple)
            or len(reading_key) < 2
            or not all(isinstance(part, str) and bool(part) for part in reading_key)
        ):
            raise ValueError(
                "each reading key must be a tuple (*inside, part.pin) of at least two "
                f"non-empty strings, got {reading_key!r}"
            )
        inside = reading_key[:-1]
        net = reading_key[-1]
        key = _voltage_key(net, inside)
        if key in seen_voltages:
            raise ValueError(
                f"duplicate reading {reading_key!r} (collides with {seen_voltages[key]!r})"
            )
        seen_voltages[key] = reading_key
        if not terms:
            raise ValueError(f"reading {reading_key!r} reads no node")
        nodes: list[tuple[str, bytes, bytes | None] | None] = []
        weights: list[float] = []
        for at, (series, weight) in enumerate(terms):
            weights.append(float(weight))
            if series is None:
                nodes.append(None)
                continue
            label = f"reading {reading_key!r}'s node {at}"
            count, real, imag = _coerce_series(series, label=label)
            if count != points:
                raise ValueError(
                    f"{label} has {count} points, expected {points} to match sweep"
                )
            if imag is not None and first_complex_label is None:
                first_complex_label = label
            nodes.append(
                (_writer.label("voltage", [*inside, net, str(at)]), real, imag)
            )
        reading_entries.append((inside, net, nodes, weights))

    out_noise_real = b""
    in_noise_real = b""
    if has_noise:
        assert output_noise is not None and input_noise is not None
        out_count, out_noise_real, out_imag = _coerce_series(
            output_noise, label="output_noise"
        )
        if out_count != points:
            raise ValueError(
                f"output_noise has {out_count} points, expected {points} to match sweep"
            )
        if out_imag is not None and first_complex_label is None:
            first_complex_label = "output_noise"
        in_count, in_noise_real, in_imag = _coerce_series(
            input_noise, label="input_noise"
        )
        if in_count != points:
            raise ValueError(
                f"input_noise has {in_count} points, expected {points} to match sweep"
            )
        if in_imag is not None and first_complex_label is None:
            first_complex_label = "input_noise"

    any_complex = first_complex_label is not None
    if has_noise:
        if any_complex:
            raise ValueError(
                f"{first_complex_label} holds complex values, which a noise "
                "analysis cannot hold"
            )
        resolved_kind: _AnalysisKind = "noise"
        is_complex = False
    elif kind is not None:
        resolved_kind = kind
        is_complex = kind == "ac"
        if any_complex and not is_complex:
            raise ValueError(
                f"{first_complex_label} holds complex values, which are only "
                f"valid for an 'ac' analysis, got kind={kind!r}"
            )
        if kind == "op" and points != 1:
            raise ValueError(
                f"an operating point ('op') analysis must have 1 point, got {points}"
            )
    elif any_complex:
        resolved_kind = "ac"
        is_complex = True
    elif points == 1:
        resolved_kind = "op"
        is_complex = False
    else:
        resolved_kind = "tran"
        is_complex = False

    plot_name, sweep_name, sweep_kind = _PLOT_METADATA[resolved_kind]
    zero_imag = b"\x00" * (points * 8)
    vectors: list[tuple[str, str]] = [(sweep_name, sweep_kind)]
    columns: list[bytes] = (
        [sweep_real, sweep_imag if sweep_imag is not None else zero_imag]
        if is_complex
        else [sweep_real]
    )

    def add_vector(
        vector_name: str,
        vector_kind: str,
        real: bytes,
        imag: bytes | None,
    ) -> int:
        if vector_name == sweep_name:
            raise ValueError(
                f"vector {vector_name!r} collides with the {resolved_kind!r} "
                f"sweep vector {sweep_name!r}"
            )
        index = len(vectors)
        vectors.append((vector_name, vector_kind))
        columns.append(real)
        if is_complex:
            columns.append(imag if imag is not None else zero_imag)
        return index

    named_voltages: list[tuple[str, int]] = []
    named_currents: list[tuple[str, int]] = []
    named_probes: list[tuple[tuple[str, ...], str, int]] = []
    named_readings: list[
        tuple[tuple[str, ...], str, list[int | None], list[float]]
    ] = []
    out_noise_idx = 0
    in_noise_idx = 0
    if has_noise:
        # Match a solve program's noise plot's order and kind:
        # `input_noise_spectrum` before `output_noise_spectrum`, both
        # `voltage_density`.
        in_noise_idx = add_vector(
            "input_noise_spectrum", "voltage_density", in_noise_real, None
        )
        out_noise_idx = add_vector(
            "output_noise_spectrum", "voltage_density", out_noise_real, None
        )
    else:
        for net, vector_name, real, imag in voltage_entries:
            named_voltages.append((net, add_vector(vector_name, "voltage", real, imag)))
        for source, vector_name, real, imag in current_entries:
            named_currents.append(
                (source, add_vector(vector_name, "current", real, imag))
            )
        for inside, net, vector_name, real, imag in probe_entries:
            named_probes.append(
                (inside, net, add_vector(vector_name, "voltage", real, imag))
            )
        for inside, net, nodes, weights in reading_entries:
            named_readings.append(
                (
                    inside,
                    net,
                    [
                        None
                        if node is None
                        else add_vector(node[0], "voltage", node[1], node[2])
                        for node in nodes
                    ],
                    weights,
                )
            )

    # Construct and validate the complete returned protobuf before creating any
    # session directory, so invalid UTF-8 strings (e.g. lone surrogates) fail
    # without publishing or leaving residue on disk.
    result = _protocol_pb2.AnalysisResult(
        ground=ground,
        sweep=_protocol_pb2.Series(vector=0),
        plot=_protocol_pb2.Plot(
            # The facade's own set of its synthetic sessions, in which
            # `write` below publishes it (`Kept.session`).
            set=_SYNTHETIC_SET,
            session="",
            file=_SYNTHETIC_PLOT_FILE,
            points=points,
        ),
    )
    if has_noise:
        result.output_noise.CopyFrom(_protocol_pb2.Series(vector=out_noise_idx))
        result.input_noise.CopyFrom(_protocol_pb2.Series(vector=in_noise_idx))
    else:
        for net, index in named_voltages:
            result.voltages.add(name=net, values=_protocol_pb2.Series(vector=index))
        for source, index in named_currents:
            result.currents.add(name=source, values=_protocol_pb2.Series(vector=index))
        for inside, net, index in named_probes:
            result.probes.add(
                inside=list(inside),
                net=net,
                values=_protocol_pb2.Series(vector=index),
            )
        for inside, net, indices, weights in named_readings:
            probe = result.probes.add(inside=list(inside), net=net)
            for node_index, weight in zip(indices, weights, strict=True):
                term = probe.terms.add(weight=weight)
                if node_index is not None:
                    term.values.CopyFrom(_protocol_pb2.Series(vector=node_index))
    result.SerializeToString(deterministic=True)

    kept = _kept_results()

    def write(directory: Path) -> None:
        # Stage outside the kept directories and replace the empty session directory
        # atomically once both the plot and `session.binpb` are written, so no
        # reader can observe a half-written fixture and failures leave nothing
        # behind. Populate `result.plot.session` before publishing so nothing
        # can fail after `os.replace`.
        staging = Path(
            tempfile.mkdtemp(prefix=".staging-", dir=directory.parent.parent)
        )
        try:
            _writer.write_plot(
                staging / _SYNTHETIC_PLOT_FILE,
                plot_name,
                is_complex,
                vectors,
                columns,
            )
            session_result = _session_pb2.SessionResult(request_digest=directory.name)
            (staging / _kernel.SESSION).write_bytes(
                session_result.SerializeToString(deterministic=True)
            )
            result.plot.session = directory.name
            os.replace(staging, directory)
        except BaseException:
            shutil.rmtree(staging, ignore_errors=True)
            raise

    kept.session(_SYNTHETIC_SET, "synthetic", write)
    return result


def fixture_view(
    testbench: Block,
    *,
    pdk: str | None = None,
    probes: Sequence[str] = (),
) -> _protocol_pb2.FixtureView:
    """The `FixtureView` proto for `testbench`."""
    loaded = _pdk_testing.load(pdk) if pdk is not None else None
    return _decode_fixture_view(_fixture_proto(testbench), loaded, probes)


def fixture(
    testbench: Block,
    *,
    pdk: str | None = None,
    probes: Sequence[str] = (),
) -> _Fixture:
    """The measurement API `Fixture` wrapper for `testbench`."""
    return _Fixture(fixture_view(testbench, pdk=pdk, probes=probes))


def call(
    program_path: str,
    testbench: Block,
    request: _protocol_pb2.Request,
    *,
    pdk: str = _DEFAULT_PDK,
    probes: Sequence[str] = (),
) -> _protocol_pb2.Response:
    """Runs `program_path` on `request` against `testbench`, compiling `plan`
    and `advance` responses with the PDK's compile program at its nominal
    condition, that call's simulations alone: a simulation that doesn't
    compile is the response's `error`, in the compile program's words. The
    program reads the plots that the request's results name, as `simulate`
    or `analysis_result` gives them, of the facade's directories.

    If `request.fixture` is empty, a copy with `fixture = "fixture"` is sent.
    """
    loaded = _pdk_testing.load(pdk)
    proto = _fixture_proto(testbench)
    name = request.fixture or _FIXTURE_NAME
    sent = request
    if not request.fixture:
        sent = _protocol_pb2.Request()
        sent.CopyFrom(request)
        sent.fixture = name
    requests = _protocol_pb2.Requests(
        views={name: _decode_fixture_view(proto, loaded, probes)},
        requests=[sent],
    )
    kept = _kept_results()
    responses = _run(
        _program(program_path),
        requests,
        results=kept.results(),
    )
    if sent.WhichOneof("call") in ("plan", "advance"):
        (condition,) = _nominal.resolve(loaded)
        compile_inputs = _protocol_pb2.CompileInputs(
            fixtures={name: proto},
            calls=[
                _protocol_pb2.CompileCall(
                    id=sent.id,
                    fixture=name,
                    condition=_condition_proto(condition),
                )
            ],
        )
        responses = _compile_responses(compile_inputs, responses, pdk=loaded)
    (response,) = responses.responses
    return response


def simulate(
    simulations: Sequence[_protocol_pb2.PlannedSimulation],
    testbench: Block,
    *,
    pdk: str = _DEFAULT_PDK,
    timeout: int = 60,
) -> list[_protocol_pb2.SimulationResult]:
    """Simulates `simulations`, a call's or several calls' planned
    simulations of `testbench`, with ngspice and decodes each into a
    `SimulationResult` that names its plots among the facade's directories,
    in their order, which `call` gives a type's program and `results_of`
    reads in the test's process: written into one file of simulations,
    compiled and solved by the PDK's two programs, each session within
    `timeout` seconds. Every simulation runs."""
    return _kept(
        simulations,
        _pdk_testing.load(pdk),
        testbench.name,
        timeout=timeout,
        into=_kept_results(),
    )


def results_of(
    simulations: Sequence[_protocol_pb2.SimulationResult],
    state: _WorkflowState | None = None,
) -> _Results:
    """`simulations`, as `simulate` or `analysis_result` gives them, read in
    the test's process as a type reads its results
    (`ledare.spec.measurements.protocol.results_of`), of a search's stage with
    its state `state`: their plots read of the facade's directories, each of a
    private copy of its file."""
    return _results_of(simulations, state, _kept_results().reader())


def simulate_plans(
    plans: Sequence[_Simulation],
    testbench: Block,
    *,
    pdk: str = _DEFAULT_PDK,
    timeout: int = 60,
) -> list[_protocol_pb2.SimulationResult]:
    """Compiles and simulates raw measurement `Simulation` plans, one
    stage's, with their names, on `testbench` at the PDK's nominal
    condition."""
    loaded = _pdk_testing.load(pdk)
    proto = _fixture_proto(testbench)
    (condition,) = _nominal.resolve(loaded)
    (compiled_resp,) = _compile_responses(
        _protocol_pb2.CompileInputs(
            fixtures={_FIXTURE_NAME: proto},
            calls=[
                _protocol_pb2.CompileCall(
                    id="plan",
                    fixture=_FIXTURE_NAME,
                    condition=_condition_proto(condition),
                )
            ],
        ),
        _protocol_pb2.Responses(
            responses=[
                _protocol_pb2.Response(
                    id="plan",
                    planned=_planned_proto(plans),
                )
            ]
        ),
        pdk=loaded,
    ).responses
    assert compiled_resp.WhichOneof("outcome") == "planned", compiled_resp
    return simulate(
        compiled_resp.planned.simulations, testbench, pdk=pdk, timeout=timeout
    )


def planned(
    program_path: str,
    parameters: Message,
    testbench: Block,
    *,
    pdk: str = _DEFAULT_PDK,
) -> _protocol_pb2.Response:
    """Runs and compiles `plan` for `parameters` on `testbench`."""
    return call(
        program_path,
        testbench,
        _protocol_pb2.Request(
            id="plan",
            parameters=_pack(parameters),
            fixture=_FIXTURE_NAME,
            plan=_protocol_pb2.Plan(),
        ),
        pdk=pdk,
        probes=_bound_probes(parameters),
    )


def executed(
    program_path: str,
    parameters: Message,
    testbench: Block,
    *,
    pdk: str = _DEFAULT_PDK,
    show: bool = False,
    timeout: int = 60,
) -> Executed:
    """Runs `plan`, `simulate`, any `advance` stages, `extract`, and optionally
    `show` for `parameters` on `testbench`."""
    probes = _bound_probes(parameters)
    plan_resp = planned(program_path, parameters, testbench, pdk=pdk)
    assert plan_resp.WhichOneof("outcome") == "planned", plan_resp
    stage = plan_resp.planned
    results = simulate(stage.simulations, testbench, pdk=pdk, timeout=timeout)
    state = stage.state
    stage_number = 1
    while stage.HasField("state"):
        adv_resp = call(
            program_path,
            testbench,
            _protocol_pb2.Request(
                id=f"advance {stage_number}",
                parameters=_pack(parameters),
                fixture=_FIXTURE_NAME,
                advance=_protocol_pb2.Advance(
                    state=stage.state,
                    results=results,
                    stage=stage_number,
                ),
            ),
            pdk=pdk,
            probes=probes,
        )
        outcome = adv_resp.WhichOneof("outcome")
        assert outcome in ("planned", "done"), adv_resp
        if outcome == "done":
            state = adv_resp.done
            break
        stage = adv_resp.planned
        results = simulate(stage.simulations, testbench, pdk=pdk, timeout=timeout)
        state = stage.state
        stage_number += 1

    ext_resp = call(
        program_path,
        testbench,
        _protocol_pb2.Request(
            id="extract",
            parameters=_pack(parameters),
            fixture=_FIXTURE_NAME,
            extract=_protocol_pb2.Extract(
                state=state if state.type_name else None,
                results=results,
            ),
        ),
        pdk=pdk,
        probes=probes,
    )
    assert ext_resp.WhichOneof("outcome") == "result", ext_resp

    figure: _Figure | None = None
    if show:
        show_resp = call(
            program_path,
            testbench,
            _protocol_pb2.Request(
                id="show",
                parameters=_pack(parameters),
                fixture=_FIXTURE_NAME,
                show=_protocol_pb2.Show(
                    state=state if state.type_name else None,
                    results=results,
                    result=ext_resp.result,
                ),
            ),
            pdk=pdk,
            probes=probes,
        )
        assert show_resp.WhichOneof("outcome") == "figure", show_resp
        figure = show_resp.figure

    return Executed(
        result=ext_resp.result,
        simulations=tuple(results),
        figure=figure,
    )


def measured(
    program_path: str,
    parameters: Message,
    testbench: Block,
    *,
    pdk: str = _DEFAULT_PDK,
    timeout: int = 60,
) -> _protocol_pb2.Packed:
    """Runs a measurement program end-to-end and returns its packed result."""
    return executed(
        program_path, parameters, testbench, pdk=pdk, show=False, timeout=timeout
    ).result


def shown(
    program_path: str,
    parameters: Message,
    testbench: Block,
    *,
    pdk: str = _DEFAULT_PDK,
    timeout: int = 60,
) -> tuple[_protocol_pb2.Packed, _Figure]:
    """Runs a measurement program end-to-end and returns `(result, figure)`."""
    ran = executed(
        program_path, parameters, testbench, pdk=pdk, show=True, timeout=timeout
    )
    assert ran.figure is not None
    return ran.result, ran.figure
