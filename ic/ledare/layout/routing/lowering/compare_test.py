"""Tests the comparison of the Python lowering with the Rust that replaces it
(compare.py): on the curated corpus whole, each request lowered both ways,
the one that the reading refuses, those that fail in their single-cut pass
and every room the same, and each of the others, which the Rust stops at
past its single-cut pass's discovery, "not yet" by its entry, its events so
far the same, but one that the keep-off stops after its assembly, and a
drawing's, which the port doesn't begin; a conflict's message rendered from the
Rust's own fields, the same, a factor or a bound that only the text shows
differing, and a Python message that its fields don't render the
comparison's own fault; each request's Python run made in a process of its
own, none twice and none the comparison's, two requests at a time;
its cache read again under its key, rebuilt under another, whose directory
it removes, taking one removed already as removed, and a directory that is
no cache's refused, but for a marker half written, as is a count of jobs
under one; a run kept for one request not read as another's at its place,
and a cache of another key, held at the same time, neither read nor
written; the key changed by how the comparison runs the library; a request
whose Rust trace
so far is the Python's start, which is "not yet" until one event of the
Python's trace is changed by hand, or the Rust says more than that it
stops, writes a result or begins no trace of its entry; a result that is the
same until the Python's is changed by hand, a bug's both ways that is the
same only with the Python's traces, and a refusal in other words, each then
differing; and the two programs, the Python's and the Rust's, exiting alike
on a wrong command line, a request that isn't there and malformed ones, in
the same words, and on a write past the file-size limit (4), which leaves
nothing beside the result, the Rust's result and its trace's assembly event
among them, lower.py's at a result's name as long as the Rust's; of what
the Rust writes on stderr, only OR-Tools' known lines where it finds itself
in a test dropped, whole, and any other kept, which differs; and a Rust
panic of an extension's in the Python, pyo3's PanicException, kept as a
bug's run."""

from __future__ import annotations

import contextlib
import errno
import io
import os
import re
import resource
import subprocess
import tempfile
import unittest
from collections.abc import Callable, Iterator, Mapping
from dataclasses import dataclass
from pathlib import Path
from unittest import mock

from python.runfiles import runfiles

from ic.ledare.layout.cell import Shape
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.routing.lowering import (
    compare,
    comparison_pb2,
    lower,
    lowering_corpus_pb2,
    lowering_pb2,
    trace_pb2,
    tracing,
)
from ic.ledare.layout.routing.lowering.metric import (
    ConstraintError,
    IntegerMetric,
    Row,
)
from ic.ledare.layout.rows.facing import facing
from ic.ledare.layout.tech import Tech
from ic.ledare.pdk import pdk as pdks
from ic.ledare.pdk.pdk import Pdk


def _files() -> runfiles.Runfiles:
    found = runfiles.Create()
    assert found is not None, "the test's runfiles"
    return found


_FILES = _files()
_HERE = "_main/ic/ledare/layout/routing/lowering"
_CORPUS = Path(str(_FILES.Rlocation(f"{_HERE}/corpus_whole")))


# The curated corpus's requests that the Rust lowers as the Python does, by
# their lines' starts (corpus.py's `CURATED`): the one that the reading
# refuses, those that fail in their single-cut pass, the room of a failed
# lowering of no gaps that would do among them, and that it gives no room
# of; and every room, of a failed lowering and that a request needs.
_SAME = (
    "needed-room [0] room:",
    "needed-room [1] needed_room:",
    "needed-room [2] needed_room:",
    "no-gaps-would-do [0] first:",
    "no-gaps-would-do [1] room:",
    "refused [0] first:",
    "row-named-y [0] first:",
    "row-named-y [1] room:",
    "unanchored [0] first:",
)

# The request that the keep-off of matched gates stops, which the port
# doesn't lower yet past its assembly.
_KEPT_OFF = "matched-band [0] first:"


