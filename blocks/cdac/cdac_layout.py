"""Layout generator for the capacitor array.

The unit capacitors are on a grid, each on a bottom plate of its own, where
`cdac_placement.common_centroid` puts them. Below each row of units is a
channel with a horizontal track for each bottom plate net in the row, on
the metal above the bottom plates. Each unit's bottom plate reaches down
into the channel on its own metal, under the other tracks, to a via up to
its track, and the tracks run right, past the array, to their nets'
columns. The top plates of a row are joined by a wire over them, on the
tracks' metal, which runs left to the top plate's column. So the top
plates' wiring and the bottom plates' never cross, and tracks on vss at
the edges of the channels keep the bottom plates' tracks from coupling to
the top plates' wiring beside them.

The bottom plates and their capacitors are the schematic's, read from its
circuit (cdac.schi.star): the plates are the array's ports but `top` and `vss`,
in their order, LSB first, then the dummy's, and each plate's capacitor is
the one whose `b` is on it.
"""

from __future__ import annotations

from blocks.cdac.cdac import cdac
from blocks.cdac.cdac_pb2 import CdacParameters
from blocks.cdac.cdac_placement import common_centroid
from ledare.layout.layout import Layout, layout, single_cuts


@layout(schematic=cdac)
def cdac_layout(p: CdacParameters, layout: Layout) -> None:
    """The units of the common-centroid grid, row 0 at the bottom, with a
    channel of tracks below each row; the top plate's column left of the
    array, and the bottom plates' and the substrate's right of it, each a
    pin over the cell's height, on m3, but the substrate's on m2."""
    tech = layout.tech
    grid = common_centroid(p.bits)
    units = {
        (r, c): layout.capacitor_unit(name)
        for r, row in enumerate(grid)
        for c, name in enumerate(row)
        if name
    }
    # Each capacitor's bottom plate, by the capacitor, in the order of the
    # ports: LSB first, then the dummy's.
    module = layout.schematic.module
    capacitors = {d.pdk_capacitor.b: d.name for d in module.netlist.devices}
    nets = {
        capacitors[port.name]: port.name
        for port in module.ports
        if port.name not in ("top", "vss")
    }
    # The columns stand at their least pitch, and the tracks that pass
    # them at theirs, so a column's via has no room for a second cut
    # across either (decisions/verification.md, "The redundant cuts hold
    # every connection to two cuts ...").
    layout.state(
        single_cuts(
            (*nets.values(), "vss"),
            why=(
                "the columns and the tracks that pass them stand at their "
                "least pitch, where a second cut's pads have no room"
            ),
        )
    )

    # The units' metals and sizes, from the one in the centre.
    centre = units[len(grid) // 2, len(grid[0]) // 2]
    plate = centre.terminal("C0", "b")
    bottom, above = plate.layer, centre.terminal("C0", "a").layer
    space = centre.clearance

    # The pads of a via from a bottom plate's wire, upright, to a track:
    # tracks are as wide as their pads, and so are the wires.
    cut = tech.cut_between(bottom, above)
    enclosure = tech.enclosure(bottom, cut.name)
    track = max(
        cut.size_nm + 2 * tech.enclosure(above, cut.name).sides, tech.width(above)
    )
    wire = max(cut.size_nm + 2 * enclosure.sides, tech.width(bottom))
    tall = max(track, cut.size_nm + 2 * enclosure.ends)
    half = -(-tall // (2 * tech.grid)) * tech.grid
    pitch = track + tech.drawn_space(above)

    def via(
        x: int, y: int, net: str, low: str, high: str = above, along: str = ""
    ) -> None:
        """Vias from a wire on `low` up to one on `high`, with their pads on
        the wires: along x on tracks, along y on the bottom plates' wires
        and on columns; each cut two side by side `along` x or y, where the
        pads have room that way, or one (decisions/layout_library.md,
        "Direct drawing draws one cut unless it asks for more, ...")."""
        layout.via(
            net,
            x,
            y,
            low,
            high,
            horizontal={above: True, bottom: False},
            landed=(low, high),
            cuts=2 if along else 1,
            along=along or None,
        )

    # Each channel has a shield at either edge and the row's nets between;
    # its edges are a bottom plate's space from the rows' bottom plates.
    tracks = max(len({name for name in row if name}) for row in grid)
    channel = 2 * (space + half) + (tracks + 1) * pitch
    dx = plate.rect.width + space
    dy = plate.rect.height + channel
    for (r, c), unit in units.items():
        unit.place(left=c * dx, bottom=channel + r * dy)

    # The columns right of the array: the bottom plates', then vss.
    columns: dict[str, int] = {}
    column_pitch = layout.column_pitch()
    first = len(grid[0]) * dx + max(wire, column_pitch) // 2
    for k, net in enumerate([*nets.values(), "vss"]):
        columns[net] = tech.snap_up(first + k * column_pitch)

    # The bottom plates' tracks, by row and net, and their wires down to
    # them.
    for r, row in enumerate(grid):
        edge = channel + r * dy
        in_row = [name for name in nets if name in row]
        for t, name in enumerate(in_row, start=1):
            net = nets[name]
            y = edge - space - half - t * pitch
            xs = []
            for c, cell in enumerate(row):
                if cell == name:
                    b = units[r, c].terminal(name, "b").rect
                    x = tech.snap_down(b.cx)
                    layout.wire(net, bottom, (x, b.y0), (x, y), width=wire)
                    # The wires stand a unit apart, room for a second
                    # cut beside the first along the track.
                    via(x, y, net, bottom, along="x")
                    xs.append(x)
            layout.wire(net, above, (min(xs), y), (columns[net], y), width=track)
            via(columns[net], y, net, "m3")

    # The shields, at the edges of the channels and above the top row, from
    # the array's left edge to the vss column.
    shields = [
        y + r * dy
        for r in range(len(grid))
        for y in (space + half, channel - space - half)
    ]
    shields.append(len(grid) * dy + space + half)
    for y in shields:
        layout.wire("vss", above, (0, y), (columns["vss"], y), width=track)
        via(columns["vss"], y, "vss", "m2")
    # The substrate's tap, in the corner below the bottom shield.
    x = columns["vss"]
    tap = layout.substrate_tap("vss", x - column_pitch, x + column_pitch // 2, 0)
    via(x, tech.snap_down(tap.rect.cy), "vss", "m1", "m2", along="y")

    # The top plates' wires, a row each, to the top plate's column.
    x_top = -tech.snap_up(space + max(wire, column_pitch) // 2)
    for r, row in enumerate(grid):
        last = max(c for c, name in enumerate(row) if name)
        pad = units[r, last].terminal(row[last], "a").rect
        y = tech.snap_down(pad.cy)
        layout.wire("top", above, (x_top, y), (tech.snap_down(pad.cx), y))
        # The top plates' wires stand a row apart, room for a second cut
        # above the first, along their column.
        via(x_top, y, "top", "m3", along="y")

    layout.column("top", x_top)
    # The substrate's column on m2, where a parent's ground column stands
    # on it and joins its ground rail on m1 by a via1 alone, beside the
    # array's other columns at their least pitch, as the DAC comparator's
    # does just above the array (blocks/dac_comparator, README.md).
    for net, x in columns.items():
        layout.column(net, x, "m2" if net == "vss" else "m3")
    # The array has no diffusion across gaps of 20 um and more, which
    # GF180MCU's DCF.1a asks dummy COMP in unless they are excluded; the
    # pinned deck, which checks the cell's extent less a 10 um border, finds
    # such a gap in a cell 40 um or more across (README.md). Fill in it
    # would change the units' parasitics and their matching too.
    layout.exclude_fill(
        *nets,
        why=(
            "the array has no diffusion across gaps of 20 um and more, which "
            "fill would otherwise have to meet, and fill in it would change its "
            "units' parasitics and matching"
        ),
    )
