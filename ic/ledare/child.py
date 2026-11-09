"""A parent's child, as BUILD passes it to the tools that read it: the
merger, which fills in the parent's parameters (merged_parameters.py), and
the children test (children.py); and whose code a module is, which the
children test and the matching test (ic/ledare/signoff/matching/matching.py) tell
from the other blocks that the parent depends on.

BUILD writes each child from the child's LedareBlockInfo as one argument,
`--child=<field>|<target>|<module:function>|<path>`: the field of the
parent's parameters that it fills in, its label, its generator and its
built parameter file on the process (see `_block_parameters` in
ic/ledare/ledare.bzl); for the children test, each followed by
`--child-use=<field>|<module:Class>|<requirements path>`, the child's
use: its spec and its requirements on the process, which the test's
`cooler` reads, the path empty for a child that has no electromigration
check, which states no lifetime: whose target's `unchecked` names
`electromigration`, or that has no layout (`_child_arguments`).
It writes each other block that
the parent depends on as `--other=<target>|<module:function>|<module>,...`:
its label, its declared generator and the modules of its sources
(`_other_arguments`).
"""

from __future__ import annotations

import importlib
from collections.abc import Callable, Sequence
from dataclasses import dataclass, replace
from pathlib import Path
from typing import Any

from google.protobuf.message import Message

from ic.ledare import parameters, requirements
from ic.ledare.schematic.schematic import Generator
from ic.ledare.spec.spec import Spec


@dataclass(frozen=True)
class Child:
    """A child of the parent: the field of the parent's parameters that it
    fills in, its target, its generator ("module:function", `reference`,
    and the generator itself), and its parameters on the process, read
    from the file at `path`; and where BUILD gives it, its use: its spec
    ("module:Class") and its requirements on the process, read through the
    spec's requirements type."""

    field: str
    target: str
    reference: str
    # Of any parameters message, as `Origin.generator` is.
    generator: Generator[Any]
    path: str
    parameters: Message
    # The child's spec, "" where BUILD doesn't give the child's use (to the
    # merger, a sweep and the electromigration test); and its requirements,
    # None there and for a child that has no electromigration check, which
    # states no lifetime: whose target's `unchecked` names
    # `electromigration`, or that has no layout.
    spec: str = ""
    requirements: Message | None = None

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


def with_uses(
    children: Sequence[Child],
    uses: Sequence[str],
    locate: Callable[[str], Path] = Path,
) -> list[Child]:
    """`children` with their uses, from `--child-use` arguments,
    "<field>|<module:Class>|<requirements path>": each child's spec and its
    requirements, read from the file that `locate` finds through the
    spec's requirements type, or none for an empty path. Raises ValueError
    for a use of no child's field, two of one, and a child without one."""
    found: dict[str, tuple[str, str]] = {}
    for argument in uses:
        field, spec, path = argument.split("|")
        if field in found:
            raise ValueError(f"--child-use gives {field}'s use twice")
        found[field] = (spec, path)
    fields = {child.field for child in children}
    if stray := sorted(set(found) - fields):
        raise ValueError(f"--child-use names no child's field: {', '.join(stray)}")
    if missing := sorted(fields - set(found)):
        raise ValueError(f"--child-use gives no use of {', '.join(missing)}")
    return [
        replace(
            child,
            spec=found[child.field][0],
            requirements=requirements.read(
                spec_class(found[child.field][0]),
                locate(found[child.field][1]),
                child.target,
            )
            if found[child.field][1]
            else None,
        )
        for child in children
    ]


def spec_class(reference: str) -> type[Spec[Any, Any]]:
    """The spec class that `reference`, "module:Class", names."""
    module_name, _, attribute = reference.partition(":")
    if not attribute:
        raise ValueError(f"expected module:Class, got {reference!r}")
    imported = getattr(importlib.import_module(module_name), attribute)
    if not (isinstance(imported, type) and issubclass(imported, Spec)):
        raise TypeError(f"{reference} is not a Spec")
    return imported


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
