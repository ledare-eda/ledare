"""Writes the circuit of a schematic script on a process from its
declarations, as the finish's build action, `LedareScriptCircuit`
(proposals/procedural_schematics.md, "The actions").

The host, `script_declarations`, has written what the script stated in one
variant of its block; this program finishes the declarations on the PDK's
descriptor and the children's circuits (finish.py), and writes the package,
canonical, and the images of its nets under its schematic's pairs, as the
circuit writer writes a Python schematic's (ledare/schematic_circuit.py).

Usage (see `script_circuit_actions` in script.bzl):

    script_circuit --declarations=<declarations.binpb> --script=<script.star>
                   --pdk-descriptor=<pdk.binpb>
                   [--child=<field>=<schematic_circuit.binpb> ...]
                   --circuit=<out.binpb> --images=<out.binpb>

An error of the script's, at its place in the script or at none, is printed
without a traceback, and the program exits 1.
"""

from __future__ import annotations

import argparse
import sys
from collections.abc import Sequence
from pathlib import Path

from ledare.circuit import circuit_pb2
from ledare.pdk import pdk_pb2
from ledare.pdk.pdk import Pdk
from ledare.schematic.procedural import declarations_pb2
from ledare.schematic.procedural.finish import ScriptError, finish
from ledare.schematic.schematic import Block
from ledare.schematic_circuit import images


def _child(argument: str) -> tuple[str, Path]:
    field, separator, path = argument.partition("=")
    if not separator or not field or not path:
        raise argparse.ArgumentTypeError(
            f"a child is <field>=<its circuit's path>, not {argument!r}"
        )
    return field, Path(path)


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--declarations", required=True, type=Path)
    parser.add_argument("--script", required=True, type=Path)
    parser.add_argument("--pdk-descriptor", required=True, type=Path)
    parser.add_argument("--child", action="append", default=[], type=_child)
    parser.add_argument("--circuit", required=True, type=Path)
    parser.add_argument("--images", required=True, type=Path)
    args = parser.parse_args(argv)
    declarations = declarations_pb2.Declarations.FromString(
        args.declarations.read_bytes()
    )
    pdk = Pdk(pdk_pb2.Pdk.FromString(args.pdk_descriptor.read_bytes()))
    children = {
        field: Block(circuit_pb2.Package.FromString(path.read_bytes()))
        for field, path in args.child
    }
    text = args.script.read_text(encoding="utf-8")
    try:
        block = finish(declarations, text, pdk, children)
    except ScriptError as error:
        print(error, flush=True)
        return 1
    args.circuit.write_bytes(block.package.SerializeToString(deterministic=True))
    args.images.write_bytes(
        images(block.package, block.module.name).SerializeToString(deterministic=True)
    )
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
