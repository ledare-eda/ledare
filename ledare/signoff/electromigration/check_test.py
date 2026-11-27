"""Tests check.py: the check of the inverter, of a chain of two, a block of
blocks, and of a differential pair, as a target's action runs it, of the
reports that its program wrote of the check's fixtures
(electromigration_fixtures.py), judged as the target's test judges them
(report.py): its opt-out, a PDK without limits, the use's lifetime and
conditions, and a child's shortfalls; the opt-out and an unchecked
target's report on their own; the steered states of a block with a
differential pair at its inputs, and how its pair splits its current at
them; and `measure_target`, the program run in process as a sweep runs
it, of the inputs that each fixture is written of, its readings built in
process: the fixture's report, the conditions that it asks for, and none
of the pool read where the check reads none. What the crate finds of the
fixtures' pairs and steered states is electromigration_fixtures_test.rs's."""

from __future__ import annotations

import unittest
from collections.abc import Mapping, Sequence
from pathlib import Path
from typing import Any

from python.runfiles import runfiles

from ledare import units
from ledare.layout import cell_pb2
from ledare.layout.tech import Tech
from ledare.signoff import pool_readings, verification_pb2
from ledare.signoff.electromigration import (
    electromigration_fixtures as fixtures,
)
from ledare.signoff.electromigration import electromigration_report_pb2
from ledare.signoff.electromigration.at import At
from ledare.signoff.electromigration.check import measure_target
from ledare.signoff.electromigration.entering import Measured
from ledare.signoff.electromigration.report import Known, judge, summary
from ledare.signoff.electromigration.simulation import conditions_of
from ledare.signoff.electromigration.testing import (
    GF180,
    MA,
    TECH,
    drawn_inverter,
    inverter_spec,
    layer_of,
)
from ledare.signoff.electromigration.ties import NOISE
from ledare.spec.conditions import Condition
from ledare.spec.spec import Spec

# The fixtures' targets (electromigration_fixtures.py).
INVERTER = "//t:inverter"
CHAIN = "//t:chain"

Report = electromigration_report_pb2.ElectromigrationReport


def _fixture_file(name: str) -> bytes:
    """The file `name` of the package's fixtures, which the build writes
    (electromigration_fixtures.py)."""
    rlocation = f"_main/ledare/signoff/electromigration/fixtures/{name}"
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located).read_bytes()


def _report(case: str, pdk: str = "gf180mcuD") -> Report:
    """The report that the check's program wrote of the fixture `case` on
    `pdk`, as its action runs it, read anew."""
    return Report.FromString(
        _fixture_file(f"{case}_{pdk}.electromigration_report.binpb")
    )


def _judged(
    case: str,
    no_check: str = "",
    known: Mapping[tuple[str, str], Known] | None = None,
    children: Mapping[str, Mapping[tuple[str, str], Known]] | None = None,
    target: str = INVERTER,
    pdk: str = "gf180mcuD",
) -> tuple[Report, list[str]]:
    """The report of the fixture `case`, `target`'s, and what fails its
    test, which lists `no_check` and `known`, its children's targets
    `children` (report.py's `judge`)."""
    report = _report(case, pdk)
    return report, judge(report, target, no_check, known or {}, children or {})


def _chain(
    case: str,
    no_check: str = "",
    known: Mapping[tuple[str, str], Known] | None = None,
    children: Mapping[str, Mapping[tuple[str, str], Known]] | None = None,
) -> tuple[Report, list[str]]:
    """The chain's report of the fixture `case`, judged."""
    return _judged(case, no_check, known, children, CHAIN)


def _in_process(case: str, pdk: str = "gf180mcuD", in_process: bool = True) -> Report:
    """The report of the fixture `case` on `pdk` that check.py's
    `measure_target` writes in process, as a sweep runs it, of the inputs
    that the fixture is written of (electromigration_fixtures.py's
    `REPORTED`), their readings built in process: of a case whose fixture
    defers the pool's part, its currents fail if read. Its error names no
    declined column where `in_process`, as a sweep's doesn't."""
    inputs = fixtures.REPORTED[case](pdk)
    return measure_target(
        inputs.cell,
        inputs.package,
        Tech(inputs.pdk),
        inputs.readings,
        inputs.target,
        limits=inputs.limits,
        in_process=in_process,
    )


