"""Writes a block's parameters on a process as its targets use them,
`<name>_<pdk>_parameters.txtpb`: the process's parameter file, with
the values of ledare_block's `parameters` for the process merged over it
(`parameters.with_values`), or the values alone where the block has no
file there, or the file alone, written again, where it states no values,
so that an edit of the file that changes no value, as a comment's, writes
the same text and reruns nothing that reads it; and for a parent, each
field that its `children` names filled in from that child's built
parameters on the process.

For a ledare_variant, its block's built parameters on the process come
first: the variant's file there merges over them, as a sweep's variant
merges (`parameters.replaced`), and its values over that, and then the
block's children's fields are filled in from the children, which BUILD
passes as the block's. A variant may not set those fields, and outside
its block's package it may set only the fields that the block exposes,
`[(ledare.variant) = true]` on the fields of its parameters message.

BUILD gives the values as `json.encode` of a Starlark dict, an argument of
this action, not a file format. They are checked against the block's
parameters message when the file is built, so that a misspelled or
ill-typed field fails the build, naming the block, the process and the
field's path. See ic/ledare/ledare.bzl.

A child's field is the child's whole parameters, so the parent's file and
values can't set it: a parent that does fails, naming the field and the
child. The required fields and the ranges (parameters.check_fields) are
checked once the children's are in.

Usage:

    merged_parameters --generator=module:generator [--file=<textproto>]
                      --values=<json> --source=<name> --out=<out.txtpb>
                      [--child=<field>|<target>|<module:generator>|<textproto> ...]

and for a variant, with its block's children as `--child`:

    merged_parameters ... --variant-of=<block's target> --base=<textproto>
                      [--exposed-by=<the target of the message's block>]
"""

from __future__ import annotations

import argparse
import json
import sys
from collections.abc import Mapping, Sequence
from dataclasses import dataclass
from pathlib import Path

from google.protobuf import text_format
from google.protobuf.descriptor import FieldDescriptor
from google.protobuf.message import Message

from ic.ledare import child as child_lib
from ic.ledare import parameters, parameters_pb2
from ic.ledare.child import Child


@dataclass(frozen=True)
class Variant:
    """What a variant's parameters merge over, and what they may set: its
    block's target, as BUILD names it, and the block's built parameters on
    the process, at `path`, whose text is `text`; and, if the variant is in
    another package than the block whose parameters message it is, that
    block's target, `exposed_by`, as it may then set only the fields that
    the block exposes."""

    block: str
    path: str
    text: str
    exposed_by: str | None


def exposed(message_type: type[Message]) -> list[str]:
    """The fields of `message_type`, a block's parameters message, that a
    variant in another package may set: those with
    `[(ledare.variant) = true]`.

    Raises ParameterError for a oneof whose members are exposed unalike:
    setting an exposed member would clear an unexposed one."""
    descriptor = message_type.DESCRIPTOR
    assert descriptor is not None
    names = [
        entry.name
        for entry in descriptor.fields
        if entry.GetOptions().Extensions[parameters_pb2.variant]
    ]
    for oneof in descriptor.oneofs:
        members = [entry.name for entry in oneof.fields]
        some = [name for name in members if name in names]
        if some and len(some) != len(members):
            raise parameters.ParameterError(
                f"{descriptor.full_name}: the members of its oneof {oneof.name} "
                f"are exposed unalike ({', '.join(some)}, not "
                f"{', '.join(name for name in members if name not in names)}): a "
                "variant that set one would clear the other, so all or none "
                "has [(ledare.variant) = true]"
            )
    return names


def merged(
    message_type: type[Message],
    text: str,
    path: str | None,
    values: Mapping[str, object],
    source: str,
    children: Sequence[Child] = (),
    variant: Variant | None = None,
) -> Message:
    """The parameters of `source`: the file at `path`, whose text is
    `text` (or none, if `path` is None), with `values` merged over it and
    the fields of `children` filled in, checked against `message_type`.
    For a variant, the file and the values merge over its block's
    parameters, and may set only what `variant` allows, and `children` are
    its block's, whose fields the block's parameters have."""
    origin = f"{source} ({path})" if path else source
    values_source = f"{source}, parameters"
    if variant is None:
        result = parameters.parse(
            text, message_type, origin, values, values_source, checked=False
        )
    else:
        base = parameters.parse(variant.text, message_type, variant.path)
        result = parameters.with_values(
            parameters.replaced(base, text, origin), values, values_source
        )
        own = parameters.replaced(message_type(), text, origin)
        for field, _ in own.ListFields():
            _check_settable(message_type, field, origin, variant, children)
        descriptor = message_type.DESCRIPTOR
        assert descriptor is not None
        for name in values:
            field = descriptor.fields_by_name[name]
            _check_settable(message_type, field, values_source, variant, children)
        # The block's, which the children fill in again, alike.
        for child in children:
            result.ClearField(child.field)
    for child in children:
        _fill(result, child, source)
    parameters.check_fields(result, origin)
    return result


