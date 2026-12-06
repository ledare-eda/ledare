# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A PDK's simulator run in process, a thin adapter over its two programs
(proposals/pdk_packages.md, "In-process callers"): `execute` compiles a
batch of simulations with the PDK's compile program and solves each of its
sessions' requests with the PDK's solve program, each a process, as a pool's
round runs them (ledare/spec/simulation.bzl, `LedareCompile` and the solver
actions), with ngspice where `ngspice` finds it.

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

Its failures keep their classes, by the programs' exit statuses: a
simulation that doesn't compile, the compile program's 1, and a session
that fails, the solve program's 1, raise SimulationError; a deadline
passed, the solve program's 3, SimulationTimeout; either's 2, its caller's
mistake, refused before it simulates, ValueError; and either's 4, or a
signal that stops it, OSError, the machine's, which says nothing of the
simulations, so that session_cache doesn't keep it.
"""

from __future__ import annotations

import functools
import hashlib
import signal
import subprocess
import tempfile
from collections.abc import Mapping, Sequence
from dataclasses import dataclass
from pathlib import Path
from typing import Protocol

from python.runfiles import runfiles

from ledare import runfiles as ledare_runfiles
from ledare.pdk import pdk as pdk_lib
from ledare.sim import session_pb2

_KERNEL = "ledare/toolbox/ngspice/solver/kernel"
_NGSPICE = "third_party/ngspice/ngspice"

# The programs' exit statuses where a simulation doesn't compile or a
# session fails; where their command line is wrong, the caller's mistake;
# where ngspice ran past its deadline (the solve program's alone); and where
# their own I/O failed, not the simulations (proposals/pdk_packages.md, "The
# compile program's batch interface" and "The solver's contract").
_FAILED = 1
_USAGE = 2
_TIMEOUT = 3
_IO = 4

# The file of a session's protobuf in its directory (solver/lib.rs,
# `SESSION`).
SESSION = "session.binpb"

# The batch's files in its directory, beside each set's directory of
# sessions, whose names, lower-case letters and digits, none of these is.
SIMULATIONS = "simulations.binpb"
COMPILED = "compiled.binpb"
_STATE = "_state.binpb"
_REQUESTS = "_requests"
_PLOTS = "_plots"


class SimulationError(RuntimeError):
    """A simulation that doesn't compile, a session that fails, or invalid
    solver output."""


class SimulationTimeout(SimulationError):
    """ngspice ran past its deadline, which a busy machine may make."""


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


def _signal(number: int) -> str:
    """The signal's name, or its number where it has none."""
    try:
        return signal.Signals(number).name
    except ValueError:
        return f"signal {number}"


def _ran(command: Sequence[str], what: str, *, deadline: bool = False) -> None:
    """Runs `command`, the program `what`, mapping its exit status to its
    class (proposals/pdk_packages.md, "In-process callers"): 1
    SimulationError, a simulation that doesn't compile or a session that
    fails; 2 ValueError, its caller's mistake; 3 SimulationTimeout of a
    program that defines it, one given a `deadline`, the solve program; 4
    or a signal OSError, the machine's; and any other status, which neither
    program defines, the compile program's 3 among them, OSError too, as a
    program that doesn't keep its contract; each in the program's words."""
    completed = subprocess.run(list(command), capture_output=True, check=False)
    if completed.returncode < 0:
        raise OSError(f"{what} was stopped by {_signal(-completed.returncode)}")
    if completed.returncode:
        message = completed.stderr.decode(errors="replace").removesuffix("\n")
        if completed.returncode == _FAILED:
            raise SimulationError(
                message or f"{what} failed with status {completed.returncode}"
            )
        if completed.returncode == _USAGE:
            raise ValueError(message)
        if completed.returncode == _TIMEOUT and deadline:
            raise SimulationTimeout(message)
        if completed.returncode == _IO:
            raise OSError(message)
        raise OSError(
            f"{what} exited with status {completed.returncode}, which it doesn't "
            f"define: {message}"
        )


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
    own I/O does or a signal stops it. Returns the session's protobuf."""
    written = files(plots, directory)
    with tempfile.TemporaryDirectory(prefix="ledare-solve-") as temporary:
        given = Path(temporary) / "request.binpb"
        given.write_bytes(request)
        _ran(
            [
                program or _kernel(),
                f"--request={given}",
                f"--output={written[0]}",
                *(f"--plot={plot}" for plot in written[1:]),
                f"--model-root={model_root}",
                f"--ngspice={ngspice}",
                *(f"--env={name}={value}" for name, value in environment.items()),
                *([f"--timeout-s={timeout}"] if timeout is not None else []),
            ],
            "the solve program",
            deadline=True,
        )
    return session_pb2.SessionResult.FromString(written[0].read_bytes())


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


def compile_batch(
    simulations: bytes, given: Simulator, directory: Path
) -> tuple[Compiled, dict[str, list[tuple[str, list[str]]]]]:
    """Compiles `simulations`, a `StageSimulations`' bytes, as a pool's
    first stage, with `given`'s compile program, into `directory`, an empty
    directory of the caller's: the batch (`Compiled`), each set's directory
    of sessions not yet made, and each set's sessions, by the set's name,
    each its name and its plots' files, in their names' order. Raises
    SimulationError, in the compile program's words, where a simulation
    doesn't compile."""
    path = directory / SIMULATIONS
    path.write_bytes(simulations)
    requests = directory / _REQUESTS
    plots = directory / _PLOTS
    _ran(
        [
            given.compile,
            *given.arguments,
            f"--simulations={path}",
            "--stage=0",
            f"--compiled={directory / COMPILED}",
            f"--next-state={directory / _STATE}",
            *(f"--requests={name}={requests / name}" for name, _ in given.sets),
            f"--plots={plots}",
        ],
        "the compile program",
    )
    sessions: dict[str, list[tuple[str, list[str]]]] = {}
    for name, _ in given.sets:
        found = sorted(requests.joinpath(name).glob("*.binpb"))
        sessions[name] = [
            (
                request.stem,
                sorted(
                    marker.name for marker in plots.joinpath(request.stem).glob("*")
                ),
            )
            for request in found
        ]
    return (
        Compiled(
            simulations=path,
            index=directory / COMPILED,
            results=tuple((name, directory / name) for name, _ in given.sets),
            requests=tuple((name, requests / name) for name, _ in given.sets),
        ),
        sessions,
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
    requests with its solve program on its set's models (`solve`, or the
    `Solve` given), each within `timeout` seconds, into `directory`, its
    caller's, an empty directory, which it keeps until it has read what it
    needs of the sessions' files, and which nothing else writes. Raises as
    `compile_batch` and `solve` do; a failure leaves the sessions solved before
    it."""
    given = simulator(pdk)
    compiled, sessions = compile_batch(simulations, given, directory)
    for name, model_root in given.sets:
        results = directory / name
        results.mkdir()
        for session, plots in sessions[name]:
            solve(
                compiled.request(name, session),
                plots,
                model_root,
                ngspice,
                environment,
                timeout=timeout,
                directory=results / session,
                program=given.solve,
            )
    return compiled
