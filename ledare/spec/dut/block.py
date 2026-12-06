# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""What a spec check's program builds of its block and records of it,
beside its spec's tests: the block under test with the places of its
fingers and the scale of Ledare's estimate of each finger's stress
(`with_places`, `with_stress`), what its netlist rests on that the PDK
doesn't publish (`record_resting`, `record_stressed`), the cases of its
code, that its generator is deterministic and that its extracted fingers
can be placed (`determinism_case`, `places_case`), and the cell that its
layout drew or a sweep draws (`read_cell`, `drawn_cell`) and its size
(`layout_size`). ledare/spec/dut/dut.py writes them for the runner of
benches and specs as data (decisions/specs.md, "What only Python builds
of a spec check's block, ..."), and a sweep builds a variant's alike; a
tool or a test that simulates a checked netlist again takes its stress
from the check's report (`with_recorded_stress`).
"""

from __future__ import annotations

import dataclasses
import functools
import os
import re
import threading
import traceback
from collections.abc import Callable, Collection, Mapping, Sequence
from dataclasses import dataclass
from typing import TypeVar

from google.protobuf.message import Message

from ledare import units
from ledare.circuit import canonical, circuit_pb2, external_spice
from ledare.layout import cell_pb2, child_cells, extracted_marks, places
from ledare.layout.cell import Cell, from_library
from ledare.layout.child_cells import ChildLayout, Drawer
from ledare.layout.extracted import Extracted
from ledare.layout.fingers import FingerError
from ledare.pdk import estimate_part_pb2, stress_estimates
from ledare.pdk import estimates as estimates_lib
from ledare.pdk import pdk as pdk_lib
from ledare.quantity import quantity
from ledare.schematic.schematic import Block, Generator
from ledare.sim import stress
from ledare.spec import spec_report_pb2

P = TypeVar("P", bound=Message)
T = TypeVar("T")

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
    named by its path in the runfiles ("_main/ledare/spec/dut/block.py"), and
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
    but what is `TRANSIENT`."""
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
    again in this process with `generator`, as messages name it
    (`reference`), gives another circuit than `schematic`."""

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


# What a run's netlist rests on that the PDK doesn't publish, or leaves out
# of what its models read (`record_resting`): the block's own fill, the
# PDK's generator's, extracted floating (decisions/signoff.md, "A
# block's fill is extracted as floating metal, ..."), with Ledare's reading
# of its stated areas; the extraction's
# nrs and nrd,
# BSIM4's wide and point contacts' forms combined by Ledare where a source's
# or a drain's contacts leave stretches of its width (decisions/
# signoff.md, "A transistor's nrs and nrd are Ledare's estimate in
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
    extracted floating and taken out exactly, where it has any; and where
    the PDK asks for no exclusion, the areas that it states, by Ledare's
    reading of them."""
    words: list[str] = []
    if found.squares:
        square, add = ("square", "adds") if found.squares == 1 else ("squares", "add")
        it = "it" if found.squares == 1 else "they"
        words.append(
            f"with its own fill, {found.squares} {square} of "
            f"{pdk.descriptor.verification.fill.reading}, extracted as floating "
            f"metal and taken out exactly as the couplings that {it} {add}"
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
    dut: Block,
    pdk: pdk_lib.Pdk,
    report: spec_report_pb2.SpecReport,
    stressed: Sequence[estimate_part_pb2.EstimatePart] = (),
    declined: Collection[str] = (),
    overrides: Mapping[str, float] = {},
    extracted: Extracted | None = None,
) -> None:
    """Records in `report` what `dut`'s netlist on `pdk` rests on that the
    PDK doesn't publish, or leaves out of what its models read
    (`SpecReport.resting`):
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
    check records it alike. Of a block of an extraction's typed result, the
    counts are `extracted`'s, the message's fields, in place of the marks
    of `dut`'s module's text, and its cards too (`stress_uses`)."""
    del report.resting[:]
    mosfets = _has_mosfets(dut)
    if report.netlist == spec_report_pb2.SpecReport.EXTRACTED:
        module = dut.module
        counted: extracted_marks.EstimatedSquares | None = None
        filled: extracted_marks.OwnFill | None = None
        if extracted is not None:
            counted, filled = extracted.estimated_squares, extracted.own_fill
        elif module.HasField("external_spice"):
            counted = extracted_marks.estimated_squares(module.external_spice.spice)
            filled = extracted_marks.own_fill(module.external_spice.spice)
        if counted is not None and counted.estimated:
            report.resting.append(estimated_squares(counted))
        if filled is not None:
            report.resting.extend(own_fill(pdk, filled))
        report.resting.extend(
            stress_words(e, declined, overrides)
            for e, _ in stress_uses(dut, pdk, stressed, declined, overrides, extracted)
        )
    elif mosfets:
        if pdk.descriptor.diffusion_stress:
            report.resting.append(WITHOUT_STRESS)
        report.resting.extend(
            f"without {estimates_lib.FIRMNESS[e.firmness]} of the {e.phrase}"
            for e in stressed
            if e.name not in declined
        )


def stress_uses(
    dut: Block,
    pdk: pdk_lib.Pdk,
    stressed: Sequence[estimate_part_pb2.EstimatePart],
    declined: Collection[str] = (),
    overrides: Mapping[str, float] = {},
    extracted: Extracted | None = None,
) -> list[tuple[estimate_part_pb2.EstimatePart, int]]:
    """Of an extracted netlist, `dut` on `pdk`, each of `stressed` with how
    many of its fingers it shifts, or would, where the block declines it
    (`stress.fingers`): each that shifts one, and each that the block
    declines or scales though none is of its classes; none of a
    schematic's, whose fingers have no SA and SB. Its fingers are those of
    `extracted`'s cards, the message's, of a block of an extraction's typed
    result, else of its module's text, parsed."""
    module = dut.module
    if not module.HasField("external_spice") or not stressed:
        return []
    spice = (
        extracted.cards
        if extracted is not None
        else external_spice.parse(
            module.name,
            module.external_spice.spice,
            external_spice.vocabulary(pdk),
        )
    )
    found = []
    for estimate in stressed:
        count = stress.fingers(
            spice, stress_estimates.cells(pdk, {estimate.name: estimate.stress})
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
    dut: Block,
    pdk: pdk_lib.Pdk,
    report: spec_report_pb2.SpecReport,
    stressed: Sequence[estimate_part_pb2.EstimatePart],
    declined: Collection[str] = (),
    overrides: Mapping[str, float] = {},
    extracted: Extracted | None = None,
) -> None:
    """Records in `report` each of `stressed`, Ledare's estimates of a
    finger's stress that the models leave out, that the fingers of `dut`,
    an extracted netlist on `pdk`, take, or that the block declines or scales though
    none is of its classes, with how many it shifts and what the block
    takes of it (`chosen_stress`, `SpecReport.stressed`), so that the spec
    test can refuse a choice that nothing rests on, or a scale that is the
    estimate's own, and the tests and tables say each choice's reason. Each
    shard of a check records it alike. Of a block of an extraction's typed
    result, its fingers are `extracted`'s cards' (`stress_uses`)."""
    del report.stressed[:]
    for estimate, count in sorted(
        stress_uses(dut, pdk, stressed, declined, overrides, extracted),
        key=lambda u: u[0].name,
    ):
        report.stressed.append(chosen_stress(estimate, count, declined, overrides))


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
    layout: Drawer,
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


@dataclass(frozen=True)
class LayoutSize:
    """A cell's bounding box over every shape, pin and placed block: its
    width and height, quantities in m, and its area, in m^2, which the block
    under test carries for a spec's `layout()`."""

    width: quantity.Quantity
    height: quantity.Quantity

    @property
    def area(self) -> quantity.Quantity:
        """In square meters: 4.3e-10 is 430 um^2."""
        return quantity.Quantity(
            value=quantity.value_in(self.width, "m")
            * quantity.value_in(self.height, "m"),
            unit="m^2",
        )


def layout_size(
    cell: Callable[[], Cell] | None,
) -> Callable[[], LayoutSize] | None:
    """How a spec measures the block's layout, `cell` (`drawn_cell` or
    `read_cell`), or None without one. It asks for the cell when a test
    first asks for the size, so that specs that don't measure it don't draw
    the layout or build its cell."""
    return None if cell is None else _once(functools.partial(_size, cell))


def _size(cell: Callable[[], Cell]) -> LayoutSize:
    """The size of the cell that `cell` gives, as quantities in meters,
    whose values are the doubles nearest to its whole nanometers (units.nm_to_m),
    so that a cell exactly as wide as its limit, as 37.575 um, meets it."""
    box = cell().bbox
    return LayoutSize(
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
    extracted: Extracted | None = None,
) -> Block:
    """`dut`, with the places of its fingers if the block has a layout,
    `cell` (`drawn_cell` or `read_cell`), whose modules are `package`'s, the
    schematic's: from the fingers in the cell, and if `dut` is the
    extracted netlist, from the points of its devices there too, and its
    units, those of the cells of `estimated`, Ledare's estimates of a
    mismatch, too (see ledare/layout/places.py). They are found when a
    test first simulates under a gradient or a sample deals them. Of a
    block of an extraction's typed result, its devices, their points and its
    passives' sizes are `extracted`'s, the message's cards and fields, in
    place of its module's text and marks."""
    if cell is None:
        return dut
    cells = [estimate.mismatch.cell for estimate in estimated]
    if extracted is None:
        return places.attach(dut, cell, package, pdk, cells)
    return places.attach(
        dut,
        cell,
        package,
        pdk,
        cells,
        extracted.cards,
        extracted.points,
        extracted.sizes,
    )
