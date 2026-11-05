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
import sys
import tempfile
import unittest
from collections.abc import Callable, Sequence
from unittest import mock

from ic.ledare.layout import answers_reading, reading
from ic.ledare.spec import reading as spec_reading

# As in BUILD.bazel: the block's shortfalls, which its tests read, and its
# target's opt-outs.
_MATCHING = [
    "matching|M2/M1: common centroid||a test of known mismatches: the pair's "
    "halves side by side",
    "matching|M2/M1: current direction||the pair shares its source, between its halves",
    "matching|M2/M1: dummies||nothing beside the row's ends",
    "matching|M2/M1: interdigitation||the same as common centroid, with $ and | "
    "and ' in its reason",
    "matching|M2/M1: non-minimum size||a test of known mismatches at the least length",
]
_SYMMETRY = [
    "symmetry|M2/M1: same coupling||side by side, the halves' drains couple "
    "unalike to the source they share",
]
_NO_DROPS = (
    "a test block, whose spec refuses DC states, with $ and | and ' in its reason too"
)
_NO_ELECTROMIGRATION = (
    "a test block, whose spec refuses DC states, with $ and | and ' in its reason"
)
_NO_VOLTAGES = (
    "a test block, whose spec refuses DC states and activities, with $ and | "
    "and ' in its reason as well"
)

# As in BUILD.bazel: what the unfinished block lists on gf180mcuD, for
# DRC's checks, each under its key, and for its spec after layout.
_UNFINISHED_DRC = [
    "drc|M1.1||a test of a listed DRC violation: a stub narrower than m1's least",
    "antenna|ANT.16_i_ANT.2||a test of a listed antenna: the gate on 300 um of m1",
]
_UNFINISHED_POSTLAYOUT = (
    "postlayout|schematic_only: unextracted||a test of a listed post-layout "
    "shortfall, with $ and | and ' in its reason"
)

ARGS = argparse.Namespace()


def _run(main: Callable[[Sequence[str]], int], *argv: str) -> tuple[int, str]:
    """What a test's main returns and prints, with its outputs in a
    directory of their own."""
    printed = io.StringIO()
    outputs = tempfile.mkdtemp()
    with (
        mock.patch.dict(os.environ, {"TEST_UNDECLARED_OUTPUTS_DIR": outputs}),
        contextlib.redirect_stdout(printed),
    ):
        code = main(list(argv))
    return code, " ".join(printed.getvalue().split())


