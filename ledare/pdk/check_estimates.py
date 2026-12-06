# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Ledare's estimates of a check's figures (`PdkEstimate.signoff` in
estimates.proto), which fill a PDK's answers where it leaves a figure out
(decisions/pdks_and_tools.md, "Estimates"): `filled` gives the answers with
each such figure filled from the estimates that a check's program loaded
(`load`), and says whose each filled figure is (`Fill`), which the check's
report keeps in words beside its figures' sources (`EstimatedFigure`,
estimated_figure.proto), so that its readers import nothing of
estimates.proto.

A figure is left out, so that an estimate may fill it, where the PDK
answers its hazard `unchecked`, the whole hazard, or where it answers the
hazard by its figures (`limits`) and the figure's own answer is
`unchecked`, as each of the voltage figures' may be
(`gate_body { unchecked { ... } }`), or a figure of the PDK's sign-off file
beside its hazards is, as `matching.sizes`, or where an earlier estimate
that filled the whole answer left a figure `unchecked`, as one that takes
another PDK's rule whole may leave a figure that the rule names none of
to an estimate of its own. A repeated field merges by its key, a device
class or a layer. Of the electromigration limits, a column
above the PDK's hottest, which gives every wire and cut that the hottest
gives, and the figures of a layer that the PDK names `unlimited`, which it
then limits in every column (`_fill_electromigration`). Anything else that
an estimate gives, a figure that the PDK gives above all, is an error: the
PDK's own figure always wins. No estimate fills a figure by which drawing
reads, the tap distance's or the matched cuts', so that no layout depends
on one.

