"""Where a picture meets the native contacts.

``listing`` prints each row's contacts left to right, with their x and the
picture's elements that take them, for ``Expansion.explain``.

``contradictions`` checks the picture's left-to-right claims against the
contacts, before lowering. A contact's x is fixed natively: an access lands
in its contact's lane, and a collector's vias are on its contacts, so a
spine rises at a contact or between two. A vertical run puts its ends in one
column, and a row's ends are placed. So where the expansion orders two
things whose x the contacts fix, directly or through runs and vias whose x
is free, the order can be compared with where the contacts are; and a
column whose ends the contacts put at different x is contradicted too. Only
an order's side is checked, not the spacing, which the lowering handles.

So are two elements that the contacts put at one x and the picture draws
side by side, in two columns on a line that both span, such as a via drawn
beside another net's column that passes over it: the expansion orders
nothing between items that share no layer, so the lowering puts both at
that x. The drawn order of other elements that nothing orders isn't
checked: contacts that nothing relates may fall in another order on
another PDK.
"""

from __future__ import annotations

from collections import deque
from collections.abc import Collection, Mapping, Sequence
from dataclasses import dataclass

from ic.ledare.layout.routing import graph as core
from ic.ledare.layout.routing.pictures.picture import Cell
from ic.ledare.layout.rows.native import NativeRows


def um(nm: int) -> str:
    """A length in µm: two decimals, or three where the third isn't 0."""
    text = f"{nm / 1000:.3f}"
    return text[:-1] if text.endswith("0") else text


def at(cell: Cell) -> str:
    return f"L{cell[0] + 1}C{cell[1] + 1}"


@dataclass(frozen=True)
class Contact:
    """A transistor contact: its row, net and kind, which of the row's
    contacts of that net and kind it is, left to right, and its x."""

    row: str
    net: str
    kind: str
    index: int
    count: int
    x: int

    def __str__(self) -> str:
        return (
            f"{self.row}'s {self.net} {self.kind} contact {self.index} of {self.count}"
        )


def contacts(native: NativeRows) -> dict[str, Contact]:
    """Every transistor contact of the rows, by its binding name."""
    found: dict[str, Contact] = {}
    for row in native.rows:
        for kind in ("sd", "gate"):
            for net in sorted({c.shape.net for c in row.contacts if c.kind == kind}):
                sources = row.sources(net, kind=kind)
                for k, source in enumerate(sources, 1):
                    x = native.pins[source].rect.cx
                    found[source] = Contact(
                        row.declaration.name, net, kind, k, len(sources), x
                    )
    return found


def gap_key(left: str, right: str) -> str:
    """How ``taken`` names the gap between two contacts."""
    return f"{left}|{right}"


def listing(
    native: NativeRows, taken: Sequence[tuple[str, Cell, str]], pdk: str | None
) -> list[str]:
    """Each row's contacts left to right: x, net and number, and the elements
    that take them (``taken``: a contact's binding name, or a ``gap_key``,
    with the element's cell and how it's drawn); a row of resistors'
    terminals by their labels, with their nets."""
    known = contacts(native)
    by: dict[str, list[tuple[Cell, str]]] = {}
    for key, cell, text in taken:
        if (cell, text) not in by.setdefault(key, []):
            by[key].append((cell, text))
    on = f" on {pdk}" if pdk else ""
    out = [
        f"Contacts{on}, left to right: x in µm, net and number, and the elements "
        "that take each:"
    ]
    for row in native.rows:
        for kind in ("sd", "gate"):
            ordered = [c.name for c in row.contacts if c.kind == kind]
            if not ordered:
                continue
            entries: list[tuple[float, int, str, str]] = []
            for name in ordered:
                c = known[name]
                entries.append((c.x, 0, f"{c.net} {c.index} of {c.count}", name))
            for key in by:
                left, _, right = key.partition("|")
                if left in ordered and right in ordered:
                    a, b = known[left], known[right]
                    where = f"at the gap between {a.net} {a.index} and {b.index}"
                    entries.append(((a.x + b.x) / 2, 1, where, key))
            entries.sort()
            width = max(len(what) for x, gap, what, _ in entries if not gap)
            out.append(f"  {row.declaration.name} {kind}")
            for x, gap, what, key in entries:
                taking = ", ".join(f"{at(c)} {t}" for c, t in sorted(by.get(key, [])))
                if gap:
                    line = f"{'':{width}}  {taking}, {what}"
                else:
                    line = f"{what:{width}}  {taking}"
                out.append(f"    {um(round(x)):>7}  {line}".rstrip())
        # A row of resistors' contacts are its resistors' terminals, by the
        # labels that name them, left to right, a resistor's two at its x
        # by name, a before b.
        terminals = sorted(
            (c for c in row.contacts if c.kind == "terminal"),
            key=lambda c: (c.shape.rect.cx, c.name),
        )
        if terminals:
            prefix = row.declaration.name + "."
            named = [
                (c.shape.rect.cx, f"{c.name.removeprefix(prefix)} ({c.shape.net})", c)
                for c in terminals
            ]
            width = max(len(what) for _, what, _ in named)
            out.append(f"  {row.declaration.name} terminal")
            for x, what, c in named:
                taking = ", ".join(
                    f"{at(cl)} {t}" for cl, t in sorted(by.get(c.name, []))
                )
                out.append(f"    {um(x):>7}  {what:{width}}  {taking}".rstrip())
    return out


