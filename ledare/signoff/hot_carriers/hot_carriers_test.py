# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests the hot carrier check's program (hot_carriers_report.rs) as a
sweep runs it, through hot_carriers_program.py, of readings built in
process, and what stays Python of the check: Ledare's estimates of
GF180MCU's 14.1.4.1 a, b and e on both PDKs, as the action fills them;
a block's own statement of an aging-critical device, as the schematic
builds it; and the program of readings built in process, each pool's part
given apart, read where the check reads it, the report of what a file's
readings can hold the program's of the readings' file, among them channels
of two dimensions and NumPy's scalars, which cross as NumPy holds them, and
what reading the pools or making the estimates' records raises. The check's
reports of the cycling inverter's readings, made up or simulated in
process, and the stated devices of a circuit, are
hot_carriers_fixtures_test.rs's, of the fixtures that the build writes
(hot_carriers_fixtures.py); a channel's squares and its current at a DC
state, and each MOSFET's findings against the figures on both PDKs, on
plain data, are hot_carriers_tests.rs's; the channels that the check
reads, of its own pool, are ledare/signoff/measure's extract_tests.rs's and
channel_readings_test.py's."""

from __future__ import annotations

import contextlib
import os
import tempfile
import unittest
import unittest.mock
from collections.abc import Callable, Sequence
from pathlib import Path
from typing import Any

import numpy as np
from google.protobuf import text_format
from google.protobuf.message import DecodeError

from ledare.circuit import circuit_pb2
from ledare.pdk import answers_files, check_estimates, signoff_pb2
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import signoff as signoff_lib
from ledare.pdk import testing as pdk_testing
from ledare.quantity.quantity import value_in
from ledare.schematic.intents import AgingCritical
from ledare.schematic.schematic import Netlist, ground, inp, out
from ledare.signoff import fixture_files, pool, pool_program, pool_readings
from ledare.signoff import readings as signoff_readings
from ledare.signoff.channel_values import Channels, ChannelsError
from ledare.signoff.electromigration.at import At
from ledare.signoff.electromigration.shapes import ElectromigrationError
from ledare.signoff.electromigration.testing import LogicSpec, inverter_spec
from ledare.signoff.flat_devices import flat_devices
from ledare.signoff.hot_carriers import hot_carriers_fixtures, hot_carriers_program
from ledare.signoff.hot_carriers import hot_carriers_report_pb2 as report_pb2
from ledare.signoff.hot_carriers.channel_readings import ChannelReadings
from ledare.signoff.hot_carriers.channel_readings_pb2 import HotCarriersReadings
from ledare.signoff.readings_pb2 import PoolReadings
from ledare.spec.conditions import Condition
from ledare.spec.spec import Spec

GF180 = pdk_testing.load("gf180mcuD")
SKY130 = pdk_testing.load("sky130A")


def _filled(pdk: pdk_lib.Pdk) -> check_estimates.Filled[signoff_pb2.Signoff]:
    """`pdk`'s answers filled from Ledare's estimates, as the action fills
    them."""
    return check_estimates.filled(
        signoff_lib.load(pdk), hot_carriers_program.estimated(pdk)
    )


class PartsTest(unittest.TestCase):
    def test_each_pdks_figures_are_ledares(self) -> None:
        """Half of each class's most V_DS and 100 nA a square, Ledare's rough
        estimates on both PDKs, a guideline of GF180MCU's: gf180mcuD answers
        each figure unchecked, sky130A the whole hazard."""
        for pdk in (GF180, SKY130):
            with self.subTest(pdk=pdk.name):
                own = signoff_lib.load(pdk).hot_carriers
                filled = _filled(pdk)
                answer = filled.answers.hot_carriers
                self.assertTrue(answer.guideline)
                self.assertEqual(
                    answer.source, "GF180MCU design manual, 14.1.4.1 a, b and e"
                )
                self.assertEqual(answer.limits.drain.fraction, 0.5)
                self.assertEqual(value_in(answer.limits.current.per_square, "nA"), 100)
                self.assertEqual(
                    [fill.name for fill in filled.of("hot_carriers")],
                    ["estimated_hot_carriers", "estimated_hot_carriers_current"],
                )
                if pdk is GF180:
                    self.assertTrue(own.limits.drain.HasField("unchecked"))
                    self.assertTrue(own.limits.current.HasField("unchecked"))
                else:
                    self.assertTrue(own.HasField("unchecked"))


