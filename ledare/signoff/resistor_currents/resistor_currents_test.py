"""Tests resistor_currents.py: a resistor's width and current, the figures
that hold them on both PDKs, the guideline's beside them, each resistor's
worst at the DC states and its peak over the activities, and the report of
a target, with currents made up for it; and the action's programs
(resistor_currents_report.rs, of each hazard, through programs.py), on the loaded inverter, simulated in
process."""

from __future__ import annotations

import unittest
from collections.abc import Callable, Mapping, Sequence
from typing import Any

import numpy as np

from ledare.circuit import circuit_pb2
from ledare.pdk import answers_files, pdk_pb2, signoff_pb2
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import signoff as signoff_lib
from ledare.quantity.quantity import Quantity, value_in
from ledare.signoff import items, pool, pool_readings, programs
from ledare.signoff.electromigration.at import At
from ledare.signoff.electromigration.entering import Measured, Waveforms
from ledare.signoff.electromigration.testing import inverter_spec
from ledare.signoff.readings import Readings
from ledare.signoff.resistor_currents import (
    preferred_resistor_currents_program,
    resistor_currents,
    resistor_currents_program,
    resistor_currents_report_pb2,
)
from ledare.signoff.symmetry import operating_point
from ledare.signoff.testing import loaded_spec
from ledare.spec.conditions import Condition
from ledare.spec.spec import Spec

GF180 = pdk_lib.load("gf180mcuD")
SKY130 = pdk_lib.load("sky130A")


def _read(
    spec: Spec[Any, Any] | None,
    target: str,
    read: Callable[[Spec[Any, Any], Sequence[Condition]], Mapping[At, Measured]],
) -> Readings:
    """The check's readings of `spec`, `target`'s, the pool's part what
    `read` gives, as a test builds them in process
    (signoff/pool_readings.py's `of_spec`)."""
    return pool_readings.of_spec(
        spec,
        target,
        spec.pdk.name if spec is not None else "",
        "resistor_currents",
        currents=read,
    )


def _answer(pdk: pdk_lib.Pdk) -> signoff_pb2.ResistorCurrents:
    return signoff_lib.load(pdk).resistor_currents


def _preferred(pdk: pdk_lib.Pdk) -> signoff_pb2.ResistorCurrents:
    return signoff_lib.load(pdk).preferred_resistor_currents


def _resistor(width_nm: int = 350, multiplier: int = 2) -> circuit_pb2.Device:
    return circuit_pb2.Device(
        name="R1",
        pdk_resistor=circuit_pb2.PdkResistor(
            a="a",
            b="b",
            body="vss",
            device_class="poly_high",
            width_nm=width_nm,
            multiplier=multiplier,
        ),
    )


