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
  step 7c), a small set that covers them, as
  signoff/voltages/voltages_reading.py's `cover`
  chooses it, and by its item an item that no node puts there, or that no
  entry accepts, each held to the block's own figure for its class's
  transients where it gives one, as the voltage test holds it (decided by
  the user on !380), and to Ledare's estimates whatever the block takes of
  them;
- a resistor over its figure at a DC state (`resistor_currents`), which
  counts the guideline beside it too, the current that the PDK prefers
  (`preferred_resistor_currents`), whose report is that check's;
- a net whose wells the marker doesn't cover (`high_voltage_wells`);
- a net whose poly is over its figure at a DC state (`poly_currents`),
  which counts the guideline beside it too, a run of poly narrower than a
  width whose DC drop is critical (`narrow_poly`), whose report is that
  check's;
- a MOSFET at its least length that conducts at a high V_DS, or an NMOS
  at it whose current reverses (`hot_carriers`), each a device and a
  finding;
- a diode forward-biased beyond its junction's figure (`diode_bias`).

A library of the sweep's alone, apart from the checks' programs and their
tests, so that an edit of it reruns neither."""

from __future__ import annotations

from collections.abc import Mapping

from ic.ledare import listing
from ic.ledare.signoff.diode_bias import diode_bias_report_pb2
from ic.ledare.signoff.high_voltage_wells import high_voltage_wells_report_pb2
from ic.ledare.signoff.hot_carriers import hot_carriers_reading, hot_carriers_report_pb2
from ic.ledare.signoff.poly_currents import poly_currents_report_pb2
from ic.ledare.signoff.resistor_currents import resistor_currents_report_pb2
from ic.ledare.signoff.voltages import voltages_reading, voltages_report_pb2

# The block's own figures for its devices' transients on the sweep's
# process, by device class (`listing.transient_figures`), which every
# check's function here is given and only the voltages' reads.
Figures = Mapping[str, listing.TransientFigure]


def voltages(report: voltages_report_pb2.VoltagesReport, figures: Figures) -> list[str]:
    """The entries that the target would list for the voltage check to
    accept every item over its figure in `report`, each of a class that
    `figures` holds held to it, as the voltage test holds it
    (`voltages_reading.own_figures`), of a copy, so that the sweep's record
    keeps the report that the check measured: a node and a cause, "fn:
    overshoot", a small set that covers the items that a node puts over
    their figures, as `cover` chooses it, then, by its item, "M3: V_GS",
    each item that no node puts there, or that is infinitely over its
    figure, which no entry accepts. A figure that holds nothing counts no
    entry: the test refuses it, and a variant whose items no longer fall
    short of it has none to list."""
    held = voltages_report_pb2.VoltagesReport()
    held.CopyFrom(report)
    voltages_reading.own_figures(held, figures, listing.Taken({}, {}, {}))
    return [entry.key for entry in voltages_reading.entries(held)]


def resistor_currents(
    report: resistor_currents_report_pb2.ResistorCurrentsReport, figures: Figures
) -> list[str]:
    """Each resistor over its figure at a DC state in `report`, "R1", as the
    resistor current test holds them; not their peaks over the activities,
    which it leaves unchecked. No figure of `figures` holds a current."""
    del figures
    return [finding.item for finding in report.resistors if finding.over]


def high_voltage_wells(
    report: high_voltage_wells_report_pb2.HighVoltageWellsReport, figures: Figures
) -> list[str]:
    """Each net in `report` whose wells are above the rule's voltage without
    the marker over them, "vdd". No figure of `figures` holds a well."""
    del figures
    return [finding.item for finding in report.wells if finding.falls_short]


def poly_currents(
    report: poly_currents_report_pb2.PolyCurrentsReport, figures: Figures
) -> list[str]:
    """Each net in `report` whose poly is over its figure at a DC state,
    "vdd", as the poly tests hold them, against Ledare's estimate where it
    gives the figure. No figure of `figures` holds poly."""
    del figures
    return [net.item for net in report.nets if net.over]


def hot_carriers(
    report: hot_carriers_report_pb2.HotCarriersReport, figures: Figures
) -> list[str]:
    """Each finding over its figure in `report`, "M3: V_DS", "M3:
    bidirectional", "M3: aging-critical", as the hot carrier test holds
    them, against Ledare's estimates where they give the figures. No figure
    of `figures` holds a current."""
    del figures
    return [
        finding.item
        for finding in hot_carriers_reading.findings(report)
        if finding.over
    ]


def diode_bias(
    report: diode_bias_report_pb2.DiodeBiasReport, figures: Figures
) -> list[str]:
    """Each diode over its junction's figure in `report`, "X1:D1", as the
    diode bias test holds them, against Ledare's estimate where it gives
    the figure. No figure of `figures` holds a diode."""
    del figures
    return [finding.item for finding in report.findings if finding.over]
