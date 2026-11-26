"""The hot carrier test's verdict on its check's report, from the report alone
(`judge`): its target's opt-out, the electromigration check's, which it
follows, which must say what the spec declares where the block has what the
check holds (signoff/pool_reading.py's `opt_out_verdict`, as the other
checks that read the electromigration check's pool hold it); what kept the
check from measuring (`error`); what the target takes of Ledare's estimates
of the figures, a decline, whose findings nothing then judges, or its own
figure, which holds each finding in the estimate's place (`as_taken`); and a
finding over its figure that the target's `known_violations` doesn't list
for the check, or more over it than the entry accepts, and an entry that no
longer falls short or names no finding that the check measures
(`known_problems`), each item a device and a finding, "M3: V_DS", "X1:M3:
bidirectional", "M3: aging-critical"; and the report for people (`summary`).
Apart from the action's program, hot_carriers_report.rs, so that an edit of
how the test judges reruns no action (decisions/verification.md, "No
action's program contains a test's judging code").

The verdict is the crate `hot_carriers_reading`'s
(hot_carriers_reading.rs), through its binding,
`ledare.signoff.hot_carriers._hot_carriers_reading`, which this module gives
until the tests' program is Rust (proposals/layout_in_rust.md, step 16i-15):
a report goes to it as its bytes, a str as its code points, and the marks
come back in the Python's order, which this module makes on the caller's
message one at a time, as the Python's verdict made them, so that a str
that the message refuses leaves it as the Python's did."""

from __future__ import annotations

from collections.abc import Iterator, Mapping, Sequence

from ledare import listing
from ledare.signoff.hot_carriers import (
    _hot_carriers_reading,
    hot_carriers_report_pb2,
)

# The key that names the check in `known_violations` and `unchecked`
# (ledare/listing.bzl, `CHECKS`), the hazard's field of `Signoff`.
CHECK = "hot_carriers"

# The check, for people, as its test and its failures name it.
NAME = "hot carrier"

# What the check reads at the DC states and the activities that the spec
# declares, as its opt-out's problem says.
READS = "its MOSFETs' currents and voltages"

# What the check holds, as its failures name it: a block without one has
# nothing at risk, and its test needs no opt-out
# (signoff/pool_reading.py's `opt_out_problem`).
SUBJECT = "MOSFET"

# The fields of the answer that its figures are, as an estimate's fill
# names them (`EstimatedFigure.field`): the current's; any other, as an
# estimate that fills the whole answer, the fraction's.
CURRENT_FIELD = "current"

# The findings, as an item names each after its device.
DRAIN = "V_DS"
BIDIRECTIONAL = "bidirectional"
AGING_CRITICAL = "aging-critical"

_Report = hot_carriers_report_pb2.HotCarriersReport
_Device = hot_carriers_report_pb2.HotCarrierDevice
_Finding = hot_carriers_report_pb2.HotCarrierFinding
_Point = hot_carriers_report_pb2.HotCarrierPoint


def of(device: _Device) -> Iterator[_Finding]:
    """Each finding of `device`: its a, then, of an NMOS, its e, and, of a
    device that the block states aging-critical, its b."""
    yield device.drain
    for name in ("bidirectional", "aging_critical"):
        if device.HasField(name):
            yield getattr(device, name)


def findings(report: _Report) -> Iterator[_Finding]:
    """Each finding of `report`, a device's in `of`'s order, in the
    devices' order."""
    for device in report.devices:
        yield from of(device)


def _code(text: str) -> bytes:
    """`text`'s code points, as the binding takes a str."""
    return text.encode("utf-8", "surrogatepass")


def _entries(
    known: Mapping[str, listing.Entry],
) -> list[tuple[bytes, bytes, float | None]]:
    """The target's entries, as the binding takes them."""
    return [
        (_code(name), _code(entry.why), listing.a_pin(entry.at_most))
        for name, entry in known.items()
    ]


def _taken(
    taken: listing.Taken,
) -> tuple[
    list[tuple[bytes, bytes]],
    list[tuple[bytes, bytes]],
    list[tuple[bytes, list[tuple[bytes, float]]]],
]:
    """What the target takes, as the binding takes it."""
    return (
        [(_code(name), _code(why)) for name, why in taken.declined.items()],
        [(_code(name), _code(why)) for name, why in taken.overridden.items()],
        [
            (
                _code(estimate),
                [
                    (_code(f), listing.a_float(value, "a figure"))
                    for f, value in given.items()
                ],
            )
            for estimate, given in taken.figures.items()
        ],
    )


def _hold(
    finding: _Finding, point: _Point | None, limit: float, ratio: float, over: bool
) -> None:
    """Holds `finding` at `point` to `limit`, with the crate's ratio and
    verdict, as the action held it (hot_carriers.py's `held`), keeping its
    item and its estimates."""
    kept = finding.item, list(finding.estimates)
    finding.Clear()
    finding.item = kept[0]
    finding.estimates.extend(kept[1])
    finding.limit = limit
    if point is None:
        return
    finding.value = point.volts
    finding.beyond_v = point.beyond_v
    finding.ratio = ratio
    finding.over = over
    finding.current_ua = point.current_ua
    finding.state = point.state
    finding.condition = point.condition
    finding.time_s = point.time_s


