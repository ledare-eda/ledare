"""The cell as the electromigration check reads it: a cell that places
others as one, at every level (`Flat`, `cells`); its diffusion, tap and
poly regions, where devices' currents enter between their contacts
(`regions`); and where each MIM capacitor's current enters its plates
(`plates`, `Face`). With the error that the check's parts raise for what
they can't measure as it is, and the index and the disjoint sets with
which they find and join shapes."""

from __future__ import annotations

from collections import defaultdict
from collections.abc import Iterator, Sequence
from dataclasses import dataclass

from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout.cell import Cell, Nets, Shape
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.tech import Tech


class ElectromigrationError(ValueError):
    """A layout, a use or a target that the check can't measure as it is."""


# The size of the squares that the index sorts shapes into, in nm.
_BUCKET = 2000


class Index:
    """Shapes by the squares of a grid that they overlap."""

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

    def near(self, rect: Rect) -> list[int]:
        found: set[int] = set()
        for square in self._squares(rect):
            found.update(self._buckets.get(square, ()))
        return sorted(found)


class Sets:
    """Disjoint sets of integers, which grow as they are asked of."""

    def __init__(self) -> None:
        self._parent: list[int] = []

    def new(self) -> int:
        self._parent.append(len(self._parent))
        return len(self._parent) - 1

    def find(self, i: int) -> int:
        root = i
        while self._parent[root] != root:
            root = self._parent[root]
        while self._parent[i] != root:
            self._parent[i], i = root, self._parent[i]
        return root

    def union(self, a: int, b: int) -> None:
        a, b = self.find(a), self.find(b)
        if a != b:
            self._parent[max(a, b)] = min(a, b)


@dataclass(frozen=True)
class Flat:
    """A cell and the cells placed in it, at every level, as one, which the
    check measures: `cell`, every shape where it is in the cell
    (`Cell.flat`), on its net as the cell names it (`Nets`), and the cell's
    own pins, where a parent joins it; for each shape, the path of the
    instances that it is in ("" for the cell's own, "X1/X3" two levels
    down), and `held`, the instance one level down whose cell holds it,
    with its net as that cell names it ("" and "" for the cell's own), whose
    own test checks that cell (decisions/verification.md, "A placed
    block's shortfall in a parent's wires is the block's only where its
    own test lists it, ..."); and `hierarchy`, the cell as drawn, in which
    fingers.py finds its devices' fingers."""

    cell: Cell
    paths: tuple[str, ...]
    held: tuple[tuple[str, str], ...]
    hierarchy: Cell
    nets: Nets

    @staticmethod
    def of(cell: Cell, package: circuit_pb2.Package) -> Flat:
        """`cell`, the layout of `package`'s top module, flat. Raises
        ElectromigrationError for a cell drawn elsewhere (`Cell.external`),
        in it or placed in it, whose shapes, and so whose devices' currents,
        the check doesn't know."""
        external = [
            f"{path} ({placed.name})" if path else placed.name
            for path, placed in cells(cell)
            if placed.external is not None
        ]
        if external:
            raise ElectromigrationError(
                f"{cell.name} has cells drawn elsewhere, whose shapes the check "
                f"doesn't know: {', '.join(external)}"
            )
        nets = Nets(cell, package)
        inner = {i.name: Nets(i.cell, package) for i in cell.instances}
        flat = Cell(cell.name)
        paths: list[str] = []
        held: list[tuple[str, str]] = []
        for path, shape in cell.flat():
            flat.add(shape.layer, shape.rect, nets.net(path, shape.net))
            paths.append(path)
            instance, _, below = path.partition("/")
            held.append(
                (instance, inner[instance].net(below, shape.net)) if path else ("", "")
            )
        flat.pins = list(cell.pins)
        flat.freeze()
        return Flat(flat, tuple(paths), tuple(held), cell, nets)


def regions(shapes: Sequence[Shape]) -> dict[int, int]:
    """Each diffusion, tap and poly shape with a net, by its index in
    `shapes`, to its region: the first index of the touching shapes of its
    net, diffusion and taps together, poly apart, which carry current
    between the devices on them and the contacts that join them to
    metal."""
    sets = Sets()
    for _ in shapes:
        sets.new()
    index: dict[str, Index] = defaultdict(Index)
    kinds = {"diff": "active", "tap": "active", "poly": "poly"}
    found = [k for k, s in enumerate(shapes) if s.layer in kinds and s.net]
    for k in found:
        index[kinds[shapes[k].layer]].add(k, shapes[k].rect)
    for k in found:
        shape = shapes[k]
        for other in index[kinds[shape.layer]].near(shape.rect):
            if other > k and shapes[other].net == shape.net:
                if shape.rect.touches(shapes[other].rect):
                    sets.union(k, other)
    return {k: sets.find(k) for k in found}


@dataclass(frozen=True)
class Face:
    """Where a capacitor's current enters one of its plates: its region's
    key (`Inlets`), the plate's shape, by its index among the cell's, its
    layer, and where it faces the other plate, through which the current
    enters it, spread evenly (decisions/verification.md, "A capacitor's
    current enters its plates where they face each other")."""

    key: int
    plate: int
    layer: str
    rect: Rect


def plates(shapes: Sequence[Shape], tech: Tech) -> list[tuple[Face, Face]]:
    """Where the current of each MIM capacitor of `shapes` enters its
    plates (`Face`), a top plate's and its bottom plate's: each top plate,
    a shape with a net on the layer of a capacitor's top plate in the PDK's
    layout rules, over its own area, its key its shape's index; and its
    bottom plate, the shapes of a net on the bottom plate's layer that the
    top plate overlaps, by the first of them, over the same area, as the
    bottom plate encloses the top, its key the number of shapes past the
    top plate's, so that each top plate's face of a bottom plate that
    several share is its own, and two capacitors on one bottom plate let
    each its current in under its own top plates. Raises
    ElectromigrationError for a top plate over no bottom plate, or over
    bottom plates of two nets."""
    found: list[tuple[Face, Face]] = []
    kinds = {(c.plate, c.bottom) for c in tech.rules.capacitors}
    for plate_layer, bottom_layer in sorted(kinds):
        bottoms = Index()
        for k, shape in enumerate(shapes):
            if shape.layer == bottom_layer and shape.net:
                bottoms.add(k, shape.rect)
        for k, shape in enumerate(shapes):
            if shape.layer != plate_layer or not shape.net:
                continue
            under = [
                j
                for j in bottoms.near(shape.rect)
                if shapes[j].rect.overlaps(shape.rect)
            ]
            nets = {shapes[j].net for j in under}
            if len(nets) != 1:
                raise ElectromigrationError(
                    f"the capacitor's top plate of {shape.net} at {shape.rect} is "
                    f"over {' and '.join(sorted(nets)) or 'no'} {bottom_layer} of "
                    "a net, its bottom plate, not one"
                )
            found.append(
                (
                    Face(k, k, plate_layer, shape.rect),
                    Face(len(shapes) + k, under[0], bottom_layer, shape.rect),
                )
            )
    return found


def cells(cell: Cell, path: str = "") -> Iterator[tuple[str, Cell]]:
    """`cell` and the cells placed in it, at every level, each with its
    path, as `Cell.flat` names it."""
    yield path, cell
    for instance in cell.instances:
        yield from cells(
            instance.cell, f"{path}/{instance.name}" if path else instance.name
        )
