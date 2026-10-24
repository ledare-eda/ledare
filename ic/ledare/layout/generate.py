"""Writes a block's layout, as GDS and as data (a binary Library, whose
cells report the dummy transistors they draw), the netlist LVS compares it
with (the schematic's, with the cells' dummies: see `dummies.py`), and its
circuit (a binary Package), with which extraction names the nets.

Usage (see ic/ledare/ledare.bzl):

    generate --layout=module:generator --parameters-file=<path>
             --pdk=gf180mcuD --gds=<out.gds> --cells=<out.binpb>
             --spice=<out.spice> --circuit=<out.binpb>
"""

from __future__ import annotations

import argparse
import importlib
import sys
from collections.abc import Sequence
from pathlib import Path

from google.protobuf.message import Message

from ic.ledare import parameters
from ic.ledare.layout import dummies, gds
from ic.ledare.layout.layout import LayoutGenerator
from ic.ledare.layout.tech import Tech
from ic.ledare.pdk import pdk as pdk_lib


def _import(reference: str) -> object:
    module_name, _, attribute = reference.partition(":")
    if not attribute:
        raise ValueError(f"expected module:attribute, got {reference!r}")
    return getattr(importlib.import_module(module_name), attribute)


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--layout", required=True)
    parser.add_argument("--parameters-file", required=True)
    parser.add_argument("--pdk", required=True)
    parser.add_argument("--gds", required=True)
    parser.add_argument("--cells", required=True)
    parser.add_argument("--spice", required=True)
    parser.add_argument("--circuit", required=True)
    args = parser.parse_args(argv)

    imported = _import(args.layout)
    if not isinstance(imported, LayoutGenerator):
        raise TypeError(f"{args.layout} is not a layout generator")
    generator: LayoutGenerator[Message] = imported
    pdk = pdk_lib.load(args.pdk)
    params = parameters.parse(
        Path(args.parameters_file).read_text(),
        generator.schematic.parameters_type,
        args.parameters_file,
    )
    block = generator.schematic(params, pdk)
    cell = generator(params, pdk)
    gds.write(cell, Tech(pdk), args.gds)
    library = cell.library(pdk.name)
    Path(args.cells).write_bytes(library.SerializeToString(deterministic=True))
    Path(args.spice).write_text(
        dummies.netlist(block.package, dummies.by_module(cell), pdk.descriptor)
    )
    Path(args.circuit).write_bytes(block.package.SerializeToString(deterministic=True))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
