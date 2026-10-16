"""The checks of a plan's rules that the generator runs on a picture, before
it has a plan, raising a picture's errors: that the rows share bulk nets
as the substrate and the wells join them and that a tap row reaches each
transistor row (`check_taps`), that every port is on the rows
(`check_ports`), and that a channel's straps can be ordered at all
(`check_straps`). `draw` runs the first two too, before it routes.

Each raises a `RowsError` with the text that a picture's error has always
had, which names a row by its source (a picture's "line 4") and a channel
by the engine's own numbering, from the bottom (see `channels`). A plan's
own validation, with problems that name its statements (`plan.Problem`),
is to come here too, for plans that blocks edit or write.
"""

from __future__ import annotations

from collections.abc import Mapping, Sequence

from ic.ledare.layout import mos
from ic.ledare.layout.rows.channels import Unit, cycles
from ic.ledare.layout.rows.plan import RowsError, located
from ic.ledare.layout.rows.planning import MosRow, Row, TapRow, in_well, sides
from ic.ledare.layout.rows.taps import reaching


def check_taps(rows: Sequence[Row], built: Sequence[mos.Row]) -> None:
    """Checks that the rows (bottom up, `built` in any coordinates) share
    bulk nets as the substrate and the wells join them (`_bulks`), and that
    every transistor row has a tap row of its bulk net that reaches it: in
    its well for PMOS rows, and for NMOS rows outside wells, with no well
    between them."""
    bulks = _bulks(rows, built)
    for i, row in enumerate(rows):
        if not isinstance(row, MosRow) or reaching(rows, built, i, bulks[i]):
            continue
        well = in_well(built[i].kind)
        raise RowsError(
            located(
                row.source,
                f"no `tap {bulks[i]}` row reaches these "
                f"{'PMOS' if well else 'NMOS'} transistors' bulk"
                + (" in their well" if well else " without crossing a well"),
            )
        )


def _bulks(rows: Sequence[Row], built: Sequence[mos.Row]) -> list[str]:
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
                located(
                    row.source,
                    "the transistors of a row must share a bulk net, not "
                    f"{', '.join(sorted(nets))}",
                )
            )
        bulks.append(nets.pop())
    # Runs of rows in a well, each its own; and the rows outside wells.
    bodies: list[list[int]] = [[]]
    for i, r in enumerate(built):
        if not in_well(r.kind):
            bodies[0].append(i)
        elif i and in_well(built[i - 1].kind):
            bodies[-1].append(i)
        else:
            bodies.append([i])
    for body in bodies:
        # From the top, as the picture lists them.
        ordered = body[::-1]
        for i in ordered[1:]:
            if bulks[i] != bulks[ordered[0]]:
                nets = ", ".join(sorted({bulks[j] for j in body}))
                if in_well(built[i].kind):
                    raise RowsError(
                        located(
                            rows[i].source,
                            f"the rows in a well must share a bulk net, not {nets}; "
                            "put a row that isn't in a well between them",
                        )
                    )
                raise RowsError(
                    located(
                        rows[i].source,
                        "the rows outside wells are all on the substrate, so they "
                        f"must share a bulk net, not {nets}",
                    )
                )
    return bulks


def check_ports(rows: Sequence[Row], ports: Sequence[str]) -> None:
    """Checks that every port is on a transistor or a tap of the rows."""
    nets = {row.net for row in rows if isinstance(row, TapRow)}
    for row in rows:
        if isinstance(row, MosRow):
            nets.update(*sides(row))
    for net in ports:
        if net not in nets:
            raise RowsError(f"port {net} is not on any transistor or tap in the rows")


def check_straps(
    channel: int, units: Sequence[Unit], below: Mapping[Unit, set[Unit]]
) -> None:
    """Checks that the straps of channel `channel`'s `units` can be ordered:
    that none must be above itself, through the units that `below` says
    each must be above. The error names those whose straps cross each
    other's tracks, not those only above them."""
    crossed = cycles(units, below)
    if crossed:
        names = ", ".join("/".join(str(seg) for seg in unit) for unit in crossed)
        raise RowsError(
            f"channel {channel}: the straps of {names} cross each other's tracks "
            "whichever way they are ordered"
        )
