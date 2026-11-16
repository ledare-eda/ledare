"""The connections that cuts make, each between a piece of the conductor
below and one above, which the redundant cuts' check reads
(signoff/redundant_cuts/redundant_cuts.py) and the lowering makes room for
a second cut at (`connections`; decisions/verification.md, "The redundant
cuts hold every connection to two cuts ..."; decisions/authored_routing.md,
"The lowering makes room for a second cut at every via ..."); and the
pieces that a layer's shapes make (`pieces`), which the matched cuts' check
reads too. The crate `cut_connections` (cut_connections.rs) finds them,
which this module calls through ic.ledare.layout._core. Apart from where
the lowering draws cuts (cut_room.py), so that the checks read the
connections as the lowering does without depending on it."""

from __future__ import annotations

from collections.abc import Mapping, Sequence

from ic.ledare.layout import _core
from ic.ledare.layout.geometry import Rect


def pieces(rects: Sequence[Rect], nets: Sequence[str]) -> list[int]:
    """Which piece of `rects`, one layer's, each is in: the rectangles of
    one net, `nets`' each, that touch or overlap, joined; a piece by the
    index of its first. A shape without a net, a channel's, joins none, as
    a source and a drain on either side of a gate are no conductor."""
    return _core.cut_pieces(rects, nets)


def connections(
    cuts: Sequence[Rect],
    lows: Mapping[str, Sequence[tuple[Rect, str]]],
    highs: Sequence[tuple[Rect, str]],
) -> list[tuple[str, list[int]]]:
    """The connections that `cuts`, of one layer, make: each a piece of a
    conductor below, of `lows`' layers, the first in their order that holds
    the cut, and one of the conductor above, `highs`, each the shapes of
    one net, with its net, that touch (`pieces`), with the cuts between
    them, by index into `cuts`, as the redundant cuts' check reads them and
    the lowering finds the vias that make one alone; each with the layer
    below, in the order that their first cuts come. A cut that lands on no
    conductor below or above is in none."""
    return _core.cut_connections(cuts, lows, highs)
