# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests pool_program.py on the diode bias's, the voltage check's and the
resistor currents' programs, of readings built in process as a sweep
builds them: the pool read only where the check reads it, as the Python
read it, once, of a block without a diode not at all; its part read as
readings.py's `_pool_part` read it, whole in place of the readings' own,
its `read` unasked; what reading it raises that the check reported its
report's error, the DC states recorded first, and anything else raised;
and within `sharing`, readings that two checks are given written once, in
a directory removed after."""

from __future__ import annotations

import contextlib
import os
import unittest
import unittest.mock
from collections.abc import Callable, Mapping, Sequence
from pathlib import Path
from typing import Any

from google.protobuf import text_format
from google.protobuf.message import Message
from python.runfiles import runfiles

from ledare.circuit import circuit_pb2
from ledare.pdk import check_estimates
from ledare.pdk import testing as pdk_testing
from ledare.runfiles import own_path
from ledare.signoff import (
    fixture_files,
    pool,
    pool_program,
    programs,
    report_golden_pb2,
)
from ledare.signoff.diode_bias import diode_bias_report_pb2
from ledare.signoff.electromigration.shapes import ElectromigrationError
from ledare.signoff.readings import Readings
from ledare.signoff.readings_pb2 import PoolReadings
from ledare.signoff.voltages import voltages_report_pb2
from ledare.spec.conditions import Condition
from ledare.toolbox.signoff import config_files
from ledare.toolbox.signoff.diode_bias import diode_bias_program
from ledare.toolbox.signoff.resistor_currents import (
    preferred_resistor_currents_program,
    resistor_currents_program,
)
from ledare.toolbox.signoff.voltages import voltages_program

GF180 = pdk_testing.load("gf180mcuD")
SKY130 = pdk_testing.load("sky130A")


def _recorded() -> dict[tuple[str, str], Message]:
    """The reports that the checks' bindings wrote at base of the cases
    that write one, by name and by the field of `ReportGolden` of their
    type (testdata/pool_program_base_reports.txtpb, recorded once)."""
    files = runfiles.Create()
    path = (
        files.Rlocation(
            own_path("ledare/signoff/testdata/pool_program_base_reports.txtpb")
        )
        if files is not None
        else None
    )
    assert path is not None, "the recorded reports are in the runfiles"
    goldens = text_format.Parse(
        Path(path).read_text(encoding="utf-8"), report_golden_pb2.ReportGoldens()
    )
    found: dict[tuple[str, str], Message] = {}
    for golden in goldens.reports:
        for field, value in golden.ListFields():
            if field.name != "name":
                found[golden.name, field.name] = value
    return found


# Each report that its check's binding wrote at base, before commit a8089ebe8 deleted
# it, which each program's report is held to whole (commit a8089ebe8).
_BASE = _recorded()


def _block(diode: bool) -> tuple[circuit_pb2.Package, PoolReadings]:
    """A block of one N+ diode, D1, or of none, and its readings' message,
    of a DC state at one condition, without the pool's part."""
    package = circuit_pb2.Package(top="top")
    module = package.modules.add(name="top")
    module.netlist.SetInParent()
    if diode:
        module.netlist.devices.add(
            name="D1",
            pdk_diode=circuit_pb2.PdkDiode(a="a", c="c", device_class="ndiode"),
        )
    condition = Condition(pdk=GF180, temperature_c=125)
    message = PoolReadings(spec=True, dut=package)
    message.declared.states.add(name="held")
    message.use.temperature_c = 125
    message.use.conditions.add(
        corner=condition.corner,
        passive_corner=condition.passive_corner,
        temperature_c=condition.temperature_c,
        supply_scale=condition.supply_scale,
        supply_class=condition.supply_class,
        vdd=condition.vdd,
        described=condition.describe(),
    )
    return package, message


def _part(message: PoolReadings) -> PoolReadings:
    """D1's anode at 0.8 V and its cathode at 0 V at the DC state held."""
    part = PoolReadings(read=True)
    part.voltages.add(
        state="held", condition=message.use.conditions[0].described
    ).held.devices.add(name="D1", terminals=("a", "c"), values=(0.8, 0.0))
    return part


def _given(package: circuit_pb2.Package, readings: Readings) -> pool.Given:
    return pool.Given(
        target="//t:b",
        pdk=GF180,
        package=package,
        cell=None,
        readings=readings,
        answers=None,
    )


