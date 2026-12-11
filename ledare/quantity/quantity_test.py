# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""quantity.py: `value_in` and the units' API over the crate, and the
loader's checks of a message's quantities (quantity_test.proto): a field's
dimension, a quantity's value and unit present, a quantity merged whole, and
"any"."""

import math
import unittest

from google.protobuf import text_format

from ledare.quantity import quantity, quantity_pb2, quantity_test_pb2


def requirements(text: str) -> quantity_test_pb2.Requirements:
    return text_format.Parse(text, quantity_test_pb2.Requirements())


class ValueInTest(unittest.TestCase):
    def test_converts_into_the_unit_that_it_names(self) -> None:
        load = quantity_pb2.Quantity(value=1, unit="pF")
        self.assertEqual(quantity.value_in(load, "F"), 1e-12)
        self.assertEqual(quantity.value_in(load, "fF"), 1000.0)
        width = quantity_pb2.Quantity(value=37575, unit="nm")
        self.assertEqual(quantity.value_in(width, "um"), 37.575)
        power = quantity_pb2.Quantity(value=100, unit="mW")
        self.assertEqual(quantity.value_in(power, "dBm"), 20.0)
        # A ratio in V/V has no level in dB, which doesn't say whether it is
        # of amplitudes or of powers.
        gain = quantity_pb2.Quantity(value=100, unit="V/V")
        with self.assertRaisesRegex(quantity.QuantityError, "no linear unit"):
            quantity.value_in(gain, "dB")

    def test_a_value_of_zero_is_a_value(self) -> None:
        zero = quantity_pb2.Quantity(value=0, unit="V")
        self.assertTrue(zero.HasField("value"))
        self.assertEqual(quantity.value_in(zero, "mV"), 0.0)

    def test_refuses_another_dimension_and_a_half_quantity(self) -> None:
        with self.assertRaisesRegex(quantity.QuantityError, "different dimensions"):
            quantity.value_in(quantity_pb2.Quantity(value=0.5, unit="LSB"), "A")
        with self.assertRaisesRegex(quantity.QuantityError, "without its value"):
            quantity.value_in(quantity_pb2.Quantity(unit="V"), "V")
        with self.assertRaisesRegex(quantity.QuantityError, "without its unit"):
            quantity.value_in(quantity_pb2.Quantity(value=1), "V")
        # A QuantityError is a ValueError.
        with self.assertRaises(ValueError):
            quantity.value_in(quantity_pb2.Quantity(value=1, unit="volt"), "V")


class UnitsTest(unittest.TestCase):
    """The API that expectations read, each answer the crate's."""

    def test_convert(self) -> None:
        self.assertAlmostEqual(quantity.convert(30, "dBV", "V"), 10**1.5, places=12)
        self.assertEqual(quantity.convert(0, "V", "dBV"), -math.inf)
        with self.assertRaisesRegex(quantity.QuantityError, "magnitude"):
            quantity.convert(-2, "V", "dBV")
        with self.assertRaisesRegex(quantity.QuantityError, "no linear unit"):
            quantity.convert(30, "dB", "V/V")

    def test_a_figure_draws_a_ratio_on_its_axis_in_db(self) -> None:
        """A type's plot in dB of a gain in V/V marks the gain at its own
        power degree, which no spec's comparison does."""
        gain = quantity_pb2.Quantity(value=100, unit="V/V")
        self.assertEqual(quantity.plotted_in(gain, "dB"), 40.0)
        power_gain = quantity_pb2.Quantity(value=100, unit="W/W")
        self.assertEqual(quantity.plotted_in(power_gain, "dB"), 20.0)
        self.assertEqual(
            quantity.plotted_in(quantity_pb2.Quantity(value=1500, unit="mV"), "V"), 1.5
        )
        with self.assertRaisesRegex(quantity.QuantityError, "without its value"):
            quantity.plotted_in(quantity_pb2.Quantity(unit="V/V"), "dB")
        with self.assertRaises(quantity.QuantityError):
            quantity.plotted_in(quantity_pb2.Quantity(value=1, unit="1"), "dB")
        # A density of a ratio on its axis of dB over the same denominator.
        density = quantity_pb2.Quantity(value=100, unit="(W/W)/Hz")
        self.assertEqual(quantity.plotted_in(density, "dB/Hz"), 20.0)

    def test_dimensions(self) -> None:
        self.assertFalse(quantity.same_dimension("V/V", "dB"))
        self.assertTrue(quantity.same_dimension("W", "dBm"))
        self.assertTrue(quantity.same_dimension("mV/degC", "V/K"))
        # Like units cancel: a ratio of them is a number.
        self.assertTrue(quantity.same_dimension("V/V", "1"))
        self.assertTrue(quantity.same_dimension("A/A", "V/V"))
        self.assertTrue(quantity.same_dimension("V*(V/V)", "V"))
        self.assertFalse(quantity.same_dimension("LSB", "A"))
        with self.assertRaisesRegex(quantity.QuantityError, "no unit"):
            quantity.same_dimension("V", "volt")

    def test_differences_and_zeros(self) -> None:
        self.assertEqual(quantity.difference_unit("dBm"), "dB")
        self.assertEqual(quantity.difference_unit("degC"), "K")
        self.assertEqual(quantity.difference_unit("uA"), "uA")
        for unit in ("V", "uA", "%", "LSB", "V/V", "dB/K"):
            self.assertTrue(quantity.has_true_zero(unit), unit)
        for unit in ("dB", "dBm", "dBV/Hz^(1/2)", "degC"):
            self.assertFalse(quantity.has_true_zero(unit), unit)

    def test_normative_units(self) -> None:
        self.assertEqual(quantity.normative("uA"), "A")
        self.assertEqual(quantity.normative("mV/V"), "1")
        self.assertEqual(quantity.normative("dBm"), "W")
        with self.assertRaisesRegex(quantity.QuantityError, "no normative unit"):
            quantity.normative("dB")

    def test_a_fields_dimension(self) -> None:
        # Of any kind: a linear unit, dB, a level, a slope or a density.
        for dimension in (
            "V/V",
            "W",
            "dB",
            "dBm",
            "dB/K",
            "dBm/Hz",
            "degC",
            "1",
            quantity.ANY,
        ):
            quantity.check_dimension(dimension)
        with self.assertRaisesRegex(quantity.QuantityError, "no unit"):
            quantity.check_dimension("volt")

    def test_products_and_quotients(self) -> None:
        self.assertEqual(quantity.product("A", "s"), "A*s")
        self.assertEqual(quantity.quotient("LSB", "%/mm"), "LSB/(%/mm)")
        with self.assertRaisesRegex(quantity.QuantityError, "stands alone"):
            quantity.product("dB", "K")
        # A slope over a unit stays a level over one unit.
        self.assertEqual(quantity.quotient("dB/K", "V/m"), "dB/(K*(V/m))")

    def test_any(self) -> None:
        self.assertEqual(quantity.ANY, "any")


