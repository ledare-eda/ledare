"""The poly checks' tests' verdict on their reports, from a report alone
(`judge`): its target's opt-out, the electromigration check's, which it
follows, which must say what the spec declares where the block has what the
check holds (signoff/pool_reading.py's `opt_out_verdict`, as the other
checks that read the electromigration check's pool hold it); what kept the
check from measuring (`error`); what the target takes of Ledare's estimates
of the figures, a decline, whose nets nothing then judges, or its own
figure, which holds each net in the estimate's place (`as_taken`); and a net
whose poly is over its figure that the target's `known_violations` doesn't
list for the check, or more over it than the entry accepts, and an entry
that no longer falls short or names no net that the check measures
(`known_problems`), each item a net, "vdd" or "X1/mid"; and the report for
people (`summary`). It judges both hazards alike, `poly_currents` and the
guideline beside it, `narrow_poly`, each by its own key, whose report its
own action writes. Apart from the actions' programs, poly_currents_main.py
and signoff/narrow_poly_main.py, so that an edit of how the tests judge
reruns no action (decisions/verification.md, "No action's program contains a
test's judging code").

The verdict and its words are the crate `poly_currents_reading`'s
(poly_currents_reading.rs), through its binding,
`ledare.signoff.poly_currents._poly_currents_reading`, which this module
gives until the tests' program is Rust (proposals/layout_in_rust.md, step
16i-15): a message goes to it as the bytes of its known fields
(`listing.known_fields`), a str as its code points, of exact types, and the
marks come back in the Python's order, which this module makes on the
caller's message one at a time, as the Python's verdict made them, so that
a str that the message refuses leaves it as the Python's did; what the
Python raised of its figures and keys is raised here after them. A run's
judged figures are read here too, as the crate gives its Rust callers
(`judged_of`)."""

from __future__ import annotations

from collections.abc import Mapping, Sequence
from typing import Any

from ledare import listing
from ledare.signoff.poly_currents import (
    _poly_currents_reading,
    poly_currents_report_pb2,
)

# The keys that name the checks in `known_violations` and `unchecked`
# (ledare/listing.bzl, `CHECKS`), the hazards' fields of `Signoff`: the
# current per um of a run of poly's width, and the guideline beside it,
# the width of a run whose DC drop is critical, which the same code holds
# in an action and a test of their own.
CHECK = "poly_currents"
NARROW = "narrow_poly"

# Each check, for people, as its test and its failures name it.
NAMES = {CHECK: "poly current", NARROW: "narrow poly"}

# What the check reads at the DC states that the spec declares, as its
# opt-out's problem says.
READS = "its poly's currents"

# What the check holds, as its failures name it: a cell without it has
# nothing at risk, and its test needs no opt-out
# (signoff/pool_reading.py's `opt_out_problem`).
SUBJECT = "poly"

# The field of `narrow_poly`'s answer that its drop figure is, as an
# estimate's fill names it (`EstimatedFigure.field`).
DROP_FIELD = "drop"

_Report = poly_currents_report_pb2.PolyCurrentsReport
_Net = poly_currents_report_pb2.PolyNet
_Run = poly_currents_report_pb2.PolyRun

_RAISED: dict[str, type[Exception]] = {
    "ZeroDivisionError": ZeroDivisionError,
    "IndexError": IndexError,
    "KeyError": KeyError,
}


def _exactly(value: object, kind: type, what: str) -> None:
    """A TypeError of `value`, `what`, unless it is exactly of `kind`: a
    message of another type would cross as its bytes, read as the other's,
    and a subclass's hooks would run."""
    if type(value) is not kind:
        raise TypeError(f"{what} is a {kind.__name__}, not {listing.type_name(value)}")


def _code(text: str, what: str = "a str") -> bytes:
    """`text`'s code points, as the binding takes a str: a TypeError of
    another type, a str's subclass among them."""
    _exactly(text, str, what)
    return text.encode("utf-8", "surrogatepass")


def _message(message: Any, kind: type, what: str) -> bytes:
    """`message` as the binding takes it: a TypeError of another message."""
    _exactly(message, kind, what)
    return listing.known_fields(message)


