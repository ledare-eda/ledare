# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The sign-off checks of a layout's cells and circuit, and of a circuit
alone, measured by the action's program, `signoff` in Rust
(ledare/toolbox/signoff/program), run as a process on files
(`programs.run`), for the checks' tests and fixtures
(proposals/done/layout_in_rust.md, step 15g6b): the same report as the action
writes, by the answers that a caller gives, by default each hazard's answer
of the PDK's files (`signoff.answers`) with Ledare's estimates filled in
(`checked_answers`). The fill stays Python (ledare/pdk/check_estimates.py);
the program reads it as the sign-off tool's configuration keeps it
(`tool_config`, ledare/pdk/signoff_tool.proto), its fourteen hazards'
answers and what the report carries of the rest, as the action's
configuration holds the PDK's (proposals/done/pdk_packages.md, "Step 2's toolbox
split", 2.17).

An error that the program raised is raised here as its Python class, with
its words, as main.py raised it in process, in main.py's order: where the
answers' fill, which is Python's, fails, the program reads the cells first
(`signoff cells`), as main.py compared the tops and read the cells before it
filled the answers, so that their refusal is raised before the fill's."""

from __future__ import annotations

from collections.abc import Sequence
from pathlib import Path

from ledare import runfiles as ledare_runfiles
from ledare.circuit import circuit_pb2
from ledare.layout import cell_pb2
from ledare.pdk import (
    check_estimates,
    estimated_figure_pb2,
    estimates_pb2,
    model_bins,
    model_bins_pb2,
    signoff_pb2,
    signoff_tool_pb2,
)
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import signoff as signoff_lib
from ledare.signoff import programs, report_pb2

# The action's program, as the action builds it, in the runfiles of what
# depends on this module.
PROGRAM = ledare_runfiles.own_path("ledare/toolbox/signoff/program/signoff_program")

# The hazards of the catalogue that the program checks, its configuration's
# (`SignoffToolConfig`), in the catalogue's order: each field of it whose
# message has an `answer`.
_DESCRIPTOR = signoff_tool_pb2.SignoffToolConfig.DESCRIPTOR
assert _DESCRIPTOR is not None
TOOL_HAZARDS = tuple(
    field.name
    for field in _DESCRIPTOR.fields
    if field.message_type is not None and "answer" in field.message_type.oneofs_by_name
)

# The hazards of an estimate's figures (`HazardAnswers`), in its order: each field
# of it whose message has an `answer`.
_FIGURES = signoff_pb2.HazardAnswers.DESCRIPTOR
assert _FIGURES is not None
HAZARDS = tuple(
    field.name
    for field in _FIGURES.fields
    if field.message_type is not None and "answer" in field.message_type.oneofs_by_name
)


def checked_answers(
    pdk: pdk_lib.Pdk, estimated: Sequence[estimates_pb2.PdkEstimate] | None = None
) -> check_estimates.Filled[signoff_pb2.HazardAnswers]:
    """Each hazard's answer of `pdk`'s files (`signoff.answers`) with each
    figure of the checks' that it leaves out filled from `estimated`, by
    default the PDK package's estimates of them, each from its library
    (`check_estimates.filled`), as the sign-off tool's fill fills them."""
    if estimated is None:
        estimated = check_estimates.load(
            pdk, check_estimates.SIGNOFF_ANSWERS, estimates_pb2.PdkEstimate
        )
    return check_estimates.filled(signoff_lib.answers(pdk), estimated)


# Each fill whose record its estimate's words don't make, by its hazard,
# with the error that making it raised.
_Refused = list[tuple[str, Exception]]


def tool_config(
    answers: signoff_pb2.HazardAnswers,
    fills: Sequence[estimated_figure_pb2.EstimatedFigure],
    matched_cut_guidelines: Sequence[signoff_pb2.MatchedCutGuideline] = (),
) -> signoff_tool_pb2.SignoffToolConfig:
    """The sign-off tool's configuration of `answers`, every hazard's answer
    filled, and `fills`, its fill's records, as the program reads it: the
    program's hazards' answers (`TOOL_HAZARDS`), the package's matched cuts'
    guidelines, `matched_cut_guidelines`, every hazard that `answers`
    answers as unchecked, with its reason, in their order (`HAZARDS`), and
    the records."""
    config = signoff_tool_pb2.SignoffToolConfig()
    for hazard in TOOL_HAZARDS:
        if answers.HasField(hazard):
            getattr(config, hazard).CopyFrom(getattr(answers, hazard))
    config.matched_cut_guidelines.extend(matched_cut_guidelines)
    for hazard in HAZARDS:
        if not answers.HasField(hazard):
            continue
        answer = getattr(answers, hazard)
        if answer.WhichOneof("answer") == "unchecked":
            config.unchecked.add(hazard=hazard, reason=answer.unchecked.reason)
    config.fills.extend(fills)
    return config


