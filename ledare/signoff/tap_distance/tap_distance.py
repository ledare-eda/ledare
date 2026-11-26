"""The tap distance's check of a finished cell: each transistor's diffusion
held to what the PDK's rules allow it at its space to an n-well, as
layout/rows/taps/taps.py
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
without a finding.

The check is the crate `tap_distance`'s (tap_distance.rs), which this
module calls through the sign-off report's extension,
`ledare.signoff._report`, the fingers and the cells' dummies as plain data
and the circuit as its bytes; the crate measures each run through this
module's `taps.measure`, looked up as it measures, so that a test that
replaces it measures through its own (proposals/layout_in_rust.md, step
15b)."""

from __future__ import annotations

from collections.abc import Sequence

from ledare.circuit import circuit_pb2
from ledare.layout import fingers as fingers_lib
from ledare.layout.cell import Cell
from ledare.layout.geometry import Rect
from ledare.layout.rows.taps import taps
from ledare.layout.tech import Tech
from ledare.signoff import _report, cell_tree, items, report_pb2
from ledare.signoff.messages import serialized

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
    figures, or the cell has no transistor. Of a run's devices' classes that
    allow as little, the first by name holds it. The cell's `fingers` and
    its taps' `distances` are found where they aren't given, as the sign-off
    checks' action gives those that the tap contacts read too. Raises a
    FingerError where its fingers can't be recognised."""
    hazard = tech.pdk.descriptor.signoff.tap_distance
    if hazard.WhichOneof("answer") != "limits":
        return []
    found = fingers_lib.fingers(cell, package) if fingers is None else fingers
    if not found:
        return []
    circuit = serialized(package, circuit_pb2.Package, "modules")
    cells = cell_tree.indexed(
        cell, lambda part: [(d.name, d.mosfet.device_class) for d in part.dummies]
    )
    # The devices' classes, then the drawing, then each finger's class, as
    # the Python before the crate read them, so that a cell placed within
    # itself raises before the drawing is read.
    classes = _report.tap_distance_classes(cells, circuit)
    if distances is None:
        distances = taps.Distances(taps.Drawing.of(s for _, s in cell.flat()))
    measuring = distances

    def measure(
        run: Rect, device_class: str
    ) -> tuple[float, float, float, int, float | None, int | None]:
        m = taps.measure(tech, measuring, run, device_class)
        far = m.furthest
        return far.distance, far.x, far.y, m.limit, m.well_space, m.within

    out = _report.tap_distance_findings(
        [(f.path, f.device, f.diffusion) for f in found],
        classes,
        measure,
        hazard.source,
        hazard.guideline,
    )
    return [report_pb2.SignoffFinding.FromString(f) for f in out]


def item(finger: fingers_lib.Finger) -> str:
    """The device of `finger` as a block lists it (`items.device`): "M3",
    or, of a block placed in it, its instances' path, as `Cell.flat` joins
    it, and the device, "XC:M3", "X1/X3:M3" (verification.md, "The sign-off
    checks that read the cell or the circuit are one action a layout,
    ...")."""
    return items.device(finger.path.split("/") if finger.path else (), finger.device)
