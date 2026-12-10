# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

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
from typing import Literal, NamedTuple

import numpy as np
import numpy.typing as npt
from google.protobuf.descriptor import Descriptor, FieldDescriptor
from google.protobuf.message import Message

from ledare.quantity.quantity import Quantity, plotted_in
from ledare.spec.measurements.figure_pb2 import (
    Axis,
    Curve,
    CurveKind,
    FieldPlace,
    Figure,
    Marker,
    OpenRange,
    Panel,
    Reference,
    Side,
)

__all__ = [
    "CurveKind",
    "FieldPlace",
    "Figure",
    "Marker",
    "OpenRange",
    "Panel",
    "Side",
    "axis",
    "check",
    "curve",
    "figure",
    "marker",
    "open_around",
    "open_range",
    "panel",
    "place",
    "points",
    "reference",
]


def axis(label: str, unit: str, log: bool = False) -> Axis:
    """An axis: what it measures, its unit, and whether it is logarithmic."""
    return Axis(label=label, unit=unit, log=log)


def open_range(low: float, high: float) -> OpenRange:
    """An opening axis range `[low, high]` in the axis's unit."""
    return OpenRange(low=float(low), high=float(high))


def open_around(
    values: Sequence[float],
    margin: float = 0.25,
    *,
    log: bool = False,
) -> OpenRange:
    """An opening range framing `values` with `margin` of their span on each
    side; for a single value or equal values, `margin` of `|value|` (or `1.0`
    at zero) on a linear axis, or `margin` decades on a logarithmic axis."""
    vals = [float(v) for v in values]
    if not vals:
        raise ValueError("open_around requires at least one value")
    if any(not math.isfinite(v) for v in vals):
        raise ValueError("open_around requires finite values")
    if not math.isfinite(margin) or margin < 0:
        raise ValueError(
            f"open_around margin must be finite and non-negative, not {margin!r}"
        )
    lo, hi = min(vals), max(vals)
    if log:
        if lo <= 0:
            raise ValueError(
                "open_around on a logarithmic axis requires positive values"
            )
        a, b = math.log10(lo), math.log10(hi)
        span = b - a
        if span == 0:
            if margin == 0:
                raise ValueError("open_around needs a positive margin for equal values")
            pad = margin
        else:
            pad = span * margin
        out_lo, out_hi = 10.0 ** (a - pad), 10.0 ** (b + pad)
        if not (
            math.isfinite(out_lo) and math.isfinite(out_hi) and 0 < out_lo < out_hi
        ):
            raise ValueError(
                f"open_around produced an invalid logarithmic range ({out_lo}, {out_hi})"
            )
        return OpenRange(low=out_lo, high=out_hi)
    span = hi - lo
    if span == 0:
        if margin == 0:
            raise ValueError("open_around needs a positive margin for equal values")
        pad = (abs(lo) if lo != 0 else 1.0) * margin
    else:
        pad = span * margin
    out_lo, out_hi = lo - pad, hi + pad
    if not (math.isfinite(out_lo) and math.isfinite(out_hi) and out_lo < out_hi):
        raise ValueError(f"open_around produced an invalid range ({out_lo}, {out_hi})")
    return OpenRange(low=out_lo, high=out_hi)


def _as_open_range(value: OpenRange | tuple[float, float]) -> OpenRange:
    """Accepts an `OpenRange` or a `(low, high)` pair."""
    if isinstance(value, OpenRange):
        return value
    if len(value) != 2:
        raise ValueError(f"an opening range needs two ends, not {len(value)}")
    return open_range(value[0], value[1])


def _split_collections(collection: str | Sequence[str]) -> tuple[str, list[str]]:
    """Splits a single collection string or sequence of collection strings into
    `Curve.collection` and `Curve.more_collections`."""
    if isinstance(collection, str):
        return collection, []
    cols = list(collection)
    if not cols:
        return "", []
    return cols[0], cols[1:]


