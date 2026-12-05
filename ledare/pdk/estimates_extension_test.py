# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""What a block takes of Ledare's estimates in Rust, ledare.pdk._estimates
(estimates_extension.rs), imported as estimates.py imports it, and
estimates.py's `taken`, `own_figure`, `dealt` and `resting`, and
stress_estimates.py's `cells` and `coefficients`, over it, which keep the
Python's contract: `dealt` gives `mismatch.Estimated`s in their order,
every refusal is a ValueError in the Python's words, a float written
as Python writes it, and a coefficient that doesn't convert is quantity.py's
QuantityError; the checks refuse in the Python's order, which inputs that
fail two at once hold; and a block's own figures are floats, an int taken
as `float()` takes it once the names are checked. estimates_rust_test tests
what the crate computes."""

import math
import sys
import unittest

from ledare.pdk import (
    _estimates,
    estimate_part_pb2,
    estimates,
    pdk_pb2,
    simulation_pb2,
    stress_estimates,
)
from ledare.pdk import pdk as pdk_lib
from ledare.quantity import quantity
from ledare.quantity.quantity import Quantity
from ledare.sim import mismatch, stress


def _mismatch(
    name: str, cell: str, coefficient: Quantity
) -> estimate_part_pb2.EstimatePart:
    return estimate_part_pb2.EstimatePart(
        name=name,
        phrase="resistor mismatch",
        firmness=estimate_part_pb2.MEASURED,
        mismatch=estimate_part_pb2.MismatchEstimate(
            cell=cell,
            parameter=f"{cell}_p",
            area=["w", "l"],
            parallel="par",
            coefficient=coefficient,
        ),
    )


def _stress(name: str) -> estimate_part_pb2.EstimatePart:
    return estimate_part_pb2.EstimatePart(
        name=name,
        phrase="diffusion's stress",
        firmness=estimate_part_pb2.ROUGH,
        stress=estimate_part_pb2.DiffusionStress(),
    )


RESISTOR = _mismatch(
    "estimated_resistor_mismatch", "ppolyf_u_1k", Quantity(value=3.47, unit="%*um")
)
MIM = _mismatch("estimated_mim_mismatch", "cap_mim", Quantity(value=1.0, unit="%*um"))
STRESS = _stress("estimated_diffusion_stress")
LOADED = (RESISTOR, STRESS, MIM)
LOADED_WORDS = (
    "it loaded estimated_diffusion_stress, estimated_mim_mismatch, "
    "estimated_resistor_mismatch"
)


def _pdk(length_unit_m: float) -> pdk_lib.Pdk:
    return pdk_lib.with_simulation(
        pdk_pb2.Pdk(name="test"),
        simulation_pb2.Simulation(length_unit_m=length_unit_m),
    )


class ExtensionTest(unittest.TestCase):
    def test_the_module_is_the_extension(self) -> None:
        self.assertTrue(_estimates.__file__.endswith("ledare/pdk/_estimates.so"))

    def test_it_is_apart_from_the_other_extensions(self) -> None:
        for other in ("ledare.layout._core", "ledare.spec._reading"):
            self.assertNotIn(other, sys.modules)

    def test_values_cross_both_ways(self) -> None:
        """An estimate as its bytes, the declined names as a set, the own
        figures as a dict, and each dealt estimate as a tuple."""
        self.assertIsNone(
            _estimates.taken(
                [RESISTOR.SerializeToString()],
                {"estimated_resistor_mismatch"},
                {},
                quantity.QuantityError,
            )
        )
        self.assertEqual(
            _estimates.own_figure(RESISTOR.SerializeToString(), quantity.QuantityError),
            3.47,
        )
        self.assertEqual(
            _estimates.dealt(
                1e-6,
                [RESISTOR.SerializeToString(), MIM.SerializeToString()],
                {"estimated_mim_mismatch"},
                {},
                quantity.QuantityError,
            ),
            [
                (
                    "estimated_resistor_mismatch",
                    "ppolyf_u_1k",
                    "ppolyf_u_1k_p",
                    "par",
                    3.47 / 100 * 1e-6 / 1e-6,
                ),
                ("estimated_mim_mismatch", "cap_mim", "cap_mim_p", "par", None),
            ],
        )

    def test_an_estimate_that_doesnt_decode_is_a_value_error(self) -> None:
        with self.assertRaisesRegex(ValueError, "^an estimate doesn't decode: "):
            _estimates.own_figure(b"\xff", quantity.QuantityError)


class TakenTest(unittest.TestCase):
    def test_a_decline_and_own_figures_of_what_the_run_loaded(self) -> None:
        estimates.taken(
            LOADED,
            ["estimated_mim_mismatch"],
            {"estimated_resistor_mismatch": 2.5, "estimated_diffusion_stress": 0.5},
        )
        estimates.taken((), frozenset(), {})

    def test_refusals_in_the_pythons_words(self) -> None:
        cases: list[tuple[list[str], dict[str, float], str]] = [
            (
                ["zeta", "alpha", "zeta"],
                {"beta": 1.0, "alpha": 2.0},
                "alpha, beta, zeta is no estimate that the run loaded; " + LOADED_WORDS,
            ),
            (
                ["estimated_resistor_mismatch", "estimated_mim_mismatch"],
                {"estimated_resistor_mismatch": 1.0, "estimated_mim_mismatch": 1.0},
                "estimated_mim_mismatch, estimated_resistor_mismatch is both "
                "declined and overridden",
            ),
            (
                [],
                {"estimated_resistor_mismatch": -2.0, "estimated_mim_mismatch": 0.0},
                "estimated_mim_mismatch's own figure is 0.0, not above 0",
            ),
        ]
        for value, written in (
            (-0.0, "-0.0"),
            (-1.5, "-1.5"),
            (-1e-20, "-1e-20"),
            (-1e16, "-1e+16"),
            (math.nan, "nan"),
            (-math.inf, "-inf"),
        ):
            cases.append(
                (
                    [],
                    {"estimated_resistor_mismatch": value},
                    f"estimated_resistor_mismatch's own figure is {written}, "
                    "not above 0",
                )
            )
        for declined, overrides, words in cases:
            with self.subTest(declined=declined, overrides=overrides):
                with self.assertRaises(ValueError) as raised:
                    estimates.taken(LOADED, declined, overrides)
                self.assertIs(type(raised.exception), ValueError)
                self.assertEqual(str(raised.exception), words)
        with self.assertRaises(ValueError) as raised:
            estimates.taken((), (), {"estimated_resistor_mismatch": 1.0})
        self.assertEqual(
            str(raised.exception),
            "estimated_resistor_mismatch is no estimate that the run loaded; "
            "it loaded none",
        )

    def test_refusals_in_the_pythons_order(self) -> None:
        """Unknown names before an estimate both declined and overridden,
        and that before a figure not above 0."""
        for declined, overrides, words in (
            (
                ["estimated_mim_mismatch", "unknown"],
                {"estimated_mim_mismatch": 0.0},
                "unknown is no estimate that the run loaded; " + LOADED_WORDS,
            ),
            (
                ["estimated_mim_mismatch"],
                {"estimated_mim_mismatch": 0.0},
                "estimated_mim_mismatch is both declined and overridden",
            ),
        ):
            with self.subTest(declined=declined):
                with self.assertRaises(ValueError) as raised:
                    estimates.taken(LOADED, declined, overrides)
                self.assertEqual(str(raised.exception), words)


class OwnFigureTest(unittest.TestCase):
    def test_a_mismatchs_coefficient_and_a_stresss_scale(self) -> None:
        self.assertEqual(estimates.own_figure(RESISTOR), 3.47)
        self.assertEqual(
            estimates.own_figure(
                _mismatch("m", "c", Quantity(value=3470.0, unit="%*nm"))
            ),
            quantity.value_in(Quantity(value=3470.0, unit="%*nm"), "%*um"),
        )
        self.assertEqual(estimates.own_figure(STRESS), 1.0)

    def test_refusals(self) -> None:
        for estimate, words in (
            (
                estimate_part_pb2.EstimatePart(
                    name="estimated_vgb", signoff=pdk_pb2.DescriptorSignoff()
                ),
                "estimated_vgb is no mismatch or stress that a run deals",
            ),
            (
                estimate_part_pb2.EstimatePart(name="estimated_nothing"),
                "estimated_nothing is no mismatch or stress that a run deals",
            ),
        ):
            with self.subTest(estimate=estimate.name):
                with self.assertRaises(ValueError) as raised:
                    estimates.own_figure(estimate)
                self.assertIs(type(raised.exception), ValueError)
                self.assertEqual(str(raised.exception), words)
        with self.assertRaises(quantity.QuantityError) as quantity_raised:
            estimates.own_figure(_mismatch("m", "c", Quantity(unit="%*um")))
        self.assertEqual(str(quantity_raised.exception), "a quantity without its value")
        with self.assertRaises(quantity.QuantityError) as quantity_raised:
            estimates.own_figure(_mismatch("m", "c", Quantity(value=1.0)))
        self.assertEqual(str(quantity_raised.exception), "a quantity without its unit")


class DealtTest(unittest.TestCase):
    def test_each_estimate_as_the_block_takes_it(self) -> None:
        """In their order, by its coefficient in the netlists' unit of
        length, the block's own in its place, or declined, whose
        coefficient isn't read."""
        other = _mismatch("estimated_other", "other", Quantity(value=1.0, unit="V"))
        found = estimates.dealt(
            _pdk(1e-6),
            [RESISTOR, MIM, other],
            ["estimated_other"],
            {"estimated_mim_mismatch": 2.5},
        )
        self.assertIsInstance(found, tuple)
        self.assertEqual(
            found,
            (
                mismatch.Estimated(
                    "estimated_resistor_mismatch",
                    "ppolyf_u_1k",
                    "ppolyf_u_1k_p",
                    "par",
                    3.47 / 100 * 1e-6 / 1e-6,
                ),
                mismatch.Estimated(
                    "estimated_mim_mismatch",
                    "cap_mim",
                    "cap_mim_p",
                    "par",
                    2.5 / 100 * 1e-6 / 1e-6,
                ),
                mismatch.Estimated("estimated_other", "other", "other_p", "par", None),
            ),
        )
        (metres,) = estimates.dealt(_pdk(1.0), [RESISTOR])
        self.assertEqual(metres.scale, 3.47 / 100 * 1e-6 / 1.0)
        self.assertEqual(estimates.dealt(_pdk(0.0), []), ())
        (nan,) = estimates.dealt(_pdk(math.nan), [RESISTOR])
        assert nan.scale is not None
        self.assertTrue(math.isnan(nan.scale))

    def test_refusals_in_the_pythons_order(self) -> None:
        """`taken`'s first, then estimate by estimate one of no mismatch or
        a unit not above 0, then a coefficient that doesn't convert."""
        with self.assertRaises(ValueError) as raised:
            estimates.dealt(_pdk(0.0), [RESISTOR, STRESS], ["unknown"])
        self.assertEqual(
            str(raised.exception),
            "unknown is no estimate that the run loaded; it loaded "
            "estimated_diffusion_stress, estimated_resistor_mismatch",
        )
        for pdk, estimated, words in (
            (
                _pdk(1e-6),
                [RESISTOR, STRESS],
                "estimated_diffusion_stress is no mismatch that a netlist deals",
            ),
            (
                _pdk(0.0),
                [RESISTOR],
                "estimated_resistor_mismatch is no mismatch that a netlist deals",
            ),
            (
                _pdk(-1e-6),
                [RESISTOR],
                "estimated_resistor_mismatch is no mismatch that a netlist deals",
            ),
        ):
            with self.subTest(
                words=words, unit=pdk_lib.simulation_of(pdk).length_unit_m
            ):
                with self.assertRaises(ValueError) as raised:
                    estimates.dealt(pdk, estimated)
                self.assertIs(type(raised.exception), ValueError)
                self.assertEqual(str(raised.exception), words)
        with self.assertRaises(quantity.QuantityError) as quantity_raised:
            estimates.dealt(
                _pdk(1e-6),
                [_mismatch("estimated_other", "other", Quantity(unit="%*um"))],
            )
        self.assertEqual(str(quantity_raised.exception), "a quantity without its value")


