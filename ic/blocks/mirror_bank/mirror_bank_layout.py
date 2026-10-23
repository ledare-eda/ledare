"""Layout generator for the mirror bank."""

from __future__ import annotations

from dataclasses import dataclass

from ic.blocks.mirror_bank.bank_authored_layout import build
from ic.blocks.mirror_bank.mirror_bank import mirror_bank, schematic_dummy
from ic.blocks.mirror_bank.mirror_bank_pb2 import MirrorBankParams
from ic.ledare.layout.layout import (
    Item,
    Layout,
    LayoutError,
    NativeRows,
    Sd,
    Taps,
    Transistors,
    layout,
    row,
    stack,
    tap,
)
from ic.ledare.layout.routing import DrawnGraph, Routing, lower

# The array's rows from the top, a name a finger, without the dummies at
# their ends.
_ARRAY = (
    "M4 M4 M4 | M4 M4 M4",
    "M3 M3 M4 | M4 M3 M3",
    "M1 M1 M0 | M0 M2 M2",
    "M2 M2 M0 | M0 M1 M1",
    "M3 M3 M4 | M4 M3 M3",
    "M4 M4 M4 | M4 M4 M4",
)


@layout(schematic=mirror_bank)
def automatic_mirror_bank_layout(p: MirrorBankParams, layout: Layout) -> None:
    """The 18 units of the reference and the outputs in a common-centroid
    array of six rows of three, each unit two fingers sharing their drain,
    so that every transistor's centroid is the middle of the array, in
    both directions; see README.md.

    Each place in the rows is one finger, so a unit is two names: the
    units in the middle of a row are split by the axis, a finger on each
    side, and a device's fingers are split evenly between its places. The
    reference M0 is in the middle of the array, the unit outputs M1 and M2
    on either side of it, crossed, and M3 and M4 around them. A dummy
    finger at each end of every row gives the units at the ends the same
    neighbours as the others: the rows' own, or the schematic's MD, as the
    parameters choose. A tap row between every two rows ties their bulk,
    and gives each row a tap on one side and a row on the other.
    """
    rows: list[Item] = []
    for k, names in enumerate(_ARRAY):
        # Facing each other in pairs: the upper row of a pair with its
        # sources and drains down, the lower one up; or each row's towards
        # its tap row, the other way round.
        sd: Sd | None = None
        if p.turning == MirrorBankParams.PAIRS_FACING:
            sd = "down" if k % 2 == 0 else "up"
        elif p.turning == MirrorBankParams.SOURCES_TO_TAPS:
            sd = "up" if k % 2 == 0 else "down"
        if schematic_dummy(p):
            left, right = names.split(" | ")
            rows.append(row(f"MD {left} | {right} MD", sd=sd))
        else:
            rows.append(row(names, sd=sd, dummies=1))
    core = stack(
        "core",
        rows=(
            tap("vss"),
            *rows[0:2],
            tap("vss"),
            *rows[2:4],
            tap("vss"),
            *rows[4:6],
            tap("vss"),
        ),
    )
    if p.ibias_shield:
        core = core.shield("ibias", by="vss")
    layout.rows(core)


@dataclass(frozen=True)
class BankRouting:
    """Native rows and retained routing for regression checks and inspection."""

    native: NativeRows
    routing: Routing
    drawn: DrawnGraph


def place_bank(
    p: MirrorBankParams, layout: Layout
) -> tuple[NativeRows, dict[str, Transistors | Taps]]:
    """Place six common-centroid rows between four tap rows."""
    if p.dummies != MirrorBankParams.ROWS or p.turning != MirrorBankParams.PAIRS_FACING:
        raise LayoutError(
            "authored bank requires ROWS dummies and PAIRS_FACING turning"
        )
    if p.unit.fingers * p.unit.multiplier * p.reference_units != 4:
        raise LayoutError(
            "authored bank requires four reference fingers, one per place"
        )
    declarations: dict[str, Transistors | Taps] = {}
    for i, names in enumerate(reversed(_ARRAY)):
        declarations[f"r{i}"] = row(
            names,
            name=f"r{i}",
            sd="up" if i % 2 == 0 else "down",
            dummies=1,
        )
    for i in range(4):
        declarations[f"tap{i}"] = tap("vss", name=f"tap{i}")
    names = ("tap3", "r5", "r4", "tap2", "r3", "r2", "tap1", "r1", "r0", "tap0")
    # Explicit native-envelope gaps reproduce the reference's nominal device
    # placement, without asking the automatic router for track capacity.
    gate_gap, pair_gap = {"gf180mcuD": (840, 2060), "sky130A": (600, 1520)}[
        layout.pdk.name
    ]
    native = layout.place_rows(
        *(declarations[name] for name in names),
        gaps=[
            gate_gap,
            pair_gap,
            gate_gap,
            gate_gap,
            pair_gap,
            gate_gap,
            gate_gap,
            pair_gap,
            gate_gap,
        ],
    )
    return native, declarations


def draw_bank(
    p: MirrorBankParams,
    layout: Layout,
    *,
    swap_outputs: bool = False,
    reverse_tracks: bool = False,
) -> BankRouting:
    """Place six common-centroid rows and author their complete routing."""
    native, declarations = place_bank(p, layout)
    routing = build(
        layout,
        native,
        declarations,
        shield_bias=p.ibias_shield,
        swap_outputs=swap_outputs,
        reverse_tracks=reverse_tracks,
    )
    drawn = lower(
        layout, routing.graph(), native.pins, native.objects, native.object_layers
    )
    return BankRouting(native, routing, drawn)


@layout(schematic=mirror_bank)
def mirror_bank_layout(p: MirrorBankParams, layout: Layout) -> None:
    """Use native placement and the balanced authored crossing by default."""
    draw_bank(p, layout)
