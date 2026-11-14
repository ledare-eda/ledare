"""Records the lowering's requests as its callers make them, each case's an
entry of the lowering's corpus (routing/lowering/lowering_corpus.proto), on
demand; nothing runs it in `//...`:

    bazel run //ic/framework_tests:lowering_requests_record -- --output=<dir>
    bazel run //ic/framework_tests:lowering_requests_record -- --curated \\
        --output=ic/ledare/layout/routing/lowering/corpus

The output's path is relative to where `bazel run` was invoked.

The full recording, without `--curated`: each block's and variant's layout
that lowers (lowering_requests.LAYOUTS), drawn on each of its PDKs, an entry
`<dir>/<generator>.<parameters>_<pdk>.binpb`; and each test of the
lowering's and the pictures' packages, run in this process, an entry of
each that lowers, `<dir>/tests/<test's id>.binpb`, failing ones included. It
makes `<dir>`, and refuses one that exists. It is for the port of the
lowering to Rust (proposals/lowering_in_rust.md), not checked in.

A recording compared, with `--compare=<dir>`: each request of each entry
in `<dir>` lowered through the program, as a process, and through the
library, here, counting those with the same result, those that differ, and
those that the program refuses as malformed (exit 1), as one that the
messages can't carry; it exits 1 where any differ.

The curated corpus, with `--curated`: the cases of routing/lowering/
corpus.py's `CURATED`, of Ledare's own tests and fixtures alone, so that it
depends on no block, each an entry `<dir>/<name>.binpb`, which it writes
over, each request's rules, the PDK's descriptor, its name alone, which
names the tree's descriptor (corpus.py's build step puts them back). It
refuses a case that makes no request, whose test fails, one of whose
requests the messages can't carry (lower.py's exit 1), whose results aren't
of the kinds that the case is there for, or whose rules aren't the tree's
descriptor, as where a test edits one, and a corpus over its most in all,
listing each entry's size, writing nothing then."""

from __future__ import annotations

import argparse
import importlib
import os
import pkgutil
import subprocess
import sys
import unittest
from collections.abc import Callable, Sequence
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from python.runfiles import runfiles

from ic.framework_tests import lowering_requests
from ic.ledare.layout.routing.lowering import (
    corpus,
    lower,
    lowering_corpus_pb2,
    lowering_pb2,
    messages,
    recording,
)
from ic.ledare.layout.routing.pictures import fixture_goldens
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.pdk import pdk_pb2

# The most that the curated corpus may hold, as its test checks it: what
# it holds, 392 KB, and some room.
MOST = 512 << 10

_LOWERING = "ic.ledare.layout.routing.lowering"
_PICTURES = "ic.ledare.layout.routing.pictures"

_BACK: dict[str, Callable[..., object]] = {
    "first": messages.request_of_message,
    "drawing": messages.drawing_of_message,
    "room": messages.room_request_of_message,
    "needed_room": messages.request_of_message,
}


def _ran(test: str) -> tuple[list[lowering_pb2.LoweringRequest], bool]:
    """The requests that the test ``test`` made, and whether it passed."""
    suite = unittest.defaultTestLoader.loadTestsFromName(test)
    result = unittest.TestResult()
    with recording.recording() as kept:
        suite.run(result)
    return list(kept), result.wasSuccessful()


def _drawn(family: str, name: str, pdk: str) -> list[lowering_pb2.LoweringRequest]:
    (fixture,) = (f for f in fixture_goldens.fixtures(family) if f.name == name)
    with recording.recording() as kept:
        fixture.drawn(pdk)
    return list(kept)


def _once(
    requests: Sequence[lowering_pb2.LoweringRequest],
) -> list[lowering_pb2.LoweringRequest]:
    """``requests``, each the first time that it is made: a test that asks
    the library and the program, or one case on several fixtures, makes
    the same request again, which the corpus needs once."""
    seen: set[bytes] = set()
    once: list[lowering_pb2.LoweringRequest] = []
    for request in requests:
        data = request.SerializeToString()
        if data not in seen:
            seen.add(data)
            once.append(request)
    return once


def _tree(entry: lowering_corpus_pb2.CorpusEntry) -> dict[str, pdk_pb2.Pdk]:
    """The tree's descriptor of each name that ``entry``'s requests' rules
    hold."""
    names = {
        first.rules.name
        for request in entry.requests
        for first in corpus.requests_of(request)
    }
    return {name: pdk_lib.load(name).descriptor for name in sorted(names)}


def _entry(name: str, requests: Sequence[lowering_pb2.LoweringRequest]) -> bytes:
    return lowering_corpus_pb2.CorpusEntry(
        name=name, requests=requests
    ).SerializeToString()