class CheckTest(unittest.TestCase):
    def test_takes_quantities_of_their_fields_dimensions(self) -> None:
        quantity.check(
            requirements(
                """
                min_gain { value: 100000 unit: "mV/V" }
                load { value: 1 unit: "pF" }
                currents { value: 5 unit: "uA" }
                currents { value: 0 unit: "A" }
                stage { max_delay { value: 2 unit: "ns" } }
                stages { max_delay { value: 1 unit: "s" } }
                dimensions { key: "w" value { value: 2 unit: "um" } }
                dimensions { key: "iin" value { value: 2e-05 unit: "A" } }
                condition { value: 1.8 unit: "V" }
                temperature { value: 27 unit: "degC" }
                drift { value: 0.01 unit: "dB/degC" }
                fraction { value: 50 unit: "%" }
                """
            ),
            "use.txtpb",
        )
        quantity.check(requirements(""), "empty.txtpb")
        quantity.check(requirements('min_gain { value: 100 unit: "V/V" }'), "v.txtpb")
        # Like units cancel, so a field of V/V takes any unit of no
        # dimension, as one of 1 does.
        for unit in ("1", "A/A", "mV/V", "%"):
            quantity.check(
                requirements(f'min_gain {{ value: 100 unit: "{unit}" }}'), "v.txtpb"
            )

    def test_refuses_a_unit_of_another_dimension(self) -> None:
        for text, problem in [
            (
                'min_gain { value: 40 unit: "dBm" }',
                'min_gain: "dBm" is no unit of dimension "V/V"',
            ),
            ('load { value: 1 unit: "V" }', 'load: "V" is no unit of dimension "F"'),
            (
                'currents { value: 1 unit: "A" } currents { value: 1 unit: "LSB" }',
                'currents[1]: "LSB"',
            ),
            (
                'stages { max_delay { value: 1 unit: "Hz" } }',
                'stages[0].max_delay: "Hz"',
            ),
            (
                'temperature { value: 300 unit: "K" }',
                'temperature: "K" is no unit of dimension "degC"',
            ),
            ('drift { value: 1 unit: "(V/V)/K" }', 'drift: "(V/V)/K" is no unit'),
            (
                'fraction { value: 1 unit: "dB" }',
                'fraction: "dB" is no unit of dimension "1"',
            ),
            # A unit of another kind, though it converts.
            (
                'min_gain { value: 40 unit: "dB" }',
                'min_gain: "dB" is no unit of dimension "V/V": a field of "V/V" '
                'takes linear units, and "dB" is a ratio in dB',
            ),
            (
                'drift { value: 1 unit: "1/K" }',
                'drift: "1/K" is no unit of dimension "dB/K": a field of "dB/K" '
                "takes compound units with a logarithmic part",
            ),
        ]:
            with self.subTest(text=text):
                with self.assertRaises(quantity.QuantityError) as raised:
                    quantity.check(requirements(text), "use.txtpb")
                self.assertTrue(str(raised.exception).startswith("use.txtpb: "))
                self.assertIn(problem, str(raised.exception))

    def test_refuses_a_unit_that_the_registry_doesnt_read(self) -> None:
        with self.assertRaisesRegex(
            quantity.QuantityError, r'^use.txtpb: condition: unit "volt": '
        ):
            quantity.check(
                requirements('condition { value: 1 unit: "volt" }'), "use.txtpb"
            )
        with self.assertRaisesRegex(
            quantity.QuantityError, r"dimensions\['w'\]: unit \"um m\""
        ):
            quantity.check(
                requirements('dimensions { key: "w" value { value: 1 unit: "um m" } }'),
                "use.txtpb",
            )

    def test_any_takes_every_unit(self) -> None:
        for unit in ("V", "dBm", "degC", "LSB*m/V", "1", "dB/K"):
            with self.subTest(unit=unit):
                quantity.check(
                    requirements(f'condition {{ value: 1 unit: "{unit}" }}'),
                    "use.txtpb",
                )

    def test_refuses_a_quantity_without_its_value_or_its_unit(self) -> None:
        for text, problem in [
            ('load { unit: "pF" }', "load is a quantity without its value"),
            ("load { value: 1 }", "load is a quantity without its unit"),
            ("load {}", "load is a quantity without its value and its unit"),
            (
                "stage { max_delay { value: 1 } }",
                "stage.max_delay is a quantity without its unit",
            ),
            (
                'dimensions { key: "w" value { unit: "m" } }',
                "dimensions['w'] is a quantity without its value",
            ),
        ]:
            with self.subTest(text=text):
                with self.assertRaises(quantity.QuantityError) as raised:
                    quantity.check(requirements(text), "use.txtpb")
                self.assertEqual(str(raised.exception), f"use.txtpb: {problem}")

    def test_holds_the_extensions_that_a_message_sets(self) -> None:
        # Which its descriptor's fields don't list.
        quantity.check(
            requirements(
                '[ledare.quantity_test.capacitance] { value: 1 unit: "pF" } '
                '[ledare.quantity_test.levels] { value: 1 unit: "mV" }'
            ),
            "use.txtpb",
        )
        for text, problem in [
            (
                "[ledare.quantity_test.capacitance] {}",
                "[ledare.quantity_test.capacitance] is a quantity without its "
                "value and its unit",
            ),
            (
                '[ledare.quantity_test.capacitance] { value: 1 unit: "V" }',
                '[ledare.quantity_test.capacitance]: "V" is no unit of dimension "F"',
            ),
            (
                '[ledare.quantity_test.levels] { value: 1 unit: "V" } '
                "[ledare.quantity_test.levels] { value: 1 }",
                "[ledare.quantity_test.levels][1] is a quantity without its unit",
            ),
        ]:
            with self.subTest(text=text):
                with self.assertRaises(quantity.QuantityError) as raised:
                    quantity.check(requirements(text), "use.txtpb")
                self.assertTrue(
                    str(raised.exception).startswith(f"use.txtpb: {problem}"),
                    str(raised.exception),
                )
        # An override's too.
        with self.assertRaisesRegex(
            quantity.QuantityError,
            r"^o: \[ledare.quantity_test.capacitance\] is overridden without its unit",
        ):
            quantity.check_override(
                requirements("[ledare.quantity_test.capacitance] { value: 1 }"), "o"
            )

    def test_names_every_problem(self) -> None:
        with self.assertRaises(quantity.QuantityError) as raised:
            quantity.check(
                requirements('load { value: 1 } min_gain { value: 1 unit: "W" }'),
                "use.txtpb",
            )
        self.assertIn("min_gain: ", str(raised.exception))
        self.assertIn("; load is a quantity without its unit", str(raised.exception))

    def test_refuses_a_quantity_field_without_its_dimension(self) -> None:
        undeclared = quantity_test_pb2.Undeclared()
        with self.assertRaisesRegex(
            quantity.QuantityError,
            r"^ledare.quantity_test.Undeclared.load: a Quantity field states its dimension",
        ):
            quantity.check(undeclared, "undeclared.txtpb")

    def test_refuses_a_dimension_that_the_registry_doesnt_read(self) -> None:
        with self.assertRaisesRegex(
            quantity.QuantityError,
            r'^ledare.quantity_test.UnreadDimension.power: unit "milliwatt": ',
        ):
            quantity.check(quantity_test_pb2.UnreadDimension(), "unread.txtpb")

    def test_a_field_takes_units_of_its_kind_alone(self) -> None:
        """A field's dimension states its kind, linear, dB, a level or a
        compound with a logarithmic part, and within it a file chooses its
        unit."""
        quantity.check(
            text_format.Parse(
                """
                gain { value: 100 unit: "mV/V" }
                loss { value: 3 unit: "dB" }
                power { value: -30 unit: "dBW" }
                noise { value: -144 unit: "dBm/kHz" }
                drift { value: 0.01 unit: "dB/mK" }
                """,
                quantity_test_pb2.Kinds(),
            ),
            "kinds.txtpb",
        )
        for field, unit in [
            ("gain", "dB"),
            ("loss", "V/V"),
            ("loss", "dBm"),
            ("power", "mW"),
            ("power", "dBV"),
            ("noise", "W/Hz"),
            ("noise", "dBm"),
            ("drift", "(V/V)/K"),
        ]:
            with self.subTest(field=field, unit=unit):
                problem = f'{field}: "{unit}" is no unit of dimension'
                kinds = quantity_test_pb2.Kinds()
                getattr(kinds, field).CopyFrom(
                    quantity_pb2.Quantity(value=1, unit=unit)
                )
                # A file's and an override's, and a BUILD file's dict.
                for check in (quantity.check, quantity.check_override):
                    with self.assertRaises(quantity.QuantityError) as raised:
                        check(kinds, "kinds.txtpb")
                    self.assertTrue(
                        str(raised.exception).startswith(f"kinds.txtpb: {problem}"),
                        str(raised.exception),
                    )
                with self.assertRaises(quantity.QuantityError) as raised:
                    quantity.check_values(
                        {field: {"value": 1, "unit": unit}},
                        quantity_test_pb2.Kinds,
                        "BUILD.bazel",
                    )
                self.assertTrue(
                    str(raised.exception).startswith(f"BUILD.bazel: {problem}"),
                    str(raised.exception),
                )

    def test_holds_a_quantity_alone_to_a_dimension(self) -> None:
        """`check_quantity`, which a measurement's declared result reads:
        a quantity, not a message's field, as `check` holds each."""
        quantity.check_quantity(quantity_pb2.Quantity(value=40, unit="dB"), "dB", "x")
        quantity.check_quantity(quantity_pb2.Quantity(value=1, unit="LSB"), "any", "x")
        with self.assertRaisesRegex(
            quantity.QuantityError, r'^gain: "A" is no unit of dimension "V/V"'
        ):
            quantity.check_quantity(
                quantity_pb2.Quantity(value=1, unit="A"), "V/V", "gain"
            )
        with self.assertRaisesRegex(
            quantity.QuantityError, r'^gain: "dB" is no unit of dimension "V/V"'
        ):
            quantity.check_quantity(
                quantity_pb2.Quantity(value=40, unit="dB"), "V/V", "gain"
            )
        with self.assertRaisesRegex(
            quantity.QuantityError, r"^gain is a quantity without its value$"
        ):
            quantity.check_quantity(quantity_pb2.Quantity(unit="V/V"), "V/V", "gain")


