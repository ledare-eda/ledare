"""Print what each element of a block's routing picture expands to: the
picture with a ruler, then each element by line and column, each symmetry
declaration with its number of pairs, the symmetry check's report and the
orders generated.

Usage (see picture_explain in ic/ledare/ledare.bzl):
    explain --layout=module:generator --params=<pdk>=<path> ... [--pdk=<pdk>]

The layout generator is run until its picture is expanded; nothing is
lowered, so a picture that doesn't fit yet can still be explained.
"""

from __future__ import annotations

import argparse
import importlib
import sys
from collections.abc import Sequence
from pathlib import Path

from google.protobuf.message import Message
from python.runfiles import runfiles

from ic.ledare import parameters
from ic.ledare.layout.layout import LayoutGenerator
from ic.ledare.layout.routing.pictures.expansion import Explained, explaining
from ic.ledare.pdk import pdk as pdk_lib


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--layout", required=True)
    parser.add_argument("--params", action="append", required=True)
    parser.add_argument("--pdk")
    args = parser.parse_args(argv)
    files = dict(entry.split("=", 1) for entry in args.params)
    name = args.pdk or next(iter(files))
    if name not in files:
        print(f"no parameters for {name}; known: {', '.join(files)}", file=sys.stderr)
        return 2
    module, _, attribute = args.layout.partition(":")
    imported = getattr(importlib.import_module(module), attribute)
    if not isinstance(imported, LayoutGenerator):
        print(f"{args.layout} is not a layout generator", file=sys.stderr)
        return 2
    generator: LayoutGenerator[Message] = imported
    found = runfiles.Create()
    path = found.Rlocation(files[name]) if found is not None else None
    params = parameters.parse(
        Path(path or files[name]).read_text(),
        generator.schematic.params_type,
        files[name],
    )
    with explaining():
        try:
            generator.draw(params, pdk_lib.load(name))
        except Explained as explained:
            sys.stdout.write(explained.expansion.explain())
            return 0
    print(f"{args.layout} drew no picture", file=sys.stderr)
    return 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
