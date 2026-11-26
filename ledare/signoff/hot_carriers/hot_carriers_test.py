"""Tests hot_carriers.py, the check through its extension, of what Python
that stays gives it: Ledare's estimates of GF180MCU's 14.1.4.1 a, b and e
on both PDKs, as the action fills them; a child's statement of an
aging-critical device, as the schematic builds it, where it is placed; the
report of a target, with currents and voltages made up for it, among them
channels of two dimensions and NumPy's scalars, which cross the binding as
NumPy holds them; and the action's program, hot_carriers_report.rs, through
programs.py and as a sweep runs it, on the inverter of Ledare's
electromigration tests, simulated in process. A channel's squares and its
current at a DC state, and each MOSFET's findings against the figures on
both PDKs, of an activity's channels and a DC state's terminals, b's among
them, on plain data, are hot_carriers_tests.rs's; the channels that the
check reads, signoff/channels.py's, are signoff/channels_test.py's."""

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
from google.protobuf.message import DecodeError

from ledare import units
from ledare.circuit import circuit_pb2
from ledare.pdk import answers_files, check_estimates, pdk_pb2, signoff_pb2
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import signoff as signoff_lib
from ledare.quantity.quantity import value_in
from ledare.schematic.intents import AgingCritical
from ledare.schematic.schematic import Netlist, ground, inp, out, supply
from ledare.signoff import pool, pool_program, pool_readings, programs
from ledare.signoff import readings as signoff_readings
from ledare.signoff.channel_values import Channels, ChannelsError
from ledare.signoff.electromigration.at import At
from ledare.signoff.electromigration.shapes import ElectromigrationError
from ledare.signoff.electromigration.testing import LogicSpec, inverter_spec
from ledare.signoff.hot_carriers import hot_carriers, hot_carriers_program
from ledare.signoff.hot_carriers import hot_carriers_report_pb2 as report_pb2
from ledare.signoff.hot_carriers.channel_readings import ChannelReadings
from ledare.signoff.hot_carriers.hot_carriers import HotCarriersError, Readings
from ledare.signoff.readings_pb2 import PoolReadings
from ledare.signoff.symmetry import operating_point
from ledare.spec.conditions import Condition
from ledare.spec.spec import Spec

GF180 = pdk_lib.load("gf180mcuD")
SKY130 = pdk_lib.load("sky130A")


def _read(
    spec: Spec[Any, Any] | None,
    target: str,
    read: Callable[[Spec[Any, Any], Sequence[Condition]], Readings],
) -> ChannelReadings:
    """The check's readings of `spec`, `target`'s, the pool's part what
    `read` gives, as a test builds them in process
    (signoff/pool_readings.py's `of_spec`)."""
    found = pool_readings.of_spec(
        spec,
        target,
        spec.pdk.name if spec is not None else "",
        "hot_carriers",
        currents=lambda spec, conditions: dict(read(spec, conditions).currents),
        voltages=lambda spec, conditions: signoff_readings.VoltageReadings(
            read(spec, conditions).voltages, {}
        ),
        channels=lambda spec, conditions: read(spec, conditions).channels,
    )
    assert isinstance(found, ChannelReadings)
    return found


def _filled(pdk: pdk_lib.Pdk) -> check_estimates.Filled[signoff_pb2.Signoff]:
    """`pdk`'s answers filled from Ledare's estimates, as the action fills
    them."""
    return check_estimates.filled(
        signoff_lib.load(pdk), hot_carriers_program.estimated(pdk)
    )


