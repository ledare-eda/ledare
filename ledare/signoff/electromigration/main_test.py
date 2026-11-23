"""Tests main.py: the check's command line, on the inverter of Ledare's
own, from files as a target's are: the block's spec built from its
generator, parameters and requirements, the report action, with the test
of a target that opts out (ledare/signoff/reading.py's), and its pool's
plan."""

from __future__ import annotations

import argparse
import contextlib
import io
import os
import tempfile
import unittest
from pathlib import Path
from unittest import mock

from google.protobuf import text_format

from ledare import exceptions_pb2, units
from ledare.layout.tech import Tech, TechError
from ledare.pdk import pdk as pdk_lib
from ledare.signoff import reading, verification_pb2
from ledare.signoff.electromigration.main import _spec, _spec_class, limits, main
from ledare.signoff.electromigration.testing import (
    GF180,
    BiasedSpec,
    drawn_inverter,
    inverter,
    lifetime,
)
from ledare.signoff.electromigration.testing_pb2 import Use
from ledare.spec import preparation_pb2

_TESTING = "ledare.signoff.electromigration.testing"


class _Files:
    """The inverter's layout, circuit, parameters and requirements, written
    where a target's arguments would name them."""

    def __init__(self, directory: Path) -> None:
        cell, package = drawn_inverter()
        self.cells = directory / "cells.binpb"
        self.cells.write_bytes(cell.library("gf180mcuD").SerializeToString())
        self.circuit = directory / "circuit.binpb"
        self.circuit.write_bytes(package.SerializeToString())
        self.parameters = directory / "parameters.txtpb"
        self.parameters.write_text(text_format.MessageToString(units.um(2)))
        self.requirements = directory / "requirements.txtpb"
        self.requirements.write_text(
            text_format.MessageToString(Use(lifetime=lifetime()))
        )

    def arguments(self, spec: str) -> list[str]:
        return [
            "--pdk=gf180mcuD",
            f"--circuit={self.circuit}",
            "--block=//t:inverter",
            f"--generator={_TESTING}:inverter",
            f"--spec={_TESTING}:{spec}",
            f"--parameters-file={self.parameters}",
            f"--requirements-file={self.requirements}",
        ]


class SpecTest(unittest.TestCase):
    """The block's spec, from the files that its target names."""

    def setUp(self) -> None:
        self.files = _Files(Path(tempfile.mkdtemp()))

    def _args(self, generator: str, spec: str) -> argparse.Namespace:
        return argparse.Namespace(
            generator=f"{_TESTING}:{generator}",
            spec=f"{_TESTING}:{spec}",
            parameters_file=str(self.files.parameters),
            requirements_file=str(self.files.requirements),
        )

    def test_the_blocks_spec_from_its_files(self) -> None:
        package = inverter(units.um(2), GF180).package
        spec = _spec(self._args("inverter", "BiasedSpec"), GF180, package, Path)
        self.assertIsInstance(spec, BiasedSpec)
        self.assertEqual(spec.dut.package, package)
        self.assertEqual(spec.requirements, Use(lifetime=lifetime()))

    def test_what_it_refuses(self) -> None:
        """A generator that doesn't build the circuit that was laid out, a
        generator that isn't one, and a spec that isn't one."""
        wider = inverter(units.um(3), GF180).package
        with self.assertRaisesRegex(
            ValueError, "doesn't build the circuit that was laid out"
        ):
            _spec(self._args("inverter", "BiasedSpec"), GF180, wider, Path)
        package = inverter(units.um(2), GF180).package
        with self.assertRaisesRegex(TypeError, "is not a schematic generator"):
            _spec(self._args("BiasedSpec", "BiasedSpec"), GF180, package, Path)
        with self.assertRaisesRegex(TypeError, f"{_TESTING}:inverter is not a Spec"):
            _spec_class(f"{_TESTING}:inverter")


