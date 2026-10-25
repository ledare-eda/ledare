"""A parent's child, as BUILD passes it to the tools that read it: the
merger, which fills in the parent's parameters (merged_parameters.py), and
the children test (children.py); and whose code a module is, which the
children test and the matching test (ic/ledare/layout/matching.py) tell
from the other blocks that the parent depends on.

BUILD writes each child from the child's LedareBlockInfo as one argument,
`--child=<field>|<target>|<module:function>|<path>`: the field of the
parent's parameters that it fills in, its label, its generator and its
built parameter file on the process (see `_block_parameters` in
ic/ledare/ledare.bzl). It writes each other block that the parent depends
on as `--other=<target>|<module:function>|<module>,...`: its label, its
declared generator and the modules of its sources (`_other_arguments`).
"""

from __future__ import annotations

import importlib
from collections.abc import Callable, Sequence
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


@dataclass(frozen=True)
class Other:
    """A block that the parent depends on: its target, its declared
    generator ("module:function", `reference`, and the generator itself),
    and the modules of its sources, whose generators are its code too."""

    target: str
    reference: str
    generator: Generator[Any]
    modules: frozenset[str]


def other(argument: str) -> Other:
    """The block that an `--other` argument names."""
    target, reference, modules = argument.split("|")
    return Other(
        target,
        reference,
        generator(reference),
        frozenset(module for module in modules.split(",") if module),
    )


def whose(
    made: Generator[Any], parent: Generator[Any] | None, others: Sequence[Other]
) -> tuple[str, Other] | None:
    """Whose code `made`, the generator of a module that a parent places,
    is: None for the parent's own, whose generator is `parent`, and else
    how to name the generator ("module:function") and the other block,
    one of `others`, whose code it is: the block that declares it, the same
    object, or else the one in whose sources it is defined. A generator
    that none of them declares or defines is the parent's own, as a
    helper's."""
    if made is parent:
        return None
    owner = next((o for o in others if o.generator is made), None)
    reference = owner.reference if owner else f"{made.module}:{made.name}"
    if owner is None:
        owner = next((o for o in others if made.module in o.modules), None)
    return None if owner is None else (reference, owner)
