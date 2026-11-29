# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Writes the reference netlist that LVS compares a layout with: every module
of a drawn circuit as a subcircuit (`spice_writer.subcircuits`), the circuit
as the layout's drawing step wrote it, its cells' dummies and turned
capacitors among its devices (ledare/layout/dummies.py's `drawn`). The
layout's action of its own (ledare/layout/layout.bzl), so that one writer
of SPICE writes it, whichever program drew the layout.

Usage:

    reference_netlist --circuit=<drawn.binpb> --pdk-descriptor=<pdk.binpb>
        --spice=<out.spice>
"""

from __future__ import annotations

import argparse
import sys
from collections.abc import Sequence
from pathlib import Path

from ledare.circuit import circuit_pb2
from ledare.pdk import pdk_pb2
from ledare.sim import spice_writer


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser(prog="reference_netlist")
    parser.add_argument("--circuit", required=True)
    parser.add_argument("--pdk-descriptor", required=True)
    parser.add_argument("--spice", required=True)
    args = parser.parse_args(argv)
    package = circuit_pb2.Package.FromString(Path(args.circuit).read_bytes())
    pdk = pdk_pb2.Pdk.FromString(Path(args.pdk_descriptor).read_bytes())
    Path(args.spice).write_text(spice_writer.subcircuits(package, pdk))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
