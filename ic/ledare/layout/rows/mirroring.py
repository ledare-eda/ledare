"""Mirror images in a symmetric layout: of devices (`images`) and nets
(`mirror_map`), from the rows of transistors.

The axis is x = 0, and the mirror image of a point at x is at -x.

`mirror_map` maps each device of a mirrored row to its image (the device
at the mirrored place, or itself on the axis), checked to be of one size,
and each net to its image: the net that its terminals' images are on. A
net whose terminals mirror to more than one net (a current mirror's gates,
whose diode is on one side) has no image, and neither have the nets it
would mirror to. So a net with an image has one, and is its image's image;
a net on the axis, such as a tail's or the supply, is its own image. The
nets of mirrored rows without an image are lost nets. Nets only in rows
that aren't mirrored aren't in the map.
"""

from __future__ import annotations

from collections import defaultdict
from collections.abc import Mapping, Sequence

from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout.rows.declarations import CellRow, RowsError, Transistors, located


def images(rows: Sequence[CellRow]) -> dict[str, tuple[str, int]]:
    """Each device in a mirrored row of `rows`, its mirror image under the
    axis (the device itself if it is on the axis), and the number among
    `rows` of the first row that mirrors it. Halves of different lengths
    are an error, after the row's source, not names left out."""
    found: dict[str, tuple[str, int]] = {}
    for k, row in enumerate(rows):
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
