"""The rows as planned, the values that the rows' crate plans
(rows/planning.rs's `plan`) and the placement's result carries: a row of
transistors (`MosRow`), which a placed row keeps (`NativeRow.plan`) and a
cell records for sign-off to draw again (`redrawing.row`).

Rows are bottom up: row 0 is the last row declared. A transistor row
holds its groups left to right, each some fingers of one device
(`mos.Group`), turned to share diffusion with its neighbours; a mirrored
row holds its left half's groups, and its right half's as the left half's
images, in the same order and turned the same way, which the rows draw and
mirror (rows/building.rs's `build_mos`). Its `up` is which way its
declaration turns it (`Transistors.sd`): sources and drains up (True) or
down. Its `dummies` are its declaration's (`Transistors.dummies`): dummy
fingers at each of its outer ends, their gates on the row's bulk (`bulk`).
Its `marks` are its declaration's between its groups (a mirrored row's left
half's, which its right half's mirror).

Its data is in both languages, the crate's marked struct's too
(decisions/layout_library.md, "A value type's data may be in both
languages, ...").
"""

from __future__ import annotations

from dataclasses import dataclass, field

from ic.ledare.layout.devices import mos
from ic.ledare.layout.rows.declarations import Source


@dataclass
class MosRow:
    # Where the row was declared, for errors: "ota_layout.py:27", or a
    # test's picture's "line 4".
    source: Source
    # The groups of the row, or of its left half if it is symmetric.
    groups: list[mos.Group]
    symmetric: bool
    # For a symmetric row, the groups of its right half before mirroring:
    # the left half's images, turned the same way.
    images: list[mos.Group] = field(default_factory=list)
    # Sources and drains up (True) or down.
    up: bool = True
    # Dummy fingers at each outer end (see `mos.mos_row`).
    dummies: int = 0
    # A tap butted against each outer end, whose region is on the bulk
    # (see `mos.mos_row`).
    butted: bool = False
    # The marks between the groups (`mos.MARKS`), one fewer than the
    # groups, or none, which is no mark anywhere; a mirrored row's right
    # half's are the same, between its images.
    marks: tuple[str, ...] = ()

    @property
    def bulk(self) -> str:
        """The bulk net of the row's transistors."""
        return self.groups[0].mosfet.b
