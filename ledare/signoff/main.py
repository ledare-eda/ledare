"""The sign-off checks' command line, the main module of a layout's
`:<block>_<pdk>_signoff_report` action (ledare/layout/layout.bzl):

    signoff report --cells=<path> --circuit=<path> --pdk=gf180mcuD
        --answers=<path> --report=<path>

It runs the checks of the hazards of the PDK's catalogue that read the drawn
cell and the circuit alone, on those that the block's layout action wrote,
the tap distance (signoff/tap_distance/tap_distance.py), the tap contacts
(signoff/tap_contacts/tap_contacts.py), the
butted taps (signoff/butted_taps/butted_taps.py), the source's distance to
its taps
(signoff/source_taps/source_taps.py), the guard rings
(signoff/guard_rings/guard_rings.py), the U-shaped diffusion
(signoff/u_shaped_diffusion/u_shaped_diffusion.py), the contact coverage
(signoff/contact_coverage/contact_coverage.py),
the redundant cuts (signoff/redundant_cuts/redundant_cuts.py), the matched
cuts
(signoff/matched_cuts/matched_cuts.py) and the routing over resistors
(signoff/resistor_routing/resistor_routing.py),
of the cell, and
the well bias (signoff/well_bias/well_bias.py), the device sizes
(signoff/device_sizes/device_sizes.py), the
MOS capacitors' gate area (signoff/mos_capacitors/mos_capacitors.py) and
the speed-critical
fanout (signoff/speed_critical_fanout/speed_critical_fanout.py), of the
circuit, the device sizes by the
bins of the PDK's models (ledare/pdk/model_bins.py), and
writes their SignoffReport, binary, whether or not the layout passes, with the hazards
that the PDK answers as unchecked, in its descriptor or its sign-off file
(`signoff.load`), but where Ledare estimates what the PDK leaves out, which
its checks hold, as the PDK's answers file of the sign-off checks gives the
catalogue filled from Ledare's estimates (`--answers`,
ledare/pdk/signoff_answers.py), and the report names
(`SignoffReport.estimated`). Its test, `:<block>_<pdk>_signoff`, is
ledare/signoff/answers_reading.py's `signoff`, which judges the report by
what the target lists; this program holds none of that
(decisions/verification.md, "No action's program contains a test's
judging code"). The action names its files by their paths, as Bazel's
actions do.
"""

from __future__ import annotations

import argparse
import bisect
import sys
from collections.abc import Iterator, Sequence
from pathlib import Path

from ledare.circuit import circuit_pb2
from ledare.layout import cell_pb2, relaxed_rules
from ledare.layout import fingers as fingers_lib
from ledare.layout.cell import Cell, Shape, from_library
from ledare.layout.fingers import Finger, FingerError
from ledare.layout.geometry import Rect, Transform
from ledare.layout.taps import taps
from ledare.layout.tech import Tech
from ledare.pdk import (
    check_estimates,
    estimates_pb2,
    model_bins,
    model_bins_pb2,
    pdk_pb2,
    signoff_answers,
    signoff_pb2,
)
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import signoff as signoff_lib
from ledare.pdk.signoff_estimates_listing import ESTIMATES
from ledare.signoff import passive_units, report, report_pb2
from ledare.signoff.butted_taps import butted_taps
from ledare.signoff.contact_coverage import contact_coverage
from ledare.signoff.device_sizes import device_sizes
from ledare.signoff.guard_rings import guard_rings
from ledare.signoff.matched_cuts import matched_cuts
from ledare.signoff.mos_capacitors import mos_capacitors
from ledare.signoff.redundant_cuts import redundant_cuts
from ledare.signoff.resistor_routing import resistor_routing
from ledare.signoff.source_taps import source_taps
from ledare.signoff.speed_critical_fanout import speed_critical_fanout
from ledare.signoff.tap_contacts import tap_contacts
from ledare.signoff.tap_distance import tap_distance
from ledare.signoff.u_shaped_diffusion import u_shaped_diffusion
from ledare.signoff.well_bias import well_bias


