"""The voltage test's verdict on its check's report, from the report alone
(`judge`): its target's opt-out, the electromigration check's, which it
follows, which must say what the spec declares where the block has what the
check holds (signoff/pool_reading.py's `opt_out_verdict`, as the other
checks that read the electromigration check's pool hold it); what kept the
check from measuring (`error`); the target's own figures for its devices'
transients by class, in place of the figures that hold them at DC, each a
peak and a duty cycle, which an item over its DC figure over a period meets
or doesn't, and which is refused where it holds nothing, in a copy of the
report that keeps what the action measured (`hold`);
and, strict both ways, an item over its figure, at the DC states and over
the activities' periods alike, that no entry of a node that covers it
(`coverage`) for the cause that puts it there, "fn: overshoot", accepts in
the target's `known_violations` for the check, or, where no node puts it
there, no entry of its item, "M3: V_GS" or "core: supply"
(ledare/listing.py), and an entry that covers nothing, no longer falls short
or names nothing that the check holds to a figure (`known_problems`); the
report for people, its items over their figures by the nodes that cover them
(`summary`); and what the target would list to accept what it doesn't, ready
to paste (`to_list`). Apart from the action's program, voltages_report.rs, so
that an edit of how the test judges reruns no action
(decisions/verification.md, "No action's program contains a test's judging
code").

The verdict and its words are the crate `voltages_reading`'s
(voltages_reading.rs, voltages_words.rs), through its binding,
`ledare.signoff.voltages._voltages_reading`, which this module gives until
the tests' program is Rust (proposals/layout_in_rust.md, step 16i-15): a
report goes to it as its bytes, of its known fields alone, a str as its
code points; a finding comes back by its list and its index, which this
module gives its callers as its message's own; the marks come back in the
Python's order, which this module makes on the caller's message one at a
time, as the Python made them; and what the Python raised comes back as its
class and words, which this module raises."""

from __future__ import annotations

from collections.abc import Mapping, Sequence
from dataclasses import dataclass
from typing import NoReturn

from ledare import listing
from ledare.pdk import pdk_pb2
from ledare.signoff.voltages import _voltages_reading, voltages_report_pb2

# The key that names the check in `known_violations` and `unchecked`
# (ledare/listing.bzl, `CHECKS`), the hazard's field of `Signoff`.
CHECK = "voltages"

# What the check reads at the DC states and the activities that the spec
# declares, as its opt-out's problem says.
READS = "its devices' terminals' voltages"

# What the check holds, as its failures name it: a block without one has
# nothing at risk, and its test needs no opt-out
# (signoff/pool_reading.py's `opt_out_problem`).
SUBJECT = "device"

# What a kind of figures is, for people, as the test and the sign-off table
# (the crate ledare/signoff/table, by the reading crate's copy) say it.
KINDS = {
    pdk_pb2.VoltageFigures.RELIABILITY: "limits for a device's life",
    pdk_pb2.VoltageFigures.MODEL_VALIDITY: (
        "model validity, not limits for a device's life"
    ),
}


# A node's entry in `known_violations` bounds what one cause puts over the
# figures at it, a bound for each cause (decided by the user on
# 2026-10-30), "fn: overshoot", "fn: PMOS forward bias": a junction's
# forward bias, by its device's polarity (`FORWARD_BIAS`; the polarity
# named at the user's request, !391), or any other quantity, a node kicked
# past a rail, as blocks/voltages.bzl gives their reasons. A forward
# bias names its polarity, as a PMOS's figure and an NMOS's differ,
# SKY130's 0.1 V and 0.3 V, so that an entry sized for one accepts none of
# the other's. ledare/listing.bzl's `VOLTAGE_CAUSES` is the same, for
# the BUILD files.
FORWARD_BIAS = {"nmos": "NMOS forward bias", "pmos": "PMOS forward bias"}
CAUSES = (*FORWARD_BIAS.values(), "overshoot")


@dataclass(frozen=True)
class EstimateIssue:
    """An invalid decline or override, scoped to its estimate and, where
    known, class/polarity figure and quantity. No reader parses its words
    to decide which voltage row it fails."""

    estimate: str
    message: str
    figure: str = ""
    quantity: str = ""


