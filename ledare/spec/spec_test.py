"""Tests for conditions, expectations and running specs."""

from __future__ import annotations

import contextlib
import io
import math
import re
import tempfile
import unittest
from pathlib import Path
from typing import Any, cast

import numpy as np
from google.protobuf import text_format

from ledare import requirements, units, units_pb2
from ledare.layout.child_cells import ChildCells
from ledare.layout.geometry import Rect
from ledare.layout.inverter_case import draw_inverter
from ledare.layout.layout import Cell, Layout, LayoutGenerator, layout
from ledare.parameters_pb2 import NoParameters, NoRequirements
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import pdk_pb2
from ledare.quantity.quantity import Quantity, QuantityError, value_in
from ledare.requirements_test_pb2 import Requirements
from ledare.schematic.schematic import (
    Block,
    Netlist,
    generator,
    ground,
    inp,
    out,
    supply,
)
from ledare.signoff import verification_pb2
from ledare.sim.tolerances import VNTOL
from ledare.spec import (
    measurement_pb2,
    preparation,
    reading,
    reports,
    runner,
    spec_report_pb2,
)
from ledare.spec.bench import Bench, MeasurementData, Simulation, dimension, measurement
from ledare.spec.conditions import (
    SUPPLY_CLASS,
    Condition,
    corners,
    nominal,
    passive_corners,
    pvt,
    supplies,
    supply_cap,
    sweep,
    temperatures,
    use_supplies,
)
from ledare.spec.dut import block as dut_block
from ledare.spec.spec import (
    CONFIDENCE,
    RESISTOR_SIZE,
    SUPPLY_WIRING,
    Estimate,
    Gradients,
    LayoutSize,
    MonteCarlo,
    Spec,
    conditions_of,
    each,
    every,
    expect,
    expect_true,
    gradient_conditions,
    gradient_sensitivities,
    gradient_sensitivity,
    mean,
    measurements_of,
    parameters_type,
    record,
    requirements_type,
    sigma,
    spec,
)


def _sky130() -> pdk_lib.Pdk:
    return pdk_lib.load("sky130A")


def _gf180() -> pdk_lib.Pdk:
    return pdk_lib.load("gf180mcuD")


def _unchecked(pdk: pdk_lib.Pdk) -> pdk_lib.Pdk:
    """`pdk`, its descriptor answering the voltage hazard unchecked."""
    descriptor = pdk_pb2.Pdk()
    descriptor.CopyFrom(pdk.descriptor)
    descriptor.signoff.voltages.unchecked.reason = "a fixture's"
    return pdk_lib.Pdk(descriptor)


def _empty_block() -> Block:
    return Netlist().build("empty", [])


class ConditionsTest(unittest.TestCase):
    def test_nominal(self) -> None:
        (condition,) = nominal.resolve(_sky130())
        self.assertEqual(condition.corner, "tt")
        self.assertEqual(condition.temperature_c, 27)
        self.assertAlmostEqual(condition.vdd, 1.8)

    def test_product(self) -> None:
        conditions = corners("ss", "ff") * temperatures(-40, 125) * supplies(0.9)
        resolved = list(conditions.resolve(_sky130()))
        self.assertEqual(len(resolved), 4)
        self.assertEqual(
            [(c.corner, c.temperature_c) for c in resolved],
            [("ss", -40), ("ss", 125), ("ff", -40), ("ff", 125)],
        )
        self.assertAlmostEqual(resolved[0].vdd, 1.62)

    def test_sweep_values(self) -> None:
        """A block-specific dimension is a quantity, which a test reads in
        the unit that its sweep states, and a report records so."""
        (low, high) = list(
            sweep(
                "vcm", Quantity(value=0.5, unit="V"), Quantity(value=1200, unit="mV")
            ).resolve(_sky130())
        )
        self.assertEqual(low["vcm"], Quantity(value=0.5, unit="V"))
        self.assertEqual(high["vcm"], Quantity(value=1200, unit="mV"))
        self.assertEqual(value_in(high["vcm"], "V"), 1.2)
        self.assertEqual(
            list(high.proto().swept),
            [
                measurement_pb2.NamedQuantity(
                    name="vcm", quantity=Quantity(value=1200, unit="mV")
                )
            ],
        )
        with self.assertRaises(KeyError):
            low["other"]

    def test_a_condition_records_its_temperature_and_supply_as_quantities(
        self,
    ) -> None:
        (condition,) = (temperatures(125) * supplies(0.9)).resolve(_sky130())
        recorded = condition.proto()
        self.assertEqual(recorded.temperature, Quantity(value=125, unit="degC"))
        self.assertEqual(recorded.vdd, Quantity(value=condition.vdd, unit="V"))

    def test_conditions_are_one_where_their_values_are_in_one_unit(self) -> None:
        """Two sweeps' values are one condition where their values and units
        are, as the cap makes two stated supplies one; a value in another unit
        is another condition, which reports keep apart."""
        a, b, c = sweep(
            "iin",
            Quantity(value=2e-05, unit="A"),
            Quantity(value=2e-05, unit="A"),
            Quantity(value=20, unit="uA"),
        ).resolve(_sky130())
        self.assertEqual(a, b)
        self.assertNotEqual(a, c)
        # A test's copy of a quantity leaves its condition as it was.
        a["iin"].value = 1
        self.assertEqual(a, b)

    def test_a_sweep_takes_quantities_of_one_dimension(self) -> None:
        with self.assertRaisesRegex(TypeError, "takes quantities"):
            sweep("vcm", 0.5)  # ty: ignore[invalid-argument-type]
        with self.assertRaisesRegex(QuantityError, "without its unit"):
            sweep("vcm", Quantity(value=0.5))
        with self.assertRaisesRegex(QuantityError, "without its value"):
            sweep("vcm", Quantity(unit="V"))
        with self.assertRaises(QuantityError):
            sweep("vcm", Quantity(value=0.5, unit="volt"))
        with self.assertRaisesRegex(ValueError, "of two dimensions"):
            sweep("vcm", Quantity(value=0.5, unit="V"), Quantity(value=0.5, unit="1"))
        # A level is of both V/V's and W/W's dimension, which aren't of one,
        # so that each two units are compared, not each with the first.
        with self.assertRaisesRegex(ValueError, "in V/V and in W/W"):
            sweep(
                "gain",
                Quantity(value=6, unit="dB"),
                Quantity(value=2, unit="V/V"),
                Quantity(value=4, unit="W/W"),
            )

    def test_pvt_size(self) -> None:
        self.assertEqual(len(pvt), 45)

    def test_unknown_corner(self) -> None:
        with self.assertRaises(ValueError):
            corners("typical")

    def test_describe(self) -> None:
        """A block-specific dimension prints in the unit that its sweep
        states, as its report's condition does, but a number's, `1`."""
        (condition,) = (
            corners("ss")
            * sweep("iin", Quantity(value=2e-05, unit="A"))
            * sweep("vcm", Quantity(value=0.9, unit="1"))
        ).resolve(_sky130())
        described = "ss, 27 °C, vdd 1.8 V, iin=2e-05 A, vcm=0.9"
        self.assertEqual(condition.describe(), described)
        self.assertEqual(reading.describe_condition(condition.proto()), described)

    def test_passive_corners_are_a_dimension_of_their_own(self) -> None:
        """A condition that names no passive corner has the typical one,
        which neither its description nor its report says; one that names
        another says it, beside its MOSFET corner."""
        (typical,) = corners("ss").resolve(_sky130())
        self.assertEqual(typical.passive_corner, "tt")
        self.assertEqual(typical.proto().passive_corner, "")
        conditions = list((corners("ss") * passive_corners()).resolve(_sky130()))
        self.assertEqual(
            [(c.corner, c.passive_corner) for c in conditions],
            [("ss", p) for p in ("tt", "ll", "hh", "hl", "lh")],
        )
        self.assertEqual(conditions[0], typical)
        hl = conditions[3]
        self.assertEqual(hl.describe(), "ss, passives hl, 27 °C, vdd 1.8 V")
        self.assertEqual(hl.proto().passive_corner, "hl")
        self.assertEqual(
            reading.describe_condition(hl.proto()), "ss, passives hl, 27 °C, vdd 1.8 V"
        )
        self.assertEqual(
            reading.describe_condition(typical.proto()), "ss, 27 °C, vdd 1.8 V"
        )
        with self.assertRaisesRegex(ValueError, "unknown passive corner 'ht'"):
            passive_corners("ht")
        with self.assertRaisesRegex(ValueError, "reserved"):
            sweep("passive_corner", Quantity(value=1, unit="1"))


class SupplyCapTest(unittest.TestCase):
    """A supply that a test states above the highest that the PDK's voltage
    figures allow its devices is capped there."""

    def test_the_cap_names_only_its_limiting_figures_sources(self) -> None:
        descriptor = pdk_pb2.Pdk()
        descriptor.CopyFrom(_sky130().descriptor)
        answer = descriptor.signoff.voltages
        answer.source = "Default supply rules"
        nmos = answer.limits.mosfets[0].nmos
        nmos.gate_body.at_most.CopyFrom(Quantity(value=1.95, unit="V"))
        nmos.gate_body.source = "Specific gate-body rule"
        nmos.drain_source.at_most.CopyFrom(Quantity(value=4.0, unit="V"))
        nmos.drain_source.source = "Looser drain rule"
        cap = supply_cap(pdk_lib.Pdk(descriptor), SUPPLY_CLASS)
        assert cap is not None
        self.assertEqual(cap.highest, 1.95)
        self.assertEqual(cap.source, "Default supply rules; Specific gate-body rule")

    def test_pvt_on_sky130A_simulates_at_1_95_V(self) -> None:
        """1.1 of 1.8 V, 1.98 V, is beyond SKY130's models of its core
        devices, so it comes down to 1.95 V, 1.083 of nominal; 0.9 and 1.0
        stay."""
        conditions = list(pvt.resolve(_sky130()))
        self.assertEqual(len(conditions), 45)
        self.assertEqual(sorted({c.vdd for c in conditions}), [0.9 * 1.8, 1.8, 1.95])
        highest = [c for c in conditions if c.vdd == 1.95]
        self.assertEqual(len(highest), 15)
        self.assertEqual(highest[0].supply_scale, 1.95 / 1.8)
        self.assertEqual(highest[0].describe(), "tt, -40 °C, vdd 1.95 V")
        self.assertEqual(highest[0].proto().vdd, Quantity(value=1.95, unit="V"))
        self.assertEqual(pvt.above_cap(_sky130()), [1.1])

    def test_gf180mcuD_allows_1_1_of_its_supply_exactly(self) -> None:
        """1.1 of 3.3 V meets the 3.63 V of gf180mcuD's figures, so `pvt`
        simulates there as it states, to the bit."""
        conditions = list(pvt.resolve(_gf180()))
        self.assertEqual(sorted({c.supply_scale for c in conditions}), [0.9, 1.0, 1.1])
        self.assertEqual(pvt.above_cap(_gf180()), [])
        cap = supply_cap(_gf180(), SUPPLY_CLASS)
        assert cap is not None
        self.assertEqual((cap.highest, cap.scale), (3.63, 1.1))
        self.assertEqual(cap.kind, pdk_pb2.VoltageFigures.RELIABILITY)

    def test_the_cap_is_the_descriptors(self) -> None:
        """The cap reads the PDK's figures, the least of a class's that a
        supply bounds, of either polarity: sky130A's where its models are
        valid, with their source, its 5 V devices' gate's 5.5 V below their
        V_DS's 11 V, and gf180mcuD's for their life, its 6 V devices' 6 V;
        none where the descriptor answers the hazard unchecked, which leaves
        every supply as stated."""
        cap = supply_cap(_sky130(), SUPPLY_CLASS)
        assert cap is not None
        self.assertEqual(
            (cap.supply_class, cap.nominal, cap.highest), ("core", 1.8, 1.95)
        )
        self.assertEqual(cap.kind, pdk_pb2.VoltageFigures.MODEL_VALIDITY)
        self.assertIn("SkyWater's device details", cap.source)
        for pdk, highest in ((_sky130(), 5.5), (_gf180(), 6.0)):
            thick = supply_cap(pdk, "thick_oxide")
            assert thick is not None
            self.assertEqual((thick.nominal, thick.highest), (5.0, highest))
        unchecked = _unchecked(_sky130())
        self.assertIsNone(supply_cap(unchecked, SUPPLY_CLASS))
        self.assertEqual([c.vdd for c in supplies(1.1).resolve(unchecked)], [1.1 * 1.8])
        self.assertEqual(supplies(1.1).above_cap(unchecked), [])

    def test_a_use_s_supplies_are_never_capped(self) -> None:
        """The electromigration and voltage checks simulate a use's supplies
        as it states them, as the voltage check holds them to the figures;
        no test states them."""
        self.assertEqual(
            [c.vdd for c in use_supplies(1.1).resolve(_sky130())], [1.1 * 1.8]
        )
        self.assertEqual(use_supplies(1.1).above_cap(_sky130()), [])
        with self.assertRaisesRegex(ValueError, "reserved"):
            sweep("use_supply_scale", Quantity(value=1.1, unit="1"))

    def test_a_stated_supply_at_or_below_the_cap_stays(self) -> None:
        """1.083 of 1.8 V, 1.9494 V, is within 1.95 V."""
        (condition,) = supplies(1.083).resolve(_sky130())
        self.assertEqual(condition.supply_scale, 1.083)
        self.assertEqual(supplies(0.9, 1.083).above_cap(_sky130()), [])

    def test_two_supplies_that_the_cap_makes_one_are_one_condition(self) -> None:
        """Two above the cap, or one at it and one above it, in either
        order."""
        at = 1.95 / 1.8
        for stated in ((1.0, 1.1, 1.2), (1.0, at, 1.1), (1.0, 1.1, at)):
            with self.subTest(stated=stated):
                conditions = list(
                    (corners("ss", "ff") * supplies(*stated)).resolve(_sky130())
                )
                self.assertEqual(
                    [(c.corner, round(c.vdd, 9)) for c in conditions],
                    [("ss", 1.8), ("ss", 1.95), ("ff", 1.8), ("ff", 1.95)],
                )
        self.assertEqual(supplies(1.0, 1.2, 1.1).above_cap(_sky130()), [1.1, 1.2])
        self.assertEqual(supplies(at, 1.1).above_cap(_sky130()), [1.1])
        self.assertEqual(len(supplies(at, 1.1)), 2)


def _q(value: float, unit: str) -> Quantity:
    return Quantity(value=value, unit=unit)


def _v(value: float) -> Quantity:
    """`value` volts, the unit of the tests' plain figures."""
    return Quantity(value=value, unit="V")


def _recording() -> list[measurement_pb2.Measurement]:
    """The measurements of a recording of a test at the nominal condition."""
    (condition,) = nominal.resolve(_sky130())
    return record("test_x", condition).measurements