def _entries(
    known: Mapping[str, listing.Entry],
) -> list[tuple[bytes, bytes, float | None, bool]]:
    """The target's entries, as the binding takes them: a TypeError of a
    mapping that isn't a dict, or of an entry that isn't a `listing.Entry`.
    An `at_most` that isn't a float or None crosses as none, marked so, for
    the crate to refuse where the Python set it, its why marked and what
    it raised before raised first (`_raise`, `listing.a_pin`)."""
    _exactly(known, dict, "what is known")
    found = []
    for name, entry in known.items():
        _exactly(entry, listing.Entry, "an entry")
        pin = entry.at_most
        typed = pin is None or type(pin) is float
        found.append((_code(name), _code(entry.why), pin if typed else None, typed))
    return found


def _taken(taken: listing.Taken) -> tuple[list, list, list]:
    """What a target takes, as the binding takes it: its declines and
    overrides, each `(name, why)`, and its figures, floats
    (`listing.a_float`). A TypeError of a `Taken` that isn't exactly one, or
    of its dicts that aren't."""
    _exactly(taken, listing.Taken, "what is taken")
    for held in (taken.declined, taken.overridden, taken.figures):
        _exactly(held, dict, "what is taken of the estimates")
    for given in taken.figures.values():
        _exactly(given, dict, "an estimate's figures")
    return (
        [(_code(name), _code(why)) for name, why in taken.declined.items()],
        [(_code(name), _code(why)) for name, why in taken.overridden.items()],
        [
            (
                _code(estimate),
                [
                    (_code(figure), listing.a_float(value, "a figure"))
                    for figure, value in given.items()
                ],
            )
            for estimate, given in taken.figures.items()
        ],
    )


def _raise(
    refused: tuple[str, str, str | None] | None,
    known: Mapping[str, listing.Entry] | None = None,
) -> None:
    """Raises what the Python raised, by its class and words, a KeyError of
    its key, where it did; or, of the entry of `known` whose pin isn't a
    float, which the crate refused where the Python set it, the TypeError of
    no float (`listing.a_pin`)."""
    if refused is None:
        return
    kind, words, key = refused
    # A mark of a lone surrogate's code points, the last, the message
    # refused as `_mark` made it, so that it raises nothing here.
    assert kind != "unencodable", "a mark that the message refused, before this"
    if kind == "KeyError":
        raise KeyError(key)
    if kind == "pin":
        assert known is not None and key is not None, "the entries, of a pin"
        listing.a_pin(known[key].at_most)
        raise AssertionError("an entry's pin that isn't a float")
    raise _RAISED[kind](words)


def _mark(report: _Report, events: Sequence[tuple[Any, ...]]) -> None:
    """Makes the crate's marks on `report`, one at a time, in the order that
    the Python made them."""
    for event in events:
        kind = event[0]
        if kind == "unchecked":
            report.unchecked = event[1]
        elif kind == "dropped":
            del report.nets[:]
        elif kind == "drop_limit":
            report.drop_limit_mv = event[1]
        elif kind == "limit":
            report.nets[event[1]].limit = event[2]
        elif kind == "run":
            _, n, r, ratio, critical, over = event
            run = report.nets[n].runs[r]
            run.ratio = ratio
            if critical is not None:
                run.critical = critical
            run.over = over
        elif kind == "ordered":
            _, n, order, ratio, over = event
            net = report.nets[n]
            copies = [_Run() for _ in order]
            for copy, k in zip(copies, order, strict=True):
                copy.CopyFrom(net.runs[k])
            del net.runs[:]
            net.runs.extend(copies)
            net.ratio = ratio
            net.over = over
        else:
            _, n, why, at_most = event
            net = report.nets[n]
            net.known = why
            if at_most is not None:
                net.at_most = at_most


def _said(found: tuple[str | None, tuple[str, str, str | None] | None]) -> str:
    """The binding's words, or what the Python raised."""
    words, refused = found
    _raise(refused)
    assert words is not None, "words, where nothing is raised"
    return words


def describe_run(run: _Run) -> str:
    """A run of poly's worst cross-section, and where, and its worst drop,
    for people."""
    return _poly_currents_reading.describe_run(_message(run, _Run, "the run"))


def describe(net: _Net, check: str) -> str:
    """A net's worst run against its figure, for people."""
    return _said(
        _poly_currents_reading.describe(_message(net, _Net, "the net"), _code(check))
    )


