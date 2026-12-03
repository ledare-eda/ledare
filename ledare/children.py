# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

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
(`undeclared`, which ledare/sweep/sweep.py calls): a sweep may vary a
child's fields.

The test also checks that each child's use runs no cooler than the
block's (`cooler`): a die has one temperature, so each child's use states
a junction temperature at least the block's, and where a child's supply
port joins one of the block's supply ports' nets, supplies that cover the
block's range, as its requirements' `ledare.Lifetime` states them
(decisions/specs.md, "A child's use runs no cooler than its parent's, ...").
A child that has no electromigration check, whose target's `unchecked`
names it or that has no layout, states none and is exempt, and so is
every child of a block that has none.

Usage (see `_children_test` in ledare/ledare.bzl):

    children --block=<label> --generator=<rlocation> --pdk=<pdk>
             --parameters-file=<rlocation>
             [--spec=module:Class [--requirements-file=<rlocation>]]
             [--no-layout]
             [--listed=electromigration|<rlocation>]
             [--listed-child=<target>|electromigration|<rlocation> ...]
             [--child=<field>|<target>|<rlocation>|<rlocation>
              --child-use=<field>|<module:Class>|<rlocation or ""> ...]
             [--other=<target>|<rlocation>|<module>,... ...]

`--generator` is the block's generator file, and a child's and another
block's are theirs (ledare/block.py), each by its path in the runfiles; a
test of Ledare's names a generator that Python makes by "module:function"
(ledare/child.py, `generator`).

An argument `@<rlocation>` is a file of arguments, one a line, named by its
path in the runfiles, which BUILD writes from the LedareBlockInfo of the
block, of its children and of the blocks that it depends on.
"""

from __future__ import annotations

import argparse
import sys
from collections.abc import Callable, Collection, Iterable, Mapping, Sequence
from dataclasses import dataclass, replace
from pathlib import Path
from typing import Any, Literal

from google.protobuf import text_format
from google.protobuf.message import Message
from python.runfiles import runfiles

from ledare import arguments, parameters
from ledare import child as child_lib
from ledare import requirements as requirements_lib
from ledare.block_spec import spec_class
from ledare.child import Child, Other
from ledare.circuit import circuit_pb2
from ledare.parameters_pb2 import Lifetime
from ledare.pdk import pdk as pdk_lib
from ledare.quantity import quantity
from ledare.schematic.schematic import Block, Generator, Origin
from ledare.signoff.reading_tests import arguments as listing_arguments
from ledare.spec import spec as spec_lib
from ledare.spec.conditions import nominal


@dataclass(frozen=True)
class Misplaced:
    """A module that another block's code made, which a parent places at
    parameters that none of its children has: a cell that no target
    declares. It is named by its first instance, `instance`, with how many
    `more` instances there are, by every path to it; and by the generator
    that made it, "module:function". If a child's generator made it,
    `child` is the nearest of those children (see `undeclared`), and
    `differences` how their parameters differ; otherwise `owner` is the
    other block whose code made it. The generator is named as messages name
    it (`Generator.reference`)."""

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


@dataclass(frozen=True)
class Parent:
    """The block whose children the test checks, as `cooler` reads it: its
    target, the process, its generator, its schematic there, and its
    requirements there, None where it has no electromigration check, whose
    target's `unchecked` names it or that has no layout, which exempts its
    children."""

    target: str
    pdk: str
    generator: Generator[Any]
    schematic: Block
    requirements: Message | None


def cooler(
    parent: Parent, children: Sequence[Child], others: Sequence[Other] = ()
) -> list[str]:
    """What the uses of `children`, the parent's, which give their uses
    (`Child.spec`), state of where their chips run for their lifetimes
    that a die doesn't allow, against the parent's, as their requirements'
    `ledare.Lifetime` states them, found by its type: a junction
    temperature cooler than the parent's, as a die has one; and where the
    child's supply port joins one of the parent's supply ports' nets
    (`supplied`), supplies that don't cover the parent's, from its lowest
    to its highest, as on one supply the child sees what the parent does. A
    child that has no electromigration check (no requirements), whose
    target's `unchecked` names it or that has no layout, is exempt, and so
    is every child of a parent that has none. `others` are the other blocks
    that the parent depends on, as `misplaced` takes them, inside whose
    modules it doesn't look. A use that states no lifetime where it must is
    named too."""
    for child in children:
        if not child.spec:
            raise ValueError(
                f"{child.describe()}: no --child-use gives its use, its spec and "
                "its requirements, which cooler reads"
            )
    checked = [child for child in children if child.requirements is not None]
    if parent.requirements is None or not checked:
        return []
    try:
        stated = requirements_lib.lifetime(
            parent.requirements, parent.target, parent.pdk
        )
    except requirements_lib.RequirementError as error:
        return [str(error)]
    joined = supplied(parent.schematic, parent.generator, children, others)
    problems: list[str] = []
    for child in checked:
        assert child.requirements is not None
        try:
            own = requirements_lib.lifetime(
                child.requirements, child.target, parent.pdk
            )
        except requirements_lib.RequirementError as error:
            problems.append(str(error))
            continue
        hot = quantity.value_in(stated.temperature, "degC")
        cold = quantity.value_in(own.temperature, "degC")
        if cold < hot:
            problems.append(
                f"{child.describe()} states a junction temperature of {cold:g} °C, "
                f"cooler than {parent.target}'s {hot:g} °C on {parent.pdk}: a die "
                "has one temperature, so the child's target would be qualified "
                "for a longer life than it gets there; place a variant of it "
                "that states the parent's"
            )
        joins = joined.get(child.field, [])
        if joins and not _covers(own, stated):
            instance, port, net = joins[0]
            more = len(joins) - 1
            problems.append(
                f"{child.describe()} states supplies of {_scales(own)} of the "
                f"nominal, which don't cover {parent.target}'s {_scales(stated)} "
                f"on {parent.pdk}, though {instance}'s supply port {port} joins "
                f"the parent's supply {net}"
                + (
                    f" (and {more} more instance{'s' if more > 1 else ''})"
                    if more
                    else ""
                )
                + ": place a variant of it that states the parent's range"
            )
    return problems


def _covers(child: Lifetime, parent: Lifetime) -> bool:
    """Whether `child`'s supplies reach from at most the parent's lowest
    to at least its highest."""
    return min(child.supply_scales) <= min(parent.supply_scales) and max(
        child.supply_scales
    ) >= max(parent.supply_scales)


def _scales(use: Lifetime) -> str:
    """A use's supplies, for people: "0.9 to 1.1"."""
    low, high = min(use.supply_scales), max(use.supply_scales)
    return f"{low:g}" if low == high else f"{low:g} to {high:g}"


