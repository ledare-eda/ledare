# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""gf180mcuD's descriptor with Dualgate, for the tests that vary it in
memory: a copy of the shipped descriptor, which carries the `dualgate` layer,
its marker and the `thick_oxide` entry (docs/proposals/done/mosfet_classes.md,
step 4)."""

from __future__ import annotations

from ledare.pdk import pdk_pb2
from ledare.pdk import testing as pdk_testing


def gf180_dualgate_fixture() -> pdk_pb2.Pdk:
    """A copy of gf180mcuD's shipped descriptor, which a test may vary,
    holding that it still names `dualgate` (55/0) and `thick_oxide` under
    it."""
    descriptor = pdk_pb2.Pdk()
    descriptor.CopyFrom(pdk_testing.load("gf180mcuD").descriptor)
    layers = {layer.name: layer for layer in descriptor.layout.layers}
    assert "dualgate" in layers, "gf180mcuD draws no dualgate layer"
    assert (layers["dualgate"].gds.layer, layers["dualgate"].gds.datatype) == (55, 0)
    assert [m.layer for m in descriptor.layout.mos_markers] == ["dualgate"]
    entries = {e.device_class: list(e.markers) for e in descriptor.layout.mos_classes}
    assert entries.get("thick_oxide") == ["dualgate"], entries
    return descriptor