def measure(
    library: cell_pb2.Library,
    package: circuit_pb2.Package,
    pdk: pdk_lib.Pdk,
    answers: signoff_pb2.Signoff | None = None,
    estimated: Sequence[estimates_pb2.PdkEstimate] | None = None,
    bins: model_bins_pb2.ModelBins | None = None,
    filled: check_estimates.Filled[signoff_pb2.Signoff] | None = None,
) -> report_pb2.SignoffReport:
    """The sign-off report of the cells of `library`, a layout's, whose
    circuit is `package`, on `pdk`: what the checks find, and the hazards
    that the PDK answers as unchecked; a check that can't measure
    the cell says why in its `errors`, and one that ran without error is
    in its `checked`. The hazards' answers are `answers`, by default the
    PDK's whole catalogue, the descriptor's and its sign-off file's
    (`signoff.load`), with each figure that it leaves out filled from
    `estimated`, by default, of the PDK's catalogue, Ledare's estimates of
    the checks' figures, each from its library, and of `answers`, none
    (`check_estimates.filled`); each that a check held is in the report's
    `estimated`, with how many items it held to it, and of the tap
    contacts' every region, and of the contact coverage's every net and
    layer, is a finding, which its test holds to the block's own figure
    where the block gives one. The device sizes hold a transistor to
    `bins`, by default the bins of the PDK's models (`model_bins.load`).
    The action gives the catalogue filled, with its fills, as its answers
    file keeps it (`filled`), in place of filling it."""
    if library.top != package.top:
        raise ValueError(
            f"the cells are of {library.top}, the circuit of {package.top}"
        )
    cell = from_library(library)
    if filled is not None:
        if answers is not None or estimated is not None:
            raise ValueError("the answers are filled already: give no others")
    elif answers is None:
        filled = checked_answers(pdk, estimated)
    else:
        filled = check_estimates.filled(answers, estimated or [])
    signoff = filled.answers
    found = report.report(cell.name, pdk.name, signoff)
    tech = Tech(pdk)
    for path, part, _ in _cells(cell):
        # The statements of the subcells that the cell's drawing flattened
        # are named by their paths after its own (stick_format.md,
        # "Subcells").
        scoped = [
            (f"{path}/{scope.path}" if path else scope.path, scope)
            for scope in part.subcells
        ]
        for where, least_rows, gaps_alike in [
            (path, part.least_rows, part.gaps_alike),
            *((at, scope.least_rows, scope.gaps_alike) for at, scope in scoped),
        ]:
            for stated in least_rows:
                found.stated_least_rows.add(
                    path=where, layers=stated.layers, why=stated.why
                )
            for held in gaps_alike:
                recorded = found.stated_gaps_alike.add(path=where, why=held.why)
                for upper, lower, width in held.gaps:
                    recorded.gaps.add(upper=upper, lower=lower, width=width)
    record_g13_lines(found, cell)
    record_least_widths(found, tech, cell)
    record_end_pads(found, tech, cell)
    # The transistors' fingers and the taps, which the tap distance and the
    # tap contacts both read, found once; fingers that can't be recognised
    # are the error of each check that runs and reads them.
    distances = taps.Distances(taps.Drawing.of(s for _, s in cell.flat()))
    fingers: list[Finger] = []
    finger_error: FingerError | None = None
    try:
        fingers = fingers_lib.fingers(cell, package)
    except FingerError as error:
        finger_error = error
    if finger_error is not None and _runs(pdk.descriptor.signoff.tap_distance):
        found.errors.add(hazard=tap_distance.HAZARD, reason=str(finger_error))
    else:
        found.findings.extend(
            tap_distance.findings(
                cell, package, Tech(pdk), fingers=fingers, distances=distances
            )
        )
        _checked(found, tap_distance.HAZARD, signoff.tap_distance)
    held: dict[str, int] = {}
    check_well_bias(found, package, pdk, signoff.well_bias, held, cell)
    if finger_error is not None and _runs(signoff.tap_contacts):
        found.errors.add(hazard=tap_contacts.HAZARD, reason=str(finger_error))
    else:
        found.findings.extend(
            tap_contacts.findings(
                cell,
                package,
                signoff.tap_contacts,
                fingers=fingers,
                distances=distances,
                every=bool(filled.of(tap_contacts.HAZARD)),
            )
        )
        _checked(found, tap_contacts.HAZARD, signoff.tap_contacts)
    if finger_error is not None and _runs(signoff.butted_taps):
        found.errors.add(hazard=butted_taps.HAZARD, reason=str(finger_error))
    elif finger_error is None:
        found.findings.extend(
            butted_taps.findings(cell, package, signoff.butted_taps, fingers=fingers)
        )
        held[butted_taps.HAZARD] = butted_taps.held(cell, package, fingers)
        _checked(found, butted_taps.HAZARD, signoff.butted_taps)
    if finger_error is not None and _runs(signoff.source_tap_distance):
        found.errors.add(hazard=source_taps.HAZARD, reason=str(finger_error))
    elif finger_error is None:
        try:
            measured = (
                source_taps.sources(cell, package, tech, fingers)
                if _runs(signoff.source_tap_distance)
                else []
            )
        except source_taps.RebuildError as error:
            found.errors.add(hazard=source_taps.HAZARD, reason=str(error))
        else:
            found.findings.extend(
                source_taps.findings(signoff.source_tap_distance, measured)
            )
            held[source_taps.HAZARD] = source_taps.held(measured)
            _checked(found, source_taps.HAZARD, signoff.source_tap_distance)
    found.findings.extend(
        guard_rings.findings(cell, package, Tech(pdk), signoff.guard_rings)
    )
    held[guard_rings.HAZARD] = guard_rings.held(cell)
    _checked(found, guard_rings.HAZARD, signoff.guard_rings)
    if finger_error is not None and _runs(signoff.u_shaped_diffusion):
        found.errors.add(hazard=u_shaped_diffusion.HAZARD, reason=str(finger_error))
    elif finger_error is None:
        found.findings.extend(
            u_shaped_diffusion.findings(
                cell, signoff.u_shaped_diffusion, fingers=fingers
            )
        )
        held[u_shaped_diffusion.HAZARD] = u_shaped_diffusion.held(cell)
        _checked(found, u_shaped_diffusion.HAZARD, signoff.u_shaped_diffusion)
    found.findings.extend(
        contact_coverage.findings(
            cell,
            package,
            pdk.descriptor,
            signoff.contact_coverage,
            every=bool(filled.of(contact_coverage.HAZARD)),
        )
    )
    _checked(found, contact_coverage.HAZARD, signoff.contact_coverage)
    cuts: list[matched_cuts.Cut] | None = None
    strip_error: matched_cuts.StripError | None = None
    if finger_error is None and matched_cuts.figures(signoff.matched_cuts):
        try:
            cuts = matched_cuts.cuts(cell, package, Tech(pdk), fingers)
        except matched_cuts.StripError as error:
            strip_error = error
    singles, stated = redundant_cuts.findings(
        cell, package, Tech(pdk), signoff.redundant_cuts
    )
    found.findings.extend(singles)
    found.stated.extend(stated)
    _checked(found, redundant_cuts.HAZARD, signoff.redundant_cuts)
    if finger_error is not None and _runs(signoff.matched_cuts):
        found.errors.add(hazard=matched_cuts.HAZARD, reason=str(finger_error))
    elif strip_error is not None:
        found.errors.add(hazard=matched_cuts.HAZARD, reason=str(strip_error))
    else:
        if cuts is not None:
            found.matched_cut_guidelines.extend(
                matched_cuts.judgements(
                    cell,
                    package,
                    signoff.matched_cuts,
                    cuts,
                    {
                        (item.cut, item.layer): item.guideline
                        for item in signoff.package_guidelines.matched_cuts
                    },
                )
            )
        found.findings.extend(
            matched_cuts.findings(
                cell,
                package,
                Tech(pdk),
                signoff.matched_cuts,
                fingers=fingers,
                held=cuts,
            )
        )
        found.stated_matched_cuts.extend(
            matched_cuts.stated(
                cell,
                package,
                Tech(pdk),
                signoff.matched_cuts,
                fingers=fingers,
                held=cuts,
            )
        )
        _checked(found, matched_cuts.HAZARD, signoff.matched_cuts)
    try:
        found.findings.extend(
            resistor_routing.findings(
                cell, package, Tech(pdk), signoff.routing_over_resistors
            )
        )
    except passive_units.UnitError as error:
        found.errors.add(hazard=resistor_routing.HAZARD, reason=str(error))
    else:
        _checked(found, resistor_routing.HAZARD, signoff.routing_over_resistors)
    check_circuit(found, package, pdk, filled, held, dummies(library), bins)
    return found