class ExpectTest(unittest.TestCase):
    def test_margins(self) -> None:
        (condition,) = nominal.resolve(_sky130())
        recording = record("test_x", condition)
        self.assertTrue(expect(_v(1.1), "a").at_least(_v(1.0)))
        self.assertFalse(expect(_v(1.1), "b").at_most(_v(1.0)))
        self.assertTrue(expect(_v(1.5), "c").between(_v(1.0), _v(2.0)))
        self.assertTrue(expect(_v(1.04), "d").within_relative(_v(1.0), 0.05))
        self.assertFalse(expect_true(False, "e"))
        by_label = {m.label: m for m in recording.measurements}
        self.assertAlmostEqual(by_label["a"].margin, 0.1)
        self.assertAlmostEqual(by_label["a"].relative_margin, 0.1)
        self.assertAlmostEqual(by_label["b"].margin, -0.1)
        self.assertAlmostEqual(by_label["c"].relative_margin, 1.0)
        self.assertAlmostEqual(by_label["d"].relative_margin, 0.2)
        self.assertFalse(by_label["e"].passed)
        self.assertEqual(by_label["a"].test, "test_x")
        self.assertEqual(by_label["a"].condition.corner, "tt")

    def test_a_functional_check_records_a_number(self) -> None:
        """A functional check, the one expectation that isn't of
        quantities, records 1 or 0, of no unit, held to at least 1."""
        measurements = _recording()
        self.assertTrue(expect_true(True, "ports"))
        (ports,) = measurements
        self.assertEqual(
            (ports.value, ports.unit, ports.limit.at_least, ports.quantity),
            (1.0, "", 1.0, False),
        )


# Numbers whose mean is 0.1 and whose standard deviation is 1 (ddof 1), and
# samples of them in V.
_NUMBERS = [0.1 + x for x in (-1.0, -1.0, 0.0, 1.0, 1.0)]
_SAMPLES = [_v(x) for x in _NUMBERS]


class EstimateTest(unittest.TestCase):
    def test_sigma_is_bounded_by_the_chi_square_distribution(self) -> None:
        """With n samples, the 95 % one-sided bounds of a standard deviation
        are s sqrt((n - 1) / q), q the chi-square's 95th and 5th
        percentiles of n - 1 degrees: of 5 samples, 9.488 and 0.7107."""
        estimate = sigma(_SAMPLES)
        self.assertEqual(CONFIDENCE, 0.95)
        self.assertAlmostEqual(estimate.estimate, 1.0)
        self.assertEqual(estimate.samples, 5)
        self.assertAlmostEqual(estimate.lower, math.sqrt(4 / 9.487729), places=5)
        self.assertAlmostEqual(estimate.upper, math.sqrt(4 / 0.710723), places=5)
        # Of 50 samples, the upper bound is a fifth above the estimate.
        fifty = sigma([_v((-1) ** k * (1 + k % 3)) for k in range(50)])
        self.assertAlmostEqual(fifty.upper / fifty.estimate, 1.2017, places=4)

    def test_mean_is_bounded_by_students_t(self) -> None:
        """Of 5 samples, t's 95th percentile of 4 degrees is 2.132."""
        estimate = mean(_SAMPLES)
        self.assertAlmostEqual(estimate.estimate, 0.1)
        half = 2.131847 / math.sqrt(5)
        self.assertAlmostEqual(estimate.lower, 0.1 - half, places=5)
        self.assertAlmostEqual(estimate.upper, 0.1 + half, places=5)

    def test_arithmetic_carries_the_bounds(self) -> None:
        estimate = Estimate(estimate=1.0, lower=0.8, upper=1.3, samples=10, unit="V")

        def bounds(e: Estimate) -> tuple[float, float, float]:
            return (round(e.lower, 9), round(e.estimate, 9), round(e.upper, 9))

        self.assertEqual(bounds(3 * estimate), (2.4, 3.0, 3.9))
        self.assertEqual((3 * estimate).samples, 10)
        self.assertEqual(bounds(estimate / 2), (0.4, 0.5, 0.65))
        self.assertEqual(bounds(-estimate), (-1.3, -1.0, -0.8))
        self.assertEqual(bounds(estimate - _v(1)), (-0.2, 0.0, 0.3))
        # |x| of an interval about 0 is at most its larger end's size.
        self.assertEqual(bounds(abs(estimate - _v(1))), (0.0, 0.0, 0.3))
        self.assertEqual(abs(-estimate), estimate)

    def test_too_few_samples(self) -> None:
        for values in ([], [_v(1.0)]):
            with self.subTest(values=values), self.assertRaises(ValueError):
                sigma(values)

    def test_expect_checks_the_bound_towards_the_limit(self) -> None:
        (condition,) = nominal.resolve(_sky130())
        recording = record("test_x", condition)
        estimate = Estimate(estimate=1.0, lower=0.8, upper=1.3, samples=10, unit="V")
        self.assertFalse(expect(estimate, "upper").at_most(_v(1.2)))
        self.assertTrue(expect(estimate, "lower").at_least(_v(0.7)))
        self.assertFalse(expect(estimate, "lower_fails").at_least(_v(0.9)))
        self.assertTrue(expect(estimate, "range").between(_v(0.5), _v(1.5)))
        self.assertFalse(expect(estimate, "range_high").between(_v(0.5), _v(1.25)))
        by_label = {m.label: m for m in recording.measurements}
        upper = by_label["upper"]
        self.assertEqual(upper.value, 1.3)
        self.assertAlmostEqual(upper.margin, -0.1)
        self.assertEqual(upper.sampled.estimate, 1.0)
        self.assertEqual(upper.sampled.samples, 10)
        self.assertEqual(upper.sampled.confidence, 0.95)
        self.assertEqual(by_label["lower"].value, 0.8)
        # A range's nearer end: the lower bound 0.3 above 0.5, the upper 0.2
        # below 1.5.
        self.assertEqual(by_label["range"].value, 1.3)
        self.assertAlmostEqual(by_label["range"].margin, 0.2)
        self.assertEqual(by_label["range_high"].value, 1.3)
        # An ordinary value has no estimate.
        expect(_v(1.0), "plain").at_most(_v(2.0))
        self.assertFalse(recording.measurements[-1].HasField("sampled"))
        self.assertEqual(
            reading.describe_value(upper),
            "1.3 V (the 95% bound of 10 samples' estimate 1 V)",
        )

    def test_a_statistic_of_samples_that_dont_spread_is_refused(self) -> None:
        """Samples that don't vary, or vary by their rounding only, measure
        no mismatch: a check of them raises rather than passing."""
        (condition,) = nominal.resolve(_sky130())
        recording = record("test_x", condition)
        for label, statistic, limit in (
            ("equal", 3 * sigma([_v(0.5)] * 20), 1e-3),
            # About 0 by construction, as a line through two codes leaves
            # their errors: the limit gives the scale.
            ("rounding", 3 * sigma([_v(k * 1e-18) for k in range(20)]), 0.25),
            (
                "mean",
                abs(mean([_v(1.0 + 2e-16 * (k % 2)) for k in range(20)])),
                2.0,
            ),
        ):
            with (
                self.subTest(label),
                self.assertRaisesRegex(
                    ValueError, f"^{label}: its 20 samples don't spread"
                ),
            ):
                expect(statistic, label).at_most(_v(limit))
        # A range's ends give the scale too.
        with self.assertRaisesRegex(ValueError, "^range: its 20 samples"):
            expect(3 * sigma([_v(k * 1e-18) for k in range(20)]), "range").within(
                _v(0), _v(0.25)
            )
        self.assertEqual(list(recording.measurements), [])
        # A spread of 2e-8 of its limit, far less than mismatch gives, is
        # measured.
        small = 3 * sigma([_v(k * 1e-9) for k in range(20)])
        self.assertTrue(expect(small, "small").at_most(_v(1.0)))
        # A sample that isn't a number fails the check, as it did.
        nan = 3 * sigma([_v(math.nan)] + [_v(0.5)] * 19)
        self.assertFalse(expect(nan, "nan").at_most(_v(1.0)))
        self.assertEqual(recording.measurements[-1].label, "nan")

    def test_only_a_spread_may_hold_resistors_size(self) -> None:
        """A standard deviation's bound, scaled or its absolute value, may
        say that it bounds the spread that a block's resistors' mismatch
        gives (`holds=RESISTOR_SIZE`), which its measurement records; a
        mean, a spread shifted by a value and a plain value are refused, as
        the sign-off table trusts what a report records."""
        (condition,) = nominal.resolve(_sky130())
        recording = record("test_x", condition)
        for statistic in (3 * sigma(_SAMPLES) / 2, abs(-sigma(_SAMPLES))):
            self.assertTrue(statistic.spread)
            self.assertTrue(
                expect(statistic, "ratio_3sigma", holds=RESISTOR_SIZE).at_most(_v(10))
            )
        self.assertEqual([m.holds for m in recording.measurements], [RESISTOR_SIZE] * 2)
        for name, statistic in (
            ("a mean", abs(mean(_SAMPLES))),
            ("a shifted spread", 3 * sigma(_SAMPLES) + _v(0.1)),
            ("a plain value", _v(0.5)),
        ):
            with (
                self.subTest(name),
                self.assertRaisesRegex(
                    ValueError,
                    r"^ratio_3sigma: only a spread of Monte Carlo samples, a "
                    r"standard deviation's bound \(`sigma`, scaled or its "
                    r"absolute value\), may hold resistors' size "
                    r"\(holds=RESISTOR_SIZE\), not a mean",
                ),
            ):
                expect(statistic, "ratio_3sigma", holds=RESISTOR_SIZE)
        self.assertEqual(len(recording.measurements), 2)
        # A label alone holds nothing, so a mean may have any.
        self.assertTrue(expect(abs(mean(_SAMPLES)), "resistor_spread").at_most(_v(10)))
        self.assertEqual(recording.measurements[-1].holds, 0)

    def test_only_a_drop_may_hold_a_supplys_wiring(self) -> None:
        """A value of a voltage's dimension may say that it bounds a drop
        of a supply or ground (`holds=SUPPLY_WIRING`), a sanity check of
        its unit alone; one of another dimension is refused."""
        (condition,) = nominal.resolve(_sky130())
        recording = record("test_x", condition)
        self.assertTrue(
            expect(_v(0.05), "drop_budget", holds=SUPPLY_WIRING).at_most(_v(0.1))
        )
        self.assertEqual(recording.measurements[-1].holds, SUPPLY_WIRING)
        with self.assertRaisesRegex(
            ValueError,
            r"^drop_budget: only a drop of a supply or ground, in V, may hold a "
            r"supply's wiring \(holds=SUPPLY_WIRING\), not a value in A$",
        ):
            expect(_q(1e-3, "A"), "drop_budget", holds=SUPPLY_WIRING)
        self.assertEqual(len(recording.measurements), 1)

    def test_a_holding_limit_has_an_upper_bound(self) -> None:
        """Either kind is held by its limit's upper bound: `at_most`,
        `between` and the `within` helpers take it, a lower bound being the
        spec's own; `at_least`, which has none, is refused."""
        (condition,) = nominal.resolve(_sky130())
        recording = record("test_x", condition)
        spread = 3 * sigma(_SAMPLES)
        for holds, value in ((SUPPLY_WIRING, _v(0.05)), (RESISTOR_SIZE, spread)):
            with self.subTest(holds=holds):
                upper = 2 * spread.upper
                for method, bounds in (
                    ("at_most", (_v(upper),)),
                    ("between", (_v(0), _v(upper))),
                    ("within", (_v(0), _v(upper))),
                    ("within_relative", (_v(upper / 2), 1.0)),
                ):
                    limit = getattr(expect(value, "x", holds=holds), method)
                    self.assertTrue(limit(*bounds))
                    self.assertEqual(recording.measurements[-1].holds, holds)
                with self.assertRaisesRegex(
                    ValueError,
                    r"^x: a limit that holds [A-Z_]+ bounds it from above "
                    r"\(`at_most`, `between`, `within`\)",
                ):
                    expect(value, "x", holds=holds).at_least(_v(0))
        self.assertEqual(len(recording.measurements), 8)

    def test_a_holding_value_is_not_negative(self) -> None:
        """A spread scaled by a negative number, as normalised by a negative
        target, would pass any upper bound however large it is: refused by
        its sign, which scaling tracks (`Estimate.negated`), pointing to its
        size, which holds; two negations, and its absolute value, undo it.
        A drop below zero is refused only beyond the simulator's noise in a
        difference of two nodes, twice ngspice's vntol: a drop of zero that
        comes out at -1e-7 V holds."""
        (condition,) = nominal.resolve(_sky130())
        recording = record("test_x", condition)
        spread = 3 * sigma(_SAMPLES)
        self.assertFalse(spread.negated)
        for name, statistic in (
            ("negated", -sigma(_SAMPLES)),
            ("by a negative target", spread / -0.5),
            ("thrice", -(-(-spread))),
        ):
            self.assertTrue(statistic.spread and statistic.negated)
            with (
                self.subTest(name),
                self.assertRaisesRegex(
                    ValueError,
                    r"^ratio_3sigma: a spread that holds resistors' size "
                    r"\(holds=RESISTOR_SIZE\) isn't negated, .* take its size, "
                    r"abs\(\.\.\.\)$",
                ),
            ):
                expect(statistic, "ratio_3sigma", holds=RESISTOR_SIZE)
        for statistic in (abs(spread / -0.5), (spread / -0.5) * -2):
            self.assertFalse(statistic.negated)
            self.assertTrue(
                expect(statistic, "ratio_3sigma", holds=RESISTOR_SIZE).at_most(
                    _v(2 * statistic.upper)
                )
            )
        # The threshold, 2 uV, and either side of it.
        self.assertEqual(VNTOL, 1e-6)
        for drop in (0.0, -1e-7, -2e-6):
            with self.subTest(drop=drop):
                self.assertTrue(
                    expect(_v(drop), "drop_budget", holds=SUPPLY_WIRING).at_most(
                        _v(0.1)
                    )
                )
        for drop in (-2.1e-6, -0.05):
            with (
                self.subTest(drop=drop),
                self.assertRaisesRegex(
                    ValueError,
                    r"^drop_budget: a drop that holds a supply's wiring "
                    r"\(holds=SUPPLY_WIRING\) isn't negative, .* below zero by "
                    r"more than the simulator's noise, 2e-06 V: state it from "
                    r"the supply's side",
                ),
            ):
                expect(_v(drop), "drop_budget", holds=SUPPLY_WIRING)
        self.assertEqual(len(recording.measurements), 5)


