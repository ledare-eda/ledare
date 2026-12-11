# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A look's instances of its own of a fixture block (proposals/done/looks.md,
step 9), read without PyArrow, by the plots' package's dumps: the bench's
instance altered to measure at 40 degC, an instance written whole, and a
sample of a population of the altered instance. Its plan's listing says
that each of their sessions is in the block's check's first round, by its
request's digest and set of models, and its tables hold each call, its
condition as written and as the altered instance simulated it, and its
figure."""

import sys
import unittest

from ledare.spec.look.dumped import Dumps, located

DUMPS = Dumps("", "", "")
PLAN = ""


class InstancesTest(unittest.TestCase):
    def listing(self) -> list[str]:
        with open(located(PLAN), encoding="utf-8") as listing:
            return listing.read().splitlines()

    def test_the_plan_lists_each_call_and_the_check_plans_each_session(self) -> None:
        lines = self.listing()
        self.assertEqual(
            [line for line in lines if line.startswith("  call ")],
            [
                "  call warmer/0/warm/0",
                "  call written/0/own/0",
                # The second of the altered instance's population of 5, by
                # its place in it.
                "  call spread/0/spread/1",
            ],
        )
        sessions = sorted(
            line.split(" ", 4)[4] for line in lines if line.startswith("  session ")
        )
        # The altered instance at 40 degC and the one written whole measure
        # as the bench's instance does there: one session, the check's.
        self.assertEqual(
            sessions,
            [
                "(mismatch), of call spread/0/spread/1: in the block's check's first round too",
                "(ordinary), of calls warmer/0/warm/0, written/0/own/0: in the block's check's first round too",
            ],
        )

    def test_each_call_is_at_its_condition_as_written_and_as_simulated(self) -> None:
        calls = DUMPS.table("calls.arrow").records()
        self.assertEqual(
            [
                (
                    c["call"],
                    c["measure"],
                    c["temperature"],
                    c["simulated_temperature"],
                    c["seed"],
                    c["status"],
                )
                for c in calls
            ],
            [
                ('"warmer/0/warm/0"', '"warm"', "27.0", "40.0", "null", '"measured"'),
                ('"written/0/own/0"', '"own"', "40.0", "40.0", "null", '"measured"'),
                ('"spread/0/spread/1"', '"spread"', "27.0", "40.0", "2", '"measured"'),
            ],
        )

    def test_the_altered_and_the_written_instance_measure_alike(self) -> None:
        figures = {
            f["call"]: f["value"]
            for f in DUMPS.table("figures.arrow").records()
            if f["field"] == '"currents[\\"VA\\"]"'
        }
        self.assertEqual(
            sorted(figures),
            ['"spread/0/spread/1"', '"warmer/0/warm/0"', '"written/0/own/0"'],
        )
        # One session's operating point, so one figure, to the bit.
        self.assertEqual(figures['"warmer/0/warm/0"'], figures['"written/0/own/0"'])
        # The resistor's current at 40 degC, about 97 uA.
        self.assertAlmostEqual(float(figures['"warmer/0/warm/0"']), 97e-6, delta=3e-6)
        self.assertNotEqual(
            figures['"spread/0/spread/1"'], figures['"warmer/0/warm/0"']
        )


if __name__ == "__main__":
    # The tables' directory, the two dumps and the plan's script, each a
    # runfiles path: its listing is the text beside the script, of its stem,
    # which the script prints (ledare/look.bzl).
    DUMPS = Dumps(*sys.argv[1:4])
    PLAN = sys.argv[4].removesuffix(".sh") + ".txt"
    del sys.argv[1:]
    unittest.main()