class DeferredTest(unittest.TestCase):
    def _counted(
        self, read: Callable[[], PoolReadings]
    ) -> tuple[list[int], Callable[[], PoolReadings]]:
        reads: list[int] = []

        def counted() -> PoolReadings:
            reads.append(1)
            return read()

        return reads, counted

    def test_a_block_without_a_diode_reads_no_pool(self) -> None:
        package, message = _block(diode=False)

        def unreadable() -> PoolReadings:
            raise AssertionError("the pool is read")

        report = diode_bias_program.measure(
            _given(package, Readings(message, unreadable))
        )
        self.assertEqual((report.diodes, report.error, report.unchecked), (0, "", ""))

    def test_a_diode_reads_the_pool_once(self) -> None:
        package, message = _block(diode=True)
        reads, counted = self._counted(lambda: _part(message))
        readings = Readings(message, counted)
        report = diode_bias_program.measure(_given(package, readings))
        self.assertEqual([(f.item, f.volts) for f in report.findings], [("D1", 0.8)])
        self.assertEqual(len(reads), 1)
        # Read and kept, as the Python kept it: the voltage check reads it
        # again from what was kept.
        voltages_program.measure(_given(package, readings))
        self.assertEqual(len(reads), 1)

    def test_a_spec_that_declares_nothing_reads_no_pool(self) -> None:
        """A spec of no DC state and no activity, as an idle block's, is
        unchecked, its pool unread, which couldn't be: each check's report
        is the Python's."""
        package, message = _block(diode=True)
        message.ClearField("declared")

        def unreadable() -> PoolReadings:
            raise AssertionError("the pool is read")

        for program in (diode_bias_program, voltages_program):
            with self.subTest(program=program.__name__):
                report = program.measure(_given(package, Readings(message, unreadable)))
                self.assertIn("declares no DC state and no activity", report.unchecked)
                self.assertEqual(report.error, "")

    def test_a_target_of_braces(self) -> None:
        """A target whose name holds braces is a word, not a template."""
        package, message = _block(diode=True)
        for program in (diode_bias_program, voltages_program):
            with self.subTest(program=program.__name__):
                given = _given(package, Readings(message, lambda: _part(message)))
                given = pool.Given(
                    target="//t:b{variant}",
                    pdk=given.pdk,
                    package=given.package,
                    cell=None,
                    readings=given.readings,
                    answers=None,
                )
                self.assertEqual(program.measure(given).error, "")

    def test_what_reading_the_pool_raises(self) -> None:
        """What the check's Python reported is its report's error, with the
        DC states recorded first; anything else is raised again."""
        package, message = _block(diode=True)
        for error in (ElectromigrationError, ValueError):

            def raising(error: type[Exception] = error) -> PoolReadings:
                raise error("in-process refusal")

            for program in (diode_bias_program, voltages_program):
                given = _given(package, Readings(message, raising))
                with self.subTest(error=error.__name__, program=program.__name__):
                    if error is ValueError:
                        with self.assertRaisesRegex(ValueError, "^in-process refusal$"):
                            program.measure(given)
                        continue
                    report = program.measure(given)
                    self.assertEqual(report.error, "in-process refusal")
                    self.assertEqual(list(report.states), ["held"])

    def test_a_refusal_of_no_words(self) -> None:
        """A refusal of reading the pool that the check reports, of no
        words, stops the measuring as one of words does: each program's
        report, given the readings apart or within `sharing`, the same
        bytes, holds no finding, as the check's binding wrote it in process
        of the same readings and answers; of the voltage check, its six
        estimates named, as it names each fill before it measures."""
        package, message = _block(diode=True)

        def raising() -> PoolReadings:
            raise ElectromigrationError()

        for program in (diode_bias_program, voltages_program):
            reports: list[bytes] = []
            for sharing in (False, True):
                given = _given(package, Readings(message, raising))
                with self.subTest(sharing=sharing, program=program.__name__):
                    with (
                        pool_program.sharing() if sharing else contextlib.nullcontext()
                    ):
                        found = program.measure(given)
                    # Kept before the assertions, so that a report unlike
                    # the binding's fails its subtest alone, and the two
                    # modes are still compared below.
                    reports.append(found.SerializeToString())
                    self.assertEqual((found.error, list(found.states)), ("", ["held"]))
                    # The binding's whole report, the voltage check's six
                    # estimates' records among it.
                    field = (
                        "diode_bias"
                        if isinstance(found, diode_bias_report_pb2.DiodeBiasReport)
                        else "voltages"
                    )
                    self.assertEqual(found, _BASE["the refusal of no words", field])
            if len(reports) == 2:
                self.assertEqual(reports[0], reports[1])


