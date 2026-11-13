"""Writes a block's parameters on a process in binary,
`<name>_<pdk>_parameters.binpb`: the message of its built textproto,
`<name>_<pdk>_parameters.txtpb` (merged_parameters.py), serialized
deterministically. A program that decodes it by the block's descriptors
then parses no text format, as Stick's front end doesn't
(docs/proposals/done/stick.md, "The parameters").

It reads the built textproto rather than merging again, so the merge stays
in one program, and an edit of a parameter file that changes no value,
which writes the same textproto, reruns nothing here.

Usage (see `_binary_parameters` in ic/ledare/ledare.bzl):

    binary_parameters --generator=module:generator
                      --parameters-file=<textproto> --out=<out.binpb>
"""

from __future__ import annotations

import argparse
import sys
from collections.abc import Sequence
from pathlib import Path

from google.protobuf.message import Message

from ic.ledare import child, parameters


def encoded(message_type: type[Message], text: str, source: str) -> bytes:
    """The binary of the parameters that `text`, a block's built
    parameters of `message_type`, states; errors name `source`."""
    message = parameters.parse(text, message_type, source)
    return message.SerializeToString(deterministic=True)


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--generator", required=True)
    parser.add_argument("--parameters-file", required=True)
    parser.add_argument("--out", required=True)
    args = parser.parse_args(argv)
    generator = child.generator(args.generator)
    try:
        data = encoded(
            generator.parameters_type,
            Path(args.parameters_file).read_text(),
            args.parameters_file,
        )
    except parameters.ParameterError as error:
        print(error, file=sys.stderr)
        return 1
    Path(args.out).write_bytes(data)
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
