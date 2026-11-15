"""The Python lowering and the Rust that replaces it, compared on a
recording's requests (proposals/lowering_in_rust.md, "Comparing"):

    bazel run //ic/ledare/layout/routing/lowering:compare -- <recording> \\
        [--cache=<dir>] [--jobs=<n>]

A recording is a directory of the lowering's corpus's entries
(lowering_corpus.proto), every `.binpb` under it, in the order of their
paths: the full one that //ic/framework_tests:lowering_requests_record
writes on demand, or the curated corpus whole (`:corpus_whole`). Each path is
relative to where `bazel run` was invoked.

Each request is lowered both ways: by the Python, in a process of its own,
through the program's own function (lower.py's `lowered`) within the
test-only hook's recording (tracing.py), which gives its result or its
refusal and the trace of each request of the lowering that it made; and by
the Rust program (`:lower_rust`, with `--trace`), as a process. Each
request has a process of its own on both sides, as the program has. The
solver's work, a double that the lowering sums and holds to its budget,
could differ in its last bits with what its process solved before, so that a
Python that lowered request after request in one process didn't give what
the program gives of each, until a patch of OR-Tools' made it independent of
that (third_party/ortools/README.md, "A solve's work and the solves before
it on its thread"). `--jobs` requests are lowered at a time on
each side (8 unless it says otherwise), the Python's by a pool of worker
processes, each of which lowers one request and exits (`Fresh`), and the
results are compared and printed in the recording's order. Each request is
then, and prints as:

- the same: the Rust wrote the Python's result, byte for byte, and its
  traces are the Python's, event for event; or both raised a bug's error
  (exit 3, no result), the Rust's traces the Python's up to it, whatever
  each says of it, a traceback and a panic's message;
- malformed: both refuse it, the Rust in the Python's words;
- not yet: the Rust stopped at an entry that it doesn't lower yet, saying
  only `lower: <entry> not yet ported` (exit 3) and writing no result, its
  last trace that entry's, and each of its traces so far is the Python's of
  the same place, as far as it goes; counted by entry;
- differs, saying where: anything else, a "not yet" whose traces so far
  aren't the start of the Python's among them.

A metric's call that fails with a conflict carries its fields in the trace,
and the Python's its text too, which the failures' formatter renders from
them (`ConstraintError`'s message); the Rust writes the fields alone, as it
writes no text that the formatter renders. So before comparing, each such
failure of the Rust's, with no message, gets the text that the formatter
renders of its own fields, its conflict's, its lead's and its notes, and
nothing of the Python's event; and each of the Python's is checked to be
what its own fields render, a fault of the comparison where it isn't,
which it reports as such, not as a difference.

The Python's runs are kept in the cache, `<recording>.python` unless
`--cache` names another: a directory for each key of the library, which
holds each request's run, a `PythonRun` (comparison.proto) at `<entry's
path>/<n>.binpb`, written whole or not at all, as lower.py writes a result,
with a SHA-256 of the request's bytes, so that a request changed at the
same place is run again, not read as its. The library's key, which it
prints, is a SHA-256 of the library as this program runs it, the Python
sources and the extensions of its runfiles under ic/ledare but its own
(compare.py and compare_main.py), and of how it runs them (`_HOW`), a process for each request, so that runs
made otherwise, as an earlier comparison made them all in one process,
aren't read as its. A
run reads and writes its own key's directory alone, which it holds under
a lock (`fcntl.flock`) as long as it runs, and removes each other key's
that no run holds, so that a run of another library, at the same time,
neither reads what this one wrote nor writes into its directory. A
directory that holds anything but is no cache's, which the cache marks, is
refused, so that nothing else is removed; what a run leaves as it marks
one, its marker half written, doesn't make it another's.

Its exit status: 0 where none differs, 1 where some do or the comparison
can't compare one, 2 for a wrong command line or a cache that it won't
write over."""

from __future__ import annotations

import argparse
import contextlib
import fcntl
import hashlib
import multiprocessing
import os
import re
import shutil
import subprocess
import sys
import tempfile
from collections import Counter, deque
from collections.abc import Iterator, Sequence
from concurrent.futures import Future, ProcessPoolExecutor, ThreadPoolExecutor
from dataclasses import dataclass
from pathlib import Path

from python.runfiles import runfiles