def _resistor_block() -> tuple[circuit_pb2.Package, PoolReadings]:
    """A block of one high-resistance poly resistor of sky130A, R1, and its
    readings' message, of a DC state at one condition, without the pool's
    part."""
    package = circuit_pb2.Package(top="top")
    module = package.modules.add(name="top")
    module.netlist.devices.add(
        name="R1",
        pdk_resistor=circuit_pb2.PdkResistor(
            a="a", b="b", device_class="poly_high", width_nm=350, multiplier=1
        ),
    )
    condition = Condition(pdk=SKY130, temperature_c=27)
    message = PoolReadings(spec=True, dut=package)
    message.declared.states.add(name="held")
    message.use.temperature_c = 27
    message.use.conditions.add(
        corner=condition.corner,
        passive_corner=condition.passive_corner,
        temperature_c=condition.temperature_c,
        supply_scale=condition.supply_scale,
        supply_class=condition.supply_class,
        vdd=condition.vdd,
        described=condition.describe(),
    )
    return package, message


def _currents(message: PoolReadings, read: bool) -> PoolReadings:
    """R1's 0.1 mA at the DC state held, of a part whose `read` is `read`."""
    part = PoolReadings(read=read)
    part.currents.add(
        state="held", condition=message.use.conditions[0].described
    ).held.devices.add(name="R1", terminals=("a", "b"), values=(1e-4, -1e-4))
    return part


def _written(message: PoolReadings, part: PoolReadings) -> PoolReadings:
    """The readings as the readings action writes them where it reads the
    pool, whose part `part` stands for in process: `message`'s own fields
    but the pool's, which `part` holds in their place, read
    (pool_readings.py's `_part`)."""
    found = PoolReadings()
    found.CopyFrom(message)
    for field in ("read", "currents", "voltages", "error", "failure", "failure_type"):
        found.ClearField(field)
    found.MergeFrom(part)
    found.read = True
    return found


class PartTest(unittest.TestCase):
    """The pool's part read in process stands for the readings' own whole,
    as readings.py's `_pool_part` read it: each program's report the bytes
    that the program writes of the readings' file whose part it stands for
    (`_written`), run directly as its action runs it (fixture_files.py's
    `pool_report`)."""

    def _cases(
        self, stale: bool, read: bool
    ) -> list[tuple[str, Callable[[], tuple[bytes, bytes]]]]:
        """Each program's report and the program's own of the readings'
        file, run directly, of readings whose part is `read` or not, and
        whose message holds readings of its own where `stale`, which an
        empty part stands for."""
        cases: list[tuple[str, Callable[[], tuple[bytes, bytes]]]] = []
        package, message = _block(diode=True)
        held = _part(message)
        held.read = read
        if stale:
            message.MergeFrom(held)
            held = PoolReadings()
        part = held
        for program, hazard, configs in (
            (
                diode_bias_program,
                "diode_bias",
                lambda f: (
                    config_files.diode_bias(f.pdk.name),
                    config_files.voltages(f.pdk.name),
                ),
            ),
            (
                voltages_program,
                "voltages",
                lambda f: (config_files.voltages(f.pdk.name),),
            ),
        ):

            def run(
                program: Any = program,
                hazard: str = hazard,
                configs: Any = configs,
                package: circuit_pb2.Package = package,
                message: PoolReadings = message,
                part: PoolReadings = part,
            ) -> tuple[bytes, bytes]:
                given = _given(package, Readings(message, lambda: part))
                found = program.measure(given).SerializeToString()
                # The program run directly on the readings' file, as its
                # action runs it, by the PDK's compiled tool configuration,
                # apart from the sweep's Python.
                fixture = fixture_files.PoolFixture(
                    package, GF180, _written(message, part), target="//t:b"
                )
                expected = fixture_files.pool_report(
                    hazard,
                    fixture,
                    fixture_files.Program(
                        program.PROGRAM, signoff=False, configs=configs
                    ),
                )
                return found, expected

            cases.append((program.__name__, run))
        package, message = _resistor_block()
        currents = _currents(message, read)
        if stale:
            message.MergeFrom(currents)
            currents = PoolReadings()
        for program, config_reader in (
            (resistor_currents_program, config_files.resistor_currents),
            (
                preferred_resistor_currents_program,
                config_files.preferred_resistor_currents,
            ),
        ):

            def run_resistor(
                program: Any = program,
                config_reader: Any = config_reader,
                package: circuit_pb2.Package = package,
                message: PoolReadings = message,
                part: PoolReadings = currents,
            ) -> tuple[bytes, bytes]:
                given = pool.Given(
                    target="//t:b",
                    pdk=SKY130,
                    package=package,
                    cell=None,
                    readings=Readings(message, lambda: part),
                    answers=None,
                )
                found = program.measure(given).SerializeToString()
                # The program run directly on the readings' file, as its
                # action runs it, by the PDK's compiled tool configuration,
                # apart from the sweep's Python that the other side runs it
                # through (commit 77d849af8).
                fixture = fixture_files.PoolFixture(
                    package, SKY130, _written(message, part), target="//t:b"
                )
                expected = fixture_files.pool_report(
                    program.HAZARD,
                    fixture,
                    fixture_files.Program(
                        program.PROGRAM,
                        signoff=False,
                        configs=lambda f, reader=config_reader: (reader(f.pdk.name),),
                    ),
                )
                return found, expected

            cases.append((program.__name__, run_resistor))
        return cases

    def test_a_part_whose_read_is_unset(self) -> None:
        """A part whose `read` is unset is measured, as `_pool_part` asked
        `read` only of a file's readings."""
        for name, run in self._cases(stale=False, read=False):
            with self.subTest(program=name):
                found, expected = run()
                self.assertEqual(found, expected)
        package, message = _block(diode=True)
        unread = _part(message)
        unread.read = False
        diode = diode_bias_program.measure(
            _given(package, Readings(message, lambda: unread))
        )
        self.assertEqual([(f.item, f.volts) for f in diode.findings], [("D1", 0.8)])
        package, message = _resistor_block()
        given = pool.Given(
            target="//t:b",
            pdk=SKY130,
            package=package,
            cell=None,
            readings=Readings(message, lambda: _currents(message, read=False)),
            answers=None,
        )
        report = resistor_currents_program.measure(given)
        self.assertEqual(report.error, "")
        self.assertEqual([f.item for f in report.resistors], ["R1"])

    def test_an_empty_part_of_readings_that_hold_their_own(self) -> None:
        """An empty part stands for the readings' own, which the check
        doesn't read: no findings, as the Python found none."""
        for name, run in self._cases(stale=True, read=True):
            with self.subTest(program=name):
                found, expected = run()
                self.assertEqual(found, expected)
        package, message = _resistor_block()
        message.MergeFrom(_currents(message, read=True))
        given = pool.Given(
            target="//t:b",
            pdk=SKY130,
            package=package,
            cell=None,
            readings=Readings(message, PoolReadings),
            answers=None,
        )
        report = resistor_currents_program.measure(given)
        self.assertEqual((report.error, list(report.resistors)), ("", []))


