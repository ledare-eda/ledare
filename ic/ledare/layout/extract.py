"""Extracts a layout with its parasitics, for post-layout simulation, with
the net names of its schematic (a binary Package; see `eda.extract_parasitics`).

Usage (see ic/ledare/ledare.bzl):

    extract --gds=<path> --circuit=<path> --pdk=gf180mcuD --magic=<path>
            --out=<extracted.spice>
"""

from __future__ import annotations

import argparse
import shutil
import sys
import tempfile
from collections.abc import Sequence
from pathlib import Path

from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout import eda
from ic.ledare.pdk import pdk as pdk_lib


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--gds", required=True)
    parser.add_argument("--circuit", required=True)
    parser.add_argument("--pdk", required=True)
    parser.add_argument("--magic", required=True)
    parser.add_argument("--out", required=True)
    args = parser.parse_args(argv)
    pdk = pdk_lib.load(args.pdk)
    schematic = circuit_pb2.Package.FromString(Path(args.circuit).read_bytes())
    with tempfile.TemporaryDirectory() as workdir:
        try:
            # Not resolved: the wrapper finds Magic in its runfiles, next to it.
            netlist = eda.extract_parasitics(
                Path(args.magic).absolute(),
                pdk,
                Path(args.gds).resolve(),
                Path(workdir),
                schematic,
            )
        except eda.ToolError:
            # The extraction with resistance, and the one that names the nets.
            for log in (Path(workdir) / "magic.log", Path(workdir) / "names/magic.log"):
                if log.exists():
                    sys.stderr.write(log.read_text())
            raise
        shutil.copyfile(netlist, args.out)
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
