"""The electromigration test's verdict on its check's report, from the
report alone (`judge`): its target's opt-out, which must say what the spec
declares (ledare/signoff/pool_reading.py's `opt_out_verdict`), and which
is every check's that reads the check's pool, as each follows it; the
spec's steered states, and a wire or cut over its limit on a net and layer
that the target's `known_violations` doesn't list or bound for the check,
each named as an item there, "vdd: m3" (`item`), and an entry that no
longer falls short or names nothing (`known_problems`, `Known`, `known_wires`, by the
check's key, `CHECK`; ledare/listing.py); the wires in a child's cell
whose child's own target lists them too, marked for a reader
(`mark_inner`); and the report for people (`summary`). Apart from the
action's program, so that an edit of how the test judges reruns no action,
and from what measures, so that the tests of a layout's checks, which share
its program (ledare/signoff/reading.py), load none of it, nor numpy
(decisions/verification.md, "No action's program contains a test's judging
code"); the package's tests measure and judge a check in one process with
testing.py's `check`.

The measured report keeps, for each net carrying at least 1 pA, its worst
cross-section per metal layer, its worst cut per cut layer, and every
wire or cut over its limit. Each names its state or activity, condition,
set of resistances, exit and figure. An over-limit wire or cut fails the
test unless the target's exceptions file lists its net and layer for this
check in a `known_violation`, such as "vdd: m3", with a bound on the worst
ratio it accepts. That holds in a child's cell too; `mark_inner` marks
what the child's own target lists, without excusing it from the parent's
verdict.

A target whose block has no spec, or whose spec declares no DC state and
no activity, must name `electromigration` in an `unchecked` entry of its
exceptions file, with why, which is the opt-out of every check that reads
the pool too. No other target may opt out (`opt_out_verdict`); the test
marks an accepted opt-out as unchecked. A PDK without limits is an error
of the measurement (check.rs's `measure_layout`), not an opt-out.

The verdict and its words are the crate `electromigration_reading`'s
(electromigration_reading.rs), through its binding,
`ledare.signoff.electromigration._electromigration_reading`, which this
module gives until the tests' program is Rust
(proposals/layout_in_rust.md, step 16i-15): a message goes to it as the
bytes of its known fields (`listing.known_fields`), a str as its code
points, of exact types, and the marks come back in the Python's order,
which this module makes on the caller's message one at a time, as the
Python's verdict made them, so that a str that the message refuses leaves
it as the Python's did. What the target lists is read here, and so are
the report's columns and a wire's judged figures, which the crate gives
its Rust callers too (`columns`, `judged_of`, `item`)."""

from __future__ import annotations

from collections.abc import Mapping, Sequence
from dataclasses import dataclass
from typing import Any

from ledare import listing
from ledare.signoff import pool_reading
from ledare.signoff.electromigration import (
    _electromigration_reading,
    electromigration_report_pb2,
)

# The key that names the check in `known_violation` and `unchecked`
# (ledare/listing.bzl, `CHECKS`).
CHECK = "electromigration"

# What the check reads at the DC states and the activities that the spec
# declares, as its opt-out's problem says.
READS = "its wires' and cuts' currents"

_Report = electromigration_report_pb2.ElectromigrationReport
_Wire = electromigration_report_pb2.WireCurrent


@dataclass(frozen=True)
class Known:
    """A net's layer whose wires the block knows to fall short, an entry of
    `known_violation` for the check in its exceptions file: the worst of its
    limit that it accepts, and why."""

    at_most: float
    why: str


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


def _report(report: _Report) -> bytes:
    """`report` as the binding takes it: a TypeError of another message."""
    _exactly(report, _Report, "the report")
    return listing.known_fields(report)


def _key(key: tuple[str, str]) -> tuple[bytes, bytes]:
    """A known layer's key, a net and a layer, as the binding takes it: a
    TypeError of one that isn't a tuple of two strs."""
    _exactly(key, tuple, "a known layer's key")
    if len(key) != 2:
        raise TypeError("a known layer's key is a net and a layer")
    net, layer = key
    return _code(net), _code(layer)


def _wires(
    known: Mapping[tuple[str, str], Known],
) -> list[tuple[tuple[bytes, bytes], float, bytes]]:
    """The target's entries by net and layer, as the binding takes them: a
    TypeError of a mapping that isn't a dict, of a key that isn't a tuple
    of two strs, of an entry that isn't a `Known`, or of its `at_most` that
    isn't a float (`listing.a_float`)."""
    _exactly(known, dict, "what is known")
    found = []
    for key, entry in known.items():
        wire = _key(key)
        _exactly(entry, Known, "a known layer")
        found.append(
            (
                wire,
                listing.a_float(entry.at_most, "a known layer's at_most"),
                _code(entry.why),
            )
        )
    return found


