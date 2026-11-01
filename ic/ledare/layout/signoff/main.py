"""The sign-off checks' command line, the main module of a layout's
`:<block>_<pdk>_signoff_report` action (ic/ledare/layout/layout.bzl):

    signoff report --cells=<path> --circuit=<path> --pdk=gf180mcuD
        --report=<path>

It runs the checks of the hazards of the PDK's catalogue that read the drawn
cell and the circuit alone, on those that the block's layout action wrote,
the tap distance (tap_distance.py), the tap contacts (tap_contacts.py), the
contact coverage (contact_coverage.py), the redundant cuts
(redundant_cuts.py) and the matched cuts (matched_cuts.py), of the cell, and
the well bias (well_bias.py), of the circuit, and writes their
SignoffReport, binary, whether or not the layout passes, with the hazards
that the PDK answers as unchecked, in its descriptor or its sign-off file
(`signoff.load`). Its test, `:<block>_<pdk>_signoff`, is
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
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.signoff import (
    contact_coverage,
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
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.pdk import pdk_pb2, signoff_pb2
from ic.ledare.pdk import signoff as signoff_lib


def measure(
    library: cell_pb2.Library,
    package: circuit_pb2.Package,
    pdk: pdk_lib.Pdk,
    answers: signoff_pb2.Signoff | None = None,
) -> report_pb2.SignoffReport:
    """The sign-off report of the cells of `library`, a layout's, whose
    circuit is `package`, on `pdk`: what the checks find, and the hazards
    that the PDK answers as unchecked; a check that can't measure
    the cell says why in its `errors`, and one that ran without error is
    in its `checked`. The hazards' answers are `answers`, by default the
    PDK's whole catalogue, the descriptor's and its sign-off file's
    (`signoff.load`)."""
    if library.top != package.top:
        raise ValueError(
            f"the cells are of {library.top}, the circuit of {package.top}"
        )
    cell = from_library(library)
    signoff = signoff_lib.load(pdk) if answers is None else answers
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
    try:
        found.findings.extend(well_bias.findings(package, signoff.well_bias))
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
            )
        )
        _checked(found, tap_contacts.HAZARD, signoff.tap_contacts)
    found.findings.extend(
        contact_coverage.findings(
            cell, package, pdk.descriptor, signoff.contact_coverage
        )
    )
    _checked(found, contact_coverage.HAZARD, signoff.contact_coverage)
    # The matched devices' cuts, found once, which the redundant cuts read
    # beside the matched cuts' own check.
    held: list[matched_cuts.Cut] | None = None
    strip_error: matched_cuts.StripError | None = None
    if finger_error is None and matched_cuts.figures(signoff.matched_cuts):
        try:
            held = matched_cuts.cuts(cell, package, Tech(pdk), fingers)
        except matched_cuts.StripError as error:
            strip_error = error
    found.findings.extend(
        redundant_cuts.findings(
            cell,
            package,
            Tech(pdk),
            signoff.redundant_cuts,
            _matched(signoff.matched_cuts, held),
        )
    )
    _checked(found, redundant_cuts.HAZARD, signoff.redundant_cuts)
    if finger_error is not None and _runs(signoff.matched_cuts):
        found.errors.add(hazard=matched_cuts.HAZARD, reason=str(finger_error))
    elif strip_error is not None:
        found.errors.add(hazard=matched_cuts.HAZARD, reason=str(strip_error))
    else:
        found.findings.extend(
            matched_cuts.findings(
                cell,
                package,
                Tech(pdk),
                signoff.matched_cuts,
                fingers=fingers,
                held=held,
            )
        )
        _checked(found, matched_cuts.HAZARD, signoff.matched_cuts)
    return found


def _matched(
    answer: pdk_pb2.MatchedCuts, held: Sequence[matched_cuts.Cut] | None
) -> dict[tuple[str, Rect], dict[str, int]]:
    """The matched devices' cuts `held` (`matched_cuts.cuts`), by layer and
    place, each with the figures by which the PDK's answer to the matched
    cuts, `answer`, holds it, by conductor: what the redundant cuts hold a
    second cut beside one of them to. None where the matched cuts' check
    couldn't find them, which reports why."""
    figures = matched_cuts.figures(answer)
    if not figures or held is None:
        return {}
    by_cut: dict[tuple[str, Rect], dict[str, int]] = {}
    for cut in held:
        by_cut[cut.layer, cut.rect] = {
            layer: nm for (name, layer), nm in figures.items() if name == cut.layer
        }
    return by_cut


_Answer = (
    pdk_pb2.TapDistance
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
