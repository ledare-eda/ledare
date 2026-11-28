"""Records the lowering requests of notch_check_test.py's test on each PDK,
which `//framework_tests:lowering_requests_record` leaves out, as it records
the routing's packages and the test reads its PDK and tools from its
command line: the test run as the base's test module wrote it, given by its
path, with the base's notch_case.py, which it imports, given by its own, as
the test at this head is the drawing's lowering cases'
(draw/lowering_cases/notch_check_tests.rs); its DRC and LVS left out, as
they hand the lowering's program nothing; and each request that it hands
the program (`lowered.result_of`), in its order. It runs at a head that
holds it, of the base's two modules extracted to files, as the base holds
no recorder:

    # the base's two modules, extracted
    git show <base>:ledare/layout/routing/lowering/notch_check_test.py \\
        > /tmp/notch_check_test.py
    git show <base>:ledare/layout/routing/lowering/notch_case.py \\
        > /tmp/notch_case.py
    # at the head
    bazel run //framework_tests:notch_check_requests_record -- \\
        --tests=/tmp/notch_check_test.py --case=/tmp/notch_case.py \\
        --output=<dir>

Writes one `CorpusEntry` for each PDK under `<dir>/tests/`, named
`ledare.layout.routing.lowering.notch_check_test.<pdk>.` and the test's
class and name, composing with a recording directory that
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

_PREFIX = "ledare.layout.routing.lowering.notch_check_test"
_CASE = "ledare.layout.routing.lowering.notch_case"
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
) -> list[lowering_pb2.LoweringRequest]:
    """The requests that `case` hands the program, in their order, its DRC
    and LVS left out, and the tools' paths that they would read, run in a
    suite of its own; it must pass."""

    def no_drc(*_: Any) -> SimpleNamespace:
        return SimpleNamespace(violations=0)

    def no_lvs(*_: Any) -> SimpleNamespace:
        return SimpleNamespace(netlists_match=True, properties_match=True)

    with (
        recording.recording() as kept,
        mock.patch.object(module, "drc_check", SimpleNamespace(drc_report=no_drc)),
        mock.patch.object(module, "lvs_check", SimpleNamespace(lvs_report=no_lvs)),
        mock.patch.object(module, "runfile", Path),
    ):
        result = unittest.TestResult()
        unittest.TestSuite([case]).run(result)
    assert result.wasSuccessful(), [*result.errors, *result.failures]
    return list(kept)


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument("--tests", required=True, help="the base's notch_check_test.py")
    parser.add_argument("--case", required=True, help="the base's notch_case.py")
    parser.add_argument("--output", required=True, help="the entries' directory")
    args = parser.parse_args(argv)
    here = Path(os.environ.get("BUILD_WORKING_DIRECTORY", "."))
    _module(_CASE, here / args.case)
    module = _module("notch_check_test", here / args.tests)
    tests_dir = here / args.output / "tests"
    tests_dir.mkdir(parents=True, exist_ok=True)
    checks = module.NotchCheckTest
    with tempfile.TemporaryDirectory() as written:
        # The GDS and netlist files that the test writes, which no check
        # reads here.
        os.environ["TEST_UNDECLARED_OUTPUTS_DIR"] = written
        for pdk in _PDKS:
            setattr(module, "PDK", pdk)
            for name in [n for n in vars(checks) if n.startswith("test_")]:
                requests = _recorded(module, checks(name))
                test_id = f"{_PREFIX}.{pdk}.NotchCheckTest.{name}"
                entry = lowering_corpus_pb2.CorpusEntry(name=test_id, requests=requests)
                (tests_dir / f"{test_id}.binpb").write_bytes(entry.SerializeToString())
                print(f"{test_id}: {len(requests)} requests")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
