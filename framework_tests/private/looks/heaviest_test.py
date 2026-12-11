# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Leg 6 of the looks proposal's worked exploration, its first half, "Read
what sign-off simulated" (proposals/done/looks.md, step 7): the StrongARM's
activity `positive_at_0_8_of_supply` at ff on gf180mcuD, out of its
electromigration pool, read without PyArrow. A row for each condition of
the block's use at ff, the conditions that differ only in their passive
corner one stored entry and one plot; each plot stored from two of its
greatest steps before its last period; the current into M1's drain, an
input NMOS's, into the terminal while it conducts; and `<name>_plan`'s
listing of the same calls, each with its stored entry."""

import re
import sys
import unittest
from collections import defaultdict
from pathlib import Path

from ledare.spec.look.dumped import Dumps, located

DUMPS = Dumps("", "", "")
PLAN = ""

ACTIVITY = "positive_at_0_8_of_supply"

# The passive corners and supplies of the StrongARM's use on gf180mcuD.
PASSIVE = {'"tt"', '"ll"', '"hh"', '"hl"', '"lh"'}
SUPPLIES = {"0.9", "1.0", "1.1"}


class HeaviestTest(unittest.TestCase):
    def test_a_row_for_each_condition_of_the_use_at_ff(self) -> None:
        calls = DUMPS.table("calls.arrow").records()
        self.assertEqual(len(calls), 15)
        self.assertEqual({c["activity"] for c in calls}, {f'"{ACTIVITY}"'})
        self.assertEqual({c["pool"] for c in calls}, {'"electromigration"'})
        self.assertEqual({c["corner"] for c in calls}, {'"ff"'})
        self.assertEqual({c["temperature"] for c in calls}, {"125.0"})
        # Each passive corner at each supply, once.
        self.assertEqual(
            sorted((c["passive_corner"], c["supply"]) for c in calls),
            sorted((passive, supply) for passive in PASSIVE for supply in SUPPLIES),
        )
        # Each call is its condition's place among the pool's of the
        # activity, and its stored entry simulated it at its own passive
        # corner.
        for call in calls:
            self.assertRegex(call["call"], rf'^"{ACTIVITY}/\d+"$')
            self.assertEqual(call["simulated_passive_corner"], '"tt"')
            self.assertEqual(call["simulated_supply"], call["supply"])
        self.assertEqual(DUMPS.table("figures.arrow").rows, [])

    def test_conditions_that_differ_only_in_their_passive_corner_share_a_plot(
        self,
    ) -> None:
        supplies = {
            c["call"]: c["supply"] for c in DUMPS.table("calls.arrow").records()
        }
        files: dict[str, set[str]] = defaultdict(set)
        for row in DUMPS.table("plots.arrow").records():
            self.assertEqual(row["role"], '"tran"')
            files[row["file"]].add(supplies[row["call"]])
        # A plot of each supply, which its five passive corners share.
        self.assertEqual(len(files), 3)
        self.assertEqual(
            sorted(s for found in files.values() for s in found), sorted(SUPPLIES)
        )

    def test_each_plot_starts_where_it_was_stored_from(self) -> None:
        # The plan lists the transient's stop, its step, which is its
        # greatest step too (strongarm.spec), and the time that it is read
        # from, its last period's start.
        listed = Path(located(PLAN)).read_text(encoding="utf-8")
        found = re.search(
            r"tran to (\S+) s in steps of (\S+) s, read from (\S+) s", listed
        )
        assert found, listed
        stop, step, start = (float(found[k]) for k in (1, 2, 3))
        self.assertAlmostEqual(start, stop / 2, delta=1e-15)
        files = {row["file"].strip('"') for row in DUMPS.table("plots.arrow").records()}
        for file in sorted(files):
            time = DUMPS.plot(file)["time"]
            # ngspice stores from two of its greatest steps before the
            # period's start, in the transient's own time, to its stop.
            self.assertTrue(start - 2 * step <= time[0] < start, (file, time[0]))
            self.assertAlmostEqual(time[-1], stop, delta=1e-15)

    def test_the_current_into_m1s_drain_is_into_the_terminal(self) -> None:
        files = {row["file"].strip('"') for row in DUMPS.table("plots.arrow").records()}
        for file in sorted(files):
            plot = DUMPS.plot(file)
            self.assertEqual(
                list(plot), ["time", "v(outp)", "v(DUT/tail)", "i(DUT/M1.d)"]
            )
            time, current = plot["time"], plot["i(DUT/M1.d)"]
            # An input NMOS conducts from its drain to the tail while the
            # comparator evaluates: the current is into its drain, and the
            # charge over the period too, beside a little capacitive current
            # the other way as the reset recharges its drain.
            charge = sum(
                (current[k] + current[k - 1]) / 2 * (time[k] - time[k - 1])
                for k in range(1, len(time))
            )
            self.assertGreater(charge, 0.0, file)
            self.assertGreater(max(current), -5 * min(current), file)
            # The tail swings between the ground and below the supply.
            tail = plot["v(DUT/tail)"]
            self.assertLess(min(tail), 0.05)
            self.assertGreater(max(tail), 1.0)

    def test_the_plan_lists_each_call_with_its_stored_entry(self) -> None:
        listed = Path(located(PLAN)).read_text(encoding="utf-8")
        self.assertTrue(
            listed.startswith(
                f"query heaviest_activity: activity {ACTIVITY}, the electromigration pool"
                " of the schematic-level circuit, 15 calls\n"
            ),
            listed[:200],
        )
        calls = {c["call"].strip('"') for c in DUMPS.table("calls.arrow").records()}
        self.assertEqual(
            set(re.findall(r"^  call (\S+)$", listed, re.MULTILINE)), calls
        )
        # Each stored entry is shared by the five passive corners of its
        # supply.
        entries = re.findall(
            r"^    stored entry: (bench/\d+), which (.*) share$", listed, re.MULTILINE
        )
        self.assertEqual(len(entries), 15)
        self.assertEqual(len({entry for entry, _ in entries}), 3)
        for _, sharing in entries:
            self.assertEqual(len(re.split(r", | and ", sharing)), 4)


if __name__ == "__main__":
    # The tables' directory, the two dumps, and the plan's script, each a
    # runfiles path, whose listing is beside it.
    DUMPS = Dumps(*sys.argv[1:4])
    PLAN = sys.argv[4].removesuffix(".sh") + ".txt"
    del sys.argv[1:]
    unittest.main()
