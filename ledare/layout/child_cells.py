"""The cells of the blocks that a layout places, as data.

A parent's layout places each block that its schematic instantiates as the
cell that the block's own layout drew, never drawing it itself
(decisions/layout_library.md, "A placed block's cell is the one that its
own layout drew, given to the parent as data, ..."). The cells come as a
`Library` each, its top cell the child's, with what drew them: the child's
schematic generator and the parameters that its layout was drawn from, by
which `ChildCells.cell` finds the cell of an instance from the generator
and the parameters that made the instance's block (`Block.origin`), for a
test's fixture that places it by the cell's own `Cell.place`. A row
of cells that the rows' placement places (`Layout.place_rows`'s
`instances`) finds each instance's cell by its module's name instead, the
Library's `top`, which needs no origin: a stick diagram's parent, whose
schematic the draw step reads from its circuit, is given its children's
Libraries alone (`ChildCell.of_library`).

The build gives a parent's layout action the cells that its children's own
layout actions drew (ledare/layout/generate.py, `--child-cells`); a tool or
a test that draws a parent in its process, at parameters that no target
declares, draws the children first, with their own layout generators, and
hands their cells over the same way (`drawn`): each by the layout of the
child of the parent's target that lays it out, which the build gives such
a tool as `--child-layout` arguments (`child_layouts`), as the parent's
target declares its children, and theirs in turn.
"""

from __future__ import annotations

import importlib
from collections.abc import Callable, Iterable, Iterator, Mapping, Sequence
from dataclasses import dataclass
from pathlib import Path
from typing import TYPE_CHECKING, Any, Protocol

from google.protobuf.message import Message

from ledare import parameters
from ledare.layout import cell_pb2
from ledare.layout.cell import Cell, from_library
from ledare.layout.errors import LayoutError
from ledare.pdk.pdk import Pdk
from ledare.schematic.schematic import Block, Generator, Origin

if TYPE_CHECKING:
    from ledare.layout.layout import Layout, LayoutGenerator


@dataclass(frozen=True)
class ChildCell:
    """The cells that a child's layout drew: `library`, whose top cell is
    the child's, drawn from `parameters` by the layout of the block that
    `generator`, its schematic generator, makes; and `source`, what drew
    them, which errors name ("//blocks/inverter:inverter's layout"). Cells
    given by their module alone (`of_library`) have no generator and no
    parameters, and only a row of cells finds them."""

    generator: Generator[Any] | None
    parameters: Message | None
    library: cell_pb2.Library
    source: str

    @staticmethod
    def of_library(library: cell_pb2.Library, source: str) -> ChildCell:
        """The cells of `library`, from `source`, found by the module that
        they lay out alone (`Library.top`), as a row of cells finds them:
        what a diagram parent's draw step is given of each child."""
        return ChildCell(None, None, library, source)

    @property
    def key(self) -> tuple[int, bytes] | None:
        """What finds the cell by the block's origin (`_key`), None for
        cells given by their module alone."""
        if self.generator is None or self.parameters is None:
            return None
        return _key(self.generator, self.parameters)


def _key(generator: Generator[Any], parameters: Message) -> tuple[int, bytes]:
    """What finds a child's cells: the generator that made its block, by
    its identity, as a layout generator's schematic is held to it, and the
    parameters' bytes."""
    return (id(generator), parameters.SerializeToString(deterministic=True))


