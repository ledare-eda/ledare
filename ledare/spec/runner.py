"""Checks a block against its spec: the program of `ledare_block`'s spec
checks, which plans their simulations and writes their reports.

Builds the block from its generator, parameters and PDK, then runs each test
of the spec at each of its conditions, with the requirements of the block's
use on the PDK, on the results of the simulations that it planned. Each
method and condition is a case, and the cases are dealt to the check's
shards, each a build action (`<check>_report`), round-robin in name order.
A shard writes its report, a SpecReport textproto, to --report, whether or
not the block meets its spec: an expectation that fails, a test that raises
or makes no expectation at a condition, a generator that gives another
circuit when built again in the process, or fingers that a gradient can't
place are in the report, and the check's test, which reads it
(ledare/spec/reading.py), fails. What keeps the check from running at
all fails the action: arguments or files that it can't read, simulations
that aren't the spec's (a generator that builds another circuit in another
process fails so), a layout that doesn't pass LVS, a block that it can't
build, or a spec with no tests; and so does an OSError or a MemoryError,
wherever it is raised,
which says something of the machine rather than the block (`TRANSIENT`), so
that Bazel caches no report of it. The report is deterministic: its
errors' tracebacks name files by their paths in the runfiles, and no object
by its address (`portable`); the action runs with a fixed PYTHONHASHSEED, so
a message that prints a set of names prints it in one order.

Usage (see ledare/spec/report.bzl and simulation.bzl):

    runner --generator=module:function --spec=module:Class
           --parameters-file=<path> [--requirements-file=<path>]
           --pdk=sky130A --block=//blocks/inverter:inverter
           [--cells=<path>] [--extracted=<path> --lvs=<path>]
           [--unsimulated=monte_carlo] [--unsimulated=gradients]
           [--declined-estimate=<estimate> ...]
           [--estimate-override=<estimate>|<value> ...]
           (--report=<path> [--shard-index=i --shard-count=n]
            --simulation-manifest=<path> --simulation-results=<path> ...
            --simulation-mismatch-results=<path> ...
           | --simulation-plan-out=<path> --simulation-requests-out=<path> ...)

Its Monte Carlo samples deal Ledare's estimates of a mismatch that the
PDK's models don't draw too, which it loads by their names
(ledare/pdk/mismatch_estimates.py), from the libraries that its
binary depends on, as ledare.bzl gives it those of its PDK; the planning
records, of each sample, which estimates its netlist dealt, and which
cells whose mismatch the copy of the models adds from the PDK's
documented matching, and each report names them with the tests that
rest on them (`record_chosen`). With --declined-estimate, which a
target's `declined_estimates` gives the planning and the reports alike,
by the estimate's name alone, its samples deal none of that estimate,
leaving its cell's units at their nominal values; with
--estimate-override, which its `estimate_overrides` gives them by the
estimate's name and the target's figure, in % um, they deal it by that
figure; and the reports say so, the reasons being the tests' and the
tables', so that an edit of one reruns no action.

Files are named by their paths in the runfiles, or with --input-paths, as
Bazel's actions name them, by their paths. An argument `@<path>` is a file of
arguments, one a line (ledare/arguments.py).

Without --requirements-file, the spec gets its requirements message with
nothing set, which fails if the message has required fields; a spec that
requires nothing declares NoRequirements, and reads it empty.

With --unsimulated, which a target's `unsimulated` gives the planning and
the reports alike, the check leaves out each test of the spec that declares
a measurement of that kind, `monte_carlo` a `MonteCarlo` population and
`gradients` the `Gradients` cases (`UNSIMULATED`): it plans none of their
simulations and runs none of them, so its reports have nothing of them,
and the tables say why, from the target's BUILD.bazel. A kind of which the
spec has no test, or that leaves none of its tests, fails the planning and
the reports, so that a kind can't outlive its tests.

With --cells, the cells that the block's layout action drew (a binary
Library, cell.proto), the spec's tests can measure the block's layout
(`Spec.layout_size`), and simulate it under a gradient, from its fingers'
places: the runner parses the cells when it starts and builds the cell from
them when a test first asks, rather than drawing the layout again, and a
layout that can't be drawn has failed its layout action, and so this check
fails to build (decisions/specs.md, "Area, power and delay"). Cells of
another module than the block's schematic's are an error. A sweep runs a
spec in process with `run_spec`, which draws its variants' layouts with the
layout generator. With --extracted, the block under test is the netlist
extracted from its layout instead of its schematic (see
ledare/layout/extracted.py), and --lvs is the binary LvsReport of the
layout: if the layout doesn't pass LVS, or the report is of another layout,
the planning and the report fail, without simulating.
"""

from __future__ import annotations

import argparse
import dataclasses
import functools
import importlib
import os
import re
import sys
import tempfile
import threading
import traceback
from collections.abc import Callable, Collection, Mapping, Sequence
from dataclasses import dataclass
from pathlib import Path
from typing import TypeVar

from google.protobuf.message import Message
from python.runfiles import runfiles

from ledare import arguments, parameters, units
from ledare import requirements as requirements_lib
from ledare.circuit import canonical, circuit_pb2, external_spice
from ledare.layout import cell_pb2, child_cells, extracted, extracted_marks, places
from ledare.layout.cell import Cell, from_library
from ledare.layout.child_cells import ChildLayout
from ledare.layout.fingers import FingerError
from ledare.layout.layout import LayoutGenerator
from ledare.parallel import map_conditions
from ledare.pdk import estimate_part_pb2, mismatch_estimates, stress_estimates
from ledare.pdk import estimates as estimates_lib
from ledare.pdk import pdk as pdk_lib
from ledare.quantity import quantity
from ledare.schematic.schematic import Block, Generator
from ledare.signoff.lvs import lvs_report_pb2
from ledare.sim import readback, stress
from ledare.spec import measurement_pb2, preparation_pb2, reports, spec_report_pb2
from ledare.spec import preparation as preparation_lib
from ledare.spec import spec as spec_lib
from ledare.spec.conditions import SUPPLY_CLASS, Condition, supply_cap
from ledare.spec.reports import summarize


def _import(reference: str) -> object:
    module_name, _, attribute = reference.partition(":")
    if not attribute:
        raise ValueError(f"expected module:attribute, got {reference!r}")
    return getattr(importlib.import_module(module_name), attribute)


_Outcome = tuple[list[measurement_pb2.Measurement], spec_report_pb2.TestError | None]

# The part of a path that says where a program ran: the root of its
# runfiles, or of an execution root, which a sandbox, a checkout's output
# base or a remote worker names.
_RUNFILES_ROOT = re.compile(r"[^\s\"']*\.runfiles/")
_EXECUTION_ROOT = re.compile(r"[^\s\"']*/execroot/_main/")


# An object's address in its repr ("<Bench object at 0x7f3a2c1b9d50>"),
# which differs from run to run.
_ADDRESS = re.compile(r"\b0x[0-9a-fA-F]{6,}\b")

# What a check that raises says of the machine it ran on rather than of the
# block: a file that couldn't be opened or read (too many open files, a full
# disk) or memory that ran out. A rerun may not raise it, so it fails the
# action, which Bazel then caches nothing of, rather than being recorded in
# a report that Bazel would cache until an input changed.
TRANSIENT = (OSError, MemoryError)


