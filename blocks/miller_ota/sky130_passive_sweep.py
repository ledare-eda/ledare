# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Characterize the Miller OTA with SKY130's independent passive corners.

This exploration tool uses the block's normal sweep and specification, its
spec of data (miller_ota.spec), and runs them with a passive corner of the
descriptor's in place of the typical one. It leaves the ordinary block spec
unchanged.

It was written when the spec's conditions named no passive corner. They now
do: `frequency_response`, `output_swing` and `slewing` measure at all five, so
with `--passives` other than `typical` its record holds the chosen corner
twice, once labelled `tt`, and no typical passives. The block's own reports
measure every passive corner, correctly labelled. The tool goes with the
in-process sweep (proposals/bazel_sweeps.md, step 3).
"""

from __future__ import annotations

import argparse
import os
import sys
from collections.abc import Sequence
from pathlib import Path
from unittest.mock import patch

from google.protobuf import text_format

from ledare import block as block_lib
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import pdk_pb2
from ledare.sweep import sweep

MILLER_OTA = block_lib.load("//blocks/miller_ota:miller_ota")


def passive_corner(pdk: pdk_lib.Pdk, corner: str) -> pdk_lib.Pdk:
    """The PDK with passive corner `corner` in place of the typical one at
    every MOSFET corner, so that the spec's conditions, which name no
    passive corner, simulate at it: the descriptor's own sections of each
    MOSFET corner with `corner` (SKY130's "sf_ll" for Ledare's "fs")."""
    if pdk.name != "sky130A":
        raise ValueError("this characterization is for sky130A")
    descriptor = pdk_pb2.Pdk()
    descriptor.CopyFrom(pdk.descriptor)
    for mos_corner in descriptor.simulation.corners:
        chosen = next(p for p in mos_corner.passive_corners if p.name == corner)
        typical = next(p for p in mos_corner.passive_corners if p.name == "tt")
        del typical.libs[:]
        typical.libs.extend(chosen.libs)
    return pdk_lib.Pdk(descriptor)


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser(
        description=(
            "Run the Miller OTA sweep with SKY130 passive model corners. "
            "Other arguments are forwarded to miller_ota_sweep. Superseded: "
            "the spec now measures every passive corner, so --passives other "
            "than typical records the chosen corner twice, once labelled tt; "
            "use the block's own reports (bazel test //blocks/miller_ota:all)."
        )
    )
    parser.add_argument(
        "--passives",
        choices=("typical", "ll", "lh", "hl", "hh"),
        required=True,
        help="resistor/capacitor low or high; typical keeps the ordinary models",
    )
    parser.add_argument("sweep", type=Path, help="a Sweep textproto")
    parser.add_argument("--out", type=Path, help="output directory")
    parser.add_argument("--jobs", type=int, help="variant processes")
    parser.add_argument(
        "--workers", type=int, help="workers per variant (default: the sweep's)"
    )
    args, remaining = parser.parse_known_args(argv)
    original_load = pdk_lib.load
    selected = original_load("sky130A")
    if args.passives != "typical":
        selected = passive_corner(selected, args.passives)
    if args.out is None:
        workspace = Path(os.environ.get("BUILD_WORKSPACE_DIRECTORY", "."))
        output = (
            workspace
            / "scratch"
            / "sweeps"
            / (f"miller_ota_{args.sweep.stem}_{args.passives}")
        )
    else:
        output = Path(os.environ.get("BUILD_WORKING_DIRECTORY", "."), args.out)
    output = output.resolve()
    output.mkdir(parents=True, exist_ok=True)
    descriptor = text_format.MessageToString(selected.descriptor)
    provenance = output / "pdk.txtpb"
    if provenance.exists() and provenance.read_text() != descriptor:
        raise ValueError(f"{output} already records another PDK; choose another --out")
    provenance.write_text(descriptor)
    # The block's parameters and requirements on sky130A, as the sweep
    # takes them, from the block's description, before the
    # arguments given, which may name others.
    parameters = MILLER_OTA.parameters_file("sky130A")
    requirements = MILLER_OTA.requirements_file("sky130A")
    remaining = [
        f"--parameters-file=sky130A={parameters}",
        f"--requirements-file=sky130A={requirements}",
        *remaining,
    ]
    remaining += [str(args.sweep), f"--out={output}"]
    if args.workers is not None:
        remaining.append(f"--workers={args.workers}")
    if args.jobs is not None:
        remaining.append(f"--jobs={args.jobs}")

    def load(name: str) -> pdk_lib.Pdk:
        if name != selected.name:
            raise ValueError("this characterization is for sky130A")
        return selected

    # The sweep loads the PDK in this process and gives it to its variants'
    # processes with each variant (sweep.py's `_Task`), so that they
    # simulate at this selection too. Keep it local to the exploration tool,
    # outside block code.
    with patch.object(pdk_lib, "load", side_effect=load):
        return sweep.main(remaining)


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