def record_g13_lines(found: report_pb2.SignoffReport, cell: Cell) -> None:
    """Records in `found` each G13 finding of `cell` and of each cell in it,
    once, under the cell that found it, in that cell's frame, with the
    drawing that drew its line by its path there (`G13LineFinding.scope`):
    two drawings' findings at one line, a `pass_through`'s copy of a
    placed cell's pin on the cell's own line, stay two, each read by its
    own reason, as a statement covers its own drawing's line alone
    (decisions/verification.md, "G13's check reads the finished cell
    ...")."""
    recorded: set[tuple[str, str, str, int, int, int, int, str, str]] = set()
    for _, part, _ in _cells(cell):
        for finding in part.g13_lines:
            r = finding.line.rect
            key = (
                part.name,
                finding.line.net,
                finding.line.layer,
                r.x0,
                r.y0,
                r.x1,
                r.y1,
                finding.kind,
                finding.line.scope,
            )
            if key in recorded:
                continue
            recorded.add(key)
            found.g13_lines.add(
                cell=part.name,
                net=finding.line.net,
                layer=finding.line.layer,
                line=finding.line.rect.proto(),
                target_width_nm=finding.target_width_nm,
                drawn_width_nm=finding.drawn_width_nm,
                statement=finding.statement,
                why=finding.why,
                kind=finding.kind,
                scope=finding.line.scope,
            )


def record_least_widths(
    found: report_pb2.SignoffReport, tech: Tech, cell: Cell
) -> None:
    """Records in `found` the least-width lines of `cell` and of each cell
    in it (`least_width_lines`), once, under the cell whose drawing it is
    and under `cell`, where `cell` places it, each in that cell's frame and
    with its drawing by its path there, as the end pads are
    (`record_end_pads`): a line that each drawing that drew it states among
    the stated ones, with each drawing's reason, and a drawing's line that
    it doesn't state among the unstated ones, which a DFM.2 marker's reader
    holds each drawing to, a block's under its parent too, where a marker
    may run along a wire that the parent continues from the block's."""
    recorded: set[tuple[str, str, str, str, int, int, int, int, str]] = set()
    for path, part, to_top in _cells(cell):
        owners = [(part.name, Transform(), "")]
        if path:
            owners.append((cell.name, to_top, path))
        for net, layer, line, scope, why in least_width_lines(tech, part):
            for owner, frame, at in owners:
                r = frame.rect(line)
                drawer = _within(at, scope)
                key = (owner, drawer, net, layer, r.x0, r.y0, r.x1, r.y1, why)
                if key in recorded:
                    continue
                recorded.add(key)
                records = (
                    found.stated_least_widths if why else found.unstated_least_widths
                )
                records.add(
                    cell=owner,
                    net=net,
                    layer=layer,
                    line=r.proto(),
                    why=why,
                    scope=drawer,
                )