def portable(message: str) -> str:
    """`message`, such as a traceback, with each file of a program's runfiles
    named by its path in the runfiles ("_main/ledare/spec/runner.py"), and
    each other file in the execution root, such as Python's own, by its path
    there ("external/...", or relative to the working directory), and no
    object's address, so that a report says the same wherever and whenever
    its action ran."""
    message = message.replace(os.getcwd() + "/", "")
    message = _EXECUTION_ROOT.sub("", _RUNFILES_ROOT.sub("", message))
    return _ADDRESS.sub("0x...", message)


def raise_transient(error: BaseException) -> None:
    """Raises `error` again if it, or what it was raised from, is `TRANSIENT`,
    so that it fails the check's action rather than its report."""
    cause: BaseException | None = error
    while cause is not None:
        if isinstance(cause, TRANSIENT):
            raise error
        cause = cause.__cause__


@dataclass(frozen=True)
class Case:
    """A part of a spec check that a shard runs whole, which records what it
    finds in the check's report: a test of the spec at one of its
    conditions, or a check of what the block is built from."""

    # What deals it to a shard, unique in the check.
    name: str
    # The test that a report names its error by, if it raises.
    test: str
    # Records what it finds in the report; what it returns is ignored.
    run: Callable[[], object]


def run_cases(cases: Sequence[Case], report: spec_report_pb2.SpecReport) -> None:
    """Runs `cases`, recording what raises out of one as its test's error,
    but what is `TRANSIENT`: a test of the spec records its own
    (`SpecRun.run_test`)."""
    for case in cases:
        try:
            case.run()
        except Exception as error:  # noqa: BLE001 - reported as the case's error.
            raise_transient(error)
            report.errors.add(test=case.test, message=portable(traceback.format_exc()))


def determinism_case(
    reference: str,
    generator: Generator[Message],
    parameters: Message,
    pdk: pdk_lib.Pdk,
    schematic: Block,
    report: spec_report_pb2.SpecReport,
) -> Case:
    """The case that records an error in `report` if building the block
    again in this process with `generator` ("module:function",
    `reference`) gives another circuit than `schematic`. A
    generator that builds another circuit in another process fails the check
    to build instead, as its simulations aren't the spec's
    (`SpecRun.__init__`)."""

    def check() -> None:
        hashes = {
            canonical.content_hash(generator.build_uncached(parameters, pdk).package)
            for _ in range(2)
        }
        hashes.add(canonical.content_hash(schematic.package))
        if len(hashes) != 1:
            report.errors.add(
                test="determinism",
                message=(
                    f"{reference} is not deterministic: building the block "
                    "several times gave different circuits"
                ),
            )

    return Case("Determinism", "determinism", check)


def places_case(dut: Block, report: spec_report_pb2.SpecReport) -> Case:
    """The case that records an error in `report` if a gradient can't place
    the fingers of `dut`, an extracted netlist with its places."""

    def check() -> None:
        assert dut.places is not None
        try:
            dut.places()
        except (places.PlacesError, FingerError) as error:
            report.errors.add(
                test="places",
                message=f"a gradient can't place the fingers of {dut.name}: {error}",
            )

    return Case("Places", "places", check)


def shard(cases: Sequence[Case], count: int, index: int) -> list[Case]:
    """The cases of shard `index` of `count`: dealt round-robin in name
    order, so that each is in one shard."""
    if count < 1 or not 0 <= index < count:
        raise ValueError(f"no shard {index} of {count}")
    names = sorted(case.name for case in cases)
    selected = {
        name for position, name in enumerate(names) if position % count == index
    }
    return [case for case in cases if case.name in selected]


def record_supply_cap(
    spec: spec_lib.Spec, report: spec_report_pb2.SpecReport, tests: Sequence[str]
) -> None:
    """Records in `report` the cap on the supplies that `spec`'s tests state
    on its PDK (`conditions.supply_cap`), and which of `tests`, the methods
    that the run runs, state a supply above it; nothing where the PDK's
    descriptor gives no figure for it. Each shard of a check records it
    alike, so that their merged report has it as each has."""
    cap = supply_cap(spec.pdk, SUPPLY_CLASS)
    if cap is None:
        return
    recorded = report.supply_cap
    recorded.device_class = cap.supply_class
    recorded.nominal = cap.nominal
    recorded.highest = cap.highest
    recorded.scale = cap.scale
    recorded.kind = cap.kind
    recorded.source = cap.source
    for name in sorted(tests):
        declared = spec_lib.conditions_of(getattr(type(spec), name))
        assert declared is not None
        stated = declared.above_cap(spec.pdk)
        if stated:
            recorded.capped.add(test=name, stated=stated)


def _device_class(pdk: pdk_lib.Pdk, cell: str) -> str:
    """The resistor or capacitor class of `pdk` whose cell is `cell`."""
    for found in (*pdk.descriptor.resistor_classes, *pdk.descriptor.capacitor_classes):
        if found.cell.lower() == cell.lower():
            return found.name
    raise ValueError(f"{pdk.name} has no resistor or capacitor class of {cell}")


# What a run's netlist rests on that the PDK doesn't publish, or leaves out
# of what its models read (`record_resting`): the block's own fill, the
# PDK's generator's, extracted floating (decisions/verification.md, "A
# block's fill is extracted as floating metal, ..."), with the layers that
# it leaves open and Ledare's reading of its stated areas; the extraction's
# nrs and nrd,
# BSIM4's wide and point contacts' forms combined by Ledare where a source's
# or a drain's contacts leave stretches of its width (decisions/
# verification.md, "A transistor's nrs and nrd are Ledare's estimate in
# BSIM4's geometry forms, ..."), a model of Ledare's measured against no
# figure, rough, named where it gives other squares than the wide-contact
# reading alone; and a schematic's transistors without the sa and sb that
# only a layout gives (decisions/netlists_and_simulation.md, "A schematic's
# netlist gives its MOSFETs no sa or sb, ...").
WITHOUT_STRESS = "without the PDK's stress from the diffusion's length"


def _ohms(value: float) -> str:
    """`value` ohms to two significant figures, in the unit that keeps one
    to three digits before the point: 0.0523 -> "52 mΩ", 7.24 -> "7.2 Ω"."""
    rounded = float(f"{value:.2g}")
    scale, unit = next(
        ((s, u) for s, u in ((1e3, "kΩ"), (1.0, "Ω"), (1e-3, "mΩ")) if rounded >= s),
        (1e-6, "µΩ"),
    )
    scaled = rounded / scale
    return f"{scaled:.0f} {unit}" if scaled >= 10 else f"{scaled:.1f} {unit}"


def estimated_squares(counted: extracted_marks.EstimatedSquares) -> str:
    """The words of the extraction's estimate of the nrs and nrd of
    `counted.estimated` of its `counted.total` transistors, where it gives
    other squares than the wide-contact reading alone, with the most that
    it adds to a terminal."""
    which = (
        "its transistor"
        if counted.total == 1
        else f"{counted.estimated} of its {counted.total} transistors"
    )
    return (
        "with Ledare's rough estimate of the diffusion's resistance where a "
        f"source's or a drain's contacts don't span its width, in {which}, "
        f"adding at most {_ohms(counted.ohms)} a terminal"
    )