class InProcessTest(unittest.TestCase):
    def test_an_uncovered_use_in_the_checks_own_words(self) -> None:
        """A sweep's report is the check's Python's `measure`'s: what
        reading the pool raised, that no source covers the use at a
        temperature, the check's error in its own words, as the Python
        gave it in process, which only the action's names a declined column
        in (pool.py's `main`), of a number that `float` refuses too."""
        words = "no source covers gf180mcuD at . °C"

        def raising() -> PoolReadings:
            raise ElectromigrationError(words)

        package, message = _block(diode=True)
        cases: list[tuple[Any, pool.Given]] = [
            (program, _given(package, Readings(message, raising)))
            for program in (diode_bias_program, voltages_program)
        ]
        package, message = _resistor_block()
        for program in (resistor_currents_program, preferred_resistor_currents_program):
            given = pool.Given(
                target="//t:b",
                pdk=SKY130,
                package=package,
                cell=None,
                readings=Readings(message, raising),
                answers=None,
            )
            cases.append((program, given))
        for program, given in cases:
            with self.subTest(program=program.__name__):
                self.assertEqual(program.measure(given).error, words)


def _outcome(run: Callable[[], Any]) -> tuple[Any, ...]:
    """What `run` gives: its report's bytes, or what it raised, of its
    class and args."""
    try:
        return ("report", run().SerializeToString())
    except Exception as error:  # noqa: BLE001 - compared
        return (type(error), error.args)


def _summary(program: Any, outcome: tuple[Any, ...]) -> tuple[Any, ...]:
    """`outcome` as RecordsTest holds it: of a report, its error; of what
    was raised, its class and args."""
    if outcome[0] != "report":
        return outcome
    if program is diode_bias_program:
        return (
            "report",
            diode_bias_report_pb2.DiodeBiasReport.FromString(outcome[1]).error,
        )
    return ("report", voltages_report_pb2.VoltagesReport.FromString(outcome[1]).error)