class PartsTest(unittest.TestCase):
    def test_a_resistors_width_is_its_strips(self) -> None:
        self.assertAlmostEqual(
            resistor_currents.width_um(_resistor().pdk_resistor), 0.7
        )
        self.assertAlmostEqual(
            resistor_currents.width_um(_resistor(1000, 0).pdk_resistor), 1.0
        )

    def test_a_resistors_current_is_its_ends_larger(self) -> None:
        """What leaves through its body doesn't count."""
        self.assertEqual(
            resistor_currents.current_a({"a": 2e-4, "b": -1.9e-4, "body": -1e-5}), 2e-4
        )
        self.assertEqual(resistor_currents.current_a({"a": -1e-4, "b": 1e-4}), 1e-4)

    def test_each_pdks_figures(self) -> None:
        """Each resistor class's figure, as its source gives it, and the
        kind: HRES.11's 1 mA per um, a limit for its life, on gf180mcuD;
        res_high_po's 500 uA, where its models are valid, on sky130A."""
        for pdk, ma, kind in (
            (GF180, 1.0, pdk_pb2.VoltageFigures.RELIABILITY),
            (SKY130, 0.5, pdk_pb2.VoltageFigures.MODEL_VALIDITY),
        ):
            with self.subTest(pdk=pdk.name):
                limits = _answer(pdk).limits
                self.assertEqual(limits.kind, kind)
                found = resistor_currents.figure(
                    limits, "poly_high", "resistor_currents"
                )
                self.assertEqual(value_in(found.at_most, "mA/um"), ma)
                with self.assertRaisesRegex(
                    resistor_currents.ResistorCurrentsError,
                    r"no figure of resistor class poly_low, nor why "
                    r"\(signoff\.resistor_currents\)",
                ):
                    resistor_currents.figure(limits, "poly_low", "resistor_currents")

    def test_each_pdks_preferred_figures(self) -> None:
        """The current that the PDK prefers, a guideline: res_high_po's
        "preferred use" of 100 uA per um on sky130A, of a kind of its own, a
        preference stated without a reason (not where the models end, as
        they hold to the 500 uA beside it), below the figure beside it; none
        on gf180mcuD, whose manual states none."""
        preferred = _preferred(SKY130)
        self.assertTrue(preferred.guideline)
        self.assertEqual(preferred.limits.kind, pdk_pb2.VoltageFigures.PREFERRED_USE)
        found = resistor_currents.figure(
            preferred.limits, "poly_high", "preferred_resistor_currents"
        )
        with self.assertRaisesRegex(
            resistor_currents.ResistorCurrentsError,
            r"\(signoff\.preferred_resistor_currents\)",
        ):
            resistor_currents.figure(
                preferred.limits, "poly_low", "preferred_resistor_currents"
            )
        self.assertEqual(value_in(found.at_most, "mA/um"), 0.1)
        self.assertLess(
            value_in(found.at_most, "mA/um"),
            value_in(
                resistor_currents.figure(
                    _answer(SKY130).limits, "poly_high", "resistor_currents"
                ).at_most,
                "mA/um",
            ),
        )
        self.assertIn("HRES.11", _preferred(GF180).unchecked.reason)

    def test_a_current_meets_its_figure_within_the_tolerance(self) -> None:
        """Within the operating point's reltol of itself, as
        signoff/holding_test.py
        holds a current per um; a figure that the source leaves out holds
        nothing."""
        holding = signoff_pb2.ResistorCurrentFigure(
            device_class="poly_high", at_most=Quantity(value=0.5, unit="mA/um")
        )
        for ma_per_um, over in ((0.5 * (1 + 5e-7), False), (0.501, True)):
            with self.subTest(ma_per_um=ma_per_um):
                found = resistor_currents_report_pb2.ResistorCurrentFinding(
                    ma_per_um=ma_per_um
                )
                resistor_currents.held(found, holding)
                self.assertEqual(found.over, over)
                self.assertAlmostEqual(found.ratio, ma_per_um / 0.5)
        unchecked = signoff_pb2.ResistorCurrentFigure(
            device_class="poly_high", unchecked=pdk_pb2.Unchecked(reason="none")
        )
        found = resistor_currents_report_pb2.ResistorCurrentFinding(ma_per_um=9)
        resistor_currents.held(found, unchecked)
        self.assertEqual((found.unchecked, found.over, found.ratio), ("none", False, 0))


def _devices() -> list[tuple[str, Sequence[str], circuit_pb2.Device]]:
    """R1 of the block's own module, and R1 of X1, a placed block's."""
    return [("R1", (), _resistor()), ("XX1.R1", ("X1",), _resistor(multiplier=1))]


class FindingsTest(unittest.TestCase):
    def test_each_resistors_worst_at_the_states(self) -> None:
        """The worst of each, the earliest where several are as bad, by its
        item's name, against its class's figure: 0.35 mA in 0.7 um is
        0.5 mA per um, at sky130A's figure; 0.21 mA in 0.35 um over it."""
        states = {
            At("low", "tt"): {
                "R1": {"a": 3.5e-4, "b": -3.5e-4},
                "XX1.R1": {"a": 1e-4, "b": -1e-4},
            },
            At("high", "tt"): {
                "R1": {"a": -3.5e-4, "b": 3.5e-4},
                "XX1.R1": {"a": 2.1e-4, "b": -2.1e-4},
            },
        }
        found = resistor_currents.state_findings(
            _answer(SKY130).limits, _devices(), states, "resistor_currents"
        )
        self.assertEqual([f.item for f in found], ["R1", "X1:R1"])
        self.assertEqual(
            [f.item for f in found], [items.device(i, d.name) for _, i, d in _devices()]
        )
        first, second = found
        self.assertEqual((first.state, first.over), ("low", False))
        self.assertAlmostEqual(first.ma_per_um, 0.5)
        self.assertAlmostEqual(first.width_um, 0.7)
        self.assertEqual(
            (second.state, second.condition, second.over), ("high", "tt", True)
        )
        self.assertAlmostEqual(second.ratio, 1.2)

    def test_a_state_without_a_resistors_currents_is_an_error(self) -> None:
        with self.assertRaisesRegex(
            resistor_currents.ResistorCurrentsError, "gives no currents of X1:R1"
        ):
            resistor_currents.state_findings(
                _answer(SKY130).limits,
                _devices(),
                {At("low", "tt"): {"R1": {"a": 0.0, "b": 0.0}}},
                "resistor_currents",
            )

    def test_each_resistors_peak_over_the_activities_unchecked(self) -> None:
        times = np.array([0.0, 1e-9, 2e-9])
        periods = {
            At("cycling", "tt"): Waveforms(
                times,
                {
                    "R1": {"a": np.array([0.0, 7e-4, -1e-4]), "b": np.zeros(3)},
                    "XX1.R1": {"a": np.zeros(3), "b": np.array([0.0, -1e-4, 0.0])},
                },
            )
        }
        found = resistor_currents.transient_findings(_devices(), periods)
        self.assertEqual([f.item for f in found], ["R1", "X1:R1"])
        self.assertAlmostEqual(found[0].ma_per_um, 1.0)
        self.assertEqual(found[0].unchecked, resistor_currents.TRANSIENTS_UNCHECKED)
        self.assertFalse(found[0].over)


