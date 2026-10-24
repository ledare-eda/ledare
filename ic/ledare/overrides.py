"""Writes a block variant's parameter file: a base parameter file with the
fields that an inline textproto snippet sets replaced (`ledare_block`'s
`overrides`, merged as `parameters.overridden` merges).

A variant that differs from its base in a field or two then needs no
copied parameter file. The snippet is checked against the block's
parameters message when the file is built, so a misspelled field fails the
build, naming the block and the PDK. See ic/ledare/ledare.bzl.

Usage:

    overrides --generator=module:generator --base=<base.textproto>
              --overrides=<textproto> --source=<name> --out=<out.textproto>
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
from ic.ledare.schematic.schematic import Generator


def write(base: Message, overrides: str, base_path: str, source: str) -> str:
    """The variant's parameter file: `base` with `overrides` merged over it,
    as textproto, headed by where it came from."""
    merged = parameters.overridden(base, overrides, source)
    descriptor = merged.DESCRIPTOR
    assert descriptor is not None
    snippet = "\n".join(f"#   {line}" for line in overrides.strip().splitlines())
    header = (
        f"# proto-file: {descriptor.file.name}\n"
        f"# proto-message: {descriptor.full_name}\n"
        "#\n"
        f"# Built from {base_path}, with the overrides of {source} merged over\n"
        "# it (ledare_block's `overrides`):\n"
        f"{snippet}\n\n"
    )
    return header + text_format.MessageToString(merged)


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--generator", required=True)
    parser.add_argument("--base", required=True)
    parser.add_argument("--overrides", required=True)
    parser.add_argument("--source", required=True)
    parser.add_argument("--out", required=True)
    args = parser.parse_args(argv)
    module_name, _, attribute = args.generator.partition(":")
    generator = getattr(importlib.import_module(module_name), attribute)
    if not isinstance(generator, Generator):
        raise TypeError(f"{args.generator} is not a schematic generator")
    base = parameters.parse(
        Path(args.base).read_text(), generator.parameters_type, args.base
    )
    try:
        text = write(base, args.overrides, args.base, args.source)
    except parameters.ParameterError as error:
        print(error, file=sys.stderr)
        return 1
    Path(args.out).write_text(text)
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