class CheckResultTest(unittest.TestCase):
    """`check_result` holds a measurement type's result to the exact unit
    string stated by each field's `(ledare.dimension)`, while keeping `any`
    open and leaving `check` on the dimension rule."""

    def test_accepts_quantities_in_their_fields_stated_units(self) -> None:
        message = requirements(
            """
            min_gain { value: 100 unit: "V/V" }
            load { value: 1e-12 unit: "F" }
            currents { value: 5e-6 unit: "A" }
            currents { value: 0 unit: "A" }
            stage { max_delay { value: 2e-9 unit: "s" } }
            stages { max_delay { value: 1e-9 unit: "s" } }
            voltages { key: "out" value { value: 0.9 unit: "V" } }
            named_stages { key: "first" value { max_delay { value: 5e-9 unit: "s" } } }
            dimensions { key: "w" value { value: 2 unit: "um" } }
            dimensions { key: "gain" value { value: 40 unit: "dB" } }
            condition { value: -10 unit: "dBm" }
            temperature { value: 27 unit: "degC" }
            drift { value: 0.01 unit: "dB/K" }
            fraction { value: 0.5 unit: "1" }
            [ledare.quantity_test.capacitance] { value: 1e-12 unit: "F" }
            [ledare.quantity_test.levels] { value: 0.9 unit: "V" }
            """
        )
        quantity.check_result(message, "MyType")
        quantity.check_result(requirements(""), "MyType")

    def test_refuses_another_unit_of_the_same_dimension(self) -> None:
        for text, expected in [
            (
                'load { value: 1 unit: "pF" }',
                'MyType: load is in "pF", where its field states "F": '
                'return it in "F", or state [(ledare.dimension) = "pF"] on the field',
            ),
            (
                'currents { value: 1 unit: "A" } currents { value: 5 unit: "uA" }',
                'MyType: currents[1] is in "uA", where its field states "A": '
                'return it in "A", or state [(ledare.dimension) = "uA"] on the field',
            ),
            (
                'stage { max_delay { value: 2 unit: "ns" } }',
                'MyType: stage.max_delay is in "ns", where its field states "s": '
                'return it in "s", or state [(ledare.dimension) = "ns"] on the field',
            ),
            (
                'stages { max_delay { value: 1 unit: "s" } } '
                'stages { max_delay { value: 2 unit: "ms" } }',
                'MyType: stages[1].max_delay is in "ms", where its field states "s": '
                'return it in "s", or state [(ledare.dimension) = "ms"] on the field',
            ),
            (
                'voltages { key: "out" value { value: 900 unit: "mV" } }',
                'MyType: voltages[\'out\'] is in "mV", where its field states "V": '
                'return it in "V", or state [(ledare.dimension) = "mV"] on the field',
            ),
            (
                'named_stages { key: "s0" value { max_delay { value: 3 unit: "ns" } } }',
                "MyType: named_stages['s0'].max_delay is in \"ns\", where its field "
                'states "s": return it in "s", or state [(ledare.dimension) = "ns"] on '
                "the field",
            ),
            (
                'voltages { key: "out" value { value: 0.9 unit: "(V)" } }',
                'MyType: voltages[\'out\'] is in "(V)", where its field states "V": '
                'return it in "V", or state [(ledare.dimension) = "(V)"] on the field',
            ),
            (
                'fraction { value: 50 unit: "%" }',
                'MyType: fraction is in "%", where its field states "1": '
                'return it in "1", or state [(ledare.dimension) = "%"] on the field',
            ),
            (
                '[ledare.quantity_test.capacitance] { value: 1 unit: "pF" }',
                'MyType: [ledare.quantity_test.capacitance] is in "pF", where its '
                'field states "F": return it in "F", or state '
                '[(ledare.dimension) = "pF"] on the field',
            ),
        ]:
            with self.subTest(text=text):
                message = requirements(text)
                # Ordinary `check` (used by parameter/requirement/PDK loaders)
                # still accepts any unit of the field's dimension.
                quantity.check(message, "use.txtpb")
                with self.assertRaises(quantity.QuantityError) as raised:
                    quantity.check_result(message, "MyType")
                self.assertEqual(str(raised.exception), expected)

    def test_a_figure_given_as_a_level_of_its_fields_unit(self) -> None:
        # Which neither check takes, of another kind than its field's; a
        # result's says what to return.
        message = requirements('voltages { key: "out" value { value: 0 unit: "dBV" } }')
        with self.assertRaisesRegex(quantity.QuantityError, "takes linear units"):
            quantity.check(message, "use.txtpb")
        with self.assertRaises(quantity.QuantityError) as raised:
            quantity.check_result(message, "MyType")
        self.assertEqual(
            str(raised.exception),
            'MyType: voltages[\'out\'] is in "dBV", a level, where its field states "V": '
            'return it in "V", and let the spec state its limit in "dBV"',
        )
        # A ratio in dB is no level of a field in V/V, which dB doesn't say.
        message = requirements('min_gain { value: 40 unit: "dB" }')
        with self.assertRaises(quantity.QuantityError) as raised:
            quantity.check_result(message, "MyType")
        self.assertEqual(
            str(raised.exception),
            'MyType: min_gain: "dB" is no unit of dimension "V/V": a field of "V/V" '
            'takes linear units, and "dB" is a ratio in dB',
        )

    def test_a_results_field_states_no_level(self) -> None:
        # A type gives a figure in its linear unit, where any other field
        # may state a level.
        quantity.check(quantity_test_pb2.LevelResult(), "use.txtpb")
        with self.assertRaisesRegex(
            quantity.QuantityError,
            r'^ledare.quantity_test.LevelResult.power: dimension "dBm" is a level, '
            "and a measurement type gives a figure in its linear unit",
        ):
            quantity.check_result(quantity_test_pb2.LevelResult(), "MyType")

    def test_still_refuses_wrong_dimension_invalid_unit_and_half_quantities(
        self,
    ) -> None:
        for text, problem in [
            ('load { value: 1 unit: "V" }', 'load: "V" is no unit of dimension "F"'),
            ('condition { value: 1 unit: "volt" }', 'condition: unit "volt": '),
            ("load { value: 1 }", "load is a quantity without its unit"),
            ('voltages { key: "a" value {} }', "voltages['a'] is a quantity without"),
        ]:
            with self.subTest(text=text):
                with self.assertRaises(quantity.QuantityError) as raised:
                    quantity.check_result(requirements(text), "MyType")
                self.assertTrue(str(raised.exception).startswith("MyType: "))
                self.assertIn(problem, str(raised.exception))


