"""The resistor current test's verdict on its check's report, from the report
alone (`judge`): its target's opt-out, the electromigration check's, which
it follows, which must say what the spec declares where the block has what
the check holds (signoff/pool_reading.py's `opt_out_verdict`, as the other
checks that read the electromigration check's pool hold it); what kept the
check from measuring (`error`); and a resistor over its figure that the
target's `known_violations` doesn't list for the check, or more over it than
the entry accepts, and an entry that no longer falls short or names no
resistor that the check holds to a figure (`known_problems`), each item as
`known_violations` names it, "R1" or "X1:R1" (ledare/listing.py); and the
report for people (`summary`). It judges the guideline beside it, the
current that the PDK prefers (`PREFERRED`), alike, by its own key, whose
report its own action writes. Apart from the actions' programs,
resistor_currents_report.rs of each hazard, so that
an edit of how the test judges reruns no action (decisions/verification.md,
"No action's program contains a test's judging code").

The verdict is the crate `resistor_currents_reading`'s (resistor_currents_reading.rs), through its binding,
`ledare.signoff.resistor_currents._resistor_currents_reading`, which this module gives until the tests' program is Rust
(proposals/layout_in_rust.md, step 16i-15): the report goes to it as its
bytes, and the marks of the verdict come back, which `judge` sets on the
report as the Python's verdict set them."""

from __future__ import annotations

from collections.abc import Mapping

from ledare import listing
from ledare.pdk import pdk_pb2
from ledare.signoff.resistor_currents import (
    _resistor_currents_reading,
    resistor_currents_report_pb2,
)

# The key that names the check in `known_violations` and `unchecked`
# (ledare/listing.bzl, `CHECKS`), the hazard's field of `Signoff`; and
# the guideline's beside it, the current that the PDK prefers, which the
# same code holds in an action and a test of their own.
CHECK = "resistor_currents"
PREFERRED = "preferred_resistor_currents"

# Each check, for people, as its test and its failures name it.
NAMES = {CHECK: "resistor current", PREFERRED: "preferred resistor current"}

# What the check reads at the DC states and the activities that the spec
# declares, as its opt-out's problem says.
READS = "its resistors' currents"

# What the check holds, as its failures name it: a block without one has
# nothing at risk, and its test needs no opt-out
# (signoff/pool_reading.py's `opt_out_problem`).
SUBJECT = "resistor"

# What a kind of figures is, for people, as the test and the sign-off table
# (the crate ledare/signoff/table, by the reading crate's copy) say it.
KINDS = {
    pdk_pb2.VoltageFigures.RELIABILITY: "a limit for a resistor's life",
    pdk_pb2.VoltageFigures.MODEL_VALIDITY: (
        "model validity, not a limit for a resistor's life"
    ),
    pdk_pb2.VoltageFigures.PREFERRED_USE: (
        "a preference that the source states without a reason, within the "
        "range where its models are valid"
    ),
}


def _code(text: str) -> bytes:
    """`text`'s code points, as the binding takes a str."""
    return text.encode("utf-8", "surrogatepass")


def judge(
    report: resistor_currents_report_pb2.ResistorCurrentsReport,
    target: str,
    no_check: str,
    known: Mapping[str, listing.Entry],
    check: str = CHECK,
) -> list[str]:
    """What fails `report`, which `target`'s action of `check` (`CHECK` or
    `PREFERRED`) wrote, from the report alone: its target's opt-out
    (`no_check`, why the electromigration check's `unchecked` entry, which
    it follows, says that the check has nothing to read), no concern of its
    own where the block has no resistor (`SUBJECT`), which must else say
    what the spec declares, failing it whatever was measured, and a listed
    resistor is stale where the check measures nothing
    (`pool_reading.opt_out_verdict`); what kept the check from measuring
    (`error`); and a shortfall must be what `known` lists, the target's
    entries of `known_violations` for the check. It marks `report` as the
    target sees it: unchecked for the opt-out's reason, and each listed
    resistor with its entry."""
    verdict, unchecked, marks = _resistor_currents_reading.judge(
        listing.known_fields(report),
        _code(target),
        _code(no_check),
        [
            (_code(name), _code(entry.why), listing.a_pin(entry.at_most))
            for name, entry in known.items()
        ],
        _code(check),
    )
    if unchecked is not None:
        report.unchecked = unchecked
    for at, why, at_most in marks:
        report.resistors[at].known = why
        report.resistors[at].at_most = at_most
    return verdict


def summary(
    report: resistor_currents_report_pb2.ResistorCurrentsReport, check: str = CHECK
) -> str:
    """What `report`, of `check`, says, for people: each resistor's worst
    current per um at the DC states against its figure, a guideline's where
    the PDK states it so, every one over it, and its peak over the
    activities, unchecked."""
    return _resistor_currents_reading.summary(
        listing.known_fields(report), _code(check)
    )
