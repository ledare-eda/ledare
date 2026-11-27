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

import math
from collections.abc import Sequence
from typing import Literal

import numpy as np
import numpy.typing as npt
from google.protobuf.descriptor import FieldDescriptor
from google.protobuf.message import Message

from ledare.quantity.quantity import Quantity, value_in
from ledare.spec.measurements.figure_pb2 import (
    Axis,
    Curve,
    CurveKind,
    FieldPlace,
    Figure,
    Marker,
    Panel,
    Reference,
    Side,
)

__all__ = [
    "CurveKind",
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
    "points",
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


def points(
    name: str,
    x: Sequence[float] | npt.NDArray[np.float64],
    y: Sequence[float] | npt.NDArray[np.float64],
) -> Curve:
    """A named series of discrete points, its x and y in its panel's axes'
    units, drawn without segments between them."""
    found = curve(name, x, y)
    found.kind = CurveKind.POINTS
    return found


def marker(
    x: float,
    y: float,
    label: str,
    field: str = "",
    value: Quantity | None = None,
    key: str | None = None,
) -> Marker:
    """A point with a short label; `field` the result's field whose value
    it shows, which the view writes in its own number format; `value` that
    field's value where it is no position on the panel's axes, as a slew
    rate on a figure of an output against time; `key` the member of a
    collection `field` (a map key, including "", or a repeated field's
    decimal index), drawn only for the line or `every(...)` cell that judges
    that member."""
    found = Marker(x=float(x), y=float(y), label=label, field=field)
    if value is not None:
        found.value = value.value
        found.unit = value.unit
    if key is not None:
        found.key = key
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


def _field_kind(
    field: FieldDescriptor | None,
) -> Literal["singular", "list", "map"] | None:
    """Whether `field` is a singular `ledare.Quantity`, a repeated one, or a
    string-keyed map of them; None of any other field."""
    if field is None or field.message_type is None:
        return None
    if field.message_type.GetOptions().map_entry:
        key = field.message_type.fields_by_name.get("key")
        value = field.message_type.fields_by_name.get("value")
        if (
            key is not None
            and key.type == FieldDescriptor.TYPE_STRING
            and value is not None
            and value.message_type is not None
            and value.message_type.full_name == "ledare.Quantity"
        ):
            return "map"
        return None
    if field.message_type.full_name != "ledare.Quantity":
        return None
    return "list" if field.is_repeated else "singular"


def _quantity_set(quantity: Quantity) -> bool:
    """Whether `quantity` has both its value and its unit set."""
    return quantity.HasField("value") and quantity.HasField("unit")


# Relative and absolute tolerances for holding a marker's coordinate or
# explicit value to the result's quantity across unit conversions and float
# round trips, matching `spec_view_blocks_test.py`.
_VALUE_REL_TOL = 1e-9
_VALUE_ABS_TOL = 1e-15


def _member(
    result: Message,
    name: str,
    field_kind: Literal["singular", "list", "map"],
    key: str | None,
    kind: str,
) -> Quantity:
    """The quantity of `result` named by `name` and `key`, raising ValueError
    where the key doesn't match the field's kind, doesn't exist, or is unset."""
    if field_kind == "singular":
        if key is not None:
            raise ValueError(
                f"{kind}'s figure gives key {key!r} of {name!r}, which is no collection"
            )
        if not result.HasField(name):
            raise ValueError(
                f"{kind}'s figure names {name!r}, which its result leaves unset"
            )
        quantity: Quantity = getattr(result, name)
        if not _quantity_set(quantity):
            raise ValueError(
                f"{kind}'s figure names {name!r}, which its result leaves unset"
            )
        return quantity
    if key is None:
        raise ValueError(
            f"{kind}'s figure names collection {name!r} on a marker with no key"
        )
    if field_kind == "list":
        if not (key.isascii() and key.isdigit() and str(int(key)) == key):
            raise ValueError(
                f"{kind}'s figure gives key {key!r} of repeated {name!r}, "
                "which is no decimal index"
            )
        items = getattr(result, name)
        index = int(key)
        if index >= len(items):
            raise ValueError(
                f"{kind}'s figure names {name!r}[{key}], out of {len(items)}"
            )
        quantity = items[index]
    else:
        mapping = getattr(result, name)
        if key not in mapping:
            raise ValueError(
                f"{kind}'s figure names {name!r}[{key!r}], "
                "which its result doesn't have"
            )
        quantity = mapping[key]
    if not _quantity_set(quantity):
        raise ValueError(
            f"{kind}'s figure names {name!r}[{key!r}], which its result leaves unset"
        )
    return quantity


def check(figure: Figure, result: Message, kind: str) -> None:
    """Raises ValueError where `figure` names a field that `result`, a
    `kind`'s, doesn't hold as a set quantity or non-empty collection of
    quantities whose units convert to its axis's, or to a marker's value's,
    or a collection member that doesn't exist or is unset, or a panel or an
    axis that it doesn't have, or gives the value of a field that it places,
    or places a field's marker at a coordinate or explicit value that
    disagrees with the result's quantity beyond float round-trip tolerance,
    or marks a field on a panel that places it on no axis without giving
    its value."""
    descriptor = result.DESCRIPTOR
    assert descriptor is not None
    placed = {f.field for f in figure.fields}
    placed_on: dict[tuple[int, str], list[tuple[int, str]]] = {}
    for found in figure.fields:
        field_kind = _field_kind(descriptor.fields_by_name.get(found.field))
        if field_kind is None:
            raise ValueError(
                f"{kind}'s figure names {found.field!r}, no quantity of its result"
            )
        if found.panel >= len(figure.panels):
            raise ValueError(
                f"{kind}'s figure places {found.field} on no panel {found.panel}"
            )
        on = figure.panels[found.panel]
        if found.axis not in (Side.X, Side.Y):
            raise ValueError(f"{kind}'s figure places {found.field} on no axis")
        unit = on.x.unit if found.axis == Side.X else on.y.unit
        if field_kind == "singular":
            values: Sequence[Quantity] = [
                _member(result, found.field, "singular", None, kind)
            ]
        elif field_kind == "list":
            values = list(getattr(result, found.field))
            if not values:
                raise ValueError(
                    f"{kind}'s figure places {found.field!r}, "
                    "which its result leaves empty"
                )
        else:
            mapping = getattr(result, found.field)
            if not mapping:
                raise ValueError(
                    f"{kind}'s figure places {found.field!r}, "
                    "which its result leaves empty"
                )
            values = [mapping[k] for k in sorted(mapping)]
        for value in values:
            if not _quantity_set(value):
                raise ValueError(
                    f"{kind}'s figure places {found.field!r}, "
                    "which has an unset quantity"
                )
            try:
                value_in(value, unit)
            except ValueError as error:
                raise ValueError(
                    f"{kind}'s figure places {found.field} on an axis in {unit}: "
                    f"{error}"
                ) from error
        placed_on.setdefault((found.panel, found.field), []).append((found.axis, unit))
    for panel_index, panel in enumerate(figure.panels):
        for m in panel.markers:
            key = m.key if m.HasField("key") else None
            if key is not None and not m.field:
                raise ValueError(
                    f"{kind}'s figure gives key {key!r} on a marker with no field"
                )
            if m.HasField("value") and (not m.field or m.field in placed):
                raise ValueError(
                    f"{kind}'s figure gives a value of {m.field or 'no field'}, "
                    "where a marker gives the value of a field that it doesn't place"
                )
            if not m.field:
                continue
            field_kind = _field_kind(descriptor.fields_by_name.get(m.field))
            if field_kind is None:
                raise ValueError(
                    f"{kind}'s figure names {m.field!r}, no quantity of its result"
                )
            target = _member(result, m.field, field_kind, key, kind)
            named = f"{m.field!r}[{key!r}]" if key is not None else f"{m.field!r}"
            if m.HasField("value"):
                try:
                    expected = value_in(target, m.unit)
                except ValueError as error:
                    raise ValueError(
                        f"{kind}'s figure gives {m.field} in {m.unit!r}: {error}"
                    ) from error
                if not math.isclose(
                    m.value,
                    expected,
                    rel_tol=_VALUE_REL_TOL,
                    abs_tol=_VALUE_ABS_TOL,
                ):
                    raise ValueError(
                        f"{kind}'s figure gives {named} as {m.value} {m.unit}, "
                        f"not {expected} {m.unit}"
                    )
            places = placed_on.get((panel_index, m.field), ())
            if not places and not m.HasField("value"):
                raise ValueError(
                    f"{kind}'s figure marks {named} on panel {panel_index}, "
                    "which places it on no axis, and gives no value of it"
                )
            for axis_side, axis_unit in places:
                coord = m.x if axis_side == Side.X else m.y
                expected = value_in(target, axis_unit)
                if not math.isclose(
                    coord,
                    expected,
                    rel_tol=_VALUE_REL_TOL,
                    abs_tol=_VALUE_ABS_TOL,
                ):
                    raise ValueError(
                        f"{kind}'s figure marks {named} at {coord} {axis_unit}, "
                        f"not {expected} {axis_unit}"
                    )
