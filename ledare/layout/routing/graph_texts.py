"""Graphs that tests keep in textproto, graph.proto's `Graph`, read through
graph_messages.py's `graph_of_message` as the drawing step reads an
expansion's graph, and lowered on the rows that a test's layout placed."""

from __future__ import annotations

from pathlib import Path

from google.protobuf import text_format

from ledare.layout.errors import LayoutError
from ledare.layout.layout import Layout
from ledare.layout.routing import graph_pb2
from ledare.layout.routing.graph import Graph
from ledare.layout.routing.graph_messages import graph_of_message
from ledare.layout.routing.lowered import DrawnGraph, apply_lowering, objects_of


def read(path: Path) -> Graph:
    """The graph that the textproto at ``path`` holds."""
    return graph_of_message(text_format.Parse(path.read_text(), graph_pb2.Graph()))


def drawn(layout: Layout, path: Path) -> DrawnGraph:
    """The graph at ``path`` lowered on the native rows that ``layout``
    placed, their pins and their objects (`objects_of`), and applied to it
    (`apply_lowering`): a test's cell of transistors routed from a graph
    kept as text, which places its rows as a layout does and states what
    the layout states. The rows may stand again where the lowering placed
    them, wider (``layout.native_rows``)."""
    native = layout.native_rows
    if native is None:
        raise LayoutError(f"{path.name}: the layout placed no rows to lower it on")
    return apply_lowering(layout, read(path), native.pins, objects_of(native))
