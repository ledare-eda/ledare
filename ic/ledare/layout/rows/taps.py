"""The tap rows that reach a transistor row (`reaching`), and the check,
once the rows are placed, that the nearest of them is within the PDK's
latch-up distance (`check_distances`).

The rows are bottom up, planned (`planning`) and drawn: a drawn row's kind
(`mos.Row.kind`) says whether it is in an n-well (`planning.in_well`), a
run of neighbouring rows in one shares it, as `stacking` draws it, and the
rows outside wells are all on the substrate. A tap row reaches a
transistor row if it is on the row's bulk net and no row between them is
in a well if the row isn't, or outside one if it is (SKY130's LU.2
measures the distance around wells).

Before the rows are routed, the rows' bulk nets are checked: that they
share them as the substrate and the wells join them, and that a tap row
reaches every transistor row. The generator checks a partial plan's rows
once they are planned and drawn in their own coordinates, with the errors
that pictures have always had (`validating.check_taps`, which uses
`reaching`); `draw` checks a plan's rows before they are built, as
validation does, with a plan's problems (`validating.validate`). Once the rows are placed, `draw` checks
that the nearest tap row that reaches each transistor row is within the
PDK's `max_tap_distance_nm`, if it has one, from the middle of the tap's
diffusion, where its contacts are, to the furthest edge of the row's.
Errors start with the row's source: the line of code that wrote it, or,
in the tests, a picture's "line 4".
"""

from __future__ import annotations

from collections.abc import Collection, Sequence

from ic.ledare.layout import mos
from ic.ledare.layout.rows.plan import RowsError, located, tap_item
from ic.ledare.layout.rows.planning import MosRow, Row, TapRow, in_well
from ic.ledare.layout.tech import Tech


def reaching(
    rows: Sequence[Row],
    placed: Sequence[mos.Row],
    i: int,
    bulk: str,
    breaks: Collection[int] = (),
) -> list[int]:
    """How far each tap row of `bulk` that reaches transistor row `i` is
    from it, in the rows as `placed`: from the middle of the tap, where its
    contacts are, to the furthest edge of row `i`'s diffusion. Taps in the
    same well, or outside wells as the row is, with no row of the other
    kind between them. `breaks` are the rows (by index, bottom up) below
    which a passive row stands, of resistors or of a capacitor, between
    them and the row before, outside wells, which ends a well."""
    return [distance for _, distance in _reaching(rows, placed, i, bulk, breaks)]


def nearest(
    rows: Sequence[Row],
    placed: Sequence[mos.Row],
    i: int,
    bulk: str,
    breaks: Collection[int] = (),
) -> tuple[int, int] | None:
    """The index of the tap row of `bulk` that reaches transistor row `i`
    nearest, in the rows as `placed`, and how far it is (as `reaching`
    measures), or None where none reaches it; of two as near, the lower."""
    found = _reaching(rows, placed, i, bulk, breaks)
    return min(found, key=lambda f: f[1]) if found else None


def _reaching(
    rows: Sequence[Row],
    placed: Sequence[mos.Row],
    i: int,
    bulk: str,
    breaks: Collection[int] = (),
) -> list[tuple[int, int]]:
    """Each tap row that reaches row `i` (see `reaching`), bottom up: its
    index and how far it is."""
    r = placed[i]
    well = in_well(r.kind)
    found: list[tuple[int, int]] = []
    for j, other in enumerate(rows):
        if not isinstance(other, TapRow) or other.net != bulk:
            continue
        between = placed[min(i, j) + 1 : max(i, j)]
        if any(in_well(p.kind) != well for p in between):
            continue
        if well and any(m in breaks for m in range(min(i, j) + 1, max(i, j) + 1)):
            continue
        middle = placed[j].active.cy
        found.append((j, max(abs(r.active.y1 - middle), abs(r.active.y0 - middle))))
    return found


def check_distances(
    tech: Tech,
    rows: Sequence[Row],
    placed: Sequence[mos.Row],
    breaks: Collection[int] = (),
) -> None:
    """Checks that the nearest tap row that reaches each transistor row of
    the `placed` rows is within the PDK's latch-up distance, if it has one,
    a well ending at each of `breaks` (see `reaching`). The rows must have
    passed validation's checks of their taps and bulks
    (`validating.validate`, or the generator's `validating.check_taps`)."""
    limit = tech.rules.max_tap_distance_nm
    if not limit:
        return
    for i, row in enumerate(rows):
        if not isinstance(row, MosRow):
            continue
        bulk = row.groups[0].mosfet.b
        reachable = reaching(rows, placed, i, bulk, breaks)
        if reachable and min(reachable) > limit:
            raise RowsError(
                located(
                    row.source,
                    f"the nearest `{tap_item(bulk)}` row is "
                    f"{min(reachable) / 1000:g} um away; {tech.name} allows "
                    f"{limit / 1000:g} um. Add a tap row nearer.",
                )
            )