A program that loads a sign-off file fills its catalogue (`signoff.load`)
from its estimates read as `PdkEstimate`s; one that doesn't, as the voltage
check, fills the descriptor's answers (`DescriptorSignoff`) from them read
as `EstimatePart`s (estimate_part.proto), whose `signoff` is that message,
so that it imports nothing of signoff.proto. The cap that a test's supplies
take (`Conditions.resolve`) and the rows read the descriptor alone, never
what this fills.
"""

from __future__ import annotations

from collections.abc import Collection, Mapping, Sequence
from dataclasses import dataclass
from typing import Any, Generic, TypeVar

from google.protobuf.descriptor import FieldDescriptor
from google.protobuf.message import Message

from ledare.pdk import estimated_figure_pb2, estimates, list_pb2
from ledare.pdk import pdk as pdk_lib
from ledare.quantity import quantity

_Answers = TypeVar("_Answers", bound=Message)
_Estimate = TypeVar("_Estimate", bound=Message)

# The `HazardAnswers` catalogue hazards whose estimates the combined `signoff`
# action fills (`ANSWERS["signoff"]` in answers.bzl).
SIGNOFF_ANSWERS = (
    "contact_coverage",
    "mos_capacitor_area",
    "redundant_cuts",
    "speed_critical_fanout",
    "tap_contacts",
    "well_bias",
)

# The hazards by whose figures the rows draw (`Tech.tap_distance`,
# `Tech.matched_enclosure`), which no estimate fills.
DRAWN = ("tap_distance", "matched_cuts")

# The oneofs of an answer and of a figure, whose `unchecked` an estimate
# may fill.
_ONEOFS = ("answer", "figure")

# The hazard whose limits an estimate fills by columns and layers, as
# `_fill_electromigration` does, not by the keys of its repeated fields.
ELECTROMIGRATION = "electromigration"


class FillError(ValueError):
    """An estimate that fills what the PDK gives, or what drawing reads."""


@dataclass(frozen=True)
class Fill:
    """A figure that an estimate filled: the field of the catalogue whose
    answer it is (`hazard`), the figure by its key in that field's message,
    "core: pmos", or "" where it is the whole answer, and the figure's
    field, "gate_body", "sizes", or "" likewise; and the estimate, of a
    fill that `filled` made, or the fill's record as an answers file keeps
    it (`recorded`, ledare/pdk/answers.py), of one read from a file, which
    holds the estimate's words alone (`Fill.of`). Two fills made in one
    process are the same by their estimates; one read from a file is the
    same as another read so by its words, never as one made, whose words
    are the same but whose estimate's figures it doesn't hold."""

    hazard: str
    figure: str
    field: str
    estimate: Message | None
    recorded: estimated_figure_pb2.EstimatedFigure | None = None

    @classmethod
    def of(cls, record: estimated_figure_pb2.EstimatedFigure) -> Fill:
        """The fill that `record`, as an answers file keeps it, says."""
        return cls(record.hazard, record.figure, record.field, None, record)

    @property
    def name(self) -> str:
        """The estimate's name, "estimated_well_bias"."""
        if self.estimate is None:
            assert self.recorded is not None
            return self.recorded.estimate
        return getattr(self.estimate, "name")

    @property
    def place(self) -> tuple[str, ...]:
        """Where the figure is within its hazard's answer, outermost first:
        ("core", "pmos", "gate_body"), ("sizes",), or () for the whole
        answer."""
        return _place(self.figure, self.field)

    @property
    def record(self) -> estimated_figure_pb2.EstimatedFigure:
        """The fill in the words that a report keeps, holding nothing yet
        (`held` 0), as an answers file keeps it: of a fill made, its
        estimate's words, put in words only here, once `filled` has held
        every estimate's figures, so that an estimate that it refuses is
        refused for its figures before its words are read."""
        if self.estimate is None:
            assert self.recorded is not None
            return self.recorded
        estimate = self.estimate
        firmness = getattr(estimate, "firmness")
        return estimated_figure_pb2.EstimatedFigure(
            hazard=self.hazard,
            figure=self.figure,
            field=self.field,
            estimate=getattr(estimate, "name"),
            phrase=getattr(estimate, "phrase"),
            firmness=estimates.FIRMNESS[firmness],
            estimated=estimates.ESTIMATED[firmness],
            basis=estimates.BASIS[getattr(estimate, "basis")],
            source=getattr(estimate, "source"),
            missing=getattr(estimate, "missing"),
        )

    def words(self, held: int) -> estimated_figure_pb2.EstimatedFigure:
        """The fill as a report keeps it, with how many items the check held
        to it."""
        found = self.record
        if found is self.recorded:
            copy = estimated_figure_pb2.EstimatedFigure()
            copy.CopyFrom(found)
            found = copy
        found.held = held
        return found


@dataclass(frozen=True)
class Filled(Generic[_Answers]):
    """A PDK's answers with the figures that it leaves out filled from
    Ledare's estimates, and each fill, in the order of the estimates."""

    answers: _Answers
    fills: tuple[Fill, ...]

    def of(self, hazard: str) -> list[Fill]:
        """The fills of `hazard`'s answer."""
        return [fill for fill in self.fills if fill.hazard == hazard]


def load(
    pdk: pdk_lib.Pdk,
    answers: Collection[str] | None,
    message: type[_Estimate],
    *,
    planned_only: bool = False,
    pdk_list: list_pb2.PdkList | None = None,
) -> list[_Estimate]:
    """`pdk`'s sign-off estimates from its `PdkList` whose `answers` hazard is
    in `answers` (or all sign-off estimates when `answers` is `None`),
    restricted to `plans` estimates when `planned_only` is True, each read as
    `message` from its library in runfiles (`estimates.load`)."""
    entries = estimates.list_of(pdk, pdk_list).estimates
    names = sorted(
        entry.name
        for entry in entries
        if entry.fills == list_pb2.ESTIMATE_FILLS_SIGNOFF
        and (answers is None or entry.answers in answers)
        and (not planned_only or entry.plans)
    )
    return estimates.load(pdk, names, message)