class ChildCells:
    """The cells of the blocks that a layout places, each a `ChildCell`:
    found by the generator and the parameters that made an instance's block
    (`cell`, for a fixture that places it by `Cell.place`), or by the
    module that the instance names (`of_module`, for a row of cells). Each
    library is made into a `Cell` once, when first placed, so that the
    instances of one child share it, however they found it."""

    def __init__(self, cells: Iterable[ChildCell] = ()) -> None:
        self._cells: dict[tuple[int, bytes], ChildCell] = {}
        # Those given by their module alone, each once.
        self._modular: list[ChildCell] = []
        for child in cells:
            key = child.key
            if key is None:
                if child not in self._modular:
                    self._modular.append(child)
                continue
            known = self._cells.get(key)
            if known is not None and known.library != child.library:
                assert child.generator is not None
                raise LayoutError(
                    f"the cells of {child.generator.name} at one set of parameters "
                    f"come twice, different: from {known.source} and from "
                    f"{child.source}"
                )
            self._cells.setdefault(key, child)
        self._made: dict[int, Cell] = {}

    def __iter__(self) -> Iterator[ChildCell]:
        return iter([*self._cells.values(), *self._modular])

    def __len__(self) -> int:
        return len(self._cells) + len(self._modular)

    def _made_of(self, child: ChildCell) -> Cell:
        """`child`'s library made into a `Cell`, once."""
        made = self._made.get(id(child))
        if made is None:
            made = from_library(child.library)
            self._made[id(child)] = made
        return made

    def cell(self, name: str, block: Block, pdk: Pdk) -> Cell:
        """The cell of instance `name`, `block`, made by a generator from
        parameters (`block.origin`), on `pdk`: a LayoutError, naming the
        instance, the block and the fix, where none is given, or where the
        cells given are another module's or another PDK's."""
        origin = block.origin
        assert origin is not None
        child = self._cells.get(_key(origin.generator, origin.parameters))
        if child is None:
            raise LayoutError(self._missing(name, block, origin))
        if child.library.pdk != pdk.name:
            raise LayoutError(
                f"{name} ({block.name}): the cells given of it, from "
                f"{child.source}, are drawn on {child.library.pdk}, not on "
                f"{pdk.name}"
            )
        if child.library.top != block.name:
            raise LayoutError(
                f"{name}: the cells given of {origin.generator.name} at its "
                f"parameters, from {child.source}, are of {child.library.top}, "
                f"not of {block.name}, the module that the schematic made"
            )
        return self._made_of(child)

    def of_module(self, name: str, module: str, pdk: Pdk) -> ChildCell:
        """The cells given of instance `name`'s module, `module`, on `pdk`,
        found by the module's name, their Library's `top`, as a row of
        cells finds them (decisions/layout_library.md, "A placed block's
        cell is the one that its own layout drew, ..."), however they were
        given: a LayoutError, naming the instance, the module and the fix,
        where none are, where two given are different, as a layout holds
        one cell of a name, or where they are drawn on another PDK."""
        found: list[ChildCell] = []
        for child in self:
            if child.library.top == module and child.library not in (
                f.library for f in found
            ):
                found.append(child)
        if not found:
            raise LayoutError(
                f"{name}: no cells of its module, {module}, are given. A layout "
                "places a block as the cell that the block's own layout drew, "
                "given to it as data, found by its module's name in a row of "
                "cells: name the block's target in the parent's `children` "
                "(ledare_block), whose layout's cells the build then gives the "
                "parent's layout"
            )
        if len(found) > 1:
            raise LayoutError(
                f"{name}: the cells given of its module, {module}, differ, from "
                f"{' and from '.join(f.source for f in found)}, and a layout holds "
                f"one cell of a name: two different cells are named {module}"
            )
        (child,) = found
        if child.library.pdk != pdk.name:
            raise LayoutError(
                f"{name} ({module}): the cells given of it, from {child.source}, "
                f"are drawn on {child.library.pdk}, not on {pdk.name}"
            )
        return child

    def cell_of(self, child: ChildCell) -> Cell:
        """The `Cell` of `child`, one of these cells (`of_module`), made
        once, as `cell` makes it."""
        return self._made_of(child)

    def _missing(self, name: str, block: Block, origin: Origin) -> str:
        others = sorted(
            {c.source for c in self._cells.values() if c.generator is origin.generator}
        )
        given = (
            f"; its cells are given at other parameters, from {', '.join(others)}"
            if others
            else ""
        )
        return (
            f"{name} ({block.name}) is a block of {origin.generator.name}'s, and "
            "no cells of it are given at the parameters that the schematic gave "
            f"it{given}. A layout places a block as the cell that the block's own "
            "layout drew, given to it as data: name the block's target in the "
            "parent's `children` (ledare_block), whose layout's cells the build "
            "then gives the parent's layout action; a tool or a test that draws "
            "the parent in its process draws the block first and gives its cells "
            "to the layout (ledare.layout.child_cells.drawn, "
            "LayoutGenerator.draw's `children`)"
        )