def _made_up(
    spec: Spec[Any, Any], conditions: Sequence[Condition]
) -> dict[At, Measured]:
    """0.3 mA through every resistor, at each DC state and condition."""
    devices = resistor_currents.resistors(operating_point.flat_devices(spec.dut))
    return {
        At(state, condition.describe()): {
            flat: {"a": 3e-4, "b": -3e-4, "body": 0.0} for flat, _, _ in devices
        }
        for condition in conditions
        for state in ("midway",)
    }


class MeasureTargetTest(unittest.TestCase):
    def test_what_has_nothing_to_read_is_unchecked(self) -> None:
        """As signoff/pool_measuring_test.py holds it, by the check's
        answer, reading
        nothing."""

        def nothing(
            spec: Spec[Any, Any], conditions: Sequence[Condition]
        ) -> Mapping[At, Measured]:
            raise AssertionError("read")

        unanswered = signoff_pb2.ResistorCurrents(
            unchecked=pdk_pb2.Unchecked(reason="r")
        )
        spec = loaded_spec(GF180)
        report = resistor_currents.measure_target(
            spec.dut.package,
            GF180,
            "resistor_currents",
            unanswered,
            _read(spec, "//t", nothing),
            "//t",
        )
        self.assertEqual(report.unchecked, "gf180mcuD answers it unchecked: r")

    def test_a_block_without_resistors_reads_nothing(self) -> None:
        def nothing(
            spec: Spec[Any, Any], conditions: Sequence[Condition]
        ) -> Mapping[At, Measured]:
            raise AssertionError("read")

        spec = inverter_spec()
        report = resistor_currents.measure_target(
            spec.dut.package,
            GF180,
            "resistor_currents",
            _answer(GF180),
            _read(spec, "//t", nothing),
            "//t",
        )
        self.assertEqual((report.unchecked, report.error), ("", ""))
        self.assertEqual((report.resistor_count, list(report.resistors)), (0, []))
        self.assertEqual(list(report.states), [])
        # Nothing is at risk without a spec either.
        bare = resistor_currents.measure_target(
            spec.dut.package,
            GF180,
            "resistor_currents",
            _answer(GF180),
            _read(None, "//t", nothing),
            "//t",
        )
        self.assertEqual((bare.resistor_count, bare.unchecked), (0, ""))

    def test_each_resistor_at_every_condition(self) -> None:
        """The loaded inverter's load, 0.3 mA in its 1 um on gf180mcuD, 0.3 of
        HRES.11's 1 mA per um, at the pool's conditions."""
        spec = loaded_spec(GF180)
        report = resistor_currents.measure_target(
            spec.dut.package,
            GF180,
            "resistor_currents",
            _answer(GF180),
            _read(spec, "//t", _made_up),
            "//t",
        )
        self.assertEqual(report.error, "")
        self.assertEqual(
            report.source, "GF180MCU design manual, 10.1 (PRES.8) and 10.3 (HRES.11)"
        )
        self.assertFalse(report.guideline)
        self.assertIn("vdd 2.97, 3.3 and 3.63 V", report.conditions)
        (load,) = report.resistors
        self.assertEqual((load.item, load.over), ("R1", False))
        self.assertAlmostEqual(load.ratio, 0.3)
        self.assertEqual(list(report.transients), [])

    def test_a_block_under_test_without_its_top_module(self) -> None:
        """A block under test whose top names no module of it raises the
        bare StopIteration of `Block.module`'s `next`, in process and
        through the program, as operating_point.py's `flat_devices` did."""
        spec = loaded_spec(GF180)
        for name in ("in process", "program"):
            readings = _read(spec, "//t", _made_up)
            readings.message.dut.top = "absent"
            with self.subTest(name), self.assertRaises(StopIteration) as raised:
                if name == "in process":
                    resistor_currents.measure_target(
                        spec.dut.package,
                        GF180,
                        "resistor_currents",
                        _answer(GF180),
                        readings,
                        "//t",
                    )
                else:
                    resistor_currents_program.measure(
                        pool.Given(
                            target="//t",
                            pdk=GF180,
                            package=spec.dut.package,
                            cell=None,
                            readings=readings,
                            answers=None,
                        )
                    )
            self.assertEqual(raised.exception.args, ())

    def test_a_guideline_is_held_alike_and_marked(self) -> None:
        """The same load against a guideline's figure, made up on gf180mcuD,
        whose own answer is unchecked: 0.3 mA in its 1 um, 3 of 0.1 mA per
        um, over it, and the report marked a guideline."""
        guideline = signoff_pb2.ResistorCurrents(
            source="a guideline",
            guideline=True,
            limits=signoff_pb2.ResistorCurrentFigures(
                kind=pdk_pb2.VoltageFigures.RELIABILITY,
                resistors=[
                    signoff_pb2.ResistorCurrentFigure(
                        device_class="poly_high",
                        at_most=Quantity(value=0.1, unit="mA/um"),
                    )
                ],
            ),
        )
        spec = loaded_spec(GF180)
        report = resistor_currents.measure_target(
            spec.dut.package,
            GF180,
            "preferred_resistor_currents",
            guideline,
            _read(spec, "//t", _made_up),
            "//t",
        )
        self.assertEqual(report.error, "")
        self.assertTrue(report.guideline)
        (load,) = report.resistors
        self.assertEqual((load.item, load.over), ("R1", True))
        self.assertAlmostEqual(load.ratio, 3.0)

    def test_an_answer_by_a_deck_names_its_hazard(self) -> None:
        decked = signoff_pb2.ResistorCurrents(deck=pdk_pb2.DeckRules())
        spec = loaded_spec(GF180)
        report = resistor_currents.measure_target(
            spec.dut.package,
            GF180,
            "preferred_resistor_currents",
            decked,
            _read(spec, "//t", _made_up),
            "//t",
        )
        self.assertIn(
            "signoff.preferred_resistor_currents) is answered by a deck", report.error
        )

    def test_a_use_without_a_lifetime_is_an_error(self) -> None:
        spec = loaded_spec(GF180)
        spec.requirements.ClearField("lifetime")
        report = resistor_currents.measure_target(
            spec.dut.package,
            GF180,
            "resistor_currents",
            _answer(GF180),
            _read(spec, "//t", _made_up),
            "//t",
        )
        self.assertIn("lifetime", report.error)
        self.assertEqual(list(report.resistors), [])


