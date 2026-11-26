"""The diode bias test's verdict on its check's report, from the report alone
(`judge`): its target's opt-out, the electromigration check's, which it
follows, which must say what the spec declares where the block has a diode
(signoff/pool_reading.py's `opt_out_verdict`, as the other checks that read
the electromigration check's pool hold it), and is no concern of its own
where it has none, as nothing is then at risk; what kept the check from
measuring (`error`); what the target takes of Ledare's estimate of the
figure, which it may override and not decline (`as_taken`); and a
forward-biased diode, over its junction's figure, which fails the test
whatever the target lists, as its rule, ANT.16's or SkyWater's
AntennaDiode's reverse bias, is no block's to accept (`rule_problems`), each
diode named by the path of its instances, "D1" or "X1:D1"; and the report
for people (`summary`). Apart from the action's program, diode_bias_report.rs,
so that an edit of how the test judges reruns no action
(decisions/verification.md, "No action's program contains a test's judging
code").

The verdict is the crate `diode_bias_reading`'s (diode_bias_reading.rs), through its binding,
`ledare.signoff.diode_bias._diode_bias_reading`, which this module gives until the tests' program is Rust
(proposals/layout_in_rust.md, step 16i-15): the report goes to it as its
bytes, and the marks of the verdict come back, which `judge` sets on the
report as the Python's verdict set them."""

from __future__ import annotations

from collections.abc import Mapping

from ledare import listing
from ledare.signoff.diode_bias import _diode_bias_reading, diode_bias_report_pb2

# The key that names the check in `unchecked` (ledare/listing.bzl,
# `CHECKS`), the hazard's field of `Signoff`.
CHECK = "diode_bias"

# What the check reads at the DC states and the activities that the spec
# declares, as its opt-out's problem says.
READS = "its diodes' terminals"

# What the check holds, as its failures name it: a block without one has
# nothing at risk, and its test needs no opt-out
# (signoff/pool_reading.py's `opt_out_problem`).
SUBJECT = "diode"

_Report = diode_bias_report_pb2.DiodeBiasReport


def _code(text: str) -> bytes:
    """`text`'s code points, as the binding takes a str."""
    return text.encode("utf-8", "surrogatepass")


def _taken(
    taken: listing.Taken,
) -> tuple[list[bytes], list[tuple[bytes, list[tuple[bytes, float]]]]]:
    """What the target takes, as the binding takes it: its declines and its
    figures, by their names' code points."""
    return [_code(name) for name in taken.declined], [
        (
            _code(estimate),
            [
                (_code(figure), listing.a_float(value, "a figure"))
                for figure, value in given.items()
            ],
        )
        for estimate, given in taken.figures.items()
    ]


def _held(report: _Report, marks: list[tuple[int, float, float, bool]]) -> None:
    """Holds each marked diode of `report` to the block's figure."""
    for at, limit_v, ratio, over in marks:
        finding = report.findings[at]
        finding.limit_v, finding.ratio, finding.over = limit_v, ratio, over


def as_taken(report: _Report, taken: listing.Taken) -> list[str]:
    """`report` as the target takes Ledare's estimate of the figure that
    held its diodes (`DiodeBiasReport.estimated`), `taken`, and what is
    wrong with what it takes: a diode whose junction's figure it gives its
    own figure for is held to that figure, as the action held it to the
    estimate's, by its forward bias beyond its tolerance (`beyond_v`), and
    the estimate's own figure is refused; a decline of an estimate that
    holds a diode is refused, as the rule needs a figure and no block
    declines it. Whether a decline or an override holds nothing in the
    block, MOSFET or diode, is the voltage test's to say, which counts both
    (`VoltagesReport.junction_diodes`), so that a block without a diode
    needs no entry of its own here."""
    problems, marks = _diode_bias_reading.as_taken(
        listing.known_fields(report), *_taken(taken)
    )
    _held(report, marks)
    return problems


def judge(
    report: _Report,
    target: str,
    no_check: str,
    known: Mapping[str, listing.Entry],
    taken: listing.Taken,
) -> list[str]:
    """What fails `report`, which `target`'s action wrote, from the report
    alone: of a block without a diode (`SUBJECT`), an entry of `known`, the
    target's listed shortfalls of the check, each refused as nothing is at
    risk; else its opt-out (`no_check`, why the electromigration check's
    `unchecked` entry, which it follows, says that the check has nothing to
    read), which must say what the spec declares, failing it whatever was
    measured (`pool_reading.opt_out_verdict`); what kept the check from
    measuring (`error`); what is wrong with what the target takes of
    Ledare's estimate (`as_taken`); and, as it takes it, each diode over its
    figure and each listed shortfall, which its rule accepts none of. It
    marks `report` as the target sees it: unchecked for the opt-out's
    reason, and each diode held to the block's own figure."""
    verdict, unchecked, marks = _diode_bias_reading.judge(
        listing.known_fields(report),
        _code(target),
        _code(no_check),
        [
            (_code(name), _code(entry.why), listing.a_pin(entry.at_most))
            for name, entry in known.items()
        ],
        *_taken(taken),
    )
    if unchecked is not None:
        report.unchecked = unchecked
    _held(report, marks)
    return verdict


def summary(report: _Report) -> str:
    """What `report` says, for people: each diode's worst against its
    junction's figure, and every one over it."""
    return _diode_bias_reading.summary(listing.known_fields(report))
