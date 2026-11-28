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
from google.protobuf.descriptor import Descriptor
from google.protobuf.message import Message

from ledare import _parameters, parameters
from ledare import child as child_lib
from ledare.child import Child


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


def _descriptor_of(message_type: type[Message]) -> Descriptor:
    descriptor = message_type.DESCRIPTOR
    assert descriptor is not None
    return descriptor


def exposed(message_type: type[Message]) -> list[str]:
    """The fields of `message_type`, a block's parameters message, that a
    variant in another package may set: those with
    `[(ledare.variant) = true]`.

    Raises ParameterError for a oneof whose members are exposed unalike:
    setting an exposed member would clear an unexposed one."""
    descriptor = _descriptor_of(message_type)
    fds = parameters._descriptor_sets((descriptor,))
    try:
        return _parameters.exposed_fields(fds, descriptor.full_name)
    except ValueError as error:
        raise parameters.ParameterError(str(error)) from None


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
    descriptor = _descriptor_of(message_type)
    origin = f"{source} ({path})" if path else source

    base_msg: Message | None = None
    if variant is not None:
        base_msg = parameters.parse(variant.text, message_type, variant.path)

    own = message_type()
    try:
        text_format.Parse(text, own)
    except text_format.ParseError as error:
        raise parameters.ParameterError(f"{origin}: {error}") from error

    descriptors: list[Descriptor] = [descriptor]
    messages: list[Message] = [own]
    if base_msg is not None:
        messages.append(base_msg)
    child_args: list[tuple[str, str, str | None, str, bytes]] = []
    for child in children:
        child_desc = _descriptor_of(child.generator.parameters_type)
        descriptors.append(child_desc)
        messages.append(child.parameters)
        child_args.append(
            (
                child.field,
                child.target,
                child.reference,
                child_desc.full_name,
                child.parameters.SerializePartialToString(),
            )
        )

    variant_arg: tuple[str, str, bytes, str | None] | None = (
        None
        if variant is None or base_msg is None
        else (
            variant.block,
            variant.path,
            base_msg.SerializePartialToString(),
            variant.exposed_by,
        )
    )

    fds = parameters._descriptor_sets(descriptors, messages)
    try:
        raw = _parameters.merge_parameters(
            fds,
            descriptor.full_name,
            own.SerializePartialToString(),
            path,
            values,
            source,
            child_args,
            variant_arg,
        )
    except ValueError as error:
        raise parameters.ParameterError(str(error)) from None

    result = message_type()
    result.ParseFromString(raw)
    return result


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