def _listed(names: Sequence[str]) -> str:
    """``names`` as a sentence lists them: "a", "a and b", "a, b and c"."""
    if len(names) < 2:
        return "".join(names)
    return f"{', '.join(names[:-1])} and {names[-1]}"


@dataclass(frozen=True)
class _Anchor:
    """Where the contacts put something: between ``lo`` and ``hi``."""

    lo: int
    hi: int
    text: str

    @property
    def exact(self) -> bool:
        return self.lo == self.hi

    @property
    def where(self) -> str:
        if self.exact:
            return f"at x {um(self.lo)}"
        return f"from x {um(self.lo)} to {um(self.hi)}"


def contradictions(
    graph: core.Graph,
    native: NativeRows,
    elements: Mapping[str, tuple[Cell, str]],
    pdk: str | None = None,
    points: Mapping[Cell, str] | None = None,
    extents: Mapping[str, tuple[int, int, int, int]] | None = None,
) -> tuple[str, ...]:
    """The picture's left-to-right claims that the contacts contradict, and
    its columns that they split, each naming the elements, their cells, the
    contacts and their x. ``elements`` describes the routing objects as the
    picture draws them. With ``points``, the node drawn in each cell, and
    ``extents``, the lines and columns that each drawn object spans, also
    two elements that the contacts put at one x, drawn side by side (see
    ``_Claims.misdrawn``)."""
    claims = _Claims(graph, native, elements)
    found = claims.contradicted(pdk)
    if points is not None:
        found += claims.misdrawn(points, extents or {}, pdk)
    return tuple(text for _, text in sorted(found))


def free(
    graph: core.Graph,
    native: NativeRows,
    elements: Mapping[str, tuple[Cell, str]],
) -> list[tuple[Cell, str]]:
    """Each column or point of the picture whose x no contact fixes, where
    its first element is drawn: that element, how far the contacts bound it, the
    column whose image under a symmetry it is, and the nearest that the
    orders keep left and right of it. The lowering places it between them
    by its wires' length, so that a change of what is beside it, or of the
    rows' gaps, may move it without a change of the picture."""
    return _Claims(graph, native, elements).free(graph)