@dataclass(frozen=True)
class Held:
    """A report as its target holds it (`hold`): a copy of the report that
    the check's action wrote, its findings held again by what the target
    takes of Ledare's estimates, its own figures for its devices'
    transients and its statements of its forward-biased junctions; and what
    is wrong with what it takes of the estimates (`issues`) and with its own
    figures (`figure_problems`)."""

    report: voltages_report_pb2.VoltagesReport
    issues: tuple[EstimateIssue, ...]
    figure_problems: tuple[str, ...]

    @property
    def problems(self) -> list[str]:
        """What is wrong with what the target takes and gives, messages
        alone, for the check's test and other readers that judge the whole
        check."""
        messages = dict.fromkeys(issue.message for issue in self.issues)
        return [*messages, *self.figure_problems]


def hold(
    report: voltages_report_pb2.VoltagesReport,
    taken: listing.Taken,
    figures: Mapping[str, listing.TransientFigure],
) -> Held:
    """`report` as its target holds it before the test judges it, in a copy:
    by what it takes of Ledare's estimates, `taken`, then by its own figures
    for its devices' transients on the report's PDK, `figures`, then by its
    statements of its forward-biased junctions. `report` keeps what the
    action measured, each finding's figure, ratio and `over` among it, so
    that holding it again, by the same or by another listing, gives the
    same answer as the first time, and no reader copies it to compare two
    listings.

    The crate `voltages_reading` holds it (voltages_reading.rs), through its
    binding, which this module gives until the tests' program is Rust
    (proposals/layout_in_rust.md, step 16i-15): what is wrong comes back,
    and the copy's marks, which `_held` makes. An item whose estimate the
    target declines is unchecked, with its reason; one whose estimate's
    figure it gives its own figure for is held to that figure, as the action
    held it to the estimate's, by its value beyond its tolerance
    (`beyond_v`); and a decline or an override is refused where the check
    held nothing to the estimate, where it gives the estimate's own figure,
    or a figure that held no item. Each finding over its figure over a
    period that the target's own figure for its class's transients may hold
    (`holds_transients`), but one that the block's own figure in place of
    Ledare's estimate holds (`given_figure`), is marked with it, and meets
    it where its value beyond its tolerance is at most `peak` times its DC
    figure and its time past that figure at most `duty` of a period, which
    then no longer puts it over; a figure is refused where it holds nothing,
    or where none that it holds meets it. Then each finding of a stated
    junction over its figure is the block's, and each stated junction that
    no finding puts over its figure is stale (`stale_forward_bias`)."""
    held = voltages_report_pb2.VoltagesReport()
    held.CopyFrom(report)
    issues, figure_problems, events, refused = _voltages_reading.hold(
        listing.known_fields(report),
        (
            [(_code(name), _code(why)) for name, why in taken.declined.items()],
            [(_code(name), _code(why)) for name, why in taken.overridden.items()],
            [
                (
                    _code(name),
                    [
                        (_code(f), listing.a_float(value, "a figure"))
                        for f, value in given.items()
                    ],
                )
                for name, given in taken.figures.items()
            ],
        ),
        [
            (
                _code(device_class),
                listing.a_float(figure.peak, "a figure's peak"),
                listing.a_float(figure.duty, "a figure's duty"),
                _code(figure.why),
            )
            for device_class, figure in figures.items()
        ],
    )
    _held(held, events)
    if refused is not None:
        raise KeyError(refused)
    return Held(
        held,
        tuple(EstimateIssue(*issue) for issue in issues),
        tuple(figure_problems),
    )


def _code(text: str) -> bytes:
    """`text`'s code points, as the binding takes a str."""
    return text.encode("utf-8", "surrogatepass")


def _held(report: voltages_report_pb2.VoltagesReport, events: Sequence[tuple]) -> None:
    """Makes the crate's marks of `hold`'s copy on `report`, one at a time,
    in the order that the Python made them, as it made them: by what the
    target takes of Ledare's estimates, an item declined, unchecked with its
    reason, or held again to the block's own figure; by its own figures for
    its devices' transients, an item marked with its class's figure and no
    longer over where it meets it; and by its statements of its
    forward-biased junctions, an item that it states no longer over, and a
    statement that no item puts over its figure stale."""
    for event in events:
        kind = event[0]
        if kind == "declined":
            _, field, at, why = event
            finding = getattr(report, field)[at]
            finding.unchecked = why
            finding.limit_v = finding.ratio = 0.0
            finding.over = False
        elif kind == "held":
            _, field, at, limit, ratio, over = event
            finding = getattr(report, field)[at]
            finding.limit_v, finding.ratio, finding.over = limit, ratio, over
        elif kind == "transient":
            _, at, peak, duty, why, met = event
            finding = report.transients[at]
            finding.transient_figure.CopyFrom(
                voltages_report_pb2.OwnTransientFigure(
                    peak=peak, duty=duty, why=why, met=met
                )
            )
            if met:
                finding.over = False
        elif kind == "stale_cleared":
            del report.stale_forward_bias[:]
        elif kind == "stated":
            _, field, at, why = event
            finding = getattr(report, field)[at]
            finding.over = False
            finding.stated = why
        else:
            _, item, why = event
            report.stale_forward_bias.add(item=item, why=why)