def _requests() -> list[lowering_pb2.LoweringRequest]:
    found = []
    for path in sorted(_CORPUS.glob("*.binpb")):
        entry = lowering_corpus_pb2.CorpusEntry.FromString(path.read_bytes())
        found.extend(entry.requests)
    return found


def _compared(*argv: str) -> tuple[int, list[str]]:
    """The comparison on the curated corpus whole, two requests at a time
    on each side (the test's four CPUs), and what it printed."""
    said = io.StringIO()
    with contextlib.redirect_stdout(said):
        status = compare.main([str(_CORPUS), "--jobs=2", *argv])
    return status, said.getvalue().splitlines()


@contextlib.contextmanager
def _pools() -> Iterator[list[compare.Fresh]]:
    """Each pool of the Python's runs that the comparison makes within it,
    with the process of each run that it read."""
    made: list[compare.Fresh] = []

    class Recorded(compare.Fresh):
        def __init__(self, jobs: int) -> None:
            super().__init__(jobs)
            made.append(self)

    with mock.patch.object(compare, "Fresh", Recorded):
        yield made


@dataclass(frozen=True)
class _Row:
    """A row as the rows' `facing` reads one (rows/facing.py's `_PlacedRow`)."""

    name: str
    offset: int
    envelope: Rect
    clearance: int = 0


@dataclass(frozen=True)
class _Frame:
    """A frame as the rows' `facing` reads one (rows/facing.py's `_Placed`)."""

    rows: tuple[_Row, ...]
    shapes: tuple[Shape, ...]
    owners: Mapping[Shape, str]
    edges: Mapping[Shape, tuple[tuple[str, int], tuple[str, int]]]


def _panic() -> BaseException:
    """A Rust panic of an extension's, pyo3's PanicException, forced: the
    rows' `facing` on a shape as far right as 64 bits reach, whose sum with
    the space past them overflows, which the lowering refuses before it
    calls `facing` (`row_places._within_reach`)."""
    tech = Tech(Pdk(pdks.load("gf180mcuD").descriptor))
    frames = []
    for name, x0 in (("left", 2**63 - 201), ("right", 1000)):
        shape = Shape("m1", Rect(x0, 0, x0 + 100, 100), name)
        frames.append(_Frame((_Row(name, 0, shape.rect),), (shape,), {shape: name}, {}))
    try:
        facing(tech, frames[:1], frames[1])
    except BaseException as error:
        if not lower.panicked(error):
            raise
        return error
    raise AssertionError("the rows' facing took a sum past 64 bits")


