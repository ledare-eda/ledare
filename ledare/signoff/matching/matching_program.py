# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The matching check's program as a sweep and a test measure a cell with
it: `report`, the check's report, which its Rust program
(matching_report.rs, of the crate `matching_check`, report.rs), the
program of a block's `:<block>_<pdk>_matching_report` action, writes, run
as a process on the files that its action reads (signoff/programs.py):
the cell's library and its circuit, the PDK's descriptor and its matching
configuration, of the figures that it holds the non-minimum size by and
poly's resistance, the cells that their blocks' own tests check, and whose
code each placed module is. Its
test, `:<block>_<pdk>_matching`, is ledare/signoff/reading.py's
`matching`, with matching_reading.py's verdict, which the program doesn't
contain. What the check measures and why is the crate's to say: the rules
are matching_measures.rs's and passives.rs's, the same wiring wiring.rs's,
the cell's reading cell.rs's."""

from __future__ import annotations

from collections.abc import Collection, Mapping

from ledare import runfiles as ledare_runfiles
from ledare.circuit import circuit_pb2
from ledare.layout.cell import Cell
from ledare.pdk import check_estimates, estimates_pb2, signoff_pb2
from ledare.pdk import signoff as signoff_lib
from ledare.pdk.pdk import Pdk
from ledare.signoff import programs
from ledare.signoff.matching import (
    matching_config_pb2,
    matching_origins_pb2,
    matching_report_pb2,
)

# The program, in the runfiles, as its action builds it.
PROGRAM = ledare_runfiles.own_path("ledare/signoff/matching/matching_report_program")

# The equal metal's tolerance, of the gate area, the crate's
# (matching_measures.rs's `METAL`), which the layout's statements hold
# theirs to (statements.py; a test holds the two equal).
METAL = 0.01

# The layers that are metal over a gate, which the same metal reads: SKY130's
# local interconnect, the metals, and MIM capacitors' top plates
# (matching_measures.rs's `METALS`).
METALS = ("li", "m1", "m2", "m3", "m4", "m5", "capm")

# The conductors below the metals that another net's can lie over or under
# a unit, as GF180MCU's MP.10 names them, "metal, poly or salicided
# diffusion": diffusion, taps and poly of a net, as a channel's diffusion
# and a resistor's body have none (matching_measures.rs's `UNDER_METALS`).
UNDER_METALS = ("diff", "tap", "poly")


def answers(pdk: Pdk) -> check_estimates.Filled[signoff_pb2.Signoff]:
    """`pdk`'s own figures of the matching check filled from Ledare's
    estimates of them, as its matching configuration keeps them
    (ledare/pdk_matching.bzl), for a sweep and a test: the non-minimum
    size's multiple, the PDK's or its estimate's."""
    estimated = check_estimates.load(pdk, ("matching",), estimates_pb2.PdkEstimate)
    own = signoff_pb2.Signoff()
    own.matching.CopyFrom(signoff_lib.matching_figures(pdk))
    return check_estimates.filled(own, estimated)


def _drawn(cell: Cell) -> tuple[object, ...]:
    """What `cell` draws, in its order: its shapes, its instances and its
    pins, as the cell's reading reads them."""
    return (
        tuple((s.layer, s.rect, s.net, s.scope) for s in cell.shapes),
        tuple((i.name, i.cell.name, i.transform) for i in cell.instances),
        tuple((p.net, p.layer, p.rect) for p in cell.pins),
    )


def one_cell_per_name(top: Cell) -> None:
    """Refuses two cells of one name in `top`'s hierarchy that draw alike
    but in another order, which the cells' library, holding one cell of a
    name by its fingerprint, would read as the first's (a ValueError): no
    drawing makes them, as a drawing's cells of one name are one cell. Two
    of other drawings the library refuses itself, `Cell.cells`' CellError.
    Linear in the cells: a fingerprint, which walks the cells below, is
    taken only of two cells of one name whose own drawings differ.
    Walked on a stack of its own, so that a hierarchy of any depth is read
    (decisions/layout_library.md, "A cell records each MIM capacitor and
    resistor that it turns a quarter; ...")."""
    named: dict[str, Cell] = {}
    seen: set[int] = set()
    stack = [top]
    while stack:
        cell = stack.pop()
        if id(cell) in seen:
            continue
        seen.add(id(cell))
        known = named.setdefault(cell.name, cell)
        # Each cell's own drawing compared first, which reads no cell below
        # it, and the fingerprints only where two drawings differ, so that
        # the guard's work is linear in the cells: two of other
        # fingerprints the library refuses itself, and the guard leaves
        # them to it.
        if known is not cell and _drawn(known) != _drawn(cell):
            if known.fingerprint() != cell.fingerprint():
                return
            raise ValueError(
                f"two cells named {cell.name} draw alike but in other orders, which "
                "the matching check, reading one cell of a name, can't tell apart"
            )
        stack.extend(instance.cell for instance in cell.instances)


