# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Quantities and their units in Python (proposals/done/units.md; decisions/specs.md,
"Quantities and units"): `value_in`, the units' API that expectations read,
and the loader's checks of a message's quantities. Every answer about a unit
is the crate `quantity`'s, through ledare.quantity._quantity, which only
this module imports; this module walks messages and names their fields.

A unit is an expression of the registry's units (registry.txtpb): "V",
"A/V", "V/Hz^(1/2)", "dBm". Two units are of the same dimension where a value
converts from one to the other: "dBm" and "W", and, as like units cancel,
"V/V", "A/A" and "1"; not "V/V" and "dB", which doesn't say whether its ratio
is of amplitudes or of powers, nor "degC" and "K". A field's dimension states
its kind too, linear, "dB", a level or a compound with a logarithmic part, and
takes units of that kind alone: a field of "V/V" takes "mV/V" and "1" and not
"dB"."""

from __future__ import annotations

import math
from collections.abc import Callable, Iterator, Mapping
from typing import TypeVar

from google.protobuf.descriptor import Descriptor, FieldDescriptor
from google.protobuf.message import Message

from ledare.quantity import _quantity, quantity_pb2

Quantity = quantity_pb2.Quantity

# The dimension option's word for a field whose dimension differs from
# record to record, `[(ledare.dimension) = "any"]`.
ANY: str = _quantity.any_dimension()

T = TypeVar("T")


class QuantityError(ValueError):
    """A unit that the registry doesn't read, a value that doesn't convert,
    or a message whose quantities its fields don't take."""


def _call(function: Callable[..., T], *args: object) -> T:
    """`function` of the extension called, its ValueError a QuantityError."""
    try:
        return function(*args)
    except ValueError as error:
        raise QuantityError(str(error)) from None


def check_unit(unit: str) -> None:
    """Raises QuantityError unless `unit` is a unit expression that the
    registry reads."""
    _call(_quantity.check_unit, unit)


def convert(value: float, unit: str, to: str) -> float:
    """`value` in `unit` converted to `to`. Raises QuantityError for units
    of different dimensions, and for a negative value that a level would
    hold, as a level is of a magnitude; 0 is a level of -inf. Every
    conversion increases with the value."""
    return _call(_quantity.convert, value, unit, to)


def value_in(quantity: Quantity, unit: str) -> float:
    """The value of `quantity` in `unit`, which converts and refuses
    another dimension, and a quantity without its value or its unit."""
    for name in ("value", "unit"):
        if not quantity.HasField(name):
            raise QuantityError(f"a quantity without its {name}")
    return convert(quantity.value, quantity.unit, unit)


def plotted_in(quantity: Quantity, unit: str) -> float:
    """The value of `quantity` where a figure on an axis in `unit` draws
    it: converted as `value_in` converts it, and a ratio, as a gain in V/V,
    onto an axis in dB at the power degree of what its unit is written as a
    ratio of, 20 log10 of V/V and 10 log10 of W/W, as a measurement type's
    plot of a gain in dB, which the type computes itself, draws it. Only
    figures draw so: a spec's value in dB and a linear value share no
    conversion."""
    for name in ("value", "unit"):
        if not quantity.HasField(name):
            raise QuantityError(f"a quantity without its {name}")
    return _call(_quantity.plotted, quantity.value, quantity.unit, unit)


def same_dimension(a: str, b: str) -> bool:
    """Whether a value in the unit `a` converts to `b`."""
    return _call(_quantity.same_dimension, a, b)


def difference_unit(unit: str) -> str:
    """The unit of differences of values in `unit`, as margins, spreads and
    tolerances are: "dB" for a level, "K" for "degC", and `unit` itself for
    every other."""
    return _call(_quantity.difference_unit, unit)


def has_true_zero(unit: str) -> bool:
    """Whether 0 in `unit` is none of the quantity, so that a ratio of two
    values, as a relative margin, means something: true for "V", "uA", "%"
    and "LSB", false for levels and "degC"."""
    return _call(_quantity.has_true_zero, unit)


def normative(unit: str) -> str:
    """The normative unit of `unit`'s values, the same for every unit of its
    dimension: "1" of none ("%", "mV/V"), the unit that the registry names
    for it ("W" of "V*A", "A" of "uA"), else its composition ("V*m" of
    "V/(%/mm)", "1/K" of "ppm/degC"); a level's linear unit's ("W" of
    "dBm"). Raises QuantityError for "dB", a level of a ratio that doesn't
    say whether it is of amplitudes or of powers."""
    return _call(_quantity.normative, unit)


