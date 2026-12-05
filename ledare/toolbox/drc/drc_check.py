# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""DRC of a layout as its build action checks it, for tests: the DRC package's
configured decks run in process (`runner.check`), then the run's report adapted
for Ledare by the action's own adapter, the Rust program `drc_adapt`
(adapter.rs, proposals/done/layout_in_rust.md, step 15i), run as a process on
files (programs.py). The action itself runs the package's program,
`//third_party/drc:check`, and the adapter (layout.bzl's `drc_actions`)."""

from __future__ import annotations

from pathlib import Path

from ledare import runfiles as ledare_runfiles
from ledare.layout import cell, cell_pb2
from ledare.pdk import pdk as pdk_lib
from ledare.pdk.pdk import Pdk
from ledare.signoff import programs
from ledare.signoff.drc import drc_report_pb2
from third_party.drc import report_pb2, runner
from third_party.drc.resources import Resources, load_configuration, locate_package

# The adapter, as the action builds it, in the runfiles of what depends on
# this module.
ADAPTER = ledare_runfiles.own_path("ledare/toolbox/drc/drc_adapt_program")


# The module of the cells' refusals, which the adapter raises by its class
# (`programs.raised` finds the class of its module): carried, so that a
# caller that depends on this module alone meets a CellError as the Python
# raised it.
CELL_ERROR = cell.CellError


def adapt(
    report: report_pb2.Report, cells: cell_pb2.Library | bytes | None = None
) -> drc_report_pb2.DrcReport:
    """The DRC package's `report` adapted for Ledare by the action's adapter
    (`drc_adapt`), with the layout's cells, a `Library` or its bytes, where
    given: mandatory rules and guideline outputs kept apart."""
    inputs = {"report": report.SerializeToString(deterministic=True)}
    arguments = ["--report={report}", "--drc={drc}"]
    if cells is not None:
        inputs["cells"] = (
            cells.SerializeToString() if isinstance(cells, cell_pb2.Library) else cells
        )
        arguments.append("--cells={cells}")
    adapted = programs.run(ADAPTER, arguments, inputs, ["drc"])
    return drc_report_pb2.DrcReport.FromString(adapted["drc"])


def drc_report(
    pdk: Pdk,
    gds: Path,
    workdir: Path,
    cells: Path | None = None,
) -> drc_report_pb2.DrcReport:
    """Run all configured decks on `gds`, its one top cell, writing their
    native files below `workdir`, and adapt their report for Ledare, with
    the layout's cells of the message at `cells`, where given, keeping
    guideline findings separate."""
    name = pdk.name
    tops = runner.top_cells(gds)
    if len(tops) != 1:
        raise ValueError(f"{gds} must have one top cell, got {tops}")
    config = load_configuration(locate_package(f"{name}/decks.binpb"))
    resources = Resources.pinned(
        pdk_lib.root(pdk),
        package_root=locate_package(f"{name}/own.drc").parent.parent,
        output_kinds=locate_package(f"{name}/output_kinds.binpb"),
    )
    found = runner.check(config, gds, tops[0], workdir, resources)
    return adapt(found, cells.read_bytes() if cells is not None else None)
