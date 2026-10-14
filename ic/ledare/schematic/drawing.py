"""Parses ASCII schematic drawings with the Rust parser in ./parser.

The parser runs as a subprocess, with a ParseRequest proto in and a
ParseResponse proto out. A drawing's connectivity depends only on the drawing
and the elements' pin names, so results are cached for the process's lifetime.
"""

from __future__ import annotations

import functools
import subprocess
from collections.abc import Mapping, Sequence

from python.runfiles import runfiles

from ic.ledare.schematic.parser import drawing_pb2

_PARSER = "_main/ic/ledare/schematic/parser/parse_drawing"


class DrawingError(ValueError):
    """A drawing could not be parsed. `line` and `column` are 1-based, or 0."""

    def __init__(self, message: str, drawing: str, line: int, column: int) -> None:
        self.message = message
        self.line = line
        self.column = column
        text = message
        lines = drawing.split("\n")
        if 0 < line <= len(lines):
            text = f"line {line}, column {column}: {message}\n"
            text += f"    {lines[line - 1]}\n"
            text += "    " + " " * max(column - 1, 0) + "^"
        super().__init__(text)


@functools.cache
def _parser_path() -> str:
    files = runfiles.Create()
    path = files.Rlocation(_PARSER) if files is not None else None
    if path is None:
        raise RuntimeError(f"cannot find the drawing parser ({_PARSER}) in runfiles")
    return path


@functools.cache
def _parse_cached(drawing: str, pins: tuple[tuple[str, tuple[str, ...]], ...]) -> bytes:
    request = drawing_pb2.ParseRequest(drawing=drawing)
    for element, names in pins:
        request.elements.add(element=element, pins=names)
    completed = subprocess.run(
        [_parser_path()],
        input=request.SerializeToString(),
        capture_output=True,
        check=False,
    )
    if completed.returncode != 0:
        raise RuntimeError(
            "the drawing parser failed: " + completed.stderr.decode(errors="replace")
        )
    return completed.stdout


def parse(drawing: str, pins: Mapping[str, Sequence[str]]) -> drawing_pb2.Connectivity:
    """Returns the connectivity of `drawing`.

    `pins` gives the pin names of elements, in pin order. Raises DrawingError
    if the drawing is malformed.
    """
    key = tuple(sorted((element, tuple(names)) for element, names in pins.items()))
    response = drawing_pb2.ParseResponse.FromString(_parse_cached(drawing, key))
    if response.WhichOneof("result") == "error":
        error = response.error
        raise DrawingError(error.message, drawing, error.line, error.column)
    return response.connectivity