def filled(answers: _Answers, estimated: Sequence[Message]) -> Filled[_Answers]:
    """`answers`, a PDK's catalogue (`HazardAnswers`) or its descriptor's answers
    (`DescriptorSignoff`), with each figure that it leaves out that one of
    `estimated` gives filled from it, and the fills.

    Raises FillError where an estimate:
    - gives a figure or a list that `answers` gives, as the PDK's own
      figure always wins;
    - gives a figure by which drawing reads (`DRAWN`);
    - gives a figure that an earlier estimate filled, or one within it, or
      a whole answer within which one filled a figure;
    - gives a key that `answers` lacks, or an answer that it leaves unset;
    - gives nothing, or an answer that is unchecked itself."""
    found = type(answers)()
    found.CopyFrom(answers)
    fills: list[Fill] = []
    limits: list[tuple[Message, Any]] = []
    for estimate in estimated:
        name = getattr(estimate, "name")
        if estimate.WhichOneof("fills") != "signoff":
            raise FillError(f"{name} is no estimate of a check's figures")
        given_fields = getattr(estimate, "signoff").ListFields()
        if not given_fields:
            raise FillError(f"{name} fills nothing: it gives no hazard's answer")
        for field, given in given_fields:
            if field.name in DRAWN:
                raise FillError(
                    f"{name} gives {field.name}, by whose figures the rows draw: no "
                    "estimate fills a figure that drawing reads, so that no layout "
                    "depends on one"
                )
            descriptor = found.DESCRIPTOR
            assert descriptor is not None
            if field.name not in descriptor.fields_by_name:
                raise FillError(f"{name} gives {field.name}, which these answers lack")
            if field.name == ELECTROMIGRATION:
                limits.append((estimate, given))
                continue
            _fill(found, field, given, field.name, (), estimate, fills)
    if limits:
        _fill_electromigration(getattr(found, ELECTROMIGRATION), limits, fills)
    return Filled(found, tuple(fills))


def column_figure(celsius: float) -> str:
    """A column of the electromigration limits as a fill names it, its
    temperature: "125 °C"."""
    return f"{celsius:g} °C"


def _celsius(column: Message) -> float:
    """A column's temperature, in °C."""
    return quantity.value_in(getattr(column, "temperature"), "degC")


def _gives(limit: Message, figure: str) -> bool:
    """Whether `limit`, a layer's limits, gives `figure`, one of `_FIGURES`:
    a current above 0, in the unit of its layer's kind, a current per um of
    a conductor's width or a cut's current, as the file states it."""
    if not limit.HasField(figure):
        return False
    given = getattr(limit, figure)
    return quantity.value_in(given, given.unit) > 0


def _layers(column: Message) -> dict[tuple[str, str], Message]:
    """A column's limits by layer and the conductor below it."""
    return {
        (getattr(limit, "layer"), getattr(limit, "below")): limit
        for limit in getattr(column, "limits")
    }


