"""Reading block parameter and requirement files: textproto, typed by the
block's proto, with the values that BUILD states inline merged over them.

Every function here that reads a file, a snippet or a dict holds its
quantities (`ledare.Quantity`) to quantity.py's checks as it reads them,
before anything is built from them. A file and a snippet are each parsed on
their own, strictly (`text_format.Parse`), so that they set each field once,
and their quantities are checked as parsed, each whole and of its field's
dimension, before anything merges over them or they over anything; a result
is checked again (`check_fields`); and what merges over another message sets
a quantity whole, its value with its unit, so that `{"value": 100}` over
`40 dB` is refused rather than read as 100 dB (`with_values`, `replaced`,
`cleared`)."""

from __future__ import annotations

import json
from collections.abc import Callable, Iterator, Mapping, Sequence
from typing import TypeVar

from google.protobuf import json_format, text_format
from google.protobuf.descriptor import Descriptor, FieldDescriptor
from google.protobuf.message import Message

from ledare import parameters_pb2
from ledare.quantity import quantity

M = TypeVar("M", bound=Message)


class ParameterError(ValueError):
    """A parameter or requirement file that does not parse, lacks
    required fields, holds a number outside the range that its field
    states or a quantity that its field doesn't take, or has values merged
    over it that its message doesn't take."""


def _quantities(check: Callable[[], None]) -> None:
    """Calls `check`, one of quantity.py's checks, its QuantityError a
    ParameterError, which every reader of these files catches."""
    try:
        check()
    except quantity.QuantityError as error:
        raise ParameterError(str(error)) from None


def parse(
    text: str,
    message_type: type[M],
    source: str = "parameters",
    values: Mapping[str, object] | None = None,
    values_source: str = "values",
    *,
    checked: bool = True,
) -> M:
    """Parses parameters, or requirements, with `values` merged over them
    (see `with_values`), checking that every required field of the result
    is set, every bounded number within its range and every quantity whole
    and of its field's dimension (`check_fields`), unless `checked` is
    False: for parameters that are completed before they are checked, as a
    parent's children's are filled in (ledare/merged_parameters.py).
    The text's own quantities are checked so before `values` merge over
    them, also unchecked, so that a dict can't hide a file's error.

    Required fields are those marked `features.field_presence =
    LEGACY_REQUIRED`, also in nested messages. Errors in `text`, and a
    field unset or out of range, name `source`; a value of the wrong kind
    in `values`, `values_source`.
    """
    params = message_type()
    try:
        text_format.Parse(text, params)
    except text_format.ParseError as error:
        raise ParameterError(f"{source}: {error}") from error
    _quantities(lambda: quantity.check(params, source))
    if values is not None:
        params = with_values(params, values, values_source)
    if checked:
        check_fields(params, source)
    return params


def check_fields(message: Message, source: str) -> None:
    """Raises ParameterError, naming `source` and the fields, if a required
    field of `message` is not set, a number field is outside the range
    that its options state (`(ledare.at_least)`, `(ledare.at_most)`, see
    parameters.proto), or a quantity lacks its value or its unit or is of
    another dimension than its field's (`quantity.check`), also in nested
    messages. A required Quantity field that is set is present, so `{}`
    passes the required fields and fails the quantities."""
    # Every message has FindInitializationErrors at runtime, but the
    # Message base class's type stubs only declare IsInitialized.
    missing: list[str] = getattr(message, "FindInitializationErrors")()
    if missing:
        raise ParameterError(
            f"{source}: required fields are not set: {', '.join(missing)}"
        )
    outside = outside_ranges(message)
    if outside:
        raise ParameterError(f"{source}: {'; '.join(outside)}")
    _quantities(lambda: quantity.check(message, source))


def outside_ranges(message: Message) -> list[str]:
    """What each number field of `message`, nested ones' too, that its
    options bound (`(ledare.at_least)`, `(ledare.at_most)`) holds outside
    its range, each by the field's path and what it must be, as
    `check_fields` says it; none where every one is within its range. A
    generator holds the parameters that it is called with to them too
    (`Generator._check` in ledare/schematic/schematic.py)."""
    return list(_outside(message, ""))


# The fields that may state a range: integers and doubles. A float's
# value isn't the decimal that its file says, so a value at its bound would
# fall outside it.
_BOUNDED = (
    FieldDescriptor.CPPTYPE_INT32,
    FieldDescriptor.CPPTYPE_INT64,
    FieldDescriptor.CPPTYPE_UINT32,
    FieldDescriptor.CPPTYPE_UINT64,
    FieldDescriptor.CPPTYPE_DOUBLE,
)