def read(
    children: Sequence[str],
    cells: Sequence[str],
    locate: Callable[[str], Path] = Path,
) -> ChildCells:
    """The cells that a parent's children's own layout actions drew, as the
    build gives them to a program that draws the parent: each child as a
    `--child` argument, "<field>|<target>|<module:function>|<path>", the
    field of the parent's parameters that it fills in, its target, its
    schematic generator and its built parameter file (ledare/child.py), and
    its cells as a `--child-cells` argument, "<field>|<path>", the binary
    Library that its layout action wrote; each file found by `locate` (a
    runfile's, for a program that `bazel run` runs). A ValueError for cells
    of no child's field, a field's cells given twice, or a child without
    them."""
    paths: dict[str, str] = {}
    for argument in cells:
        field, _, path = argument.partition("|")
        if field in paths:
            raise ValueError(f"--child-cells gives {field}'s cells twice")
        paths[field] = path
    found: list[ChildCell] = []
    for argument in children:
        field, target, reference, path = argument.split("|")
        if field not in paths:
            raise ValueError(f"--child-cells gives no cells of {field} ({target})")
        generator = _generator(reference)
        found.append(
            ChildCell(
                generator,
                parameters.parse(
                    locate(path).read_text(), generator.parameters_type, path
                ),
                cell_pb2.Library.FromString(locate(paths.pop(field)).read_bytes()),
                f"{target}'s layout",
            )
        )
    if paths:
        raise ValueError(f"--child-cells names no child's field: {', '.join(paths)}")
    return ChildCells(found)


def _generator(reference: str) -> Generator[Message]:
    """The schematic generator that `reference`, "module:function", names."""
    module, _, attribute = reference.partition(":")
    imported = getattr(importlib.import_module(module), attribute)
    if not isinstance(imported, Generator):
        raise TypeError(f"{reference} is not a schematic generator")
    found: Generator[Message] = imported
    return found


class Drawer(Protocol):
    """What draws a block's layout in a tool's or a test's process: a
    layout generator of Python's (`LayoutGenerator`), a block's stick
    diagram drawn by the framework's chain of programs
    (ledare/layout/stick/diagram.py, `DiagramLayout`), or a block's
    procedural layout drawn so (ledare/layout/procedural/script_layout.py,
    `ScriptLayout`). `name` names it in errors, and `schematic` is the
    schematic generator that it lays out."""

    @property
    def name(self) -> str: ...

    @property
    def schematic(self) -> Generator[Any]: ...

    def __call__(
        self, parameters: Any, pdk: Pdk, children: ChildCells | None = None
    ) -> Cell:
        """The cell drawn from `parameters` on `pdk`, once."""
        ...

    def draw(
        self, parameters: Any, pdk: Pdk, children: ChildCells | None = None
    ) -> Layout:
        """The layout drawn afresh and finished."""
        ...


@dataclass(frozen=True)
class ChildLayout:
    """The layout of a child that a parent's target declares (`children`,
    ledare_block): `field`, the field of the parent's parameters that the
    child fills in, `layout`, the layout generator of the child's target,
    and `children`, those of the children that the child's target declares
    in turn."""

    field: str
    layout: Drawer
    children: tuple[ChildLayout, ...] = ()


def child_layouts(
    arguments: Sequence[str], resolve: Callable[[str], Drawer] | None = None
) -> tuple[ChildLayout, ...]:
    """The layouts of a parent's children, at any depth, that `--child-layout`
    arguments name, as the build gives them to a tool that draws the parent
    in its process: each "<path>|<module:attribute>", the path of fields
    from the parent's parameters to the child's ("first", or "first.stage"
    for a child of the child in `first`) and its target's layout generator.
    A ValueError for a path given twice, or a child's child whose parent
    isn't given. Each reference is found by `resolve`, which a tool gives
    so that a child drawn from its stick diagram or its script is found too
    (ledare/layout/references.py); by default a layout generator of
    Python's alone."""
    found: dict[str, Drawer] = {}
    for argument in arguments:
        path, _, reference = argument.partition("|")
        if path in found:
            raise ValueError(f"--child-layout gives {path}'s layout twice")
        found[path] = (resolve or _layout)(reference)
    for path in found:
        parent, dot, _ = path.rpartition(".")
        if dot and parent not in found:
            raise ValueError(
                f"--child-layout gives the layout of {path}, but not of {parent}"
            )

    def under(prefix: str) -> tuple[ChildLayout, ...]:
        return tuple(
            ChildLayout(path[len(prefix) :], layout, under(path + "."))
            for path, layout in found.items()
            if path.startswith(prefix) and "." not in path[len(prefix) :]
        )

    return under("")


