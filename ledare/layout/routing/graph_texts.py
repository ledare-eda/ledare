"""Graphs that tests keep in textproto, graph.proto's `Graph`, read through
graph_messages.py's `graph_of_message` as the drawing step reads an
expansion's graph."""

from __future__ import annotations

from pathlib import Path

from google.protobuf import text_format

from ledare.layout.routing import graph_pb2
from ledare.layout.routing.graph import Graph
from ledare.layout.routing.graph_messages import graph_of_message


def read(path: Path) -> Graph:
    """The graph that the textproto at ``path`` holds."""
    return graph_of_message(text_format.Parse(path.read_text(), graph_pb2.Graph()))