def _run(program: str) -> resistor_currents_report_pb2.ResistorCurrentsReport:
    """The report that the action's program, `program` in the runfiles,
    writes of the loaded inverter on gf180mcuD, given no pool, at its
    nominal supply, run as the action runs it (programs.py)."""
    spec = loaded_spec(GF180, scales=(1.0,))
    # Its readings, simulated in process, as a sweep reads them.
    readings = pool_readings.in_process(
        spec, "//t", "gf180mcuD", "resistor_currents", None
    ).complete()
    found = programs.run(
        program,
        [
            "report",
            "--circuit={circuit}",
            "--pdk=gf180mcuD",
            "--descriptor={descriptor}",
            "--signoff={signoff}",
            "--block=//t",
            "--readings={readings}",
            f"--pool-answers={answers_files.path('gf180mcuD', 'pool')}",
            "--report={report}",
        ],
        {
            "circuit": spec.dut.package.SerializeToString(),
            "descriptor": GF180.descriptor.SerializeToString(),
            "signoff": signoff_lib.file_of(GF180).SerializeToString(),
            "readings": readings.SerializeToString(deterministic=True),
        },
        ["report"],
    )
    return resistor_currents_report_pb2.ResistorCurrentsReport.FromString(
        found["report"]
    )


class MainTest(unittest.TestCase):
    def test_the_action_on_the_loaded_inverter_simulated(self) -> None:
        """The action's program, given no pool, simulates the DC state in
        process and writes the report, its load's current from its
        simulations."""
        report = _run(resistor_currents_program.PROGRAM)
        self.assertEqual(report.error, "")
        (load,) = report.resistors
        self.assertEqual(load.item, "R1")
        self.assertGreater(load.ma, 0)
        self.assertLess(load.ratio, 1)

    def test_the_guidelines_action_reads_its_own_answer(self) -> None:
        """The guideline's program reads its hazard's answer, which gf180mcuD
        answers unchecked, so it simulates nothing."""
        report = _run(preferred_resistor_currents_program.PROGRAM)
        self.assertEqual(
            report.unchecked,
            f"gf180mcuD answers it unchecked: {_preferred(GF180).unchecked.reason}",
        )
        self.assertEqual(list(report.resistors), [])


if __name__ == "__main__":
    unittest.main()