class RestingTest(unittest.TestCase):
    def test_the_words_of_a_passive_units_resting(self) -> None:
        """Of the first estimate of the cell, its case aside, as the block
        takes it; of Ledare's reading of the PDK's documented matching where
        the PDK adds the cell's mismatch, by its capacitor class; and none
        where the models deal it."""
        pdk = pdk_lib.with_simulation(
            pdk_pb2.Pdk(
                name="test",
                capacitor_classes=[pdk_pb2.CapacitorClass(name="mim", cell="cap_mim")],
            ),
            simulation_pb2.Simulation(
                mismatch_cells=[
                    simulation_pb2.MismatchCell(
                        cell="CAP_MIM", added=simulation_pb2.AddedMismatch()
                    ),
                    simulation_pb2.MismatchCell(
                        cell="ppolyf_u", restored=simulation_pb2.RestoredMismatch()
                    ),
                ]
            ),
        )
        name = "estimated_resistor_mismatch"
        for cell, declined, overrides, words in (
            ("PPOLYF_U_1K", (), {}, "with Ledare's estimated resistor mismatch"),
            (
                "ppolyf_u_1k",
                (name,),
                {},
                "without Ledare's estimated resistor mismatch",
            ),
            (
                "ppolyf_u_1k",
                (),
                {name: 2.0},
                "with the block's own resistor mismatch, in place of Ledare's estimate",
            ),
            (
                "cap_mim",
                (),
                {},
                "with the `mim` mismatch that Ledare reads from the PDK's documented "
                "matching",
            ),
            ("ppolyf_u", (), {}, ""),
        ):
            with self.subTest(cell=cell, declined=declined, overrides=overrides):
                self.assertEqual(
                    estimates.resting(
                        pdk, cell, [STRESS, RESISTOR], declined, overrides
                    ),
                    words,
                )
        unstated = _mismatch(
            "estimated_unstated", "cell", Quantity(value=1.0, unit="%*um")
        )
        unstated.firmness = estimate_part_pb2.FIRMNESS_UNSPECIFIED
        with self.assertRaises(ValueError) as raised:
            estimates.resting(pdk, "cell", [unstated])
        self.assertEqual(
            str(raised.exception),
            "estimated_unstated states no firmness, which its words name",
        )


