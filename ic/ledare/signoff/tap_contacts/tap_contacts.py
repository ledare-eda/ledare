"""The tap contacts' check of a finished cell: the contacts of each region's
taps against the channels in it, in the sign-off report's findings
(ic/ledare/docs/proposals/done/signoff.md, "Guidelines with a figure").

GF180MCU's LU.7 asks that the "total equivalent contact area to the channel
area generating substrate current (Poly2 intersecting COMP)" be more than
3 %. The check holds it in each region, as the user decided on 2026-10-30:
each n-well, the n-wells that touch among it, its well taps' contacts against
the channels in it, and the substrate, its substrate taps' contacts against
the channels outside n-wells, as the current that a region's channels
generate is collected by its own taps. It reads the cell flat, as the tap
distance does (signoff/tap_distance/tap_distance.py), so that every tap
counts: the rows' tap
rows, resistors' taps and `substrate_tap`, its own and its children's. A
region and a tap's contacts are layout/taps/taps.py's (`Drawing`,
`Distances.region`); a
channel is a finger's (`fingers.Finger.channel`), every poly over diffusion,
a dummy's too, as the guideline's words count them.

An item is a region: "substrate", or an n-well by the first of the devices
in it, in the order of their names' letters and numbers, as the tap distance
names a device ("n-well of M7", "n-well of XC:M3"), and where two n-wells'
first device is one, by its place among them too ("n-well of M7 (2 of 2)").
Its value is the contacts' area as a percentage of the channels', against
the figure's, which they must exceed (`at_least`): so its ratio is the
figure's to the value, above 1 where it falls short, as every figure's is,
and at 1 too, infinite for a region with channels and no tap. Each region
that falls short is a finding, worst first, or, where none does, the one
that comes nearest; or, where the figure is Ledare's estimate, every
region, worst first, so that its test can hold each to a block's own
figure in the estimate's place. The
descriptor's answer says what it holds a region to: its figure (`limits`);
a hazard that a deck answers is DRC's, and one that is unchecked the report
lists without a finding."""

from __future__ import annotations

import math
import re
from collections import defaultdict
from collections.abc import Mapping, Sequence
from dataclasses import dataclass, field

from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout import fingers as fingers_lib
from ic.ledare.layout.cell import Cell
from ic.ledare.layout.taps import taps
from ic.ledare.pdk import signoff_pb2
from ic.ledare.signoff import report_pb2
from ic.ledare.signoff.tap_distance import tap_distance

HAZARD = "tap_contacts"

# How the item of the substrate reads, and how an n-well's begins.
SUBSTRATE = "substrate"
N_WELL = "n-well of "


@dataclass
class _Region:
    """What a region holds: its taps' contacts and its channels, in nm^2,
    its devices by their items, and the extent of its channels."""

    contacts: int = 0
    contact_area: int = 0
    channel_area: int = 0
    devices: set[str] = field(default_factory=set)
    x0: float = math.inf
    y0: float = math.inf
    x1: float = -math.inf
    y1: float = -math.inf


def findings(
    cell: Cell,
    package: circuit_pb2.Package,
    hazard: signoff_pb2.TapContacts,
    *,
    fingers: Sequence[fingers_lib.Finger] | None = None,
    distances: taps.Distances | None = None,
    every: bool = False,
) -> list[report_pb2.SignoffFinding]:
    """The tap contacts' findings of finished `cell`, whose modules `package`
    has: each region whose taps' contacts fall short of the PDK's figure
    against its channels, at it too, as the figure is what they must exceed,
    worst first, or, where none does, the one that comes nearest, or, with
    `every`, as where the figure is Ledare's estimate, every region; none where
    the PDK doesn't answer the hazard by its figure, or the cell has no
    transistor. The cell's `fingers` and its taps' `distances` are found
    where they aren't given, as the sign-off checks' action gives those that
    the tap distance reads too. Raises a FingerError where its fingers can't
    be recognised."""
    if hazard.WhichOneof("answer") != "limits":
        return []
    found = fingers_lib.fingers(cell, package) if fingers is None else fingers
    if not found:
        return []
    if distances is None:
        distances = taps.Distances(taps.Drawing.of(s for _, s in cell.flat()))
    regions: dict[int | None, _Region] = defaultdict(_Region)
    for contact in distances.drawing.contacts:
        region = regions[distances.region(contact)]
        region.contacts += 1
        region.contact_area += contact.area
    for finger in found:
        region = regions[distances.region(finger.channel)]
        region.channel_area += finger.channel.area
        region.devices.add(tap_distance.item(finger))
        c = finger.channel
        region.x0, region.y0 = min(region.x0, c.x0), min(region.y0, c.y0)
        region.x1, region.y1 = max(region.x1, c.x1), max(region.y1, c.y1)
    held = {key: region for key, region in regions.items() if region.channel_area}
    names = _names(held)
    figure = hazard.limits.at_least_fraction
    measured = [
        _finding(names[key], key, region, figure, hazard)
        for key, region in held.items()
    ]
    measured.sort(key=lambda f: (-f.ratio, f.item))
    if every:
        return measured
    falling = [f for f in measured if f.ratio >= 1]
    return falling or measured[:1]


def _names(regions: Mapping[int | None, _Region]) -> dict[int | None, str]:
    """Each region's item: the substrate's, and each n-well's by the first of
    its devices, in the order of their names' letters and numbers; where
    several n-wells' first device is one, as a device's fingers in two wells
    can be, each also by its place among them from the bottom left, "n-well
    of M7 (2 of 2)", so that no two regions are one item."""
    names: dict[int | None, str] = {}
    by_first: dict[str, list[int]] = defaultdict(list)
    for key, region in regions.items():
        if key is None:
            names[key] = SUBSTRATE
        else:
            by_first[min(region.devices, key=_natural)].append(key)
    for first, keys in by_first.items():
        keys.sort(key=lambda k: (regions[k].y0, regions[k].x0))
        for k, key in enumerate(keys, 1):
            suffix = f" ({k} of {len(keys)})" if len(keys) > 1 else ""
            names[key] = f"{N_WELL}{first}{suffix}"
    return names


def _natural(item: str) -> list[tuple[int, str]]:
    """An item's order among items: its numbers by value, so that M9 comes
    before M10."""
    return [
        (int(part), "") if part.isdigit() else (-1, part)
        for part in re.split(r"(\d+)", item)
        if part
    ]


def _finding(
    item: str,
    key: int | None,
    region: _Region,
    figure: float,
    hazard: signoff_pb2.TapContacts,
) -> report_pb2.SignoffFinding:
    """The finding of `region`, `item`, the substrate where `key` is None,
    against `figure`, a fraction of its channels' area."""
    fraction = region.contact_area / region.channel_area
    finding = report_pb2.SignoffFinding(
        hazard=HAZARD,
        item=item,
        value=fraction * 100,
        limit=figure * 100,
        ratio=figure / fraction if fraction else math.inf,
        unit="%",
        at_least=True,
        source=hazard.source,
        guideline=hazard.guideline,
        context=(
            f"{region.contacts} contact{'' if region.contacts == 1 else 's'} of "
            f"{region.contact_area / 1e6:.4g} um^2 on its taps, against "
            f"{region.channel_area / 1e6:.4g} um^2 of channels"
        ),
    )
    if key is not None:
        finding.x_um = (region.x0 + region.x1) / 2000
        finding.y_um = (region.y0 + region.y1) / 2000
    return finding