def _fill_electromigration(
    answer: Message, given: Sequence[tuple[Message, Any]], fills: list[Fill]
) -> None:
    """Fills `answer`, the PDK's electromigration limits, from `given`, each
    estimate with its answer of them, as `filled` does: first each column
    above the PDK's hottest that gives every wire and cut that the hottest
    gives, which it adds, a fill of the whole column ("125 °C"); then each
    figure of a layer that the PDK names `unlimited`, in a column that the
    PDK or an estimate gives ("125 °C: contact"), which the layer must then
    have in every column, as the check reads a layer as limited at every
    temperature or at none, and which the merged answer takes out of
    `unlimited`. A figure of an unlimited layer at a temperature that no
    column has, as where a block declines the estimate of that column,
    holds nothing.

    Raises FillError where an estimate gives anything else: a column at or
    below the PDK's hottest, where it would stand in for the PDK's coolest
    column above a use's temperature, which holds that use more strictly; a
    column above it with some but not every wire and cut of the hottest; a
    figure of a layer that the PDK limits, or that another estimate fills;
    a bidirectional figure of a layer whose figures the PDK gives without
    one, or, of a layer that it leaves unlimited, where it gives none of
    any layer, as sky130A's source, where the check holds each direction to
    the steady limit, which it would loosen; a figure above the same
    layer's in the next cooler column, or none where that one gives one, as
    a limit falls with temperature, and a hotter column holds no wire or
    cut more loosely than a cooler one; a source, a guideline, an unlimited
    layer or a resistance, which are the PDK's; or an unlimited layer's
    figures in some columns but not every one."""
    which = answer.WhichOneof("answer")
    if which != "limits":
        name = getattr(given[0][0], "name")
        raise FillError(
            f"{name} gives the electromigration limits, which the PDK answers by "
            f"{which or 'nothing'}: an estimate fills only what the PDK's limits "
            "leave out"
        )
    rules = getattr(answer, "limits")
    columns = getattr(rules, "columns")
    if not columns:
        raise FillError("the PDK's electromigration limits have no column to fill")
    own = {_celsius(column) for column in columns}
    hottest = max(columns, key=lambda column: _celsius(column))
    required = set(_layers(hottest))
    unlimited = set(getattr(rules, "unlimited"))
    # The layers whose figures of a current that reverses the PDK gives:
    # where it gives none, as SKY130's source, the check holds each
    # direction to the steady limit, which a bidirectional figure would
    # loosen. Of a layer that it limits, its own; of one that it leaves
    # unlimited, whether it gives any.
    reversing = {
        key
        for column in columns
        for key, limit in _layers(column).items()
        if _gives(limit, "bidirectional")
    }
    for estimate, limits in given:
        name = getattr(estimate, "name")
        stray = [f.name for f, _ in limits.ListFields() if f.name != "limits"]
        stray += [f.name for f, _ in limits.limits.ListFields() if f.name != "columns"]
        if limits.WhichOneof("answer") != "limits" or stray:
            raise FillError(
                f"{name} gives the electromigration limits' "
                f"{', '.join(stray) or limits.WhichOneof('answer') or 'nothing'}, which "
                "are the PDK's: an estimate gives columns of limits alone"
            )
        for column in limits.limits.columns:
            for key, limit in _layers(column).items():
                if _gives(limit, "bidirectional") and not (
                    key in reversing if key in required else reversing
                ):
                    raise FillError(
                        f"{name} gives {key[0]} a bidirectional figure at "
                        f"{_celsius(column):g} °C, where the PDK gives none, "
                        "so that the check holds each direction to the steady limit: "
                        "an estimate loosens no figure that Ledare holds"
                    )
    added: dict[float, Fill] = {}
    # Each figure that an estimate gives, by its column's temperature and
    # its layer, with the estimate's name.
    givers: dict[tuple[float, tuple[str, str]], str] = {}
    for estimate, limits in given:
        name = getattr(estimate, "name")
        for column in limits.limits.columns:
            celsius = _celsius(column)
            if celsius in own:
                continue
            if celsius <= _celsius(hottest):
                raise FillError(
                    f"{name} gives a column at {celsius:g} °C, at or below the PDK's "
                    f"hottest, {_celsius(hottest):g} °C: an estimate adds a "
                    "column above it alone, where it would otherwise stand in for the "
                    "PDK's coolest column above a use's temperature, which holds that "
                    "use more strictly"
                )
            if not required <= set(_layers(column)):
                continue
            if celsius in added:
                raise FillError(
                    f"{name} gives a column at {celsius:g} °C, which "
                    f"{added[celsius].name} gives already: two estimates fill one figure"
                )
            new = columns.add()
            new.temperature.CopyFrom(column.temperature)
            new.limits.extend(
                limit for key, limit in _layers(column).items() if key in required
            )
            added[celsius] = Fill(
                ELECTROMIGRATION, column_figure(celsius), "", estimate
            )
            fills.append(added[celsius])
            givers.update({(celsius, key): name for key in required})
    merged = {_celsius(column): column for column in columns}
    limited: dict[str, set[float]] = {}
    for estimate, limits in given:
        name = getattr(estimate, "name")
        for column in limits.limits.columns:
            celsius = _celsius(column)
            if celsius not in merged:
                # Figures of unlimited layers at a temperature that no
                # column has: they hold nothing.
                if set(_layers(column)) & required:
                    raise FillError(
                        f"{name} gives a column at {celsius:g} °C without every wire "
                        "and cut of the PDK's hottest"
                    )
                strays = sorted(
                    key[0] for key in _layers(column) if key[0] not in unlimited
                )
                if strays:
                    raise FillError(
                        f"{name} gives {', '.join(strays)} at {celsius:g} °C, which "
                        "the PDK neither limits nor names unlimited"
                    )
                continue
            whole = added.get(celsius)
            mine = _layers(merged[celsius])
            for key, limit in _layers(column).items():
                if whole is not None and whole.estimate is estimate and key in required:
                    continue
                layer = ": ".join(part for part in key if part)
                where = f"{column_figure(celsius)}: {layer}"
                if key[0] not in unlimited and key in required:
                    raise FillError(
                        f"{name} gives {ELECTROMIGRATION}: {where}, a layer that the "
                        "PDK limits: an estimate fills only figures that it leaves out, "
                        "and the PDK's own figure always wins"
                    )
                if key[0] not in unlimited:
                    raise FillError(
                        f"{name} gives {ELECTROMIGRATION}: {where}, which the PDK "
                        "neither limits nor names unlimited"
                    )
                if key in mine:
                    earlier = next(
                        (
                            fill.name
                            for fill in fills
                            if fill.hazard == ELECTROMIGRATION and fill.figure == where
                        ),
                        "another estimate",
                    )
                    raise FillError(
                        f"{name} gives {ELECTROMIGRATION}: {where}, which {earlier} "
                        "fills already: two estimates fill one figure"
                    )
                merged[celsius].limits.add().CopyFrom(limit)
                limited.setdefault(key[0], set()).add(celsius)
                givers[(celsius, key)] = name
                fills.append(Fill(ELECTROMIGRATION, where, "", estimate))
    for layer, temperatures in sorted(limited.items()):
        missing = sorted(set(merged) - temperatures)
        if missing:
            raise FillError(
                f"{ELECTROMIGRATION}: {layer}, which the PDK names unlimited, has "
                "Ledare's figures at "
                f"{', '.join(column_figure(t) for t in sorted(temperatures))} but not "
                f"at {', '.join(column_figure(t) for t in missing)}: the check reads a "
                "layer as limited at every temperature or at none"
            )
    _falling(merged, givers)
    still = [layer for layer in rules.unlimited if layer not in limited]
    del rules.unlimited[:]
    rules.unlimited.extend(still)
    ordered = sorted(columns, key=lambda column: _celsius(column))
    copies = [type(column)() for column in ordered]
    for copy, column in zip(copies, ordered):
        copy.CopyFrom(column)
    del columns[:]
    columns.extend(copies)