def own_fill(pdk: pdk_lib.Pdk, found: extracted_marks.OwnFill) -> list[str]:
    """The words of the block's own fill, as the extraction counts it
    (`extracted_marks.own_fill`): its squares, the PDK's generator's,
    extracted floating and taken out exactly, where it has any; the layers
    that it leaves open; and where the PDK asks for no exclusion, the areas
    that it states, by Ledare's reading of them."""
    words: list[str] = []
    if found.squares:
        square, add = ("square", "adds") if found.squares == 1 else ("squares", "add")
        it = "it" if found.squares == 1 else "they"
        words.append(
            f"with its own fill, {found.squares} {square} of "
            f"{pdk.descriptor.verification.fill.reading}, extracted as floating "
            f"metal and taken out exactly as the couplings that {it} {add}"
        )
    if found.open:
        layers = (
            " and ".join(found.open)
            if len(found.open) < 3
            else (", ".join(found.open[:-1]) + " and " + found.open[-1])
        )
        words.append(
            f"without the fill or wiring over it on {layers}, which it leaves "
            "open to what places it"
        )
    reading = pdk.descriptor.layout.stated_fill_exclusions_reading
    if found.stated and reading:
        area = "area" if found.stated == 1 else "areas"
        words.append(f"its fill kept out of {found.stated} stated {area} by {reading}")
    return words


def _has_mosfets(block: Block) -> bool:
    """Whether the circuit of `block`, or of the schematic that it is the
    extraction of, has a MOSFET."""
    source = block.schematic or block
    return any(
        device.WhichOneof("kind") == "mosfet"
        for module in source.package.modules
        if module.WhichOneof("body") == "netlist"
        for device in module.netlist.devices
    )


def with_stress(
    dut: Block,
    pdk: pdk_lib.Pdk,
    stressed: Sequence[estimate_part_pb2.EstimatePart],
    declined: Collection[str] = (),
    overrides: Mapping[str, float] = {},
) -> Block:
    """`dut`, of an extracted netlist, with the scale of `stressed`,
    Ledare's estimate of a finger's stress that the PDK's models leave out
    (`stress_estimates.load(pdk)`), that the netlister writes on each of its
    MOSFETs' instances (`Block.stress_scale`): 0 where `declined` names it,
    the block's own scale where `overrides` gives one, else 1, from the
    record of the block's choice that its report keeps (`chosen_stress`),
    from which its Spec line says it, so that the two can't disagree; a
    schematic as it is, as its fingers have no SA and SB, as on a PDK whose
    models have the stress (decisions/netlists_and_simulation.md, "A
    schematic's netlist gives its MOSFETs no sa or sb, ...")."""
    if not dut.module.HasField("external_spice") or not stressed:
        return dut
    if len(stressed) != 1:
        raise ValueError(
            f"{pdk.name} has {len(stressed)} estimates of a finger's stress, but "
            "its subcircuits take one scale"
        )
    (estimate,) = stressed
    return dataclasses.replace(
        dut, stress_scale=stress_scale(chosen_stress(estimate, 0, declined, overrides))
    )


def with_recorded_stress(dut: Block, report: spec_report_pb2.SpecReport) -> Block:
    """`dut`, of an extracted netlist, with the scale of Ledare's estimate of
    a finger's stress that `report`, a check's or a sweep's report of the
    same netlist, records of the block's choice (`SpecReport.stressed`,
    `stress_scale`), as a tool that simulates a checked netlist again takes
    it, so that it simulates what the check did; as it is where `report`
    records none, as of a netlist without MOSFETs, whose instances then
    need none, or on a PDK without the estimate. Raises ValueError where
    `report` is of another netlist."""
    if not report.stressed:
        return dut
    if (
        report.netlist != spec_report_pb2.SpecReport.EXTRACTED
        or report.module != dut.name
    ):
        raise ValueError(
            f"the report records the stress of {report.module}, not of the "
            f"extracted {dut.name}"
        )
    (chosen,) = report.stressed
    return dataclasses.replace(dut, stress_scale=stress_scale(chosen))


def stress_scale(chosen: spec_report_pb2.ChosenStress) -> float:
    """The scale of an estimate of a finger's stress that the netlister
    writes on each extracted finger's instance, by the block's choice as
    its report records it (`SpecReport.stressed`): 0 where the block
    declines it, its own scale where it gives one, else the estimate's own,
    1."""
    if chosen.declined:
        return 0.0
    return chosen.own_scale or 1.0


def stress_words(
    estimate: estimate_part_pb2.EstimatePart,
    declined: Collection[str] = (),
    overrides: Mapping[str, float] = {},
) -> str:
    """The words of an extracted netlist's fingers shifted by `estimate`,
    or not where `declined` names it, or by the block's own scale of its
    coefficients where `overrides` gives one, as a mismatch's are."""
    if estimate.name in declined:
        return f"without {estimates_lib.ESTIMATED[estimate.firmness]} {estimate.phrase}"
    if estimate.name in overrides:
        return (
            f"with the block's own {estimate.phrase}, {overrides[estimate.name]:g} "
            "times the coefficients, in place of Ledare's estimate"
        )
    return (
        f"with {estimates_lib.FIRMNESS[estimate.firmness]} of the {estimate.phrase}, "
        f"from {estimate.source}"
    )


def record_resting(
    spec: spec_lib.Spec,
    report: spec_report_pb2.SpecReport,
    stressed: Sequence[estimate_part_pb2.EstimatePart] = (),
    declined: Collection[str] = (),
    overrides: Mapping[str, float] = {},
) -> None:
    """Records in `report` what its netlist rests on that the PDK doesn't
    publish, or leaves out of what its models read (`SpecReport.resting`):
    of an extracted netlist, the block's own fill (`own_fill`), Ledare's
    estimate of its transistors' nrs and
    nrd where it gives other squares than the wide-contact reading alone,
    with how many and the most that it adds to a terminal, as the
    extraction counts them (`extracted_marks.estimated_squares`), none
    where none does, and each of `stressed`, Ledare's estimates of a
    finger's stress that the models leave out, that its fingers take or
    that the block declines or scales (`stress_uses`), in the words of
    that (`stress_words`); of a
    schematic's with transistors, the stress of the diffusion's length on a
    PDK whose models have it, or each of `stressed` that the block doesn't
    decline, as a schematic's fingers have no SA and SB. Each shard of a
    check records it alike."""
    del report.resting[:]
    mosfets = _has_mosfets(spec.dut)
    if report.netlist == spec_report_pb2.SpecReport.EXTRACTED:
        module = spec.dut.module
        counted = (
            extracted_marks.estimated_squares(module.external_spice.spice)
            if module.HasField("external_spice")
            else None
        )
        if counted is not None and counted.estimated:
            report.resting.append(estimated_squares(counted))
        filled = (
            extracted_marks.own_fill(module.external_spice.spice)
            if module.HasField("external_spice")
            else None
        )
        if filled is not None:
            report.resting.extend(own_fill(spec.pdk, filled))
        report.resting.extend(
            stress_words(e, declined, overrides)
            for e, _ in stress_uses(spec, stressed, declined, overrides)
        )
    elif mosfets:
        if spec.pdk.descriptor.simulation.diffusion_stress:
            report.resting.append(WITHOUT_STRESS)
        report.resting.extend(
            f"without {estimates_lib.FIRMNESS[e.firmness]} of the {e.phrase}"
            for e in stressed
            if e.name not in declined
        )