class AgingCriticalTest(unittest.TestCase):
    """14.1.4.1 b: a device that a module states aging-critical, whose
    findings are hot_carriers_tests.rs's, and each child's statement where
    it is placed hot_carriers_fixtures_test.rs's."""

    def test_a_blocks_own_statements_are_its_modules_alone(self) -> None:
        """A child that states its M1, placed as X1 and X2 in a parent that
        states its own M3: the parent block's own statements, as the
        schematic builds it, are its module's alone."""
        core = GF180.device_class("core")
        child = Netlist()
        for name in ("M1", "M2"):
            child.add(name, core.nmos(w=1000, l=280), d="y", g="a", s="vss", b="vss")
        child.add_intents(AgingCritical("M1"))
        made = child.build("child", [inp("a"), out("y"), ground("vss")])
        parent = Netlist()
        for name in ("X1", "X2"):
            parent.add(name, made, a="a", y="y", vss="vss")
        parent.add("M3", core.nmos(w=1000, l=280), d="y", g="a", s="vss", b="vss")
        parent.add_intents(AgingCritical("M3"))
        block = parent.build("parent", [inp("a"), out("y"), ground("vss")])
        self.assertEqual(block.aging_critical, {"M3"})


def _made_up(
    spec: Spec[Any, Any], conditions: Sequence[Condition]
) -> dict[At, Channels]:
    """50 uA through each of the inverter's devices' channels at 3 V, its
    V_DS, each in its own direction, at each condition."""
    devices = flat_devices(spec.dut)
    times = np.array([0.0, 1e-9])
    amperes = {}
    volts = {}
    for flat, _, device in devices:
        sign = 1.0 if device.mosfet.polarity == circuit_pb2.NMOS else -1.0
        amperes[flat] = np.array([sign * 5e-5, 0.0])
        volts[flat] = {"d": np.array([sign * 3.0, 0.0]), "s": np.zeros(2)}
    ats = [At("cycling", condition.describe()) for condition in conditions]
    return {at: Channels(times, amperes, volts) for at in ats}


# What reads a pool of the inverter's readings in process: its spec and its
# conditions, to what the pool gives.
_Read = Callable[[Spec[Any, Any], Sequence[Condition]], Any]


def _no_currents(spec: Spec[Any, Any], conditions: Sequence[Condition]) -> Any:
    """No DC state's currents, as the cycling inverter's spec declares
    none."""
    return {}


def _no_voltages(spec: Spec[Any, Any], conditions: Sequence[Condition]) -> Any:
    return signoff_readings.VoltageReadings({}, {})


def _bad_words(pdk: pdk_lib.Pdk) -> list[Any]:
    """`pdk`'s estimates of the hazard's figures, each of a firmness that
    no words name, which only its record reads."""
    found = []
    for estimate in hot_carriers_program.estimated(pdk):
        copy = type(estimate)()
        copy.CopyFrom(estimate)
        # No member of the enum, which protobuf's Python takes of an open
        # one, as an estimate's library could give it.
        setattr(copy, "firmness", 123)
        found.append(copy)
    return found


# A block of no MOSFET and no spec.
_BARE = circuit_pb2.Package(top="t", modules=[circuit_pb2.Module(name="t", netlist={})])

# The program's report of the cycling inverter on gf180mcuD where the check
# holds no device's findings, as it reports an error or reads no channel:
# the spec's declarations, the rule and its source, the use's conditions
# and the MOSFETs counted, recorded of the program (commit fcb4c4edb), so
# that a change of what the program writes in process fails where the
# readings' file and the process would change alike.
_INVERTER = """
cell: "inverter_2edc2e07017b"
pdk: "gf180mcuD"
declared: "the activity cycling"
no_operating_point: "CMOS logic: no current at rest but leakage"
source: "GF180MCU design manual, 14.1.4.1 a, b and e"
guideline: true
conditions: "tt, ff, ss, fs and sf, passives tt, ll, hh, hl and lh, 125 °C, vdd 2.97, 3.3 and 3.63 V"
activities: "cycling"
fraction: 0.5
na_per_square: 100.0
mosfets: 2
"""

