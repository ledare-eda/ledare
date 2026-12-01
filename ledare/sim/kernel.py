# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The solver kernel's protocol, and `execute`, which runs the kernel for
in-process callers, with ngspice where `ngspice` finds it.

The kernel is a Rust program (ledare/sim/solver), which every solver
action runs alone (ledare/spec/simulation.bzl), so whatever it holds is
in every solver action's key: kernel_closure_test pins that. `execute` runs
the same binary, so that a sweep's results are the pool's to the byte. The
action gives it no deadline; `execute`'s is for in-process callers.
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

_KERNEL = "ledare/sim/solver/kernel"
_NGSPICE = "third_party/ngspice/ngspice"

# The kernel's exit status where ngspice ran past its deadline, and where
# its own I/O failed, not the session (solver/main.rs).
_TIMEOUT = 3
_IO = 4


class SimulationError(RuntimeError):
    """A failed solver invocation or invalid solver output."""


class SimulationTimeout(SimulationError):
    """ngspice ran past its deadline, which a busy machine may make."""


def digest(request: session_pb2.SessionRequest) -> str:
    return hashlib.sha256(request.SerializeToString(deterministic=True)).hexdigest()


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
) -> session_pb2.SessionResult:
    """Simulates `request` with the models in `model_root`: the kernel runs
    `ngspice` in `environment` and the session's directory, its HOME, and,
    given a `timeout` in seconds, kills it past that and raises
    SimulationTimeout; it raises SimulationError where the session fails,
    and OSError where the kernel's own I/O does (a full disk, too many open
    files, no temporary directory), as the Python kernel did, or a signal
    stops the kernel (an interrupted sweep), which say nothing of the
    session, so that session_cache doesn't keep them."""
    with tempfile.TemporaryDirectory(prefix="ledare-kernel-") as temporary:
        directory = Path(temporary)
        given, written = directory / "request.binpb", directory / "result.binpb"
        given.write_bytes(request.SerializeToString(deterministic=True))
        completed = subprocess.run(
            [
                _kernel(),
                f"--request={given}",
                f"--output={written}",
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
            raise SimulationError(
                message or f"the kernel failed with status {completed.returncode}"
            )
        return session_pb2.SessionResult.FromString(written.read_bytes())