def stress_uses(
    spec: spec_lib.Spec,
    stressed: Sequence[estimate_part_pb2.EstimatePart],
    declined: Collection[str] = (),
    overrides: Mapping[str, float] = {},
) -> list[tuple[estimate_part_pb2.EstimatePart, int]]:
    """Of an extracted netlist, each of `stressed` with how many of its
    fingers it shifts, or would, where the block declines it
    (`stress.fingers`): each that shifts one, and each that the block
    declines or scales though none is of its classes; none of a
    schematic's, whose fingers have no SA and SB."""
    module = spec.dut.module
    if not module.HasField("external_spice") or not stressed:
        return []
    spice = external_spice.parse(
        module.name,
        module.external_spice.spice,
        external_spice.vocabulary(spec.pdk.descriptor),
    )
    found = []
    for estimate in stressed:
        count = stress.fingers(
            spice, stress_estimates.cells(spec.pdk, {estimate.name: estimate.stress})
        )
        if count or estimate.name in declined or estimate.name in overrides:
            found.append((estimate, count))
    return found


def chosen_stress(
    estimate: estimate_part_pb2.EstimatePart,
    fingers: int,
    declined: Collection[str] = (),
    overrides: Mapping[str, float] = {},
) -> spec_report_pb2.ChosenStress:
    """The record of `estimate`, Ledare's estimate of a finger's stress, of
    which an extracted netlist's `fingers` take it, or would, and of what
    the block takes of it (`declined`, `overrides`), which a report keeps
    and from which its Spec line says it and the netlister writes its scale
    (`stress_scale`)."""
    return spec_report_pb2.ChosenStress(
        estimate=estimate.name,
        phrase=estimate.phrase,
        firmness=estimates_lib.FIRMNESS[estimate.firmness],
        estimated=estimates_lib.ESTIMATED[estimate.firmness],
        basis=estimates_lib.BASIS[estimate.basis],
        source=estimate.source,
        missing=estimate.missing,
        fingers=fingers,
        declined=estimate.name in declined,
        own_scale=overrides.get(estimate.name, 0.0),
    )


def record_stressed(
    spec: spec_lib.Spec,
    report: spec_report_pb2.SpecReport,
    stressed: Sequence[estimate_part_pb2.EstimatePart],
    declined: Collection[str] = (),
    overrides: Mapping[str, float] = {},
) -> None:
    """Records in `report` each of `stressed`, Ledare's estimates of a
    finger's stress that the models leave out, that its extracted
    netlist's fingers take, or that the block declines or scales though
    none is of its classes, with how many it shifts and what the block
    takes of it (`chosen_stress`, `SpecReport.stressed`), so that the spec
    test can refuse a choice that nothing rests on, or a scale that is the
    estimate's own, and the tests and tables say each choice's reason. Each
    shard of a check records it alike."""
    del report.stressed[:]
    for estimate, count in sorted(
        stress_uses(spec, stressed, declined, overrides), key=lambda u: u[0].name
    ):
        report.stressed.append(chosen_stress(estimate, count, declined, overrides))


def record_netlisted_stress(
    report: spec_report_pb2.SpecReport, plan: preparation_pb2.Preparation
) -> None:
    """Records in each of `report`'s estimates of a finger's stress
    (`record_stressed`) what the check's sessions simulated of it, at every
    stage, as `plan` keeps what the netlister wrote of each session's
    modules of SPICE text (`PreparedInvocation.stressed`), which the spec
    test holds to the block's choice (`reading.estimate_problems`): how
    many distinct sessions simulate an extracted MOSFET instance, how many
    such instances they have in all, how many of them carry a scale, and
    the scales that they carry. An adaptive measurement's earlier stages
    count, though their sessions' results no reader reads any more, as
    their results chose what the last stage simulates. It records, and
    judges nothing. Each shard of a check records it alike, from the whole
    plan."""
    seen: set[tuple[str, bool]] = set()
    sessions = instances = scaled = 0
    scales: set[float] = set()
    for invocation in plan.invocations:
        for session in invocation.stressed:
            key = (session.digest, session.mismatch_models)
            if key in seen:
                continue
            seen.add(key)
            sessions += 1
            for module in session.modules:
                instances += module.instances
                scaled += module.scaled
                scales.update(module.scales)
    for chosen in report.stressed:
        chosen.sessions = sessions
        chosen.instances = instances
        chosen.scaled = scaled
        del chosen.scales[:]
        chosen.scales.extend(sorted(scales))


# How many of a check's problems of its read-backs its report keeps, the
# rest counted, as each is a session's instance, of which a broken model
# would give every one.
_READ_BACK_PROBLEMS = 10


def record_read_back(
    report: spec_report_pb2.SpecReport,
    plan: preparation_pb2.Preparation,
    results: preparation_lib.Results,
    cells: Mapping[str, stress.Coefficients],
) -> None:
    """Records in each of `report`'s estimates of a finger's stress
    (`record_stressed`) what ngspice simulated of it, as each session of
    every stage whose netlist has an extracted MOSFET instance
    (`PreparedInvocation.stressed`) read it back from ngspice's state after
    each seed's analyses (`StressedSession.read_back`,
    ledare/sim/readback.py), held to `cells`' coefficients at the scale
    that its netlist carries, and ngspice's counts of its instances to those
    that the netlist wrote (`StressedSession.mosfets` and `fingers`), which
    the spec test holds to the block's
    choice (`reading.estimate_problems`): how many distinct sessions read
    it back, how many BSIM4 instances they read and how many of them took a
    stress, the scales that their delvto shows, and each problem, naming the
    session, the instance and what ngspice had. A session is a request's:
    one whose solver session shares its read-back with others' (a Monte
    Carlo seed's, ledare/spec/merge/lib.rs) counts it as its own, as
    each holds its own netlist's counts to it. A session that read nothing
    back counts in none, so that the spec test finds it. An adaptive
    measurement's earlier stages count, as `record_netlisted_stress`'s do.
    It records, and judges nothing. Each shard of a check records it alike,
    from the whole plan."""
    if not report.stressed:
        return
    seen: set[tuple[str, bool]] = set()
    sessions = 0
    found = readback.Checked()
    for invocation in plan.invocations:
        for session in invocation.stressed:
            key = (session.digest, session.mismatch_models)
            if key in seen or not session.read_back:
                continue
            seen.add(key)
            sessions += 1
            result = results.read(session.digest, session.mismatch_models)
            outputs = {wave.name: wave.raw for wave in result.waveforms}
            checked = readback.checked(
                outputs,
                session.read_back,
                readback.seeds(outputs),
                session.mismatch_models,
                {scale for module in session.modules for scale in module.scales},
                cells,
                mosfets=session.mosfets,
                fingers=session.fingers,
            )
            found += dataclasses.replace(
                checked,
                problems=tuple(
                    f"session {session.digest}: {problem}"
                    for problem in checked.problems
                ),
            )
    kept = list(found.problems[:_READ_BACK_PROBLEMS])
    if len(found.problems) > _READ_BACK_PROBLEMS:
        kept.append(f"and {len(found.problems) - _READ_BACK_PROBLEMS} more")
    for chosen in report.stressed:
        chosen.read_back_sessions = sessions
        chosen.read_back_instances = found.instances
        chosen.read_back_fingers = found.fingers
        del chosen.read_back_scales[:]
        chosen.read_back_scales.extend(sorted(found.scales))
        del chosen.read_back_problems[:]
        chosen.read_back_problems.extend(kept)


