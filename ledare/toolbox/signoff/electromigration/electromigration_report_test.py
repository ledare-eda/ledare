# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests the check's program (electromigration_report.rs), run as its
action runs it, on the inverter of Ledare's own fixtures, with the test's
verdict on its report (the tests' program, signoff/reading_tests), the
pool's planner and the readings' program, the toolbox's, run as the pool's
and the readings' actions run them
(//ledare/toolbox/signoff:electromigration_planner and :pool_readings), and
the limits that the tool's filler gives of the block, as its action runs
it (fill_electromigration.rs)."""

from __future__ import annotations

import os
import subprocess
import tempfile
import unittest
from pathlib import Path

from google.protobuf import text_format
from python.runfiles import runfiles

from ledare import exceptions_pb2, taken_estimates, units
from ledare.layout.tech import Tech, TechError
from ledare.pdk import (
    answers_files,
    descriptor_answers,
    descriptor_answers_pb2,
    pdk_pb2,
)
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import testing as pdk_testing
from ledare.quantity.quantity import value_in
from ledare.runfiles import own_path
from ledare.signoff import programs, reports_pb2
from ledare.signoff.electromigration import electromigration_config_pb2
from ledare.signoff.electromigration.limits import limited
from ledare.signoff.electromigration.testing import drawn_inverter, lifetime
from ledare.signoff.electromigration.testing_pb2 import Use
from ledare.signoff.fixture_specs import fixture_specs
from ledare.signoff.reading_tests import processes
from ledare.sim import simulations_pb2
from ledare.spec import preparation_pb2
from ledare.toolbox.signoff.electromigration import check
from ledare.toolbox.signoff.electromigration.check import PROGRAM

# The stages of the electromigration check's pool, as its rule schedules
# them.
_STAGES = 2

# The pool's planner and the readings' program, by their paths in the
# runfiles, as the pool's and the readings' actions run them.
_PLANNER = own_path("ledare/toolbox/signoff/pools/electromigration_planner")
_READINGS = own_path("ledare/toolbox/signoff/pools/pool_readings")


def _limit(
    tech: Tech, layer: str, celsius: float, figure: str = "unidirectional"
) -> float:
    """`layer`'s `figure` of a current limit at `celsius`, in mA per um of a
    wire's width or per cut: of its one entry, on no conductor below, in
    the column that covers `celsius` (`Tech.limit_column`), as the crate
    `tech` reads it (ledare/layout/model/tech_tests.rs); none of a layer
    that the limits mark unlimited, which the crate refuses."""
    assert layer not in tech.unlimited, f"{layer} is unlimited"
    (limit,) = [
        found
        for found in tech.limit_column(celsius).limits
        if found.layer == layer and not found.below
    ]
    return value_in(getattr(limit, figure), "mA" if tech.is_cut(layer) else "mA/um")


def _hooks(spec: str) -> str:
    """The path of the hooks' file of the fixture's spec `spec`
    (ledare/signoff/fixture_specs), as an action is given a block's."""
    files = runfiles.Create()
    assert files is not None
    found = files.Rlocation(fixture_specs.hooks_path(spec))
    assert found is not None
    return found


class _Files:
    """The inverter's layout, circuit, parameters and requirements, and
    gf180mcuD's descriptor and simulator's configuration, written where a
    target's arguments would name them, each as its action is given it."""

    def __init__(self, directory: Path) -> None:
        cell, package = drawn_inverter()
        self.cells = directory / "cells.binpb"
        self.cells.write_bytes(cell.library("gf180mcuD").SerializeToString())
        self.circuit = directory / "circuit.binpb"
        self.circuit.write_bytes(package.SerializeToString())
        self.descriptor = directory / "gf180mcuD.binpb"
        self.descriptor.write_bytes(
            pdk_testing.load("gf180mcuD").descriptor.SerializeToString()
        )
        self.facts = directory / "gf180mcuD_facts.binpb"
        self.facts.write_bytes(
            pdk_lib.simulator_facts_of(
                pdk_testing.load("gf180mcuD")
            ).SerializeToString()
        )
        self.parameters = directory / "parameters.binpb"
        self.parameters.write_bytes(units.um(2).SerializeToString(deterministic=True))
        self.requirements = directory / "requirements.binpb"
        self.requirements.write_bytes(
            Use(lifetime=lifetime()).SerializeToString(deterministic=True)
        )

    def arguments(self, spec: str) -> list[str]:
        """The arguments of the pool's files that its planner and its
        readings' program take, of the inverter whose spec is the fixture's
        spec `spec` (`inverter_idle`, `inverter_biased`)."""
        return [
            "--block=//t:inverter",
            "--pdk=gf180mcuD",
            f"--descriptor={self.descriptor}",
            f"--facts={self.facts}",
            f"--circuit={self.circuit}",
            f"--spec-file={_hooks(spec)}",
            f"--parameters-file={self.parameters}",
            f"--requirements-file={self.requirements}",
        ]

    def planned(
        self, spec: str, plan: Path, simulations: Path, *extra: str
    ) -> preparation_pb2.Preparation:
        """The plan that the pool's planner writes into `plan` of its first
        stage, its simulations into `simulations`, of the inverter
        whose spec is `spec`, with `extra` arguments, by gf180mcuD's answers
        file of the pool's programs. Raises what the planner failed with."""
        programs.ran(
            _PLANNER,
            [
                *self.arguments(spec),
                f"--answers={answers_files.path('gf180mcuD', 'pool')}",
                f"--simulation-plan-out={plan}",
                f"--simulation-simulations-out={simulations}",
                f"--simulation-stages={_STAGES}",
                *extra,
            ],
        )
        return preparation_pb2.Preparation.FromString(plan.read_bytes())


class CommandTest(unittest.TestCase):
    """The test and the planner, from their arguments."""

    def setUp(self) -> None:
        self.directory = Path(tempfile.mkdtemp())
        self.files = _Files(self.directory)

    def _report(
        self, descriptor: bytes | None = None
    ) -> reports_pb2.ElectromigrationReport:
        """The report that the action writes, of the inverter whose spec
        declares no DC state and no activity, from the readings that the
        pool's readings action writes of its empty pool, which its planner
        planned complete in its last stage, on gf180mcuD's descriptor or
        `descriptor`."""
        manifest = self.directory / "manifest.binpb"
        planned = self.files.planned(
            "inverter_idle",
            manifest,
            self.directory / "manifest_simulations.binpb",
            "--simulation-final",
        )
        self.assertEqual(list(planned.invocations), [])
        read = self.directory / "electromigration_readings.binpb"
        programs.ran(
            _READINGS,
            [
                *self.files.arguments("inverter_idle"),
                f"--pool-answers={answers_files.path('gf180mcuD', 'pool')}",
                f"--simulation-manifest={manifest}",
                f"--readings=electromigration={read}",
            ],
        )
        written = programs.run(
            PROGRAM,
            [
                "report",
                "--cells={cells}",
                "--circuit={circuit}",
                "--pdk=gf180mcuD",
                "--descriptor={descriptor}",
                "--block=//t:inverter",
                "--config={config}",
                "--readings={readings}",
                "--report={report}",
            ],
            {
                "cells": self.files.cells,
                "circuit": self.files.circuit,
                "descriptor": descriptor
                or pdk_testing.load("gf180mcuD").descriptor.SerializeToString(),
                "config": check.config(
                    pdk_testing.load("gf180mcuD")
                ).SerializeToString(),
                "readings": read,
            },
            ["report"],
        )["report"]
        report = self.directory / "electromigration_report.binpb"
        report.write_bytes(written)
        return reports_pb2.ElectromigrationReport.FromString(written)

    def _check(
        self, *extra: str
    ) -> tuple[int, str, reports_pb2.ElectromigrationReport]:
        """What the test returns and prints, of the report that the action
        wrote, and the report that it writes."""
        self._report()
        outputs = self.directory / "outputs"
        outputs.mkdir(exist_ok=True)
        status, printed = processes.run(
            processes.READING,
            [
                "electromigration",
                f"--report={self.directory / 'electromigration_report.binpb'}",
                "--block=//t:inverter",
                *extra,
            ],
            outputs,
        )
        report = text_format.Parse(
            (outputs / "electromigration_report.txtpb").read_text(),
            reports_pb2.ElectromigrationReport(),
        )
        return status, printed, report

    def test_the_report_says_what_the_spec_leaves_out(self) -> None:
        """The action measures what the spec declares, without the target's
        opt-out, which reaches the test alone: unchecked, with the spec's
        reasons for each."""
        report = self._report()
        self.assertEqual(
            report.unchecked,
            "its spec declares no DC state and no activity: CMOS logic: no "
            "current at rest but leakage; a fixture whose input nothing drives",
        )
        self.assertEqual(
            (report.no_operating_point, report.no_activity),
            (
                "CMOS logic: no current at rest but leakage",
                "a fixture whose input nothing drives",
            ),
        )

    def test_a_target_that_opts_out(self) -> None:
        """The test of a target whose spec declares no DC state and no
        activity passes where the target opts out, its report unchecked for
        the target's reason, and fails where it doesn't, or where it lists
        a shortfall that the check doesn't measure."""
        unchecked_path = self.directory / "em_unchecked.binpb"
        unchecked_path.write_bytes(
            exceptions_pb2.CheckExceptions(
                check="electromigration", unchecked_why="logic"
            ).SerializeToString()
        )
        status, printed, report = self._check(
            f"--listed=electromigration|{unchecked_path}"
        )
        self.assertEqual((status, report.unchecked), (0, "logic"))
        self.assertIn(": unchecked: logic\n", printed)
        status, printed, _ = self._check()
        self.assertEqual(status, 1)
        self.assertIn(
            "The electromigration check fails:\n  //t:inverter has a spec", printed
        )
        both_path = self.directory / "em_both.binpb"
        both_path.write_bytes(
            exceptions_pb2.CheckExceptions(
                check="electromigration",
                unchecked_why="logic",
                items=[
                    exceptions_pb2.ExtractedItem(name="vdd: m1", at_most=2, why="why")
                ],
            ).SerializeToString()
        )
        status, printed, _ = self._check(f"--listed=electromigration|{both_path}")
        self.assertEqual(status, 1)
        self.assertIn(
            "known_violations lists vdd: m1, which the check doesn't", printed
        )

    def test_a_descriptor_without_rules(self) -> None:
        """A descriptor whose layout rules the program can't read fails it,
        with tech.py's TechError in the rules' words, as main.py's `Tech`
        raised it."""
        descriptor = pdk_pb2.Pdk()
        descriptor.CopyFrom(pdk_testing.load("gf180mcuD").descriptor)
        descriptor.ClearField("layout")
        with self.assertRaisesRegex(
            TechError, "^gf180mcuD's descriptor has no layout rules$"
        ):
            self._report(descriptor.SerializeToString())

    def test_an_empty_report_fails(self) -> None:
        """A report that names no cell, which no action writes whole, is
        refused rather than read as a pass."""
        empty = self.directory / "empty.binpb"
        empty.write_bytes(b"")
        with self.assertRaisesRegex(ValueError, "is no ElectromigrationReport"):
            processes.run(
                processes.READING,
                ["electromigration", f"--report={empty}", "--block=//t:inverter"],
                self.directory,
            )

    def test_the_pools_plan(self) -> None:
        """The planner plans each DC state's first stage once for the
        conditions of the use that differ only in their passive corner,
        every MOSFET corner at each supply, 15 stored entries of the 75
        logical ones, every MOSFET corner with every passive corner at each
        supply, its simulations once each: the inverter's circuit, without the
        PDK's resistors and capacitors, simulates alike at every passive
        corner (layout_pool.rs's `pooled`). It plans nothing for a spec that
        declares neither, and fails where its last stage leaves a state
        unfinished, in its words, writing no plan."""
        plan = self.directory / "plan.binpb"

        def simulations(name: str) -> Path:
            return self.directory / f"{name}_simulations.binpb"

        def planned(name: str) -> simulations_pb2.StageSimulations:
            return simulations_pb2.StageSimulations.FromString(
                simulations(name).read_bytes()
            )

        found = self.files.planned("inverter_biased", plan, simulations("biased"))
        self.assertEqual(len(found.invocations), 15)
        self.assertFalse(any(i.complete for i in found.invocations))
        self.assertEqual(len(planned("biased").simulations), 15)
        idle = self.files.planned("inverter_idle", plan, simulations("idle"))
        self.assertEqual(list(idle.invocations), [])
        self.assertEqual(list(planned("idle").simulations), [])
        plan.unlink()
        with self.assertRaisesRegex(
            ValueError,
            "^the DC states' and the activities' currents exceeded their "
            "allocated stages$",
        ):
            self.files.planned(
                "inverter_biased", plan, simulations("final"), "--simulation-final"
            )
        self.assertFalse(plan.exists())


# sky130A's column at 125 °C, Ledare's estimate, which the pool's planning
# reads, and its m1's figure there, 0.374 of the 90 °C one, 2.8 mA per um.
_COLUMN = "estimated_electromigration_at_125c"
_M1_AT_90 = 2.8


def _runfile(path: str) -> str:
    files = runfiles.Create()
    assert files is not None
    found = files.Rlocation(own_path(f"pdks/sky130A/{path}"))
    assert found is not None
    return found


class PlannedLimitsTest(unittest.TestCase):
    """sky130A's limits as the report takes them, from the configuration
    that the tool's filler writes of the block's extraction's file of what
    it takes of them, of the column alone and with licon's too: Ledare's
    column at 125 °C, the block's own derating in its place, or none, where
    the block declines it."""

    def _answers(
        self,
        declined: list[str],
        overrides: dict[str, float],
        checked: bool,
        out: Path,
    ) -> Path:
        licon = "estimated_licon_electromigration"
        taken = out.with_suffix(".taken.binpb")
        taken.write_bytes(
            taken_estimates.message(declined, overrides).SerializeToString()
        )
        files = runfiles.Create()
        assert files is not None
        filler = files.Rlocation(os.environ["FILL_ELECTROMIGRATION"])
        assert filler is not None
        subprocess.run(
            [
                filler,
                "--pdk=sky130A",
                f"--config={_runfile('sky130A_electromigration_config.binpb')}",
                f"--planned={_runfile(f'sky130A_{_COLUMN}_read.binpb')}",
                *(
                    [f"--estimate={_runfile(f'sky130A_{licon}_read.binpb')}"]
                    if checked
                    else []
                ),
                f"--taken-estimates={taken}",
                f"--out={out}",
            ],
            check=True,
        )
        config = electromigration_config_pb2.ElectromigrationConfig.FromString(
            out.read_bytes()
        )
        answers = descriptor_answers_pb2.DescriptorAnswers(
            fills=config.fills, planned=config.planned
        )
        answers.answers.electromigration.CopyFrom(config.answers)
        out.write_bytes(answers.SerializeToString())
        return out

    def test_the_column_as_the_block_takes_it(self) -> None:
        pdk = pdk_testing.load("sky130A")
        directory = Path(tempfile.mkdtemp())
        for overridden, share in (
            ({}, 0.374),
            ({_COLUMN: 0.5}, 0.5),
        ):
            for checked in (False, True):
                with self.subTest(overridden=overridden, checked=checked):
                    out = self._answers([], overridden, checked, directory / "a.binpb")
                    tech = Tech(limited(pdk, descriptor_answers.read(out)).pdk)
                    self.assertAlmostEqual(_limit(tech, "m1", 125), share * _M1_AT_90)
        out = self._answers([_COLUMN], {}, False, directory / "d.binpb")
        tech = Tech(limited(pdk, descriptor_answers.read(out)).pdk)
        with self.assertRaisesRegex(TechError, "no source covers sky130A at 125 °C"):
            tech.limit_column(125)


if __name__ == "__main__":
    unittest.main()
