# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Sessions' results for Ledare's tests, whose solve program writes each plot
as an Arrow file (ledare/sim/kernel.py), against ngspice's own raw plots,
which the tests' own reader of them (raw_testing.py) holds:

- `simulated`: a request, in the ngspice simulator's format, simulated by
  ngspice as the solve program runs it (`ran`), its outputs kept as ngspice
  wrote them, and replayed through the solve program by a stand-in for
  ngspice that writes those outputs and prints what ngspice printed
  (`replayed`), so that the session's files that the solve program writes
  are of the very plots that the test reads with raw_testing;
- `plot`: what the reader (waveforms_read) reads of a session's plot, as
  raw_testing gives a plot.

Test-only: no program of Ledare's reads a plot in Python."""

from __future__ import annotations

import shutil
import struct
import subprocess
import tempfile
from collections.abc import Mapping
from dataclasses import dataclass
from pathlib import Path

import numpy as np
import numpy.typing as npt
from python.runfiles import runfiles

from ledare import runfiles as ledare_runfiles
from ledare.sim import kernel, raw_testing, session_pb2
from ledare.toolbox.ngspice import request_pb2

_DUMP = "ledare/sim/waveforms/waveforms_dump"
_FROM_RAW = "ledare/sim/waveforms/waveforms_from_raw"

# The placeholders of a deck for the models' directory and the session's own
# (ledare/toolbox/ngspice/solver/lib.rs, `MODELS` and `OUTPUT`).
MODELS = "@LEDARE_MODELS@"
OUTPUT = "@LEDARE_OUTPUT@"

# Writes the outputs that ngspice wrote, in its working directory, the
# session's, prints what it printed, and exits as it did.
_REPLAY = """#!/bin/sh
for output in "$REPLAY"/outputs/*; do
    if [ -e "$output" ]; then cp "$output" .; fi
done
cat "$REPLAY/stdout"
cat "$REPLAY/stderr" >&2
exit "$(cat "$REPLAY/status")"
"""


def _located(path: str) -> str:
    """The runfile `path` of Ledare's own."""
    files = runfiles.Create()
    found = files.Rlocation(ledare_runfiles.own_path(path)) if files else None
    if found is None or not Path(found).exists():
        raise FileNotFoundError(f"{path} is not in the runfiles")
    return found


def normalized(raw: bytes) -> bytes:
    """A binary raw plot without its lines that differ from run to run, its
    date and its command, as the kernel once kept a plot; text as it is."""
    at = raw.find(b"Binary:\n")
    if at < 0:
        return raw
    lines = [
        line
        for line in raw[:at].splitlines()
        if not line.startswith((b"Date:", b"Command:"))
    ]
    return b"\n".join(lines) + b"\nBinary:\n" + raw[at + len(b"Binary:\n") :]


@dataclass(frozen=True)
class Ran:
    """What ngspice did of a session: each output that it wrote, by its
    name, as it wrote it, what it printed and its exit status."""

    outputs: dict[str, bytes]
    stdout: bytes
    stderr: bytes
    status: int


def plots(request: request_pb2.SessionRequest) -> list[str]:
    """The files of `request`'s plots, as the solve program writes them,
    which the compile program marks (`Output.result`), in their names'
    order."""
    return sorted(
        output.result
        for output in request.outputs
        if output.kind == request_pb2.Output.PLOT
    )


def ran(
    request: request_pb2.SessionRequest,
    model_root: Path,
    *,
    timeout: int = 300,
) -> Ran:
    """`request` simulated by ngspice as the solve program runs it
    (solver/lib.rs, `execute`): its deck with the models' directory and the
    session's own, `.`, in their placeholders' places, its `.spiceinit`, in
    a directory of its own, its HOME, with the runfiles' environment and
    LEDARE_STATUS, by which the solve program has the pinned ngspice state
    each analysis's start and outcome, which its replay binds to the
    request's sequence of analyses."""
    ngspice, environment = kernel.ngspice()
    with tempfile.TemporaryDirectory(prefix="ledare-ran-") as temporary:
        here = Path(temporary)
        deck = request.deck.replace(MODELS, str(Path(model_root).resolve()))
        (here / "deck.cir").write_text(deck.replace(OUTPUT, "."))
        (here / ".spiceinit").write_text(
            "".join(f"{line}\n" for line in request.spiceinit)
        )
        completed = subprocess.run(
            [ngspice, "-b", str(here / "deck.cir")],
            cwd=here,
            env={**environment, "HOME": str(here), "LEDARE_STATUS": "1"},
            capture_output=True,
            check=False,
            timeout=timeout,
        )
        outputs = {
            output.name: (here / output.name).read_bytes()
            for output in request.outputs
            if (here / output.name).is_file()
        }
    return Ran(outputs, completed.stdout, completed.stderr, completed.returncode)