def mismatch_choices(
    estimated: Sequence[estimate_part_pb2.EstimatePart],
    declined: Collection[str],
    overrides: Mapping[str, float],
) -> tuple[frozenset[str], dict[str, float]]:
    """Of what a block declines and overrides of Ledare's estimates, those
    of `estimated`, the estimates of a mismatch that a Monte Carlo sample
    deals (`estimates.dealt`): a run validates them all against every
    estimate that it loaded (`estimates.taken`), and deals these."""
    names = {estimate.name for estimate in estimated}
    return (
        frozenset(name for name in declined if name in names),
        {name: value for name, value in overrides.items() if name in names},
    )


def record_chosen(
    spec: spec_lib.Spec,
    report: spec_report_pb2.SpecReport,
    plan: preparation_pb2.Preparation,
    estimated: Sequence[estimate_part_pb2.EstimatePart],
    declined: Collection[str] = (),
    overrides: Mapping[str, float] = {},
) -> None:
    """Records in `report` the mismatches of Ledare's choosing that the
    Monte Carlo tests of `plan` rest on, as its sessions say what their
    netlists have: each of `estimated`, Ledare's estimates that the run
    loaded, whose cell's units a sample has, which it dealt, by the block's
    own figure where `overrides` gives one, or, where the block declines it
    (`declined`), left at their nominal values, and each that the block
    declines or overrides though no sample has a unit of it, so that its
    test can refuse that; and each cell whose mismatch the copy of the
    models adds from the PDK's documented matching (`MismatchCell.added`);
    each with the tests whose samples have one. Each shard of a check
    records it alike, from the whole plan, so that their merged report has
    it as each has."""
    by_estimate: dict[str, set[str]] = {}
    by_added: dict[str, set[str]] = {}
    for invocation in plan.invocations:
        test = invocation.id.split("/", 1)[0]
        for session in invocation.sessions:
            for name in session.estimates:
                by_estimate.setdefault(name, set()).add(test)
            for cell in session.added:
                by_added.setdefault(cell, set()).add(test)
    del report.chosen[:]
    for estimate in sorted(estimated, key=lambda estimate: estimate.name):
        name = estimate.name
        tests = by_estimate.get(name, set())
        if not tests and name not in declined and name not in overrides:
            continue
        report.chosen.add(
            estimate=name,
            phrase=estimate.phrase,
            firmness=estimates_lib.FIRMNESS[estimate.firmness],
            estimated=estimates_lib.ESTIMATED[estimate.firmness],
            basis=estimates_lib.BASIS[estimate.basis],
            source=estimate.source,
            missing=estimate.missing,
            device_class=_device_class(spec.pdk, estimate.mismatch.cell),
            cell=estimate.mismatch.cell,
            coefficient_percent_um=quantity.value_in(
                estimate.mismatch.coefficient, "%*um"
            ),
            tests=sorted(tests),
            declined=name in declined,
            own_percent_um=overrides.get(name, 0.0),
        )
    added = {
        c.cell: c.added
        for c in spec.pdk.descriptor.simulation.mismatch_cells
        if c.HasField("added")
    }
    for cell, tests in sorted(by_added.items()):
        report.chosen.add(
            device_class=_device_class(spec.pdk, cell),
            cell=cell,
            coefficient_percent_um=quantity.value_in(added[cell].coefficient, "%*um"),
            tests=sorted(tests),
        )


