"""Compiles a PDK's textproto, its descriptor or its sign-off file, to the
binary serialization that programs load (`pdk.load`, `signoff.load`), so
that an edit that changes no answer, as a comment's, reruns this action
alone: it writes the same bytes, deterministically, and so no action that
reads them runs again (decisions/pdks_and_tools.md, "A PDK's descriptor
and sign-off file are compiled to binary protos, ...").

A file that doesn't parse fails here, naming it as a human edits it, with
the line and the column. So does a hazard answered in the wrong file, with
where to answer it: one that only checks read in the descriptor, which has
no field for it (`DescriptorSignoff` in pdk.proto), and one that programs
which draw or simulate read, `DescriptorSignoff`'s, in the sign-off file
(`ledare.Signoff`). So does a figure, a quantity, without its value or its
unit, or in a unit of another dimension than its field states
(quantity.py's `check`), naming the file and the field's path, so that no
program reads a PDK's figure that its file states wrongly
(decisions/pdks_and_tools.md, "A PDK's figures are quantities, ...").
So does an answer without a figure that it requires (`_REQUIRED`), which
its check would otherwise read only when it measures.

With --split, each message of a repeated field goes to a file of its own,
by its key, as a PDK's estimates do (`<pdk>_estimates.txtpb`, one binary
per estimate, so that an edit of one reruns its readers alone): `out` then
marks that the file was checked, and the file's keys must be the parts'
alone, each once, as `--parts-from` names them.

    binary_proto --message=<module>.<Message> --source=<path in the
        repository> [--split=<field>.<key> --parts-from=<where>
        --part=<key>=<out> ...] <textproto> <out>
"""

from __future__ import annotations

import argparse
import importlib
import re
import sys
from collections.abc import Sequence
from pathlib import Path

from google.protobuf import text_format
from google.protobuf.message import Message

from ledare.pdk import pdk_pb2
from ledare.quantity import quantity

# The error of a field that `DescriptorSignoff` doesn't have.
_NOT_IN_DESCRIPTOR = re.compile(
    r'^Message type "ledare\.DescriptorSignoff" has no field named "(\w+)"'
)


# Of each message, by its full name, the figures that an answer of it
# requires where it sets the field before them: a quantity has presence, so
# that one left out is told apart from 0, and a check reads it only when it
# measures, after layouts are drawn.
_REQUIRED: dict[str, tuple[tuple[str, ...], ...]] = {
    "ledare.Signoff": (("high_voltage_wells", "limits", "above"),),
}


def _missing(message: Message, source: str) -> list[str]:
    """Each figure of `_REQUIRED` that `message`, parsed from `source`,
    leaves out though it sets the field that holds it."""
    descriptor = message.DESCRIPTOR
    assert descriptor is not None
    found = []
    for path in _REQUIRED.get(descriptor.full_name, ()):
        holder = message
        for name in path[:-1]:
            if not holder.HasField(name):
                break
            holder = getattr(holder, name)
        else:
            if not holder.HasField(path[-1]):
                found.append(f"{source}: {'.'.join(path)} is required")
    return found


def _signoff_file(descriptor: str) -> str:
    """The sign-off file beside the descriptor at path `descriptor`."""
    return Path(descriptor).name.removesuffix(".txtpb") + "_signoff.txtpb"


def _descriptor(signoff: str) -> str:
    """The descriptor beside the sign-off file at path `signoff`."""
    return Path(signoff).name.removesuffix("_signoff.txtpb") + ".txtpb"


