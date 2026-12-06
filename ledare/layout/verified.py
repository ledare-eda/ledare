# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The extraction of a layout that passes LVS, for post-layout simulation,
which a sweep and tests run (`extract_verified`): LVS and the extraction
with parasitics, each its program run as a process (toolbox/lvs/
lvs_check.py and extraction_check.py), which the build runs as actions of
their own (LVS's program, toolbox/lvs/lvs_main.rs, and the extraction's,
toolbox/extraction/extract_main.rs).
"""

from __future__ import annotations

from collections.abc import Callable
from dataclasses import dataclass
from pathlib import Path

from ledare.circuit import extraction_pb2
from ledare.layout import (
    cell_pb2,
    extracted,
    extraction_check,
    reference_netlist,
    turned,
)
from ledare.layout import dummies as dummies_lib
from ledare.parallel import map_conditions
from ledare.pdk import pdk as pdk_lib
from ledare.schematic.schematic import Block
from ledare.signoff.lvs import lvs_report_pb2
from ledare.toolbox.lvs import lvs_check


@dataclass(frozen=True)
class PostLayout:
    """A layout that passes LVS, extracted for post-layout simulation."""

    # The extracted netlist, as a block to simulate in place of the schematic.
    block: Block
    lvs: lvs_report_pb2.LvsReport
    # The extraction's typed result, and its file.
    extraction: extraction_pb2.Extraction
    path: Path


def extract_verified(
    magic: Path,
    netgen: Path,
    pdk: pdk_lib.Pdk,
    gds: Path,
    schematic: Block,
    workdir: Path,
    dummies: dummies_lib.ByModule | None = None,
    cells: cell_pb2.Library | None = None,
) -> PostLayout:
    """Runs LVS of `gds` against `schematic` and extracts its parasitics,
    within the worker budget, in `workdir` (`schematic.spice`, `lvs/`, `pex/`), with
    the `dummies` that the layout's cells report (by module, as
    `dummies.by_module` gives them), which LVS compares as devices of their
    modules, and the MIM capacitors that the layout's `cells` turn a
    quarter, which LVS's reference states swapped (the crate `turned`'s
    `swap`); the
    extraction reads the `dummies` too, which its names check takes as
    dummies, and the capacitors of the `cells`, which it keeps as the
    schematic has them. Raises
    extracted.UnverifiedError, with the LVS report, if it doesn't pass
    LVS."""
    workdir.mkdir(parents=True, exist_ok=True)
    spice = workdir / "schematic.spice"
    spice.write_text(
        reference_netlist.netlist(
            schematic.package,
            dummies or {},
            pdk,
            turned.by_module(cells) if cells is not None else None,
        )
    )

    def run_lvs() -> lvs_report_pb2.LvsReport:
        report = lvs_check.lvs_report(magic, netgen, pdk, gds, spice, workdir / "lvs")
        # Report an LVS failure before inspecting a PEX failure.
        extracted.require_lvs(report)
        return report

    def run_pex() -> Path:
        # The `dummies` that LVS compares, and the MIM capacitors that the
        # cells turn a quarter.
        return extraction_check.extract_parasitics(
            magic, pdk, gds, workdir / "pex", schematic.package, cells, dummies or {}
        )

    tasks: list[Callable[[], lvs_report_pb2.LvsReport | Path]] = [run_lvs, run_pex]
    report, path = map_conditions(lambda task: task(), tasks)
    assert isinstance(report, lvs_report_pb2.LvsReport)
    assert isinstance(path, Path)
    extraction = extraction_pb2.Extraction.FromString(path.read_bytes())
    block = extracted.of_extraction(schematic, extraction, report).block
    return PostLayout(block=block, lvs=report, extraction=extraction, path=path)
