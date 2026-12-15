# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A look's populations that say which devices draw mismatch
(proposals/done/mismatch_budget.md, step 2), of a fixture block of exactly two
devices that vary, R1 and R2, read with PyArrow: the one-seed baseline's one
call at each condition; the every-seed baseline's figures alike at every
seed, as the bench reads no sample's number; each resistor alone equal, seed
for seed, to every device but the other, as the two deal alike; and the full
query's sessions, transients that merge nothing, the block's check's, by the
plan's listing."""

import sys
import unittest
from collections import defaultdict

from ledare.spec.look.dumped import located
from ledare.spec.look.tables import Tables, open_runfile

TABLES: Tables | None = None
PLAN = ""

# The delay's figures, each in s.
FIELDS = ("rising", "falling")

# Each query's population, of 8 samples at each of two temperatures.
SEEDS = list(range(1, 9))
INDICES = (0, 1)

Figures = dict[tuple[int, int, str], float]


def tables() -> Tables:
    """The look's tables, which the test's first argument names."""
    assert TABLES is not None
    return TABLES


def calls(query: str) -> list[dict[str, object]]:
    """The rows of `calls.arrow` of `query`, in the table's order."""
    return [c for c in tables().calls.to_pylist() if c["query"] == query]


def figures(query: str) -> Figures:
    """Each figure of `query`'s calls, by its condition's index, its seed
    and its field, each call measured."""
    seeds: dict[str, tuple[int, int]] = {}
    for found in calls(query):
        assert found["status"] == "measured", found
        index, seed = found["index"], found["seed"]
        assert isinstance(index, int) and isinstance(seed, int), found
        seeds[str(found["call"])] = (index, seed)
    held: Figures = {}
    for found in tables().figures.to_pylist():
        if found["query"] != query:
            continue
        index, seed = seeds[str(found["call"])]
        assert found["unit"] == "s", found
        held[(index, seed, str(found["field"]))] = float(found["value"])
    return held


def sessions() -> list[tuple[str, list[str]]]:
    """Each session of the look's pool's first round, as the plan's listing
    gives it after its digest, and the ids of every call whose simulations
    it holds, as the round planned them."""
    with open(located(PLAN), encoding="utf-8") as listing:
        lines = listing.read().splitlines()
    found = []
    for line in lines:
        if not line.startswith("  session "):
            continue
        session = line.split(" ", 4)[4]
        listed = session.split(", of call", 1)[1].split(": ", 1)[0]
        found.append(
            (
                session,
                [
                    call.strip().removeprefix("s ").strip()
                    for call in listed.split(", ")
                ],
            )
        )
    return found


class MaskedTest(unittest.TestCase):
    def test_the_one_seed_baseline_has_one_call_at_each_condition(self) -> None:
        self.assertEqual(
            [(c["call"], c["index"], c["seed"], c["status"]) for c in calls("matched")],
            [
                ("matched/0/delays/0", 0, 1, "measured"),
                ("matched/1/delays/0", 1, 1, "measured"),
            ],
        )
        # And the pool plans no more of it than it exports: the tables
        # choose their rows apart from the planner, so a call planned for a
        # seed that `seeds` leaves out shows in the round's sessions alone.
        planned = sorted(
            call
            for _, held in sessions()
            for call in held
            if call.startswith("matched/")
        )
        self.assertEqual(planned, ["matched/0/delays/0", "matched/1/delays/0"])

    def test_the_every_seed_baseline_is_alike_at_every_seed(self) -> None:
        each = figures("matched_each")
        one = figures("matched")
        self.assertEqual(len(each), len(INDICES) * len(SEEDS) * len(FIELDS))
        for index in INDICES:
            for field in FIELDS:
                values = {each[(index, seed, field)] for seed in SEEDS}
                self.assertEqual(values, {one[(index, 1, field)]}, (index, field))

    def test_each_resistor_alone_is_every_device_but_the_other(self) -> None:
        full = figures("full")
        matched = figures("matched_each")
        for alone, without in (("r1", "without_r2"), ("r2", "without_r1")):
            found = figures(alone)
            self.assertEqual(len(found), len(INDICES) * len(SEEDS) * len(FIELDS))
            # Seed for seed, to the bit.
            self.assertEqual(found, figures(without), alone)
            # Each varies: no seed's delay is the baseline's at every seed,
            # nor the full population's.
            self.assertNotEqual(found, matched, alone)
            self.assertNotEqual(found, full, alone)
        self.assertNotEqual(figures("r1"), figures("r2"))

    def test_the_full_querys_sessions_are_the_checks(self) -> None:
        listed = sessions()
        by_query: dict[str, set[str]] = defaultdict(set)
        for session, held in listed:
            for call in held:
                by_query[call.split("/")[0]].add(session)
        # The full query's two sessions, one at each temperature, of its 8
        # samples each, are the check's, and hold no other query's call.
        full = sorted(by_query["full"])
        self.assertEqual(len(full), 2, listed)
        for session in full:
            self.assertTrue(
                session.endswith(": in the block's check's first round too"), session
            )
            self.assertEqual(
                [q for q, held in by_query.items() if session in held], ["full"]
            )
        # Each resistor alone and every device but the other deal alike: one
        # session of both at each temperature, which the check doesn't plan.
        for alone, without in (("r1", "without_r2"), ("r2", "without_r1")):
            self.assertEqual(by_query[alone], by_query[without], alone)
            self.assertEqual(len(by_query[alone]), 2, alone)
            for session in by_query[alone]:
                self.assertTrue(
                    session.endswith(": not in the block's check's first round"),
                    session,
                )
        # Both baselines, of seed 1's chunk and of every seed's, the same.
        self.assertEqual(by_query["matched"], by_query["matched_each"])
        self.assertEqual(len(by_query["matched"]), 2)


if __name__ == "__main__":
    # The tables' runfiles path, and the plan's script's, whose listing is
    # the text beside the script, of its stem (ledare/look.bzl).
    TABLES = open_runfile(sys.argv[1])
    PLAN = sys.argv[2].removesuffix(".sh") + ".txt"
    del sys.argv[1:]
    unittest.main()