class CheckTest(unittest.TestCase):
    """The check as a target runs it: the opt-out, a PDK without limits,
    the use's lifetime."""

    def test_the_opt_out_is_strict_both_ways(self) -> None:
        """The shared verdict on the opt-out (signoff/pool_reading_test.py),
        by the check's key and what it reads; with it, the report is
        unchecked, and a listed layer is stale."""
        (problem,) = _judged("inverter", no_check="logic")[1]
        self.assertIn(
            "//t:inverter's unchecked names electromigration ('logic'), but its "
            "spec declares the DC state midway, at which the check reads its "
            "wires' and cuts' currents",
            problem,
        )
        report, problems = _judged("idle", no_check="logic")
        self.assertEqual((report.unchecked, problems), ("logic", []))
        self.assertEqual(
            summary(report),
            f"Electromigration of {report.cell} on gf180mcuD: unchecked: logic",
        )
        (problem,) = _judged("idle", "logic", {("vdd", "m1"): Known(2.0, "why")})[1]
        self.assertIn(
            "known_violations lists vdd: m1, which the check doesn't measure on "
            "gf180mcuD: logic",
            problem,
        )

    def test_a_block_of_blocks(self) -> None:
        """A cell that places others is measured flat, its children's wires
        carrying their currents, on its nets as it names it; its target's
        opt-out stays strict, and a shortfall listed that isn't fails."""
        report, problems = _chain("chain")
        self.assertEqual((report.unchecked, problems), ("", []))
        amperes = {net.net: net.amperes / MA for net in report.nets}
        self.assertEqual(set(amperes), {"vdd", "vss", "mid", "y"})
        for net, expected in (("vdd", 0.15), ("vss", 0.15), ("mid", 0.05), ("y", 0.1)):
            self.assertAlmostEqual(amperes[net], expected, places=9)
        # The stages' rails are theirs, X2's carrying the more; the wire
        # across them, which joins vdd's straps to its pin, is the chain's.
        rail = layer_of(report, "vdd", "m1").worst
        self.assertEqual((rail.instance, rail.instance_net), ("X2", "vdd"))
        wire = layer_of(report, "vdd", "m4").worst
        self.assertEqual((wire.instance, wire.instance_net), ("", ""))
        (problem,) = _chain("chain", no_check="logic")[1]
        self.assertIn("unchecked names electromigration ('logic')", problem)
        (problem,) = _chain("chain", known={("vdd", "m1"): Known(2.0, "why")})[1]
        self.assertIn("known_violations lists vdd: m1, whose worst wire", problem)

    def test_a_shortfall_in_a_childs_cell_is_the_parents(self) -> None:
        """Every wire and cut over its limit counts against the parent,
        wherever it lies, as the parent's test has no figure of the
        child's own: the parent lists it. The report names the instance
        that holds it, and marks it for a reader where the child's own
        target lists its net and layer too, not where the instance is the
        child at other parameters."""
        report, problems = _chain("chain_over")
        m1 = layer_of(report, "vdd", "m1")
        worst = m1.over[0]
        self.assertIn(worst.instance, ("X1", "X2"))
        self.assertEqual((worst.instance_net, worst.inner), ("vdd", ""))
        self.assertTrue(any("vdd: m1 is over its limit" in p for p in problems))
        # A cut array that a stage's cell draws is the stage's; the
        # chain's own via3 where its m4 lands, the chain's.
        via1 = layer_of(report, "vdd", "via1").over[0]
        self.assertIn(via1.instance, ("X1", "X2"))
        self.assertEqual(layer_of(report, "vdd", "via3").worst.instance, "")
        ratio = m1.worst.ratio
        listed = {INVERTER: {("vdd", "m1"): Known(ratio * 1.01, "the stage's own")}}
        report, problems = _chain("chain_over_stage", children=listed)
        m1 = layer_of(report, "vdd", "m1")
        self.assertEqual({wire.inner for wire in m1.over}, {"//t:inverter"})
        self.assertTrue(any("vdd: m1 is over its limit" in p for p in problems))
        self.assertIn(
            "some in children's cells whose targets list them too: //t:inverter",
            summary(report),
        )
        # The parent lists it.
        report, problems = _chain(
            "chain_over_stage",
            known={("vdd", "m1"): Known(ratio * 1.01, "why")},
            children=listed,
        )
        self.assertFalse([p for p in problems if "vdd: m1" in p])
        # At other parameters, the instance is no child of the chain's: the
        # readings that the check is given of the child at 3 um name none,
        # as `chain_over`'s, whose report its listing marks no wire of.
        for width, named in (
            (units.um(2), {"X1": INVERTER, "X2": INVERTER}),
            (units.um(3), {}),
        ):
            inputs = fixtures.chained(20 * MA, 20 * MA, width)("gf180mcuD")
            self.assertEqual(dict(inputs.readings.message.children), named)
        report, _ = _chain("chain_over", children=listed)
        self.assertEqual(
            {wire.inner for wire in layer_of(report, "vdd", "m1").over}, {""}
        )

    def test_a_pdk_without_limits(self) -> None:
        """A descriptor that gives no limits fails the check, naming the
        PDK, rather than leaving its blocks unchecked; a target that opts
        out stays unchecked, for its own reason."""
        report, problems = _judged("bare")
        (problem,) = problems
        self.assertIn(
            "//t:inverter on gf180mcuD: gf180mcuD's descriptor gives no "
            "electromigration limits",
            problem,
        )
        self.assertEqual(report.error, problem)
        self.assertEqual(report.unchecked, "")
        report, problems = _judged("bare_idle", no_check="logic")
        self.assertEqual((report.unchecked, problems), ("logic", []))

    def test_a_use_hotter_than_every_column(self) -> None:
        """sky130A's limits are tabulated at 90 C alone, so a use at 125 C
        fails, never extrapolated."""
        (problem,) = _judged("inverter", pdk="sky130A")[1]
        self.assertIn(
            "no source covers sky130A at 125 °C: its electromigration limits "
            "are tabulated at 90 °C",
            problem,
        )

    def test_whose_each_limit_is(self) -> None:
        """At a use above gf180mcuD's hottest column, held to a column of
        Ledare's own: each limited layer names it, the report its words,
        with how many layers it held, and its derating; the MIM top
        plate's figure, which the inverter has no plate to hold, held none.
        At a use that the PDK's own columns cover, the column holds
        nothing, and isn't named."""
        report = _report("estimated")
        self.assertEqual(report.error, "")
        self.assertEqual(report.limits_c, 150)
        limited = [m for net in report.nets for m in net.layers if m.worst.limit_ma]
        self.assertTrue(limited)
        self.assertEqual({m.estimate for m in limited}, {"estimated_column"})
        self.assertEqual(
            [(e.figure, e.estimate, e.held) for e in report.estimated],
            [
                ("150 °C", "estimated_column", len(limited)),
                ("150 °C: capm", "estimated_plate", 0),
            ],
        )
        self.assertEqual(report.estimated_derating, 0.5)
        report = _report("estimated_covered")
        self.assertEqual(_in_process("estimated_covered"), report)
        self.assertEqual(report.limits_c, 125)
        self.assertEqual({m.estimate for net in report.nets for m in net.layers}, {""})
        self.assertEqual(
            [(e.figure, e.held) for e in report.estimated], [("125 °C: capm", 0)]
        )
        self.assertEqual(report.estimated_derating, 0)
        # Declined, the column leaves the use above the hottest uncovered,
        # and the report's error names the decline.
        uncovered = _report("declined")
        self.assertIn("no source covers gf180mcuD at 150 °C", uncovered.error)
        self.assertIn("the target declines estimated_column", uncovered.error)

    def test_current_with_no_way_out(self) -> None:
        """Current into a piece of metal that no pin leads out of, vdd's
        without its pins, fails the test at each condition, and is the
        report's error, a line each, beside what it measured."""
        report, problems = _judged("no_way_out")
        # Five MOSFET corners, each with five passive corners, at three
        # supplies.
        self.assertEqual(len(problems), 75)
        self.assertEqual(report.error.splitlines(), problems)
        self.assertEqual(
            problems[0],
            "midway at tt, 125 °C, vdd 2.97 V: -100 uA enters a piece of vdd's "
            "metal that no pin leads out of",
        )
        self.assertIn("vss", [net.net for net in report.nets])
        self.assertIn(
            "  Current with no way out as drawn:\n    midway at tt", summary(report)
        )

    def test_the_uses_lifetime(self) -> None:
        report, problems = _judged("inverter")
        self.assertEqual(problems, [])
        self.assertEqual(
            report.conditions,
            "tt, ff, ss, fs and sf, passives tt, ll, hh, hl and lh, 125 °C, "
            "vdd 2.97, 3.3 and 3.63 V",
        )
        self.assertEqual(list(report.states), ["midway"])
        (problem,) = _judged("hot")[1]
        self.assertIn("no source covers gf180mcuD at 130 °C", problem)
        report, (problem,) = _judged("no_lifetime")
        self.assertIn(
            "//t:inverter on gf180mcuD: its requirements don't set lifetime", problem
        )
        # Nothing measured: the error alone.
        self.assertEqual(
            summary(report),
            f"Electromigration of {report.cell} on gf180mcuD: not measured: {problem}",
        )

    def test_every_corner_at_the_uses_supplies(self) -> None:
        """The use's supplies and temperature, and every combination of a
        MOSFET corner and a passive corner, the typical ones first, are the
        conditions that the check simulates, and nothing else; its supplies
        as it states them, 1.2 of nominal too, which a test's would be capped
        at gf180mcuD's 3.63 V, as a use's are never capped (`use_supplies`):
        the voltage check holds them to the figures; each figure
        is named with the one at which it is worst, here the highest supply
        and the passive corner, of those that put the most through it, that
        comes first: ll and lh, whose resistors draw alike, put the same,
        and ll, which comes before lh, is named (the fixture `corners`)."""
        spec = inverter_spec(celsius=85, scales=(0.8, 1.2))
        conditions = conditions_of(spec, TECH, "//t:inverter")
        corners = ("tt", "ff", "ss", "fs", "sf")
        passives = ("tt", "ll", "hh", "hl", "lh")
        self.assertEqual(
            [
                (c.corner, c.passive_corner, c.temperature_c, c.supply_scale)
                for c in conditions
            ],
            [
                (corner, passive, 85, scale)
                for corner in corners
                for passive in passives
                for scale in (0.8, 1.2)
            ],
        )
        self.assertEqual(
            sorted(corners), [c.name for c in GF180.descriptor.simulation.corners]
        )
        for corner in GF180.descriptor.simulation.corners:
            self.assertEqual(sorted(passives), [p.name for p in corner.passive_corners])
        given: list[Condition] = []

        def simulate(s: Spec[Any, Any], at: Sequence[Condition]) -> dict[At, Measured]:
            given.extend(at)
            return fixtures.by_corner(s, at)

        # What `measure_target` asks of the pool, in process, as a sweep
        # runs it: the conditions, in their order, and no other; and the
        # report that the action writes of the same.
        cell, package = drawn_inverter()
        readings = pool_readings.of_spec(
            spec, INVERTER, "gf180mcuD", "electromigration", currents=simulate
        )
        measured = measure_target(cell, package, TECH, readings, INVERTER)
        self.assertEqual(given, conditions)
        self.assertEqual(measured, _report("corners"))
        report, problems = _judged("corners")
        self.assertEqual(problems, [])
        self.assertEqual(
            report.conditions,
            "tt, ff, ss, fs and sf, passives tt, ll, hh, hl and lh, 85 °C, "
            "vdd 2.64 and 3.96 V",
        )
        self.assertEqual(report.limits_c, 85)
        # Each layer that carries vdd's current names the condition that puts
        # the most through it; m2, which carries only the solve's rounding,
        # 1e-14 of the net's largest, ties at every condition, and names the
        # first (`ties.NOISE`).
        vdd = next(n for n in report.nets if n.net == "vdd").layers
        largest = max(measured.worst.ratio for measured in vdd)
        for measured in vdd:
            with self.subTest(measured.layer):
                carries = measured.worst.ratio > NOISE * largest
                self.assertEqual(carries, measured.layer != "m2")
                self.assertEqual(
                    measured.worst.condition,
                    "tt, passives ll, 85 °C, vdd 3.96 V"
                    if carries
                    else "tt, 85 °C, vdd 2.64 V",
                )


