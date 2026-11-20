"""Tests of a spec check's report action and of the test that reads it.

The runner writes a check's report, as its build action does, whatever the
spec finds: an expectation that fails, a test that raises, a generator that
isn't deterministic and fingers that can't be placed are in the report,
and the action succeeds; what says something of the machine instead fails
it. The check's test (reading.main) reads the shards' reports together and
fails, naming each failure.
"""

from __future__ import annotations

import contextlib
import dataclasses
import io
import itertools
import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

from google.protobuf import text_format

from ledare import units
from ledare.layout import places
from ledare.parameters_pb2 import NoParameters, NoRequirements
from ledare.pdk import pdk as pdk_lib
from ledare.quantity.quantity import Quantity
from ledare.schematic.schematic import (
    Block,
    Netlist,
    generator,
    ground,
    inp,
    out,
)
from ledare.sim.gradient import Place, Places
from ledare.spec import reading, reports, runner, spec_report_pb2
from ledare.spec.conditions import Condition, corners, supplies
from ledare.spec.dut import block as dut_block
from ledare.spec.spec import Spec, expect, spec


@generator(parameters=NoParameters, ports=[inp("a"), out("y"), ground("vss")])
def resistor(p: NoParameters, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    device = pdk.resistor_class("poly_high").resistor(l=units.um(10))
    netlist.add("R1", device, a="a", b="y", body="vss")


# How many times `drifting` has been built.
_BUILDS = itertools.count()


@generator(parameters=NoParameters, ports=[inp("a"), out("y"), ground("vss")])
def drifting(p: NoParameters, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    """A resistor longer each time it is built: not deterministic."""
    length = units.um(10 + next(_BUILDS))
    netlist.add(
        "R1",
        pdk.resistor_class("poly_high").resistor(l=length),
        a="a",
        b="y",
        body="vss",
    )


def _volts(value: float) -> Quantity:
    return Quantity(value=value, unit="V")


class _FailingSpec(
    Spec[NoParameters, NoRequirements],
    no_operating_point="a fixture of specs, which simulates nothing",
    no_activity="a fixture of specs, which simulates nothing",
):
    """An expectation that fails at one condition, a test that raises at
    one, and one that makes no expectation."""

    @spec(corners("ss", "tt", "ff"))
    def test_threshold(self, condition: Condition) -> None:
        value = {"ss": 0.4, "tt": 0.5, "ff": 0.7}[condition.corner]
        expect(_volts(value), "threshold").at_most(_volts(0.6))

    @spec(supplies(0.9, 1.1))
    def test_raises(self, condition: Condition) -> None:
        if condition.supply_scale > 1:
            raise RuntimeError("the measurement failed")
        expect(Quantity(value=1.0, unit="1"), "ok").at_least(
            Quantity(value=0, unit="1")
        )

    @spec()
    def test_nothing(self, condition: Condition) -> None:
        """Checks nothing."""


class _TransientSpec(
    Spec[NoParameters, NoRequirements],
    no_operating_point="a fixture of specs, which simulates nothing",
    no_activity="a fixture of specs, which simulates nothing",
):
    """A check that runs out of what the machine has (`error`), directly or
    as the cause of what it raises."""

    error: BaseException = OSError(24, "Too many open files")

    @spec()
    def test_reads(self, condition: Condition) -> None:
        raise _TransientSpec.error


class _SetSpec(
    Spec[NoParameters, NoRequirements],
    no_operating_point="a fixture of specs, which simulates nothing",
    no_activity="a fixture of specs, which simulates nothing",
):
    """A check whose error prints a set of names, in the order that the
    process's hash seed gives them."""

    @spec()
    def test_nets(self, condition: Condition) -> None:
        nets = {"vdd", "vss", "inp", "inn", "out", "tail", "x", "y"}
        raise ValueError(f"no such nets: {nets}")


class _PassingSpec(
    Spec[NoParameters, NoRequirements],
    no_operating_point="a fixture of specs, which simulates nothing",
    no_activity="a fixture of specs, which simulates nothing",
):
    @spec(corners("ss", "tt"))
    def test_threshold(self, condition: Condition) -> None:
        expect(_volts(0.5), "threshold").at_most(_volts(0.6))


def _arguments(
    directory: Path,
    spec_class: type[Spec],
    shard: int = 0,
    shards: int = 1,
    module: str = __name__,
    block: str = "resistor",
) -> list[str]:
    """The runner's arguments for shard `shard` of `shards` of a check of
    `spec_class` on `block`, both in `module`, as a report action passes
    them, writing `report_<shard>.txtpb` in `directory`."""
    (directory / "parameters.txtpb").write_text("")
    return [
        f"--generator={module}:{block}",
        f"--spec={module}:{spec_class.__name__}",
        "--input-paths",
        f"--parameters-file={directory / 'parameters.txtpb'}",
        "--pdk=sky130A",
        "--block=//test:resistor",
        f"--report={directory / f'report_{shard}.txtpb'}",
        f"--shard-index={shard}",
        f"--shard-count={shards}",
    ]


def _check(
    directory: Path,
    spec_class: type[Spec],
    shard: int = 0,
    shards: int = 1,
    block: str = "resistor",
) -> Path:
    """The report that the runner writes for shard `shard` of `shards` of a
    check of `spec_class` on `block`, as a report action runs it, after
    checking that it succeeds and prints nothing."""
    with contextlib.redirect_stdout(io.StringIO()) as printed:
        code = runner.main(
            _arguments(directory, spec_class, shard, shards, block=block)
        )
    assert code == 0, printed.getvalue()
    assert printed.getvalue() == "", printed.getvalue()
    return directory / f"report_{shard}.txtpb"


def _unplaceable() -> Block:
    """The resistor, as an extracted netlist whose device a gradient can't
    place, as `places.attach` makes it."""

    def find() -> list[Place]:
        raise places.PlacesError(
            "resistor", ["X1 (a resistor) at (1, 1) um is in no channel"]
        )

    block = resistor(NoParameters(), pdk_lib.load("sky130A"))
    return dataclasses.replace(block, places=Places(find))


def _read(path: Path) -> spec_report_pb2.SpecReport:
    return text_format.Parse(path.read_text(), spec_report_pb2.SpecReport())


def _test(*args: str) -> tuple[int, str]:
    """The spec test's exit code and what it prints, reading `args`."""
    printed = io.StringIO()
    with contextlib.redirect_stdout(printed), contextlib.redirect_stderr(printed):
        code = reading.main(list(args))
    return code, printed.getvalue()


class ReportActionTest(unittest.TestCase):
    def test_a_failing_expectation_is_reported_and_the_test_fails(self) -> None:
        report = _read(_check(Path(tempfile.mkdtemp()), _FailingSpec))
        (threshold,) = [e for e in report.expectations if e.label == "threshold"]
        self.assertFalse(threshold.passed)
        self.assertEqual((threshold.evaluations, threshold.failures), (3, 1))
        self.assertEqual(threshold.worst.condition.corner, "ff")

    def test_a_raising_check_is_its_conditions_error(self) -> None:
        report = _read(_check(Path(tempfile.mkdtemp()), _FailingSpec))
        raised = [e for e in report.errors if e.test == "test_raises"]
        (error,) = raised
        # The 1.1 of nominal that it states, capped at sky130A's 1.95 V.
        self.assertEqual(error.condition.vdd, Quantity(value=1.95, unit="V"))
        self.assertIn("RuntimeError: the measurement failed", error.message)
        # Its traceback names files by paths that don't say where it ran.
        self.assertIn('ledare/spec/reports_test.py", line', error.message)
        self.assertNotIn(".runfiles/", error.message)
        self.assertNotIn(os.getcwd(), error.message)
        # The test's other condition is measured.
        (ok,) = [e for e in report.expectations if e.label == "ok"]
        self.assertEqual((ok.passed, ok.evaluations), (True, 1))

    def test_a_test_that_makes_no_expectation_is_an_error(self) -> None:
        report = _read(_check(Path(tempfile.mkdtemp()), _FailingSpec))
        (error,) = [e for e in report.errors if e.test == "test_nothing"]
        self.assertEqual(error.message, "made no expectations")
        self.assertEqual(error.condition.corner, "tt")

    def test_the_report_is_the_same_each_time(self) -> None:
        first = _check(Path(tempfile.mkdtemp()), _FailingSpec).read_bytes()
        second = _check(Path(tempfile.mkdtemp()), _FailingSpec).read_bytes()
        self.assertEqual(first, second)

    def test_shards_deal_the_cases(self) -> None:
        directory = Path(tempfile.mkdtemp())
        whole = _read(_check(Path(tempfile.mkdtemp()), _FailingSpec))
        parts = [_read(_check(directory, _FailingSpec, i, 2)) for i in range(2)]
        for part in parts:
            self.assertTrue(part.measurements or part.errors)

        def results(report: spec_report_pb2.SpecReport) -> list[str]:
            return sorted(
                [text_format.MessageToString(m) for m in report.measurements]
                + [text_format.MessageToString(e) for e in report.errors]
            )

        self.assertEqual(sorted(results(parts[0]) + results(parts[1])), results(whole))
        (merged,) = reading.merge(parts)
        reports.summarize(whole)
        self.assertEqual(
            sorted(
                (e.test, e.label, e.passed, e.evaluations, e.failures)
                for e in merged.expectations
            ),
            sorted(
                (e.test, e.label, e.passed, e.evaluations, e.failures)
                for e in whole.expectations
            ),
        )

    def test_a_generator_that_isnt_deterministic_is_an_error(self) -> None:
        report = _read(_check(Path(tempfile.mkdtemp()), _PassingSpec, block="drifting"))
        (error,) = report.errors
        self.assertEqual(error.test, "determinism")
        self.assertFalse(error.HasField("condition"))
        self.assertIn(f"{__name__}:drifting is not deterministic", error.message)
        # The spec's own tests still ran.
        self.assertEqual([e.label for e in report.expectations], ["threshold"])

    def test_fingers_that_cant_be_placed_are_an_error(self) -> None:
        report = spec_report_pb2.SpecReport()
        dut_block.run_cases([dut_block.places_case(_unplaceable(), report)], report)
        (error,) = report.errors
        self.assertEqual(error.test, "places")
        self.assertIn("X1 (a resistor) at (1, 1) um is in no channel", error.message)

    def test_what_the_machine_runs_out_of_fails_the_action(self) -> None:
        """An OSError or a MemoryError, or what is raised from one, says
        something of the machine, which a rerun may not repeat: it fails the
        action, which Bazel caches nothing of, rather than being recorded."""
        cause = OSError(24, "Too many open files")
        wrapped = RuntimeError("measurement preparation failed")
        wrapped.__cause__ = cause
        for error in (cause, MemoryError(), wrapped):
            with self.subTest(error=error):
                _TransientSpec.error = error
                directory = Path(tempfile.mkdtemp())
                with self.assertRaises(type(error)):
                    runner.main(_arguments(directory, _TransientSpec))
                self.assertFalse((directory / "report_0.txtpb").exists())
        # What doesn't come of one is recorded.
        _TransientSpec.error = ValueError("a deterministic failure")
        report = _read(_check(Path(tempfile.mkdtemp()), _TransientSpec))
        (error,) = report.errors
        self.assertIn("ValueError: a deterministic failure", error.message)

    def test_the_fixed_hash_seed_orders_a_set_that_a_message_prints(self) -> None:
        """A check whose error prints a set of names writes a report that
        depends on the process's hash seed, so the report action runs with
        one, 0 (`spec_report_test` checks its environment): two processes
        of other seeds write other reports, and two of seed 0 the same."""

        def report(seed: str) -> bytes:
            directory = Path(tempfile.mkdtemp())
            subprocess.run(
                [sys.executable, "-m", "ledare.spec.runner"]
                + _arguments(directory, _SetSpec, module="ledare.spec.reports_test"),
                env=dict(
                    os.environ,
                    PYTHONPATH=os.pathsep.join(sys.path),
                    PYTHONHASHSEED=seed,
                ),
                check=True,
                capture_output=True,
            )
            return (directory / "report_0.txtpb").read_bytes()

        first, second = report("0"), report("0")
        self.assertIn(b"no such nets: {", first)
        self.assertEqual(first, second)
        self.assertGreater(len({report(seed) for seed in ("1", "2", "3")}), 1)

    def test_portable_names_no_address(self) -> None:
        self.assertEqual(
            dut_block.portable("ValueError: <Bench object at 0x7f3a2c1b9d50> failed"),
            "ValueError: <Bench object at 0x...> failed",
        )

    def test_portable_names_files_by_their_paths_in_the_runfiles(self) -> None:
        traceback = (
            'File "/home/u/.cache/bazel/_bazel_u/1f/sandbox/linux-sandbox/42/'
            "execroot/_main/bazel-out/k8-opt-exec-ST-1/bin/blocks/x/"
            'x_sky130A_simulations_plan.runfiles/_main/blocks/x/x_spec.py", '
            "line 3\n"
            'File "/b/x.runfiles/rules_python++python+python_3_12/lib/re.py"\n'
            'File "/home/u/.cache/bazel/_bazel_u/1f/execroot/_main/external/'
            'python_3_12/lib/python3.12/argparse.py"\n'
            f'File "{os.getcwd()}/bazel-out/k8-fastbuild/bin/x.py"'
        )
        self.assertEqual(
            dut_block.portable(traceback),
            'File "_main/blocks/x/x_spec.py", line 3\n'
            'File "rules_python++python+python_3_12/lib/re.py"\n'
            'File "external/python_3_12/lib/python3.12/argparse.py"\n'
            'File "bazel-out/k8-fastbuild/bin/x.py"',
        )


class SpecTestTest(unittest.TestCase):
    """The spec test, which judges a check by its shards' reports."""

    def test_it_names_each_failure_and_fails(self) -> None:
        directory = Path(tempfile.mkdtemp())
        paths = [str(_check(directory, _FailingSpec, i, 2)) for i in range(2)]
        code, printed = _test(*paths)
        self.assertEqual(code, 1)
        self.assertIn("Spec report for //test:resistor on sky130A (resistor_", printed)
        self.assertIn("FAIL test_threshold/threshold: worst 0.7 V", printed)
        self.assertIn("over 3 conditions", printed)
        self.assertIn("3 failure(s):", printed)
        self.assertIn(
            "test_threshold [ff, 27 °C, vdd 1.8 V] threshold = 0.7 V, limit <= 0.6",
            printed,
        )
        # The 1.1 of nominal that test_raises states is capped at 1.95 V,
        # which the summary says.
        self.assertIn("test_raises [tt, 27 °C, vdd 1.95 V]: Traceback", printed)
        self.assertIn(
            "  On sky130A, a supply above 1.95 V, 1.083 of the core devices' "
            "nominal 1.8 V, is capped there",
            printed,
        )
        self.assertIn("RuntimeError: the measurement failed", printed)
        self.assertIn(
            "test_nothing [tt, 27 °C, vdd 1.8 V]: made no expectations", printed
        )

    def test_it_passes_on_reports_without_failures(self) -> None:
        directory = Path(tempfile.mkdtemp())
        code, printed = _test(str(_check(directory, _PassingSpec)))
        self.assertEqual(code, 0, printed)
        self.assertIn("PASS test_threshold/threshold", printed)

    def test_it_judges_the_methods_selected(self) -> None:
        path = str(_check(Path(tempfile.mkdtemp()), _FailingSpec))
        code, printed = _test(path, "--test=test_raises")
        self.assertEqual(code, 1)
        self.assertIn("1 failure(s):", printed)
        self.assertNotIn("test_threshold", printed)
        code, printed = _test(path, "--test=test_missing")
        self.assertEqual(code, 1)
        self.assertIn("the reports have no test test_missing", printed)

    def test_reports_of_two_checks_are_refused(self) -> None:
        path = _check(Path(tempfile.mkdtemp()), _PassingSpec)
        other = path.with_name("other.txtpb")
        report = _read(path)
        report.pdk = "gf180mcuD"
        other.write_text(text_format.MessageToString(report))
        code, printed = _test(str(path), str(other))
        self.assertEqual(code, 1)
        self.assertIn("the reports are of more than one check", printed)

    def test_the_checks_own_errors_are_judged_whichever_methods_it_selects(
        self,
    ) -> None:
        """`--test` judges the selected methods and the check's own errors,
        which are of no method: a generator that isn't deterministic, and
        fingers that a gradient can't place."""
        directory = Path(tempfile.mkdtemp())
        path = _check(directory, _PassingSpec, block="drifting")
        report = _read(path)
        dut_block.run_cases([dut_block.places_case(_unplaceable(), report)], report)
        path.write_text(text_format.MessageToString(report))
        code, printed = _test(str(path), "--test=test_threshold")
        self.assertEqual(code, 1)
        self.assertIn("PASS test_threshold/threshold", printed)
        self.assertIn("2 failure(s):", printed)
        self.assertIn("determinism: ", printed)
        self.assertIn("places: a gradient can't place the fingers of", printed)
        # They are no method of the spec's to select.
        code, printed = _test(str(path), "--test=determinism")
        self.assertEqual(code, 1)
        self.assertIn("the reports have no test determinism", printed)


if __name__ == "__main__":
    unittest.main()