class FiguresAreFloatsTest(unittest.TestCase):
    """A block's own figure is taken as a float when its check is reached,
    after the names' checks, in the order of their names: a float, or a
    float subclass, as the value it holds, and any other number as its
    `__float__` gives it. Main's Python compared and divided an int as an
    int; the crate's contract is floats, and these hold where the two
    part."""

    def test_an_int_is_written_as_its_float(self) -> None:
        with self.assertRaises(ValueError) as raised:
            estimates.taken(LOADED, (), {"estimated_resistor_mismatch": 0})
        self.assertIs(type(raised.exception), ValueError)
        self.assertEqual(
            str(raised.exception),
            "estimated_resistor_mismatch's own figure is 0.0, not above 0",
        )

    def test_the_names_are_checked_before_a_figure_converts(self) -> None:
        """An int past a float's range refuses as `float()` refuses it, but
        only once the names are checked and every figure before it in the
        order of their names."""
        huge = 10**400
        for declined, overrides, words in (
            (
                ["unknown"],
                {"estimated_resistor_mismatch": huge},
                "unknown is no estimate that the run loaded; it loaded "
                "estimated_mim_mismatch, estimated_resistor_mismatch",
            ),
            (
                ["estimated_resistor_mismatch"],
                {"estimated_resistor_mismatch": huge},
                "estimated_resistor_mismatch is both declined and overridden",
            ),
            (
                [],
                {"estimated_mim_mismatch": 0, "estimated_resistor_mismatch": huge},
                "estimated_mim_mismatch's own figure is 0.0, not above 0",
            ),
        ):
            for name, call in (
                (
                    "taken",
                    lambda: estimates.taken([RESISTOR, MIM], declined, overrides),
                ),
                (
                    "dealt",
                    lambda: estimates.dealt(
                        _pdk(1e-6), [RESISTOR, MIM], declined, overrides
                    ),
                ),
            ):
                with self.subTest(name=name, words=words):
                    with self.assertRaises(ValueError) as raised:
                        call()
                    self.assertIs(type(raised.exception), ValueError)
                    self.assertEqual(str(raised.exception), words)
        for name, call in (
            (
                "taken",
                lambda: estimates.taken(
                    LOADED, (), {"estimated_resistor_mismatch": huge}
                ),
            ),
            (
                "dealt",
                lambda: estimates.dealt(
                    _pdk(1e-6), [RESISTOR], (), {"estimated_resistor_mismatch": huge}
                ),
            ),
        ):
            with self.subTest(name=name):
                with self.assertRaises(OverflowError) as overflowed:
                    call()
                self.assertEqual(
                    str(overflowed.exception), "int too large to convert to float"
                )

    def test_an_int_past_a_floats_precision_is_its_float(self) -> None:
        """2**53 + 1 deals as its float, 2**53, divided: not as main's int
        division gave it, 90071992.54740994."""
        big = 2**53 + 1
        (found,) = estimates.dealt(
            _pdk(1.0), [RESISTOR], (), {"estimated_resistor_mismatch": big}
        )
        self.assertEqual(found.scale, 90071992.54740992)
        self.assertEqual(found.scale, float(big) / 100 * 1e-6 / 1.0)
        self.assertNotEqual(found.scale, big / 100 * 1e-6 / 1.0)

    def test_a_float_subclass_is_read_by_its_value(self) -> None:
        """A float subclass's figure is the value it holds, as main's
        comparison and division read it, not what its `__float__` says."""

        class Held(float):
            def __float__(self) -> float:
                return 0.0

        held = Held(1.0)
        estimates.taken(LOADED, (), {"estimated_resistor_mismatch": held})
        (found,) = estimates.dealt(
            _pdk(1e-6), [RESISTOR], (), {"estimated_resistor_mismatch": held}
        )
        self.assertEqual(found.scale, 1.0 / 100 * 1e-6 / 1e-6)


