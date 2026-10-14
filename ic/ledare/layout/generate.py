"""Writes a block's layout and the netlist LVS compares it with.

Usage (see ic/ledare/ledare.bzl):

    generate --layout=module:generator --params=<path> --pdk=gf180mcuD
             --gds=<out.gds> --spice=<out.spice>
"""

from __future__ import annotations

import argparse
import importlib
import sys
from collections.abc import Sequence
from pathlib import Path

from google.protobuf.message import Message

from ic.ledare import parameters
from ic.ledare.layout.layout import GDS_PRECISION, LayoutGenerator
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.sim import netlister


def _import(reference: str) -> object:
    module_name, _, attribute = reference.partition(":")
    if not attribute:
        raise ValueError(f"expected module:attribute, got {reference!r}")
    return getattr(importlib.import_module(module_name), attribute)


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--layout", required=True)
    parser.add_argument("--params", required=True)
    parser.add_argument("--pdk", required=True)
    parser.add_argument("--gds", required=True)
    parser.add_argument("--spice", required=True)
    args = parser.parse_args(argv)

    imported = _import(args.layout)
    if not isinstance(imported, LayoutGenerator):
        raise TypeError(f"{args.layout} is not a layout generator")
    generator: LayoutGenerator[Message] = imported
    pdk = pdk_lib.load(args.pdk)
    params = parameters.parse(
        Path(args.params).read_text(), generator.schematic.params_type, args.params
    )
    block = generator.schematic(params, pdk)
    generator(params, pdk).write_gds(args.gds, precision=GDS_PRECISION)
    Path(args.spice).write_text(netlister.subcircuits(block.package, pdk.descriptor))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
