# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Standalone Python interface to the runner's Rust decoder of a session's
files, fixture-view builder and probe walk (`ledare/spec/runner/results.rs`
and `lookup.rs`), used by `data_run.answered_alone`, `measured.py`, and tests
without pulling the decoder into measurement types' own programs.

The decoder reads a plot through a map of its file, which is sound only
while no other writer changes the file, a promise that Python can't make
of a path as Rust's `unsafe` does. So the rule is this module's: the
binding that takes a session's directory (`_decode.simulation_result`) is
private to the framework, and it is given a directory that the framework
itself made and owns (`_Owned`, made by `_owned`, which sessions.py and
testing.py give the kernel), or a private copy of the files that it reads
of any other path, which `simulation_result`, the function that the
framework offers its callers, makes of a path that it didn't create."""

from __future__ import annotations

import os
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
from ledare.sim import kernel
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
class _Owned:
    """Private to the framework: a directory that the framework itself made
    and owns, which nothing else writes, made only by `_owned`; the decoder
    reads a session's files there in place, through maps of its plots'
    files."""

    path: Path


@contextmanager
def _owned(prefix: str = "ledare-session-") -> Iterator[_Owned]:
    """Private to the framework (sessions.py, testing.py): a new, empty
    directory inside a directory of this process's own (`tempfile.mkdtemp`,
    mode 0700), as Bazel gives a solver action the parent of its outputs,
    for the session that the kernel writes there, beside which it writes it
    first, and that the decoder reads in place; removed as the context
    ends. Its caller writes nothing there but through `kernel.execute`, and
    keeps it as it is until it is decoded."""
    with tempfile.TemporaryDirectory(prefix=prefix) as temporary:
        session = Path(temporary) / "session"
        session.mkdir()
        yield _Owned(session)


def simulation_result(
    session: preparation_pb2.PreparedSession,
    result: _Owned | Path,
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
    (`_Owned`) is read in place; of any other, the files that it reads, the
    session's protobuf and the plot of each analysis that `session` plans,
    are copied first into a directory of this call's own (`_copied`), so
    that no file that another writer may change is mapped."""
    if isinstance(result, _Owned):
        return _decoded(session, result.path, fixture, pdk, probes)
    with _owned("ledare-decode-") as private:
        _copied(session, result, private.path)
        return _decoded(session, private.path, fixture, pdk, probes)


def _copied(
    session: preparation_pb2.PreparedSession, result: Path, directory: Path
) -> None:
    """Copies into `directory`, which it makes, the files of the session's
    directory `result` that the decoder reads of `session`'s analyses: the
    session's protobuf and each analysis's plot. A file that isn't there is
    left for the decoder to say so, as of `result` itself; one that the
    filesystem won't give raises `ProtocolError` in the words that the
    decoder gave of it read in place, its path and the system's error, as
    Rust writes one."""
    directory.mkdir(exist_ok=True)
    plots = [
        kernel.plot_file(f"{session.seed}_{index}.raw")
        for index in range(len(session.plot_prefixes))
    ]
    for name in [kernel.SESSION, *plots]:
        source = result / name
        try:
            shutil.copyfile(source, directory / name)
        except FileNotFoundError:
            if name == kernel.SESSION:
                raise ProtocolError(_unread(source, 2)) from None
        except OSError as error:
            raise ProtocolError(_unread(source, error.errno or 0)) from None


def _unread(path: Path, number: int) -> str:
    """The decoder's words of a file at `path` that the filesystem won't
    give with the error `number`: the path and the error as Rust's
    `io::Error` writes one of the system's."""
    return f"{path}: {os.strerror(number)} (os error {number})"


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