def _children(
    children: Mapping[str, Mapping[tuple[str, str], Known]] | None,
) -> list[tuple[bytes, list[tuple[bytes, bytes]]]]:
    """What each child's own target lists, as the binding takes it, the
    keys alone, which are all that `mark_inner` reads of it: None as none;
    a TypeError of a mapping that isn't a dict, at either level, or of a
    key that `_key` refuses."""
    if children is None:
        return []
    _exactly(children, dict, "what the children list")
    found = []
    for target, wires in children.items():
        _exactly(wires, dict, "what a child lists")
        found.append((_code(target), [_key(key) for key in wires]))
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


def _held(wire: _Wire, figure: float, ratio: float, judged_ratio: float | None) -> None:
    """Holds `wire` to `figure`, a block's own in place of an estimate's,
    at the crate's ratios: its own figures, and the judged where the
    report gives them apart."""
    wire.limit_ma = figure
    wire.ratio = ratio
    if judged_ratio is not None:
        wire.judged_limit_ma = figure
        wire.judged_ratio = judged_ratio


def _mark(report: _Report, events: Sequence[tuple[Any, ...]]) -> None:
    """Makes the crate's marks on `report`, one at a time, in the order that
    the Python made them."""
    for event in events:
        kind = event[0]
        if kind == "unchecked":
            report.unchecked = event[1]
            continue
        measured = report.nets[event[1]].layers[event[2]]
        if kind == "declined":
            measured.declined = event[3]
            for wire in (measured.worst, *measured.over):
                wire.limit_ma = wire.ratio = 0.0
                if wire.HasField("judged_value_ma"):
                    wire.judged_limit_ma = wire.judged_ratio = 0.0
            del measured.over[:]
        elif kind == "held":
            _, _, _, figure, wires, worst = event
            copies = []
            for source, ratio, judged_ratio in wires:
                copy = _Wire()
                copy.CopyFrom(
                    measured.worst if source is None else measured.over[source]
                )
                _held(copy, figure, ratio, judged_ratio)
                copies.append(copy)
            _held(measured.worst, figure, worst[1], worst[2])
            del measured.over[:]
            measured.over.extend(copies)
        elif kind == "limited":
            measured.worst.limit_ma = event[3]
        elif kind == "known":
            measured.known = event[3]
            measured.at_most = event[4]
        else:
            wire = measured.over[event[3]]
            wire.inner = wire.child


def _stopped(refused: str | None) -> None:
    """Raises why the crate's verdict stopped, after its marks: the
    ZeroDivisionError of a division by zero, as the Python's raised it. A
    mark of a lone surrogate's code points, the last, the message refused
    as `_mark` made it, so that it stops nothing here."""
    if refused == "ZeroDivisionError":
        raise ZeroDivisionError(_electromigration_reading.DIVISION_BY_ZERO)
    assert refused is None, "a mark that the message refused, before this"


def columns(report: _Report) -> set[str]:
    """The estimates of `report` that give a whole column of limits above
    the PDK's hottest ("125 °C"), which the pool's planning reads, so that
    a block's decline or its own figure of one reaches the action, not
    only the test."""
    return {found.estimate for found in report.estimated if ": " not in found.figure}


def judged_of(wire: _Wire) -> tuple[float, float, float]:
    """The figures that a wire's verdicts read, its value, its limit and its
    ratio: those that the check judged, which the report gives apart where
    the wire names a place, a state or a set among tied ones
    (`judged_value_ma`; measuring.rs's `judge`), else the wire's own."""
    if wire.HasField("judged_value_ma"):
        return wire.judged_value_ma, wire.judged_limit_ma, wire.judged_ratio
    return wire.value_ma, wire.limit_ma, wire.ratio


def as_taken(report: _Report, taken: listing.Taken) -> list[str]:
    """`report` as the target takes Ledare's estimates of the limits that held
    its layers (`ElectromigrationReport.estimated`), `taken`, and what is
    wrong with what it takes. A layer whose estimate the target declines is
    unchecked, with its reason, its limit none; one whose estimate's figure
    it gives its own figure for, as a licon's, is held to that figure by
    its worst value, as the action held it to the estimate's. A column above
    the PDK's hottest, which the pool's planning reads, the action held
    already at the block's own derating, as its planning took it, and a
    decline of it leaves the use uncovered, so that the check measures
    nothing and its error fails the test. A decline or an override is
    refused where the check held nothing to the estimate, or where it gives
    the estimate's own figure, as where the check measured nothing: a block
    without a spec, one that declares no DC state and no activity, or a use
    that no limits cover, as one whose block declines the column above the
    PDK's hottest. A ZeroDivisionError where a figure of 0 holds a wire,
    after the marks before it, as the Python's division raised it."""
    problems, events, refused = _electromigration_reading.as_taken(
        _report(report), _taken(taken)
    )
    _mark(report, events)
    _stopped(refused)
    return problems


def item(net: str, layer: str) -> str:
    """How `known_violations` names a net's layer, as a failure of the
    check names it, so that an author copies it: "vdd: m3"."""
    return f"{net}: {layer}"


