"""Tests the comparison of the Python lowering with the Rust that replaces it
(compare.py): on the curated corpus whole, each request lowered both ways,
the one that the reading refuses the same and each of the others, which the
Rust stops at past its assembly, "not yet" by its entry, its first event,
the assembly's, the same, but a drawing's, which the port doesn't begin;
its cache read again under its key, rebuilt under another, whose directory
it removes, taking one removed already as removed, and a directory that is
no cache's refused, but for a marker half written; a run kept for one
request not read as another's at its place, and a cache of another key,
held at the same time, neither read nor written; a request whose Rust trace
so far is the Python's start, which is "not yet" until one event of the
Python's trace is changed by hand, or the Rust says more than that it
stops, writes a result or begins no trace of its entry; a result that is the
same until the Python's is changed by hand, a bug's both ways that is the
same only with the Python's traces, and a refusal in other words, each then
differing; and the two programs, the Python's and the Rust's, exiting alike
on a wrong command line, a request that isn't there and malformed ones, in
the same words, and on a write past the file-size limit (4), which leaves
nothing beside the result, the Rust's result and its trace's assembly event
among them, lower.py's at a result's name as long as the Rust's."""

from __future__ import annotations

import contextlib
import errno
import io
import os
import resource
import subprocess
import tempfile
import unittest
from collections.abc import Callable
from pathlib import Path
from unittest import mock

from python.runfiles import runfiles

from ic.ledare.layout.routing.lowering import (
    compare,
    lower,
    lowering_corpus_pb2,
    lowering_pb2,
    trace_pb2,
)


def _files() -> runfiles.Runfiles:
    found = runfiles.Create()
    assert found is not None, "the test's runfiles"
    return found


_FILES = _files()
_HERE = "_main/ic/ledare/layout/routing/lowering"
_CORPUS = Path(str(_FILES.Rlocation(f"{_HERE}/corpus_whole")))


# The curated corpus's request that the reading refuses (corpus.py's
# `CURATED`), by its line's start.
_REFUSED = "refused [0] first:"


def _requests() -> list[lowering_pb2.LoweringRequest]:
    found = []
    for path in sorted(_CORPUS.glob("*.binpb")):
        entry = lowering_corpus_pb2.CorpusEntry.FromString(path.read_bytes())
        found.extend(entry.requests)
    return found


def _compared(*argv: str) -> tuple[int, list[str]]:
    said = io.StringIO()
    with contextlib.redirect_stdout(said):
        status = compare.main([str(_CORPUS), *argv])
    return status, said.getvalue().splitlines()


class CompareTest(unittest.TestCase):
    def test_the_curated_corpus_is_the_same_as_far_as_the_rust_lowers_it(self) -> None:
        requests = _requests()
        with tempfile.TemporaryDirectory() as directory:
            cache = Path(directory, "cache")
            status, lines = _compared(f"--cache={cache}")
            self.assertEqual(status, 0, "\n".join(lines))
            self.assertRegex(lines[0], r"^the library's key [0-9a-f]{64}$")
            each = lines[1:-1]
            self.assertEqual(len(each), len(requests))
            # The request that the reading refuses, which the Rust lowers
            # whole; each of the others past its assembly, not yet, its
            # first event the same, the assembly's, but a drawing's, which
            # the port doesn't begin.
            entries = {"first": 0, "drawing": 0, "room_of": 0, "needed_room": 0}
            names = {"room": "room_of"}
            for line, request in zip(each, requests, strict=True):
                if line.startswith(f"{_REFUSED} "):
                    self.assertTrue(line.endswith(": same"), line)
                    continue
                kind = str(request.WhichOneof("request"))
                entry = names.get(kind, kind)
                same = 0 if entry == "drawing" else 1
                self.assertRegex(
                    line, rf": not yet: \w+: {same} of \d+ events the same$"
                )
                entries[entry] += 1
            by_entry = ", ".join(f"{e} {c}" for e, c in sorted(entries.items()) if c)
            self.assertEqual(
                lines[-1],
                f"{len(requests)} requests: 1 the same, 0 differ, 0 malformed, "
                f"{len(requests) - 1} not yet ({by_entry})",
            )
            made = lines[0].split()[-1]
            self.assertTrue((cache / made).is_dir())
            # Read again under its key: the Python doesn't run.
            with mock.patch.object(compare, "python_run", side_effect=AssertionError):
                self.assertEqual(_compared(f"--cache={cache}")[1][1:], lines[1:])
            # Under another, rebuilt, never read, and the other removed.
            (cache / made).rename(cache / "another")
            with mock.patch.object(
                compare, "python_run", wraps=compare.python_run
            ) as ran:
                self.assertEqual(_compared(f"--cache={cache}")[1][1:], lines[1:])
            self.assertEqual(ran.call_count, len(requests))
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
            self.assertEqual(cache.run("e", 0, requests[0]), first)
            with mock.patch.object(
                compare, "python_run", wraps=compare.python_run
            ) as ran:
                self.assertEqual(cache.run("e", 0, other), expected)
                self.assertEqual(cache.run("e", 0, other), expected)
            self.assertEqual(ran.call_count, 1)
            # A cache of another key, held at the same time: neither removes
            # the other's, and each reads and writes its own alone.
            again = compare.Cache(root, "j")
            self.assertTrue((root / "k" / "e" / "0.binpb").exists())
            with mock.patch.object(
                compare, "python_run", wraps=compare.python_run
            ) as ran:
                self.assertEqual(again.run("e", 0, other), expected)
            self.assertEqual(ran.call_count, 1)
            cache.run("e", 1, requests[0])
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