def least_width_lines(
    tech: Tech, part: Cell
) -> Iterator[tuple[str, str, Rect, str, str]]:
    """Each least-width metal line of `part`'s own, by net, layer and
    rectangle, with each drawing that drew it, the cell's own or a
    flattened subcell's (`Shape.scope`), whose scope keeps its statements,
    and that drawing's reason, once for each: the line is explained, its
    reason not empty, only where each drawing that drew it states it,
    each by its own statements; else each drawing that doesn't is given
    with no reason, and the others not at all. A reader of a DFM.2 marker
    takes a statement only where each drawing whose line meets the marker
    states one of them there (`guidelines.stated_width_why`)."""
    drawn_by = {
        "": part.least_widths,
        **{scope.path: scope.least_widths for scope in part.subcells},
    }
    lines: dict[tuple[str, str, Rect], list[str]] = {}
    for shape in part.shapes:
        if shape.layer in tech.metals and min(
            shape.rect.width, shape.rect.height
        ) == tech.width(shape.layer):
            lines.setdefault((shape.net, shape.layer, shape.rect), []).append(
                shape.scope
            )
    for (net, layer, r), scopes in lines.items():
        whys = {
            scope: next(
                (
                    stated.why
                    for stated in drawn_by.get(scope, ())
                    if not (stated.nets and net not in stated.nets)
                    and not (stated.layers and layer not in stated.layers)
                ),
                "",
            )
            for scope in dict.fromkeys(scopes)
        }
        stated = all(whys.values())
        for scope, why in whys.items():
            if stated or not why:
                yield net, layer, r, scope, why


def record_end_pads(found: report_pb2.SignoffReport, tech: Tech, cell: Cell) -> None:
    """Records in `found` the end pads of `cell` and of each cell in it,
    under the cell whose drawing it is and under `cell`, where `cell`
    places it, each in that cell's frame and with the drawing that drew or
    judged it by its path there (`StatedNoEndPad.scope`): each cut whose
    end pads a `no_end_pads` statement excepts (`excepted_end_pads`); each
    outcome of the end-pad pass; and the ends of each such cut, on the
    statement's or the outcome's metal, as the end-pad reading reads them
    among all the metal of the cell recorded under, `cell`'s every block's
    under `cell`, each with each drawing whose metal draws it
    (`EndPadLanding`, `relaxed_rules.draws_end`), so that a reader asks
    evidence of every end there, one that no outcome judged among them. An
    outcome is recorded with its line's direction, which, where its cell doesn't
    record one, is that of the one end there that the outcome's own drawing
    draws, if it draws one (`_Metal.ends`), in the cell whose pass judged
    it, turned with each frame that it is recorded in. An outcome that left
    its end without a pad, but for one already covered, is recorded under a
    cell only where that cell's metal reads its end, by its direction, or,
    where it has none, an end, that no drawing outside the one that judged
    it draws, a block that a flattened subcell placed within the subcell's
    (`_Metal.inside`): a block's outcome carried up to its parent, or a
    subcell's into its placer, is of an end that the drawing above may cover
    or change, reaching its far station, and then its reason explains no end
    there, which that drawing didn't judge. A reader matches a statement to
    an end by them, never by the cut alone, as several drawings may draw
    the ends of one cut, a parent's metal at a block's cut among them
    (guidelines.py, `_end_reasons`)."""
    recorded: set[tuple[str, str, str, str, int, int, int, int, str]] = set()
    landed: set[tuple[str, str, str, int, int, int, int, str, str]] = set()
    metals: dict[str, _Metal] = {}

    def metal_of(root: Cell) -> _Metal:
        if root.name not in metals:
            metals[root.name] = _Metal(tech, root)
        return metals[root.name]

    def land(owner: str, root: Cell, cut: Shape, rect: Rect, metal: str) -> None:
        """Records the ends of `cut`, standing at `rect` in `root`, which is
        recorded under `owner`, on `metal`, each with each drawing that
        draws it, once."""
        for along, drawers in metal_of(root).ends(cut.layer, rect, metal):
            for drawer in sorted(drawers):
                end = (
                    owner,
                    cut.layer,
                    metal,
                    rect.x0,
                    rect.y0,
                    rect.x1,
                    rect.y1,
                    along,
                    drawer,
                )
                if end in landed:
                    continue
                landed.add(end)
                found.end_pad_landings.add(
                    cell=owner,
                    cut=cell_pb2.Shape(layer=cut.layer, net=cut.net, rect=rect.proto()),
                    metal=metal,
                    along=along,
                    scope=drawer,
                )

    for path, part, to_top in _cells(cell):
        owners = [(part.name, Transform(), "", part)]
        if path:
            owners.append((cell.name, to_top, path, cell))
        for shape, metal, why in excepted_end_pads(tech, part):
            for owner, frame, at, root in owners:
                rect = frame.rect(shape.rect)
                scope = _within(at, shape.scope)
                key = (
                    owner,
                    shape.layer,
                    scope,
                    metal,
                    rect.x0,
                    rect.y0,
                    rect.x1,
                    rect.y1,
                    why,
                )
                if key not in recorded:
                    recorded.add(key)
                    found.stated_no_end_pads.add(
                        cell=owner,
                        net=shape.net,
                        metal=metal,
                        cut=cell_pb2.Shape(
                            layer=shape.layer, net=shape.net, rect=rect.proto()
                        ),
                        why=why,
                        scope=scope,
                    )
                land(owner, root, shape, rect, metal)
        for outcome in part.end_pad_outcomes:
            padless = not outcome.drawn and outcome.blocker != relaxed_rules.COVERED
            direction = outcome.along
            if padless and not direction:
                # The direction of the one end at the cut that the outcome's
                # own drawing draws, in the cell whose pass judged it, before
                # any cell above reads it: none where it draws none or more,
                # never another drawing's end.
                own = [
                    along
                    for along, drawers in metal_of(part).ends(
                        outcome.cut.layer, outcome.cut.rect, outcome.metal
                    )
                    if outcome.scope in drawers
                ]
                if len(own) == 1:
                    direction = own[0]
            for owner, frame, at, root in owners:
                rect = frame.rect(outcome.cut.rect)
                scope = _within(at, outcome.scope)
                # The cut's ends on the metal, among the assembled metal, so
                # that an end that no outcome judged, as another drawing's
                # metal that joins the landing beside the cut, needs its own
                # evidence too.
                land(owner, root, outcome.cut, rect, outcome.metal)
                along = direction
                if along and frame.rotation % 180:
                    along = "x" if along == "y" else "y"
                if padless:
                    # An end left without a pad stands where the metal of
                    # the cell recorded under still reads it as the drawing
                    # that judged it read it, by its direction, or where it
                    # has none any end, which no drawing outside that one
                    # draws (`_Metal.inside`): a parent's metal may cover a
                    # placed block's end, or reach its far station, as a
                    # widening strip beside its line does, and its placer's
                    # a subcell's, and then the reason explains no end
                    # there. A parent's own outcome at its via on a block's
                    # rail judged the rail's end among the parent's metal.
                    metal = metal_of(root)
                    judged = {
                        end
                        for end, drawers in metal.ends(
                            outcome.cut.layer, rect, outcome.metal
                        )
                        if all(metal.inside(drawer, scope) for drawer in drawers)
                    }
                    if not judged or (along and along not in judged):
                        continue
                found.end_pads.add(
                    cell=owner,
                    cut=cell_pb2.Shape(
                        layer=outcome.cut.layer,
                        net=outcome.cut.net,
                        rect=rect.proto(),
                    ),
                    metal=outcome.metal,
                    drawn=outcome.drawn,
                    blocker=outcome.blocker,
                    statement_why=outcome.statement_why,
                    along=along,
                    scope=scope,
                )


