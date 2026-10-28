"""A block's requirements: what a use requires of it, the conditions under
which its spec measures (a load) and the limits that the spec holds the
measurements to (a delay, an energy factor, an area). A textproto per
process holds them, typed by the message that the spec declares
(`Spec[InverterParameters, InverterRequirements]`), and the spec reads them
as `self.requirements`.

The main module checks a block's requirements on a process when they are
built, its file of `requirements_files` with the values of `requirements`
merged over it (`parameters.with_values`; BUILD gives them as
`json.encode` of a Starlark dict, an argument, not a file format), so that
a misspelled field, an ill-typed value, or a required field that both
leave out, fails the build, naming the block and the process; for a block
without either, it checks that its spec needs none. It writes the
requirements that every target of the block reads,
`<name>_<pdk>_requirements.textproto`. A ledare_variant's file and values
merge over its block's built requirements on the process, the file as a
sweep's variant merges (`parameters.replaced`) and the values over that,
and may change any of them. See ic/ledare/ledare.bzl.

Usage:

    requirements --spec=module:Class [--file=<requirements.textproto>]
                 [--values=<json>] --source=<name> --out=<out.textproto>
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

from ic.ledare import parameters
from ic.ledare.spec.spec import Spec, requirements_type


class RequirementError(ValueError):
    """A requirement file that does not parse, lacks required fields,
    holds a number outside the range that its field states, or sets a unit
    without its value."""


# The unit messages, `Capacitance { farads: ... }` and the others.
_UNITS = "ic/ledare/units.proto"


def parse(
    text: str,
    spec_class: type[Spec],
    source: str,
    values: Mapping[str, object] | None = None,
    values_source: str = "values",
    base: Message | None = None,
) -> Message:
    """The requirements in `text`, a textproto of the message that
    `spec_class` declares, with `values` merged over them
    (`parameters.with_values`), checking that every required field is set
    and every bounded number within its range, also in nested messages
    (`parameters.check_fields`), and that every unit message that it sets has
    its value: `min_phase_margin {}` reads as 0 degrees, which a limit of 0
    passes or fails without a word. With `base`, a variant's block's
    requirements, `text` merges over those first, as a sweep's variant
    merges (`parameters.replaced`). Errors name `source`, or, in `values`,
    `values_source`."""
    try:
        if base is None:
            requirements = parameters.parse(
                text, requirements_type(spec_class), source, values, values_source
            )
        else:
            requirements = parameters.replaced(base, text, source)
            if values is not None:
                requirements = parameters.with_values(
                    requirements, values, values_source
                )
            parameters.check_fields(requirements, source)
    except parameters.ParameterError as error:
        raise RequirementError(str(error)) from error
    unset = _unset_units(requirements, "")
    if unset:
        raise RequirementError(f"{source}: units without a value: {', '.join(unset)}")
    return requirements


def _unset_units(message: Message, path: str) -> list[str]:
    """The paths of the unit messages that `message` sets, at any depth,
    without their value. Edition 2023's fields have explicit presence, so
    a unit's value is set if it is present, 0 included."""
    unset: list[str] = []
    for field, value in message.ListFields():
        kind = field.message_type
        if kind is None or kind.GetOptions().map_entry:
            continue
        items = list(value) if field.is_repeated else [value]
        for index, item in enumerate(items):
            name = path + field.name + (f"[{index}]" if field.is_repeated else "")
            if kind.file.name == _UNITS:
                if not item.ListFields():
                    unset.append(name)
            else:
                unset += _unset_units(item, name + ".")
    return unset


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