def curve(
    name: str,
    x: Sequence[float] | npt.NDArray[np.float64],
    y: Sequence[float] | npt.NDArray[np.float64],
    *,
    collection: str | Sequence[str] = "",
    key: str | None = None,
) -> Curve:
    """A named curve of points, its x and y in its panel's axes' units;
    `collection` (one path or several) and `key`, where given together, name
    the result's collection(s) and member that it belongs to."""
    xs = [float(v) for v in x]
    ys = [float(v) for v in y]
    if len(xs) != len(ys):
        raise ValueError(f"the curve {name!r} has {len(xs)} x and {len(ys)} y")
    first, more = _split_collections(collection)
    found = Curve(name=name, x=xs, y=ys, collection=first)
    if more:
        found.more_collections.extend(more)
    if key is not None:
        found.key = key
    return found


def points(
    name: str,
    x: Sequence[float] | npt.NDArray[np.float64],
    y: Sequence[float] | npt.NDArray[np.float64],
    *,
    collection: str | Sequence[str] = "",
    key: str | None = None,
) -> Curve:
    """A named series of discrete points, its x and y in its panel's axes'
    units, drawn without segments between them; `collection` (one path or
    several) and `key`, where given together, name the result's collection(s)
    and member that it belongs to."""
    found = curve(name, x, y, collection=collection, key=key)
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
    decimal index), drawn only for the line or `worst(...)` cell that judges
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
    *,
    open_x: OpenRange | tuple[float, float] | None = None,
    open_y: OpenRange | tuple[float, float] | None = None,
) -> Panel:
    """A panel of the figure, its axes and what it draws; optional `open_x`
    and `open_y` state the range it opens zoomed to in each axis's unit."""
    found = Panel(
        x=x,
        y=y,
        curves=list(curves),
        markers=list(markers),
        references=list(references),
    )
    if open_x is not None:
        found.open_x.CopyFrom(_as_open_range(open_x))
    if open_y is not None:
        found.open_y.CopyFrom(_as_open_range(open_y))
    return found


def figure(
    panels: Sequence[Panel],
    caption: str,
    fields: Sequence[FieldPlace] = (),
    shared_x: bool = False,
    *,
    open_x: OpenRange | tuple[float, float] | None = None,
) -> Figure:
    """A figure of `panels`, top to bottom, `shared_x` where they share the
    last one's x axis (with optional `open_x` for that shared axis), with its
    caption and where its result's fields lie."""
    found = Figure(
        panels=list(panels), caption=caption, fields=list(fields), shared_x=shared_x
    )
    if open_x is not None:
        found.open_x.CopyFrom(_as_open_range(open_x))
    return found


_ROLE_MESSAGES = frozenset({"ledare.Net", "ledare.Source", "ledare.Probe"})


def _is_named_list(field: FieldDescriptor) -> bool:
    """Whether `field` is a repeated message (not a role) whose elements carry
    a singular `string name` field, matching `schema.rs::named_elements`."""
    if (
        not field.is_repeated
        or field.message_type is None
        or field.message_type.GetOptions().map_entry
        or field.message_type.full_name in _ROLE_MESSAGES
    ):
        return False
    name = field.message_type.fields_by_name.get("name")
    return (
        name is not None
        and not name.is_repeated
        and name.type == FieldDescriptor.TYPE_STRING
    )


class _ResolvedPath(NamedTuple):
    """A dot-separated field path resolved against a result descriptor:
    singular message segments before any unindexed collection (`prefix`,
    ending in the singular `ledare.Quantity` field when `collection` is
    None), at most one unindexed collection `(name, "list" | "named_list" |
    "map")`, and segments after it (`suffix`, each `(name, index)` where
    `index` is a constant non-negative integer for an unnamed repeated field
    and None for a singular field; empty when the collection holds quantities
    directly, else ending in a `ledare.Quantity`)."""

    prefix: tuple[str, ...]
    collection: tuple[str, Literal["list", "named_list", "map"]] | None
    suffix: tuple[tuple[str, int | None], ...]