class _Metal:
    """The conductors of a cell and of the cells in it, a cut's landings'
    layers, where they stand in it, each rectangle with the path in it of
    the drawing that drew it, "" for the cell's own (`Shape.scope`, after
    the path of the instances that it is in), by layer and from the left,
    so that the ends at a cut are read among them all, as the deck reads
    the assembled cell; and of each block that a flattened subcell placed,
    by its path, the subcell's path in the cell that places the block
    (`SubcellScope.instances`), the deepest's where subcells nest, as its
    flatten placed the block in that cell under its own name."""

    def __init__(self, tech: Tech, cell: Cell) -> None:
        self.tech = tech
        layers: dict[str, list[tuple[Rect, str]]] = {}
        for path, shape in cell.flat():
            if not tech.is_cut(shape.layer):
                layers.setdefault(shape.layer, []).append(
                    (shape.rect, _within(path, shape.scope))
                )
        self.placers: dict[str, str] = {}
        for at, placed in cell.walk():
            for scope in sorted(placed.subcells, key=lambda s: s.path.count("/")):
                for name in scope.instances:
                    self.placers[_within(at, name)] = scope.path
        self.layers = {
            layer: sorted(found, key=lambda item: item[0].x0)
            for layer, found in layers.items()
        }
        self.starts = {
            layer: [r.x0 for r, _ in found] for layer, found in self.layers.items()
        }
        self.widest = {
            layer: max(r.width for r, _ in found)
            for layer, found in self.layers.items()
        }
        self.read: dict[tuple[str, Rect, str], list[tuple[str, frozenset[str]]]] = {}

    def drawing(self, path: str) -> str:
        """The drawing at `path` in the cell, a drawing's path as
        `Shape.scope` and the instances give it, with the drawings that it
        is within: each block that a flattened subcell placed after the
        subcell's path, so that "X1", which the subcell `held` placed, is
        "held/X1"."""
        within: list[str] = []
        at = ""
        for name in path.split("/") if path else ():
            at = _within(at, name)
            if at in self.placers:
                within.append(self.placers[at])
            within.append(name)
        return "/".join(within)

    def inside(self, drawer: str, drawing: str) -> bool:
        """Whether the drawing at the path `drawer` in the cell is within
        the drawing at `drawing`: it, or what it places or flattened, a
        block that a subcell of it placed among them (`drawing`); every
        drawing is within the cell's own, ""."""
        if not drawing:
            return True
        drawer, drawing = self.drawing(drawer), self.drawing(drawing)
        return drawer == drawing or drawer.startswith(f"{drawing}/")

    def near(self, layer: str, around: Rect) -> list[tuple[Rect, str]]:
        """The rectangles of `layer` that share area or an edge with
        `around`, each with its drawing."""
        found = self.layers.get(layer, [])
        if not found:
            return []
        starts = self.starts[layer]
        low = bisect.bisect_left(starts, around.x0 - self.widest[layer])
        high = bisect.bisect_right(starts, around.x1)
        return [
            (r, drawer)
            for r, drawer in found[low:high]
            if r.x0 <= around.x1
            and around.x0 <= r.x1
            and r.y0 <= around.y1
            and around.y0 <= r.y1
        ]

    def ends(
        self, cut_layer: str, cut: Rect, metal: str
    ) -> list[tuple[str, frozenset[str]]]:
        """The ends of narrow lines of `metal` at the cut `cut` of
        `cut_layer` among the cell's conductors, as the end-pad reading
        reads them (`Tech.end_pad_candidates`), each by its direction, "x"
        or "y", with the drawings whose metal draws it, standing at its far
        station (`relaxed_rules.draws_end`)."""
        key = (cut_layer, cut, metal)
        if key not in self.read:
            near = self.near(metal, cut.grown(_END_REACH))
            self.read[key] = [
                (
                    _along(line),
                    frozenset(
                        drawer
                        for r, drawer in near
                        if relaxed_rules.draws_end(r, line, cut)
                    ),
                )
                for line, _ in self.tech.end_pad_candidates(
                    cut_layer, cut, metal, [r for r, _ in near]
                )
            ]
        return self.read[key]