def _mosfets() -> pdk_lib.Pdk:
    def device(name: str, nmos: str, pmos: str) -> pdk_pb2.DeviceClass:
        return pdk_pb2.DeviceClass(
            name=name,
            nmos=pdk_pb2.MosfetCell(cell=nmos),
            pmos=pdk_pb2.MosfetCell(cell=pmos),
        )

    return pdk_lib.Pdk(
        pdk_pb2.Pdk(
            name="test",
            device_classes=[
                device("core", "nfet_03v3", "pfet_03v3"),
                device("io", "nfet_06v0", "pfet_06v0"),
            ],
        )
    )


def _shifted(
    device_class: str, polarity: str, kvth0: float
) -> estimate_part_pb2.ClassStress:
    return estimate_part_pb2.ClassStress(
        device_class=device_class,
        polarity=polarity,
        kvth0=Quantity(value=kvth0, unit="V*m"),
        ku0=Quantity(value=2.0, unit="m"),
        wkvth0=Quantity(value=3.0, unit="m"),
        wku0=Quantity(value=4.0, unit="m"),
        reference=Quantity(value=5.0, unit="m"),
    )


def _stresses(
    **classes: list[estimate_part_pb2.ClassStress],
) -> dict[str, estimate_part_pb2.DiffusionStress]:
    return {
        name: estimate_part_pb2.DiffusionStress(classes=given)
        for name, given in classes.items()
    }


