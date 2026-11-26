"""The high-voltage wells' test's verdict on its check's report, from the
report alone (`judge`): its target's opt-out, the electromigration check's,
which it follows, which must say what the spec declares where the block has
what the check holds (signoff/pool_reading.py's `opt_out_verdict`, as the
other checks that read the electromigration check's pool hold it); what kept
the check from measuring (`error`); and a net above the rule's voltage with
a well that the marker doesn't cover, which the target's `known_violations`
doesn't list for the check, and an entry that no longer falls short or names
no net that a well is on (`known_problems`), each item as `known_violations`
names it, the net, "vdd" or "X1/mid" (ledare/listing.py); and the report for
people (`summary`). The check holds a rule, not a figure, so an entry states
no `at_most`. Apart from the action's program, high_voltage_wells_report.rs,
so that an edit of how the test judges reruns no action
(decisions/verification.md, "No action's program contains a test's judging
code").

The verdict is the crate `high_voltage_wells_reading`'s (high_voltage_wells_reading.rs), through its binding,
`ledare.signoff.high_voltage_wells._high_voltage_wells_reading`, which this module gives until the tests' program is Rust
(proposals/layout_in_rust.md, step 16i-15): the report goes to it as its
bytes, and the marks of the verdict come back, which `judge` sets on the
report as the Python's verdict set them."""

from __future__ import annotations

from collections.abc import Mapping

from ledare import listing
from ledare.quantity import quantity
from ledare.signoff.high_voltage_wells import (
    _high_voltage_wells_reading,
    high_voltage_wells_report_pb2,
)

# The key that names the check in `known_violations` and `unchecked`
# (ledare/listing.bzl, `CHECKS`), the hazard's field of `Signoff`.
CHECK = "high_voltage_wells"

# What the check reads at the DC states and the activities that the spec
# declares, as its opt-out's problem says.
READS = "its wells' nets"

# What the check holds, as its failures name it: a block without one has
# nothing at risk, and its test needs no opt-out
# (signoff/pool_reading.py's `opt_out_problem`).
SUBJECT = "n-well"


def _code(text: str) -> bytes:
    """`text`'s code points, as the binding takes a str."""
    return text.encode("utf-8", "surrogatepass")


def judge(
    report: high_voltage_wells_report_pb2.HighVoltageWellsReport,
    target: str,
    no_check: str,
    known: Mapping[str, listing.Entry],
) -> list[str]:
    """What fails `report`, which `target`'s action wrote, from the report
    alone: its target's opt-out (`no_check`, why the electromigration
    check's `unchecked` entry, which it follows, says that the check has
    nothing to read), no concern of its own where the cell has no n-well
    (`SUBJECT`), which must else say what the spec declares, failing it
    whatever was measured, and a listed net is stale where the check
    measures nothing (`pool_reading.opt_out_verdict`); what kept the check
    from measuring (`error`); and a shortfall must be what `known` lists,
    the target's entries of `known_violations` for the check. It marks
    `report` as the target sees it: unchecked for the opt-out's reason, and
    each listed net with its entry."""
    verdict, unchecked, marks = _high_voltage_wells_reading.judge(
        listing.known_fields(report),
        _code(target),
        _code(no_check),
        [
            (_code(name), _code(entry.why), listing.a_pin(entry.at_most))
            for name, entry in known.items()
        ],
    )
    if unchecked is not None:
        report.unchecked = unchecked
    for at, why in marks:
        report.wells[at].known = why
    return verdict


def summary(report: high_voltage_wells_report_pb2.HighVoltageWellsReport) -> str:
    """What `report` says, for people: each net that a well is on, its
    highest voltage at the rule's supply against the rule, and every one
    that falls short."""
    text, refused = _high_voltage_wells_reading.summary(listing.known_fields(report))
    if refused is not None:
        # The rule's voltage doesn't convert: quantity.py's own refusal of
        # it, with its own context, as the Python's summary raised it.
        quantity.value_in(report.rule.above, "V")
        raise quantity.QuantityError(refused)
    assert text is not None
    return text