def kind(unit: str) -> str:
    """What kind of unit `unit` is: "level" of a level alone or of a
    density ("dB", "dBm", "dBm/Hz"), "slope" of a difference of levels per
    unit ("dB/K"), "absolute" of an absolute temperature ("degC" alone),
    and "linear" of every other ("V", "K", "V/V", "LSB"). What arithmetic on
    a statistic means depends on it, never on a spelling."""
    return _call(_quantity.kind, unit)


def with_prefix(value: float, unit: str) -> tuple[float, str]:
    """`value` in `unit` as a table writes it: with the engineering prefix
    on the unit's leading symbol that puts the value in [1, 1000), or
    [1, 1000^n) under a whole exponent n, converted from `unit`: (500.0,
    "uV") of (0.5, "mV"). Where none applies, the value and `unit` as they
    are: of a unit whose leading symbol takes no prefix or has an exponent
    that isn't whole, of a level, a slope, an absolute temperature or a
    unit of no dimension ("dBm", "dB/K", "degC", "V/V", "LSB"), or where the prefixed unit
    doesn't parse or doesn't put the value there. Never raises."""
    return _quantity.with_prefix(value, unit)


def product(a: str, b: str) -> str:
    """The product of the units `a` and `b`, as an expression."""
    return _call(_quantity.product, a, b)


def quotient(a: str, b: str) -> str:
    """The quotient of the units `a` and `b`, as an expression, which keeps
    a ratio as written: "V/V" over "%/mm" is "(V/V)/(%/mm)", and a slope
    or a density over a unit is its level over the product of the two,
    "dB/K" over "V/m" being "dB/(K*(V/m))". Raises where the expression
    would read as another unit than the quotient means, as a slope over a
    density's dimension, which reads as a density."""
    return _call(_quantity.quotient, a, b)


def check_dimension(dimension: str) -> None:
    """Raises QuantityError unless `dimension` is one that a Quantity field
    may state as its `(ledare.dimension)`: a unit that the registry reads,
    of any kind ("V/V", "dB", "dBm", "dB/K"), or "any"."""
    _call(_quantity.check_dimension, dimension)


def check(message: Message, source: str) -> None:
    """Raises QuantityError, naming `source` and the fields, unless each
    quantity that `message` holds, in its nested messages, repeated fields,
    maps and the extensions that it sets too, has both its value and its
    unit, and a unit of its field's kind and dimension (`(ledare.dimension)`),
    or any unit where that is "any". A Quantity field that states no
    dimension is an error of its message's type."""
    _raise(source, _problems(message, "", whole=False, exact=False))


def check_result(message: Message, source: str) -> None:
    """Raises QuantityError, naming `source` and the fields, unless each
    quantity that `message`, a measurement type's result, holds, in its
    nested messages, repeated fields and maps, has both its value and its
    unit, and that unit is the exact unit string that its field's
    `(ledare.dimension)` states, or any valid unit where that is "any". A
    Quantity field that states no dimension, or a level as one, as a type
    gives a ratio in its linear unit, is an error of its message's type. A
    result has no extensions, which its type's program refuses before
    calling this (program.py's `_check_result_schema`); the walk that this
    shares with `check` would hold the extensions that a message sets
    alike."""
    _raise(source, _problems(message, "", whole=False, exact=True))


def result_dimension(field: FieldDescriptor) -> str:
    """The dimension that `field`, a Quantity field of a measurement type's
    result or of a message that the result reaches, states. Raises
    QuantityError where it states none, one that the registry doesn't read,
    or a level, alone or of a density, as a type gives a figure in its
    linear unit (`check_result_dimension`), so that a type's description
    refuses such a result before anything plans."""
    return _dimension(field, exact=True)


def check_quantity(value: Quantity, dimension: str, source: str) -> None:
    """Raises QuantityError, naming `source`, unless `value` has both its
    value and its unit, and a unit of `dimension`'s kind and dimension, or
    any unit where that is "any", as `check` holds each quantity of a
    message."""
    found = list(_quantity_problems(value, dimension, source, whole=False, exact=False))
    if found:
        raise QuantityError("; ".join(found))