class OptOutTest(unittest.TestCase):
    """What an unchecked target's report says of its spec."""

    def test_the_report_says_what_the_spec_declares_and_refuses(self) -> None:
        """A spec that declares DC states and refuses activities, and one
        that declares activities and refuses DC states: the report of what
        the check measured says what each declares and why it declares none
        of the other, as does that of a spec that refuses both."""
        for case, declared, no_operating_point, no_activity in (
            (
                "inverter",
                ["the DC state midway"],
                "",
                "the inverter held midway, biased at DC",
            ),
            (
                "logic",
                ["the activity cycling"],
                "CMOS logic: no current at rest but leakage",
                "",
            ),
            (
                "idle",
                [],
                "CMOS logic: no current at rest but leakage",
                "a fixture whose input nothing drives",
            ),
        ):
            with self.subTest(case=case):
                report, _ = _judged(case)
                self.assertEqual(
                    (
                        list(report.declared),
                        report.no_operating_point,
                        report.no_activity,
                    ),
                    (declared, no_operating_point, no_activity),
                )
                self.assertEqual(report.steering, "")

    def test_an_unchecked_layout_simulates_nothing(self) -> None:
        """A block without a spec, and a spec that declares no DC state and
        no activity, are reported as unchecked, why, without simulating or
        measuring: their fixtures' readings lack the pool's part, and are
        written only as the program reads none of it."""
        for case, why in (
            ("no_spec", "//t:inverter has no spec"),
            (
                "idle",
                "its spec declares no DC state and no activity: CMOS logic: no "
                "current at rest but leakage; a fixture whose input nothing drives",
            ),
        ):
            with self.subTest(why=why):
                report = _report(case)
                # As `measure_target` writes it in process, of currents that
                # fail if read.
                self.assertEqual(_in_process(case), report)
                cells = cell_pb2.Library.FromString(
                    _fixture_file(f"{case}_gf180mcuD.cells.binpb")
                )
                self.assertEqual((report.unchecked, report.error), (why, ""))
                self.assertEqual((report.cell, report.pdk), (cells.top, "gf180mcuD"))
                self.assertEqual(list(report.nets), [])


