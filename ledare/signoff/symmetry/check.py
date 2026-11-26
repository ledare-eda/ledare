"""The symmetry check of a block's layout: the program of its report
action, which reads the block's spec, its extracted netlist and its pool,
which a program of its own plans (plan.py), through its readings, which
another writes (read.py; symmetry_readings.py).

    check symmetry-report --circuit=<path> --pdk=gf180mcuD --readings=<path>
                          --report=<path>

Each check of a layout is a build action that writes its report whether or
not the layout passes, and a test that reads it, whose program is another
(ledare/signoff/reading.py), so that no action holds the code that
judges a report. DRC's action is ledare/signoff/drc/drc_check.py and LVS's
ledare/signoff/lvs/lvs.py, programs of their own, without this one's code.
`symmetry-report` compares the parasitics of the extracted netlist's nets
with those of their mirror images, by the schematic's symmetric and
mirrored pairs (`--circuit`, a binary Package; see mirror.py), and the
members of its matched groups by the parasitic rules of their levels, the
drops at the typical DC state that the block's spec declares, as the
pool's calibration measured it (calibration.py), writing a binary
SymmetryReport, with what the spec declares of that state, without what
the block lists. A group of resistors or capacitors is held to the spread
of two of its units, whose samples dealt Ledare's estimates of a mismatch
as the block takes them. Its readings give the extracted netlist as
`external_spice.parse` read it, what the spec says of its typical state
and the calibration's operating point and units, so that the program
carries none of the block's code nor the calibration's benches. The
actions name their files by their paths, as Bazel's actions do. The
function that measures of an extracted netlist's text, `symmetry_report`,
is a sweep's and the tests', its operating point and units theirs, by the
readings that `report_of` reads.
"""

from __future__ import annotations

import argparse
import sys
from collections.abc import Sequence
from pathlib import Path

from ledare import arguments
from ledare.circuit import circuit_pb2, external_spice
from ledare.layout import eda
from ledare.pdk import pdk as pdk_lib
from ledare.signoff.symmetry import mirror, symmetry_report_pb2
from ledare.signoff.symmetry.symmetry_readings import (
    SymmetryReadings,
    Units,
    in_process,
)
from ledare.spec.spec import Spec


def symmetry_report(
    pdk: pdk_lib.Pdk,
    spice: str,
    schematic: circuit_pb2.Package,
    operating: mirror.OperatingPoint | None = None,
    *,
    spec_class: type[Spec] | None,
    units: Units | None = None,
) -> symmetry_report_pb2.SymmetryReport:
    """The report of `spice`, the extracted netlist of `schematic`'s top
    module on `pdk`, at `operating`, the operating point, its passive units'
    spreads `units`, as a sweep and a test measure it: of its readings
    built in process (symmetry_readings.py's `in_process`), the netlist
    parsed with the PDK's vocabulary, `spec_class` the block's spec's class
    (None for a block without one), as the action's are read
    (`report_of`). Refuses the symmetry intents before it parses the
    netlist, as the readings' program does (read.py)."""
    mirror.symmetric(schematic)
    parsed = external_spice.parse(
        schematic.top, spice, external_spice.vocabulary(pdk.descriptor)
    )
    return report_of(pdk, schematic, in_process(parsed, spec_class, operating, units))


def report_of(
    pdk: pdk_lib.Pdk, schematic: circuit_pb2.Package, readings: SymmetryReadings
) -> symmetry_report_pb2.SymmetryReport:
    """Compares the parasitics of the nets of the extracted netlist of
    `schematic`'s top module, as its `readings` give it, with those of
    their mirror images, and the members of its matched groups by the
    explicit electrical intents, the drops at the readings' operating
    point, or, without one, not, for the reason that the readings give
    (`without`; see `mirror.compare_groups`); and records what the spec
    says of the DC state at which the drops are taken, its typical state or
    why it declares none (`no_operating_point`), so that the test holds the
    target's opt-out of the drops by the report alone, needing none of the
    block's code: what the check's action measures, without what the block
    lists, which its test reads (ledare/signoff/reading.py)."""
    report = symmetry_report_pb2.SymmetryReport(
        cell=schematic.top, pdk=pdk.name, symmetric=mirror.symmetric(schematic)
    )
    if readings.given:
        state = readings.typical_state
        report.typical_state = f"the DC state {state}" if state is not None else ""
        report.no_operating_point = readings.no_operating_point or ""
    cells = eda.extracted_cells(pdk)
    parsed = readings.spice
    if report.symmetric:
        comparison = mirror.compare(parsed, schematic, cells)
        report.compared = comparison.compared
        report.unmirrored.extend(comparison.unmirrored)
        for mismatch in comparison.mismatches:
            report.mismatches.add(
                quantity=mismatch.quantity,
                mirror=mismatch.mirror,
                value=mismatch.value,
                mirror_value=mismatch.mirror_value,
                unit=mismatch.unit,
            )
        for compared in comparison.comparisons:
            report.comparisons.add(
                quantity=compared.quantity,
                mirror=compared.mirror,
                value=compared.value,
                mirror_value=compared.mirror_value,
                unit=compared.unit,
                limit=compared.limit,
            )
    for group in mirror.compare_groups(
        parsed,
        schematic,
        cells,
        readings.operating,
        without=readings.without,
        units=readings.units,
    ):
        entry = report.groups.add(
            group=group.group, level=group.level, not_checked=group.not_checked
        )
        for rule in group.rules:
            measured = entry.rules.add(
                rule=rule.rule,
                not_checked=rule.not_checked,
                compared=len(rule.comparisons),
                covered=rule.covered,
                finger_current=rule.finger_current,
                unit_sigma=rule.unit_sigma,
                unit_spread=rule.unit_spread,
                resting=rule.resting,
                passive=rule.passive,
            )
            if rule.worst is not None:
                measured.worst.CopyFrom(_member_comparison(rule.worst))
            measured.shortfalls.extend(
                _member_comparison(shortfall) for shortfall in rule.shortfalls
            )
    return report


def _member_comparison(
    comparison: mirror.MemberComparison,
) -> symmetry_report_pb2.MemberComparison:
    return symmetry_report_pb2.MemberComparison(
        net=comparison.net,
        member=comparison.member,
        value=comparison.value,
        other=comparison.other,
        other_value=comparison.other_value,
        limit=comparison.limit,
        unit=comparison.unit,
    )


def measure_symmetry(args: argparse.Namespace) -> symmetry_report_pb2.SymmetryReport:
    """The symmetry check's report, as its action measures it: of the
    circuit, by its readings (`--readings`), without what the block lists,
    which its test reads."""
    pdk = pdk_lib.load(args.pdk)
    package = circuit_pb2.Package.FromString(Path(args.circuit).read_bytes())
    return report_of(pdk, package, SymmetryReadings.read(Path(args.readings)))


def report_symmetry(args: argparse.Namespace) -> bool:
    """The symmetry check's action: writes its report, binary, whether or
    not the layout passes."""
    report = measure_symmetry(args)
    Path(args.report).write_bytes(report.SerializeToString(deterministic=True))
    return True


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser()
    commands = parser.add_subparsers(dest="command", required=True)
    measuring = commands.add_parser("symmetry-report")
    measuring.add_argument("--pdk", required=True)
    measuring.add_argument("--circuit", required=True)
    # What the check reads of the block's spec, its extracted netlist and
    # its pool (read.py).
    measuring.add_argument("--readings", required=True)
    measuring.add_argument("--report", required=True)
    args = arguments.parse(parser, argv)
    return 0 if report_symmetry(args) else 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
