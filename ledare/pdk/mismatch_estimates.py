# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A PDK package's estimates of a mismatch that its models don't draw, which a
spec check's planning and reports, the symmetry check's units of resistors
and capacitors, the sweeps and the conformance tests deal (`PdkEstimate.mismatch`
in estimates.proto), resolved from the PDK's compiled `ledare.PdkList` and
manifest.
"""

from __future__ import annotations

from ledare.pdk import estimate_part_pb2, estimates, list_pb2
from ledare.pdk import pdk as pdk_lib


def load(
    pdk: pdk_lib.Pdk, pdk_list: list_pb2.PdkList | None = None
) -> list[estimate_part_pb2.EstimatePart]:
    """`pdk`'s estimates of a mismatch, each resolved from `pdk`'s manifest."""
    return estimates.load_fills(
        pdk,
        list_pb2.ESTIMATE_FILLS_MISMATCH,
        estimate_part_pb2.EstimatePart,
        pdk_list=pdk_list,
    )