def _mark(report: _Report, events: Sequence[tuple], refused: str | None) -> None:
    """Makes the crate's marks on `report`, one at a time, in the order that
    the Python made them; then raises the ZeroDivisionError that a division
    raised after them, where one did."""
    for event in events:
        kind = event[0]
        if kind == "unchecked":
            report.unchecked = event[1]
        elif kind == "declined":
            _, d, field, why = event
            finding = getattr(report.devices[d], field)
            item = finding.item
            finding.Clear()
            finding.item = item
            finding.unchecked = why
        elif kind == "own":
            _, estimate, estimated, figure, unit, why = event
            report.own_figures.add(
                estimate=estimate,
                estimated=estimated,
                figure=figure,
                unit=unit,
                why=why,
            )
        elif kind == "floor":
            _, d, floor_ua = event
            report.devices[d].floor_ua = floor_ua
        elif kind == "hold":
            _, d, field, limit, way, at, ratio, over = event
            device = report.devices[d]
            point = None if way is None else getattr(device, way)[at]
            _hold(getattr(device, field), point, limit, ratio, over)
        else:
            _, d, field, why, at_most = event
            finding = getattr(report.devices[d], field)
            finding.known = why
            finding.at_most = at_most
    if refused is not None:
        raise ZeroDivisionError(refused)


def as_taken(report: _Report, taken: listing.Taken) -> list[str]:
    """`report` as the target takes Ledare's estimates of its figures,
    `taken`, and what is wrong with what it takes: where it declines one,
    every finding is dropped, as each rests on both figures and nothing
    then judges it; where it gives its own figure, a fraction of the most
    |V_DS| or a current in nA a square, each finding is held to it, as the
    action held it to the estimate's; and a decline or an override is
    refused where the check held nothing to the estimate, where it gives
    the estimate's own figure, or where the report has no such estimate."""
    problems, events, refused = _hot_carriers_reading.as_taken(
        listing.known_fields(report), _taken(taken)
    )
    _mark(report, events, refused)
    return problems


def judge(
    report: _Report,
    target: str,
    no_check: str,
    known: Mapping[str, listing.Entry],
    taken: listing.Taken | None = None,
) -> list[str]:
    """What fails `report`, which `target`'s action wrote, from the report
    alone: its target's opt-out (`no_check`, why the electromigration
    check's `unchecked` entry, which it follows, says that the check has
    nothing to read), no concern of its own where the block has no MOSFET
    (`SUBJECT`), which must else say what the spec declares, failing it
    whatever was measured, and a listed finding is stale where the check
    measures nothing (`pool_reading.opt_out_verdict`); what kept the check
    from measuring (`error`); what the target takes of Ledare's estimates of
    the figures (`as_taken`), where nothing rests on them without a MOSFET;
    and a shortfall must be what `known` lists, the target's entries of
    `known_violations` for the check, a finding over its figure that it
    doesn't list, or more over it than the entry accepts, and an entry of a
    finding that is within its figure, that nothing judges, or that the
    report doesn't have. It marks `report` as the target sees it: unchecked
    for the opt-out's reason, and each listed finding with its entry."""
    taken = taken or listing.Taken({}, {}, {})
    problems, events, refused = _hot_carriers_reading.judge(
        listing.known_fields(report),
        _code(target),
        _code(no_check),
        _entries(known),
        _taken(taken),
    )
    _mark(report, events, refused)
    return problems


def to_list(
    report: _Report, known: Mapping[str, listing.Entry], target: str = ""
) -> str:
    """What the target would list to accept every finding over its figure
    that `known` doesn't accept, by item, with what an entry accepts of it,
    its ratio and two of its tolerances, as fractions of its figure,
    rounded up to a hundredth, so that two solutions of the analysis, each
    a tolerance from the exact value, fail no test, as the voltage test's
    entries stand (signoff/voltages/voltages_reading.py's `at_most`): new
    items ready to paste as a `guideline_decline` for `hot_carriers` in its
    exceptions file (scoped to `target` when given, so pasting into a shared
    file doesn't collide with sibling targets), and already-listed items
    whose `at_most` is exceeded under a separate update header; "" where
    there is none."""
    words, raised = _hot_carriers_reading.to_list(
        listing.known_fields(report), _entries(known), _code(target)
    )
    if raised is not None:
        kind, said = raised
        raise {
            "ZeroDivisionError": ZeroDivisionError,
            "OverflowError": OverflowError,
            "ValueError": ValueError,
        }[kind](said)
    assert words is not None
    return words


def applied(report: _Report) -> tuple[float, float]:
    """The fraction of the most |V_DS| and the current a square that hold
    `report`'s findings: the target's own where its test recorded them
    (`own_figures`), else the estimates'."""
    return _hot_carriers_reading.applied(listing.known_fields(report))


def summary(report: _Report) -> str:
    """What `report` says, for people: each MOSFET at its least length
    against the figures, a guideline's where the PDK states it so, and
    every finding over them."""
    return _hot_carriers_reading.summary(listing.known_fields(report))