# The figures of a limit that `_falling` holds: a steady current's, its RMS
# and a reversing one's.
_FIGURES = ("unidirectional", "rms", "bidirectional")


def _falling(
    merged: Mapping[float, Message], givers: Mapping[tuple[float, tuple[str, str]], str]
) -> None:
    """Raises FillError where a figure that an estimate gives (`givers`, by
    its column's temperature and its layer) holds its wire or cut more
    loosely than the next cooler column of `merged`, the merged columns by
    temperature, holds it: a figure above that column's, or none where it
    gives one; as a limit falls with temperature, a hotter column holds
    nothing more loosely than a cooler one. A layer that the cooler column
    doesn't give isn't compared."""
    ordered = sorted(merged.items())
    for (cool, cooler), (hot, hotter) in zip(ordered, ordered[1:]):
        before = _layers(cooler)
        for key, limit in _layers(hotter).items():
            name = givers.get((hot, key))
            if name is None or key not in before:
                continue
            for figure in _FIGURES:
                if not _gives(before[key], figure):
                    continue
                # In the cooler's unit, of the same layer's kind.
                unit = getattr(before[key], figure).unit
                was = quantity.value_in(getattr(before[key], figure), unit)
                now = (
                    quantity.value_in(getattr(limit, figure), unit)
                    if limit.HasField(figure)
                    else 0.0
                )
                if not 0 < now <= was:
                    layer = ": ".join(part for part in key if part)
                    raise FillError(
                        f"{name} gives {ELECTROMIGRATION}: {column_figure(hot)}: "
                        f"{layer} a {figure} of {now:g}, looser than its {was:g} at "
                        f"{cool:g} °C: a limit falls with temperature, so a hotter "
                        "column holds no wire or cut more loosely than a cooler one"
                    )


