# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The tests' programs of a layout's checks run as processes, as a block's
test runs them (proposals/done/layout_in_rust.md, step 16i-15d), for Ledare's
tests that ran reading.py's or answers_reading.py's `main` in process: the
program, by its path in the runfiles (`READING`, `ANSWERS`), on a command
line of the test's, its undeclared outputs a directory of the test's; its
exit status and what it printed; and what it raised, as the Python's `main`
raised it, of the last line of its traceback on stderr, `<class>: <words>`
(ledare/signoff/programs.py's `raised`), or of a command line that it
refused, the SystemExit of argparse's status. Any other failure is a
ProgramError of its status, or of the signal that stopped it, and of what it
wrote.

The helper keeps the program's departure from the Python's command line:
the program refuses an argument that isn't UTF-8, where the Python took a
path of any bytes (signoff/reading_tests/program.rs, `command_line`). That
refusal, which the program writes as a usage's, is a ProgramError of its
words and its status, not argparse's SystemExit, so that a test meets it as
the program's. It is the helper's only departure, as it runs in Bazel's
tests alone, whose temporary and output paths are UTF-8."""

from __future__ import annotations

import os
import re
import signal
import subprocess
import sys
from collections.abc import Sequence
from pathlib import Path

from ledare import runfiles as ledare_runfiles
from ledare.signoff import programs

# The tests' program of a layout's checks, and the answers program, whose
# verdicts read the PDK's sign-off answers, by their paths in the runfiles.
READING = ledare_runfiles.own_path("ledare/signoff/reading_tests/reading")
ANSWERS = ledare_runfiles.own_path("ledare/signoff/answers_tests/answers_reading")

# The words of the program's refusal of an argument that isn't UTF-8.
_NOT_UTF_8 = "an argument isn't UTF-8: "


def _usage(name: str) -> re.Pattern[str]:
    """A command line refused as argparse refuses one, of the program named
    `name`, "reading": its usage, `usage: reading ...`, then a line of
    `<prog>: error: <words>`, its name, and its command's where it read
    one, "reading lvs" (tests_program's `command::refused`), to the end."""
    prog = re.escape(name)
    return re.compile(
        rf"usage: {prog} (?s:.*)^({prog}(?: [a-z_]+)?: error: (?s:.*))\Z", re.MULTILINE
    )


def _stopped(status: int) -> str:
    """How a program that ended with `status` ended, of the signal that
    stopped it where it is negative."""
    if status >= 0:
        return f"exited with {status}"
    try:
        return f"was stopped by {signal.Signals(-status).name}"
    except ValueError:
        return f"was stopped by signal {-status}"


def run(
    program: str, argv: Sequence[str], outputs: Path | str | None = None
) -> tuple[int, str]:
    """`program` on `argv`, its undeclared outputs `outputs`, else the
    environment's (`TEST_UNDECLARED_OUTPUTS_DIR`): its exit status,
    0 of a test that passes and 1 of one that fails, and what it printed,
    of bytes that aren't UTF-8 as Python's capture names them. What it
    raised, raised; of a command line that it refused, its words written
    to stderr, and a SystemExit of its status, as argparse exits, but of an
    argument that isn't UTF-8; else a ProgramError of its status and what
    it wrote."""
    environment = dict(os.environ)
    if outputs is not None:
        environment["TEST_UNDECLARED_OUTPUTS_DIR"] = os.fspath(outputs)
    # By its absolute path, so that a relative one isn't looked up on PATH.
    done = subprocess.run(
        [os.path.abspath(programs.located(program)), *argv],
        capture_output=True,
        env=environment,
    )
    said = done.stderr.decode("utf-8", "surrogateescape")
    status = done.returncode
    refused = _usage(os.path.basename(program)).match(said) if status == 2 else None
    if refused is not None:
        error = refused[1].removesuffix("\n")
        if error.partition(": error: ")[2].startswith(_NOT_UTF_8):
            raise programs.ProgramError(error, status)
        sys.stderr.write(said)
        raise SystemExit(2)
    if status == 1 and said:
        raised = programs.raised(said)
        if not isinstance(raised, programs.ProgramError):
            raise raised
    elif status in (0, 1) and not said:
        return status, done.stdout.decode("utf-8", "surrogateescape")
    raise programs.ProgramError(f"{program} {_stopped(status)}:\n{said}", status)