def _is_decimal_index(text: str) -> bool:
    """Whether `text` is a canonical non-negative ASCII decimal integer."""
    return text.isascii() and text.isdigit() and str(int(text)) == text


def _parse_segment(segment: str, path: str, kind: str) -> tuple[str, int | None]:
    """Splits one path segment into `(field_name, index)` where `index` is
    None for a plain field name or a non-negative integer for `name[n]`."""
    if not segment:
        raise ValueError(f"{kind}'s figure names {path!r}, no quantity of its result")
    if "[" not in segment and "]" not in segment:
        return segment, None
    name, sep, rest = segment.partition("[")
    if (
        not sep
        or not name
        or "]" in name
        or not rest.endswith("]")
        or not _is_decimal_index(rest[:-1])
    ):
        raise ValueError(
            f"{kind}'s figure names {path!r}, whose index is no non-negative "
            "decimal integer"
        )
    return name, int(rest[:-1])


def _resolve_path(descriptor: Descriptor, path: str, kind: str) -> _ResolvedPath:
    """Resolves `path` (dot-separated proto field names, crossing at most one
    unindexed collection — repeated field or string-keyed map — with optional
    constant decimal indices `[n]` on unnamed repeated fields after it, ending
    in a `ledare.Quantity`) against `descriptor`, raising ValueError otherwise."""
    if not path:
        raise ValueError(f"{kind}'s figure names {path!r}, no quantity of its result")
    segments = path.split(".")
    current = descriptor
    prefix: list[str] = []
    collection: tuple[str, Literal["list", "named_list", "map"]] | None = None
    suffix: list[tuple[str, int | None]] = []
    for segment in segments:
        name, index = _parse_segment(segment, path, kind)
        field = current.fields_by_name.get(name)
        if field is None or field.message_type is None:
            raise ValueError(
                f"{kind}'s figure names {path!r}, no quantity of its result"
            )
        if field.message_type.GetOptions().map_entry:
            if index is not None:
                raise ValueError(
                    f"{kind}'s figure names {path!r}, which indexes {name!r}, "
                    "no repeated field"
                )
            key = field.message_type.fields_by_name.get("key")
            value = field.message_type.fields_by_name.get("value")
            if (
                key is None
                or key.type != FieldDescriptor.TYPE_STRING
                or value is None
                or value.message_type is None
            ):
                raise ValueError(
                    f"{kind}'s figure names {path!r}, no quantity of its result"
                )
            if collection is not None:
                raise ValueError(
                    f"{kind}'s figure names {path!r}, which has more than one collection"
                )
            collection = (name, "map")
            current = value.message_type
        elif field.is_repeated:
            named_list = _is_named_list(field)
            if index is not None:
                if named_list:
                    raise ValueError(
                        f"{kind}'s figure names {path!r}, which indexes named list "
                        f"{name!r} by position"
                    )
                if collection is None:
                    raise ValueError(
                        f"{kind}'s figure names {path!r}, which indexes {name!r} "
                        "before any collection"
                    )
                suffix.append((name, index))
                current = field.message_type
            else:
                if collection is not None:
                    raise ValueError(
                        f"{kind}'s figure names {path!r}, which has more than one "
                        "collection"
                    )
                collection = (name, "named_list" if named_list else "list")
                current = field.message_type
        else:
            if index is not None:
                raise ValueError(
                    f"{kind}'s figure names {path!r}, which indexes {name!r}, "
                    "no repeated field"
                )
            if collection is None:
                prefix.append(name)
            else:
                suffix.append((name, None))
            current = field.message_type
    if current.full_name != "ledare.Quantity":
        raise ValueError(f"{kind}'s figure names {path!r}, no quantity of its result")
    return _ResolvedPath(tuple(prefix), collection, tuple(suffix))


def _quantity_set(quantity: Quantity) -> bool:
    """Whether `quantity` has both its value and its unit set."""
    return quantity.HasField("value") and quantity.HasField("unit")


# Relative and absolute tolerances for holding a marker's coordinate or
# explicit value to the result's quantity across unit conversions and float
# round trips, matching `spec_view_blocks_test.py`.
_VALUE_REL_TOL = 1e-9
_VALUE_ABS_TOL = 1e-15


