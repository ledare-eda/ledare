# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A 1 : 2 current mirror of the symmetry check's tests, whose calibration
its tests read: its schematic, its extraction's typed result written out as
Magic names its nets and devices, and its cases, each its spec on a PDK and its
netlist, of which the package's generator writes what its calibration is
planned of (pool_inputs.py), whose pools are the pool rules' targets
(fixture_pools.bzl's `signoff_fixture_symmetry`): `mirror`, of the spec
that declares its DC state, and `mirror_unbiased`, of the spec that
declares none (fixture_pools_test.py). An action's program carries it, so
it holds no test's judging code."""

from __future__ import annotations

from collections.abc import Callable, Mapping
from pathlib import Path
from typing import Any

from ledare import units
from ledare.circuit import extraction_pb2
from ledare.parameters_pb2 import NoParameters, NoRequirements
from ledare.pdk import pdk as pdk_lib
from ledare.schematic.procedural.testing import schematic_script
from ledare.signoff.fixture_specs import fixture_specs
from ledare.signoff.pool_inputs import Pool
from ledare.spec.spec import Spec

# A 1 : 2 current mirror, the diode M1 on iin, its members a moderate group,
# of the mirror's spec's ports (fixture_specs/mirror.bench).
mirrored = schematic_script(
    "mirrored",
    """
    ports([inout("iin"), inout("iout"), ground("vss")])
    nmos("M1", "core", d = net("iin"), g = net("iin"), s = net("vss"), b = net("vss"), w = 2000, l = 1000)
    nmos("M2", "core", d = net("iout"), g = net("iin"), s = net("vss"), b = net("vss"), w = 2000, l = 1000, multiplier = 2)
    intents([moderate_match([part("M1"), part("M2")])])
    """,
    module=__name__,
)


def extraction(pdk: pdk_lib.Pdk) -> extraction_pb2.Extraction:
    """The mirror's extraction's typed result, as Magic names its nets and
    devices: each MOSFET of the PDK's core NMOS cell, M2's two units apart,
    and their sources through the wiring's resistance to vss."""
    cell = pdk.device_class("core").nmos(w=units.um(2), l=units.um(1)).cell
    pins = ["iin", "iout", "vss"]
    found = extraction_pb2.Extraction(
        subcircuit="mirrored",
        ports=pins,
        own_fill=extraction_pb2.Extraction.OwnFill(),
        text=extraction_pb2.Extraction.Text(
            pins=pins, widths=[len(pins)], ends=[".ends"], tail=[""]
        ),
    )
    for name, nets in (
        ("X0", ["iin", "iin", "vss.s0", "vss"]),
        ("X1", ["iout", "iin", "vss.s1", "vss"]),
        ("X2", ["iout", "iin", "vss.s2", "vss"]),
    ):
        found.cards.add(
            name=name, device=extraction_pb2.Extraction.Device(cell=cell, nets=nets)
        )
    for index, value in enumerate(("1", "2", "3")):
        found.cards.add(
            name=f"R{index}",
            resistor=extraction_pb2.Extraction.Parasitic(
                nets=["vss", f"vss.s{index}"], value=value
            ),
        )
    return found


def spec_of(name: str) -> Callable[[pdk_lib.Pdk], Spec[Any, Any]]:
    """The mirror's spec of the fixture spec `name` on a PDK."""

    def spec(pdk: pdk_lib.Pdk) -> Spec[Any, Any]:
        return fixture_specs.spec_class(name)(
            mirrored(NoParameters(), pdk),
            pdk,
            NoParameters(),
            requirements=NoRequirements(),
        )

    return spec


def _extraction(pdk: pdk_lib.Pdk, magic: Path | None) -> extraction_pb2.Extraction:
    return extraction(pdk)


POOLS: Mapping[str, Pool] = {
    name: Pool(spec_of(name), _extraction) for name in ("mirror", "mirror_unbiased")
}
