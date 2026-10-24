"""An explicit two-dimensional array, with steering rows above it."""

from __future__ import annotations

from ic.blocks.current_dac.current_dac import current_dac
from ic.blocks.current_dac.current_dac_pb2 import CurrentDacParameters
from ic.ledare.layout.layout import Item, Layout, Sd, group, layout, row, tap

# A name is one source finger at the default sizes. Every member is its
# own image along x; row pairs put its y centroid at the array's centre.
# No structural symmetry between a bit and the fixed dummy is implied.
_CENTROID = (
    "M3 M3 M0 | M0 M3 M3",
    "M3 M3 M1 | M1 M3 M3",
    "M2 M2 M4 | M4 M2 M2",
    "M2 M2 M4 | M4 M2 M2",
    "M3 M3 M1 | M1 M3 M3",
    "M3 M3 M0 | M0 M3 M3",
)

# Same circuit and six active rows, keeping each source's fingers
# together rather than cancelling their first moments along y.
_GROUPED = (
    "M0 M0 | M0 M0",
    "M1 M1 | M1 M1",
    "M4 M4 | M4 M4",
    "M2 M2 | M2 M2",
    "M3 M3 | M3 M3",
    "M3 M3 | M3 M3",
)


@layout(schematic=current_dac)
def current_dac_layout(p: CurrentDacParameters, layout: Layout) -> None:
    """Digital controls enter below the sources, current outputs above."""
    if p.placement not in (
        CurrentDacParameters.COMMON_CENTROID,
        CurrentDacParameters.GROUPED,
    ):
        raise ValueError("placement must be COMMON_CENTROID or GROUPED")
    if p.turning not in (
        CurrentDacParameters.OPEN,
        CurrentDacParameters.PAIRS_FACING,
        CurrentDacParameters.SOURCES_TO_TAPS,
    ):
        raise ValueError("turning must be OPEN, PAIRS_FACING or SOURCES_TO_TAPS")
    names = (
        _CENTROID if p.placement == CurrentDacParameters.COMMON_CENTROID else _GROUPED
    )
    sources: list[Item] = [tap("vss")]
    for index, names_in_row in enumerate(names):
        sd: Sd | None = None
        if p.turning == CurrentDacParameters.PAIRS_FACING:
            sd = "down" if index % 2 == 0 else "up"
        elif p.turning == CurrentDacParameters.SOURCES_TO_TAPS:
            sd = "up" if index % 2 == 0 else "down"
        sources.append(row(names_in_row, sd=sd, dummies=p.dummies))
        if index % 2:
            sources.append(tap("vss"))
    core = layout.stack(
        tap("vss"),
        "MCp MCn | MCn MCp",
        tap("vss"),
        "MBp MBn | MBn MBp",
        tap("vss"),
        "MAp MAn MD | MD MAn MAp",
        group(
            name="sources",
            columns="clear" if p.clear_columns else "any",
            rows=tuple(sources),
        ),
    )
    for net in ("a", "an", "b", "bn", "c", "cn", "vdd", "ibias"):
        core = core.port(net, reach="bottom")
    for net in ("outp", "outn"):
        core = core.port(net, reach="top")
    layout.rows(core)