def _walk_messages(
    start: Message, segments: Sequence[str], unset_error: str
) -> Message:
    """Follows singular message fields `segments` from `start`, raising
    ValueError with `unset_error` if any field is unset."""
    current = start
    for segment in segments:
        if not current.HasField(segment):
            raise ValueError(unset_error)
        current = getattr(current, segment)
    return current


def _read_quantity(
    start: Message, segments: Sequence[str], unset_error: str
) -> Quantity:
    """Follows singular fields `segments` (possibly empty when `start` is
    already the quantity) and checks that the resulting quantity has both
    value and unit set."""
    found = _walk_messages(start, segments, unset_error)
    assert isinstance(found, Quantity)
    if not _quantity_set(found):
        raise ValueError(unset_error)
    return found


def _resolve_collection(
    descriptor: Descriptor, path: str, kind: str
) -> tuple[tuple[str, ...], tuple[str, Literal["list", "named_list", "map"]]]:
    """Resolves `path` (dot-separated proto field names through singular
    messages ending at one repeated message or string-keyed map of messages)
    against `descriptor`, raising ValueError otherwise."""
    segments = path.split(".")
    if not path or any(not segment for segment in segments):
        raise ValueError(f"{kind}'s figure names {path!r}, no collection of its result")
    current = descriptor
    prefix: list[str] = []
    for segment in segments[:-1]:
        field = current.fields_by_name.get(segment)
        if (
            field is None
            or field.message_type is None
            or field.message_type.GetOptions().map_entry
            or field.is_repeated
        ):
            raise ValueError(
                f"{kind}'s figure names {path!r}, no collection of its result"
            )
        prefix.append(segment)
        current = field.message_type
    last = segments[-1]
    field = current.fields_by_name.get(last)
    if field is None or field.message_type is None:
        raise ValueError(f"{kind}'s figure names {path!r}, no collection of its result")
    if field.message_type.GetOptions().map_entry:
        key = field.message_type.fields_by_name.get("key")
        value = field.message_type.fields_by_name.get("value")
        if (
            key is None
            or key.type != FieldDescriptor.TYPE_STRING
            or value is None
            or value.message_type is None
        ):
            raise ValueError(
                f"{kind}'s figure names {path!r}, no collection of its result"
            )
        return tuple(prefix), (last, "map")
    if field.is_repeated:
        return tuple(prefix), (last, "named_list" if _is_named_list(field) else "list")
    raise ValueError(f"{kind}'s figure names {path!r}, no collection of its result")


def _element_name(entry: Message) -> str | None:
    """The set `name` string of a named repeated-message element, or None
    where unset, matching `scope.rs`'s `field_by_number` lookup."""
    descriptor = entry.DESCRIPTOR
    assert descriptor is not None
    field = descriptor.fields_by_name["name"]
    if field.has_presence:
        return str(getattr(entry, "name")) if entry.HasField("name") else None
    name = str(getattr(entry, "name"))
    return name or None


def _collection_item(
    parent: Message,
    path: str,
    collection: tuple[str, Literal["list", "named_list", "map"]],
    key: str,
    kind: str,
) -> Message:
    """The item of `collection` on `parent` named by `key`, raising ValueError
    where the key doesn't match the collection's kind, doesn't exist, or
    matches more than one named element."""
    col_name, col_kind = collection
    if col_kind == "list":
        if not _is_decimal_index(key):
            raise ValueError(
                f"{kind}'s figure gives key {key!r} of repeated {path!r}, "
                "which is no decimal index"
            )
        items = getattr(parent, col_name)
        index = int(key)
        if index >= len(items):
            raise ValueError(
                f"{kind}'s figure names {path!r}[{key}], out of {len(items)}"
            )
        item: Message = items[index]
        return item
    if col_kind == "named_list":
        items = getattr(parent, col_name)
        matches = [entry for entry in items if _element_name(entry) == key]
        if not matches:
            raise ValueError(
                f"{kind}'s figure names {path!r}[{key!r}], "
                "which its result doesn't have"
            )
        if len(matches) > 1:
            raise ValueError(
                f"{kind}'s figure names {path!r}[{key!r}], "
                f"which matches {len(matches)} elements"
            )
        item = matches[0]
        return item
    mapping = getattr(parent, col_name)
    if key not in mapping:
        raise ValueError(
            f"{kind}'s figure names {path!r}[{key!r}], which its result doesn't have"
        )
    item = mapping[key]
    return item