def curated(output: Path) -> int:
    """Write the curated corpus into ``output``; the exit status."""
    entries: dict[str, bytes] = {}
    refused: list[str] = []
    for case in corpus.CURATED:
        if case.test:
            requests, passed = _ran(case.test)
            if not passed:
                refused.append(f"{case.name}: its test {case.test} fails")
        else:
            requests = _drawn(*case.fixture, case.pdk)
        requests = _once(requests)
        if case.take:
            if max(case.take) >= len(requests):
                refused.append(f"{case.name}: it makes fewer requests than it takes")
            requests = [requests[i] for i in case.take if i < len(requests)]
        if not requests:
            refused.append(f"{case.name}: it makes no request")
        for i, request in enumerate(requests):
            which = request.WhichOneof("request")
            assert which is not None
            try:
                _BACK[which](getattr(request, which))
            except ValueError as error:
                refused.append(f"{case.name}: request {i} is malformed: {error}")
        found = tuple(corpus.outcome(lower.lowered(r)) for r in requests)
        if found != case.results:
            refused.append(
                f"{case.name}: its requests give {list(found)}, not "
                f"{list(case.results)}"
            )
        entry = lowering_corpus_pb2.CorpusEntry(name=case.name, requests=requests)
        try:
            entry = corpus.stripped(entry, _tree(entry))
        except ValueError as error:
            refused.append(str(error))
        entries[case.name] = entry.SerializeToString()
    if refused:
        print("\n".join(refused), file=sys.stderr)
        return 1
    total = sum(len(e) for e in entries.values())
    for name, data in entries.items():
        print(f"{name}: {len(data):,} bytes")
    print(f"in all: {total:,} bytes, of at most {MOST:,}")
    if total > MOST:
        print("over the corpus's most: nothing written", file=sys.stderr)
        return 1
    output.mkdir(parents=True, exist_ok=True)
    for stale in output.glob("*.binpb"):
        if stale.stem not in entries:
            stale.unlink()
    for name, data in entries.items():
        (output / f"{name}.binpb").write_bytes(data)
    return 0


def _tests(package: str) -> list[str]:
    """The ids of every test of ``package``'s modules."""
    found = importlib.import_module(package)
    ids: list[str] = []
    for module in pkgutil.iter_modules(found.__path__, package + "."):
        if not module.name.endswith("_test"):
            continue
        suite = unittest.defaultTestLoader.loadTestsFromName(module.name)
        ids.extend(_ids(suite))
    return ids


def _ids(suite: unittest.TestSuite) -> list[str]:
    ids: list[str] = []
    for test in suite:
        if isinstance(test, unittest.TestSuite):
            ids.extend(_ids(test))
        else:
            ids.append(test.id())
    return ids


def full(output: Path) -> int:
    """Write the full recording into ``output``, a new directory; the exit
    status."""
    if output.exists():
        print(f"{output} exists; give a new directory", file=sys.stderr)
        return 2
    (output / "tests").mkdir(parents=True)
    for target in lowering_requests.LAYOUTS:
        for pdk in target.pdks:
            name = f"{target.generator.partition(':')[2]}.{target.parameters}_{pdk}"
            with recording.recording() as kept:
                try:
                    lowering_requests.draw(target, pdk)
                except Exception as error:  # noqa: BLE001 - recorded all the same.
                    print(f"{name}: {type(error).__name__}: {error}", file=sys.stderr)
            (output / f"{name}.binpb").write_bytes(_entry(name, kept))
            print(f"{name}: {len(kept)} requests")
    for package in (_LOWERING, _PICTURES):
        for test in _tests(package):
            requests, _ = _ran(test)
            if requests:
                (output / "tests" / f"{test}.binpb").write_bytes(_entry(test, requests))
                print(f"{test}: {len(requests)} requests")
    return 0


def compare(recorded: Path) -> int:
    """Lower each request of each entry under ``recorded`` through the
    program, as a process, and through the library, here, and count those
    whose results are the same, those that differ, and those that the
    program refuses as malformed (exit 1), which the library can't read
    either; the exit status, 1 where any differ."""
    files = runfiles.Create()
    assert files is not None
    program = files.Rlocation("_main/ic/ledare/layout/routing/lowering/lower")
    assert program is not None
    environment = {**os.environ, **files.EnvVars()}
    same, differ, malformed = 0, 0, 0
    feeding = ThreadPoolExecutor(1)
    for path in sorted(recorded.rglob("*.binpb")):
        entry = lowering_corpus_pb2.CorpusEntry.FromString(path.read_bytes())
        for i, request in enumerate(entry.requests):
            ran = subprocess.Popen(
                [program, "-", "-"],
                stdin=subprocess.PIPE,
                stdout=subprocess.PIPE,
                stderr=subprocess.PIPE,
                env=environment,
            )
            # Given its request first, the program lowers at once with the
            # library.
            fed = feeding.submit(ran.communicate, request.SerializeToString())
            try:
                expected: lowering_pb2.Result | None = lower.lowered(request)
            except lower.Malformed:
                expected = None
            out, said = fed.result()
            if expected is None and ran.returncode == 1:
                malformed += 1
            elif (
                expected is not None
                and ran.returncode == 0
                and lowering_pb2.Result.FromString(out) == expected
            ):
                same += 1
            else:
                differ += 1
                print(
                    f"{entry.name} [{i}]: differs, exit {ran.returncode}: "
                    f"{said.decode()[-300:]}"
                )
    feeding.shutdown()
    print(f"{same} the same, {differ} differ, {malformed} malformed")
    return 1 if differ else 0


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument("--output", help="the entries' directory")
    parser.add_argument(
        "--curated", action="store_true", help="the curated corpus alone"
    )
    parser.add_argument(
        "--compare", help="a recording's directory, its requests lowered both ways"
    )
    args = parser.parse_args(argv)
    here = Path(os.environ.get("BUILD_WORKING_DIRECTORY", "."))
    if args.compare:
        return compare(here / args.compare)
    if not args.output:
        parser.error("--output or --compare is required")
    output = here / args.output
    return curated(output) if args.curated else full(output)


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