def _raise(refused: tuple[str, str]) -> NoReturn:
    """Raises what the crate says the Python raised: its class, by name,
    and its words or, of a KeyError, its key."""
    kind, said = refused
    raise {
        "KeyError": KeyError,
        "ValueError": ValueError,
        "OverflowError": OverflowError,
        "ZeroDivisionError": ZeroDivisionError,
    }[kind](said)


def _entries(
    known: Mapping[str, listing.Entry],
) -> list[tuple[bytes, bytes, float | None]]:
    """The target's entries, as the binding takes them."""
    return [
        (_code(name), _code(entry.why), listing.a_pin(entry.at_most))
        for name, entry in known.items()
    ]


def _taking(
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
            (_code(name), [(_code(f), value) for f, value in given.items()])
            for name, given in taken.figures.items()
        ],
    )


def _marked(report: voltages_report_pb2.VoltagesReport, marks: Sequence[tuple]) -> None:
    """Makes the crate's marks of `judge` and `known_issues` on `report`,
    one at a time, in the order that the Python made them, as it made them:
    the opt-out's reason; what an earlier judging marked, cleared; a stale
    statement's entry; and each finding of an item that an entry names."""
    for mark in marks:
        kind = mark[0]
        if kind == "unchecked":
            report.unchecked = mark[1]
        elif kind == "cleared":
            for finding in [*report.supplies, *report.terminals, *report.transients]:
                finding.ClearField("known")
                finding.ClearField("at_most")
                finding.ClearField("known_by")
            for statement in report.stale_forward_bias:
                statement.ClearField("known")
        elif kind == "stale_known":
            _, at, why = mark
            report.stale_forward_bias[at].known = why
        else:
            _, field, at, why, at_most, by = mark
            marked = getattr(report, field)[at]
            marked.known = why
            marked.at_most = at_most
            marked.known_by = by


def percent(fraction: float) -> str:
    """A fraction of a period, for people, to two significant figures:
    "2.7 %", "0.41 %", "29 %"."""
    return _voltages_reading.percent(listing.a_float(fraction, "a fraction"))


def duration(seconds: float) -> str:
    """A time, for people, to three significant figures, in the smallest of
    ps, ns, µs, ms and s in which it reads below 1000 once rounded: "382
    ps", "1 ns", "13.5 ns"."""
    return _voltages_reading.duration(listing.a_float(seconds, "a time"))


def describe(finding: voltages_report_pb2.VoltageFinding) -> str:
    """An item's worst value against its figure, and where, for people, and,
    of one over its figure over a period, how long it stays past it and
    what the target's own figure for its class's transients makes of it."""
    return _voltages_reading.describe(listing.known_fields(finding))


def judged(
    report: voltages_report_pb2.VoltagesReport,
) -> list[voltages_report_pb2.VoltageFinding]:
    """What the test holds to what the target lists, an item by its worst,
    the first of the use's supply, the DC states and the activities, where
    it is over its figure, or as bad."""
    return [
        getattr(report, field)[at]
        for field, at in _voltages_reading.judged(listing.known_fields(report))
    ]


def figure_of(finding: voltages_report_pb2.VoltageFinding) -> str:
    """The key of the figure that holds `finding` within its estimate, as an
    override names it: its class and polarity, "core: pmos", or a passive's
    class, "poly_high"."""
    return _voltages_reading.figure_of(listing.known_fields(finding))


def declined(firmness: str, why: str) -> str:
    """What a finding whose estimate the target declines says of it, in the
    words of how far to trust the estimate, as its report gives them:
    "Ledare's rough estimate declined, as its BUILD.bazel lists: ..."."""
    return _voltages_reading.declined(_code(firmness), _code(why))


