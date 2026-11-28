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
`lower` as it is. Note: a Python test that catches `ConstraintError` via
`assertRaises` without formatting `str(err)` (such as `lowered_test`'s
`test_a_most_gap_holds_a_column_on_a_pin_alone_by_the_pins_point`) leaves
`ConstraintError`'s lazy room thunk unevaluated; to record the full baseline
matching production `draw_lowering::lowered` (which always formats its refusal
words), force `str(err)` at the base commit when recording that case. It makes
`<dir>`, and refuses one that exists."""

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
# The tests outside the lowering's and stick/cases' packages that lower a
# `Layout` built in Python, each recorded for the parity gate of the Rust cases
# that it moves to (proposals/layout_in_rust.md, step 17).
_MODULES: tuple[str, ...] = ("ledare.layout.stick.expansion.lowered_test",)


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


def _load(name: str) -> list[str]:
    """The ids of every test under ``name`` (a module, class or test method).
    Raises ``ValueError`` if ``name`` cannot be imported, has discovery errors,
    or names no tests."""
    loader = unittest.TestLoader()
    try:
        suite = loader.loadTestsFromName(name)
    except Exception as err:
        raise ValueError(f"cannot load tests from {name!r}: {err}") from err
    if loader.errors:
        errors = "\n".join(str(err) for err in loader.errors)
        raise ValueError(f"failed to load tests from {name!r}:\n{errors}")
    ids = _ids(suite)
    if not ids:
        raise ValueError(f"no tests found in {name!r}")
    return ids


def _tests(package: str) -> list[str]:
    """The ids of every test of ``package``'s modules."""
    found = importlib.import_module(package)
    ids: list[str] = []
    for module in pkgutil.iter_modules(found.__path__, package + "."):
        if not module.name.endswith("_test"):
            continue
        ids.extend(_load(module.name))
    return ids


def _ids(suite: unittest.TestSuite) -> list[str]:
    ids: list[str] = []
    for test in suite:
        if isinstance(test, unittest.TestSuite):
            ids.extend(_ids(test))
        else:
            ids.append(test.id())
    return ids


def full(output: Path, *, only_module: str | None = None) -> int:
    """Write the full recording into ``output``, a new directory; the exit
    status. Where ``only_module`` is given, record only tests of that module."""
    if output.exists():
        print(f"{output} exists; give a new directory", file=sys.stderr)
        return 2
    try:
        if only_module is not None:
            tests = _load(only_module)
        else:
            tests = [
                test for package in (_LOWERING, _CASES) for test in _tests(package)
            ]
            for module in _MODULES:
                tests.extend(_load(module))
    except ValueError as err:
        print(err, file=sys.stderr)
        return 2
    (output / "tests").mkdir(parents=True)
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
        "--module",
        default=None,
        help="record only one test module by import path (optional)",
    )
    parser.add_argument(
        "--diagrams",
        nargs="+",
        default=[],
        help="the cases' diagrams, by their rlocation paths",
    )
    parser.add_argument(
        "--expansion-descriptors",
        default=None,
        help="rlocation path of expansion_test_descriptors for lowered_test",
    )
    parser.add_argument(
        "--expansion-fixtures",
        nargs="+",
        default=[],
        help="rlocation paths of lowered_test's fixtures",
    )
    parser.add_argument("--gf180mcuD", default=None)
    parser.add_argument("--sky130A", default=None)
    args, stick = parser.parse_known_args(argv)
    # The cases' files, as each of their tests is given them.
    from ledare.layout.stick.cases import fixture_goldens

    fixture_goldens.configured([*(f"--diagram={d}" for d in args.diagrams), *stick])
    if args.expansion_descriptors is not None:
        from ledare.layout.stick.expansion import lowered_test

        stick_flags: dict[str, str] = {}
        for item in stick:
            if "=" in item:
                k, v = item.split("=", 1)
                stick_flags[k] = v
        files: dict[str, str] = {
            "--descriptors": args.expansion_descriptors,
            "--stick_declarations": stick_flags["--stick-declarations"],
            "--stick_expand": stick_flags["--stick-expand"],
            "--pdk-descriptors": stick_flags["--pdk-descriptors"],
            "--gf180mcuD": args.gf180mcuD,
            "--sky130A": args.sky130A,
        }
        for path in args.expansion_fixtures:
            name = Path(path).name
            if name == "library.txtpb":
                files["--library"] = path
            else:
                files[f"--{Path(path).stem}"] = path
        lowered_test.FILES.update(files)
    here = Path(os.environ.get("BUILD_WORKING_DIRECTORY", "."))
    return full(here / args.output, only_module=args.module)


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