def _outside(message: Message, path: str) -> Iterator[str]:
    """What each number field of `message` that its options bound holds
    outside its range, by the field's path (`legs[1].units`): set, or in a
    message that is set, at its default, but for a oneof's member that
    isn't set. Raises ParameterError for a range on another kind of field."""
    descriptor = message.DESCRIPTOR
    assert descriptor is not None
    for field in descriptor.fields:
        where = f"{path}.{field.name}" if path else field.name
        options = field.GetOptions()
        least = (
            options.Extensions[parameters_pb2.at_least]
            if options.HasExtension(parameters_pb2.at_least)
            else None
        )
        most = (
            options.Extensions[parameters_pb2.at_most]
            if options.HasExtension(parameters_pb2.at_most)
            else None
        )
        bounded = least is not None or most is not None
        if bounded and field.cpp_type not in _BOUNDED:
            raise ParameterError(
                f"{descriptor.full_name}.{field.name}: (ledare.at_least) and "
                "(ledare.at_most) bound integer and double fields only"
            )
        value = getattr(message, field.name)
        if field.message_type is not None:
            if field.message_type.GetOptions().map_entry:
                continue
            if field.is_repeated:
                for index, item in enumerate(value):
                    yield from _outside(item, f"{where}[{index}]")
            elif message.HasField(field.name):
                yield from _outside(value, where)
            continue
        if not bounded:
            continue
        if field.containing_oneof is not None and not message.HasField(field.name):
            continue
        unset = field.has_presence and not message.HasField(field.name)
        values = list(enumerate(value)) if field.is_repeated else [(None, value)]
        for index, number in values:
            at = where if index is None else f"{where}[{index}]"
            said = f"{at} is {_number(number)}" + (" (not set)" if unset else "")
            # Written so that NaN, which compares false, is outside.
            if least is not None and not least <= number:
                yield f"{said}, but must be at least {_number(least)}"
            if most is not None and not number <= most:
                yield f"{said}, but must be at most {_number(most)}"


def _number(value: float) -> str:
    """A number as a file states it: an integer whole, a double in its
    shortest exact form."""
    if isinstance(value, int) or value.is_integer():
        return str(int(value))
    return repr(value)


def with_values(base: M, values: Mapping[str, object], source: str) -> M:
    """`base` with `values` merged over it, without checking its fields
    (`check_fields`): a dict that BUILD states inline, ledare_block's `parameters` or
    `requirements` on a process, as `json.encode` passes it.

    The message's descriptor maps it: a key is a field's name, a dict sets
    a message (`{"um": 6}` a `Length`) or a map, a list a repeated field's
    values, an enum's value is its name (`"PLAIN"`), and a number, a string
    or a bool a scalar of that kind (an integer for an integer field).

    A key replaces `base`'s value: a scalar's, a repeated field's values
    (`[]` empties them) and a map's entries (`{}` empties it). A dict for a
    message is merged field by field, so its `{}` changes nothing:
    `{"l": {"nm": 300}}` replaces only `l`, and within it the `um` of its
    oneof. That is how `overridden` merges a snippet, but for `[]`, as a
    snippet's `pins: []` leaves the base's values. A quantity merges whole:
    its dict states its value and its unit, of its field's dimension,
    `{"value": 125, "unit": "degC"}` (`quantity.check_values`). No value
    unsets a field; None is refused. A key that the message doesn't have,
    or a value of another kind, is an error naming `source` and the field's
    path (`tail.w.um`, `pins[1].port`).
    """
    descriptor = base.DESCRIPTOR
    assert descriptor is not None
    _check_values(values, descriptor, "", source)
    _quantities(lambda: quantity.check_values(values, type(base), source))
    merged = type(base)()
    merged.CopyFrom(base)
    try:
        # It merges as `overridden` does: a scalar or a repeated field that
        # it sets replaces the message's, and a message is merged.
        json_format.ParseDict(values, merged)
    except json_format.ParseError as error:
        # What the check leaves to it: a number out of its field's range,
        # two members of one oneof, and a map's key that its key's type
        # doesn't take.
        raise ParameterError(f"{source}: {error}") from error
    return merged


