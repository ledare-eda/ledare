"""Layout generator for the two-stage Miller OTA."""

from __future__ import annotations

from ic.blocks.miller_ota.miller_ota import miller_ota
from ic.blocks.miller_ota.miller_ota_pb2 import MillerOtaParameters
from ic.ledare.layout.layout import (
    Beside,
    DrawnRows,
    Item,
    Layout,
    LayoutError,
    Plan,
    Seg,
    Transistors,
    access,
    alignment_from_proto,
    beside,
    capacitor,
    columns_from_proto,
    group,
    layout,
    passive_stack,
    resistor,
    route,
    row,
    stack,
    tap,
)
from ic.ledare.units import length_nm


@layout(schematic=miller_ota)
def miller_ota_layout(p: MillerOtaParameters, layout: Layout) -> None:
    """BESIDE_CORE composes independent transistor and passive frames with
    declared accesses and corridors. Otherwise, the first stage is in
    mirror image about a vertical axis, as the
    current flows from the supply down: the tail M5 with its diode M8 at
    its centre, the input pair, its gates up, and the mirror, each pair
    interdigitated. The second stage's two transistors split either side
    of the axis, as `second_stage` says: in rows of their own across the
    cell, M7 at the top in the supply tap's well and M6 at the bottom, or
    at the ends of the tail's and the mirror's rows. The compensation
    beside the rows, on the right, low, below the inputs' columns: the
    Miller capacitor, its bottom plate's contacts towards the rows, over
    the nulling resistor, joined to the rows' columns of `y`, `out` and
    `vss` on the metal above the capacitor's bottom plate, which the rows
    leave free. The inputs' and the bias's pins reach the top edge, where
    the schematic says that a parent joins them, from their rows, so that
    no input's column runs beside the second stage's driver or under the
    compensation's wires. See README.md for the layout that these stand
    for, and what the rows can't draw of it.
    """
    if p.second_stage == MillerOtaParameters.BESIDE_CORE:
        layout.rows(_composed_plan(p, layout))
        return
    # The input pair's gates up, towards the tail, so that the inputs'
    # columns stay above the pair; turned as the rows engine turns it, its
    # gates face the mirror, and the inputs' columns reach down beside the
    # wire from the capacitor to `out`'s column (README.md, finding 3).
    pair = _kept(p.pair_columns, "pair", row("M1 M2 | M1 M2", sd="down"))
    if p.second_stage == MillerOtaParameters.ROW_ENDS:
        core = layout.stack(
            tap("vdd"),
            "M7 M5 M8 | M8 M5 M7",
            pair,
            tap("vdd"),
            tap("vss"),
            _kept(p.load_columns, "mirror", "M6 M3 M4 | M3 M4 M6"),
            tap("vss"),
        )
    else:
        core = layout.stack(
            tap("vdd"),
            "M7 | M7",
            "M5 M8 | M8 M5",
            pair,
            tap("vdd"),
            tap("vss"),
            _kept(p.load_columns, "mirror", "M3 M4 | M3 M4"),
            "M6 | M6",
            tap("vss"),
        )
    for net in ("inp", "inn", "ibias"):
        core = core.port(net, reach="top")
    _compensation(p, layout, layout.rows(core))


