# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests of the spec test, which reads a check's shards' reports together
and fails, naming each failure (reading.main), on reports written as the
runner writes them (ledare/spec/runner, `spec_runner report`): each
shard's measurements and errors, summarized; and of the cases that a
check's program runs of the block's code beside its spec's tests, which
its report records (ledare/spec/dut/block.py): a generator that isn't
deterministic, fingers that a gradient can't place, and the names that an
error's message gives files and objects by (`portable`), so that the
report is deterministic.
"""

from __future__ import annotations

import contextlib
import dataclasses
import io
import itertools
import os
import tempfile
import unittest
from pathlib import Path
from typing import cast

from google.protobuf import text_format
from google.protobuf.message import Message

from ledare import exceptions_pb2, units
from ledare.layout import places
from ledare.parameters_pb2 import NoParameters
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import testing as pdk_testing
from ledare.schematic.procedural.testing import schematic_script
from ledare.schematic.schematic import Block, Generator
from ledare.sim.gradient import Place, Places
from ledare.spec import measurement_pb2, reading, reports, spec_report_pb2
from ledare.spec.conditions import SUPPLY_CLASS, supply_cap
from ledare.spec.dut import block as dut_block

resistor = schematic_script(
    "resistor",
    """
    ports([inp("a"), out("y"), ground("vss")])
    resistor("R1", "poly_high", a = "a", b = "y", body = "vss", l = 10000)
    """,
    module=__name__,
)


# How many times `drifting` has been built.
_BUILDS = itertools.count()


@schematic_script
def drifting(p: NoParameters, pdk: pdk_lib.Pdk) -> str:
    """A resistor longer each time it is built: not deterministic."""
    del p, pdk
    length = units.length_nm(units.um(10 + next(_BUILDS)))
    return f"""
        ports([inp("a"), out("y"), ground("vss")])
        resistor("R1", "poly_high", a = "a", b = "y", body = "vss", l = {length})
    """


# The generators as a check's program reads one, of any message.
_RESISTOR = cast(Generator[Message], resistor)
_DRIFTING = cast(Generator[Message], drifting)


def _condition(corner: str = "tt", vdd: float = 1.8) -> measurement_pb2.Condition:
    """A condition on sky130A at 27 degC."""
    condition = measurement_pb2.Condition(corner=corner)
    condition.temperature.value = 27
    condition.temperature.unit = "degC"
    condition.vdd.value = vdd
    condition.vdd.unit = "V"
    return condition


def _threshold(report: spec_report_pb2.SpecReport, corner: str, value: float) -> None:
    """`test_threshold`'s measurement at `corner`, `value` V, at most 0.6."""
    margin = 0.6 - value
    report.measurements.add(
        test="test_threshold",
        label="threshold",
        condition=_condition(corner),
        value=value,
        unit="V",
        limit=measurement_pb2.Limit(at_most=0.6),
        passed=margin >= 0,
        margin=margin,
        relative_margin=margin / 0.6,
        quantity=True,
    )


def _report(
    module: str = "resistor_1f2e3d4c5b6a",
) -> spec_report_pb2.SpecReport:
    """An empty report of a check of the resistor on sky130A, with the cap
    on the supplies that every shard records."""
    report = spec_report_pb2.SpecReport(
        block="//test:resistor", pdk="sky130A", module=module
    )
    cap = supply_cap(pdk_testing.load("sky130A"), SUPPLY_CLASS)
    assert cap is not None
    report.supply_cap.device_class = cap.supply_class
    report.supply_cap.nominal = cap.nominal
    report.supply_cap.highest = cap.highest
    report.supply_cap.scale = cap.scale
    report.supply_cap.kind = cap.kind
    report.supply_cap.source = cap.source
    return report


def _failing() -> list[spec_report_pb2.SpecReport]:
    """The two shards' reports of a spec with an expectation that fails at
    one of its three corners, `test_threshold`; a test that raises at
    the supply that it states above the cap, 1.1 of nominal, simulated at
    the cap, `test_raises`; and one that makes no expectation,
    `test_nothing`: its cases dealt round-robin."""
    shards = [_report(), _report()]
    for report in shards:
        report.supply_cap.capped.add(test="test_raises", stated=[1.1])
    _threshold(shards[0], "ss", 0.4)
    _threshold(shards[1], "tt", 0.5)
    _threshold(shards[0], "ff", 0.7)
    shards[1].measurements.add(
        test="test_raises",
        label="ok",
        condition=_condition(vdd=1.62),
        value=1.0,
        unit="1",
        limit=measurement_pb2.Limit(at_least=0),
        passed=True,
        margin=1.0,
        relative_margin=1.0,
        quantity=True,
    )
    shards[0].errors.add(
        test="test_raises",
        condition=_condition(vdd=1.95),
        message=(
            "Traceback (most recent call last):\n"
            '  File "_main/test/spec.py", line 3, in test_raises\n'
            "RuntimeError: the measurement failed\n"
        ),
    )
    shards[1].errors.add(
        test="test_nothing", condition=_condition(), message="made no expectations"
    )
    for report in shards:
        reports.summarize(report)
    return shards