class PartsTest(unittest.TestCase):
    def test_a_report_of_channels_of_two_dimensions(self) -> None:
        """Channels read in process whose times are of two dimensions, as
        the Python read them: of two samples a row, its TypeError where it
        made a time a float, not read flat; of one, the report of one."""

        def shaped(
            shape: tuple[int, ...], samples: int
        ) -> Callable[[Spec[Any, Any], Sequence[Condition]], Readings]:
            def read(spec: Spec[Any, Any], conditions: Sequence[Condition]) -> Readings:
                made = _made_up(spec, conditions)
                return Readings(
                    made.currents,
                    made.voltages,
                    {
                        at: Channels(
                            c.times[:samples].reshape(shape),
                            {d: v[:samples] for d, v in c.amperes.items()},
                            {
                                d: {t: v[:samples] for t, v in each.items()}
                                for d, each in c.volts.items()
                            },
                        )
                        for at, c in made.channels.items()
                    },
                )

            return read

        spec = inverter_spec(cls=LogicSpec)

        def report(
            read: Callable[[Spec[Any, Any], Sequence[Condition]], Readings],
        ) -> report_pb2.HotCarriersReport:
            return hot_carriers.measure_target(
                spec.dut.package, GF180, _filled(GF180), _read(spec, "//t", read), "//t"
            )

        with self.assertRaisesRegex(TypeError, "only length-1 arrays"):
            report(shaped((1, 2), 2))
        self.assertEqual(
            report(shaped((1, 1), 1)).SerializeToString(),
            report(shaped((1,), 1)).SerializeToString(),
        )

        # Times of NumPy's scalar, which NumPy indexes in its own words, and
        # of an array of no dimensions, in an array's.
        def scalar(
            made: Any,
        ) -> Callable[[Spec[Any, Any], Sequence[Condition]], Readings]:
            def read(spec: Spec[Any, Any], conditions: Sequence[Condition]) -> Readings:
                found = _made_up(spec, conditions)
                return Readings(
                    found.currents,
                    found.voltages,
                    {
                        at: Channels(made, c.amperes, c.volts)
                        for at, c in found.channels.items()
                    },
                )

            return read

        with self.assertRaisesRegex(IndexError, "^invalid index to scalar variable"):
            report(scalar(np.float64(0.0)))
        with self.assertRaisesRegex(IndexError, "^too many indices for array"):
            report(scalar(np.array(0.0)))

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
    """14.1.4.1 b: a device that a module states aging-critical, held as
    a's, whose findings are hot_carriers_tests.rs's."""

    def test_a_childs_statement_is_its_own_where_it_is_placed(self) -> None:
        """A child that states its M1, placed as X1 and X2 in a parent that
        states its own M3: each where it is placed, a placed block's by its
        instances' path, of the block as the schematic builds it; the
        block's own statements are its module's alone."""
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
        self.assertEqual(
            hot_carriers.stated(block.package, block.name), {"X1:M1", "X2:M1", "M3"}
        )
        self.assertEqual(block.aging_critical, {"M3"})


def _stated_inverter_spec() -> Spec[Any, Any]:
    """The inverter of `inverter_spec`, its NMOS stated aging-critical."""
    p = units.um(2)
    core = GF180.device_class("core")
    netlist = Netlist()
    netlist.add("MP", core.pmos(w=4000, l=280), d="y", g="a", s="vdd", b="vdd")
    netlist.add("MN", core.nmos(w=2000, l=280), d="y", g="a", s="vss", b="vss")
    netlist.add_intents(AgingCritical("MN"))
    block = netlist.build(
        "stated_inverter",
        [inp("a"), out("y"), supply("vdd"), ground("vss")],
    )
    plain = inverter_spec(cls=LogicSpec)
    return LogicSpec(block, GF180, p, requirements=plain.requirements)


def _made_up(spec: Spec[Any, Any], conditions: Sequence[Condition]) -> Readings:
    """50 uA through each of the inverter's devices' channels at 3 V, its
    V_DS, each in its own direction, at each condition."""
    devices = operating_point.flat_devices(spec.dut)
    times = np.array([0.0, 1e-9])
    amperes = {}
    volts = {}
    for flat, _, device in devices:
        sign = 1.0 if device.mosfet.polarity == circuit_pb2.NMOS else -1.0
        amperes[flat] = np.array([sign * 5e-5, 0.0])
        volts[flat] = {"d": np.array([sign * 3.0, 0.0]), "s": np.zeros(2)}
    ats = [At("cycling", condition.describe()) for condition in conditions]
    return Readings({}, {}, {at: Channels(times, amperes, volts) for at in ats})


