"""Small hermetic solver kernel: instructions and models in, raw data out.

Keep this target independent of circuits, benches, specs and waveform analysis:
changes to their Python code must not invalidate a completed solver action.
A solver action runs this program alone (ic/ledare/spec/simulation.bzl), so
it bounds ngspice's time itself, and whatever it depends on is in every
solver action's key: kernel_closure_test pins that.
"""

from __future__ import annotations

import argparse
import hashlib
import subprocess
import sys
import tempfile
from collections.abc import Mapping, Sequence
from pathlib import Path

from python.runfiles import runfiles

from ic.ledare.sim import session_pb2

MODELS = "@LEDARE_MODELS@"
OUTPUT = "@LEDARE_OUTPUT@"


class SimulationError(RuntimeError):
    """A failed solver invocation or invalid solver output."""


def digest(request: session_pb2.SessionRequest) -> str:
    return hashlib.sha256(request.SerializeToString(deterministic=True)).hexdigest()


def normalize_raw(data: bytes, prefix: str) -> bytes:
    """Validate one binary plot and remove volatile headers, without NumPy."""
    header, separator, payload = data.partition(b"Binary:\n")
    if not separator:
        raise SimulationError("ngspice did not write a binary raw plot")
    lines = header.splitlines()
    fields = {
        key.strip(): value.strip()
        for line in lines
        for key, colon, value in [line.partition(b":")]
        if colon
    }
    try:
        count = int(fields[b"No. Variables"])
        points = int(fields[b"No. Points"])
        name = fields[b"Plotname"].decode("ascii")
    except (KeyError, ValueError, UnicodeError) as error:
        raise SimulationError("invalid raw plot header") from error
    if not name.lower().startswith(prefix) or count < 1 or points < 1:
        raise SimulationError(f"expected {prefix!r}, received {name!r}")
    width = 16 if b"complex" in fields.get(b"Flags", b"") else 8
    if len(payload) != count * points * width:
        raise SimulationError("raw plot has an invalid binary payload length")
    variables = [line for line in lines if line.startswith((b"\t", b" "))]
    if len(variables) != count:
        raise SimulationError("raw plot has an invalid variable count")
    stable = [line for line in lines if not line.startswith((b"Date:", b"Command:"))]
    return b"\n".join(stable) + b"\nBinary:\n" + payload


def _tail(log: str) -> str:
    return "\n".join(log.splitlines()[-40:])


def execute(
    request: session_pb2.SessionRequest,
    model_root: Path,
    ngspice: str,
    environment: Mapping[str, str],
    timeout: int = 300,
) -> session_pb2.SessionResult:
    if not request.outputs:
        raise SimulationError("a simulation must request at least one output")
    names = [output.name for output in request.outputs]
    if len(set(names)) != len(names) or any(Path(name).name != name for name in names):
        raise SimulationError("simulation output names must be unique basenames")
    with tempfile.TemporaryDirectory(prefix="ledare-sim-") as temporary:
        directory = Path(temporary)
        deck = directory / "deck.cir"
        deck.write_text(
            request.deck.replace(MODELS, str(model_root.resolve())).replace(
                OUTPUT, str(directory)
            )
        )
        (directory / ".spiceinit").write_text(
            "".join(f"{line}\n" for line in request.spiceinit)
        )
        # At the deadline, subprocess.run kills the process that it started,
        # which is ngspice itself, as //tools/ngspice's launcher execs it;
        # ngspice stays in the kernel's process group, which Bazel kills when
        # it cancels the action.
        try:
            completed = subprocess.run(
                [ngspice, "-b", str(deck)],
                cwd=directory,
                env={**environment, "HOME": str(directory)},
                capture_output=True,
                text=True,
                check=False,
                timeout=timeout,
            )
        except subprocess.TimeoutExpired as expired:
            # What ngspice wrote before it was killed: bytes, even with text.
            written = b"".join(
                output for output in (expired.stdout, expired.stderr) if output
            )
            raise SimulationError(
                f"ngspice exceeded its {timeout} second timeout:\n"
                + _tail(written.decode(errors="replace"))
            ) from None
        log = _tail(completed.stdout + completed.stderr)
        if completed.returncode:
            raise SimulationError(f"ngspice failed:\n{log}")
        result = session_pb2.SessionResult(request_digest=digest(request))
        for output in request.outputs:
            path = directory / output.name
            if not path.is_file():
                raise SimulationError(f"missing {output.name}:\n{log}")
            try:
                raw = normalize_raw(path.read_bytes(), output.plot_prefix)
            except SimulationError as error:
                raise SimulationError(f"{output.name}: {error}\n{log}") from error
            result.waveforms.add(name=output.name, raw=raw)
        return result


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--request", required=True)
    parser.add_argument("--output", required=True)
    parser.add_argument("--model-root", required=True)
    # Required: it is the solver action's only deadline.
    parser.add_argument("--timeout", type=int, required=True)
    args = parser.parse_args(argv)
    files = runfiles.Create()
    ngspice = files.Rlocation("_main/tools/ngspice/ngspice") if files else None
    if files is None or ngspice is None:
        raise SimulationError("ngspice is not in the runfiles")
    result = execute(
        session_pb2.SessionRequest.FromString(Path(args.request).read_bytes()),
        Path(args.model_root),
        ngspice,
        files.EnvVars(),
        args.timeout,
    )
    Path(args.output).write_bytes(result.SerializeToString(deterministic=True))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