def _library(cell: Cell, pdk: str) -> bytes:
    """`cell`'s library, as its layout action writes one: a ValueError of a
    shape's source that cell.proto doesn't name, which no drawing makes, and
    which the library can't hold."""
    try:
        return cell._library_bytes(pdk)
    except KeyError as error:
        raise ValueError(
            f"{cell.name}'s cells name a shape's source {error.args[0]!r}, which "
            "cell.proto names no source of, so that the matching check, which "
            "reads their library, can't read them"
        ) from error


def report(
    cell: Cell,
    package: circuit_pb2.Package,
    pdk: Pdk,
    tested: Collection[Cell] = (),
    foreign: Mapping[str, str] | None = None,
    filled: check_estimates.Filled[signoff_pb2.Signoff] | None = None,
    signoff: signoff_pb2.Signoff | None = None,
) -> matching_report_pb2.MatchingReport:
    """How well finished `cell` meets the levels of its module's matched
    groups and those of the blocks placed in it, as the program writes it:
    `package` has the circuit's modules, which the cells are named after;
    `pdk`'s descriptor says how its resistors and capacitors are drawn and
    holds the rules that the same wiring reads; `tested` are cells that
    their blocks' own matching tests check, and `foreign` the modules that
    other blocks' code made, by name, with whose code each is, neither of
    which a sweep gives; `filled` the matching figures filled from Ledare's
    estimates (`answers`), whose `matching.sizes` the non-minimum size holds
    the groups to and whose fills of it the report names, none where it is
    None, so that the rule isn't measured or reported; `signoff` answers
    whose poly's resistance the same wiring meshes a net's poly at, by
    default `pdk`'s matching configuration's. The program reads them as the
    PDK's matching configuration (`--config`). Two cells of one name that
    draw alike in other orders are refused (`one_cell_per_name`); what the
    program refuses is raised as its class and words."""
    one_cell_per_name(cell)
    config = matching_config_pb2.MatchingConfig()
    if filled is not None:
        config.matching.CopyFrom(filled.answers.matching)
        config.fills.extend(
            fill.record for fill in filled.fills if fill.hazard == "matching"
        )
    if signoff is not None:
        if signoff.HasField("poly_resistance"):
            config.poly_resistance.CopyFrom(signoff.poly_resistance)
    else:
        given = signoff_lib.matching(pdk)
        if given.HasField("poly_resistance"):
            config.poly_resistance.CopyFrom(given.poly_resistance)
    inputs: dict[str, bytes] = {
        "descriptor": pdk.descriptor.SerializeToString(),
        "cells": _library(cell, pdk.name),
        "circuit": package.SerializeToString(),
        "config": config.SerializeToString(),
    }
    arguments = [
        "report",
        f"--pdk={pdk.name}",
        "--descriptor={descriptor}",
        "--cells={cells}",
        "--circuit={circuit}",
        "--config={config}",
        "--report={report}",
    ]
    for k, child in enumerate(tested):
        inputs[f"tested{k}"] = _library(child, pdk.name)
        arguments.append(f"--tested={{tested{k}}}")
    if foreign is not None:
        origins = matching_origins_pb2.MatchingOrigins(
            foreign=[
                matching_origins_pb2.ForeignModule(module=module, whose=whose)
                for module, whose in sorted(foreign.items())
            ]
        )
        inputs["origins"] = origins.SerializeToString()
        arguments.append("--origins={origins}")
    found = programs.run(PROGRAM, arguments, inputs, ["report"])
    return matching_report_pb2.MatchingReport.FromString(found["report"])
