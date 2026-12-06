# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Standalone Python interface to the runner's Rust decoder of a session's
files, fixture-view builder and probe walk (`ledare/spec/runner/results.rs`
and `lookup.rs`), used by `data_run.answered_alone`, `measured.py`, the
measurement API's test facade and tests without pulling the decoder into
measurement types' own programs.

A session's decoded results name each analysis's plot and each series its
vector there, holding no value, as a spec check's extractions do: of
files that a type's program reads, which the caller keeps (`named`, of a
`Kept`'s sessions, `kept_results`); or, for a caller in the type's own process
that removes the session's files once they are decoded, with the vectors
that they name read of those files before then and held in memory, behind
the same interface as a program's reader of files (`held`,
`_plots.MemoryPlots`).

The decoder reads a plot through a map of its file, which is sound only
while no other writer changes the file, a promise that Python can't make
of a path as Rust's `unsafe` does. So the rule is this module's: the
bindings that take a session's directory (`_decode.named`, `_decode.held`)
are private to the framework, and read each plot of a private copy of its
file but where they are told that the directory is one that the framework
itself made and owns (`_Owned`, made by `_owned`, which sessions.py gives
the kernel, and by `Kept`). `named` and `held`, the functions that the
framework offers its callers, say so of an `_Owned` directory alone, and
have a path that they didn't create read of copies."""

from __future__ import annotations

import atexit
import os
import shutil
import tempfile
import threading
from collections.abc import Callable, Iterator, Sequence
from contextlib import contextmanager
from dataclasses import dataclass
from pathlib import Path

from google.protobuf import symbol_database
from google.protobuf.message import Message

from ledare.circuit import circuit_pb2
from ledare.pdk import pdk as pdk_lib
from ledare.sim.compile import compile_pb2
from ledare.spec import preparation_pb2
from ledare.spec.measurements import _plots, protocol_pb2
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
    and owns, which nothing else writes, made only by `_owned` and by
    `Kept`; the decoder reads a session's files there in place, through
    maps of its plots' files."""

    path: Path


def _session_name(session: preparation_pb2.PreparedSession) -> str:
    """The name of `session`'s directory among its results' directories, or
    its start: its request's digest, as a solver action names it; raises
    ValueError where it isn't one directory entry's."""
    name = session.digest
    if not name or name in (".", "..") or "/" in name or "\0" in name:
        raise ValueError(f"{name!r} isn't a session's digest")
    return name


@contextmanager
def _owned(
    session: preparation_pb2.PreparedSession, prefix: str = "ledare-session-"
) -> Iterator[_Owned]:
    """Private to the framework (sessions.py): a new, empty directory, named
    by `session`'s request's digest, inside a directory of this process's
    own (`tempfile.mkdtemp`, mode 0700), as Bazel gives a solver action the
    parent of its outputs, for the session that the kernel writes there,
    beside which it writes it first, and that the decoder reads in place;
    removed as the context ends. Its caller writes nothing there but
    through `kernel.execute`, and keeps it as it is until it is decoded.
    The directory's name is the one that the decoded results name their
    session by, so that results of several sessions name their plots
    apart."""
    with tempfile.TemporaryDirectory(prefix=prefix) as temporary:
        directory = Path(temporary) / _session_name(session)
        directory.mkdir()
        yield _Owned(directory)