def judged_of(run: poly_currents_report_pb2.PolyRun) -> tuple[float, float]:
    """The figures that a run's verdicts read, its current per um and its
    drop: those that the check judged, which the report gives apart where
    the run names a cross-section or a state among tied ones
    (`judged_ma_per_um`; poly.py's `Run.judged`), else its own."""
    return (
        run.judged_ma_per_um if run.HasField("judged_ma_per_um") else run.ma_per_um,
        run.judged_drop_mv if run.HasField("judged_drop_mv") else run.drop_mv,
    )


def _rated(report: _Report, check: str, limit: float, drop_mv: float) -> None:
    """Holds each net of `report` to `limit`, the figure that the target
    takes in the estimate's place, and `narrow_poly`'s to `drop_mv` too,
    as the action held them (poly_currents.py's `held`): each run's ratio,
    whether its drop is critical and whether it is over, the worst first."""
    _exactly(check, str, "a check")
    events, refused = _poly_currents_reading.rated(
        _message(report, _Report, "the report"),
        check == NARROW,
        listing.a_float(limit, "a limit"),
        listing.a_float(drop_mv, "a drop"),
    )
    _mark(report, events)
    _raise(refused)


def as_taken(report: _Report, taken: listing.Taken, check: str = CHECK) -> list[str]:
    """`report`, of `check`, as the target takes Ledare's estimates of its
    figures, `taken`, and what is wrong with what it takes: where it
    declines one, its nets are dropped, as nothing judges them; where it
    gives its own figure, the hazard's in the estimate's unit (a current per
    um, a multiple of the poly layer's least width) or `narrow_poly`'s drop
    in mV, each net is held to it, as the action held it to the estimate's;
    and a decline or an override is refused where the check held nothing to
    the estimate, where it gives the estimate's own figure, or where the
    report has no such estimate. A ZeroDivisionError of a run of no width,
    and a KeyError of a check of no name, as the Python raised them, after
    the marks before them."""
    problems, events, refused = _poly_currents_reading.as_taken(
        _message(report, _Report, "the report"), _taken(taken), _code(check)
    )
    _mark(report, events)
    _raise(refused)
    return problems


def known_problems(
    report: _Report, known: Mapping[str, listing.Entry], check: str = CHECK
) -> list[str]:
    """What fails `report`, of `check` (`CHECK` or `NARROW`), by what
    `known` lists, by item: a net over its figure that it doesn't list, or
    more over it than the entry accepts; and an entry of a net that is
    within its figure, or that the report doesn't have. Marks each listed
    net in `report` with its entry."""
    problems, events, refused = _poly_currents_reading.known_problems(
        _message(report, _Report, "the report"), _entries(known), _code(check)
    )
    _mark(report, events)
    _raise(refused, known)
    return problems


def judge(
    report: _Report,
    target: str,
    no_check: str,
    known: Mapping[str, listing.Entry],
    check: str = CHECK,
    taken: listing.Taken | None = None,
) -> list[str]:
    """What fails `report`, which `target`'s action of `check` (`CHECK` or
    `NARROW`) wrote, from the report alone: its target's opt-out
    (`no_check`, why the electromigration check's `unchecked` entry, which
    it follows, says that the check has nothing to read), no concern of its
    own where the cell has no poly (`SUBJECT`), which must else say what the
    spec declares, failing it whatever was measured, and a listed net is
    stale where the check measures nothing (`pool_reading.opt_out_verdict`);
    what kept the check from measuring (`error`); what the target takes of
    Ledare's estimate of the figure (`as_taken`), where nothing rests on it
    without poly; and a shortfall must be what `known` lists, the target's
    entries of `known_violations` for the check (`known_problems`). It marks
    `report` as the target sees it: unchecked for the opt-out's reason, and
    each listed net with its entry."""
    if taken is None:
        taken = listing.Taken({}, {}, {})
    problems, events, refused = _poly_currents_reading.judge(
        _message(report, _Report, "the report"),
        _code(target),
        _code(no_check),
        _entries(known),
        _code(check),
        _taken(taken),
    )
    _mark(report, events)
    _raise(refused, known)
    return problems


def summary(report: _Report, check: str = CHECK) -> str:
    """What `report`, of `check`, says, for people: each net's worst run of
    poly at the DC states against its figure, a guideline's where the PDK
    states it so, every run over it, and why no activity is read."""
    return _said(
        _poly_currents_reading.summary(
            _message(report, _Report, "the report"), _code(check)
        )
    )