class ReportsTest(unittest.TestCase):
    def test_drc(self) -> None:
        files = ARGS.drc.replace("_drc_report.binpb", "_drc_files")
        code, printed = _run(
            answers_reading.main,
            "drc",
            f"--report={ARGS.drc}",
            f"--files={files}",
            f"--signoff-report={ARGS.drc_signoff}",
        )
        self.assertEqual(code, 0, printed)

    def test_matching(self) -> None:
        def test(*known: str) -> tuple[int, str]:
            return _run(
                reading.main,
                "matching",
                f"--report={ARGS.matching}",
                *(f"--known={entry}" for entry in known),
            )

        code, printed = test(*_MATCHING)
        self.assertEqual(code, 0, printed)
        code, printed = test(*_MATCHING, "matching|M1/M2: distance||why")
        self.assertEqual(code, 1, printed)
        self.assertIn(
            "known_violations lists M1/M2: distance for matching, which M1/M2 meets",
            printed,
        )
        code, printed = test(*_MATCHING[1:])
        self.assertEqual(code, 1, printed)
        # The item as known_violations takes it, which an author copies.
        self.assertIn(
            "M1/M2: common centroid falls short, which known_violations doesn't "
            "list for matching on gf180mcuD",
            printed,
        )
        code, printed = test(*_MATCHING, "matching|M1/M3: dummies||misspelt")
        self.assertEqual(code, 1, printed)
        self.assertIn(
            "known_violations lists M1/M3: dummies for matching, but M1/M3 is no "
            "matched group",
            printed,
        )

    def test_symmetry(self) -> None:
        """The parasitic rules but the drops, and the drops, which the
        target opts out of, as its spec refuses DC states and its group
        asks for them."""

        def test(*known: str, unchecked: str | None = _NO_DROPS) -> tuple[int, str]:
            return _run(
                reading.main,
                "symmetry",
                f"--report={ARGS.symmetry}",
                *([f"--unchecked=drops|{unchecked}"] if unchecked else []),
                *(f"--known={entry}" for entry in known),
            )

        code, printed = test(*_SYMMETRY)
        self.assertEqual(code, 0, printed)
        self.assertIn(f"same drops: unchecked: {_NO_DROPS}", printed)
        code, printed = test()
        self.assertEqual(code, 1, printed)
        self.assertIn(
            "M1/M2: same coupling falls short, which known_violations doesn't list "
            "for symmetry on gf180mcuD",
            printed,
        )
        # A group in two orders is one item, which no target lists twice.
        with self.assertRaisesRegex(
            ValueError, "symmetry lists M1/M2: same coupling twice"
        ):
            test(*_SYMMETRY, "symmetry|M1/M2: same coupling||again")

        # Without the opt-out, the drops of the group, which asks for them,
        # have nothing to read: the test asks for it, by the spec's refusal
        # that the report records.
        code, printed = test(*_SYMMETRY, unchecked=None)
        self.assertEqual(code, 1, printed)
        self.assertIn(
            "the block's spec declares no DC state (no_operating_point=", printed
        )
        self.assertIn(
            "so the drops of M1/M2 have nothing to read: its target says so, with "
            'why, in its BUILD.bazel: unchecked = {"drops": "why"}',
            printed,
        )
        # Nor can the group's drops be listed in its place.
        code, printed = test(*_SYMMETRY, "drops|M2/M1||clocked", unchecked=None)
        self.assertEqual(code, 1, printed)
        self.assertIn("so the drops of M1/M2 have nothing to read", printed)
        code, printed = test(*_SYMMETRY, "drops|M2/M1||clocked")
        self.assertEqual(code, 1, printed)
        self.assertIn(
            "known_violations lists M1/M2 for drops, but unchecked says that the "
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
        def test(*extra: str) -> tuple[int, str]:
            return _run(
                reading.main,
                "electromigration",
                f"--report={ARGS.electromigration}",
                "--block=//ic/ledare/known_failure_test:mismatched",
                *extra,
            )

        code, printed = test(f"--unchecked=electromigration|{_NO_ELECTROMIGRATION}")
        self.assertEqual(code, 0, printed)
        self.assertIn(f"unchecked: {_NO_ELECTROMIGRATION}", printed)
        code, printed = test()
        self.assertEqual(code, 1, printed)
        self.assertIn("so the electromigration check has nothing to read", printed)
        code, printed = test(
            f"--unchecked=electromigration|{_NO_ELECTROMIGRATION}",
            "--known=electromigration|s: m1|2|why",
        )
        self.assertEqual(code, 1, printed)
        self.assertIn("known_violations lists s: m1, which the check doesn't", printed)

    def test_voltages(self) -> None:
        """The block's spec declares no DC state and no activity, which the
        report says, so the test requires its opt-out, which every entry
        then names nothing of."""

        def test(*extra: str) -> tuple[int, str]:
            return _run(
                reading.main,
                "voltages",
                f"--report={ARGS.voltages}",
                "--block=//ic/ledare/known_failure_test:mismatched",
                *extra,
            )

        code, printed = test(f"--unchecked=voltages|{_NO_VOLTAGES}")
        self.assertEqual(code, 0, printed)
        self.assertIn(f"unchecked: {_NO_VOLTAGES}", printed)
        code, printed = test()
        self.assertEqual(code, 1, printed)
        self.assertIn("so the voltages check has nothing to read", printed)
        code, printed = test(
            f"--unchecked=voltages|{_NO_VOLTAGES}",
            "--known=voltages|M1: V_GS|1.2|why",
        )
        self.assertEqual(code, 1, printed)
        self.assertIn(
            "known_violations lists M1: V_GS, which the check doesn't", printed
        )

    def test_the_checks_beside_the_voltage_check(self) -> None:
        """The resistor current test, its guideline's and the high-voltage
        wells', which read the pool as the voltage test does: the block's
        spec declares no DC state and no activity, so each requires its
        opt-out, which every entry then names nothing of."""
        for check, item in (
            ("resistor_currents", "R1|1.2"),
            ("preferred_resistor_currents", "R1|1.2"),
            ("high_voltage_wells", "vdd|"),
        ):
            with self.subTest(check=check):

                def test(*extra: str, check: str = check) -> tuple[int, str]:
                    return _run(
                        reading.main,
                        check,
                        f"--report={getattr(ARGS, check)}",
                        "--block=//ic/ledare/known_failure_test:mismatched",
                        *extra,
                    )

                code, printed = test(f"--unchecked={check}|{_NO_VOLTAGES}")
                self.assertEqual(code, 0, printed)
                self.assertIn(f"unchecked: {_NO_VOLTAGES}", printed)
                code, printed = test()
                self.assertEqual(code, 1, printed)
                self.assertIn("has nothing to read", printed)
                code, printed = test(
                    f"--unchecked={check}|{_NO_VOLTAGES}", f"--known={check}|{item}|why"
                )
                self.assertEqual(code, 1, printed)
                self.assertIn(
                    f"known_violations lists {item.split('|')[0]}, which the check "
                    "doesn't",
                    printed,
                )


class UnfinishedTest(unittest.TestCase):
    """The unfinished block's tests: on gf180mcuD, where it lists DRC's
    width rule, the antenna's rule and an expectation of its spec after
    layout, and on sky130A, where it lists nothing and breaks nothing."""

    def _drc(self, pdk: str, *known: str) -> tuple[int, str]:
        report = ARGS.unfinished_drc[pdk]
        files = report.replace("_drc_report.binpb", "_drc_files")
        return _run(
            answers_reading.main,
            "drc",
            f"--report={report}",
            f"--files={files}",
            f"--signoff-report={ARGS.unfinished_signoff[pdk]}",
            *(f"--known={entry}" for entry in known),
        )

    def _postlayout(self, pdk: str, *argv: str) -> tuple[int, str]:
        return _run(spec_reading.main, ARGS.unfinished_postlayout[pdk], *argv)

    def test_drc_passes_by_each_key_its_rules(self) -> None:
        code, printed = self._drc("gf180mcuD", *_UNFINISHED_DRC)
        self.assertEqual(code, 0, printed)
        self.assertIn(
            "1 M1.1 : min. metal1 width : 0.23µm; known: a test of a listed DRC "
            "violation",
            printed,
        )
        self.assertIn(
            "2 ANT.16_i_ANT.2: Maximum ratio of Metal1 perimeter area to related "
            "thin gate oxide area: 400 (antenna); known: a test of a listed antenna",
            printed,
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
        the decks, a rule of a hazard that no deck answers on the PDK, and,
        on sky130A, gf180mcuD's entries, where no deck reports them."""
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
        code, printed = self._drc(
            "gf180mcuD", *_UNFINISHED_DRC, "tap_distance|M1.1||why"
        )
        self.assertEqual(code, 1, printed)
        self.assertIn(
            "known_violations lists M1.1 for tap_distance, but gf180mcuD answers "
            "tap_distance by no deck that DRC's action runs",
            printed,
        )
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
        code, printed = self._postlayout(
            "gf180mcuD", f"--known={_UNFINISHED_POSTLAYOUT}"
        )
        self.assertEqual(code, 0, printed)
        self.assertIn(
            "FAIL test_schematic_only/unextracted: worst 0 (>= 1, margin -100.0%) "
            "over 1 conditions; known: a test of a listed post-layout shortfall, "
            "with $ and | and ' in its reason",
            printed,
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
            "known_violations doesn't list for postlayout on gf180mcuD",
            printed,
        )

    def test_postlayout_fails_on_a_listed_one_that_meets_its_limit(self) -> None:
        """One that meets its limit, one that names no expectation of the
        spec's, and, on sky130A, gf180mcuD's entry, which it meets; of a
        test that `--test` doesn't select, none is judged."""
        code, printed = self._postlayout(
            "gf180mcuD",
            f"--known={_UNFINISHED_POSTLAYOUT}",
            "--known=postlayout|ports: ports||why",
            "--known=postlayout|delay: energy||why",
        )
        self.assertEqual(code, 1, printed)
        self.assertIn(
            "known_violations lists ports: ports for postlayout, which meets its "
            "limit at all its 1 condition(s): remove it from the list",
            printed,
        )
        self.assertIn(
            "known_violations lists delay: energy for postlayout, which names no "
            "expectation of the spec's after layout: they are ports: ports, "
            "schematic_only: unextracted",
            printed,
        )
        code, printed = self._postlayout("sky130A", f"--known={_UNFINISHED_POSTLAYOUT}")
        self.assertEqual(code, 1, printed)
        self.assertIn(
            "known_violations lists schematic_only: unextracted for postlayout, "
            "which meets its limit at all its 1 condition(s)",
            printed,
        )
        code, printed = self._postlayout(
            "sky130A", f"--known={_UNFINISHED_POSTLAYOUT}", "--test=test_ports"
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
        "preferred_resistor_currents",
        "high_voltage_wells",
    ):
        parser.add_argument("--" + flag, required=True)
    for flag in ("unfinished-drc", "unfinished-signoff", "unfinished-postlayout"):
        parser.add_argument("--" + flag, action="append", required=True)
    ARGS, rest = parser.parse_known_args()
    ARGS.unfinished_drc = _by_pdk(ARGS.unfinished_drc)
    ARGS.unfinished_signoff = _by_pdk(ARGS.unfinished_signoff)
    ARGS.unfinished_postlayout = _by_pdk(ARGS.unfinished_postlayout)
    unittest.main(argv=sys.argv[:1] + rest)