class SpecRun:
    """Runs a spec's tests and collects the report. Its Monte Carlo samples
    deal `estimated`, Ledare's estimates of a mismatch that the PDK's
    models don't draw, but those that the block declines (`declined`), by
    the block's own figure where it gives one (`overrides`, in % um), which
    its report names (`record_chosen`); and its report names `stressed`,
    Ledare's estimates of a finger's stress that the models leave out, which
    the caller gives the spec's extracted block (`with_stress`), likewise
    (`record_resting`)."""

    def __init__(
        self,
        spec: spec_lib.Spec,
        report: spec_report_pb2.SpecReport,
        prepared: preparation_pb2.Preparation | None = None,
        results: preparation_lib.Results | None = None,
        tests: Sequence[str] = (),
        *,
        estimated: Sequence[estimate_part_pb2.EstimatePart],
        stressed: Sequence[estimate_part_pb2.EstimatePart],
        declined: Collection[str] = (),
        overrides: Mapping[str, float] = {},
    ) -> None:
        self.spec = spec
        self.report = report
        record_supply_cap(
            spec, report, [name for name in self.tests() if not tests or name in tests]
        )
        record_resting(spec, report, stressed, declined, overrides)
        record_stressed(spec, report, stressed, declined, overrides)
        # Against which the sessions that read back what ngspice simulated of
        # Ledare's estimates of a finger's stress are held: without
        # `stressed`, as of a schematic, whose fingers take none, those that
        # the copies of the models write into the PDK's subcircuits, which
        # ngspice simulates still.
        self.cells = stress_estimates.coefficients(spec.pdk, stressed or None)
        self.estimated = tuple(estimated)
        self.declined = frozenset(declined)
        self.overrides = dict(overrides)
        # The tests' measurements, which a plan of the same tests prepared,
        # also a check's that leaves some out (`simulated`).
        self.catalog = preparation_lib.Catalog(
            spec,
            tests,
            estimated=estimates_lib.dealt(
                spec.pdk, estimated, *mismatch_choices(estimated, declined, overrides)
            ),
            cells=self.cells,
        )
        self.prepared = prepared
        self.results = results or preparation_lib.Results()
        self._temporary: tempfile.TemporaryDirectory[str] | None = None
        self._prepare_lock = threading.Lock()
        self._prepare_error: Exception | None = None
        if prepared is not None:
            self.catalog.validate(prepared, complete=True)
            record_chosen(
                spec, report, prepared, self.estimated, self.declined, self.overrides
            )
            record_netlisted_stress(report, prepared)
            record_read_back(report, prepared, self.results, self.cells)

    def close(self) -> None:
        if self._temporary is not None:
            self._temporary.cleanup()
            self._temporary = None

    def _prepare(self) -> None:
        with self._prepare_lock:
            if self._prepare_error is not None:
                raise RuntimeError(
                    "measurement preparation failed"
                ) from self._prepare_error
            if self.prepared is not None:
                return
            try:
                if not self.catalog.entries:
                    self.prepared = preparation_pb2.Preparation(
                        identity=self.catalog.identity
                    )
                else:
                    self._temporary = tempfile.TemporaryDirectory(
                        prefix="ledare-prepared-"
                    )
                    self.prepared, self.results = preparation_lib.local(
                        self.catalog, Path(self._temporary.name)
                    )
                record_chosen(
                    self.spec,
                    self.report,
                    self.prepared,
                    self.estimated,
                    self.declined,
                    self.overrides,
                )
                record_netlisted_stress(self.report, self.prepared)
                record_read_back(self.report, self.prepared, self.results, self.cells)
            except Exception as error:
                self._prepare_error = error
                self.close()
                raise

    @staticmethod
    def test_names(spec_class: type[spec_lib.Spec]) -> list[str]:
        """The names of a spec's test methods, sorted."""
        return [
            name
            for name in sorted(dir(spec_class))
            if spec_lib.conditions_of(getattr(spec_class, name)) is not None
        ]

    def tests(self) -> list[str]:
        return self.test_names(type(self.spec))

    def run_test(
        self, name: str, conditions: Sequence[Condition] | None = None
    ) -> spec_report_pb2.SpecReport:
        """Runs test `name` at the given conditions, or all its declared ones,
        recording its measurements, and as errors, each condition at which it
        raised (but what is `TRANSIENT`, which it raises) or made no
        expectation. Returns what it recorded, as a report of its own."""
        method = getattr(self.spec, name)
        declared = spec_lib.conditions_of(getattr(type(self.spec), name))
        assert declared is not None
        if conditions is None:
            conditions = list(declared.resolve(self.spec.pdk))

        def evaluate_condition(
            condition: Condition,
        ) -> tuple[list[measurement_pb2.Measurement], spec_report_pb2.TestError | None]:
            recording = spec_lib.record(name, condition)
            try:
                self._prepare()
                assert self.prepared is not None
                index = list(declared.resolve(self.spec.pdk)).index(condition)
                try:
                    measured = self.catalog.read(
                        (name, index), self.prepared, self.results
                    )
                finally:
                    self.catalog.release((name, index))
                method(condition, **measured)
            except Exception as error:  # noqa: BLE001 - reported as a test error.
                raise_transient(error)
                return recording.measurements, spec_report_pb2.TestError(
                    test=name,
                    condition=condition.proto(),
                    message=portable(traceback.format_exc()),
                )
            return recording.measurements, None

        # Prepare outside condition workers: nested maps deliberately run
        # serially, so entering local preparation from a worker would lose
        # the sweep's simulation concurrency while other workers waited.
        if conditions:
            try:
                self._prepare()
            except Exception:  # noqa: BLE001 - recorded for each condition below.
                pass
        outcomes: list[_Outcome] = map_conditions(evaluate_condition, conditions)

        recorded = spec_report_pb2.SpecReport()
        for condition, (measurements, error) in zip(conditions, outcomes):
            recorded.measurements.extend(measurements)
            if error is None and not measurements:
                error = spec_report_pb2.TestError(
                    test=name,
                    condition=condition.proto(),
                    message="made no expectations",
                )
            if error is not None:
                recorded.errors.append(error)
        self.report.measurements.extend(recorded.measurements)
        self.report.errors.extend(recorded.errors)
        return recorded

    def cases(self, tests: Sequence[str] = ()) -> list[Case]:
        """A case for each of the selected methods at each of its conditions,
        to deal to a check's shards.

        Reject unknown selections so a typo cannot silently create an empty
        run. An empty selection runs every method.
        """
        names = self.tests()
        unknown = sorted(set(tests) - set(names))
        if unknown:
            raise ValueError(
                f"{type(self.spec).__name__} has no test {', '.join(unknown)}"
            )
        cases = []
        for name in names:
            if tests and name not in tests:
                continue
            declared = spec_lib.conditions_of(getattr(type(self.spec), name))
            assert declared is not None
            for index, condition in enumerate(declared.resolve(self.spec.pdk)):
                cases.append(
                    Case(
                        f"{type(self.spec).__name__}.{name}"
                        f"[{index:04d}: {condition.describe()}]",
                        name,
                        functools.partial(self.run_test, name, [condition]),
                    )
                )
        return cases


# The simulations that a target's spec checks may leave out, by its key in
# `unsimulated` (`UNSIMULATED` in ledare/listing.bzl, which has the same
# keys, as :unsimulated_kinds_test checks), and the declaration of a
# measurement that asks for them: a population of Monte Carlo samples, or
# the gradients' cases.
UNSIMULATED: dict[str, type[spec_lib.MonteCarlo] | type[spec_lib.Gradients]] = {
    "gradients": spec_lib.Gradients,
    "monte_carlo": spec_lib.MonteCarlo,
}


def simulated(spec_class: type[spec_lib.Spec], unsimulated: Sequence[str]) -> list[str]:
    """The tests of `spec_class` that a check runs when its target leaves
    out the simulations of `unsimulated`, keys of `UNSIMULATED`: every test
    but those that declare a measurement of one of those kinds, which the check
    neither plans nor runs. Raises ValueError, naming the kind, where the
    spec has no test of a kind that `unsimulated` names, so that a kind
    can't outlive its tests, and where it leaves no test to run."""
    names = SpecRun.test_names(spec_class)
    kinds = {
        name: {
            kind
            for kind, declaration in UNSIMULATED.items()
            for measured in spec_lib.measurements_of(getattr(spec_class, name)).values()
            if isinstance(measured, declaration)
        }
        for name in names
    }
    for kind in unsimulated:
        if kind not in UNSIMULATED:
            raise ValueError(
                f"unsimulated: {kind} is no simulation that a spec check leaves "
                f"out; those are {', '.join(sorted(UNSIMULATED))}"
            )
        if not any(kind in found for found in kinds.values()):
            raise ValueError(
                f"unsimulated names {kind}, but {spec_class.__name__} has no test "
                f"that declares a {UNSIMULATED[kind].__name__} measurement: remove it"
            )
    kept = [name for name in names if not kinds[name] & set(unsimulated)]
    if not kept:
        raise ValueError(
            f"unsimulated leaves none of {spec_class.__name__}'s tests to run"
        )
    return kept


P = TypeVar("P", bound=Message)
T = TypeVar("T")


def _once(make: Callable[[], T]) -> Callable[[], T]:
    """`make`, called when first asked for, once, also by tests at many
    conditions at once."""
    lock = threading.Lock()
    made: list[T] = []

    def get() -> T:
        with lock:
            if not made:
                made.append(make())
            return made[0]

    return get


def drawn_cell(
    layout: LayoutGenerator[P],
    parameters: P,
    pdk: pdk_lib.Pdk,
    children: Sequence[ChildLayout] = (),
) -> Callable[[], Cell]:
    """The cell that `layout` draws from `parameters`, drawn in process when
    first asked for, once: a sweep's variant's, which no layout action
    draws. The blocks that it places are drawn first, in process, by
    `children`, the layouts of the children that the block's target
    declares, and theirs, and given to it as data (child_cells.drawn), as a
    layout action is given its children's cells."""
    return _once(
        lambda: layout(
            parameters,
            pdk,
            child_cells.drawn(layout.schematic(parameters, pdk), pdk, children),
        )
    )


def read_cell(library: cell_pb2.Library) -> Callable[[], Cell]:
    """The cell that a block's layout action drew, `library`'s top cell,
    made when first asked for, once."""
    return _once(lambda: from_library(library))


