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

def _inverter(rows, gate_net, output, outwards):
    """The inverter of `gate_net` and `output` on `rows`, from the top down.

    Its gate's column stands `outwards` of its straps, "left" or "right".
    """
    vdd_rail, pmos, nmos, vss_rail = rows
    [upper] = gate(pmos, net(gate_net))
    [lower] = gate(nmos, net(gate_net))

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
    top_to_bottom(bound(pmos), wire, bound(nmos), own = True, name = gate_net + "_track")

    # The output: the PMOS's drains collected above its row, the NMOS's drain
    # reached below its row, and the column between them.
    drains = collect(output + "_top", contacts(pmos, net(output)), layer = "m2", side = "up")
    rise = land(output + "_rise", drains, top = "m3")
    [drain] = contacts(nmos, net(output))
    low = access(output + "_low", drain, layer = "m2", side = "down")
    fall = via(output + "_fall", bottom = "m2", top = "m3", on = (low.landing, low.landing))
    output_column = segment(output + "_column", rise, fall, layer = "m3", direction = "down")
    top_to_bottom(bound(vdd_rail), rise, bound(pmos), name = output + "_top_lane")
    top_to_bottom(bound(nmos), fall, bound(vss_rail), name = output + "_bottom_lane")
    if outwards == "left":
        left_to_right(gate_column, output_column, layers = ["m3"], name = gate_net + "_columns")
    else:
        left_to_right(output_column, gate_column, layers = ["m3"], name = gate_net + "_columns")
    return gate_column, output_column

def layout():
    """The rows, the two inverters and the sources' straps.

    Returns:
      The authored physical interface of the fixture.
    """
    vdd_rail = rail("top", net("vdd"))
    vss_rail = rail("ground", net("vss"))
    pmos = row("pmos", "MPA MPB", sd = "up")
    nmos = row("nmos", "MNA MNB", sd = "down")
    rows = [vdd_rail, pmos, nmos, vss_rail]
    place_rows(rows)
    a_col, ya_col = _inverter(rows, "a", "ya", "left")
    b_col, yb_col = _inverter(rows, "b", "yb", "right")

    # Each row's sources strapped to its tap's rail.
    for devices, signal, tap, way in ((pmos, "vdd", "top", "up"), (nmos, "vss", "ground", "down")):
        for i, contact in enumerate(contacts(devices, net(signal))):
            at_pin = route_point("%s_rail%d" % (signal, i), source = tap + ".rail")
            segment("%s_strap%d" % (signal, i), contact, at_pin, layer = "m1", direction = way)

    return interface(
        exports = [
            expose(port("a"), a_col),
            expose(port("b"), b_col),
            expose(port("ya"), ya_col),
            expose(port("yb"), yb_col),
            expose(port("vdd"), vdd_rail),
            expose(port("vss"), vss_rail),
        ],
        guarantees = [
            reaches(port("a"), to = "top"),
            reaches(port("b"), to = "top"),
        ],
    )