def check_override(changes: Message, source: str) -> None:
    """Raises QuantityError, naming `source` and the fields, unless each
    quantity that `changes` sets is whole, its value and its unit, as
    `check` holds them: `changes` is what an override merges over a message,
    parsed as a message of its type, as a sweep's snippet is
    (`parameters.replaced`). A quantity merges whole, so that a variant's
    `{"value": 100}` over a file's `{ value: 40 unit: "dB" }` is refused
    rather than read as 100 dB."""
    _raise(source, _problems(changes, "", whole=True, exact=False))


def check_values(
    values: Mapping[str, object], message_type: type[Message], source: str
) -> None:
    """Raises QuantityError, naming `source` and the fields, unless each
    quantity that `values` sets, as `parameters.with_values` merges them
    over a message of `message_type`, is set whole and as `check` holds a
    quantity: a dict of a number "value" and a str "unit" of its field's
    dimension, never None, a str for a number, a bool, or an int past a
    double's range. `values` is a dict that BUILD states inline. A key that `message_type` doesn't have
    is refused too; what isn't a quantity, `with_values` checks."""
    descriptor = message_type.DESCRIPTOR
    assert descriptor is not None
    _raise(source, _value_problems(values, descriptor, ""))


def _raise(source: str, problems: Iterator[str]) -> None:
    found = list(problems)
    if found:
        raise QuantityError(f"{source}: {'; '.join(found)}")


def _is_quantity(message: Descriptor | None) -> bool:
    return message is not None and message == quantity_pb2.Quantity.DESCRIPTOR


def _dimension(field: FieldDescriptor, exact: bool = False) -> str:
    """The dimension that the Quantity field `field` states; with `exact`,
    a measurement type's result's, which is no level."""
    options = field.GetOptions()
    if not options.HasExtension(quantity_pb2.dimension):
        raise QuantityError(
            f"{field.full_name}: a Quantity field states its dimension, "
            '[(ledare.dimension) = "V/V"], or "any"'
        )
    dimension = options.Extensions[quantity_pb2.dimension]
    check = _quantity.check_result_dimension if exact else _quantity.check_dimension
    try:
        check(dimension)
    except ValueError as error:
        raise QuantityError(f"{field.full_name}: {error}") from None
    return dimension


def _problems(message: Message, path: str, whole: bool, exact: bool) -> Iterator[str]:
    """What is wrong with each quantity that `message` holds, by its field's
    path (`stages[1].max_delay`, `dimensions['w']`, an extension's as text
    names it, `[ledare.quantity_test.load]`); with `whole`, as an
    override's; with `exact`, as a measurement type's result, whose
    quantities must be in the exact unit string their field states. Its
    fields, and the extensions that it sets, which its descriptor doesn't
    list."""
    descriptor = message.DESCRIPTOR
    assert descriptor is not None
    extensions = [field for field, _ in message.ListFields() if field.is_extension]
    for field in [*descriptor.fields, *extensions]:
        nested = field.message_type
        if nested is None:
            continue
        name = f"[{field.full_name}]" if field.is_extension else field.name
        where = f"{path}.{name}" if path else name
        # Every message has Extensions at runtime, but the Message base
        # class's type stubs don't declare it.
        value = (
            getattr(message, "Extensions")[field]
            if field.is_extension
            else getattr(message, field.name)
        )
        if nested.GetOptions().map_entry:
            entry = nested.fields_by_name["value"].message_type
            if entry is None:
                continue
            quantities = _is_quantity(entry)
            dimension = _dimension(field, exact) if quantities else ""
            for key, item in sorted(value.items()):
                at = f"{where}[{key!r}]"
                if quantities:
                    yield from _quantity_problems(item, dimension, at, whole, exact)
                else:
                    yield from _problems(item, at, whole, exact)
            continue
        if field.is_repeated:
            items = [(f"{where}[{i}]", item) for i, item in enumerate(value)]
        elif field.is_extension:
            # Set, as ListFields gave it.
            items = [(where, value)]
        else:
            items = [(where, value)] if message.HasField(field.name) else []
        if _is_quantity(nested):
            dimension = _dimension(field, exact)
            for at, item in items:
                yield from _quantity_problems(item, dimension, at, whole, exact)
        else:
            for at, item in items:
                yield from _problems(item, at, whole, exact)