def _member(
    result: Message,
    path: str,
    resolved: _ResolvedPath,
    key: str | None,
    kind: str,
) -> Quantity:
    """The quantity of `result` named by `path` and `key`, raising ValueError
    where the key doesn't match the path's kind, doesn't exist, an indexed
    element is out of range, or any field along the path is unset."""
    if resolved.collection is None:
        if key is not None:
            raise ValueError(
                f"{kind}'s figure gives key {key!r} of {path!r}, which is no collection"
            )
        return _read_quantity(
            result,
            resolved.prefix,
            f"{kind}'s figure names {path!r}, which its result leaves unset",
        )
    if key is None:
        raise ValueError(
            f"{kind}'s figure names collection {path!r} on a marker with no key"
        )
    parent = _walk_messages(
        result,
        resolved.prefix,
        f"{kind}'s figure names {path!r}, which its result leaves unset",
    )
    current = _collection_item(parent, path, resolved.collection, key, kind)
    unset = f"{kind}'s figure names {path!r}[{key!r}], which its result leaves unset"
    for name, index in resolved.suffix:
        if index is None:
            if not current.HasField(name):
                raise ValueError(unset)
            current = getattr(current, name)
        else:
            items = getattr(current, name)
            if index >= len(items):
                raise ValueError(
                    f"{kind}'s figure names {path!r}[{key!r}], whose {name!r}[{index}] "
                    f"is out of {len(items)}"
                )
            current = items[index]
    assert isinstance(current, Quantity)
    if not _quantity_set(current):
        raise ValueError(unset)
    return current


def _placed_values(
    result: Message, path: str, resolved: _ResolvedPath, kind: str
) -> list[Quantity]:
    """Every quantity of `result` at `path`; raises ValueError where the path
    is unset, a collection is empty, an unindexed collection member's quantity
    is unset, an indexed path is held by no member of the free collection, or
    any present indexed element's quantity is unset."""
    if resolved.collection is None:
        return [_member(result, path, resolved, None, kind)]
    parent = _walk_messages(
        result,
        resolved.prefix,
        f"{kind}'s figure places {path!r}, which its result leaves unset",
    )
    col_name, col_kind = resolved.collection
    container = getattr(parent, col_name)
    if not container:
        raise ValueError(
            f"{kind}'s figure places {path!r}, which its result leaves empty"
        )
    if col_kind in ("list", "named_list"):
        items: Sequence[Message] = list(container)
    else:
        items = [container[k] for k in sorted(container)]
    unset = f"{kind}'s figure places {path!r}, which has an unset quantity"
    last_index = max(
        (i for i, (_, index) in enumerate(resolved.suffix) if index is not None),
        default=-1,
    )
    if last_index < 0:
        singular = [name for name, _ in resolved.suffix]
        return [_read_quantity(item, singular, unset) for item in items]
    values: list[Quantity] = []
    for item in items:
        current: Message = item
        present = True
        for i, (name, index) in enumerate(resolved.suffix):
            if index is None:
                if not current.HasField(name):
                    if i > last_index:
                        raise ValueError(unset)
                    present = False
                    break
                current = getattr(current, name)
            else:
                repeated_items = getattr(current, name)
                if index >= len(repeated_items):
                    present = False
                    break
                current = repeated_items[index]
        if not present:
            continue
        assert isinstance(current, Quantity)
        if not _quantity_set(current):
            raise ValueError(unset)
        values.append(current)
    if not values:
        raise ValueError(
            f"{kind}'s figure places {path!r}, which no member of its result holds"
        )
    return values


