# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Shared gf180mcuD Dualgate in-memory fixture descriptor for Step 1 tests."""

from __future__ import annotations

from ledare.pdk import pdk_pb2
from ledare.pdk import testing as pdk_testing


def gf180_dualgate_fixture() -> pdk_pb2.Pdk:
    """gf180mcuD's descriptor extended in memory with `dualgate` (55/0) and
    `thick_oxide` pointing at it, matching `docs/proposals/mosfet_classes.md`."""
    descriptor = pdk_pb2.Pdk()
    descriptor.CopyFrom(pdk_testing.load("gf180mcuD").descriptor)

    layer = descriptor.layout.layers.add()
    layer.name = "dualgate"
    layer.gds.layer = 55
    layer.gds.datatype = 0
    layer.min_width_nm = 700
    layer.min_space_nm = 440

    marker = descriptor.layout.mos_markers.add()
    marker.layer = "dualgate"
    marker.diffusion_enclosure_nm = 240
    marker.poly_enclosure_nm = 400
    for target, rule_id in (
        ("diff", "DV.3"),
        ("tap", "DV.3"),
        ("poly", ""),
        ("nwell", ""),
    ):
        out = marker.outside.add()
        out.layer = target
        out.space_nm = 240
        out.rule = rule_id
    for name, width, space in (
        ("diff", 300, 360),
        ("tap", 300, 360),
        ("poly", 200, 0),
        ("nwell", 0, 1700),
    ):
        ml = marker.layers.add()
        ml.name = name
        ml.min_width_nm = width
        ml.min_space_nm = space
    for a, b, space, enc in (
        ("poly", "diff", 300, None),
        ("poly", "tap", 300, None),
        ("tap", "diff", 360, None),
        ("diff", "tap", 360, None),
        ("nwell", "diff", 600, 600),
        ("nwell", "tap", 160, 160),
    ):
        r = marker.rules.add()
        r.layer = a
        r.other = b
        r.space_nm = space
        if enc is not None:
            r.enclosure_nm = enc
    marker.uncontacted_nm = 400
    marker.own_wells = True
    marker.cites.extend(("DV.6", "DV.7", "DV.8", "PL.9"))

    entry = descriptor.layout.mos_classes.add()
    entry.device_class = "thick_oxide"
    entry.markers.append("dualgate")
    return descriptor