# The program's report of `_BARE` on gf180mcuD: the rule and its source
# alone, recorded alike.
_BARE_REPORT = """
cell: "t"
pdk: "gf180mcuD"
source: "GF180MCU design manual, 14.1.4.1 a, b and e"
guideline: true
fraction: 0.5
na_per_square: 100.0
"""


def _expected(text: str, error: str = "") -> report_pb2.HotCarriersReport:
    """The report of `text`, its error `error`."""
    found = text_format.Parse(text, report_pb2.HotCarriersReport())
    found.error = error
    return found


class ProgramTest(unittest.TestCase):
    """The program run as a sweep runs it, of readings built in process:
    each pool's part given apart, read where the check reads it, the
    channels after the pool's, each callback asked in its order and as
    often as the check reads it; the report of readings that a file can
    hold the bytes that the program writes of the readings' file, as the
    readings action writes it where it reads the pools (`_filed`)."""

    def _readings(
        self,
        calls: list[str],
        spec: Spec[Any, Any] | None,
        currents: _Read = _no_currents,
        channels: _Read = _made_up,
    ) -> ChannelReadings:
        """The inverter's readings, its pool's currents read by `currents`
        and its channels by `channels`, each call counted in `calls`."""

        def counted(name: str, read: _Read) -> _Read:
            def reading(spec: Spec[Any, Any], conditions: Sequence[Condition]) -> Any:
                calls.append(name)
                return read(spec, conditions)

            return reading

        found = pool_readings.of_spec(
            spec,
            "//t",
            spec.pdk.name if spec is not None else "",
            "hot_carriers",
            currents=counted("currents", currents),
            voltages=counted("voltages", _no_voltages),
            channels=counted("channels", channels),
        )
        assert isinstance(found, ChannelReadings)
        return found

    def _measured(
        self,
        readings: ChannelReadings,
        package: circuit_pb2.Package,
        estimated: Sequence[Any] | None,
    ) -> bytes:
        """The program's report of `readings` of `package` on gf180mcuD, its
        answers filled from `estimated` where given."""
        given = pool.Given("//t", GF180, package, None, readings, None)
        with contextlib.ExitStack() as stack:
            if estimated is not None:
                stack.enter_context(
                    unittest.mock.patch.object(
                        hot_carriers_program, "estimated", lambda pdk: estimated
                    )
                )
            return hot_carriers_program.measure(given).SerializeToString()

    def _program(
        self,
        calls: list[str],
        channels: _Read = _made_up,
        currents: _Read = _no_currents,
        package: circuit_pb2.Package | None = None,
        estimated: Sequence[Any] | None = None,
    ) -> bytes:
        """The program's report of the cycling inverter, or of `package`
        without a spec, its pool's currents read by `currents`, its channels
        by `channels`, its answers filled from `estimated` where given, each
        callback's calls counted in `calls`."""
        spec = inverter_spec(cls=LogicSpec) if package is None else None
        package = spec.dut.package if spec is not None else package
        assert package is not None
        readings = self._readings(calls, spec, currents, channels)
        return self._measured(readings, package, estimated)

    def _filed(self, channels: _Read = _made_up) -> bytes:
        """The program's report of the cycling inverter's readings' file,
        its channels read by `channels`, as the readings action writes it
        where it reads the pools, run as the check's action runs it, not in
        process, on the PDK's answers file (fixture_files.py's
        `pool_report`): of readings that a file can hold, the report that
        the program writes in process, where the check reports no error,
        which only the action's words of a declined column change."""
        spec = inverter_spec(cls=LogicSpec)
        whole = self._readings([], spec, channels=channels).whole()
        return fixture_files.pool_report(
            hot_carriers_program.HAZARD,
            fixture_files.PoolFixture(spec.dut.package, GF180, whole),
            fixture_files.Program(
                hot_carriers_program.PROGRAM,
                signoff=False,
                answers="hot_carriers",
                parts=("pool", "channels"),
                report=hot_carriers_program.REPORT,
            ),
        )

    def test_the_channels_given_apart(self) -> None:
        calls: list[str] = []
        found = self._program(calls)
        self.assertEqual(found, self._filed())
        self.assertTrue(report_pb2.HotCarriersReport.FromString(found).devices)
        self.assertEqual(calls, ["currents", "voltages", "channels"])

    def test_a_device_that_the_channels_give_no_voltages_of(self) -> None:
        """A device whose current the channels give and whose voltages they
        don't, which a file's readings can't hold: the check's error, as
        `ChannelReadings.channels` gave them."""

        def unvolted(spec: Spec[Any, Any], conditions: Sequence[Condition]) -> Any:
            return {
                at: Channels(c.times, c.amperes, {"MN": c.volts["MN"]})
                for at, c in _made_up(spec, conditions).items()
            }

        report = report_pb2.HotCarriersReport.FromString(self._program([], unvolted))
        self.assertEqual(
            report,
            _expected(
                _INVERTER, "cycling at tt, 125 °C, vdd 2.97 V gives no channel of MP"
            ),
        )

    def test_the_channels_read_anew_each_time(self) -> None:
        """The same readings measured twice within `sharing`, as a sweep
        runs a variant's checks: the channels read anew each time, as the
        Python read them, and the second report of what they gave then."""
        spec = inverter_spec(cls=LogicSpec)

        def unvolted(spec: Spec[Any, Any], conditions: Sequence[Condition]) -> Any:
            return {
                at: Channels(c.times, c.amperes, {"MN": c.volts["MN"]})
                for at, c in _made_up(spec, conditions).items()
            }

        given: list[_Read] = [_made_up, unvolted]

        def channels(spec: Spec[Any, Any], conditions: Sequence[Condition]) -> Any:
            return given.pop(0)(spec, conditions)

        calls: list[str] = []
        readings = self._readings(calls, spec, channels=channels)
        measured = pool.Given("//t", GF180, spec.dut.package, None, readings, None)
        with pool_program.sharing():
            first = hot_carriers_program.measure(measured)
            second = hot_carriers_program.measure(measured)
        self.assertEqual(first.error, "")
        self.assertIn("gives no channel of MP", second.error)
        self.assertEqual(calls.count("channels"), 2)

    def test_what_reading_the_channels_raises(self) -> None:
        """What the check reports is its error, of no words too, which
        stops the measuring: no device's findings; anything else is raised,
        of its class."""
        for words in ("channels refused", ""):

            def reported(
                spec: Spec[Any, Any],
                conditions: Sequence[Condition],
                words: str = words,
            ) -> Any:
                raise ElectromigrationError(words)

            with self.subTest(words=words):
                calls: list[str] = []
                found = self._program(calls, reported)
                self.assertEqual(calls, ["currents", "voltages", "channels"])
                report = report_pb2.HotCarriersReport.FromString(found)
                self.assertEqual(report, _expected(_INVERTER, words))

        def raised(spec: Spec[Any, Any], conditions: Sequence[Condition]) -> Any:
            raise ChannelsError("a result unread")

        with self.assertRaisesRegex(ChannelsError, "^a result unread$"):
            self._program([], raised)

    def test_a_pool_refusal_leaves_the_channels_unread(self) -> None:
        """What reading the pool raised that the check reports, of words or
        none, stops the measuring before the channels: they are never read,
        and the report holds no device's findings."""
        for words in ("pool refused", ""):

            def refused(
                spec: Spec[Any, Any],
                conditions: Sequence[Condition],
                words: str = words,
            ) -> Any:
                raise ElectromigrationError(words)

            with self.subTest(words=words):
                calls: list[str] = []
                found = self._program(calls, currents=refused)
                self.assertEqual(calls, ["currents"])
                report = report_pb2.HotCarriersReport.FromString(found)
                self.assertEqual(report, _expected(_INVERTER, words))

    def test_an_uncovered_use_in_the_checks_own_words(self) -> None:
        """What reading the pool raised that no source covers the use at a
        temperature: the check's error in its own words, which only the
        action's names a declined column in, of a number that `float`
        refuses too."""
        words = "no source covers gf180mcuD at . °C"

        def uncovered(spec: Spec[Any, Any], conditions: Sequence[Condition]) -> Any:
            raise ElectromigrationError(words)

        found = self._program([], currents=uncovered)
        self.assertEqual(
            report_pb2.HotCarriersReport.FromString(found), _expected(_INVERTER, words)
        )

    def test_channels_of_two_dimensions(self) -> None:
        """Times of two dimensions, as NumPy held them, given apart of their
        shape: of one sample a row, the report of one dimension's, which is
        the readings' file's; of two, the TypeError where the Python made a
        time a float."""

        def shaped(shape: tuple[int, ...], samples: int) -> _Read:
            def read(spec: Spec[Any, Any], conditions: Sequence[Condition]) -> Any:
                return {
                    at: Channels(
                        c.times[:samples].reshape(shape),
                        {d: v[:samples] for d, v in c.amperes.items()},
                        {
                            d: {t: v[:samples] for t, v in each.items()}
                            for d, each in c.volts.items()
                        },
                    )
                    for at, c in _made_up(spec, conditions).items()
                }

            return read

        flat = self._program([], shaped((1,), 1))
        self.assertEqual(flat, self._filed(shaped((1,), 1)))
        self.assertEqual(self._program([], shaped((1, 1), 1)), flat)
        with self.assertRaisesRegex(TypeError, "^only length-1 arrays"):
            self._program([], shaped((1, 2), 2))

    def test_channels_of_no_dimensions(self) -> None:
        """Times of NumPy's scalar, which NumPy indexes in its own words, and
        of an array of no dimensions, in an array's, given apart as NumPy
        held them."""

        def scalar(times: Any) -> _Read:
            def read(spec: Spec[Any, Any], conditions: Sequence[Condition]) -> Any:
                return {
                    at: Channels(times, c.amperes, c.volts)
                    for at, c in _made_up(spec, conditions).items()
                }

            return read

        with self.assertRaisesRegex(IndexError, "^invalid index to scalar variable"):
            self._program([], scalar(np.float64(0.0)))
        with self.assertRaisesRegex(IndexError, "^too many indices for array"):
            self._program([], scalar(np.array(0.0)))

    def test_an_answers_file_read_before_the_readings_type(self) -> None:
        """A sweep's answers file, read first, as the Python's `measure`
        read it: its errors before that the readings give no channels."""
        package = circuit_pb2.Package(top="t")
        directory = Path(tempfile.mkdtemp(dir=os.environ.get("TEST_TMPDIR")))
        bad = directory / "bad.binpb"
        bad.write_bytes(b"\xff")
        cases: list[tuple[Path, type[Exception]]] = [
            (directory / "missing.binpb", FileNotFoundError),
            (bad, DecodeError),
        ]
        for path, error in cases:
            given = pool.Given(
                "//t",
                GF180,
                package,
                None,
                signoff_readings.Readings(PoolReadings()),
                path,
            )
            with self.subTest(error=error.__name__), self.assertRaises(error):
                hot_carriers_program.measure(given)
        given = pool.Given(
            "//t",
            GF180,
            package,
            None,
            signoff_readings.Readings(PoolReadings()),
            answers_files.path("gf180mcuD", "hot_carriers"),
        )
        with self.assertRaisesRegex(ValueError, "reads its channels"):
            hot_carriers_program.measure(given)

    def test_an_estimates_words_made_where_the_check_asks_for_them(self) -> None:
        """An estimate of a firmness that no words name, which only its
        record reads, as the check reads it where it holds the findings:
        nothing is refused of a block without a MOSFET, nor of one whose
        pool's refusal stops the measuring; of one measured, its KeyError,
        as the Python raised it there."""
        estimated = _bad_words(GF180)
        bare = report_pb2.HotCarriersReport.FromString(
            self._program([], package=_BARE, estimated=estimated)
        )
        self.assertEqual(bare, _expected(_BARE_REPORT))

        def refused(spec: Spec[Any, Any], conditions: Sequence[Condition]) -> Any:
            raise ElectromigrationError("pool refused")

        report = report_pb2.HotCarriersReport.FromString(
            self._program([], currents=refused, estimated=estimated)
        )
        self.assertEqual(report, _expected(_INVERTER, "pool refused"))
        with self.assertRaises(KeyError) as program:
            self._program([], estimated=estimated)
        self.assertEqual(program.exception.args, (123,))

    def test_a_later_fills_words_raise_only_where_asked(self) -> None:
        """The first fill's record raising a KeyError and the second's an
        error that the check reports whose words raise: the inverter's
        report raises the first, where the check asks for it, and a block
        without a MOSFET's report is written, neither asked for."""
        first = KeyError("first record")

        class Unworded(ElectromigrationError):
            def __str__(self) -> str:
                raise RuntimeError("second words formatted")

        def record(fill: check_estimates.Fill) -> Any:
            if fill.name == "estimated_hot_carriers":
                raise first
            raise Unworded()

        with unittest.mock.patch.object(
            check_estimates.Fill, "record", property(record)
        ):
            with self.assertRaises(KeyError) as raised:
                self._program([])
            self.assertIs(raised.exception, first)
            bare = report_pb2.HotCarriersReport.FromString(
                self._program([], package=_BARE)
            )
            self.assertEqual(bare, _expected(_BARE_REPORT))

    def test_a_records_refusal_that_the_check_reports(self) -> None:
        """What making a fill's record raised that the check reports, of
        words or none, is its error, the findings dropped, as the Python's
        `except` took it where it made the record."""
        for words in ("record refused", ""):

            def refused(fill: check_estimates.Fill, words: str = words) -> Any:
                raise ElectromigrationError(words)

            with (
                self.subTest(words=words),
                unittest.mock.patch.object(
                    check_estimates.Fill, "record", property(refused)
                ),
            ):
                report = report_pb2.HotCarriersReport.FromString(self._program([]))
                self.assertEqual(report, _expected(_INVERTER, words))