def _place(figure: str, field: str) -> tuple[str, ...]:
    """A figure's place within its hazard's answer (`Fill.place`), from its
    key and its field as a `Fill` keeps them."""
    return (*(figure.split(": ") if figure else ()), *((field,) if field else ()))


def _earlier(
    fills: Sequence[Fill],
    hazard: str,
    place: tuple[str, ...],
    whole: bool,
    covering: bool = True,
) -> Fill | None:
    """The earlier fill of `hazard` within which `place` lies, the innermost
    where several do, unless not `covering`, or, where `place` is filled
    `whole`, one that lies within it."""
    found = [
        fill
        for fill in fills
        if fill.hazard == hazard
        and (
            (covering and place[: len(fill.place)] == fill.place)
            or (whole and fill.place[: len(place)] == place)
        )
    ]
    return max(found, key=lambda fill: len(fill.place)) if found else None


def _refuse_earlier(
    fills: Sequence[Fill],
    hazard: str,
    figure: str,
    field: str,
    estimate: Message,
    whole: bool = False,
    covering: bool = True,
) -> None:
    """Raises FillError where an earlier estimate filled `hazard`'s figure
    at `figure` and `field`, or the answer that it lies within, unless not
    `covering`, or, where it is filled `whole`, a figure within it: that
    figure is the earlier estimate's, not the PDK's."""
    earlier = _earlier(fills, hazard, _place(figure, field), whole, covering)
    if earlier is not None:
        raise FillError(
            f"{getattr(estimate, 'name')} gives {_where(hazard, figure, field)}, "
            f"which {earlier.name} fills already: two estimates fill one figure"
        )


def _where(hazard: str, figure: str, field: str) -> str:
    """A filled figure, for people: "voltages: core: pmos: gate_body"."""
    return ": ".join(part for part in (hazard, figure, field) if part)


def _key(element: Message) -> str:
    """A repeated message's key: its string fields, joined, "core",
    "contact: m1"."""
    return ": ".join(
        value
        for field, value in element.ListFields()
        if field.type == FieldDescriptor.TYPE_STRING and not field.is_repeated
    )


def _oneof(message: Message) -> str | None:
    """The oneof of `message`'s answer or figure, if it has one."""
    descriptor = message.DESCRIPTOR
    assert descriptor is not None
    return next((name for name in _ONEOFS if name in descriptor.oneofs_by_name), None)


def _whose(into: Message, field: FieldDescriptor) -> str | None:
    """Of `into`'s `field`, an answer or a figure, what its oneof holds now:
    "unchecked", "limits", a figure's field, or None for a field that is
    no answer or figure, or that holds nothing."""
    if field.is_repeated or field.message_type is None:
        return None
    mine = getattr(into, field.name)
    oneof = _oneof(mine)
    return mine.WhichOneof(oneof) if oneof is not None else None


