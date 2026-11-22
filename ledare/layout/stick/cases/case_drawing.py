"""A case drawn as the drawing step draws it (`diagram.draw`), for the
cases' tests that read what the lowering drew, on its expansion as
`stick_expand` gives it or with what a test changes of it: the graph or
the statements (`Change`), the rows' declarations (`Placing`), or the PDK
that it draws on, a copy of the case's with a rule changed."""

from __future__ import annotations

import dataclasses
from collections.abc import Callable
from dataclasses import dataclass

from ledare.layout.abutment import SIDES
from ledare.layout.layout import Layout, NativeRows
from ledare.layout.routing.graph import Graph
from ledare.layout.routing.graph_messages import graph_of_message
from ledare.layout.routing.lowered import DrawnGraph
from ledare.layout.rows.declarations_pb2 import Declarations
from ledare.layout.statements_messages import statement_of_message
from ledare.layout.stick import diagram
from ledare.layout.stick.cases import fixture_goldens
from ledare.layout.stick.choices_pb2 import DiagramChoices
from ledare.layout.stick.expansion import expansion_pb2
from ledare.pdk import pdk as pdk_lib

# What a test changes of a case's expansion before it is drawn, and of its
# rows' declarations before they are placed.
Change = Callable[[expansion_pb2.Expanded], None]
Placing = Callable[[Declarations], None]


@dataclass(frozen=True)
class Drawing:
    """A case drawn: its layout, finished, the rows as the drawing step
    first placed them, before the lowering placed them again where it
    widened a gap, the rows as they stand, the graph that it lowered, what
    the lowering drew, and what it chose, in the diagram's names, as the
    drawing step writes them (`diagram.chosen`)."""

    layout: Layout
    first: NativeRows
    rows: NativeRows
    graph: Graph
    lowered: DrawnGraph
    choices: DiagramChoices

    def points(self) -> dict[str, tuple[int, int]]:
        """Where the lowering put each of the graph's points, by name."""
        return {name: (x, y) for name, x, y in self.lowered.points}


def case(family: str, name: str) -> fixture_goldens.Fixture:
    """The case ``name`` of ``family``."""
    (found,) = (f for f in fixture_goldens.fixtures(family) if f.name == name)
    return found


def variant(family: str, name: str, diagram: str) -> fixture_goldens.Fixture:
    """The case ``name`` of ``family`` with another diagram, ``diagram``, of
    its schematic, parameters and PDKs, which a test draws with
    `drawn(fixture=...)`."""
    found = case(family, name)
    return dataclasses.replace(found, name=f"{name} ({diagram})", diagram=diagram)


def prepared(
    family: str,
    name: str,
    pdk: str,
    on: pdk_lib.Pdk | None = None,
    placing: Placing | None = None,
    fixture: fixture_goldens.Fixture | None = None,
) -> tuple[Layout, NativeRows, Graph]:
    """The case ``name`` of ``family`` on ``pdk``, as the drawing step has
    it before it lowers: its layout, its rows placed and its statements
    stated, the rows, and the graph that it would lower, which a test
    lowers itself, changed, or with the rows' objects changed
    (`lowered.apply_lowering`), on ``on`` where given, its rows'
    declarations as ``placing`` changes them; ``fixture``, where given, a
    variant of the case (`variant`)."""
    fixture = fixture or case(family, name)
    steps = fixture.steps(pdk)
    expanded = steps.expanded
    declared = Declarations()
    declared.CopyFrom(steps.declared)
    if placing is not None:
        placing(declared)
    layout = Layout(fixture.block(pdk), on or fixture.pdk(pdk))
    native = diagram.place(
        layout, fixture.on(pdk), declared, steps.statements, fixture.label(pdk)
    )
    if expanded.abut:
        layout.abut(*(e for w in expanded.abut for e in SIDES if e == w))
    if expanded.pins_at:
        layout.pins_at(expanded.pins_at)
    layout.state(*(statement_of_message(m) for m in expanded.statements))
    return layout, native, graph_of_message(expanded.graph)


def drawn(
    family: str,
    name: str,
    pdk: str,
    change: Change | None = None,
    placing: Placing | None = None,
    on: pdk_lib.Pdk | None = None,
    fixture: fixture_goldens.Fixture | None = None,
) -> Drawing:
    """The case ``name`` of ``family`` drawn on ``pdk`` and finished, as the
    drawing step draws it, with what ``change`` changes of its expansion and
    ``placing`` of its rows' declarations, on ``on`` where given, a PDK of
    that name with a rule changed: a LayoutError, or the lowering's
    ConstraintError or Unproven, where it is refused. ``fixture``, where
    given, is a variant of the case, its diagram another (`variant`)."""
    fixture = fixture or case(family, name)
    steps = fixture.steps(pdk)
    expanded = expansion_pb2.Expanded()
    expanded.CopyFrom(steps.expanded)
    if change is not None:
        change(expanded)
    declared = Declarations()
    declared.CopyFrom(steps.declared)
    if placing is not None:
        placing(declared)
    parameters = fixture.on(pdk)
    loaded = on or fixture.pdk(pdk)
    layout = Layout(fixture.block(pdk), loaded)
    first = diagram.place(
        layout, parameters, declared, steps.statements, fixture.label(pdk)
    )
    stick = fixture.stick(pdk)
    lowered = diagram.draw(layout, parameters, first, expanded, stick, declared)
    rows = layout.native_rows
    assert rows is not None
    return Drawing(
        layout,
        first,
        rows,
        graph_of_message(expanded.graph),
        lowered,
        diagram.chosen(layout, expanded, stick),
    )