class EveryTest(unittest.TestCase):
    def test_the_limit_picks_the_value_nearest_failing(self) -> None:
        """Of several values, every one of which an expectation holds to
        its limit, it records the one with the least margin: under
        `at_most` the largest, under `at_least` the smallest, under a range
        the nearest one of its ends, the first of those that tie; and which
        it is, and of how many."""
        (condition,) = nominal.resolve(_sky130())
        recording = record("test_x", condition)
        values = every([_q(x, "s") for x in (1.0, 3.0, 2.0, 3.0, 0.5)])
        self.assertTrue(expect(values, "most").at_most(_q(4.0, "s")))
        self.assertFalse(expect(values, "least").at_least(_q(1.0, "s")))
        # 3 is 0.2 below the range's top, 0.5 is 0.5 above its bottom.
        self.assertTrue(expect(values, "range").between(_q(0.0, "s"), _q(3.2, "s")))
        by_label = {m.label: m for m in recording.measurements}
        most, least = by_label["most"], by_label["least"]
        self.assertEqual((most.value, most.every.key, most.every.count), (3.0, "1", 5))
        self.assertAlmostEqual(most.margin, 1.0)
        self.assertAlmostEqual(most.relative_margin, 0.25)
        self.assertFalse(least.passed)
        self.assertEqual((least.value, least.every.key), (0.5, "4"))
        self.assertAlmostEqual(least.margin, -0.5)
        self.assertEqual(by_label["range"].every.key, "1")
        self.assertAlmostEqual(by_label["range"].margin, 0.2)
        self.assertEqual(reading.describe_value(most), "3 s (the worst of 5, at [1])")
        # One value names none.
        expect(_v(1.0), "plain").at_most(_v(2.0))
        self.assertFalse(recording.measurements[-1].HasField("every"))

    def test_values_are_named_by_their_keys_or_their_positions(self) -> None:
        """A mapping's keys name its values; other values' positions do,
        counted from `start` as `enumerate` counts."""
        (condition,) = nominal.resolve(_sky130())
        recording = record("test_x", condition)
        expect(every({"outa": _v(1.0), "outb": _v(2.0)}), "keyed").at_most(_v(3.0))
        expect(every([_v(2.0), _v(1.0)], start=1), "later").at_most(_v(3.0))
        expect(every(_v(x) for x in (1.0, 2.0)), "generated").at_most(_v(3.0))
        self.assertEqual(
            [m.every.key for m in recording.measurements], ["outb", "1", "1"]
        )
        with self.assertRaisesRegex(
            TypeError, "^every: a mapping's keys name its values"
        ):
            every({"outa": _v(1.0)}, start=1)
        with self.assertRaisesRegex(ValueError, "^every: no values"):
            every([])
        with self.assertRaisesRegex(TypeError, "^every: the values are all"):
            every([sigma(_SAMPLES), _v(1.0)])

    def test_a_value_that_isnt_a_number_is_the_one_recorded(self) -> None:
        """A value that isn't a number fails the check, as no margin can
        put it behind another, before an infinite one that fails too."""
        (condition,) = nominal.resolve(_sky130())
        recording = record("test_x", condition)
        for limit in ("at_most", "at_least"):
            with self.subTest(limit):
                values = every([_v(x) for x in (1.0, math.inf, -math.inf, math.nan)])
                self.assertFalse(getattr(expect(values, "nan"), limit)(_v(0.0)))
                measurement = recording.measurements[-1]
                self.assertEqual(measurement.every.key, "3")
                self.assertTrue(math.isnan(measurement.value))

    def test_statistics_are_held_by_their_bounds(self) -> None:
        """Statistics of Monte Carlo samples are each held by their bound
        towards the limit; samples that don't spread are refused only in
        the one recorded, as the CDAC's spread at its end codes is 0 by the
        line through them; and what a limit holds, on every one."""
        (condition,) = nominal.resolve(_sky130())
        recording = record("test_x", condition)
        narrow = Estimate(estimate=1.0, lower=0.9, upper=1.1, samples=100, unit="V")
        wide = Estimate(estimate=0.9, lower=0.5, upper=1.4, samples=10, unit="V")
        # The wide estimate is the smaller, but its upper bound the larger.
        self.assertFalse(expect(every([narrow, wide]), "spread").at_most(_v(1.2)))
        measurement = recording.measurements[-1]
        self.assertEqual(
            (measurement.every.key, measurement.value, measurement.sampled.estimate),
            ("1", 1.4, 0.9),
        )
        self.assertEqual(measurement.sampled.samples, 10)
        self.assertEqual(
            reading.describe_value(measurement),
            "1.4 V (the 95% bound of 10 samples' estimate 0.9 V; the worst of 2, "
            "at [1])",
        )
        # Under a range, each by its bound nearer an end: the wide one's
        # lower bound, 0.5, 0.1 above the bottom, is the nearest, and is
        # recorded rather than its estimate, 0.9.
        self.assertTrue(
            expect(every([narrow, wide]), "range").between(_v(0.4), _v(1.6))
        )
        measurement = recording.measurements[-1]
        self.assertEqual((measurement.every.key, measurement.value), ("1", 0.5))
        flat = 3 * sigma([_v(0.0)] * 20)
        codes = every([flat, 3 * sigma(_SAMPLES), flat])
        self.assertTrue(expect(codes, "inl_3sigma").at_most(_v(10.0)))
        self.assertEqual(recording.measurements[-1].every.key, "1")
        with self.assertRaisesRegex(
            ValueError, r"^inl_3sigma\[0\]: its 20 samples don't spread"
        ):
            expect(codes, "inl_3sigma").at_least(_v(0.0))
        spread = 3 * sigma(_SAMPLES)
        self.assertTrue(
            expect(
                every([spread, spread]), "ratio_3sigma", holds=RESISTOR_SIZE
            ).at_most(_v(10.0))
        )
        with self.assertRaisesRegex(
            ValueError, r"^ratio_3sigma\[1\]: only a spread of Monte Carlo"
        ):
            expect(
                every([spread, abs(mean(_SAMPLES))]),
                "ratio_3sigma",
                holds=RESISTOR_SIZE,
            )

    def test_a_functional_check_of_several_conditions(self) -> None:
        """`expect_true` holds every one of several conditions true and
        names the first that is false."""
        (condition,) = nominal.resolve(_sky130())
        recording = record("test_x", condition)
        self.assertTrue(expect_true(every([True, True]), "every"))
        # None is false: the first of all.
        self.assertEqual(recording.measurements[-1].every.key, "0")
        self.assertFalse(expect_true(every([True, False, False], start=1), "some"))
        measurement = recording.measurements[-1]
        self.assertEqual(
            (measurement.value, measurement.every.key, measurement.every.count),
            (0.0, "2", 3),
        )
        with self.assertRaisesRegex(
            TypeError, "^correct: a functional check takes conditions"
        ):
            expect_true(every([sigma(_SAMPLES)]), "correct")
        with self.assertRaisesRegex(
            TypeError, "^every: the values are all conditions, or none is$"
        ):
            every([True, _v(1)])


class OldFormsTest(unittest.TestCase):
    """What `expect` and the statistics refuse of the forms that came
    before quantities (proposals/done/units.md, step 3), each naming what
    to write instead."""

    _NUMBER = (
        r"the value is a quantity, not a number: make one in the unit that it "
        r'is in, as Quantity\(value=\.\.\., unit="V"\), a fraction\'s in "1"$'
    )

    def test_a_number(self) -> None:
        measurements = _recording()
        for number in (1.0, 0, np.float64(1.0)):
            with (
                self.subTest(number=number),
                self.assertRaisesRegex(TypeError, rf"^offset: {self._NUMBER}"),
            ):
                expect(number, "offset")  # ty: ignore[no-matching-overload]
        # `each` refuses it itself, before any expectation is made of it.
        with self.assertRaisesRegex(TypeError, rf"^each \[0\]: {self._NUMBER}"):
            each([1.0])  # ty: ignore[invalid-argument-type]
        with self.assertRaisesRegex(TypeError, rf"^every \[1\]: {self._NUMBER}"):
            every([_v(1), 2.0])  # ty: ignore[invalid-argument-type]
        self.assertEqual(list(measurements), [])

    def test_a_unit_beside_the_value(self) -> None:
        """A number's unit string, which nothing checked, as a quantity's
        unit stated twice."""
        for value in (_v(1), 1.0):
            with (
                self.subTest(value=value),
                self.assertRaisesRegex(
                    TypeError,
                    r"^offset: expect takes no unit, as its value is a quantity, "
                    r"which states its own: Quantity\(value=\.\.\., unit='mV'\)$",
                ),
            ):
                expect(value, "offset", "mV")  # ty: ignore[no-matching-overload]

    def test_a_message_that_isnt_a_quantity(self) -> None:
        """A unit message of units.proto, before quantities, as any other
        message: `units.proto` holds exact sizes alone."""
        with self.assertRaisesRegex(
            TypeError,
            r"^ratio: the value is a quantity \(ledare\.Quantity\), not a Ratio: "
            r'make one, as Quantity\(value=\.\.\., unit="V"\)$',
        ):
            ratio = units_pb2.Ratio(numerator=1, denominator=2)
            expect(ratio, "ratio")  # ty: ignore[no-matching-overload]
        with self.assertRaisesRegex(
            TypeError, r"^width: the value is a quantity \(ledare\.Quantity\), not a "
        ):
            expect(units.nm(1500), "width")  # ty: ignore[no-matching-overload]

    def test_a_limit_that_isnt_a_quantity(self) -> None:
        measurements = _recording()
        for limit, what in (
            (1.0, "a number"),
            (0, "a number"),
            (units.nm(1500), "a Length"),
        ):
            with (
                self.subTest(what),
                self.assertRaisesRegex(
                    TypeError,
                    rf"^offset: a limit is a quantity, not {what}: make one, as "
                    r"Quantity\(value=\.\.\., unit=\.\.\.\), in the unit that the "
                    r"spec states it in$",
                ),
            ):
                expect(_v(1), "offset").at_most(limit)  # ty: ignore[invalid-argument-type]
        self.assertEqual(list(measurements), [])

    def test_a_condition(self) -> None:
        """A condition is `expect_true`'s, not held to a limit."""
        for value, label in ((True, "x"), (every([True, False]), r"x\[0\]")):
            with (
                self.subTest(label),
                self.assertRaisesRegex(
                    TypeError,
                    rf"^{label}: a condition is checked by expect_true, not held "
                    r"to a limit$",
                ),
            ):
                expect(value, "x")  # ty: ignore[no-matching-overload]

    def test_a_statistic_of_numbers(self) -> None:
        for statistic in (sigma, mean):
            name = statistic.__name__
            with (
                self.subTest(name),
                self.assertRaisesRegex(
                    TypeError,
                    rf"^{name}: the samples are quantities, not a number: make "
                    r"each one in the unit that it is in, as "
                    r'Quantity\(value=\.\.\., unit="V"\)$',
                ),
            ):
                statistic([0.1, 0.2, 0.3])  # ty: ignore[invalid-argument-type]
        with self.assertRaisesRegex(
            TypeError, r"^gradient_sensitivities: the samples are quantities, not a"
        ):
            gradient_sensitivity([1.0] * 16)  # ty: ignore[invalid-argument-type]

    def test_an_estimate_of_a_number_states_its_unit(self) -> None:
        """A statistic divided by a quantity is a number, whose unit the
        spec states before `expect` holds it."""
        ratio = 3 * sigma(_SAMPLES) / _v(2)
        with self.assertRaisesRegex(
            TypeError,
            r"^ratio_3sigma: an estimate of a number, as a statistic divided by "
            r"a quantity is, has no unit: state it where the spec computes it, "
            r'\.stated\("1"\)$',
        ):
            expect(ratio, "ratio_3sigma")
        measurements = _recording()
        self.assertTrue(expect(ratio.stated("1"), "ratio_3sigma").at_most(_q(10, "1")))
        self.assertEqual(measurements[-1].unit, "1")


class EachTest(unittest.TestCase):
    def test_each_value_is_a_measurement_of_its_own(self) -> None:
        """Each value is held to its limit as a measurement of its own, its
        label naming it by its key; a limit is a quantity, the same for
        every key, or a mapping of one to each key."""
        (condition,) = nominal.resolve(_sky130())
        recording = record("test_x", condition)
        ratios = {"outa": 1.01, "outb": 0.9, "outc": 2.02}
        weights = {"outa": 1.0, "outb": 1.0, "outc": 2.0}
        self.assertFalse(
            expect(
                each({key: _q(r, "1") for key, r in ratios.items()}), "ratio_{}"
            ).within_relative({key: _q(w, "1") for key, w in weights.items()}, 0.05)
        )
        self.assertTrue(
            expect(
                each([_q(1.0, "A"), _q(2.0, "A")], start=3), "current_code{}"
            ).at_most(_q(2.0, "A"))
        )
        self.assertEqual(
            [(m.label, m.value, m.unit, m.passed) for m in recording.measurements],
            [
                ("ratio_outa", 1.01, "1", True),
                ("ratio_outb", 0.9, "1", False),
                ("ratio_outc", 2.02, "1", True),
                ("current_code3", 1.0, "A", True),
                ("current_code4", 2.0, "A", True),
            ],
        )
        outc = recording.measurements[2]
        self.assertAlmostEqual(outc.limit.between.low, 1.9)
        self.assertAlmostEqual(outc.limit.between.high, 2.1)
        self.assertFalse(outc.HasField("every"))
        # What the limit holds is every key's.
        self.assertTrue(
            expect(
                each({"vdd": _v(0.01), "vss": _v(0.02)}), "{}_drop", holds=SUPPLY_WIRING
            ).at_most(_v(0.05))
        )
        self.assertEqual(
            [(m.label, m.unit, m.holds) for m in recording.measurements[-2:]],
            [("vdd_drop", "V", SUPPLY_WIRING), ("vss_drop", "V", SUPPLY_WIRING)],
        )

    def test_a_value_may_be_several_or_a_statistic(self) -> None:
        """A key's value may be several (`every`), which its measurement
        holds to the limit every one of, or a statistic of samples, held by
        its bound."""
        (condition,) = nominal.resolve(_sky130())
        recording = record("test_x", condition)

        def lsb(*values: float) -> list[Quantity]:
            return [_q(value, "LSB") for value in values]

        spreads = each({"dnl": every(lsb(0.1, 0.3)), "inl": every(lsb(0.2, 0.1))})
        self.assertTrue(expect(spreads, "{}_3sigma").at_most(_q(0.5, "LSB")))
        self.assertTrue(
            expect(each([3 * sigma(_SAMPLES)]), "spread_{}").at_most(_v(10.0))
        )
        dnl, inl, spread = recording.measurements
        self.assertEqual(
            (dnl.label, dnl.value, dnl.every.key), ("dnl_3sigma", 0.3, "1")
        )
        self.assertEqual(
            (inl.label, inl.value, inl.every.key), ("inl_3sigma", 0.2, "0")
        )
        self.assertEqual((spread.label, spread.sampled.estimate), ("spread_0", 3.0))

    def test_a_key_whose_record_raises_keeps_those_before(self) -> None:
        """Each key's measurement is recorded in turn: where one's record
        raises, as of samples that spread by none, the keys' before it stay
        in the test's recording, as the runner of specs as data keeps them
        (ledare/spec/runner/report_tests.rs,
        `each_keeps_the_figures_recorded_before_one_whose_record_raises`)."""
        (condition,) = nominal.resolve(_sky130())
        recording = record("test_x", condition)
        with self.assertRaisesRegex(
            ValueError, r"^bad_offset: its 5 samples don't spread"
        ):
            expect(
                each({"good": _v(1.0), "bad": 0 * sigma(_SAMPLES)}), "{}_offset"
            ).at_most(_v(2.0))
        self.assertEqual(
            [(m.label, m.value, m.unit, m.passed) for m in recording.measurements],
            [("good_offset", 1.0, "V", True)],
        )

    def test_a_label_and_a_limit_name_every_key(self) -> None:
        (condition,) = nominal.resolve(_sky130())
        recording = record("test_x", condition)
        for label in ("ratio", "ratio_{}_{}"):
            with (
                self.subTest(label),
                self.assertRaisesRegex(
                    ValueError,
                    r"a label of several values' expectations \(`each`\) names "
                    r"each by its key in `\{\}`, once",
                ),
            ):
                expect(each({"outa": _v(1.0)}), label)
        with self.assertRaisesRegex(
            ValueError, r"^x_\{\}: two keys name one measurement"
        ):
            expect(each({1: _v(1.0), "1": _v(2.0)}), "x_{}")
        ratios = each({"outa": _v(1.0), "outb": _v(1.0)})
        for limit, keys in (
            ({"outa": _v(2.0)}, r"\['outa'\]"),
            (
                {"outa": _v(2.0), "outb": _v(2.0), "outc": _v(2.0)},
                r"\['outa', 'outb', 'outc'\]",
            ),
        ):
            with (
                self.subTest(keys),
                self.assertRaisesRegex(
                    ValueError,
                    rf"^ratio_\{{\}}: a limit's keys {keys} aren't the values' "
                    r"\['outa', 'outb'\]",
                ),
            ):
                expect(ratios, "ratio_{}").at_most(limit)
        # A key's limit that can't be made, an empty range, refuses them all
        # before any is recorded.
        with self.assertRaisesRegex(ValueError, r"^empty range \[0.5, 0.4\]"):
            expect(ratios, "ratio_{}").between(
                _v(0.5), {"outa": _v(2.0), "outb": _v(0.4)}
            )
        # So does one of another unit.
        with self.assertRaisesRegex(
            QuantityError, "^ratio_outb: a value in V is held to a limit in A"
        ):
            expect(ratios, "ratio_{}").at_most({"outa": _v(2.0), "outb": _q(1, "A")})
        self.assertEqual(list(recording.measurements), [])
        with self.assertRaisesRegex(
            TypeError, r"^each \[0\]: a functional check holds conditions every one"
        ):
            expect_true(each([True]), "ports")  # ty: ignore[invalid-argument-type]
        with self.assertRaisesRegex(ValueError, "^each: no values"):
            each([])


