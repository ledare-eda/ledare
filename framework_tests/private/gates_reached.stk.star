# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The procedural layout of gates_reached, Ledare's specimen of a joint
(lowering.md, "The graph's things"): the PMOSes' row over the NMOSes',
between the supplies' tap rows, inverter A left of the cell's middle and B
right of it. Each inverter's gate straps stand apart across, the NMOS's
nearer the middle. Its gate's wire runs on m2 between the rows from the
NMOS's strap's via, which that strap's access lands, outwards to its column,
which rises on m3 to the top edge, the gate's pin; the PMOS's strap reaches
the via by a joint (`reach`), its escape turning along the track on m1 to it,
as Stick's expansion joins two rows' gate straps too far apart across for one
via and too near for two, the wire's last stop keeping the via, which the
block's diagram, gates_reached.stk, writes as a wire of both straps. Each
row's sources are strapped on m1 to its tap's rail; each PMOS's drains are
collected on m2 between its row and its tap, and its NMOS's drain is reached
on m2 between its row and its tap, the two joined by the output's column on
m3, its pin, inside the gate's."""

def _inverter(gate_net, output, outwards):
    """The inverter of `gate_net` and `output`.

    Its gate's column stands `outwards` of its straps, "left" or "right".
    """
    [upper] = gate("pmos", gate_net)
    [lower] = gate("nmos", gate_net)

    # The gate: the strap nearer the middle keeps the via, the wire's last
    # stop, its column outwards of both; the other reaches it.
    if abs(lower.rect.cx) < abs(upper.rect.cx):
        kept = access(gate_net + "_kept", lower, layer = "m2", side = "up")
        reach(gate_net + "_reach", upper, landing = kept.landing, side = "down")
    else:
        kept = access(gate_net + "_kept", upper, layer = "m2", side = "down")
        reach(gate_net + "_reach", lower, landing = kept.landing, side = "up")
    lift = via(gate_net + "_lift", bottom = "m2", top = "m3")
    wire = segment(gate_net + "_wire", kept.landing, lift, layer = "m2", direction = outwards)
    top = boundary(gate_net + "_top", layer = "m3", side = "top")
    gate_column = segment(gate_net + "_column", lift, top, layer = "m3", direction = "up")
    above(bound("pmos"), wire, bound("nmos"), own = True, name = gate_net + "_track")

    # The output: the PMOS's drains collected above its row, the NMOS's drain
    # reached below its row, and the column between them.
    drains = collect(output + "_top", contacts("pmos", output), layer = "m2", side = "up")
    rise = land(output + "_rise", drains, top = "m3")
    [drain] = contacts("nmos", output)
    low = access(output + "_low", drain, layer = "m2", side = "down")
    fall = via(output + "_fall", bottom = "m2", top = "m3", on = (low.landing, low.landing))
    output_column = segment(output + "_column", rise, fall, layer = "m3", direction = "down")
    above(bound("top"), rise, bound("pmos"), name = output + "_top_lane")
    above(bound("nmos"), fall, bound("ground"), name = output + "_bottom_lane")
    if outwards == "left":
        left_of(gate_column, output_column, layers = ["m3"], name = gate_net + "_columns")
    else:
        left_of(output_column, gate_column, layers = ["m3"], name = gate_net + "_columns")
    export(gate_net, gate_column)
    export(output, output_column)

def layout():
    """The rows, the two inverters and the sources' straps."""
    place_rows([
        rail("top", "vdd"),
        row("pmos", "MPA MPB", sd = "up"),
        row("nmos", "MNA MNB", sd = "down"),
        rail("ground", "vss"),
    ])
    _inverter("a", "ya", "left")
    _inverter("b", "yb", "right")

    # Each row's sources strapped to its tap's rail.
    for devices, net, tap, way in (("pmos", "vdd", "top", "up"), ("nmos", "vss", "ground", "down")):
        for i, contact in enumerate(contacts(devices, net)):
            pin = terminal("%s_rail%d" % (net, i), source = tap + ".rail")
            segment("%s_strap%d" % (net, i), contact, pin, layer = "m1", direction = way)

    export("vdd", terminal("vdd_pin", source = "top.rail"))
    export("vss", terminal("vss_pin", source = "ground.rail"))
