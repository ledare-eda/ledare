"""Replays the column-spacing evidence through stack-local routing statements.

This is an experiment tool, outside the pure block sources. It temporarily
moves the existing ground terminals for the historical shield control;
spacing and added shields use the production stack editors. Each ordinary
sweep worker draws one variant at a time. All resulting layouts still pass through finish, DRC and LVS;
their untouched extractions run the bank's own selected spec tests.
"""

from __future__ import annotations

import argparse
from collections.abc import Collection, Mapping, Sequence
from dataclasses import dataclass, replace
from functools import partial
from unittest.mock import patch

from ic.blocks.mirror_bank.mirror_bank import mirror_bank
from ic.blocks.mirror_bank.mirror_bank_layout import (
    automatic_mirror_bank_layout as mirror_bank_layout,
)
from ic.blocks.mirror_bank.mirror_bank_pb2 import MirrorBankParams
from ic.ledare.layout.layout import DrawnRows, Layout, LayoutGenerator, Taps
from ic.ledare.layout.rows import routing as routing_lib
from ic.ledare.layout.rows.dimensions import Dimensions, dimensions
from ic.ledare.layout.rows.plan import Crossing, Reach, Seg, Shield, Spacing, Stack
from ic.ledare.layout.tech import Tech
from ic.ledare.sweep import sweep


@dataclass(frozen=True)
class Technique:
    """Fixed experiment choices; these are not production plan statements."""

    pitches: int = 1
    shield: bool = False
    move_ground: bool = False
    clear: bool = False
    axis: str = ""
    columns: str = ""


TECHNIQUES = {
    "baseline": Technique(),
    "clear": Technique(clear=True),
    **{f"d{k}": Technique(pitches=k) for k in (2, 3, 5, 10, 15, 20)},
    "shield": Technique(shield=True),
    "moved_shield": Technique(pitches=2, move_ground=True),
    **{f"{net}_axis": Technique(axis=net) for net in ("outc", "outd", "vss")},
    "best_order": Technique(columns="outd vss ibias outa(R) outc outa(L)"),
}

_PLACE_COLUMNS = routing_lib.place_columns


def _columns(
    technique: Technique,
    tech: Tech,
    segmented: routing_lib.Segments,
    order: Sequence[Seg],
    ports: Collection[str],
    pinned: Mapping[Seg, Reach],
    mates: Mapping[Seg, Seg],
    twins: Mapping[str, str],
    centred: Collection[Seg],
    routing: Dimensions,
    keep: Sequence[routing_lib.KeepOut] = (),
    crossings: Sequence[Crossing] = (),
    shields: Sequence[Shield] = (),
    spacings: Sequence[Spacing] = (),
) -> dict[Seg, list[int]]:
    """Replay the historical moved-ground control with the ordinary placer."""
    pitch = routing.column_pitch
    if technique.move_ground:
        # The historical spike moved the existing vss pair instead of
        # retaining it and adding guards. Check that alternative too.
        segmented = replace(
            segmented,
            terminal_x={**segmented.terminal_x, Seg("vss"): [pitch]},
        )
    return _PLACE_COLUMNS(
        tech,
        segmented,
        order,
        ports,
        pinned,
        mates,
        twins,
        centred,
        routing,
        keep,
        crossings,
        shields,
        spacings,
    )


def _build(technique: Technique, p: MirrorBankParams, drawing: Layout) -> None:
    """Draw the existing picture under one bounded experimental placement rule."""
    # Instrument the existing build so row order, turning, dummies, sizes
    # and schematic stay exactly those of the ordinary bank. Spacing is stated
    # before completion; the clear/order controls edit completed choices.
    params = MirrorBankParams()
    params.CopyFrom(p)
    # The adopted bank is shielded. Study every other technique against its
    # explicit unshielded baseline; use the production shield as the control.
    params.ibias_shield = technique.shield
    original_rows = drawing.rows

    def rows(core: Stack) -> DrawnRows:
        if technique.pitches > 1:
            core = core.spacing("outd", "ibias", pitches=technique.pitches)
        if technique.clear or technique.axis or technique.columns:
            core = drawing.plan(core).placement
        if technique.clear:
            first, last = core.rows[0], core.rows[-1]
            if not isinstance(first, Taps) or not isinstance(last, Taps):
                raise ValueError("the bank experiment expects tap rows at both ends")
            core = core.group_rows("bank", first, last)
            core = core.with_group(core.group("bank"), columns="clear")
        if technique.axis:
            order = [Seg(technique.axis)] + [
                s for s in core.columns if s.net != technique.axis
            ]
            core = core.with_columns(" ".join(map(str, order)))
        if technique.columns:
            core = core.with_columns(technique.columns)
        return original_rows(core)

    with patch.object(drawing, "rows", rows):
        if technique.move_ground:
            with patch.object(
                routing_lib, "place_columns", partial(_columns, technique)
            ):
                mirror_bank_layout._build(params, drawing)
        else:
            mirror_bank_layout._build(params, drawing)
    if technique.pitches > 1 or technique.shield:
        drawn = drawing._rows
        if not isinstance(drawn, DrawnRows) or drawn.column("ibias") != (0,):
            raise ValueError("the bank comparison needs ibias on the axis")
        distance = max(technique.pitches, 2 if technique.shield else 1)
        pitch = dimensions(drawing.tech).column_pitch
        if any(abs(x) < distance * pitch for x in drawn.column("outd")):
            raise ValueError("the drawn output columns do not meet the study's spacing")


LAYOUTS = {
    name: LayoutGenerator(name, mirror_bank, partial(_build, technique))
    for name, technique in TECHNIQUES.items()
}

# References imported by the ordinary sweep workers.
baseline = LAYOUTS["baseline"]
clear = LAYOUTS["clear"]
d2, d3, d5, d10, d15, d20 = (LAYOUTS[f"d{k}"] for k in (2, 3, 5, 10, 15, 20))
shield = LAYOUTS["shield"]
moved_shield = LAYOUTS["moved_shield"]
outc_axis, outd_axis, vss_axis = (LAYOUTS[f"{n}_axis"] for n in ("outc", "outd", "vss"))
best_order = LAYOUTS["best_order"]


def main(argv: Sequence[str]) -> int:
    """Select a fixed layout experiment, then use the ordinary sweep CLI."""
    parser = argparse.ArgumentParser(add_help=False)
    parser.add_argument("--technique", choices=tuple(TECHNIQUES), required=True)
    args, forwarded = parser.parse_known_args(argv)
    reference = f"ic.blocks.mirror_bank.column_spacing:{args.technique}"
    return sweep.main([*forwarded, f"--layout={reference}"])