def _composed_plan(p: MillerOtaParameters, layout: Layout) -> Plan[Beside]:
    """Separate wells and terminal-based compensation; all demands before packing."""
    if p.source_rows < 1 or p.driver_rows < 1:
        raise LayoutError("source_rows and driver_rows must be positive")
    align = alignment_from_proto(p.frame_alignment)
    core = stack(
        "core",
        rows=(
            tap("vdd", name="top"),
            row("M5 M8 | M8 M5", name="tail"),
            _kept(
                p.pair_columns, "pair", row("M1 M2 | M1 M2", sd="down", name="input")
            ),
            tap("vdd", name="well"),
            tap("vss", name="substrate"),
            _kept(p.load_columns, "mirror", row("M3 M4 | M3 M4", name="load")),
            tap("vss", name="ground"),
        ),
    )
    second = stack(
        "second",
        rows=(
            tap("vdd", name="well"),
            *(row("M7", name=f"source_{i}") for i in range(p.source_rows)),
            *((tap("vdd", name="well_bottom"),) if p.source_bottom_tap else ()),
            tap("vss", name="substrate"),
            *(row("M6", name=f"driver_{i}") for i in range(p.driver_rows)),
            tap("vss", name="ground"),
        ),
    )
    rz = resistor("RZ", flipped=True)
    cc = capacitor("CC", contacts="left")
    compensation = passive_stack("compensation", cc, rz).join(
        cc.terminal("a"), rz.terminal("b")
    )
    accesses, routes = [], []
    for name, net, owner_a, anchor_a, owner_b, anchor_b in (
        ("supply", "vdd", core, core.tap("top"), second, second.tap("well")),
        (
            "bias",
            "ibias",
            core,
            core.row("tail").terminal("M5", "g"),
            second,
            second.row("source_0").terminal("M7", "g"),
        ),
        (
            "signal",
            "y",
            core,
            core.row("load").terminal("M4", "d"),
            second,
            second.row("driver_0").terminal("M6", "g"),
        ),
        ("ground", "vss", core, core.tap("ground"), second, second.tap("ground")),
        (
            "compensation_signal",
            "y",
            second,
            second.row("driver_0").terminal("M6", "g"),
            compensation,
            rz.terminal("a"),
        ),
        (
            "compensation_output",
            "out",
            second,
            second.row("driver_0").terminal("M6", "d"),
            compensation,
            cc.terminal("b"),
        ),
        (
            "compensation_ground",
            "vss",
            second,
            second.tap("ground"),
            compensation,
            rz.terminal("body"),
        ),
    ):
        a = access(name, within=owner_a, net=net, anchor=anchor_a, exit="right")
        b = access(name, within=owner_b, net=net, anchor=anchor_b, exit="left")
        accesses.extend((a, b))
        routes.append(route(name, net=net, endpoints=(a, b)))
    gap = length_nm(p.stage_gap) if p.HasField("stage_gap") else 0
    stages = beside("stages", core, second, align=align, min_gap=gap)
    placement = (
        beside("amplifier", stages, compensation, align=align)
        if gap
        else beside("amplifier", core, second, compensation, align=align)
    )
    plan = layout.plan(
        Plan(
            placement=placement,
            accesses=tuple(accesses),
            routes=tuple(routes),
        )
    )
    for name, ports in (("core", ("inp", "inn", "ibias")), ("second", ("ibias",))):
        owner = plan.placement.children[0] if gap else plan.placement
        assert isinstance(owner, Beside)
        old = owner.stack(name)
        edited = old
        for net in ports:
            edited = edited.port(net, reach="top")
        parent = owner.with_child(old, edited)
        plan = plan.with_placement(
            plan.placement.with_child(owner, parent) if gap else parent
        )
    return plan


def _kept(columns: int, name: str, item: Item) -> Item:
    """A row, `item`, in a group named `name` whose columns are clear if the
    parameter `columns` says so (`pair_columns` for the input pair's row,
    `load_columns` for the mirror's), so that the columns of nets that
    aren't its own stand beside it; as it is, without a group, otherwise
    (unset, or ANY), so that the layout is the one drawn before groups."""
    if columns and columns_from_proto(columns) == "clear":
        return group(name=name, columns="clear", rows=(item,))
    return item


