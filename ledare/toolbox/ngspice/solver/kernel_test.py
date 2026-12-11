# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""That the kernel, the ngspice simulator's solve program, writes, for
sessions that take every branch of its checks of a plot, each plot's Arrow
file of the values of ngspice's raw plot, bit for bit, as the tests' own
reader of raw plots reads them (ledare/sim/raw_testing.py): whether it is
complex and each value, signed zeros, infinities and NaNs among them, of a
plot that repeats a name too, the plot named by its role and its vectors, in
their order, by its role's table; and the session's protobuf of the
request's digest. It
fails where the Python kernel that it replaced failed, with its messages
and the exit status that says which failure it was. A stand-in for ngspice
writes each case's plots and log. The messages are what the Python kernel
said for these cases: the commit that added the Rust kernel ran this test on
both, comparing them; the plots were the Python kernel's bytes until the
kernel came to write Arrow files (proposals/done/arrow_waveforms.md, step 3),
whose values this holds to ngspice's. Beside them, what the Python kernel
had none of: the session's directory as `.` in the deck, the refusal of a
session whose ngspice printed an error, and the files that its caller gives
it to write. A listing, which a text output became, tests.rs holds."""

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

from ledare.sim import kernel, raw_testing, session_pb2, session_testing, vector_pb2
from ledare.toolbox.ngspice import request_pb2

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

# What the Python kernel said of each case that fails: its error's message,
# which, but of a request refused, the end of ngspice's log follows (`_log`).
# Each other case simulates, and its plots hold ngspice's values (`_checked`).
# The cases whose request the kernel refuses before ngspice runs, as its
# caller's mistake (exit 2).
_REFUSED = frozenset(
    ("no outputs", "an escaping output", "an absolute output", "outputs of one name")
)

_FAILED = {
    "no plot": "0_0.raw: ngspice did not write a binary raw plot",
    "no points field": "0_0.raw: invalid raw plot header",
    "a count not a number": "0_0.raw: invalid raw plot header",
    "a name not ASCII": "0_0.raw: invalid raw plot header",
    "another analysis": "0_0.raw: expected 'operating point', received 'AC Analysis'",
    "an odd prefix": "0_0.raw: expected 'it\\'s \\\\ \"µ\"\\t', received 'AC Analysis'",
    "no points": "0_0.raw: expected 'operating point', received 'Operating Point'",
    "a short payload": "0_0.raw: raw plot has an invalid binary payload length",
    "two plots": "0_0.raw: raw plot has an invalid binary payload length",
    "an unlisted variable": "0_0.raw: raw plot has an invalid variable count",
    "the later output wrong": "0_1.raw: expected 'operating point', received 'AC Analysis'",
    "ngspice failed": "ngspice failed:",
    "a missing output": "missing 0_0.raw:",
    "no outputs": "a simulation must request at least one output",
    "an escaping output": "simulation output names must be unique basenames",
    "an absolute output": "simulation output names must be unique basenames",
    "outputs of one name": "simulation output names must be unique basenames",
}


# The vectors of a divider's plots (`_seeds`, `_divider`): its transient's
# time, its nets' voltages and its source's current.
_DIVIDED = ("time", "v(a)", "v(b)", "i(v1)")


def _seeds(
    seeds: tuple[int, ...], aborting: tuple[int, ...]
) -> request_pb2.SessionRequest:
    """A session of Monte Carlo seeds, as a combined deck runs them, in the
    deck compiler's commands, each a transient of 1 µs written to
    `<seed>_0.raw`, its output commands ended by `ledare_end`: the transient
    of each seed in `aborting` aborts at 0.5 µs, where the circuit loses its
    solution (a node's current law has no real root, so that ngspice's step
    falls too small), and every other one completes. The time of the loss is
    a parameter of the compiler's name for a sample's mismatch, which each
    seed alters, each seed a reading of the circuit of its own."""
    blocks = "".join(
        f"setseed {seed}\n"
        f"alterparam ledare_mm_0={'5e-07' if seed in aborting else '1.0'}\n"
        "mc_source\n"
        "tran 1e-09 1e-06\n"
        f"write {session_testing.OUTPUT}/{seed}_0.raw all\n"
        "ledare_end\n"
        "destroy all\n"
        for seed in seeds
    )
    return _requested(
        "* seeds\n"
        ".param ledare_mm_0=1.0\n"
        "V1 a 0 1\n"
        "R1 a b 1k\n"
        "B1 b 0 I = (time > ledare_mm_0 ? 1 : 0) * (1 + v(b) * v(b))\n"
        "R2 b 0 1k\n"
        ".control\n"
        "set filetype=binary\n"
        "optran 1 1 1 0 0 0\n" + blocks + ".endc\n.end\n",
        ["set ngbehavior=hsa"],
        [(f"{seed}_0.raw", "transient") for seed in seeds],
        _DIVIDED,
        # Each seed's `mc_source` reads the circuit again.
        [reading + 1 for reading in range(len(seeds))],
    )


def _divider(
    title: str, lines: str, outputs: list[tuple[str, str]]
) -> request_pb2.SessionRequest:
    """A session of a divider whose deck, of `title`, runs `lines` in its
    `.control` section after the deck compiler's first, and whose plot
    outputs are `outputs`."""
    return _requested(
        f"{title}\n"
        "V1 a 0 1\n"
        "R1 a b 1k\n"
        "R2 b 0 1k\n"
        ".control\n"
        "set filetype=binary\n"
        "optran 1 1 1 0 0 0\n" + lines + ".endc\n.end\n",
        ["set ngbehavior=hsa"],
        outputs,
        _DIVIDED,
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


# Each plot prefix's role, by which the kernel names its plot and finds its
# table; an odd prefix, whose plot fails its check, an operating point's.
_ROLES = {_OP: "op", "transient": "tran", "ac analysis": "ac", "dc transfer": "dc"}

# The vectors of a plot of three nets, as ngspice names them in lower case.
_VECTORS = ("v(n0)", "v(n1)", "v(n2)")


def _vector(name: str) -> vector_pb2.Vector:
    """Ledare's vector of ngspice's `name`: a transient's time, `time`, an
    AC or a noise analysis's frequency, `frequency`, a DC sweep's swept
    value, `v(v-sweep)`, a net's voltage, `v(<net>)`, or a source's current,
    `i(<source>)`."""
    if name == "time":
        return vector_pb2.Vector(quantity="time", kind="time", unit="s")
    if name == "frequency":
        return vector_pb2.Vector(quantity="frequency", kind="frequency", unit="Hz")
    if name == "v(v-sweep)":
        return vector_pb2.Vector(quantity="sweep", kind="voltage", unit="V")
    quantity, unit = ("current", "A") if name.startswith("i(") else ("voltage", "V")
    return vector_pb2.Vector(
        quantity=quantity, path=[name[2:-1]], kind=quantity, unit=unit
    )


def _label(vector: vector_pb2.Vector) -> str:
    """The name of `vector`'s column, of a path that needs no escape: of no
    path, its quantity's; a voltage's `v(<path>)` and a current's
    `i(<path>)`, as Ledare's labels write them (ledare/sim/names)."""
    if not vector.path:
        return vector.quantity
    letter = {"voltage": "v", "current": "i"}[vector.quantity]
    return f"{letter}({'.'.join(vector.path)})"