def wires_of(entries: Mapping[str, listing.Entry]) -> dict[tuple[str, str], Known]:
    """The check's entries, by item, by net and layer: a ValueError of one
    that isn't a net and a layer with the worst ratio to its limit that it
    accepts."""
    _exactly(entries, dict, "the check's entries")
    given = []
    pins = []
    for listed, entry in entries.items():
        _exactly(entry, listing.Entry, "an entry")
        pin = entry.at_most
        # A pin of another type crosses as any, so that every entry's form
        # is read first, as base read it, then refused as no float
        # (`listing.a_pin`).
        typed = pin is None or type(pin) is float
        given.append((_code(listed), _code(entry.why), pin if typed else 0.0, typed))
        pins.append(pin)
    found, refused, untyped = _electromigration_reading.wires_of(given)
    if refused is not None:
        raise ValueError(refused)
    if untyped is not None:
        listing.a_pin(pins[untyped])
    assert found is not None, "the entries, where none is refused"
    return {key: Known(at_most, why) for key, at_most, why in found}


def known_wires(listed: Sequence[str]) -> dict[tuple[str, str], Known]:
    """`--listed` arguments, the target's entries for the check, by net and
    layer."""
    entries, _ = pool_reading.read(listed, CHECK)
    return wires_of(entries)


def known_children(
    listed: Sequence[str],
) -> dict[str, dict[tuple[str, str], Known]]:
    """What each child's own target lists for the check, from `--listed-child`
    arguments, by the child's target, then the net as the child names it and
    the layer."""
    listed_entries, _ = listing.listed_children(listed, (CHECK,))
    return {
        target: wires
        for target, checks in listed_entries.items()
        if (wires := wires_of(checks[CHECK]))
    }


def mark_inner(
    report: _Report,
    children: Mapping[str, Mapping[tuple[str, str], Known]],
) -> None:
    """Marks, for a reader, each wire and cut over its limit in `report`
    whose child (`WireCurrent.child`, `mark_children`) lists, in what its
    own target lists, `children` by its target, the net as the child names
    it (`instance_net`) and the layer too (`WireCurrent.inner`). It is
    information only: the shortfall counts against the parent all the
    same, which lists it in its own `known_violations`, as the parent's
    test has no figure of the child's own to compare its own with
    (decisions/verification.md, "A block of blocks is measured flat,
    ...")."""
    if children is None:
        # As base's `children.get` raised it, at a wire over its limit.
        _exactly(report, _Report, "the report")
        if any(measured.over for net in report.nets for measured in net.layers):
            raise AttributeError("'NoneType' object has no attribute 'get'")
        return
    _mark(
        report,
        _electromigration_reading.mark_inner(_report(report), _children(children)),
    )


def known_problems(
    report: _Report, known: Mapping[tuple[str, str], Known]
) -> list[str]:
    """What fails `report` by what `known` lists: a wire over its limit on
    a net and layer that it doesn't list, or more over it than the entry
    accepts; and an entry of a net and layer that no longer falls short, or
    that the report doesn't have, or that no source limits. A shortfall in
    a child's cell counts as any other, whether or not the child's own
    target lists it too (`mark_inner`). Marks each listed layer in `report`
    with its entry."""
    problems, events, refused = _electromigration_reading.known_problems(
        _report(report), _wires(known)
    )
    _mark(report, events)
    _stopped(refused)
    return problems


def _describe(wire: _Wire, layer: str) -> str:
    """A wire's current, for people."""
    _exactly(wire, _Wire, "the wire")
    return _electromigration_reading.describe(listing.known_fields(wire), _code(layer))


def summary(report: _Report) -> str:
    """What `report` says, for people."""
    return _electromigration_reading.summary(_report(report))


def judge(
    report: _Report,
    target: str,
    no_check: str,
    known: Mapping[tuple[str, str], Known],
    children: Mapping[str, Mapping[tuple[str, str], Known]] | None = None,
) -> list[str]:
    """What fails `report`, which `target`'s check action wrote, from the
    report alone: its target's opt-out (`no_check`, why its `unchecked`
    names the check) must say what the spec declares, failing it whatever
    was measured, and a listed layer is stale where the check measures
    nothing (`pool_reading.opt_out_verdict`); unless the target opts out,
    the spec of a block with a differential pair at its inputs must say
    which of its hooks hold each input above the other, or why its use
    doesn't (`steering`), failing it whatever was measured; what kept the
    check from measuring, and current with no way out (`error`); and a
    shortfall must be what `known` lists, the target's entries of
    `known_violations` for the check, in a child's cell too, which it marks
    where the child's own target lists it (`children`, by the child's
    target; `mark_inner`). It marks `report` as the target sees it:
    unchecked for the opt-out's reason, and each listed layer with its
    entry."""
    problems, events, refused = _electromigration_reading.judge(
        _report(report),
        _code(target),
        _code(no_check),
        _wires(known),
        _children(children),
    )
    _mark(report, events)
    _stopped(refused)
    return problems
