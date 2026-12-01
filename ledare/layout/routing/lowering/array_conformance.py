# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Test-only access to the lowering's readings of arrays of cuts, the crate
`array_rule`'s, through a test-only binary (array_conformance.rs), so that
a test reads them without lowering a layout."""

from __future__ import annotations

import subprocess
from collections.abc import Sequence

from python.runfiles import runfiles

from ledare import runfiles as ledare_runfiles
from ledare.layout import cell_pb2
from ledare.layout.cell import Shape
from ledare.layout.routing.lowering import array_conformance_pb2
from ledare.pdk import pdk_pb2


def read_arrays(
    rules: pdk_pb2.Pdk, routed: Sequence[Shape], previous: Sequence[Shape]
) -> array_conformance_pb2.ArrayResponse:
    """Read both the decks' and the stricter rule's arrays through Rust."""
    files = runfiles.Create()
    path = ledare_runfiles.own_path(
        "ledare/layout/routing/lowering/program/array_conformance"
    )
    binary = files.Rlocation(path) if files is not None else None
    if binary is None:
        raise FileNotFoundError(
            "the test-only Rust array reader is not in the runfiles"
        )

    def message(s: Shape) -> cell_pb2.Shape:
        return cell_pb2.Shape(
            layer=s.layer,
            rect=s.rect.proto(),
            net=s.net,
            source=cell_pb2.Shape.Source.Name(s.source),
            relaxed_strip=s.relaxed_strip,
        )

    request = array_conformance_pb2.ArrayRequest(
        rules=rules,
        routed=[message(s) for s in routed],
        previous=[message(s) for s in previous],
    )
    result = subprocess.run(
        [binary],
        input=request.SerializeToString(),
        capture_output=True,
        check=True,
        timeout=60,
    )
    return array_conformance_pb2.ArrayResponse.FromString(result.stdout)
