"""What a sweep counts of the reports of the checks that read the
electromigration check's pool beside it, its `volts` column
(ic/ledare/sweep/sweep.py): each report's shortfalls as the target's
`known_violations` keys them, nothing listed, an entry each that the target
would list to accept them all, as the sweep's `em` column counts the
electromigration check's nets' layers, not their wires. `_POOL_CHECKS` in
ic/ledare/ledare.bzl names each check's function here (`shortfalls`), so
that the sweep names no check:
- the voltages (`voltages`), by the node and the cause that put items over
  their figures, as the target lists them (decided by the user, sign-off
  step 7c), a small set that covers them, as voltages_reading.py's `cover`
  chooses it, and by its item an item that no node puts there, or that no
  entry accepts;
- a resistor over its figure at a DC state (`resistor_currents`), which
  counts the guideline beside it too, the current that the PDK prefers
  (`preferred_resistor_currents`), whose report is that check's;
- a net whose wells the marker doesn't cover (`high_voltage_wells`).

A library of the sweep's alone, apart from the checks' programs and their
tests, so that an edit of it reruns neither."""

from __future__ import annotations

import math

from ic.ledare.layout.signoff import (
    high_voltage_wells_report_pb2,
    resistor_currents_report_pb2,
    voltages_reading,
    voltages_report_pb2,
)


def voltages(report: voltages_report_pb2.VoltagesReport) -> list[str]:
    """The entries that the target would list for the voltage check to
    accept every item over its figure in `report`: a node and a cause,
    "fn: overshoot", a small set that covers the items that a node puts over
    their figures, as `cover` chooses it, then, by its item, "M3: V_GS",
    each item that no node puts there, or that is infinitely over its
    figure, which no entry accepts."""
    covers = voltages_reading.coverage(report)
    found = [
        f"{node}: {cause}"
        for node, causes in voltages_reading.cover(report).items()
        for cause in causes
    ]
    found += sorted(
        finding.item
        for finding in voltages_reading.judged(report)
        if finding.over
        and not (math.isfinite(finding.ratio) and covers.get(finding.item))
    )
    return found


def resistor_currents(
    report: resistor_currents_report_pb2.ResistorCurrentsReport,
) -> list[str]:
    """Each resistor over its figure at a DC state in `report`, "R1", as the
    resistor current test holds them; not their peaks over the activities,
    which it leaves unchecked."""
    return [finding.item for finding in report.resistors if finding.over]


def high_voltage_wells(
    report: high_voltage_wells_report_pb2.HighVoltageWellsReport,
) -> list[str]:
    """Each net in `report` whose wells are above the rule's voltage without
    the marker over them, "vdd"."""
    return [finding.item for finding in report.wells if finding.falls_short]