def _expected(
    diode: Mapping[str, tuple[tuple[Any, ...], int]], voltages: tuple[Any, ...]
) -> dict[tuple[str, str], tuple[tuple[Any, ...], int]]:
    """RecordsTest's outcomes: the diode bias's of each case, the cases
    that read the pool and ask for a record as `diode` gives them, the
    others as the patch leaves them; and the voltage check's, which puts
    every fill in words after counting the block's devices and before it
    reads anything, `voltages` of each case but the absent top's, whose
    count raises first; neither reads the pool but where the diode bias
    measures a diode."""
    found: dict[tuple[str, str], tuple[tuple[Any, ...], int]] = {
        ("diode_bias_program", "no diode"): (("report", ""), 0),
        ("diode_bias_program", "no DC state"): (("report", ""), 0),
        ("diode_bias_program", "a pool refused"): (("report", "pool refused"), 1),
        ("diode_bias_program", "a pool that raises"): (
            (ValueError, ("pool raises",)),
            1,
        ),
        ("diode_bias_program", "an absent top"): ((KeyError, ("absent",)), 0),
    }
    for case, outcome in diode.items():
        found[("diode_bias_program", case)] = outcome
    for case in (
        "a diode",
        "no diode",
        "no DC state",
        "a pool refused",
        "a pool that raises",
        "a PMOS's junction",
    ):
        found[("voltages_program", case)] = (voltages, 0)
    found[("voltages_program", "an absent top")] = ((KeyError, ("absent",)), 0)
    return found


# The recorded reports of RecordsTest's cases that write one whatever the
# patch, by case (`_BASE`).
_REPORTS = {
    "no diode": "no diode",
    "no DC state": "no DC state",
    "a pool refused": "a pool refused",
}


class RecordsTest(unittest.TestCase):
    """Each fill's record made in process where the check asks for it, as
    the Python made it (check_estimates.py's `Fill.words`): an estimate
    whose record raises refuses nothing where the check never asks for it,
    and where it does, what it raised is raised, or reported where the
    check reports it. Each program's outcome, and how often it read the
    pool, that of its check's binding of the same readings and answers
    before the binding went, held to it (`_expected`)."""

    def _cases(
        self, reads: list[int]
    ) -> dict[str, Callable[[], tuple[circuit_pb2.Package, Readings]]]:
        """Each case's block and its readings, each read of its pool counted
        in `reads`."""

        def refusing() -> PoolReadings:
            raise ElectromigrationError("pool refused")

        def raising() -> PoolReadings:
            raise ValueError("pool raises")

        def made(
            diode: bool = True,
            declared: bool = True,
            read: Callable[[PoolReadings], PoolReadings] | None = None,
            top: str = "top",
            device_class: str = "ndiode",
        ) -> Callable[[], tuple[circuit_pb2.Package, Readings]]:
            def make() -> tuple[circuit_pb2.Package, Readings]:
                package, message = _block(diode)
                if not declared:
                    message.ClearField("declared")
                package.top = message.dut.top = top
                for found in (package, message.dut):
                    for device in found.modules[0].netlist.devices:
                        device.pdk_diode.device_class = device_class

                def part() -> PoolReadings:
                    reads.append(1)
                    return read(message) if read is not None else _part(message)

                return package, Readings(message, part)

            return make

        return {
            "a diode": made(),
            "no diode": made(diode=False),
            "no DC state": made(declared=False),
            "a pool refused": made(read=lambda m: refusing()),
            "a pool that raises": made(read=lambda m: raising()),
            "an absent top": made(top="absent"),
            # A P+ diffusion in an n-well, whose junction is the PMOS's, a
            # later fill than the NMOS's, which its check never asks for.
            "a PMOS's junction": made(device_class="pdiode"),
        }

    def _check(
        self,
        refusal: Any,
        expected: Mapping[tuple[str, str], tuple[tuple[Any, ...], int]],
        reports: Mapping[str, str],
    ) -> dict[tuple[str, str], tuple[Any, ...]]:
        """Each case's program's outcome, with `refusal` patched in, by
        program and case, held to `expected`: of a report, its error; of
        what it raised, its class and args; and how often the pool was read,
        once or never; each the outcome that the check's binding gave of the
        same readings and answers before it went; and each report whole to
        the binding's, recorded (`_BASE`), of the name that `reports` gives
        its case: only the diode bias writes one here."""
        found: dict[tuple[str, str], tuple[Any, ...]] = {}
        reads: list[int] = []
        for case, make in self._cases(reads).items():
            for program in (diode_bias_program, voltages_program):

                def measured(program: Any = program, make: Any = make) -> Any:
                    package, readings = make()
                    return program.measure(_given(package, readings))

                name = program.__name__.split(".")[-1]
                with self.subTest(case=case, program=name), refusal:
                    reads.clear()
                    outcome = _outcome(measured)
                    found[(name, case)] = outcome
                    self.assertEqual(
                        (_summary(program, outcome), len(reads)),
                        expected[(name, case)],
                    )
                    if outcome[0] == "report":
                        self.assertIs(program, diode_bias_program)
                        self.assertEqual(
                            diode_bias_report_pb2.DiodeBiasReport.FromString(
                                outcome[1]
                            ),
                            _BASE[reports[case], "diode_bias"],
                        )
        return found

    def test_an_estimates_words_that_no_firmness_names(self) -> None:
        """An estimate of a firmness that no words name: the diode bias
        refuses it only where a fill of it holds a finding, the voltage
        check where it puts every fill in words, after counting the
        block's devices."""
        original = check_estimates.load

        def firmness_123(*args: Any, **kwargs: Any) -> Any:
            found = []
            for estimate in original(*args, **kwargs):
                copy = type(estimate)()
                copy.CopyFrom(estimate)
                setattr(copy, "firmness", 123)
                found.append(copy)
            return found

        found = self._check(
            unittest.mock.patch.object(check_estimates, "load", firmness_123),
            _expected(
                {
                    "a diode": ((KeyError, (123,)), 1),
                    "a PMOS's junction": ((KeyError, (123,)), 1),
                },
                (KeyError, (123,)),
            ),
            _REPORTS,
        )
        self.assertEqual(found[("diode_bias_program", "a diode")], (KeyError, (123,)))
        self.assertEqual(found[("diode_bias_program", "no diode")][0], "report")
        self.assertEqual(found[("diode_bias_program", "a pool refused")][0], "report")
        self.assertEqual(
            found[("diode_bias_program", "a pool that raises")],
            (ValueError, ("pool raises",)),
        )
        self.assertEqual(found[("voltages_program", "a diode")], (KeyError, (123,)))
        self.assertEqual(
            found[("voltages_program", "an absent top")], (KeyError, ("absent",))
        )

    def test_a_record_that_raises_what_the_check_reports(self) -> None:
        """A record whose making raises one of the check's errors: the
        diode bias, which made it within its `try`, reports it; the voltage
        check, which made it before, raises it."""

        def refused(fill: check_estimates.Fill) -> Any:
            raise ElectromigrationError("record refused")

        found = self._check(
            unittest.mock.patch.object(
                check_estimates.Fill, "record", property(refused)
            ),
            _expected(
                {
                    "a diode": (("report", "record refused"), 1),
                    "a PMOS's junction": (("report", "record refused"), 1),
                },
                (ElectromigrationError, ("record refused",)),
            ),
            {
                **_REPORTS,
                "a diode": "record refused",
                "a PMOS's junction": "record refused",
            },
        )
        report = found[("diode_bias_program", "a diode")]
        self.assertEqual(report[0], "report")
        self.assertIn(b"record refused", report[1])
        self.assertEqual(
            found[("voltages_program", "a diode")],
            (ElectromigrationError, ("record refused",)),
        )

    def test_a_fill_never_asked_for_before_one_asked(self) -> None:
        """The NMOS junction's fill, whose record raises, before the PMOS
        junction's: the diode bias of a P+ diffusion in an n-well never
        asks for the first, and puts the second in words."""

        def nmos_refused(fill: check_estimates.Fill) -> Any:
            if fill.figure == "core: nmos":
                raise KeyError(123)
            return original.fget(fill)

        original = check_estimates.Fill.record
        assert isinstance(original, property)
        found = self._check(
            unittest.mock.patch.object(
                check_estimates.Fill, "record", property(nmos_refused)
            ),
            _expected(
                {
                    "a diode": ((KeyError, (123,)), 1),
                    "a PMOS's junction": (("report", ""), 1),
                },
                (KeyError, (123,)),
            ),
            {
                **_REPORTS,
                "a PMOS's junction": "a PMOS's junction, the NMOS's record refused",
            },
        )
        report = found[("diode_bias_program", "a PMOS's junction")]
        self.assertEqual(report[0], "report")
        self.assertIn(b"estimated_forward_bias", report[1])


