"""A block's requirements: what a use requires of it, the conditions under
which its spec measures (a load) and the limits that the spec holds the
measurements to (a delay, an energy factor, an area). A textproto per
process holds them, typed by the message that the spec declares
(`Spec[InverterParameters, InverterRequirements]`), and the spec reads them
as `self.requirements`.

The main module checks a block's requirement file when it is built
(`ledare_block`'s `requirements_files`), so that a misspelled field, or a
required one that the file leaves out, fails the build, naming the block
and the process; for a block without one, it checks that its spec needs
none. It writes the requirements that every target of the block reads,
`<name>_<pdk>_requirements.textproto`. See ic/ledare/ledare.bzl.

Usage:

    requirements --spec=module:Class [--file=<requirements.textproto>]
                 --source=<name> --out=<out.textproto>
"""

from __future__ import annotations

import argparse
import importlib
import sys
from collections.abc import Sequence
from pathlib import Path

from google.protobuf import text_format
from google.protobuf.message import Message

from ic.ledare import parameters
from ic.ledare.spec.spec import Spec, requirements_type


class RequirementError(ValueError):
    """A requirement file that does not parse, lacks required fields, or
    sets a unit without its value."""


# The unit messages, `Capacitance { farads: ... }` and the others.
_UNITS = "ic/ledare/units.proto"


def parse(text: str, spec_class: type[Spec], source: str) -> Message:
    """The requirements in `text`, a textproto of the message that
    `spec_class` declares, checking that every required field is set, also
    in nested messages, and that every unit message that it sets has its
    value: `min_phase_margin {}` reads as 0 degrees, which a limit of 0
    passes or fails without a word. Errors name `source`."""
    try:
        requirements = parameters.parse(text, requirements_type(spec_class), source)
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


def read(spec_class: type[Spec], path: Path | None, source: str) -> Message:
    """The requirements in the file at `path`, as `parse` reads them; with
    no file, as an empty one, which only a message without required fields,
    such as NoRequirements, accepts."""
    if path is None:
        return parse("", spec_class, f"{source}, which has no requirement file")
    return parse(path.read_text(), spec_class, f"{source} ({path})")


def write(requirements: Message, path: str | None, source: str) -> str:
    """The requirements that the targets of `source` read: `requirements`
    as textproto, headed by where they came from, the file at `path`, or
    none."""
    descriptor = requirements.DESCRIPTOR
    assert descriptor is not None
    origin = (
        f"checked from\n# {path}, whose comments say what each value is"
        if path
        else "which has no requirement file"
    )
    header = (
        f"# proto-file: {descriptor.file.name}\n"
        f"# proto-message: {descriptor.full_name}\n"
        "#\n"
        f"# The requirements of {source}, {origin}\n"
        "# (ledare_block's `requirements_files`).\n\n"
    )
    return header + text_format.MessageToString(requirements)


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--spec", required=True)
    # Without one, the block has none (see `read`).
    parser.add_argument("--file")
    parser.add_argument("--source", required=True)
    parser.add_argument("--out", required=True)
    args = parser.parse_args(argv)
    module_name, _, attribute = args.spec.partition(":")
    spec_class = getattr(importlib.import_module(module_name), attribute)
    if not (isinstance(spec_class, type) and issubclass(spec_class, Spec)):
        raise TypeError(f"{args.spec} is not a Spec")
    try:
        requirements = read(
            spec_class, Path(args.file) if args.file else None, args.source
        )
    except RequirementError as error:
        print(error, file=sys.stderr)
        return 1
    Path(args.out).write_text(write(requirements, args.file, args.source))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
