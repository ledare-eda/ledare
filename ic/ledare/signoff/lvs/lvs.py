"""Runs LVS of a layout against its schematic: the build action whose report
the LVS test and the post-layout spec test of a block read.

Usage (see ic/ledare/ledare.bzl):

    lvs --gds=<path> --spice=<path> --pdk=gf180mcuD --magic=<path>
        --netgen=<path> --report=<lvs_report.binpb> --netgen_report=<path>

Writes an LvsReport, and netgen's report, whether or not the layout matches;
fails only if a tool does.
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
from ic.ledare.signoff.lvs import lvs_check


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser()
    for flag in ("gds", "spice", "pdk", "magic", "netgen", "report", "netgen_report"):
        parser.add_argument("--" + flag, required=True)
    args = parser.parse_args(argv)
    pdk = pdk_lib.load(args.pdk)
    with tempfile.TemporaryDirectory() as workdir:
        try:
            # Not resolved: the wrappers find the tools in their runfiles,
            # next to them.
            report = lvs_check.lvs_report(
                Path(args.magic).absolute(),
                Path(args.netgen).absolute(),
                pdk,
                Path(args.gds).resolve(),
                Path(args.spice).resolve(),
                Path(workdir),
            )
        except eda.ToolError:
            # The tools' files are in a temporary directory, which errors
            # refer to.
            for log in ("magic.log", "netgen.log", "lvs.report"):
                if (Path(workdir) / log).exists():
                    sys.stderr.write((Path(workdir) / log).read_text())
            raise
        shutil.copyfile(Path(workdir) / "lvs.report", args.netgen_report)
    Path(args.report).write_bytes(report.SerializeToString())
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