class _Words(ElectromigrationError):
    """An error that the check reports, whose words are formatted by
    `words`, each formatting counted in `formatted`."""

    def __init__(self, words: Callable[[], str], formatted: list[str]) -> None:
        super().__init__()
        self.words = words
        self.formatted = formatted

    def __str__(self) -> str:
        self.formatted.append("formatted")
        return self.words()


class AskedRecordsTest(unittest.TestCase):
    """What making a fill's record raised, raised where the diode bias asks
    for that record and nowhere else, with what its words raise there: of
    an NMOS's junction, its first fill; of a P+ diffusion in an n-well, the
    PMOS's, its second; of a block without a diode, none."""

    def _measured(
        self,
        case: str,
        by_figure: Mapping[str, BaseException],
        within: BaseException | None = None,
    ) -> Any:
        """The diode bias's report of `case`, each fill of a figure in
        `by_figure` raising its error, or what it raised."""
        original = check_estimates.Fill.record
        assert isinstance(original, property)

        def record(fill: check_estimates.Fill) -> Any:
            if fill.figure in by_figure:
                if within is None:
                    raise by_figure[fill.figure]
                try:
                    raise within
                except type(within):
                    raise by_figure[fill.figure]  # noqa: B904 - its context

            return original.fget(fill)

        package, message = _block(diode=case != "no diode")
        if case == "pmos":
            for found in (package, message.dut):
                found.modules[0].netlist.devices[0].pdk_diode.device_class = "pdiode"
        given = _given(package, Readings(message, lambda: _part(message)))
        with unittest.mock.patch.object(
            check_estimates.Fill, "record", property(record)
        ):
            try:
                return diode_bias_program.measure(given)
            except Exception as error:  # noqa: BLE001 - compared
                return error

    def test_two_fills_of_two_errors_each_raised_where_asked(self) -> None:
        nmos, pmos = KeyError("nmos"), KeyError("pmos")
        errors = {"core: nmos": nmos, "core: pmos": pmos}
        self.assertIs(self._measured("nmos", errors), nmos)
        self.assertIs(self._measured("pmos", errors), pmos)
        report = self._measured("no diode", errors)
        self.assertEqual((report.diodes, report.error), (0, ""))

    def test_words_that_raise_where_they_are_formatted(self) -> None:
        """Words whose formatting raises: of a fill asked for, what it
        raised, its context the error, as where the Python assigned them;
        of one not asked for, nothing. Each formatted once, at most."""
        formatted: list[str] = []

        def raising() -> str:
            raise RuntimeError("words refused")

        broken = _Words(raising, formatted)
        found = self._measured("nmos", {"core: nmos": broken})
        self.assertIsInstance(found, RuntimeError)
        self.assertEqual(found.args, ("words refused",))
        self.assertIs(found.__context__, broken)
        self.assertEqual(len(formatted), 1)
        formatted.clear()
        report = self._measured("pmos", {"core: nmos": broken})
        self.assertEqual(report.error, "")
        self.assertLessEqual(len(formatted), 1)
        # Words that format, formatted once, and reported where asked.
        formatted.clear()
        fine = _Words(lambda: "record refused", formatted)
        report = self._measured("nmos", {"core: nmos": fine})
        self.assertEqual(report.error, "record refused")
        self.assertEqual(len(formatted), 1)

    def test_words_raised_of_a_handler_within_their_formatting(self) -> None:
        """Words whose formatting raises within a handler of its own: the
        error's context that handler's, whose context the record's error,
        as the Python formatted them within its `except`."""

        def handled() -> str:
            try:
                {}["inner"]
            except KeyError:
                raise RuntimeError("words refused") from None
            return ""

        def chained() -> str:
            try:
                {}["inner"]
            except KeyError:
                raise RuntimeError("words refused")
            return ""

        broken = _Words(chained, [])
        found = self._measured("nmos", {"core: nmos": broken})
        self.assertIsInstance(found, RuntimeError)
        self.assertIsInstance(found.__context__, KeyError)
        self.assertIs(found.__context__.__context__, broken)
        found = self._measured("nmos", {"core: nmos": _Words(handled, [])})
        self.assertTrue(found.__suppress_context__)

    def test_words_of_a_str_of_its_own_encode(self) -> None:
        """Words of a `str` whose `encode` raises: reported, as protobuf
        encoded the text itself."""

        class Text(str):
            def encode(self, *args: Any, **kwargs: Any) -> bytes:
                raise RuntimeError("encoded")

        found = self._measured(
            "nmos", {"core: nmos": _Words(lambda: Text("record refused"), [])}
        )
        self.assertEqual(found.error, "record refused")

    def test_a_records_error_raised_within_a_callers_handler(self) -> None:
        """What a record raised within a handler of its own, raised again
        within a handler of the caller's: its context its own handler's, as
        where the Python raised it."""
        raised, inner = KeyError("failed record"), LookupError("inner")
        try:
            raise ValueError("the caller's")
        except ValueError:
            found = self._measured("nmos", {"core: nmos": raised}, within=inner)
        self.assertIs(found, raised)
        self.assertIs(found.__context__, inner)
        # Of words that raise, likewise: their context the record's error.
        try:
            raise ValueError("the caller's")
        except ValueError:
            broken = _Words(lambda: str({}["inner"]), [])
            found = self._measured("nmos", {"core: nmos": broken})
        self.assertIsInstance(found, KeyError)
        self.assertIs(found.__context__, broken)

    def test_words_of_a_lone_surrogate(self) -> None:
        """Words that UTF-8 can't hold: of a fill asked for, the
        UnicodeEncodeError of assigning them to the report, as the Python
        raised it; of one not asked for, nothing; and of a refusal of the
        pool, the same."""
        surrogate = ElectromigrationError("bad byte \udcff")
        found = self._measured("nmos", {"core: nmos": surrogate})
        self.assertIsInstance(found, UnicodeEncodeError)
        self.assertIs(found.__context__, surrogate)
        report = self._measured("pmos", {"core: nmos": surrogate})
        self.assertEqual(report.error, "")
        package, message = _block(diode=True)

        def refusing() -> PoolReadings:
            raise ElectromigrationError("bad byte \udcff")

        with self.assertRaises(UnicodeEncodeError):
            diode_bias_program.measure(_given(package, Readings(message, refusing)))

    def test_what_a_record_raised_keeps_its_cause(self) -> None:
        cause = RuntimeError("an invalid estimate")
        try:
            raise KeyError("failed record") from cause
        except KeyError as error:
            caused = error
        found = self._measured("nmos", {"core: nmos": caused})
        self.assertIs(found, caused)
        self.assertIs(found.__cause__, cause)