def _passing() -> spec_report_pb2.SpecReport:
    """The report of a spec whose one expectation every corner meets."""
    report = _report()
    _threshold(report, "ss", 0.5)
    _threshold(report, "tt", 0.5)
    reports.summarize(report)
    return report


def _written(*written: spec_report_pb2.SpecReport) -> list[str]:
    """The paths of `written`, each in a file of its own, as the spec test
    reads them."""
    directory = Path(tempfile.mkdtemp())
    paths = []
    for index, report in enumerate(written):
        path = directory / f"report_{index}.txtpb"
        path.write_text(text_format.MessageToString(report))
        paths.append(str(path))
    return paths


def _unplaceable() -> Block:
    """The resistor, as an extracted netlist whose device a gradient can't
    place, as `places.attach` makes it."""

    def find() -> list[Place]:
        raise places.PlacesError(
            "resistor", ["X1 (a resistor) at (1, 1) um is in no channel"]
        )

    block = resistor(NoParameters(), pdk_testing.load("sky130A"))
    return dataclasses.replace(block, places=Places(find))


def _test(*args: str) -> tuple[int, str]:
    """The spec test's exit code and what it prints, reading `args`."""
    printed = io.StringIO()
    with contextlib.redirect_stdout(printed), contextlib.redirect_stderr(printed):
        code = reading.main(list(args))
    return code, printed.getvalue()


class BlockCasesTest(unittest.TestCase):
    """What a check's program records of the block's code beside the spec's
    tests (ledare/spec/dut/block.py)."""

    def test_a_generator_that_isnt_deterministic_is_an_error(self) -> None:
        pdk = pdk_testing.load("sky130A")
        report = spec_report_pb2.SpecReport()
        built = drifting(NoParameters(), pdk)
        dut_block.run_cases(
            [
                dut_block.determinism_case(
                    f"{__name__}:drifting",
                    _DRIFTING,
                    NoParameters(),
                    pdk,
                    built,
                    report,
                )
            ],
            report,
        )
        (error,) = report.errors
        self.assertEqual(error.test, "determinism")
        self.assertFalse(error.HasField("condition"))
        self.assertIn(f"{__name__}:drifting is not deterministic", error.message)
        # And a deterministic one is no error.
        report = spec_report_pb2.SpecReport()
        built = resistor(NoParameters(), pdk)
        dut_block.run_cases(
            [
                dut_block.determinism_case(
                    f"{__name__}:resistor",
                    _RESISTOR,
                    NoParameters(),
                    pdk,
                    built,
                    report,
                )
            ],
            report,
        )
        self.assertEqual(list(report.errors), [])

    def test_fingers_that_cant_be_placed_are_an_error(self) -> None:
        report = spec_report_pb2.SpecReport()
        dut_block.run_cases([dut_block.places_case(_unplaceable(), report)], report)
        (error,) = report.errors
        self.assertEqual(error.test, "places")
        self.assertIn("X1 (a resistor) at (1, 1) um is in no channel", error.message)

    def test_portable_names_no_address(self) -> None:
        self.assertEqual(
            dut_block.portable("ValueError: <Bench object at 0x7f3a2c1b9d50> failed"),
            "ValueError: <Bench object at 0x...> failed",
        )

    def test_portable_names_files_by_their_paths_in_the_runfiles(self) -> None:
        traceback = (
            'File "/home/u/.cache/bazel/_bazel_u/1f/sandbox/linux-sandbox/42/'
            "execroot/_main/bazel-out/k8-opt-exec-ST-1/bin/blocks/x/"
            'x_sky130A_block_under_test.runfiles/_main/blocks/x/x.py", '
            "line 3\n"
            'File "/b/x.runfiles/rules_python++python+python_3_12/lib/re.py"\n'
            'File "/home/u/.cache/bazel/_bazel_u/1f/execroot/_main/external/'
            'python_3_12/lib/python3.12/argparse.py"\n'
            f'File "{os.getcwd()}/bazel-out/k8-fastbuild/bin/x.py"'
        )
        self.assertEqual(
            dut_block.portable(traceback),
            'File "_main/blocks/x/x.py", line 3\n'
            'File "rules_python++python+python_3_12/lib/re.py"\n'
            'File "external/python_3_12/lib/python3.12/argparse.py"\n'
            'File "bazel-out/k8-fastbuild/bin/x.py"',
        )


