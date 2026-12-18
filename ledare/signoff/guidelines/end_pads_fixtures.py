# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The end pads' fixtures (fixture_files.py), the cells whose end pads the
sign-off program records, which the DMF.5 marker's reader reads
(guidelines.rs's `stated_pad_why`, `measured_pad_blocker` and
`unflagged_ends`; decisions/routing.md, "The lowering keeps the room of the
end pad ..."), on gf180mcuD, each with a circuit of its cells' modules
alone, each placing the others as the cells do. Ledare's own cells, which
excepted_end_pads_test.py drew until step 16i-15f of
proposals/done/layout_in_rust.md moved its verdicts to the crate's tests
(end_pads_fixtures_test.rs):

- `perpendicular_*`: a cell that placed a subcell `first` mirrored and
  flattened it, the subcell's via1 at the end of its m1 line along x, which
  its `no_end_pads` statement excepts, as its outcome records; the cell's
  own m1 landing on the cut along y, padded (`drawn`), left without a pad
  for a blocker (`blocked`) or for none (`bare`); or no end-pad pass judging
  the cut, of a cut that a drawing draws by hand, with the cell's m1 there
  (`unjudged`) or not (`unjudged_unlanded`).
- `contact_poly`: a contact at the end of a narrow poly line, whose
  statement of poly excepts it.
- `two_ends`: a via's two ends on one m1, along x padded and along y
  without room.
- `block_statement`: a placed block's via, its m1 a square about its cut,
  which its statement excepts, and the parent's m1 running into the cut.
- `unjudged_end`: a block's generated via, its m1 ending at it along x
  without a pad for want of room, and the parent's m1 joining the block's
  landing beside the cut, an end along y that no pass judged; `_alone`, the
  block placed alone.
- `covered_*`: a block's via whose end its pass left without a pad at its
  boundary, with no direction (`undirected`) or along x, and the parent's
  m1 covering the cut and the line's end, or landing beside the end
  (`_beside`).
- `changed`: a block's via, its end without room, and the parent's strip
  beside the line past its far station; `_alone`, the block alone; and
  `rail`, `rail_strip`: the parent's own via on the block's m1 rail, judged
  by the parent's pass, without the strip and with it.
- `parents_via`: the parent's own via on a block's m1 rail at its end, its
  blocker the parent's pass's; `held_*`, the via drawn by a subcell `held`
  that places the block, flattened by its placer, loaded back from its
  library, or `held` a block placed itself.
- `nested_*`: the parent's via two subcells deep, `outer` placing `held`,
  flattened and loaded; and with a strip beside the rail, the cell's or
  `outer`'s.
- `undirected`: a block's via without room, its one end there recorded
  with no direction, and the parent widening the line and bridging the
  landing to the block's rail.
"""

from __future__ import annotations

from collections.abc import Callable

from ledare.circuit import circuit_pb2
from ledare.layout import cell_pb2
from ledare.layout import subcells as subcells_lib
from ledare.layout.cell import (
    Cell,
    EndPadOutcome,
    RelaxationStatement,
    Shape,
    from_library,
)
from ledare.layout.geometry import Rect, Transform
from ledare.pdk import testing as pdk_testing
from ledare.signoff import fixture_files
from ledare.signoff.fixture_files import Fixture

# The via that most cases' cells draw, and the m1 line that ends at it
# along x, and a strip beside the line out past its far station.
_CUT = Shape("via1", Rect(100, 100, 360, 360), "n")
_LINE = Rect(-1500, 90, 370, 370)
_STRIP = Rect(-1500, 370, -200, 400)

# The reason of the perpendicular subcell's statement.
PERPENDICULAR_WHY = "the subcell's measured coupling"

# Where the perpendicular subcell is placed: moved and mirrored.
PERPENDICULAR_TURN = Transform(5000, 3000, 0, True)


def _fixture(top: Cell, pdk: str) -> Fixture:
    """`top`'s cells with a circuit of their modules alone, each placing the
    others as the cells do, on `pdk`."""
    library = top.library(pdk)
    package = circuit_pb2.Package(top=library.top)
    for cell in library.cells:
        netlist = package.modules.add(name=cell.name).netlist
        netlist.SetInParent()
        for placement in cell.geometry.placements:
            netlist.instances.add(name=placement.name, module=placement.cell)
    return Fixture(library, package, pdk_testing.load(pdk))


def _perpendicular(
    status: cell_pb2.EndPadStatus.ValueType,
    why: str,
    judged: bool = True,
    lands: bool = True,
) -> Callable[[str], Fixture]:
    """A cell that placed a subcell `first` mirrored and flattened it: the
    subcell drew the cut, its m1 line ending at it along x, and stated that
    its end keeps no pad, as its outcome records; the cell's own m1 lands
    on the cut along y, where `lands`, its outcome recorded with `status`
    and `why` (subcells_test.py's test_an_end_has_one_outcome_the_cells).
    Where not `judged`, no end-pad pass judged the cut, which neither
    outcome records, as of a cut that a drawing draws by hand."""

    def drawn_on(pdk: str) -> Fixture:
        sub = Cell("top/first")
        sub.add(_CUT.layer, _CUT.rect, _CUT.net)
        sub.add("m1", _LINE, "n")
        sub.no_end_pads = [RelaxationStatement(("n",), ("m1",), PERPENDICULAR_WHY)]
        if judged:
            sub.end_pad_outcomes = [
                EndPadOutcome(
                    _CUT,
                    "m1",
                    cell_pb2.END_PAD_STATED_NO_END_PADS,
                    PERPENDICULAR_WHY,
                    along="x",
                )
            ]
        sub.subcell = True
        sub.freeze()
        moved = _CUT.transformed(PERPENDICULAR_TURN)
        top = Cell("top")
        r = moved.rect
        if lands:
            top.add("m1", Rect(r.x0, r.y0, r.x1, r.y1 + 2000), "n")
        top.place("first", sub).transform = PERPENDICULAR_TURN
        if judged and lands:
            top.end_pad_outcomes = [EndPadOutcome(moved, "m1", status, why, along="y")]
        subcells_lib.flatten(top, circuit_pb2.Module())
        top.freeze()
        return _fixture(top, pdk)

    return drawn_on


def _contact_poly(pdk: str) -> Fixture:
    top = Cell("top")
    top.add("contact", Rect(-110, -110, 110, 110), "g")
    top.add("poly", Rect(-1500, -150, 250, 150), "g")
    top.no_end_pads = [RelaxationStatement(("g",), ("poly",), "gate head")]
    top.freeze()
    return _fixture(top, pdk)


def _two_ends(pdk: str) -> Fixture:
    top = Cell("top")
    top.add(_CUT.layer, _CUT.rect, _CUT.net)
    top.add("m1", _LINE, "n")
    top.add("m1", Rect(90, -1500, 370, 370), "n")
    top.end_pad_outcomes = [
        EndPadOutcome(_CUT, "m1", cell_pb2.END_PAD_DRAWN, along="x"),
        EndPadOutcome(_CUT, "m1", cell_pb2.END_PAD_BLOCKED, "no room", along="y"),
    ]
    top.freeze()
    return _fixture(top, pdk)


def _block_statement(pdk: str) -> Fixture:
    block = Cell("block")
    block.add(_CUT.layer, _CUT.rect, _CUT.net)
    block.add("m1", Rect(70, 70, 390, 390), "n")
    block.no_end_pads = [RelaxationStatement(("n",), ("m1",), "the block's")]
    block.freeze()
    top = Cell("top")
    top.place("X1", block)
    top.add("m1", _LINE, "n")
    top.freeze()
    return _fixture(top, pdk)


def _without_room(along: str = "") -> Cell:
    """A block's generated via, its m1 line ending at it along x, which its
    pass left without a pad for want of room, recorded `along`."""
    block = Cell("block")
    block.add(_CUT.layer, _CUT.rect, _CUT.net)
    block.add("m1", _LINE, "n")
    block.end_pad_outcomes = [
        EndPadOutcome(_CUT, "m1", cell_pb2.END_PAD_BLOCKED, "no room", along=along)
    ]
    block.freeze()
    return block


def _placed(block: Cell, *metal: Rect) -> Cell:
    """`block` placed as X1 in the cell `top`, which adds `metal`, m1."""
    top = Cell("top")
    top.place("X1", block)
    for r in metal:
        top.add("m1", r, "n")
    top.freeze()
    return top


def _unjudged_end(alone: bool) -> Callable[[str], Fixture]:
    def drawn_on(pdk: str) -> Fixture:
        block = _without_room()
        metal = () if alone else (Rect(90, 370, 370, 2000),)
        return _fixture(_placed(block, *metal), pdk)

    return drawn_on


def _covered(along: str, beside: bool) -> Callable[[str], Fixture]:
    def drawn_on(pdk: str) -> Fixture:
        block = Cell("block")
        block.add(_CUT.layer, _CUT.rect, _CUT.net)
        block.add("m1", _LINE, "n")
        block.end_pad_outcomes = [
            EndPadOutcome(
                _CUT, "m1", cell_pb2.END_PAD_BLOCKED, "cell boundary", along=along
            )
        ]
        block.freeze()
        metal = Rect(90, 370, 370, 2000) if beside else Rect(-300, -300, 760, 760)
        return _fixture(_placed(block, metal), pdk)

    return drawn_on


def _changed(alone: bool) -> Callable[[str], Fixture]:
    def drawn_on(pdk: str) -> Fixture:
        metal = () if alone else (_STRIP,)
        return _fixture(_placed(_without_room("x"), *metal), pdk)

    return drawn_on


def _rail(strips: tuple[Rect, ...]) -> Callable[[str], Fixture]:
    def drawn_on(pdk: str) -> Fixture:
        rail = Cell("rail")
        rail.add("m1", _LINE, "n")
        rail.freeze()
        parent = Cell("top")
        parent.place("X1", rail)
        parent.add(_CUT.layer, _CUT.rect, _CUT.net)
        for r in strips:
            parent.add("m1", r, "n")
        parent.end_pad_outcomes = [
            EndPadOutcome(
                _CUT, "m1", cell_pb2.END_PAD_BLOCKED, "metal spacing", along="x"
            )
        ]
        parent.freeze()
        return _fixture(parent, pdk)

    return drawn_on


def _rail_block() -> Cell:
    """A block of an m1 rail ending at the via's cut."""
    block = Cell("block")
    block.add("m1", _LINE, "n")
    block.freeze()
    return block


def _parents_via(pdk: str) -> Fixture:
    top = Cell("top")
    top.place("X1", _rail_block())
    top.add(_CUT.layer, _CUT.rect, _CUT.net)
    top.end_pad_outcomes = [
        EndPadOutcome(_CUT, "m1", cell_pb2.END_PAD_BLOCKED, "metal spacing", along="x")
    ]
    top.freeze()
    return _fixture(top, pdk)


def _held(how: str) -> Callable[[str], Fixture]:
    """The parent's via drawn by `held`, which places the rail's block:
    a subcell that its placer flattened ("flattened"), loaded back from its
    library ("loaded"), or a block placed itself ("block")."""

    def drawn_on(pdk: str) -> Fixture:
        block = _rail_block()
        outcome = EndPadOutcome(
            _CUT, "m1", cell_pb2.END_PAD_BLOCKED, "metal spacing", along="x"
        )
        if how == "block":
            held = Cell("held")
            held.place("X1", block)
            held.add(_CUT.layer, _CUT.rect, _CUT.net)
            held.end_pad_outcomes = [outcome]
            held.freeze()
            parent = Cell("top")
            parent.place("held", held)
            parent.freeze()
            return _fixture(parent, pdk)
        held = Cell("top/held")
        held.place("X1", block)
        held.add(_CUT.layer, _CUT.rect, _CUT.net)
        held.end_pad_outcomes = [outcome]
        held.subcell = True
        held.freeze()
        placer = Cell("top")
        placer.place("held", held)
        subcells_lib.flatten(placer, circuit_pb2.Module())
        placer.freeze()
        if how == "loaded":
            placer = from_library(placer.library(pdk))
        return _fixture(placer, pdk)

    return drawn_on


def _nested(by: str, loaded: bool = False) -> Callable[[str], Fixture]:
    """The parent's via two subcells deep, `outer` placing `held`, each
    flattened by its placer; with a strip beside the rail, the cell's
    (`by` "top") or `outer`'s; loaded back from its library where
    `loaded`."""

    def drawn_on(pdk: str) -> Fixture:
        rail = Cell("rail")
        rail.add("m1", _LINE, "n")
        rail.freeze()
        held = Cell("top/outer/held")
        held.place("X1", rail)
        held.add(_CUT.layer, _CUT.rect, _CUT.net)
        held.end_pad_outcomes = [
            EndPadOutcome(
                _CUT, "m1", cell_pb2.END_PAD_BLOCKED, "metal spacing", along="x"
            )
        ]
        held.subcell = True
        held.freeze()
        outer = Cell("top/outer")
        outer.place("held", held)
        subcells_lib.flatten(outer, circuit_pb2.Module())
        if by == "outer":
            outer.add("m1", _STRIP, "n")
        outer.subcell = True
        outer.freeze()
        top = Cell("top")
        top.place("outer", outer)
        subcells_lib.flatten(top, circuit_pb2.Module())
        if by == "top":
            top.add("m1", _STRIP, "n")
        top.freeze()
        if loaded:
            top = from_library(top.library(pdk))
        return _fixture(top, pdk)

    return drawn_on


def _undirected(pdk: str) -> Fixture:
    block = Cell("block")
    block.add(_CUT.layer, _CUT.rect, _CUT.net)
    block.add("m1", _LINE, "n")
    block.add("m1", Rect(90, 700, 370, 2500), "n")
    block.end_pad_outcomes = [
        EndPadOutcome(_CUT, "m1", cell_pb2.END_PAD_BLOCKED, "no room")
    ]
    block.freeze()
    return _fixture(
        _placed(block, Rect(-1500, 90, -100, 700), Rect(90, 370, 370, 700)), pdk
    )


CASES: dict[str, fixture_files.Case] = {
    "perpendicular_drawn": _perpendicular(cell_pb2.END_PAD_DRAWN, ""),
    "perpendicular_blocked": _perpendicular(
        cell_pb2.END_PAD_BLOCKED, "metal or cut spacing, or abutment"
    ),
    "perpendicular_bare": _perpendicular(cell_pb2.END_PAD_STATUS_UNSPECIFIED, ""),
    "perpendicular_unjudged": _perpendicular(
        cell_pb2.END_PAD_STATUS_UNSPECIFIED, "", judged=False
    ),
    "perpendicular_unjudged_unlanded": _perpendicular(
        cell_pb2.END_PAD_STATUS_UNSPECIFIED, "", judged=False, lands=False
    ),
    "contact_poly": _contact_poly,
    "two_ends": _two_ends,
    "block_statement": _block_statement,
    "unjudged_end": _unjudged_end(alone=False),
    "unjudged_end_alone": _unjudged_end(alone=True),
    "covered_undirected": _covered("", beside=False),
    "covered_along_x": _covered("x", beside=False),
    "covered_undirected_beside": _covered("", beside=True),
    "covered_along_x_beside": _covered("x", beside=True),
    "changed": _changed(alone=False),
    "changed_alone": _changed(alone=True),
    "rail": _rail(()),
    "rail_strip": _rail((_STRIP,)),
    "parents_via": _parents_via,
    "held_flattened": _held("flattened"),
    "held_loaded": _held("loaded"),
    "held_block": _held("block"),
    "nested_flattened": _nested(""),
    "nested_loaded": _nested("", loaded=True),
    "nested_strip_top": _nested("top"),
    "nested_strip_outer": _nested("outer"),
    "undirected": _undirected,
}


if __name__ == "__main__":
    fixture_files.main(CASES)