def _plot_output(name: str, prefix: str, table: int = 0) -> request_pb2.Output:
    """A plot output `name`, whose plot's name begins with `prefix`, of the
    request's `table`, its file its name with `.raw` replaced by
    `.arrow`."""
    return request_pb2.Output(
        name=name,
        kind=request_pb2.Output.PLOT,
        plot_prefix=prefix,
        role=_ROLES.get(prefix, "op"),
        table=table,
        result=name.replace(".raw", ".arrow"),
    )


def _table(vectors: tuple[str, ...]) -> request_pb2.Table:
    """A table of `vectors`, ngspice's names."""
    return request_pb2.Table(
        vectors=[
            request_pb2.Named(ngspice=name, vector=_vector(name)) for name in vectors
        ]
    )


def _written(plot: bytes | None) -> tuple[str, ...]:
    """The vectors that `plot`, a case's raw plot, names, as ngspice names
    them in lower case, each once, in its order: a plot's table holds
    exactly these. Of a plot that the tests' reader doesn't read, or none,
    which the kernel refuses before it reads a table, a first net's."""
    try:
        (read,) = raw_testing.plots(plot or b"")
    except Exception:
        return ("v(n0)",)
    return tuple(dict.fromkeys(name.lower() for name in read.variables))


def _sequenced(
    request: request_pb2.SessionRequest, readings: list[int] | None = None
) -> request_pb2.SessionRequest:
    """`request` with the sequence of its deck's analyses that its plot
    outputs give, as the compile program states one: each plot an analysis
    of its own, of its role's command, of the reading that `readings` gives
    of it, or 0, and of seed `<seed>` of a plot `<seed>_<index>.raw`."""
    del request.analyses[:]
    for at, output in enumerate(request.outputs):
        if output.kind != request_pb2.Output.PLOT:
            continue
        seed = output.name.split("_")[0]
        request.analyses.append(
            request_pb2.Analysis(
                command=output.role,
                seed=int(seed) if seed.isdigit() else 0,
                reading=readings[at] if readings else 0,
                plots=[at],
            )
        )
    return request


def _statements(request: request_pb2.SessionRequest) -> bytes:
    """What the pinned ngspice states on its error stream of `request`'s
    deck where it completes every analysis and writes every plot: each
    analysis's start, its completion, its plots' writes and the end of its
    output commands."""
    stated = ""
    for analysis in request.analyses:
        command = analysis.command
        stated += (
            f"ledare-status: {command} started\nledare-status: {command} completed\n"
        )
        for plot in analysis.plots:
            stated += f"ledare-status: write ./{request.outputs[plot].name}\n"
        stated += "ledare-status: end\n"
    return stated.encode()


def _log(case: _Case, request: request_pb2.SessionRequest) -> str:
    """The end of what the stand-in prints of `case` for `request`, its
    output and then its error stream, which the kernel's message of a
    session that fails ends with: its last 40 lines, as Python's
    `splitlines` splits them."""
    printed = (case.stdout + _statements(request) + case.stderr).decode()
    return "\n".join(printed.replace("\r\n", "\n").splitlines()[-40:])


def _requested(
    deck: str,
    spiceinit: list[str],
    outputs: list[tuple[str, str]],
    vectors: tuple[str, ...] = _VECTORS,
    readings: list[int] | None = None,
) -> request_pb2.SessionRequest:
    """A request of `deck` and its plot `outputs`, by their names and plot
    prefixes, of one table of `vectors`, ngspice's names, by default every
    vector that a case names, and the sequence of its analyses, one of each
    plot, of `readings`."""
    return _sequenced(
        request_pb2.SessionRequest(
            deck=deck,
            spiceinit=spiceinit,
            outputs=[_plot_output(name, prefix) for name, prefix in outputs],
            tables=[_table(vectors)],
        ),
        readings,
    )


