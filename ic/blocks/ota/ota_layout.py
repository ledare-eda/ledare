"""Layout generator for the five-transistor OTA."""

from __future__ import annotations

from ic.blocks.ota.ota import ota
from ic.blocks.ota.ota_pb2 import OtaParams
from ic.blocks.ota.ota_routing_layout import OtaRouting, draw_ota
from ic.ledare.layout.layout import Layout, LayoutError, columns_from_proto, layout, tap


@layout(schematic=ota)
def automatic_ota_layout(p: OtaParams, layout: Layout) -> None:
    """The input pair and the load, the schematic's mirrored pairs, in
    mirror image about a vertical axis, so that the two sides' nets have
    the same parasitics, the load above the pair in the well of the
    supply's tap, and below the pair the tail and the bias transistor,
    centred on the axis, the bias transistor's halves sharing their drain
    on it. The load's gates are x on both sides, so x and the output have
    no single mirror image, and the rows route them as they come: the
    transistors are mirror images, and so are those nets' columns and
    tracks, as twins, x's column over the whole height of the cell as the
    output's pin is, so that the inputs have the same beside them on both
    sides.

    The pair and the load are rows of their own, in no group, so this
    layout refuses `pair_columns` and `load_columns` set to CLEAR, which
    only the low-offset OTA's layout draws (see README.md, "Keeping
    columns off the quads"), rather than draw the same rows for them.
    """
    if p.routing_gaps_nm:
        raise LayoutError("routing_gaps_nm requires the authored OTA layout")
    for name, value in (
        ("pair_columns", p.pair_columns),
        ("load_columns", p.load_columns),
    ):
        if value and columns_from_proto(value) != "any":
            raise LayoutError(
                f"{name} is {columns_from_proto(value).upper()}, which this "
                "layout doesn't draw: its pair and load are rows in no group, "
                "and only the low-offset OTA's layout keeps its quads' columns "
                "clear; leave it unset, or ANY"
            )
    layout.rows(
        tap("vdd"),
        "M3 | M4",
        "M1 | M2",
        "M5 M6 | M6 M5",
        tap("vss"),
    )


@layout(schematic=ota)
def ota_layout(p: OtaParams, layout: Layout) -> None:
    """The qualified native-row construction, with the M3 trunk output. It
    can't state the load and the pair kept clear, as its picture's other
    layouts do (`TECHNIQUES`): its pins, over the cell's height, cross
    both."""
    construction = draw_ota(p, layout, export_ports=False)
    _port_columns(layout, construction)


def _port_columns(layout: Layout, construction: OtaRouting) -> None:
    """Join the local anchors to full-height M3 pins for Layout.connect.

    All OTA ports have no declared edge. Paired bias/supply columns and the
    unexported x column keep the extra metal symmetric about the row axis.
    """
    graph = construction.routing.graph()
    points = {name: (x, y) for name, x, y in construction.drawn.points}
    segments = {s.name: s for s in graph.segments}
    anchors: dict[str, tuple[int, int]] = {}
    for export in graph.exports:
        segment = segments[export.segment]
        x0, y0 = points[segment.start]
        x1, y1 = points[segment.end]
        anchors[export.net] = (
            layout.tech.snap_down((x0 + x1) // 2),
            # Leave the lower tail collector clear when escaping the bias
            # diode to M2; its gate is the upper end of this M1 strap.
            layout.tech.snap_down(
                max(y0, y1) if export.net == "ibias" else (y0 + y1) // 2
            ),
        )

    output_x, _ = anchors["out"]
    layout.column("out", output_x)
    layout.column("x", -output_x)
    input_x, input_y = anchors["inp"]
    for net, x in (("inp", input_x), ("inn", -input_x)):
        layout.via(net, x, input_y, "m2", "m3", landed=("m2", "m3"))
        layout.column(net, x)

    pitch = layout.column_pitch()
    bias_x, bias_y = anchors["ibias"]
    bias_strap = next(segments[e.segment] for e in graph.exports if e.net == "ibias")
    # Column pitch includes the widest via pad and a layer's spacing.
    bias_width = layout.column_pitch("m1") - layout.tech.space("m1")
    # Fill the narrow notches between the native pads and the new via pad.
    layout.wire(
        "ibias",
        "m1",
        points[bias_strap.start],
        points[bias_strap.end],
        width=bias_width,
    )
    layout.via("ibias", bias_x, bias_y, "m1", "m2", landed=("m1", "m2"))
    bias_column = output_x + pitch
    layout.wire("ibias", "m2", (-bias_column, bias_y), (bias_column, bias_y))
    for x in (-bias_column, bias_column):
        layout.via("ibias", x, bias_y, "m2", "m3", landed=("m2", "m3"))
        layout.column("ibias", x)

    rows = {r.declaration.name: r for r in construction.native.rows}
    for net, steps in (("vdd", 1), ("vss", 2)):
        rail = rows[net].rail
        assert rail is not None
        y = layout.tech.snap_down(rail.shape.rect.cy)
        column = construction.native.bbox.x1 - steps * pitch
        for x in (-column, column):
            layout.via(
                net,
                x,
                y,
                "m1",
                "m3",
                horizontal={"m1": True},
                landed=("m1", "m3"),
            )
            layout.column(net, x)