class MeasureTargetTest(unittest.TestCase):
    def test_each_finding_rests_on_both_estimates(self) -> None:
        """The inverter's MN and MP, each over half of 3.63 V, MN's one way
        alone; each finding held by both of Ledare's estimates, which the
        report names with how many they held."""
        spec = inverter_spec(cls=LogicSpec)
        report = hot_carriers.measure_target(
            spec.dut.package, GF180, _filled(GF180), _read(spec, "//t", _made_up), "//t"
        )
        self.assertEqual(report.error, "")
        self.assertTrue(report.guideline)
        self.assertEqual((report.fraction, report.na_per_square), (0.5, 100))
        self.assertEqual((report.mosfets, report.longer), (2, 0))
        self.assertEqual(list(report.activities), ["cycling"])
        self.assertEqual(
            [(e.estimate, e.held) for e in report.estimated],
            [("estimated_hot_carriers", 3), ("estimated_hot_carriers_current", 3)],
        )
        found = {f.item: f for d in report.devices for f in (d.drain, d.bidirectional)}
        self.assertEqual(list(report.aging_critical), [])
        self.assertFalse(any(d.HasField("aging_critical") for d in report.devices))
        self.assertTrue(found["MN: V_DS"].over)
        self.assertTrue(found["MP: V_DS"].over)
        self.assertFalse(found["MN: bidirectional"].over)
        self.assertEqual(
            list(found["MN: V_DS"].estimates),
            ["estimated_hot_carriers", "estimated_hot_carriers_current"],
        )

    def test_a_stated_device_is_named_and_held_by_both_estimates(self) -> None:
        """The inverter's MN stated aging-critical: the report names it, and
        its b finding is over its figure."""
        spec = _stated_inverter_spec()
        report = hot_carriers.measure_target(
            spec.dut.package, GF180, _filled(GF180), _read(spec, "//t", _made_up), "//t"
        )
        self.assertEqual(report.error, "")
        self.assertEqual(list(report.aging_critical), ["MN"])
        mn = next(d for d in report.devices if d.device == "MN")
        self.assertTrue(mn.aging_critical.over)
        self.assertEqual(mn.aging_critical.item, "MN: aging-critical")
        self.assertEqual(
            [(e.estimate, e.held) for e in report.estimated],
            [("estimated_hot_carriers", 4), ("estimated_hot_carriers_current", 4)],
        )

    def test_a_pdk_that_answers_it_unchecked_reads_nothing(self) -> None:
        def nothing(spec: Spec[Any, Any], conditions: Sequence[Condition]) -> Readings:
            raise AssertionError("read")

        answers = signoff_lib.load(GF180)
        answers.hot_carriers.CopyFrom(
            signoff_pb2.HotCarriers(unchecked=pdk_pb2.Unchecked(reason="r"))
        )
        spec = inverter_spec(cls=LogicSpec)
        report = hot_carriers.measure_target(
            spec.dut.package,
            GF180,
            check_estimates.Filled(answers, ()),
            _read(spec, "//t", nothing),
            "//t",
        )
        self.assertEqual(report.unchecked, "gf180mcuD answers it unchecked: r")

    def test_a_block_without_a_mosfet_reads_nothing(self) -> None:
        """Nothing is at risk, whatever the spec declares, a block without
        one too: the check reads nothing, and reports no reason that it
        has nothing to read, but the PDK's."""

        def nothing(spec: Spec[Any, Any], conditions: Sequence[Condition]) -> Readings:
            raise AssertionError("read")

        bare = circuit_pb2.Package(
            top="t", modules=[circuit_pb2.Module(name="t", netlist={})]
        )
        report = hot_carriers.measure_target(
            bare, GF180, _filled(GF180), _read(None, "//t", nothing), "//t"
        )
        self.assertEqual((report.mosfets, report.unchecked, report.error), (0, "", ""))
        self.assertTrue(report.source)
        self.assertEqual(list(report.states), [])
        answers = signoff_lib.load(GF180)
        answers.hot_carriers.CopyFrom(
            signoff_pb2.HotCarriers(unchecked=pdk_pb2.Unchecked(reason="r"))
        )
        unanswered = hot_carriers.measure_target(
            bare,
            GF180,
            check_estimates.Filled(answers, ()),
            _read(None, "//t", nothing),
            "//t",
        )
        self.assertEqual(unanswered.unchecked, "gf180mcuD answers it unchecked: r")

    def test_a_figure_that_the_answer_leaves_unchecked_holds_nothing(self) -> None:
        """gf180mcuD's own answer, unfilled: each finding unchecked, with the
        reasons."""
        spec = inverter_spec(cls=LogicSpec)
        report = hot_carriers.measure_target(
            spec.dut.package,
            GF180,
            check_estimates.Filled(signoff_lib.load(GF180), ()),
            _read(spec, "//t", _made_up),
            "//t",
        )
        self.assertEqual(report.error, "")
        for device in report.devices:
            self.assertIn("14.1.4.1 a, gives no V_DS", device.drain.unchecked)
            self.assertFalse(device.drain.over)