class CompareTest(unittest.TestCase):
    def test_the_curated_corpus_is_the_same_as_far_as_the_rust_lowers_it(self) -> None:
        requests = _requests()
        with tempfile.TemporaryDirectory() as directory:
            cache = Path(directory, "cache")
            with _pools() as pools:
                status, lines = _compared(f"--cache={cache}")
            self.assertEqual(status, 0, "\n".join(lines))
            # Each request's Python run made in a process of its own, as the
            # program lowers it: none twice, none the comparison's.
            (pool,) = pools
            self.assertEqual(len(pool.processes), len(requests))
            self.assertEqual(len(set(pool.processes)), len(requests))
            self.assertNotIn(os.getpid(), pool.processes)
            self.assertRegex(lines[0], r"^the library's key [0-9a-f]{64}$")
            each = lines[1:-1]
            self.assertEqual(len(each), len(requests))
            # The requests that the Rust lowers whole, the same; each of the
            # others not yet, past its assembly and its single-cut pass's
            # discovery, those events the same, but one that the keep-off
            # stops after its assembly, and a drawing's, which the port
            # doesn't begin.
            entries = {"first": 0, "drawing": 0, "room_of": 0, "needed_room": 0}
            names = {"room": "room_of"}
            for line, request in zip(each, requests, strict=True):
                if line.startswith(_SAME):
                    self.assertTrue(line.endswith(": same"), line)
                    continue
                kind = str(request.WhichOneof("request"))
                entry = names.get(kind, kind)
                found = re.search(
                    r": not yet: \w+: (\d+) of \d+ events the same$", line
                )
                self.assertIsNotNone(found, line)
                assert found is not None
                same = int(found[1])
                if entry == "drawing":
                    self.assertEqual(same, 0, line)
                elif line.startswith(_KEPT_OFF):
                    self.assertEqual(same, 1, line)
                else:
                    self.assertGreaterEqual(same, 2, line)
                entries[entry] += 1
            by_entry = ", ".join(f"{e} {c}" for e, c in sorted(entries.items()) if c)
            self.assertEqual(
                lines[-1],
                f"{len(requests)} requests: {len(_SAME)} the same, 0 differ, "
                f"0 malformed, {len(requests) - len(_SAME)} not yet ({by_entry})",
            )
            made = lines[0].split()[-1]
            self.assertTrue((cache / made).is_dir())
            # Read again under its key: the Python doesn't run.
            with mock.patch.object(compare.Fresh, "run", side_effect=AssertionError):
                self.assertEqual(_compared(f"--cache={cache}")[1][1:], lines[1:])
            # Under another, rebuilt, never read, and the other removed.
            (cache / made).rename(cache / "another")
            with _pools() as pools:
                self.assertEqual(_compared(f"--cache={cache}")[1][1:], lines[1:])
            (pool,) = pools
            self.assertEqual(len(set(pool.processes)), len(requests))
            self.assertFalse((cache / "another").exists())
            self.assertTrue((cache / made).is_dir())
            # A directory that holds what is no cache's.
            other = Path(directory, "other")
            other.mkdir()
            (other / "kept").write_text("kept")
            with contextlib.redirect_stderr(io.StringIO()) as said:
                self.assertEqual(_compared(f"--cache={other}")[0], 2)
            self.assertIn("is no cache's", said.getvalue())
            self.assertEqual((other / "kept").read_text(), "kept")
            # A count of jobs under one.
            with contextlib.redirect_stderr(io.StringIO()) as said:
                self.assertEqual(_compared(f"--cache={cache}", "--jobs=0")[0], 2)
            self.assertIn("--jobs=0 is no count of jobs", said.getvalue())

    def test_a_run_is_read_for_its_own_request_and_key(self) -> None:
        # Two requests of the corpus that the Python lowers to other
        # results, the second given at the first's place: run again, not
        # read as the first's.
        requests = _requests()
        first = compare.python_run(requests[0])
        for other in requests[1:]:
            expected = compare.python_run(other)
            if expected.result != first.result:
                break
        else:
            self.fail("no two requests of the corpus lower to other results")
        self.assertEqual(expected.request, compare.digest(other))
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory, "cache")
            cache = compare.Cache(root, "k")
            self.assertIsNone(cache.kept("e", 0, requests[0]))
            cache.keep("e", 0, first)
            self.assertEqual(cache.kept("e", 0, requests[0]), first)
            self.assertIsNone(cache.kept("e", 0, other))
            cache.keep("e", 0, expected)
            self.assertEqual(cache.kept("e", 0, other), expected)
            self.assertIsNone(cache.kept("e", 0, requests[0]))
            # A cache of another key, held at the same time: neither removes
            # the other's, and each reads and writes its own alone.
            again = compare.Cache(root, "j")
            self.assertTrue((root / "k" / "e" / "0.binpb").exists())
            self.assertIsNone(again.kept("e", 0, other))
            again.keep("e", 0, expected)
            cache.keep("e", 1, first)
            self.assertFalse((root / "j" / "e" / "1.binpb").exists())
            self.assertTrue((root / "k" / "e" / "1.binpb").exists())
            # Released, the other's is removed by the next run.
            cache.close()
            compare.Cache(root, "j").close()
            again.close()
            self.assertFalse((root / "k").exists())
            self.assertTrue((root / "j" / "e" / "0.binpb").exists())
            # Two runs that listed the same directory of another key: the
            # one that locks it after the other removed it takes it as
            # removed.
            again._prune(root / "k")
            self.assertTrue((root / "j" / "e" / "0.binpb").exists())

    def test_the_key_reads_how_the_library_runs(self) -> None:
        # Runs made otherwise, as all in one process, aren't read as its.
        made = compare.key()
        self.assertEqual(compare.key(), made)
        with mock.patch.object(compare, "_HOW", b"each request lowered in one process"):
            self.assertNotEqual(compare.key(), made)

    def test_a_marker_half_written_is_no_one_elses(self) -> None:
        # A directory that a run was marking, or was ended as it did: its
        # marker half written, lower.py's temporary, beside nothing else.
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory, "cache")
            root.mkdir()
            (root / ".CACHE.abcdefgh.partial").write_bytes(b"compare")
            compare.Cache(root, "k").close()
            self.assertTrue((root / "CACHE").exists())
            # Beside anything else, refused.
            other = Path(directory, "other")
            other.mkdir()
            (other / ".CACHE.abcdefgh.partial").write_bytes(b"compare")
            (other / "kept").write_text("kept")
            with self.assertRaisesRegex(ValueError, "is no cache's"):
                compare.Cache(other, "k")
            self.assertEqual(
                sorted(p.name for p in other.iterdir()),
                [".CACHE.abcdefgh.partial", "kept"],
            )

    def test_a_trace_or_a_result_changed_by_hand_differs(self) -> None:
        # The first request of the corpus that draws or decides, its traces
        # of events, and a Rust that stopped after three events of its first.
        for request in _requests():
            python = compare.python_run(request)
            result = lowering_pb2.Result.FromString(python.result)
            if result.WhichOneof("result") in ("drawn", "decision"):
                break
        else:
            self.fail("no request of the corpus draws or decides")
        first = python.traces[0]
        self.assertGreater(len(first.events), 3)
        so_far = trace_pb2.Trace(entry=first.entry, events=first.events[:3])
        stopped = compare.RustRun(
            3, b"", f"lower: {first.entry} not yet ported\n", (so_far,)
        )
        verdict = compare.compared(python, stopped)
        self.assertEqual((verdict.kind, verdict.entry), ("not yet", first.entry))
        # One event of the Python's trace changed by hand, within what the
        # Rust gave and past it.
        changed = type(python)()
        changed.CopyFrom(python)
        changed.traces[0].events[1].CopyFrom(first.events[2])
        verdict = compare.compared(changed, stopped)
        self.assertEqual(verdict.kind, "differs")
        self.assertIn("trace 0, event 1", verdict.said)
        past = type(python)()
        past.CopyFrom(python)
        past.traces[0].events[3].CopyFrom(first.events[0])
        self.assertEqual(compare.compared(past, stopped).kind, "not yet")
        # A Rust that says more than that it stops, as a panic's message
        # before it, or writes a result, or begins no trace of its entry.
        for odd in (
            compare.RustRun(
                3,
                b"",
                "thread 'main' panicked at lower.rs:1:1:\nbug\n" + stopped.said,
                (so_far,),
            ),
            compare.RustRun(3, b"\x08\x01", stopped.said, (so_far,)),
            compare.RustRun(3, b"", stopped.said, ()),
            compare.RustRun(
                3, b"", stopped.said, (trace_pb2.Trace(entry="needed_room"),)
            ),
            compare.RustRun(3, b"", stopped.said.strip(), (so_far,)),
        ):
            with self.subTest(odd=odd):
                self.assertEqual(compare.compared(python, odd).kind, "differs")
        # A Rust that lowered it as the Python did, and the Python's result
        # changed by hand.
        done = compare.RustRun(0, python.result, "", tuple(python.traces))
        self.assertEqual(compare.compared(python, done).kind, "same")
        if result.HasField("drawn"):
            result.drawn.constraints += 1
        else:
            result.decision.gaps.append(1)
        edited = type(python)()
        edited.CopyFrom(python)
        edited.result = result.SerializeToString()
        verdict = compare.compared(edited, done)
        self.assertEqual(verdict.kind, "differs")
        self.assertIn("the results differ", verdict.said)
        # A trace short of the Python's, where the Rust lowered it whole.
        short = compare.RustRun(0, python.result, "", (so_far,))
        self.assertEqual(compare.compared(python, short).kind, "differs")
        # A bug's both ways: the same with the Python's traces up to it,
        # whatever each says, else differing.
        bug = type(python)(bug="OverflowError: a length past 64 bits")
        bug.traces.extend(python.traces)
        panicked = "thread 'main' panicked at lower.rs:1:1:\nan overflow\n"
        alike = compare.RustRun(3, b"", panicked, tuple(python.traces))
        self.assertEqual(compare.compared(bug, alike).kind, "same")
        for odd in (
            compare.RustRun(3, b"", panicked, ()),
            compare.RustRun(3, b"", panicked, (so_far,)),
            compare.RustRun(3, b"\x08\x01", panicked, tuple(python.traces)),
            compare.RustRun(0, b"", "", tuple(python.traces)),
        ):
            with self.subTest(odd=odd):
                self.assertEqual(compare.compared(bug, odd).kind, "differs")
        # A refusal in other words.
        refused = type(python)(malformed="request.rules: unset")
        same = compare.RustRun(
            1, b"", "lower: - is malformed: request.rules: unset\n", ()
        )
        self.assertEqual(compare.compared(refused, same).kind, "malformed")
        other = compare.RustRun(
            1, b"", "lower: - is malformed: request.graph: unset\n", ()
        )
        self.assertEqual(compare.compared(refused, other).kind, "differs")

    def test_only_or_tools_known_probe_lines_are_dropped(self) -> None:
        # What OR-Tools writes where it finds itself in a test: its warning
        # and each of its probe's three lines, whole, dropped, whatever the
        # date, time, thread and line; another line of the probe's file, or
        # one of its lines within another, kept.
        stop = "lower: first not yet ported\n"
        known = (
            "WARNING: All log messages before absl::InitializeLog() is called are "
            "written to STDERR\n",
            "I1115 01:09:00.123456 1130036 testing_utils.cc:51] 'TEST_TMPDIR' "
            "environment variable exists and is non-empty\n",
            "I0000 00:00:1794702409.006033      32 testing_utils.cc:62] "
            "ProgramInvocationName() ends with '_test'\n",
            "I1231 00:00:00.999999 42 testing_utils.cc:71] ProgramInvocationName() "
            "contains '_test.runfiles/'.\n",
        )
        for line in known:
            with self.subTest(line=line):
                self.assertEqual(compare._unprobed(line + stop), stop)
        unknown = (
            "I0000 00:00:00.000000 1 testing_utils.cc:99] unexpected diagnostic\n",
            "I1115 01:09:00.123456 1 testing_utils.cc:51] 'TEST_TMPDIR' environment "
            "variable exists and is non-empty, and more\n",
            "said: " + known[1],
        )
        # A Python that lowered it, and a Rust that stopped where its trace
        # is the Python's start: "not yet" where it says only that it stops,
        # else it says more, and differs.
        python = comparison_pb2.PythonRun(
            result=lowering_pb2.Result(no_room=True).SerializeToString()
        )
        python.traces.add(entry="first")
        for line in unknown:
            with self.subTest(line=line):
                said = compare._unprobed(line + stop)
                self.assertEqual(said, line + stop)
                rust = compare.RustRun(3, b"", said, (trace_pb2.Trace(entry="first"),))
                self.assertEqual(compare.compared(python, rust).kind, "differs")
        # A known line alone, dropped: the Rust says only that it stops.
        rust = compare.RustRun(
            3,
            b"",
            compare._unprobed(known[1] + stop),
            (trace_pb2.Trace(entry="first"),),
        )
        self.assertEqual(compare.compared(python, rust).kind, "not yet")

    def test_a_rust_panic_of_an_extension_is_the_pythons_bug(self) -> None:
        # pyo3's PanicException, which derives from BaseException, forced
        # (`_panic`): kept as a bug's run, as any other unexpected exception.
        panic = _panic()
        request = _requests()[0]
        with mock.patch.object(lower, "lowered", side_effect=panic):
            run = compare.python_run(request)
        self.assertEqual(run.WhichOneof("outcome"), "bug")
        self.assertEqual(run.bug, f"PanicException: {panic}")

    def test_a_conflicts_message_is_rendered_from_the_rusts_own_fields(
        self,
    ) -> None:
        # A metric's solve that narrows to a conflict, traced by the
        # Python, with its message; the Rust's alike but with none.
        rows = [
            Row((("x", 1),), 5, None, "x past 5"),
            Row((("x", -1),), -2, None, "x before 2"),
            Row((("$zero", 1),), 0, 0, "o"),
        ]
        with tracing.recording() as traces, tracing.requesting("first"):
            with self.assertRaises(ConstraintError):
                IntegerMetric(["$zero", "x"], rows).solve({"x": 1})
        python = comparison_pb2.PythonRun(traces=traces)
        (failure,) = [
            e.solve.failure for e in python.traces[0].events if e.HasField("solve")
        ]
        self.assertTrue(failure.message.startswith("contradictory geometry"))
        said = "lower: first not yet ported\n"

        def rust(edit: Callable[[trace_pb2.Failure], None]) -> compare.RustRun:
            trace = trace_pb2.Trace()
            trace.CopyFrom(python.traces[0])
            for event in trace.events:
                if event.HasField("solve"):
                    event.solve.failure.message = ""
                    edit(event.solve.failure)
            return compare.RustRun(3, b"", said, (trace,))

        # Its fields the Python's: the same, the text rendered from them.
        verdict = compare.compared(python, rust(lambda _: None))
        self.assertEqual(verdict.kind, "not yet", verdict.said)
        # A factor or a row's bound that only the text shows: differs.

        def factor(f: trace_pb2.Failure) -> None:
            f.conflict.factors.factors[0] = "2"

        def bound(f: trace_pb2.Failure) -> None:
            f.conflict.rows[0].lower = 6

        for edit in (factor, bound):
            with self.subTest(edit=edit.__name__):
                verdict = compare.compared(python, rust(edit))
                self.assertEqual(verdict.kind, "differs")
                self.assertIn("(solve) differs", verdict.said)
        # A Python message that its fields don't render: the comparison's
        # own fault, not a difference.
        odd = comparison_pb2.PythonRun()
        odd.CopyFrom(python)
        for event in odd.traces[0].events:
            if event.HasField("solve"):
                event.solve.failure.message += " and more"
        with self.assertRaises(compare.ComparisonFault):
            compare.compared(odd, rust(lambda _: None))

    def test_the_two_programs_exit_alike(self) -> None:
        python = _FILES.Rlocation(f"{_HERE}/lower")
        rust = _FILES.Rlocation(f"{_HERE}/lower_rust")
        assert python is not None and rust is not None
        unset = lowering_pb2.LoweringRequest(first=lowering_pb2.Request())
        with tempfile.TemporaryDirectory() as directory:
            environment = {
                **os.environ,
                **_FILES.EnvVars(),
                "BUILD_WORKING_DIRECTORY": directory,
            }
            for argv, given, status, words in (
                (["only-one"], b"", 2, ""),
                (["missing.binpb", "-"], b"", 4, ""),
                (["-", "-"], b"\xff", 1, ""),
                (
                    ["-", "-"],
                    b"",
                    1,
                    "lower: - is malformed: request: its kind (first, drawing, room "
                    "or needed_room) is unset",
                ),
                (
                    ["-", "-"],
                    unset.SerializeToString(),
                    1,
                    "lower: - is malformed: request.rules: unset",
                ),
            ):
                for program in (python, rust):
                    with self.subTest(
                        argv=argv, given=given, program=Path(program).name
                    ):
                        ran = subprocess.run(
                            [program, *argv],
                            input=given,
                            capture_output=True,
                            cwd=directory,
                            env=environment,
                            check=False,
                        )
                        self.assertEqual((ran.returncode, ran.stdout), (status, b""))
                        # The last line, as the Python's solver may log as
                        # it loads.
                        if words:
                            said = ran.stderr.decode().strip().splitlines()
                            self.assertEqual(said[-1], words)

    def test_lower_py_takes_a_result_name_as_long_as_the_rust(self) -> None:
        # mkstemp's temporary, 18 bytes past the name, within a file name's
        # 255 at a name of 237 bytes and past it at 238, as the Rust's
        # (lower_tests.rs), nothing left beside it.
        with tempfile.TemporaryDirectory() as directory:
            lower.written(Path(directory, "x" * 237), b"kept")
            with self.assertRaises(OSError) as failed:
                lower.written(Path(directory, "y" * 238), b"lost")
            self.assertEqual(failed.exception.errno, errno.ENAMETOOLONG)
            self.assertEqual([p.name for p in Path(directory).iterdir()], ["x" * 237])

    def test_a_write_past_the_file_size_limit_is_4(self) -> None:
        # Each program under a limit of one byte, its signal at its default,
        # as subprocess restores it: each writing the result of the request
        # that the reading refuses, and the Rust the trace of one that it
        # begins before it stops; each fails (4), not ended by the signal,
        # and leaves nothing beside the result. And the Rust under a limit
        # that its trace's header fits, past which the assembly's event
        # goes: it fails (4) at the event, leaving the trace begun.
        python = _FILES.Rlocation(f"{_HERE}/lower")
        rust = _FILES.Rlocation(f"{_HERE}/lower_rust")
        assert python is not None and rust is not None
        needed = next(
            r for r in _requests() if r.WhichOneof("request") == "needed_room"
        )
        entry = (_CORPUS / "refused.binpb").read_bytes()
        refused = lowering_corpus_pb2.CorpusEntry.FromString(entry).requests[0]

        def limited(size: int) -> Callable[[], None]:
            def limit() -> None:
                resource.setrlimit(resource.RLIMIT_FSIZE, (size, size))

            return limit

        for program, argv, request, size in (
            (python, ["-", "result.binpb"], refused, 1),
            (rust, ["-", "result.binpb"], refused, 1),
            (rust, ["--trace=traces", "-", "result.binpb"], needed, 1),
            (rust, ["--trace=traces", "-", "result.binpb"], needed, 64),
        ):
            with (
                self.subTest(program=Path(program).name, argv=argv, size=size),
                tempfile.TemporaryDirectory() as directory,
            ):
                ran = subprocess.run(
                    [program, *argv],
                    input=request.SerializeToString(),
                    capture_output=True,
                    cwd=directory,
                    env={
                        **os.environ,
                        **_FILES.EnvVars(),
                        "BUILD_WORKING_DIRECTORY": directory,
                    },
                    preexec_fn=limited(size),
                    check=False,
                )
                self.assertEqual(ran.returncode, 4, ran.stderr.decode())
                self.assertIn("lower: can't write ", ran.stderr.decode())
                self.assertEqual(
                    [p.name for p in Path(directory).iterdir() if p.is_file()], []
                )
                if size > 1:
                    # The header whole, and of the event what the limit
                    # takes.
                    written = Path(directory, "traces", "0.needed_room.binpb")
                    header = trace_pb2.Trace(entry="needed_room").SerializeToString()
                    self.assertEqual(written.read_bytes()[: len(header)], header)
                    self.assertEqual(written.stat().st_size, size)


if __name__ == "__main__":
    unittest.main()
