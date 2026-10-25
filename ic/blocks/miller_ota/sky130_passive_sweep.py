"""Characterize the Miller OTA with SKY130's independent passive corners.

This exploration tool uses the block's normal sweep and specification, with
additional phase-margin checks at the output endpoints. It leaves the PDK's
standard MOSFET-only corners and the ordinary block spec unchanged.
"""

from __future__ import annotations

import argparse
import os
import sys
from collections.abc import Sequence
from pathlib import Path
from unittest.mock import patch

from google.protobuf import text_format

from ic.blocks.miller_ota import miller_ota_parameters
from ic.blocks.miller_ota.miller_ota_bench import MillerOtaBench
from ic.blocks.miller_ota.miller_ota_spec import (
    _MIN_PHASE_MARGIN_DEG,
    _OUTPUT_RANGE,
    MillerOtaSpec,
)
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.pdk import pdk_pb2
from ic.ledare.spec.conditions import Condition, pvt
from ic.ledare.spec.spec import expect, spec
from ic.ledare.sweep import sweep


class Sky130PassiveSpec(MillerOtaSpec):
    @spec(pvt, benches=(MillerOtaSpec._output_swing_bench,))
    def test_output_swing(self, condition: Condition, bench: MillerOtaBench) -> None:
        """The standard gain checks and the phase margin at both endpoints."""
        super().test_output_swing(condition, bench)
        for name, level in zip(("low", "high"), _OUTPUT_RANGE[self.pdk.name]):
            measured = bench.open_loop(level * condition.vdd)
            expect(
                measured.phase_margin_deg, f"phase_margin_at_output_{name}", "deg"
            ).at_least(_MIN_PHASE_MARGIN_DEG)


def passive_corner(pdk: pdk_lib.Pdk, corner: str) -> pdk_lib.Pdk:
    """Select the model library's passive section, preserving the MOS corners."""
    if pdk.name != "sky130A":
        raise ValueError("this characterization is for sky130A")
    descriptor = pdk_pb2.Pdk()
    descriptor.CopyFrom(pdk.descriptor)
    for mos_corner in descriptor.simulation.corners:
        for library in mos_corner.libs:
            # Use the descriptor's section, not its corner name: SKY130's
            # fs/sf naming is opposite to Ledare's NMOS-first convention.
            section = library.section
            if section not in {"tt", "ff", "ss", "fs", "sf"}:
                raise ValueError(f"unexpected SKY130 MOS section {section!r}")
            library.section = corner if section == "tt" else f"{section}_{corner}"
    return pdk_lib.Pdk(descriptor)


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser(
        description=(
            "Run the Miller OTA sweep with SKY130 passive model corners. "
            "Other arguments are forwarded to miller_ota_sweep."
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
    parser.add_argument("--workers", type=int, default=4, help="workers per variant")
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
    provenance = output / "pdk.textproto"
    if provenance.exists() and provenance.read_text() != descriptor:
        raise ValueError(f"{output} already records another PDK; choose another --out")
    provenance.write_text(descriptor)
    # The block's parameters and requirements on sky130A, as the sweep
    # takes them, from the block's parameters library, before the
    # arguments given, which may name others.
    parameters = miller_ota_parameters.parameters_file("sky130A")
    requirements = miller_ota_parameters.requirements_file("sky130A")
    remaining = [
        f"--parameters-file=sky130A={parameters}",
        f"--requirements-file=sky130A={requirements}",
        *remaining,
    ]
    remaining += [str(args.sweep), f"--out={output}", f"--workers={args.workers}"]
    if args.jobs is not None:
        remaining.append(f"--jobs={args.jobs}")

    def load(name: str) -> pdk_lib.Pdk:
        if name != selected.name:
            raise ValueError("this characterization is for sky130A")
        return selected

    # The sweep owns loading the PDK and forking its variant processes. Keep
    # this model selection local to the exploration tool, outside block code.
    with patch.object(pdk_lib, "load", side_effect=load):
        return sweep.main(remaining)


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