def _misplaced(message: Message, text: str, source: str) -> list[str]:
    """Each hazard that `message`, a sign-off file's `Signoff` parsed from
    `text`, answers though the descriptor holds it, with its line."""
    held = pdk_pb2.DescriptorSignoff.DESCRIPTOR
    assert held is not None
    found = []
    for field, _ in message.ListFields():
        if field.name not in held.fields_by_name:
            continue
        at = re.search(rf"^{field.name}\s*[{{:]", text, re.M)
        line = text.count("\n", 0, at.start()) + 1 if at else 0
        where = f"{source}:{line}:1" if line else source
        found.append(
            f"{where}: answers {field.name}, which programs that draw or "
            f"simulate read: answer it in {_descriptor(source)}"
        )
    return found


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument(
        "--message",
        required=True,
        help="the message's class, by its module: ledare.pdk.pdk_pb2.Pdk",
    )
    parser.add_argument(
        "--source",
        required=True,
        help="the textproto's path in the repository, which errors name",
    )
    parser.add_argument(
        "--split",
        help="the repeated field whose messages each go to a file of their "
        "own, and the key that names them: estimates.name",
    )
    parser.add_argument(
        "--parts-from",
        default="the build",
        help="what names the parts, which an error of a key names: "
        "ESTIMATES in ledare/listing.bzl for <pdk>",
    )
    parser.add_argument(
        "--part",
        action="append",
        default=[],
        help="with --split, <key>=<out>: where the message of that key goes",
    )
    parser.add_argument("textproto")
    parser.add_argument("out")
    args = parser.parse_args(argv)
    if args.part and not args.split:
        parser.error("--part goes with --split")
    module, _, name = args.message.rpartition(".")
    message = getattr(importlib.import_module(module), name)()
    text = Path(args.textproto).read_text()
    try:
        text_format.Parse(text, message)
    except text_format.ParseError as error:
        line, column = error.GetLine(), error.GetColumn()
        reason = str(error)
        if line is not None:
            # Without the position, which str() puts before the message.
            reason = reason.split(" : ", 1)[-1]
            where = f"{args.source}:{line}:{column}"
        else:
            where = args.source
        hazard = _NOT_IN_DESCRIPTOR.match(reason)
        if hazard:
            reason += (
                f" The descriptor answers only the hazards that programs "
                f"which draw or simulate read (`DescriptorSignoff` in "
                f"pdk.proto): answer {hazard.group(1)} in "
                f"{_signoff_file(args.source)}."
            )
        print(f"{where}: {reason}", file=sys.stderr)
        return 1
    try:
        quantity.check(message, args.source)
    except quantity.QuantityError as error:
        print(error, file=sys.stderr)
        return 1
    missing = _missing(message, args.source)
    if missing:
        print("\n".join(missing), file=sys.stderr)
        return 1
    descriptor = message.DESCRIPTOR
    assert descriptor is not None
    if descriptor.full_name == "ledare.Signoff":
        misplaced = _misplaced(message, text, args.source)
        if misplaced:
            print("\n".join(misplaced), file=sys.stderr)
            return 1
    if args.split:
        return _split(message, text, args)
    Path(args.out).write_bytes(message.SerializeToString(deterministic=True))
    return 0


def _split(message: Message, text: str, args: argparse.Namespace) -> int:
    """Writes each message of `args.split`'s field of `message`, parsed
    from `text`, to its part's file, by its key, and marks `args.out`;
    or prints why the file's keys aren't the parts', each once, and
    returns 1."""
    field, _, key = args.split.partition(".")
    parts = dict(part.split("=", 1) for part in args.part)
    found: dict[str, Message] = {}
    problems: list[str] = []

    seen: dict[str, int] = {}

    def where(name: str) -> str:
        """Where the file names `name` for the time that `seen` counts."""
        pattern = rf'(?<![\w.]){key}\s*:\s*"{re.escape(name)}"'
        at = list(re.finditer(pattern, text))[seen[name] - 1 :][:1]
        line = text.count("\n", 0, at[0].start()) + 1 if at else 0
        return f"{args.source}:{line}:1" if line else args.source

    for part in getattr(message, field):
        name = getattr(part, key)
        seen[name] = seen.get(name, 0) + 1
        if name in found:
            problems.append(f"{where(name)}: {name}, a second time")
        elif name not in parts:
            problems.append(
                f"{where(name)}: {name or f'one without a {key}'}, which "
                f"{args.parts_from} doesn't name"
            )
        found[name] = part
    problems += [
        f"{args.source}: has no {name}, which {args.parts_from} names"
        for name in sorted(set(parts) - set(found))
    ]
    if problems:
        print("\n".join(problems), file=sys.stderr)
        return 1
    for name, out in parts.items():
        Path(out).write_bytes(found[name].SerializeToString(deterministic=True))
    Path(args.out).write_bytes(b"")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
