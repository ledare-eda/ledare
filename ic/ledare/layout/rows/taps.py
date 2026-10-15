"""The checks that every transistor row has a tap row of its bulk net
that reaches it, and that rows share bulk nets as the substrate and the
wells join them (`check_taps`).

The rows are bottom up, planned (`planning`) and drawn: a drawn row's kind
(`mos.Row.kind`) says whether it is in an n-well (`planning.in_well`), a
run of neighbouring rows in one shares it, as `stacking` draws it, and the
rows outside wells are all on the substrate. A tap row reaches a
transistor row if it is on the row's bulk net and no row between them is
in a well if the row isn't, or outside one if it is (SKY130's LU.2
measures the distance around wells). Errors name a row's line; of rows
that must share a bulk net, the highest whose net differs from the top
one's.

`drawing` checks twice: before routing, with the rows in their own
coordinates, only that the taps and bulk nets are as they must be; and
once the rows are placed, also that the nearest tap row that reaches each
transistor row is within the PDK's `max_tap_distance_nm`, if it has one,
from the middle of the tap's diffusion, where its contacts are, to the
furthest edge of the row's.
"""

from __future__ import annotations

from collections.abc import Sequence

from ic.ledare.layout import mos
from ic.ledare.layout.rows.picture import RowsError
from ic.ledare.layout.rows.planning import MosRow, Row, TapRow, in_well
from ic.ledare.layout.tech import Tech


def check_taps(
    tech: Tech,
    rows: Sequence[Row],
    placed: Sequence[mos.Row],
    distances: bool = True,
) -> None:
    """Every transistor row needs a tap of its bulk net nearby: in its well
    for PMOS rows, and for NMOS rows outside wells, with no well between
    them (SKY130's LU.2 measures the distance around wells). Without
    `distances`, only that there is one, for rows not yet placed."""
    bulks = _bulks(rows, placed)
    limit = tech.rules.max_tap_distance_nm
    for i, row in enumerate(rows):
        if not isinstance(row, MosRow):
            continue
        r = placed[i]
        bulk = bulks[i]
        well = in_well(r.kind)
        reachable = []
        for j, other in enumerate(rows):
            if not isinstance(other, TapRow) or other.net != bulk:
                continue
            # Taps in the same well, or outside wells as the row is: no
            # row of the other kind between them.
            between = placed[min(i, j) + 1 : max(i, j)]
            if any(in_well(p.kind) != well for p in between):
                continue
            # From the middle of the tap, where its contacts are, to the
            # furthest edge of the diffusion.
            middle = placed[j].active.cy
            reachable.append(max(abs(r.active.y1 - middle), abs(r.active.y0 - middle)))
        if not reachable:
            raise RowsError(
                f"line {row.line.number}: no `tap {bulk}` row reaches these "
                f"{'PMOS' if well else 'NMOS'} transistors' bulk"
                + (" in their well" if well else " without crossing a well")
            )
        if distances and limit and min(reachable) > limit:
            raise RowsError(
                f"line {row.line.number}: the nearest `tap {bulk}` row is "
                f"{min(reachable) / 1000:g} um away; {tech.name} allows "
                f"{limit / 1000:g} um. Add a tap row nearer."
            )


def _bulks(rows: Sequence[Row], placed: Sequence[mos.Row]) -> list[str]:
    """The bulk net of each row, which must be one net for the transistors
    of a row, for the rows in a well (which joins them), and for the rows
    outside wells, which are all on the substrate (no PDK here isolates
    NMOS transistors from it)."""
    bulks: list[str] = []
    for row in rows:
        if isinstance(row, TapRow):
            bulks.append(row.net)
            continue
        nets = {g.mosfet.b for g in row.groups + row.images}
        if len(nets) != 1:
            raise RowsError(
                f"line {row.line.number}: the transistors of a row must share a "
                f"bulk net, not {', '.join(sorted(nets))}"
            )
        bulks.append(nets.pop())
    # Runs of rows in a well, each its own; and the rows outside wells.
    bodies: list[list[int]] = [[]]
    for i, r in enumerate(placed):
        if not in_well(r.kind):
            bodies[0].append(i)
        elif i and in_well(placed[i - 1].kind):
            bodies[-1].append(i)
        else:
            bodies.append([i])
    for body in bodies:
        # From the top, as the picture lists them.
        ordered = body[::-1]
        for i in ordered[1:]:
            if bulks[i] != bulks[ordered[0]]:
                nets = ", ".join(sorted({bulks[j] for j in body}))
                if in_well(placed[i].kind):
                    raise RowsError(
                        f"line {rows[i].line.number}: the rows in a well must "
                        f"share a bulk net, not {nets}; put a row that isn't in a "
                        "well between them"
                    )
                raise RowsError(
                    f"line {rows[i].line.number}: the rows outside wells are all "
                    f"on the substrate, so they must share a bulk net, not {nets}"
                )
    return bulks