class Kept:
    """Results' directories that the framework makes and keeps for as long
    as its process lives, of the sessions that it simulates for a type's
    program, which maps their plots in place (program.py's `serve`), so
    that a caller whose results cross into a program's request, as the
    measurement API's test facade's do, gives it them (`results`, a
    directory of each set of models, `harness.run`'s `results`): each
    simulation's session in a directory of its
    own, named apart from every other's (`session`), beside its
    `session.binpb`, as a solver action's results are.

    That the program maps them in place is sound because nothing modifies
    or truncates a file of them while the process lives: the directories
    are this process's own (`tempfile.mkdtemp`, mode 0700), and each
    session is written once, by the kernel, into a directory that no other
    simulation shares, and never again; nothing is reused, so every
    simulation runs, and is held to its read-back where its caller holds
    it, as it did before results named their plots.

    Its limits: it lives until its process exits, and every session that
    it was given stays on disk until then; it is removed as that process
    exits, by it alone (`_removed_by`), so that a hard exit leaves it
    behind, and a child forked of the process that outlives it loses it (a
    child forked before the process had made it makes one of its own,
    `_forked`);
    and what its results name is readable in that process alone, through
    `reader`, or by a program that is given its directories, so that such
    a result can't be saved, or given to a program without them."""

    def __init__(self, prefix: str = "ledare-kept-") -> None:
        root = Path(tempfile.mkdtemp(prefix=prefix))
        atexit.register(_removed_by, os.getpid(), root)
        self.root = root
        self.directories = {name: root / name for name in _PLANNED_SETS}
        for directory in self.directories.values():
            directory.mkdir()

    def results(self) -> list[tuple[str, Path]]:
        """Its directories, each of a set of models, as a program's
        `--results` names them (`harness.run`'s `results`)."""
        return list(self.directories.items())

    def session(
        self,
        session: preparation_pb2.PreparedSession,
        write: Callable[[Path], object],
    ) -> _Owned:
        """A new, empty directory of `session`'s own in the directory of
        its set of models, named by its request's digest and apart from every
        other (`tempfile.mkdtemp`), which `write`, the kernel's `execute`,
        writes the session in, and which nothing writes again; removed
        where `write` raises. Two simulations of one request get two
        directories, each its own result."""
        models = self.directories[_PLANNED_SETS[session.mismatch_models]]
        directory = Path(
            tempfile.mkdtemp(prefix=f"{_session_name(session)}-", dir=models)
        )
        try:
            write(directory)
        except BaseException:
            shutil.rmtree(directory, ignore_errors=True)
            raise
        return _Owned(directory)

    def reader(self) -> _plots.Plots:
        """The plots of its directories for a reader in this process, each
        read of a private copy of its file, as `_plots.Plots` reads but
        where `serve` says that its caller keeps the files."""
        return _plots.Plots(self.results())


# The sets of models of the sessions of the prepared plan, as the ngspice
# simulator names them, by whether a session simulated with the models that
# deal mismatch, as the runner's decoder names the set of a plot of one
# (results.rs, `planned_set`).
_PLANNED_SETS = ("ordinary", "mismatch")

# The process's one `Kept` (`kept_results`), made at its first use.
_kept: list[Kept] = []
_kept_made = threading.Lock()


def kept_results() -> Kept:
    """The process's one `Kept`, which the measurement API's test facade,
    measured.py and Ledare's tests of the library's types simulate into for
    their programs: made at its first use, under a lock, so that two first
    uses at once share one, rather than one of them simulating into
    directories that the other's reader isn't given."""
    with _kept_made:
        if not _kept:
            _kept.append(Kept())
        return _kept[0]


def _forked() -> None:
    """In a child forked of this process, a lock of its own for the first
    use: the one that it inherited may be held, by a thread that was making
    the `Kept` as the process forked and that the child doesn't have, which
    would never release it. The child keeps the `Kept` that its parent had
    made, which the parent alone removes; forked before there was one, it
    makes its own at its first use, which it removes itself."""
    global _kept_made  # noqa: PLW0603
    _kept_made = threading.Lock()


os.register_at_fork(after_in_child=_forked)


def _removed_by(maker: int, root: Path) -> None:
    """Removes `root`, a `Kept`'s, where this is the process `maker` that
    made it, and not one forked of it, whose exit would otherwise remove what
    its maker's programs may still read."""
    if os.getpid() == maker:
        shutil.rmtree(root, ignore_errors=True)