class PoolErrorTest(unittest.TestCase):
    def test_read_only_where_the_check_reads_the_pool(self) -> None:
        """The file of what reading the pool raised is read where the check
        reads the pool, and nowhere else: of a check that reads none, a
        file that isn't there is no error."""
        original = programs.run

        def missing_error_file(
            name: str,
            arguments: Sequence[str],
            inputs: Mapping[str, bytes | Path],
            outputs: Sequence[str],
        ) -> dict[str, bytes]:
            gone = Path(os.environ["TEST_TMPDIR"]) / "no such file"
            return original(name, [*arguments, f"--pool-error={gone}"], inputs, outputs)

        package, message = _block(diode=False)
        cases: list[tuple[Any, pool.Given]] = [
            (diode_bias_program, _given(package, Readings(message)))
        ]
        idle = PoolReadings()
        idle.CopyFrom(message)
        idle.ClearField("declared")
        cases.append((voltages_program, _given(package, Readings(idle))))
        empty = circuit_pb2.Package(top="top")
        empty.modules.add(name="top").netlist.SetInParent()
        for program in (resistor_currents_program, preferred_resistor_currents_program):
            given = pool.Given(
                target="//t:b",
                pdk=SKY130,
                package=empty,
                cell=None,
                readings=Readings(PoolReadings(spec=True, dut=empty)),
                answers=None,
            )
            cases.append((program, given))
        with unittest.mock.patch.object(programs, "run", missing_error_file):
            for program, given in cases:
                with self.subTest(program=program.__name__):
                    report = program.measure(given)
                    self.assertEqual(report.error, "")