class QuantityExpectationTest(unittest.TestCase):
    """`expect` of quantities (proposals/done/units.md, "Expectations"): the
    value converted into its limit's unit, compared there and recorded in
    it; margins in that unit, and relative margins where it has a true
    zero."""

    def test_the_value_is_recorded_in_the_limits_unit(self) -> None:
        measurements = _recording()
        self.assertTrue(expect(_q(1.5e-3, "V"), "offset").at_most(_q(2, "mV")))
        # A gain measured in V/V, held to a requirement in dB.
        self.assertTrue(expect(_q(100, "V/V"), "dc_gain").at_least(_q(30, "dB")))
        offset, gain = measurements
        self.assertEqual((offset.unit, offset.limit.at_most), ("mV", 2.0))
        self.assertAlmostEqual(offset.value, 1.5)
        self.assertAlmostEqual(offset.margin, 0.5)
        self.assertAlmostEqual(offset.relative_margin, 0.25)
        # The requirement's 30 stays 30: the value is converted.
        self.assertEqual((gain.unit, gain.limit.at_least), ("dB", 30.0))
        self.assertAlmostEqual(gain.value, 40.0)
        self.assertAlmostEqual(gain.margin, 10.0)
        self.assertTrue(gain.no_relative_margin)
        self.assertEqual(reading.describe_value(gain), "40 dB")
        self.assertEqual(reading.describe_margin(gain), "+10 dB")
        self.assertEqual(reading.describe_margin(offset), "+25.0%")

    def test_margins_and_relative_margins_by_kind(self) -> None:
        """A margin is a difference in the limit's unit, in dB of a level
        and in K of degC; a relative margin is recorded where 0 in the
        limit's unit is no quantity: V, uA, %, LSB, not dB, dBm or degC."""
        measurements = _recording()
        cases = [
            ("V", _q(1.1, "V"), "at_least", (_q(1.0, "V"),), 1.1, 0.1, 0.1),
            ("uA", _q(5e-6, "A"), "at_most", (_q(10, "uA"),), 5.0, 5.0, 0.5),
            ("%", _q(0.004, "1"), "at_most", (_q(1, "%"),), 0.4, 0.6, 0.6),
            (
                "LSB",
                _q(0.3, "LSB"),
                "within",
                (_q(0, "LSB"), _q(0.5, "LSB")),
                0.3,
                0.2,
                0.4,
            ),
            ("dB", _q(1000, "V/V"), "at_least", (_q(50, "dB"),), 60.0, 10.0, None),
            (
                "dBm",
                _q(2e-3, "W"),
                "at_most",
                (_q(10, "dBm"),),
                10 * math.log10(2),
                10 - 10 * math.log10(2),
                None,
            ),
            ("degC", _q(85, "degC"), "at_most", (_q(125, "degC"),), 85.0, 40.0, None),
        ]
        for kind, value, method, limit, recorded, margin, relative in cases:
            with self.subTest(kind):
                self.assertTrue(getattr(expect(value, kind), method)(*limit))
                measurement = measurements[-1]
                self.assertEqual(measurement.unit, limit[0].unit)
                self.assertAlmostEqual(measurement.value, recorded)
                self.assertAlmostEqual(measurement.margin, margin)
                if relative is None:
                    self.assertTrue(measurement.no_relative_margin)
                    self.assertIsNone(reports.relative_margin(measurement))
                else:
                    self.assertFalse(measurement.no_relative_margin)
                    self.assertAlmostEqual(measurement.relative_margin, relative)
        degc = measurements[-1]
        self.assertEqual(reading.describe_margin(degc), "+40 K")

    def test_a_measurement_that_records_no_relative_margin_says_so(self) -> None:
        """A quantity whose limit's unit has no true zero is marked as
        recording no relative margin, and printed by its margin, its
        margin of 0 too; a functional check's relative margin is never
        inferred from a missing field, and one of 0 isn't written, as it
        wasn't."""
        measurements = _recording()
        self.assertTrue(expect_true(True, "numbers"))
        self.assertTrue(expect(_q(1, "V"), "volts").at_least(_q(1, "V")))
        # 2 V in [0, +inf] V: a margin of 2 V, relative to the range's
        # finite end, 0, as at_least(0) is: 2.
        self.assertTrue(expect(_v(2.0), "open_range").between(_v(0.0), _v(math.inf)))
        self.assertTrue(expect(_q(100, "V/V"), "gain").at_least(_q(40, "dB")))
        numbers, volts, open_range, gain = measurements
        self.assertEqual(reports.relative_margin(open_range), 2.0)
        for recorded in (numbers, volts):
            with self.subTest(recorded.label):
                self.assertFalse(recorded.no_relative_margin)
                self.assertNotIn(
                    "relative_margin", text_format.MessageToString(recorded)
                )
                self.assertEqual(reports.relative_margin(recorded), 0.0)
                self.assertEqual(reading.describe_margin(recorded), "+0.0%")
        self.assertEqual(open_range.margin, 2.0)
        self.assertTrue(gain.no_relative_margin)
        self.assertEqual(gain.margin, 0.0)
        self.assertIsNone(reports.relative_margin(gain))
        self.assertEqual(reading.describe_margin(gain), "+0 dB")
        self.assertIn("no_relative_margin: true", text_format.MessageToString(gain))

    def test_a_value_at_an_infinite_bound_has_a_margin_of_zero(self) -> None:
        """A gain of 0 is -inf dB, at an inclusive bound of -inf dB: it
        passes with a margin of 0, where -inf less -inf would be NaN."""
        measurements = _recording()
        self.assertTrue(expect(_q(0, "V/V"), "gain").at_least(_q(-math.inf, "dB")))
        self.assertTrue(expect(_q(math.inf, "s"), "inf").at_most(_q(math.inf, "s")))
        self.assertTrue(
            expect(_q(0, "V/V"), "range").between(_q(-math.inf, "dB"), _q(0, "dB"))
        )
        for recorded in measurements:
            with self.subTest(recorded.label):
                self.assertEqual(recorded.margin, 0.0)
                self.assertTrue(recorded.passed)

    def test_a_sampled_range_checks_the_bound_that_its_margin_scores(self) -> None:
        """Of a statistic held to a range, the bound nearer failing is the
        one that its margins score so, with an infinite end: a mean whose
        upper bound is at +inf W, the range's open end, and whose lower
        bound is below the range, fails by its lower bound, where a
        difference of the ends, inf - inf, would pick the upper and pass."""
        levels = Estimate(
            estimate=3025.0, lower=2900.0, upper=3300.0, samples=2, unit="dBm"
        )
        measurements = _recording()
        self.assertFalse(
            expect(levels, "power").between(_q(1e290, "W"), _q(math.inf, "W"))
        )
        (measurement,) = measurements
        self.assertLess(measurement.margin, 0)
        self.assertAlmostEqual(measurement.value / 1e287, 1.0)
        # Of finite ends, the bound whose end is nearer.
        self.assertTrue(
            expect(Estimate(1.0, 0.8, 1.3, 10, unit="V"), "range").between(
                _v(0.5), _v(1.5)
            )
        )
        self.assertEqual(measurements[-1].value, 1.3)

    def test_an_open_range_is_relative_to_its_finite_end(self) -> None:
        """A range with one infinite end is relative to its finite end, as
        the one-sided limit is, so a passing 1 uA in [0, +inf] uA has a
        relative margin of 1 and a failing -0.1 uA of -0.1; and a failing
        measurement ranks worse than a passing one, however their figures
        tie."""
        report = spec_report_pb2.SpecReport()
        for condition, current in zip(
            corners("tt", "ss").resolve(_sky130()), (1, -0.1)
        ):
            recording = record("test_bias", condition)
            expect(_q(current, "uA"), "current").between(
                _q(0, "uA"), _q(math.inf, "uA")
            )
            report.measurements.extend(recording.measurements)
        passing, failing = report.measurements
        self.assertEqual(
            (passing.relative_margin, failing.relative_margin), (1.0, -0.1)
        )
        reports.summarize(report)
        (summary,) = report.expectations
        self.assertEqual((summary.failures, summary.worst.value), (1, -0.1))
        # Figures that tie, a passing +0 and a failing -0, as of old records.
        tied = spec_report_pb2.SpecReport()
        tied.measurements.add(test="t", label="x", relative_margin=0.0, passed=True)
        tied.measurements.add(test="t", label="x", relative_margin=-0.0, passed=False)
        reports.summarize(tied)
        self.assertFalse(tied.expectations[0].worst.passed)

    def test_a_margin_keeps_its_signed_zero(self) -> None:
        """A margin is the subtraction, a signed zero as it gives it, so
        that a report keeps its bytes; only the same infinity at both is
        0."""
        measurements = _recording()
        self.assertTrue(expect(_v(-0.0), "zero").at_least(_v(0.0)))
        (zero,) = measurements
        self.assertEqual(math.copysign(1.0, zero.margin), -1.0)
        self.assertIn("margin: -0", text_format.MessageToString(zero))

    def test_a_statistic_converts_the_bound_that_its_limit_checks(self) -> None:
        """The mean of 1 and 100 V/V is at most 363 V/V at 95 %, so at most
        60 dB, though its lower bound, -262 V/V, has no level; a limit that
        checks that bound raises."""
        gains = [_q(1, "V/V"), _q(100, "V/V")]
        centre = mean(gains)
        self.assertLess(centre.lower, 0)
        measurements = _recording()
        self.assertTrue(expect(centre, "gain_mean").at_most(_q(60, "dB")))
        (measurement,) = measurements
        self.assertAlmostEqual(measurement.value, 20 * math.log10(centre.upper))
        with self.assertRaisesRegex(QuantityError, "^gain_mean: .* has no level"):
            expect(centre, "gain_mean").at_least(_q(0, "dB"))
        with self.assertRaisesRegex(QuantityError, "^gain_mean: .* has no level"):
            expect(centre, "gain_mean").between(_q(0, "dB"), _q(60, "dB"))
        self.assertEqual(len(measurements), 1)

    def test_refusals(self) -> None:
        measurements = _recording()
        with self.assertRaisesRegex(
            QuantityError,
            r"^offset: a value in A is held to a limit in V, of another dimension$",
        ):
            expect(_q(1, "A"), "offset").at_most(_q(1, "V"))
        with self.assertRaisesRegex(
            QuantityError, r"^dc_gain: -1 V/V has no level in dB"
        ):
            expect(_q(-1, "V/V"), "dc_gain").at_least(_q(30, "dB"))
        # A number, a unit beside the value and a message that isn't a
        # quantity are OldFormsTest's.
        with self.assertRaisesRegex(
            QuantityError, r"^offset: a quantity without its unit$"
        ):
            expect(Quantity(value=1), "offset")
        with self.assertRaisesRegex(
            QuantityError, r"^offset: its limit is a quantity without its value$"
        ):
            expect(_q(1, "V"), "offset").at_most(Quantity(unit="V"))
        # A range's bounds are in one unit.
        with self.assertRaisesRegex(
            ValueError, r"^swing: a range's bounds are in one unit, not in mV and V$"
        ):
            expect(_q(0.5, "V"), "swing").between(_q(100, "mV"), _q(1, "V"))
        # A relative tolerance about a level or degC means nothing.
        for target, difference in ((_q(40, "dB"), "dB"), (_q(27, "degC"), "K")):
            with (
                self.subTest(target.unit),
                self.assertRaisesRegex(
                    ValueError,
                    rf"^x: a tolerance relative to a target in {target.unit} means "
                    rf"nothing, .* state it in {difference}, within",
                ),
            ):
                expect(target, "x").within_relative(target, 0.05)
        # A tolerance is in the unit of its target's differences.
        for target, tolerance, difference in (
            (_q(27, "degC"), _q(5, "degC"), "K"),
            (_q(40, "dB"), _q(1, "V/V"), "dB"),
            (_q(1, "V"), _q(10, "mV"), "V"),
        ):
            with (
                self.subTest(tolerance.unit),
                self.assertRaisesRegex(
                    ValueError,
                    rf"^x: a tolerance about a target in {target.unit} is in "
                    rf"{difference}, the unit of its differences, not in "
                    rf"{re.escape(tolerance.unit)}$",
                ),
            ):
                expect(target, "x").within(target, tolerance)
        self.assertEqual(list(measurements), [])

    def test_within_takes_a_tolerance_in_its_targets_differences(self) -> None:
        measurements = _recording()
        self.assertTrue(
            expect(_q(28, "degC"), "temperature").within(_q(25, "degC"), _q(5, "K"))
        )
        self.assertTrue(
            expect(_q(101, "V/V"), "gain").within(_q(40, "dB"), _q(1, "dB"))
        )
        self.assertTrue(
            expect(_q(1.04, "V"), "level").within_relative(_q(1, "V"), 0.05)
        )
        temperature, gain, level = measurements
        self.assertEqual(
            (
                temperature.unit,
                temperature.limit.between.low,
                temperature.limit.between.high,
            ),
            ("degC", 20.0, 30.0),
        )
        self.assertAlmostEqual(temperature.margin, 2.0)
        self.assertTrue(temperature.no_relative_margin)
        self.assertEqual(
            (gain.unit, gain.limit.between.low, gain.limit.between.high),
            ("dB", 39.0, 41.0),
        )
        self.assertAlmostEqual(gain.value, 20 * math.log10(101))
        self.assertAlmostEqual(gain.margin, 41 - 20 * math.log10(101))
        self.assertAlmostEqual(level.relative_margin, 0.2)

    def test_what_a_limit_holds_reads_the_quantitys_unit(self) -> None:
        measurements = _recording()
        self.assertTrue(
            expect(_q(50, "mV"), "drop_budget", holds=SUPPLY_WIRING).at_most(
                _q(0.1, "V")
            )
        )
        self.assertEqual(
            (measurements[-1].unit, measurements[-1].value, measurements[-1].holds),
            ("V", 0.05, SUPPLY_WIRING),
        )
        with self.assertRaisesRegex(
            ValueError, r"^drop_budget: only a drop .* not a value in mA$"
        ):
            expect(_q(1, "mA"), "drop_budget", holds=SUPPLY_WIRING)
        with self.assertRaisesRegex(
            ValueError, r"^drop_budget: a drop that holds a supply's wiring"
        ):
            expect(_q(-5, "mV"), "drop_budget", holds=SUPPLY_WIRING)
        spread = 3 * sigma([_q(x, "mV") for x in _NUMBERS])
        self.assertTrue(
            expect(spread, "ratio_3sigma", holds=RESISTOR_SIZE).at_most(_q(10, "mV"))
        )
        with self.assertRaisesRegex(ValueError, r"^ratio_3sigma: only a spread"):
            expect(_q(1, "V"), "ratio_3sigma", holds=RESISTOR_SIZE)