def given_figure(
    finding: voltages_report_pb2.VoltageFinding, taken: listing.Taken
) -> float | None:
    """The block's own figure, in volts, that `taken` gives in place of the
    estimate that holds `finding`, by which `hold` holds it again; None
    where it gives none."""
    if not finding.estimate:
        return None
    return taken.figures.get(finding.estimate, {}).get(figure_of(finding))


def cause(finding: voltages_report_pb2.VoltageFinding) -> str:
    """What puts `finding` over its figure, of `CAUSES`, by its quantity,
    and, of a junction's forward bias, its device's polarity (`kind`): a
    PMOS's drain or source above its well, "PMOS forward bias", or an
    NMOS's below its body, "NMOS forward bias". Raises KeyError of the kind
    of a forward bias of a device of neither polarity."""
    what, refused = _voltages_reading.cause(listing.known_fields(finding))
    if refused is not None:
        _raise(refused)
    assert what is not None
    return what


def holds_transients(finding: voltages_report_pb2.VoltageFinding) -> bool:
    """Whether a target's own figure for its class's transients may hold
    `finding`: one over its figure over the activities' periods, whose time
    past it the action measured (`past`, which no finding at a DC state
    has), of a quantity whose figure is a most, any but a junction's forward
    bias, which is another hazard, with its own figure, held as at DC."""
    holds, refused = _voltages_reading.holds_transients(listing.known_fields(finding))
    if refused is not None:
        _raise(refused)
    return holds


def node_entry(listed: str) -> tuple[str, str] | None:
    """The node and the cause that an entry of `known_violations` for the
    check names, "fn: overshoot", or None for an item, "M3: V_GS", "core:
    supply"."""
    return _voltages_reading.node_entry(_code(listed))


def coverage(
    report: voltages_report_pb2.VoltagesReport,
) -> dict[str, list[voltages_report_pb2.VoltageCause]]:
    """The nodes that cover each item, by item, each node's furthest cause,
    by name: of the causes of every finding of the item, at a DC state or
    over a period, whose value is as bad as the item's worst within both's
    tolerances (each bounded as `margin` bounds it, at its analysis's
    reltol), each whose excursion beyond its rail is as far as the
    furthest's, within both's tolerances; none where no such finding has a
    cause. So what the solver's noise puts a little further, a reading or a
    finding, chooses none of them."""
    return {
        item: [getattr(report, field)[at].causes[c] for field, at, c in causes]
        for item, causes in _voltages_reading.coverage(listing.known_fields(report))
    }


def known_problems(
    report: voltages_report_pb2.VoltagesReport,
    known: Mapping[str, listing.Entry],
) -> list[str]:
    """What fails the report by what the target lists, marking its findings
    as `known_issues` does; messages alone for the check's test."""
    return [message for _, message in known_issues(report, known)]


def known_issues(
    report: voltages_report_pb2.VoltagesReport,
    known: Mapping[str, listing.Entry],
) -> list[tuple[str, str]]:
    """What fails `report` by what `known` lists, each item held by its worst
    at a DC state or over a period (`judged`), strict both ways:
    - an item over its figure is accepted by the entry of a node that covers
      it (`coverage`) for the cause that puts it there (`cause`), "fn:
      overshoot", whose `at_most` its ratio is within, or, where no node puts
      it there, by its item's entry; it fails where no such entry is listed,
      or it is beyond the `at_most` of each that is;
    - a node's entry fails where the node covers no item over its figure of
      its cause;
    - an item's entry fails where the item is within its figure, has no
      figure, isn't measured, or has a node, whose entry is then what is
      listed;
    - a junction past its figure on a PDK that marks its diffusion must be
      stated, which no entry waives, and a statement that nothing bears out
      fails unless its item's entry accepts it.
    Each issue retains the item or listed entry that it concerns, so the
    sign-off table can place it on its quantity's row without reading the
    message. Marks every finding of an item that an entry accepts, or that its own
    entry or an entry of a node that covers it names, with that entry, and
    each stale statement that an item's entry accepts, having cleared what
    an earlier judging marked, so that judging `report` again, by the same
    `known` or another, marks what that listing accepts alone."""
    issues, marks, refused = _voltages_reading.known_issues(
        listing.known_fields(report), _entries(known)
    )
    _marked(report, marks)
    if refused is not None:
        _raise(refused)
    return issues


