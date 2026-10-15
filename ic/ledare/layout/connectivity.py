"""Checks that a layout's shapes connect as their nets say.

Every shape on a conductor belongs to a net. Shapes on one layer that touch
are connected, and a cut (contact or via) connects the conductors it
overlaps. The check finds shorts (connected shapes of different nets) and
opens (a net in pieces) in milliseconds, with the nets' names and where they
are, before DRC and LVS run. It knows nothing of devices: on diffusion, a
shape without a net is a transistor's channel, and connects nothing. Taps
tie the n-well they are in, or the substrate, to their net, so each n-well
and the substrate must have taps of one net.
"""

from __future__ import annotations

from collections import defaultdict
from collections.abc import Iterable, Iterator, Mapping
from dataclasses import dataclass

from ic.ledare.layout.cell import Shape
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.tech import Tech

# The size of the squares the index sorts shapes into, in nm.
_BUCKET = 2000

# Layers whose shapes without a net are transistor channels.
_CHANNEL_LAYERS = ("diff",)

# The layers that say which well or substrate a tap ties: the n-well, and
# the implants of n-taps and p-taps.
_WELL_LAYERS = ("nwell", "nplus", "pplus")


class _Index:
    """Shapes by the squares of a grid they overlap."""

    def __init__(self) -> None:
        self._buckets: dict[tuple[int, int], list[int]] = defaultdict(list)

    @staticmethod
    def _squares(rect: Rect) -> Iterator[tuple[int, int]]:
        for i in range(rect.x0 // _BUCKET, rect.x1 // _BUCKET + 1):
            for j in range(rect.y0 // _BUCKET, rect.y1 // _BUCKET + 1):
                yield i, j

    def add(self, index: int, rect: Rect) -> None:
        for square in self._squares(rect):
            self._buckets[square].append(index)

    def near(self, rect: Rect) -> set[int]:
        found: set[int] = set()
        for square in self._squares(rect):
            found.update(self._buckets.get(square, ()))
        return found


class _Sets:
    """Union-find over shape indices."""

    def __init__(self, count: int) -> None:
        self._parent = list(range(count))

    def find(self, i: int) -> int:
        while self._parent[i] != i:
            self._parent[i] = self._parent[self._parent[i]]
            i = self._parent[i]
        return i

    def union(self, a: int, b: int) -> None:
        a, b = self.find(a), self.find(b)
        if a != b:
            self._parent[max(a, b)] = min(a, b)


@dataclass(frozen=True)
class Problem:
    """A short, an open or a stray shape, described for a person."""

    kind: str  # "short", "open" or "shape"
    message: str


def _where(shape: Shape) -> str:
    return f"{shape.layer} {shape.rect}"


def check(shapes: Iterable[Shape], tech: Tech) -> list[Problem]:
    """The shorts, opens and unconnected cuts among `shapes`."""
    conductors: list[Shape] = []
    problems: list[Problem] = []
    cuts: list[Shape] = []
    wells: dict[str, list[Rect]] = defaultdict(list)
    for shape in shapes:
        if shape.layer in _WELL_LAYERS:
            wells[shape.layer].append(shape.rect)
        cut = tech.is_cut(shape.layer)
        if not cut and not tech.is_conductor(shape.layer):
            continue
        if not shape.net:
            if shape.layer not in _CHANNEL_LAYERS:
                problems.append(Problem("shape", f"{_where(shape)} has no net"))
            continue
        (cuts if cut else conductors).append(shape)
    everything = conductors + cuts
    sets = _Sets(len(everything))
    indices: dict[str, _Index] = defaultdict(_Index)
    for i, shape in enumerate(conductors):
        indices[shape.layer].add(i, shape.rect)
    # The first pair of touching shapes of different nets, for each pair of
    # nets: where a short is.
    contacts: dict[frozenset[str], tuple[Shape, Shape]] = {}

    def join(i: int, j: int) -> None:
        a, b = everything[i], everything[j]
        if a.net != b.net:
            contacts.setdefault(frozenset((a.net, b.net)), (a, b))
        sets.union(i, j)

    for i, shape in enumerate(conductors):
        for j in indices[shape.layer].near(shape.rect):
            if j > i and shape.rect.touches(conductors[j].rect):
                join(i, j)
    for k, cut in enumerate(cuts):
        i = len(conductors) + k
        joined: set[str] = set()
        for layer in tech.connects(cut.layer):
            for j in indices[layer].near(cut.rect):
                if cut.rect.overlaps(conductors[j].rect):
                    join(i, j)
                    joined.add(layer)
        if len(joined) < 2:
            problems.append(
                Problem(
                    "shape",
                    f"{_where(cut)} ({cut.net}) joins "
                    f"{', '.join(sorted(joined)) or 'nothing'}, not two conductors",
                )
            )
    # Nets by component, and components by net.
    nets_of: dict[int, set[str]] = defaultdict(set)
    pieces: dict[str, dict[int, Shape]] = defaultdict(dict)
    for i, shape in enumerate(everything):
        root = sets.find(i)
        nets_of[root].add(shape.net)
        pieces[shape.net].setdefault(root, shape)
    reported: set[frozenset[str]] = set()
    for nets in nets_of.values():
        if len(nets) < 2:
            continue
        ordered = sorted(nets)
        for a_index, a in enumerate(ordered):
            for b in ordered[a_index + 1 :]:
                pair = frozenset((a, b))
                if pair in contacts and pair not in reported:
                    reported.add(pair)
                    x, y = contacts[pair]
                    problems.append(
                        Problem(
                            "short",
                            f"{a} and {b} are shorted: {_where(x)} ({x.net}) "
                            f"touches {_where(y)} ({y.net})",
                        )
                    )
        if not any(frozenset(p) in reported for p in _pairs(ordered)):
            problems.append(
                Problem("short", f"{', '.join(ordered)} are shorted together")
            )
    for net in sorted(pieces):
        parts = pieces[net]
        if len(parts) > 1:
            examples = "; ".join(_where(s) for s in list(parts.values())[:4])
            problems.append(
                Problem(
                    "open",
                    f"{net} is in {len(parts)} unconnected pieces, e.g. at {examples}",
                )
            )
    return problems + _ties(conductors, wells)


def _ties(conductors: list[Shape], wells: Mapping[str, list[Rect]]) -> list[Problem]:
    """Shorts through n-wells and the substrate: an n-tap ties the n-well it
    is in to its net, and a p-tap outside n-wells the substrate (Ledare
    draws no isolated p-wells), so taps of two nets in one of them short
    the nets. `wells` are the shapes of `_WELL_LAYERS`, by layer."""
    nwells = wells.get("nwell", [])
    sets = _Sets(len(nwells))
    for i, a in enumerate(nwells):
        for j in range(i):
            if a.touches(nwells[j]):
                sets.union(i, j)
    # The first tap of each net, by n-well (-1 for the substrate).
    taps: dict[int, dict[str, Shape]] = defaultdict(dict)
    for tap in conductors:
        if tap.layer != "tap":
            continue
        inside = [i for i, well in enumerate(nwells) if well.overlaps(tap.rect)]
        implant = "nplus" if inside else "pplus"
        if any(rect.overlaps(tap.rect) for rect in wells.get(implant, [])):
            taps[sets.find(inside[0]) if inside else -1].setdefault(tap.net, tap)
    problems = []
    for well, first in sorted(taps.items()):
        if len(first) > 1:
            nets = sorted(first)
            where = "the substrate" if well < 0 else f"the n-well at {nwells[well]}"
            examples = "; ".join(f"{_where(first[net])} ({net})" for net in nets[:4])
            problems.append(
                Problem(
                    "short",
                    f"{', '.join(nets[:-1])} and {nets[-1]} are shorted through "
                    f"{where}, which taps tie to each: {examples}",
                )
            )
    return problems


def _pairs(items: list[str]) -> Iterator[tuple[str, str]]:
    for i, a in enumerate(items):
        for b in items[i + 1 :]:
            yield a, b
