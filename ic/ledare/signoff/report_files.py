"""The files of the tests of a layout's checks: the reports that their
actions wrote and the files that their arguments name, by their paths in
the runfiles, and where a test writes what it read, for people. Both of
their programs, reading.py and answers_reading.py, use them, and neither
contains the other (decisions/verification.md, "The tests of a layout's
checks whose verdicts read the PDK's sign-off answers have a program of
their own, ...").
"""

from __future__ import annotations

import os
import tempfile
from pathlib import Path
from typing import TypeVar

from google.protobuf import text_format
from google.protobuf.message import Message
from python.runfiles import runfiles

# A check's report.
_Report = TypeVar("_Report", bound=Message)


def runfile(path: str) -> Path:
    """The file at `path`, its path in the runfiles."""
    files = runfiles.Create()
    located = files.Rlocation(path) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{path} is not in the runfiles")
    return Path(located)


def undeclared_outputs() -> Path:
    """Where a test writes its report for people: its undeclared outputs."""
    directory = os.environ.get("TEST_UNDECLARED_OUTPUTS_DIR")
    return Path(directory) if directory else Path(tempfile.mkdtemp())


def write_report(report: Message, path: Path) -> None:
    """Writes `report` to `path` as textproto, saying where."""
    path.write_text(text_format.MessageToString(report))
    print(f"Report: {path}")


def read_report(message: type[_Report], rlocation: str) -> _Report:
    """The report of a check's action at `rlocation`, which must be one: an
    action that writes a report writes it whole, so an empty one is a bug,
    which no test may read as a pass."""
    report = message.FromString(runfile(rlocation).read_bytes())
    if not getattr(report, "cell"):
        raise ValueError(f"{rlocation} is no {message.__name__}: it names no cell")
    return report