class SpecTestTest(unittest.TestCase):
    """The spec test, which judges a check by its shards' reports."""

    def test_an_invalid_item_before_a_later_kind_s_refusal(self) -> None:
        """An item of the listing that isn't a test and an expectation is
        refused before a malformed decline, as the test read the listing,
        then the declines."""
        directory = Path(os.environ.get("TEST_TMPDIR", tempfile.gettempdir()))
        listing = directory / "invalid_item.binpb"
        listing.write_bytes(
            exceptions_pb2.CheckExceptions(
                check="postlayout",
                items=[exceptions_pb2.ExtractedItem(name="invalid", why="w")],
            ).SerializeToString()
        )
        with self.assertRaisesRegex(
            ValueError, "postlayout item 'invalid' isn't a test and an expectation"
        ):
            reading.what_is_listed([f"postlayout|{listing}"], ["bad"])
        # Of a valid listing, the estimates' refusal.
        with self.assertRaisesRegex(ValueError, "--estimates=bad"):
            reading.what_is_listed([], ["bad"])

    def test_it_names_each_failure_and_fails(self) -> None:
        code, printed = _test(*_written(*_failing()))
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
        code, printed = _test(*_written(_passing()))
        self.assertEqual(code, 0, printed)
        self.assertIn("PASS test_threshold/threshold", printed)

    def test_it_judges_the_methods_selected(self) -> None:
        paths = _written(*_failing())
        code, printed = _test(*paths, "--test=test_raises")
        self.assertEqual(code, 1)
        self.assertIn("1 failure(s):", printed)
        self.assertNotIn("test_threshold", printed)
        code, printed = _test(*paths, "--test=test_missing")
        self.assertEqual(code, 1)
        self.assertIn("the reports have no test test_missing", printed)

    def test_it_prints_only_the_selected_tests_that_need_the_layout(self) -> None:
        """A test that the check before layout leaves out, as it needs the
        drawn layout, is printed Unchecked only where `--test` selects it,
        or selects none."""
        report = _passing()
        report.left_to_layout.add(
            test="test_area",
            labels=["area"],
            why="it reads the drawn cell's size, layout().area or layout().width",
        )
        paths = _written(report)
        code, printed = _test(*paths)
        self.assertEqual(code, 0, printed)
        self.assertIn("UNCHECKED test_area needs the drawn layout", printed)
        code, printed = _test(*paths, "--test=test_threshold")
        self.assertEqual(code, 0, printed)
        self.assertIn("PASS test_threshold/threshold", printed)
        self.assertNotIn("test_area", printed)
        code, printed = _test(*paths, "--test=test_area")
        self.assertEqual(code, 0, printed)
        self.assertIn("UNCHECKED test_area needs the drawn layout", printed)
        self.assertNotIn("test_threshold", printed)
        selected = reading.select(report, ["test_threshold"])
        self.assertEqual(list(selected.left_to_layout), [])

    def test_reports_of_two_checks_are_refused(self) -> None:
        other = _passing()
        other.pdk = "gf180mcuD"
        code, printed = _test(*_written(_passing(), other))
        self.assertEqual(code, 1)
        self.assertIn("the reports are of more than one check", printed)

    def test_the_checks_own_errors_are_judged_whichever_methods_it_selects(
        self,
    ) -> None:
        """`--test` judges the selected methods and the check's own errors,
        which are of no method: a generator that isn't deterministic, and
        fingers that a gradient can't place."""
        report = _passing()
        pdk = pdk_testing.load("sky130A")
        built = drifting(NoParameters(), pdk)
        dut_block.run_cases(
            [
                dut_block.determinism_case(
                    f"{__name__}:drifting",
                    _DRIFTING,
                    NoParameters(),
                    pdk,
                    built,
                    report,
                ),
                dut_block.places_case(_unplaceable(), report),
            ],
            report,
        )
        (path,) = _written(report)
        code, printed = _test(path, "--test=test_threshold")
        self.assertEqual(code, 1)
        self.assertIn("PASS test_threshold/threshold", printed)
        self.assertIn("2 failure(s):", printed)
        self.assertIn("determinism: ", printed)
        self.assertIn("places: a gradient can't place the fingers of", printed)
        # They are no method of the spec's to select.
        code, printed = _test(path, "--test=determinism")
        self.assertEqual(code, 1)
        self.assertIn("the reports have no test determinism", printed)


if __name__ == "__main__":
    unittest.main()
