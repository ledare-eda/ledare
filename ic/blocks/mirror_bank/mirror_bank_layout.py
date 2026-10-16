"""Layout generator for the mirror bank."""

from __future__ import annotations

from ic.blocks.mirror_bank.mirror_bank import mirror_bank
from ic.blocks.mirror_bank.mirror_bank_pb2 import MirrorBankParams
from ic.ledare.layout.layout import Layout, layout, tap


@layout(schematic=mirror_bank)
def mirror_bank_layout(p: MirrorBankParams, layout: Layout) -> None:
    """The 18 units of the reference and the outputs in a common-centroid
    array of six rows of three, each unit two fingers sharing their drain,
    so that every transistor's centroid is the middle of the array, in
    both directions; see README.md.

    Each place in the rows is one finger, so a unit is two names: the
    units in the middle of a row are split by the axis, a finger on each
    side, and a device's fingers are split evenly between its places. The
    reference M0 is in the middle of the array, the unit outputs M1 and M2
    on either side of it, crossed, and M3 and M4 around them. A dummy
    finger at each end of every row gives the units at the ends the same
    neighbours as the others. A tap row between every two rows ties their
    bulk, and gives each row a tap on one side and a row on the other.
    """
    layout.rows(
        tap("vss"),
        "MD M4 M4 M4 | M4 M4 M4 MD",
        "MD M3 M3 M4 | M4 M3 M3 MD",
        tap("vss"),
        "MD M1 M1 M0 | M0 M2 M2 MD",
        "MD M2 M2 M0 | M0 M1 M1 MD",
        tap("vss"),
        "MD M3 M3 M4 | M4 M3 M3 MD",
        "MD M4 M4 M4 | M4 M4 M4 MD",
        tap("vss"),
    )