class CommandTest(unittest.TestCase):
    """The test and the planner, from their arguments."""

    def setUp(self) -> None:
        self.directory = Path(tempfile.mkdtemp())
        self.files = _Files(self.directory)

    def _report(self) -> verification_pb2.ElectromigrationReport:
        """The report that the action writes, of the inverter whose spec
        declares no DC state and no activity."""
        report = self.directory / "electromigration_report.binpb"
        status = main(
            [
                "report",
                f"--cells={self.files.cells}",
                *self.files.arguments("IdleSpec"),
                f"--report={report}",
            ]
        )
        self.assertEqual(status, 0)
        return verification_pb2.ElectromigrationReport.FromString(report.read_bytes())

    def _check(
        self, *extra: str
    ) -> tuple[int, str, verification_pb2.ElectromigrationReport]:
        """What the test returns and prints, of the report that the action
        wrote, and the report that it writes."""
        self._report()
        outputs = self.directory / "outputs"
        outputs.mkdir(exist_ok=True)
        printed = io.StringIO()
        with (
            mock.patch.dict(os.environ, {"TEST_UNDECLARED_OUTPUTS_DIR": str(outputs)}),
            contextlib.redirect_stdout(printed),
        ):
            status = reading.main(
                [
                    "electromigration",
                    f"--report={self.directory / 'electromigration_report.binpb'}",
                    "--block=//t:inverter",
                    *extra,
                ]
            )
        report = text_format.Parse(
            (outputs / "electromigration_report.txtpb").read_text(),
            verification_pb2.ElectromigrationReport(),
        )
        return status, printed.getvalue(), report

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

    def test_an_empty_report_fails(self) -> None:
        """A report that names no cell, which no action writes whole, is
        refused rather than read as a pass."""
        empty = self.directory / "empty.binpb"
        empty.write_bytes(b"")
        with self.assertRaisesRegex(ValueError, "is no ElectromigrationReport"):
            reading.main(
                [
                    "electromigration",
                    f"--report={empty}",
                    "--block=//t:inverter",
                ]
            )

    def test_the_pools_plan(self) -> None:
        """The planner plans each DC state's first stage at every condition
        of the use, every MOSFET corner with every passive corner at each
        supply, its requests once each: the inverter's circuit, without the
        PDK's resistors and capacitors, simulates alike at every passive
        corner. It plans nothing for a spec that declares neither, and
        fails where its last stage leaves a state unfinished."""
        plan = self.directory / "plan.binpb"
        requests = self.directory / "requests"

        def planned(spec: str, *extra: str) -> preparation_pb2.Preparation:
            for path in requests.glob("*"):
                path.unlink()
            arguments = [
                "plan",
                *self.files.arguments(spec),
                f"--simulation-plan-out={plan}",
                f"--simulation-requests-out={requests}",
                *extra,
            ]
            self.assertEqual(main(arguments), 0)
            return preparation_pb2.Preparation.FromString(plan.read_bytes())

        found = planned("BiasedSpec")
        self.assertEqual(len(found.invocations), 75)
        self.assertFalse(any(i.complete for i in found.invocations))
        self.assertEqual(len(list(requests.iterdir())), 15)
        self.assertEqual(list(planned("IdleSpec").invocations), [])
        self.assertEqual(list(requests.iterdir()), [])
        with self.assertRaisesRegex(ValueError, "exceeded their allocated stages"):
            planned("BiasedSpec", "--simulation-final")


# sky130A's column at 125 °C, Ledare's estimate, which the pool's planning
# reads, and its m1's figure there, 0.374 of the 90 °C one, 2.8 mA per um.
_COLUMN = "estimated_electromigration_at_125c"
_M1_AT_90 = 2.8


class PlannedLimitsTest(unittest.TestCase):
    """sky130A's limits as the planning and the report take them, by the
    command's arguments: Ledare's column at 125 °C, the block's own
    derating in its place, or none, where the block declines it."""

    def test_the_column_as_the_arguments_give_it(self) -> None:
        pdk = pdk_lib.load("sky130A")
        for overridden, share in (([], 0.374), ([f"{_COLUMN}|0.5"], 0.5)):
            args = argparse.Namespace(
                declined_estimate=[], estimate_override=overridden
            )
            for checked in (False, True):
                with self.subTest(overridden=overridden, checked=checked):
                    tech = Tech(limits(args, pdk, checked).pdk)
                    self.assertAlmostEqual(
                        tech.current_limit("m1", 125), share * _M1_AT_90
                    )
        args = argparse.Namespace(declined_estimate=[_COLUMN], estimate_override=[])
        tech = Tech(limits(args, pdk, checked=False).pdk)
        with self.assertRaisesRegex(TechError, "no source covers sky130A at 125 °C"):
            tech.limit_column(125)


if __name__ == "__main__":
    unittest.main()
