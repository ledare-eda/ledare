"""Primitives drawn from a PDK's rules: arrays of contacts and vias, the
metal around them, and stacks of vias from one conductor up to another.

Each function returns shapes; it adds nothing to a cell itself. They are
drawn in Rust, by the crate `devices` (primitives.rs), which this module
calls through ic.ledare.layout._core with the rules that its `Tech` holds
(proposals/done/rows_in_rust.md, step 7): it converts the arguments and makes
Python's values of what the Rust returns.
"""

from __future__ import annotations

from collections.abc import Collection, Mapping, Sequence

from ic.ledare.layout import _core
from ic.ledare.layout.cell import Shape
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.tech import Tech


def cut_count(tech: Tech, cut: str, length: int) -> int:
    """How many cuts fit in a row `length` long (at least one)."""
    return _core.cut_count(tech._core, cut, length)


def ring_space(tech: Tech, contact_rows: int) -> int | None:
    """The space that a guard ring's column of `contact_rows` rows of
    contacts keeps between its contacts and from its tap rows', both ways:
    the array's, where the PDK has an array rule (GF180MCU's CO.2b) and the
    rows are as many as an array counts, as the column's contacts and its
    tap rows' may form one array as the PDK's deck reads one; else None,
    the contacts' own space."""
    return _core.ring_space(tech._core, contact_rows)


def ring_gap(tech: Tech, contact_rows: int) -> int:
    """The space that a guard ring's column of `contact_rows` rows of
    contacts keeps from its tap rows' contacts: the array's
    (`ring_space`) or the contacts' own; or, where the PDK says how its
    decks read contacts as one array (`Cut.array_reach_nm`), a grid step
    past that reach, which keeps the column's contacts and the tap rows'
    apart as two (GF180MCU's CO.2b)."""
    return _core.ring_gap(tech._core, contact_rows)


def cuts(
    tech: Tech, cut: str, region: Rect, net: str, space: int | None = None
) -> list[Shape]:
    """The largest array of cuts that fits in `region`, centred in it. At
    least one cut, centred, even if `region` is smaller than a cut. An
    array as long both ways as the cut's `array_cuts` keeps its cuts its
    `array_space_nm` apart, where the PDK has that rule (GF180MCU's V*.2b),
    which may fit fewer. Given `space`, the cuts keep it both ways, however
    many fit: a guard ring's column keeps an array's space where its cuts
    may join its tap rows' in one (`mos.tap_row`'s `array_across`)."""
    return [
        Shape(cut, Rect(*rect), net)
        for rect in _core.cuts(tech._core, cut, region, space)
    ]


def enclose(
    tech: Tech,
    layer: str,
    inner: list[Shape],
    horizontal: bool | None = None,
    area: bool = True,
) -> Rect:
    """The smallest rectangle on `layer` that encloses `inner` (cuts) as the
    rules require, and is at least `layer`'s minimum width and, if `area`,
    its minimum area.

    The larger "end" enclosure is on the left and right if `horizontal`, at
    the top and bottom if not; by default, at the ends of the longer side.
    """
    return Rect(*_core.enclose(tech._core, layer, inner, horizontal, area))


def at_least(
    tech: Tech, layer: str, rect: Rect, horizontal: bool = True, area: bool = True
) -> Rect:
    """`rect`, grown about its centre to `layer`'s minimum width and (if
    `area`) area: the area by lengthening it along x if `horizontal`, along
    y if not."""
    return Rect(*_core.at_least(tech._core, layer, rect, horizontal, area))


def via(
    tech: Tech,
    bottom: str,
    top: str,
    x: int,
    y: int,
    net: str,
    horizontal: dict[str, bool] | None = None,
    landed: Collection[str] = (),
    regions: Mapping[str, Rect] | None = None,
    around: Mapping[str, Mapping[str, int]] | None = None,
    centers: Mapping[str, tuple[int, int]] | None = None,
) -> list[Shape]:
    """A stack of cuts at (x, y) from conductor `bottom` up to `top`, with a
    pad on every conductor from `bottom` to `top`. If `bottom` is diffusion
    or poly, it has no pad: the caller draws it. Each cut is single, but
    for those that `regions` gives, by the cut's name, a region about
    (x, y) that its pads may fill on both its layers: there it is the
    largest array (`cuts`) whose pads, enclosing it as the rules require
    and as `around` asks, stay within the region (`array_inset`), or one
    cut where none bigger does. `around` gives, by a cut's name and a
    conductor's, how far that conductor's pad encloses the cut on every
    side at least, on the grid, as the PDK asks for a matched device's cuts
    (`Tech.matched_enclosure`).

    `horizontal` says, by conductor, whether its pad's long side (its end
    enclosure) runs along x; by default along y on odd metals ("m1", "m3")
    and along x on even ones, as wires usually run. Pads on the conductors
    in `landed` are on larger shapes of the net (wires), so they needn't
    have the conductor's minimum area themselves.
    """
    drawn = _core.via(
        tech._core, bottom, top, x, y, horizontal, landed, regions, around, centers
    )
    return [Shape(layer, Rect(x0, y0, x1, y1), net) for layer, x0, y0, x1, y1 in drawn]


def row_regions(
    tech: Tech,
    bottom: str,
    top: str,
    cuts: int,
    along: str = "x",
    around: Mapping[str, Mapping[str, int]] | None = None,
) -> dict[str, Rect]:
    """For `via`'s `regions`: each cut of the stack from `bottom` up to
    `top` as `cuts` cuts in a row about the via's point, along `along`, "x"
    or "y", the region that their pads hold them in by `array_inset`. Empty
    for one cut."""
    found = _core.row_regions(tech._core, bottom, top, cuts, along, around)
    return {cut: Rect(*rect) for cut, rect in found}


def array_inset(
    tech: Tech,
    cut: str,
    layers: Sequence[str],
    around: Mapping[str, int] | None = None,
) -> int:
    """How far an array of `cut`'s cuts stands within the region that its
    pads may fill (`via`'s `regions`): the most, over the conductors
    `layers` that it joins, of their end enclosure of it, or of the figure
    that `around` gives by conductor, on the grid, where that is more, as
    the PDK asks for a matched device's cuts (`Tech.matched_enclosure`)."""
    return _core.array_inset(tech._core, cut, layers, around)


def _default_horizontal(tech: Tech, layer: str) -> bool:
    """Whether a pad on `layer` runs along x by default: on even metals,
    as wires usually run (`via`'s `horizontal`)."""
    return _core.default_horizontal(tech._core, layer)


def via_pad(tech: Tech, layer: str, cut: str, horizontal: bool) -> Rect:
    """The pad on conductor `layer` around one `cut` in a wire, centred on
    the origin."""
    return Rect(*_core.via_pad(tech._core, layer, cut, horizontal))
