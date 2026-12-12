# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests the mismatched block's checks' tests on the reports that its
actions wrote, and the unfinished block's DRC tests and spec tests after
layout on each process: each passes by what the block lists, and fails on a
listed shortfall that no longer falls short, and on one that falls short
and isn't listed, judging the report alone, which no listing reaches.

Usage: reports_test.py --drc=<rlocation> --symmetry=<rlocation>
    --matching=<rlocation> --electromigration=<rlocation>
    --voltages=<rlocation> --unfinished-drc=<pdk>=<rlocation> ...
    --unfinished-postlayout=<pdk>=<rlocation> ...

KLayout's DRC report, `drc.lyrdb`, is beside DRC's report, in `<name>_drc_files`.
"""

from __future__ import annotations

import argparse
import contextlib
import io
import os
import re
import sys
import tempfile
import unittest
from collections.abc import Callable, Sequence
from pathlib import Path
from unittest import mock

from ledare import exceptions_pb2
from ledare.pdk import signoff as signoff_lib
from ledare.pdk import testing as pdk_testing
from ledare.signoff.reading_tests import processes
from ledare.spec import reading as spec_reading

# As in mismatched_exceptions.txtpb: the block's shortfalls, which its tests
# read, and its target's opt-outs.
_MATCHING = [
    "matching|M2+M1: common_centroid||a test of known mismatches: the pair's "
    "halves side by side",
    "matching|M2+M1: current_direction||the pair shares its source, between its halves",
    "matching|M2+M1: end_dummies||nothing beside the row's ends",
    "matching|M2+M1: interdigitation||the same as common centroid, with $ and | "
    "and ' in its reason",
    "matching|M2+M1: non_minimum_size||a test of known mismatches at the least length",
]
_SYMMETRY = [
    "symmetry|M2+M1: equal_coupling_per_unit||side by side, the halves' drains couple "
    "unalike to the source they share",
]
_NO_DROPS = (
    "a test block, whose spec refuses DC states, with $ and | and ' in its reason too"
)
# The electromigration check's opt-out, which the extraction gives the file
# of each check that follows it, as the voltage check's.
_NO_ELECTROMIGRATION = (
    "a test block, whose spec refuses DC states, with $ and | and ' in its reason"
)

# As in unfinished_exceptions.txtpb: what the unfinished block lists on
# gf180mcuD, for DRC's checks, each under its key, and for its spec after
# layout.
_UNFINISHED_DRC = [
    "drc|M1.1||a test of a listed DRC violation: a stub narrower than m1's least",
    "antenna|ANT.16_i_ANT.2||a test of a listed antenna: the gate on 300 um of m1",
]
_UNFINISHED_POSTLAYOUT = (
    "postlayout|schematic_only: unextracted||a test of a listed post-layout "
    "shortfall, with $ and | and ' in its reason"
)

ARGS = argparse.Namespace()


def _listed_args(
    known: Sequence[str] = (),
    unchecked: Sequence[str] = (),
) -> list[str]:
    """Writes per-check `CheckExceptions` binary files from test entries
    ("<check>|<item>|<at_most>|<why>" and "<check>|<why>") and returns
    `--listed=<check>|<path>` arguments."""
    by_check: dict[str, exceptions_pb2.CheckExceptions] = {}
    for entry in known:
        check, item, at_most, why = entry.split("|", 3)
        message = by_check.setdefault(
            check, exceptions_pb2.CheckExceptions(check=check)
        )
        added = message.items.add(name=item, why=why)
        if at_most:
            added.at_most = float(at_most)
    for entry in unchecked:
        check, why = entry.split("|", 1)
        message = by_check.setdefault(
            check, exceptions_pb2.CheckExceptions(check=check)
        )
        message.unchecked_why = why
    directory = Path(tempfile.mkdtemp())
    arguments: list[str] = []
    for check, message in by_check.items():
        path = directory / f"{check}.binpb"
        path.write_bytes(message.SerializeToString())
        arguments.append(f"--listed={check}|{path}")
    return arguments


def _run(main: Callable[[Sequence[str]], int] | str, *argv: str) -> tuple[int, str]:
    """What a test's main returns and prints, with its outputs in a
    directory of their own: of the tests' programs, `processes.READING` or
    `processes.ANSWERS`, run as a process, as a block's test runs it; of the
    spec test, its Python's `main`, in process."""
    outputs = tempfile.mkdtemp()
    if isinstance(main, str):
        code, printed = processes.run(main, list(argv), outputs)
        return code, " ".join(printed.split())
    said = io.StringIO()
    with (
        mock.patch.dict(os.environ, {"TEST_UNDECLARED_OUTPUTS_DIR": outputs}),
        contextlib.redirect_stdout(said),
    ):
        code = main(list(argv))
    return code, " ".join(said.getvalue().split())


