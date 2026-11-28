"""Records the lowering requests of plate_reach_check_test.py's tests on each
PDK, which `//framework_tests:lowering_requests_record` leaves out, as it
records the routing's packages and the test reads its PDK from its command
line: each test run as the base's test module wrote it, given by its path,
with the base's plate_reach_case.py, which it imports, given by its own, as
the tests at this head are the drawing's lowering cases'
(draw/lowering_cases/plate_reach_check_tests.rs); its DRC left out, as it
hands the lowering's program nothing; and each request that it hands the
program (`lowered.result_of`), in its order. It runs at a head that holds
it, of the base's two modules extracted to files, as the base holds no
recorder:

    # the base's two modules, extracted
    git show <base>:ledare/layout/routing/lowering/plate_reach_check_test.py \\
        > /tmp/plate_reach_check_test.py
    git show <base>:ledare/layout/routing/lowering/plate_reach_case.py \\
        > /tmp/plate_reach_case.py
    # at the head
    bazel run //framework_tests:plate_reach_check_requests_record -- \\
        --tests=/tmp/plate_reach_check_test.py \\
        --case=/tmp/plate_reach_case.py --output=<dir>

Writes one `CorpusEntry` for each test that lowers and each PDK under
`<dir>/tests/`, named
`ledare.layout.routing.lowering.plate_reach_check_test.<pdk>.` and the
test's class and name, composing with a recording directory that
`lowering_requests_record` wrote. Step 17 deletes it with
`lowering_requests_record`."""

from __future__ import annotations

import argparse
import importlib.util
import os
import sys
import tempfile
import unittest
from collections.abc import Sequence
from pathlib import Path
from types import ModuleType, SimpleNamespace
from typing import Any
from unittest import mock

from ledare.layout.routing.lowering import (
    lowering_corpus_pb2,
    lowering_pb2,
    recording,
)

_PREFIX = "ledare.layout.routing.lowering.plate_reach_check_test"
_CASE = "ledare.layout.routing.lowering.plate_reach_case"
_PDKS = ("gf180mcuD", "sky130A")


def _module(name: str, path: Path) -> ModuleType:
    """The module `name`, read from `path` and set where an import finds it."""
    spec = importlib.util.spec_from_file_location(name, path)
    assert spec is not None and spec.loader is not None, path
    module = importlib.util.module_from_spec(spec)
    sys.modules[name] = module
    spec.loader.exec_module(module)
    return module


def _recorded(
    module: ModuleType, case: unittest.TestCase
) -> tuple[list[lowering_pb2.LoweringRequest], bool]:
    """The requests that `case` hands the program, in their order, its
    DRC left out, run in a suite of its own; and whether it ran, as a test
    of the other PDK's skips; it must pass."""

    def no_drc(*_: Any) -> SimpleNamespace:
        return SimpleNamespace(violations=0)

    checks = SimpleNamespace(drc_report=no_drc)
    with recording.recording() as kept, mock.patch.object(module, "drc_check", checks):
        result = unittest.TestResult()
        unittest.TestSuite([case]).run(result)
    assert result.wasSuccessful(), [*result.errors, *result.failures]
    return list(kept), not result.skipped


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument(
        "--tests", required=True, help="the base's plate_reach_check_test.py"
    )
    parser.add_argument("--case", required=True, help="the base's plate_reach_case.py")
    parser.add_argument("--output", required=True, help="the entries' directory")
    args = parser.parse_args(argv)
    here = Path(os.environ.get("BUILD_WORKING_DIRECTORY", "."))
    _module(_CASE, here / args.case)
    module = _module("plate_reach_check_test", here / args.tests)
    tests_dir = here / args.output / "tests"
    tests_dir.mkdir(parents=True, exist_ok=True)
    checks = module.PlateReachCheckTest
    with tempfile.TemporaryDirectory() as written:
        # The GDS files that the tests write, which no DRC reads here.
        os.environ["TEST_UNDECLARED_OUTPUTS_DIR"] = written
        for pdk in _PDKS:
            setattr(module, "PDK", pdk)
            for name in [n for n in vars(checks) if n.startswith("test_")]:
                requests, ran = _recorded(module, checks(name))
                if not ran:
                    print(f"{pdk} {name}: skipped")
                    continue
                test_id = f"{_PREFIX}.{pdk}.PlateReachCheckTest.{name}"
                entry = lowering_corpus_pb2.CorpusEntry(name=test_id, requests=requests)
                (tests_dir / f"{test_id}.binpb").write_bytes(entry.SerializeToString())
                print(f"{test_id}: {len(requests)} requests")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
