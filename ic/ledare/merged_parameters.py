"""Writes a block's parameters on a process as its targets use them,
`<name>_<pdk>_parameters.textproto`: the process's parameter file, with
the values of ledare_block's `parameters` for the process merged over it
(`parameters.with_values`), or the values alone where the block has no
file there; and for a parent, each field that its `children` names filled
in from that child's built parameters on the process.

BUILD gives the values as `json.encode` of a Starlark dict, an argument of
this action, not a file format. They are checked against the block's
parameters message when the file is built, so that a misspelled or
ill-typed field fails the build, naming the block, the process and the
field's path. See ic/ledare/ledare.bzl.

A child's field is the child's whole parameters, so the parent's file and
values can't set it: a parent that does fails, naming the field and the
child. The required fields are checked once the children's are in.

Usage:

    merged_parameters --generator=module:generator [--file=<textproto>]
                      --values=<json> --source=<name> --out=<out.textproto>
                      [--child=<field>|<target>|<module:generator>|<textproto> ...]
"""

from __future__ import annotations

import argparse
import json
import sys
from collections.abc import Mapping, Sequence
from pathlib import Path

from google.protobuf import text_format
from google.protobuf.message import Message

from ic.ledare import child as child_lib
from ic.ledare import parameters
from ic.ledare.child import Child


def merged(
    message_type: type[Message],
    text: str,
    path: str | None,
    values: Mapping[str, object],
    source: str,
    children: Sequence[Child] = (),
) -> Message:
    """The parameters of `source`: the file at `path`, whose text is
    `text` (or none, if `path` is None), with `values` merged over it and
    the fields of `children` filled in, checked against `message_type`."""
    origin = f"{source} ({path})" if path else source
    result = parameters.parse(
        text, message_type, origin, values, f"{source}, parameters", required=False
    )
    for child in children:
        _fill(result, child, source)
    parameters.check_required(result, origin)
    return result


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
) -> str:
    """The textproto of `result`, headed by where it came from: the file at
    `path`, or none, `values`, and the targets of `children`."""
    descriptor = result.DESCRIPTOR
    assert descriptor is not None
    header = (
        f"# proto-file: {descriptor.file.name}\n"
        f"# proto-message: {descriptor.full_name}\n"
        "#\n"
    )
    if not children:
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
    args = parser.parse_args(argv)
    generator = child_lib.generator(args.generator)
    values = json.loads(args.values)
    text = Path(args.file).read_text() if args.file else ""
    try:
        children = [child_lib.parse(argument) for argument in args.child]
        result = merged(
            generator.parameters_type, text, args.file, values, args.source, children
        )
    except parameters.ParameterError as error:
        print(error, file=sys.stderr)
        return 1
    Path(args.out).write_text(write(result, args.file, values, args.source, children))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
