"""Writes a block's circuit on a process from its schematic alone,
`<name>_<pdk>_schematic_circuit.binpb` (a binary Package): its schematic
generator run on its built parameters there, with no layout drawn. The
layout's action writes the same Package beside the layout
(`name_<pdk>_circuit.binpb`, layout/generate.py), as its schematic is
built so; this one is for what reads a variant's nets and devices without
drawing its layout, as Stick's checks do (docs/proposals/stick.md, "The
functions", `Facts`).

Usage (see `_schematic_circuit` in ic/ledare/ledare.bzl):

    schematic_circuit --generator=module:generator
                      --parameters-file=<textproto> --pdk=gf180mcuD
                      --block=<label> --circuit=<out.binpb>

A schematic that can't be built fails the action, saying which block's on
which process, before the error and its traceback.
"""

from __future__ import annotations

import argparse
import sys
from collections.abc import Sequence
from pathlib import Path

from google.protobuf.message import Message

from ic.ledare import child, parameters
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.schematic.schematic import Generator


def circuit(generator: Generator[Message], text: str, source: str, pdk: str) -> bytes:
    """The binary Package of the block that `generator` builds on `pdk`
    from `text`, its built parameters, as the layout's action writes its
    schematic's; errors in `text` name `source`."""
    params = parameters.parse(text, generator.parameters_type, source)
    block = generator(params, pdk_lib.load(pdk))
    return block.package.SerializeToString(deterministic=True)


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--generator", required=True)
    parser.add_argument("--parameters-file", required=True)
    parser.add_argument("--pdk", required=True)
    parser.add_argument("--block", required=True, help="the block's label")
    parser.add_argument("--circuit", required=True)
    args = parser.parse_args(argv)
    generator = child.generator(args.generator)
    text = Path(args.parameters_file).read_text()
    try:
        data = circuit(generator, text, args.parameters_file, args.pdk)
    except Exception:
        print(
            f"The schematic of {args.block} on {args.pdk} can't be built (below).",
            file=sys.stderr,
            flush=True,
        )
        raise
    Path(args.circuit).write_bytes(data)
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