def layout_size(
    cell: Callable[[], Cell] | None,
) -> Callable[[], spec_lib.LayoutSize] | None:
    """How a spec measures the block's layout, `cell` (`drawn_cell` or
    `read_cell`), or None without one. It asks for the cell when a test
    first asks for the size, so that specs that don't measure it don't draw
    the layout or build its cell."""
    return None if cell is None else _once(functools.partial(_size, cell))


def _size(cell: Callable[[], Cell]) -> spec_lib.LayoutSize:
    """The size of the cell that `cell` gives, as quantities in meters,
    whose values are the doubles nearest to its whole nanometers (units.nm_to_m),
    so that a cell exactly as wide as its limit, as 37.575 um, meets it."""
    box = cell().bbox
    return spec_lib.LayoutSize(
        width=quantity.Quantity(value=units.nm_to_m(box.width), unit="m"),
        height=quantity.Quantity(value=units.nm_to_m(box.height), unit="m"),
    )


def with_places(
    dut: Block,
    cell: Callable[[], Cell] | None,
    package: circuit_pb2.Package,
    pdk: pdk_lib.Pdk,
    *,
    estimated: Sequence[estimate_part_pb2.EstimatePart],
) -> Block:
    """`dut`, with the places of its fingers if the block has a layout,
    `cell` (`drawn_cell` or `read_cell`), whose modules are `package`'s, the
    schematic's: from the fingers in the cell, and if `dut` is the
    extracted netlist, from the points of its devices there too, and its
    units, those of the cells of `estimated`, Ledare's estimates of a
    mismatch, too (see ledare/layout/places.py). They are found when a
    test first simulates under a gradient or a sample deals them."""
    if cell is None:
        return dut
    cells = [estimate.mismatch.cell for estimate in estimated]
    return places.attach(dut, cell, package, pdk, cells)


def run_spec(
    spec_class: type[spec_lib.Spec],
    dut: Block,
    pdk: pdk_lib.Pdk,
    parameters: P,
    report: spec_report_pb2.SpecReport,
    tests: Sequence[str] = (),
    layout: LayoutGenerator[P] | None = None,
    requirements: Message | None = None,
    *,
    children: Sequence[ChildLayout] = (),
    estimated: Sequence[estimate_part_pb2.EstimatePart],
    stressed: Sequence[estimate_part_pb2.EstimatePart],
    declined: Collection[str] = (),
    overrides: Mapping[str, float] = {},
) -> spec_report_pb2.SpecReport:
    """Runs the spec's tests (all, or those named in `tests`) on `dut` at all
    their conditions, recording into `report`, which it returns summarized.
    Failures are in the report rather than raised, as is a label recorded
    in two units, whose summary `summarize` drops
    (`reports.unit_problems`).
    `layout` is the block's layout generator, if it has one, for tests that
    measure its layout or simulate it under a gradient (see `with_places`),
    which it draws in process, the blocks that it places drawn first by
    `children` (`drawn_cell`): a sweep's variants have no layout action. `requirements` are
    those of the block's use on `pdk`, as `Spec` takes them, and its Monte
    Carlo samples deal `estimated`, Ledare's estimates of a mismatch, as
    the block's checks do (`SpecRun`): `mismatch_estimates.load(pdk)`,
    which a caller gives, so that none leaves them out unsaid; but none of
    those that `declined` names, and by the block's own figure where
    `overrides` gives one. An extracted `dut`'s fingers take `stressed`
    likewise, Ledare's estimates of a finger's stress that the models leave
    out, `stress_estimates.load(pdk)` (`with_stress`)."""
    cell = None
    package = dut.package
    if layout is not None:
        cell = drawn_cell(layout, parameters, pdk, children)
        package = layout.schematic(parameters, pdk).package
    run = SpecRun(
        spec_class(
            with_stress(
                with_places(dut, cell, package, pdk, estimated=estimated),
                pdk,
                stressed,
                declined,
                overrides,
            ),
            pdk,
            parameters,
            layout_size(cell),
            requirements=requirements,
        ),
        report,
        tests=tests,
        estimated=estimated,
        stressed=stressed,
        declined=declined,
        overrides=overrides,
    )
    names = run.tests()
    unknown = sorted(set(tests) - set(names))
    if unknown:
        raise ValueError(
            f"{spec_class.__name__} has no test {', '.join(unknown)}; "
            f"it has {', '.join(names)}"
        )
    try:
        for name in names:
            if not tests or name in tests:
                run.run_test(name)
    finally:
        run.close()
    summarize(report)
    return report


def write_report(report: spec_report_pb2.SpecReport, path: Path) -> None:
    """Writes `report` to `path` as a textproto, which says the same for the
    same report: a check's report is an action's output, which the actions
    that read it are cached by. The expectation core writes its text, as
    Python's protobuf writes it (`reports.text`)."""
    path.write_text(reports.text(report))