def _value_problems(values: object, message: Descriptor, path: str) -> Iterator[str]:
    """What is wrong with each quantity that the dict `values` of `message`'s
    fields sets, by its field's path."""
    if not isinstance(values, Mapping):
        yield f"{path or 'the values'}: a dict of {message.full_name}'s fields, not {values!r}"
        return
    for key, value in values.items():
        field = message.fields_by_name.get(key) if isinstance(key, str) else None
        where = f"{path}.{key}" if path else str(key)
        if field is None:
            yield f"{where}: {message.full_name} has no field {key!r}"
            continue
        nested = field.message_type
        if nested is None:
            continue
        if nested.GetOptions().map_entry:
            entry = nested.fields_by_name["value"].message_type
            if entry is None:
                continue
            if not isinstance(value, Mapping):
                yield f"{where}: a dict, not {value!r}"
                continue
            items = [(f"{where}[{k!r}]", item) for k, item in value.items()]
            nested = entry
        elif field.is_repeated:
            if not isinstance(value, list):
                yield f"{where}: a list, not {value!r}"
                continue
            items = [(f"{where}[{i}]", item) for i, item in enumerate(value)]
        else:
            items = [(where, value)]
        if _is_quantity(nested):
            dimension = _dimension(field)
            for at, item in items:
                yield from _quantity_value_problems(item, dimension, at)
        else:
            for at, item in items:
                yield from _value_problems(item, nested, at)


def _quantity_value_problems(
    value: object, dimension: str, where: str
) -> Iterator[str]:
    """What is wrong with `value`, a quantity of a dict, at `where` in a
    field of `dimension`."""
    if not isinstance(value, Mapping):
        yield f"{where}: a quantity is a dict of its value and its unit, not {value!r}"
        return
    for key in value:
        if key not in ("value", "unit"):
            yield f"{where}: a quantity has no field {key!r}, but value and unit"
    missing = [name for name in ("value", "unit") if name not in value]
    if missing:
        without = " and ".join(f"its {name}" for name in missing)
        yield (
            f"{where} is overridden without {without}: a quantity is set whole, "
            "its value with its unit"
        )
        return
    number, unit = value["value"], value["unit"]
    if isinstance(number, bool) or not isinstance(number, (int, float)):
        yield f"{where}.value: a number, not {number!r}"
    elif isinstance(number, int) and not math.isfinite(_double(number)):
        yield f"{where}.value: a number that a double holds, not {number}"
    if not isinstance(unit, str):
        yield f"{where}.unit: a str, not {unit!r}"
        return
    try:
        _quantity.of_dimension(unit, dimension)
    except ValueError as error:
        yield f"{where}: {error}"


def _double(number: int) -> float:
    """`number` as a double, infinite where it is past the doubles' range."""
    try:
        return float(number)
    except OverflowError:
        return math.inf


def _quantity_problems(
    quantity: Quantity, dimension: str, where: str, whole: bool, exact: bool
) -> Iterator[str]:
    """What is wrong with `quantity`, at `where` in a field of `dimension`;
    with `exact`, the quantity's unit string must equal `dimension` unless
    `dimension` is "any"."""
    missing = [name for name in ("value", "unit") if not quantity.HasField(name)]
    if missing:
        without = " and ".join(f"its {name}" for name in missing)
        if whole:
            yield (
                f"{where} is overridden without {without}: a quantity is set whole, "
                "its value with its unit"
            )
        else:
            yield f"{where} is a quantity without {without}"
        return
    try:
        _quantity.of_dimension(quantity.unit, dimension)
    except ValueError as error:
        if exact and _a_level_of(quantity.unit, dimension):
            yield (
                f'{where} is in "{quantity.unit}", a level, where its field states '
                f'"{dimension}": return it in "{dimension}", and let the spec state '
                f'its limit in "{quantity.unit}"'
            )
        else:
            yield f"{where}: {error}"
        return
    if exact and dimension != ANY and quantity.unit != dimension:
        yield (
            f'{where} is in "{quantity.unit}", where its field states '
            f'"{dimension}": return it in "{dimension}", or state '
            f'[(ledare.dimension) = "{quantity.unit}"] on the field'
        )


def _a_level_of(unit: str, dimension: str) -> bool:
    """Whether `unit` is a level of `dimension`'s values, which a field of
    `dimension` doesn't take: a type's figure given as the level of its
    field's unit."""
    try:
        return _quantity.kind(unit) == "level" and _quantity.same_dimension(
            unit, dimension
        )
    except ValueError:
        return False
