"""A measurement's declared result, which every reading of it checks
(bench.py): a message of its class, or a quantity of its dimension."""

from __future__ import annotations

import unittest
from typing import Any

from ledare.quantity.quantity import Quantity, QuantityError
from ledare.spec import measurement_pb2
from ledare.spec.bench import (
    UNDECLARED,
    Bench,
    MeasurementCall,
    MeasurementData,
    ResultError,
    Simulation,
    dimension,
    measurement,
)


class _Bench(Bench):
    """A bench whose measurements give what it was given, from no
    simulation."""

    def __init__(self, gives: Any) -> None:
        self.gives = gives

    def _prepare(self) -> Simulation:
        raise AssertionError("the test prepares nothing")

    @measurement(prepare=_prepare, result=dimension("V"))
    def volts(self, data: MeasurementData) -> Quantity:
        return self.gives

    @measurement(prepare=_prepare, result=dimension("V/V"))
    def gain(self, data: MeasurementData) -> Quantity:
        return self.gives

    @measurement(prepare=_prepare, result=measurement_pb2.Condition)
    def condition_message(self, data: MeasurementData) -> measurement_pb2.Condition:
        return self.gives

    @measurement(prepare=_prepare, result=UNDECLARED)
    def anything(self, data: MeasurementData) -> object:
        return self.gives


def _read(call: MeasurementCall[_Bench, Any], gives: object) -> object:
    """What `call` reads on a bench that gives `gives`, as a spec's test
    receives it."""
    bench = _Bench(gives)
    bench._prepared = {call.key(bench): MeasurementData()}
    return call.read(bench)


class DeclaredResultTest(unittest.TestCase):
    def test_a_quantity_of_its_dimension_passes_in_any_unit_of_it(self) -> None:
        for given in (Quantity(value=1.2, unit="V"), Quantity(value=300, unit="mV")):
            self.assertIs(_read(_Bench.volts.call(), given), given)

    def test_a_gain_in_db_is_of_a_ratios_dimension(self) -> None:
        given = Quantity(value=40, unit="dB")
        self.assertIs(_read(_Bench.gain.call(), given), given)

    def test_a_quantity_of_another_dimension_names_the_bench_and_measurement(
        self,
    ) -> None:
        with self.assertRaisesRegex(
            ResultError, r'^_Bench\.volts: "A" is no unit of dimension "V"'
        ):
            _read(_Bench.volts.call(), Quantity(value=1, unit="A"))

    def test_a_quantity_without_its_unit_is_refused(self) -> None:
        with self.assertRaisesRegex(
            ResultError, r"^_Bench\.volts is a quantity without its unit$"
        ):
            _read(_Bench.volts.call(), Quantity(value=1))

    def test_a_number_is_no_quantity(self) -> None:
        with self.assertRaisesRegex(
            ResultError,
            r"^_Bench\.volts declares a Quantity of dimension 'V', but gave a float$",
        ):
            _read(_Bench.volts.call(), 1.0)

    def test_a_message_of_its_class_passes_with_its_figures_unset(self) -> None:
        for given in (
            measurement_pb2.Condition(vdd=Quantity(value=1800, unit="mV")),
            # A figure that the reader can't find is left unset.
            measurement_pb2.Condition(),
        ):
            self.assertIs(_read(_Bench.condition_message.call(), given), given)

    def test_a_messages_quantity_of_another_dimension_names_its_field(self) -> None:
        with self.assertRaisesRegex(
            ResultError,
            r'^_Bench\.condition_message: vdd: "A" is no unit of dimension "V"',
        ):
            _read(
                _Bench.condition_message.call(),
                measurement_pb2.Condition(vdd=Quantity(value=1, unit="A")),
            )
        with self.assertRaisesRegex(
            ResultError,
            r"^_Bench\.condition_message: temperature is a quantity without its value$",
        ):
            _read(
                _Bench.condition_message.call(),
                measurement_pb2.Condition(temperature=Quantity(unit="degC")),
            )

    def test_a_message_of_another_class_is_refused(self) -> None:
        with self.assertRaisesRegex(
            ResultError,
            r"^_Bench\.condition_message declares a ledare\.Condition, "
            r"but gave a ledare\.NamedValue$",
        ):
            _read(_Bench.condition_message.call(), measurement_pb2.NamedValue())
        with self.assertRaisesRegex(
            ResultError, r"declares a ledare\.Condition, but gave a dict$"
        ):
            _read(_Bench.condition_message.call(), {})

    def test_an_undeclared_result_is_unchecked(self) -> None:
        for given in (1.0, ("a", "tuple"), Quantity(value=1, unit="A")):
            self.assertIs(_read(_Bench.anything.call(), given), given)

    def test_a_bench_reads_its_own_measurement_checked(self) -> None:
        """A bench's own method, as a bench test calls it after preparing
        its declarations, reads the same check."""
        bench = _Bench(Quantity(value=1, unit="s"))
        bench._prepared = {_Bench.volts.call().key(bench): MeasurementData()}
        with self.assertRaisesRegex(ResultError, r"^_Bench\.volts: "):
            bench.volts()


class CallDataTest(unittest.TestCase):
    def test_a_call_gives_the_data_that_its_preparation_left(self) -> None:
        bench = _Bench(Quantity(value=1, unit="V"))
        data = MeasurementData()
        bench._prepared = {_Bench.volts.call().key(bench): data}
        self.assertIs(_Bench.volts.call().data(bench), data)

    def test_an_undeclared_call_has_no_data(self) -> None:
        bench = _Bench(Quantity(value=1, unit="V"))
        bench._prepared = {}
        with self.assertRaisesRegex(
            RuntimeError, r"^_Bench\.volts was not declared with these arguments"
        ):
            _Bench.volts.call().data(bench)


class DeclarationTest(unittest.TestCase):
    """What a measurement may declare, refused as its bench is defined."""

    def test_a_level_is_no_dimension(self) -> None:
        with self.assertRaisesRegex(QuantityError, "dB"):
            dimension("dB")
        with self.assertRaises(QuantityError):
            dimension("volts")

    def test_any_unit_where_the_dimension_is_any(self) -> None:
        self.assertEqual(dimension("any").unit, "any")

    def test_a_quantity_states_its_dimension(self) -> None:
        with self.assertRaisesRegex(TypeError, r'result=dimension\("V"\)'):
            measurement(prepare=_Bench._prepare, result=Quantity)

    def test_a_result_is_a_message_class_a_dimension_or_undeclared(self) -> None:
        for result in (float, "V", measurement_pb2.Condition(), None):
            with self.subTest(result=result):
                with self.assertRaisesRegex(TypeError, "UNDECLARED"):
                    # Refused as it runs, whatever ty says of it.
                    measurement(prepare=_Bench._prepare, result=result)  # ty: ignore[no-matching-overload]


if __name__ == "__main__":
    unittest.main()
