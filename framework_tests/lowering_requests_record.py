"""Records the lowering's requests as its callers make them, each case's an
entry (routing/lowering/lowering_corpus.proto's `CorpusEntry`), on demand;
nothing runs it in `//...`:

    bazel run //framework_tests:lowering_requests_record -- --output=<dir>

The output's path is relative to where `bazel run` was invoked. Each test
of the lowering's package and of Ledare's cases on Stick
(ledare/layout/stick/cases), run in this process, is an entry of each that
lowers, the cases' given the diagrams, Stick's programs and the drawing
program that the target's arguments give (fixture_goldens.configured),
`<dir>/tests/<test's id>.binpb`, failing ones included, and so is each
test of the routing's modules that `_MODULES` names, whose cases move to
the lowering's Rust cases. A case that a test
draws by the drawing program hands its requests within it, which runs
`lower` as its own process, and makes no entry. No block's layout of Python's lowers since the resistor-load
preamplifier, the last, draws from its stick diagram
(proposals/done/stick_blocks.md, step 5): a block's lowerings are its layout
actions'. Each request is the one that the caller's side hands the program
(routing/lowered.py's `result_of`), whole, so that it can be given to
`lower` as it is. It makes `<dir>`, and refuses one that exists."""

from __future__ import annotations

import argparse
import importlib
import os
import pkgutil
import sys
import unittest
from collections.abc import Sequence
from pathlib import Path

from ledare.layout.routing.lowering import (
    lowering_corpus_pb2,
    lowering_pb2,
    recording,
)

_LOWERING = "ledare.layout.routing.lowering"
_CASES = "ledare.layout.stick.cases"
# The routing's tests outside the lowering's package that lower a `Layout`
# built in Python, each recorded for the parity gate of the Rust cases that
# it moves to (proposals/layout_in_rust.md, step 17).
_MODULES = ("ledare.layout.routing.native_access_test",)


def _ran(test: str) -> tuple[list[lowering_pb2.LoweringRequest], bool]:
    """The requests that the test ``test`` made, and whether it passed."""
    suite = unittest.defaultTestLoader.loadTestsFromName(test)
    result = unittest.TestResult()
    with recording.recording() as kept:
        suite.run(result)
    return list(kept), result.wasSuccessful()


def _entry(name: str, requests: Sequence[lowering_pb2.LoweringRequest]) -> bytes:
    return lowering_corpus_pb2.CorpusEntry(
        name=name, requests=requests
    ).SerializeToString()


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
    tests = [test for package in (_LOWERING, _CASES) for test in _tests(package)]
    for module in _MODULES:
        tests.extend(_ids(unittest.defaultTestLoader.loadTestsFromName(module)))
    for test in tests:
        requests, _ = _ran(test)
        if requests:
            (output / "tests" / f"{test}.binpb").write_bytes(_entry(test, requests))
            print(f"{test}: {len(requests)} requests")
    return 0


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument("--output", required=True, help="the entries' directory")
    parser.add_argument(
        "--diagrams",
        nargs="+",
        default=[],
        help="the cases' diagrams, by their rlocation paths",
    )
    args, stick = parser.parse_known_args(argv)
    # The cases' files, as each of their tests is given them.
    from ledare.layout.stick.cases import fixture_goldens

    fixture_goldens.configured([*(f"--diagram={d}" for d in args.diagrams), *stick])
    here = Path(os.environ.get("BUILD_WORKING_DIRECTORY", "."))
    return full(here / args.output)


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
