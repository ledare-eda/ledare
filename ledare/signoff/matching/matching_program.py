"""The matching check's program as a sweep and a test measure a cell with
it: `report`, the check's report, which its Rust program
(matching_report.rs), the program of a block's
`:<block>_<pdk>_matching_report` action, writes, run as a process on the
files that its action reads (signoff/programs.py): the cell's library and
its circuit, the PDK's descriptor and sign-off file, the answers that it
holds the non-minimum size by, the cells that their blocks' own tests
check, and whose code each placed module is. Its test,
`:<block>_<pdk>_matching`, is ledare/signoff/reading.py's `matching`,
with matching_reading.py's verdict, which the program doesn't contain."""

from __future__ import annotations

from collections.abc import Collection, Mapping

from ledare.circuit import circuit_pb2
from ledare.layout.cell import Cell
from ledare.pdk import check_estimates, signoff_answers_pb2, signoff_pb2
from ledare.pdk import signoff as signoff_lib
from ledare.pdk.pdk import Pdk
from ledare.signoff import programs
from ledare.signoff.matching import matching_origins_pb2, matching_report_pb2
from ledare.signoff.matching.matching_measures import one_cell_per_name

# The program, in the runfiles, as its action builds it.
PROGRAM = "_main/ledare/signoff/matching/matching_report_program"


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
    `tested` are cells that their blocks' own matching tests check, and
    `foreign` the modules that other blocks' code made, by name, with
    whose code each is, neither of which a sweep gives; `filled` the PDK's
    catalogue filled from Ledare's estimates, whose `matching.sizes` the
    non-minimum size holds the groups to and whose fills of it the report
    names, none where it is None, so that the rule isn't measured or
    reported; `signoff` the PDK's sign-off file, whose poly's resistance the
    same wiring meshes a net's poly at, by default `pdk`'s. Two cells of one
    name that draw alike in other orders are refused, which the cells'
    library, holding one cell of a name, would read as the first's."""
    one_cell_per_name(cell)
    answers = signoff_answers_pb2.SignoffAnswers()
    if filled is not None:
        answers.answers.CopyFrom(filled.answers)
        answers.fills.extend(fill.record for fill in filled.fills)
    inputs: dict[str, bytes] = {
        "descriptor": pdk.descriptor.SerializeToString(),
        "signoff": (
            signoff if signoff is not None else signoff_lib.file_of(pdk)
        ).SerializeToString(),
        "cells": _library(cell, pdk.name),
        "circuit": package.SerializeToString(),
        "answers": answers.SerializeToString(),
    }
    arguments = [
        "report",
        f"--pdk={pdk.name}",
        "--descriptor={descriptor}",
        "--signoff={signoff}",
        "--cells={cells}",
        "--circuit={circuit}",
        "--answers={answers}",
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
