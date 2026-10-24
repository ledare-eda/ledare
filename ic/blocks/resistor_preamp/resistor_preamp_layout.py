"""Transistor rows with resistor loads placed from their reported columns."""

from __future__ import annotations

from ic.blocks.resistor_preamp.resistor_preamp import resistor_preamp
from ic.blocks.resistor_preamp.resistor_preamp_pb2 import ResistorPreampParameters
from ic.ledare.layout.layout import (
    Item,
    Layout,
    Rect,
    group,
    layout,
    reach_from_proto,
    row,
    tap,
)


@layout(schematic=resistor_preamp)
def resistor_preamp_layout(p: ResistorPreampParameters, layout: Layout) -> None:
    if p.tail_rows < 1:
        raise ValueError("tail_rows must be positive")
    tail: list[Item] = [row("M5 M0 | M0 M5", dummies=1)]
    if p.tail_rows > 1:
        tail = [row("M5 | M5", dummies=1), tap("vss")]
        for index in range(p.tail_rows):
            tail.append(row("M0 | M0", dummies=1))
            if index + 1 < p.tail_rows:
                tail.append(tap("vss"))
    core = layout.stack(
        tap("vss"),
        group(
            name="input",
            columns="clear",
            rows=(
                row("M1 M2 | M1 M2", dummies=1),
                tap("vss"),
                row("M2 M1 | M2 M1", dummies=1),
            ),
        ),
        tap("vss"),
        *([row("M6 | M7", dummies=1)] if p.replica_bias else []),
        *tail,
        tap("vss"),
    )
    if p.HasField("outputs_reach"):
        reach = reach_from_proto(p.outputs_reach)
        core = core.port("outp", reach=reach).port("outn", reach=reach)
    rows = layout.rows(core)
    tech = layout.tech
    pitch = layout.column_pitch()
    resistors = []
    for name, net in (("R1", "outn"), ("R2", "outp")):
        segment = next(s for s in rows.reach if s.net == net)
        (x,) = rows.column(net, segment.part)
        resistor = layout.resistors(name)
        if x > 0:
            resistor.orient(rotation=180, mirror=True)
        resistor.place(bottom=tech.snap_up(rows.bbox.y1 + resistor.clearance + pitch))
        terminal = resistor.terminal(name, "b")
        resistor.move(x - tech.snap_down(terminal.rect.cx), 0)
        terminal = resistor.terminal(name, "b")
        y = tech.snap_down(terminal.rect.cy)
        layout.via(net, x, y, terminal.layer, "m3")
        layout.wire(net, "m3", (x, rows.bbox.y1), (x, y))
        resistors.append((name, resistor))
    # The loads extend above the rows. Continue each output pin to the
    # complete cell's top edge, where the comparator can join it.
    top_edge = max(r.bbox.y1 for _, r in resistors)
    for net in ("outp", "outn"):
        (original,) = [pin for pin in rows.pins if pin.net == net]
        rect = original.rect
        extended = Rect(rect.x0, rect.y0, rect.x1, top_edge)
        layout.add(original.layer, extended, net)
        # A parent connects to one continuous pin. The row-plan validator
        # still checks the original, unmodified DrawnRows pin records.
        layout.cell.pins.remove(original)
        layout.pin(net, original.layer, extended)
    # Both supplies belong to the complete cell. vdd is absent from the
    # transistor rows, so its columns stand outside their reported bounds.
    edge = tech.snap_up(max(rows.bbox.x1, *(r.bbox.x1 for _, r in resistors)) + pitch)
    for x in (-edge, edge):
        layout.column("vdd", x)
    top = tech.snap_down(resistors[0][1].terminal("R1", "a").rect.cy)
    layout.wire("vdd", "m1", (-edge, top), (edge, top))
    for name, resistor in resistors:
        supply = resistor.terminal(name, "a")
        x = -edge if supply.rect.cx < 0 else edge
        layout.route("vdd", supply, x)
        body = resistor.terminal(name, "body")
        layout.route(
            "vss", body, min(rows.column("vss"), key=lambda x: abs(x - body.rect.cx))
        )
    # Continue the rows' substrate column to the resistors' taps.
    for x in rows.column("vss"):
        layout.column("vss", x)
