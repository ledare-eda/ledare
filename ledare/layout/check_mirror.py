# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""check_test.py's cells drawn from their procedural scripts (`drawn`), and
its grouped mirror, a 1 : 2 current mirror of 2 x 1 um fingers drawn as
`M2 M1 M2` (testdata/check_grouped.stk.star), whose symmetry calibration
its tests read: its extraction's typed result, with its parasitics by
Magic, as the extraction's action extracts a block's (`extraction`), and
its cases, each its spec on a PDK and that extraction, of which the package's generator writes
what its calibration is planned of (pool_inputs.py), whose pools are the
pool rules' targets (ledare/signoff/fixture_pools.bzl's
`signoff_fixture_symmetry`): `mirror`, of the spec that declares its DC
state, and `mirror_unbiased`, of the spec that declares none. An action's
program carries it, so it holds no test's judging code."""

from __future__ import annotations

import tempfile
from collections.abc import Callable, Mapping
from pathlib import Path
from typing import Any

from ledare.circuit import extraction_pb2
from ledare.layout import extraction_check, gds, placed_rows_testing
from ledare.layout.cell import Cell
from ledare.layout.tech import Tech
from ledare.parameters_pb2 import NoParameters, NoRequirements
from ledare.pdk import pdk as pdk_lib
from ledare.runfiles import own_path
from ledare.schematic.procedural.testing import schematic_script
from ledare.schematic.schematic import Block
from ledare.signoff.fixture_specs import fixture_specs
from ledare.signoff.pool_inputs import Pool
from ledare.spec.spec import Spec

# The cells' procedural scripts (`testdata/check_*.stk.star`), drawn
# through `script_layout` + `draw` (proposals/done/layout_in_rust.md, step
# 17), and the descriptors of their parameters.
TESTDATA = Path(__file__).parent / "testdata"
CASES_DESCRIPTORS = own_path("ledare/layout/stick/cases/cases_descriptors.binpb")

# A 1 : 2 mirror as M2 M1 M2 over a tap: M2's drains on one track, the
# diode M1 joined to the gates.
GROUPED = TESTDATA / "check_grouped.stk.star"


def drawn(block: Block, pdk: pdk_lib.Pdk, script: Path) -> Cell:
    """`block`'s layout, drawn from procedural script `script` through Rust."""
    cell, _ = placed_rows_testing.draw_script(
        block,
        pdk,
        script.read_text(),
        label=f"//ledare/layout:{script.name.removesuffix('.stk.star')}",
        descriptors=placed_rows_testing.runfile(CASES_DESCRIPTORS),
        name=script.name,
    )
    return cell


# A 1 : 2 current mirror of 2 x 1 um fingers, the diode M1 on iin, its
# members a moderate group, as the current mirror block's.
grouped_mirror = schematic_script(
    "grouped_mirror",
    """
    ports([inout("iin"), inout("iout"), ground("vss")])
    nmos("M1", "core", d = net("iin"), g = net("iin"), s = net("vss"), b = net("vss"), w = 4000, l = 1000, fingers = 2, multiplier = 1)
    nmos("M2", "core", d = net("iout"), g = net("iin"), s = net("vss"), b = net("vss"), w = 4000, l = 1000, fingers = 2, multiplier = 2)
    intents([moderate_match([part("M1"), part("M2")])])
    """,
    module=__name__,
)


def extraction(pdk: pdk_lib.Pdk, magic: Path | None) -> extraction_pb2.Extraction:
    """The grouped mirror on `pdk`, drawn as `M2 M1 M2` and extracted with
    its parasitics by `magic`, the extraction's typed result."""
    if magic is None:
        raise ValueError("the grouped mirror's netlist is extracted with Magic")
    block = grouped_mirror(NoParameters(), pdk)
    with tempfile.TemporaryDirectory() as directory:
        path = Path(directory) / "mirror.gds"
        gds.write(drawn(block, pdk, GROUPED), Tech(pdk), path)
        written = extraction_check.extract_parasitics(
            magic.absolute(), pdk, path, Path(directory) / "pex", block.package
        )
        return extraction_pb2.Extraction.FromString(written.read_bytes())


def spec_of(name: str) -> Callable[[pdk_lib.Pdk], Spec[Any, Any]]:
    """The grouped mirror's spec of the fixture spec `name` on a PDK."""

    def spec(pdk: pdk_lib.Pdk) -> Spec[Any, Any]:
        return fixture_specs.spec_class(name)(
            grouped_mirror(NoParameters(), pdk),
            pdk,
            NoParameters(),
            requirements=NoRequirements(),
        )

    return spec


POOLS: Mapping[str, Pool] = {
    name: Pool(spec_of(name), extraction) for name in ("mirror", "mirror_unbiased")
}
