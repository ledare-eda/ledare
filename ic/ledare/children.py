"""The children test of a block, `<name>_<pdk>_children`: that every
module that another block's code makes, in the block's schematic and in the
benches of its spec, has the generator and the parameters of one of the
block's children, the targets that its BUILD file names in `children`, on
the process (proposals/block_instances.md, "Children").

Each module that a generator made is classified, in this order:

1. A child's, if a child's generator made it at the child's parameters.
   The test doesn't look inside it: the child's own tests check what it
   places.
2. Misplaced, if a child's generator made it at other parameters.
3. The block's own, if the block's generator made it, wherever that is
   defined (the fast OTA's is the OTA's), or if no other block's code made
   it (4): the test looks inside it, for the blocks that it places, but
   doesn't check it, so an array's unit cell needs no target of its own.
4. Misplaced, if another block's code made it: the declared generator of a
   block that the parent depends on (`--other`), the same object, or else
   a generator defined in one of that block's modules, its sources.

A module without a generator, such as a bench's, is its maker's, and the
test looks inside it.

The benches are those that the spec's tests declare, at each of their
conditions, as the first stage of their measurements builds them, and the
spec's operating point at the nominal condition: a block that a bench
places is a use too. Nothing is simulated, so a later stage of a
measurement, or an operating point at another condition, must not place a
block that these don't.

Usage (see `_children_test` in ic/ledare/ledare.bzl):

    children --block=<label> --generator=module:function --pdk=<pdk>
             --parameters-file=<rlocation>
             [--spec=module:Class [--requirements-file=<rlocation>]]
             [--child=<field>|<target>|<module:function>|<rlocation> ...]
             [--other=<target>|<module:function>|<module>,... ...]

An argument `@<rlocation>` is a file of arguments, one a line, named by its
path in the runfiles, which BUILD writes from the LedareBlockInfo of the
block, of its children and of the blocks that it depends on.
"""

from __future__ import annotations

import argparse
import importlib
import sys
from collections.abc import Iterable, Sequence
from dataclasses import dataclass
from pathlib import Path
from typing import Any

from google.protobuf import text_format
from google.protobuf.message import Message
from python.runfiles import runfiles

from ic.ledare import arguments, parameters
from ic.ledare import child as child_lib
from ic.ledare import requirements as requirements_lib
from ic.ledare.child import Child
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.schematic.schematic import Block, Generator, Origin
from ic.ledare.spec import preparation
from ic.ledare.spec import spec as spec_lib
from ic.ledare.spec.bench import Simulation, Step
from ic.ledare.spec.conditions import nominal


@dataclass(frozen=True)
class Other:
    """A block that the parent depends on: its target, its declared
    generator ("module:function", `reference`, and the generator itself),
    and the modules of its sources, whose generators are its code too."""

    target: str
    reference: str
    generator: Generator[Any]
    modules: frozenset[str]


def misplaced(
    roots: Iterable[tuple[str, Block]],
    generator: Generator[Any],
    children: Sequence[Child],
    others: Sequence[Other] = (),
) -> list[str]:
    """What `roots`, each the name of a block and the block, place that
    another block's code made without the generator and the parameters of
    one of `children`, one line each, naming the instance by its path in
    the root, after the root's name and a colon, or alone for a root named
    "", the parent's schematic. `generator` is the parent's, and `others`
    the blocks that it depends on, whose code is another block's.

    Each module is named by its first instance, with how many more there
    are: the arrays of a pair are one module, and the parent's schematic
    is placed again in each of its benches, which the test looks inside
    once."""
    found: dict[int, tuple[str, str, int]] = {}
    visited: set[int] = set()

    def visit(block: Block, prefix: str) -> None:
        if id(block) in visited:
            return
        visited.add(id(block))
        for name, placed in sorted(block.blocks.items()):
            where = prefix + name
            origin = placed.origin
            problem = (
                None
                if origin is None
                else _problem(origin, generator, children, others)
            )
            if problem == "":
                continue
            if problem is None:
                visit(placed, where + "/")
                continue
            first, why, more = found.get(id(placed), (where, problem, -1))
            found[id(placed)] = (first, why, more + 1)

    for name, root in roots:
        visit(root, f"{name}: " if name else "")
    return [
        f"{where}: {why}"
        + (f" (and {more} more instance{'s' if more > 1 else ''})" if more else "")
        for where, why, more in found.values()
    ]


def _problem(
    origin: Origin,
    generator: Generator[Any],
    children: Sequence[Child],
    others: Sequence[Other],
) -> str | None:
    """What is wrong with a module that `origin` made: "" for a child's, None
    for the parent's own, which the test looks inside, and else why it is
    misplaced (see the module's docstring for the order)."""
    made = origin.generator
    by = [child for child in children if child.generator is made]
    if any(child.parameters == origin.parameters for child in by):
        return ""
    if by:
        nearest = min(
            by, key=lambda child: len(differences(origin.parameters, child.parameters))
        )
        return (
            f"made by {nearest.reference} at parameters that are no child's: they "
            f"differ from {nearest.describe()}'s in "
            + "; ".join(differences(origin.parameters, nearest.parameters))
        )
    if made is generator:
        return None
    owner = next((other for other in others if other.generator is made), None)
    reference = owner.reference if owner else f"{made.module}:{made.name}"
    if owner is None:
        owner = next((other for other in others if made.module in other.modules), None)
    if owner is None:
        return None
    return (
        f"made by {reference}, the code of {owner.target}, which is "
        + (
            f"none of the children ({', '.join(c.describe() for c in children)})"
            if children
            else "no child, as the block names none"
        )
        + ": name its target in children"
    )