from ic.ledare.layout.routing.lowering import (
    comparison_pb2,
    failures,
    lower,
    lowering_corpus_pb2,
    lowering_pb2,
    metric,
    trace_pb2,
    tracing,
)

# The Rust program, by its place in the runfiles.
_PROGRAM = "_main/ic/ledare/layout/routing/lowering/lower_rust"

# The library's place in the runfiles, which the cache's key reads, and the
# comparison's own sources, which it doesn't.
_LIBRARY = "_main/ic/ledare"
_OWN = (
    "ic/ledare/layout/routing/lowering/compare.py",
    "ic/ledare/layout/routing/lowering/compare_main.py",
)

# How this program runs the library, which the cache's key reads too: a
# change of it makes other runs, which the cache doesn't read as its.
_HOW = b"each request lowered in a process of its own"

# The requests lowered at a time on each side, unless `--jobs` says
# otherwise.
_JOBS = 8

# All that the Rust says where it doesn't lower an entry yet.
_NOT_YET = re.compile(r"lower: (first|drawing|room_of|needed_room) not yet ported\n")

# What the Rust says before a malformed request's refusal, its request read
# from stdin.
_MALFORMED = "lower: - is malformed: "


@dataclass(frozen=True)
class RustRun:
    """What the Rust program gave of a request: its exit status, its
    stdout, its stderr, and its traces, in the order in which they began."""

    status: int
    out: bytes
    said: str
    traces: tuple[trace_pb2.Trace, ...]


@dataclass(frozen=True)
class Verdict:
    """How a request compared: "same", "malformed", "not yet" or "differs";
    the entry that the Rust doesn't lower yet, for "not yet"; and what to
    say of it."""

    kind: str
    entry: str = ""
    said: str = ""


def key() -> str:
    """The cache's key: a SHA-256 of how this program runs the library
    (`_HOW`) and of the library as it runs it, each file of its runfiles
    under ic/ledare, its Python sources and its extensions, by its path and
    its bytes, in the order of their paths, but this program's own
    sources."""
    digest = hashlib.sha256(_HOW + b"\0")
    for name, path in sorted(_library()):
        digest.update(name.encode() + b"\0")
        digest.update(path.read_bytes())
    return digest.hexdigest()


def _library() -> Iterator[tuple[str, Path]]:
    """Each file of the runfiles under ic/ledare that the key reads, by its
    path under `_main`, and where it is: from the runfiles' directory, or
    from their manifest where there is none."""
    files = runfiles.Create()
    assert files is not None, "the program's runfiles"
    found = files.EnvVars()
    directory = found.get("RUNFILES_DIR", "")
    if directory:
        root = Path(directory, _LIBRARY)
        for path in root.rglob("*"):
            name = str(path.relative_to(Path(directory, "_main")))
            if path.is_file() and _read(name):
                yield name, path
        return
    with open(found["RUNFILES_MANIFEST_FILE"]) as manifest:
        for line in manifest:
            name, _, target = line.rstrip("\n").partition(" ")
            if name.startswith(_LIBRARY + "/") and target:
                name = name.removeprefix("_main/")
                if _read(name):
                    yield name, Path(target)


def _read(name: str) -> bool:
    return name not in _OWN and name.endswith((".py", ".so"))


def digest(request: lowering_pb2.LoweringRequest) -> bytes:
    """A SHA-256 of ``request``'s bytes, as both programs read them."""
    return hashlib.sha256(request.SerializeToString()).digest()


def python_run(request: lowering_pb2.LoweringRequest) -> comparison_pb2.PythonRun:
    """What the Python gives of ``request``, as the program does, with the
    trace of each request of the lowering that it made, and the request's
    digest, which a run is kept for."""
    run = comparison_pb2.PythonRun(request=digest(request))
    with tracing.recording() as traces:
        try:
            run.result = lower.lowered(request).SerializeToString()
        except lower.Malformed as error:
            run.malformed = str(error)
        except Exception as error:  # noqa: BLE001 - a bug's, kept as one.
            run.bug = f"{type(error).__name__}: {error}"
        except BaseException as error:
            # A Rust panic of an extension's, a bug's too (`lower.panicked`).
            if not lower.panicked(error):
                raise
            run.bug = f"{type(error).__name__}: {error}"
    run.traces.extend(traces)
    return run