def judge(
    report: voltages_report_pb2.VoltagesReport,
    target: str,
    no_check: str,
    known: Mapping[str, listing.Entry],
) -> list[str]:
    """What fails `report`, which `target`'s action wrote, from the report
    alone: its target's opt-out (`no_check`, why the electromigration
    check's `unchecked` entry, which it follows, says that the check has
    nothing to read), no concern of its own where the block has no device
    (`SUBJECT`), which must else say what the spec declares, failing it
    whatever was measured, and a listed item is stale where the check
    measures nothing (signoff/pool_reading.py's `opt_out_verdict`); what
    kept the check from measuring (`error`); and a shortfall must be what
    `known` lists, the target's entries of `known_violations` for the check
    (`known_problems`). It marks `report` as the target sees it: unchecked
    for the opt-out's reason, and each listed item with its entry."""
    verdict, marks, refused = _voltages_reading.judge(
        listing.known_fields(report), _code(target), _code(no_check), _entries(known)
    )
    _marked(report, marks)
    if refused is not None:
        _raise(refused)
    return verdict


def summary(report: voltages_report_pb2.VoltagesReport) -> str:
    """What `report` says, for people: the use's highest supply against
    each class, each quantity's worst at the DC states and over the
    activities' periods, every item over its figure, by the nodes that cover
    it and where it is worst, worst first, what the check left out, and the
    items that the target's own figures for their classes' transients
    hold."""
    return _voltages_reading.summary(listing.known_fields(report))


# How many of an item's tolerances its `at_most` stands above the ratio that
# it accepts, at least, before it is rounded up to a hundredth: two, as two
# solutions of an analysis, the one that the entry lists and a later one,
# may each sit a tolerance from the exact value, on either side, so that
# what convergence moves a ratio by fails no test, and a change of the block
# or of its bench that moves it further does (decisions/verification.md, "A
# switching block lists each node that its activities kick past a rail,
# ...").
TOLERANCES = 2


def margin(
    finding: voltages_report_pb2.VoltageFinding, supply_v: float, reltol: float
) -> float:
    """How far `finding`'s `at_most` stands above its ratio, at least:
    `TOLERANCES` times its tolerance (signoff/holding.py's `tolerance`) as a
    fraction of its figure, at `reltol`, the analysis's that gave it,
    bounded from the value: reltol × (value + 2 × supply) + 2 vntol, at the
    use's highest supply, `supply_v`, which is the tolerance exactly where
    the node nearer ground stands at the supply, as a PMOS's well at vdd
    under its drain or source kicked above it, and above it where the nodes
    straddle ground, or the one nearer ground is within a supply of it, as a
    node kicked past a rail from one at a rail."""
    value, refused = _voltages_reading.margin(
        listing.known_fields(finding),
        listing.a_float(supply_v, "a supply"),
        listing.a_float(reltol, "a reltol"),
    )
    if refused is not None:
        _raise(refused)
    assert value is not None
    return value


def at_most(ratio: float, margin_of: float) -> float:
    """The `at_most` that accepts `ratio`, a finding's ratio to its figure,
    `margin_of` above it (`margin`), rounded up to a hundredth, as the blocks
    list the nodes that put their items over their figures."""
    value, refused = _voltages_reading.at_most(
        listing.a_float(ratio, "a ratio"), listing.a_float(margin_of, "a margin")
    )
    if refused is not None:
        _raise(refused)
    assert value is not None
    return value


def entry_at_most(report: voltages_report_pb2.VoltagesReport, item: str) -> float:
    """The `at_most` that accepts `item` of `report` wherever it is measured:
    the largest of `at_most` over its findings with a figure and a finite
    ratio, each at its own `margin`, at its analysis's reltol, the
    transient's over a period and the `Op`'s at a DC state or the supply, so
    that an item worst at a DC state, whose activity's period reaches nearly
    as far, stands its transient's margin above that too."""
    value, refused = _voltages_reading.entry_at_most(
        listing.known_fields(report), _code(item)
    )
    if refused is not None:
        _raise(refused)
    assert value is not None
    return value


def cover(
    report: voltages_report_pb2.VoltagesReport,
) -> dict[str, list[str]]:
    """A small set of node entries that covers every item over its figure
    with a finite ratio that a node puts there (`coverage`), but a junction
    that the block must state, each a node and a cause, by node, then
    cause: for each cause apart, chosen deterministically, the node that
    covers the most of its items that none chosen covers yet, the first by
    name of those that cover as many, until each is covered. The test
    accepts any entries that cover them."""
    found, refused = _voltages_reading.cover(listing.known_fields(report))
    if refused is not None:
        _raise(refused)
    return dict(found)