class OverrideTest(unittest.TestCase):
    """A quantity merges whole: an override that gives its value without
    its unit, or its unit without its value, is refused."""

    def test_a_snippet_sets_a_quantity_whole(self) -> None:
        quantity.check_override(
            requirements('min_gain { value: 100 unit: "V/V" }'), "sweep.txtpb"
        )
        with self.assertRaises(quantity.QuantityError) as raised:
            quantity.check_override(
                requirements("min_gain { value: 100 }"), "sweep.txtpb"
            )
        self.assertEqual(
            str(raised.exception),
            "sweep.txtpb: min_gain is overridden without its unit: a quantity is set "
            "whole, its value with its unit",
        )

    def test_values_set_a_quantity_whole(self) -> None:
        quantity.check_values(
            {"min_gain": {"value": 100, "unit": "V/V"}, "currents": []},
            quantity_test_pb2.Requirements,
            "BUILD.bazel",
        )
        for values, problem in [
            ({"min_gain": {"value": 100}}, "min_gain is overridden without its unit"),
            ({"load": {"unit": "fF"}}, "load is overridden without its value"),
            (
                {"stage": {"max_delay": {}}},
                "stage.max_delay is overridden without its value and its unit",
            ),
            (
                {"currents": [{"value": 1}]},
                "currents[0] is overridden without its unit",
            ),
            (
                {"dimensions": {"w": {"value": 2}}},
                "dimensions['w'] is overridden without its unit",
            ),
        ]:
            with self.subTest(values=values):
                with self.assertRaises(quantity.QuantityError) as raised:
                    quantity.check_values(
                        values, quantity_test_pb2.Requirements, "BUILD.bazel"
                    )
                self.assertIn(problem, str(raised.exception))
                self.assertTrue(str(raised.exception).startswith("BUILD.bazel: "))

    def test_values_are_checked_for_their_dimension_too(self) -> None:
        with self.assertRaisesRegex(
            quantity.QuantityError, '"V" is no unit of dimension "F"'
        ):
            quantity.check_values(
                {"load": {"value": 1, "unit": "V"}},
                quantity_test_pb2.Requirements,
                "BUILD.bazel",
            )

    def test_values_of_the_wrong_kind(self) -> None:
        """What `parameters.with_values` refuses of a quantity, as json_format
        would read some: None leaves the field unset, and "1" reads as 1."""
        for values, problem in [
            (
                {"load": None},
                "load: a quantity is a dict of its value and its unit, not None",
            ),
            ({"load": {"value": "1", "unit": "F"}}, "load.value: a number, not '1'"),
            ({"load": {"value": True, "unit": "F"}}, "load.value: a number, not True"),
            (
                {"load": {"value": 10**309, "unit": "F"}},
                "load.value: a number that a double holds, not 1000",
            ),
            ({"load": {"value": None, "unit": "F"}}, "load.value: a number, not None"),
            ({"load": {"value": 1, "unit": None}}, "load.unit: a str, not None"),
            (
                {"load": {"value": 1, "unit": "F", "scale": 2}},
                "load: a quantity has no field 'scale'",
            ),
            ({"currents": {"value": 1, "unit": "A"}}, "currents: a list, not"),
            ({"stage": [1]}, "stage: a dict of ledare.quantity_test.Stage's fields"),
            (
                {"lode": {"value": 1, "unit": "F"}},
                "lode: ledare.quantity_test.Requirements has no field 'lode'",
            ),
        ]:
            with self.subTest(values=values):
                with self.assertRaises(quantity.QuantityError) as raised:
                    quantity.check_values(
                        values, quantity_test_pb2.Requirements, "BUILD.bazel"
                    )
                self.assertIn(problem, str(raised.exception))
        # A float or an int is a number.
        quantity.check_values(
            {
                "load": {"value": 1, "unit": "pF"},
                "min_gain": {"value": 40.5, "unit": "V/V"},
            },
            quantity_test_pb2.Requirements,
            "BUILD.bazel",
        )


if __name__ == "__main__":
    unittest.main()
