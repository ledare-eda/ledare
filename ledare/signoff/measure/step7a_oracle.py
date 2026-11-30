# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Step 7a's temporary parity scaffold (proposals/measurement_api.md, step 7,
7a), which 7h removes: the Python of operating_point.py's `resting`, which
the symmetry calibration's planner called until 7a routed it through the
crate `estimates` (ledare/pdk/estimates.py's `resting`), kept as the parity
tests' oracle alone, independent of the crate's words, and called by no
production code."""

from collections.abc import Collection, Mapping, Sequence

from ledare.pdk import estimate_part_pb2
from ledare.pdk import estimates as estimates_lib
from ledare.pdk import pdk as pdk_lib


def resting(
    pdk: pdk_lib.Pdk,
    cell: str,
    estimated: Sequence[estimate_part_pb2.EstimatePart],
    declined: Collection[str] = (),
    overrides: Mapping[str, float] = {},
) -> str:
    """Where a unit of `cell`'s spread rests on a mismatch of Ledare's
    choosing, as operating_point.py's `resting` gave it: "with Ledare's
    estimated resistor mismatch", "without ..." where the block declines
    it, "with the block's own resistor mismatch, in place of Ledare's
    estimate" where it gives its own figure, or "with the `mim` mismatch
    that Ledare reads from the PDK's documented matching"; empty where the
    PDK's models alone deal it."""
    for estimate in estimated:
        if estimate.mismatch.cell.lower() != cell.lower():
            continue
        phrase = estimate.phrase
        if estimate.name in declined:
            return f"without {estimates_lib.ESTIMATED[estimate.firmness]} {phrase}"
        if estimate.name in overrides:
            return (
                f"with the block's own {phrase}, in place of "
                f"{estimates_lib.FIRMNESS[estimate.firmness]}"
            )
        return f"with {estimates_lib.ESTIMATED[estimate.firmness]} {phrase}"
    for found in pdk.descriptor.simulation.mismatch_cells:
        if found.cell.lower() == cell.lower() and found.HasField("added"):
            classes = [
                c.name
                for c in pdk.descriptor.capacitor_classes
                if c.cell.lower() == cell.lower()
            ]
            return (
                f"with the `{classes[0] if classes else cell}` mismatch that Ledare "
                "reads from the PDK's documented matching"
            )
    return ""