# How far above the measured time past its DC figure a suggested own figure
# for a class's transients stands, as a fraction of a period, before it is
# rounded up to a whole percent: a point, above the 0.45 point by which
# holding the logic blocks' items past their figures by three tolerances in
# place of one moved their times past them, so that what the solver's noise
# moves a time by fails no test, as `TOLERANCES` keeps an `at_most` above a
# ratio (decisions/verification.md, "A block may hold its devices'
# transients to a figure of its own, ...").
DUTY_MARGIN = 0.01


def least_figures(
    report: voltages_report_pb2.VoltagesReport, taken: listing.Taken
) -> dict[str, tuple[float, float, int]]:
    """By device class, the least own figure for its transients that would
    hold every item of the class over its figure over the activities'
    periods that a figure may hold (`holds_transients`) with a finite ratio,
    those that a figure that the target gives meets among them (marked
    `transient_figure`), but those whose figure the target gives its own of
    in place of Ledare's estimate, by `taken` (`given_figure`), which no
    figure for the class's transients holds, as the test's failure suggests
    it, with how many it would hold; of a class alone of which an item that
    it would hold is still over: a peak the largest of their `at_most`s at
    the transient's reltol, each two of its tolerances above its ratio,
    rounded up to a hundredth, and a duty `DUTY_MARGIN` above the longest of
    their times past their figures, rounded up to a whole percent, which may
    be 1 or more, as no figure can be (`to_list` says so); a figure is the
    author's, with why, which may stand above this."""
    found, refused = _voltages_reading.least_figures(
        listing.known_fields(report), _taking(taken)
    )
    if refused is not None:
        _raise(refused)
    return dict(found)


@dataclass(frozen=True)
class Entry:
    """One suggested listing key and the findings it covers. A node's
    entry has its `node` and `cause`; otherwise `key` names the item,
    including an infinite ratio that no listing can accept."""

    key: str
    findings: tuple[voltages_report_pb2.VoltageFinding, ...]
    node: str = ""
    cause: str = ""


def entries(report: voltages_report_pb2.VoltagesReport) -> list[Entry]:
    """The entries needed for the report's shortfalls: a small cover by
    node and cause (`cover`), then individual items that no node covers,
    whose ratio is infinite or that the block must state, and the stale
    statements. The latter still count as shortfalls, even though no
    listing accepts them. A sweep's count uses this selection; `to_list`
    applies the same greedy cover to unaccepted findings alone so it
    neither duplicates nor re-covers items already accepted or
    updatable."""
    found, refused = _voltages_reading.entries(listing.known_fields(report))
    if refused is not None:
        _raise(refused)
    return [
        Entry(
            key, tuple(getattr(report, field)[at] for field, at in findings), node, what
        )
        for key, findings, node, what in found
    ]


def to_list(
    report: voltages_report_pb2.VoltagesReport,
    known: Mapping[str, listing.Entry],
    taken: listing.Taken,
    target: str = "",
) -> str:
    """What the target would list for the check on the report's PDK to
    accept every item over its figure, where `known` doesn't, ready to
    paste into its exceptions file (`known_violation` for `voltages`): new
    node-cause items (`<node>: <cause>`) and individual items that no node
    puts over its figure, each with its `at_most`, inside a `known_violation`
    block (scoped to `target` when given, so pasting into a shared file
    doesn't collide with sibling targets); already-listed items whose
    `at_most` is exceeded, under a separate update header; infinite ratios
    outside any block, as no entry accepts them; and, for each class whose
    items over their figures over the activities' periods a figure of the
    block's own may hold, the least such figure (`least_figures`, by what
    the target takes of Ledare's estimates, `taken`); "" where `known`
    accepts every item. A junction that the block must state is no entry's:
    under a header of its own, its statement (`ForwardBiased`) for the
    schematic's intents, its reason the author's to give; and a stale
    statement, which the test's failure explains, is left out."""
    words, refused = _voltages_reading.to_list(
        listing.known_fields(report), _entries(known), _taking(taken), _code(target)
    )
    if refused is not None:
        _raise(refused)
    assert words is not None
    return words
