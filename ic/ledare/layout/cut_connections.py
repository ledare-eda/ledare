"""The connections that cuts make, each between a piece of the conductor
below and one above, which the redundant cuts' check reads
(signoff/redundant_cuts/redundant_cuts.py) and the lowering makes room for
a second cut at (`connections`; decisions/verification.md, "The redundant
cuts hold every connection to two cuts ..."; decisions/authored_routing.md,
"The lowering makes room for a second cut at every via ..."); and the
pieces that a layer's shapes make (`pieces`), which the matched cuts' check
reads too. Apart from where the lowering draws cuts (cut_room.py), so that
the checks read the connections as the lowering does without depending on
it."""

from __future__ import annotations

from collections import defaultdict
from collections.abc import Iterator, Mapping, Sequence

from ic.ledare.layout.geometry import Rect

# The side of the squares of the index that finds shapes near a place, in
# nm: about a cut's pitch and a wire's width, so that a query reads few.
_BUCKET_NM = 2000


class Index:
    """The rectangles of a layer by the squares of a grid that they touch,
    to find those near a place."""

    def __init__(self, rects: Sequence[Rect]) -> None:
        self.rects = rects
        self._buckets: dict[tuple[int, int], list[int]] = defaultdict(list)
        for i, r in enumerate(rects):
            for key in self._keys(r):
                self._buckets[key].append(i)

    @staticmethod
    def _keys(r: Rect) -> Iterator[tuple[int, int]]:
        for ix in range(r.x0 // _BUCKET_NM, r.x1 // _BUCKET_NM + 1):
            for iy in range(r.y0 // _BUCKET_NM, r.y1 // _BUCKET_NM + 1):
                yield ix, iy

    def near(self, r: Rect) -> list[int]:
        """The rectangles that touch or overlap `r`, or come near it, by
        index, each once."""
        found = {i for key in self._keys(r) for i in self._buckets.get(key, [])}
        return sorted(found)


def pieces(rects: Sequence[Rect], nets: Sequence[str]) -> list[int]:
    """Which piece of `rects`, one layer's, each is in: the rectangles of
    one net, `nets`' each, that touch or overlap, joined; a piece by the
    index of its first. A shape without a net, a channel's, joins none, as
    a source and a drain on either side of a gate are no conductor."""
    parent = list(range(len(rects)))

    def root(i: int) -> int:
        while parent[i] != i:
            parent[i] = parent[parent[i]]
            i = parent[i]
        return i

    index = Index(rects)
    for i, r in enumerate(rects):
        if not nets[i]:
            continue
        for j in index.near(r):
            if j < i and nets[j] == nets[i] and r.touches(rects[j]):
                a, b = root(i), root(j)
                if a != b:
                    parent[max(a, b)] = min(a, b)
    return [root(i) for i in range(len(rects))]


def connections(
    cuts: Sequence[Rect],
    lows: Mapping[str, Sequence[tuple[Rect, str]]],
    highs: Sequence[tuple[Rect, str]],
) -> list[tuple[str, list[int]]]:
    """The connections that `cuts`, of one layer, make: each a piece of a
    conductor below, of `lows`' layers, and one of the conductor above,
    `highs`, each the shapes of one net, with its net, that touch
    (`pieces`), with the cuts between them, by index into `cuts`, as the
    redundant cuts' check reads them and the lowering finds the vias that
    make one alone; each with the layer below. A cut that lands on no
    conductor below or above is in none."""
    found: dict[tuple[str, int, int], list[int]] = defaultdict(list)
    above = _Pieces(highs)
    below = {layer: _Pieces(shapes) for layer, shapes in lows.items()}
    for i, cut in enumerate(cuts):
        high = above.piece_of(cut)
        if high is None:
            continue
        for layer, conductor in below.items():
            low = conductor.piece_of(cut)
            if low is not None:
                found[layer, low, high].append(i)
                break
    return [(layer, members) for (layer, _, _), members in found.items()]


class _Pieces:
    """A conductor's shapes, with their nets, and the pieces they make."""

    def __init__(self, shapes: Sequence[tuple[Rect, str]]) -> None:
        self.rects = [r for r, _ in shapes]
        self._of = pieces(self.rects, [net for _, net in shapes])
        self._index = Index(self.rects)

    def piece_of(self, cut: Rect) -> int | None:
        """The piece that holds `cut`: of a shape that overlaps it."""
        for i in self._index.near(cut):
            if self.rects[i].overlaps(cut):
                return self._of[i]
        return None