class ReportsTest(unittest.TestCase):
    def test_drc(self) -> None:
        files = ARGS.drc.replace("_drc_report.binpb", "_drc_files")
        code, printed = _run(
            processes.ANSWERS,
            "drc",
            f"--report={ARGS.drc}",
            f"--config={signoff_lib.judge_path(pdk_testing.load('gf180mcuD'))}",
            f"--files={files}",
            f"--signoff-report={ARGS.drc_signoff}",
        )
        self.assertEqual(code, 0, printed)

    def test_matching(self) -> None:
        def test(*known: str) -> tuple[int, str]:
            return _run(
                processes.READING,
                "matching",
                f"--report={ARGS.matching}",
                *_listed_args(known=known),
            )

        code, printed = test(*_MATCHING)
        self.assertEqual(code, 0, printed)
        code, printed = test(*_MATCHING, "matching|M1+M2: proximity||why")
        self.assertEqual(code, 1, printed)
        self.assertIn(
            "known_violations lists M1+M2: proximity for matching, which M1+M2 meets",
            printed,
        )
        code, printed = test(*_MATCHING[1:])
        self.assertEqual(code, 1, printed)
        # The item as known_violations takes it, which an author copies.
        self.assertIn(
            "M1+M2: common_centroid falls short, which known_violations doesn't "
            "list for matching on gf180mcuD",
            printed,
        )
        code, printed = test(*_MATCHING, "matching|M1+M3: end_dummies||misspelt")
        self.assertEqual(code, 1, printed)
        self.assertIn(
            "known_violations lists M1+M3: end_dummies for matching, but M1+M3 is no "
            "matched group",
            printed,
        )

    def test_symmetry(self) -> None:
        """The parasitic rules but the drops, and the drops, which the
        target opts out of, as its spec refuses DC states and its group
        asks for them."""

        def test(*known: str, unchecked: str | None = _NO_DROPS) -> tuple[int, str]:
            return _run(
                processes.READING,
                "symmetry",
                f"--report={ARGS.symmetry}",
                *_listed_args(
                    known=known,
                    unchecked=[f"drops|{unchecked}"] if unchecked else (),
                ),
            )

        code, printed = test(*_SYMMETRY)
        self.assertEqual(code, 0, printed)
        self.assertIn(f"wiring_drop_match: unchecked: {_NO_DROPS}", printed)
        code, printed = test()
        self.assertEqual(code, 1, printed)
        self.assertIn(
            "M1+M2: equal_coupling_per_unit falls short, which known_violations doesn't list "
            "for symmetry on gf180mcuD",
            printed,
        )
        # A group in two orders is one item, which no target lists twice.
        with self.assertRaisesRegex(
            ValueError, re.escape("symmetry lists M1+M2: equal_coupling_per_unit twice")
        ):
            test(*_SYMMETRY, "symmetry|M1+M2: equal_coupling_per_unit||again")

        # Without the opt-out, the drops of the group, which asks for them,
        # have nothing to read: the test asks for it, by the spec's refusal
        # that the report records.
        code, printed = test(*_SYMMETRY, unchecked=None)
        self.assertEqual(code, 1, printed)
        self.assertIn(
            "the block's spec declares no DC state (no_operating_point=", printed
        )
        self.assertIn(
            "so the drops of M1+M2 have nothing to read: its target says so, with "
            'why, in its exceptions file: unchecked { check: "drops" target: '
            '"<target>" why: "<why>" }',
            printed,
        )
        # Nor can the group's drops be listed in its place.
        code, printed = test(*_SYMMETRY, "drops|M2+M1||clocked", unchecked=None)
        self.assertEqual(code, 1, printed)
        self.assertIn("so the drops of M1+M2 have nothing to read", printed)
        code, printed = test(*_SYMMETRY, "drops|M2+M1||clocked")
        self.assertEqual(code, 1, printed)
        self.assertIn(
            "known_violations lists M1+M2 for drops, but unchecked says that the "
            "drops have nothing to read",
            printed,
        )
        code, printed = test(*_SYMMETRY, "symmetry|capacitance between M9.d and s||x")
        self.assertEqual(code, 1, printed)
        self.assertIn(
            "known_violations lists capacitance between M9.d and s for symmetry, "
            "which names no parasitic",
            printed,
        )

    def test_electromigration(self) -> None:
        def test(
            *, known: Sequence[str] = (), unchecked: Sequence[str] = ()
        ) -> tuple[int, str]:
            return _run(
                processes.READING,
                "electromigration",
                f"--report={ARGS.electromigration}",
                "--block=//ledare/tests/known_failure_test:mismatched",
                *_listed_args(known=known, unchecked=unchecked),
            )

        code, printed = test(unchecked=[f"electromigration|{_NO_ELECTROMIGRATION}"])
        self.assertEqual(code, 0, printed)
        self.assertIn(f"unchecked: {_NO_ELECTROMIGRATION}", printed)
        code, printed = test()
        self.assertEqual(code, 1, printed)
        self.assertIn("so the electromigration check has nothing to read", printed)
        code, printed = test(
            unchecked=[f"electromigration|{_NO_ELECTROMIGRATION}"],
            known=["electromigration|s: m1|2|why"],
        )
        self.assertEqual(code, 1, printed)
        self.assertIn("known_violations lists s: m1, which the check doesn't", printed)

    def test_voltages(self) -> None:
        """The block's spec declares no DC state and no activity, which the
        report says, so the test requires its opt-out, the electromigration
        check's, which it follows, and which every entry then names nothing
        of."""

        def test(
            *, known: Sequence[str] = (), unchecked: Sequence[str] = ()
        ) -> tuple[int, str]:
            return _run(
                processes.READING,
                "voltages",
                f"--report={ARGS.voltages}",
                "--block=//ledare/tests/known_failure_test:mismatched",
                *_listed_args(known=known, unchecked=unchecked),
            )

        code, printed = test(unchecked=[f"voltages|{_NO_ELECTROMIGRATION}"])
        self.assertEqual(code, 0, printed)
        self.assertIn(f"unchecked: {_NO_ELECTROMIGRATION}", printed)
        code, printed = test()
        self.assertEqual(code, 1, printed)
        self.assertIn("so the voltages check has nothing to read", printed)
        code, printed = test(
            unchecked=[f"voltages|{_NO_ELECTROMIGRATION}"],
            known=["voltages|M1: V_GS|1.2|why"],
        )
        self.assertEqual(code, 1, printed)
        self.assertIn(
            "known_violations lists M1: V_GS, which the check doesn't", printed
        )

    def test_the_checks_beside_the_voltage_check(self) -> None:
        """The resistor current test, which reads the pool as the voltage
        test does, of a block without a resistor: though its spec declares
        no DC state and no activity, it passes without an opt-out, and with
        the electromigration check's, which it follows, and refuses an
        entry, as nothing is at risk. gf180mcuD lists the preferred resistor
        currents and the high-voltage wells as unimplemented, so they have
        no report there."""
        for check, item, subject in (("resistor_currents", "R1|1.2", "resistor"),):
            with self.subTest(check=check):

                def test(
                    *,
                    known: Sequence[str] = (),
                    unchecked: Sequence[str] = (),
                    check: str = check,
                ) -> tuple[int, str]:
                    return _run(
                        processes.READING,
                        check,
                        f"--report={getattr(ARGS, check)}",
                        "--block=//ledare/tests/known_failure_test:mismatched",
                        *_listed_args(known=known, unchecked=unchecked),
                    )

                code, printed = test()
                self.assertEqual(code, 0, printed)
                code, printed = test(unchecked=[f"{check}|{_NO_ELECTROMIGRATION}"])
                self.assertEqual(code, 0, printed)
                code, printed = test(known=[f"{check}|{item}|why"])
                self.assertEqual(code, 1, printed)
                self.assertIn(f"has no {subject} on gf180mcuD: remove it", printed)