class QuantityWorstTest(unittest.TestCase):
    """The worst of a label's measurements is picked by relative margin,
    or by margin where one records none, in a report and as shards merge,
    a margin that isn't a number first."""

    @staticmethod
    def _report(
        *figures: tuple[str, float, float | None],
    ) -> spec_report_pb2.SpecReport:
        """A shard's report of measurements of a gain in dB, each at its
        corner with its margin and relative margin, or with none, marked."""
        report = spec_report_pb2.SpecReport(block="b", pdk="sky130A")
        for corner, margin, relative in figures:
            measurement = report.measurements.add(
                test="test_gain",
                label="gain",
                unit="dB",
                value=40 + margin,
                margin=margin,
                passed=margin >= 0,
            )
            measurement.condition.corner = corner
            measurement.limit.at_least = 40
            # Quantities all, as a label's measurements are, some recording
            # no relative margin, as these fixtures mix them.
            measurement.quantity = True
            if relative is None:
                measurement.no_relative_margin = True
            else:
                measurement.relative_margin = relative
        reports.summarize(report)
        return report

    def test_by_margin_where_there_is_no_relative_margin(self) -> None:
        report = self._report(("ss", 3.0, None), ("tt", 1.0, None), ("ff", 2.0, None))
        self.assertEqual(report.expectations[0].worst.condition.corner, "tt")
        # By relative margin where each has one, though their margins rank
        # them otherwise.
        relative = self._report(("ss", 3.0, 0.1), ("tt", 1.0, 0.5), ("ff", 2.0, 0.2))
        self.assertEqual(relative.expectations[0].worst.condition.corner, "ss")
        # By margin where any has none.
        mixed = self._report(("ss", 3.0, 0.1), ("tt", 1.0, None))
        self.assertEqual(mixed.expectations[0].worst.condition.corner, "tt")
        # A margin that isn't a number before any, -inf too, in either order.
        for figures in (
            (("ss", -math.inf, None), ("tt", math.nan, None)),
            (("tt", math.nan, None), ("ss", -math.inf, None)),
        ):
            with self.subTest(figures[0][0]):
                nan = self._report(*figures)
                self.assertEqual(nan.expectations[0].worst.condition.corner, "tt")

    def test_merging_shards_is_summarizing_their_measurements(self) -> None:
        """A merge's summaries are those of all its shards' measurements:
        one shard's measurements that record relative margins, ranked by
        them alone, and another's, which records none, are ranked by margin
        together, so the 1 dB of the first shard is the worst, not the 3 dB
        that their shards' worsts would give."""
        legacy = self._report(("ss", 10.0, 0.1), ("tt", 1.0, 0.5))
        self.assertEqual(legacy.expectations[0].worst.margin, 10.0)
        quantity = self._report(("ff", 3.0, None))
        raw = spec_report_pb2.SpecReport(block="b", pdk="sky130A")
        raw.measurements.extend([*legacy.measurements, *quantity.measurements])
        reports.summarize(raw)
        for order, shards in (
            ("legacy first", [legacy, quantity]),
            ("quantity first", [quantity, legacy]),
        ):
            with self.subTest(order):
                (merged,) = reading.merge(shards)
                (summary,) = merged.expectations
                self.assertEqual(summary.worst.margin, 1.0)
                self.assertEqual(summary, raw.expectations[0])
        tt = self._report(("tt", 1.0, None))
        ss = self._report(("ss", 3.0, None))
        for order, shards in (("tt first", [tt, ss]), ("ss first", [ss, tt])):
            with self.subTest(order):
                (merged,) = reading.merge(shards)
                (summary,) = merged.expectations
                self.assertEqual(summary.worst.condition.corner, "tt")
                self.assertEqual(summary.evaluations, 2)
        for shards in (
            [
                self._report(("ss", -math.inf, None)),
                self._report(("tt", math.nan, None)),
            ],
            [
                self._report(("tt", math.nan, None)),
                self._report(("ss", -math.inf, None)),
            ],
        ):
            (merged,) = reading.merge(shards)
            self.assertTrue(math.isnan(merged.expectations[0].worst.margin))

        # Summaries without their measurements, as a table's fixture's: by
        # the same order, in either.
        def alone(
            *figures: tuple[str, float, float | None],
        ) -> spec_report_pb2.SpecReport:
            report = self._report(*figures)
            del report.measurements[:]
            return report

        for order in (
            (("ss", 3.0, None), ("tt", 1.0, None)),
            (("tt", 1.0, None), ("ss", 3.0, None)),
        ):
            with self.subTest(order[0][0]):
                (merged,) = reading.merge([alone(order[0]), alone(order[1])])
                self.assertEqual(merged.expectations[0].worst.condition.corner, "tt")
        printed = io.StringIO()
        with contextlib.redirect_stdout(printed):
            reading.print_summary(self._report(("ss", 3.0, None), ("tt", 1.0, None)))
        self.assertIn(
            "PASS test_gain/gain: worst 41 dB (>= 40, margin +1 dB) over 2 conditions",
            printed.getvalue(),
        )

    def test_a_merge_keeps_every_shards_counts(self) -> None:
        """A shard that holds its measurements, merged with one of its
        summary alone, keeps the second's failure and evaluations; summaries
        ranked alike merge exactly in any order; summaries ranked by
        relative margin and by margin can't give the worst of all, and
        raise, in any order."""
        passing = self._report(("ss", 1.0, 0.1))
        failing = self._report(("ff", -2.0, -0.2))
        del failing.measurements[:]
        for shards in ([passing, failing], [failing, passing]):
            (merged,) = reading.merge(shards)
            (summary,) = merged.expectations
            self.assertEqual(
                (summary.passed, summary.evaluations, summary.failures),
                (False, 2, 1),
            )
            self.assertEqual(summary.worst.condition.corner, "ff")
            # Merged again, as the datasheet merges what it is given: the
            # one measurement is fewer than the summary's two evaluations,
            # so the summary stands.
            (again,) = reading.merge([merged])
            self.assertEqual(
                (again.expectations[0].evaluations, again.expectations[0].failures),
                (2, 1),
            )
        alone = []
        for figures in (("aa", 3.0, None), ("bb", 1.0, 0.5), ("cc", 10.0, 0.1)):
            report = self._report(figures)
            del report.measurements[:]
            alone.append(report)
        for shards in (alone, alone[::-1]):
            with self.assertRaisesRegex(
                ValueError, r"^test_gain/gain: its shards' summaries can't be merged"
            ):
                reading.merge(shards)
        (merged,) = reading.merge(alone[1:])
        self.assertEqual(merged.expectations[0].worst.condition.corner, "cc")
        (merged,) = reading.merge(alone[:0:-1])
        self.assertEqual(merged.expectations[0].worst.condition.corner, "cc")

    def test_a_label_is_in_one_unit_at_every_condition(self) -> None:
        """Two conditions that record one label in two units, in a report or
        in shards of their own, leave it no summary but its test's error,
        once, through every summary and merge, so that the spec test and the
        tables show the error, not a pass."""
        problem = (
            "test_offset/offset is recorded in mV and in V: a label's measurements "
            "are in one unit at every condition, its limit's"
        )
        shards = []
        for condition in corners("ss", "ff").resolve(_sky130()):
            recording = record("test_offset", condition)
            limit = _q(2, "mV") if condition.corner == "ss" else _q(0.002, "V")
            expect(_q(1e-3, "V"), "offset").at_most(limit)
            shard = spec_report_pb2.SpecReport(block="b", pdk="sky130A")
            shard.measurements.extend(recording.measurements)
            reports.summarize(shard)
            self.assertEqual(len(shard.expectations), 1)
            shards.append(shard)
        whole = spec_report_pb2.SpecReport(block="b", pdk="sky130A")
        for shard in shards:
            whole.measurements.extend(shard.measurements)
        reports.summarize(whole)
        for name, merging in (("shards", shards), ("a report", [whole])):
            with self.subTest(name):
                (merged,) = reading.merge(merging)
                self.assertEqual(list(merged.expectations), [])
                self.assertEqual(
                    [(e.test, e.message) for e in merged.errors],
                    [("test_offset", problem)],
                )
                # Merged again, and summarized, as the spec test does: once.
                (again,) = reading.merge([merged])
                reports.summarize(again)
                self.assertEqual(len(again.errors), 1)
                self.assertEqual(
                    reading.problems(again, {}), [f"test_offset: {problem}"]
                )
        # The legacy unit "no unit" isn't "", and a label is all quantities
        # or none.
        raw = spec_report_pb2.SpecReport()
        raw.measurements.add(test="t", label="x", unit="")
        raw.measurements.add(test="t", label="x", unit="no unit")
        raw.measurements.add(test="t", label="y", unit="V")
        raw.measurements.add(test="t", label="y", unit="V", quantity=True)
        self.assertEqual(
            reports.unit_problems(raw),
            {
                ("t", "x"): "t/x is recorded in no unit and in no unit: a label's "
                "measurements are in one unit at every condition, its limit's",
                ("t", "y"): "t/y is recorded as a quantity at some conditions and "
                "as a number at others: a label's measurements are all quantities "
                "or none",
            },
        )

    def test_a_run_in_process_refuses_a_label_in_two_units(self) -> None:
        report = runner.run_spec(
            _TwoUnitsSpec,
            _empty_block(),
            _sky130(),
            NoParameters(),
            spec_report_pb2.SpecReport(),
            estimated=(),
            stressed=(),
        )
        self.assertEqual(list(report.expectations), [])
        (error,) = report.errors
        self.assertEqual(error.test, "test_offset")
        self.assertIn("is recorded in mV and in V", error.message)


class _TwoUnitsSpec(
    Spec[NoParameters, NoRequirements],
    no_operating_point="a fixture of specs, which simulates nothing",
    no_activity="a fixture of specs, which simulates nothing",
):
    """A label recorded in mV at one corner and in V at another."""

    @spec(corners("ss", "ff"))
    def test_offset(self, condition: Condition) -> None:
        limit = _q(2, "mV") if condition.corner == "ss" else _q(0.002, "V")
        expect(_q(1e-3, "V"), "offset").at_most(limit)


# Gains of 50 samples, about 100 V/V, whose levels are about 40 dB.
_GAINS = [_q(100 * (1 + 0.01 * ((k % 5) - 2)), "V/V") for k in range(50)]


