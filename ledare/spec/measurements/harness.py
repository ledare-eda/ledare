# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Runs a measurement type's program on requests, without the runner.

A test that depends on a type's program (`data`) runs it on requests that
it makes, as the runner will: `run(program(path), requests)` gives the
responses, with `path` supplied by Bazel's `$(rlocationpath)`. On a file of
requests, binary (`.binpb`) or text (`.txtpb`), it prints them:

    bazel run //ledare/spec/measurements:harness -- \
        --program=<path> --requests=<file>
"""

from __future__ import annotations

import argparse
import os
import subprocess
import sys
import tempfile
from collections.abc import Sequence
from pathlib import Path

from google.protobuf import text_format
from python.runfiles import runfiles

from ledare.spec.measurements import protocol_pb2


def program(path: str) -> Path:
    """The type's program at `path` in the runfiles. Raises
    FileNotFoundError where it isn't there."""
    files = runfiles.Create()
    located = files.Rlocation(path) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{path} is not in the runfiles; depend on it")
    return Path(located)


def run(
    program: Path,
    requests: protocol_pb2.Requests,
    *,
    timeout: int = 600,
    results: Sequence[Path] = (),
    mismatch_results: Sequence[Path] = (),
) -> protocol_pb2.Responses:
    """The responses that the type's program `program` writes to
    `requests`, whose analysis results that name their plots it finds in
    `results` and `mismatch_results`, the results' directories of the
    sessions with the PDK's models and with the models that deal mismatch,
    which nothing may change while it runs (program.py, `serve`); raises
    RuntimeError where it fails, with what it printed."""
    files = runfiles.Create()
    environment = {**os.environ, **(files.EnvVars() if files is not None else {})}
    with tempfile.TemporaryDirectory(prefix="ledare-measurement-") as temporary:
        given = Path(temporary) / "requests.binpb"
        taken = Path(temporary) / "responses.binpb"
        given.write_bytes(requests.SerializeToString(deterministic=True))
        completed = subprocess.run(
            [
                str(program),
                f"--requests={given}",
                f"--responses={taken}",
                *(f"--results={directory}" for directory in results),
                *(f"--mismatch-results={directory}" for directory in mismatch_results),
            ],
            capture_output=True,
            env=environment,
            timeout=timeout,
            check=False,
        )
        if completed.returncode != 0:
            raise RuntimeError(
                f"{program.name} exited with {completed.returncode}: "
                + completed.stderr.decode(errors="replace").strip()
            )
        return protocol_pb2.Responses.FromString(taken.read_bytes())


def main(argv: Sequence[str]) -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--program", type=Path, required=True)
    parser.add_argument("--requests", type=Path, required=True)
    arguments = parser.parse_args(argv)
    path: Path = arguments.requests
    if path.suffix == ".txtpb":
        requests = text_format.Parse(path.read_text(), protocol_pb2.Requests())
    else:
        requests = protocol_pb2.Requests.FromString(path.read_bytes())
    print(text_format.MessageToString(run(arguments.program, requests)), end="")


if __name__ == "__main__":
    main(sys.argv[1:])
