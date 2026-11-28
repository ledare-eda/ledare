"""A block's requirements: what a use requires of it, the conditions under
which its spec measures (a load) and the limits that the spec holds the
measurements to (a delay, an energy factor, an area). A textproto per
process holds them, typed by the message that the spec declares
(`Spec[MyParameters, MyRequirements]`), and the spec reads them
as `self.requirements`.

A use's requirements state where its chip runs for its lifetime in a
field of type `ledare.Lifetime`, of any name, which `lifetime`
finds by its type for the checks that read it: the electromigration test
and the children test's `cooler`.

Usage:

    requirements --spec=module:Class [--file=<requirements.txtpb>]
                 [--values=<json>] --source=<name> --out=<out.txtpb>
                 [--variant-of=<block's target> --base=<textproto>]
"""

from __future__ import annotations

import argparse
import importlib
import json
import sys
from collections.abc import Mapping, Sequence
from pathlib import Path

from google.protobuf import text_format
from google.protobuf.message import Message

from ledare import _parameters, parameters
from ledare.parameters_pb2 import Lifetime
from ledare.spec.spec import Spec, requirements_type


class RequirementError(ValueError):
    """A requirement file that does not parse, lacks required fields,
    holds a number outside the range that its field states, or holds a
    quantity without its value or its unit, or one that its field doesn't
    take; or
    requirements that state no lifetime where a check needs one
    (`lifetime`)."""


def parse(
    text: str,
    spec_class: type[Spec],
    source: str,
    values: Mapping[str, object] | None = None,
    values_source: str = "values",
    base: Message | None = None,
) -> Message:
    """The requirements in `text`, a textproto of the message that
    `spec_class` declares, with `values` merged over them, checking that
    every required field is set, every bounded number within its range,
    and every quantity has its value and its unit of its field's dimension.
    With `base`, a variant's block's requirements, `text` merges over those
    first. Errors name `source`, or, in `values`, `values_source`."""
    message_type: type[Message] = (
        requirements_type(spec_class) if base is None else type(base)
    )
    parsed = message_type()
    try:
        text_format.Parse(text, parsed)
    except text_format.ParseError as error:
        raise RequirementError(f"{source}: {error}") from error
    descriptor = message_type.DESCRIPTOR
    assert descriptor is not None
    messages: tuple[Message, ...] = (parsed,) if base is None else (parsed, base)
    fds = parameters._descriptor_sets((descriptor,), messages)
    try:
        raw = _parameters.merge_requirements(
            fds,
            descriptor.full_name,
            parsed.SerializePartialToString(),
            source,
            values,
            values_source,
            None if base is None else base.SerializePartialToString(),
            None,
        )
    except ValueError as error:
        raise RequirementError(str(error)) from None
    result = message_type()
    result.ParseFromString(raw)
    return result


def _full_name(message: type[Message]) -> str:
    descriptor = message.DESCRIPTOR
    assert descriptor is not None
    return descriptor.full_name


# The full name of the message in which a use's requirements state where its
# chip runs for its lifetime, its junction temperature and its supplies,
# which the electromigration and voltage checks and the children test find
# by its type (`lifetime`).
LIFETIME = _full_name(Lifetime)


def lifetime(requirements: Message, target: str, pdk: str) -> Lifetime:
    """The use's `ledare.Lifetime`, found by its type among the
    top-level fields of its requirements message, never by a field's
    name. Raises RequirementError, naming the target, the PDK and the
    field, for none, two, one that the use's file doesn't set, one that
    leaves out the temperature or the supplies, or one whose temperature
    doesn't convert to `"degC"`."""
    descriptor = requirements.DESCRIPTOR
    assert descriptor is not None
    fds = parameters._descriptor_sets((descriptor,), (requirements,))
    try:
        raw = _parameters.extract_lifetime(
            fds,
            descriptor.full_name,
            requirements.SerializePartialToString(),
            target,
            pdk,
        )
    except ValueError as error:
        raise RequirementError(str(error)) from None
    found = Lifetime()
    found.ParseFromString(raw)
    return found


def read(
    spec_class: type[Spec],
    path: Path | None,
    source: str,
    values: Mapping[str, object] | None = None,
    base: Path | None = None,
) -> Message:
    """The requirements in the file at `path`, with `values` merged over
    them, as `parse` reads them; with no file, as an empty one, which only
    a message without required fields, such as NoRequirements, accepts
    without values. With `base`, the built requirements of a variant's
    block, the file and the values merge over those."""
    values_source = f"{source}, requirements"
    built = None if base is None else parse(base.read_text(), spec_class, str(base))
    if path is None:
        return parse(
            "",
            spec_class,
            f"{source}, which has no requirement file",
            values,
            values_source,
            built,
        )
    return parse(
        path.read_text(),
        spec_class,
        f"{source} ({path})",
        values,
        values_source,
        built,
    )


def write(
    requirements: Message,
    path: str | None,
    source: str,
    values: Mapping[str, object] | None = None,
    variant_of: str | None = None,
) -> str:
    """The requirements that the targets of `source` read: `requirements`
    as textproto, headed by where they came from, the file at `path`, or
    none, and `values`; for a variant of the block `variant_of`, the
    block's requirements first."""
    descriptor = requirements.DESCRIPTOR
    assert descriptor is not None
    if variant_of is not None:
        origin = parameters.variant_origin("requirements", variant_of, path, values)
        return (
            f"# proto-file: {descriptor.file.name}\n"
            f"# proto-message: {descriptor.full_name}\n"
            "#\n"
            f"# The requirements of {source}{origin}\n"
        ) + text_format.MessageToString(requirements)
    origin = (
        f"checked from\n# {path}, whose comments say what each value is"
        if path
        else "which has no requirement file"
    )
    merged = "."
    if values is not None:
        how = (
            "with ledare_block's\n# `requirements` merged over it"
            if path
            else "and its values are\n# ledare_block's `requirements`"
        )
        merged = f", {how}:\n#   {json.dumps(values)}"
    header = (
        f"# proto-file: {descriptor.file.name}\n"
        f"# proto-message: {descriptor.full_name}\n"
        "#\n"
        f"# The requirements of {source}, {origin}\n"
        f"# (ledare_block's `requirements_files`){merged}\n\n"
    )
    return header + text_format.MessageToString(requirements)


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--spec", required=True)
    # Without one, the block has none (see `read`).
    parser.add_argument("--file")
    # ledare_block's `requirements` for the process, json.encode of a dict.
    parser.add_argument("--values")
    parser.add_argument("--source", required=True)
    parser.add_argument("--out", required=True)
    # For a variant: its block's target and built requirements on the
    # process, which the file and the values merge over.
    parser.add_argument("--variant-of")
    parser.add_argument("--base")
    args = parser.parse_args(argv)
    if (args.variant_of is None) != (args.base is None):
        parser.error("--variant-of and --base go together")
    module_name, _, attribute = args.spec.partition(":")
    spec_class = getattr(importlib.import_module(module_name), attribute)
    if not (isinstance(spec_class, type) and issubclass(spec_class, Spec)):
        raise TypeError(f"{args.spec} is not a Spec")
    values = None if args.values is None else json.loads(args.values)
    try:
        requirements = read(
            spec_class,
            Path(args.file) if args.file else None,
            args.source,
            values,
            Path(args.base) if args.base else None,
        )
    except RequirementError as error:
        print(error, file=sys.stderr)
        return 1
    Path(args.out).write_text(
        write(requirements, args.file, args.source, values, args.variant_of)
    )
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
