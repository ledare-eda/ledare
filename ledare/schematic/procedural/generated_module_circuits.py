# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A test that a script's generated module builds the circuit that its
build actions wrote: on each process, the package that the module's
generator builds from the block's parameters library, byte for byte the
block's `name_<pdk>_schematic_circuit.binpb`
(proposals/done/procedural_schematics.md, "The tests and the fixture block").

The Python that imports a script's generator, its layout, bench and tests,
builds the circuit in its process, by the host and the finish run there; the
build's checks read the actions'. This holds the two the same.

Usage (see `name_generated_module_test` in ledare/ledare.bzl):

    generated_module_circuits --generator=<module:function>
        --parameters=<the parameters library's module>
        --circuit=<pdk>=<the circuit's path in the runfiles> ...
"""

from __future__ import annotations

import argparse
import difflib
import importlib
import sys
from collections.abc import Sequence
from pathlib import Path

from google.protobuf import text_format
from python.runfiles import runfiles

from ledare import child
from ledare.circuit import circuit_pb2
from ledare.pdk import pdk as pdk_lib

# The most lines of a difference that a failure prints.
_LINES = 40


def _circuit(argument: str) -> tuple[str, str]:
    pdk, separator, path = argument.partition("=")
    if not separator or not pdk or not path:
        raise argparse.ArgumentTypeError(
            f"a circuit is <pdk>=<its path in the runfiles>, not {argument!r}"
        )
    return pdk, path


def _located(path: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(path) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"cannot find {path} in the runfiles")
    return Path(located)


def _difference(built: bytes, written: bytes) -> str:
    """The first lines in which the two packages' text differs."""
    lines = [
        text_format.MessageToString(circuit_pb2.Package.FromString(data)).splitlines()
        for data in (built, written)
    ]
    diff = list(
        difflib.unified_diff(
            lines[0], lines[1], "the generated module's", "the actions'", lineterm=""
        )
    )
    shown = diff[:_LINES]
    if len(diff) > _LINES:
        shown.append(f"... and {len(diff) - _LINES} lines more")
    return "\n".join(shown)


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--generator", required=True)
    parser.add_argument("--parameters", required=True)
    parser.add_argument("--circuit", action="append", required=True, type=_circuit)
    args = parser.parse_args(argv)
    generator = child.generator(args.generator)
    library = importlib.import_module(args.parameters)
    failures = 0
    for pdk, path in args.circuit:
        block = generator(library.parameters(pdk), pdk_lib.load(pdk))
        built = block.package.SerializeToString(deterministic=True)
        written = _located(path).read_bytes()
        if built == written:
            print(f"{pdk}: {block.module.name}, as the actions wrote it")
            continue
        failures += 1
        print(
            f"{pdk}: the generated module {args.generator} builds another "
            f"circuit than the actions wrote, {path}:\n" + _difference(built, written)
        )
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