# What a scalar field takes from a dict, by the field's C++ type, which
# groups the integer and floating-point types.
_SCALARS: dict[int, tuple[tuple[type, ...], str]] = {
    FieldDescriptor.CPPTYPE_INT32: ((int,), "an integer"),
    FieldDescriptor.CPPTYPE_INT64: ((int,), "an integer"),
    FieldDescriptor.CPPTYPE_UINT32: ((int,), "an integer"),
    FieldDescriptor.CPPTYPE_UINT64: ((int,), "an integer"),
    FieldDescriptor.CPPTYPE_DOUBLE: ((int, float), "a number"),
    FieldDescriptor.CPPTYPE_FLOAT: ((int, float), "a number"),
    FieldDescriptor.CPPTYPE_BOOL: ((bool,), "True or False"),
    FieldDescriptor.CPPTYPE_STRING: ((str,), "a string"),
}


def _check_values(values: object, message: Descriptor, path: str, source: str) -> None:
    """Raises ParameterError, naming `source` and the path, unless
    `values` is a dict of `message`'s fields, each of the kind that
    `with_values` takes. json_format would take more: the fields' JSON
    names (`inputPair`), numbers as strings, a bool as a number, an enum
    by its number, None to clear a field."""
    if not isinstance(values, Mapping):
        raise ParameterError(
            f"{source}: {path or 'the values'}: a dict of "
            f"{message.full_name}'s fields, not {values!r}"
        )
    for key, value in values.items():
        field = message.fields_by_name.get(key) if isinstance(key, str) else None
        where = f"{path}.{key}" if path else str(key)
        if field is None:
            raise ParameterError(
                f"{source}: {where}: {message.full_name} has no field {key!r} "
                f"(its fields: {', '.join(message.fields_by_name)})"
            )
        entry = field.message_type
        if entry is not None and entry.GetOptions().map_entry:
            if not isinstance(value, Mapping):
                raise ParameterError(f"{source}: {where}: a dict, not {value!r}")
            for item_key, item in value.items():
                _check_value(
                    item,
                    entry.fields_by_name["value"],
                    f"{where}[{item_key!r}]",
                    source,
                )
        elif field.is_repeated:
            if not isinstance(value, list):
                raise ParameterError(f"{source}: {where}: a list, not {value!r}")
            for index, item in enumerate(value):
                _check_value(item, field, f"{where}[{index}]", source)
        else:
            _check_value(value, field, where, source)


def _check_value(
    value: object, field: FieldDescriptor, where: str, source: str
) -> None:
    """Raises ParameterError unless `value` is of the kind that `field`, or
    one of its elements, takes (see `_check_values`). A field of a
    well-known type (`google.protobuf.Duration`) or of bytes takes none:
    json_format reads those from strings in forms of their own."""
    if field.message_type is not None:
        if field.message_type.file.name.startswith("google/protobuf/"):
            raise ParameterError(
                f"{source}: {where}: a {field.message_type.full_name}, which a "
                "dict doesn't set; state it in the file"
            )
        _check_values(value, field.message_type, where, source)
        return
    if field.type == FieldDescriptor.TYPE_BYTES:
        raise ParameterError(
            f"{source}: {where}: bytes, which a dict doesn't set; state them in the file"
        )
    if field.enum_type is not None:
        names = list(field.enum_type.values_by_name)
        if not (isinstance(value, str) and value in names):
            raise ParameterError(
                f"{source}: {where}: one of {', '.join(names)}, not {value!r}"
            )
        return
    kinds, kind = _SCALARS[field.cpp_type]
    # A bool is an int in Python, but no number.
    if not isinstance(value, kinds) or (isinstance(value, bool) and bool not in kinds):
        raise ParameterError(f"{source}: {where}: {kind}, not {value!r}")


def overridden(base: M, changes: str, source: str = "changes") -> M:
    """`base` with the fields that the textproto snippet `changes` sets
    replaced, recursing into nested messages, and everything else as in
    `base`: a scalar that it sets takes its value, a repeated field (or a
    map) that it sets takes its values in place of the base's, and a
    message that it sets is merged field by field (so `l { nm: 300 }`
    replaces only `l`, and within it the `um` of its oneof), but for a
    quantity, which it sets whole, its value with its unit
    (`quantity.check_override`). The snippet is parsed on its own as a
    message of `base`'s type, strictly, as a file is (`text_format.Parse`),
    so a field that the type doesn't have is an error naming `source`, and
    so is a field that it sets twice, a singular message or extension too,
    or a second member of a oneof: a snippet sets each field once, so that
    two halves of a quantity never combine, nor a later member erases an
    earlier quantity. A repeated field's values accumulate, and a map's key
    written twice keeps its last entry, as protobuf's text format keeps it,
    which is then checked whole. The result's required fields and ranges
    are checked as `parse` checks them. A sweep's variants merge so
    over the block's parameters.

    A snippet can't clear a field: an empty message, `size {}`, leaves the
    base's fields, `pins: []` leaves the base's values, as textproto sets no
    empty list (where ledare_block's dict `{"pins": []}` empties the field;
    see `with_values`), and on a repeated field of messages `pins {}` adds
    an empty element, which then lacks its required fields. `cleared` clears
    fields, as a sweep's variant does before its snippet merges."""
    merged = replaced(base, changes, source)
    check_fields(merged, source)
    return merged


