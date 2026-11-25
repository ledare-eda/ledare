"""The tap distance's check of a finished cell: each transistor's diffusion
held to what the PDK's rules allow it at its space to an n-well, as
layout/taps/taps.py
measures it, in the sign-off report's findings (docs/proposals/done/
signoff.md, "Latch-up: the tap distance by its context").

It reads the cell flat, the cells that it places with it, as `Cell.flat`
gives it, so that it covers every tap: the rows' tap rows and resistors'
taps, its own and its children's. A transistor's diffusion is
the run of each of its fingers (`fingers.Finger.diffusion`), which the
fingers that share it share; its item is the device, by its path as the
matching test names a placed block's group (`item`: "M3", "XC:M3"), a
dummy that the cell reports ("dummy1") among them, the worst of its runs.
The descriptor's answer says what it holds a run to: its figures
(`limits`), each class's rules by the run's space to an n-well; a hazard
that a deck answers is DRC's, and one that is unchecked the report lists
without a finding."""

from __future__ import annotations

from collections import defaultdict
from collections.abc import Iterator, Sequence

from ledare.circuit import circuit_pb2
from ledare.layout import fingers as fingers_lib
from ledare.layout.cell import Cell
from ledare.layout.geometry import Rect
from ledare.layout.taps import taps
from ledare.layout.tech import Tech
from ledare.signoff import items, report_pb2

HAZARD = "tap_distance"


def findings(
    cell: Cell,
    package: circuit_pb2.Package,
    tech: Tech,
    *,
    fingers: Sequence[fingers_lib.Finger] | None = None,
    distances: taps.Distances | None = None,
) -> list[report_pb2.SignoffFinding]:
    """The tap distance's findings of finished `cell`, whose modules
    `package` has: each device whose diffusion is further from its taps
    than the PDK's rules allow, worst first, or, where none is, the one that
    comes nearest; none where the PDK doesn't answer the hazard by its
    figures, or the cell has no transistor. The cell's `fingers` and its
    taps' `distances` are found where they aren't given, as the sign-off
    checks' action gives those that the tap contacts read too. Raises a
    FingerError where its fingers can't be recognised."""
    hazard = tech.pdk.descriptor.signoff.tap_distance
    if hazard.WhichOneof("answer") != "limits":
        return []
    found = fingers_lib.fingers(cell, package) if fingers is None else fingers
    if not found:
        return []
    classes = _classes(cell, package)
    if distances is None:
        distances = taps.Distances(taps.Drawing.of(s for _, s in cell.flat()))
    runs: dict[Rect, set[tuple[str, str]]] = defaultdict(set)
    for finger in found:
        runs[finger.diffusion].add((item(finger), classes[finger.path, finger.device]))
    worst: dict[str, tuple[float, taps.Measured]] = {}
    for run, devices in sorted(runs.items()):
        measured = _least(tech, distances, run, {c for _, c in devices})
        for name, _ in devices:
            if name not in worst or measured.ratio > worst[name][0]:
                worst[name] = (measured.ratio, measured)
    ranked = sorted(worst.items(), key=lambda kv: (-kv[1][0], kv[0]))
    falling = [kv for kv in ranked if kv[1][0] > 1]
    return [
        _finding(name, measured, hazard.source, hazard.guideline)
        for name, (_, measured) in (falling or ranked[:1])
    ]


def _least(
    tech: Tech, distances: taps.Distances, run: Rect, classes: set[str]
) -> taps.Measured:
    """What holds `run`, whose devices are of `classes` and share its oxide:
    the least that any of their classes allows, and of classes that allow
    as little, the first by name, so that the report doesn't hang on a
    set's order, which is its strs' hashes' and differs between processes;
    the rules of tied classes may step by the space to an n-well
    differently, and the finding's words say how."""
    return min(
        (taps.measure(tech, distances, run, c) for c in sorted(classes)),
        key=lambda m: m.limit,
    )


def item(finger: fingers_lib.Finger) -> str:
    """The device of `finger` as a block lists it (`items.device`): "M3",
    or, of a block placed in it, its instances' path, as `Cell.flat` joins
    it, and the device, "XC:M3", "X1/X3:M3" (verification.md, "The sign-off
    checks that read the cell or the circuit are one action a layout,
    ...")."""
    return items.device(finger.path.split("/") if finger.path else (), finger.device)


def _finding(
    item: str, measured: taps.Measured, source: str, guideline: bool
) -> report_pb2.SignoffFinding:
    far = measured.furthest
    return report_pb2.SignoffFinding(
        hazard=HAZARD,
        item=item,
        x_um=far.x / 1000,
        y_um=far.y / 1000,
        value=far.distance / 1000,
        limit=measured.limit / 1000,
        ratio=measured.ratio,
        unit="um",
        source=source,
        guideline=guideline,
        context=measured.describe_space(),
        well_space_um=(
            measured.well_space / 1000 if measured.well_space is not None else None
        ),
    )


def _classes(cell: Cell, package: circuit_pb2.Package) -> dict[tuple[str, str], str]:
    """The device class of each MOSFET of `cell` and of the cells placed in
    it, and of each dummy that they report, by its path as `Cell.flat` names
    it and its name."""
    modules = {m.name: m for m in package.modules}
    found: dict[tuple[str, str], str] = {}
    for path, placed in _cells(cell):
        module = modules.get(placed.name)
        if module is not None:
            for device in module.netlist.devices:
                if device.WhichOneof("kind") == "mosfet":
                    found[path, device.name] = device.mosfet.device_class
        for dummy in placed.dummies:
            found[path, dummy.name] = dummy.mosfet.device_class
    return found


def _cells(cell: Cell, path: str = "") -> Iterator[tuple[str, Cell]]:
    """`cell` and the cells placed in it, each with its path, as `Cell.flat`
    names it."""
    yield path, cell
    for instance in cell.instances:
        yield from _cells(
            instance.cell, f"{path}/{instance.name}" if path else instance.name
        )