class MainTest(unittest.TestCase):
    def test_the_action_on_the_cycling_inverter_simulated(self) -> None:
        """The action's program, given its readings, the activity simulated
        in process: the inverter's least-length devices switch across the
        supply, each conducting at its most V_DS, and its NMOS's current
        reverses only where its output is kicked past a rail."""
        spec = inverter_spec(cls=LogicSpec, scales=(1.0,))
        # Its readings, the DC state and the channels simulated in process,
        # as a sweep reads them, written where its action would read them.
        found = pool_readings.in_process(spec, "//t", "gf180mcuD", "hot_carriers", None)
        assert isinstance(found, ChannelReadings)
        written = programs.run(
            hot_carriers_program.PROGRAM,
            [
                "report",
                "--circuit={circuit}",
                "--pdk=gf180mcuD",
                "--descriptor={descriptor}",
                "--block=//t",
                "--readings={readings}",
                f"--pool-answers={answers_files.path('gf180mcuD', 'pool')}",
                f"--answers={answers_files.path('gf180mcuD', 'hot_carriers')}",
                "--report={report}",
            ],
            {
                "circuit": spec.dut.package.SerializeToString(),
                "descriptor": GF180.descriptor.SerializeToString(),
                "readings": found.whole().SerializeToString(deterministic=True),
            },
            ["report"],
        )
        report = report_pb2.HotCarriersReport.FromString(written["report"])
        self.assertEqual(report.error, "")
        found = {f.item: f for d in report.devices for f in (d.drain, d.bidirectional)}
        self.assertTrue(found["MN: V_DS"].over)
        self.assertTrue(found["MP: V_DS"].over)
        self.assertFalse(found["MN: bidirectional"].over)


# What reads a pool of the inverter's readings in process: its spec and its
# conditions, to what the pool gives.
_Read = Callable[[Spec[Any, Any], Sequence[Condition]], Any]


def _made_up_currents(spec: Spec[Any, Any], conditions: Sequence[Condition]) -> Any:
    return dict(_made_up(spec, conditions).currents)


def _made_up_voltages(spec: Spec[Any, Any], conditions: Sequence[Condition]) -> Any:
    return signoff_readings.VoltageReadings(_made_up(spec, conditions).voltages, {})


def _made_up_channels(spec: Spec[Any, Any], conditions: Sequence[Condition]) -> Any:
    return _made_up(spec, conditions).channels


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


