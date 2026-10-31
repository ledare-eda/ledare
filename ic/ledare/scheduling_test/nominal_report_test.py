"""The reports of a target whose spec checks leave out its Monte Carlo and
gradients' tests (`unsimulated`), as its check's action wrote them: the
nominal test's results alone, where the block's own report, of the same
spec, has every test's."""

import sys
import unittest

from ic.ledare.spec import reading

NOMINAL: list[str] = []
BLOCK: list[str] = []


class NominalReportTest(unittest.TestCase):
    def test_has_the_nominal_tests_results_alone(self) -> None:
        (report,) = reading.merge(reading.read(NOMINAL))
        self.assertEqual(report.block, "//ic/ledare/scheduling_test:nominal")
        self.assertEqual({m.test for m in report.measurements}, {"test_conditions"})
        self.assertEqual(list(report.errors), [])

    def test_the_blocks_has_every_tests(self) -> None:
        (report,) = reading.merge(reading.read(BLOCK))
        self.assertEqual(
            {m.test for m in report.measurements},
            {
                "test_conditions",
                "test_gradient",
                "test_gradient_grouped",
                "test_keyed_statistic",
                "test_shared_gradient",
                "test_shared_statistic",
                "test_statistic",
            },
        )


if __name__ == "__main__":
    # Each argument is a report's path in the runfiles: the variant's one
    # shard, then the block's two.
    NOMINAL, BLOCK = sys.argv[1:2], sys.argv[2:4]
    del sys.argv[1:]
    unittest.main()
