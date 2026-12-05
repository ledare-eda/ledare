# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The solver kernel's protocol, and `execute`, which runs the kernel for
in-process callers, with ngspice where `ngspice` finds it.

The kernel is a Rust program, the ngspice simulator's solve program
(ledare/toolbox/ngspice/solver), which every solver action runs alone
(ledare/spec/simulation.bzl), so whatever it holds is in every solver
action's key: kernel_closure_test pins that. `execute` runs
the same binary, so that what its in-process callers simulate, a block's
bench test or characterization script (through data_run) and Ledare's
tests, is the pool's to the byte where the request, the models that it is
simulated with (the PDK's, or the copy that deals mismatch by device, which
the kernel is given apart from the request) and ngspice are the same. Where
the merge tool made one session of several requests, it prefixed the
members' outputs, and so the request differs, and with it the digest in the
session's protobuf, from that of a member simulated alone. A sweep's variant
simulates through its pool. The action gives it no deadline; `execute`'s is
for in-process callers.

A session's result is a directory: its protobuf, `session.binpb`
(`SESSION`), of the request's digest and its text outputs, and each plot's
Arrow file, its output's name with `.raw` replaced by `.arrow`
(`plot_file`), which the runner's decoder reads (ledare/spec/measurements/
framework/decode.py); no Python reads a plot.
"""

from __future__ import annotations

import functools
import hashlib
import signal
import subprocess
import tempfile
from collections.abc import Mapping
from pathlib import Path

from python.runfiles import runfiles

from ledare import runfiles as ledare_runfiles
from ledare.sim import session_pb2

MODELS = "@LEDARE_MODELS@"
OUTPUT = "@LEDARE_OUTPUT@"

_KERNEL = "ledare/toolbox/ngspice/solver/kernel"
_NGSPICE = "third_party/ngspice/ngspice"

# The kernel's exit status where its command line is wrong, as files to
# write that aren't the request's or a session's directory that isn't absent
# or empty, the caller's mistake; where ngspice ran past its deadline; and
# where its own I/O failed, not the session (solver/main.rs).
_USAGE = 2
_TIMEOUT = 3
_IO = 4

# The file of a session's protobuf in its directory (solver/lib.rs,
# `SESSION`).
SESSION = "session.binpb"


class SimulationError(RuntimeError):
    """A failed solver invocation or invalid solver output."""


class SimulationTimeout(SimulationError):
    """ngspice ran past its deadline, which a busy machine may make."""


def digest(request: session_pb2.SessionRequest) -> str:
    return hashlib.sha256(request.SerializeToString(deterministic=True)).hexdigest()


def plot_file(name: str) -> str:
    """The name of the file of the plot output `name` in its session's
    directory, `name` with `.raw` replaced by `.arrow` (solver/lib.rs,
    `plot_file`); raises SimulationError of a name that doesn't end with
    `.raw`, which no plot output's does."""
    if not name.endswith(".raw"):
        raise SimulationError(f"{name} is a plot, whose output's name ends with .raw")
    return name.removesuffix(".raw") + ".arrow"


def files(request: session_pb2.SessionRequest, directory: Path) -> list[Path]:
    """The files of `request`'s session in `directory`, as the kernel writes
    them: its protobuf, and each plot output's Arrow file, in the request's
    order."""
    return [directory / SESSION] + [
        directory / plot_file(output.name)
        for output in request.outputs
        if not output.text
    ]


@functools.cache
def _kernel() -> str:
    files = runfiles.Create()
    key = ledare_runfiles.own_path(_KERNEL)
    path = files.Rlocation(key) if files is not None else None
    if path is None or not Path(path).exists():
        raise SimulationError(
            f"the kernel ({key}) is not in the runfiles; depend on "
            "//ledare/sim:kernel_lib"
        )
    return path


def ngspice() -> tuple[str, dict[str, str]]:
    """ngspice in the runfiles, and the runfiles' environment, which an
    in-process caller gives `execute` to run it with: its program carries
    //third_party/ngspice. Raises SimulationError where it isn't there."""
    files = runfiles.Create()
    path = (
        files.Rlocation(ledare_runfiles.own_path(_NGSPICE))
        if files is not None
        else None
    )
    if files is None or path is None or not Path(path).exists():
        raise SimulationError(
            "ngspice is not in the runfiles; depend on //third_party/ngspice"
        )
    return path, files.EnvVars()


def _signal(number: int) -> str:
    """The signal's name, or its number where it has none."""
    try:
        return signal.Signals(number).name
    except ValueError:
        return f"signal {number}"


def execute(
    request: session_pb2.SessionRequest,
    model_root: Path,
    ngspice: str,
    environment: Mapping[str, str],
    *,
    timeout: int | None,
    directory: Path,
) -> session_pb2.SessionResult:
    """Simulates `request` with the models in `model_root` into
    `directory`, its caller's, which it keeps until it has read what it
    needs of the session's files (`files`), and which nothing else writes:
    a fresh one of each execution, absent or an empty directory, which the
    kernel replaces with the session's directory, which it writes beside it
    and renames, so that `directory` holds one run's whole session, or is
    left as it was where the session fails; any other is refused, a
    ValueError, before ngspice runs. It runs
    `ngspice` in `environment` and a directory of the session's own, its
    HOME, which it removes as it returns, and, given a `timeout` in seconds,
    kills it past that and raises SimulationTimeout; it raises
    SimulationError where the session fails, which leaves none of its files,
    and OSError where the kernel's own I/O does (a full disk, too many open
    files, no temporary directory), as the Python kernel did, or a signal
    stops the kernel (an interrupted test or script), which say nothing of the
    session, so that session_cache doesn't keep them. Returns the session's
    protobuf: its digest and its text outputs."""
    written = files(request, directory)
    with tempfile.TemporaryDirectory(prefix="ledare-kernel-") as temporary:
        given = Path(temporary) / "request.binpb"
        given.write_bytes(request.SerializeToString(deterministic=True))
        completed = subprocess.run(
            [
                _kernel(),
                f"--request={given}",
                f"--output={written[0]}",
                *(f"--plot={plot}" for plot in written[1:]),
                f"--model-root={model_root}",
                f"--ngspice={ngspice}",
                *(f"--env={name}={value}" for name, value in environment.items()),
                *([f"--timeout-s={timeout}"] if timeout is not None else []),
            ],
            capture_output=True,
            check=False,
        )
    if completed.returncode < 0:
        raise OSError(f"the kernel was stopped by {_signal(-completed.returncode)}")
    if completed.returncode:
        message = completed.stderr.decode(errors="replace").removesuffix("\n")
        if completed.returncode == _TIMEOUT:
            raise SimulationTimeout(message)
        if completed.returncode == _IO:
            raise OSError(message)
        if completed.returncode == _USAGE:
            raise ValueError(message)
        raise SimulationError(
            message or f"the kernel failed with status {completed.returncode}"
        )
    return session_pb2.SessionResult.FromString(written[0].read_bytes())
