# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A PDK's simulator run in process, through the driver of its two programs
in Rust (ledare/sim/driver.rs; proposals/done/pdk_packages.md, "In-process
callers"), which the framework's decode extension binds: `execute` compiles a
batch of simulations with the PDK's compile program and solves each of its
sessions' requests with the PDK's solve program, each a process, as a pool's
round runs them (ledare/spec/simulation.bzl, `LedareCompile` and the solver
actions), with ngspice where `ngspice` finds it. This module names what the
in-process callers import, and finds what the runfiles carry.

The PDK's manifest names both programs, the compile program's own files and
the directory of each set of models (`PdkManifest.compile_program`,
`compile_files`, `solve_program` and `model_sets`), which a caller's runfiles
carry where it depends on the PDK's simulator, as each PDK's library does
(`//pdks/<pdk>:<pdk>_library`). So what an in-process caller simulates, a
block's bench test or characterization script (through data_run) and
Ledare's tests, is the pool's to the byte where the simulations, the models
and ngspice are the same. A pool's solver action gives the solve program no
deadline; `execute`'s is for in-process callers.

`execute` leaves its batch in the directory that its caller gives: the
stage's simulations (`simulations.binpb`), the compile program's index of
them (`compiled.binpb`), and each session's result in its set's directory,
`<set>/<session>/`, its protobuf, `session.binpb` (`SESSION`), and each
plot's Arrow file, which the runner's reader reads through the index
(ledare/spec/measurements/framework/decode_extension.rs,
`simulation_results`); no Python reads a plot.

Its failures keep their classes, by the programs' exit statuses, which the
driver maps (`sim_driver::classified`): a simulation that doesn't compile,
the compile program's 1, and a session that fails, the solve program's 1,
raise SimulationError; a deadline passed, the solve program's 3,
SimulationTimeout; either's 2, its caller's mistake, refused before it
simulates, ValueError; and either's 4, a signal that stops it, or a status
that it doesn't define, the compile program's 3 among them, OSError, the
machine's, which says nothing of the simulations, so that session_cache
doesn't keep it. The two classes are this module's, which it gives the
driver at each call.
"""

from __future__ import annotations

import functools
import hashlib
import tempfile
from collections.abc import Mapping, Sequence
from dataclasses import dataclass
from pathlib import Path
from typing import Protocol

from python.runfiles import runfiles

from ledare import runfiles as ledare_runfiles
from ledare.pdk import pdk as pdk_lib
from ledare.sim import session_pb2
from ledare.spec.measurements.framework import _decode

_KERNEL = "ledare/toolbox/ngspice/solver/kernel"
_NGSPICE = "third_party/ngspice/ngspice"

# The file of a session's protobuf in its directory (solver/lib.rs and
# driver.rs, `SESSION`).
SESSION = "session.binpb"


class SimulationError(RuntimeError):
    """A simulation that doesn't compile, a session that fails, or invalid
    solver output."""


class SimulationTimeout(SimulationError):
    """ngspice ran past its deadline, which a busy machine may make."""


# What the driver raises of a program's 1 and of the solve program's 3.
_CLASSES = (SimulationError, SimulationTimeout)


def digest(request: bytes) -> str:
    """The SHA-256 of a request's bytes, which names its session."""
    return hashlib.sha256(request).hexdigest()


def files(plots: Sequence[str], directory: Path) -> list[Path]:
    """The files of a session in `directory`, as the solve program writes
    them: its protobuf, and each of `plots`, the session's plots' files, in
    their order."""
    return [directory / SESSION] + [directory / plot for plot in plots]


@functools.cache
def _kernel() -> str:
    found = runfiles.Create()
    key = ledare_runfiles.own_path(_KERNEL)
    path = found.Rlocation(key) if found is not None else None
    if path is None or not Path(path).exists():
        raise SimulationError(
            f"the solve program ({key}) is not in the runfiles; depend on "
            "//ledare/sim:kernel_lib"
        )
    return path


def ngspice() -> tuple[str, dict[str, str]]:
    """ngspice in the runfiles, and the runfiles' environment, which an
    in-process caller gives `execute` to run it with: its program carries
    //third_party/ngspice. Raises SimulationError where it isn't there."""
    found = runfiles.Create()
    path = (
        found.Rlocation(ledare_runfiles.own_path(_NGSPICE))
        if found is not None
        else None
    )
    if found is None or path is None or not Path(path).exists():
        raise SimulationError(
            "ngspice is not in the runfiles; depend on //third_party/ngspice"
        )
    return path, found.EnvVars()


def solve(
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
    """Solves `request`, a session's request in the simulator's format, with
    the models in `model_root` into `directory`, its caller's, writing its
    protobuf and each of `plots`, its plots' files (`files`). `directory`
    is a fresh one of each session, absent or an empty directory, which the
    solve program replaces with the session's directory, which it writes
    beside it and renames, so that `directory` holds one run's whole session,
    or is left as it was where the session fails; any other is refused, a
    ValueError, before ngspice runs. It runs `program`, the PDK's solve
    program (`Simulator.solve`), or Ledare's ngspice solve program where it
    is None, with `ngspice` in `environment` and, given a `timeout` in
    seconds, kills ngspice past that and raises SimulationTimeout; it raises
    SimulationError where the session fails, and OSError where the program's
    own I/O does or a signal stops it. The request is written in a directory
    of its own in `tempfile.gettempdir()`, as Python's `tempfile` would make
    it. Returns the session's protobuf (`sim_driver::solve_request`)."""
    return session_pb2.SessionResult.FromString(
        _decode.solve(
            request,
            list(plots),
            model_root,
            ngspice,
            environment,
            timeout,
            directory,
            program or _kernel(),
            tempfile.gettempdir(),
            _CLASSES,
        )
    )


# The driver's own solve, which `execute` runs in Rust rather than calling.
_SOLVE = solve


class Solve(Protocol):
    """How a session is solved into the directory that its caller gives:
    `solve`, or `session_cache.solve`, which shares a session's result
    within a test's run, as Ledare's tests of Monte Carlo samples and of the
    PDKs' conformance share theirs."""

    def __call__(
        self,
        request: bytes,
        plots: Sequence[str],
        model_root: Path,
        ngspice: str,
        environment: Mapping[str, str],
        *,
        timeout: int | None,
        directory: Path,
        program: str | None = None,
    ) -> session_pb2.SessionResult: ...


@dataclass(frozen=True)
class Simulator:
    """A PDK's simulator, as its manifest names it: its compile program and
    the arguments that give it the PDK's descriptor and its own files, in
    the order of its compile action; its solve program; and each set of
    models, by its name, with its directory, in the simulator's order."""

    compile: str
    arguments: tuple[str, ...]
    solve: str
    sets: tuple[tuple[str, Path], ...]


def simulator(pdk: pdk_lib.Pdk) -> Simulator:
    """`pdk`'s simulator, from its manifest, each file found where the
    manifest's paths say. Raises SimulationError where the PDK names no
    simulator, and FileNotFoundError where a file isn't there."""
    manifest = pdk_lib.manifest_of(pdk)
    if not manifest.compile_program or not manifest.solve_program:
        raise SimulationError(f"{manifest.name} names no simulator")
    descriptor = pdk_lib.resolve(pdk, manifest.descriptor, "descriptor")
    return Simulator(
        compile=str(pdk_lib.resolve(pdk, manifest.compile_program, "compile_program")),
        arguments=(
            f"--descriptor={descriptor}",
            *(
                f"{given.flag}={pdk_lib.resolve(pdk, given.path, given.flag)}"
                for given in manifest.compile_files
            ),
        ),
        solve=str(pdk_lib.resolve(pdk, manifest.solve_program, "solve_program")),
        sets=tuple(
            (found.name, pdk_lib.model_set(pdk, found.name))
            for found in manifest.model_sets
        ),
    )


@dataclass(frozen=True)
class Compiled:
    """A batch compiled, and solved where `execute` made it: its file of
    simulations, the compile program's index of them, each set's directory
    of sessions, by the set's name, in the simulator's order, as the
    runner's reader takes them, and each set's directory of its sessions'
    requests, `<session>.binpb` each, in the simulator's format, as a test
    reads what the compile program made (`request`)."""

    simulations: Path
    index: Path
    results: tuple[tuple[str, Path], ...]
    requests: tuple[tuple[str, Path], ...]

    def request(self, set_name: str, session: str) -> bytes:
        """The request of the session `session` of the set `set_name`, in
        the simulator's format. Raises KeyError of a set that the batch has
        no directory of, and OSError where the request isn't there."""
        return dict(self.requests)[set_name].joinpath(f"{session}.binpb").read_bytes()


def _listed(
    found: tuple[
        Path,
        Path,
        list[tuple[str, Path]],
        list[tuple[str, Path]],
        dict[str, list[tuple[str, list[str]]]],
    ],
) -> tuple[Compiled, dict[str, list[tuple[str, list[str]]]]]:
    """The batch that the driver gives, and each set's sessions."""
    simulations, index, results, requests, sessions = found
    return Compiled(simulations, index, tuple(results), tuple(requests)), sessions


def compile_batch(
    simulations: bytes, given: Simulator, directory: Path
) -> tuple[Compiled, dict[str, list[tuple[str, list[str]]]]]:
    """Compiles `simulations`, a `StageSimulations`' bytes, as a pool's
    first stage, with `given`'s compile program, into `directory`, an empty
    directory of the caller's: the batch (`Compiled`), each set's directory
    of sessions not yet made, and each set's sessions, by the set's name,
    each its name and its plots' files, in their names' order
    (`sim_driver::compile`). Raises SimulationError, in the compile
    program's words, where a simulation doesn't compile."""
    return _listed(
        _decode.compile_batch(
            simulations,
            given.compile,
            list(given.arguments),
            given.solve,
            list(given.sets),
            directory,
            _CLASSES,
        )
    )


def execute(
    simulations: bytes,
    pdk: pdk_lib.Pdk,
    ngspice: str,
    environment: Mapping[str, str],
    *,
    timeout: int | None,
    directory: Path,
    solve: Solve = solve,
) -> Compiled:
    """Compiles `simulations`, a `StageSimulations`' bytes, with `pdk`'s
    compile program once (`compile_batch`), and solves each of its sessions'
    requests with its solve program on its set's models (`solve`, which the
    driver runs itself, each session's protobuf read and decoded as `solve`
    reads and decodes it, or the `Solve` given, which it calls), each within
    `timeout` seconds, into `directory`, its caller's, an empty directory,
    which it keeps until it has read what it needs of the sessions' files,
    and which nothing else writes (`sim_driver::execute`). Raises as
    `compile_batch` and `solve` do; a failure leaves the sessions solved
    before it."""
    given = simulator(pdk)
    compiled, _ = _listed(
        _decode.execute(
            simulations,
            given.compile,
            list(given.arguments),
            given.solve,
            list(given.sets),
            ngspice,
            environment,
            timeout,
            directory,
            None if solve is _SOLVE else solve,
            session_pb2.SessionResult.FromString,
            _CLASSES,
        )
    )
    return compiled