def _valid_open(r: OpenRange, axis: Axis, label: str, kind: str) -> tuple[float, float]:
    """Checks that `r` is finite, strictly ordered, and positive on a
    logarithmic axis, returning `(r.low, r.high)`."""
    if not (math.isfinite(r.low) and math.isfinite(r.high)):
        raise ValueError(
            f"{kind}'s figure gives non-finite {label} ({r.low}, {r.high})"
        )
    if not r.low < r.high:
        raise ValueError(
            f"{kind}'s figure gives {label} with low {r.low} not below high {r.high}"
        )
    if axis.log and r.low <= 0:
        raise ValueError(
            f"{kind}'s figure gives non-positive {label} ({r.low}, {r.high}) "
            "on a logarithmic axis"
        )
    return r.low, r.high


def _segment_intersects_box(
    x0: float,
    y0: float,
    x1: float,
    y1: float,
    bx0: float,
    bx1: float,
    by0: float,
    by1: float,
) -> bool:
    """Whether the closed segment `(x0, y0) -> (x1, y1)` intersects
    `[bx0, bx1] x [by0, by1]` (Liang-Barsky; unbounded sides pass `±math.inf`)."""
    t0 = 0.0
    t1 = 1.0
    dx = x1 - x0
    dy = y1 - y0
    for p, q in (
        (-dx, x0 - bx0),
        (dx, bx1 - x0),
        (-dy, y0 - by0),
        (dy, by1 - y0),
    ):
        if not math.isfinite(q):
            continue
        if p == 0.0:
            if q < 0.0:
                return False
        else:
            t = q / p
            if p < 0.0:
                t0 = max(t0, t)
            else:
                t1 = min(t1, t)
            if t0 > t1:
                return False
    return True


def _panel_intersects_open(
    panel: Panel,
    open_x: tuple[float, float] | None,
    open_y: tuple[float, float] | None,
) -> bool:
    """Whether any drawable point or line-curve segment of `panel` intersects
    `(open_x, open_y)` on the panel's drawn scales; point series have no
    segments."""
    xlog = panel.x.log
    ylog = panel.y.log
    bx0 = (
        math.log10(open_x[0])
        if (open_x and xlog)
        else (open_x[0] if open_x else -math.inf)
    )
    bx1 = (
        math.log10(open_x[1])
        if (open_x and xlog)
        else (open_x[1] if open_x else math.inf)
    )
    by0 = (
        math.log10(open_y[0])
        if (open_y and ylog)
        else (open_y[0] if open_y else -math.inf)
    )
    by1 = (
        math.log10(open_y[1])
        if (open_y and ylog)
        else (open_y[1] if open_y else math.inf)
    )

    def place(xv: float, yv: float) -> tuple[float, float] | None:
        if (
            not math.isfinite(xv)
            or not math.isfinite(yv)
            or (xlog and xv <= 0.0)
            or (ylog and yv <= 0.0)
        ):
            return None
        return (math.log10(xv) if xlog else xv, math.log10(yv) if ylog else yv)

    def point_in(px: float, py: float) -> bool:
        return bx0 <= px <= bx1 and by0 <= py <= by1

    for m in panel.markers:
        pt = place(m.x, m.y)
        if pt is not None and point_in(pt[0], pt[1]):
            return True
    for c in panel.curves:
        is_line = c.kind != CurveKind.POINTS
        prev: tuple[float, float] | None = None
        for xv, yv in zip(c.x, c.y):
            pt = place(xv, yv)
            if pt is None:
                prev = None
                continue
            if point_in(pt[0], pt[1]):
                return True
            if is_line and prev is not None:
                if _segment_intersects_box(
                    prev[0], prev[1], pt[0], pt[1], bx0, bx1, by0, by1
                ):
                    return True
            prev = pt
    return False