class ProgramTest(unittest.TestCase):
    """The program run as a sweep runs it, of readings built in process:
    each pool's part given apart, read where the check reads it, the
    channels after the pool's, each report the bytes that the check's
    binding writes in process of the same readings, each callback asked in
    the same order and as often."""

    def _readings(
        self,
        calls: list[str],
        spec: Spec[Any, Any] | None,
        currents: _Read = _made_up_currents,
        channels: _Read = _made_up_channels,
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
            voltages=counted("voltages", _made_up_voltages),
            channels=counted("channels", channels),
        )
        assert isinstance(found, ChannelReadings)
        return found

    def _program(
        self,
        calls: list[str],
        channels: _Read = _made_up_channels,
        currents: _Read = _made_up_currents,
        package: circuit_pb2.Package | None = None,
        estimated: Sequence[Any] | None = None,
    ) -> bytes:
        """The program's report of the inverter, or of `package` without a
        spec, its pool's currents read by `currents`, its channels by
        `channels`, its answers filled from `estimated` where given, each
        callback's calls counted in `calls`."""
        spec = inverter_spec(cls=LogicSpec) if package is None else None
        package = spec.dut.package if spec is not None else package
        assert package is not None
        given = pool.Given(
            "//t",
            GF180,
            package,
            None,
            self._readings(calls, spec, currents, channels),
            None,
        )
        with contextlib.ExitStack() as stack:
            if estimated is not None:
                stack.enter_context(
                    unittest.mock.patch.object(
                        hot_carriers_program, "estimated", lambda pdk: estimated
                    )
                )
            return hot_carriers_program.measure(given).SerializeToString()

    def _both(
        self,
        channels: _Read = _made_up_channels,
        currents: _Read = _made_up_currents,
        package: circuit_pb2.Package | None = None,
        estimated: Sequence[Any] | None = None,
    ) -> tuple[bytes, bytes, list[str]]:
        """The program's report (`_program`) and the binding's, each
        callback's calls the same, which it returns."""
        calls: list[str] = []
        found = self._program(calls, channels, currents, package, estimated)
        program = list(calls)
        calls.clear()
        spec = inverter_spec(cls=LogicSpec) if package is None else None
        package = spec.dut.package if spec is not None else package
        assert package is not None
        filled = check_estimates.filled(
            signoff_lib.load(GF180),
            estimated
            if estimated is not None
            else hot_carriers_program.estimated(GF180),
        )
        expected = hot_carriers.measure_target(
            package,
            GF180,
            filled,
            self._readings(calls, spec, currents, channels),
            "//t",
        ).SerializeToString()
        self.assertEqual(program, calls)
        return found, expected, calls

    def test_the_channels_given_apart(self) -> None:
        found, expected, calls = self._both()
        self.assertEqual(found, expected)
        self.assertTrue(report_pb2.HotCarriersReport.FromString(found).devices)
        self.assertEqual(calls, ["currents", "voltages", "channels"])

    def test_a_device_that_the_channels_give_no_voltages_of(self) -> None:
        """A device whose current the channels give and whose voltages they
        don't, which a file's readings can't hold: the check's error, as
        `ChannelReadings.channels` gave them."""

        def unvolted(spec: Spec[Any, Any], conditions: Sequence[Condition]) -> Any:
            return {
                at: Channels(c.times, c.amperes, {"MN": c.volts["MN"]})
                for at, c in _made_up(spec, conditions).channels.items()
            }

        found, expected, _ = self._both(unvolted)
        self.assertEqual(found, expected)
        self.assertIn(
            "gives no channel of MP",
            report_pb2.HotCarriersReport.FromString(found).error,
        )

    def test_the_channels_read_anew_each_time(self) -> None:
        """The same readings measured twice within `sharing`, as a sweep
        runs a variant's checks: the channels read anew each time, as the
        Python read them, and the second report of what they gave then."""
        spec = inverter_spec(cls=LogicSpec)

        def unvolted(spec: Spec[Any, Any], conditions: Sequence[Condition]) -> Any:
            return {
                at: Channels(c.times, c.amperes, {"MN": c.volts["MN"]})
                for at, c in _made_up(spec, conditions).channels.items()
            }

        given: list[_Read] = [_made_up_channels, unvolted]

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
                found, expected, _ = self._both(reported)
                self.assertEqual(found, expected)
                report = report_pb2.HotCarriersReport.FromString(found)
                self.assertEqual(report.error, words)
                self.assertEqual(
                    (list(report.devices), list(report.estimated)), ([], [])
                )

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
                found, expected, calls = self._both(currents=refused)
                self.assertEqual(found, expected)
                self.assertNotIn("channels", calls)
                report = report_pb2.HotCarriersReport.FromString(found)
                self.assertEqual(report.error, words)
                self.assertEqual(
                    (list(report.devices), list(report.estimated)), ([], [])
                )

    def test_an_uncovered_use_in_the_checks_own_words(self) -> None:
        """What reading the pool raised that no source covers the use at a
        temperature: the check's error in its own words, as the binding
        gave it, which only the action's names a declined column in, of a
        number that `float` refuses too."""
        words = "no source covers gf180mcuD at . °C"

        def uncovered(spec: Spec[Any, Any], conditions: Sequence[Condition]) -> Any:
            raise ElectromigrationError(words)

        found, expected, _ = self._both(currents=uncovered)
        self.assertEqual(found, expected)
        self.assertEqual(report_pb2.HotCarriersReport.FromString(found).error, words)

    def test_channels_of_two_dimensions(self) -> None:
        """Times of two dimensions, as NumPy held them, given apart of their
        shape: of one sample a row, the report of one dimension's; of two,
        the TypeError where the Python made a time a float."""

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
                    for at, c in _made_up(spec, conditions).channels.items()
                }

            return read

        found, expected, _ = self._both(shaped((1, 1), 1))
        self.assertEqual(found, expected)
        self.assertEqual(found, self._both(shaped((1,), 1))[0])
        with self.assertRaisesRegex(TypeError, "^only length-1 arrays"):
            self._program([], shaped((1, 2), 2))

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
        bare = circuit_pb2.Package(
            top="t", modules=[circuit_pb2.Module(name="t", netlist={})]
        )
        found, expected, _ = self._both(package=bare, estimated=estimated)
        self.assertEqual(found, expected)
        self.assertEqual(report_pb2.HotCarriersReport.FromString(found).error, "")

        def refused(spec: Spec[Any, Any], conditions: Sequence[Condition]) -> Any:
            raise ElectromigrationError("pool refused")

        found, expected, _ = self._both(currents=refused, estimated=estimated)
        self.assertEqual(found, expected)
        self.assertEqual(
            report_pb2.HotCarriersReport.FromString(found).error, "pool refused"
        )
        with self.assertRaises(KeyError) as binding:
            filled = check_estimates.filled(signoff_lib.load(GF180), estimated)
            spec = inverter_spec(cls=LogicSpec)
            hot_carriers.measure_target(
                spec.dut.package, GF180, filled, self._readings([], spec), "//t"
            )
        with self.assertRaises(KeyError) as program:
            self._program([], estimated=estimated)
        self.assertEqual(program.exception.args, binding.exception.args)
        self.assertEqual(program.exception.args, (123,))

    def test_a_later_fills_words_raise_only_where_asked(self) -> None:
        """The first fill's record raising a KeyError and the second's an
        error whose words raise: the inverter's report raises the first,
        where the check asks for it, and a block without a MOSFET's report
        is the binding's, neither asked for."""
        first = KeyError("first record")

        class Unworded(HotCarriersError):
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
            bare = circuit_pb2.Package(
                top="t", modules=[circuit_pb2.Module(name="t", netlist={})]
            )
            found, expected, _ = self._both(package=bare)
            self.assertEqual(found, expected)

    def test_a_records_refusal_that_the_check_reports(self) -> None:
        """What making a fill's record raised that the check reports, of
        words or none, is its error, the findings dropped, as the Python's
        `except` took it where it made the record."""
        for words in ("record refused", ""):

            def refused(fill: check_estimates.Fill, words: str = words) -> Any:
                raise HotCarriersError(words)

            with (
                self.subTest(words=words),
                unittest.mock.patch.object(
                    check_estimates.Fill, "record", property(refused)
                ),
            ):
                found, expected, _ = self._both()
                self.assertEqual(found, expected)
                report = report_pb2.HotCarriersReport.FromString(found)
                self.assertEqual(report.error, words)
                self.assertEqual(
                    (list(report.devices), list(report.estimated)), ([], [])
                )


if __name__ == "__main__":
    unittest.main()
