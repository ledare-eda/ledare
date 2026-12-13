# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Standalone Python interface to the runner's Rust fixture-view builder and
probe walk (`ledare/spec/runner/lookup.rs`), used by `data_run.py`,
`measured.py`, the testing facade and tests without pulling the runner into
measurement types' own programs; the directory that the framework owns, in
which sessions.py has a batch compiled and solved and read in place; and
the directories that it keeps for the life of its process, of the sessions
whose results a type's program reads (`Kept`, `kept_results`).

A session's decoded results name each analysis's plot and each series its
vector there, holding no value, as a spec check's extractions do: of files
that a type's program reads, which the caller keeps (`Kept`); or, for a
caller in the type's own process that removes the session's files once they
are decoded, with the vectors that they name read of those files before
then and held in memory, behind the same interface as a program's reader of
files (sessions.py's `simulated`, `_plots.MemoryPlots`).

The reader of a stage's results reads a plot through a map of its file,
which is sound only while no other writer changes the file, a promise that
Python can't make of a path as Rust's `unsafe` does. So the rule is this
module's: the binding that takes a batch's directories
(`_decode.simulation_results`) is private to the framework, and reads each
plot of a private copy of its file but where it is told that the
directories are ones that the framework itself made and owns (`_Owned`,
made by `_owned`, which sessions.py gives the in-process adapter)."""

from __future__ import annotations

import atexit
import os
import shutil
import tempfile
import threading
import weakref
from collections.abc import Callable, Iterator, Sequence
from contextlib import contextmanager
from dataclasses import dataclass
from pathlib import Path

from google.protobuf import symbol_database
from google.protobuf.message import Message

from ledare.circuit import circuit_pb2
from ledare.pdk import pdk as pdk_lib
from ledare.sim.compile import compile_pb2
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
    and owns, which nothing else writes, made only by `_owned`; the decoder
    reads a session's files there in place, through maps of its plots'
    files."""

    path: Path


@contextmanager
def _owned(prefix: str = "ledare-session-") -> Iterator[_Owned]:
    """Private to the framework (sessions.py): a new, empty directory inside
    a directory of this process's own (`tempfile.mkdtemp`, mode 0700), for
    the batch that the in-process adapter compiles and solves there, each
    session written beside its directory first, and that the reader reads in
    place; removed as the context ends. Its caller writes nothing there but
    through `kernel.execute`, and keeps it as it is until it is decoded."""
    with tempfile.TemporaryDirectory(prefix=prefix) as temporary:
        session = Path(temporary) / "session"
        session.mkdir()
        yield _Owned(session)


class Kept:
    """Results' directories that the framework makes and keeps for as long
    as its process lives, of the sessions that it simulates for a type's
    program, which maps their plots in place (program.py's `serve`), so
    that a caller whose results cross into a program's request, as the
    measurement API's test facade's do, gives it them (`results`, a
    directory of each set of models, `harness.run`'s `results`): each
    simulation's session in a directory of its own in its set's, named by
    its request's digest and apart from every other's (`keep`, `session`),
    beside its `session.binpb`, as a solve program's results are.

    That the program maps them in place is sound because nothing modifies
    or truncates a file of them while the process lives: the directories
    are this process's own (`tempfile.mkdtemp`, mode 0700), and each
    session's is moved in whole, once, after its programs wrote it, into a
    directory that no other session shares, and never written again;
    nothing is reused, so every simulation runs, and is held to its
    read-back as it is decoded, as it did before results named their
    plots.

    Its limits: it lives until its process exits, and every session that
    it was given stays on disk until then; it is removed as that process
    exits, by it alone (`_removed_by`), so that a hard exit leaves it
    behind, and a child forked of the process that outlives it loses it (a
    child forked before the process had made it makes one of its own,
    `_forked`);
    and what its results name is readable in that process alone, through
    `reader`, or by a program that is given its directories, so that such
    a result can't be saved, or given to a program without them.

    Across a fork: a child keeps its parent's, and makes a lock of its own
    for it (`_forked`), as the one that it inherited may be held by a thread
    that the child doesn't have; and a set's directory that a process of it
    makes, the parent's or a child's, the other takes as it is rather than
    refusing it, each of their sessions in a directory apart in it."""

    def __init__(self, prefix: str = "ledare-kept-") -> None:
        self.root = Path(tempfile.mkdtemp(prefix=prefix))
        atexit.register(_removed_by, os.getpid(), self.root)
        self.directories: dict[str, Path] = {}
        self._made = threading.Lock()
        _made_kept.add(self)

    def directory(self, name: str) -> Path:
        """The directory of the set of models `name`, made at its first
        use, or taken as it is where another process of it made it, as a
        child forked of this process may have."""
        with self._made:
            found = self.directories.get(name)
            if found is None:
                found = self.root / name
                found.mkdir(exist_ok=True)
                self.directories[name] = found
            return found

    def results(self) -> list[tuple[str, Path]]:
        """Its directories, each of a set of models, as a program's
        `--results` names them (`harness.run`'s `results`)."""
        with self._made:
            return list(self.directories.items())

    def keep(self, results: Sequence[tuple[str, Path]]) -> dict[tuple[str, str], str]:
        """Moves each session's directory of `results`, each a set's
        directory as the in-process adapter leaves it (`kernel.execute`),
        whole, into a new directory of its own in its set's directory here,
        named by the session and apart from every other
        (`tempfile.mkdtemp`); gives each new directory's name by its set and
        its session's, which a plot that names the session names it by.
        Two simulations of one request get two directories, each its own
        result."""
        renamed: dict[tuple[str, str], str] = {}
        for name, directory in results:
            into = self.directory(name)
            for session in sorted(directory.iterdir()):
                own = Path(tempfile.mkdtemp(prefix=f"{session.name}-", dir=into))
                session.replace(own)
                renamed[name, session.name] = own.name
        return renamed

    def session(
        self, name: str, prefix: str, write: Callable[[Path], object]
    ) -> _Owned:
        """A new, empty directory of a session's own in the directory of
        the set of models `name`, named `prefix` and apart from every other
        (`tempfile.mkdtemp`), which `write` writes the session in, and which
        nothing writes again; removed where `write` raises: for a session
        that no solve program writes, as the testing facade's synthetic
        plots."""
        directory = Path(
            tempfile.mkdtemp(prefix=f"{prefix}-", dir=self.directory(name))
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


# The process's one `Kept` (`kept_results`), made at its first use.
_kept: list[Kept] = []
_kept_made = threading.Lock()

# Every `Kept` that this process has made and still holds, whose locks a
# child forked of it makes anew (`_forked`).
_made_kept: weakref.WeakSet[Kept] = weakref.WeakSet()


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
    use, and for each `Kept` that it inherited: the one that it inherited
    may be held, by a thread that was making the `Kept` or one of its
    directories as the process forked and that the child doesn't have,
    which would never release it. The child keeps the `Kept` that its
    parent had made, which the parent alone removes; forked before there
    was one, it makes its own at its first use, which it removes itself."""
    global _kept_made  # noqa: PLW0603
    _kept_made = threading.Lock()
    for kept in list(_made_kept):
        kept._made = threading.Lock()  # noqa: SLF001


os.register_at_fork(after_in_child=_forked)


def _removed_by(maker: int, root: Path) -> None:
    """Removes `root`, a `Kept`'s, where this is the process `maker` that
    made it, and not one forked of it, whose exit would otherwise remove what
    its maker's programs may still read."""
    if os.getpid() == maker:
        shutil.rmtree(root, ignore_errors=True)


def probed(
    package: circuit_pb2.Package,
    probe: str,
    pdk: pdk_lib.Pdk | None = None,
) -> Probed:
    """Resolves `probe` inside `package` through the runner's Rust probe
    walk, returning a `Probed`. `pdk` is read no more: a probe inside a
    module of cards resolves among its cards' nets
    (ledare/sim/compile/probed.rs)."""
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
    where the fixture is invalid or any probe fails to resolve. A probe of a
    diode's terminal is its diffusion's side alone where `pdk` is given, by
    its diode classes, as the runner's planning and the compile program read
    it (ledare/spec/runner/lookup.rs, `fixture_view_of`); either side where
    it isn't."""
    try:
        raw = _decode.fixture_view(
            fixture.SerializeToString(deterministic=True),
            list(probes),
            None
            if pdk is None
            else pdk.descriptor.SerializeToString(deterministic=True),
        )
    except ValueError as error:
        raise ProtocolError(str(error)) from None
    return protocol_pb2.FixtureView.FromString(raw)