class QuantityStatisticsTest(unittest.TestCase):
    """A statistic of quantities is of their values in one unit, the
    normative unit unless the spec names another, and keeps its unit as it
    scales, shifts and takes its absolute value."""

    def test_samples_are_in_their_normative_unit(self) -> None:
        offsets = [_q(x, "mV") for x in _NUMBERS[:3]] + [
            _q(x / 1e3, "V") for x in _NUMBERS[3:]
        ]
        spread = sigma(offsets)
        self.assertEqual((spread.unit, spread.difference), ("V", True))
        self.assertAlmostEqual(spread.estimate, 1e-3)
        centre = mean(offsets)
        self.assertEqual((centre.unit, centre.difference), ("V", False))
        self.assertAlmostEqual(centre.estimate, 0.1e-3)
        # Or in the unit that the spec names.
        self.assertAlmostEqual(sigma(offsets, unit="uV").estimate, 1e3)
        self.assertEqual(sigma(offsets, unit="uV").unit, "uV")
        measurements = _recording()
        self.assertTrue(expect(3 * spread, "offset_3sigma").at_most(_q(10, "mV")))
        (measurement,) = measurements
        self.assertEqual(measurement.unit, "mV")
        self.assertAlmostEqual(measurement.sampled.estimate, 3.0)
        self.assertAlmostEqual(measurement.value, 3 * spread.upper * 1e3)

    def test_a_mean_of_levels_isnt_the_level_of_their_mean(self) -> None:
        linear = mean(_GAINS)
        levels = mean(_GAINS, unit="dB")
        self.assertEqual((linear.unit, levels.unit), ("V/V", "dB"))
        self.assertAlmostEqual(linear.estimate, 100.0)
        self.assertLess(levels.estimate, 20 * math.log10(linear.estimate))
        # The spread of gains in dB is the spread of their levels, a
        # difference in dB, held to a limit in dB alone.
        spread = sigma(_GAINS, unit="dB")
        self.assertEqual((spread.unit, spread.difference), ("dB", True))
        measurements = _recording()
        self.assertTrue(expect(3 * spread, "gain_3sigma").at_most(_q(1, "dB")))
        self.assertTrue(measurements[-1].no_relative_margin)
        with self.assertRaisesRegex(
            QuantityError,
            r"^gain_3sigma: a difference of levels, in dB, .* not in V/V, which "
            r"would read it as a level$",
        ):
            expect(3 * spread, "gain_3sigma").at_most(_q(1.2, "V/V"))
        # A mean of levels may be held in V/V, as a level converts.
        self.assertTrue(expect(levels, "gain_mean").at_least(_q(90, "V/V")))
        self.assertEqual(measurements[-1].unit, "V/V")
        # Samples in dB alone establish no normative unit: the spec names
        # one. Those that establish one do, whatever their order.
        with self.assertRaisesRegex(
            QuantityError, r"^sigma: samples in dB establish no normative unit; "
        ):
            sigma([_q(40, "dB"), _q(41, "dB")])
        for samples in (
            [_q(100, "V/V"), _q(40, "dB"), _q(10, "V/V")],
            [_q(40, "dB"), _q(100, "V/V"), _q(10, "V/V")],
        ):
            with self.subTest(samples[0].unit):
                self.assertEqual(mean(samples).unit, "V/V")
                self.assertAlmostEqual(mean(samples).estimate, 70.0)
        with self.assertRaisesRegex(
            QuantityError, r"^mean: samples in V, A disagree on their normative unit"
        ):
            mean([_q(1, "V"), _q(1, "A")])

    def test_an_estimate_of_a_number_states_its_unit_before_dividing(self) -> None:
        """An estimate of a number, as a statistic divided by a quantity
        is, has no unit to convert, so it divides by a quantity only once
        the spec states its unit: a 3-sigma offset of 0.0015 V over 1 mV is
        1.5, not 0.0015; then a divisor in dB, a level, is refused as it is
        of any estimate."""
        offset = Estimate(estimate=0.0015, lower=0.001, upper=0.002, samples=50)
        with self.assertRaisesRegex(
            TypeError, r"^an estimate of a number divides by a number: .*\.stated"
        ):
            offset / _q(1, "mV")
        self.assertAlmostEqual((offset.stated("V") / _q(1, "mV")).estimate, 1.5)
        gain = Estimate(estimate=100, lower=90, upper=110, samples=50)
        with self.assertRaisesRegex(ValueError, "has no ratio to a quantity in dB"):
            gain.stated("V/V") / _q(40, "dB")

    def test_a_spread_stated_in_a_unit_is_a_difference_of_it(self) -> None:
        """A spread of a number, as a spread divided by a quantity is,
        stated in dB is a difference of levels, held to a limit in dB
        alone, never converted as a level; one stated in degC or dBm is
        refused, as its differences are in K or dB."""
        spread = 3 * sigma(_SAMPLES) / _v(1)
        self.assertEqual((spread.unit, spread.spread), ("", True))
        stated = spread.stated("dB")
        self.assertEqual((stated.unit, stated.difference), ("dB", True))
        measurements = _recording()
        self.assertTrue(expect(stated, "gain_3sigma").at_most(_q(10, "dB")))
        with self.assertRaisesRegex(QuantityError, "would read it as a level$"):
            expect(stated, "gain_3sigma").at_most(_q(1.2, "V/V"))
        self.assertEqual(len(measurements), 1)
        for unit, difference in (("degC", "K"), ("dBm", "dB")):
            with (
                self.subTest(unit),
                self.assertRaisesRegex(
                    ValueError,
                    rf"^a spread is a difference, whose unit is {difference}",
                ),
            ):
                spread.stated(unit)
        self.assertFalse((mean(_SAMPLES) / _v(1)).stated("dB").difference)

    def test_a_difference_shifts_and_divides_by_a_difference(self) -> None:
        """A spread of levels, a difference in dB, shifts by a difference in
        dB alone and divides by one, never by a gain in V/V, which as a
        level would be 40 dB; a mean of levels less a gain is a
        difference."""
        spread = sigma(_GAINS, unit="dB")
        for name, operation in (
            ("plus a gain", lambda: spread + _q(100, "V/V")),
            ("less a gain", lambda: spread - _q(100, "V/V")),
        ):
            with (
                self.subTest(name),
                self.assertRaisesRegex(
                    ValueError,
                    r"^an estimate in dB, a difference, shifts by a difference of "
                    r"its unit, in dB, not",
                ),
            ):
                operation()
        for divisor in (_q(100, "V/V"), _q(10, "dBm")):
            with (
                self.subTest(divisor.unit),
                self.assertRaisesRegex(
                    ValueError,
                    r"^an estimate that is a difference, in dB, divides by a "
                    rf"difference of its unit, not by a value in {divisor.unit}$",
                ),
            ):
                spread / divisor
        self.assertEqual((spread + _q(1, "dB")).unit, "dB")
        self.assertAlmostEqual((spread / _q(2, "dB")).estimate, spread.estimate / 2)
        levels = mean(_GAINS, unit="dB")
        drop = levels - _q(100, "V/V")
        self.assertEqual((drop.unit, drop.difference), ("dB", True))
        self.assertAlmostEqual(drop.estimate, levels.estimate - 40)
        with self.assertRaisesRegex(ValueError, "not by a value in V/V"):
            levels + _q(100, "V/V")
        with self.assertRaisesRegex(ValueError, "has no ratio to a quantity in dB"):
            levels / _q(40, "dB")
        # A level less a value of its level is a difference, which shifts by
        # differences alone; a level takes no scale nor absolute value.
        tilt = mean([_q(40, "dB"), _q(41, "dB")], unit="dB") - _q(40, "dB")
        self.assertEqual((tilt.unit, tilt.difference), ("dB", True))
        self.assertAlmostEqual(tilt.estimate, 0.5)
        self.assertEqual((2 * tilt).unit, "dB")
        with self.assertRaisesRegex(ValueError, "not by a value in V/V$"):
            tilt + _q(100, "V/V")
        for name, operation in (
            ("scale", lambda: 2 * mean([_q(40, "dB"), _q(41, "dB")], unit="dB")),
            (
                "absolute value",
                lambda: abs(mean([_q(40, "dB"), _q(41, "dB")], unit="dB")),
            ),
        ):
            with (
                self.subTest(name),
                self.assertRaisesRegex(
                    ValueError, rf"^an estimate in dB, a level, takes no {name}"
                ),
            ):
                operation()
        # A spread in a linear unit divides by a linear quantity.
        self.assertAlmostEqual(
            (sigma([_q(x, "mV") for x in _NUMBERS]) / _q(1, "mV")).estimate, 1.0
        )

    def test_temperatures_spread_in_kelvin(self) -> None:
        temperatures = [_q(25 + x, "degC") for x in _NUMBERS]
        self.assertEqual(sigma(temperatures).unit, "K")
        centre = mean(temperatures)
        self.assertEqual(centre.unit, "degC")
        for name, operation in (
            ("scale", lambda: 3 * centre),
            ("absolute value", lambda: abs(centre)),
        ):
            with (
                self.subTest(name),
                self.assertRaisesRegex(
                    ValueError, rf"an estimate in degC, .* takes no {name}"
                ),
            ):
                operation()
        # Less a temperature, a difference, in K; shifted by one, in degC.
        drift = abs(centre - _q(25, "degC"))
        self.assertEqual((drift.unit, drift.difference), ("K", True))
        self.assertAlmostEqual(drift.estimate, 0.1)
        self.assertEqual((centre + _q(1, "K")).unit, "degC")
        with self.assertRaisesRegex(
            ValueError,
            r"shifts by a difference of its unit, in K, .* not by a value in degC$",
        ):
            centre + _q(1, "degC")
        measurements = _recording()
        self.assertTrue(expect(drift, "drift").at_most(_q(5, "K")))
        self.assertEqual(measurements[-1].unit, "K")
        with self.assertRaisesRegex(QuantityError, "of another dimension"):
            expect(drift, "drift").at_most(_q(5, "degC"))

    def test_an_estimate_keeps_its_unit(self) -> None:
        offsets = [_q(x, "mV") for x in _NUMBERS]
        spread = sigma(offsets)
        self.assertEqual((3 * spread).unit, "V")
        self.assertEqual((spread / 2).unit, "V")
        self.assertEqual(abs(mean(offsets)).unit, "V")
        shifted = mean(offsets) + _q(1, "mV")
        self.assertEqual(shifted.unit, "V")
        self.assertAlmostEqual(shifted.estimate, 1.1e-3)
        self.assertFalse(shifted.spread)
        self.assertEqual((mean(offsets) - _q(1, "mV")).unit, "V")
        with self.assertRaisesRegex(TypeError, "shifts by a quantity, not by a number"):
            mean(offsets) + 1.0
        with self.assertRaisesRegex(
            ValueError,
            r"^an estimate in V shifts by a difference of its unit, in V, not by a "
            r"value in A$",
        ):
            mean(offsets) + _q(1, "A")
        # Divided by a quantity, an estimate of a number, whose unit the
        # spec states.
        relative = 3 * spread / _q(10, "mV")
        self.assertEqual(relative.unit, "")
        self.assertAlmostEqual(relative.estimate, 0.3)
        stated = relative.stated("1")
        self.assertEqual(stated.unit, "1")
        self.assertTrue(stated.spread)
        measurements = _recording()
        self.assertTrue(expect(stated, "ratio_3sigma").at_most(_q(100, "%")))
        self.assertEqual(measurements[-1].unit, "%")
        with self.assertRaisesRegex(ValueError, "an estimate in V has its unit"):
            spread.stated("mV")
        with self.assertRaisesRegex(
            TypeError, "an estimate of a number shifts by a number"
        ):
            relative + _q(1, "V")
        with self.assertRaisesRegex(
            TypeError, "^sigma: the samples are quantities, not a number"
        ):
            sigma([_q(1, "V"), 2.0, 3.0])  # ty: ignore[invalid-argument-type]


class QuantityEachEveryTest(unittest.TestCase):
    def test_every_of_quantities(self) -> None:
        measurements = _recording()
        values = every([_q(1, "mV"), _q(0.003, "V"), _q(2000, "uV")])
        self.assertFalse(expect(values, "offset").at_most(_q(2.5, "mV")))
        (measurement,) = measurements
        self.assertEqual((measurement.every.key, measurement.unit), ("1", "mV"))
        self.assertAlmostEqual(measurement.value, 3.0)
        with self.assertRaisesRegex(
            TypeError, r"^every \[1\]: the value is a quantity, not a number"
        ):
            every([_q(1, "mV"), 2.0])  # ty: ignore[invalid-argument-type]
        spreads = every(
            [
                3 * sigma([_q(x, "mV") for x in _NUMBERS]),
                2 * sigma([_q(x, "V") for x in _NUMBERS]),
            ]
        )
        self.assertFalse(expect(spreads, "spread").at_most(_q(10, "mV")))
        self.assertEqual(
            (measurements[-1].every.key, measurements[-1].unit), ("1", "mV")
        )

    def test_each_of_quantities(self) -> None:
        measurements = _recording()
        swings = each({"low": _q(0.41, "V"), "high": _q(390, "mV")})
        self.assertTrue(
            expect(swings, "swing_{}").at_least(
                {"low": _q(0.4, "V"), "high": _q(300, "mV")}
            )
        )
        self.assertFalse(expect(swings, "headroom_{}").at_least(_q(400, "mV")))
        self.assertEqual(
            [(m.label, m.unit, m.passed) for m in measurements],
            [
                ("swing_low", "V", True),
                ("swing_high", "mV", True),
                ("headroom_low", "mV", True),
                ("headroom_high", "mV", False),
            ],
        )
        self.assertAlmostEqual(measurements[2].value, 410.0)
        # A key whose value is of another dimension than its limit refuses
        # the statement whole.
        with self.assertRaisesRegex(
            QuantityError, "^current_b: a value in A is held to a limit in V"
        ):
            expect(each({"a": _q(1, "V"), "b": _q(1, "A")}), "current_{}").at_most(
                _q(2, "V")
            )
        self.assertEqual(len(measurements), 4)


def _linear_offset(condition: Condition) -> float:
    """An offset in V that moves by 2 uV per mV/mm (V/m) of NMOS threshold
    along x, and by 3 uV per %/mm of PMOS current factor along y."""
    gradient = condition.gradient
    assert gradient is not None
    per = {("threshold", "nmos"): (2e-6, 0.0), ("current_factor", "pmos"): (0.0, 3e-6)}
    x, y = per.get((gradient.parameter, gradient.polarity), (0.0, 0.0))
    size = gradient.size if gradient.parameter == "threshold" else gradient.size / 10
    return 1e-3 + size * (x * gradient.dx + y * gradient.dy)


class QuantityGradientTest(unittest.TestCase):
    """A gradient sensitivity's unit is its values' differences' over the
    gradient's, combined as expressions."""

    def test_the_units_of_a_gradient_sensitivity(self) -> None:
        conditions = gradient_conditions(next(iter(nominal.resolve(_sky130()))))
        numbers = [_linear_offset(c) for c in conditions]
        plain = gradient_sensitivity([_v(x) for x in numbers])
        given = gradient_sensitivity([_q(1e3 * x, "mV") for x in numbers])
        threshold, current_factor = given.threshold, given.current_factor
        self.assertEqual(threshold.worst.unit, "V/(V/m)")
        self.assertEqual(current_factor.worst.unit, "V/(%/mm)")
        self.assertAlmostEqual(threshold.worst.value, plain.threshold.worst.value)
        self.assertAlmostEqual(
            current_factor.worst.value, plain.current_factor.worst.value
        )
        self.assertAlmostEqual(threshold.nmos_x.value, 2e-6)
        self.assertAlmostEqual(current_factor.pmos_y.value, 3e-6)
        measurements = _recording()
        self.assertTrue(
            expect(threshold.worst, "offset_per_threshold_gradient").at_most(
                _q(300, "um")
            )
        )
        self.assertTrue(
            expect(current_factor.worst, "offset_per_current_factor_gradient").at_most(
                _q(3, "mV/(%/mm)")
            )
        )
        length, per_percent = measurements
        self.assertEqual(length.unit, "um")
        self.assertAlmostEqual(length.value, 2.0)
        self.assertAlmostEqual(per_percent.value, 3e-3)
        # Of levels, as the spec names, and of temperatures, per their
        # differences.
        gains = [{"out": _q(100 * (1 + x), "V/V")} for x in numbers]
        (level,) = gradient_sensitivities(gains, unit="dB").values()
        self.assertEqual(level.current_factor.worst.unit, "dB/(%/mm)")
        temperatures = gradient_sensitivity([_q(25 + x, "degC") for x in numbers])
        self.assertEqual(temperatures.threshold.worst.unit, "K/(V/m)")
        # Of a slope, its level over both denominators.
        drifts = gradient_sensitivity([_q(x, "dB/K") for x in numbers])
        self.assertEqual(drifts.threshold.worst.unit, "dB/(K*(V/m))")
        self.assertEqual(drifts.current_factor.worst.unit, "dB/(K*(%/mm))")
        with self.assertRaisesRegex(
            TypeError, "the samples are quantities, not a number"
        ):
            gradient_sensitivity(cast(Any, [*numbers[:15], _q(1, "V")]))


class _ExampleSpec(
    Spec[NoParameters, NoRequirements],
    no_operating_point="a fixture of specs, which simulates nothing",
    no_activity="a fixture of specs, which simulates nothing",
):
    @spec(corners("ss", "tt", "ff"))
    def test_threshold(self, condition: Condition) -> None:
        value = {"ss": 0.4, "tt": 0.5, "ff": 0.7}[condition.corner]
        expect(_v(value), "threshold").at_most(_v(0.6))

    @spec(supplies(0.9, 1.1))
    def test_raises(self, condition: Condition) -> None:
        if condition.supply_scale > 1:
            raise RuntimeError("simulation failed")
        expect(_q(1.0, "1"), "ok").at_least(_q(0, "1"))

    def helper(self) -> None:
        """Not a test: has no @spec."""


def _unplanned(spec: object, condition: Condition) -> object:
    """A measurement's factory that no test here plans."""
    raise AssertionError("planned a measurement that only its declaration serves")


class _PopulationSpec(
    Spec[NoParameters, NoRequirements],
    no_operating_point="a fixture of specs, which simulates nothing",
    no_activity="a fixture of specs, which simulates nothing",
):
    """A nominal test, one of Monte Carlo samples and one under the
    gradients, whose declarations alone the runner reads to leave them
    out (`runner.simulated`)."""

    @spec()
    def test_nominal(self, condition: Condition) -> None:
        expect(_q(1.0, "1"), "one").at_least(_q(0, "1"))

    @spec(samples=MonteCarlo(_unplanned, samples=2))
    def test_offset(self, condition: Condition, samples: object) -> None:
        expect(_q(1.0, "1"), "one").at_least(_q(0, "1"))

    @spec(values=Gradients(_unplanned))
    def test_gradient(self, condition: Condition, values: object) -> None:
        expect(_q(1.0, "1"), "one").at_least(_q(0, "1"))


class _StatisticalSpec(
    Spec[NoParameters, NoRequirements],
    no_operating_point="a fixture of specs, which simulates nothing",
    no_activity="a fixture of specs, which simulates nothing",
):
    @spec(samples=MonteCarlo(_unplanned, samples=2))
    def test_offset(self, condition: Condition, samples: object) -> None:
        expect(_q(1.0, "1"), "one").at_least(_q(0, "1"))


class SimulatedTest(unittest.TestCase):
    """The tests that a check runs when its target leaves some simulations
    out (`unsimulated`), and the opt-outs that the runner refuses."""

    def test_leaves_out_the_tests_of_each_kind(self) -> None:
        self.assertEqual(
            runner.simulated(_PopulationSpec, ["monte_carlo"]),
            ["test_gradient", "test_nominal"],
        )
        self.assertEqual(
            runner.simulated(_PopulationSpec, ["gradients"]),
            ["test_nominal", "test_offset"],
        )
        self.assertEqual(
            runner.simulated(_PopulationSpec, ["gradients", "monte_carlo"]),
            ["test_nominal"],
        )

    def test_refuses_a_kind_that_the_spec_has_no_test_of(self) -> None:
        with self.assertRaisesRegex(
            ValueError,
            "unsimulated names gradients, but _StatisticalSpec has no test that "
            "declares a Gradients measurement: remove it",
        ):
            runner.simulated(_StatisticalSpec, ["gradients"])
        with self.assertRaisesRegex(ValueError, "no test that declares a MonteCarlo"):
            runner.simulated(_ExampleSpec, ["monte_carlo"])

    def test_refuses_leaving_out_every_test(self) -> None:
        with self.assertRaisesRegex(
            ValueError, "unsimulated leaves none of _StatisticalSpec's tests to run"
        ):
            runner.simulated(_StatisticalSpec, ["monte_carlo"])

    def test_refuses_an_unknown_kind(self) -> None:
        with self.assertRaisesRegex(
            ValueError, "statistics is no simulation that a spec check leaves out"
        ):
            runner.simulated(_PopulationSpec, ["statistics"])