def _runfile(path: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(path) if files is not None else None
    if located is None:
        raise FileNotFoundError(f"{path} is not in the runfiles")
    return Path(located)


def _load_params(
    generator: Generator[Message], path: str, direct: bool = False
) -> Message:
    text = (Path(path) if direct else _runfile(path)).read_text()
    return parameters.parse(text, generator.parameters_type, path)


def layout_generator(
    reference: str, generator: Generator[Message]
) -> LayoutGenerator[Message]:
    """The layout generator that `reference` ("module:attribute") names,
    after checking that it lays out the block's schematic, `generator`, so
    that a spec measures the layout of the block that it checks: a sweep's,
    which draws its variants' layouts."""
    imported = _import(reference)
    if not isinstance(imported, LayoutGenerator):
        raise TypeError(f"{reference} is not a layout generator")
    if imported.schematic is not generator:
        raise TypeError(
            f"{reference} lays out {imported.schematic.name}, not the block's "
            f"schematic, {generator.name}"
        )
    layout: LayoutGenerator[Message] = imported
    return layout


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--generator", required=True)
    parser.add_argument("--spec", required=True)
    parser.add_argument("--parameters-file", required=True)
    parser.add_argument("--requirements-file")
    parser.add_argument("--pdk", required=True)
    parser.add_argument("--block", required=True)
    parser.add_argument("--cells")
    parser.add_argument("--extracted")
    parser.add_argument("--lvs")
    parser.add_argument("--input-paths", action="store_true")
    # The check: the report of shard --shard-index of --shard-count.
    parser.add_argument("--report")
    parser.add_argument("--shard-index", type=int, default=0)
    parser.add_argument("--shard-count", type=int, default=1)
    parser.add_argument("--simulation-plan-out")
    parser.add_argument("--simulation-requests-out")
    parser.add_argument("--simulation-previous")
    parser.add_argument("--simulation-results", action="append", default=[])
    # The results of the sessions that simulate with the models that deal
    # mismatch by device (`PreparedSession.mismatch_models`).
    parser.add_argument("--simulation-mismatch-results", action="append", default=[])
    parser.add_argument("--simulation-manifest")
    parser.add_argument("--simulation-stages", type=int, default=1)
    parser.add_argument("--simulation-final", action="store_true")
    # Each kind of simulation that the target's checks leave out
    # (`UNSIMULATED`), in planning and in its reports alike.
    parser.add_argument("--unsimulated", action="append", default=[])
    # Each of Ledare's estimates of a mismatch that the target declines, by
    # its name, and gives its own figure for, "<estimate>|<value>", in % um
    # (`estimate_arguments` in ledare/listing.bzl), alike.
    parser.add_argument("--declined-estimate", action="append", default=[])
    parser.add_argument("--estimate-override", action="append", default=[])
    # A file of arguments, one a line, is named by its path in the runfiles.
    args = arguments.parse(parser, argv)
    if bool(args.extracted) != bool(args.lvs):
        parser.error("--extracted and --lvs go together")
    planning = args.simulation_plan_out is not None
    if planning != (args.simulation_requests_out is not None):
        parser.error("simulation plan and requests outputs go together")
    if planning == (args.report is not None):
        parser.error(
            "a run either plans the simulations (--simulation-plan-out) or "
            "writes a report (--report)"
        )
    if planning and args.simulation_manifest:
        parser.error("simulation planning covers the complete shared spec pool")
    if args.shard_count < 1 or not 0 <= args.shard_index < args.shard_count:
        parser.error(f"no shard {args.shard_index} of {args.shard_count}")

    imported = _import(args.generator)
    if not isinstance(imported, Generator):
        raise TypeError(f"{args.generator} is not a schematic generator")
    generator: Generator[Message] = imported
    spec_class = _import(args.spec)
    if not (isinstance(spec_class, type) and issubclass(spec_class, spec_lib.Spec)):
        raise TypeError(f"{args.spec} is not a Spec")

    # The tests that the check runs, all of them unless the target leaves
    # some simulations out: a plan and the reports leave out the same.
    tests: list[str] = []
    if args.unsimulated:
        try:
            tests = simulated(spec_class, args.unsimulated)
        except ValueError as error:
            print(f"{args.block}: {error}", file=sys.stderr)
            return 1

    def input_file(path: str) -> Path:
        return Path(path) if args.input_paths else _runfile(path)

    pdk = pdk_lib.load(args.pdk)
    estimated = mismatch_estimates.load(pdk)
    stressed = stress_estimates.load(pdk)
    declined = frozenset(args.declined_estimate)
    overrides: dict[str, float] = {}
    for argument in args.estimate_override:
        name, separator, value = argument.partition("|")
        if not separator or name in overrides:
            parser.error(
                f"--estimate-override={argument} isn't <estimate>|<value>, once"
            )
        overrides[name] = float(value)
    try:
        estimates_lib.taken([*estimated, *stressed], declined, overrides)
    except ValueError as error:
        print(f"{args.block} on {pdk.name}: {error}", file=sys.stderr)
        return 1
    params = _load_params(generator, args.parameters_file, direct=args.input_paths)
    schematic = generator(params, pdk)
    cell = None
    if args.cells:
        library = cell_pb2.Library.FromString(input_file(args.cells).read_bytes())
        if library.top != schematic.name:
            raise ValueError(
                f"{args.cells} has the cells of {library.top}, not of the block's "
                f"schematic, {schematic.name}"
            )
        cell = read_cell(library)
    lvs = None
    if args.extracted:
        lvs_file = input_file(args.lvs)
        extracted_file = input_file(args.extracted)
        lvs = lvs_report_pb2.LvsReport.FromString(lvs_file.read_bytes())
        try:
            dut = extracted.block(schematic, extracted_file.read_text(), lvs, pdk)
        except extracted.UnverifiedError as error:
            # The layout of a generated block that fails LVS is a gap in
            # what `finish` and the checks before LVS catch, not a failure
            # of the block's spec, so it fails the check's planning and
            # report actions (decisions/verification.md, "Post-layout
            # results need a layout that passes LVS").
            print(
                f"Not simulated: {error}. See {args.block}_{pdk.name}_lvs for "
                "netgen's report.",
                file=sys.stderr,
            )
            return 1
        netlist = spec_report_pb2.SpecReport.EXTRACTED
    else:
        dut = schematic
        netlist = spec_report_pb2.SpecReport.SCHEMATIC
    report = spec_report_pb2.SpecReport(
        block=args.block, pdk=pdk.name, module=dut.name, netlist=netlist, lvs=lvs
    )
    declared = spec_lib.parameters_type(spec_class)
    if declared is not None and not isinstance(params, declared):
        raise TypeError(
            f"{args.spec} checks {declared.__name__} parameters, but the generator "
            f"takes {type(params).__name__}"
        )

    requirements = requirements_lib.read(
        spec_class,
        input_file(args.requirements_file) if args.requirements_file else None,
        f"{args.block} on {pdk.name}",
    )
    dut = with_stress(
        with_places(dut, cell, schematic.package, pdk, estimated=estimated),
        pdk,
        stressed,
        declined,
        overrides,
    )
    instance = spec_class(
        dut,
        pdk,
        params,
        layout_size(cell),
        requirements=requirements,
    )

    def results(
        plan: preparation_pb2.Preparation | None,
    ) -> preparation_lib.Results:
        """The pool's results, as `plan` names its sessions."""
        combined = plan.combined if plan is not None else ()
        if args.input_paths:
            return preparation_lib.Results(
                [Path(path) for path in args.simulation_results],
                [Path(path) for path in args.simulation_mismatch_results],
                combined,
            )
        return preparation_lib.Results.from_runfiles(
            args.simulation_results, args.simulation_mismatch_results, combined
        )

    if planning:
        catalog = preparation_lib.Catalog(
            instance,
            tests,
            estimated=estimates_lib.dealt(
                pdk, estimated, *mismatch_choices(estimated, declined, overrides)
            ),
            cells=stress_estimates.coefficients(pdk, stressed),
        )
        previous = (
            preparation_pb2.Preparation.FromString(
                input_file(args.simulation_previous).read_bytes()
            )
            if args.simulation_previous
            else None
        )
        plan = preparation_lib.plan_stage(
            catalog,
            previous,
            results(previous),
            Path(args.simulation_requests_out),
            args.simulation_stages,
        )
        if args.simulation_final:
            if any(not item.complete for item in plan.invocations) or any(
                Path(args.simulation_requests_out).iterdir()
            ):
                raise ValueError(
                    "a measurement exceeded the allocated simulation stages"
                )
        Path(args.simulation_plan_out).write_bytes(
            plan.SerializeToString(deterministic=True)
        )
        return 0
    prepared = (
        preparation_pb2.Preparation.FromString(
            input_file(args.simulation_manifest).read_bytes()
        )
        if args.simulation_manifest
        else None
    )
    run = SpecRun(
        instance,
        report,
        prepared,
        results(prepared),
        tests,
        estimated=estimated,
        stressed=stressed,
        declined=declined,
        overrides=overrides,
    )
    if not run.tests():
        print(
            f"{args.spec} has no tests (methods decorated with @spec)", file=sys.stderr
        )
        return 1

    cases = [
        determinism_case(args.generator, generator, params, pdk, schematic, report)
    ]
    if args.extracted and dut.places is not None:
        # Every extracted device is a drawn finger, with its nets, so that
        # a gradient shifts each where it is, whether or not a test uses
        # one.
        cases.append(places_case(dut, report))
    cases += run.cases(tests)
    try:
        run_cases(shard(cases, args.shard_count, args.shard_index), report)
    finally:
        run.close()
    summarize(report)
    write_report(report, Path(args.report))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