def _text(value: object) -> str:
    """A field's value as a line of text."""
    if isinstance(value, Message):
        text = text_format.MessageToString(value, as_one_line=True)
        return f"{{ {text} }}" if text else "{}"
    if isinstance(value, str):
        return f'"{value}"'
    return str(value)


def differences(message: Message, other: Message, path: str = "") -> list[str]:
    """The fields in which `message` differs from `other`, of the same
    type, each `<path>: <message's value>, not <other's>`."""
    descriptor = message.DESCRIPTOR
    assert descriptor is not None
    found: list[str] = []
    for field in descriptor.fields:
        name = path + field.name
        mine, theirs = getattr(message, field.name), getattr(other, field.name)
        entry = field.message_type
        if entry is not None and entry.GetOptions().map_entry:
            if dict(mine) != dict(theirs):
                found.append(f"{name}: {dict(mine)}, not {dict(theirs)}")
        elif field.is_repeated:
            if list(mine) != list(theirs):
                found.append(
                    f"{name}: [{', '.join(_text(item) for item in mine)}], not "
                    f"[{', '.join(_text(item) for item in theirs)}]"
                )
        elif field.has_presence and message.HasField(field.name) != other.HasField(
            field.name
        ):
            found.append(
                f"{name}: {_text(mine) if message.HasField(field.name) else 'unset'}, "
                f"not {_text(theirs) if other.HasField(field.name) else 'unset'}"
            )
        elif entry is not None:
            found += differences(mine, theirs, name + ".")
        elif mine != theirs:
            found.append(f"{name}: {_text(mine)}, not {_text(theirs)}")
    return found


def benches(instance: spec_lib.Spec) -> list[tuple[str, Block]]:
    """The benches of `instance`'s tests, at each of their conditions, as
    the first stage of each measurement builds them, and its operating
    point at the nominal condition, each with the name of what declares
    it: "bench <test>/<condition>/<bench>/<sample>/<measurement>/<simulation>",
    each a position, or "operating point"."""
    found: list[tuple[str, Block]] = []
    for entry in preparation.Catalog(instance).entries:
        method, call = entry.call.method(), entry.call
        prepared = method.prepare(entry.bench, *call.args, **call.kwargs)
        if isinstance(prepared, Simulation):
            simulations: tuple[Simulation, ...] = (prepared,)
        elif isinstance(prepared, Step):
            simulations = prepared.simulations
        else:
            simulations = prepared
        for number, simulation in enumerate(simulations):
            found.append((f"bench {entry.id}/{number}", simulation.bench))
    condition = next(iter(nominal.resolve(instance.pdk)))
    operating_point = instance.operating_point(condition)
    if operating_point is not None:
        found.append(("operating point", operating_point))
    return found


def _runfile(path: str) -> Path:
    """The file at `path` in the runfiles, or at `path` if it is absolute."""
    files = runfiles.Create()
    located = files.Rlocation(path) if files is not None else None
    if located is None:
        raise FileNotFoundError(f"{path} is not in the runfiles")
    return Path(located)


def _other(argument: str) -> Other:
    target, reference, modules = argument.split("|")
    return Other(
        target,
        reference,
        child_lib.generator(reference),
        frozenset(module for module in modules.split(",") if module),
    )


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--block", required=True)
    parser.add_argument("--generator", required=True)
    parser.add_argument("--pdk", required=True)
    parser.add_argument("--parameters-file", required=True)
    parser.add_argument("--spec")
    parser.add_argument("--requirements-file")
    parser.add_argument("--child", action="append", default=[])
    parser.add_argument("--other", action="append", default=[])
    args = arguments.parse(parser, argv)
    if args.requirements_file and not args.spec:
        parser.error("--requirements-file is the spec's, with --spec")
    generator = child_lib.generator(args.generator)
    pdk = pdk_lib.load(args.pdk)
    params = parameters.parse(
        _runfile(args.parameters_file).read_text(),
        generator.parameters_type,
        args.parameters_file,
    )
    children = [child_lib.parse(argument, _runfile) for argument in args.child]
    others = [_other(argument) for argument in args.other]
    schematic = generator(params, pdk)
    roots = [("", schematic)]
    if args.spec:
        module_name, _, attribute = args.spec.partition(":")
        spec_class = getattr(importlib.import_module(module_name), attribute)
        if not (isinstance(spec_class, type) and issubclass(spec_class, spec_lib.Spec)):
            raise TypeError(f"{args.spec} is not a Spec")
        requirements = requirements_lib.read(
            spec_class,
            _runfile(args.requirements_file) if args.requirements_file else None,
            f"{args.block} on {pdk.name}",
        )
        roots += benches(spec_class(schematic, pdk, params, requirements=requirements))
    problems = misplaced(roots, generator, children, others)
    name = f"{args.block} on {pdk.name}"
    if problems:
        print(
            f"{name} places modules that other blocks' code makes but that "
            "aren't its children's, the targets of its BUILD file's children "
            "at their parameters on the process:"
        )
        for problem in problems:
            print(f"  {problem}")
        return 1
    where = "the schematic" + (
        f" and {len(roots) - 1} benches" if len(roots) > 1 else ""
    )
    print(
        f"{name}: every module that another block's code makes, in {where}, "
        "is a child's at its parameters: "
        + (", ".join(child.describe() for child in children) or "none")
    )
    for child in children:
        text = text_format.MessageToString(child.parameters, as_one_line=True)
        print(f"  {child.field}: {text or '(none set)'}")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