def _check_placed_markers_in_open(
    panel: Panel,
    panel_index: int,
    placed_on: dict[tuple[int, str], list[tuple[int, str]]],
    side: int,
    low: float,
    high: float,
    unit: str,
    label: str,
    kind: str,
) -> None:
    """Refuses any marker of a result field placed on `panel_index` whose
    coordinate along `side` does not satisfy `low <= coord <= high` exactly."""
    on_x = side == Side.X
    for m in panel.markers:
        if not m.field or (panel_index, m.field) not in placed_on:
            continue
        coord = m.x if on_x else m.y
        if not (low <= coord <= high):
            key = m.key if m.HasField("key") else None
            named = f"{m.field!r}[{key!r}]" if key is not None else f"{m.field!r}"
            raise ValueError(
                f"{kind}'s figure sets {label} ({low}, {high}) {unit}, "
                f"which hides placed marker {named} at {coord} {unit}"
            )


def _check_open_ranges(
    figure: Figure,
    placed_on: dict[tuple[int, str], list[tuple[int, str]]],
    kind: str,
) -> None:
    """Checks `Figure.open_x` and each panel's `open_x` / `open_y`: placement
    with `shared_x`, identical x unit and scale across panels for shared
    `open_x`, finite ordering, positivity on log axes, real intersection with
    drawable panel data, and exact containment of every placed field's marker
    on that panel."""
    shared_ox: tuple[float, float] | None = None
    if figure.HasField("open_x"):
        if not figure.shared_x:
            raise ValueError(f"{kind}'s figure sets open_x without shared_x")
        if not figure.panels:
            raise ValueError(f"{kind}'s figure sets open_x with no panels")
        x0 = figure.panels[0].x
        shared_ox = _valid_open(figure.open_x, x0, "open_x", kind)
        for panel_index, panel in enumerate(figure.panels):
            if panel.x.log != x0.log:
                raise ValueError(
                    f"{kind}'s figure sets open_x with shared_x, but panel "
                    f"{panel_index} x axis scale disagrees with panel 0"
                )
            if panel.x.unit != x0.unit:
                raise ValueError(
                    f"{kind}'s figure sets open_x with shared_x, but panel "
                    f"{panel_index} x unit {panel.x.unit!r} disagrees with "
                    f"panel 0's {x0.unit!r}"
                )
        if not any(
            _panel_intersects_open(panel, shared_ox, None) for panel in figure.panels
        ):
            raise ValueError(
                f"{kind}'s figure sets open_x {shared_ox}, which shows no drawable data"
            )
        for panel_index, panel in enumerate(figure.panels):
            _check_placed_markers_in_open(
                panel,
                panel_index,
                placed_on,
                Side.X,
                shared_ox[0],
                shared_ox[1],
                x0.unit,
                "open_x",
                kind,
            )
    for panel_index, panel in enumerate(figure.panels):
        panel_ox: tuple[float, float] | None = shared_ox
        if panel.HasField("open_x"):
            if figure.shared_x:
                raise ValueError(
                    f"{kind}'s figure sets open_x on panel {panel_index} when "
                    "shared_x is set; set Figure.open_x instead"
                )
            label = f"panel {panel_index} open_x"
            panel_ox = _valid_open(panel.open_x, panel.x, label, kind)
            _check_placed_markers_in_open(
                panel,
                panel_index,
                placed_on,
                Side.X,
                panel_ox[0],
                panel_ox[1],
                panel.x.unit,
                label,
                kind,
            )
        panel_oy: tuple[float, float] | None = None
        if panel.HasField("open_y"):
            label = f"panel {panel_index} open_y"
            panel_oy = _valid_open(panel.open_y, panel.y, label, kind)
            _check_placed_markers_in_open(
                panel,
                panel_index,
                placed_on,
                Side.Y,
                panel_oy[0],
                panel_oy[1],
                panel.y.unit,
                label,
                kind,
            )
        if (panel.HasField("open_x") or panel.HasField("open_y")) and (
            not _panel_intersects_open(panel, panel_ox, panel_oy)
        ):
            raise ValueError(
                f"{kind}'s figure sets panel {panel_index} opening range "
                f"(x={panel_ox}, y={panel_oy}), which shows no drawable data"
            )


