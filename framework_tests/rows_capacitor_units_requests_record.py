"""Records the lowering requests of rows/capacitor_units_check_test.py's
tests on each PDK, which `//framework_tests:lowering_requests_record`
leaves out, as it records the routing's packages and the test reads its PDK
from its command line: each test run as the base's test module wrote it,
given by its path, as the tests at this head are the drawing's lowering
cases' (draw/lowering_cases/capacitor_units_tests.rs), its DRC left out, as
it hands the lowering's program nothing, and each request that it hands
the program (`lowered.result_of`), in its order:

    git show <base>:ledare/layout/rows/capacitor_units_check_test.py \\
        > /tmp/capacitor_units_check_test.py
    bazel run //framework_tests:rows_capacitor_units_requests_record -- \\
        --tests=/tmp/capacitor_units_check_test.py --output=<dir>

Writes one `CorpusEntry` for each test that lowers and each PDK under
`<dir>/tests/`, named `ledare.layout.rows.capacitor_units_check_test.<pdk>.`
and the test's class and name, composing with a recording directory that
`lowering_requests_record` wrote. Step 17 deletes it with
`lowering_requests_record`."""

from __future__ import annotations

import argparse
import importlib.util
import os
import sys
import unittest
from collections.abc import Sequence
from pathlib import Path
from types import ModuleType
from typing import Any
from unittest import mock

from ledare.layout.routing.lowering import (
    lowering_corpus_pb2,
    lowering_pb2,
    recording,
)

_PREFIX = "ledare.layout.rows.capacitor_units_check_test"
_PDKS = ("gf180mcuD", "sky130A")


def _module(path: Path) -> ModuleType:
    """The base's capacitor_units_check_test.py, read from `path`."""
    spec = importlib.util.spec_from_file_location("capacitor_units_check_test", path)
    assert spec is not None and spec.loader is not None, path
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def _recorded(
    module: ModuleType, case: unittest.TestCase
) -> tuple[list[lowering_pb2.LoweringRequest], bool]:
    """The requests that `case` hands the program, in their order, its
    DRC left out, run in a suite of its own, so that its class is set up;
    and whether it ran, as a test of the other PDK's skips; it must pass."""

    def no_drc(*_: Any) -> dict[str, int]:
        return {}

    with recording.recording() as kept, mock.patch.object(module, "_drc", no_drc):
        result = unittest.TestResult()
        unittest.TestSuite([case]).run(result)
    assert result.wasSuccessful(), [*result.errors, *result.failures]
    return list(kept), not result.skipped


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument(
        "--tests", required=True, help="the base's capacitor_units_check_test.py"
    )
    parser.add_argument("--output", required=True, help="the entries' directory")
    args = parser.parse_args(argv)
    here = Path(os.environ.get("BUILD_WORKING_DIRECTORY", "."))
    module = _module(here / args.tests)
    tests_dir = here / args.output / "tests"
    tests_dir.mkdir(parents=True, exist_ok=True)
    checks = module.CapacitorUnitsCheckTest
    for pdk in _PDKS:
        setattr(module, "PDK", pdk)
        for name in [n for n in vars(checks) if n.startswith("test_")]:
            requests, ran = _recorded(module, checks(name))
            if not ran:
                print(f"{pdk} {name}: skipped")
                continue
            test_id = f"{_PREFIX}.{pdk}.CapacitorUnitsCheckTest.{name}"
            entry = lowering_corpus_pb2.CorpusEntry(name=test_id, requests=requests)
            (tests_dir / f"{test_id}.binpb").write_bytes(entry.SerializeToString())
            print(f"{test_id}: {len(requests)} requests")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
