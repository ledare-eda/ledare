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

The images are the rows' crate's (rows/mirroring.rs), which this calls.
"""

from __future__ import annotations

from collections.abc import Mapping, Sequence

from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout.rows.declarations import CellRow, crate


def images(rows: Sequence[CellRow]) -> dict[str, tuple[str, int]]:
    """Each device in a mirrored row of `rows`, its mirror image under the
    axis (the device itself if it is on the axis), and the number among
    `rows` of the first row that mirrors it. Halves of different lengths
    are an error, after the row's source, not names left out."""
    return dict(crate.images(rows))


def mirror_map(
    rows: Sequence[CellRow], devices: Mapping[str, circuit_pb2.Mosfet]
) -> tuple[dict[str, str], dict[str, str]]:
    """The device and net images under the axis, from the mirrored rows of
    the cell's `rows`."""
    device_image, net_image = crate.mirror_map(rows, devices)
    return dict(device_image), dict(net_image)
