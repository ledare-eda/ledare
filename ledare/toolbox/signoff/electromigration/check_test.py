# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests check.py: the check of the inverter, of a chain of two and of a
differential pair, as a target's action runs it, of the reports that its
program wrote of the check's fixtures (electromigration_fixtures.py) and
the inputs that they are written of: the readings' children, by their
parameters; whose each limit is; the conditions that the check simulates;
an unchecked target's report on its own; the splits of a pair's steered
states; and `measure_target`, the program run in process as a sweep runs
it, of the inputs that each fixture is written of, its readings built in
process: the fixture's report, the conditions that it asks for, and none
of the pool read where the check reads none. How the target's test judges
the fixtures' reports is the judge's crate's tests'
(electromigration_reading_tests.rs), where this file's cases of it moved
(16i-14b); what the crate finds of the fixtures' pairs and steered states
is electromigration_fixtures_test.rs's."""

from __future__ import annotations

import unittest
from collections.abc import Sequence
from pathlib import Path
from typing import Any

from python.runfiles import runfiles

from ledare import units
from ledare.layout import cell_pb2
from ledare.layout.tech import Tech
from ledare.runfiles import own_path
from ledare.signoff import pool_readings
from ledare.signoff.electromigration import electromigration_report_pb2
from ledare.signoff.electromigration.at import At
from ledare.signoff.electromigration.entering import Measured
from ledare.signoff.electromigration.testing import (
    GF180,
    MA,
    TECH,
    drawn_inverter,
    inverter_spec,
)
from ledare.signoff.electromigration.use import conditions_of
from ledare.spec.conditions import Condition
from ledare.spec.spec import Spec
from ledare.toolbox.ngspice import simulation as simulation_lib
from ledare.toolbox.signoff.electromigration import (
    electromigration_fixtures as fixtures,
)
from ledare.toolbox.signoff.electromigration.check import measure_target

# The inverter's target (electromigration_fixtures.py).
INVERTER = "//t:inverter"

Report = electromigration_report_pb2.ElectromigrationReport

# How far below its net's largest ratio a layer's worst carries only the
# solve's rounding, and so ties at every condition: the measuring's
# `NOISE` (worst.rs), which this test, of the program's reports, doesn't
# link.
NOISE = 1e-7


def _fixture_file(name: str) -> bytes:
    """The file `name` of the package's fixtures, which the build writes
    (electromigration_fixtures.py)."""
    rlocation = own_path(f"ledare/toolbox/signoff/electromigration/fixtures/{name}")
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
    """The check as a target's action runs it, of the fixtures' inputs."""

    def test_a_childs_readings_name_it_by_its_parameters(self) -> None:
        """The readings that the check is given of the chain name the child
        at 2 um, as the chain places it, by each instance, and of the child
        at 3 um none, so that the report names no child of its wires."""
        for width, named in (
            (units.um(2), {"X1": INVERTER, "X2": INVERTER}),
            (units.um(3), {}),
        ):
            inputs = fixtures.chained(20 * MA, 20 * MA, width)("gf180mcuD")
            self.assertEqual(dict(inputs.readings.message.children), named)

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
            sorted(corners),
            [c.name for c in simulation_lib.simulation_of(GF180).corners],
        )
        for corner in simulation_lib.simulation_of(GF180).corners:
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
        # Each layer that carries vdd's current names the condition that puts
        # the most through it; m2, which carries only the solve's rounding,
        # 1e-14 of the net's largest, ties at every condition, and names the
        # first (`NOISE`).
        vdd = next(n for n in measured.nets if n.net == "vdd").layers
        largest = max(layer.worst.ratio for layer in vdd)
        for layer in vdd:
            with self.subTest(layer.layer):
                carries = layer.worst.ratio > NOISE * largest
                self.assertEqual(carries, layer.layer != "m2")
                self.assertEqual(
                    layer.worst.condition,
                    "tt, passives ll, 85 °C, vdd 3.96 V"
                    if carries
                    else "tt, 85 °C, vdd 2.64 V",
                )


class OptOutTest(unittest.TestCase):
    """What an unchecked target's report says of its spec. What a judged
    report says that its spec declares and refuses is the judge's crate's
    tests' (`the_report_says_what_the_spec_declares_and_refuses`)."""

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
    """The reports of a block whose schematic has a differential pair at
    its inputs. What the crate finds of the pairs and the steered states is
    electromigration_fixtures_test.rs's, and the test's verdict on them the
    judge's crate's tests'."""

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