def _fresh(given: bytes) -> tuple[int, bytes]:
    """What the Python gives of the request whose bytes are ``given``
    (`python_run`), in a worker process of `Fresh`'s, which lowers it alone
    and exits: the process's id, and the run's bytes."""
    run = python_run(lowering_pb2.LoweringRequest.FromString(given))
    return os.getpid(), run.SerializeToString()


class Fresh:
    """The Python's runs of requests, each in a process of its own, as the
    program lowers a request: a pool of ``jobs`` worker processes, each
    started anew, as the program is (``spawn``), and lowering one request
    before it exits. ``processes`` holds the id of each run's process, in
    the order in which the runs were read."""

    def __init__(self, jobs: int) -> None:
        self._pool = ProcessPoolExecutor(
            jobs,
            mp_context=multiprocessing.get_context("spawn"),
            max_tasks_per_child=1,
        )
        self.processes: list[int] = []

    def run(
        self, request: lowering_pb2.LoweringRequest
    ) -> Future[comparison_pb2.PythonRun]:
        """The Python's run of ``request``, to come."""
        found: Future[comparison_pb2.PythonRun] = Future()

        def done(ran: Future[tuple[int, bytes]]) -> None:
            try:
                process, run = ran.result()
            except BaseException as error:  # noqa: BLE001 - passed on whole.
                found.set_exception(error)
                return
            self.processes.append(process)
            found.set_result(comparison_pb2.PythonRun.FromString(run))

        self._pool.submit(_fresh, request.SerializeToString()).add_done_callback(done)
        return found

    def close(self) -> None:
        """Stop the pool: the runs not begun dropped, those begun awaited."""
        self._pool.shutdown(cancel_futures=True)


def rust_run(program: str, request: lowering_pb2.LoweringRequest) -> RustRun:
    """What the Rust program gives of ``request``, given on its stdin, its
    result on its stdout, with its traces."""
    with tempfile.TemporaryDirectory() as directory:
        ran = subprocess.run(
            [program, f"--trace={directory}", "-", "-"],
            input=request.SerializeToString(),
            capture_output=True,
            check=False,
        )
        traces = sorted(Path(directory).glob("*.binpb"), key=_place)
        found = tuple(trace_pb2.Trace.FromString(t.read_bytes()) for t in traces)
    said = ran.stderr.decode(errors="replace")
    return RustRun(ran.returncode, ran.stdout, _unprobed(said), found)


# What OR-Tools writes on stderr where it finds itself in a test, as the
# Rust program does under compare_test, with absl's log unset: its warning
# that the log isn't set up, and its probe's line (ortools/util/
# testing_utils.cc's `UncachedProbablyRunningInsideUnitTest`), each of which
# a run outside a test writes none of. Whole lines, each of the probe's
# three messages word for word, only absl's prefix varying: the date and
# time (its seconds since the epoch where absl's log isn't set up, as
# "I0000 00:00:1794702409.006033"), the thread and the line.
_PROBED = re.compile(
    r"^(?:WARNING: All log messages before absl::InitializeLog\(\) is called are "
    r"written to STDERR"
    r"|I\d{4} \d{2}:\d{2}:\d+\.\d{6} +\d+ testing_utils\.cc:\d+\] "
    r"(?:'TEST_TMPDIR' environment variable exists and is non-empty"
    r"|ProgramInvocationName\(\) ends with '_test'"
    r"|ProgramInvocationName\(\) contains '_test\.runfiles/'\.))\n",
    re.MULTILINE,
)


def _unprobed(said: str) -> str:
    """``said`` without what OR-Tools writes where it finds itself in a
    test (`_PROBED`)."""
    return _PROBED.sub("", said)


def _place(path: Path) -> int:
    """A trace's place among a request's, which its name begins with."""
    return int(path.name.split(".", 1)[0])


class ComparisonFault(Exception):
    """A fault of the comparison's own: a Python trace's conflict whose
    message isn't what the failures' formatter renders of its fields, so
    that rendering the Rust's from its fields wouldn't compare them."""


# The calls of a metric's whose event may hold a failure.
_CALLS = ("solve", "minimum", "anchored", "conflict")