class _Bench(Bench):
    """A bench whose measurement only declarations name."""

    def _request(self) -> Simulation:
        raise AssertionError("prepared a measurement that only a declaration names")

    @measurement(prepare=_request, result=dimension("V"))
    def value(self, data: MeasurementData) -> Quantity:
        raise AssertionError("read a measurement that only a declaration names")


class DeclarationTest(unittest.TestCase):
    """A test's declarations of its measurements, by the names of its
    parameters, which `spec` checks as it marks the test."""

    def test_names_each_measurement_by_a_parameter(self) -> None:
        def factory(spec: object, condition: Condition) -> _Bench:
            raise AssertionError("built a bench of a declaration alone")

        declaration = (factory, _Bench.value.call())

        # `conditions` is positional only, so a measurement may be so named.
        @spec(pvt, conditions=declaration, samples=MonteCarlo(declaration, 2))
        def test_named(
            self: object, condition: Condition, samples: object, conditions: Quantity
        ) -> None:
            raise AssertionError("ran a test of a declaration alone")

        self.assertIs(conditions_of(test_named), pvt)
        self.assertEqual(list(measurements_of(test_named)), ["conditions", "samples"])
        self.assertIs(measurements_of(test_named)["conditions"], declaration)

    def test_refuses_parameters_other_than_the_names(self) -> None:
        def factory(spec: object, condition: Condition) -> _Bench:
            raise AssertionError("built a bench of a declaration alone")

        with self.assertRaisesRegex(TypeError, "test_missing: .*; no parameter value"):

            @spec(value=(factory, _Bench.value.call()))
            def test_missing(self: object, condition: Condition) -> None:
                raise AssertionError("ran a test of a declaration alone")

        with self.assertRaisesRegex(
            TypeError, "test_extra: .*; nothing declares value"
        ):

            @spec()
            def test_extra(self: object, condition: Condition, value: Quantity) -> None:
                raise AssertionError("ran a test of a declaration alone")

        # The runner passes the results by keyword.
        with self.assertRaisesRegex(
            TypeError, "test_positional: .*value can't be positional only"
        ):

            @spec(value=(factory, _Bench.value.call()))
            def test_positional(
                self: object, condition: Condition, value: Quantity, /
            ) -> None:
                raise AssertionError("ran a test of a declaration alone")

    def test_refuses_a_declaration_of_another_form(self) -> None:
        def factory(spec: object, condition: Condition) -> _Bench:
            raise AssertionError("built a bench of a declaration alone")

        with self.assertRaisesRegex(TypeError, "by a name of its own"):
            spec(value=(factory, _Bench.value.call(), _Bench.value.call()))
        with self.assertRaisesRegex(TypeError, "value= declares one measurement"):
            spec(value=(_Bench.value.call(),))
        with self.assertRaisesRegex(TypeError, "value= declares one measurement"):
            spec(value=(_Bench.value.call(), factory))
        with self.assertRaisesRegex(TypeError, "value= declares one measurement"):
            spec(value=(factory, factory))
        with self.assertRaisesRegex(TypeError, "value= expects"):
            spec(value=MonteCarlo(3, 2))


class ParametersTypeTest(unittest.TestCase):
    def test_declared_type(self) -> None:
        self.assertIs(parameters_type(_ExampleSpec), NoParameters)

    def test_no_spec_derives_the_declaration(self) -> None:
        # A spec derives from Spec directly (hooks_test), so a declaration
        # is never inherited.
        with self.assertRaisesRegex(TypeError, "derives from _ExampleSpec, a spec"):

            class Derived(_ExampleSpec):
                pass


class RunnerTest(unittest.TestCase):
    # Each run states `estimated=()`: the fixtures are on sky130A, which has
    # no estimate of a mismatch, and deal none.

    def _run(self) -> tuple[runner.SpecRun, spec_report_pb2.SpecReport]:
        report = spec_report_pb2.SpecReport()
        run = runner.SpecRun(
            _ExampleSpec(_empty_block(), _sky130(), NoParameters()),
            report,
            estimated=(),
            stressed=(),
        )
        return run, report

    def test_finds_tests(self) -> None:
        run, _ = self._run()
        self.assertEqual(run.tests(), ["test_raises", "test_threshold"])

    def test_method_selection_keeps_every_selected_condition(self) -> None:
        def ids(cases: list[dut_block.Case]) -> list[str]:
            return [case.name for case in cases]

        run, _ = self._run()
        raises = ids(run.cases(tests=["test_raises"]))
        threshold = ids(run.cases(tests=["test_threshold"]))
        original = ids(run.cases())
        self.assertEqual(len(raises), 2)
        self.assertEqual(len(threshold), 3)
        self.assertEqual(
            sorted(raises + threshold),
            sorted(original),
        )
        self.assertTrue(set(raises).isdisjoint(threshold))

    def test_unknown_method_selection_fails(self) -> None:
        run, _ = self._run()
        with self.assertRaisesRegex(ValueError, "has no test test_missing"):
            run.cases(tests=["test_missing"])

    def test_shards_partition_method_condition_cases(self) -> None:
        seen: list[tuple[str, str, float]] = []
        nonempty = 0
        for index in range(4):
            run, report = self._run()
            cases = runner.shard(run.cases(), 4, index)
            nonempty += bool(cases)
            dut_block.run_cases(cases, report)
            seen.extend(
                (m.test, m.condition.corner, m.condition.vdd.value)
                for m in report.measurements
            )
            seen.extend(
                (e.test, e.condition.corner, e.condition.vdd.value)
                for e in report.errors
            )
        self.assertEqual(nonempty, 4)
        self.assertEqual(len(seen), 5)
        self.assertEqual(len(set(seen)), 5)
        self.assertEqual(
            {corner for test, corner, _ in seen if test == "test_threshold"},
            {"ss", "tt", "ff"},
        )

    def test_failures_and_report(self) -> None:
        run, report = self._run()
        failures = reading.failures(run.run_test("test_threshold"))
        self.assertEqual(len(failures), 1)
        self.assertIn(
            "test_threshold [ff, 27 °C, vdd 1.8 V] threshold = 0.7 V, limit <= 0.6",
            failures[0],
        )
        reports.summarize(report)
        (summary,) = report.expectations
        self.assertFalse(summary.passed)
        self.assertEqual((summary.evaluations, summary.failures), (3, 1))
        self.assertEqual(summary.worst.condition.corner, "ff")

    def test_nan_is_the_worst(self) -> None:
        report = spec_report_pb2.SpecReport()
        for value in (1.0, float("nan"), 0.5):
            report.measurements.add(
                test="t",
                label="x",
                value=value,
                relative_margin=value,
                passed=value > 0,
            )
        reports.summarize(report)
        self.assertNotEqual(report.expectations[0].worst.value, 1.0)
        self.assertNotEqual(report.expectations[0].worst.value, 0.5)

    def test_errors_are_failures(self) -> None:
        run, report = self._run()
        failures = reading.failures(run.run_test("test_raises"))
        self.assertEqual(len(failures), 1)
        self.assertIn("simulation failed", failures[0])
        self.assertEqual(len(report.errors), 1)

    def test_the_report_states_the_cap(self) -> None:
        """The report states the cap on the PDK's supplies, from its figures,
        and the tests whose stated supplies it lowers; the spec test and the
        table say it."""
        run, report = self._run()
        cap = report.supply_cap
        self.assertEqual(
            (cap.device_class, cap.nominal, cap.highest, cap.scale),
            ("core", 1.8, 1.95, 1.95 / 1.8),
        )
        self.assertEqual(cap.kind, pdk_pb2.VoltageFigures.MODEL_VALIDITY)
        self.assertEqual(
            [(c.test, list(c.stated)) for c in cap.capped], [("test_raises", [1.1])]
        )
        run.run_test("test_raises")
        self.assertEqual(report.errors[0].condition.vdd, Quantity(value=1.95, unit="V"))
        report.pdk = "sky130A"
        self.assertEqual(
            reading.describe_supply_cap(report),
            "On sky130A, a supply above 1.95 V, 1.083 of the core devices' "
            "nominal 1.8 V, is capped there, the highest that sky130A's voltage "
            "figures allow them, where its models of them are valid (SkyWater's "
            "device details: the operating voltages where the SPICE models are "
            "valid): raises states 1.1 of nominal.",
        )
        # A run of tests that state no supply above the cap states it alone.
        selected = spec_report_pb2.SpecReport()
        runner.SpecRun(
            _ExampleSpec(_empty_block(), _sky130(), NoParameters()),
            selected,
            tests=["test_threshold"],
            estimated=(),
            stressed=(),
        )
        self.assertEqual(selected.supply_cap.highest, 1.95)
        self.assertEqual(list(selected.supply_cap.capped), [])
        self.assertIsNone(reading.describe_supply_cap(selected))
        # A PDK that gives no figure states none.
        none = spec_report_pb2.SpecReport()
        runner.SpecRun(
            _ExampleSpec(_empty_block(), _unchecked(_sky130()), NoParameters()),
            none,
            estimated=(),
            stressed=(),
        )
        self.assertFalse(none.HasField("supply_cap"))