# How far from a cut the end-pad reading looks: a line's far station 500 nm
# past it, and its corridor 1 um beside it (end_pads.rs' `REMOTE`,
# `BESIDE`), with room for the metal that reaches them.
_END_REACH = 2000


def _along(line: Rect) -> str:
    """The direction of `line`, as G13's end-pad pass gives its line's
    (`EndPadOutcome.along`): "y" where it is taller than wide, else "x"."""
    return "y" if line.height > line.width else "x"


def _within(path: str, scope: str) -> str:
    """The path, in a cell, of the drawing `scope` of the cell at `path` in
    it, `path` "" for the cell itself (layout/subcells.py's `within`)."""
    if not path:
        return scope
    return f"{path}/{scope}" if scope else path


def excepted_end_pads(tech: Tech, part: Cell) -> Iterator[tuple[Shape, str, str]]:
    """The cuts of `part`'s own whose end pads on a metal a `no_end_pads`
    statement excepts, each with the metal and the statement's reason, in
    the cell's order of its shapes and statements: by the cut's net and the
    metal, and, where the statement names the routing's vias (`at`), the
    cuts that those vias drew alone, as the cell records them
    (`Cell.named_cuts`), as single cuts' are (decisions/routing.md, "The
    lowering keeps the room of the end pad ..."). A cut is excepted by the
    statements of the drawing that drew it alone (`Shape.scope`): the
    cell's own, or a flattened subcell's, whose scope keeps them and the
    cuts that its vias drew (`Cell.subcells`, layout/subcells.py)."""
    drawings = {
        "": (part.no_end_pads, part.named_cuts, Transform()),
        **{
            scope.path: (scope.no_end_pads, scope.named_cuts, scope.transform)
            for scope in part.subcells
        },
    }
    named_vias: dict[tuple[str, str, Rect], set[str]] = {}
    for scope, (_, cuts, frame) in drawings.items():
        for named in cuts:
            placed = named.cut.transformed(frame)
            named_vias.setdefault((scope, placed.layer, placed.rect), set()).add(
                named.via
            )
    for shape in part.shapes:
        if not tech.is_cut(shape.layer):
            continue
        statements = drawings[shape.scope][0] if shape.scope in drawings else ()
        vias = named_vias.get((shape.scope, shape.layer, shape.rect), set())
        for metal in tech.end_pad_layers(shape.layer):
            for stated in statements:
                if (stated.nets and shape.net not in stated.nets) or (
                    stated.layers and metal not in stated.layers
                ):
                    continue
                if stated.at and not vias & set(stated.at):
                    continue
                yield shape, metal, stated.why


def measure_circuit(
    package: circuit_pb2.Package,
    pdk: pdk_lib.Pdk,
    answers: signoff_pb2.Signoff | None = None,
) -> report_pb2.SignoffReport:
    """The sign-off report of the checks that read the circuit `package`
    alone, as `measure` measures them, for a sweep that draws no layout:
    the well bias (`check_well_bias`), then the device sizes, the MOS
    capacitors' gate area and the speed-critical fanout (`check_circuit`),
    by `answers`, by default the PDK's whole catalogue with Ledare's
    estimates (`checked_answers`); with every hazard that the PDK answers
    as unchecked."""
    if answers is None:
        filled = checked_answers(pdk)
    else:
        filled = check_estimates.filled(answers, [])
    found = report.report(package.top, pdk.name, filled.answers)
    held: dict[str, int] = {}
    check_well_bias(found, package, pdk, filled.answers.well_bias, held)
    check_circuit(found, package, pdk, filled, held)
    return found