def _row(row: trace_pb2.Row) -> metric.Row:
    return metric.Row(
        tuple(
            (t.variable, int(t.wide) if t.wide else t.coefficient) for t in row.terms
        ),
        row.lower,
        row.upper if row.HasField("upper") else None,
        row.reason,
        tuple(row.names),
        row.unit,
        row.source,
    )


def rendered(failure: trace_pb2.Failure) -> str:
    """The message of a conflict's failure as the failures' formatter
    renders it from the failure's fields alone (`ConstraintError`'s
    message): its conflict described after its lead, then its notes."""
    held = failure.conflict
    conflict = metric.Conflict(
        tuple(_row(r) for r in held.rows),
        held.grid,
        tuple(int(f) for f in held.factors.factors)
        if held.HasField("factors")
        else None,
        held.of,
        held.stopped,
        held.off_grid,
        held.chooses,
    )
    lead = failures.LEADS[failure.lead]  # ty: ignore[invalid-argument-type]
    return "\n".join((conflict.describe(None, lead), *failure.notes))


def _conflicts(
    traces: Sequence[trace_pb2.Trace],
) -> Iterator[trace_pb2.Failure]:
    """Each failure of a metric's call in ``traces`` that holds a conflict
    and no kind, whose message the formatter renders from its conflict."""
    for trace in traces:
        for event in trace.events:
            kind = event.WhichOneof("kind")
            if kind not in _CALLS:
                continue
            call = getattr(event, kind)
            if call.WhichOneof("result") != "failure":
                continue
            failure = call.failure
            if (
                failure.kind == trace_pb2.Failure.CONSTRAINT
                and failure.HasField("conflict")
                and not failure.held
            ):
                yield failure


def _checked(python: Sequence[trace_pb2.Trace]) -> None:
    """Each of the Python's conflicts' messages held to what its own fields
    render: else the comparison's fault (`ComparisonFault`)."""
    for failure in _conflicts(python):
        if rendered(failure) != failure.message:
            raise ComparisonFault(
                "a conflict's message isn't what its fields render:\n"
                f"  its message: {failure.message!r}\n"
                f"  its fields': {rendered(failure)!r}"
            )


def _rendered(rust: Sequence[trace_pb2.Trace]) -> tuple[trace_pb2.Trace, ...]:
    """The Rust's traces, each conflict's empty message filled with what
    its own fields render."""
    found = []
    for trace in rust:
        copied = trace_pb2.Trace()
        copied.CopyFrom(trace)
        for failure in _conflicts([copied]):
            if not failure.message:
                failure.message = rendered(failure)
        found.append(copied)
    return tuple(found)


def compared(python: comparison_pb2.PythonRun, rust: RustRun) -> Verdict:
    """How the Rust's run of a request compares with the Python's, each of
    the Rust's conflicts' messages rendered from its fields, the Python's
    held to its own (`ComparisonFault`)."""
    _checked(python.traces)
    rust = RustRun(rust.status, rust.out, rust.said, _rendered(rust.traces))
    outcome = python.WhichOneof("outcome")
    said = rust.said.strip()
    stopped = _NOT_YET.fullmatch(rust.said)
    if (
        stopped
        and rust.status == lower.BUG
        and not rust.out
        and rust.traces
        and rust.traces[-1].entry == stopped[1]
    ):
        entry = stopped[1]
        apart = _prefix(python.traces, rust.traces)
        if apart:
            return Verdict("differs", entry, f"stopped at {entry}: {apart}")
        events = sum(len(t.events) for t in rust.traces)
        of = sum(len(t.events) for t in python.traces)
        return Verdict("not yet", entry, f"{entry}: {events} of {of} events the same")
    if outcome == "malformed":
        if rust.status == lower.MALFORMED and said == _MALFORMED + python.malformed:
            return Verdict("malformed")
        return Verdict(
            "differs",
            said=f"the Python refuses it ({python.malformed}); the Rust: exit "
            f"{rust.status}, {said[-300:]}",
        )
    if outcome == "bug":
        if rust.status != lower.BUG or rust.out:
            return Verdict(
                "differs",
                said=f"the Python raised {python.bug}; the Rust: exit {rust.status}",
            )
        apart = _prefix(python.traces, rust.traces, whole=True)
        if apart:
            return Verdict(
                "differs", said=f"a bug's both ways ({python.bug}), but {apart}"
            )
        return Verdict("same", said=f"a bug's both ways: {python.bug}")
    if rust.status != 0:
        return Verdict("differs", said=f"the Rust: exit {rust.status}, {said[-300:]}")
    if rust.out != python.result:
        return Verdict(
            "differs",
            said=f"the results differ: {len(rust.out)} bytes, the Python's "
            f"{len(python.result)}",
        )
    apart = _prefix(python.traces, rust.traces, whole=True)
    if apart:
        return Verdict("differs", said=apart)
    return Verdict("same")


