"""Mirror images in a symmetric layout: of devices (`images`) and nets
(`mirror_map`), from a plan's rows; and the parts of nets that the router
routes (`Seg`, from `plan`): on each side of the axis apart for nets in
`split_nets`, which cross their images if those are split too
(`crossing_nets`), in the channel that the plan's crossing names.

The axis is x = 0, and the mirror image of a point at x is at -x.

`mirror_map` maps each device of a mirrored row to its image (the device
at the mirrored place, or itself on the axis), checked to be of one size,
and each net to its image: the net that its terminals' images are on. A
net whose terminals mirror to more than one net (a current mirror's gates,
whose diode is on one side) has no image, and neither have the nets it
would mirror to. So a net with an image has one, and is its image's image;
a net on the axis, such as a tail's or the supply, is its own image. The
nets of mirrored rows without an image are the lost nets
(`planning.lost_nets`, from the planned rows), which the description lists
as not mirrored. Their straps go where their terminals are, but where it
can, the router places their columns and tracks so that the nets with
images keep surroundings that are mirror images: two lost nets that a plan
pairs as twins (the generator pairs those that the rows map only to each
other, such as a current-mirror load's diode node and output:
`generating.twin_nets`) have columns placed as mirror images' are, at x
and -x, both spanning what either joins, and tracks made mirror images of
each other where they can share an index. Other lost nets' columns go
where their terminals are; their tracks, and twins' that can't share an
index, it makes their own mirror images, and where their straps in the
channel all come from one row, beside those of nets with images rather
than among them, as far as the straps allow (see `generating`).
Nets only in rows that aren't mirrored aren't in the map; in a symmetric
layout, the router takes them for their own images, with columns on the
axis or in pairs either side of it.

The router routes segments of nets (`Seg`), each with its own tracks and
columns: a net's part is "" for the whole net. A split net, one with
terminals on both sides of the axis whose image is another net (the
outputs of a cross-coupled latch), is routed on each side apart, "L" from
its terminals left of the axis and "R" from the others, each to a column
on its side. If its image is split too, the two cross each other in the
channel that the plan's crossing names, by default the channel above the
rows (see `crossing`); if not, because its image's terminals are on one
side only, a track of its own in the channel above the rows, "X", joins
its two columns. A segment's mirror image (`mates`) is its net's image's
segment on the other side: "L" and "R" swap, and "" and "X" stay. The
rows' description (`drawing`) also labels the four tracks on which two
split nets cross each other with both nets' "X": there too, it is where a
net crosses the axis, though the router has no such segment.

A plan's shields and spacings hold for the mirror images of their nets
too: shielding `outn` shields `outp`, by the shield net's image
(`shield_map`), and spacing `outn` from `inp` spaces `outp` from `inn`
(`spacing_pairs`). The routing keeps both, and `techniques` checks them.
"""

from __future__ import annotations

from collections import defaultdict
from collections.abc import Collection, Iterable, Mapping, Sequence

from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout.rows.plan import (
    CellRow,
    Part,
    PartialRow,
    RowsError,
    Seg,
    Shield,
    Spacing,
    Transistors,
    cell_of,
    located,
)


def images(rows: Sequence[PartialRow]) -> dict[str, tuple[str, int]]:
    """Each device in a mirrored row of `rows` (a plan's, or a partial
    plan's, whose crossings' places it passes over), its mirror image under
    the axis (the device itself if it is on the axis), and the number among
    the cell's rows (`cell_of`) of the first row that mirrors it. Halves of
    different lengths are an error, after the row's source, as a picture's
    are, not names left out."""
    found: dict[str, tuple[str, int]] = {}
    for k, row in enumerate(cell_of(rows)):
        if not isinstance(row, Transistors) or row.right is None:
            continue
        if len(row.left) != len(row.right):
            raise RowsError(
                located(
                    row.source,
                    "the two sides of `|` must have as many names "
                    f"({len(row.left)} and {len(row.right)})",
                )
            )
        for a, b in zip(row.left, reversed(row.right), strict=True):
            for x, y in ((a, b), (b, a)):
                known, _ = found.setdefault(x, (y, k))
                if known != y:
                    raise RowsError(
                        located(row.source, f"{x} is mirrored to both {known} and {y}")
                    )
    return found


