"""The connected parts of a routing graph, which the comparisons of a
stick diagram's graph with its block's picture's read
(stick_layouts_compare.py, which counts each part's vias and segments, and
stick_pictures_test.py, which compares what each part joins)."""

from __future__ import annotations

from ledare.layout.routing.graph import Graph, Via


class Parts:
    """The parts of a graph: each name's part, by union."""

    def __init__(self) -> None:
        self._parent: dict[str, str] = {}

    def find(self, name: str) -> str:
        """The name that stands for `name`'s part."""
        parent = self._parent.setdefault(name, name)
        if parent != name:
            parent = self.find(parent)
            self._parent[name] = parent
        return parent

    def join(self, a: str, b: str) -> None:
        """Makes `a`'s part and `b`'s one."""
        self._parent[self.find(a)] = self.find(b)


def joined(graph: Graph) -> Parts:
    """`graph`'s parts: what its segments join, with each via's node that
    it stands at (`Via.at`) and the two that it lands between (`Via.on`),
    and each access's pin node and landing (`NativeAccess.pin`, `landing`),
    all graph nodes by name. Each node is in a part, of itself where
    nothing joins it."""
    parts = Parts()
    for node in graph.nodes:
        parts.find(node.name)
        if isinstance(node, Via):
            if node.at is not None:
                parts.join(node.name, node.at)
            if node.on is not None:
                parts.join(node.name, node.on[0])
                parts.join(node.name, node.on[1])
    for segment in graph.segments:
        parts.join(segment.start, segment.end)
    for access in graph.accesses:
        parts.join(access.landing, access.pin)
    return parts
