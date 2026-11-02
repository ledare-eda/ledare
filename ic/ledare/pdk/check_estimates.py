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
beside its hazards is, as `matching.sizes`. A repeated field merges by its
key, a device class or a layer. Anything else that an estimate gives, a
figure that the PDK gives above all, is an error: the PDK's own figure
always wins. No estimate fills a figure by which drawing reads, the tap
distance's or the matched cuts', so that no layout depends on one.

A program that loads a sign-off file fills its catalogue (`signoff.load`)
from its estimates read as `PdkEstimate`s; one that doesn't, as the voltage
check, fills the descriptor's answers (`DescriptorSignoff`) from them read
as `EstimatePart`s (estimate_part.proto), whose `signoff` is that message,
so that it imports nothing of signoff.proto. The cap that a test's supplies
take (`Conditions.resolve`) and the rows read the descriptor alone, never
what this fills.
"""

from __future__ import annotations

from collections.abc import Mapping, Sequence
from dataclasses import dataclass
from typing import Any, Generic, TypeVar

from google.protobuf.descriptor import FieldDescriptor
from google.protobuf.message import Message

from ic.ledare.pdk import estimated_figure_pb2, estimates
from ic.ledare.pdk import pdk as pdk_lib

_Answers = TypeVar("_Answers", bound=Message)
_Estimate = TypeVar("_Estimate", bound=Message)

# The hazards by whose figures the rows draw (`Tech.tap_distance`,
# `Tech.matched_enclosure`), which no estimate fills.
DRAWN = ("tap_distance", "matched_cuts")

# The oneofs of an answer and of a figure, whose `unchecked` an estimate
# may fill.
_ONEOFS = ("answer", "figure")


class FillError(ValueError):
    """An estimate that fills what the PDK gives, or what drawing reads."""


@dataclass(frozen=True)
class Fill:
    """A figure that an estimate filled: the field of the catalogue whose
    answer it is (`hazard`), the figure by its key in that field's message,
    "core: pmos", or "" where it is the whole answer, and the figure's
    field, "gate_body", "sizes", or "" likewise; and the estimate."""

    hazard: str
    figure: str
    field: str
    estimate: Message

    @property
    def name(self) -> str:
        """The estimate's name, "estimated_well_bias"."""
        return getattr(self.estimate, "name")

    @property
    def place(self) -> tuple[str, ...]:
        """Where the figure is within its hazard's answer, outermost first:
        ("core", "pmos", "gate_body"), ("sizes",), or () for the whole
        answer."""
        return _place(self.figure, self.field)

    def words(self, held: int) -> estimated_figure_pb2.EstimatedFigure:
        """The fill as a report keeps it, with how many items the check held
        to it."""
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
            held=held,
        )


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
    listing: Mapping[str, tuple[tuple[str, ...], str, str, tuple[str, ...], str]],
    message: type[_Estimate],
) -> list[_Estimate]:
    """`pdk`'s estimates of a check's figures that `listing`, a program's
    generated listing (`estimates_listing_python`), gives, each a `message`,
    from its library, which must be in the runfiles (`estimates.load`)."""
    listed = estimates.listed(listing)
    return estimates.load(pdk, sorted(listed), listed, message)


def filled(answers: _Answers, estimated: Sequence[Message]) -> Filled[_Answers]:
    """`answers`, a PDK's catalogue (`Signoff`) or its descriptor's answers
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
            _fill(found, field, given, field.name, (), estimate, fills)
    return Filled(found, tuple(fills))


def _place(figure: str, field: str) -> tuple[str, ...]:
    """A figure's place within its hazard's answer (`Fill.place`), from its
    key and its field as a `Fill` keeps them."""
    return (*(figure.split(": ") if figure else ()), *((field,) if field else ()))


def _earlier(
    fills: Sequence[Fill], hazard: str, place: tuple[str, ...], whole: bool
) -> Fill | None:
    """The earlier fill of `hazard` within which `place` lies, or, where
    `place` is filled `whole`, one that lies within it."""
    for fill in fills:
        theirs = fill.place
        if fill.hazard == hazard and (
            place[: len(theirs)] == theirs or (whole and theirs[: len(place)] == place)
        ):
            return fill
    return None


def _refuse_earlier(
    fills: Sequence[Fill],
    hazard: str,
    figure: str,
    field: str,
    estimate: Message,
    whole: bool = False,
) -> None:
    """Raises FillError where an earlier estimate filled `hazard`'s figure
    at `figure` and `field`, or the answer that it lies within, or, where
    it is filled `whole`, a figure within it: that figure is the earlier
    estimate's, not the PDK's."""
    earlier = _earlier(fills, hazard, _place(figure, field), whole)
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
        # by its figures; this keeps it so.
        _refuse_earlier(fills, hazard, figure, at, estimate, whole=True)
        mine.CopyFrom(given)
        fills.append(Fill(hazard, figure, at, estimate))
        return
    if which == "limits":
        stray = [f.name for f, _ in given.ListFields() if f.name != "limits"]
        if stray:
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
