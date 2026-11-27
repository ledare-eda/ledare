"""What a measurement type shows of a call's result (figure.proto): the
figure that it judges, as its `show` builds it (measurement_type.py,
`Shows`), which a spec view draws.

A type's `show` states, of its own knowledge, what its `extract` reads:
the curves, the points that its result's fields are (`marker`), the
values that it reads against (`reference`), where each field lies on an
axis (`place`), and in one sentence how. Values are in their axis's unit,
a unit of the quantities' library. `check` holds a figure to its type's
result: each field that it places, or that a marker shows, is a quantity
of the result whose unit converts to its axis's.
"""

from __future__ import annotations

from collections.abc import Sequence

import numpy as np
import numpy.typing as npt
from google.protobuf.message import Message

from ledare.quantity.quantity import Quantity, value_in
from ledare.spec.measurements.figure_pb2 import (
    Axis,
    Curve,
    FieldPlace,
    Figure,
    Marker,
    Panel,
    Reference,
    Side,
)

__all__ = [
    "FieldPlace",
    "Figure",
    "Marker",
    "Panel",
    "Side",
    "axis",
    "check",
    "curve",
    "figure",
    "marker",
    "panel",
    "place",
    "reference",
]


def axis(label: str, unit: str, log: bool = False) -> Axis:
    """An axis: what it measures, its unit, and whether it is logarithmic."""
    return Axis(label=label, unit=unit, log=log)


def curve(
    name: str,
    x: Sequence[float] | npt.NDArray[np.float64],
    y: Sequence[float] | npt.NDArray[np.float64],
) -> Curve:
    """A named curve of points, its x and y in its panel's axes' units."""
    xs = [float(v) for v in x]
    ys = [float(v) for v in y]
    if len(xs) != len(ys):
        raise ValueError(f"the curve {name!r} has {len(xs)} x and {len(ys)} y")
    return Curve(name=name, x=xs, y=ys)


def marker(
    x: float, y: float, label: str, field: str = "", value: Quantity | None = None
) -> Marker:
    """A point with a short label; `field` the result's field whose value
    it shows, which the view writes in its own number format; `value` that
    field's value where it is no position on the panel's axes, as a slew
    rate on a figure of an output against time."""
    found = Marker(x=float(x), y=float(y), label=label, field=field)
    if value is not None:
        found.value = value.value
        found.unit = value.unit
    return found


def _side(side: str) -> str:
    """The name of the axis `side`, "x" or "y", as `Side` names it."""
    if side in ("x", "y"):
        return side.upper()
    raise ValueError(f"an axis is x or y, not {side!r}")


def reference(side: str, value: float, label: str) -> Reference:
    """A value of the x axis, a vertical line, or of the y, across the
    panel: "0 dB", "half the peak gain"."""
    return Reference(axis=_side(side), value=float(value), label=label)


def place(field: str, panel: int, side: str) -> FieldPlace:
    """The result's field `field` as a value of panel `panel`'s axis
    `side`, by which the view draws a line's limit on it."""
    return FieldPlace(field=field, panel=panel, axis=_side(side))


def panel(
    x: Axis,
    y: Axis,
    curves: Sequence[Curve],
    markers: Sequence[Marker] = (),
    references: Sequence[Reference] = (),
) -> Panel:
    """A panel of the figure, its axes and what it draws."""
    return Panel(
        x=x,
        y=y,
        curves=list(curves),
        markers=list(markers),
        references=list(references),
    )


def figure(
    panels: Sequence[Panel],
    caption: str,
    fields: Sequence[FieldPlace] = (),
    shared_x: bool = False,
) -> Figure:
    """A figure of `panels`, top to bottom, `shared_x` where they share the
    last one's x axis, with its caption and where its result's fields lie."""
    return Figure(
        panels=list(panels), caption=caption, fields=list(fields), shared_x=shared_x
    )


def check(figure: Figure, result: Message, kind: str) -> None:
    """Raises ValueError where `figure` names a field that `result`, a
    `kind`'s, doesn't hold as a set quantity whose unit converts to its
    axis's, or to a marker's value's, or a panel or an axis that it doesn't
    have, or gives the value of a field that it places."""
    placed = {f.field for f in figure.fields}
    for m in (m for p in figure.panels for m in p.markers if m.HasField("value")):
        if not m.field or m.field in placed:
            raise ValueError(
                f"{kind}'s figure gives a value of {m.field or 'no field'}, "
                "where a marker gives the value of a field that it doesn't place"
            )
        try:
            value_in(getattr(result, m.field), m.unit)
        except (AttributeError, ValueError) as error:
            raise ValueError(
                f"{kind}'s figure gives {m.field} in {m.unit!r}: {error}"
            ) from error
    shown = {m.field for p in figure.panels for m in p.markers if m.field}
    for name in sorted(placed | shown):
        descriptor = result.DESCRIPTOR
        assert descriptor is not None
        field = descriptor.fields_by_name.get(name)
        if (
            field is None
            or field.message_type is None
            or (field.message_type.full_name != "ledare.Quantity")
        ):
            raise ValueError(
                f"{kind}'s figure names {name!r}, no quantity of its result"
            )
        if not result.HasField(name):
            raise ValueError(
                f"{kind}'s figure names {name!r}, which its result leaves unset"
            )
    for found in figure.fields:
        if found.panel >= len(figure.panels):
            raise ValueError(
                f"{kind}'s figure places {found.field} on no panel {found.panel}"
            )
        on = figure.panels[found.panel]
        unit = on.x.unit if found.axis == Side.X else on.y.unit
        if found.axis not in (Side.X, Side.Y):
            raise ValueError(f"{kind}'s figure places {found.field} on no axis")
        value: Quantity = getattr(result, found.field)
        try:
            value_in(value, unit)
        except ValueError as error:
            raise ValueError(
                f"{kind}'s figure places {found.field} on an axis in {unit}: {error}"
            ) from error
