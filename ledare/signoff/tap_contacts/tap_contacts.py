"""The tap contacts' check of a finished cell: the contacts of each region's
taps against the channels in it, in the sign-off report's findings
(docs/proposals/done/signoff.md, "Guidelines with a figure").

GF180MCU's LU.7 asks that the "total equivalent contact area to the channel
area generating substrate current (Poly2 intersecting COMP)" be more than
3 %. The check holds it in each region, as the user decided on 2026-10-30:
each n-well, the n-wells that touch among it, its well taps' contacts against
the channels in it, and the substrate, its substrate taps' contacts against
the channels outside n-wells, as the current that a region's channels
generate is collected by its own taps. It reads the cell flat, as the tap
distance does (signoff/tap_distance/tap_distance.py), so that every tap
counts: the rows' tap
rows and resistors' taps, its own and its children's. A
region and a tap's contacts are layout/rows/taps/taps.py's (`Drawing`,
`Distances.region`); a
channel is a finger's (`fingers.Finger.channel`), every poly over diffusion,
a dummy's too, as the guideline's words count them.

An item is a region: "substrate", or an n-well by the first of the devices
in it, in the order of their names' letters and numbers, as the tap distance
names a device ("n-well of M7", "n-well of XC:M3"), and where two n-wells'
first device is one, by its place among them too ("n-well of M7 (2 of 2)");
of devices alike in that order ("M1", "M01"), the first by name.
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
lists without a finding.

The check is the crate `tap_contacts`' (tap_contacts.rs), which this module
calls through the sign-off report's extension, `ledare.signoff._report`,
the fingers and the taps' drawing as plain data and the answer as its
bytes (proposals/layout_in_rust.md, step 15b)."""

from __future__ import annotations

from collections.abc import Sequence

from ledare.circuit import circuit_pb2
from ledare.layout import fingers as fingers_lib
from ledare.layout.cell import Cell
from ledare.layout.rows.taps import taps
from ledare.pdk import signoff_pb2
from ledare.signoff import _report, report_pb2
from ledare.signoff.cell_tree import rect
from ledare.signoff.messages import serialized

HAZARD = "tap_contacts"

# How the item of the substrate reads, and how an n-well's begins.
SUBSTRATE = "substrate"
N_WELL = "n-well of "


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
    # Each contact's region, then each channel's, as the Python before the
    # crate read them, of the cell's own `distances`.
    contacts = [(rect(c), distances.region(c)) for c in distances.drawing.contacts]
    channels = [
        (f.path, f.device, rect(f.channel), distances.region(f.channel)) for f in found
    ]
    out = _report.tap_contacts_findings(
        channels,
        contacts,
        serialized(hazard, signoff_pb2.TapContacts, "limits"),
        every,
    )
    return [report_pb2.SignoffFinding.FromString(f) for f in out]