def named(
    session: preparation_pb2.PreparedSession,
    result: _Owned | Path,
    fixture: compile_pb2.Fixture,
    probes: Sequence[str] = (),
) -> protocol_pb2.SimulationResult:
    """The decoded results of the simulation that `session` plans, from the
    solver's result, the session's files in the directory `result`, where the
    kernel wrote them (`kernel.execute`), decoded by the runner's Rust
    decoder using `fixture` and `probes`, each analysis naming its plot
    there, by the name of `result`, its session's, and each series its
    vector, holding no value: for a caller that keeps the files where a
    type's program finds them, as `Kept`'s, its set's directory the
    program's `--results`. Raises `ProtocolError` where the
    result is another request's, lacks an output or expected vector, or
    doesn't decode.

    The decoder maps the plots' files that it reads, which another writer
    mustn't change while it does: a directory that the framework owns
    (`_Owned`) is read in place; of any other, the decoder reads the
    session's protobuf and checks it as in place, then each analysis's plot
    of a private copy of its file, made as the plot is reached, so that no
    file that another writer may change is mapped and what it refuses, and
    in what words, is what it refuses of the directory in place."""
    directory, in_place = _directory(result)
    try:
        raw = _decode.named(
            session.SerializeToString(deterministic=True),
            directory,
            fixture.SerializeToString(deterministic=True),
            list(probes),
            in_place=in_place,
        )
    except ValueError as error:
        raise ProtocolError(str(error)) from None
    return protocol_pb2.SimulationResult.FromString(raw)


@dataclass(frozen=True)
class Held:
    """A simulation's decoded results, each analysis naming its plot, and
    the vectors that they name, held in memory (`_plots.MemoryPlots`), which
    `results_of` and `program.respond` read them through in this process."""

    result: protocol_pb2.SimulationResult
    plots: _plots.MemoryPlots


def held(
    session: preparation_pb2.PreparedSession,
    result: _Owned | Path,
    fixture: compile_pb2.Fixture,
    probes: Sequence[str] = (),
) -> Held:
    """The decoded results of the simulation that `session` plans, as
    `named` decodes them, and the vectors that they name, read of the very
    plot that the decoder opened and found their positions in, once, and
    held in memory, as many as the results name and no more, so that the
    caller may remove the files once this returns: for a caller in the
    type's own process. The files are read in place or of private copies
    as `named` reads them, and refused as it refuses them."""
    directory, in_place = _directory(result)
    try:
        raw, plots = _decode.held(
            session.SerializeToString(deterministic=True),
            directory,
            fixture.SerializeToString(deterministic=True),
            list(probes),
            in_place=in_place,
        )
        memory = _plots.MemoryPlots(plots)
    except ValueError as error:
        raise ProtocolError(str(error)) from None
    return Held(protocol_pb2.SimulationResult.FromString(raw), memory)


def _directory(result: _Owned | Path) -> tuple[Path, bool]:
    """The session's directory of `result`, and whether the framework owns
    it, so that it is read in place."""
    if isinstance(result, _Owned):
        return result.path, True
    return result, False


def probed(
    package: circuit_pb2.Package,
    probe: str,
    pdk: pdk_lib.Pdk | None = None,
) -> Probed:
    """Resolves `probe` inside `package` through the runner's Rust probe
    walk, returning a `Probed`. `pdk` is read no more: a probe inside a
    module of cards resolves among its cards' nets
    (ledare/sim/compile/probed.rs); it stays for its callers until step 6 of
    proposals/pdk_packages.md rewrites the facade."""
    try:
        inside, net, vector = _decode.probed(
            package.SerializeToString(deterministic=True),
            probe,
        )
    except ValueError as error:
        raise ProtocolError(str(error)) from None
    return Probed(tuple(inside), net, vector)


def fixture_view(
    fixture: compile_pb2.Fixture,
    pdk: pdk_lib.Pdk | None = None,
    probes: Sequence[str] = (),
) -> protocol_pb2.FixtureView:
    """Builds the `FixtureView` of `fixture` with every probe path in
    `probes` resolved through the runner's Rust walk; raises `ProtocolError`
    where the fixture is invalid or any probe fails to resolve. `pdk` is read
    no more (`probed`)."""
    try:
        raw = _decode.fixture_view(
            fixture.SerializeToString(deterministic=True),
            list(probes),
        )
    except ValueError as error:
        raise ProtocolError(str(error)) from None
    return protocol_pb2.FixtureView.FromString(raw)
