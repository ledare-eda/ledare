"""LVS of a block's layout against its schematic, and the extraction of a
layout that passes it: what LVS's report action (ic/ledare/layout/lvs.py),
a sweep and tests run (`lvs_report`, `extract_verified`). A module of its
own, which loads LVS's report alone and none of the other checks' code, so
that a change to another check's report or code reruns no LVS
(decisions/verification.md, "A report is in a file that only its readers
load").
"""

from __future__ import annotations

from collections.abc import Callable
from dataclasses import dataclass
from pathlib import Path

from ic.ledare.layout import dummies as dummies_lib
from ic.ledare.layout import eda, extracted, lvs_report_pb2
from ic.ledare.parallel import map_conditions
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.schematic.schematic import Block


def lvs_report(
    magic: Path, netgen: Path, pdk: pdk_lib.Pdk, gds: Path, spice: Path, workdir: Path
) -> lvs_report_pb2.LvsReport:
    """Compares the top cell of `gds` with the subcircuit of the same name in
    `spice`, in `workdir`."""
    gds_sha256 = eda.gds_sha256(gds)
    cell, layout_netlist = eda.extract(magic, pdk, gds, workdir)
    result = eda.lvs(netgen, pdk, (layout_netlist, cell), (spice, cell), workdir)
    return lvs_report_pb2.LvsReport(
        cell=cell,
        pdk=pdk.name,
        netlists_match=result.netlists_match,
        properties_match=result.properties_match,
        result=result.result,
        gds_sha256=gds_sha256,
    )


@dataclass(frozen=True)
class PostLayout:
    """A layout that passes LVS, extracted for post-layout simulation."""

    # The extracted netlist, as a block to simulate in place of the schematic.
    block: Block
    lvs: lvs_report_pb2.LvsReport
    # The extracted netlist's file.
    netlist: Path


def extract_verified(
    magic: Path,
    netgen: Path,
    pdk: pdk_lib.Pdk,
    gds: Path,
    schematic: Block,
    workdir: Path,
    dummies: dummies_lib.ByModule | None = None,
) -> PostLayout:
    """Runs LVS of `gds` against `schematic` and extracts its parasitics,
    within the worker budget, in `workdir` (`schematic.spice`, `lvs/`, `pex/`), with
    the `dummies` that the layout's cells report (by module, as
    `dummies.by_module` gives them), which LVS compares as devices of their
    modules and the extraction's names check takes as dummies. Raises
    extracted.UnverifiedError, with the LVS report, if it doesn't pass
    LVS."""
    workdir.mkdir(parents=True, exist_ok=True)
    spice = workdir / "schematic.spice"
    spice.write_text(
        dummies_lib.netlist(schematic.package, dummies or {}, pdk.descriptor)
    )

    def run_lvs() -> lvs_report_pb2.LvsReport:
        report = lvs_report(magic, netgen, pdk, gds, spice, workdir / "lvs")
        # Report an LVS failure before inspecting a PEX failure.
        extracted.require_lvs(report)
        return report

    def run_pex() -> Path:
        return eda.extract_parasitics(
            magic, pdk, gds, workdir / "pex", schematic.package, dummies
        )

    tasks: list[Callable[[], lvs_report_pb2.LvsReport | Path]] = [run_lvs, run_pex]
    report, path = map_conditions(lambda task: task(), tasks)
    assert isinstance(report, lvs_report_pb2.LvsReport)
    assert isinstance(path, Path)
    block = extracted.block(schematic, path.read_text(), report)
    return PostLayout(block=block, lvs=report, netlist=path)