def _prefix(
    python: Sequence[trace_pb2.Trace],
    rust: Sequence[trace_pb2.Trace],
    whole: bool = False,
) -> str:
    """Where the Rust's traces aren't the start of the Python's, each of the
    Python's of its place, as far as it goes; or, ``whole``, the Python's;
    "" where they are."""
    if len(rust) > len(python) or (whole and len(rust) != len(python)):
        return f"{len(rust)} traces, the Python's {len(python)}"
    for n, (given, expected) in enumerate(zip(rust, python, strict=False)):
        if given.entry != expected.entry:
            return f"trace {n} of {given.entry!r}, the Python's of {expected.entry!r}"
        if len(given.events) > len(expected.events) or (
            whole and len(given.events) != len(expected.events)
        ):
            return (
                f"trace {n}: {len(given.events)} events, the Python's "
                f"{len(expected.events)}"
            )
        for i, (event, wrote) in enumerate(
            zip(given.events, expected.events, strict=False)
        ):
            if event != wrote:
                kind = wrote.WhichOneof("kind")
                return f"trace {n}, event {i} ({kind}) differs"
    return ""


# The file that marks a directory as the comparison's cache, and what it
# says.
_MARK = "CACHE"
_MARKED = (
    b"compare.py's cache: the Python's runs, in a directory by the library's key\n"
)


def _marking(name: str) -> bool:
    """Whether ``name`` is the marker half written (lower.py's `written`),
    as a run that marks the directory, or was ended as it did, leaves it,
    before the marker itself."""
    return name.startswith(f".{_MARK}.") and name.endswith(".partial")


class Cache:
    """The Python's runs of a recording's requests, kept under ``root`` in
    the directory of the key of the library that made them, ``made``,
    which it holds as long as it lives (the module's docstring)."""

    def __init__(self, root: Path, made: str) -> None:
        self.root = root
        self.key = made
        mark = root / _MARK
        if (
            root.exists()
            and not mark.exists()
            and any(not _marking(p.name) for p in root.iterdir())
        ):
            raise ValueError(f"{root}: holds what is no cache's; give another")
        root.mkdir(parents=True, exist_ok=True)
        if not mark.exists():
            lower.written(mark, _MARKED)
        # This key's directory, held, shared with any other run of the same
        # library, so that no run of another prunes it; waiting for one
        # that prunes it now.
        self._held = open(root / f"{made}.lock", "a")
        fcntl.flock(self._held, fcntl.LOCK_SH)
        self.directory = root / made
        for other in sorted(root.iterdir()):
            if other.is_dir() and other.name != made:
                self._prune(other)

    def close(self) -> None:
        """Release this key's directory, which another run may then remove."""
        self._held.close()

    def _prune(self, other: Path) -> None:
        """``other``, another key's directory, removed where no run holds
        it; its lock's file stays, so that a run that waits for it holds
        the file that the next run of its key locks."""
        with open(self.root / f"{other.name}.lock", "a") as lock:
            try:
                fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
            except BlockingIOError:
                return  # A run of its key's, which holds it.
            # Gone where another run removed it first, as each run lists
            # the directories before it locks one.
            with contextlib.suppress(FileNotFoundError):
                shutil.rmtree(other)

    def kept(
        self, entry: str, n: int, request: lowering_pb2.LoweringRequest
    ) -> comparison_pb2.PythonRun | None:
        """The Python's run of an entry's ``n``th request as kept, where it
        was kept for this request, else None."""
        path = self.directory / entry / f"{n}.binpb"
        if path.exists():
            kept = comparison_pb2.PythonRun.FromString(path.read_bytes())
            if kept.request == digest(request):
                return kept
        return None

    def keep(self, entry: str, n: int, run: comparison_pb2.PythonRun) -> None:
        """``run`` kept as the Python's of an entry's ``n``th request."""
        path = self.directory / entry / f"{n}.binpb"
        path.parent.mkdir(parents=True, exist_ok=True)
        lower.written(path, run.SerializeToString())


