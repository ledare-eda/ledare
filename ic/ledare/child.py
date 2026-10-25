"""A parent's child, as BUILD passes it to the tools that read it: the
merger, which fills in the parent's parameters (merged_parameters.py), and
the children test (children.py).

BUILD writes each child from the child's LedareBlockInfo as one argument,
`--child=<field>|<target>|<module:function>|<path>`: the field of the
parent's parameters that it fills in, its label, its generator and its
built parameter file on the process (see `_block_parameters` in
ic/ledare/ledare.bzl).
"""

from __future__ import annotations

import importlib
from collections.abc import Callable
from dataclasses import dataclass
from pathlib import Path
from typing import Any

from google.protobuf.message import Message

from ic.ledare import parameters
from ic.ledare.schematic.schematic import Generator


@dataclass(frozen=True)
class Child:
    """A child of the parent: the field of the parent's parameters that it
    fills in, its target, its generator ("module:function", `reference`,
    and the generator itself), and its parameters on the process, read
    from the file at `path`."""

    field: str
    target: str
    reference: str
    # Of any parameters message, as `Origin.generator` is.
    generator: Generator[Any]
    path: str
    parameters: Message

    def describe(self) -> str:
        return f"{self.field} ({self.target})"


def generator(reference: str) -> Generator[Message]:
    """The schematic generator that `reference`, "module:function", names."""
    module_name, _, attribute = reference.partition(":")
    if not attribute:
        raise ValueError(f"expected module:function, got {reference!r}")
    imported = getattr(importlib.import_module(module_name), attribute)
    if not isinstance(imported, Generator):
        raise TypeError(f"{reference} is not a schematic generator")
    found: Generator[Message] = imported
    return found


def parse(argument: str, locate: Callable[[str], Path] = Path) -> Child:
    """The child that a `--child` argument names, its parameters read from
    the file that `locate` finds at its path (a runfile's, for a test)."""
    field, target, reference, path = argument.split("|")
    made = generator(reference)
    return Child(
        field,
        target,
        reference,
        made,
        path,
        parameters.parse(locate(path).read_text(), made.parameters_type, path),
    )