def _compensation(p: MillerOtaParameters, layout: Layout, rows: DrawnRows) -> None:
    """The Miller capacitor and the nulling resistor beside `rows`, on the
    right, low, joined to the rows' columns of `y`, `out` and `vss`."""
    tech = layout.tech
    pitch = layout.column_pitch()
    # Via pads across the wires, but on a column's "m3", along it.
    flat = {c: True for c in tech.conductors}
    across = {c: c != "m3" for c in tech.conductors}
    # The resistor at the bottom, its head on y below and on n above, and
    # the capacitor over it, its top plate over the resistor.
    rz = layout.resistors("RZ", flipped=("RZ",))
    cc = layout.capacitor("CC", contacts="left")
    # The wires are on the metal of the capacitor's terminals, the one
    # above its bottom plate, which the rows leave free (a parent's wires
    # use it too).
    metal = cc.terminal("CC", "a").layer
    wide = tech.width(metal)
    step = tech.snap_up(wide + tech.space(metal))
    # Between the rows and the capacitor, a lane for y's wire, from the
    # resistor to the height of one of y's tracks.
    extra = (
        length_nm(p.compensation_extra_gap)
        if p.HasField("compensation_extra_gap")
        else 0
    )
    if extra < 0:
        raise LayoutError("the extra compensation gap must be nonnegative")
    lane = tech.snap_up(rows.bbox.x1 + 2 * pitch + extra)
    cc.place(left=tech.snap_up(lane + pitch + cc.clearance), bottom=0)
    rz.place(right=cc.bbox.x1, bottom=tech.snap_up(rows.bbox.y0 + pitch))
    cc.place(bottom=tech.snap_up(rz.bbox.y1 + max(cc.clearance, rz.clearance)))
    if cc.bbox.y1 > rows.bbox.y1:
        raise LayoutError(
            f"the capacitor and the resistor, {_um(cc.bbox.y1 - rz.bbox.y0)} um "
            f"tall, don't fit beside the rows, {_um(rows.bbox.height)} um tall"
        )
    # vss: from the resistor's substrate tap, below y's head, straight to
    # the rows' column of vss, its pin.
    body = rz.terminal("RZ", "body")
    x, below = tech.snap_down(body.rect.cx), tech.snap_down(body.rect.cy)
    column = max(rows.column("vss"))
    layout.via("vss", x, below, body.layer, metal, horizontal=flat)
    layout.wire("vss", metal, (x, below), (column, below))
    layout.via("vss", column, below, "m3", metal, horizontal=across)
    # y: from the resistor's lower head to the lane, along it to the
    # height of the nearest of y's tracks above vss's wire, and on to the
    # column. A track is in a channel, so the wire over the rows runs
    # between them and covers no gate.
    start = rz.terminal("RZ", "a")
    x, height = tech.snap_down(start.rect.cx), tech.snap_down(start.rect.cy)
    tracks = [h for h in _heights(rows, "y") if h - below >= step]
    if not tracks or height - below < step:
        raise LayoutError("vss's wire from the resistor's tap would meet y's")
    there = min(tracks, key=lambda h: abs(h - height))
    column = max(rows.column("y"))
    layout.via("y", x, height, start.layer, metal, horizontal=flat)
    layout.wire("y", metal, (x, height), (lane, height), (lane, there), (column, there))
    layout.via("y", column, there, "m3", metal, horizontal=across)
    # out: from the capacitor's bottom plate straight to the rows' column
    # of out, its pin, which spans their height, over the tap rows between
    # the input pair and the mirror, where its wire covers no gate.
    b = cc.terminal("CC", "b")
    height = tech.snap_down(_over_taps(rows, "M1", "M3"))
    if not b.rect.y0 + wide <= height <= b.rect.y1 - wide or height < there + step:
        raise LayoutError(
            f"out's wire at y = {_um(height)} um, over the tap rows between the "
            "input pair and the mirror, misses the capacitor's bottom plate"
        )
    column = max(rows.column("out"))
    layout.wire("out", metal, (tech.snap_down(b.rect.cx), height), (column, height))
    layout.via("out", column, height, "m3", metal, horizontal=across)
    # n: from the resistor's upper head up into the capacitor's top plate.
    start, a = rz.terminal("RZ", "b"), cc.terminal("CC", "a")
    x, height = tech.snap_down(start.rect.cx), tech.snap_down(start.rect.cy)
    layout.via("n", x, height, start.layer, metal, horizontal=flat)
    layout.wire("n", metal, (x, height), (x, tech.snap_up(a.rect.y0 + wide)))


def _heights(rows: DrawnRows, net: str) -> list[int]:
    """The heights of the tracks of `net`, which isn't a port: where its
    column, which spans only them, can be joined."""
    return sorted(y for (_, s), y in rows.tracks.items() if s == Seg(net))


def _over_taps(rows: DrawnRows, above: str, below: str) -> int:
    """The height of the middle of the tap rows between the row of
    transistors that holds `above` and the next that holds `below`: from
    the lowest track of the channel under the one to the highest of the
    channel over the other."""
    k = _row_of(rows, above)
    m = _row_of(rows, below)
    # Channel k is above row k, so k + 1 is below the upper row, and m
    # above the lower.
    top = min(rows.channels[k + 1], default=None)
    bottom = max(rows.channels[m], default=None)
    if top is None or bottom is None:
        raise LayoutError(f"no tracks beside the tap rows between {above} and {below}")
    return (top + bottom) // 2


def _row_of(rows: DrawnRows, device: str) -> int:
    """The index, from the top, of the first of the cell's rows that holds
    `device`, in a group or not."""
    for k, statement in enumerate(rows.plan.placement.cell_rows()):
        if isinstance(statement, Transistors) and device in (
            statement.left + (statement.right or ())
        ):
            return k
    raise LayoutError(f"no row holds {device}")


def _um(nm: int) -> str:
    return f"{nm / 1000:g}"