def supplied(
    schematic: Block,
    generator: Generator[Any],
    children: Sequence[Child],
    others: Sequence[Other] = (),
) -> dict[str, list[tuple[str, str, str]]]:
    """Where a child's supply port joins one of the supply ports' nets of
    `schematic`, the parent's, made by `generator`: by the child's field,
    each instance of it, by its path in the schematic, with the port and
    the parent's net, through the parent's own modules (`misplaced`'s
    classes) and not into another block's. A port is a supply by its role
    (`supply`), not a ground (`ground`), whose supply no use scales."""
    found: dict[str, list[tuple[str, str, str]]] = {}
    supplies = {
        port.name
        for port in schematic.module.ports
        if port.role == circuit_pb2.Port.SUPPLY
    }

    def visit(block: Block, prefix: str, outer: Mapping[str, str]) -> None:
        connections = {i.name: i.connections for i in block.module.netlist.instances}
        for name, placed in sorted(block.blocks.items()):
            nets = {c.port: outer.get(c.net, "") for c in connections[name]}
            origin = placed.origin
            problem = (
                "own"
                if origin is None
                else _problem(origin, generator, children, others, None)
            )
            if problem == "child's":
                assert origin is not None
                child = next(
                    c
                    for c in children
                    if c.generator is origin.generator
                    and c.parameters == origin.parameters
                )
                for port in placed.module.ports:
                    net = nets.get(port.name, "")
                    if port.role == circuit_pb2.Port.SUPPLY and net in supplies:
                        found.setdefault(child.field, []).append(
                            (prefix + name, port.name, net)
                        )
            elif problem == "own":
                visit(placed, f"{prefix}{name}/", nets)

    visit(schematic, "", {net: net for net in supplies})
    return found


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
    """The testbenches of each DC state and each activity that `instance`'s
    spec declares, at the nominal condition, each with the name of what
    declares it: "operating point <method>" or "activity <method>". A spec
    of data's tests' benches place no block's module but the block under
    test and its own instances (`dut()`, `driver(dut(...))`), which the
    block's circuit holds."""
    found: list[tuple[str, Block]] = []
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


