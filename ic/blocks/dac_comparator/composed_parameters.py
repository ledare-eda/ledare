"""Writes the parameters of the DAC and the comparator composed: the
capacitor array's own parameter file and the StrongARM's, so that the
cells placed are the ones that the blocks' own tests check.

Usage:

    composed_parameters --dac=<path> --dac_from=<name>
                        --comparator=<path> --comparator_from=<name>
                        --out=<out.textproto>

The names say where each file came from, in the header: a path in the
workspace, or the label of the target that builds the file.
"""

from __future__ import annotations

import argparse
import sys
from collections.abc import Sequence
from pathlib import Path

from google.protobuf import text_format

from ic.blocks.cdac.cdac_pb2 import CdacParameters
from ic.blocks.dac_comparator.dac_comparator_pb2 import DacComparatorParameters
from ic.blocks.strongarm.strongarm_pb2 import StrongArmParameters
from ic.ledare import parameters


def write(dac: str, comparator: str, dac_from: str, comparator_from: str) -> str:
    """The composed parameter file, from the texts of the arrays' and the
    comparator's files, headed by where they came from."""
    p = DacComparatorParameters()
    p.dac.CopyFrom(parameters.parse(dac, CdacParameters, dac_from))
    p.comparator.CopyFrom(
        parameters.parse(comparator, StrongArmParameters, comparator_from)
    )
    descriptor = p.DESCRIPTOR
    assert descriptor is not None
    header = (
        f"# proto-file: {descriptor.file.name}\n"
        f"# proto-message: {descriptor.full_name}\n"
        "#\n"
        f"# Built from {dac_from} (dac) and {comparator_from} (comparator).\n\n"
    )
    return header + text_format.MessageToString(p)


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser()
    for name in ("dac", "dac_from", "comparator", "comparator_from", "out"):
        parser.add_argument(f"--{name}", required=True)
    args = parser.parse_args(argv)
    text = write(
        Path(args.dac).read_text(),
        Path(args.comparator).read_text(),
        args.dac_from,
        args.comparator_from,
    )
    Path(args.out).write_text(text)
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