def check(figure: Figure, result: Message, kind: str) -> None:
    """Raises ValueError where `figure` names a field path (dot-separated proto
    field names crossing at most one unindexed collection, with optional
    constant decimal indices `[n]` on unnamed repeated fields after it) that
    `result`, a `kind`'s, doesn't hold as a set quantity or non-empty
    collection of set quantities whose units convert to its axis's, or to a
    marker's value's, or a collection member that doesn't exist or is unset, or
    a curve with only one of `collection` and `key`, or `more_collections`
    without them or repeating a collection, or a curve's collection that is no
    collection of `result` or doesn't hold `key`, or a panel or an axis that it
    doesn't have, or gives the value of a field that it places, or places a
    field's marker at a coordinate or explicit value that disagrees with the
    result's quantity beyond float round-trip tolerance, or marks a field on a
    panel that places it on no axis without giving its value, or states an
    invalid opening range or one that misses the panel's data or hides a placed
    field's marker."""
    descriptor = result.DESCRIPTOR
    assert descriptor is not None
    placed = {f.field for f in figure.fields}
    placed_on: dict[tuple[int, str], list[tuple[int, str]]] = {}
    for found in figure.fields:
        resolved = _resolve_path(descriptor, found.field, kind)
        if found.panel >= len(figure.panels):
            raise ValueError(
                f"{kind}'s figure places {found.field} on no panel {found.panel}"
            )
        on = figure.panels[found.panel]
        if found.axis not in (Side.X, Side.Y):
            raise ValueError(f"{kind}'s figure places {found.field} on no axis")
        unit = on.x.unit if found.axis == Side.X else on.y.unit
        values = _placed_values(result, found.field, resolved, kind)
        for value in values:
            try:
                plotted_in(value, unit)
            except ValueError as error:
                raise ValueError(
                    f"{kind}'s figure places {found.field} on an axis in {unit}: "
                    f"{error}"
                ) from error
        placed_on.setdefault((found.panel, found.field), []).append((found.axis, unit))
    for panel_index, panel in enumerate(figure.panels):
        for c in panel.curves:
            has_key = c.HasField("key")
            has_collection = bool(c.collection)
            has_more = len(c.more_collections) > 0
            if has_more and not has_collection:
                raise ValueError(
                    f"{kind}'s figure gives more_collections on curve {c.name!r} "
                    "with no collection"
                )
            if has_more and not has_key:
                raise ValueError(
                    f"{kind}'s figure gives more_collections on curve {c.name!r} "
                    "with no key"
                )
            if has_key and not has_collection:
                raise ValueError(
                    f"{kind}'s figure gives key {c.key!r} on curve {c.name!r} "
                    "with no collection"
                )
            if has_collection and not has_key:
                raise ValueError(
                    f"{kind}'s figure gives collection {c.collection!r} on curve "
                    f"{c.name!r} with no key"
                )
            if has_key and has_collection:
                seen: set[str] = set()
                for col_path in (c.collection, *c.more_collections):
                    if col_path in seen:
                        raise ValueError(
                            f"{kind}'s figure repeats collection {col_path!r} on "
                            f"curve {c.name!r}"
                        )
                    seen.add(col_path)
                    prefix, collection = _resolve_collection(descriptor, col_path, kind)
                    parent = _walk_messages(
                        result,
                        prefix,
                        f"{kind}'s figure names {col_path!r}, "
                        "which its result leaves unset",
                    )
                    _collection_item(parent, col_path, collection, c.key, kind)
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
            resolved = _resolve_path(descriptor, m.field, kind)
            target = _member(result, m.field, resolved, key, kind)
            named = f"{m.field!r}[{key!r}]" if key is not None else f"{m.field!r}"
            if m.HasField("value"):
                try:
                    expected = plotted_in(target, m.unit)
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
                expected = plotted_in(target, axis_unit)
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
    _check_open_ranges(figure, placed_on, kind)