def check_well_bias(
    found: report_pb2.SignoffReport,
    package: circuit_pb2.Package,
    pdk: pdk_lib.Pdk,
    answer: signoff_pb2.WellBias,
    held: dict[str, int],
    cell: Cell | None = None,
) -> None:
    """Adds to `found` the well bias's findings of the circuit `package` on
    `pdk` by `answer` (signoff/well_bias/well_bias.py), and of the second
    rings of `cell`,
    its layout's, where there is one (`well_bias.ring_findings`), or its
    error, and to `held` the bodies and the rings that it held: of a cell,
    whatever `answer` says, as `measure` holds them, and of the circuit
    alone, only where `answer` has the check run, which then walks no
    module that the check doesn't read. `measure` reports it after the tap
    distance, before the checks of the cell, and `measure_circuit`, of the
    circuit alone, first."""
    try:
        diodes = well_bias.junctions(pdk.descriptor)
        found.findings.extend(well_bias.findings(package, answer, diodes))
        rings = 0
        if cell is not None:
            found.findings.extend(well_bias.ring_findings(cell, package, answer))
            modules = {m.name: m for m in package.modules}
            rings = sum(1 for _ in well_bias.second_rings(cell, modules))
        if cell is not None or _runs(answer):
            held[well_bias.HAZARD] = well_bias.held(package, diodes) + rings
    except well_bias.WellBiasError as error:
        found.errors.add(hazard=well_bias.HAZARD, reason=str(error))
    else:
        _checked(found, well_bias.HAZARD, answer)


def check_circuit(
    found: report_pb2.SignoffReport,
    package: circuit_pb2.Package,
    pdk: pdk_lib.Pdk,
    filled: check_estimates.Filled[signoff_pb2.Signoff],
    held: dict[str, int],
    drawn: mos_capacitors.Dummies | None = None,
    bins: model_bins_pb2.ModelBins | None = None,
) -> None:
    """Adds to `found` what the last checks of the circuit `package` on
    `pdk` find, by `filled`'s answers, and the estimates that the checks
    held (`record_estimated`), with `held`, what each check held, which the
    well bias's and the cell's checks have added to: the device sizes, a
    transistor's by `bins` (`sizes`), the MOS capacitors' gate area, with
    the dummies that the cells draw, `drawn` (`check_mos_capacitors`), and
    the speed-critical fanout (`check_fanout`). A sweep's report of the
    circuit alone, which has no cells, holds them so (`measure_circuit`)."""
    answers = filled.answers
    sizes(found, package, pdk, answers, bins)
    check_mos_capacitors(found, package, answers.mos_capacitor_area, held, drawn)
    check_fanout(found, package, answers.speed_critical_fanout, held)
    record_estimated(found, filled, held)


def sizes(
    found: report_pb2.SignoffReport,
    package: circuit_pb2.Package,
    pdk: pdk_lib.Pdk,
    answers: signoff_pb2.Signoff,
    bins: model_bins_pb2.ModelBins | None = None,
) -> None:
    """Adds to `found` the device sizes' findings of the circuit `package`
    on `pdk`, by `answers`, a transistor's by `bins`, by default the bins of
    the PDK's models, which it loads only where the PDK answers the hazard
    by its classes' sizes; or the error that kept the check from measuring
    it; and records that it ran. A sweep's report of the circuit alone
    holds them so."""
    answer = answers.device_sizes
    if _runs(answer) and bins is None:
        bins = model_bins.load(pdk.name)
    try:
        found.findings.extend(
            device_sizes.findings(package, answer, bins or model_bins_pb2.ModelBins())
        )
    except device_sizes.DeviceSizesError as error:
        found.errors.add(hazard=device_sizes.HAZARD, reason=str(error))
    else:
        _checked(found, device_sizes.HAZARD, answer)


def _cells(
    cell: Cell, path: str = "", to_top: Transform = Transform()
) -> Iterator[tuple[str, Cell, Transform]]:
    """Each cell occurrence whose G13 room measure can report a line."""
    yield path, cell, to_top
    for instance in cell.instances:
        next_path = f"{path}/{instance.name}" if path else instance.name
        yield from _cells(
            instance.cell,
            next_path,
            instance.transform.then(to_top),
        )


def dummies(library: cell_pb2.Library) -> dict[str, list[circuit_pb2.Device]]:
    """The dummies that each cell of `library` draws and its module's
    netlist doesn't have, by the module's name, which is the cell's
    (`Geometry.dummies`)."""
    return {
        cell.name: list(cell.geometry.dummies)
        for cell in library.cells
        if cell.WhichOneof("body") == "geometry" and cell.geometry.dummies
    }


def check_mos_capacitors(
    found: report_pb2.SignoffReport,
    package: circuit_pb2.Package,
    answer: signoff_pb2.MosCapacitorArea,
    held: dict[str, int],
    drawn: mos_capacitors.Dummies | None = None,
) -> None:
    """Adds to `found` the MOS capacitors' finding of the circuit `package`
    by `answer` (signoff/mos_capacitors/mos_capacitors.py), with the
    dummies that its cells draw,
    `drawn`, or its error, and to `held` the MOSFETs that it held, which a
    sweep's report of the circuit alone, which has no cells, records
    too."""
    try:
        found.findings.extend(mos_capacitors.findings(package, answer, drawn))
        held[mos_capacitors.HAZARD] = mos_capacitors.held(package, drawn)
    except mos_capacitors.MosCapacitorError as error:
        found.errors.add(hazard=mos_capacitors.HAZARD, reason=str(error))
    else:
        _checked(found, mos_capacitors.HAZARD, answer)


