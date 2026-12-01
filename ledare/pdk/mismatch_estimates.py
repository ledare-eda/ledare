# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Ledare's estimates of a mismatch that a PDK's models don't draw, which a
spec check's planning and reports, the symmetry check's units of resistors
and capacitors, the sweeps and the conformance tests deal (`PdkEstimate.mismatch` in estimates.proto): those of `ESTIMATES` in
ledare/listing.bzl that fill `mismatch`, through a listing of their own
(`mismatch_estimates_listing`, estimates.bzl), so that an estimate of
another kind, which none of these programs reads, reruns none of them
(docs/internal/decisions/pdks_and_tools.md, "Estimates").
"""

from __future__ import annotations

from ledare.pdk import estimate_part_pb2, estimates
from ledare.pdk import pdk as pdk_lib
from ledare.pdk.mismatch_estimates_listing import ESTIMATES

LISTED = estimates.listed(ESTIMATES)


def load(pdk: pdk_lib.Pdk) -> list[estimate_part_pb2.EstimatePart]:
    """`pdk`'s estimates of a mismatch, each from its library
    (`//ledare/pdk:<pdk>_<name>`), which must be in the runfiles."""
    return estimates.load(pdk, sorted(LISTED), LISTED, estimate_part_pb2.EstimatePart)
