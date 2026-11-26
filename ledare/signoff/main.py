"""The sign-off checks' command line in Python, which a layout's
`:<block>_<pdk>_signoff_report` action (ledare/layout/layout.bzl) ran until
the Rust program `signoff` (signoff/program) replaced it, and whose
`measure` and `measure_circuit` the checks' tests and the sweep call until
step 15g6b of proposals/layout_in_rust.md runs them through that program:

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
import sys
from collections.abc import Sequence
from pathlib import Path

from ledare.circuit import circuit_pb2
from ledare.layout import cell_pb2
from ledare.layout.cell import from_library
from ledare.layout.fingers import FingerError
from ledare.layout.tech import Tech, TechError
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
from ledare.signoff import _report, passive_units, report, report_pb2
from ledare.signoff.butted_taps import butted_taps
from ledare.signoff.contact_coverage import contact_coverage
from ledare.signoff.device_sizes import device_sizes
from ledare.signoff.guard_rings import guard_rings
from ledare.signoff.matched_cuts import matched_cuts
from ledare.signoff.mos_capacitors import mos_capacitors
from ledare.signoff.records import records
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
    # The cells as the Python reads them, for what it refuses, which the
    # cells read in Rust don't all refuse until the program reads them its
    # own way (proposals/layout_in_rust.md, step 15g6): no check reads them.
    name = from_library(library).name
    if filled is not None:
        if answers is not None or estimated is not None:
            raise ValueError("the answers are filled already: give no others")
    elif answers is None:
        filled = checked_answers(pdk, estimated)
    else:
        filled = check_estimates.filled(answers, estimated or [])
    signoff = filled.answers
    found = report.report(name, pdk.name, signoff)
    tech = Tech(pdk)
    # The cells' statements, G13 findings, least-width lines and end pads,
    # read of the cells' message in Rust.
    records.record(found, tech, library)
    # The cells read of their message in Rust, with the taps' drawing, which
    # the tap distance, the tap contacts and the butted taps read, and their
    # fingers, found once there when first asked; the contact coverage, the
    # redundant cuts, the matched cuts and the routing over resistors each
    # read the shapes of their own layers there, and make their own nets, as
    # their modules did, the matched devices' cuts found once; the guard
    # rings read every shape there, and the well bias's second rings and the
    # U-shaped diffusion what the cells record and draw of their own
    # (signoff/cells/cells.rs, matched.rs, rings.rs); and the source's taps
    # draw the rows and the taps again from what the cells record, through
    # the rows' crate (sources.rs).
    cells = _report.Cells(
        library.SerializeToString(),
        package.SerializeToString(),
        pdk.descriptor.SerializeToString(),
        TechError,
    )
    # The transistors' fingers, which the other checks read too, found once,
    # there; fingers that can't be recognised are the error of each check
    # that runs and reads them. No check here reads them in Python.
    finger_error: FingerError | None = None
    try:
        cells.find_fingers()
    except FingerError as error:
        finger_error = error
    if finger_error is not None and _runs(pdk.descriptor.signoff.tap_distance):
        found.errors.add(hazard=tap_distance.HAZARD, reason=str(finger_error))
    else:
        found.findings.extend(_findings(cells.tap_distance()))
        _checked(found, tap_distance.HAZARD, signoff.tap_distance)
    held: dict[str, int] = {}
    check_well_bias(found, package, pdk, signoff.well_bias, held, cells)
    if finger_error is not None and _runs(signoff.tap_contacts):
        found.errors.add(hazard=tap_contacts.HAZARD, reason=str(finger_error))
    else:
        found.findings.extend(
            _findings(
                cells.tap_contacts(
                    signoff.tap_contacts.SerializeToString(),
                    bool(filled.of(tap_contacts.HAZARD)),
                )
            )
        )
        _checked(found, tap_contacts.HAZARD, signoff.tap_contacts)
    if finger_error is not None and _runs(signoff.butted_taps):
        found.errors.add(hazard=butted_taps.HAZARD, reason=str(finger_error))
    elif finger_error is None:
        found.findings.extend(
            _findings(cells.butted_taps(signoff.butted_taps.SerializeToString()))
        )
        held[butted_taps.HAZARD] = cells.butted_held()
        _checked(found, butted_taps.HAZARD, signoff.butted_taps)
    if finger_error is not None and _runs(signoff.source_tap_distance):
        found.errors.add(hazard=source_taps.HAZARD, reason=str(finger_error))
    elif finger_error is None:
        try:
            sources, sources_held = cells.source_taps(
                signoff.source_tap_distance.SerializeToString()
            )
        except source_taps.RebuildError as error:
            found.errors.add(hazard=source_taps.HAZARD, reason=str(error))
        else:
            found.findings.extend(_findings(sources))
            held[source_taps.HAZARD] = sources_held
            _checked(found, source_taps.HAZARD, signoff.source_tap_distance)
    found.findings.extend(
        _findings(cells.guard_rings(signoff.guard_rings.SerializeToString()))
    )
    held[guard_rings.HAZARD] = cells.guard_rings_held()
    _checked(found, guard_rings.HAZARD, signoff.guard_rings)
    if finger_error is not None and _runs(signoff.u_shaped_diffusion):
        found.errors.add(hazard=u_shaped_diffusion.HAZARD, reason=str(finger_error))
    elif finger_error is None:
        found.findings.extend(
            _findings(
                cells.u_shaped_diffusion(signoff.u_shaped_diffusion.SerializeToString())
            )
        )
        held[u_shaped_diffusion.HAZARD] = cells.u_shaped_held()
        _checked(found, u_shaped_diffusion.HAZARD, signoff.u_shaped_diffusion)
    # The coverage's findings, after those before them, as one message.
    found.MergeFromString(
        cells.contact_coverage(
            signoff.contact_coverage.SerializeToString(),
            bool(filled.of(contact_coverage.HAZARD)),
        )
    )
    _checked(found, contact_coverage.HAZARD, signoff.contact_coverage)
    # The matched devices' cuts, found once in Rust before the redundant
    # cuts, as the matched cuts' error is held for their turn.
    cuts_found = False
    strip_error: matched_cuts.StripError | None = None
    if finger_error is None and matched_cuts.figures(signoff.matched_cuts):
        try:
            cells.matched_cuts()
            cuts_found = True
        except matched_cuts.StripError as error:
            strip_error = error
    # The single cuts' findings and the stated single cuts, after those
    # before them, as one message.
    found.MergeFromString(
        cells.redundant_cuts(signoff.redundant_cuts.SerializeToString())
    )
    _checked(found, redundant_cuts.HAZARD, signoff.redundant_cuts)
    if finger_error is not None and _runs(signoff.matched_cuts):
        found.errors.add(hazard=matched_cuts.HAZARD, reason=str(finger_error))
    elif strip_error is not None:
        found.errors.add(hazard=matched_cuts.HAZARD, reason=str(strip_error))
    else:
        hazard = signoff.matched_cuts.SerializeToString()
        if cuts_found:
            guidelines = [
                (item.cut, item.layer, item.guideline)
                for item in signoff.package_guidelines.matched_cuts
            ]
            found.matched_cut_guidelines.extend(
                report_pb2.MatchedCutJudgement.FromString(j)
                for j in cells.matched_judgements(hazard, guidelines)
            )
        found.findings.extend(_findings(cells.matched_findings(hazard)))
        found.stated_matched_cuts.extend(
            report_pb2.StatedMatchedCuts.FromString(s)
            for s in cells.matched_stated(hazard)
        )
        _checked(found, matched_cuts.HAZARD, signoff.matched_cuts)
    try:
        found.findings.extend(
            _findings(
                cells.resistor_routing(
                    signoff.routing_over_resistors.SerializeToString()
                )
            )
        )
    except passive_units.UnitError as error:
        found.errors.add(hazard=resistor_routing.HAZARD, reason=str(error))
    else:
        _checked(found, resistor_routing.HAZARD, signoff.routing_over_resistors)
    # No later check reads the cells in Rust: their tree is released.
    del cells
    check_circuit(found, package, pdk, filled, held, dummies(library), bins)
    return found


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
    cells: _report.Cells | None = None,
) -> None:
    """Adds to `found` the well bias's findings of the circuit `package` on
    `pdk` by `answer` (signoff/well_bias/well_bias.py), and of the second
    rings of `cells`, its layout's read in Rust, where there are some
    (well_bias.py's `ring_findings`, signoff/cells/rings.rs), or its
    error, and to `held` the bodies and the rings that it held: of cells,
    whatever `answer` says, as `measure` holds them, and of the circuit
    alone, only where `answer` has the check run, which then walks no
    module that the check doesn't read. `measure` reports it after the tap
    distance, before the checks of the cell, and `measure_circuit`, of the
    circuit alone, first."""
    try:
        diodes = well_bias.junctions(pdk.descriptor)
        found.findings.extend(well_bias.findings(package, answer, diodes))
        rings = 0
        if cells is not None:
            found.findings.extend(
                _findings(cells.well_bias_rings(answer.SerializeToString()))
            )
            rings = cells.second_rings()
        if cells is not None or _runs(answer):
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


def _findings(found: Sequence[bytes]) -> list[report_pb2.SignoffFinding]:
    """The findings of a check of the cells in Rust, from their bytes."""
    return [report_pb2.SignoffFinding.FromString(f) for f in found]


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
