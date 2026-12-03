# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A test that a block's generator builds the circuit that its build
actions wrote: on each process, the package that the generator of its
generator file builds from the block's built parameters, both read through
its description (ledare/block.py), byte for byte the block's
`name_<pdk>_schematic_circuit.binpb` (proposals/done/procedural_schematics.md,
"The tests and the fixture block"; docs/proposals/done/symbolic_block_macros.md,
"The block's description").

The Python that runs a block's generator, the framework's programs, the
drawers and the tests, builds the circuit in its process, by the host and the
finish run there; the build's checks read the actions'. This holds the two
the same.

Usage (see `name_generated_module_test` in ledare/ledare.bzl):

    generator_circuits --description=<the description's path in the runfiles>
        --circuit=<pdk>=<the circuit's path in the runfiles> ...

The description is named by its path in the runfiles, as the build gives it,
`$(rlocationpath)`, so that a block of any repository finds its own.
"""

from __future__ import annotations

import argparse
import difflib
import sys
from collections.abc import Sequence
from pathlib import Path

from google.protobuf import text_format
from python.runfiles import runfiles

from ledare import block as block_lib
from ledare.circuit import circuit_pb2
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import pdk_pb2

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
            lines[0], lines[1], "the generator's", "the actions'", lineterm=""
        )
    )
    shown = diff[:_LINES]
    if len(diff) > _LINES:
        shown.append(f"... and {len(diff) - _LINES} lines more")
    return "\n".join(shown)


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser(
        description=__doc__.split("\n\n")[0],
        allow_abbrev=False,
    )
    parser.add_argument("--description", required=True)
    parser.add_argument("--circuit", action="append", required=True, type=_circuit)
    parser.add_argument("--pdk-descriptor", action="append", default=[], type=_circuit)
    parser.add_argument("--pdk-descriptors-file", default="")
    args = parser.parse_args(argv)
    described = block_lib.load_description(args.description)
    generator = described.generator
    descriptors: dict[str, str] = {}
    if args.pdk_descriptors_file:
        for line in _located(args.pdk_descriptors_file).read_text().splitlines():
            pdk_name, rloc = _circuit(line.removeprefix("--pdk-descriptor="))
            descriptors[pdk_name] = rloc
    descriptors.update(args.pdk_descriptor)
    failures = 0
    for pdk, path in args.circuit:
        parameters = described.parameters(pdk, generator.parameters_type)
        if pdk not in descriptors:
            parser.error(
                f"missing --pdk-descriptor={pdk}=<rlocation> for --circuit={pdk}={path}"
            )
        loaded_pdk = pdk_lib.Pdk(
            pdk_pb2.Pdk.FromString(_located(descriptors[pdk]).read_bytes())
        )
        block = generator(parameters, loaded_pdk)
        built = block.package.SerializeToString(deterministic=True)
        written = _located(path).read_bytes()
        if built == written:
            print(f"{pdk}: {block.module.name}, as the actions wrote it")
            continue
        failures += 1
        print(
            f"{pdk}: the generator of {described.block}, {generator.script}'s, builds "
            f"another circuit than the actions wrote, {path}:\n"
            + _difference(built, written)
        )
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