def _layout(reference: str) -> LayoutGenerator[Any]:
    """The layout generator that `reference`, "module:attribute", names."""
    # Here, as ledare.layout.layout imports this module.
    from ledare.layout.layout import LayoutGenerator

    module, _, attribute = reference.partition(":")
    imported = getattr(importlib.import_module(module), attribute)
    if not isinstance(imported, LayoutGenerator):
        raise TypeError(f"{reference} is not a layout generator")
    found: LayoutGenerator[Any] = imported
    return found


# Which layout draws a block that a parent places, with which the blocks
# that it places in turn, and the children that its target declares, if
# its layout is a declared child's: given the parent's block and the
# child's.
type _Choose = Callable[
    [Block, Block], tuple[Drawer, _Choose, tuple[ChildLayout, ...]] | None
]


def drawn(
    block: Block,
    pdk: Pdk,
    layouts: Iterable[Drawer] | Sequence[ChildLayout],
) -> ChildCells:
    """The cells of the blocks that `block` places, each drawn in this
    process, on `pdk`, from the parameters that `block`'s schematic gave
    it, the blocks that it places drawn so in turn: for a tool or a test
    that draws a parent in its process, as a sweep draws a variant that
    places a child at parameters that no target declares. The build gives
    a parent's layout action the cells that its children's own layout
    actions drew instead.

    `layouts` are either the children that `block`'s target declares, as
    `ChildLayout`s, the layout of each of the blocks that `block` places
    its target's (decisions/layout_library.md, "Blocks' layouts are made
    from the parameters ..."); or, for a fixture, layout generators, any
    of which draws a block at any depth whose generator it lays out, at
    most one a generator (a ValueError for two). Of declared children, a
    block is drawn by the child whose target's layout lays out the
    generator that made it; where two such children's targets have
    different layouts, as a block and its low-offset variant have, by the
    one whose field of the parent's parameters holds the parameters that
    made the block (a ValueError where none does, or two do with different
    layouts). A declared child that no instance is drawn from, but whose
    generator made a block that `block` places, is drawn at its field's
    parameters too, and given by its module where it draws one that
    `block` places, as the build gives a parent every declared child's
    cells (`_unplaced`). An instance whose generator none of `layouts` lays
    out gets no cells, which placing it then names."""
    found = list(layouts)
    declared = [c for c in found if isinstance(c, ChildLayout)]
    if len(declared) == len(found):
        return _drawn(block, pdk, _declared(tuple(declared)), tuple(declared))
    if declared:
        raise TypeError("layouts are either ChildLayouts or layout generators")
    by_schematic: dict[int, Drawer] = {}
    for layout in found:
        assert not isinstance(layout, ChildLayout)
        known = by_schematic.setdefault(id(layout.schematic), layout)
        if known is not layout:
            raise ValueError(
                f"{known.name} and {layout.name} both lay out "
                f"{layout.schematic.name}: give the one that draws its cells"
            )
    return _drawn(block, pdk, _any(by_schematic))


def _any(layouts: dict[int, Drawer]) -> _Choose:
    """Any of `layouts`, by the schematic generator that it lays out, at
    any depth."""

    def choose(
        parent: Block, child: Block
    ) -> tuple[Drawer, _Choose, tuple[ChildLayout, ...]] | None:
        assert child.origin is not None
        layout = layouts.get(id(child.origin.generator))
        return None if layout is None else (layout, choose, ())

    return choose


