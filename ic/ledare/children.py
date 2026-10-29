"""The children test of a block, `<name>_<pdk>_children`: that every
module that another block's code makes, in the block's schematic and in the
benches of its spec, has the generator and the parameters of one of the
block's children, the targets that its BUILD file names in `children`, on
the process (proposals/done/block_instances.md, "Children").

Each module that a generator made is classified, in this order:

1. A child's, if a child's generator made it at the child's parameters.
   The test doesn't look inside it: the child's own tests check what it
   places.
2. Misplaced, if a child's generator made it at other parameters.
3. The block's own, if the block's generator made it, wherever that is
   defined (the low-offset OTA's is the OTA's), or if no other block's code
   made it (4): the test looks inside it, for the blocks that it places,
   but doesn't check it, so an array's unit cell needs no target of its
   own.
4. Misplaced, if another block's code made it: the declared generator of a
   block that the parent depends on (`--other`), the same object, or else
   a generator defined in one of that block's modules, its sources.

A module without a generator, such as a bench's, is its maker's, and the
test looks inside it.

The benches are those that the spec's tests declare, at each of their
conditions, as the first stage of their measurements builds them, and
every DC state that the spec declares (`@operating_point`) at the nominal
condition: a block that a bench places is a use too. Nothing is simulated,
so a later stage of a measurement, or a DC state at another condition,
must not place a block that these don't.

A sweep classifies each of its variants alike, with the same arguments,
and reports what this test would fail for rather than failing
(`undeclared`, which ic/ledare/sweep/sweep.py calls): a sweep may vary a
child's fields.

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
from dataclasses import dataclass, replace
from pathlib import Path
from typing import Any, Literal

from google.protobuf import text_format
from google.protobuf.message import Message
from python.runfiles import runfiles

from ic.ledare import arguments, parameters
from ic.ledare import child as child_lib
from ic.ledare import requirements as requirements_lib
from ic.ledare.child import Child, Other
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.schematic.schematic import Block, Generator, Origin
from ic.ledare.spec import preparation
from ic.ledare.spec import spec as spec_lib
from ic.ledare.spec.bench import Simulation, Step
from ic.ledare.spec.conditions import nominal


@dataclass(frozen=True)
class Misplaced:
    """A module that another block's code made, which a parent places at
    parameters that none of its children has: a cell that no target
    declares. It is named by its first instance, `instance`, with how many
    `more` instances there are, by every path to it; and by the generator
    that made it, "module:function". If a child's generator made it,
    `child` is the nearest of those children (see `undeclared`), and
    `differences` how their parameters differ; otherwise `owner` is the
    other block whose code made it."""

    instance: str
    more: int
    generator: str
    child: Child | None
    differences: tuple[str, ...]
    owner: Other | None

    @property
    def target(self) -> str:
        """The nearest child's target, or else the other block's."""
        found = self.child or self.owner
        assert found is not None
        return found.target

    def describe(self, children: Sequence[Child]) -> str:
        """The test's line for it, with the parent's `children` (`wording`)."""
        return wording(
            self.instance,
            self.more,
            self.generator,
            self.differences,
            child=self.child.describe() if self.child else "",
            owner=self.owner.target if self.owner else "",
            children=[child.describe() for child in children],
        )


def wording(
    instance: str,
    more: int,
    generator: str,
    differences: Sequence[str],
    child: str = "",
    owner: str = "",
    children: Sequence[str] | None = None,
) -> str:
    """How the test names a misplaced module, and a sweep's table an
    undeclared instance: `instance`, the path of its first instance, after
    the root's name and a colon, with `more` instances; `generator`, what
    made it; and what is wrong with it. That is `child`, the nearest child,
    as "<field> (<target>)", and how their parameters differ,
    `differences`; or else `owner`, the target of the other block whose
    code made it, and the parent's `children`, each as "<field>
    (<target>)", none of which it is, or None where they aren't known, as
    in a sweep's report."""
    if child:
        why = (
            f"made by {generator} at parameters that are no child's: they "
            f"differ from {child}'s in " + "; ".join(differences)
        )
    else:
        if children is None:
            which = "no child"
        elif children:
            which = f"none of the children ({', '.join(children)})"
        else:
            which = "no child, as the block names none"
        why = (
            f"made by {generator}, the code of {owner}, which is {which}: "
            "name its target in children"
        )
    return f"{instance}: {why}" + (
        f" (and {more} more instance{'s' if more > 1 else ''})" if more else ""
    )


