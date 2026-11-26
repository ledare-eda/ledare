"""Tests resistor_currents.py, the check through its extension: a
resistor's current, and the report of a target on gf180mcuD, with currents
made up for it, among them of a block under test without its top module, in
process; and the action's programs (resistor_currents_report.rs, of each
hazard, through programs.py), on the loaded inverter, simulated in process.
The crate's measuring on plain data, a resistor's width, each PDK's figures
and the guideline's, a current held to its figure, each resistor's worst at
the DC states and its peak over the activities, and the block without its
top module as the program reads it, is resistor_currents_tests.rs's."""

from __future__ import annotations

import unittest
from collections.abc import Callable, Mapping, Sequence
from typing import Any

from ledare.circuit import circuit_pb2
from ledare.pdk import answers_files, pdk_pb2, signoff_pb2
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import signoff as signoff_lib
from ledare.quantity.quantity import Quantity
from ledare.signoff import pool, pool_readings, programs
from ledare.signoff.electromigration.at import At
from ledare.signoff.electromigration.entering import Measured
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


class RefusalTest(unittest.TestCase):
    """The binding's refusals of the crate's errors, ResistorCurrentsError,
    whose words resistor_currents_tests.rs holds of the crate alone: the
    class stays tested until the binding goes."""

    def test_a_class_of_no_figure(self) -> None:
        """Of each hazard, a figure of no resistor class: its refusal."""
        for hazard, answer in (
            ("resistor_currents", _answer(SKY130)),
            ("preferred_resistor_currents", _preferred(SKY130)),
        ):
            with (
                self.subTest(hazard),
                self.assertRaisesRegex(
                    resistor_currents.ResistorCurrentsError,
                    rf"no figure of resistor class poly_low, nor why "
                    rf"\(signoff\.{hazard}\)",
                ),
            ):
                resistor_currents.figure(answer.limits, "poly_low", hazard)

    def test_a_state_without_a_resistors_currents(self) -> None:
        """A state that gives no currents of a placed block's resistor."""
        with self.assertRaisesRegex(
            resistor_currents.ResistorCurrentsError,
            r"^low at tt gives no currents of X1:R1's terminals$",
        ):
            resistor_currents.state_findings(
                _answer(SKY130).limits,
                [("R1", (), _resistor()), ("XX1.R1", ("X1",), _resistor(multiplier=1))],
                {At("low", "tt"): {"R1": {"a": 0.0, "b": 0.0}}},
                "resistor_currents",
            )


class PartsTest(unittest.TestCase):
    def test_a_resistors_current_is_its_ends_larger(self) -> None:
        """What leaves through its body doesn't count."""
        self.assertEqual(
            resistor_currents.current_a({"a": 2e-4, "b": -1.9e-4, "body": -1e-5}), 2e-4
        )
        self.assertEqual(resistor_currents.current_a({"a": -1e-4, "b": 1e-4}), 1e-4)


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
        through the program, as operating_point.py's `flat_devices` did:
        resistor_currents_tests.rs holds the crate's, of a file's readings;
        this, the program's, end to end, and the binding's."""
        spec = loaded_spec(GF180)
        for name in ("in process", "program"):
            readings = _read(spec, "//t", _made_up)
            readings.message.dut.top = "absent"
            with self.subTest(name):
                with self.assertRaises(StopIteration) as raised:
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
                # Within the subtest, so that another exception fails only
                # it, not this assertion too.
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
