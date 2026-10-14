"""Extracts a layout with its parasitics, for post-layout simulation.

Usage (see ic/ledare/ledare.bzl):

    extract --gds=<path> --pdk=gf180mcuD --magic=<path> --out=<extracted.spice>
"""

from __future__ import annotations

import argparse
import shutil
import sys
import tempfile
from collections.abc import Sequence
from pathlib import Path

from ic.ledare.layout import eda
from ic.ledare.pdk import pdk as pdk_lib


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--gds", required=True)
    parser.add_argument("--pdk", required=True)
    parser.add_argument("--magic", required=True)
    parser.add_argument("--out", required=True)
    args = parser.parse_args(argv)
    pdk = pdk_lib.load(args.pdk)
    with tempfile.TemporaryDirectory() as workdir:
        try:
            # Not resolved: the wrapper finds Magic in its runfiles, next to it.
            netlist = eda.extract_parasitics(
                Path(args.magic).absolute(),
                pdk,
                Path(args.gds).resolve(),
                Path(workdir),
            )
        except eda.ToolError:
            sys.stderr.write((Path(workdir) / "magic.log").read_text())
            raise
        shutil.copyfile(netlist, args.out)
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
