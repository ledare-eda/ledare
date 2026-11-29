"""lowering_requests_record.py's walk of a package's tests: each module
named `*_test` loaded, its tests' ids in its order, but a golden runner that
`_RUNNERS` names, a main script of no unittest cases, which the stick cases'
fixture goldens are (the review of !1660, where it stopped every full
recording); any other module of no tests refused, and a runner named but
gone."""

from __future__ import annotations

import sys
import tempfile
import unittest
from pathlib import Path

from framework_tests import lowering_requests_record as record

_PACKAGE = "walked_package"


class WalkTest(unittest.TestCase):
    def setUp(self) -> None:
        root = Path(tempfile.mkdtemp())
        package = root / _PACKAGE
        package.mkdir()
        (package / "__init__.py").write_text("")
        (package / "a_test.py").write_text(
            "import unittest\n\n\nclass ATest(unittest.TestCase):\n"
            "    def test_one(self) -> None:\n        pass\n"
        )
        (package / "golden_test.py").write_text("def main() -> None:\n    pass\n")
        (package / "helper.py").write_text("")
        sys.path.insert(0, str(root))
        self.addCleanup(sys.path.remove, str(root))
        for name in list(sys.modules):
            if name == _PACKAGE or name.startswith(_PACKAGE + "."):
                del sys.modules[name]

    def test_a_golden_runner_is_skipped_and_the_tests_are_walked(self) -> None:
        runners = frozenset({f"{_PACKAGE}.golden_test"})
        self.assertEqual(
            record._tests(_PACKAGE, runners), [f"{_PACKAGE}.a_test.ATest.test_one"]
        )

    def test_another_module_of_no_tests_is_refused(self) -> None:
        with self.assertRaisesRegex(
            ValueError, f"no tests found in '{_PACKAGE}.golden_test'"
        ):
            record._tests(_PACKAGE, frozenset())

    def test_a_runner_named_but_gone_is_refused(self) -> None:
        runners = frozenset({f"{_PACKAGE}.golden_test", f"{_PACKAGE}.gone_test"})
        with self.assertRaisesRegex(
            ValueError, f"no such golden runner in '{_PACKAGE}': {_PACKAGE}.gone_test"
        ):
            record._tests(_PACKAGE, runners)

    def test_the_stick_cases_runner_is_named(self) -> None:
        self.assertEqual(
            record._RUNNERS,
            frozenset({"ledare.layout.stick.cases.fixture_golden_test"}),
        )


if __name__ == "__main__":
    unittest.main()