def with_uses(
    children: Sequence[Child],
    uses: Sequence[str],
    locate: Callable[[str], Path] = Path,
    exempt: Collection[str] = (),
    skip_requirements: bool = False,
) -> list[Child]:
    """`children` with their uses, from `--child-use` arguments, which the
    children test alone is given (child.py's docstring),
    "<field>|<module:Class>|<requirements path>": each child's spec and its
    requirements, read from the file that `locate` finds through the
    spec's requirements type, or none when `skip_requirements` is true (the
    parent is exempt from `cooler`), for an empty path, or for a child target
    in `exempt` (whose exceptions file opts out of electromigration). Raises
    ValueError for a use of no child's field, two of one, and a child without
    one."""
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
            requirements=requirements_lib.read(
                spec_class(found[child.field][0], "Class"),
                locate(found[child.field][1]),
                child.target,
            )
            if not skip_requirements
            and found[child.field][1]
            and child.target not in exempt
            else None,
        )
        for child in children
    ]


def _runfile(path: str) -> Path:
    """The file at `path` in the runfiles, or at `path` if it is absolute."""
    files = runfiles.Create()
    located = files.Rlocation(path) if files is not None else None
    if located is None:
        raise FileNotFoundError(f"{path} is not in the runfiles")
    return Path(located)


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser(allow_abbrev=False)
    parser.add_argument("--block", required=True)
    parser.add_argument("--generator", required=True)
    parser.add_argument("--pdk-manifest", required=True)
    parser.add_argument("--parameters-file", required=True)
    parser.add_argument("--spec")
    parser.add_argument("--requirements-file")
    parser.add_argument("--no-layout", action="store_true")
    parser.add_argument("--listed", action="append", default=[])
    parser.add_argument("--listed-child", action="append", default=[])
    parser.add_argument("--child", action="append", default=[])
    parser.add_argument("--child-use", action="append", default=[])
    parser.add_argument("--other", action="append", default=[])
    args = arguments.parse(parser, argv)
    if args.requirements_file and not args.spec:
        parser.error("--requirements-file is the spec's, with --spec")
    # Whether the block has no electromigration check (no layout, no spec, or
    # an `electromigration` opt-out in its exceptions file), which exempts its
    # children from `cooler`.
    opted_out = False
    if args.listed:
        listed_unchecked = listing_arguments.opted_out(
            args.listed, ("electromigration",)
        )
        opted_out = "electromigration" in listed_unchecked
    parent_exempt = args.no_layout or opted_out or not args.spec
    exempt: set[str] = set()
    if args.listed_child and not parent_exempt:
        child_unchecked = listing_arguments.children_opted_out(
            args.listed_child, ("electromigration",)
        )
        exempt = {
            target
            for target, checks in child_unchecked.items()
            if "electromigration" in checks
        }
    generator = child_lib.generator(args.generator, locate=_runfile)
    pdk = pdk_lib.from_manifest(_runfile(args.pdk_manifest))
    params = parameters.read_file(
        _runfile(args.parameters_file),
        generator.parameters_type,
        args.parameters_file,
    )
    children = with_uses(
        [child_lib.parse(argument, _runfile) for argument in args.child],
        args.child_use,
        _runfile,
        exempt=exempt,
        skip_requirements=parent_exempt,
    )
    others = [child_lib.other(argument, _runfile) for argument in args.other]
    schematic = generator(params, pdk)
    roots = [("", schematic)]
    requirements: Message | None = None
    if args.spec:
        made = spec_class(args.spec, "Class")
        requirements = requirements_lib.read(
            made,
            _runfile(args.requirements_file) if args.requirements_file else None,
            f"{args.block} on {pdk.name}",
        )
        roots += benches(made(schematic, pdk, params, requirements=requirements))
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
    hotter = cooler(
        Parent(
            args.block,
            pdk.name,
            generator,
            schematic,
            None if parent_exempt else requirements,
        ),
        children,
        others,
    )
    if hotter:
        print(
            f"{name} places children whose uses run cooler than its own, or "
            "on less of its supplies' range, or state no lifetime:"
        )
        for problem in hotter:
            print(f"  {problem}")
    if problems or hotter:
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