class FixturesTest(unittest.TestCase):
    """The command lines of the fixtures that the build writes
    (hot_carriers_fixtures.py), which only a check that reads a deferred
    part would show: of a fixture whose readings defer both pools' parts,
    each part told deferred, and the part that the check reads named."""

    def test_the_deferred_fixtures_tell_both_parts(self) -> None:
        """The generator's fixtures whose readings defer the pools' parts
        tell the program so of each, the electromigration check's pool and
        the check's own channels, so that a check that read either, even
        alone or first, would be refused where the fixture is written
        (commit fcb4c4edb)."""
        program = hot_carriers_fixtures.PROGRAMS[hot_carriers_program.HAZARD]
        for case in ("unanswered", "bare", "bare_unanswered"):
            fixture = hot_carriers_fixtures.CASES[case]("gf180mcuD")
            assert isinstance(fixture, fixture_files.PoolFixture)
            with self.subTest(case=case):
                self.assertTrue(fixture.deferred)
                arguments, _ = fixture_files.invocation(
                    hot_carriers_program.HAZARD, fixture, program
                )
                self.assertIn("--pool-part=deferred", arguments)
                self.assertIn("--channels-part=deferred", arguments)

    def test_a_deferred_part_named_where_the_check_reads_it(self) -> None:
        """The cycling inverter's readings, their pool's part held and the
        channels deferred, which the check reads after the pool: refused,
        naming the channels, not the pool (commit fcb4c4edb); and of readings
        that defer both, the pool, which the check reads first, and not the
        channels, which it never reaches."""
        spec = inverter_spec(cls=LogicSpec)
        found = pool_readings.of_spec(
            spec,
            "//t",
            GF180.name,
            "hot_carriers",
            currents=_no_currents,
            voltages=_no_voltages,
            channels=_made_up,
        )
        assert isinstance(found, ChannelReadings)
        held = found.whole()
        del held.channels[:]
        base = HotCarriersReadings(
            pool=pool_readings.base(spec, "//t", GF180.name, "hot_carriers")
        )
        for readings, parts, words in (
            (held, ("channels",), "reads the channels part of its readings"),
            (base, ("pool", "channels"), "reads the pool part of its readings"),
        ):
            with self.subTest(parts=parts):
                program = fixture_files.Program(
                    hot_carriers_program.PROGRAM,
                    signoff=False,
                    answers="hot_carriers",
                    parts=parts,
                    report=hot_carriers_program.REPORT,
                )
                fixture = fixture_files.PoolFixture(
                    spec.dut.package, GF180, readings, deferred=True
                )
                with self.assertRaisesRegex(ValueError, words):
                    fixture_files.pool_report(
                        hot_carriers_program.HAZARD, fixture, program
                    )


if __name__ == "__main__":
    unittest.main()