class UnfinishedTest(unittest.TestCase):
    """The unfinished block's tests: on gf180mcuD, where it lists DRC's
    width rule, the antenna's rule and an expectation of its spec after
    layout, and on sky130A, where it lists nothing and breaks nothing."""

    def _drc(self, pdk: str, *known: str) -> tuple[int, str]:
        report = ARGS.unfinished_drc[pdk]
        files = report.replace("_drc_report.binpb", "_drc_files")
        return _run(
            processes.ANSWERS,
            "drc",
            f"--report={report}",
            f"--config={signoff_lib.judge_path(pdk_testing.load(pdk))}",
            f"--files={files}",
            f"--signoff-report={ARGS.unfinished_signoff[pdk]}",
            *_listed_args(known=known),
        )

    def _postlayout(
        self, pdk: str, *known: str, extra: Sequence[str] = ()
    ) -> tuple[int, str]:
        return _run(
            spec_reading.main,
            ARGS.unfinished_postlayout[pdk],
            *_listed_args(known=known),
            *extra,
        )

    def test_drc_passes_by_each_key_its_rules(self) -> None:
        code, printed = self._drc("gf180mcuD", *_UNFINISHED_DRC)
        self.assertEqual(code, 0, printed)
        self.assertIn(
            "1 M1.1 : min. metal1 width : 0.23µm; known: a test of a listed DRC "
            "violation",
            printed,
        )
        self.assertRegex(
            printed,
            r"\b2 ANT\.16_i_ANT\.2: .+?: 400 \(antenna\); "
            r"known: a test of a listed antenna",
        )
        code, printed = self._drc("sky130A")
        self.assertEqual(code, 0, printed)

    def test_drc_fails_on_a_rule_unlisted(self) -> None:
        code, printed = self._drc("gf180mcuD", _UNFINISHED_DRC[1])
        self.assertEqual(code, 1, printed)
        # The item, which an author copies, and its key.
        self.assertIn(
            "M1.1 fails, 1 violation(s) of klayout_drc gf180mcu.drc, which "
            "known_violations doesn't list for drc on gf180mcuD",
            printed,
        )
        code, printed = self._drc("gf180mcuD", _UNFINISHED_DRC[0])
        self.assertEqual(code, 1, printed)
        self.assertIn(
            "ANT.16_i_ANT.2 fails, 2 violation(s) of klayout_drc gf180mcu.drc, "
            "which known_violations doesn't list for antenna on gf180mcuD",
            printed,
        )

    def test_drc_fails_on_a_hazards_rule_listed_under_drc(self) -> None:
        """gf180mcuD's answer to the antenna names the rules of its deck that
        are the antenna's: one of them listed under `drc` fails, naming the
        key that lists it, whether it fails or not."""
        code, printed = self._drc(
            "gf180mcuD", _UNFINISHED_DRC[0], "drc|ANT.16_i_ANT.2||why"
        )
        self.assertEqual(code, 1, printed)
        self.assertIn(
            "known_violations lists ANT.16_i_ANT.2 for drc, but it is antenna's, as "
            "gf180mcuD's answer to antenna claims it: list it under antenna",
            printed,
        )
        code, printed = self._drc("gf180mcuD", *_UNFINISHED_DRC, "drc|ANT.1||why")
        self.assertEqual(code, 1, printed)
        self.assertIn(
            "known_violations lists ANT.1 for drc, but it is antenna's, as "
            "gf180mcuD's answer to antenna claims it, and it no longer fails",
            printed,
        )

    def test_drc_fails_on_a_listed_rule_that_doesnt_fail(self) -> None:
        """A rule of the deck that no longer fails, one that names no rule of
        the decks, a rule of a hazard that no deck answers on the PDK, which
        the test refuses to read, and, on sky130A, gf180mcuD's entries, where
        no deck reports them."""
        code, printed = self._drc("gf180mcuD", *_UNFINISHED_DRC, "drc|M2.1||why")
        self.assertEqual(code, 1, printed)
        self.assertIn(
            "known_violations lists M2.1 for drc, which no longer fails: remove it "
            "from the list",
            printed,
        )
        code, printed = self._drc("gf180mcuD", *_UNFINISHED_DRC, "drc|M1.99||why")
        self.assertEqual(code, 1, printed)
        self.assertIn(
            "known_violations lists M1.99 for drc, which names no rule of the decks "
            "that ran on gf180mcuD: klayout_drc gf180mcu.drc",
            printed,
        )
        # A hazard that no deck answers, which the DRC tool's judge
        # configuration doesn't name, isn't the DRC test's to read.
        with self.assertRaisesRegex(
            ValueError,
            "names 'tap_distance', which this test doesn't read: it reads antenna, drc",
        ):
            self._drc("gf180mcuD", *_UNFINISHED_DRC, "tap_distance|M1.1||why")
        code, printed = self._drc("gf180mcuD", *_UNFINISHED_DRC, "antenna|M1.1||why")
        self.assertEqual(code, 1, printed)
        self.assertIn(
            "known_violations lists M1.1 for antenna, but it is drc's, a rule of no "
            "hazard that a deck answers on gf180mcuD, which lists it too: remove it "
            "from antenna",
            printed,
        )
        code, printed = self._drc("sky130A", *_UNFINISHED_DRC)
        self.assertEqual(code, 1, printed)
        for item, key in (("M1.1", "drc"), ("ANT.16_i_ANT.2", "antenna")):
            self.assertIn(
                f"known_violations lists {item} for {key}, which names no rule "
                "of the decks that ran on sky130A: klayout_drc "
                "sky130A_mr.drc; own own.drc",
                printed,
            )

    def test_postlayout_passes_when_exactly_the_listed_fall_short(self) -> None:
        code, printed = self._postlayout("gf180mcuD", _UNFINISHED_POSTLAYOUT)
        self.assertEqual(code, 0, printed)
        # The gate's wiring's coupling, which the extraction gives.
        self.assertRegex(
            printed,
            r"FAIL test_schematic_only/unextracted: worst [0-9.e-]+ F "
            r"\(<= 0, margin -0\.0%\) over 1 conditions; known: a test of a "
            r"listed post-layout shortfall, with \$ and \| and ' in its reason",
        )
        code, printed = self._postlayout("sky130A")
        self.assertEqual(code, 0, printed)

    def test_postlayout_fails_on_an_expectation_unlisted(self) -> None:
        code, printed = self._postlayout("gf180mcuD")
        self.assertEqual(code, 1, printed)
        # The item, which an author copies, as the qualification table
        # names its row.
        self.assertIn(
            "schematic_only: unextracted falls short at 1 of 1 condition(s), which "
            "the target's exceptions file doesn't list for postlayout on gf180mcuD",
            printed,
        )

    def test_postlayout_fails_on_a_listed_one_that_meets_its_limit(self) -> None:
        """One that meets its limit, one that names no expectation of the
        spec's, and, on sky130A, gf180mcuD's entry, which it meets; of a
        test that `--test` doesn't select, none is judged."""
        code, printed = self._postlayout(
            "gf180mcuD",
            _UNFINISHED_POSTLAYOUT,
            "postlayout|area: area||why",
            "postlayout|delay: energy||why",
        )
        self.assertEqual(code, 1, printed)
        self.assertIn(
            "the target's exceptions file lists area: area for postlayout, which "
            "meets its "
            "limit at all its 1 condition(s): remove it from the list",
            printed,
        )
        self.assertIn(
            "the target's exceptions file lists delay: energy for postlayout, "
            "which names no "
            "expectation of the spec's after layout: they are area: area, "
            "schematic_only: unextracted",
            printed,
        )
        code, printed = self._postlayout("sky130A", _UNFINISHED_POSTLAYOUT)
        self.assertEqual(code, 1, printed)
        self.assertIn(
            "the target's exceptions file lists schematic_only: unextracted for "
            "postlayout, "
            "which meets its limit at all its 1 condition(s)",
            printed,
        )
        code, printed = self._postlayout(
            "sky130A", _UNFINISHED_POSTLAYOUT, extra=("--test=test_area",)
        )
        self.assertEqual(code, 0, printed)


def _by_pdk(values: list[str]) -> dict[str, str]:
    """Arguments "<pdk>=<rlocation>", by PDK."""
    return dict(value.split("=", 1) for value in values)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    for flag in (
        "drc",
        "drc-signoff",
        "symmetry",
        "matching",
        "electromigration",
        "voltages",
        "resistor_currents",
    ):
        parser.add_argument("--" + flag, required=True)
    for flag in ("unfinished-drc", "unfinished-signoff", "unfinished-postlayout"):
        parser.add_argument("--" + flag, action="append", required=True)
    ARGS, rest = parser.parse_known_args()
    ARGS.unfinished_drc = _by_pdk(ARGS.unfinished_drc)
    ARGS.unfinished_signoff = _by_pdk(ARGS.unfinished_signoff)
    ARGS.unfinished_postlayout = _by_pdk(ARGS.unfinished_postlayout)
    unittest.main(argv=sys.argv[:1] + rest)
