"""Extracts a layout with its parasitics, for post-layout simulation, with
the net names of its schematic (a binary Package; see
`extraction.extract_parasitics`), whose devices are the schematic's and the
dummies that the layout's cells report (a binary Library; see `dummies.py`).

Usage (see ledare/ledare.bzl):

    extract --gds=<path> --cells=<path> --circuit=<path> --pdk=gf180mcuD
            --magic=<path> --out=<extracted.spice>
"""

from __future__ import annotations

import argparse
import shutil
import sys
import tempfile
from collections.abc import Sequence
from pathlib import Path

from ledare.circuit import circuit_pb2
from ledare.layout import cell_pb2, eda, extraction, reported_dummies, turned
from ledare.pdk import pdk as pdk_lib


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--gds", required=True)
    parser.add_argument("--cells", required=True)
    parser.add_argument("--circuit", required=True)
    parser.add_argument("--pdk", required=True)
    parser.add_argument("--magic", required=True)
    parser.add_argument("--out", required=True)
    args = parser.parse_args(argv)
    pdk = pdk_lib.load(args.pdk)
    schematic = circuit_pb2.Package.FromString(Path(args.circuit).read_bytes())
    cells = cell_pb2.Library.FromString(Path(args.cells).read_bytes())
    with tempfile.TemporaryDirectory() as workdir:
        try:
            # Not resolved: the wrapper finds Magic in its runfiles, next to it.
            netlist = extraction.extract_parasitics(
                Path(args.magic).absolute(),
                pdk,
                Path(args.gds).resolve(),
                Path(workdir),
                schematic,
                reported_dummies.of_library(cells),
                turned.standing(cells, pdk.descriptor),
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