def mirror_map(
    rows: Sequence[CellRow], devices: Mapping[str, circuit_pb2.Mosfet]
) -> tuple[dict[str, str], dict[str, str]]:
    """The device and net images under the axis, from the mirrored rows of
    the cell's `rows`."""
    device_image = {device: image for device, (image, _) in images(rows).items()}
    for name in device_image:
        if name not in devices:
            raise RowsError(f"{name} is not a MOSFET of the schematic")
    candidates: dict[str, set[str]] = defaultdict(set)
    for a, b in sorted(device_image.items()):
        ma, mb = devices[a], devices[b]
        size = (ma.cell, ma.finger_width_nm, ma.length_nm, ma.fingers, ma.multiplier)
        other = (mb.cell, mb.finger_width_nm, mb.length_nm, mb.fingers, mb.multiplier)
        if size != other:
            raise RowsError(f"{a} and {b} are mirror images but differ in size")
        for terminal in ("d", "g", "s", "b"):
            candidates[getattr(ma, terminal)].add(getattr(mb, terminal))
    # A net whose terminals mirror to more than one net (a current mirror's
    # gates, whose diode is on one side) has no image, and neither have the
    # nets it would mirror to: they are routed as they come.
    lost = {net for net, images in candidates.items() if len(images) > 1}
    for net in list(lost):
        lost |= candidates[net]
    net_image = {
        net: images.pop()
        for net, images in candidates.items()
        if net not in lost and not images & lost
    }
    return device_image, net_image


def split_nets(
    terminals: Iterable[tuple[str, int]], image: Mapping[str, str], symmetric: bool
) -> set[str]:
    """The nets routed on each side of the axis apart, of `terminals` (the
    net and x of each terminal whose strap goes to a track), in a
    `symmetric` layout: those with terminals on both sides whose image is
    another net. A terminal on the axis is on neither side: the gates of a
    row that isn't mirrored but centred, such as a current mirror's whose
    diode is on one side, are reached from either."""
    found: dict[str, set[bool]] = defaultdict(set)
    for net, x in terminals:
        if x != 0:
            found[net].add(x < 0)
    return {
        net
        for net, halves in found.items()
        if symmetric and len(halves) == 2 and image.get(net, net) != net
    }


def crossing_nets(split: Collection[str], image: Mapping[str, str]) -> set[str]:
    """The nets of `split` whose images are split too: each crosses its
    image, in the channel that the plan's crossing names."""
    return {net for net in split if image[net] in split}


def seg(split: Collection[str], net: str, x: int) -> Seg:
    """The segment of `net` that a terminal at `x` is on: its side's, if
    the net is in `split`, routed on each side apart."""
    if net in split:
        return Seg(net, "L" if x < 0 else "R")
    return Seg(net)


# The part of a segment's mirror image: the other side's, if it is a side.
_OTHER_SIDE: Mapping[str, Part] = {"L": "R", "R": "L"}


def mates(segments: Iterable[Seg], image: Mapping[str, str]) -> dict[Seg, Seg]:
    """The mirror image of each of `segments` that isn't its own, for nets
    mapped by `image` (any other net is its own image). A segment that isn't
    in the result is its own image."""
    found: dict[Seg, Seg] = {}
    for s in segments:
        other = Seg(image.get(s.net, s.net), _OTHER_SIDE.get(s.part, s.part))
        if other != s:
            found[s] = other
    return found


def shield_map(shields: Sequence[Shield], mates: Mapping[Seg, Seg]) -> dict[str, str]:
    """Shielded nets, including routing images/twins, and their shield nets."""
    image = {s.net: other.net for s, other in mates.items()}
    result: dict[str, str] = {}
    for shield in shields:
        for net, by in (
            (shield.net, shield.by),
            (image.get(shield.net, shield.net), image.get(shield.by, shield.by)),
        ):
            if net in result and result[net] != by:
                raise RowsError(
                    f"{net} has conflicting shields: {result[net]} and {by}"
                )
            result[net] = by
    return result


def spacing_pairs(
    spacings: Sequence[Spacing], mates: Mapping[Seg, Seg]
) -> dict[tuple[str, str], int]:
    """Unordered net pairs and their strongest bound, including joint images.

    Expand each pair simultaneously, rather than independently closing each
    set: spacing outn from inp also spaces outp from inn, not outn from inn.
    """
    image = {s.net: other.net for s, other in mates.items()}
    result: dict[tuple[str, str], int] = {}
    for spacing in spacings:
        for a in spacing.a:
            for b in spacing.b:
                for first, second in ((a, b), (image.get(a, a), image.get(b, b))):
                    key = (min(first, second), max(first, second))
                    result[key] = max(result.get(key, 0), spacing.pitches)
    return result