class _Claims:
    """The routing's x positions: classes of objects in one column, some of
    which the contacts or the rows fix, and edges where the expansion puts
    one class left of another."""

    def __init__(
        self,
        graph: core.Graph,
        native: NativeRows,
        elements: Mapping[str, tuple[Cell, str]],
    ) -> None:
        self.parent: dict[str, str] = {}
        self.elements = elements
        # The pairs of fixed classes whose stated order ``contradicted``
        # found contradicted, which ``misdrawn`` doesn't report again.
        self.reported: set[frozenset[str]] = set()
        nodes = {n.name: n for n in graph.nodes}
        for n in graph.nodes:
            self.find(n.name)
            if isinstance(n, core.Via) and n.at is not None:
                self.union(n.name, n.at)
        # A horizontal segment's ends, left first; a vertical one is a column,
        # whose links say which segment joins which two nodes.
        self.ends: dict[str, tuple[str, str]] = {}
        self.links: dict[str, list[tuple[str, str]]] = {}
        # What takes each pin: the other end of a vertical segment from it,
        # or a via at it.
        self.taken_by: dict[str, list[str]] = {}
        self.vertical = [s.name for s in graph.segments if not s.horizontal]
        for s in graph.segments:
            if s.horizontal:
                right = s.direction == "right"
                self.ends[s.name] = (s.start, s.end) if right else (s.end, s.start)
                continue
            self.union(s.name, s.start)
            self.union(s.start, s.end)
            self.links.setdefault(s.start, []).append((s.end, s.name))
            self.links.setdefault(s.end, []).append((s.start, s.name))
            for end, other in ((s.start, s.end), (s.end, s.start)):
                if isinstance(nodes.get(end), core.Pin):
                    self.taken_by.setdefault(end, []).append(other)
        for n in graph.nodes:
            if isinstance(n, core.Via) and n.at is not None:
                self.taken_by.setdefault(n.at, []).append(n.name)
        self.takers = {t for taken in self.taken_by.values() for t in taken}
        anchors: dict[str, _Anchor] = {}
        known = contacts(native)
        rails = {r.rail.name: r.declaration.name for r in native.rows if r.rail}
        for n in graph.nodes:
            if not isinstance(n, core.Pin) or n.source not in native.pins:
                continue
            if n.source in known:
                c = known[n.source]
                anchors[n.name] = _Anchor(c.x, c.x, str(c))
            else:
                rect = native.pins[n.source].rect
                what = f"{rails[n.source]}'s rail" if n.source in rails else n.source
                anchors[n.name] = _Anchor(rect.x0, rect.x1, what)
        # A placed object that an order names, such as a row, has fixed ends.
        objects = set(nodes) | {s.name for s in graph.segments}
        edges = [
            _Edge(left, right, left, right, (run,))
            for run, (left, right) in self.ends.items()
        ]

        def side(item: str, which: int) -> str:
            if item in self.ends:
                return self.ends[item][which]
            if item in objects or item not in native.objects:
                return item
            var = item + "<>"[which]
            if var not in anchors:
                x = (native.objects[item].x0, native.objects[item].x1)[which]
                what = f"row {item[4:]}" if item.startswith("row.") else item
                end = ("left", "right")[which]
                anchors[var] = _Anchor(x, x, f"the {end} end of {what}")
                self.find(var)
            return var

        for order in graph.orders:
            if order.direction == "left_to_right":
                for a, b in order.edges():
                    edges.append(_Edge(side(a, 1), side(b, 0), a, b, (a, b)))
        self.members: dict[str, list[str]] = {}
        for name in list(self.parent):
            self.members.setdefault(self.find(name), []).append(name)
        # Where the contacts put each class: where all its anchors agree. A
        # class whose anchors disagree is a column that they split.
        self.fixed: dict[str, _Anchor] = {}
        self.split: dict[str, tuple[tuple[str, _Anchor], tuple[str, _Anchor]]] = {}
        for root, names in self.members.items():
            found = [(name, anchors[name]) for name in sorted(names) if name in anchors]
            if not found:
                continue
            lo = max(found, key=lambda f: f[1].lo)
            hi = min(found, key=lambda f: f[1].hi)
            if lo[1].lo > hi[1].hi:
                self.split[root] = (hi, lo)
                continue
            exact = [a for _, a in found if a.exact]
            self.fixed[root] = (
                exact[0] if exact else _Anchor(lo[1].lo, hi[1].hi, found[0][1].text)
            )
        self.after: dict[str, list[tuple[str, _Edge]]] = {}
        for edge in edges:
            u, v = self.find(edge.left), self.find(edge.right)
            if u != v:
                self.after.setdefault(u, []).append((v, edge))

    def find(self, x: str) -> str:
        self.parent.setdefault(x, x)
        while self.parent[x] != x:
            self.parent[x] = self.parent[self.parent[x]]
            x = self.parent[x]
        return x

    def union(self, a: str, b: str) -> None:
        self.parent[self.find(a)] = self.find(b)

    def contradicted(self, pdk: str | None) -> list[tuple[tuple[Cell, Cell], str]]:
        """Each column that the contacts split; and from each class that
        they fix, the edges followed through classes whose x is free (or
        only bounded) to the next fixed ones, compared."""
        found = [self.column(*ends, pdk) for ends in self.split.values()]
        for source in sorted(self.fixed):
            came: dict[str, tuple[str, _Edge]] = {}
            queue = deque([source])
            while queue:
                here = queue.popleft()
                for there, edge in self.after.get(here, []):
                    if there in came or there == source:
                        continue
                    came[there] = (here, edge)
                    anchor = self.fixed.get(there)
                    if anchor is not None and self.fixed[source].lo >= anchor.hi:
                        path: list[_Edge] = []
                        step = there
                        while step != source:
                            step, taken = came[step]
                            path.append(taken)
                        found.append(self.message(path[::-1], source, there, pdk))
                        self.reported.add(frozenset((source, there)))
                    if anchor is None or not anchor.exact:
                        queue.append(there)
        return found

    def misdrawn(
        self,
        points: Mapping[Cell, str],
        extents: Mapping[str, tuple[int, int, int, int]],
        pdk: str | None,
    ) -> list[tuple[tuple[Cell, Cell], str]]:
        """Two elements whose x the contacts fix at one x, drawn side by
        side: in different columns, on lines that both span, as where a via
        is drawn beside another net's column that passes its line. The
        expansion orders nothing between two items that share no layer, so
        the lowering puts both at that x, the column over the via, where
        the picture drew them apart. Drawn order between other elements
        isn't checked: contacts that nothing relates may fall in another
        order on another PDK. A pair whose stated order ``contradicted``
        reported isn't reported again."""
        spans: dict[tuple[str, int], list[tuple[int, int, str]]] = {}

        def add(name: str, top: int, bottom: int, column: int) -> None:
            if name not in self.parent:
                return
            root = self.find(name)
            anchor = self.fixed.get(root)
            if anchor is not None and anchor.exact:
                spans.setdefault((root, column), []).append((top, bottom, name))

        for (line, column), name in points.items():
            add(name, line, line, column)
        for name in self.vertical:
            extent = extents.get(name)
            if extent is not None and extent[2] == extent[3]:
                add(name, extent[0], extent[1], extent[2])
        found: list[tuple[tuple[Cell, Cell], str]] = []
        drawn = sorted(spans)
        on = f"on {pdk} " if pdk else ""
        for i, (root_a, col_a) in enumerate(drawn):
            for root_b, col_b in drawn[i + 1 :]:
                a, b = self.fixed[root_a], self.fixed[root_b]
                if root_a == root_b or col_a == col_b or a.lo != b.lo:
                    continue
                if frozenset((root_a, root_b)) in self.reported:
                    continue
                shared = sorted(
                    (
                        max(top_a, top_b),
                        name_a,
                        name_b,
                        (top_a, bottom_a, top_b, bottom_b),
                    )
                    for top_a, bottom_a, name_a in spans[(root_a, col_a)]
                    for top_b, bottom_b, name_b in spans[(root_b, col_b)]
                    if max(top_a, top_b) <= min(bottom_a, bottom_b)
                )
                if not shared:
                    continue
                line, name_a, name_b, (top_a, bottom_a, top_b, bottom_b) = shared[0]
                ((left, column_l, name_l), (right, column_r, name_r)) = sorted(
                    ((a, col_a, name_a), (b, col_b, name_b)), key=lambda e: e[1]
                )
                cell_l, cell_r = (line, column_l), (line, column_r)
                # One passes the other's line, or both stand on one line.
                passing = top_a != bottom_a or top_b != bottom_b
                how = (
                    "draw them in one column, and the run that passes over the "
                    "other in an overlay"
                    if passing
                    else "draw them in one column, on lines apart"
                )
                text = (
                    f"the picture draws {self._text(name_l)} ({at(cell_l)}) and "
                    f"{self._text(name_r)} ({at(cell_r)}) side by side, but {on}"
                    f"{left.text} and {right.text} put both at x {um(left.lo)}: " + how
                )
                found.append(((cell_l, cell_r), text))
        return found

    def free(self, graph: core.Graph) -> list[tuple[Cell, str]]:
        """``free``'s columns: the classes with a drawn element that no
        contact fixes at one x, nor splits (``contradicted`` reports those),
        that no symmetry holds on its axis, and that hold no end of a run at
        the cell's left or right edge, which is where the cell ends. Of the
        classes that the orders keep left of one, those that the orders keep
        left of another of them are left out, as not the nearest, and of the
        contacts and rows' ends among them all but the rightmost; likewise
        on the right, all but the leftmost."""
        right: dict[str, set[str]] = {}
        left: dict[str, set[str]] = {}
        for u, edges in self.after.items():
            for v, _ in edges:
                right.setdefault(u, set()).add(v)
                left.setdefault(v, set()).add(u)
        # Under mirror_x and half_turn a pair's x are each other's image
        # about the centre, which holds a node paired with itself unless the
        # centre is free; under mirror_y a pair shares its x.
        images: dict[str, set[str]] = {}
        held: set[str] = set()
        for c in graph.correspondences:
            for a, b in c.pairs:
                u, v = self.find(a), self.find(b)
                if u == v:
                    if c.transform != "mirror_y" and "x" not in c.free:
                        held.add(u)
                    continue
                images.setdefault(u, set()).add(v)
                images.setdefault(v, set()).add(u)
        edged = {
            self.find(n.name)
            for n in graph.nodes
            if isinstance(n, core.Boundary) and n.side in ("left", "right")
        }
        found: list[tuple[Cell, str]] = []
        for root in self.members:
            anchor = self.fixed.get(root)
            if (
                root in held | edged | self.split.keys()
                or anchor is not None
                and anchor.exact
            ):
                continue
            first = self._first(root)
            if first is None:
                continue
            said = [self.located(first)]
            if anchor is not None:
                said.append(
                    f"which {anchor.text} keeps from x {um(anchor.lo)} to "
                    f"{um(anchor.hi)}"
                )
            mirrored = sorted(self._name(i, held) for i in images.get(root, ()))
            if mirrored:
                said.append(f"the image of {_listed(mirrored)}")
            sides = (
                ("right of", self._nearest(root, left, right, rightmost=True)),
                ("left of", self._nearest(root, right, left, rightmost=False)),
            )
            bounds = "; ".join(
                f"{word} {_listed([self._name(n, held) for n in near]) or 'nothing'}"
                for word, near in sides
            )
            found.append((self.cell(first), f"{', '.join(said)}: {bounds}"))
        return sorted(found)

    def _nearest(
        self,
        root: str,
        toward: Mapping[str, set[str]],
        away: Mapping[str, set[str]],
        *,
        rightmost: bool,
    ) -> list[str]:
        """The classes that the orders keep on one side of ``root``
        (``toward`` it from each, ``away`` the other way), but for those
        beyond another of them on that side, and of those that the contacts
        or the rows fix at one x, the nearest only (the ``rightmost``, on
        the left), sorted by where they're drawn."""
        near = toward.get(root, set())

        def beyond(start: str) -> set[str]:
            seen: set[str] = set()
            queue = deque([start])
            while queue:
                for there in away.get(queue.popleft(), ()):
                    if there not in seen:
                        seen.add(there)
                        queue.append(there)
            return seen

        # One from which another of them is reached going toward root has
        # that one between it and root, and is left out; two that each
        # reach the other, in a cycle, stay.
        reached = {n: beyond(n) & near for n in near}
        kept = [
            n
            for n in near
            if not any(m in reached[n] and n not in reached[m] for m in near if m != n)
        ]
        exact = [n for n in kept if (a := self.fixed.get(n)) is not None and a.exact]
        if exact:
            nearest = (max if rightmost else min)(
                exact, key=lambda n: (self.fixed[n].lo, n)
            )
            kept = [n for n in kept if n not in exact or n == nearest]
        return sorted(kept, key=lambda n: (self._where(n), n))

    def _first(self, root: str) -> str | None:
        """The class's run that the picture draws first, by line and column,
        else its first element; None where it draws none."""
        runs = set(self.vertical)
        drawn = sorted(
            (name not in runs, self.elements[name][0], name)
            for name in self.members.get(root, [])
            if name in self.elements
        )
        return drawn[0][2] if drawn else None

    def _where(self, root: str) -> Cell:
        first = self._first(root)
        return self.cell(first) if first is not None else (0, 0)

    def _name(self, root: str, held: Collection[str]) -> str:
        """A class as ``free`` names it: by the contact or row end that fixes
        it, else by its first drawn element, else by the window that bounds
        it; on the axis if it is among ``held``."""
        anchor = self.fixed.get(root)
        if anchor is not None and anchor.exact:
            return f"{anchor.text} (x {um(anchor.lo)})"
        first = self._first(root)
        if first is not None:
            named = self.located(first)
        elif anchor is not None:
            named = f"{anchor.text} (x {um(anchor.lo)} to {um(anchor.hi)})"
        else:
            named = root
        return f"{named} on the axis" if root in held else named

    def located(self, obj: str) -> str:
        """A routing object's name, with where the picture draws it."""
        drawn = self.drawn(obj)
        return f"{obj} ({at(drawn[1])})" if drawn else obj

    def _text(self, name: str) -> str:
        drawn = self.drawn(name)
        return drawn[0] if drawn else name

    def drawn(self, obj: str) -> tuple[str, Cell] | None:
        if obj in self.elements:
            cell, text = self.elements[obj]
            return text, cell
        return None

    def named(self, obj: str) -> str:
        drawn = self.drawn(obj)
        return f"{drawn[0]} ({at(drawn[1])})" if drawn else obj

    def placed(self, obj: str) -> str:
        drawn = self.drawn(obj)
        return f"{drawn[0]} at {at(drawn[1])}" if drawn else obj

    def cell(self, obj: str) -> Cell:
        drawn = self.drawn(obj)
        return drawn[1] if drawn else (0, 0)

    def taker(self, obj: str) -> str:
        """The element that takes the contact which fixes ``obj``'s x: itself,
        or the nearest in its column."""
        if obj in self.takers or obj not in self.parent:
            return obj
        line, col = self.cell(obj)
        near = [
            (abs(cell[0] - line) + abs(cell[1] - col), cell, name)
            for name in self.members.get(self.find(obj), [])
            if name in self.takers and name in self.elements
            for cell in (self.elements[name][0],)
        ]
        return min(near)[2] if near else obj

    def column(
        self, left: tuple[str, _Anchor], right: tuple[str, _Anchor], pdk: str | None
    ) -> tuple[tuple[Cell, Cell], str]:
        """A column whose ends the contacts put apart: the elements on the
        two contacts, the runs between them, and where the contacts are."""
        ends = [self._drawn_taker(pin) for pin, _ in (left, right)]
        runs = self._runs(ends[0], ends[1])
        along = ""
        if runs:
            listed = [self.placed(run) for run in runs]
            joined = (
                listed[0]
                if len(listed) == 1
                else (f"{', '.join(listed[:-1])} and {listed[-1]}")
            )
            along = f", along {joined}"
        on = f"on {pdk} " if pdk else ""
        (_, a), (_, b) = left, right
        text = (
            f"the picture puts {self.named(ends[0])} and {self.named(ends[1])} in "
            f"one column{along}, but {on}{a.text} is {a.where} and {b.text} "
            f"{b.where}"
        )
        return (self.cell(ends[0]), self.cell(ends[1])), text

    def _drawn_taker(self, pin: str) -> str:
        """What the picture draws on a pin: the first drawn element that
        takes it, else the pin."""
        drawn = sorted(
            (self.elements[t][0], t)
            for t in self.taken_by.get(pin, [])
            if t in self.elements
        )
        return drawn[0][1] if drawn else pin

    def _runs(self, start: str, end: str) -> list[str]:
        """The drawn vertical segments on the way from one node to another."""
        came: dict[str, tuple[str, str]] = {}
        queue = deque([start])
        while queue and end not in came:
            here = queue.popleft()
            for there, segment in self.links.get(here, []):
                if there != start and there not in came:
                    came[there] = (here, segment)
                    queue.append(there)
        runs: list[str] = []
        step = end
        while step in came:
            step, segment = came[step]
            if segment in self.elements:
                runs.append(segment)
        return runs[::-1]

    def message(
        self, path: Sequence[_Edge], first: str, last: str, pdk: str | None
    ) -> tuple[tuple[Cell, Cell], str]:
        """The picture's two elements, what it orders to put them so, and
        where the contacts put each."""
        a, b = self.taker(path[0].first), self.taker(path[-1].second)
        ordered: list[str] = []
        for obj in (o for edge in path for o in edge.claim):
            if self.placed(obj) not in ordered:
                ordered.append(self.placed(obj))
        text = f"the picture puts {self.named(a)} left of {self.named(b)}"
        if len(ordered) == 1:
            text += f", along {ordered[0]} running right"
        elif ordered != [self.placed(a), self.placed(b)]:
            if len(ordered) == 2:
                text += f", ordering {ordered[0]} left of {ordered[1]}"
            else:
                listed = ", ".join(ordered[:-1])
                text += f", ordering {listed} and {ordered[-1]} left to right"
        left, right = self.fixed[first], self.fixed[last]
        if right.hi < left.lo:
            relation = "left of"
        elif left.exact and right.exact:
            relation = "at the same x as"
        else:
            relation = "no further right than"
        on = f"on {pdk} " if pdk else ""
        text += (
            f", but {on}{right.text}, {right.where}, is {relation} "
            f"{left.text}, {left.where}"
        )
        return (self.cell(a), self.cell(b)), text


@dataclass(frozen=True)
class _Edge:
    """The picture puts variable ``left`` left of ``right``: the right edge
    of order item ``first`` left of the left edge of ``second``, or a
    horizontal run's ends. ``claim`` is what it orders: the two items, or
    the run."""

    left: str
    right: str
    first: str
    second: str
    claim: tuple[str, ...]