def cleared(base: M, paths: Sequence[str], source: str = "changes") -> M:
    """`base` with the fields that `paths` name cleared, each a path of
    field names joined by "." (`tail.w`): a message or a scalar unset, a
    repeated field or a map emptied, and everything else as in `base`; a
    path through a message that `base` doesn't set clears nothing. A path
    that names no field of `base`'s type, or a field inside a quantity,
    which is cleared whole, is an error naming `source`. The result's
    fields aren't checked: a snippet merged over it may set them again
    (`overridden`)."""
    result = type(base)()
    result.CopyFrom(base)
    for path in paths:
        names = path.split(".")
        descriptor = result.DESCRIPTOR
        assert descriptor is not None
        for name in names[:-1]:
            field = descriptor.fields_by_name.get(name)
            nested = None if field is None or field.is_repeated else field.message_type
            if nested is None:
                raise ParameterError(
                    f"{source}: clear {path!r}: {name} is no field of "
                    f"{descriptor.full_name} that holds one message"
                )
            if nested == quantity.Quantity.DESCRIPTOR:
                raise ParameterError(
                    f"{source}: clear {path!r}: {name} is a quantity, which is "
                    "cleared whole, its value with its unit"
                )
            descriptor = nested
        if names[-1] not in descriptor.fields_by_name:
            raise ParameterError(
                f"{source}: clear {path!r}: {descriptor.full_name} has no field "
                f"{names[-1]}"
            )
        message = result
        for name in names[:-1]:
            if not message.HasField(name):
                break
            message = getattr(message, name)
        else:
            message.ClearField(names[-1])
    return result


def replaced(base: M, changes: str, source: str = "changes") -> M:
    """`base` with the fields that `changes` sets replaced, as
    `overridden` replaces them, without checking its fields: for
    snippets that combine before they meet the parameters that they
    change (a sweep's axes). Each quantity that `changes` sets is checked
    whole and of its field's dimension, as it merges whole."""
    parsed = type(base)()
    try:
        text_format.Parse(changes, parsed)
    except text_format.ParseError as error:
        raise ParameterError(f"{source}: {error}") from error
    _quantities(lambda: quantity.check_override(parsed, source))
    merged = type(base)()
    merged.CopyFrom(base)
    _replace(merged, parsed)
    return merged


def _replace(message: Message, changes: Message) -> None:
    """Replaces the fields of `message` that `changes` sets (see
    `overridden`), its extensions too."""
    for field, value in changes.ListFields():
        if field.is_extension:
            # Every message has Extensions at runtime, but the Message base
            # class's type stubs don't declare it.
            extensions = getattr(message, "Extensions")
            if field.is_repeated:
                message.ClearExtension(field)
                extensions[field].MergeFrom(value)
            elif field.message_type is not None:
                nested = extensions[field]
                nested.SetInParent()
                _replace(nested, value)
            else:
                extensions[field] = value
        elif field.is_repeated:
            message.ClearField(field.name)
            getattr(message, field.name).MergeFrom(value)
        elif field.message_type is not None:
            nested = getattr(message, field.name)
            nested.SetInParent()
            _replace(nested, value)
        else:
            setattr(message, field.name, value)


def variant_origin(
    kind: str,
    block: str,
    path: str | None,
    values: Mapping[str, object] | None,
    variant: bool = True,
) -> str:
    """How a variant's built file names where it came from, after "The
    parameters of <the variant> on <the process>": its block's `kind`
    ("parameters" or "requirements") there, with the variant's file at
    `path` and its `values` merged over them, if it has them, as lines of a
    textproto's header. Without `variant`, the file is no variant's but
    the block's parameters at other sizes, for its tests
    (`parameters_library` in ledare/ledare.bzl)."""
    relation = "a variant of" if variant else "other sizes than"
    origin = f", {relation} {block}:\n# its block's {kind} there"
    if path:
        origin += f", with {path} merged over them"
    if values:
        origin += (
            ",\n# and these values over that"
            if path
            else ", with these values merged over them"
        )
        origin += f":\n#   {json.dumps(values)}"
    return origin + "\n"