def _config_file(
    pdk: pdk_lib.Pdk,
    filled: check_estimates.Filled[signoff_pb2.HazardAnswers],
) -> tuple[bytes, _Refused]:
    """`filled` as the sign-off tool's configuration on `pdk` keeps it
    (`tool_config`), with the package's matched cuts' guidelines, of its DRC
    tool's judge configuration where it has one, and the fills whose records their
    estimates' words don't make (`Fill.record`).
    Such a fill is kept as the words that the program reads of it, its
    hazard's, its figure's and its estimate's name, as it reads which
    hazards a fill fills, and its error is raised after the program measured
    where its hazard's check ran (`_recorded`), as main.py's
    `record_estimated` made the records of the checks that ran alone, last."""
    records: list[estimated_figure_pb2.EstimatedFigure] = []
    refused: _Refused = []
    for fill in filled.fills:
        try:
            records.append(fill.record)
        except Exception as error:  # noqa: BLE001 - raised as main.py raised it
            records.append(
                estimated_figure_pb2.EstimatedFigure(
                    hazard=fill.hazard,
                    figure=fill.figure,
                    field=fill.field,
                    estimate=fill.name,
                )
            )
            refused.append((fill.hazard, error))
    guidelines = signoff_lib.matched_cut_guidelines(pdk)
    return tool_config(filled.answers, records, guidelines).SerializeToString(), refused


def _recorded(
    found: report_pb2.SignoffReport, refused: _Refused
) -> report_pb2.SignoffReport:
    """`found`, or the error of the first fill whose record wasn't made of a
    hazard whose check ran, checked or errored, in their order, as
    main.py's `record_estimated` raised it."""
    ran = {*found.checked, *(error.hazard for error in found.errors)}
    descriptor = signoff_pb2.HazardAnswers.DESCRIPTOR
    assert descriptor is not None
    first = min(
        (
            (descriptor.fields_by_name[hazard].index, at)
            for at, (hazard, _) in enumerate(refused)
            if hazard in ran
        ),
        default=None,
    )
    if first is not None:
        raise refused[first[1]][1]
    return found


def _files(
    pdk: pdk_lib.Pdk,
    filled: check_estimates.Filled[signoff_pb2.HazardAnswers],
    bins: model_bins_pb2.ModelBins | None,
) -> tuple[dict[str, bytes | Path], _Refused]:
    config, refused = _config_file(pdk, filled)
    files: dict[str, bytes | Path] = {
        "descriptor": pdk.descriptor.SerializeToString(),
        "config": config,
    }
    if bins is not None:
        files["bins"] = bins.SerializeToString()
    else:
        try:
            files["bins"] = model_bins.path(pdk)
        except (FileNotFoundError, ValueError):
            pass
    return files, refused


def _arguments(command: str, files: dict[str, bytes | Path]) -> list[str]:
    """The program's command line of `command`, each of `files` and the
    report by its path (`programs.run`). The PDK is its descriptor's file,
    whose name the program reads, so that no name crosses on the command
    line, which holds no null character."""
    return [
        command,
        *(f"--{name}={{{name}}}" for name in files),
        "--report={report}",
    ]


def measure(
    library: cell_pb2.Library,
    package: circuit_pb2.Package,
    pdk: pdk_lib.Pdk,
    answers: signoff_pb2.HazardAnswers | None = None,
    estimated: Sequence[estimates_pb2.PdkEstimate] | None = None,
    bins: model_bins_pb2.ModelBins | None = None,
    filled: check_estimates.Filled[signoff_pb2.HazardAnswers] | None = None,
) -> report_pb2.SignoffReport:
    """The sign-off report of the cells of `library`, a layout's, whose
    circuit is `package`, on `pdk`, as the action's program writes it
    (`signoff report`): by `answers`, by default each hazard's answer of the
    PDK's files, with each figure that it leaves out filled from
    `estimated`, by default Ledare's estimates (`checked_answers`); or by
    `filled`, the answers filled already. The device sizes
    hold a transistor to `bins`, by default the bins of the PDK's models."""
    cells = {
        "cells": library.SerializeToString(),
        "circuit": package.SerializeToString(),
    }
    try:
        if filled is not None:
            if answers is not None or estimated is not None:
                raise ValueError("the answers are filled already: give no others")
        elif answers is None:
            filled = checked_answers(pdk, estimated)
        else:
            filled = check_estimates.filled(answers, estimated or [])
    except Exception:
        # The cells' refusal first, as main.py read the cells before it
        # filled the answers; else the fill's error.
        programs.run(
            PROGRAM, ["cells", "--cells={cells}", "--circuit={circuit}"], cells, []
        )
        raise
    given, refused = _files(pdk, filled, bins)
    files = {**cells, **given}
    found = programs.run(PROGRAM, _arguments("report", files), files, ["report"])
    return _recorded(report_pb2.SignoffReport.FromString(found["report"]), refused)


def measure_circuit(
    package: circuit_pb2.Package,
    pdk: pdk_lib.Pdk,
    answers: signoff_pb2.HazardAnswers | None = None,
) -> report_pb2.SignoffReport:
    """The sign-off report of the checks that read the circuit `package`
    alone, as the action's program writes it (`signoff circuit`), for a
    sweep that draws no layout: the well bias, the device sizes, the MOS
    capacitors' gate area and the speed-critical fanout, by `answers`, by
    default each hazard's answer of the PDK's files with Ledare's estimates
    (`checked_answers`), with every hazard that the PDK answers as
    unchecked."""
    if answers is None:
        filled = checked_answers(pdk)
    else:
        filled = check_estimates.filled(answers, [])
    given, refused = _files(pdk, filled, None)
    files = {"circuit": package.SerializeToString(), **given}
    found = programs.run(PROGRAM, _arguments("circuit", files), files, ["report"])
    return _recorded(report_pb2.SignoffReport.FromString(found["report"]), refused)