@generator(parameters=NoParameters, ports=[inp("a"), out("y"), ground("vss")])
def resistor(p: NoParameters, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    device = pdk.resistor_class("poly_high").resistor(l=units.um(10))
    netlist.add("R1", device, a="a", b="y", body="vss")


class PostLayoutRunnerTest(unittest.TestCase):
    """The runner refuses an extracted netlist whose layout fails LVS."""

    def _failing_lvs(self, directory: Path, *mode: str) -> tuple[int, str]:
        """The runner's exit code and what it prints, for the resistor whose
        layout fails LVS, writing the report or, with planning's arguments,
        planning."""
        name = resistor(NoParameters(), _sky130()).name
        (directory / "parameters.txtpb").write_text("")
        (directory / "extracted.spice").write_text(
            f"* ledare: extracted from the GDS with sha256 5c1e\n"
            f".subckt {name} a y vss\nR0 a y 1k\n.ends\n"
        )
        (directory / "lvs.binpb").write_bytes(
            verification_pb2.LvsReport(
                cell=name,
                result="Netlists do not match.",
                gds_sha256="5c1e",
            ).SerializeToString()
        )
        printed = io.StringIO()
        with contextlib.redirect_stdout(printed), contextlib.redirect_stderr(printed):
            code = runner.main(
                [
                    f"--generator={__name__}:resistor",
                    f"--spec={__name__}:_ExampleSpec",
                    f"--parameters-file={directory / 'parameters.txtpb'}",
                    "--pdk=sky130A",
                    "--block=//test:resistor",
                    f"--extracted={directory / 'extracted.spice'}",
                    f"--lvs={directory / 'lvs.binpb'}",
                    *mode,
                ]
            )
        return code, printed.getvalue()

    def test_layout_that_fails_lvs_fails_the_check(self) -> None:
        """Planning and the report fail, without simulating, naming the LVS
        test: a generated layout that fails LVS is a gap in what `finish`
        catches, not a spec failure, so no report records it."""
        directory = Path(tempfile.mkdtemp())
        out = directory / "report.txtpb"
        requests = directory / "requests"
        for mode in (
            (f"--report={out}",),
            (
                f"--simulation-plan-out={directory / 'plan.binpb'}",
                f"--simulation-requests-out={requests}",
            ),
        ):
            with self.subTest(mode=mode):
                code, printed = self._failing_lvs(directory, *mode)
                self.assertEqual(code, 1)
                self.assertIn("Not simulated: the layout of", printed)
                self.assertIn("See //test:resistor_sky130A_lvs", printed)
        self.assertFalse(out.exists())
        self.assertFalse((directory / "plan.binpb").exists())

    def test_a_run_plans_or_reports(self) -> None:
        for mode in (
            (),
            ("--report=r", "--simulation-plan-out=p", "--simulation-requests-out=q"),
        ):
            with (
                self.subTest(mode=mode),
                contextlib.redirect_stderr(io.StringIO()),
                self.assertRaises(SystemExit),
            ):
                runner.main(
                    [
                        "--generator=m:f",
                        "--spec=m:S",
                        "--parameters-file=p",
                        "--pdk=sky130A",
                        "--block=//b",
                        *mode,
                    ]
                )

    def test_extracted_needs_lvs(self) -> None:
        with contextlib.redirect_stderr(io.StringIO()), self.assertRaises(SystemExit):
            runner.main(
                [
                    "--generator=m:f",
                    "--spec=m:S",
                    "--parameters-file=p",
                    "--pdk=sky130A",
                    "--block=//b",
                    "--extracted=e",
                    "--report=r",
                ]
            )


class _StressedSpec(
    Spec[NoParameters, NoRequirements],
    no_operating_point="a fixture of specs, which simulates nothing",
    no_activity="a fixture of specs, which simulates nothing",
):
    """What the block under test has of Ledare's estimate of a finger's
    stress: the scale that the netlister writes on its extracted fingers'
    instances (`Block.stress_scale`), -1 where none, and its extracted text's
    words of it, which it leaves as they were."""

    @spec()
    def test_stress(self, condition: Condition) -> None:
        scale = self.dut.stress_scale
        expect(_q(-1.0 if scale is None else scale, "1"), "scale").at_least(_q(-1, "1"))
        spice = self.dut.module.external_spice.spice
        words = spice.count("ledare_stress") + spice.count("_stress_gate")
        expect(_q(words, "1"), "words").at_least(_q(0, "1"))


class StressChoicesRunnerTest(unittest.TestCase):
    """A block's decline and its own scale of Ledare's estimate of a
    finger's stress run end to end through a spec check's report and its
    planning, on gf180mcuD, whose estimate it is: its extracted fingers take
    the estimate's scale, 1, 0 or 0.5, and the report records which
    (`SpecReport.stressed`), with the words of the rating."""

    def _run(self, directory: Path, *choices: str) -> spec_report_pb2.SpecReport:
        pdk = _gf180()
        core = pdk.device_class("core").descriptor
        name = inverter(NoParameters(), pdk).name
        (directory / "parameters.txtpb").write_text("")
        (directory / "extracted.spice").write_text(
            "* ledare: extracted from the GDS with sha256 5c1e\n"
            f".subckt {name} a y vdd vss\n"
            f"X0 y a vdd vdd {core.pmos.cell} w=2e-06 l=2.8e-07 sa=4.4e-07 sb=3e-06\n"
            f"X1 y a vss vss {core.nmos.cell} w=1e-06 l=2.8e-07 sa=4.4e-07 sb=3e-06\n"
            ".ends\n"
        )
        (directory / "lvs.binpb").write_bytes(
            verification_pb2.LvsReport(
                cell=name,
                netlists_match=True,
                properties_match=True,
                result="Circuits match uniquely.",
                gds_sha256="5c1e",
            ).SerializeToString()
        )
        given = [
            f"--generator={__name__}:inverter",
            f"--spec={__name__}:_StressedSpec",
            f"--parameters-file={directory / 'parameters.txtpb'}",
            "--pdk=gf180mcuD",
            "--block=//test:inverter",
            f"--extracted={directory / 'extracted.spice'}",
            f"--lvs={directory / 'lvs.binpb'}",
            "--input-paths",
            *choices,
        ]
        printed = io.StringIO()
        with contextlib.redirect_stdout(printed), contextlib.redirect_stderr(printed):
            planned = runner.main(
                [
                    *given,
                    f"--simulation-plan-out={directory / 'plan.binpb'}",
                    f"--simulation-requests-out={directory / 'requests'}",
                ]
            )
            reported = runner.main([*given, f"--report={directory / 'report.txtpb'}"])
        self.assertEqual((planned, reported), (0, 0), printed.getvalue())
        return text_format.Parse(
            (directory / "report.txtpb").read_text(), spec_report_pb2.SpecReport()
        )

    def test_a_decline_and_a_scale_run_end_to_end(self) -> None:
        name = "estimated_diffusion_stress"
        for case, choices, scale in [
            ("taken", (), 1.0),
            ("declined", (f"--declined-estimate={name}",), 0.0),
            ("scaled", (f"--estimate-override={name}|0.5",), 0.5),
        ]:
            with self.subTest(case=case):
                report = self._run(Path(tempfile.mkdtemp()), *choices)
                values = {m.label: m.value for m in report.measurements}
                # The extracted block takes the scale that the choice gives,
                # and its text is as the extraction wrote it.
                self.assertEqual((values["scale"], values["words"]), (scale, 0))
                (stressed,) = report.stressed
                self.assertEqual(
                    (stressed.estimate, stressed.fingers),
                    (name, 2),
                )
                self.assertEqual(stressed.declined, case == "declined")
                self.assertEqual(stressed.own_scale, 0.5 if case == "scaled" else 0)
                # Its spec simulates nothing, so no session's netlist has
                # the extracted MOSFETs (ledare/spec/stress_evidence_test.py
                # simulates them).
                self.assertEqual(
                    (
                        stressed.sessions,
                        stressed.instances,
                        stressed.scaled,
                        list(stressed.scales),
                    ),
                    (0, 0, 0, []),
                )
                self.assertEqual(reading.estimate_problems(report), [])
                self.assertEqual(
                    list(report.resting)[-1],
                    {
                        "taken": "with Ledare's rough estimate of the diffusion's "
                        "stress, from SKY130's coefficients",
                        "declined": "without Ledare's roughly estimated "
                        "diffusion's stress",
                        "scaled": "with the block's own diffusion's stress, 0.5 "
                        "times the coefficients, in place of Ledare's estimate",
                    }[case],
                )


@generator(
    parameters=NoParameters, ports=[inp("a"), out("y"), supply("vdd"), ground("vss")]
)
def inverter(p: NoParameters, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    core = pdk.device_class("core")
    length = core.min_length_nm
    netlist.add("MP", core.pmos(w=2000, l=length), d="y", g="a", s="vdd", b="vdd")
    netlist.add("MN", core.nmos(w=1000, l=length), d="y", g="a", s="vss", b="vss")


def _inverter_rows(p: NoParameters, layout: Layout) -> None:
    """The inverter's rows, routed from a picture (`draw_inverter`)."""
    draw_inverter(layout)


inverter_layout = layout(schematic=inverter)(_inverter_rows)


@layout(schematic=resistor)
def resistor_layout(p: NoParameters, layout: Layout) -> None:
    """A layout of another schematic than the inverter's; never drawn."""
    layout.resistors("R1")


class _AreaSpec(
    Spec[NoParameters, NoRequirements],
    no_operating_point="a fixture of specs, which simulates nothing",
    no_activity="a fixture of specs, which simulates nothing",
):
    @spec()
    def test_area(self, condition: Condition) -> None:
        size = self.layout_size()
        expect(size.width, "width").at_most(_q(1e-3, "m"))
        expect(size.area, "area").at_most(_q(1e-6, "m^2"))


def _inverter_area() -> float:
    """The area of the inverter's layout on sky130A, from its cell, in
    square meters."""
    box = inverter_layout(NoParameters(), _sky130()).bbox
    return box.width * box.height * 1e-18


class _CountingLayout(LayoutGenerator[NoParameters]):
    """The inverter's layout generator, counting the cells asked of it,
    which `LayoutGenerator`'s own cache would hide."""

    def __init__(self) -> None:
        super().__init__("counting_layout", inverter, _inverter_rows)
        self.calls = 0

    def __call__(
        self,
        parameters: NoParameters,
        pdk: pdk_lib.Pdk,
        children: ChildCells | None = None,
    ) -> Cell:
        self.calls += 1
        return super().__call__(parameters, pdk, children)


class _AreaAtConditionsSpec(
    Spec[NoParameters, NoRequirements],
    no_operating_point="a fixture of specs, which simulates nothing",
    no_activity="a fixture of specs, which simulates nothing",
):
    """A test that measures the layout at nine conditions, which run at
    once, and one that doesn't measure it."""

    @spec(corners("ss", "tt", "ff") * temperatures(-40, 27, 125))
    def test_area(self, condition: Condition) -> None:
        expect(self.layout_size().area, "area").at_most(_q(1e-6, "m^2"))

    @spec(corners("ss", "tt", "ff"))
    def test_ports(self, condition: Condition) -> None:
        expect_true(self.dut.pins == ("a", "y", "vdd", "vss"), "ports")


def _run_counted(tests: list[str]) -> tuple[spec_report_pb2.SpecReport, int]:
    """Runs `tests` of `_AreaAtConditionsSpec` on the inverter, with a
    counting layout generator: the report, and the cells asked of it. On
    sky130A, which has no estimate of a mismatch, so `estimated=()`."""
    pdk = _sky130()
    counting = _CountingLayout()
    report = runner.run_spec(
        _AreaAtConditionsSpec,
        inverter(NoParameters(), pdk),
        pdk,
        NoParameters(),
        spec_report_pb2.SpecReport(),
        tests,
        layout=counting,
        estimated=(),
        stressed=(),
    )
    return report, counting.calls


def _cells(directory: Path, cell: Cell) -> Path:
    """`cell` and the cells below it, written as a block's layout action
    writes them, a binary Library, into `directory`."""
    path = directory / "cells.binpb"
    path.write_bytes(cell.library("sky130A").SerializeToString(deterministic=True))
    return path


def _box_cell(name: str, width: int, height: int) -> Cell:
    """A finished cell named `name` of one rectangle, `width` by `height`
    nm, unlike anything a layout generator draws."""
    cell = Cell(name)
    cell.add("m1", Rect(0, 0, width, height), "a")
    cell.freeze()
    return cell


class LayoutSizeTest(unittest.TestCase):
    """Specs measure the layout that the block's layout generator draws: in
    a spec check, the cells that its layout action drew, which the runner
    reads; in a sweep, the cell drawn in process."""

    def test_size_of_the_drawn_cell(self) -> None:
        pdk = _sky130()
        size = dut_block.layout_size(
            dut_block.drawn_cell(inverter_layout, NoParameters(), pdk)
        )
        assert size is not None
        box = inverter_layout(NoParameters(), pdk).bbox
        self.assertEqual(
            size(), LayoutSize(_q(box.width / 1e9, "m"), _q(box.height / 1e9, "m"))
        )
        self.assertAlmostEqual(value_in(size().area, "m^2") / _inverter_area(), 1)

    def test_size_of_the_cells_read(self) -> None:
        pdk = _sky130()
        drawn = inverter_layout(NoParameters(), pdk)
        size = dut_block.layout_size(dut_block.read_cell(drawn.library(pdk.name)))
        assert size is not None
        box = drawn.bbox
        self.assertEqual(
            size(), LayoutSize(_q(box.width / 1e9, "m"), _q(box.height / 1e9, "m"))
        )

    def test_without_a_layout_generator(self) -> None:
        self.assertIsNone(dut_block.layout_size(None))
        dut = inverter(NoParameters(), _sky130())
        area = _AreaSpec(dut, _sky130(), NoParameters())
        with self.assertRaisesRegex(RuntimeError, "has no layout generator"):
            area.layout_size()

    def test_run_spec_measures_the_layout(self) -> None:
        # On sky130A, which has no estimate of a mismatch: `estimated=()`.
        pdk = _sky130()
        report = runner.run_spec(
            _AreaSpec,
            inverter(NoParameters(), pdk),
            pdk,
            NoParameters(),
            spec_report_pb2.SpecReport(),
            layout=inverter_layout,
            estimated=(),
            stressed=(),
        )
        by_label = {m.label: m for m in report.measurements}
        self.assertAlmostEqual(by_label["area"].value / _inverter_area(), 1)
        self.assertEqual(by_label["area"].unit, "m^2")
        self.assertTrue(by_label["area"].passed)

    def test_tests_that_dont_measure_the_layout_dont_draw_it(self) -> None:
        report, calls = _run_counted(["test_ports"])
        self.assertEqual(
            [(e.label, e.passed, e.evaluations) for e in report.expectations],
            [("ports", True, 3)],
        )
        self.assertEqual(calls, 0)

    def test_the_layout_is_drawn_once(self) -> None:
        report, calls = _run_counted(["test_area"])
        self.assertEqual(
            [(e.label, e.passed, e.evaluations) for e in report.expectations],
            [("area", True, 9)],
        )
        self.assertEqual(calls, 1)

    def _main(self, directory: Path, cells: Cell, *planning: str) -> tuple[int, str]:
        """The runner's exit code and what it prints, checking
        `_AreaSpec` on the inverter with `cells` as its layout action's,
        into the report `spec_report.txtpb` in `directory`; or with
        `planning` arguments, planning its simulations, which take the
        files by their paths."""
        (directory / "parameters.txtpb").write_text("")
        printed = io.StringIO()
        mode = list(planning)
        if not any(arg.startswith("--simulation-plan-out=") for arg in mode):
            mode.append(f"--report={directory / 'spec_report.txtpb'}")
        with (
            contextlib.redirect_stdout(printed),
            contextlib.redirect_stderr(printed),
        ):
            code = runner.main(
                [
                    f"--generator={__name__}:inverter",
                    f"--spec={__name__}:_AreaSpec",
                    f"--parameters-file={directory / 'parameters.txtpb'}",
                    "--pdk=sky130A",
                    "--block=//test:inverter",
                    f"--cells={_cells(directory, cells)}",
                    *mode,
                ]
            )
        return code, printed.getvalue()

    def _area(self, directory: Path) -> measurement_pb2.Measurement:
        report = text_format.Parse(
            (directory / "spec_report.txtpb").read_text(),
            spec_report_pb2.SpecReport(),
        )
        self.assertEqual(list(report.errors), [])
        (area,) = [m for m in report.measurements if m.label == "area"]
        return area

    def test_runner_measures_the_layout(self) -> None:
        directory = Path(tempfile.mkdtemp())
        code, printed = self._main(
            directory, inverter_layout(NoParameters(), _sky130())
        )
        self.assertEqual(code, 0, printed)
        self.assertAlmostEqual(self._area(directory).value / _inverter_area(), 1)
        self.assertTrue(self._area(directory).passed)

    def test_runner_reads_the_cells_rather_than_drawing(self) -> None:
        """The area is that of the cells given, not of the layout that the
        block's layout generator would draw."""
        directory = Path(tempfile.mkdtemp())
        name = inverter(NoParameters(), _sky130()).name
        code, printed = self._main(directory, _box_cell(name, 1000, 2000))
        self.assertEqual(code, 0, printed)
        self.assertAlmostEqual(self._area(directory).value, 2e-12)

    def test_planning_reads_the_cells(self) -> None:
        """Planning the spec's simulations reads the cells by their path, as
        a planning action's input; it plans nothing for a spec without
        benches."""
        directory = Path(tempfile.mkdtemp())
        requests = directory / "requests"
        requests.mkdir()
        name = inverter(NoParameters(), _sky130()).name
        code, printed = self._main(
            directory,
            _box_cell(name, 1000, 2000),
            "--input-paths",
            f"--simulation-plan-out={directory / 'plan.binpb'}",
            f"--simulation-requests-out={requests}",
        )
        self.assertEqual(code, 0, printed)
        self.assertTrue((directory / "plan.binpb").exists())
        self.assertEqual(list(requests.iterdir()), [])

    def test_runner_checks_whose_cells_it_reads(self) -> None:
        for planning in ((), ("--input-paths",)):
            with (
                self.subTest(planning=planning),
                self.assertRaisesRegex(
                    ValueError,
                    r"has the cells of resistor_\w+, not of the block's "
                    r"schematic, inverter_\w+",
                ),
            ):
                self._main(
                    Path(tempfile.mkdtemp()),
                    _box_cell(resistor(NoParameters(), _sky130()).name, 1000, 1000),
                    *planning,
                )


class _RequirementsSpec(
    Spec[NoParameters, Requirements],
    no_operating_point="a fixture of specs, which simulates nothing",
    no_activity="a fixture of specs, which simulates nothing",
):
    """A limit on the layout's area that the requirements give."""

    @spec()
    def test_area(self, condition: Condition) -> None:
        expect(self.layout_size().area, "area").at_most(self.requirements.max_area)


class RequirementsTest(unittest.TestCase):
    """A spec reads what a use requires as `self.requirements`, of the type
    that it declares."""

    def test_declared_type(self) -> None:
        self.assertIs(requirements_type(_RequirementsSpec), Requirements)

    def test_no_requirements(self) -> None:
        self.assertIs(requirements_type(_ExampleSpec), NoRequirements)
        example = _ExampleSpec(_empty_block(), _sky130(), NoParameters())
        self.assertEqual(example.requirements, NoRequirements())
        # `Spec` itself, which framework tests construct, declares none.
        self.assertIs(requirements_type(Spec), NoRequirements)

    def test_required_fields_need_requirements(self) -> None:
        with self.assertRaisesRegex(
            ValueError,
            "_RequirementsSpec, given no requirements: required fields are not "
            "set: load, max_area$",
        ):
            _RequirementsSpec(_empty_block(), _sky130(), NoParameters())

    def test_prepared_measurements_are_for_their_requirements(self) -> None:
        def identity(farads: float) -> str:
            # Its catalog's identity alone, of a block on sky130A, which has
            # no estimate of a mismatch: `estimated=()`.
            given = Requirements()
            given.load.CopyFrom(Quantity(value=farads, unit="F"))
            given.max_area.CopyFrom(Quantity(value=1e-6, unit="m^2"))
            instance = _RequirementsSpec(
                _empty_block(), _sky130(), NoParameters(), requirements=given
            )
            return preparation.Catalog(instance, estimated=()).identity

        self.assertEqual(identity(1e-15), identity(1e-15))
        self.assertNotEqual(identity(1e-15), identity(2e-15))

    def _main(self, directory: Path, *requirements_file: str) -> int:
        (directory / "parameters.txtpb").write_text("")
        with (
            contextlib.redirect_stdout(io.StringIO()),
            contextlib.redirect_stderr(io.StringIO()),
        ):
            return runner.main(
                [
                    f"--generator={__name__}:inverter",
                    f"--spec={__name__}:_RequirementsSpec",
                    f"--parameters-file={directory / 'parameters.txtpb'}",
                    "--pdk=sky130A",
                    "--block=//test:inverter",
                    f"--report={directory / 'spec_report.txtpb'}",
                    "--cells="
                    + str(
                        _cells(directory, inverter_layout(NoParameters(), _sky130()))
                    ),
                    *requirements_file,
                ]
            )

    def test_runner_reads_the_requirements_file(self) -> None:
        directory = Path(tempfile.mkdtemp())
        (directory / "requirements.txtpb").write_text(
            'load { value: 1e-15 unit: "F" } max_area { value: 1.5e-10 unit: "m^2" }'
        )
        code = self._main(
            directory, f"--requirements-file={directory / 'requirements.txtpb'}"
        )
        self.assertEqual(code, 0)
        report = text_format.Parse(
            (directory / "spec_report.txtpb").read_text(),
            spec_report_pb2.SpecReport(),
        )
        (area,) = report.measurements
        self.assertEqual(area.limit.at_most, 1.5e-10)

    def test_runner_without_a_requirements_file(self) -> None:
        with self.assertRaisesRegex(
            requirements.RequirementError,
            "//test:inverter on sky130A, which has no requirement file: "
            ".* load, max_area$",
        ):
            self._main(Path(tempfile.mkdtemp()))


if __name__ == "__main__":
    unittest.main()
