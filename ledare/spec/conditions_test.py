# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests of conditions.py: the conditions that a spec's tests and the
checks' own measurements run at, as products of corners, temperatures and
supplies, their sweeps of quantities, and a supply that a test states above
what the PDK's voltage figures allow capped there (`supply_cap`)."""

from __future__ import annotations

import unittest

from ledare.pdk import pdk as pdk_lib
from ledare.pdk import pdk_pb2
from ledare.pdk import testing as pdk_testing
from ledare.quantity.quantity import Quantity, QuantityError, value_in
from ledare.spec import measurement_pb2, reading
from ledare.spec.conditions import (
    SUPPLY_CLASS,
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


def _sky130() -> pdk_lib.Pdk:
    return pdk_testing.load("sky130A")


def _gf180() -> pdk_lib.Pdk:
    return pdk_testing.load("gf180mcuD")


def _unchecked(pdk: pdk_lib.Pdk) -> pdk_lib.Pdk:
    """`pdk`, its descriptor answering the voltage hazard unchecked."""
    descriptor = pdk_pb2.Pdk()
    descriptor.CopyFrom(pdk.descriptor)
    descriptor.signoff.voltages.unchecked.reason = "a fixture's"
    return pdk_lib.Pdk(descriptor)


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
        # Like units cancel: ratios of them, and numbers, are of one
        # dimension, and a value in dB of none of theirs.
        sweep(
            "gain",
            Quantity(value=2, unit="V/V"),
            Quantity(value=4, unit="W/W"),
            Quantity(value=8, unit="1"),
        )
        with self.assertRaisesRegex(ValueError, "in V/V and in dB"):
            sweep(
                "gain",
                Quantity(value=6, unit="dB"),
                Quantity(value=2, unit="V/V"),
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


if __name__ == "__main__":
    unittest.main()