class SharingTest(unittest.TestCase):
    def _written(self) -> tuple[list[Path], contextlib.AbstractContextManager[Any]]:
        written: list[Path] = []
        original = Path.write_bytes

        def recording(path: Path, data: bytes) -> int:
            if path.name.startswith(("readings_", "pool_")) and path.suffix == ".binpb":
                written.append(path)
            return original(path, data)

        return written, unittest.mock.patch.object(Path, "write_bytes", recording)

    def test_deferred_readings_written_once(self) -> None:
        """Two checks of a spec that declares nothing, which read no pool:
        their readings without the pool's part written once of each check's
        kind (`PoolReadings.kind`), as the readings action writes each
        check's file, and removed."""
        package, message = _block(diode=True)
        message.ClearField("declared")

        def unreadable() -> PoolReadings:
            raise AssertionError("the pool is read")

        readings = Readings(message, unreadable)
        root = Path(os.environ["TEST_TMPDIR"])
        before = set(root.iterdir())
        written, patched = self._written()
        with patched, pool_program.sharing():
            for program in (diode_bias_program, voltages_program):
                self.assertIn(
                    "declares no DC state",
                    program.measure(_given(package, readings)).unchecked,
                )
        self.assertEqual(
            [p.name for p in written],
            ["readings_diode_bias_0.binpb", "readings_voltages_1.binpb"],
        )
        self.assertEqual(set(root.iterdir()), before)

    def test_readings_written_once_for_the_checks_given_them(self) -> None:
        package, message = _block(diode=True)
        readings = Readings(message, lambda: _part(message))
        root = Path(os.environ["TEST_TMPDIR"])
        before = set(root.iterdir())
        written, patched = self._written()
        with patched:
            with pool_program.sharing():
                diode = diode_bias_program.measure(_given(package, readings))
                voltages = voltages_program.measure(_given(package, readings))
        self.assertEqual([f.item for f in diode.findings], ["D1"])
        self.assertEqual(voltages.error, "")
        # The readings without the pool's part, of the diode bias's first
        # run, of its kind, the part apart, once for both, and the readings
        # of the voltage check's kind.
        self.assertEqual(
            [p.name for p in written],
            [
                "readings_diode_bias_0.binpb",
                "pool_1.binpb",
                "readings_voltages_2.binpb",
            ],
        )
        self.assertEqual(set(root.iterdir()), before)


if __name__ == "__main__":
    unittest.main()
