# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""That the kernel writes, for sessions that take every branch of its
checks of a plot, each plot's Arrow file of the values of ngspice's raw plot,
bit for bit, as the tests' own reader of raw plots reads them
(ledare/sim/raw_testing.py): its name, whether it is complex, its vectors'
names, in lower case, and kinds in their order, and each value, signed
zeros, infinities and NaNs among them, of a plot that repeats a name too;
and the session's protobuf of the request's digest and its text outputs. It
fails where the Python kernel that it replaced failed, with its messages
and the exit status that says which failure it was. A stand-in for ngspice
writes each case's plots and log. The messages are what the Python kernel
said for these cases: the commit that added the Rust kernel ran this test on
both, comparing them; the plots were the Python kernel's bytes until the
kernel came to write Arrow files (proposals/done/arrow_waveforms.md, step 3),
whose values this holds to ngspice's. Beside them, what the Python kernel
had none of: a text output, the session's directory as `.` in the deck, the
refusal of a session whose ngspice printed an error, and the files that its
caller gives it to write."""

from __future__ import annotations

import math
import os
import struct
import subprocess
import tempfile
import time
import unittest
from collections.abc import Mapping
from dataclasses import dataclass, field
from pathlib import Path

import numpy as np
import numpy.typing as npt
from python.runfiles import runfiles

from ledare.sim import kernel, raw_testing, session_pb2, session_testing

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
    names: tuple[bytes, ...] = (),
) -> bytes:
    """A binary raw plot, as ngspice writes one, with its volatile lines, its
    variables `names`, or `v(n<index>)`, each a voltage."""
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
            b"\t%d\t%s\tvoltage" % (index, names[index] if names else b"v(n%d)" % index)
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

# Values that arithmetic would change, whose bits a plot keeps: signed zeros,
# infinities, and NaNs of either sign, quiet and signalling, with payloads.
_SPECIAL = struct.pack(
    "<8d",
    -0.0,
    0.0,
    math.inf,
    -math.inf,
    *struct.unpack(
        "<4d",
        struct.pack(
            "<4Q",
            0x7FF8000000000000,
            0xFFF8000000000001,
            0x7FF0000000000001,
            0x000FFFFFFFFFFFFF,
        ),
    ),
)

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
    "special values": _Case(
        {
            "0_0.raw": _plot(
                b"Transient Analysis", variables=2, points=4, payload=_SPECIAL
            )
        },
        [("0_0.raw", "transient")],
    ),
    "special complex values": _Case(
        {
            "0_0.raw": _plot(
                b"AC Analysis", b"complex", variables=2, points=2, payload=_SPECIAL
            )
        },
        [("0_0.raw", "ac analysis")],
    ),
    "a repeated name in capitals": _Case(
        {
            "0_0.raw": _plot(
                variables=3,
                points=2,
                names=(b"V(Out)", b"i(vdd)", b"v(out)"),
            )
        }
    ),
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

# What the Python kernel said of each case that fails: its error's message.
# Each other case simulates, and its plots hold ngspice's values (`_checked`).
_FAILED = {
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


def _seeds(
    seeds: tuple[int, ...], aborting: tuple[int, ...]
) -> session_pb2.SessionRequest:
    """A session of Monte Carlo seeds, as a combined deck runs them, each a
    transient of 1 µs written to `<seed>_0.raw`: the transient of each seed
    in `aborting` aborts at 0.5 µs, where the circuit loses its solution (a
    node's current law has no real root, so that ngspice's step falls too
    small), and every other one completes."""
    blocks = "".join(
        f"setseed {seed}\n"
        f"alterparam lost={'0.5u' if seed in aborting else '1'}\n"
        "mc_source\n"
        "tran 1n 1u\n"
        f"write {kernel.OUTPUT}/{seed}_0.raw all\n"
        "destroy all\n"
        for seed in seeds
    )
    return session_pb2.SessionRequest(
        deck="* seeds\n"
        ".param lost=1\n"
        "V1 a 0 1\n"
        "R1 a b 1k\n"
        "B1 b 0 I = (time > lost ? 1 : 0) * (1 + v(b) * v(b))\n"
        "R2 b 0 1k\n"
        ".control\n"
        "set filetype=binary\n"
        "optran 1 1 1 0 0 0\n" + blocks + ".endc\n.end\n",
        spiceinit=["set ngbehavior=hsa"],
        outputs=[
            session_pb2.Output(name=f"{seed}_0.raw", plot_prefix="transient")
            for seed in seeds
        ],
    )


def _divider(
    title: str, lines: str, outputs: list[tuple[str, str]]
) -> session_pb2.SessionRequest:
    """A session of a divider whose deck, of `title`, runs `lines` in its
    `.control` section, and whose plot outputs are `outputs`."""
    return session_pb2.SessionRequest(
        deck=f"{title}\n"
        "V1 a 0 1\n"
        "R1 a b 1k\n"
        "R2 b 0 1k\n"
        ".control\n"
        "set filetype=binary\n"
        "optran 1 1 1 0 0 0\n" + lines + ".endc\n.end\n",
        spiceinit=["set ngbehavior=hsa"],
        outputs=[
            session_pb2.Output(name=name, plot_prefix=prefix)
            for name, prefix in outputs
        ],
    )


def _bits(values: npt.NDArray[np.float64] | npt.NDArray[np.complex128]) -> list[int]:
    """Each value's bits, of a complex value its real and then its imaginary
    part's, as the array holds them, which no arithmetic changes."""
    return np.ascontiguousarray(values).view(np.uint64).tolist()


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
    """The kernel's sessions, with a stand-in for ngspice."""

    def setUp(self) -> None:
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.directory = Path(temporary.name)
        self.session = self.directory / "session"
        self.session.mkdir()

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
        """The kernel's exit status, and its message, or "" where it
        simulated: given `ngspice`, or none, as a solver action gives none,
        and given `output`, the directory where it writes the session's
        files (`kernel.files`), which is emptied first, and `own`, its own
        environment, or the test's."""
        path = self.directory / "request.binpb"
        path.write_bytes(request.SerializeToString(deterministic=True))
        output = output or self.session
        if output.is_dir():
            for found in output.iterdir():
                found.unlink()
        session, *plots = kernel.files(request, output)
        completed = subprocess.run(
            [
                _kernel(),
                f"--request={path}",
                f"--output={session}",
                *(f"--plot={plot}" for plot in plots),
                f"--model-root={self.directory}",
                *([f"--ngspice={ngspice}"] if ngspice else []),
                *(f"--env={name}={value}" for name, value in environment.items()),
                f"--timeout-s={timeout}",
            ],
            capture_output=True,
            check=False,
            env=own,
        )
        return completed.returncode, completed.stderr.decode().removesuffix("\n")

    def checked(
        self, request: session_pb2.SessionRequest, case: _Case, label: str
    ) -> None:
        """That the session's files that the kernel wrote are `request`'s,
        of the plots that the stand-in wrote of `case`: its protobuf, of the
        request's digest and no plot, and of each plot output its Arrow file,
        which holds the raw plot's values bit for bit, as the tests' own
        reader of raw plots reads them (raw_testing.py), its name, whether
        it is complex, and its vectors' names and kinds in their order; and
        no other file."""
        result = self.result()
        self.assertEqual(result.request_digest, kernel.digest(request), label)
        texts = [output.name for output in request.outputs if output.text]
        self.assertEqual([wave.name for wave in result.waveforms], texts, label)
        self.assertEqual(
            sorted(path.name for path in self.session.iterdir()),
            sorted(path.name for path in kernel.files(request, self.session)),
            label,
        )
        for output in request.outputs:
            if output.text:
                continue
            (expected,) = raw_testing.plots(case.plots[output.name])
            found = session_testing.plot(self.session / kernel.plot_file(output.name))
            where = (label, output.name)
            self.assertEqual(found.name, expected.name, where)
            self.assertEqual(found.complex, expected.complex, where)
            self.assertEqual(found.variables, expected.variables, where)
            self.assertEqual(found.kinds, expected.kinds, where)
            for position, (values, own) in enumerate(
                zip(found.in_order, expected.in_order, strict=True)
            ):
                self.assertEqual(_bits(values), _bits(own), (where, position))

    def test_the_kernel_writes_ngspices_values_and_fails_where_the_python_failed(
        self,
    ) -> None:
        ngspice = self.stand_in(_NGSPICE)
        for name, case in _CASES.items():
            with self.subTest(case=name):
                environment = self.prepare(name, case)
                request = _request(case)
                status, found = self.simulate(request, ngspice, environment, 60)
                self.assertEqual(found, _FAILED.get(name, ""), repr(found))
                self.assertEqual(status, 1 if name in _FAILED else 0)
                if name in _FAILED:
                    # A session that fails leaves none of its files.
                    self.assertEqual(list(self.session.iterdir()), [])
                else:
                    self.checked(request, case, name)

    def result(self) -> session_pb2.SessionResult:
        """What the last session that `simulate` ran wrote."""
        return session_pb2.SessionResult.FromString(
            (self.session / kernel.SESSION).read_bytes()
        )

    def test_a_text_output_is_returned_as_ngspice_wrote_it(self) -> None:
        """A text output, which a command's output sent there writes, is
        kept in the session's protobuf as it is, beside the plots' files;
        one that isn't UTF-8, or isn't there, fails its session, and so does
        one with a plot prefix."""
        ngspice = self.stand_in(_NGSPICE)
        case = _Case({"0_0.raw": _plot(), "stress_1.show": _SHOWN})
        environment = self.prepare("text", case)
        request = _request(case)
        request.outputs.add(name="stress_1.show", text=True)
        request.deck += f"show m > {kernel.OUTPUT}/stress_1.show\n"
        self.assertEqual(self.simulate(request, ngspice, environment, 60), (0, ""))
        (shown,) = self.result().waveforms
        self.assertEqual((shown.name, shown.raw), ("stress_1.show", _SHOWN))
        self.checked(request, case, "text")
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
        command's output is sent, and the session is written as ever."""
        ngspice = self.stand_in(_KEEPING)
        case = _CASES["operating point"]
        environment = self.prepare("dot", case)
        found = self.simulate(_request(case), ngspice, environment, 60)
        self.assertEqual(found, (0, ""))
        self.checked(_request(case), case, "dot")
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
        the session is written as ever."""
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
                    self.simulate(_request(case), ngspice, environment, 60), (0, "")
                )
                self.checked(_request(case), case, name)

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
        Python kernel raised, and which session_cache, through which
        Ledare's tests share sessions, doesn't keep."""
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
                # The session's directory where no directory holds it, so
                # that the directory that it writes beside it can't be made.
                "a session it can't write",
                ngspice,
                missing / "session",
                None,
                f"can't write {missing / 'session'}: "
                "No such file or directory (os error 2)",
            ),
        ):
            with self.subTest(case=case):
                found = self.simulate(
                    request, given, environment, 60, output=output, own=own
                )
                self.assertEqual(found, (4, expected))

    def test_the_kernel_checks_what_it_published_after_all_of_its_cleanup(
        self,
    ) -> None:
        """The kernel's last act before it succeeds is its check that each
        file that it was asked for opens at the path given, after all of its
        cleanup: a session's directory given within the directory where
        ngspice runs, which the kernel removes, fails the session with status
        4, in the check's words, where the kernel would have published it
        there and removed it. The stand-in links the directory that the
        session's is given in to its working directory, the kernel's."""
        case = _CASES["operating point"]
        into = self.directory / "into"
        environment = {**self.prepare("operating point", case), "INTO": str(into)}
        ngspice = self.stand_in(
            '#!/bin/sh\nln -s "$(pwd)" "$INTO"\n' + _NGSPICE.removeprefix("#!/bin/sh\n")
        )
        output = into / "session"
        found = self.simulate(_request(case), ngspice, environment, 60, output=output)
        self.assertEqual(
            found,
            (
                4,
                f"can't open {output / kernel.SESSION}, where the kernel published "
                "it: No such file or directory (os error 2)",
            ),
        )
        self.assertTrue(into.is_symlink())
        self.assertFalse(into.exists())

    def test_files_to_write_that_arent_the_requests_are_a_wrong_command_line(
        self,
    ) -> None:
        """The plots' files that the caller gives, as the solver's template
        declares them, are exactly the paths that the kernel derives of the
        request's plot outputs, beside the session's protobuf, each once:
        where they aren't, the kernel exits with status 2, of a wrong
        command line, before ngspice runs."""
        request = _request(_CASES["a session of several"])
        path = self.directory / "request.binpb"
        path.write_bytes(request.SerializeToString(deterministic=True))
        session = self.session / kernel.SESSION
        for case, plots, expected in (
            (
                "a plot without its file",
                ["0_0.arrow", "0_1.arrow"],
                "the plots' files given, [0_0.arrow, 0_1.arrow], aren't the "
                "request's, [0_0.arrow, 0_1.arrow, 1_0.arrow]",
            ),
            (
                "a file elsewhere",
                ["0_0.arrow", "0_1.arrow", "../1_0.arrow"],
                f"--plot={self.session}/../1_0.arrow isn't the path of one of the "
                f"request's plots' files, [{self.session}/0_0.arrow, "
                f"{self.session}/0_1.arrow, {self.session}/1_0.arrow]",
            ),
        ):
            with self.subTest(case=case):
                completed = subprocess.run(
                    [
                        _kernel(),
                        f"--request={path}",
                        f"--output={session}",
                        *(f"--plot={self.session}/{plot}" for plot in plots),
                        f"--model-root={self.directory}",
                        f"--ngspice={self.directory / 'missing'}",
                    ],
                    capture_output=True,
                    check=False,
                )
                self.assertEqual(
                    (completed.returncode, completed.stderr.decode()),
                    (2, expected + "\n"),
                )

    def test_a_flag_given_more_than_once_is_a_wrong_command_line(self) -> None:
        """Each flag but `--plot` and `--env` is given once, and each name
        that `--env` gives once: a second, whatever the first, exits with
        status 2, of a wrong command line, before ngspice runs and writing
        nothing, where the kernel took the last and published there."""
        request = _request(_CASES["operating point"])
        path = self.directory / "request.binpb"
        path.write_bytes(request.SerializeToString(deterministic=True))
        marker = self.directory / "ran"
        ngspice = self.stand_in(f"#!/bin/sh\ntouch {marker}\n")
        session, *plots = kernel.files(request, self.session)
        other = self.directory / "other"
        given = [
            f"--request={path}",
            f"--output={session}",
            *(f"--plot={plot}" for plot in plots),
            f"--model-root={self.directory}",
            f"--ngspice={ngspice}",
            "--env=PATH=/usr/bin:/bin",
            "--timeout-s=60",
        ]
        listed = sorted(found.name for found in self.directory.iterdir())
        for again, expected in (
            (f"--request={path}", "--request is given more than once"),
            (f"--output={other / kernel.SESSION}", "--output is given more than once"),
            (f"--model-root={other}", "--model-root is given more than once"),
            (f"--ngspice={ngspice}", "--ngspice is given more than once"),
            ("--timeout-s=30", "--timeout-s is given more than once"),
            ("--env=PATH=/bin", "--env gives PATH more than once"),
        ):
            with self.subTest(again=again):
                completed = subprocess.run(
                    [_kernel(), *given, again],
                    capture_output=True,
                    check=False,
                )
                self.assertEqual(
                    (completed.returncode, completed.stderr.decode()),
                    (2, expected + "\n"),
                )
                self.assertFalse(marker.exists())
                self.assertEqual(list(self.session.iterdir()), [])
                self.assertEqual(
                    sorted(found.name for found in self.directory.iterdir()), listed
                )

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

    def ngspice_ran(self, request: session_pb2.SessionRequest) -> tuple[int, Path]:
        """The pinned ngspice's exit status of `request`'s deck, which it
        runs alone, as the kernel runs it, in a directory of its own, which
        it returns, holding the plots that it wrote."""
        files = runfiles.Create()
        assert files is not None
        ngspice = files.Rlocation(os.environ["NGSPICE_RLOCATION"])
        assert ngspice is not None
        where = Path(tempfile.mkdtemp(dir=self.directory))
        (where / "deck.cir").write_text(
            request.deck.replace(kernel.OUTPUT, ".").replace(
                kernel.MODELS, str(self.directory)
            )
        )
        (where / ".spiceinit").write_text(
            "".join(f"{line}\n" for line in request.spiceinit)
        )
        ran = subprocess.run(
            [ngspice, "-b", "deck.cir"],
            cwd=where,
            env={**files.EnvVars(), "HOME": str(where), "PATH": "/usr/bin:/bin"},
            capture_output=True,
            check=False,
        )
        return ran.returncode, where

    def test_an_analysis_that_ngspice_didnt_complete_fails_its_session(
        self,
    ) -> None:
        """With the pinned ngspice: a Monte Carlo seed's transient whose step
        falls too small aborts, and ngspice writes its plot cut short and
        goes on to the next seed's, and, as that completes, exits 0, as it
        did of the double tail's seed 12 (`_seeds`). The session fails
        whatever ngspice exits with, publishing nothing, in words that name
        the analysis by the plots that ngspice wrote before and after it,
        which name its seed, and quote what ngspice said of it: so does a
        session of that seed alone, whose ngspice exits 1. Of the same deck
        with every seed's transient complete, the session is written as
        ever, each plot's file ngspice's values, bit for bit, and its
        protobuf the request's digest alone."""
        reason = "doAnalyses: TRAN:  Timestep too small; time = 5e-07, timestep = "
        for label, seeds, aborting, status, ran in (
            ("a seed among others", (1, 2, 3), (2,), 0, "after writing 1_0.raw and "),
            ("a seed alone", (2,), (2,), 1, ""),
        ):
            with self.subTest(case=label):
                request = _seeds(seeds, aborting)
                exited, where = self.ngspice_ran(request)
                self.assertEqual(exited, status)
                (cut,) = raw_testing.plots((where / "2_0.raw").read_bytes())
                self.assertLess(cut.in_order[0][-1], 1e-6)
                found, message = self.simulate(request, None, {}, 60)
                self.assertEqual(found, 1, message)
                said = (
                    f"ngspice didn't complete an analysis that it ran {ran}"
                    f"before writing 2_0.raw:\n{reason}"
                )
                self.assertTrue(message.startswith(said), message)
                self.assertIn("\ntran simulation(s) aborted\n", message)
                self.assertEqual(list(self.session.iterdir()), [])
        request = _seeds((1, 2, 3), ())
        exited, where = self.ngspice_ran(request)
        self.assertEqual(exited, 0)
        case = _Case(
            {
                name: (where / name).read_bytes()
                for name in ("1_0.raw", "2_0.raw", "3_0.raw")
            },
            [(output.name, output.plot_prefix) for output in request.outputs],
        )
        self.assertEqual(self.simulate(request, None, {}, 60), (0, ""))
        self.checked(request, case, "complete")
        self.assertEqual(
            (self.session / kernel.SESSION).read_bytes(),
            session_pb2.SessionResult(
                request_digest=kernel.digest(request)
            ).SerializeToString(deterministic=True),
        )

    def complete(self, request: session_pb2.SessionRequest, label: str) -> None:
        """That ngspice runs `request`'s deck alone and exits 0, and the
        kernel writes its session as ever, each plot's file ngspice's values,
        bit for bit."""
        exited, where = self.ngspice_ran(request)
        self.assertEqual(exited, 0, label)
        case = _Case(
            {
                output.name: (where / output.name).read_bytes()
                for output in request.outputs
            },
            [(output.name, output.plot_prefix) for output in request.outputs],
        )
        self.assertEqual(self.simulate(request, None, {}, 60), (0, ""), label)
        self.checked(request, case, label)

    def test_ngspices_words_in_a_decks_text_fail_no_session(self) -> None:
        """ngspice's words that an analysis didn't complete, in a deck's
        title, which ngspice prints, or in a warning that it echoes, fail no
        session whose ngspice completed every analysis: the kernel goes by
        what ngspice states on its error stream alone."""
        for label, title, echo in (
            ("a title", "tran simulation(s) aborted", ""),
            (
                "an echo of a warning",
                "a divider",
                'echo "Warning: earlier simulation interrupted"\n',
            ),
            (
                "an echo of a statement",
                "a divider",
                "echo ledare-status: tran aborted\n",
            ),
        ):
            with self.subTest(case=label):
                request = _divider(
                    title,
                    f"{echo}tran 1n 1u\nwrite {kernel.OUTPUT}/one.raw all\n",
                    [("one.raw", "transient")],
                )
                self.complete(request, label)

    def test_an_interrupted_analysis_fails_its_session_whatever_follows(
        self,
    ) -> None:
        """A breakpoint interrupts a transient at 0.5 µs (`stop when time >
        0.5u`), which leaves ngspice's `sim_status` 0, so that ngspice exits 0
        and prints no error whatever follows. Ledare's decks neither pause an
        analysis nor resume one, and the session fails, naming the analysis
        by the plot that ngspice wrote after it: where the deck writes its
        plot, which ends at 0.5 µs, deletes the breakpoint and completes an
        operating point; where a `resume` completes it, its plot written after
        reaching 1 µs, and where the deck writes an operating point's plot
        while it stands interrupted; and where a run of a deck's `.tran` and
        `.noise` cards is interrupted, which completes the noise analyses
        before ngspice says so, and the deck writes the transient's plot, cut
        short, before a `resume` completes it."""
        stop = "stop when time > 0.5u\ntran 1n 1u\n"
        said = (
            "; Ledare's decks don't pause or resume analyses:\n"
            "doAnalyses: pause requested\n"
        )
        for label, request, written, plot, words in (
            (
                "abandoned",
                _divider(
                    "a divider",
                    f"{stop}write {kernel.OUTPUT}/one.raw all\ndelete 1\nop\n"
                    f"write {kernel.OUTPUT}/two.raw all\n",
                    [("one.raw", "transient"), ("two.raw", _OP)],
                ),
                "one.raw",
                "one.raw",
                "tran",
            ),
            (
                "resumed",
                _divider(
                    "a divider",
                    f"{stop}delete 1\nresume\nwrite {kernel.OUTPUT}/one.raw all\n",
                    [("one.raw", "transient")],
                ),
                "one.raw",
                None,
                "tran",
            ),
            (
                "another plot written",
                _divider(
                    "a divider",
                    f"op\n{stop}setplot op1\nwrite {kernel.OUTPUT}/op.raw all\n"
                    f"setplot tran1\ndelete 1\nresume\n"
                    f"write {kernel.OUTPUT}/tran.raw all\n",
                    [("op.raw", _OP), ("tran.raw", "transient")],
                ),
                "op.raw",
                None,
                "tran",
            ),
            (
                "a compound run",
                session_pb2.SessionRequest(
                    deck="a divider\n"
                    "V1 a 0 1 AC 1\n"
                    "R1 a b 1k\n"
                    "R2 b 0 1k\n"
                    ".tran 1n 1u\n"
                    ".noise v(b) V1 dec 10 1k 1meg\n"
                    ".control\n"
                    "set filetype=binary\n"
                    "optran 1 1 1 0 0 0\n"
                    "stop after 500\n"
                    "run\n"
                    "setplot tran1\n"
                    f"write {kernel.OUTPUT}/partial.raw all\n"
                    "delete 1\n"
                    "resume\n"
                    "setplot tran1\n"
                    f"write {kernel.OUTPUT}/full.raw all\n"
                    ".endc\n.end\n",
                    spiceinit=["set ngbehavior=hsa"],
                    outputs=[
                        session_pb2.Output(name="partial.raw", plot_prefix="transient"),
                        session_pb2.Output(name="full.raw", plot_prefix="transient"),
                    ],
                ),
                "partial.raw",
                "partial.raw",
                "run",
            ),
        ):
            with self.subTest(case=label):
                exited, where = self.ngspice_ran(request)
                self.assertEqual(exited, 0)
                if plot is not None:
                    (cut,) = raw_testing.plots((where / plot).read_bytes())
                    self.assertLess(cut.in_order[0][-1], 0.6e-6)
                found, message = self.simulate(request, None, {}, 60)
                self.assertEqual(found, 1, message)
                self.assertTrue(
                    message.startswith(
                        "ngspice interrupted an analysis that it ran before writing "
                        f"{written}{said}{words} simulation interrupted\n"
                    ),
                    message,
                )
                self.assertNotIn("Error", message)
                self.assertEqual(list(self.session.iterdir()), [])

    def test_every_resume_fails_its_session(self) -> None:
        """A `resume` with no interrupted analysis to go on with runs the
        circuit's analyses instead, which complete, and ngspice exits 0; one
        that returns before it says how it ended; and two `resume`s of a transient that its breakpoint interrupts again at
        once go on with nothing. Each session fails, as Ledare's decks don't
        pause or resume analyses, the second quoting each line that ngspice
        said of the interruption once."""
        bare = session_pb2.SessionRequest(
            deck="a divider\nV1 a 0 1\nR1 a 0 1k\n.tran 1n 1u\n.control\n"
            "set filetype=binary\noptran 1 1 1 0 0 0\nresume\n"
            f"write {kernel.OUTPUT}/one.raw all\n.endc\n.end\n",
            spiceinit=["set ngbehavior=hsa"],
            outputs=[session_pb2.Output(name="one.raw", plot_prefix="transient")],
        )
        exited, where = self.ngspice_ran(bare)
        self.assertEqual(exited, 0)
        (whole,) = raw_testing.plots((where / "one.raw").read_bytes())
        self.assertEqual(whole.in_order[0][-1], 1e-6)
        found, message = self.simulate(bare, None, {}, 60)
        self.assertEqual(found, 1, message)
        self.assertTrue(
            message.startswith(
                "ngspice ran a `resume` before writing one.raw; Ledare's decks don't "
                "pause or resume analyses:\n"
            ),
            message,
        )
        self.assertEqual(list(self.session.iterdir()), [])
        again = _divider(
            "a divider",
            "stop when time > 0.5u\ntran 1n 1u\nresume\nresume\n"
            f"write {kernel.OUTPUT}/one.raw all\n",
            [("one.raw", "transient")],
        )
        # A `resume` that can't open the file that the paused `run <file>`,
        # whose messages went to a file, writes, which a `shell` command
        # replaced by a directory: it returns before it says how it ended,
        # and ngspice completes an operating point and exits 0.
        reopened = session_pb2.SessionRequest(
            deck="a divider\nV1 a 0 1\nR1 a b 1k\nR2 b 0 1k\n.tran 1n 1u\n.control\n"
            "set filetype=binary\noptran 1 1 1 0 0 0\nstop after 500\n"
            "run progress.raw >& pause.log\nshell /bin/rm -f progress.raw\n"
            "shell /bin/mkdir progress.raw\nresume\ndelete 1\nop\n"
            f"write {kernel.OUTPUT}/one.raw all\n.endc\n.end\n",
            spiceinit=["set ngbehavior=hsa"],
            outputs=[session_pb2.Output(name="one.raw", plot_prefix=_OP)],
        )
        exited, _ = self.ngspice_ran(reopened)
        self.assertEqual(exited, 0)
        found, message = self.simulate(reopened, None, {}, 60)
        self.assertEqual(found, 1, message)
        self.assertTrue(
            message.startswith(
                "ngspice ran a `resume` before writing one.raw; Ledare's decks don't "
                "pause or resume analyses:\n"
            ),
            message,
        )
        self.assertIn("progress.raw: Is a directory", message)
        self.assertEqual(list(self.session.iterdir()), [])
        exited, _ = self.ngspice_ran(again)
        self.assertEqual(exited, 0)
        found, message = self.simulate(again, None, {}, 60)
        self.assertEqual(found, 1, message)
        self.assertTrue(
            message.startswith(
                "ngspice interrupted an analysis that it ran before writing one.raw; "
                "Ledare's decks don't pause or resume analyses:\n"
                "doAnalyses: pause requested\ntran simulation interrupted\n"
                "simulation interrupted\n\n"
            ),
            message,
        )

    def test_failed_operating_points_and_disabled_optran_fail_the_session(
        self,
    ) -> None:
        """With real patched ngspice:
        - With no `optran` line, a capacitor-only node fails directly.
        - Explicitly enabling `optran` (non-zero step size) — directly, with
          `set printinfo`, with `op >& file`, or from `.spiceinit` — always
          fails the session because this build has no transient operating point.
        - Echoing `Note: Transient op started` on stdout in a sound 1 V deck
          does not fail the session.
        - Under KLU, the one-node capacitor-only circuit fails even when only
          an unrelated finite node is saved.
        - An entry-less node (including one with `#` in its name) fails with
          ngspice's setup error.
        - Failing `op`, `tran`, and `dc` analyses fail the session through
          ngspice's own error text."""
        # Sound session echoing `Note: Transient op started` to stdout succeeds.
        sound_echo = session_pb2.SessionRequest(
            deck="* sound echo\n"
            "V1 out 0 1\n"
            "R1 out 0 1k\n"
            ".control\n"
            "set filetype=binary\n"
            "echo Note: Transient op started\n"
            "op\n"
            f"write {kernel.OUTPUT}/0_0.raw all\n"
            ".endc\n"
            ".end\n",
            outputs=[session_pb2.Output(name="0_0.raw", plot_prefix=_OP)],
        )
        self.assertEqual(self.simulate(sound_echo, None, {}, 60), (0, ""))

        cases: list[
            tuple[
                str,
                str,
                list[str],
                tuple[str, str],
                tuple[str, ...],
                tuple[str, ...],
            ]
        ] = [
            (
                "default no optran fails directly",
                "* nodc without optran\n"
                "I1 0 n 1m\n"
                "C1 n 0 1u\n"
                ".control\n"
                "set filetype=binary\n"
                "op\n"
                f"write {kernel.OUTPUT}/0_0.raw all\n"
                ".endc\n"
                ".end\n",
                [],
                ("0_0.raw", _OP),
                (
                    "The operating point could not be simulated successfully.",
                    "Warning: singular matrix:  check node n",
                ),
                ("Transient op started",),
            ),
            (
                "explicit enabling optran fails",
                "* nodc with explicit optran\n"
                "I1 0 n 1m\n"
                "C1 n 0 1u\n"
                ".control\n"
                "set filetype=binary\n"
                "optran 1 1 1 100n 10u 0\n"
                "op\n"
                f"write {kernel.OUTPUT}/0_0.raw all\n"
                ".endc\n"
                ".end\n",
                [],
                ("0_0.raw", _OP),
                (
                    "Transient operating point (optran with non-zero step size) is disabled in this build.",
                ),
                ("Transient op started",),
            ),
            (
                "explicit enabling optran with set printinfo fails",
                "* nodc with explicit optran and set printinfo\n"
                "I1 0 n 1m\n"
                "C1 n 0 1u\n"
                ".control\n"
                "set filetype=binary\n"
                "set printinfo\n"
                "optran 1 1 1 100n 10u 0\n"
                "op\n"
                f"write {kernel.OUTPUT}/0_0.raw all\n"
                ".endc\n"
                ".end\n",
                [],
                ("0_0.raw", _OP),
                (
                    "Transient operating point (optran with non-zero step size) is disabled in this build.",
                ),
                ("Transient op started",),
            ),
            (
                "explicit enabling optran with op redirected to file fails",
                "* nodc with explicit optran and redirected op\n"
                "I1 0 n 1m\n"
                "C1 n 0 1u\n"
                ".control\n"
                "set filetype=binary\n"
                "optran 1 1 1 100n 10u 0\n"
                "op >& ./op.log\n"
                f"write {kernel.OUTPUT}/0_0.raw all\n"
                ".endc\n"
                ".end\n",
                [],
                ("0_0.raw", _OP),
                (
                    "Transient operating point (optran with non-zero step size) is disabled in this build.",
                ),
                ("Transient op started",),
            ),
            (
                "enabling optran in spiceinit fails even with printinfo and redirected op",
                "* nodc with spiceinit optran\n"
                "I1 0 n 1m\n"
                "C1 n 0 1u\n"
                ".control\n"
                "set filetype=binary\n"
                "set printinfo\n"
                "op >& ./op.log\n"
                f"write {kernel.OUTPUT}/0_0.raw all\n"
                ".endc\n"
                ".end\n",
                ["optran 1 1 1 100n 10u 0"],
                ("0_0.raw", _OP),
                (
                    "Transient operating point (optran with non-zero step size) is disabled in this build.",
                ),
                ("Transient op started",),
            ),
            (
                "klu one-node fails even when saving only a finite node",
                "* nodc klu singleton\n"
                ".options klu\n"
                "V1 ok 0 1\n"
                "R1 ok 0 1k\n"
                "I1 0 n 1m\n"
                "C1 n 0 1u\n"
                ".control\n"
                "set filetype=binary\n"
                "optran 1 1 1 0 0 0\n"
                "save v(ok)\n"
                "op\n"
                f"write {kernel.OUTPUT}/0_0.raw all\n"
                ".endc\n"
                ".end\n",
                [],
                ("0_0.raw", _OP),
                (
                    "The operating point could not be simulated successfully.",
                    "Warning: singular matrix:  check node n",
                ),
                ("Transient op started",),
            ),
            (
                "entryless user hash node fails at setup under klu",
                "* entryless hash node\n"
                ".options klu\n"
                "V1 ok 0 1\n"
                "R1 ok 0 1k\n"
                "I1 0 bad#foo 1m\n"
                ".control\n"
                "set filetype=binary\n"
                "optran 1 1 1 0 0 0\n"
                "op\n"
                f"write {kernel.OUTPUT}/0_0.raw all\n"
                ".endc\n"
                ".end\n",
                [],
                ("0_0.raw", _OP),
                (
                    "Error: circuit node bad#foo has no matrix entry in its row or column.",
                ),
                ("Transient op started",),
            ),
            (
                "tran initial op fails",
                "* nodc tran\n"
                "I1 0 n 1m\n"
                "C1 n 0 1u\n"
                ".control\n"
                "set filetype=binary\n"
                "optran 1 1 1 0 0 0\n"
                "tran 1u 10u\n"
                f"write {kernel.OUTPUT}/0_0.raw all\n"
                ".endc\n"
                ".end\n",
                [],
                ("0_0.raw", "transient"),
                (
                    "The operating point could not be simulated successfully.",
                    "Warning: singular matrix:  check node n",
                ),
                ("Transient op started",),
            ),
            (
                "dc sweep singular point",
                "* nodc dc singular\n"
                "V1 a 0 1\n"
                "R1 a 0 1k\n"
                "I1 0 n 1m\n"
                "C1 n 0 1u\n"
                ".control\n"
                "set filetype=binary\n"
                "optran 1 1 1 0 0 0\n"
                "dc V1 0 1 0.5\n"
                f"write {kernel.OUTPUT}/0_0.raw all\n"
                ".endc\n"
                ".end\n",
                ["set ngbehavior=hsa"],
                ("0_0.raw", "dc transfer"),
                (
                    "The operating point could not be simulated successfully.",
                    "Warning: singular matrix:  check node n",
                ),
                ("Transient op started",),
            ),
            (
                "dc sweep non-converging point",
                "* nodc dc non-converging\n"
                "V1 a 0 1\n"
                "R1 a 0 1k\n"
                "B1 bad_node 0 V = (v(a) > 0.4) ? ((v(bad_node) > 0) ? -1 : 1) : 0\n"
                "R2 bad_node 0 1k\n"
                ".control\n"
                "set filetype=binary\n"
                "optran 1 1 1 0 0 0\n"
                "dc V1 0 1 0.5\n"
                f"write {kernel.OUTPUT}/0_0.raw all\n"
                ".endc\n"
                ".end\n",
                ["set ngbehavior=hsa"],
                ("0_0.raw", "dc transfer"),
                ("The operating point could not be simulated successfully.",),
                ("Transient op started",),
            ),
        ]
        for label, deck, spiceinit, (out_name, plot_prefix), expected, absent in cases:
            with self.subTest(case=label):
                req = session_pb2.SessionRequest(
                    deck=deck,
                    spiceinit=spiceinit,
                    outputs=[
                        session_pb2.Output(name=out_name, plot_prefix=plot_prefix)
                    ],
                )
                status, message = self.simulate(req, None, {}, 60)
                self.assertEqual(status, 1, message)
                for fragment in expected:
                    self.assertIn(fragment, message)
                for fragment in absent:
                    self.assertNotIn(fragment, message)
                self.assertEqual(list(self.session.iterdir()), [])


if __name__ == "__main__":
    unittest.main()