def _coefficients(kvth0: float) -> stress.Coefficients:
    return stress.Coefficients(
        kvth0=kvth0, ku0=2.0, wkvth0=3.0, wku0=4.0, reference=5.0
    )


class StressCellsTest(unittest.TestCase):
    """stress_estimates.py's `cells`, over the crate's `stress_cells`: the
    Python's dict, in the order of the estimates' names and of each one's
    classes, and its refusals, of its classes and in its order."""

    def test_the_cells_by_their_classes_roles(self) -> None:
        reference = _shifted("io", "nmos", 1.5)
        reference.reference.CopyFrom(Quantity(value=5.0e6, unit="um"))
        found = stress_estimates.cells(
            _mosfets(),
            _stresses(
                estimated_b=[_shifted("core", "pmos", 2.5)],
                estimated_a=[_shifted("core", "nmos", 1.0), reference],
                estimated_c=[],
            ),
        )
        self.assertEqual(
            list(found.items()),
            [
                ("nfet_03v3", ("nmos", _coefficients(1.0))),
                ("nfet_06v0", ("nmos", _coefficients(1.5))),
                ("pfet_03v3", ("pmos", _coefficients(2.5))),
            ],
        )
        self.assertEqual(stress_estimates.cells(_mosfets(), {}), {})

    def test_the_last_part_of_a_name_whatever_its_kind(self) -> None:
        """`coefficients` gives `cells` each part's `stress` by its name, as
        main's Python did: of a stress estimate's part and one of another
        kind of its name after it, the other's empty stress, which shifts
        nothing; the other way round, the stress's cell."""
        given = estimate_part_pb2.EstimatePart(
            name="s",
            stress=estimate_part_pb2.DiffusionStress(
                classes=[_shifted("core", "nmos", 1.0)]
            ),
        )
        other = _mismatch("s", "ppolyf_u_1k", Quantity(value=3.47, unit="%*um"))
        self.assertEqual(stress_estimates.coefficients(_mosfets(), [given, other]), {})
        self.assertEqual(
            stress_estimates.coefficients(_mosfets(), [other, given]),
            {"nfet_03v3": _coefficients(1.0)},
        )

    def test_its_refusals_in_the_pythons_order(self) -> None:
        def refused(
            error: type[Exception],
            words: str,
            **classes: list[estimate_part_pb2.ClassStress],
        ) -> None:
            with self.assertRaises(error) as raised:
                stress_estimates.cells(_mosfets(), _stresses(**classes))
            self.assertIs(type(raised.exception), error)
            self.assertEqual(str(raised.exception), words)

        missing = "test has no device class 'hv' (it has: core, io)"
        refused(pdk_lib.PdkError, missing, estimated_a=[_shifted("hv", "nmos", 1.0)])
        refused(pdk_lib.PdkError, missing, estimated_a=[_shifted("hv", "NMOS", 1.0)])
        refused(
            ValueError,
            "estimated_a: 'NMOS' is no polarity, nmos or pmos",
            estimated_a=[_shifted("core", "NMOS", 1.0)],
        )
        wrong = _shifted("core", "nmos", 1.0)
        wrong.ku0.CopyFrom(Quantity(value=2.0, unit="V"))
        refused(
            ValueError,
            "estimated_b: nfet_03v3 is shifted twice",
            estimated_a=[_shifted("core", "nmos", 1.0)],
            estimated_b=[wrong],
        )
        with self.assertRaises(quantity.QuantityError) as converted:
            quantity.value_in(Quantity(value=2.0, unit="V"), "m")
        refused(quantity.QuantityError, str(converted.exception), estimated_a=[wrong])
        unset = _shifted("core", "nmos", 1.0)
        unset.ClearField("reference")
        refused(
            quantity.QuantityError,
            "a quantity without its value",
            estimated_a=[unset],
        )


if __name__ == "__main__":
    unittest.main()
