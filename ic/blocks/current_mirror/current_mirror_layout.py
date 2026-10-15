"""Layout generator for the NMOS current mirror."""

from __future__ import annotations

from ic.blocks.current_mirror.current_mirror import current_mirror
from ic.blocks.current_mirror.current_mirror_pb2 import CurrentMirrorParams
from ic.ledare.layout.layout import Layout, layout


@layout(schematic=current_mirror)
def current_mirror_layout(p: CurrentMirrorParams, layout: Layout) -> None:
    """Both transistors in one row above the substrate tap, the output
    transistor's fingers split in two around the input transistor's, so
    that both have their centre in the middle of the row: a gradient across
    the row (of threshold voltage or oxide thickness) then changes both
    alike, and the ratio doesn't move. The groups share their sources.
    """
    layout.rows(
        """
        M2 M1 M2
        tap vss
        """
    )