def _check_settable(
    message_type: type[Message],
    field: FieldDescriptor,
    where: str,
    variant: Variant,
    children: Sequence[Child],
) -> None:
    """Raises ParameterError, naming `where` and the field, unless the
    variant may set `field` of its block's parameters: no child's of the
    block, and outside the block's package, one that it exposes. An
    extension is judged by its own `(ledare.variant)`, and named by its full
    name, as text names it, `[pkg.extension]`, never by its short name,
    which a field of the message may share."""
    if field.is_extension:
        name = f"[{field.full_name}]"
        exposed_itself = field.GetOptions().Extensions[parameters_pb2.variant]
        if variant.exposed_by is not None and not exposed_itself:
            raise parameters.ParameterError(
                f"{where}: {name}: {variant.exposed_by} doesn't expose it to "
                "variants in other packages, which may set only the fields and "
                "extensions with [(ledare.variant) = true]; a variant in its "
                "package may set any"
            )
        return
    name = field.name
    for child in children:
        if child.field == name:
            raise parameters.ParameterError(
                f"{where}: {name}: the field is {child.target}'s parameters, "
                f"which the build fills in from {variant.block}'s children, so "
                "a variant can't set it"
            )
    allowed = exposed(message_type)
    if variant.exposed_by is not None and name not in allowed:
        descriptor = message_type.DESCRIPTOR
        assert descriptor is not None
        raise parameters.ParameterError(
            f"{where}: {name}: {variant.exposed_by} doesn't expose it to variants "
            f"in other packages, which may set only the fields of "
            f"{descriptor.full_name} with [(ledare.variant) = true] "
            f"({', '.join(allowed) or 'it has none'}); a variant in its "
            "package may set any"
        )


def _fill(result: Message, child: Child, source: str) -> None:
    """Sets `child`'s field of `result` to its parameters, after checking
    that the field is a message of the type that its generator takes, and
    that the parent doesn't set it itself."""
    descriptor = result.DESCRIPTOR
    assert descriptor is not None
    where = f"{source}, children: {child.field}"
    field = descriptor.fields_by_name.get(child.field)
    if field is None:
        raise parameters.ParameterError(
            f"{where}: {descriptor.full_name} has no field {child.field!r} "
            f"(its fields: {', '.join(descriptor.fields_by_name)})"
        )
    if field.message_type is None or field.is_repeated:
        raise parameters.ParameterError(
            f"{where}: a child fills in a field that is one message, its "
            f"parameters, not {'a repeated field or a map' if field.is_repeated else 'a scalar'}"
        )
    taken = child.generator.parameters_type.DESCRIPTOR
    assert taken is not None
    if field.message_type.full_name != taken.full_name:
        raise parameters.ParameterError(
            f"{where}: a {field.message_type.full_name}, but {child.target}'s "
            f"generator, {child.reference}, takes {taken.full_name}"
        )
    if result.HasField(child.field):
        raise parameters.ParameterError(
            f"{where}: the field is {child.target}'s parameters, which the build "
            "fills in from its target, so the parent's parameter file and "
            "`parameters` can't set it"
        )
    nested = getattr(result, child.field)
    # An empty message too is set, as a required field must be.
    nested.SetInParent()
    nested.CopyFrom(child.parameters)


def write(
    result: Message,
    path: str | None,
    values: Mapping[str, object],
    source: str,
    children: Sequence[Child] = (),
    variant: Variant | None = None,
) -> str:
    """The textproto of `result`, headed by where it came from: the file at
    `path`, or none, `values`, and the targets of `children`; for a
    variant, its block's parameters first."""
    descriptor = result.DESCRIPTOR
    assert descriptor is not None
    header = (
        f"# proto-file: {descriptor.file.name}\n"
        f"# proto-message: {descriptor.full_name}\n"
        "#\n"
    )
    if variant is not None:
        origin = parameters.variant_origin("parameters", variant.block, path, values)
        header += f"# The parameters of {source}{origin}"
        if children:
            header += "# and its block's children's filled in from their targets:\n"
            header += "".join(
                f"#   {child.field}: {child.target}\n" for child in children
            )
        return header + "\n" + text_format.MessageToString(result)
    if not children:
        if path and not values:
            # The file, written again, so that an edit of it that changes
            # no value writes the same text.
            header += f"# The parameters of {source}: {path}\n\n"
            return header + text_format.MessageToString(result)
        origin = (
            f": {path},\n# with these values merged over it"
            if path
            else ", which has no parameter file:\n# these values"
        )
        header += f"# The parameters of {source}{origin}:\n#   {json.dumps(values)}\n\n"
        return header + text_format.MessageToString(result)
    header += f"# The parameters of {source}" + (
        f": {path}" if path else ", which has no parameter file"
    )
    if values:
        header += (
            f",\n# with these values merged over it:\n#   {json.dumps(values)}\n# and"
        )
    else:
        header += ",\n# with"
    header += " its children's filled in from their targets:\n" + "".join(
        f"#   {child.field}: {child.target}\n" for child in children
    )
    return header + "\n" + text_format.MessageToString(result)


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--generator", required=True)
    # Without one, the values are all the block's parameters on the process.
    parser.add_argument("--file")
    parser.add_argument("--values", required=True)
    parser.add_argument("--source", required=True)
    parser.add_argument("--out", required=True)
    parser.add_argument("--child", action="append", default=[])
    # For a variant: its block's target and built parameters on the
    # process, which the file and the values merge over, and, if the
    # variant is outside the package of the block whose parameters message
    # it is, that block's target; its `--child`s are the block's children.
    parser.add_argument("--variant-of")
    parser.add_argument("--base")
    parser.add_argument("--exposed-by")
    args = parser.parse_args(argv)
    if (args.variant_of is None) != (args.base is None):
        parser.error("--variant-of and --base go together")
    generator = child_lib.generator(args.generator)
    values = json.loads(args.values)
    text = Path(args.file).read_text() if args.file else ""
    variant = None
    if args.variant_of is not None:
        variant = Variant(
            args.variant_of, args.base, Path(args.base).read_text(), args.exposed_by
        )
    try:
        children = [child_lib.parse(argument) for argument in args.child]
        result = merged(
            generator.parameters_type,
            text,
            args.file,
            values,
            args.source,
            children,
            variant,
        )
    except parameters.ParameterError as error:
        print(error, file=sys.stderr)
        return 1
    Path(args.out).write_text(
        write(result, args.file, values, args.source, children, variant)
    )
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
