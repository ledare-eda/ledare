"""Writes a block's parameters on a process as its targets use them,
`<name>_<pdk>_parameters.textproto`: the process's parameter file, with
the values of ledare_block's `parameters` for the process merged over it
(`parameters.with_values`), or the values alone where the block has no
file there.

BUILD gives the values as `json.encode` of a Starlark dict, an argument of
this action, not a file format. They are checked against the block's
parameters message when the file is built, so that a misspelled or
ill-typed field fails the build, naming the block, the process and the
field's path. See ic/ledare/ledare.bzl.

Usage:

    merged_parameters --generator=module:generator [--file=<textproto>]
                      --values=<json> --source=<name> --out=<out.textproto>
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
from ic.ledare.schematic.schematic import Generator


def merged(
    message_type: type[Message],
    text: str,
    path: str | None,
    values: Mapping[str, object],
    source: str,
) -> Message:
    """The parameters of `source`: the file at `path`, whose text is
    `text` (or none, if `path` is None), with `values` merged over it,
    checked against `message_type`."""
    origin = f"{source} ({path})" if path else source
    return parameters.parse(text, message_type, origin, values, f"{source}, parameters")


def write(
    result: Message, path: str | None, values: Mapping[str, object], source: str
) -> str:
    """The textproto of `result`, headed by where it came from: the file at
    `path`, or none, and `values`."""
    descriptor = result.DESCRIPTOR
    assert descriptor is not None
    origin = (
        f": {path},\n# with these values merged over it"
        if path
        else ", which has no parameter file:\n# these values"
    )
    header = (
        f"# proto-file: {descriptor.file.name}\n"
        f"# proto-message: {descriptor.full_name}\n"
        "#\n"
        f"# The parameters of {source}{origin}:\n"
        f"#   {json.dumps(values)}\n\n"
    )
    return header + text_format.MessageToString(result)


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--generator", required=True)
    # Without one, the values are all the block's parameters on the process.
    parser.add_argument("--file")
    parser.add_argument("--values", required=True)
    parser.add_argument("--source", required=True)
    parser.add_argument("--out", required=True)
    args = parser.parse_args(argv)
    module_name, _, attribute = args.generator.partition(":")
    generator = getattr(importlib.import_module(module_name), attribute)
    if not isinstance(generator, Generator):
        raise TypeError(f"{args.generator} is not a schematic generator")
    values = json.loads(args.values)
    text = Path(args.file).read_text() if args.file else ""
    try:
        result = merged(generator.parameters_type, text, args.file, values, args.source)
    except parameters.ParameterError as error:
        print(error, file=sys.stderr)
        return 1
    Path(args.out).write_text(write(result, args.file, values, args.source))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