def replayed(
    request: request_pb2.SessionRequest,
    found: Ran,
    directory: Path,
) -> session_pb2.SessionResult:
    """The session's files of `request` written in `directory` by the solve
    program, of what ngspice did, `found`, which a stand-in for ngspice
    replays; raises as `kernel.solve` raises."""
    with tempfile.TemporaryDirectory(prefix="ledare-replay-") as temporary:
        here = Path(temporary)
        (here / "outputs").mkdir()
        for name, data in found.outputs.items():
            (here / "outputs" / name).write_bytes(data)
        (here / "stdout").write_bytes(found.stdout)
        (here / "stderr").write_bytes(found.stderr)
        (here / "status").write_text(str(found.status))
        stand_in = here / "ngspice"
        stand_in.write_text(_REPLAY)
        stand_in.chmod(0o755)
        return kernel.solve(
            request.SerializeToString(deterministic=True),
            plots(request),
            here,
            str(stand_in),
            {"PATH": "/usr/bin:/bin", "REPLAY": str(here)},
            timeout=None,
            directory=directory,
        )


def simulated(
    request: request_pb2.SessionRequest,
    model_root: Path,
    directory: Path,
    *,
    timeout: int = 300,
) -> dict[str, bytes]:
    """Each output of `request` as ngspice wrote it, a plot without its
    lines that differ from run to run (`normalized`), by its name; and the
    session's files in `directory`, the solve program's of those very
    outputs (`replayed`), or what `kernel.solve` raises of them."""
    found = ran(request, model_root, timeout=timeout)
    replayed(request, found, directory)
    return {name: normalized(data) for name, data in found.outputs.items()}


_DOUBLE = struct.Struct("<d")


def _value(bits: str) -> float:
    return float(_DOUBLE.unpack(int(bits, 16).to_bytes(8, "little"))[0])


def plot(path: Path) -> raw_testing.Plot:
    """The plot of the Arrow file at `path` as the reader reads it
    (waveforms_dump), as raw_testing gives a raw file's plot: its name, its
    vectors' names and kinds in their order, and each vector's values, a
    complex plot's complex; and its mark, where it is of an analysis that
    failed (`ledare.waveforms.failed`), which the dump reads as stored."""
    printed = subprocess.run(
        [_located(_DUMP), str(path)],
        check=True,
        capture_output=True,
        text=True,
    ).stdout
    name, complex_, names, kinds = "", False, [], []
    keys: dict[str, str] = {}
    columns: list[list[tuple[float, float]]] = []
    for line in printed.splitlines():
        word, _, rest = line.partition(" ")
        if word == "plot":
            name = rest
        elif word == "key":
            key, _, value = rest.partition(" ")
            keys[key] = value
        elif word == "complex":
            complex_ = rest == "true"
        elif word == "vector":
            _, kind, vector = rest.split(" ", 2)
            names.append(vector)
            kinds.append(kind)
            columns.append([])
        elif word not in ("points", "first", "last"):
            re, im = rest.split(" ")
            columns[-1].append((_value(re), _value(im)))
    in_order: list[npt.NDArray[np.float64] | npt.NDArray[np.complex128]] = []
    for column in columns:
        real = np.array([re for re, _ in column], dtype=np.float64)
        if complex_:
            values = np.empty(len(column), dtype=np.complex128)
            values.real = real
            values.imag = np.array([im for _, im in column], dtype=np.float64)
            in_order.append(values)
        else:
            in_order.append(real)
    vectors = dict(zip(names, in_order, strict=True))
    return raw_testing.Plot(
        name,
        names,
        vectors,
        complex_,
        kinds,
        in_order,
        keys.get("ledare.waveforms.failed"),
    )


def write_session(directory: Path, digest: str, outputs: Mapping[str, bytes]) -> None:
    """A session's directory, which is made, as a solve program writes one,
    of `outputs`, raw plots by their names: its protobuf of `digest`; and
    each `<name>.raw`'s Arrow file, `<name>.arrow`, of its raw plot, its
    vectors by ngspice's names and kinds (waveforms_from_raw), or, where the
    bytes are no one raw plot, the bytes themselves, which a reader refuses:
    for the tests of the readers of a plot that a result names, which give
    their plots by hand. Raises ValueError of an output that isn't a raw
    plot's."""
    directory.mkdir(parents=True, exist_ok=True)
    for name, data in outputs.items():
        if not name.endswith(".raw"):
            raise ValueError(f"{name} isn't a raw plot's output")
        target = directory / f"{name.removesuffix('.raw')}.arrow"
        with tempfile.TemporaryDirectory(prefix="ledare-plot-") as temporary:
            here = Path(temporary)
            (here / "plot.raw").write_bytes(data)
            converted = subprocess.run(
                [_located(_FROM_RAW), str(here / "plot.raw"), str(here / "plot_")],
                capture_output=True,
                check=False,
            )
            written = sorted(here.glob("plot_*.arrow"))
            if converted.returncode == 0 and len(written) == 1:
                shutil.move(written[0], target)
            else:
                target.write_bytes(data)
    (directory / kernel.SESSION).write_bytes(
        session_pb2.SessionResult(request_digest=digest).SerializeToString(
            deterministic=True
        )
    )