def undeclared(
    roots: Iterable[tuple[str, Block]],
    generator: Generator[Any],
    children: Sequence[Child],
    others: Sequence[Other] = (),
    parameters: Message | None = None,
) -> list[Misplaced]:
    """What `roots`, each the name of a block and the block, place that
    another block's code made without the generator and the parameters of
    one of `children`, each named by its path in the root, after the
    root's name and a colon, or alone for a root named "", the parent's
    schematic. `generator` is the parent's, and `others` the blocks that it
    depends on, whose code is another block's.

    A module of a child's generator is compared with the nearest of those
    children: given the parent's `parameters`, one whose field there holds
    the module's parameters, as a sweep's variant that changes the field
    places it; else the one whose parameters differ from the module's in
    the fewest fields, the first of them.

    Each module is named by its first instance, with how many more there
    are, by every path to it in a root: the arrays of a pair are one
    module, and a misplaced module inside a block of the parent's own
    placed twice has two instances. A block that an earlier root looked
    inside isn't looked inside again: the parent's schematic is placed
    again in each of its benches, which the test looks inside once."""
    found: dict[int, Misplaced] = {}
    # The blocks that earlier roots looked inside.
    looked: set[int] = set()

    def visit(block: Block, prefix: str, inside: set[int]) -> None:
        for name, placed in sorted(block.blocks.items()):
            where = prefix + name
            origin = placed.origin
            problem = (
                "own"
                if origin is None
                else _problem(origin, generator, children, others, parameters)
            )
            if isinstance(problem, Misplaced):
                first = found.get(id(placed))
                found[id(placed)] = (
                    replace(problem, instance=where)
                    if first is None
                    else replace(first, more=first.more + 1)
                )
            elif problem == "own" and id(placed) not in looked:
                inside.add(id(placed))
                visit(placed, where + "/", inside)

    for name, root in roots:
        if id(root) in looked:
            continue
        inside = {id(root)}
        visit(root, f"{name}: " if name else "", inside)
        looked |= inside
    return list(found.values())


def misplaced(
    roots: Iterable[tuple[str, Block]],
    generator: Generator[Any],
    children: Sequence[Child],
    others: Sequence[Other] = (),
) -> list[str]:
    """The test's lines for what `roots` place that `undeclared` finds, one
    each (`Misplaced.describe`)."""
    return [
        found.describe(children)
        for found in undeclared(roots, generator, children, others)
    ]


def _problem(
    origin: Origin,
    generator: Generator[Any],
    children: Sequence[Child],
    others: Sequence[Other],
    parameters: Message | None,
) -> Misplaced | Literal["child's", "own"]:
    """What is wrong with a module that `origin` made: nothing for a
    child's, nor for the parent's own, which the test looks inside, and
    else the misplaced module, without its instances (see the module's
    docstring for the order)."""
    made = origin.generator
    by = [child for child in children if child.generator is made]
    if any(child.parameters == origin.parameters for child in by):
        return "child's"
    if by:

        def distance(child: Child) -> tuple[bool, int]:
            held = (
                parameters is not None
                and getattr(parameters, child.field) == origin.parameters
            )
            return not held, len(differences(origin.parameters, child.parameters))

        nearest = min(by, key=distance)
        return Misplaced(
            instance="",
            more=0,
            generator=nearest.reference,
            child=nearest,
            differences=tuple(differences(origin.parameters, nearest.parameters)),
            owner=None,
        )
    found = child_lib.whose(made, generator, others)
    if found is None:
        return "own"
    reference, owner = found
    return Misplaced(
        instance="",
        more=0,
        generator=reference,
        child=None,
        differences=(),
        owner=owner,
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
    the first stage of each measurement builds them, and each DC state and
    each activity that its spec declares at the nominal condition, each
    with the name of what declares it: "bench
    <test>/<condition>/<bench>/<sample>/<measurement>/<simulation>", each a
    position, "operating point <method>" or "activity <method>"."""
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
    for state in spec_lib.dc_states(type(instance)):
        found.append(
            (f"operating point {state.name}", state.testbench(instance, condition))
        )
    for declared in spec_lib.activities(type(instance)):
        found.append(
            (
                f"activity {declared.name}",
                declared.activity(instance, condition).testbench,
            )
        )
    return found


def _runfile(path: str) -> Path:
    """The file at `path` in the runfiles, or at `path` if it is absolute."""
    files = runfiles.Create()
    located = files.Rlocation(path) if files is not None else None
    if located is None:
        raise FileNotFoundError(f"{path} is not in the runfiles")
    return Path(located)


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
    others = [child_lib.other(argument) for argument in args.other]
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
