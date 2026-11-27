"""The extraction of a layout that passes LVS, for post-layout simulation,
which a sweep and tests run (`extract_verified`): LVS, its program run as a
process (signoff/lvs/lvs_check.py), and the extraction with parasitics
(extraction.py), which the build runs as actions of their own (LVS's
program, signoff/lvs/lvs_main.rs, and extract.py).
"""

from __future__ import annotations

from collections.abc import Callable
from dataclasses import dataclass
from pathlib import Path

from ledare.layout import cell_pb2, extracted, extraction, turned
from ledare.layout import dummies as dummies_lib
from ledare.parallel import map_conditions
from ledare.pdk import pdk as pdk_lib
from ledare.schematic.schematic import Block
from ledare.signoff.lvs import lvs_check, lvs_report_pb2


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
    cells: cell_pb2.Library | None = None,
) -> PostLayout:
    """Runs LVS of `gds` against `schematic` and extracts its parasitics,
    within the worker budget, in `workdir` (`schematic.spice`, `lvs/`, `pex/`), with
    the `dummies` that the layout's cells report (by module, as
    `dummies.by_module` gives them), which LVS compares as devices of their
    modules and the extraction's names check takes as dummies, and the
    MIM capacitors that the layout's `cells` turn a quarter, which LVS's
    reference states swapped and the extraction keeps as the schematic has
    them (`turned.py`). Raises
    extracted.UnverifiedError, with the LVS report, if it doesn't pass
    LVS."""
    workdir.mkdir(parents=True, exist_ok=True)
    spice = workdir / "schematic.spice"
    spice.write_text(
        dummies_lib.netlist(
            schematic.package,
            dummies or {},
            pdk.descriptor,
            turned.by_module(cells) if cells is not None else None,
        )
    )

    def run_lvs() -> lvs_report_pb2.LvsReport:
        report = lvs_check.lvs_report(magic, netgen, pdk, gds, spice, workdir / "lvs")
        # Report an LVS failure before inspecting a PEX failure.
        extracted.require_lvs(report)
        return report

    def run_pex() -> Path:
        return extraction.extract_parasitics(
            magic,
            pdk,
            gds,
            workdir / "pex",
            schematic.package,
            dummies,
            turned.standing(cells, pdk.descriptor) if cells is not None else (),
        )

    tasks: list[Callable[[], lvs_report_pb2.LvsReport | Path]] = [run_lvs, run_pex]
    report, path = map_conditions(lambda task: task(), tasks)
    assert isinstance(report, lvs_report_pb2.LvsReport)
    assert isinstance(path, Path)
    block = extracted.block(schematic, path.read_text(), report, pdk)
    return PostLayout(block=block, lvs=report, netlist=path)