def check_fanout(
    found: report_pb2.SignoffReport,
    package: circuit_pb2.Package,
    answer: signoff_pb2.SpeedCriticalFanout,
    held: dict[str, int],
) -> None:
    """Adds to `found` the speed-critical fanout's findings of the circuit
    `package` by `answer`
    (signoff/speed_critical_fanout/speed_critical_fanout.py), or its
    error, and to
    `held` the stated nets that it held, which a sweep's report of the
    circuit alone records too."""
    try:
        found.findings.extend(speed_critical_fanout.findings(package, answer))
        held[speed_critical_fanout.HAZARD] = speed_critical_fanout.held(package)
    except speed_critical_fanout.FanoutError as error:
        found.errors.add(hazard=speed_critical_fanout.HAZARD, reason=str(error))
    else:
        _checked(found, speed_critical_fanout.HAZARD, answer)


def checked_answers(
    pdk: pdk_lib.Pdk, estimated: Sequence[estimates_pb2.PdkEstimate] | None = None
) -> check_estimates.Filled[signoff_pb2.Signoff]:
    """`pdk`'s whole catalogue (`signoff.load`) with each figure of the
    checks' that it leaves out filled from `estimated`, by default Ledare's
    estimates of them, each from its library (`check_estimates.filled`)."""
    if estimated is None:
        estimated = check_estimates.load(pdk, ESTIMATES, estimates_pb2.PdkEstimate)
    return check_estimates.filled(signoff_lib.load(pdk), estimated)


def record_estimated(
    found: report_pb2.SignoffReport,
    filled: check_estimates.Filled[signoff_pb2.Signoff],
    held: dict[str, int],
) -> None:
    """Records in `found` each of Ledare's estimates that a check that ran
    held, in the catalogue's order, with how many items it held to it: of a
    hazard in `held`, as the well bias's bodies, that many, and of every
    other, its findings, as a check that holds a figure by an estimate
    reports every item; and each estimate of a check that couldn't measure
    the cell, as holding none, so that what checked the block names it. A
    sweep's report of the circuit alone records its well bias's so."""
    errored = {error.hazard for error in found.errors}
    descriptor = signoff_pb2.Signoff.DESCRIPTOR
    assert descriptor is not None
    hazards = sorted(
        {*found.checked, *errored} & {fill.hazard for fill in filled.fills},
        key=lambda hazard: descriptor.fields_by_name[hazard].index,
    )
    for hazard in hazards:
        for fill in filled.of(hazard):
            count = 0 if hazard in errored else held.get(hazard)
            if count is None:
                count = sum(f.hazard == hazard for f in found.findings)
            found.estimated.append(fill.words(count))
            for finding in found.findings:
                if finding.hazard == hazard:
                    finding.estimate = fill.name


_Answer = (
    pdk_pb2.TapDistance
    | signoff_pb2.DeviceSizes
    | signoff_pb2.TapContacts
    | signoff_pb2.ContactCoverage
    | signoff_pb2.RedundantCuts
    | pdk_pb2.MatchedCuts
    | signoff_pb2.WellBias
    | signoff_pb2.MosCapacitorArea
    | signoff_pb2.SpeedCriticalFanout
    | signoff_pb2.ButtedTaps
    | signoff_pb2.SourceTapDistance
    | signoff_pb2.GuardRings
    | signoff_pb2.UShapedDiffusion
    | signoff_pb2.RoutingOverResistors
)


def _runs(answer: _Answer) -> bool:
    """Whether the descriptor's `answer` has Ledare's check of its hazard
    run: by what the check reads (`limits`)."""
    return answer.WhichOneof("answer") == "limits"


def _checked(found: report_pb2.SignoffReport, hazard: str, answer: _Answer) -> None:
    """Records in `found` that the check of `hazard` ran without error,
    where the descriptor's `answer` has it run."""
    if _runs(answer):
        found.checked.append(hazard)


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser(
        description="Checks a layout for what sign-off checks that its cells "
        "and its circuit can break."
    )
    commands = parser.add_subparsers(dest="command", required=True)
    measuring = commands.add_parser("report")
    measuring.add_argument("--cells", required=True)
    measuring.add_argument("--circuit", required=True)
    measuring.add_argument("--pdk", required=True)
    # The PDK's catalogue filled from Ledare's estimates of the checks'
    # figures, with the fill's record (ledare/pdk/answers.bzl).
    measuring.add_argument("--answers", required=True)
    measuring.add_argument("--report", required=True)
    args = parser.parse_args(argv)
    library = cell_pb2.Library.FromString(Path(args.cells).read_bytes())
    package = circuit_pb2.Package.FromString(Path(args.circuit).read_bytes())
    found = measure(
        library,
        package,
        pdk_lib.load(args.pdk),
        filled=signoff_answers.read(Path(args.answers)),
    )
    Path(args.report).write_bytes(found.SerializeToString(deterministic=True))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
