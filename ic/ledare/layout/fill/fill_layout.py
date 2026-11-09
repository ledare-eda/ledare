"""Fills a block's layout, as its layout drew it, with its PDK's fill, and
gives its box the marks that keep a chip's fill off it (fill.py).

Usage (see ic/ledare/layout/layout.bzl):

    fill_layout --drawn=<path> --cells=<path> --circuit=<path> --pdk=gf180mcuD
         --klayout=<strmrun> --magic=<path> --gds=<out.gds>
"""

from __future__ import annotations

import argparse
import sys
import tempfile
from collections.abc import Sequence
from pathlib import Path

from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout import cell_pb2
from ic.ledare.layout.fill import fill
from ic.ledare.pdk import pdk as pdk_lib


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--drawn", required=True)
    parser.add_argument("--cells", required=True)
    parser.add_argument("--circuit", required=True)
    parser.add_argument("--pdk", required=True)
    parser.add_argument("--klayout", required=True)
    parser.add_argument("--magic", required=True)
    parser.add_argument("--gds", required=True)
    args = parser.parse_args(argv)
    pdk = pdk_lib.load(args.pdk)
    library = cell_pb2.Library.FromString(Path(args.cells).read_bytes())
    package = circuit_pb2.Package.FromString(Path(args.circuit).read_bytes())
    planned = fill.plans(library, package, pdk)
    # Not resolved: the wrappers find their tools in their runfiles, next
    # to them.
    tools = fill.Tools(
        klayout=Path(args.klayout).absolute(), magic=Path(args.magic).absolute()
    )
    with tempfile.TemporaryDirectory() as workdir:
        try:
            fill.fill(
                Path(args.drawn).resolve(),
                Path(args.gds).absolute(),
                pdk,
                tools,
                planned,
                Path(workdir),
            )
        except fill.FillError:
            for log in sorted(Path(workdir).glob("*/*.log")):
                sys.stderr.write(f"{log}:\n{log.read_text()}\n")
            raise
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