@dataclass(frozen=True)
class _Pending:
    """A request under way: its entry's name, its place there, its kind,
    the Python's run, as kept or to come, and the Rust's, to come."""

    name: str
    n: int
    kind: str
    python: comparison_pb2.PythonRun | Future[comparison_pb2.PythonRun]
    rust: Future[RustRun]


def main(argv: Sequence[str]) -> int:
    """Compare the two lowerings on the recording that ``argv`` names, and
    return the exit status."""
    parser = argparse.ArgumentParser(
        prog="compare",
        description="Compare the Python lowering with the Rust's (compare.py).",
        allow_abbrev=False,
    )
    parser.add_argument("recording", help="a directory of the corpus's entries")
    parser.add_argument("--cache", help="the Python's runs, <recording>.python")
    parser.add_argument(
        "--jobs",
        type=int,
        default=_JOBS,
        help=f"the requests lowered at a time on each side, {_JOBS}",
    )
    try:
        args = parser.parse_args(argv)
    except SystemExit as exit:
        return lower.USAGE if exit.code else 0
    if args.jobs < 1:
        print(f"compare: --jobs={args.jobs} is no count of jobs", file=sys.stderr)
        return lower.USAGE
    here = Path(os.environ.get("BUILD_WORKING_DIRECTORY", "."))
    recorded = here / args.recording
    if not recorded.is_dir():
        print(f"compare: {recorded} is no directory", file=sys.stderr)
        return lower.USAGE
    made = key()
    print(f"the library's key {made}")
    root = (
        here / args.cache
        if args.cache
        else recorded.with_name(recorded.name + ".python")
    )
    try:
        cache = Cache(root, made)
    except ValueError as error:
        print(f"compare: {error}", file=sys.stderr)
        return lower.USAGE
    files = runfiles.Create()
    assert files is not None, "the program's runfiles"
    program = files.Rlocation(_PROGRAM)
    assert program is not None, "the Rust program"
    found: Counter[str] = Counter()
    not_yet: Counter[str] = Counter()

    def report(pending: _Pending) -> None:
        """``pending`` compared, once both of its runs are in, and printed;
        the Python's kept where it was made."""
        python = pending.python
        if isinstance(python, Future):
            python = python.result()
            cache.keep(pending.name, pending.n, python)
        try:
            verdict = compared(python, pending.rust.result())
        except ComparisonFault as fault:
            verdict = Verdict("a fault of the comparison", said=str(fault))
        found[verdict.kind] += 1
        if verdict.kind == "not yet":
            not_yet[verdict.entry] += 1
        said = f": {verdict.said}" if verdict.said else ""
        print(f"{pending.name} [{pending.n}] {pending.kind}: {verdict.kind}{said}")

    fresh = Fresh(args.jobs)
    running = ThreadPoolExecutor(args.jobs)
    # The requests under way, in the recording's order, as many as keep
    # each side's jobs busy while the first of them is awaited.
    window: deque[_Pending] = deque()
    try:
        for path in sorted(recorded.rglob("*.binpb")):
            name = str(path.relative_to(recorded).with_suffix(""))
            entry = lowering_corpus_pb2.CorpusEntry.FromString(path.read_bytes())
            for n, request in enumerate(entry.requests):
                kept = cache.kept(name, n, request)
                window.append(
                    _Pending(
                        name,
                        n,
                        str(request.WhichOneof("request")),
                        kept if kept is not None else fresh.run(request),
                        running.submit(rust_run, program, request),
                    )
                )
                if len(window) > 2 * args.jobs:
                    report(window.popleft())
        while window:
            report(window.popleft())
    finally:
        fresh.close()
        running.shutdown(cancel_futures=True)
        cache.close()
    by_entry = ", ".join(f"{e} {c}" for e, c in sorted(not_yet.items()))
    faults = found["a fault of the comparison"]
    if faults:
        print(f"COMPARISON FAULT: {faults} requests the comparison can't compare")
    print(
        f"{sum(found.values())} requests: {found['same']} the same, "
        f"{found['differs']} differ, {found['malformed']} malformed, "
        f"{found['not yet']} not yet ({by_entry or 'none'})"
    )
    return 1 if found["differs"] or faults else 0
