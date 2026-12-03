# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Standalone Python interface to the runner's Rust decoder of a session's
files, fixture-view builder and probe walk (`ledare/spec/runner/results.rs`
and `lookup.rs`), used by `data_run.answered_alone`, `measured.py`, and tests
without pulling the decoder into measurement types' own programs."""

from __future__ import annotations

import shutil
import tempfile
from collections.abc import Iterator, Sequence
from contextlib import contextmanager
from dataclasses import dataclass
from pathlib import Path

from google.protobuf import symbol_database
from google.protobuf.message import Message

from ledare.circuit import circuit_pb2
from ledare.pdk import pdk_pb2
from ledare.sim.compile import compile_pb2
from ledare.spec import preparation_pb2
from ledare.spec.measurements import protocol_pb2
from ledare.spec.measurements.framework import _decode
from ledare.spec.measurements.measurement_type import Role, roles
from ledare.spec.measurements.protocol import ProtocolError


@dataclass(frozen=True)
class Probed:
    """The net that a probe's path names inside an instance of a testbench
    (`probed`): the instances that hold it, outermost first, its name inside
    the innermost, by which a result reads it (`Result.v(net, inside)`),
    and the vector that a simulation saves of it."""

    inside: tuple[str, ...]
    net: str
    vector: str


def bound_probes(parameters: Message) -> list[str]:
    """Every `ledare.Probe.name` bound by `parameters`' probe roles."""
    found: list[str] = []
    for name, (role, repeated) in roles(type(parameters)).items():
        if role is not Role.PROBE:
            continue
        if repeated:
            found.extend(item.name for item in getattr(parameters, name))
        elif parameters.HasField(name):
            found.append(getattr(parameters, name).name)
    return found


def packed_bound_probes(packed: protocol_pb2.Packed) -> list[str]:
    """Every `ledare.Probe.name` bound by `packed` parameters, unpacked
    through the protobuf symbol database."""
    if not packed.type_name:
        return []
    kind = symbol_database.Default().GetSymbol(packed.type_name)
    return bound_probes(kind.FromString(packed.payload))


@dataclass(frozen=True)
class Owned:
    """A directory that the framework itself created and owns, which nothing
    else writes, made only by `owned`: the decoder reads a session's files
    there in place, through maps of its plots' files."""

    path: Path


@contextmanager
def owned(prefix: str = "ledare-session-") -> Iterator[Owned]:
    """A new directory of this process's own (`tempfile.mkdtemp`, mode
    0700), for a session's files that the kernel writes and the decoder
    reads in place, removed as the context ends. Its caller writes nothing
    there but the kernel's session, and keeps it as it is until it is
    decoded."""
    with tempfile.TemporaryDirectory(prefix=prefix) as temporary:
        yield Owned(Path(temporary))


def simulation_result(
    session: preparation_pb2.PreparedSession,
    result: Owned | Path,
    fixture: compile_pb2.Fixture,
    pdk: pdk_pb2.Pdk | None = None,
    probes: Sequence[str] = (),
) -> protocol_pb2.SimulationResult:
    """The decoded results of the simulation that `session` plans, from the
    solver's result, the session's files in the directory `result`, where the
    kernel wrote them (`kernel.execute`), decoded by the runner's Rust
    decoder using `fixture`, `pdk` and `probes`; raises `ProtocolError` where
    the result is another request's, lacks an output or expected vector, or
    doesn't decode.

    The decoder maps the plots' files that it reads, which another writer
    mustn't change while it does: a directory that the framework owns
    (`Owned`) is read in place, and any other is copied first into one of
    this call's own, so that no file that another writer may change is
    mapped."""
    if isinstance(result, Owned):
        return _decoded(session, result.path, fixture, pdk, probes)
    with owned("ledare-decode-") as private:
        copied = private.path / "session"
        shutil.copytree(result, copied)
        return _decoded(session, copied, fixture, pdk, probes)


def _decoded(
    session: preparation_pb2.PreparedSession,
    directory: Path,
    fixture: compile_pb2.Fixture,
    pdk: pdk_pb2.Pdk | None,
    probes: Sequence[str],
) -> protocol_pb2.SimulationResult:
    """`simulation_result` of the session's files in `directory`, one that
    the framework owns, read in place."""
    try:
        raw = _decode.simulation_result(
            session.SerializeToString(deterministic=True),
            directory,
            fixture.SerializeToString(deterministic=True),
            pdk.SerializeToString(deterministic=True) if pdk is not None else None,
            list(probes),
        )
    except ValueError as error:
        raise ProtocolError(str(error)) from None
    return protocol_pb2.SimulationResult.FromString(raw)


def probed(
    package: circuit_pb2.Package,
    probe: str,
    pdk: pdk_pb2.Pdk | None = None,
) -> Probed:
    """Resolves `probe` inside `package` (on `pdk`, for external SPICE
    modules) through the runner's Rust probe walk, returning a `Probed`."""
    try:
        inside, net, vector = _decode.probed(
            package.SerializeToString(deterministic=True),
            probe,
            pdk.SerializeToString(deterministic=True) if pdk is not None else None,
        )
    except ValueError as error:
        raise ProtocolError(str(error)) from None
    return Probed(tuple(inside), net, vector)


def fixture_view(
    fixture: compile_pb2.Fixture,
    pdk: pdk_pb2.Pdk | None = None,
    probes: Sequence[str] = (),
) -> protocol_pb2.FixtureView:
    """Builds the `FixtureView` of `fixture` (on `pdk`, for external SPICE
    modules) with every probe path in `probes` resolved through the runner's
    Rust walk; raises `ProtocolError` where the fixture is invalid or any probe
    fails to resolve."""
    try:
        raw = _decode.fixture_view(
            fixture.SerializeToString(deterministic=True),
            pdk.SerializeToString(deterministic=True) if pdk is not None else None,
            list(probes),
        )
    except ValueError as error:
        raise ProtocolError(str(error)) from None
    return protocol_pb2.FixtureView.FromString(raw)