def _request(case: _Case) -> request_pb2.SessionRequest:
    """A request of `case`'s outputs, each of its own table, of the vectors
    that the case's plot of it names (`_written`), and the sequence of its
    analyses, one of each plot."""
    return _sequenced(
        request_pb2.SessionRequest(
            deck=f'.include "{session_testing.MODELS}/models.spice"\n'
            + "".join(
                f"write {session_testing.OUTPUT}/{name}\n" for name, _ in case.outputs
            ),
            spiceinit=["set ngbehavior=hsa"],
            outputs=[
                _plot_output(name, prefix, table)
                for table, (name, prefix) in enumerate(case.outputs)
            ],
            tables=[_table(_written(case.plots.get(name))) for name, _ in case.outputs],
        )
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

    def prepare(
        self, name: str, case: _Case, request: request_pb2.SessionRequest
    ) -> dict[str, str]:
        """The environment in which `_NGSPICE` writes `case`'s plots and
        log, its error stream after what ngspice states of `request`'s
        analyses where it completes each (`_statements`)."""
        where = self.directory / name.replace(" ", "_")
        (where / "plots").mkdir(parents=True)
        for plot, data in case.plots.items():
            (where / "plots" / plot).write_bytes(data)
        (where / "stdout").write_bytes(case.stdout)
        (where / "stderr").write_bytes(_statements(request) + case.stderr)
        (where / "status").write_text(str(case.status))
        return {"PATH": "/usr/bin:/bin", "CASE": str(where)}

    def simulate(
        self,
        request: request_pb2.SessionRequest,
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
        session, *plots = kernel.files(session_testing.plots(request), output)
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
        self, request: request_pb2.SessionRequest, case: _Case, label: str
    ) -> None:
        """That the session's files that the kernel wrote are `request`'s,
        of the plots that the stand-in wrote of `case`: its protobuf, of the
        request's digest and nothing else, and of each plot output its Arrow
        file, which holds the raw plot's values bit for bit, as the tests'
        own reader of raw plots reads them (raw_testing.py), and whether it
        is complex, named by its role, and its vectors, in their order, by
        its role's table, with their kinds; and no other file."""
        result = self.result()
        self.assertEqual(
            result,
            session_pb2.SessionResult(
                request_digest=kernel.digest(
                    request.SerializeToString(deterministic=True)
                )
            ),
            label,
        )
        plots = session_testing.plots(request)
        self.assertEqual(
            sorted(path.name for path in self.session.iterdir()),
            sorted(path.name for path in kernel.files(plots, self.session)),
            label,
        )
        for output in request.outputs:
            table = {
                named.ngspice: named.vector
                for named in request.tables[output.table].vectors
            }
            (expected,) = raw_testing.plots(case.plots[output.name])
            found = session_testing.plot(self.session / output.result)
            vectors = [table[name.lower()] for name in expected.variables]
            where = (label, output.name)
            self.assertEqual(found.name, output.role, where)
            self.assertEqual(found.complex, expected.complex, where)
            self.assertEqual(found.variables, [_label(v) for v in vectors], where)
            self.assertEqual(found.kinds, [v.kind for v in vectors], where)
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
                request = _request(case)
                environment = self.prepare(name, case, request)
                status, found = self.simulate(request, ngspice, environment, 60)
                expected = _FAILED.get(name, "")
                if name in _FAILED and name not in _REFUSED:
                    expected += "\n" + _log(case, request)
                self.assertEqual(found, expected, repr(found))
                self.assertEqual(
                    status, 2 if name in _REFUSED else 1 if name in _FAILED else 0
                )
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

    def test_a_seeds_read_back_missing_or_not_utf8_fails_publishing_nothing(
        self,
    ) -> None:
        """A Monte Carlo seed's read-backs, `stress_1.show` and its negated
        reading `stress_1n.show`, of which ngspice wrote one not at all, or
        one that isn't UTF-8: the session fails, in the kernel's words, with
        the end of what ngspice printed, and publishes nothing, no session's
        protobuf and no plot (acceptance case 4 of
        proposals/done/pdk_packages.md, "Step 6's gate")."""
        ngspice = self.stand_in(_NGSPICE)
        plot = _CASES["operating point"].plots["0_0.raw"]
        read_back = (
            "ledare_read_back instances=1 scaled=1\nledare_read_back_scale 1\n"
        ).encode()
        for name, written, words in (
            (
                "missing",
                {"stress_1.show": read_back},
                "missing stress_1n.show:",
            ),
            (
                "not utf8",
                {"stress_1.show": read_back, "stress_1n.show": b"\xff\xfe\n"},
                "stress_1n.show is not UTF-8 text:",
            ),
        ):
            with self.subTest(case=name):
                case = _Case(plots={"1_0.raw": plot, **written})
                request = request_pb2.SessionRequest(
                    deck=f'.include "{session_testing.MODELS}/models.spice"\n'
                    f"write {session_testing.OUTPUT}/1_0.raw\n",
                    spiceinit=["set ngbehavior=hsa"],
                    outputs=[
                        _plot_output("1_0.raw", _OP),
                        *(
                            request_pb2.Output(
                                name=f"stress_1{'n' if negated else ''}.show",
                                kind=request_pb2.Output.READ_BACK,
                                seed=1,
                                negated=negated,
                                result="read_back_1",
                            )
                            for negated in (False, True)
                        ),
                    ],
                    tables=[_table(_written(plot))],
                    read_back=request_pb2.ReadBack(
                        scales=[1.0], mosfets=1, fingers=1, whole="read_back"
                    ),
                )
                request = _sequenced(request)
                environment = self.prepare(f"read back {name}", case, request)
                status, found = self.simulate(request, ngspice, environment, 60)
                self.assertEqual(
                    (status, found), (1, f"{words}\n{_log(case, request)}")
                )
                self.assertEqual(list(self.session.iterdir()), [])

    def test_the_sessions_directory_is_written_as_dot(self) -> None:
        """The deck that ngspice reads names the session's directory as
        `.`, where ngspice runs, as ngspice lower-cases the path to which a
        command's output is sent, and the session is written as ever."""
        ngspice = self.stand_in(_KEEPING)
        case = _CASES["operating point"]
        environment = self.prepare("dot", case, _request(case))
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
                environment = self.prepare(name, case, _request(case))
                self.assertEqual(
                    self.simulate(_request(case), ngspice, environment, 60),
                    (
                        1,
                        f"ngspice reported an error: {line}\n"
                        + _log(case, _request(case)),
                    ),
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
                environment = self.prepare(name, case, _request(case))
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
        with status 4, which `kernel.solve` raises as OSError, as the
        Python kernel raised, and which session_cache, through which
        Ledare's tests share sessions, doesn't keep."""
        ngspice = self.stand_in(_NGSPICE)
        request = _request(_CASES["operating point"])
        environment = self.prepare(
            "operating point", _CASES["operating point"], request
        )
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
        environment = {
            **self.prepare("operating point", case, _request(case)),
            "INTO": str(into),
        }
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
        session, *plots = kernel.files(session_testing.plots(request), self.session)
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

    def ngspice_ran(self, request: request_pb2.SessionRequest) -> tuple[int, Path]:
        """The pinned ngspice's exit status of `request`'s deck, which it
        runs alone, as the kernel runs it, in a directory of its own, which
        it returns, holding the plots that it wrote."""
        files = runfiles.Create()
        assert files is not None
        ngspice = files.Rlocation(os.environ["NGSPICE_RLOCATION"])
        assert ngspice is not None
        where = Path(tempfile.mkdtemp(dir=self.directory))
        (where / "deck.cir").write_text(
            request.deck.replace(session_testing.OUTPUT, ".").replace(
                session_testing.MODELS, str(self.directory)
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

    def test_an_analysis_that_ngspice_aborted_is_recorded(
        self,
    ) -> None:
        """With the pinned ngspice: a Monte Carlo seed's transient whose step
        falls too small aborts, and ngspice writes its plot cut short and
        goes on to the next seed's, and, as that completes, exits 0, as it
        did of the double tail's seed 12 (`_seeds`); of that seed alone it
        exits 1, after its words of a batch that ran nothing. Either way the
        session is written, the seed's plot holds the rows that ngspice
        stored, to 0.5 µs of its 1 µs, and is marked, and its result records
        the abort by its plot, in ngspice's words, with the end of its log;
        each other seed reads the circuit again and stands. Of the same deck
        with every seed's transient complete, the session is written as
        ever, each plot's file ngspice's values, bit for bit, and its
        protobuf the request's digest alone."""
        reason = "doAnalyses: TRAN:  Timestep too small; time = 5e-07, timestep = "
        for label, seeds, aborting, status in (
            ("a seed among others", (1, 2, 3), (2,), 0),
            ("a seed alone", (2,), (2,), 1),
        ):
            with self.subTest(case=label):
                request = _seeds(seeds, aborting)
                exited, where = self.ngspice_ran(request)
                self.assertEqual(exited, status)
                (cut,) = raw_testing.plots((where / "2_0.raw").read_bytes())
                self.assertLess(cut.in_order[0][-1], 1e-6)
                found, message = self.simulate(request, None, {}, 60)
                self.assertEqual((found, message), (0, ""))
                (failed,) = self.result().failed
                self.assertEqual(list(failed.plots), ["2_0.arrow"])
                self.assertEqual(failed.fate, session_pb2.FailedAnalysis.ABORTED)
                self.assertTrue(failed.words.startswith(reason), failed.words)
                self.assertTrue(
                    failed.words.endswith("\ntran simulation(s) aborted"), failed.words
                )
                self.assertIn("ledare-status: tran aborted", failed.log)
                plot = session_testing.plot(self.session / "2_0.arrow")
                self.assertEqual(plot.failed, "aborted")
                self.assertEqual(
                    _bits(plot.in_order[0]), _bits(np.asarray(cut.in_order[0]))
                )
                for seed in set(seeds) - {2}:
                    self.assertIsNone(
                        session_testing.plot(self.session / f"{seed}_0.arrow").failed
                    )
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
                request_digest=kernel.digest(
                    request.SerializeToString(deterministic=True)
                )
            ).SerializeToString(deterministic=True),
        )

    def complete(self, request: request_pb2.SessionRequest, label: str) -> None:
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

    def test_ngspices_words_in_a_decks_title_fail_no_session(self) -> None:
        """ngspice's words that an analysis didn't complete, in a deck's
        title, which ngspice prints, fail no session whose ngspice completed
        every analysis: the kernel goes by what ngspice states on its error
        stream alone."""
        request = _divider(
            "tran simulation(s) aborted",
            f"tran 1e-09 1e-06\nwrite {session_testing.OUTPUT}/0_0.raw all\nledare_end\n",
            [("0_0.raw", "transient")],
        )
        self.complete(request, "a title")

    def refused(
        self, request: request_pb2.SessionRequest, place: str, line: str
    ) -> None:
        """That the kernel refuses `request` before ngspice runs, as its
        caller's mistake (exit 2), naming `line` of `place`, which a
        stand-in for ngspice that marks that it ran shows, and publishes
        nothing."""
        mark = self.directory / "ran"
        mark.unlink(missing_ok=True)
        ngspice = self.stand_in('#!/bin/sh\n: > "$MARK"\n')
        found = self.simulate(
            request, ngspice, {"PATH": "/usr/bin:/bin", "MARK": str(mark)}, 60
        )
        self.assertEqual(
            found,
            (
                2,
                "the kernel runs no command that Ledare's deck compiler doesn't "
                f"write, and {place} has one: {line}",
            ),
        )
        self.assertFalse(mark.exists())
        self.assertEqual(list(self.session.iterdir()), [])

    def test_a_deck_of_commands_that_the_compiler_doesnt_write_is_refused(
        self,
    ) -> None:
        """Ledare's deck compiler never pauses an analysis (`stop`) nor
        resumes one, sends no analysis's messages to a file but its capture's
        operating point's, and writes to no other stream; it runs no command
        outside its control section, includes no file but the pinned models',
        and writes its startup lines as it does: a deck that does
        otherwise, whose ngspice could send its statements of an analysis to
        a file, or print one itself, is refused before ngspice runs, naming
        the command, whether its own analyses would complete or not. Of the review's two,
        a `resume` whose messages go to a file and a transient that a
        breakpoint interrupts, whose messages go to one, ngspice alone exits
        0, with its plot written, cut short or whole, and the kernel runs
        neither, with the pinned ngspice too."""
        tran = (
            "a divider\nV1 a 0 1\nR1 a b 1k\nR2 b 0 1k\n.tran 1n 1u\n.control\n"
            "set filetype=binary\noptran 1 1 1 0 0 0\n"
        )
        written = f"write {session_testing.OUTPUT}/one.raw all\n"
        stop = "stop when time > 0.5u"
        transient = [("one.raw", "transient")]
        control = "the deck's control section"
        reviewed = (
            (
                "a resume whose messages go to a file",
                _requested(
                    f"{tran}resume >& resume.log\n{written}.endc\n.end\n",
                    ["set ngbehavior=hsa"],
                    [("one.raw", "transient")],
                    _DIVIDED,
                ),
                "resume >& resume.log",
            ),
            (
                "an interrupted transient whose messages go to a file",
                _divider(
                    "a divider",
                    f"{stop}\ntran 1n 1u >& pause.log\n{written}",
                    transient,
                ),
                stop,
            ),
        )
        for label, request, line in reviewed:
            with self.subTest(case=label):
                exited, where = self.ngspice_ran(request)
                self.assertEqual(exited, 0)
                self.assertTrue((where / "one.raw").exists())
                self.refused(request, control, line)
                found, message = self.simulate(request, None, {}, 60)
                self.assertEqual(found, 2, message)
                self.assertTrue(
                    message.startswith("the kernel runs no command"), message
                )
        for label, request, place, line in (
            (
                "a resume of what a breakpoint interrupted",
                _divider(
                    "a divider",
                    f"{stop}\ntran 1n 1u\ndelete 1\nresume\n{written}",
                    transient,
                ),
                control,
                stop,
            ),
            (
                "a resume of nothing",
                _requested(
                    f"{tran}resume\n{written}.endc\n.end\n",
                    [],
                    [("one.raw", "transient")],
                    _DIVIDED,
                ),
                control,
                "resume",
            ),
            (
                "a run of a deck's cards",
                _requested(
                    f"{tran}run progress.raw >& pause.log\n{written}.endc\n.end\n",
                    [],
                    [("one.raw", "transient")],
                    _DIVIDED,
                ),
                control,
                "run progress.raw >& pause.log",
            ),
            (
                "an echo of a warning",
                _divider(
                    "a divider",
                    f'echo "Warning: earlier simulation interrupted"\ntran 1n 1u\n{written}',
                    transient,
                ),
                control,
                'echo "Warning: earlier simulation interrupted"',
            ),
            (
                "an echo of a statement to the error stream",
                _divider(
                    "a divider",
                    f"echo ledare-status: tran completed > /dev/stderr\ntran 1n 1u\n{written}",
                    transient,
                ),
                control,
                "echo ledare-status: tran completed > /dev/stderr",
            ),
            (
                "a shell command",
                _divider(
                    "a divider", f"shell /bin/true\ntran 1n 1u\n{written}", transient
                ),
                control,
                "shell /bin/true",
            ),
            (
                "a transient operating point",
                _divider(
                    "a divider",
                    f"optran 1 1 1 100n 10u 0\nop\n{written}",
                    [("one.raw", _OP)],
                ),
                control,
                "optran 1 1 1 100n 10u 0",
            ),
            (
                "an operating point whose messages go to a file of its own",
                _divider("a divider", f"op >& ./op.log\n{written}", [("one.raw", _OP)]),
                control,
                "op >& ./op.log",
            ),
            (
                "a command card outside the control section",
                _requested(
                    tran.replace(".tran 1n 1u\n", "*# stop after 500\n")
                    + f"tran 1e-09 1e-06\n{written}.endc\n.end\n",
                    [],
                    [("one.raw", "transient")],
                    _DIVIDED,
                ),
                "the deck, outside its control section,",
                "*# stop after 500",
            ),
            (
                "an include of other than the pinned models",
                _requested(
                    tran.replace(".tran 1n 1u\n", '.include "pause.spice"\n')
                    + f"tran 1e-09 1e-06\n{written}.endc\n.end\n",
                    [],
                    [("one.raw", "transient")],
                    _DIVIDED,
                ),
                "the deck, outside its control section,",
                '.include "pause.spice"',
            ),
            (
                "a startup line of other words than the compiler's",
                _requested(
                    f"{tran}tran 1e-09 1e-06\n{written}.endc\n.end\n",
                    ["set ngbehavior=hsa extra"],
                    [("one.raw", "transient")],
                    _DIVIDED,
                ),
                "the session's .spiceinit",
                "set ngbehavior=hsa extra",
            ),
            (
                "a pause in the session's startup lines",
                _requested(
                    f"{tran}tran 1e-09 1e-06\n{written}.endc\n.end\n",
                    ["set ngbehavior=hsa", "stop after 500"],
                    [("one.raw", "transient")],
                    _DIVIDED,
                ),
                "the session's .spiceinit",
                "stop after 500",
            ),
        ):
            with self.subTest(case=label):
                self.refused(request, place, line)

    def test_failed_operating_points_are_recorded_and_optran_stays_disabled(
        self,
    ) -> None:
        """With real patched ngspice, each analysis whose operating point
        isn't found is an abort that ngspice states, which the session
        records, in ngspice's own words, and the session is written:
        - With no `optran` line, a capacitor-only node fails directly.
        - A sound 1 V deck succeeds. (A deck that enables `optran` with a
          non-zero step size, in its control section or its `.spiceinit`,
          sets `printinfo`, sends an `op`'s messages to a file of its own or
          echoes, none of which the deck compiler writes, the kernel refuses
          before ngspice runs:
          `test_a_deck_of_commands_that_the_compiler_doesnt_write_is_refused`.)
        - Under KLU, the one-node capacitor-only circuit fails even when only
          an unrelated finite node is saved.
        - An entry-less node (including one with `#` in its name) aborts
          with ngspice's setup error.
        - Failing `op`, `tran`, and `dc` analyses abort, ngspice says why,
          and no transient operating point is tried. Of each, the plot holds
          the points that ngspice stored: of an operating point's write that
          found nothing to write, or wrote the constants' plot, none, of the
          DC sweep that fails at its second point, its first."""
        # A sound session succeeds. Its plot of one vector is written
        # plainly, as the deck compiler writes one, where ngspice's ordinary
        # write adds a synthetic `v(all)`.
        sound_echo = _requested(
            "* sound\n"
            "V1 out 0 1\n"
            "R1 out 0 1k\n"
            ".control\n"
            "set filetype=binary\n"
            "save v(out)\n"
            "op\n"
            "set plainwrite\n"
            f"write {session_testing.OUTPUT}/0_0.raw all\n"
            "unset plainwrite\n"
            "ledare_end\n"
            ".endc\n"
            ".end\n",
            [],
            [("0_0.raw", _OP)],
            ("v(out)",),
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
                f"write {session_testing.OUTPUT}/0_0.raw all\n"
                "ledare_end\n"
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
                f"write {session_testing.OUTPUT}/0_0.raw all\n"
                "ledare_end\n"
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
                f"write {session_testing.OUTPUT}/0_0.raw all\n"
                "ledare_end\n"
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
                "tran 1e-06 1e-05\n"
                f"write {session_testing.OUTPUT}/0_0.raw all\n"
                "ledare_end\n"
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
                "VV1 a 0 1\n"
                "R1 a 0 1k\n"
                "I1 0 n 1m\n"
                "C1 n 0 1u\n"
                ".control\n"
                "set filetype=binary\n"
                "optran 1 1 1 0 0 0\n"
                "dc VV1 0.0 1.0 0.5\n"
                f"write {session_testing.OUTPUT}/0_0.raw all\n"
                "ledare_end\n"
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
                "VV1 a 0 1\n"
                "R1 a 0 1k\n"
                "B1 bad_node 0 V = (v(a) > 0.4) ? ((v(bad_node) > 0) ? -1 : 1) : 0\n"
                "R2 bad_node 0 1k\n"
                ".control\n"
                "set filetype=binary\n"
                "optran 1 1 1 0 0 0\n"
                "dc VV1 0.0 1.0 0.5\n"
                f"write {session_testing.OUTPUT}/0_0.raw all\n"
                "ledare_end\n"
                ".endc\n"
                ".end\n",
                ["set ngbehavior=hsa"],
                ("0_0.raw", "dc transfer"),
                ("The operating point could not be simulated successfully.",),
                ("Transient op started",),
            ),
        ]
        # The vectors of each plot's table: of a transient and a sweep their
        # axis too, which a plot that counts as not written holds first; of
        # the sweep that ngspice wrote a point of, those that it wrote.
        tables = {
            "tran initial op fails": ("time", "v(n)"),
            "dc sweep singular point": ("v(v-sweep)", "v(a)", "v(n)", "i(vv1)"),
            "dc sweep non-converging point": (
                "v(v-sweep)",
                "v(a)",
                "i(b1)",
                "v(bad_node)",
                "i(vv1)",
            ),
        }
        for label, deck, spiceinit, (out_name, plot_prefix), expected, absent in cases:
            with self.subTest(case=label):
                req = _requested(
                    deck,
                    spiceinit,
                    [(out_name, plot_prefix)],
                    tables.get(label, _VECTORS),
                )
                status, message = self.simulate(req, None, {}, 60)
                self.assertEqual((status, message), (0, ""))
                (failed,) = self.result().failed
                self.assertEqual(failed.fate, session_pb2.FailedAnalysis.ABORTED)
                self.assertEqual(list(failed.plots), ["0_0.arrow"])
                for fragment in expected:
                    self.assertIn(fragment, failed.words)
                for fragment in absent:
                    self.assertNotIn(fragment, failed.log)
                plot = session_testing.plot(self.session / "0_0.arrow")
                self.assertEqual(plot.failed, "aborted")
                points = {"dc sweep non-converging point": 1}.get(label, 0)
                self.assertEqual(len(plot.in_order[0]), points, label)

    def test_a_merged_sessions_member_whose_operating_point_isnt_found(
        self,
    ) -> None:
        """With the pinned ngspice: a merged session of three operating
        points, each a member's `alter` of the shared circuit's source, as a
        stage of operating points after layout merges its requests, whose
        second member's circuit has no DC solution at its source's value:
        ngspice states that member's `op aborted`, writes no plot of it, and
        completes the third, exiting 0. The session is written; the second
        member's plot holds no rows, and the third, which followed the abort
        in the same reading of the circuit, is recorded as having followed
        it, in the abort's words. Where the failing member is the last,
        ngspice exits 1, and the abort is recorded alike."""

        def deck(values: tuple[str, str, str]) -> str:
            members = "".join(
                f"alter VVA dc = {value}\ndestroy all\noption reltol=1e-6\nop\n"
                f"write {session_testing.OUTPUT}/m{member}_0_0.raw all\nledare_end\n"
                for member, value in enumerate(values)
            )
            return (
                "* merged\n"
                ".options klu klu_refine=apply klu_refine_kcl=on\n"
                "VVA a 0 0\n"
                "R1 a 0 1k\n"
                "B1 bad 0 V = (v(a) > 0.4) ? ((v(bad) > 0) ? -1 : 1) : 0\n"
                "R2 bad 0 1k\n"
                ".control\n"
                "set filetype=binary\n"
                "optran 1 1 1 0 0 0\n"
                "save v(a) v(bad) i(VVA)\n" + members + ".endc\n.end\n"
            )

        outputs = [(f"m{member}_0_0.raw", _OP) for member in range(3)]
        for label, values, failing, status in (
            ("between two that complete", ("0.2", "1.0", "0.1"), 1, 0),
            ("the last", ("0.2", "0.1", "1.0"), 2, 1),
        ):
            with self.subTest(case=label):
                request = _requested(
                    deck(values), [], outputs, ("v(a)", "v(bad)", "i(vva)")
                )
                for member, analysis in enumerate(request.analyses):
                    analysis.member = member
                exited, _ = self.ngspice_ran(request)
                self.assertEqual(exited, status)
                self.assertEqual(self.simulate(request, None, {}, 60), (0, ""))
                fates = [
                    (list(failed.plots), failed.fate, list(failed.abort))
                    for failed in self.result().failed
                ]
                abort = [f"m{failing}_0_0.arrow"]
                self.assertEqual(
                    fates,
                    [(abort, session_pb2.FailedAnalysis.ABORTED, [])]
                    + [
                        (
                            [f"m{member}_0_0.arrow"],
                            session_pb2.FailedAnalysis.AFTER,
                            abort,
                        )
                        for member in range(failing + 1, 3)
                    ],
                )
                words = self.result().failed[0].words
                self.assertIn(
                    "Error: The operating point could not be simulated successfully.",
                    words,
                )
                self.assertTrue(words.endswith("op simulation(s) aborted"), words)
                self.assertTrue(
                    all(failed.words == words for failed in self.result().failed)
                )
                failed = session_testing.plot(self.session / f"m{failing}_0_0.arrow")
                self.assertEqual(
                    (failed.failed, len(failed.in_order[0])), ("aborted", 0)
                )
                for member in range(failing):
                    self.assertIsNone(
                        session_testing.plot(
                            self.session / f"m{member}_0_0.arrow"
                        ).failed
                    )

    def test_an_abort_of_a_devices_or_a_requests_error_fails_the_session(
        self,
    ) -> None:
        """With the pinned ngspice: an analysis that ngspice aborts of an
        error that isn't a failure of the solve at its condition fails the
        session, ngspice's own line first, and publishes nothing; the solve's
        failures alone, a singular matrix, an iteration limit and a time step
        too small, are recorded (`test_failed_operating_points_...`,
        `test_an_analysis_that_ngspice_aborted_is_recorded`,
        `test_a_merged_sessions_member_...`). A BSIM4 device whose effective
        channel length isn't positive, which its model's setup refuses,
        aborts the operating point of E_BADPARM (7), after `Fatal error`; a
        deck that saves a vector that the circuit hasn't aborts it of
        E_NOTFOUND (14), as no data is saved."""

        def deck(title: str, circuit: str, saves: str) -> str:
            return (
                f"* {title}\n{circuit}"
                ".control\n"
                "set filetype=binary\n"
                "optran 1 1 1 0 0 0\n"
                f"save {saves}\n"
                "destroy all\n"
                "option reltol=1e-6\n"
                "op\n"
                f"write {session_testing.OUTPUT}/0_0.raw all\n"
                "ledare_end\n"
                ".endc\n.end\n"
            )

        for label, text, vectors, first, error in (
            (
                "an effective channel length that isn't positive",
                deck(
                    "leff",
                    ".model nm nmos level=54 version=4.5 lint=0.3u\n"
                    "VVD d 0 1\nVVG g 0 1\nM1 d g 0 0 nm w=1u l=0.5u\n",
                    "v(d) v(g) i(VVD)",
                ),
                ("v(d)", "v(g)", "i(vvd)"),
                "Fatal error: BSIM4v5: mosfet nm, model m1: Effective channel length <= 0\n",
                7,
            ),
            (
                "a save of a vector that the circuit hasn't",
                deck("unsaved", "VVA a 0 1\nR1 a 0 1k\n", "v(nonexistent)"),
                ("v(nonexistent)",),
                "Error: no data saved for D.C. Operating point analysis; "
                "analysis not run\n",
                14,
            ),
        ):
            with self.subTest(case=label):
                request = _requested(text, [], [("0_0.raw", _OP)], vectors)
                exited, _ = self.ngspice_ran(request)
                self.assertEqual(exited, 1)
                status, message = self.simulate(request, None, {}, 60)
                self.assertEqual(status, 1, message)
                self.assertTrue(message.startswith(first), message)
                self.assertIn(
                    "ngspice aborted the request's analysis 0, its op, of its error "
                    f"{error}, which isn't a failure of the solve at its condition",
                    message,
                )
                self.assertEqual(list(self.session.iterdir()), [])

    def test_a_noise_analysis_whose_operating_point_isnt_found(self) -> None:
        """With the pinned ngspice: a noise analysis whose operating point
        isn't found aborts, and each of its writes, after a `setplot` that
        finds no plot of it, writes the constants' plot, which counts as not
        written: both its plots, its spectrum's and its totals', hold no
        rows, and the session records the abort by both."""
        request = _sequenced(
            request_pb2.SessionRequest(
                deck="* noise\n"
                ".options klu klu_refine=apply klu_refine_kcl=on\n"
                "VIN a 0 1 ac 1\n"
                "R1 a b 1k\n"
                "B1 bad 0 V = (v(a) > 0.4) ? ((v(bad) > 0) ? -1 : 1) : 0\n"
                "R2 bad b 1k\n"
                "R3 b 0 1k\n"
                ".control\n"
                "set filetype=binary\n"
                "optran 1 1 1 0 0 0\n"
                "save v(b) i(VIN) onoise_spectrum inoise_spectrum onoise_total inoise_total\n"
                "destroy all\n"
                "option reltol=1e-3\n"
                "unset sqrnoise\n"
                "option sparse\n"
                "noise v(b) VIN dec 2 1.0 1000.0 1\n"
                "option klu\n"
                "setplot previous\n"
                f"write {session_testing.OUTPUT}/0_0.raw all\n"
                "setplot next\n"
                f"write {session_testing.OUTPUT}/0_0_noise.raw all\n"
                "ledare_end\n"
                ".endc\n.end\n",
                spiceinit=["set ngbehavior=hsa"],
                outputs=[
                    request_pb2.Output(
                        name="0_0.raw",
                        kind=request_pb2.Output.PLOT,
                        plot_prefix="noise spectral density curves",
                        role="noise",
                        table=0,
                        result="0_0.arrow",
                    ),
                    request_pb2.Output(
                        name="0_0_noise.raw",
                        kind=request_pb2.Output.PLOT,
                        plot_prefix="integrated noise",
                        role="noise_totals",
                        table=1,
                        result="0_0_noise.arrow",
                    ),
                ],
                tables=[_table(("frequency", "v(b)")), _table(("v(b)",))],
            )
        )
        # Both plots are the noise analysis's own.
        del request.analyses[1:]
        request.analyses[0].plots.append(1)
        exited, where = self.ngspice_ran(request)
        self.assertEqual(exited, 1)
        for name in ("0_0.raw", "0_0_noise.raw"):
            (written,) = raw_testing.plots((where / name).read_bytes())
            self.assertEqual(written.name, "constants")
        self.assertEqual(self.simulate(request, None, {}, 60), (0, ""))
        (failed,) = self.result().failed
        self.assertEqual(list(failed.plots), ["0_0.arrow", "0_0_noise.arrow"])
        self.assertIn("Error: NOISE operating point failed -", failed.words)
        for name, vectors in (
            ("0_0.arrow", ["frequency", "v(b)"]),
            ("0_0_noise.arrow", ["v(b)"]),
        ):
            plot = session_testing.plot(self.session / name)
            self.assertEqual(plot.failed, "aborted")
            self.assertEqual(plot.variables, vectors)
            self.assertEqual(
                [len(values) for values in plot.in_order], [0] * len(vectors)
            )

    def test_a_transient_stored_from_later_that_aborts_before_it(self) -> None:
        """With the pinned ngspice: a transient stored from 0.8 µs, as an
        activity's is from a little before its last period, that aborts at
        0.5 µs: ngspice stored no point of it, and its write found nothing
        to write. Its plot holds no rows, and the session records the abort,
        in ngspice's words, which name the time."""
        request = _requested(
            "* stored from later\n"
            ".param ledare_mm_0=5e-07\n"
            "VV1 a 0 1\n"
            "R1 a b 1k\n"
            "B1 b 0 I = (time > ledare_mm_0 ? 1 : 0) * (1 + v(b) * v(b))\n"
            "R2 b 0 1k\n"
            ".control\n"
            "set filetype=binary\n"
            "optran 1 1 1 0 0 0\n"
            "save v(a) v(b) i(VV1)\n"
            "tran 1e-09 1e-06 8e-07 1e-09\n"
            f"write {session_testing.OUTPUT}/0_0.raw all\n"
            "ledare_end\n"
            ".endc\n.end\n",
            ["set ngbehavior=hsa"],
            [("0_0.raw", "transient")],
            ("time", "v(a)", "v(b)", "i(vv1)"),
        )
        exited, where = self.ngspice_ran(request)
        self.assertEqual(exited, 1)
        self.assertFalse((where / "0_0.raw").exists())
        self.assertEqual(self.simulate(request, None, {}, 60), (0, ""))
        (failed,) = self.result().failed
        self.assertIn("time = 5e-07", failed.words)
        plot = session_testing.plot(self.session / "0_0.arrow")
        self.assertEqual(plot.failed, "aborted")
        self.assertEqual(plot.variables, ["time", "v(a)", "v(b)", "i(vv1)"])
        self.assertEqual([len(values) for values in plot.in_order], [0, 0, 0, 0])


if __name__ == "__main__":
    unittest.main()
