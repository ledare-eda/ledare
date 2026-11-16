"""Records the lowering's requests as its callers make them, each case's an
entry (routing/lowering/lowering_corpus.proto's `CorpusEntry`), on demand;
nothing runs it in `//...`:

    bazel run //ic/framework_tests:lowering_requests_record -- --output=<dir>

The output's path is relative to where `bazel run` was invoked. Each
block's and variant's layout that lowers (lowering_requests.LAYOUTS),
drawn on each of its PDKs, is an entry `<dir>/<generator>.<parameters>_<pdk>.binpb`;
and each test of the lowering's and the pictures' packages, run in this
process, an entry of each that lowers, `<dir>/tests/<test's id>.binpb`,
failing ones included. Each request is the one that the caller's side hands
the program (routing/lowered.py's `result_of`), whole, so that it can be
given to `lower` as it is. It makes `<dir>`, and refuses one that exists."""

from __future__ import annotations

import argparse
import importlib
import os
import pkgutil
import sys
import unittest
from collections.abc import Sequence
from pathlib import Path

from ic.framework_tests import lowering_requests
from ic.ledare.layout.routing.lowering import (
    lowering_corpus_pb2,
    lowering_pb2,
    recording,
)

_LOWERING = "ic.ledare.layout.routing.lowering"
_PICTURES = "ic.ledare.layout.routing.pictures"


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


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument("--output", required=True, help="the entries' directory")
    args = parser.parse_args(argv)
    here = Path(os.environ.get("BUILD_WORKING_DIRECTORY", "."))
    return full(here / args.output)


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