def _declared(children: tuple[ChildLayout, ...]) -> _Choose:
    """The layout of the one of `children`, declared by the parent's
    target, that draws a block that the parent places (`drawn`)."""

    def choose(
        parent: Block, child: Block
    ) -> tuple[Drawer, _Choose, tuple[ChildLayout, ...]] | None:
        origin = child.origin
        assert origin is not None
        found = [c for c in children if c.layout.schematic is origin.generator]
        if len({id(c.layout) for c in found}) > 1:
            given = parent.origin.parameters if parent.origin is not None else None
            held = [
                c
                for c in found
                if given is not None
                and getattr(given, c.field, None) == origin.parameters
            ]
            if len({id(c.layout) for c in held}) != 1:
                fields = ", ".join(f"{c.field} ({c.layout.name})" for c in found)
                raise ValueError(
                    f"{child.name}, a block of {origin.generator.name}'s that "
                    f"{parent.name} places, is laid out by the targets of "
                    f"{fields}, and {'more than one' if held else 'none'} of "
                    "those fields holds the parameters that made it"
                )
            found = held
        if not found:
            return None
        return found[0].layout, _declared(found[0].children), found[0].children

    return choose


def _drawn(
    block: Block,
    pdk: Pdk,
    choose: _Choose,
    declared: tuple[ChildLayout, ...] = (),
) -> ChildCells:
    """The cells of the blocks that `block` places, drawn by `choose`, and
    those of `declared`, the children that `block`'s target declares, that
    the build would give too (`_unplaced`)."""
    found: dict[tuple[int, bytes], ChildCell] = {}
    for child in block.blocks.values():
        origin = child.origin
        if origin is None:
            continue
        key = _key(origin.generator, origin.parameters)
        if key in found:
            continue
        chosen = choose(block, child)
        if chosen is None:
            continue
        layout, inner, children = chosen
        cell = layout(origin.parameters, pdk, _drawn(child, pdk, inner, children))
        found[key] = ChildCell(
            origin.generator,
            origin.parameters,
            cell.library(pdk.name),
            f"{layout.name}, drawn in this process",
        )
    return ChildCells([*found.values(), *_unplaced(block, pdk, declared, found)])


def _unplaced(
    block: Block,
    pdk: Pdk,
    declared: tuple[ChildLayout, ...],
    found: Mapping[tuple[int, bytes], ChildCell],
) -> list[ChildCell]:
    """The cells of the children in `declared` that no instance of `block`
    was drawn from (`found`), but whose generator made one of the blocks
    that it places, drawn at the parameters of their fields of `block`'s,
    each given by its module alone, where it is one that `block` places.
    The build gives a parent's draw step every declared child's cells, and
    a row of cells refuses two different cells of one module
    (`ChildCells.of_module`): a child declared at parameters that draw a
    module's other cells, beside the one that the schematic places, is
    refused in a tool's process too, as the build refuses it."""
    given = block.origin.parameters if block.origin is not None else None
    if given is None or not declared:
        return []
    placed = {
        id(child.origin.generator)
        for child in block.blocks.values()
        if child.origin is not None
    }
    modules = {child.name for child in block.blocks.values()}
    extra: list[ChildCell] = []
    for declared_child in declared:
        generator = declared_child.layout.schematic
        if id(generator) not in placed:
            continue
        descriptor = given.DESCRIPTOR
        assert descriptor is not None
        field = descriptor.fields_by_name.get(declared_child.field)
        if (
            field is None
            or field.message_type is not generator.parameters_type.DESCRIPTOR
            or not given.HasField(declared_child.field)
        ):
            continue
        parameters = getattr(given, declared_child.field)
        if _key(generator, parameters) in found:
            continue
        child = generator(parameters, pdk)
        cell = declared_child.layout(
            parameters,
            pdk,
            _drawn(
                child,
                pdk,
                _declared(declared_child.children),
                declared_child.children,
            ),
        )
        library = cell.library(pdk.name)
        if library.top in modules:
            extra.append(
                ChildCell.of_library(
                    library,
                    f"{declared_child.layout.name}, drawn in this process "
                    f"({declared_child.field})",
                )
            )
    return extra


def draw(
    layout: Drawer,
    parameters: Message,
    pdk: Pdk,
    layouts: Iterable[Drawer] | Sequence[ChildLayout],
) -> Layout:
    """`layout`'s layout drawn afresh from `parameters` on `pdk`
    (`LayoutGenerator.draw`), the blocks that it places drawn first in this
    process by `layouts`, as `drawn` draws them: for a tool or a test that
    draws a parent in its process."""
    return layout.draw(
        parameters, pdk, drawn(layout.schematic(parameters, pdk), pdk, layouts)
    )
