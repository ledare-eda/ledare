# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""PDKs at another tap distance than their descriptors give, for Ledare's
tests and probes.

`at_tap_distance` gives a copy of a PDK with every step of every class's
rules at one figure. `fixture_pdk` gives a PDK as a fixture of Ledare's
whose subject isn't the tap distance draws it where its descriptor's
figure would refuse it (decisions/rows.md, "A fixture of Ledare's whose
subject isn't the tap distance draws sky130A at Magic's 15 um, ..."):
sky130A at 15 um, as Magic's drc(full) codes LU.2 and LU.3, which its DRC
then passes, and every other PDK as its descriptor gives it."""

from __future__ import annotations

import dataclasses
import functools

from ledare.pdk import figures, pdk_pb2
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import testing as pdk_testing

# The tap distance at which a fixture draws a PDK whose descriptor's figure
# would refuse it: on sky130A, the 15 um from a tap to which Magic's
# drc(full) holds every diffusion (LU.2 and LU.3), its coding of SkyWater's
# "Low tap density (15um between taps)" in areaid.ld (sky130A.txtpb).
FIXTURE_TAP_DISTANCE_NM = {"sky130A": 15_000}


def at_tap_distance(pdk: pdk_lib.Pdk, distance_nm: int) -> pdk_lib.Pdk:
    """A copy of `pdk` whose tap distance is `distance_nm` at every step of
    every class's rules: a PDK of the same name, whose cells a layout draws
    and caches as its own. Raises ValueError where the
    descriptor doesn't answer the hazard by its figures."""
    descriptor = pdk_pb2.Pdk()
    descriptor.CopyFrom(pdk.descriptor)
    hazard = descriptor.signoff.tap_distance
    figures.required(hazard, "tap_distance", pdk=pdk.name)
    for rule in hazard.limits.rules:
        for step in rule.steps:
            step.distance_nm = distance_nm
    return dataclasses.replace(pdk, descriptor=descriptor)


@functools.cache
def fixture_pdk(name: str) -> pdk_lib.Pdk:
    """PDK `name` as a fixture whose subject isn't the tap distance draws it
    where the descriptor's figure would refuse it: at
    `FIXTURE_TAP_DISTANCE_NM`, or as `pdk.load` gives it. One object a
    name, as `pdk.load` gives, so that a layout's cache serves a test's
    cases alike."""
    pdk = pdk_testing.load(name)
    distance = FIXTURE_TAP_DISTANCE_NM.get(name)
    return pdk if distance is None else at_tap_distance(pdk, distance)
