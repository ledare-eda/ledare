"""The sign-off checks' command line, the main module of a layout's
`:<block>_<pdk>_signoff_report` action (ic/ledare/layout/layout.bzl):

    signoff report --cells=<path> --circuit=<path> --pdk=gf180mcuD
        --report=<path>

It runs the checks of the hazards of the PDK's catalogue that read the drawn
cell and the circuit alone, on those that the block's layout action wrote,
the tap distance (tap_distance.py), the tap contacts (tap_contacts.py), the
contact coverage (contact_coverage.py), the redundant cuts
(redundant_cuts.py) and the matched cuts (matched_cuts.py), of the cell, and
the well bias (well_bias.py) and the device sizes (device_sizes.py), of the
circuit, the latter by the bins of the PDK's models
(ic/ledare/pdk/model_bins.py), and writes their
SignoffReport, binary, whether or not the layout passes, with the hazards
that the PDK answers as unchecked, in its descriptor or its sign-off file
(`signoff.load`), but where Ledare estimates what the PDK leaves out, which
its checks hold, each of its estimates of their figures from its library
(ic/ledare/pdk/check_estimates.py), and the report names
(`SignoffReport.estimated`). Its test, `:<block>_<pdk>_signoff`, is
ic/ledare/layout/answers_reading.py's `signoff`, which judges the report by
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

from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout import cell_pb2
from ic.ledare.layout import fingers as fingers_lib
from ic.ledare.layout.cell import from_library
from ic.ledare.layout.fingers import Finger, FingerError
from ic.ledare.layout.signoff import (
    contact_coverage,
    device_sizes,
    matched_cuts,
    redundant_cuts,
    report,
    report_pb2,
    tap_contacts,
    tap_distance,
    taps,
    well_bias,
)
from ic.ledare.layout.tech import Tech
from ic.ledare.pdk import (
    check_estimates,
    estimates_pb2,
    model_bins,
    model_bins_pb2,
    pdk_pb2,
    signoff_pb2,
)
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.pdk import signoff as signoff_lib
from ic.ledare.pdk.signoff_estimates_listing import ESTIMATES


def measure(
    library: cell_pb2.Library,
    package: circuit_pb2.Package,
    pdk: pdk_lib.Pdk,
    answers: signoff_pb2.Signoff | None = None,
    estimated: Sequence[estimates_pb2.PdkEstimate] | None = None,
    bins: model_bins_pb2.ModelBins | None = None,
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
    `bins`, by default the bins of the PDK's models (`model_bins.load`)."""
    if library.top != package.top:
        raise ValueError(
            f"the cells are of {library.top}, the circuit of {package.top}"
        )
    cell = from_library(library)
    if answers is None:
        filled = checked_answers(pdk, estimated)
    else:
        filled = check_estimates.filled(answers, estimated or [])
    signoff = filled.answers
    found = report.report(cell.name, pdk.name, signoff)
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
    try:
        found.findings.extend(well_bias.findings(package, signoff.well_bias))
        held[well_bias.HAZARD] = well_bias.held(package)
    except well_bias.WellBiasError as error:
        found.errors.add(hazard=well_bias.HAZARD, reason=str(error))
    else:
        _checked(found, well_bias.HAZARD, signoff.well_bias)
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
        _checked(found, matched_cuts.HAZARD, signoff.matched_cuts)
    sizes(found, package, pdk, signoff, bins)
    record_estimated(found, filled, held)
    return found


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
    measuring.add_argument("--report", required=True)
    args = parser.parse_args(argv)
    library = cell_pb2.Library.FromString(Path(args.cells).read_bytes())
    package = circuit_pb2.Package.FromString(Path(args.circuit).read_bytes())
    found = measure(library, package, pdk_lib.load(args.pdk))
    Path(args.report).write_bytes(found.SerializeToString(deterministic=True))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
