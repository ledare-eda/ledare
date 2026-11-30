# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""That the kernel writes, for sessions that take every branch of its
validation and normalization, the bytes that the Python kernel that it
replaced wrote, and fails where the Python failed, with its messages and
the exit status that says which failure it was. A stand-in for ngspice
writes each case's plots and log. The digests and messages are what the
Python kernel wrote and said for these cases: the commit that added the
Rust kernel ran this test on both, comparing them. A change that means to
write other bytes updates them, and reruns every simulation. Beside them,
what the Python kernel had none of: a text output, the session's directory
as `.` in the deck, and the refusal of a session whose ngspice printed an
error."""

from __future__ import annotations

import hashlib
import os
import struct
import subprocess
import tempfile
import time
import unittest
from collections.abc import Mapping
from dataclasses import dataclass, field
from pathlib import Path

from python.runfiles import runfiles

from ledare.sim import kernel, session_pb2

# Writes the case's plots in its working directory, the session's, and its
# log, and exits with the case's status.
_NGSPICE = """#!/bin/sh
for plot in "$CASE"/plots/*; do
    if [ -e "$plot" ]; then cp "$plot" .; fi
done
cat "$CASE/stdout"
cat "$CASE/stderr" >&2
exit "$(cat "$CASE/status")"
"""

# As `_NGSPICE`, after it keeps the deck that it was given, as the kernel
# wrote it, in the case's directory.
_KEEPING = """#!/bin/sh
cp "$2" "$CASE/deck"
for plot in "$CASE"/plots/*; do
    if [ -e "$plot" ]; then cp "$plot" .; fi
done
cat "$CASE/stdout"
cat "$CASE/stderr" >&2
exit "$(cat "$CASE/status")"
"""

# A read-back of ngspice's instances, as a text output holds one.
_SHOWN = (
    b"     device m.xdut.x0.m0\n      model nfet_03v3.9\n"
    b"     delvto -0.018635401198551532\n      mulu0 1.0579297627554511\n"
)

# Writes its output, then a line to $REACHED, then execs its sleep, as
# //third_party/ngspice's launcher execs ngspice.
_SLEEPING = (
    '#!/bin/sh\necho started\necho "and more" >&2\necho reached > "$REACHED"\n'
    "exec sleep 60\n"
)

# Starts a process that holds ngspice's pipes, as a deck's `shell` command
# may: a sleep of 60 s, which a subshell that doesn't hold them kills as
# soon as $RELEASE is gone.
_HOLDER = (
    "(sleep 60 & exec >/dev/null 2>&1; i=0\n"
    'while [ -e "$RELEASE" ] && [ "$i" -lt 600 ]; do sleep 0.1; i=$((i + 1)); done\n'
    "kill $!) &\n"
)

# Write their output, start the holder, and write its pid to $HELD; then
# sleep until killed at the deadline, as the stand-in above, or exit.
_HOLDING = {
    "killed": f'#!/bin/sh\necho started\n{_HOLDER}echo "$!" > "$HELD"\nexec sleep 60\n',
    "exited": f'#!/bin/sh\necho done\n{_HOLDER}echo "$!" > "$HELD"\nexit 0\n',
}

# The deadlines, in seconds, that a test of the deadline gives in turn,
# until its stand-in has written its marker ($REACHED, $HELD) in the first
# half of one: a loaded machine may not run the stand-in that far by a
# second. The last leaves the test well within its timeout (BUILD.bazel).
_DEADLINES = (1, 2, 4, 8, 16)


def _in_time(marker: Path, started: int, deadline: int) -> bool:
    """Whether the stand-in wrote `marker`, a line, in the first half of its
    `deadline`, which began after `started` (`time.time_ns`). What it wrote
    before then the kernel has read by its deadline: it had the other half
    to read it."""
    try:
        text, written = marker.read_text(), marker.stat().st_mtime_ns
    except FileNotFoundError:
        return False
    return text.endswith("\n") and written - started < deadline * 500_000_000


def _plot(
    name: bytes = b"Operating Point",
    flags: bytes = b"real",
    variables: int = 1,
    points: int = 1,
    *,
    listed: int | None = None,
    header: bytes = b"",
    newline: bytes = b"\n",
    payload: bytes | None = None,
) -> bytes:
    """A binary raw plot, as ngspice writes one, with its volatile lines."""
    width = 2 if b"complex" in flags else 1
    lines = [
        b"Title: * a bench",
        b"Date: Thu Nov  5 12:00:00  2026",
        b"Plotname: " + name,
        b"Flags: " + flags,
        b"No. Variables: %d" % variables,
        b"No. Points: %d" % points,
        b"Command: ngspice-45.2 /tmp/ledare-sim-x/deck.cir",
        b"Variables:",
        *(
            b"\t%d\tv(n%d)\tvoltage" % (index, index)
            for index in range(variables if listed is None else listed)
        ),
    ]
    values = [0.5 + index for index in range(variables * points * width)]
    data = struct.pack(f"<{len(values)}d", *values) if payload is None else payload
    return header + newline.join(lines) + newline + b"Binary:\n" + data


@dataclass
class _Case:
    plots: dict[str, bytes] = field(default_factory=dict)
    outputs: list[tuple[str, str]] = field(
        default_factory=lambda: [("0_0.raw", "operating point")]
    )
    stdout: bytes = b"Circuit: * a bench\n"
    stderr: bytes = b""
    status: int = 0


_OP = "operating point"

_CASES = {
    "operating point": _Case({"0_0.raw": _plot()}),
    "transient": _Case(
        {"0_0.raw": _plot(b"Transient Analysis", variables=3, points=5)},
        [("0_0.raw", "transient")],
    ),
    "ac": _Case(
        {"0_0.raw": _plot(b"AC Analysis", b"complex", variables=2, points=4)},
        [("0_0.raw", "ac analysis")],
    ),
    "dc sweep": _Case(
        {"0_0.raw": _plot(b"DC transfer characteristic", variables=2, points=7)},
        [("0_0.raw", "dc transfer")],
    ),
    "a session of several": _Case(
        {
            "0_0.raw": _plot(),
            "0_1.raw": _plot(b"AC Analysis", b"complex", points=3),
            "1_0.raw": _plot(variables=2),
        },
        [("0_0.raw", _OP), ("0_1.raw", "ac analysis"), ("1_0.raw", _OP)],
    ),
    "carriage returns": _Case({"0_0.raw": _plot(newline=b"\r\n")}),
    "a field given twice": _Case(
        {"0_0.raw": _plot(b"AC Analysis", header=b"Plotname: Operating Point\n")},
        [("0_0.raw", "ac analysis")],
    ),
    "numbers as Python reads them": _Case(
        {"0_0.raw": _plot(points=10).replace(b"No. Points: 10", b"No. Points:  +1_0 ")}
    ),
    "no plot": _Case({"0_0.raw": b"Title: * a bench\n"}),
    "no points field": _Case({"0_0.raw": _plot().replace(b"No. Points: 1\n", b"")}),
    "a count not a number": _Case(
        {"0_0.raw": _plot().replace(b"No. Variables: 1", b"No. Variables: 1.0")}
    ),
    "a name not ASCII": _Case({"0_0.raw": _plot(b"Operating Point \xc2\xb5")}),
    "another analysis": _Case({"0_0.raw": _plot(b"AC Analysis")}),
    "an odd prefix": _Case(
        {"0_0.raw": _plot(b"AC Analysis")}, [("0_0.raw", 'it\'s \\ "µ"\t')]
    ),
    "no points": _Case({"0_0.raw": _plot(points=0)}),
    "a short payload": _Case({"0_0.raw": _plot()[:-1]}),
    "two plots": _Case({"0_0.raw": _plot() + _plot()}),
    "an unlisted variable": _Case({"0_0.raw": _plot(variables=2, listed=1)}),
    "the later output wrong": _Case(
        {"0_0.raw": _plot(), "0_1.raw": _plot(b"AC Analysis")},
        [("0_0.raw", _OP), ("0_1.raw", _OP)],
    ),
    "ngspice failed": _Case(
        {"0_0.raw": _plot()},
        stdout=b"".join(b"line %d\r\n" % line for line in range(45)),
        stderr=b"Error: no such model\n\n",
        status=1,
    ),
    "a missing output": _Case(stdout=b"", stderr=b"warning\n"),
    "no outputs": _Case(outputs=[]),
    "an escaping output": _Case(outputs=[("../escape.raw", _OP)]),
    "an absolute output": _Case(outputs=[("/absolute.raw", _OP)]),
    "outputs of one name": _Case(
        {"0_0.raw": _plot()}, [("0_0.raw", _OP), ("0_0.raw", _OP)]
    ),
}

# What the Python kernel wrote for each case: its result's SHA-256, or its
# error's message.
_PYTHON = {
    "operating point": "b678c86ad77e71fb36560dbf2458e0629e0fe83170ebe31602bc0a39cf29bf86",
    "transient": "fc5a7048403f25139c8886d38af3cf57589d4f7e66d911ef3116962ee93dd6d6",
    "ac": "8fc059e007c7b417215538ffb58dc5a35080011e7462aea6ff728e0aedf4b8ea",
    "dc sweep": "32168357ccaaf24c084f153bc1a1c13da583f372667d0a015dfe268b6599f5af",
    "a session of several": "e4b40372d9f81ff718e295ff27e5909b1804e580ab4fd3b7bc92849a647fe0a0",
    "carriage returns": "b678c86ad77e71fb36560dbf2458e0629e0fe83170ebe31602bc0a39cf29bf86",
    "a field given twice": "6e229563d71f5239687675114b28f6d957aea01a215bbbd1e17b39eebe97db39",
    "numbers as Python reads them": "88fe6ac5b1e7c14caa41c4c425a86a0054cd0e373ae42ec9a6b1230641d3e764",
    "no plot": "0_0.raw: ngspice did not write a binary raw plot\nCircuit: * a bench",
    "no points field": "0_0.raw: invalid raw plot header\nCircuit: * a bench",
    "a count not a number": "0_0.raw: invalid raw plot header\nCircuit: * a bench",
    "a name not ASCII": "0_0.raw: invalid raw plot header\nCircuit: * a bench",
    "another analysis": "0_0.raw: expected 'operating point', received 'AC Analysis'\nCircuit: * a bench",
    "an odd prefix": "0_0.raw: expected 'it\\'s \\\\ \"µ\"\\t', received 'AC Analysis'\nCircuit: * a bench",
    "no points": "0_0.raw: expected 'operating point', received 'Operating Point'\nCircuit: * a bench",
    "a short payload": "0_0.raw: raw plot has an invalid binary payload length\nCircuit: * a bench",
    "two plots": "0_0.raw: raw plot has an invalid binary payload length\nCircuit: * a bench",
    "an unlisted variable": "0_0.raw: raw plot has an invalid variable count\nCircuit: * a bench",
    "the later output wrong": "0_1.raw: expected 'operating point', received 'AC Analysis'\nCircuit: * a bench",
    "ngspice failed": "ngspice failed:\nline 7\nline 8\nline 9\nline 10\nline 11\nline 12\nline 13\nline 14\nline 15\nline 16\nline 17\nline 18\nline 19\nline 20\nline 21\nline 22\nline 23\nline 24\nline 25\nline 26\nline 27\nline 28\nline 29\nline 30\nline 31\nline 32\nline 33\nline 34\nline 35\nline 36\nline 37\nline 38\nline 39\nline 40\nline 41\nline 42\nline 43\nline 44\nError: no such model\n",
    "a missing output": "missing 0_0.raw:\nwarning",
    "no outputs": "a simulation must request at least one output",
    "an escaping output": "simulation output names must be unique basenames",
    "an absolute output": "simulation output names must be unique basenames",
    "outputs of one name": "simulation output names must be unique basenames",
}


def _kernel() -> str:
    rlocation = os.environ["KERNEL_RLOCATION"]
    files = runfiles.Create()
    path = files.Rlocation(rlocation) if files is not None else None
    if path is None:
        raise RuntimeError(f"cannot find the kernel ({rlocation}) in runfiles")
    return path


def _request(case: _Case) -> session_pb2.SessionRequest:
    return session_pb2.SessionRequest(
        deck=f'.include "{kernel.MODELS}/models.spice"\n'
        + "".join(f"write {kernel.OUTPUT}/{name}\n" for name, _ in case.outputs),
        spiceinit=["set ngbehavior=hsa", "set num_threads=1"],
        outputs=[
            session_pb2.Output(name=name, plot_prefix=prefix)
            for name, prefix in case.outputs
        ],
    )


class KernelTest(unittest.TestCase):
    def setUp(self) -> None:
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.directory = Path(temporary.name)

    def stand_in(self, script: str) -> Path:
        ngspice = self.directory / "ngspice"
        ngspice.write_text(script)
        ngspice.chmod(0o755)
        return ngspice

    def prepare(self, name: str, case: _Case) -> dict[str, str]:
        """The environment in which `_NGSPICE` writes `case`'s plots and
        log."""
        where = self.directory / name.replace(" ", "_")
        (where / "plots").mkdir(parents=True)
        for plot, data in case.plots.items():
            (where / "plots" / plot).write_bytes(data)
        (where / "stdout").write_bytes(case.stdout)
        (where / "stderr").write_bytes(case.stderr)
        (where / "status").write_text(str(case.status))
        return {"PATH": "/usr/bin:/bin", "CASE": str(where)}

    def simulate(
        self,
        request: session_pb2.SessionRequest,
        ngspice: Path | None,
        environment: dict[str, str],
        timeout: int,
        *,
        output: Path | None = None,
        own: Mapping[str, str] | None = None,
    ) -> tuple[int, str]:
        """The kernel's exit status, and its result's digest or its
        message: given `ngspice`, or none, as a solver action gives none,
        and given `output`, where it writes its result, and `own`, its own
        environment, or the test's."""
        path = self.directory / "request.binpb"
        path.write_bytes(request.SerializeToString(deterministic=True))
        output = output or self.directory / "result.binpb"
        output.unlink(missing_ok=True)
        completed = subprocess.run(
            [
                _kernel(),
                f"--request={path}",
                f"--output={output}",
                f"--model-root={self.directory}",
                *([f"--ngspice={ngspice}"] if ngspice else []),
                *(f"--env={name}={value}" for name, value in environment.items()),
                f"--timeout-s={timeout}",
            ],
            capture_output=True,
            check=False,
            env=own,
        )
        if completed.returncode:
            return completed.returncode, completed.stderr.decode().removesuffix("\n")
        return 0, hashlib.sha256(output.read_bytes()).hexdigest()

    def test_the_kernel_writes_what_the_python_wrote(self) -> None:
        ngspice = self.stand_in(_NGSPICE)
        for name, case in _CASES.items():
            with self.subTest(case=name):
                environment = self.prepare(name, case)
                request = _request(case)
                status, found = self.simulate(request, ngspice, environment, 60)
                self.assertEqual(found, _PYTHON.get(name), repr(found))
                simulated = len(found) == 64 and set(found) <= set("0123456789abcdef")
                self.assertEqual(status, 0 if simulated else 1)

    def result(self) -> session_pb2.SessionResult:
        """What the last session that `simulate` ran wrote."""
        return session_pb2.SessionResult.FromString(
            (self.directory / "result.binpb").read_bytes()
        )

    def test_a_text_output_is_returned_as_ngspice_wrote_it(self) -> None:
        """A text output, which a command's output sent there writes, is
        returned as it is, beside the plots, which keep the bytes that the
        Python wrote; one that isn't UTF-8, or isn't there, fails its
        session, and so does one with a plot prefix."""
        ngspice = self.stand_in(_NGSPICE)
        case = _Case({"0_0.raw": _plot(), "stress_1.show": _SHOWN})
        environment = self.prepare("text", case)
        request = _request(case)
        request.outputs.add(name="stress_1.show", text=True)
        request.deck += f"show m > {kernel.OUTPUT}/stress_1.show\n"
        self.assertEqual(self.simulate(request, ngspice, environment, 60)[0], 0)
        plot, shown = self.result().waveforms
        self.assertEqual((shown.name, shown.raw), ("stress_1.show", _SHOWN))
        # The plot as the pinned case's, which has no text output.
        pinned = _CASES["operating point"]
        environment = self.prepare("text alone", pinned)
        self.simulate(_request(pinned), ngspice, environment, 60)
        self.assertEqual(self.result().waveforms[0], plot)
        for name, text, prefix, expected in (
            (
                "not UTF-8",
                b"delvto \xff\n",
                "",
                "stress_1.show is not UTF-8 text:\nCircuit: * a bench",
            ),
            ("missing", None, "", "missing stress_1.show:\nCircuit: * a bench"),
            (
                "with a plot prefix",
                _SHOWN,
                "operating point",
                "stress_1.show is a text output, which has no plot prefix",
            ),
        ):
            with self.subTest(case=name):
                plots = {"0_0.raw": _plot()}
                if text is not None:
                    plots["stress_1.show"] = text
                environment = self.prepare(f"text {name}", _Case(plots))
                del request.outputs[1:]
                request.outputs.add(name="stress_1.show", plot_prefix=prefix, text=True)
                self.assertEqual(
                    self.simulate(request, ngspice, environment, 60), (1, expected)
                )

    def test_the_sessions_directory_is_written_as_dot(self) -> None:
        """The deck that ngspice reads names the session's directory as
        `.`, where ngspice runs, as ngspice lower-cases the path to which a
        command's output is sent, and the result is the pinned one's."""
        ngspice = self.stand_in(_KEEPING)
        case = _CASES["operating point"]
        environment = self.prepare("dot", case)
        found = self.simulate(_request(case), ngspice, environment, 60)
        self.assertEqual(found, (0, _PYTHON["operating point"]))
        deck = (self.directory / "dot" / "deck").read_text()
        self.assertEqual(
            deck,
            f'.include "{self.directory.resolve()}/models.spice"\nwrite ./0_0.raw\n',
        )

    def test_a_session_whose_ngspice_printed_an_error_fails(self) -> None:
        """ngspice exits 0 after most errors in a `.control` script, and with
        a deck that a `.title *ng_script` line makes a script, which runs its
        own `.control` lines on another circuit and prints "no such command"
        for each of its circuit's cards: a line that begins as ngspice's
        messages of an error do, or that ends so, fails its session, naming
        it; a warning doesn't, nor a table of nodes whose names begin with
        "error", as the initial transient solution's of a node "error", and
        the session's result is the pinned one's."""
        ngspice = self.stand_in(_NGSPICE)
        for name, stdout, stderr, line in (
            (
                "an error",
                b"Error: no such vector delvto\n",
                b"",
                "Error: no such vector delvto",
            ),
            (
                "an error on a line",
                b"",
                b"Error on line 3 or its substitute:\n",
                "Error on line 3 or its substitute:",
            ),
            (
                "an error in capitals",
                b"  ERROR: can not handle\n",
                b"",
                "  ERROR: can not handle",
            ),
            (
                "a card run as a command",
                b"Circuit: * the other circuit\n",
                b".param: no such command available in ngspice\n",
                ".param: no such command available in ngspice",
            ),
        ):
            with self.subTest(case=name):
                case = _Case({"0_0.raw": _plot()}, stdout=stdout, stderr=stderr)
                environment = self.prepare(name, case)
                tail = (stdout + stderr).decode().removesuffix("\n")
                self.assertEqual(
                    self.simulate(_request(case), ngspice, environment, 60),
                    (1, f"ngspice reported an error: {line}\n{tail}"),
                )
        for name, stdout in (
            (
                "a warning",
                b"Warning: m=xx on .subckt line will override multiplier m hierarchy!\n",
            ),
            (
                "gmin stepping",
                b"Warning: Dynamic gmin stepping failed\nNote: True gmin stepping completed\n",
            ),
            (
                "a node named error",
                b"Initial Transient Solution\n--------------------------\n\n"
                b"Node                                   Voltage\n"
                b"----                                   -------\n"
                b"error                                        1\n"
                b"error_amp                                  0.5\n"
                b"v1#branch                               -0.001\n",
            ),
        ):
            with self.subTest(case=name):
                case = _Case({"0_0.raw": _plot()}, stdout=stdout)
                environment = self.prepare(name, case)
                self.assertEqual(
                    self.simulate(_request(case), ngspice, environment, 60),
                    (0, _PYTHON["operating point"]),
                )

    def test_a_simulation_past_its_deadline_is_killed_and_fails(self) -> None:
        """Past its deadline, the kernel kills ngspice, exits with status 3
        and says what ngspice wrote. The test retries with a longer deadline
        (`_DEADLINES`) until the stand-in had written its output in time, as
        on a loaded machine it may not have written anything by a deadline
        of a second."""
        ngspice = self.stand_in(_SLEEPING)
        request = _request(_Case())
        reached = self.directory / "reached"
        environment = {"PATH": "/usr/bin:/bin", "REACHED": str(reached)}
        for deadline in _DEADLINES:
            reached.unlink(missing_ok=True)
            started = time.time_ns()
            status, message = self.simulate(request, ngspice, environment, deadline)
            self.assertEqual(status, 3, message)
            if _in_time(reached, started, deadline):
                break
        else:
            self.fail(
                f"the stand-in wrote nothing in time by deadlines of {_DEADLINES} s"
            )
        self.assertEqual(
            message,
            f"ngspice exceeded its {deadline} second timeout:\nstarted\nand more",
        )

    def test_a_process_that_holds_the_pipes_keeps_the_kernel_to_its_deadline(
        self,
    ) -> None:
        """At its deadline, the kernel kills ngspice and returns what it
        read, without waiting for a process that ngspice started, which
        holds its pipes; and it fails, as the Python's `subprocess.run`
        failed it, an ngspice that exited while such a process held them
        past the deadline. Each case retries with a longer deadline
        (`_DEADLINES`) until the stand-in had started that process and
        written its pid in time, as on a loaded machine it may not have got
        that far by a deadline of a second. Each attempt has its own
        release file, which the test removes as the kernel returns, and
        which ends the holder at once, whether or not the stand-in had
        written its pid; a kernel that waited for the pipes would wait for
        the holder's 60 s, as the release comes only after it returns."""
        for case, script in _HOLDING.items():
            with self.subTest(case=case):
                ngspice = self.stand_in(script)
                held = self.directory / f"held_{case}"
                for deadline in _DEADLINES:
                    held.unlink(missing_ok=True)
                    release = self.directory / f"release_{case}_{deadline}"
                    release.touch()
                    environment = {
                        "PATH": "/usr/bin:/bin",
                        "HELD": str(held),
                        "RELEASE": str(release),
                    }
                    started, began = time.time_ns(), time.monotonic()
                    try:
                        status, message = self.simulate(
                            _request(_Case()), ngspice, environment, deadline
                        )
                    finally:
                        # Ends the holder, whether or not its pid was written.
                        release.unlink()
                    elapsed = time.monotonic() - began
                    self.assertEqual(status, 3, message)
                    # Not the 60 s for which the process that holds them
                    # sleeps.
                    self.assertLess(elapsed, 30)
                    if _in_time(held, started, deadline):
                        break
                else:
                    self.fail(
                        f"the stand-in wrote no pid in time by deadlines of {_DEADLINES} s"
                    )
                written = "started" if case == "killed" else "done"
                self.assertEqual(
                    message,
                    f"ngspice exceeded its {deadline} second timeout:\n{written}",
                )

    def test_the_kernels_own_io_failures_exit_with_a_status_of_their_own(
        self,
    ) -> None:
        """Where the kernel's own I/O fails, rather than ngspice, it exits
        with status 4, which `kernel.execute` raises as OSError, as the
        Python kernel raised, and which a sweep's shared results don't
        keep."""
        ngspice = self.stand_in(_NGSPICE)
        request = _request(_CASES["operating point"])
        environment = self.prepare("operating point", _CASES["operating point"])
        missing = self.directory / "missing"
        for case, given, output, own, expected in (
            (
                "no temporary directory",
                ngspice,
                None,
                {**os.environ, "TMPDIR": str(missing)},
                "can't create a directory: No such file or directory (os error 2)",
            ),
            (
                "no ngspice",
                missing / "ngspice",
                None,
                None,
                "can't run ngspice: No such file or directory (os error 2)",
            ),
            (
                "an output it can't write",
                ngspice,
                missing / "result.binpb",
                None,
                f"can't write {missing / 'result.binpb'}: "
                "No such file or directory (os error 2)",
            ),
        ):
            with self.subTest(case=case):
                found = self.simulate(
                    request, given, environment, 60, output=output, own=own
                )
                self.assertEqual(found, (4, expected))

    def test_without_its_ngspice_the_kernel_says_why(self) -> None:
        """Given no ngspice, as a solver action gives none, the kernel runs
        the ngspice of its runfiles, which its launcher finds in a directory
        of runfiles; where there is none, it fails with status 4 and says
        why, and a manifest named in its environment (RUNFILES_MANIFEST_FILE)
        is none."""
        ngspice = os.environ["NGSPICE_RLOCATION"]
        request = _request(_Case())
        environment = {
            name: value
            for name, value in os.environ.items()
            if not name.startswith("RUNFILES_")
        }
        empty = self.directory / "runfiles"
        empty.mkdir()
        found = self.simulate(
            request, None, {}, 60, own={**environment, "RUNFILES_DIR": str(empty)}
        )
        self.assertEqual(
            found,
            (4, f"ngspice is not in the runfiles ({ngspice})"),
        )
        manifest = self.directory / "MANIFEST"
        manifest.write_text("")
        found = self.simulate(
            request,
            None,
            {},
            60,
            own={**environment, "RUNFILES_MANIFEST_FILE": str(manifest)},
        )
        self.assertEqual(
            found,
            (
                4,
                "ngspice is not in the runfiles: RUNFILES_MANIFEST_FILE names a "
                f"manifest, and ngspice's launcher ({ngspice}) "
                "needs a directory of runfiles; give the kernel --ngspice",
            ),
        )


if __name__ == "__main__":
    unittest.main()
