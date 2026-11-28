"""Records the lowering requests of routing/lowering's requests_test.py's
`PathsTest`, which `//framework_tests:lowering_requests_record` leaves out,
as `ProgramChecks.program` hands the program its requests directly rather
than by `lowered.result_of`: each of its tests run as the base's test
module wrote it, on the base's checks (request_checks.py), each given by
its path, as the tests at this head are the drawing's lowering cases'
(draw/lowering_cases/paths_tests.rs) and this head's checks hold neither
`StatedBackChecks` nor the stated-back reports that the base's module
reads, and each request that it hands the program, by either way, in its
order:

    git show <base>:ledare/layout/routing/lowering/requests_test.py > /tmp/requests_test.py
    git show <base>:ledare/layout/routing/lowering/request_checks.py > /tmp/request_checks.py
    bazel run //framework_tests:routing_paths_requests_record -- \\
        --tests=/tmp/requests_test.py --checks=/tmp/request_checks.py --output=<dir>

Writes one `CorpusEntry` for each of its tests under `<dir>/tests/`,
composing with a recording directory that `lowering_requests_record` wrote
at the base. Step 17 deletes it with `lowering_requests_record`."""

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
    messages,
    recording,
)
from ledare.layout.routing.lowering import request_checks as head_checks

_PREFIX = "ledare.layout.routing.lowering.requests_test.PathsTest"
_CHECKS = "ledare.layout.routing.lowering.request_checks"


def _module(name: str, path: Path) -> ModuleType:
    """The module `name` read from `path`, installed under its name and as
    its package's attribute, so that a module read after it that imports
    `name`, or it from its package, takes it."""
    spec = importlib.util.spec_from_file_location(name, path)
    assert spec is not None and spec.loader is not None, path
    module = importlib.util.module_from_spec(spec)
    sys.modules[name] = module
    package, _, attribute = name.rpartition(".")
    if package:
        setattr(importlib.import_module(package), attribute, module)
    spec.loader.exec_module(module)
    return module


def _recorded(
    checks: ModuleType, case: unittest.TestCase
) -> list[lowering_pb2.LoweringRequest]:
    """The requests that `case` hands the program, by `lowered.result_of`
    and by the base's `ProgramChecks.program`, in their order; the test must
    pass. The base's runs this head's, the same, as the runfiles find the
    program for a module that they hold, which the base's isn't."""
    handed = head_checks.ProgramChecks.program
    with recording.recording() as kept:

        def program(self: Any, entry: str, request: Any) -> Any:
            message = lowering_pb2.LoweringRequest()
            getattr(message, entry).CopyFrom(messages.message_of(request))
            kept.append(message)
            return handed(self, entry, request)

        with mock.patch.object(checks.ProgramChecks, "program", program):
            result = unittest.TestResult()
            case.run(result)
    assert result.wasSuccessful(), [*result.errors, *result.failures]
    return list(kept)


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument("--tests", required=True, help="the base's requests_test.py")
    parser.add_argument("--checks", required=True, help="the base's request_checks.py")
    parser.add_argument("--output", required=True, help="the entries' directory")
    args = parser.parse_args(argv)
    here = Path(os.environ.get("BUILD_WORKING_DIRECTORY", "."))
    checks = _module(_CHECKS, here / args.checks)
    paths = _module("requests_test", here / args.tests).PathsTest
    tests_dir = here / args.output / "tests"
    tests_dir.mkdir(parents=True, exist_ok=True)
    for name in [n for n in vars(paths) if n.startswith("test_")]:
        test_id = f"{_PREFIX}.{name}"
        requests = _recorded(checks, paths(name))
        entry = lowering_corpus_pb2.CorpusEntry(name=test_id, requests=requests)
        (tests_dir / f"{test_id}.binpb").write_bytes(entry.SerializeToString())
        print(f"{test_id}: {len(requests)} requests")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
