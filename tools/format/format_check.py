# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""`bazel run //:format.check`: the checks of every formatter and of the SPDX
headers (the multirun `:checks`), and then one line, the output's last, that
says whether they passed, so that a reader need not look for the exit status
in what the tools printed. It exits with the checks' status, as a shell
gives it: 128 + N where the signal N ended them.

Otherwise the checks run as the multirun alone ran: in the wrapper's process
group, so that the terminal's Ctrl-C, Ctrl-Z and `stty tostop`, and
`timeout`'s signals to the whole group, reach them as before. An interrupt,
a termination or a hang-up that reaches the wrapper alone, as a `kill` of
its PID sends it, the wrapper passes on to the multirun, if the multirun is
still running a second after it, as the multirun would have received it as
the command's process; one that reached the whole group the multirun has by
then acted on. The verdict is then INTERRUPTED, after the multirun has
ended. As with the multirun alone, a tool that it had started may outlive
it and print after the verdict."""

import os
import signal
import subprocess
import sys
import time
from collections.abc import Mapping, Sequence
from types import FrameType

from python.runfiles import runfiles

# The status of a run that Ctrl-C stopped, as a shell gives it.
INTERRUPTED = 130

# The signals that the wrapper passes on to the multirun.
FORWARDED = (signal.SIGINT, signal.SIGTERM, signal.SIGHUP)

# How long after a signal the wrapper waits for the multirun to end before
# it passes the signal on, in seconds: a signal to the whole group reaches
# the multirun too, which then ends within this.
GRACE = 1.0

# How often the wrapper looks whether the multirun has ended, in seconds.
_POLL = 0.1


def verdict(status: int, stopped_by: int | None = None) -> str:
    """The last line of the output of checks that exited with `status`, or
    that the signal `stopped_by`, which the wrapper received, stopped."""
    if stopped_by is not None:
        name = signal.Signals(stopped_by).name
        return f"format.check: INTERRUPTED ({name}). It neither passed nor failed."
    if status == 0:
        return "format.check: PASSED. No file needs `bazel run //:format`."
    if status == INTERRUPTED:
        return "format.check: INTERRUPTED. It neither passed nor failed."
    return (
        f"format.check: FAILED (exit status {status}). The output above says "
        "what failed; `bazel run //:format` fixes what it can."
    )


def shell_status(returncode: int) -> int:
    """`returncode`, as `subprocess` gives it, as a shell's exit status:
    128 + N for a process that the signal N ended, which `subprocess`
    gives as -N."""
    return 128 - returncode if returncode < 0 else returncode


def run(command: Sequence[str], env: Mapping[str, str]) -> int:
    """Runs `command`, passing on to it each `FORWARDED` signal that the
    wrapper receives and that `GRACE` after it hasn't ended it, then prints
    its verdict last; returns its status, as a shell gives it, or 128 + N
    where the wrapper received the signal N."""
    # Each signal received, with when.
    received: list[tuple[int, float]] = []

    def record(number: int, _frame: FrameType | None) -> None:
        received.append((number, time.monotonic()))

    previous = {number: signal.signal(number, record) for number in FORWARDED}
    try:
        process = subprocess.Popen(list(command), env=dict(env))
        passed_on = 0
        returncode: int | None = None
        while returncode is None:
            try:
                returncode = process.wait(timeout=_POLL)
            except subprocess.TimeoutExpired:
                while (
                    passed_on < len(received)
                    and time.monotonic() - received[passed_on][1] >= GRACE
                ):
                    process.send_signal(received[passed_on][0])
                    passed_on += 1
    finally:
        for number, handler in previous.items():
            signal.signal(number, handler)
    status = shell_status(returncode)
    stopped_by = received[0][0] if received else None
    if stopped_by is not None:
        status = 128 + stopped_by
    sys.stderr.flush()
    print(verdict(status, stopped_by), flush=True)
    return status


def main(argv: Sequence[str]) -> int:
    """Runs the checks named by the runfile `argv[0]` with the rest of
    `argv`, the files to check where any are given."""
    files = runfiles.Create()
    assert files is not None
    checks = files.Rlocation(argv[0])
    assert checks is not None
    env = dict(os.environ)
    env.update(files.EnvVars())
    return run([checks, *argv[1:]], env)


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