class SteeringTest(unittest.TestCase):
    """A block whose schematic has a differential pair at its inputs
    declares a hook that holds each above the other, or says why its use
    doesn't: the test's verdict on what the program reports of it, and the
    reports of the pair. What the crate finds of the pairs and the steered
    states is electromigration_fixtures_test.rs's."""

    def test_the_test_fails_on_it_whatever_was_measured(self) -> None:
        """The target's test fails on it alone, whatever its action
        measured, unless the target opts out, where the check reads
        nothing."""
        # What the program says of the inverter's spec that says
        # no_steering, as electromigration_fixtures_test.rs holds the
        # crate's `steering_problem` to say it.
        steering = (
            "//t:inv's spec says no_steering='a follower of a DC level', but its "
            "schematic has no differential pair at its inputs, two input ports "
            "that its symmetric or mirrored pairs map to each other, on the gates "
            "of a source-coupled pair: remove it from the spec's class statement"
        )
        measured = verification_pb2.ElectromigrationReport(
            cell="inv",
            pdk="gf180mcuD",
            states=["midway"],
            error="no way out",
            declared=["the DC state balanced"],
            steering=steering,
        )
        problems = judge(measured, "//t:inv", "", {})
        self.assertEqual(problems, [measured.steering])
        unchecked = verification_pb2.ElectromigrationReport(
            cell="pair", pdk="gf180mcuD", unchecked="its spec declares neither"
        )
        problems = judge(unchecked, "//t:pair", "logic", {})
        self.assertEqual((unchecked.unchecked, problems), ("logic", []))
        # Nothing measured and no error: the test fails, saying so.
        bare = verification_pb2.ElectromigrationReport(
            cell="inv", pdk="gf180mcuD", declared=["the DC state midway"]
        )
        self.assertEqual(
            judge(bare, "//t:inv", "", {}), ["the check measured nothing of inv"]
        )

    def test_how_the_pair_splits_its_current(self) -> None:
        """A steered DC state's split, as the crate gives it of the pair at
        the most even of its conditions (electromigration_fixtures_test.rs's
        `how_the_pair_splits_its_current`), in the summary, for people."""
        split = electromigration_report_pb2.SteeredSplit(
            state="high_inp",
            input="inp",
            image="inn",
            input_devices=["M1"],
            image_devices=["M2"],
            input_share=0.95,
            condition="ss",
            amperes=100e-6,
        )
        report = verification_pb2.ElectromigrationReport(
            cell="pair", pdk="gf180mcuD", states=["high_inp"], steered=[split]
        )
        self.assertIn(
            "  high_inp holds inp above inn: the pair's drains split 95.0 % (M1, "
            "on inp) to 5.0 % (M2, on inn) at its most even, 0.1 mA in all, at ss",
            summary(report),
        )

    def test_the_report_has_the_splits(self) -> None:
        """The program puts each steered DC state's split in the report that
        it measures: of the pair's row, placed unrouted, each state's
        currents through M1's and M2's drains (the fixture
        `pair_steered`)."""
        for report in (_report("pair_steered"), _in_process("pair_steered")):
            self.assertEqual(
                [(s.state, s.input, s.input_share) for s in report.steered],
                [("high_inn", "inn", 1.0), ("high_inp", "inp", 1.0)],
            )

    def test_a_spec_that_declares_nothing_has_no_steering_problem(self) -> None:
        """Of a spec that declares no DC state and no activity, which the
        check reports as unchecked, nothing is said of its steered states,
        though the schematic has a pair at its inputs (the fixture
        `pair_idle`)."""
        for report in (_report("pair_idle"), _in_process("pair_idle")):
            self.assertTrue(report.unchecked)
            self.assertEqual(report.steering, "")


class MeasureTargetTest(unittest.TestCase):
    """`measure_target`, the program run in process as a sweep runs it, of
    readings built in process (electromigration_fixtures.py's `REPORTED`):
    the report that its action's program wrote of the same inputs, each
    case's fixture; the pool's part read only where the check reads it, as
    a fixture that defers it holds, whose currents fail if read; and in
    process, the check's own error, which names no decline."""

    def test_every_fixture_in_process_as_its_action(self) -> None:
        for case in fixtures.REPORTED:
            for pdk in (
                ("gf180mcuD", "sky130A") if case == "inverter" else ("gf180mcuD",)
            ):
                with self.subTest(case=case, pdk=pdk):
                    if case == "declined":
                        self.assertEqual(
                            _in_process(case, pdk, in_process=False), _report(case, pdk)
                        )
                    else:
                        self.assertEqual(_in_process(case, pdk), _report(case, pdk))
        error = _in_process("declined").error
        self.assertIn("no source covers gf180mcuD at 150 °C", error)
        self.assertNotIn("declines", error)


if __name__ == "__main__":
    unittest.main()
