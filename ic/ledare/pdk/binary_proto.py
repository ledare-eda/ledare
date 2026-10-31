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
(`ledare.Signoff`).

    binary_proto --message=<module>.<Message> --source=<path in the
        repository> <textproto> <out>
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

from ic.ledare.pdk import pdk_pb2

# The error of a field that `DescriptorSignoff` doesn't have.
_NOT_IN_DESCRIPTOR = re.compile(
    r'^Message type "ledare\.DescriptorSignoff" has no field named "(\w+)"'
)


def _signoff_file(descriptor: str) -> str:
    """The sign-off file beside the descriptor at path `descriptor`."""
    return Path(descriptor).name.removesuffix(".textproto") + "_signoff.textproto"


def _descriptor(signoff: str) -> str:
    """The descriptor beside the sign-off file at path `signoff`."""
    return Path(signoff).name.removesuffix("_signoff.textproto") + ".textproto"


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
        help="the message's class, by its module: ic.ledare.pdk.pdk_pb2.Pdk",
    )
    parser.add_argument(
        "--source",
        required=True,
        help="the textproto's path in the repository, which errors name",
    )
    parser.add_argument("textproto")
    parser.add_argument("out")
    args = parser.parse_args(argv)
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
    descriptor = message.DESCRIPTOR
    assert descriptor is not None
    if descriptor.full_name == "ledare.Signoff":
        misplaced = _misplaced(message, text, args.source)
        if misplaced:
            print("\n".join(misplaced), file=sys.stderr)
            return 1
    Path(args.out).write_bytes(message.SerializeToString(deterministic=True))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
