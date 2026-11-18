"""Tests for conditions, expectations and running specs."""

from __future__ import annotations

import contextlib
import io
import math
import tempfile
import unittest
from pathlib import Path

from google.protobuf import text_format

from ic.ledare import requirements, units, units_pb2
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.inverter_case import draw_inverter
from ic.ledare.layout.layout import Cell, Layout, LayoutGenerator, layout
from ic.ledare.parameters_pb2 import NoParameters, NoRequirements
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.pdk import pdk_pb2
from ic.ledare.quantity.quantity import Quantity, value_in
from ic.ledare.requirements_test_pb2 import Requirements
from ic.ledare.schematic.schematic import (
    Block,
    Netlist,
    generator,
    ground,
    inp,
    out,
    supply,
)
from ic.ledare.signoff import verification_pb2
from ic.ledare.sim.tolerances import VNTOL
from ic.ledare.spec import (
    measurement_pb2,
    preparation,
    reading,
    reports,
    runner,
    spec_report_pb2,
)
from ic.ledare.spec.bench import Bench, MeasurementData, Simulation, measurement
from ic.ledare.spec.conditions import (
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
from ic.ledare.spec.spec import (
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
    netlist = Netlist()
    netlist.net("a")
    return netlist.build("empty", [])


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
        (low, high) = list(sweep("vcm", 0.5, 1.2).resolve(_sky130()))
        self.assertEqual((low["vcm"], high["vcm"]), (0.5, 1.2))
        with self.assertRaises(KeyError):
            low["other"]

    def test_pvt_size(self) -> None:
        self.assertEqual(len(pvt), 45)

    def test_unknown_corner(self) -> None:
        with self.assertRaises(ValueError):
            corners("typical")

    def test_describe(self) -> None:
        (condition,) = (corners("ss") * sweep("vcm", 0.9)).resolve(_sky130())
        self.assertEqual(condition.describe(), "ss, 27 °C, vdd 1.8 V, vcm=0.9")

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
            sweep("passive_corner", 1)


class SupplyCapTest(unittest.TestCase):
    """A supply that a test states above the highest that the PDK's voltage
    figures allow its devices is capped there."""

    def test_the_cap_names_only_its_limiting_figures_sources(self) -> None:
        descriptor = pdk_pb2.Pdk()
        descriptor.CopyFrom(_sky130().descriptor)
        answer = descriptor.signoff.voltages
        answer.source = "Default supply rules"
        nmos = answer.limits.mosfets[0].nmos
        nmos.gate_body.at_most.volts = 1.95
        nmos.gate_body.source = "Specific gate-body rule"
        nmos.drain_source.at_most.volts = 4.0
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
        self.assertEqual(highest[0].proto().supply, 1.95)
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
            sweep("use_supply_scale", 1.1)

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


class ExpectTest(unittest.TestCase):
    def test_margins(self) -> None:
        (condition,) = nominal.resolve(_sky130())
        recording = record("test_x", condition)
        self.assertTrue(expect(1.1, "a").at_least(1.0))
        self.assertFalse(expect(1.1, "b").at_most(1.0))
        self.assertTrue(expect(1.5, "c").between(1.0, 2.0))
        self.assertTrue(expect(1.04, "d").within_relative(1.0, 0.05))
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


# Samples whose mean is 0.1 and whose standard deviation is 1 (ddof 1).
_SAMPLES = [0.1 + x for x in (-1.0, -1.0, 0.0, 1.0, 1.0)]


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
        fifty = sigma([(-1) ** k * (1 + k % 3) for k in range(50)])
        self.assertAlmostEqual(fifty.upper / fifty.estimate, 1.2017, places=4)

    def test_mean_is_bounded_by_students_t(self) -> None:
        """Of 5 samples, t's 95th percentile of 4 degrees is 2.132."""
        estimate = mean(_SAMPLES)
        self.assertAlmostEqual(estimate.estimate, 0.1)
        half = 2.131847 / math.sqrt(5)
        self.assertAlmostEqual(estimate.lower, 0.1 - half, places=5)
        self.assertAlmostEqual(estimate.upper, 0.1 + half, places=5)

    def test_arithmetic_carries_the_bounds(self) -> None:
        estimate = Estimate(estimate=1.0, lower=0.8, upper=1.3, samples=10)

        def bounds(e: Estimate) -> tuple[float, float, float]:
            return (round(e.lower, 9), round(e.estimate, 9), round(e.upper, 9))

        self.assertEqual(bounds(3 * estimate), (2.4, 3.0, 3.9))
        self.assertEqual((3 * estimate).samples, 10)
        self.assertEqual(bounds(estimate / 2), (0.4, 0.5, 0.65))
        self.assertEqual(bounds(-estimate), (-1.3, -1.0, -0.8))
        self.assertEqual(bounds(estimate - 1), (-0.2, 0.0, 0.3))
        # |x| of an interval about 0 is at most its larger end's size.
        self.assertEqual(bounds(abs(estimate - 1)), (0.0, 0.0, 0.3))
        self.assertEqual(abs(-estimate), estimate)

    def test_too_few_samples(self) -> None:
        for values in ([], [1.0], [[1.0, 2.0]]):
            with self.subTest(values=values), self.assertRaises(ValueError):
                sigma(values)

    def test_expect_checks_the_bound_towards_the_limit(self) -> None:
        (condition,) = nominal.resolve(_sky130())
        recording = record("test_x", condition)
        estimate = Estimate(estimate=1.0, lower=0.8, upper=1.3, samples=10)
        self.assertFalse(expect(estimate, "upper", "V").at_most(1.2))
        self.assertTrue(expect(estimate, "lower", "V").at_least(0.7))
        self.assertFalse(expect(estimate, "lower_fails").at_least(0.9))
        self.assertTrue(expect(estimate, "range").between(0.5, 1.5))
        self.assertFalse(expect(estimate, "range_high").between(0.5, 1.25))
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
        expect(1.0, "plain").at_most(2.0)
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
            ("equal", 3 * sigma([0.5] * 20), 1e-3),
            # About 0 by construction, as a line through two codes leaves
            # their errors: the limit gives the scale.
            ("rounding", 3 * sigma([k * 1e-18 for k in range(20)]), 0.25),
            ("mean", abs(mean([1.0 + 2e-16 * (k % 2) for k in range(20)])), 2.0),
        ):
            with (
                self.subTest(label),
                self.assertRaisesRegex(
                    ValueError, f"^{label}: its 20 samples don't spread"
                ),
            ):
                expect(statistic, label).at_most(limit)
        # A range's ends give the scale too.
        with self.assertRaisesRegex(ValueError, "^range: its 20 samples"):
            expect(3 * sigma([k * 1e-18 for k in range(20)]), "range").within(0, 0.25)
        self.assertEqual(list(recording.measurements), [])
        # A spread of 2e-8 of its limit, far less than mismatch gives, is
        # measured.
        small = 3 * sigma([k * 1e-9 for k in range(20)])
        self.assertTrue(expect(small, "small").at_most(1.0))
        # A sample that isn't a number fails the check, as it did.
        nan = 3 * sigma([math.nan] + [0.5] * 19)
        self.assertFalse(expect(nan, "nan").at_most(1.0))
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
                expect(statistic, "ratio_3sigma", holds=RESISTOR_SIZE).at_most(10)
            )
        self.assertEqual([m.holds for m in recording.measurements], [RESISTOR_SIZE] * 2)
        for name, statistic in (
            ("a mean", abs(mean(_SAMPLES))),
            ("a shifted spread", 3 * sigma(_SAMPLES) + 0.1),
            ("a plain value", 0.5),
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
        self.assertTrue(expect(abs(mean(_SAMPLES)), "resistor_spread").at_most(10))
        self.assertEqual(recording.measurements[-1].holds, 0)

    def test_only_a_drop_may_hold_a_supplys_wiring(self) -> None:
        """A value in V may say that it bounds a drop of a supply or ground
        (`holds=SUPPLY_WIRING`), a sanity check of its unit alone; one in
        another unit is refused."""
        (condition,) = nominal.resolve(_sky130())
        recording = record("test_x", condition)
        self.assertTrue(
            expect(0.05, "drop_budget", "V", holds=SUPPLY_WIRING).at_most(0.1)
        )
        self.assertEqual(recording.measurements[-1].holds, SUPPLY_WIRING)
        with self.assertRaisesRegex(
            ValueError,
            r"^drop_budget: only a drop of a supply or ground, in V, may hold a "
            r"supply's wiring \(holds=SUPPLY_WIRING\), not a value in A$",
        ):
            expect(1e-3, "drop_budget", "A", holds=SUPPLY_WIRING)
        self.assertEqual(len(recording.measurements), 1)

    def test_a_holding_limit_has_an_upper_bound(self) -> None:
        """Either kind is held by its limit's upper bound: `at_most`,
        `between` and the `within` helpers take it, a lower bound being the
        spec's own; `at_least`, which has none, is refused."""
        (condition,) = nominal.resolve(_sky130())
        recording = record("test_x", condition)
        spread = 3 * sigma(_SAMPLES)
        for holds, value in ((SUPPLY_WIRING, 0.05), (RESISTOR_SIZE, spread)):
            with self.subTest(holds=holds):
                upper = 2 * spread.upper
                for method, bounds in (
                    ("at_most", (upper,)),
                    ("between", (0, upper)),
                    ("within", (0, upper)),
                    ("within_relative", (upper / 2, 1.0)),
                ):
                    limit = getattr(expect(value, "x", "V", holds=holds), method)
                    self.assertTrue(limit(*bounds))
                    self.assertEqual(recording.measurements[-1].holds, holds)
                with self.assertRaisesRegex(
                    ValueError,
                    r"^x: a limit that holds [A-Z_]+ bounds it from above "
                    r"\(`at_most`, `between`, `within`\)",
                ):
                    expect(value, "x", "V", holds=holds).at_least(0)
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
                    2 * statistic.upper
                )
            )
        # The threshold, 2 uV, and either side of it.
        self.assertEqual(VNTOL, 1e-6)
        for drop in (0.0, -1e-7, -2e-6):
            with self.subTest(drop=drop):
                self.assertTrue(
                    expect(drop, "drop_budget", "V", holds=SUPPLY_WIRING).at_most(0.1)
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
                expect(drop, "drop_budget", "V", holds=SUPPLY_WIRING)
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
        values = every([1.0, 3.0, 2.0, 3.0, 0.5])
        self.assertTrue(expect(values, "most", "s").at_most(4.0))
        self.assertFalse(expect(values, "least", "s").at_least(1.0))
        # 3 is 0.2 below the range's top, 0.5 is 0.5 above its bottom.
        self.assertTrue(expect(values, "range").between(0.0, 3.2))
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
        expect(1.0, "plain").at_most(2.0)
        self.assertFalse(recording.measurements[-1].HasField("every"))

    def test_values_are_named_by_their_keys_or_their_positions(self) -> None:
        """A mapping's keys name its values; other values' positions do,
        counted from `start` as `enumerate` counts."""
        (condition,) = nominal.resolve(_sky130())
        recording = record("test_x", condition)
        expect(every({"outa": 1.0, "outb": 2.0}), "keyed").at_most(3.0)
        expect(every([2.0, 1.0], start=1), "later").at_most(3.0)
        expect(every(x for x in (1.0, 2.0)), "generated").at_most(3.0)
        self.assertEqual(
            [m.every.key for m in recording.measurements], ["outb", "1", "1"]
        )
        with self.assertRaisesRegex(
            TypeError, "^every: a mapping's keys name its values"
        ):
            every({"outa": 1.0}, start=1)
        with self.assertRaisesRegex(ValueError, "^every: no values"):
            every([])
        with self.assertRaisesRegex(TypeError, "^every: the values are all"):
            every([sigma(_SAMPLES), 1.0])

    def test_a_value_that_isnt_a_number_is_the_one_recorded(self) -> None:
        """A value that isn't a number fails the check, as no margin can
        put it behind another, before an infinite one that fails too."""
        (condition,) = nominal.resolve(_sky130())
        recording = record("test_x", condition)
        for limit in ("at_most", "at_least"):
            with self.subTest(limit):
                values = every([1.0, math.inf, -math.inf, math.nan])
                self.assertFalse(getattr(expect(values, "nan"), limit)(0.0))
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
        narrow = Estimate(estimate=1.0, lower=0.9, upper=1.1, samples=100)
        wide = Estimate(estimate=0.9, lower=0.5, upper=1.4, samples=10)
        # The wide estimate is the smaller, but its upper bound the larger.
        self.assertFalse(expect(every([narrow, wide]), "spread", "V").at_most(1.2))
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
        self.assertTrue(expect(every([narrow, wide]), "range", "V").between(0.4, 1.6))
        measurement = recording.measurements[-1]
        self.assertEqual((measurement.every.key, measurement.value), ("1", 0.5))
        flat = 3 * sigma([0.0] * 20)
        codes = every([flat, 3 * sigma(_SAMPLES), flat])
        self.assertTrue(expect(codes, "inl_3sigma").at_most(10.0))
        self.assertEqual(recording.measurements[-1].every.key, "1")
        with self.assertRaisesRegex(
            ValueError, r"^inl_3sigma\[0\]: its 20 samples don't spread"
        ):
            expect(codes, "inl_3sigma").at_least(0.0)
        spread = 3 * sigma(_SAMPLES)
        self.assertTrue(
            expect(
                every([spread, spread]), "ratio_3sigma", holds=RESISTOR_SIZE
            ).at_most(10.0)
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


class TypedTest(unittest.TestCase):
    def test_a_unit_messages_type_gives_its_unit_and_its_limits(self) -> None:
        """A unit message is held to a limit of its type, 0 too, and its
        measurement takes its unit from the type."""
        (condition,) = nominal.resolve(_sky130())
        recording = record("test_x", condition)
        frequency = units_pb2.Frequency(hertz=2e6)
        self.assertTrue(
            expect(frequency, "unity_gain_frequency").at_least(
                units_pb2.Frequency(hertz=1e6)
            )
        )
        offset = units_pb2.Voltage(volts=1e-3)
        self.assertTrue(
            expect(offset, "systematic_offset").within(
                units_pb2.Voltage(volts=0), units_pb2.Voltage(volts=2e-3)
            )
        )
        self.assertTrue(
            expect(units_pb2.Angle(degrees=75.0), "phase_margin").at_least(
                units_pb2.Angle(degrees=60.0)
            )
        )
        self.assertEqual(
            [(m.label, m.value, m.unit) for m in recording.measurements],
            [
                ("unity_gain_frequency", 2e6, "Hz"),
                ("systematic_offset", 1e-3, "V"),
                ("phase_margin", 75.0, "deg"),
            ],
        )
        self.assertEqual(recording.measurements[0].limit.at_least, 1e6)
        self.assertEqual(recording.measurements[1].limit.between.high, 2e-3)
        with self.assertRaisesRegex(
            TypeError,
            "^unity_gain_frequency: a Frequency is held to a Frequency, not to an "
            "Angle$",
        ):
            expect(frequency, "unity_gain_frequency").at_least(
                units_pb2.Angle(degrees=60.0)
            )
        # A number, 0 too, as 0 degC isn't no temperature.
        for number in (1e6, 0):
            with self.assertRaisesRegex(
                TypeError,
                r"^unity_gain_frequency: a Frequency is held to a Frequency, not "
                r"to a number: make one, as Frequency\(...\)",
            ):
                expect(frequency, "unity_gain_frequency").at_least(number)
        with self.assertRaisesRegex(
            ValueError,
            "^phase_margin: an Angle's type gives its unit, so it takes none, not "
            "'deg'$",
        ):
            expect(units_pb2.Angle(degrees=75.0), "phase_margin", "deg")
        with self.assertRaisesRegex(TypeError, "^a Ratio isn't a quantity"):
            expect(units_pb2.Ratio(numerator=1, denominator=2), "ratio")
        self.assertEqual(len(recording.measurements), 3)
        # A relative tolerance stays a number, of a target of the type.
        current = units_pb2.Current(amperes=21e-6)
        self.assertTrue(
            expect(current, "supply_current").within_relative(
                units_pb2.Current(amperes=20e-6), 0.1
            )
        )
        self.assertAlmostEqual(recording.measurements[-1].limit.between.high, 22e-6)
        # What a limit holds checks the unit that the type gives.
        self.assertTrue(
            expect(
                units_pb2.Voltage(volts=0.05), "drop_budget", holds=SUPPLY_WIRING
            ).at_most(units_pb2.Voltage(volts=0.1))
        )
        self.assertEqual(
            (recording.measurements[-1].unit, recording.measurements[-1].holds),
            ("V", SUPPLY_WIRING),
        )
        with self.assertRaisesRegex(
            ValueError, "^drop_budget: only a drop .* not a value in A$"
        ):
            expect(units_pb2.Current(amperes=1e-3), "drop_budget", holds=SUPPLY_WIRING)

    def test_a_number_states_its_unit_which_a_unit_message_limit_has(self) -> None:
        """A number, as a statistic is, states its unit, and may be held to
        a number, or to a unit message in that unit."""
        (condition,) = nominal.resolve(_sky130())
        recording = record("test_x", condition)
        limit = units_pb2.Voltage(volts=0.01)
        self.assertTrue(
            expect(3 * sigma(_SAMPLES) / 1e3, "offset_3sigma", "V").at_most(limit)
        )
        self.assertEqual(recording.measurements[-1].limit.at_most, 0.01)
        # A length, in meters as `length_m` converts it.
        self.assertTrue(expect(1e-6, "width", "m").at_most(units.nm(1500)))
        self.assertEqual(recording.measurements[-1].limit.at_most, 1.5e-6)
        with self.assertRaisesRegex(
            ValueError, "^offset: a value in A is held to a Voltage, in V"
        ):
            expect(1e-3, "offset", "A").at_most(limit)
        with self.assertRaisesRegex(
            ValueError, "^phase_margin: a value in no unit is held to an Angle, in deg"
        ):
            expect(60.0, "phase_margin").at_least(units_pb2.Angle(degrees=45.0))
        self.assertEqual(len(recording.measurements), 2)

    def test_each_of_unit_messages(self) -> None:
        """`each` holds unit messages, each to a limit of its type, the same
        for every key or its own."""
        (condition,) = nominal.resolve(_sky130())
        recording = record("test_x", condition)
        swings = {
            "low": units_pb2.Voltage(volts=0.41),
            "high": units_pb2.Voltage(volts=0.39),
        }
        self.assertFalse(
            expect(each(swings), "swing_{}").at_least(units_pb2.Voltage(volts=0.4))
        )
        floors = {
            "low": units_pb2.Voltage(volts=0.41),
            "high": units_pb2.Voltage(volts=0.3),
        }
        self.assertTrue(expect(each(swings), "headroom_{}").at_least(floors))
        self.assertEqual(
            [(m.label, m.unit, m.passed) for m in recording.measurements],
            [
                ("swing_low", "V", True),
                ("swing_high", "V", False),
                ("headroom_low", "V", True),
                ("headroom_high", "V", True),
            ],
        )
        # A key's limit of another type refuses the statement whole.
        with self.assertRaisesRegex(
            TypeError, "^headroom_high: a Voltage is held to a Voltage, not to an Angle"
        ):
            expect(each(swings), "headroom_{}").at_least(
                {
                    "low": units_pb2.Voltage(volts=0.4),
                    "high": units_pb2.Angle(degrees=1.0),
                }
            )
        self.assertEqual(len(recording.measurements), 4)


class EachTest(unittest.TestCase):
    def test_each_value_is_a_measurement_of_its_own(self) -> None:
        """Each value is held to its limit as a measurement of its own, its
        label naming it by its key; a limit is a number, the same for every
        key, or a mapping of one to each key."""
        (condition,) = nominal.resolve(_sky130())
        recording = record("test_x", condition)
        ratios = {"outa": 1.01, "outb": 0.9, "outc": 2.02}
        weights = {"outa": 1.0, "outb": 1.0, "outc": 2.0}
        self.assertFalse(
            expect(each(ratios), "ratio_{}").within_relative(weights, 0.05)
        )
        self.assertTrue(
            expect(each([1.0, 2.0], start=3), "current_code{}", "A").at_most(2.0)
        )
        self.assertEqual(
            [(m.label, m.value, m.passed) for m in recording.measurements],
            [
                ("ratio_outa", 1.01, True),
                ("ratio_outb", 0.9, False),
                ("ratio_outc", 2.02, True),
                ("current_code3", 1.0, True),
                ("current_code4", 2.0, True),
            ],
        )
        outc = recording.measurements[2]
        self.assertAlmostEqual(outc.limit.between.low, 1.9)
        self.assertAlmostEqual(outc.limit.between.high, 2.1)
        self.assertFalse(outc.HasField("every"))
        # The unit and what the limit holds are every key's.
        self.assertTrue(
            expect(
                each({"vdd": 0.01, "vss": 0.02}), "{}_drop", "V", holds=SUPPLY_WIRING
            ).at_most(0.05)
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
        spreads = each({"dnl": every([0.1, 0.3]), "inl": every([0.2, 0.1])})
        self.assertTrue(expect(spreads, "{}_3sigma", "LSB").at_most(0.5))
        self.assertTrue(expect(each([3 * sigma(_SAMPLES)]), "spread_{}").at_most(10.0))
        dnl, inl, spread = recording.measurements
        self.assertEqual(
            (dnl.label, dnl.value, dnl.every.key), ("dnl_3sigma", 0.3, "1")
        )
        self.assertEqual(
            (inl.label, inl.value, inl.every.key), ("inl_3sigma", 0.2, "0")
        )
        self.assertEqual((spread.label, spread.sampled.estimate), ("spread_0", 3.0))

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
                expect(each({"outa": 1.0}), label)
        with self.assertRaisesRegex(
            ValueError, r"^x_\{\}: two keys name one measurement"
        ):
            expect(each({1: 1.0, "1": 2.0}), "x_{}")
        ratios = each({"outa": 1.0, "outb": 1.0})
        for limit, keys in (
            ({"outa": 2.0}, r"\['outa'\]"),
            ({"outa": 2.0, "outb": 2.0, "outc": 2.0}, r"\['outa', 'outb', 'outc'\]"),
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
            expect(ratios, "ratio_{}").between(0.5, {"outa": 2.0, "outb": 0.4})
        self.assertEqual(list(recording.measurements), [])
        with self.assertRaisesRegex(
            TypeError, "^ports: a functional check holds conditions every one"
        ):
            expect_true(each([True]), "ports")  # ty: ignore[invalid-argument-type]
        with self.assertRaisesRegex(ValueError, "^each: no values"):
            each([])


class _ExampleSpec(
    Spec[NoParameters, NoRequirements],
    no_operating_point="a fixture of specs, which simulates nothing",
    no_activity="a fixture of specs, which simulates nothing",
):
    @spec(corners("ss", "tt", "ff"))
    def test_threshold(self, condition: Condition) -> None:
        value = {"ss": 0.4, "tt": 0.5, "ff": 0.7}[condition.corner]
        expect(value, "threshold", "V").at_most(0.6)

    @spec(supplies(0.9, 1.1))
    def test_raises(self, condition: Condition) -> None:
        if condition.supply_scale > 1:
            raise RuntimeError("simulation failed")
        expect(1.0, "ok").at_least(0)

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
        expect(1.0, "one").at_least(0)

    @spec(samples=MonteCarlo(_unplanned, samples=2))
    def test_offset(self, condition: Condition, samples: object) -> None:
        expect(1.0, "one").at_least(0)

    @spec(values=Gradients(_unplanned))
    def test_gradient(self, condition: Condition, values: object) -> None:
        expect(1.0, "one").at_least(0)


class _StatisticalSpec(
    Spec[NoParameters, NoRequirements],
    no_operating_point="a fixture of specs, which simulates nothing",
    no_activity="a fixture of specs, which simulates nothing",
):
    @spec(samples=MonteCarlo(_unplanned, samples=2))
    def test_offset(self, condition: Condition, samples: object) -> None:
        expect(1.0, "one").at_least(0)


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

    @measurement(prepare=_request)
    def value(self, data: MeasurementData) -> float:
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
            self: object, condition: Condition, samples: object, conditions: float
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
            def test_extra(self: object, condition: Condition, value: float) -> None:
                raise AssertionError("ran a test of a declaration alone")

        # The runner passes the results by keyword.
        with self.assertRaisesRegex(
            TypeError, "test_positional: .*value can't be positional only"
        ):

            @spec(value=(factory, _Bench.value.call()))
            def test_positional(
                self: object, condition: Condition, value: float, /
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
        def ids(cases: list[runner.Case]) -> list[str]:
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
            runner.run_cases(cases, report)
            seen.extend(
                (m.test, m.condition.corner, m.condition.supply)
                for m in report.measurements
            )
            seen.extend(
                (e.test, e.condition.corner, e.condition.supply) for e in report.errors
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
        self.assertEqual(report.errors[0].condition.supply, 1.95)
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
        expect(-1.0 if scale is None else scale, "scale").at_least(-1)
        spice = self.dut.module.external_spice.spice
        expect(
            spice.count("ledare_stress") + spice.count("_stress_gate"), "words"
        ).at_least(0)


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
                # the extracted MOSFETs (ic/ledare/spec/stress_evidence_test.py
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
        expect(size.width, "width", "m").at_most(1e-3)
        expect(size.area, "area", "m^2").at_most(1e-6)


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

    def __call__(self, parameters: NoParameters, pdk: pdk_lib.Pdk) -> Cell:
        self.calls += 1
        return super().__call__(parameters, pdk)


class _AreaAtConditionsSpec(
    Spec[NoParameters, NoRequirements],
    no_operating_point="a fixture of specs, which simulates nothing",
    no_activity="a fixture of specs, which simulates nothing",
):
    """A test that measures the layout at nine conditions, which run at
    once, and one that doesn't measure it."""

    @spec(corners("ss", "tt", "ff") * temperatures(-40, 27, 125))
    def test_area(self, condition: Condition) -> None:
        expect(self.layout_size().area, "area", "m^2").at_most(1e-6)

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
        size = runner.layout_size(
            runner.drawn_cell(inverter_layout, NoParameters(), pdk)
        )
        assert size is not None
        box = inverter_layout(NoParameters(), pdk).bbox
        self.assertEqual(size(), LayoutSize(box.width / 1e9, box.height / 1e9))
        self.assertAlmostEqual(size().area / _inverter_area(), 1)

    def test_size_of_the_cells_read(self) -> None:
        pdk = _sky130()
        drawn = inverter_layout(NoParameters(), pdk)
        size = runner.layout_size(runner.read_cell(drawn.library(pdk.name)))
        assert size is not None
        box = drawn.bbox
        self.assertEqual(size(), LayoutSize(box.width / 1e9, box.height / 1e9))

    def test_without_a_layout_generator(self) -> None:
        self.assertIsNone(runner.layout_size(None))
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
        expect(self.layout_size().area, "area", "m^2").at_most(
            value_in(self.requirements.max_area, "m^2")
        )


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
