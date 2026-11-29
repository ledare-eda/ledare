# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Writes the part of a compiled estimate (`PdkEstimate`, estimates.proto)
that a program reads, deterministically: the fields of `--keep`, without
those of `--clear`. So that an edit of what the program doesn't read, as
an estimate's citations, reruns this action alone, whose output stays the
same, and none of the program's (decisions/pdks_and_tools.md, "A program
reads the part of a PDK's file that it needs, ...").

    estimate_part --keep=<field> ... [--clear=<field>.<field> ...]
        <estimate.binpb> <out.binpb>
"""

from __future__ import annotations

import argparse
import sys
from collections.abc import Sequence
from pathlib import Path

from google.protobuf.message import Message

from ledare.pdk import estimates_pb2


def part(
    estimate: estimates_pb2.PdkEstimate, keep: Sequence[str], clear: Sequence[str]
) -> estimates_pb2.PdkEstimate:
    """`estimate`'s fields of `keep` alone, without those of `clear`, each a
    path of fields ("mismatch.coefficient"). A field that
    `PdkEstimate` doesn't have is an error, so that a rename fails here."""
    descriptor = estimate.DESCRIPTOR
    assert descriptor is not None
    unknown = [name for name in keep if name not in descriptor.fields_by_name]
    if unknown:
        raise ValueError(f"PdkEstimate has no field {', '.join(unknown)}")
    found = estimates_pb2.PdkEstimate()
    found.CopyFrom(estimate)
    for field, _ in estimate.ListFields():
        if field.name not in keep:
            found.ClearField(field.name)
    for path in clear:
        *parents, name = path.split(".")
        message: Message = found
        for parent in parents:
            message = getattr(message, parent)
        message_descriptor = message.DESCRIPTOR
        assert message_descriptor is not None
        if name not in message_descriptor.fields_by_name:
            raise ValueError(f"no field {path} to clear")
        message.ClearField(name)
    return found


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--keep", action="append", default=[])
    parser.add_argument("--clear", action="append", default=[])
    parser.add_argument("estimate")
    parser.add_argument("out")
    args = parser.parse_args(argv)
    estimate = estimates_pb2.PdkEstimate.FromString(Path(args.estimate).read_bytes())
    try:
        found = part(estimate, args.keep, args.clear)
    except ValueError as error:
        print(f"{args.estimate}: {error}", file=sys.stderr)
        return 1
    Path(args.out).write_bytes(found.SerializeToString(deterministic=True))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
