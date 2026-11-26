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

from ledare.circuit import circuit_pb2
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import signoff as signoff_lib
from ledare.signoff import pool, pool_program, programs
from ledare.signoff.diode_bias import diode_bias, diode_bias_program
from ledare.signoff.electromigration.shapes import ElectromigrationError
from ledare.signoff.readings import Readings
from ledare.signoff.readings_pb2 import PoolReadings
from ledare.signoff.resistor_currents import (
    preferred_resistor_currents_program,
    resistor_currents,
    resistor_currents_program,
)
from ledare.signoff.voltages import voltages, voltages_program
from ledare.spec.conditions import Condition

GF180 = pdk_lib.load("gf180mcuD")
SKY130 = pdk_lib.load("sky130A")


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
        report, given the readings apart or within `sharing`, is the bytes
        that its check's binding writes in process of the same readings and
        answers."""
        package, message = _block(diode=True)

        def raising() -> PoolReadings:
            raise ElectromigrationError()

        answer = signoff_lib.load(GF180).diode_bias
        for sharing in (False, True):
            for program in (diode_bias_program, voltages_program):
                given = _given(package, Readings(message, raising))
                filled = pool.filled_descriptor(given, program.ESTIMATES)
                if program is diode_bias_program:
                    expected = diode_bias.measure_target(
                        package,
                        GF180,
                        answer,
                        Readings(message, raising),
                        "//t:b",
                        filled,
                    )
                else:
                    expected = voltages.measure_target(
                        package, GF180, Readings(message, raising), "//t:b", filled
                    )
                with self.subTest(sharing=sharing, program=program.__name__):
                    with (
                        pool_program.sharing() if sharing else contextlib.nullcontext()
                    ):
                        found = program.measure(given)
                    self.assertEqual((found.error, list(found.states)), ("", ["held"]))
                    self.assertEqual(
                        found.SerializeToString(), expected.SerializeToString()
                    )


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


class PartTest(unittest.TestCase):
    """The pool's part read in process stands for the readings' own whole,
    as readings.py's `_pool_part` read it: each program's report the bytes
    that its check's binding writes in process of the same readings."""

    def _cases(
        self, stale: bool, read: bool
    ) -> list[tuple[str, Callable[[], tuple[bytes, bytes]]]]:
        """Each program's report and its binding's, of readings whose part
        is `read` or not, and whose message holds readings of its own where
        `stale`, which an empty part stands for."""
        cases: list[tuple[str, Callable[[], tuple[bytes, bytes]]]] = []
        package, message = _block(diode=True)
        held = _part(message)
        held.read = read
        if stale:
            message.MergeFrom(held)
            held = PoolReadings()
        part = held
        answer = signoff_lib.load(GF180).diode_bias
        for program in (diode_bias_program, voltages_program):

            def run(
                program: Any = program,
                package: circuit_pb2.Package = package,
                message: PoolReadings = message,
                part: PoolReadings = part,
            ) -> tuple[bytes, bytes]:
                given = _given(package, Readings(message, lambda: part))
                filled = pool.filled_descriptor(given, program.ESTIMATES)
                inner = Readings(message, lambda: part)
                if program is diode_bias_program:
                    expected = diode_bias.measure_target(
                        package, GF180, answer, inner, "//t:b", filled
                    )
                else:
                    expected = voltages.measure_target(
                        package, GF180, inner, "//t:b", filled
                    )
                found = program.measure(given)
                return found.SerializeToString(), expected.SerializeToString()

            cases.append((program.__name__, run))
        package, message = _resistor_block()
        currents = _currents(message, read)
        if stale:
            message.MergeFrom(currents)
            currents = PoolReadings()
        for program in (resistor_currents_program, preferred_resistor_currents_program):

            def run_resistor(
                program: Any = program,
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
                expected = resistor_currents.measure_target(
                    package,
                    SKY130,
                    program.HAZARD,
                    getattr(signoff_lib.load(SKY130), program.HAZARD),
                    Readings(message, lambda: part),
                    "//t:b",
                )
                return program.measure(given).SerializeToString(), (
                    expected.SerializeToString()
                )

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
        their readings without the pool's part written once, and removed."""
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
        self.assertEqual([p.name for p in written], ["readings_0.binpb"])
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
        # run, and the part apart, each once, for both.
        self.assertEqual(
            [p.name for p in written], ["readings_0.binpb", "pool_1.binpb"]
        )
        self.assertEqual(set(root.iterdir()), before)


if __name__ == "__main__":
    unittest.main()