def _fill(
    into: Message,
    field: FieldDescriptor,
    given: Any,
    hazard: str,
    path: tuple[str, ...],
    estimate: Message,
    fills: list[Fill],
) -> None:
    """Fills `into`'s `field` from `given`, an estimate's value of it, of
    `hazard`'s answer, at the keys and the fields of `path` within it."""
    name = getattr(estimate, "name")
    figure = ": ".join(path)
    at = "" if field.name == hazard else field.name
    where = _where(hazard, figure, at)
    if _whose(into, field) not in ("unchecked", "limits"):
        # An answer or a figure unchecked, or answered by its figures, is
        # held to whose it is below: an earlier fill whole may have left a
        # figure within it unchecked, which a later estimate may fill.
        _refuse_earlier(fills, hazard, figure, at, estimate)
    if field.is_repeated and field.message_type is None:
        raise FillError(
            f"{name} gives {where} {list(given)!r}, a list that the PDK answers: "
            "an estimate fills only figures that it leaves out"
        )
    if field.is_repeated:
        mine = getattr(into, field.name)
        for element in given:
            key = _key(element)
            match = [e for e in mine if _key(e) == key]
            if not match:
                raise FillError(f"{name} gives {where} {key}, which the PDK doesn't")
            _merge(match[0], element, hazard, (*path, key), estimate, fills)
        return
    if field.message_type is None:
        raise FillError(
            f"{name} gives {where} {given!r}, which the PDK answers: its own "
            "figure always wins"
        )
    mine = getattr(into, field.name)
    oneof = _oneof(mine)
    if oneof is None:
        step = () if field.name == hazard else (field.name,)
        _merge(mine, given, hazard, (*path, *step), estimate, fills)
        return
    which = mine.WhichOneof(oneof)
    if which is None:
        raise FillError(
            f"{name} gives {where}, which the PDK doesn't answer: an estimate fills "
            "an answer that the PDK leaves unchecked, with why"
        )
    if given.WhichOneof(oneof) in (None, "unchecked"):
        raise FillError(
            f"{name} gives {where} as {given.WhichOneof(oneof) or 'nothing'}: an "
            "estimate gives a figure or a rule"
        )
    if which == "unchecked":
        # An answer that is unchecked whole holds no earlier estimate's
        # figure today, as one that an estimate filled within is answered
        # by its figures; this keeps it so. A figure that an earlier fill of
        # the whole answer left unchecked is no earlier estimate's, which a
        # later one may fill, as `narrow_poly`'s drop on a PDK whose
        # estimate gives the whole guideline.
        _refuse_earlier(fills, hazard, figure, at, estimate, whole=True, covering=False)
        mine.CopyFrom(given)
        fills.append(Fill(hazard, figure, at, estimate))
        return
    if which == "limits":
        stray = [f.name for f, _ in given.ListFields() if f.name != "limits"]
        if stray:
            # What an earlier fill of the whole answer gave is that
            # estimate's, as its words say, before it is the PDK's.
            _refuse_earlier(fills, hazard, figure, at, estimate)
            raise FillError(
                f"{name} gives {where}'s {', '.join(stray)}, which the PDK answers "
                "by its figures: an estimate fills only figures that it leaves out"
            )
        _merge(mine.limits, given.limits, hazard, path, estimate, fills)
        return
    raise FillError(
        f"{name} gives {where}, which the PDK answers by {which}: an estimate "
        "fills only what it leaves out, and the PDK's own figure always wins"
    )


def _merge(
    into: Message,
    given: Message,
    hazard: str,
    path: tuple[str, ...],
    estimate: Message,
    fills: list[Fill],
) -> None:
    """Fills `into` from `given`, of the same message, field by field, but
    for a repeated message's key (`_key`), which matched."""
    for field, value in given.ListFields():
        if (
            path
            and field.type == FieldDescriptor.TYPE_STRING
            and not field.is_repeated
            and getattr(into, field.name) == value
        ):
            continue
        _fill(into, field, value, hazard, path, estimate, fills)
